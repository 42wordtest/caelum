use super::{picker, picker_field, row_key, setting_row, settings_project, settings_provider};
use crate::{
    Workspace,
    live::{live, live_mut},
    select::{Select, agent_label, agent_option_label, choice_label, provider_option_label},
    ui::{self, Button},
};
use caelum_core::application::{CodexPermissions, Provider, Scope};
use caelum_protocol::{ProviderChoices, ProviderModelChoice};
use rune::{El, col, row, text};
use rune_kit::{ButtonVariant, Kit, SelectAppearance, glyphs};

const MODEL_WIDTH: f32 = 232.0;
const MODEL_DEFAULT: &str = "Model default";

fn refresh_choices(s: &mut Workspace, provider: Provider) {
    if let Some(project) = settings_project(s) {
        live_mut(s)
            .app
            .refresh_choices_for(Scope { project, provider });
    }
}

pub(super) fn providers(s: &Workspace, k: &Kit, layers: &mut Vec<El>) -> El {
    let app = &live(s).app;
    let project = settings_project(s);
    let provider = settings_provider(s);
    let available = app.selectable_providers(project.as_deref());
    let mut body = col().w_full().child(super::heading("Providers", "", k));
    if available.len() > 1 {
        let names: Vec<String> = available
            .iter()
            .map(|&p| ui::provider_name(p).to_owned())
            .collect();
        let current = ui::provider_name(app.default_provider_for(project.as_deref()));
        let destination = project.clone();
        let providers_list = available.clone();
        let title = "Default for new sessions";
        let default_select =
            picker_field(s, "default-provider", &names, current, move |s, value| {
                if let Some(&chosen) = providers_list
                    .iter()
                    .find(|&&p| ui::provider_name(p) == value)
                {
                    live_mut(s)
                        .app
                        .set_default_provider_for(destination.as_deref(), chosen);
                }
            })
            .label(title)
            .build(k, layers);
        body = body
            .child(setting_row(title, "", default_select, k))
            .child(ui::divider(k));
    }
    let mut tabs = ui::segmented_track().label("Provider settings");
    for &p in &available {
        tabs = tabs.child(
            ui::segment(ui::provider_name(p), p == provider, k)
                .on_press(move |s: &mut Workspace| {
                    live_mut(s).panels.settings_provider = p;
                    live_mut(s).panels.settings_menu = None;
                    refresh_choices(s, p);
                })
                .key(format!("settings-provider-{}", p.as_str())),
        );
    }
    let Some(project) = project else {
        return body.child(tabs.py(10.0)).child(ui::empty(
            "No project open",
            "Open a project to discover available models and agents.",
            k,
        ));
    };
    let scope = Scope { provider, project };
    let choices = app.choices.get(&scope);
    let notice = app.notices.get(&scope);
    let (status_label, status_color) = if notice.is_some() {
        ("Unavailable", k.c.danger.fg)
    } else if choices.is_some() {
        ("Available", k.c.success.fg)
    } else {
        ("Not connected", k.c.text_muted)
    };
    let status = row()
        .center_y()
        .gap(6.0)
        .child(ui::status_dot(status_color))
        .child(
            ui::caption(status_label, k)
                .role("status")
                .label(format!("{}: {status_label}", ui::provider_name(provider))),
        )
        .child(
            crate::quiet_button(&ui::REFRESH, "Refresh provider status")
                .on_press(move |s: &mut Workspace| refresh_choices(s, provider))
                .build(k)
                .key("settings-provider-refresh"),
        );
    let reset_scope = scope.clone();
    let reset = Button::new("Reset defaults")
        .variant(ButtonVariant::GhostMuted)
        .on_press(move |s: &mut Workspace| live_mut(s).app.reset_provider_options(&reset_scope))
        .build(k)
        .h(26.0)
        .px(8.0)
        .self_center()
        .label("Reset provider defaults")
        .help(format!("Reset {} defaults", ui::provider_name(provider)))
        .key("reset-provider-defaults");
    let mut panel = col().w_full().pt(12.0).gap(12.0).child(
        row()
            .w_full()
            .flex_wrap()
            .gaps(4.0, 12.0)
            .center_y()
            .child(tabs)
            .child(status)
            .child(row().grow(1.0).min_w(112.0).justify_end().child(reset)),
    );
    if let Some(error) = notice {
        panel = panel.child(
            ui::caption(error, k)
                .w_full()
                .color(k.c.danger.fg)
                .selectable(true)
                .role("alert"),
        );
    }
    let options = app.provider_options(&scope).cloned().unwrap_or_default();
    let model = choices.and_then(|c| {
        c.models.iter().find(|m| {
            Some(m.id.as_str()) == options.model.as_deref().or(c.default_model.as_deref())
        })
    });
    let mut model_picker = Select::new::<&str>("settings-model", &[])
        .appearance(SelectAppearance::Field)
        .current(options.model.as_deref())
        .placeholder("Provider default")
        .label("Default model")
        .open(live(s).models.is_open_for_defaults())
        .on_toggle(move |s: &mut Workspace| crate::models::open(s, Some(provider)));
    if let Some(model) = model.filter(|_| options.model.is_some()) {
        model_picker = model_picker.display(&model.name);
    }
    let favorite = options.model.as_ref().map(|id| {
        let favorite = app.favorite_models(&scope).is_some_and(|f| f.contains(id));
        let favorite_scope = scope.clone();
        let id = id.clone();
        let (glyph, label) = if favorite {
            (&glyphs::STAR_FILLED, "Remove favourite")
        } else {
            (&glyphs::STAR, "Favourite model")
        };
        crate::quiet_button(glyph, label)
            .on_press(move |s: &mut Workspace| {
                live_mut(s).app.toggle_favorite_model(&favorite_scope, &id);
            })
            .build(k)
            .key("favorite-model")
    });
    let effort_scope = scope.clone();
    let effort = effort_field(
        s,
        "Default effort",
        model,
        options.effort.as_deref(),
        move |s, effort| {
            live_mut(s)
                .app
                .edit_provider_options(&effort_scope, |o| o.effort = effort);
        },
    )
    .label("Default reasoning effort")
    .build(k, layers);
    let agent = (provider == Provider::OpenCode).then(|| {
        let agent_scope = scope.clone();
        let mut agents = vec!["Provider default".into()];
        if let Some(choices) = choices {
            agents.extend(choices.agents.iter().map(|a| a.id.clone()));
        }
        let picker = picker_field(
            s,
            "Default agent",
            &agents,
            options.agent.as_deref().unwrap_or("Provider default"),
            move |s, value| {
                live_mut(s).app.edit_provider_options(&agent_scope, |o| {
                    o.agent = (value != "Provider default").then(|| value.into())
                });
            },
        )
        .option_label(agent_option_label)
        .build(k, layers);
        field("Agent", picker, None, k)
    });
    panel = panel.child(model_row(
        agent,
        field("Model", model_picker.trigger(k), favorite, k),
        Some(field("Reasoning effort", effort, None, k)),
    ));
    if provider == Provider::Codex
        && caelum_core::remote::native::checkout_id(&scope.project).is_some()
    {
        let perm_scope = scope.clone();
        let labels: Vec<String> = CodexPermissions::ALL
            .iter()
            .map(|p| p.label().to_owned())
            .collect();
        let current = options.permissions.unwrap_or_default().label();
        panel = panel.child(setting_row(
            "Permissions",
            "Approval and sandbox policy for Codex in this VM",
            picker(
                s,
                k,
                layers,
                "Default VM permissions",
                &labels,
                current,
                move |s, value| {
                    if let Some(&permissions) =
                        CodexPermissions::ALL.iter().find(|p| p.label() == value)
                    {
                        live_mut(s).app.edit_provider_options(&perm_scope, |o| {
                            o.permissions = Some(permissions);
                        });
                    }
                },
            ),
            k,
        ));
    }
    if provider == Provider::OpenCode
        && let Some(choices) = choices.filter(|c| !c.subagents.is_empty())
    {
        panel = panel
            .child(ui::divider(k).mt(4.0))
            .child(subagents(s, &scope, choices, k, layers));
    }
    body.child(panel)
}

fn field(title: &str, control: El, action: Option<El>, k: &Kit) -> El {
    col()
        .gap(4.0)
        .role("group")
        .label(title)
        .key(row_key(title))
        .child(
            row()
                .center_y()
                .h(24.0)
                .gap(4.0)
                .child(ui::caption(title, k))
                .children(action),
        )
        .child(control.w_full())
}

// Size the columns independently of picker padding and reserve the effort slot
// even when a subagent inherits its parent's model.
fn model_row(agent: Option<El>, model: El, effort: Option<El>) -> El {
    row()
        .w_full()
        .gap(12.0)
        .center_y()
        .children(agent.map(|a| a.grow(1.0).min_w(112.0)))
        .child(model.w(MODEL_WIDTH).shrink())
        .child(
            col()
                .grow(1.0)
                .min_w(136.0)
                .max_w(MODEL_WIDTH)
                .children(effort.map(|e| e.w_full())),
        )
}

fn effort_field(
    s: &Workspace,
    key: &str,
    model: Option<&ProviderModelChoice>,
    saved: Option<&str>,
    change: impl Fn(&mut Workspace, Option<String>) + Clone + 'static,
) -> Select {
    let mut efforts = vec![MODEL_DEFAULT.to_owned()];
    if let Some(model) = model {
        efforts.extend(model.efforts.iter().map(|e| e.id.clone()));
    }
    if let Some(saved) = saved
        && !efforts.iter().any(|id| id == saved)
    {
        efforts.push(saved.to_owned());
    }
    let current = saved.unwrap_or(MODEL_DEFAULT);
    let field = picker_field(s, key, &efforts, current, move |s, value| {
        change(s, (value != MODEL_DEFAULT).then(|| value.to_owned()));
    })
    .option_label(provider_option_label);
    if let Some(choice) = model.and_then(|m| m.efforts.iter().find(|e| e.id == current)) {
        field.display(choice_label(choice))
    } else {
        field
    }
}

fn subagents(
    s: &Workspace,
    scope: &Scope,
    choices: &ProviderChoices,
    k: &Kit,
    layers: &mut Vec<El>,
) -> El {
    let enabled = choices
        .subagents
        .iter()
        .any(|a| a.id == caelum_core::opencode::ORCHESTRATOR_AGENT_ID);
    let mut toggle = ui::segmented_track()
        .label("Orchestrator subagent")
        .description("Run parallel workers in one turn");
    for (label, value) in [("Off", false), ("On", true)] {
        let scope = scope.clone();
        toggle = toggle.child(
            ui::segment(label, enabled == value, k)
                .on_press(move |s: &mut Workspace| {
                    let l = live_mut(s);
                    l.app.set_orchestrator_preset(scope.clone(), value);
                    l.schedule();
                })
                .key(format!("settings-orchestrator-{}", label.to_lowercase())),
        );
    }
    let mut body = col().w_full().gap(10.0).child(
        row()
            .w_full()
            .center_y()
            .justify_between()
            .child(
                text("Subagents")
                    .font(k.ty.ui_medium)
                    .color(k.c.text_base)
                    .role("group")
                    .label("Subagent models")
                    .focusable(true)
                    .focus_ring(1.0, 0.0, k.c.border_focus)
                    .key("settings-subagent-models"),
            )
            .child(
                row()
                    .center_y()
                    .gap(8.0)
                    .key(row_key("Orchestrator subagent"))
                    .child(ui::caption("Orchestrator", k).help("Run parallel workers in one turn"))
                    .child(toggle),
            ),
    );
    for subagent in &choices.subagents {
        let name = agent_label(&subagent.name);
        let model = subagent
            .model
            .as_deref()
            .and_then(|id| choices.models.iter().find(|m| m.id == id));
        let subagent_scope = scope.clone();
        let subagent_id = subagent.id.clone();
        let mut select = Select::new::<&str>(format!("settings-subagent-{}", subagent.id), &[])
            .appearance(SelectAppearance::Field)
            .current(subagent.model.as_deref())
            .placeholder("Inherit parent model")
            .label(format!("{name} subagent model"))
            .open(live(s).models.is_open_for_subagent(scope, &subagent.id))
            .on_toggle(move |s: &mut Workspace| {
                crate::models::open_subagent(s, subagent_scope.clone(), subagent_id.clone());
            });
        if let Some(model) = model {
            select = select.display(&model.name);
        }
        let effort = subagent.model.as_ref().and_then(|id| {
            if subagent.effort.is_none() && model.is_none_or(|m| m.efforts.is_empty()) {
                return None;
            }
            let scope = scope.clone();
            let agent = subagent.id.clone();
            let id = id.clone();
            Some(
                effort_field(
                    s,
                    &format!("settings-subagent-effort-{}", subagent.id),
                    model,
                    subagent.effort.as_deref(),
                    move |s, effort| {
                        let l = live_mut(s);
                        l.app.set_subagent_model(
                            scope.clone(),
                            agent.clone(),
                            Some(id.clone()),
                            effort,
                        );
                        l.schedule();
                    },
                )
                .label(format!("{name} subagent effort"))
                .build(k, layers),
            )
        });
        let label = text(name)
            .font(crate::theme::row_title(k))
            .color(k.c.text_base)
            .help_when_truncated(name)
            .truncate();
        body = body.child(
            model_row(Some(label), select.trigger(k), effort)
                .key(format!("settings-subagent-row-{}", subagent.id))
                .role("group")
                .label(name),
        );
    }
    body
}
