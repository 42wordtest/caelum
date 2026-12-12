//! The titlebar's open threads: browser-style tabs over an explicit working set.
//!
//! A tab is a conversation the user opened, not a row from the recency feed. Selecting a
//! session opens it, switching never reorders the set, and closing a tab removes only the
//! tab: the session, its draft and any running work stay untouched in the sidebar.

use crate::{
    PLUS, Workspace,
    live::{live, live_mut},
    ui,
};
use caelum_core::{
    application::{
        FeedSession, Workspace as Application,
        presentation::{excerpt, latest_assistant_message},
    },
    remote::VmLink,
};
use rune::{El, Tx, row};
use rune_kit::{
    ControlSize, IconButton, IconButtonVariant, Kit, glyphs,
    shell::{
        TabDragState, TabItem, TabItemStatus, TabOrientation, TabOverflow, TabReorder, TabStrip,
        TabWords,
    },
};

#[derive(Clone)]
pub(crate) enum Open {
    Local {
        index: usize,
        remote_id: Option<String>,
    },
    Vm(VmLink),
}

impl Open {
    fn from_feed(app: &Application, feed: &FeedSession) -> Option<Self> {
        match feed {
            FeedSession::Local(index) => {
                let session = app.sessions.get(*index)?;
                (!session.forgotten() && !session.archived()).then(|| Self::Local {
                    index: *index,
                    remote_id: session.remote_id.clone(),
                })
            }
            FeedSession::Vm(link) => app.can_open_vm_thread(link).then(|| Self::Vm(link.clone())),
        }
    }

    fn feed(&self) -> FeedSession {
        match self {
            Self::Local { index, .. } => FeedSession::Local(*index),
            Self::Vm(link) => FeedSession::Vm(link.clone()),
        }
    }

    fn matches(&self, feed: &FeedSession) -> bool {
        match (self, feed) {
            (Self::Local { index, .. }, FeedSession::Local(other)) => index == other,
            (Self::Vm(link), FeedSession::Vm(other)) => link == other,
            _ => false,
        }
    }

    fn id(&self) -> String {
        match self {
            // The local slot stays the same from draft through attach and does not depend on
            // a provider conversation id that can repeat across projects or providers.
            Self::Local { index, .. } => format!("local-{index}"),
            // Length-prefix the checkout so no two VM links can share one string.
            Self::Vm(link) => format!(
                "vm-{}-{}-{}",
                link.checkout.len(),
                link.checkout,
                link.thread
            ),
        }
    }

    fn target(&self, app: &Application) -> Option<FeedSession> {
        match self {
            Self::Local {
                index, remote_id, ..
            } => {
                let session = app
                    .sessions
                    .get(*index)
                    .filter(|session| !session.forgotten() && !session.archived())?;
                if remote_id
                    .as_ref()
                    .zip(session.remote_id.as_ref())
                    .is_some_and(|(want, now)| want != now)
                {
                    return None;
                }
                Some(FeedSession::Local(*index))
            }
            Self::Vm(link) => app
                .can_open_vm_thread(link)
                .then(|| FeedSession::Vm(link.clone())),
        }
    }
}

pub(crate) struct Close {
    pub(crate) was_active: bool,
    pub(crate) next: Option<Open>,
}

#[derive(Default)]
pub struct State {
    open: Vec<Open>,
    drag: TabDragState,
    locked_wide_slot: Option<usize>,
    revealed: Option<(usize, usize, u32)>,
}

impl State {
    /// Drop tabs whose conversations vanished or were archived, then open the active
    /// conversation if the titlebar is showing it. Recency never enters here: order is the
    /// order the user opened (or dragged) the tabs in.
    pub(crate) fn sync(&mut self, app: &Application, active: Option<&FeedSession>, allow: bool) {
        let mut open: Vec<Open> = Vec::with_capacity(self.open.len() + 1);
        let linked: Vec<VmLink> = if self.open.iter().any(|tab| matches!(tab, Open::Vm(_))) {
            (0..app.sessions.len())
                .filter(|&index| {
                    app.sessions
                        .get(index)
                        .is_some_and(|session| !session.forgotten() && !session.archived())
                })
                .filter_map(|index| app.linked_vm(index).cloned())
                .collect()
        } else {
            Vec::new()
        };
        for mut tab in self.open.drain(..) {
            match &mut tab {
                Open::Local { index, remote_id } => {
                    let Some(session) = app
                        .sessions
                        .get(*index)
                        .filter(|session| !session.forgotten() && !session.archived())
                    else {
                        continue;
                    };
                    // The local slot is the tab's identity. A keyed owner that turned into a
                    // different keyed session means the slot no longer holds this tab; drop it
                    // instead of acting on the replacement. Draft -> keyed, keyed -> draft and
                    // draft -> project attaches keep the same slot and stay open.
                    if remote_id
                        .as_ref()
                        .zip(session.remote_id.as_ref())
                        .is_some_and(|(want, now)| want != now)
                    {
                        continue;
                    }
                    *remote_id = session.remote_id.clone();
                    if !open.iter().any(|existing| existing.matches(&tab.feed())) {
                        open.push(tab);
                    }
                }
                Open::Vm(link) => {
                    if app.can_open_vm_thread(link)
                        && link.resolve(&app.remote.saved).is_some()
                        && !linked.iter().any(|local| local == link)
                        && !open.iter().any(|existing| existing.matches(&tab.feed()))
                    {
                        open.push(tab);
                    }
                }
            }
        }
        self.open = open;
        if allow
            && let Some(active) = active
            && !self.open.iter().any(|tab| tab.matches(active))
            && let Some(tab) = Open::from_feed(app, active)
        {
            self.open.push(tab);
        }
    }

    fn position(&self, feed: &FeedSession) -> Option<usize> {
        self.open.iter().position(|tab| tab.matches(feed))
    }

    // Reveal on selection or resize, but let the user scroll away to browse other tabs.
    pub(crate) fn reveal(&mut self, active: Option<&FeedSession>, width: f32, tx: &mut Tx) {
        let target = active
            .and_then(|feed| self.position(feed))
            .map(|index| (index, self.open.len(), width as u32));
        if self.revealed != target {
            self.revealed = target;
            if let Some((index, ..)) = target {
                tx.scroll_into_view(format!("t-{}", self.open[index].id()));
            }
        }
    }

    fn get(&self, id: &str) -> Option<Open> {
        self.open.iter().find(|tab| tab.id() == id).cloned()
    }

    pub(crate) fn close(&mut self, id: &str, active: Option<&FeedSession>) -> Close {
        let Some(position) = self.open.iter().position(|tab| tab.id() == id) else {
            return Close {
                was_active: false,
                next: None,
            };
        };
        let removed = self.open.remove(position);
        let was_active = active.is_some_and(|active| removed.matches(active));
        let next = was_active
            .then(|| {
                self.open
                    .get(position.min(self.open.len().saturating_sub(1)))
                    .cloned()
            })
            .flatten();
        Close { was_active, next }
    }

    fn reorder(&mut self, reorder: &TabReorder) {
        if reorder.from >= self.open.len() || reorder.to >= self.open.len() {
            return;
        }
        let tab = self.open.remove(reorder.from);
        self.open.insert(reorder.to, tab);
    }
}

fn activate(s: &mut Workspace, tab: &Open) {
    let target = tab.target(&live(s).app);
    match target {
        Some(FeedSession::Local(index)) => crate::live::select_session(s, index),
        Some(FeedSession::Vm(link)) => crate::remote::open_session_row(s, &link),
        None => {}
    }
}

pub(crate) fn select(s: &mut Workspace, id: &str) {
    let tab = live(s).tabs.get(id);
    if let Some(tab) = tab {
        // The switcher can reselect the active tab after the user scrolled it away.
        live_mut(s).tabs.revealed = None;
        activate(s, &tab);
    }
}

pub(crate) fn close(s: &mut Workspace, id: &str) {
    let active = {
        let l = live_mut(s);
        let active = l.app.selected_feed_session();
        let outcome = l.tabs.close(id, active.as_ref());
        if !outcome.was_active {
            return;
        }
        outcome.next
    };
    match active {
        Some(tab) => activate(s, &tab),
        // Closing the last tab leaves the conversation in the sidebar and its draft intact;
        // it does not archive the session or stop its work.
        None => crate::home::open(s),
    }
}

pub(crate) fn reorder(s: &mut Workspace, reorder: TabReorder) {
    live_mut(s).tabs.reorder(&reorder);
}

pub(crate) fn new_thread(s: &mut Workspace) {
    s.new_session();
    if let Some(l) = &mut s.live {
        l.sync_tabs();
    }
}

/// A first prompt can span several paragraphs. Keep navigation rows one line.
pub(crate) fn title_line(value: &str) -> &str {
    value
        .lines()
        .map(str::trim)
        .find(|line| !line.is_empty())
        .unwrap_or_default()
}

fn status(
    l: &caelum_core::application::Workspace,
    tab: &Open,
    active: bool,
) -> Option<TabItemStatus> {
    let status = match tab {
        Open::Local { index, .. } => {
            let session = l.sessions.get(*index)?;
            if l.needs_input(session) {
                Some(TabItemStatus::Attention)
            } else if session.working() {
                Some(TabItemStatus::Busy)
            } else if session.error.is_some() || session.conversation.failure.notice().is_some() {
                Some(TabItemStatus::Failed)
            } else if session.unread {
                Some(TabItemStatus::Unread)
            } else {
                None
            }
        }
        Open::Vm(link) => {
            let feed = FeedSession::Vm(link.clone());
            matches!(
                l.session_bucket(&feed),
                caelum_core::application::SessionBucket::Running
            )
            .then_some(TabItemStatus::Busy)
        }
    };
    // The dots stay off the active tab; the busy ring stays on.
    status.filter(|status| !active || *status == TabItemStatus::Busy)
}

fn identity<'a>(app: &'a Application, tab: &Open) -> (&'a str, &'static str) {
    match tab {
        Open::Local { index, .. } => {
            let session = &app.sessions[*index];
            (
                title_line(session.display_title()),
                ui::provider_name(session.scope.provider),
            )
        }
        Open::Vm(link) => link
            .resolve(&app.remote.saved)
            .map_or(("Untitled session", "VM"), |(_, thread)| {
                (title_line(thread.title()), thread.provider.name())
            }),
    }
}

fn context(l: &crate::live::Live, tab: &Open) -> String {
    match tab {
        Open::Local { index, .. } => {
            let session = &l.app.sessions[*index];
            let location = crate::checkouts::session_context(l, session);
            let path = &session.scope.project;
            if session.unbound {
                location
            } else if let Some(source) = l.app.ssh_source(path) {
                let project = crate::checkouts::project_name(&l.app, l.app.group_path(source));
                format!("{project} · SSH {location}")
            } else if l
                .app
                .native_checkout(path)
                .is_some_and(|c| c.ssh_machine_id().is_some())
            {
                format!("SSH {location}")
            } else {
                location
            }
        }
        Open::Vm(link) => link.resolve(&l.app.remote.saved).map_or_else(
            || "VM".into(),
            |(c, _)| crate::checkouts::vm_context(&l.app, c),
        ),
    }
}

fn preview(s: &Workspace, tab: &Open, title: &str, provider: &str) -> String {
    let l = live(s);
    let context = context(l, tab);
    let snippet = match tab {
        Open::Local { index, .. } => {
            let session = &l.app.sessions[*index];
            crate::activity::session_activity(s, *index)
                .map(|a| a.label)
                .or_else(|| {
                    session
                        .error
                        .as_deref()
                        .or_else(|| {
                            session
                                .conversation
                                .failure
                                .notice()
                                .map(|n| n.message.as_str())
                        })
                        .map(excerpt)
                })
                .or_else(|| latest_assistant_message(&session.conversation.entries))
        }
        Open::Vm(link) => {
            let Some((c, t)) = link.resolve(&l.app.remote.saved) else {
                return title.into();
            };
            (c.thread.editor_key(&link.checkout) == link.thread)
                .then(|| crate::remote::thread_activity(&l.app.remote, &link.checkout, c))
                .flatten()
                .or_else(|| {
                    t.lines
                        .iter()
                        .rev()
                        .find(|line| line.speaker.is_assistant())
                        .map(|line| excerpt(&line.text))
                })
        }
    };
    let mut help = format!("{title}\n{context} · {provider}");
    if let Some(mut text) = snippet {
        if ui::markdown::has_markup(&text) {
            text = ui::markdown::plain_text(&text, None);
        }
        if text.is_empty() || text == title {
            return help;
        }
        if let Some((end, _)) = text.char_indices().nth(120) {
            let end = text[..end]
                .rfind(' ')
                .filter(|i| *i >= end / 2)
                .unwrap_or(end);
            text.truncate(end);
            text.push('…');
        }
        help.push('\n');
        help.push_str(&text);
    }
    help
}

struct Label<'a> {
    tab: &'a Open,
    title: &'a str,
    provider: &'static str,
    status: Option<TabItemStatus>,
    wide: bool,
    width: f32,
}

fn item<'a>(
    s: &'a Workspace,
    k: &Kit,
    label: Label<'a>,
    wide_width: f32,
) -> TabItem<'a, Workspace> {
    let l = live(s);
    let Label {
        tab,
        title,
        provider,
        status,
        wide,
        ..
    } = label;
    let id = tab.id();
    let badge = l
        .feed
        .project_badge(&l.app, tab.feed().project_group(&l.app), k)
        .size(16., 16.);
    let editor = match tab {
        Open::Local { index, .. } => {
            crate::commands::rename::view(s, *index, crate::commands::rename::Place::Heading, k)
        }
        Open::Vm(_) => None,
    };
    let help = (editor.is_none()
        && l.tabs.drag.hovered() == Some(&id)
        && l.tabs.drag.dragging().is_none())
    .then(|| preview(s, tab, title, provider));
    let mut item = TabItem::new(id, title)
        .status(status)
        .avatar(badge)
        .closable(true);
    if let Some(editor) = editor {
        item = item.editor(editor);
    }
    item.decorate(move |mut slot, _| {
        if wide {
            slot = slot.w(wide_width);
        }
        if let Some(help) = help {
            slot = slot.help(help).help_side(rune::Side::Bottom);
        }
        slot
    })
}

pub(super) fn plus(k: &Kit) -> El {
    IconButton::new(&PLUS)
        .control_size(ControlSize::Small)
        .variant(IconButtonVariant::GhostMuted)
        .label("New thread")
        .help("New thread in this worktree and provider")
        .on_press(new_thread)
        .build(k)
        .key("thread-tabs-new")
}

pub(crate) fn strip(s: &Workspace, k: &Kit, viewport: Option<f32>) -> El {
    let l = live(s);
    let count = l.tabs.open.len();
    let selected = l
        .app
        .selected_feed_session()
        .and_then(|feed| l.tabs.position(&feed));
    let active = selected.map(|i| l.tabs.open[i].id());
    // While Rune locks widths for successive closes, keep the extra space at
    // the same position so the next close button lands under the pointer.
    let wide_slot = if l.tabs.drag.dragging().is_some() {
        None
    } else if l.tabs.drag.width_lock.is_some() {
        l.tabs.locked_wide_slot.filter(|&i| i < count)
    } else {
        selected.filter(|_| count > 1)
    };
    let font = rune::TextStyle {
        weight: k.ty.ui_medium.weight,
        tracking: 0.,
        ..k.ty.ui_compact
    };
    let labels: Vec<_> = l
        .tabs
        .open
        .iter()
        .enumerate()
        .map(|(i, tab)| {
            let active = selected == Some(i);
            let (title, provider) = identity(&l.app, tab);
            let status = status(&l.app, tab, active);
            // Rune reserves the close slot and a 16pt fade on active and marked tabs.
            let width = rune::text::measure(title, &[], font, None).0
                + if active || status.is_some() { 74. } else { 38. };
            Label {
                tab,
                title,
                provider,
                status,
                wide: wide_slot == Some(i),
                width,
            }
        })
        .collect();
    const MIN_WIDTH: f32 = 132.0;
    const GAP: f32 = 3.0;
    let max_width = if let [label] = labels.as_slice() {
        label.width.clamp(168., 520.)
    } else {
        224.
    };
    let overflow = TabOverflow::ShrinkThenScroll {
        min_width: MIN_WIDTH,
        max_width,
        pinned_width: 36.0,
        fade_width: 12.0,
    };
    // Reserve the extra width before Rune divides the rest.
    let extra = if wide_slot.is_some() { 32. } else { 0. };
    let lane = viewport.map(|w| w - extra);
    let space = |trailing: f32| {
        l.tabs.drag.width_lock.unwrap_or_else(|| {
            lane.map_or(max_width, |w| {
                overflow.tab_width(w - trailing - GAP, count, 0, GAP)
            })
        })
    };
    let base = space(28.);
    // Decide before reserving the switcher, so it can't make itself necessary.
    let crowded = count > 1
        && (labels
            .iter()
            .any(|l| l.width > base + if l.wide { extra } else { 0. })
            || lane.is_some_and(|w| count as f32 * (base + GAP) + 28. > w + 0.5));
    let trailing_width = if crowded { 56. + GAP } else { 28. };
    let wide_width = space(trailing_width) + extra;
    let items = labels
        .into_iter()
        .map(|label| item(s, k, label, wide_width));
    let trailing = if crowded {
        row()
            .center_y()
            .gap(GAP)
            .child(plus(k))
            .child(crate::context::tab_switcher(
                s,
                k,
                "thread-switcher",
                "Open threads",
                |l| {
                    let active = l.app.selected_feed_session();
                    l.tabs
                        .open
                        .iter()
                        .map(|tab| {
                            let (title, provider) = identity(&l.app, tab);
                            let project = context(l, tab);
                            crate::context::Tab {
                                id: tab.id(),
                                title: title.to_owned(),
                                detail: Some(format!("{project} · {provider}")),
                                selected: active.as_ref().is_some_and(|feed| tab.matches(feed)),
                            }
                        })
                        .collect()
                },
                |s, id, _| select(s, id),
            ))
    } else {
        plus(k)
    };
    TabStrip::new("thread-tabs-bar", TabOrientation::Horizontal)
        .label("Open threads")
        .tabs(items)
        .active(active.as_deref())
        .viewport_width(lane)
        .gap(GAP)
        .overflow(overflow)
        .drag_state(&l.tabs.drag, |s: &mut Workspace| &mut live_mut(s).tabs.drag)
        .close_icon(&glyphs::CLOSE)
        .close_tab_stop(true)
        .words(TabWords {
            close: "Close tab",
            busy: "Working",
            attention: "Needs attention",
            unread: "Unread",
            failed: "Failed",
        })
        .trailing_action(trailing)
        .trailing_width(trailing_width)
        // Only the hovered tab needs to inspect its transcript. Rune supplies
        // the normal help delay and dismisses the preview on pointer exit.
        .on_hover(|s: &mut Workspace, _, _, tx| {
            if live(s).tabs.drag.dragging().is_some() {
                tx.live_only();
            }
        })
        .on_select(|s: &mut Workspace, id: &str, _: &mut Tx| select(s, id))
        .on_close(move |s: &mut Workspace, id: &str, _: &mut Tx| {
            live_mut(s).tabs.locked_wide_slot = wide_slot;
            close(s, id);
        })
        .on_reorder(|s: &mut Workspace, reorder: TabReorder, _: &mut Tx| self::reorder(s, reorder))
        .build(k)
}
