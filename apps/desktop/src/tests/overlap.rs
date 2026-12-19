use super::*;

#[test]
fn overlap_links_follow_the_session_and_preserve_drafts() {
    let mut rt = design_runtime("overlapping-edits", (800., 620.));
    fill(&mut rt, "live-draft-0", "Keep drafting");
    let link = element(&rt, "edit-overlap-1");
    assert!(link.visible[2] >= link.rect[2] - 1.);
    assert!(rt.find("edit-overlaps").is_none());
    click(&mut rt, "edit-overlap-1");
    advance(&mut rt, 0.3);
    let l = rt.state.live.as_ref().unwrap();
    assert_eq!(l.app.selected, Some(1));
    assert_eq!(l.drafts[0].text, "Keep drafting");
    assert!(rt.find("edit-overlap-0").is_some());
    rt.update(|s, _| {
        s.live.as_mut().unwrap().app.sessions[0]
            .conversation
            .settle()
    });
    advance(&mut rt, 0.2);
    assert!(rt.find("edit-overlap-0").is_none());
}

#[test]
fn overlapping_files_share_one_expandable_warning() {
    let mut rt = design_runtime("overlapping-edits-many", (800., 620.));
    assert!(rt.find("edit-overlap-1").is_none());
    click(&mut rt, "edit-overlaps");
    advance(&mut rt, 0.2);
    for key in ["edit-overlap-1", "edit-overlap-2"] {
        let link = element(&rt, key);
        assert!(link.visible[3] >= link.rect[3] - 1.);
    }
    click(&mut rt, "edit-overlap-2");
    advance(&mut rt, 0.2);
    assert_eq!(rt.state.live.as_ref().unwrap().app.selected, Some(2));
    assert!(rt.find("edit-overlaps").is_none());
    assert!(rt.find("edit-overlap-0").is_some());
}
