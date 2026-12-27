//! The OS appearance on Linux and the BSDs: winit knows nothing (X11 answers `None`, Wayland only
//! the decorations' theme the app set), so a thread asks the freedesktop settings portal for
//! `org.freedesktop.appearance` `color-scheme` over D-Bus (`zbus`, already in the tree for
//! AccessKit) and listens for its `SettingChanged`. Without a portal there is no appearance.

use zbus::zvariant::Value;
use zonus_ui::Appearance;

use crate::mailbox::{Mailbox, UserEvent};

/// The portal's `color-scheme`: 1 prefers dark, 2 prefers light, 0 has no preference, which
/// desktops draw light (GNOME's "default" style is its light one), so it is light here too.
pub(crate) fn from_color_scheme(value: u32) -> Option<Appearance> {
    match value {
        1 => Some(Appearance::Dark),
        0 | 2 => Some(Appearance::Light),
        _ => None,
    }
}

const DESTINATION: &str = "org.freedesktop.portal.Desktop";
const PATH: &str = "/org/freedesktop/portal/desktop";
const SETTINGS: &str = "org.freedesktop.portal.Settings";
const NAMESPACE: &str = "org.freedesktop.appearance";
const KEY: &str = "color-scheme";

/// The colour scheme in a setting's value: `ReadOne` answers it as a variant, the older
/// `Read` as a variant in a variant.
pub(crate) fn scheme(value: &Value) -> Option<u32> {
    match value {
        Value::U32(n) => Some(*n),
        Value::Value(inner) => scheme(inner),
        _ => None,
    }
}

/// Watches the portal on a thread of its own and sends every appearance it reports, the
/// current one first. The thread ends when the portal goes away.
pub(crate) fn watch(proxy: Mailbox, trace: bool) {
    let spawned = std::thread::Builder::new()
        .name("zonus-ui appearance".into())
        .spawn(move || {
            if let Err(e) = run(&proxy)
                && trace
            {
                eprintln!("zonus-ui appearance: no settings portal ({e})");
            }
        });
    if let Err(e) = spawned {
        eprintln!("zonus-ui appearance: no thread ({e})");
    }
}

fn run(proxy: &Mailbox) -> zbus::Result<()> {
    let conn = zbus::blocking::Connection::session()?;
    // Subscribed before the first read, so a change between the two is not lost.
    let rule = zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface(SETTINGS)?
        .member("SettingChanged")?
        .path(PATH)?
        .build();
    let signals = zbus::blocking::MessageIterator::for_match_rule(rule, &conn, None)?;
    let read = |method: &str| -> zbus::Result<Option<u32>> {
        let reply = conn.call_method(
            Some(DESTINATION),
            PATH,
            Some(SETTINGS),
            method,
            &(NAMESPACE, KEY),
        )?;
        let body = reply.body();
        Ok(scheme(&body.deserialize::<Value>()?))
    };
    let first = read("ReadOne").or_else(|_| read("Read"))?;
    send(proxy, first)?;
    for message in signals {
        let message = message?;
        let body = message.body();
        let Ok((namespace, key, value)) = body.deserialize::<(&str, &str, Value)>() else {
            continue;
        };
        if namespace == NAMESPACE && key == KEY {
            send(proxy, scheme(&value))?;
        }
    }
    Ok(())
}

fn send(proxy: &Mailbox, scheme: Option<u32>) -> zbus::Result<()> {
    proxy.send(UserEvent::Appearance(scheme.and_then(from_color_scheme)));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_portals_colour_scheme_is_an_appearance() {
        assert_eq!(from_color_scheme(1), Some(Appearance::Dark));
        assert_eq!(from_color_scheme(2), Some(Appearance::Light));
        assert_eq!(
            from_color_scheme(0),
            Some(Appearance::Light),
            "no preference is drawn light"
        );
        assert_eq!(from_color_scheme(7), None);
    }

    #[test]
    fn the_scheme_is_read_from_a_variant_or_a_variant_in_one() {
        assert_eq!(scheme(&Value::U32(1)), Some(1));
        assert_eq!(scheme(&Value::Value(Box::new(Value::U32(2)))), Some(2));
        assert_eq!(scheme(&Value::from("dark")), None);
    }
}
