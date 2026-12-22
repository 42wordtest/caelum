//! Project headers are presentation only. Shortcuts, closing and saved tabs
//! always address conversations in the same order as their expanded groups.
use super::{Application, FeedSession, Open, TabItemStatus, TabReorder, status};
use std::collections::HashMap;

const MIN_GROUP: usize = 2;

pub(super) fn surface(slot: rune::El, member: Slot, k: &rune_kit::Kit) -> rune::El {
    let left = if member.header || member.first() && member.pinned {
        k.radius.md
    } else {
        0.
    };
    let right = if member.last() { k.radius.md } else { 0. };
    let fill = k.c.layer_02;
    slot.fill(fill)
        .corners([left, right, right, left])
        .hover_radius(k.radius.md)
        .children((!member.last()).then(|| {
            rune::el()
                .pin(None, Some(0.), Some(-super::layout::GAP), Some(0.))
                .w(super::layout::GAP)
                .fill(fill)
                .a11y_hidden()
        }))
}

pub(super) fn strip_kit(k: &rune_kit::Kit, expanded: bool) -> rune_kit::Kit {
    // Rune paints the strip background under every close/status mark. Let
    // the individual tab surfaces show through when a group is expanded or
    // the window chrome is translucent.
    let mut strip = k.clone();
    let ground = if expanded {
        k.c.layer_02
    } else {
        k.c.surface_weak
    };
    strip.c.bg_deep = rune::Color::TRANSPARENT;
    // Both the tab and the mark paint these states, so composite them once.
    strip.c.hover = rune_kit::over(k.c.hover, ground);
    strip.c.pressed = rune_kit::over(k.c.pressed, ground);
    strip
}

#[derive(Default)]
pub(super) struct Groups {
    projects: HashMap<String, Project>,
    selected: Option<FeedSession>,
}

struct Project {
    start: usize,
    len: usize,
    active: bool,
    collapsed: bool,
    pinned: bool,
}

impl Project {
    fn expanded(&self) -> bool {
        self.active && !self.collapsed
    }
}

impl Groups {
    pub fn sync(&mut self, app: &Application, open: &mut [Open], active: Option<&FeedSession>) {
        let pins = &app.preferences.pinned_projects;
        if !pins.is_empty() {
            open.sort_by_key(|tab| {
                tab.feed()
                    .project_group(app)
                    .and_then(|path| pins.iter().position(|p| p == path))
                    .unwrap_or(usize::MAX)
            });
        }
        let selected = active.and_then(|id| id.project_group(app));
        let mut projects = HashMap::new();
        for (index, tab) in open.iter().enumerate() {
            let Some(path) = tab.feed().project_group(app) else {
                continue;
            };
            let project = projects.entry(path).or_insert_with(|| Project {
                start: index,
                len: 0,
                active: selected == Some(path),
                pinned: app.preferences.pinned_projects.iter().any(|p| p == path),
                collapsed: self.selected.as_ref() == active
                    && self.projects.get(path).is_some_and(|p| p.collapsed),
            });
            project.len += 1;
        }
        // Keep a project's first position and the relative order of its tabs,
        // including when a worktree was opened after a different project.
        let mut next = 0;
        while next < open.len() {
            let start = next;
            next += 1;
            let Some(path) = open[start].feed().project_group(app) else {
                continue;
            };
            let group = projects.get_mut(path).unwrap();
            if group.len < MIN_GROUP {
                continue;
            }
            group.start = start;
            while next < start + group.len {
                let offset = open[next..]
                    .iter()
                    .position(|tab| tab.feed().project_group(app) == Some(path))
                    .unwrap();
                open[next..=next + offset].rotate_right(1);
                next += 1;
            }
        }
        for p in projects.values_mut() {
            p.collapsed &= p.active && (p.pinned || p.len >= MIN_GROUP);
        }
        self.selected = active.cloned();
        self.projects = projects
            .into_iter()
            .map(|(path, p)| (path.to_owned(), p))
            .collect();
    }

    // Inactive headers navigate first. Only the selected project can unfold.
    pub fn select(&mut self, path: &str, open: &[Open], recent: &[FeedSession]) -> Option<Open> {
        let project = self.projects.get_mut(path)?;
        if project.active {
            project.collapsed = !project.collapsed;
            return None;
        }
        let tabs = open.get(project.start..project.start + project.len)?;
        recent
            .iter()
            .rev()
            .find_map(|id| tabs.iter().find(|tab| tab.matches(id)))
            .or_else(|| tabs.first())
            .cloned()
    }

    pub fn collapsed_id(&self, index: usize) -> Option<String> {
        self.projects.iter().find_map(|(path, p)| {
            ((p.pinned || p.len >= MIN_GROUP)
                && !p.expanded()
                && (p.start..p.start + p.len).contains(&index))
            .then(|| format!("project-{path}"))
        })
    }

    pub fn slots(&self, count: usize) -> Vec<Slot> {
        let mut slots = Vec::new();
        let mut index = 0;
        while index < count {
            let group = self.projects.values().find(|p| {
                p.start == index && (p.pinned || p.len >= MIN_GROUP) && index + p.len <= count
            });
            let len = group.map_or(1, |p| p.len);
            let expanded = group.is_some_and(Project::expanded);
            let slot = Slot {
                index,
                start: index,
                len,
                expanded,
                pinned: group.is_some_and(|p| p.pinned),
                header: false,
            };
            if group.is_some_and(|p| !p.pinned) {
                slots.push(Slot {
                    header: true,
                    ..slot
                });
            }
            if group.is_none() || expanded {
                slots.extend((index..index + len).map(|index| Slot { index, ..slot }));
            }
            index += len;
        }
        slots
    }

    pub fn pin(&self, path: &str) -> Option<Slot> {
        let p = self.projects.get(path)?;
        Some(Slot {
            index: p.start,
            start: p.start,
            len: p.len,
            expanded: p.expanded(),
            header: true,
            pinned: true,
        })
    }
}

#[derive(Clone, Copy)]
pub(super) struct Slot {
    pub index: usize,
    start: usize,
    pub len: usize,
    pub expanded: bool,
    pub header: bool,
    pub pinned: bool,
}

impl Slot {
    pub fn first(self) -> bool {
        self.index == self.start
    }

    pub fn last(self) -> bool {
        self.index + 1 == self.start + self.len
    }

    pub fn represents(self, index: usize) -> bool {
        if self.header {
            !self.expanded && (self.start..self.start + self.len).contains(&index)
        } else {
            self.index == index
        }
    }
}

pub(super) fn summary(l: &crate::live::Live, slot: Slot) -> Option<TabItemStatus> {
    l.tabs.open[slot.start..slot.start + slot.len]
        .iter()
        .filter_map(|tab| status(&l.app, tab, false))
        .max_by_key(|s| match s {
            TabItemStatus::Attention => 4,
            TabItemStatus::Failed => 3,
            TabItemStatus::Busy => 2,
            TabItemStatus::Unread => 1,
            TabItemStatus::Saved => 0,
        })
}

pub(super) fn reorder(open: &mut [Open], slots: &[Slot], reorder: TabReorder) {
    let (Some(from), Some(to)) = (slots.get(reorder.from), slots.get(reorder.to)) else {
        return;
    };
    if from.start + from.len > open.len() || to.start + to.len > open.len() {
        return;
    }
    if from.start == to.start {
        if !from.header {
            let (a, b) = (from.index, to.index);
            if a < b {
                open[a..=b].rotate_left(1)
            } else {
                open[b..=a].rotate_right(1)
            }
        }
    } else if from.start < to.start {
        open[from.start..to.start + to.len].rotate_left(from.len);
    } else {
        open[to.start..from.start + from.len].rotate_right(from.len);
    }
}
