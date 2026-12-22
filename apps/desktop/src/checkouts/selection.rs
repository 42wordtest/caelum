use super::*;

#[derive(Default)]
pub(super) struct Selection {
    paths: HashSet<String>,
    confirming: Vec<String>,
}

pub(super) fn checkbox(s: &Workspace, k: &Kit, tree: &GitWorktree) -> El {
    let path = tree.path.clone();
    rune_kit::Checkbox::new(live(s).checkouts.selection.paths.contains(&path))
        .on_toggle(move |s: &mut Workspace| {
            let selection = &mut live_mut(s).checkouts.selection;
            selection.confirming.clear();
            if !selection.paths.remove(&path) {
                selection.paths.insert(path.clone());
            }
        })
        .build(k)
        .label(format!("Select worktree {}", name(tree)))
        .key(crate::code_view::source_key(&tree.path, "select-worktree"))
}

pub(super) fn toolbar(
    s: &Workspace,
    k: &Kit,
    project: &str,
    trees: &[&GitWorktree],
    scoped: bool,
) -> Option<El> {
    let l = live(s);
    let selection = &l.checkouts.selection;
    let paths: Vec<_> = trees
        .iter()
        .filter(|tree| selection.paths.contains(&tree.path))
        .map(|tree| tree.path.clone())
        .collect();
    let count = paths.len();
    if count == 0 {
        return None;
    }
    let key = |name: &str| {
        if scoped {
            name.to_owned()
        } else {
            crate::code_view::source_key(project, name)
        }
    };
    let confirming = selection.confirming == paths;
    let blocker = l.app.bulk_removal_blocker(project, &paths);
    let finished: HashSet<_> = trees
        .iter()
        .filter(|tree| {
            lifecycle::lifecycle(&l.app, project, &tree.path)
                .and_then(lifecycle::finished_status)
                .is_some()
        })
        .map(|tree| tree.path.clone())
        .collect();
    let can_select_finished =
        !finished.is_empty() && !finished.iter().all(|path| selection.paths.contains(path));
    let project_paths: HashSet<_> = trees.iter().map(|tree| tree.path.clone()).collect();
    let project = project.to_owned();
    let copy = paths.join("\n");
    Some(
        row()
            .w_full()
            .center_y()
            .flex_wrap()
            .gap(4.)
            .child(ui::caption(format!("{count} selected"), k).grow(1.))
            .children(can_select_finished.then(|| {
                ui::Button::new("Select finished")
                    .variant(ButtonVariant::GhostMuted)
                    .on_press(move |s: &mut Workspace| {
                        let selection = &mut live_mut(s).checkouts.selection;
                        selection.paths.extend(finished.iter().cloned());
                        selection.confirming.clear();
                    })
                    .build(k)
                    .key(key("worktrees-select-finished"))
            }))
            .children((count < trees.len()).then(|| {
                let all = project_paths.clone();
                ui::Button::new("Select all")
                    .variant(ButtonVariant::GhostMuted)
                    .on_press(move |s: &mut Workspace| {
                        let selection = &mut live_mut(s).checkouts.selection;
                        selection.paths.extend(all.iter().cloned());
                        selection.confirming.clear();
                    })
                    .build(k)
                    .key(key("worktrees-select-all"))
            }))
            .child(
                ui::Button::new("Clear")
                    .variant(ButtonVariant::GhostMuted)
                    .on_press(move |s: &mut Workspace| {
                        let selection = &mut live_mut(s).checkouts.selection;
                        selection.paths.retain(|p| !project_paths.contains(p));
                        selection.confirming.clear();
                    })
                    .build(k)
                    .key(key("worktrees-clear")),
            )
            .child({
                let copy_key = key("worktrees-copy");
                let copied = s.copy_feedback.is_active(&copy_key, s.clock);
                let feedback_key = copy_key.clone();
                ui::Button::new(if copied { "Copied" } else { "Copy paths" })
                    .variant(ButtonVariant::GhostMuted)
                    .on_press_tx(move |s: &mut Workspace, tx: &mut rune::Tx| {
                        crate::copy_feedback::text(s, tx, feedback_key.clone(), copy.clone());
                    })
                    .build(k)
                    .key(copy_key)
            })
            .child(
                ui::Button::new(if confirming {
                    "Confirm delete"
                } else {
                    "Delete…"
                })
                .variant(if confirming {
                    ButtonVariant::Danger
                } else {
                    ButtonVariant::GhostMuted
                })
                .disabled(blocker.is_some())
                .on_press(move |s: &mut Workspace| {
                    let l = live_mut(s);
                    if !confirming {
                        l.checkouts.selection.confirming.clone_from(&paths);
                        return;
                    }
                    if l.app.bulk_removal_blocker(&project, &paths).is_some() {
                        return;
                    }
                    l.checkouts.selection.paths.retain(|p| !paths.contains(p));
                    l.checkouts.selection.confirming.clear();
                    for path in &paths {
                        l.app.task(Task::RemoveWorktree {
                            project: project.clone(),
                            path: path.clone(),
                            discard: None,
                        });
                    }
                })
                .build(k)
                .help(blocker.unwrap_or("Delete selected worktrees and keep their branches"))
                .key(key("worktrees-delete")),
            ),
    )
}
