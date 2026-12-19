use super::{Live, SessionKey};
use crate::split::SecondaryPane;
use caelum_core::{application::Session, telemetry::SessionSpend};
use std::sync::mpsc::{Receiver, TryRecvError};

#[derive(Default)]
pub(crate) struct State(Vec<Snapshot>);

struct Snapshot {
    key: SessionKey,
    value: SessionSpend,
    pending: Option<Receiver<SessionSpend>>,
}

impl Snapshot {
    fn owns(&self, session: &Session) -> bool {
        self.key.scope == session.scope && Some(&self.key.id) == session.remote_id.as_ref()
    }
}

impl Live {
    // Keep only the visible conversations. Replacing the receiver discards late results
    // when a split switches sessions or a newer turn finishes during a read.
    pub(super) fn poll_spend(&mut self, recorded: bool) -> bool {
        let Some(runtime) = &self.runtime else {
            return false;
        };
        let second = match self.split.visible_secondary() {
            Some(SecondaryPane::Session(i)) => Some(*i),
            _ => None,
        };
        let visible = [self.app.selected, second]
            .into_iter()
            .flatten()
            .filter_map(|i| self.app.sessions.get(i));
        self.spend
            .0
            .retain(|row| visible.clone().any(|session| row.owns(session)));
        let mut changed = false;
        for session in visible {
            let Some(row) = self.spend.0.iter_mut().find(|row| row.owns(session)) else {
                if let Some(key) = session.key() {
                    self.spend.0.push(Snapshot {
                        pending: Some(runtime.session_spend(key.clone())),
                        key,
                        value: SessionSpend::default(),
                    });
                }
                continue;
            };
            if recorded {
                row.pending = Some(runtime.session_spend(row.key.clone()));
            }
            if let Some(pending) = &row.pending {
                let value = match pending.try_recv() {
                    Ok(value) => value,
                    Err(TryRecvError::Empty) => continue,
                    Err(TryRecvError::Disconnected) => SessionSpend::default(),
                };
                row.pending = None;
                changed |= row.value != value;
                row.value = value;
            }
        }
        changed
    }

    pub(crate) fn session_spend(&self, index: usize) -> SessionSpend {
        self.spend
            .0
            .iter()
            .find(|row| row.owns(&self.app.sessions[index]))
            .map(|r| r.value)
            .unwrap_or_default()
    }

    pub(crate) fn preview_spend(&mut self, index: usize, value: SessionSpend) {
        if let Some(key) = self.app.sessions[index].key() {
            self.spend.0 = vec![Snapshot {
                key,
                value,
                pending: None,
            }];
        }
    }
}

fn dollars(usd: f64) -> String {
    if usd > 0. && usd < 0.001 {
        "<$0.001".into()
    } else {
        format!("${usd:.3}")
    }
}

pub(crate) fn compact(spend: SessionSpend) -> String {
    let Some(usd) = spend.usd else {
        return "Unknown".into();
    };
    let prefix = if spend.estimated > 0 { "~" } else { "" };
    format!("{prefix}{}", dollars(usd))
}

pub(crate) fn amount(spend: SessionSpend) -> String {
    let Some(usd) = spend.usd else {
        return "Unknown".into();
    };
    let value = dollars(usd);
    let source = if spend.estimated > 0 {
        "Estimated"
    } else {
        "Reported"
    };
    if spend.priced < spend.turns {
        format!(
            "{value} · Partial ({}/{}) · {source}",
            spend.priced, spend.turns
        )
    } else {
        format!("{value} · {source}")
    }
}
