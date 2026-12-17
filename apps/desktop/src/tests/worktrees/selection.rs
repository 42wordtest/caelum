use super::*;
use caelum_core::application::{Command, Task};

#[test]
fn bulk_delete_only_submits_selected_managed_paths_after_confirmation() {
    let mut rt = design_runtime("sidebar-worktrees-many", (800., 620.));
    rt.update(|s, _| crate::checkouts::manage(s, "/projects/caelum".into()));
    advance(&mut rt, 0.3);
    let first = crate::code_view::source_key("/projects/caelum-native", "select-worktree");
    click(&mut rt, &first);
    click(&mut rt, "worktrees-select-all");
    assert!(!element(&rt, "worktrees-delete").focusable);
    click(&mut rt, "worktrees-clear");
    for path in ["/projects/caelum-task-0", "/projects/caelum-task-1"] {
        let key = crate::code_view::source_key(path, "select-worktree");
        reveal(&mut rt, &key);
        click(&mut rt, &key);
    }
    reveal(&mut rt, "worktrees-delete");
    assert!(element(&rt, "worktrees-delete").focusable);
    click(&mut rt, "worktrees-delete");
    let app = &mut rt.state.live.as_mut().unwrap().app;
    assert!(
        !app.commands()
            .iter()
            .any(|(_, c)| matches!(c, Command::Task(Task::RemoveWorktree { .. })))
    );
    click(&mut rt, "worktrees-delete");
    let mut removed: Vec<_> = rt
        .state
        .live
        .as_mut()
        .unwrap()
        .app
        .commands()
        .into_iter()
        .filter_map(|(_, command)| match command {
            Command::Task(Task::RemoveWorktree {
                path,
                discard: None,
                ..
            }) => Some(path),
            _ => None,
        })
        .collect();
    removed.sort();
    assert_eq!(
        removed,
        ["/projects/caelum-task-0", "/projects/caelum-task-1"]
    );
}
