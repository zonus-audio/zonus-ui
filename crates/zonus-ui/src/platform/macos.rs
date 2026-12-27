//! macOS.

/// The shortcut modifier is ⌘.
pub(crate) const COMMAND_IS_META: bool = true;

/// Option moves and deletes by word; ⌘ goes to the start or end of the line.
pub(crate) const WORD_MODIFIER_IS_ALT: bool = true;
/// Redo is ⇧⌘Z only.
pub(crate) const REDO_WITH_Y: bool = false;

/// Shortcuts are written with the menu symbols: ⌃⌥⇧⌘Z.
pub(crate) const SHORTCUT_SYMBOLS: bool = true;

/// ⌥ copies what is dragged.
pub(crate) const COPY_IS_ALT: bool = true;
