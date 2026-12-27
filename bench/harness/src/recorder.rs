//! Records what the spike measures and writes one JSON file per run.
//!
//! A candidate calls, **on its UI thread**:
//! - [`Recorder::frame_begin`] / [`Recorder::frame_end`] around the work of one frame, if the
//!   toolkit offers a place to do that;
//! - [`Recorder::frame_presented`] once per frame that reaches the screen (or the closest hook it
//!   has, such as the custom widget's `prepare`).
//!
//! A sampler thread reads process CPU and peak RSS every 100 ms on its own, so phases in which the
//! GUI draws nothing are still measured.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle, ThreadId};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::script::{Phase, RunClock};
use crate::sys;

const SAMPLE_EVERY: Duration = Duration::from_millis(100);
/// A present interval longer than this many refresh intervals counts as a missed frame.
pub const MISSED_FACTOR: f64 = 1.5;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct FrameSample {
    /// Scenario seconds at frame begin.
    pub t: f64,
    pub cpu_ns: u64,
    pub wall_ns: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PresentSample {
    pub t: f64,
    /// Wall time since the previous present; `None` for the first.
    pub interval_ns: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcessSample {
    pub t: f64,
    pub cpu_ns: u64,
    pub peak_rss: u64,
}

/// Cumulative UI-thread CPU, read at every recorder call.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UiCpuSample {
    pub t: f64,
    pub cpu_ns: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Stats {
    pub count: usize,
    pub median_ms: f64,
    pub p99_ms: f64,
    pub worst_ms: f64,
}

impl Stats {
    pub fn of_ns(values: impl IntoIterator<Item = u64>) -> Option<Stats> {
        let mut v: Vec<u64> = values.into_iter().collect();
        if v.is_empty() {
            return None;
        }
        v.sort_unstable();
        let at = |q: f64| v[((v.len() - 1) as f64 * q).round() as usize] as f64 / 1e6;
        Some(Stats {
            count: v.len(),
            median_ms: at(0.5),
            p99_ms: at(0.99),
            worst_ms: *v.last().unwrap() as f64 / 1e6,
        })
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PhaseSummary {
    pub phase: Phase,
    pub t0: f64,
    pub t1: f64,
    /// UI-thread CPU per frame, from `frame_begin`/`frame_end`.
    pub frame_cpu: Option<Stats>,
    /// Wall time per frame, from `frame_begin`/`frame_end`.
    pub frame_wall: Option<Stats>,
    pub presents: usize,
    pub present_interval: Option<Stats>,
    /// Only for phases where the picture changes every frame.
    pub missed_frames: Option<usize>,
    pub missed_pct: Option<f64>,
    /// Process CPU over the phase, as a percentage of one core.
    pub process_cpu_pct: Option<f64>,
    /// UI-thread CPU spent in the phase, as far as recorder calls saw it.
    pub ui_thread_cpu_ms: f64,
    pub peak_rss_mb: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunInfo {
    pub candidate: String,
    /// Toolkit and version, as the candidate states it.
    pub toolkit: String,
    pub os: String,
    pub arch: String,
    pub refresh_hz: f64,
    /// Free text: display, resolution, scale factor, machine.
    pub display: String,
    pub speed: f64,
    pub started_unix: u64,
    pub clips: usize,
    pub peak_data_mb: f64,
    /// The GPU the run rendered on, as the toolkit chose it. `None` in runs recorded before this
    /// field existed, or by a candidate that did not report it.
    #[serde(default)]
    pub gpu: Option<GpuInfo>,
}

/// The adapter a candidate rendered with. Kept as text so the harness stays free of wgpu; the
/// wgpu candidates fill it with `timeline_wgpu::v27::gpu_info` / `v30::gpu_info`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GpuInfo {
    pub name: String,
    /// e.g. `Metal`, `Vulkan`, `Dx12`, `Gl`.
    pub backend: String,
    /// e.g. `IntegratedGpu`, `DiscreteGpu`, `Cpu`.
    pub device_type: String,
    pub driver: String,
}

impl GpuInfo {
    /// Rendering on the CPU (llvmpipe, lavapipe, WARP): such a run measures the software
    /// rasteriser, not the toolkit, and is no performance measurement.
    pub fn is_software(&self) -> bool {
        self.device_type == "Cpu"
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunReport {
    pub info: RunInfo,
    pub phases: Vec<PhaseSummary>,
    pub notes: Vec<String>,
    pub frames: Vec<FrameSample>,
    pub presents: Vec<PresentSample>,
    pub process: Vec<ProcessSample>,
    pub ui_cpu: Vec<UiCpuSample>,
}

pub struct Recorder {
    info: RunInfo,
    clock: RunClock,
    ui_thread: Option<ThreadId>,
    open: Option<(Instant, Duration, f64)>,
    last_present: Option<Instant>,
    frames: Vec<FrameSample>,
    presents: Vec<PresentSample>,
    ui_cpu: Vec<UiCpuSample>,
    notes: Vec<String>,
    sampler: Option<(Arc<AtomicBool>, JoinHandle<Vec<ProcessSample>>)>,
}

impl Recorder {
    /// Starts the process sampler at once. `info.speed` and `info.started_unix` are filled in here.
    pub fn start(mut info: RunInfo, clock: RunClock) -> Self {
        info.speed = clock.speed;
        info.started_unix = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let stop = Arc::new(AtomicBool::new(false));
        let stop_flag = Arc::clone(&stop);
        let handle = thread::Builder::new()
            .name("spike-sampler".into())
            .spawn(move || {
                let mut out = Vec::new();
                while !stop_flag.load(Ordering::Acquire) {
                    out.push(ProcessSample {
                        t: clock.scenario_secs(Instant::now()),
                        cpu_ns: sys::process_cpu_time().as_nanos() as u64,
                        peak_rss: sys::peak_rss_bytes(),
                    });
                    thread::park_timeout(SAMPLE_EVERY);
                }
                out
            })
            .expect("spawn sampler thread");
        Self {
            info,
            clock,
            ui_thread: None,
            open: None,
            last_present: None,
            frames: Vec::with_capacity(8192),
            presents: Vec::with_capacity(8192),
            ui_cpu: Vec::with_capacity(16384),
            notes: Vec::new(),
            sampler: Some((stop, handle)),
        }
    }

    pub fn frame_begin(&mut self) {
        self.check_thread();
        let now = Instant::now();
        let cpu = sys::thread_cpu_time();
        self.open = Some((now, cpu, self.clock.scenario_secs(now)));
    }

    pub fn frame_end(&mut self) {
        self.check_thread();
        let Some((wall0, cpu0, t)) = self.open.take() else {
            debug_assert!(false, "frame_end without frame_begin");
            return;
        };
        let cpu = sys::thread_cpu_time();
        self.frames.push(FrameSample {
            t,
            cpu_ns: (cpu - cpu0).as_nanos() as u64,
            wall_ns: wall0.elapsed().as_nanos() as u64,
        });
        self.ui_cpu.push(UiCpuSample {
            t,
            cpu_ns: cpu.as_nanos() as u64,
        });
    }

    pub fn frame_presented(&mut self) {
        self.check_thread();
        let now = Instant::now();
        let t = self.clock.scenario_secs(now);
        let interval_ns = self.last_present.map(|p| (now - p).as_nanos() as u64);
        self.last_present = Some(now);
        self.presents.push(PresentSample { t, interval_ns });
        self.ui_cpu.push(UiCpuSample {
            t,
            cpu_ns: sys::thread_cpu_time().as_nanos() as u64,
        });
    }

    /// Records the GPU once the toolkit has chosen its adapter (which may be after the run began).
    pub fn set_gpu(&mut self, gpu: GpuInfo) {
        self.info.gpu = Some(gpu);
    }

    /// Something the numbers will not show: a workaround, a limitation, a time box that ran out.
    pub fn note(&mut self, text: impl Into<String>) {
        self.notes.push(text.into());
    }

    /// Stops the sampler, summarises, and writes `<dir>/<candidate>-<os>-<unix>.json`.
    pub fn finish(mut self, dir: &Path) -> std::io::Result<(PathBuf, RunReport)> {
        let process = match self.sampler.take() {
            Some((stop, handle)) => {
                stop.store(true, Ordering::Release);
                handle.thread().unpark();
                handle.join().unwrap_or_default()
            }
            None => Vec::new(),
        };
        let report = summarise(
            self.info,
            self.frames,
            self.presents,
            process,
            self.ui_cpu,
            self.notes,
        );
        std::fs::create_dir_all(dir)?;
        let path = dir.join(format!(
            "{}-{}-{}.json",
            report.info.candidate, report.info.os, report.info.started_unix
        ));
        std::fs::write(
            &path,
            serde_json::to_vec_pretty(&report).map_err(std::io::Error::other)?,
        )?;
        Ok((path, report))
    }

    fn check_thread(&mut self) {
        let me = thread::current().id();
        match self.ui_thread {
            None => self.ui_thread = Some(me),
            Some(t) => assert_eq!(t, me, "recorder calls must all come from the UI thread"),
        }
    }
}

impl RunInfo {
    pub fn new(candidate: &str, toolkit: &str, refresh_hz: f64, display: &str) -> Self {
        Self {
            candidate: candidate.into(),
            toolkit: toolkit.into(),
            os: std::env::consts::OS.into(),
            arch: std::env::consts::ARCH.into(),
            refresh_hz,
            display: display.into(),
            speed: 1.0,
            started_unix: 0,
            clips: 0,
            peak_data_mb: 0.0,
            gpu: None,
        }
    }
}

/// Pure, so it can be tested without a clock.
pub fn summarise(
    info: RunInfo,
    frames: Vec<FrameSample>,
    presents: Vec<PresentSample>,
    process: Vec<ProcessSample>,
    ui_cpu: Vec<UiCpuSample>,
    notes: Vec<String>,
) -> RunReport {
    let refresh_ns = 1e9 / info.refresh_hz;
    let mut phases = Vec::new();
    for (phase, t0, t1) in Phase::SCHEDULE {
        if !phase.measured() {
            continue;
        }
        let inside = |t: f64| t >= t0 && t < t1;
        let in_frames: Vec<_> = frames.iter().filter(|f| inside(f.t)).collect();
        let in_presents: Vec<_> = presents.iter().filter(|p| inside(p.t)).collect();
        // An interval belongs to the phase only if the previous present was in it too, so the
        // gap across a phase change (e.g. into a phase that draws nothing) is not a "miss".
        let intervals: Vec<u64> = presents
            .windows(2)
            .filter(|w| inside(w[0].t) && inside(w[1].t))
            .filter_map(|w| w[1].interval_ns)
            .collect();
        let missed = phase.continuous().then(|| {
            intervals
                .iter()
                .filter(|&&i| i as f64 > MISSED_FACTOR * refresh_ns)
                .count()
        });
        // Frames the display would have shown in the phase, at full rate.
        let expected = (t1 - t0) / info.speed * info.refresh_hz;
        let missed_pct = missed.map(|m| 100.0 * m as f64 / expected);

        let process_cpu_pct = {
            let first = process.iter().find(|s| s.t >= t0);
            let last = process.iter().rev().find(|s| s.t <= t1);
            match (first, last) {
                (Some(a), Some(b)) if b.t > a.t => {
                    let wall_ns = (b.t - a.t) / info.speed * 1e9;
                    Some(100.0 * (b.cpu_ns - a.cpu_ns) as f64 / wall_ns)
                }
                _ => None,
            }
        };
        let ui_at = |t: f64| {
            ui_cpu
                .iter()
                .rev()
                .find(|s| s.t < t)
                .map_or(0, |s| s.cpu_ns)
        };
        let ui_thread_cpu_ms = ui_at(t1).saturating_sub(ui_at(t0)) as f64 / 1e6;
        let peak_rss_mb = process
            .iter()
            .rev()
            .find(|s| s.t <= t1)
            .map(|s| s.peak_rss as f64 / (1 << 20) as f64);

        phases.push(PhaseSummary {
            phase,
            t0,
            t1,
            frame_cpu: Stats::of_ns(in_frames.iter().map(|f| f.cpu_ns)),
            frame_wall: Stats::of_ns(in_frames.iter().map(|f| f.wall_ns)),
            presents: in_presents.len(),
            present_interval: Stats::of_ns(intervals.iter().copied()),
            missed_frames: missed,
            missed_pct,
            process_cpu_pct,
            ui_thread_cpu_ms,
            peak_rss_mb,
        });
    }
    RunReport {
        info,
        phases,
        notes,
        frames,
        presents,
        process,
        ui_cpu,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info() -> RunInfo {
        RunInfo::new("test", "none", 60.0, "test")
    }

    #[test]
    fn stats_take_the_worst_not_the_average() {
        let s = Stats::of_ns([1_000_000, 1_000_000, 1_000_000, 50_000_000]).unwrap();
        assert_eq!((s.median_ms, s.worst_ms), (1.0, 50.0), "stats: {s:?}");
    }

    #[test]
    fn a_long_gap_in_a_continuous_phase_is_a_miss_and_a_phase_change_is_not() {
        let refresh = 16_666_667u64;
        let mut presents = vec![PresentSample {
            t: 2.0,
            interval_ns: None,
        }];
        let mut t = 2.0;
        for i in 0..100 {
            t += 1.0 / 60.0;
            // One frame in the middle took three refresh intervals.
            let interval = if i == 50 { 3 * refresh } else { refresh };
            presents.push(PresentSample {
                t,
                interval_ns: Some(interval),
            });
        }
        // Next present lands in the scroll phase after a long gap: not a miss of either phase.
        presents.push(PresentSample {
            t: 15.5,
            interval_ns: Some(10_000_000_000),
        });

        let r = summarise(info(), vec![], presents, vec![], vec![], vec![]);
        let playing = r
            .phases
            .iter()
            .find(|p| p.phase == Phase::PlayingIdle)
            .unwrap();
        assert_eq!(
            playing.missed_frames,
            Some(1),
            "missed in playing idle: {:?}",
            playing.missed_frames
        );
        let scroll = r.phases.iter().find(|p| p.phase == Phase::Scroll).unwrap();
        assert_eq!(
            scroll.missed_frames,
            Some(0),
            "missed in scroll: {:?}",
            scroll.missed_frames
        );
        let idle = r
            .phases
            .iter()
            .find(|p| p.phase == Phase::StoppedIdle)
            .unwrap();
        assert_eq!(
            idle.missed_frames, None,
            "stopped idle does not count misses"
        );
    }

    #[test]
    fn process_cpu_is_relative_to_wall_time_at_the_run_speed() {
        // 50 % of a core over the playing phase, sampled at both ends.
        let process = vec![
            ProcessSample {
                t: 2.0,
                cpu_ns: 0,
                peak_rss: 0,
            },
            ProcessSample {
                t: 15.0,
                cpu_ns: 6_500_000_000,
                peak_rss: 1 << 20,
            },
        ];
        let r = summarise(info(), vec![], vec![], process, vec![], vec![]);
        let playing = r
            .phases
            .iter()
            .find(|p| p.phase == Phase::PlayingIdle)
            .unwrap();
        let pct = playing.process_cpu_pct.unwrap();
        assert!(
            (pct - 50.0).abs() < 1e-9,
            "process CPU {pct} %, expected 50"
        );
    }

    #[test]
    fn runs_recorded_before_the_gpu_field_still_load() {
        let mut v = serde_json::to_value(info()).unwrap();
        v.as_object_mut().unwrap().remove("gpu");
        let back: RunInfo = serde_json::from_value(v).expect("old RunInfo without gpu");
        assert_eq!(back.gpu, None);
    }

    #[test]
    fn a_cpu_adapter_is_software() {
        let gpu = |t: &str| GpuInfo {
            name: "x".into(),
            backend: "Vulkan".into(),
            device_type: t.into(),
            driver: String::new(),
        };
        assert!(gpu("Cpu").is_software());
        assert!(!gpu("IntegratedGpu").is_software());
    }
}
