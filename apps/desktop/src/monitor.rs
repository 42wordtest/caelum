//! The bottom dock is shared by all panes. Only Performance owns a sampler.
mod delivery;
mod session;
mod workspace;
pub(crate) use delivery::delivery_review;

use crate::{
    Workspace, context,
    live::{Live, live_mut},
    performance, quiet_button, ui,
};
use caelum_core::application::{
    MonitorKind::{self, *},
    MonitorPreferences,
};
use rune::{Chord, ChordKey, ChordMod, El, KeyEvent, Tx, col, row};
use rune_kit::{Kit, glyphs};

#[derive(Default)]
pub(crate) struct State {
    next: f64,
    fleet: Option<workspace::Fleet>,
}

pub(crate) const MODES: [(MonitorKind, &str); 4] = [
    (Session, "Session"),
    (Workspace, "Workspace"),
    (Delivery, "Delivery"),
    (Performance, "Performance"),
];

pub(crate) fn sections(kind: MonitorKind) -> &'static [&'static str] {
    match kind {
        Session => &["Timing", "Context", "Tokens", "Cost"],
        Workspace => &["Activity", "Commands", "Machines"],
        Delivery => &["Files", "Pull request", "Checks"],
        Performance => &["Stages", "Resources"],
    }
}

pub(crate) fn preview(s: &mut Workspace, kind: MonitorKind) {
    let app = &mut live_mut(s).app;
    if kind == Workspace {
        for (i, session) in app.sessions.iter_mut().enumerate() {
            session.conversation.used_tokens = Some(24_000 + i as u64 * 8_000);
            session.conversation.context_window = Some(200_000);
        }
    }
    app.preferences.theme_family = "vercel".into();
    let prefs = &mut app.preferences.monitor;
    prefs.selected = kind;
    prefs.visible = true;
}

pub(crate) fn toggle(s: &mut Workspace, kind: Option<MonitorKind>, tx: &mut Tx) {
    let prefs = &mut live_mut(s).app.preferences.monitor;
    let next = kind.unwrap_or(prefs.selected);
    prefs.visible = !prefs.visible || prefs.selected != next;
    prefs.selected = next;
    s.monitor = State::default();
    sync_sampler(s, tx);
}

fn sync_sampler(s: &mut Workspace, tx: &mut Tx) -> bool {
    let Some(l) = &s.live else { return false };
    let prefs = &l.app.preferences.monitor;
    if (prefs.visible && prefs.selected == Performance) == s.performance.active() {
        return false;
    }
    s.performance.toggle(tx);
    true
}

pub(crate) fn poll(s: &mut Workspace, now: f64, tx: &mut Tx) -> bool {
    let changed = sync_sampler(s, tx);
    let Some(l) = &s.live else { return changed };
    let prefs = &l.app.preferences.monitor;
    if !prefs.visible || l.app.window_background {
        return changed || s.performance.poll(now, tx);
    }
    match prefs.selected {
        Performance => return changed || s.performance.poll(now, tx),
        Workspace => {}
        Session if session::target(l).is_some_and(|i| l.app.sessions[i].working()) => {}
        _ => return changed,
    }
    if now < s.monitor.next {
        return changed;
    }
    s.monitor.next = now + 1.;
    tx.wake_at(s.monitor.next);
    if prefs.selected == Workspace {
        let fleet = workspace::Fleet::new(l);
        if s.monitor.fleet.as_ref() == Some(&fleet) {
            return changed;
        }
        s.monitor.fleet = Some(fleet);
    }
    true
}

pub(crate) fn shortcut(s: &mut Workspace, ev: &KeyEvent, tx: &mut Tx) -> bool {
    let Some(l) = &s.live else { return false };
    if !ev.mods.shift || l.panels.modal().is_some() || context::is_open(s) || l.models.is_open() {
        return false;
    }
    let pressed = |ch| {
        Chord::new(ChordKey::Char(ch))
            .with(ChordMod::Primary)
            .with(ChordMod::Shift)
            .matches_tx(ev, tx)
    };
    let next = if pressed('m') {
        None
    } else {
        let step = if pressed(']') || pressed('}') {
            1
        } else if pressed('[') || pressed('{') {
            MODES.len() - 1
        } else {
            return false;
        };
        let index = MODES
            .iter()
            .position(|&(mode, _)| mode == l.app.preferences.monitor.selected)
            .unwrap();
        Some(MODES[(index + step) % MODES.len()].0)
    };
    if !tx.key_repeat() {
        toggle(s, next, tx);
    }
    true
}

fn group() -> El {
    col().w(0.).grow(1.).gap(4.)
}

fn value(text: impl Into<String>, k: &Kit) -> El {
    rune::text(text.into())
        .font(k.ty.small_medium)
        .color(k.c.text_muted.mix(k.c.text_base, 0.4))
        .group_color(k.c.text_base)
        .truncate()
}

fn detail(label: impl Into<String>, k: &Kit) -> El {
    rune::text(label.into())
        .font(k.ty.small)
        .color(k.c.text_muted)
        .truncate()
}

fn metric(label: &str, number: impl Into<String>, k: &Kit) -> El {
    row()
        .items_center()
        .gap(6.)
        .child(detail(label, k))
        .child(ui::metadata(number, k).color(k.c.text_base).truncate())
}

fn meter(fraction: f32, ink: rune::Color, k: &Kit) -> El {
    let fill = fraction.clamp(0., 1.);
    row()
        .w_full()
        .h(4.)
        .radius(2.)
        .fill(ui::tonal_fill(k))
        .child(rune::el().w(0.).grow(fill).h(4.).radius(2.).fill(ink))
        .child(rune::el().w(0.).grow(1. - fill))
        .a11y_hidden()
}

fn section(prefs: &MonitorPreferences, name: &str, build: impl FnOnce() -> El) -> Option<El> {
    (!prefs.hidden_sections.contains(name)).then(build)
}

fn content(s: &Workspace, l: &Live, k: &Kit, prefs: &MonitorPreferences) -> El {
    match prefs.selected {
        Session => session::view(s, l, k, prefs),
        Workspace => workspace::view(s, l, k, prefs),
        Delivery => delivery::view(l, k, prefs),
        Performance => unreachable!(),
    }
}

pub(crate) fn view(s: &Workspace, k: &Kit, width: f32) -> Option<El> {
    let l = s.live.as_ref()?;
    let prefs = &l.app.preferences.monitor;
    if !prefs.visible || (prefs.selected == Session && crate::overview::active(l)) {
        return None;
    }
    let dock = if prefs.selected == Performance {
        performance::view(s, k, width, prefs)?
    } else {
        col()
            .key("monitor-dock")
            .w_full()
            .fill(k.c.bg_deep)
            .child(ui::divider(k))
            .child(
                row()
                    .w_full()
                    .items_center()
                    .px(10.)
                    .py(10.)
                    .min_h(76.)
                    .gap(16.)
                    .child(context::monitor::trigger(s, k))
                    .child(content(s, l, k, prefs).w(0.).grow(1.))
                    .child(
                        quiet_button(&glyphs::CLOSE, "Close monitor")
                            .on_press(|s: &mut Workspace, tx: &mut rune::Tx| toggle(s, None, tx))
                            .build(k)
                            .key("monitor-close"),
                    ),
            )
    };
    Some(dock.on_secondary_press(|s: &mut Workspace, at, _| context::monitor::open(s, Some(at))))
}
