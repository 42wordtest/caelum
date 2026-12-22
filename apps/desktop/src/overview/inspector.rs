use super::{Target, navigation, sessions};
use crate::{
    Workspace, checkouts,
    live::{Live, live},
    ui,
};
use caelum_core::application::{
    FeedSession, Task,
    presentation::{
        Check, TurnPreview, excerpt, latest_assistant_message, latest_message, turn_start,
    },
};
use caelum_core::remote::Speaker;
use rune::{El, col, row, text};
use rune_kit::Kit;
use std::time::{Duration, Instant};

pub(super) struct ReviewPreview {
    key: (String, String),
    due: Option<Instant>,
}

pub(super) fn request_details(l: &mut Live, tx: &mut rune::Tx) {
    let frame = l.overview.frame.get_mut();
    let Some(Target::PullRequest { project, url }) = &l.overview.cursor else {
        l.overview.review_preview = None;
        return;
    };
    if !frame.sidebar || frame.metrics {
        l.overview.review_preview = None;
        return;
    }
    // A details lookup also fetches files and feedback. Skip transient
    // selections while the user types or moves through results.
    let now = Instant::now();
    let pending = &mut l.overview.review_preview;
    if pending
        .as_ref()
        .is_none_or(|p| p.key.0 != *project || p.key.1 != *url)
    {
        *pending = Some(ReviewPreview {
            key: (project.clone(), url.clone()),
            due: Some(now + Duration::from_millis(300)),
        });
    }
    let Some(preview) = pending else { return };
    let Some(due) = preview.due else { return };
    if due > now {
        tx.wake_after(due - now);
        return;
    }
    preview.due = None;
    let task = Task::Details {
        project: project.clone(),
        url: url.clone(),
    };
    if l.app
        .services
        .reviews
        .get(&preview.key)
        .is_none_or(|r| r.details().is_none() || r.cached())
        && !l.app.services.busy(&task)
    {
        l.app.task(task);
    }
}

fn heading(value: &str, k: &Kit) -> El {
    text(value)
        .font(k.ty.body_medium)
        .color(k.c.text_base)
        .wrap_anywhere()
}

fn subheading(value: &str, k: &Kit) -> El {
    text(value).font(k.ty.small_medium).color(k.c.text_muted)
}

fn detail(value: impl Into<String>, k: &Kit) -> El {
    ui::caption(value, k).wrap_anywhere()
}

pub(super) fn view(s: &Workspace, k: &Kit) -> Option<El> {
    let l = live(s);
    let target = l.overview.cursor.as_ref()?;
    // Live updates may have removed, archived or disabled the selected row.
    if !navigation::targets(l).contains(target) {
        return None;
    }
    let (label, body) = match target {
        Target::Session(id) => ("Session", session(s, id, k)?),
        Target::PullRequest { project, url } => ("Pull request", review(l, project, url, k)?),
        Target::Worktree { project, .. } => ("Worktree", worktree(l, project, k)?),
    };
    let unread_index = match target {
        Target::Session(FeedSession::Local(index))
            if l.app.sessions.get(*index).is_some_and(|s| s.unread) =>
        {
            Some(*index)
        }
        _ => None,
    };
    let target = target.clone();
    let mark_read = unread_index.map(|index| {
        ui::inline_action(
            text("Mark read")
                .font(k.ty.small_medium)
                .color(k.c.text_muted)
                .group_color(k.c.text_base)
                .px(8.)
                .py(5.),
            k,
        )
        .key("overview-preview-mark-read")
        .label("Mark session read")
        .on_press(move |s: &mut Workspace| {
            if let Some(session) = crate::live::live_mut(s).app.sessions.get_mut(index) {
                session.unread = false;
            }
        })
    });
    let open = ui::inline_action(
        text("Open")
            .font(k.ty.small_medium)
            .color(k.c.text_accent)
            .px(8.)
            .py(5.),
        k,
    )
    .key("overview-preview-open")
    .label(format!("Open {}", label.to_lowercase()))
    .on_press(move |s: &mut Workspace, tx: &mut rune::Tx| target.clone().open(s, false, tx));
    let dismiss = crate::quiet_button(&rune_kit::glyphs::CLOSE, "Close preview")
        .on_press(|s: &mut Workspace| crate::live::live_mut(s).overview.cursor = None)
        .build(k)
        .key("overview-preview-close");
    Some(
        col()
            .key("overview-preview")
            .w_full()
            .gap(12.)
            .child(
                row()
                    .w_full()
                    .center_y()
                    .gap(2.)
                    .child(ui::caption(label, k).grow(1.))
                    .children(mark_read)
                    .child(open)
                    .child(dismiss),
            )
            .child(ui::divider(k))
            .child(body),
    )
}

fn session(s: &Workspace, id: &FeedSession, k: &Kit) -> Option<El> {
    let l = live(s);
    let mut body = col().w_full().gap(10.);
    let reply = match id {
        FeedSession::Local(index) => {
            let session = l.app.sessions.get(*index)?;
            body = body
                .child(heading(session.display_title(), k))
                .child(detail(
                    format!(
                        "{} · {}",
                        ui::provider_name(session.scope.provider),
                        checkouts::session_context(l, session)
                    ),
                    k,
                ));
            let activity = sessions::local_excerpt(s, *index, k);
            if let Some((value, tone)) = &activity {
                body = body.child(detail(value, k).color(*tone));
            }
            // Keep the request and reply from the same turn. Both excerpts omit
            // attached context and only use messages already in memory.
            let mut turn = session.conversation.entries.as_slice();
            if let Some(start) = turn_start(turn, turn.len()) {
                turn = &turn[start..];
                if let Some((_, prompt)) = latest_message(&turn[..1])
                    && let Some(prompt) = sessions::snippet(prompt, session.display_title())
                {
                    body = body.child(exchange("You", prompt, k));
                }
            }
            latest_assistant_message(turn)
                .filter(|reply| !activity.is_some_and(|(text, _)| text.ends_with(reply)))
                .and_then(|reply| sessions::snippet(reply, session.display_title()))
        }
        FeedSession::Vm(link) => {
            let (checkout, thread) = link.resolve(&l.app.remote.saved)?;
            body = body
                .child(heading(thread.title(), k))
                .child(detail(checkouts::vm_context(&l.app, checkout), k));
            if let Some(turn) = TurnPreview::managed(thread) {
                body = body
                    .child(detail(turn.label, k))
                    .children(turn.text.map(|t| detail(t, k)));
                None
            } else {
                if let Some(line) = thread
                    .lines
                    .iter()
                    .rev()
                    .find(|line| line.speaker == Speaker::You)
                    && let Some(prompt) = sessions::snippet(excerpt(&line.text), thread.title())
                {
                    body = body.child(exchange("You", prompt, k));
                }
                sessions::vm_reply(thread)
            }
        }
    };
    Some(body.children(reply.map(|reply| exchange("Latest reply", reply, k))))
}

fn exchange(label: &str, message: String, k: &Kit) -> El {
    col()
        .w_full()
        .gap(6.)
        .child(ui::divider(k))
        .child(ui::caption(label, k))
        .child(
            text(message)
                .font(k.ty.ui)
                .color(k.c.text_base)
                .wrap_anywhere(),
        )
}

fn review(l: &Live, project: &str, url: &str, k: &Kit) -> Option<El> {
    let pr = l
        .app
        .services
        .checkouts
        .get(project)?
        .pull_requests
        .iter()
        .find(|pr| pr.url == url)?;
    let review = l.app.services.reviews.get(&(project.into(), url.into()));
    let details = review.and_then(|r| r.details());
    let mut body = col()
        .w_full()
        .gap(10.)
        .child(heading(&pr.title, k))
        .child(detail(
            format!(
                "{} · #{} · into {}",
                checkouts::project_name(&l.app, project),
                pr.number,
                pr.base_ref_name
            ),
            k,
        ));
    if let Some(d) = details {
        if !d.body.trim().is_empty() {
            let clean: String = ui::markdown::plain_text(d.body.trim(), None)
                .chars()
                .take(1200)
                .collect();
            body = body.child(detail(clean, k).max_lines(12));
        }
        body = body.child(detail(
            format!(
                "{} files · +{} −{}",
                d.changed_files, d.additions, d.deletions
            ),
            k,
        ));
    } else if let Some(error) = review.and_then(|r| r.error.as_deref()) {
        body = body.child(detail(error, k).color(k.c.warning.fg));
    }
    if let Some(r) = review {
        let reviewers = r
            .reviews
            .iter()
            .filter_map(|c| c.author.as_ref().map(|a| a.login.as_str()))
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .collect::<Vec<_>>();
        if !reviewers.is_empty() {
            body = body.child(detail(format!("Reviewers · {}", reviewers.join(", ")), k));
        }
    }
    if let Some(checks) = details
        .and_then(|d| d.status_check_rollup.as_deref())
        .or_else(|| pr.summary.as_ref()?.status_check_rollup.as_deref())
        .filter(|c| !c.is_empty())
    {
        body = body.child(ui::divider(k)).child(subheading("Checks", k));
        let mut passed = 0usize;
        for raw in checks {
            use caelum_core::application::presentation::Outcome;
            let check = Check::new(raw, l.feed.displayed_at());
            let tone = match check.outcome {
                Outcome::Failure => k.c.danger.fg,
                Outcome::Running => k.c.warning.fg,
                Outcome::Success => {
                    if checks.len() >= 3 {
                        passed += 1;
                        continue;
                    }
                    k.c.success.fg
                }
                _ => k.c.text_muted,
            };
            body = body.child(
                row()
                    .w_full()
                    .center_y()
                    .gap(6.)
                    .child(ui::status_dot(tone).a11y_hidden())
                    .child(detail(format!("{} · {}", check.name, check.label), k).grow(1.)),
            );
        }
        if passed > 0 {
            body = body.child(
                row()
                    .w_full()
                    .center_y()
                    .gap(6.)
                    .child(ui::status_dot(k.c.success.fg).a11y_hidden())
                    .child(detail(
                        if passed == 1 {
                            "1 check passed".into()
                        } else {
                            format!("{passed} checks passed")
                        },
                        k,
                    )),
            );
        }
    }
    if let Some(r) = review.filter(|r| !r.files().is_empty()) {
        let total = r.files().len();
        body = body
            .child(ui::divider(k))
            .child(subheading("Changed files", k));
        for file in r.files().iter().take(12) {
            body = body.child(ui::metadata(&file.path, k).wrap_anywhere());
        }
        if total > 12 {
            body = body.child(detail(format!("+{} more", total - 12), k));
        }
    }
    Some(body)
}

fn worktree(l: &Live, project: &str, k: &Kit) -> Option<El> {
    let app = &l.app;
    let tree = app
        .services
        .worktrees(app.group_path(project))?
        .worktrees
        .iter()
        .find(|t| t.project.path == project)?;
    let mut body = col()
        .w_full()
        .gap(10.)
        .child(heading(checkouts::worktree_branch(app, tree), k))
        .child(detail(&tree.path, k));
    if let Some(git) = app
        .services
        .checkouts
        .get(project)
        .and_then(|c| c.git.as_ref())
    {
        body = body.child(detail(
            if git.changes.is_empty() {
                "Clean working tree".into()
            } else {
                format!("{} changes", git.changes.len())
            },
            k,
        ));
        for file in git.changes.iter().take(8) {
            body = body.child(detail(&file.path, k));
        }
    }
    let mut sessions = app
        .sessions
        .iter()
        .filter(|s| s.scope.project == project && !s.archived() && !s.forgotten())
        .peekable();
    if sessions.peek().is_some() {
        body = body.child(ui::divider(k)).child(heading("Sessions", k));
    }
    for session in sessions {
        body = body.child(detail(session.display_title(), k));
    }
    Some(body)
}
