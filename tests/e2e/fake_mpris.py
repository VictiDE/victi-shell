#!/usr/bin/env python3
"""A media player for tests/e2e/run.py: MPRIS on the test's own session bus.

    fake_mpris.py BUS_ADDRESS NAME [--title T] [--artist A] [--album L]
                  [--length SECONDS] [--art PATH] [--paused] [--no-seek]
                  [--no-control] [--identity NAME] [--position SECONDS]

Takes org.mpris.MediaPlayer2.NAME on that bus (never the machine's: the
test starts a dbus-daemon of its own) and plays nothing: its position runs
on the clock while it "plays". It says on stdout what it was asked to do,
one line each:

    ready
    call PlayPause
    call SetPosition 52.000
    call Seek 5.000
    call Next
    set Shuffle true
    set LoopStatus Playlist
    set Volume 0.650

and takes lines on stdin to change what it plays:

    title WORDS · artist WORDS · album WORDS · length SECONDS
    art PATH (or `art none`) · play · pause · quit
"""
import argparse
import sys
import time

import dbus
import dbus.service
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib

ROOT = "org.mpris.MediaPlayer2"
PLAYER = "org.mpris.MediaPlayer2.Player"
PATH = "/org/mpris/MediaPlayer2"


def say(line):
    print(line, flush=True)


class Player(dbus.service.Object):
    def __init__(self, bus, args):
        super().__init__(bus, PATH)
        self.identity = args.identity or args.name
        self.title = args.title
        self.artist = args.artist
        self.album = args.album
        self.length = args.length
        self.art = args.art
        self.can_seek = not args.no_seek
        self.can_control = not args.no_control
        self.playing = not args.paused
        self.shuffle = False
        self.loop = "None"
        self.volume = 0.6
        self.track = 1
        self.base = args.position
        self.since = time.monotonic()

    # ── where it is ──────────────────────────────────────────────
    def position(self):
        p = self.base + (time.monotonic() - self.since if self.playing else 0.0)
        return min(p, self.length) if self.length > 0 else p

    def set_position(self, p):
        self.base = max(0.0, min(p, self.length) if self.length > 0 else p)
        self.since = time.monotonic()

    def metadata(self):
        m = {
            "mpris:trackid": dbus.ObjectPath(f"/org/victi/test/track/{self.track}"),
            "xesam:title": dbus.String(self.title),
            "xesam:artist": dbus.Array([dbus.String(self.artist)], signature="s"),
            "xesam:album": dbus.String(self.album),
        }
        if self.length > 0:
            m["mpris:length"] = dbus.Int64(int(self.length * 1e6))
        if self.art:
            m["mpris:artUrl"] = dbus.String("file://" + self.art)
        return dbus.Dictionary(m, signature="sv")

    def props(self, iface):
        if iface == ROOT:
            return {
                "Identity": dbus.String(self.identity),
                "CanQuit": dbus.Boolean(False),
                "CanRaise": dbus.Boolean(False),
                "HasTrackList": dbus.Boolean(False),
                "SupportedUriSchemes": dbus.Array([], signature="s"),
                "SupportedMimeTypes": dbus.Array([], signature="s"),
            }
        return {
            "PlaybackStatus": dbus.String("Playing" if self.playing else "Paused"),
            "LoopStatus": dbus.String(self.loop),
            "Shuffle": dbus.Boolean(self.shuffle),
            "Volume": dbus.Double(self.volume),
            "Rate": dbus.Double(1.0),
            "MinimumRate": dbus.Double(1.0),
            "MaximumRate": dbus.Double(1.0),
            "Metadata": self.metadata(),
            "Position": dbus.Int64(int(self.position() * 1e6)),
            "CanGoNext": dbus.Boolean(True),
            "CanGoPrevious": dbus.Boolean(True),
            "CanPlay": dbus.Boolean(True),
            "CanPause": dbus.Boolean(True),
            "CanSeek": dbus.Boolean(self.can_seek),
            "CanControl": dbus.Boolean(self.can_control),
        }

    def changed(self, *names):
        all_props = self.props(PLAYER)
        self.PropertiesChanged(PLAYER, {n: all_props[n] for n in names}, [])

    # ── org.freedesktop.DBus.Properties ──────────────────────────
    @dbus.service.method(dbus.PROPERTIES_IFACE, in_signature="ss", out_signature="v")
    def Get(self, iface, name):
        return self.props(iface)[name]

    @dbus.service.method(dbus.PROPERTIES_IFACE, in_signature="s", out_signature="a{sv}")
    def GetAll(self, iface):
        return self.props(iface)

    @dbus.service.method(dbus.PROPERTIES_IFACE, in_signature="ssv")
    def Set(self, iface, name, value):
        if iface != PLAYER or not self.can_control:
            return
        if name == "Shuffle":
            self.shuffle = bool(value)
            say(f"set Shuffle {str(self.shuffle).lower()}")
        elif name == "LoopStatus":
            self.loop = str(value)
            say(f"set LoopStatus {self.loop}")
        elif name == "Volume":
            self.volume = max(0.0, min(1.0, float(value)))
            say(f"set Volume {self.volume:.3f}")
        else:
            return
        self.changed(name)

    @dbus.service.signal(dbus.PROPERTIES_IFACE, signature="sa{sv}as")
    def PropertiesChanged(self, iface, changed, invalidated):
        pass

    # ── org.mpris.MediaPlayer2.Player ────────────────────────────
    @dbus.service.signal(PLAYER, signature="x")
    def Seeked(self, position):
        pass

    def play(self, on):
        if self.playing == on:
            return
        self.set_position(self.position())
        self.playing = on
        self.changed("PlaybackStatus", "Position")

    @dbus.service.method(PLAYER)
    def PlayPause(self):
        say("call PlayPause")
        self.play(not self.playing)

    @dbus.service.method(PLAYER)
    def Play(self):
        say("call Play")
        self.play(True)

    @dbus.service.method(PLAYER)
    def Pause(self):
        say("call Pause")
        self.play(False)

    @dbus.service.method(PLAYER)
    def Stop(self):
        say("call Stop")
        self.play(False)

    @dbus.service.method(PLAYER)
    def Next(self):
        say("call Next")

    @dbus.service.method(PLAYER)
    def Previous(self):
        say("call Previous")

    @dbus.service.method(PLAYER, in_signature="x")
    def Seek(self, offset):
        say(f"call Seek {offset / 1e6:.3f}")
        if self.can_seek:
            self.set_position(self.position() + offset / 1e6)
            self.Seeked(dbus.Int64(int(self.position() * 1e6)))

    @dbus.service.method(PLAYER, in_signature="ox")
    def SetPosition(self, track, position):
        say(f"call SetPosition {position / 1e6:.3f}")
        if self.can_seek and str(track) == f"/org/victi/test/track/{self.track}":
            self.set_position(position / 1e6)
            self.Seeked(dbus.Int64(int(self.position() * 1e6)))

    @dbus.service.method(PLAYER, in_signature="s")
    def OpenUri(self, uri):
        pass

    # ── stdin ────────────────────────────────────────────────────
    def order(self, line):
        word, _, rest = line.strip().partition(" ")
        if word == "quit":
            GLib.idle_add(LOOP.quit)
            return
        if word in ("title", "artist", "album"):
            setattr(self, word, rest)
        elif word == "length":
            self.length = float(rest)
        elif word == "art":
            self.art = "" if rest == "none" else rest
        elif word in ("play", "pause"):
            self.play(word == "play")
            say(f"done {word}")
            return
        else:
            say(f"? {line.strip()}")
            return
        self.track += 1
        self.set_position(0.0)
        self.changed("Metadata", "Position")
        say(f"done {word}")


def main():
    a = argparse.ArgumentParser()
    a.add_argument("bus")
    a.add_argument("name")
    a.add_argument("--title", default="A Song")
    a.add_argument("--artist", default="Someone")
    a.add_argument("--album", default="An Album")
    a.add_argument("--length", type=float, default=200.0)
    a.add_argument("--position", type=float, default=0.0)
    a.add_argument("--art", default="")
    a.add_argument("--identity", default="")
    a.add_argument("--paused", action="store_true")
    a.add_argument("--no-seek", action="store_true")
    a.add_argument("--no-control", action="store_true")
    args = a.parse_args()
    DBusGMainLoop(set_as_default=True)
    bus = dbus.bus.BusConnection(args.bus)
    player = Player(bus, args)
    # Hold the object first, then the name: whoever sees the name may ask at once.
    _name = dbus.service.BusName(f"{ROOT}.{args.name}", bus)

    def stdin(source, condition):
        line = sys.stdin.readline()
        if not line:
            LOOP.quit()
            return False
        player.order(line)
        return True

    GLib.io_add_watch(sys.stdin.fileno(), GLib.IO_IN | GLib.IO_HUP, stdin)
    say("ready")
    LOOP.run()


LOOP = GLib.MainLoop()

if __name__ == "__main__":
    main()
