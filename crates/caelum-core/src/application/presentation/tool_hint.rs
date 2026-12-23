use serde_json::Value;

pub(super) fn invocation<'a>(name: &str, input: &'a Value) -> Option<&'a str> {
    input["command"]
        .as_str()
        .or_else(|| input["cmd"].as_str())
        .or_else(|| match name {
            "execute" => input["code"].as_str(),
            _ => None,
        })
}

/// Failed calls can carry the model's diagnostic in the error, output or both.
/// Read only the envelope: a command's output may be a large JSON document.
pub(crate) fn tool_diagnostic(text: &str) -> bool {
    #[derive(serde::Deserialize)]
    struct Envelope<'a> {
        #[serde(rename = "type")]
        kind: &'a str,
    }
    text.trim_start().starts_with('{')
        && serde_json::from_str::<Envelope>(text).is_ok_and(|e| e.kind.starts_with("tool."))
}

/// Keep the interpreter and its flags in the heading and the intact script
/// for disclosure and copying. Bound the preview even for one very long word.
pub(super) fn heading(name: &str, mut summary: String) -> (String, Option<String>) {
    let cutoff = summary.char_indices().nth(180).map(|(i, _)| i);
    if !matches!(name, "Run" | "Code") || (cutoff.is_none() && !summary.contains(['\n', '\r'])) {
        if let Some(end) = cutoff {
            summary.truncate(end);
        }
        return (summary, None);
    }
    let start = summary.trim_start();
    let first = start[..start.floor_char_boundary(80.min(start.len()))]
        .split(['\r', '\n'])
        .next()
        .unwrap_or_default();
    let mut head = String::new();
    for word in first.split_whitespace() {
        if !head.is_empty() && word.starts_with(['\'', '"', '`']) {
            break;
        }
        if !head.is_empty() {
            head.push(' ');
        }
        head.push_str(word);
        if matches!(word, "-c" | "-e" | "-lc" | "--eval") {
            break;
        }
    }
    (format!("{head} …"), Some(summary))
}

pub(super) fn executable(command: &str) -> Option<&str> {
    let word = command.split_whitespace().next()?;
    if !word
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b"/._-+".contains(&b))
    {
        return None;
    }
    let program = word.rsplit('/').next()?;
    (!program.is_empty() && program.len() <= 40).then_some(program)
}

/// A compact tool target suitable for a conversation preview: an executable or checkout-relative path.
pub(crate) fn tool_detail(name: &str, input: &Value, root: Option<&str>) -> Option<String> {
    match name.to_ascii_lowercase().as_str() {
        "bash" | "shell" | "exec_command" | "commandexecution" | "execute" => executable(
            input
                .get("command")
                .or_else(|| input.get("cmd"))?
                .as_str()?,
        )
        .map(str::to_owned),
        "read" | "read_file" | "edit" | "write" | "grep" | "glob" | "filechange" => {
            let input = input
                .as_array()
                .and_then(|changes| changes.first())
                .unwrap_or(input);
            let path = ["filePath", "file_path", "path"]
                .iter()
                .find_map(|p| input.get(p)?.as_str())?;
            let path = if path.starts_with('/') {
                path.strip_prefix(root?)?.strip_prefix('/')?
            } else {
                path.trim_start_matches("./")
            };
            (!path.is_empty()
                && !path.starts_with(['~', '/'])
                && path.len() <= 160
                && !path.chars().any(char::is_control)
                && !path.split('/').any(|p| p == ".."))
            .then(|| path.to_owned())
        }
        _ => None,
    }
}

pub fn tool_action(name: &str, detail: Option<&str>) -> String {
    let (verb, fallback) = match name.to_ascii_lowercase().as_str() {
        "read" | "read_file" => ("Reading", "Reading a file"),
        "edit" | "filechange" | "apply_patch" | "patch" => ("Editing", "Editing files"),
        "write" => ("Writing", "Writing a file"),
        "grep" | "glob" | "search" | "websearch" => ("Searching", "Searching"),
        "bash" | "shell" | "exec_command" | "commandexecution" | "background shell" => {
            ("Running", "Running a command")
        }
        "execute" => ("Running", "Running code"),
        _ => return format!("Using {}", super::excerpt(name)),
    };
    detail.map_or_else(|| fallback.into(), |detail| format!("{verb} {detail}"))
}

/// The short invocation shown inside the transcript. Don't build a full
/// `Tool` (including its patch and potentially large output) for a folded row.
pub fn running_step(entry: &super::Entry, root: &str) -> String {
    if entry.kind() == super::EntryKind::Reasoning {
        return "Thinking".into();
    }
    let input = (entry.input.len() <= 8192)
        .then(|| serde_json::from_str::<Value>(&entry.input).ok())
        .flatten();
    let label = super::tool_label(entry);
    if matches!(label, "Run" | "Code") {
        let command = match input.as_ref() {
            Some(Value::String(s)) => Some(s.as_str()),
            Some(v) => invocation(&entry.name, v),
            None if entry.name == "commandExecution" => Some(entry.input.as_str()),
            None => None,
        };
        if let Some(command) = command.filter(|c| !c.trim().is_empty()) {
            let command = super::hide_shell_ids(
                &command[..command.floor_char_boundary(command.len().min(1024))],
            );
            return tool_action(&entry.name, Some(&heading(label, command).0));
        }
    }
    let detail = input.and_then(|v| tool_detail(&entry.name, &v, Some(root)));
    tool_action(&entry.name, detail.as_deref())
}
