use super::form::{Editor, Menu, TriggerKind};
use crate::{
    Workspace,
    live::{live, live_mut},
    select::Select,
    ui,
};
use rune::{El, col, row};
use rune_kit::{Kit, SelectAppearance};

pub(super) fn project_name(path: &str) -> &str {
    std::path::Path::new(path)
        .file_name()
        .and_then(|s| s.to_str())
        .unwrap_or(path)
}

fn select(s: &Workspace, menu: Menu, values: &[String], current: Option<&str>) -> Select {
    let (key, label) = match menu {
        Menu::Project => ("automation-project", "Project"),
        Menu::Definition => ("automation-definition", "Automation"),
        Menu::Status => ("automation-status", "Status"),
        Menu::Template => ("automation-template", "Template"),
        _ => unreachable!(),
    };
    Select::new(key, values)
        .label(label)
        .current(current)
        .open(live(s).automations.menu == Some(menu))
        .on_toggle(move |s: &mut Workspace| {
            let state = &mut live_mut(s).automations;
            state.menu = (state.menu != Some(menu)).then_some(menu);
        })
        .on_close(|s: &mut Workspace| live_mut(s).automations.menu = None)
}

fn project(s: &Workspace, k: &Kit, layers: &mut Vec<El>, editing: bool) -> El {
    let l = live(s);
    let state = &l.automations;
    let mut paths: Vec<_> = l
        .app
        .projects
        .iter()
        .filter(|p| l.app.project_is_open(&p.path))
        .map(|p| p.path.clone())
        .chain(state.definitions.iter().map(|d| d.project.clone()))
        .chain(state.project.iter().cloned())
        .collect();
    paths.sort();
    paths.dedup();
    let current = if editing {
        state.project.as_deref()
    } else {
        paths.insert(0, "All projects".into());
        Some(state.project_filter.as_deref().unwrap_or("All projects"))
    };
    let mut field =
        select(s, Menu::Project, &paths, current).width(if editing { 280. } else { 140. });
    if editing {
        field = field
            .appearance(SelectAppearance::Field)
            .disabled(state.editor.as_ref().is_some_and(|e| e.id.is_some()));
    } else if let Some(path) = current {
        field = field.display(project_name(path));
    }
    field
        .on_choose(move |s: &mut Workspace, value, _| {
            let state = &mut live_mut(s).automations;
            if editing {
                state.project = Some(value.into());
            } else {
                state.project_filter = (value != "All projects").then(|| value.into());
                state.definition_filter = None;
            }
            state.menu = None;
        })
        .build(k, layers)
}

pub(super) fn filters(s: &Workspace, k: &Kit, layers: &mut Vec<El>) -> El {
    let state = &live(s).automations;
    let bar = row()
        .w_full()
        .gap(4.)
        .center_y()
        .child(project(s, k, layers, false));
    if !state.inbox {
        return bar;
    }
    let mut items = vec![("All automations".to_string(), None)];
    for d in &state.definitions {
        if state
            .project_filter
            .as_ref()
            .is_none_or(|p| p == &d.project)
        {
            let mut name = format!("{} · {}", d.spec.name, project_name(&d.project));
            if items.iter().any(|(label, _)| label == &name) {
                name.push_str(&format!(" · {}", d.id));
            }
            items.push((name, Some(d.id.clone())));
        }
    }
    let names: Vec<_> = items.iter().map(|(name, _)| name.clone()).collect();
    let current = items
        .iter()
        .find(|(_, id)| id == &state.definition_filter)
        .map(|(name, _)| name.as_str());
    let definitions = select(s, Menu::Definition, &names, current)
        .width(150.)
        .on_choose(move |s: &mut Workspace, v, _| {
            let a = &mut live_mut(s).automations;
            a.definition_filter = items
                .iter()
                .find(|(name, _)| name == v)
                .and_then(|(_, id)| id.clone());
            a.menu = None;
        })
        .build(k, layers);
    let statuses = [
        "All results",
        "Unread",
        "Queued",
        "Running",
        "Failed",
        "Succeeded",
        "Cancelled",
        "Archived",
    ]
    .map(String::from);
    let status = select(
        s,
        Menu::Status,
        &statuses,
        Some(state.status.as_deref().unwrap_or("All results")),
    )
    .width(114.)
    .on_choose(|s: &mut Workspace, v, _| {
        let a = &mut live_mut(s).automations;
        a.status = (v != "All results").then(|| v.into());
        a.menu = None;
    })
    .build(k, layers);
    bar.child(definitions).child(status)
}

const TEMPLATES: [(&str, &str, TriggerKind, &str); 7] = [
    ("Custom", "", TriggerKind::Manual, ""),
    (
        "Morning briefing",
        "Summarize recent commits, outstanding reviews and failing checks. Prioritize what needs attention.",
        TriggerKind::Cron,
        "0 9 * * 1-5",
    ),
    (
        "Fix failing CI",
        "Investigate the failed check in {{event}}. Fix the cause and run focused tests.",
        TriggerKind::CheckFailure,
        "",
    ),
    (
        "Address review comments",
        "Review {{event}} and make the necessary changes. Summarize the changes and any open questions.",
        TriggerKind::ReviewComment,
        "",
    ),
    (
        "Triage issues",
        "Triage {{event}}. Identify likely causes, related code and next steps.",
        TriggerKind::IssueLabeled,
        "needs-triage",
    ),
    (
        "Dependency audit",
        "Review dependency updates and known security advisories. Summarize actionable findings.",
        TriggerKind::Cron,
        "0 8 * * 1",
    ),
    (
        "Update documentation",
        "Check recent changes for outdated examples and update the documentation.",
        TriggerKind::Cron,
        "0 9 * * 5",
    ),
];

pub(super) fn fields(s: &Workspace, k: &Kit, layers: &mut Vec<El>, editor: &Editor) -> El {
    let body = col()
        .w_full()
        .gap(5.)
        .child(ui::caption("Project", k))
        .child(project(s, k, layers, true));
    if editor.id.is_some() {
        return body;
    }
    let names = TEMPLATES.map(|t| t.0.to_owned());
    let template = select(s, Menu::Template, &names, Some(editor.template))
        .width(280.)
        .appearance(SelectAppearance::Field)
        .on_choose(|s: &mut Workspace, value, _| {
            let a = &mut live_mut(s).automations;
            a.menu = None;
            let Some((name, prompt, trigger, arg)) = TEMPLATES.into_iter().find(|t| t.0 == value)
            else {
                return;
            };
            let mut e = Editor::new();
            e.template = name;
            if name != "Custom" {
                e.name.replace_text(name);
            }
            e.prompt.replace_text(prompt);
            e.select_trigger(trigger);
            match trigger {
                TriggerKind::Cron => e.cron.replace_text(arg),
                TriggerKind::IssueLabeled => e.label.replace_text(arg),
                _ => (),
            }
            if matches!(
                name,
                "Fix failing CI" | "Address review comments" | "Update documentation"
            ) {
                e.policy = super::form::PolicyChoice::WorktreeWrite;
            }
            a.editor = Some(e);
        })
        .build(k, layers);
    body.child(ui::caption("Template", k)).child(template)
}
