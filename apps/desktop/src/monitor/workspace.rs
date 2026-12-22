use super::{Live, MonitorPreferences, Workspace, detail, section, value};
use crate::{activity, checkouts, overview, panels, ui};
use caelum_core::application::{
    FeedSession, SessionBucket,
    presentation::{duration, now, relative},
};
use rune::{El, col, row};
use rune_kit::Kit;

#[derive(PartialEq)]
pub(super) struct Fleet {
    waiting: usize,
    running: usize,
    settled: usize,
    rows: Vec<(FeedSession, SessionBucket, Option<String>)>,
}

impl Fleet {
    pub(super) fn new(l: &Live) -> Self {
        let app = &l.app;
        let mut waiting = 0;
        let mut running = 0;
        let mut rows = Vec::new();
        for id in app.dashboard_sessions("", false) {
            let bucket = app.session_bucket(&id);
            match bucket {
                SessionBucket::Waiting => waiting += 1,
                SessionBucket::Running => running += 1,
                SessionBucket::Settled => {}
            }
            rows.push((id, bucket));
        }
        let settled = rows.len() - waiting - running;
        rows.sort_by_key(|(_, bucket)| match bucket {
            SessionBucket::Waiting => 0,
            SessionBucket::Running => 1,
            SessionBucket::Settled => 2,
        });
        let at = now();
        let rows = rows
            .into_iter()
            .take(3)
            .map(|(id, bucket)| {
                let elapsed = match &id {
                    _ if app.preferences.monitor.hidden_sections.contains("Activity") => None,
                    FeedSession::Local(i) if app.sessions[*i].working() => app.sessions[*i]
                        .turn_usage(at)
                        .map(|t| duration(t.duration_ms / 1000 * 1000)),
                    _ if l.window_width.get() >= 1000. => {
                        id.last_activity(app).map(|t| relative(t, at))
                    }
                    _ => None,
                };
                (id, bucket, elapsed)
            })
            .collect();
        Self {
            waiting,
            running,
            settled,
            rows,
        }
    }
}

pub(super) fn view(s: &Workspace, l: &Live, k: &Kit, prefs: &MonitorPreferences) -> El {
    let app = &l.app;
    let initial;
    let Fleet {
        waiting,
        running,
        settled,
        rows,
    } = match &s.monitor.fleet {
        Some(fleet) => fleet,
        None => {
            initial = Fleet::new(l);
            &initial
        }
    };
    let tally = |label, count: usize, ink| {
        row()
            .items_center()
            .gap(7.)
            .child(ui::metadata(format!("{count:>2}"), k).color(if count > 0 {
                ink
            } else {
                k.c.text_muted
            }))
            .child(detail(label, k).group_color(k.c.text_base))
    };
    let summary = ui::inline_action(
        col()
            .gap(4.)
            .child(tally("Waiting", *waiting, k.c.text_base))
            .child(tally("Running", *running, k.c.text_muted))
            .child(tally("Settled", *settled, k.c.text_muted)),
        k,
    )
    .key("monitor-overview")
    .label("Open Overview")
    .on_press(overview::open);
    let mut list = col().w(0.).grow(2.).gap(4.);
    for (position, (id, bucket, elapsed)) in rows.iter().enumerate() {
        let (label, tone) = match bucket {
            SessionBucket::Waiting => ("Waiting", k.c.warning.fg),
            SessionBucket::Running => ("Running", k.c.text_muted),
            SessionBucket::Settled => ("Settled", k.c.border_base),
        };
        let (title, activity, machine, provider, pr, queued) = match id {
            FeedSession::Local(i) => {
                let Some(session) = app.sessions.get(*i) else {
                    continue;
                };
                let activity = activity::session_activity(s, *i).map(|a| a.label);
                (
                    &session.title[..],
                    activity,
                    checkouts::session_context(l, session),
                    session.scope.provider.name(),
                    app.session_pull_request(session),
                    session.queue.len(),
                )
            }
            FeedSession::Vm(link) => {
                let Some((c, thread)) = link.resolve(&app.remote.saved) else {
                    continue;
                };
                (
                    thread.title(),
                    None,
                    checkouts::vm_context(app, c),
                    thread.provider.name(),
                    None,
                    0,
                )
            }
        };
        let target = id.clone();
        let status = activity.as_deref().unwrap_or(label);
        // Only the text itself is a link. The flexible column owns the empty space.
        let link = ui::inline_action(value(title, k).min_w(0.).help_when_truncated(title), k)
            .min_w(0.)
            .key(format!("monitor-session-{position}"))
            .label(format!("{title} · {status}"))
            .disabled(!id.can_open(app))
            .on_press(move |s: &mut Workspace, tx: &mut rune::Tx| overview::choose(s, &target, tx));
        list = list.child(
            row()
                .w_full()
                .gap(8.)
                .items_center()
                .child(ui::status_dot(tone))
                .child(row().w(0.).grow(1.6).child(link))
                .children(section(prefs, "Activity", || {
                    row()
                        .key(format!("monitor-activity-{position}"))
                        .w(0.)
                        .grow(1.)
                        .gap(5.)
                        .items_center()
                        .child(detail(status, k).w(0.).grow(1.))
                        .children(
                            (queued > 0 && l.window_width.get() >= 1100.)
                                .then(|| detail(format!("{queued} queued"), k)),
                        )
                        .children(elapsed.as_ref().map(|time| ui::metadata(time, k)))
                }))
                .children(
                    (l.window_width.get() >= 1100. && !prefs.hidden_sections.contains("Activity"))
                        .then(|| {
                            row().w(64.).children(pr.map(|pr| {
                                ui::metadata(format!("#{}", pr.number), k)
                                    .truncate()
                                    .help(&pr.title)
                            }))
                        }),
                )
                .children(section(prefs, "Machines", || {
                    detail(machine, k).w(0.).grow(1.1)
                }))
                .children(
                    (l.window_width.get() >= 1150. && !prefs.hidden_sections.contains("Activity"))
                        .then(|| {
                            let usage = match id {
                                FeedSession::Local(i) => app.sessions[*i]
                                    .conversation
                                    .used_tokens
                                    .zip(panels::resolved_limit(s, *i)),
                                FeedSession::Vm(_) => None,
                            };
                            row().w(88.).children(usage.map(|(used, limit)| {
                                detail(
                                    format!("{:.0}% context", 100. * used as f64 / limit as f64),
                                    k,
                                )
                                .help(format!("{used} / {limit} tokens"))
                            }))
                        }),
                )
                .children(section(prefs, "Activity", || {
                    rune::icon(ui::provider_glyph_named(provider), 14.)
                        .color(k.c.icon_muted)
                        .label(provider)
                        .help(provider)
                })),
        );
    }
    let mut dock = row().items_center().gap(20.).child(summary).child(list);
    if !prefs.hidden_sections.contains("Commands") {
        let mut runs: Vec<_> = app.runner.running_commands().collect();
        runs.sort_unstable();
        if !runs.is_empty() {
            let mut commands = super::group();
            for (project, command) in runs.into_iter().take(3) {
                let path = project.to_owned();
                let label = format!("{} · {command}", checkouts::project_name(app, project));
                commands = commands.child(
                    ui::inline_action(value(&label, k), k)
                        .label(format!("Open running command: {label}"))
                        .on_press(move |s: &mut Workspace| {
                            crate::runner::open_for(s, path.clone())
                        }),
                );
            }
            dock = dock.child(commands);
        }
    }
    if !prefs.hidden_sections.contains("Machines")
        && let Some(host) = &app.services.host
    {
        dock = dock.child(
            col()
                .gap(4.)
                .child(
                    row()
                        .items_center()
                        .gap(8.)
                        .child(value("Local", k))
                        .children(
                            (l.window_width.get() >= 1050.).then(|| ui::cpu_history(host, k)),
                        ),
                )
                .child(ui::metadata(format!("{:.0}% CPU", host.cpu_percent), k))
                .child(ui::metadata(
                    if l.window_width.get() >= 1050. {
                        format!("{:.1} / {:.0} GB RAM", host.used_gb, host.total_gb)
                    } else {
                        format!("{:.1} GB RAM", host.used_gb)
                    },
                    k,
                )),
        );
    }
    dock
}
