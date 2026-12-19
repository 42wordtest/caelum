//! Automation navigation and project-grouped definitions.
use caelum_core::automations::AutomationView;
use rune::{El, Icon, ScrollSpec, col, el, row, text};
use rune_kit::{ButtonVariant, Kit, ScrollBar};

use super::{State, choices, format, inbox};
use crate::{
    Workspace,
    live::{live, live_mut},
    quiet_button, theme,
    ui::{self, Button},
};

static PLAY: Icon = Icon {
    name: "automation-run",
    view: 16.0,
    body: r#"<path d="M5.5 3.8v8.4L12.4 8Z" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round"/>"#,
};

pub fn view(s: &Workspace, k: &Kit, layers: &mut Vec<El>) -> El {
    let a = &live(s).automations;
    let [_, _, pane, height] =
        rune::memo::window_layout("main-pane").unwrap_or([0., 0., 968., 952.]);
    let compact = pane < 700. || (a.editor.is_some() && height < 640.);
    let page = col()
        .key("automations-page")
        .on_key_preview(super::on_key)
        .w_full()
        .h_full()
        .min_h(0.)
        .items_center()
        .px(if compact { 16. } else { 32. })
        .pt(if compact { 14. } else { 28. });
    if let Some(editor) = &a.editor {
        return page.child(super::editor::view(s, k, layers, editor, compact));
    }
    let first_visit = a.runs.is_empty() && a.definitions.is_empty();
    let mut content = col().w_full().max_w(872.).grow(1.).min_h(0.);
    let mut header = row()
        .w_full()
        .center_y()
        .gap(12.)
        .child(title("Automations", compact, k));
    if compact && !first_visit && pane >= 450. {
        header = header.child(tabs(a, k));
    }
    header = header.child(el().min_w(0.).grow(1.)).child(
        Button::new("New automation")
            .icon(&crate::PLUS)
            .variant(ButtonVariant::Contrast)
            .on_press(super::new)
            .build(k)
            .key("automation-new")
            .label("New automation"),
    );
    content = content.child(header);
    if !first_visit {
        let mut tools = row()
            .w_full()
            .center_y()
            .gap(8.)
            .pt(if compact { 6. } else { 16. })
            .pb(8.);
        if !compact || pane < 450. {
            tools = tools
                .child(tabs(a, k))
                .child(el().min_w(0.).grow(1.))
                .flex_wrap();
        }
        content = content
            .child(tools.child(choices::filters(s, k, layers)))
            .child(ui::divider(k));
    }
    if let Some(error) = &a.error {
        content = content.child(
            row()
                .w_full()
                .gap(8.)
                .center_y()
                .py(8.)
                .child(
                    ui::caption(error, k)
                        .color(k.c.danger.fg)
                        .wrap()
                        .max_lines(3)
                        .min_w(0.)
                        .grow(1.)
                        .role("alert")
                        .key("automation-error")
                        .help(error),
                )
                .child(
                    Button::new("Dismiss")
                        .variant(ButtonVariant::GhostMuted)
                        .on_press(|s: &mut Workspace| live_mut(s).automations.error = None)
                        .build(k)
                        .key("automation-dismiss"),
                ),
        );
    }
    let rows = if first_visit {
        super::templates::starters(pane < 850., k)
    } else if a.inbox {
        inbox::rows(a, k, compact)
    } else {
        // Give the permission its own line until the execution column fits.
        manage(a, k, pane < 764.)
    };
    page.child(
        content.child(
            scroll(
                if a.inbox {
                    "automation-runs"
                } else {
                    "automation-definitions"
                },
                rows.pb(16.),
                k,
            )
            .grow(1.),
        ),
    )
}

pub(super) fn title(name: &str, compact: bool, k: &Kit) -> El {
    text(name)
        .font(if compact {
            theme::section_title()
        } else {
            theme::page_title()
        })
        .color(k.c.text_base)
        .min_w(0.)
        .shrink()
        .truncate()
}

pub(super) fn scroll(key: &str, rows: El, k: &Kit) -> El {
    col()
        .w_full()
        .min_h(0.)
        .shrink()
        .justify_start()
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .key(key)
        .child(rows)
        .scroll_bar(k)
}

fn tabs(a: &State, k: &Kit) -> El {
    ui::segmented_track()
        .label("Automations")
        .children([("Inbox", true), ("Manage", false)].map(|(name, inbox)| {
            ui::segment(name, a.inbox == inbox, k)
                .key(if inbox {
                    "automation-inbox"
                } else {
                    "automation-manage"
                })
                .on_press(move |s: &mut Workspace| {
                    let a = &mut live_mut(s).automations;
                    a.inbox = inbox;
                    a.pending_delete = None;
                    a.menu = None;
                })
        }))
}

pub(super) fn empty(message: &str, filtered: bool, k: &Kit) -> El {
    col()
        .w_full()
        .items_center()
        .pt(48.)
        .gap(12.)
        .child(
            text(message)
                .font(k.ty.ui_medium)
                .color(k.c.text_muted)
                .role("status"),
        )
        .children(filtered.then(|| {
            Button::new("Clear filters")
                .on_press(|s: &mut Workspace| {
                    let a = &mut live_mut(s).automations;
                    a.project_filter = None;
                    a.definition_filter = None;
                    a.status = None;
                    a.expanded_run = None;
                })
                .build(k)
                .key("automation-clear")
                .self_center()
        }))
}

fn manage(a: &State, k: &Kit, compact: bool) -> El {
    let mut rows = col().w_full();
    let mut last = None;
    for d in &a.definitions {
        if a.project_filter.as_ref().is_some_and(|p| p != &d.project) {
            continue;
        }
        if last != Some(&d.project) {
            if a.project_filter.is_none() {
                rows = rows.child(
                    text(choices::project_name(&d.project))
                        .font(theme::row_title(k))
                        .color(k.c.text_muted)
                        .truncate()
                        .help(&d.project)
                        .pt(18.)
                        .pb(4.),
                );
            }
            last = Some(&d.project);
        } else {
            rows = rows.child(ui::divider(k));
        }
        rows = rows.child(definition(a, k, d, compact));
    }
    if last.is_none() {
        return empty("No automations in this project", true, k);
    }
    rows
}

fn definition(a: &State, k: &Kit, d: &AutomationView, compact: bool) -> El {
    let id = &d.id;
    let name = &d.spec.name;
    let spec = &d.spec;
    let trigger = format::trigger(&spec.trigger);
    let due = super::definition_due(d, super::now_ms());
    let execution = format!(
        "{} · {} · {}",
        format::provider(spec.provider),
        format::target(spec.target),
        format::policy(&spec.policy)
    );
    let edit_id = id.clone();
    let edit = k
        .interactive(
            col()
                .min_w(0.)
                .grow(1.)
                .py(6.)
                .gap(3.)
                .radius(6.)
                .child(
                    text(name)
                        .font(k.ty.ui_medium)
                        .color(k.c.text_base)
                        .truncate(),
                )
                .child(ui::caption(if compact { &trigger } else { &execution }, k).truncate()),
        )
        .key(format!("automation-edit-{id}"))
        .role("button")
        .focusable(true)
        .press_on_return()
        .focus_ring(1.5, 0., k.c.border_focus)
        .label(format!("Edit {name}"))
        .help(format!(
            "{name}\n{}\n{execution}",
            format::trigger_help(&spec.trigger)
        ))
        .on_press(move |s: &mut Workspace| super::edit(s, &edit_id));
    let run_id = id.clone();
    let actions_id = id.clone();
    let controls = row()
        .center_y()
        .gap(2.)
        .child(
            quiet_button(&PLAY, &format!("Run {name} now"))
                .on_press(move |s: &mut Workspace| super::run_now(s, &run_id))
                .build(k)
                .key(format!("automation-run-{id}")),
        )
        .child(
            quiet_button(&ui::MORE, "Automation actions")
                .on_press(move |s: &mut Workspace| {
                    crate::context::automation::button(s, actions_id.clone())
                })
                .build(k)
                .key(format!("automation-actions-{id}")),
        );
    let main = row()
        .w_full()
        .center_y()
        .gap(10.)
        .child(edit)
        .children((!compact).then(|| {
            col()
                .gap(3.)
                .w(214.)
                .child(
                    text(&trigger)
                        .font(k.ty.ui)
                        .color(k.c.text_base)
                        .truncate()
                        .help(format::trigger_help(&spec.trigger)),
                )
                .child(
                    ui::caption(&due, k)
                        .color(if d.paused {
                            k.c.text_base
                        } else {
                            k.c.text_muted
                        })
                        .truncate()
                        .help(super::definition_due_help(d).unwrap_or_else(|| due.clone())),
                )
        }))
        .child(history(a, d, compact.then_some(&due), k))
        .child(controls);
    let mut body = col()
        .w_full()
        .py(8.)
        .gap(1.)
        .child(main)
        .key(format!("automation-{id}"))
        .role("group")
        .label(name)
        .description(format!("{trigger} · {due} · {execution}"));
    if compact {
        body = body.child(ui::caption(&execution, k).truncate().help(&execution));
    }
    if a.pending_delete.as_ref() == Some(id) {
        body = body.child(confirm(d, k).pt(8.));
    }
    body
}

fn history(a: &State, d: &AutomationView, due: Option<&str>, k: &Kit) -> El {
    let run = a.runs.iter().find(|r| r.definition_id == d.id);
    let status = run.map_or_else(|| "No runs".into(), super::run_status);
    let tone = run.map_or(k.c.text_muted, |r| super::run_tone(r, k));
    let archived = run.is_some_and(|r| r.archived);
    let id = d.id.clone();
    let activity = if archived {
        "Archived".into()
    } else {
        run.map(inbox::age).unwrap_or_default()
    };
    let second = due.unwrap_or(&activity);
    k.interactive(
        row()
            .center_y()
            .gap(6.)
            .w(138.)
            .hover_group()
            .py(6.)
            .radius(6.)
            .child(
                col()
                    .grow(1.)
                    .min_w(0.)
                    .gap(3.)
                    .child(text(&status).font(k.ty.ui).color(tone).truncate())
                    .child(ui::caption(second, k).truncate()),
            )
            .child(ui::disclosure(false, k).size(14., 14.)),
    )
    .role("button")
    .focusable(true)
    .focus_ring(1.5, 0., k.c.border_focus)
    .key(format!("automation-history-{id}"))
    .press_on_return()
    .label(format!("Run history for {}", d.spec.name))
    .description(format!("{status} · {second}"))
    .help(format!(
        "Run history · {}\n{}",
        d.spec.name,
        super::definition_due_help(d).unwrap_or(activity)
    ))
    .on_press(move |s: &mut Workspace, tx: &mut rune::Tx| {
        let a = &mut live_mut(s).automations;
        a.inbox = true;
        a.pending_delete = None;
        a.expanded_run = None;
        a.definition_filter = Some(id.clone());
        a.status = archived.then(|| "Archived".into());
        tx.focus("automation-definition-trigger", tx.by_keys());
    })
}

fn confirm(d: &AutomationView, k: &Kit) -> El {
    let id = d.id.clone();
    let row_key = format!("automation-{id}");
    row()
        .w_full()
        .on_mount(move |_: &mut Workspace, tx| {
            tx.scroll_into_view(&row_key);
            tx.focus("automation-cancel-delete", true);
        })
        .gap(8.)
        .center_y()
        .child(
            ui::caption(
                format!(
                    "Delete “{}”? Its saved run history is removed.",
                    d.spec.name
                ),
                k,
            )
            .color(k.c.danger.fg)
            .grow(1.)
            .min_w(0.)
            .wrap_anywhere(),
        )
        .child(
            Button::new("Cancel")
                .variant(ButtonVariant::GhostMuted)
                .on_press_tx(super::cancel_delete)
                .build(k)
                .key("automation-cancel-delete"),
        )
        .child(
            Button::new("Delete")
                .variant(ButtonVariant::Danger)
                .on_press(move |s: &mut Workspace| super::delete(s, &id))
                .build(k)
                .key(format!("automation-confirm-delete-{}", d.id)),
        )
}
