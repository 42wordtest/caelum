use super::{Action, Entry};
use caelum_core::application::MonitorKind::*;

pub(super) fn commands(entries: &mut Vec<Entry>) {
    entries.push(Entry::cmd(
        "Toggle monitor",
        "Show or hide the last monitor",
        Some("⌘⇧M"),
        "dock",
        Action::Monitor(None),
    ));
    for (kind, title, detail) in [
        (
            Session,
            "Toggle session monitor",
            "Turn activity, tools, context and tokens",
        ),
        (
            Workspace,
            "Toggle workspace monitor",
            "Running sessions, approvals and machines",
        ),
        (
            Delivery,
            "Toggle delivery monitor",
            "Git changes, pull request and CI checks",
        ),
        (
            Performance,
            "Toggle performance monitor",
            "Frame time, FPS, CPU and memory",
        ),
    ] {
        entries.push(Entry::cmd(
            title,
            detail,
            None,
            "dock",
            Action::Monitor(Some(kind)),
        ));
    }
}
