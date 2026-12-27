//! Toolkit-independent harness for the Zonus GUI spike: the prototypes that compared GUI toolkits.
//!
//! A candidate builds a [`Session`], calls [`Session::tick`] whenever it wakes, draws from
//! `session.project`, `session.model` and the engine reader, and reports frames to
//! `session.recorder()`. Everything a candidate does not have to write lives here, so the
//! candidates differ only in their GUI.
//!
//! Copied from the spike, so that zonus-ui runs
//! the scenario the spike measured and writes the same run JSON; changed only where the zonus-ui
//! workspace's lints ask.

pub mod engine;
pub mod graph;
pub mod model;
pub mod peaks;
pub mod project;
pub mod recorder;
pub mod rng;
pub mod script;
pub mod sys;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use engine::{EngineReader, FakeEngine};
use model::{Applied, SpikeModel};
use project::{Project, SpikeConfig};
use recorder::{GpuInfo, Recorder, RunInfo, RunReport};
use script::{DragPlan, RunClock, Script, Tick};

/// One mixer strip per track.
pub fn strip_count(project: &Project) -> usize {
    project.tracks.len()
}

pub struct Session {
    pub project: Arc<Project>,
    pub engine: FakeEngine,
    pub model: SpikeModel,
    info: Option<RunInfo>,
    speed: f64,
    out_dir: PathBuf,
    running: Option<(Script, Recorder)>,
}

impl Session {
    /// Generates the project and starts the engine. The scenario clock does **not** start here
    /// but at the first [`tick`](Self::tick), so window creation is not part of the run.
    ///
    /// `SPIKE_SPEED` (default 1) runs the scenario faster for dry runs; measured runs use 1.
    /// `SPIKE_OUT` (default `results`) is where the JSON goes.
    pub fn from_env(mut info: RunInfo) -> Self {
        let speed = std::env::var("SPIKE_SPEED")
            .ok()
            .and_then(|s| s.parse().ok())
            .unwrap_or(1.0);
        let out_dir =
            std::env::var("SPIKE_OUT").map_or_else(|_| PathBuf::from("results"), PathBuf::from);
        let project = Arc::new(Project::generate(SpikeConfig::default()));
        info.clips = project.clips.len();
        info.peak_data_mb = project.peak_bytes() as f64 / (1 << 20) as f64;
        let engine = FakeEngine::start(strip_count(&project));
        let model = SpikeModel::new(&project);
        Self {
            project,
            engine,
            model,
            info: Some(info),
            speed,
            out_dir,
            running: None,
        }
    }

    pub fn engine_reader(&self) -> EngineReader {
        self.engine.reader()
    }

    /// Advances the scenario: applies due events to the model and engine, and returns the tick
    /// with what each event changed.
    pub fn tick(&mut self) -> (Tick, Vec<Applied>) {
        if self.running.is_none() {
            let clock = RunClock::starting_now(self.speed);
            let script = Script::new(
                clock,
                self.project.length_secs,
                DragPlan::for_project(&self.project),
            );
            let recorder = Recorder::start(self.info.take().expect("run info"), clock);
            self.running = Some((script, recorder));
        }
        let (script, _) = self.running.as_mut().unwrap();
        let tick = script.tick(Instant::now());
        let applied = tick
            .events
            .iter()
            .map(|e| self.model.apply(e, &self.engine))
            .collect();
        (tick, applied)
    }

    /// Records the GPU the toolkit rendered with, before or after the run started.
    pub fn set_gpu(&mut self, gpu: GpuInfo) {
        match (&mut self.info, &mut self.running) {
            (Some(info), _) => info.gpu = Some(gpu),
            (None, Some((_, recorder))) => recorder.set_gpu(gpu),
            (None, None) => unreachable!("info is taken only when the run starts"),
        }
    }

    /// The recorder, once the run has started; `None` before the first tick.
    pub fn recorder(&mut self) -> Option<&mut Recorder> {
        self.running.as_mut().map(|(_, r)| r)
    }

    pub fn finish(self) -> std::io::Result<(PathBuf, RunReport)> {
        let (_, recorder) = self.running.expect("finish before the first tick");
        recorder.finish(&self.out_dir)
    }
}
