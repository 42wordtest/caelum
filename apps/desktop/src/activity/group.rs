//! One disclosure for consecutive work. Open steps stay separate virtual rows.
use crate::{Workspace, theme::Density, ui};
use caelum_core::application::presentation;
use rune::{El, col, el, row, text};
use rune_kit::Kit;
use std::ops::Range;

pub(crate) enum Step {
    Thought,
    Read,
    Tool,
}

impl Step {
    pub(crate) fn tool(name: &str) -> Option<Self> {
        if name.eq_ignore_ascii_case("subagent") || name.eq_ignore_ascii_case("background shell") {
            None
        } else if name.eq_ignore_ascii_case("read") || name.eq_ignore_ascii_case("read_file") {
            Some(Self::Read)
        } else {
            Some(Self::Tool)
        }
    }
}

#[derive(Clone, Copy, Default, Hash)]
pub(crate) struct Counts {
    thoughts: usize,
    reads: usize,
    tools: usize,
    pub running: Option<usize>,
}

/// Count a step on arrival so finishing it only changes the running state.
pub(crate) fn runs<T>(
    rows: &[T],
    step: impl Fn(&T) -> Option<(Step, bool)>,
) -> impl Iterator<Item = (Range<usize>, Option<Counts>)> {
    let mut start = 0;
    std::iter::from_fn(move || {
        rows.get(start)?;
        let mut counts = Counts::default();
        for (kind, running) in rows[start..].iter().map_while(&step) {
            if running {
                counts.running = Some(start + counts.len());
            }
            match kind {
                Step::Thought => counts.thoughts += 1,
                Step::Read => counts.reads += 1,
                Step::Tool => counts.tools += 1,
            }
        }
        let range = start..start + counts.len().max(1);
        start = range.end;
        Some((range, (counts.len() >= 3).then_some(counts)))
    })
}

impl Counts {
    pub(crate) fn len(self) -> usize {
        self.thoughts + self.reads + self.tools
    }

    fn label(self) -> String {
        [
            (self.thoughts, "thought"),
            (self.reads, "read"),
            (self.tools, "tool call"),
        ]
        .into_iter()
        .filter(|(n, _)| *n > 0)
        .map(|(n, name)| format!("{n} {name}{}", if n == 1 { "" } else { "s" }))
        .collect::<Vec<_>>()
        .join(" · ")
    }
}

#[derive(Clone, Hash)]
pub(crate) struct Disclosure {
    pub key: String,
    pub counts: Counts,
    pub duration_ms: Option<u64>,
    // Individual details and earlier groups can both hold this group open.
    pub open_keys: Vec<String>,
}

pub(crate) struct Running {
    pub label: String,
    pub started_at: Option<u64>,
}

impl Disclosure {
    pub(crate) fn expanded(&self) -> bool {
        !self.open_keys.is_empty()
    }

    pub(crate) fn view(
        &self,
        k: &Kit,
        padding: f32,
        density: Density,
        running: Option<Running>,
        anchor: String,
        toggle: impl Fn(&mut Workspace, &Self) + 'static,
    ) -> El {
        let open = self.expanded();
        let label = self.counts.label();
        let action = if open { "Hide" } else { "Show" };
        let help = format!("{action} {} steps", self.counts.len());
        let active = running.is_some();
        let (status, description) = if let Some(running) = running {
            let time = running.started_at.map(|start| {
                let ms = presentation::now().saturating_sub(start);
                if ms < 60_000 {
                    format!("{}s", ms / 1000)
                } else {
                    presentation::duration(ms)
                }
            });
            let mut description = running.label.clone();
            if let Some(time) = &time {
                description.push_str(&format!(" · {time}"));
            }
            let status = row()
                .center_y()
                .justify_end()
                .gap(8.)
                .min_w(56.)
                .grow(1.)
                .child(
                    ui::caption(&running.label, k)
                        .key("running-step")
                        .min_w(0.)
                        .shrink()
                        .truncate()
                        .help_when_truncated(&running.label),
                )
                .children(time.map(|value| ui::caption(value, k).key("running-time")));
            (Some(status), format!("{description} · {help}"))
        } else if let Some(ms) = self.duration_ms {
            let time = presentation::duration(ms);
            (
                Some(ui::caption(&time, k)),
                format!("Worked for {time} · {help}"),
            )
        } else {
            (None, help.clone())
        };
        let counts = text(&label)
            .font(k.ty.small_medium)
            .color(if open { k.c.text_base } else { k.c.text_muted })
            .group_color(k.c.text_base)
            .min_w(0.)
            .truncate()
            .help_when_truncated(&label);
        let group = self.clone();
        let button = k
            .interactive(
                row()
                    .w_full()
                    .center_y()
                    .gap(8.)
                    .px(6.)
                    .h(28.)
                    .radius(k.radius.md)
                    .hover_group()
                    .child(ui::disclosure(open, k).size(18., 18.).mx(-3.))
                    .child(if active {
                        counts.shrink()
                    } else {
                        counts.grow(1.)
                    })
                    .children(status),
            )
            .role("button")
            .key(&anchor)
            .label(label)
            .description(description)
            .help(help)
            .expanded(open)
            .focusable(true)
            .focus_ring(1.5, 0., k.c.border_focus)
            .on_press_tx(move |s: &mut Workspace, tx| {
                tx.keep_on_screen(&anchor);
                toggle(s, &group);
            });
        col()
            .w_full()
            .px(padding)
            .py(density.folded_py)
            .child(button)
    }
}

/// Continue the guide under the disclosure across independently measured rows.
pub(crate) fn nested(body: El, padding: f32, density: Density, k: &Kit) -> El {
    body.pl(padding + 20.)
        .pt(density.folded_py)
        .pb(density.tool_gap)
        .child(
            el().w(1.)
                .fill(k.c.border_muted)
                .pin(Some(padding + 12.), Some(0.), None, Some(0.))
                .a11y_hidden(),
        )
}
