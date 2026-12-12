use super::{OpenCodeError, OpenCodeProvider};
use caelum_protocol::OpenCodeBackgroundShell;
use reqwest::Method;
use serde_json::json;
use std::path::Path;

/// A released handle carries no evidence of how the process exited.
#[derive(Debug, serde::Serialize, serde::Deserialize)]
pub enum ShellEnd {
    Released,
    Finished {
        status: String,
        exit: Option<i64>,
        signal: Option<String>,
        completed: Option<u64>,
    },
}

impl OpenCodeProvider {
    /// Read or stop only a shell belonging to the captured session and checkout.
    pub fn shell_action(
        &self,
        project_path: &str,
        session_id: &str,
        id: &str,
        stop: bool,
    ) -> Result<String, OpenCodeError> {
        match self.shell_update(project_path, session_id, id, stop)? {
            (_, Some(ShellEnd::Released)) => Err(OpenCodeError::ShellNotFound(id.into())),
            (output, _) => Ok(output),
        }
    }

    pub(crate) fn shell_update(
        &self,
        project_path: &str,
        session_id: &str,
        id: &str,
        stop: bool,
    ) -> Result<(String, Option<ShellEnd>), OpenCodeError> {
        let project = self.project(project_path)?;
        let server = self.server(&project)?;
        self.session_metadata(&server, &project, session_id)?;
        if id.is_empty()
            || !id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        {
            return Err(OpenCodeError::Protocol("Invalid shell ID".into()));
        }
        let path = format!("/api/shell/{id}");
        let query = [(
            "location[directory]",
            project.path().to_string_lossy().into_owned(),
        )];
        // Only a missing handle on this shell's endpoints is terminal. A session
        // lookup, checkout mismatch or unrelated HTTP 404 is still an error.
        let info = match server.request_json(Method::GET, &path, &query, None) {
            Err(OpenCodeError::ShellNotFound(missing)) if missing == id => {
                return Ok((String::new(), Some(ShellEnd::Released)));
            }
            result => result?,
        };
        let info = &info["data"];
        if info["id"].as_str() != Some(id)
            || info["metadata"]["sessionID"].as_str() != Some(session_id)
        {
            return Err(OpenCodeError::Protocol(
                "Shell does not match the requested command and session".into(),
            ));
        }
        let ended = match info["status"].as_str() {
            Some("running") => None,
            Some(
                status @ ("exited" | "timeout" | "killed" | "completed" | "failed" | "error"
                | "cancelled"),
            ) => Some(ShellEnd::Finished {
                status: status.into(),
                exit: info["exit"].as_i64(),
                signal: info["signal"].as_str().map(str::to_owned),
                completed: info["time"]["completed"].as_u64(),
            }),
            _ => return Err(OpenCodeError::Protocol("Invalid shell status".into())),
        };
        let read = || {
            let mut output = server.request_json(
                Method::GET,
                &format!("{path}/output"),
                &[query[0].clone(), ("limit", "12000".into())],
                None,
            )?;
            if let Some(size) = output["data"]["size"].as_u64().filter(|n| *n > 12000) {
                output = server.request_json(
                    Method::GET,
                    &format!("{path}/output"),
                    &[
                        query[0].clone(),
                        ("cursor", (size - 12000).to_string()),
                        ("limit", "12000".into()),
                    ],
                    None,
                )?;
            }
            let output = output["data"]["output"]
                .as_str()
                .ok_or_else(|| OpenCodeError::Protocol("shell output has no text".into()))?;
            let start = output.ceil_char_boundary(output.len().saturating_sub(12000));
            Ok(output[start..].to_owned())
        };
        let output = match read() {
            Err(OpenCodeError::ShellNotFound(missing)) if missing == id => {
                return Ok((String::new(), ended.or(Some(ShellEnd::Released))));
            }
            // Capturing a last tail is best-effort for an already ended command
            // or an explicit stop. A normal refresh must report read errors.
            Err(_) if stop || ended.is_some() => String::new(),
            result => result?,
        };
        if stop && ended.is_none() {
            match server.request_json(Method::DELETE, &path, &query, None) {
                Err(OpenCodeError::ShellNotFound(missing)) if missing == id => {
                    return Ok((output, Some(ShellEnd::Released)));
                }
                result => result?,
            };
        }
        Ok((output, ended))
    }

    pub fn background_shells(
        &self,
        project_path: impl AsRef<Path>,
        session_id: &str,
    ) -> Result<Vec<OpenCodeBackgroundShell>, OpenCodeError> {
        let project = self.project(project_path)?;
        let server = self.server(&project)?;
        self.session_metadata(&server, &project, session_id)?;
        let response = server.request_json(
            Method::GET,
            "/api/shell",
            &[(
                "location[directory]",
                project.path().to_string_lossy().into_owned(),
            )],
            None,
        )?;
        let shells = response["data"]
            .as_array()
            .ok_or_else(|| OpenCodeError::Protocol("shell response has no data array".into()))?;

        shells
            .iter()
            .filter(|shell| {
                shell["metadata"]["sessionID"].as_str() == Some(session_id)
                    && shell["status"] == "running"
            })
            .map(|shell| {
                serde_json::from_value(json!({
                    "id": shell["id"],
                    "command": shell["command"],
                    "startedAt": shell["time"]["started"],
                }))
                .map_err(|error| {
                    OpenCodeError::Protocol(format!("invalid background shell: {error}"))
                })
            })
            .collect()
    }
}
