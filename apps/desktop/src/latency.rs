//! Diagnostic callbacks observe native frames without requesting additional frames.
pub(super) mod scroll;
#[cfg(test)]
mod tests;
mod workload;

pub use workload::Scenario;
pub use workload::workspace;

use crate::{Workspace, live::Live, panels::Screen};
use caelum_core::diagnostics::{self, Mark};
use std::cell::{Cell, RefCell};

enum Completion {
    Frame,
    History { drawn: bool },
}

struct Pending {
    mark: Mark,
    target: Option<usize>,
    navigation: Option<u64>,
    completion: Completion,
}

#[derive(Clone, Copy, Default)]
enum Replay {
    #[default]
    Disabled,
    Pending(workload::Scenario),
    Running(workload::Scenario),
}

#[derive(Default)]
pub struct State {
    pub(super) capture: Option<diagnostics::Capture>,
    pending: RefCell<Vec<Pending>>,
    navigation: Cell<u64>,
    replay: Cell<Replay>,
    first_frame: Cell<bool>,
    scroll: scroll::Observation,
}

impl State {
    pub fn begin(&self, label: &'static str) -> Option<Mark> {
        let mark = diagnostics::next("interaction", label, 0)?;
        mark.record("begin", 0);
        Some(mark)
    }

    pub fn track(&self, mark: Option<Mark>, target: Option<usize>, history: bool) {
        let Some(mark) = mark else { return };
        let navigation = history.then(|| {
            let next = self.navigation.get().wrapping_add(1);
            self.navigation.set(next);
            next
        });
        let mut pending = self.pending.borrow_mut();
        if pending.len() == 256 {
            mark.record("overflow", 0);
            return;
        }
        pending.push(Pending {
            mark,
            target,
            navigation,
            completion: if history {
                Completion::History { drawn: false }
            } else {
                Completion::Frame
            },
        });
    }

    fn finish_frame(&self, live: &Live, commits: u64) {
        self.pending.borrow_mut().retain_mut(|pending| {
            let visible = match pending.target {
                Some(index) => {
                    live.app.selected == Some(index)
                        && live.panels.screen == Screen::Conversation
                        && !live.base_obscured()
                }
                None => live.panels.screen == Screen::Home,
            };
            if !visible
                || pending
                    .navigation
                    .is_some_and(|n| n != self.navigation.get())
            {
                pending.mark.record("abandoned", 0);
                return false;
            }
            match &mut pending.completion {
                Completion::Frame => {
                    pending.mark.record("drawn", commits);
                    false
                }
                Completion::History { drawn } => {
                    if !*drawn {
                        pending.mark.record("drawn", commits);
                        *drawn = true;
                    }
                    if pending.target.is_some_and(|i| {
                        live.app.sessions[i].loaded() && !live.app.sessions[i].loading()
                    }) {
                        pending.mark.record("ready", commits);
                        false
                    } else {
                        true
                    }
                }
            }
        });
    }
}

pub fn edit(live: &Live) {
    let target = (live.panels.screen == Screen::Conversation)
        .then_some(live.app.selected)
        .flatten();
    live.latency
        .track(live.latency.begin("edit"), target, false);
}

fn finish_replay(handle: rune::AppHandle<Workspace>) {
    // Native quit can exit the process before the launch stack unwinds.
    // Flush the trace after all queued workload updates, before requesting quit.
    handle.update(|state, tx| {
        drop(crate::live::live_mut(state).latency.capture.take());
        tx.quit();
    });
}

pub fn presentation(event: &rune::FrameObservation<'_>) {
    match event {
        rune::FrameObservation::Encoded(frame) if frame.outcome() == rune::FrameOutcome::Drawn => {
            if let Some(mark) = diagnostics::mark("display", "submission", frame.seq(), 0) {
                if let Some(target) = frame.presents_at() {
                    if let Some(lead) = target.checked_duration_since(frame.at()) {
                        mark.record("lead", lead.as_micros() as u64);
                    } else {
                        mark.record("overdue", (frame.at() - target).as_micros() as u64);
                    }
                }
                if let Some(end) = frame.present_returned() {
                    mark.record(
                        "present_call",
                        end.saturating_duration_since(frame.at()).as_micros() as u64,
                    );
                }
                if let Some(us) = frame.gpu_stats().and_then(|gpu| gpu.gpu_us) {
                    mark.record("gpu", us.into());
                }
            }
            if let Some(gpu) = frame.gpu_stats()
                && let Some(mark) = diagnostics::mark("display", "damage", frame.seq(), 0)
            {
                mark.record(gpu.whole_why.unwrap_or("partial"), gpu.damage_pct.into());
            }
        }
        rune::FrameObservation::GpuTime(sample) => {
            if let Some(mark) = diagnostics::mark("display", "submission", sample.seq, 0) {
                mark.record("gpu", sample.gpu_us.into());
            }
        }
        rune::FrameObservation::PresentedTime(p) => {
            if let Some(mark) = diagnostics::mark("display", "presented", p.seq, 0) {
                if let Some(dt) = p.present_dt_us {
                    mark.record("interval", dt.into());
                }
                if let Some(lag) = p.target_lag_us {
                    mark.record(
                        if lag < 0 { "early" } else { "late" },
                        lag.unsigned_abs().into(),
                    );
                }
            }
        }
        rune::FrameObservation::GateSkip(reason) => {
            if let Some(mark) = diagnostics::next("display", "gate", 0) {
                mark.record(reason.as_str(), 1);
            }
        }
        rune::FrameObservation::GpuMeta(gpu) => {
            if let Some(mark) = diagnostics::next("display", "surface", 0) {
                mark.record(gpu.present_mode, gpu.frame_latency.into());
            }
        }
        _ => {}
    }
}

pub fn encoded(frame: &rune::FrameEncoded) {
    let outcome = match frame.outcome() {
        rune::FrameOutcome::Drawn => "drawn",
        rune::FrameOutcome::Unchanged => "unchanged",
        _ => "skipped",
    };
    if let Some(mark) = diagnostics::mark("frame", outcome, frame.seq(), 0) {
        mark.record("update", (frame.update_ms().unwrap_or(0.0) * 1000.0) as u64);
        mark.record("encode", (frame.encode_ms().unwrap_or(0.0) * 1000.0) as u64);
    }
}

pub fn drawn(rt: &rune::Runtime<Workspace>) {
    let Some(live) = &rt.state.live else { return };
    if let Replay::Running(Scenario::Scroll { .. }) = live.latency.replay.get() {
        live.latency.scroll.drawn(live, rt.stats.commits);
    }
    if diagnostics::enabled() {
        if !live.latency.first_frame.replace(true)
            && let Some(mark) = diagnostics::mark("startup", "first_frame", 0, 0)
        {
            mark.record("drawn", 0);
        }
        live.latency.finish_frame(live, rt.stats.commits);
    }
    if let Replay::Pending(scenario) = live.latency.replay.get()
        && let Some(handle) = &rt.state.handle
    {
        live.latency.replay.set(Replay::Running(scenario));
        workload::run(handle.clone(), scenario);
    }
}
