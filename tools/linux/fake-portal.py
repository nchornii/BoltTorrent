#!/usr/bin/env python3
"""The desktop portal for tools/linux/desktop.sh: it says whether the desktop is dark, and where the buttons of a window
stand. `kill -USR1` turns dark into light and back, as a switch in the desktop's settings would. A window to choose files
is answered at once with the paths in the file $BT_PICK, one a line; without them it is closed.

    fake-portal.py dark|light [button-layout]
"""
import os
import pathlib
import signal
import sys

import dbus
import dbus.mainloop.glib
import dbus.service
from gi.repository import GLib

SETTINGS = "org.freedesktop.portal.Settings"
LOOKS = "org.freedesktop.appearance"
BUTTONS = "org.gnome.desktop.wm.preferences"
CHOOSER = "org.freedesktop.portal.FileChooser"
REQUEST = "org.freedesktop.portal.Request"


class Request(dbus.service.Object):
    @dbus.service.signal(REQUEST, signature="ua{sv}")
    def Response(self, response, results):
        pass


class Portal(dbus.service.Object):
    def __init__(self, bus, dark, buttons):
        super().__init__(bus, "/org/freedesktop/portal/desktop")
        self.values = {(LOOKS, "color-scheme"): dbus.UInt32(1 if dark else 2)}
        if buttons:
            self.values[(BUTTONS, "button-layout")] = buttons

    def value(self, namespace, key):
        try:
            return self.values[(namespace, key)]
        except KeyError:
            raise dbus.DBusException("no such setting", name="org.freedesktop.portal.Error.NotFound")

    @dbus.service.method(SETTINGS, in_signature="ss", out_signature="v")
    def Read(self, namespace, key):
        return dbus.String(self.value(namespace, key), variant_level=2) if isinstance(
            self.value(namespace, key), str) else dbus.UInt32(self.value(namespace, key), variant_level=2)

    @dbus.service.method(SETTINGS, in_signature="ss", out_signature="v")
    def ReadOne(self, namespace, key):
        return self.value(namespace, key)

    @dbus.service.signal(SETTINGS, signature="ssv")
    def SettingChanged(self, namespace, key, value):
        pass

    @dbus.service.method(CHOOSER, in_signature="ssa{sv}", out_signature="o", sender_keyword="sender")
    def OpenFile(self, _parent, title, options, sender=None):
        whose = sender.lstrip(":").replace(".", "_")
        path = f"/org/freedesktop/portal/desktop/request/{whose}/{options.get('handle_token', 't')}"
        file = pathlib.Path(os.environ.get("BT_PICK", "/dev/null"))
        paths = file.read_text().splitlines() if file.exists() else []
        print(title, dict(options), paths, flush=True)
        uris = dbus.Array([pathlib.Path(p).as_uri() for p in paths], signature="s")
        request = Request(self.connection, path)

        def answer():
            request.Response(0 if paths else 1, dbus.Dictionary({"uris": uris} if paths else {}, signature="sv"))
            request.remove_from_connection()

        GLib.timeout_add(100, answer)
        return path

    @dbus.service.method(CHOOSER, in_signature="ssa{sv}", out_signature="o", sender_keyword="sender")
    def SaveFile(self, parent, title, options, sender=None):
        return self.OpenFile(parent, title, options, sender=sender)

    @dbus.service.method(dbus.PROPERTIES_IFACE, in_signature="ss", out_signature="v")
    def Get(self, _interface, name):
        if name == "version":
            return dbus.UInt32(2)
        raise dbus.DBusException("no such property")

    def turn(self):
        now = dbus.UInt32(3 - int(self.values[(LOOKS, "color-scheme")]))
        self.values[(LOOKS, "color-scheme")] = now
        self.SettingChanged(LOOKS, "color-scheme", now)
        return True


dbus.mainloop.glib.DBusGMainLoop(set_as_default=True)
bus = dbus.SessionBus()
name = dbus.service.BusName("org.freedesktop.portal.Desktop", bus)
portal = Portal(bus, sys.argv[1] == "dark", sys.argv[2] if len(sys.argv) > 2 else "")
GLib.unix_signal_add(GLib.PRIORITY_DEFAULT, signal.SIGUSR1, portal.turn)
GLib.MainLoop().run()
