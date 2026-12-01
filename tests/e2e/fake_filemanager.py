#!/usr/bin/env python3
"""A stand-in file manager on the test's own session bus, for
tests/e2e/run.py --files.

    fake_filemanager.py BUS_ADDRESS

Takes org.freedesktop.FileManager1 on that bus (so the bus never starts a
file manager of the build machine's for it) and says on stdout what it is
asked to show:

    ready
    ShowItems file:///…/meeting-notes.txt
"""
import sys

import dbus
import dbus.service
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib

DBusGMainLoop(set_as_default=True)
BUS = dbus.bus.BusConnection(sys.argv[1])
IFACE = "org.freedesktop.FileManager1"


def say(line):
    print(line, flush=True)


class FileManager(dbus.service.Object):
    def __init__(self):
        super().__init__(BUS, "/org/freedesktop/FileManager1")

    @dbus.service.method(IFACE, in_signature="ass")
    def ShowItems(self, uris, startup_id):
        for u in uris:
            say(f"ShowItems {u}")

    @dbus.service.method(IFACE, in_signature="ass")
    def ShowFolders(self, uris, startup_id):
        for u in uris:
            say(f"ShowFolders {u}")


manager = FileManager()
NAME = dbus.service.BusName("org.freedesktop.FileManager1", BUS)
say("ready")
GLib.MainLoop().run()
