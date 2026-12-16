use super::{PULL_REQUEST, Target};
use crate::{
    Workspace, checkouts,
    live::{live, live_mut},
    ui,
};
use caelum_core::application::{
    Workspace as Application,
    presentation::{CheckSummary, Outcome},
};
use caelum_protocol::{GitHubPullRequest, GitHubStatusCheck};
use rune::{Color, El, col, icon, row, text};
use rune_kit::Kit;

pub(crate) fn matching<'a>(
    app: &'a Application,
    query: &str,
) -> impl Iterator<Item = (&'a str, &'a GitHubPullRequest)> {
    let query = query.trim().to_lowercase();
    app.open_pull_requests()
        .into_iter()
        .filter(move |(project, pr)| {
            if query.is_empty() {
                return true;
            }
            let name = checkouts::project_name(app, app.group_path(project));
            ui::picker::matches_terms(
                &query,
                &[
                    &pr.title,
                    &format!("#{}", pr.number),
                    name,
                    project,
                    &pr.base_ref_name,
                    &pr.url,
                ],
            )
        })
}

pub(crate) fn open(
    s: &mut Workspace,
    project: String,
    url: String,
    split: bool,
    tx: &mut rune::Tx,
) {
    let l = live_mut(s);
    // Once the list has a review column, use it for subsequent results too.
    let split =
        split || (l.panels.screen == crate::panels::Screen::Overview && l.review_in_split());
    l.overview.cursor = Some(Target::PullRequest {
        project: project.clone(),
        url: url.clone(),
    });
    crate::panels::open_review(s, project, url);
    if split {
        crate::split::open_review(s, tx);
    }
}

fn changes(added: u64, removed: u64, checks: Option<&[GitHubStatusCheck]>, k: &Kit) -> El {
    let mut data = row().center_y().gap(6.);
    if let Some(checks) = checks.filter(|c| !c.is_empty()) {
        let summary = CheckSummary::new(Some(checks));
        let tone = match summary.outcome {
            Outcome::Success => k.c.success.fg,
            Outcome::Failure => k.c.danger.fg,
            Outcome::Running | Outcome::Interrupted => k.c.warning.fg,
            _ => k.c.text_muted,
        };
        data = data.child(
            ui::metadata(&summary.detail, k)
                .color(tone)
                .max_w(118.)
                .truncate()
                .help(summary.first_failure.unwrap_or(&summary.detail)),
        );
    }
    data.child(
        row()
            .min_w(100.)
            .justify_end()
            .gap(6.)
            .child(ui::metadata(format!("+{added}"), k).color(k.c.success.fg))
            .child(ui::metadata(format!("−{removed}"), k).color(k.c.danger.fg)),
    )
}

pub(super) fn view(s: &Workspace, width: f32, k: &Kit) -> El {
    let l = live(s);
    let app = &l.app;
    let prs: Vec<_> = matching(app, &l.overview.search.text).collect();
    if prs.is_empty() {
        return if l.overview.search.text.trim().is_empty() {
            ui::empty(
                "No open pull requests",
                "Open pull requests for active branches across your projects appear here.",
                k,
            )
        } else {
            ui::empty("No matching pull requests", "", k)
        };
    }
    let mut list = col()
        .key("overview-prs")
        .role("list")
        .label("Pull requests")
        .w_full()
        .gap(4.0)
        .focus_group();
    for (project, pr) in prs {
        let name = checkouts::project_name(app, app.group_path(project));
        let selected = matches!(&l.overview.cursor, Some(Target::PullRequest { project: owner, url }) if owner == project && *url == pr.url);
        // Lifecycle state lives in the review cache for the same URL.
        let details = app
            .services
            .reviews
            .get(&(project.to_owned(), pr.url.clone()))
            .and_then(|review| review.details());
        let lifecycle = details.map(|details| details.state.as_str());
        let stats = pr
            .summary
            .as_ref()
            .map(|m| (m.additions, m.deletions, m.status_check_rollup.as_deref()))
            .or_else(|| {
                details.map(|d| (d.additions, d.deletions, d.status_check_rollup.as_deref()))
            });
        let (status_label, status_tone) = match lifecycle {
            Some("MERGED") => ("Merged", crate::theme::merged_pull_request(k)),
            Some("CLOSED") => ("Closed", k.c.danger.fg),
            _ if pr.is_draft => ("Draft", k.c.text_muted),
            _ => match pr.review_decision.as_deref() {
                Some("CHANGES_REQUESTED") => ("Changes requested", k.c.warning.fg),
                Some("APPROVED") => ("Approved", k.c.success.fg),
                Some("REVIEW_REQUIRED") => ("Review required", k.c.warning.fg),
                _ => ("Open", k.c.success.fg),
            },
        };
        let project_owned = project.to_owned();
        let context_project = project_owned.clone();
        let url = pr.url.clone();
        let context_url = url.clone();
        let item = k
            .interactive(
                row()
                    .w_full()
                    .px(12.0)
                    .py(8.0)
                    .gap(10.0)
                    .center_y()
                    .radius(k.radius.md)
                    .fill(if selected {
                        k.c.hover
                    } else {
                        Color::TRANSPARENT
                    })
                    .child(
                        icon(&PULL_REQUEST, 14.0)
                            .color(k.c.icon_muted)
                            .a11y_hidden(),
                    )
                    .child(
                        col()
                            .grow(1.0)
                            .min_w(0.0)
                            .gap(2.0)
                            .child(
                                text(&pr.title)
                                    .font(crate::theme::row_title(k))
                                    .color(k.c.text_base)
                                    .truncate()
                                    .shrink()
                                    .min_w(0.0),
                            )
                            .child(
                                ui::metadata(
                                    format!("{name} · #{} · into {}", pr.number, pr.base_ref_name),
                                    k,
                                )
                                .truncate()
                                .shrink()
                                .min_w(0.0),
                            ),
                    )
                    .children(
                        stats
                            .filter(|_| width >= 660.)
                            .map(|(added, removed, checks)| changes(added, removed, checks, k)),
                    )
                    .children(pr.summary.as_ref().filter(|_| width >= 820.).map(|m| {
                        row().w(102.).justify_end().child(
                            ui::metadata(m.updated_at.get(..10).unwrap_or_default(), k)
                                .help(format!("Updated {}", m.updated_at)),
                        )
                    }))
                    .child(
                        row()
                            .min_w(if width >= 820. { 124. } else { 0. })
                            .justify_end()
                            .child(
                                text(status_label)
                                    .font(k.ty.small_medium)
                                    .color(status_tone),
                            ),
                    ),
            )
            .key(crate::code_view::source_key(&pr.url, "pull-request"))
            .role("button")
            .label(format!("#{} {}", pr.number, pr.title))
            .help(format!(
                "{name} · #{} · {}\ninto {}",
                pr.number, pr.title, pr.base_ref_name
            ))
            .focusable(true)
            .focus_selected(selected)
            .focus_ring(1.5, 0.0, k.c.border_focus)
            .on_press(move |s: &mut Workspace, tx: &mut rune::Tx| {
                Target::PullRequest {
                    project: project_owned.clone(),
                    url: url.clone(),
                }
                .press(s, tx);
            });
        list = list.child(crate::context::pull_request(
            item,
            context_project,
            context_url,
        ));
    }
    list
}
