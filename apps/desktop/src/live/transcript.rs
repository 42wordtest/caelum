use std::{
    collections::{HashSet, hash_map::DefaultHasher},
    hash::{Hash, Hasher},
    ops::Range,
};

use caelum_core::application::EntryKind;
use rune::{El, ScrollSpec, TextEdit, col, icon, row, text};
use rune_kit::{ButtonVariant, Kit};

use crate::ui::Button;
use crate::{Workspace, theme, ui};

mod timeline;
use timeline::timeline_row;

pub(crate) mod work_fold;
use work_fold::{Row as FoldedRow, dismissible_notice};

use super::{live, live_mut, open_project};

pub fn transcript(s: &Workspace, k: &Kit, reduced: bool, padding: f32, layers: &mut Vec<El>) -> El {
    if live(s).panels.screen == crate::panels::Screen::Review {
        return crate::panels::view(s, k, layers);
    }
    let live = live(s);
    if live.panels.screen == crate::panels::Screen::Remote {
        return crate::remote::transcript(s, k, padding, reduced);
    }
    let mut content = col()
        .w_full()
        .max_w(theme::READING_WIDTH)
        .px(padding)
        .py(24.0)
        .gap(24.0);
    if let Some(error) = live.app.persistence_error() {
        content = content.child(text(error).font(k.ty.ui).color(k.c.text_accent).wrap());
    }
    if let Some(error) = &live.app.error {
        content = content.child(
            text(error.clone())
                .font(k.ty.ui)
                .color(k.c.text_accent)
                .wrap()
                .selectable(true),
        );
    }
    let Some(index) = live.app.selected else {
        return content
            .self_center()
            .justify_center()
            .child(ui::empty("No project open", "", k).py(0.))
            .child(
                Button::new("Open project")
                    .variant(ButtonVariant::Contrast)
                    .on_press_tx(open_project)
                    .build(k)
                    .self_center()
                    .key("welcome-open"),
            )
            .grow(1.0);
    };
    transcript_for(s, k, index, reduced, padding, false)
}

pub fn transcript_for(
    s: &Workspace,
    k: &Kit,
    index: usize,
    reduced: bool,
    padding: f32,
    split: bool,
) -> El {
    let live = live(s);
    live.capture_density_anchor();
    if index >= live.app.sessions.len() {
        return ui::empty(
            "Session unavailable",
            "Close the split pane or select another session.",
            k,
        );
    }
    let prefix = if split { "split" } else { "live" };
    let peaceful = live.app.preferences.peaceful_mode;
    let density = theme::density(live.app.preferences.density);
    let clearance = transcript_clearance(live);
    let session = &live.app.sessions[index];
    let (raw_visible, rows_hash) = live
        .caches
        .rows
        .borrow_mut()
        .get_or_build(index, session, peaceful);
    let (visible, fold_version) = live.caches.folds.borrow_mut().get_or_build(
        index,
        session,
        &raw_visible,
        rows_hash,
        &live.expanded,
        live.app.preferences.group_tool_calls && !peaceful,
    );
    let mut version = DefaultHasher::new();
    fold_version.hash(&mut version);
    let marker = live.catchup.local(index);
    marker.map(|m| &m.reply).hash(&mut version);
    density.preset.hash(&mut version);
    (clearance.round() as u32).hash(&mut version);
    let count = visible.len();
    let keys = visible.clone();
    let rows = visible.clone();
    let reading = live.reading[index].position.clone();
    let kit = k.clone();
    let transcript_key = format!("{prefix}-transcript-{index}");
    let far_from_bottom = live.reading[index].far_from_bottom;
    let working = session.working();
    let container = viewport(transcript_key, split)
        .on_far_from_bottom_if(160.0, None, move |s, far| {
            super::reading::set_far_from_bottom(s, index, far)
        })
        .on_scroll_offset(move |position| reading.set(position));
    let frame = super::reading::ScrollFrame::new(index, live.reading_position(index));
    live.scroll_frames[usize::from(split)].replace(frame.clone());
    let container = if let Some(frame) = &frame {
        container.drawn_rect_into(&frame.viewport)
    } else {
        container
    };
    let container = container.child(
        row_window(format!("{prefix}-rows-{index}"))
            .virtual_rows(
                count + 2,
                density.estimated_row_height,
                move |s: &Workspace, row| {
                    if row == 0 {
                        return format!("{prefix}-header-{index}").into();
                    }
                    let session = &crate::live::live(s).app.sessions[index];
                    match keys.get(row - 1) {
                        Some(FoldedRow::FoldedWork { group, .. }) => {
                            format!("{prefix}-fold-row-{index}-{}", group.key).into()
                        }
                        Some(FoldedRow::Entry(range) | FoldedRow::Step(range)) => {
                            match session.conversation.entries.get(range.start) {
                                Some(entry) => format!(
                                    "{prefix}-entry-{index}-{}",
                                    session.transcript_id(entry)
                                )
                                .into(),
                                None => format!("{prefix}-tail-{index}").into(),
                            }
                        }
                        None => format!("{prefix}-tail-{index}").into(),
                    }
                },
                move |s: &Workspace, row| {
                    let item = row.checked_sub(1).and_then(|i| rows.get(i));
                    let entries = match item {
                        Some(FoldedRow::FoldedWork { group, .. }) => {
                            let app = &crate::live::live(s).app;
                            let session = &app.sessions[index];
                            let running = group
                                .counts
                                .running
                                .filter(|_| working)
                                .and_then(|i| session.conversation.entries.get(i))
                                .map(|entry| crate::activity::group::Running {
                                    label: caelum_core::application::presentation::running_step(
                                        entry,
                                        &app.checkout_directory(&session.scope.project),
                                    ),
                                    started_at: entry.started_at,
                                });
                            return group.view(
                                &kit,
                                padding,
                                density,
                                running,
                                format!("{prefix}-{}", group.key),
                                move |s, group| work_fold::toggle(s, index, group),
                            );
                        }
                        Some(FoldedRow::Entry(range) | FoldedRow::Step(range)) => {
                            Some(range.clone())
                        }
                        None => (row != 0).then_some(usize::MAX..usize::MAX),
                    };
                    let body =
                        timeline_row(s, &kit, reduced, padding, prefix, index, density, entries);
                    let body = if matches!(item, Some(FoldedRow::Step(_))) {
                        crate::activity::group::nested(body, padding, density, &kit)
                    } else {
                        body
                    };
                    let session = &crate::live::live(s).app.sessions[index];
                    if let Some(frame) = &frame
                        && let Some(entry) =
                            item.and_then(|row| session.conversation.entries.get(row.start()))
                    {
                        return frame.row(session.transcript_id(entry).into_owned(), body);
                    }
                    body
                },
            )
            .transcript_window(version.finish())
            .on_visible_rows(move |s: &mut Workspace, range| {
                let mut mounted = range
                    .filter_map(|row| visible.get(row.checked_sub(1)?))
                    .peekable();
                let first = mounted.peek().map(|row| row.start());
                // A disclosure locates the current prompt but has no media or patch of its own.
                let positions: Vec<_> = mounted
                    .filter(|row| !matches!(row, FoldedRow::FoldedWork { .. }))
                    .map(FoldedRow::start)
                    .collect();
                let l = s.live.as_mut().unwrap();
                let entries = &l.app.sessions[index].conversation.entries;
                let current = first
                    .and_then(|i| entries.get(..=i))
                    .and_then(|loaded| {
                        loaded.iter().rev().find(|e| {
                            e.kind() == EntryKind::User
                                && caelum_core::application::presentation::entry_visible(e)
                        })
                    })
                    .map(|e| l.app.sessions[index].transcript_id(e).into_owned());
                let next: HashSet<_> = positions
                    .iter()
                    .filter_map(|i| {
                        entries
                            .get(*i)
                            .map(|e| (index, l.app.sessions[index].transcript_id(e).into_owned()))
                    })
                    .collect();
                if split {
                    l.secondary_prompt = current.map(|id| (index, id));
                    l.secondary_visible_entries = next;
                } else {
                    l.visible_entries = next;
                    l.current_prompt = current;
                }

                let requested = crate::media::request(s, index, &positions);
                if requested {
                    s.live.as_mut().unwrap().schedule();
                }
                requested
            }),
    );
    let body = if let Some(rail) = crate::panels::task_rail(s, k, index, padding, split) {
        col()
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .child(rail)
            .child(container)
    } else {
        container
    };
    super::reading::wrap_with_jump(
        body,
        live,
        prefix,
        caelum_core::application::FeedSession::Local(index),
        far_from_bottom,
        working,
        (transcript_clearance(live) + 12.0).max(16.0),
        k,
    )
}

pub(crate) fn viewport(key: String, split: bool) -> El {
    col()
        .key(key)
        .role("region")
        .label(if split {
            "Split conversation"
        } else {
            "Conversation"
        })
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .items_center()
        .scroll(ScrollSpec { stick_bottom: true })
        .scroll_edge_fade(20.0)
}

pub(crate) fn row_window(key: String) -> El {
    col()
        .key(key)
        .w_full()
        .max_w(theme::READING_WIDTH)
        .growth(rune::GrowthSpec::default())
}

pub(crate) trait TranscriptWindow {
    fn transcript_window(self, version: u64) -> El;
}

impl TranscriptWindow for El {
    fn transcript_window(self, version: u64) -> El {
        // Measure the whole window before restoring a bookmark. Filling the
        // buffer over later frames can move the anchor after restoration.
        self.virtual_overscan(0.5, 0.1)
            .virtual_fill(rune::VirtualFill::Eager)
            .virtual_rows_version(version)
    }
}

pub(crate) fn transcript_clearance(l: &super::Live) -> f32 {
    if crate::split::stacked_composer(l) {
        0.
    } else {
        crate::composer::clearance()
    }
}
