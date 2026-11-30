#!/usr/bin/env python3
"""A program for the dock's Quit, for the end-to-end test: a GTK window and,
if asked, a StatusNotifierItem in the tray, in one process that stays alive
when its window closes (as messengers and game launchers do).

    dock_app.py APP_ID [--tray] [--refuse-close]

APP_ID is its windows' app id and its tray item's `Id`. With
`--refuse-close` the window does not close when asked (a program asking
whether to save first): it says `asked-to-close` and stays. It writes what
happens to stdout, one line each: `window`, `registered NAME`,
`asked-to-close`, `closed`, `terminated`.

Needs PyGObject with GTK 3 and dbus-python; runs on the test's private
session bus and compositor, never the user's.
"""

import os
import signal
import sys

import gi

gi.require_version("Gtk", "3.0")
import dbus  # noqa: E402
import dbus.service  # noqa: E402
from dbus.mainloop.glib import DBusGMainLoop  # noqa: E402
from gi.repository import GLib, Gtk  # noqa: E402

ITEM = "org.kde.StatusNotifierItem"


def say(*words):
    print(*words, flush=True)


class Item(dbus.service.Object):
    def __init__(self, bus, app_id):
        super().__init__(bus, "/StatusNotifierItem")
        self.app_id = app_id

    def props(self):
        return {
            "Category": "ApplicationStatus",
            "Id": self.app_id,
            "Title": "Dock test program",
            "Status": "Active",
            "IconName": "applications-games",
            "IconThemePath": "",
            "ItemIsMenu": False,
            "Menu": dbus.ObjectPath("/NO_DBUSMENU"),
        }

    @dbus.service.method(dbus.PROPERTIES_IFACE, in_signature="ss", out_signature="v")
    def Get(self, iface, name):
        return self.props()[name]

    @dbus.service.method(dbus.PROPERTIES_IFACE, in_signature="s", out_signature="a{sv}")
    def GetAll(self, iface):
        return self.props()

    @dbus.service.method(ITEM, in_signature="ii")
    def Activate(self, x, y):
        say("activate")


def main():
    app_id = sys.argv[1]
    tray = "--tray" in sys.argv
    refuse = "--refuse-close" in sys.argv
    GLib.set_prgname(app_id)
    DBusGMainLoop(set_as_default=True)
    loop = GLib.MainLoop()

    def on_term(*_):
        say("terminated")
        loop.quit()
        return False

    GLib.unix_signal_add(GLib.PRIORITY_DEFAULT, signal.SIGTERM, on_term)

    win = Gtk.Window(title=f"{app_id} window")
    win.set_default_size(420, 300)

    def on_delete(*_):
        if refuse:
            say("asked-to-close")
            return True
        say("closed")
        win.destroy()
        if not tray:
            loop.quit()
        return False

    win.connect("delete-event", on_delete)
    win.show_all()
    say("window", os.getpid())

    if tray:
        bus = dbus.SessionBus()
        name = f"org.kde.StatusNotifierItem-{os.getpid()}-1"
        held = dbus.service.BusName(name, bus)
        Item(bus, app_id)

        def register():
            try:
                watcher = bus.get_object("org.kde.StatusNotifierWatcher", "/StatusNotifierWatcher")
                watcher.RegisterStatusNotifierItem(name, dbus_interface="org.kde.StatusNotifierWatcher")
                say("registered", name)
                return False
            except dbus.DBusException:
                return True

        GLib.timeout_add(200, register)
        _ = held

    loop.run()


if __name__ == "__main__":
    main()
