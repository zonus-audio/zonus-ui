//! The meters' signal: what an audio thread would write. Each meter swings at its own rate, below
//! the ceiling the gallery's slider sets. A thread writes the levels into the meters' sources, as
//! the audio callback will; a snapshot writes them itself, frame by frame, so it stays the same on
//! every machine.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{Duration, Instant};

use zonus_ui::MeterSource;

/// Meter `i`'s level at `t` seconds, linear, under `ceiling`.
pub fn level(i: usize, t: f32, ceiling: f32) -> f32 {
    let phase = i as f32 * 0.7 + t * (2.0 + (i % 5) as f32);
    ceiling * (0.5 + 0.5 * phase.sin()).powf(1.5)
}

#[derive(Clone)]
pub struct Signals {
    pub sources: Vec<Arc<MeterSource>>,
    ceiling: Arc<AtomicU32>,
    running: Arc<AtomicBool>,
}

impl Signals {
    pub fn new(n: usize) -> Self {
        Self {
            sources: (0..n).map(|_| MeterSource::new()).collect(),
            ceiling: Arc::new(AtomicU32::new(1.0_f32.to_bits())),
            running: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn set_ceiling(&self, ceiling: f32) {
        self.ceiling.store(ceiling.to_bits(), Ordering::Relaxed);
    }

    pub fn set_running(&self, running: bool) {
        self.running.store(running, Ordering::Relaxed);
    }

    /// Writes every meter's level at `t` seconds.
    pub fn push_at(&self, t: f32) {
        let ceiling = f32::from_bits(self.ceiling.load(Ordering::Relaxed));
        for (i, s) in self.sources.iter().enumerate() {
            s.push(level(i, t, ceiling));
        }
    }

    /// The stand-in for the audio thread: writes the levels every 5 ms while running.
    pub fn spawn(&self) {
        let me = self.clone();
        let start = Instant::now();
        std::thread::spawn(move || {
            loop {
                if me.running.load(Ordering::Relaxed) {
                    me.push_at(start.elapsed().as_secs_f32());
                }
                std::thread::sleep(Duration::from_millis(5));
            }
        });
    }
}
