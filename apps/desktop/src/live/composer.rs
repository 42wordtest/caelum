use caelum_core::application::{
    ExternalSession,
    presentation::{ActivityKind, activity},
};
use rune::{El, TextStyle, col, row, text_input};
use rune_kit::{ButtonVariant, Kit};

use crate::composer::chrome;
use crate::context::EditMenu;
use crate::ui::Button;
use crate::{SEND, STOP, Workspace, on_key, ui};

use super::{live, live_mut};

pub fn composer(s: &Workspace, k: &Kit, padding: f32, wide: bool, layers: &mut Vec<El>) -> El {
    let Some(index) = crate::split::composer_target(live(s)) else {
        return col();
    };
    let external = external_bar(s, index, k);
    if let Some(prompt) = crate::questions::active(live(s), index) {
        return crate::questions::view(s, k, index, prompt, padding, external);
    }
    if live(s).commands.side_editors.contains_key(&index) {
        return crate::commands::side_view(s, k, index, padding);
    }
    crate::completion::overlay(s, k, layers);
    let live = live(s);
    if index >= live.app.sessions.len() || index >= live.drafts.len() {
        return col();
    }
    let session = &live.app.sessions[index];
    let draft = &live.drafts[index];
    let queued = live.app.will_queue(index);
    let input = text_input(draft, TextStyle::new(14.0, 400.0).lh(23.0))
        .label("Message")
        .placeholder(
            if queued {
                "Queue a follow-up…"
            } else {
                "Ask anything…"
            },
            k.c.text_muted,
        )
        .description(
            if session.scope.provider == caelum_core::application::Provider::OpenCode {
                "Use / for commands, @ for files, # for PRs, $ for skills."
            } else {
                "Use / for commands, @ for files, # for PRs."
            },
        )
        .color(k.c.text_base)
        .selection_color(k.selection())
        .w_full()
        .edit_menu_changed(
            format!("live-draft-{index}"),
            move |s| live_mut(s).drafts.get_mut(index),
            crate::completion::changed,
        )
        .on_input_key(on_key)
        .on_submit(Workspace::send)
        .on_input_paste(move |s: &mut Workspace, content, _| {
            if let Some(image) = content.image() {
                live_mut(s).app.attach_image(
                    index,
                    "Pasted image.png".into(),
                    image.png().to_vec(),
                );
                return true;
            }
            let l = live_mut(s);
            let draft = &l.drafts[index];
            let (start, end) = draft.range();
            l.app.sessions[index].sync_draft_text(&draft.text);
            if l.app
                .paste_text(index, start..end, content.text())
                .is_some()
            {
                l.schedule();
            }
            false
        })
        .on_drop_files(move |s: &mut Workspace, paths, _| {
            let project = live_mut(s).app.sessions[index].scope.project.clone();
            for path in paths {
                match path.strip_prefix(&project) {
                    Ok(path) => live_mut(s)
                        .app
                        .attach_file(index, path.to_string_lossy().into_owned()),
                    Err(_) => live_mut(s).app.sessions[index].attachment_error(
                        path.to_string_lossy().into_owned(),
                        "Drop files from this session’s project".into(),
                    ),
                }
            }
        });
    let submit = Button::new(if queued { "Queue" } else { "Send" })
        .icon(if queued { &ui::QUEUE } else { &SEND })
        .variant(ButtonVariant::Contrast)
        .disabled(
            !crate::remote::native::ready(live)
                || crate::composer::voice::busy(live)
                || !session.can_submit()
                || (!queued && !session.can_send())
                || (draft.text.trim().is_empty() && session.attachments.is_empty()),
        )
        .on_press_tx(Workspace::send)
        .build_composer_action(k)
        .key("send")
        .label(if queued {
            "Queue message"
        } else {
            "Send message"
        })
        .help(if queued {
            "Queue message · Enter\nRuns after earlier work · Shift+Enter for a new line"
        } else {
            "Send message · Enter\nShift+Enter for a new line"
        });
    let actions = row()
        .key("composer-actions")
        .center_y()
        .justify_end()
        .gap(6.0)
        .children(
            (session.interactive() && (session.working() || session.stopping())).then(|| {
                Button::new(if session.stopping() {
                    "Stopping…"
                } else {
                    "Stop"
                })
                .icon(&STOP)
                .variant(ButtonVariant::GhostMuted)
                .disabled(session.stopping())
                .on_press(move |s: &mut Workspace| {
                    let live = live_mut(s);
                    live.schedule();
                    live.app.cancel(index);
                })
                .build_composer_action(k)
                .key("stop")
                .label(if session.external().is_some() {
                    "Cancel turn"
                } else {
                    "Stop generation"
                })
                .help("Cancel turn and pause the queue · Escape")
            }),
        )
        .child(submit);
    let shells = crate::shells::view(s, k, index);
    let strip = crate::subagents::composer_strip(s, k, index);
    let has_queue = !session.queue.is_empty() || !session.inbox.items.is_empty();
    let activity = activity(session, live.app.needs_input(session))
        .filter(|a| {
            // Task counts already describe the generic working state. The
            // queue has its own header; preserve its progress and any foreground work.
            let redundant = strip.is_some()
                && !has_queue
                && !session.submitting()
                && a.kind == ActivityKind::Working
                && session.conversation.foreground_entry().is_none();
            !redundant
                && a.kind != ActivityKind::Input
                && (a.kind != ActivityKind::Background || shells.is_none())
        })
        .map(|a| crate::activity::indicator(&a, session.options.agent.as_deref(), k));
    let status = if has_queue {
        Some(crate::panels::queue_section(s, k, index, activity))
    } else {
        activity.map(El::w_full)
    };
    let strip_gap = 4.0;
    let strip_space = strip
        .as_ref()
        .and_then(|_| rune::memo::window_layout("subagents-composer-strip"))
        .map_or(0.0, |r| r[3] + strip_gap);
    let context = col()
        .key(format!("composer-context-{index}"))
        .w_full()
        .max_h((280.0 - strip_space).clamp(0.0, 180.0))
        .scroll_margin(if has_queue || session.shells.len() > 1 {
            28.
        } else {
            0.
        })
        .gap(6.0)
        .children(crate::split::composer_target_bar(s, k))
        .children(external)
        .children(crate::worktree::setup_banner(s, k, &session.scope.project))
        .children(crate::composer::overlap::warning(live, index, k))
        .children(status)
        .children(crate::activity::background(live, index, k))
        .children(shells)
        .child(crate::panels::composer_context(s, k, index));
    let pinned = crate::remote::pinned_for_project(s, k, &session.scope.project);
    let meter = crate::panels::context_pill(s, k, index, wide).map(|meter| {
        let left = if pinned.is_none() { k.radius.md } else { 0. };
        meter.corners([left, 0., 0., left])
    });
    let usage = (pinned.is_some() || meter.is_some())
        .then(|| row().center_y().gap(5.).children(pinned).children(meter));
    let card = ui::composer_card(
        col()
            .w_full()
            .gap(strip_gap)
            .children(strip)
            .child(crate::composer::editor(s, index, input, strip_space)),
        chrome::toolbar(s, k, actions, usage),
        context,
        k,
    );
    chrome::dock(s, k, card, Some(padding), layers)
}

fn external_bar(s: &Workspace, index: usize, k: &Kit) -> Option<El> {
    let session = live(s).app.sessions.get(index)?;
    let mode = session.external()?;
    let key = session.key()?;
    let detached = mode == ExternalSession::Detached;
    let (label, tone) = match mode {
        ExternalSession::Connecting => ("Connecting…", k.c.text_muted),
        _ if session.disconnected => ("Disconnected", k.c.danger.fg),
        ExternalSession::Interactive => ("Live · Interactive", k.c.success.fg),
        ExternalSession::Observing => ("Live · View only", k.c.success.fg),
        ExternalSession::Detached if !session.loaded() => ("Detached", k.c.text_muted),
        ExternalSession::Detached => ("History only", k.c.text_muted),
    };
    Some(
        row()
            .w_full()
            .center_y()
            .px(6.)
            .gap(6.)
            .child(ui::status_dot(tone).a11y_hidden())
            .child(
                ui::caption(label, k)
                    .min_w(0.)
                    .grow(1.)
                    .truncate()
                    .help(&key.id),
            )
            .child(
                Button::new(if detached { "Reattach" } else { "Detach" })
                    .variant(ButtonVariant::GhostMuted)
                    .disabled(session.submitting() || session.stopping())
                    .on_press(move |s: &mut Workspace| {
                        let l = live_mut(s);
                        if l.app.sessions.get(index).and_then(|s| s.key()).as_ref() != Some(&key) {
                            return;
                        }
                        if detached {
                            l.app.attach_external(key.clone());
                        } else {
                            l.app.detach_external(index);
                        }
                        l.schedule();
                    })
                    .build(k)
                    .h(24.)
                    .px(8.)
                    .key("external-session-action"),
            ),
    )
}
