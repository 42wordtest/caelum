use super::{OpenCodeMove, Provider, Workspace};
use crate::remote::{
    native::{checkout_id, project_key, runner_project, worktree_project},
    valid_root, Checkout, Host,
};

impl Workspace {
    // OpenCode IDs are shared across directories of one service, not across
    // machines. A matching path or session ID on the laptop is unrelated.
    fn same_opencode_service(&self, a: &str, b: &str) -> bool {
        match (checkout_id(a), checkout_id(b)) {
            (None, None) => true,
            (Some(_), Some(_)) if runner_project(a) && runner_project(b) => {
                let machine = |path: &str| {
                    self.native_checkout(path)
                        .filter(|c| c.opencode_runner)
                        .and_then(Checkout::machine)
                        .map(|m| &m.key)
                };
                machine(a).is_some_and(|key| machine(b) == Some(key))
            }
            _ => false,
        }
    }

    pub(in crate::application::workspace) fn opencode_session(
        &self,
        listener: &str,
        id: &str,
    ) -> Option<usize> {
        self.sessions.iter().position(|s| {
            !s.forgotten()
                && s.scope.provider == Provider::OpenCode
                && s.remote_id.as_deref() == Some(id)
                && self.same_opencode_service(listener, &s.scope.project)
        })
    }

    pub(super) fn remote_move_project(&mut self, change: &OpenCodeMove) -> Result<String, String> {
        let owner = &change.from.scope.project;
        let destination = &change.project.path;
        let unavailable = "The remote checkout is no longer available.";
        if !self.has_open_checkout(owner) {
            return Err(unavailable.into());
        }
        // Discovery has already checked the session on the destination lane.
        if checkout_id(destination).is_some() {
            return (self.same_opencode_service(owner, destination)
                && self.has_open_checkout(destination))
            .then(|| destination.clone())
            .ok_or_else(|| unavailable.into());
        }
        if !valid_root(destination) || self.checkout_directory(owner) == *destination {
            return Err("Invalid remote OpenCode session location.".into());
        }
        let source = self.native_checkout(owner).ok_or(unavailable)?;
        let machine = source.machine().ok_or(unavailable)?;
        // Reuse an existing checkout, including the primary VM root when a
        // session moves back. Never create a second Boat lifecycle record.
        for (id, checkout) in &self.remote.saved.checkouts {
            if checkout.root.as_ref() == Some(destination)
                && checkout.machine().is_some_and(|m| m.key == machine.key)
                && checkout.opencode_runner
                && self.can_open_vm_session(id)
            {
                return Ok(project_key(&format!("{id}/opencode")));
            }
        }
        if !change.linked_worktree {
            return Err(format!(
                "This OpenCode session moved to '{destination}' on {}. Open that checkout on the same machine and refresh sessions to reconnect.",
                machine.name
            ));
        }
        match machine.key.host {
            Host::Ssh => Ok(self.register_ssh_worktree(owner, destination)?.project),
            Host::Boat => Ok(worktree_project(
                checkout_id(owner).ok_or(unavailable)?,
                destination,
            )),
        }
    }
}
