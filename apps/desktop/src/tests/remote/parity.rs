use super::*;
use crate::live::{live, live_mut};
use caelum_core::remote::Phase;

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
