//! `horizon-client --benchmark SCENARIO`: the run `tools/perf_bench.py` drives from outside, driven
//! from inside, so anyone can measure their machine with nothing but the game. A thread sends the
//! same control commands `horizon-ctl` would, through the game's own command queue, and writes a
//! report (docs/benchmark-report.md) to `benchmarks/` in the game folder.
//!
//! The scenes, the world (seed 1234, creative) and every step and figure match `tools/perf_bench.py`,
//! so reports from the two can be compared.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Sender};
use std::thread;
use std::time::{Duration, Instant};

use horizon_bench::{App, Frames, Kind, Report};
use serde_json::Value;

use crate::control::Request;

pub const SEED: i64 = 1234;
/// The world the benchmark creates under `saves/`, replaced on every run.
pub const WORLD: &str = "horizon-benchmark";
/// Written into the world so a later run only ever replaces its own world.
const MARKER: &str = "horizon-benchmark.txt";

/// A flight over the benchmark world (`tools/graphics_bench.py`'s paths), and
/// how far the camera turns over it.
#[derive(Clone, Copy, Debug)]
pub struct Scene {
    pub name: &'static str,
    pub from: [f64; 3],
    pub to: [f64; 3],
    pub pitch: f64,
    /// Degrees the camera turns over the flight, added to the direction it
    /// flies: 0 faces the way it goes, 360 sweeps the whole horizon once.
    pub turn: f64,
}
pub const SCENES: [Scene; 5] = [
    Scene {
        name: "village",
        from: [-960.0, 125.0, 80.0],
        to: [-960.0, 125.0, 272.0],
        pitch: 35.0,
        turn: 0.0,
    },
    Scene {
        name: "forest",
        from: [-1100.0, 120.0, -560.0],
        to: [-1100.0, 120.0, -368.0],
        pitch: 25.0,
        turn: 0.0,
    },
    Scene {
        name: "ocean",
        from: [-300.0, 85.0, -420.0],
        to: [-300.0, 85.0, -228.0],
        pitch: 10.0,
        turn: 0.0,
    },
    Scene {
        name: "mountain",
        from: [560.0, 260.0, 860.0],
        to: [752.0, 260.0, 860.0],
        pitch: 30.0,
        turn: 0.0,
    },
    // The same village path with the camera sweeping six times around while it
    // flies: a fast turn, the case a held direction never reaches.
    Scene {
        name: "turn",
        from: [-960.0, 125.0, 80.0],
        to: [-960.0, 125.0, 272.0],
        pitch: 25.0,
        turn: 2_160.0,
    },
];
const FLIGHT_SECONDS: f64 = 12.0;
const SETTLE: Duration = Duration::from_secs(2);
const LOAD_LIMIT: Duration = Duration::from_secs(600);

/// `standard` flies every scene; a scene's name flies only that one.
pub fn scenes(scenario: &str) -> Option<Vec<Scene>> {
    match scenario {
        "standard" => Some(SCENES.to_vec()),
        name => SCENES.iter().find(|s| s.name == name).map(|s| vec![*s]),
    }
}

/// Whether `HORIZON_BENCH` asks for the benchmark: `1`, `on`, `yes` or `true`
/// (any case, spaces around it).
pub fn requested(value: Option<&str>) -> bool {
    value.is_some_and(|v| {
        matches!(
            v.trim().to_ascii_lowercase().as_str(),
            "1" | "on" | "yes" | "true"
        )
    })
}

/// `HORIZON_BENCH_DISTANCES`, the render distances to fly each scene at
/// (`"4,8,12"`). `HORIZON_BENCH=1` alone is the fixed protocol, at the three
/// distances the performance work is judged at; `--benchmark` alone keeps the
/// distance the game was started with, once.
fn distances() -> Vec<Option<u32>> {
    let value = std::env::var("HORIZON_BENCH_DISTANCES").ok();
    if value.is_some() {
        return parse_distances(value.as_deref());
    }
    if requested(std::env::var("HORIZON_BENCH").ok().as_deref()) {
        return vec![Some(4), Some(8), Some(12)];
    }
    parse_distances(None)
}

/// `HORIZON_BENCH=1`'s flights are a minute each (`HORIZON_BENCH_SECONDS`
/// changes that); `--benchmark`'s stay the 12 seconds `tools/perf_bench.py`
/// flies, so its reports can be compared with that tool's.
const BENCH_SECONDS: f64 = 60.0;
fn flight_seconds() -> f64 {
    let value = std::env::var("HORIZON_BENCH_SECONDS").ok();
    parse_seconds(value.as_deref()).unwrap_or_else(|| {
        if requested(std::env::var("HORIZON_BENCH").ok().as_deref()) {
            BENCH_SECONDS
        } else {
            FLIGHT_SECONDS
        }
    })
}

/// A flight length a variable asks for: seconds from 1 to 300, half the
/// reply timeout, so a slow load of a long flight still answers.
fn parse_seconds(value: Option<&str>) -> Option<f64> {
    value
        .and_then(|s| s.trim().parse::<f64>().ok())
        .filter(|s| (1.0..=300.0).contains(s))
}

fn parse_distances(value: Option<&str>) -> Vec<Option<u32>> {
    let mut wanted: Vec<Option<u32>> = value
        .into_iter()
        .flat_map(|v| v.split(','))
        .filter_map(|d| d.trim().parse::<u32>().ok())
        .filter(|d| (2..=horizon_client::options_file::MAX_RENDER_DISTANCE as u32).contains(d))
        .map(Some)
        .collect();
    if wanted.is_empty() {
        wanted.push(None);
    }
    wanted
}

/// A scene's frame times, for the CSV beside the report.
struct SceneFrames {
    phase: String,
    frame_ms: Vec<f32>,
    cpu_ms: Vec<f32>,
    gpu_ms: Vec<f32>,
}

/// One row a scene (and the two startup moments) of the figures a release
/// note quotes: the averages, the lows, the percentiles, the draw calls and
/// the load time, in one small file to compare runs with.
fn write_summary(
    report: &Path,
    figures: &[Frames],
    title_ms: f64,
    world_ms: f64,
    draws: &[(String, u64, u64)],
    loads: &[(String, f64)],
) -> std::io::Result<PathBuf> {
    let name = report.file_stem().map_or_else(
        || "horizon-benchmark".to_owned(),
        |s| s.to_string_lossy().into_owned(),
    );
    let path = report.with_file_name(format!("{name}-summary.csv"));
    let mut text = String::from(
        "scene,frames,avg_fps,low_1pct_fps,low_01pct_fps,p50_ms,p95_ms,p99_ms,max_ms,draw_calls,sections,load_ms\n",
    );
    for (i, scene) in figures.iter().enumerate() {
        let (calls, sections) = draws.get(i).map_or((0, 0), |d| (d.1, d.2));
        let load = loads.get(i).map_or(0.0, |l| l.1);
        text.push_str(&format!(
            "{},{},{},{},{},{},{},{},{},{},{},{load}\n",
            scene.phase,
            scene.frames,
            scene.avg_fps,
            scene.low_1pct_fps,
            scene.low_01pct_fps,
            scene.p50_ms,
            scene.p95_ms,
            scene.p99_ms,
            scene.max_ms,
            calls,
            sections,
        ));
    }
    text.push_str(&format!("startup.title,,,,,,,,,,,{title_ms}\n"));
    text.push_str(&format!("startup.world,,,,,,,,,,,{world_ms}\n"));
    std::fs::write(&path, text)?;
    Ok(path)
}

/// Writes the frame times of every scene beside the report: one row a frame,
/// so a run can be plotted or compared without the game.
fn write_frames(report: &Path, scenes: &[SceneFrames]) -> std::io::Result<PathBuf> {
    let name = report.file_stem().map_or_else(
        || "horizon-benchmark".to_owned(),
        |s| s.to_string_lossy().into_owned(),
    );
    let path = report.with_file_name(format!("{name}-frames.csv"));
    let mut text = String::from("scene,frame,frame_ms,cpu_ms,gpu_ms\n");
    for scene in scenes {
        for (i, frame) in scene.frame_ms.iter().enumerate() {
            let cpu = scene.cpu_ms.get(i).copied().unwrap_or(f32::NAN);
            let gpu = scene.gpu_ms.get(i).copied().unwrap_or(f32::NAN);
            text.push_str(&format!("{},{i},{frame},{cpu},{gpu}\n", scene.phase));
        }
    }
    std::fs::write(&path, text)?;
    Ok(path)
}

/// The figures the release notes quote, on the console as well as in the
/// report: one line a scene, then the start and the draw counts.
fn print_summary(
    report: &Report,
    title_ms: f64,
    world_ms: f64,
    draws: &[(String, u64, u64)],
    path: &Path,
    frames_path: Option<&Path>,
    summary_path: Option<&Path>,
) {
    for scene in &report.frames {
        println!(
            "Horizon benchmark: {} {} fps avg, 1% low {}, 0.1% low {}, p50 {} ms, p99 {} ms, max {} ms ({} frames)",
            scene.phase,
            scene.avg_fps,
            scene.low_1pct_fps,
            scene.low_01pct_fps,
            scene.p50_ms,
            scene.p99_ms,
            scene.max_ms,
            scene.frames,
        );
    }
    println!(
        "Horizon benchmark: title at {:.1} s, world ready at {:.1} s",
        title_ms / 1000.0,
        world_ms / 1000.0
    );
    for (phase, calls, sections) in draws {
        println!("Horizon benchmark: {phase} draws {calls} calls a frame over {sections} sections");
    }
    let mut written = format!("Horizon benchmark: report {}", path.display());
    if let Some(frames) = frames_path {
        written.push_str(&format!(", frame times {}", frames.display()));
    }
    if let Some(summary) = summary_path {
        written.push_str(&format!(", summary {}", summary.display()));
    }
    println!("{written}");
}

/// What the game knows about the run before it starts.
pub struct Setup {
    pub scenario: String,
    pub started: Instant,
    pub app: App,
    pub simulation_distance: u32,
    pub vsync: bool,
    /// `None`: unlimited.
    pub fps_cap: Option<u32>,
    pub offscreen: bool,
    pub game_dir: PathBuf,
}

/// Starts the driver; the game quits when it is done, and the report's path is printed.
pub fn start(requests: Sender<Request>, setup: Setup) {
    thread::Builder::new()
        .name("horizon-benchmark".into())
        .spawn(move || {
            let control = Control(requests);
            match run(&control, setup) {
                Ok(path) => println!("Horizon: benchmark report {}", path.display()),
                Err(e) => eprintln!("Horizon: benchmark failed: {e}"),
            }
            let _ = control.call("quit");
        })
        .expect("spawn the benchmark thread");
}

struct Control(Sender<Request>);

impl Control {
    fn call(&self, line: &str) -> Result<Value, String> {
        let (reply, response) = mpsc::channel();
        self.0
            .send(Request {
                line: line.to_owned(),
                reply,
            })
            .map_err(|_| "the game has exited".to_owned())?;
        // Flights and loads reply when they finish.
        let text = response
            .recv_timeout(LOAD_LIMIT)
            .map_err(|_| format!("{line}: no reply"))?;
        let value: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        match value.get("error").and_then(Value::as_str) {
            Some(e) => Err(format!("{line}: {e}")),
            None => Ok(value),
        }
    }
    fn status(&self) -> Value {
        self.call("status").unwrap_or(Value::Null)
    }
}

/// The wait before a scene's flight, spent timing Horizon's own render passes on the GPU:
/// `gpu_pass.<scene>.<pass>_ms`, where a slow GPU spends its frame. The timing is off again for
/// the flight, whose frames it would slow. False, having waited for nothing, on Metal: its passes
/// overlap on the GPU, so their times add up to more than the frame.
fn time_passes(control: &Control, scene: &str, report: &mut Report) -> Result<bool, String> {
    if report
        .hardware
        .gpu
        .as_ref()
        .is_some_and(|g| g.backend == "metal")
    {
        return Ok(false);
    }
    control.call("gpu-passes on")?;
    let held = control.call(&format!("bench {}", SETTLE.as_secs_f64()));
    control.call("gpu-passes off")?;
    for (pass, ms) in held?["gpu_passes"].as_object().into_iter().flatten() {
        let pass: String = pass
            .trim()
            .chars()
            .map(|c| match c {
                'a'..='z' | '0'..='9' => c,
                'A'..='Z' => c.to_ascii_lowercase(),
                _ => '_',
            })
            .collect();
        if let Some(ms) = ms.as_f64() {
            report.metric(&format!("gpu_pass.{scene}.{pass}_ms"), &[ms]);
        }
    }
    Ok(true)
}

fn run(control: &Control, setup: Setup) -> Result<PathBuf, String> {
    let scenes =
        scenes(&setup.scenario).ok_or_else(|| format!("unknown scenario {}", setup.scenario))?;
    let mut report = Report::new(Kind::Game, setup.app.clone());
    let pid = std::process::id();
    report.conditions.load_avg_1m = horizon_bench::load_average();
    report.conditions.power = horizon_bench::power_source().map(str::to_owned);
    let rss = RssSampler::start(pid);

    let title = poll(control, LOAD_LIMIT, |s| {
        s["screen"] == "title" && !s["renderer"].is_null()
    })?;
    report.metric("startup.title_ms", &[ms(setup.started.elapsed())]);
    let renderer = &title["renderer"];
    report.hardware.gpu = Some(horizon_bench::Gpu {
        name: text(&renderer["gpu"]),
        vendor: match text(&renderer["vendor"]) {
            // Metal reports no vendor ID.
            v if v.is_empty() && text(&renderer["gpu"]).starts_with("Apple") => "apple".into(),
            v => v,
        },
        driver: text(&renderer["driver"]),
        backend: text(&renderer["backend"]).to_lowercase(),
        kind: text(&renderer["device_type"]),
        vram_mb: None,
    });
    if let Some(gpu) = report.hardware.gpu.as_mut() {
        let vendor = horizon_telemetry::system::gpu_vendor(&gpu.name, 0);
        let vendor = if gpu.vendor.is_empty() {
            vendor
        } else {
            gpu.vendor.as_str()
        }
        .to_owned();
        if gpu.kind.contains("iscrete") {
            gpu.vram_mb = horizon_telemetry::system::vram_mb(&vendor);
        }
    }
    report.hardware.storage =
        horizon_telemetry::system::storage(&setup.game_dir).map(str::to_owned);
    report.hardware.display = serde_json::from_value(title["display"].clone()).ok();

    replace_world(&setup.game_dir)?;
    control.call(&format!("open {WORLD} {SEED} creative"))?;
    // `HORIZON_BENCH_DISTANCES`: the first distance is set as the world opens,
    // so its load is timed at that distance.
    let distances = distances();
    if let Some(Some(distance)) = distances.first() {
        control.call(&format!("render-distance {distance}"))?;
    }
    // The world opens on a worker: its folder may not exist yet when `open` replies.
    std::fs::create_dir_all(setup.game_dir.join("saves").join(WORLD)).map_err(|e| e.to_string())?;
    std::fs::write(
        setup.game_dir.join("saves").join(WORLD).join(MARKER),
        "Created by horizon-client --benchmark; replaced by the next run.\n",
    )
    .map_err(|e| e.to_string())?;
    let loaded = wait_loaded(control, |_| true)?;
    let world_ms = ms(loaded - setup.started);
    report.metric("startup.world_ms", &[world_ms]);

    // Every distance a scene flies at, in order; one scene each without
    // `HORIZON_BENCH_DISTANCES`.
    let mut planned = Vec::with_capacity(distances.len() * scenes.len());
    for &distance in &distances {
        for &scene in &scenes {
            planned.push((distance, scene));
        }
    }
    let mut frames_of = Vec::with_capacity(planned.len());
    let mut draws = Vec::with_capacity(planned.len());
    let mut loads = Vec::with_capacity(planned.len());
    let seconds = flight_seconds();
    // The first distance was applied as the world opened.
    let mut applied = distances.first().copied();
    let mut steady = Vec::new();
    for (distance, scene) in planned {
        let (name, start, end, pitch, turn) =
            (scene.name, scene.from, scene.to, scene.pitch, scene.turn);
        if applied != Some(distance) {
            // Another distance: re-stream the world at it before its first scene.
            if let Some(d) = distance {
                control.call(&format!("render-distance {d}"))?;
            }
            wait_loaded(control, |_| true)?;
            applied = Some(distance);
        }
        let phase = if distances.len() > 1 {
            format!("rd{}-{name}", distance.unwrap_or(0))
        } else {
            name.to_owned()
        };
        let name = phase.as_str();
        control.call("time 6000")?;
        let meshed = control.status()["meshed_sections"].as_f64().unwrap_or(0.0);
        let generated = control.status()["generated_chunks"].as_f64().unwrap_or(0.0);
        let [x, y, z] = start;
        control.call(&format!("tp {x} {y} {z}"))?;
        let teleported = Instant::now();
        // A zero-length flight holds the player at the start, flying.
        control.call(&format!("fly {x} {y} {z} {x} {y} {z} 0.1 {pitch}"))?;
        control.call(&format!("look {:.3} {pitch}", yaw(start, end)))?;
        let near = |p: &Value| {
            let p: Vec<f64> = p
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_f64)
                .collect();
            p.len() == 3 && (0..3).map(|i| (p[i] - start[i]).powi(2)).sum::<f64>() < 4.0
        };
        let loaded = wait_loaded(control, near)?;
        let load = loaded - teleported;
        report.metric(&format!("chunks.{name}.load_ms"), &[ms(load)]);
        let status = control.status();
        let meshes = status["meshed_sections"].as_f64().unwrap_or(0.0) - meshed;
        let chunks = status["generated_chunks"].as_f64().unwrap_or(0.0) - generated;
        report.metric(&format!("chunks.{name}.meshed_count"), &[meshes]);
        report.metric(&format!("chunks.{name}.generated_count"), &[chunks]);
        if load.as_secs_f64() > 0.0 {
            report.metric(
                &format!("chunks.{name}.generated_per_s"),
                &[chunks / load.as_secs_f64()],
            );
        }
        if !time_passes(control, name, &mut report)? {
            thread::sleep(SETTLE);
        }
        loads.push((name.to_owned(), ms(load)));
        let [ex, ey, ez] = end;
        let begin = Instant::now();
        let flight = control.call(&format!(
            "fly {x} {y} {z} {ex} {ey} {ez} {seconds} {pitch} raw turn={turn}"
        ))?;
        steady.push((begin, Instant::now()));
        let series = |key: &str| -> Vec<f32> {
            flight[key]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_f64)
                .map(|v| v as f32)
                .collect()
        };
        let frame_ms = series("frame_ms");
        let cpu_ms = series("cpu_ms");
        let gpu_ms = series("gpu_ms");
        let frames =
            Frames::of(name, 0, &frame_ms, &cpu_ms, &gpu_ms).ok_or("the flight drew no frames")?;
        report.metric(&format!("fps.{name}.avg_fps"), &[frames.avg_fps]);
        report.metric(&format!("fps.{name}.low_1pct_fps"), &[frames.low_1pct_fps]);
        report.metric(
            &format!("fps.{name}.low_01pct_fps"),
            &[frames.low_01pct_fps],
        );
        frames_of.push(SceneFrames {
            phase: name.to_owned(),
            frame_ms,
            cpu_ms,
            gpu_ms,
        });
        report.frames.push(frames);
        // What the scene cost to submit: the flight's own median draws, not
        // whatever the camera happened to end on.
        let calls = flight["section_draw_calls"].as_u64().unwrap_or(0);
        let sections = flight["drawn_sections"].as_u64().unwrap_or(0);
        report.metric(&format!("draws.{name}.calls"), &[calls as f64]);
        report.metric(&format!("draws.{name}.sections"), &[sections as f64]);
        draws.push((name.to_owned(), calls, sections));
    }

    let status = control.status();
    let renderer = &status["renderer"];
    // On Wayland the window is on a screen only once it has been shown: ask again.
    if report.hardware.display.is_none() {
        report.hardware.display = serde_json::from_value(status["display"].clone()).ok();
    }
    let c = &mut report.conditions;
    c.scenario = Some(setup.scenario.clone());
    c.seed = Some(SEED.to_string());
    c.render_distance = status["render_distance"].as_u64().map(|d| d as u32);
    c.simulation_distance = Some(setup.simulation_distance);
    c.window = serde_json::from_value(renderer["size"].clone()).ok();
    c.vsync = Some(setup.vsync);
    c.fps_cap = setup.fps_cap;
    c.offscreen = Some(setup.offscreen);
    c.repeats = Some(1);
    c.warmup_s = Some(SETTLE.as_secs_f64());
    if let Some(bytes) = renderer["gpu_allocated_bytes"].as_f64() {
        report.metric("memory.gpu_mb", &[bytes / f64::from(1 << 20)]);
    }
    let samples = rss.stop();
    if let Some(peak) = samples.iter().map(|s| s.1).max() {
        report.metric("memory.rss_peak_mb", &[peak as f64 / f64::from(1 << 20)]);
    }
    let mut during: Vec<u64> = samples
        .iter()
        .filter(|(t, _)| steady.iter().any(|(a, b)| a <= t && t <= b))
        .map(|s| s.1)
        .collect();
    during.sort_unstable();
    if let Some(&median) = during.get(during.len() / 2) {
        report.metric(
            "memory.rss_steady_mb",
            &[median as f64 / f64::from(1 << 20)],
        );
    }
    if let Ok(meta) = std::env::current_exe().and_then(std::fs::metadata) {
        report.metric("game.binary_bytes", &[meta.len() as f64]);
    }
    crate::telemetry::keep_benchmark(&crate::logging::game_home(), &report);
    let title_ms = report
        .metrics
        .get("startup.title_ms")
        .map(|s| s.mean)
        .unwrap_or(0.0);
    let path = report
        .write_to(&setup.game_dir.join("benchmarks"))
        .map_err(|e| e.to_string())?;
    let frames_path = write_frames(&path, &frames_of).ok();
    let summary_path =
        write_summary(&path, &report.frames, title_ms, world_ms, &draws, &loads).ok();
    print_summary(
        &report,
        title_ms,
        world_ms,
        &draws,
        &path,
        frames_path.as_deref(),
        summary_path.as_deref(),
    );
    Ok(path)
}

/// Removes the previous run's world, never one the benchmark didn't create.
fn replace_world(game_dir: &Path) -> Result<(), String> {
    let world = game_dir.join("saves").join(WORLD);
    if !world.exists() {
        return Ok(());
    }
    if !world.join(MARKER).exists() {
        return Err(format!(
            "{} exists and was not created by the benchmark: rename it",
            world.display()
        ));
    }
    std::fs::remove_dir_all(&world).map_err(|e| e.to_string())
}

fn poll(
    control: &Control,
    limit: Duration,
    ready: impl Fn(&Value) -> bool,
) -> Result<Value, String> {
    let deadline = Instant::now() + limit;
    while Instant::now() < deadline {
        let status = control.status();
        if ready(&status) {
            return Ok(status);
        }
        thread::sleep(Duration::from_millis(50));
    }
    Err(format!("not ready after {} s", limit.as_secs()))
}

/// Fewer section meshes than this in a second is the game remeshing blocks that change (random
/// ticks), not loading.
const QUIET_MESHES_PER_S: f64 = 100.0;

/// Waits until the player is spawned where `near` says, nothing is queued, the resident and
/// generated chunk counts have not changed for a second and the last sections are drawn (they wait
/// for their neighbours' light, so after the counts settle); returns when the last of these
/// happened (`tools/perf_bench.py`'s `wait_loaded`). With `status.streaming`, the sections are
/// drawn once no stage has held work for half a second: blocks changing after the load (fluids
/// settling, random ticks) only remesh in bursts. Without it, meshing has to go quiet.
///
/// Right after a teleport (and at spawn) the game reports nothing queued and steady counts for over
/// a second before it starts loading: the counts must change once, or stay full for 5 s, and the
/// resident chunks reach [`view_chunks`], before "steady" means loaded.
fn wait_loaded(control: &Control, near: impl Fn(&Value) -> bool) -> Result<Instant, String> {
    let deadline = Instant::now() + LOAD_LIMIT;
    let (mut last, mut changed, mut meshing) = (None, Instant::now(), Instant::now());
    let mut previous: Option<(Instant, f64)> = None;
    let (mut first, mut moved, began) = (None, false, Instant::now());
    while Instant::now() < deadline {
        let s = control.status();
        let now = Instant::now();
        let position = &s["player"]["position"];
        if position.is_null()
            || !near(position)
            || s["pending_chunks"] != 0
            || s["screen"] == "title"
        {
            (last, changed, previous, meshing) = (None, now, None, now);
        } else {
            let counts = (s["chunks"].as_u64(), s["generated_chunks"].as_u64());
            let resident = counts.0.unwrap_or(0);
            let min_chunks = view_chunks(s["render_distance"].as_u64().unwrap_or(0));
            let first = *first.get_or_insert(counts);
            moved = moved
                || counts != first
                || (min_chunks > 0
                    && resident >= min_chunks
                    && now - began > Duration::from_secs(5));
            if min_chunks > 0 && (!moved || resident < min_chunks) {
                (last, changed, previous, meshing) = (None, now, None, now);
                thread::sleep(Duration::from_millis(50));
                continue;
            }
            if last != Some(counts) {
                (last, changed) = (Some(counts), now);
            }
            let meshed = s["meshed_sections"].as_f64().unwrap_or(0.0);
            let quiet = if let Some(stages) = s["streaming"].as_object() {
                // Protos outside the view distance wait for neighbours that are never generated.
                if stages
                    .iter()
                    .any(|(k, v)| k != "protos" && v.as_u64().unwrap_or(0) > 0)
                {
                    meshing = now;
                }
                Duration::from_millis(500)
            } else {
                if let Some((at, before)) = previous
                    && meshed - before > QUIET_MESHES_PER_S * (now - at).as_secs_f64()
                {
                    meshing = now;
                }
                Duration::from_secs(1)
            };
            previous = Some((now, meshed));
            if now - changed >= Duration::from_secs(1) && now - meshing >= quiet {
                return Ok(changed.max(meshing));
            }
        }
        thread::sleep(Duration::from_millis(50));
    }
    Err(format!("not loaded after {} s", LOAD_LIMIT.as_secs()))
}

/// 80% of the view circle (pi x RD^2): the game keeps 637 columns at RD 12 and 3725 at RD 32
/// (`tools/perf_bench.py`'s `view_chunks`).
fn view_chunks(distance: u64) -> u64 {
    (0.8 * std::f64::consts::PI * (distance * distance) as f64) as u64
}

/// Vanilla's yaw facing from `start` to `end`.
fn yaw(start: [f64; 3], end: [f64; 3]) -> f64 {
    (-(end[0] - start[0])).atan2(end[2] - start[2]).to_degrees()
}

fn ms(d: Duration) -> f64 {
    d.as_secs_f64() * 1000.0
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_owned()
}

/// Samples the process's resident memory four times a second, as `tools/perf_bench.py` does.
struct RssSampler {
    stop: Sender<()>,
    thread: thread::JoinHandle<Vec<(Instant, u64)>>,
}

impl RssSampler {
    fn start(pid: u32) -> Self {
        let (stop, stopped) = mpsc::channel();
        let thread = thread::spawn(move || {
            let mut samples = Vec::new();
            while let Err(mpsc::RecvTimeoutError::Timeout) =
                stopped.recv_timeout(Duration::from_millis(250))
            {
                samples.extend(horizon_bench::rss_bytes(pid).map(|b| (Instant::now(), b)));
            }
            samples
        });
        Self { stop, thread }
    }
    fn stop(self) -> Vec<(Instant, u64)> {
        let _ = self.stop.send(());
        self.thread.join().unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `HORIZON_BENCH` asks for the run only with a truthy value.
    #[test]
    fn the_benchmark_is_asked_for_by_a_truthy_variable() {
        for on in ["1", "on", " YES ", "True"] {
            assert!(requested(Some(on)), "{on}");
        }
        for off in ["", "0", "off", "2", "bench"] {
            assert!(!requested(Some(off)), "{off}");
        }
        assert!(!requested(None));
    }

    /// A flight length: seconds in range, anything else the default.
    #[test]
    fn flight_lengths_come_from_a_variable() {
        assert_eq!(parse_seconds(Some("60")), Some(60.0));
        assert_eq!(parse_seconds(Some(" 2.5 ")), Some(2.5));
        assert_eq!(parse_seconds(Some("0")), None);
        assert_eq!(parse_seconds(Some("301")), None);
        assert_eq!(parse_seconds(Some("a minute")), None);
        assert_eq!(parse_seconds(None), None);
    }

    /// Every scene names itself once, and the protocol's set is the five the
    /// benchmark flies.
    #[test]
    fn the_scene_set_is_five_flights() {
        let all = scenes("standard").unwrap();
        assert_eq!(all.len(), 5);
        assert_eq!(
            all.iter().map(|s| s.name).collect::<Vec<_>>(),
            ["village", "forest", "ocean", "mountain", "turn"]
        );
        assert!(all.iter().all(|s| s.from != s.to));
        assert!(all.iter().any(|s| s.turn > 0.0), "a fast turn is flown");
        assert_eq!(scenes("turn").unwrap().len(), 1);
        assert!(scenes("nether").is_none());
    }

    /// The distance list: commas, spaces and values the option refuses are
    /// dropped; asking for nothing keeps the launched distance.
    #[test]
    fn distances_come_from_a_list() {
        assert_eq!(parse_distances(None), [None]);
        assert_eq!(parse_distances(Some("  ")), [None]);
        assert_eq!(
            parse_distances(Some("4, 8 ,12")),
            [Some(4), Some(8), Some(12)]
        );
        assert_eq!(parse_distances(Some("1,129,x,8")), [Some(8)]);
    }

    /// The summary CSV has a row a scene and one for each startup moment,
    /// with the figures a release note quotes.
    #[test]
    fn the_summary_csv_holds_a_row_a_scene() {
        let dir = std::env::temp_dir().join(format!(
            "horizon-bench-summary-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let report = dir.join("horizon-game-standard-20261208.json");
        let frames = Frames::of("village", 0, &[20.0, 20.0], &[], &[]).unwrap();
        let draws = [("village".to_owned(), 1200, 800)];
        let loads = [("village".to_owned(), 4321.0)];
        let path = write_summary(&report, &[frames], 12_000.0, 34_000.0, &draws, &loads).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 4, "header, a scene, title and world");
        assert!(lines[0].starts_with("scene,frames,avg_fps,low_1pct_fps,"));
        assert_eq!(lines[0].split(',').count(), 12);
        assert!(lines[1].starts_with("village,2,50,"));
        assert!(lines[1].ends_with(",1200,800,4321"));
        assert_eq!(lines[2], "startup.title,,,,,,,,,,,12000");
        assert_eq!(lines[3], "startup.world,,,,,,,,,,,34000");
        std::fs::remove_dir_all(&dir).ok();
    }

    /// The CSV has a row a frame, one column a series, and skips a frame the
    /// GPU never timed.
    #[test]
    fn the_frame_csv_is_one_row_a_frame() {
        let dir = std::env::temp_dir().join(format!(
            "horizon-bench-frames-{}-{:?}",
            std::process::id(),
            std::thread::current().id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let report = dir.join("horizon-game-standard-20261208.json");
        let scenes = [SceneFrames {
            phase: "village".to_owned(),
            frame_ms: vec![20.0, 21.5],
            cpu_ms: vec![12.0, 12.5],
            gpu_ms: vec![18.0],
        }];
        let path = write_frames(&report, &scenes).unwrap();
        assert_eq!(
            path.file_name().unwrap(),
            "horizon-game-standard-20261208-frames.csv"
        );
        let text = std::fs::read_to_string(&path).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[0], "scene,frame,frame_ms,cpu_ms,gpu_ms");
        assert_eq!(lines[1], "village,0,20,12,18");
        assert_eq!(lines[2], "village,1,21.5,12.5,NaN");
        assert_eq!(lines.len(), 3);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn view_chunks_matches_perf_bench() {
        assert_eq!(view_chunks(12), 361);
        assert_eq!(view_chunks(32), 2573);
        assert_eq!(view_chunks(0), 0);
    }
    /// The status a fake control answers with: the player is where it should
    /// be, nothing is queued, and the world holds `chunks` resident chunks.
    fn status(chunks: u64) -> String {
        serde_json::json!({
            "player": {"position": [0.0, 64.0, 0.0]},
            "pending_chunks": 0,
            "screen": "playing",
            "render_distance": 12,
            "chunks": chunks,
            "generated_chunks": chunks,
            "meshed_sections": 0,
            "streaming": {},
        })
        .to_string()
    }

    #[test]
    fn the_load_waits_for_the_chunks_a_teleport_starts() {
        // Right after a teleport the game reports steady counts and nothing
        // queued for over a second, before the integrated server has sent the
        // first chunk: the quiet rule alone would call that loaded, and the
        // scene would be measured over an empty view (#1749).
        const LATE: usize = 30;
        let (tx, rx) = mpsc::channel::<Request>();
        let polls = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let counted = std::sync::Arc::clone(&polls);
        let server = thread::spawn(move || {
            let mut seen = 0;
            while let Ok(request) = rx.recv() {
                if request.line == "status" {
                    let chunks = if seen < LATE { 0 } else { 400 };
                    seen += 1;
                    counted.store(seen, std::sync::atomic::Ordering::SeqCst);
                    let _ = request.reply.send(status(chunks));
                } else {
                    let _ = request.reply.send("{}".to_owned());
                }
            }
        });
        let control = Control(tx);
        wait_loaded(&control, |_| true).expect("the scene loads");
        assert!(
            polls.load(std::sync::atomic::Ordering::SeqCst) > LATE,
            "the load finished before the chunks arrived"
        );
        drop(control);
        let _ = server.join();
    }

    /// The wait before a flight times the passes and turns the timing off again before the
    /// flight; the report gets one metric per pass. Not on Metal.
    #[test]
    fn the_wait_times_the_passes_but_not_the_flight() {
        let time_on = |backend: &str| {
            let (tx, rx) = mpsc::channel::<Request>();
            let server = thread::spawn(move || {
                let mut lines = Vec::new();
                while let Ok(request) = rx.recv() {
                    let reply = if request.line.starts_with("bench ") {
                        serde_json::json!({
                            "frames": 120,
                            "gpu_passes": {"World": 1.5, "World after culling": 0.25, "HUD": 0.01},
                        })
                    } else {
                        serde_json::json!({ "ok": true })
                    };
                    let _ = request.reply.send(reply.to_string());
                    lines.push(request.line);
                }
                lines
            });
            let hardware = horizon_bench::Hardware {
                gpu: Some(horizon_bench::Gpu {
                    backend: backend.into(),
                    ..Default::default()
                }),
                ..Default::default()
            };
            let mut report = Report::with_hardware(Kind::Game, App::default(), hardware);
            let control = Control(tx);
            let timed = time_passes(&control, "forest", &mut report).expect("the wait runs");
            drop(control);
            (timed, server.join().unwrap(), report.metrics)
        };

        let (timed, lines, metrics) = time_on("vulkan");
        assert!(timed);
        assert_eq!(lines, ["gpu-passes on", "bench 2", "gpu-passes off"]);
        let mean = |name: &str| metrics.get(name).map(|s| s.mean);
        assert_eq!(mean("gpu_pass.forest.world_ms"), Some(1.5));
        assert_eq!(mean("gpu_pass.forest.world_after_culling_ms"), Some(0.25));
        assert_eq!(mean("gpu_pass.forest.hud_ms"), Some(0.01));
        assert_eq!(metrics.len(), 3);

        let (timed, lines, metrics) = time_on("metal");
        assert!(!timed);
        assert!(
            lines.is_empty(),
            "Metal's overlapping passes are not timed: {lines:?}"
        );
        assert!(metrics.is_empty());
    }

    #[test]
    fn yaw_matches_vanilla() {
        // South (+Z) is 0, west (-X) 90, east (+X) -90.
        assert!((yaw([0.0; 3], [0.0, 0.0, 10.0])).abs() < 1e-9);
        assert!((yaw([0.0; 3], [-10.0, 0.0, 0.0]) - 90.0).abs() < 1e-9);
        assert!((yaw([0.0; 3], [10.0, 0.0, 0.0]) + 90.0).abs() < 1e-9);
    }

    #[test]
    fn only_replaces_its_own_world() {
        let dir =
            std::env::temp_dir().join(format!("horizon-benchmark-test-{}", std::process::id()));
        let world = dir.join("saves").join(WORLD);
        std::fs::create_dir_all(&world).unwrap();
        assert!(
            replace_world(&dir).is_err(),
            "a player's world of that name stays"
        );
        assert!(world.exists());
        std::fs::write(world.join(MARKER), "").unwrap();
        replace_world(&dir).unwrap();
        assert!(!world.exists());
        replace_world(&dir).unwrap();
        std::fs::remove_dir_all(dir).unwrap();
    }
}
