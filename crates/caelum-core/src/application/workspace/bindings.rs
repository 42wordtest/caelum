use super::{Provider, Scope, Workspace};
use crate::application::{Access, Binding, CodexPermissions, ProjectGroup};
use crate::remote::native::checkout_id;
use std::path::Path;

impl ProjectGroup {
    pub(crate) fn validate_roots(&self, remote: bool) -> Result<(), String> {
        let mut roots: Vec<&Path> = Vec::new();
        for path in std::iter::once(&self.worktree).chain(self.projects.iter().map(|p| &p.worktree))
        {
            let root = Path::new(path);
            if !crate::remote::valid_root(path) {
                return Err(format!(
                    "Expected a canonical absolute checkout path: {path}"
                ));
            }
            if !remote
                && (!root
                    .canonicalize()
                    .is_ok_and(|p| p.as_os_str() == root.as_os_str())
                    || !root.join(".git").exists())
            {
                return Err(format!(
                    "Expected an available canonical local Git checkout: {path}"
                ));
            }
            if roots
                .iter()
                .any(|other| root.starts_with(other) || other.starts_with(root))
            {
                return Err(format!("Duplicate or overlapping checkout: {path}"));
            }
            roots.push(root);
        }
        Ok(())
    }

    pub(crate) fn verify_git(
        &self,
        remote: Option<&crate::remote::native::Access>,
    ) -> Result<(), String> {
        self.validate_roots(remote.is_some())?;
        let paths =
            std::iter::once(&self.worktree).chain(self.projects.iter().map(|p| &p.worktree));
        if let Some(access) = remote {
            return access.verify_project_roots(paths.cloned().collect());
        }
        let git = crate::git::GitClient::new();
        for root in paths {
            let context = git
                .branch_context(root)
                .map_err(|e| format!("{root}: {e}"))?;
            if !context.is_some_and(|c| c.root == Path::new(root)) {
                return Err(format!("Not a Git checkout root: {root}"));
            }
        }
        Ok(())
    }

    pub(crate) fn provider_context(&self) -> String {
        format!("Current session Git checkouts, replacing any earlier selection. Use the exact paths below. Other checkouts are outside this task. Follow the provider's normal permission checks.\n{}",serde_json::json!(self))
    }
}

impl Provider {
    pub fn validate_access(self, projects: &[Binding]) -> Result<(), String> {
        if self != Self::Codex && projects.iter().any(|p| p.access == Access::Read) {
            return Err(format!("{} cannot enforce read-only checkouts. Choose Codex or explicitly change access to write.",self.name()));
        }
        Ok(())
    }
}

impl Workspace {
    /// Open a candidate without navigating away or granting the agent access.
    pub fn open_project_candidate(&mut self, index: usize, path: &Path) -> Result<String, String> {
        let session = &self.sessions[index];
        if self.project_machine(&session.scope.project)?.is_some() {
            return Err("Choose a checkout on the session’s machine.".into());
        }
        let project = crate::projects::Project::open(path)
            .map_err(|e| e.to_string())?
            .info();
        let mut group = self.physical_group(
            &session.scope.project,
            session.projects.as_deref().unwrap_or_default(),
        );
        group.projects.push(Binding {
            worktree: project.path.clone(),
            access: Access::Write,
        });
        group.validate_roots(false)?;
        self.register_project(&project);
        Ok(project.path)
    }

    pub fn project_machine(&self, path: &str) -> Result<Option<String>, String> {
        if checkout_id(path).is_none() {
            return Ok(None);
        }
        let checkout = self
            .native_checkout(path)
            .ok_or("Remote checkout is missing.")?;
        let Some(machine) = checkout.ssh_machine_id() else {
            let target = checkout
                .native_target()
                .ok_or("Refresh the Boat checkout to verify its machine and Git root.")?;
            if target.machine.host != crate::remote::Host::Boat
                || checkout.is_personal(checkout_id(path).unwrap())
            {
                return Err("Invalid remote checkout identity.".into());
            }
            return Ok(Some(format!(
                "boat:{}:{}",
                target.machine.account, target.machine.id
            )));
        };
        if !self.remote.saved.ssh_machines.contains_key(machine) {
            return Err("The saved SSH machine is unavailable.".into());
        }
        Ok(Some(machine.to_owned()))
    }

    pub fn member_scope(id: &str, provider: Provider) -> Scope {
        Self::personal_scope(id, provider)
    }

    pub fn physical_group(&self, primary: &str, projects: &[Binding]) -> ProjectGroup {
        ProjectGroup {
            worktree: self.checkout_directory(primary).into_owned(),
            projects: projects
                .iter()
                .map(|p| Binding {
                    worktree: self.checkout_directory(&p.worktree).into_owned(),
                    access: p.access,
                })
                .collect(),
        }
    }

    /// Translate a saved group only through an explicit host pairing. An identical
    /// basename (or even the same absolute path) is not a machine identity.
    pub fn resolve_group(
        &self,
        group: &ProjectGroup,
        machine: Option<&str>,
        provider: Provider,
    ) -> Result<ProjectGroup, String> {
        let resolve = |path: &str| -> Result<String, String> {
            let source = self.project_machine(path)?;
            if source.is_none() && machine.is_none() {
                return Ok(path.into());
            }
            let local = if source.is_none() {
                Some(path)
            } else {
                self.ssh_source(path).or_else(|| {
                    let checkout = self.native_checkout(path)?;
                    (checkout.ssh_machine_id().is_none()
                        && crate::remote::valid_root(&checkout.source.project))
                    .then_some(checkout.source.project.as_str())
                })
            };
            let Some(host) = machine else {
                return local.map(str::to_owned).ok_or_else(|| {
                    format!(
                        "Missing local pairing for {}",
                        self.checkout_directory(path)
                    )
                });
            };
            let id = if source.as_deref() == Some(host) {
                checkout_id(path)
            } else if host.starts_with("boat:") {
                let mut paired = self.remote.saved.checkouts.iter().filter(|(id, c)| {
                    !c.is_personal(id)
                        && Some(c.source.project.as_str()) == local
                        && self
                            .project_machine(&Self::member_scope(id, provider).project)
                            .ok()
                            .flatten()
                            .as_deref()
                            == Some(host)
                });
                let first = paired.next().map(|(id, _)| id.as_str());
                if paired.next().is_some() {
                    return Err(format!(
                        "Multiple Boat checkouts paired with {path}. Choose one explicitly."
                    ));
                }
                first
            } else {
                local.and_then(|p| self.ssh_target(host, p))
            };
            let id = id.ok_or_else(|| {
                format!(
                    "No checkout on this machine paired with {}",
                    self.checkout_directory(path)
                )
            })?;
            Ok(Self::personal_scope(id, provider).project)
        };
        Ok(ProjectGroup {
            worktree: resolve(&group.worktree)?,
            projects: group
                .projects
                .iter()
                .map(|p| {
                    Ok(Binding {
                        worktree: resolve(&p.worktree)?,
                        access: p.access,
                    })
                })
                .collect::<Result<_, String>>()?,
        })
    }

    pub fn validate_projects(&self, scope: &Scope, projects: &[Binding]) -> Result<(), String> {
        let machine = self.project_machine(&scope.project)?;
        scope.provider.validate_access(projects)?;
        if !scope.provider_available() {
            return Err("Provider unavailable for the selected machine.".into());
        }
        for path in std::iter::once(&scope.project).chain(projects.iter().map(|p| &p.worktree)) {
            if self.project_machine(path)? != machine {
                return Err("All checkouts must belong to the same machine.".into());
            }
            if let Some(id) = checkout_id(path) {
                if Self::personal_scope(id, scope.provider).project != *path
                    || !self.can_open_vm_session(id)
                    || self.native_checkout(path).is_some_and(|c| {
                        c.ssh_machine_id().is_none()
                            && scope.provider == Provider::OpenCode
                            && !c.opencode_runner
                    })
                {
                    return Err(format!(
                        "Unavailable remote checkout or provider: {}",
                        self.checkout_directory(path)
                    ));
                }
            } else if !self.checkout_available(path) || self.worktree_prune_blocker(path).is_some()
            {
                return Err(format!("Open the available local checkout first: {path}"));
            }
        }
        self.physical_group(&scope.project, projects)
            .validate_roots(machine.is_some())
    }

    pub fn set_session_projects(
        &mut self,
        index: usize,
        projects: Vec<Binding>,
    ) -> Result<(), String> {
        self.validate_projects(&self.sessions[index].scope, &projects)?;
        self.replace_projects(index, projects)
    }

    pub(super) fn attach_created_worktree(
        &mut self,
        index: usize,
        path: &str,
    ) -> Result<(), String> {
        let session = &self.sessions[index];
        let mut projects = session.projects.clone().unwrap_or_default();
        if checkout_id(path).is_some() {
            projects.push(Binding {
                worktree: path.into(),
                access: Access::Write,
            });
            return self.set_session_projects(index, projects);
        }
        self.validate_projects(&session.scope, &projects)?;
        // Creation returned this exact local checkout; discovery still has the previous listing.
        projects.push(Binding {
            worktree: path.into(),
            access: crate::application::Access::Write,
        });
        ProjectGroup {
            worktree: session.scope.project.clone(),
            projects: projects.clone(),
        }
        .validate_roots(false)?;
        self.replace_projects(index, projects)
    }

    fn replace_projects(&mut self, index: usize, projects: Vec<Binding>) -> Result<(), String> {
        let session = &self.sessions[index];
        if !projects.is_empty()
            && session.scope.provider == Provider::Codex
            && session.options.permissions == Some(CodexPermissions::FullAccess)
        {
            return Err("Choose workspace permissions before adding projects.".into());
        }
        if !session.can_send()
            || session.archived()
            || session.unbound
            || !session.queue.is_empty()
            || !session.inbox.items.is_empty()
            || session.submitting()
        {
            return Err("Wait for an idle project session before changing checkouts".into());
        }
        let session = &mut self.sessions[index];
        session.projects = Some(projects);
        session.revision += 1;
        self.options_changed(index);
        self.refresh_bindings(index);
        Ok(())
    }

    pub(super) fn refresh_bindings(&mut self, index: usize) {
        if let Some(projects) = self.sessions[index].projects.clone() {
            for project in projects {
                if checkout_id(&project.worktree).is_some() {
                    self.enable_personal_lane(&Scope {
                        project: project.worktree.clone(),
                        provider: self.sessions[index].scope.provider,
                    });
                }
                if self.native_checkout(&project.worktree).is_some()
                    || self.checkout_available(&project.worktree)
                {
                    self.task(crate::application::Task::Git {
                        project: project.worktree,
                    });
                }
            }
        }
    }

    pub fn save_project_group(&mut self, name: &str, group: ProjectGroup) -> Result<(), String> {
        if name.trim().is_empty() || name.trim() != name || group.projects.is_empty() {
            return Err("Choose a group name and at least one additional checkout".into());
        }
        let provider = Provider::for_project(Some(&group.worktree))[0];
        self.validate_projects(
            &Scope {
                project: group.worktree.clone(),
                provider,
            },
            &group.projects,
        )?;
        self.preferences.project_groups.insert(name.into(), group);
        Ok(())
    }
}
