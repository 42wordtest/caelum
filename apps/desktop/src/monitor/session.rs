use super::{Live, MonitorPreferences, Workspace, detail, group, metric, section, value};
use crate::{
    activity,
    panels::{self, Screen, compact_tokens},
    split, ui,
};
use caelum_core::application::{
    ContextLevel, EntryKind, TokenUsage,
    presentation::{Outcome, duration, entry_duration, entry_outcome, now},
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
    let mut timed = 0;
    let mut tool_ms = 0u64;
    let mut longest = None;
    for entry in conversation
        .entries
        .iter()
        .rev()
        .take_while(|e| e.kind() != EntryKind::User)
    {
        if entry.kind() == EntryKind::Tool {
            tools += 1;
            failed += usize::from(entry_outcome(entry) == Outcome::Failure);
            if entry.complete()
                && let Some(ms) = entry_duration(entry)
            {
                timed += 1;
                tool_ms = tool_ms.saturating_add(ms);
                if longest.is_none_or(|(_, peak)| ms > peak) {
                    longest = Some((entry.name.as_str(), ms));
                }
            }
        }
    }
    let status = activity::session_activity(s, i);
    let turn = session.turn_usage(now());
    let spend = l.session_spend(i);
    let turn_cost = turn.and_then(|t| t.cost_usd);
    let show_cost =
        !prefs.hidden_sections.contains("Cost") && (spend.turns > 0 || turn_cost.is_some());
    let show_tool_detail = status.is_none() || !show_cost;
    let show_timing = !prefs.hidden_sections.contains("Timing");
    let latency = conversation
        .entries
        .len()
        .checked_sub(1)
        .filter(|_| show_timing && !session.working())
        .and_then(|pos| conversation.turn_latency_at(pos));
    let noun = if tools == 1 {
        "tool call"
    } else {
        "tool calls"
    };
    let mut activity = group()
        .child(
            row()
                .items_center()
                .gap(6.)
                .child(value(format!("{tools} {noun}"), k))
                .children(
                    (!session.queue.is_empty())
                        .then(|| detail(format!("{} queued", session.queue.len()), k)),
                )
                .children(
                    (failed > 0)
                        .then(|| detail(format!("{failed} failed"), k).color(k.c.danger.fg)),
                ),
        )
        .children(status.map(|a| {
            row()
                .items_center()
                .gap(6.)
                .child(ui::status_dot(ui::activity_color(&a, k)))
                .child(detail(&a.label, k).help_when_truncated(a.label))
        }));
    let slowest = latency
        .as_ref()
        .and_then(|t| t.slowest_tools.first())
        .map(|tool| (tool.name.as_str(), tool.duration_ms))
        .or(longest);
    if show_timing
        && show_tool_detail
        && let Some((name, ms)) = slowest
    {
        let label = format!("Slowest · {name}");
        activity = activity.child(
            row()
                .w_full()
                .gap(6.)
                .items_center()
                .justify_between()
                .child(detail(&label, k).help_when_truncated(label))
                .child(ui::metadata(duration(ms), k).color(k.c.text_base)),
        );
    }
    if show_cost && spend.turns > 0 {
        let mut help = format!("Session cost · {}", crate::live::spend::amount(spend));
        if let Some(cost) = turn_cost {
            help.push_str(&format!("\nTurn · ${cost:.3}"));
        }
        let label = if spend.usd.is_some() && spend.priced < spend.turns {
            "Partial"
        } else {
            "Session"
        };
        activity = activity.child(metric(label, crate::live::spend::compact(spend), k).help(help));
    } else if show_cost && let Some(cost) = turn_cost {
        activity = activity.child(metric("Turn", format!("${cost:.3}"), k));
    } else if show_timing && timed > 1 && !session.working() {
        activity = activity.child(metric("Avg. tool", duration(tool_ms / timed), k));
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
        let elapsed = turn
            .map(|t| t.duration_ms)
            .or_else(|| latency.as_ref().map(|t| t.total_ms));
        let rate = turn
            .filter(|t| t.duration_ms > 0)
            .and_then(|t| t.output.map(|n| n as f64 * 1000. / t.duration_ms as f64));
        let mut timing = group().child(heading(
            "Turn",
            elapsed.map_or_else(|| "—".into(), duration),
            k.c.text_base,
        ));
        if let Some(t) = &latency {
            let fraction = t.tools_ms as f32 / t.total_ms.max(1) as f32;
            let help = format!(
                "Thinking {} · Generation {} · Waiting {}",
                duration(t.thinking_ms),
                duration(t.generation_ms),
                duration(t.user_wait_ms)
            );
            timing = timing
                .children(
                    rate.is_none()
                        .then(|| super::meter(fraction, k.c.text_muted, k)),
                )
                .child(
                    row()
                        .w_full()
                        .items_center()
                        .justify_between()
                        .child(detail(format!("Tools {}", duration(t.tools_ms)), k).help(help))
                        .child(ui::metadata(format!("{:.0}%", fraction * 100.), k)),
                );
        }
        if let Some(rate) = rate {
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
        let wide = l.window_width.get() >= 1200.;
        let line = |label: &str, n: Option<u64>| {
            row()
                .w_full()
                .items_center()
                .justify_between()
                .gap(8.)
                .child(detail(label, k).w(if wide { 100. } else { 56. }))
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
        let cached = cache_share(usage).map(|share| format!("Cached {share:.1}%"));
        if let Some(label) = &cached {
            breakdown.push(label.clone());
        }
        group()
            .grow(if wide { 1.3 } else { 1. })
            .help(if conversation.token_usage.is_some() {
                breakdown.join("\n")
            } else {
                "Last request · usage unavailable".into()
            })
            .child(line("Input", usage.input))
            .child(line("Output", usage.output))
            .child(line(
                if wide {
                    cached.as_deref().unwrap_or("Cached")
                } else {
                    "Cached"
                },
                usage.cached_input,
            ))
    };
    row()
        .gap(if l.window_width.get() < 950. {
            20.
        } else {
            24.
        })
        .items_center()
        .child(activity)
        .children(section(prefs, "Timing", timing))
        .children(
            latency
                .as_ref()
                .filter(|_| l.window_width.get() >= 1150.)
                .map(|t| {
                    let phase = |name, ms| {
                        row()
                            .w_full()
                            .items_center()
                            .justify_between()
                            .child(detail(name, k))
                            .child(ui::metadata(duration(ms), k).color(k.c.text_base))
                    };
                    group()
                        .grow(0.8)
                        .child(phase("Thinking", t.thinking_ms))
                        .child(phase("Generating", t.generation_ms))
                        .child(phase("Waiting", t.user_wait_ms))
                }),
        )
        .children(section(prefs, "Context", context))
        .children(section(prefs, "Tokens", tokens))
}

// Providers report fresh input, cache reads and writes as disjoint buckets.
fn cache_share(usage: TokenUsage) -> Option<f64> {
    let read = usage.cached_input? as f64;
    let total = usage.input? as f64 + read + usage.cache_write.unwrap_or(0) as f64;
    (total > 0.).then(|| 100. * read / total)
}

fn count(n: Option<u64>) -> String {
    n.map_or_else(|| "—".into(), compact_tokens)
}

#[test]
fn cache_share_counts_prompt_reads_and_writes_but_not_generated_tokens() {
    let mut usage = TokenUsage {
        input: Some(30),
        cached_input: Some(60),
        cache_write: Some(10),
        output: Some(100),
        ..Default::default()
    };
    assert_eq!(cache_share(usage), Some(60.));
    usage.cached_input = None;
    assert_eq!(cache_share(usage), None);
    usage.input = Some(0);
    usage.cache_write = Some(0);
    usage.cached_input = Some(0);
    assert_eq!(cache_share(usage), None);
}
