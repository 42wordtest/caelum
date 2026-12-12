use super::*;
use crate::live::live_mut;
use caelum_core::application::{Attachment, Provider};
use serde_json::json;

fn row_has(rt: &Runtime<Workspace>, index: usize, value: &str) -> bool {
    find_row_text(rt, index, value).is_some()
}

#[test]
fn narrow_rows_keep_the_project_and_queue_and_move_the_branch_to_hover() {
    let mut rt = design_runtime("sidebar-worktrees", (800., 620.));
    rt.update(|s, _| s.sidebar.set_width(200.));
    advance(&mut rt, 0.3);
    let app = &crate::live::live(&rt.state).app;
    let index = app
        .sessions
        .iter()
        .position(|s| !s.queue.is_empty())
        .unwrap();
    let branch = app.session_branch(&app.sessions[index]).unwrap().to_owned();
    assert!(!row_has(&rt, index, &branch));
    assert!(!row_text(&rt, index, "caelum").text_cut);
    let queue = row_text(&rt, index, "1 queued");
    let actions = element(&rt, &format!("session-actions-{index}"));
    assert!(!queue.text_cut && queue.rect[0] + queue.rect[2] <= actions.rect[0]);
    let row = element(&rt, &format!("live-session-{index}"));
    rt.pointer_move(row.rect[0] + 14., row.rect[1] + 14.);
    advance(&mut rt, 1.);
    assert!(rt.help_tooltip().unwrap().0.contains(&branch));
}

#[test]
fn pr_branch_yields_to_status_and_never_borrows_a_different_checkout_branch() {
    let mut rt = design_runtime("session-feed", (800., 620.));
    let branch = "fix/editor-focus";
    let pr = element(&rt, "session-pull-request-3");
    let label = row_text(&rt, 3, branch);
    let actions = element(&rt, "session-actions-3");
    assert!(pr.rect[0] + pr.rect[2] <= label.rect[0]);
    assert!(label.rect[0] + label.rect[2] <= actions.rect[0]);
    assert!(label.visible[2] > 64.);
    assert!(!row_has(&rt, 4, "feat/homepage"));
    assert!(!row_text(&rt, 4, "Unread").text_cut);

    rt.update(|s, _| s.sidebar.set_width(200.));
    advance(&mut rt, 0.3);
    assert!(!row_has(&rt, 3, branch));
    let (x, y) = rt.find("session-pull-request-3").unwrap();
    rt.pointer_move(x, y);
    advance(&mut rt, 1.);
    assert!(rt.help_tooltip().unwrap().0.contains(branch));

    rt.update(|s, _| {
        s.sidebar.set_width(300.);
        let app = &mut live_mut(s).app;
        let checkout = app.services.checkouts.get_mut("/projects/rune").unwrap();
        checkout.git.as_mut().unwrap().branch = Some("unrelated".into());
        app.services.revision += 1;
    });
    advance(&mut rt, 0.3);
    assert!(!row_has(&rt, 3, "unrelated") && !row_has(&rt, 3, branch));
    assert!(
        element(&rt, "live-session-3")
            .description
            .unwrap()
            .contains("unrelated")
    );
    click(&mut rt, "session-pull-request-3");
    assert!(
        crate::live::live(&rt.state)
            .panels
            .review
            .as_ref()
            .unwrap()
            .1
            .ends_with("/42")
    );
}

#[test]
fn background_queue_counts_both_lanes_and_keeps_activity_on_the_indicator() {
    let mut rt = design_runtime("session-feed-details", (800., 620.));
    assert!(!row_text(&rt, 4, "Reading…").text_cut);
    assert!(!row_text(&rt, 1, "2 queued").text_cut);
    rt.update(|s, _| {
        s.sidebar.set_width(200.);
        let session = &mut live_mut(s).app.sessions[1];
        session.inbox.snapshot(
            session.inbox.revision,
            &[json!({
                "id":"queued", "type":"user", "payload":{"text":"A private follow-up"}
            })],
        );
        session.conversation.apply(
            Provider::Codex,
            "item/started",
            &json!({
                "item":{"id":"edit", "type":"fileChange", "changes":[]}
            }),
        );
    });
    advance(&mut rt, 0.3);
    let queue = row_text(&rt, 1, "3 queued");
    assert!(!queue.text_cut);
    let row = element(&rt, "live-session-1");
    rt.pointer_move(row.rect[0] + 14., row.rect[1] + 14.);
    advance(&mut rt, 1.);
    let (help, _) = rt.help_tooltip().unwrap();
    for detail in ["Codex", "GPT-5.4", "Patch…", "3 queued"] {
        assert!(help.contains(detail), "missing {detail}: {help}");
        assert!(row.description.as_ref().unwrap().contains(detail));
    }
    assert!(!help.contains("private"));
    click_row(&mut rt, "live-session-1");
    assert!(!row_has(&rt, 1, "3 queued"));
    assert!(!row_text(&rt, 1, "Editing…").text_cut);
}

#[test]
fn a_draft_follows_its_session_and_includes_attachment_only_messages() {
    let mut rt = design_runtime("session-feed", (800., 620.));
    fill(&mut rt, "live-draft-0", "Keep the draft private");
    assert!(!row_has(&rt, 0, "Draft"));
    click_row(&mut rt, "live-session-1");
    assert!(!row_text(&rt, 0, "Draft").text_cut);
    assert!(
        !element(&rt, "live-session-0")
            .description
            .unwrap()
            .contains("private")
    );
    click_row(&mut rt, "live-session-0");
    fill(&mut rt, "live-draft-0", "  \n ");
    click_row(&mut rt, "live-session-1");
    assert!(!row_has(&rt, 0, "Draft"));
    rt.update(|s, _| {
        live_mut(s).app.sessions[0]
            .attachments
            .push(Attachment::new(
                "file.rs".into(),
                "fn main() {}".into(),
                None,
                false,
            ));
    });
    advance(&mut rt, 0.2);
    assert!(row_has(&rt, 0, "Draft"));
    rt.update(|s, _| live_mut(s).app.sessions[0].unread = true);
    advance(&mut rt, 0.2);
    assert!(row_has(&rt, 0, "Unread") && !row_has(&rt, 0, "Draft"));
}
