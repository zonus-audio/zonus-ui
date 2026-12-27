//! A stand-in for the real-time engine: a thread that advances the playhead and writes one peak
//! level per mixer strip into atomics, once per 256-sample block at 48 kHz (~187 Hz).
//!
//! The GUI only reads. This is the app's "RT read model", and how each candidate
//! gets those values onto the screen is part of what is measured.
//!
//! When stopped, the meters fall back to exactly zero and the thread then parks, so a stopped
//! engine costs nothing and the "stopped idle" phase measures the GUI alone.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::peaks::SAMPLE_RATE;
use crate::rng::SplitMix64;

pub const BLOCK_SAMPLES: u32 = 256;

struct Shared {
    playing: AtomicBool,
    stop: AtomicBool,
    playhead_bits: AtomicU64,
    blocks: AtomicU64,
    meters: Box<[AtomicU32]>,
}

/// Owns the engine thread. Dropping it stops and joins the thread.
pub struct FakeEngine {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

/// A cheap, cloneable, `Send` handle for reading the engine from any thread.
#[derive(Clone)]
pub struct EngineReader {
    shared: Arc<Shared>,
}

impl FakeEngine {
    pub fn start(meters: usize) -> Self {
        let shared = Arc::new(Shared {
            playing: AtomicBool::new(false),
            stop: AtomicBool::new(false),
            playhead_bits: AtomicU64::new(0f64.to_bits()),
            blocks: AtomicU64::new(0),
            meters: (0..meters)
                .map(|_| AtomicU32::new(0f32.to_bits()))
                .collect(),
        });
        let worker = Arc::clone(&shared);
        let thread = thread::Builder::new()
            .name("fake-engine".into())
            .spawn(move || run(worker))
            .expect("spawn fake engine thread");
        Self {
            shared,
            thread: Some(thread),
        }
    }

    pub fn reader(&self) -> EngineReader {
        EngineReader {
            shared: Arc::clone(&self.shared),
        }
    }

    pub fn set_playing(&self, playing: bool) {
        self.shared.playing.store(playing, Ordering::Release);
        if playing {
            self.unpark();
        }
    }

    pub fn seek(&self, secs: f64) {
        self.shared
            .playhead_bits
            .store(secs.to_bits(), Ordering::Release);
    }

    fn unpark(&self) {
        if let Some(t) = &self.thread {
            t.thread().unpark();
        }
    }
}

impl Drop for FakeEngine {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Release);
        self.unpark();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

impl EngineReader {
    pub fn playing(&self) -> bool {
        self.shared.playing.load(Ordering::Acquire)
    }

    pub fn playhead_secs(&self) -> f64 {
        f64::from_bits(self.shared.playhead_bits.load(Ordering::Acquire))
    }

    pub fn meter_count(&self) -> usize {
        self.shared.meters.len()
    }

    /// Linear peak level, 0..=1.
    pub fn meter(&self, strip: usize) -> f32 {
        f32::from_bits(self.shared.meters[strip].load(Ordering::Relaxed))
    }

    /// Blocks processed since start. A GUI can compare it to skip work when nothing moved.
    pub fn blocks(&self) -> u64 {
        self.shared.blocks.load(Ordering::Acquire)
    }
}

fn run(shared: Arc<Shared>) {
    let block = Duration::from_secs_f64(BLOCK_SAMPLES as f64 / SAMPLE_RATE as f64);
    let block_secs = block.as_secs_f64();
    let release = (-block_secs / 0.3).exp() as f32; // ~300 ms meter fall
    let mut rng = SplitMix64::new(0x00E4_614E);
    let mut targets = vec![0.0f32; shared.meters.len()];
    let mut next = Instant::now();

    while !shared.stop.load(Ordering::Acquire) {
        let playing = shared.playing.load(Ordering::Acquire);
        let mut any_moving = false;

        if playing {
            let ph = f64::from_bits(shared.playhead_bits.load(Ordering::Acquire)) + block_secs;
            shared.playhead_bits.store(ph.to_bits(), Ordering::Release);
        }

        for (i, meter) in shared.meters.iter().enumerate() {
            let current = f32::from_bits(meter.load(Ordering::Relaxed));
            let value = if playing {
                // A new transient now and then, otherwise the level falls.
                if rng.next_f64() < 0.04 {
                    targets[i] = (0.2 + 0.8 * rng.next_f64()) as f32;
                }
                let v = (current * release).max(targets[i]);
                targets[i] *= release;
                v
            } else {
                let v = current * release;
                if v < 1.0e-4 { 0.0 } else { v }
            };
            any_moving |= value != current;
            meter.store(value.to_bits(), Ordering::Relaxed);
        }
        shared.blocks.fetch_add(1, Ordering::AcqRel);

        if !playing && !any_moving {
            // Nothing will change until someone presses play.
            thread::park();
            next = Instant::now();
            continue;
        }

        next += block;
        let now = Instant::now();
        if next > now {
            thread::sleep(next - now);
        } else {
            next = now; // fell behind; do not try to catch up in a burst
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn playhead_advances_only_while_playing() {
        let engine = FakeEngine::start(4);
        let r = engine.reader();
        thread::sleep(Duration::from_millis(30));
        assert_eq!(
            r.playhead_secs(),
            0.0,
            "playhead moved while stopped: {}",
            r.playhead_secs()
        );

        engine.set_playing(true);
        thread::sleep(Duration::from_millis(200));
        engine.set_playing(false);
        let ph = r.playhead_secs();
        // Wall-clock driven; allow a wide margin for scheduling on a loaded machine.
        assert!(
            ph > 0.1 && ph < 0.4,
            "after 200 ms of play the playhead is at {ph} s"
        );
    }

    #[test]
    fn meters_fall_to_exactly_zero_after_stop() {
        let engine = FakeEngine::start(8);
        let r = engine.reader();
        engine.set_playing(true);
        thread::sleep(Duration::from_millis(150));
        engine.set_playing(false);
        // The fall takes about 3 s of blocks; a starved engine thread (a loaded test machine)
        // does not catch up on missed blocks, so wait for zero rather than for a fixed time.
        let start = std::time::Instant::now();
        let mut levels: Vec<f32>;
        loop {
            levels = (0..8).map(|i| r.meter(i)).collect();
            if levels.iter().all(|&v| v == 0.0) || start.elapsed() > Duration::from_secs(10) {
                break;
            }
            thread::sleep(Duration::from_millis(100));
        }
        assert!(
            levels.iter().all(|&v| v == 0.0),
            "meters {:?} after stop: {levels:?}",
            start.elapsed()
        );
    }
}
