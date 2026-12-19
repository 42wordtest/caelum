//! Automation rows, run attention and the project-scoped entry surface.
use caelum_core::automations::{AutomationView, ExecutionTarget, RunView};
use rune::{El, Icon, ScrollSpec, col, row, text};
use rune_kit::{ButtonVariant, Kit, ScrollBar};

use crate::{
    Workspace,
    live::{live, live_mut},
    quiet_button,
    ui::{self, Button},
};

static PLAY: Icon = Icon {
    name: "automation-run",
    view: 16.0,
    body: r#"<path d="M5.5 3.8v8.4L12.4 8Z" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round"/>"#,
};
pub fn view(s: &Workspace, k: &Kit, layers: &mut Vec<El>) -> El {
    let l = live(s);
    let mut body = col().w_full().gap(12.0).px(20.).py(20.);
    if l.automations.editor.is_some() {
        body = body.child(super::editor::view(s, k, layers));
    } else {
        let a = &l.automations;
        let header = row()
            .w_full()
            .center_y()
            .gap(8.)
            .child(
                text("Automations")
                    .font(k.ty.ui_medium)
                    .color(k.c.text_base)
                    .grow(1.)
                    .min_w(0.),
            )
            .child(
                Button::new("New automation")
                    .icon(&crate::PLUS)
                    .variant(ButtonVariant::Outline)
                    .on_press(super::new)
                    .build(k)
                    .key("automation-new")
                    .label("New automation"),
            );
        let tabs = row()
            .gap(4.)
            .children([("Inbox", true), ("Manage", false)].map(|(name, inbox)| {
                Button::new(name)
                    .variant(if inbox == a.inbox {
                        ButtonVariant::Outline
                    } else {
                        ButtonVariant::GhostMuted
                    })
                    .on_press(move |s: &mut Workspace| {
                        let a = &mut live_mut(s).automations;
                        a.inbox = inbox;
                        a.pending_delete = None;
                        a.menu = None;
                        a.definition_filter = None;
                        a.status = None;
                    })
                    .build(k)
                    .key(if inbox {
                        "automation-inbox"
                    } else {
                        "automation-manage"
                    })
            }));
        body = body
            .child(header)
            .child(tabs)
            .child(super::choices::filters(s, k, layers))
            .child(ui::divider(k));
        let mut rows = col().w_full();
        let mut empty = true;
        if a.inbox {
            for run in &a.runs {
                if a.project_filter.as_ref().is_some_and(|p| p != &run.project)
                    || a.definition_filter
                        .as_ref()
                        .is_some_and(|id| id != &run.definition_id)
                    || !matches_status(run, a.status.as_deref())
                {
                    continue;
                }
                if !empty {
                    rows = rows.child(ui::divider(k));
                }
                empty = false;
                rows = rows.child(
                    row()
                        .w_full()
                        .center_y()
                        .gap(4.)
                        .child(run_row(k, run).grow(1.).min_w(0.))
                        .child(run_actions(k, run)),
                );
            }
        } else {
            let mut last = None;
            for d in &a.definitions {
                if a.project_filter.as_ref().is_some_and(|p| p != &d.project) {
                    continue;
                }
                if last != Some(&d.project) {
                    rows = rows.child(
                        ui::caption(super::choices::project_name(&d.project), k)
                            .help(&d.project)
                            .pt(8.),
                    );
                    last = Some(&d.project);
                } else {
                    rows = rows.child(ui::divider(k));
                }
                empty = false;
                rows = rows.child(definition_row(s, k, d));
            }
        }
        if empty {
            rows = rows.child(
                ui::caption(
                    if a.inbox {
                        "No results"
                    } else {
                        "No automations"
                    },
                    k,
                )
                .py(12.),
            );
        }
        body = body.child(rows);
    }
    if let Some(error) = &l.automations.error {
        body = body.child(
            ui::caption(error, k)
                .color(k.c.danger.fg)
                .wrap()
                .role("alert")
                .key("automation-error"),
        );
    }
    col()
        .w_full()
        .h_full()
        .min_h(0.0)
        .justify_start()
        .scroll(ScrollSpec {
            stick_bottom: false,
        })
        .key("automations-scroll")
        .child(body)
        .scroll_bar(k)
}

fn matches_status(run: &RunView, status: Option<&str>) -> bool {
    match status {
        Some("Archived") => run.archived,
        _ if run.archived => false,
        Some("Unread") => run.terminal && !run.read,
        Some(status) => run.status.eq_ignore_ascii_case(status),
        None => true,
    }
}

fn run_actions(k: &Kit, run: &RunView) -> El {
    let mut actions = row().gap(2.).center_y();
    if !run.terminal {
        let id = run.id.clone();
        return actions.child(
            Button::new("Cancel")
                .variant(ButtonVariant::GhostMuted)
                .on_press(move |s: &mut Workspace| {
                    if let Some(service) = live(s).automations.service() {
                        service.cancel(&id);
                    }
                })
                .build(k)
                .key(format!("automation-cancel-{}", run.id)),
        );
    }
    if run.status == "failed" && !run.archived {
        let id = run.id.clone();
        actions = actions.child(
            quiet_button(&ui::REFRESH, "Retry failed run")
                .on_press(move |s: &mut Workspace| {
                    if let Some(service) = live(s).automations.service() {
                        service.retry(&id);
                    }
                })
                .build(k)
                .key(format!("automation-retry-{}", run.id)),
        );
    }
    if !run.archived {
        let id = run.id.clone();
        let read = run.read;
        actions = actions.child(
            Button::new(if read { "Mark unread" } else { "Mark read" })
                .variant(ButtonVariant::GhostMuted)
                .on_press(move |s: &mut Workspace| super::mark(s, &id, !read, false))
                .build(k)
                .key(format!("automation-read-{}", run.id)),
        );
    }
    let id = run.id.clone();
    let archived = run.archived;
    actions.child(
        quiet_button(
            if archived { &ui::BACK } else { &ui::ARCHIVE },
            if archived {
                "Restore result"
            } else {
                "Archive result"
            },
        )
        .on_press(move |s: &mut Workspace| super::mark(s, &id, true, !archived))
        .build(k)
        .key(format!("automation-archive-{}", run.id)),
    )
}

fn definition_row(s: &Workspace, k: &Kit, definition: &AutomationView) -> El {
    let now = super::now_ms();
    let due = super::definition_due(definition, now);
    let due_help = super::definition_due_help(definition);
    let id = definition.id.clone();
    let name = definition.spec.name.clone();
    let paused = definition.paused;
    let run_id = id.clone();
    let edit_id = id.clone();
    let actions_id = id.clone();
    let confirming = live(s).automations.pending_delete.as_deref() == Some(id.as_str());
    let detail = format!(
        "{} · {} · {} · {}",
        super::format::trigger(&definition.spec.trigger),
        super::format::provider(definition.spec.provider),
        super::format::target(definition.spec.target),
        super::format::policy(&definition.spec.policy)
    );
    let run_label = format!("Run {name} now");
    let mut controls = row().center_y().gap(1.0);
    controls = controls
        .child(
            quiet_button(&PLAY, &run_label)
                .on_press(move |s: &mut Workspace| super::run_now(s, &run_id))
                .build(k)
                .size(22.0, 24.0)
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
    let mut help = format!(
        "{}\n{due}",
        super::format::trigger_help(&definition.spec.trigger)
    );
    if let Some(due) = &due_help {
        help.push('\n');
        help.push_str(due);
    }
    let mut content = col()
        .w_full()
        .gap(5.0)
        .py(10.0)
        .child(
            row()
                .w_full()
                .center_y()
                .gap(8.0)
                .child(dot(if paused {
                    k.c.text_muted
                } else if definition.next_due_ms.is_some() {
                    k.c.text_accent
                } else {
                    k.c.text_faint
                }))
                .child(
                    k.interactive(
                        text(&definition.spec.name)
                            .font(k.ty.ui_medium)
                            .color(k.c.text_base)
                            .truncate()
                            .grow(1.0)
                            .min_w(0.0),
                    )
                    .role("button")
                    .focusable(true)
                    .label(format!("Edit {name}"))
                    .key(format!("automation-edit-{id}"))
                    .on_press(move |s: &mut Workspace| super::edit(s, &edit_id)),
                )
                .children(paused.then(|| {
                    text("Paused")
                        .font(k.ty.small)
                        .color(k.c.text_muted)
                        .px(6.0)
                        .py(1.0)
                        .radius(4.0)
                        .fill(k.c.layer_02)
                }))
                .children((!paused).then(|| {
                    text(&due)
                        .font(k.ty.small)
                        .color(k.c.text_muted)
                        .truncate()
                        .help(due_help.unwrap_or_else(|| due.clone()))
                }))
                .child(controls),
        )
        .child(
            row().w_full().center_y().gap(8.0).child(
                ui::caption(&detail, k)
                    .truncate()
                    .grow(1.0)
                    .min_w(0.0)
                    .help(help),
            ),
        )
        .key(format!("automation-{id}"))
        .role("group")
        .label(&definition.spec.name)
        .description(&detail);
    if confirming {
        let id = definition.id.clone();
        content = content.child(ui::divider(k)).child(
            row()
                .w_full()
                .center_y()
                .gap(8.0)
                .child(
                    ui::caption(
                        format!("Delete “{}”? Its saved run history is removed.", name),
                        k,
                    )
                    .color(k.c.danger.fg)
                    .grow(1.0)
                    .min_w(0.0)
                    .wrap(),
                )
                .child(
                    Button::new("Delete")
                        .variant(ButtonVariant::Danger)
                        .on_press(move |s: &mut Workspace| super::delete(s, &id))
                        .build(k)
                        .key(format!("automation-confirm-delete-{}", definition.id)),
                )
                .child(
                    Button::new("Cancel")
                        .variant(ButtonVariant::GhostMuted)
                        .on_press(super::cancel_delete)
                        .build(k)
                        .key("automation-cancel-delete"),
                ),
        );
    }
    content
}

fn run_row(k: &Kit, run: &RunView) -> El {
    let tone = super::run_tone(run, k);
    let status = super::run_status(run);
    let meta = super::format::run_meta(run);
    let detail = if run.detail.trim().is_empty() {
        meta.clone()
    } else {
        run.detail.trim().to_owned()
    };
    let help = super::format::run_help(run);
    let open = if run.target == ExecutionTarget::FreshVm {
        run.terminal
    } else {
        run.checkout.is_some()
    };
    let run_id = run.id.clone();
    let interactive = k.interactive(
        row()
            .w_full()
            .min_h(46.0)
            .py(8.0)
            .gap(9.0)
            .center_y()
            .child(dot(if run.terminal && !run.read {
                k.c.text_accent
            } else {
                rune::Color::TRANSPARENT
            }))
            .child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .gap(2.0)
                    .child(
                        row()
                            .w_full()
                            .center_y()
                            .gap(8.0)
                            .child(
                                text(&run.name)
                                    .font(k.ty.ui_medium)
                                    .color(k.c.text_base)
                                    .truncate()
                                    .grow(1.0)
                                    .min_w(0.0),
                            )
                            .child(
                                text(&status)
                                    .font(k.ty.small)
                                    .color(tone)
                                    .px(6.0)
                                    .py(1.0)
                                    .radius(4.0)
                                    .fill(k.alpha(tone, 0.12)),
                            ),
                    )
                    .child(ui::caption(&detail, k).truncate().color(
                        if super::format::attention(run) {
                            k.c.text_muted
                        } else {
                            k.c.text_faint
                        },
                    ))
                    .child(
                        ui::caption(
                            format!(
                                "{} · {} · {}",
                                super::choices::project_name(&run.project),
                                caelum_core::application::presentation::relative(
                                    run.timestamp_ms.max(0) as u64,
                                    super::now_ms() as u64
                                ),
                                meta
                            ),
                            k,
                        )
                        .truncate()
                        .color(k.c.text_faint),
                    ),
            ),
    );
    let interactive = interactive
        .key(format!("automation-run-result-{}", run.id))
        .role(if open { "button" } else { "group" })
        .label(&run.name)
        .description(&detail)
        .help(help)
        .focus_ring(1.5, 0.0, k.c.border_focus);
    if open {
        interactive
            .focusable(true)
            .on_press(move |s: &mut Workspace| {
                super::open_run(s, &run_id);
            })
    } else {
        interactive.opacity(if run.terminal { 1.0 } else { 0.8 })
    }
}

fn dot(tone: rune::Color) -> El {
    rune::el()
        .size(6.0, 6.0)
        .radius(3.0)
        .fill(tone)
        .a11y_hidden()
}
