//! One palette-owned request. Dismissing the palette drops the request, so a
//! late worker cannot navigate away from a different session.
use super::{Mode, State};
use crate::{
    Workspace,
    context::EditMenu,
    live::{Live, live_mut},
    panels::Screen,
    ui,
};
use caelum_core::git::clone::{Outcome, Plan, Repository, Request};
use rune::{El, FileDialogOptions, Key, KeyEvent, TextEdit, Tx, col, row};
use rune_kit::{ButtonVariant, Kit};
use std::time::{Duration, Instant};

pub(super) struct Form {
    destination: TextEdit,
    due: Option<Instant>,
    plan: Option<Plan>,
    request: Option<Request>,
    error: Option<String>,
    submit: bool,
    from_palette: bool,
    progress: Option<String>,
}

impl Form {
    fn new(from_palette: bool) -> Self {
        Self {
            destination: TextEdit::new(""),
            due: None,
            plan: None,
            request: None,
            error: None,
            submit: false,
            from_palette,
            progress: None,
        }
    }

    fn changed(&mut self) {
        self.request = None;
        self.plan = None;
        self.error = None;
        self.submit = false;
        self.progress = None;
        self.due = Some(Instant::now() + Duration::from_millis(180));
    }

    fn opening(&self) -> bool {
        self.plan.is_some() && self.request.is_some()
    }
}

fn form(l: &mut Live) -> Option<&mut Form> {
    match &mut l.panels.palette_mut()?.mode {
        Mode::Clone(form) => Some(form),
        _ => None,
    }
}

pub(crate) fn shown(l: &Live) -> bool {
    l.panels
        .palette()
        .is_some_and(|p| matches!(p.mode, Mode::Clone(_)))
}

pub(crate) fn opening(l: &Live) -> bool {
    l.panels
        .palette()
        .is_some_and(|p| matches!(&p.mode, Mode::Clone(form) if form.opening()))
}

pub(crate) fn open(s: &mut Workspace) {
    crate::context::close(s);
    live_mut(s)
        .panels
        .open_palette(State::new(Mode::Clone(Box::new(Form::new(false)))));
}

pub(super) fn detect(s: &mut Workspace, tx: &mut Tx, matched: bool) -> bool {
    let l = live_mut(s);
    let Some(state) = l.panels.palette_mut() else {
        return false;
    };
    let input = state.query.text.trim();
    // Existing branch matches take precedence over ambiguous owner/repo shorthand.
    if (matched && !input.contains("://") && !input.starts_with("git@"))
        || Repository::parse(input).is_none()
    {
        return false;
    }
    state.mode = Mode::Clone(Box::new(Form::new(true)));
    source_changed(s, tx);
    tx.focus_when_shown("clone-source", false);
    true
}

fn source_changed(s: &mut Workspace, tx: &mut Tx) {
    let l = live_mut(s);
    let Some(state) = l.panels.palette_mut() else {
        return;
    };
    let Mode::Clone(f) = &mut state.mode else {
        return;
    };
    if f.from_palette && state.query.text.is_empty() && !f.opening() {
        state.mode = Mode::Commands;
        tx.focus_when_shown("palette-search", false);
        return;
    }
    f.changed();
    let Some(repo) = Repository::parse(&state.query.text) else {
        f.destination.clear();
        f.due = (!state.query.text.trim().is_empty())
            .then(|| Instant::now() + Duration::from_millis(450));
        return;
    };
    f.destination
        .replace_text(repo.destination(&l.app.preferences.projects_directory));
}

fn submit(s: &mut Workspace) {
    let Some(f) = form(live_mut(s)) else { return };
    if !f.opening() {
        f.submit = true;
        if f.request.is_none() && f.plan.is_none() {
            f.due = Some(Instant::now());
        }
    }
}

pub(super) fn key(s: &mut Workspace, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if ev.key != Key::Enter || !matches!(tx.focused(), Some("clone-source" | "clone-destination")) {
        return false;
    }
    if !tx.key_repeat() {
        submit(s);
    }
    true
}

pub(crate) fn poll(l: &mut Live, tx: &mut Tx) -> bool {
    if !shown(l) {
        return false;
    }
    let wake = l.waker();
    let notify = move || {
        if let Some(wake) = wake {
            wake();
        }
    };
    let f = form(l).unwrap();
    if let Some(due) = f.due {
        if let Some(delay) = due.checked_duration_since(Instant::now()) {
            tx.wake_after(delay);
            return false;
        }
        f.due = None;
        let input = f.destination.text.clone();
        let Some(repo) = Repository::parse(&l.panels.palette().unwrap().query.text) else {
            let text = l.panels.palette().unwrap().query.text.trim().to_owned();
            if !text.is_empty() {
                let f = form(l).unwrap();
                f.submit = false;
                f.error = Some("Enter a credential-free HTTPS or SSH URL, or owner/repo.".into());
                return true;
            }
            return false;
        };
        let projects = l
            .app
            .projects
            .iter()
            .filter(|p| l.app.native_checkout(&p.path).is_none())
            .map(|p| p.path.clone())
            .collect();
        let f = form(l).unwrap();
        match Request::inspect(repo, input, projects, notify) {
            Ok(request) => f.request = Some(request),
            Err(error) => f.error = Some(error),
        }
        return true;
    }
    let mut changed = false;
    if f.opening() {
        tx.wake_after(Duration::from_millis(200));
        let progress = f.request.as_ref().and_then(Request::progress);
        changed = f.progress != progress;
        f.progress = progress;
    }
    if let Some(result) = f.request.as_ref().and_then(Request::poll) {
        f.request = None;
        changed = true;
        match result {
            Ok(Outcome::Ready(plan)) => {
                if plan.existing {
                    f.destination
                        .replace_text(plan.path.to_string_lossy().into_owned());
                }
                f.plan = Some(plan);
                f.error = None;
            }
            Ok(Outcome::Open { path, setup }) => {
                l.panels.set_overlay(None);
                l.panels.clear_routes();
                l.panels.screen = Screen::Conversation;
                l.app.open_checkout(path, setup);
                return true;
            }
            Err(error) => {
                f.submit = false;
                f.error = Some(error);
            }
        }
    }
    if f.submit
        && let Some(plan) = &f.plan
    {
        f.submit = false;
        f.error = None;
        match Request::open(plan.clone(), notify) {
            Ok(request) => {
                f.progress = None;
                f.request = Some(request);
                tx.wake_after(Duration::from_millis(200));
            }
            Err(error) => f.error = Some(error),
        }
        changed = true;
    }
    changed
}

pub(super) fn view(state: &State, f: &Form, k: &Kit) -> El {
    let opening = f.opening();
    let existing = f.plan.as_ref().is_some_and(|p| p.existing);
    let progress = if opening {
        Some(if existing {
            "Opening project…"
        } else {
            f.progress.as_deref().unwrap_or("Cloning repository…")
        })
    } else if f.request.is_some() {
        Some("Checking destination…")
    } else {
        None
    };
    col()
        .w_full()
        .gap(12.)
        .child(
            col()
                .w_full()
                .gap(4.)
                .child(ui::caption("Repository", k))
                .child(
                    ui::field(
                        &state.query,
                        "Repository URL",
                        "HTTPS, SSH or owner/repo",
                        k,
                    )
                    .edit_menu_changed(
                        "clone-source",
                        |s| Some(&mut live_mut(s).panels.palette_mut()?.query),
                        source_changed,
                    )
                    .read_only(opening)
                    .autofocus()
                    .on_input_key(key),
                ),
        )
        .child(
            col()
                .w_full()
                .gap(4.)
                .child(ui::caption("Destination", k))
                .child(
                    row()
                        .w_full()
                        .center_y()
                        .gap(8.)
                        .child(
                            ui::field(
                                &f.destination,
                                "Clone destination",
                                "~/Projects/repository",
                                k,
                            )
                            .grow(1.)
                            .min_w(0.)
                            .edit_menu_changed(
                                "clone-destination",
                                |s| Some(&mut form(live_mut(s))?.destination),
                                |s, _| {
                                    if let Some(f) = form(live_mut(s)) {
                                        f.changed();
                                    }
                                },
                            )
                            .read_only(opening)
                            .on_input_key(key),
                        )
                        .child(
                            ui::Button::new("Browse…")
                                .variant(ButtonVariant::Neutral)
                                .disabled(opening)
                                .on_press_tx(browse_destination)
                                .build(k)
                                .key("clone-browse"),
                        ),
                ),
        )
        .children(
            f.error
                .as_ref()
                .map(|error| ui::caption(error, k).color(k.c.danger.fg).role("alert")),
        )
        .child(
            row()
                .w_full()
                .gap(8.)
                .center_y()
                .children(progress.map(|msg| ui::busy_text(msg, k.ty.small, k).role("status")))
                .child(rune::el().grow(1.))
                .child(
                    ui::Button::new("Cancel")
                        .variant(ButtonVariant::Neutral)
                        .on_press(|s: &mut Workspace| {
                            let l = live_mut(s);
                            if let Some(f) = form(l)
                                && f.opening()
                            {
                                f.changed();
                            } else {
                                l.panels.set_overlay(None);
                                l.focus();
                            }
                        })
                        .build(k)
                        .key("clone-cancel"),
                )
                .children((!opening).then(|| {
                    ui::Button::new(if existing {
                        "Open existing project"
                    } else {
                        "Clone & Open"
                    })
                    .variant(ButtonVariant::Contrast)
                    .disabled(f.plan.is_none())
                    .on_press(submit)
                    .build(k)
                    .key("clone-open")
                })),
        )
}

fn browse_destination(_: &mut Workspace, tx: &mut Tx) {
    tx.open_folder(
        FileDialogOptions {
            title: "Choose clone destination".into(),
            ..Default::default()
        },
        move |s: &mut Workspace, result, _| {
            let Ok(Some(path)) = result else {
                return;
            };
            let l = live_mut(s);
            let Some(state) = l.panels.palette_mut() else {
                return;
            };
            let base = path.to_string_lossy().into_owned();
            let target = Repository::parse(&state.query.text)
                .map_or(base.clone(), |repo| repo.destination(&base));
            if let Mode::Clone(f) = &mut state.mode
                && !f.opening()
            {
                f.destination.replace_text(target);
                f.changed();
            }
        },
    );
}
