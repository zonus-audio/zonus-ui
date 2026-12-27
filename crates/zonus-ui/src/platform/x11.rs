//! Linux and other Unix desktops, on X11.

/// The shortcut modifier is Ctrl.
pub(crate) const COMMAND_IS_META: bool = false;

/// Ctrl moves and deletes by word; Home and End go to the start or end of the line.
pub(crate) const WORD_MODIFIER_IS_ALT: bool = false;
/// Redo is Ctrl+Y as well as Ctrl+Shift+Z.
pub(crate) const REDO_WITH_Y: bool = true;

/// Shortcuts are written out: Ctrl+Alt+Shift+Z.
pub(crate) const SHORTCUT_SYMBOLS: bool = false;

/// Ctrl copies what is dragged, as GTK and Qt have it.
pub(crate) const COPY_IS_ALT: bool = false;
