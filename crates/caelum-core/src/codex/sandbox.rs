use super::CodexError;
use crate::application::{Access, CodexPermissions, Options, ProjectGroup};
use serde_json::{json, Value};
use std::path::Path;

pub(super) fn configure(
    params: &mut Value,
    path: &Path,
    remote: Option<&crate::remote::native::Access>,
    options: &Options,
    projects: Option<&[crate::application::Binding]>,
) -> Result<(), CodexError> {
    let Some(projects) = projects else {
        if let Some(policy) = options
            .permissions
            .or_else(|| remote.map(|_| CodexPermissions::default()))
        {
            params["approvalPolicy"] = policy.approval_policy().into();
            params["sandboxPolicy"] = policy.sandbox_policy();
        }
        return Ok(());
    };
    if !projects.is_empty() && options.permissions == Some(CodexPermissions::FullAccess) {
        return Err(CodexError::Protocol(
            "Multiple projects require sandboxed Codex".into(),
        ));
    }
    let group = ProjectGroup {
        worktree: path.to_string_lossy().into_owned(),
        projects: projects.to_vec(),
    };
    group.verify_git(remote).map_err(CodexError::Protocol)?;
    let roots: Vec<_> = projects
        .iter()
        .filter(|p| p.access == Access::Write)
        .map(|p| &p.worktree)
        .collect();
    params["cwd"] = json!(group.worktree);
    params["approvalPolicy"] = "never".into();
    params["sandboxPolicy"] = json!({
        "type":"workspaceWrite", "writableRoots":roots, "networkAccess":false,
        "excludeTmpdirEnvVar":true, "excludeSlashTmp":true
    });
    params["input"].as_array_mut().unwrap().push(json!({
        "type":"text", "text":group.provider_context()
    }));
    Ok(())
}
