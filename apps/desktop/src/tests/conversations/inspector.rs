use super::*;

#[test]
fn wide_overview_previews_a_selection_and_restores_metrics_without_leaving_the_list() {
    let mut rt = design_runtime("conversation-overview", (1600., 950.));
    let rail = element(&rt, "overview-rail");
    let list = element(&rt, "overview-scroll");
    assert!(list.rect[0] + list.rect[2] <= rail.rect[0]);
    assert!(rt.find("overview-statistics").is_some());
    click(&mut rt, "overview-session-1");
    advance(&mut rt, 0.2);
    assert_eq!(live(&rt.state).panels.screen, Screen::Overview);
    assert!(tile_shows(
        &rt,
        "overview-preview",
        live(&rt.state).app.sessions[1].display_title()
    ));
    click(&mut rt, "overview-summary-toggle");
    assert!(rt.find("overview-statistics").is_some());
    click(&mut rt, "overview-tab-prs");
    fill(&mut rt, "overview-search", "rune #42");
    assert!(tile_shows(&rt, "overview-prs", "+124"));
    assert!(tile_shows(&rt, "overview-preview", "Desktop"));
    click(&mut rt, "overview-preview-open");
    assert_eq!(live(&rt.state).panels.screen, Screen::Review);
}

#[test]
fn worktree_inspector_tracks_the_filter_and_clears_with_it() {
    let mut rt = design_runtime("sidebar-worktrees-projects", (1600., 950.));
    click(&mut rt, "nav-overview");
    click(&mut rt, "overview-tab-worktrees");
    fill(&mut rt, "overview-search", "rune fix/ navigation");
    assert!(tile_shows(&rt, "overview-preview", "fix/key-navigation"));
    click(&mut rt, "overview-search-clear");
    assert!(rt.find("overview-statistics").is_some());
}
