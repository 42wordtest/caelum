//! Per-window frame work and process-wide resource counters.
use std::{
    cell::RefCell,
    collections::VecDeque,
    rc::Rc,
    sync::mpsc::{self, Receiver, Sender},
    time::{Duration, Instant},
};

use crate::{Workspace, copy_feedback, quiet_button, ui};
use caelum_core::application::MonitorPreferences;
use rune::{El, FrameGate, FrameObservation, FrameOutcome, Tx, col, el, row};
use rune_kit::{Kit, glyphs};

const FRAMES: usize = 600;
const SECONDS: usize = 60;
// Refreshing the dock commits the workspace. Match the FPS window and
// process sampler, while still recording every drawn frame.
const REFRESH_SECONDS: f64 = 1.;

// Several redraw attempts can occur between two draws. Count a reason only
// once per interval, even if Rune rejected the same target repeatedly.
#[derive(Clone, Copy, Default)]
struct BetweenDraws {
    stale: bool,
    submit: bool,
    target: bool,
    drain: bool,
    unchanged: bool,
    skipped: bool,
}

impl BetweenDraws {
    fn gate_skip(&mut self, code: &str) {
        match code {
            "skip_stale" => self.stale = true,
            "skip_submit_gap" => self.submit = true,
            "skip_target_gap" => self.target = true,
            "skip_drain" => self.drain = true,
            _ => {}
        }
    }
}

static PAUSE: rune::Icon = rune::Icon {
    name: "monitor-pause",
    view: 16.,
    body: r#"<path d="M5 3v10M11 3v10" stroke="currentColor" stroke-width="2" stroke-linecap="round"/>"#,
};

static RESUME: rune::Icon = rune::Icon {
    name: "monitor-resume",
    view: 16.,
    body: r#"<path d="M4 2.5 13 8l-9 5.5z" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linejoin="round"/>"#,
};

#[derive(Clone, Copy)]
enum Redraw {
    Partial,
    Whole(&'static str),
}

#[derive(Clone, Copy)]
struct Frame {
    seq: u64,
    gpu_us: Option<u32>,
    redraw: Option<Redraw>,
    before: BetweenDraws,
    at: Instant,
    started: Instant,
    target: Option<Instant>,
    commits: u64,
    update: f64,
    encode: f64,
}

impl Frame {
    fn gpu_exceeds_lead(self) -> Option<bool> {
        let gpu = Duration::from_micros(self.gpu_us?.into());
        Some(
            self.target?
                .checked_duration_since(self.at)
                .is_none_or(|lead| gpu > lead),
        )
    }

    fn work(self) -> f64 {
        self.update + self.encode
    }
}

#[derive(Default)]
struct History {
    // Metal completion reports arrive asynchronously, sometimes before the
    // corresponding encoded callback. Window them by receipt time.
    presentations: VecDeque<(Instant, u64, Option<u32>, Option<i32>)>,
    pending: BetweenDraws,
    frames: VecDeque<Frame>,
    nodes: usize,
    budget: Option<f64>,
    paused: bool,
}

#[derive(Default, Clone, Copy)]
struct Process {
    cpu: Option<f64>,
    rss: Option<f64>,
}

// Dropping the sender interrupts the worker's wait, including on window close.
struct Sampler {
    _stop: Sender<()>,
    readings: Receiver<Process>,
}

fn sample_process() -> Sampler {
    let (stop, exit) = mpsc::channel();
    let (send, readings) = mpsc::sync_channel(2);
    std::thread::spawn(move || {
        let mut previous = None;
        loop {
            let usage = procwatch::usage();
            let now = Instant::now();
            let cpu = previous.and_then(|(at, time)| {
                let elapsed = now.duration_since(at).as_secs_f64();
                Some(100. * usage.cpu_time?.checked_sub(time)?.as_secs_f64() / elapsed)
            });
            previous = usage.cpu_time.map(|t| (now, t));
            let rss = usage.resident.map(|bytes| bytes as f64 / 1048576.);
            let _ = send.try_send(Process { cpu, rss });
            if exit.recv_timeout(Duration::from_secs(1)) != Err(mpsc::RecvTimeoutError::Timeout) {
                break;
            }
        }
    });
    Sampler {
        _stop: stop,
        readings,
    }
}

#[derive(Default)]
pub(crate) struct Monitor {
    gpu: bool,
    gate: Option<FrameGate>,
    history: Rc<RefCell<Option<History>>>,
    sampler: Option<Sampler>,
    process: VecDeque<Process>,
    next: f64,
    snapshot: Snapshot,
}

impl Monitor {
    pub(crate) fn active(&self) -> bool {
        self.history.borrow().is_some()
    }

    pub(crate) fn observer(
        &mut self,
    ) -> (FrameGate, impl Fn(FrameObservation<'_>) + Clone + use<>) {
        let gate = FrameGate::new(false);
        self.gate = Some(gate.clone());
        let history = self.history.clone();
        (gate, move |observation| {
            // Ignore Rune's nested stage events without borrowing the history.
            if !matches!(
                observation,
                FrameObservation::GateSkip(_)
                    | FrameObservation::Encoded(_)
                    | FrameObservation::GpuTime(_)
                    | FrameObservation::PresentedTime(_)
            ) {
                return;
            }
            let mut slot = history.borrow_mut();
            let Some(h) = slot.as_mut() else { return };
            if h.paused {
                return;
            }
            if let FrameObservation::GpuTime(sample) = observation {
                if let Some(f) = h.frames.iter_mut().rev().find(|f| f.seq == sample.seq) {
                    f.gpu_us = Some(sample.gpu_us);
                }
                return;
            }
            if let FrameObservation::PresentedTime(p) = observation {
                if h.presentations.len() == FRAMES {
                    h.presentations.pop_front();
                }
                h.presentations.push_back((
                    Instant::now(),
                    p.seq,
                    p.present_dt_us,
                    p.target_lag_us,
                ));
                return;
            }
            if let FrameObservation::GateSkip(code) = observation {
                h.pending.gate_skip(code.as_str());
                return;
            }
            let FrameObservation::Encoded(event) = observation else {
                return;
            };
            if event.outcome() != FrameOutcome::Drawn {
                h.pending.unchanged |= event.outcome() == FrameOutcome::Unchanged;
                h.pending.skipped |= event.outcome() == FrameOutcome::Skipped;
                return;
            }
            if let Some(hz) = event.refresh_hz().filter(|hz| *hz > 0.) {
                h.budget = Some(1000. / hz);
            }
            if let (Some(update), Some(encode)) = (event.update_ms(), event.encode_ms()) {
                if h.frames.len() == FRAMES {
                    h.frames.pop_front();
                }
                h.frames.push_back(Frame {
                    seq: event.seq(),
                    gpu_us: event.gpu_stats().and_then(|gpu| gpu.gpu_us),
                    // Rune reports a reason for whole frames. A partial
                    // frame's damage percentage can round up to 100.
                    redraw: event
                        .gpu_stats()
                        .map(|gpu| gpu.whole_why.map_or(Redraw::Partial, Redraw::Whole)),
                    before: std::mem::take(&mut h.pending),
                    at: event.at(),
                    started: event.started().unwrap_or(event.at()),
                    target: event.presents_at(),
                    commits: 0,
                    update,
                    encode,
                });
            }
        })
    }

    // Rune calls on_frame_drawn immediately after reporting the encoded frame.
    pub(crate) fn drawn(&self, commits: u64, nodes: usize) {
        if let Some(h) = self.history.borrow_mut().as_mut()
            && !h.paused
            && let Some(frame) = h.frames.back_mut()
        {
            frame.commits = commits;
            h.nodes = nodes;
        }
    }

    pub(crate) fn close(&mut self) {
        if let Some(gate) = &self.gate {
            gate.set_enabled(false);
        }
        self.history.take();
        self.sampler = None;
        self.process.clear();
        self.snapshot = Snapshot::default();
    }

    pub(crate) fn toggle(&mut self, tx: &mut Tx) {
        if self.history.borrow().is_some() {
            self.close();
        } else {
            self.history.replace(Some(History::default()));
            self.resume(tx);
        }
    }

    fn detailed(&self) -> bool {
        !cfg!(target_os = "macos") || self.gpu
    }

    fn toggle_gpu(&mut self) {
        self.gpu = !self.gpu;
        if let Some(gate) = &self.gate {
            gate.set_enabled(self.detailed() && self.sampler.is_some());
        }
        // Don't mix intervals recorded with different instrumentation.
        if let Some(h) = self.history.borrow_mut().as_mut() {
            *h = History {
                paused: h.paused,
                ..Default::default()
            };
        }
        self.snapshot = Snapshot::default();
    }

    fn resume(&mut self, tx: &mut Tx) {
        if let Some(gate) = &self.gate {
            gate.set_enabled(self.detailed());
        }
        self.sampler = Some(sample_process());
        self.next = tx.clock() + REFRESH_SECONDS;
        tx.wake_at(self.next);
    }

    fn pause(&mut self, tx: &mut Tx) {
        let paused = self.sampler.take().is_some();
        if let Some(gate) = &self.gate {
            gate.set_enabled(false);
        }
        if let Some(h) = self.history.borrow_mut().as_mut() {
            h.pending = BetweenDraws::default();
            h.paused = paused;
            self.snapshot = Snapshot::new(h, Instant::now());
        }
        if !paused {
            self.resume(tx);
        }
    }

    pub(crate) fn poll(&mut self, now: f64, tx: &mut Tx) -> bool {
        let Some(sampler) = &self.sampler else {
            return false;
        };
        if now < self.next {
            return false;
        }
        for sample in sampler.readings.try_iter() {
            if self.process.len() == SECONDS {
                self.process.pop_front();
            }
            self.process.push_back(sample);
        }
        if let Some(h) = self.history.borrow().as_ref() {
            self.snapshot = Snapshot::new(h, Instant::now());
        }
        self.next = now + REFRESH_SECONDS;
        tx.wake_at(self.next);
        true
    }

    pub(crate) fn preview(&mut self) {
        let now = Instant::now();
        let mut h = History {
            paused: true,
            budget: Some(1000. / 120.),
            ..Default::default()
        };
        for i in 0..240 {
            let at = now - Duration::from_secs_f64((239 - i) as f64 / 120.);
            h.frames.push_back(Frame {
                seq: i,
                gpu_us: None,
                redraw: None,
                before: BetweenDraws::default(),
                at,
                started: at,
                target: Some(at),
                commits: i / 6,
                update: if i == 172 {
                    17.
                } else {
                    1. + (i * 13 % 31) as f64 / 10.
                },
                encode: 1.2,
            });
        }
        for i in 0..SECONDS {
            self.process.push_back(Process {
                cpu: Some(10. + (i * 7 % 13) as f64),
                rss: Some(315. + i as f64 * 0.7 + (i % 9) as f64),
            });
        }
        self.snapshot = Snapshot::new(&h, now);
        self.history.replace(Some(h));
    }
}

#[derive(Default)]
struct Snapshot {
    gpu_p95: Option<f64>,
    timed: usize,
    exceeds: usize,
    long_timed: usize,
    long_exceeds: usize,
    partial: usize,
    whole: std::collections::BTreeMap<&'static str, usize>,
    gpu_frames: usize,
    present_p95: Option<f64>,
    lag_p95: Option<f64>,
    fps: usize,
    paced: usize,
    long_gaps: usize,
    spaced_targets: usize,
    after_overrun: usize,
    reasons: [usize; 7],
    commits: u64,
    nodes: usize,
    gaps: [Option<f64>; 2],
    over_budget: usize,
    seconds: f64,
    count: usize,
    budget: Option<f64>,
    percentiles: [Option<f64>; 3],
    average: [Option<f64>; 2],
    spike: [Option<f64>; 2],
    bars: Vec<f64>,
}

fn p95_ms(samples: &mut [impl Ord + Copy + Into<f64>]) -> Option<f64> {
    let index = (95 * samples.len()).div_ceil(100).checked_sub(1)?;
    let (_, value, _) = samples.select_nth_unstable(index);
    Some((*value).into() / 1000.)
}

impl Snapshot {
    fn new(h: &History, now: Instant) -> Self {
        let n = h.frames.len();
        let mut out = Self {
            count: n,
            budget: h.budget,
            nodes: h.nodes,
            ..Default::default()
        };
        let Some(first) = h.frames.front() else {
            return out;
        };
        out.seconds = now.saturating_duration_since(first.at).as_secs_f64();
        let mut work = Vec::with_capacity(n);
        let mut gaps = Vec::with_capacity(n.min(120));
        let mut intervals = Vec::new();
        let mut lags = Vec::new();
        for &(at, seq, interval, lag) in h.presentations.iter().rev() {
            if now.saturating_duration_since(at) >= Duration::from_secs(1) {
                break;
            }
            intervals.extend(interval);
            lags.extend(lag);
            if let (Some(dt), Some(ms)) = (interval, h.budget)
                && f64::from(dt) > ms * 1500.
                && let Some(frame) = h.frames.iter().rev().find(|f| f.seq == seq)
                && let Some(exceeds) = frame.gpu_exceeds_lead()
            {
                out.long_timed += 1;
                out.long_exceeds += usize::from(exceeds);
            }
        }
        out.present_p95 = p95_ms(&mut intervals);
        out.lag_p95 = p95_ms(&mut lags);
        let mut previous: Option<&Frame> = None;
        let mut gpu_times = Vec::new();
        let mut peak = first;
        let mut update = 0.;
        let mut encode = 0.;
        for f in &h.frames {
            if now.saturating_duration_since(f.at) < Duration::from_secs(1) {
                out.fps += 1;
                gpu_times.extend(f.gpu_us);
                if let Some(exceeds) = f.gpu_exceeds_lead() {
                    out.timed += 1;
                    out.exceeds += usize::from(exceeds);
                }
                if let Some(redraw) = f.redraw {
                    out.gpu_frames += 1;
                    match redraw {
                        Redraw::Partial => out.partial += 1,
                        Redraw::Whole(reason) => *out.whole.entry(reason).or_default() += 1,
                    }
                }
                out.paced += usize::from(f.target.is_some());
                out.over_budget += usize::from(h.budget.is_some_and(|ms| f.work() > ms));
                if let Some(prev) = previous {
                    let gap = f
                        .started
                        .saturating_duration_since(prev.started)
                        .as_secs_f64()
                        * 1000.;
                    gaps.push(gap);
                    out.commits += f.commits.saturating_sub(prev.commits);
                    // Exclude transitions to/from unpaced draws. Targets are
                    // scheduled refreshes, not actual presentation times.
                    if let (Some(a), Some(b), Some(ms)) = (prev.target, f.target, h.budget)
                        && gap > 1.5 * ms
                    {
                        out.long_gaps += 1;
                        let r = f.before;
                        let reasons =
                            [r.stale, r.submit, r.target, r.drain, r.unchanged, r.skipped];
                        for (count, seen) in out.reasons.iter_mut().zip(reasons) {
                            *count += usize::from(seen);
                        }
                        out.reasons[6] += usize::from(!reasons.contains(&true));
                        out.spaced_targets += usize::from(
                            b.saturating_duration_since(a).as_secs_f64() * 1000. > 1.5 * ms,
                        );
                        out.after_overrun += usize::from(prev.work() > ms);
                    }
                }
                previous = Some(f);
            }
            update += f.update;
            encode += f.encode;
            if f.work() > peak.work() {
                peak = f;
            }
            work.push(f.work());
        }
        out.gpu_p95 = p95_ms(&mut gpu_times);
        out.average = [Some(update / n as f64), Some(encode / n as f64)];
        // Include idle gaps. A draw rate alone can't distinguish a short
        // burst at panel refresh from continuous but slow redraws.
        if !gaps.is_empty() {
            gaps.sort_unstable_by(f64::total_cmp);
            out.gaps = [50, 95].map(|p| Some(gaps[(p * gaps.len()).div_ceil(100) - 1]));
        }
        out.spike = [Some(peak.update), Some(peak.encode)];
        // Preserve single-frame spikes even when hundreds of frames share the plot.
        out.bars = work
            .chunks(n.div_ceil(64))
            .map(|chunk| chunk.iter().copied().fold(0., f64::max))
            .collect();
        work.sort_unstable_by(f64::total_cmp);
        out.percentiles = [50, 95, 99].map(|p| Some(work[(p * n).div_ceil(100) - 1]));
        out
    }
}

#[cfg(test)]
mod tests;

fn number(value: Option<f64>) -> String {
    value.map_or_else(|| "—".into(), |v| format!("{v:.1}"))
}

impl Monitor {
    fn summary(&self) -> String {
        let snap = &self.snapshot;
        let p = self.process.back().copied().unwrap_or_default();
        let [a, b, c] = snap.percentiles.map(number);
        let [u, e] = snap.average.map(number);
        let [su, se] = snap.spike.map(number);
        let [g50, g95] = snap.gaps.map(number);
        let [stale, submit, target, drain, unchanged, skipped, unknown] = snap.reasons;
        let display = if self.detailed() {
            let mut display = format!(
                "Events in those gaps (overlap possible): stale {stale}, submit gap {submit}, target gap {target}, drain {drain}, unchanged {unchanged}, skipped {skipped}, none recorded {unknown}\nGPU (last second): {}/{} partial redraws · presentation gap p95 {} ms · target lag p95 {} ms\nGPU work p95 {} ms · longer than time from encode to target: {}/{} timed draws · {}/{} timed long presentation gaps",
                snap.partial,
                snap.gpu_frames,
                number(snap.present_p95),
                number(snap.lag_p95),
                number(snap.gpu_p95),
                snap.exceeds,
                snap.timed,
                snap.long_exceeds,
                snap.long_timed
            );
            if !snap.whole.is_empty() {
                display.push_str("\nFull redraws (last second): ");
                display.push_str(
                    &snap
                        .whole
                        .iter()
                        .map(|(reason, count)| format!("{reason}: {count}"))
                        .collect::<Vec<_>>()
                        .join(", "),
                );
            }
            display
        } else {
            "GPU and pacing events: off".into()
        };
        let over = snap
            .budget
            .map_or_else(|| "—".into(), |_| snap.over_budget.to_string());
        format!(
            "Caelum · {} drawn frames over {:.2} s · {} FPS (last second)\nLast second: frame start gaps (ms) p50 {g50}, p95 {g95} · {} display-link targets · {over} over CPU budget · {} commits between draws · {} layout nodes\nPaced gaps >1.5 refreshes (last second): {} · {} with spaced targets · {} after CPU overrun\n{display}\nCPU frame work (ms): p50 {a}, p95 {b}, p99 {c}, budget {}\nUpdate / encode (ms): mean {u} / {e}, worst frame {su} / {se}\nProcess CPU {}% (100% per core), RSS {} MiB",
            snap.count,
            snap.seconds,
            snap.fps,
            snap.paced,
            snap.commits,
            snap.nodes,
            snap.long_gaps,
            snap.spaced_targets,
            snap.after_overrun,
            number(snap.budget),
            number(p.cpu),
            number(p.rss)
        )
    }
}

fn plot(values: &[f64], budget: Option<f64>, height: f32, k: &Kit) -> El {
    let max = values
        .iter()
        .copied()
        .fold(budget.unwrap_or(0.) * 1.2, f64::max);
    let scale = |v: f64| height * (v / max.max(0.1)) as f32;
    let width = values.len().max(12) as f32 * 4.;
    let mut shape = rune::Shape::new().view_box(width, height);
    for (i, &v) in values.iter().rev().enumerate() {
        let ink = if budget.is_some_and(|b| v > b) {
            k.c.warning.fg
        } else {
            k.c.text_accent
        };
        let x = width - (i + 1) as f32 * 4.;
        let top = height - scale(v).max(1.);
        shape = shape.fill(
            [[x, top], [x + 3., top], [x + 3., height], [x, height]],
            k.alpha(ink, 0.8),
        );
    }
    if let Some(b) = budget {
        let y = height - scale(b);
        shape = shape.fill(
            [[0., y], [width, y], [width, y + 1.], [0., y + 1.]],
            k.c.text_muted,
        );
    }
    rune::canvas(shape).w_full().h(height).a11y_hidden()
}

pub(crate) fn view(s: &Workspace, k: &Kit, width: f32, prefs: &MonitorPreferences) -> Option<El> {
    let m = &s.performance;
    let paused = m.history.borrow().as_ref()?.paused;
    let snap = &m.snapshot;
    let process = m.process.back().copied().unwrap_or_default();
    let compact = width < 1230.;
    let [p50, p95, p99] = snap.percentiles.map(number);
    let label = |value: String| ui::metadata(value, k).color(k.c.text_base);
    let frame = col()
        .w(0.)
        .grow(1.)
        .gap(4.)
        .child(
            label(
                if width < 945. && !prefs.hidden_sections.contains("Resources") {
                    format!("{} FPS · p99 {p99} ms", snap.fps)
                } else {
                    format!("{} FPS   p50 {p50}   p95 {p95}   p99 {p99} ms", snap.fps)
                },
            )
            .truncate(),
        )
        .child(plot(
            &snap.bars,
            snap.budget,
            if compact { 20. } else { 42. },
            k,
        ))
        .children((!compact).then(|| {
            ui::metadata(
                format!(
                    "CPU frame work · {} ms budget · {} ms peak",
                    number(snap.budget),
                    number(snap.bars.iter().copied().reduce(f64::max))
                ),
                k,
            )
        }));
    let stages = || {
        let mut panel = col()
            .w(248.)
            .gap(5.)
            .child(ui::metadata("Stages (ms)      Mean     Spike", k));
        for (i, name) in ["Update", "Encode"].iter().enumerate() {
            let ratio = snap.spike[i].unwrap_or_default()
                / snap.spike.iter().flatten().sum::<f64>().max(0.01);
            panel = panel.child(
                row()
                    .items_center()
                    .gap(8.)
                    .child(label(name.to_string()).w(54.))
                    .child(
                        el().w(54.)
                            .h(4.)
                            .fill(ui::tonal_fill(k))
                            .child(el().w(54. * ratio as f32).h(4.).fill(k.c.text_accent)),
                    )
                    .child(label(format!(
                        "{:>6}  {:>7}",
                        number(snap.average[i]),
                        number(snap.spike[i])
                    ))),
            );
        }
        panel
    };
    let resource = |title, values: Vec<f64>, width, caption: &str| {
        col()
            .w(width)
            .gap(4.)
            .child(label(title))
            .child(plot(&values, None, if compact { 20. } else { 42. }, k))
            .children((!compact).then(|| ui::metadata(caption, k)))
    };
    let mut memory: Vec<_> = m.process.iter().filter_map(|p| p.rss).collect();
    let floor = memory.iter().copied().reduce(f64::min);
    for value in &mut memory {
        *value -= floor.unwrap_or_default();
    }
    let resources = row()
        .gap(12.)
        .child(resource(
            format!("CPU {}%", number(process.cpu)),
            m.process.iter().filter_map(|p| p.cpu).collect(),
            90.,
            "100% / core",
        ))
        .child(resource(
            format!("RSS {} MiB", number(process.rss)),
            memory,
            136.,
            &format!("Min {} MiB", number(floor)),
        ));
    let (toggle, label) = if paused {
        (&RESUME, "Resume performance monitor")
    } else {
        (&PAUSE, "Pause performance monitor")
    };
    let controls = row()
        .items_center()
        .gap(4.)
        .children(cfg!(target_os = "macos").then(|| {
            rune_kit::Checkbox::new(m.gpu)
                .on_toggle(|s: &mut Workspace| s.performance.toggle_gpu())
                .build(k)
                .label("GPU timing and pacing events")
                .gap(6.)
                .pr(10.)
                .child(ui::metadata("GPU", k))
                .key("perf-gpu")
        }))
        .child(
            quiet_button(toggle, label)
                .on_press(|s: &mut Workspace, tx: &mut Tx| s.performance.pause(tx))
                .build(k)
                .key("perf-pause"),
        )
        .child(
            quiet_button(&ui::REFRESH, "Reset performance monitor")
                .help("Reset samples")
                .on_press(move |s: &mut Workspace, tx: &mut rune::Tx| {
                    s.performance.close();
                    if paused {
                        s.performance.history.replace(Some(History {
                            paused,
                            ..Default::default()
                        }));
                    } else {
                        s.performance.toggle(tx);
                    }
                })
                .build(k)
                .key("perf-reset"),
        )
        .child(
            copy_feedback::button(s, "perf-copy", "Copy performance snapshot")
                .on_press(|s: &mut Workspace, tx: &mut rune::Tx| {
                    copy_feedback::text(s, tx, "perf-copy", s.performance.summary())
                })
                .build(k)
                .key("perf-copy"),
        )
        .child(el().w(1.).h(16.).fill(k.c.border_weak))
        .child(
            quiet_button(&glyphs::CLOSE, "Close performance monitor")
                .help("Close monitor")
                .on_press(|s: &mut Workspace, tx: &mut Tx| crate::monitor::toggle(s, None, tx))
                .build(k)
                .key("perf-close"),
        );
    Some(
        col()
            .key("performance-monitor")
            .w_full()
            .fill(k.c.bg_deep)
            .child(ui::divider(k))
            .child(
                row()
                    .w_full()
                    .items_center()
                    .padding(12.)
                    .gap(if width < 945. { 8. } else { 16. })
                    .child(crate::context::monitor::trigger(s, k))
                    .child(frame)
                    .children((!compact && !prefs.hidden_sections.contains("Stages")).then(stages))
                    .children(
                        (width >= 770. && !prefs.hidden_sections.contains("Resources"))
                            .then_some(resources),
                    )
                    .child(controls),
            ),
    )
}
