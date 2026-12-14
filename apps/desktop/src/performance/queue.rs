use super::{Duration, History, Instant, Snapshot, number, p95_ms};
use std::collections::HashMap;
use std::fmt::Write;

#[derive(Default)]
pub(super) struct Timing {
    lead: [Option<f64>; 2],
    tight_gaps: usize,
    drains: usize,
    improved: usize,
    rises: usize,
    timed: usize,
    exceeded: usize,
}

impl Snapshot {
    pub(super) fn measure_queue(&mut self, h: &History, now: Instant) {
        if h.presentations.is_empty() {
            return;
        }
        let mut intervals = Vec::new();
        let mut lags = Vec::new();
        let mut reports = HashMap::new();
        for &(at, seq, interval, lag) in h.presentations.iter().rev() {
            if now.saturating_duration_since(at) >= Duration::from_secs(1) {
                break;
            }
            intervals.extend(interval);
            lags.extend(lag);
            reports.insert(seq, (interval, lag));
        }
        self.present_p95 = p95_ms(&mut intervals);
        self.lag_p95 = p95_ms(&mut lags);

        let q = &mut self.queue;
        let mut leads = Vec::new();
        let mut previous = None;
        // Walk draws, not callbacks: a missing report breaks the pair rather
        // than attributing the next available lag to an earlier drain.
        for frame in &h.frames {
            let (interval, lag) = reports.get(&frame.seq).copied().unwrap_or_default();
            let before = previous;
            previous = lag;
            let Some(dt) = interval else { continue };
            let lead = frame.target.map(|target| {
                target.saturating_duration_since(frame.at).as_nanos() as i128
                    - frame.at.saturating_duration_since(target).as_nanos() as i128
            });
            leads.extend(lead);
            let Some(ms) = h.budget else { continue };
            if f64::from(dt) > ms * 1500.
                && let (Some(lead), Some(gpu)) = (lead, frame.gpu_us)
            {
                let margin = lead - i128::from(gpu) * 1000;
                self.long_timed += 1;
                self.long_exceeds += usize::from(margin < 0);
                q.tight_gaps += usize::from(margin < 1_000_000);
            }
            let (Some(a), Some(b)) = (before, lag) else {
                continue;
            };
            let change = f64::from(b) - f64::from(a);
            // Ignore sub-refresh jitter: compare against half a period in µs.
            if frame.before.drain {
                q.drains += 1;
                q.improved += usize::from(change <= -ms * 500.);
            }
            if change >= ms * 500. {
                q.rises += 1;
                if let Some(exceeds) = frame.gpu_exceeds_lead() {
                    q.timed += 1;
                    q.exceeded += usize::from(exceeds);
                }
            }
        }
        if !leads.is_empty() {
            leads.sort_unstable();
            q.lead = [5, 50]
                .map(|p| Some(leads[(p * leads.len()).div_ceil(100) - 1] as f64 / 1_000_000.));
        }
    }
}

impl Timing {
    pub(super) fn append_to(&self, display: &mut String) {
        if self.lead[0].is_some() {
            let [low, median] = self.lead.map(number);
            let _ = write!(
                display,
                "\nSubmit to target p5/p50 {low}/{median} ms · {} timed long gaps with <1 ms GPU margin · lag fell after {}/{} matched drains · {} lag rises, GPU exceeded lead on {}/{} timed rises",
                self.tight_gaps, self.improved, self.drains, self.rises, self.exceeded, self.timed
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::performance::{BetweenDraws, Frame};

    #[test]
    fn lag_changes_require_adjacent_draws_even_when_reports_arrive_out_of_order() {
        let now = Instant::now();
        let mut h = History {
            budget: Some(8.33),
            ..Default::default()
        };
        for seq in 1..=5 {
            let at = now - Duration::from_millis((6 - seq) * 8);
            h.frames.push_back(Frame {
                seq,
                at,
                started: at,
                commits: 0,
                update: 0.,
                encode: 0.,
                target: Some(if seq == 2 {
                    at - Duration::from_millis(1)
                } else {
                    at + Duration::from_millis(4)
                }),
                gpu_us: Some(3000),
                redraw: None,
                before: BetweenDraws {
                    drain: seq == 3 || seq == 5,
                    ..Default::default()
                },
            });
        }
        for (seq, lag) in [(3, 16667), (1, 16667), (5, 8333), (2, 25000)] {
            h.presentations
                .push_back((now, seq, Some(16667), Some(lag)));
        }
        let q = Snapshot::new(&h, now).queue;
        assert_eq!(q.lead, [Some(-1.), Some(4.)]);
        assert_eq!(q.tight_gaps, 1);
        assert_eq!((q.improved, q.drains), (1, 1));
        assert_eq!((q.rises, q.timed, q.exceeded), (1, 1, 1));
    }
}
