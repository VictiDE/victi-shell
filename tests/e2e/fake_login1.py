#!/usr/bin/env python3
"""A stand-in for logind's power side on a private bus, for tests/e2e/run.py.

    fake_login1.py BUS_ADDRESS

Takes org.freedesktop.login1 on that bus (never the machine's: the test
starts a dbus-daemon of its own for it) and answers what the session menu
asks: CanPowerOff, CanReboot, CanSuspend ("yes"), CanHibernate ("no"),
ListInhibitors (one program blocking shutdown, one delay inhibitor of
sleep), and PowerOff, Reboot, Suspend, Hibernate, which only say on stdout
that they were called, with their `interactive` flag:

    ready
    call Reboot true

Nothing here can turn anything off.
"""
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

    @dbus.service.method(IFACE, out_signature="s")
    def CanPowerOff(self):
        return "yes"

    @dbus.service.method(IFACE, out_signature="s")
    def CanReboot(self):
        return "yes"

    @dbus.service.method(IFACE, out_signature="s")
    def CanSuspend(self):
        return "yes"

    @dbus.service.method(IFACE, out_signature="s")
    def CanHibernate(self):
        return "no"

    @dbus.service.method(IFACE, out_signature="a(ssssuu)")
    def ListInhibitors(self):
        return [
            ("shutdown", "Firefox", "Playing video", "block", 1000, 4242),
            ("sleep", "victi-lock", "Lock the screen before sleep", "delay", 1000, 4343),
        ]

    @dbus.service.method(IFACE, in_signature="b")
    def PowerOff(self, interactive):
        say(f"call PowerOff {str(bool(interactive)).lower()}")

    @dbus.service.method(IFACE, in_signature="b")
    def Reboot(self, interactive):
        say(f"call Reboot {str(bool(interactive)).lower()}")

    @dbus.service.method(IFACE, in_signature="b")
    def Suspend(self, interactive):
        say(f"call Suspend {str(bool(interactive)).lower()}")

    @dbus.service.method(IFACE, in_signature="b")
    def Hibernate(self, interactive):
        say(f"call Hibernate {str(bool(interactive)).lower()}")


manager = Manager()
NAME = dbus.service.BusName("org.freedesktop.login1", BUS)
say("ready")
GLib.MainLoop().run()
