//! baseview's input types to the toolkit's.

use baseview::{MouseButton, MouseCursor, ScrollDelta as BScroll};
use keyboard_types::{
    Key as BKey, KeyState as BState, KeyboardEvent, Modifiers as BMods, NamedKey as BNamed,
};
use zonus_ui::{
    CursorIcon, Key, KeyEvent, KeyState, Modifiers, NamedKey, PointerButton, ScrollDelta,
};

pub fn button(b: MouseButton) -> PointerButton {
    match b {
        MouseButton::Left => PointerButton::Primary,
        MouseButton::Right => PointerButton::Secondary,
        MouseButton::Middle => PointerButton::Middle,
        MouseButton::Back => PointerButton::Back,
        MouseButton::Forward => PointerButton::Forward,
        MouseButton::Other(n) => PointerButton::Other(u16::from(n)),
        _ => PointerButton::Other(u16::MAX),
    }
}

pub fn modifiers(m: BMods) -> Modifiers {
    Modifiers {
        shift: m.contains(BMods::SHIFT),
        ctrl: m.contains(BMods::CONTROL),
        alt: m.contains(BMods::ALT),
        meta: m.contains(BMods::META),
    }
}

/// A wheel turn. Pixel deltas arrive physical and leave logical.
pub fn scroll(d: BScroll, scale: f64) -> ScrollDelta {
    match d {
        BScroll::Lines { x, y } => ScrollDelta::Lines(x, y),
        BScroll::Pixels { x, y } => {
            ScrollDelta::Pixels((f64::from(x) / scale) as f32, (f64::from(y) / scale) as f32)
        }
    }
}

pub fn key(e: &KeyboardEvent) -> KeyEvent {
    let key = match &e.key {
        BKey::Character(s) if s == " " => Key::Named(NamedKey::Space),
        BKey::Character(s) => Key::Character(s.clone()),
        BKey::Named(n) => Key::Named(named(*n)),
    };
    let text = match &e.key {
        BKey::Character(s) => Some(s.clone()),
        _ => None,
    };
    KeyEvent {
        key,
        state: match e.state {
            BState::Down => KeyState::Pressed,
            BState::Up => KeyState::Released,
        },
        modifiers: modifiers(e.modifiers),
        repeat: e.repeat,
        text: text.filter(|_| {
            e.state == BState::Down
                && !e.modifiers.contains(BMods::CONTROL)
                && !e.modifiers.contains(BMods::META)
        }),
    }
}

fn named(n: BNamed) -> NamedKey {
    match n {
        BNamed::Enter => NamedKey::Enter,
        BNamed::Tab => NamedKey::Tab,
        BNamed::Backspace => NamedKey::Backspace,
        BNamed::Delete => NamedKey::Delete,
        BNamed::Escape => NamedKey::Escape,
        BNamed::ArrowLeft => NamedKey::ArrowLeft,
        BNamed::ArrowRight => NamedKey::ArrowRight,
        BNamed::ArrowUp => NamedKey::ArrowUp,
        BNamed::ArrowDown => NamedKey::ArrowDown,
        BNamed::Home => NamedKey::Home,
        BNamed::End => NamedKey::End,
        BNamed::PageUp => NamedKey::PageUp,
        BNamed::PageDown => NamedKey::PageDown,
        BNamed::Insert => NamedKey::Insert,
        BNamed::Shift => NamedKey::Shift,
        BNamed::Control => NamedKey::Control,
        BNamed::Alt => NamedKey::Alt,
        BNamed::Meta => NamedKey::Meta,
        other => function_key(other).map_or(NamedKey::Other, NamedKey::F),
    }
}

fn function_key(n: BNamed) -> Option<u8> {
    use BNamed as N;
    let keys = [
        N::F1,
        N::F2,
        N::F3,
        N::F4,
        N::F5,
        N::F6,
        N::F7,
        N::F8,
        N::F9,
        N::F10,
        N::F11,
        N::F12,
    ];
    keys.iter().position(|k| *k == n).map(|i| i as u8 + 1)
}

pub fn cursor(c: CursorIcon) -> MouseCursor {
    match c {
        CursorIcon::Default => MouseCursor::Default,
        CursorIcon::Pointer => MouseCursor::Hand,
        CursorIcon::Text => MouseCursor::Text,
        CursorIcon::Crosshair | CursorIcon::AddPoint | CursorIcon::RemovePoint => {
            MouseCursor::Crosshair
        }
        CursorIcon::Move => MouseCursor::Move,
        CursorIcon::Grab | CursorIcon::Grabbing => MouseCursor::HandGrabbing,
        CursorIcon::NotAllowed => MouseCursor::NotAllowed,
        CursorIcon::Copy => MouseCursor::Copy,
        CursorIcon::Alias => MouseCursor::Alias,
        CursorIcon::EwResize => MouseCursor::EwResize,
        CursorIcon::NsResize => MouseCursor::NsResize,
        CursorIcon::NeswResize => MouseCursor::NeswResize,
        CursorIcon::NwseResize => MouseCursor::NwseResize,
        CursorIcon::ColResize => MouseCursor::ColResize,
        CursorIcon::RowResize => MouseCursor::RowResize,
        CursorIcon::ZoomIn => MouseCursor::ZoomIn,
        CursorIcon::ZoomOut => MouseCursor::ZoomOut,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use keyboard_types::Code;

    fn event(key: BKey, state: BState, modifiers: BMods) -> KeyboardEvent {
        let mut e = KeyboardEvent::key_down(key, Code::Unidentified);
        e.state = state;
        e.modifiers = modifiers;
        e
    }

    #[test]
    fn modifiers_keep_their_own_keys() {
        let m = modifiers(BMods::SHIFT | BMods::META);
        assert_eq!((m.shift, m.ctrl, m.alt, m.meta), (true, false, false, true));
    }

    #[test]
    fn pixel_scrolls_become_logical_and_lines_stay() {
        assert_eq!(
            scroll(BScroll::Pixels { x: 10.0, y: -40.0 }, 2.0),
            ScrollDelta::Pixels(5.0, -20.0)
        );
        assert_eq!(
            scroll(BScroll::Lines { x: 0.0, y: 3.0 }, 2.0),
            ScrollDelta::Lines(0.0, 3.0)
        );
    }

    #[test]
    fn a_typed_character_types_its_text_and_a_command_chord_does_not() {
        let k = key(&event(
            BKey::Character("a".into()),
            BState::Down,
            BMods::empty(),
        ));
        assert_eq!(
            (k.key, k.text.as_deref()),
            (Key::Character("a".into()), Some("a"))
        );
        let chord = key(&event(
            BKey::Character("a".into()),
            BState::Down,
            BMods::META,
        ));
        assert_eq!(chord.text, None, "⌘A is a command, not the letter");
        let release = key(&event(
            BKey::Character("a".into()),
            BState::Up,
            BMods::empty(),
        ));
        assert_eq!((release.state, release.text), (KeyState::Released, None));
    }

    #[test]
    fn space_and_named_keys_use_the_toolkits_names() {
        assert_eq!(
            key(&event(
                BKey::Character(" ".into()),
                BState::Down,
                BMods::empty()
            ))
            .key,
            Key::Named(NamedKey::Space)
        );
        assert_eq!(
            key(&event(
                BKey::Named(BNamed::ArrowLeft),
                BState::Down,
                BMods::empty()
            ))
            .key,
            Key::Named(NamedKey::ArrowLeft)
        );
        assert_eq!(
            key(&event(
                BKey::Named(BNamed::F5),
                BState::Down,
                BMods::empty()
            ))
            .key,
            Key::Named(NamedKey::F(5))
        );
        assert_eq!(
            key(&event(
                BKey::Named(BNamed::MediaPlay),
                BState::Down,
                BMods::empty()
            ))
            .key,
            Key::Named(NamedKey::Other)
        );
    }

    #[test]
    fn buttons_map_to_the_toolkits() {
        assert_eq!(button(MouseButton::Left), PointerButton::Primary);
        assert_eq!(button(MouseButton::Right), PointerButton::Secondary);
        assert_eq!(button(MouseButton::Other(7)), PointerButton::Other(7));
    }
}
