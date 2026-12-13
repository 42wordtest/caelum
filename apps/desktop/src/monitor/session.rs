use super::{Live, MonitorPreferences, Workspace, detail, group, metric, section, value};
use crate::{
    activity,
    panels::{self, Screen, compact_tokens},
    split, ui,
};
use caelum_core::application::{
    ContextLevel, EntryKind,
    presentation::{Outcome, duration, entry_outcome, now},
};
use rune::{El, row};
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
    let status = activity::session_activity(s, i);
    let ink = status
        .as_ref()
        .map_or(k.c.icon_muted, |a| ui::activity_color(a, k));
    let label = status.map_or_else(|| "Idle".into(), |a| a.label);
    let turn = session.turn_usage(now());
    let noun = if tools == 1 { "tool" } else { "tools" };
    let mut activity = group()
        .child(
            row()
                .items_center()
                .gap(6.)
                .child(ui::status_dot(ink))
                .child(value(&label, k).help_when_truncated(label)),
        )
        .child(
            row()
                .items_center()
                .gap(6.)
                .child(detail(format!("{tools} {noun}"), k))
                .children(
                    (!session.queue.is_empty())
                        .then(|| detail(format!("{} queued", session.queue.len()), k)),
                )
                .children(
                    (failed > 0)
                        .then(|| detail(format!("{failed} failed"), k).color(k.c.danger.fg)),
                ),
        );
    if !prefs.hidden_sections.contains("Cost")
        && let Some(cost) = turn.and_then(|t| t.cost_usd)
    {
        activity = activity.child(metric("Est. cost", format!("${cost:.3}"), k));
    } else {
        let model = panels::resolved_model(s, i)
            .map(|m| m.name.as_str())
            .or(conversation.usage_model.as_deref())
            .or(session.options.model.as_deref())
            .unwrap_or_else(|| session.scope.provider.name());
        activity = activity.child(detail(model, k).help_when_truncated(model));
    }
    let heading = |name, number, ink| {
        row()
            .w_full()
            .items_center()
            .justify_between()
            .child(value(name, k))
            .child(ui::metadata(number, k).color(ink))
    };
    let timing = || {
        let latency = conversation
            .entries
            .len()
            .checked_sub(1)
            .filter(|_| !session.working())
            .and_then(|pos| conversation.turn_latency_at(pos));
        let elapsed = turn
            .map(|t| t.duration_ms)
            .or_else(|| latency.as_ref().map(|t| t.total_ms));
        let mut timing = group().child(heading(
            "Turn",
            elapsed.map_or_else(|| "—".into(), duration),
            k.c.text_base,
        ));
        if let Some(t) = latency {
            let fraction = t.tools_ms as f32 / t.total_ms.max(1) as f32;
            let help = format!(
                "Thinking {} · Generation {} · Waiting {}",
                duration(t.thinking_ms),
                duration(t.generation_ms),
                duration(t.user_wait_ms)
            );
            timing = timing
                .child(super::meter(fraction, k.c.text_muted, k))
                .child(detail(format!("Tools {}", duration(t.tools_ms)), k).help(help));
        }
        if let Some(t) = turn.filter(|t| t.duration_ms > 0)
            && let Some(tokens) = t.output
        {
            let rate = tokens as f64 * 1000. / t.duration_ms as f64;
            timing = timing.child(detail(format!("{rate:.1} tok/s avg"), k).help(
                "Reported output tokens divided by total turn time, including tools and waits",
            ));
        }
        timing
    };
    let context = || {
        let used = conversation.used_tokens;
        let limit = panels::resolved_limit(s, i);
        let ratio = used.zip(limit).map(|(n, max)| n as f64 / max as f64);
        let percent = ratio.map(|r| r * 100.);
        let ink = match l.app.preferences.context_thresholds().level(percent) {
            ContextLevel::Normal => k.c.text_accent,
            ContextLevel::Warning => k.c.warning.fg,
            ContextLevel::Critical => k.c.danger.fg,
        };
        group()
            .child(heading(
                "Context",
                percent.map_or_else(String::new, |p| format!("{p:.0}%")),
                ink,
            ))
            .children(ratio.map(|r| super::meter(r as f32, ink, k)))
            .child(
                row()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .child(
                        ui::metadata(format!("{} / {}", count(used), count(limit)), k).truncate(),
                    )
                    .children(
                        used.zip(limit)
                            .filter(|_| l.window_width.get() >= 1150.)
                            .map(|(n, max)| {
                                detail(format!("{} left", compact_tokens(max.saturating_sub(n))), k)
                            }),
                    ),
            )
    };
    let tokens = || {
        let usage = conversation.token_usage.unwrap_or_default();
        let peak = [usage.input, usage.output, usage.cached_input]
            .into_iter()
            .flatten()
            .max()
            .unwrap_or(0);
        let line = |label, n: Option<u64>| {
            row()
                .w_full()
                .items_center()
                .justify_between()
                .gap(8.)
                .child(detail(label, k).w(44.))
                .children(
                    n.filter(|_| peak > 0 && l.window_width.get() >= 1050.)
                        .map(|v| {
                            super::meter(v as f32 / peak as f32, k.c.icon_muted, k)
                                .w(0.)
                                .grow(1.)
                        }),
                )
                .child(
                    row()
                        .w(50.)
                        .justify_end()
                        .child(ui::metadata(count(n), k).color(k.c.text_base)),
                )
        };
        let mut breakdown = vec![format!("Last request · {} tokens", usage.total)];
        if let Some(n) = usage.reasoning {
            breakdown.push(format!("Reasoning · {n}"));
        }
        if let Some(n) = usage.cache_write {
            breakdown.push(format!("Cache writes · {n}"));
        }
        group()
            .help(if conversation.token_usage.is_some() {
                breakdown.join("\n")
            } else {
                "Last request · usage unavailable".into()
            })
            .child(line("Input", usage.input))
            .child(line("Output", usage.output))
            .child(line("Cached", usage.cached_input))
    };
    row()
        .gap(if l.window_width.get() < 950. {
            20.
        } else {
            36.
        })
        .items_center()
        .child(activity)
        .children(section(prefs, "Timing", timing))
        .children(section(prefs, "Context", context))
        .children(section(prefs, "Tokens", tokens))
}

fn count(n: Option<u64>) -> String {
    n.map_or_else(|| "—".into(), compact_tokens)
}
