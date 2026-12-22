//! Pins are project destinations, not additional numbered conversations.
use super::{TabItemStatus, groups, layout, select};
use crate::{
    Workspace,
    live::{live, live_mut},
    ui,
};
use rune::{El, Tx, col, row};
use rune_kit::Kit;

const SIZE: f32 = 28.;

fn open(s: &mut Workspace, path: &str) {
    let l = live_mut(s);
    if l.tabs.groups.pin(path).is_some() {
        select(s, &format!("project-{path}"));
    } else if let Some(index) = l.app.project_session(path) {
        crate::live::select_session(s, index);
    }
}

pub(super) fn rail(s: &Workspace, k: &Kit, viewport: Option<f32>) -> Option<(El, f32)> {
    let l = live(s);
    let pins = &l.app.preferences.pinned_projects;
    if pins.is_empty() {
        return None;
    }
    // Keep the active conversation and trailing actions reachable at compact widths.
    let pitch = SIZE + layout::GAP;
    let capacity = (viewport.unwrap_or(f32::INFINITY) / 3. / pitch)
        .floor()
        .max(1.);
    let width = capacity.min(pins.len() as f32) * pitch - layout::GAP;
    let mut badges = row().self_start().center_y().gap(layout::GAP);
    for path in pins {
        let id = format!("t-project-{path}");
        let name = crate::checkouts::project_name(&l.app, path);
        let slot = l.tabs.groups.pin(path);
        let expanded = slot.is_some_and(|slot| slot.expanded);
        let status = slot
            .filter(|slot| !slot.expanded)
            .and_then(|slot| groups::summary(l, slot));
        let activity = status.map(|status| match status {
            TabItemStatus::Attention => ("Needs attention", ui::status_dot(k.c.warning.fg)),
            TabItemStatus::Failed => ("Failed", ui::status_dot(k.c.danger.fg)),
            TabItemStatus::Busy => ("Working", super::switching::ring(k)),
            _ => ("Unread", ui::status_dot(k.c.text_accent)),
        });
        let target = path.clone();
        let mut button = ui::inline_action(row().size(SIZE, SIZE).center(), k)
            .key(&id)
            .label(format!("{name} · pinned project"))
            .help(format!("{name}\n{path}"))
            .expanded(expanded)
            .press_on_return()
            .radius(k.radius.md)
            .hover(k.c.hover)
            .on_press(move |s: &mut Workspace, _: &mut Tx| open(s, &target))
            .child(l.feed.project_badge(&l.app, Some(path), k).size(16., 16.));
        if let Some((description, mark)) = activity {
            button =
                button
                    .description(description)
                    .child(mark.pin(None, Some(2.), Some(2.), None));
        }
        if expanded {
            button = button.fill(k.c.layer_02);
        }
        badges = badges.child(crate::context::project_tab(button, path, id));
    }
    let mut rail = col()
        .key("project-pins")
        .size(width, SIZE)
        .scroll_x()
        .child(badges);
    if pins.len() as f32 > capacity {
        rail = rail.scroll_fade(rune::ScrollFade::strength(10.));
    }
    Some((rail, width))
}
