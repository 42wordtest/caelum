use super::{OpenCodeError, OpenCodeProvider};
use reqwest::Method;
use serde_json::json;
use std::path::Path;

impl OpenCodeProvider {
    /// The session /generate endpoint inherits the foreground model and full
    /// context. Use one-shot generation for the explicitly chosen background model.
    pub(crate) fn generate_focus(
        &self,
        path: &str,
        session: &str,
        model: &str,
        prompt: &str,
    ) -> Result<String, OpenCodeError> {
        let project = self.project(path)?;
        let server = self.server(&project)?;
        self.session_metadata(&server, &project, session)?;
        let response = server.request_json(
            Method::POST,
            "/api/experimental/generate/text",
            &[],
            Some(json!({"model": super::model_ref(model, None)?, "prompt":prompt})),
        )?;
        response["data"]["text"]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| OpenCodeError::Protocol("session focus response has no text".into()))
    }

    /// Generate transient text without enqueueing a turn or changing session settings.
    pub fn generate_from_context(
        &self,
        project_path: impl AsRef<Path>,
        session_id: &str,
        prompt: &str,
    ) -> Result<String, OpenCodeError> {
        if prompt.trim().is_empty() {
            return Err(OpenCodeError::Protocol(
                "side question must not be empty".into(),
            ));
        }
        let project = self.project(project_path)?;
        let server = self.server(&project)?;
        self.session_metadata(&server, &project, session_id)?;
        let response = server.request_json(
            Method::POST,
            &format!("/api/session/{session_id}/generate"),
            &[],
            Some(json!({ "prompt": prompt })),
        )?;
        response["data"]["text"]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| OpenCodeError::Protocol("side question response has no text".into()))
    }
}
