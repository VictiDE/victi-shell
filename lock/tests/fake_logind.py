#!/usr/bin/env python3
"""A stand-in for logind on a private bus, for lock/tests/e2e.rs.

    fake_logind.py BUS_ADDRESS

Takes the name org.freedesktop.login1 and serves Manager.Inhibit: it hands
out one end of a pipe and keeps the other. Says on stdout, one word a line:

    ready              the name is taken
    inhibit            Inhibit("sleep", ..., "delay") was called
    released           the program closed the inhibitor's descriptor

and reads orders on stdin: `sleep` sends PrepareForSleep(true), `resume`
PrepareForSleep(false), `quit` ends it.
"""
import os
import sys

import dbus
import dbus.service
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib

DBusGMainLoop(set_as_default=True)
BUS = dbus.bus.BusConnection(sys.argv[1])
loop = GLib.MainLoop()


def say(word):
    print(word, flush=True)


class Manager(dbus.service.Object):
    def __init__(self):
        super().__init__(BUS, "/org/freedesktop/login1")

    @dbus.service.method("org.freedesktop.login1.Manager", in_signature="ssss", out_signature="h")
    def Inhibit(self, what, who, why, mode):
        if what != "sleep" or mode != "delay":
            raise dbus.exceptions.DBusException(f"unexpected inhibitor {what}/{mode}")
        read, write = os.pipe()
        # The program holds `write`; when it closes it, `read` hangs up.
        GLib.io_add_watch(read, GLib.IO_HUP | GLib.IO_ERR, lambda *_: (say("released"), os.close(read), False)[-1])
        say("inhibit")
        # The reply carries a duplicate of `write`; ours can go once sent.
        GLib.timeout_add(500, lambda: (os.close(write), False)[-1])
        return dbus.types.UnixFd(write)

    @dbus.service.signal("org.freedesktop.login1.Manager", signature="b")
    def PrepareForSleep(self, start):
        pass


manager = Manager()
# Kept in a variable: the name is released when the object is collected.
NAME = dbus.service.BusName("org.freedesktop.login1", BUS)


def on_stdin(fd, condition):
    line = os.read(fd, 256).decode().strip()
    if line == "sleep":
        manager.PrepareForSleep(True)
    elif line == "resume":
        manager.PrepareForSleep(False)
    elif line == "quit" or not line and condition & GLib.IO_HUP:
        loop.quit()
        return False
    return True


GLib.io_add_watch(0, GLib.IO_IN | GLib.IO_HUP, on_stdin)
say("ready")
loop.run()
