use super::{alias, Projects};
use std::{
    collections::{BTreeMap, VecDeque},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
        Mutex,
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const MAX: u64 = (1 << 53) - 1;
const LIMIT: usize = 256;

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .min(MAX as u128) as u64
}

fn push(samples: &mut VecDeque<u64>, us: u64) {
    if samples.len() == LIMIT {
        samples.pop_front();
    }
    samples.push_back(us);
}

#[derive(Default)]
pub(super) struct Observations {
    samples: Mutex<VecDeque<u64>>,
    rejected: AtomicU64,
    unresolved: Mutex<BTreeMap<String, u64>>,
    incomplete: AtomicBool,
}

impl Observations {
    pub(super) fn observe(&self, elapsed: Duration) {
        if let Ok(mut samples) = self.samples.try_lock() {
            push(&mut samples, elapsed.as_micros().min(MAX as u128) as u64);
        }
    }

    pub(super) fn rejected(&self, path: String, exact: bool) {
        if exact {
            self.rejected.fetch_add(1, Relaxed);
            return;
        }
        // Only the worker can run Git to distinguish linked worktrees from
        // unrelated checkouts. Coalesce repeated rejections during outages.
        if let Ok(mut paths) = self.unresolved.try_lock() {
            if paths.len() < 64 || paths.contains_key(&path) {
                *paths.entry(path).or_default() += 1;
                return;
            }
        }
        self.incomplete.store(true, Relaxed);
    }
}

// Worker-owned. Keep the report across failures; submissions during HTTP
// delivery stay in Observations for the next snapshot.
pub(super) struct Window {
    since: u64,
    at: u64,
    errors: u64,
    dropped: Option<u64>,
    samples: VecDeque<u64>,
}

impl Window {
    pub(super) fn new() -> Self {
        let since = now();
        Self {
            since,
            at: since,
            errors: 0,
            dropped: Some(0),
            samples: VecDeque::new(),
        }
    }

    pub(super) fn collect(&mut self, obs: &Observations, projects: &Projects) {
        let paths = std::mem::take(&mut *obs.unresolved.lock().unwrap());
        let mut rejected = obs.rejected.swap(0, Relaxed);
        if obs.incomplete.swap(false, Relaxed) {
            self.dropped = None;
        }
        let samples = std::mem::take(&mut *obs.samples.lock().unwrap());
        for us in samples {
            push(&mut self.samples, us);
        }
        for (path, count) in paths {
            if alias(projects, &path).is_some() {
                rejected = rejected.saturating_add(count);
            }
        }
        if let Some(total) = &mut self.dropped {
            *total = total.saturating_add(rejected);
        }
    }

    pub(super) fn failed(&mut self, terminal: bool) {
        self.errors = self.errors.saturating_add(1);
        if let Some(total) = &mut self.dropped {
            *total = total.saturating_add(u64::from(terminal));
        }
    }

    pub(super) fn acknowledged(&mut self) {
        self.since = self.at;
        self.errors = 0;
        self.dropped = Some(0);
        self.samples.clear();
    }

    pub(super) fn header(&mut self, depth: usize, bytes: usize) -> String {
        self.at = now();
        let mut report = serde_json::json!({
            "v": 1, "at_ms": self.at, "since_ms": self.since.min(self.at),
            "depth": (depth as u64).min(MAX), "errors": self.errors.min(MAX),
            "bytes": (bytes as u64).min(MAX),
        });
        if let Some(n) = self.dropped {
            report["dropped"] = n.min(MAX).into();
        }
        let n = self.samples.len();
        if n > 0 {
            let mut sorted: Vec<_> = self.samples.iter().copied().collect();
            sorted.sort_unstable();
            report["samples"] = n.into();
            report["p95_us"] = sorted[(95 * n).div_ceil(100) - 1].into();
        }
        report.to_string()
    }
}
