use caelum_core::application::{Entry, EntryKind};

pub(super) fn scene(state: &mut crate::Workspace) {
    let session = &mut state.live.as_mut().unwrap().app.sessions[0];
    session.title = "Restore the selected tab".into();
    session.remote_id = Some("handoff-preview".into());
    session.conversation.entries = vec![
        Entry::new(
            "1".into(),
            EntryKind::User,
            "Restore the selected tab when reopening a project.".into(),
            true,
        ),
        Entry::new(
            "2".into(),
            EntryKind::Assistant,
            "We chose a per-worktree preference.\nShould archived tabs be restored?".into(),
            true,
        ),
    ];
    crate::panels::handoff::open(state, 0);
}
