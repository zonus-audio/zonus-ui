//! winit's input types to the toolkit's, and back for the cursor.

use winit::event::{ButtonSource, ElementState, Ime, MouseButton, MouseScrollDelta, TouchPhase};
use winit::keyboard::ModifiersState;
use zonus_ui::{
    CursorIcon, ImeEvent, Key, KeyEvent, KeyState, Modifiers, NamedKey, PointerButton, PointerKind,
    ScrollDelta, ScrollPhase,
};

pub fn button(b: MouseButton) -> PointerButton {
    match b {
        MouseButton::Left => PointerButton::Primary,
        MouseButton::Right => PointerButton::Secondary,
        MouseButton::Middle => PointerButton::Middle,
        MouseButton::Back => PointerButton::Back,
        MouseButton::Forward => PointerButton::Forward,
        // Button6 and up, numbered from 0 as winit's discriminants are.
        other => PointerButton::Other(other as u16),
    }
}

/// A press or release. A touch or a pen counts as the mouse button it stands for; a source winit
/// cannot name keeps its code.
pub fn press(state: ElementState, b: ButtonSource) -> PointerKind {
    let b = match b {
        ButtonSource::Unknown(code) => PointerButton::Other(code),
        b => b.mouse_button().map_or(PointerButton::Primary, button),
    };
    match state {
        ElementState::Pressed => PointerKind::Down(b),
        ElementState::Released => PointerKind::Up(b),
    }
}

pub fn modifiers(m: ModifiersState) -> Modifiers {
    Modifiers {
        shift: m.shift_key(),
        ctrl: m.control_key(),
        alt: m.alt_key(),
        meta: m.meta_key(),
    }
}

/// A wheel or trackpad scroll. Pixel deltas arrive physical and leave logical. winit delivers
/// macOS momentum as ordinary deltas, its phase taken from `momentumPhase`, so momentum cannot be
/// told from a finger and `ScrollPhase::Momentum` never appears.
/// `None` for a kind of delta winit may add later.
pub fn wheel(delta: MouseScrollDelta, phase: TouchPhase, scale: f64) -> Option<PointerKind> {
    let delta = match delta {
        MouseScrollDelta::LineDelta(x, y) => ScrollDelta::Lines(x, y),
        MouseScrollDelta::PixelDelta(p) => {
            ScrollDelta::Pixels((p.x / scale) as f32, (p.y / scale) as f32)
        }
        _ => return None,
    };
    let phase = match phase {
        TouchPhase::Started => ScrollPhase::Started,
        TouchPhase::Moved => ScrollPhase::Moved,
        TouchPhase::Ended | TouchPhase::Cancelled => ScrollPhase::Ended,
    };
    Some(PointerKind::Wheel { delta, phase })
}

/// A key event. Keys the toolkit does not name (media keys, a dead key outside an input method)
/// become `NamedKey::Other`; their text, if any, is kept.
pub fn key(e: &winit::event::KeyEvent, modifiers: Modifiers) -> KeyEvent {
    use winit::keyboard::{Key as W, NamedKey as N};
    let key = match &e.logical_key {
        // Space is a character since winit 0.31; the toolkit keeps naming it.
        W::Character(s) if s == " " => Key::Named(NamedKey::Space),
        W::Character(s) => Key::Character(s.to_string()),
        W::Named(n) => Key::Named(match n {
            N::Enter => NamedKey::Enter,
            N::Tab => NamedKey::Tab,
            N::Backspace => NamedKey::Backspace,
            N::Delete => NamedKey::Delete,
            N::Escape => NamedKey::Escape,
            N::ArrowLeft => NamedKey::ArrowLeft,
            N::ArrowRight => NamedKey::ArrowRight,
            N::ArrowUp => NamedKey::ArrowUp,
            N::ArrowDown => NamedKey::ArrowDown,
            N::Home => NamedKey::Home,
            N::End => NamedKey::End,
            N::PageUp => NamedKey::PageUp,
            N::PageDown => NamedKey::PageDown,
            N::Insert => NamedKey::Insert,
            N::Shift => NamedKey::Shift,
            N::Control => NamedKey::Control,
            N::Alt => NamedKey::Alt,
            N::Meta => NamedKey::Meta,
            other => function_key(*other).map_or(NamedKey::Other, NamedKey::F),
        }),
        W::Dead(_) | W::Unidentified(_) => Key::Named(NamedKey::Other),
    };
    KeyEvent {
        key,
        state: match e.state {
            ElementState::Pressed => KeyState::Pressed,
            ElementState::Released => KeyState::Released,
        },
        modifiers,
        repeat: e.repeat,
        text: e.text.as_ref().map(|t| t.to_string()),
    }
}

fn function_key(n: winit::keyboard::NamedKey) -> Option<u8> {
    use winit::keyboard::NamedKey as N;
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
        N::F13,
        N::F14,
        N::F15,
        N::F16,
        N::F17,
        N::F18,
        N::F19,
        N::F20,
        N::F21,
        N::F22,
        N::F23,
        N::F24,
    ];
    keys.iter().position(|k| *k == n).map(|i| i as u8 + 1)
}

/// An input method's event; `None` for what the toolkit never asks for (deleting surrounding
/// text, which it does not offer the input method).
pub fn ime(e: Ime) -> Option<ImeEvent> {
    Some(match e {
        Ime::Enabled => ImeEvent::Enabled,
        Ime::Preedit(text, cursor) => ImeEvent::Preedit { text, cursor },
        Ime::Commit(text) => ImeEvent::Commit(text),
        Ime::Disabled => ImeEvent::Disabled,
        _ => return None,
    })
}

pub fn cursor(c: CursorIcon) -> winit::cursor::CursorIcon {
    use winit::cursor::CursorIcon as W;
    match c {
        CursorIcon::Default => W::Default,
        CursorIcon::Pointer => W::Pointer,
        CursorIcon::Text => W::Text,
        CursorIcon::Crosshair => W::Crosshair,
        CursorIcon::Move => W::Move,
        CursorIcon::Grab => W::Grab,
        CursorIcon::Grabbing => W::Grabbing,
        CursorIcon::NotAllowed => W::NotAllowed,
        CursorIcon::Copy => W::Copy,
        CursorIcon::Alias => W::Alias,
        CursorIcon::EwResize => W::EwResize,
        CursorIcon::NsResize => W::NsResize,
        CursorIcon::NeswResize => W::NeswResize,
        CursorIcon::NwseResize => W::NwseResize,
        CursorIcon::ColResize => W::ColResize,
        CursorIcon::RowResize => W::RowResize,
        CursorIcon::ZoomIn => W::ZoomIn,
        CursorIcon::ZoomOut => W::ZoomOut,
        // Drawn by the toolkit (`cursors::drawn`); this only if the platform refuses it.
        CursorIcon::AddPoint | CursorIcon::RemovePoint => W::Crosshair,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use winit::dpi::PhysicalPosition;

    #[test]
    fn pixel_scroll_deltas_become_logical() {
        let got = wheel(
            MouseScrollDelta::PixelDelta(PhysicalPosition::new(10.0, -40.0)),
            TouchPhase::Moved,
            2.0,
        );
        assert_eq!(
            got,
            Some(PointerKind::Wheel {
                delta: ScrollDelta::Pixels(5.0, -20.0),
                phase: ScrollPhase::Moved
            })
        );
    }

    #[test]
    fn line_deltas_stay_in_notches() {
        let got = wheel(
            MouseScrollDelta::LineDelta(0.0, 1.0),
            TouchPhase::Cancelled,
            2.0,
        );
        assert_eq!(
            got,
            Some(PointerKind::Wheel {
                delta: ScrollDelta::Lines(0.0, 1.0),
                phase: ScrollPhase::Ended
            })
        );
    }

    #[test]
    fn buttons_map_one_to_one() {
        assert_eq!(
            press(ElementState::Pressed, MouseButton::Left.into()),
            PointerKind::Down(PointerButton::Primary)
        );
        assert_eq!(
            press(ElementState::Released, MouseButton::Right.into()),
            PointerKind::Up(PointerButton::Secondary)
        );
        assert_eq!(button(MouseButton::Button8), PointerButton::Other(7));
        assert_eq!(
            press(ElementState::Pressed, ButtonSource::Unknown(42)),
            PointerKind::Down(PointerButton::Other(42))
        );
    }
}
