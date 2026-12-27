//! Keyboard and text input, independent of the windowing library (winit for the app, `baseview`
//! for the device editors). Our own small set rather than the full W3C key list: the toolkit needs
//! the editing and navigation keys, and the platform adapters translate everything else into
//! `NamedKey::Other` or a character.

use crate::event::Modifiers;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Key {
    /// What the key produces with the current layout and modifiers, e.g. "a", "A", "č", "1".
    Character(String),
    Named(NamedKey),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NamedKey {
    Enter,
    Tab,
    Space,
    Backspace,
    Delete,
    Escape,
    ArrowLeft,
    ArrowRight,
    ArrowUp,
    ArrowDown,
    Home,
    End,
    PageUp,
    PageDown,
    Insert,
    /// F1 to F24.
    F(u8),
    Shift,
    Control,
    Alt,
    Meta,
    /// Anything else (media keys, a modifier the toolkit does not track).
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum KeyState {
    #[default]
    Pressed,
    Released,
}

#[derive(Debug, Clone, PartialEq)]
pub struct KeyEvent {
    pub key: Key,
    pub state: KeyState,
    pub modifiers: Modifiers,
    /// The key is held and the OS repeats it.
    pub repeat: bool,
    /// The text the key types, if any (a dead key types none until the next one).
    pub text: Option<String>,
}

impl KeyEvent {
    /// A press of `key`, typing what a character key types.
    pub fn press(key: Key, modifiers: Modifiers) -> Self {
        let text = match &key {
            Key::Character(s) => Some(s.clone()),
            Key::Named(NamedKey::Space) => Some(" ".into()),
            Key::Named(_) => None,
        };
        Self {
            key,
            state: KeyState::Pressed,
            modifiers,
            repeat: false,
            text,
        }
    }

    pub fn is_press(&self) -> bool {
        self.state == KeyState::Pressed
    }

    pub fn is_named(&self, k: NamedKey) -> bool {
        self.key == Key::Named(k)
    }

    /// A character key, compared ignoring case: `is_char("z")` is true for "z" and "Z".
    pub fn is_char(&self, c: &str) -> bool {
        matches!(&self.key, Key::Character(s) if s.eq_ignore_ascii_case(c))
    }
}

/// Input from an input method: composing text (Czech dead keys, Chinese pinyin) and committing it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImeEvent {
    Enabled,
    /// The text being composed, and the selection inside it in bytes, if any.
    Preedit {
        text: String,
        cursor: Option<(usize, usize)>,
    },
    /// Finished text to insert.
    Commit(String),
    Disabled,
}

/// The system clipboard, as the platform adapter provides it.
pub trait Clipboard {
    fn get(&mut self) -> Option<String>;
    fn set(&mut self, text: &str);
}

/// A clipboard that lives in memory: the default until a platform adapter installs the system's,
/// and what headless tests use.
#[derive(Debug, Default)]
pub struct MemoryClipboard(Option<String>);

impl Clipboard for MemoryClipboard {
    fn get(&mut self) -> Option<String> {
        self.0.clone()
    }

    fn set(&mut self, text: &str) {
        self.0 = Some(text.to_owned());
    }
}
