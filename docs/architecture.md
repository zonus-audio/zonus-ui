# zonus-ui architecture

**Status:** rows 1 (core architecture, with the winit adapter and the gallery), 2 (layout on
taffy), 3 (drawing primitives, images and icons), 4 (text), 5 (text field, IME, in-place
editing) and 6 (keyboard navigation and shortcuts) landed 2026-10-19, with the theme mechanism of
step 13 brought forward. What the toolkit
builds on is in [foundations.md](foundations.md).

## Progress

| # | step | state |
|---|---|---|
| 1 | core: arena, widget trait, routing, capture, hover, cursors, invalidation, timers, frame scheduler | **done**, with the winit adapter, the renderer and the gallery |
| 2 | layout on `taffy`, incremental relayout | **done**: flex, grid and block over the arena, measured leaves, pixel snapping |
| 3 | drawing primitives, clip stack, images, icons | **done**: SDF rounded rectangles, borders, gradients, shadows, clip stack; PNG images and SVG icons through a texture atlas |
| 4 | text: parley + own glyph atlas | **done**: bundled Inter, parley layout, `Label`, glyphs rasterised by swash into the atlas |
| 5 | text field, IME, in-place editing | **done**: keys and focus (the minimum, ahead of step 6), `TextField`, the in-place gesture, `NumberEntry`, the winit adapter's keys, IME and clipboard |
| 6 | focus, keyboard navigation, shortcuts | **done**: Tab order, the focus ring when the keyboard moved the focus, AccessKit focus, `Shortcut` and `ShortcutMap`, unhandled keys to the app |
| 7 | scrolling, synced viewports | **done**: `ScrollBar` with the zoom grips of the C++ `ZoomScrollBar`, `ScrollView` (wheel, trackpad and its momentum, chaining, keys, bars only where needed), synced views with one range, `VirtualList` |
| 8 | popups, tooltips, native menus | **done**, with menus drawn by the toolkit instead of native ones (the user's decision): the popup layer (placement with flipping, light dismiss, Escape, focus hand-back, owners), tooltips, `Menu` with submenus, keys and press-drag-release |
| 9 | drag and drop | **done**: sources start drags, targets accept with an effect (move, copy with the platform's modifier), drop and end, Escape cancels, a preview follows; across our windows by their screen positions or by the window a move comes from |
| 10 | docking widget | **done**: `Dock` renders an app-owned tree (splits, tab groups, central leaf), keeps panels alive across rebuilds and windows, reports `DockAction`s: tabs, live divider drags, drops on zones and walls (across windows), close, float |
| 11 | native child views (macOS) | **done** (in code; the live check on macOS is the user's): `NativeHost` marks a place, the `Ui` reports its window, place and visible part as they change, the winit adapter moves, clips, hides and carries the native view across windows; a `baseview` editor stand-in in the gallery's dock |
| 12 | widget catalogue | ✅ buttons; value controls (slider, fader, knob, meter); choices and lists (combo, list, tree, table, tabs); progress, the colour picker and file dialogs |
| 13 | themes: tokens and styles with states, run-time switching, theme files, contrast checks, following the OS | ✅ tokens with states, switching, theme files with fallback, WCAG contrast checks, the gallery's Dark, Light and High Contrast, a user theme, following the OS, the global UI scale. Zonus's own token set waits for the app's widgets (decided 2026-10-19) |
| 14 | test tooling: snapshots, input simulation, AccessKit queries | ✅ `zonus-ui-testkit`: a `Harness` on a virtual clock with simulated input, AccessKit queries and tree outlines, text and image snapshots against committed references; the gallery in each built-in theme is one |
| 15 | `timeline-wgpu` as a toolkit surface | 🚧 GPU surfaces (`SurfaceView`, `SurfacePainter`, drawn in paint order); the spike's harness and timeline renderer as bench crates; `zonus-ui-bench` measured on the 5K after the renderer work: worst over scroll, zoom and edit 2.0–2.6 ms in two runs (spike 2.5–2.9), 4.2 in a busier third; playing 0.6–0.75 / 1.4 ms median / worst (spike 0.6 / 1.1). See `bench/README.md` |

## Crates

| crate | what | depends on |
|---|---|---|
| `zonus-ui` | the core: tree, routing, invalidation, layout, timers, display lists, AccessKit nodes, image decoding and SVG rasterising, fonts and text layout. No window, no GPU, no clock | `accesskit`, `taffy`, `png`, `resvg`, `parley` |
| `zonus-ui-wgpu` | the renderer: `Gpu` (one device for every window, the timeline and the editors), `WindowRenderer`, `Snapshot`, the atlas with glyph rasterising | core, `wgpu`, `swash` |
| `zonus-ui-raster` | the CPU renderer: `Rasterizer::render` draws a window's display lists into a pixel buffer the caller owns (any stride, R G B A or B G R A, straight alpha), the wgpu shader's shapes ported function for function, glyphs from swash, images sampled as the atlas's sampler reads them; no GPU. For a picture a host shows as pixels (a device's mini view) | core, `swash` |
| `zonus-ui-baseview` | a toolkit window inside a `baseview` child window, for a device editor in its host's parent view: `Editor::open(parent, size, app)`, the `EditorApp` it runs, input translated from baseview's, drawn by the wgpu renderer on a GPU of its own over the window's theme's background (`EditorApp::background` overrides it); `pick_file` / `save_file`, the platform's dialog attached to the editor's window and not blocking the host (`PendingFile`, polled from the app) | core, renderer, `baseview`, `rfd` |
| `zonus-ui-winit` | the app's platform adapter: `run(App)`, windows, input, cursor, frame scheduling, files dragged in, AccessKit's platform adapters | core, renderer, `winit` |
| `zonus-ui-gallery` | the gallery app; grows with every step | all three |
| `zonus-ui-testkit` | test tooling: `Harness`, a window on a virtual clock with simulated input; AccessKit queries; text and image snapshots (a dev-dependency of the core's and the gallery's tests, and later of the app's and the editors') | core, `png` |

The device editors will get a `baseview` adapter beside the winit one (P9); both share the core
and the renderer.

`bench/` holds what the step 15 bench needs and the toolkit does not: the GUI spike's `harness`
(synthetic project, fake engine, scenario script, recorder) and its `timeline-wgpu` renderer
(wgpu 30), copied from the spike and kept as they were, so the bench measures
what the spike measured (`bench/README.md` lists the few changes). No toolkit crate depends on
them; the Zonus timeline of P6 replaces them.

## Shape

```mermaid
flowchart LR
    OS["platform adapter<br/>(winit for the app,<br/>baseview for editors)"] -- "PointerEvent, resize,<br/>access actions, now" --> UI["Ui"]
    UI -- "on_pointer, on_hover,<br/>on_timer, on_anim_frame,<br/>on_access" --> W["widgets"]
    W -- "submit(action)" --> UI
    UI -- "take_actions" --> APP["app (zonus-app-core)"]
    APP -- "with_widget(id, ...)" --> W
    UI -- "frame(): FrameReport<br/>damage, repainted, moved" --> R["renderer"]
    UI -- "access_update()" --> AK["AccessKit adapter"]
```

- **One `Ui` holds every window of a process** in one arena, each window with its own root. Ids
  therefore stay valid when a panel moves to another window (docking, step 10). A device editor
  has its own `Ui`.
- **The core has no window, no GPU and no clock.** Event types are the toolkit's own, because the
  app runs on winit and the device editors in a `baseview` window. Every call that needs the time
  takes `now`, so the tests run on a made-up clock.
- **The toolkit knows nothing about Zonus.** A widget reports what the user did with
  `WidgetCtx::submit`; the app collects the actions with `Ui::take_actions` and answers by changing
  widgets through `Ui::with_widget`. This is the "views render and delegate" rule of the app.

## The arena

`Tree` is a slot vector with a generation per slot. A `WidgetId` is (index, generation), so an id
of a removed widget never reaches the widget that reused its slot. The same pair is the AccessKit
`NodeId`.

The tree, not the widget, owns everything structural: parent, children, the origin and size
the layout gave, the window rectangle and clip, the invalidation flags, the display list, the
cursor and the hover flag. A widget owns only its behaviour and data.

Each node stores its widget as `Option<Box<dyn Widget>>`. To call a widget, a pass takes it out
of its node, gives it a context that borrows the rest of the tree mutably, and puts it back. A
re-entrant call on a widget that is running finds `None` and is skipped. This is how a
container's `layout` can lay out its children recursively without unsafe code.

**Removal is deferred** to the end of the running dispatch or pass. Removing a widget drops its
subtree, its timers and animation requests, its place in the hover path and the capture, and
damages the hole it leaves.

## Invalidation and the frame

A widget asks for work through its context: `request_layout`, `request_paint`, `request_access`,
`request_anim_frame`, `start_timer`. A request sets the node's flag and a `subtree_*` flag on every
ancestor, stopping at the first that already has it. A burst of requests therefore costs
O(depth) once. Each pass descends only into branches with the `subtree_*` flag set, so **an idle
window costs nothing**: `needs_frame` is false, `next_deadline` is `None`, and the event loop
sleeps. This is the property the spike measured (0 frames and 0.1 % CPU when stopped).

`Ui::frame(window, now)` runs, in order:

1. **Animation frames.** Every widget that asked gets `on_anim_frame` once, with the time since the
   window's previous animation frame (zero after an idle frame). It asks again to keep animating.
2. **Layout**, only if something asked (see "Layout" below). A child is laid out again only if
   its size changed or it asked. A child that only moved keeps its layout and its display list;
   a child whose size changed is repainted, since a display list is drawn for a size. A child the
   parent did not place still gets its own layout, at its current size, so a request is never
   left pending (that would mean a frame on every loop turn).
3. **Geometry.** Window rectangles and clips are recomputed from the origins. A node whose
   rectangle or clips changed is reported as `moved`, damaged where it painted and where it now
   paints, and its AccessKit bounds are marked stale.
4. **Paint.** Every widget that asked records its display list again, in its own coordinates. The
   area it painted before and the area it paints now are damaged.

Steps 2 and 3 also run on their own, `Ui::layout(window, now)` (v0.43.0), and the winit adapter
runs them before each frame, gives the app what the widgets submitted from `layout`, and only then
paints (up to three rounds). A panel that tells the app its size from `layout`, for the app to lay
its content out for (Zonus's mixer, arrangement, piano roll and send list), is answered in the same
frame: painted in one go, each frame showed the content laid out for the size before, and during a
live resize, one frame a step, it stayed a step late (the user, 2026-10-24: the mixer's items
jumped as its height changed, on any resize). What the early layout moved is in the frame's report.

**Two clips per widget.** `clip` is the widget's rectangle cut by every ancestor's rectangle. Input
is routed by it, so a widget is never hit outside its parents. `paint_clip` cuts what the widget
paints. It is the window, cut by the rectangles of the ancestors whose `Widget::clips_children` is
true (a scroll view, `Container::clipping`). By default painting overflows, as with CSS
`overflow: visible`, so a button's shadow can fall outside its row. A widget keeps its own content
inside its rectangle with `push_clip`. `painted`, the display list's bounds cut by `paint_clip`,
is what gets damaged.

`FrameReport` gives the renderer the damage, the repainted and the moved widgets, and whether
widgets were added or removed. The renderer keeps the spike's scheme: each widget's primitives
live at a fixed range of one buffer, and a frame uploads only the changed ranges. Display lists
are local, so a move (layout, scrolling) is a rewrite of positions, not a repaint.

**Damage is a list of rectangles, never their bounding box.** A rectangle is dropped only when
another one already covers it. With one bounding box, a meter
in one corner and the playhead in another would repaint everything between them.

## Layout

A widget places its children in one of two ways:

- **itself**, the default: `Widget::layout(ctx, size)` calls `LayoutCtx::place_child` with a
  rectangle per child. This is for surfaces with their own geometry: the arrangement's lanes, the
  mixer's strips, overlays;
- **through taffy**, when `Widget::layout_with_taffy` is true (the toolkit's `Container`, or any
  widget that wants it). The widget's `taffy::Style` (flex, grid or block, with padding, gaps,
  alignment) places the children, each by its own style (size, min and max, flex-grow, margins,
  grid placement). Styles are set with `Ui::set_style`, `Ui::add_child_styled` or
  `WidgetCtx::set_style`.

Either way a widget reads where its children were laid out, in its own coordinates, with
`child_rect(child)` (`None` for a widget that is not its child) from every context: events,
layout and paint, which reads the tree while the widget is taken out of its node (v0.33.0, lane
I: a toolbar edited in place finds the item under a press and paints the insertion marker at
the items' midpoints).

**taffy runs over the arena itself** (`layout.rs` implements taffy's low-level traits for it), so
there is no second tree to keep in step. A node gets its taffy data (style, cache, computed
layout) only when it first takes part in a taffy layout, so the widgets that lay out their
children themselves pay nothing.

**Regions.** A run of nested taffy containers is one *region*. taffy computes it in one call from
its root, the container whose parent is not one, and then every node of the region is placed. A
widget inside a region that lays out its own children is a leaf to taffy: its size comes from
`Widget::measure(known, available)`, and once placed it gets its own `layout`.

**Incremental relayout.** `request_layout` (and adding or removing a child, or a new style) clears
the taffy cache of the widget and of every taffy container above it, up to the region's root, and
marks them for layout. A container that lays out its children itself stops the climb, because it
decides their sizes. Everything else in the region answers from the cache: in the tests, a leaf
that grows moves its sibling, and the sibling is neither measured again nor repainted. Two
regions side by side never touch each other.

**Pixel snapping.** Every edge taffy computes is snapped to the window's physical pixel grid,
relative to its container. Edges then abut exactly: three equal thirds of 100 px at scale 2 land
on the 0.5 px grid with no gap and end at 100 (a test checks it). Rectangles a widget places
itself are used as given.

**Not supported: absolute positioning.** taffy hoists such a box to a containing block that need
not be its parent, while the tree keeps every child relative to its parent. Overlays are
widgets that place their children themselves; popups get their own layer with step 8.

## Scrolling

`ScrollView` shows part of its first child, the content, and scrolls it.

- **Scrolling moves, it does not repaint.** The content is placed at the negative offset. The
  geometry pass moves it with its descendants and damages where they were and are; only the bars
  repaint. A scroll asks for `request_arrange` (place the children again; the view's own size is
  unchanged), so no taffy region above lays out again.
- **The content is measured, not stretched.** The view measures its content with unbounded space
  (`LayoutCtx::measure_child`, which asks taffy for a container and `Widget::measure` for a leaf),
  and places it at least as large as the visible area. A view says `Widget::sizes_from_children`:
  a content that asks for layout lays the view out again, where a widget that places its children
  itself would otherwise stop the climb. The climb ends at the view: its own size does not follow
  the content.
- **Bars only where needed.** Each takes `scroll.size` from the visible area, and one can call for
  the other: a vertical bar narrows the view, which may then need a horizontal one. A small square
  fills the corner where both meet, or the content would show through. `without_bar(axis)` hides a
  bar and keeps the scrolling.
- **Wheels and trackpads.** A notch scrolls `scroll.line` (40 px in the neutral theme); a trackpad
  or high-resolution wheel scrolls by its pixels. Shift turns a vertical wheel sideways. **A view
  that cannot move further does not take the event**, so it bubbles on to the scroll view around
  it (chaining). **Momentum**: winit on macOS delivers the OS's momentum events as ordinary
  pixel deltas (its `view.rs` takes the phase from `momentumPhase`), so momentum scrolls with no
  code of ours, but cannot be told from a finger. Not done: latching a gesture to the view it
  started in, as macOS does; today a fling that reaches the inner view's end goes on to the outer
  one.
- **Keys.** PageUp/PageDown (the visible height), Home/End and the arrows (a line) scroll when
  nothing inside takes them. The view accepts the focus, as a browser's scrollable region does.
- **Synced views** (`synced(group, axis)`) share one offset along that axis and one range: the
  largest of the members'. The group lives in the `Ui`, by name and axis; a scroll lays every
  member out at the new offset. The shared range is what keeps them aligned when only one has a
  horizontal bar: that one sees 12 px less and needs the larger range, and without it the others
  stop short and the content slides apart. This is the arrangement's lanes beside the track
  headers.
- **App-driven offsets.** `ScrollView::set_offset` takes an offset beyond the current range and
  lets the next layout clamp it, because a zoom widens the content and moves the offset in the
  same breath, before any layout knows the new width.

`ScrollBar` reports and never applies (`ScrollBarAction::Scrolled`, `Zoom`). Dragging the thumb
scrolls, a click on the track pages. **With zoom grips** (horizontal bars, `with_zoom_grips`), the
rules of the C++ app's `ZoomScrollBar` hold: a grip
is 9 px at each thumb end; dragging one moves that edge of the visible range, the other edge held
(`anchor_start`); each drag event asks for the factor that would put the edge under the pointer,
clamped to 0.75..1.35, so the gesture eases to the pointer; a thumb under three grips' width is all
scroll; nothing to scroll means no thumb and no grip. Its geometry tests are the C++ ones'. The view
passes `Zoom` to the app, which owns what a zoom means; the gallery's answer is the pattern.

`VirtualList` (rows of one height) is as tall as all its rows but makes a row widget only when the
row comes into view, one spare on each side, and removes it when it leaves. The view tells it what
is visible through `Widget::visible_area_changed` before placing it. Removals asked for during the
layout pass do not lay the parent out again (it is placing its children right then), so a scroll
settles in one frame, rows made and removed included (a test checks it).

## Popups, tooltips and menus

**The window's frame.** Every window's top node is the toolkit's own `Frame`, holding the app's
root (what `Ui::root` returns) and, above it, the popup `Layer`. Popups are the layer's children,
so hit testing, paint order, Tab and the frame passes cover them with no special case. Neither
node shows up in a `FrameReport`. To assistive technologies the frame is the window (see
Accessibility), and the layer is a generic container they see through. Keys with no focus still go
to the app's root alone.

**Popups** (`WidgetCtx::open_popup`, `Ui::open_popup`; `popup.rs`):

- a popup is as big as its content (measured, so `request_layout` resizes it) and sits beside an
  anchor: `Below` (a drop-down), `Above`, `Right` (a submenu), `Left`, or `At` (a context menu at
  the pointer, flipping left and up). Where it does not fit it flips to the other side if that
  fits, or if neither does and the other side has more room, as macOS does; then it is moved
  inside its **room**: the window, or the monitor's work area around it where the adapter gives
  one (`Ui::set_popup_room`, in the window's coordinates). Until v0.36.0 popups never left the
  window (Wayland allows nothing else, and the brief made it the default), and a menu taller than
  a small window, a device window's included, was cut at its edge (the user, 2026-10-24). Now
  on macOS the adapter gives each window its screen's work area (`visibleFrame`, kept current
  as the window moves or its scale changes); the popup layer is placed, painted and hit within
  it (`Node::free_clip`: the layer's clips are its room, not its ancestors', and a hit outside
  the window reaches it), and popups past the window's edge go onto the popup window that
  popups over a native view already use. X11 and Wayland keep them within the window's edges. A
  drop-down that scrolls (`Widget::scrolls_in_popup`: a `Menu`) and fits neither side of its
  anchor stays on the roomier side, as tall as that side, and scrolls, never over its anchor
  (v0.47.0; moved inside the room whole, a long menu rose over Zonus's menu bar); with less than
  80 px on both sides it is placed as before. On macOS the window keeps drawing its popups until
  the popup window has presented its first frame (a new window is occluded until the window
  server has placed it: ~50 ms of no menu at all), and the popup window, once made, stays while
  any popup is open, those inside the window included (the menu bar moving between a short menu
  and a long one made a new one each time; v0.47.0, the user's trace);
- the widget that opened a popup **owns** it: the popup's actions bubble on to the owner and its
  ancestors as if it were the owner's child, the owner hears `Widget::on_popup_closed`, and
  removing the owner closes its popups. Actions caused by an action bubble before any popup
  closes, so a menu that chose and closed itself still reaches its owner;
- **light dismiss**: a press outside every popup closes them all and goes no further, so it does
  not also click what is under it, as on macOS. On a widget that opens a menu
  (`Widget::opens_menu`: `Button::opens_menu`, `Combo`) it does go on, so a press on the next
  menu button switches menus as between menu-bar titles, unless that widget's press opened one
  of them (`PopupRec::opener`, the press's target until the next pointer event): a press on a
  menu's own button only closes it (v0.27.0, lane G). A press in a popup closes the popups above it that
  it does not hang from. Escape that no widget took closes the top popup;
- a popup that accepts the focus takes it; when one closes with the focus inside, the focus goes
  back to its owner if the owner accepts it;
- toolkit-drawn popups go **under** a native child view (a plugin editor), as the brief says for
  every toolkit: menus are designed to open beside an editor, not over it.

**Tooltips** (`Widget::tooltip`; `tooltip.rs`) show when the pointer rests for `tooltip.delay`
(0.6 s in the neutral theme) on the deepest hovered widget that has one. A tooltip sits below the
pointer by a cursor's height, inside the window. Moving within the widget keeps the clock running;
leaving, a press, a wheel or a key hides it until the pointer leaves and returns. While one is up
and for 0.5 s after, the next widget's tooltip shows at once. Waiting costs one timer owned by the
layer, handled by the `Ui` itself, and no frames (a test checks `needs_frame`). A widget whose
parts say different things answers `Widget::tooltip_at(p)` (by default its `tooltip()`): moving
to a part with another text is moving to another widget, so the new text shows at once while one
is up, a part without one hides it, and a press hides it only until the next part (v0.29.0, lane
A's track header pads; the first part's text had stayed while the pointer moved on).

**Menus are drawn by the toolkit on every platform** (`menu.rs`). The brief named `muda` for
native menus; on 2026-10-19 the user chose drawn menus everywhere instead. `muda` needs GTK on
Linux, which the cross-check from the Mac and the Docker smoke test would have had to carry, and
drawn menus give one look and one behaviour on every platform. The cost: a menu goes under a
native child view, and macOS gets no system menu bar beyond winit's default. A `Menu` is data
(commands with an app-chosen id, label, shortcut shown, enabled, checked; separators; submenus),
and `WidgetCtx::show_menu` opens it as a popup. The choice comes back as `MenuAction::Chosen(id)`
through the owner's `on_child_action` and on to the app; the modifiers held at the choice are
`Ui::modifiers()` (the last state any pointer or key event, or the platform's `ModifiersChanged`,
gave), for an item that does something else with Cmd held, as the C++ app's "Add MIDI Clip Here"
does. A menu taller than its room (the window, or the screen's work area, `Ui::set_popup_room`)
scrolls by whole rows, so none is ever cut, between an arrow strip at its top and one at its
bottom, dimmed at an end (`menu/scroll.rs`, v0.37.0, the user's report): the wheel (a trackpad's
pixels gathered into rows), the keyboard (Up and Down keep the highlight in view; a hovered row
does not move the menu) and a pointer resting on a strip, a row each 60 ms, as macOS does; a
combo's list opens with its choice in view. Rows out of view are hidden (not drawn, no place to
hit) but stay the menu's items for assistive technologies. A row may show an icon or a colour swatch before its label (`MenuDecor`, added 2026-10-22
at the user's word: `MenuCommand::icon` tinted with the row's text colour as a toolbar icon,
`MenuCommand::swatch` a 14 px square with a 30 % black edge (`menu.swatch.edge`) as the C++ `makeColourSwatch`,
`Menu::submenu_with` for a submenu's own row). Columns only where a row needs them, and one at
most (the user's rules, 2026-10-22): a menu with an icon or a swatch keeps their 22 px slot in
every row, so the labels line up, and the slot is the tick's column too. A checked swatch is
ringed (2 px, 1.5 px away), a checked icon sits on a chip (its tint at 22 %), both in the row's
text colour, so they read on the highlight too; a checked row with neither shows its tick in the
slot. A menu with no slot keeps the tick's column only when a row is checkable; with neither,
labels start 10 px in. The user chose the ring for swatches and the chip for icons from drawn
alternatives; C++ shows a tick beside a swatch, a column more. The menu
bar's menus are `MenuPopup`s, so they have it too. The rules are macOS's:

- a click chooses; so does press, drag, release: a menu opened on a press chooses the item the
  button is released on once the pointer moved over the menu, so the opening press's own release
  chooses nothing;
- submenus open on hover (the keyboard stays in the parent) or by Right / Return (the keyboard
  goes in, the first item lit), beside their row; another row closes them; a choice closes the
  whole menu;
- Up/Down skip separators and disabled items and wrap; Return or Space chooses; Left or Escape
  closes one level; Tab does not leave an open menu;
- each row is its own AccessKit node (a menu item, a checkable item, or a separator) with its
  label, disabled state, shortcut and a Click action; the menu shows its focus by its highlight,
  not the focus ring (`Widget::shows_focus_ring`);
- the check mark and the submenu arrow come from the bundled Inter (a test checks it), so a Linux
  box without the right system font draws no empty box.

**The menu bar** (`menu_bar.rs`, added 2026-10-20 for the Zonus shell) is a row of flat titles,
each a child and an AccessKit menu item in a `MenuBar`, lit with `menu.highlight` while its menu is
open and `menu.bar.hover` under the pointer otherwise; not push buttons. Its menus are the app's
and are made as they open, so their names and ticks are current: a press on a title reports
`MenuBarAction::Opening(i)`, and the app answers with `MenuBar::open(ctx, i, menu)`, which shows
the menu below the title (owned by the bar, so `MenuAction::Chosen` comes through it). The rules are
a native bar's: a title opens on the press, so press, drag and release chooses; while a menu is
open the pointer coming over another title moves it there; a press on the open title closes it
(the popup layer's light dismiss). The gallery's main window has one.

## The widget catalogue

Step 12, in four parts: buttons; value controls (slider, knob, fader, meter, on one shared drag
gesture after the C++ `ParamGesture` and `DeviceKnob`); choices and lists (combo, list, tree,
table, tabs); progress, a colour picker and file dialogs (`rfd`). The gallery moves onto the
catalogue as it grows: its own button is gone.

**Buttons** (`press.rs`, `buttons.rs`, `choices.rs`). Every pressable control shares one rule
(`Press`): a press is a primary click released over the control it started on (the control
captures the pointer, so a press dragged off and released elsewhere is none), Space or Return while
focused, or an assistive technology's Click. A disabled control takes none of them, refuses the
focus, and draws its `:disabled` tokens. A value the app sets (`set_on`, `set_state`,
`set_selected`) is not reported back to it. A control that opens a menu (`Button::opens_menu`,
every `Combo`) is pressed on the pointer's press instead, as a pop-up button, and does not capture
the pointer: the menu gets the drag, and the release on an item chooses it in one gesture (v0.26.0,
lane G's user: "a normal menu shows already on mouse down"). A press on it while its menu is open
only closes the menu; a press on another menu button closes it and opens that one's.

- `Button`: a label and an optional icon tinted like the text, on a gradient face
  (`button.top`/`button.bottom`); reports `ButtonAction::Pressed { clicks }`. `icon_only()` shows the icon alone,
  square (16 px and 6 around it), its label still its AccessKit name and its tooltip when it has
  none of its own: what a toolbar of icons is made of (added 2026-10-20 for the Zonus transport). `flat()`
  draws no face, edge or shadow at rest, only `button.flat` tinting it under the pointer and while
  pressed, its label and icon not inverted: a toolbar's buttons, so a row of them does not shout;
  a push button elsewhere keeps its raised face.
- `Button::latching(on)`: a push button that stays on (C++ `TextButton` with
  `setClickingTogglesState`), added 2026-10-21 for the Zonus FX panel's Bypass and a strip's Dry.
  Each press flips it and reports `ToggleAction::Changed(bool)`, not `Pressed`; `set_on` from the
  app reports nothing. While on, its face is lit in `button.latched`, or in a token of its own
  (`on_token`), and the label takes whichever of the window's and the button's ink reads better on
  it (`readable_ink`). AccessKit `Button` with its toggled state.
- `Button::set_held(ctx, on)` (v0.25.0, lane G): drawn pressed while the app says, as a macOS
  pop-up button stays down while its menu is open; not latching, nothing reported. Its picture is
  a pressed button's to the byte (the catalog's "held" and "pressed").
- `Button::compact()` (added 2026-10-21): the label at `button.compact.size`, 6 px padding and no
  28 px minimum height, for a dense panel. `face_token(token)`: a face colour of its own, drawn
  flat with the readable ink; `set_face_token(ctx, Some(token) | None)` gives or takes it while
  the app runs (v0.30.0, lane G: the sidechain button orange while its input listens to nothing).
  `reports_secondary()`: a right press reports `ButtonAction::SecondaryPressed`, on the press
  (v0.31.0, lane G: the Inspector's Solo making a track solo-safe); off by default, so code that
  takes any `ButtonAction` for a press never sees one.
  `set_icon(ctx, Some(image) | None)` swaps the icon while the app runs, laid out again when the
  button gains or loses one (v0.40.0, lane A: Play drawn as Pause while the transport rolls).
  `set_ink_token(ctx, Some(token) | None)` draws the icon and label in a token of their own while
  the face stays as it is; the token is read in the button's state, so a theme's `:hovered`
  variant shows under the pointer (v0.40.0, lane A: the paused Play button flashes its glyph into
  its lit face, the app flipping the token on a timer).
  `set_badge(ctx, text)` draws a short string on the icon, centred in it, bold, in the icon's ink
  and about half its height (`""` for none; only a button with an icon shows it): the icons that
  carry one are rings with an open centre (v0.52.0, lane A: Count-In's bar count, C++
  `ToolbarButton::setBadge`). It is drawn, not named: the label says the same.
  Every button centres its label (and icon) in a face wider than them.
- `Toggle`: a switch with its label; reports `ToggleAction::Changed(bool)`; AccessKit `Switch`;
  a tooltip (`with_tooltip`, v0.57.0).
- `Checkbox`: off, on or mixed (some of a selection on, which only the app sets; a click on it
  turns it on); reports `CheckAction::Changed`; AccessKit `CheckBox` with `Toggled::Mixed`.
- `RadioGroup`: one focusable widget, its options its children and each its own AccessKit
  `RadioButton`; a click chooses, the arrows move the choice (wrapping), choosing the chosen one
  is no change; reports `RadioAction::Selected(index)`. An option may carry a detail line
  (`with_details`, `set_detail`; v0.42.0, lane G's Export Audio: "Whole project" over "12.3 s"),
  drawn in `control.detail` under the label, indented to its text, and given to AccessKit as the
  option's description. `set_option_enabled(ctx, index, on)` turns one option off: greyed (the
  `:disabled` tokens), no press, no Click action, and the arrows pass over it; if it is the chosen
  one the choice stays, for the app to move.

**Value controls** (`value.rs`, `slider.rs`, `knob.rs`) share one gesture, after the C++
`ParamGesture` and `DeviceKnob`, over a `ValueRange` (min, max, default, and an optional taper,
`with_mid`):

- a drag reports `Touch(true)`, live `Changed(v)`s, then `Touch(false)` *before* `Committed(v)`:
  an automation write closes on the touch, then the model takes the value the hand left. A press
  that does not move changes nothing; a double click resets to the default, one `Committed` (a
  slider's too, tested since v0.31.0 for lane G);
- Shift is ten times finer, and taking or letting go of it mid-drag rebases the drag so the value
  does not jump;
- the wheel moves 1 % per notch live and commits once when it stops (400 ms), one undo step per
  turn; the keys (arrows 1 %, PageUp/PageDown 10 %, Home/End) commit each press;
- the app's value waits while the user drags, and is never reported back;
- AccessKit sees a slider with its value and range, and Increment, Decrement and SetValue;
- a `Slider` (and a `Combo`) can be disabled (`disabled()`, `set_enabled`, v0.30.0, lane G: C++
  `FxChainPanel` on a frozen track): no pointer, key or AccessKit action, the focus given up, its
  `:disabled` tokens, AccessKit disabled; both take a tooltip (`with_tooltip`, `set_tooltip`).

`Slider` runs horizontal or vertical (a fader, with a tapered range); its thumb moves by the
distance dragged and never jumps to the press. Since v0.61.0 its thumb is 8 px along the groove
and the groove 6 px across, and its fill is the knob's lit ring (`slider.fill` = `knob.ring.lit`,
disabled too, in every theme), so a fader beside a knob reads as one control family. A scale
(`with_scale(values)`) takes a 7 px strip under the groove (right of it on a vertical slider): a
3 px mark per value in `slider.scale`, and the range's default as a longer 5 px mark lit in
`slider.fill` while the value is on it and in `slider.detent.off` off it, as a knob's default dot
is. A view that paints its cells itself and does its own gesture calls `paint_slider` with a
`SliderLook` (`PLAIN`, or its scale's proportions and default, and `before` for the scale above
the groove, left of a vertical one; zonus' track header fader with the mixer's dB marks and 0 dB
above it, on the side of its pan knob's default dot) and reads a pointer back with `slider_proportion_at`, which puts the
thumb's centre under it. A slider can take a colour of its own for the fill and the thumb
(v0.65.0, the piano roll's Velocity slider tinted by its value, C++ `tintVelocitySlider`:
`thumbColourId` and `trackColourId`, the fill): `SliderColours { fill, thumb }`, an `Option` each,
`None` the theme's token, set on the widget (`with_colours`, `set_colours`) or given to
`paint_slider_in`. The app computes the colour, dimmed if it wants it so when disabled; the groove,
the thumb's edge and the scale stay the theme's. `Knob` is the C++ `DeviceKnob`: a fixed 48 px knob
(it never grows or shrinks with its cell), its read-out above in a dark well (`knob.well`) and its
caption below, as one block (v0.57.0, after the person's
reference); it turns 200 px for the whole travel, up or right. It is
drawn from its own tokens: a dark track (`knob.ring`), a solid lit arc over it (`knob.ring.lit`)
from the minimum or, `bipolar`, from 12 o'clock, a gap (`knob.gap`), a cap shaded top to bottom
(`knob.cap`, `knob.cap.shade`) and a white pointer (`knob.needle`); the arc is a polyline, since the
toolkit has no arcs. A dot outside the ring marks the default: lit when the value is on it, dimmed
(`knob.detent.off`) off it, and a drag catches on it within 2 % of the travel
(`ValueGesture::detent`; `without_detent()` turns it off). The read-out is
a `NumberEntry` (`in_well(token)` paints it as a well, not a bordered box), so a click types a
value, which the knob reports as its own. `Knob::compact` is
the app's small knob (lane J, v0.18.0: a send's level and pan, a track header's pan): its size
alone, 24 px or `size(px)`, no caption (`with_label` names it for assistive technologies), a
read-out only with `with_read_out`, lit in a token of the app's (`lit`, a green level knob), its
travel the app's (`travel(px)`; the routing matrix's 160). Since v0.58.0
it has the large knob's parts, re-proportioned for 24 units rather
than scaled (a scaled ring would be under 1.5 px wide): a 2.6-unit ring on its track, a gap, the
shaded cap, a 1.6-unit needle and the default's dot just outside the ring, lit on it and dimmed off
it; it catches on its default as the large one does. Both are drawn by one function over two sets
of proportions. A view that paints its cells itself and does its own gesture calls `paint_knob`
with a `KnobLook` (`COMPACT`, `bipolar()` with its dot at 12 o'clock, `lit(token)`,
`default_at(proportion)`), or `paint_knob_in` with `KnobColours` of its own (the app's analog mixer
skins); `knob_rect_for_ring(ring)` gives the square whose knob's ring fills `ring` (v0.61.0: zonus'
track header pan, its ring as tall as the fader beside it). The old compact tokens (`knob.body`, `knob.track`, `knob.arc`, `knob.pointer`) are gone.

`paint_fader` (`fader.rs`, v0.62.0, asked from zonus' mixer, whose strips drew their own fader in
other colours than the pan knob above it) is a mixing console's channel fader for a view that
paints its strips itself and does its own gesture; it has no widget. Its geometry is the C++
`faderlook::drawVerticalFader`: the
travel stops min(12, half the width) short of each end, a 4 px groove at 0.66 of the width, a
14 px console cap a third of the width (20..30 px) with two grip lines and an index line. A
`FaderLook` adds a scale left of the cap (`FaderMark`: a proportion and its number, laid out by
the caller, since a paint cannot lay text out), the default's mark (0 dB) wider and flanked right
of the cap, lit in `fader.fill` while the value is on it and in `fader.detent.off` off it, a second
value (the level a VCA makes of the fader's) as a mark across the cap with the groove tinted
between, and `fill`, the groove lit to the value (to the second value when there is one).
`fader.fill` is the knob's lit ring in every theme. `paint_fader_in` takes `FaderColours` of the
caller's (the app's analog mixer skins); `fader_layout`, `fader_y` and `fader_proportion_at` give
its parts, a proportion's height and a pointer read back.

**The meter** (`meter.rs`) is fed without locks. The audio side `push`es peaks into a
`MeterSource`, one atomic `fetch_max`; the meter takes the loudest once per frame, but only while
active (`set_active`), so an inactive meter asks for no frames. It rises at once, falls at
24 dB/s, holds the peak 1.5 s, and latches a clip over 0 dBFS until clicked; it repaints only
when what it shows moved and tells AccessKit the level in whole dB. The gallery's 32 meters are
fed by a thread standing in for the audio callback. Its snapshot writes the same signal frame by
frame instead, so the Linux and macOS pictures still match.

**Choices and lists** (`combo.rs`, `rows.rs`, `list.rs`, `tree_view.rs`, `table.rs`,
`tabs.rs`):

- `Combo`: its choice on a button face; a press, Space, Return or Alt-Down opens the list below
  it. The list is the toolkit's menu, at least as wide as the combo, the choice checked and lit.
  Up and Down step a closed combo, stopping at the ends; `ComboAction::Selected`.
- The list, the tree and the table share their rows (`rows.rs`): a scroll view over a virtual
  list, so only the rows in view exist, each its own AccessKit node.
  - A click chooses one row; ⌘/Ctrl-click adds or takes away; Shift-click extends from the
    anchor, which is the row last clicked, even one ⌘ just took away, as in `NSTableView` and
    Explorer.
  - Up/Down move the cursor (Shift extending), Home/End and PageUp/PageDown jump, ⌘A chooses
    all, Return or a double click activates. The cursor is always scrolled into view.
  - A list that takes one row at a time ignores the modifiers.
- `List`: text rows from the app's function; `ListAction::{Selected, Activated}`. The app chooses
  rows itself with `set_selected` (the last one scrolled to and the cursor, nothing reported) and
  puts new rows in place with `set_labels`, the list, its focus, scroll and the choice of rows
  that remain kept (lane I's command list, v0.18.0); `Table::set_selected` likewise (lane A's
  tempo map, whose points are chosen in the lane too). `with_icons(|i| Option<ImageId>)` (and
  `set_icons`; `set_labels` keeps them) puts an icon left of each row's text, in its ink, with a
  gutter so every row's text starts in line (v0.32.0, lane I: C++ `CommandItemListEditor`).
- `Tree`: the app's items by id, the tree keeping which are open. A triangle click or Right opens
  a row, Right on an open one goes in; Left closes an open row, or goes to the parent of a closed
  one; `TreeAction::{Selected, Activated, Expanded}`. AccessKit sees tree items with their level.
- `Table`: the rows in columns under a header of AccessKit column headers. A click on a title
  asks the app to sort (`Sort`, a second click turning the order; the header marks the column),
  since the data is the app's. Dragging the edge between titles resizes the column on its left
  live and reports `ColumnResized` once; a column keeps 32 px. Not done: columns wider than the
  table do not scroll sideways (the header is outside the rows' scroll view).
  Cells typed into in place (v0.45.0, lane J's MIDI event list, C++ `MidiEventListPanel`):
  `editable(|row, column| bool)` names them, and the others are drawn in `row.text:disabled` (on
  a chosen row, the chosen ink dimmed). A single click reports `CellClicked { row, column }`
  after any `Selected` it made, a chosen row's too (v0.52.0, lane A: the tempo map's delete
  column and Type toggle); a double click's second press does not. A double
  click reports `Activated(row)` and then
  `CellActivated { row, column }`, and on an editable cell opens a `TextField` over it in the
  rows' own text style, seeded with the cell's text and selected (`edit_cell` opens one from the
  app). Return or a click away reports `CellEdited { row, column, text }` (the text as typed,
  the app checks it); Escape reports nothing; the table takes the focus back unless it went
  elsewhere. The field does not follow a scroll: the wheel commits it first. A secondary press
  on a row reports `Context { row: Some(row), at }` after choosing the row, unless it was chosen
  already, so a menu acts on the whole selection; below
  the rows, `Context { row: None, at }`; `at` is in the table's coordinates. `refresh` shows new
  content with the same count (`set_count` with an unchanged count does too: the virtual list
  makes its rows again). Delete, Backspace and the clipboard keys are not the table's, so they
  reach the app's keymap.
- `Tabs`: pages, the widget's children in the order the app adds them, one shown. A click, or
  Left and Right while focused, chooses another (wrapping); `TabsAction::Selected`. Pages not shown
  take no room, no input, and are hidden (`LayoutCtx::hide_child`): neither the page nor anything
  in it paints (a page's children had overflowed its empty place over the shown one), and its
  subtree is out of the access tree, sent whole when it is shown again (lane I, v0.21.0). A
  node whose taffy style is `Display::None` is hidden the same way (`Node::display_none`, set as
  its container places it): taffy only gave it an empty layout, and its children kept painting
  where they last were (lane G's Inspector, v0.27.2).
  Titles that do not fit wait behind a "»" button at the strip's right end, whose menu lists them
  (Zonus's ten settings tabs in 660 px); the selected tab is always in
  the strip, taking the last place that fits when it would not.

**Progress and colour** (`progress.rs`, `colour.rs`):

- `Progress`: how far (`Some(0..1)`), or a band sweeping when nobody knows (`None`). Only the
  unknown one animates, so a known progress asks for no frames. AccessKit `ProgressIndicator`,
  with its value only when known.
- `ColourSwatch`: a well of its colour (AccessKit `ColorWell`); a click, Space or Return opens a
  picker below it as a popup. The picker has a saturation/brightness square, a hue strip, the
  app's palette (`with_palette`, each chip a button named by its hex) and a hex field. Every
  change previews live (`ColourAction::Changed`); closing the picker commits once
  (`Committed`), and only if the colour changed; Escape takes the colour back (a `Changed` of the
  first colour) and commits nothing, as a value gesture's cancel does. The square and the strip
  are sliders to AccessKit. `Colour` gained `to_hsv`/`from_hsv` and `hex`/`from_hex`.
- `Prompt` (v0.22.0, lane J's "Range…", the C++ `promptChannelRange`): a popup asking for one
  line of text, opened by the app (`open_popup`): a title, a message, a field holding the text all
  selected, OK and Cancel. Enter or OK reports `PromptAction::Committed(text)`, Escape, Cancel or
  a press outside `Cancelled`, once; it then closes. What the text means is the app's. With
  `tab_commits()` Tab and Shift-Tab answer `PromptAction::Tabbed { text, backwards }` and close
  it, so a rename can open the next row's (v0.31.0, lane G: C++ `PresetsBrowserRows`).
- `MessageDialog` (v0.34.0, lane A; the user: "draw our own dialogs, not the system's"): a level
  (info, warning, error: the mark's `dialog.*` colour and glyph), a title, wrapped text and one
  to three buttons, the last (right) one the default on `button.latched`, on a panel centred
  over its window (`Ui::show_dialog(window, dialog)`, owned by the window's root). It is a popup
  as large as the window, its scrim (`dialog.scrim`) taking every press, wheel and key, Cmd
  shortcuts included, until it answers; a press on the scrim gives the keyboard back to the
  default button, and Tab goes round its buttons only (`Widget::modal`, which keeps the focus
  inside the top modal popup). Return answers the default button whatever has the focus,
  Escape or the app closing it `None`: `DialogAction::Answered(Option<usize>)`, once. It
  answers by an action, never by returning: the event loop cannot run again from inside one of
  its handlers, so a drawn dialog cannot be waited for (`Shell::alert`'s platform dialog can,
  because the platform runs its own modal loop).
- `ColourPopup` (public since 2026-10-21, for the Zonus app's "Custom colour…" on clips, tracks,
  markers and lanes, the C++ `launchColourCallout`) is that picker, with those rules of its own:
  an app opens it wherever it wants (`Ui::open_popup` with an owner and an anchor in window
  coordinates, or `WidgetCtx::open_popup`), and its `ColourAction`s reach the owner and the app
  as a popup's actions do. A swatch opens the same popup and passes its reports on as its own. For
  the commit on close a popup hears its own close (`on_popup_closed` with its own id), before its
  owner does and while what it submits still bubbles to the owner.

The bundled Inter lacks the small triangles ▾ ▸ ▴, and the first combo drew an empty box for its
arrow. The combo now uses ⌄, the tree ▶/▼ drawn small, the table ▲/▼. The font test checks every
mark the toolkit draws as text.

**The focus goes only to a widget that accepts it** (`accepts_focus`). `Ui::focus`, `focus_widget`
and `request_focus` on any other are refused, as `focus()` on a disabled button is on the web.
Before part 1 they were not, and six step-5 tests leaned on that with widgets that took the focus
without saying so; they say so now.

## GPU surfaces

Part of a window can be given to the app's own GPU drawing, on the toolkit's device and in the
window's one render pass: the timeline is one (step 15), thousands of clips with waveforms drawn
by its own renderer while the track names and whatever overlaps it stay ordinary widgets. One
surface per window, as the brief demands.

- **The core** only reserves the rectangle. `Ui::new_surface` hands out a `SurfaceId`;
  `SurfaceView::new(id)` paints a `Primitive::Surface` over its bounds, in paint order, and is a
  group to AccessKit (`with_label`). When what the app draws there changes, it calls
  `Ui::invalidate_surface(id)`: the views showing it repaint (their display lists are the same, so
  the renderer rewrites nothing) and their windows get a frame. No other widget is laid out or
  painted.
- **The renderer** turns the primitive into a marker instance that draws nothing, so the
  widget's range keeps its length. The window's instances are drawn by one instanced call, which a
  marker splits: the instances before it, then the painter, with the viewport on the surface's
  rectangle and the scissor on its clip (an ancestor's clip cuts it as it cuts shapes), then the
  rest, on top. Before the pass, `WindowRenderer::prepare_surfaces` hands each painter its
  `SurfaceFrame` (rectangle, clip, scale, target format and size) to upload what changed and build
  its pipelines for that format. A surface without a painter draws nothing.
- **The app** implements `zonus_ui_wgpu::SurfacePainter` (`prepare`, `render`) and registers it
  with `Shell::set_surface`; `Shell::gpu` and `Shell::surface_format` give it the device and the
  format. `Snapshot::take_with` renders a window with painters, for tests.

Tests check, on a real GPU, that a painter fills exactly its rectangle at scale 2, that a widget
painted after it draws over it, that an ancestor's clip cuts it, and that the frame it was given
is right.

## Native child views

`native.rs` in the core, `native.rs` and `platform/` in the winit adapter. A plug-in's or a
device's editor is a native view the toolkit cannot draw or route input to: the OS composites it
above the window's own surface and gives it its own events. What the toolkit does is say where it
belongs, and the adapter moves it there.

- **`NativeHost` marks the place.** It is an ordinary widget, laid out, docked, scrolled and moved
  between windows like any other. It paints nothing and is never hit, as the native view above it
  takes the input there.
- **The `Ui` reports changes** (`Ui::take_native_changes`): after a frame of a window, each host in
  it whose window, rectangle or visible part changed, and each host removed. An idle window reports
  nothing. The visible part is the rectangle cut by every ancestor's. A scroll view shows part of
  it; a dock tab behind another shows none, since its shelf has no size.
- **The adapter** (`Shell::attach_native(host, raw handle)`) puts the native view into a container
  view of its own in the window's content view. On macOS the container takes the visible part and
  clips the child to it (its layer's `masksToBounds`), the child sits at the host's place
  (`setFrameOrigin`), an empty visible part hides it, and a host that moved into another window
  takes the container with it. A closing window first hands its native views to another window, so
  they do not die with it. The size is the app's: `App::native_placed` reports each place, and the
  app resizes its view (`baseview` has no position API, and the adapter no size one for it; the
  spike did the same). Win32 and X11 are stubs that say so, until P7.
- **A container for an editor that is given a parent** (`Shell::create_native_container(host)`,
  v0.17.0, lane G's plug-in editor windows): a CLAP, VST3 or AU editor opens into a view the host
  owns, it does not hand one over. The adapter makes an empty view of its own (an `NSView`) and
  attaches it as above, returning its raw handle for the editor's `open`; the view also takes the
  host's size at every place, so the editor's parent is always the panel's size, and
  `App::native_placed` still reports the place for the editor's own `set_size`. The toolkit owns
  it until `detach_native`: close the editor first, it lives inside. Win32 and X11 say so, until
  P7.
- **Popups over a native view go on a window of their own** (v0.22.0, lane G, the user's decision
  of 2026-10-23: a plug-in's preset and sidechain menus opened down into its editor, under it,
  where they could not be used). A native view covers its window's surface, so a toolkit-drawn
  popup over it would be drawn under it. While a window's open popups (`Ui::popup_bounds`, their
  shadows included) cross a native view it shows, the winit adapter (`popups.rs`) opens a winit
  popup window (`WindowType::Popup`: borderless, non-activating, a child of the window, so it
  moves with it) over exactly where they are, and draws the window's popup layer
  (`Ui::popup_layer`) there alone, transparent around it (`zonus_ui_wgpu::Part::Only`), while
  the window's own surface leaves the layer out (`Part::Without`). The popups stay the window's
  in the `Ui`: their placement, actions, keyboard and closing are as before; the popup window's
  pointer events go to the window, moved by its place. A click there makes it the key window for
  a moment; the adapter hands the focus back to the window instead of closing the popups. When
  the window moves or loses the focus to anything else, its popups close (`Ui::close_popups`), as
  the platform's own menus do. On macOS the adapter places the popup window itself
  (`platform::place_popup_window`: winit's placement came out hundreds of points off with a second
  display above the first), turns its system shadow off, the popup drawing its own, and puts it at
  the level of the system's menus (`NSPopUpMenuWindowLevel`): a child window keeps the level it
  was made with, and under a pinned (floating) window it was hidden behind it, which lane G's user
  saw on a device window (v0.23.0; the check now asserts the popup window above its own).
  **Under a pinned window**: on macOS and Windows popups that another of the app's windows covers
  go on the popup window too (`platform::POPUPS_ABOVE_APP_WINDOWS`), so the main window's menus are
  above a pinned device window; on macOS only windows in front of theirs count
  (`platform::in_front_of`, the window server's order). A dialog is on the popup window alone from
  the start (`platform::leaves_out_new_popups`), every window's native scrim shown at once: drawn
  in both for a frame, it dimmed its window twice, a flash. A menu another window covers is too:
  drawn in its window first, it jumped from under the pinned window to above it. A menu clear of
  the window in front is drawn in its window until the popup window has presented, made ahead on
  macOS (`platform::POPUP_WINDOWS_AHEAD`) so that a submenu opening under the pinned window finds
  it there. Where the popup window cannot be made, the window draws its
popups itself until they close (`Win::popups_failed`). Test `popup_over_pinned`.
  **X11** has no popup windows in winit: the adapter makes a plain window the window manager leaves
  alone (override-redirect, `platform::popup_attributes`), as every X11 toolkit does for its menus,
  places it on the screen itself and shows it with its first frame. Where its surface cannot be
  transparent, or nothing composites the screen, it is cut to the popups' own boxes
  (`Ui::popup_boxes`, `platform::shape_popup_window`). A native Wayland window has none.
  **A pinned window on X11** has `_NET_WM_STATE_ABOVE` written on it before it is shown
  (`platform::keep_above_once_shown`): winit sends the window manager a message, which one answers
  only for a window already on the screen, so a window opened pinned was not.
  **A dialog shuts the app's other windows**, plug-in editors in them included, and dims them
  (`platform::Modal`): on macOS a view in each window; on Windows a layered window over each other
  one, owned by it; on X11 one window over them all, transparent but for the tint over each
  window's content. X11's is above other apps' windows too, so when another app becomes active it
  goes, and the dialog is drawn in its window until the app is back. No event tells of that, nor of
  a window the manager moved, so the adapter looks every 200 ms while a dialog is open. Without a
  compositor nothing is dimmed there, and clicks on a plug-in's editor go through. Test
  `stacking_x11`, run by `scripts/linux-stacking.sh` in Docker: Mutter, Mutter as a Wayland
  compositor (XWayland), and Openbox with and without a compositor.
  **An open menu keeps its place** as a submenu reaching above it opens or closes: the popup
  window moves only in the frame drawn for its new place, and on macOS its frame and that drawing
  go in one Core Animation transaction (`platform::FrameStep`); moved on its own, it carried the
  last frame along and the menu jumped. Test `popup_keeps_place`, by the window server's pictures.
  A popup window just made reports itself occluded
  and its first frames are lost; its own `Occluded(false)`, `RedrawRequested` and resize ask its
  window for a frame (v0.23.1: in a window that drew nothing else, as lane G's device window with
  a real editor, the menu stayed empty until the pointer moved; the gallery's dock window
  repaints a widget every frame, which hid it there). `ZONUS_UI_TRACE=1` prints each present of a
  popup window and each frame it had no drawable for. The popup window follows its popups in the
  frame (`PopupHost::follow`, after the layout, before it is drawn), and its layers keep their
  contents at the top left: placed after the frame instead (up to v0.42.0), a frame went into the
  old size and the window server stretched it to the new one until the next frame, a menu
  flashing two or three times too big as a submenu opened (the user, 2026-10-24). On native Wayland, which
  has no popup windows here, they stay under the view. The gallery's tools bar has a "Presets"
  button whose menu opens down into the editor stand-in; the macOS checks open it, find the
  menu's item where the editor's orange would be, choose it, and see the popup window go.

The gallery's dock has an "Editor" panel holding a `baseview` 0.4.1 window opened into a native
container at the panel's host (as a plug-in's editor will be; before v0.17.0 it was parented to
the dock window and attached with `attach_native`, which no gallery panel uses now), drawing orange with its own wgpu surface on the toolkit's device (after the spike's
`cand-own/src/child.rs`). It follows its panel through tabs (hidden behind "Bin"), divider drags,
docking and floating into another window. Its trace (`ZONUS_UI_TRACE=1`) prints each place beside
the frame AppKit reports back, which is how the spike checked it. Not checked live in this step:
the screen was locked. Not done: keyboard focus moving into and out of a native view, and a host
partly under a toolkit popup.

## Docking

`dock.rs`, `dock_header.rs`, `dock_ui.rs`. The brief splits docking in two: the toolkit gives a
generic docking widget, and the layout model is **the app's** (the C++ app's `DockLayout`,
ported to `zonus-app-core` in P6). So the toolkit owns no tree operations. It shows one window's
tree it is given, a `DockNode` (`Split` with an axis, children and ratios; `Tabs` with panel ids
and the active one), and reports what the user did as `DockAction`s. The app applies them to its
model and gives each changed window its new tree (`Ui::set_dock_tree`). The rules are the C++
app's:

- **Panels are made once and only ever moved** (`Ui::add_dock_panel` registers a panel's widget
  under its id for the session). A panel behind another tab, or in no tree, waits on its dock's
  shelf: a child of no size that clips, so nothing on it is seen or hit, and out of the access
  tree with all it holds (`access_hidden`, as a page behind a tab; before v0.27.2 only the shelf
  was flagged, and a closed panel's text field was found ahead of the one a test meant). A panel moving into another window's dock is reparented there. When a window closes,
  its panels go to another dock's shelf first, so they outlive it. With no other dock they go
  with the window, and the registry forgets them, so they can be registered again. (Before step 11
  the registry kept their dead ids, and the gallery's reopened dock window showed nothing.)
- **Splits** divide by their ratios, less 6 px dividers that the dock draws itself. Dragging a
  divider resizes live and reports `Resized` once on release (the gesture rule); a pane keeps
  40 px. The cursor shows which way a divider moves.
- **Tab groups** have a 24 px header: a tab strip (an AccessKit `TabList` of `Tab`s), then the
  active panel's float (↗) and close (×) buttons (a floating dock's: pin, dock back ↙, close). A leaf with the central panel
  (`PanelInfo::central`, the arrangement) has no header, is never dragged or closed, and takes no
  tab.
- **A secondary click on a tab** (v0.65.0, after the C++ dock's tab menu: Move to new window, Move
  to main window, Close) reports `DockAction::TabMenu { panel, at }` on the press, with the click
  in the window's coordinates, and does not select the tab. The toolkit draws no menu: the app
  builds one (`Menu`, `Ui::show_menu`) and applies the choice to its layout model. A floating
  dock's tabs report it the same way; the left click is unchanged.
- **Dragging a tab** is a step-9 drag, so it goes across the app's windows. A `Dock` is the drop
  target: within 22 px of its edge the drop goes to that wall (the whole tree split; a quarter for
  the panel, 28 % at the bottom); otherwise onto the leaf under the pointer, its middle (25 % in
  from each edge) adding a tab and its edges splitting it. The overlay, the dock's last child and
  never hit, shows the area the panel would take.

The gallery's second window is a dock (slider, notes, the clip bin), and a floated panel gets a
window of its own. The gallery answers the actions with a small tree editor of its own
(`docking.rs`), just enough for the demo. It is not the app's model and nothing else uses it.
**Bars** (added 2026-10-20 for the Zonus shell's toolbars): a panel registered with
`PanelInfo::bar` has a natural size, measured from its content (max-content), never read back
from its last bounds, which is how the C++ transport bar once kept a size nobody asked for. A leaf
whose panels are all bars takes that size instead of a share of its split (the other children
divide what is left, their ratios moved by a divider as before, a bar's left alone); it shows all
its bars side by side, each after a 10 px grip (`dock.grip`) it is dragged by like a tab, the last
taking the rest of the row; and it has no divider beside it. A split of nothing but bars is a bar
area: along its axis its children sit end to end, across it it is as thick as the thickest. Bars
run horizontally; a bar docked as a column at a side edge is not done.

**Floating docks** (added 2026-10-21 for the Zonus FX panel, the user's choice after looking at
it): a floating window is frameless (`WindowSpec::decorations(false)`), so its dock
(`Dock::floating`) is its only chrome. A press on a header's own background (not a tab, not a
button) calls `EventCtx::move_window`; the `Ui` queues it (`Ui::take_window_moves`) and the winit
adapter hands the press to the platform (`drag_window`), then cancels the toolkit's pointer state,
since the release goes to the platform. Its edges resize it: macOS keeps a borderless, resizable
window's edges itself; elsewhere the adapter takes a press within 5 px of the edge (twice that
along a corner) from the widgets, shows the resize cursor there, and calls `drag_resize_window`
(`zonus-ui-winit/src/frame.rs`). The header gets a pin before its other buttons (drawn, lit in
`dock.pin` while the app says the window is pinned, `Ui::set_dock_pinned`; AccessKit reads it as
toggled), which reports `DockAction::Pin { dock, on }` with the state asked for; the app keeps
the window there (`Shell::set_always_on_top`). `Ui::dock_min_size` (v0.46.0) is the smallest
size that still shows the chrome: each leaf's header at its 24 px, as wide as its buttons and a
48 px tab (a close button counted when any of its panels has one, so a tab chosen keeps the
minimum), leaves added along their split with the dividers, a central leaf 40 px square, a bar its
measured size; the app gives it to the window (`Shell::set_min_window_size`), whose edges
otherwise shrank it to a line (the user's report from Zonus). The float button docks back (↙,
"Dock" to assistive technologies) and still reports `Float`: which way is the app's to say. The gallery's
float windows are so: frameless, opened beside the second window, pinned.

A floating window stands off the desktop (lane G, 2026-10-23, the user's choice after a mockup):

- **The platform's chrome.** A frameless window is opened transparent, and on macOS the adapter
  rounds it and draws its edge on the content view's layer (`platform::frameless_chrome`): the
  theme's `window.frameless.radius` (10 px) and a 1 px `window.frameless.edge`, which clip the
  window's drawing, a native editor in it included, to the rounded shape, and the system shadow,
  which follows that shape. The adapter gives them again when the window's theme changes them.
  Win32 and X11 at P7.
- **A step lighter**, through the theme's variant `floating` (`tokens::FLOATING`): the app shows
  the window in it (`Ui::set_window_variant(window, Some("floating"))`), and every token its
  widgets resolve, the toolkit's and the app's, comes from the variant where it names one. It
  stays with the variant when the theme changes. See **Theme variants** under Themes.

Not done yet: dropping a tab outside every window to float it, vertical bars, and keyboard moves
of panels.

## Drag and drop

`drag.rs`. **The source decides when a drag starts** (`WidgetCtx::start_drag`), as a rule once a
press moved `DRAG_DISTANCE` (4 px); until then a press stays a press, and a click a click. From
then on the toolkit owns the pointer: the source's capture ends, and it hears
`Widget::on_drag_end` with the outcome. `DragData` carries any value and the effects the source
allows.

**Targets choose.** On each move the widget under the pointer, then its ancestors, are asked
(`Widget::on_drag_over`) until one answers with an effect the data allows. A widget that refuses
lets its ancestors take the drag (a clip inside a lane can leave the drop to the lane). The one
that accepted hears `on_drag_leave` when the drag moves off it or is cancelled, and `on_drop`
(returning whether it took the data) on release. A release where the last move was asks nothing
new. The effect proposed is the first the source allows, usually a move. With the platform's copy
modifier (⌥ on macOS, Ctrl on Windows and Linux; `platform::COPY_IS_ALT`) it is a copy, when
allowed. The cursor shows the effect (`Grabbing`, `Copy`, `Alias`), or `NotAllowed` where nothing
would take the drop. Escape and a cancelled gesture end the drag with no drop. A source that goes
away ends it quietly.

**The preview** a source may give (`DragPreview`) is opened in the popup layer and follows the
pointer, held where the source says: by default just below and right of it, and for a thing
dragged by its body (a clip) at minus the point it was grabbed, so it stays where it was picked up.
It is never flipped or pushed inside the window as a popup is, and never hit (`no_hit` on its
node), so it hides no target. (The first version always put it 12 px below and right of the
pointer. The user saw a dragged clip twice, its drop outline and its preview a lane below.)

**Across our windows.** The brief asks that the drop target be found from the pointer over a
window plus the window's identity, a global position being only an optimisation, for Wayland's
sake. Both are here:

- where the platform reports where windows are (`Ui::set_window_position`; the winit adapter
  sends the surface's place on the desktop (`outer_position` plus `surface_position`) in logical pixels on opening, moving and rescaling, and again for every
  window on every move of a drag), a point outside the source window, which keeps receiving the
  pointer during a drag, is mapped to the window under it. The re-read during a drag came from
  the user's hand check on macOS: a drop into another window landed only well inside it, not
  near its edge. Reading the positions afresh fixed it. Which position had gone stale, and why,
  was not pinned down: the trace taken after the fix showed consistent positions. The cost is
  one position query per window per move, and only while dragging. `ZONUS_UI_TRACE=1`
  prints the positions when a drag begins;
- a move that arrives from another window is a drag over that window.

With neither, as on Wayland (no positions, and the pointer stays with the source), a drag stays
in its window. The preview moves into the window under the pointer (the subtree is reparented into
that window's layer; its old window repaints where it was).

**The screen overlay** (lane J's send cable, 2026-10-22, the user's choice of "a layer over the
whole screen") draws what a drag pulls across views and windows over all of them and the desktop
between. The app shows a painter (`ScreenPaint`, which paints in screen coordinates) with
`show_screen_overlay`, changes it with `with_screen_overlay` while the drag moves, and takes it
off with `hide_screen_overlay`, on the `Ui` or from a widget's `EventCtx`; `Ui::to_screen` and
`EventCtx::to_screen` give a widget's point in screen coordinates, which are the windows' places
(`window_position`, the surface's, so exact with title bars and at any scale) plus the widget's.
The platform adapter asks `take_screen_overlay_change` whether to show or hide it, and opens a
window per monitor with `add_screen_layer`; each layer paints the one painter moved by its
monitor's place, and a change of the painter repaints them all from the `Ui` itself. A layer is
never a drag's target (`drag_window` skips it; a test shows it was found first, ahead of the
window under the pointer, before it was skipped). The winit adapter (`overlay.rs`) makes the
layers at the first show, borderless, transparent (its surface composites premultiplied, as the
shapes are; `WindowRenderer::encode_transparent` clears to nothing) and click-through
(`set_cursor_hittest(false)`), and keeps them hidden between drags, so a show costs a frame; a
change of monitors makes them again. A hidden layer stays hidden until the next show even when a
frame is presented into it: the empty picture the `Ui` repaints it with at the hide was, now and
then, presented before macOS reported the window hidden, marked it shown, and the next show then
never ordered it in (v0.15.0: lane J's user saw the cable on every other drag; the macOS checks
now pull it three times). On macOS (`platform::make_overlay`) a layer sits at
`NSStatusWindowLevel`, above the menu bar and floating panels, on every Space, out of ⌘-` and the
Window menu, without a shadow, and is ordered in with `orderFrontRegardless`, never made key:
winit's `set_visible` would make it key and take the keyboard from the window being dragged in.
The overlay's layers are not the app's windows: the last of those still ends the app. Windows and
X11 rely on winit's attributes until P7 (a `WS_EX_TRANSPARENT | WS_EX_NOACTIVATE` window; an
X11 input shape). The gallery's socket beside the picture pulls a cable; the macOS checks pull it
onto the desktop beside the window.

**Files dragged in from the OS** (a file manager) are a drag with no source widget: its data is
`DroppedFiles` (their paths), which may only be copied, so a target that takes files answers
`DropEffect::Copy`. The platform adapter drives it: `Ui::external_drag_enter` once the file list
is known, `external_drag_moved` on every move (which returns what a drop there would do),
`external_drop` and `external_drag_left`. The targets see it as any other drag. In the winit
adapter (`files.rs`, winit 0.31's data transfers) the list is asked for when the drag enters and
arrives later; every move tells the OS whether the widget under the pointer would take the files
(`set_valid_dnd_actions`), so a drop nobody takes is refused where it is made and the OS shows
that. The testkit drives the same calls (`drag_files_over`, `drop_files_here`, `files_leave`,
`drop_files`). Not done yet: a drag from the app out to other apps, auto-scrolling when a drag
nears a scroll view's edge, and dragging by keyboard.

## Input routing

A pointer event goes to the deepest widget under the pointer (children before parents, the last
child on top, `Widget::hit_test` for non-rectangular widgets). It travels in three phases:

- **Capture:** from the root down to the target's parent;
- **Target:** the target itself;
- **Bubble:** from the parent back up.

Any handler can call `set_handled`, and the route stops there. A container that must steal its
children's input (a scroll view, a drag threshold) acts in the capture phase.

**Pointer capture is explicit.** A widget calls `capture_pointer`, usually on a press. Until the
last button is up, or until it calls `release_pointer`, moves and button events go to it alone, in
the target phase, wherever the pointer is. Wheel events keep following the pointer. If the
capture moves to another widget, or `Ui::pointer_cancel` cuts the gesture short (focus lost),
the widget that lost it gets `on_capture_lost`.

**Hover** is the hit widget and its ancestors. Widgets that leave the path get
`on_hover(false)` deepest first; those that enter it get `on_hover(true)` outermost first. While a
widget holds the capture, only the captured widget and its ancestors can be hovered, and only
while the pointer is inside the captured widget. Nothing else lights up under a drag.

**Multi-clicks** are counted by the toolkit, since winit does not: the same button, within
`MULTI_CLICK_INTERVAL` (500 ms) and `MULTI_CLICK_DISTANCE` (4 px). The count is on the press and on
its release.

**The cursor** is the nearest one set (`WidgetCtx::set_cursor`) on the captured widget's path, or
else on the hovered path. A drag therefore keeps its grab cursor over other widgets.
The platforms' shapes are named in `CursorIcon`; two the platforms lack, the point tool's
`AddPoint` and `RemovePoint` (v0.44.0, lane A, C++ `EditToolCursors`: a white diamond with a black
outline and a plus or a minus, its hot spot at the centre), the toolkit draws itself
(`CursorIcon::image(scale)`, a `CursorImage` of RGBA pixels), and the winit adapter makes them the
platform's custom cursors once per shape and scale (`cursors.rs`). On macOS the vendored
`winit-appkit` reads such a picture at the main screen's backing scale (its second `ZONUS PATCH`,
the user's choice), so a 2x picture is sharp on a Retina screen.

**A bare modifier change** (⇧ pressed or let go with no pointer event; the platform's
`ModifiersChanged`, given to `Ui::set_modifiers`) goes to `Widget::on_modifiers` in the three
phases along the path to the widget holding the pointer, or else the one under it, in every
window, and the cursor is read again: lane A's lanes of points show the add-point cursor as ⇧
goes down, without the pointer moving (C++ `modifierKeysChanged` -> `updateMouseCursor`; v0.44.0).
The test harness's `hold` and `release_modifiers` report the change the same way.

## Keyboard and focus

**Keys are the toolkit's own types** (`KeyEvent`, `Key`, `NamedKey`, `ImeEvent`): the editing and
navigation keys by name, everything else as a character or `NamedKey::Other`. The W3C
`keyboard-types` crate would have been a new dependency for a list the toolkit mostly does not use,
and each platform adapter translates either way.

**One widget per window has the focus**, or none:

- a widget takes it with `request_focus`, usually on a press, or gives it to a child with
  `focus_widget`. The change happens once the running dispatch is over, and the widget that loses
  it hears `on_focus(false)` before the one that gets it hears `on_focus(true)`;
- a press anywhere outside the focused widget and its descendants takes the focus away **before
  the press is dispatched**, so a text field commits before the click lands;
- keys travel from the root to the focused widget and back, in the three phases; with no focus
  they go to the root alone, so the app's shortcuts still work;
- input-method text goes to the focused widget only. While focused, a widget may ask for text input
  with the area for the candidate window (`set_ime_area`), which the adapter reads with
  `Ui::ime_area`. Losing the focus ends text input;
- **the clipboard** is a trait the platform adapter fills (`Ui::set_clipboard`); until then, and in
  tests, it lives in memory.

**Navigation.** A widget that can take the focus says so (`Widget::accepts_focus`). Tab that no
widget took moves the focus to the next such widget in tree order, and Shift-Tab to the previous,
wrapping around. Widgets that cannot be seen (no size, cut away) are skipped. A text field takes
Tab itself: it commits, and moving on is its caller's choice.

**The focus ring** is the toolkit's, drawn around the focused widget (outside it, theme tokens
`focus.ring` and `focus.ring.width`), and **only when the keyboard moved the focus**, as the web's
`:focus-visible`. Tab, a key handler giving the focus away, or an assistive technology show it; a
press does not. Moving the focus repaints the old and the new widget.

**AccessKit** reports the focused widget as the tree's focus. A focusable widget gets the Focus
action, and an assistive technology's Focus moves the focus as the keyboard does.

**Shortcuts.** `Shortcut` is a key with modifiers. It is read from text (`"Cmd+Shift+Z"`,
`"Ctrl+Alt+F5"`, the macOS form `"⇧⌘Z"`), matched against key events (a letter in either case,
exactly these modifiers), and written as the platform writes it: ⇧⌘Z on macOS, Ctrl+Shift+Z
elsewhere. Cmd is the platform's command modifier (⌘, or Ctrl); Ctrl is the literal Control key on
macOS. `ShortcutMap` maps shortcuts to commands, one command per shortcut and any number of
shortcuts per command. **The toolkit only routes**: a key goes to the focused widget first (so Space
types a space in a field), and a key that no widget took reaches the app (`App::key` in the winit
adapter), which looks it up. The command registry, the default bindings and their persistence
(`keymappings`) are the app's, in `zonus-app-core`.

**Actions bubble.** An action a widget submits is offered first to its ancestors, nearest first
(`Widget::on_child_action`), and reaches the app only if none takes it. That lets a widget own a
field it opens: `NumberEntry` takes its field's actions and reports numbers instead.

## Accessibility

Every widget has an AccessKit role and fills its node with `Widget::accessibility`; the toolkit
adds the bounds (physical pixels) and the children. `Ui::access_update(window, full)` builds:

- the whole tree when `full`: the first update, or when an assistive technology attaches. The
  AccessKit tree is built lazily, and the spike's first query after launch saw nothing;
- otherwise, only the nodes that changed: a request, a move, or a child added or removed.

`Ui::access_action` routes an action request to its widget's `on_access`. The focused widget is
reported as the focus, the window's own node when no widget has it.

**Names and roles VoiceOver can read** (`docs/hand-checks.md`). `Combo`, `Meter`, `NumberEntry`
and `VirtualList` take a name (`with_label`) beside their value. The dock and a native host are
groups: AccessKit for macOS (0.27) maps a pane, like a generic container, to `AXUnknown`, a role
VoiceOver does not know. A scroll view keeps AccessKit's scroll view role, and is `AXUnknown`
on macOS for the same reason (on Linux AT-SPI reads it as a plain panel).

**The tree's root is the window's frame, a node of role `Window`**, and the app's root is its
first child. AccessKit's platform adapters leave out a generic container that does not have the
focus, the root included. Until step 8 the root was the app's root, a `Container`, which is a
generic container. While nothing had the focus it was reported as the focus and kept; once Tab took
the focus elsewhere, accesskit_unix dropped it, and AT-SPI lost the whole tree. The Linux smoke
test found it in step 8 (its rule: `accesskit_consumer`'s `common_filter`). The popup layer is a
generic container too, which AT sees through, so the popups appear as the window's children.

## Themes

Every colour, metric and text style a widget draws with is a **token** of the active `Theme`,
looked up for the widget's state (`WidgetState`: hovered, pressed, focused, disabled, selected,
checked):

- a token may have a value per state, `field.border:focused`. A lookup tries the active states in
  priority order (disabled, pressed, checked, selected, focused, hovered), then the plain token;
- a missing colour token draws `Theme::MISSING`, a loud magenta, so it is seen rather than hidden.
  A test checks that the neutral theme defines every token the toolkit's widgets use;
- **a colour written into a widget is a bug.** A test scans the toolkit's and the gallery's sources
  and allows a colour only in `display.rs` (the colour type), in a `theme.rs` (the toolkit's
  neutral theme; an app's theme module) and in `theme_file.rs` (which reads colours from text).

Widgets read tokens through their contexts: `ctx.colour(token, state)`, `ctx.theme()`,
`ctx.state()`. The toolkit's own tokens are in `zonus_ui::tokens`. A label, a field or a number
names a text style token rather than taking a style. The neutral theme is the toolkit's; an app
extends it, as the gallery's `theme.rs` does, or brings its own. Zonus's tokens and its built-in
themes (Dark, Light, High Contrast) belong in `zonus-theme`.

**Switching** with `Ui::set_theme` gives every widget `theme_changed`, so it drops what it derived
from the old theme (laid-out text carries its colour). Every widget then repaints once. Layout runs
again only when a metric or a text size changed (a test checks both).

**Theme files** (`theme_file.rs`) are JSON: a `name`, a `base` (a theme of the set), and the
tokens it overrides, in `colours` (`#RRGGBB` or `#RRGGBBAA`), `metrics` (numbers) and `text`
(any of `size`, `weight`, `colour`, `line_height`; the rest is the base's style of that token, or of
its plain token for a state the base lacks):

- what a file gets wrong falls back to the base, token by token (or field by field, in a text
  style), and comes back as a `ThemeIssue` naming the token and the problem. That covers a bad
  value, an unknown section and an unknown base. No base, or an unknown one, means the set's
  default theme, so a loaded theme has every token its base has. A file that is not a JSON object
  is refused, and the app keeps the theme it has;
- `ThemeSet` holds the app's themes: the built-in ones (the first is the default) and the
  user's. `load_dir` reads every `*.json` file of a folder in file-name order, so a user theme can
  build on one whose file sorts before it; a user theme named like a built-in one is refused;
- `Theme::to_json` writes every token, in name order, and reads back as the same theme (a test
  checks it). It is what a user theme starts from.

**Theme variants** (v0.19.0, for floating windows): a file's `variants` section names, per
variant, the tokens that differ, in the same three sections (`"variants": { "floating": {
"colours": { "panel": "#31353b" } } }`); `Theme::variant(name)` is the theme with them, the rest
the theme's, and an unknown variant is the theme. A window shown in a variant
(`Ui::set_window_variant`) resolves every token through it: the paint, the layout (a label's text
colour is laid out with it) and `WidgetCtx::theme`, which is now the widget's window's theme;
`Ui::theme` stays the app's, and `Ui::window_theme(window)` is a window's. A file's variants are
its own, not its base's: a light theme built on the dark neutral one would otherwise float in
dark values. A variant names state tokens too where it moves their base (`dock.tab:selected`
above a lighter panel), since a state token the variant leaves out is the theme's.
`ThemeSet::check(&theme.variant("floating"))` checks a variant's contrast; the tests check
every variant of the neutral and the gallery's themes (lane I found the neutral `floating` failing
`check.border` on its lighter panel, 2.85:1; v0.21.1 lightens the edges it names).

The toolkit's neutral theme stays in code, so that an app always has a usable theme without
reading a file. Where an app keeps its user themes is the app's choice (Zonus: `themes/` in its
settings folder).

**Contrast is tested, not hoped for** (`contrast.rs`). A `ContrastPair` is an ink (a colour token,
or a text style token's colour) over layers of colour tokens, bottom first, looked up in one
widget state:

- translucent layers and inks are composited in order, over black when the bottom layer is
  translucent too, so a selection or a stripe is judged as it is seen;
- the minimums are WCAG 2's: 4.5:1 for text (`ContrastPair::text`), 3:1 for a control's parts, a
  focus ring and a mark (`ContrastPair::ui`). Disabled text (`.disabled()`) is held to 3:1:
  WCAG leaves it out, but a control nobody can read cannot be understood as disabled either;
- `toolkit_contrast_pairs` names the toolkit's widgets' pairs: body, control, field, caption,
  number, tooltip, menu, tab and row text on their fills; text on a selection, a highlight, a
  stripe and a selected row; a button's text on both ends of its face, hovered, pressed and
  disabled; the focus ring, a focused field's border, check boxes, switches, sliders, knobs,
  progress, scroll thumbs and meter holds. An app adds its own (`ThemeSet::add_contrast_pairs`);
- a pair whose tokens a theme lacks is skipped (a missing token is the coverage test's business);
- `ThemeSet::check` lists the pairs a theme fails, each with its ratio and minimum.
  `load_file` adds them to a user theme's issues and loads the theme all the same.

The first run of the check failed the neutral theme on 12 pairs: disabled text, a field's
caption, menu shortcuts, the menu highlight and a pressed button under their text, check-box
borders and scroll thumbs. All are fixed. The pressed button now has white text on a darker face.

**The window's clear colour** is a token too (`window`): the adapter clears each frame to the
active theme's, so a light theme does not flash dark while a window resizes. Before, it was a
colour in `WindowSpec`, which a theme could not reach.

**The gallery's themes** are files (`crates/zonus-ui-gallery/themes/`), embedded: Dark (the
neutral theme plus the gallery's own tokens), and Light and High Contrast over Dark. A test reads
each without an issue and checks every pair, the toolkit's and the gallery's (headings, names and
lanes on their fills, a clip's drop mark, the bin's edge). Its first run failed three; they are
fixed. A combo beside the note field switches the theme at run time; "Load a theme…" in the dock's
controls reads a user's file through the file dialog, prints its issues and switches to it
(`Combo::set_items` gives the combo the new list). `ZONUS_UI_THEME=<name>` starts the gallery, or
a snapshot, on another built-in theme, and the smoke test compares a snapshot of each.

**Following the OS** (`zonus_ui::Appearance`, `App::appearance_changed`, `Shell::appearance`).
The adapter reports the OS's appearance, dark or light, and the app switches between a dark and a
light theme of its choosing:

- macOS and Windows tell winit: `ActiveEventLoop::system_theme` at start, before `App::start`, and
  a window's `ThemeChanged` after. Every window reports the change; the app hears it once;
- on Linux and the BSDs winit knows nothing (X11 answers `None`, Wayland only the theme of the
  decorations the app set). A thread asks the freedesktop settings portal for
  `org.freedesktop.appearance` `color-scheme` (`ReadOne`, or the older `Read`, whose answer is a
  variant in a variant) and listens for `SettingChanged`, over `zbus`, which AccessKit already
  brings in (`platform/portal.rs`). It subscribes before it reads, so a change between the two is
  not lost. "No preference" (0) is light, as desktops draw it. Without a portal the thread ends
  and nothing is reported (with `ZONUS_UI_TRACE`, a line says why);
- the gallery follows until a theme is chosen in the combo or loaded; the dock's "Follow the
  system" toggle turns it back on. It follows with Dark and Light. `ZONUS_UI_THEME` starts it on a
  theme, not following.

**The global UI scale** (`ui_scale.rs`, `Ui::set_ui_scale`, 0.5 to 3) makes the whole interface
larger or smaller, and is no widget's concern. The platform keeps speaking its own logical pixels:
window sizes, the pointer (and a trackpad's pixel deltas) and window positions come in in them,
and the IME area and native views' places go out in them. The toolkit lays out in its own pixels,
each `ui_scale` platform pixels, and draws at the platform's scale times the UI scale, so text is
rasterised for the size it is shown at. A window keeps its size on the screen while its content
grows. Changing it lays out and paints every window again. The gallery binds ⌘= and ⌘− (a
quarter at a time) and ⌘0; `ZONUS_UI_SCALE` starts it, or a snapshot, at another scale.

## Drawing

**Keeping the instance list in step** (`zonus-ui-wgpu/src/window.rs`, `shapes.rs`). Each widget
has a range of the window's instance list, in paint order, and a frame rewrites only the ranges of
widgets that repainted or moved:

- a range has room to spare: the widget's primitive count rounded up to a power of two, never
  shrinking, the unused slots empty (no area). A changed count within the room is rewritten in
  place; only a count past it, or a widget added or removed, rebuilds the list. A widget's room
  is kept across rebuilds;
- what changed is uploaded as spans, not as one span over everything between the first and the
  last change; spans within 64 instances are merged, since each copy costs its validation when
  the encoder finishes. They go through a staging belt, copied in the frame's own encoder before
  the pass;
- a glyph's atlas entry is found with a fast hash (FxHash's multiply-rotate); its run's variation
  coordinates are hashed once per run.

The step 15 bench showed why: the clip names change their count on every zoom frame, which
rebuilt and uploaded the whole window (1 MB, up to 5 ms), and the 128 meters at the top and the
bottom of the window uploaded everything between them (300 kB) on every frame.

**Primitives** (`DisplayList`, recorded through `PaintCtx`):

| primitive | `PaintCtx` | what |
|---|---|---|
| `Rect` | `fill`, `rounded`, `bordered`, `stroke` | a rectangle with a radius per corner, filled with a colour or a two-stop linear gradient, with an optional border inside its edge |
| `Shadow` | `shadow` | the Gaussian-blurred silhouette of a rounded rectangle, reaching about three standard deviations past it |
| `Line` | `line`, `polyline` | a straight line of a width with round ends, drawn as the distance to a segment (a capsule) in the same shape shader; a polyline is a run of them, its joints the round ends overlapping (an envelope, a tempo ramp, a knob's arc) |
| `Text` | `text` | laid-out text: the layout's own glyph runs (font, size, variation coordinates, colour, glyph positions relative to the layout), shared, with the origin they are drawn at; one instance per glyph |
| `Surface` | (`SurfaceView`) | a rectangle given to the app's GPU drawing (see GPU surfaces) |
| `Image` | `image`, `rounded_image`, `icon` | a registered image stretched over a rectangle, with rounded corners; `icon` keeps only its alpha and colours it with a tint |
| `PushClip` / `PopClip` | `push_clip`, `pop_clip` | cuts what follows to a rounded rectangle; clips nest |

**One shader draws them all** (`zonus-ui-wgpu/src/shapes.rs`). Each drawing primitive is one
instance: the quad to cover, the shape, its radii, its clip (rectangle and radius), the gradient
points, three colours, the border width, the blur and the kind. The fragment shader evaluates the
signed distance to the rounded rectangle:

- **coverage** is the distance in physical pixels, clamped. An edge on the pixel grid is therefore
  crisp, and an edge between pixels covers both halfway;
- **a border** is the difference between the shape's coverage and the coverage of the shape
  inset by the border width, with the radii shrunk by the same amount;
- **a shadow** is `0.5 * (1 - erf(d / (sigma * sqrt 2)))` of the distance. That is exact for a
  straight edge and an approximation at corners;
- **the clip** is a second distance, to the clip's rounded rectangle, so rounded clips are
  anti-aliased too.

The output is premultiplied and blended as such. Colours go to a non-sRGB target as they are, so a
token's hex value is the pixel on screen.

**The clip stack** is resolved on the CPU while instances are built. It starts at the widget's
`paint_clip`, and each push intersects the current clip. A clip has one radius: the inner one's
when one clip lies inside the other, and none otherwise. A list's clip stack never reaches the
children.

**Instances per widget.** Each widget's instances sit at a fixed range of one buffer, in paint
order. A frame rewrites the ranges of the widgets it reports as repainted or moved, and uploads
only the span between the first and the last changed instance. A frame that changed nothing
uploads nothing. A change in the widget count, or in one widget's primitive count, rebuilds the
list. That is why `DisplayList` keeps empty and transparent primitives, and why a widget whose
content comes and goes, like a meter, should record the same primitives every time.

The whole surface is drawn each frame. Presenting only the damage is the later optimisation the
spike pointed to, and `FrameReport::damage` is already there for it.

**Measured on 2026-10-19** (debug build, macOS, the gallery): with the 32 meters animating, each
frame rewrites 64 instances, 6.9 kB, and the list is rebuilt only once, at start. The worst frame
took 3 ms of CPU. The Linux smoke test's snapshot (lavapipe) differs from the macOS one (Metal) by
at most 1/255 in any channel.

## Text

**Fonts.** The toolkit bundles **Inter** (variable, every weight in one 880 kB file; SIL Open Font
License 1.1, `crates/zonus-ui/fonts/` with its licence) and uses it by default. Text therefore looks
the same on every platform and in every snapshot: the Linux smoke test's snapshot, text included,
matches the macOS one. Symbols Inter lacks come from a second bundled font, **Noto Sans Symbols
2** (1.2 MB, the same licence), named after Inter in every family list: fontique falls back only
by script, and symbols are the common script, so before v0.13.0 the app's ✕ ❄ ▸ ▾ drew as empty
boxes (lane J, 2026-10-22). v0.13.0 took them from the system's symbol fonts; v0.14.0 bundles
them, the person's choice, so they too look the same everywhere. A test lays them out with no
missing glyph and from a bundled font. System fonts stay on after both: `SYMBOL_FAMILIES` (Apple
Symbols, Zapf Dingbats, Segoe UI Symbol, DejaVu Sans) for symbols neither has, and fontique's
fallback by script for the rest (CJK, for instance). On Linux, parley's font database loads fontconfig at run time (`dlopen`), so building
needs no fontconfig headers, and a system without fontconfig still runs on Inter. An app can
register its own fonts and choose the default family (`Ui::text_system`).

**Layout** is parley's, in logical pixels: `Ui::text_layout`, `WidgetCtx::text_layout` and
`MeasureCtx::text_layout` give a `TextLayout` (width, height, lines, glyph runs), wrapped at a
maximum width when given. `Widget::measure` gets a `MeasureCtx` for this, so a widget can size
itself to its text inside a taffy layout.

**`Label`** is the toolkit's text widget. In a taffy layout it asks for the width of its longest
line (min-content is its longest word) and the height of its lines at the width it gets. It wraps
at its placed width plus one pixel. Taffy snaps the width to physical pixels, and wrapping at
exactly that could push the last word to a new line. `set_text` lays out its row again.

**Glyphs** are rasterised by swash as coverage masks, unhinted, into the window's atlas. They are
stored white with the coverage as alpha, and drawn through the image path with the text colour as
the tint, one instance per glyph:

- the baseline is snapped to the physical pixel grid;
- horizontally a glyph is snapped to a quarter of a physical pixel, and the quarter is part of
  its atlas key along with font, size in physical pixels, variation coordinates and glyph id;
- a glyph is rasterised once per key; repainting the same text adds nothing to the atlas (a test
  checks it);
- the window's scale is part of the size, so text is rasterised at the device's resolution (a
  stem's ink at scale 2 is 2.01 times that at scale 1, also tested).

**Tabular figures** (v0.39.0, lane A: the transport's read-outs jiggled as their digits
changed): `TextStyle::tabular_figures` lays text out with the font's `tnum` feature, so every digit
is as wide as every other (Inter's are proportional by default); `Label::tabular()` asks for it
whatever its token says, and a theme file's text style may set `"tabular_figures": true`. Off by
default. A test finds "111" and "000" of different widths without it and the same with it.

**Turned text** (v0.28.0, lane J: the C++ mixer draws a separator's caption on its side):
`PaintCtx::text_turned(layout, origin, TextTurn)` draws a layout a quarter turn clockwise (it
reads top to bottom) or counter-clockwise (bottom to top), `origin` the turned box's top left;
`Label::turned` is a one-line label that measures as its box on its side. Only quarter turns: the
renderer places each glyph's upright atlas mask in whole physical pixels from the turned box and
the shader reads it along the other axis (`Instance::params.z`), so nothing is resampled; a test
renders text both ways at scale 1 and 2 and finds the upright pixels turned, exactly. Hit testing
and assistive technologies see the widget's own (turned) rectangle; the text stays its value. No
general paint transform: nothing else has asked for one, and quarter turns keep glyphs sharp.

**Not yet:** ellipsis, rich text (several styles in one label), colour emoji (they draw as their
outlines), selection and editing (step 5). A text whose glyph count changes rebuilds the window's
instance list, like any change in a widget's primitive count.

## Text fields and in-place editing

The C++ app's in-place editing is the
specification. The toolkit provides its generic half; what a name may be (`model/NameEdit`) and how
a typed number is read (`model/TypedValue`) are the app model's, lane A's.

**`TextField`** is one line of editable text on parley's `PlainEditor`:

- it supports typing, selection by keys and by pointer (a word on a double-click, everything on a
  triple-click), and each platform's word and line keys: Option and ⌘ on macOS, Ctrl, Home and
  End elsewhere (`platform/`);
- it has copy, cut and paste through the clipboard; a paste into one line turns line breaks into
  spaces;
- **undo inside the field**: a run of typing is one step, a run of deleting another, and anything
  else is a step of its own. It never reaches the project's undo;
- input-method composing: a Czech dead key arrives as a preedit, then as committed text;
- `FieldOptions`: allowed characters, a maximum length, centred (a value) or left-aligned (a name),
  a dimmed caption before the text, a dimmed `placeholder` where the text goes while the field is
  empty (v0.30.0, lane G's "Search effects…"; AccessKit's placeholder), colours; for a picker's field (lane I, v0.18.0)
  `navigation_keys` hands Up and Down to the app (`FieldAction::Navigate(-1 | 1)`) and
  `stay_open` keeps the field after Enter's commit, its text selected for the next query;
- **the only way to lose what was typed is Escape.** Return, Tab (and Shift-Tab, reported with its
  direction) and losing the focus commit. It hands over raw text: trimming and checking are the
  caller's;
- **one field at a time** follows from the focus: focusing another field takes it from this one,
  which commits;
- `sit_out_clicks` ignores presses within the double-click interval after the field got the focus,
  so the double-click that opened a field over a name does not select one word in it;
- a ⌘ shortcut it does not know (⌘S) is not handled, so it goes on to the app;
- the caret blinks on a timer and is always one primitive, transparent when off, so a blink
  rewrites in place. The text scrolls just enough to keep the caret in view, never further than
  the text needs. Until the field's first layout it has no size, so the scroll and the IME area
  wait for it: a field focused as it opens (in place) once scrolled its whole text away;
- a modifier key alone is not the field's; it goes on to the app.

**The gesture** (`EditPress`, `opens_field`, `DeferredOpen`) is `ClickToEdit.h`, with its truth
table as a test. A plain, undragged click on the text of what was already selected opens the
field; the first click selects. Where a double-click means something else, `DeferredOpen` waits out
the double-click interval and any press cancels it.

**`NumberEntry`** is a number that is dragged or typed. Dragging up or down changes it live
(`NumberAction::Changed`) and commits once on the release (`Committed`). That is the app's gesture
pattern, where only the commit becomes an undo step. Shift drags ten times finer. A click that did
not move opens a centred field over the value; the caller's parser reads what was typed, and the
result is held to the range. Text that is not a number, and Escape, change nothing. After the
field closes, **Tab moves the focus on** (Shift-Tab back), as the in-place design says, while
Return and Escape leave it on the entry and a click away leaves it where the click put it.
`WidgetCtx::focus_next` is the step a widget takes for that. The arrows step a focused entry, and
Return opens its field.

**Checked on the real input paths** (2026-10-19): on macOS, CGEvent clicks and key events carrying
Unicode typed "Čaj s medom, ďábelské ódy" into the gallery's field, and Return committed it intact.
On Linux the smoke test types Czech through X11 key events (below). A person typed with a Czech keyboard
on macOS (dead keys, word moves, the clipboard, renaming in place); an input method with a candidate
window has not been tried by hand yet.

## Images and icons

**Sources** (`zonus-ui/src/image.rs`, CPU only):

- `Raster`: 8-bit RGBA, premultiplied. It comes from `Raster::from_png` (any PNG colour type and
  bit depth, through `png` 0.18) or from straight RGBA pixels;
- `Vector`: a parsed SVG (`resvg` 0.48 with its default features off, so no text and no system
  fonts; icons carry none).

The app registers an image once (`Ui::add_image`) and widgets draw it by its `ImageId`. Ids are
never reused, so a removed image draws nothing rather than another one. An icon takes the tint
it is drawn with (a button's or a row's ink) unless its image keeps its colours
(`Ui::set_image_keeps_colours`): the renderer then ignores the tint wherever it is drawn, for a
picture the user brought (v0.32.0, lane I: an imported toolbar icon, which C++ never tinted).

A picture that changes while it is shown is one image replaced, not a new image each time:
`Ui::replace_image(id, image) -> bool` gives the id new content (false for an id that is not
registered) and bumps its version (`Ui::image_version(id) -> Option<u64>`, 0 when added), and
the widgets whose display lists draw it repaint (v0.66.0, after a JSFX `@gfx` software view went
dark: it added a new image for every frame it drew, about 30 a second, and removed the previous
one, so the atlas, which evicts nothing, was full within seconds and drew none of it). The
renderers' caches keyed by the id (the atlas, `zonus-ui-raster`'s sources) compare the version
they hold and make the image again when it changed.

**The atlas** (`zonus-ui-wgpu/src/atlas.rs`) is one RGBA texture per window, packed in shelves
with a one-texel gutter:

- a raster image is uploaded once, at its own size, and the sampler scales it (linear, no
  mipmaps: strong minification will alias). Replaced (`Ui::replace_image`), it is uploaded again
  when next drawn: into the same texels while its size is the same, so a streamed view takes no
  new room however many frames it shows; at another size into a new place;
- a vector image is rasterised for every pixel size it is drawn at, so an icon is sampled one texel
  per pixel and stays sharp at any scale;
- when the texture is full it doubles, up to 4096, and the old texels are copied over on the GPU.
  Entries never move, and instances carry texel coordinates divided by the atlas size in the
  shader, so a growth changes no instance;
- nothing is evicted yet. A removed image, a replaced image's place at a size it no longer has,
  or an icon drawn at many sizes, keeps its texels until the window closes.

In the shader an image instance samples its texel rectangle, half a texel in from the edges so the
filter never reads the gutter. It is cut by the shape's rounded corners and the clip like any
shape. With a tint, only the texel's alpha is used.

## The winit adapter

`zonus_ui_winit::run(app)` owns the event loop:

- winit (0.31, a beta pinned exactly: `docs/foundations.md`) events become `Ui` calls; pixel
  scroll deltas and positions are converted to logical pixels. winit delivers macOS trackpad momentum as ordinary deltas whose phase it cannot
  tell from a finger's, so `ScrollPhase::Momentum` never appears; scrolling does not need it
  (see Scrolling);
- after each event, the widgets' actions go to `App::actions`;
- in `about_to_wait` the adapter fires due timers, pushes incremental AccessKit updates, sets the
  cursor, and requests a redraw for every window where `Ui::needs_frame` is true. Then it sleeps
  until the next timer or OS event. Redraws are paced by `Fifo` presentation, with one frame
  queued to the display at most (`DEFAULT_FRAME_LATENCY`; `Shell::set_frame_latency` sets more):
  with two, what follows the pointer (a drag, a rubber band, the arrangement's mouse line, the
  overlay's cable) was drawn a vsync later, and lane A's user saw the mouse line trail the
  pointer (2026-10-23). The step 15 bench shows the cost: the UI's CPU unchanged, a missed frame
  or two a run instead of none or one (`bench/README.md`);
- on macOS a window's drawing is anchored at its top left (`platform::anchor_drawing_top_left`,
  the content view's layers' `contentsGravity`): while the user drags an edge, AppKit shows the
  last frame until the next, and with the default gravity it stretched it, the header growing over
  the window (lane G's device window, whose frames lag while its editor lays out; v0.25.0, not
  reproduced in the gallery, whose frames keep up, nor caught by a synthetic drag's screenshot).
  winit's view is flipped, so "top" in a gravity is the bottom of the screen: v0.25.0's
  `topLeft` held the last frame at the bottom and the header jumped; v0.26.0 takes `bottomLeft`
  under a flipped layer (`contentsAreFlipped`, shown by an image smaller than its layer). While
  the user drags the edge (`inLiveResize`), a frame is drawn at once on each `SurfaceResized` and
  presented in Core Animation's transaction (`presentsWithTransaction`, which wgpu reads at each
  frame), so it reaches the screen with the window's new frame and edge, not after them. Only
  one frame per step: that frame keeps its drawable until the transaction commits, after the
  step returns to AppKit, and a second one waited 1 s for a drawable (lane G's trace, v0.26.0);
  later frames are held until the next step or the resize's end (v0.27.1; a synthetic corner
  drag of the gallery: the worst wait 1.0 s and 10 frames before, 1.4 ms and 25 frames after).
  During a live resize only a step's own frame is drawn: one asked for by anything else (a meter,
  a timer, the frame the press on the edge started) went into a transaction no step commits, and
  the step's frame waited 1 s for a drawable instead -- every drag began a second late or ended
  before the window was redrawn (Zonus, v0.46.0; the user's trace: 7 waits of 1.0 s before, the
  worst 17 ms after);
- the AccessKit adapter is created before the window is shown, and the full tree is built only
  when an assistive technology asks for it. It is our own small glue over AccessKit's platform
  adapters (`access.rs`, each platform's part in `platform/`), as `accesskit_winit` exists for
  winit 0.30 only. Its handlers run on the platform's accessibility thread or inside an AppKit
  call, where the `Ui` cannot be reached, so they post to the loop: winit 0.31 has no user events,
  so a queue (`mailbox.rs`) and the proxy's wake-up carry them, as they carry the settings
  portal's appearance on Linux;
- keys and IME events become `Ui::key_event` and `Ui::ime_event`. Whenever `Ui::ime_area`
  changes, the adapter turns the platform's text input on or off and places the candidate window
  at the caret (`ime.rs`, `request_ime_update` with the cursor area only). Space arrives from
  winit 0.31 as the character " "; the toolkit keeps it `NamedKey::Space`. On macOS winit sends composed text only
  as IME events and plain typing only as key events, so nothing arrives twice; the Linux smoke test
  checks the same on X11;
- file dialogs are the platform's own, through `rfd`: `Shell::pick_file`, `pick_files`,
  `pick_folder` and `save_file` take the toolkit's `FileDialog` (title, start folder, proposed name,
  file types; extensions given as `wav`, `.wav` or `*.wav`, and a filter left empty is dropped), so
  no `rfd` type reaches the app. Each is modal to the window it is given and blocks until the user
  answers: `NSOpenPanel`/`NSSavePanel` on macOS, the Common Item Dialog on Windows, the XDG desktop
  portal on Linux (zenity where there is none). `Shell::pick_file_or_folder` (v0.41.0, lane A's
  Open: a `.zproj` folder bundle or a `.zonus` file) takes either in one chooser, the filters
  applying to the files; only macOS offers both at once, and elsewhere it asks for a file. While
  one is open on Linux the toolkit's windows do not repaint; an asynchronous form is left for when the app needs one. The gallery's
  "Controls" panel opens one ("Open files…"). No test opens a dialog: the tests check the options
  only, and the smoke test has no portal;
- alerts too: `Shell::alert` shows the toolkit's `Alert` (a level, a title, a text and one to three
  buttons; none shows OK) as the platform's message box, modal and blocking like the file
  dialogs, and returns the index of the button pressed, or None when it was dismissed. The labels
  go to `rfd` as custom buttons and its answer is mapped back by label (`Alert::answer`, tested);
- `Shell::set_title` retitles a window (a document's name and its unsaved mark);
- `Shell::set_window_size(window, size)` sets a window's inner size in logical pixels, as
  `WindowSpec::size` does at its opening; the widgets see it as a user's resize (a size the
  platform gives at once, with no `SurfaceResized` after, is taken as that event would be).
  `Shell::set_resizable(window, on)` and `WindowSpec::resizable` say whether its edges resize it,
  a frameless window's own edges included. Lane G fits a device window to a plug-in's editor of
  a fixed size with them (v0.24.0; checked by hand: a float window set to 300x250, its right
  edge dragged, still 300 wide). `Shell::set_min_window_size(window, size)` and
  `WindowSpec::min_size` keep its edges from shrinking it below a size (v0.46.0; winit's
  `set_min_surface_size`, which on macOS also grows a window already smaller);
- `Shell::reveal` shows a file or a folder in the platform's file manager, as C++'s
  `File::revealToUser`: a folder opened, a file's folder opened with the file selected. macOS asks
  `NSWorkspace` (`selectFile:inFileViewerRootedAtPath:`, which reports whether Finder showed it);
  Windows runs `explorer` with `/select,"<path>"` (a raw argument: the standard quoting would
  wrap the comma too); Linux calls the freedesktop `org.freedesktop.FileManager1` service
  (`ShowItems`, `ShowFolders`, with a percent-encoded `file://` URI) and falls back to `xdg-open`
  on the folder. The path must exist; it is made absolute but not resolved through links;
- the icon on Apple's grid is the core's (`zonus_ui::app_icon_raster(icon, size)`, and
  `macos_app_icon_png` for its PNG, on any host): the art 824/1024 of `size`, rasterised at that
  size and centred. The Dock's icon is it at 1024 px, and an app's build makes its bundle's
  `.icns` from it at 16 to 1024 px, so the two match (v0.23.0, the Zonus build's request);
- `Shell::set_app_icon` takes the app's icon as one SVG (`Vector`), square and drawn to its
  edges, and fits it to each platform: on macOS the Dock's and the app switcher's, set on
  `NSApplication` while the app runs, drawn 824 px in the middle of a clear 1024 px canvas as
  Apple's grid has it (a bundle's `.icns` is a packaging matter, shown before the app starts);
  on Windows every window's title bar (32 px) and the taskbar (256 px); on X11 and Wayland every
  window's one icon (256 px, scaled by the window manager). Windows opened later get it too.
  winit has no app icon and on macOS ignores window icons, hence the platform module's own;
- a `WindowSpec` can say where the window opens (`at`: its frame's top left, in logical screen
  pixels; Wayland places windows itself and ignores it) and keep it above every ordinary window
  (`always_on_top`, winit's `WindowLevel::AlwaysOnTop`); `Shell::set_always_on_top` pins or
  unpins a window that is open. `Shell::raise_window` brings an open window to the front with the
  keyboard, out of the Dock if it was minimised (v0.30.0, lane G: C++ `toFront(true)` when Edit is
  chosen for a device whose window is open; on macOS AppKit's `makeKeyAndOrderFront`, as winit's
  `focus_window` skips a minimised window; the gallery's "Open a second window" raises it once it
  is open). Neither winit nor the platform keeps a window placed `at` a point
  on the screen, so the app does: `Shell::monitors` gives each monitor's screen and work area
  (`zonus_ui::Monitor`; macOS reads `NSScreen.visibleFrame`, less the menu bar and the Dock;
  Windows and Linux give the whole screen until P7 reads `rcWork` and `_NET_WORKAREA`),
  `Shell::work_area_at` the one at a point (or nearest it, a layout from another machine),
  `Shell::monitor_of` a window's, and `Rect::kept_inside` moves a place onto one, its size kept.
  The Zonus app's FX panel opens so, beside its track; the gallery's
  floating dock panels open beside the second window, pinned, which the macOS checks read back
  (the window server's layer);
- the system clipboard comes from `arboard` (text only, default features off so the `image` crate
  stays out). Where it cannot open one, the in-memory clipboard stays and a line says so;
- an app's own thread wakes the loop with `Shell::waker()` (a `LoopWaker`, `Clone + Send +
  Sync`; `wake` is winit's `EventLoopProxy::wake_up`), so `App::idle` runs soon after with nothing
  else happening: lane I's control surface queues a controller's move on the MIDI thread and
  wakes the loop, as C++'s `AsyncUpdater` did, with no timer polling (v0.20.0). Checked by hand:
  a thread woke the idle gallery after 2 s and its `idle` saw it at once;
- an app with a clock of its own (a scenario, an animation outside the toolkit) advances it in
  `App::idle`, called every time the loop is about to sleep, before the adapter decides which
  windows need a frame; it returns when it wants to wake next, and the adapter wakes at the earlier
  of that and the next timer. `App::frame` reports a window's frame as it happens: `Began` once
  the drawable is in hand (waiting for vsync is not frame work), `Ended` after the submit,
  `Presented` after the present. A frame recorder measures between them;
- `ZONUS_UI_TRACE=1` also prints every key and IME event and whether a widget took it.
- **a window is revealed only after its first frame is presented**: shown earlier, the platform
  fills it with its own background, white on macOS, until that frame lands, and every new window
  (a floated panel's) flashed white. macOS hands out no drawable for a hidden window, nor for one
  just ordered in (it reports it occluded until the window server has placed it), so there a new
  window is shown fully transparent (`NSWindow.alphaValue` 0), drawn once `Occluded(false)`
  arrives, and made opaque after that first present. Elsewhere it stays hidden until then, and a
  platform that reports a hidden window occluded gets it shown at once, so it can never stay
  invisible. The first fix showed the window on that occlusion report, which on macOS is every
  new window, and changed nothing: logged, not assumed, the second time.

**Measured on 2026-10-19** (debug build, macOS, the gallery, `ZONUS_UI_TRACE=1`): one frame at start,
then no frames and 0.0 % CPU while idle. With the 32 meters animating, each frame repaints the 32
meters only and uploads about 1.2 kB; the worst frame took 3.5 ms of CPU in the debug build. A
press through the macOS AX API (`AXPress` on "Start meters") started and stopped the animation, and
`AXDecrement` moved the slider from 100 % to 95 %.

## Test tooling

`zonus-ui-testkit` (step 14) is what tests of the toolkit, and later of the app and the device
editors, drive a UI with. A `Harness` is a `Ui` with a window (more can be added) on a **virtual
clock**: time moves only when the test says (`advance`, which fires every timer that falls due on
the way, in order, at its deadline) or by a millisecond with each simulated event. Timers,
tooltips, double clicks and a wheel's settle are therefore deterministic, whatever the machine's
speed; tests that read `Instant::now()` had made two quick clicks a double click by accident
(the knob test in step 12).

Input is simulated through the entry points the platform adapter calls, in the platform's logical
pixels, and each event is followed by a frame of every window, as the adapter's loop runs one:
`move_to`, `press`, `release`, `click` (always single: if the last press would make it a double
click, the clock first moves past the interval), `double_click`, `right_click`, `drag` (in a given
number of moves), `wheel` and `scroll_pixels`; `key`, `type_text`, `shortcut("Cmd+A")` (through
`Shortcut::press`, so ⌘ on macOS and Ctrl elsewhere), with modifiers `hold`. What the widgets
reported comes back typed: `actions::<T>()`, or `actions_from::<T>()` with each source.

The catalogue's tests (buttons, values, meter, combo, lists, tables, progress and colour) run on
it; their own fixtures, 944 lines, became 562. The older tests keep theirs for now.

**A live tree** (`Harness::live_access`): from then on every frame's incremental AccessKit update
is applied to a tree built from the first full update, with `accesskit_consumer`, the crate the
platform adapters apply them with. An update the platform would reject panics in the test as it
would in the app. It found a real one (2026-10-20, the gallery on macOS with VoiceOver's API
active): a widget moved to another parent, a drag's preview into another window or a dock panel
into another dock, went out without its new parent, whose children had changed; `accesskit_consumer`
refuses a node no node of the update or the tree claims, and the app panicked. Moving a widget now
marks both parents.

**AccessKit queries** (`access.rs`) read the window as an assistive technology does.
`Harness::access` takes the full tree; `get`/`find` a node by role and label (a missing one fails
listing the tree; a node flagged hidden is skipped, as a screen reader skips it: a tab waiting
behind "»"), `all` by role, `of` by widget, `focus`. A node's bounds are in the platform's
logical pixels, AccessKit's physical ones divided by the platform's scale, so `click_on(role,
label)` presses what a screen reader names, at any display or UI scale (a test checks 1x, 2x and
2x at UI 1.5). `access_action` sends an AccessKit action request. `outline` writes the tree as
text, a node a line, indented by depth: role, label, value and states (on, off, mixed, selected,
disabled, hidden, focused), without bounds, so a pixel of layout does not churn it.

**Snapshots** (`snapshot.rs`) compare what a test produced with a reference committed in
`tests/snapshots/` of the crate whose test it is: `assert_text_snapshot!(name, text)` exactly,
`assert_image_snapshot!(name, w, h, rgba)` as PNG within the smoke test's tolerance (at most 0.1 %
of pixels more than 2 of 255 apart in a channel, which covers macOS against Linux's lavapipe). A
mismatch or a missing reference fails, says where (the first differing line; the share of
differing pixels and the worst channel), and leaves what the test got as `<name>.new.<ext>`
(ignored by git). `ZONUS_UI_UPDATE_SNAPSHOTS=1` writes the references instead, and the change
shows in review. One mechanism of our own serves text and images: images need the tolerance
anyway, so `insta` (on the agreed list) is not used.

The gallery renders headless through `snapshot::render` (`--snapshot` writes one to a file), and a
test compares its main window and the dock's "Browser" in Dark, Light and High Contrast with six
references at scale 1. The Linux smoke test runs the same test against the references drawn on
macOS.

## The widget catalog

`docs/widgets/README.md` and `docs/widgets/img/` show every public widget in each state it has
(normal, hover, pressed, focused, disabled, on and off, open, selected...) in each built-in theme
of the gallery (Dark, Light, High Contrast), at scale 2. Both are **generated**: the gallery's
`--catalog DIR` (`crates/zonus-ui-gallery/src/catalog/`, run by `scripts/catalog.sh`) builds one
small window per picture, puts the widget in the state by real input (a pointer moved, pressed,
clicked; the focus given; the tooltip's delay passed), and renders it headless with the
snapshot renderer. A fixed clock, no threads and the bundled font make it deterministic: an
unchanged widget gives a byte-identical PNG, so git stores only what changed. Each widget's text
(purpose, constructor and options, actions, theme tokens) is data beside its states, and a
"Changed in" list per version (`CHANGES`) heads the README.

The rule: the catalog is regenerated in the
same commit as every change to how a widget looks. `tests/catalog.rs` in the gallery fails when a
public widget type (exported from `lib.rs` and implementing `Widget`) has no section.

## The gallery

```bash
cargo run -p zonus-ui-gallery                          # the window
ZONUS_UI_TRACE=1 cargo run -p zonus-ui-gallery         # plus one line per frame
cargo run -p zonus-ui-gallery -- --snapshot out.ppm [WxH]   # headless; sips -s format png out.ppm --out out.png
```

Its layout is a taffy column of flex rows; the meters take the spare width and height. A row of
in-place editing holds a name typed over in place, a `NumberEntry` (tempo) and a free `TextField`;
the gallery prints what they commit. Two buttons have tooltips. At the bottom, an arrangement in miniature: track headers
(no bar of their own) and lanes, two scroll views synced vertically over virtual lists of 2000
rows; the lanes' bar has zoom grips, and the gallery answers a zoom by widening the lanes around
the edge that holds still. A right click on a lane opens its context menu (shortcuts, a disabled
item, a check, a submenu), and the gallery prints the choice; a lane has a tooltip too. The lanes'
clips drag to another lane or place (⌥ or Ctrl copies), with a preview and the place they would
land outlined; the second window's bin deletes clips dragged into it from the first window. The
clips live in a small model the gallery owns (`clips.rs`). The second window is a dock (see
Docking): its tabs move between groups, edges and walls, and float into windows of their own.
`--snapshot out.ppm 640x520 dock` renders it with a tab dragged over the bin.
`--snapshot out.ppm 640x520 menu` renders the menu with its submenu open. A
snapshot at another size (`--snapshot out.ppm 900x300`) shows the layout follow. Its own widgets
(`crates/zonus-ui-gallery/src/widgets.rs`) give way to the catalogue's as step 12 brings them: the
buttons, the ceiling slider and the meters are the catalogue's, and the dock window's "Controls"
tab shows a toggle, a checkbox in its mixed state, a radio group, a combo, a disabled button, a
bipolar pan knob and a fader, and its "Browser" tab a list, a tree and a table on tabs
(`--snapshot out.ppm 640x520 lists`); the controls also have a colour swatch and an indeterminate
progress bar (`--snapshot out.ppm 640x520 colour` opens the picker). The catalogue
(step 12) replaces them. It has no text until step 4.

### Tests

Each crate's integration tests are **one binary**: `autotests = false` and a single `[[test]]`
whose root (`tests/zonus_ui.rs`, `tests/wgpu.rs`, `tests/testkit.rs`) `mod`s every file of
`tests/`, with the shared helpers (`common`) at the root. Cargo would link a binary per file, 48
of them, and macOS assesses each new binary for about 20 s at its first launch (the Zonus lanes'
rule "Fast merges on macOS", 2026-10-22). A new test file is a new `mod` line in that root. One
file's tests: `cargo test -p zonus-ui --test zonus_ui menu_decor::`.

`scripts/check.sh` runs the tests and clippy over the packages changed since `origin/main` and
those that depend on them (`scripts/changed-packages.py`: a change outside the packages, such as
`Cargo.lock`, means the whole workspace; documentation alone, none); `--full` runs everything.
Clippy runs beside the tests in `target/clippy`, its log in `target/clippy.log`.

## The Linux smoke test

`scripts/linux-smoke.sh` runs the P5 brief's Linux check in Docker (`docker/linux-smoke/`):
Ubuntu 24.04, Rust 1.93.1, Mesa's software Vulkan (lavapipe), Xvfb for X11, and the AT-SPI bus.
It stages the working tree under `$HOME` (Docker on the Mac does not see session scratchpads),
and writes a log per step plus `status` with every step's exit code to
`~/.zonus-ui-linux-smoke/log/`.

| step | checks |
|---|---|
| build, test | the workspace builds and its tests pass on Linux; the renderer tests draw through lavapipe |
| snapshot, compare (and `-light`, `-high-contrast`) | the gallery's headless snapshot against the macOS one, in each built-in theme: at most 0.1 % of pixels may differ by more than 2 of 255 per channel |
| window, first-frame | the gallery opens an X11 window and draws |
| atspi | AT-SPI finds the application, the buttons and the slider, and its `click` action presses a button |
| pointer | an X11 click (`xdotool`) presses a button |
| alive | the gallery did not crash during any of it |
| keyboard | Tab and Space press the first button through X11 key events; Ctrl+M reaches the gallery as its shortcut (Cmd is Ctrl off macOS) |
| scroll | three X11 wheel notches over the lanes (found through AT-SPI above their bar, the widest horizontal scroll bar) scroll them: the gallery reports a new offset |
| menu | a right click (X11 button 3) on the lanes opens their context menu; a click on "Insert clip", found through AT-SPI, reaches the gallery as the menu's choice |
| drag | an X11 drag (press, moves, release) takes a clip from a lane to the lane two below; the gallery reports the move |
| dock | the second window (a dock) opened by an X11 click; its "Notes" tab dragged into the "Bin" group, both found through AT-SPI; the gallery reports the drop |
| appearance | a stand-in settings portal (`fake_portal.py`, on the session bus before the gallery starts) says dark; the gallery reads it, then follows `SettingChanged` to Light and back to Dark |
| text | a click into the gallery's text field where AT-SPI reports it, Czech typed through X11 key events (`xdotool type`), Return; the gallery must report exactly that text, once |

It proves function, not performance: software rendering measures Mesa. Run it at least once per
completed work-plan row.

**Runs.** After row 10: every step passed; the dock step dragged the "Notes" tab into the "Bin" group (a drop on leaf [1], centre) through X11 events. After row 9: every step passed; the drag step moved a clip from lane 11 to lane 13 through X11 events. After row 8: the new menu step failed, and the failure was older than step 8. Once the
keyboard step's Tab moved the focus off the root, AT-SPI could no longer reach the AccessKit tree
at all: the root was a generic container, which AccessKit leaves out when it lacks the focus (see
Accessibility). Nothing had asked AT-SPI anything after the keyboard step before. Probes between
the steps, then between the keys, narrowed it to Tab; the same probes on `main` showed the same
loss. The root is now the window's node. While chasing it, the script's staging gained `tar -m`:
files kept their own times, and a target dir built from another checkout looked newer than the
staged sources, so cargo used a stale library. The adapter's trace (`ZONUS_UI_TRACE=1`) now also
prints AccessKit's activation events and every update's size and focus. After row 7: every step passed, the scroll step included. It found that winit 0.30.13
on X11 reports a wheel event on both the press and the release of buttons 4 to 7 (the `4..=7`
arm of `xinput2_button_input` in its `event_processor.rs` ignores the state), so three `xdotool`
notches scrolled six lines (40 to 240 px). Real wheels on X11 normally arrive as XInput2 scroll
valuators, and the emulated button events are then dropped (`XIPointerEmulated`), so this likely
hits only XTest and devices without scroll valuators; that is a reading of the source, not checked
on hardware. Not worked around; the step asserts that the lanes scrolled, not by how much. After row 6: every step passed, the keyboard step included. After row 5: every step passed, including the text step ("Čaj s medom" committed by
Return, typed once). Xvfb has no window manager, so the script gives the window the keyboard focus
itself (`xdotool windowfocus`). Without that, X11 delivered no key events at all. After row 4 (text): every step passed; the snapshots, text included, differ by at most
1/255 per channel. The pointer step now clicks where AT-SPI reports the button, since the gallery's
layout follows its text. After row 3 with images and icons: every step passed, snapshots within 1/255. After
row 3: every step passed, and the snapshots with SDF shapes differ by at most
1/255 per channel.

**First run, 2026-10-19 (after rows 1 and 2):** the build, all tests and the snapshot passed. The
Linux and macOS snapshots were identical, with 0 of 1,024,000 pixels differing. The gallery then
crashed in AccessKit, because the adapter sent an incremental update before the full tree. On Linux
the AccessKit adapter is active from the start; on macOS it activates lazily, so the Mac never
showed this. After the fix every step passed: AT-SPI saw 38 nodes, and the press through AT-SPI
and the X11 click both reached the app.

## Not done yet

- scroll latching (a trackpad gesture staying with the view it started in), and scrolling a focused
  widget into view;
- atlas eviction, and mipmaps for strongly scaled-down images;
- text selection ranges in AccessKit (a field reports its value only).
