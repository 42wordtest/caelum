use super::{Overlay, Screen, overlays};
use crate::{
    Workspace,
    context::EditMenu,
    live::{Live, live, live_mut},
    ui::{self, Button},
};
use caelum_core::{
    application::{
        Scope, Task,
        handoff::{Item, Snapshot},
    },
    git::GitClient,
};
use rune::{El, ScrollSpec, TextEdit, Tx, col, row, text, text_input};
use rune_kit::{ButtonVariant, Checkbox, Kit, ScrollBar};
use std::sync::mpsc::{self, Receiver, TryRecvError};

pub(super) struct Form {
    source: Snapshot,
    title: String,
    destination: Option<Scope>,
    expanded: [bool; 4],
    waiting_session: Option<usize>,
    waiting_git: bool,
    commits: Option<Receiver<Vec<String>>>,
    review: Option<TextEdit>,
    previous_review: Option<TextEdit>,
    error: Option<String>,
}

fn form(s: &mut Workspace) -> Option<&mut Form> {
    match live_mut(s).panels.overlay.as_mut()? {
        Overlay::Handoff(form) => Some(form),
        _ => None,
    }
}

pub(crate) fn open(s: &mut Workspace, index: usize) {
    let l = live_mut(s);
    let session = &l.app.sessions[index];
    let Some(mut source) = Snapshot::capture(session).filter(|_| !session.unbound) else {
        l.app.sessions[index].error =
            Some("Start a project session before creating a handoff.".into());
        return;
    };
    let title = session.display_title().to_owned();
    let waiting_session =
        (!session.loaded() && session.conversation.entries.is_empty()).then_some(index);
    if waiting_session.is_some() && !session.loading() {
        l.app.refresh_session(index);
    }
    let project = source.owner.scope.project.clone();
    let scopes = l.app.composer_scopes(&project);
    let destination = scopes
        .iter()
        .find(|scope| **scope == source.owner.scope)
        .or(scopes.first())
        .cloned();
    let waiting_git = !source.capture_changes(&l.app);
    if waiting_git {
        l.app.task(Task::Git {
            project: project.clone(),
        });
    }
    let commits = l
        .waker()
        .filter(|_| caelum_core::remote::native::checkout_id(&project).is_none())
        .map(|wake| {
            let (send, receive) = mpsc::channel();
            std::thread::spawn(move || {
                let commits = GitClient::new()
                    .recent_commits(&project)
                    .unwrap_or_default();
                if send.send(commits).is_ok() {
                    wake();
                }
            });
            receive
        });
    l.panels.overlay = Some(Overlay::Handoff(Box::new(Form {
        source,
        title,
        destination,
        expanded: [true, false, false, false],
        waiting_session,
        waiting_git,
        commits,
        review: None,
        previous_review: None,
        error: None,
    })));
    l.schedule();
}

pub(crate) fn poll(l: &mut Live) -> bool {
    let Some(Overlay::Handoff(f)) = &mut l.panels.overlay else {
        return false;
    };
    let mut changed = false;
    if let Some(index) = f.waiting_session {
        let session = l
            .app
            .sessions
            .get(index)
            .filter(|session| session.key().as_ref() == Some(&f.source.owner));
        if !session.is_some_and(|session| session.loading()) {
            if let Some(snapshot) = session
                .filter(|session| session.loaded())
                .and_then(Snapshot::capture)
            {
                f.source.messages = snapshot.messages;
                f.source.tools = snapshot.tools;
            } else {
                f.error = Some("Session history unavailable".into());
            }
            f.waiting_session = None;
            changed = true;
        }
    }
    if f.waiting_git
        && !l.app.services.busy(&Task::Git {
            project: f.source.owner.scope.project.clone(),
        })
    {
        f.source.capture_changes(&l.app);
        f.waiting_git = false;
        changed = true;
    }
    if let Some(rx) = &f.commits {
        match rx.try_recv() {
            Err(TryRecvError::Empty) => {}
            result => {
                f.source.set_commits(result.unwrap_or_default());
                f.commits = None;
                changed = true;
            }
        }
    }
    changed
}

#[derive(Clone, Copy, PartialEq)]
enum Group {
    Messages,
    Changes,
    Commits,
    Tools,
}

impl Group {
    fn label(self) -> &'static str {
        match self {
            Self::Messages => "Recent messages",
            Self::Changes => "Working tree changes",
            Self::Commits => "Recent commits",
            Self::Tools => "Tool output",
        }
    }

    fn toggle(self, s: &mut Workspace, index: usize) {
        let Some(f) = form(s) else { return };
        f.error = None;
        f.previous_review = None;
        let items = match self {
            Self::Messages => &mut f.source.messages,
            Self::Changes => &mut f.source.changes,
            Self::Commits => &mut f.source.commits,
            Self::Tools => &mut f.source.tools,
        };
        let item = &mut items[index];
        item.selected = !item.selected;
        if self == Self::Changes && item.selected {
            let task = Task::Diff {
                project: f.source.owner.scope.project.clone(),
                path: item.text.clone(),
            };
            let l = live_mut(s);
            l.app.task(task);
            l.schedule();
        }
    }
}

impl Form {
    pub(super) fn title(&self) -> &'static str {
        if self.review.is_some() {
            "Review handoff"
        } else {
            "Create handoff"
        }
    }

    fn groups(&self) -> [(Group, &[Item]); 4] {
        [
            (Group::Messages, &self.source.messages),
            (Group::Changes, &self.source.changes),
            (Group::Commits, &self.source.commits),
            (Group::Tools, &self.source.tools),
        ]
    }

    fn selection(&self, k: &Kit) -> El {
        let mut list = col().w_full().min_h(0.).grow(1.).scroll(ScrollSpec {
            stick_bottom: false,
        });
        for (group, items) in self.groups() {
            let id = group as usize;
            let expanded = self.expanded[id];
            let count = items.iter().filter(|i| i.selected).count();
            let pending = (matches!(group, Group::Messages | Group::Tools)
                && self.waiting_session.is_some())
                || (group == Group::Changes && self.waiting_git)
                || (group == Group::Commits && self.commits.is_some());
            let summary = if pending {
                "Loading…".into()
            } else {
                format!("{count} / {}", items.len())
            };
            list = list.child(
                ui::inline_action(
                    row()
                        .w_full()
                        .h(36.)
                        .gap(6.)
                        .center_y()
                        .child(ui::disclosure(expanded, k))
                        .child(
                            text(group.label())
                                .font(k.ty.ui_medium)
                                .color(k.c.text_base)
                                .grow(1.),
                        )
                        .child(ui::caption(summary, k)),
                    k,
                )
                .key(format!("handoff-group-{id}"))
                .label(group.label())
                .expanded(expanded)
                .disabled(items.is_empty())
                .on_press(move |s: &mut Workspace| {
                    if let Some(f) = form(s) {
                        f.expanded[id] = !expanded;
                    }
                }),
            );
            if expanded {
                for (i, item) in items.iter().enumerate() {
                    let label = item.text.lines().next().unwrap_or_default();
                    list = list.child(
                        row()
                            .w_full()
                            .center_y()
                            .h(30.)
                            .pl(18.)
                            .gap(8.)
                            .child(
                                Checkbox::new(item.selected)
                                    .on_toggle(move |s: &mut Workspace| group.toggle(s, i))
                                    .build(k)
                                    .key(format!("handoff-item-{id}-{i}"))
                                    .label(label),
                            )
                            .children(
                                (!item.author.is_empty())
                                    .then(|| ui::caption(item.author, k).w(82.)),
                            )
                            .child(
                                text(label)
                                    .font(k.ty.ui)
                                    .color(k.c.text_base)
                                    .truncate()
                                    .min_w(0.)
                                    .grow(1.)
                                    .help(&item.text),
                            ),
                    );
                }
            }
        }
        list.scroll_bar(k)
    }

    pub(super) fn view(&self, s: &Workspace, k: &Kit) -> El {
        let app = &live(s).app;
        let project = &self.source.owner.scope.project;
        let mut body = col()
            .w_full()
            .h_full()
            .min_h(0.)
            .gap(12.)
            .child(
                row()
                    .w_full()
                    .center_y()
                    .gap(12.)
                    .child(
                        text(&self.title)
                            .font(k.ty.ui_medium)
                            .color(k.c.text_base)
                            .min_w(0.)
                            .grow(1.)
                            .truncate(),
                    )
                    .child(
                        ui::caption(project, k)
                            .truncate()
                            .min_w(0.)
                            .shrink()
                            .help(project),
                    ),
            )
            .child(ui::divider(k));
        let mut footer = row().w_full().center_y().flex_wrap().gap(8.);
        if let Some(editor) = &self.review {
            body = body.child(
                rune::auto_grow(
                    text_input(editor, k.ty.ui)
                        .label("Handoff Markdown")
                        .color(k.c.text_base)
                        .selection_color(k.selection())
                        .w_full()
                        .edit_menu("handoff-editor", |s| form(s)?.review.as_mut()),
                    1,
                    32,
                )
                .key("handoff-scroll")
                .h(0.)
                .min_h(0.)
                .grow(1.)
                .px(10.)
                .py(8.)
                .radius(7.)
                .fill(k.c.layer_01)
                .border(
                    1.,
                    if editor.focused {
                        k.c.border_focus
                    } else {
                        k.c.border_base
                    },
                )
                .scroll_bar(k),
            );
            let copied = s.copy_feedback.is_active("handoff-copy", s.clock);
            footer = footer
                .child(
                    Button::new("Back")
                        .variant(ButtonVariant::GhostMuted)
                        .on_press(|s: &mut Workspace| {
                            if let Some(f) = form(s) {
                                f.previous_review = f.review.take();
                                f.error = None;
                            }
                        })
                        .build(k)
                        .key("handoff-back"),
                )
                .child(
                    Button::new(if copied { "Copied" } else { "Copy Markdown" })
                        .variant(ButtonVariant::GhostMuted)
                        .on_press_tx(|s: &mut Workspace, tx: &mut Tx| {
                            if let Some(text) = form(s)
                                .and_then(|f| f.review.as_ref())
                                .map(|e| e.text.clone())
                            {
                                crate::copy_feedback::text(s, tx, "handoff-copy", text);
                            }
                        })
                        .build(k)
                        .key("handoff-copy"),
                );
        } else {
            body = body.child(self.selection(k));
            footer = footer.child(
                Button::new("Cancel")
                    .variant(ButtonVariant::GhostMuted)
                    .on_press(overlays::close)
                    .build(k),
            );
        }
        let mut providers = ui::segmented_track().label("Destination provider");
        for scope in app.composer_scopes(project) {
            let name = scope.provider.name();
            providers = providers.child(
                ui::segment(name, Some(&scope) == self.destination.as_ref(), k)
                    .key(format!("handoff-provider-{name}"))
                    .on_press(move |s: &mut Workspace| {
                        if let Some(f) = form(s) {
                            f.destination = Some(scope.clone());
                        }
                    }),
            );
        }
        let button = if let Some(editor) = &self.review {
            Button::new("Start session")
                .variant(ButtonVariant::Contrast)
                .disabled(editor.text.trim().is_empty() || self.destination.is_none())
                .on_press(start)
                .build(k)
                .key("handoff-start")
        } else {
            let loading = self.source.changes.iter().any(|c| {
                c.selected
                    && app.services.busy(&Task::Diff {
                        project: project.clone(),
                        path: c.text.clone(),
                    })
            });
            let empty = self
                .groups()
                .iter()
                .all(|(_, items)| !items.iter().any(|i| i.selected));
            Button::new(if self.previous_review.is_some() {
                "Resume review"
            } else if loading {
                "Loading changes…"
            } else {
                "Generate handoff"
            })
            .variant(ButtonVariant::Contrast)
            .disabled(empty || loading || self.waiting_session.is_some())
            .on_press_tx(generate)
            .build(k)
            .key("handoff-generate")
        };
        body.children(
            self.error
                .as_ref()
                .map(|e| ui::caption(e, k).color(k.c.danger.fg).role("alert")),
        )
        .child(ui::divider(k))
        .child(
            row()
                .w_full()
                .center_y()
                .flex_wrap()
                .gap(12.)
                .child(ui::caption("New session", k))
                .child(providers),
        )
        .child(footer.child(rune::el().grow(1.)).child(button))
    }
}

fn generate(s: &mut Workspace, tx: &mut Tx) {
    let l = live_mut(s);
    let Some(Overlay::Handoff(f)) = &mut l.panels.overlay else {
        return;
    };
    if let Some(editor) = f.previous_review.take() {
        f.review = Some(editor);
        tx.focus_when_shown("handoff-editor", true);
        return;
    }
    match f.source.markdown(&l.app) {
        Ok(document) => {
            let mut editor = TextEdit::new(document);
            editor.set_caret(0);
            f.review = Some(editor);
            f.error = None;
            tx.focus_when_shown("handoff-editor", true);
        }
        Err(error) => f.error = Some(error),
    }
}

fn start(s: &mut Workspace) {
    let l = live_mut(s);
    let Some(Overlay::Handoff(f)) = &mut l.panels.overlay else {
        return;
    };
    let (Some(editor), Some(destination)) = (&f.review, &f.destination) else {
        return;
    };
    if l.app
        .start_handoff(&f.source.owner, destination.clone(), &editor.text)
        .is_none()
    {
        f.error = Some("Session or provider no longer available".into());
        return;
    }
    l.panels.overlay = None;
    l.panels.clear_routes();
    l.panels.screen = Screen::Conversation;
    l.split.active = crate::split::ActivePane::Primary;
    l.sync_editors();
    l.focus();
    l.schedule();
}
