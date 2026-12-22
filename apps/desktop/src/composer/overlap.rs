use crate::{
    Workspace,
    live::{Live, live_mut, select_session},
    ui,
};
use caelum_core::application::presentation::EditOverlap;
use rune::{El, col, icon, row, text};
use rune_kit::{Kit, glyphs};
use std::collections::BTreeSet;

pub(crate) fn warning(l: &Live, index: usize, k: &Kit) -> Option<El> {
    let overlaps = l.composer.overlaps.borrow_mut().for_session(&l.app, index);
    let expanded = &l.composer.expanded_overlap;
    if overlaps.is_empty() {
        expanded.set(None);
        return None;
    }
    if let [peer] = overlaps.as_slice()
        && peer.paths.len() == 1
    {
        expanded.set(None);
        return Some(link(l, peer, true, k));
    }
    let paths = overlaps
        .iter()
        .flat_map(|peer| &peer.paths)
        .collect::<BTreeSet<_>>();
    let count = paths.len();
    let label = if count == 1 {
        format!("Also editing {}", paths.first().unwrap())
    } else {
        format!("Overlapping edits in {count} files")
    };
    let open = expanded.get() == Some(index);
    let toggle = ui::inline_action(
        row()
            .w_full()
            .h(24.)
            .px(6.)
            .center_y()
            .gap(6.)
            .child(ui::status_dot(k.c.warning.fg))
            .child(
                text(&label)
                    .font(k.ty.small_medium)
                    .color(k.c.text_base)
                    .truncate()
                    .grow(1.)
                    .min_w(0.)
                    .help_when_truncated(&label),
            )
            .children(
                (overlaps.len() > 1)
                    .then(|| ui::caption(format!("{} sessions", overlaps.len()), k)),
            )
            .child(ui::disclosure(open, k)),
        k,
    )
    .key("edit-overlaps")
    .label(&label)
    .expanded(open)
    .focus_ring(1.5, -1.5, k.c.border_focus)
    .on_press(move |s: &mut Workspace| {
        live_mut(s)
            .composer
            .expanded_overlap
            .set((!open).then_some(index))
    });
    let mut group = col()
        .key("edit-overlap-group")
        .w_full()
        .gap(2.)
        .child(toggle);
    if open {
        for peer in &overlaps {
            group = group.child(link(l, peer, false, k));
        }
        group = group.child(ui::divider(k).opacity(0.5).mt(2.));
    }
    Some(group)
}

fn link(l: &Live, peer: &EditOverlap, single: bool, k: &Kit) -> El {
    let index = peer.session;
    let session = &l.app.sessions[index];
    let id = session.local_id;
    let title = if session.title.is_empty() {
        "Untitled session"
    } else {
        &session.title
    };
    let paths = if single {
        format!("Also editing {}", peer.paths[0])
    } else {
        peer.paths.join(", ")
    };
    let label = format!("{title} · {paths}");
    ui::inline_action(
        row()
            .w_full()
            .min_h(24.)
            .pl(if single { 6. } else { 18. })
            .pr(6.)
            .gap(6.)
            .center_y()
            .children(single.then(|| ui::status_dot(k.c.warning.fg)))
            .child(
                text(&paths)
                    .font(k.ty.small)
                    .color(k.c.text_base)
                    .min_w(0.)
                    .grow(1.)
                    .truncate(),
            )
            .child(
                text(title)
                    .font(k.ty.small_medium)
                    .color(k.c.text_accent)
                    .group_color(k.c.text_base)
                    .max_w(168.)
                    .min_w(0.)
                    .truncate(),
            )
            .child(
                icon(&glyphs::ARROW_RIGHT, 14.)
                    .color(k.c.icon_muted)
                    .group_color(k.c.icon_base)
                    .a11y_hidden(),
            ),
        k,
    )
    .key(format!("edit-overlap-{index}"))
    .label(&label)
    .help(label)
    .focus_ring(1.5, -1.5, k.c.border_focus)
    .on_press(move |s: &mut Workspace| {
        let l = live_mut(s);
        if l.app
            .sessions
            .get(index)
            .is_some_and(|session| session.local_id == id)
        {
            l.composer.expanded_overlap.set(None);
            select_session(s, index);
        }
    })
}
