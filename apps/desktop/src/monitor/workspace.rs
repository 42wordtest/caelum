use super::{Live, MonitorPreferences, Workspace, detail, section, value};
use crate::{activity, checkouts, overview, ui};
use caelum_core::application::{FeedSession, SessionBucket};
use rune::{El, col, row};
use rune_kit::Kit;

#[derive(PartialEq)]
pub(super) struct Fleet {
    waiting: usize,
    running: usize,
    settled: usize,
    rows: Vec<(FeedSession, SessionBucket)>,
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
        rows.truncate(3);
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
            .child(tally("Waiting", *waiting, k.c.warning.fg))
            .child(tally("Running", *running, k.c.text_base))
            .child(tally("Settled", *settled, k.c.text_muted)),
        k,
    )
    .key("monitor-overview")
    .label("Open Overview")
    .on_press_tx(overview::open);
    let mut list = col().w(0.).grow(2.).gap(4.);
    for (position, (id, bucket)) in rows.iter().enumerate() {
        let (label, tone) = match bucket {
            SessionBucket::Waiting => ("Waiting", k.c.warning.fg),
            SessionBucket::Running => ("Running", k.c.text_accent),
            SessionBucket::Settled => ("Settled", k.c.text_muted),
        };
        let (title, activity, machine) = match id {
            FeedSession::Local(i) => {
                let Some(session) = app.sessions.get(*i) else {
                    continue;
                };
                let activity = activity::session_activity(s, *i).map(|a| a.label);
                (
                    &session.title[..],
                    activity,
                    checkouts::session_context(l, session),
                )
            }
            FeedSession::Vm(link) => {
                let Some((c, thread)) = link.resolve(&app.remote.saved) else {
                    continue;
                };
                (thread.title(), None, checkouts::vm_context(app, c))
            }
        };
        let target = id.clone();
        let status = activity.as_deref().unwrap_or(label);
        list = list.child(
            ui::inline_action(
                row()
                    .w_full()
                    .gap(8.)
                    .items_center()
                    .child(ui::status_dot(tone))
                    .child(value(title, k).w(0.).grow(1.6))
                    .children(section(prefs, "Activity", || {
                        detail(status, k).group_color(k.c.text_base).w(0.).grow(1.)
                    }))
                    .children(section(prefs, "Machines", || {
                        detail(&machine, k).w(0.).grow(1.1)
                    })),
                k,
            )
            .key(format!("monitor-session-{position}"))
            .label(format!("{title} · {status}"))
            .help(format!("{title}\n{status} · {machine}"))
            .disabled(!id.can_open(app))
            .on_press_tx(move |s: &mut Workspace, tx| overview::choose(s, &target, tx)),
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
                .child(ui::metadata(format!("{:.1} GB RAM", host.used_gb), k)),
        );
    }
    dock
}
