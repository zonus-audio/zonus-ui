# bench

The bench: the scenario of the GUI spike (the private prototypes that compared GUI toolkits before
this one was written) run on zonus-ui, measured the way the spike measured its candidates, so the
toolkit's numbers compare with the spike's own. `cand-own` was the spike's candidate with a toolkit of
its own, the starting point of zonus-ui.

| crate | what |
|---|---|
| `harness/` | the spike's toolkit-independent harness: synthetic project (64 tracks × 32 clips over 256 sources, peaks generated from a seed), fake engine, mini box-graph, scenario script, recorder |
| `timeline-wgpu/` | the spike's shared timeline renderer, wgpu 30 only |
| `zonus-ui-bench/` | the spike's scenario on zonus-ui: what `cand-own` drew, from the toolkit's widgets, the timeline renderer as a GPU surface, the spike's recorder on the adapter's frame hooks |

The harness and the renderer are **copies** of the spike's code (decided 2026-10-19: copied rather than a
path or git dependency, so the repository builds alone and the Docker smoke test needs nothing
else). They are kept as the spike had them, so the bench measures what the spike measured; the
Zonus timeline of P6 replaces them. What changed:

- `timeline-wgpu`: the wgpu 27 module and the `wgpu27`/`wgpu30` features are gone; the module is
  still `timeline_wgpu::v30`.
- `harness`: two lints of this workspace's clippy, both without changing a value: a hex literal's
  digit groups (`0xE461_4E` → `0x00E4_614E`) and parentheses around a product the operator
  precedence already bound (`seed ^ ((s + 1) * k)`).
- `harness`'s test `meters_fall_to_exactly_zero_after_stop` waits up to 10 s for zero instead of
  sleeping 4 s: in the Docker smoke test the engine thread was starved, and the fall (about 3 s of
  blocks, missed blocks not caught up) was not over after 4 s. The engine is unchanged.
- `harness`'s test `thread_clock_counts_work_not_sleep` spins until the thread's clock has counted
  60 ms (at most 5 s) instead of for 100 ms of wall time, which a preempted thread in Docker
  turned into 53 ms of CPU. The clock is unchanged.
- The doc comments at the top of both say where they come from.

They are not part of the toolkit: no toolkit crate depends on them.

## The bench app

`zonus-ui-bench` builds the window `cand-own` drew: 64 track headers (a name, mute and solo, a
meter) beside the timeline, a splitter, a mixer of 64 strips (a fader and a meter). The timeline
is a `SurfaceView` whose painter is the spike's `TimelineRenderer`, on the toolkit's device; the
clip names are a widget over it, laid out once before the run and placed at every paint. Every
wake-up (`App::idle`) ticks the scenario and marks only what changed: the surface for the view,
the playhead or the graph; the names when the view or the graph moved; the meters through their
`MeterSource`s, which read only while the engine's levels move and for the toolkit meter's own
fall after. The recorder's frame begins when the drawable is in hand and ends after the submit
(`App::frame`), as in `cand-own`.

The window goes to the display with the most pixels and is maximized once visible, as the spike's
runs were. A measured run takes 60 s; keep the screen unlocked and the window in front:

```bash
cargo run --release -p zonus-ui-bench                     # writes results/zonus-ui-<time>.json, prints each phase
SPIKE_SPEED=10 cargo run --release -p zonus-ui-bench      # a 6 s dry run; the report marks it as not a measurement
cargo run --release -p zonus-ui-bench -- --snapshot out.ppm   # the window headless, scale 2
```

The JSON is the spike's, so the spike's `report` tool (not published)
puts it beside the candidates. The spike's figures for `cand-own` on the same
5K display: UI CPU a frame 0.56–0.6 / 1.1 ms (median / worst)
while playing, 2.5–2.9 ms worst in scroll, zoom and edit, 0–2 missed frames.

## One frame queued, against two (2026-10-23)

The adapter's default went from two frames queued to the display to one (`DEFAULT_FRAME_LATENCY`).
Three valid runs each (every phase 718–779 presents; two more runs with two frames had phases
with 0 presents and were not counted), the same display and machine as below:

| | one frame | two frames |
|---|---:|---:|
| UI CPU a frame while playing, worst | 1.45–1.55 ms | 1.33–1.59 ms |
| worst UI CPU a frame, zoom | 2.17–3.66 ms | 1.80–4.47 ms |
| missed frames a run, all phases | 1–2 | 0–1 |

The CPU a frame does not change (its spread is the runs'); one frame queued misses a frame or two
more a minute, inside the 0–2 the spike measured for `cand-own`, for a picture a vsync nearer the
pointer.

## Measured (2026-10-20)

Two runs, release, on the display the spike measured on (MSI 5K, winit's "Monitor #28849",
5120x2880, scale 2, 60 Hz, window maximized), Apple M3 Max, Metal. The spike's `cand-own` for
comparison. UI CPU is the UI thread's CPU between `frame_begin` and `frame_end`.

| | zonus-ui (2 runs) | spike `cand-own` |
|---|---:|---:|
| process CPU, playing untouched | 13.8–14.5 % | 12.5–13.2 % |
| UI CPU a frame while playing, median / worst | 1.00–1.09 / 1.81–1.94 ms | 0.56–0.6 / 1.1–1.13 ms |
| worst UI CPU a frame, scroll | 2.69–2.72 ms | |
| worst UI CPU a frame, zoom | 5.11–6.05 ms | |
| worst UI CPU a frame, edit | 2.75–3.65 ms | |
| worst UI CPU a frame, scroll + zoom + edit | **5.11–6.05 ms** | **2.5–2.9 ms** |
| missed frames, playing / scroll / zoom | 0 / 0–1 / 0 | 0 / 0 / 0 (0–2 over the three) |
| stopped, untouched | 0 frames, 0.0–0.05 % | 0 frames, 0.1 % |

Within the brief's budget (a worst frame of 8 ms), but **not within the spike's own figures**:
the median while playing is about 1.8 times `cand-own`'s, and the worst frame of zoom about twice
the worst `cand-own` had anywhere.

Where the time goes (a third run with `ZONUS_UI_TRACE=1`, which itself costs time, so its numbers
only compare with each other): of 2,402 frames, 991 rebuilt the renderer's whole instance list
and uploaded it again (about 0.9 MB), median 1.7 ms and at most 5.0 ms; the 1,411 frames that
rewrote ranges in place took median 1.1 ms and at most 2.6 ms. A rebuild happens whenever a
widget's primitive count changes: the clip names do on every zoom and scroll frame where a name
appears or goes. The in-place frames repaint two widgets (the surface's view and the names) and
still cost about 1 ms, which is the toolkit's fixed cost of a frame over 900 widgets (the passes,
128 meters' animation frames); `cand-own` had none of that. Neither is the timeline renderer's
cost, which both share.

## After the renderer work (2026-10-20)

Three changes, each from a profile or a trace of the bench: a widget's range has room to spare, so
a changed primitive count is rewritten in place (991 rebuilds became 3); changed spans are
uploaded apart through a staging belt, merged within 64 instances (300 kB a frame of meters became
about 60 kB); text paints its layout's shared glyph runs, and the glyph atlas hashes faster.
Three runs, same display and machine:

| | zonus-ui, runs 1–2 | run 3 | spike `cand-own` |
|---|---:|---:|---:|
| process CPU, playing untouched | 10.0–11.5 % | 11.0 % | 12.5–13.2 % |
| UI CPU a frame while playing, median / worst | 0.60–0.75 / 1.38–1.45 ms | 0.68 / 1.41 ms | 0.56–0.6 / 1.1–1.13 ms |
| worst UI CPU a frame, scroll / zoom / edit | 1.22–1.43 / 2.01–2.56 / 1.59–1.66 ms | 1.77 / 4.19 / 2.09 ms | |
| worst over scroll + zoom + edit | **2.01–2.56 ms** | **4.19 ms** | **2.5–2.9 ms** |
| missed frames, playing / scroll / zoom | 0–2 / 0–1 / 0 | 0 / 4 / 0 | 0 / 0 / 0 (0–2 over the three) |
| stopped, untouched | 0 frames | 0 frames | 0 frames, 0.1 % |

Runs 1 and 2 are within the spike's worst-frame figures for scroll, zoom and edit, and under its
process CPU; run 3 is not, and its edit median (1.39 ms against 0.33–0.36) says the machine was
busier then, not the toolkit slower: the code was the same. The spike measured under its
`measure.sh` lock on a quiet machine; these runs had no such lock (one more run, with the screen
locked, drew nothing and is not counted). While playing, the median is about the spike's and the
worst about 0.3 ms over it. Before this work the table above (two runs) had the zoom's worst at
5.1–6.1 ms and the playing median at 1.0 ms.

Differences from `cand-own` that the numbers may show: the toolkit's meters have their own
ballistics (they fall and hold for about 4 s after the engine stops, where `cand-own` showed the
engine's level as it was), and the clip names are text the toolkit lays out and places itself,
where `cand-own` prepared glyphon layers.
