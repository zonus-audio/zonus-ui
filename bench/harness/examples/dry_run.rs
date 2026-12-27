//! The null candidate: runs the whole scenario without a window, doing a CPU stand-in for a
//! frame (min/max per pixel column for every visible clip), and writes a report like a real
//! candidate would. It checks the harness end to end and gives a CPU floor to compare with.
//!
//! `SPIKE_SPEED=10 cargo run --release --example dry_run` finishes in 6 s.

use std::thread;
use std::time::{Duration, Instant};

use harness::project::TrackId;
use harness::recorder::RunInfo;
use harness::{Session, peaks};

const WIDTH_PX: f64 = 2560.0;
const VISIBLE_TRACKS: u32 = 24;
const REFRESH_HZ: f64 = 60.0;

fn main() -> std::io::Result<()> {
    let mut session = Session::from_env(RunInfo::new(
        "null",
        "none (CPU stand-in)",
        REFRESH_HZ,
        "headless",
    ));
    let reader = session.engine_reader();
    let frame = Duration::from_secs_f64(1.0 / REFRESH_HZ);
    let mut next_vsync = Instant::now();
    let mut sink = 0.0f32;
    let mut dirty = true;

    loop {
        let (tick, applied) = session.tick();
        if tick.finished {
            break;
        }
        dirty |= !applied.is_empty();

        if tick.animating || dirty {
            let rec = session.recorder().unwrap();
            rec.frame_begin();
            sink += draw(&session, tick.view.left_secs, tick.view.visible_secs);
            sink += (0..reader.meter_count())
                .map(|i| reader.meter(i))
                .sum::<f32>()
                + reader.playhead_secs() as f32;
            let rec = session.recorder().unwrap();
            rec.frame_end();
            rec.frame_presented();
            dirty = false;
        }

        if tick.animating {
            next_vsync += frame;
            let now = Instant::now();
            if next_vsync > now {
                thread::sleep(next_vsync - now)
            } else {
                next_vsync = now
            }
        } else {
            thread::sleep(
                tick.next_wake
                    .unwrap_or(frame)
                    .min(Duration::from_millis(250)),
            );
            next_vsync = Instant::now();
        }
    }
    std::hint::black_box(sink);

    let (path, report) = session.finish()?;
    println!("wrote {}", path.display());
    for p in &report.phases {
        println!(
            "{:<13} frames {:>5}  cpu/frame worst {:>7.3} ms  missed {:>4}  process cpu {:>6.1} %",
            format!("{:?}", p.phase),
            p.frame_cpu.as_ref().map_or(0, |s| s.count),
            p.frame_cpu.as_ref().map_or(0.0, |s| s.worst_ms),
            p.missed_frames.map_or("-".into(), |m| m.to_string()),
            p.process_cpu_pct.unwrap_or(f64::NAN),
        );
    }
    Ok(())
}

/// Min/max per pixel column of every visible clip, as a CPU renderer would compute it.
fn draw(session: &Session, left: f64, visible: f64) -> f32 {
    let secs_per_px = visible / WIDTH_PX;
    let span = (secs_per_px * peaks::SAMPLE_RATE as f64).max(1.0) as u64;
    let mut acc = 0.0f32;
    for track in 0..VISIBLE_TRACKS {
        for clip in session
            .model
            .graph
            .clips_in_range(TrackId(track), left, left + visible)
        {
            let src = &session.project.sources[clip.source.0 as usize];
            let level = &src.levels[src.level_for_span(span)];
            let start = session.model.shown_start(clip.id);
            let x0 = ((start.max(left) - left) / secs_per_px) as u32;
            let x1 = (((start + clip.length_secs).min(left + visible) - left) / secs_per_px) as u32;
            for x in x0..x1 {
                let t_in_clip = left + x as f64 * secs_per_px - start + clip.source_offset_secs;
                let b = ((t_in_clip * peaks::SAMPLE_RATE as f64) as u64
                    / level.samples_per_bucket as u64) as u32;
                if b < level.buckets {
                    let (lo, hi) = level.min_max(0, b);
                    acc += hi - lo;
                }
            }
        }
    }
    acc
}
