#![allow(
    dead_code,
    reason = "The workspace screen mounts the editor in the next layer"
)]
//! Project-scoped automation definitions and run history.
mod choices;
mod editor;
mod form;
mod format;
#[cfg(test)]
mod tests;

use std::{path::Path, sync::Arc};

use caelum_core::{
    application::{Provider, presentation},
    automations::{
        AutomationProvider, AutomationService, AutomationView, ExecutionTarget, RunView,
    },
};
use rune::{Icon, Waker};
use rune_kit::Kit;

use crate::{
    Workspace,
    live::{Live, live, live_mut},
    panels::Screen,
};

pub(crate) static SCHEDULE: Icon = Icon {
    name: "schedule",
    view: 16.0,
    body: r#"<circle cx="8" cy="8" r="5.5" fill="none" stroke="currentColor" stroke-width="1.2"/><path d="M8 4.9V8l2.1 1.2" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round" stroke-linejoin="round"/><path d="M2.4 2.4 4.2 4.2M13.6 2.4 11.8 4.2" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linecap="round"/>"#,
};

#[derive(Default)]
pub struct State {
    pub project: Option<String>,
    pub definitions: Vec<AutomationView>,
    pub runs: Vec<RunView>,
    pub editor: Option<form::Editor>,
    pub menu: Option<form::Menu>,
    pub pending_delete: Option<String>,
    pub error: Option<String>,
    pub form_error: Option<String>,
    pub revision: u64,
    pub inbox: bool,
    pub project_filter: Option<String>,
    pub definition_filter: Option<String>,
    pub status: Option<String>,
    pub(crate) artifact_root: Option<std::path::PathBuf>,
    pub(crate) fixture: bool,
    service: Option<AutomationService>,
}

impl State {
    pub fn attach(&mut self, wake: Waker) {
        if self.service.is_some() {
            return;
        }
        let service = AutomationService::open();
        let waker = wake.clone();
        service.set_waker(Arc::new(move || waker()));
        self.service = Some(service);

        self.revision = 0;
    }

    fn service(&self) -> Option<AutomationService> {
        self.service.clone()
    }

    pub fn definition(&self, id: &str) -> Option<&AutomationView> {
        self.definitions
            .iter()
            .find(|definition| definition.id == id)
    }
}

pub(crate) fn sync(l: &mut Live) -> bool {
    let Some(service) = l.automations.service() else {
        return false;
    };
    let revision = service.revision();
    if l.automations.revision == revision {
        return false;
    }
    (l.automations.definitions, l.automations.runs) = service.snapshot();
    l.automations.error = service.error();
    l.automations.revision = revision;
    true
}

pub fn attention_count(l: &Live) -> usize {
    l.automations
        .runs
        .iter()
        .filter(|run| run.terminal && !run.read && !run.archived)
        .count()
}

pub(crate) fn active_root(l: &Live) -> Option<String> {
    l.app
        .active_project
        .as_deref()
        .map(|path| l.app.group_path(path).to_owned())
        .filter(|path| !path.is_empty())
}

pub fn active(s: &Workspace) -> bool {
    s.live
        .as_ref()
        .is_some_and(|l| l.panels.screen == Screen::Automations)
}

pub fn open(s: &mut Workspace, project: String) {
    open_active(s);
    let l = live_mut(s);
    let root = l.app.group_path(&project).to_owned();
    l.automations.project_filter = Some(root);
    l.automations.inbox = false;
}

pub fn open_active(s: &mut Workspace) {
    let l = live_mut(s);
    crate::context::close_live(l);
    l.panels.remember(&mut l.app);
    l.panels.set_overlay(None);
    l.panels.screen = Screen::Automations;
    l.automations.editor = None;
    l.automations.menu = None;
    l.automations.pending_delete = None;
    l.automations.form_error = None;
    l.automations.inbox = true;
    l.automations.project_filter = None;
    l.automations.definition_filter = None;
    l.automations.status = None;
    l.refresh_installed_providers();
    l.schedule();
}

pub fn mark(s: &mut Workspace, id: &str, read: bool, archived: bool) {
    let state = &mut live_mut(s).automations;
    if let Some(service) = state.service() {
        service.mark(id, read, archived);
    } else if let Some(run) = state.runs.iter_mut().find(|r| r.id == id && r.terminal) {
        run.read = read;
        run.archived = archived;
    }
}

pub fn new(s: &mut Workspace) {
    let l = live_mut(s);
    l.automations.project = l
        .automations
        .project_filter
        .clone()
        .or_else(|| active_root(l))
        .or_else(|| l.app.projects.first().map(|p| p.path.clone()));
    l.automations.form_error = None;
    l.automations.menu = None;
    l.automations.pending_delete = None;
    l.automations.editor = Some(form::Editor::new());
}

pub fn edit(s: &mut Workspace, id: &str) {
    let l = live_mut(s);
    let Some(definition) = l.automations.definition(id).cloned() else {
        return;
    };
    l.automations.form_error = None;
    l.automations.menu = None;
    l.automations.pending_delete = None;
    l.automations.inbox = false;
    l.automations.project = Some(definition.project.clone());
    l.automations.editor = Some(form::Editor::from_view(&definition));
}

pub fn cancel_editor(s: &mut Workspace) {
    let state = &mut live_mut(s).automations;
    state.editor = None;
    state.menu = None;
    state.form_error = None;
}

pub fn save(s: &mut Workspace) {
    let l = live_mut(s);
    let Some(editor) = l.automations.editor.as_ref() else {
        return;
    };
    let Some(project) = l.automations.project.clone() else {
        l.automations.form_error = Some("Open an automations project first.".into());
        return;
    };
    if let Some(barrier) = form::barrier(l, &project, editor) {
        l.automations.form_error = Some(barrier.message);
        return;
    }
    let id = editor.id.clone();
    let spec = editor.spec();
    let Some(service) = l.automations.service() else {
        if l.automations.fixture {
            l.automations.editor = None;
            return;
        }
        l.automations.form_error = Some("Automations are unavailable.".into());
        return;
    };
    service.save(Path::new(&project), id.as_deref(), spec);
    l.automations.error = service.error();
    sync(l);
    if l.automations.error.is_none() {
        l.automations.inbox = false;
        l.automations.project_filter = None;
        l.automations.editor = None;
        l.automations.menu = None;
        l.automations.form_error = None;
    } else {
        l.automations.form_error = l.automations.error.clone();
    }
}

pub fn pause(s: &mut Workspace, id: &str, paused: bool) {
    let l = live_mut(s);
    let Some(project) = l.automations.definition(id).map(|d| d.project.clone()) else {
        return;
    };
    let Some(service) = l.automations.service() else {
        return;
    };
    service.pause(Path::new(&project), id, paused);
    l.automations.error = service.error();
    sync(l);
}

pub fn request_delete(s: &mut Workspace, id: String) {
    let state = &mut live_mut(s).automations;
    state.menu = None;
    state.pending_delete = Some(id);
}

pub fn cancel_delete(s: &mut Workspace) {
    live_mut(s).automations.pending_delete = None;
}

pub fn delete(s: &mut Workspace, id: &str) {
    let l = live_mut(s);
    let Some(project) = l.automations.definition(id).map(|d| d.project.clone()) else {
        return;
    };
    let Some(service) = l.automations.service() else {
        return;
    };
    service.delete(Path::new(&project), id);
    l.automations.error = service.error();
    l.automations.pending_delete = None;
    l.automations.editor = None;
    sync(l);
}

pub fn run_now(s: &mut Workspace, id: &str) {
    let l = live_mut(s);
    let Some(project) = l.automations.definition(id).map(|d| d.project.clone()) else {
        return;
    };
    let Some(service) = l.automations.service() else {
        return;
    };
    service.run_now(Path::new(&project), id);
    l.automations.error = service.error();
    sync(l);
    if l.automations.error.is_none() {
        l.automations.inbox = true;
        l.automations.definition_filter = Some(id.into());
        l.automations.status = None;
    }
    l.schedule();
}

fn open_run(s: &mut Workspace, run_id: &str) {
    let Some(run) = live(s)
        .automations
        .runs
        .iter()
        .find(|r| r.id == run_id)
        .cloned()
    else {
        return;
    };
    if run.target == ExecutionTarget::FreshVm {
        open_vm_artifact(s, run_id, run.project);
        if live(s).automations.error.is_none() && !run.read {
            mark(s, run_id, true, run.archived);
        }
        return;
    }
    if run.terminal && !run.read {
        mark(s, run_id, true, run.archived);
    }
    let l = live_mut(s);
    let provider = application_provider(run.provider);
    l.panels.set_overlay(None);
    if let Some(checkout) = run.checkout.as_deref().and_then(|path| path.to_str()) {
        let checkout = checkout.to_owned();
        if let Some(session_id) = run.session_id {
            l.app
                .open_automation_session(run.project, checkout, provider, session_id, run.name);
            l.sync_editors();
            l.panels.screen = Screen::Conversation;
            l.focus();
        } else {
            l.app.open_automation_checkout(run.project, checkout);
        }
        crate::panels::show(s, Screen::Changes);
    }
}

/// A completed fresh-VM run no longer has a live provider session. Open the
/// local transcript and saved patch that were captured before the VM was
/// deleted instead of resuming its session ID in an unrelated checkout.
fn open_vm_artifact(s: &mut Workspace, run_id: &str, project: String) {
    let l = live_mut(s);
    let artifact = match l.automations.artifact_root.as_deref() {
        Some(root) => caelum_core::automations::run_artifact_at(root, run_id),
        None => caelum_core::automations::run_artifact(run_id),
    };
    let Some(artifact) = artifact else {
        l.automations.error = Some(
            "No local transcript or patch was saved for this fresh-VM run. The VM and its provider session were already deleted."
                .into(),
        );
        return;
    };
    let selected = artifact
        .session
        .as_ref()
        .or(artifact.transcript.as_ref())
        .or(artifact.patch.as_ref())
        .cloned();
    let Some(selected) = selected else {
        l.automations.error = Some("The saved fresh-VM run artifact is empty.".into());
        return;
    };
    if !l.app.open_automation_artifact(project.clone()) {
        l.automations.error = Some("The automation run project is unavailable.".into());
        return;
    }
    l.panels.set_overlay(None);
    l.automations.error = None;
    if let Some(patch) = &artifact.patch {
        l.app.open_file(project.clone(), path_string(patch));
    }
    if artifact.session.is_some()
        && let Some(transcript) = &artifact.transcript
    {
        l.app.open_file(project.clone(), path_string(transcript));
    }
    l.app.open_file(project.clone(), path_string(&selected));
    l.panels.inspector = Screen::Files;
    l.focus();
    s.inspector.set_open(true);
}

fn path_string(path: &std::path::Path) -> String {
    path.to_string_lossy().into_owned()
}

pub(crate) fn run_tone(run: &RunView, k: &Kit) -> rune::Color {
    let status = run.status.to_ascii_lowercase();
    if status.contains("fail") || status.contains("error") {
        k.c.danger.fg
    } else if format::attention(run) {
        k.c.warning.fg
    } else if run.terminal {
        k.c.success.fg
    } else if status.contains("run") || status.contains("start") || status.contains("prepar") {
        k.c.text_accent
    } else {
        k.c.text_muted
    }
}

pub(crate) fn run_status(run: &RunView) -> String {
    let mut status = run.status.replace('_', " ");
    if let Some(first) = status.get_mut(0..1) {
        first.make_ascii_uppercase();
    }
    if status.trim().is_empty() {
        if run.terminal {
            "Finished".into()
        } else {
            "Running".into()
        }
    } else {
        status
    }
}

pub(crate) fn definition_due(definition: &AutomationView, now: i64) -> String {
    if definition.paused {
        return "Paused".into();
    }
    match &definition.spec.trigger {
        caelum_core::automations::Trigger::Manual => "Run on demand".into(),
        caelum_core::automations::Trigger::Cron(_) => definition
            .next_due_ms
            .map_or_else(|| "No upcoming run".into(), |due| format::due(now, due)),
        _ => "Waiting for event".into(),
    }
}

pub(crate) fn definition_due_help(definition: &AutomationView) -> Option<String> {
    definition.next_due_ms.map(format::utc).filter(|_| {
        !definition.paused
            && matches!(
                &definition.spec.trigger,
                caelum_core::automations::Trigger::Cron(_)
            )
    })
}

pub(crate) fn now_ms() -> i64 {
    presentation::now().min(i64::MAX as u64) as i64
}

pub(crate) fn application_provider(provider: AutomationProvider) -> Provider {
    match provider {
        AutomationProvider::Codex => Provider::Codex,
        AutomationProvider::OpenCode => Provider::OpenCode,
        AutomationProvider::Antigravity => Provider::Antigravity,
    }
}
