use super::*;
use crate::live::{live, live_mut};
use caelum_core::remote::Phase;

#[test]
fn mixed_split_focus_selects_the_draft_and_transport_together() {
    for orientation in [
        crate::split::SplitOrientation::Vertical,
        crate::split::SplitOrientation::Horizontal,
    ] {
        let mut rt = design_runtime("", (1440., 950.));
        rt.update(|s, _| crate::remote::scene(s, "remote-model-draft"));
        advance(&mut rt, 0.3);
        fill(&mut rt, "remote-draft-checkout-example", "Send on Boat");
        rt.update(|s, _| crate::split::open_session(s, 0, orientation));
        advance(&mut rt, 0.3);
        assert_eq!(crate::split::composer_target(live(&rt.state)), Some(0));
        fill(&mut rt, "live-draft-0", "Keep this local");
        click(&mut rt, "split-target-primary");
        advance(&mut rt, 0.2);
        assert_eq!(
            crate::completion::editor(&rt.state).unwrap().text,
            "Send on Boat"
        );
        key(&mut rt, Key::Enter, Mods::default());
        let l = live_mut(&mut rt.state);
        assert!(l.app.commands().iter().any(|(_, cmd)| matches!(cmd, Command::Remote(Operation::Prompt(_, p)) if p.text == "Send on Boat")));
        assert_eq!(l.drafts[0].text, "Keep this local");
        click(&mut rt, "split-target-secondary");
        advance(&mut rt, 0.2);
        assert_eq!(
            crate::completion::editor(&rt.state).unwrap().text,
            "Keep this local"
        );
    }
}

#[test]
fn managed_file_snapshots_follow_the_thread_through_submission_and_rejection() {
    use crate::composer::chrome::Draft;
    use caelum_core::application::Attachment;
    let mut rt = design_runtime("", (800., 620.));
    rt.update(|s, _| crate::remote::scene(s, "remote-model-draft"));
    advance(&mut rt, 0.2);
    let file = Attachment::new("src/main.rs".into(), "fn main() {}".into(), None, false);
    let chip = format!("composer-attachment-{}", file.id);
    rt.update(|s, _| {
        let l = live_mut(s);
        assert!(Draft::for_file(l, "/projects/caelum").is_none());
        let project = "boat://checkout/checkout-example";
        let owner = Draft::for_file(l, project).unwrap();
        owner.attach_snapshot(l, project, file.clone());
    });
    advance(&mut rt, 0.2);
    assert!(rt.find(&chip).is_some());
    fill(&mut rt, "remote-draft-checkout-example", "Review this");
    key(&mut rt, Key::Enter, Mods::default());
    let commands = live_mut(&mut rt.state).app.commands();
    let (request, prompt) = commands
        .into_iter()
        .find_map(|(req, cmd)| match cmd {
            Command::Remote(Operation::Prompt(_, prompt)) => Some((req, prompt)),
            _ => None,
        })
        .unwrap();
    let (message, snapshots) = caelum_core::application::split_context(&prompt.text);
    assert_eq!(message, "Review this");
    assert_eq!(snapshots, [file]);
    rt.update(|s, _| {
        live_mut(s).app.apply(Event::Completed(
            request,
            Ok(Reply::Remote(Outcome::Rejected("Unavailable".into()))),
        ))
    });
    advance(&mut rt, 0.2);
    assert!(rt.find(&chip).is_some());
    assert_eq!(crate::completion::editor(&rt.state).unwrap().text, message);
}

#[test]
fn same_machine_thread_switch_is_not_a_stream_delta_or_a_submission_target() {
    let mut rt = design_runtime("", (800., 620.));
    rt.update(|s, _| crate::remote::scene(s, "remote-working"));
    advance(&mut rt, 0.2);
    let l = live_mut(&mut rt.state);
    let owner = l.focused_session().unwrap();
    let id = "checkout-example";
    let before = l.stream_snapshot();
    let thread = &mut l.app.remote.saved.checkouts.get_mut(id).unwrap().thread;
    let tail = thread.lines.last_mut().unwrap();
    tail.partial = true;
    tail.text.push_str(" more");
    assert!(l.stream_progressed(&before, false));
    let before = l.stream_snapshot();
    let thread = &mut l.app.remote.saved.checkouts.get_mut(id).unwrap().thread;
    thread.local_id = Some("another-thread".into());
    thread.lines.last_mut().unwrap().text.push_str(" newer");
    assert!(!l.stream_progressed(&before, false));
    assert!(!owner.working(&l.app));
    l.app.commands();
    owner.cancel(&mut l.app);
    assert!(!owner.submit(&mut l.app, "stale").unwrap());
    assert!(l.app.commands().is_empty());
}

#[test]
fn transcript_file_links_resolve_against_the_machine_root_only() {
    for scene in ["native-connected", "remote-model-draft"] {
        let mut rt = design_runtime("", (800., 620.));
        rt.update(|s, _| crate::remote::scene(s, scene));
        advance(&mut rt, 0.2);
        let owner = live(&rt.state).app.selected_feed_session().unwrap();
        let project = "boat://checkout/checkout-example";
        rt.update(|s, tx| {
            crate::panels::open_chat_link(
                s,
                &owner,
                "file:///home/user/project/src/main.rs#L8",
                tx,
            );
            crate::panels::open_chat_link(s, &owner, "/home/user/project-other/main.rs", tx);
            crate::panels::open_chat_link(s, &owner, "/home/user/project/../outside.rs", tx);
        });
        let l = live(&rt.state);
        assert_eq!(
            l.panels.pending_line,
            Some((project.into(), "src/main.rs".into(), 8)),
            "{scene}"
        );
        assert_eq!(
            l.app.services.checkouts[project].selected_file.as_deref(),
            Some("src/main.rs")
        );
        assert!(rt.state.inspector.is_open());
    }
}

#[test]
fn local_native_and_managed_drafts_share_keyboard_and_editor_layout() {
    for size in [(800., 620.), (1320., 850.)] {
        let mut heights = vec![];
        for scene in ["composer-empty", "native-connected", "remote-model-draft"] {
            let mut rt = design_runtime("composer-empty", size);
            if scene != "composer-empty" {
                rt.update(|s, _| crate::remote::scene(s, scene));
            }
            advance(&mut rt, 0.2);
            let field = live(&rt.state).app.selected.map_or_else(
                || "remote-draft-checkout-example".to_owned(),
                |i| format!("live-draft-{i}"),
            );
            fill(&mut rt, &field, "First line");
            key(
                &mut rt,
                Key::Enter,
                Mods {
                    shift: true,
                    ..Mods::default()
                },
            );
            advance(&mut rt, 0.2);
            assert_eq!(
                crate::completion::editor(&rt.state).unwrap().text,
                "First line\n",
                "{scene}"
            );
            let editor = element(&rt, "composer-editor");
            heights.push(editor.rect[3]);
            assert!(editor.visible[3] >= editor.rect[3] - 1., "{scene}");
            key(&mut rt, Key::Enter, Mods::default());
            assert!(
                crate::completion::editor(&rt.state)
                    .unwrap()
                    .text
                    .is_empty(),
                "{scene}"
            );
            assert!(element(&rt, &field).focused, "{scene}");
        }
        assert!(
            heights.iter().all(|h| (h - heights[0]).abs() < 1.),
            "{heights:?}"
        );
    }
}

#[test]
fn stopped_machine_cannot_submit_with_enter_even_when_checkout_is_still_ready() {
    let mut rt = design_runtime("", (800., 620.));
    rt.update(|s, _| crate::remote::scene(s, "remote-model-draft"));
    advance(&mut rt, 0.2);
    fill(&mut rt, "remote-draft-checkout-example", "Keep this draft");
    rt.update(|s, _| {
        let app = &mut live_mut(s).app;
        let c = app
            .remote
            .saved
            .checkouts
            .get_mut("checkout-example")
            .unwrap();
        let Phase::Ready { machine, .. } = &mut c.phase else {
            panic!()
        };
        machine.state = "stopped".into();
    });
    advance(&mut rt, 0.2);
    assert!(rt.find("remote-send").is_none());
    key(&mut rt, Key::Enter, Mods::default());
    let app = &mut live_mut(&mut rt.state).app;
    assert_eq!(
        app.remote.saved.checkouts["checkout-example"].thread.draft,
        "Keep this draft"
    );
    assert!(
        !app.commands()
            .iter()
            .any(|(_, cmd)| matches!(cmd, Command::Remote(Operation::Prompt(..))))
    );
}
