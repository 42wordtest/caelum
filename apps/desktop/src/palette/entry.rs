use super::{Action, Entry, Section};

impl Entry {
    pub(super) fn automations() -> Self {
        Self::cmd(
            "Automations",
            "Manage automations and review results",
            None,
            "schedule cron event prompt background inbox",
            Action::Automations,
        )
    }

    pub(super) fn cmd(
        title: &'static str,
        detail: &'static str,
        shortcut: Option<&'static str>,
        keywords: &'static str,
        action: Action,
    ) -> Self {
        Self::new(
            Section::Commands,
            title,
            detail,
            shortcut,
            None,
            keywords,
            action,
        )
    }
}
