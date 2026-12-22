use super::setup::Dock;
use crate::{
    Workspace,
    composer::turn::{self, Stop, Submit},
    live::{Live, live, live_mut},
    ui,
};
use caelum_core::remote::{Checkout, Job, Turn, TurnRecovery};
use rune::{El, TextEdit, Tx, row};
use rune_kit::{ButtonVariant, Kit};
use std::collections::HashSet;

#[derive(Default)]
pub(super) struct Editors {
    template_error: Option<String>,
    recovery: TextEdit,
    pub(super) reading: crate::live::Place,
    pub(super) summary: Option<String>,
    pub(super) open_work: HashSet<String>,
}

pub(super) fn restore(l: &mut Live, tx: &mut Tx) -> bool {
    if !l.managed_primary()
        || l.panels.placement(l.window_width.get()) == Some(crate::panels::Placement::Page)
    {
        if l.remote.mounted.is_some() {
            l.park_thread_reading();
        }
        return l.remote.mounted.take().is_some();
    }
    let next = l.app.remote.saved.selected.as_ref().and_then(|id| {
        let c = l.app.remote.saved.checkouts.get(id)?;
        Some((
            c.thread.editor_key(id).to_owned(),
            Dock::for_checkout(l, id, c),
        ))
    });
    if next == l.remote.mounted {
        return false;
    }
    l.park_thread_reading();
    if let Some((key, _)) = &next
        && let Some(e) = l.remote.editors.get(key)
        && l.remote
            .mounted
            .as_ref()
            .is_none_or(|(owner, _)| owner != key)
        && let Some((_, c)) = selected(l)
    {
        let caught_up = l
            .app
            .selected_feed_session()
            .as_ref()
            .and_then(|id| l.catchup.get(id))
            .is_none_or(|mark| mark.reached);
        e.reading
            .restore_thread(key, &c.thread.lines, caught_up, tx);
    }
    l.remote.mounted = next;
    true
}

pub(super) fn sync_editor(l: &mut Live) {
    let Some(id) = &l.app.remote.saved.selected else {
        return;
    };
    let Some(c) = l.app.remote.saved.checkouts.get(id) else {
        return;
    };
    let key = c.thread.editor_key(id);
    l.remote.editors.entry(key.to_owned()).or_default();
    let draft = l.composer.threads.entry(key.to_owned()).or_default();
    if draft.text.text != c.thread.draft {
        draft.text.replace_text(&c.thread.draft);
        if !c.thread.draft.starts_with('/') {
            draft.previous.clone_from(&draft.text);
        }
    }
}

pub(crate) fn changed(l: &mut Live, owner: &str) {
    let Some(draft) = l.composer.threads.get_mut(owner) else {
        return;
    };
    if let Some(e) = l.remote.editors.get_mut(owner) {
        e.template_error = None;
    }
    if !draft.text.text.starts_with('/') {
        draft.previous.clone_from(&draft.text);
    }
    if let Some(id) = &l.app.remote.saved.selected
        && let Some(c) = l.app.remote.saved.checkouts.get_mut(id)
        && c.thread.editor_key(id) == owner
    {
        c.thread.draft.clone_from(&draft.text.text);
    }
}
pub(crate) fn draft_error(
    l: &mut Live,
    owner: &caelum_core::application::FeedSession,
    error: String,
) {
    if let caelum_core::application::FeedSession::Vm(link) = owner
        && let Some(editor) = l.remote.editors.get_mut(&link.thread)
    {
        editor.template_error = Some(error);
    }
}

fn selected(l: &Live) -> Option<(&str, &Checkout)> {
    let saved = &l.app.remote.saved;
    let id = saved.selected.as_deref()?;
    Some((id, saved.checkouts.get(id)?))
}

pub(crate) fn browse_button(l: &Live, k: &Kit) -> Option<El> {
    let (id, c) = selected(l)?;
    (Dock::for_checkout(l, id, c) == Dock::Draft).then(|| super::threads::button(id, k))
}

pub(crate) fn has_draft(l: &Live) -> bool {
    selected(l).is_some_and(|(id, c)| Dock::for_checkout(l, id, c) == Dock::Draft)
}

pub(crate) fn setup_dock(s: &Workspace, k: &Kit, padding: f32) -> Option<El> {
    let l = live(s);
    let (id, c) = selected(l)?;
    (Dock::for_checkout(l, id, c) == Dock::Setup).then(|| super::setup::view(s, k, id, c, padding))
}

pub(crate) fn turn_context(s: &Workspace, k: &Kit, context: El) -> Option<(El, El)> {
    let l = live(s);
    let (id, c) = selected(l)?;
    let key = c.thread.editor_key(id);
    let editors = l.remote.editors.get(key)?;
    let draft = &l.composer.threads.get(key)?.text;
    let recovery = l.app.remote.turn_recovery(id);
    let status = super::status::status(&l.app.remote, id, c);
    let mut context = context.child(
        row()
            .w_full()
            .center_y()
            .gap(6.0)
            .child(status.view(k).key("remote-turn-status").grow(1.0))
            .children(super::stats::pinned(s, k, id, c)),
    );
    if !c.thread.attachments.is_empty() {
        context = context.child(crate::composer::attachment_chips(
            s,
            k,
            None,
            &c.thread.attachments,
        ));
    }
    let too_long = !l.app.remote_prompt_fits(id, &draft.text);
    if !c.thread.can_prompt_provider() {
        context = context.child(ui::caption(
            "Choose Pi or Codex to start this VM conversation.",
            k,
        ));
    }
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
    if recovery == Some(TurnRecovery::Reconnect) {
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
    if recovery == Some(TurnRecovery::ConfirmSubmission) {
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
            !crate::composer::voice::busy(l) && l.app.can_send_remote(id, &draft.text),
            active.then(|| Stop {
                stopping: l.app.remote.interrupts.contains_key(id)
                    || matches!(c.thread.turn(), Turn::Stopping(_)),
                finishing: matches!(c.thread.turn(), Turn::Finishing(_)),
                label: "Stop this turn",
            }),
            None,
        )
    };
    Some((context, controls))
}
