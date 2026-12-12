use super::*;
use crate::live::live_mut;
use caelum_core::application::{Entry, EntryKind};

fn reply(id: &str, text: &str) -> Entry {
    Entry::new(id.into(), EntryKind::Assistant, text.into(), true)
}

fn leave(rt: &mut Runtime<Workspace>) {
    rt.update(|s, _| crate::live::select_session(s, 1));
    advance(rt, 0.3);
}

fn resume(rt: &mut Runtime<Workspace>) {
    rt.update(|s, _| crate::live::select_session(s, 0));
    advance(rt, 0.4);
}

#[test]
fn returning_from_the_end_lands_on_the_first_unseen_reply_even_with_many_new_rows() {
    let mut rt = live_runtime_size((800., 620.));
    rt.update(|s, _| {
        live_mut(s).app.sessions[0].conversation.entries = vec![reply("seen", "Before switching")];
    });
    advance(&mut rt, 0.2);
    leave(&mut rt);
    rt.update(|s, _| {
        let history = &mut live_mut(s).app.sessions[0].conversation.entries;
        history.insert(0, reply("older", "Loaded more history"));
        history.extend((0..45).map(|n| reply(&format!("new-{n}"), "New reply")));
    });
    resume(&mut rt);
    let marker = element(&rt, "new-since");
    assert!(marker.path.contains("live-entry-0-new-0"));
    assert!(marker.visible[3] >= marker.rect[3] - 1.);
    assert_eq!(rt.scroll_at_bottom("live-transcript-0"), Some(false));
    assert_eq!(
        element(&rt, "live-jump-latest-0").label.as_deref(),
        Some("Jump to Latest")
    );
    click(&mut rt, "live-jump-latest-0");
    advance(&mut rt, 1.);
    assert_eq!(rt.scroll_at_bottom("live-transcript-0"), Some(true));
    assert!(rt.find("new-since").is_none());
    leave(&mut rt);
    resume(&mut rt);
    assert!(rt.find("new-since").is_none());
}

#[test]
fn older_reading_anchor_wins_until_new_activity_is_chosen() {
    let mut rt = live_runtime_size((800., 620.));
    rt.update(|s, _| {
        live_mut(s).app.sessions[0].conversation.entries = (0..50)
            .map(|i| reply(&format!("old-{i}"), "Previously read."))
            .collect();
    });
    advance(&mut rt, 0.5);
    rt.update(|_, tx| tx.scroll_key_to("live-entry-0-old-12", 36.));
    advance(&mut rt, 0.4);
    let before = element(&rt, "live-entry-0-old-12").rect[1];
    leave(&mut rt);
    rt.update(|s, _| {
        live_mut(s).app.sessions[0]
            .conversation
            .entries
            .push(reply("new", &"New paragraph.\n\n".repeat(80)));
    });
    resume(&mut rt);
    assert!((element(&rt, "live-entry-0-old-12").rect[1] - before).abs() < 2.);
    assert_eq!(
        element(&rt, "live-jump-latest-0").label.as_deref(),
        Some("Jump to New activity")
    );
    click(&mut rt, "live-jump-latest-0");
    advance(&mut rt, 0.4);
    let marker = element(&rt, "new-since");
    assert!(marker.visible[3] >= marker.rect[3] - 1.);
    let (x, y) = rt.find("live-transcript-0").unwrap();
    rt.wheel(x, y, -10000.);
    advance(&mut rt, 4.6);
    assert!(rt.state.live.as_ref().unwrap().catchup.local(0).is_none());
}

#[test]
fn only_unseen_reply_content_gets_a_boundary_in_a_streaming_session() {
    let mut rt = live_runtime_size((1512., 950.));
    rt.update(|s, _| {
        let l = live_mut(s);
        l.app.preferences.peaceful_mode = true;
        l.app.sessions[0].conversation.entries = vec![Entry::new(
            "partial".into(),
            EntryKind::Assistant,
            "In progress".into(),
            false,
        )];
    });
    advance(&mut rt, 0.3);
    leave(&mut rt);
    rt.update(|s, _| {
        live_mut(s).app.sessions[0]
            .conversation
            .entries
            .insert(0, reply("prior", "Older history"));
    });
    resume(&mut rt);
    assert!(rt.find("new-since").is_none());
    leave(&mut rt);
    rt.update(|s, _| {
        live_mut(s).app.sessions[0].conversation.entries[1]
            .text
            .push_str(" and more");
    });
    resume(&mut rt);
    assert!(
        element(&rt, "new-since")
            .path
            .contains("live-entry-0-partial")
    );
    advance(&mut rt, 4.2);
    assert!(rt.find("new-since").is_none());
}

#[test]
fn returning_to_the_window_marks_only_the_pane_that_received_a_reply() {
    use crate::split::{self, SplitOrientation::Vertical};
    let mut rt = live_runtime_size((1512., 982.));
    rt.update(|s, _| {
        for session in &mut live_mut(s).app.sessions[..2] {
            session.conversation.entries = vec![reply("seen", "Earlier reply")];
        }
        split::open_session(s, 1, Vertical);
    });
    advance(&mut rt, 0.4);
    rt.update(|s, _| live_mut(s).app.window_background = true);
    advance(&mut rt, 0.2);
    rt.update(|s, _| {
        live_mut(s).app.sessions[1]
            .conversation
            .entries
            .extend((0..35).map(|i| reply(&format!("update-{i}"), "Update in the second pane.")));
    });
    advance(&mut rt, 0.4);
    rt.update(|s, _| live_mut(s).app.window_background = false);
    advance(&mut rt, 0.5);
    let marker = element(&rt, "new-since");
    assert!(
        marker.path.contains("split-entry-1-update-0"),
        "{}",
        marker.path
    );
    assert!(marker.visible[3] >= marker.rect[3] - 1.);
    assert!(crate::live::live(&rt.state).catchup.local(0).is_none());
    assert_eq!(rt.scroll_at_bottom("live-transcript-0"), Some(true));
    click(&mut rt, "split-jump-latest-1");
    advance(&mut rt, 0.6);
    assert_eq!(rt.scroll_at_bottom("split-transcript-1"), Some(true));
    assert!(rt.find("new-since").is_none());
}
