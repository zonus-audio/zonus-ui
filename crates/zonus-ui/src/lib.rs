//! The Zonus GUI toolkit: a retained widget tree that redraws only what changed.
//!
//! This crate is the core: the widget arena, event routing, invalidation, timers and the frame
//! scheduler, with no window and no GPU. Platform adapters (winit for the app, `baseview` for the
//! device editors) and the renderer sit on top. `docs/architecture.md` describes the design.

mod buttons;
mod choices;
mod click_to_edit;
mod colour;
mod combo;
mod container;
mod contrast;
mod ctx;
mod cursor_image;
mod damage;
mod dispatch;
mod display;
mod dock;
mod dock_grip;
mod dock_header;
mod dock_ui;
mod drag;
mod event;
mod fader;
mod file_dialog;
mod focus;
mod geom;
mod image;
mod keys;
mod knob;
mod label;
mod layout;
mod list;
mod menu;
mod menu_bar;
mod message_dialog;
mod meter;
mod monitor;
mod native;
mod number_entry;
mod overlay;
mod passes;
mod platform;
mod popup;
mod press;
mod progress;
mod prompt;
mod rows;
mod scroll_bar;
mod scroll_view;
mod shortcut;
mod slider;
mod surface;
mod table;
mod tabs;
mod text;
mod text_edit;
mod text_field;
mod theme;
mod theme_file;
mod timer;
mod tooltip;
mod tree;
mod tree_view;
mod ui;
mod ui_scale;
mod value;
mod virtual_list;
mod widget;

pub use buttons::{Button, ButtonAction, Toggle, ToggleAction};
pub use choices::{CheckAction, CheckState, Checkbox, RadioAction, RadioGroup};
pub use click_to_edit::{DeferredOpen, EditPress, opens_field};
pub use colour::{ColourAction, ColourPopup, ColourSwatch};
pub use combo::{Combo, ComboAction};
pub use container::Container;
pub use contrast::{
    ContrastFailure, ContrastPair, Ink, TEXT_MINIMUM, UI_MINIMUM, check_contrast, contrast_ratio,
    readable_ink, toolkit_contrast_pairs,
};
pub use ctx::{Action, EventCtx, LayoutCtx, MeasureCtx, PaintCtx, WidgetCtx};
pub use cursor_image::CursorImage;
pub use damage::Damage;
pub use dispatch::{MULTI_CLICK_DISTANCE, MULTI_CLICK_INTERVAL};
pub use display::{
    Border, Colour, DisplayList, Paint, Primitive, Radii, TextTurn,
    line_bounds as display_line_bounds,
};
pub use dock::{Dock, DockAction, DockNode, DropPlace, DropZone, PanelInfo};
pub use dock_header::DockButton;
pub use drag::{DRAG_DISTANCE, DragData, DragOver, DragPreview, DropEffect, DroppedFiles};
pub use event::{
    CursorIcon, Modifiers, Phase, PointerButton, PointerButtons, PointerEvent, PointerKind,
    ScrollDelta, ScrollPhase,
};
pub use fader::{
    FaderColours, FaderLayout, FaderLook, FaderMark, FaderSecond, fader_layout,
    fader_proportion_at, fader_y, paint_fader, paint_fader_in,
};
pub use file_dialog::{FileDialog, FileFilter};
pub use geom::{Point, Rect, Size};
pub use image::{
    ImageError, ImageId, ImageSource, Raster, Vector, app_icon_raster, macos_app_icon_png,
};
pub use keys::{Clipboard, ImeEvent, Key, KeyEvent, KeyState, MemoryClipboard, NamedKey};
pub use knob::{Knob, KnobColours, KnobLook, knob_rect_for_ring, paint_knob, paint_knob_in};
pub use label::Label;
pub use list::{List, ListAction};
pub use menu::{Menu, MenuAction, MenuCommand, MenuDecor, MenuItem, MenuPopup};
pub use menu_bar::{MenuBar, MenuBarAction};
pub use message_dialog::{DialogAction, DialogLevel, MessageDialog};
pub use meter::{Meter, MeterSource};
pub use monitor::{Monitor, monitor_at, monitor_for};
pub use native::{NativeChange, NativeHost, NativePlace};
pub use number_entry::{NumberAction, NumberEntry};
pub use overlay::{OverlayChange, ScreenPaint};
pub use popup::Placement;
pub use progress::Progress;
pub use prompt::{Prompt, PromptAction};
pub use scroll_bar::{Axis, GRIP, Grip, ScrollBar, ScrollBarAction};
pub use scroll_view::{ScrollAction, ScrollView};
pub use shortcut::{Shortcut, ShortcutError, ShortcutMap};
pub use slider::{
    Slider, SliderColours, SliderLook, paint_slider, paint_slider_in, slider_proportion_at,
};
pub use surface::{SurfaceId, SurfaceView};
pub use table::{Column, Table, TableAction};
pub use tabs::{Tabs, TabsAction};
pub use text::{
    BUNDLED_FONT, BUNDLED_SYMBOLS_FONT, Glyph, GlyphRun, SYMBOL_FAMILIES, TextLayout, TextStyle,
    TextSystem,
};
pub use text_field::{CommitBy, FieldAction, FieldOptions, TextField};
pub use theme::{Appearance, Theme, WidgetState, tokens};
pub use theme_file::{Loaded, ThemeIssue, ThemeSet};
pub use timer::TimerId;
pub use tooltip::Tooltip;
pub use tree_view::{Tree, TreeAction, TreeItem};
pub use ui::{FrameReport, Ui, WindowKey};
pub use value::{ValueAction, ValueRange};
pub use virtual_list::{RowMaker, VirtualList};
pub use widget::{Widget, WidgetId};

/// parley, re-exported for `FontData` in glyph runs.
pub use parley;

/// taffy, re-exported for its `Style` and the measure types.
pub use taffy;

/// AccessKit, re-exported so widgets and adapters use the same version as the toolkit.
pub use accesskit;
