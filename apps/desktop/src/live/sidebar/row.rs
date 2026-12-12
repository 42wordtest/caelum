use crate::ui;
use caelum_core::application::FeedSession;
use rune::{Align, Anim, Color, El, Side, col, row, text};
use rune_kit::Kit;

pub(super) const HEIGHT: f32 = 54.0;

pub(super) fn key(session: &FeedSession) -> String {
    match session {
        FeedSession::Local(i) => format!("live-session-{i}"),
        FeedSession::Vm(link) => format!("vm-session-{}/{}", link.checkout, link.thread),
    }
}

pub(super) struct Child {
    pub key: String,
    pub label: Option<String>,
    pub help: String,
}

pub(super) struct Card<'a> {
    pub glyph: Option<El>,
    pub indicator_help: &'a str,
    pub child: Option<Child>,
    pub owner: Option<&'a str>,
    pub pull_request: Option<El>,
    pub status: Option<(&'a str, &'a str, Color, Option<String>)>,
    pub detail: &'a str,
    pub ssh: Option<&'a str>,
    pub title: &'a str,
    pub age: &'a str,
    pub mark: Option<El>,
    pub actions: Option<(El, bool)>,
}

pub(super) fn provider_help(provider: &str, model: Option<&str>) -> String {
    match model.filter(|model| !model.is_empty()) {
        Some(model) => format!("{provider} · {model}"),
        None => provider.to_owned(),
    }
}

fn trailing(age: &str, actions: Option<(El, bool)>, k: &Kit) -> El {
    let age = ui::metadata(age, k)
        .key("session-age")
        .align(Align::End)
        .color(k.c.text_faint);
    let Some((actions, revealed)) = actions else {
        return age;
    };
    // Let the wider of the timestamp and controls size one shared slot.
    // Clear the outgoing content before fading in its replacement.
    row()
        .equal_columns(1)
        .center_y()
        .child(
            age.grid_cell(0)
                .group_opacity(if revealed { 0.0 } else { 1.0 }, 0.0)
                .group_motion(Anim::INSTANT, k.motion.control),
        )
        .child(
            actions
                .grid_cell(0)
                .justify_end()
                .mr(-6.) // Align the last glyph with the project disclosure.
                .group_opacity(if revealed { 1.0 } else { 0.0 }, 1.0)
                .group_motion(k.motion.control, Anim::INSTANT),
        )
}

impl Card<'_> {
    pub fn build(mut self, k: &Kit, selected: bool, position: usize, count: usize) -> El {
        let title = ui::tabs::title_line(self.title);
        let heading = row()
            .w_full()
            .gap(6.0)
            .center_y()
            .child(
                row()
                    .size(14., 20.)
                    .center()
                    .help(self.indicator_help)
                    .help_side(Side::Right)
                    .children(self.mark.take())
                    .children(self.glyph.take()),
            )
            .child(
                text(title)
                    .font(rune::TextStyle {
                        weight: if selected {
                            600.0
                        } else {
                            k.ty.ui_medium.weight
                        },
                        ..crate::theme::row_title(k)
                    })
                    .color(k.c.text_base)
                    .truncate()
                    .help_when_truncated(title)
                    .help_side(Side::Right)
                    .min_w(0.0)
                    .grow(1.0),
            );
        let content = if self.child.is_none()
            && self.owner.is_none()
            && self.detail.is_empty()
            && self.ssh.is_none()
            && self.pull_request.is_none()
            && self.status.is_none()
        {
            heading.h(32.).child(trailing(self.age, self.actions, k))
        } else {
            col()
                .w_full()
                .h(HEIGHT - 4.0)
                .py(6.0)
                .gap(2.0)
                .child(heading)
                .child(self.metadata(k))
        };
        let hover =
            k.c.hover
                .alpha(k.c.hover.a * if selected { 0.3 } else { 0.7 });
        k.interactive_with(
            content
                .px(8.0)
                .hover_group()
                .hover_motion(k.motion.control, k.motion.control),
            hover,
            k.c.pressed,
        )
        .role("listitem")
        .label(title)
        .focusable(true)
        .focus_selected(selected)
        .focus_group()
        .focus_ring(1.5, -1.5, k.c.border_focus)
        .position_in_set(position + 1, count)
    }

    fn metadata(self, k: &Kit) -> El {
        let child = self.child.is_some();
        let show_parent = self.child.as_ref().is_some_and(|c| c.label.is_some());
        let show_detail = !child
            && !self.detail.is_empty()
            && (self.pull_request.is_none() || (self.owner.is_none() && self.status.is_none()))
            && self
                .status
                .as_ref()
                .is_none_or(|(_, _, _, key)| key.is_none());
        let status = self.status.map(|(value, label, ink, key)| {
            let status = text(value)
                .font(k.ty.small)
                .color(ink)
                .role("status")
                .label(label);
            // Let the parent title yield to a short status before truncating both.
            let status = if show_parent {
                status
            } else {
                status.max_w(128.0).truncate().help_when_truncated(label)
            };
            match key {
                Some(key) => status.key(key),
                None => status,
            }
        });
        let separator = || text("·").font(k.ty.small).color(k.c.text_faint);
        let separate_detail = show_detail && (self.owner.is_some() || status.is_some());
        let separate_status =
            (child || self.owner.is_some()) && self.pull_request.is_none() && status.is_some();
        let gap = if show_detail || show_parent { 4.0 } else { 2.0 };
        let mut meta = row()
            .w_full()
            .h(16.0)
            .gap(gap)
            .center_y()
            .pl(if self.ssh.is_some() || child { 0. } else { 20. });
        if let Some(child) = self.child {
            let label = text(child.label.as_deref().unwrap_or("Child"))
                .font(k.ty.small)
                .color(k.c.text_muted)
                .key(child.key);
            meta = meta
                .help(child.help)
                .help_side(Side::Right)
                .child(
                    rune::icon(&ui::REPLY, 14.)
                        .color(k.c.icon_muted)
                        .mr(6. - gap)
                        .a11y_hidden(),
                )
                .child(if show_parent { label.truncate() } else { label })
                .children(self.owner.is_some().then(separator));
        }
        let meta = meta
            .children(self.ssh.map(|endpoint| {
                rune::icon(&ui::SERVER, 14.)
                    .color(k.c.icon_muted)
                    .mr(6. - gap)
                    .help(endpoint)
                    .help_side(Side::Right)
                    .a11y_hidden()
            }))
            .children(self.owner.map(|owner| {
                let mut label = text(owner)
                    .font(k.ty.small)
                    .color(k.c.text_muted)
                    .min_w(0.0)
                    .shrink();
                if show_detail || self.pull_request.is_some() || status.is_some() {
                    label = label.max_w(100.);
                }
                if let Some(endpoint) = self.ssh {
                    label
                        .truncate_middle()
                        .help(endpoint)
                        .help_side(Side::Right)
                } else {
                    label.truncate().help_when_truncated(owner)
                }
            }))
            .children(separate_status.then(separator))
            .children(self.pull_request)
            .children(status)
            .children(separate_detail.then(separator));
        let end = trailing(self.age, self.actions, k);
        if show_detail {
            let detail = ui::metadata(self.detail, k).truncate().min_w(0.0).grow(1.0);
            if let Some(endpoint) = self.ssh {
                meta.child(detail.help(endpoint).help_side(Side::Right))
            } else {
                meta.child(detail.help_when_truncated(self.detail))
            }
            .child(end)
        } else {
            meta.child(end.grow(1.0))
        }
    }
}
