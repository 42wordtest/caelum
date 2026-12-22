use super::{Draft, Item, Kind, Live, Provider, Workspace, live, live_mut, open};
use caelum_core::application::{Access, Binding, ProjectGroup};

pub(super) fn supported(l: &Live, owner: &Draft) -> bool {
    (matches!(owner, Draft::Session(_))
        || (matches!(owner, Draft::Home(_))
            && l.app.home_project_available()
            && !l.app.home.opening()
            && l.app.home.attaching == 0))
        && owner
            .project(l)
            .is_some_and(|p| l.app.project_machine(p).is_ok())
}

pub(super) fn bindings<'a>(l: &'a Live, owner: &Draft) -> &'a [Binding] {
    match owner {
        Draft::Session(i) => l.app.sessions[*i].projects.as_deref().unwrap_or_default(),
        _ => &[],
    }
}

fn apply(s: &mut Workspace, index: usize, projects: Vec<Binding>) {
    let app = &mut live_mut(s).app;
    if let Err(e) = app.set_session_projects(index, projects) {
        app.sessions[index].error = Some(e);
    }
}

pub(super) fn save_group(s: &Workspace, owner: &Draft, query: &str) -> Vec<Item> {
    let Draft::Session(index) = *owner else {
        return vec![];
    };
    let l = live(s);
    let name = query.to_owned();
    let group = ProjectGroup {
        worktree: l.app.sessions[index].scope.project.clone(),
        projects: bindings(l, owner).to_vec(),
    };
    let label = if l.app.preferences.project_groups.contains_key(query) {
        format!("Replace group “{query}”")
    } else {
        "Save group".into()
    };
    vec![
        Item::new("save-group", label, "", move |s, _| {
            let app = &mut live_mut(s).app;
            if let Err(e) = app.save_project_group(&name, group.clone()) {
                app.sessions[index].error = Some(e);
            }
        })
        .compact(true)
        .enabled(!query.is_empty()),
    ]
}

pub(super) fn items(s: &Workspace, owner: &Draft, query: &str) -> Vec<Item> {
    let l = live(s);
    if !supported(l, owner) {
        return vec![];
    }
    let Draft::Session(index) = *owner else {
        return vec![];
    };
    let session = &l.app.sessions[index];
    let primary = &session.scope.project;
    let machine = l.app.project_machine(primary).unwrap();
    let provider = session.scope.provider;
    let current = bindings(l, owner);
    let mut items = Vec::new();
    let idle = session.can_send() && session.queue.is_empty() && session.inbox.items.is_empty();
    if let Some(path) = l.composer.menu.as_ref().and_then(|m| m.checkout.as_deref()) {
        return access_items(l, index, path, current, idle);
    }
    if !current.is_empty() {
        items.push(
            Item::new("name-project-group", "Save as group…", "", |s, _| {
                open(s, Kind::SaveGroup)
            })
            .compact(true),
        );
    }
    items.push(
        Item::new(
            "primary-project",
            format!(
                "Primary · {}",
                crate::checkouts::checkout_label(&l.app, primary)
            ),
            l.app.checkout_directory(primary).into_owned(),
            |_, _| {},
        )
        .current(true)
        .enabled(false),
    );
    for (name, group) in &l.app.preferences.project_groups {
        let resolved = l
            .app
            .resolve_group(group, machine.as_deref(), provider)
            .and_then(|g| {
                if g.worktree != *primary
                    && (!owner.launching(l)
                        || !current.is_empty()
                        || l.app
                            .native_checkout(primary)
                            .is_some_and(|c| c.ssh_machine_id().is_none()))
                {
                    return Err(format!(
                        "Select primary {}",
                        l.app.checkout_directory(&g.worktree)
                    ));
                }
                provider.validate_access(&g.projects)?;
                Ok(g)
            });
        let detail = match &resolved {
            Ok(g) => format!(
                "{} +{}",
                l.app.checkout_directory(&g.worktree),
                g.projects.len()
            ),
            Err(e) => e.clone(),
        };
        items.push(
            Item::new(
                format!("load-group-{name}"),
                format!("Group · {name}"),
                detail,
                move |s, _| {
                    let l = live_mut(s);
                    let group = match &resolved {
                        Ok(g) => g,
                        Err(reason) => {
                            l.app.sessions[index].error = Some(reason.clone());
                            return;
                        }
                    };
                    let mut scope = l.app.sessions[index].scope.clone();
                    scope.project.clone_from(&group.worktree);
                    if let Err(e) = l.app.validate_projects(&scope, &group.projects) {
                        l.app.sessions[index].error = Some(e);
                        return;
                    }
                    if l.app.sessions[index].scope != scope {
                        l.app.enable_personal_lane(&scope);
                        l.retarget_draft(index, &scope.project);
                        if l.app.sessions[index].scope != scope {
                            return;
                        }
                    }
                    apply(s, index, group.projects.clone());
                },
            )
            .enabled(idle),
        );
        if name == query {
            let key = name.clone();
            items.push(Item::new(
                "delete-group",
                format!("Delete group “{name}”"),
                "",
                move |s, _| {
                    live_mut(s).app.preferences.project_groups.remove(&key);
                },
            ));
        }
    }
    for binding in current {
        let path = &binding.worktree;
        let access = match binding.access {
            Access::Read => "read only",
            Access::Write if provider != Provider::Codex => "provider permissions",
            Access::Write => "read & write",
        };
        let name = crate::checkouts::checkout_label(&l.app, path);
        items.push(
            checkout_item(l, path, format!("{name} · {access}"))
                .current(true)
                .enabled(idle),
        );
    }
    if let Some(host) = machine {
        for (id, checkout) in &l.app.remote.saved.checkouts {
            let path = caelum_core::application::Workspace::member_scope(id, provider).project;
            if l.app.project_machine(&path).ok().flatten().as_ref() != Some(&host)
                || !l.app.can_open_vm_session(id)
                || (provider == Provider::OpenCode
                    && checkout.ssh_machine_id().is_none()
                    && !checkout.opencode_runner)
            {
                continue;
            }
            if path != *primary && !current.iter().any(|p| p.worktree == path) {
                let name = crate::checkouts::checkout_label(&l.app, &path);
                items.push(checkout_item(l, &path, format!("Add {name}…")).enabled(idle));
            }
        }
    } else {
        let id = session.local_id;
        items.push(
            Item::new(
                "open-project-folder",
                "Open another folder…",
                "",
                move |_, tx| {
                    tx.open_folder(
                        rune::FileDialogOptions {
                            title: "Choose a Git checkout".into(),
                            ..Default::default()
                        },
                        move |s: &mut Workspace, result, _| {
                            let l = live_mut(s);
                            if Draft::current(l) != Some(Draft::Session(index))
                                || l.app.sessions[index].local_id != id
                            {
                                return;
                            }
                            match result {
                                Ok(Some(path)) => {
                                    match l.app.open_project_candidate(index, &path) {
                                        Ok(root) => open_access(s, root),
                                        Err(error) => l.app.sessions[index].error = Some(error),
                                    }
                                }
                                Ok(None) => open(s, Kind::Projects),
                                Err(e) => l.app.sessions[index].error = Some(e.to_string()),
                            }
                        },
                    );
                },
            )
            .compact(true)
            .enabled(idle),
        );
        for project in &l.app.projects {
            let path = &project.path;
            if path == primary
                || current.iter().any(|b| b.worktree == *path)
                || l.app.native_checkout(path).is_some()
                || !l.app.checkout_available(path)
            {
                continue;
            }
            items.push(checkout_item(l, path, format!("Add {}…", project.name)).enabled(idle));
        }
    }
    if items.len() == 1 {
        items.push(
            Item::new(
                "no-projects",
                "No other projects open on this machine",
                "",
                |_, _| {},
            )
            .compact(true)
            .enabled(false),
        );
    }
    items
}

fn open_access(s: &mut Workspace, root: String) {
    open(s, Kind::Projects);
    if let Some(menu) = &mut live_mut(s).composer.menu {
        menu.checkout = Some(root);
    }
}

fn checkout_item(l: &Live, path: &str, label: String) -> Item {
    let root = path.to_owned();
    Item::new(
        format!("checkout-{path}"),
        label,
        l.app.checkout_directory(path).into_owned(),
        move |s, _| open_access(s, root.clone()),
    )
}

fn access_items(l: &Live, index: usize, path: &str, current: &[Binding], idle: bool) -> Vec<Item> {
    let mut items = vec![
        Item::new("all-projects", "Back to projects", "", |s, _| {
            open(s, Kind::Projects)
        })
        .compact(true),
    ];
    let name = crate::checkouts::checkout_label(&l.app, path);
    let provider = l.app.sessions[index].scope.provider;
    let detail = l.app.checkout_directory(path);
    if current.iter().any(|b| b.worktree == path) {
        let mut next = current.to_vec();
        next.retain(|b| b.worktree != path);
        items.push(
            Item::new(
                "remove-checkout",
                format!("Remove {name}"),
                detail.to_string(),
                move |s, _| apply(s, index, next.clone()),
            )
            .enabled(idle),
        );
    }
    if l.app.checkout_available(path) || l.app.native_checkout(path).is_some() {
        for (access, label) in [(Access::Write, "Read & write"), (Access::Read, "Read only")] {
            if provider != Provider::Codex && access == Access::Read {
                continue;
            }
            let label = if provider == Provider::Codex {
                label
            } else {
                "Provider permissions"
            };
            let mut next = current.to_vec();
            if let Some(existing) = next.iter_mut().find(|p| p.worktree == *path) {
                if existing.access == access {
                    continue;
                }
                existing.access = access;
            } else {
                next.push(Binding {
                    worktree: path.into(),
                    access,
                });
            }
            items.push(
                Item::new(
                    format!("bind-{label}-{path}"),
                    format!("{label} · {name}"),
                    detail.to_string(),
                    move |s, _| {
                        apply(s, index, next.clone());
                        open(s, Kind::Projects);
                    },
                )
                .enabled(idle),
            );
        }
        if l.app
            .native_checkout(path)
            .is_none_or(|c| c.ssh_machine_id().is_some())
            && (l.app.native_checkout(path).is_some() || l.app.group_path(path) == path)
            && !current.iter().any(|b| b.worktree == path)
        {
            let root = path.to_owned();
            items.push(
                Item::new(
                    format!("isolate-{path}"),
                    format!("New writable worktree · {name}"),
                    detail.to_string(),
                    move |s, _| {
                        live_mut(s)
                            .app
                            .enable_personal_lane(&caelum_core::application::Scope {
                                project: root.clone(),
                                provider,
                            });
                        crate::worktree::additional(s, root.clone(), index);
                    },
                )
                .enabled(idle),
            );
        }
    }
    items
}
