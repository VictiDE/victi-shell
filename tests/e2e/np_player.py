#!/usr/bin/env python3
"""A small MPRIS media player for the bar's now-playing element, on the
session bus it is given (the test's private one, never the user's).

    np_player.py TITLE ARTIST

Starts stopped. Reads orders on stdin, one a line: `play`, `pause`,
`title WORDS`, `quit`; each change is said with PropertiesChanged, as a
player says it. Writes what is done to it to stdout (`playpause`, `play`,
`pause`), one line each. Needs dbus-python and PyGObject.
"""

import sys
import threading

import dbus
import dbus.service
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib

ROOT = "org.mpris.MediaPlayer2"
PLAYER = "org.mpris.MediaPlayer2.Player"
PATH = "/org/mpris/MediaPlayer2"


def say(*words):
    print(*words, flush=True)


class Player(dbus.service.Object):
    def __init__(self, bus, title, artist):
        super().__init__(bus, PATH)
        self.status = "Stopped"
        self.title = title
        self.artist = artist

    def metadata(self):
        return dbus.Dictionary({
            "mpris:trackid": dbus.ObjectPath("/org/victi/track/1"),
            "mpris:length": dbus.Int64(215_000_000),
            "xesam:title": self.title,
            "xesam:artist": dbus.Array([self.artist], signature="s"),
            "xesam:album": "Test album",
        }, signature="sv")

    def props(self, iface):
        if iface == ROOT:
            return {"Identity": "Victi test player", "CanQuit": False, "CanRaise": False,
                    "HasTrackList": False, "SupportedUriSchemes": dbus.Array([], signature="s"),
                    "SupportedMimeTypes": dbus.Array([], signature="s")}
        return {"PlaybackStatus": self.status, "Metadata": self.metadata(), "Position": dbus.Int64(0),
                "Rate": 1.0, "MinimumRate": 1.0, "MaximumRate": 1.0, "Volume": 1.0,
                "Shuffle": False, "LoopStatus": "None", "CanGoNext": True, "CanGoPrevious": True,
                "CanPlay": True, "CanPause": True, "CanSeek": False, "CanControl": True}

    def changed(self, **values):
        self.PropertiesChanged(PLAYER, dbus.Dictionary(values, signature="sv"), dbus.Array([], signature="s"))

    def set_status(self, status):
        self.status = status
        self.changed(PlaybackStatus=status)

    @dbus.service.method(dbus.PROPERTIES_IFACE, in_signature="ss", out_signature="v")
    def Get(self, iface, name):
        return self.props(iface)[name]

    @dbus.service.method(dbus.PROPERTIES_IFACE, in_signature="s", out_signature="a{sv}")
    def GetAll(self, iface):
        return self.props(iface)

    @dbus.service.method(dbus.PROPERTIES_IFACE, in_signature="ssv")
    def Set(self, iface, name, value):
        pass

    @dbus.service.signal(dbus.PROPERTIES_IFACE, signature="sa{sv}as")
    def PropertiesChanged(self, iface, changed, invalidated):
        pass

    @dbus.service.method(PLAYER)
    def PlayPause(self):
        say("playpause")
        self.set_status("Paused" if self.status == "Playing" else "Playing")

    @dbus.service.method(PLAYER)
    def Play(self):
        say("play")
        self.set_status("Playing")

    @dbus.service.method(PLAYER)
    def Pause(self):
        say("pause")
        self.set_status("Paused")

    @dbus.service.method(PLAYER)
    def Stop(self):
        self.set_status("Stopped")

    @dbus.service.method(PLAYER)
    def Next(self):
        pass

    @dbus.service.method(PLAYER)
    def Previous(self):
        pass

    @dbus.service.method(PLAYER, in_signature="x")
    def Seek(self, offset):
        pass

    @dbus.service.method(PLAYER, in_signature="ox")
    def SetPosition(self, track, position):
        pass

    @dbus.service.method(ROOT)
    def Raise(self):
        pass

    @dbus.service.method(ROOT)
    def Quit(self):
        pass


def main():
    title = sys.argv[1] if len(sys.argv) > 1 else "A song"
    artist = sys.argv[2] if len(sys.argv) > 2 else "Someone"
    DBusGMainLoop(set_as_default=True)
    bus = dbus.SessionBus()
    held = dbus.service.BusName("org.mpris.MediaPlayer2.victitest", bus)
    player = Player(bus, title, artist)
    loop = GLib.MainLoop()

    def order(line):
        words = line.strip().split(" ", 1)
        if words[0] == "play":
            player.set_status("Playing")
        elif words[0] == "pause":
            player.set_status("Paused")
        elif words[0] == "title" and len(words) > 1:
            player.title = words[1]
            player.changed(Metadata=player.metadata())
        elif words[0] == "quit":
            loop.quit()
        return False

    def read():
        for line in sys.stdin:
            GLib.idle_add(order, line)
        GLib.idle_add(loop.quit)

    threading.Thread(target=read, daemon=True).start()
    say("ready")
    _ = held
    loop.run()


if __name__ == "__main__":
    main()
