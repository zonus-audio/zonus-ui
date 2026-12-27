//! The GUI spike's scenario on zonus-ui (P5 step 15): what `cand-own` drew, built from the
//! toolkit's widgets, with the spike's timeline renderer as a GPU surface, measured by the spike's
//! recorder. Its run JSON is the spike's, so the spike's `report` compares it with the candidates.
//!
//! - The window is placed on the display with the most pixels and maximized once visible, as the
//!   spike's runs were (maximizing at creation lands on the main
//!   display).
//! - Every wake-up (`App::idle`) ticks the scenario: the view, the playhead and the meters change,
//!   and only what changed is marked: the timeline surface (`Ui::invalidate_surface`), the clip
//!   names when the view or the graph moved, the meters through their sources.
//! - The recorder's frame begins when the drawable is in hand and ends after the submit
//!   (`App::frame`), as `cand-own`'s did; a present is counted when the frame is presented.
//!
//! `SPIKE_SPEED` and `SPIKE_OUT` are the harness's (a faster dry run; where the JSON goes).
//! `zonus-ui-bench --snapshot out.ppm` renders the window headless at 2560x1350 logical pixels,
//! scale 2, a few seconds into the scenario's view, and writes it.

mod timeline;
mod ui;

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use harness::Session;
use harness::model::Applied;
use harness::recorder::RunInfo;
use timeline::{Shared, State, View};
use zonus_ui::{Theme, Ui, WindowKey};
use zonus_ui_winit::{App, FrameEvent, Shell, WindowSpec};

const TOOLKIT: &str =
    "zonus-ui (winit 0.30, wgpu 30, parley, accesskit), timeline-wgpu as a surface";

struct Bench {
    shared: Option<Shared>,
    ui: Option<ui::Ids>,
    window: Option<WindowKey>,
    finished: bool,
    maximized: bool,
    engine: Option<harness::engine::EngineReader>,
    /// The engine's block count when last read: it moves only while the meters do.
    blocks: u64,
    /// When the meters last moved, to stop reading them once they have settled.
    meters_moved: Option<Instant>,
    view: View,
}

/// Where the run happens: the display with the most pixels, its refresh rate and a description.
fn display(
    shell: &Shell,
    window: WindowKey,
) -> (Option<winit::monitor::MonitorHandle>, f64, String) {
    let Some(w) = shell.winit_window(window) else {
        return (None, 60.0, "unknown display".into());
    };
    // The size and rate are the current video mode's since winit 0.31.
    let size = |m: &winit::monitor::MonitorHandle| {
        m.current_video_mode().map(|v| v.size()).unwrap_or_default()
    };
    let m = w
        .available_monitors()
        .max_by_key(|m| u64::from(size(m).width) * u64::from(size(m).height));
    let hz = m
        .as_ref()
        .and_then(|m| m.current_video_mode()?.refresh_rate_millihertz())
        .map_or(60.0, |mhz| f64::from(mhz.get()) / 1000.0);
    let text = m.as_ref().map_or_else(
        || "unknown display".to_owned(),
        |m| {
            let s = size(m);
            format!(
                "{} {}x{} @{hz:.0}Hz, scale {}, window maximized",
                m.name().unwrap_or_default(),
                s.width,
                s.height,
                m.scale_factor()
            )
        },
    );
    (m, hz, text)
}

impl App for Bench {
    fn start(&mut self, shell: &mut Shell) {
        shell.ui.set_theme(Theme::neutral());
        let window = match shell.open_window(
            WindowSpec::new("Zonus spike: zonus-ui", zonus_ui::Size::new(1200.0, 800.0)),
            zonus_ui::Container::new(),
        ) {
            Ok(w) => w,
            Err(e) => {
                eprintln!("zonus-ui-bench: {e}");
                shell.exit();
                return;
            }
        };
        let (monitor, hz, text) = display(shell, window);
        if let (Some(m), Some(w)) = (monitor, shell.winit_window(window)) {
            let at = m.position().unwrap_or_default();
            w.set_outer_position(winit::dpi::PhysicalPosition::new(at.x + 80, at.y + 80).into());
        }
        let mut session = Session::from_env(RunInfo::new("zonus-ui", TOOLKIT, hz, &text));
        if let Some(gpu) = shell.gpu() {
            session.set_gpu(timeline_wgpu::v30::gpu_info(&gpu.adapter.get_info()));
        }
        self.engine = Some(session.engine_reader());
        let shared: Shared = Rc::new(RefCell::new(State {
            session: Some(session),
            view: self.view,
        }));
        let surface = shell.ui.new_surface();
        let ids = ui::build(shell.ui, window, surface, &shared);
        shell.set_surface(surface, Box::new(timeline::Painter::new(shared.clone())));
        self.shared = Some(shared);
        self.ui = Some(ids);
        self.window = Some(window);
    }

    fn idle(&mut self, shell: &mut Shell) -> Option<Instant> {
        let (Some(shared), Some(ids), Some(window)) = (&self.shared, &self.ui, self.window) else {
            return None;
        };
        if !self.maximized
            && let Some(w) = shell.winit_window(window)
        {
            w.set_maximized(true);
            self.maximized = true;
        }
        if self.finished {
            return None;
        }
        let (tick, applied) = shared.borrow_mut().session.as_mut().map(Session::tick)?;
        if tick.finished {
            self.finish(shell);
            return None;
        }
        let playhead = self.engine.as_ref().map_or(0.0, |e| e.playhead_secs());
        let view = View {
            left_secs: tick.view.left_secs,
            visible_secs: tick.view.visible_secs,
            playhead_secs: playhead,
        };
        let graph_changed = applied
            .iter()
            .any(|a| matches!(a, Applied::Preview { .. } | Applied::Graph(_)));
        if view != self.view || graph_changed {
            self.view = view;
            shared.borrow_mut().view = view;
            shell.ui.invalidate_surface(ids.surface);
            ids.labels_moved(shell.ui, view, graph_changed);
        }
        self.feed_meters(shell.ui);
        tick.next_wake.map(|d| Instant::now() + d)
    }

    fn frame(&mut self, window: WindowKey, event: FrameEvent) {
        if Some(window) != self.window {
            return;
        }
        let Some(shared) = &self.shared else { return };
        let mut state = shared.borrow_mut();
        let Some(r) = state.session.as_mut().and_then(|s| s.recorder()) else {
            return;
        };
        match event {
            FrameEvent::Began => r.frame_begin(),
            FrameEvent::Ended => r.frame_end(),
            FrameEvent::Presented => r.frame_presented(),
        }
    }
}

impl Bench {
    fn new() -> Self {
        Self {
            shared: None,
            ui: None,
            window: None,
            engine: None,
            finished: false,
            maximized: false,
            blocks: 0,
            meters_moved: None,
            view: View {
                left_secs: 0.0,
                visible_secs: 60.0,
                playhead_secs: 0.0,
            },
        }
    }

    /// Hands the engine's levels to the meters while they move, and stops the meters reading once
    /// the engine has parked and their own fall is over (so a stopped scenario draws nothing).
    fn feed_meters(&mut self, ui: &mut Ui) {
        let (Some(reader), Some(ids)) = (&self.engine, &self.ui) else {
            return;
        };
        let blocks = reader.blocks();
        let now = Instant::now();
        if blocks != self.blocks {
            self.blocks = blocks;
            self.meters_moved = Some(now);
            ids.feed(ui, reader, true);
        } else if self
            .meters_moved
            .is_some_and(|t| now - t > ui::METER_SETTLE)
        {
            self.meters_moved = None;
            ids.feed(ui, reader, false);
        }
    }

    fn finish(&mut self, shell: &mut Shell) {
        self.finished = true;
        let Some(mut session) = self
            .shared
            .as_ref()
            .and_then(|s| s.borrow_mut().session.take())
        else {
            return;
        };
        if let Some(r) = session.recorder() {
            r.note(
                "zonus-ui: frame_begin when the drawable is in hand, frame_end after submit \
                 (App::frame); frame_presented after present",
            );
        }
        match session.finish() {
            Ok((path, report)) => {
                println!("wrote {}", path.display());
                for p in &report.phases {
                    let cpu = p.frame_cpu.as_ref().map_or("-".into(), |s| {
                        format!("{:.2} / {:.2} ms", s.median_ms, s.worst_ms)
                    });
                    println!(
                        "{:?}: UI CPU a frame (median / worst) {cpu}, presents {}, missed {:?}",
                        p.phase, p.presents, p.missed_frames
                    );
                }
            }
            Err(e) => eprintln!("zonus-ui-bench: {e}"),
        }
        shell.exit();
    }
}

/// `--snapshot`: the UI headless, its timeline drawn, at a view a few seconds in.
fn snapshot(path: &str) -> Result<(), String> {
    let gpu = zonus_ui_wgpu::Gpu::headless()?;
    let start = Instant::now();
    let mut ui = Ui::new(start);
    ui.set_theme(Theme::neutral());
    let window = ui.add_window(
        zonus_ui::Container::new(),
        zonus_ui::Size::new(2560.0, 1350.0),
        2.0,
    );
    let session = Session::from_env(RunInfo::new("zonus-ui", TOOLKIT, 60.0, "snapshot"));
    let view = View {
        left_secs: 0.0,
        visible_secs: 60.0,
        playhead_secs: 12.5,
    };
    let shared: Shared = Rc::new(RefCell::new(State {
        session: Some(session),
        view,
    }));
    let surface = ui.new_surface();
    let ids = ui::build(&mut ui, window, surface, &shared);
    ids.labels_moved(&mut ui, view, true);
    let mut surfaces = zonus_ui_wgpu::Surfaces::new();
    surfaces.insert(surface, Box::new(timeline::Painter::new(shared.clone())));
    for i in 0..3 {
        ui.frame(window, start + Duration::from_millis(16 * i));
    }
    let background = ui.theme().window_background();
    let shot = zonus_ui_wgpu::Snapshot::take_with(
        &gpu,
        &mut ui,
        window,
        start + Duration::from_millis(64),
        background,
        &mut surfaces,
    );
    shot.write_ppm(std::path::Path::new(path))
        .map_err(|e| format!("{path}: {e}"))?;
    println!("wrote {path} ({}x{})", shot.width, shot.height);
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let result = match args.get(1).map(String::as_str) {
        Some("--snapshot") => snapshot(args.get(2).map_or("bench.ppm", String::as_str)),
        _ => zonus_ui_winit::run(Bench::new()),
    };
    if let Err(e) = result {
        eprintln!("zonus-ui-bench: {e}");
        std::process::exit(1);
    }
}
