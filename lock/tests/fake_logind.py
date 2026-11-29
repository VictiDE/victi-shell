#!/usr/bin/env python3
"""A stand-in for logind on a private bus, for lock/tests/e2e.rs.

    fake_logind.py BUS_ADDRESS

Takes the name org.freedesktop.login1 and serves Manager.Inhibit (it hands
out one end of a pipe and keeps the other), Manager.GetSession and
GetSessionByPID (one session, /org/freedesktop/login1/session/_31), and that
session's SetLockedHint, Lock and Unlock. Says on stdout, one line each:

    ready              the name is taken
    inhibit            Inhibit("sleep", ..., "delay") was called
    released           the program closed the inhibitor's descriptor
    session ID         GetSession(ID) was called
    session-by-pid     GetSessionByPID was called
    hint true|false    SetLockedHint was called

and reads orders on stdin: `sleep` sends PrepareForSleep(true), `resume`
PrepareForSleep(false), `lock-session` the session's Lock, `unlock-session`
its Unlock, `quit` ends it.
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

    @dbus.service.method("org.freedesktop.login1.Manager", in_signature="s", out_signature="o")
    def GetSession(self, session_id):
        say(f"session {session_id}")
        return dbus.ObjectPath(SESSION_PATH)

    @dbus.service.method("org.freedesktop.login1.Manager", in_signature="u", out_signature="o")
    def GetSessionByPID(self, pid):
        say("session-by-pid")
        return dbus.ObjectPath(SESSION_PATH)


SESSION_PATH = "/org/freedesktop/login1/session/_31"


class Session(dbus.service.Object):
    def __init__(self):
        super().__init__(BUS, SESSION_PATH)

    @dbus.service.method("org.freedesktop.login1.Session", in_signature="b", out_signature="")
    def SetLockedHint(self, locked):
        say(f"hint {'true' if locked else 'false'}")

    @dbus.service.signal("org.freedesktop.login1.Session", signature="")
    def Lock(self):
        pass

    @dbus.service.signal("org.freedesktop.login1.Session", signature="")
    def Unlock(self):
        pass


manager = Manager()
session = Session()
# Kept in a variable: the name is released when the object is collected.
NAME = dbus.service.BusName("org.freedesktop.login1", BUS)


def on_stdin(fd, condition):
    data = os.read(fd, 256).decode()
    if not data and condition & GLib.IO_HUP:
        loop.quit()
        return False
    for line in data.split("\n"):
        line = line.strip()
        if line == "sleep":
            manager.PrepareForSleep(True)
        elif line == "resume":
            manager.PrepareForSleep(False)
        elif line == "lock-session":
            session.Lock()
        elif line == "unlock-session":
            session.Unlock()
        elif line == "quit":
            loop.quit()
            return False
    return True


GLib.io_add_watch(0, GLib.IO_IN | GLib.IO_HUP, on_stdin)
say("ready")
loop.run()
