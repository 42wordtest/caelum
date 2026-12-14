use super::{Anchor, Item, Menu, show};
use crate::{
    Workspace,
    live::{live, live_mut},
    monitor, ui,
};
use rune::{El, PointerPress, icon, row, text};
use rune_kit::{Kit, glyphs};

const TRIGGER: &str = "monitor-trigger";

pub(crate) fn trigger(s: &Workspace, k: &Kit) -> El {
    let current = live(s).app.preferences.monitor.selected;
    let (_, label) = monitor::MODES
        .iter()
        .find(|(mode, _)| *mode == current)
        .unwrap();
    let open_menu = super::is_open_for(s, TRIGGER);
    let chevron = if open_menu {
        &glyphs::CHEVRON_DOWN
    } else {
        &glyphs::CHEVRON_UP
    };
    let button = row()
        .w(110.)
        .h(32.)
        .px(5.)
        .gap(6.)
        .items_center()
        .justify_between()
        .radius(6.)
        .child(
            text(*label)
                .font(k.ty.small_medium)
                .color(k.c.text_muted)
                .group_color(k.c.text_base),
        )
        .child(
            icon(chevron, 14.)
                .color(k.c.icon_muted)
                .group_color(k.c.text_base)
                .a11y_hidden(),
        );
    let button = if open_menu {
        button.fill(ui::tonal_fill(k))
    } else {
        button
    };
    let trigger = ui::inline_action(button, k)
        .label(*label)
        .help("Switch monitor or customise sections")
        .on_press(|s: &mut Workspace| open(s, None))
        .key(TRIGGER)
        .has_popup(rune::HasPopup::Menu);
    row()
        .items_center()
        .gap(12.)
        .child(trigger)
        .child(rune::el().w(1.).h(36.).fill(k.c.border_weak))
}

pub(crate) fn open(s: &mut Workspace, at: Option<PointerPress>) {
    let prefs = &live(s).app.preferences.monitor;
    let mut menu = Menu::new();
    for (mode, name) in monitor::MODES {
        let mut item = Item::new(name, name).key(format!("monitor-{name}"));
        item.selected = Some(mode == prefs.selected);
        menu = menu.item(item);
    }
    menu = menu.separator();
    let sections = monitor::sections(prefs.selected);
    for &name in sections {
        let mut item = Item::new(name, name).key(format!("monitor-{name}"));
        item.selected = Some(!prefs.hidden_sections.contains(name));
        menu = menu.item(item);
    }
    if sections
        .iter()
        .any(|&name| prefs.hidden_sections.contains(name))
    {
        menu = menu
            .separator()
            .item(Item::new("reset", "Restore defaults"));
    }
    show(
        s,
        at.map_or(Anchor::Monitor, Anchor::Point),
        TRIGGER.into(),
        menu,
        move |s, pick, tx| {
            let prefs = &mut live_mut(s).app.preferences.monitor;
            if let Some((kind, _)) = monitor::MODES.into_iter().find(|(_, name)| *name == pick) {
                if kind != prefs.selected {
                    monitor::toggle(s, Some(kind), tx);
                }
            } else if pick == "reset" {
                for &name in sections {
                    prefs.hidden_sections.remove(name);
                }
            } else if sections.contains(&pick) && !prefs.hidden_sections.remove(pick) {
                prefs.hidden_sections.insert(pick.to_owned());
            }
        },
    );
}
