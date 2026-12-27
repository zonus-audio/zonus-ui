# Checks on macOS

What has to be seen on a real Mac, split into what a script does and what only a
person can judge.

## Automated: `scripts/macos-checks.sh`

It builds the gallery and `galleryctl` (`scripts/macos/galleryctl.swift`), starts the gallery and
drives it through the macOS Accessibility API, the same tree VoiceOver reads, and synthetic input.
The screen must be unlocked, and the pointer and keyboard left alone for about a minute. The
terminal needs the Accessibility and Screen Recording permissions (System Settings, Privacy &
Security). Each check prints PASS or FAIL with what it saw:

| check | how |
|---|---|
| tree | the main window's AX tree has the gallery's controls; FINDINGS lists what VoiceOver would read without a name |
| AXPress | a button pressed through the AX API, as VoiceOver's VO-Space does |
| shortcuts | ⌘M and ⌘B, as key presses |
| Tab + Space | the keyboard moves the focus to a button and presses it |
| typing | "Čaj s medom" typed into the note field and committed with Return |
| wheel | three notches over the lanes scroll them |
| UI scale | ⌘= and ⌘0; skipped on a layout other than US, where those keys type other characters |
| theme combo | the combo's drawn menu, found through AX, chooses High Contrast |
| editor in its panel | the `baseview` stand-in's orange sits exactly where the toolkit placed its host (a screenshot against the trace) |
| editor hides behind a tab | another tab of its group chosen: the orange is gone |
| editor follows a divider | the divider dragged left: the orange's left edge moves with it |
| menu over the editor | the Presets menu opened down into the editor: on a popup window of its own, at a level above its window's, the item's place not the editor's orange; Wide chosen, the window gone |
| drag between windows | a clip dragged from the main window's lanes onto the dock's bin, the windows side by side |
| editor floats with its panel | ↗: the panel in a window of its own, the orange inside it |
| float opens beside, on top | that window opened right of the second window (`WindowSpec::at`), kept on the screen's work area (`Shell::work_area_at`, `Rect::kept_inside`), on a window-server layer above it (`always_on_top`) |
| float moved by its header | the frameless float window dragged by its header's background (`EventCtx::move_window`) |
| float resized by its edge | its right edge dragged out (AppKit's own edges of a borderless window) |
| float pin | the pin (an `AXCheckBox`, as AccessKit gives a toggled button) pressed through AX takes the window down to the ordinary layer and back |
| screen overlay | a cable pulled from the "Send cable" socket onto the desktop beside the window, three times in a row: each time a layer per screen at level 25 while it is held, the cable's pixels there, none after the release (v0.15.0 showed it on every other pull only) |
| file dialog | the platform's dialog opens modal and Escape cancels it |
| no panic | the gallery's log |

A check waits for what it expects to see (a log line, an AX element, a window's frame or layer,
pixels), asked every 50 ms with a timeout, never for a fixed time; `galleryctl` reads an element's
attributes in one AX request and pauses 30 ms within a click or a key; a drag keeps its 25 ms
steps (faster, the drag between windows misses the bin). A run takes about 50 s, 174 s before (2026-10-23).

Most of what is left is the toolkit's: while the gallery animates (the dock's indeterminate
progress bar, the meters), every AX request waits about a frame, and an AX tree of 200 elements
takes 3 s instead of 0.1 s (with one request per attribute, 21 s; with the meters running, 40 s).
VoiceOver over a playing Zonus would be as slow. This is open.

Its first run (2026-10-20) found a crash: with the AX API active, moving a widget to another
parent sent it to AccessKit without that parent, and the gallery panicked. Fixed; the testkit's
`live_access` now applies every update as the adapters do.

## By hand

Steps for what a script cannot judge. Start the gallery with `cargo run --release -p
zonus-ui-gallery`.

**VoiceOver** (⌘F5 turns it on and off):

1. Move through the main window with VO-→ (Control-Option-Right). Every control should be read
   with its name and role: the three buttons, "Track 1", the tempo, the note field, the theme
   combo, the meter ceiling slider, the meters, the lanes.
2. Press "Start meters" with VO-Space; the meters move, and VoiceOver reads a meter's level when
   the cursor is on it.
3. Open the second window, move into the dock: the tab groups, their tabs (selected or not), the
   Float and Close buttons, the controls of the "Controls" tab.
4. From the automated tree, to listen for: every control now has a name (the meters "Meter 1" to
   "Meter 32", "Theme", "Tempo", "Sample rate", the lists "Track names" and "Lanes"); "Track 1" is
   a button described "Rename"; a lane is one row, "Track 3 lane, 4 clips", its clips not in the
   tree (they are drawn). Still `AXUnknown`: the two scroll views, as AccessKit for macOS maps a
   scroll view; the dock's tab groups have no name. Say what VoiceOver actually does with each.

**The native editor stand-in** (step 11), beyond what the script does: resize the second window
and drag the divider the other way; dock the Editor panel into another group, then float it and
dock it back; the orange always fills exactly its panel and never paints over a neighbour.

**Scrolling with the trackpad**: two-finger scroll over the lanes, and let it coast; the headers
follow; Shift with the wheel scrolls sideways; drag the scrollbar thumb and the zoom grips at its
ends. Momentum is what the script cannot make.

**The app's icon**: while the gallery runs, the Dock (and ⌘-Tab) shows its icon, the cream knob
with a blue arc around a Z, the same size as its neighbours, not a blank or the generic
executable's. Seen by the person on 2026-10-22 (`v0.11.0`).

**Show in the file manager**: the gallery's File menu, "Show the Gallery's File": Finder opens
on the folder of the gallery's binary with the binary selected (the log says `reveal: Ok(())`).
`cargo test -p zonus-ui-winit -- --ignored reveal` opens two Finder windows, one with
"dark theme.json" selected, one on its folder. On Windows and Linux at P7.

**An input method**: add Pinyin (or any IME with a candidate window) in System Settings, type into
the note field; the candidate window sits at the caret, and the composed text lands once.

**Following the system**: with the gallery open, switch System Settings ▸ Appearance between Light
and Dark; the gallery follows (Light, Dark) until a theme is chosen in its combo. In the dock's
Controls, "Follow the system" turns it back on.

**A user theme**: Controls ▸ "Load a theme…", pick a JSON file (start from
`crates/zonus-ui-gallery/themes/light.json`, change a colour); the gallery switches to it and the
terminal lists what the file got wrong and which contrast pairs it fails.

**The file dialog**: Controls ▸ "Open files…", pick two audio files; the terminal prints their
paths.

**A device editor's file dialog**: in Zonus, open FM Six's editor, its Presets ▸ "Load .syx"; the
open panel comes up attached to the editor's window, the app keeps playing and redrawing while it is
open (the dialog does not block the host), and a chosen bank appears in the browser's Imported
category ("bank.syx: 32 voices" in the status line). Cancelling changes nothing.

**The UI scale on your layout**: on Slovak QWERTY, ⌘= and ⌘0 are where the US layout has them,
but those keys type other characters there, and the gallery binds them by character. Compare with
a native app (⌘0 in Safari) to see what macOS users of the layout expect.
