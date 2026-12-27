# Vendored crates

## `winit-appkit` 0.31.0-beta.3 (Apache-2.0, `winit-appkit/LICENSE`)

winit's macOS backend, unchanged from crates.io except for two changes, marked `ZONUS PATCH`: the
fix below, in `winit-appkit/src/app_state.rs`, and sharp custom cursors (at the end). It is used through `[patch.crates-io]` in the root `Cargo.toml`;
a `[patch]` applies only in the root workspace, so every workspace that builds `zonus-ui-winit`
(Zonus's `rs/Cargo.toml`) names it too, with the same path through its `.deps/zonus-ui`.

**The defect** (winit issue rust-windowing/winit#3992, open; still on winit `master` 09f3ea32,
2026-10-24). A nested run loop started from inside an event handler -- a modal panel
(`NSOpenPanel::runModal`, `NSAlert`) opened from a menu choice or a key, or a drag-tracking session
(a file dragged from Finder over a window, `-[NSRunLoop runUntilDate:]`) -- runs the main run
loop's sources and queued blocks re-entrantly. Two of them called the handler there, which
panics: "tried to handle event while another event is currently being handled".

1. `EventLoopProxy`'s run-loop source is in the common modes, so it fires inside a modal panel's
   loop: any thread that woke the loop while a file panel or an alert was up crashed the app
   (AccessKit's handlers, a MIDI input thread, the Zonus GUI tests' probe).
2. `maybe_queue_with_handler` queues an event AppKit reports while the handler is in use as a
   block in the default mode; a nested loop in the default mode (drag tracking) runs it. (Modal
   panels run in their own mode, which the queue leaves out since winit #1779.)

**The fix** (v0.38.0; v0.35.0 had covered the first path only). A call that arrives while the
handler is in use is kept (`DeferredCalls` in `app_state.rs`) and made, in order, once the outer
handler has returned (`with_handler` drains them); several proxy wake-ups are delivered as one.
As they may come after `about_to_wait`, the run loop is woken afterwards, so another pass follows
and the app still hears `about_to_wait` last before it waits. The same change, ported to winit
`master`, is prepared locally as an upstream pull request (not sent; the user decides).

**Proof.** `crates/zonus-ui-winit/tests/modal_wake.rs` (path 1: wakes from another thread during a
nested loop in the modal panel mode) and `nested_loop_queue.rs` (path 2: a resize queued, then a
nested loop in the default mode) both panic with the crates.io `winit-appkit` and pass with this
copy.

**When it goes.** Drop this copy and the `[patch]` entries once winit ships the fix (or when
`winit` moves past 0.31.0-beta.3: the patch must match the pinned version exactly, or cargo ignores
it with a warning).

**Custom cursors at the screen's scale** (v0.44.0, the user's choice over a 1x picture). crates.io
makes each pixel of a custom cursor's picture a point (`cursor_from_image` in
`winit-appkit/src/cursor.rs`), so a 2x picture showed twice its size and a 1x one blurry on a
Retina screen. The patch reads the pixels at the main screen's backing scale, as Windows and X11
read them as device pixels: zonus-ui's drawn cursors (`CursorIcon::AddPoint`, `RemovePoint`) are
made at the window's scale and come out sharp at their size. When this copy goes, the drawn
cursors need another way to be sharp on macOS (an `NSCursor` of their own, or the fix upstream).
