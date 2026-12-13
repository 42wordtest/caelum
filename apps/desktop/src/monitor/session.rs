use super::{Live, MonitorPreferences, Workspace, group, section, value};
use crate::{
    activity,
    panels::{self, Screen, compact_tokens},
    split, ui,
};
use caelum_core::application::{
    EntryKind,
    presentation::{Outcome, duration, entry_outcome, now},
};
use rune::{El, el, row};
use rune_kit::Kit;

pub(super) fn target(l: &Live) -> Option<usize> {
    if matches!(l.panels.screen, Screen::Home | Screen::Remote) {
        return None;
    }
    split::composer_target(l).or(l.app.selected)
}

pub(super) fn view(s: &Workspace, l: &Live, k: &Kit, prefs: &MonitorPreferences) -> El {
    if l.panels.screen == Screen::Remote
        && let Some(id) = l.app.remote.saved.selected.as_ref()
        && let Some(c) = l.app.remote.saved.checkouts.get(id)
    {
        return group()
            .child(value(c.thread.title(), k))
            .child(ui::metadata(
                crate::remote::thread_activity(&l.app.remote, id, c)
                    .unwrap_or_else(|| "Idle".into()),
                k,
            ));
    }
    let Some(i) = target(l) else {
        return value("No session selected", k);
    };
    let session = &l.app.sessions[i];
    let conversation = &session.conversation;
    let mut tools = 0;
    let mut failed = 0;
    for entry in conversation
        .entries
        .iter()
        .rev()
        .take_while(|e| e.kind() != EntryKind::User)
    {
        if entry.kind() == EntryKind::Tool {
            tools += 1;
            failed += usize::from(entry_outcome(entry) == Outcome::Failure);
        }
    }
    let status = activity::session_activity(s, i).map_or_else(|| "Idle".into(), |a| a.label);
    let turn = session.turn_usage(now());
    let noun = if tools == 1 { "tool" } else { "tools" };
    let mut activity = group()
        .child(value(status, k))
        .child(ui::metadata(format!("{tools} {noun} · {failed} failed"), k).truncate());
    if !prefs.hidden_sections.contains("Cost")
        && let Some(cost) = turn.and_then(|t| t.cost_usd)
    {
        activity = activity.child(ui::metadata(format!("Est. turn ${cost:.3}"), k).truncate());
    }
    let timing = || {
        let mut timing = group();
        if let Some(turn) = turn {
            timing = timing.child(value(format!("Turn {}", duration(turn.duration_ms)), k));
            if let Some(tokens) = turn.output.filter(|_| turn.duration_ms > 0) {
                let rate = tokens as f64 * 1000. / turn.duration_ms as f64;
                let help =
                    "Reported output tokens divided by total turn time, including tools and waits";
                timing = timing.child(
                    ui::metadata(format!("{rate:.1} tok/s avg"), k)
                        .truncate()
                        .help(help),
                );
            }
        }
        if !session.working()
            && let Some(latency) = conversation
                .entries
                .len()
                .checked_sub(1)
                .and_then(|pos| conversation.turn_latency_at(pos))
        {
            if turn.is_none() {
                timing = timing.child(value(format!("Turn {}", duration(latency.total_ms)), k));
            }
            let detail = format!(
                "Thinking {} · Generation {} · Waiting {}",
                duration(latency.thinking_ms),
                duration(latency.generation_ms),
                duration(latency.user_wait_ms)
            );
            timing = timing.child(
                ui::metadata(format!("Tools {}", duration(latency.tools_ms)), k)
                    .truncate()
                    .help(detail),
            );
        } else if turn.is_none() {
            timing = timing.child(ui::metadata("Turn —", k));
        }
        timing
    };
    let context = || {
        let used = conversation.used_tokens;
        let limit = panels::resolved_limit(s, i);
        let ratio = used.zip(limit).map(|(n, max)| n as f32 / max as f32);
        let label = ratio.map_or_else(|| "Context".into(), |r| format!("Context {:.0}%", r * 100.));
        group()
            .child(value(label, k))
            .children(ratio.map(|r| {
                let fill = r.clamp(0., 1.);
                row()
                    .w_full()
                    .h(4.)
                    .fill(ui::tonal_fill(k))
                    .child(el().w(0.).grow(fill).h(4.).fill(k.c.text_accent))
                    .child(el().w(0.).grow(1. - fill))
            }))
            .child(ui::metadata(format!("{} / {}", count(used), count(limit)), k).truncate())
    };
    let tokens = || {
        let usage = conversation.token_usage.unwrap_or_default();
        let detail = format!("In {} · Out {}", count(usage.input), count(usage.output));
        group()
            .child(value("Last request", k))
            .child(ui::metadata(detail, k).truncate())
            .child(ui::metadata(format!("Cached {}", count(usage.cached_input)), k).truncate())
    };
    row()
        .gap(16.)
        .items_center()
        .child(activity)
        .children(section(prefs, "Timing", timing))
        .children(section(prefs, "Context", context))
        .children(section(prefs, "Tokens", tokens))
}

fn count(n: Option<u64>) -> String {
    n.map_or_else(|| "—".into(), compact_tokens)
}
