//! `HORIZON_PROFILE=1`: what this machine's frames cost, every few seconds.
//!
//! One line for the frame budget (average FPS, 1% and 0.1% lows, the frame
//! time percentiles, GPU time when the device can timestamp, the process's
//! CPU time as a share of its cores) and one for what the frames did (draw
//! calls, triangles, vertices, bytes uploaded, allocations, resident memory
//! and the slowest phases by name). The phases are the spans and laps that
//! already time a frame for `HORIZON_SPIKES` and `HORIZON_TRACE`, summed per
//! frame: `tick`, `prepare`, `pr_*` (the frame built before the renderer),
//! `r_*` (the renderer's own steps), `encode`, `submit`.
//!
//! Off, a call costs one relaxed load: `spans::guard`, `spans::laps` and the
//! renderer's frame ask [`on`] and nothing else happens. On, a report costs a
//! few allocations every `HORIZON_PROFILE_SECS` seconds (2 by default); the
//! per-frame work is a `Vec` push and a counter add.
//!
//! `HORIZON_PROFILE_SECS` sets the interval (0.5 to 60 seconds).
use std::{
    cell::RefCell,
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicU8, Ordering},
    },
    time::{Duration, Instant},
};

/// 0: not asked yet, 1: on, 2: off.
static STATE: AtomicU8 = AtomicU8::new(0);
static SETTINGS: OnceLock<Settings> = OnceLock::new();
/// The interval's state, touched on interval boundaries and once per frame.
static SAMPLER: Mutex<Option<Sampler>> = Mutex::new(None);

struct Settings {
    interval: Duration,
}

/// The default interval: long enough to average a few hundred frames, short
/// enough that a profile of a short flight still says something.
const DEFAULT_SECS: f32 = 2.0;
const MIN_SECS: f32 = 0.5;
const MAX_SECS: f32 = 60.0;

impl Settings {
    /// The settings `HORIZON_PROFILE` asks for, if it does.
    fn from_env(value: Option<&str>) -> Option<Self> {
        let value = value?.trim().to_ascii_lowercase();
        if !matches!(value.as_str(), "1" | "on" | "yes" | "true") {
            return None;
        }
        let secs = std::env::var("HORIZON_PROFILE_SECS")
            .ok()
            .and_then(|s| parse_secs(&s))
            .unwrap_or(DEFAULT_SECS);
        Some(Self {
            interval: Duration::from_secs_f32(secs),
        })
    }
}

/// The interval an environment value asks for, clamped: `"0.5"`, `" 30 "`.
fn parse_secs(value: &str) -> Option<f32> {
    value
        .trim()
        .parse::<f32>()
        .ok()
        .filter(|s| s.is_finite())
        .map(|s| s.clamp(MIN_SECS, MAX_SECS))
}

/// Whether the profiler is on. The first call reads the environment.
#[inline]
pub fn on() -> bool {
    match STATE.load(Ordering::Relaxed) {
        1 => true,
        2 => false,
        _ => init(),
    }
}

/// Reads `HORIZON_PROFILE` once; `true` when the profile is on. Called first
/// thing by [`on`], and by the game at startup so the environment is read on
/// the main thread.
pub fn init() -> bool {
    // Two threads may race here on the first frame; both read the same
    // environment and store the same answer.
    if let Some(settings) = Settings::from_env(std::env::var("HORIZON_PROFILE").ok().as_deref()) {
        SETTINGS.get_or_init(|| settings);
        // The allocator's counters are the frame's allocation count.
        horizon_threads::count_alloc::set_counting(true);
        STATE.store(1, Ordering::Relaxed);
        true
    } else {
        STATE.store(2, Ordering::Relaxed);
        false
    }
}

/// The interval between reports.
fn interval() -> Duration {
    SETTINGS
        .get()
        .map_or(Duration::from_secs_f32(DEFAULT_SECS), |s| s.interval)
}

thread_local! {
    /// This thread's phases since the render thread last took them, summed by
    /// name: a small fixed list, so a worker that times spans all run long
    /// cannot grow it.
    static PHASES: RefCell<Vec<(&'static str, f64, u32)>> = const { RefCell::new(Vec::new()) };
}

/// The most phase names one thread keeps; past it a new name is dropped.
const PHASES_MAX: usize = 96;

/// Adds `ms` to this thread's time in the phase `name`. Off, one relaxed load.
#[inline]
pub fn note(name: &'static str, ms: f32) {
    if !on() {
        return;
    }
    add(name, f64::from(ms));
}

/// A phase that ends where it is dropped, for a step that has several ways
/// out: `let _input = profile::timer("input");`. Off, it reads no clock.
#[must_use = "the phase ends when this is dropped"]
pub struct Timer {
    name: &'static str,
    started: Option<Instant>,
}

/// Starts a phase named `name` (see [`Timer`]).
#[inline]
pub fn timer(name: &'static str) -> Timer {
    Timer {
        name,
        started: on().then(Instant::now),
    }
}

impl Drop for Timer {
    #[inline]
    fn drop(&mut self) {
        if let Some(started) = self.started {
            add(self.name, started.elapsed().as_secs_f64() * 1000.0);
        }
    }
}

fn add(name: &'static str, ms: f64) {
    PHASES.with(|phases| {
        let mut phases = phases.borrow_mut();
        if let Some(entry) = phases.iter_mut().find(|(n, _, _)| *n == name) {
            entry.1 += ms;
            entry.2 += 1;
            return;
        }
        if phases.len() < PHASES_MAX {
            phases.push((name, ms, 1));
        }
    });
}

/// Takes this thread's phases, clearing them.
fn take_phases() -> Vec<(&'static str, f64, u32)> {
    PHASES.with(|phases| std::mem::take(&mut *phases.borrow_mut()))
}

/// What one drawn frame cost and did. Times in milliseconds; `gpu` when the
/// device can timestamp a frame.
#[derive(Clone, Copy, Debug, Default)]
pub struct Frame {
    /// The renderer's work from the frame's first step to its submit: command
    /// encoding, not the wait for the GPU (that is the next frame's interval).
    pub cpu_ms: f32,
    pub gpu_ms: Option<f32>,
    /// The frame's terrain section draws: one call each on a device without
    /// multi-draw, the runs of a page where it has it.
    pub draw_calls: u32,
    /// The terrain section draws themselves (before `draw_calls` groups them).
    pub draws: u32,
    pub triangles: u64,
    /// Vertices the index buffer names (one a triangle corner), not distinct ones.
    pub vertices: u64,
    /// Bytes written into GPU buffers and textures for this frame.
    pub bytes: u64,
    /// Heap allocations made while the frame ran.
    pub allocations: u64,
}

fn sampler() -> std::sync::MutexGuard<'static, Option<Sampler>> {
    SAMPLER
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// One frame drawn: its interval and what it did. Call once per frame that
/// reached the screen, on the render thread.
pub fn frame(frame: Frame) {
    if !on() {
        return;
    }
    let now = Instant::now();
    let mut guard = sampler();
    let sampler = guard.get_or_insert_with(Sampler::new);
    sampler.push(now, frame);
    if now.duration_since(sampler.since) >= interval() && sampler.frames.len() >= 2 {
        let report = sampler.report();
        for line in report {
            log::info!("{line}");
        }
        *sampler = Sampler::new();
    }
}

/// A gap at least this long is not a frame, whatever the frame times are: the
/// report was held (a load, a menu, a hidden window). Below it, a gap is only
/// a stall if it is far longer than this window's frames (see
/// `Sampler::is_stall`), so a 3 fps machine still reports and a 300 ms hitch
/// on a 50 fps one is counted, not hidden.
const GAP_MS: f32 = 1_000.0;
/// How many times the window's median frame a gap must exceed to be a stall.
const STALL_FACTOR: f32 = 8.0;

/// The frames of one interval and their counters.
struct Sampler {
    since: Instant,
    last: Option<Instant>,
    frames: Vec<f32>,
    cpu: Vec<f32>,
    gpu: Vec<f32>,
    draws: u64,
    draw_calls: u64,
    triangles: u64,
    vertices: u64,
    bytes: u64,
    allocations: u64,
    /// Process CPU seconds at `since`, for the cores in use.
    cpu_seconds: Option<f64>,
    /// The process's allocations when the interval started.
    allocated: u64,
    /// The window's phases, summed by name from each frame's own.
    phases: Vec<(&'static str, f64)>,
}

impl Sampler {
    fn new() -> Self {
        Self::new_at(Instant::now())
    }

    fn new_at(now: Instant) -> Self {
        Self {
            since: now,
            last: None,
            frames: Vec::with_capacity(512),
            cpu: Vec::with_capacity(512),
            gpu: Vec::with_capacity(512),
            draws: 0,
            draw_calls: 0,
            triangles: 0,
            vertices: 0,
            bytes: 0,
            allocations: 0,
            cpu_seconds: horizon_threads::process_time::cpu_seconds(),
            allocated: horizon_threads::count_alloc::allocations(),
            phases: Vec::new(),
        }
    }

    /// Whether a gap between frames is the report being held rather than a
    /// frame. A slow machine's frames are long, so duration alone cannot tell
    /// a hitch from a load: only a gap far longer than this window's own median
    /// frame is one. Logged, so a dropped stretch is never silent.
    fn is_stall(&self, gap_ms: f32) -> bool {
        if gap_ms < GAP_MS {
            return false;
        }
        if self.frames.len() < 8 {
            return true;
        }
        let mut sorted = self.frames.clone();
        sorted.sort_by(f32::total_cmp);
        let median = sorted[sorted.len() / 2];
        gap_ms > (median * STALL_FACTOR).max(GAP_MS)
    }

    /// A frame of the report's window. The frame before it may be one that
    /// was not reported (a title frame, a load): then its interval, its phases
    /// and its counters are not this window's, and the window starts here.
    fn push(&mut self, now: Instant, frame: Frame) {
        let gap = self
            .last
            .map(|last| now.duration_since(last).as_secs_f32() * 1000.0);
        if let Some(ms) = gap.filter(|&ms| self.is_stall(ms)) {
            log::info!(
                "Horizon profile: window restarted after {ms:.0} ms ({} frames so far)",
                self.frames.len()
            );
            *self = Self::new_at(now);
        }
        // The phases this thread recorded since the frame before, which the
        // next window is not theirs if this frame starts one.
        let phases = take_phases();
        let contiguous = self.last.is_some();
        self.last = Some(now);
        if !contiguous {
            return;
        }
        self.frames.push(gap.unwrap_or(0.0));
        self.cpu.push(frame.cpu_ms);
        if let Some(gpu) = frame.gpu_ms {
            self.gpu.push(gpu);
        }
        for (name, ms, _) in phases {
            match self.phases.iter_mut().find(|(n, _)| *n == name) {
                Some((_, sum)) => *sum += ms,
                None => self.phases.push((name, ms)),
            }
        }
        self.draws += u64::from(frame.draws);
        self.draw_calls += u64::from(frame.draw_calls);
        self.triangles += frame.triangles;
        self.vertices += frame.vertices;
        self.bytes += frame.bytes;
        self.allocations += frame.allocations;
    }

    /// The interval's lines, or none for a stretch that drew no full frame.
    fn report(&mut self) -> Vec<String> {
        let frames = std::mem::take(&mut self.frames);
        let cpu = std::mem::take(&mut self.cpu);
        let gpu = std::mem::take(&mut self.gpu);
        let phases = std::mem::take(&mut self.phases);
        let mut lines = Vec::with_capacity(3);
        let Some(figures) = horizon_bench::Frames::of("profile", 0, &frames, &cpu, &gpu) else {
            return lines;
        };
        let n = figures.frames as f64;
        let cpu_ms: f64 = cpu.iter().map(|&ms| f64::from(ms)).sum::<f64>() / n;
        let mut line = format!(
            "Horizon profile: {} fps avg, 1% low {}, 0.1% low {} | frame p50 {} ms, p95 {}, p99 {}, max {} ({} frames) | cpu {:.1} ms",
            figures.avg_fps,
            figures.low_1pct_fps,
            figures.low_01pct_fps,
            figures.p50_ms,
            figures.p95_ms,
            figures.p99_ms,
            figures.max_ms,
            figures.frames,
            cpu_ms,
        );
        if let Some(gpu) = figures.gpu_p50_ms {
            line.push_str(&format!(" | gpu {gpu} ms"));
        } else {
            // No timestamps on this device: what the frame waited (vsync, the
            // GPU finishing the one before) is the mean interval not spent
            // encoding. Both means, so the figure compares like with like.
            let mean_frame = 1000.0 / figures.avg_fps;
            line.push_str(&format!(" | wait {:.1} ms", (mean_frame - cpu_ms).max(0.0)));
        }
        line.push_str(&format!(" | {}", self.cpu_share(figures.seconds)));
        lines.push(line);

        // What the frames drew, per frame.
        let per = |total: u64| total as f64 / n;
        let mut line = format!(
            "Horizon profile: {:.0} terrain draws ({:.0} calls), {:.2}M triangles, {:.0}k indices | uploads {:.0} KiB/frame | allocations {:.0}/frame (+{}) | RSS {}",
            per(self.draws),
            per(self.draw_calls),
            per(self.triangles) / 1e6,
            per(self.vertices) / 1e3,
            per(self.bytes) / 1024.0,
            per(self.allocations),
            horizon_threads::count_alloc::allocations().saturating_sub(self.allocated),
            horizon_threads::process_memory::resident_bytes()
                .map_or("unknown".to_owned(), |b| format!("{} MiB", b >> 20)),
        );
        line.push_str(" | cpu of a frame (nested): ");
        let mut phases: Vec<(&'static str, f64)> =
            phases.iter().map(|&(name, ms)| (name, ms / n)).collect();
        phases.sort_by(|a, b| b.1.total_cmp(&a.1));
        let top: Vec<String> = phases
            .iter()
            .filter(|(_, ms)| *ms >= 0.05)
            .take(12)
            .map(|(name, ms)| format!("{name} {ms:.1}"))
            .collect();
        line.push_str(&top.join(", "));
        lines.push(line);
        lines
    }

    /// The process's CPU use over the interval, as cores of the machine.
    fn cpu_share(&self, seconds: f64) -> String {
        let now_seconds = horizon_threads::process_time::cpu_seconds();
        let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
        match (self.cpu_seconds, now_seconds) {
            (Some(before), Some(after)) if seconds > 0.0 => {
                format!("cpu {:.2} of {} cores", (after - before) / seconds, cores)
            }
            _ => format!("cpu of {cores} cores unknown"),
        }
    }
}

/// The allocator's tally, for a frame that counts its own allocations between
/// two calls.
pub fn allocations() -> u64 {
    horizon_threads::count_alloc::allocations()
}

/// Bytes a frame's uploads wrote, as a delta of the renderer's own tally.
#[derive(Clone, Copy, Debug, Default)]
pub struct Uploaded(pub u64);

impl Uploaded {
    /// The bytes since `self`, and this frame's tally.
    pub fn take(&mut self, total: u64) -> u64 {
        let bytes = total.saturating_sub(self.0);
        self.0 = total;
        bytes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The environment gate: only 1/on/yes/true turn it on.
    #[test]
    fn only_truthy_values_turn_the_profile_on() {
        assert!(Settings::from_env(Some("1")).is_some());
        assert!(Settings::from_env(Some(" ON ")).is_some());
        assert!(Settings::from_env(Some("yes")).is_some());
        assert!(Settings::from_env(Some("true")).is_some());
        for off in [None, Some("0"), Some(""), Some("off"), Some("2"), Some("x")] {
            assert!(Settings::from_env(off).is_none(), "{off:?}");
        }
    }

    /// The interval is clamped, and a value that is not a number keeps the
    /// default.
    #[test]
    fn the_interval_is_clamped() {
        assert_eq!(parse_secs("2"), Some(2.0));
        assert_eq!(parse_secs(" 0.25 "), Some(MIN_SECS));
        assert_eq!(parse_secs("600"), Some(MAX_SECS));
        assert_eq!(parse_secs("nan"), None);
        assert_eq!(parse_secs("soon"), None);
    }

    /// The report's figures are the benchmark format's own: 99 fast frames and
    /// one 100 ms frame put the 1% low at that frame and the average near 50.
    #[test]
    fn the_report_uses_the_benchmark_figures() {
        let mut frames = vec![20.0f32; 99];
        frames.push(100.0);
        let figures = horizon_bench::Frames::of("profile", 0, &frames, &frames, &[]).unwrap();
        assert_eq!(figures.frames, 100);
        // The slowest 1% is the 100 ms frame: 10 fps.
        assert_eq!(figures.low_1pct_fps, 10.0);
        assert!(figures.avg_fps > 45.0 && figures.avg_fps < 50.0);
        assert_eq!(figures.p50_ms, 20.0);
    }

    /// A thread's phases are summed by name and taken once.
    #[test]
    fn phases_are_summed_by_name() {
        add("tick", 1.5);
        add("tick", 2.0);
        add("encode", 0.5);
        let phases = take_phases();
        let tick = phases.iter().find(|(n, _, _)| *n == "tick").unwrap();
        assert_eq!((tick.1, tick.2), (3.5, 2));
        let encode = phases.iter().find(|(n, _, _)| *n == "encode").unwrap();
        assert_eq!((encode.1, encode.2), (0.5, 1));
        assert!(take_phases().is_empty());
    }

    /// The frame that opens a window keeps neither the phases before it (a
    /// load's, not a frame's) nor an interval; the frames after it keep both.
    #[test]
    fn a_window_drops_the_phases_before_its_first_frame() {
        let t0 = Instant::now();
        let mut sampler = Sampler::new_at(t0);
        add("prepare", 40_000.0);
        sampler.push(t0 + Duration::from_millis(10), Frame::default());
        assert!(sampler.frames.is_empty(), "no interval before it");
        assert!(sampler.cpu.is_empty(), "the cpu list lines up with frames");
        assert!(sampler.phases.is_empty(), "a load's phase is not a frame's");
        add("encode", 2.0);
        sampler.push(t0 + Duration::from_millis(30), Frame::default());
        assert_eq!(sampler.frames, [20.0]);
        assert_eq!(sampler.cpu, [0.0]);
        assert_eq!(sampler.phases, [("encode", 2.0)]);
    }

    /// The rule has to hold at both ends: a machine below 4 fps still
    /// reports (its 333 ms frames are frames, not loads), and a 300 ms hitch
    /// on a 50 fps one is counted, since it is what the player feels.
    #[test]
    fn slow_frames_are_frames_but_a_load_is_not() {
        let t0 = Instant::now();
        let mut slow = Sampler::new_at(t0);
        for i in 0..12 {
            slow.push(t0 + Duration::from_millis(333 * (i + 1)), Frame::default());
        }
        assert_eq!(slow.frames.len(), 11, "3 fps still has frame times");
        assert!(slow.is_stall(333.0) == false);
        let mut fast = Sampler::new_at(t0);
        for i in 0..10 {
            fast.push(t0 + Duration::from_millis(20 * (i + 1)), Frame::default());
        }
        fast.push(t0 + Duration::from_millis(200 + 300), Frame::default());
        assert_eq!(fast.frames.last(), Some(&300.0), "a hitch is a frame");
        assert!(!fast.is_stall(300.0));
        assert!(fast.is_stall(5_000.0), "a load is not");
    }

    /// A report held for longer than a frame (a menu, a load) does not become
    /// a 5 s frame: the window starts over at the frame that ends it.
    #[test]
    fn a_stall_starts_the_window_over() {
        let t0 = Instant::now();
        let mut sampler = Sampler::new_at(t0);
        sampler.push(t0, Frame::default());
        sampler.push(t0 + Duration::from_millis(20), Frame::default());
        assert_eq!(sampler.frames, [20.0]);
        let after = t0 + Duration::from_millis(5_020);
        sampler.push(after, Frame::default());
        assert!(sampler.frames.is_empty(), "a stall is not a frame time");
        assert_eq!(sampler.since, after, "the window starts at the stall's end");
    }

    /// Bytes between two tallies, never negative.
    #[test]
    fn uploaded_bytes_are_a_delta() {
        let mut uploaded = Uploaded(100);
        assert_eq!(uploaded.take(160), 60);
        assert_eq!(uploaded.take(160), 0);
        assert_eq!(uploaded.take(90), 0, "a counter that wrapped is no bytes");
    }
}
