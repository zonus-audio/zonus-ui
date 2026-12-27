# zonus-ui foundations — decided inputs

It records what was decided before the core architecture was started, so the toolkit does not reopen
it.

## Masonry is a reference, not a dependency (decided 2026-10-19)

Checked on 2026-10-19 (crates.io, and `Cargo.toml` on `linebender/xilem` `main`):

| | masonry 0.4 (released) | masonry `main` (last commit 2026-09-14) | zonus-ui |
|---|---|---|---|
| released | 2025-10-29; nothing since | — | — |
| wgpu | 26 | 28 | **30** |
| vello | — | 0.8 | — |
| parley | 0.6 | 0.8 | 0.12 |
| accesskit | — | 0.24 | 0.25 |
| minimum Rust | — | 1.96 | — |

**Why not build on it:**

1. **One wgpu device.** The timeline renderer (`timeline-wgpu` in the spike repository, phase P5)
   and the device editors must draw on the same wgpu device as the toolkit.
   - Masonry pins wgpu through vello.
   - A different wgpu major means two wgpu copies in one process, and no shared device.
   - The gap is two to four majors, even on `main`.
2. **Release cadence.** A year without a release. The toolkit would wait on another project's
   schedule.
3. **Vello for everything.** Masonry draws all of its UI through vello's compute pipeline. The GUI
   spike's floor came from plain instanced quads, which the own candidate drew at
   0.6 ms per frame. Vello's compute shaders are also a known compatibility risk on older GPUs and
   some Linux drivers *(not verified here)*.

**What to build on instead:**

| need | crate | note |
|---|---|---|
| windows, events | `winit` 0.31.0-beta.3, pinned exactly | 0.30 until 2026-10-21; moved to the 0.31 beta for drag and drop of files with the pointer's position, on every platform, Wayland included (the user's decision; 0.30 gave a dropped file's path only, no position, and nothing on Wayland) |
| GPU | `wgpu` 30 | the same major as `timeline-wgpu` v30 and the spike's own candidate |
| text layout and editing | `parley` 0.12 | `PlainEditor` for text fields, IME compose, cursor area |
| glyph rendering | **own glyph atlas** on wgpu 30, fed by `swash`/parley | `glyphon` 0.12 (wgpu 30, used in the spike) is acceptable as a **temporary bridge** until the atlas exists; it lays text out with cosmic-text, not parley |
| accessibility | `accesskit` 0.25 + its platform adapters (`accesskit_macos`, `accesskit_windows`, `accesskit_unix`) | the per-widget mapping is ours; so is the small per-window glue (`zonus-ui-winit/src/access.rs`), since `accesskit_winit` exists for winit 0.30 only |
| layout | `taffy` | flex and grid; the incremental relayout is ours |

**Use masonry as a reference.** It is Apache-2.0, so taking ideas and code into this MIT/Apache
crate is allowed, with attribution in the file that takes it. The parts worth reading:

- the pass structure (event, update, layout, compose, paint, accessibility);
- how widgets map to AccessKit nodes;
- IME handling with parley.

## Decided before the toolkit was started

- **The toolkit is our own** (winit + wgpu), for the app **and** the device editors.
- **Licence MIT OR Apache-2.0.** The proprietary device editors link it, so no copyleft dependency
  may enter; `cargo deny` enforces it.
- **The starting code** is the own-toolkit candidate of the GUI spike, the private prototypes that
  compared GUI toolkits.
- **No extra Core Animation layers for dynamic parts.** The spike's `own-layers` variant measured
  worse than one surface. If presenting must get cheaper, look at partial redraw on one surface.
- **Native child views** (plugin and device editors inside panels) must work on macOS first, then
  Win32 and X11. Wayland cannot embed foreign windows.
- **Cross-platform from the first commit** (decided 2026-10-19):
  - every commit type-checks macOS, Windows and Linux targets;
  - platform code lives in `platform/<os>` modules (stubs allowed until P7, missing ones not);
  - **Linux is X11 in v1**, and Wayland runs through XWayland;
  - docking finds drop targets by window identity, not by global screen position alone;
  - popups stay inside the window;
  - a Linux smoke test (Docker, Xvfb, Mesa, AT-SPI) runs during P5.
- **Themes** (decided 2026-10-19):
  - the generic mechanism lives here: tokens, per-widget styles with states, the UI scale in the
    theme context, run-time switching;
  - **no hard-coded colour in any widget**;
  - Zonus's token set and its built-in themes (Dark, Light, High Contrast) live in `zonus-theme`;
  - themes are JSON files, and user themes fall back to a base theme token by token;
  - contrast pairs are tested against WCAG ratios;
  - the OS appearance can be followed.

  Introduce the mechanism with the first widgets; do not retrofit it.
- **Docking:** the toolkit provides a generic docking widget. The app owns the layout model
  (`DockLayout`, in `zonus-app-core`).

## Dependencies (decided 2026-10-19)

Beyond winit, wgpu, taffy and accesskit:

| need | crate | note |
|---|---|---|
| SVG icons | `resvg` 0.48 | default features off: no text, no system fonts, no embedded raster images. Its `tiny-skia` (BSD-3-Clause) shares `png` 0.18 |
| raster images | `png` 0.18 | PNG only. The `image` crate was declined |
| text | `parley` 0.12, `swash` 0.2.10 | on the agreed list. `fontique` (parley's font database) is named directly only to switch on `fontconfig-dlopen` |
| UI font | Inter, variable (SIL OFL 1.1) | decided 2026-10-19: bundled as the default font; system fonts are the fallback |
| native child views (macOS only) | `objc2` 0.6.5, `objc2-app-kit` 0.3.2, `objc2-foundation` 0.3.2, `objc2-quartz-core` 0.3.2 | in the winit adapter; the first two on the agreed list, the other two the same family (geometry, the clipping layer), agreed 2026-10-19 |
| theme files | `serde_json` 1.0.154 | on the agreed list (already agreed for themes in the P5 brief); in `zonus-ui`, used through `Value` only, no `serde` derive |
| the OS appearance on Linux | `zbus` 5.19 | already in the tree through `accesskit_unix`, with the same features; the adapter names it directly (Linux and the BSDs only) and adds `blocking-api`, which pulls in no crate |
| file dialogs | `rfd` 0.17.2 (MIT) | on the agreed list; in the winit adapter, agreed 2026-10-19. Default features: the XDG portal over `libdbus-1` loaded at run time (zenity as its fallback) and Wayland, so no GTK. Every crate it pulls in was already in the lockfile |
| AccessKit's platform adapters | `accesskit_macos` 0.27.1, `accesskit_windows` 0.35.1, `accesskit_unix` 0.24.0 | named directly since winit 0.31 (2026-10-21): they were in the tree through `accesskit_winit` already, at these versions and features |
| device editor stand-in (gallery, macOS only) | `baseview` 0.4.1, `wgpu` 30 | on the agreed list (editor windows); the gallery's native child view, as the spike's |

## Dropped from the agreed list (decided 2026-10-19)

| need | crate | decision |
|---|---|---|
| native menus | `muda` 0.21.2 | not used: menus are drawn by the toolkit on every platform (the user's choice when step 8 began). `muda` needs GTK on Linux; the cost of drawing them is that a menu goes under a native child view, as every toolkit popup does, and macOS has no system menu bar beyond winit's default |
