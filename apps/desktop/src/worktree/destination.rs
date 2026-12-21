use super::{Live, Screen};

#[derive(Clone, Copy)]
pub(super) enum Destination {
    Session,
    Additional(usize),
    Draft(usize),
    Secondary(usize),
    Home(u64),
}

impl Destination {
    pub(super) fn navigation(l: &Live) -> Self {
        if l.panels.screen == Screen::Home {
            Self::Home(l.app.home.generation())
        } else if l.panels.screen == Screen::Conversation
            && let Some(i) = crate::split::composer_target(l)
            && l.app.sessions[i].composer_draft()
        {
            Self::Draft(i)
        } else if let Some(i) =
            crate::split::composer_target(l).filter(|i| Some(*i) != l.app.selected)
        {
            Self::Secondary(i)
        } else {
            Self::Session
        }
    }
}
