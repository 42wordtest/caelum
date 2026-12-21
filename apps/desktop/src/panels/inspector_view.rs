//! The docked Files/Changes inspector and its shared surface.
use rune::{El, col, row};
use rune_kit::{Kit, glyphs};

use crate::{Workspace, live::live, quiet_button, ui};

use super::{Screen, changes, checkout_error, files, show};

/// The background for a flush Vercel detail pane.
pub(crate) fn surface(k: &Kit) -> rune::Color {
    k.c.surface_base.mix(k.c.surface_weak, 0.55)
}

pub(crate) fn view(s: &Workspace, k: &Kit) -> El {
    let remote = live(s).panels.screen == Screen::Remote;
    let mut tabs = row().w_full().h(48.).px(10.).center_y().gap(2.);
    for (name, screen) in [("Files", Screen::Files), ("Changes", Screen::Changes)] {
        let selected = live(s).panels.inspector == screen;
        let tab = ui::tab(name, selected, k)
            .on_press(move |s: &mut Workspace| show(s, screen))
            .h(30.0)
            .key(format!("nav-{}", name.to_lowercase()));
        tabs = tabs.child(tab);
    }
    let panel = live(s).panels.inspector;
    tabs = tabs.child(rune::el().grow(1.0));
    if panel == Screen::Files {
        tabs = tabs.children(files::controls(live(s), k));
    }
    let radius = k.radius.lg * 2.;
    let mut content = col()
        .key("inspector-panel")
        .w_full()
        .h_full()
        .min_h(0.0)
        .radius(radius)
        .clip_rounded(radius)
        .continuous_corners()
        .fill(k.c.layer_01)
        .child(
            tabs.child(
                quiet_button(&glyphs::CLOSE, "Hide inspector")
                    .on_press(|s: &mut Workspace| s.inspector.set_open(false))
                    .build(k)
                    .key("close-inspector"),
            ),
        )
        .children((panel == Screen::Changes).then(|| ui::divider(k)));
    if !remote && let Some(error) = checkout_error(s) {
        content = content.child(ui::caption(error, k).color(k.c.danger.fg).padding(12.0));
    }
    // The readers paint their own base, including the space below short files.
    let mut pane = k.clone();
    pane.c.bg_base = k.c.layer_01;
    let body = match (remote, panel) {
        (true, Screen::Changes) => crate::remote::inspector(s, &pane).padding(10.),
        (true, Screen::Files) => files::boat(s, &pane).px(10.).pb(10.),
        (_, Screen::Changes) => changes::changes(s, &pane),
        _ => files::files(s, &pane).px(10.).pb(10.),
    };
    col()
        .w_full()
        .h_full()
        .padding(12.)
        .fill(k.c.bg_base)
        .child(content.child(body))
}
