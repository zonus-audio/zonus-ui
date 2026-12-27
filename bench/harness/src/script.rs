//! The spike's 60-second scenario, as a pure function of time plus a
//! queue of one-shot events.
//!
//! A candidate calls [`Script::tick`] whenever it wakes, applies the returned view and events,
//! and then either keeps drawing (`animating`) or sleeps until `next_wake`. Nothing here touches
//! a toolkit, so every candidate is driven identically.

use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use crate::project::ClipId;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Phase {
    Warmup,
    PlayingIdle,
    Scroll,
    Zoom,
    Edit,
    StoppedIdle,
    Finished,
}

impl Phase {
    /// Phase boundaries in scenario seconds.
    pub const SCHEDULE: [(Phase, f64, f64); 6] = [
        (Phase::Warmup, 0.0, 2.0),
        (Phase::PlayingIdle, 2.0, 15.0),
        (Phase::Scroll, 15.0, 27.0),
        (Phase::Zoom, 27.0, 39.0),
        (Phase::Edit, 39.0, 47.0),
        (Phase::StoppedIdle, 47.0, 60.0),
    ];
    pub const END: f64 = 60.0;

    pub fn at(t: f64) -> Phase {
        Self::SCHEDULE
            .iter()
            .find(|(_, t0, t1)| t >= *t0 && t < *t1)
            .map_or(Phase::Finished, |(p, _, _)| *p)
    }

    pub fn range(self) -> Option<(f64, f64)> {
        Self::SCHEDULE
            .iter()
            .find(|(p, _, _)| *p == self)
            .map(|(_, t0, t1)| (*t0, *t1))
    }

    /// Whether the picture changes every frame in this phase, so a frame should be presented every
    /// refresh. Missed frames are only counted in these phases.
    pub fn continuous(self) -> bool {
        matches!(self, Phase::PlayingIdle | Phase::Scroll | Phase::Zoom)
    }

    /// Phases that count towards the result (everything but warm-up).
    pub fn measured(self) -> bool {
        !matches!(self, Phase::Warmup | Phase::Finished)
    }
}

/// Maps wall time to scenario time. `speed` > 1 runs the scenario faster, for dry runs and tests;
/// a measured run uses 1.
#[derive(Debug, Clone, Copy)]
pub struct RunClock {
    pub start: Instant,
    pub speed: f64,
}

impl RunClock {
    pub fn starting_now(speed: f64) -> Self {
        Self {
            start: Instant::now(),
            speed,
        }
    }

    pub fn scenario_secs(&self, now: Instant) -> f64 {
        now.saturating_duration_since(self.start).as_secs_f64() * self.speed
    }

    pub fn wall_until(&self, scenario_secs: f64, now: Instant) -> Duration {
        let at = self.start + Duration::from_secs_f64(scenario_secs / self.speed);
        at.saturating_duration_since(now)
    }
}

/// The visible part of the timeline. Candidates turn it into pixels with their own width.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewState {
    pub left_secs: f64,
    pub visible_secs: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ScriptEvent {
    Play,
    Stop,
    /// A live gesture step: show the clip at `start_secs`, write nothing to the graph.
    DragPreview {
        clip: ClipId,
        start_secs: f64,
    },
    /// Mouse-up: one undoable edit.
    DragCommit {
        clip: ClipId,
        start_secs: f64,
    },
    Undo,
    Redo,
}

#[derive(Debug, Clone)]
pub struct Tick {
    pub t: f64,
    pub phase: Phase,
    pub view: ViewState,
    /// One-shot events whose time has come since the previous tick, in order.
    pub events: Vec<ScriptEvent>,
    /// The picture changes every frame: keep requesting frames.
    pub animating: bool,
    /// When nothing animates, wake no later than this to call `tick` again.
    pub next_wake: Option<Duration>,
    pub finished: bool,
}

/// The clip the edit phase drags, and how.
#[derive(Debug, Clone, Copy)]
pub struct DragPlan {
    pub clip: ClipId,
    pub origin_secs: f64,
    pub distance_secs: f64,
    pub steps: u32,
}

pub const VISIBLE_SECS: f64 = 30.0;
/// One bar at 120 BPM in 4/4.
pub const ONE_BAR_SECS: f64 = 2.0;

pub struct Script {
    clock: RunClock,
    project_secs: f64,
    drag: DragPlan,
    timeline: Vec<(f64, ScriptEvent)>,
    next_event: usize,
}

impl Script {
    pub fn new(clock: RunClock, project_secs: f64, drag: DragPlan) -> Self {
        let mut timeline = vec![(2.0, ScriptEvent::Play), (15.0, ScriptEvent::Stop)];
        // 60 preview steps over 39.0..45.0, then commit, undo, redo half a second apart.
        let step = drag.distance_secs / drag.steps as f64;
        for i in 1..=drag.steps {
            let t = 39.0 + 6.0 * (i - 1) as f64 / drag.steps as f64;
            timeline.push((
                t,
                ScriptEvent::DragPreview {
                    clip: drag.clip,
                    start_secs: drag.origin_secs + step * i as f64,
                },
            ));
        }
        let end = drag.origin_secs + drag.distance_secs;
        timeline.push((
            45.0,
            ScriptEvent::DragCommit {
                clip: drag.clip,
                start_secs: end,
            },
        ));
        timeline.push((45.5, ScriptEvent::Undo));
        timeline.push((46.0, ScriptEvent::Redo));
        Self {
            clock,
            project_secs,
            drag,
            timeline,
            next_event: 0,
        }
    }

    pub fn clock(&self) -> RunClock {
        self.clock
    }

    pub fn tick(&mut self, now: Instant) -> Tick {
        let t = self.clock.scenario_secs(now);
        let phase = Phase::at(t);

        let mut events = Vec::new();
        while let Some(&(at, ev)) = self.timeline.get(self.next_event) {
            if at > t {
                break;
            }
            events.push(ev);
            self.next_event += 1;
        }

        let animating = matches!(phase, Phase::Warmup) || phase.continuous();
        let next_wake = if animating || phase == Phase::Finished {
            None
        } else {
            let next_event = self.timeline.get(self.next_event).map(|(at, _)| *at);
            let next_boundary = phase.range().map(|(_, t1)| t1);
            let target = [next_event, next_boundary]
                .into_iter()
                .flatten()
                .fold(f64::INFINITY, f64::min);
            target
                .is_finite()
                .then(|| self.clock.wall_until(target, now))
        };

        Tick {
            t,
            phase,
            view: self.view_at(t),
            events,
            animating,
            next_wake,
            finished: phase == Phase::Finished,
        }
    }

    /// The view as a pure function of scenario time.
    pub fn view_at(&self, t: f64) -> ViewState {
        let edit_view = ViewState {
            left_secs: (self.drag.origin_secs - 10.0).max(0.0),
            visible_secs: VISIBLE_SECS,
        };
        match Phase::at(t) {
            Phase::Warmup | Phase::PlayingIdle => ViewState {
                left_secs: 0.0,
                visible_secs: VISIBLE_SECS,
            },
            Phase::Scroll => {
                let u = (t - 15.0) / 12.0;
                ViewState {
                    left_secs: u * (self.project_secs - VISIBLE_SECS).max(0.0),
                    visible_secs: VISIBLE_SECS,
                }
            }
            Phase::Zoom => {
                // Geometric from the whole project to one bar over 6 s, and back over the next 6.
                let u = (t - 27.0) / 6.0;
                let u = if u <= 1.0 { u } else { 2.0 - u };
                let visible = self.project_secs * (ONE_BAR_SECS / self.project_secs).powf(u);
                let centre = self.project_secs / 2.0;
                ViewState {
                    left_secs: (centre - visible / 2.0).max(0.0),
                    visible_secs: visible,
                }
            }
            Phase::Edit | Phase::StoppedIdle | Phase::Finished => edit_view,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan() -> DragPlan {
        DragPlan {
            clip: ClipId(163),
            origin_secs: 20.0,
            distance_secs: 6.0,
            steps: 60,
        }
    }

    #[test]
    fn every_event_is_delivered_once_in_order() {
        let clock = RunClock::starting_now(1.0);
        let mut s = Script::new(clock, 300.0, plan());
        let mut seen = Vec::new();
        // Sample at an uneven 7 ms-ish cadence in scenario time.
        let mut t = 0.0;
        while t < 61.0 {
            let now = clock.start + Duration::from_secs_f64(t);
            seen.extend(s.tick(now).events);
            t += 0.0137;
        }
        let previews = seen
            .iter()
            .filter(|e| matches!(e, ScriptEvent::DragPreview { .. }))
            .count();
        assert_eq!(previews, 60, "preview steps delivered: {previews}");
        let tail: Vec<_> = seen
            .iter()
            .filter(|e| !matches!(e, ScriptEvent::DragPreview { .. }))
            .copied()
            .collect();
        assert_eq!(
            tail,
            vec![
                ScriptEvent::Play,
                ScriptEvent::Stop,
                ScriptEvent::DragCommit {
                    clip: ClipId(163),
                    start_secs: 26.0
                },
                ScriptEvent::Undo,
                ScriptEvent::Redo
            ]
        );
    }

    #[test]
    fn last_preview_matches_the_commit() {
        let s = Script::new(RunClock::starting_now(1.0), 300.0, plan());
        let last_preview = s.timeline.iter().rev().find_map(|(_, e)| match e {
            ScriptEvent::DragPreview { start_secs, .. } => Some(*start_secs),
            _ => None,
        });
        assert_eq!(last_preview, Some(26.0));
    }

    #[test]
    fn zoom_reaches_one_bar_and_returns() {
        let s = Script::new(RunClock::starting_now(1.0), 300.0, plan());
        let (start, mid, end) = (s.view_at(27.0), s.view_at(33.0), s.view_at(38.999));
        assert!(
            (start.visible_secs - 300.0).abs() < 1e-9,
            "zoom starts at {}",
            start.visible_secs
        );
        assert!(
            (mid.visible_secs - ONE_BAR_SECS).abs() < 1e-9,
            "zoom middle is {}",
            mid.visible_secs
        );
        assert!(
            (end.visible_secs - 300.0).abs() < 1.0,
            "zoom ends at {}",
            end.visible_secs
        );
    }

    #[test]
    fn idle_phases_ask_to_sleep_until_the_next_thing() {
        let clock = RunClock::starting_now(1.0);
        let mut s = Script::new(clock, 300.0, plan());
        // Drain events up to 50 s, then look at the wake request in stopped idle.
        let now = clock.start + Duration::from_secs_f64(50.0);
        let tick = s.tick(now);
        assert_eq!(tick.phase, Phase::StoppedIdle);
        assert!(!tick.animating);
        let wake = tick
            .next_wake
            .expect("stopped idle must still wake for the end")
            .as_secs_f64();
        assert!((wake - 10.0).abs() < 1e-6, "wake in {wake} s, expected 10");
    }

    #[test]
    fn speed_compresses_the_run() {
        let clock = RunClock::starting_now(10.0);
        let now = clock.start + Duration::from_secs_f64(1.5);
        assert_eq!(Phase::at(clock.scenario_secs(now)), Phase::Scroll);
    }
}
