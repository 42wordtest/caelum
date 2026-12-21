use super::setup::Dock;
use crate::{
    Workspace,
    composer::turn::{self, Stop, Submit},
    context::EditMenu,
    live::{Live, live, live_mut},
    ui,
};
use caelum_core::remote::{Checkout, Job, Thread, Turn};
use rune::{El, ScrollPos, TextEdit, Tx, col, row};
use rune_kit::{ButtonVariant, Kit};
use std::{cell::Cell, collections::HashSet, rc::Rc};

#[derive(Default)]
pub(super) struct Editors {
    template_error: Option<String>,
    before_command: TextEdit,
    draft: TextEdit,
    recovery: TextEdit,
    pub(super) reading: Rc<Cell<ScrollPos>>,
    pub(super) far_from_bottom: bool,
    editor: crate::composer::Editor,
    pub(super) summary: Option<String>,
    pub(super) open_work: HashSet<String>,
}

pub(crate) fn focus(l: &mut Live) {
    set_focus(l, true);
}

pub(super) fn set_focus(l: &mut Live, focused: bool) {
    if let Some((id, c)) = l
        .app
        .remote
        .saved
        .selected
        .as_ref()
        .and_then(|id| l.app.remote.saved.checkouts.get_key_value(id))
        && let Some(e) = l.remote.editors.get_mut(c.thread.editor_key(id))
    {
        e.draft.focused = focused;
    }
}

pub(super) fn restore(l: &mut Live, tx: &mut Tx) -> bool {
    if l.panels.screen != crate::panels::Screen::Remote
        || l.panels.placement(l.window_width.get()) == Some(crate::panels::Placement::Page)
    {
        return l.remote.mounted.take().is_some();
    }
    let next = l.app.remote.saved.selected.as_ref().and_then(|id| {
        let c = l.app.remote.saved.checkouts.get(id)?;
        Some((c.thread.editor_key(id), Dock::for_checkout(l, id, c)))
    });
    let previous = l
        .remote
        .mounted
        .as_ref()
        .map(|(key, dock)| (key.as_str(), *dock));
    if next == previous {
        return false;
    }
    if let Some((key, dock)) = next
        && let Some(e) = l.remote.editors.get(key)
    {
        if previous.is_none_or(|(owner, _)| owner != key) {
            let p = e.reading.get();
            let region = format!("remote-transcript-{key}");
            if p.offset[1] < p.max[1] - 1.0 {
                tx.scroll_to_y(region, p.offset[1]);
            } else if l
                .app
                .selected_feed_session()
                .as_ref()
                .and_then(|id| l.catchup.get(id))
                .is_none_or(|mark| mark.reached)
            {
                tx.scroll_to_bottom_instant(region);
            }
        }
        if dock == Dock::Draft {
            tx.scroll_to_y("composer-editor", e.editor.position.get().offset[1]);
        }
    }
    l.remote.mounted = next.map(|(key, dock)| (key.to_owned(), dock));
    true
}

pub(super) fn sync_editor(l: &mut Live) {
    let Some(id) = &l.app.remote.saved.selected else {
        return;
    };
    let Some(c) = l.app.remote.saved.checkouts.get(id) else {
        return;
    };
    let editors = l
        .remote
        .editors
        .entry(c.thread.editor_key(id).to_owned())
        .or_default();
    if editors.draft.text != c.thread.draft {
        editors.draft.replace_text(&c.thread.draft);
        if !c.thread.draft.starts_with('/') {
            editors.before_command.clone_from(&editors.draft);
        }
    }
}

fn changed(s: &mut Workspace, owner: &str) {
    let l = live_mut(s);
    if let Some(e) = l.remote.editors.get_mut(owner) {
        e.template_error = None;
        if !e.draft.text.starts_with('/') {
            e.before_command.clone_from(&e.draft);
        }
    }
    if let Some(id) = &l.app.remote.saved.selected
        && let Some(c) = l.app.remote.saved.checkouts.get_mut(id)
        && c.thread.editor_key(id) == owner
    {
        c.thread
            .draft
            .clone_from(&l.remote.editors[owner].draft.text);
    }
}
pub(crate) fn draft_editor<'a>(l: &'a Live, thread: &str) -> Option<&'a TextEdit> {
    Some(&l.remote.editors.get(thread)?.draft)
}
pub(crate) fn draft_editor_mut<'a>(l: &'a mut Live, thread: &str) -> Option<&'a mut TextEdit> {
    Some(&mut l.remote.editors.get_mut(thread)?.draft)
}
pub(crate) fn send(s: &mut Workspace, tx: &mut Tx, owner: &str) {
    let l = live_mut(s);
    crate::completion::sync_templates(l);
    let Some(id) = l.app.remote.saved.selected.clone() else {
        return;
    };
    let Some(c) = l.app.remote.saved.checkouts.get(&id) else {
        return;
    };
    if c.thread.editor_key(&id) != owner
        || Dock::for_checkout(l, &id, c) != Dock::Draft
        || !l.remote.editors.contains_key(owner)
        || crate::composer::voice::busy(l)
    {
        return;
    }
    if l.remote.editors.get(owner).unwrap().draft.text.trim() == "/stats" {
        let editors = l.remote.editors.get_mut(owner).unwrap();
        editors.draft.clone_from(&editors.before_command);
        editors.template_error = None;
        l.app
            .remote
            .saved
            .checkouts
            .get_mut(&id)
            .unwrap()
            .thread
            .draft
            .clone_from(&editors.draft.text);
        crate::commands::open_stats(s);
        return;
    }
    let editors = l.remote.editors.get_mut(owner).unwrap();
    match l.app.send_remote_draft(&id, &editors.draft.text) {
        Ok(true) => {
            editors.draft.clear();
            editors.before_command.clear();
            editors.draft.focused = true;
            editors.template_error = None;
            crate::composer::voice::sent(l, crate::composer::chrome::Draft::Boat(id, owner.into()));
            tx.scroll_to_bottom(format!("remote-transcript-{owner}"));
            l.schedule();
        }
        Err(error) => editors.template_error = Some(error),
        Ok(false) => {}
    }
}

fn selected(l: &Live) -> Option<(&str, &Checkout)> {
    let saved = &l.app.remote.saved;
    let id = saved.selected.as_deref()?;
    Some((id, saved.checkouts.get(id)?))
}

pub(crate) fn transcript(s: &Workspace, k: &Kit, padding: f32, reduced: bool) -> El {
    let l = live(s);
    let Some((id, c)) = selected(l) else {
        return ui::empty("No remote checkout", "Choose a VM under its project.", k);
    };
    super::transcript::view(s, k, id, c, padding, reduced)
}

pub(crate) fn browse_button(l: &Live, k: &Kit) -> Option<El> {
    let (id, c) = selected(l)?;
    (Dock::for_checkout(l, id, c) == Dock::Draft).then(|| super::threads::button(id, k))
}

pub(crate) fn composer(s: &Workspace, k: &Kit, padding: f32, layers: &mut Vec<El>) -> El {
    let l = live(s);
    let Some((id, c)) = selected(l) else {
        return col();
    };
    if Dock::for_checkout(l, id, c) == Dock::Setup {
        return super::setup::view(s, k, id, c, padding);
    }
    let key = c.thread.editor_key(id);
    let Some(editors) = l.remote.editors.get(key) else {
        return col();
    };
    crate::completion::overlay(s, k, layers);
    let busy = matches!(l.app.remote.feeds.get(id), Some(Job::Busy(_)));
    let status = super::status::status(&l.app.remote, id, c);
    let context_key = format!("composer-context-remote-{key}");
    let mut context = col()
        .key(context_key.clone())
        .w_full()
        .max_h(180.0)
        .gap(6.0)
        .child(
            row()
                .w_full()
                .center_y()
                .gap(6.0)
                .child(status.view(k).key("remote-turn-status").grow(1.0))
                .children(super::stats::pinned(s, k, id, c)),
        );
    let too_long = editors.draft.text.len() > Thread::MAX_MESSAGE_BYTES;
    if let Some(message) = &editors.template_error {
        context = context.child(ui::caption(message, k).color(k.c.danger.fg));
    }
    if too_long {
        context = context.child(ui::caption(
            "Shorten your message to 64 KiB before sending.",
            k,
        ));
    }
    for error in [l.app.remote.jobs.get(id), l.app.remote.feeds.get(id)]
        .into_iter()
        .flatten()
    {
        if let Job::Failed(e) = error {
            context = context.child(ui::caption(e, k).wrap().color(k.c.danger.fg));
        }
    }
    if matches!(l.app.remote.jobs.get(id), Some(Job::Failed(_))) && c.ssh_machine_id().is_none() {
        let owner = id.to_owned();
        context = context.child(
            ui::Button::new("Refresh checkout")
                .icon(&ui::REFRESH)
                .variant(ButtonVariant::GhostMuted)
                .on_press(move |s: &mut Workspace| live_mut(s).app.refresh_remote(&owner))
                .build(k)
                .key("refresh-remote-checkout"),
        );
    }
    if c.thread.turn().run().is_some() && matches!(l.app.remote.feeds.get(id), Some(Job::Failed(_)))
    {
        let owner = id.to_owned();
        context = context.child(
            ui::Button::new("Reconnect to turn")
                .icon(&ui::REFRESH)
                .variant(ButtonVariant::GhostMuted)
                .on_press(move |s: &mut Workspace| live_mut(s).app.follow_remote(&owner))
                .build(k)
                .key("remote-reconnect"),
        );
    }
    if c.thread.turn() == &Turn::Submitting && !busy {
        let a = key.to_owned();
        let recovery = a.clone();
        let b = id.to_owned();
        let d = b.clone();
        context = context
            .child(ui::caption(
                "Check Boat for this message, then reconnect with its prompt ID.",
                k,
            ))
            .child(
                ui::field(&editors.recovery, "Boat prompt ID", "Prompt ID", k)
                    .key("remote-recovery")
                    .on_edit(move |s: &mut Workspace| {
                        &mut live_mut(s).remote.editors.get_mut(&a).unwrap().recovery
                    }),
            )
            .child(
                row()
                    .w_full()
                    .flex_wrap()
                    .gap(6.0)
                    .child(
                        ui::Button::new("Reconnect turn")
                            .on_press(move |s: &mut Workspace| {
                                let l = live_mut(s);
                                l.app
                                    .recover_remote(&b, &l.remote.editors[&recovery].recovery.text);
                            })
                            .build(k),
                    )
                    .child(
                        ui::Button::new("Dismiss submission")
                            .on_press(move |s: &mut Workspace| {
                                live_mut(s).app.dismiss_remote_submission(&d)
                            })
                            .build(k),
                    ),
            );
    }
    let owner = key.to_owned();
    let change_owner = owner.clone();
    let input = crate::composer::message(
        k,
        &editors.draft,
        if !c.thread.can_prompt_provider() {
            if c.ssh_machine_id().is_some() {
                "Choose Codex or OpenCode to start this machine conversation."
            } else {
                "Choose Pi or Codex to start this VM conversation."
            }
        } else {
            "Ask anything…"
        },
        "Enter to send · Shift+Enter for a new line",
    )
    .edit_menu_changed(
        format!("remote-draft-{key}"),
        move |s| {
            live_mut(s)
                .remote
                .editors
                .get_mut(&owner)
                .map(|e| &mut e.draft)
        },
        move |s, tx| {
            crate::completion::changed(s, tx);
            changed(s, &change_owner);
        },
    );
    let controls = if l.app.vm_stopped(id) {
        let owner = id.to_owned();
        turn::actions().child(
            ui::Button::new("Resume")
                .disabled(matches!(
                    l.app.remote.jobs.get(id),
                    Some(Job::Busy(_) | Job::Wait(_) | Job::Deleting(_))
                ))
                .on_press(move |s: &mut Workspace| live_mut(s).app.power_remote(&owner, true))
                .build(k),
        )
    } else {
        let active = l.app.remote_turn_active(id);
        turn::controls(
            k,
            "remote-",
            (!active).then_some(if c.thread.turn() == &Turn::Submitting {
                Submit::Sending
            } else {
                Submit::Send
            }),
            !crate::composer::voice::busy(l) && l.app.can_send_remote(id, &editors.draft.text),
            active.then(|| Stop {
                stopping: l.app.remote.interrupts.contains_key(id)
                    || matches!(c.thread.turn(), Turn::Stopping(_)),
                finishing: matches!(c.thread.turn(), Turn::Finishing(_)),
                label: "Stop this turn",
            }),
        )
    };
    let mounted = l
        .remote
        .mounted
        .as_ref()
        .is_some_and(|(owner, dock)| owner == key && *dock == Dock::Draft);
    let card = ui::composer_card(
        crate::composer::editor(s, &context_key, input, 0., &editors.editor, mounted),
        crate::composer::chrome::toolbar(s, k, controls, None),
        context,
        k,
    );
    crate::composer::chrome::dock(s, k, card, Some(padding), layers)
}
