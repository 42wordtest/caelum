use super::*;
use caelum_core::application::{
    Command, Entry, EntryKind, Event, Provider, Reply, SessionKey, Summary, Task, TaskReply,
};
use caelum_protocol::{GitFileDiff, GitFileStatus, GitRepositoryStatus};

fn diff(value: &str) -> GitFileDiff {
    GitFileDiff {
        path: "config.toml".into(),
        staged: String::new(),
        unstaged: format!("+name = \"{value}\""),
        untracked: String::new(),
    }
}

#[test]
fn handoff_sends_only_reviewed_worktree_context_to_another_provider() {
    let mut rt = live_runtime_size((800., 620.));
    rt.update(|s, _| {
        let app = &mut crate::live::live_mut(s).app;
        let source = &mut app.sessions[0];
        source.remote_id = Some("thread".into());
        source.conversation.entries = vec![
            Entry::new(
                "excluded".into(),
                EntryKind::User,
                "Omitted message".into(),
                true,
            ),
            Entry::new(
                "goal".into(),
                EntryKind::User,
                "Rename the package".into(),
                true,
            ),
            Entry::new(
                "question".into(),
                EntryKind::Assistant,
                "Keep the alias?".into(),
                true,
            ),
        ];
        for (project, value) in [
            ("/project", "selected"),
            ("/other", "foreign"),
            ("/project-wt", "sibling"),
        ] {
            let checkout = app.services.checkouts.entry(project.into()).or_default();
            checkout.git = Some(GitRepositoryStatus {
                project_path: project.into(),
                repository_root: Some(project.into()),
                branch: Some("feature".into()),
                changes: vec![GitFileStatus {
                    path: "config.toml".into(),
                    index_status: " ".into(),
                    worktree_status: "M".into(),
                    modified_at: None,
                    revision: "1".into(),
                }],
            });
            checkout.diffs.insert("config.toml".into(), diff(value));
        }
    });
    fill(&mut rt, "live-draft-0", "Existing draft");
    fill(&mut rt, "live-draft-0", "/handoff");
    key(&mut rt, Key::Enter, Mods::default());
    advance(&mut rt, 0.3);
    click(&mut rt, "handoff-item-0-0");
    click(&mut rt, "handoff-group-1");
    reveal(&mut rt, "handoff-item-1-0");
    click(&mut rt, "handoff-item-1-0");
    rt.update(|s, _| {
        let app = &mut crate::live::live_mut(s).app;
        let request = app
            .commands()
            .into_iter()
            .find_map(|(id, command)| match command {
                Command::Task(Task::Diff { project, path })
                    if project == "/project" && path == "config.toml" =>
                {
                    Some(id)
                }
                _ => None,
            })
            .unwrap();
        app.active_project = Some("/other".into());
        app.apply(Event::Completed(
            request,
            Ok(Reply::Task(TaskReply::Diff(diff("selected")))),
        ));
    });
    advance(&mut rt, 0.1);
    click(&mut rt, "handoff-generate");
    let document = element(&rt, "handoff-editor").text.unwrap();
    assert!(
        document.contains("Keep the alias?")
            && document.contains("selected")
            && !document.contains("Omitted message"),
        "{document}"
    );
    let reviewed = document.replace("Keep the alias?", "My edited note");
    fill(&mut rt, "handoff-editor", &reviewed);
    rt.update(|s, _| {
        let app = &mut crate::live::live_mut(s).app;
        app.sessions[0].conversation.entries[0].text = "Late message".into();
        app.services
            .checkouts
            .get_mut("/project")
            .unwrap()
            .diffs
            .clear();
    });
    click(&mut rt, "handoff-back");
    click(&mut rt, "handoff-generate");
    click(&mut rt, "handoff-provider-OpenCode");
    click(&mut rt, "handoff-start");
    advance(&mut rt, 0.3);
    let l = crate::live::live_mut(&mut rt.state);
    assert_eq!(l.drafts[0].text, "Existing draft");
    assert_eq!(l.drafts[3].text, reviewed);
    assert!(
        !l.app
            .commands()
            .iter()
            .any(|(_, c)| matches!(c, Command::Start(..) | Command::Send(..)))
    );
    click(&mut rt, "live-draft-3");
    key(&mut rt, Key::Enter, Mods::default());
    let app = &mut crate::live::live_mut(&mut rt.state).app;
    let (request, scope) = app
        .commands()
        .into_iter()
        .find_map(|(id, c)| match c {
            Command::Start(scope, _) => Some((id, scope)),
            _ => None,
        })
        .unwrap();
    assert_eq!(scope.project, "/project");
    assert_eq!(scope.provider, Provider::OpenCode);
    let key = SessionKey {
        scope,
        id: "destination".into(),
    };
    app.apply(Event::Completed(
        request,
        Ok(Reply::Session(Summary {
            key: key.clone(),
            title: "Destination".into(),
            working: false,
            updated_at: None,
            parent_id: None,
            options: Default::default(),
        })),
    ));
    let sent = app
        .commands()
        .into_iter()
        .find_map(|(_, c)| match c {
            Command::Send(target, prompt, ..) if target == key => Some(prompt),
            _ => None,
        })
        .unwrap();
    assert_eq!(sent, reviewed);
    for excluded in ["foreign", "sibling", "Keep the alias?", "Late message"] {
        assert!(!sent.contains(excluded));
    }
}

#[test]
fn cancelling_a_background_session_handoff_keeps_the_current_session() {
    let mut rt = live_runtime();
    rt.update(|s, _| {
        crate::live::live_mut(s).app.sessions[1].remote_id = Some("other".into());
    });
    secondary(&mut rt, "live-session-1");
    choose_context(&mut rt, "Create handoff…");
    assert!(rt.find("handoff-generate").is_some());
    key(&mut rt, Key::Escape, Mods::default());
    advance(&mut rt, 0.3);
    let l = crate::live::live(&rt.state);
    assert!(l.panels.overlay().is_none());
    assert_eq!(l.app.selected, Some(0));
    assert_eq!(l.app.sessions.len(), 3);
}
