//! Keep the first unseen reply separate from sidebar unread state: selecting
//! a session acknowledges its dot before its transcript has even mounted.
use super::Live;
use crate::{Workspace, panels::Screen, ui};
use caelum_core::application::{EntryKind, FeedSession, Workspace as App, presentation};
use rune::{El, Tx, row};
use rune_kit::Kit;
use std::{borrow::Cow, collections::HashMap, time::Duration};

#[derive(Default)]
pub(crate) struct State {
    shown: [Option<FeedSession>; 2],
    positions: HashMap<FeedSession, Position>,
}

enum Position {
    Away(Departure),
    CatchingUp(Marker),
}

struct Departure {
    id: String,
    partial: Option<usize>,
    at: chrono::DateTime<chrono::Local>,
}

pub(crate) struct Marker {
    pub reply: String,
    label: String,
    pub reached: bool,
    at_end: Option<f64>,
}

struct Message<'a> {
    id: Cow<'a, str>,
    reply: bool,
    partial: bool,
    bytes: usize,
}

// Only walk the tail when a conversation leaves or returns. A stable ID
// survives older history being prepended and tool groups changing size.
fn messages<'a>(app: &'a App, owner: &FeedSession) -> impl DoubleEndedIterator<Item = Message<'a>> {
    let (local, remote) = match owner {
        FeedSession::Local(i) => (app.sessions.get(*i), None),
        FeedSession::Vm(link) => (None, link.resolve(&app.remote.saved).map(|(_, t)| t)),
    };
    let local = local.into_iter().flat_map(|session| {
        session
            .conversation
            .entries
            .iter()
            .filter_map(move |entry| {
                let reply = entry.kind() == EntryKind::Assistant;
                if !(reply || entry.kind() == EntryKind::User)
                    || !presentation::entry_visible(entry)
                {
                    return None;
                }
                Some(Message {
                    id: session.transcript_id(entry),
                    reply,
                    partial: !entry.complete(),
                    bytes: entry.text.len(),
                })
            })
    });
    let remote = remote.into_iter().flat_map(|thread| {
        thread.lines.iter().enumerate().filter_map(|(i, line)| {
            let reply = line.speaker.is_assistant();
            (reply || line.speaker == caelum_core::remote::Speaker::You).then(|| Message {
                id: crate::remote::line_key(line, i),
                reply,
                partial: line.partial,
                bytes: line.text.len(),
            })
        })
    });
    local.chain(remote)
}

impl Departure {
    fn first_unseen(&self, app: &App, owner: &FeedSession) -> Option<Marker> {
        let mut first = None;
        for message in messages(app, owner).rev() {
            let previous = message.id == self.id;
            if message.reply && (!previous || self.partial.is_some_and(|n| message.bytes > n)) {
                first = Some(message.id);
            }
            if previous {
                return Some(Marker {
                    reply: first?.into_owned(),
                    label: format!("New since {}", self.at.format("%H:%M")),
                    reached: false,
                    at_end: None,
                });
            }
        }
        // Replaced history is not a screenful of unseen answers.
        None
    }
}

impl State {
    pub(crate) fn preview(&mut self, index: usize, reply: &str) {
        self.positions.insert(
            FeedSession::Local(index),
            Position::CatchingUp(Marker {
                reply: reply.into(),
                label: "New since 19:42".into(),
                reached: false,
                at_end: None,
            }),
        );
    }

    pub(crate) fn get(&self, owner: &FeedSession) -> Option<&Marker> {
        match self.positions.get(owner)? {
            Position::CatchingUp(mark) => Some(mark),
            Position::Away(_) => None,
        }
    }

    pub(crate) fn local(&self, index: usize) -> Option<&Marker> {
        self.get(&FeedSession::Local(index))
    }

    pub(super) fn clear(&mut self, owner: &FeedSession) {
        self.positions.remove(owner);
    }

    fn leave(&mut self, app: &App, id: &FeedSession) {
        // Preserve a long update's boundary until the reader gets to the end.
        if self.get(id).is_some_and(|mark| mark.at_end.is_none()) {
            return;
        }
        self.clear(id);
        if let Some(last) = messages(app, id).next_back() {
            self.positions.insert(
                id.clone(),
                Position::Away(Departure {
                    id: last.id.into_owned(),
                    partial: last.partial.then_some(last.bytes),
                    at: chrono::Local::now(),
                }),
            );
        }
    }
}

impl Live {
    // Either pane may be running a timed step, regardless of keyboard focus.
    pub(crate) fn visible_work(&self) -> bool {
        self.catchup.shown.iter().flatten().any(|id| match id {
            FeedSession::Local(i) => self.app.sessions.get(*i).is_some_and(|s| s.working()),
            FeedSession::Vm(_) => self.working(),
        })
    }

    fn visible_transcripts(&self) -> [Option<FeedSession>; 2] {
        if self.app.window_background || self.base_obscured() {
            return [None, None];
        }
        match self.panels.screen {
            Screen::Conversation => [
                self.app.selected.map(FeedSession::Local),
                self.secondary_session().map(FeedSession::Local),
            ],
            Screen::Overview => [None, self.secondary_session().map(FeedSession::Local)],
            Screen::Remote => [self.app.selected_feed_session(), None],
            _ => [None, None],
        }
    }

    pub(super) fn sync_catchup(&mut self, tx: &mut Tx) -> bool {
        let shown = self.visible_transcripts();
        let state = &mut self.catchup;
        let mut changed = false;
        if state.shown != shown {
            let previous = std::mem::replace(&mut state.shown, shown);
            for id in previous.iter().flatten() {
                if !state.shown.iter().flatten().any(|next| next == id) {
                    state.leave(&self.app, id);
                }
            }
        }

        for (pane, id) in state.shown.iter().enumerate() {
            let Some(id) = id else { continue };
            let Some(cursor) = state.positions.get_mut(id) else {
                continue;
            };
            let position = match id {
                FeedSession::Local(i) => self.reading.get(*i).map(|place| place.position.get()),
                FeedSession::Vm(link) => self.remote.reading(&link.thread),
            };
            let at_end = position.is_some_and(|p| p.offset[1] >= p.max[1] - 1.);
            if let Position::Away(away) = cursor {
                let Some(mark) = away.first_unseen(&self.app, id) else {
                    state.positions.remove(id);
                    continue;
                };
                // Returning from another app or a full-window panel doesn't
                // necessarily remount the transcript.
                if at_end {
                    let prefix = if pane == 0 { "live" } else { "split" };
                    mark.jump(prefix, id, tx);
                }
                *cursor = Position::CatchingUp(mark);
                changed = true;
            }
            let Position::CatchingUp(mark) = cursor else {
                continue;
            };
            if at_end {
                // Let a short reply keep its boundary long enough to be read.
                let start = *mark.at_end.get_or_insert(self.clock);
                let remaining = 4. - (self.clock - start);
                if remaining <= 0. {
                    state.positions.remove(id);
                    changed = true;
                } else {
                    tx.wake_after(Duration::from_secs_f64(remaining));
                }
            } else {
                mark.at_end = None;
            }
        }
        changed
    }
}

impl Marker {
    pub(super) fn jump(&self, prefix: &str, owner: &FeedSession, tx: &mut Tx) {
        let (region, row) = match owner {
            FeedSession::Local(i) => (
                format!("{prefix}-transcript-{i}"),
                format!("{prefix}-entry-{i}-{}", self.reply),
            ),
            FeedSession::Vm(link) => (
                format!("remote-transcript-{}", link.thread),
                format!("remote-line-{}-{}", link.thread, self.reply),
            ),
        };
        // Mount the virtual row before placing its divider below the edge fade.
        tx.scroll_center_in_instant(region, &row);
        tx.scroll_key_to(row, 24.);
    }

    pub(crate) fn divider(&self, owner: FeedSession, k: &Kit) -> El {
        row()
            .key("new-since")
            .w_full()
            .gap(10.)
            .center_y()
            .py(6.)
            .child(ui::divider(k).min_w(0.).grow(1.))
            .child(ui::caption(&self.label, k))
            .child(ui::divider(k).min_w(0.).grow(1.))
            .on_visible(move |s: &mut Workspace, shown, _| {
                if shown
                    && let Some(Position::CatchingUp(mark)) =
                        super::live_mut(s).catchup.positions.get_mut(&owner)
                {
                    mark.reached = true;
                }
            })
    }
}
