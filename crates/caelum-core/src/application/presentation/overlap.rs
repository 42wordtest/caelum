//! Concurrent writes in the active turns of a single checkout.
use super::turn_summary::written_paths;
use crate::application::{Session, Workspace};
use crate::remote::native::checkout_id;
use std::collections::{BTreeSet, HashMap};
use std::path::{Component, Path, PathBuf};
use uuid::Uuid;

#[derive(Debug, PartialEq, Eq)]
pub struct EditOverlap {
    pub session: usize,
    pub paths: Vec<String>,
}

#[derive(Default)]
pub struct EditOverlaps {
    // Keep only active peers in the displayed checkout. Streaming text deltas
    // don't change the tool rows, so they needn't reparse large patches.
    edits: HashMap<Uuid, Edits>,
}

struct Edits {
    turn: u64,
    rows: u64,
    root: String,
    paths: BTreeSet<String>,
}

fn active(session: &Session) -> Option<u64> {
    if session.stopping() || session.disconnected || session.archived() || session.forgotten() {
        return None;
    }
    session.conversation.turn_started_at()
}

fn relative_path(root: &str, path: &str) -> Option<String> {
    let path = Path::new(path);
    let path = if path.is_absolute() {
        path.strip_prefix(root).ok()?
    } else {
        path
    };
    let mut result = PathBuf::new();
    for part in path.components() {
        match part {
            Component::Normal(name) => result.push(name),
            Component::CurDir => {}
            Component::ParentDir if result.pop() => {}
            _ => return None,
        }
    }
    (!result.as_os_str().is_empty()).then(|| result.to_string_lossy().into_owned())
}

impl EditOverlaps {
    pub fn for_session(&mut self, app: &Workspace, index: usize) -> Vec<EditOverlap> {
        let Some(current) = app.sessions.get(index).filter(|s| active(s).is_some()) else {
            self.edits.clear();
            return Vec::new();
        };
        let project = &current.scope.project;
        // A native checkout ID includes the machine and checkout, shared across
        // provider lanes. Equal absolute paths on different hosts don't match.
        let checkout = checkout_id(project);
        let peers = app
            .sessions
            .iter()
            .enumerate()
            .filter_map(|(i, s)| {
                let turn = active(s)?;
                let matches = match checkout {
                    Some(id) => checkout_id(&s.scope.project) == Some(id),
                    None => s.scope.project == *project,
                };
                matches.then_some((i, s, turn))
            })
            .collect::<Vec<_>>();
        if project.is_empty() || peers.len() < 2 {
            self.edits.clear();
            return Vec::new();
        }
        let root = app
            .native_checkout(project)
            .and_then(|c| c.root.as_deref())
            .unwrap_or(project);
        self.edits
            .retain(|id, _| peers.iter().any(|(_, s, _)| s.local_id == *id));
        for &(_, session, turn) in &peers {
            let conversation = &session.conversation;
            let rows = conversation.rows_generation();
            if self
                .edits
                .get(&session.local_id)
                .is_some_and(|e| e.turn == turn && e.rows == rows && e.root == root)
            {
                continue;
            }
            let paths = conversation
                .turn_entries()
                .flat_map(written_paths)
                .filter_map(|path| relative_path(root, &path))
                .collect();
            self.edits.insert(
                session.local_id,
                Edits {
                    turn,
                    rows,
                    root: root.into(),
                    paths,
                },
            );
        }
        let mine = &self.edits[&current.local_id].paths;
        peers
            .into_iter()
            .filter(|(i, _, _)| *i != index)
            .filter_map(|(session, other, _)| {
                let paths: Vec<_> = mine
                    .intersection(&self.edits[&other.local_id].paths)
                    .cloned()
                    .collect();
                (!paths.is_empty()).then_some(EditOverlap { session, paths })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::application::{Entry, EntryKind, Provider, Scope};
    use serde_json::json;

    fn start(app: &mut Workspace, project: &str) -> usize {
        let index = app.new_background_session(Scope {
            project: project.into(),
            provider: Provider::Codex,
        });
        let session = &mut app.sessions[index];
        session.remote_id = Some(format!("thread-{index}"));
        session.conversation.begin_turn(None, 1000);
        session.conversation.set_working(true);
        index
    }

    fn write(session: &mut Session, path: &str) {
        let id = session.conversation.entries.len();
        session.conversation.apply(
            Provider::Codex,
            "item/completed",
            &json!({
                "item": {"id": id.to_string(), "type": "fileChange", "status": "completed",
                    "changes": [{"path":path,"diff":"@@ -1 +1 @@\n-a\n+b"}]}
            }),
        );
    }

    #[test]
    fn groups_repeated_edits_across_providers_and_clears_on_settle_or_cancel() {
        let mut app = Workspace::default();
        let a = start(&mut app, "/repo");
        let b = start(&mut app, "/repo");
        let c = start(&mut app, "/repo");
        app.sessions[b].scope.provider = Provider::OpenCode;
        let mut edit = Entry::new("edit".into(), EntryKind::Tool, String::new(), true);
        edit.name = "edit".into();
        edit.input = json!({"filePath":"./src/lib.rs"}).to_string();
        app.sessions[b].conversation.entries.push(edit);
        write(&mut app.sessions[c], "other.rs");
        let mut cache = EditOverlaps::default();
        assert!(cache.for_session(&app, a).is_empty());
        write(&mut app.sessions[a], "/repo/src/lib.rs");
        write(&mut app.sessions[a], "src/./lib.rs");
        write(&mut app.sessions[a], "other.rs");
        assert_eq!(
            cache.for_session(&app, a),
            [
                EditOverlap {
                    session: b,
                    paths: vec!["src/lib.rs".into()]
                },
                EditOverlap {
                    session: c,
                    paths: vec!["other.rs".into()]
                }
            ]
        );
        app.sessions[b].conversation.settle();
        app.sessions[b].conversation.begin_turn(None, 2000);
        app.sessions[b].conversation.set_working(true);
        assert_eq!(cache.for_session(&app, a).len(), 1);
        app.cancel(c);
        assert!(cache.for_session(&app, a).is_empty());
        write(&mut app.sessions[b], "src/lib.rs");
        assert_eq!(cache.for_session(&app, a).len(), 1);
        app.sessions[a].disconnected = true;
        assert!(cache.for_session(&app, a).is_empty());
    }

    #[test]
    fn native_patch_paths_retain_real_directory_names() {
        let mut entry = Entry::new("patch".into(), EntryKind::Tool, String::new(), true);
        entry.name = "apply_patch".into();
        entry.input =
            "*** Begin Patch\n*** Update File: a/lib.rs\n@@\n-old\n+new\n*** End Patch".into();
        assert_eq!(written_paths(&entry), ["a/lib.rs"]);
        entry.input = "--- a/a/lib.rs\n+++ b/a/lib.rs\n@@ -1 +1 @@\n-old\n+new".into();
        assert_eq!(written_paths(&entry), ["a/lib.rs"]);
    }

    #[test]
    fn restricts_matches_to_one_machine_and_checkout() {
        let mut app = Workspace::default();
        for project in [
            "/repo",
            "/repo-wt",
            "ssh://checkout/ssh-a",
            "ssh://checkout/ssh-b",
            "ssh://checkout/ssh-a/opencode/worker",
        ] {
            let i = start(&mut app, project);
            write(&mut app.sessions[i], "lib.rs");
        }
        let mut cache = EditOverlaps::default();
        assert!(cache.for_session(&app, 0).is_empty());
        assert!(cache.for_session(&app, 3).is_empty());
        assert_eq!(
            cache.for_session(&app, 2),
            [EditOverlap {
                session: 4,
                paths: vec!["lib.rs".into()]
            }]
        );
        assert!(relative_path("/repo", "/repo-wt/lib.rs").is_none());
        assert!(relative_path("/repo", "../lib.rs").is_none());
    }

    #[test]
    fn ignores_reads_failed_edits_and_unattributed_writes_but_accepts_patch_headers() {
        let mut app = Workspace::default();
        let a = start(&mut app, "/repo");
        let b = start(&mut app, "/repo");
        write(&mut app.sessions[a], "lib.rs");
        for name in ["read", "write", "edit", "fileChange"] {
            let mut entry = Entry::new(
                name.into(),
                EntryKind::Tool,
                String::new(),
                name != "fileChange",
            );
            entry.name = name.into();
            entry.output = "Modified lib.rs".into();
            if name != "write" {
                entry.metadata = json!({"files":[{"path":"lib.rs"}]});
            }
            if name == "edit" {
                entry.error = "denied".into();
            }
            app.sessions[b].conversation.entries.push(entry);
        }
        let mut cache = EditOverlaps::default();
        assert!(cache.for_session(&app, a).is_empty());
        app.sessions[b].conversation.apply(Provider::Codex, "item/completed", &json!({
            "item":{"id":"patch", "type":"apply_patch","arguments":{
                "patchText":"*** Begin Patch\n*** Update File: lib.rs\n@@\n-old\n+new\n*** End Patch"}}
        }));
        assert_eq!(cache.for_session(&app, a)[0].paths, ["lib.rs"]);
    }
}
