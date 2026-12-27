//! Keyboard shortcuts: a key with modifiers, read from text ("Cmd+Shift+Z"), matched against key
//! events, and written the way the platform writes it (⇧⌘Z on macOS, Ctrl+Shift+Z elsewhere).
//!
//! **Cmd is the platform's command modifier**: ⌘ on macOS, Ctrl elsewhere, so one binding serves
//! both. **Ctrl** is the literal Control key on macOS and the same as Cmd elsewhere.
//!
//! The toolkit only routes: a key that no widget takes reaches the app (`App::key` in the winit
//! adapter), which looks it up in its command registry. The registry, the default bindings and
//! their persistence are the app's (`zonus-app-core`); `ShortcutMap` is the lookup they can build
//! on. One shortcut means one command, and a command may have several shortcuts.

use std::fmt;
use std::str::FromStr;

use crate::event::Modifiers;
use crate::keys::{Key, KeyEvent, NamedKey};
use crate::platform::{COMMAND_IS_META, SHORTCUT_SYMBOLS};

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Shortcut {
    /// A character key is stored lower-case.
    pub key: Key,
    /// The command modifier: ⌘ on macOS, Ctrl elsewhere.
    pub command: bool,
    /// The literal Control key on macOS; elsewhere always false (Ctrl is `command`).
    pub control: bool,
    pub shift: bool,
    pub alt: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShortcutError(pub String);

impl fmt::Display for ShortcutError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "not a shortcut: {}", self.0)
    }
}

impl std::error::Error for ShortcutError {}

const NAMED: &[(&str, NamedKey)] = &[
    ("Space", NamedKey::Space),
    ("Enter", NamedKey::Enter),
    ("Return", NamedKey::Enter),
    ("Tab", NamedKey::Tab),
    ("Escape", NamedKey::Escape),
    ("Esc", NamedKey::Escape),
    ("Backspace", NamedKey::Backspace),
    ("Delete", NamedKey::Delete),
    ("Del", NamedKey::Delete),
    ("Left", NamedKey::ArrowLeft),
    ("Right", NamedKey::ArrowRight),
    ("Up", NamedKey::ArrowUp),
    ("Down", NamedKey::ArrowDown),
    ("Home", NamedKey::Home),
    ("End", NamedKey::End),
    ("PageUp", NamedKey::PageUp),
    ("PageDown", NamedKey::PageDown),
    ("Insert", NamedKey::Insert),
];

fn key_from(name: &str) -> Option<Key> {
    if let Some((_, k)) = NAMED.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)) {
        return Some(Key::Named(*k));
    }
    if let Some(n) = name
        .strip_prefix(['F', 'f'])
        .and_then(|n| n.parse::<u8>().ok())
        && (1..=24).contains(&n)
    {
        return Some(Key::Named(NamedKey::F(n)));
    }
    let mut chars = name.chars();
    match (chars.next(), chars.next()) {
        (Some(c), None) if !c.is_whitespace() => Some(Key::Character(c.to_lowercase().collect())),
        _ => None,
    }
}

fn key_name(key: &Key) -> String {
    match key {
        Key::Character(c) => c.to_uppercase(),
        Key::Named(NamedKey::F(n)) => format!("F{n}"),
        Key::Named(k) => NAMED
            .iter()
            .find(|(_, n)| n == k)
            .map_or("?", |(name, _)| name)
            .to_owned(),
    }
}

impl Shortcut {
    pub fn new(key: Key) -> Self {
        let key = match key {
            Key::Character(c) => Key::Character(c.to_lowercase()),
            k => k,
        };
        Self {
            key,
            command: false,
            control: false,
            shift: false,
            alt: false,
        }
    }

    /// A press of this shortcut's key with exactly its modifiers: what a test types for it.
    pub fn press(&self) -> KeyEvent {
        let m = Modifiers {
            shift: self.shift,
            alt: self.alt,
            ctrl: if COMMAND_IS_META {
                self.control
            } else {
                self.command
            },
            meta: if COMMAND_IS_META {
                self.command
            } else {
                self.control
            },
        };
        KeyEvent::press(self.key.clone(), m)
    }

    /// Whether a key press is this shortcut: the same key (a letter in either case) and exactly
    /// these modifiers.
    pub fn matches(&self, e: &KeyEvent) -> bool {
        if !e.is_press() {
            return false;
        }
        let key = match &e.key {
            Key::Character(c) => Key::Character(c.to_lowercase()),
            k => k.clone(),
        };
        let m = e.modifiers;
        let control = if COMMAND_IS_META { m.ctrl } else { m.meta };
        key == self.key
            && m.command() == self.command
            && control == self.control
            && m.shift == self.shift
            && m.alt == self.alt
    }
}

impl FromStr for Shortcut {
    type Err = ShortcutError;

    /// "Cmd+Shift+Z", "Ctrl+Alt+F5", "Space", and the macOS form "⇧⌘Z".
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let err = || ShortcutError(s.to_owned());
        let mut command = false;
        let mut control = false;
        let mut shift = false;
        let mut alt = false;
        let mut rest = s.trim();
        // The symbol form: modifiers are leading symbols, then the key.
        while let Some(c) = rest.chars().next() {
            match c {
                '⌘' => command = true,
                '⌃' => control = true,
                '⇧' => shift = true,
                '⌥' => alt = true,
                _ => break,
            }
            rest = &rest[c.len_utf8()..];
        }
        let parts: Vec<&str> = rest.split('+').map(str::trim).collect();
        let (key, mods) = parts.split_last().ok_or_else(err)?;
        for m in mods {
            match m.to_ascii_lowercase().as_str() {
                "cmd" | "command" => command = true,
                "ctrl" | "control" => control = true,
                "shift" => shift = true,
                "alt" | "option" | "opt" => alt = true,
                _ => return Err(err()),
            }
        }
        // Off macOS, Ctrl is the command modifier.
        if !COMMAND_IS_META && control {
            command = true;
            control = false;
        }
        let key = key_from(key).ok_or_else(err)?;
        Ok(Self {
            key,
            command,
            control,
            shift,
            alt,
        })
    }
}

impl fmt::Display for Shortcut {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let key = key_name(&self.key);
        if SHORTCUT_SYMBOLS {
            // The order of the macOS menus.
            let mods = [
                (self.control, "⌃"),
                (self.alt, "⌥"),
                (self.shift, "⇧"),
                (self.command, "⌘"),
            ];
            let prefix: String = mods.iter().filter(|(on, _)| *on).map(|(_, s)| *s).collect();
            write!(f, "{prefix}{key}")
        } else {
            let mods = [
                (self.command, "Ctrl"),
                (self.alt, "Alt"),
                (self.shift, "Shift"),
            ];
            for (_, name) in mods.iter().filter(|(on, _)| *on) {
                write!(f, "{name}+")?;
            }
            write!(f, "{key}")
        }
    }
}

/// Shortcuts to commands: one shortcut, one command; a command may have several shortcuts.
#[derive(Debug, Clone, Default)]
pub struct ShortcutMap<T> {
    bindings: Vec<(Shortcut, T)>,
}

impl<T: PartialEq> ShortcutMap<T> {
    pub fn new() -> Self {
        Self {
            bindings: Vec::new(),
        }
    }

    /// Binds `shortcut` to `command`; returns the command it was bound to before, if any.
    pub fn bind(&mut self, shortcut: Shortcut, command: T) -> Option<T> {
        let previous = self.unbind(&shortcut);
        self.bindings.push((shortcut, command));
        previous
    }

    pub fn unbind(&mut self, shortcut: &Shortcut) -> Option<T> {
        let i = self.bindings.iter().position(|(s, _)| s == shortcut)?;
        Some(self.bindings.remove(i).1)
    }

    /// The command a key press triggers.
    pub fn find(&self, e: &KeyEvent) -> Option<&T> {
        self.bindings
            .iter()
            .find(|(s, _)| s.matches(e))
            .map(|(_, c)| c)
    }

    pub fn shortcuts_for(&self, command: &T) -> Vec<&Shortcut> {
        self.bindings
            .iter()
            .filter(|(_, c)| c == command)
            .map(|(s, _)| s)
            .collect()
    }
}
