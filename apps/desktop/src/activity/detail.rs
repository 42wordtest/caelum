use crate::ui;
use caelum_core::application::presentation::{Outcome, Tool};
use rune::{El, text};
use rune_kit::Kit;

pub(super) fn status(mut header: El, tool: &Tool, k: &Kit) -> El {
    let label = match tool.outcome {
        Outcome::Failure => tool.failed_exit.map_or_else(
            || "Failed".to_owned(),
            |exit| format!("Failed · exit {exit}"),
        ),
        Outcome::Interrupted => "Interrupted".to_owned(),
        Outcome::Running => "Running".to_owned(),
        _ => String::new(),
    };
    header = header.description(&label);
    if matches!(tool.outcome, Outcome::Failure | Outcome::Interrupted) {
        let ink = if tool.outcome == Outcome::Failure {
            k.c.danger.fg
        } else {
            k.c.warning.fg
        };
        header = header.child(text(label).font(k.ty.small_medium).color(ink));
    }
    if !tool.timing.is_empty() {
        header = header.child(ui::caption(&tool.timing, k));
    }
    if !matches!(
        tool.outcome,
        Outcome::Running | Outcome::Failure | Outcome::Interrupted
    ) {
        header = header.child(ui::outcome(tool.outcome, k));
    }
    header
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Part {
    Command,
    Error,
    Output,
}

impl Part {
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Command => "Command",
            Self::Error => "Error",
            Self::Output => "Output",
        }
    }

    pub(super) fn value(self, tool: &Tool) -> &str {
        match self {
            Self::Command => tool.command.as_deref().unwrap_or_default(),
            Self::Error => &tool.error,
            Self::Output if tool.output == tool.error => "",
            Self::Output => &tool.output,
        }
    }
}
