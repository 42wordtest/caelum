use caelum_core::application::{
    Binding, EntryKind, ProjectGroup, Provider, Scope, Session, Workspace,
};
use hyper::{Method, Uri};
use serde_json::{json, Value};
use uuid::Uuid;

use super::Reply;

pub(super) enum Request {
    Machines,
    List,
    Get(Uuid),
    Create(Scope, Option<String>, Option<String>, Option<Vec<Binding>>),
    Projects(Uuid, Vec<Binding>),
    Groups,
    Save(String, ProjectGroup),
    Delete(String),
    Prompt(Uuid, String),
    Messages(Uuid, Page),
    Worktrees,
}

pub(super) enum Page {
    Offset(usize),
    Cursor(String),
}

pub(super) fn error(code: u16, message: &str) -> Reply {
    (code, json!({"error":message}))
}

impl Request {
    pub fn parse(method: &Method, uri: &Uri, body: &[u8]) -> Result<Self, Reply> {
        let path: Vec<_> = uri.path().split('/').collect();
        let missing = || error(404, "Unknown route or session");
        let id = |s: &str| Uuid::parse_str(s).map_err(|_| missing());
        let data: Value = if method == Method::POST {
            serde_json::from_slice(body).map_err(|_| error(400, "Expected JSON"))?
        } else {
            Value::Null
        };
        let text = |key: &str| {
            data[key]
                .as_str()
                .filter(|s| !s.trim().is_empty())
                .map(str::to_owned)
                .ok_or_else(|| error(400, &format!("Expected nonempty {key}")))
        };
        match (method.as_str(), path.as_slice()) {
            ("GET", ["", "api", "groups"]) => Ok(Self::Groups),
            ("POST", ["", "api", "groups"]) => Ok(Self::Save(
                text("name")?,
                serde_json::from_value(data["group"].clone())
                    .map_err(|e| error(400, &e.to_string()))?,
            )),
            ("POST", ["", "api", "groups", "delete"]) => Ok(Self::Delete(text("name")?)),
            ("POST", ["", "api", "sessions", s, "projects"]) => Ok(Self::Projects(
                id(s)?,
                serde_json::from_value(data["projects"].clone())
                    .map_err(|e| error(400, &e.to_string()))?,
            )),
            ("GET", ["", "api", "sessions"]) => Ok(Self::List),
            ("GET", ["", "api", "machines"]) => Ok(Self::Machines),
            ("GET", ["", "api", "worktrees"]) => Ok(Self::Worktrees),
            ("GET", ["", "api", "sessions", s]) => Ok(Self::Get(id(s)?)),
            ("GET", ["", "api", "sessions", s, "messages"]) => {
                let page = match uri.query() {
                    None => Page::Offset(0),
                    Some(q) => match q.split_once('=') {
                        Some(("offset", n)) => {
                            Page::Offset(n.parse().map_err(|_| error(400, "Expected offset"))?)
                        }
                        Some(("cursor", c)) if !c.is_empty() && !c.contains('&') => {
                            Page::Cursor(c.to_owned())
                        }
                        _ => return Err(error(400, "Expected either cursor or offset")),
                    },
                };
                Ok(Self::Messages(id(s)?, page))
            }
            ("POST", ["", "api", "sessions", s, "prompt"]) => {
                Ok(Self::Prompt(id(s)?, text("prompt")?))
            }
            ("POST", ["", "api", "sessions"]) => {
                if data.as_object().is_some_and(|o| {
                    o.keys().any(|k| {
                        !matches!(
                            k.as_str(),
                            "worktree" | "provider" | "prompt" | "projects" | "group"
                        )
                    })
                }) {
                    return Err(error(
                        400,
                        "Use /api/ssh/sessions with a saved machine for remote launch options.",
                    ));
                }
                let project = text("worktree")?;
                let provider = Provider::ALL
                    .into_iter()
                    .find(|p| data["provider"] == p.as_str())
                    .ok_or_else(|| error(400, "Unknown provider"))?;
                let prompt = data.get("prompt").map(|_| text("prompt")).transpose()?;
                let group = data.get("group").map(|_| text("group")).transpose()?;
                let projects = data
                    .get("projects")
                    .map(|v| serde_json::from_value(v.clone()))
                    .transpose()
                    .map_err(|e| error(400, &e.to_string()))?;
                Ok(Self::Create(
                    Scope { project, provider },
                    prompt,
                    group,
                    projects,
                ))
            }
            _ => Err(missing()),
        }
    }

    pub fn apply(self, app: &mut Workspace) -> Reply {
        if !app.restored() {
            return error(503, "Restoring workspace");
        }
        let id = match self {
            Self::Machines => return (200, Value::Array(app.remote.saved.ssh_machines.iter()
                .map(|(id,m)| json!({"id":id,"name":m.name,"address":m.display_address()})).collect())),
            Self::List => return (200, Value::Array(app.sessions.iter().filter(|s| !s.forgotten())
                .map(|s| summary(app,s)).collect())),
            Self::Worktrees => return (200, Value::Array(app.projects.iter().map(|p|
                json!({"path":p.path,"project":app.group_path(&p.path),"available":app.checkout_available(&p.path)})
            ).collect())),
            Self::Groups => return (200,json!(app.preferences.project_groups)),
            Self::Save(name,group) => return match app.save_project_group(&name,group) {
                Ok(()) => (200,json!(app.preferences.project_groups[&name])),
                Err(e) => error(409,&e)
            },
            Self::Delete(name) => return match app.preferences.project_groups.remove(&name) {
                Some(_) => (200,json!({"deleted":name})),
                None => error(404,"Unknown project group")
            },
            Self::Create(scope,prompt,group,projects) => {
                let mut bindings = projects;
                if let Some(name) = group {
                    let Some(saved) = app.preferences.project_groups.get(&name) else { return error(404,"Unknown project group") };
                    if saved.worktree != scope.project { return error(409,"Group primary does not match worktree"); }
                    bindings.get_or_insert_with(|| saved.projects.clone());
                }
                if let Some(projects) = &bindings {
                    if let Err(e) = app.validate_projects(&scope,projects) { return error(409,&e); }
                }
                return create(app,scope,prompt,bindings);
            }
            Self::Get(id) | Self::Messages(id,_) | Self::Prompt(id,_) | Self::Projects(id,_) => id,
        };
        let Some(i) = app
            .sessions
            .iter()
            .position(|s| s.local_id == id && !s.forgotten())
        else {
            return error(404, "Unknown session");
        };
        match self {
            Self::Projects(_, projects) => match app.set_session_projects(i, projects) {
                Ok(()) => (200, summary(app, &app.sessions[i])),
                Err(e) => error(409, &e),
            },
            Self::Messages(_, page) => messages(app, i, page),
            Self::Prompt(_, prompt) => match app.send_background(i, prompt) {
                Ok(()) => (202, summary(app, &app.sessions[i])),
                Err(reason) => error(409, &reason),
            },
            _ => (200, summary(app, &app.sessions[i])),
        }
    }
}

fn create(
    app: &mut Workspace,
    scope: Scope,
    prompt: Option<String>,
    projects: Option<Vec<Binding>>,
) -> Reply {
    if !app.checkout_available(&scope.project)
        || !app
            .available_providers(Some(&scope.project))
            .contains(&scope.provider)
    {
        return error(409, "Unavailable worktree or provider");
    }
    let i = app.new_background_session(scope);
    app.sessions[i].projects = projects;
    if let Some(prompt) = prompt {
        if let Err(reason) = app.send_background(i, prompt) {
            app.sessions.pop();
            return error(409, &reason);
        }
    }
    (201, summary(app, &app.sessions[i]))
}

pub(super) fn summary(app: &Workspace, s: &Session) -> Value {
    let failure = s
        .error
        .as_deref()
        .or_else(|| s.conversation.failure.notice().map(|n| n.message.as_str()));
    let status = if s.archived() {
        "archived"
    } else if app.needs_input(s) {
        "needs_input"
    } else if failure.is_some() {
        "error"
    } else if s.disconnected {
        "disconnected"
    } else if s.working() {
        "working"
    } else if s.loading_transcript() {
        "loading"
    } else if s.queue_paused() {
        "paused"
    } else if !s.queue.is_empty() || !s.inbox.items.is_empty() {
        "queued"
    } else {
        "idle"
    };
    let ssh = app
        .native_checkout(&s.scope.project)
        .and_then(|c| Some((c.ssh_machine_id()?, c.root.as_deref()?)));
    let machine = ssh.map(|(id, _)| id);
    json!({"id":s.local_id.to_string(),"title":s.title,"provider":s.scope.provider.as_str(),
        "projects":s.projects.as_deref().unwrap_or_default(),
        "machine":machine,"machine_name":machine.and_then(|id|app.remote.saved.ssh_machines.get(id)).map(|m| &m.name),
        "branch":app.session_branch(s),"model":s.options.model,"effort":s.options.effort,
        "worktree":ssh.map_or(s.scope.project.as_str(), |(_,root)|root),"status":status,"error":failure,
        "queued":s.queue.len()+s.inbox.items.len()})
}

fn messages(app: &mut Workspace, i: usize, page: Page) -> Reply {
    let s = &app.sessions[i];
    let entries = s.contiguous_history();
    let end = match &page {
        Page::Offset(offset) => entries.len().saturating_sub(*offset),
        Page::Cursor(cursor) => match s.history_before(cursor) {
            Some(older) => older.len(),
            None => return error(409, "Invalid or stale history cursor for this session"),
        },
    };
    if !s.loaded() || (end == 0 && s.next_cursor().is_some()) {
        if let Some(reason) = &s.error {
            return error(409, reason);
        }
        if !s.loading_transcript() {
            if s.loaded() {
                app.older(i);
            } else {
                app.refresh_session(i);
            }
        }
        return if app.sessions[i].loading_transcript() {
            let retry = match page {
                Page::Offset(offset) => json!({"status":"loading","offset":offset}),
                Page::Cursor(cursor) => json!({"status":"loading","cursor":cursor}),
            };
            (202, retry)
        } else {
            error(409, "History unavailable")
        };
    }
    let start = end.saturating_sub(50);
    let messages:Vec<_>=entries[start..end].iter().map(|e|{
        let kind=match e.kind() {
            EntryKind::User=>"user", EntryKind::Assistant=>"assistant",
            EntryKind::Tool=>"tool", EntryKind::Compaction=>"compaction",
            EntryKind::Status=>"status", EntryKind::Reasoning=>"reasoning",
        };
        json!({"id":s.transcript_id(e),"kind":kind,"text":e.text,"name":e.name,"output":e.output,"complete":e.complete()})
    }).collect();
    let more = start > 0 || s.next_cursor().is_some();
    let next_offset = more.then_some(entries.len() - start);
    let next_cursor = more.then(|| s.transcript_cursor(&entries[start]));
    (
        200,
        json!({"messages":messages,"next_offset":next_offset,"next_cursor":next_cursor}),
    )
}

pub(super) fn spec() -> Value {
    let mut paths = json!({});
    for (method, path, name, code) in [
        ("get", "/api/info", "info", "200"),
        ("get", "/api/sessions", "sessions_list", "200"),
        ("get", "/api/groups", "groups_list", "200"),
        ("post", "/api/groups", "groups_save", "200"),
        ("post", "/api/groups/delete", "groups_delete", "200"),
        (
            "post",
            "/api/sessions/{id}/projects",
            "sessions_projects",
            "200",
        ),
        ("post", "/api/sessions", "sessions_create", "201"),
        ("get", "/api/sessions/{id}", "sessions_status", "200"),
        ("get", "/api/sessions/{id}/messages", "sessions_read", "200"),
        ("post", "/api/sessions/{id}/prompt", "sessions_send", "202"),
        ("get", "/api/worktrees", "worktrees_list", "200"),
        ("get", "/api/machines", "machines_list", "200"),
        ("post", "/api/ssh/worktrees", "ssh_worktrees_list", "200"),
        (
            "post",
            "/api/ssh/worktrees/create",
            "worktrees_create",
            "201",
        ),
        ("post", "/api/ssh/sessions", "ssh_sessions_create", "201"),
        ("get", "/api/events", "events", "200"),
    ] {
        let mut op = json!({"operationId":name,"responses":{(code):{"description":"Success"},
            "default":{"description":"Request failed"}}});
        if path.contains("{id}") {
            op["parameters"] = json!([{"name":"id","in":"path","required":true,"schema":{"type":"string","format":"uuid"}}]);
        }
        if name == "sessions_read" {
            op["description"] = json!("Pass next_cursor as cursor for older messages until null. Use either cursor or the legacy live-tail offset.");
            op["parameters"].as_array_mut().unwrap().push(
                json!({"name":"cursor","in":"query","schema":{"type":"string","minLength":1}}),
            );
            op["parameters"].as_array_mut().unwrap().push(
                json!({"name":"offset","in":"query","schema":{"type":"integer","minimum":0}}),
            );
            op["responses"]["202"] =
                json!({"description":"History loading; retry the same cursor or offset"});
            op["responses"]["409"] =
                json!({"description":"Invalid or stale history cursor, or history unavailable"});
        }
        if method == "post" {
            let mut schema = json!({"type":"object","required":["prompt"],"properties":{"prompt":{"type":"string","minLength":1}}});
            if path.starts_with("/api/ssh/") {
                schema = super::ssh_schema(name);
            } else if name == "groups_save" {
                schema = json!({"type":"object","required":["name","group"],"properties":{"name":{"type":"string"},"group":group_schema()}});
            } else if name == "groups_delete" {
                schema = json!({"type":"object","required":["name"],"properties":{"name":{"type":"string"}}});
            } else if name == "sessions_projects" {
                schema = json!({"type":"object","required":["projects"],"properties":{"projects":group_schema()["properties"]["projects"]}});
            } else if name == "sessions_create" {
                schema["properties"]["projects"] = group_schema()["properties"]["projects"].clone();
                schema["properties"]["group"] = json!({"type":"string"});
                schema["required"] = json!(["worktree", "provider"]);
                schema["properties"]["worktree"] = json!({"type":"string"});
                schema["properties"]["provider"] =
                    json!({"type":"string","enum":Provider::ALL.map(Provider::as_str)});
            }
            op["requestBody"] =
                json!({"required":true,"content":{"application/json":{"schema":schema}}});
        }
        paths[path][method] = op;
    }
    json!({"openapi":"3.1.0","info":{"title":"Caelum","version":env!("CARGO_PKG_VERSION")},
        "components":{"securitySchemes":{"token":{"type":"http","scheme":"bearer"}}},
        "security":[{"token":[]}],"paths":paths})
}

pub fn group_schema() -> Value {
    json!({"type":"object","additionalProperties":false,"required":["worktree","projects"],
    "properties":{"worktree":{"type":"string"},"projects":{"type":"array","items":{
        "type":"object","additionalProperties":false,"required":["worktree","access"],
        "properties":{"worktree":{"type":"string"},"access":{"type":"string","enum":["read","write"]}}
    }}}})
}
