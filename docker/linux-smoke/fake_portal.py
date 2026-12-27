"""A stand-in for xdg-desktop-portal's Settings interface, for the appearance step.

It owns org.freedesktop.portal.Desktop on the session bus and answers ReadOne and Read for
org.freedesktop.appearance color-scheme with the scheme given as the argument (1 dark, 2 light).
SIGUSR1 flips the scheme and emits SettingChanged, as the real portal does when the desktop's
style changes.
"""

import signal
import sys

from gi.repository import Gio, GLib

NAME = "org.freedesktop.portal.Desktop"
PATH = "/org/freedesktop/portal/desktop"
IFACE = "org.freedesktop.portal.Settings"
NAMESPACE = "org.freedesktop.appearance"
KEY = "color-scheme"
XML = f"""<node><interface name="{IFACE}">
  <method name="ReadOne">
    <arg type="s" name="namespace" direction="in"/><arg type="s" name="key" direction="in"/>
    <arg type="v" name="value" direction="out"/>
  </method>
  <method name="Read">
    <arg type="s" name="namespace" direction="in"/><arg type="s" name="key" direction="in"/>
    <arg type="v" name="value" direction="out"/>
  </method>
  <signal name="SettingChanged">
    <arg type="s" name="namespace"/><arg type="s" name="key"/><arg type="v" name="value"/>
  </signal>
</interface></node>"""

scheme = int(sys.argv[1])
connection = None


def call(conn, sender, path, iface, method, params, invocation):
    namespace, key = params.unpack()
    if (namespace, key) != (NAMESPACE, KEY):
        invocation.return_dbus_error("org.freedesktop.portal.Error.NotFound", "no such setting")
        return
    value = GLib.Variant("u", scheme)
    if method == "Read":
        # The old method's answer is a variant in a variant.
        value = GLib.Variant("v", value)
    invocation.return_value(GLib.Variant("(v)", (value,)))
    print(f"{method} -> {scheme}", flush=True)


def acquired(conn, name):
    global connection
    connection = conn
    info = Gio.DBusNodeInfo.new_for_xml(XML).interfaces[0]
    conn.register_object(PATH, info, call, None, None)
    print("portal up", flush=True)


def flip():
    global scheme
    scheme = 2 if scheme == 1 else 1
    connection.emit_signal(None, PATH, IFACE, "SettingChanged",
                           GLib.Variant("(ssv)", (NAMESPACE, KEY, GLib.Variant("u", scheme))))
    print(f"SettingChanged -> {scheme}", flush=True)
    return True


Gio.bus_own_name(Gio.BusType.SESSION, NAME, Gio.BusNameOwnerFlags.NONE, acquired, None, None)
GLib.unix_signal_add(GLib.PRIORITY_DEFAULT, signal.SIGUSR1, flip)
GLib.MainLoop().run()
