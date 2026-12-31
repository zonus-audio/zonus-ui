//! Headless snapshots of the gallery: `--snapshot` writes one to a file, and the tests compare
//! each built-in theme's with a committed reference.

use std::time::{Duration, Instant};

use zonus_ui::{Size, Ui, WindowKey};
use zonus_ui_wgpu::{Gpu, Snapshot};

use crate::*;

/// Renders the gallery without a window, the meters part-way through their animation, at `size`
/// logical pixels and `scale`, in `theme` (the starting one when `None`). The state on top of the
/// gallery: `menu` (the lanes' context menu with its submenu), `drag` (a clip dragged onto the
/// next lane), or in the dock window `dock`, `lists` and `colour`.
pub(crate) fn render(
    gpu: &Gpu,
    size: Size,
    scale: f32,
    state: Option<&str>,
    theme: Option<&str>,
) -> Snapshot {
    let (mut ui, win, now) = prepare(size, scale, state, theme);
    finish(gpu, &mut ui, win, now)
}

/// The gallery's `Ui` as `render` draws it, and the window and the moment to draw.
fn prepare(
    size: Size,
    scale: f32,
    state: Option<&str>,
    theme: Option<&str>,
) -> (Ui, WindowKey, Instant) {
    let start = Instant::now();
    let mut ui = Ui::new(start);
    let mut app = GalleryApp::with_theme(theme);
    ui.set_theme(app.themes.current());
    env_ui_scale(&mut ui);
    let win = ui.add_window(root(), size, scale);
    let root = ui.root(win).expect("just added");
    app.gallery = Some(build(&mut ui, root, &mut app.themes));
    app.set_meters(&mut ui, true);
    // The signal written frame by frame, not by its thread: the same picture on every machine.
    let signals = app
        .gallery
        .as_ref()
        .map(|g| g.signals.clone())
        .expect("built");
    for frame in 0..40 {
        signals.push_at(frame as f32 * 0.016);
        ui.frame(win, start + Duration::from_millis(16 * frame));
    }
    let lanes = app.gallery.as_ref().map(|g| g.lanes.view).expect("built");
    let now = start + Duration::from_millis(16 * 40);
    let event = |kind, at| zonus_ui::PointerEvent::new(kind, at, Default::default());
    if state == Some("menu") {
        // The lanes' context menu with its submenu open, as a right press and a hover would leave it.
        let r = ui.rect(lanes).expect("laid out");
        let at = zonus_ui::Point::new(r.x + 60.0, r.y + 10.0);
        ui.pointer_event(
            win,
            event(PointerKind::Down(PointerButton::Secondary), at),
            now,
        );
        ui.pointer_event(
            win,
            event(PointerKind::Up(PointerButton::Secondary), at),
            now,
        );
        ui.frame(win, now);
        let menu = *ui.popups(win).last().expect("the menu opened");
        let grid = *ui.children(menu).last().expect("its rows");
        let g = ui.rect(grid).expect("laid out");
        let over = zonus_ui::Point::new(g.x + 20.0, g.y + g.h / 2.0);
        ui.pointer_event(win, event(PointerKind::Move, over), now);
        ui.frame(win, now);
    }
    if state == Some("drag") {
        // The first lane's first clip, grabbed and held over the third lane, further right.
        let r = ui.rect(lanes).expect("laid out");
        let grab = zonus_ui::Point::new(r.x + 20.0, r.y + 12.0);
        let over = zonus_ui::Point::new(r.x + 160.0, r.y + 60.0);
        ui.pointer_event(
            win,
            event(PointerKind::Down(PointerButton::Primary), grab),
            now,
        );
        ui.pointer_event(win, event(PointerKind::Move, over), now);
        ui.frame(win, now);
    }
    // `dock`: the second window instead, a tab dragged over the bin's group.
    let win = if matches!(state, Some("dock" | "lists" | "colour")) {
        let second = ui.add_window(self::root(), Size::new(480.0, 400.0), 2.0);
        let r = ui.root(second).expect("just added");
        let grow = Style {
            flex_grow: 1.0,
            ..Style::DEFAULT
        };
        let dock = ui
            .add_child_styled(r, zonus_ui::Dock::new("main"), grow)
            .expect("alive");
        let clips = app
            .gallery
            .as_ref()
            .map(|g| g.lanes.clips.clone())
            .expect("built");
        let (mut tree, _) = docking::first_tree(&mut ui, dock, &clips, app.themes.follows());
        // The catalogue's controls in front, in the left group.
        if let zonus_ui::DockNode::Split { children, .. } = &mut tree
            && let Some(zonus_ui::DockNode::Tabs { active, .. }) = children.first_mut()
        {
            *active = 2;
        }
        // `lists`: the browser in front on the right, its table, three rows chosen.
        if state == Some("lists")
            && let zonus_ui::DockNode::Split { children, .. } = &mut tree
            && let Some(zonus_ui::DockNode::Tabs { active, .. }) = children.get_mut(1)
        {
            *active = 2;
        }
        ui.set_dock_tree(dock, tree);
        ui.frame(second, now);
        if state == Some("colour") {
            // The controls' colour swatch, its picker open.
            let full = ui.access_update(second, true).expect("a tree");
            let well = full
                .nodes
                .iter()
                .find(|(_, n)| n.role() == zonus_ui::accesskit::Role::ColorWell)
                .and_then(|(_, n)| n.bounds())
                .expect("a colour swatch");
            // AccessKit's bounds are physical pixels: the window's scale is 2.
            let at = zonus_ui::Point::new(
                ((well.x0 + well.x1) / 4.0) as f32,
                ((well.y0 + well.y1) / 4.0) as f32,
            );
            for kind in [
                PointerKind::Down(PointerButton::Primary),
                PointerKind::Up(PointerButton::Primary),
            ] {
                ui.pointer_event(
                    second,
                    zonus_ui::PointerEvent::new(kind, at, Default::default()),
                    now,
                );
            }
            ui.frame(second, now);
            return (ui, second, now);
        }
        if state == Some("lists") {
            let browser = ui.dock_panel("browser").expect("registered");
            ui.with_widget::<zonus_ui::Tabs, _>(browser, |t, ctx| t.set_selected(ctx, 2));
            ui.frame(second, now);
            let b = ui.rect(browser).expect("shown");
            for (row, m) in [(1, false), (3, true)] {
                let at =
                    zonus_ui::Point::new(b.x + 40.0, b.y + 28.0 + 24.0 + 24.0 * row as f32 + 12.0);
                let mods = zonus_ui::Modifiers {
                    shift: m,
                    ..Default::default()
                };
                for kind in [
                    PointerKind::Down(PointerButton::Primary),
                    PointerKind::Up(PointerButton::Primary),
                ] {
                    ui.pointer_event(
                        second,
                        zonus_ui::PointerEvent::new(kind, at, mods),
                        now + Duration::from_secs(1),
                    );
                }
            }
            ui.frame(second, now);
            return (ui, second, now);
        }
        let tab = ui.dock_tab_rect(dock, "notes").expect("a notes tab");
        let at = zonus_ui::Point::new(tab.x + 10.0, tab.y + 10.0);
        ui.pointer_event(
            second,
            event(PointerKind::Down(PointerButton::Primary), at),
            now,
        );
        let over = zonus_ui::Point::new(360.0, 200.0);
        ui.pointer_event(second, event(PointerKind::Move, over), now);
        ui.frame(second, now);
        second
    } else {
        win
    };
    (ui, win, start + Duration::from_millis(16 * 40))
}

/// Renders `win`.
fn finish(gpu: &Gpu, ui: &mut Ui, win: WindowKey, now: Instant) -> Snapshot {
    let background = ui.theme().window_background();
    Snapshot::take(gpu, ui, win, now, background)
}

/// `--snapshot`: renders the gallery into a PPM file at scale 2.
pub(crate) fn write(path: &str, size: Size, state: Option<&str>) -> Result<(), String> {
    let gpu = Gpu::headless()?;
    let shot = render(&gpu, size, 2.0, state, None);
    shot.write_ppm(std::path::Path::new(path))
        .map_err(|e| format!("{path}: {e}"))?;
    println!("wrote {path} ({}x{})", shot.width, shot.height);
    Ok(())
}

#[cfg(test)]
mod tests {
    use zonus_ui_testkit::assert_image_snapshot;

    use super::*;

    /// The main window and the dock's "Browser", in each built-in theme, at scale 1: what a theme
    /// or a widget change does to the picture shows in review as a changed reference.
    #[test]
    fn the_gallery_in_each_theme_draws_as_its_reference() {
        let gpu = Gpu::headless().expect("these tests need a GPU");
        for theme in ["Dark", "Light", "High Contrast"] {
            for state in [None, Some("lists")] {
                let shot = render(&gpu, Size::new(640.0, 520.0), 1.0, state, Some(theme));
                let name = format!(
                    "gallery-{}-{}",
                    state.unwrap_or("main"),
                    theme.to_lowercase().replace(' ', "-")
                );
                assert_image_snapshot!(&name, shot.width, shot.height, shot.rgba);
            }
        }
    }

    /// The CPU renderer (`zonus-ui-raster`) draws what the GPU draws: every widget of the gallery
    /// and its dock, text, shadows, images and clips, in each theme, at scale 1 and 2. They differ
    /// only by where the GPU rounds to eight bits after every shape.
    #[test]
    fn the_cpu_renderer_draws_the_gallery_as_the_gpu_does() {
        let gpu = Gpu::headless().expect("these tests need a GPU");
        let mut raster = zonus_ui_raster::Rasterizer::new();
        for (theme, state, scale) in [
            ("Dark", None, 1.0),
            ("Dark", None, 2.0),
            ("Light", Some("lists"), 1.0),
            ("High Contrast", Some("menu"), 2.0),
            ("Dark", Some("dock"), 1.0),
        ] {
            let (mut ui, win, now) = prepare(Size::new(640.0, 520.0), scale, state, Some(theme));
            let shot = finish(&gpu, &mut ui, win, now);
            // The theme's window colour, which `finish` gives the GPU as 0xRRGGBB.
            let bg = ui
                .theme()
                .colour(zonus_ui::tokens::WINDOW, Default::default())
                .with_alpha(0xff);
            let (w, h, cpu) = raster.render_rgba(&ui, win, bg).expect("a live window");
            assert_eq!((w, h), (shot.width, shot.height));
            let mut histogram = [0u64; 256];
            let mut sum = 0u64;
            for (a, b) in shot
                .rgba
                .as_chunks::<4>()
                .0
                .iter()
                .zip(cpu.as_chunks::<4>().0)
            {
                for c in 0..3 {
                    let d = a[c].abs_diff(b[c]);
                    histogram[d as usize] += 1;
                    sum += u64::from(d);
                }
            }
            let n = u64::from(w * h * 3);
            let within = |t: usize| histogram[..=t].iter().sum::<u64>() as f64 / n as f64;
            let worst = histogram.iter().rposition(|c| *c > 0).unwrap_or(0);
            println!(
                "{theme} {} x{scale}: mean {:.3}/255, within 2: {:.4}%, within 8: {:.4}%, worst {worst}",
                state.unwrap_or("main"),
                sum as f64 / n as f64,
                100.0 * within(2),
                100.0 * within(8),
            );
            if std::env::var_os("ZONUS_RASTER_DUMP").is_some() {
                let dir = std::env::temp_dir();
                for (name, px) in [("gpu", &shot.rgba), ("cpu", &cpu)] {
                    let mut ppm = format!("P6 {w} {h} 255\n").into_bytes();
                    for p in px.as_chunks::<4>().0 {
                        ppm.extend_from_slice(&p[..3]);
                    }
                    let path = dir.join(format!(
                        "raster-{name}-{}-{scale}.ppm",
                        state.unwrap_or("main")
                    ));
                    std::fs::write(&path, ppm).unwrap();
                }
            }
            let mean = sum as f64 / n as f64;
            assert!(mean < 0.5, "mean difference {mean}");
            assert!(within(8) > 0.999, "nearly every channel within 8 levels");
        }
    }
}
