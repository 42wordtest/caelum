use super::{Anchor, Item, Menu, show};
use crate::{
    Workspace,
    live::{live, live_mut},
    monitor, ui,
};
use rune::{El, PointerPress};
use rune_kit::{Kit, glyphs};

const TRIGGER: &str = "monitor-trigger";

pub(crate) fn trigger(s: &Workspace, k: &Kit) -> El {
    let current = live(s).app.preferences.monitor.selected;
    let (_, label) = monitor::MODES
        .iter()
        .find(|(mode, _)| *mode == current)
        .unwrap();
    ui::Button::new(*label)
        .icon(&glyphs::CHEVRON_DOWN)
        .on_press(|s: &mut Workspace| open(s, None))
        .build(k)
        .self_center()
        .key(TRIGGER)
        .has_popup(rune::HasPopup::Menu)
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
