//! Local, extractive project handoffs. No provider receives the source selection.
use super::{split_context, EntryKind, Scope, Session, SessionKey, Workspace};
use std::fmt::Write;

pub struct Snapshot {
    pub owner: SessionKey,
    pub unbound: bool,
    pub messages: Vec<Item>,
    pub tools: Vec<Item>,
    pub commits: Vec<Item>,
    pub changes: Vec<Item>,
    pub branch: Option<String>,
}

pub struct Item {
    pub text: String,
    pub selected: bool,
    pub author: &'static str,
}

impl Item {
    fn new(text: String) -> Self {
        Self {
            text,
            selected: false,
            author: "",
        }
    }
}

fn excerpt(value: &str, limit: usize) -> String {
    let value = value.trim();
    if let Some((end, _)) = value.char_indices().nth(limit) {
        format!("{}… [truncated]", &value[..end])
    } else {
        value.to_owned()
    }
}

impl Snapshot {
    pub fn capture(session: &Session) -> Option<Self> {
        let owner = session.key()?;
        let mut messages = Vec::new();
        let mut tools = Vec::new();
        for entry in session.conversation.entries.iter().rev() {
            if !entry.complete() || session.previous_scope(entry).is_some() {
                continue;
            }
            let (author, text) = match entry.kind() {
                EntryKind::User => ("You", split_context(&entry.text).0),
                EntryKind::Assistant => (owner.scope.provider.name(), entry.text.as_str()),
                EntryKind::Tool if tools.len() < 12 && !entry.output.trim().is_empty() => {
                    tools.push(Item::new(excerpt(&entry.output, 2048)));
                    continue;
                }
                _ => continue,
            };
            if !text.trim().is_empty() {
                messages.push(Item {
                    text: excerpt(text, 2048),
                    selected: messages.len() < 6,
                    author,
                });
                if messages.len() == 24 {
                    break;
                }
            }
        }
        messages.reverse();
        tools.reverse();
        Some(Self {
            owner,
            unbound: session.unbound,
            messages,
            tools,
            changes: vec![],
            commits: vec![],
            branch: None,
        })
    }

    pub fn set_commits(&mut self, commits: Vec<String>) {
        self.commits = commits.into_iter().map(Item::new).collect();
    }

    pub fn capture_changes(&mut self, app: &Workspace) -> bool {
        let project = &self.owner.scope.project;
        let Some(status) = app
            .services
            .checkouts
            .get(project)
            .and_then(|c| c.git.as_ref())
        else {
            return false;
        };
        self.branch.clone_from(&status.branch);
        self.changes = status
            .changes
            .iter()
            .map(|file| Item::new(file.path.clone()))
            .collect();
        true
    }

    pub fn markdown(&self, app: &Workspace) -> Result<String, String> {
        let project = &self.owner.scope.project;
        let mut document = if self.unbound {
            "# Chat handoff\n".to_owned()
        } else {
            let mut header = format!("# Project handoff\n\n## Worktree\n{project}\n");
            if let Some(branch) = &self.branch {
                writeln!(header, "Branch: {branch}").unwrap();
            }
            header
        };
        let mut goals = Vec::new();
        let mut decisions = Vec::new();
        let mut questions = Vec::new();
        let mut notes = Vec::new();
        for message in self.messages.iter().filter(|m| m.selected) {
            for line in message
                .text
                .lines()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                let normalized = line.trim_start_matches(['-', '*', ' ', '#']).to_lowercase();
                if line.ends_with('?') || normalized.starts_with("open question:") {
                    questions.push(line);
                } else if [
                    "decision:",
                    "decided ",
                    "we decided ",
                    "we chose ",
                    "agreed ",
                ]
                .iter()
                .any(|p| normalized.starts_with(p))
                {
                    decisions.push(line);
                } else if message.author == "You" || normalized.starts_with("goal:") {
                    goals.push(line);
                } else {
                    notes.push(line);
                }
            }
        }
        for (title, entries) in [
            ("Goals", goals),
            ("Decisions", decisions),
            ("Open questions", questions),
            ("Session notes", notes),
        ] {
            if title == "Session notes" && entries.is_empty() {
                continue;
            }
            writeln!(document, "\n## {title}").unwrap();
            for line in entries {
                writeln!(document, "- {line}").unwrap();
            }
        }
        if !self.unbound {
            document.push_str("\n## Relevant changes\n");
            for commit in self.commits.iter().filter(|c| c.selected) {
                writeln!(document, "- {}", commit.text).unwrap();
            }
            for item in self.changes.iter().filter(|c| c.selected) {
                let path = &item.text;
                let task = super::Task::Diff {
                    project: project.clone(),
                    path: path.clone(),
                };
                if app.services.busy(&task) || app.services.error(&task).is_some() {
                    return Err(format!("Could not load {path}. Reselect it to retry."));
                }
                let checkout = app.services.checkouts.get(project);
                let diff = checkout
                    .and_then(|c| c.diffs.get(path))
                    .filter(|d| &d.path == path)
                    .ok_or_else(|| format!("No diff available for {path}"))?;
                writeln!(document, "\n### {path}").unwrap();
                for (label, patch) in [
                    ("Staged", &diff.staged),
                    ("Unstaged", &diff.unstaged),
                    ("Untracked", &diff.untracked),
                ] {
                    if !patch.is_empty() {
                        writeln!(document, "{label}\n```diff\n{}\n```", excerpt(patch, 4096))
                            .unwrap();
                    }
                }
            }
        }
        for tool in self.tools.iter().filter(|t| t.selected) {
            writeln!(document, "\n## Tool output\n```\n{}\n```", tool.text).unwrap();
        }
        Ok(document.trim_end().to_owned())
    }
}

impl Workspace {
    pub fn start_handoff(
        &mut self,
        owner: &SessionKey,
        destination: Scope,
        reviewed: &str,
    ) -> Option<usize> {
        let source = self
            .sessions
            .iter()
            .find(|s| !s.forgotten() && s.key().as_ref() == Some(owner))?;
        let allowed_project = if source.unbound {
            self.checkout_available(&destination.project)
        } else {
            destination.project == owner.scope.project
        };
        if reviewed.trim().is_empty()
            || !allowed_project
            || !self
                .composer_scopes(&destination.project)
                .contains(&destination)
            || !destination.provider_available()
        {
            return None;
        }
        let index = self.new_session(destination);
        self.sessions[index].draft = reviewed.to_owned();
        Some(index)
    }

    pub fn start_general_handoff(
        &mut self,
        owner: &SessionKey,
        provider: super::Provider,
        reviewed: &str,
    ) -> Option<usize> {
        if reviewed.trim().is_empty()
            || !self
                .sessions
                .iter()
                .any(|s| !s.forgotten() && s.unbound && s.key().as_ref() == Some(owner))
            || !self.selectable_providers(None).contains(&provider)
        {
            return None;
        }
        let index = self.new_general_session(provider);
        self.sessions[index].draft = reviewed.to_owned();
        Some(index)
    }
}
