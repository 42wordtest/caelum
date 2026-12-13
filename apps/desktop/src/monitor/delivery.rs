use super::{Live, MonitorPreferences, Workspace, group, section, value};
use crate::{checkouts, panels, ui};
use caelum_core::application::{MonitorKind, presentation::CheckSummary};
use caelum_protocol::GitHubPullRequest;
use rune::{El, row};
use rune_kit::Kit;

fn pull_request<'a>(l: &'a Live, project: &str) -> Option<&'a GitHubPullRequest> {
    let branch = checkouts::branch_label(&l.app, project)?;
    l.app.services.branch_pull_request(project, branch)
}

pub(crate) fn delivery_review(l: &Live) -> Option<(String, String)> {
    let prefs = &l.app.preferences.monitor;
    if !prefs.visible
        || prefs.selected != MonitorKind::Delivery
        || l.app.window_background
        || prefs.hidden_sections.contains("Checks")
    {
        return None;
    }
    let project = checkouts::displayed_project(l)?;
    let pr = pull_request(l, project)?;
    Some((project.to_owned(), pr.url.clone()))
}

pub(super) fn view(l: &Live, k: &Kit, prefs: &MonitorPreferences) -> El {
    let Some(project) = checkouts::displayed_project(l) else {
        return value("No checkout selected", k);
    };
    let services = &l.app.services;
    let git = services.checkouts.get(project).and_then(|c| c.git.as_ref());
    let branch = checkouts::branch_label(&l.app, project).unwrap_or("No branch");
    let changes = git.map_or_else(
        || "Git status unavailable".into(),
        |g| match g.changes.len() {
            0 => "Clean working tree".into(),
            1 => "1 changed file".into(),
            n => format!("{n} changed files"),
        },
    );
    let summary = group()
        .child(value(branch, k))
        .child(ui::metadata(changes, k).truncate())
        .key("monitor-changes")
        .role("button")
        .label("View changes")
        .focusable(true)
        .on_press(|s: &mut Workspace| panels::show(s, panels::Screen::Changes));
    let mut dock = row().gap(16.).items_center().child(summary);
    if let Some(git) = git.filter(|g| !g.changes.is_empty()) {
        dock = dock.children(section(prefs, "Files", || {
            let mut files = group();
            for (i, file) in git.changes.iter().take(3).enumerate() {
                let path = file.path.clone();
                let project = project.to_owned();
                files = files.child(
                    ui::metadata(
                        format!("{}{} {}", file.index_status, file.worktree_status, path),
                        k,
                    )
                    .truncate()
                    .help(&path)
                    .role("button")
                    .label(format!("Open diff for {path}"))
                    .key(format!("monitor-file-{i}"))
                    .focusable(true)
                    .on_press(move |s: &mut Workspace| {
                        panels::show(s, panels::Screen::Changes);
                        panels::select_change(s, project.clone(), path.clone());
                    }),
                );
            }
            files
        }));
    }
    let Some(pr) = pull_request(l, project) else {
        return dock.children(section(prefs, "Pull request", || {
            group().child(ui::metadata("No linked pull request", k).truncate())
        }));
    };
    let key = (project.to_owned(), pr.url.clone());
    let details = services.reviews.get(&key).and_then(|r| r.details());
    dock.children(section(prefs, "Pull request", || {
        let state = if pr.is_draft {
            "Draft"
        } else {
            match pr.review_decision.as_deref() {
                Some("APPROVED") => "Approved",
                Some("CHANGES_REQUESTED") => "Changes requested",
                Some("REVIEW_REQUIRED") => "Review required",
                _ => "Open",
            }
        };
        let title = format!("#{} {}", pr.number, pr.title);
        group()
            .child(value(&title, k).help(&title))
            .child(ui::metadata(state, k).truncate())
            .children(
                details.map(|d| {
                    ui::metadata(format!("+{} −{}", d.additions, d.deletions), k).truncate()
                }),
            )
            .key("monitor-pr")
            .role("button")
            .label(title)
            .focusable(true)
            .on_press(move |s: &mut Workspace| panels::open_review(s, key.0.clone(), key.1.clone()))
    }))
    .children(section(prefs, "Checks", || {
        let Some(details) = details else {
            return group().child(ui::metadata("Checks unavailable", k).truncate());
        };
        let summary = CheckSummary::new(details.status_check_rollup.as_deref());
        group()
            .child(value(summary.title, k))
            .child(
                ui::metadata(&summary.detail, k)
                    .truncate()
                    .help(summary.detail),
            )
            .children(
                summary
                    .first_failure
                    .map(|name| ui::metadata(name, k).color(k.c.danger.fg).truncate()),
            )
            .children((details.mergeable == "CONFLICTING").then(|| {
                ui::metadata("Merge conflicts", k)
                    .color(k.c.warning.fg)
                    .truncate()
            }))
    }))
}
