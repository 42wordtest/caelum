use super::{Provider, Scope, Workspace};
use crate::application::{Binding, ProjectGroup};
use std::path::Path;

impl ProjectGroup {
    pub(crate) fn validate_roots(&self) -> Result<(), String> {
        let mut roots: Vec<&Path> = Vec::new();
        for path in std::iter::once(&self.worktree).chain(self.projects.iter().map(|p| &p.worktree))
        {
            let root = Path::new(path);
            if !root.is_absolute()
                || !root
                    .canonicalize()
                    .is_ok_and(|p| p.as_os_str() == root.as_os_str())
                || !root.join(".git").exists()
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
}

impl Workspace {
    pub fn validate_projects(&self, scope: &Scope, projects: &[Binding]) -> Result<(), String> {
        if scope.provider != Provider::Codex || self.native_checkout(&scope.project).is_some() {
            return Err("Multiple projects require local Codex".into());
        }
        for path in std::iter::once(&scope.project).chain(projects.iter().map(|p| &p.worktree)) {
            if self.native_checkout(path).is_some() || !self.checkout_available(path) {
                return Err(format!("Open the local checkout first: {path}"));
            }
        }
        ProjectGroup {
            worktree: scope.project.clone(),
            projects: projects.to_vec(),
        }
        .validate_roots()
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
        .validate_roots()?;
        self.replace_projects(index, projects)
    }

    fn replace_projects(&mut self, index: usize, projects: Vec<Binding>) -> Result<(), String> {
        let session = &self.sessions[index];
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
                if self.projects.iter().any(|p| p.path == project.worktree) {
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
        self.validate_projects(
            &Scope {
                project: group.worktree.clone(),
                provider: Provider::Codex,
            },
            &group.projects,
        )?;
        self.preferences.project_groups.insert(name.into(), group);
        Ok(())
    }
}
