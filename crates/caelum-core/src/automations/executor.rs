pub(super) mod process;
#[cfg(all(test, unix))]
mod tests;
mod worktree;

use std::path::{Path, PathBuf};
/// Prepare the isolated checkout shared by local automation providers.
///
/// The returned directory is the project-equivalent path inside a new detached
/// worktree pinned to a verified commit. It is always outside every existing
/// checkout of the repository.
pub(super) fn prepare_checkout(
    project: &Path,
    run_id: &str,
    base_oid: Option<&str>,
    repository: Option<&str>,
    pull_request: Option<u64>,
) -> Result<PathBuf, String> {
    worktree::prepare(project, run_id, base_oid, repository, pull_request, None)
        .map(|prepared| prepared.cwd)
}
