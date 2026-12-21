use super::CodexError;
use crate::application::{Access, CodexPermissions, Options, ProjectGroup};
use serde_json::{json, Value};
use std::path::Path;

pub(super) fn configure(
    params: &mut Value,
    path: &Path,
    remote: bool,
    options: &Options,
    projects: Option<&[crate::application::Binding]>,
) -> Result<(), CodexError> {
    let Some(projects) = projects else {
        if let Some(policy) = options
            .permissions
            .or_else(|| remote.then(CodexPermissions::default))
        {
            params["approvalPolicy"] = policy.approval_policy().into();
            params["sandboxPolicy"] = policy.sandbox_policy();
        }
        return Ok(());
    };
    if remote || options.permissions == Some(CodexPermissions::FullAccess) {
        return Err(CodexError::Protocol(
            "Multiple projects require sandboxed local Codex".into(),
        ));
    }
    let group = ProjectGroup {
        worktree: path.to_string_lossy().into_owned(),
        projects: projects.to_vec(),
    };
    group.validate_roots().map_err(CodexError::Protocol)?;
    let git = crate::git::GitClient::new();
    for root in std::iter::once(&group.worktree).chain(projects.iter().map(|p| &p.worktree)) {
        let context = git
            .branch_context(root)
            .map_err(|e| CodexError::Protocol(format!("{root}: {e}")))?;
        if !context.is_some_and(|c| c.root == Path::new(root)) {
            return Err(CodexError::Protocol(format!(
                "Not a Git checkout root: {root}"
            )));
        }
    }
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
        "type":"text", "text":format!("Current session checkouts (primary is cwd; additional access by path): {}", json!(group))
    }));
    Ok(())
}
