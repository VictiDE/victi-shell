#!/usr/bin/env python3
"""A stand-in for logind's power calls on a private bus, for tests/e2e.rs.

    fake_logind.py BUS_ADDRESS

Takes the name org.freedesktop.login1 and answers CanSuspend, CanReboot and
CanPowerOff with "yes" (CanSuspend with what $FAKE_CAN_SUSPEND says, if
set), and Suspend, Reboot and PowerOff by saying them on stdout, one a line
with their argument (`poweroff False`). Says `ready` once the name is taken.
Nothing is suspended, restarted or powered off.
"""
import os
import sys

import dbus
import dbus.service
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib

DBusGMainLoop(set_as_default=True)
BUS = dbus.bus.BusConnection(sys.argv[1])
IFACE = "org.freedesktop.login1.Manager"


def say(line):
    print(line, flush=True)


class Manager(dbus.service.Object):
    def __init__(self):
        super().__init__(BUS, "/org/freedesktop/login1")

    @dbus.service.method(IFACE, in_signature="", out_signature="s")
    def CanSuspend(self):
        return os.environ.get("FAKE_CAN_SUSPEND", "yes")

    @dbus.service.method(IFACE, in_signature="", out_signature="s")
    def CanReboot(self):
        return "yes"

    @dbus.service.method(IFACE, in_signature="", out_signature="s")
    def CanPowerOff(self):
        return "yes"

    @dbus.service.method(IFACE, in_signature="b", out_signature="")
    def Suspend(self, interactive):
        say(f"suspend {bool(interactive)}")

    @dbus.service.method(IFACE, in_signature="b", out_signature="")
    def Reboot(self, interactive):
        say(f"reboot {bool(interactive)}")

    @dbus.service.method(IFACE, in_signature="b", out_signature="")
    def PowerOff(self, interactive):
        say(f"poweroff {bool(interactive)}")


manager = Manager()
NAME = dbus.service.BusName("org.freedesktop.login1", BUS)
loop = GLib.MainLoop()
GLib.io_add_watch(0, GLib.IO_HUP | GLib.IO_IN, lambda *_: (loop.quit(), False)[-1])
say("ready")
loop.run()
