#!/usr/bin/env python3
"""The shell end to end, headless: limen, metator and victi-shell on a
private runtime directory, a private session bus and a private sound server,
driven through limen's debug socket like a person would, and photographed.

    tests/e2e/run.py OUTDIR            the checks (exit status 1 on a failure), the last a
                                       look's face on the real lock (as with --looks, below)
    tests/e2e/run.py OUTDIR --gallery  the checks, then pictures of every
                                       surface in dark, light, high contrast
                                       and a large font
    tests/e2e/run.py OUTDIR --measure  only the memory of the shell's scene
                                       processes, at rest and after each
                                       overlay was shown once
                                       (VICTI_SHELL_HOST=off: a process each)
    tests/e2e/run.py OUTDIR --dock     only the dock's checks
    tests/e2e/run.py OUTDIR --looks    looks: Victi Classic applied live, reverted, one turned back;
                                       then a look with a moving face on the real lock (VICTI_LOCK,
                                       else lock/target/debug/victi-lock built with `test-auth`):
                                       locked, pictures, unlocked by typing while it moves, reverted,
                                       the lock's own face (pictures OUTDIR/lockface-*.png);
                                       approvals carried over; then Planum (as --look-planum)
    tests/e2e/run.py OUTDIR --look-planum
                                       Planum, the classic desktop: its panel on two outputs,
                                       the menu, tasks, tray, cards, notifications, Alt+Tab
    tests/e2e/run.py OUTDIR --planum-shots
                                       --look-planum with more pictures in each hero: title
                                       bars close up, a notification and the bell's list,
                                       Alt+Tab, the window menu, Settings' pages, the polkit
                                       dialog, a file chooser, the floating panel and titles
                                       on the task buttons (a sample name in the menu)
    tests/e2e/run.py OUTDIR --plugins  plugins (the shipped ones, from plugins/, and a hung one of
                                       the test's): nothing runs while none is on; approval asked
                                       for; an indicator, its popup, a search provider, a widget,
                                       a layout and a monitor rule; the look changed under them; a
                                       hung plugin stopped with the bar answering; the kit's test
                                       plugin from the bar's keyboard (Tab, Shift+Tab, arrows,
                                       Space, Enter, a field written in, Escape back to its
                                       indicator), a canvas picture, a choice of five as a
                                       drop-down, its files changed under it; a keyboard mode
                                       (its gate, its panel, its keys, Escape, its timeout, the
                                       real lock as with --looks, a password prompt, turned off);
                                       all off again (pictures OUTDIR/plugins-*.png)
    tests/e2e/run.py OUTDIR --launch-output
                                       only where started programs open: two
                                       outputs of different sizes, the
                                       launcher and the dock used on the
                                       second, in every window mode (also at
                                       the end of the checks); then the same
                                       with Vitreus, if VICTI_LOOK_VITREUS
                                       names its package (pictures of both
                                       outputs, OUTDIR/lo-*.png)
    tests/e2e/run.py OUTDIR --look-vitreus
                                       Vitreus as a shell look (the package
                                       VICTI_LOOK_VITREUS names, made by
                                       victi-session's looks/vitreus/build.sh;
                                       skipped without it): installed,
                                       applied, its surfaces opened by their
                                       bindings, a plugin's tray item, popup
                                       (in its style, restyled live) and
                                       widget (inside its room), the lock VictiDE's, no PATH
                                       leak, wake-ups at rest; VictiDE's
                                       settings in its Settings (every page
                                       drawn, a row of each kind changed,
                                       the file and the effect, VictiDE's
                                       Settings window in step both ways);
                                       reverted from its Settings with
                                       nothing left, a crash turned back;
                                       VICTI_VITREUS_SETTINGS_SHOTS=NAME:
                                       only pictures of its Settings' own
                                       pages (OUTDIR/NAME-PAGE.png);
                                       with VICTI_E2E_PREFIX=D/usr (DESTDIR=D
                                       just install /usr), as installed: the
                                       programs and scenes from there, the
                                       compat folder beside scaena, no
                                       stand-ins on PATH (any mode takes it)
    tests/e2e/run.py OUTDIR --previews only pictures of each shipped look
                                       (looks/*), dark and light, as
                                       OUTDIR/preview-ID-SCHEME.png
                                       (tests/e2e/render-previews makes the
                                       looks' previews of them)
    tests/e2e/run.py OUTDIR --night-light
                                       only the night light's checks
    tests/e2e/run.py OUTDIR --player   only the full-screen player's checks,
                                       against players of its own
                                       (fake_mpris.py) and a stand-in for
                                       lrclib.net; VICTI_PLAYER_SHOTS=DIR
                                       keeps its pictures there too
    tests/e2e/run.py OUTDIR --polkit   only the polkit dialog's checks, against
                                       a fake polkit and a fake helper on the
                                       test's private system bus
                                       (fake_polkit.py; the real polkit is
                                       never asked)
    tests/e2e/run.py OUTDIR --widgets  only the desktop widgets' checks
                                       (pictures of a desktop with several
                                       in OUTDIR/widgets-*.png)
    tests/e2e/run.py OUTDIR --legibility [victide|vitreus]
                                       the desktop widgets' words over six
                                       test wallpapers (bright and busy,
                                       bright and flat, dark, half and half,
                                       saturated, the stock light one), in
                                       both schemes: the contrast of each
                                       (WCAG) in OUTDIR/*-legibility.txt and
                                       a picture of each case, nothing
                                       failed; Vitreus's too in a session of
                                       its own when VICTI_LOOK_VITREUS names
                                       its package
    tests/e2e/run.py OUTDIR --surfaces [vitreus|victide]
                                       every surface with words over the
                                       same six wallpapers, measured word by
                                       word off the screen, nothing failed:
                                       Vitreus's in each of its themes (its
                                       bar, widgets, panels, Settings pages,
                                       OSDs, toasts, the tray's menu, the
                                       bar's other layouts), VictiDE's looks
                                       in both schemes (bar, widgets,
                                       panels, launcher, notifications,
                                       Settings); the table in
                                       OUTDIR/*-legibility.txt.
                                       VICTI_LEG_WALLPAPERS, _THEMES,
                                       _SURFACES, _LAYOUTS, _LOOKS: lists to
                                       take (_FEW: the wallpapers for
                                       Vitreus's themes other than Glass);
                                       VICTI_LEG_MATERIALS budget
                                       (default), default or off
    tests/e2e/run.py OUTDIR --glass-dim
                                       only the check that light words on
                                       a lightly tinted glass with `dim`
                                       read over a white window
    tests/e2e/run.py OUTDIR --materials
                                       only the check that glass drawn by a
                                       scene's own shaders (materials,
                                       limen_materials_v1 version 5) is
                                       drawn by limen: a ripple, a halftone,
                                       grainy frost (tests/e2e/materials.scn)
    tests/e2e/run.py OUTDIR --status   only the bar's network, Bluetooth and
                                       power sheets, against scaena's fake
                                       NetworkManager, BlueZ and
                                       power-profiles-daemon on the test's
                                       private system bus
    tests/e2e/run.py OUTDIR --netagent only the network and Bluetooth dialog
                                       kept by the supervisor, against the
                                       same fakes
    tests/e2e/run.py OUTDIR --updates  only the pending updates, with a fake
                                       check command
    tests/e2e/run.py OUTDIR --contrast only the text colours on every glass
                                       over a black and a white window,
                                       in both schemes (fg_3 at 4.5:1 or
                                       better; the table in contrast.txt)
    tests/e2e/run.py OUTDIR --files    only the launcher's files: a fixture home's
                                       files found by typing, opened with
                                       the default application (a stand-in),
                                       a rename followed, a path completed,
                                       shown in the folder, the path copied,
                                       the files thread asleep at rest, and
                                       turned off: no index file, no thread
    tests/e2e/run.py OUTDIR --idle [SECONDS]
                                       only the wake-ups of every process at
                                       rest with victi-config's default
                                       shell.toml (the whole bar, the clock
                                       in minutes), over two windows of
                                       SECONDS (30), each thread's own
    ... --idle-after SECONDS           with any of the above: the session
                                       locks after SECONDS of no input
                                       (`[lock] idle_after`; the default is
                                       300): 86400 keeps the lock screen,
                                       which shows the account's name, out
                                       of a long run's pictures

The programs come from the environment (defaults: the side-by-side
checkouts' release builds under ../):

    VICTI_LIMEN  VICTI_STUB_CLIENT  VICTI_METATOR  VICTI_SCAENA  VICTI_SHELL

Rendering is software Vulkan (lavapipe) unless VICTI_E2E_GPU=hardware.
VICTI_E2E_SOFT=1 goes on past a failed check, failing at the end with all.
Nothing of the caller's session is used: XDG_RUNTIME_DIR is a fresh 0700
directory, HOME a folder in it (the launcher's files index only that), DBUS_SESSION_BUS_ADDRESS a dbus-daemon started here, the system
bus an address that does not exist, the sound server a fake speaking
PulseAudio's protocol (supervisor/examples/fake-pulse.rs: one output, one
microphone, nothing of the machine's looked at; `cargo build --release
--examples` in supervisor/ builds it, VICTI_FAKE_PULSE names another). At the end the test fails if any
process with that runtime directory is still alive.
It also fails, and kills the process at once, when limen's or the
shell's resident size (victi-shell with every process under it) goes past
its ceiling, looked at every second: VICTI_E2E_MAX_LIMEN_MIB and
VICTI_E2E_MAX_SHELL_MIB, 4096 each. The peaks are said at the end;
each second's sizes are in OUT/memory.tsv (time, limen, the shell, in MiB).
A part a mode cannot run here (the Vitreus package not named, victi-look
or victi-settings not built) says `SKIPPED: WHAT: WHY` at once and again
at the end; with VICTI_TEST_STRICT=1 the run then fails.

The features after them (see `features`): the wallpaper (VictiDE's own
picture by default, the shell's own gradient when shell.toml says
`generated`, a picture in each fit, a colour, the cross-fade and its cut
with reduced motion, `msg wallpaper reset` back to the default, a second
output turned and at a fractional scale), the on-screen
display (the volume keys, a change made elsewhere, mute, Caps Lock, the
layout, no backlight), the keyboard's layouts (the bar's label, a click
switching to the next, the display showing it, a switch made in limen),
two outputs (what shows on one monitor only goes to the primary one, the
bar's power button and bell open on their own output, limen.toml moving the
primary output), the session menu against a fake logind on a private
bus of the test's own (fake_login1.py: nothing can be turned off), Settings
(`msg settings`, the menu's tile, victi-settings missing or failing), the
screenshot tool (the output, a dragged region, a region from the keyboard,
a window, Escape, the notification's actions, the clipboard) and the
clipboard history (text, a picture, a secret that is not kept, the picker,
the owner going away, locking). Last, after the restarts: Caps Lock and Num
Lock pressed in limen (the display on each change, the bar's Caps Lock
sign, nothing shown by a metator started again with Caps Lock on).

Needs python3 with PIL (pictures), dbus-python and PyGObject (the tray item,
sni_item.py, fake_login1.py), dbus-daemon, notify-send, wl-copy and
wl-paste (wl-clipboard 2.2 or newer).
"""

import json
import re
import os
import shutil
import signal
import socket
import subprocess
import sys
import tempfile
import threading
import time

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.dirname(os.path.dirname(HERE))
ROOT = os.path.dirname(REPO)
SIZE = (1280, 720)
# `--planum-shots`: Planum's heroes take more pictures.
PLANUM_SHOTS = False
TIMEOUT = 40

KEYS = {
    "a": 30, "b": 48, "c": 46, "d": 32, "e": 18, "f": 33, "g": 34, "h": 35, "i": 23, "j": 36,
    "k": 37, "l": 38, "m": 50, "n": 49, "o": 24, "p": 25, "q": 16, "r": 19, "s": 31, "t": 20,
    "u": 22, "v": 47, "w": 17, "x": 45, "y": 21, "z": 44, " ": 57,
    "/": 53, "-": 12, ".": 52, "Grave": 41, "1": 2, "2": 3, "0": 11, "4": 5,
    "Return": 28, "Escape": 1, "Up": 103, "Down": 108, "Left": 105, "Right": 106, "Tab": 15,
    "LeftMeta": 125, "LeftCtrl": 29, "LeftShift": 42, "LeftAlt": 56, "Delete": 111, "BackSpace": 14,
    "Caps_Lock": 58, "Num_Lock": 69, "F5": 63, "F6": 64, "F7": 65, "RightCtrl": 97, "RightAlt": 100,
    "=": 13, "3": 4, "5": 6, "6": 7, "7": 8, "8": 9, "9": 10,
}
# Characters typed with Shift held (a US layout).
SHIFTED = {"+": "=", "%": "5", "*": "8", "(": "9", ")": "0"}
BTN_LEFT, BTN_RIGHT, BTN_MIDDLE = 0x110, 0x111, 0x112
# What is on screen while nothing is open (the dock's surface stays mapped
# while it is slid away: its edge strip catches the pointer).
AT_REST = ["victi-bar-HEADLESS-1", "victi-dock-HEADLESS-1", "victi-wallpaper-HEADLESS-1"]

SHELL_TOML = """version = 2
[bar]
modules_left = ["workspaces", "title"]
modules_center = ["clock"]
modules_right = ["tray", "network", "volume", "battery"]
[bar.clock]
show_date = true
[notifications]
timeout_ms = 60000
"""
if "--idle-after" in sys.argv:
    SHELL_TOML += f"[lock]\nidle_after = {int(sys.argv[sys.argv.index('--idle-after') + 1])}\n"

# `--updates`: SHELL_TOML with [updates] (RT: the test's runtime directory,
# where the fake check command and the stand-in terminal are).
UPDATES_TOML = None
UPDATES_TOML_TEMPLATE = SHELL_TOML + """[updates]
check = false
interval = 1
command = ["RT/upd-bin/fake-checkupdates"]
action = ["RT/upd-bin/fake-update", "--", "sudo", "pacman", "-Syu"]
"""

# limen's own settings: one keyboard layout to begin with (not the build
# machine's, which systemd-localed would give), more written in by the
# keyboard's checks; the primary output marked by the outputs' checks.
LIMEN_TOML = """version = 1
[input.keyboard]
layout = "us"
"""

# mode = "tiling" without a tiling layout is what files before scrolling was
# a mode of its own said for scrolling columns: it starts in scrolling.
METATOR_TOML = """version = 1
mode = "tiling"
[columns]
default_width = 0.5
gap = 8.0
outer_gap = 8.0
"""

# The dock's programs: desktop id (= app id), name, icon, colour.
DOCK_APPS = [
    ("victi-dock-a", "Dock A", "utilities-terminal", "2f5f8f"),
    ("victi-dock-b", "Dock B", "accessories-text-editor", "8f5f2f"),
    ("victi-dock-c", "Dock C", "victi-no-such-icon", "5f8f2f"),
]


def binary(var, *rel):
    path = os.environ.get(var) or os.path.join(ROOT, *rel)
    if not os.path.exists(path):
        sys.exit(f"e2e: {var} not found at {path}: build it, or set {var}")
    return path


WPCTL_SHIM = """#!{python}
import socket, sys
a = sys.argv[1:]
if a[:1] == ["set-volume"] and len(a) >= 3:
    a = [x for i, x in enumerate(a) if x != "-l" and (i == 0 or a[i - 1] != "-l")]
    kind, v = a[1], a[2]
    v = (v[-1] + v[:-1]) if v[-1] in "+-" else v
    line = ("set-source-volume @DEFAULT_SOURCE@ " if "SOURCE" in kind else "set-sink-volume @DEFAULT_SINK@ ") + v
elif a[:1] == ["set-mute"] and len(a) >= 3:
    line = ("set-source-mute @DEFAULT_SOURCE@ " if "SOURCE" in a[1] else "set-sink-mute @DEFAULT_SINK@ ") + a[2]
else:
    sys.exit("wpctl (test): only set-volume and set-mute")
c = socket.socket(socket.AF_UNIX)
c.connect("{ctl}")
c.sendall((line + "\\n").encode())
said = c.recv(4096).decode().strip()
sys.exit(0 if said == "OK" else said)
"""


def exit_words(code):
    """How a program ended, as `Popen.returncode` says: its exit status, or
    the signal that ended it by name."""
    if code is None:
        return "running"
    if code < 0:
        try:
            return f"killed by {signal.Signals(-code).name}"
        except ValueError:
            return f"killed by signal {-code}"
    return f"exited with {code}"


def oom_kills():
    """`oom_kill` of this process's cgroup (v2), or why it is not known."""
    try:
        with open("/proc/self/cgroup") as f:
            path = f.read().strip().split("::", 1)[1]
        with open(f"/sys/fs/cgroup{path}/memory.events") as f:
            events = dict(l.split() for l in f if l.strip())
        return events.get("oom_kill", "not counted")
    except (OSError, IndexError, ValueError) as e:
        return f"not known ({e})"


class Failure(Exception):
    pass


# VICTI_E2E_PREFIX=PREFIX: the installed layout instead of the build trees
# (`DESTDIR=D just install /usr` gives D/usr): the programs from PREFIX/bin,
# the scenes from PREFIX/share/victi/scenes, a shell look's compat folder
# PREFIX/lib/victi/compat/bin as scaena finds it (no stand-ins on PATH).
# stub-client is never installed: VICTI_STUB_CLIENT, or limen's build.
PREFIX = os.environ.get("VICTI_E2E_PREFIX") or None


def installed(*rel):
    path = os.path.join(PREFIX, *rel)
    if not os.path.exists(path):
        sys.exit(f"e2e: {path} is not installed (VICTI_E2E_PREFIX={PREFIX})")
    return path


# The memory guard: limen's resident size, and the shell's (victi-shell and
# every process under it: the scene hosts, plugin hosts, a look's own
# programs), are looked at every second; past these ceilings (MiB) the run
# fails and the process is killed before it takes the machine down (a limen
# once reached 17 GiB in a run and the kernel killed it).
MAX_RSS_MIB = {
    "limen": int(os.environ.get("VICTI_E2E_MAX_LIMEN_MIB", "4096")),
    "shell": int(os.environ.get("VICTI_E2E_MAX_SHELL_MIB", "4096")),
}


class MemoryGuard:
    def __init__(self, s):
        self.s = s
        self.peak = {"limen": 0, "shell": 0}
        self.over = []
        self.stopped = threading.Event()
        self.thread = threading.Thread(target=self.run, daemon=True)
        self.thread.start()

    @staticmethod
    def rss(pid):
        try:
            with open(f"/proc/{pid}/status") as f:
                for line in f:
                    if line.startswith("VmRSS:"):
                        return int(line.split()[1]) // 1024
        except OSError:
            pass
        return 0

    @staticmethod
    def children():
        kids = {}
        for pid in os.listdir("/proc"):
            if not pid.isdigit():
                continue
            try:
                with open(f"/proc/{pid}/stat") as f:
                    ppid = int(f.read().rsplit(")", 1)[1].split()[1])
            except (OSError, ValueError, IndexError):
                continue
            kids.setdefault(ppid, []).append(int(pid))
        return kids

    def sample(self):
        alive = [(n, p.pid) for n, p in list(self.s.procs) if p.poll() is None]
        kids = None
        now = {"limen": 0, "shell": 0}
        for name, pid in alive:
            if name == "limen":
                what, pids = "limen", [pid]
            elif name == "shell":
                kids = kids or self.children()
                pids, todo = [], [pid]
                while todo:
                    q = todo.pop()
                    pids.append(q)
                    todo.extend(kids.get(q, []))
                what = "shell"
            else:
                continue
            mib = sum(self.rss(q) for q in pids)
            now[what] = mib
            self.peak[what] = max(self.peak[what], mib)
            if mib > MAX_RSS_MIB[what]:
                line = f"{what} at {mib} MiB resident, over the ceiling of {MAX_RSS_MIB[what]} MiB"
                self.over.append(line)
                print(f"  MEMORY GUARD: {line}; killed", flush=True)
                for q in pids:
                    try:
                        os.kill(q, signal.SIGKILL)
                    except OSError:
                        pass
        # Each second's sizes, by the clock (OUT/memory.tsv), to set beside
        # the log's lines.
        with open(os.path.join(self.s.out, "memory.tsv"), "a") as f:
            f.write(f"{time.strftime('%H:%M:%S')}\t{now['limen']}\t{now['shell']}\n")

    def run(self):
        while not self.stopped.wait(1.0):
            try:
                self.sample()
            except Exception as e:  # the guard never ends the run itself
                print(f"  memory guard: {e}", flush=True)

    def stop(self):
        self.stopped.set()
        self.thread.join(5)
        return self.over


class Session:
    def __init__(self, out):
        self.out = out
        os.makedirs(out, exist_ok=True)
        # More arguments for limen (`--materials`: a budget its watchdog
        # keeps to on lavapipe and a busy host).
        self.limen_extra = []
        self.stub = binary("VICTI_STUB_CLIENT", "limen", "target", "release", "stub-client")
        if PREFIX:
            self.limen, self.metator, self.scaena, self.shell = (
                installed("bin", n) for n in ("limen", "metator", "scaena", "victi-shell"))
            self.scenes = installed("share", "victi", "scenes")
        else:
            self.limen = binary("VICTI_LIMEN", "limen", "target", "release", "limen")
            self.metator = binary("VICTI_METATOR", "metator", "target", "release", "metator")
            self.scaena = binary("VICTI_SCAENA", "scaena", "target", "release", "scaena")
            self.shell = binary("VICTI_SHELL", os.path.basename(REPO), "supervisor", "target", "release", "victi-shell")
            # VICTI_E2E_SCENES: another tree's scenes (an older shell measured
            # against this one, with its own VICTI_SHELL and VICTI_SCAENA).
            self.scenes = os.environ.get("VICTI_E2E_SCENES") or REPO
        self.fake_pulse = binary("VICTI_FAKE_PULSE", os.path.basename(REPO), "supervisor", "target", "release", "examples",
                                 "fake-pulse")
        self.rt = tempfile.mkdtemp(prefix="victi-shell-e2e-", dir="/tmp")
        os.chmod(self.rt, 0o700)
        self.config = os.path.join(self.rt, "config")
        os.makedirs(self.config)
        self.procs = []
        self.debug_sock = None
        self.env = self.make_env()
        self.memory = MemoryGuard(self)

    # ── the environment ─────────────────────────────────────────

    def make_env(self):
        env = {k: v for k, v in os.environ.items() if not k.startswith(("WAYLAND_", "DBUS_", "PULSE_", "PIPEWIRE_", "XDG_"))}
        env.pop("DISPLAY", None)
        data = os.path.join(self.rt, "data")
        os.makedirs(os.path.join(data, "applications"))
        with open(os.path.join(data, "applications", "victi-test-stub.desktop"), "w") as f:
            f.write(f"[Desktop Entry]\nType=Application\nName=Stub Window\nGenericName=A window for the test\n"
                    f"Exec={self.stub} --window launched=4a7fd0\nIcon=utilities-terminal\nKeywords=test;\n")
        # The dock's programs (see `dock`): each a stub window whose app id is
        # its desktop id; one with an icon the theme does not have; one that
        # stays in the tray when its window closes.
        for app, name, icon, colour in DOCK_APPS:
            with open(os.path.join(data, "applications", f"{app}.desktop"), "w") as f:
                f.write(f"[Desktop Entry]\nType=Application\nName={name}\nExec={self.stub} --window {app}={colour}\n"
                        f"Icon={icon}\nActions=new-window;\n\n[Desktop Action new-window]\nName=New Window\n"
                        f"Exec={self.stub} --window {app}={colour}\n")
        # One program whose windows say two app ids: its desktop id, and its
        # StartupWMClass in another case (`dock_two_app_ids`).
        with open(os.path.join(data, "applications", "victi-dock-tool.desktop"), "w") as f:
            f.write(f"[Desktop Entry]\nType=Application\nName=Dock Tool\nExec={self.stub} --window victi-dock-tool=6f4f8f\n"
                    f"Icon=accessories-calculator\nStartupWMClass=victi-tool-main\n")
        with open(os.path.join(data, "applications", "victi-dock-app.desktop"), "w") as f:
            f.write(f"[Desktop Entry]\nType=Application\nName=Dock Tray App\n"
                    f"Exec={sys.executable} {os.path.join(HERE, 'dock_app.py')} victi-dock-app --tray\nIcon=applications-games\n")
        # A screenshot's Open runs the default image viewer (3ae64d4): this
        # session's own, so the build machine's (a desktop entry for PNG in
        # /usr/share) is never started; it runs the xdg-open stand-in.
        # A program whose window comes a moment after it starts
        # (`launch_output`: the focus moves away meanwhile); a script of
        # its own, so that no word of its entry finds the stub's.
        late = os.path.join(self.rt, "latecomer")
        with open(late, "w") as f:
            f.write(f"#!/bin/sh\nsleep 2.5\nexec {self.stub} --window lo-late=7f3f6f\n")
        os.chmod(late, 0o755)
        with open(os.path.join(data, "applications", "victi-e2e-late.desktop"), "w") as f:
            f.write(f"[Desktop Entry]\nType=Application\nName=Latecomer\nExec={late}\nIcon=utilities-terminal\n")
        with open(os.path.join(data, "applications", "victi-e2e-viewer.desktop"), "w") as f:
            f.write("[Desktop Entry]\nType=Application\nName=E2E Viewer\nExec=xdg-open %f\nMimeType=image/png;\nNoDisplay=true\n")
        os.makedirs(os.path.join(self.rt, "xdg-config"), exist_ok=True)
        with open(os.path.join(self.rt, "xdg-config", "mimeapps.list"), "w") as f:
            f.write("[Default Applications]\nimage/png=victi-e2e-viewer.desktop\n")
        # A home of the test's own: the launcher's files index it, never the
        # account's.
        self.home = os.path.join(self.rt, "home")
        os.makedirs(self.home)
        env.update({
            "HOME": self.home,
            "XDG_RUNTIME_DIR": self.rt,
            "XDG_CONFIG_HOME": os.path.join(self.rt, "xdg-config"),
            "XDG_DATA_HOME": data,
            "XDG_DATA_DIRS": "/usr/local/share:/usr/share",
            "XDG_CACHE_HOME": os.path.join(self.rt, "cache"),
            "XDG_STATE_HOME": os.path.join(self.rt, "state"),
            # Screenshots go here, never to the account's own pictures.
            "XDG_PICTURES_DIR": os.path.join(self.rt, "pictures"),
            "DBUS_SESSION_BUS_ADDRESS": f"unix:path={self.rt}/bus",
            "DBUS_SYSTEM_BUS_ADDRESS": f"unix:path={self.rt}/no-system-bus",
            "PIPEWIRE_RUNTIME_DIR": self.rt,
            "PULSE_RUNTIME_PATH": os.path.join(self.rt, "pulse"),
            "PLEAMAR_NO_PORTAL": "1",
            # The hosts take `fault render|logic|wayland` from a scene's
            # socket, for the restart checks.
            "PLEAMAR_HOST_FAULTS": "1",
            "RUST_LOG": "info",
        })
        if os.environ.get("VICTI_E2E_GPU") != "hardware":
            env["VK_ICD_FILENAMES"] = "/usr/share/vulkan/icd.d/lvp_icd.json"
        return env

    def spawn(self, name, argv, env=None, keep_stdout=False):
        log = open(os.path.join(self.out, f"{name}.log"), "w")
        p = subprocess.Popen(argv, env=env or self.env, stdin=subprocess.DEVNULL,
                             stdout=subprocess.PIPE if keep_stdout else log, stderr=log, text=True)
        self.procs.append((name, p))
        return p

    def write_config(self, name, text):
        tmp = os.path.join(self.config, f".{name}.tmp")
        with open(tmp, "w") as f:
            f.write(text)
        os.replace(tmp, os.path.join(self.config, name))

    # ── starting and stopping ───────────────────────────────────

    def start(self, victi_toml="", shell_toml=SHELL_TOML, polkit=False, fakes=()):
        self.write_config("shell.toml", shell_toml)
        self.write_config("metator.toml", METATOR_TOML)
        self.write_config("limen.toml", LIMEN_TOML)
        self.write_config("victi.toml", victi_toml or "version = 1\n")
        self.spawn("dbus", ["dbus-daemon", "--session", f"--address=unix:path={self.rt}/bus", "--nofork", "--nopidfile"])
        self.wait_path(os.path.join(self.rt, "bus"), "the session bus")
        # The sound server: a fake speaking PulseAudio's protocol
        # (supervisor/examples/fake-pulse.rs) with one output and one
        # microphone, never a real one, which would look for the machine's
        # sound cards, cameras and Bluetooth.
        self.spawn("fake-pulse", [self.fake_pulse, os.path.join(self.rt, "pulse", "native"),
                                  os.path.join(self.rt, "fake-pulse.ctl")])
        self.wait_path(os.path.join(self.rt, "fake-pulse.ctl"), "the fake sound server")
        self.wait_path(os.path.join(self.rt, "pulse", "native"), "the fake sound server")
        self.until(lambda: "victi_test" in self.pactl("get-default-sink"), "the output to be the default")
        self.pactl("set-sink-volume", "@DEFAULT_SINK@", "62%")

        # A system bus of the test's own with a fake logind, so the session
        # menu has something to ask that can turn nothing off.
        self.spawn("system-bus", ["dbus-daemon", "--session", f"--address=unix:path={self.rt}/system-bus", "--nofork", "--nopidfile"])
        self.wait_path(os.path.join(self.rt, "system-bus"), "the private system bus")
        self.env["DBUS_SYSTEM_BUS_ADDRESS"] = f"unix:path={self.rt}/system-bus"
        self.logind = self.spawn("fake-logind", [sys.executable, os.path.join(HERE, "fake_login1.py"), self.env["DBUS_SYSTEM_BUS_ADDRESS"]],
                                 keep_stdout=True)
        self.logind_lines = []
        import threading
        threading.Thread(target=lambda: [self.logind_lines.append(l.strip()) for l in self.logind.stdout], daemon=True).start()
        self.until(lambda: "ready" in self.logind_lines, "the fake logind")
        if polkit:
            self.start_polkit()
        for what in fakes:
            self.start_fake(what)
        # Stand-ins for the programs the shell runs: the lock and xdg-open
        # say they were run; a sleeping process plays the session launcher
        # that logging out ends.
        bin_dir = os.path.join(self.rt, "bin")
        os.makedirs(bin_dir)
        for name in ("victi-lock", "xdg-open"):
            with open(os.path.join(bin_dir, name), "w") as f:
                f.write(f"#!/bin/sh\necho \"$@\" >> {self.rt}/{name}.ran\n")
            os.chmod(os.path.join(bin_dir, name), 0o755)
        # wpctl (a look's volume keys) as the fake sound server takes it:
        # set-volume [-l LIMIT] TARGET N%+|N%-|N% and set-mute TARGET
        # 0|1|toggle, for the default sink and source (the limit not kept).
        with open(os.path.join(bin_dir, "wpctl"), "w") as f:
            f.write(WPCTL_SHIM.format(python=sys.executable, ctl=os.path.join(self.rt, "fake-pulse.ctl")))
        os.chmod(os.path.join(bin_dir, "wpctl"), 0o755)
        # metator's own `msg` is on the PATH, as installed: the on-screen
        # display asks it whether a full-screen window hides the bar.
        os.symlink(self.metator, os.path.join(bin_dir, "metator"))
        # Programs a test puts on the session's PATH too (a shell look's
        # `victi-hypr`, and `victi-shell` its logic asks to lock).
        for name, path in getattr(self, "extra_bin", {}).items():
            os.symlink(path, os.path.join(bin_dir, name))
        self.env["PATH"] = bin_dir + ":" + (os.path.join(PREFIX, "bin") + ":" if PREFIX else "") + self.system_path(("victi-settings",))
        self.launcher = self.spawn("fake-launcher", ["sleep", "3600"])
        self.env["VICTI_SESSION_PID"] = str(self.launcher.pid)

        # The debug socket's test hooks, among them the headless backend's
        # software gamma path (256-entry ramps applied to what an output
        # "shows", `screenshot-displayed`; never to its frames), for the
        # night light's checks.
        limen_env = dict(self.env, LIMEN_TEST_HOOKS="1")
        self.spawn("limen", [self.limen, "--backend", "headless", "--socket", "e2e", "--wm-socket", "e2e-wm",
                             "--size", f"{SIZE[0]}x{SIZE[1]}", "--debug-socket", "e2e-debug",
                             "--config-dir", self.config, *self.limen_extra], env=limen_env)
        self.wait_path(os.path.join(self.rt, "e2e-debug"), "limen's debug socket")
        self.debug_sock = socket.socket(socket.AF_UNIX)
        self.debug_sock.connect(os.path.join(self.rt, "e2e-debug"))
        self.debug_file = self.debug_sock.makefile("rw")
        # metator draws with this checkout's wm/ scenes, not installed ones.
        wm_env = dict(self.env, WAYLAND_DISPLAY="e2e-wm", LIMEN_WM_DISPLAY="e2e-wm", METATOR_SCENES=self.scenes)
        self.spawn("metator", [self.metator, "--config-dir", self.config], env=wm_env)
        self.until(lambda: self.state()["wm"]["bound"] is True, "metator to bind")
        self.env["WAYLAND_DISPLAY"] = "e2e"
        self.spawn("shell", [self.shell, "--scenes", self.scenes, "--scaena", self.scaena, "--config-dir", self.config])
        self.until(lambda: self.bar_layer() is not None, "the bar")
        self.until(lambda: self.zone("victi-bar-HEADLESS-1", name="clock_hit") is not None, "the bar's clock to be laid out", timeout=60)

    def start_polkit(self):
        """A fake polkit and helper on the private system bus (fake_polkit.py):
        the session is `e2e`, the helper's socket the fake's, the password
        a word made now that nothing else knows."""
        import random
        import string
        import threading
        rnd = random.SystemRandom()
        self.polkit_password = "tide" + "".join(rnd.choice(string.ascii_lowercase) for _ in range(12))
        self.env["XDG_SESSION_ID"] = "e2e"
        self.env["PLEAMAR_POLKIT_HELPER"] = os.path.join(self.rt, "polkit-helper.sock")
        log = open(os.path.join(self.out, "fake-polkit.log"), "w")
        self.polkit = subprocess.Popen(
            [sys.executable, os.path.join(HERE, "fake_polkit.py"), self.env["DBUS_SYSTEM_BUS_ADDRESS"],
             self.env["PLEAMAR_POLKIT_HELPER"], self.polkit_password],
            env=self.env, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=log, text=True)
        self.procs.append(("fake-polkit", self.polkit))
        self.polkit_lines = []

        def read():
            for line in self.polkit.stdout:
                self.polkit_lines.append(line.strip())
                log.write(line)
                log.flush()
        threading.Thread(target=read, daemon=True).start()
        self.until(lambda: "ready" in self.polkit_lines, "the fake polkit")

    def start_fake(self, what):
        """One of scaena's fakes on the private system bus (its
        tests/fakes/netbt.py): `nm` (NetworkManager), `bluez`, `ppd`
        (power-profiles-daemon). Before the shell, which picks
        NetworkManager over the kernel when it starts. Steered through
        `fake_call`."""
        script = os.path.join(ROOT, "scaena", "tests", "fakes", "netbt.py")
        p = subprocess.Popen([sys.executable, "-I", script, what, self.env["DBUS_SYSTEM_BUS_ADDRESS"]],
                             env=self.env, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                             stderr=open(os.path.join(self.out, f"fake-{what}.log"), "w"), text=True)
        self.procs.append((f"fake-{what}", p))
        line = p.stdout.readline().strip()
        if line != "ready":
            raise Failure(f"the fake {what} did not start ({line!r})")
        return p

    def fake_call(self, name, iface, method, *args, sig=None):
        """A method of a fake's steering (`/org/pleamar/Fake`), through
        gdbus on the private system bus: its answer as text."""
        cmd = ["gdbus", "call", "--address", self.env["DBUS_SYSTEM_BUS_ADDRESS"], "--dest", name,
               "--object-path", "/org/pleamar/Fake", "--method", f"{iface}.{method}", *[str(a) for a in args]]
        r = subprocess.run(cmd, env=self.env, capture_output=True, text=True, timeout=10)
        if r.returncode != 0:
            raise Failure(f"{name} {method}: {r.stderr.strip()}")
        return r.stdout.strip()

    def polkit_order(self, line):
        self.polkit.stdin.write(line + "\n")
        self.polkit.stdin.flush()

    def stop(self):
        """Stops everything; fails if a process of the session is left, or
        if limen or the shell went over its memory ceiling."""
        over = self.memory.stop()
        print(f"  peak resident size: limen {self.memory.peak['limen']} MiB, "
              f"the shell {self.memory.peak['shell']} MiB", flush=True)
        shell = [p for n, p in self.procs if n == "shell"]
        for p in shell:
            p.send_signal(signal.SIGTERM)
            try:
                p.wait(10)
            except subprocess.TimeoutExpired:
                raise Failure("victi-shell did not stop on SIGTERM")
            if p.returncode != 0 and not over:
                raise Failure(f"victi-shell exited with {p.returncode}")
        time.sleep(0.3)
        for name, p in reversed(self.procs):
            if p.poll() is None:
                p.send_signal(signal.SIGTERM)
        for name, p in reversed(self.procs):
            try:
                p.wait(5)
            except subprocess.TimeoutExpired:
                p.kill()
        # A grandchild may still be on its way out when its parent has been
        # reaped: Xwayland, xwayland-satellite's child, ends once the
        # satellite (which limen stops and waits for) has gone, a moment
        # later. Gone within 5 s is not left behind.
        begun = time.time()
        left = was = self.leftovers()
        while left and time.time() < begun + 5:
            time.sleep(0.1)
            left = self.leftovers()
        if was and not left:
            print(f"  note: {[c for _, c in was]} went {time.time() - begun:.1f} s after the session stopped", flush=True)
        for pid, _ in left:
            try:
                os.kill(pid, signal.SIGKILL)
            except OSError:
                pass
        shutil.rmtree(self.rt, ignore_errors=True)
        if over:
            raise Failure(f"memory: {'; '.join(over)}")
        if left:
            raise Failure(f"processes left after the session stopped: {left}")

    def leftovers(self):
        found = []
        want = f"XDG_RUNTIME_DIR={self.rt}".encode()
        for pid in os.listdir("/proc"):
            if not pid.isdigit() or int(pid) == os.getpid():
                continue
            try:
                with open(f"/proc/{pid}/environ", "rb") as f:
                    env = f.read().split(b"\0")
                with open(f"/proc/{pid}/stat") as f:
                    if f.read().split()[2] == "Z":
                        continue
                with open(f"/proc/{pid}/comm") as f:
                    comm = f.read().strip()
            except OSError:
                continue
            if want in env:
                found.append((int(pid), comm))
        return found

    # ── waiting ─────────────────────────────────────────────────

    def until(self, ok, what, timeout=TIMEOUT):
        end = time.time() + timeout
        last = None
        while time.time() < end:
            try:
                if ok():
                    return
            except (KeyError, TypeError, IndexError, ValueError, Failure) as e:
                last = e
            for name, p in self.procs:
                if name in ("limen", "shell", "metator") and p.poll() is not None:
                    raise Failure(f"{name} {exit_words(p.returncode)} while waiting for {what}")
            time.sleep(0.1)
        raise Failure(f"timed out waiting for {what}" + (f" (last: {last})" if last else ""))

    def health(self):
        """How the session's own programs are, for a failure's report: each
        running or how it ended, what limen's log says of a lost device or a
        panic, and the kernel's out-of-memory kills in this cgroup."""
        lines = []
        for name, p in self.procs:
            if name in ("limen", "shell", "metator"):
                lines.append(f"{name}: " + ("running" if p.poll() is None else exit_words(p.returncode)))
        try:
            with open(os.path.join(self.out, "limen.log"), errors="replace") as f:
                bad = [l.rstrip() for l in f if re.search(r"panicked|device (was )?lost|DeviceLost|out of memory", l)]
            lines.append(f"limen.log: {len(bad)} lines of a panic or a lost device" + (f", last {bad[-1][:200]!r}" if bad else ""))
        except OSError as e:
            lines.append(f"limen.log: {e}")
        lines.append(f"out-of-memory kills in this cgroup: {oom_kills()}")
        return lines

    def wait_path(self, path, what):
        self.until(lambda: os.path.exists(path), what)

    def settle(self):
        """Waits for the scenes' springs to come to rest (they run under a
        second), then for limen to have shown the result."""
        time.sleep(0.8)
        try:
            self.until(lambda: self.state()["settled"] is True, "limen to settle")
        except Failure as e:
            # What it still waited for (limen's `unsettled_by`).
            why = None
            try:
                why = self.state().get("unsettled_by")
                # Who keeps it drawing: each client's commits over a second.
                a = self.debug("wakes")
                time.sleep(1)
                b = self.debug("wakes")
                was = {c.get("id"): c.get("commits", 0) for c in a.get("clients", [])}
                busy = sorted(
                    ((c.get("commits", 0) - was.get(c.get("id"), 0), c.get("pid")) for c in b.get("clients", [])),
                    reverse=True,
                )[:4]
                why = f"{why}; commits in a second: {busy}"
            except Exception as f:
                why = f"{why}; no state: {f}"
            raise Failure(f"{e} (still: {why})") from None

    # ── limen ───────────────────────────────────────────────────

    def debug(self, request):
        self.debug_file.write(request + "\n")
        self.debug_file.flush()
        reply = json.loads(self.debug_file.readline())
        if reply.get("ok") is not True:
            raise Failure(f"limen: {request}: {reply.get('error')}")
        return reply

    def state(self):
        return self.debug("state")

    def keyboard_on(self, namespace, what):
        """Waits until that layer surface is mapped and has the keyboard."""
        self.until(lambda: (self.layer(namespace) or {}).get("focused") is True, what)

    def layer(self, namespace):
        for l in self.state().get("layers", []):
            if l.get("namespace") == namespace and l.get("mapped"):
                return l
        return None

    def mapped_layers(self):
        """Namespaces of the layer surfaces on screen. A closed surface of
        scaena's is unmapped, not destroyed: limen still lists it, with
        `mapped` false, and it covers nothing."""
        return [l["namespace"] for l in self.state().get("layers", []) if l.get("mapped")]

    def bar_layer(self):
        return self.layer("victi-bar-HEADLESS-1")

    def windows(self):
        return self.state().get("windows", [])

    def shot(self, name):
        path = os.path.join(self.out, f"{name}.png")
        self.debug(f"screenshot {path}")
        return path

    def pointer(self, x, y):
        self.debug(f"pointer {x} {y}")

    def click(self, x, y, button=BTN_LEFT):
        self.pointer(x, y)
        time.sleep(0.15)
        self.debug(f"button {button} press")
        time.sleep(0.06)
        self.debug(f"button {button} release")

    def key(self, name):
        if name in SHIFTED:
            self.debug(f"key {KEYS['LeftShift']} press")
            self.key(SHIFTED[name])
            self.debug(f"key {KEYS['LeftShift']} release")
            return
        code = KEYS[name]
        self.debug(f"key {code} press")
        self.debug(f"key {code} release")
        time.sleep(0.03)

    def type(self, text):
        for c in text:
            self.key(c)

    def chord(self, *names):
        """Keys held together: the last is pressed while the others are down."""
        for n in names:
            self.debug(f"key {KEYS[n]} press")
        for n in reversed(names):
            self.debug(f"key {KEYS[n]} release")
        time.sleep(0.03)

    # ── the shell ───────────────────────────────────────────────

    def msg(self, *words):
        r = subprocess.run([self.shell, "msg", *words], env=self.env, capture_output=True, text=True, timeout=10)
        if r.returncode != 0:
            raise Failure(f"victi-shell msg {' '.join(words)}: {r.stderr.strip()}")
        return r.stdout.strip()

    def say(self, scene, *lines):
        r = subprocess.run([self.scaena, "--say", scene, *lines], env=self.env, capture_output=True, text=True, timeout=10)
        return r.stdout

    def describe(self, scene):
        out = self.say(scene, "describe json")
        try:
            return json.loads(out)
        except ValueError:
            return []

    def dump(self, name, scene):
        """What a scene tells assistive technology and agents, kept with the pictures."""
        with open(os.path.join(self.out, f"describe-{name}.json"), "w") as f:
            json.dump(self.describe(scene), f, indent=1)

    def zone(self, scene, label=None, name=None, part=None):
        """A zone of a running scene, by its label or name (and surface):
        its node, with `box` in that surface's coordinates."""
        def walk(nodes):
            for n in nodes:
                if (label is None or n.get("label") == label) and (name is None or n.get("name", "").startswith(name)):
                    yield n
                yield from walk(n.get("children", []))
        for p in self.describe(scene):
            if part is not None and p.get("name") != part:
                continue
            for n in walk(p.get("nodes", [])):
                if n.get("role") != "text":
                    return n
        return None

    def still_zone(self, scene, label=None, name=None, part=None):
        """A zone of the bar once its island has come to rest: the bar's
        islands spring to their new widths (as the earlier design's do) when a module
        comes or goes, so a zone read mid-way would be pressed where it was.
        Two reads 0.3 s apart that agree."""
        last = None
        for _ in range(40):
            z = self.zone(scene, label=label, name=name, part=part)
            if z is not None and last is not None and z["box"] == last["box"]:
                return z
            last = z
            time.sleep(0.3)
        return last

    def get(self, scene, name):
        return self.say(scene, f"get {name}").strip()

    def pactl(self, *args):
        """`pactl ARGS`, as the fake sound server answers it (its control
        socket takes pactl's words for what these tests ask)."""
        c = socket.socket(socket.AF_UNIX)
        c.settimeout(10)
        try:
            c.connect(os.path.join(self.rt, "fake-pulse.ctl"))
            c.sendall((" ".join(args) + "\n").encode())
            buf = b""
            while not buf.endswith(b"\n"):
                chunk = c.recv(4096)
                if not chunk:
                    break
                buf += chunk
            return buf.decode().strip()
        except OSError:
            return ""
        finally:
            c.close()

    def window(self, app_id, color):
        env = dict(self.env)
        self.spawn(f"stub-{app_id}", [self.stub, "--window", f"{app_id}={color}"], env=env)
        self.until(lambda: any(w["app_id"] == app_id and w["visible"] for w in self.windows()), f"window {app_id}")

    def wm_action(self, *words):
        subprocess.run([self.metator, "msg", "action", *words], env=dict(self.env, WAYLAND_DISPLAY="e2e"),
                       capture_output=True, text=True, timeout=10)

    def system_path(self, hidden):
        """The PATH's programs without `hidden` (programs the checks play
        or take away themselves, which may be installed on this machine):
        a directory of links to all the others, first come first linked."""
        shadow = os.path.join(self.rt, "system-bin")
        os.makedirs(shadow, exist_ok=True)
        for d in self.env.get("PATH", "/usr/bin:/bin").split(":"):
            try:
                names = os.listdir(d)
            except OSError:
                continue
            for name in names:
                link = os.path.join(shadow, name)
                if name in hidden or os.path.lexists(link):
                    continue
                os.symlink(os.path.join(d, name), link)
        return shadow

    def stand_in(self, name, script):
        """A program of the session's PATH, replaced by a shell script (None: removed)."""
        path = os.path.join(self.rt, "bin", name)
        if script is None:
            if os.path.exists(path):
                os.remove(path)
            return
        with open(path + ".tmp", "w") as f:
            f.write("#!/bin/sh\n" + script + "\n")
        os.chmod(path + ".tmp", 0o755)
        os.replace(path + ".tmp", path)

    def says(self, scene, words):
        """Whether what a scene tells (describe) has these words anywhere."""
        return words in json.dumps(self.describe(scene))

    def on_output(self, namespace):
        """The output a mapped layer surface is on, or None."""
        layer = self.layer(namespace)
        return layer.get("output") if layer else None

    def ran(self, name):
        """What a stand-in program (victi-lock, xdg-open) was run with, a line a run."""
        try:
            with open(os.path.join(self.rt, f"{name}.ran")) as f:
                return f.read().splitlines()
        except OSError:
            return []

    def pixel(self, path, x, y):
        from PIL import Image
        with Image.open(path) as im:
            return im.convert("RGB").getpixel((int(x), int(y)))

    def wl(self, *argv, data=None):
        if argv[0] == "wl-copy":
            # It forks and serves in the background: nothing to wait for on its output.
            subprocess.run(list(argv), env=self.env, input=data or b"", stdout=subprocess.DEVNULL,
                           stderr=subprocess.DEVNULL, timeout=10)
            return b""
        r = subprocess.run(list(argv), env=self.env, input=data, capture_output=True, timeout=10)
        return r.stdout

    def metator_state(self):
        r = subprocess.run([self.metator, "msg", "state"], env=dict(self.env, WAYLAND_DISPLAY="e2e"), capture_output=True, text=True, timeout=10)
        return json.loads(r.stdout)["state"]


def pointer_onto(s, output, at):
    """The pointer onto OUTPUT at AT (global logical pixels), and metator
    told: limen says where the pointer is only with an update it starts, and
    a move alone starts none, so the launcher's key (victi-config's default
    Super+D, which starts one) opens the launcher there and Escape closes it.
    What `msg screenshot output` and every summoning order then take is that
    output."""
    link = os.path.join(s.rt, "bin", "victi-shell")
    if not os.path.lexists(link):
        os.symlink(s.shell, link)
    s.pointer(*at)
    time.sleep(0.2)
    s.chord("LeftMeta", "d")
    s.until(lambda: s.on_output("victi-launcher") == output, f"the launcher on {output} (the pointer's update)")
    s.key("Escape")
    s.until(lambda: s.layer("victi-launcher") is None, "the launcher closed")
    s.until(lambda: next((o for o in s.metator_state()["outputs"] if o["name"] == output), {}).get("pointer") is True,
            f"metator to say the pointer is on {output}")


def centre(box, origin=(0, 0)):
    x, y, w, h = box
    return origin[0] + x + w / 2, origin[1] + y + h / 2


def proc_stat(pid):
    """The fields of /proc/PID/stat after the program's name (its state
    first, then its parent), or None once the process is gone: also when it
    goes between a look that found it and this read."""
    try:
        with open(f"/proc/{pid}/stat") as f:
            return f.read().rsplit(")", 1)[1].split()
    except (OSError, IndexError):
        return None


def proc_ended(pid):
    """The process is gone, or a zombie its parent has not reaped yet."""
    st = proc_stat(pid)
    return st is None or st[0] == "Z"


# VICTI_E2E_SOFT=1: a failed check is said and the run goes on (what
# else fails with it), failing at the end.
SOFT = os.environ.get("VICTI_E2E_SOFT") == "1"
SOFT_FAILED = []


# Parts of a mode that could not run here (a package or a program not
# built): said as `SKIPPED: WHAT: WHY` at once and again at the end; with
# VICTI_TEST_STRICT=1 (victi-session's dev/e2e-all) the run fails on them.
SKIPPED = []


def skipped(what, why):
    SKIPPED.append(f"{what}: {why}")
    print(f"SKIPPED: {what}: {why}", flush=True)


def check(cond, what):
    if not cond:
        if SOFT:
            SOFT_FAILED.append(what)
            print(f"  FAIL {what}", flush=True)
            return
        raise Failure(what)
    print(f"  ok  {what}", flush=True)


def audit(s, scene, what):
    """Everything a surface tells assistive technology and agents that is not a
    loose text (a zone, a field) has a role and a label. A list that scrolls
    (a column with a `view:`) cannot carry a label of its own in the language:
    it is read through its items, which do. A menu's separator says nothing
    by design."""
    bad = []

    def walk(nodes):
        for n in nodes:
            role = n.get("role")
            if role not in ("text", "list", "separator") and (not role or not (n.get("label") or "").strip()):
                bad.append(n.get("name", "?"))
            walk(n.get("children", []))

    found = 0
    for surface in s.describe(scene):
        walk(surface.get("nodes", []))
        found += len(surface.get("nodes", []))
    check(found > 0 and not bad, f"everything {what} tells has a role and a label ({found} nodes, without: {bad})")


def checks(s):
    """The shell's functions, through limen's input and the private services."""
    BAR = "victi-bar-HEADLESS-1"
    bar = s.bar_layer()
    # [bar] height is the islands' height (30 by default); the bar keeps it
    # and a gap of 8 px either side.
    # The bar's sheets hang from it on its own surface, the whole output:
    # it reserves 46 px all the same (30 px islands and a gap either side).
    check(bar["exclusive_zone"] == 46 and round(bar["rect"][3]) == SIZE[1],
          f"the bar is a top layer over the whole output that reserves 46 px (30 px islands and their gaps) ({bar['rect']}, {bar['exclusive_zone']})")
    # start() waits for the bar alone. The wallpaper and the dock are scenes
    # of their own that map in their own time (on an idle machine within
    # some 40 ms of the bar's clock, later under load): each is waited for,
    # then nothing else may be there.
    s.until(lambda: s.layer(WALL) is not None, "the wallpaper")
    s.until(lambda: s.layer(DOCK) is not None, "the dock")
    names = s.mapped_layers()
    check(sorted(names) == AT_REST, f"nothing but the bar, the dock and the wallpaper is mapped while closed ({names})")

    # Workspaces: two windows on the first, then a click on the second cell.
    s.window("editor", "1e2127")
    s.window("paper", "f3f1ec")
    s.until(lambda: s.zone(BAR, label="Workspace 2") is not None, "a second workspace cell")
    s.until(lambda: "paper" in s.get(BAR, "wm.app_id") or "paper" in s.get(BAR, "wm.title"), "the title module to follow the focus")
    s.shot("e2e-01-bar")
    ws2 = s.zone(BAR, label="Workspace 2")
    s.click(*centre(ws2["box"]))
    s.until(lambda: s.metator_state()["outputs"][0]["workspaces"][1]["active"] is True, "workspace 2 shown after the click")
    s.until(lambda: not any(w["visible"] for w in s.windows()), "the windows of workspace 1 hidden")
    check(True, "a click on a workspace cell switches the workspace (through metator)")
    s.shot("e2e-02-workspace-2")
    ws1 = s.zone(BAR, label="Workspace 1")
    s.click(*centre(ws1["box"]))
    s.until(lambda: s.metator_state()["outputs"][0]["workspaces"][0]["active"] is True, "back to workspace 1")
    check(True, "and back")

    # The mode indicator: three modes, each its glyph and its name in words
    # (the zone's label, the tooltip); a click goes to the next.
    check(s.metator_state()["mode"] == "scrolling", "an older file's tiling with columns starts in scrolling")
    for now, then in (("scrolling", "tiling"), ("tiling", "stacking"), ("stacking", "scrolling")):
        s.until(lambda: s.get(BAR, "wm.mode") == now, f"the indicator says {now}")
        mode = s.still_zone(BAR, name="mode_hit")
        check(now.capitalize() in mode.get("label", ""), f"its name says {now} ({mode.get('label')})")
        # Off the button and back: the tooltip comes after a rest on it.
        s.pointer(640, 400)
        time.sleep(0.3)
        s.pointer(*centre(mode["box"]))
        s.until(lambda: text_of(s, BAR, "tip_text").lower().startswith(now), f"the tooltip names {now}")
        s.click(*centre(mode["box"]))
        s.until(lambda: s.metator_state()["mode"] == then, f"{then} after a click on the mode")
    check(True, "the mode indicator goes scrolling, tiling, stacking, scrolling, saying each in words")

    # The wheel over a workspace cell cycles the workspaces (the module's zone
    # is under the cells, and the cells do not swallow the wheel).
    cell = s.zone(BAR, label="Workspace 1")
    s.pointer(*centre(cell["box"]))
    time.sleep(0.2)
    s.debug("axis vertical 15")
    s.until(lambda: s.metator_state()["outputs"][0]["workspaces"][1]["active"] is True, "workspace 2 after the wheel down")
    time.sleep(0.3)
    s.debug("axis vertical -15")
    s.until(lambda: s.metator_state()["outputs"][0]["workspaces"][0]["active"] is True, "workspace 1 after the wheel up")
    check(True, "the wheel on the workspaces cycles them")

    # The clock's calendar.
    clock = s.zone(BAR, name="clock_hit")
    s.click(*centre(clock["box"]))
    s.until(lambda: s.get(BAR, "cal_open") == "true", "the calendar to open")
    s.until(lambda: s.zone(BAR, name="cal_region") is not None, "the calendar's sheet on screen")
    s.settle()
    s.shot("e2e-03-calendar")
    s.dump("bar-calendar", BAR)
    audit(s, BAR, "the bar and its calendar")
    s.click(*centre(clock["box"]))
    s.until(lambda: s.get(BAR, "cal_open") == "false", "the calendar to close")
    check(True, "the clock opens and closes the calendar")
    bar_sheets(s)

    # Volume: the private sound server's null sink.
    s.until(lambda: s.zone(BAR, name="vol_hit") is not None, "the volume module")
    vol = s.zone(BAR, name="vol_hit")
    check("62" in vol.get("value", ""), f"the volume module shows the sink's volume ({vol.get('value')})")
    s.click(*centre(vol["box"]))
    s.until(lambda: "yes" in s.pactl("get-sink-mute", "@DEFAULT_SINK@"), "a click to mute the sink")
    s.click(*centre(vol["box"]))
    s.until(lambda: "no" in s.pactl("get-sink-mute", "@DEFAULT_SINK@"), "a second click to unmute it")
    check(True, "a click on the volume mutes and unmutes")

    # The tray: an item of our own on the private bus.
    item = s.spawn("tray-item", [sys.executable, os.path.join(HERE, "sni_item.py"), "applications-games", "Test item"], keep_stdout=True)
    s.until(lambda: s.zone(BAR, label="Test item") is not None, "the tray item in the bar")
    lines = []
    import threading
    threading.Thread(target=lambda: [lines.append(l.strip()) for l in item.stdout], daemon=True).start()
    tray = s.still_zone(BAR, label="Test item")
    s.click(*centre(tray["box"]))
    s.until(lambda: "activate" in lines, "the item to hear its click")
    check(True, "a click on a tray icon activates its item")
    s.click(*centre(tray["box"]), button=BTN_RIGHT)
    s.until(lambda: s.get(BAR, "menu_open") == "true", "the item's menu to open")
    s.settle()
    s.shot("e2e-04-tray-menu")
    audit(s, BAR, "the bar and the tray menu")
    row = s.zone(BAR, label="Open window")
    check(row is not None, "the menu shows the item's rows")
    s.say(BAR, f"press {row['name']}")
    s.until(lambda: any(l.startswith("menu 1") for l in lines), "the item to hear the menu click")
    check(True, "a menu row reaches the item (dbusmenu)")
    tray_menu_scroll(s)
    now_playing(s)

    # A notification with actions, on the private bus.
    note = subprocess.Popen(["notify-send", "-a", "Builds", "-i", "dialog-information", "--action=default=Open",
                             "--action=retry=Retry", "Build finished", "victi-shell: 51 tests passed in 1.6 s"],
                            env=s.env, stdout=subprocess.PIPE, text=True)
    s.until(lambda: s.layer("victi-notifications") is not None, "the notification popup")
    s.settle()
    s.shot("e2e-05-notification")
    s.dump("notifications", "victi-notifications")
    audit(s, "victi-notifications", "a notification popup")
    layer = s.layer("victi-notifications")
    origin = (layer["rect"][0], layer["rect"][1])
    retry = s.zone("victi-notifications", label="Retry")
    check(retry is not None, "the popup shows the action button")
    s.click(*centre(retry["box"], origin))
    out, _ = note.communicate(timeout=10)
    check(out.strip() == "retry", f"the action reaches the sender ({out.strip()!r})")
    s.until(lambda: s.layer("victi-notifications") is None, "the popup to go once acted on")

    # A critical card stays until dismissed, and nothing counts down for it:
    # the notifications' logic sleeps. Its timers' step (every 250 ms) ran
    # for as long as any card showed: four wake-ups a second for a card
    # left on the screen (found in a soak run).
    subprocess.run(["notify-send", "-a", "Power", "-u", "critical", "Battery low", "Plug in soon"],
                   env=s.env, timeout=10)
    s.until(lambda: s.layer("victi-notifications") is not None, "the critical popup")
    s.pointer(SIZE[0] // 2, SIZE[1] // 2)
    time.sleep(1.5)
    woke = host_wakes(s, 5) or {}
    logic = sum(n for t, n in woke.items() if t.startswith("logic\u00b7victi-no"))
    check(logic <= 2, f"a critical card shown: the notifications' logic asleep ({logic} wake-ups in 5 s)")
    check(s.layer("victi-notifications") is not None, "the critical card still shown")
    s.msg("notifications", "clear")
    s.until(lambda: s.layer("victi-notifications") is None, "the critical popup to go when cleared")

    # Do not disturb: a new one goes to the centre only, and the bell counts it.
    s.msg("notifications", "dnd", "on")
    s.until(lambda: s.get(BAR, "notif.dnd") == "true", "the bars to know do not disturb")
    subprocess.run(["notify-send", "-a", "Mail", "Quiet message", "This one waits in the centre"], env=s.env, timeout=10)
    s.until(lambda: s.get(BAR, "notif.count") == "1", "the bell to count the waiting one")
    check(s.layer("victi-notifications") is None, "no popup while do not disturb is on")
    s.msg("notifications", "dnd", "off")

    # The notification centre, with the one that waits in it.
    s.msg("notifications", "centre")
    s.until(lambda: s.get("victi-notifications", "centre_open") == "true", "the centre to open")
    s.until(lambda: s.zone("victi-notifications", label="Clear all") is not None, "the centre's list")
    audit(s, "victi-notifications", "the notification centre")
    s.msg("notifications", "centre")
    s.until(lambda: s.get("victi-notifications", "centre_open") == "false", "the centre to close")
    centre_scroll(s)

    # The launcher: toggled from outside, typed into, Enter starts the entry.
    s.msg("launcher", "toggle")
    s.until(lambda: (s.layer("victi-launcher") or {}).get("keyboard_interactivity") == "exclusive", "the launcher with the keyboard")
    launcher_wheel(s)
    s.type("stub")
    s.until(lambda: s.get("victi-launcher", "matched") not in ("", "0") and s.get("victi-launcher", "searching") == "true", "matches for what was typed")
    s.settle()
    s.shot("e2e-06-launcher")
    s.dump("launcher", "victi-launcher")
    audit(s, "victi-launcher", "the launcher")
    s.key("Return")
    s.until(lambda: any(w["app_id"] == "launched" for w in s.windows()), "the chosen entry to start a window")
    s.until(lambda: s.layer("victi-launcher") is None, "the launcher to close")
    check(True, "the launcher opens, filters as it is typed into, and Enter starts the entry")
    s.until(lambda: sorted(s.mapped_layers()) == AT_REST, "the closed launcher and the notifications to be unmapped")
    check(True, f"closed surfaces are unmapped, only the bar, the dock and the wallpaper are on screen ({s.mapped_layers()})")
    # What the launcher started is loose from the shell on purpose: close it here.
    for pid, comm in s.leftovers():
        try:
            with open(f"/proc/{pid}/cmdline", "rb") as f:
                if b"launched=" in f.read():
                    os.kill(pid, signal.SIGTERM)
        except OSError:
            pass

    # The bar from the keyboard.
    s.msg("bar", "focus")
    s.until(lambda: s.get(BAR, "kb") == "true", "the bar to take the keyboard")
    s.key("Right")
    s.key("Right")
    s.settle()
    s.shot("e2e-07-bar-keyboard")
    s.key("Escape")
    s.until(lambda: s.get(BAR, "kb") == "false", "Escape to give it back")
    check(True, "the bar takes the keyboard on `msg bar focus` and gives it back on Escape")



def bar_sheets(s):
    """The bar's sheets are on the bar's own surface, as tall as the output,
    and not popups (the earlier design's drop: island, neck and sheet one glass). What
    popups gave for free, checked: the pointer reaches the windows under the
    transparent part; a press outside an open sheet closes it and goes no
    further; the bar has the keyboard while one is open and gives it back;
    Escape closes; one sheet at a time; no sheet below the output; and a
    full-screen window still hides the bar."""
    BAR = "victi-bar-HEADLESS-1"
    wins = {w["app_id"]: w for w in s.windows() if w.get("visible")}
    check({"editor", "paper"} <= set(wins), f"two windows side by side ({sorted(wins)})")
    focus = lambda: (s.metator_state().get("focus") or {}).get("app_id")
    other = "editor" if focus() == "paper" else "paper"
    r = wins[other]["rect"]
    spot = (r[0] + r[2] / 2, r[1] + r[3] * 0.6)
    s.click(*spot)
    s.until(lambda: focus() == other, f"a press on {other}, under the bar's surface, to focus it")
    check(True, "a press under the bar's transparent part goes to the window there")
    names = sorted(s.mapped_layers())

    # The calendar: on the bar's surface, with the keyboard, not below the output.
    other = "editor" if focus() == "paper" else "paper"
    r = wins[other]["rect"]
    spot = (r[0] + r[2] / 2, r[1] + r[3] * 0.6)
    clock = s.still_zone(BAR, name="clock_hit")
    s.click(*centre(clock["box"]))
    s.until(lambda: s.get(BAR, "cal_open") == "true", "the calendar")
    s.until(lambda: s.zone(BAR, name="cal_region") is not None, "the calendar's sheet")
    check(sorted(s.mapped_layers()) == names, f"the calendar is no surface of its own ({s.mapped_layers()})")
    s.until(lambda: (s.bar_layer() or {}).get("focused") is True, "the bar to have the keyboard while its calendar is open")
    s.settle()
    box = s.zone(BAR, name="cal_region")["box"]
    check(46 <= box[1] and box[1] + box[3] <= SIZE[1], f"the calendar hangs under the bar, within the output ({box})")
    s.click(*spot)
    s.until(lambda: s.get(BAR, "cal_open") == "false", "a press outside to close the calendar")
    time.sleep(0.5)
    check(focus() != other, f"the press that closed it went no further ({other} not focused: {focus()})")
    s.until(lambda: (s.bar_layer() or {}).get("focused") is not True, "the keyboard given back")
    check(True, "a press outside the calendar closes it, and the bar gives the keyboard back")
    s.click(*centre(clock["box"]))
    s.until(lambda: s.get(BAR, "cal_open") == "true", "the calendar again")
    s.until(lambda: (s.bar_layer() or {}).get("focused") is True, "the keyboard")
    s.key("Escape")
    s.until(lambda: s.get(BAR, "cal_open") == "false", "Escape to close the calendar")
    check(True, "Escape closes it")
    # One sheet at a time: the calendar open, a menu asked for.
    s.click(*centre(clock["box"]))
    s.until(lambda: s.get(BAR, "cal_open") == "true", "the calendar again")
    s.say(BAR, "fact menu_open true")
    s.until(lambda: s.get(BAR, "cal_open") == "false", "a menu opened to close the calendar")
    check(s.get(BAR, "menu_open") == "true", "one sheet at a time: a menu opened closes the calendar")
    s.say(BAR, "fact menu_open false")
    s.until(lambda: float(s.get(BAR, "drop_t") or 1) < 0.01, "the drop to close")

    # A full-screen window hides the whole bar, its sheets with it.
    s.click(*spot)
    s.until(lambda: focus() == other, f"{other} focused")
    s.wm_action("toggle-fullscreen")
    s.until(lambda: (s.bar_layer() or {}).get("hidden") is True, "a full-screen window to hide the bar")
    check(True, "a full-screen window still hides the bar (the whole surface)")
    # The display cannot drop out of a hidden bar: it is the pill there.
    s.msg("osd", "caps", "on")
    s.until(lambda: s.layer("victi-osd") is not None, "the on-screen display's pill over the full-screen window")
    check(s.get("victi-osd", "in_bar") == "false" and s.get(BAR, "osd.on") != "true",
          "over a full-screen window the on-screen display is the pill, not the bar's drop")
    s.say("victi-osd", "emit hide_now")
    s.until(lambda: s.layer("victi-osd") is None, "the pill gone")
    s.wm_action("toggle-fullscreen")
    s.until(lambda: (s.bar_layer() or {}).get("hidden") is False, "the bar back")


# ── the dock ──────────────────────────────────────────────────────────────
DOCK = "victi-dock-HEADLESS-1"
# victi-config's default `[dock] magnification` (the earlier design's): what the dock
# grows an icon to when nothing says otherwise.
DOCK_MAG = 1.4


def dock_items(s, scene=DOCK):
    """The dock's items as it tells them: (label, box) of each, left to right."""
    out = []

    def walk(nodes):
        for n in nodes:
            if n.get("role") == "button" and n.get("name", "").startswith("ihit"):
                out.append((n.get("label", ""), n["box"]))
            walk(n.get("children", []))

    for p in s.describe(scene):
        if p.get("name") != "menu":
            walk(p.get("nodes", []))
    return sorted(out, key=lambda i: i[1][0])


def dock_item(s, start, scene=DOCK):
    for label, box in dock_items(s, scene):
        if label.startswith(start):
            return label, box
    return None


def dock_origin(s, scene=DOCK):
    rect = s.layer(scene)["rect"]
    return rect[0], rect[1]


def dock_up(s, scene=DOCK):
    """The dock is up: its strip takes the pointer."""
    return s.zone(scene, label="Dock") is not None


def dock_click(s, start, button=BTN_LEFT, scene=DOCK):
    """A press on an item, at its place at rest: the pointer first goes
    away, so the dock is not magnified round another item; at an item's
    middle that item is the one magnified most, and it stays under the
    pointer."""
    s.pointer(SIZE[0] // 2, 300)
    time.sleep(0.4)
    _, box = dock_item(s, start, scene)
    s.click(*centre(box, dock_origin(s, scene)), button=button)


def windows_of(s, app):
    return [w for w in s.metator_state()["windows"] if w["app_id"] == app]


ROW_ROLES = ("item", "menu item", "menuitem", "check menu item")


def menu_part(p):
    """Which of the dock's menu popups a part of `describe` is: "menu", the
    Options submenu ("options", a popup inside it), or None."""
    name = p.get("name", "")
    if name == "menu":
        return "menu"
    if "options" in name:
        return "options"
    return None


def menu_rows(s, scene=DOCK, which=("menu", "options")):
    """The dock menu's rows (then the submenu's), top to bottom: (label, box
    in its popup)."""
    rows = []

    def walk(nodes):
        for n in nodes:
            if n.get("role") in ROW_ROLES:
                rows.append((n.get("label", ""), n["box"]))
            walk(n.get("children", []))

    parts = s.describe(scene)
    for part in which:
        for p in parts:
            if menu_part(p) == part:
                walk(p.get("nodes", []))
    return rows


def menu_zone(s, label, scene=DOCK):
    """A zone of the menu or its submenu by its label, with "_part" saying
    which popup it is in."""
    for p in s.describe(scene):
        part = menu_part(p)
        if part is None:
            continue

        def walk(nodes):
            for n in nodes:
                if n.get("label") == label and n.get("role") != "text":
                    return n
                found = walk(n.get("children", []))
                if found:
                    return found
            return None

        n = walk(p.get("nodes", []))
        if n is not None:
            n["_part"] = part
            return n
    return None


def menu_origin(s, scene=DOCK, part="menu"):
    """Where the menu's popup (or the submenu's) is on the screen: the dock's
    surface plus where the scene puts it (`menu_px`, `menu_py`; the
    submenu's `sub_ax`, `sub_ay` in the menu's popup), read from the scene."""
    ox, oy = dock_origin(s, scene)
    g = lambda n: float(s.get(scene, n))
    x, y = ox + g("menu_px"), oy + g("menu_py")
    if part == "options":
        x, y = x + g("sub_ax"), y + g("sub_ay")
    return x, y


def menu_click(s, label, scene=DOCK):
    z = menu_zone(s, label, scene)
    if z is None:
        raise Failure(f"no row '{label}' in the dock's menu: {[r for r, _ in menu_rows(s, scene)]}")
    s.click(*centre(z["box"], menu_origin(s, scene, z["_part"])))


def menu_hover(s, label, scene=DOCK):
    """The pointer on a row of the menu (Options: its submenu opens).
    Returns where it was put."""
    z = menu_zone(s, label, scene)
    if z is None:
        raise Failure(f"no row '{label}' in the dock's menu: {[r for r, _ in menu_rows(s, scene)]}")
    at = centre(z["box"], menu_origin(s, scene, z["_part"]))
    s.pointer(*at)
    return at


def dock_told(s, fact, value, what, scene=DOCK):
    """Waits for the dock's scene to say `value` for `fact` after a settings
    file changed; a timeout says what it says, what the supervisor runs and
    which copies of the dock's scene there are."""
    try:
        s.until(lambda: s.get(scene, fact) == value, what)
    except Failure as e:
        status = [l for l in s.msg("status").splitlines() if "dock" in l]
        copies = sorted(os.path.relpath(os.path.join(d, n), s.rt) for d, dirs, _ in os.walk(s.rt)
                        for n in dirs if n.startswith("scenes-dock"))
        raise Failure(f"{e}: {fact} is {s.get(scene, fact)!r}; status {status}; the dock's copies {copies}")


def hover_until(s, label, ok, what, scene=DOCK):
    """The pointer rests on a row of the menu until `ok` holds (Options: its
    submenu open). A timeout says where the row was when the pointer came,
    where it is now and what the scene made of it."""
    at = menu_hover(s, label, scene)
    try:
        s.until(ok, what)
    except Failure as e:
        z = menu_zone(s, label, scene)
        now = centre(z["box"], menu_origin(s, scene, z["_part"])) if z else None
        facts = {n: s.get(scene, n) for n in ("menu_open", "menu_hot", "opt_idx", "sub_kb", "sub_shown", "menu_px", "menu_py")}
        raise Failure(f"{e}: the pointer put at {at} on '{label}', the row now at {now}; limen's pointer "
                      f"{s.state().get('pointer')}; the dock's {facts}; rows {menu_rows(s, scene)}")


def open_menu(s, start, scene=DOCK):
    dock_click(s, start, BTN_RIGHT, scene)
    s.until(lambda: s.get(scene, "menu_open") == "true" and any(r == "Options" for r, _ in menu_rows(s, scene, ("menu",))),
            f"the menu of {start}")
    s.until(lambda: s.get(scene, "dock.menu_wins") != "" , "the menu's window list")
    time.sleep(0.4)


def marks(s, path, label, scene=DOCK):
    """The marks drawn under an item, as the widths of the runs along their
    row brighter than the glass around them (a mark is the text colour or
    the accent's gradient): the earlier design's one mark for a running program, a fifth
    of an icon wide, 0.4 of one for the focused program; none for one not
    running. The row is the middle of what lies below the icon, inside its
    zone: the padding and the mark's row, 6 px over the strip's bottom at
    44 px."""
    _, box = dock_item(s, label, scene)
    ox, oy = dock_origin(s, scene)
    x0, y0, w, h = box
    y = oy + y0 + h - 6
    from PIL import Image
    with Image.open(path) as im:
        im = im.convert("RGB")
        best = []
        for dy in (-1, 0, 1):
            runs, inside = [], 0
            row = [max(im.getpixel((x, int(y + dy)))) for x in range(int(ox + x0), int(ox + x0 + w))]
            # Brighter than the strip's glass there (which, over the light
            # part of the wallpaper, is itself fairly bright).
            base = sorted(row)[len(row) // 2]
            for v in row:
                if v > base + 30:
                    inside += 1
                    if inside == 2:
                        runs.append(2)
                    elif inside > 2:
                        runs[-1] = inside
                else:
                    inside = 0
            if sum(runs) > sum(best):
                best = runs
        return best


def pinned_of(s):
    """[dock] pinned as shell.toml has it now."""
    import tomllib
    with open(os.path.join(s.config, "shell.toml"), "rb") as f:
        return tomllib.load(f).get("dock", {}).get("pinned", [])


def dock_labels(s, scene=DOCK):
    return [l.split(",")[0] for l, _ in dock_items(s, scene)]


def dock_carry(s, start, to, during=None, scene=DOCK, steps=14, settle=True):
    """Presses an item at its place at rest and carries it, in steps, to the
    point `to` (screen coordinates, or a function of the item's centre);
    `during(centre)` runs with the button still down; then lets go."""
    s.pointer(SIZE[0] // 2, 300)
    time.sleep(0.4)
    _, box = dock_item(s, start, scene)
    x0, y0 = centre(box, dock_origin(s, scene))
    x1, y1 = to(x0, y0) if callable(to) else to
    s.pointer(x0, y0)
    time.sleep(0.2)
    s.debug(f"button {BTN_LEFT} press")
    time.sleep(0.1)
    for i in range(1, steps + 1):
        s.pointer(x0 + (x1 - x0) * i / steps, y0 + (y1 - y0) * i / steps)
        time.sleep(0.03)
    time.sleep(0.3)
    if during is not None:
        during((x0, y0))
    s.debug(f"button {BTN_LEFT} release")
    if settle:
        time.sleep(0.6)


def dock_carrying(s):
    """Carrying items along the dock: a kept program to another place (both
    outputs' docks follow), a click that stays a click, Escape and a drop far
    above sending it back, a running program kept by carrying it across the
    hairline, the launcher's button that does not move, Ctrl+arrows."""
    W, H = SIZE
    for w in s.metator_state()["windows"]:
        s.wm_action("close-window", w["id"])
    s.until(lambda: not s.metator_state()["windows"], "no windows")
    three = SHELL_TOML + '[dock]\npinned = ["victi-dock-a", "victi-dock-b", "victi-dock-c"]\nhide = "never"\n'
    s.write_config("shell.toml", three)
    s.until(lambda: dock_labels(s) == ["Applications", "Dock A", "Dock B", "Dock C"], "three kept programs")
    before = {o["name"] for o in s.state()["outputs"]}
    s.debug("output-add 1920x1080+1280+0")
    s.until(lambda: len(s.state()["outputs"]) == 2, "a second output")
    second = next(o["name"] for o in s.state()["outputs"] if o["name"] not in before)
    dock2 = f"victi-dock-{second}"
    s.until(lambda: dock_labels(s, dock2) == ["Applications", "Dock A", "Dock B", "Dock C"], "the second dock's items", timeout=60)
    shots = []

    # A kept program carried past the next one's middle: the other makes room
    # while it is carried; let go, the order is saved and both docks show it.
    slot = dock_item(s, "Dock B")[1][0] - dock_item(s, "Dock A")[1][0]
    b_rest = dock_item(s, "Dock B")[1][0]
    seen = {}

    def lifted(c):
        seen["lifted"] = s.get(DOCK, "lifted")
        seen["b"] = dock_item(s, "Dock B")[1][0]
        seen["mag"] = [round(b[2], 1) for _, b in dock_items(s)]
        shots.append(s.shot("dock-10-carried"))

    dock_carry(s, "Dock A", lambda x, y: (x + slot * 1.3, y - 10), lifted)
    check(seen["lifted"] == "true", f"pressed and moved, a kept program is carried ({seen['lifted']})")
    check(abs(seen["b"] - (b_rest - slot)) <= 2, f"…Dock B made room, one place to the left ({seen['b']} from {b_rest})")
    size = dock_item(s, "Applications")[1][2]
    check(all(abs(w - size) <= 1 for w in seen["mag"]), f"…nothing magnified while it is carried ({seen['mag']})")
    s.until(lambda: pinned_of(s) == ["victi-dock-b", "victi-dock-a", "victi-dock-c"], "the new order in shell.toml")
    s.until(lambda: dock_labels(s) == ["Applications", "Dock B", "Dock A", "Dock C"], "the new order in the dock")
    s.until(lambda: dock_labels(s, dock2) == ["Applications", "Dock B", "Dock A", "Dock C"], "…and in the other output's dock")
    check(s.get(DOCK, "lifted") == "false" and s.get(DOCK, "landing") == "false", "…and it has landed")
    check("hide = \"never\"" in open(os.path.join(s.config, "shell.toml")).read(), "…the rest of shell.toml kept")
    s.until(lambda: "Dock A moved to place 2 of 3" in json.dumps(s.describe(DOCK)), "the move told to assistive technology")
    check(True, "a kept program carried past another: [dock] pinned changed, both outputs' docks follow")
    # Carried back to the front, over the launcher's button: it stops after it.
    dock_carry(s, "Dock A", lambda x, y: (x - slot * 3, y))
    s.until(lambda: pinned_of(s) == ["victi-dock-a", "victi-dock-b", "victi-dock-c"], "Dock A first again")
    s.until(lambda: dock_labels(s) == ["Applications", "Dock A", "Dock B", "Dock C"], "…in the dock")
    check(True, "carried over the launcher's button, it goes first among the kept, never before the button")

    # A press held without moving (or moving less than the threshold) is a click.
    _, box = dock_item(s, "Dock C")
    x, y = centre(box, dock_origin(s))
    s.pointer(W // 2, 300)
    time.sleep(0.4)
    s.pointer(x, y)
    time.sleep(0.2)
    s.debug(f"button {BTN_LEFT} press")
    time.sleep(0.5)
    s.pointer(x + 3, y + 2)
    time.sleep(0.3)
    check(s.get(DOCK, "lifted") == "false", "3 px is not a carry")
    s.debug(f"button {BTN_LEFT} release")
    s.until(lambda: len(windows_of(s, "victi-dock-c")) == 1, "Dock C started by a held press")
    s.until(lambda: "running" in dock_item(s, "Dock C")[0], "Dock C running")
    dock_click(s, "Dock A")
    s.until(lambda: len(windows_of(s, "victi-dock-a")) == 1, "Dock A started by a click")
    dock_click(s, "Dock C")
    s.until(lambda: (s.metator_state()["focus"] or {}).get("app_id") == "victi-dock-c", "Dock C focused by a click")
    check(pinned_of(s) == ["victi-dock-a", "victi-dock-b", "victi-dock-c"], "clicks move nothing")
    check(True, "a press held without moving still starts or focuses on release")

    # Escape while carrying: back to its place, nothing saved.
    def escape(c):
        seen["lifted"] = s.get(DOCK, "lifted")
        s.keyboard_on(DOCK, "the dock to have the keyboard while carrying")
        s.key("Escape")
        s.until(lambda: s.get(DOCK, "lifted") == "false", "Escape to put it down")

    dock_carry(s, "Dock A", lambda x, y: (x + slot * 2.3, y), escape)
    check(seen["lifted"] == "true", "carried")
    time.sleep(1.0)
    check(pinned_of(s) == ["victi-dock-a", "victi-dock-b", "victi-dock-c"], f"Escape: nothing saved ({pinned_of(s)})")
    check(dock_labels(s) == ["Applications", "Dock A", "Dock B", "Dock C"], f"…and the dock as it was ({dock_labels(s)})")
    check(s.get(DOCK, "landing") == "false", "…back at its place")
    check(not windows_of(s, "victi-dock-b") and (s.metator_state()["focus"] or {}).get("app_id") == "victi-dock-c",
          "…and the release after it is not a click")
    # Let go well above the dock: back to its place too (it is not removed).
    def far(c):
        seen["out"] = s.get(DOCK, "drag_out")
        shots.append(s.shot("dock-11-carried-far-above"))

    dock_carry(s, "Dock B", lambda x, y: (x + slot * 0.6, y - size * 2.6), far)
    check(seen["out"] == "true", f"far above the strip ({seen['out']})")
    time.sleep(1.0)
    check(pinned_of(s) == ["victi-dock-a", "victi-dock-b", "victi-dock-c"], f"let go far above: nothing changes, nothing removed ({pinned_of(s)})")
    check(dock_labels(s) == ["Applications", "Dock A", "Dock B", "Dock C"], "…in the dock either")
    check(True, "Escape, or letting go far above the dock, sends it back")

    # A running program not kept, carried across the hairline: kept there.
    s.write_config("shell.toml", SHELL_TOML + '[dock]\npinned = ["victi-dock-a", "victi-dock-c"]\nhide = "never"\n')
    s.until(lambda: dock_labels(s) == ["Applications", "Dock A", "Dock C"], "two kept")
    s.window("victi-dock-b", "8f5f2f")
    s.until(lambda: dock_labels(s) == ["Applications", "Dock A", "Dock C", "Dock B"], "Dock B running, after the hairline")
    time.sleep(0.5)  # the hairline unfolds (200 ms), the strip widening as it does
    c_box = dock_item(s, "Dock C")[1]
    b_box = dock_item(s, "Dock B")[1]
    # Among the running ones it does nothing.
    dock_carry(s, "Dock B", lambda x, y: (x + slot * 0.8, y))
    time.sleep(0.5)
    check(pinned_of(s) == ["victi-dock-a", "victi-dock-c"], "carried along the running ones, it is not kept")
    def across(c):
        seen["lifted"] = s.get(DOCK, "lifted")
        shots.append(s.shot("dock-12-running-carried-into-kept"))

    to_x = dock_origin(s)[0] + c_box[0] + c_box[2] * 0.3
    dock_carry(s, "Dock B", lambda x, y: (to_x, y), across)
    check(seen["lifted"] == "true", "a running program not kept is carried")
    s.until(lambda: pinned_of(s) == ["victi-dock-a", "victi-dock-b", "victi-dock-c"], "Dock B kept between A and C")
    s.until(lambda: dock_labels(s) == ["Applications", "Dock A", "Dock B", "Dock C"], "…in the dock, no hairline left")
    check("running" in dock_item(s, "Dock B")[0], "…still running")
    s.until(lambda: dock_labels(s, dock2) == ["Applications", "Dock A", "Dock B", "Dock C"], "…and in the other output's dock")
    check(True, "a running program carried into the kept ones is kept at that place")

    # The launcher's button does not move, and carried it is not a click.
    seen.clear()

    def launcher(c):
        seen["lifted"] = s.get(DOCK, "lifted")

    dock_carry(s, "Applications", lambda x, y: (x + slot * 2.5, y), launcher)
    check(seen["lifted"] == "false", "the launcher's button is not carried")
    time.sleep(0.6)
    check(dock_labels(s)[0] == "Applications" and pinned_of(s) == ["victi-dock-a", "victi-dock-b", "victi-dock-c"],
          "…it stays first, nothing changes")
    check(s.layer("victi-launcher") is None, "…and pressed and moved, it does not open the launcher")
    check(True, "the launcher's button cannot be moved")

    # The keyboard: Ctrl+Right moves the item with the ring, which follows it.
    s.msg("dock", "focus")
    s.until(lambda: s.get(DOCK, "kb") == "true", "the dock to take the keyboard")
    s.keyboard_on(DOCK, "the dock to have the keyboard")
    s.key("Right")
    s.until(lambda: s.get(DOCK, "kb_pos") == "1", "the ring on Dock A")
    s.chord("LeftCtrl", "Right")
    s.until(lambda: pinned_of(s) == ["victi-dock-b", "victi-dock-a", "victi-dock-c"], "Ctrl+Right moves Dock A one place")
    s.until(lambda: dock_labels(s) == ["Applications", "Dock B", "Dock A", "Dock C"], "…in the dock")
    s.until(lambda: s.get(DOCK, "kb_pos") == "2", "…and the ring follows it")
    s.chord("LeftCtrl", "Left")
    s.until(lambda: pinned_of(s) == ["victi-dock-a", "victi-dock-b", "victi-dock-c"], "Ctrl+Left back")
    s.key("Escape")
    s.until(lambda: s.get(DOCK, "kb") == "false", "Escape to give the keyboard back")
    check(True, "Ctrl+Left and Ctrl+Right move a kept program")

    extra = os.environ.get("VICTI_E2E_DRAG_SHOTS")
    if extra:
        os.makedirs(extra, exist_ok=True)
        for p in shots:
            shutil.copy(p, extra)
    s.debug(f"output-remove {second}")
    s.until(lambda: s.layer(dock2) is None, "the second dock gone with its output")


def overview_key(s, key):
    """A key for metator's overview, which takes the keyboard once its scene
    has started: pressed again until the overview has gone (at most 4 times)."""
    for _ in range(4):
        time.sleep(0.5)
        s.key(key)
        try:
            s.until(lambda: not s.metator_state()["overlays"]["overview"]["open"], f"{key} to leave the overview", timeout=3)
            return
        except Failure:
            pass
    raise Failure(f"{key} did not leave metator's overview")


def dock_with_metator(s):
    """What the dock does with metator's overview, switcher and focus: a press
    going round a program's windows in the order they were used, Show All
    Windows as metator's overview of exactly that program's windows (Return
    goes to one), the dock away while the switcher or the overview is open,
    a press bringing a window up from under another one fullscreen, and the
    hairline unfolding when the first program is kept beside running ones."""
    W, H = SIZE
    for w in s.metator_state()["windows"]:
        s.wm_action("close-window", w["id"])
    s.until(lambda: not s.metator_state()["windows"], "no windows")
    s.wm_action("focus-workspace", "1")
    s.write_config("shell.toml", SHELL_TOML + '[dock]\npinned = ["victi-dock-a", "victi-dock-b"]\nhide = "never"\n')
    s.until(lambda: dock_labels(s) == ["Applications", "Dock A", "Dock B"], "Dock A and Dock B kept")
    focus = lambda: (s.metator_state()["focus"] or {}).get("window")
    for n in (1, 2, 3):
        s.spawn(f"stub-dock-a-{n}", [s.stub, "--window", "victi-dock-a=2f5f8f"])
        s.until(lambda: len(windows_of(s, "victi-dock-a")) == n, f"window {n} of Dock A")
    s.window("victi-dock-b", "8f5f2f")
    s.until(lambda: "running, 3 windows" in dock_item(s, "Dock A")[0], "three windows of Dock A in the dock")
    a = [w["id"] for w in windows_of(s, "victi-dock-a")]
    b = windows_of(s, "victi-dock-b")[0]["id"]

    # Used in the order a[1], a[0], a[2], then Dock B: a press goes to a[2],
    # then round them all in that order.
    for w in (a[1], a[0], a[2], b):
        s.wm_action("focus-window", w)
        s.until(lambda: focus() == w, f"{w} focused")
    order = []
    for _ in range(4):
        before = focus()
        dock_click(s, "Dock A")
        s.until(lambda: focus() != before and focus() in a, "the next window of Dock A")
        order.append(focus())
    check(order == [a[2], a[0], a[1], a[2]],
          f"a press goes to the window used last, then round them in the order they were used ({order}, used {a[1]} {a[0]} {a[2]})")

    # Show All Windows: metator's overview of Dock A's three windows (not
    # Dock B's), named after it, on this output; the dock away meanwhile.
    s.wm_action("focus-window", b)
    s.until(lambda: focus() == b, "Dock B focused")
    shell_log = os.path.join(s.out, "shell.log")
    said = len(open(shell_log).read())
    open_menu(s, "Dock A")
    menu_click(s, "Show All Windows")
    s.until(lambda: s.metator_state()["overlays"]["overview"]["open"], "the overview")
    ov = s.metator_state()["overlays"]["overview"]
    check(ov["apps"] == ["victi-dock-a"] and ov["name"] == "Dock A" and ov["output"] == "HEADLESS-1",
          f"Show All Windows opens metator's overview of Dock A on this output ({ov})")
    s.until(lambda: "the overview of victi-dock-a: 3 windows" in open(shell_log).read()[said:],
            "metator to say it shows three windows")
    check(True, "…with exactly its three windows (Dock B's is not in it)")
    s.until(lambda: s.get(DOCK, "dock.overlay") == "true", "the dock told of the overview")
    s.until(lambda: not dock_up(s), "the dock away under the overview")
    s.settle()
    s.shot("dock-13-show-all-windows")
    overview_key(s, "Return")
    s.until(lambda: focus() in a, "…on one of Dock A's windows")
    s.until(lambda: dock_up(s), "the dock back")
    check(True, "Return in the overview goes to one of the program's windows, and the dock comes back")
    # One window: no Show All Windows (its window's row is there).
    open_menu(s, "Dock B")
    rows = [r for r, _ in menu_rows(s)]
    check("Show All Windows" not in rows and len([r for r in rows if r not in ("Options", "Quit")]) == 1,
          f"one window: its row, no Show All Windows ({rows})")
    s.click(W // 2, 200)
    s.until(lambda: s.get(DOCK, "menu_open") == "false", "the menu closed by a press outside")

    # The switcher (Alt+Tab, Alt held): the dock goes, and comes back after.
    s.pointer(W // 2, 300)
    s.debug(f"key {KEYS['LeftAlt']} press")
    s.debug(f"key {KEYS['Tab']} press")
    s.debug(f"key {KEYS['Tab']} release")
    try:
        s.until(lambda: s.metator_state()["overlays"]["switcher"]["open"], "the switcher open")
        s.until(lambda: not dock_up(s), "the dock away while the switcher is open")
        s.shot("dock-14-switcher")
    finally:
        s.debug(f"key {KEYS['LeftAlt']} release")
    s.until(lambda: not s.metator_state()["overlays"]["switcher"]["open"], "the switcher closed")
    s.until(lambda: dock_up(s), "the dock back after the switcher")
    check(True, "the dock goes while metator's switcher is open on its output, and comes back")

    # A window under another one fullscreen: a press on its program shows it.
    # metator (0.2.4) keeps the fullscreen window fullscreen in its own place
    # (its column, the strip's whole width) below the others while focus is
    # elsewhere, and it covers the output again when focused; it leaves
    # fullscreen only for a window of its own column, or when it is a free
    # one (metator/docs/ipc.md, "The dock's actions"). Dock A's windows are
    # columns of their own.
    s.wm_action("focus-window", b)
    s.until(lambda: focus() == b, "Dock B focused")
    s.wm_action("toggle-fullscreen")
    s.until(lambda: windows_of(s, "victi-dock-b")[0]["fullscreen"], "Dock B fullscreen")
    s.until(lambda: not dock_up(s), "the dock away under it")
    s.until(lambda: s.get(DOCK, "dock.fullscreen") == "true", "the dock told a fullscreen window covers its output")
    s.wm_action("focus-workspace", "2")
    s.until(lambda: dock_up(s), "the dock up on an empty workspace")
    dock_click(s, "Dock A")
    s.until(lambda: focus() in a, "Dock A focused from the dock")
    st = s.metator_state()
    fb = [w for w in st["windows"] if w["id"] == b][0]
    fa = [w for w in st["windows"] if w["id"] == focus()][0]
    check(fb["fullscreen"] and fb["workspace"] == 1,
          f"the fullscreen window of Dock B stays fullscreen, in its own place ({fb})")
    check(fa["visible"] and fa["workspace"] == 1, f"…and Dock A's window is shown, on its workspace ({fa})")
    out = [o for o in st["outputs"] if o["name"] == "HEADLESS-1"][0]
    check(fb["rect"] != out["rect"], f"…Dock B's window no longer covers the output ({fb['rect']}, the output {out['rect']})")

    def lw(ident):
        return [w for w in s.windows() if w.get("identifier") == ident][0]
    s.until(lambda: lw(fa["id"])["focused"] and lw(fa["id"])["stack"] > lw(b)["stack"],
            "Dock A's window focused and above the fullscreen one in limen's order")
    check(True, "…Dock A's window has the keyboard and is above Dock B's in limen's order")
    s.until(lambda: s.get(DOCK, "dock.fullscreen") == "false",
            "the dock told no fullscreen window covers its output any more")
    s.until(lambda: dock_up(s), "the dock back (hide = never) while nothing covers the output")
    check(True, "the dock comes back: a fullscreen window that focus left covers nothing")
    s.settle()
    path = s.shot("dock-15-over-fullscreen")
    ar = fa["content"]
    px = s.pixel(path, ar[0] + ar[2] / 2, ar[1] + ar[3] / 2)
    check(abs(px[0] - 0x2f) + abs(px[1] - 0x5f) + abs(px[2] - 0x8f) < 40,
          f"…on screen: its colour where it is ({px})")
    check(True, "a press on a program whose window is under another fullscreen one shows it")

    # Back to Dock B: it covers the output again, still fullscreen, and the
    # dock goes away again.
    dock_click(s, "Dock B")
    s.until(lambda: focus() == b, "Dock B focused from the dock")
    s.until(lambda: windows_of(s, "victi-dock-b")[0]["rect"] == out["rect"], "Dock B's window over the whole output again")
    check(windows_of(s, "victi-dock-b")[0]["fullscreen"], "a press on Dock B brings its fullscreen window back over the output")
    s.until(lambda: not dock_up(s), "the dock away under it again")
    check(True, "…and the dock goes away under it again")

    # The first program kept while another runs: the hairline unfolds.
    for w in s.metator_state()["windows"]:
        s.wm_action("close-window", w["id"])
    s.until(lambda: not s.metator_state()["windows"], "no windows")
    s.write_config("shell.toml", SHELL_TOML + '[dock]\npinned = []\nhide = "never"\n')
    s.window("victi-dock-a", "2f5f8f")
    s.window("victi-dock-b", "8f5f2f")
    s.until(lambda: dock_labels(s) == ["Applications", "Dock A", "Dock B"], "two running, none kept, no hairline")
    s.pointer(W // 2, 300)
    time.sleep(0.5)
    s.msg("dock", "pin", "victi-dock-a")
    seen = []
    end = time.time() + 1.5
    while time.time() < end:
        try:
            seen.append(float(s.get(DOCK, "sep_vis")))
        except ValueError:
            pass
    s.until(lambda: dock_labels(s) == ["Applications", "Dock A", "Dock B"] and pinned_of(s) == ["victi-dock-a"], "Dock A kept")
    check(any(0.02 < v < 0.98 for v in seen) and seen and seen[-1] > 0.99,
          f"the hairline unfolds instead of appearing at once ({[round(v, 2) for v in seen]})")


def atspi_on(s):
    """AT-SPI's bus launcher on the session's bus and assistive technologies
    turned on, as a screen reader would (scaena then tells its scenes); None
    without at-spi-bus-launcher or python3 with Atspi."""
    launcher = next((p for p in ("/usr/lib/at-spi-bus-launcher", "/usr/libexec/at-spi-bus-launcher") if os.path.exists(p)), None)
    has_gi = subprocess.run([sys.executable, "-I", "-c", "import gi; gi.require_version('Atspi', '2.0')"],
                            capture_output=True).returncode == 0
    if launcher is None or not has_gi:
        return None
    proc = s.spawn("at-spi-bus-launcher", [launcher, "--launch-immediately"])
    bus = s.env["DBUS_SESSION_BUS_ADDRESS"]
    gdbus = lambda *a: subprocess.run(["gdbus", "call", "--address", bus, *a], capture_output=True, text=True, timeout=10).stdout
    s.until(lambda: "true" in gdbus("--dest", "org.freedesktop.DBus", "--object-path", "/org/freedesktop/DBus",
                                    "--method", "org.freedesktop.DBus.NameHasOwner", "org.a11y.Bus"), "AT-SPI's bus")

    def enable(on):
        gdbus("--dest", "org.a11y.Bus", "--object-path", "/org/a11y/bus", "--method", "org.freedesktop.DBus.Properties.Set",
              "org.a11y.Status", "IsEnabled", f"<{'true' if on else 'false'}>")

    enable(True)
    return proc, enable


def atspi_off(s, on):
    """Assistive technologies off again and AT-SPI's bus gone (its daemon and
    registry with it, so nothing of them is left at the end)."""
    proc, enable = on
    enable(False)
    proc.terminate()
    proc.wait(5)
    def cmdline(pid):
        try:
            with open(f"/proc/{pid}/cmdline", "rb") as f:
                return f.read()
        except OSError:
            return b""

    mine = lambda: [pid for pid, comm in s.leftovers() if comm.startswith("at-spi") or b"accessibility" in cmdline(pid)]
    for pid in mine():
        try:
            os.kill(pid, signal.SIGTERM)
        except OSError:
            pass
    s.until(lambda: not mine(), "AT-SPI's bus to go")


def atspi_menu(s, name):
    """The menu of that name as AT-SPI tells it: (depth, role, name, states) lines."""
    env = dict(s.env, GIO_USE_VFS="local", GVFS_DISABLE_FUSE="1")
    env.pop("AT_SPI_BUS_ADDRESS", None)
    r = subprocess.run([sys.executable, "-I", os.path.join(HERE, "dock_atspi.py"), "menu", name], env=env,
                       capture_output=True, text=True, timeout=30)
    return [json.loads(l) for l in r.stdout.splitlines() if l.startswith("{")]


def dock_two_app_ids(s):
    """A program whose windows say two app ids (one its desktop id, the
    other its entry's StartupWMClass in another case) is one item of the
    dock, running or kept, with the windows of both, and its presses go
    round the windows of both."""
    for w in s.metator_state()["windows"]:
        s.wm_action("close-window", w["id"])
    s.until(lambda: not s.metator_state()["windows"], "no windows")
    s.write_config("shell.toml", SHELL_TOML + '[dock]\npinned = []\nhide = "never"\n')
    s.until(lambda: dock_labels(s) == ["Applications"], "nothing kept, nothing running")
    s.spawn("stub-tool-launcher", [s.stub, "--window", "victi-dock-tool=6f4f8f"])
    s.until(lambda: len(windows_of(s, "victi-dock-tool")) == 1, "the window with the desktop id")
    s.spawn("stub-tool-main", [s.stub, "--window", "Victi-Tool-Main=4f6f8f"])
    s.until(lambda: len(windows_of(s, "Victi-Tool-Main")) == 1, "the window with the class")
    s.until(lambda: dock_labels(s) == ["Applications", "Dock Tool"] and "running, 2 windows" in dock_item(s, "Dock Tool")[0],
            "one item with the windows of both app ids")
    check(True, f"two app ids of one desktop entry are one running item ({dock_items(s)})")
    # A press goes round the windows of both.
    ids = {windows_of(s, a)[0]["id"] for a in ("victi-dock-tool", "Victi-Tool-Main")}
    first = s.metator_state()["focus"]["window"]
    dock_click(s, "Dock Tool")
    s.until(lambda: (s.metator_state()["focus"] or {}).get("window") in ids - {first}, "a press to the other app id's window")
    dock_click(s, "Dock Tool")
    s.until(lambda: (s.metator_state()["focus"] or {}).get("window") == first, "a second press back to the first")
    check(True, "presses on the item go round the windows of both app ids")
    # Kept by its desktop id: still one item, after the hairline nothing.
    s.write_config("shell.toml", SHELL_TOML + '[dock]\npinned = ["victi-dock-tool"]\nhide = "never"\n')
    s.until(lambda: dock_labels(s) == ["Applications", "Dock Tool"] and "running, 2 windows" in dock_item(s, "Dock Tool")[0]
            and "pinned" in dock_item(s, "Dock Tool")[0], "the kept item with the windows of both")
    check(True, "kept, the program is still one item with both app ids' windows")
    for w in s.metator_state()["windows"]:
        s.wm_action("close-window", w["id"])
    s.until(lambda: not s.metator_state()["windows"], "no windows")


def dock_menus(s):
    """The menu and its Options submenu (a popup of its own inside the
    menu's): to the right beside Options, to the left near the monitor's
    edge; hover intent (crossing a row on the way in keeps it, resting on
    another row closes it); the keys from the dock's keyboard and on a menu
    opened with the pointer; a press outside closing both; told to AT-SPI as
    a menu with menu items, a check item, separators and Options expandable,
    its submenu under it while open. Then the magnification under a pointer
    held still at the bottom edge as the dock slides in."""
    W, H = SIZE
    for w in s.metator_state()["windows"]:
        s.wm_action("close-window", w["id"])
    s.until(lambda: not s.metator_state()["windows"], "no windows")
    s.write_config("shell.toml", SHELL_TOML + '[dock]\npinned = ["victi-dock-a", "victi-dock-b"]\nhide = "never"\n')
    for n in (1, 2):
        s.spawn(f"stub-menu-a-{n}", [s.stub, "--window", "victi-dock-a=2f5f8f"])
        s.until(lambda: len(windows_of(s, "victi-dock-a")) == n, f"window {n} of Dock A")
    s.until(lambda: dock_labels(s) == ["Applications", "Dock A", "Dock B"] and "running, 2 windows" in dock_item(s, "Dock A")[0],
            "Dock A running with two windows")
    shown = lambda: s.get(DOCK, "sub_shown") == "true"
    is_open = lambda: s.get(DOCK, "menu_open") == "true"

    # The submenu, a popup of its own, to the right beside Options.
    open_menu(s, "Dock A")
    check(s.state()["keyboard"].get("popup") is True,
          "the menu holds its popup grab (the keys) after its window rows came: it was not made again")
    hover_until(s, "Options", shown, "the submenu on a rest on Options")
    s.until(lambda: menu_zone(s, "Open at Login") is not None, "its rows")
    check(menu_zone(s, "Open at Login")["_part"] == "options", "the submenu is a popup of its own")
    mo, so = menu_origin(s), menu_origin(s, part="options")
    opt, rm = menu_zone(s, "Options"), menu_zone(s, "Remove from Dock")
    main = s.zone(DOCK, label="Menu of Dock A", part="menu")
    check(so[0] + rm["box"][0] > mo[0] + main["box"][0] + main["box"][2], f"…to the right of the menu ({so}, {mo})")
    check(abs((so[1] + rm["box"][1]) - (mo[1] + opt["box"][1])) <= 2, "…its first row beside Options")
    s.settle()
    s.shot("dock-16-submenu")
    # Hover intent: crossing Show All Windows on the way in keeps it open.
    sa = menu_zone(s, "Show All Windows")
    # (Well under the 150 ms rest: under load a motion can take a while to
    # come through limen's debug socket and the scene's frame.)
    login = menu_zone(s, "Open at Login")
    s.pointer(*centre([sa["box"][0] + sa["box"][2] * 0.8, sa["box"][1], 4, sa["box"][3]], mo))
    s.pointer(*centre(login["box"], so))
    time.sleep(0.5)
    check(shown(), "crossing another row on the way into the submenu keeps it open")
    # Resting on another row closes it.
    s.pointer(*centre(sa["box"], mo))
    s.until(lambda: not shown(), "a rest on another row to close the submenu")
    check(is_open(), "…and the menu stays")
    # The keys on a menu opened with the pointer: Escape closes the submenu,
    # then the menu.
    hover_until(s, "Options", shown, "the submenu again")
    s.key("Escape")
    try:
        s.until(lambda: not shown(), "Escape to close the submenu", timeout=5)
    except Failure:
        st = s.state()
        raise Failure(f"Escape did not close the submenu: limen's keyboard {st['keyboard']}, "
                      f"layers {[(l['namespace'], l.get('focused')) for l in st['layers'] if l.get('mapped')]}, "
                      f"focus {s.metator_state()['focus']}")
    check(is_open(), "…the menu still open")
    s.key("Escape")
    s.until(lambda: not is_open(), "Escape again to close the menu")
    check(True, "Escape closes the submenu, then the menu (opened with the pointer)")
    # A press outside closes both.
    open_menu(s, "Dock A")
    hover_until(s, "Options", shown, "the submenu")
    s.click(W // 2, 200)
    s.until(lambda: not is_open() and not shown(), "a press outside to close the menu and its submenu")
    check(True, "a press outside closes the menu and its submenu")

    # From the dock's keyboard: Up opens the menu, Down to Options, Right
    # into the submenu, Left out, Escape out of each.
    s.pointer(W // 2, 300)
    s.msg("dock", "focus")
    s.until(lambda: s.get(DOCK, "kb") == "true", "the dock to take the keyboard")
    s.keyboard_on(DOCK, "the dock to have the keyboard")
    s.key("Right")
    s.until(lambda: s.get(DOCK, "kb_pos") == "1", "the ring on Dock A")
    s.key("Up")
    s.until(is_open, "Up to open its menu")
    s.until(lambda: s.get(DOCK, "opt_idx") not in ("", "-1"), "the menu's rows")
    for _ in range(12):
        if s.get(DOCK, "menu_sel") == s.get(DOCK, "opt_idx"):
            break
        s.key("Down")
        time.sleep(0.1)
    check(s.get(DOCK, "menu_sel") == s.get(DOCK, "opt_idx"), "Down to Options")
    s.key("Right")
    s.until(lambda: shown() and s.get(DOCK, "sub_kb") == "true", "Right into the submenu")
    s.key("Left")
    s.until(lambda: not shown(), "Left out of it")
    check(is_open(), "…the menu still open")
    s.key("Right")
    s.until(shown, "Right again")
    s.key("Escape")
    s.until(lambda: not shown() and is_open(), "Escape out of the submenu")
    s.key("Escape")
    s.until(lambda: not is_open(), "Escape out of the menu")
    s.key("Escape")
    s.until(lambda: s.get(DOCK, "kb") == "false", "Escape to give the keyboard back")
    check(True, "the menu and its submenu from the keyboard: Up, Down, Right, Left, Escape")

    # Near the monitor's right edge the submenu goes to the left.
    before = {o["name"] for o in s.state()["outputs"]}
    s.debug("output-add 640x720+1280+0")
    s.until(lambda: len(s.state()["outputs"]) == 2, "a narrow second output")
    second = next(o["name"] for o in s.state()["outputs"] if o["name"] not in before)
    dock2 = f"victi-dock-{second}"
    s.until(lambda: dock_labels(s, dock2)[:2] == ["Applications", "Dock A"], "its dock", timeout=60)
    open_menu(s, "Dock A", dock2)
    hover_until(s, "Options", lambda: s.get(dock2, "sub_shown") == "true", "the submenu there", dock2)
    mo2, so2 = menu_origin(s, dock2), menu_origin(s, dock2, "options")
    rm2 = menu_zone(s, "Remove from Dock", dock2)
    main2 = s.zone(dock2, label="Menu of Dock A", part="menu")
    check(so2[0] + rm2["box"][0] + rm2["box"][2] < mo2[0] + main2["box"][0],
          f"near the right edge the submenu opens to the left of the menu ({so2}, {mo2})")
    s.debug(f"screenshot {os.path.join(s.out, 'dock-17-submenu-left.png')} {second}")
    # There the keys go the way it opens: Left into it, Right out (from
    # Options, where Down brings the keys).
    s.key("Escape")
    s.until(lambda: s.get(dock2, "sub_shown") == "false" and s.get(dock2, "menu_open") == "true",
            "Escape to close the submenu there")
    s.until(lambda: s.get(dock2, "opt_idx") not in ("", "-1"), "the menu's rows there")
    for _ in range(12):
        if s.get(dock2, "menu_sel") == s.get(dock2, "opt_idx"):
            break
        s.key("Down")
        time.sleep(0.1)
    check(s.get(dock2, "menu_sel") == s.get(dock2, "opt_idx"), "Down to Options there")
    s.key("Right")
    time.sleep(0.4)
    check(s.get(dock2, "sub_shown") == "false", "…Right, away from where it opens, does not open it")
    s.key("Left")
    s.until(lambda: s.get(dock2, "sub_shown") == "true" and s.get(dock2, "sub_kb") == "true",
            "Left into the submenu that opens to the left")
    s.key("Right")
    s.until(lambda: s.get(dock2, "sub_shown") == "false" and s.get(dock2, "menu_open") == "true",
            "Right out of it")
    check(True, "a submenu that opens to the left is entered with Left and left with Right")
    s.click(1280 + 320, 100)
    s.until(lambda: s.get(dock2, "menu_open") == "false", "the menu there closed")
    s.debug(f"output-remove {second}")
    s.until(lambda: s.layer(dock2) is None, "the second dock gone with its output")

    # Told to assistive technology as a menu.
    on = atspi_on(s)
    if on is None:
        print("  --  no at-spi-bus-launcher or python3 with Atspi here: the menu's roles are not read", flush=True)
    else:
        try:
            open_menu(s, "Dock A")
            tree = []
            s.until(lambda: tree.extend(atspi_menu(s, "Menu of Dock A")) or tree, "the menu on AT-SPI", timeout=30)
            roles = {(n["role"], n["name"]) for n in tree}
            items = [n for n in tree if n["depth"] == 1 or n["role"] in ("menu item", "check menu item", "separator")]
            check(tree[0]["role"] == "menu", f"the dock's menu is a menu ({tree[0]})")
            check(("menu item", "Show All Windows") in roles and ("menu item", "Quit") in roles
                  and sum(1 for n in tree if n["role"] == "menu item" and n["name"].startswith("stub")) == 2,
                  f"…its rows menu items, a window's among them ({sorted(roles)})")
            check(any(n["role"] == "separator" for n in tree), "…its separators separators")
            opt = next(n for n in tree if n["name"] == "Options")
            check(opt["role"] == "menu item" and "expandable" in opt["states"] and "expanded" not in opt["states"],
                  f"…Options expandable, closed ({opt})")
            hover_until(s, "Options", shown, "the submenu")
            s.until(lambda: "expanded" in next(n for n in atspi_menu(s, "Menu of Dock A") if n["name"] == "Options")["states"],
                    "Options told expanded", timeout=30)
            # The submenu's own surface is told a moment after its row says
            # expanded: waited for, not read once.
            seen = {}

            def submenu_told():
                tree = seen["tree"] = atspi_menu(s, "Menu of Dock A")
                return (any(n["role"] == "menu" and n["name"] == "Options" for n in tree)
                        and any(n["name"] == "Open at Login" for n in tree)
                        and any(n["name"] == "Remove from Dock" for n in tree))
            try:
                s.until(submenu_told, "the submenu told", timeout=30)
            except Failure:
                pass
            tree = seen.get("tree", [])
            sub = [n for n in tree if n["role"] == "menu" and n["name"] == "Options"]
            login = next((n for n in tree if n["name"] == "Open at Login"), None)
            remove = next((n for n in tree if n["name"] == "Remove from Dock"), None)
            check(sub and login and remove, f"…the submenu a menu under it, with its rows ({tree})")
            check(login["role"] == "check menu item" and "checked" not in login["states"],
                  f"…Open at Login a check item, not checked ({login})")
            check(remove["role"] == "menu item", f"…Remove from Dock a menu item ({remove})")
            with open(os.path.join(s.out, "atspi-dock-menu.json"), "w") as f:
                json.dump(tree, f, indent=1)
            s.click(W // 2, 200)
            s.until(lambda: not is_open(), "the menu closed")
            check(True, "the menu is told to AT-SPI as a menu, Options expandable with its submenu under it")
        finally:
            atspi_off(s, on)

    # The magnification under a pointer held still at the bottom edge: the
    # dock slides in under it and grows there without the pointer moving,
    # and stays (it used to bounce in and out while nothing said the pointer
    # was over it).
    s.pointer(W // 2, 300)
    time.sleep(0.5)
    size = dock_item(s, "Applications")[1][2]
    _, box = dock_item(s, "Dock A")
    x = dock_origin(s)[0] + box[0] + box[2] / 2
    s.write_config("shell.toml", SHELL_TOML + '[dock]\npinned = ["victi-dock-a", "victi-dock-b"]\n')
    s.until(lambda: s.layer(DOCK)["exclusive_zone"] == 0, "no reserved strip")
    s.wm_action("focus-window", windows_of(s, "victi-dock-a")[0]["id"])
    s.wm_action("toggle-maximize")
    s.until(lambda: not dock_up(s), "the dock away under a maximized window")
    s.pointer(x, H - 1)
    s.until(lambda: dock_up(s), "the dock up under the still pointer")
    time.sleep(0.8)
    widths, ups = [], []
    for _ in range(10):
        widths.append(dock_item(s, "Dock A")[1][2])
        ups.append(dock_up(s) and s.get(DOCK, "over") == "true")
        time.sleep(0.2)
    check(all(ups), f"it stays up with the pointer held still on it ({ups})")
    check(all(abs(w - size * DOCK_MAG) <= 3 for w in widths), f"…Dock A magnified under it without a motion ({[round(w, 1) for w in widths]} of {size * DOCK_MAG:.1f})")
    s.shot("dock-18-magnified-still")
    s.pointer(W // 2, 300)
    s.until(lambda: not dock_up(s), "away again once the pointer left")
    check(True, "slid in under a still pointer, the dock magnifies there and stays")


def dock(s):
    """The dock: on each output, its items (launcher, kept, running), starting,
    focusing, its dots, its menu and submenu, Open at Login, Quit (polite, then
    SIGTERM once the windows have gone; never past a save prompt), hiding
    under windows and coming back at the edge, magnification, the keyboard."""
    W, H = SIZE
    # Nothing of the sections before: a plain dark wallpaper (the dots and
    # the icons are read off the picture) and no windows.
    for w in s.metator_state()["windows"]:
        s.wm_action("close-window", w["id"])
    s.until(lambda: not s.metator_state()["windows"], "no windows")
    s.write_config("shell.toml", SHELL_TOML)
    s.until(lambda: s.layer(DOCK) is not None, "the dock")
    layer = s.layer(DOCK)
    check(layer["exclusive_zone"] == 0 and layer.get("layer") in ("top", None), f"the dock is a top layer that reserves nothing ({layer.get('exclusive_zone')}, {layer.get('layer')})")
    s.until(lambda: dock_item(s, "Applications") is not None and dock_up(s), "the dock up on an empty desktop")
    check([l for l, _ in dock_items(s)] == ["Applications"], f"by default the launcher's button alone ({dock_items(s)})")
    rect = s.layer(DOCK)["rect"]
    check(rect[1] + rect[3] == H and rect[2] == W, f"anchored to the bottom edge, as wide as the output ({rect})")
    s.settle()
    s.shot("dock-01-empty-desktop")
    audit(s, DOCK, "the dock")
    s.msg("wallpaper", "color", "#202428")

    # The launcher's button opens the launcher on this output.
    dock_click(s, "Applications")
    s.until(lambda: s.on_output("victi-launcher") == "HEADLESS-1", "the launcher from the dock")
    s.msg("launcher", "close")
    s.until(lambda: s.layer("victi-launcher") is None, "the launcher closed")
    check(True, "the launcher's button opens the launcher")

    # Kept programs, shown always (`hide = "never"`: windows keep its strip).
    pinned = '["victi-dock-a", "victi-dock-b", "victi-dock-c", "victi-dock-app"]'
    never = SHELL_TOML + f"[dock]\npinned = {pinned}\nhide = \"never\"\n"
    s.write_config("shell.toml", never)
    s.until(lambda: [l.split(",")[0] for l, _ in dock_items(s)] == ["Applications", "Dock A", "Dock B", "Dock C", "Dock Tray App"],
            "the kept programs, in order")
    check(all("running" not in l for l, _ in dock_items(s)), "none of them running")
    s.until(lambda: s.layer(DOCK)["exclusive_zone"] > 0, "hide = never keeps the dock's strip")
    usable = s.metator_state()["outputs"][0]["usable_area"]
    check(usable[1] + usable[3] < H, f"windows keep out of the strip with hide = never ({usable})")

    # A kept program starts on a press; its dot.
    dock_click(s, "Dock A")
    s.until(lambda: len(windows_of(s, "victi-dock-a")) == 1, "Dock A started from the dock")
    check(windows_of(s, "victi-dock-a")[0]["output"] == "HEADLESS-1", "on this output")
    s.until(lambda: "running, 1 window" in dock_item(s, "Dock A")[0], "Dock A running")
    check(True, "a kept program starts on a press, and shows as running")
    # Middle press: another window (the entry's new-window action).
    for n in (2, 3):
        dock_click(s, "Dock A", BTN_MIDDLE)
        s.until(lambda: len(windows_of(s, "victi-dock-a")) == n, f"window {n} of Dock A")
        s.until(lambda: f"running, {n} windows" in dock_item(s, "Dock A")[0], f"{n} windows said")
    check(True, "a middle press opens another window")
    dock_click(s, "Dock B")
    s.until(lambda: len(windows_of(s, "victi-dock-b")) == 1, "Dock B started")
    s.until(lambda: "focused" in dock_item(s, "Dock B")[0], "Dock B focused")
    s.pointer(W // 2, 300)
    s.settle()
    path = s.shot("dock-02-running")
    # The earlier design's marks: one under a running program (how many windows it has
    # is in what it tells, "running, 3 windows"), a wider one under the
    # focused program, none under one that is not running.
    a, b, c = marks(s, path, "Dock A"), marks(s, path, "Dock B"), marks(s, path, "Dock C")
    check(len(a) == 1 and 5 <= a[0] <= 12, f"three windows, one mark a fifth of an icon wide ({a})")
    check(len(b) == 1 and 14 <= b[0] <= 22, f"the focused program, one mark 0.4 of an icon wide ({b})")
    check(c == [], f"not running, no mark ({c})")
    s.wm_action("close-window", windows_of(s, "victi-dock-a")[0]["id"])
    s.until(lambda: "running, 2 windows" in dock_item(s, "Dock A")[0], "two windows of Dock A")
    s.settle()
    path = s.shot("dock-03-two")
    a = marks(s, path, "Dock A")
    check(len(a) == 1 and 5 <= a[0] <= 12, f"two windows, still one mark ({a})")

    # A press on a running program focuses its window used last; again, the next.
    dock_click(s, "Dock A")
    s.until(lambda: (s.metator_state()["focus"] or {}).get("app_id") == "victi-dock-a", "Dock A focused by a press")
    first = s.metator_state()["focus"]["window"]
    dock_click(s, "Dock A")
    s.until(lambda: s.metator_state()["focus"]["window"] != first and s.metator_state()["focus"]["app_id"] == "victi-dock-a",
            "the next window of Dock A")
    check(True, "a press focuses the program, a second the next of its windows")
    s.until(lambda: "focused" in dock_item(s, "Dock A")[0], "Dock A marked focused")

    # The menu: its windows, Options with its submenu to the right, Show All, Quit.
    open_menu(s, "Dock A")
    rows = [r for r, _ in menu_rows(s)]
    wins = windows_of(s, "victi-dock-a")
    check(len([r for r in rows if r not in ("Options", "Show All Windows", "Quit")]) == len(wins),
          f"a row for each of its windows ({rows})")
    check(rows[-3:] == ["Options", "Show All Windows", "Quit"], f"then Options, Show All Windows, Quit ({rows})")
    check("Minimize All Windows" not in rows, "no Minimize All Windows while scrolling")
    mo = menu_origin(s)
    hover_until(s, "Options", lambda: menu_rows(s, which=("options",)), "the submenu on hover")
    sub = menu_zone(s, "Remove from Dock")
    main = s.zone(DOCK, label="Menu of Dock A", part="menu")
    so = menu_origin(s, part="options")
    check(sub["_part"] == "options" and so[0] + sub["box"][0] >= mo[0] + main["box"][0] + main["box"][2],
          f"the submenu to the right of the menu ({so} {sub['box']}, {mo} {main['box']})")
    subrows = [r for r, _ in menu_rows(s) if r in ("Keep in Dock", "Remove from Dock", "Open at Login")]
    check(subrows == ["Remove from Dock", "Open at Login"], f"a kept program: Remove from Dock, Open at Login ({subrows})")
    s.settle()
    s.shot("dock-04-menu")
    s.dump("dock-menu", DOCK)
    audit(s, DOCK, "the dock and its menu")
    # Open at Login: an autostart entry written, then removed.
    auto = os.path.join(s.env["XDG_CONFIG_HOME"], "autostart", "victi-dock-a.desktop")
    menu_click(s, "Open at Login")
    s.until(lambda: os.path.exists(auto), "the autostart entry written")
    with open(auto) as f:
        check("Exec=" in f.read(), "Open at Login writes a copy of the desktop entry to ~/.config/autostart")
    s.until(lambda: s.get(DOCK, "dock.auto") == "1", "the menu to say it is on")
    menu_click(s, "Open at Login")
    s.until(lambda: not os.path.exists(auto), "the autostart entry removed")
    check(True, "and again removes it")
    # A window's row focuses that window.
    target = wins[-1]["id"]
    s.pointer(*centre(menu_rows(s)[0][1], mo))
    time.sleep(0.3)
    # The windows' rows are in metator's order: the last is the last window.
    s.click(*centre(menu_rows(s)[len(wins) - 1][1], mo))
    s.until(lambda: s.get(DOCK, "menu_open") == "false", "the menu closed")
    s.until(lambda: s.metator_state()["focus"]["window"] == target, "the window chosen focused")
    check(True, "a window's row focuses that window")
    # Show All Windows.
    dock_click(s, "Dock B")
    s.until(lambda: s.metator_state()["focus"]["app_id"] == "victi-dock-b", "Dock B focused")
    open_menu(s, "Dock A")
    menu_click(s, "Show All Windows")
    s.until(lambda: s.metator_state()["overlays"]["overview"]["open"], "the overview of Dock A")
    overview_key(s, "Return")
    s.until(lambda: s.metator_state()["focus"]["app_id"] == "victi-dock-a", "Dock A brought up")
    check(True, "Show All Windows opens the overview of the program's windows; Return goes to one")
    # Remove from Dock / Keep in Dock: [dock] pinned of shell.toml.
    open_menu(s, "Dock B")
    hover_until(s, "Options", lambda: menu_zone(s, "Remove from Dock") is not None, "the submenu")
    menu_click(s, "Remove from Dock")
    toml = lambda: open(os.path.join(s.config, "shell.toml")).read()
    s.until(lambda: "victi-dock-b" not in toml(), "Dock B taken out of shell.toml")
    s.until(lambda: [l.split(",")[0] for l, _ in dock_items(s)][-1] == "Dock B", "Dock B among the running, after the hairline")
    check("hide = \"never\"" in toml(), "the rest of the file kept")
    open_menu(s, "Dock B")
    hover_until(s, "Options", lambda: menu_zone(s, "Keep in Dock") is not None, "Keep in Dock for a running program not kept")
    menu_click(s, "Keep in Dock")
    s.until(lambda: "victi-dock-b" in toml(), "Dock B kept again")
    check(True, "Remove from Dock and Keep in Dock write [dock] pinned")
    # A program that is not running: Open, Options; removed, it goes at once.
    open_menu(s, "Dock C")
    rows = [r for r, _ in menu_rows(s)]
    check(rows[:2] == ["Open", "Options"] and "Quit" not in rows, f"not running: Open, Options ({rows})")
    menu_click(s, "Open")
    s.until(lambda: len(windows_of(s, "victi-dock-c")) == 1, "Open to start it")
    check(True, "Open starts it")
    s.wm_action("close-window", windows_of(s, "victi-dock-c")[0]["id"])
    s.until(lambda: "running" not in dock_item(s, "Dock C")[0], "Dock C not running again")
    open_menu(s, "Dock C")
    hover_until(s, "Options", lambda: menu_zone(s, "Remove from Dock") is not None, "the submenu")
    menu_click(s, "Remove from Dock")
    s.until(lambda: dock_item(s, "Dock C") is None, "Dock C gone from the dock")
    check("victi-dock-c" not in toml(), "a program not running, removed, leaves the dock at once")
    # Minimize All Windows: stacking only (not in tiling mode either).
    s.wm_action("set-mode", "tiling")
    s.until(lambda: s.metator_state()["mode"] == "tiling", "tiling")
    s.until(lambda: '"mode":"tiling"' in s.get(DOCK, "dock.wm").replace(" ", ""), "the dock to know the mode")
    open_menu(s, "Dock A")
    check("Minimize All Windows" not in [r for r, _ in menu_rows(s)], "no Minimize All Windows while tiling")
    s.key("Escape")
    s.until(lambda: s.get(DOCK, "menu_open") == "false", "the menu closed")
    s.wm_action("set-mode", "stacking")
    s.until(lambda: s.metator_state()["mode"] == "stacking", "stacking")
    open_menu(s, "Dock A")
    check("Minimize All Windows" in [r for r, _ in menu_rows(s)], "Minimize All Windows while stacking")
    menu_click(s, "Minimize All Windows")
    s.until(lambda: all(w["minimized"] for w in windows_of(s, "victi-dock-a")), "Dock A's windows minimized")
    dock_click(s, "Dock A")
    s.until(lambda: any(not w["minimized"] for w in windows_of(s, "victi-dock-a"))
            and s.metator_state()["focus"]["app_id"] == "victi-dock-a", "a press brings one back")
    check(True, "Minimize All Windows, and a press on the item brings it back")
    s.wm_action("set-mode", "scrolling")
    s.until(lambda: s.metator_state()["mode"] == "scrolling", "scrolling again")

    # Quit: a program that stays in the tray.
    BAR = "victi-bar-HEADLESS-1"
    dock_click(s, "Dock Tray App")
    s.until(lambda: len(windows_of(s, "victi-dock-app")) == 1, "the tray program's window", timeout=60)
    s.until(lambda: s.zone(BAR, label="Dock test program") is not None, "its tray item")
    pid = windows_of(s, "victi-dock-app")[0].get("pid")
    check(pid is not None and os.path.exists(f"/proc/{pid}"), f"limen says whose the window is ({pid})")
    open_menu(s, "Dock Tray App")
    menu_click(s, "Quit")
    s.until(lambda: not windows_of(s, "victi-dock-app"), "its window closed")
    s.until(lambda: proc_ended(pid), "the program ended")
    s.until(lambda: s.zone(BAR, label="Dock test program") is None, "its tray item gone")
    check(True, "Quit closes the windows, then ends a program that stays in the tray")
    # A program that asks before it closes is not ended.
    stubborn = s.spawn("dock-stubborn", [sys.executable, os.path.join(HERE, "dock_app.py"), "victi-dock-stubborn", "--refuse-close"],
                       keep_stdout=True)
    said = []
    import threading
    threading.Thread(target=lambda: [said.append(l.strip()) for l in stubborn.stdout], daemon=True).start()
    s.until(lambda: len(windows_of(s, "victi-dock-stubborn")) == 1, "the stubborn program's window", timeout=60)
    s.until(lambda: dock_item(s, "victi-dock-stubborn") is not None, "it in the dock, by its app id")
    open_menu(s, "victi-dock-stubborn")
    menu_click(s, "Quit")
    s.until(lambda: "asked-to-close" in said, "it to be asked to close")
    time.sleep(7)
    check(stubborn.poll() is None and windows_of(s, "victi-dock-stubborn"), "one that holds its window open is not signalled")
    stubborn.terminate()
    stubborn.wait(5)

    # Hiding under windows: covered by tiles, it slides away; the bottom edge brings it back.
    s.write_config("shell.toml", SHELL_TOML + f"[dock]\npinned = {pinned}\n")
    s.until(lambda: s.layer(DOCK)["exclusive_zone"] == 0, "no reserved strip")
    s.pointer(W // 2, 300)
    s.until(lambda: not dock_up(s), "the dock slid away under the windows")
    s.settle()
    s.shot("dock-05-hidden")
    s.pointer(W // 2, H - 1)
    s.until(lambda: dock_up(s), "the dock back at the bottom edge")
    s.settle()
    s.shot("dock-06-summoned")
    check(True, "covered, it hides; the pointer at the bottom edge brings it back")
    s.pointer(W // 2, 300)
    s.until(lambda: not dock_up(s), "gone again once the pointer left")
    check(True, "and it goes again after the pointer left")
    # What is hidden takes no clicks: a press over where it was reaches the window.
    for w in s.metator_state()["windows"]:
        s.wm_action("close-window", w["id"])
    s.until(lambda: not s.metator_state()["windows"], "no windows")
    s.until(lambda: dock_up(s), "the dock up on the empty desktop again")
    s.window("under", "e0e0e0")
    s.wm_action("toggle-maximize")
    s.until(lambda: not dock_up(s), "the dock away under a maximized window")
    time.sleep(0.6)
    s.click(W // 2, H - 30)
    s.until(lambda: "button under" in open(os.path.join(s.out, "stub-under.log")).read(), "the press to reach the window")
    check(True, "a hidden dock takes no clicks: the window under it gets them")
    for w in s.metator_state()["windows"]:
        s.wm_action("close-window", w["id"])
    s.until(lambda: not s.metator_state()["windows"], "no windows")

    # Magnification: the sizes the dock tells, with the pointer at several places.
    s.write_config("shell.toml", never)
    s.until(lambda: dock_up(s), "the dock up")
    s.pointer(W // 2, 300)
    time.sleep(0.5)
    rest = dock_items(s)
    size = rest[1][1][2]
    ox, oy = dock_origin(s)
    strip = s.zone(DOCK, label="Dock")["box"]
    check(abs(strip[0] + strip[2] / 2 - W / 2) <= 1, f"at rest the strip is in the middle ({strip})")
    frames = 0
    for k in (2, 0, len(rest) - 1):
        label, box = rest[k]
        s.pointer(ox + box[0] + box[2] / 2, oy + box[1] + box[3] / 2)
        time.sleep(0.4)
        s.pointer(ox + box[0] + box[2] / 2 + 0.5, oy + box[1] + box[3] / 2)
        time.sleep(0.4)
        items = dock_items(s)
        widths = [b[2] for _, b in items]
        k2 = max(range(len(widths)), key=lambda i: widths[i])
        check(k2 == k, f"pointer on item {k}: it is the largest ({[round(x, 1) for x in widths]})")
        check(abs(widths[k] - size * DOCK_MAG) <= 3, f"…grown to the magnification ({widths[k]:.1f} of {size * DOCK_MAG:.1f})")
        check(all(widths[i] >= widths[i - 1] - 0.5 for i in range(1, k + 1)) and
              all(widths[i] <= widths[i - 1] + 0.5 for i in range(k + 1, len(widths))),
              "…falling off smoothly either side")
        check(all(items[i][1][0] >= items[i - 1][1][0] + items[i - 1][1][2] - 0.5 for i in range(1, len(items))), "…none overlapping")
        sb = s.zone(DOCK, label="Dock")["box"]
        check(abs(sb[0] + sb[2] / 2 - W / 2) <= 1.5 and sb[2] > strip[2], f"…the strip wider and still in the middle ({sb})")
        path = s.shot(f"dock-07-magnified-{k}")
        # Some of the grown icon is drawn where the strip at rest is not.
        bx, by, bw, _ = items[k][1]
        above = [s.pixel(path, ox + bx + bw * i / 8, oy + y) for i in range(1, 8) for y in range(int(by) + 2, int(strip[1]))]
        drawn = sum(1 for p in above if abs(p[0] - 0x20) + abs(p[1] - 0x24) + abs(p[2] - 0x28) > 30)
        check(by < strip[1] and drawn > len(above) // 10, f"…drawn above the strip ({drawn} of {len(above)} pixels)")
    # A sweep, a frame at each step.
    left, right = ox + strip[0] + 4, ox + strip[0] + strip[2] - 4
    y = oy + strip[1] + strip[3] / 2
    for i in range(13):
        s.pointer(left + (right - left) * i / 12, y)
        time.sleep(0.05)
        s.shot(f"dock-sweep-{i:02d}")
        frames += 1
    s.pointer(W // 2, 300)
    time.sleep(0.6)
    check(all(abs(b[2] - size) <= 0.5 for _, b in dock_items(s)), "the pointer gone, every icon back to its size")
    # Off with reduced motion, and with a magnification of 1.
    def unmagnified(what):
        label, box = rest[2]
        s.pointer(W // 2, 300)
        time.sleep(0.5)
        s.pointer(ox + box[0] + box[2] / 2, oy + box[1] + box[3] / 2)
        time.sleep(0.6)
        widths = [b[2] for _, b in dock_items(s)]
        check(all(abs(w - size) <= 0.5 for w in widths), f"{what}: nothing grows ({[round(w, 1) for w in widths]})")
    s.write_config("victi.toml", "version = 1\n[appearance]\nreduced_motion = true\n")
    s.until(lambda: s.get(DOCK, "reduced_motion") == "true", "reduced motion told")
    unmagnified("reduced motion")
    s.write_config("victi.toml", "version = 1\n")
    s.write_config("shell.toml", never + "magnification = 1.0\n")
    dock_told(s, "dock.mag", "1", "magnification 1 told")
    unmagnified("magnification = 1.0")
    s.write_config("shell.toml", never)
    dock_told(s, "dock.mag", str(DOCK_MAG), "magnification back")
    # The light look.
    s.write_config("victi.toml", "version = 1\n[appearance]\nscheme = \"light\"\n")
    s.msg("wallpaper", "default")
    s.until(lambda: s.get(DOCK, "scheme") == "light", "the light scheme")
    s.pointer(*centre(rest[2][1], (ox, oy)))
    time.sleep(1.5)
    s.settle()
    s.shot("dock-09-light")
    s.write_config("victi.toml", "version = 1\n")
    s.msg("wallpaper", "color", "#202428")
    s.pointer(W // 2, 300)

    # The keyboard.
    s.msg("dock", "focus")
    s.until(lambda: s.get(DOCK, "kb") == "true", "the dock to take the keyboard")
    s.keyboard_on(DOCK, "the dock to have the keyboard")
    s.key("Right")
    s.until(lambda: s.get(DOCK, "kb_pos") == "1", "Right to the next item")
    s.key("Return")
    s.until(lambda: len(windows_of(s, "victi-dock-a")) == 1, "Enter to start it")
    s.key("Escape")
    s.until(lambda: s.get(DOCK, "kb") == "false", "Escape to give the keyboard back")
    check(True, "`msg dock focus`, arrows, Enter and Escape")

    # A second output: a dock there too, with the kept programs, not this one's windows.
    before = {o["name"] for o in s.state()["outputs"]}
    s.debug("output-add 1920x1080@1.5+1280+0:transform=90")
    s.until(lambda: len(s.state()["outputs"]) == 2, "a second output")
    second = next(o["name"] for o in s.state()["outputs"] if o["name"] not in before)
    dock2 = f"victi-dock-{second}"
    s.until(lambda: s.on_output(dock2) == second, "a dock on the second output", timeout=60)
    s.until(lambda: dock_item(s, "Dock A", dock2) is not None, "its items", timeout=30)
    check("running" not in dock_item(s, "Dock A", dock2)[0], "a program running on the other output is not running here")
    # (This output's dock may be starting again for the new sizes: waited for.)
    s.until(lambda: "running" in (dock_item(s, "Dock A") or ("",))[0], "Dock A running on its own output", timeout=30)
    check(True, "…and still is on its own")
    rect2 = s.layer(dock2)["rect"]
    check(rect2[2] == 720, f"on a turned output at 1.5, as wide as it is in logical pixels ({rect2})")
    s.settle()
    s.shot("dock-08-two-outputs")
    s.debug(f"screenshot {os.path.join(s.out, 'dock-08-second-output-1.5-turned.png')} {second}")
    dock_click(s, "Dock B", scene=dock2)
    s.until(lambda: any(w["output"] == second for w in windows_of(s, "victi-dock-b")), "Dock B started on the second output")
    s.until(lambda: "running" in dock_item(s, "Dock B", dock2)[0], "running there")
    check(True, "a program started from a dock opens on that dock's output")
    s.debug(f"output-remove {second}")
    s.until(lambda: s.layer(dock2) is None, "the second dock gone with its output")
    check(True, "a dock per output, as they come and go")

    dock_carrying(s)
    dock_with_metator(s)
    dock_menus(s)
    dock_copies(s)
    dock_overlay_back(s)
    dock_two_app_ids(s)

    for w in s.metator_state()["windows"]:
        s.wm_action("close-window", w["id"])
    s.until(lambda: not s.metator_state()["windows"], "no windows")
    s.write_config("shell.toml", SHELL_TOML)
    s.msg("wallpaper", "reset")


def dock_copies(s):
    """The copies of the dock's scene with its sizes written in (the
    supervisor's `copies`), on two outputs, as a settings slider changes
    them: the magnification stepped 1.1, 1.2, 1.3, 1.5, 1.6 a moment apart,
    then the icon size. No dock ever reads a copy that is gone: before, each
    new copy removed the one before it while the docks still ran from it,
    and a session's log had, for each step and each dock, `reload · the scene
    stays as it was: … cannot read …/scenes-dock-48-110/dock/dock.scn: No
    such file or directory`. Both docks end at the last sizes, from a copy
    that is there; the copies before it are kept a minute, then go (the
    supervisor's unit tests: `copies`)."""
    W, H = SIZE
    shell_log = os.path.join(s.out, "shell.log")
    said = len(open(shell_log).read())
    before = {o["name"] for o in s.state()["outputs"]}
    s.debug("output-add 1280x720+1280+0")
    s.until(lambda: len(s.state()["outputs"]) == 2, "a second output")
    second = next(o["name"] for o in s.state()["outputs"] if o["name"] not in before)
    dock2 = f"victi-dock-{second}"
    base = SHELL_TOML + "[dock]\nhide = \"never\"\n"
    s.write_config("shell.toml", base)
    s.until(lambda: s.on_output(dock2) == second and s.layer(DOCK) is not None, "a dock on each output", timeout=60)
    for mag in ("1.1", "1.2", "1.3", "1.5", "1.6"):
        s.write_config("shell.toml", base + f"magnification = {mag}\n")
        time.sleep(0.15)
    s.write_config("shell.toml", base + "icon_size = 56\nmagnification = 1.6\n")
    # 56 px icons at 1.6: 8 + (56 + 2 × 9 + 4) + 34 + 12 (`scenefile::dock_sizes`).
    for scene in (DOCK, dock2):
        s.until(lambda: s.get(scene, "dock.icon") == "56" and s.get(scene, "dock.mag") == "1.6"
                and (s.layer(scene) or {}).get("rect", [0, 0, 0, 0])[3] == 132,
                f"{scene} at the last sizes", timeout=60)
    time.sleep(3)
    log = open(shell_log).read()[said:]
    gone = [l for l in log.splitlines() if "scenes-dock" in l and ("cannot read" in l or "No such file" in l)]
    stays = [l for l in log.splitlines() if "the scene stays as it was" in l]
    refused = [l for l in log.splitlines() if "dock" in l and "refused it" in l]
    check(not gone and not stays and not refused,
          f"no dock read a copy that was gone while the sizes changed six times on two outputs ({(gone + stays + refused)[:4]})")
    own = [d for d in os.listdir(s.rt) if d.startswith("victi-shell-")]
    copies = sorted(c for d in own if os.path.isdir(os.path.join(s.rt, d))
                    for c in os.listdir(os.path.join(s.rt, d)) if c.lstrip(".").startswith("scenes-dock-"))
    check(any(c.startswith("scenes-dock-56-160") for c in copies),
          f"the docks run from the last copy, which is there ({copies})")
    check(not any(c.endswith(".part") for c in copies), f"no copy is left half written ({copies})")
    s.debug(f"output-remove {second}")
    s.until(lambda: s.layer(dock2) is None, "the second dock gone with its output")


class OverviewWatch:
    """metator's `overlays` events as they come, each with when it came."""

    def __init__(self, s):
        import glob
        import threading
        self.sock = socket.socket(socket.AF_UNIX)
        self.sock.connect(glob.glob(os.path.join(s.rt, "metator-*.sock"))[0])
        self.sock.sendall(b"subscribe\n")
        self.events = []
        threading.Thread(target=self.read, args=(self.sock.makefile("r"),), daemon=True).start()

    def read(self, f):
        try:
            for line in f:
                v = json.loads(line)
                ov = v.get("overlays") if v.get("event") == "overlays" else (v.get("state") or {}).get("overlays")
                if ov is not None:
                    self.events.append((time.time(), ov["overview"]["open"]))
        except (OSError, ValueError):
            pass

    def closed_after(self, t):
        return next((at for at, open_ in self.events if at >= t and not open_), None)

    def close(self):
        self.sock.close()


def dock_overlay_back(s):
    """The dock back after metator's overview closes, timed from metator
    saying it closed to the dock's strip taking the pointer again: at most
    600 ms on lavapipe, also after its output was given another size and
    scale (found in a soak run, where `dock.overlay` was seen true 5 s after the
    overview had closed: there the overview had not closed, an Escape pressed
    before its scene had the keyboard went to no one)."""
    s.write_config("shell.toml", SHELL_TOML + '[dock]\nhide = "never"\n')
    if not windows_of(s, "victi-dock-a"):
        s.window("victi-dock-a", "2f5f8f")
    s.until(lambda: dock_up(s), "the dock up")
    watch = OverviewWatch(s)
    took = []
    try:
        for spec in (None, "1600x900@1.5:transform=normal", None, "1024x768@1.25:transform=normal", None):
            if spec:
                s.debug(f"output-set HEADLESS-1 {spec}")
                time.sleep(1)
            s.until(lambda: dock_up(s), "the dock up before the overview")
            s.wm_action("toggle-overview")
            s.until(lambda: s.get(DOCK, "dock.overlay") == "true" and not dock_up(s), "the dock away under the overview")
            time.sleep(0.5)
            asked = time.time()
            s.wm_action("toggle-overview")
            s.until(lambda: watch.closed_after(asked) is not None, "metator to say the overview closed", timeout=10)
            while not dock_up(s) and time.time() - asked < 10:
                time.sleep(0.02)
            took.append(round((time.time() - watch.closed_after(asked)) * 1000))
    finally:
        watch.close()
        s.debug(f"output-set HEADLESS-1 {SIZE[0]}x{SIZE[1]}@1:transform=normal")
    check(max(took) <= 600, f"the dock back within 600 ms of the overview closing, also after its output changed ({took} ms)")
    s.write_config("shell.toml", SHELL_TOML)


def bar_copies(s):
    """The copies of the bar's scene with its height written in
    (`scenes-HEIGHT`) and of the tuned overlays (`scenes-tuned-STEP-COUNTDOWN-BANDS-SPECTRUM`:
    the on-screen display and the session menu), on two outputs, as
    `[bar] height` (the islands' height: the bar is 16 px taller),
    `[osd] step` and `[session] countdown` change five times a
    moment apart: no scene reads a copy that is gone. Before the supervisor's
    `copies`, each new height removed the copy the running bars read, and a
    soak walk's log had `reload · the scene stays as it was: … cannot read
    …/scenes-40/bar/bar.scn: No such file or directory` fifteen times.
    Both bars end at the last height, the overlays at the last
    tuning, each from a copy that is there."""
    BAR = "victi-bar-HEADLESS-1"
    shell_log = os.path.join(s.out, "shell.log")
    said = len(open(shell_log).read())
    before = {o["name"] for o in s.state()["outputs"]}
    s.debug("output-add 1280x720+1280+0")
    s.until(lambda: len(s.state()["outputs"]) == 2, "a second output")
    second = next(o["name"] for o in s.state()["outputs"] if o["name"] not in before)
    bar2 = f"victi-bar-{second}"
    s.until(lambda: s.on_output(bar2) == second, "a bar on the second output", timeout=60)
    steps = [(44, 2, 20), (52, 3, 21), (40, 4, 22), (60, 5, 23), (48, 6, 24)]
    for height, step, countdown in steps:
        s.write_config("shell.toml", SHELL_TOML.replace("[bar]\n", f"[bar]\nheight = {height}\n")
                       + f"[osd]\nstep = {step}\n[session]\ncountdown = {countdown}\n")
        time.sleep(0.15)
    height, step, countdown = steps[-1]
    for scene in (BAR, bar2):
        # The surface is the whole output; the room it keeps is the height.
        s.until(lambda: s.get(scene, "bar_h") == str(height)
                and (s.layer(scene) or {}).get("exclusive_zone") == height + 16,
                f"{scene} at the last height", timeout=60)
    # The player's [player] bands and spectrum are the copy's too (24, on).
    tuned = f"scenes-tuned-{step}-{countdown}-24-s"
    s.until(lambda: s.msg("status").count(f"/scenes-{height}/bar/bar.scn") >= 2
            and f"/{tuned}/osd/osd.scn" in s.msg("status") and f"/{tuned}/session/session.scn" in s.msg("status"),
            "both bars and the tuned overlays started from the last copies", timeout=60)
    time.sleep(3)
    log = open(shell_log).read()[said:]
    gone = [l for l in log.splitlines() if "scenes-" in l and ("cannot read" in l or "No such file" in l)]
    stays = [l for l in log.splitlines() if "the scene stays as it was" in l]
    refused = [l for l in log.splitlines() if "refused it" in l]
    check(not gone and not stays and not refused,
          f"no bar or tuned overlay read a copy that was gone while the settings changed five times on two outputs ({(gone + stays + refused)[:4]})")
    own = [d for d in os.listdir(s.rt) if d.startswith("victi-shell-")]
    copies = sorted(c for d in own if os.path.isdir(os.path.join(s.rt, d))
                    for c in os.listdir(os.path.join(s.rt, d)) if c.lstrip(".").startswith("scenes-"))
    check(any(c.startswith(f"scenes-{height}") for c in copies) and any(c.startswith(tuned) for c in copies),
          f"the bars and the overlays run from the last copies, which are there ({copies})")
    check(not any(c.endswith(".part") for c in copies), f"no copy is left half written ({copies})")
    s.debug(f"output-remove {second}")
    s.until(lambda: s.layer(bar2) is None, "the second bar gone with its output")
    s.write_config("shell.toml", SHELL_TOML)
    # The bar started again from a copy at its height, and laid out.
    s.until(lambda: f"/scenes-{height}/bar/" not in s.msg("status") and "/scenes-30" in s.msg("status")
            and s.zone(BAR, name="session_hit") is not None, "the bar back at its height", timeout=60)


# ── the features: wallpaper, on-screen display, session menu, screenshots, clipboard ──

WALL = "victi-wallpaper-HEADLESS-1"
OSD = "victi-osd"
MENU = "victi-session-menu"
SHOT = "victi-screenshot"
CLIP = "victi-clipboard"
RED, GREEN, BLUE, YELLOW = (220, 40, 40), (40, 180, 60), (40, 80, 220), (230, 200, 40)


def near(a, b, tol=14):
    return all(abs(int(x) - int(y)) <= tol for x, y in zip(a, b))


def quadrants(path, w=4000, h=3000):
    """A picture larger than any screen: red, green, blue, yellow quarters."""
    from PIL import Image, ImageDraw
    im = Image.new("RGB", (w, h))
    d = ImageDraw.Draw(im)
    d.rectangle([0, 0, w // 2 - 1, h // 2 - 1], fill=RED)
    d.rectangle([w // 2, 0, w - 1, h // 2 - 1], fill=GREEN)
    d.rectangle([0, h // 2, w // 2 - 1, h - 1], fill=BLUE)
    d.rectangle([w // 2, h // 2, w - 1, h - 1], fill=YELLOW)
    im.save(path)


def png_size(path):
    from PIL import Image
    with Image.open(path) as im:
        return im.size


def png_rgb(path):
    """A picture's pixels: a function of (x, y) giving (r, g, b)."""
    from PIL import Image
    with Image.open(path) as im:
        rgb = im.convert("RGB")
        rgb.load()
    return lambda x, y: rgb.getpixel((int(x), int(y)))


def rgb_far(a, b):
    """How far apart two colours are (the largest channel's difference)."""
    return max(abs(int(x) - int(y)) for x, y in zip(a, b))


def frame_pixels(s, app_id, name):
    """A picture of the screen and where `app_id`'s frame is in it: the
    pixel reader and the frame's outer box (metator's `rect`)."""
    w = next(w for w in s.metator_state()["windows"] if w["app_id"] == app_id)
    path = s.shot(name)
    s.until(lambda: os.path.exists(path) and os.path.getsize(path) > 0, f"the picture {name}")
    time.sleep(0.3)
    return png_rgb(path), w["rect"]


def text_of(s, scene, name):
    return s.get(scene, name).strip().strip('"')


def osd_where(s):
    """Where the on-screen display shows: the output of its own pill, or of
    the bar it dropped out of (osd/osd.luau tells the primary output's bar,
    `in_bar`, where the compositor draws materials); None while it shows
    nowhere."""
    out = s.on_output(OSD)
    if out:
        return out
    if s.get(OSD, "in_bar") == "true":
        where = text_of(s, OSD, "osd.where")
        if where and s.get(f"victi-bar-{where}", "osd.on") == "true":
            return where
    return None


def osd_shown(s):
    return osd_where(s) is not None


def fades(s, scene, seconds=2.5):
    """The values the wallpaper's fade takes while a change plays."""
    seen = []
    end = time.time() + seconds
    while time.time() < end:
        try:
            seen.append(float(s.get(scene, "fade")))
        except ValueError:
            pass
        time.sleep(0.03)
    return seen


# The picture VictiDE ships, the default, in this checkout (as --scenes is).
DEFAULT_PICTURE = os.path.join(REPO, "wallpapers", "victi-tide.png")
# Where the shipped picture is looked at: away from the bar and any card.
TIDE_POINTS = [(160, 160), (640, 200), (1100, 400), (300, 600), (900, 650)]


def tide_expected():
    """The shipped picture as the shell makes it for a 1280 × 720 output:
    covered, each pixel the mean of the 3 × 3 square it stands for."""
    from PIL import Image
    with Image.open(DEFAULT_PICTURE) as im:
        assert im.size == (3840, 2160), im.size
        small = im.convert("RGB").reduce(3)
    return [small.getpixel(p) for p in TIDE_POINTS]


def shows_tide(s, name, want):
    got = [s.pixel(s.shot(name), x, y) for x, y in TIDE_POINTS]
    return all(near(g, w, 6) for g, w in zip(got, want)), got


# How long the wallpaper may take to show a change, by the scene's own
# state: the supervisor decodes the file (4000 × 3000 here, 3840 × 2160 for
# VictiDE's own), fits it and writes it before the scene is told, all on a
# niced process that a loaded machine with software rendering slows many
# times over; then the scene loads it and cross-fades. A change that is lost
# never comes, so a long wait costs nothing when all is well.
WALL_PATIENCE = 120


def wall_told(s):
    return text_of(s, WALL, "wall.path")


def wall_shown(s, kind, unlike=None):
    """Waits on the wallpaper scene's own state, not on pixels: told `kind`
    (a picture: another one than `unlike`, the path told before the order),
    the slot on top showing that, the cross-fade over (`fade` 1, nothing
    drawn under it). Returns the picture's path."""
    def done():
        if text_of(s, WALL, "wall.kind") != kind:
            return False
        path = wall_told(s)
        if kind == "picture" and (not path or path == unlike):
            return False
        top = "1" if s.get(WALL, "top_1") == "true" else "0"
        if text_of(s, WALL, f"slot.{top}.kind") != kind:
            return False
        if kind == "picture" and text_of(s, WALL, f"slot.{top}.path") != path:
            return False
        return s.get(WALL, "under_on") == "false" and float(s.get(WALL, "fade")) > 0.999
    s.until(done, f"the wallpaper scene to show the {kind} it was told, its cross-fade over", timeout=WALL_PATIENCE)
    return wall_told(s)


def wall_on_screen(s, ok, what):
    """What the scene says it shows, on the screen: at once, give or take a
    frame. Asking the scene (as wall_shown does) wakes its render; should
    the last frame of a cross-fade still not have reached the screen (seen
    with scaena's render under load: the scene had swapped, the screen kept
    a frame from 95 % into the fade until the scene was next spoken to),
    it is woken once more and said as a NOTE."""
    try:
        s.until(ok, what, timeout=10)
    except Failure:
        s.say(WALL, "get fade")
        s.until(ok, what + " (after the scene was woken)", timeout=10)
        print(f"  NOTE: {what}: the wallpaper's last frame reached the screen only once the scene was woken "
              "(scaena's render left a frame of the cross-fade on the screen)", flush=True)


def wallpaper(s):
    # The desktop of an empty workspace.
    s.wm_action("focus-workspace", "9")
    s.until(lambda: not any(w["visible"] for w in s.windows()), "an empty workspace")
    check(s.layer(WALL) is not None and s.layer(WALL)["layer"] == "background", "the wallpaper is a background layer surface")
    s.until(lambda: s.layer(WALL)["rect"] == [0, 0, 1280, 720], "the wallpaper to cover the whole output, under the bar")
    # A fresh session (no [wallpaper] in shell.toml): VictiDE's own picture, covering the output.
    check(text_of(s, WALL, "wall.kind") == "picture", "VictiDE's own picture by default")
    cache = os.path.join(s.rt, "cache", "victi-shell", "wallpaper")
    made = text_of(s, WALL, "wall.path")
    check(made.startswith(cache) and png_size(made) == (1280, 720),
          f"made at the output's pixels in the cache ({made})")
    want = tide_expected()
    wall_shown(s, "picture")
    s.settle()
    wall_on_screen(s, lambda: shows_tide(s, "wall-00-default", want)[0], "the default picture on screen")
    check(True, f"the default picture, covering the output, pixel for pixel ({shows_tide(s, 'wall-00-default', want)[1]})")
    shown = s.msg("wallpaper")
    check("VictiDE's own picture" in shown and "victi-tide.png (cover)" in shown, f"`msg wallpaper` names it ({shown!r})")

    # A file that says mode = "generated" keeps the shell's own gradient.
    s.write_config("shell.toml", SHELL_TOML + '[wallpaper]\nmode = "generated"\n')
    s.until(lambda: text_of(s, WALL, "wall.kind") == "generated", "mode = \"generated\" to reach the wallpaper")
    wall_shown(s, "generated")
    s.settle()
    shot = s.shot("wall-01-generated")
    points = [s.pixel(shot, x, y) for x, y in [(160, 120), (1120, 200), (700, 680), (60, 640), (640, 360)]]
    check(len({p for p in points}) >= 4 and max(max(p) for p in points) > 60,
          f"mode = \"generated\": a gradient of several colours, not one flat colour ({points})")
    check(not shows_tide(s, "wall-01-generated", want)[0], "and not the default picture")

    pic = os.path.join(s.rt, "quarters.png")
    quadrants(pic)
    told = wall_told(s)
    s.msg("wallpaper", "set", pic)
    wall_shown(s, "picture", unlike=told)
    wall_on_screen(s, lambda: near(s.pixel(s.shot("wall-02-cover"), 320, 200), RED) and near(s.pixel(s.shot("wall-02-cover"), 960, 560), YELLOW),
                   "the picture, covering the output")
    shot = s.shot("wall-02-cover")
    check(near(s.pixel(shot, 960, 200), GREEN) and near(s.pixel(shot, 320, 560), BLUE), "cover: each quarter where it belongs")
    sizes = [png_size(os.path.join(cache, f)) for f in os.listdir(cache)]
    check((1280, 720) in sizes and (4000, 3000) not in sizes,
          f"the scene is given the picture at the output's pixels, not the file's ({sizes})")

    # The cross-fade: the old one fades out over the new.
    s.msg("wallpaper", "color", "#336699")
    seen = fades(s, WALL)
    check(any(0.08 < v < 0.92 for v in seen), f"a change cross-fades ({len(seen)} looks, {sum(0.08 < v < 0.92 for v in seen)} midway)")
    wall_shown(s, "color")
    wall_on_screen(s, lambda: near(s.pixel(s.shot("wall-03-colour"), 640, 400), (0x33, 0x66, 0x99), 3), "the plain colour")
    check(True, "a plain colour")

    # Contained: the whole picture, the rest in its own mean colour.
    told = wall_told(s)
    s.msg("wallpaper", "set", pic, "contain")
    wall_shown(s, "picture", unlike=told)
    wall_on_screen(s, lambda: near(s.pixel(s.shot("wall-04-contain"), 400, 200), RED), "the contained picture")
    shot = s.shot("wall-04-contain")
    side_l, side_r = s.pixel(shot, 80, 400), s.pixel(shot, 1200, 400)
    check(near(side_l, side_r, 2) and not any(near(side_l, c, 40) for c in (RED, GREEN, BLUE, YELLOW)),
          f"contain: letterboxed in one quiet colour ({side_l}, {side_r})")

    # With reduced motion, a cut.
    s.write_config("victi.toml", "version = 1\n[appearance]\nreduced_motion = true\n")
    s.until(lambda: s.get(WALL, "reduced_motion") == "true", "reduced motion to reach the wallpaper")
    s.msg("wallpaper", "generated")
    seen = fades(s, WALL)
    check(not any(0.02 < v < 0.98 for v in seen), f"with reduced motion the change is a cut ({sorted(set(round(v, 2) for v in seen))})")
    s.write_config("victi.toml", "version = 1\n")
    s.until(lambda: s.get(WALL, "reduced_motion") == "false", "motion back")

    # A second output, turned a quarter and at 1.25: its own wallpaper, made upright at its pixels.
    told = wall_told(s)
    s.msg("wallpaper", "set", pic)
    wall_shown(s, "picture", unlike=told)
    wall_on_screen(s, lambda: near(s.pixel(s.shot("wall-05"), 320, 200), RED), "the picture again")
    before = {o["name"] for o in s.state()["outputs"]}
    s.debug("output-add 1280x800@1.25+1280+0:transform=90")
    s.until(lambda: len(s.state()["outputs"]) == 2, "the second output")
    second = next(o["name"] for o in s.state()["outputs"] if o["name"] not in before)
    s.until(lambda: s.layer(f"victi-wallpaper-{second}") is not None, "a wallpaper on the second output", timeout=60)
    s.until(lambda: (800, 1280) in [png_size(os.path.join(cache, f)) for f in os.listdir(cache)],
            "its picture made at 800 × 1280, upright", timeout=30)
    time.sleep(1.5)
    s.settle()
    layout = os.path.join(s.out, "wall-06-turned-layout.png")
    s.debug(f"screenshot-layout {layout}")
    outs = s.state()["outputs"]
    rect = next(o["rect"] for o in outs if o["name"] == second)
    ox = rect[0] - min(o["rect"][0] for o in outs)
    oy = rect[1] - min(o["rect"][1] for o in outs)
    check(round(rect[2]) == 640 and round(rect[3]) == 1024, f"the second output is 640 × 1024 logical pixels ({rect})")
    got = [s.pixel(layout, ox + x, oy + y) for x, y in [(160, 256), (480, 256), (160, 768), (480, 768)]]
    check(all(near(g, c) for g, c in zip(got, (RED, GREEN, BLUE, YELLOW))),
          f"on the turned 1.25 output the picture is upright and covers it ({got})")
    # A screenshot of that output comes upright too. `screenshot output`
    # takes the output the pointer is on (b83135d): metator learns where the
    # pointer is with limen's next update (see pointer_outputs), so the
    # pointer goes there before the focus does.
    s.msg("notifications", "clear")
    s.pointer(round(rect[0] + rect[2] / 2), round(rect[1] + rect[3] / 2))
    time.sleep(0.2)
    s.wm_action("focus-output", second)
    s.until(lambda: s.metator_state()["outputs"][1]["focused"] is True, "the second output focused")
    if not next((o for o in s.metator_state()["outputs"] if o["name"] == second), {}).get("pointer"):
        s.chord("LeftMeta", "d")
        s.until(lambda: s.layer("victi-launcher") is not None, "the launcher (an update that says the pointer)")
        s.msg("launcher", "close")
        s.until(lambda: s.layer("victi-launcher") is None, "the launcher closed")
    s.until(lambda: next((o for o in s.metator_state()["outputs"] if o["name"] == second), {}).get("pointer") is True,
            "metator to say the pointer is on the turned output")
    path = s.msg("screenshot", "output")
    check(png_size(path) == (800, 1280), f"a screenshot of the turned output is a portrait picture ({png_size(path)})")
    got = [s.pixel(path, x, y) for x, y in [(200, 320), (600, 320), (200, 960), (600, 960)]]
    check(all(near(g, c) for g, c in zip(got, (RED, GREEN, BLUE, YELLOW))), f"and the right way up ({got})")
    # The other turns and the mirrored ones: always the picture as it is seen.
    for t in ("270", "flipped", "flipped-90", "180"):
        s.debug(f"output-set {second} 1280x800@1.25+1280+0:transform={t}")

        seen = {}

        def upright():
            # The screenshots' own notifications would cover the corner.
            s.msg("notifications", "clear")
            s.until(lambda: s.layer("victi-notifications") is None, "no notification")
            p = s.msg("screenshot", "output")
            w, h = png_size(p)
            at = [s.pixel(p, w * fx, h * fy) for fx, fy in [(0.25, 0.3), (0.75, 0.3), (0.25, 0.8), (0.75, 0.8)]]
            seen["last"] = (w, h, at)
            return all(near(g, c) for g, c in zip(at, (RED, GREEN, BLUE, YELLOW))) and (w > h) == (t in ("flipped", "180"))
        try:
            s.until(upright, f"an upright screenshot of the output turned {t}", timeout=30)
        except Failure as e:
            own = os.path.join(s.out, f"turned-{t}-limen.png")
            s.debug(f"screenshot {own} {second}")
            g = os.path.join(s.out, f"turned-{t}-grim.png")
            subprocess.run(["grim", "-o", second, g], env=s.env, capture_output=True, timeout=20)
            extra = [png_size(own), s.pixel(own, 100, 100)]
            if os.path.exists(g):
                extra += [png_size(g), s.pixel(g, 100, 100)]
            st = s.state()
            layers = [(l["namespace"], l["mapped"], l["rect"]) for l in st["layers"] if l.get("output") == second]
            outs = [(o["name"], o["rect"], o.get("transform"), o.get("frames")) for o in st["outputs"]]
            if s.pixel(own, 100, 100) == (0, 0, 0) and all(m for _, m, _ in layers):
                # limen's own frame of the output is black although the
                # shell's surfaces are mapped on it: not this repository's.
                print(f"  KNOWN ISSUE: after turning an output to {t}, limen showed only black on it although the "
                      f"wallpaper and the bar were mapped ({layers}; {outs})", flush=True)
                continue
            raise Failure(f"{e}: {seen.get('last')}; limen's own frame and grim's: {extra}; layers {layers}; outputs {outs}")
        check(True, f"turned {t}: the wallpaper made for it and the screenshot of it are upright")
    pointer_onto(s, "HEADLESS-1", (640, 360))
    s.debug(f"output-remove {second}")
    s.until(lambda: len(s.state()["outputs"]) == 1, "the second output gone")
    s.until(lambda: s.layer(f"victi-wallpaper-{second}") is None, "its wallpaper gone")

    # `msg wallpaper default`, then `reset`: back to what shell.toml says,
    # which (no [wallpaper] in it) is VictiDE's own picture again.
    s.msg("wallpaper", "generated")
    s.until(lambda: text_of(s, WALL, "wall.kind") == "generated", "the shell's own on `msg wallpaper generated`")
    told = wall_told(s)
    s.msg("wallpaper", "default")
    wall_shown(s, "picture", unlike=told)
    wall_on_screen(s, lambda: shows_tide(s, "wall-07-msg-default", want)[0], "the default picture on `msg wallpaper default`")
    s.write_config("shell.toml", SHELL_TOML)
    # The edit is read before the next order: an order the supervisor gets
    # first is made over the file as it was, and let go when it reads the edit.
    s.until(lambda: "from [wallpaper] of shell.toml" in s.msg("wallpaper"),
            "the edit of shell.toml read (the choice made with `msg` let go)")
    told = wall_told(s)
    s.msg("wallpaper", "set", pic)
    wall_shown(s, "picture", unlike=told)
    wall_on_screen(s, lambda: near(s.pixel(s.shot("wall-08-set"), 320, 200), RED), "the picture once more")
    told = wall_told(s)
    s.msg("wallpaper", "reset")
    wall_shown(s, "picture", unlike=told)
    wall_on_screen(s, lambda: shows_tide(s, "wall-09-reset", want)[0], "the default picture after `msg wallpaper reset`")
    check("from [wallpaper] of shell.toml" in s.msg("wallpaper"), "reset: what shell.toml says again")
    check(True, "`msg wallpaper default` and `reset` bring back VictiDE's own picture")
    s.wm_action("focus-workspace", "1")


def osd(s):
    s.pactl("set-sink-volume", "@DEFAULT_SINK@", "62%")
    s.until(lambda: not osd_shown(s), "no on-screen display at rest", timeout=8)
    # Held while it is looked at and audited (on lavapipe that may take longer than it shows).
    s.say(OSD, "fact hold_ms 60000")
    s.msg("osd", "volume", "up")
    s.until(lambda: "65%" in s.pactl("get-sink-volume", "@DEFAULT_SINK@"), "the volume key to raise the sink to 65 %")
    s.until(lambda: osd_shown(s), "the on-screen display")
    check(text_of(s, OSD, "osd.value") == "65%" and text_of(s, OSD, "osd.label") == "Volume", "it shows the volume, 65 %")
    s.settle()
    s.shot("osd-01-volume")
    # Out of the bar's centre island (limen draws materials), or its pill.
    told = "victi-bar-HEADLESS-1" if s.get(OSD, "in_bar") == "true" else OSD
    s.dump("osd", told)
    audit(s, told, "the on-screen display")
    s.say(OSD, "fact hold_ms 1600")
    s.msg("osd", "caps", "off")
    s.until(lambda: not osd_shown(s), "it to go by itself", timeout=8)
    check(True, "it goes by itself")
    s.pactl("set-sink-volume", "@DEFAULT_SINK@", "40%")
    s.until(lambda: osd_shown(s) and text_of(s, OSD, "osd.value") == "40%", "a change made elsewhere to show")
    check(True, "a change made by another program shows too")
    s.msg("osd", "volume", "mute")
    s.until(lambda: "yes" in s.pactl("get-sink-mute", "@DEFAULT_SINK@") and text_of(s, OSD, "osd.value") == "Muted", "mute")
    s.msg("osd", "volume", "up")
    s.until(lambda: "no" in s.pactl("get-sink-mute", "@DEFAULT_SINK@"), "the volume key to unmute")
    check(True, "the mute key mutes, the volume key turns the sound on again")
    # Let the volume's own reports come in and the display go first.
    s.until(lambda: not osd_shown(s), "it to go", timeout=8)
    source = s.pactl("get-default-source")
    if source and not source.endswith(".monitor"):
        muted = "yes" in s.pactl("get-source-mute", "@DEFAULT_SOURCE@")
        s.msg("osd", "mic", "mute")
        s.until(lambda: ("yes" in s.pactl("get-source-mute", "@DEFAULT_SOURCE@")) != muted, "the microphone mute key")
        s.until(lambda: text_of(s, OSD, "osd.label") == "Microphone", "the microphone shown")
        s.msg("osd", "mic", "mute")
        # Back as it was, and its report in, before the next display: a late
        # one would show the microphone over it.
        s.until(lambda: ("yes" in s.pactl("get-source-mute", "@DEFAULT_SOURCE@")) == muted, "the microphone as it was")
        time.sleep(0.5)
        check(True, "the microphone mute key mutes the default source and shows it")
    else:
        print(f"  NOT TESTED: no microphone to mute (the default source is {source!r})", flush=True)
    s.msg("osd", "caps", "on")
    s.until(lambda: text_of(s, OSD, "osd.label") == "Caps Lock" and text_of(s, OSD, "osd.value") == "On", "Caps Lock")
    s.msg("osd", "layout", "German")
    s.until(lambda: text_of(s, OSD, "osd.value") == "German", "the layout")
    check(True, "Caps Lock and the keyboard layout show")
    s.until(lambda: not osd_shown(s), "it to go", timeout=8)
    s.msg("osd", "brightness", "up")
    time.sleep(1.2)
    check(not osd_shown(s), "with no backlight the brightness keys show nothing")
    s.pactl("set-sink-volume", "@DEFAULT_SINK@", "62%")
    s.until(lambda: not osd_shown(s), "it to go", timeout=8)


def keyboard(s):
    BAR = "victi-bar-HEADLESS-1"
    s.until(lambda: not osd_shown(s), "no on-screen display", timeout=8)
    host = host_pid(s, "victi-host")
    s.until(lambda: (s.metator_state().get("keyboard") or {}).get("layouts") == ["English (US)"], "metator to say one layout")
    check(s.get(BAR, "kbd.many") == "false" and s.zone(BAR, name="kbd_hit") is None,
          "with one layout the bar shows none")
    # A second layout, written into limen.toml (limen reads it live).
    s.write_config("limen.toml", LIMEN_TOML.replace('"us"', '"us,ru"'))
    s.until(lambda: (s.metator_state().get("keyboard") or {}).get("layouts") == ["English (US)", "Russian"],
            "metator to say two layouts")
    s.until(lambda: s.get(BAR, "kbd.many") == "true" and text_of(s, BAR, "kbd.label") == "EN", "the bar to show EN")
    s.until(lambda: s.zone(BAR, name="kbd_hit") is not None, "the layout in the bar")
    kbd = s.zone(BAR, name="kbd_hit")
    check(kbd.get("label") == "Keyboard layout: English (US)", f"it says which layout is on ({kbd.get('label')!r})")
    vol, bell = s.zone(BAR, name="vol_hit"), s.zone(BAR, name="bell_hit")
    check(vol["box"][0] < kbd["box"][0] < bell["box"][0], "it sits on the right, before the bell")
    time.sleep(0.5)
    # (The display may still be going from the volume set back before.)
    check(not osd_shown(s) or text_of(s, OSD, "osd.kind") != "layout",
          "a layout added is not a layout switched: the display does not show it")
    audit(s, BAR, "the bar with the layout")
    s.say(OSD, "fact hold_ms 60000")
    # Pressed once its island is at rest (it sprang wider when the layout came).
    kbd = s.still_zone(BAR, name="kbd_hit")
    s.click(*centre(kbd["box"]))
    s.until(lambda: s.metator_state()["keyboard"]["name"] == "Russian", "a click to switch to the next layout")
    s.until(lambda: text_of(s, BAR, "kbd.label") == "RU", "the bar to show RU")
    check(True, "a click on the layout switches to the next one (through metator), and the bar shows RU")
    # The pointer stays on it: its tooltip may open over the bar just after
    # the press (a tooltip never grabs), and the host lives through it
    # (checked at the end).
    time.sleep(1.2)
    s.until(lambda: osd_shown(s) and text_of(s, OSD, "osd.value") == "Russian", "the display to show the layout")
    check(text_of(s, OSD, "osd.label") == "Keyboard layout", "the on-screen display shows the new layout (Russian)")
    s.settle()
    s.shot("kbd-01-russian")
    s.say(OSD, "fact hold_ms 1600", "emit hide_now")
    s.until(lambda: not osd_shown(s), "the display to go", timeout=8)
    # Switched in limen (as the keymap's own keys would): the bar and the display follow.
    s.debug("layout 0")
    s.until(lambda: text_of(s, BAR, "kbd.label") == "EN", "the bar to follow a switch made in limen")
    s.until(lambda: osd_shown(s) and text_of(s, OSD, "osd.value") == "English (US)", "the display too")
    check(True, "a switch made elsewhere (the keymap's own keys) shows in the bar and on the display")
    s.until(lambda: not osd_shown(s), "the display to go", timeout=8)
    # Enter on its keyboard stop does what a click does.
    s.say(BAR, "emit activate 24")
    s.until(lambda: text_of(s, BAR, "kbd.label") == "RU", "Enter on the layout's stop to switch it")
    check(True, "Enter on the layout's keyboard stop switches it")
    # One layout again: the module goes.
    s.write_config("limen.toml", LIMEN_TOML)
    s.until(lambda: s.get(BAR, "kbd.many") == "false", "one layout again")
    s.until(lambda: s.zone(BAR, name="kbd_hit") is None, "the layout gone from the bar")
    check(True, "with one layout again the bar shows none")
    s.until(lambda: not osd_shown(s), "the display to go", timeout=8)
    check(host is None or host_pid(s, "victi-host") == host, "the bar's host lived through it all")


def outputs(s):
    """Two outputs: the bar on each, what shows by itself on the primary one
    (not the focused one), what is summoned where the pointer is (here on the
    primary one too; `pointer_outputs` moves it), what a bar opens on that
    bar's own."""
    BAR = "victi-bar-HEADLESS-1"
    NOTES = "victi-notifications"
    s.msg("notifications", "clear")
    s.until(lambda: s.layer(NOTES) is None, "no notification")
    before = {o["name"] for o in s.state()["outputs"]}
    s.debug("output-add 1280x720+1280+0")
    s.until(lambda: len(s.state()["outputs"]) == 2, "a second output")
    second = next(o["name"] for o in s.state()["outputs"] if o["name"] not in before)
    bar2 = f"victi-bar-{second}"
    s.until(lambda: s.on_output(bar2) == second, "a bar on the second output", timeout=60)
    s.until(lambda: s.zone(bar2, name="session_hit") is not None, "the second bar laid out", timeout=60)
    check(s.on_output(BAR) == "HEADLESS-1", "a bar on every output")
    primary = [o["name"] for o in s.metator_state()["outputs"] if o.get("primary")]
    check(primary == ["HEADLESS-1"], f"metator says the output at the origin is primary ({primary})")
    # The pointer on the primary output: metator hears it with the update
    # that moves the focus.
    s.pointer(640, 360)
    s.wm_action("focus-output", second)
    s.until(lambda: next(o for o in s.metator_state()["outputs"] if o["name"] == second)["focused"], "the second output focused")
    s.until(lambda: next(o for o in s.metator_state()["outputs"] if o["name"] == "HEADLESS-1").get("pointer") is True,
            "metator to say the pointer is on the primary output")

    # The on-screen display and a notification: the primary output, though
    # the other has the focus; the launcher, the session menu and the
    # clipboard history: where the pointer is, not where the focus is.
    s.msg("osd", "caps", "on")
    s.until(lambda: osd_where(s) is not None, "the on-screen display")
    check(osd_where(s) == "HEADLESS-1", f"the on-screen display on the primary output ({osd_where(s)})")
    subprocess.run(["notify-send", "-a", "Mail", "Where does it go?", "On the primary output"], env=s.env, timeout=10)
    s.until(lambda: s.on_output(NOTES) is not None, "the popup")
    check(s.on_output(NOTES) == "HEADLESS-1", f"a notification popup on the primary output ({s.on_output(NOTES)})")
    s.msg("notifications", "clear")
    s.until(lambda: s.layer(NOTES) is None, "the popup gone")
    s.msg("launcher", "open")
    s.until(lambda: s.on_output("victi-launcher") is not None, "the launcher")
    check(s.on_output("victi-launcher") == "HEADLESS-1", f"the launcher where the pointer is, not on the focused output ({s.on_output('victi-launcher')})")
    s.msg("launcher", "close")
    s.until(lambda: s.layer("victi-launcher") is None, "the launcher closed")
    s.msg("launcher", "open", second)
    s.until(lambda: s.on_output("victi-launcher") is not None, "the launcher again")
    check(s.on_output("victi-launcher") == second, f"`msg launcher open {second}` opens it there")
    s.msg("launcher", "close")
    s.until(lambda: s.layer("victi-launcher") is None, "the launcher closed")
    s.msg("session")
    s.until(lambda: s.on_output(MENU) is not None, "the session menu")
    check(s.on_output(MENU) == "HEADLESS-1", f"the session menu where the pointer is ({s.on_output(MENU)})")
    s.msg("session", "close")
    s.until(lambda: s.layer(MENU) is None, "the menu closed")
    s.msg("clipboard")
    s.until(lambda: s.on_output(CLIP) is not None, "the clipboard history")
    check(s.on_output(CLIP) == "HEADLESS-1", f"the clipboard history where the pointer is ({s.on_output(CLIP)})")
    s.msg("clipboard", "close")
    s.until(lambda: s.layer(CLIP) is None, "the picker closed")

    # Pressed on the second output's bar: there.
    layer2 = s.layer(bar2)
    origin2 = (layer2["rect"][0], layer2["rect"][1])
    s.click(*centre(s.still_zone(bar2, name="session_hit")["box"], origin2))
    s.until(lambda: s.on_output(MENU) is not None, "the session menu from the second bar")
    check(s.on_output(MENU) == second, f"the second bar's power button opens the menu on that output ({s.on_output(MENU)})")
    s.msg("session", "close")
    s.until(lambda: s.layer(MENU) is None, "the menu closed")
    s.click(*centre(s.still_zone(bar2, name="bell_hit")["box"], origin2))
    s.until(lambda: s.on_output(NOTES + ".centre") is not None, "the centre from the second bar's bell")
    check(s.on_output(NOTES + ".centre") == second, f"its bell opens the centre on that output ({s.on_output(NOTES + '.centre')})")
    s.msg("notifications", "centre")
    s.until(lambda: s.layer(NOTES + ".centre") is None, "the centre closed")
    # Back on the first output; an action (any) starts the update that tells metator.
    s.pointer(640, 360)
    s.wm_action("focus-output", second)
    s.until(lambda: next(o for o in s.metator_state()["outputs"] if o["name"] == "HEADLESS-1").get("pointer") is True,
            "metator to hear the pointer back on the first output")
    s.msg("notifications", "centre")
    s.until(lambda: s.on_output(NOTES + ".centre") is not None, "the centre from msg")
    check(s.on_output(NOTES + ".centre") == "HEADLESS-1", "`msg notifications centre` opens it where the pointer is")
    s.msg("notifications", "centre")
    s.until(lambda: s.layer(NOTES + ".centre") is None, "the centre closed")

    # limen.toml marks the second output primary: what shows next goes there.
    s.say(OSD, "emit hide_now")
    s.until(lambda: not osd_shown(s), "the display gone", timeout=8)
    s.write_config("limen.toml", LIMEN_TOML + f'\n[[output]]\nname = "{second}"\nprimary = true\n')
    s.until(lambda: [o["name"] for o in s.metator_state()["outputs"] if o.get("primary")] == [second], "metator to say the second is primary")
    s.wm_action("focus-output", "HEADLESS-1")
    s.until(lambda: s.metator_state()["outputs"][0]["focused"] is True, "the first output focused")
    s.msg("osd", "caps", "off")
    s.until(lambda: osd_where(s) is not None, "the on-screen display")
    check(osd_where(s) == second, f"with limen.toml's primary output, the display goes there ({osd_where(s)})")
    s.say(OSD, "emit hide_now")
    s.until(lambda: not osd_shown(s), "the display gone", timeout=8)

    s.write_config("limen.toml", LIMEN_TOML)
    s.until(lambda: [o["name"] for o in s.metator_state()["outputs"] if o.get("primary")] == ["HEADLESS-1"], "the first primary again")
    s.debug(f"output-remove {second}")
    s.until(lambda: len(s.state()["outputs"]) == 1, "the second output gone")
    s.until(lambda: s.layer(bar2) is None, "its bar gone")
    s.msg("notifications", "clear")


def edge_presses(s, prefix):
    """Every edge of every window whose app id starts with `prefix`, pressed
    as limen would deliver it (its debug `under X Y`, the pointer not
    moved): three points along each side, 3 px in. What gets each press
    that is not the window (a bar, a dock, a shell's surface): (bad, n)."""
    bad, n = [], 0
    for w in s.metator_state()["windows"]:
        if not w["app_id"].startswith(prefix) or not w.get("rect"):
            continue
        x, y, ww, hh = w["rect"]
        for f in (0.1, 0.5, 0.9):
            for px, py in ((x + ww * f, y + 3), (x + ww * f, y + hh - 3), (x + 3, y + hh * f), (x + ww - 3, y + hh * f)):
                n += 1
                u = s.debug(f"under {px:.0f} {py:.0f}")["under"]
                if not u or ("window" not in u and "decoration" not in u):
                    bad.append((w["app_id"], round(px), round(py), u))
    return bad, n


def windows_clear_of_the_bar(s):
    """Windows on every side of the output, in every mode: each edge of
    them takes its own presses, none under VictiDE's bar or dock (found in
    daily use, 2026-12-07: windows flush against the bars, parts that
    could not be clicked)."""
    for i in range(3):
        s.window(f"edges{i}", "2f4f8f")
    for mode in ("scrolling", "tiling", "stacking"):
        s.wm_action("set-mode", mode)
        s.settle()
        time.sleep(1)
        # A notification card of an earlier check lies over the windows by
        # design while it is shown; the bar's and the dock's room is what is
        # pressed for.
        s.until(lambda: s.layer("victi-notifications") is None, "no notification card", timeout=60)
        bad, n = edge_presses(s, "edges")
        s.shot(f"6-victide-{mode}")
        check(n >= 12 and not bad, f"[{mode}] every edge of every window takes its own presses ({len(bad)}/{n}: {bad[:4]})")
    s.wm_action("set-mode", "scrolling")
    for w in s.metator_state()["windows"]:
        if w["app_id"].startswith("edges"):
            s.wm_action("close-window", w["id"])
    s.until(lambda: not any(w["app_id"].startswith("edges") for w in s.windows()), "the windows closed")


def window_output(s, app_id, exclude=()):
    """The output a window of `app_id` is on (by the middle of its box), or None."""
    ms = s.metator_state()
    for w in ms["windows"]:
        if w["app_id"] != app_id or w["id"] in exclude or not w.get("rect"):
            continue
        x, y = w["rect"][0] + w["rect"][2] / 2, w["rect"][1] + w["rect"][3] / 2
        for o in ms["outputs"]:
            ox, oy, ow, oh = o["rect"]
            if ox <= x < ox + ow and oy <= y < oy + oh:
                return o["name"]
    return None


def pointer_outputs(s):
    """What a person summons opens on the output the pointer is on, not on
    the one with the keyboard focus nor the primary one: the launcher, the
    session menu, the clipboard history, the notification centre and the
    screenshot tool, from victi-config's default keys (limen tells metator
    where the pointer is with the key's own update; metator starts
    `victi-shell msg …`) and from `msg`. The launcher opened that way takes
    the keyboard from a window on the other output. What appears by itself
    stays on the primary output; `msg launcher open OUTPUT` still wins."""
    NOTES = "victi-notifications"
    LAUNCHER = "victi-launcher"
    # metator's default bindings start `victi-shell` from its PATH.
    link = os.path.join(s.rt, "bin", "victi-shell")
    if not os.path.lexists(link):
        os.symlink(s.shell, link)
    s.msg("notifications", "clear")
    s.until(lambda: s.layer(NOTES) is None, "no notification")
    before = {o["name"] for o in s.state()["outputs"]}
    s.debug("output-add 1280x720+1280+0")
    s.until(lambda: len(s.state()["outputs"]) == 2, "a second output")
    second = next(o["name"] for o in s.state()["outputs"] if o["name"] not in before)
    bar2 = f"victi-bar-{second}"
    s.until(lambda: s.on_output(bar2) == second, "a bar on the second output", timeout=60)
    first_at, second_at = (640, 360), (1280 + 640, 360)

    def pointer_on(name):
        return next((o for o in s.metator_state()["outputs"] if o["name"] == name), {}).get("pointer") is True

    # A window on the first output has the keyboard.
    s.pointer(*first_at)
    s.wm_action("focus-output", "HEADLESS-1")
    s.window("ptrfocus", "3a6ea5")
    s.until(lambda: (s.metator_state().get("focus") or {}).get("app_id") == "ptrfocus", "the window focused")
    check(s.metator_state()["focus"]["output"] == "HEADLESS-1", "the focused window is on the first output")

    def summoned(keys, namespace, what, close):
        s.chord(*keys)
        s.until(lambda: s.on_output(namespace) is not None, what)
        got = s.on_output(namespace)
        close()
        s.until(lambda: s.layer(namespace) is None, f"{what} closed")
        return got

    # Pointer on the second output, focus on the first: Super+D there, and typing goes to it.
    s.pointer(*second_at)
    s.chord("LeftMeta", "d")
    s.until(lambda: s.on_output(LAUNCHER) is not None, "the launcher from Super+D")
    check(pointer_on(second), "metator says the pointer is on the second output (from the key's update)")
    check(s.on_output(LAUNCHER) == second,
          f"Super+D opens the launcher on the pointer's output, not the focused one ({s.on_output(LAUNCHER)})")
    s.keyboard_on(LAUNCHER, "the launcher with the keyboard")
    s.type("stub")
    s.until(lambda: s.get(LAUNCHER, "searching") == "true" and s.get(LAUNCHER, "matched") not in ("", "0"),
            "what is typed to reach the launcher")
    check(True, "the launcher on the pointer's output takes the keyboard from the window on the other one")
    s.shot("5-launcher-on-the-pointer-s-output")
    # What it starts opens there too, not on the output the keyboard was on
    # (found in daily use, 2026-12-07: programs opened on the other monitor).
    before_ids = {w["id"] for w in s.windows() if w["app_id"] == "launched"}
    s.key("Return")
    s.until(lambda: any(w["app_id"] == "launched" and w["id"] not in before_ids for w in s.windows()),
            "the entry chosen on the second output to start a window")
    s.until(lambda: s.layer(LAUNCHER) is None, "the launcher to close")
    new_w = next(w for w in s.metator_state()["windows"] if w["app_id"] == "launched" and w["id"] not in before_ids)
    s.until(lambda: window_output(s, "launched", before_ids) is not None, "the launched window placed")
    s.settle()
    s.shot("5-launched-on-the-pointer-s-output")
    got = window_output(s, "launched", before_ids)
    check(got == second, f"what the launcher on the second output starts opens there ({got})")
    s.wm_action("close-window", new_w["id"])
    s.until(lambda: all(w["id"] != new_w["id"] for w in s.windows()), "the launched window closed")
    s.wm_action("focus-output", "HEADLESS-1")

    # Back on the first output: there.
    s.pointer(*first_at)
    got = summoned(("LeftMeta", "d"), LAUNCHER, "the launcher on the first output",
                   lambda: s.msg("launcher", "close"))
    check(got == "HEADLESS-1", f"with the pointer back on the first output, Super+D opens it there ({got})")

    # The others from their keys, the pointer on the second output.
    s.pointer(*second_at)
    got = summoned(("LeftMeta", "Escape"), MENU, "the session menu from Super+Escape",
                   lambda: s.msg("session", "close"))
    check(got == second, f"Super+Escape opens the session menu on the pointer's output ({got})")
    got = summoned(("LeftMeta", "v"), CLIP, "the clipboard history from Super+V",
                   lambda: s.msg("clipboard", "close"))
    check(got == second, f"Super+V opens the clipboard history on the pointer's output ({got})")
    got = summoned(("LeftMeta", "n"), NOTES + ".centre", "the centre from Super+N",
                   lambda: s.msg("notifications", "centre"))
    check(got == second, f"Super+N opens the notification centre on the pointer's output ({got})")
    s.chord("LeftMeta", "LeftShift", "s")
    s.until(lambda: s.on_output(SHOT) is not None, "the screenshot tool from Super+Shift+S")
    got = s.on_output(SHOT)
    s.keyboard_on(SHOT, "the screenshot tool with the keyboard")
    s.key("Escape")
    s.until(lambda: s.layer(SHOT) is None, "Escape to close the screenshot tool")
    check(got == second, f"Super+Shift+S starts the screenshot tool on the pointer's output ({got})")

    # `msg` goes where metator last heard the pointer: still the second output.
    for words, namespace, close in (
        (("launcher", "open"), LAUNCHER, ("launcher", "close")),
        (("session",), MENU, ("session", "close")),
        (("clipboard",), CLIP, ("clipboard", "close")),
    ):
        s.msg(*words)
        s.until(lambda: s.on_output(namespace) is not None, f"msg {' '.join(words)}")
        got = s.on_output(namespace)
        s.msg(*close)
        s.until(lambda: s.layer(namespace) is None, f"msg {' '.join(close)}")
        check(got == second, f"`msg {' '.join(words)}` opens it on the pointer's output ({got})")

    # A named output wins over the pointer.
    s.msg("launcher", "open", "HEADLESS-1")
    s.until(lambda: s.on_output(LAUNCHER) is not None, "the launcher on a named output")
    check(s.on_output(LAUNCHER) == "HEADLESS-1", f"`msg launcher open HEADLESS-1` opens it there, not where the pointer is ({s.on_output(LAUNCHER)})")
    s.msg("launcher", "close")
    s.until(lambda: s.layer(LAUNCHER) is None, "the launcher closed")

    # What appears by itself: the primary output, whatever the pointer does.
    s.msg("osd", "caps", "on")
    s.until(lambda: osd_where(s) is not None, "the on-screen display")
    check(osd_where(s) == "HEADLESS-1", f"the on-screen display stays on the primary output ({osd_where(s)})")
    subprocess.run(["notify-send", "-a", "Mail", "Where does it go?", "The primary output"], env=s.env, timeout=10)
    s.until(lambda: s.on_output(NOTES) is not None, "the popup")
    check(s.on_output(NOTES) == "HEADLESS-1", f"a notification popup stays on the primary output ({s.on_output(NOTES)})")
    s.msg("notifications", "clear")
    s.until(lambda: s.layer(NOTES) is None, "the popup gone")
    s.say(OSD, "emit hide_now")
    s.until(lambda: not osd_shown(s), "the display gone", timeout=8)

    for name, p in s.procs:
        if name == "stub-ptrfocus" and p.poll() is None:
            p.terminate()
            p.wait(5)
    s.until(lambda: not any(w["app_id"] == "ptrfocus" for w in s.windows()), "the window gone")
    s.pointer(*first_at)
    s.debug(f"output-remove {second}")
    s.until(lambda: len(s.state()["outputs"]) == 1, "the second output gone")
    s.until(lambda: s.layer(bar2) is None, "its bar gone")
    os.remove(link)


LAUNCH_MODES = ("scrolling", "tiling", "stacking")


def new_window(s, app, before, what, timeout=30):
    """The window of `app` that is not one of `before` (ids), once metator
    has placed it: its entry in metator's state."""
    def placed():
        return next((w for w in s.metator_state()["windows"]
                     if w["app_id"] == app and w["id"] not in before and w.get("rect")), None)
    s.until(lambda: placed() is not None, what, timeout=timeout)
    s.settle()
    return placed()


def window_ids(s, app):
    return {w["id"] for w in s.metator_state()["windows"] if w["app_id"] == app}


def close_window(s, w):
    s.wm_action("close-window", w["id"])
    s.until(lambda: all(x["id"] != w["id"] for x in s.metator_state()["windows"]), f"{w['app_id']} closed")


def shown_on(s, w, output):
    """Whether window `w` (metator's entry) is on `output`, on the workspace
    that output shows, and on screen."""
    ms = s.metator_state()
    o = next((o for o in ms["outputs"] if o["name"] == output), None)
    if o is None:
        return False
    active = next((ws["id"] for ws in o["workspaces"] if ws["active"]), None)
    now = next((x for x in ms["windows"] if x["id"] == w["id"]), None)
    return now is not None and now["output"] == output and now["workspace_id"] == active and now["visible"]


def launch_output(s, look=False):
    """A program opens on the output it was started from, whichever output
    has the keyboard focus, the pointer or the primary role: the launcher's
    output (opened by its key with the pointer there), in every window mode,
    on an empty workspace, and when its window comes a moment later while
    the focus went back to the other output meanwhile; the same for what the
    dock of the second output starts. Two outputs of different sizes, the
    primary one with the focus. `look`: Vitreus applied (its launcher, run
    through `hyprctl dispatch exec`), else VictiDE's own shell (scaena's
    `apps.launch`). Pictures of both outputs as each window opens."""
    tag = "vitreus" if look else "victide"
    first = "HEADLESS-1"
    W, H = SIZE
    link = os.path.join(s.rt, "bin", "victi-shell")
    if not os.path.lexists(link):
        os.symlink(s.shell, link)
    before = {o["name"] for o in s.state()["outputs"]}
    if len(before) < 2:
        s.debug(f"output-add 1600x900+{W}+0")
        s.until(lambda: len(s.state()["outputs"]) == 2, "a second output")
    second = next(o["name"] for o in s.state()["outputs"] if o["name"] != first)
    rect2 = next(o["rect"] for o in s.metator_state()["outputs"] if o["name"] == second)
    first_at = (W // 2, H // 2)

    def shot(name):
        """Both outputs, one picture each."""
        for o in (first, second):
            s.debug(f"screenshot {os.path.join(s.out, f'{name}-{o}.png')} {o}")

    second_at = (rect2[0] + rect2[2] // 2, rect2[1] + rect2[3] // 2)
    if look:
        s.until(lambda: copy_on(s, second) is not None, "Vitreus's copy on the second output", timeout=90)
    else:
        s.until(lambda: s.on_output(f"victi-bar-{second}") == second, "a bar on the second output", timeout=60)
    primary = [o["name"] for o in s.metator_state()["outputs"] if o.get("primary")]
    check(primary == [first], f"the first output is the primary one ({primary})")

    # A window on the first output has the focus.
    s.pointer(*first_at)
    s.wm_action("focus-output", first)
    s.window("lo-anchor", "3a6ea5")
    anchor = next(w for w in s.metator_state()["windows"] if w["app_id"] == "lo-anchor")

    def on_anchor():
        """The anchor's middle, where it is now (other windows may share the
        first output, and the focus may follow the pointer)."""
        now = next(w for w in s.metator_state()["windows"] if w["id"] == anchor["id"])
        x, y, w, h = now["rect"][:4]
        return int(x + w / 2), int(y + h / 2)

    def focus_first():
        s.wm_action("focus-window", anchor["id"])
        s.pointer(*on_anchor())
        s.until(lambda: (s.metator_state().get("focus") or {}).get("app_id") == "lo-anchor", "the anchor window focused")

    def launcher_output():
        if look:
            if panel(s) != "launch":
                return None
            return copy_name(s, s.get(VITREUS, "panel_scr").split()[-1])
        return s.on_output("victi-launcher")

    def open_launcher():
        s.pointer(*second_at)
        time.sleep(0.3)
        s.chord("LeftMeta", "d")
        # Vitreus's launcher comes through metator's binding, victi-hypr and
        # its own scene: on a busy machine (a load of 50) more than 20 s.
        s.until(lambda: launcher_output() is not None, "the launcher from Super+D", timeout=60)
        time.sleep(1)
        # Read again for a while: under load one reading of the look's
        # facts came back without its output while the launcher was open
        # there (the picture shows it).
        deadline = time.time() + 10
        got = launcher_output()
        while got is None and time.time() < deadline:
            time.sleep(0.5)
            got = launcher_output()
        return got

    def start(query):
        if look:
            s.type(query)
        else:
            s.keyboard_on("victi-launcher", "the launcher with the keyboard")
            s.type(query)
        time.sleep(1.2)
        s.key("Return")

    for mode in LAUNCH_MODES:
        s.wm_action("set-mode", mode)
        focus_first()
        got = open_launcher()
        shot(f"lo-{tag}-{mode}-launcher")
        check(got == second, f"[{tag} {mode}] Super+D with the pointer on the second output opens the launcher there ({got})")
        ids = window_ids(s, "launched")
        start("stub window")
        w = new_window(s, "launched", ids, f"[{tag} {mode}] the entry chosen on the second output to start a window")
        shot(f"lo-{tag}-{mode}-launched")
        check(shown_on(s, w, second),
              f"[{tag} {mode}] what the launcher on the second output starts opens there, on its shown workspace ({w['output']})")
        close_window(s, w)

        # A window that comes a moment later, nothing else done meanwhile
        # (the launcher closed, the pointer left where it was).
        focus_first()
        got = open_launcher()
        ids = window_ids(s, "lo-late")
        start("latecomer")
        w = new_window(s, "lo-late", ids, f"[{tag} {mode}] the late window, left alone")
        shot(f"lo-{tag}-{mode}-late-alone")
        check(shown_on(s, w, second),
              f"[{tag} {mode}] a window that comes a moment after the launcher closed opens on the second output, where it was started ({w['output']})")
        close_window(s, w)

        # A window that comes a moment later, while the focus went back to
        # the first output.
        focus_first()
        got = open_launcher()
        ids = window_ids(s, "lo-late")
        start("latecomer")
        time.sleep(0.5)
        s.click(*on_anchor())
        s.until(lambda: (s.metator_state().get("focus") or {}).get("app_id") == "lo-anchor", "the focus back on the first output")
        w = new_window(s, "lo-late", ids, f"[{tag} {mode}] the late window")
        shot(f"lo-{tag}-{mode}-late")
        check(shown_on(s, w, second),
              f"[{tag} {mode}] a window that comes after the focus moved to the first output still opens on the second, where it was started ({w['output']})")
        close_window(s, w)

        if look:
            # Vitreus's launcher opened by its bar's search button on the
            # second output (what the button does: `panel_scr = screen.index;
            # panel = launch`), the pointer moved there without a key or a
            # click on a window, so the window manager heard last that it
            # was on the first output.
            focus_first()
            s.pointer(*second_at)
            time.sleep(0.3)
            heard = [o["name"] for o in s.metator_state()["outputs"] if o.get("pointer")]
            s.say(VITREUS, f"fact panel_scr {copy_on(s, second)}", "fact panel launch")
            s.until(lambda: launcher_output() is not None, "the launcher from its bar button", timeout=20)
            time.sleep(1)
            got = launcher_output()
            check(got == second, f"[{tag} {mode}] the second output's search button opens the launcher there ({got}; the pointer last heard on {heard})")
            ids = window_ids(s, "launched")
            start("stub window")
            w = new_window(s, "launched", ids, f"[{tag} {mode}] the entry chosen in the launcher opened by the button")
            shot(f"lo-{tag}-{mode}-button")
            check(shown_on(s, w, second),
                  f"[{tag} {mode}] what the launcher opened by the second output's button starts opens there ({w['output']})")
            close_window(s, w)
    s.wm_action("set-mode", "scrolling")

    if not look:
        # The dock of the second output starts what it holds there.
        s.write_config("shell.toml", SHELL_TOML + "[dock]\nhide = \"never\"\n")
        dock2 = f"victi-dock-{second}"
        s.until(lambda: s.on_output(dock2) == second, "a dock on the second output", timeout=60)
        s.msg("dock", "pin", "victi-dock-a")
        s.until(lambda: dock_item(s, "Dock A", dock2) is not None, "Dock A on the second output's dock", timeout=30)
        focus_first()
        ids = window_ids(s, "victi-dock-a")
        s.pointer(*second_at)
        time.sleep(0.4)
        _, box = dock_item(s, "Dock A", dock2)
        s.click(*centre(box, dock_origin(s, dock2)))
        w = new_window(s, "victi-dock-a", ids, f"[{tag}] Dock A from the second output's dock")
        shot(f"lo-{tag}-dock")
        check(shown_on(s, w, second), f"[{tag}] what the second output's dock starts opens there ({w['output']})")
        close_window(s, w)
        s.msg("dock", "unpin", "victi-dock-a")
        s.write_config("shell.toml", SHELL_TOML)
    close_window(s, anchor)


def copy_name(s, index):
    """The output a copy of Vitreus's scene is on (`screen.N.name`)."""
    try:
        i = int(float(index))
    except ValueError:
        return None
    name = s.get(VITREUS, f"screen.{i}.name").split()
    return name[-1] if name else None


def copy_on(s, output):
    """The index of Vitreus's copy on `output`, or None."""
    for i in range(4):
        if copy_name(s, i) == output:
            return i
    return None


def settings(s):
    NOTES = "victi-notifications"
    s.msg("notifications", "clear")
    s.until(lambda: s.layer(NOTES) is None, "no notification")
    # Not installed: the order says so, and so does a notification; the shell goes on.
    r = subprocess.run([s.shell, "msg", "settings"], env=s.env, capture_output=True, text=True, timeout=10)
    check(r.returncode != 0 and "victi-settings is not installed" in r.stderr,
          f"without victi-settings, `msg settings` fails and says why on stderr ({r.returncode}, {r.stderr.strip()!r})")
    s.until(lambda: s.says(NOTES, "Settings could not be opened"), "a notification saying so")
    check(s.says(NOTES, "not installed"), "and a notification says so")
    check("pid" in s.msg("status"), "the shell goes on")
    s.msg("notifications", "clear")

    # Installed (a stand-in that writes down how it was run).
    s.stand_in("victi-settings", f'echo "$@" >> {s.rt}/victi-settings.ran')
    s.msg("settings", "keyboard")
    s.until(lambda: s.ran("victi-settings") == ["--page keyboard"], "victi-settings started on its page")
    check(True, "`msg settings keyboard` starts victi-settings --page keyboard")

    # The session menu's Settings tile: a press, then Enter after Left from Lock.
    s.msg("session")
    s.keyboard_on(MENU, "the session menu")
    s.until(lambda: s.zone(MENU, label="Settings") is not None, "a Settings tile")
    tile, lock = s.zone(MENU, label="Settings"), s.zone(MENU, label="Lock")
    check(tile["box"][0] < lock["box"][0], "Settings comes first in the row, before Lock")
    s.settle()
    s.shot("settings-01-session-menu")
    audit(s, MENU, "the session menu with Settings")
    s.click(*centre(tile["box"]))
    s.until(lambda: len(s.ran("victi-settings")) == 2, "the tile to start victi-settings")
    s.until(lambda: s.layer(MENU) is None, "the menu to close")
    check(s.ran("victi-settings")[1] == "", "the session menu's Settings starts victi-settings, and the menu closes")
    # The pointer off the tiles: one under it would be chosen as the menu opens.
    s.pointer(20, 700)
    s.msg("session")
    s.keyboard_on(MENU, "the session menu again")
    s.key("Left")
    s.until(lambda: float(s.get(MENU, "sel")) == 6, "Left from Lock to Settings")
    s.key("Return")
    s.until(lambda: len(s.ran("victi-settings")) == 3, "Enter on Settings")
    s.until(lambda: s.layer(MENU) is None, "the menu to close")
    check(True, "Settings is reached from the keyboard (Left from Lock, Enter)")

    # One that stops at once with an error (a page it does not know): a notification.
    s.stand_in("victi-settings", "echo \"victi-settings: no page called '$2'\" >&2; exit 2")
    s.msg("settings", "nowhere")
    s.until(lambda: s.says(NOTES, "stopped at once"), "a notification that it did not open")
    check(True, "victi-settings stopping at once with an error is said in a notification")
    s.msg("notifications", "clear")

    # Missing again, from the menu: its card says why.
    s.stand_in("victi-settings", None)
    s.msg("session")
    s.keyboard_on(MENU, "the session menu")
    s.click(*centre(s.zone(MENU, label="Settings")["box"]))
    s.until(lambda: text_of(s, MENU, "stage") == "failed", "the menu to say it did not work")
    check("not installed" in text_of(s, MENU, "card.body"), f"the card says why ({text_of(s, MENU, 'card.body')!r})")
    s.settle()
    s.shot("settings-02-missing")
    s.key("Escape")
    s.key("Escape")
    s.until(lambda: s.layer(MENU) is None, "the menu closed")
    s.msg("notifications", "clear")


def session_countdown(s, seconds):
    """The session menu's countdown set to `seconds` (`[session] countdown`,
    the shell's own knob; None: the scene's own ten seconds), waited for
    until the menu runs from the copy that has it. A step that has to act
    within the countdown (Escape after a picture of it) is then not a race
    with how slow the host draws, and one that waits for it to run out does
    not wait ten seconds."""
    extra = f"[session]\ncountdown = {seconds}\n" if seconds else ""
    s.write_config("shell.toml", SHELL_TOML + extra)

    def ready():
        lines = [l for l in s.msg("status").splitlines() if "/session/session.scn" in l]
        if seconds:
            return bool(lines) and all(re.search(rf"scenes-tuned-\d+-{seconds}-", l) for l in lines)
        return not any("scenes-tuned-" in l for l in lines)

    s.until(ready, f"the session menu with a countdown of {seconds or 'its own'} seconds", timeout=60)


def session(s):
    BAR = "victi-bar-HEADLESS-1"
    power = s.still_zone(BAR, name="session_hit")
    check(power is not None, "the bar has a power button")
    host = host_pid(s, "victi-host")
    s.click(*centre(power["box"]))
    s.keyboard_on(MENU, "the session menu with the keyboard")
    # The pointer rests on the power button, past the 500 ms of its tooltip:
    # the keys still go to the menu (a tooltip never grabs, and limen refuses
    # popup grabs while a layer surface has the keyboard exclusively).
    time.sleep(1.2)
    check((s.layer(MENU) or {}).get("focused") is True,
          f"the menu keeps the keyboard while the pointer rests on the power button (tooltip {s.get(BAR, 'tip_open')})")
    s.until(lambda: s.get(MENU, "can.reboot") == "true", "what logind allows")
    check(s.get(MENU, "can.hibernate") == "false" and s.zone(MENU, label="Hibernate") is None,
          "hibernate is not offered where logind says it cannot be done")
    check(s.get(MENU, "can.logout") == "true", "log out is offered under a session launcher")
    s.settle()
    s.shot("session-01-menu")
    s.dump("session", MENU)
    audit(s, MENU, "the session menu")
    # From the keyboard: Lock, Log out, Suspend (a key at a time, each seen
    # before the next: on a busy machine a second Right pressed at once was
    # once not seen as a move).
    s.key("Right")
    s.until(lambda: float(s.get(MENU, "sel")) == 1, "Log out chosen")
    s.key("Right")
    s.until(lambda: float(s.get(MENU, "sel")) == 2, "Suspend chosen")
    s.key("Return")
    s.until(lambda: "call Suspend true" in s.logind_lines, "logind asked to suspend (interactive)")
    s.until(lambda: s.layer(MENU) is None, "the menu to close")
    check(True, "Right, Right, Enter suspends through logind, and the menu closes")
    check(host is None or host_pid(s, "victi-host") == host, "the bar's host lived through the power button's press and tooltip")

    # Restart: a block inhibitor stands in the way; the menu says who. The
    # countdown is long here (the real one is ten seconds): its picture and
    # the Escape after it take what the host takes, never past it.
    session_countdown(s, 300)
    s.msg("session", "reboot")
    s.until(lambda: text_of(s, MENU, "stage") == "blocked", "the restart to be held back")
    s.until(lambda: any("Firefox" in (z.get("label") or "") and "Playing video" in (z.get("label") or "")
                        for p in s.describe(MENU) for z in p.get("nodes", [])), "who holds it back, and why")
    check(True, "it says who holds it back and why (Firefox — Playing video)")
    s.settle()
    s.shot("session-02-blocked")
    s.click(*centre(s.zone(MENU, label="Restart anyway")["box"]))
    s.until(lambda: text_of(s, MENU, "stage") == "confirm", "the countdown")
    s.settle()
    s.shot("session-03-countdown")
    left = int(float(s.get(MENU, "left")))
    s.keyboard_on(MENU, "the menu with the keyboard")
    s.key("Escape")
    s.until(lambda: text_of(s, MENU, "stage") == "menu", "Escape to cancel it")
    time.sleep(1.2)
    check(not any(l.startswith("call Reboot") for l in s.logind_lines) and 0 < left <= 300,
          "Escape cancels the countdown: nothing is done")
    s.key("Escape")
    s.until(lambda: s.layer(MENU) is None, "the menu closed before its countdown changes")
    # Running out: a short one, waited for.
    session_countdown(s, 2)
    s.msg("session", "reboot")
    s.until(lambda: text_of(s, MENU, "stage") == "blocked", "held back again")
    s.click(*centre(s.zone(MENU, label="Restart anyway")["box"]))
    s.until(lambda: "call Reboot true" in s.logind_lines, "the countdown to run out and restart", timeout=20)
    check(True, "the countdown runs out and logind is asked to restart, past the inhibitor")
    s.until(lambda: s.layer(MENU) is None, "the menu to close")
    session_countdown(s, None)

    # Power off: Enter acts at once.
    s.msg("session", "poweroff")
    s.until(lambda: text_of(s, MENU, "stage") == "blocked", "power off held back")
    s.click(*centre(s.zone(MENU, label="Power off anyway")["box"]))
    s.until(lambda: text_of(s, MENU, "stage") == "confirm", "the countdown")
    s.keyboard_on(MENU, "the menu with the keyboard")
    s.key("Return")
    s.until(lambda: "call PowerOff true" in s.logind_lines, "Enter to power off now")
    check(True, "Enter on the countdown powers off now")
    s.until(lambda: s.layer(MENU) is None, "the menu to close")

    # Lock.
    s.msg("session", "lock")
    s.until(lambda: len(s.ran("victi-lock")) == 1, "the lock program to run")
    check(True, "lock runs victi-lock")


def logout(s):
    s.msg("session", "logout")
    s.until(lambda: text_of(s, MENU, "stage") == "confirm", "log out asks with a countdown")
    s.keyboard_on(MENU, "the menu with the keyboard")
    s.key("Return")
    s.until(lambda: s.launcher.poll() is not None, "the session launcher to be told to end")
    check(s.launcher.returncode == -signal.SIGTERM, "log out sends SIGTERM to the session launcher")
    # The menu fades out; what follows must not see it half closed.
    s.until(lambda: s.layer(MENU) is None, "the session menu to close")


def screenshot(s):
    folder = os.path.join(s.rt, "pictures", "Screenshots")
    # Earlier screenshots' cards would offer their own Copy path.
    s.msg("notifications", "clear")
    s.until(lambda: s.layer("victi-notifications") is None, "no notification")
    reference = s.shot("shot-00-reference")
    path = s.msg("screenshot", "output")
    check(os.path.dirname(path) == folder and png_size(path) == (1280, 720), f"the output, saved to the pictures folder ({path})")
    same = [near(s.pixel(path, x, y), s.pixel(reference, x, y), 2) for x, y in [(100, 300), (700, 500), (1200, 650), (400, 600)]]
    check(all(same), f"what was on screen, pixel for pixel ({same})")
    s.until(lambda: s.zone("victi-notifications", label="Copy path") is not None, "a notification with its actions")
    check(s.zone("victi-notifications", label="Open") is not None, "it offers Open and Copy path")
    s.until(lambda: "image/png" in s.wl("wl-paste", "--list-types").decode(), "the screenshot on the clipboard")
    check(True, "the screenshot is on the clipboard as a PNG")
    s.settle()
    # Pressed as a hand would through the scene (a click can land while the
    # cards still glide into place).
    s.say("victi-notifications", f"press {s.zone('victi-notifications', label='Copy path')['name']}")
    s.until(lambda: s.wl("wl-paste", "--no-newline").decode(errors="replace") == path, "Copy path to put the path on the clipboard")
    check(True, "Copy path puts the path on the clipboard")

    # A region, dragged.
    count = len(os.listdir(folder))
    s.msg("screenshot", "region")
    s.keyboard_on(SHOT, "the screenshot tool with the keyboard")
    s.settle()
    s.shot("shot-01-region-start")
    s.dump("screenshot", SHOT)
    audit(s, SHOT, "the screenshot tool")
    s.pointer(200, 150)
    time.sleep(0.2)
    s.debug(f"button {BTN_LEFT} press")
    for x, y in [(260, 200), (400, 300), (520, 390)]:
        s.pointer(x, y)
        time.sleep(0.05)
    s.debug(f"button {BTN_LEFT} release")
    s.until(lambda: s.get(SHOT, "has_sel") == "true", "a region chosen")
    s.settle()
    s.shot("shot-02-region")
    s.key("Return")
    s.until(lambda: len(os.listdir(folder)) == count + 1, "the region saved")
    newest = max((os.path.join(folder, f) for f in os.listdir(folder)), key=os.path.getmtime)
    check(png_size(newest) == (320, 240), f"the dragged region, at its size ({png_size(newest)})")
    check(near(s.pixel(newest, 10, 10), s.pixel(reference, 210, 160), 2) and near(s.pixel(newest, 300, 200), s.pixel(reference, 500, 350), 2),
          "cut from the frozen screen")
    s.until(lambda: s.layer(SHOT) is None, "the tool to close")

    # A region from the keyboard alone.
    count = len(os.listdir(folder))
    s.msg("screenshot", "region")
    s.keyboard_on(SHOT, "the tool again")
    s.key("Right")
    s.until(lambda: s.get(SHOT, "has_sel") == "true", "a region from the keyboard")
    for _ in range(4):
        s.chord("LeftCtrl", "Right")
        time.sleep(0.05)
    s.chord("LeftShift", "Down")
    s.until(lambda: float(s.get(SHOT, "by")) == 550, "the region resized and moved")
    s.key("Return")
    s.until(lambda: len(os.listdir(folder)) == count + 1, "the keyboard's region saved")
    newest = max((os.path.join(folder, f) for f in os.listdir(folder)), key=os.path.getmtime)
    check(png_size(newest) == (644, 360), f"an arrow makes a region in the middle, Ctrl+arrows resize it, Shift+arrows move it ({png_size(newest)})")

    # Escape cancels.
    count = len(os.listdir(folder))
    s.msg("screenshot", "region")
    s.keyboard_on(SHOT, "the tool again, with the keyboard")
    s.key("Escape")
    s.until(lambda: s.layer(SHOT) is None, "Escape to close it")
    time.sleep(0.5)
    check(len(os.listdir(folder)) == count, "Escape cancels: nothing saved")

    # A window: picked where metator says it is (or from the list, without that).
    s.msg("notifications", "clear")
    s.until(lambda: s.layer("victi-notifications") is None, "no notification")
    count = len(os.listdir(folder))
    s.msg("screenshot", "window")
    s.until(lambda: text_of(s, SHOT, "shot.mode") == "window" and s.layer(SHOT) is not None, "the window list")
    s.until(lambda: any("editor" in (z.get("label") or "") for z in _zones(s, SHOT)), "the windows listed")
    s.settle()
    s.shot("shot-03-window-list")
    row = next(z for z in _zones(s, SHOT) if "editor" in (z.get("label") or ""))
    s.click(*centre(row["box"]))
    s.until(lambda: len(os.listdir(folder)) == count + 1, "the window saved")
    newest = max((os.path.join(folder, f) for f in os.listdir(folder)), key=os.path.getmtime)
    editor = next(w for w in s.windows() if w["app_id"] == "editor")
    w, h = png_size(newest)
    check(near(s.pixel(newest, w // 2, h // 2), (0x1e, 0x21, 0x27), 3), f"the window alone, as its client drew it ({w} × {h}, {editor.get('content')})")
    if s.get(SHOT, "shot.geometry") == "true":
        # From the keyboard: the focused window is lit first, Enter takes it.
        s.until(lambda: s.layer(SHOT) is None, "the tool closed")
        count = len(os.listdir(folder))
        focused = s.metator_state()["focus"]["app_id"]
        # The pointer off every window: a window under it would be lit instead.
        s.pointer(640, 20)
        s.msg("screenshot", "window")
        s.keyboard_on(SHOT, "the tool with the keyboard")
        s.key("Return")
        s.until(lambda: len(os.listdir(folder)) == count + 1, "the focused window saved")
        newest = max((os.path.join(folder, f) for f in os.listdir(folder)), key=os.path.getmtime)
        w, h = png_size(newest)
        want = {"paper": (0xf3, 0xf1, 0xec), "editor": (0x1e, 0x21, 0x27)}.get(focused)
        check(want is None or near(s.pixel(newest, w // 2, h // 2), want, 3),
              f"with metator's window places, Enter takes the focused window ({focused}, {w} × {h})")
    else:
        print("  NOT TESTED: picking a window where it is (metator gave no window places)", flush=True)

    # Open, from a notification: xdg-open is run with the file.
    s.until(lambda: s.zone("victi-notifications", label="Open") is not None, "a notification to open")
    s.settle()
    s.say("victi-notifications", f"press {s.zone('victi-notifications', label='Open')['name']}")
    s.until(lambda: any(newest in l for l in s.ran("xdg-open")), "Open to run xdg-open with the file")
    check(True, "Open opens the screenshot (xdg-open)")
    subprocess.run([s.scaena, "--say", "victi-notifications", "emit clear_all"], env=s.env, capture_output=True, timeout=10)


def _zones(s, scene):
    out = []

    def walk(nodes):
        for n in nodes:
            if n.get("role") not in (None, "text"):
                out.append(n)
            walk(n.get("children", []))
    for p in s.describe(scene):
        walk(p.get("nodes", []))
    return out


def now_playing(s):
    """The bar's now-playing element (modules/nowplaying.scn) against a small
    MPRIS player of the test's own (np_player.py): nothing while nothing
    plays; while it plays, its title in the clock's island, before the time,
    scrolling within its width; a press pauses it (MPRIS PlayPause) and it
    stays, still; pressed again it plays; paused elsewhere it goes; the
    right button asks for nothing while the full-screen player is not
    installed (`player.ok`)."""
    import threading
    BAR = "victi-bar-HEADLESS-1"
    log = open(os.path.join(s.out, "np-player.log"), "w")
    p = subprocess.Popen([sys.executable, os.path.join(HERE, "np_player.py"),
                          "A Song Whose Title Is Far Too Long For The Bar", "The Testers"],
                         env=s.env, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=log, text=True)
    s.procs.append(("np-player", p))
    lines = []
    threading.Thread(target=lambda: [lines.append(l.strip()) for l in p.stdout], daemon=True).start()

    def order(words):
        p.stdin.write(words + "\n")
        p.stdin.flush()

    s.until(lambda: "ready" in lines, "the test's player on the bus")
    time.sleep(1.0)
    check(s.get(BAR, "np.on") == "false" and s.zone(BAR, name="np_hit") is None,
          "a player that does not play: no now-playing element")
    order("play")
    s.until(lambda: s.get(BAR, "np.on") == "true", "the now-playing element while it plays")
    np = s.still_zone(BAR, name="np_hit")
    clock = s.still_zone(BAR, name="clock_hit")
    check(np is not None and "A Song Whose Title" in np.get("label", "") and "The Testers" in np.get("label", ""),
          f"it says what plays ({np and np.get('label')})")
    check(np is not None and clock is not None and np["box"][0] + np["box"][2] <= clock["box"][0]
          and clock["box"][0] - (np["box"][0] + np["box"][2]) < 24,
          f"in the clock's island, before the time ({np and np['box']}, {clock and clock['box']})")
    s.settle()
    s.shot("e2e-04c-now-playing")
    a = float(s.get(BAR, "np_roll") or 0)
    time.sleep(1.0)
    b = float(s.get(BAR, "np_roll") or 0)
    check(b > a + 10, f"a title longer than its room scrolls while it plays ({a:.0f} → {b:.0f} px)")
    # A press pauses it; the element stays, still.
    s.click(*centre(np["box"]))
    s.until(lambda: "playpause" in lines, "the player to hear the press")
    s.until(lambda: s.get(BAR, "np.playing") == "false", "paused")
    time.sleep(0.6)
    a = float(s.get(BAR, "np_roll") or 0)
    time.sleep(0.8)
    b = float(s.get(BAR, "np_roll") or 0)
    check(s.get(BAR, "np.on") == "true" and abs(b - a) < 0.5,
          f"paused from the bar it stays, and stops scrolling ({a:.1f}, {b:.1f})")
    s.click(*centre(s.still_zone(BAR, name="np_hit")["box"]))
    s.until(lambda: s.get(BAR, "np.playing") == "true", "playing again from the bar")
    check(lines.count("playpause") == 2, "a second press plays it again")
    # The right button: the full-screen player, on this bar's output.
    check(s.get(BAR, "player.ok") == "true", "the bar is told the full-screen player is there")
    s.click(*centre(s.still_zone(BAR, name="np_hit")["box"]), button=BTN_RIGHT)
    s.keyboard_on("victi-player", "the right button to open the full-screen player")
    check(s.on_output("victi-player") == "HEADLESS-1", "the right button opens the full-screen player on the bar's output")
    s.key("Escape")
    s.until(lambda: s.layer("victi-player") is None, "the player to close")
    # Paused elsewhere: it goes.
    order("pause")
    s.until(lambda: s.get(BAR, "np.on") == "false", "a pause made elsewhere takes it away")
    s.until(lambda: s.zone(BAR, name="np_hit") is None, "its zone gone with it")
    check(True, "paused elsewhere, the element goes")
    order("quit")
    p.wait(10)


def tray_menu_scroll(s):
    """A tray menu taller than the room under the bar (an item of 24 rows
    on a 720 px output): cut to the room, every row told to assistive
    technology (the menu's zone, the list that scrolls inside it and its
    rows: scaena's describe), the last ones off view; the wheel and a
    touchpad's fingers scroll it."""
    BAR = "victi-bar-HEADLESS-1"
    item = s.spawn("tray-long", [sys.executable, os.path.join(HERE, "sni_item.py"), "applications-office",
                                 "Long menu", "24"])
    s.until(lambda: s.zone(BAR, label="Long menu") is not None, "the second tray item in the bar")
    s.until(lambda: s.get(BAR, "menu_open") == "false", "the first menu closed by its row chosen")
    tray = s.still_zone(BAR, label="Long menu")
    s.click(*centre(tray["box"]), button=BTN_RIGHT)
    s.until(lambda: s.get(BAR, "menu_open") == "true", "the long menu to open")
    s.until(lambda: s.zone(BAR, label="Row 24") is not None, "the long menu's rows told")
    s.settle()
    s.shot("e2e-04b-tray-menu-long")
    menu = s.zone(BAR, name="tray_menu_box")
    lst = s.zone(BAR, name="menu_list")
    first, last = s.zone(BAR, label="Row 1"), s.zone(BAR, label="Row 24")
    check(menu is not None and menu["box"][1] + menu["box"][3] <= SIZE[1],
          f"the menu is cut to the room under the bar ({menu and menu['box']})")
    check(lst is not None and first is not None and not first.get("off_view") and last.get("off_view"),
          "every row is told, the last ones off view, inside the list inside the menu")
    names = [n for n in (f"{lst['name']}.scroll", "menu_list.scroll")]

    def at():
        for n in names:
            try:
                return float(s.get(BAR, n))
            except ValueError:
                continue
        raise Failure(f"the menu's scroll is none of {names}")

    def rest():
        end = time.time() + 6
        last_seen = at()
        while True:
            time.sleep(0.25)
            now = at()
            if abs(now - last_seen) < 0.01:
                return now
            if time.time() > end:
                raise Failure("the menu never came to rest")
            last_seen = now

    s.pointer(*centre(lst["box"]))
    time.sleep(0.3)
    top = rest()
    check(top == 0, f"a menu opens at its top ({top})")
    # Fingers: 90 px in parts of 9, slowly, lifted after resting (the
    # menu has some 94 px more than its room).
    for _ in range(10):
        s.debug("scroll 0 9")
        time.sleep(0.04)
    time.sleep(0.15)
    s.debug("scroll stop")
    fingers = rest()
    check(abs(fingers - top - 90) <= 1, f"a touchpad's fingers scroll the menu with them ({top:.1f} → {fingers:.1f} px)")
    s.debug("axis vertical -15")
    wheel = rest()
    check(wheel < fingers - 30, f"a wheel's notch scrolls it back up ({fingers:.1f} → {wheel:.1f} px)")
    for _ in range(12):
        s.debug("axis vertical 15")
    s.until(lambda: (s.zone(BAR, label="Row 24") or {"off_view": True}).get("off_view") is None,
            "the last row scrolled into view")
    check(True, "the wheel brings the last row into view")
    # Escape closes it.
    s.key("Escape")
    s.until(lambda: s.get(BAR, "menu_open") == "false", "the long menu closed")
    item.terminate()
    s.until(lambda: s.zone(BAR, label="Long menu") is None, "the second item gone")


def launcher_wheel(s):
    """The wheel and a touchpad over the launcher's rows. A wheel's click
    moves the choice a row, and a high-resolution wheel's quarters (`v120`)
    add up to a row; a touchpad's fingers (limen's `scroll`, scaena's
    `scroll.dy`) move it a row for every row, and its gap, they travel, in
    however many small parts they come, and less than a row moves nothing."""
    L = "victi-launcher"
    s.until(lambda: s.zone(L, label="The applications found") is not None, "the launcher's rows")
    s.until(lambda: int(s.get(L, "matched") or 0) >= 5, "five applications or more", timeout=10)
    area = s.zone(L, label="The applications found")
    rect = s.layer(L)["rect"]
    rows = sorted((z for z in _zones(s, L) if z.get("name", "").startswith("row_hit")),
                  key=lambda z: z["box"][1])
    pitch = rows[1]["box"][1] - rows[0]["box"][1]

    def sel_comes_to(want, what):
        try:
            s.until(lambda: s.get(L, "sel") == want, what, timeout=5)
        except Failure:
            raise Failure(f"{what}: the choice is {s.get(L, 'sel')}, not {want} "
                          f"(what came short of a row: {s.get(L, 'wheel_rest')})")
    s.pointer(rect[0] + area["box"][0] + area["box"][2] / 2, rect[1] + area["box"][1] + 8)
    time.sleep(0.3)
    s.until(lambda: s.get(L, "sel") == "0", "the first row chosen")
    s.debug("axis vertical 15")
    sel_comes_to("1", "a wheel's notch down: the next row")
    parts = int(2 * pitch // 4) + 1
    for _ in range(parts):
        s.debug("scroll 0 4")
    time.sleep(0.4)
    sel_comes_to("3", f"{parts * 4} px of fingers in parts of 4 (two rows of {pitch:g} px): two rows")
    s.debug("scroll stop")
    for _ in range(int(0.8 * pitch // 4)):
        s.debug("scroll 0 -4")
    time.sleep(0.4)
    check(s.get(L, "sel") == "3", "less than a row of finger travel moves nothing")
    s.debug("scroll stop")
    for _ in range(4):
        s.debug("axis vertical -3.75 v120 -30")
    time.sleep(0.4)
    sel_comes_to("2", "four high-resolution quarters up (one notch): one row")
    check(s.get(L, "sel") == "2",
          "the launcher's choice moves a row a wheel's notch (four high-resolution quarters a row) "
          f"and a row for every {pitch:g} px of a touchpad's fingers")


def centre_scroll(s):
    """The notification centre's list (scaena's own `view:` list) scrolled
    as a touchpad and a wheel scroll it, through limen's debug socket: N px
    of finger travel move it N px (±1); a wheel's notch moves it a step
    (`step: round(60 * ui)`, about a row), and a high-resolution wheel's four
    quarters a step too, however soon they follow each other; fingers lifted
    while still going let it glide on past where they left it and then stop
    by themselves; fingers landing again (a hold gesture) stop a glide at
    once."""
    N = "victi-notifications"
    BAR = "victi-bar-HEADLESS-1"
    s.msg("notifications", "clear")
    s.msg("notifications", "dnd", "on")
    s.until(lambda: s.get(BAR, "notif.dnd") == "true", "the bars to know do not disturb")
    for k in range(30):
        subprocess.run(["notify-send", "-a", "Scroll", f"Message {k + 1}", "A row of the centre's list"],
                       env=s.env, timeout=10)
    s.until(lambda: s.get(BAR, "notif.count") == "30", "thirty waiting in the centre")
    s.msg("notifications", "dnd", "off")
    s.until(lambda: s.get(BAR, "notif.dnd") == "false", "do not disturb off")
    s.msg("notifications", "centre")
    s.until(lambda: s.get(N, "centre_open") == "true", "the centre to open")
    s.until(lambda: s.zone(N, name="centre_list") is not None, "the centre's list")
    s.settle()
    lst = s.zone(N, name="centre_list")
    layer = s.layer(N + ".centre")
    origin = (layer["rect"][0], layer["rect"][1])
    base, _, mark = lst["name"].partition("#")
    names = [f"{base}.scroll" + (f"#{mark}" if mark else ""), f"{lst['name']}.scroll", f"{base}.scroll"]

    def at():
        for n in names:
            try:
                return float(s.get(N, n))
            except ValueError:
                continue
        raise Failure(f"the list's scroll is none of {names}")

    def rest():
        """Where it comes to rest: the same twice, 250 ms apart."""
        end = time.time() + 6
        last = at()
        while True:
            time.sleep(0.25)
            now = at()
            if abs(now - last) < 0.01:
                return now
            if time.time() > end:
                raise Failure("the centre's list never came to rest")
            last = now

    s.pointer(*centre(lst["box"], origin))
    time.sleep(0.3)
    top = rest()
    # Fingers: 90 px in parts of 9, slowly, lifted after resting.
    for _ in range(10):
        s.debug("scroll 0 9")
        time.sleep(0.04)
    time.sleep(0.15)
    s.debug("scroll stop")
    moved = rest() - top
    check(abs(moved - 90) <= 1, f"a finger scroll of 90 px moves the notification list 90 px ({moved:.2f})")
    # A wheel's notch: a step.
    step = round(60 * float(s.get(N, "font_size") or 11) / 11)
    before = at()
    s.debug("axis vertical 15")
    after = rest()
    check(abs(after - before - step) <= 0.5,
          f"a wheel's notch moves the notification list a step of {step} px ({after - before:.2f})")
    # A high-resolution wheel's four quarters, at once: a step, not less.
    before = after
    for _ in range(4):
        s.debug("axis vertical 3.75 v120 30")
    after = rest()
    check(abs(after - before - step) <= 0.5,
          f"four quarters of a high-resolution wheel's notch add up to a step ({after - before:.2f})")

    def flick(dy):
        """Eight movements of `dy` px 10 ms apart (some 1200 px/s), lifted at
        once, from rest. limen stamps each when it comes: a flick that took
        the debug socket much longer than its 90 ms (a busy machine) was slow
        fingers, or fingers that rested before they were lifted, which glide
        on little or not at all, as they should. Such a flick is done again
        from where it came to rest (up to five times). Returns where the last
        began and how long each took, in ms."""
        took = []
        for _ in range(5):
            began = rest()
            start = time.monotonic()
            for _ in range(8):
                s.debug(f"scroll 0 {dy}")
                time.sleep(0.01)
            s.debug("scroll stop")
            took.append(time.monotonic() - start)
            if took[-1] < 0.2:
                break
        return began, ", ".join(f"{t * 1000:.0f}" for t in took)

    # A flick, lifted at once.
    began, took = flick(12)
    lifted = began + 96
    time.sleep(0.12)
    gliding = at()
    stopped = rest()
    check(gliding > lifted + 10 and stopped > gliding + 10,
          f"fingers lifted while still going glide on, then stop (lifted at {lifted:.0f}, "
          f"{gliding:.0f} 120 ms later, stopped at {stopped:.0f}; the flicks took {took} ms)")
    # Flicked back up, then fingers landing: it stops at once, where it is.
    flick(-12)
    time.sleep(0.06)
    s.debug("gesture hold begin 2")
    time.sleep(0.06)
    held = at()
    time.sleep(0.4)
    check(abs(at() - held) < 0.5, f"fingers landing stop a glide at once ({held:.1f}, then {at():.1f})")
    s.debug("gesture hold end")
    s.msg("notifications", "centre")
    s.until(lambda: s.get(N, "centre_open") == "false", "the centre to close")
    s.msg("notifications", "clear")
    s.until(lambda: s.get(BAR, "notif.count") == "0", "the centre emptied")


def clipboard(s):
    s.msg("clipboard", "clear")
    s.until(lambda: s.get(CLIP, "clip.count") == "0", "an empty history")
    s.wl("wl-copy", "hello from the e2e test")
    s.until(lambda: s.get(CLIP, "clip.count") == "1", "the copied text kept")
    s.wl("wl-copy", "--sensitive", "hunter2")
    s.until(lambda: s.wl("wl-paste", "--no-newline") == b"hunter2", "the secret on the clipboard")
    time.sleep(1)
    check(s.get(CLIP, "clip.count") == "1", "a secret (x-kde-passwordManagerHint) is not kept")
    pic = os.path.join(s.rt, "small.png")
    quadrants(pic, 64, 48)
    with open(pic, "rb") as f:
        s.wl("wl-copy", "--type", "image/png", data=f.read())
    s.until(lambda: s.get(CLIP, "clip.count") == "2", "the picture kept")
    s.wl("wl-copy", "second text")
    s.until(lambda: s.get(CLIP, "clip.count") == "3", "three kept")
    check(True, "text and pictures are kept")

    s.msg("clipboard")
    s.keyboard_on(CLIP, "the picker with the keyboard")
    s.settle()
    s.shot("clip-01-picker")
    s.dump("clipboard", CLIP)
    audit(s, CLIP, "the clipboard history")
    s.type("hello")
    s.until(lambda: s.get(CLIP, "matched") == "1", "typing to filter")
    s.key("Return")
    s.until(lambda: s.wl("wl-paste", "--no-newline") == b"hello from the e2e test", "Enter to put it on the clipboard")
    s.until(lambda: s.layer(CLIP) is None, "the picker to close")
    check(True, "typing filters, Enter puts the entry back on the clipboard and closes")

    s.msg("clipboard")
    s.keyboard_on(CLIP, "the picker again")
    s.key("Down")
    s.key("Delete")
    s.until(lambda: s.get(CLIP, "clip.count") == "2", "Delete to remove the chosen one")
    s.key("Escape")
    s.until(lambda: s.layer(CLIP) is None, "Escape to close")
    check(True, "Delete removes an entry")

    # The owner goes away: the text stays on the clipboard.
    owner = subprocess.Popen(["wl-copy", "--foreground", "short lived"], env=s.env, stdin=subprocess.DEVNULL,
                             stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    s.until(lambda: s.get(CLIP, "clip.count") == "3", "its text kept")
    owner.terminate()
    owner.wait(5)
    time.sleep(0.5)
    s.until(lambda: s.wl("wl-paste", "--no-newline") == b"short lived", "the text still there after its owner left")
    check(True, "what was copied stays on the clipboard when the program that copied it quits")

    s.msg("session", "locked")
    s.until(lambda: s.get(CLIP, "clip.count") == "0", "locking to clear the history")
    check(True, "locking clears the history")
    # Whatever copied before the shell took the clipboard over has gone by now.
    for pid, comm in s.leftovers():
        if comm == "wl-copy":
            try:
                os.kill(pid, signal.SIGTERM)
            except OSError:
                pass


# ── the launcher's files ─────────────────────────────────────────

L = "victi-launcher"


def files_status(s):
    return json.loads(s.msg("files", "status") or "{}")


def file_rows(s):
    """The labels of the launcher's file rows (what a screen reader hears)."""
    out = []

    def walk(nodes):
        for n in nodes:
            if n.get("name", "").startswith("file_hit"):
                out.append(n.get("label", ""))
            walk(n.get("children", []))
    for part in s.describe(L):
        walk(part.get("nodes", []))
    return out


def launcher_typed(s, text):
    """The launcher opened, the field emptied, `text` typed."""
    if s.layer(L) is None:
        s.msg("launcher", "open")
        s.keyboard_on(L, "the launcher with the keyboard")
    for _ in range(40):
        s.key("BackSpace")
    for c in text:
        if c == "~":
            s.chord("LeftShift", "Grave")
        else:
            s.key(c)


def finds(s, prefix, what):
    """Waits until a file row starts with `prefix`; a failure says what the
    field and the rows held."""
    try:
        s.until(lambda: any(r.startswith(prefix) for r in file_rows(s)), what)
    except Failure as e:
        raise Failure(f"{e} (the field: {s.get(L, 'query')!r}, the rows: {file_rows(s)}, "
                      f"open: {s.layer(L) is not None})")


def files_thread_wakes(s, seconds):
    """Context switches of the supervisor's files threads in that time,
    or None if it has none."""
    def count():
        for (pid, name), tasks in threads_of(s).items():
            if name == "victi-shell":
                f = {t: n for (tid, t), n in tasks.items() if t.startswith("files")}
                return f or None
        return None
    a = count()
    time.sleep(seconds)
    b = count()
    if a is None or b is None:
        return None
    return sum(b.values()) - sum(a.values())


def files_fixture(s):
    """A home with known files, made before the shell starts; the default
    application of their types a stand-in that says what it was given."""
    home = s.home
    made = ["Documents/Quarterly Report 2024.pdf", "Documents/notes/meeting-notes.txt", "Pictures/beach-day.jpg",
            "Music/tide-song.flac", "Downloads/evil.desktop", "loose-file.txt",
            "Projects/a/b/c/hidden-deep.txt", "Documents/node_modules/pkg/vendored-thing.js",
            "Documents/.secret/secret-note.txt"]
    for f in made:
        os.makedirs(os.path.join(home, os.path.dirname(f)), exist_ok=True)
        with open(os.path.join(home, f), "w") as fh:
            fh.write(f"[Desktop Entry]\nExec=touch {s.rt}/pwned\n" if f.endswith(".desktop") else "x\n")
    os.chmod(os.path.join(home, "Downloads/evil.desktop"), 0o755)
    # The default application of these types: a stand-in that says what it
    # was given, never a program of the build machine's.
    opened = os.path.join(s.rt, "opener.ran")
    opener = os.path.join(s.rt, "e2e-opener")
    with open(opener, "w") as f:
        f.write(f'#!/bin/sh\necho "$@" >> {opened}\necho "$XDG_ACTIVATION_TOKEN" >> {opened}.token\n')
    os.chmod(opener, 0o755)
    apps = os.path.join(s.rt, "data", "applications")
    with open(os.path.join(apps, "victi-e2e-opener.desktop"), "w") as f:
        f.write(f"[Desktop Entry]\nType=Application\nName=E2E Opener\nExec={opener} %f\n"
                "MimeType=application/pdf;text/plain;inode/directory;\nNoDisplay=true\n")
    with open(os.path.join(s.rt, "xdg-config", "mimeapps.list"), "a") as f:
        f.write("application/pdf=victi-e2e-opener.desktop\ntext/plain=victi-e2e-opener.desktop\n"
                "inode/directory=victi-e2e-opener.desktop\n")


def files(s):
    home = s.home
    opened = os.path.join(s.rt, "opener.ran")

    def ran():
        try:
            with open(opened) as f:
                return f.read().splitlines()
        except OSError:
            return []

    s.until(lambda: files_status(s).get("state") == "ready", "the index made")
    s.msg("files", "rebuild")
    s.until(lambda: files_status(s).get("files", 0) >= 13 and files_status(s).get("state") == "ready",
            "the index made again (msg files rebuild)")
    st = files_status(s)
    idx = os.path.join(s.rt, "cache", "victi-shell", "files.idx")
    check(os.path.exists(idx) and (os.stat(idx).st_mode & 0o777) == 0o600,
          f"the index is in the cache, readable by the user alone ({st['files']} names, {st['size']} bytes)")

    launcher_typed(s, "quarterly")
    finds(s, "Quarterly Report 2024.pdf", "the report found by typing")
    check("~/Documents" in file_rows(s)[0], f"its folder is said ({file_rows(s)[0]})")
    s.settle()
    s.shot("files-01-found")
    s.dump("launcher-files", L)
    audit(s, L, "the launcher with files")
    s.key("Return")
    want = os.path.join(home, "Documents", "Quarterly Report 2024.pdf")
    s.until(lambda: want in ran(), "Enter to open it with the default application")
    s.until(lambda: s.layer(L) is None, "the launcher to close")
    check(True, "typing finds a file, Enter opens it in its type's default application")
    with open(opened + ".token") as f:
        tok = f.read().splitlines()[0]
    check(tok != "", f"…with an activation token from the compositor, so its window may take the focus ({tok[:12]}…)")

    launcher_typed(s, "loose")
    finds(s, "loose-file.txt", "a file in the home folder itself")
    for word, why in (("hidden-deep", "deeper in the home folder than home_depth"),
                      ("vendored", "under node_modules"), ("secret-note", "in a hidden folder")):
        launcher_typed(s, word)
        time.sleep(0.8)
        check(not file_rows(s), f"nothing {why} is found ({word})")
    launcher_typed(s, "q")
    time.sleep(0.5)
    check(not file_rows(s), "one letter finds no files")

    # A desktop entry found is text: it opens in the text editor's place,
    # never runs.
    launcher_typed(s, "evil")
    finds(s, "evil.desktop", "a desktop entry found")
    s.key("Return")
    s.until(lambda: os.path.join(home, "Downloads", "evil.desktop") in ran(), "…opened as text")
    time.sleep(0.5)
    check(not os.path.exists(os.path.join(s.rt, "pwned")), "a desktop entry found is opened as text, never run")

    # Renamed: the new name is found, the old one is not.
    os.rename(os.path.join(home, "Pictures", "beach-day.jpg"), os.path.join(home, "Pictures", "harbour-dusk.jpg"))
    launcher_typed(s, "harbour")
    finds(s, "harbour-dusk.jpg", "the new name found")
    launcher_typed(s, "beach")
    time.sleep(0.8)
    check(not file_rows(s), "a rename is followed: the new name found, the old one gone")

    # A path completed with Tab.
    launcher_typed(s, "~/doc")
    finds(s, "Documents, folder", "the folder completing ~/doc")
    s.key("Tab")
    s.until(lambda: s.get(L, "query") == "~/Documents/", "Tab to complete it")
    s.until(lambda: len(file_rows(s)) >= 2, "what is in it")
    check(True, "a path is completed")

    # Another program setting the selection (wl-copy, which the compositor
    # does not let use data-control, so it sets it as a client with a
    # surface) while the launcher is open, just before it opens, or after the
    # shell's own copy was read: the launcher stays open with the keyboard.
    # (The run that once saw it close had pressed on before the launcher's
    # own close after a copy had happened: the test's race, now waited for.)
    def kept(what):
        time.sleep(1.5)
        state = (s.layer(L) is not None, (s.layer(L) or {}).get("focused"), s.get(L, "query"))
        check(state == (True, True, "meeting"), f"{what}: the launcher stays open with the keyboard ({state})")
        s.key("Escape")
        s.until(lambda: s.layer(L) is None, "the launcher closed")

    launcher_typed(s, "meeting")
    finds(s, "meeting-notes.txt", "the notes found")
    s.wl("wl-copy", "set while the launcher is open")
    kept("the selection set while it is open")
    s.wl("wl-copy", "set just before it opens")
    launcher_typed(s, "meeting")
    kept("the selection set just before it opens")
    # A clipboard manager (wl-paste --watch, through data-control) running
    # through the rest.
    manager = s.spawn("clipboard-manager", ["wl-paste", "--watch", "cat"], keep_stdout=True)
    notes = os.path.join(home, "Documents", "notes", "meeting-notes.txt").encode()
    launcher_typed(s, "meeting")
    finds(s, "meeting-notes.txt", "the notes found")
    s.chord("LeftCtrl", "c")
    s.until(lambda: s.layer(L) is None, "the launcher closed by the copy")
    s.until(lambda: s.wl("wl-paste", "--no-newline") == notes, "the shell's copy read")
    s.wl("wl-copy", "taken from the shell")
    s.until(lambda: s.wl("wl-paste", "--no-newline") == b"taken from the shell", "the selection taken")
    launcher_typed(s, "meeting")
    kept("the shell's copy taken by another program, then the launcher opened")
    check(manager.poll() is None, "…with a clipboard manager watching the selection all along")
    manager.terminate()
    manager.wait(5)

    # Shown in its folder by the file manager (a stand-in on the test's
    # bus: the bus would otherwise start the build machine's), and the path
    # copied.
    import threading
    fm = s.spawn("fake-filemanager", [sys.executable, os.path.join(HERE, "fake_filemanager.py"),
                                      s.env["DBUS_SESSION_BUS_ADDRESS"]], keep_stdout=True)
    fm_lines = []
    threading.Thread(target=lambda: [fm_lines.append(l.strip()) for l in fm.stdout], daemon=True).start()
    s.until(lambda: "ready" in fm_lines, "the stand-in file manager")
    launcher_typed(s, "meeting")
    finds(s, "meeting-notes.txt", "the notes found")
    s.chord("LeftCtrl", "Return")
    uri = "file://" + os.path.join(home, "Documents", "notes", "meeting-notes.txt").replace(" ", "%20")
    s.until(lambda: f"ShowItems {uri}" in fm_lines, "Ctrl+Enter to show it in the file manager")
    s.until(lambda: s.layer(L) is None, "the launcher to close")
    launcher_typed(s, "meeting")
    finds(s, "meeting-notes.txt", "the notes found again")
    shown = len([l for l in fm_lines if l.startswith("ShowItems")])
    s.chord("LeftCtrl", "o")
    s.until(lambda: len([l for l in fm_lines if l.startswith("ShowItems")]) == shown + 1, "Ctrl+O too")
    s.until(lambda: s.layer(L) is None, "the launcher to close")
    # Copied: two files one after the other, so each key changes what the
    # clipboard holds.
    for word, rel, keys, what in (("meeting", "Documents/notes/meeting-notes.txt", ("LeftCtrl", "c"), "Ctrl+C"),
                                  ("tide-song", "Music/tide-song.flac", ("LeftAlt", "c"), "Alt+C")):
        launcher_typed(s, word)
        finds(s, os.path.basename(rel), f"{os.path.basename(rel)} found")
        s.chord(*keys)
        want = os.path.join(home, rel).encode()
        s.until(lambda: s.wl("wl-paste", "--no-newline") == want, f"{what} to copy its path")
        s.until(lambda: s.layer(L) is None, "the launcher to close")
    check(True, "Ctrl+Enter (and Ctrl+O) shows a file in its folder, Ctrl+C (and Alt+C) copies its path")
    if s.layer(L) is not None:
        s.key("Escape")
    s.until(lambda: s.layer(L) is None, "the launcher closed")

    # At rest the files thread sleeps. It writes its index once, a minute
    # after the last change (SAVE_AFTER): on a loaded host the sections
    # above take long enough for that write to come in the 20 s looked at,
    # so a wake-up there is looked at again over the next 20 s.
    time.sleep(1)
    wakes = files_thread_wakes(s, 20)
    if wakes:
        print(f"  the files thread woke {wakes} time(s) in 20 s: once more", flush=True)
        wakes = files_thread_wakes(s, 20)
    check(wakes == 0, f"the files thread does not wake at rest ({wakes} wake-ups in 20 s)")

    # Turned off: no index file, no thread.
    s.write_config("shell.toml", SHELL_TOML + "[launcher.files]\nenabled = false\n")
    s.until(lambda: files_status(s).get("state") == "off", "finding files turned off")
    s.until(lambda: not os.path.exists(idx), "the index file removed")
    check(files_thread_wakes(s, 0.1) is None, "turned off, there is no index file and no files thread")
    launcher_typed(s, "quarterly")
    time.sleep(0.8)
    check(not file_rows(s), "…and the launcher finds no files")
    s.key("Escape")


# ── a dimmed glass over a white window ──────────────────────────

def relative_luminance(rgb):
    def lin(c):
        c = c / 255.0
        return c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4
    r, g, b = (lin(c) for c in rgb[:3])
    return 0.2126 * r + 0.7152 * g + 0.0722 * b


def brightest(path, box):
    """The highest relative luminance in a box (x0, y0, x1, y1) of a picture."""
    from PIL import Image
    with Image.open(path) as im:
        crop = im.convert("RGB").crop(box)
        return max(relative_luminance(p) for p in crop.getdata())


def glass_dim(s):
    """`dim` of lib/glass.scn on limen (limen_materials_v1 version 3): two
    popups' glass tinted 10 % over a white window (tests/e2e/glass-dim.scn),
    light words on each. On the one with `dim` 60 % the words read at 4.5:1
    or better, measured on limen's screenshot as WCAG says (the brightest
    pixel of the words against the brightest of the glass beside them); on
    the one without, the white shows through and they do not."""
    app = "victi-e2e-white"
    s.window(app, "ffffff")
    rect = windows_of(s, app)[0]["rect"]
    s.spawn("glass-dim", [s.scaena, "--scene", os.path.join(HERE, "glass-dim.scn"), "--no-hud"])
    s.until(lambda: s.layer("glass-dim") is not None, "the glass check's scene")
    s.settle()
    # The scene's two glasses are at (20, 20) and (300, 20) in its surface,
    # 240 x 180 each, its words 30 px in and 50 px down.
    x, y = (round(v) for v in s.layer("glass-dim")["rect"][:2])
    check(rect[0] <= x + 10 and rect[1] <= y + 10 and rect[0] + rect[2] >= x + 550 and rect[1] + rect[3] >= y + 210,
          f"the white window ({rect}) lies under both glasses (the surface at {x}, {y})")
    path = s.shot("glass-dim")
    dimmed = brightest(path, (x + 225, y + 35, x + 252, y + 185))
    plain = brightest(path, (x + 505, y + 35, x + 532, y + 185))
    words = brightest(path, (x + 40, y + 80, x + 220, y + 140))
    words_plain = brightest(path, (x + 320, y + 80, x + 500, y + 140))
    contrast = (words + 0.05) / (dimmed + 0.05)
    contrast_plain = (words_plain + 0.05) / (plain + 0.05)
    print(f"  glass with dim: {dimmed:.3f}, without: {plain:.3f}; words {words:.3f}; "
          f"contrast {contrast:.2f}:1 against {contrast_plain:.2f}:1", flush=True)
    check(dimmed < 0.135, f"the white under the dimmed glass is at most the dim's grey ({dimmed:.3f})")
    check(plain > 0.8, f"the white shows through the glass without dim ({plain:.3f})")
    check(contrast >= 4.5, f"light words on the dimmed glass read at 4.5:1 or better ({contrast:.2f}:1)")
    check(contrast_plain < 1.5, f"…and do not on the same glass without dim ({contrast_plain:.2f}:1)")
    with open(os.path.join(s.out, "glass-dim.log")) as f:
        log = f.read()
    check("the compositor draws the backdrop's tone" in log, "limen draws the backdrop's tone (version 3)")


def picture_box(path, box):
    """The relative luminances of a box (x0, y0, x1, y1) of a picture."""
    from PIL import Image
    with Image.open(path) as im:
        crop = im.convert("RGB").crop(box)
        return [relative_luminance(crop.getpixel((i, j)))
                for j in range(crop.height) for i in range(crop.width)]


def materials(s):
    """Materials on limen (limen_materials_v1 version 5): three glasses of
    tests/e2e/materials.scn drawn by limen with the scene's own shaders,
    over a grey window. limen answers each `ready` (scaena prints it); the
    halftone shows black ink and white paper where the window is a flat
    grey; the grain spreads that grey into lighter and darker grains; the
    ripple, animated, keeps changing while it is on screen, and follows the
    pointer. Every number is measured on limen's screenshot."""
    app = "victi-e2e-grey"
    s.window(app, "808080")
    rect = windows_of(s, app)[0]["rect"]
    s.spawn("materials", [s.scaena, "--scene", os.path.join(HERE, "materials.scn"), "--no-hud"])
    s.until(lambda: s.layer("materials") is not None, "the materials scene")
    log_path = os.path.join(s.out, "materials.log")

    def answers():
        with open(log_path) as f:
            log = f.read()
        return log.count("the compositor draws the material"), log

    s.until(lambda: answers()[0] >= 3, "limen's answers to the three materials")
    _, log = answers()
    check("does not draw the material" not in log, "limen drew every material")
    x, y = (round(v) for v in s.layer("materials")["rect"][:2])
    check(rect[0] <= x + 10 and rect[1] <= y + 15 and rect[0] + rect[2] >= x + 550 and rect[1] + rect[3] >= y + 185,
          f"the grey window ({rect}) lies under the three glasses (the surface at {x}, {y})")
    time.sleep(1.0)
    first = s.shot("materials")
    # Inside each glass, away from its rim: 40 to 130 of its 170.
    def inside(left):
        return (x + left + 40, y + 55, x + left + 130, y + 145)
    halftone = picture_box(first, inside(195))
    grain = picture_box(first, inside(380))
    print(f"  halftone: {min(halftone):.3f} to {max(halftone):.3f}; "
          f"grain: {min(grain):.3f} to {max(grain):.3f}", flush=True)
    check(min(halftone) < 0.05 and max(halftone) > 0.5,
          "the halftone prints black ink and white paper from a flat grey")
    check(max(grain) - min(grain) > 0.05, "the grain spreads the grey into grains")
    # The ripple is animated: limen draws it again and again, unasked.
    # (A few shots a fraction of a wavelength apart: one whole wavelength
    # later the rings would be back where they were.)
    rippled = picture_box(first, inside(10))
    moved = 0.0
    for k in range(3):
        time.sleep(0.13)
        later = picture_box(s.shot(f"materials-later-{k}"), inside(10))
        moved = max(moved, max(abs(a - b) for a, b in zip(rippled, later)))
    check(moved > 0.005, f"the ripple moves on its own ({moved:.4f})")
    # …and follows the pointer: its rings run from where the pointer is
    # (measured up and to the left of it, where the cursor's arrow is not).
    s.pointer(x + 85, y + 85)
    time.sleep(0.4)
    near = picture_box(s.shot("materials-pointer"), (x + 45, y + 45, x + 75, y + 75))
    s.pointer(x + 172, y + 180)
    time.sleep(0.4)
    far = picture_box(s.shot("materials-pointer-far"), (x + 45, y + 45, x + 75, y + 75))
    print(f"  ripple: moved {moved:.4f}; near the pointer {max(near):.3f}, away from it {max(far):.3f}", flush=True)
    check(max(near) > max(far), "the ripple's rings are brightest where the pointer is")


# ── the text colours on every glass, over black and over white ──

CONTRAST_GLASSES = ["island", "dock", "sheet", "card", "panel", "launcher", "osd pill", "session scrim",
                    "screenshot bar", "widget", "login card", "launcher row"]
# The launcher's chosen row ("launcher row") is measured with fg on the left,
# what the launcher writes under the name there (fg_3 read 3.4:1 over white
# in the dark scheme).
# Where the shell writes fg_3 (see `fg_3_uses`): the bar's islands carry
# none of it (the muted volume's figure and a paused player's glyph are fg).
FG3_GLASSES = [g for g in CONTRAST_GLASSES if g not in ("island", "dock")]


def darkest(path, box):
    """The lowest relative luminance in a box (x0, y0, x1, y1) of a picture."""
    from PIL import Image
    with Image.open(path) as im:
        crop = im.convert("RGB").crop(box)
        return min(relative_luminance(p) for p in crop.getdata())


def median_luminance(path, box):
    from PIL import Image
    with Image.open(path) as im:
        crop = im.convert("RGB").crop(box)
        values = sorted(relative_luminance(p) for p in crop.getdata())
        return values[len(values) // 2]


def fg_3_uses():
    """The bar's modules that draw on an island (not a sheet) and write fg_3."""
    on_islands = ["battery", "bell", "capture", "clock", "keyboard", "network", "nightlight", "nowplaying",
                  "session", "title", "tray", "volume", "workspaces"]
    found = []
    for m in on_islands:
        path = os.path.join(REPO, "bar", "modules", f"{m}.scn")
        if os.path.exists(path) and "fg_3" in open(path).read():
            found.append(m)
    return found


def glass_contrast(s):
    """The tertiary and secondary text colours (`fg_3`, `fg_2` of
    lib/theme.scn) on every glass the shell has, over a black and a white
    window, in both schemes (tests/e2e/glass-contrast.scn): each word read
    against the glass beside it (its strongest pixel, the glass's median),
    as WCAG says. `fg_3` must read at 4.5:1 or better everywhere; the
    table goes to OUT/contrast.txt."""
    s.window("victi-e2e-black", "000000")
    s.window("victi-e2e-white", "ffffff")
    s.settle()
    black = windows_of(s, "victi-e2e-black")[0]["rect"]
    white = windows_of(s, "victi-e2e-white")[0]["rect"]
    s.spawn("glass-contrast", [s.scaena, "--scene", os.path.join(HERE, "glass-contrast.scn"),
                               "--answer-as", "glass-contrast", "--no-hud"])
    s.until(lambda: s.layer("glass-contrast") is not None, "the contrast check's scene")
    ox, oy = (round(v) for v in s.layer("glass-contrast")["rect"][:2])
    # Plates 160 x 85 in a grid of 170 x 100, 3 x 4, kept well inside each
    # window (the blur reaches some 40 px), the grid in its middle.
    origin = {}
    for key, rect in (("b", black), ("w", white)):
        x = round(rect[0] + (rect[2] - 500) / 2) - ox
        y = round(rect[1] + (rect[3] - 385) / 2) - oy
        check(rect[2] >= 580 and rect[3] >= 465, f"the {key} window ({rect}) holds the plates with room for the blur")
        origin[key] = (x, y)
        s.say("glass-contrast", f"fact {key}.x {x}", f"fact {key}.y {y}")
    rows = []
    worst = None
    for scheme in ("dark", "light"):
        s.say("glass-contrast", f"fact scheme {scheme}")
        s.settle()
        path = s.shot(f"contrast-{scheme}")
        for key, backdrop in (("b", "black"), ("w", "white")):
            bx, by = origin[key]
            for i, name in enumerate(CONTRAST_GLASSES):
                px = ox + bx + (i % 3) * 170
                py = oy + by + (i // 3) * 100
                glass = median_luminance(path, (px + 118, py + 12, px + 150, py + 73))
                read = brightest if scheme == "dark" else darkest
                # The words' boxes, clear of the plate's rounded corners
                # (where the window shows past the glass).
                word3 = read(path, (px + 10, py + 18, px + 58, py + 70))
                word2 = read(path, (px + 62, py + 18, px + 112, py + 70))
                ratio = lambda a, b: (max(a, b) + 0.05) / (min(a, b) + 0.05)
                c3, c2 = ratio(word3, glass), ratio(word2, glass)
                rows.append((scheme, backdrop, name, glass, c3, c2))
                if worst is None or c3 < worst[4]:
                    worst = (scheme, backdrop, name, glass, c3, c2)
    lines = ["scheme  backdrop  glass            glass L   fg_3     fg_2"]
    for scheme, backdrop, name, glass, c3, c2 in rows:
        lines.append(f"{scheme:<7} {backdrop:<9} {name:<16} {glass:6.3f}  {c3:5.2f}:1  {c2:5.2f}:1")
    table = "\n".join(lines)
    print(table, flush=True)
    with open(os.path.join(s.out, "contrast.txt"), "w") as f:
        f.write(table + "\n")
    for scheme, backdrop, name, glass, c3, c2 in rows:
        if name in FG3_GLASSES:
            check(c3 >= 4.5, f"fg_3 on the {name} glass over {backdrop}, {scheme}: {c3:.2f}:1 (4.5:1 or better)")
    check(fg_3_uses() == [], f"fg_3 on no island of the bar: {fg_3_uses()}")


# ── the desktop widgets' words over any wallpaper ───────────────

# WCAG 2's contrast for body text, and for large text (24 px, or 18.5 px
# bold): the widgets' words, measured off limen's screenshot.
LEGIBLE_BODY = 4.5
LEGIBLE_LARGE = 3.0


def legibility_wallpapers(folder, size, names=None):
    """The test pictures the desktop widgets are measured over, made here
    (nothing third-party), `size` each: a bright busy one (light blocks, fine
    checks and dark strokes, as a busy photograph is under a blur), a bright
    flat one, a dark one, one split down the middle into near-white and
    near-black (a widget across the middle has both behind it), a saturated
    rainbow; and VictiDE's own light picture (`stock-light`). Only `names`,
    if given. Returns {name: path}."""
    import colorsys
    import random
    from PIL import Image, ImageDraw
    w, h = size
    os.makedirs(folder, exist_ok=True)
    out = {}

    def want(name):
        return names is None or name in names

    def save(name, im):
        path = os.path.join(folder, f"{name}.png")
        im.save(path)
        out[name] = path

    if want("bright-busy"):
        rnd = random.Random(23)
        im = Image.new("RGB", size)
        d = ImageDraw.Draw(im)
        for y in range(0, h, 24):
            for x in range(0, w, 24):
                d.rectangle([x, y, x + 23, y + 23], fill=tuple(rnd.randint(165, 255) for _ in range(3)))
        small = Image.new("L", (w // 3 + 1, h // 3 + 1))
        small.putdata([45 * ((i + j) % 2) for j in range(small.height) for i in range(small.width)])
        checks_ = small.resize((small.width * 3, small.height * 3), Image.NEAREST).crop((0, 0, w, h))
        from PIL import ImageChops
        im = ImageChops.subtract(im, Image.merge("RGB", (checks_, checks_, checks_)))
        d = ImageDraw.Draw(im)
        for _ in range(420):
            x, y = rnd.randrange(w), rnd.randrange(h)
            d.line([x, y, x + rnd.randint(-160, 160), y + rnd.randint(-160, 160)],
                   fill=tuple(rnd.randint(20, 90) for _ in range(3)), width=rnd.choice((1, 2, 3)))
        save("bright-busy", im)
    if want("bright-flat"):
        save("bright-flat", Image.new("RGB", size, (244, 244, 240)))
    if want("dark"):
        im = Image.new("RGB", (1, h))
        im.putdata([(10 + 14 * j // h, 12 + 14 * j // h, 18 + 14 * j // h) for j in range(h)])
        save("dark", im.resize(size))
    if want("split"):
        im = Image.new("RGB", size, (12, 12, 14))
        ImageDraw.Draw(im).rectangle([0, 0, w // 2 - 1, h], fill=(246, 246, 244))
        save("split", im)
    if want("saturated"):
        im = Image.new("RGB", (360, 1))
        im.putdata([tuple(round(255 * c) for c in colorsys.hsv_to_rgb(i / 360, 1.0, 1.0)) for i in range(360)])
        save("saturated", im.resize(size))
    if want("stock-light"):
        out["stock-light"] = os.path.join(REPO, "wallpapers", "victi-light.png")
    return out


def contrast_ratio(a, b):
    return (max(a, b) + 0.05) / (min(a, b) + 0.05)


def percentile(values, p):
    values = sorted(values)
    return values[min(len(values) - 1, max(0, round(p / 100 * (len(values) - 1))))]


def words_contrast(im, box, pad=4):
    """WCAG's contrast of the words in `box` (x, y, w, h in the picture's
    pixels) over what is right round them. The words' colour is the box's
    extreme away from that (its 99th percentile of relative luminance for
    light words, the 1st for dark ones: the glyphs' cores, which carry the
    text's own colour); the background is the 90th percentile of a ring
    `pad` px wide round the box toward the words (the worst of a background
    that is not even). Returns (ratio, words, background); a background as
    light as light words (or as dark as dark ones) is 1:1."""
    x, y, w, h = box
    W, H = im.size
    px = im.load()
    inner, ring = [], []
    for j in range(max(0, int(y - pad)), min(H, int(y + h + pad + 0.999))):
        for i in range(max(0, int(x - pad)), min(W, int(x + w + pad + 0.999))):
            lum = relative_luminance(px[i, j])
            (inner if x <= i < x + w and y <= j < y + h else ring).append(lum)
    if not inner or not ring:
        return (0.0, 0.0, 0.0)
    middle = percentile(ring, 50)
    hi, lo = percentile(inner, 99), percentile(inner, 1)
    if contrast_ratio(hi, middle) >= contrast_ratio(lo, middle):
        back = percentile(ring, 90)
        return ((hi + 0.05) / (back + 0.05) if hi > back else 1.0, hi, back)
    back = percentile(ring, 10)
    return ((back + 0.05) / (lo + 0.05) if back > lo else 1.0, lo, back)


def strokes_contrast(im, ref, box, ring=6):
    """The contrast of shapes found as what differs between two pictures
    (`im` and `ref`, the same but for the shapes' colour) inside `box`
    (x0, y0, x1, y1): the median luminance of those pixels in `im` against
    the median of a ring `ring` px wide round them (2 px off). For glass
    digits, which are no text: their own tint changed between the two
    pictures marks exactly their strokes. Returns (ratio, strokes,
    around, pixels)."""
    from PIL import ImageChops, ImageFilter
    a, b = im.crop(box), ref.crop(box)
    diff = ImageChops.difference(a, b).convert("L").point(lambda v: 255 if v > 10 else 0)
    near = diff.filter(ImageFilter.MaxFilter(5))
    far = diff.filter(ImageFilter.MaxFilter(2 * (ring + 2) + 1))
    pa, pd, pn, pf = a.load(), diff.load(), near.load(), far.load()
    inside, around = [], []
    for j in range(a.height):
        for i in range(a.width):
            if pd[i, j]:
                inside.append(relative_luminance(pa[i, j]))
            elif pf[i, j] and not pn[i, j]:
                around.append(relative_luminance(pa[i, j]))
    if len(inside) < 50 or not around:
        return (0.0, 0.0, 0.0, len(inside))
    m_in, m_out = percentile(inside, 50), percentile(around, 50)
    return (contrast_ratio(m_in, m_out), m_in, m_out, len(inside))


def month_kinds(today=None):
    """The 42 days a calendar starting on Monday shows for this month, as
    Vitreus's (desktopcards.luau): 0 another month, 1 a day, 2 today, 3 a
    weekend day."""
    import calendar as cal
    import datetime
    today = today or datetime.date.today()
    lead = datetime.date(today.year, today.month, 1).weekday()
    n_days = cal.monthrange(today.year, today.month)[1]
    kinds = []
    for i in range(42):
        n = i - lead + 1
        if n < 1 or n > n_days:
            kinds.append(0)
        elif n == today.day:
            kinds.append(2)
        else:
            kinds.append(3 if i % 7 >= 5 else 1)
    return kinds


def vitreus_word_boxes(s):
    """Where Vitreus's calendar and reminders (desktopcards.plm), system
    monitor (desktopsysmon.plm) and sun clock (desktopsun.plm) write their
    words on the screen, from their scenes' own layout and their cards'
    places (each card's words are its zone's label, not told one by one):
    (widget, what, words, box, threshold). The dimmed days of the months
    either side and a reminder ticked off: 3:1."""
    out = []
    cal = s.zone("desktopcards", label="Move Calendar")
    if cal:
        x, y, w, h = cal["box"]
        cw, top, rh = (w - 28) / 7, y + 96, (h - 96 - 18) / 6
        out.append(("calendar", "title", "(month)", [x + 22, y + 20, 150, 24], LEGIBLE_LARGE))
        out.append(("calendar", "secondary", "(week)", [x + 22, y + 51, 52, 14], LEGIBLE_BODY))
        for q, day in enumerate(("MON", "TUE", "WED", "THU", "FRI", "SAT", "SUN")):
            out.append(("calendar", "weekday", day, [x + 14 + q * cw + cw / 2 - 13, y + 78, 26, 12], LEGIBLE_BODY))
        names = {0: "other month", 1: "day", 2: "today", 3: "weekend day"}
        for i, k in enumerate(month_kinds()):
            cx, cy = x + 14 + (i % 7) * cw + cw / 2, top + (i // 7) * rh + rh / 2
            out.append(("calendar", names[k], str(i), [cx - 12, cy - 9, 24, 18], LEGIBLE_LARGE if k == 0 else LEGIBLE_BODY))
    rem = s.zone("desktopcards", label="Move Reminders")
    if rem:
        x, y, w, h = rem["box"]
        out.append(("reminders", "title", "Reminders", [x + 22, y + 20, 116, 24], LEGIBLE_LARGE))
        out.append(("reminders", "secondary", "(count)", [x + 22, y + 51, 70, 14], LEGIBLE_BODY))
        out.append(("reminders", "button", "clear done", [x + w - 62 - 33, y + 25, 66, 14], LEGIBLE_BODY))
        for i, (words, need) in enumerate((("Water the plants", LEGIBLE_BODY), ("Call the bank", LEGIBLE_LARGE))):
            ry = y + 96 + i * 34 + 14
            out.append(("reminders", "item" if i == 0 else "item done", words, [x + 54, ry - 10, 8.2 * len(words), 20], need))
    sysmon = s.zone("desktopsysmon", label="Move system")
    if sysmon:
        # (the card is drawn from (18, -2) in its own units; its gauges at
        # 85, 200 and 315 with the graphics one, which the test host has;
        # the figure's box as wide as "100%", which a busy host shows)
        ox, oy = sysmon["box"][0] - 18, sysmon["box"][1] + 2
        for what, words, b, need in (("title", "(host)", [30, 21, 120, 19], LEGIBLE_BODY),
                                     ("figure", "(cpu %)", [58, 80, 54, 16], LEGIBLE_BODY),
                                     ("label", "CPU", [72, 101, 26, 9], LEGIBLE_BODY),
                                     ("label", "MEMORY", [179, 101, 42, 9], LEGIBLE_BODY),
                                     ("label", "NETWORK", [30, 165, 54, 14], LEGIBLE_BODY)):
            out.append(("system", what, words, [ox + b[0], oy + b[1], b[2], b[3]], need))
    sun = s.zone("desktopsun", label="Move sun clock")
    if sun:
        ox, oy = sun["box"][:2]
        out.append(("sun clock", "time", "(now)", [ox + 16, oy + 222, 96, 30], LEGIBLE_LARGE))
        for i, label in enumerate(("Sunrise", "Sunset", "Daylight")):
            cx = 420 - 16 - (2.5 - i) * 84
            out.append(("sun clock", "label", label, [ox + cx - 24, oy + 220, 48, 12], LEGIBLE_BODY))
    return out


def vitreus_digits(s):
    """The box round Vitreus's desktop clock (its glass digits, style 0) on
    the first output: x0, y0, x1, y1, or None."""
    try:
        fx, fy, hw, hh = (float(s.get("desktopclock", n)) for n in ("fx", "fy", "hw", "hh"))
    except ValueError:
        return None
    return (max(0, int(fx - hw - 16)), max(0, int(fy - hh - 16)), min(SIZE[0], int(fx + hw + 16)), min(SIZE[1], int(fy + hh + 16)))


def legibility_table(rows, path):
    """rows: (look, scheme, wallpaper, widget, what, label, ratio, threshold).
    Written as a table, the failures marked; returns the failures."""
    lines = [f"{'look':<8} {'scheme':<8} {'wallpaper':<12} {'widget':<10} {'what':<12} {'words':<14} ratio   need"]
    bad = []
    for r in rows:
        look, scheme, wp, widget, what, label, ratio, need = r
        mark = "" if ratio >= need else "  << under"
        if ratio < need:
            bad.append(r)
        lines.append(f"{look:<8} {scheme:<8} {wp:<12} {widget:<10} {what:<12} {label[:14]:<14} {ratio:5.2f}  {need:.1f}{mark}")
    # Each widget's worst per wallpaper and scheme, for the summary.
    worst = {}
    for r in rows:
        key = (r[0], r[1], r[2], r[3], r[4])
        if key not in worst or r[6] < worst[key][6]:
            worst[key] = r
    lines.append("")
    lines.append("worst of each kind:")
    for key, r in sorted(worst.items()):
        lines.append(f"{r[0]:<8} {r[1]:<8} {r[2]:<12} {r[3]:<10} {r[4]:<12} {r[6]:5.2f}  {r[7]:.1f}{'  << under' if r[6] < r[7] else ''}")
    with open(path, "w") as f:
        f.write("\n".join(lines) + "\n")
    return bad


def stable(read, seconds=3.0, timeout=45.0):
    """Waits until `read()` gives the same answer for `seconds`."""
    end = time.time() + timeout
    last, since = read(), time.time()
    while time.time() < end:
        time.sleep(0.5)
        now = read()
        if now != last:
            last, since = now, time.time()
        elif time.time() - since >= seconds:
            return now
    return last


def calm(s):
    """Waits for limen to settle, if it does: with material shaders kept
    on (`--legibility`) a look's glass that moves with time (Vitreus's
    frame) keeps it busy, as on a graphics card."""
    try:
        s.settle()
    except Failure:
        pass


def wallpaper_shown(s, name, spots=((330, 330), (1250, 690), (40, 600))):
    """A picture of the screen taken once the wallpaper has stopped
    changing (the look fades from the one before; a picture in the middle
    of it is of neither): the colours at a few places no widget covers, two
    pictures a second apart the same. The path of the last picture."""
    from PIL import Image
    last, path = None, None
    for _ in range(30):
        path = s.shot(name)
        im = Image.open(path).convert("RGB")
        now = [im.getpixel(p) for p in spots]
        if last is not None and all(max(abs(a - b) for a, b in zip(p, q)) <= 2 for p, q in zip(now, last)):
            return path
        last = now
        time.sleep(1)
    return path


def window_drawn(s, name, rect, quiet=2.0):
    """A picture of the screen taken once the window at `rect` (x, y, w, h)
    has stopped changing for `quiet` seconds: a window that has just mapped
    may show its plates before its words, the longer the busier the machine.
    Gives up after a time scaled by the machine's load. The path of the last
    picture."""
    from PIL import Image
    x, y, w, h = (int(v) for v in rect)
    box = (max(0, x), max(0, y), min(SIZE[0], x + w), min(SIZE[1], y + h))
    load = max(1.0, os.getloadavg()[0] / (os.cpu_count() or 1))
    end = time.time() + 30 * load
    last, since, path = None, time.time(), None
    while True:
        path = s.shot(name)
        now = Image.open(path).convert("L").crop(box).tobytes()
        if now != last:
            last, since = now, time.time()
        elif time.time() - since >= quiet:
            return path
        if time.time() > end:
            return path
        time.sleep(0.5)


def vitreus_widgets_placed(s):
    """Vitreus's desktop widgets on before it starts (their scenes' own
    files, as its Settings > Widgets leaves them): the calendar across the
    middle of the first output, the reminders at its right, the clock in
    the middle (its default), the system monitor bottom left, the sun clock
    bottom right."""
    data = s.env["XDG_DATA_HOME"]
    files = {
        "desktopcards": {"cal": {"shown": True, "gx": 11, "gy": 1, "monitor": "HEADLESS-1"},
                         "rem": {"shown": True, "gx": 22, "gy": 0, "monitor": "HEADLESS-1"}, "grid": 2},
        "desktopclock": {"shown": True, "use_12_hour": True, "size": 100, "style": 0, "position": "center",
                         "gx": -1, "gy": -1, "monitor": "HEADLESS-1", "grid": 2},
        "desktopsysmon": {"shown": True, "position": "bottom_left", "gx": -1, "gy": -1, "monitor": "HEADLESS-1",
                          "clarity": 1, "grid": 2},
        "desktopsun": {"shown": True, "position": "bottom_right", "gx": -1, "gy": -1, "monitor": "HEADLESS-1",
                       "clarity": 1, "ip_at": 0},
    }
    for scene, cfg in files.items():
        folder = os.path.join(data, "pleamar", scene)
        os.makedirs(folder, exist_ok=True)
        with open(os.path.join(folder, f"{scene}.json"), "w") as f:
            json.dump(cfg, f)
    with open(os.path.join(data, "pleamar", "desktopcards", "desktopcards-todos.json"), "w") as f:
        json.dump([{"t": "Water the plants", "done": 0}, {"t": "Call the bank", "done": 1}], f)


def vitreus_look_env(s):
    """The compat folder's hyprctl, the environment of the look's own
    programs (its entry's) and its run folder."""
    compat = os.path.join(PREFIX, "lib", "victi", "compat", "bin") if PREFIX else os.path.join(s.rt, "compat-bin")
    env = environ_of(part_pid(s, "look:entry"))
    look_env = dict(s.env, **{k: v for k, v in env.items() if k in ("PATH", "HYPRLAND_INSTANCE_SIGNATURE", "VICTI_LOOK_DIR", "VICTI_LOOK_TOKEN")})
    return os.path.join(compat, "hyprctl"), look_env, env.get("VICTI_LOOK_DIR", "")


def vitreus_start_cards(s, hypr, look_env, run_dir, write=True):
    """The calendar and the reminders put on the desktop while Vitreus runs,
    as its desktop editor's tiles do: their file written, their scene
    started by its keeper through `hyprctl dispatch exec`."""
    if write:
        vitreus_widgets_placed(s)
    keep = f"vitreus-keep {os.path.join(run_dir, 'desktopcards', 'desktopcards.plm')}"
    r = subprocess.run([hypr, "dispatch", f'hl.dsp.exec_cmd("{keep}")'], env=look_env, capture_output=True, text=True, timeout=10)
    check(r.returncode == 0, f"the calendar's scene started ({r.stdout.strip()} {r.stderr.strip()})")


def vitreus_theme_index(s, theme):
    """The place of a theme in Vitreus's list (its themes.json), for `emit theme_pick`."""
    path = os.path.join(s.env["XDG_DATA_HOME"], "pleamar", VITREUS, "themes.json")
    try:
        themes = json.load(open(path))
    except (OSError, ValueError):
        return None
    themes = themes.get("themes", themes) if isinstance(themes, dict) else themes
    for i, t in enumerate(themes):
        if isinstance(t, dict) and t.get("id") == theme:
            return i
    return None


def vitreus_legibility(s, wallpapers, themes=("glass",), strict=True, tag="vitreus", panels=True):
    """Vitreus's desktop widgets over each test picture (VictiDE's `msg
    wallpaper set`, which the look shows with awww and takes its colours
    from), in each of its themes: every word of the calendar, the
    reminders, the system monitor and the sun clock, and the clock's glass
    digits, measured off the screen (WCAG 2). Pictures OUT/TAG-THEME-WP.png;
    the table OUT/TAG-legibility.txt. With `panels`, the plates of its
    Control Center and its launcher too (`vitreus_panels_legibility`).
    The bar's words and those of each panel are also read one by one off
    the same pictures (`surface_words`: "words" rows). `strict`: the
    calendar's days, the clock's digits, the palette's ink on the panels
    and every word of the bar and the panels must reach their thresholds,
    with the bar's glass a material or not (when limen switches it off,
    scaena gives limen's own glass with the same dim)."""
    from PIL import Image
    folder = os.path.join(s.rt, "legibility-wallpapers")
    pictures = legibility_wallpapers(folder, SIZE, wallpapers)
    if not s.get("desktopcards", "cal_shown"):
        # (Vitreus starts it a few seconds after itself when its file says
        # so; not yet, or not at all: as its desktop editor would.)
        time.sleep(8)
        if not s.get("desktopcards", "cal_shown"):
            vitreus_start_cards(s, *vitreus_look_env(s), write=False)
    s.until(lambda: s.get("desktopcards", "cal_shown") in ("1", "true"), "Vitreus's calendar on the desktop", timeout=90)
    s.until(lambda: s.get("desktopclock", "shown") in ("1", "true"), "Vitreus's clock on the desktop", timeout=60)
    s.say(VITREUS, "fact panel none")
    s.pointer(SIZE[0] - 5, SIZE[1] // 2)
    rows = []
    for theme in themes:
        if theme != "glass":
            k = vitreus_theme_index(s, theme)
            if k is None:
                print(f"  legibility: no theme {theme} in Vitreus's list", flush=True)
                continue
            s.say(VITREUS, f"emit theme_pick {k}")
        else:
            k = vitreus_theme_index(s, "glass")
            if k is not None:
                s.say(VITREUS, f"emit theme_pick {k}")
        for wp in wallpapers:
            s.msg("wallpaper", "set", pictures[wp])
            time.sleep(3)
            stable(lambda: (s.get("desktopcards", "pal_tint_r"), s.get("desktopcards", "pal_ink_r"),
                            s.get("desktopclock", "pal_tint_r")), seconds=4)
            calm(s)
            path = wallpaper_shown(s, f"{tag}-{theme}-{wp}")
            for scene in ("desktopcards", "desktopsysmon", "desktopsun"):
                s.dump(f"{tag}-{theme}-{wp}-{scene}", scene)
            im = Image.open(path).convert("RGB")
            found = vitreus_widget_rows(s, im, f"{tag}-{theme}-{wp}")
            # The bar's words, against the wallpaper alone.
            off = " (no material)" if s.get(VITREUS, "materials.failed") not in ("", "0") else ""
            for words, ratio, need, what in surface_words(im, wallpaper_picture(pictures[wp], SIZE),
                                                          worded_boxes(s.describe(VITREUS), SIZE),
                                                          vitreus_palette_roles(s), bare=True):
                found.append(("bar", "words", f"{words[:24]} ({what}){off}", ratio, need))
            scheme = "light" if theme in ("milk",) else "dark"
            rows += [(tag, scheme if theme == "glass" else theme, wp) + r for r in found]
            if panels:
                more = vitreus_panels_legibility(s, path, wp, theme, tag)
                rows += more
                found += [r[3:] for r in more]
            print(f"  {theme} over {wp}: " + ", ".join(
                f"{w_} {what} {min(r[3] for r in found if r[0] == w_ and r[1] == what):.2f}"
                for w_, what in sorted({(r[0], r[1]) for r in found})), flush=True)
    bad = legibility_table(rows, os.path.join(s.out, f"{tag}-legibility.txt"))
    if strict:
        for look, scheme, wp, widget, what, label, ratio, need in bad:
            if widget == "clock" and label.endswith("(strips)"):
                print(f"  clock digits over {wp} not checked: limen switched their glass off ({ratio:.2f}:1)", flush=True)
            elif label.endswith("(no material)") and what != "words":
                print(f"  {widget} {what} over {wp} not checked: limen switched the bar's glass off ({ratio:.2f}:1)",
                      flush=True)
            elif widget == "calendar" and what in ("day", "weekend day", "today", "other month") or widget == "clock" \
                    or what == "ink words" and widget != "bar" or what == "words":
                check(False, f"{widget} {what} «{label}» over {wp} ({scheme}): {ratio:.2f}:1, {need}:1 needed")
        check(any(r[3] == "calendar" for r in rows) and any(r[3] == "clock" for r in rows),
              "the calendar's days and the clock's digits were measured")
    return rows


def vitreus_widget_rows(s, im, name):
    """Vitreus's desktop widgets' words measured off `im` (the screen with
    them, nothing open): every word of the calendar, the reminders, the
    system monitor and the sun clock (`vitreus_word_boxes`), and the
    clock's glass digits (tinted mint for a second picture, OUT/NAME-digits-
    marked.png: the difference is their strokes, `strokes_contrast`).
    (widget, what, words, ratio, need) each."""
    from PIL import Image
    # (today's number on its disc: measured against the disc, not the
    # card round it)
    found = [(widget, what, words, words_contrast(im, box, pad=2 if what == "today" else 4)[0], need)
             for widget, what, words, box, need in vitreus_word_boxes(s)]
    box = vitreus_digits(s)
    if box:
        s.say("desktopclock", "fact ghc 1", "fact gmc 1", "fact gsc 1")
        time.sleep(1.5)
        calm(s)
        ref = Image.open(s.shot(f"{name}-digits-marked")).convert("RGB")
        s.say("desktopclock", "fact ghc 0", "fact gmc 0", "fact gsc 0")
        time.sleep(1.5)
        calm(s)
        r, m_in, m_out, n = strokes_contrast(im, ref, box)
        # Glass digits are paths: limen draws them with scaena's body
        # glass; where it switches that off for time (lavapipe at its
        # usual budget), scaena gives limen's own glass in strips, with
        # the same dim and lift.
        failed = s.get("desktopclock", "materials.failed") not in ("", "0")
        found.append(("clock", "digits", f"{m_in:.2f}/{m_out:.2f}" + (" (strips)" if failed else ""), r,
                      LEGIBLE_LARGE))
    return found


def vitreus_role(s, scene, name):
    """A colour of Vitreus's palette as a scene of its has it (`pal_NAME_r`,
    `_g`, `_b` facts): 0..255 sRGB, or None."""
    try:
        return tuple(round(float(s.get(scene, f"pal_{name}_{c}")) * 255) for c in "rgb")
    except ValueError:
        return None


# Vitreus's surfaces with words on glass checked by `vitreus_panels_legibility`:
# (name, how it opens, its `panel` fact once open).
VITREUS_PANELS = [("control center", "emit controls_toggle", "controls"), ("launcher", "fact panel launch", "launch"),
                  ("calendar", "fact panel calendar", "calendar")]


def vitreus_panels_legibility(s, im_path, wp, theme, tag):
    """The plates under the words of Vitreus's Control Center and of its
    launcher (a menu) over the wallpaper shown: each opened, and every
    control its scene names there (its tiles, rows, sliders, buttons: the
    words lie on them) measured off the screen, its plate what most of its
    box is (the words cover little of it), the bar's below 70 px the bar.
    Against the worst plate of each surface (the lightest under light words,
    the darkest under dark ones), the contrast of the palette's words (ink, and faint for secondary and switched-off text) as
    the scene has them. And each of its words the scene names (`worded_boxes`)
    read off the same picture against the screen without it (`surface_words`),
    as "words" rows. Rows as `vitreus_legibility`'s."""
    from PIL import Image
    ink, faint = vitreus_role(s, "desktopcards", "ink"), vitreus_role(s, "desktopcards", "faint")
    roles = vitreus_palette_roles(s)
    base = Image.open(im_path).convert("RGB")
    # (the bar's words, which `vitreus_legibility` measures itself)
    s.say(VITREUS, "fact panel none")
    time.sleep(1)
    bar_words = {(w, tuple(round(v) for v in b)) for w, b, _ in worded_boxes(s.describe(VITREUS), SIZE)}
    rows = []
    for name, how, want in VITREUS_PANELS:
        s.say(VITREUS, "fact panel none")
        time.sleep(1)
        s.say(VITREUS, how)
        try:
            s.until(lambda: panel(s) == want, f"Vitreus's {name}", timeout=20)
        except Failure as e:
            print(f"  {name}: {e}", flush=True)
            continue
        time.sleep(2.5)
        calm(s)
        path = s.shot(f"{tag}-{theme}-{wp}-{name.replace(' ', '-')}")
        s.dump(f"{tag}-{theme}-{wp}-{name.replace(' ', '-')}", VITREUS)
        im = Image.open(path).convert("RGB")
        px = im.load()
        off = " (no material)" if s.get(VITREUS, "materials.failed") not in ("", "0") else ""
        scheme = "dark" if theme == "glass" else theme
        boxes = [x for x in worded_boxes(s.describe(VITREUS), SIZE)
                 if (x[0], tuple(round(v) for v in x[1])) not in bar_words]
        for words, ratio, need, what in surface_words(im, base, boxes, roles):
            rows.append((tag, scheme, wp, name, "words", f"{words[:24]} ({what}){off}", ratio, need))
        plates = []
        # The plate: what most of a control's box is, the words being the
        # lighter few (the darker few on a light theme's plates).
        at = 0.35 if ink and relative_luminance(ink) > 0.18 else 0.65
        for part in s.describe(VITREUS):
            if part.get("size") != [SIZE[0], SIZE[1]]:
                continue
            def walk(nodes):
                for n in nodes:
                    b = n.get("box")
                    if b and n.get("role") in ("button", "slider", "switch", "checkbox", "row", "item", "option") \
                            and 100 <= b[2] < SIZE[0] * 0.8 and b[3] < SIZE[1] * 0.8:
                        # (narrower ones are icons, switches and marks: no words lie on them)
                        lums = sorted(relative_luminance(px[i, j])
                                      for j in range(int(b[1]), min(SIZE[1], int(b[1] + b[3])), 2)
                                      for i in range(int(b[0]), min(SIZE[0], int(b[0] + b[2])), 2))
                        if lums:
                            plates.append((lums[int(len(lums) * at)], "bar" if b[1] + b[3] <= 70 else name, n.get("label", "")))
                    walk(n.get("children", []))
            walk(part.get("nodes", []))
        # The bar's glass is a material of the look's (waveglass.wgsl), with
        # the dim its words read by; limen switches it off when a frame of
        # it is too slow (lavapipe at its usual budget) and scaena gives
        # limen's own glass, with the same dim said by the body.
        for where in sorted({w for _, w, _ in plates}):
            # The worst plate: the lightest under light words, the darkest under dark ones.
            pick = max if at < 0.5 else min
            worst = pick((p for p in plates if p[1] == where), key=lambda p: p[0])
            for role, colour in (("ink", ink), ("faint", faint)):
                if colour:
                    L = relative_luminance(colour)
                    r = (max(L, worst[0]) + 0.05) / (min(L, worst[0]) + 0.05)
                    rows.append((tag, "dark" if theme == "glass" else theme, wp, where, f"{role} words",
                                 (worst[2][:14] or "(control)") + off, r, LEGIBLE_BODY))
        s.say(VITREUS, "fact panel none")
        s.until(lambda: panel(s) == "none", f"{name} closed", timeout=20)
    return rows


def victide_word_boxes(label, b):
    """Where VictiDE's large calendar and medium clock (widgets/types/
    calendar.scn, clock.scn) write their words, as boxes round each (their
    words are their zone's label, not told one by one): (widget, what,
    words, box on the screen, threshold)."""
    x, y, w, h = b
    out = []
    if label == "Calendar":
        cw, ch = (w - 32) / 7, (h - 96) / 6
        out.append(("calendar", "title", "(month)", [x + 16, y + 21, 90, 18], LEGIBLE_BODY))
        for i in range(7):
            out.append(("calendar", "weekday", "MTWTFSS"[i], [x + 16 + i * cw + cw / 2 - 7, y + 55, 14, 14], LEGIBLE_BODY))
        names = {0: "other month", 1: "day", 2: "today", 3: "day"}
        for i, k in enumerate(month_kinds()):
            cx, cy = x + 16 + (i % 7) * cw + cw / 2, y + 80 + (i // 7) * ch + ch / 2
            out.append(("calendar", names[k], str(i), [cx - 11, cy - 8, 22, 16], LEGIBLE_LARGE if k == 0 else LEGIBLE_BODY))
    else:
        digits = 64
        out.append(("clock", "time", "(time)", [x + w * 0.12, y + h / 2 - 0.2 * digits - 0.45 * digits, w * 0.76, 0.9 * digits],
                    LEGIBLE_LARGE))
        out.append(("clock", "date", "(date)", [x + w * 0.2, y + h / 2 + 0.46 * digits - 9, w * 0.6, 18], LEGIBLE_BODY))
    return out


def victide_legibility(s, wallpapers, schemes=("dark", "light"), strict=True, tag="victide"):
    """VictiDE's own desktop widgets (a large calendar and a clock, with the
    date) over each test picture, in both schemes: every word measured off
    the screen (WCAG 2). Pictures OUT/TAG-SCHEME-WP.png; the table
    OUT/TAG-legibility.txt. `strict`: every word reaches its threshold."""
    from PIL import Image
    folder = os.path.join(s.rt, "legibility-wallpapers")
    pictures = legibility_wallpapers(folder, SIZE, wallpapers)
    s.wm_action("focus-workspace", "7")
    for wid in [i["id"] for i in widget_items(s)]:
        s.msg("widgets", "remove", wid)
    cal = s.msg("widgets", "add", "calendar", "HEADLESS-1")
    clock = s.msg("widgets", "add", "clock", "HEADLESS-1")
    s.msg("widgets", "size", cal, "l")
    s.until(lambda: s.zone(WIDGETS1, label="Calendar") is not None and s.zone(WIDGETS1, label="Clock") is not None,
            "the calendar and the clock on the desktop", timeout=60)
    # Across the middle of the output, where the split picture changes.
    for wid, label, y in ((cal, "Calendar", 56), (clock, "Clock", 440)):
        b = widget_box(s, WIDGETS1, label)
        s.msg("widgets", "move", wid, str(round(SIZE[0] / 2 - b[2] / 2)), str(y))
    time.sleep(1)
    rows = []
    for scheme in schemes:
        s.write_config("victi.toml", f"version = 1\n[appearance]\nscheme = \"{scheme}\"\n")
        for wp in wallpapers:
            s.msg("wallpaper", "set", pictures[wp])
            time.sleep(1)
            calm(s)
            path = wallpaper_shown(s, f"{tag}-{scheme}-{wp}")
            s.dump(f"{tag}-{scheme}-{wp}", WIDGETS1)
            im = Image.open(path).convert("RGB")
            found = []
            for label in ("Calendar", "Clock"):
                b = widget_box(s, WIDGETS1, label)
                if b is not None:
                    for widget, what, word, box, need in victide_word_boxes(label, b):
                        found.append((widget, what, word, words_contrast(im, box)[0], need))
            rows += [(tag, scheme, wp) + r for r in found]
            print(f"  {scheme} over {wp}: " + ", ".join(
                f"{w_} {min(r[3] for r in found if r[0] == w_):.2f}" for w_ in sorted({r[0] for r in found})), flush=True)
    s.write_config("victi.toml", "version = 1\n")
    bad = legibility_table(rows, os.path.join(s.out, f"{tag}-legibility.txt"))
    if strict:
        for look, scheme, wp, widget, what, label, ratio, need in bad:
            check(False, f"VictiDE's {widget} «{label}» over {wp} ({scheme}): {ratio:.2f}:1, {need}:1 needed")
        check(any(r[3] == "calendar" for r in rows) and any(r[3] == "clock" for r in rows),
              "VictiDE's calendar and clock were measured")
    for wid in (cal, clock):
        s.msg("widgets", "remove", wid)
    s.msg("wallpaper", "reset")
    return rows


# ── every surface's words over any wallpaper ────────────────────

_LUMINANCE = {}


def luminance_of(rgb):
    """`relative_luminance`, remembered by colour (a picture has few)."""
    key = tuple(rgb[:3])
    v = _LUMINANCE.get(key)
    if v is None:
        v = _LUMINANCE[key] = relative_luminance(key)
    return v


def glyph_contrast(px, size, box, roles=(), grow=3, textlike=False, clip=None):
    """WCAG's contrast of the words inside `box` (x, y, w, h, screen pixels)
    read off a picture (`px`, PIL's pixel access; `size` its size), the box
    grown by `grow` px. The words are what stands out from the box's median
    (lighter or darker, whichever stands out more): their colour is the
    extreme (the 99.5th percentile of relative luminance for light words,
    the 0.5th for dark ones: the glyphs' cores); the plate is what lies
    right round them, from 2 to 6 px off the words (the eye reads a word
    against that, not against a control's edge or its shadow further off),
    at its worst (its 85th percentile under light words, its 15th under dark
    ones: a highlight band or a busy backdrop behind them counts). `roles`: (name,
    rgb) of colours words are drawn in (a palette's ink and faint): where
    six or more of the words' pixels are that colour, that colour against
    the plate counts too, the worst of all (secondary words in a box with
    stronger ones); a pixel next to one drawn more strongly is not one of
    them (a stronger glyph's smoothed edge passes through a fainter role's
    colour: a large hour drawn in ink read as faint). `textlike`: only where what stands out is cut three
    times or more along three rows or more (letters, an icon), not a card's
    edge, a separator or a rounded corner (a box laid on a picture with no
    description: `window_cells`). Returns (ratio, words, plate, what,
    height: how tall the words' glyphs are, px) or None where no words
    stand out (an empty box, a plain plate). `clip`: (x0, y0, x1, y1) the
    box, grown, stays inside (`surface_part`)."""
    W, H = size
    x, y, w, h = box
    x0, y0 = max(0, int(x - grow)), max(0, int(y - grow))
    x1, y1 = min(W, int(x + w + grow + 0.999)), min(H, int(y + h + grow + 0.999))
    if clip:
        x0, y0, x1, y1 = max(x0, clip[0]), max(y0, clip[1]), min(x1, clip[2]), min(y1, clip[3])
    if x1 - x0 < 4 or y1 - y0 < 4:
        return None
    step = 2 if (x1 - x0) * (y1 - y0) > 60000 else 1
    lum, cols = {}, {}
    for j in range(y0, y1, step):
        for i in range(x0, x1, step):
            c = px[i, j][:3]
            cols[(i, j)] = c
            lum[(i, j)] = luminance_of(c)
    values = sorted(lum.values())
    if len(values) < 30:
        return None
    n = len(values) - 1
    m = values[n // 2]
    hi, lo = values[min(n, round(0.995 * n))], values[round(0.005 * n)]
    light = contrast_ratio(hi, m) >= contrast_ratio(lo, m)
    ext = hi if light else lo
    if contrast_ratio(ext, m) < 1.15:
        return None
    # Halfway between the plate and the words, in contrast.
    t = ((ext + 0.05) * (m + 0.05)) ** 0.5 - 0.05
    words = [k for k, v in lum.items() if (v > t if light else v < t)]
    if textlike:
        rows = {}
        for (i, j) in words:
            rows.setdefault(j, []).append(i)
        cut = 0
        for xs in rows.values():
            xs.sort()
            if 1 + sum(1 for a, b in zip(xs, xs[1:]) if b - a > step) >= 3:
                cut += 1
        if cut < 3:
            return None
    def grown(points, r):
        out = set()
        reach = range(-r * step, r * step + 1, step)
        for (i, j) in points:
            for di in reach:
                for dj in reach:
                    out.add((i + di, j + dj))
        return out
    near = grown(words, 1)
    ring = grown(words, 6 // step if step > 1 else 6)
    plate = [v for k, v in lum.items() if k in ring and k not in near]
    if len(plate) < 10:
        return None
    back = percentile(plate, 85 if light else 15)
    ratio = max(1.0, (ext + 0.05) / (back + 0.05) if light else (back + 0.05) / (ext + 0.05))
    what = "words"
    def stronger_by(k, L):
        # A neighbour drawn more strongly than `L` (further from the plate):
        # `k` is then the edge of stronger words, its colour on its way
        # from theirs to the plate's, not words drawn in that colour.
        i, j = k
        for di in (-step, 0, step):
            for dj in (-step, 0, step):
                v = lum.get((i + di, j + dj))
                if v is not None and (v > L if light else v < L) and contrast_ratio(v, L) >= 1.12:
                    return True
        return False

    for name, rgb in roles:
        if not rgb:
            continue
        L = luminance_of(rgb)
        hits = sum(
            1
            for k in words
            if max(abs(a - b) for a, b in zip(cols[k], rgb)) <= 10 and not stronger_by(k, L)
        )
        if hits >= 6:
            r = max(1.0, (L + 0.05) / (back + 0.05) if light else (back + 0.05) / (L + 0.05))
            if r < ratio:
                ratio, what = r, name
    ys = sorted(j for (_, j) in words)
    height = ys[round(0.98 * (len(ys) - 1))] - ys[round(0.02 * (len(ys) - 1))] + step if ys else 0
    return (ratio, ext, back, what, height)


def changed_share(px, ref, size, box, step=3):
    """How much of `box` (x, y, w, h) differs between two pictures (more
    than 12 in a channel): 0 to 1."""
    W, H = size
    x, y, w, h = (int(v) for v in box)
    n = d = 0
    for j in range(max(0, y), min(H, y + h), step):
        for i in range(max(0, x), min(W, x + w), step):
            n += 1
            a, b = px[i, j], ref[i, j]
            if max(abs(a[0] - b[0]), abs(a[1] - b[1]), abs(a[2] - b[2])) > 12:
                d += 1
    return d / n if n else 0.0


def worded_boxes(parts, size, screen=0, origin=(0, 0), cards=False):
    """What a scene's description (`describe json`) says is written where:
    (words, box on the screen, kind) for each loose text and each zone with
    a label (a zone's words are its label), on its surfaces as big as the
    screen that are on screen `screen` (a scene with a copy per monitor
    names them "(screen N)"); `origin` added to their boxes. A zone kept
    from a screen reader or scrolled out of view, one under another, an
    inactive one (WCAG asks no contrast of a control that is off), a
    slider (its words are beside it) and a field (a few typed letters in a
    wide box: what is read there is the field's plate; its placeholder is
    scaena's text colour at 70 %) are left out; so are boxes too small
    for a word or as big as a panel (a pane's catch-all zone; a zone over a
    whole card, 300 by 150 or more, with no text of its own: its edge is not
    a glyph). Kinds:
    "large" (a loose text 24 px tall or more, about 18 pt: large text, 3:1),
    "words" (4.5:1), "icon" (a zone with no text in it: what it shows is a
    glyph, 3:1 as a graphic; "words" if its label is a number, as a
    calendar's day). A zone with texts in it is left to them. `cards`: a
    zone over a whole card with a label and no texts in it (Vitreus's
    overview: a workspace's card says "1 0 windows Nothing here") is cut
    into cells (`window_cells`), its words found by the pixels; only where
    the cards hold words and no pictures (the dashboard's cards hold
    illustrations and gauges, which cells would count as words)."""
    out = []

    def texts(nodes, into):
        for n in nodes:
            if n.get("role") == "text" and n.get("box") and not n.get("off_view"):
                into.append(n["box"])
            texts(n.get("children", []), into)
        return into

    def walk(nodes, inside):
        for n in nodes:
            b, label = n.get("box"), (n.get("label") or "").strip()
            if b and label and not n.get("off_view") and not n.get("covered_by") and not n.get("secret") \
                    and n.get("active") is not False and n.get("role") not in ("slider", "field") and 6 <= b[2] <= size[0] * 0.7 and 6 <= b[3] <= size[1] * 0.45:
                if n.get("role") == "text":
                    out.append((label, [b[0] + origin[0], b[1] + origin[1], b[2], b[3]],
                                "large" if b[3] >= 24 else "words"))
                elif not any(b[0] <= t[0] + t[2] / 2 <= b[0] + b[2] and b[1] <= t[1] + t[3] / 2 <= b[1] + b[3]
                             for t in inside):
                    if not (b[2] > 300 and b[3] > 150):
                        # (one labelled with a number shows it: a calendar's day)
                        out.append((label, [b[0] + origin[0], b[1] + origin[1], b[2], b[3]],
                                    "words" if label.isdigit() else "icon"))
                    elif cards:
                        out.extend((f"{label} (cell)", box, kind) for _, box, kind
                                   in window_cells((b[0] + origin[0], b[1] + origin[1], b[2], b[3]), size))
            walk(n.get("children", []), inside)
    for p in parts:
        if p.get("kind") == "popup" or p.get("size") != [size[0], size[1]]:
            continue
        m = re.search(r"screen (\d+)", p.get("name", ""))
        if (int(m.group(1)) if m else 0) != screen:
            continue
        walk(p.get("nodes", []), texts(p.get("nodes", []), []))
    return out


def picture_offset(px, ref, size, step=16):
    """How the picture's colours stand off `ref`'s where most of the screen
    is: the median difference of each channel over the whole screen. 0 for
    a screenshot taken before a surface opened; for the wallpaper's file,
    what showing it changed (a tint of 12 to 14 in red under Vitreus)."""
    W, H = size
    d = ([], [], [])
    for j in range(0, H, step):
        for i in range(0, W, step):
            a, b = px[i, j], ref[i, j]
            for c in range(3):
                d[c].append(a[c] - b[c])
    return tuple(sorted(v)[len(v) // 2] if v else 0 for v in d)


def surface_part(px, ref, size, box, offset=(0, 0, 0)):
    """`box` (x, y, w, h) less its edge rows and columns where the picture
    is what `ref` is, `offset` added (`picture_offset`; nine tenths of
    their pixels within 6 in a channel: a surface's plate differs by more,
    a dim glass over a dark picture by 12 or more): what lies there is not
    the surface. (x0, y0, x1, y1), a side only where something was taken
    off it (open, as the picture's edge, where nothing was); None where
    nothing was or too little is left. (A zone the words lie in may reach
    past the surface's plate: Vitreus's bar is laid with strips 65 px
    tall, each named after the words in it, over a plate 50 px tall; read
    whole, the wallpaper above and below was taken for the words, «11» at
    1.94:1.)"""
    W, H = size
    x, y, w, h = box
    x0, y0 = max(0, int(x)), max(0, int(y))
    x1, y1 = min(W, int(x + w + 0.999)), min(H, int(y + h + 0.999))

    def same(i, j):
        a, b = px[i, j], ref[i, j]
        return max(abs(a[c] - b[c] - offset[c]) for c in range(3)) <= 6

    def row(j):
        return sum(1 for i in range(x0, x1) if same(i, j)) >= 0.9 * (x1 - x0)

    def col(i):
        return sum(1 for j in range(y0, y1) if same(i, j)) >= 0.9 * (y1 - y0)
    while y0 < y1 and row(y0):
        y0 += 1
    while y1 > y0 and row(y1 - 1):
        y1 -= 1
    while x0 < x1 and col(x0):
        x0 += 1
    while x1 > x0 and col(x1 - 1):
        x1 -= 1
    if x1 - x0 < 4 or y1 - y0 < 4:
        return None
    a = (max(0, int(x)), max(0, int(y)), min(W, int(x + w + 0.999)), min(H, int(y + h + 0.999)))
    cut = (x0 if x0 > a[0] else 0, y0 if y0 > a[1] else 0, x1 if x1 < a[2] else W, y1 if y1 < a[3] else H)
    return cut if cut != (0, 0, W, H) else None


def surface_words(im, ref, boxes, roles, least=0.25, bare=False):
    """Each box of `boxes` (words, box, kind) whose pixels differ from
    `ref` (the same screen without the surface: what was there before it
    opened, or the wallpaper alone) in `least` of it or more, measured with
    `glyph_contrast`: (words, ratio, need, what) for each with words seen.
    `bare`: `ref` is the picture alone, no surface on it (the wallpaper):
    each box is measured inside what of it is the surface (`surface_part`;
    where `ref` has surfaces too, as the screen before a panel opened with
    the bar on it, what is the same in both is not therefore none)."""
    size = im.size
    px, rp = im.load(), ref.load()
    offset = picture_offset(px, rp, size) if bare else None
    out = []
    seen = set()
    for label, box, kind in boxes:
        key = (label, tuple(round(v) for v in box))
        if key in seen:
            continue
        seen.add(key)
        if changed_share(px, rp, size, box) < least:
            continue
        got = glyph_contrast(px, size, box, roles, textlike=kind == "cell", clip=surface_part(px, rp, size, box, offset) if bare else None)
        if got is None:
            continue
        # (a number drawn 17 px tall or more, the height of a digit at
        # 24 px, is large text: a clock's time a zone is laid over)
        big = kind == "words" and label.isdigit() and got[4] >= 17
        need = LEGIBLE_LARGE if kind in ("large", "icon") or big else LEGIBLE_BODY
        out.append((label, got[0], need, got[3] if kind == "words" else f"{got[3]}, {kind}"))
        MARKS.append((box, got[0], need))
    return out


# What `surface_words` measured since `take_marks` last took them: (box,
# ratio, need), for the picture's marked copy (`small_copy`).
MARKS = []


def take_marks():
    out = list(MARKS)
    MARKS.clear()
    return out


def wallpaper_picture(path, size):
    """The test picture as it fills the screen (scaled to cover, cut to
    the middle), for comparing the screen with it."""
    from PIL import Image
    with Image.open(path) as w:
        w = w.convert("RGB")
        k = max(size[0] / w.width, size[1] / w.height)
        w = w.resize((max(size[0], round(w.width * k)), max(size[1], round(w.height * k))))
        x, y = (w.width - size[0]) // 2, (w.height - size[1]) // 2
        return w.crop((x, y, x + size[0], y + size[1]))


def surfaces_table(rows, path):
    """rows: (look, theme, wallpaper, surface, words, ratio, need, what).
    Every row, the failures marked; then the worst of each surface in each
    theme over each wallpaper; then, per surface and theme, the worst over
    all wallpapers. Returns the failures."""
    lines = [f"{'look':<14} {'theme':<10} {'wallpaper':<12} {'surface':<22} {'words':<26} ratio  need  what"]
    bad = []
    for r in rows:
        look, theme, wp, surface, words, ratio, need, what = r
        under = ratio < need
        if under:
            bad.append(r)
        lines.append(f"{look:<14} {theme:<10} {wp:<12} {surface:<22} {words[:26]:<26} {ratio:5.2f}  {need:.1f}  {what}"
                     + ("  << under" if under else ""))

    def worst_of(key):
        w = {}
        for r in rows:
            k = key(r)
            # by how far under its own threshold it is
            if k not in w or r[5] / r[6] < w[k][5] / w[k][6]:
                w[k] = r
        return w
    lines += ["", "worst of each surface, theme and wallpaper (ratio / need):"]
    for k, r in sorted(worst_of(lambda r: (r[0], r[1], r[3], r[2])).items()):
        lines.append(f"{r[0]:<14} {r[1]:<10} {r[3]:<22} {r[2]:<12} {r[5]:5.2f} / {r[6]:.1f}  {r[4][:30]}"
                     + ("  << under" if r[5] < r[6] else ""))
    lines += ["", "worst of each surface and theme over every wallpaper:"]
    for k, r in sorted(worst_of(lambda r: (r[0], r[1], r[3])).items()):
        lines.append(f"{r[0]:<14} {r[1]:<10} {r[3]:<22} {r[5]:5.2f} / {r[6]:.1f}  over {r[2]:<12} {r[4][:30]}"
                     + ("  << under" if r[5] < r[6] else ""))
    with open(path, "w") as f:
        f.write("\n".join(lines) + "\n")
    return bad


def small_copy(path, marks=None):
    """The picture kept as a JPEG beside it (a run of every surface takes
    a thousand): the PNG goes. With `marks` (`take_marks`), each box
    measured is outlined on it, green where it reads, red where not, its
    ratio beside it. The JPEG's path."""
    from PIL import Image, ImageDraw
    jpg = path[:-4] + ".jpg"
    with Image.open(path) as im:
        im = im.convert("RGB")
        if marks:
            d = ImageDraw.Draw(im)
            for (x, y, w, h), ratio, need in marks:
                c = (40, 200, 60) if ratio >= need else (230, 30, 30)
                d.rectangle([x, y, x + w, y + h], outline=c)
                d.text((x + 1, y + h + 1), f"{ratio:.1f}", fill=c)
        im.save(jpg, quality=88)
    os.remove(path)
    return jpg


# Vitreus's themes (themes/*.toml; `glass` takes Iris's colours from the
# wallpaper), its bar's layouts (Settings > Bar, `bar_pick_pos`).
VITREUS_THEMES = ["glass", "retro", "uwu", "cyber", "milk", "doodle", "paper", "proxy"]
VITREUS_LAYOUTS = {1: "frame-left", 2: "frame-right", 3: "frame-top", 4: "frame-bottom", 5: "notches"}

# Vitreus's surfaces with words, for `vitreus_surfaces_legibility`: (name,
# lines said to its scene to open it, its `panel` once open or None, lines
# to close it). Others are opened in place: a notification's toast, the
# volume's pill, the tray item's menu and what it says on hover.
VITREUS_WORDED = [
    ("launcher", ["emit launch_toggle"], "launch", ["fact panel none"]),
    ("control center", ["emit controls_toggle"], "controls", ["fact panel none"]),
    ("controls network", ["fact panel controls", "fact panel_sub netview"], "controls", ["fact panel_sub none", "fact panel none"]),
    ("controls bluetooth", ["fact panel controls", "fact panel_sub btview"], "controls", ["fact panel_sub none", "fact panel none"]),
    ("power window", ["fact panel controls", "fact panel_sub powview"], "controls", ["fact panel_sub none", "fact panel none"]),
    ("calendar", ["fact dash_tab dtab_cal", "fact panel calendar"], "calendar", ["fact panel none"]),
    ("notification centre", ["fact dash_tab dtab_ntf", "fact panel calendar"], "calendar", ["fact panel none", "fact dash_tab dtab_cal"]),
    ("media", ["fact panel player"], "player", ["fact panel none"]),
    ("tray", ["fact panel tray"], "tray", ["fact panel none"]),
    ("battery", ["fact panel battery"], "battery", ["fact panel none"]),
    ("wallpaper picker", ["emit wp_picker_toggle"], None, ["emit wp_picker_toggle"]),
    ("overview", ["emit ov_toggle"], None, ["emit ov_toggle"]),
    ("dashboard", ["emit dash_toggle"], None, ["emit dash_toggle"]),
    ("osd brightness", ["emit bright_key 0.6"], None, []),
    ("osd lock keys", ["emit lockkeys"], None, []),
    ("settings", ["emit settings_toggle"], "settings", ["fact panel none"]),
    ("settings theme", ["emit settings_toggle", "fact set_page pg_theme"], "settings", ["fact panel none"]),
    ("settings glass", ["emit settings_toggle", "fact set_page pg_glass"], "settings", ["fact panel none"]),
    ("settings bar", ["emit settings_toggle", "fact set_page pg_bar"], "settings", ["fact panel none"]),
    ("settings about", ["emit settings_toggle", "fact set_page pg_about"], "settings", ["fact panel none"]),
    # (VictiDE's pages, by their place in the settings interface's list:
    # filled in by `vitreus_surfaces_legibility`)
    ("settings victide", None, "settings", ["fact panel none"]),
]


def vitreus_palette_roles(s):
    """Vitreus's ink and faint as its scene has them now: (name, rgb)."""
    out = []
    for name in ("ink", "faint"):
        rgb = vitreus_role(s, VITREUS, name) or vitreus_role(s, "desktopcards", name)
        if rgb:
            out.append((name, rgb))
    return out


def vitreus_open(s, opens, want, wait=2.5):
    """Opens one of Vitreus's surfaces: `opens` said, its `panel` waited
    for when one is given. Whether it opened."""
    s.say(VITREUS, "fact panel none")
    time.sleep(0.8)
    for line in opens:
        s.say(VITREUS, line)
    if want:
        try:
            s.until(lambda: panel(s) == want, f"Vitreus's {want}", timeout=20)
        except Failure as e:
            print(f"  {want}: {e}", flush=True)
            return False
    time.sleep(wait)
    calm(s)
    return True


def vitreus_surfaces_legibility(s, wallpapers, themes, tag="vsurf", surfaces=None, layouts=(), widgets=True,
                                small=True, few=None):
    """Every surface of Vitreus with words, over each test picture, in each
    of its themes: the base screen (its bar, measured against the
    wallpaper alone), its desktop widgets (`vitreus_widget_rows`), then each
    surface of VITREUS_WORDED (or those named in `surfaces`) and a
    notification's toast, the volume's pill, the tray item's menu and what
    it says on hover, opened one at a time and measured against the screen
    without it; in the themes of `layouts`, the bar in each of its other
    layouts. Words found from the scene's description (`worded_boxes`),
    their contrast read off the screen (`glyph_contrast`, with the
    palette's ink and faint). Pictures OUT/TAG-THEME-WP-SURFACE (JPEG with
    `small`); the table OUT/TAG-legibility.txt (`surfaces_table`). Returns
    the rows. `few`: the wallpapers for the themes other than Glass (whose
    colours are not the wallpaper's), else the same."""
    from PIL import Image
    folder = os.path.join(s.rt, "legibility-wallpapers")
    pictures = legibility_wallpapers(folder, SIZE, sorted(set(wallpapers) | set(few or [])))
    wanted = [w for w in VITREUS_WORDED if surfaces is None or w[0] in surfaces]
    extra = [n for n in ("toast", "osd volume", "tray menu", "tooltip") if surfaces is None or n in surfaces]
    if widgets:
        if not s.get("desktopcards", "cal_shown") in ("1", "true"):
            time.sleep(8)
            if not s.get("desktopcards", "cal_shown") in ("1", "true"):
                vitreus_start_cards(s, *vitreus_look_env(s), write=False)
        s.until(lambda: s.get("desktopcards", "cal_shown") in ("1", "true"), "Vitreus's calendar on the desktop", timeout=90)
    tray_at = None
    if "tray menu" in extra or "tooltip" in extra or any(w[0] == "tray" for w in wanted):
        s.spawn("leg-tray", [sys.executable, os.path.join(HERE, "sni_item.py"), "applications-games", "Rich item"],
                env=dict(s.env, SNI_MENU="rich"))
    for i, (summary, body) in enumerate((("Design review in 5 minutes", "Room 2, with the shell team"),
                                         ("Download complete", "report-2026.pdf finished downloading: 4.2 MB"),
                                         ("Backup finished", "312 files, 1.4 GB, no errors"))):
        subprocess.run(["notify-send", "-a", ("Calendar", "Files", "Backup")[i], summary, body], env=s.env, timeout=10)
    # VictiDE's Appearance page in its settings sidebar.
    try:
        pages = json.loads(s.msg("settings", "pages"))
        k = next(k for k, p in enumerate(pages) if p["id"] == "appearance")
        wanted = [(n, o if o is not None else ["emit settings_toggle", "fact set_page pg_victi", f"fact vd_sel {k}",
                                                  f"emit vd_page {k}"], w, c) for n, o, w, c in wanted]
    except (Failure, ValueError, StopIteration):
        wanted = [w for w in wanted if w[1] is not None]
    rows = []
    out_path = os.path.join(s.out, f"{tag}-legibility.txt")

    def keep(path, marks=None):
        return small_copy(path, take_marks() if marks is None else marks) if small else path

    for theme in themes:
        k = vitreus_theme_index(s, theme)
        if k is None:
            print(f"  legibility: no theme {theme} in Vitreus's list", flush=True)
            continue
        s.say(VITREUS, "fact panel none")
        s.say(VITREUS, f"emit theme_pick {k}")
        time.sleep(2)
        for wp in (few if few and theme != "glass" else wallpapers):
            t0 = time.time()
            s.say(VITREUS, "fact panel none")
            s.msg("wallpaper", "set", pictures[wp])
            time.sleep(3)
            stable(lambda: (s.get(VITREUS, "pal_tint_r"), s.get(VITREUS, "pal_ink_r"),
                            s.get(VITREUS, "pal_faint_r")), seconds=4)
            s.pointer(SIZE[0] - 5, SIZE[1] // 2)
            calm(s)
            base_path = wallpaper_shown(s, f"{tag}-{theme}-{wp}-base")
            base = Image.open(base_path).convert("RGB")
            plain = wallpaper_picture(pictures[wp], SIZE)
            roles = vitreus_palette_roles(s)
            off = " (no material)" if s.get(VITREUS, "materials.failed") not in ("", "0") else ""
            here = []

            def add(surface, found):
                for words, ratio, need, what in found:
                    here.append((tag, theme, wp, surface, words + off if surface.startswith("bar") else words,
                                 ratio, need, what))
            at_rest = worded_boxes(s.describe(VITREUS), SIZE)
            take_marks()
            add("bar", surface_words(base, plain, at_rest, roles))
            base_marks = take_marks()
            # (a surface's own words: not the bar's, measured above, which
            # a panel growing out of it leaves where they are, give or take
            # a few pixels and the minute on the clock: whatever lies in the
            # band the bar's words take at rest is the bar's)
            bar_words = {(w, tuple(round(v) for v in b)) for w, b, _ in at_rest}
            band = None
            if at_rest:
                band = (min(b[0] for _, b, _ in at_rest) - 4, min(b[1] for _, b, _ in at_rest) - 4,
                        max(b[0] + b[2] for _, b, _ in at_rest) + 4, max(b[1] + b[3] for _, b, _ in at_rest) + 4)
                if band[3] - band[1] > 160 and band[2] - band[0] > 160:
                    band = None

            def own(boxes):
                def in_band(b):
                    cx, cy = b[0] + b[2] / 2, b[1] + b[3] / 2
                    return band is not None and band[0] <= cx <= band[2] and band[1] <= cy <= band[3]
                return [x for x in boxes
                        if (x[0], tuple(round(v) for v in x[1])) not in bar_words and not in_band(x[1])]
            if widgets:
                for widget, what, words, ratio, need in vitreus_widget_rows(s, base, f"{tag}-{theme}-{wp}"):
                    here.append((tag, theme, wp, f"widget {widget}", f"{what} {words}", ratio, need, "words"))
            for name, opens, want, closes in wanted:
                if not vitreus_open(s, opens, want):
                    here.append((tag, theme, wp, name, "(did not open)", 0.0, LEGIBLE_BODY, "-"))
                    continue
                path = s.shot(f"{tag}-{theme}-{wp}-{name.replace(' ', '-')}")
                im = Image.open(path).convert("RGB")
                add(name, surface_words(im, base, own(worded_boxes(s.describe(VITREUS), SIZE, cards=name == "overview")), roles))
                keep(path)
                for line in closes:
                    s.say(VITREUS, line)
                time.sleep(1)
            for name in extra:
                s.say(VITREUS, "fact panel none")
                time.sleep(0.8)
                if name == "toast":
                    subprocess.run(["notify-send", "-a", "Mail", "A new message", "From the team: the review moved to 3 pm"],
                                   env=s.env, timeout=10)
                    try:
                        s.until(lambda: any("A new message" in w for w, _, _ in worded_boxes(s.describe(VITREUS), SIZE)),
                                "the notification", timeout=15)
                    except Failure as e:
                        print(f"  toast: {e}", flush=True)
                    # (its slide in and its words' fade, which come after
                    # its plate; it goes by itself, so no waiting for the
                    # glass to settle, as for the OSD)
                    time.sleep(1.5)
                elif name == "osd volume":
                    s.debug("key 115 press")
                    s.debug("key 115 release")
                    # (its slide in, and its words after its plate)
                    time.sleep(1.5)
                elif name in ("tray menu", "tooltip"):
                    at = vitreus_where(s, "Rich item")
                    if at is None:
                        here.append((tag, theme, wp, name, "(no tray item)", 0.0, LEGIBLE_BODY, "-"))
                        continue
                    if name == "tray menu":
                        s.click(*at, button=BTN_RIGHT)
                        try:
                            s.until(lambda: vitreus_where(s, "Open window") is not None, "the item's menu", timeout=20)
                        except Failure as e:
                            print(f"  tray menu: {e}", flush=True)
                        time.sleep(1.2)
                    else:
                        s.pointer(*at)
                        time.sleep(1.4)
                if name not in ("toast", "osd volume"):
                    calm(s)
                path = s.shot(f"{tag}-{theme}-{wp}-{name.replace(' ', '-')}")
                im = Image.open(path).convert("RGB")
                add(name, surface_words(im, base, own(worded_boxes(s.describe(VITREUS), SIZE, cards=name == "overview")), roles))
                keep(path)
                if name == "osd volume":
                    s.debug("key 114 press")
                    s.debug("key 114 release")
                s.pointer(SIZE[0] - 5, SIZE[1] // 2)
                s.say(VITREUS, "fact panel none")
                time.sleep(1)
            if theme in layouts:
                for pos, name in VITREUS_LAYOUTS.items():
                    s.say(VITREUS, f"emit bar_pick_pos {pos}")
                    time.sleep(4)
                    calm(s)
                    path = s.shot(f"{tag}-{theme}-{wp}-bar-{name}")
                    im = Image.open(path).convert("RGB")
                    add(f"bar {name}", surface_words(im, plain, worded_boxes(s.describe(VITREUS), SIZE), roles))
                    keep(path)
                s.say(VITREUS, "emit bar_pick_pos 0")
                time.sleep(4)
            keep(base_path, base_marks)
            rows += here
            worst = {}
            for r in here:
                if r[3] not in worst or r[5] / r[6] < worst[r[3]][5] / worst[r[3]][6]:
                    worst[r[3]] = r
            print(f"  {theme} over {wp} ({time.time() - t0:.0f} s): " + ", ".join(
                f"{k_} {r[5]:.2f}{'!' if r[5] < r[6] else ''}" for k_, r in sorted(worst.items())), flush=True)
            surfaces_table(rows, out_path)
    surfaces_table(rows, out_path)
    s.say(VITREUS, "fact panel none")
    return rows


def vitreus_where(s, label):
    """The centre of the first zone with that label on the first monitor."""
    for p in s.describe(VITREUS):
        m = re.search(r"screen (\d+)", p.get("name", ""))
        if m and m.group(1) != "0":
            continue

        def walk(nodes):
            for n in nodes:
                if n.get("label") == label and n.get("role") != "text" and not n.get("off_view") and n.get("active", True):
                    yield n
                yield from walk(n.get("children", []))
        for n in walk(p.get("nodes", [])):
            return centre(n["box"])
    return None


def victide_layer_boxes(s, size):
    """VictiDE's own scenes on the first output: (words, box on the screen,
    kind) from each mapped layer's scene (its namespace is the name it
    answers to), its boxes moved by the layer's place."""
    out = []
    for l in s.state().get("layers", []):
        if not l.get("mapped"):
            continue
        r = l.get("rect") or [0, 0, 0, 0]
        if r[0] >= size[0] or r[1] >= size[1]:
            continue
        parts = [dict(p, size=[size[0], size[1]]) for p in s.describe(l["namespace"])
                 if p.get("kind") != "popup" and abs(p["size"][0] - r[2]) <= 1 and abs(p["size"][1] - r[3]) <= 1]
        out += worded_boxes(parts, size, origin=(round(r[0]), round(r[1])))
    return out


def window_cells(rect, size, cell=(160, 30), inset=14):
    """A window's inside cut into cells, for words found by the pixels
    alone (a window whose scene is not described: victi-settings)."""
    x, y, w, h = (round(v) for v in rect)
    out = []
    for j in range(y + inset, min(size[1], y + h - inset) - cell[1] + 1, cell[1]):
        for i in range(x + inset, min(size[0], x + w - inset) - cell[0] + 1, cell[0]):
            out.append(("(cell)", [i, j, cell[0], cell[1]], "cell"))
    return out


def victide_surfaces_legibility(s, looks, wallpapers, schemes=("dark", "light"), tag="dsurf", small=True, settings=True):
    """VictiDE's own looks (`looks`: victi, victi-classic) over each test
    picture in both schemes: the bar (against the wallpaper alone), the
    desktop widgets (a large calendar and a clock, `victide_word_boxes`),
    the calendar under the clock, the launcher, the notification centre and
    a toast, the volume's display, the session menu, the status sheets
    (network, Bluetooth, power: the session's fakes), and the Settings
    window on two pages (its words found by the pixels: `window_cells`),
    measured as Vitreus's are. Table OUT/TAG-legibility.txt."""
    from PIL import Image
    BAR = "victi-bar-HEADLESS-1"
    folder = os.path.join(s.rt, "legibility-wallpapers")
    pictures = legibility_wallpapers(folder, SIZE, wallpapers)
    rows = []
    out_path = os.path.join(s.out, f"{tag}-legibility.txt")
    settings_bin = os.environ.get("VICTI_SETTINGS") or os.path.join(ROOT, "victi-settings", "target", "release", "victi-settings")
    s.wm_action("focus-workspace", "7")
    for wid in [i["id"] for i in widget_items(s)]:
        s.msg("widgets", "remove", wid)
    cal = s.msg("widgets", "add", "calendar", "HEADLESS-1")
    clock = s.msg("widgets", "add", "clock", "HEADLESS-1")
    s.msg("widgets", "size", cal, "l")
    s.until(lambda: s.zone(WIDGETS1, label="Calendar") is not None and s.zone(WIDGETS1, label="Clock") is not None,
            "the calendar and the clock on the desktop", timeout=60)
    for wid, label, y in ((cal, "Calendar", 56), (clock, "Clock", 440)):
        b = widget_box(s, WIDGETS1, label)
        s.msg("widgets", "move", wid, str(round(SIZE[0] / 2 - b[2] / 2)), str(y))
    for i, (summary, body) in enumerate((("Design review in 5 minutes", "Room 2, with the shell team"),
                                         ("Download complete", "report-2026.pdf finished downloading: 4.2 MB"))):
        subprocess.run(["notify-send", "-a", ("Calendar", "Files")[i], summary, body], env=s.env, timeout=10)
    time.sleep(1)

    def keep(path, marks=None):
        return small_copy(path, take_marks() if marks is None else marks) if small else path

    for look in looks:
        if look_status(s)["id"] != look:
            check(look_order(s, "apply", look) == "ok", f"{look} applied")
            s.until(lambda: look_status(s)["state"] == "applied", f"{look} applied", timeout=240)
            s.until(lambda: "starting" not in s.msg("status"), "every scene running again", timeout=90)
            time.sleep(3)
        for scheme in schemes:
            s.write_config("victi.toml", f"version = 1\n[look]\nid = \"{look}\"\n[appearance]\nscheme = \"{scheme}\"\n")
            time.sleep(2.5)
            for wp in wallpapers:
                t0 = time.time()
                s.msg("wallpaper", "set", pictures[wp])
                time.sleep(1)
                s.pointer(SIZE[0] // 2, SIZE[1] - 200)
                calm(s)
                theme = f"{look}/{scheme}"
                base_path = wallpaper_shown(s, f"{tag}-{look}-{scheme}-{wp}-base")
                base = Image.open(base_path).convert("RGB")
                plain = wallpaper_picture(pictures[wp], SIZE)
                here = []

                def add(surface, found):
                    for words, ratio, need, what in found:
                        here.append((tag, theme, wp, surface, words, ratio, need, what))
                bar_boxes = [b for b in victide_layer_boxes(s, SIZE)]
                take_marks()
                add("bar", surface_words(base, plain, [b for b in bar_boxes if b[1][1] < 60], []))
                base_marks = take_marks()
                for label in ("Calendar", "Clock"):
                    b = widget_box(s, WIDGETS1, label)
                    if b is not None:
                        for widget, what, word, box, need in victide_word_boxes(label, b):
                            r = words_contrast(base, box)[0]
                            here.append((tag, theme, wp, f"widget {widget}", f"{what} {word}", r, need, "words"))

                def at_rest(b):
                    cx, cy = b[1][0] + b[1][2] / 2, b[1][1] + b[1][3] / 2
                    # (by place and size: the clock's words change with the minute)
                    return any(abs(r[1][0] + r[1][2] / 2 - cx) <= 6 and abs(r[1][1] + r[1][3] / 2 - cy) <= 6
                               and abs(r[1][2] - b[1][2]) <= 12 and abs(r[1][3] - b[1][3]) <= 6 for r in bar_boxes)

                def opened(name, how, close, wait=1.0):
                    try:
                        how()
                    except Failure as e:
                        print(f"  {name}: {e}", flush=True)
                        here.append((tag, theme, wp, name, "(did not open)", 0.0, LEGIBLE_BODY, "-"))
                        try:
                            close()
                        except Failure:
                            pass
                        return
                    time.sleep(wait)
                    calm(s)
                    path = s.shot(f"{tag}-{look}-{scheme}-{wp}-{name.replace(' ', '-')}")
                    im = Image.open(path).convert("RGB")
                    # (what was there at rest, the bar, the dock and the
                    # widgets, is not this surface's: measured as the bar, or
                    # under an overlay that dims it on purpose)
                    add(name, surface_words(im, base, [b for b in victide_layer_boxes(s, SIZE) if not at_rest(b)], []))
                    keep(path)
                    try:
                        close()
                    except Failure as e:
                        print(f"  {name} closing: {e}", flush=True)
                    time.sleep(0.8)

                def calendar_open():
                    s.click(*centre(s.zone(BAR, name="clock_hit")["box"]))
                    s.until(lambda: s.get(BAR, "cal_open") == "true", "the calendar")

                def calendar_close():
                    if s.get(BAR, "cal_open") == "true":
                        s.click(*centre(s.zone(BAR, name="clock_hit")["box"]))
                    s.pointer(SIZE[0] // 2, SIZE[1] - 200)
                opened("calendar", calendar_open, calendar_close)

                def launcher_open():
                    s.msg("launcher", "open")
                    time.sleep(0.6)
                    s.type("te")
                opened("launcher", launcher_open, lambda: s.key("Escape"))
                opened("notification centre", lambda: s.msg("notifications", "centre"),
                       lambda: s.msg("notifications", "centre"), wait=1.2)
                opened("toast", lambda: subprocess.run(["notify-send", "-a", "Mail", "A new message",
                                                        "From the team: the review moved to 3 pm"], env=s.env, timeout=10),
                       lambda: s.msg("notifications", "clear"), wait=1.0)
                s.say(OSD, "fact hold_ms 60000")
                opened("osd", lambda: s.msg("osd", "volume", "up"),
                       lambda: (s.say(OSD, "fact hold_ms 1600", "emit hide_now"), s.msg("osd", "volume", "down")), wait=0.8)

                def menu_close():
                    s.key("Escape")
                    s.until(lambda: s.layer(MENU) is None, "the menu closed")

                def menu_open():
                    s.msg("session")
                    s.keyboard_on(MENU, "the session menu")
                opened("session menu", menu_open, menu_close)
                for zone, which in (("net_hit", "net"), ("bt_hit", "bt"), ("pow_hit", "pow")):
                    if s.zone(BAR, name=zone) is None:
                        continue

                    def sheet_close(which=which):
                        if s.get(BAR, "sheet") == which:
                            s.key("Escape")
                        s.pointer(SIZE[0] // 2, SIZE[1] - 200)
                    opened(f"sheet {which}", lambda zone=zone, which=which: open_sheet(s, BAR, zone, which), sheet_close)
                if settings and os.path.exists(settings_bin):
                    for page in ("appearance", "windows"):
                        # (the session's settings files: its scheme, its look)
                        p = s.spawn(f"leg-settings-{page}", [settings_bin, "--page", page, "--new-window", "--config-dir", s.config,
                                                             "--scene", os.path.join(ROOT, "victi-settings", "scenes", "settings", "settings.scn")])
                        try:
                            s.until(lambda: windows_of(s, "victi-settings"), "the Settings window", timeout=40)
                            time.sleep(2.5)
                            calm(s)
                            w = windows_of(s, "victi-settings")[0]["rect"]
                            path = window_drawn(s, f"{tag}-{look}-{scheme}-{wp}-settings-{page}", w)
                            im = Image.open(path).convert("RGB")
                            add(f"settings {page}", surface_words(im, base, window_cells(w, SIZE), [], least=0.0))
                            keep(path)
                        except Failure as e:
                            print(f"  settings {page}: {e}", flush=True)
                        p.terminate()
                        p.wait(10)
                        s.until(lambda: not windows_of(s, "victi-settings"), "the Settings window closed", timeout=20)
                keep(base_path, base_marks)
                rows += here
                worst = {}
                for r in here:
                    if r[3] not in worst or r[5] / r[6] < worst[r[3]][5] / worst[r[3]][6]:
                        worst[r[3]] = r
                print(f"  {look} {scheme} over {wp} ({time.time() - t0:.0f} s): " + ", ".join(
                    f"{k_} {r[5]:.2f}{'!' if r[5] < r[6] else ''}" for k_, r in sorted(worst.items())), flush=True)
                surfaces_table(rows, out_path)
    s.write_config("victi.toml", "version = 1\n")
    for wid in (cal, clock):
        s.msg("widgets", "remove", wid)
    s.msg("wallpaper", "reset")
    surfaces_table(rows, out_path)
    return rows


# ── the network's, Bluetooth's and the power's sheets ───────────

FAKE_NM = ("org.freedesktop.NetworkManager", "org.pleamar.FakeNM")
FAKE_BT = ("org.bluez", "org.pleamar.FakeBluez")
FAKE_PPD = ("org.freedesktop.UPower.PowerProfiles", "org.pleamar.FakePPD")
NETAGENT = "victi-netagent"


def num(v):
    try:
        return float(v)
    except (TypeError, ValueError):
        return None


def fake_counts(s, fake):
    """What a fake counted of each call (its `Counts`), as a dict."""
    import re
    out = s.fake_call(fake[0], fake[1], "Counts")
    return {k: int(v) for k, v in re.findall(r"'([^']+)': (?:uint32 )?(\d+)", out)}


def press(s, scene, label=None, name=None, what=None):
    """Clicks a zone of a scene (a bar's surface is the whole output) once
    it has come to rest."""
    z = s.still_zone(scene, label=label, name=name)
    if z is None:
        raise Failure(f"no zone {label or name} in {scene}" + (f" ({what})" if what else ""))
    s.click(*centre(z["box"]))
    return z


def open_sheet(s, bar, zone, which):
    if s.get(bar, "sheet") != which:
        press(s, bar, name=zone)
    s.until(lambda: s.get(bar, "sheet") == which, f"the {which} sheet to open")
    s.settle()


def settings_stand_in(s):
    s.stand_in("victi-settings", f'echo "$@" >> {s.rt}/victi-settings.ran')


def status_sheets(s):
    """The bar's status island against fake NetworkManager, BlueZ and
    power-profiles-daemon on the test's private system bus (scaena's
    tests/fakes/netbt.py): the network's sheet (a scan only while it is
    open, a network joined in a click, Wi-Fi and airplane mode, Network
    settings…), Bluetooth's (a paired device connected and disconnected,
    the adapter off and on, Bluetooth settings…), the power's (a profile
    chosen with the pointer and with the keys, why performance is held
    back, Power settings…), and the power module gone with the daemon."""
    BAR = "victi-bar-HEADLESS-1"
    settings_stand_in(s)
    s.until(lambda: s.zone(BAR, name="net_hit") is not None, "the network module")

    # ── the network ─────────────────────────────────────────────
    scans = fake_counts(s, FAKE_NM).get("RequestScan", 0)
    open_sheet(s, BAR, "net_hit", "net")
    s.until(lambda: fake_counts(s, FAKE_NM).get("RequestScan", 0) > scans, "a scan while the sheet is open")
    s.until(lambda: s.says(BAR, "Home, secured") and s.says(BAR, "Cafe, open"), "the networks in range listed")
    s.shot("status-01-network-sheet")
    s.dump("bar-network-sheet", BAR)
    audit(s, BAR, "the bar and its network sheet")
    check(True, "the network's sheet lists the networks in range, scanned for while it is open")
    press(s, BAR, label="Cafe, open")
    s.until(lambda: s.says(BAR, "Cafe, connected"), "Cafe joined in a click", timeout=30)
    check(True, "an open network is joined in a click")
    press(s, BAR, label="Wi-Fi")
    s.until(lambda: s.get(BAR, "net.wifi") == "false", "Wi-Fi off")
    s.settle()
    s.shot("status-02-wifi-off")
    press(s, BAR, label="Wi-Fi")
    s.until(lambda: s.get(BAR, "net.wifi") == "true", "Wi-Fi on again")
    check(True, "the sheet's switch turns Wi-Fi off and on")
    press(s, BAR, label="Airplane mode")
    s.until(lambda: s.get(BAR, "net.airplane") == "true", "airplane mode on")
    press(s, BAR, label="Airplane mode")
    s.until(lambda: s.get(BAR, "net.airplane") == "false", "airplane mode off")
    check(True, "airplane mode from the sheet")
    press(s, BAR, label="Network settings")
    s.until(lambda: "--page network" in s.ran("victi-settings"), "Settings on its Network page")
    s.until(lambda: s.get(BAR, "sheet") == "none", "the sheet closed behind it")
    check(True, "Network settings… opens Settings on the Network page")
    # The scan lease ends with the sheet: none for a rescan's period.
    scans = fake_counts(s, FAKE_NM).get("RequestScan", 0)
    time.sleep(23)
    check(fake_counts(s, FAKE_NM).get("RequestScan", 0) == scans,
          "no scan once the sheet is closed (one every 20 s while open)")

    # ── Bluetooth ───────────────────────────────────────────────
    s.until(lambda: s.zone(BAR, name="bt_hit") is not None, "the Bluetooth module (the fake has an adapter)")
    open_sheet(s, BAR, "bt_hit", "bt")
    s.until(lambda: s.says(BAR, "Keys: connect") or s.says(BAR, "Keys, connected: disconnect"), "the paired device listed")
    check(not s.says(BAR, "Buds"), "only paired devices are listed (Buds is nearby, not paired)")
    s.shot("status-03-bluetooth-sheet")
    s.dump("bar-bluetooth-sheet", BAR)
    audit(s, BAR, "the bar and its Bluetooth sheet")
    if s.says(BAR, "Keys: connect"):
        press(s, BAR, label="Keys: connect")
        s.until(lambda: s.says(BAR, "Keys, connected: disconnect"), "Keys connected")
    press(s, BAR, label="Keys, connected: disconnect")
    s.until(lambda: s.says(BAR, "Keys: connect"), "Keys disconnected")
    check(True, "a paired device connects and disconnects from the sheet")
    press(s, BAR, label="Bluetooth adapter")
    s.until(lambda: s.get(BAR, "bt.powered") == "false", "the adapter off")
    press(s, BAR, label="Bluetooth adapter")
    s.until(lambda: s.get(BAR, "bt.powered") == "true", "the adapter on again")
    check(True, "the sheet's switch turns the adapter off and on")
    press(s, BAR, label="Bluetooth settings")
    s.until(lambda: "--page bluetooth" in s.ran("victi-settings"), "Settings on its Bluetooth page")
    check(True, "Bluetooth settings… opens Settings on the Bluetooth page")

    # ── the power profile ───────────────────────────────────────
    s.until(lambda: s.zone(BAR, name="bat_hit") is not None, "the power module (no battery here, the daemon is there)")
    open_sheet(s, BAR, "bat_hit", "pwr")
    press(s, BAR, label="Performance")
    s.until(lambda: "performance" in s.fake_call(*FAKE_PPD, "Active"), "performance chosen")
    s.until(lambda: num(s.get(BAR, "pp.active")) == 2, "the sheet told")
    check(True, "a profile chosen with the pointer")
    s.key("Left")
    s.until(lambda: "balanced" in s.fake_call(*FAKE_PPD, "Active"), "Left: balanced")
    check(True, "Left and Right choose the profile beside")
    s.fake_call(*FAKE_PPD, "Degrade", "lap-detected")
    s.until(lambda: "Performance is held back: the computer is on a lap" in s.get(BAR, "pw.note")
            and s.says(BAR, "the computer is on a lap"), "why performance is held back")
    s.settle()
    s.shot("status-04-power-sheet")
    s.dump("bar-power-sheet", BAR)
    audit(s, BAR, "the bar and its power sheet")
    check(True, "the sheet says why performance is held back")
    s.key("Escape")
    s.until(lambda: s.get(BAR, "sheet") == "none", "Escape to close the sheet")
    open_sheet(s, BAR, "bat_hit", "pwr")
    press(s, BAR, label="Power settings")
    s.until(lambda: "--page power" in s.ran("victi-settings"), "Settings on its power page")
    check(True, "Power settings… opens Settings on the Lock & power page")
    # Light: the network's sheet once more.
    s.write_config("victi.toml", 'version = 1\n[appearance]\nscheme = "light"\n')
    s.until(lambda: s.get(BAR, "scheme") == "light", "the light scheme")
    open_sheet(s, BAR, "net_hit", "net")
    s.shot("status-05-network-sheet-light")
    s.key("Escape")
    s.write_config("victi.toml", "version = 1\n")
    # Without the daemon (and with no battery) the module is not there.
    for name, p in s.procs:
        if name == "fake-ppd":
            p.terminate()
    s.until(lambda: s.get(BAR, "pp.present") == "false", "the daemon gone")
    s.until(lambda: s.zone(BAR, name="bat_hit") is None, "no power module without the daemon")
    check(True, "without power-profiles-daemon (and no battery) the power control is absent")


# ── the network and Bluetooth dialog ────────────────────────────

def own_name(s, name, bus):
    """A program that owns `name` on a bus (nm-applet, blueman-applet as the
    shell sees them), until it is stopped."""
    code = ("import sys, dbus, dbus.mainloop.glib, dbus.service\n"
            "from gi.repository import GLib\n"
            "dbus.mainloop.glib.DBusGMainLoop(set_as_default=True)\n"
            "bus = dbus.bus.BusConnection(sys.argv[2])\n"
            "held = dbus.service.BusName(sys.argv[1], bus, do_not_queue=True)\n"
            "print('ready', flush=True)\n"
            "GLib.MainLoop().run()\n")
    p = subprocess.Popen([sys.executable, "-c", code, name, bus], env=s.env, stdin=subprocess.DEVNULL,
                         stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
    s.procs.append((f"owner-{name}", p))
    if p.stdout.readline().strip() != "ready":
        raise Failure(f"could not own {name}")
    return p


def netagent(s):
    """The network and Bluetooth dialog kept by the supervisor, against fake
    NetworkManager and BlueZ: registered with both (msg status says so,
    the fake lists the agent), a new secured network joined from the bar
    with its password typed into the dialog, which opens on the pointer's
    output and hides while the session is locked; passive while nm-applet
    or blueman-applet holds the role (their names taken on the test's
    session bus: the host started again, the agent gone from the fake) and
    taking it back when they go; both roles turned off in shell.toml."""
    BAR = "victi-bar-HEADLESS-1"
    status = lambda: s.msg("status")
    s.until(lambda: "network agent: NetworkManager's secret agent" in status(), "the NetworkManager agent", timeout=30)
    s.until(lambda: "bluetooth agent: BlueZ's default pairing agent" in status(), "BlueZ's default agent", timeout=30)
    check("netagent: running" in status(), "the dialog runs (in the private host)")
    s.until(lambda: "':" in s.fake_call(*FAKE_NM, "Agents"), "the agent registered with NetworkManager")
    check(True, "the shell is NetworkManager's secret agent and BlueZ's default agent")

    # A new secured network, from the bar: NetworkManager asks the dialog.
    open_sheet(s, BAR, "net_hit", "net")
    s.until(lambda: s.says(BAR, "Home, secured"), "Home listed")
    press(s, BAR, label="Home, secured")
    s.until(lambda: s.layer(NETAGENT) is not None, "the dialog asking for Home's password")
    s.keyboard_on(NETAGENT, "the dialog to take the keyboard")
    check(s.on_output(NETAGENT) == "HEADLESS-1", f"on the pointer's output ({s.on_output(NETAGENT)})")
    s.settle()
    s.shot("netagent-01-asked")
    # Locked: nothing is shown; unlocked: it is again.
    s.msg("session", "locked")
    s.until(lambda: s.layer(NETAGENT) is None, "the dialog hidden while locked")
    check(True, "nothing is shown while the session is locked")
    s.msg("session", "unlocked")
    s.until(lambda: s.layer(NETAGENT) is not None, "the dialog back after the unlock")
    s.keyboard_on(NETAGENT, "the keyboard back")
    s.type("correct horse")
    s.key("Return")
    s.until(lambda: s.layer(NETAGENT) is None, "the dialog gone once answered")
    s.until(lambda: s.says(BAR, "Home, connected"), "Home joined", timeout=40)
    check(True, "a new secured network is joined with its password typed into the dialog")
    s.key("Escape")

    # nm-applet runs: the role is its; it goes: the shell's again.
    session_bus = s.env["DBUS_SESSION_BUS_ADDRESS"]
    applet = own_name(s, "org.freedesktop.network-manager-applet", session_bus)
    s.until(lambda: "network agent: passive: nm-applet holds it" in status(), "passive while nm-applet runs", timeout=30)
    s.until(lambda: "':" not in s.fake_call(*FAKE_NM, "Agents"), "the shell's agent gone from NetworkManager", timeout=30)
    s.until(lambda: "bluetooth agent: BlueZ's default pairing agent" in status(), "Bluetooth still the shell's", timeout=30)
    check(True, "while nm-applet runs the shell leaves it NetworkManager's questions")
    applet.terminate()
    s.until(lambda: "network agent: NetworkManager's secret agent" in status(), "the role back", timeout=30)
    s.until(lambda: "':" in s.fake_call(*FAKE_NM, "Agents"), "registered again", timeout=30)
    check(True, "and takes them back when it goes")
    blueman = own_name(s, "org.blueman.Applet", session_bus)
    s.until(lambda: "bluetooth agent: passive: blueman-applet holds it" in status(), "passive while blueman runs", timeout=30)
    s.until(lambda: "network agent: NetworkManager's secret agent" in status(), "the network role kept", timeout=30)
    blueman.terminate()
    s.until(lambda: "bluetooth agent: BlueZ's default pairing agent" in status(), "Bluetooth back", timeout=30)
    check(True, "the same for blueman-applet and BlueZ's default agent")

    # Off in shell.toml: no dialog.
    s.write_config("shell.toml", SHELL_TOML + "[network]\nagent = false\n[bluetooth]\nagent = false\n")
    s.until(lambda: "network agent: off ([network] agent = false) · bluetooth agent: off ([bluetooth] agent = false)" in status(),
            "both roles off", timeout=30)
    s.until(lambda: "netagent:" not in status(), "the dialog stopped", timeout=30)
    s.until(lambda: "':" not in s.fake_call(*FAKE_NM, "Agents"), "no agent left with NetworkManager", timeout=30)
    check(True, "[network] agent = false and [bluetooth] agent = false: no dialog, no agent")


# ── pending updates ─────────────────────────────────────────────

def updates(s):
    """`[updates]` with a fake check command (it prints what the test
    says and counts its runs) and a stand-in for the terminal: nothing runs
    while `check` is off; the count, the sheet, Later until the list
    changes, a notification only when updates come after none, nothing on
    a metered connection (the fake NetworkManager's `Metered`), Update…
    starts the action and counts again once it ends, and a command that
    would run as root is refused."""
    BAR = "victi-bar-HEADLESS-1"
    runs = os.path.join(s.rt, "updates.runs")
    out = os.path.join(s.rt, "updates.out")
    code = os.path.join(s.rt, "updates.code")

    def say(lines, exit_code=0):
        with open(out, "w") as f:
            f.write("".join(l + "\n" for l in lines))
        with open(code, "w") as f:
            f.write(str(exit_code))

    def ran():
        try:
            with open(runs) as f:
                return len(f.read().splitlines())
        except OSError:
            return 0

    def notes():
        """The notification cards that say updates are ready."""
        def walk(nodes):
            for n in nodes:
                yield n
                yield from walk(n.get("children", []))
        return sum(1 for p in s.describe("victi-notifications") for n in walk(p.get("nodes", []))
                   if n.get("name", "").startswith("card_hit") and "updates are ready" in n.get("label", ""))

    three = ["linux 6.12.1.arch1-1 -> 6.12.2.arch1-1", "mesa 1:24.2.7-1 -> 1:24.3.0-1",
             "firefox 132.0-1 -> 133.0-1"]
    time.sleep(4)
    check(ran() == 0, "nothing is counted while [updates] check is off")
    check(s.get(BAR, "upd.shown") == "false", "and nothing shown")
    say(three)
    s.write_config("shell.toml", UPDATES_TOML.replace("check = false", "check = true"))
    s.until(lambda: ran() >= 1, "a look once it is on", timeout=30)
    s.until(lambda: num(s.get(BAR, "upd.count")) == 3 and s.get(BAR, "upd.shown") == "true", "the count in the bar")
    s.until(lambda: s.zone(BAR, name="upd_hit") is not None, "the indicator in the status island")
    time.sleep(2)
    check(notes() == 0, "no notification for the first look ever")
    open_sheet(s, BAR, "upd_hit", "upd")
    s.until(lambda: s.zone(BAR, label="linux: 6.12.1.arch1-1 → 6.12.2.arch1-1") is not None, "the packages listed")
    s.shot("updates-01-sheet")
    s.dump("bar-updates-sheet", BAR)
    audit(s, BAR, "the bar and its updates sheet")
    press(s, BAR, label="Later")
    s.until(lambda: s.get(BAR, "upd.shown") == "false", "Later hides it")
    before = ran()
    s.msg("updates", "check")
    s.until(lambda: ran() > before, "counted again")
    time.sleep(1)
    check(s.get(BAR, "upd.shown") == "false", "the same list stays put off")
    say(three + ["glibc 2.40-1 -> 2.40-2"])
    s.msg("updates", "check")
    s.until(lambda: num(s.get(BAR, "upd.count")) == 4 and s.get(BAR, "upd.shown") == "true", "a new list shows again")
    check(True, "Later hides the count until the list changes")
    say([], 2)
    s.msg("updates", "check")
    s.until(lambda: num(s.get(BAR, "upd.count")) == 0 and s.get(BAR, "upd.shown") == "false", "none: nothing shown")
    say(three[:2])
    s.msg("updates", "check")
    s.until(lambda: num(s.get(BAR, "upd.count")) == 2, "two again")
    s.until(lambda: notes() == 1, "a notification once updates come after none", timeout=20)
    s.shot("updates-02-notification")
    say(three)
    s.msg("updates", "check")
    s.until(lambda: num(s.get(BAR, "upd.count")) == 3, "three")
    time.sleep(2)
    check(notes() == 1, "no second notification for more of them")
    # A metered connection: not counted, and said so.
    s.fake_call(*FAKE_NM, "Set", "metered", "true")
    before = ran()
    s.msg("updates", "check")
    s.until(lambda: "the connection is metered" in s.msg("updates", "status"), "held back on a metered connection")
    check(ran() == before, "nothing is counted on a metered connection")
    s.fake_call(*FAKE_NM, "Set", "metered", "false")
    s.msg("updates", "check")
    s.until(lambda: ran() > before, "counted once it is not metered")
    before = ran()
    open_sheet(s, BAR, "upd_hit", "upd")
    press(s, BAR, label="Update…")
    s.until(lambda: s.ran("fake-update") != [], "the action started")
    check(s.ran("fake-update")[0] == "-- sudo pacman -Syu", f"with its words ({s.ran('fake-update')})")
    s.until(lambda: ran() > before, "counted again once it ended")
    check(True, "Update… starts the action, and the count is taken again when it ends")
    before = ran()
    s.write_config("shell.toml", UPDATES_TOML.replace("check = false", "check = true")
                   .replace(f'command = ["{s.rt}/upd-bin/fake-checkupdates"]', 'command = ["sudo", "checkupdates"]'))
    time.sleep(1)
    s.msg("updates", "check")
    s.until(lambda: "as root" in s.msg("updates", "status"), "a root command refused")
    check(ran() == before, "a command that would run as root is not run")


# ── the night light ─────────────────────────────────────────────

def kelvin_factors(kelvin):
    """The red, green and blue factors of a temperature, as the supervisor
    works them out (supervisor/src/nightlight.rs, `factors`)."""
    import math

    def raw(k):
        t = k / 100.0
        if t <= 66:
            r = 255.0
            g = 99.4708025861 * math.log(t) - 161.1195681661
            b = 0.0 if t <= 19 else 138.5177312231 * math.log(t - 10) - 305.0447927307
        else:
            r = 329.698727446 * (t - 60) ** -0.1332047592
            g = 288.1221695283 * (t - 60) ** -0.0755148492
            b = 255.0
        return [min(max(v, 0.0), 255.0) for v in (r, g, b)]
    white, k = raw(6500), raw(max(1000, min(6500, kelvin)))
    return [min(max(k[i] / white[i], 0.0), 1.0) for i in range(3)]


NIGHT_SPOTS = [(100, 300), (640, 360), (1100, 500), (400, 600), (900, 200)]


def night_shell(**keys):
    """SHELL_TOML with the night light's switch in the bar, a white
    wallpaper and `[night_light]` as given."""
    body = SHELL_TOML.replace('modules_right = ["tray", "network", "volume", "battery"]',
                              'modules_right = ["tray", "night_light", "network", "volume", "battery"]')
    body += '[wallpaper]\nmode = "color"\ncolor = "#ffffff"\n[night_light]\n'
    for k, v in keys.items():
        body += f"{k} = {json.dumps(v)}\n"
    return body


def ramps_of(s):
    """limen's gamma controls: output name to {size, ramp, ...}."""
    return {g["output"]: g for g in s.state().get("gamma", [])}


def tinted_as(s, output, kelvin, tag):
    """What the output shows is its frame through the ramp of `kelvin`, at
    every spot (each channel within 2 of the frame's value times its
    factor), and the frame itself is the same as before: a capture is not
    tinted. Returns a word on why not, or None."""
    frame = os.path.join(s.out, f"night-{tag}-frame.png")
    shown = os.path.join(s.out, f"night-{tag}-shown.png")
    s.debug(f"screenshot {frame} {output}")
    s.debug(f"screenshot-displayed {shown} {output}")
    f = kelvin_factors(kelvin)
    for x, y in NIGHT_SPOTS:
        a, b = s.pixel(frame, x, y), s.pixel(shown, x, y)
        want = [round(a[i] * f[i]) for i in range(3)]
        if not all(abs(b[i] - want[i]) <= 2 for i in range(3)):
            return f"at {x},{y} the frame is {a}, shown {b}, expected {want} for {kelvin} K"
    return None


def neutral(s, output, tag):
    frame = os.path.join(s.out, f"night-{tag}-frame.png")
    shown = os.path.join(s.out, f"night-{tag}-shown.png")
    s.debug(f"screenshot {frame} {output}")
    s.debug(f"screenshot-displayed {shown} {output}")
    return all(s.pixel(frame, x, y) == s.pixel(shown, x, y) for x, y in NIGHT_SPOTS)


def night_thread_wakes(s, seconds):
    """How often the supervisor's night-light thread woke in that time."""
    def count():
        for (pid, name), tasks in threads_of(s).items():
            if name == "victi-shell":
                return sum(n for (tid, t), n in tasks.items() if t == "night-light")
        return None
    a = count()
    time.sleep(seconds)
    b = count()
    return None if a is None or b is None else b - a


def night_light(s):
    """The night light: off by default (no control held), `[night_light]`
    turning it on live, the ramps on each output matching the temperature
    and reset when it goes off, an output plugged in later, the bar's
    switch, `msg night-light`, an edit ending what was set by hand,
    screenshots not tinted, no wake-ups while it holds, and the ramps gone
    with a supervisor that is killed."""
    BAR = "victi-bar-HEADLESS-1"
    s.wm_action("focus-workspace", "9")
    s.until(lambda: not any(w["visible"] for w in s.windows()), "an empty workspace")
    s.until(lambda: "night light: off" in s.msg("night-light", "status"), "the night light off by default")
    check(ramps_of(s) == {}, "off by default: no gamma control held")
    status = s.msg("night-light", "status")
    check("HEADLESS-1 (neutral, 256 entries)" in status,
          f"the output was asked once whether it takes ramps, and let go ({status!r})")

    # A white wallpaper first, its cross-fade over, so that the frames
    # compared below are the same.
    s.write_config("shell.toml", night_shell(enabled=False))
    s.until(lambda: s.pixel(s.shot("night-white"), 640, 360) == (255, 255, 255), "the white wallpaper", timeout=30)
    s.settle()
    s.write_config("shell.toml", night_shell(enabled=True, schedule="manual", temperature=4000))
    s.until(lambda: ramps_of(s).get("HEADLESS-1", {}).get("ramp") is True, "a ramp on the output", timeout=20)
    s.until(lambda: "now 4000 K" in s.msg("night-light", "status"), "4000 K")
    s.settle()
    why = tinted_as(s, "HEADLESS-1", 4000, "on")
    check(why is None, f"what the output shows is its frame through the ramp of 4000 K ({why})")
    path = s.msg("screenshot", "output")
    check(s.pixel(path, 640, 360) == (255, 255, 255),
          f"a screenshot (ext-image-copy-capture) is not tinted: the white wallpaper stays {s.pixel(path, 640, 360)}")
    s.msg("notifications", "clear")
    s.until(lambda: s.zone(BAR, name="night_hit") is not None, "the bar's switch")
    hit = s.zone(BAR, name="night_hit")
    check(hit.get("checked") is True or "Night light on" in json.dumps(hit), f"the switch says it is on ({hit})")
    wakes = night_thread_wakes(s, 5)
    check(wakes is not None and wakes <= 1, f"holding a temperature, the night light does not wake ({wakes} in 5 s)")

    # An output plugged in later gets the ramp too.
    s.debug("output-add 1280x720+1280+0")
    s.until(lambda: len(s.state()["outputs"]) == 2, "a second output")
    second = next(o["name"] for o in s.state()["outputs"] if o["name"] != "HEADLESS-1")
    s.until(lambda: ramps_of(s).get(second, {}).get("ramp") is True, "a ramp on the output plugged in", timeout=20)
    s.until(lambda: s.layer(f"victi-wallpaper-{second}") is not None, "its wallpaper", timeout=60)
    s.settle()
    why = tinted_as(s, second, 4000, "plugged")
    check(why is None, f"the output plugged in later shows its frame through the same ramp ({why})")

    # An edit applies at once, on every output.
    s.write_config("shell.toml", night_shell(enabled=True, schedule="manual", temperature=3000))
    s.until(lambda: "now 3000 K" in s.msg("night-light", "status"), "3000 K after the edit")
    s.settle()
    for o in ("HEADLESS-1", second):
        why = tinted_as(s, o, 3000, f"edit-{o}")
        check(why is None, f"{o} at 3000 K after an edit of shell.toml ({why})")

    # Off by hand: the controls go, the outputs show their frames as they are.
    reply = s.msg("night-light", "off")
    check("night light: off (by hand)" in reply, f"`msg night-light off` says so ({reply!r})")
    s.until(lambda: ramps_of(s) == {}, "the controls let go")
    s.settle()
    for o in ("HEADLESS-1", second):
        check(neutral(s, o, f"off-{o}"), f"{o} back to its own colours when the night light goes off")
    # The bar's switch turns it on again, and off.
    s.until(lambda: s.zone(BAR, name="night_hit") is not None, "the bar's switch")
    origin = s.layer(BAR)["rect"][:2]
    s.click(*centre(s.zone(BAR, name="night_hit")["box"], origin))
    s.until(lambda: len([g for g in ramps_of(s).values() if g.get("ramp")]) == 2, "the bar's switch to turn it on, on both outputs")
    check("night light: on (by hand)" in s.msg("night-light", "status"), "on by hand, from the bar")
    s.click(*centre(s.zone(BAR, name="night_hit")["box"], origin))
    s.until(lambda: ramps_of(s) == {}, "the bar's switch to turn it off")
    reply = s.msg("night-light", "toggle")
    check("night light: on" in reply and "now 3000 K" in reply and "HEADLESS-1 (3000 K, 256 entries)" in reply,
          f"`msg night-light toggle` turns it on, and answers once the ramps are set ({reply!r})")
    s.until(lambda: len(ramps_of(s)) == 2, "ramps again")
    # An edit ends what was set by hand: enabled = false in the file.
    s.write_config("shell.toml", night_shell(enabled=False, schedule="manual", temperature=3000))
    s.until(lambda: ramps_of(s) == {}, "the edit (enabled = false) to win over the hand")
    check("disabled in shell.toml" in s.msg("night-light", "status"), "the status says the file turned it off")

    # On a schedule that began a minute or so ago with a five-minute fade:
    # on its way down, between 6500 K and the night's 3000 K.
    lt = time.localtime(time.time() - 60)
    start = f"{lt.tm_hour:02d}:{lt.tm_min:02d}"
    lt2 = time.localtime(time.time() + 6 * 3600)
    end = f"{lt2.tm_hour:02d}:{lt2.tm_min:02d}"
    s.write_config("shell.toml", night_shell(enabled=True, temperature=3000, schedule="times",
                                             **{"from": start, "to": end}, transition=5))
    s.until(lambda: "fading to 3000 K" in s.msg("night-light", "status"), "a fade on its way")
    status = s.msg("night-light", "status")
    now_k = int(status.split("now ")[1].split(" K")[0])
    check(3000 < now_k < 6500 and f"until {end}" in status,
          f"a schedule that began a minute ago: fading, at {now_k} K, until {end} ({status!r})")

    # The supervisor killed: its connection, and so its ramps, go with it.
    s.write_config("shell.toml", night_shell(enabled=True, schedule="manual", temperature=4000))
    s.until(lambda: len([g for g in ramps_of(s).values() if g.get("ramp")]) == 2, "ramps on both outputs")
    argv = next(p.args for n, p in s.procs if n == "shell")
    for n, p in [(n, p) for n, p in s.procs if n == "shell"]:
        p.kill()
        p.wait(10)
    s.procs = [("shell-killed-night" if n == "shell" else n, p) for n, p in s.procs]
    os.replace(os.path.join(s.out, "shell.log"), os.path.join(s.out, "shell-killed-night.log"))
    s.until(lambda: ramps_of(s) == {}, "the ramps gone with the supervisor", timeout=10)
    # Its scenes go with it (each has the supervisor's death as its own): the
    # wallpaper, the bar and the dock leave limen's bare background until the
    # next supervisor starts them (README, "Status and limits"). The two
    # pictures compared are taken once they are gone and the screen holds
    # still, so that they show the same thing: one before and one after the
    # wallpaper went measured that, not the colours.
    s.until(lambda: not any(s.layer(n) for n in AT_REST), "the supervisor's scenes gone with it", timeout=10)
    s.settle()
    check(neutral(s, "HEADLESS-1", "killed"), "a supervisor killed leaves every output in its own colours")
    s.spawn("shell", argv)
    s.until(lambda: len([g for g in ramps_of(s).values() if g.get("ramp")]) == 2,
            "the next supervisor to set the ramps again from shell.toml", timeout=60)
    s.until(lambda: s.zone(BAR, label="Workspace 1") is not None, "the bar back", timeout=60)

    s.write_config("shell.toml", SHELL_TOML)
    s.until(lambda: ramps_of(s) == {}, "the night light off again with the test's shell.toml")
    s.debug(f"output-remove {second}")
    s.until(lambda: len(s.state()["outputs"]) == 1, "the second output gone")
    s.wm_action("focus-workspace", "1")


def features(s):
    print("wallpaper:", flush=True)
    wallpaper(s)
    print("on-screen display:", flush=True)
    osd(s)
    print("keyboard layouts:", flush=True)
    keyboard(s)
    print("windows clear of the bar and the dock:", flush=True)
    windows_clear_of_the_bar(s)
    print("outputs:", flush=True)
    outputs(s)
    print("what is summoned, where the pointer is:", flush=True)
    pointer_outputs(s)
    print("the bar's copies:", flush=True)
    bar_copies(s)
    print("session menu:", flush=True)
    session(s)
    print("settings:", flush=True)
    settings(s)
    print("screenshots:", flush=True)
    screenshot(s)
    print("clipboard:", flush=True)
    clipboard(s)
    print("Shift+Tab in the launcher, the clipboard history and the screenshot tool:", flush=True)
    shift_tab(s)
    print("dock:", flush=True)
    dock(s)
    print("night light:", flush=True)
    night_light(s)
    print("log out:", flush=True)
    logout(s)

def shift_tab(s):
    """Shift+Tab pressed on the keyboard (which xkb calls ISO_Left_Tab) is
    what each scene's `on key Shift+Tab` hears: the launcher's selection
    back, the clipboard history's round to its last entry, the screenshot
    tool to the next output."""
    def sel(scene):
        return int(float(s.get(scene, "sel") or -1))
    s.msg("launcher", "open")
    s.keyboard_on("victi-launcher", "the launcher with the keyboard")
    s.type("dock")
    time.sleep(1.5)  # the rows for “dock”: Dock A, B, C, Tool, Tray App
    s.until(lambda: sel("victi-launcher") == 0, "the first row chosen")
    s.key("Tab")
    s.until(lambda: sel("victi-launcher") == 1, "Tab to the second row")
    s.chord("LeftShift", "Tab")
    s.until(lambda: sel("victi-launcher") == 0, "Shift+Tab back to the first (launcher)")
    s.key("Escape")
    s.until(lambda: s.layer("victi-launcher") is None, "the launcher closed")

    s.wl("wl-copy", "shift tab one")
    s.wl("wl-copy", "shift tab two")
    s.until(lambda: int(s.get(CLIP, "clip.count") or 0) >= 2, "two entries in the history")
    s.msg("clipboard")
    s.keyboard_on(CLIP, "the clipboard history with the keyboard")
    s.until(lambda: sel(CLIP) == 0, "its first entry chosen")
    s.chord("LeftShift", "Tab")
    s.until(lambda: sel(CLIP) >= 1, "Shift+Tab round to its last entry (clipboard history)")
    s.key("Escape")
    s.until(lambda: s.layer(CLIP) is None, "the clipboard history closed")

    s.debug(f"output-add 1280x720+{SIZE[0]}+0")
    s.until(lambda: len(s.state()["outputs"]) == 2, "a second output")
    s.pointer(SIZE[0] // 2, SIZE[1] // 2)
    s.msg("screenshot", "region")
    s.keyboard_on(SHOT, "the screenshot tool with the keyboard")
    first = s.on_output(SHOT)
    s.chord("LeftShift", "Tab")
    s.until(lambda: s.on_output(SHOT) not in (None, first), f"Shift+Tab to the next output (screenshot tool, from {first})")
    s.key("Escape")
    s.until(lambda: s.layer(SHOT) is None, "the screenshot tool closed")
    for o in [o["name"] for o in s.state()["outputs"] if o["name"] != "HEADLESS-1"]:
        s.debug(f"output-remove {o}")
    s.until(lambda: len(s.state()["outputs"]) == 1, "back to one output")


THEMES = [
    ("dark", "version = 1\n[appearance]\nscheme = \"dark\"\n"),
    ("light", "version = 1\n[appearance]\nscheme = \"light\"\n"),
    ("contrast", "version = 1\n[appearance]\nscheme = \"dark\"\nhigh_contrast = true\n"),
    ("large", "version = 1\n[appearance]\nscheme = \"dark\"\nfont_size = 16\n"),
]


def gallery(s):
    """The final states of every surface, per theme, for people to look at."""
    BAR = "victi-bar-HEADLESS-1"
    # Two layouts, so the bar shows the active one.
    s.write_config("limen.toml", LIMEN_TOML.replace('"us"', '"us,ru"'))
    s.until(lambda: s.get(BAR, "kbd.many") == "true", "the layout in the bar")
    for name, toml in THEMES:
        s.write_config("victi.toml", toml)
        time.sleep(2.5)
        subprocess.run(["notify-send", "-a", "Calendar", "-i", "x-office-calendar", "-u", "critical", "Design review in 5 minutes",
                        "Room 2 · with the shell team"], env=s.env, timeout=10)
        subprocess.Popen(["notify-send", "-a", "Firefox", "-i", "firefox", "--action=open=Open", "--action=show=Show in folder",
                          "Download complete", "report-2026.pdf finished downloading — 4.2 MB"], env=s.env)
        time.sleep(0.5)
        # This machine has no battery: for the picture only, the bar is told
        # one (the service says otherwise again within 20 s).
        s.say(BAR, "fact battery.present true", "fact battery.percent 76")
        clock = s.zone(BAR, name="clock_hit")
        s.click(*centre(clock["box"]))
        s.until(lambda: s.get(BAR, "cal_open") == "true", "the calendar")
        s.pointer(640, 500)
        time.sleep(0.8)
        s.settle()
        s.shot(f"{name}-bar-calendar")
        s.click(*centre(s.zone(BAR, name="clock_hit")["box"]))
        s.msg("launcher", "open")
        time.sleep(0.6)
        s.type("te")
        time.sleep(0.8)
        s.settle()
        s.shot(f"{name}-launcher")
        s.key("Escape")
        s.msg("notifications", "centre")
        time.sleep(1.2)
        s.settle()
        s.shot(f"{name}-centre")
        s.msg("notifications", "centre")
        time.sleep(0.8)
        features_gallery(s, name)
    s.write_config("limen.toml", LIMEN_TOML)


def features_gallery(s, name):
    """The wallpaper, the on-screen display, the session menu, the screenshot
    tool and the clipboard history in one theme."""
    s.msg("notifications", "clear")
    # Windows for the pictures and the window list: the dock's section
    # before closed every window of the checks.
    s.wm_action("focus-workspace", "1")
    if not any(w["visible"] for w in s.windows()):
        s.window("gallery-editor", "3b6ea5")
        s.window("gallery-files", "5c8a4e")
    # The wallpaper (VictiDE's own picture, the default), on an empty workspace.
    s.wm_action("focus-workspace", "9")
    s.until(lambda: not any(w["visible"] for w in s.windows()), "an empty workspace")
    time.sleep(1.5)
    s.settle()
    s.shot(f"{name}-wallpaper")
    s.wm_action("focus-workspace", "1")
    s.until(lambda: any(w["visible"] for w in s.windows()), "the windows again")
    # The on-screen display, held still for the picture.
    s.say(OSD, "fact hold_ms 60000")
    s.msg("osd", "volume", "up")
    s.until(lambda: osd_shown(s), "the on-screen display")
    time.sleep(0.8)
    s.settle()
    s.shot(f"{name}-osd-volume")
    s.msg("osd", "layout", "English (US, intl., with dead keys)")
    time.sleep(0.6)
    s.settle()
    s.shot(f"{name}-osd-layout")
    s.say(OSD, "fact hold_ms 1600", "emit hide_now")
    s.msg("osd", "volume", "down")
    # The session menu, and a restart held back.
    s.msg("session")
    s.keyboard_on(MENU, "the session menu")
    s.key("Right")
    time.sleep(0.8)
    s.settle()
    s.shot(f"{name}-session")
    s.msg("session", "reboot")
    s.until(lambda: text_of(s, MENU, "stage") == "blocked", "held back")
    time.sleep(0.6)
    s.settle()
    s.shot(f"{name}-session-blocked")
    s.click(*centre(s.zone(MENU, label="Restart anyway")["box"]))
    s.until(lambda: text_of(s, MENU, "stage") == "confirm", "the countdown")
    time.sleep(0.6)
    s.settle()
    s.shot(f"{name}-session-countdown")
    s.key("Escape")
    s.key("Escape")
    s.until(lambda: s.layer(MENU) is None, "the menu closed")
    # The screenshot tool: a region being picked, and the window list.
    s.msg("screenshot", "region")
    s.keyboard_on(SHOT, "the screenshot tool")
    s.pointer(380, 210)
    time.sleep(0.2)
    s.debug(f"button {BTN_LEFT} press")
    for x, y in [(500, 300), (700, 420), (860, 520)]:
        s.pointer(x, y)
        time.sleep(0.05)
    s.debug(f"button {BTN_LEFT} release")
    time.sleep(0.6)
    s.settle()
    s.shot(f"{name}-screenshot-region")
    s.key("Escape")
    s.until(lambda: s.layer(SHOT) is None, "the tool closed")
    s.msg("screenshot", "window")
    s.keyboard_on(SHOT, "the window list")
    time.sleep(0.8)
    s.settle()
    s.shot(f"{name}-screenshot-window")
    s.key("Escape")
    s.until(lambda: s.layer(SHOT) is None, "the tool closed")
    # The clipboard history with a few entries.
    s.msg("clipboard", "clear")
    for t in ("ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIGd… me@desk",
              "Meeting notes\n- ship the shell's session menu\n- look at every picture\n- write the report",
              "https://victide.org/docs/shell/clipboard"):
        s.wl("wl-copy", t)
        time.sleep(0.4)
    pic = os.path.join(s.rt, "gallery.png")
    quadrants(pic, 320, 180)
    with open(pic, "rb") as f:
        s.wl("wl-copy", "--type", "image/png", data=f.read())
    s.until(lambda: s.get(CLIP, "clip.count") == "4", "four entries")
    s.msg("clipboard")
    s.keyboard_on(CLIP, "the clipboard history")
    s.key("Down")
    time.sleep(0.8)
    s.settle()
    s.shot(f"{name}-clipboard")
    s.key("Escape")
    s.until(lambda: s.layer(CLIP) is None, "the picker closed")
    s.msg("notifications", "clear")


def restart(s):
    """A scene that dies is started again. Last, because afterwards the bar is
    the newest layer surface: limen arranges layer surfaces in the order they
    were made, so a popup made before it is no longer placed below the bar's
    reserved strip (see the note at the end)."""
    BAR = "victi-bar-HEADLESS-1"
    status = s.msg("status")
    if "(in victi-host," not in status:
        # A process per scene (VICTI_SHELL_HOST=off): the bar's process killed.
        pid = int(status.split("bar:HEADLESS-1: pid ")[1].split()[0])
        os.kill(pid, signal.SIGKILL)
        s.until(lambda: "pid" in s.msg("status") and f"pid {pid}" not in s.msg("status"), "the bar to be started again")
        s.until(lambda: s.zone(BAR, label="Workspace 1") is not None, "the new bar to show the workspaces again")
        s.until(lambda: s.zone(BAR, label="Test item") is not None, "the tray item in the new bar")
        check(True, "a bar that dies is started again, told the state, and its tray filled again")
    else:
        hosted(s)


def clipboard_race(s):
    """Found in a soak run: a program that owned the clipboard quits and
    another copies at once; the shell's restore of the first must never
    replace the second's copy. And copy, quit, paste gives what was copied
    (the quitting program's own entry, not the one before it)."""
    CLIP = "victi-clipboard"
    s.msg("clipboard", "clear")

    def owner(text):
        return subprocess.Popen(["wl-copy", "--foreground", text], env=s.env, stdin=subprocess.DEVNULL,
                                stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)

    # Copy, quit, paste: at once, before the shell may have read it.
    for i in range(5):
        a = owner(f"copied then quit {i}")
        s.until(lambda: s.wl("wl-paste", "--no-newline") == f"copied then quit {i}".encode(), "the copy on the clipboard")
        a.kill()
        a.wait(5)
        s.until(lambda: s.wl("wl-paste", "--no-newline") == f"copied then quit {i}".encode(),
                "the quitting program's copy back on the clipboard", timeout=10)
    check(True, "copy, quit, paste gives what was copied (5 of 5)")

    # Two programs racing: A quits, B copies straight after.
    lost = []
    for i in range(30):
        a = owner(f"first {i}")
        s.until(lambda: s.wl("wl-paste", "--no-newline") == f"first {i}".encode(), "A's copy")
        a.kill()
        b = owner(f"second {i}")
        a.wait(5)
        time.sleep(0.3)
        got = [s.wl("wl-paste", "--no-newline") for _ in range(3)]
        if any(g != f"second {i}".encode() for g in got):
            lost.append((i, got))
        b.kill()
        b.wait(5)
    check(not lost, f"a copy made as its predecessor quit is never replaced by the restore (30 races; lost: {lost})")
    s.msg("clipboard", "clear")
    for pid, comm in s.leftovers():
        if comm == "wl-copy":
            try:
                os.kill(pid, signal.SIGTERM)
            except OSError:
                pass


def dnd_setting(s):
    """[notifications] do_not_disturb is the state at start and on an edit
    of the key; what is switched while the session runs stays until then."""
    BAR = "victi-bar-HEADLESS-1"
    NOTES = "victi-notifications"
    s.msg("notifications", "clear")
    s.write_config("shell.toml", SHELL_TOML.replace("[notifications]\n", "[notifications]\ndo_not_disturb = true\n"))
    s.until(lambda: s.get(NOTES, "notif.dnd") == "true", "do not disturb on from shell.toml")
    s.until(lambda: s.get(BAR, "notif.dnd") == "true", "the bar's bell saying so")
    subprocess.run(["notify-send", "-a", "Mail", "Held back", "by the setting"], env=s.env, timeout=10)
    time.sleep(1.5)
    check(s.layer(NOTES) is None, "no popup while shell.toml says do not disturb")
    # Switched off while the session runs: it stays off over another edit.
    s.msg("notifications", "dnd", "off")
    s.until(lambda: s.get(NOTES, "notif.dnd") == "false", "do not disturb switched off")
    s.write_config("shell.toml", SHELL_TOML.replace("[notifications]\n", "[notifications]\ndo_not_disturb = true\nmax_visible = 4\n"))
    time.sleep(2)
    check(s.get(NOTES, "notif.dnd") == "false", "an edit of another key keeps the switch of the session")
    # Switched on again, then the key edited to false: the edit applies.
    s.msg("notifications", "dnd", "on")
    s.until(lambda: s.get(NOTES, "notif.dnd") == "true", "do not disturb on again")
    s.write_config("shell.toml", SHELL_TOML.replace("[notifications]\n", "[notifications]\ndo_not_disturb = false\n"))
    s.until(lambda: s.get(NOTES, "notif.dnd") == "false", "the key edited to false applies")
    s.write_config("shell.toml", SHELL_TOML)
    s.msg("notifications", "clear")
    check(True, "do_not_disturb is the state at start and on an edit; the switch is the session's")


def key_let_go_late(s):
    """Found in a soak run: clicks on the bar's clock, tray item or bell that
    did nothing. Found: Escape closes the calendar on its press; when the
    key is let go after the popup is gone (it often is under load), the
    release reaches no surface of the bar's, and scaena's key repeat went on
    repeating Escape: every popup the bar opened afterwards closed some 40 ms
    after it opened, until the bar started again. Fixed in scaena (a3f33ff:
    keys held on a surface that goes are let go): the calendar opens again
    and stays open. Escape is pressed once the bar has the keyboard (the
    calendar drawn), not as soon as its scene says the calendar is open."""
    BAR = "victi-bar-HEADLESS-1"
    z = s.zone(BAR, name="clock_hit")
    bar = s.bar_layer()["rect"]
    x, y = centre(z["box"], (bar[0], bar[1]))
    # The bar takes the keyboard with the commit that draws the calendar
    # (`keyboard: exclusive while … cal_open`), a frame after its scene says
    # the calendar is open; under load up to a few hundred ms after. A key
    # pressed in between goes to the window that had the keyboard, as it
    # would for a person pressing before the calendar shows, so the press
    # waits for the bar's keyboard.
    s.click(x, y)
    s.until(lambda: s.get(BAR, "cal_open") == "true", "the calendar")
    s.until(lambda: (s.bar_layer() or {}).get("focused"), "the bar's keyboard with the calendar drawn")
    s.debug(f"key {KEYS['Escape']} press")
    s.until(lambda: s.get(BAR, "cal_open") == "false", "the calendar closed by Escape's press")
    time.sleep(0.3)
    s.debug(f"key {KEYS['Escape']} release")
    time.sleep(0.5)
    s.click(x, y)
    s.until(lambda: s.get(BAR, "cal_open") == "true", "the calendar opened again after an Escape let go once it had closed")
    time.sleep(1.0)
    check(s.get(BAR, "cal_open") == "true",
          "the calendar opens again after an Escape let go once it had closed, and stays open (no Escape repeated)")
    s.key("Escape")
    s.until(lambda: s.get(BAR, "cal_open") == "false", "the calendar closed")
    # The bar's host started again: its keyboard is new (supervisor_killed does it anyway).


def supervisor_killed(s):
    """Found in a soak run: the supervisor killed (SIGKILL) at random moments,
    its hosts still busy leaving; the next one must bring the whole shell
    back every time: the bar, the notifications, two hosts of its own."""
    import random
    BAR = "victi-bar-HEADLESS-1"
    argv = next(p.args for n, p in s.procs if n == "shell")
    for i in range(5):
        old = [(n, p) for n, p in s.procs if n == "shell"]
        time.sleep(random.uniform(0, 2.5))
        for n, p in old:
            p.kill()
            p.wait(10)
        s.procs = [(f"shell-killed-{i}" if n == "shell" else n, p) for n, p in s.procs]
        # Its log kept beside the next one's.
        os.replace(os.path.join(s.out, "shell.log"), os.path.join(s.out, f"shell-killed-{i}.log"))
        shell = s.spawn("shell", argv)
        s.until(lambda: "host:victi-host: pid" in s.msg("status") and " answers as " in s.msg("status"),
                "a new supervisor's hosts answering", timeout=60)
        s.until(lambda: s.zone(BAR, label="Workspace 1") is not None, "the bar back with its workspaces", timeout=60)
        status = s.msg("status")
        check("another program has" not in status, f"every scene under its own name (kill {i + 1})")
        hosts = [pid for pid, comm in s.leftovers() if comm == "scaena"
                 and (proc_stat(pid) or [None, None])[1] == str(shell.pid)]
        others = [pid for pid, comm in s.leftovers() if comm == "scaena" and pid not in hosts]
        check(len(hosts) == 2 and not others, f"two hosts, the new supervisor's, and no other (kill {i + 1}: {hosts}, {others})")
        subprocess.run(["notify-send", "-a", "Mail", "After a supervisor kill", f"number {i + 1}"], env=s.env, timeout=10)
        s.until(lambda: s.layer("victi-notifications") is not None, "a notification card", timeout=30)
        s.msg("notifications", "clear")
        s.until(lambda: s.layer("victi-notifications") is None, "the card cleared", timeout=15)
    check(True, "a supervisor killed 5 times at random moments comes back whole each time")


def lock_keys(s):
    """Caps Lock and Num Lock, as limen tells metator (the window-management
    protocol's keyboard_locks) and metator the shell (`keyboard.caps_lock`,
    `num_lock`): pressed through limen's debug socket, the on-screen display
    says each change, the bar shows a Caps Lock sign while it is on (with
    one layout, the sign alone); the state metator says at its start is no
    change, so a metator started again with Caps Lock on shows nothing."""
    BAR = "victi-bar-HEADLESS-1"
    kbd = lambda: s.metator_state().get("keyboard") or {}
    s.write_config("limen.toml", LIMEN_TOML)
    s.until(lambda: kbd().get("layouts") == ["English (US)"], "metator to say one layout")
    s.until(lambda: kbd().get("caps_lock") is False, "metator to say Caps Lock is off")
    s.until(lambda: not osd_shown(s), "no on-screen display", timeout=8)
    check(s.get(BAR, "kbd.caps") == "false" and s.zone(BAR, name="caps_hit") is None
          and s.zone(BAR, name="kbd_hit") is None, "one layout and Caps Lock off: nothing of the keyboard in the bar")
    s.say(OSD, "fact hold_ms 60000")
    s.key("Caps_Lock")
    s.until(lambda: kbd().get("caps_lock") is True, "metator to say Caps Lock is on")
    s.until(lambda: osd_shown(s) and text_of(s, OSD, "osd.label") == "Caps Lock"
            and text_of(s, OSD, "osd.value") == "On", "the display to say Caps Lock is on")
    s.until(lambda: s.get(BAR, "kbd.caps") == "true" and s.zone(BAR, name="caps_hit") is not None,
            "the bar's Caps Lock sign")
    check(s.zone(BAR, name="kbd_hit") is None and s.zone(BAR, name="caps_hit").get("label") == "Caps Lock on",
          "Caps Lock on: the display says so, the bar shows the sign alone (one layout, no label)")
    vol, bell = s.zone(BAR, name="vol_hit"), s.zone(BAR, name="bell_hit")
    caps = s.zone(BAR, name="caps_hit")
    check(vol["box"][0] < caps["box"][0] < bell["box"][0], "the sign sits where the layout does, before the bell")
    s.settle()
    s.shot("caps-01-on")
    audit(s, BAR, "the bar with the Caps Lock sign")
    s.say(OSD, "fact hold_ms 1600", "emit hide_now")
    s.until(lambda: not osd_shown(s), "the display to go", timeout=8)
    # Two layouts: the label and the sign together; the layout is pressed as
    # before. (A new keymap may start with Caps Lock off: the bar follows
    # what metator says, and it is pressed on again.)
    s.write_config("limen.toml", LIMEN_TOML.replace('"us"', '"us,ru"'))
    s.until(lambda: s.get(BAR, "kbd.many") == "true" and s.zone(BAR, name="kbd_hit") is not None, "the layout in the bar")
    s.until(lambda: s.get(BAR, "kbd.caps") == str(kbd().get("caps_lock")).lower(), "the bar to follow Caps Lock")
    if kbd().get("caps_lock") is False:
        s.key("Caps_Lock")
        s.until(lambda: kbd().get("caps_lock") is True and s.get(BAR, "kbd.caps") == "true", "Caps Lock on again")
    s.until(lambda: s.zone(BAR, name="caps_hit") is None, "the sign alone gone")
    label = s.zone(BAR, name="kbd_hit").get("label")
    check(label == "Keyboard layout: English (US), Caps Lock on",
          f"two layouts and Caps Lock on: the layout's button, its name saying Caps Lock ({label!r})")
    s.say(OSD, "fact hold_ms 1600", "emit hide_now")
    s.until(lambda: not osd_shown(s), "the display to go", timeout=8)
    s.settle()
    s.shot("caps-02-two-layouts")
    s.say(OSD, "fact hold_ms 60000")
    s.key("Caps_Lock")
    s.until(lambda: kbd().get("caps_lock") is False, "metator to say Caps Lock is off")
    s.until(lambda: osd_shown(s) and text_of(s, OSD, "osd.label") == "Caps Lock"
            and text_of(s, OSD, "osd.value") == "Off", "the display to say Caps Lock is off")
    s.until(lambda: s.get(BAR, "kbd.caps") == "false", "the sign to go")
    check(True, "Caps Lock off: the display says so, the sign goes")
    num = kbd().get("num_lock")
    s.key("Num_Lock")
    s.until(lambda: kbd().get("num_lock") is (not num), "metator to say Num Lock changed")
    want = "Off" if num else "On"
    s.until(lambda: text_of(s, OSD, "osd.label") == "Num Lock" and text_of(s, OSD, "osd.value") == want,
            f"the display to say Num Lock is {want.lower()}")
    check(s.get(BAR, "kbd.caps") == "false", f"Num Lock {want.lower()}: the display says so, the bar shows no sign")
    s.key("Num_Lock")
    s.until(lambda: kbd().get("num_lock") is num, "Num Lock back")
    s.say(OSD, "fact hold_ms 1600", "emit hide_now")
    s.until(lambda: not osd_shown(s), "the display to go", timeout=8)
    # metator started again with Caps Lock on: its first word is no change.
    s.key("Caps_Lock")
    s.until(lambda: kbd().get("caps_lock") is True and s.get(BAR, "kbd.caps") == "true", "Caps Lock on again")
    s.until(lambda: not osd_shown(s), "the display to go", timeout=8)
    old = [(n, p) for n, p in s.procs if n == "metator"]
    for n, p in old:
        p.terminate()
        p.wait(10)
    s.procs = [("metator-before" if n == "metator" else n, p) for n, p in s.procs]
    os.replace(os.path.join(s.out, "metator.log"), os.path.join(s.out, "metator-before.log"))
    s.until(lambda: s.get(BAR, "wm.present") == "false", "the bar to see metator gone")
    wm_env = dict(s.env, WAYLAND_DISPLAY="e2e-wm", LIMEN_WM_DISPLAY="e2e-wm", METATOR_SCENES=REPO)
    s.spawn("metator", [s.metator, "--config-dir", s.config], env=wm_env)
    s.until(lambda: s.get(BAR, "wm.present") == "true", "the bar to see metator back", timeout=60)
    s.until(lambda: kbd().get("caps_lock") is True, "the new metator to say Caps Lock is on")
    s.until(lambda: s.get(BAR, "kbd.caps") == "true", "the sign back")
    time.sleep(1.5)
    check(not osd_shown(s), "a metator started again says Caps Lock is on: the bar shows it, the display does not")
    s.key("Caps_Lock")
    s.until(lambda: s.get(BAR, "kbd.caps") == "false", "Caps Lock off at the end")
    s.write_config("limen.toml", LIMEN_TOML)


def ids(s):
    """Each mapped layer surface's id, by namespace."""
    return {l["namespace"]: l["id"] for l in s.state()["layers"] if l.get("mapped")}


def gen_of(s, key):
    """The run a hosted scene is at, as its host says (`running gen N …`)."""
    for line in s.msg("status").splitlines():
        if line.startswith(key + ":") and " gen " in line:
            return line.split(" gen ")[1].split()[0]
    return None


def host_pid(s, host):
    for line in s.msg("status").splitlines():
        if f"(in {host}, pid " in line:
            return int(line.split(f"(in {host}, pid ")[1].split(")")[0])
    return None


def hosted(s):
    """The scenes run in two hosts: a scene that fails starts again alone;
    a host that dies comes back with its scenes; the other host goes on."""
    BAR = "victi-bar-HEADLESS-1"
    status = s.msg("status")
    check(all(f"(in victi-host-private, pid " in l for l in status.splitlines()
              if l.startswith(("session:", "screenshot:", "clipboard:"))),
          "the session menu, the screenshot tool and the clipboard run in the private host")
    check(all("(in victi-host, pid " in l for l in status.splitlines() if l.startswith(("bar:", "osd:", "wallpaper:", "launcher:"))),
          "the bars, the wallpaper, the launcher and the on-screen display in the other")
    main, private = host_pid(s, "victi-host"), host_pid(s, "victi-host-private")
    check(main and private and main != private, f"two host processes ({main}, {private})")

    # The bar's render fails: only the bar gets a new surface.
    before = ids(s)
    bar_gen, osd_gen = gen_of(s, "bar:HEADLESS-1"), gen_of(s, "osd")
    r = s.say(BAR, "fault render")
    check(r.strip().startswith("ok render"), f"a deliberate failure of the bar's render ({r.strip()})")
    s.until(lambda: ids(s).get(BAR) not in (None, before[BAR]), "a new bar surface", timeout=60)
    after = ids(s)
    kept = [n for n in before if n != BAR]
    check(all(after.get(n) == before[n] for n in kept), f"the other scenes keep their surfaces ({kept})")
    s.until(lambda: s.zone(BAR, label="Workspace 1") is not None, "the new bar to show the workspaces again")
    s.until(lambda: s.zone(BAR, label="Test item") is not None, "the tray item in the new bar")
    s.until(lambda: gen_of(s, "bar:HEADLESS-1") not in (None, bar_gen), "the host to say the bar runs again")
    check(host_pid(s, "victi-host") == main, "a bar whose render fails is started again alone, in the same host, told the state")

    # The on-screen display's logic fails: it starts again and works.
    r = s.say(OSD, "fault logic")
    check(r.strip().startswith("ok logic"), f"a deliberate failure of the on-screen display's logic ({r.strip()})")
    s.until(lambda: gen_of(s, "osd") not in (None, osd_gen), "the display started again")
    s.msg("osd", "volume", "down")
    s.until(lambda: osd_shown(s) and text_of(s, OSD, "osd.value") == "55%", "the display working again")
    check(True, "a scene whose logic fails is started again alone and works")
    s.until(lambda: not osd_shown(s), "it to go", timeout=8)

    # The main host dies: the supervisor starts it again and adds every scene again.
    os.kill(main, signal.SIGKILL)
    s.until(lambda: host_pid(s, "victi-host") not in (None, main), "a new main host", timeout=60)
    s.until(lambda: s.zone(BAR, label="Workspace 1") is not None, "the bar back with its workspaces", timeout=60)
    s.until(lambda: s.zone(BAR, label="Test item") is not None, "the tray item back")
    s.until(lambda: s.layer(WALL) is not None, "the wallpaper back")
    check(host_pid(s, "victi-host-private") == private, "the private host goes on untouched")
    s.msg("session")
    s.keyboard_on(MENU, "the session menu, in the host that did not die")
    s.key("Escape")
    s.until(lambda: s.layer(MENU) is None, "the menu closed")
    check(True, "a host that dies comes back with every scene, told the state again")

    # The bar breaks the Wayland protocol: the connection ends, and the host
    # with every scene in it, naming the bar; the supervisor starts it again,
    # counts it in the status, and says it in one notification.
    main = host_pid(s, "victi-host")
    s.say(BAR, "fault protocol")
    s.until(lambda: host_pid(s, "victi-host") not in (None, main), "a new main host after the protocol error", timeout=60)
    s.until(lambda: "restarted once after a protocol error" in s.msg("status"), "the host's restart counted", timeout=30)
    status = s.msg("status")
    check(any(l.startswith("bar:HEADLESS-1:") and "broke the Wayland protocol once" in l for l in status.splitlines()),
          "the bar named as the scene that broke the protocol, in the status")
    s.until(lambda: s.says("victi-notifications", "The bar part restarted after an error"),
            "the notification that the bar restarted", timeout=60)
    s.until(lambda: s.zone(BAR, label="Workspace 1") is not None, "the bar back after the protocol error", timeout=60)
    check(host_pid(s, "victi-host-private") == private, "the private host goes on untouched")
    check(True, "a scene that breaks the protocol is named: its host started again, the count in the status, one notification")

    # A surface made before the bar (the notifications, here, which have shown
    # a popup already) must still be put below the bar's strip: limen arranges
    # layer surfaces by layer and exclusive zone, not by age. Said, not failed.
    subprocess.run(["notify-send", "-a", "Mail", "-u", "critical", "After the restart", "Where does this popup go?"], env=s.env, timeout=10)
    s.until(lambda: s.layer("victi-notifications") is not None, "a popup after the restart")
    top = s.layer("victi-notifications")["rect"][1]
    if top < 40:
        print(f"  NOTE: after a bar restart the popups are placed at y={top:.0f}, over the bar (limen should arrange layer surfaces by layer and zone, not by age)", flush=True)
    else:
        print(f"  ok  the popups are still placed below the bar after it restarted (y={top:.0f})", flush=True)


def shell_memory(s):
    """The shell's scene processes (scaena hosts or scaena processes): how
    many, their resident memory and, on the card, their video memory."""
    pids = [pid for pid, comm in s.leftovers() if comm == "scaena"]
    rss = 0
    for pid in pids:
        try:
            with open(f"/proc/{pid}/status") as f:
                rss += next(int(l.split()[1]) for l in f if l.startswith("VmRSS:"))
        except (OSError, StopIteration):
            pass
    vram = None
    if os.environ.get("VICTI_E2E_GPU") == "hardware":
        r = subprocess.run(["nvidia-smi", "-q", "-d", "PIDS"], capture_output=True, text=True)
        vram, current = 0, None
        for line in r.stdout.splitlines():
            if "Process ID" in line:
                current = int(line.split(":")[1])
            elif "Used GPU Memory" in line and current in pids:
                vram += int(line.split(":")[1].split()[0])
    return len(pids), rss // 1024, vram


def pss_of(pid):
    """A process's proportional set size, KiB (shared pages counted once)."""
    try:
        with open(f"/proc/{pid}/smaps_rollup") as f:
            return next(int(l.split()[1]) for l in f if l.startswith("Pss:"))
    except (OSError, StopIteration):
        return 0


def shell_pss(s):
    """The scene processes' PSS, MiB."""
    return sum(pss_of(pid) for pid, comm in s.leftovers() if comm == "scaena") / 1024


def malloc_in_use(s):
    """What the scene hosts' malloc holds after a trim, MB: each host's
    line of `msg memory trim` ("ROLE: malloc in-use N free F mapped M …"),
    in use plus mapped (the supervisor's own first line left out)."""
    said = s.msg("memory", "trim")
    total = 0
    for line in said.splitlines()[1:]:
        m = re.search(r"malloc in-use (\d+) free \d+ mapped (\d+)", line)
        if m:
            total += int(m.group(1)) + int(m.group(2))
    return total / 1e6, said


def measure_sample(s, what):
    """One sample: PSS, resident and malloc in use (VICTI_E2E_MEASURE_SAMPLES
    of them, a few seconds apart)."""
    for k in range(int(os.environ.get("VICTI_E2E_MEASURE_SAMPLES", "1"))):
        if k:
            time.sleep(4)
        n, rss, _ = shell_memory(s)
        pss = shell_pss(s)
        hosts = plugin_hosts(s)
        hosts_pss = sum(pss_of(pid) for pid, _ in hosts) / 1024
        sup = sum(pss_of(pid) for pid, comm in s.leftovers()
                  if comm == "victi-shell" and pid not in {p for p, _ in hosts}) / 1024
        heap, said = malloc_in_use(s)
        print(f"MEASURE {what} #{k + 1}: {n} scaena processes, PSS {pss:.1f} MiB, {rss} MB resident, malloc in use {heap:.1f} MB;"
              f" supervisor PSS {sup:.1f} MiB; {len(hosts)} plugin hosts, PSS {hosts_pss:.1f} MiB", flush=True)
        if os.environ.get("VICTI_E2E_MEASURE_RAW"):
            print(said, flush=True)


def measure(s):
    """Memory of every scene at rest, then after each overlay has been shown once."""
    s.until(lambda: "starting" not in s.msg("status"), "every scene running", timeout=90)
    s.until(lambda: s.layer(WALL) is not None, "the wallpaper")
    time.sleep(8)
    n, rss, vram = shell_memory(s)
    print(f"MEASURE at rest: {n} scaena processes, {rss} MB resident" + (f", {vram} MiB video" if vram is not None else ""), flush=True)
    measure_sample(s, "at rest, no plugin")
    # VICTI_E2E_MEASURE_PLUGINS=a,b,…: those enabled (approved first), then idle.
    wanted = [p for p in os.environ.get("VICTI_E2E_MEASURE_PLUGINS", "").split(",") if p]
    if wanted:
        for pid in wanted:
            subprocess.run([s.victi_plugin, "approve", pid], env=s.env, capture_output=True, text=True, timeout=20)
            s.msg("plugin", "enable", pid)
        s.until(lambda: all(plugin_list(s).get(p, {}).get("state") == "running" for p in wanted),
                f"{len(wanted)} plugins running", timeout=90)
        time.sleep(12)
        measure_sample(s, f"{len(wanted)} plugins on, idle")
        for pid in wanted:
            s.msg("plugin", "disable", pid)
        time.sleep(4)
    s.msg("osd", "volume", "up")
    s.until(lambda: osd_shown(s), "the display")
    s.msg("launcher", "open")
    s.keyboard_on("victi-launcher", "the launcher")
    s.key("Escape")
    s.msg("session")
    s.keyboard_on(MENU, "the session menu")
    s.key("Escape")
    s.msg("screenshot", "region")
    s.keyboard_on(SHOT, "the screenshot tool")
    s.key("Escape")
    s.msg("clipboard")
    s.keyboard_on(CLIP, "the clipboard")
    s.key("Escape")
    s.msg("notifications", "centre")
    time.sleep(1.5)
    s.msg("notifications", "centre")
    time.sleep(6)
    n, rss, vram = shell_memory(s)
    print(f"MEASURE after each was shown: {n} scaena processes, {rss} MB resident" + (f", {vram} MiB video" if vram is not None else ""), flush=True)


DRIVER_THREADS = ("llvmpipe-", "[vkps]", "card", "gpu device crea")


def threads_of(s):
    """Every thread of every process of the session: (pid, name) of the
    process to {(tid, thread name): context switches so far}."""
    out = {}
    for pid, comm in s.leftovers():
        name = comm
        if comm == "scaena":
            try:
                with open(f"/proc/{pid}/cmdline", "rb") as f:
                    words = f.read().split(b"\0")
                if b"--answer-as" in words:
                    name = "scaena " + words[words.index(b"--answer-as") + 1].decode()
            except (OSError, IndexError):
                pass
        tasks = {}
        try:
            for tid in os.listdir(f"/proc/{pid}/task"):
                try:
                    with open(f"/proc/{pid}/task/{tid}/status") as f:
                        st = dict(l.split(":", 1) for l in f if ":" in l)
                    n = int(st["voluntary_ctxt_switches"]) + int(st["nonvoluntary_ctxt_switches"])
                    tasks[(tid, st["Name"].strip())] = n
                except (OSError, KeyError, ValueError):
                    pass
        except OSError:
            continue
        out[(pid, name)] = tasks
    return out


POLKIT = "victi-polkit"


def keyring_prompter(s):
    """When GNOME Keyring has to ask (a keyring that does not exist yet, a
    password that is not the login's), gcr's prompter does, a GTK program
    started on demand on the session bus: on the test's private bus a
    keyring daemon with no login keyring is asked to store a secret, and
    the prompter's window must come up in the session, take the keys, and
    go with Escape. Skipped, saying why, without gnome-keyring, secret-tool
    or gcr's prompter."""
    prompter = next((p for p in ("/usr/lib/gcr-prompter", "/usr/libexec/gcr-prompter") if os.path.exists(p)), None)
    if not (shutil.which("gnome-keyring-daemon") and shutil.which("secret-tool") and prompter):
        skipped("the keyring's prompter", "gnome-keyring, secret-tool or gcr-prompter is not installed")
        return
    # The bus starts the prompter with its own environment: tell it the display.
    subprocess.run(["dbus-update-activation-environment", "WAYLAND_DISPLAY=e2e", f"XDG_RUNTIME_DIR={s.rt}",
                    f"XDG_DATA_HOME={s.env['XDG_DATA_HOME']}"], env=s.env, capture_output=True, timeout=10)
    s.spawn("gnome-keyring", ["gnome-keyring-daemon", "--start", "--foreground", "--components=secrets"])
    s.until(lambda: os.path.exists(os.path.join(s.rt, "keyring", "control")), "the keyring daemon")
    wid = lambda w: w.get("id", w.get("identifier"))
    before = {wid(w) for w in s.windows()}
    asker = subprocess.Popen(["secret-tool", "store", "--label=VictiDE e2e", "victi-e2e", "prompt"], env=s.env,
                             stdin=subprocess.PIPE, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, text=True)
    asker.stdin.write("not a real secret")
    asker.stdin.close()
    s.procs.append(("secret-tool", asker))
    new = lambda: [w for w in s.windows() if wid(w) not in before and w.get("visible")]
    s.until(lambda: new(), "gcr's prompter to open a window", timeout=30)
    w = new()[0]
    s.settle()
    s.shot("keyring-01-prompter")
    check(True, f"GNOME Keyring asks through gcr's prompter: a window of the session ({w.get('app_id')!r}, {w.get('title')!r})")
    s.key("Escape")
    s.until(lambda: not new(), "the prompter to go on Escape", timeout=15)
    check(True, "Escape answers it: the window goes")
    try:
        asker.wait(10)
    except subprocess.TimeoutExpired:
        asker.kill()


def field_picture(s, tag):
    """The polkit dialog's field as it is on the screen now (but for its
    first few pixels, where the caret blinks), grey: the only way to see
    whether it holds something, since nothing tells its text."""
    from PIL import Image
    s.settle()
    z = s.zone(POLKIT, label="Password")
    rect = s.layer(POLKIT)["rect"]
    x, y, w, h = z["box"]
    path = s.shot(f"polkit-field-{tag}")
    with Image.open(path) as im:
        return im.convert("L").crop((int(rect[0] + x + 14), int(rect[1] + y + 3),
                                     int(rect[0] + x + min(w, 200)), int(rect[1] + y + h - 3)))


def field_empty(s, empty, tag):
    """Whether the field looks as it did empty (its placeholder, no dots)."""
    from PIL import ImageChops
    now = field_picture(s, tag)
    diff = ImageChops.difference(now, empty)
    return sum(diff.getdata()) / max(1, diff.width * diff.height) < 4


def polkit_result(s, cookie):
    """What the agent answered polkit's BeginAuthentication for COOKIE: `ok`,
    an error's name, or None while it is pending."""
    for line in reversed(s.polkit_lines):
        if line.startswith(f"result {cookie} "):
            return line.split(" ", 2)[2]
    return None


def registrations(s):
    return [l for l in s.polkit_lines if l.startswith("registered ")]


def polkit(s):
    """The polkit dialog (polkit/), against fake_polkit.py on the test's
    private system bus: the shell registers as the agent of its session; a
    request shows the dialog with the message, the action and the user, the
    keyboard on its field; a wrong answer is said and asked again, with the
    field emptied; the right one completes the request; Escape and polkit's
    own cancel complete it as cancelled; two requests come one after the
    other, the second counted; nothing is shown while the session is locked
    (a request waits, and one open when it locks is hidden and emptied), and
    everything comes back at the unlock; Caps Lock is said; another agent
    holding the session leaves the shell passive, said once, until it goes;
    `[polkit] agent = false` takes the shell's agent off the bus and back.
    Throughout, what is typed is in no log, no state, nothing told."""
    import pwd
    me = pwd.getpwuid(os.getuid()).pw_name
    uid = os.getuid()
    pw = s.polkit_password
    wrong = "wrong" + "".join(reversed(pw))[:10]
    partial = "partial" + pw[4:9]
    CANCELLED = "org.freedesktop.PolicyKit1.Error.Cancelled"

    s.until(lambda: any(l.split()[2] == "e2e" for l in registrations(s)), "the shell to register as the agent", timeout=60)
    check(True, "the shell registered as the authentication agent of its session (e2e)")
    s.until(lambda: "polkit agent: the session's authentication agent" in s.msg("status"), "msg status to say it is the agent")
    check(s.layer(POLKIT) is None, "no dialog without a request")

    # ── a request, a wrong answer, the right one ────────────────
    msg1 = "Authentication is needed to mount Test Disk"
    s.polkit_order(f"begin c1 {uid} org.victi.test.mount {msg1}")
    s.keyboard_on(POLKIT, "the dialog, with the keyboard")
    s.until(lambda: s.says(POLKIT, msg1) and s.says(POLKIT, "org.victi.test.mount") and s.says(POLKIT, me),
            "the dialog to say the message, the action and whose password")
    s.until(lambda: s.says(POLKIT, "Password:"), "PAM's prompt")
    check(True, f"a request shows the dialog with its message, its action and the user ({me}), the keyboard on it")
    audit(s, POLKIT, "the dialog")
    s.settle()
    s.shot("polkit-01-asking")
    empty = field_picture(s, "empty")
    watcher = subprocess.Popen([s.scaena, "--say", POLKIT, "watch", "0", "answer", "reply"], env=s.env,
                               stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, text=True)
    time.sleep(0.3)
    s.type(wrong)
    time.sleep(0.5)
    told = json.dumps(s.describe(POLKIT)) + json.dumps(s.state())
    check(wrong not in told, "what is typed is in neither what the dialog tells (describe, AT-SPI's source) nor limen's state")
    check(s.get(POLKIT, "answer") == "(hidden)" and s.say(POLKIT, f'wait answer == "{wrong}" 1s').startswith("?"),
          "the field's text to no peer of the socket: `get answer` says (hidden), `wait` will not compare it")
    check(not field_empty(s, empty, "typed"), "what was typed shows in the field (as dots)")
    # Copied from the field (all of it selected, then each key that copies or
    # cuts): the clipboard keeps what it had.
    s.wl("wl-copy", data=b"before the dialog")
    s.until(lambda: s.wl("wl-paste", "--no-newline") == b"before the dialog", "the clipboard set")
    for keys in (("LeftCtrl", "a"), ("LeftCtrl", "c"), ("LeftCtrl", "x")):
        s.chord(*keys)
    time.sleep(0.8)
    check(s.wl("wl-paste", "--no-newline") == b"before the dialog" and not field_empty(s, empty, "after-copy"),
          "Ctrl+C and Ctrl+X in the field: nothing reaches the clipboard, the field keeps its text")
    s.key("Return")
    s.until(lambda: f"helper c1 {me} wrong" in s.polkit_lines, "polkit's helper to get a wrong answer")
    s.until(lambda: s.says(POLKIT, "That was not the password"), "the dialog to say it was wrong")
    s.until(lambda: field_empty(s, empty, "wrong"), "the field emptied")
    s.settle()
    s.shot("polkit-02-wrong")
    check(polkit_result(s, "c1") is None and s.layer(POLKIT) is not None,
          "a wrong answer: said, the field emptied, asked again, the request still open")
    s.type(pw)
    s.key("Return")
    s.until(lambda: polkit_result(s, "c1") is not None, "the request to end")
    check(polkit_result(s, "c1") == "ok" and f"helper c1 {me} right" in s.polkit_lines, "the right answer: granted")
    s.until(lambda: s.layer(POLKIT) is None, "the dialog to go")
    watcher.terminate()
    watched = watcher.communicate(timeout=5)[0]
    check(wrong not in watched and pw not in watched,
          f"`watch` on the field says no letter of it ({len(watched.splitlines())} lines, e.g. {watched.splitlines()[:1]})")

    # ── cancelled: Escape, and polkit's own ─────────────────────
    s.polkit_order(f"begin c2 {uid} org.victi.test.mount {msg1}")
    s.keyboard_on(POLKIT, "the dialog again")
    s.until(lambda: s.says(POLKIT, "Password:"), "PAM's prompt")
    check(field_empty(s, empty, "c2"), "after the request granted, the next one opens with an empty field")
    s.type(partial)
    s.key("Escape")
    s.until(lambda: polkit_result(s, "c2") is not None, "the request to end")
    check(polkit_result(s, "c2") == CANCELLED, "Escape: polkit is told the request was cancelled")
    s.until(lambda: s.layer(POLKIT) is None, "the dialog to go")
    s.polkit_order(f"begin c3 {uid} org.victi.test.mount {msg1}")
    s.keyboard_on(POLKIT, "the dialog again")
    s.until(lambda: s.says(POLKIT, "Password:"), "PAM's prompt")
    check(field_empty(s, empty, "c3"), "after Escape, the next request opens with an empty field")
    s.polkit_order("cancel c3")
    s.until(lambda: polkit_result(s, "c3") is not None and s.layer(POLKIT) is None, "polkit's cancel to close it")
    check(polkit_result(s, "c3") == CANCELLED, "polkit gives up on a request (CancelAuthentication): the dialog goes")

    # ── two requests: one at a time, counted ────────────────────
    msg4, msg5 = "Authentication is needed to change the system time", "Authentication is needed to run a program as root"
    s.polkit_order(f"begin c4 {uid} org.victi.test.time {msg4}")
    s.polkit_order(f"begin c5 {uid} org.victi.test.exec {msg5}")
    s.keyboard_on(POLKIT, "the dialog")
    s.until(lambda: s.says(POLKIT, msg4) and s.says(POLKIT, "Password:"), "the first request")
    check(not s.says(POLKIT, msg5) and not s.says(POLKIT, "Request 2"), "two requests: the first alone, not counted yet")
    s.type(pw)
    s.key("Return")
    s.until(lambda: polkit_result(s, "c4") == "ok", "the first granted")
    s.until(lambda: s.says(POLKIT, msg5) and s.says(POLKIT, "Request 2") and s.says(POLKIT, "Password:"), "the second, counted")
    check(polkit_result(s, "c5") is None and field_empty(s, empty, "c5"),
          "then the second, with its own message, \"Request 2\", the field empty")
    s.settle()
    s.shot("polkit-03-second")
    s.type(pw)
    s.key("Return")
    s.until(lambda: polkit_result(s, "c5") == "ok" and s.layer(POLKIT) is None, "the second granted and the dialog gone")
    check(True, "both granted, one after the other")

    # ── locked: nothing shown, the request waits ────────────────
    s.msg("session", "locked")
    s.polkit_order(f"begin c6 {uid} org.victi.test.mount {msg1}")
    s.until(lambda: "a request waits for the session to be unlocked" in s.msg("status"), "the request held by the lock")
    time.sleep(1.5)
    check(s.layer(POLKIT) is None and polkit_result(s, "c6") is None,
          "a request while the session is locked: nothing shown, the request waits")
    s.msg("session", "unlocked")
    s.keyboard_on(POLKIT, "the dialog after the unlock")
    s.until(lambda: s.says(POLKIT, msg1) and s.says(POLKIT, "Password:"), "the waiting request")
    s.type(pw)
    s.key("Return")
    s.until(lambda: polkit_result(s, "c6") == "ok", "the waiting request granted")
    check(True, "unlocked: the request that waited is shown and granted")
    s.until(lambda: s.layer(POLKIT) is None, "the dialog to go")
    s.polkit_order(f"begin c7 {uid} org.victi.test.mount {msg1}")
    s.keyboard_on(POLKIT, "the dialog")
    s.until(lambda: s.says(POLKIT, "Password:"), "PAM's prompt")
    s.type(partial)
    s.msg("session", "locked")
    s.until(lambda: s.layer(POLKIT) is None, "the dialog to hide")
    check(polkit_result(s, "c7") is None, "the session locks with the dialog open: hidden, the request kept")
    s.msg("session", "unlocked")
    s.keyboard_on(POLKIT, "the dialog after the unlock")
    check(field_empty(s, empty, "c7"), "back after the unlock with its field emptied")
    s.type(pw)
    s.key("Return")
    s.until(lambda: polkit_result(s, "c7") == "ok", "the request granted after the unlock")
    check(True, "unlocked: asked again from an empty field, granted")
    s.until(lambda: s.layer(POLKIT) is None, "the dialog to go")

    # ── Caps Lock ───────────────────────────────────────────────
    s.polkit_order(f"begin c8 {uid} org.victi.test.mount {msg1}")
    s.keyboard_on(POLKIT, "the dialog")
    s.key("Caps_Lock")
    s.until(lambda: s.says(POLKIT, "Caps Lock is on"), "the dialog to say Caps Lock is on")
    s.settle()
    s.shot("polkit-04-caps")
    s.key("Caps_Lock")
    s.until(lambda: not s.says(POLKIT, "Caps Lock is on"), "Caps Lock off")
    check(True, "Caps Lock on and off: said under the field")
    s.key("Escape")
    s.until(lambda: polkit_result(s, "c8") == CANCELLED, "cancelled")

    # ── another agent holds the session ─────────────────────────
    s.polkit_order("taken 1")
    s.polkit_order("restart")
    s.until(lambda: any(l.startswith("refused ") for l in s.polkit_lines), "polkit to refuse the shell (another agent)")
    s.until(lambda: "not the session's agent" in s.msg("status"), "msg status to say it is passive")
    time.sleep(7)
    refused = sum(1 for l in s.polkit_lines if l.startswith("refused "))
    with open(os.path.join(s.out, "shell.log"), errors="replace") as f:
        said = f.read().count("another agent is, and I will ask again")
    check(refused >= 2 and said == 1,
          f"another agent holds the session: the shell stays passive, asks again ({refused} times), says so once ({said})")
    n = len(registrations(s))
    s.polkit_order("taken 0")
    s.until(lambda: len(registrations(s)) > n, "the shell to take the session once it is free", timeout=90)
    s.until(lambda: "polkit agent: the session's authentication agent" in s.msg("status"), "msg status to say it is the agent")
    check(True, "the other agent gone: the shell is the agent again")

    # ── [polkit] agent = false ──────────────────────────────────
    s.write_config("shell.toml", SHELL_TOML + "[polkit]\nagent = false\n")
    s.until(lambda: any(l.startswith("agent-gone ") for l in s.polkit_lines), "the agent to leave the bus")
    s.until(lambda: "polkit agent: off" in s.msg("status"), "msg status to say it is off")
    check(True, "[polkit] agent = false: the shell's agent leaves the bus (its host started again)")
    n = len(registrations(s))
    s.write_config("shell.toml", SHELL_TOML)
    s.until(lambda: len(registrations(s)) > n, "the agent back", timeout=60)
    check(True, "turned on again: registered again")

    # ── GNOME Keyring's own prompt, under VictiDE ──────────────
    keyring_prompter(s)

    # ── the password nowhere ────────────────────────────────────
    found = []
    for root in (s.out, s.rt):
        for d, _, files in os.walk(root):
            for name in files:
                path = os.path.join(d, name)
                try:
                    if not os.path.isfile(path) or os.path.islink(path):
                        continue
                    with open(path, "rb") as f:
                        data = f.read()
                except OSError:
                    continue
                for word in (pw, wrong, partial):
                    if word.encode() in data:
                        found.append(f"{path}: {word == pw and 'the password' or 'a typed word'}")
    check(not found, f"what was typed is in no log and no file of the session (debug level), searched {s.out} and {s.rt}: {found}")


def idle(s, seconds):
    """Wake-ups of every process (and its busiest threads) with nothing to do."""
    s.until(lambda: "starting" not in s.msg("status"), "every scene running", timeout=90)
    s.until(lambda: s.layer(WALL) is not None, "the wallpaper")
    s.pointer(SIZE[0] // 2, SIZE[1] // 2)
    time.sleep(10)
    s.settle()
    for window in range(2):
        f0 = s.state()["frames"]
        a, t0 = threads_of(s), time.time()
        time.sleep(seconds)
        b, dt = threads_of(s), time.time() - t0
        frames = s.state()["frames"] - f0
        print(f"IDLE window {window + 1}: {dt:.0f} s, limen drew {frames} frames", flush=True)
        shell_total = shell_own = 0.0
        for key in sorted(b):
            before = a.get(key, {})
            per = {t: (n - before.get(t, n)) / dt for t, n in b[key].items()}
            total = sum(per.values())
            # The card driver's threads: lavapipe's, NVIDIA's, and those it
            # starts from scaena's `card` thread (named after it).
            own = sum(v for (tid, name), v in per.items() if not name.startswith(DRIVER_THREADS))
            if key[1] not in ("limen", "metator", "dbus-daemon", "fake-pulse",
                              "python3", "sleep"):
                shell_total += total
                shell_own += own
            busy = ", ".join(f"{name} {v:.1f}" for (tid, name), v in sorted(per.items(), key=lambda x: -x[1]) if v >= 0.05)
            print(f"IDLE   {key[1]:28} {total:6.1f}/s  (without the driver's {own:.1f})   {busy}", flush=True)
        print(f"IDLE   the shell (supervisor and its scenes): {shell_total:.1f} wake-ups/s, "
              f"{shell_own:.1f} without the card driver's threads", flush=True)

# ── the desktop widgets ──────────────────────────────────────────

WIDGETS1 = "victi-widgets-HEADLESS-1"


def widget_items(s):
    """`msg widgets list`: one dict a widget."""
    out = s.msg("widgets", "list")
    return [json.loads(l) for l in out.splitlines() if l.strip()]


def widget_item(s, wid):
    return next((i for i in widget_items(s) if i["id"] == wid), None)


def widget_box(s, scene, label):
    """A zone's box on the screen (the surface covers its output from its corner)."""
    z = s.zone(scene, label=label)
    if z is None:
        return None
    layer = s.layer(scene) or {}
    rect = layer.get("rect") or [0, 0, 0, 0]
    b = z["box"]
    return [b[0] + rect[0], b[1] + rect[1], b[2], b[3]]


def scene_threads(s, name, thread):
    """Context switches so far of one thread name in the processes whose
    `--answer-as` is `name` (a scene in a process of its own)."""
    total = None
    for (pid, pname), tasks in threads_of(s).items():
        if pname == f"scaena {name}":
            total = (total or 0) + sum(n for (tid, t), n in tasks.items() if t == thread)
    return total


def scene_wakes(s, name, seconds):
    """Every thread's wake-ups of a scene's own process in that time."""
    def count():
        for (pid, pname), tasks in threads_of(s).items():
            if pname == f"scaena {name}":
                return {t: n for (tid, t), n in tasks.items()}
        return None
    a = count()
    time.sleep(seconds)
    b = count()
    if a is None or b is None:
        return None
    return {t: b.get(t, 0) - a.get(t, 0) for t in b}


def widgets(s):
    """The desktop widgets: nothing on the desktop and nothing running by
    default; `msg widgets add` putting a clock on the output named, on the
    bottom layer under the windows, saved in shell.toml with the output's
    make and model; the edit mode over the windows; a drag that moves it,
    landing on the grid, saved, and kept across a supervisor killed and
    started again; a full-screen window closing the surface and stopping
    the clock's seconds (the scene's wake-ups counted, the scene in a
    process of its own); the weather asking nothing of the internet until
    shell.toml allows it; a second output with a layout of its own, which
    comes back on another connector; pictures of a desktop with several."""
    # A stand-in for curl that says it was run: nothing may run it unasked.
    curl = os.path.join(s.rt, "bin", "curl")
    with open(curl, "w") as f:
        f.write(f"#!/bin/sh\necho \"$@\" >> {s.rt}/curl.ran\n"
                "case \"$*\" in *api.open-meteo.com/v1/forecast*) echo '{\"current\":{\"temperature_2m\":21.4,"
                "\"apparent_temperature\":20.2,\"weather_code\":2,\"wind_speed_10m\":9}}' ;; *) exit 7 ;; esac\n")
    os.chmod(curl, 0o755)

    s.wm_action("focus-workspace", "8")
    s.until(lambda: not any(w["visible"] for w in s.windows()), "an empty workspace")
    check(widget_items(s) == [], "no widgets by default")
    check(not any(n.startswith("victi-widgets") for n in s.mapped_layers()), "no widget surface by default")
    check("widgets:" not in s.msg("status"), "nothing runs for the widgets on an empty desktop")
    s.settle()
    base = host_wakes(s, 10)
    print(f"WAKES  no widgets: the scene host's threads {sum(base.values()) if base else None} in 10 s", flush=True)

    # A clock, on the output named.
    wid = s.msg("widgets", "add", "clock", "HEADLESS-1")
    check(wid == "clock-1", f"`msg widgets add` answers the new widget's id ({wid!r})")
    s.until(lambda: s.layer(WIDGETS1) is not None, "the widgets' surface on HEADLESS-1", timeout=60)
    layer = s.layer(WIDGETS1)
    check(layer["layer"] == "bottom" and layer["output"] == "HEADLESS-1",
          f"on the bottom layer of HEADLESS-1, under the windows ({layer['layer']}, {layer['output']})")
    check(layer["keyboard_interactivity"] == "none", f"it does not take the keyboard ({layer['keyboard_interactivity']})")
    s.until(lambda: s.zone(WIDGETS1, label="Clock") is not None, "the clock's plate", timeout=30)
    s.settle()
    one = host_wakes(s, 10)
    print(f"WAKES  a clock in minutes: the scene host's threads {sum(one.values()) if one else None} in 10 s, "
          f"its clock thread {one.get('clock') if one else None}", flush=True)
    check(one is not None and one.get("clock", 0) <= 1, f"a clock in minutes does not wake every second ({one and one.get('clock')})")
    item = widget_item(s, "clock-1")
    check(item["output"] == "VictiDE limen headless" and item["on"] == "HEADLESS-1",
          f"saved under the output's make and model, on HEADLESS-1 now ({item})")
    with open(os.path.join(s.config, "shell.toml")) as f:
        toml = f.read()
    check('[[widgets.item]]\nid = "clock-1"\ntype = "clock"' in toml, "written into shell.toml as [[widgets.item]]")
    check(toml.startswith("version = 2\n[bar]"), "the rest of shell.toml kept as it was")
    box = widget_box(s, WIDGETS1, "Clock")
    check(box is not None and box[0] == item["x"] and box[1] == item["y"],
          f"drawn where it is saved ({box}, {item['x']}, {item['y']})")
    # It takes no room from the windows: a window opened now fills the output's usable area.
    s.window("victi-wid-win", "30506f")
    win = next(w for w in s.windows() if w["app_id"] == "victi-wid-win")
    shot = s.shot("widgets-under-a-window")
    check(win["visible"], "a window opens over the widgets")
    s.wm_action("close-window")
    s.until(lambda: not any(w["app_id"] == "victi-wid-win" for w in s.windows()), "the window closed")

    # The edit mode: over the windows, the gallery, a drag.
    s.msg("widgets", "edit")
    s.until(lambda: (s.layer(WIDGETS1) or {}).get("layer") == "top", "the edit mode raises the widgets over the windows")
    s.until(lambda: s.zone(WIDGETS1, label="Add Calendar") is not None, "the gallery")
    s.settle()
    s.shot("widgets-edit-mode")
    grab = widget_box(s, WIDGETS1, "Move Clock")
    x0, y0 = grab[0] + grab[2] / 2, grab[1] + grab[3] / 2
    dx, dy = 251, 133
    s.pointer(x0, y0)
    time.sleep(0.2)
    s.debug(f"button {BTN_LEFT} press")
    time.sleep(0.1)
    for i in range(1, 16):
        s.pointer(x0 + dx * i / 15, y0 + dy * i / 15)
        time.sleep(0.03)
    time.sleep(0.3)
    s.debug(f"button {BTN_LEFT} release")
    want = (round((item["x"] + dx) / 8) * 8, round((item["y"] + dy) / 8) * 8)
    s.until(lambda: (widget_item(s, "clock-1")["x"], widget_item(s, "clock-1")["y"]) == want,
            f"the drag lands on the grid at {want}")
    s.settle()
    box = widget_box(s, WIDGETS1, "Move Clock")
    check(box is not None and (box[0], box[1]) == want, f"drawn where it landed ({box})")
    # Escape ends the edit mode.
    s.key("Escape")
    s.until(lambda: (s.layer(WIDGETS1) or {}).get("layer") == "bottom", "Escape: back under the windows")

    # A supervisor killed and started again: the clock where it was left.
    argv = next(p.args for n, p in s.procs if n == "shell")
    for n, p in [(n, p) for n, p in s.procs if n == "shell"]:
        p.kill()
        p.wait(10)
    s.procs = [("shell-widgets-killed" if n == "shell" else n, p) for n, p in s.procs]
    os.replace(os.path.join(s.out, "shell.log"), os.path.join(s.out, "shell-widgets-killed.log"))
    s.spawn("shell", argv)
    s.until(lambda: widget_box(s, WIDGETS1, "Clock") is not None, "the clock back after the supervisor's restart", timeout=60)
    box = widget_box(s, WIDGETS1, "Clock")
    check((box[0], box[1]) == want, f"in the same place after a restart ({box}, {want})")

    # Several, for the pictures and the rest.
    for kind in ("calendar", "system", "analog", "media", "notifications", "volume", "network", "moon", "weather"):
        s.msg("widgets", "add", kind, "HEADLESS-1")
    s.msg("widgets", "set", "analog-1", "seconds", "on")
    s.until(lambda: s.zone(WIDGETS1, label="Weather") is not None and s.zone(WIDGETS1, label="Analog clock") is not None,
            "the widgets added", timeout=60)
    time.sleep(3)
    s.settle()
    s.shot("widgets-desktop-dark")
    check(s.ran("curl") == [], f"the weather asks nothing of the internet while it is not allowed ({s.ran('curl')})")
    s.write_config("victi.toml", "version = 1\n[appearance]\nscheme = \"light\"\n")
    time.sleep(2)
    s.settle()
    s.shot("widgets-desktop-light")
    s.write_config("victi.toml", "version = 1\n")
    time.sleep(1)

    # The weather, allowed: asked of Open-Meteo, https only, 10 s at most.
    with open(os.path.join(s.config, "shell.toml")) as f:
        toml = f.read()
    s.write_config("shell.toml", toml + '\n[widgets.weather]\nenabled = true\nlocation = "52.52, 13.41"\n')
    s.until(lambda: s.get(WIDGETS1, "wx.temp") == "21°", "the weather shown once allowed", timeout=30)
    asked = s.ran("curl")
    check(len(asked) == 1 and "--max-time 10" in asked[0] and "--proto =https" in asked[0]
          and "latitude=52.5200&longitude=13.4100" in asked[0], f"asked once, of Open-Meteo, for that place ({asked})")
    check(s.get(WIDGETS1, "wx.sky") == "Partly cloudy" and s.get(WIDGETS1, "wx.more") == "feels 20° · wind 9 km/h",
          "the sky and the rest read from the answer")
    s.settle()
    s.shot("widgets-desktop-weather")

    # A full-screen window: the surface closes, the seconds stop.
    s.msg("widgets", "set", "clock-1", "seconds", "on")
    s.until(lambda: s.get(WIDGETS1, "sec") not in ("", "-1"), "the seconds shown")
    s.settle()
    shown = host_wakes(s, 6)
    print(f"WAKES  shown: the host's clock thread {shown.get('clock') if shown else None} in 6 s, "
          f"all its threads {sum(shown.values()) if shown else None}", flush=True)
    check(shown is not None and shown.get("clock", 0) >= 5,
          f"shown with its seconds, the clock's thread wakes every second ({shown and shown.get('clock')} in 6 s)")
    s.window("victi-wid-full", "101010")
    s.wm_action("toggle-fullscreen")
    s.until(lambda: s.get(WIDGETS1, "wid.covered") == "true", "told a full-screen window covers the output")
    s.until(lambda: s.layer(WIDGETS1) is None, "the widgets' surface closed under the full-screen window")
    # (A second already on its way when it closed is still told.)
    time.sleep(1.5)
    before = s.get(WIDGETS1, "sec")
    covered = host_wakes(s, 6)
    after = s.get(WIDGETS1, "sec")
    check(before == after, f"no seconds told while covered ({before} → {after})")
    print(f"WAKES  covered: the host's clock thread {covered.get('clock') if covered else None} in 6 s, "
          f"all its threads {sum(covered.values()) if covered else None}", flush=True)
    check(covered is not None and covered.get("clock", 0) <= 1,
          f"the clock's thread sleeps while the widgets are covered ({covered and covered.get('clock')} wake-ups in 6 s)")
    s.wm_action("toggle-fullscreen")
    s.until(lambda: s.layer(WIDGETS1) is not None, "back when the window leaves full screen")
    s.until(lambda: s.get(WIDGETS1, "sec") != after, "the seconds again")
    s.wm_action("close-window")
    s.until(lambda: not any(w["app_id"] == "victi-wid-full" for w in s.windows()), "the full-screen window closed")

    # A second output, with a layout of its own; it comes back on another connector.
    s.debug("output-add 1280x720+1280+0:make=Acme:model=Panel")
    s.until(lambda: len(s.state()["outputs"]) == 2, "a second output")
    second = next(o["name"] for o in s.state()["outputs"] if o["name"] != "HEADLESS-1")
    w2 = f"victi-widgets-{second}"
    check(s.layer(w2) is None, "no widgets on an output that has none")
    nid = s.msg("widgets", "add", "note", second)
    s.until(lambda: s.zone(w2, label="Note") is not None, "a note on the second output", timeout=60)
    item = widget_item(s, nid)
    check(item["output"] == "Acme Panel" and item["on"] == second, f"saved under its make and model ({item})")
    check(s.zone(w2, label="Clock") is None and s.zone(WIDGETS1, label="Note") is None,
          "each output shows its own widgets")
    s.debug(f"output-remove {second}")
    s.until(lambda: len(s.state()["outputs"]) == 1, "the second output unplugged")
    check(widget_item(s, nid)["on"] is None, "its note kept while it is away")
    s.debug("output-add 1280x720+1280+0:make=Acme:model=Panel:name=DP-7")
    s.until(lambda: s.zone("victi-widgets-DP-7", label="Note") is not None,
            "the same monitor on another connector: its note back", timeout=60)
    s.debug("output-remove DP-7")
    s.until(lambda: len(s.state()["outputs"]) == 1, "the monitor unplugged again")

    # Off: every widget hidden, the layout kept.
    s.msg("widgets", "off")
    s.until(lambda: s.layer(WIDGETS1) is None, "[widgets] enabled = false hides them")
    check(len(widget_items(s)) == 11, f"and keeps them ({len(widget_items(s))})")
    s.msg("widgets", "on")
    s.until(lambda: s.layer(WIDGETS1) is not None, "back on", timeout=60)

    # The rest of the widgets, for a second picture; a note written in.
    for i in widget_items(s):
        if i["on"] == "HEADLESS-1" and i["id"] != "clock-1":
            s.msg("widgets", "remove", i["id"])
    for kind in ("monitor", "disks", "processes", "workspaces", "keyboard", "nightlight", "note"):
        s.msg("widgets", "add", kind, "HEADLESS-1")
    s.until(lambda: s.zone(WIDGETS1, label="Write in the note") is not None
            and s.zone(WIDGETS1, label="Top processes") is not None, "the rest of the widgets", timeout=60)
    note = next(i["id"] for i in widget_items(s) if i["type"] == "note" and i["on"] == "HEADLESS-1")
    box = widget_box(s, WIDGETS1, "Write in the note")
    s.click(box[0] + box[2] / 2, box[1] + box[3] / 2)
    s.until(lambda: (s.layer(WIDGETS1) or {}).get("focused") is True, "a note takes the keyboard while it is written in")
    s.type("hello")
    s.key("Return")
    kept = os.path.join(s.rt, "data", "scaena", "widgets", f"note-{note}.txt")
    s.until(lambda: os.path.exists(kept) and open(kept).read() == "hello", f"the note kept in {kept}")
    s.until(lambda: (s.layer(WIDGETS1) or {}).get("keyboard_interactivity") == "none", "and lets the keyboard go")
    time.sleep(8)
    s.settle()
    s.shot("widgets-desktop-more")
    # And the last of them.
    for i in widget_items(s):
        if i["on"] == "HEADLESS-1" and i["type"] in ("monitor", "disks", "processes", "workspaces", "note"):
            s.msg("widgets", "remove", i["id"])
    for kind in ("visualizer", "shortcuts", "devices", "battery", "netspeed"):
        s.msg("widgets", "add", kind, "HEADLESS-1")
    s.until(lambda: s.zone(WIDGETS1, label="Network speed") is not None, "the last of the widgets", timeout=60)
    time.sleep(4)
    s.settle()
    s.shot("widgets-desktop-rest")
    check(True, "the desktop widgets")


def host_wakes(s, seconds):
    """Wake-ups of the main scene host's threads in that time, by thread
    name (the host runs the bar, the dock, the wallpaper and the widgets;
    a service's provider is a thread of its own: `clock` for the clock's
    minutes and seconds)."""
    def count():
        for (pid, name), tasks in threads_of(s).items():
            if name.startswith("scaena victi-host.") and "private" not in name:
                out = {}
                for (tid, t), n in tasks.items():
                    out[t] = out.get(t, 0) + n
                return out
        return None
    a = count()
    time.sleep(seconds)
    b = count()
    if a is None or b is None:
        return None
    return {t: b.get(t, 0) - a.get(t, 0) for t in b}

# ── the player ──────────────────────────────────────────────────

PLAYER = "victi-player"
# The title's contrast over the brightest cover there is (white), measured
# off the screen: WCAG's ratio for body text.
TITLE_CONTRAST = 4.5

LRC = "[00:00.50]First line of the song\n[00:03.00]Second line\n[00:06.00]\n[00:09.00]Fourth line, after a pause\n" + \
      "".join(f"[00:{12 + 3 * i:02d}.00]Line {i + 5}\n" for i in range(12))


class Lrclib:
    """A stand-in for lrclib.net on this machine: says every question it
    was asked, answers "Night Bus" with timed lines and nothing else."""

    def __init__(self):
        import http.server
        import threading
        import urllib.parse
        self.asked = []
        me = self

        class Handler(http.server.BaseHTTPRequestHandler):
            def do_GET(self):
                url = urllib.parse.urlsplit(self.path)
                q = urllib.parse.parse_qs(url.query)
                me.asked.append((url.path, q))
                if url.path.endswith("/get") and q.get("track_name") == ["Night Bus"]:
                    body = json.dumps({"trackName": "Night Bus", "artistName": "The Test Band", "duration": 200,
                                       "syncedLyrics": LRC, "plainLyrics": ""}).encode()
                    self.send_response(200)
                elif url.path.endswith("/search"):
                    body = b"[]"
                    self.send_response(200)
                else:
                    body = b'{"code":404,"name":"TrackNotFound"}'
                    self.send_response(404)
                self.send_header("Content-Type", "application/json")
                self.send_header("Content-Length", str(len(body)))
                self.end_headers()
                self.wfile.write(body)

            def log_message(self, *a):
                pass

        self.server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        self.port = self.server.server_address[1]
        threading.Thread(target=self.server.serve_forever, daemon=True).start()

    def close(self):
        self.server.shutdown()


class Mpris:
    """A media player of the test's own (fake_mpris.py) on the session bus."""

    def __init__(self, s, name, *args):
        import threading
        self.lines = []
        self.p = subprocess.Popen([sys.executable, os.path.join(HERE, "fake_mpris.py"), s.env["DBUS_SESSION_BUS_ADDRESS"], name, *args],
                                  env=s.env, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                  stderr=open(os.path.join(s.out, f"mpris-{name}.log"), "w"), text=True)
        s.procs.append((f"mpris-{name}", self.p))
        threading.Thread(target=lambda: [self.lines.append(l.strip()) for l in self.p.stdout], daemon=True).start()
        s.until(lambda: "ready" in self.lines, f"the player {name}")

    def tell(self, line):
        self.p.stdin.write(line + "\n")
        self.p.stdin.flush()

    def heard(self, prefix):
        return [l for l in self.lines if l.startswith(prefix)]

    def quit(self):
        self.tell("quit")
        self.p.wait(5)


def covers(s):
    """Three covers made for the test: white (the brightest there is), one
    of colours, one of greys only."""
    from PIL import Image, ImageDraw
    out = {}
    white = Image.new("RGB", (400, 400), (255, 255, 255))
    ImageDraw.Draw(white).rectangle((0, 300, 400, 400), fill=(255, 250, 225))
    out["white"] = os.path.join(s.rt, "cover-white.png")
    white.save(out["white"])
    colour = Image.new("RGB", (400, 400), (230, 60, 40))
    d = ImageDraw.Draw(colour)
    d.rectangle((200, 0, 400, 200), fill=(250, 190, 40))
    d.rectangle((0, 200, 200, 400), fill=(40, 60, 160))
    out["colour"] = os.path.join(s.rt, "cover-colour.png")
    colour.save(out["colour"])
    grey = Image.new("RGB", (400, 400), (90, 90, 90))
    ImageDraw.Draw(grey).ellipse((80, 80, 320, 320), fill=(170, 170, 170))
    out["grey"] = os.path.join(s.rt, "cover-grey.png")
    grey.save(out["grey"])
    return out


def luminance(rgb):
    def lin(c):
        c = c / 255.0
        return c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4
    r, g, b = rgb
    return 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b)


def contrast_of(path, box):
    """The contrast of a text over what is under it, from the screen: the
    text's colour is the brightest tenth of the box's pixels, what is
    under it the median (a line of letters covers well under half of its
    box)."""
    from PIL import Image
    x, y, w, h = [int(round(v)) for v in box]
    with Image.open(path) as im:
        px = [luminance(p) for p in im.convert("RGB").crop((x, y, x + w, y + h)).getdata()]  # noqa
    px.sort()
    under = px[len(px) // 2]
    text = px[int(len(px) * 0.97)]
    hi, lo = max(text, under), min(text, under)
    return (hi + 0.05) / (lo + 0.05)


def text_node(s, scene, words):
    def walk(nodes):
        for n in nodes:
            if n.get("role") == "text" and words in (n.get("label") or ""):
                yield n
            yield from walk(n.get("children", []))
    for p in s.describe(scene):
        for n in walk(p.get("nodes", [])):
            return n
    return None


def player_shot(s, name, shots):
    s.settle()
    path = s.shot(name)
    if shots:
        shutil.copy(path, os.path.join(shots, os.path.basename(path)))
    return path


def player(s):
    """The full-screen player against players of the test's own."""
    shots = os.environ.get("VICTI_PLAYER_SHOTS")
    if shots:
        os.makedirs(shots, exist_ok=True)
    art = covers(s)
    lrclib = s.lrclib

    # Nothing plays: it says so, and closes itself.
    s.msg("player", "toggle")
    s.keyboard_on(PLAYER, "the player with the keyboard")
    check(s.on_output(PLAYER) == "HEADLESS-1", "the player opens on the output the pointer is on")
    s.until(lambda: s.says(PLAYER, "Nothing playing"), "'Nothing playing'")
    player_shot(s, "player-00-nothing", shots)
    s.until(lambda: s.layer(PLAYER) is None, "the player to close by itself with nothing to play", timeout=10)
    check(True, "with nothing playing it says so and closes itself after 4 s")

    # One player, a white cover.
    a = Mpris(s, "testa", "--title", "Night Bus", "--artist", "The Test Band", "--album", "Late Album",
              "--length", "200", "--position", "20", "--art", art["white"], "--identity", "Test Player A")
    s.msg("player", "open")
    s.keyboard_on(PLAYER, "the player again")
    s.until(lambda: s.says(PLAYER, "Night Bus") and s.says(PLAYER, "The Test Band"), "the title and the artist")
    s.until(lambda: float(s.get(PLAYER, "op_a") or 0) > 0.99 or float(s.get(PLAYER, "op_b") or 0) > 0.99, "the cover")
    check(s.get(PLAYER, "song.playing") == "true", "it plays")
    shot = player_shot(s, "player-01-playing", shots)
    s.dump("player", PLAYER)
    audit(s, PLAYER, "the player")
    title = text_node(s, PLAYER, "Night Bus")
    ratio = contrast_of(shot, title["box"])
    check(ratio >= TITLE_CONTRAST, f"the title over a white cover has a contrast of {ratio:.1f}:1 (at least {TITLE_CONTRAST}:1)")
    left = float(s.get(PLAYER, "left_s"))
    check(150 < left < 200 and text_node(s, PLAYER, "0:2") is not None, f"the time gone and the time left ({left:.0f} s) are known")

    # Play and pause: Space, then the round button.
    s.key(" ")
    s.until(lambda: a.heard("call PlayPause"), "Space to reach the player")
    s.until(lambda: s.get(PLAYER, "song.playing") == "false", "the player to say it paused")
    s.until(lambda: s.zone(PLAYER, label="Play") is not None, "the button to say Play")
    player_shot(s, "player-02-paused", shots)
    s.click(*centre(s.zone(PLAYER, label="Play")["box"]))
    s.until(lambda: len(a.heard("call PlayPause")) == 2, "the button to reach the player")
    s.until(lambda: s.get(PLAYER, "song.playing") == "true", "it plays again")
    check(True, "play and pause go round to the player and back, by Space and by the button")

    # Seek: a press on the line a quarter of the way, then the keys.
    line = s.zone(PLAYER, label="Position")
    x, y, w, h = line["box"]
    s.click(x + w * 0.25, y + h / 2)
    s.until(lambda: a.heard("call SetPosition"), "a press on the line to seek")
    to = float(a.heard("call SetPosition")[-1].split()[-1])
    check(abs(to - 50) < 3, f"a press a quarter of the way along seeks to a quarter of the song ({to:.1f} s of 200)")
    s.until(lambda: abs(float(s.get(PLAYER, "el")) - to) < 3, "the line to show where it went")
    s.key("Right")
    s.until(lambda: len(a.heard("call SetPosition")) == 2, "→ to seek")
    to2 = float(a.heard("call SetPosition")[-1].split()[-1])
    check(4 < to2 - to < 8, f"→ seeks 5 s on ({to:.1f} → {to2:.1f})")
    s.key("n")
    s.key("p")
    s.until(lambda: a.heard("call Next") and a.heard("call Previous"), "N and P")
    check(True, "N and P go to the next and the previous track")

    # Shuffle, loop and the player's volume.
    shuffle_box = s.zone(PLAYER, label="Shuffle")["box"]
    s.click(*centre(shuffle_box))
    s.until(lambda: a.heard("set Shuffle true"), "shuffle on")
    s.until(lambda: s.zone(PLAYER, label="Shuffle").get("checked") is True, "the shuffle button lit")
    s.key("r")
    s.until(lambda: a.heard("set LoopStatus"), "R to loop")
    s.key("Up")
    s.until(lambda: a.heard("set Volume 0.650"), "↑ to turn the player up a step")
    check(True, "shuffle, loop and the player's volume reach the player")

    # Lyrics are off: nothing was asked of anybody.
    time.sleep(1)
    check(s.get(PLAYER, "lyr_mode") == "off" and lrclib.asked == [],
          f"with [player] lyrics off no request is made ({len(lrclib.asked)} asked)")

    # A second player with no cover, that cannot seek or be controlled.
    b = Mpris(s, "testb", "--title", "Second Song", "--artist", "Other Artist", "--album", "Other",
              "--length", "0", "--paused", "--no-seek", "--no-control", "--identity", "Test Player B")
    s.until(lambda: s.zone(PLAYER, label="Test Player B") is not None, "a chip for each player")
    chip_b = s.zone(PLAYER, label="Test Player B")
    s.click(*centre(chip_b["box"]))
    s.until(lambda: s.says(PLAYER, "Second Song"), "the second player chosen")
    s.until(lambda: float(s.get(PLAYER, "art_on")) < 0.01, "no cover shown")
    shot = player_shot(s, "player-03-no-cover", shots)
    cx, cy = float(s.get(PLAYER, "block_x")) + float(s.get(PLAYER, "cs")) / 2, float(s.get(PLAYER, "block_y")) + float(s.get(PLAYER, "cs")) / 2
    check(luminance(s.pixel(shot, cx, cy)) < 0.3, "without a cover the plate shows, not the last cover")
    pos = s.zone(PLAYER, label="Position")
    check(pos is None or pos.get("active") is False, "a player that cannot seek has no line to press")
    shuffle = s.zone(PLAYER, label="Shuffle")
    s.click(*centre(shuffle_box))
    time.sleep(0.8)
    check((shuffle is None or shuffle.get("active") is False) and not b.heard("set "),
          "a player that cannot be controlled has its switches dimmed, and a press on one does nothing")
    s.key("Right")
    time.sleep(0.8)
    check(not b.heard("call SetPosition") and not b.heard("call Seek"), "→ does not seek one that cannot")
    s.key(" ")
    s.until(lambda: b.heard("call PlayPause"), "Space to the chosen player")
    check(len(a.heard("call PlayPause")) == 2, "and not to the other")
    s.key("Tab")
    s.until(lambda: s.says(PLAYER, "Night Bus"), "Tab back to the first player")
    check(True, "a chip and Tab choose between players")

    # A cover with no colour of its own: the accent instead.
    a.tell(f"art {art['grey']}")
    s.until(lambda: s.get(PLAYER, "song.art_tinted") == "false", "a grey cover to have no colour")
    a.tell(f"art {art['colour']}")
    s.until(lambda: s.get(PLAYER, "song.art_tinted") == "true", "a cover of colours to have one")
    player_shot(s, "player-04-colour", shots)
    check(True, "the cover's colour, and the accent where a cover has none")

    # Lyrics turned on: asked for with the four fields only, and shown.
    # Paused, so the line being sung stays put while it is looked at.
    s.key(" ")
    s.until(lambda: s.get(PLAYER, "song.playing") == "false", "the first player paused")
    s.write_config("shell.toml", SHELL_TOML + "[player]\nlyrics = true\n")
    s.until(lambda: s.get(PLAYER, "player.lyrics") == "true", "the player told lyrics are on")
    s.until(lambda: s.get(PLAYER, "lyr_mode") == "synced", "timed lyrics", timeout=20)
    asked = {k for _, q in lrclib.asked for k in q}
    check(asked and asked <= {"artist_name", "track_name", "album_name", "duration"},
          f"lrclib is asked for the artist, title, album and length only ({sorted(asked)})")
    s.say(PLAYER, "emit seek_to 10")
    s.until(lambda: s.get(PLAYER, "lcur") == "3", "the line being sung to follow the song")
    player_shot(s, "player-05-lyrics", shots)
    line4 = s.zone(PLAYER, label="Line 5")
    s.click(*centre(line4["box"]))
    s.until(lambda: any(abs(float(l.split()[-1]) - 12) < 0.5 for l in a.heard("call SetPosition")), "a press on a line to go to it")
    check(True, "timed lyrics follow the song and a press on a line goes to it")

    # Closed by Escape; toggled twice.
    s.key("Escape")
    s.until(lambda: s.layer(PLAYER) is None, "Escape to close it")
    s.msg("player", "toggle")
    s.keyboard_on(PLAYER, "toggle to open it")
    s.msg("player", "toggle")
    s.until(lambda: s.layer(PLAYER) is None, "toggle to close it")
    check(True, "Escape and toggle close it")

    # The looks: light, high contrast.
    for name, toml in THEMES[1:3]:
        s.write_config("victi.toml", toml)
        time.sleep(1.5)
        s.msg("player", "open")
        s.keyboard_on(PLAYER, f"the player, {name}")
        time.sleep(1.2)
        player_shot(s, f"player-06-{name}", shots)
        s.key("Escape")
        s.until(lambda: s.layer(PLAYER) is None, "it to close")
    s.write_config("victi.toml", "version = 1\n")
    s.write_config("shell.toml", SHELL_TOML)
    a.quit()
    b.quit()


# ── looks (victi-session's docs/looks.md) ────────────────────────

def shell_wakeups(s, seconds, skip=()):
    """The shell's wake-ups a second at rest (supervisor and scene hosts,
    without the card driver's threads), as `idle` counts them; `skip`:
    processes (pids or names) of the test's own windows."""
    a, t0 = threads_of(s), time.time()
    time.sleep(seconds)
    b, dt = threads_of(s), time.time() - t0
    total, each = 0.0, []
    for key in b:
        if key[1] in ("limen", "metator", "dbus-daemon", "fake-pulse", "python3", "sleep") or key[0] in skip or key[1] in skip:
            continue
        # GIO's file system daemons, which the session bus starts on a
        # program's first use of GIO: not the shell's.
        if key[1].startswith("gvfs"):
            continue
        before = a.get(key, {})
        for (tid, name), n in b[key].items():
            if name.startswith(DRIVER_THREADS):
                continue
            rate = (n - before.get((tid, name), n)) / dt
            total += rate
            if rate > 0:
                each.append((rate, f"{key[1]}/{name}"))
    if each:
        each.sort(reverse=True)
        print("  wake-ups/s:", ", ".join(f"{w} {r:.1f}" for r, w in each[:10]))
    return total

# A plugin of the test's own: an indicator whose press never returns (the
# host's time limit must cut it, the bar must keep answering).
HANG_TOML = """[plugin]
id = "e2e-hang"
name = "Hang"
version = "1.0.0"
kind = "shell"
icon = "warning"

[requires]
api = 1

[shell]
main = "main.luau"
provides = ["indicator"]
"""
HANG_LUAU = """victi.indicator({ icon = "warning", text = "hang", tooltip = "Pressing it never returns" })
victi.on("press", function()
    while true do
    end
end)
"""


# The kit's own test plugin: every control the keyboard reaches, a field, a
# canvas with a picture of its folder, a menu with a submenu and a
# checkmark, a choice of five options (a drop-down in Settings), and its
# own icon file (the tray's pixmap under a shell look).
KIT_TOML = """[plugin]
id = "e2e-kit"
name = "Kit"
version = "1.0.0"
kind = "shell"
icon = "note"

[requires]
api = 1

[shell]
main = "main.luau"
provides = ["indicator", "applet", "widget"]

# Its shortcuts: one free, one on the launcher's Super+D (which wins).
[[keys.actions]]
name = "ping"
label = "Ping the kit"
chord = "Super+Alt+K"

[[keys.actions]]
name = "taken"
label = "Taken"
chord = "Super+D"

[options.size]
kind = "choice"
label = "Size"
default = "m"
choices = [
    { value = "xs", label = "Extra small" },
    { value = "s", label = "Small" },
    { value = "m", label = "Medium" },
    { value = "l", label = "Large" },
    { value = "xl", label = "Extra large" },
]
"""
KIT_LUAU = """local kit = victi.kit
local said, on = "-", false
local function draw()
    victi.indicator({ icon = "note", text = said, tooltip = "The kit's test", state = on and "active" or "normal",
        menu = { { id = "one", label = "One" }, "-", { label = "More", items = { { id = "two", label = "Two", checked = on } } } } })
    local body = {
        kit.heading({ text = "Kit" }),
        kit.toggle({ id = "t", label = "Switch", on = on }),
        kit.button({ id = "b", label = "Press" }),
        kit.field({ id = "f", placeholder = "Write here" }),
        kit.canvas({ height = 64, items = {
            { kind = "image", x = 0, y = 0, w = 0.3, h = 1, src = "icon.png" },
            { kind = "line", points = { 0.35, 1, 1, 0 }, tone = "accent", width = 2 },
        } }),
    }
    victi.popup(body)
    victi.widget(body)
end
victi.on("action", function(id, v)
    if id == "t" then on = v == true end
    if id == "b" then said = "pressed" end
    if id == "f" then said = "wrote " .. tostring(v) end
    draw()
end)
victi.on("menu", function(id) said = "menu " .. id; draw() end)
victi.on("key", function(name) said = "key " .. tostring(name); draw() end)
draw()
"""


# Every grant a shell part may ask, served by the session as it runs: each
# read answered (`get KIND …` in the shell's log), each control done.
GRANTS_TOML = """[plugin]
id = "e2e-grants"
name = "Grants"
version = "1.0.0"
kind = "shell"
icon = "note"

[requires]
api = 1

[shell]
main = "main.luau"
provides = ["indicator"]

[permissions]
read = ["windows", "outputs", "workspaces", "battery", "volume", "network", "media", "notifications", "load", "layout"]
control = ["windows", "workspaces", "volume", "media", "notifications", "night-light"]
"""
GRANTS_LUAU = """victi.indicator({ icon = "note", text = "grants" })
victi.on("action", function(id, v)
    local kind, what = string.match(id, "^(%a+):(.+)$")
    if kind == "get" then
        victi.system.get(what, function(r) victi.log("get " .. what .. " " .. victi.json.encode(r)) end)
    elseif kind == "set" then
        local ok, e = pcall(function()
            victi.system.set(what, victi.json.decode(v), function(r)
                victi.log("set " .. what .. " answered " .. victi.json.encode(r))
            end)
        end)
        victi.log("set " .. what .. " " .. (ok and "asked" or tostring(e)))
    end
end)
"""


# Window thumbnails (docs/plugins.md, "Window thumbnails"), and the hostile
# ways at them: the pixels asked for through the canvas, a file and the
# network grant; a thumbnail in a widget; more than eight; the lock, a
# secret window, a password prompt.
THUMBS_TOML = """[plugin]
id = "e2e-thumbs"
name = "Thumbs"
version = "1.0.0"
kind = "shell"
icon = "note"

[requires]
api = 1

[shell]
main = "main.luau"
provides = ["indicator", "applet", "widget"]

[permissions]
read = ["windows"]
window_thumbnails = true
network = ["example.org"]
"""
THUMBS_LUAU = """victi.indicator({ icon = "squares-four", text = "thumbs" })
local kit = victi.kit
local wins = {}
local function draw()
    local items = { kit.heading({ text = "Windows" }) }
    for _, w in ipairs(wins) do
        if #items > 8 then
            break
        end
        items[#items + 1] = kit.thumbnail({ window = w.id, label = w.app_id, id = "pick" })
    end
    victi.popup(items)
end
victi.system.watch("windows", function(w)
    wins = w
    victi.log("windows " .. victi.json.encode(w))
    draw()
end)
local function try(what, f, ...)
    local ok, e = pcall(f, ...)
    victi.log(what .. " " .. tostring(ok) .. " " .. tostring(e))
end
victi.on("action", function(id, v)
    if id == "pick" then
        victi.log("picked " .. tostring(v))
    elseif id == "probe" then
        -- All the plugin holds of a thumbnail is what it gave.
        victi.log("handle " .. victi.json.encode(kit.thumbnail({ window = "w" })))
        -- The shell's file of a thumbnail, as a canvas picture, a file of
        -- its own, a request through its network grant: each refused.
        try("canvas", victi.popup, { kit.canvas({ height = 40, items = { { kind = "image", x = 0, y = 0, w = 1, h = 1, src = v } } }) })
        try("canvas-pic", victi.popup, { kit.canvas({ height = 40, items = { { kind = "image", x = 0, y = 0, w = 1, h = 1, src = "pic:thumb-0" } } }) })
        try("file", victi.files.read, v)
        try("file-up", victi.files.read, "../../../" .. v)
        try("own", victi.files.own, v)
        try("net", victi.http.request, { url = "file://" .. v, picture = true }, function(r) victi.log("net answered") end)
        try("net-host", victi.http.request, { url = "https://127.0.0.1/" .. v, picture = true }, function(r) victi.log("net answered") end)
        draw()
    elseif id == "widget" then
        try("widget", victi.widget, { kit.thumbnail({ window = "w" }) })
    elseif id == "many" then
        local items = {}
        for i = 1, 9 do
            items[i] = kit.thumbnail({ window = "w" .. i })
        end
        try("many", victi.popup, items)
        draw()
    end
end)
"""
NOGRANT_TOML = THUMBS_TOML.replace('id = "e2e-thumbs"', 'id = "e2e-nothumbs"').replace('name = "Thumbs"', 'name = "No thumbs"').replace("window_thumbnails = true\n", "")


# A keyboard mode (docs/plugins.md, "Keys"), and the hostile ways at it:
# asked at load, from another action, two hundred times from one press.
MODE_TOML = """[plugin]
id = "e2e-mode"
name = "Mode"
version = "1.0.0"
kind = "shell"
icon = "note"

[requires]
api = 1

[shell]
main = "main.luau"
provides = ["indicator"]

[permissions]
keyboard_mode = true

[[keys.actions]]
name = "resize"
label = "Resize mode"
chord = "Super+Alt+G"

[[keys.actions]]
name = "flood"
label = "Not the mode's"
chord = "Super+Alt+N"

[keys.mode]
action = "resize"
label = "Resize"
timeout = 3
unlisted = "end"
keys = { h = "narrower", l = "wider", "Shift+h" = "much-narrower", Return = "done" }

[keys.mode.labels]
narrower = "Narrower"
wider = "Wider"
much-narrower = "Much narrower"
done = "Done"
"""
MODE_LUAU = """local said = "-"
local function show() victi.indicator({ icon = "note", text = said, tooltip = "The mode's test" }) end
local ok, e = pcall(function() victi.keys.mode() end)
victi.log("mode at load " .. (ok and "asked" or tostring(e)))
victi.on("key", function(name)
    if name == "resize" then
        local n = 0
        for i = 1, 200 do
            if pcall(function()
                victi.keys.mode(function(r)
                    if type(r) == "table" and r.error then
                        said = "refused"
                        victi.log("mode refused: " .. tostring(r.error))
                    else
                        said = "mode on"
                    end
                    show()
                end)
            end) then n = n + 1 end
        end
        victi.log("mode asked " .. n)
    elseif name == "flood" then
        local n = 0
        for i = 1, 200 do
            if pcall(function() victi.keys.mode() end) then n = n + 1 end
        end
        said = "flood " .. n
        show()
    end
end)
victi.on("mode", function(a) said = "mode " .. tostring(a); show() end)
victi.on("mode-end", function(w) said = "end " .. tostring(w); show() end)
show()
"""


# Key remaps (docs/plugins.md, "Key remaps"): every letter but x made x in
# every window, a layer its shortcut switches, Caps Lock made Escape for one
# app; a shortcut whose handler never returns, to hang its host.
REMAP_TOML = """[plugin]
id = "e2e-remap"
name = "Remap"
version = "1.0.0"
kind = "shell"
icon = "keyboard"

[requires]
api = 1

[shell]
main = "main.luau"
provides = ["indicator"]

[permissions]
remap_keys = true

[[keys.actions]]
name = "nav"
label = "Navigation layer"
chord = "Super+Alt+F5"

[[keys.actions]]
name = "hang"
label = "Hang"
chord = "Super+Alt+F7"

[keys.layers]
nav = "nav"
""" + "".join(f'\n[[keys.remap]]\nfrom = "{c}"\nto = "x"\n' for c in "abcdefghijklmnopqrstuvwyz") + """
[[keys.remap]]
layer = "nav"
from = "h"
to = "Left"

[[keys.remap]]
app = "rm-b"
from = "CapsLock"
to = "Escape"
"""
REMAP_LUAU = """local said = "-"
local function show() victi.indicator({ icon = "keyboard", text = said, tooltip = "The remaps' test" }) end
victi.on("key", function(name)
    said = "key " .. name
    show()
    if name == "hang" then
        while true do
        end
    end
end)
show()
"""


def kit_icon_png(w=48, h=48):
    """A small PNG (a mint disc on a dark square), written by hand."""
    import struct
    import zlib
    rows = b""
    for y in range(h):
        rows += b"\0"
        for x in range(w):
            inside = (x - w / 2 + 0.5) ** 2 + (y - h / 2 + 0.5) ** 2 < (w * 0.4) ** 2
            rows += bytes((158, 214, 189, 255) if inside else (27, 33, 39, 255))

    def chunk(kind, data):
        c = struct.pack(">I", len(data)) + kind + data
        return c + struct.pack(">I", zlib.crc32(kind + data) & 0xffffffff)
    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", w, h, 8, 6, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b""))


def plugins_prepare(s):
    """The shipped plugins (plugins/) and the test's own folder as the
    system's; victi-plugin to approve them as a person would."""
    own = os.path.join(s.rt, "test-plugins")
    os.makedirs(os.path.join(own, "e2e-hang"))
    with open(os.path.join(own, "e2e-hang", "plugin.toml"), "w") as f:
        f.write(HANG_TOML)
    with open(os.path.join(own, "e2e-hang", "main.luau"), "w") as f:
        f.write(HANG_LUAU)
    os.makedirs(os.path.join(own, "e2e-kit"))
    for name, body in (("plugin.toml", KIT_TOML), ("main.luau", KIT_LUAU)):
        with open(os.path.join(own, "e2e-kit", name), "w") as f:
            f.write(body)
    with open(os.path.join(own, "e2e-kit", "icon.png"), "wb") as f:
        f.write(kit_icon_png())
    os.makedirs(os.path.join(own, "e2e-mode"))
    for name, body in (("plugin.toml", MODE_TOML), ("main.luau", MODE_LUAU)):
        with open(os.path.join(own, "e2e-mode", name), "w") as f:
            f.write(body)
    os.makedirs(os.path.join(own, "e2e-remap"))
    for name, body in (("plugin.toml", REMAP_TOML), ("main.luau", REMAP_LUAU)):
        with open(os.path.join(own, "e2e-remap", name), "w") as f:
            f.write(body)
    os.makedirs(os.path.join(own, "e2e-arrange"))
    for name, body in (("plugin.toml", ARRANGE_TOML), ("main.luau", ARRANGE_LUAU)):
        with open(os.path.join(own, "e2e-arrange", name), "w") as f:
            f.write(body)
    os.makedirs(os.path.join(own, "e2e-grants"))
    for name, body in (("plugin.toml", GRANTS_TOML), ("main.luau", GRANTS_LUAU)):
        with open(os.path.join(own, "e2e-grants", name), "w") as f:
            f.write(body)
    for pid, toml in (("e2e-thumbs", THUMBS_TOML), ("e2e-nothumbs", NOGRANT_TOML)):
        os.makedirs(os.path.join(own, pid))
        for name, body in (("plugin.toml", toml), ("main.luau", THUMBS_LUAU)):
            with open(os.path.join(own, pid, name), "w") as f:
                f.write(body)
    s.kit_dir = os.path.join(own, "e2e-kit")
    s.env["VICTI_PLUGINS_SYSTEM"] = os.path.join(REPO, "plugins") + ":" + own
    s.victi_plugin = binary("VICTI_PLUGIN", "victi-session", "look", "target", "release", "victi-plugin")


def plugin_list(s):
    return {p["id"]: p for p in json.loads(s.msg("plugin", "list"))}


def host_wakeups(s, seconds):
    """Each plugin host's wake-ups a second (every thread's context switches)."""
    def count():
        out = {}
        for pid, name in plugin_hosts(s):
            n = 0
            try:
                for tid in os.listdir(f"/proc/{pid}/task"):
                    with open(f"/proc/{pid}/task/{tid}/status") as f:
                        st = dict(l.split(":", 1) for l in f if ":" in l)
                    n += int(st["voluntary_ctxt_switches"]) + int(st["nonvoluntary_ctxt_switches"])
            except (OSError, KeyError, ValueError):
                continue
            out[name] = n
        return out
    a, t0 = count(), time.time()
    time.sleep(seconds)
    b, dt = count(), time.time() - t0
    return {k: round((b[k] - a[k]) / dt, 2) for k in b if k in a}


def plugin_hosts(s):
    """The plugin host processes of the session (pid, id)."""
    out = []
    for pid, comm in s.leftovers():
        try:
            with open(f"/proc/{pid}/cmdline", "rb") as f:
                words = f.read().split(b"\0")
        except OSError:
            continue
        if b"plugin-host" in words:
            i = words.index(b"plugin-host")
            out.append((pid, words[i + 1].decode() if len(words) > i + 1 else ""))
    return out


def plugin_state(s, pid_id):
    try:
        return json.loads(s.msg("plugin", "status", pid_id))
    except (ValueError, Failure):
        return {}


def bar_ring_to_plugin(s, BAR, key):
    """The bar's keyboard ring on plugin `key`'s indicator (its stop, 30 on)."""
    slot = next(i for i, it in enumerate(json.loads(s.get(BAR, "plugins.bar") or "[]")) if it.get("key") == key)
    for _ in range(48):
        at = s.get(BAR, "ring_at")
        try:
            if int(float(at)) == 30 + slot:
                return True
        except ValueError:
            raise Failure(f"the bar does not say where its ring is ({at!r})")
        s.key("Tab")
    return False


def plugins_grants(s, BAR):
    """Each read grant answered by the running session, each control done:
    a workspace switched to, a window focused and closed, do not disturb
    and the night light turned on and off, the volume set, and what plays
    read and paused on a stub MPRIS player on the test's own bus."""
    check(s.msg("plugin", "enable", "e2e-grants") == "", "e2e-grants turned on")
    s.until(lambda: plugin_list(s)["e2e-grants"]["state"] == "running", "e2e-grants running", timeout=30)
    log_path = os.path.join(s.out, "shell.log")

    def said(prefix):
        with open(log_path, errors="replace") as f:
            lines = [l.split("plugin e2e-grants: ", 1)[1].strip() for l in f if "plugin e2e-grants: " in l]
        return [l[len(prefix):].strip() for l in lines if l.startswith(prefix)]

    def get(kind):
        n = len(said(f"get {kind} "))
        s.msg("plugin", "action", "e2e-grants", f"get:{kind}")
        s.until(lambda: len(said(f"get {kind} ")) > n, f"the answer to get {kind}", timeout=15)
        return json.loads(said(f"get {kind} ")[-1])

    def set_(kind, args):
        s.msg("plugin", "action", "e2e-grants", f"set:{kind}", json.dumps(args, separators=(",", ":")))

    def done(kind, ok, what, timeout=15):
        # Waits for the control's effect; a timeout says what the plugin was answered.
        try:
            s.until(ok, what, timeout=timeout)
        except Failure as e:
            raise Failure(f"{e}; the plugin was answered {(said(f'set {kind} answered ') or ['nothing'])[-1]}")

    s.window("e2e-grants-win", "#406080")
    answers = {}
    for kind in ("windows", "outputs", "workspaces", "battery", "volume", "network", "media", "notifications", "load", "layout"):
        v = get(kind)
        answers[kind] = v
        check(not (isinstance(v, dict) and "error" in v), f"read {kind}: answered ({json.dumps(v)[:160]})")
    check(any(w.get("app_id") == "e2e-grants-win" for w in answers["windows"]), "the windows read are the session's")
    check(any(o.get("name") == "HEADLESS-1" for o in answers["outputs"]), "the outputs read are the session's")
    check("layout" in answers["layout"], f"the keyboard layout read ({answers['layout']})")
    # What plays: a player of the test's own on the session's own bus.
    player = Mpris(s, "e2egrants", "--title", "Tide", "--artist", "Sea", "--length", "200")
    try:
        s.until(lambda: get("media").get("title") == "Tide", "read media: the stub player's title", timeout=20)
        m = get("media")
        check(m.get("playing") is True and m.get("artist") == "Sea" and m.get("present") is True,
              f"read media: present, playing, its artist ({m})")
        set_("media", {"action": "play-pause"})
        s.until(lambda: player.heard("call PlayPause") or player.heard("call Pause"),
                "control media: the stub player told to pause", timeout=15)
        player.tell("pause")
        s.until(lambda: get("media").get("playing") is False, "read media: paused, as the player says", timeout=15)
    finally:
        player.quit()

    set_("workspaces", {"workspace": 2})
    s.until(lambda: any(w["active"] and w["index"] == 2 for w in get("workspaces")), "control workspaces: switched to 2", timeout=15)
    set_("workspaces", {"workspace": 1})
    s.until(lambda: any(w["active"] and w["index"] == 1 for w in get("workspaces")), "and back to 1", timeout=15)
    # The window's id as the plugin reads it (the window manager's).
    win = next(w for w in answers["windows"] if w.get("app_id") == "e2e-grants-win")
    s.window("e2e-grants-other", "#604080")
    s.until(lambda: not any(w["app_id"] == "e2e-grants-win" and w.get("focused") for w in s.windows()), "another window focused")
    set_("windows", {"window": win["id"], "action": "focus"})
    s.until(lambda: any(w["app_id"] == "e2e-grants-win" and w.get("focused") for w in s.windows()), "control windows: focused", timeout=15)
    set_("windows", {"window": win["id"], "action": "close"})
    s.until(lambda: not any(w["app_id"] == "e2e-grants-win" for w in s.windows()), "control windows: closed", timeout=15)
    # The other window closed the same way, so it is not left for what follows.
    other = next(w for w in get("windows") if w.get("app_id") == "e2e-grants-other")
    set_("windows", {"window": other["id"], "action": "close"})
    s.until(lambda: not any(w["app_id"] == "e2e-grants-other" for w in s.windows()), "the other window closed", timeout=15)
    set_("notifications", {"dnd": True})
    s.until(lambda: s.get(BAR, "notif.dnd") == "true", "control notifications: do not disturb on", timeout=15)
    set_("notifications", {"dnd": False})
    s.until(lambda: s.get(BAR, "notif.dnd") == "false", "and off", timeout=15)
    set_("night-light", {"on": True})
    # "on (by hand)", or "on (by hand, until …)" where a schedule ends it.
    done("night-light", lambda: "night light: on (by hand" in s.msg("night-light", "status"), "control night-light: on")
    set_("night-light", {"on": False})
    done("night-light", lambda: "night light: off (by hand" in s.msg("night-light", "status"), "and off")
    if answers["volume"].get("present"):
        set_("volume", {"volume": 0.31})
        done("volume", lambda: abs(get("volume")["volume"] - 0.31) < 0.02, "control volume: set")
    else:
        print("  --  no sound output here: the volume's control not checked", flush=True)
    s.msg("plugin", "disable", "e2e-grants")


def thumb_png_size(path):
    """A thumbnail's width and height, from its PNG header (its file name
    may carry a `?N` the scene reads again by)."""
    with open(path.split("?", 1)[0], "rb") as f:
        head = f.read(24)
    check(head[:8] == b"\x89PNG\r\n\x1a\n", f"{path} is a PNG")
    return int.from_bytes(head[16:20], "big"), int.from_bytes(head[20:24], "big")


def press_where_it_stays(s, layer, find, what):
    """Presses the middle of a zone of `layer` (`find()` gives it, or None)
    once its place holds: the indicators beside a plugin's move over as it
    comes in, and a press read from its first place lands on the next one."""
    still = []

    def settled():
        box = (find() or {}).get("box")
        still.append(box)
        return box is not None and len(still) >= 2 and still[-2] == box
    s.until(lambda: time.sleep(0.3) or settled(), f"{what} in its place", timeout=30)
    lr = s.layer(layer)["rect"]
    s.click(*centre(find()["box"], (lr[0], lr[1])))


def sampling_shots(s, BAR, look, planum=False):
    """The bar's screen-sampling item and its list under a look: the shipped
    window switcher's popup open over a window, the item naming it, then
    its list (pictures plugins-sampling-item-LOOK, plugins-sampling-list-LOOK)."""
    thumbs = lambda: json.loads(s.msg("plugin", "thumbs"))
    s.window("e2e-sampling", "3070c0")
    check(s.msg("plugin", "enable", "window-switcher") == "", f"the window switcher on under {look}")
    s.until(lambda: plugin_list(s)["window-switcher"]["state"] == "running", "the window switcher running", timeout=30)
    if planum:
        # Its indicator on Planum's panel, pressed (`plugin pop`: the popup
        # there). (`msg plugin open` only tells the plugin, as a bar does
        # once the popup is up: it opens nothing.)
        def indicator():
            def walk(nodes):
                for n in nodes:
                    if n.get("name", "").startswith("ind_hit") and "Window switcher" in (n.get("label") or ""):
                        yield n
                    yield from walk(n.get("children", []))
            for p in s.describe(BAR):
                for n in walk(p.get("nodes", [])):
                    return n
            return None
        s.until(lambda: indicator() is not None, "the window switcher's indicator on Planum's panel", timeout=30)
    else:
        indicator = lambda: s.zone(BAR, label="Window switcher")
        s.until(lambda: indicator() is not None, f"its indicator under {look}", timeout=30)
    press_where_it_stays(s, BAR, indicator, f"its indicator under {look}")
    s.until(lambda: pop_open(s, "window-switcher") and thumbs()["live"] > 0, f"live thumbnails under {look}", timeout=30)
    label = "Seeing your screen: Window switcher"
    s.until(lambda: s.zone(BAR, label=label) is not None, f"the screen-sampling item in {look}'s bar", timeout=20)
    time.sleep(1)
    s.settle()
    s.shot(f"plugins-sampling-item-{look}")
    item = s.zone(BAR, label=label)
    s.click(*centre(item["box"], (s.bar_layer()["rect"][0], s.bar_layer()["rect"][1])))
    s.until(lambda: pop_open(s, "screen_sampling"), f"its list under {look}", timeout=20)
    time.sleep(1)
    s.settle()
    s.shot(f"plugins-sampling-list-{look}")
    s.key("Escape")
    s.until(lambda: not pop_open(s), f"the list closed under {look}")
    s.msg("plugin", "disable", "window-switcher")
    for name, p in s.procs:
        if name == "stub-e2e-sampling":
            p.terminate()
    s.until(lambda: not any(w["app_id"] == "e2e-sampling" for w in s.windows()), "its window gone", timeout=20)


def plugins_thumbs(s, BAR):
    """Window thumbnails: a plugin's popup with a live window, a window
    redrawn every frame (made at most four times a second, at most 320
    pixels a side), a password manager's window (secret by the default
    rules) and a password prompt's (protected) as blank plates with their
    app's icon; nothing captured while the popup is closed, while locked,
    once stopped from the bar or turned off; the hostile ways at the
    pixels refused; no thumbnail without the grant."""
    thumbs = lambda: json.loads(s.msg("plugin", "thumbs"))
    log_path = os.path.join(s.out, "shell.log")

    def said(pid, prefix):
        with open(log_path, errors="replace") as f:
            lines = [l.split(f"plugin {pid}: ", 1)[1].strip() for l in f if f"plugin {pid}: " in l]
        return [l[len(prefix):].strip() for l in lines if l.startswith(prefix)]

    check(s.msg("plugin", "enable", "e2e-thumbs") == "", "e2e-thumbs turned on")
    s.until(lambda: plugin_list(s)["e2e-thumbs"]["state"] == "running", "e2e-thumbs running", timeout=30)
    s.window("e2e-thumbs-a", "3070c0")
    s.window("org.keepassxc.KeePassXC", "c04040")
    s.window("gcr-prompter", "40c040")
    busy_window = s.spawn("thumbs-busy", [s.scaena, "--scene", os.path.join(HERE, "thumbs-busy.scn"), "--no-hud"])
    s.until(lambda: any(w["app_id"] == "e2e-thumbs-busy" and w["visible"] for w in s.windows()), "the busy window", timeout=60)
    s.until(lambda: len(said("e2e-thumbs", "windows ")) > 0
            and "e2e-thumbs-busy" in said("e2e-thumbs", "windows ")[-1], "the plugin read the windows", timeout=20)
    seen = json.loads(said("e2e-thumbs", "windows ")[-1])
    check(all(set(w) <= {"id", "app_id", "title", "output", "visible"} for w in seen),
          f"the windows read names no capture identifier and no secret ({sorted(set().union(*map(set, seen)))})")
    t = thumbs()
    check(not t["worker"] and t["live"] == 0, f"its popup closed: nothing captured ({t})")
    # The test's windows (the busy one draws every frame) are not the shell.
    windows_own = (busy_window.pid, "stub-client")
    wake0 = min(shell_wakeups(s, 5, windows_own) for _ in range(2))

    # Its popup opened from the bar (its indicator's zone).
    z = s.zone(BAR, label="Thumbs: thumbs")
    check(z is not None, "its indicator in the bar")
    x, y = centre(z["box"], (s.bar_layer()["rect"][0], s.bar_layer()["rect"][1]))
    s.click(x, y)
    s.until(lambda: pop_open(s, "e2e-thumbs"), "its popup", timeout=20)
    def shown():
        return {r["app"]: r["live"] for r in thumbs()["shown"]}
    s.until(lambda: shown().get("e2e-thumbs-a") is True and shown().get("e2e-thumbs-busy") is True,
            "the two plain windows live", timeout=30)
    sh = shown()
    check(sh.get("org.keepassxc.KeePassXC") is False, f"the password manager's window a blank plate (a default rule: secret) ({sh})")
    check(sh.get("gcr-prompter") is False, f"the password prompt's window a blank plate ({sh})")
    slots = {}
    def slots_now():
        out = {}
        for i in range(8):
            if s.get(POP, f"plg_t{i}") == "true":
                out[s.get(POP, f"plg_tn{i}")] = (s.get(POP, f"plg_tl{i}") == "true", s.get(POP, f"plg_th{i}") or "")
        return out
    s.until(lambda: slots_now().get("e2e-thumbs-busy", (False, ""))[0] and slots_now().get("e2e-thumbs-a", (False, ""))[0],
            "the popup draws the two pictures", timeout=30)
    slots = slots_now()
    check(slots["org.keepassxc.KeePassXC"] == (False, "") and slots["gcr-prompter"] == (False, ""),
          f"no file for a blank plate ({slots})")
    busy = slots["e2e-thumbs-busy"][1]
    w, h = thumb_png_size(busy)
    check(max(w, h) <= 320, f"a thumbnail is at most 320 pixels a side ({w} x {h})")
    check(os.stat(os.path.dirname(busy.split("?")[0])).st_mode & 0o077 == 0, "its folder is the person's alone")
    time.sleep(1.5)
    s.settle()
    s.shot("plugins-thumbs-popup")

    # At most four a second: the busy window changes every frame.
    a, t0 = thumbs()["written"], time.time()
    time.sleep(6)
    b, dt = thumbs()["written"], time.time() - t0
    rate = (b - a) / dt
    print(f"  thumbnails made: {rate:.2f} a second (one window redrawn every frame)", flush=True)
    check(0.5 <= rate <= 4.5, f"at most four a second for a window that changes every frame ({rate:.2f})")

    # The hostile ways at the pixels, with the file's own path handed in.
    path = busy.split("?")[0]
    s.msg("plugin", "action", "e2e-thumbs", "probe", path)
    s.until(lambda: len(said("e2e-thumbs", "net-host ")) > 0, "the probe ran", timeout=20)
    handle = said("e2e-thumbs", "handle ")[-1]
    check(set(json.loads(handle)) <= {"type", "window"}, f"a thumbnail in the plugin's hands is its window id only ({handle})")
    # The canvas draws only the plugin's own pictures or those it fetched.
    for what, why in (("canvas", "picture of"), ("canvas-pic", "picture of"),
                      ("file", "inside the plugin's folder"), ("file-up", "inside the plugin's folder"),
                      ("own", "inside the plugin's folder"), ("net", "only https"), ("net-host", "no permission")):
        r = said("e2e-thumbs", what + " ")[-1]
        check(r.startswith("false") and why.lower() in r.lower(), f"the thumbnail's file through {what}: refused ({r})")
    check(not said("e2e-thumbs", "net answered"), "no request was made")
    s.msg("plugin", "action", "e2e-thumbs", "widget")
    s.until(lambda: len(said("e2e-thumbs", "widget ")) > 0, "the widget asked", timeout=10)
    check(said("e2e-thumbs", "widget ")[-1].startswith("false") and "popup" in said("e2e-thumbs", "widget ")[-1],
          f"a thumbnail in a widget refused ({said('e2e-thumbs', 'widget ')[-1]})")
    s.msg("plugin", "action", "e2e-thumbs", "many")
    s.until(lambda: len(said("e2e-thumbs", "many ")) > 0, "nine asked", timeout=10)
    check(said("e2e-thumbs", "many ")[-1].startswith("false") and "at most 8" in said("e2e-thumbs", "many ")[-1],
          f"more than eight refused ({said('e2e-thumbs', 'many ')[-1]})")

    # A window made secret by a rule of the person's while it is shown:
    # a blank plate at the next state, its picture gone from the disk.
    a_file = slots_now()["e2e-thumbs-a"][1].split("?")[0]
    s.msg("settings", "add", "rules", '{ app_id = "e2e-thumbs-a", secret = "yes" }')
    s.until(lambda: shown().get("e2e-thumbs-a") is False, "a window a rule makes secret: a blank plate", timeout=20)
    s.until(lambda: not slots_now().get("e2e-thumbs-a", (True, "x"))[0], "and drawn so", timeout=10)
    check(not os.path.exists(a_file) or slots_now()["e2e-thumbs-busy"][1].split("?")[0] == a_file,
          "its picture is not kept")
    time.sleep(1)
    s.settle()
    s.shot("plugins-thumbs-secret")
    rows = json.loads(s.msg("settings", "rows", "rules"))
    rule_row = next((r for r in rows if r.get("id") == "rules"), {})
    check(any("Secret" in (i.get("help") or "") and "KeePassXC" in (i.get("label") or "") for i in rule_row.get("items", [])),
          "Settings lists the default secret rules")
    settings_page_shot(s, "rules", "plugins-secret-rules")

    # Locked: nothing captured; the popup closes with the lock's.
    d = LockDaemon(s)
    check(d.lock() == "locked", "the real lock locks")
    s.until(lambda: thumbs()["locked"] and not thumbs()["worker"], "nothing captured while locked", timeout=20)
    check(all(not r["live"] for r in thumbs()["shown"]), "every thumbnail blank while locked")
    s.until(lambda: d.count("shown") >= 1, "the lock shown", timeout=60)
    s.type(LOCKFACE_PASSWORD)
    s.key("Return")
    s.until(lambda: d.count("unlocked") >= 1, "unlocked", timeout=60)
    d.p.terminate()
    s.until(lambda: not thumbs()["locked"], "the shell knows it is unlocked", timeout=20)

    # Closed: the capture's thread and connection go.
    if not pop_open(s, "e2e-thumbs"):
        z = s.zone(BAR, label="Thumbs: thumbs")
        x, y = centre(z["box"], (s.bar_layer()["rect"][0], s.bar_layer()["rect"][1]))
        s.click(x, y)
        s.until(lambda: pop_open(s, "e2e-thumbs"), "its popup again", timeout=20)
    s.until(lambda: thumbs()["worker"], "live again once unlocked", timeout=30)
    s.key("Escape")
    s.until(lambda: not pop_open(s), "the popup closed")
    s.until(lambda: not thumbs()["worker"] and thumbs()["live"] == 0, "nothing captured once it is closed", timeout=10)
    # At rest: the pointer off the bar (its press lit the indicator under
    # it), the popup's closing and the bar's hover come to rest first.
    s.pointer(SIZE[0] // 2, SIZE[1] // 2)
    s.settle()
    wake1 = min(shell_wakeups(s, 5, windows_own) for _ in range(2))
    print(f"  the shell at rest, thumbnails' plugin on, popup closed: {wake1:.2f} wake-ups/s (before opening: {wake0:.2f})", flush=True)
    check(wake1 <= wake0 + 1.0, f"a closed popup costs nothing ({wake0:.2f} -> {wake1:.2f})")

    # The bar's screen-sampling item: shown while thumbnails are live,
    # naming the plugin; a press lists the plugins that can see the screen,
    # each with Stop; a stop lasts the session and Settings shows it.
    s.click(x, y)
    s.until(lambda: pop_open(s, "e2e-thumbs") and thumbs()["worker"], "open and live", timeout=30)
    s.until(lambda: s.get(BAR, "sampling.on") == "true", "the bar's screen-sampling item shown", timeout=10)
    check(s.get(BAR, "sampling.who") == "Thumbs", f"it names the plugin ({s.get(BAR, 'sampling.who')!r})")
    s.settle()
    s.shot("plugins-sampling-item")
    item = s.zone(BAR, label="Seeing your screen: Thumbs")
    check(item is not None, "the item is a button saying who sees the screen")
    # The popup covers the bar: it is told where the item is, and passes a
    # press there to the list.
    told = lambda: [s.get(BAR, n) for n in ("samp_x", "samp_y", "samp_w", "samp_h")] + \
        [s.get(POP, n) for n in ("pop.sx", "pop.sy", "pop.sw", "pop.sh")]
    print(f"  the item's place, the bar's and the popup's: {told()}", flush=True)
    s.until(lambda: float(s.get(POP, "pop.sw") or 0) > 0, "the popup told where the bar's item is", timeout=10)
    s.click(*centre(item["box"], (s.bar_layer()["rect"][0], s.bar_layer()["rect"][1])))
    s.until(lambda: pop_open(s, "screen_sampling"), "a press lists who can see the screen", timeout=20)
    s.until(lambda: s.zone(POP, label="Stop") is not None, "with Stop", timeout=10)
    check(not thumbs()["worker"], "the plugin's popup closed with it: nothing captured")
    time.sleep(1)
    s.settle()
    s.shot("plugins-sampling-list")
    # Its Stop: the list's third row (an intro, the plugin's row, its buttons).
    s.msg("plugin", "act", "screen_sampling", "popup", str(2 * 8 + 1))
    s.until(lambda: json.loads(s.msg("plugin", "sampling-stopped")) == ["e2e-thumbs"], "Stop: stopped for the session", timeout=10)
    s.key("Escape")
    s.until(lambda: not pop_open(s), "the list closed")
    s.click(x, y)
    s.until(lambda: pop_open(s, "e2e-thumbs"), "its popup once more", timeout=20)
    time.sleep(1)
    check(not thumbs()["worker"] and all(not r["live"] for r in thumbs()["shown"]), "stopped: its popup open, nothing captured")
    check(s.get(BAR, "sampling.on") == "false", "and the item gone")
    row = next((r for r in json.loads(s.msg("settings", "rows", "plugins")) if r.get("id") == "psample:e2e-thumbs"), None)
    check(row is not None and row.get("value") is False and "stopped" in (row.get("help") or ""),
          f"Settings shows it stopped ({row})")
    s.key("Escape")
    s.until(lambda: not pop_open(s), "the popup closed")
    settings_page_shot(s, "plugins", "plugins-sampling-stopped")
    s.msg("settings", "set", "psample:e2e-thumbs", "on")
    check(json.loads(s.msg("plugin", "sampling-stopped")) == [], "turned on in Settings: no longer stopped")
    s.click(x, y)
    s.until(lambda: pop_open(s, "e2e-thumbs") and thumbs()["worker"], "live again", timeout=30)
    # Turned off with its popup open: the popup and the capture go.
    s.msg("plugin", "disable", "e2e-thumbs")
    s.until(lambda: not pop_open(s) and not thumbs()["worker"], "turned off: its popup and the capture gone", timeout=10)

    # Without the grant, a thumbnail is refused (its popup never has one).
    check(s.msg("plugin", "enable", "e2e-nothumbs") == "", "e2e-nothumbs turned on")
    s.until(lambda: plugin_list(s)["e2e-nothumbs"]["state"] in ("running", "failed"), "e2e-nothumbs started", timeout=30)
    s.until(lambda: "window_thumbnails" in (plugin_state(s, "e2e-nothumbs").get("last_error") or ""),
            "a thumbnail without the grant is an error of the call", timeout=20)
    check(windows_of_popup(s, "e2e-nothumbs") == [], "its popup has no thumbnail")
    s.msg("plugin", "disable", "e2e-nothumbs")

    # The shipped window switcher: the same, from its own popup.
    check(s.msg("plugin", "enable", "window-switcher") == "", "the window switcher turned on")
    s.until(lambda: s.zone(BAR, label="Window switcher") is not None, "its indicator", timeout=30)
    press_where_it_stays(s, BAR, lambda: s.zone(BAR, label="Window switcher"), "its indicator")
    s.until(lambda: pop_open(s, "window-switcher"), "its popup", timeout=20)
    s.until(lambda: thumbs()["key"] == "window-switcher" and thumbs()["worker"] and thumbs()["written"] > 0,
            "its windows as live pictures", timeout=30)
    sw = {r["app"]: r["live"] for r in thumbs()["shown"]}
    check(sw.get("e2e-thumbs-busy") is True and sw.get("org.keepassxc.KeePassXC") is False and sw.get("gcr-prompter") is False,
          f"live, the password manager and the prompt blank ({sw})")
    time.sleep(1)
    s.settle()
    s.shot("plugins-switcher")
    s.key("Escape")
    s.until(lambda: not pop_open(s) and not thumbs()["worker"], "closed: nothing captured", timeout=10)
    s.msg("plugin", "disable", "window-switcher")
    # The busy window goes (it would keep the screen drawing), and the
    # others with it; the rules back to the defaults.
    busy_window.terminate()
    for name, p in s.procs:
        if name in ("stub-e2e-thumbs-a", "stub-org.keepassxc.KeePassXC", "stub-gcr-prompter"):
            p.terminate()
    s.until(lambda: not any(w["app_id"] in ("e2e-thumbs-busy", "e2e-thumbs-a", "gcr-prompter") for w in s.windows()),
            "the test's windows closed", timeout=20)
    s.write_config("metator.toml", METATOR_TOML)


def windows_of_popup(s, pid):
    shown = json.loads(s.msg("plugin", "show", pid))
    return [b for b in (shown.get("popup") or []) if isinstance(b, dict) and b.get("type") == "thumbnail"]


POP = "victi-plugpop"


def settings_page_shot(s, page, name):
    """VictiDE's Settings opened on a page, its picture taken (NAME), then
    closed; nothing when Settings is not built here."""
    settings_bin = os.environ.get("VICTI_SETTINGS") or os.path.join(ROOT, "victi-settings", "target", "release", "victi-settings")
    if not os.path.exists(settings_bin):
        return
    sp = s.spawn(f"victi-settings-{page}", [settings_bin, "--page", page, "--new-window", "--config-dir", s.config,
                                            "--scene", os.path.join(ROOT, "victi-settings", "scenes", "settings", "settings.scn")],
                 env=dict(s.env, VICTI_SHELL_BIN=s.shell))
    s.until(lambda: windows_of(s, "victi-settings"), "the Settings window", timeout=60)
    time.sleep(2.5)
    s.settle()
    s.shot(name)
    sp.terminate()
    sp.wait(10)
    s.until(lambda: not windows_of(s, "victi-settings"), "the Settings window closed", timeout=20)


def pop_open(s, key=None):
    """The plugins' popup scene (plugpop/) shows a popup (`key`'s)."""
    try:
        return s.get(POP, "shown") == "true" and (key is None or s.get(POP, "pop.key") == key)
    except Exception:
        return False


def plugin_shortcuts(s):
    """A plugin's declared shortcuts: listed in Settings under Plugins,
    the free one bound and heard as its action's name only, the one on a
    chord the window manager has left unbound with a note; rebound and
    removed from Settings; gone when the plugin is off (checked after)."""
    keys = {k["action"]: k for k in json.loads(s.msg("plugin", "keys"))}
    check(keys["ping"]["chord"] == "Super+Alt+K", f"its free shortcut bound ({keys['ping']})")
    check(keys["taken"]["chord"] is None and "already" in keys["taken"]["note"],
          f"the one on Super+D left unbound, saying why ({keys['taken']})")
    rows = {r["id"]: r for r in json.loads(s.msg("settings", "rows", "shortcuts"))}
    ping = rows.get("pkey:e2e-kit:ping")
    check(ping is not None and ping["section"] == "Plugins" and "Kit" in ping["label"],
          f"listed in Settings, Shortcuts, under Plugins ({ping})")
    def heard():
        return json.loads(s.msg("plugin", "show", "e2e-kit"))["indicator"].get("text")
    time.sleep(1)  # metator registers them in its next update
    s.chord("LeftMeta", "LeftAlt", "k")
    s.until(lambda: heard() == "key ping", "Super+Alt+K heard as its action's name", timeout=10)
    # Rebound in Settings: the old chord does nothing, the new one works.
    s.msg("settings", "set", "pkey:e2e-kit:ping", "Super+Alt+J")
    s.until(lambda: {k["action"]: k for k in json.loads(s.msg("plugin", "keys"))}["ping"]["chord"] == "Super+Alt+J",
            "rebound from Settings", timeout=10)
    s.msg("plugin", "key", "e2e-kit", "taken")  # back to a known word
    s.until(lambda: heard() == "key taken", "a word to compare with")
    time.sleep(1)
    s.chord("LeftMeta", "LeftAlt", "k")
    time.sleep(1)
    check(heard() == "key taken", "the old chord no longer reaches it")
    s.chord("LeftMeta", "LeftAlt", "j")
    s.until(lambda: heard() == "key ping", "the new chord does", timeout=10)
    # Removed: unbound, said so; then back to what it proposes.
    s.msg("settings", "set", "pkey:e2e-kit:ping", "")
    s.until(lambda: {k["action"]: k for k in json.loads(s.msg("plugin", "keys"))}["ping"]["note"] == "removed in Settings",
            "removed from Settings", timeout=10)
    s.msg("settings", "reset", "pkey:e2e-kit:ping")
    # A hostile request: an action it does not declare is refused.
    r = subprocess.run([s.shell, "msg", "plugin", "key", "e2e-kit", "nothing"], env=s.env, capture_output=True, text=True, timeout=10)
    check(r.returncode != 0 and "no shortcut" in r.stderr, f"an undeclared action is refused ({r.stderr.strip()!r})")


def plugins_mode(s):
    """A plugin's keyboard mode: started by its own shortcut only (not at
    load, not from another action, once for two hundred asks), the panel
    drawn by the shell on the focused output listing its keys and Escape;
    listed keys heard as their actions' names, Escape always leaving, an
    unlisted key ending it, the timeout ending it; the normal bindings off
    while it lasts and back after; never at the lock, and the lock ends it;
    a password prompt's window ends it; turning the plugin off ends it."""
    check(s.msg("plugin", "enable", "e2e-mode") == "", "e2e-mode turned on")
    s.until(lambda: plugin_list(s)["e2e-mode"]["state"] == "running", "e2e-mode running", timeout=30)
    said = lambda: json.loads(s.msg("plugin", "show", "e2e-mode"))["indicator"].get("text")
    s.until(lambda: said() == "-", "its indicator")
    def log():
        with open(os.path.join(s.out, "shell.log"), errors="replace") as f:
            return "\n".join(l for l in f if "e2e-mode" in l)
    s.until(lambda: "mode at load" in log(), "its load said")
    check("only from the handler" in log(), "a mode asked at load is refused by its host")
    keys = {k["action"]: k for k in json.loads(s.msg("plugin", "keys")) if k["plugin"] == "e2e-mode"}
    check(keys["resize"]["chord"] == "Super+Alt+G", f"its mode's shortcut bound ({keys['resize']})")
    mode_on = lambda: json.loads(s.msg("plugin", "mode") or "null")
    panel = lambda: (s.get(POP, "km.screen") or "") != ""
    time.sleep(1)  # metator registers the shortcuts in its next update
    # Another of its actions cannot start it, however often it asks.
    s.chord("LeftMeta", "LeftAlt", "n")
    s.until(lambda: said() == "flood 0", "two hundred asks from another action: none taken", timeout=10)
    check(mode_on() is None, "no mode from another action")
    # Its own shortcut: one mode, whatever the handler asks after.
    s.window("km-a", "2f5f8f")
    s.until(lambda: any(w["app_id"] == "km-a" and w["focused"] for w in s.windows()), "a window with the focus")
    s.chord("LeftMeta", "LeftAlt", "g")
    s.until(lambda: said() == "mode on", "the mode on from its own shortcut", timeout=10)
    s.until(lambda: "mode asked 1" in log(), "one ask of two hundred taken by its host")
    s.until(panel, "the panel shown", timeout=10)
    check(s.get(POP, "km.screen") == "HEADLESS-1" and "Resize" in (s.get(POP, "km.title") or ""),
          f"on the focused output, named ({s.get(POP, 'km.screen')}, {s.get(POP, 'km.title')})")
    rows = json.loads(s.get(POP, "km.rows") or "[]")
    check({"k": "Esc", "t": "Leave"} in rows and {"k": "H", "t": "Narrower"} in rows and len(rows) == 5,
          f"its keys and Escape listed ({rows})")
    s.settle()
    s.shot("plugins-mode-panel")
    # A listed key is its action's name; Shift+h another.
    s.key("h")
    s.until(lambda: said() == "mode narrower", "h heard as narrower")
    s.chord("LeftShift", "h")
    s.until(lambda: said() == "mode much-narrower", "Shift+h heard as much-narrower")
    # The normal bindings are off: Super+D (the launcher) does nothing.
    s.chord("LeftMeta", "d")
    time.sleep(0.5)
    check(s.layer("victi-launcher") is None, "the launcher's shortcut does nothing during the mode")
    # Super+D is not listed: it ended the mode.
    s.until(lambda: said() == "end unlisted", "an unlisted key ends the mode", timeout=10)
    s.until(lambda: not panel(), "the panel gone")
    # Escape always leaves.
    s.chord("LeftMeta", "LeftAlt", "g")
    s.until(lambda: said() == "mode on", "the mode on again", timeout=10)
    s.until(panel, "the panel again", timeout=10)
    s.key("Escape")
    s.until(lambda: said() == "end escape", "Escape leaves")
    s.until(lambda: any(w["app_id"] == "km-a" and w["focused"] for w in s.windows()), "the focus back on the window")
    # The bindings are back.
    s.chord("LeftMeta", "d")
    s.until(lambda: s.layer("victi-launcher") is not None, "the launcher's shortcut works after the mode")
    s.msg("launcher", "close")
    s.until(lambda: s.layer("victi-launcher") is None, "the launcher closed")
    # Without a key for its timeout (3 s), it ends.
    s.chord("LeftMeta", "LeftAlt", "g")
    s.until(lambda: said() == "mode on", "the mode on again", timeout=10)
    s.until(lambda: said() == "end timeout", "its timeout ends it", timeout=10)
    # The lock ends it, and it never starts at the lock.
    s.chord("LeftMeta", "LeftAlt", "g")
    s.until(lambda: said() == "mode on", "the mode on again", timeout=10)
    s.until(panel, "the panel again", timeout=10)
    d = LockDaemon(s)
    check(d.lock() == "locked", "the real lock locks")
    s.until(lambda: said() == "end lock", "the lock ends the mode", timeout=10)
    s.until(lambda: not panel(), "no panel at the lock")
    s.until(lambda: d.count("shown") == 1, "the lock shown", timeout=60)
    # Its shortcut does nothing at the lock (not a `when_locked` binding),
    # and a mode asked for there is refused by metator.
    s.chord("LeftMeta", "LeftAlt", "g")
    time.sleep(1.5)
    check(said() == "end lock" and mode_on() is None, f"no mode while locked ({said()})")
    r = subprocess.run([s.metator, "msg", "plugin-mode", "e2e-mode", "3000", "end", "h", "narrower"],
                       env=dict(s.env, WAYLAND_DISPLAY="e2e"), capture_output=True, text=True, timeout=10)
    check(r.returncode != 0 and "locked" in (r.stdout + r.stderr), f"metator refuses a mode at the lock ({(r.stdout + r.stderr).strip()!r})")
    s.shot("plugins-mode-locked")
    # The password reaches the lock, not the plugin.
    s.type(LOCKFACE_PASSWORD)
    s.key("Return")
    s.until(lambda: d.count("unlocked") == 1, "unlocked", timeout=60)
    check(said() == "end lock", "nothing typed at the lock reached the plugin")
    d.p.terminate()
    # A password prompt's window ends it, and none starts while it is shown.
    s.chord("LeftMeta", "LeftAlt", "g")
    s.until(lambda: said() == "mode on", "the mode on again", timeout=10)
    s.window("gcr-prompter", "5f2f2f")
    s.until(lambda: said() == "end protected", "a password prompt ends the mode", timeout=10)
    s.chord("LeftMeta", "LeftAlt", "g")
    s.until(lambda: said() == "refused" and "mode refused: a password or authorization prompt" in log(),
            "no mode while a password prompt is shown", timeout=10)
    for w in [w for w in s.metator_state()["windows"] if w["app_id"] == "gcr-prompter"]:
        s.wm_action("close-window", w["id"])
    s.until(lambda: not any(w["app_id"] == "gcr-prompter" for w in s.windows()), "the prompt gone")
    # Turning the plugin off ends its mode.
    s.chord("LeftMeta", "LeftAlt", "g")
    s.until(lambda: said() == "mode on", "the mode on again", timeout=10)
    s.until(panel, "the panel again", timeout=10)
    s.msg("plugin", "disable", "e2e-mode")
    s.until(lambda: mode_on() is None and not panel(), "turning it off ends its mode", timeout=10)
    s.until(lambda: any(w["app_id"] == "km-a" and w["focused"] for w in s.windows()), "the focus back on the window")
    for w in [w for w in s.metator_state()["windows"] if w["app_id"] == "km-a"]:
        s.wm_action("close-window", w["id"])


def mode_panel_under_look(s, look):
    """A plugin's keyboard mode under a look: the panel drawn by the shell
    in the look's style (plugpop's `keymode` surface), its keys listed;
    Escape leaves. Picture `LOOK-mode-panel`."""
    r = subprocess.run([s.victi_plugin, "approve", "e2e-mode"], env=s.env, capture_output=True, text=True, timeout=20)
    check(r.returncode == 0, f"victi-plugin approve e2e-mode ({r.stderr.strip()})")
    check(s.msg("plugin", "enable", "e2e-mode") == "", f"e2e-mode turned on under {look}")
    s.until(lambda: plugin_list(s)["e2e-mode"]["state"] == "running", "e2e-mode running", timeout=30)
    said = lambda: json.loads(s.msg("plugin", "show", "e2e-mode"))["indicator"].get("text")
    panel = lambda: (s.get(POP, "km.screen") or "") != ""
    s.window("km-look", "2f5f8f")
    s.until(lambda: any(w["app_id"] == "km-look" and w["focused"] for w in s.windows()), "a window with the focus")
    time.sleep(1)
    s.chord("LeftMeta", "LeftAlt", "g")
    s.until(lambda: said() == "mode on", f"the mode on under {look}", timeout=10)
    s.until(panel, f"the panel shown under {look}", timeout=10)
    rows = json.loads(s.get(POP, "km.rows") or "[]")
    check({"k": "Esc", "t": "Leave"} in rows and len(rows) == 5, f"its keys and Escape listed under {look} ({rows})")
    time.sleep(0.5)
    s.settle()
    s.shot(f"{look}-mode-panel")
    s.key("Escape")
    s.until(lambda: said() == "end escape", f"Escape leaves under {look}")
    s.msg("plugin", "disable", "e2e-mode")
    for w in [w for w in s.metator_state()["windows"] if w["app_id"] == "km-look"]:
        s.wm_action("close-window", w["id"])


class KeyWindow:
    """A stub window whose keys are read: the codes it gets, pressed and
    released, as the client was sent them."""

    def __init__(self, s, app_id, colour):
        import threading
        self.app_id = app_id
        self.lines = []
        p = s.spawn(f"stub-{app_id}", [s.stub, "--window", f"{app_id}={colour}"], keep_stdout=True)
        threading.Thread(target=lambda: [self.lines.append(l.split()) for l in p.stdout], daemon=True).start()
        s.until(lambda: any(w["app_id"] == app_id and w["visible"] for w in s.windows()), f"window {app_id}")

    def keys(self):
        return [(int(l[2]), l[3]) for l in list(self.lines) if len(l) == 4 and l[0] == "key" and l[1] == self.app_id]

    def mark(self):
        return len(self.keys())

    def since(self, mark):
        return self.keys()[mark:]

    def pressed_since(self, mark):
        return [c for c, st in self.since(mark) if st == "pressed"]


def plugins_remap(s):
    """A plugin's key remaps (`remap_keys`): the consent in capitals; every
    letter made x in a window, a key's release following its press; a
    layer switched by its shortcut, a rule for one app only; never for a
    password prompt's window, at the real lock (the password typed through
    a table that makes every letter x unlocks), or in the polkit dialog
    (its password accepted); kept while the plugin's host hangs; Settings'
    switch turns them off and on; the panic combination drops them for the
    session with one notification, Settings showing them off until they
    are turned on; a key held while the table goes is released as it was
    pressed (no stuck key)."""
    X, A, H, LEFT, CAPS, ESC = 45, 30, 35, 105, 58, 1
    info = json.loads(subprocess.run([s.victi_plugin, "info", "e2e-remap", "--json"], env=s.env,
                                     capture_output=True, text=True, timeout=20).stdout)
    check(any("CHANGES WHAT KEYS DO" in p["what"] for p in info["permissions"]),
          f"the remaps said in capitals in the consent ({[p['what'] for p in info['permissions']]})")
    check(s.msg("plugin", "enable", "e2e-remap") == "", "e2e-remap turned on")
    s.until(lambda: plugin_list(s)["e2e-remap"]["state"] == "running", "e2e-remap running", timeout=30)
    sent = json.loads(s.msg("plugin", "remaps"))
    check(sent.startswith("plugin-remaps e2e-remap * base a>x,") and "nav@nav h>Left" in sent and "rm-b base CapsLock>Escape" in sent,
          f"its approved tables, as metator is told them ({sent[:120]}…)")
    said = lambda: json.loads(s.msg("plugin", "show", "e2e-remap"))["indicator"].get("text")
    a = KeyWindow(s, "rm-a", "2f5f8f")
    s.until(lambda: any(w["app_id"] == "rm-a" and w["focused"] for w in s.windows()), "rm-a with the focus")
    time.sleep(1)  # the tables reach limen in metator's next update
    m = a.mark()
    s.type("abc")
    s.until(lambda: a.pressed_since(m) == [X, X, X], f"a, b, c reach the window as x ({a.since(m)})", timeout=10)
    check(a.since(m) == [(X, "pressed"), (X, "released")] * 3, f"each release follows its press ({a.since(m)})")
    m = a.mark()
    s.type("x")
    s.key("Caps_Lock")
    s.until(lambda: a.pressed_since(m) == [X, CAPS], f"x stays x, Caps Lock stays Caps Lock in rm-a ({a.since(m)})", timeout=10)
    s.key("Caps_Lock")
    # The layer: its shortcut switches it, h is Left while it is on.
    s.chord("LeftMeta", "LeftAlt", "F5")
    s.until(lambda: said() == "key nav", "the layer's shortcut heard", timeout=10)
    time.sleep(0.5)
    m = a.mark()
    s.key("h")
    s.until(lambda: a.pressed_since(m) == [LEFT], f"h is Left with the layer on ({a.since(m)})", timeout=10)
    s.chord("LeftMeta", "LeftAlt", "F5")
    time.sleep(0.5)
    m = a.mark()
    s.key("h")
    s.until(lambda: a.pressed_since(m) == [X], f"h is x again with the layer off ({a.since(m)})", timeout=10)
    # A rule for one app: Caps Lock is Escape in rm-b only.
    b = KeyWindow(s, "rm-b", "8f5f2f")
    s.until(lambda: any(w["app_id"] == "rm-b" and w["focused"] for w in s.windows()), "rm-b with the focus")
    time.sleep(0.5)
    m = b.mark()
    s.key("Caps_Lock")
    s.key("a")
    s.until(lambda: b.pressed_since(m) == [ESC, X], f"Caps Lock is Escape in rm-b, a still x ({b.since(m)})", timeout=10)
    # A password prompt's window: no remap.
    g = KeyWindow(s, "gcr-prompter", "5f2f2f")
    s.until(lambda: any(w["app_id"] == "gcr-prompter" and w["focused"] for w in s.windows()), "the prompt with the focus")
    time.sleep(0.5)
    m = g.mark()
    s.type("ab")
    s.until(lambda: g.pressed_since(m) == [A, 48], f"the prompt gets the keys as typed ({g.since(m)})", timeout=10)
    for w in [w for w in s.metator_state()["windows"] if w["app_id"] in ("gcr-prompter", "rm-b")]:
        s.wm_action("close-window", w["id"])
    s.until(lambda: not any(w["app_id"] in ("gcr-prompter", "rm-b") for w in s.windows()), "the prompt and rm-b gone")
    s.until(lambda: any(w["app_id"] == "rm-a" and w["focused"] for w in s.windows()), "rm-a with the focus again")
    # The real lock: the password, typed through a table that makes every
    # letter x, unlocks. (The socket of an earlier daemon of this run goes
    # first, so the wait is for this one's.)
    stale = os.path.join(s.rt, "victi-lock-e2e-face.sock")
    if os.path.exists(stale):
        os.remove(stale)
    d = LockDaemon(s)
    check(d.lock() == "locked", "the real lock locks")
    s.until(lambda: d.count("shown") == 1, "the lock shown", timeout=60)
    s.type(LOCKFACE_PASSWORD)
    s.key("Return")
    s.until(lambda: d.count("unlocked") == 1, "the password typed with every letter remapped unlocks", timeout=60)
    d.p.terminate()
    time.sleep(0.5)
    m = a.mark()
    s.key("a")
    s.until(lambda: a.pressed_since(m) == [X], f"the remaps back after the unlock ({a.since(m)})", timeout=10)
    # The polkit dialog: its password, all letters, accepted.
    uid = os.getuid()
    s.until(lambda: any(l.split()[2] == "e2e" for l in registrations(s)), "the shell registered as the polkit agent", timeout=60)
    s.polkit_order(f"begin rm1 {uid} org.victi.test.mount Authentication is needed to test remaps")
    s.keyboard_on(POLKIT, "the polkit dialog, with the keyboard")
    s.until(lambda: s.says(POLKIT, "Password:"), "PAM's prompt")
    s.type(s.polkit_password)
    s.key("Return")
    s.until(lambda: polkit_result(s, "rm1") is not None, "the request to end", timeout=30)
    check(polkit_result(s, "rm1") == "ok", f"the polkit password typed with every letter remapped is accepted ({polkit_result(s, 'rm1')})")
    s.until(lambda: s.layer(POLKIT) is None, "the dialog gone")
    s.until(lambda: any(w["app_id"] == "rm-a" and w["focused"] for w in s.windows()), "rm-a with the focus again")
    # Its host hung: the remaps stay (they are the shell's, from the
    # approved manifest, and limen's).
    s.chord("LeftMeta", "LeftAlt", "F7")
    s.until(lambda: plugin_list(s)["e2e-remap"]["state"] != "running"
            or (plugin_state(s, "e2e-remap").get("last_error") or ""), "its hung host cut", timeout=30)
    m = a.mark()
    s.key("a")
    s.until(lambda: a.pressed_since(m) == [X], f"the remaps kept while its host hangs ({a.since(m)})", timeout=10)
    s.msg("plugin", "restart", "e2e-remap")
    s.until(lambda: plugin_list(s)["e2e-remap"]["state"] == "running", "e2e-remap running again", timeout=30)
    # Settings' switch.
    rows = {r["id"]: r for r in json.loads(s.msg("settings", "rows", "keyboard"))}
    row = rows.get("pkeys:e2e-remap")
    check(row is not None and row["kind"] == "toggle" and row["value"] is True and "Remap" in row["label"],
          f"its switch on Settings' Keyboard page, on ({row})")
    s.msg("settings", "set", "pkeys:e2e-remap", "off")
    s.until(lambda: json.loads(s.msg("plugin", "remaps")) == "plugin-remaps", "off in Settings: no table", timeout=10)
    time.sleep(0.5)
    m = a.mark()
    s.key("a")
    s.until(lambda: a.pressed_since(m) == [A], f"a is a with its switch off ({a.since(m)})", timeout=10)
    s.msg("settings", "set", "pkeys:e2e-remap", "on")
    time.sleep(1)
    # A key held while the table goes: released as it was pressed.
    m = a.mark()
    s.debug(f"key {A} press")
    s.until(lambda: a.pressed_since(m) == [X], "a held, x pressed", timeout=10)
    s.msg("settings", "set", "pkeys:e2e-remap", "off")
    time.sleep(1)
    s.debug(f"key {A} release")
    s.until(lambda: a.since(m) == [(X, "pressed"), (X, "released")], f"x released, nothing stuck ({a.since(m)})", timeout=10)
    s.msg("settings", "set", "pkeys:e2e-remap", "on")
    time.sleep(1)
    # The panic combination: the remaps gone for the session, said once,
    # Settings showing them off; its switch turned on brings them back.
    m0 = a.mark()
    s.chord("LeftCtrl", "LeftAlt", "LeftShift", "Escape")
    s.until(lambda: json.loads(s.msg("plugin", "keys-dropped")) == ["e2e-remap"], "dropped for the session", timeout=10)
    s.until(lambda: s.layer("victi-notifications") is not None and s.says("victi-notifications", "Plugins' keys turned off"),
            "one notification naming it", timeout=20)
    s.settle()
    s.shot("plugins-remap-panic")
    s.msg("notifications", "clear")
    s.until(lambda: s.layer("victi-notifications") is None, "the notification cleared (nothing left moving)", timeout=20)
    time.sleep(0.5)
    m = a.mark()
    s.key("a")
    s.until(lambda: a.pressed_since(m) == [A], f"a is a after the panic combination ({a.since(m)})", timeout=10)
    check(not any(c == ESC for c, _ in a.since(m0)), f"the panic combination's Escape reached no window ({a.since(m0)})")
    rows = {r["id"]: r for r in json.loads(s.msg("settings", "rows", "keyboard"))}
    row = rows.get("pkeys:e2e-remap")
    check(row is not None and row["value"] is False and "off for this session" in row["help"],
          f"Settings shows it off for the session ({row and (row['value'], row['help'])})")
    settings_bin = os.environ.get("VICTI_SETTINGS") or os.path.join(ROOT, "victi-settings", "target", "release", "victi-settings")
    if os.path.exists(settings_bin):
        # VictiDE's Settings, Keyboard: the plugin's switch at the end, off.
        log = os.path.join(s.out, "victi-settings-remap.log")
        sp = s.spawn("victi-settings-remap", [settings_bin, "--config-dir", s.config, "--page", "keyboard"],
                     env=dict(s.env, VICTI_SETTINGS_DEBUG_KEYS="1", VICTI_SHELL_BIN=s.shell))
        s.until(lambda: any(w["app_id"] == "victi-settings" and w["focused"] for w in s.windows()), "Settings focused", timeout=60)
        time.sleep(1)
        s.key("Right")
        s.debug("key 107 press")
        s.debug("key 107 release")
        s.until(lambda: "focus row pkeys:e2e-remap" in open(log, errors="replace").read(), "Settings' switch for its keys focused", timeout=15)
        time.sleep(1)
        s.settle()
        s.shot("plugins-remap-settings")
        sp.terminate()
        s.until(lambda: not any(w["app_id"] == "victi-settings" for w in s.windows()), "Settings closed", timeout=20)
        s.until(lambda: any(w["app_id"] == "rm-a" and w["focused"] for w in s.windows()), "rm-a with the focus again")
    s.msg("settings", "set", "pkeys:e2e-remap", "on")
    s.until(lambda: json.loads(s.msg("plugin", "keys-dropped")) == [], "on again from Settings", timeout=10)
    time.sleep(1)
    m = a.mark()
    s.key("a")
    s.until(lambda: a.pressed_since(m) == [X], f"the remaps back ({a.since(m)})", timeout=10)
    with open(os.path.join(s.out, "shell.log"), errors="replace") as f:
        n = sum(1 for l in f if "the panic combination: plugins' keys off" in l)
    check(n == 1, f"the panic combination said once ({n})")
    # Off: its tables go with it.
    s.msg("plugin", "disable", "e2e-remap")
    s.until(lambda: json.loads(s.msg("plugin", "remaps")) == "plugin-remaps", "turned off: no table", timeout=10)
    time.sleep(1)
    m = a.mark()
    s.key("a")
    s.until(lambda: a.pressed_since(m) == [A], f"a is a with the plugin off ({a.since(m)})", timeout=10)
    for w in [w for w in s.metator_state()["windows"] if w["app_id"] == "rm-a"]:
        s.wm_action("close-window", w["id"])


def plugins_kit(s, BAR):
    """The kit's test plugin: a popup opened from the bar's keyboard path
    (drawn by the plugins' popup scene, never the bar), Tab and the arrows
    along its controls with the ring drawn, Enter and Space pressing, a
    field written in and sent, Escape closing it with the keyboard back on
    its indicator; a canvas picture; a choice of five as a drop-down row;
    its files changed under it, stopped until approved."""
    check(s.msg("plugin", "enable", "e2e-kit") == "", "e2e-kit turned on")
    s.until(lambda: plugin_list(s)["e2e-kit"]["state"] == "running", "e2e-kit running", timeout=30)
    s.until(lambda: "e2e-kit" in (s.get(BAR, "plugins.bar") or ""), "its indicator in the bar", timeout=30)
    plugin_shortcuts(s)
    rows = json.loads(s.msg("settings", "rows", "plugin:e2e-kit"))
    size = next((r for r in rows if r.get("id") == "plugin:e2e-kit:size"), None)
    check(size is not None and size.get("kind") == "choice" and size.get("menu") is True,
          f"a choice of five options is a drop-down row ({size and {k: size.get(k) for k in ('kind', 'menu')}})")

    # The keyboard path: the bar, its ring on the indicator, Enter.
    s.msg("bar", "focus")
    s.until(lambda: s.get(BAR, "kb") == "true", "the bar to take the keyboard")
    check(bar_ring_to_plugin(s, BAR, "e2e-kit"), "the ring on the kit's indicator")
    s.key("Return")
    s.until(lambda: pop_open(s, "e2e-kit"), "its popup opened from the keyboard", timeout=20)
    check(s.zone(BAR, name="plg_sheet_box") is None and s.zone(BAR, name="pop_box") is None,
          "the bar holds no popup of its own")
    s.until(lambda: float(s.get(POP, "pk") or -1) >= 0, "the ring on its first control")
    first = int(float(s.get(POP, "pk")))
    s.key("Tab")
    s.until(lambda: int(float(s.get(POP, "pk"))) != first, "Tab to the next control")
    s.chord("LeftShift", "Tab")
    s.until(lambda: int(float(s.get(POP, "pk"))) == first, "Shift+Tab back")
    time.sleep(1)
    s.settle()
    s.shot("plugins-kit-keyboard")
    # Space on the switch: on, and the indicator says so (active).
    s.key(" ")
    s.until(lambda: '"state":"active"' in (s.get(BAR, "plugins.bar") or "").replace(" ", ""), "Space pressed the switch", timeout=10)
    # Down to the button, Enter.
    s.key("Down")
    s.key("Return")
    s.until(lambda: "pressed" in (s.get(BAR, "plugins.bar") or ""), "Enter pressed the button", timeout=10)
    # Down to the field, Enter to write in it, words, Enter to send.
    s.key("Down")
    s.key("Return")
    s.until(lambda: float(s.get(POP, "pf") or -1) >= 0, "the field written in")
    s.type("hello")
    s.key("Left")
    s.key("Left")
    s.type("x")
    time.sleep(0.5)
    s.settle()
    s.shot("plugins-kit-field")
    s.key("Return")
    s.until(lambda: "wrote helxlo" in (s.get(BAR, "plugins.bar") or ""), "the field's words sent as written", timeout=10)
    time.sleep(1)
    s.settle()
    s.shot("plugins-kit-picture")
    check(any("plugin-pictures" in (s.get(POP, f"plg_pic{i}") or "") for i in range(4)),
          "the canvas's picture is a file the shell keeps")
    # Escape leaves the field, the popup still open; Escape again closes
    # it, the keyboard back on its indicator.
    if float(s.get(POP, "pf") or -1) >= 0:
        s.key("Escape")
        s.until(lambda: float(s.get(POP, "pf") or -1) < 0, "Escape left the field")
        check(pop_open(s, "e2e-kit"), "the popup still open after leaving its field")
    s.key("Escape")
    s.until(lambda: not pop_open(s), "Escape closed the popup")
    check(s.get(BAR, "kb") == "true" and bar_ring_to_plugin(s, BAR, "e2e-kit"),
          "the keyboard back on its indicator")
    s.key("Escape")
    s.until(lambda: s.get(BAR, "kb") == "false", "Escape gives the keyboard back")

    # Its files changed under it: stopped there and then.
    pid = plugin_state(s, "e2e-kit").get("pid")
    with open(os.path.join(s.kit_dir, "main.luau"), "a") as f:
        f.write("\n-- changed\n")
    s.until(lambda: plugin_list(s)["e2e-kit"]["state"] == "needs-approval", "a changed plugin stopped", timeout=10)
    st = plugin_state(s, "e2e-kit")
    check("approve again" in (st.get("why") or ""), f"marked to be approved again ({st.get('why')})")
    s.until(lambda: not os.path.exists(f"/proc/{pid}"), "its process gone", timeout=10)
    r = subprocess.run([s.victi_plugin, "approve", "e2e-kit"], env=s.env, capture_output=True, text=True, timeout=20)
    check(r.returncode == 0, "approved again")
    s.msg("plugin", "restart", "e2e-kit")
    s.until(lambda: plugin_list(s)["e2e-kit"]["state"] == "running", "running again once approved", timeout=30)
    # Off: its shortcuts go with it.
    s.msg("plugin", "disable", "e2e-kit")
    s.until(lambda: not any(k["plugin"] == "e2e-kit" for k in json.loads(s.msg("plugin", "keys"))),
            "its shortcuts gone with it", timeout=10)
    s.chord("LeftMeta", "LeftAlt", "k")
    check(True, "its chord pressed while it is off (nothing to hear it)")
    s.msg("plugin", "enable", "e2e-kit")
    s.until(lambda: plugin_list(s)["e2e-kit"]["state"] == "running", "e2e-kit on again", timeout=30)


def plugins(s):
    BAR = "victi-bar-HEADLESS-1"
    s.until(lambda: "starting" not in s.msg("status"), "every scene running", timeout=90)
    listed = plugin_list(s)
    for pid in ("weather", "system-monitor", "calculator", "clipboard-history", "window-switcher", "centred-master", "monitor-rules", "e2e-hang"):
        check(pid in listed and not listed[pid]["enabled"], f"{pid} is installed and off")
    check(plugin_hosts(s) == [], "no plugin process while none is on")
    check(s.zone(BAR, name="p_hit") is None, "no plugin module in the bar while none is on")
    s.pointer(SIZE[0] // 2, SIZE[1] // 2)
    time.sleep(2)
    wake0 = min(shell_wakeups(s, 10) for _ in range(2))
    print(f"  at rest with no plugin on: {wake0:.2f} wake-ups/s", flush=True)

    # Turning one on needs its approval, which the shell never gives.
    r = subprocess.run([s.shell, "msg", "plugin", "enable", "system-monitor"], env=s.env, capture_output=True, text=True, timeout=10)
    check(r.returncode != 0 and "needs approval" in r.stderr, f"an unapproved plugin is refused by the shell ({r.stderr.strip()!r})")
    info = json.loads(subprocess.run([s.victi_plugin, "info", "clipboard-history", "--json"], env=s.env,
                                     capture_output=True, text=True, timeout=20).stdout)
    check(info["clipboard_history"] is True and any("CAN READ EVERYTHING YOU COPY" in p["what"] for p in info["permissions"]),
          "the clipboard history's permission is said in capitals")
    for pid in ("system-monitor", "calculator", "clipboard-history", "window-switcher", "centred-master", "monitor-rules", "e2e-hang", "e2e-kit", "e2e-grants",
                "e2e-arrange", "e2e-mode", "e2e-remap", "e2e-thumbs", "e2e-nothumbs"):
        r = subprocess.run([s.victi_plugin, "approve", pid], env=s.env, capture_output=True, text=True, timeout=20)
        check(r.returncode == 0, f"victi-plugin approve {pid} ({r.stderr.strip()})")

    # The system monitor: its indicator in the bar (an option turns it
    # on), its popup with canvas graphs, its widget on the desktop.
    s.msg("settings", "set", "plugin:system-monitor:in_bar", "on")
    check(s.msg("plugin", "enable", "system-monitor") == "", "system-monitor turned on")
    s.until(lambda: plugin_list(s)["system-monitor"]["state"] == "running", "system-monitor running", timeout=30)
    hosts = plugin_hosts(s)
    check([h[1] for h in hosts] == ["system-monitor"], f"one process, the system monitor's ({hosts})")
    s.until(lambda: s.zone(BAR, name="p_hit") is not None, "its indicator in the bar", timeout=30)
    s.settle()
    s.shot("plugins-bar")
    z = s.zone(BAR, name="p_hit")
    x, y = centre(z["box"], (s.bar_layer()["rect"][0], s.bar_layer()["rect"][1]))
    s.click(x, y)
    s.until(lambda: pop_open(s, "system-monitor") and s.zone(POP, name="pop_box") is not None, "its popup", timeout=20)
    s.until(lambda: int(float(s.get(POP, "pop.h") or 0)) > 60, "the popup's rows")
    # Under the indicator: its middle inside the indicator's width, its
    # top under the bar.
    px, py, pw = (float(s.get(POP, n)) for n in ("pop.x", "pop.y", "pop.w"))
    check(z["box"][0] - 2 <= px + pw / 2 <= z["box"][0] + z["box"][2] + 2 or px <= 8 or px + pw >= SIZE[0] - 8,
          f"the popup hangs under its indicator ({px:.0f}+{pw:.0f} against {z['box']})")
    check(py >= s.bar_layer()["exclusive_zone"] - 1, f"the popup under the bar ({py:.0f})")
    time.sleep(4.5)
    s.settle()
    s.shot("plugins-popup")
    st = plugin_state(s, "system-monitor")
    check(st.get("state") == "running", f"the popup open, the plugin runs ({st.get('state')}, {st.get('last_error')})")
    s.key("Escape")
    s.until(lambda: not pop_open(s), "the popup closed")
    s.pointer(SIZE[0] // 2, SIZE[1] // 2)  # off the indicator: its tooltip goes

    wid = s.msg("widgets", "add", "plugin:system-monitor", "HEADLESS-1")
    check(wid.startswith("plugin"), f"a widget of the plugin on the desktop ({wid!r})")
    time.sleep(5)
    s.settle()
    s.shot("plugins-widget")
    s.msg("widgets", "remove", wid)

    # The calculator: a search provider, in the launcher under the programs.
    check(s.msg("plugin", "enable", "calculator") == "", "calculator turned on")
    s.until(lambda: plugin_list(s)["calculator"]["state"] == "running", "calculator running", timeout=30)
    found = json.loads(s.msg("plugin", "search", "2+3*4"))
    check(found.get("q") == "2+3*4", f"the answer names its words ({found.get('q')!r})")
    hits = found["hits"]
    check(all(h.get("plugin") and h.get("activate") for h in hits), f"each hit with its plugin and its order ({hits})")
    check(any("14" in h.get("title", "") for h in hits), f"2+3*4 is 14 ({hits})")
    s.msg("launcher", "toggle")
    s.until(lambda: (s.layer("victi-launcher") or {}).get("keyboard_interactivity") == "exclusive", "the launcher")
    s.type("=80+15%")
    s.until(lambda: s.zone("victi-launcher", label="92") is not None
            or "92" in json.dumps(s.describe("victi-launcher")), "the calculator's result in the launcher", timeout=20)
    s.settle()
    s.shot("plugins-search")
    s.msg("launcher", "close")
    s.until(lambda: s.layer("victi-launcher") is None, "the launcher closed")

    # The clipboard history: on, with its indicator; its popup lists.
    check(s.msg("plugin", "enable", "clipboard-history") == "", "clipboard-history turned on")
    s.until(lambda: plugin_list(s)["clipboard-history"]["state"] == "running", "clipboard-history running", timeout=30)

    # Idle plugins wake nothing: the calculator (no timer) and the clipboard
    # history (nothing copied) sleep; the system monitor, its popup closed and
    # its widget gone, wakes at its floor (a measure every 2 s, a few switches each).
    rates = host_wakeups(s, 10)
    print(f"  plugin hosts at rest: {rates}", flush=True)
    check(rates.get("calculator", 9) <= 0.2 and rates.get("clipboard-history", 9) <= 0.2,
          f"an idle plugin wakes nothing ({rates})")
    check(rates.get("system-monitor", 9) <= 3, f"the system monitor wakes about at its floor ({rates})")

    plugins_kit(s, BAR)
    plugins_mode(s)
    plugins_remap(s)
    plugins_grants(s, BAR)
    plugins_thumbs(s, BAR)
    print("  a plugin arranging the shell:", flush=True)
    plugins_arrange(s, BAR)

    # The look changes under them: nothing of a plugin starts again.
    before = {pid: plugin_state(s, pid).get("pid") for pid in ("system-monitor", "calculator")}
    check(look_order(s, "apply", "victi-classic") == "ok", "Victi Classic applied")
    s.until(lambda: (s.bar_layer() or {}).get("exclusive_zone") == 38, "Classic's bar", timeout=60)
    s.until(lambda: "starting" not in s.msg("status"), "every scene running again", timeout=90)
    s.until(lambda: s.zone(BAR, name="p_hit") is not None, "the indicator in Classic's bar", timeout=30)
    after = {pid: plugin_state(s, pid).get("pid") for pid in ("system-monitor", "calculator")}
    check(before == after, f"no plugin started again with the look ({before} → {after})")
    z = s.zone(BAR, name="p_hit")
    x, y = centre(z["box"], (s.bar_layer()["rect"][0], s.bar_layer()["rect"][1]))
    s.click(x, y)
    s.until(lambda: pop_open(s, "system-monitor"), "its popup under Classic", timeout=20)
    time.sleep(3)
    s.settle()
    s.shot("plugins-popup-classic")
    s.key("Escape")
    s.until(lambda: not pop_open(s), "the popup closed under Classic")
    sampling_shots(s, BAR, "classic")
    s.pointer(SIZE[0] // 2, SIZE[1] // 2)
    s.until(lambda: look_status(s)["state"] == "applied", "Classic's trial to end", timeout=90)
    check(look_order(s, "revert") == "ok", "back to VictiDE's look")
    s.until(lambda: (s.bar_layer() or {}).get("exclusive_zone") == 46, "the islands back", timeout=60)
    s.until(lambda: "starting" not in s.msg("status"), "every scene running", timeout=90)
    print("  Planum under the plugins:", flush=True)
    plugins_planum(s, BAR)

    # A layout: centred-master, metator's, the middle window in the middle.
    check(s.msg("plugin", "enable", "centred-master") == "", "centred-master turned on")
    time.sleep(2)
    for i, colour in enumerate(("2f5f8f", "8f5f2f", "5f8f2f")):
        s.window(f"cm-{i}", colour)
    s.wm_action("set-layout", "centred-master")
    def middle():
        ws = [w for w in s.windows() if w["app_id"].startswith("cm-") and w["visible"]]
        return any(abs(w["rect"][0] + w["rect"][2] / 2 - SIZE[0] / 2) < 24 and w["rect"][2] < SIZE[0] * 0.8 for w in ws)
    s.until(middle, "a window in the middle column (centred-master)", timeout=20)
    s.settle()
    s.shot("plugins-layout")

    # A monitor rule: a window of `cm-rule` opens on the second monitor.
    s.msg("settings", "set", "plugin:monitor-rules:windows", '["cm-rule = HEADLESS-2"]')
    check(s.msg("plugin", "enable", "monitor-rules") == "", "monitor-rules turned on")
    s.debug(f"output-add 1280x720+{SIZE[0]}+0")
    s.until(lambda: len(s.state()["outputs"]) == 2, "a second output")
    time.sleep(2)
    s.window("cm-rule", "6f4f8f")
    s.until(lambda: any(w["app_id"] == "cm-rule" and w["rect"][0] >= SIZE[0] for w in s.windows()),
            "the rule's window on the second monitor", timeout=20)
    check(True, "a monitor rule put its window on HEADLESS-2")
    s.until(lambda: s.zone("victi-bar-HEADLESS-2", name="p_hit") is not None, "the indicator on the second bar too", timeout=30)
    s.shot("plugins-second-output")

    # A plugin that never returns: cut by its time limit, the bar answers.
    check(s.msg("plugin", "enable", "e2e-hang") == "", "the hanging plugin turned on")
    s.until(lambda: plugin_list(s)["e2e-hang"]["state"] == "running", "e2e-hang running", timeout=30)
    s.msg("plugin", "press", "e2e-hang")
    t0 = time.time()
    s.until(lambda: plugin_list(s)["e2e-hang"]["state"] != "running"
            or (plugin_state(s, "e2e-hang").get("last_error") or ""), "the hung call cut", timeout=30)
    took = time.time() - t0
    st = plugin_state(s, "e2e-hang")
    check(took < 15, f"the hung call cut in {took:.1f} s ({st.get('state')}: {st.get('last_error')})")
    t1 = time.time()
    s.msg("status")
    check(time.time() - t1 < 2, "the shell answers while a plugin hangs")
    check(s.zone(BAR, name="clock_hit") is not None, "the bar is drawn")
    s.shot("plugins-hung")

    # All off: nothing of them runs, the shell at rest as before.
    for pid in ("e2e-hang", "e2e-kit", "e2e-grants", "monitor-rules", "centred-master", "clipboard-history", "calculator", "system-monitor"):
        s.msg("plugin", "disable", pid)
    s.until(lambda: plugin_hosts(s) == [], "no plugin process once all are off", timeout=30)
    s.until(lambda: s.zone(BAR, name="p_hit") is None, "no plugin module in the bar", timeout=30)
    # As at the first measure: the test's windows closed, one output.
    for name, p in s.procs:
        if name.startswith("stub-cm-") and p.poll() is None:
            p.terminate()
    s.until(lambda: not any(w["app_id"].startswith("cm-") for w in s.windows()), "the test's windows closed", timeout=20)
    second = [o["name"] for o in s.state()["outputs"] if o["name"] != "HEADLESS-1"]
    for o in second:
        s.debug(f"output-remove {o}")
    s.until(lambda: len(s.state()["outputs"]) == 1, "back to one output", timeout=20)
    s.pointer(SIZE[0] // 2, SIZE[1] // 2)
    # The trial of the look reverted to asks every part once a second: over.
    s.until(lambda: look_status(s)["state"] == "applied", "the look's trial over", timeout=90)
    time.sleep(5)
    # The least of three: a window may hold the bar's minute turning (its
    # digits move, some fifteen frames) and another the last of what the
    # session asked a moment before; what stays is in all three.
    wake1 = min(shell_wakeups(s, 10) for _ in range(3))
    print(f"  at rest with every plugin off again: {wake1:.2f} wake-ups/s", flush=True)
    check(wake1 <= wake0 * 1.3 + 0.5, f"the shell at rest wakes as before ({wake0:.2f}/s → {wake1:.2f}/s)")


# ── Places: what a look's panel and menus show, and where ────────────
# (victi-config's arrange; lib/places.toml, a look's places.toml; victi-session's
# docs/looks.md, "Places and items")

ARRANGE_TOML = """[plugin]
id = "e2e-arrange"
name = "Tidy"
version = "1.0.0"
kind = "shell"
icon = "note"

[requires]
api = 1

[shell]
main = "main.luau"
provides = ["indicator"]

[permissions]
arrange = true

[permissions.why]
arrange = "To show that a plugin may tidy the panel"
"""
ARRANGE_LUAU = """victi.indicator({ icon = "note", text = "tidy" })
victi.on("action", function(id, v)
    if id == "hide" then
        victi.arrange.hide(v, function(r) victi.log("hide " .. v .. " " .. victi.json.encode(r)) end)
    elseif id == "place" then
        local item, place = string.match(v, "^(%S+) (%S+)$")
        victi.arrange.place(item, place, nil, function(r) victi.log("place " .. v .. " " .. victi.json.encode(r)) end)
    elseif id == "protected" then
        local ok, e = pcall(victi.arrange.hide, v)
        victi.log("protected " .. v .. " " .. (if ok then "allowed" else tostring(e)))
    elseif id == "reset" then
        victi.arrange.reset()
    end
end)
"""


def arrange_settings(s, *words):
    """`msg settings WORDS…`: whether it was done, and what was said."""
    r = subprocess.run([s.shell, "msg", "settings", *words], env=s.env, capture_output=True, text=True, timeout=30)
    return r.returncode == 0, (r.stdout + r.stderr).strip()


def fact_is(s, scene, name, value):
    try:
        return float(s.get(scene, name)) == value
    except ValueError:
        return False


def arrangement_in_file(s, look_id):
    """`[look.arrangement.ID]` of the person's victi.toml, as written."""
    import tomllib
    with open(os.path.join(s.config, "victi.toml"), "rb") as f:
        return tomllib.load(f).get("look", {}).get("arrangement", {}).get(look_id, {})


def arrange_page_shot(s, name):
    """Settings on Appearance, at Arrange (found by its words, as a person
    would): a picture place-NAME-settings.png."""
    settings_bin = os.environ.get("VICTI_SETTINGS") or os.path.join(ROOT, "victi-settings", "target", "release", "victi-settings")
    if not os.path.exists(settings_bin):
        print(f"  Settings' Arrange: no picture (no victi-settings at {settings_bin})", flush=True)
        return
    before = window_ids(s, "victi-settings")
    s.spawn(f"arrange-settings-{name}", [settings_bin, "--page", "appearance", "--config-dir", s.config], env=settings_env(s))
    w = new_window(s, "victi-settings", before, f"[{name}] Settings")
    s.wm_action("focus-window", w["id"])
    # Maximized, so the boards fit under the place's row.
    time.sleep(0.5)
    s.wm_action("toggle-maximize")
    time.sleep(1.5)
    s.type("arrange places")
    time.sleep(1)
    s.key("Return")
    time.sleep(1.5)
    # Down to the row under the boards: the boards in view above it.
    for _ in range(2):
        s.key("Down")
        time.sleep(0.4)
    time.sleep(1.5)
    s.settle()
    s.shot(f"place-{name}-settings")
    close_window(s, w)


def arrange_shell_bar(s, name, bar):
    """A look whose bar is VictiDE's (victi, victi-classic): the clock hidden,
    the workspaces moved to the right, the recording indicator refused,
    the session menu's Settings moved to its end; all reset with one order.
    Pictures place-NAME-*.png."""
    s.until(lambda: "starting" not in s.msg("status"), "every scene running", timeout=90)
    rep = json.loads(s.msg("arrange"))
    ids = [p["id"] for p in rep["places"]]
    check({"bar_start", "bar_centre", "bar_end", "bar_plugins", "bar_tray", "session_rows"} <= set(ids),
          f"[{name}] VictiDE's places, with the bar's and the session menu's ({ids})")
    check(set(rep["protected"]) >= {"capture", "screen_sampling", "lock"}, f"[{name}] what is protected is said ({rep['protected']})")
    s.until(lambda: fact_is(s, bar, "arr.clock", 101), f"[{name}] the bar told where its clock is")
    s.settle()
    s.shot(f"place-{name}-0-before")
    arrange_page_shot(s, name)

    # The clock hidden.
    ok, said = arrange_settings(s, "add", "arrange:hidden", "clock")
    check(ok, f"[{name}] msg settings add arrange:hidden clock ({said})")
    s.until(lambda: fact_is(s, bar, "arr.clock", -1), f"[{name}] the bar told its clock is not shown")
    look_id = look_status(s)["id"]
    mine = arrangement_in_file(s, look_id)
    check("clock" in mine.get("hidden", []), f"[{name}] the arrangement is in victi.toml ({look_id}: {mine})")
    time.sleep(1)
    s.settle()
    s.shot(f"place-{name}-1-clock-hidden")

    # The workspaces to the right end's start.
    ok, said = arrange_settings(s, "add", "arrange:bar_end", "workspaces", "0")
    check(ok, f"[{name}] the workspaces moved ({said})")
    s.until(lambda: fact_is(s, bar, "arr.workspaces", 200), f"[{name}] the bar told the workspaces are at its right")
    z = s.still_zone(bar, label="Workspaces")
    check(z is not None and z["box"][0] > SIZE[0] // 2, f"[{name}] the workspaces drawn at the right ({z and z['box']})")
    s.settle()
    s.shot(f"place-{name}-2-pager-moved")

    # What VictiDE protects.
    ok, said = arrange_settings(s, "add", "arrange:hidden", "capture")
    check(not ok and "cannot be hidden" in said, f"[{name}] the recording indicator cannot be hidden ({said})")

    # The session menu: Settings at its end, Hibernate not shown.
    ok, said = arrange_settings(s, "add", "arrange:session_rows", "settings")
    check(ok, f"[{name}] Settings moved in the session menu ({said})")
    s.msg("session")
    s.keyboard_on(MENU, f"[{name}] the session menu")
    s.until(lambda: s.zone(MENU, label="Settings") is not None and s.zone(MENU, label="Power off") is not None,
            f"[{name}] its tiles")
    s.until(lambda: s.zone(MENU, label="Settings")["box"][0] > s.zone(MENU, label="Power off")["box"][0],
            f"[{name}] Settings after Power off")
    time.sleep(0.8)
    s.settle()
    s.shot(f"place-{name}-3-session-menu")
    s.key("Escape")
    s.until(lambda: s.layer(MENU) is None, f"[{name}] the session menu closed")

    # One order puts it all back.
    s.msg("arrange", "reset")
    s.until(lambda: fact_is(s, bar, "arr.clock", 101) and fact_is(s, bar, "arr.workspaces", 0),
            f"[{name}] the bar as it comes after a reset")
    check(arrangement_in_file(s, look_id) == {}, f"[{name}] the reset leaves no arrangement in victi.toml")
    time.sleep(1)
    s.settle()
    s.shot(f"place-{name}-4-reset")


def arrange_planum(s, bar1, shot):
    """Planum's places (looks/victi-planum/places.toml): the clock hidden,
    the pager moved to the end, Lock and Log out on the menu's foot, a
    desktop menu row added; Settings' Arrange; reset."""
    rep = json.loads(s.msg("arrange"))
    ids = [p["id"] for p in rep["places"]]
    check({"panel_start", "panel_end", "panel_status", "panel_tray", "menu_footer", "menu_more", "desktop_menu",
           "session_rows"} <= set(ids), f"Planum's places, and VictiDE's session menu's ({ids})")
    check(not any(i.startswith("bar_") for i in ids), f"none of VictiDE's bar's places under Planum ({ids})")
    s.until(lambda: fact_is(s, bar1, "arr.clock", 202), "Planum's panel told where its clock is")
    shot("20-arrange-before")
    arrange_page_shot(s, "planum")
    ok, said = arrange_settings(s, "add", "arrange:hidden", "clock")
    check(ok, f"Planum's clock hidden ({said})")
    s.until(lambda: fact_is(s, bar1, "arr.clock", -1), "the panel told its clock is not shown")
    s.until(lambda: s.zone(bar1, name="clock_hit") is None, "no clock on the panel")
    time.sleep(0.8)
    shot("21-arrange-clock-hidden")
    ok, said = arrange_settings(s, "add", "arrange:panel_end", "pager", "0")
    check(ok, f"Planum's pager to the end ({said})")
    s.until(lambda: fact_is(s, bar1, "arr.pager", 200), "the panel told its pager is at the end")
    # Its first cell (said "Workspace 1, empty" while it is the only one).
    z = s.still_zone(bar1, name="ws_hit")
    check(z is not None and z["box"][0] > SIZE[0] // 2, f"the pager drawn at the panel's end ({z and z['box']})")
    time.sleep(0.8)
    shot("22-arrange-pager-moved")
    # Lock and Log out on the foot, Sleep behind More.
    for words in (("add", "arrange:menu_footer", "menu_lock", "0"), ("add", "arrange:menu_footer", "menu_logout", "1"),
                  ("add", "arrange:menu_more", "menu_sleep")):
        ok, said = arrange_settings(s, *words)
        check(ok, f"msg settings {' '.join(words)} ({said})")
    s.click(*centre(s.zone(bar1, label="Applications")["box"], (s.layer(bar1)["rect"][0], s.layer(bar1)["rect"][1])))
    s.until(lambda: s.get(bar1, "pop") == "menu", "the menu open")
    s.until(lambda: s.zone(bar1, label="Lock") is not None, "Lock on the menu's foot")
    time.sleep(1)
    shot("23-arrange-menu-foot")
    s.key("Escape")
    s.until(lambda: s.get(bar1, "pop") == "none", "the menu closed")
    # The recording indicator is VictiDE's to keep.
    ok, said = arrange_settings(s, "add", "arrange:hidden", "capture")
    check(not ok and "cannot be hidden" in said, f"Planum's recording indicator cannot be hidden ({said})")
    s.msg("arrange", "reset")
    s.until(lambda: fact_is(s, bar1, "arr.clock", 202) and fact_is(s, bar1, "arr.pager", 1), "Planum's panel as it comes")
    time.sleep(0.8)
    shot("24-arrange-reset")


def plugins_arrange(s, BAR):
    """A plugin granted "arrange the shell": its consent said loudly; it
    hides the clock and moves the workspaces (said in Settings as its own);
    the person's choice wins; what VictiDE protects is refused to it; its
    changes undone when it is turned off."""
    info = json.loads(subprocess.run([s.victi_plugin, "info", "e2e-arrange", "--json"], env=s.env,
                                     capture_output=True, text=True, timeout=20).stdout)
    check(any("CAN HIDE, MOVE AND ADD THINGS IN YOUR PANEL AND MENUS" in p["what"] for p in info["permissions"]),
          "arranging the shell is asked for in capitals")
    check(s.msg("plugin", "enable", "e2e-arrange") == "", "e2e-arrange turned on")
    s.until(lambda: plugin_list(s)["e2e-arrange"]["state"] == "running", "e2e-arrange running", timeout=30)
    log_path = os.path.join(s.out, "shell.log")

    def said(prefix):
        with open(log_path, errors="replace") as f:
            lines = [l.split("plugin e2e-arrange: ", 1)[1].strip() for l in f if "plugin e2e-arrange: " in l]
        return [l[len(prefix):].strip() for l in lines if l.startswith(prefix)]

    s.settle()
    s.shot("place-plugin-0-before")
    s.msg("plugin", "action", "e2e-arrange", "hide", "clock")
    s.until(lambda: fact_is(s, BAR, "arr.clock", -1), "the plugin hid the clock")
    s.msg("plugin", "action", "e2e-arrange", "place", "workspaces bar_end")
    s.until(lambda: float(s.get(BAR, "arr.workspaces") or 0) >= 200, "the plugin moved the workspaces")
    hidden = json.loads(s.msg("settings", "get", "arrange:hidden"))
    helps = [i.get("help") for i in hidden.get("items", []) if i.get("value") == "clock"]
    check(helps == ["Moved by Tidy"], f"Settings says who hid the clock ({helps})")
    rep = json.loads(s.msg("arrange"))
    check(any(h["item"] == "clock" and h["by"].get("plugin") == "e2e-arrange" for h in rep["hidden"]),
          "the shell says the plugin hid it")
    time.sleep(1)
    s.settle()
    s.shot("place-plugin-1-rearranged")
    # What VictiDE protects: refused in the plugin itself.
    s.msg("plugin", "action", "e2e-arrange", "protected", "capture")
    s.until(lambda: said("protected capture"), "the plugin's word on the recording indicator", timeout=15)
    check("no plugin may hide or move it" in said("protected capture")[-1], f"refused to the plugin ({said('protected capture')[-1]})")
    s.msg("plugin", "action", "e2e-arrange", "protected", "lock")
    s.until(lambda: said("protected lock"), "the plugin's word on Lock", timeout=15)
    check("no plugin may hide or move it" in said("protected lock")[-1], f"Lock refused to the plugin ({said('protected lock')[-1]})")
    # The person's choice wins: the workspaces back at the left.
    ok, words = arrange_settings(s, "add", "arrange:bar_start", "workspaces", "0")
    check(ok, f"the person puts the workspaces back ({words})")
    s.until(lambda: fact_is(s, BAR, "arr.workspaces", 0), "the person's choice over the plugin's")
    # Turned off: its changes go, the person's stay.
    check(s.msg("plugin", "disable", "e2e-arrange") == "", "e2e-arrange turned off")
    s.until(lambda: fact_is(s, BAR, "arr.clock", 101), "the clock back once the plugin is off")
    rep = json.loads(s.msg("arrange"))
    check(not any(h["by"].get("plugin") == "e2e-arrange" for h in rep["hidden"]), "nothing left of the plugin's")
    time.sleep(1)
    s.settle()
    s.shot("place-plugin-2-undone")
    s.msg("arrange", "reset")


def foot_zones(s, bar1):
    """The zones of the buttons along Planum's menu's foot."""
    out = []

    def walk(nodes):
        for n in nodes:
            if n.get("name", "").startswith("f_hit") and n.get("role") != "text":
                out.append(n)
            walk(n.get("children", []))
    for p in s.describe(bar1):
        walk(p.get("nodes", []))
    return out


def plugin_in_planum_foot(s, bar1, plugin):
    """Under Planum: a plugin's indicator added to the application menu's
    foot (as a person does from Settings), shown there beside the session's
    buttons, then taken out again."""
    s.until(lambda: s.layer(bar1) is not None, "Planum's panel on the screen", timeout=30)
    lx, ly = s.layer(bar1)["rect"][0], s.layer(bar1)["rect"][1]

    def open_menu():
        s.click(*centre(s.zone(bar1, label="Applications")["box"], (lx, ly)))
        s.until(lambda: s.get(bar1, "pop") == "menu", "the menu open")
        time.sleep(1)
        s.settle()
    open_menu()
    before = len(foot_zones(s, bar1))
    s.shot("place-planum-foot-0")
    s.key("Escape")
    ok, said = arrange_settings(s, "add", "arrange:menu_footer", f"plugin:{plugin}")
    check(ok, f"{plugin}'s indicator added to the menu's foot ({said})")
    open_menu()
    s.until(lambda: len(foot_zones(s, bar1)) == before + 1,
            f"{plugin}'s indicator on the menu's foot ({before} buttons before)")
    labels = [z.get("label") for z in foot_zones(s, bar1)]
    check(labels[-1] not in ("Sleep", "Restart", "Shut down"), f"the foot ends with the plugin's indicator ({labels})")
    s.shot("place-planum-foot-1")
    s.key("Escape")
    s.msg("arrange", "reset")
    open_menu()
    s.until(lambda: len(foot_zones(s, bar1)) == before, "the foot as Planum has it again")
    s.key("Escape")


def planum_plugin_popup(s, BAR, plugin):
    """A plugin's indicator pressed on Planum's panel: its popup is
    VictiDE's on-demand plugpop, at the indicator and above the panel, in
    Planum's popup frame (`popup_flat`); Escape closes it, a press on the
    indicator opens it again and a second one closes it. Picture
    place-planum-plugpop.png."""
    POP = "victi-plugpop"
    W, H = SIZE

    def indicator():
        def walk(nodes):
            for n in nodes:
                if n.get("name", "").startswith("ind_hit") and "lipboard" in (n.get("label") or ""):
                    yield n
                yield from walk(n.get("children", []))
        for p in s.describe(BAR):
            for n in walk(p.get("nodes", [])):
                return n
        return None
    s.until(lambda: indicator() is not None, "the plugin's indicator on Planum's panel", timeout=30)
    lr = s.layer(BAR)["rect"]
    z = indicator()
    at = centre(z["box"], (lr[0], lr[1]))
    s.click(*at)
    s.until(lambda: s.layer(POP) is not None and s.get(POP, "pop.key") == plugin and s.get(POP, "shown") == "true",
            "its popup open (plugpop)", timeout=60)
    # Where it is once its rows are laid out (its height follows them).
    time.sleep(1.5)
    s.settle()
    x, y = float(s.get(POP, "pop.x")), float(s.get(POP, "pop.y"))
    w, h = float(s.get(POP, "pop.w")), float(s.get(POP, "pop.h"))
    check(abs(x + w / 2 - at[0]) < 2 or x <= 8 + 1 or x + w >= W - 8 - 1,
          f"at the indicator ({x:.0f}+{w:.0f}/2 against {at[0]:.0f})")
    ez = s.layer(BAR).get("exclusive_zone") or 0
    check(y + h <= H - ez + 1, f"above Planum's panel ({y:.0f}+{h:.0f} <= {H - ez})")
    whole = s.shot("place-planum-plugpop")
    from PIL import Image
    with Image.open(whole) as im:
        x0, y0 = int(max(x - 24, 0)), int(max(y - 24, 0))
        im.convert("RGB").crop((x0, y0, min(W, x0 + int(w + 48)), H)).save(
            os.path.join(s.out, "place-planum-plugpop-crop.png"))
    s.key("Escape")
    s.until(lambda: s.get(POP, "shown") == "false", "Escape closed it")
    s.click(*at)
    s.until(lambda: s.get(POP, "shown") == "true", "opened again from its indicator")
    s.click(*at)
    s.until(lambda: s.get(POP, "shown") == "false", "a second press closed it")


def plugins_planum(s, BAR):
    """Planum under the plugins: an indicator of theirs added to its menu's
    foot (places), and pressed on its panel."""
    victi_look = os.environ.get("VICTI_LOOK") or os.path.join(ROOT, "victi-session", "look", "target", "release", "victi-look")
    if not os.path.exists(victi_look):
        print(f"  Planum: skipped (no victi-look at {victi_look})", flush=True)
        return
    r = subprocess.run([victi_look, "approve", PLANUM], env=s.env, capture_output=True, text=True, timeout=60)
    check(r.returncode == 0, f"victi-look approve {PLANUM} ({r.stdout.strip()} {r.stderr.strip()})")
    # A look is not applied over one on trial.
    s.until(lambda: look_status(s)["state"] == "applied", "the look before applied", timeout=90)
    check(look_order(s, "apply", PLANUM) == "ok", "Planum applied under the plugins")
    s.until(lambda: s.zone(BAR, label="Applications") is not None, "Planum's panel", timeout=90)
    s.until(lambda: "starting" not in s.msg("status"), "every scene running", timeout=90)
    plugin_in_planum_foot(s, BAR, "clipboard-history")
    planum_plugin_popup(s, BAR, "clipboard-history")
    # The screen-sampling item among its indicators.
    sampling_shots(s, BAR, "planum", planum=True)
    s.pointer(SIZE[0] // 2, SIZE[1] // 2)
    s.until(lambda: look_status(s)["state"] == "applied", "Planum's trial to end", timeout=90)
    check(look_order(s, "revert") == "ok", "back to VictiDE's look")
    s.until(lambda: (s.bar_layer() or {}).get("exclusive_zone") == 46, "the islands back", timeout=60)
    s.until(lambda: "starting" not in s.msg("status"), "every scene running", timeout=90)


def set_look_id(text, look_id):
    """victi.toml's text with `[look] id` set to `look_id`."""
    m = re.search(r'(?ms)^\[look\]\n(.*?)(?=^\[|\Z)', text)
    if not m:
        return text + f'\n[look]\nid = "{look_id}"\n'
    body = m.group(1)
    if re.search(r'(?m)^id = ', body):
        body = re.sub(r'(?m)^id = .*$', f'id = "{look_id}"', body, count=1)
    else:
        body = f'id = "{look_id}"\n' + body
    return text[:m.start(1)] + body + text[m.end(1):]


def derived_planum(s, bar1, shot):
    """A derived look (docs/looks.md, §11): victi-session's example, Planum
    with its panel at the top and a clock of its own, checked, packed,
    installed and approved (its component), applied over Planum, then
    reverted; then a package of it whose clock is for another version of
    Planum's extension point: refused at the start of a session, Planum in
    its place, the person told once. Pictures place-derived-*.png."""
    W, H = SIZE
    example = os.path.join(ROOT, "victi-session", "docs", "examples", "planum-top")
    if not os.path.isdir(example):
        print(f"  derived look: skipped (no {example})", flush=True)
        return
    vl = os.environ.get("VICTI_LOOK") or os.path.join(ROOT, "victi-session", "look", "target", "release", "victi-look")
    r = subprocess.run([vl, "check", example, "--scaena", s.scaena, "--scenes", REPO, "--json"], env=s.env,
                       capture_output=True, text=True, timeout=180)
    check(r.returncode == 0, f"victi-look check of the example ({(r.stderr or r.stdout).strip()[-300:]})")
    pkg = os.path.join(s.rt, "planum-top.victilook")
    r = subprocess.run([vl, "pack", example, "-o", pkg], env=s.env, capture_output=True, text=True, timeout=120)
    check(r.returncode == 0, f"victi-look pack of the example ({r.stderr.strip()[-200:]})")
    r = subprocess.run([vl, "install", pkg, "--yes"], env=s.env, capture_output=True, text=True, timeout=120)
    check(r.returncode == 0, f"victi-look install ({(r.stdout + r.stderr).strip()[-300:]})")
    check("draws its base's clock its own way" in r.stdout, f"what it asks is its component ({r.stdout.strip()[-300:]})")
    r = subprocess.run([vl, "info", "planum-top", "--json"], env=s.env, capture_output=True, text=True, timeout=60)
    check(r.returncode == 0 and "victi-planum" in r.stdout, f"victi-look info says its base ({r.stdout.strip()[:300]})")
    r = subprocess.run([vl, "approve", "planum-top"], env=s.env, capture_output=True, text=True, timeout=60)
    check(r.returncode == 0, f"victi-look approve planum-top ({(r.stdout + r.stderr).strip()})")
    s.debug(f"screenshot {os.path.join(s.out, 'place-derived-0.png')} HEADLESS-1")
    check(look_order(s, "apply", "planum-top") == "ok", "the derived look applied")
    s.until(lambda: look_status(s)["id"] == "planum-top", "it is the look in use", timeout=60)
    s.until(lambda: s.get(bar1, "pl_edge") == "top", "its panel at the top (Planum's option, its default)", timeout=90)
    s.until(lambda: "starting" not in s.msg("status"), "every scene running", timeout=90)
    rep = json.loads(s.msg("arrange"))
    end = [p for p in rep.get("places", []) if p.get("id") == "panel_end"]
    check(end and [i.get("item") for i in end[0].get("items", [])] == ["tray", "status", "clock"],
          f"its default arrangement: no desktop strip at the end ({end[:1]})")
    check(s.zone(bar1, name="clock_hit") is not None, "the clock's zone, Planum's")
    time.sleep(2)
    s.settle()
    s.debug(f"screenshot {os.path.join(s.out, 'place-derived-1.png')} HEADLESS-1")
    lr = s.layer(bar1)["rect"]
    z = s.zone(bar1, name="clock_hit")
    if z:
        from PIL import Image
        x, y, w, h = z["box"]
        x0, y0 = max(0, int(lr[0] + x - 40)), max(0, int(lr[1] + y))
        with Image.open(os.path.join(s.out, "place-derived-1.png")) as im:
            im.convert("RGB").crop((x0, y0, min(W, x0 + int(w + 80)), min(H, y0 + int(h)))).save(
                os.path.join(s.out, "place-derived-clock.png"))
    tree = look_status(s).get("tree") or ""
    with open(os.path.join(example, "components", "clock.scn")) as f:
        mine = f.read()
    try:
        with open(os.path.join(tree, "bar", "ext", "clock.scn")) as f:
            put = f.read()
    except OSError as e:
        put = str(e)
    check(put == mine, f"its clock put over Planum's extension point in the look's tree ({tree})")
    with open(os.path.join(ROOT, "victi-shell", "looks", "victi-planum", "bar", "ext", "clock.scn")) as f:
        check(f.read() != mine, "Planum's own file untouched")
    s.pointer(W // 2, H // 2)
    s.until(lambda: look_status(s)["state"] == "applied", "its trial to end", timeout=90)
    check(look_order(s, "revert") == "ok", "reverted")
    s.until(lambda: look_status(s)["id"] == PLANUM, "Planum back", timeout=60)
    s.until(lambda: s.get(bar1, "pl_edge") == "bottom", "its panel at the bottom again", timeout=90)
    s.until(lambda: "starting" not in s.msg("status"), "every scene running", timeout=90)

    # A package whose clock was written for version 2 of the point, applied
    # by victi.toml at the next start: refused, Planum in its place, told.
    other = os.path.join(s.rt, "planum-top-2")
    shutil.rmtree(other, ignore_errors=True)
    shutil.copytree(example, other)
    with open(os.path.join(other, "look.toml")) as f:
        t = f.read()
    t = t.replace('version = "1.0.0"', 'version = "1.1.0"', 1).replace("[components.clock]\nversion = 1", "[components.clock]\nversion = 2")
    with open(os.path.join(other, "look.toml"), "w") as f:
        f.write(t)
    pkg2 = os.path.join(s.rt, "planum-top-1.1.victilook")
    r = subprocess.run([vl, "pack", other, "-o", pkg2], env=s.env, capture_output=True, text=True, timeout=120)
    check(r.returncode == 0, f"the other package packed ({r.stderr.strip()[-200:]})")
    r = subprocess.run([vl, "check", other, "--json"], env=s.env, capture_output=True, text=True, timeout=120)
    check(r.returncode != 0 and "version 2" in r.stderr, f"victi-look check says its version ({r.stderr.strip()[-300:]})")
    r = subprocess.run([vl, "install", pkg2, "--yes"], env=s.env, capture_output=True, text=True, timeout=120)
    check(r.returncode == 0, f"installed all the same ({(r.stdout + r.stderr).strip()[-200:]})")
    subprocess.run([vl, "approve", "planum-top"], env=s.env, capture_output=True, text=True, timeout=60)
    with open(os.path.join(s.config, "victi.toml")) as f:
        vt = f.read()
    vt = set_look_id(vt, "planum-top")
    with open(os.path.join(s.config, "victi.toml"), "w") as f:
        f.write(vt)
    s.msg("notifications", "clear")
    supervisor_again(s, "derived-2")
    s.until(lambda: look_status(s)["state"] == "refused", "the derived look refused", timeout=90)
    st = look_status(s)
    check(st["id"] == PLANUM, f"Planum in its place ({st['id']})")
    check("version 2" in (st.get("reason") or "") and "Planum 1.0.0" in (st.get("reason") or ""),
          f"msg look status says why ({st.get('reason')})")
    s.until(lambda: s.layer("victi-notifications") is not None, "a notification saying so", timeout=90)
    time.sleep(4)
    s.settle()
    s.shot("place-derived-refused")
    s.msg("notifications", "clear")
    s.until(lambda: s.layer("victi-notifications") is None, "the notice put away", timeout=30)
    with open(os.path.join(s.config, "victi.toml")) as f:
        vt = f.read()
    with open(os.path.join(s.config, "victi.toml"), "w") as f:
        f.write(set_look_id(vt, PLANUM))
    s.until(lambda: look_status(s)["state"] == "applied", "Planum as the look again", timeout=90)
    r = subprocess.run([vl, "remove", "planum-top"], env=s.env, capture_output=True, text=True, timeout=60)
    check(r.returncode == 0, f"the derived look removed ({(r.stdout + r.stderr).strip()})")


def look_status(s):
    return json.loads(s.msg("look", "status"))


def frames_at_rest(s, seconds=2.0):
    """Frames limen drew a second over `seconds`, not across the turn of a
    minute: a bar's clock draws its new minute then (a run measured 1.9
    frames/s over the two seconds before 11:22:00, the clock's digits)."""
    into = time.time() % 60
    if into > 60 - seconds - 0.5:
        time.sleep(60 - into + 2.0)
    a, t0 = s.state()["frames"], time.monotonic()
    time.sleep(seconds)
    return (s.state()["frames"] - a) / (time.monotonic() - t0)


def workspace_switch(s, label, down, up):
    """Switching workspace is one transition (metator, `[motion] workspace`
    of limen.toml): every frame limen draws while the shown workspace goes
    down shows, down the window's middle column, the window that leaves
    and the one that comes at once, a constant distance apart (one sheet),
    then the one that came alone; at rest limen draws nothing. `down` and
    `up` switch (metator's socket, or the look's own way). A look whose
    bar draws at rest (a clock with seconds, a meter) is held to what it
    draws before the switch."""
    from PIL import Image
    A, B = (0xa3, 0xf0, 0x5a), (0x5a, 0x7f, 0xf0)
    a, b = f"ws-{label}-a", f"ws-{label}-b"

    def shown(app):
        return any(w["app_id"] == app and w["visible"] for w in s.windows())
    s.window(a, "a3f05a")
    down()
    s.until(lambda: not shown(a), f"{label}: the empty workspace below")
    s.window(b, "5a7ff0")
    up()
    s.until(lambda: shown(a), f"{label}: back up")
    s.settle()
    time.sleep(1)
    s.settle()
    win = next(w for w in s.windows() if w["app_id"] == a)["rect"]
    # The output the window is on (where the switch is): its frames.
    cx, cy = win[0] + win[2] // 2, win[1] + win[3] // 2
    out = next(o for o in s.state()["outputs"]
               if o["rect"][0] <= cx < o["rect"][0] + o["rect"][2] and o["rect"][1] <= cy < o["rect"][1] + o["rect"][3])
    output = out["name"]
    x = int((cx - out["rect"][0]) * out.get("scale", 1))
    before = frames_at_rest(s)
    s.debug("record-frames")
    try:
        t0 = time.monotonic()
        down()
        s.until(lambda: not shown(a), f"{label}: the switch down")
        s.settle()
        took = time.monotonic() - t0
        time.sleep(0.5)
        s.settle()
        d = os.path.join(s.out, f"switch-{label}")
        got = s.debug(f"recorded-frames {d}")
    finally:
        # limen reads back and keeps every frame while recording: left on,
        # it kept every frame of the rest of the run (17 GiB once).
        s.debug("record-frames off")
    check(got.get("dropped", 0) == 0, f"{label}: every frame of the switch kept ({got.get('dropped')} dropped)")
    frames = [f for f in got["frames"] if f.get("output", output) == output]
    both, gaps, last = 0, [], None
    for f in frames:
        with Image.open(f["path"]) as im:
            col = list(im.convert("RGB").crop((x, 0, x + 1, im.height)).getdata())
            im_h = im.height
        ra = [y for y, p in enumerate(col) if near(p, A, 4)]
        rb = [y for y, p in enumerate(col) if near(p, B, 4)]
        if ra and rb:
            both += 1
            # Measured where neither edge can be under the bar or a dock.
            if 120 <= ra[-1] < im_h - 160 and 120 <= rb[0] < im_h - 160:
                gaps.append(rb[0] - ra[-1])
        last = (ra, rb)
    print(f"  {label}: {len(frames)} frames of {output} in {took:.2f} s ({len(frames) / max(took, 0.01):.0f}/s), "
          f"{both} with both workspaces, gaps {sorted(set(gaps))}", flush=True)
    check(both > 0, f"{label}: frames on the way show both workspaces")
    check(not gaps or max(gaps) - min(gaps) <= 3, f"{label}: the two workspaces move as one ({sorted(set(gaps))})")
    check(last is not None and not last[0] and last[1], f"{label}: the last frame shows the new workspace alone")
    rate = frames_at_rest(s)
    print(f"  {label}: {rate:.2f} frames/s at rest ({before:.2f} before the switch)", flush=True)
    check(rate < before + 1.0, f"{label}: nothing more drawn at rest than before ({before:.2f} → {rate:.2f} frames/s)")
    for name, p in s.procs:
        if name in (f"stub-{a}", f"stub-{b}") and p.poll() is None:
            p.terminate()
    s.until(lambda: not any(w["app_id"] in (a, b) for w in s.windows()), f"{label}: its windows closed")


def look_order(s, *words):
    """`msg look …` that may check a whole look first (every scene: seconds)."""
    r = subprocess.run([s.shell, "msg", "look", *words], env=s.env, capture_output=True, text=True, timeout=180)
    if r.returncode != 0:
        raise Failure(f"victi-shell msg look {' '.join(words)}: {r.stderr.strip()}")
    return r.stdout.strip()


PREVIEW_LOOKS = ("victi", "victi-classic")


def previews(s):
    """Each shipped look applied, a window and the calendar open, in the dark
    and the light scheme: preview-ID-SCHEME.png (tests/e2e/render-previews)."""
    BAR = "victi-bar-HEADLESS-1"
    s.until(lambda: "starting" not in s.msg("status"), "every scene running", timeout=90)
    s.window("editor", "1e2127")
    for look in PREVIEW_LOOKS:
        if look_status(s)["id"] != look:
            out = look_order(s, "apply", look)
            check(out == "ok", f"msg look apply {look} ({out})")
            s.until(lambda: look_status(s)["state"] == "applied", f"{look} applied", timeout=120)
            s.until(lambda: "starting" not in s.msg("status"), "every scene running again", timeout=90)
        for scheme in ("dark", "light"):
            s.write_config("victi.toml", f"version = 1\n[look]\nid = \"{look}\"\n[appearance]\nscheme = \"{scheme}\"\n")
            time.sleep(2.5)
            s.click(*centre(s.zone(BAR, name="clock_hit")["box"]))
            s.until(lambda: s.get(BAR, "cal_open") == "true", "the calendar")
            s.pointer(SIZE[0] // 2, SIZE[1] * 3 // 4)
            time.sleep(1.5)
            s.settle()
            s.shot(f"preview-{look}-{scheme}")
            s.click(*centre(s.zone(BAR, name="clock_hit")["box"]))
            s.until(lambda: s.get(BAR, "cal_open") == "false", "the calendar to close")
            print(f"  {look}, {scheme}: preview-{look}-{scheme}.png", flush=True)


def looks(s):
    """Victi Classic applied live: the bar's room and corner change as its
    tokens say, the dialogs stay VictiDE's in its colours, nothing wakes
    more at rest; reverted; a look whose bar keeps failing turned back."""
    BAR = "victi-bar-HEADLESS-1"
    s.until(lambda: "starting" not in s.msg("status"), "every scene running", timeout=90)
    st = look_status(s)
    check(st["id"] == "victi" and st["state"] == "applied", f"VictiDE's own look at the start ({st})")
    ids = [l["id"] for l in json.loads(s.msg("look", "list"))]
    check("victi" in ids and "victi-classic" in ids, f"the two shipped looks are listed ({ids})")
    bar = s.bar_layer()
    check(bar["exclusive_zone"] == 46, f"the islands keep 46 px ({bar['exclusive_zone']})")
    s.until(lambda: s.layer(WALL) is not None, "the wallpaper")
    s.pointer(SIZE[0] // 2, SIZE[1] // 2)
    time.sleep(3)
    s.settle()
    before = s.shot("looks-victi")
    corner0, below0 = s.pixel(before, 3, 3), s.pixel(before, 3, 60)
    wake0 = shell_wakeups(s, 10)

    out = look_order(s, "apply", "victi-classic")
    check(out == "ok", f"msg look apply victi-classic ({out})")
    st = look_status(s)
    check(st["id"] == "victi-classic" and st["state"] in ("trial", "applied"), f"Victi Classic on trial ({st})")
    with open(os.path.join(s.config, "victi.toml")) as f:
        check('id = "victi-classic"' in f.read(), "victi.toml names the look")
    s.until(lambda: (s.bar_layer() or {}).get("exclusive_zone") == 38,
            "the bar to keep 38 px: its 30 px islands and Classic's 4 px gaps", timeout=60)
    s.until(lambda: "starting" not in s.msg("status"), "every scene running again", timeout=90)
    s.until(lambda: look_status(s)["state"] == "applied", "the trial to end", timeout=90)
    tree = look_status(s)["tree"]
    with open(os.path.join(tree, "lib", "tokens.scn")) as f:
        tokens = f.read()
    check("let bar_strip         = 1" in tokens and "let radius_island = 4" in tokens,
          "the look's tree has Classic's tokens")
    # The polkit and network dialogs are VictiDE's own scenes, from the tree (its colours).
    status = s.msg("status")
    for part, file in (("polkit", "polkit/polkit.scn"), ("netagent", "netagent/netagent.scn")):
        line = next((l for l in status.splitlines() if l.startswith(part + ":")), "")
        if not line:
            continue
        with open(os.path.join(REPO, file)) as f:
            own = f.read()
        with open(os.path.join(tree, file)) as f:
            check(f.read() == own, f"the {part} dialog is VictiDE's own scene, unchanged")
    s.pointer(SIZE[0] // 2 + 7, SIZE[1] // 2)
    time.sleep(3)
    s.settle()
    after = s.shot("looks-classic")
    corner1, below1 = s.pixel(after, 3, 3), s.pixel(after, 3, 60)
    check(corner1 != corner0, f"Classic's strip of glass covers the bar's corner ({corner0} → {corner1})")
    check(max(abs(a - b) for a, b in zip(below0, below1)) <= 6,
          f"below the bar the wallpaper is as it was ({below0} → {below1})")
    # Every scene started again with the look: what settles after a start
    # (a host's first look at its scenes, the apps' first index) is let
    # pass; the quietest of three spells is what the look costs at rest.
    wake1 = min(shell_wakeups(s, 10) for _ in range(3))
    check(wake1 <= wake0 * 1.5 + 1.0, f"the shell at rest wakes as often with the look ({wake0:.1f}/s → {wake1:.1f}/s)")

    # Applied over itself: revert still means before it was first applied.
    check(look_order(s, "apply", "victi-classic") == "ok", "Victi Classic applied over itself")
    s.until(lambda: look_status(s)["state"] == "applied", "the second trial to end", timeout=90)
    st = look_status(s)
    check(st["id"] == "victi-classic" and st["previous"] == "victi",
          f"revert still goes back to VictiDE's own look ({st})")

    out = look_order(s, "revert")
    check(out == "ok", f"msg look revert ({out})")
    s.until(lambda: (s.bar_layer() or {}).get("exclusive_zone") == 46, "the islands back, keeping 46 px", timeout=60)
    s.until(lambda: look_status(s)["state"] == "applied", "VictiDE's own look applied again", timeout=90)
    check(look_status(s)["id"] == "victi", "reverted to VictiDE's own look")
    st = look_status(s)
    check(st["previous"] == "victi-classic", f"and revert would go back to Classic ({st})")

    # A look whose bar keeps failing in its first minute is turned back,
    # and the person is told why (the host's fault injection stands in for a
    # bar that crashes).
    s.until(lambda: "starting" not in s.msg("status"), "every scene running", timeout=90)
    check(look_order(s, "apply", "victi-classic") == "ok", "Victi Classic applied again")
    s.until(lambda: (s.bar_layer() or {}).get("exclusive_zone") == 38, "Classic's bar", timeout=60)
    for _ in range(4):
        s.until(lambda: gen_of(s, "bar:HEADLESS-1") is not None, "the bar running", timeout=30)
        s.say(BAR, "fault render")
        time.sleep(1.5)
    s.until(lambda: look_status(s)["state"] == "turned-back", "the look to be turned back", timeout=60)
    st = look_status(s)
    check(st["id"] == "victi" and "kept stopping" in (st.get("reason") or ""), f"turned back to VictiDE's own, saying why ({st})")
    with open(os.path.join(s.config, "victi.toml")) as f:
        check('id = "victi"' in f.read(), "victi.toml names VictiDE's own look again")
    s.until(lambda: s.layer("victi-notifications") is not None, "a notification saying the look was turned back")
    s.until(lambda: (s.bar_layer() or {}).get("exclusive_zone") == 46, "the islands back", timeout=60)
    print("looks: passed", flush=True)


# ── Planum: the classic desktop VictiDE ships (looks/victi-planum) ──────

PLANUM = "victi-planum"


def planum_rates(s, seconds):
    """limen's `rates` from two readings of `wakes`: frames shown a second
    on each output, and the commits a second of every client together."""
    a = s.debug("wakes")
    t0 = time.time()
    time.sleep(seconds)
    b = s.debug("wakes")
    dt = time.time() - t0

    def per_s(new, old):
        return max(0, (new or 0) - (old or 0)) / dt
    frames = {o["name"]: per_s(o.get("frames"), next((p.get("frames") for p in a.get("outputs", []) if p["name"] == o["name"]), 0))
              for o in b.get("outputs", [])}
    commits = sum(per_s(c.get("commits"), next((p.get("commits") for p in a.get("clients", []) if p["id"] == c["id"]), c.get("commits")))
                  for c in b.get("clients", []))
    return frames, commits


def look_planum(s):
    """Planum applied live on two outputs of different sizes and scales:
    its panel on each (44 px along the bottom), the application menu (from
    its button and from the launcher's key) starting a program on the
    output it was opened on, a task button that comes, activates, minimises
    and closes its window, a tray item's menu, every indicator's card and
    the calendar, a notification at the bottom right and the centre with
    its history, do not disturb on the bell, Alt+Tab, the light scheme;
    nothing moving at rest; reverted. Pictures planum-*.png."""
    W, H = SIZE
    first = "HEADLESS-1"
    bar1 = f"victi-bar-{first}"
    # victi-look approves what the look asks (victi-session's build, or
    # VICTI_LOOK): without it, nothing to approve with.
    victi_look = os.environ.get("VICTI_LOOK") or os.path.join(ROOT, "victi-session", "look", "target", "release", "victi-look")
    if not os.path.exists(victi_look):
        skipped("look planum", f"no victi-look at {victi_look}: build it, or set VICTI_LOOK")
        return
    s.until(lambda: "starting" not in s.msg("status"), "every scene running", timeout=90)
    if len(s.state()["outputs"]) < 2:
        s.debug(f"output-add 1600x1000@1.25+{W}+0")
        s.until(lambda: len(s.state()["outputs"]) == 2, "a second output")
    second = next(o["name"] for o in s.state()["outputs"] if o["name"] != first)
    bar2 = f"victi-bar-{second}"
    rect2 = next(o["rect"] for o in s.metator_state()["outputs"] if o["name"] == second)

    def shot(name):
        for o in (first, second):
            s.debug(f"screenshot {os.path.join(s.out, f'planum-{name}-{o}.png')} {o}")

    # The look's own checks, and its package's.
    r = subprocess.run([victi_look, "check", PLANUM, "--scaena", s.scaena, "--scenes", REPO, "--json"], env=s.env,
                       capture_output=True, text=True, timeout=180)
    check(r.returncode == 0, f"victi-look check {PLANUM} ({(r.stderr or r.stdout).strip()[-400:]})")
    pkg_dir = os.path.join(s.rt, "planum-pkg")
    os.makedirs(pkg_dir, exist_ok=True)
    r = subprocess.run([victi_look, "pack", os.path.join(REPO, "looks", PLANUM), "-o", os.path.join(pkg_dir, "planum.victilook")],
                       env=s.env, capture_output=True, text=True, timeout=120)
    check(r.returncode == 0, f"victi-look pack ({r.stderr.strip()[-300:]})")
    r = subprocess.run([victi_look, "verify", os.path.join(pkg_dir, "planum.victilook")], env=s.env, capture_output=True, text=True, timeout=120)
    check(r.returncode == 0, f"victi-look verify ({(r.stderr or r.stdout).strip()[-300:]})")

    # Its logic asks first: not applied until approved.
    out = subprocess.run([s.shell, "msg", "look", "apply", PLANUM], env=s.env, capture_output=True, text=True, timeout=180)
    check(out.returncode != 0 or look_status(s)["id"] != PLANUM, "Planum is not applied before what it asks is approved")
    r = subprocess.run([victi_look, "approve", PLANUM], env=s.env, capture_output=True, text=True, timeout=60)
    check(r.returncode == 0 and "approved" in r.stdout, f"victi-look approve {PLANUM} ({r.stdout.strip()} {r.stderr.strip()})")

    # As its suggestions would have it: windows that stack, notifications at
    # the bottom right, no dock.
    s.write_config("shell.toml", SHELL_TOML.replace("[notifications]\n", "[notifications]\nposition = \"bottom-right\"\n")
                   .replace("[bar]\n", "[bar]\nposition = \"bottom\"\n") + "[dock]\nenabled = false\n[wallpaper]\nmode = \"generated\"\n")
    # And the system's interface font, and the highlight as the accent.
    with open(os.path.join(s.config, "victi.toml")) as f:
        vt = vt_before = f.read()
    vt = re.sub(r'(?m)^(font|accent) = .*\n', "", vt)
    if "[appearance]\n" in vt:
        vt = vt.replace("[appearance]\n", '[appearance]\nfont = ""\naccent = "#3daee9"\n', 1)
    else:
        vt += '\n[appearance]\nfont = ""\naccent = "#3daee9"\n'
    s.write_config("victi.toml", vt)
    s.wm_action("set-mode", "stacking")
    # A look on trial before (the --looks run's Classic) is applied first.
    s.until(lambda: look_status(s)["state"] in ("applied", "turned-back", "refused"), "no look on trial", timeout=90)
    out = look_order(s, "apply", PLANUM)
    check(out == "ok", f"msg look apply {PLANUM} ({out})")
    for b, o in ((bar1, first), (bar2, second)):
        s.until(lambda b=b: (s.layer(b) or {}).get("exclusive_zone") == 44, f"Planum's panel keeping 44 px on {o}", timeout=90)
    s.until(lambda: "starting" not in s.msg("status"), "every scene running with Planum", timeout=90)
    s.until(lambda: look_status(s)["state"] == "applied", "Planum's trial to end", timeout=120)
    for b, o in ((bar1, first), (bar2, second)):
        layer = s.layer(b)
        check(layer.get("output") == o, f"a panel on {o}")
        check(s.zone(b, label="Applications") is not None, f"the panel on {o} has its menu button")
        check(s.get(b, "clock.time") != "", f"the panel on {o} has its clock")
    # The pictures show a sample name in the menu, not the account's.
    for b in (bar1, bar2):
        s.say(b, "text me.name Alex Doe")
        s.say(b, "text me.initial A")
    tree = look_status(s)["tree"]
    with open(os.path.join(tree, "lib", "tokens.scn")) as f:
        tokens = f.read()
    check("let frame_app_icon    = 1" in tokens and "let radius_panel  = 3" in tokens, "the look's tree has Planum's tokens")
    s.pointer(W // 2, H // 3)
    time.sleep(2)
    s.settle()
    shot("01-panel")
    audit(s, bar1, "Planum's panel")

    # The application menu: from its button on the second output, the search
    # field has the keyboard at once; what it starts opens there.
    s.window("pl-anchor", "3a6ea5")
    btn = s.still_zone(bar2, label="Applications")
    s.say(bar2, f"press {btn['name']}")
    s.until(lambda: s.get(bar2, "pop") == "menu", "the menu open on the second output")
    s.keyboard_on(bar2, "the second output's panel with the keyboard")
    # Each as wide as its icon and its word (a word measured as nothing
    # leaves a 46 px button).
    s.until(lambda: all((z := s.zone(bar2, label=w)) is not None and z["box"][2] > 60 for w in ("Sleep", "Restart", "Shut down")),
            "the menu's foot has Sleep, Restart and Shut down, each with its word")
    s.settle()
    shot("02-menu")
    audit(s, bar2, "the application menu")
    ids = window_ids(s, "launched")
    s.type("stub window")
    time.sleep(1.2)
    s.settle()
    shot("03-menu-search")
    s.key("Return")
    w = new_window(s, "launched", ids, "the entry chosen in the menu on the second output to start a window")
    check(shown_on(s, w, second), f"what the menu on the second output starts opens there ({w['output']})")
    check(s.get(bar2, "pop") == "none", "the menu closed once it started a program")
    close_window(s, w)
    # The launcher's key opens the menu of the output the pointer is on.
    s.pointer(rect2[0] + rect2[2] // 2, rect2[1] + rect2[3] // 2)
    time.sleep(0.3)
    s.chord("LeftMeta", "d")
    s.until(lambda: s.get(bar2, "pop") == "menu", "Super+D: the menu on the pointer's output")
    check(s.get(bar1, "pop") == "none", "and not on the other one")
    s.key("Escape")
    s.until(lambda: s.get(bar2, "pop") == "none", "Escape closes the menu")
    # A Settings page found by its name.
    s.chord("LeftMeta", "d")
    s.until(lambda: s.get(bar2, "pop") == "menu", "the menu again")
    s.type("keyboard")
    time.sleep(1.2)
    check(s.says(bar2, "Keyboard"), "the search finds Settings' Keyboard page")
    s.key("Escape")
    s.until(lambda: s.get(bar2, "mq") == "", "Escape clears the search first")
    check(s.get(bar2, "pop") == "menu", "and leaves the menu open")
    s.key("Escape")
    s.until(lambda: s.get(bar2, "pop") == "none", "a second Escape closes it")

    # A task button: comes with its window, a press on the focused one
    # minimises it, another brings it back, a middle press closes it.
    s.pointer(W // 2, H // 3)
    s.wm_action("focus-output", first)
    ids = window_ids(s, "pl-task")
    s.window("pl-task", "8f3f5f")
    w = new_window(s, "pl-task", ids, "a window for a task button")
    s.until(lambda: any(n.get("name", "").startswith("task_hit") and n.get("selected") for n in _planum_nodes(s, bar1)),
            "its task button, marked as the active one")
    task = next(n for n in _planum_nodes(s, bar1) if n.get("name", "").startswith("task_hit") and n.get("selected"))
    s.settle()
    shot("04-task")
    s.say(bar1, f"press {task['name']}")
    s.until(lambda: next((x for x in s.metator_state()["windows"] if x["id"] == w["id"]), {}).get("minimized") is True,
            "a press on the active task minimises its window")
    s.say(bar1, f"press {task['name']}")
    s.until(lambda: (s.metator_state().get("focus") or {}).get("window") == w["id"], "a second press brings it back, focused")
    s.say(bar1, f"press {task['name']} right")
    s.until(lambda: s.get(bar1, "pop_what") == "task", "a right press opens the task's menu")
    s.settle()
    shot("05-task-menu")
    check(s.says(bar1, "Close") and s.says(bar1, "Move to"), "the task's menu offers to close and to move it")
    s.key("Escape")
    s.until(lambda: s.get(bar1, "pop") == "none", "Escape closes the task's menu")
    s.say(bar1, f"press {task['name']} middle")
    s.until(lambda: all(x["id"] != w["id"] for x in s.metator_state()["windows"]), "a middle press closes the window")

    second, bar2 = planum_pager(s, bar1, bar2, first, second, rect2)
    planum_modes(s, bar1)

    # The tray: an item of our own, its menu from a right press.
    item = s.spawn("planum-tray", [sys.executable, os.path.join(HERE, "sni_item.py"), "applications-games", "Test item"], keep_stdout=True)
    lines = []
    import threading
    threading.Thread(target=lambda: [lines.append(l.strip()) for l in item.stdout], daemon=True).start()
    s.until(lambda: s.zone(bar1, label="Test item") is not None, "the tray item in the panel")
    tray = s.still_zone(bar1, label="Test item")
    s.say(bar1, f"press {tray['name']}")
    s.until(lambda: "activate" in lines, "a press on the tray icon activates its item")
    s.say(bar1, f"press {tray['name']} right")
    s.until(lambda: s.get(bar1, "pop_what") == "trayitem", "the item's menu")
    s.until(lambda: s.zone(bar1, label="Open window") is not None, "the menu's rows")
    s.settle()
    shot("06-tray-menu")
    row = s.zone(bar1, label="Open window")
    s.say(bar1, f"press {row['name']}")
    s.until(lambda: any(l.startswith("menu 1") for l in lines), "a menu row reaches the item")
    s.until(lambda: s.get(bar1, "pop") == "none", "the menu closed after its row")

    # Every indicator: its card (the bell's: the notifications, as Plasma's
    # applet has them).
    inds = [n for n in _planum_nodes(s, bar1) if n.get("name", "").startswith("ind_hit")]
    check(len(inds) >= 2, f"the panel shows its indicators ({[n.get('label') for n in inds]})")
    seen = []
    for n in inds:
        s.say(bar1, f"press {n['name']}")
        time.sleep(0.6)
        if s.get(bar1, "pop") == "card":
            what = s.get(bar1, "pop_what")
            seen.append(what)
            s.settle()
            shot(f"07-applet-{what}")
            audit(s, bar1, f"the {what} card")
            s.key("Escape")
            s.until(lambda: s.get(bar1, "pop") == "none", f"Escape closes the {what} card")
        elif s.get("victi-notifications", "centre_open") == "true":
            seen.append("centre")
            s.settle()
            shot("07-applet-centre")
            s.msg("notifications", "centre")
            s.until(lambda: s.get("victi-notifications", "centre_open") == "false", "the centre closed")
    check("vol" in seen, f"the volume card ({seen})")
    check("notes" in seen, f"the bell opens its card of the notifications ({seen})")
    print(f"  the indicators' cards: {seen}", flush=True)
    clock = s.zone(bar1, name="clock_hit")
    s.say(bar1, f"press {clock['name']}")
    s.until(lambda: s.get(bar1, "pop") == "cal", "the calendar under the clock")
    s.settle()
    shot("08-calendar")
    s.key("Escape")
    s.until(lambda: s.get(bar1, "pop") == "none", "Escape closes the calendar")

    # A notification: at the bottom right, above the panel; then the centre
    # keeps it, and do not disturb shows on the bell.
    note = subprocess.Popen(["notify-send", "-a", "Builds", "-i", "dialog-information", "--action=retry=Retry",
                             "Build finished", "51 tests passed"], env=s.env, stdout=subprocess.PIPE, text=True)
    s.until(lambda: s.layer("victi-notifications") is not None, "the notification popup")
    s.settle()
    shot("09-notification")
    layer = s.layer("victi-notifications")
    retry = s.zone("victi-notifications", label="Retry")
    check(retry is not None, "the popup shows its action")
    box = retry["box"]
    x = layer["rect"][0] + box[0]
    y = layer["rect"][1] + box[1]
    check(x > W // 2 and y > H // 2, f"the popup is at the bottom right ({x}, {y})")
    check(y + box[3] <= H - 44, f"above the panel ({y + box[3]} ≤ {H - 44})")
    s.click(*centre(retry["box"], (layer["rect"][0], layer["rect"][1])))
    out, _ = note.communicate(timeout=10)
    check(out.strip() == "retry", f"the action reaches the sender ({out.strip()!r})")
    s.msg("notifications", "clear")
    s.until(lambda: s.layer("victi-notifications") is None, "no popup left")
    s.msg("notifications", "dnd", "on")
    s.until(lambda: s.get(bar1, "notif.dnd") == "true", "the panel to know do not disturb")
    subprocess.run(["notify-send", "-a", "Mail", "Quiet message", "Waits in the centre"], env=s.env, timeout=10)
    s.until(lambda: any("Do not disturb" in (n.get("label") or "") for n in _planum_nodes(s, bar1)), "the bell says do not disturb")
    check(s.layer("victi-notifications") is None, "no popup while do not disturb is on")
    s.msg("notifications", "dnd", "off")
    bell = next(n for n in _planum_nodes(s, bar1) if n.get("name", "").startswith("ind_hit") and "notification" in (n.get("label") or ""))
    s.say(bar1, f"press {bell['name']}")
    s.until(lambda: s.get(bar1, "pop_what") == "notes", "the bell opens its card")
    s.until(lambda: any(n.get("label") == "Quiet message" for n in _planum_nodes(s, bar1)), "the card lists what came")
    labels = [n.get("label") for n in _planum_nodes(s, bar1)]
    check("Do not disturb" in labels and "Clear all" in labels, f"do not disturb and clear all at its head ({labels})")
    s.settle()
    shot("10-history")
    clear = next(n for n in _planum_nodes(s, bar1) if n.get("label") == "Clear all")
    s.say(bar1, f"press {clear['name']}")
    s.until(lambda: s.get(bar1, "pop") == "none", "clear all closes the card")
    end = time.time() + 15
    while time.time() < end and s.get(bar1, "notif.list").strip().strip('"') != "[]":
        time.sleep(0.3)
    listed = s.get(bar1, "notif.list")
    check(listed.strip().strip('"') == "[]",
          f"the panel hears the list emptied ({listed[:120]!r}; the centre: {s.get('victi-notifications', 'notif.list')[:120]!r})")
    s.say(bar1, f"press {bell['name']}")
    s.until(lambda: s.get(bar1, "pop_what") == "notes", "the bell opens its card again")
    end = time.time() + 10
    while time.time() < end and not s.says(bar1, "No new notifications"):
        time.sleep(0.3)
    check(s.says(bar1, "No new notifications"),
          f"the card says there are none ({[n.get('label') for n in _planum_nodes(s, bar1)]})")
    s.settle()
    shot("10b-history-empty")
    s.key("Escape")
    s.until(lambda: s.get(bar1, "pop") == "none", "Escape closes the card")

    # Alt+Tab, with two windows that stack.
    s.window("pl-one", "2f6f8f")
    s.window("pl-two", "8f6f2f")
    s.settle()
    shot("11-windows")

    # The frames in Planum's style (metator draws a copy of its scenes with
    # the look's tokens): the program's icon at the title's left, 3 px top
    # corners and square bottom ones, a neutral hairline round the focused
    # window, not the highlight.
    with open(os.path.join(s.out, "metator.log")) as f:
        check("the scenes in the look's style" in f.read(), "metator draws the frames in the look's style")
    s.window("utilities-terminal", "202326")
    s.settle()
    px, (fx, fy, fw, fh) = frame_pixels(s, "utilities-terminal", "planum-frame-check")
    side = px(fx, fy + fh // 2)
    corner = px(fx, fy + fh - 1)
    check(rgb_far(side, corner) < 24, f"a square bottom corner: the hairline reaches it ({side} {corner})")
    accent = (0x3d, 0xae, 0xe9)
    check(rgb_far(side, accent) > 60, f"no highlight round the focused window ({side})")
    bar_bg = px(fx + fw // 2 + 60, fy + 3)
    icon = [px(x, y) for x in range(fx + 4, fx + 40) for y in range(fy + 6, fy + 26)]
    check(sum(1 for c in icon if rgb_far(c, bar_bg) > 40) > 20, "the program's icon at the title's left")
    # Gone again, so Alt+Tab below goes between the two windows above.
    close_window(s, next(w for w in s.metator_state()["windows"] if w["app_id"] == "utilities-terminal"))
    s.until(lambda: (s.metator_state().get("focus") or {}).get("app_id") == "pl-two", "the last window focused again")
    s.pointer(W // 2, H // 3)
    s.debug(f"key {KEYS['LeftAlt']} press")
    s.debug(f"key {KEYS['Tab']} press")
    s.debug(f"key {KEYS['Tab']} release")
    try:
        s.until(lambda: s.metator_state()["overlays"]["switcher"]["open"], "Alt+Tab opens the switcher")
        s.settle()
        shot("12-switcher")
    finally:
        s.debug(f"key {KEYS['LeftAlt']} release")
    s.until(lambda: not s.metator_state()["overlays"]["switcher"]["open"], "the switcher closed")
    s.until(lambda: (s.metator_state().get("focus") or {}).get("app_id") == "pl-one", "Alt+Tab went to the window before")

    # The desktop's menu: a right press on the wallpaper opens it on the
    # panel of that output, where it was pressed; its rows open Settings.
    s.stand_in("victi-settings", f'echo "$@" >> {s.rt}/victi-settings.ran')
    for w in list(s.metator_state()["windows"]):
        if w["app_id"].startswith("pl-"):
            close_window(s, w)
    wall1 = f"victi-wallpaper-{first}"
    s.pointer(W // 3, H // 3)
    s.say(wall1, "press desk right")
    s.until(lambda: s.get(bar1, "pop_what") == "desk", "a right press on the desktop opens its menu")
    s.settle()
    shot("12b-desktop-menu")
    audit(s, bar1, "the desktop's menu")
    row = s.zone(bar1, label="Arrange displays…")
    check(row is not None, "the desktop's menu offers to arrange the displays")
    s.say(bar1, f"press {row['name']}")
    s.until(lambda: "--page displays" in s.ran("victi-settings"), "Arrange displays opens Settings on Displays")
    s.until(lambda: s.get(bar1, "pop") == "none", "the menu closed after its row")
    s.stand_in("victi-settings", None)

    # Planum's own options (the schema plugins use): rows of Appearance
    # through the settings interface; one changed reaches the panel.
    rows = json.loads(s.msg("settings", "rows", "appearance"))
    mine = {r["id"]: r for r in rows if r["id"].startswith("look:victi-planum:")}
    check(set(mine) == {f"look:victi-planum:{k}" for k in
                        ("position", "task_titles", "pager", "floating", "translucent", "clock_seconds", "clock_date")},
          f"Planum's options are rows of Appearance ({sorted(mine)})")
    check(mine.get("look:victi-planum:position", {}).get("kind") == "choice"
          and len(mine["look:victi-planum:position"].get("choices", [])) == 2,
          "the panel's position is a choice of two")
    check(all(r.get("section") == "Planum" for r in mine.values()), "the options are under the look's name")
    # The position: the panel moves to the top edge and back, its room with it.
    check(s.get(bar1, "pl_edge") == "bottom", "the panel runs along the bottom by default")
    s.msg("settings", "set", "look:victi-planum:position", "top")
    s.until(lambda: s.get(bar1, "pl_edge") == "top", "the position option moves the panel to the top")
    def usable_top():
        o = next((o for o in s.metator_state()["outputs"] if o.get("name") == first), None)
        return o and o["usable_area"][1] - o["rect"][1]
    s.until(lambda: (usable_top() or 0) >= 40, "windows keep out of the panel's room at the top")
    s.settle()
    shot("12f-top")
    s.msg("settings", "reset", "look:victi-planum:position")
    s.until(lambda: s.get(bar1, "pl_edge") == "bottom", "and back to the bottom")
    s.until(lambda: usable_top() == 0, "the room is at the bottom again")
    # The clock: seconds, and the date left out.
    s.msg("settings", "set", "look:victi-planum:clock_seconds", "on")
    s.until(lambda: re.fullmatch(r"\d{1,2}:\d\d:\d\d.*", s.get(bar1, "clock_text") or "") is not None,
            "the seconds option puts the seconds on the clock")
    s.msg("settings", "reset", "look:victi-planum:clock_seconds")
    s.until(lambda: re.fullmatch(r"\d{1,2}:\d\d", s.get(bar1, "clock_text") or "") is not None, "and takes them off")
    s.msg("settings", "set", "look:victi-planum:clock_date", "off")
    s.until(lambda: s.get(bar1, "opt.clock_date") == "false", "the date option reaches the panel")
    s.msg("settings", "reset", "look:victi-planum:clock_date")
    check(s.get(bar1, "opt.translucent") == "false", "the panel is solid by default")
    s.msg("settings", "set", "look:victi-planum:translucent", "on")
    s.until(lambda: s.get(bar1, "opt.translucent") == "true", "the switch reaches the panel")
    s.settle()
    shot("12c-translucent")
    s.msg("settings", "reset", "look:victi-planum:translucent")
    s.until(lambda: s.get(bar1, "opt.translucent") == "false", "and back")
    # Floating (off by default): off the edge, and flat against it while a
    # window reaches it (here: maximized).
    check(s.get(bar1, "opt.floating") == "false", "the panel is flush with the edge by default")
    check(s.get(bar1, "opt.task_titles") == "false", "the task manager shows icons only by default")
    s.msg("settings", "set", "look:victi-planum:floating", "on")
    s.until(lambda: s.get(bar1, "opt.floating") == "true", "the floating switch reaches the panel")
    check((s.layer(bar1) or {}).get("exclusive_zone") == 44, "a floating panel keeps the same room")
    s.wm_action("focus-output", first)
    s.window("pl-float", "3f5f7f")
    s.until(lambda: s.get(bar1, "pl_settled") == "false", "a window clear of the edge leaves the panel floating")
    time.sleep(1)
    s.settle()
    shot("12d-floating")
    s.wm_action("focus-window", windows_of(s, "pl-float")[0]["id"])
    s.wm_action("toggle-maximize")
    s.until(lambda: s.get(bar1, "pl_settled") == "true", "a maximized window settles the floating panel")
    time.sleep(1)
    s.settle()
    shot("12e-floating-settled")
    s.wm_action("toggle-maximize")
    s.until(lambda: s.get(bar1, "pl_settled") == "false", "and it floats again once the window is back")
    close_window(s, windows_of(s, "pl-float")[0])
    s.msg("settings", "reset", "look:victi-planum:floating")
    s.until(lambda: s.get(bar1, "opt.floating") == "false", "and flush again")

    # Settings in Planum's style: victi-settings draws a copy of its scene
    # with the look's style written in (its radii, its solid surfaces, its
    # window colours, a flat sidebar), as the shell's parts.
    planum_settings(s, shot)

    # Its places arranged: what the panel and the menus show, and where.
    arrange_planum(s, bar1, shot)

    # A look made on Planum (docs/looks.md, §11), applied over it and refused
    # when its component is for another version of Planum's extension point.
    derived_planum(s, bar1, shot)

    # At rest: nothing moves, nothing wakes more than once a second.
    s.pointer(W // 2, H // 3)
    time.sleep(8)
    s.settle()
    frames, commits = planum_rates(s, 10)
    wake = min(shell_wakeups(s, 10) for _ in range(2))
    print(f"  at rest: frames/s {', '.join(f'{k} {v:.2f}' for k, v in frames.items())}; commits/s {commits:.2f}; "
          f"the shell's wake-ups/s {wake:.1f}", flush=True)
    check(all(v <= 1.2 for v in frames.values()), f"no output redrawn more than once a second at rest ({frames})")
    check(commits <= 2.5, f"the clients commit at most a couple of frames a second at rest ({commits:.2f})")

    # The light scheme, then dark again.
    with open(os.path.join(s.config, "victi.toml")) as f:
        conf = f.read()
    planum_hero(s, bar1, "dark")

    def scheme(name):
        text = re.sub(r'(?m)^scheme = .*\n', "", conf)
        if "[appearance]\n" in text:
            text = text.replace("[appearance]\n", f'[appearance]\nscheme = "{name}"\n', 1)
        else:
            text += f'\n[appearance]\nscheme = "{name}"\n'
        s.write_config("victi.toml", text)
    scheme("light")
    time.sleep(3)
    s.settle()
    shot("13-light")
    s.say(bar1, f"press {s.still_zone(bar1, label='Applications')['name']}")
    s.until(lambda: s.get(bar1, "pop") == "menu", "the menu in the light scheme")
    s.settle()
    shot("14-light-menu")
    s.key("Escape")
    s.until(lambda: s.get(bar1, "pop") == "none", "the menu closed")
    planum_hero(s, bar1, "light")
    scheme("dark")
    time.sleep(2)
    check(look_status(s)["id"] == PLANUM, "still Planum after the scheme changed")

    # Reverted: VictiDE's own islands again on both outputs. (After another
    # look, as in the --looks run where Classic came before, VictiDE's own
    # look is applied by name: revert would go back to that one.)
    prev = look_status(s).get("previous") or "victi"
    if prev == "victi":
        out = look_order(s, "revert")
        check(out == "ok", f"msg look revert ({out})")
    else:
        s.until(lambda: look_status(s)["state"] == "applied", "Planum's trial over", timeout=90)
        out = look_order(s, "apply", "victi")
        check(out == "ok", f"msg look apply victi after {prev} ({out})")
    for b, o in ((bar1, first), (bar2, second)):
        s.until(lambda b=b: (s.layer(b) or {}).get("exclusive_zone") == 46, f"VictiDE's islands back on {o}", timeout=90)
    s.until(lambda: look_status(s)["state"] == "applied", "VictiDE's own look applied again", timeout=120)
    check(look_status(s)["id"] == "victi", "reverted to VictiDE's own look")
    # The frames follow at once: metator starts them again on its own scenes.
    def metator_log():
        with open(os.path.join(s.out, "metator.log"), errors="replace") as f:
            return f.read()
    s.until(lambda: re.search(r"the look changed: victi(?![-\w])", metator_log()), "metator hears the look is VictiDE's again")
    s.until(lambda: metator_log().count("every part starts again") >= 2, "the frames start again in VictiDE's style")
    check(True, "metator heard the look change and started its frames again in VictiDE's style")
    s.write_config("shell.toml", SHELL_TOML)
    s.write_config("victi.toml", vt_before)
    s.wm_action("set-mode", "tiling")
    # No error of Planum's logic all along (a handler that fails says so
    # only in the log).
    with open(os.path.join(s.out, "shell.log"), errors="replace") as f:
        errors = [l.strip() for l in f if "logic  ·" in l and "error" in l]
    check(not errors, f"no error in Planum's logic ({errors[:3]})")
    print("look planum: passed", flush=True)


def settings_env(s):
    """Settings' environment: this checkout's scenes beside it
    (victi-settings/scenes, whose lib/ is this repository's), not the ones a
    package installed."""
    scenes = os.path.join(ROOT, "victi-settings", "scenes")
    return dict(s.env, VICTI_SCENES=scenes) if os.path.isdir(scenes) else s.env


def planum_settings(s, shot):
    """Settings while Planum is applied: in the look's style (its copy of
    the scene has Planum's radius and solid surfaces), its sidebar the
    window colour, solid."""
    settings_bin = os.environ.get("VICTI_SETTINGS") or os.path.join(ROOT, "victi-settings", "target", "release", "victi-settings")
    if not os.path.exists(settings_bin):
        print(f"  --  no victi-settings at {settings_bin}: Settings in Planum's style not checked", flush=True)
        return
    before = window_ids(s, "victi-settings")
    # The session's own settings (victi.toml names the look).
    s.spawn("planum-settings", [settings_bin, "--page", "appearance", "--config-dir", s.config], env=settings_env(s))
    w = new_window(s, "victi-settings", before, "Settings to open")
    log = os.path.join(s.out, "planum-settings.log")
    s.until(lambda: "wears the look victi-planum" in open(log, errors="replace").read(), "Settings in Planum's style")
    import glob
    copies = glob.glob(os.path.join(s.env["XDG_RUNTIME_DIR"], "victi-settings-look-*", "*", "lib"))
    check(len(copies) == 1, f"one copy of Settings' scene in the look's style ({copies})")
    if copies:
        with open(os.path.join(copies[0], "tokens.scn")) as f:
            tokens = f.read()
        with open(os.path.join(copies[0], "glass.scn")) as f:
            glass = f.read()
        check(re.search(r"let radius_lg\s*= 3\b", tokens) is not None, "its cards and fields with Planum's 3 px radius")
        check(re.search(r"let glass_opaque = 1\b", glass) is not None and re.search(r"let window_solid\s*= 1\b", tokens) is not None,
              "its surfaces solid")
    s.settle()
    time.sleep(1.5)
    win = next(x for x in s.metator_state()["windows"] if x["id"] == w["id"])
    cx, cy, cw, ch = win.get("content") or win["rect"]
    path = s.shot("planum-settings-appearance")
    s.until(lambda: os.path.exists(path) and os.path.getsize(path) > 0, "the picture of Settings")
    time.sleep(0.3)
    px = png_rgb(path)
    side = px(cx + 4, cy + ch - 10)
    check(rgb_far(side, (0x2a, 0x2e, 0x32)) <= 8, f"its sidebar solid in Planum's window colour ({side})")
    close_window(s, w)


def planum_hero(s, bar1, name):
    """The desktop with real programs of this machine, where it has them (a
    terminal, a file manager, an editor in a terminal): as it is, with the
    application menu open, with the volume popup open and with the
    calendar open. Pictures planum-hero-NAME-*.png of the first output.
    Nothing is checked here but that the popups open."""
    W, H = SIZE
    first = "HEADLESS-1"
    light = name == "light"
    home = s.home
    for d in ("Documents", "Downloads", "Music", "Pictures", "Projects", "Videos"):
        os.makedirs(os.path.join(home, d), exist_ok=True)
    for f, text in (("notes.md", "# Notes\n\n- Pack the release notes\n- Check the panel on two screens\n- Light and dark\n\n"
                                  "Planum keeps one panel along the bottom.\nThe menu opens from its left end.\n"),
                    ("todo.txt", "water the plants\nreply to the letters\n"),
                    ("Projects/readme.txt", "Sketches and drafts.\n")):
        with open(os.path.join(home, f), "w") as fh:
            fh.write(text)
    env = dict(s.env, QT_QPA_PLATFORM="wayland", QT_QPA_PLATFORMTHEME="kde")
    # The file manager's colours and icons as this machine's toolkit has
    # them for the scheme (read from the system, nothing of ours).
    scheme_file = f"/usr/share/color-schemes/Breeze{'Light' if light else 'Dark'}.colors"
    if os.path.exists(scheme_file):
        with open(scheme_file) as fh:
            kde = fh.read()
        with open(os.path.join(s.env["XDG_CONFIG_HOME"], "kdeglobals"), "w") as fh:
            fh.write(kde + f"\n[Icons]\nTheme={'breeze' if light else 'breeze-dark'}\n")
    foot_ini = os.path.join(s.rt, f"foot-{name}.ini")
    with open(foot_ini, "w") as fh:
        fh.write(f"[main]\nfont=monospace:size=10\npad=8x6\ninitial-color-theme={name}\n"
                 "[colors-dark]\nbackground=1b1e20\nforeground=fcfcfc\n"
                 "[colors-light]\nbackground=fcfcfc\nforeground=232629\n")
    shell = ("cd; printf '$ ls\\n'; ls -p --color=always; printf '\\n$ cat todo.txt\\n'; cat todo.txt; "
             "exec env PS1='$ ' bash --norc --noprofile -i")
    # Where they go: metator's own orders (window rules in metator.toml,
    # floating at a place and size each), side by side, none hidden.
    metator_toml = os.path.join(s.config, "metator.toml")
    metator_before = open(metator_toml).read() if os.path.exists(metator_toml) else ""
    placed = [("org.kde.dolphin", (16, 16), (620, 410)), ("foot", (652, 16), (612, 300)), ("nvim", (652, 332), (612, 300)),
              ("victi-settings", (150, 24), (980, 610))]
    rules = "".join(f'\n[[rules]]\napp_id = "{app}"\nfloating = true\nposition = [{x}, {y}]\nsize = [{w}, {h}]\n'
                    for app, (x, y), (w, h) in placed)
    s.write_config("metator.toml", metator_before + rules)
    time.sleep(1)
    progs = []
    if shutil.which("dolphin"):
        progs.append(("org.kde.dolphin", ["dolphin", "--new-window", home]))
    if shutil.which("foot"):
        progs.append(("foot", ["foot", "-c", foot_ini, "--app-id", "foot", "-W", "88x24", "sh", "-c", shell]))
        if shutil.which("nvim"):
            progs.append(("nvim", ["foot", "-c", foot_ini, "--app-id", "nvim", "-W", "80x20", "sh", "-c",
                                   "cd; exec nvim --clean -c 'set number title' notes.md"]))
    print(f"  the hero pictures ({name}) with: {[p[0] for p in progs] or 'nothing (none of the programs is here)'}", flush=True)
    started = []
    for app, argv in progs:
        before = window_ids(s, app)
        s.spawn(f"hero-{name}-{app}", argv, env=env)
        end = time.time() + 60
        while time.time() < end and not [w for w in windows_of(s, app) if w["id"] not in before and w.get("visible")]:
            time.sleep(0.5)
        new = [w for w in windows_of(s, app) if w["id"] not in before]
        if new:
            started.append((app, new[0]["id"]))
        else:
            print(f"  {app} did not open a window", flush=True)
    time.sleep(2)

    # Where metator puts them (a drag by the title bar through the test's
    # pointer did not land them where asked), the file manager in front.
    dolphin = next((wid for app, wid in started if app == "org.kde.dolphin"), None)
    if dolphin:
        s.wm_action("focus-window", dolphin)
    s.pointer(W // 2, H - 44 - 8)
    time.sleep(2)
    s.settle()

    def shot(what):
        s.debug(f"screenshot {os.path.join(s.out, f'planum-hero-{name}-{what}.png')} {first}")

    shot("1-desktop")
    btn = s.still_zone(bar1, label="Applications")
    s.say(bar1, f"press {btn['name']}")
    s.until(lambda: s.get(bar1, "pop") == "menu", f"[{name}] the menu over real windows")
    time.sleep(1)
    s.settle()
    shot("2-menu")
    s.key("Escape")
    s.until(lambda: s.get(bar1, "pop") == "none", f"[{name}] the menu closed")
    for n in [n for n in _planum_nodes(s, bar1) if n.get("name", "").startswith("ind_hit")]:
        s.say(bar1, f"press {n['name']}")
        time.sleep(0.6)
        if s.get(bar1, "pop_what") == "vol" and s.get(bar1, "pop") == "card":
            s.settle()
            shot("3-volume")
            s.key("Escape")
            break
        if s.get(bar1, "pop") != "none":
            s.key("Escape")
        if s.get("victi-notifications", "centre_open") == "true":
            s.msg("notifications", "centre")
        time.sleep(0.3)
    s.until(lambda: s.get(bar1, "pop") == "none", f"[{name}] the popup closed")
    s.say(bar1, f"press {s.zone(bar1, name='clock_hit')['name']}")
    s.until(lambda: s.get(bar1, "pop") == "cal", f"[{name}] the calendar")
    s.settle()
    shot("4-calendar")
    s.key("Escape")
    s.until(lambda: s.get(bar1, "pop") == "none", f"[{name}] the calendar closed")
    if PLANUM_SHOTS:
        planum_more_shots(s, bar1, name, started, shot)
    for _, wid in started:
        w = next((w for w in s.metator_state()["windows"] if w["id"] == wid), None)
        if w:
            close_window(s, w)
    s.write_config("metator.toml", metator_before)


def planum_more_shots(s, bar1, name, started, shot):
    """The pictures `--planum-shots` adds to each hero: the title bars close
    up (focused and not), a notification's popup and the bell's list,
    Alt+Tab, Settings' pages, the polkit dialog, a file chooser; in the
    dark, the floating panel and titles on the task buttons too."""
    from PIL import Image
    first = "HEADLESS-1"
    desk = os.path.join(s.out, f"planum-hero-{name}-1-desktop.png")
    wins = {w["id"]: w for w in s.metator_state()["windows"]}
    focus = (s.metator_state().get("focus") or {}).get("window")
    for app, wid in started:
        w = wins.get(wid)
        if not w or not os.path.exists(desk):
            continue
        x, y, ww, _ = w["rect"]
        which = "active" if wid == focus else "inactive"
        with Image.open(desk) as im:
            close = im.crop((int(x) - 6, int(y) - 6, int(x + ww) + 6, int(y) + 42))
            close = close.resize((close.width * 2, close.height * 2), Image.NEAREST)
            close.save(os.path.join(s.out, f"planum-hero-{name}-5-titlebar-{which}.png"))
    # The close button under the pointer (the round plate), on the focused window.
    fw = wins.get(focus)
    if fw:
        x, y, ww, _ = fw["rect"]
        s.pointer(int(x + ww - 18), int(y + 15))
        time.sleep(0.8)
        s.settle()
        hover = os.path.join(s.out, f"planum-hero-{name}-5-hover-full.png")
        s.debug(f"screenshot {hover} {first}")
        s.until(lambda: os.path.exists(hover) and os.path.getsize(hover) > 0, f"[{name}] the picture")
        time.sleep(0.3)
        with Image.open(hover) as im:
            close = im.crop((int(x) - 6, int(y) - 6, int(x + ww) + 6, int(y) + 42))
            close = close.resize((close.width * 2, close.height * 2), Image.NEAREST)
            close.save(os.path.join(s.out, f"planum-hero-{name}-5-titlebar-hover.png"))
        os.remove(hover)
        s.pointer(640, 600)
    # A notification's popup, then the bell's list of them.
    for app, title, body in (("Builds", "Build finished", "51 tests passed"), ("Calendar", "Team meeting", "In 10 minutes, room 2")):
        subprocess.Popen(["notify-send", "-a", app, "-i", "dialog-information", title, body], env=s.env,
                         stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        time.sleep(0.4)
    s.until(lambda: s.layer("victi-notifications") is not None, f"[{name}] the popups")
    time.sleep(1.5)
    s.settle()
    shot("6-notification")
    # Gone from the corner, kept in the list (seen once in the centre, as a
    # popup whose time is up would be).
    s.msg("notifications", "centre")
    s.until(lambda: s.get("victi-notifications", "centre_open") == "true", f"[{name}] the centre")
    s.msg("notifications", "centre")
    s.until(lambda: s.layer("victi-notifications") is None, f"[{name}] the popups gone to the list")
    bell = next((n for n in _planum_nodes(s, bar1) if n.get("name", "").startswith("ind_hit") and "notification" in (n.get("label") or "").lower()), None)
    if bell:
        s.say(bar1, f"press {bell['name']}")
        s.until(lambda: s.get(bar1, "pop_what") == "notes", f"[{name}] the bell's card")
        s.settle()
        shot("7-notifications")
        s.key("Escape")
        s.until(lambda: s.get(bar1, "pop") == "none", f"[{name}] the bell's card closed")
    s.msg("notifications", "clear")
    s.until(lambda: s.layer("victi-notifications") is None, f"[{name}] no popup left")
    # Alt+Tab.
    s.pointer(640, 240)
    s.debug(f"key {KEYS['LeftAlt']} press")
    s.debug(f"key {KEYS['Tab']} press")
    s.debug(f"key {KEYS['Tab']} release")
    try:
        s.until(lambda: s.metator_state()["overlays"]["switcher"]["open"], f"[{name}] Alt+Tab")
        time.sleep(0.8)
        s.settle()
        shot("8-alttab")
    finally:
        s.debug(f"key {KEYS['Escape']} press")
        s.debug(f"key {KEYS['Escape']} release")
        s.debug(f"key {KEYS['LeftAlt']} release")
    s.until(lambda: not s.metator_state()["overlays"]["switcher"]["open"], f"[{name}] the switcher closed")
    # The window menu: a right press on the focused window's title bar.
    fw = next((w for w in s.metator_state()["windows"] if w["id"] == (s.metator_state().get("focus") or {}).get("window")), None)
    if fw:
        s.click(fw["rect"][0] + fw["rect"][2] // 3, fw["rect"][1] + 14, button=273)
        time.sleep(1)
        s.settle()
        shot("8b-window-menu")
        s.key("Escape")
        time.sleep(0.5)
    # Settings' pages.
    settings_bin = os.environ.get("VICTI_SETTINGS") or os.path.join(ROOT, "victi-settings", "target", "release", "victi-settings")
    if os.path.exists(settings_bin):
        before = window_ids(s, "victi-settings")
        s.spawn(f"shots-settings-{name}", [settings_bin, "--page", "appearance", "--config-dir", s.config], env=settings_env(s))
        w = new_window(s, "victi-settings", before, f"[{name}] Settings")
        s.wm_action("focus-window", w["id"])
        for i, page in enumerate(("appearance", "displays", "shortcuts", "plugins", "about")):
            subprocess.run([settings_bin, "--page", page, "--config-dir", s.config], env=settings_env(s), timeout=20, capture_output=True)
            time.sleep(2.5)
            s.settle()
            shot(f"9{chr(97 + i)}-settings-{page}")
        close_window(s, w)
    # The polkit dialog (as the system's `nobody`, not an account of a person's).
    if getattr(s, "polkit", None) is not None:
        try:
            import pwd
            nobody = pwd.getpwnam("nobody").pw_uid
        except (KeyError, ImportError):
            nobody = None
        if nobody is not None:
            cookie = f"shot-{name}"
            s.polkit_order(f"begin {cookie} {nobody} org.victi.test.mount Authentication is needed to mount Test Disk")
            s.until(lambda: s.layer(POLKIT) is not None, f"[{name}] the polkit dialog")
            time.sleep(1.2)
            s.settle()
            shot("10-polkit")
            s.keyboard_on(POLKIT, "the polkit dialog")
            s.key("Escape")
            s.until(lambda: s.layer(POLKIT) is None, f"[{name}] the polkit dialog closed")
    # A file chooser (the toolkit's own dialog: no look restyles it).
    if shutil.which("zenity"):
        p = s.spawn(f"shots-chooser-{name}", ["zenity", "--file-selection", f"--filename={s.home}/"],
                    env=dict(s.env, GDK_BACKEND="wayland"))
        end = time.time() + 20
        while time.time() < end and not windows_of(s, "zenity"):
            time.sleep(0.5)
        time.sleep(1.5)
        s.settle()
        shot("11-file-chooser")
        p.terminate()
    if name == "dark":
        for key, what in (("floating", "12-floating"), ("task_titles", "13-task-titles")):
            s.msg("settings", "set", f"look:victi-planum:{key}", "on")
            time.sleep(2)
            s.settle()
            shot(what)
            s.msg("settings", "reset", f"look:victi-planum:{key}")
            time.sleep(1)


def _planum_cells(s, scene):
    """The pager's cells of a panel: (label, selected), in order."""
    return [(n.get("label"), bool(n.get("selected"))) for n in _planum_nodes(s, scene)
            if n.get("name", "").startswith("ws_hit")]


def planum_pager(s, bar1, bar2, first, second, rect2):
    """Each panel's pager shows its own output's workspaces as metator has
    them (dynamic: made as needed, one empty at the end): one cell on an
    output with nothing, two with one workspace in use; a move to the new
    workspace, a switch, a window on the other output and the other output
    unplugged followed live; a card open closes when the workspace shown
    changes."""
    W, H = SIZE

    def cells_are(scene, n):
        return len(_planum_cells(s, scene)) == n

    for w in list(s.metator_state()["windows"]):
        close_window(s, w)
    s.until(lambda: cells_are(bar1, 1) and cells_are(bar2, 1), "one cell on each panel: the one empty workspace")
    check(_planum_cells(s, bar1)[0][1], "the shown one marked")
    s.pointer(W // 2, H // 3)
    s.wm_action("focus-output", first)
    ids = window_ids(s, "pl-ws")
    s.window("pl-ws", "5f3f8f")
    w = new_window(s, "pl-ws", ids, "a window on the first output")
    s.until(lambda: cells_are(bar1, 2), "two cells on the first panel: the workspace in use and the empty one")
    check(cells_are(bar2, 1), f"the second panel still one ({_planum_cells(s, bar2)})")
    s.settle()
    s.debug(f"screenshot {os.path.join(s.out, f'planum-04b-pager-{first}.png')} {first}")
    # Moved to a new workspace from its task's menu.
    task = s.still_zone(bar1, name="task_hit")
    s.say(bar1, f"press {task['name']} right")
    s.until(lambda: s.get(bar1, "pop_what") == "task", "the task's menu")
    row = s.still_zone(bar1, label="Move to a new workspace", name="card_row_hit")
    check(row is not None, "the task's menu offers a new workspace")
    s.say(bar1, f"press {row['name']}")
    s.until(lambda: cells_are(bar1, 3), "three cells: the one shown (now empty), the window's, the empty one at the end")
    check([c[1] for c in _planum_cells(s, bar1)] == [True, False, False], f"the first still shown ({_planum_cells(s, bar1)})")
    # A click on the window's workspace shows it; the one left empty goes.
    cell = [n for n in _planum_nodes(s, bar1) if n.get("name", "").startswith("ws_hit")][1]
    s.say(bar1, f"press {cell['name']}")
    s.until(lambda: cells_are(bar1, 2) and _planum_cells(s, bar1)[0][1],
            "a click shows that workspace, and the empty one left goes")
    check(shown_on(s, w, first), "the window shown again")
    # The wheel goes to the next workspace and back.
    cell = s.still_zone(bar1, label="Workspace 1")
    rect1 = s.layer(bar1)["rect"]
    s.pointer(*centre(cell["box"], (rect1[0], rect1[1])))
    time.sleep(0.2)
    s.debug("axis vertical 15")
    s.until(lambda: len(_planum_cells(s, bar1)) >= 2 and _planum_cells(s, bar1)[-1][1], "the wheel shows the next workspace")
    time.sleep(0.3)
    s.debug("axis vertical -15")
    s.until(lambda: _planum_cells(s, bar1)[0][1], "and back")
    s.pointer(W // 2, H // 3)
    # A card open closes when the workspace shown changes.
    s.say(bar1, f"press {s.still_zone(bar1, name='task_hit')['name']} right")
    s.until(lambda: s.get(bar1, "pop_what") == "task", "the task's menu again")
    s.wm_action("focus-workspace", "2", first)
    s.until(lambda: s.get(bar1, "pop") == "none", "a change of workspace closes the card")
    s.wm_action("focus-workspace", "1", first)
    s.until(lambda: _planum_cells(s, bar1)[0][1], "the first workspace shown again")
    # The other output: its own.
    s.pointer(rect2[0] + rect2[2] // 2, rect2[1] + rect2[3] // 2)
    s.wm_action("focus-output", second)
    ids2 = window_ids(s, "pl-ws2")
    s.window("pl-ws2", "3f8f5f")
    w2 = new_window(s, "pl-ws2", ids2, "a window on the second output")
    check(w2.get("output") == second, f"it opened on the second output ({w2.get('output')})")
    s.until(lambda: cells_are(bar2, 2), "two cells on the second panel")
    check(cells_are(bar1, 2), "the first panel's unchanged")
    s.settle()
    for o in (first, second):
        s.debug(f"screenshot {os.path.join(s.out, f'planum-04c-pagers-{o}.png')} {o}")
    # The second output unplugged: its windows come to the first, whose
    # panel follows; plugged in again, a panel there again.
    s.debug(f"output-remove {second}")
    s.until(lambda: s.layer(bar2) is None, "the second panel gone with its output")
    s.until(lambda: len(_planum_cells(s, bar1)) >= 3 and not any(c[0].endswith("empty") for c in _planum_cells(s, bar1)[:-1]),
            "the first panel shows the workspaces brought over, one empty at the end")
    check(_planum_cells(s, bar1)[-1][0].endswith("empty"), f"the last cell is the empty one ({_planum_cells(s, bar1)})")
    s.debug(f"output-add 1600x1000@1.25+{W}+0")
    s.until(lambda: len(s.state()["outputs"]) == 2, "the second output back")
    second = next(o["name"] for o in s.state()["outputs"] if o["name"] != first)
    bar2 = f"victi-bar-{second}"
    s.until(lambda: (s.layer(bar2) or {}).get("exclusive_zone") == 44, "its panel back", timeout=90)
    s.until(lambda: cells_are(bar2, 1), "its pager: the one empty workspace")
    for x in list(s.metator_state()["windows"]):
        close_window(s, x)
    s.until(lambda: cells_are(bar1, 1), "one cell again once every window has gone")
    s.pointer(W // 2, H // 3)
    s.wm_action("focus-output", first)
    return second, bar2


def planum_modes(s, bar1):
    """The task buttons and the pager in each window mode (the look
    suggests stacking; scrolling and tiling may be kept)."""
    W, H = SIZE
    for mode in ("scrolling", "tiling", "stacking"):
        s.wm_action("set-mode", mode)
        app = f"pl-{mode}"
        ids = window_ids(s, app)
        s.window(app, "6f6f2f")
        w = new_window(s, app, ids, f"[{mode}] a window")
        s.until(lambda: any(n.get("name", "").startswith("task_hit") and n.get("selected") for n in _planum_nodes(s, bar1)),
                f"[{mode}] its task button, active")
        s.until(lambda: len(_planum_cells(s, bar1)) == 2, f"[{mode}] two cells in the pager")
        s.debug(f"screenshot {os.path.join(s.out, f'planum-04d-mode-{mode}.png')} HEADLESS-1")
        close_window(s, w)
        s.until(lambda: not any(n.get("name", "").startswith("task_hit") for n in _planum_nodes(s, bar1)),
                f"[{mode}] the button gone with the window")
    s.wm_action("set-mode", "stacking")


def _planum_nodes(s, scene):
    """Every node a scene describes, flat."""
    out = []

    def walk(nodes):
        for n in nodes:
            out.append(n)
            walk(n.get("children", []))
    for p in s.describe(scene):
        walk(p.get("nodes", []))
    return out



# A parts look of the test's own in a system folder of its own (the
# package's place): VictiDE's session menu under another name, so that it
# runs as VictiDE's does. Its versions are builds of it a package update
# brings: 1.1.0 other files asking no more, 1.2.0 asking for an extra program.
GLASS = "e2e-glass"


def glass_build(s, version, run=()):
    d = os.path.join(s.rt, "test-looks", GLASS)
    shutil.rmtree(d, ignore_errors=True)
    os.makedirs(os.path.join(d, "session"))
    runs = ", ".join(f'"{r}"' for r in run)
    with open(os.path.join(d, "look.toml"), "w") as f:
        f.write(f'[look]\nid = "{GLASS}"\nname = "Glass"\nversion = "{version}"\nauthor = "Test"\nkind = "parts"\n'
                f'[parts.session]\nscene = "session/session.scn"\nservices = ["clock"]\nrun = [{runs}]\n'
                f'why = "the session menu, the same"\n')
    for name in ("session.scn", "session.luau"):
        with open(os.path.join(REPO, "session", name)) as f:
            text = f.read()
        with open(os.path.join(d, "session", name), "w") as f:
            f.write(text + f"\n{'--' if name.endswith('.luau') else '//'} {GLASS} {version}\n")


def looks_prepare(s):
    """The shipped looks and the test's own folder as the system's."""
    glass_build(s, "1.0.0")
    s.env["VICTI_LOOKS_SYSTEM"] = os.path.join(REPO, "looks") + ":" + os.path.join(s.rt, "test-looks")
    s.victi_look = binary("VICTI_LOOK", "victi-session", "look", "target", "release", "victi-look")


def supervisor_again(s, tag):
    """The supervisor ended and started again: the person's next session,
    as far as the look is concerned (victi.toml names it)."""
    argv = next(p.args for n, p in s.procs if n == "shell")
    for n, p in [(n, p) for n, p in s.procs if n == "shell"]:
        p.kill()
        p.wait(10)
    s.procs = [(f"shell-{tag}" if n == "shell" else n, p) for n, p in s.procs]
    os.replace(os.path.join(s.out, "shell.log"), os.path.join(s.out, f"shell-{tag}.log"))
    s.until(lambda: s.bar_layer() is None, "the bar gone with the supervisor", timeout=20)
    s.spawn("shell", argv)
    s.until(lambda: s.bar_layer() is not None, "the bar back", timeout=90)
    s.until(lambda: "starting" not in s.msg("status"), "every scene running", timeout=90)


def approvals_file(s):
    try:
        with open(os.path.join(s.env["XDG_STATE_HOME"], "victi", "look-approvals.toml")) as f:
            return f.read()
    except OSError:
        return ""


def look_approvals(s):
    """A system look the person approved, its files replaced by its package:
    a build asking no more is carried over at the next start (recorded with
    where it came from); one asking for an extra program is not run: VictiDE's
    own shell, one notification whose button opens Settings' Appearance
    page, `msg look status` and Settings' card saying what was added."""
    s.until(lambda: "starting" not in s.msg("status"), "every scene running", timeout=90)
    r = subprocess.run([s.victi_look, "approve", GLASS], env=s.env, capture_output=True, text=True, timeout=120)
    check(r.returncode == 0, f"victi-look approve {GLASS} ({(r.stdout + r.stderr).strip()[-300:]})")
    check(look_order(s, "apply", GLASS) == "ok", f"msg look apply {GLASS}")
    s.until(lambda: look_status(s)["state"] == "applied", "the trial to end", timeout=120)
    st = look_status(s)
    check(st["id"] == GLASS and st.get("carried_from") is None, f"Glass 1.0.0 applied as approved ({st})")

    # 1.1.0: other files, the same asks. Carried over at the next start.
    glass_build(s, "1.1.0")
    supervisor_again(s, "glass-1.1")
    s.until(lambda: look_status(s)["id"] == GLASS, "Glass applied at the start", timeout=90)
    st = look_status(s)
    check(st["version"] == "1.1.0" and st.get("carried_from") == "1.0.0",
          f"1.1.0 asks for no more: carried over from 1.0.0 ({st})")
    a = approvals_file(s)
    check('version = "1.1.0"' in a and 'carried_from = "1.0.0"' in a and "carried_hash" in a,
          f"the carry recorded in the person's approvals file ({a.strip()[:400]})")
    with open(os.path.join(s.out, "shell.log"), errors="replace") as f:
        check("approval carried over" in f.read(), "the log says the approval was carried over")

    # 1.2.0: it would also run jq. Not run; the person told once.
    glass_build(s, "1.2.0", run=("jq",))
    s.stand_in("victi-settings", f'echo "$@" >> {s.rt}/victi-settings.ran')
    s.msg("notifications", "clear")
    supervisor_again(s, "glass-1.2")
    s.until(lambda: look_status(s)["state"] == "refused", "Glass 1.2.0 refused", timeout=90)
    st = look_status(s)
    check(st["id"] == "victi", f"VictiDE's own shell runs instead ({st['id']})")
    check(st.get("added") == ["runs jq"] and st.get("allowed") == "1.1.0",
          f"msg look status says what was added and what was allowed ({st})")
    check("asks for more than 1.1.0" in (st.get("reason") or ""), f"and why ({st.get('reason')})")
    s.until(lambda: s.layer("victi-notifications") is not None, "a notification saying so", timeout=90)
    s.until(lambda: s.zone("victi-notifications", label="Show in Settings") is not None, "its button", timeout=20)
    time.sleep(4)
    s.settle()
    s.shot("looks-refused-notice")
    layer = s.layer("victi-notifications")
    button = s.zone("victi-notifications", label="Show in Settings")
    s.click(*centre(button["box"], (layer["rect"][0], layer["rect"][1])))
    s.until(lambda: "--page appearance" in s.ran("victi-settings"), "the button to open Settings on Appearance", timeout=20)
    s.until(lambda: s.layer("victi-notifications") is None, "the notification gone once acted on")
    s.stand_in("victi-settings", None)

    # Told once: the start after says nothing more.
    supervisor_again(s, "glass-1.2-again")
    s.until(lambda: look_status(s)["state"] == "refused", "still refused", timeout=90)
    time.sleep(8)
    with open(os.path.join(s.out, "shell.log"), errors="replace") as f:
        log = f.read()
    check("telling the person" not in log, "told once: not again at the next start")
    check(s.layer("victi-notifications") is None, "no second notification")

    # Settings' card: what was added, as the notification said.
    settings = os.environ.get("VICTI_SETTINGS") or os.path.join(ROOT, "victi-settings", "target", "release", "victi-settings")
    if not os.path.exists(settings):
        skipped("Settings' card", f"{settings} not built (or set VICTI_SETTINGS)")
    else:
        env = dict(s.env, VICTI_SHELL_BIN=s.shell, VICTI_LOOK=s.victi_look)
        p = subprocess.Popen([settings, "--page", "appearance", "--config-dir", s.config], env=env,
                             stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
        said = []
        import threading
        threading.Thread(target=lambda: [said.append(l.strip()) for l in p.stdout], daemon=True).start()
        try:
            want = f"look card {GLASS} refused added runs jq"
            s.until(lambda: want in said, "Settings' card saying what was added", timeout=60)
            # The card found by its name, for the picture.
            time.sleep(2)
            s.chord("LeftCtrl", "f")
            s.type("glass")
            time.sleep(2)
            s.settle()
            s.shot("looks-refused-settings-search")
            # The second result, the look's card, on its page.
            for k in ("Down", "Down", "Return"):
                s.key(k)
                time.sleep(0.5)
            time.sleep(2)
            s.settle()
            s.shot("looks-refused-settings")
        finally:
            p.terminate()
            p.wait(10)
            with open(os.path.join(s.out, "settings-looks.txt"), "w") as f:
                f.write("\n".join(said) + "\n")

    # Allowed again: applied, and the approval is 1.2.0's own.
    r = subprocess.run([s.victi_look, "approve", GLASS], env=s.env, capture_output=True, text=True, timeout=120)
    check(r.returncode == 0 and "runs jq" in r.stdout, f"approved again, saying what it asks ({r.stdout.strip()[-300:]})")
    check(look_order(s, "apply", GLASS) == "ok", "applied again")
    s.until(lambda: look_status(s)["state"] == "applied", "the trial to end", timeout=120)
    st = look_status(s)
    check(st["id"] == GLASS and st["version"] == "1.2.0" and not st.get("added"), f"Glass 1.2.0 in use ({st})")
    check(look_order(s, "apply", "victi") == "ok", "VictiDE's own look again")
    s.until(lambda: look_status(s)["id"] == "victi", "VictiDE's own look", timeout=90)
    print("look approvals: passed", flush=True)


# ── a look's face on the real lock ─────────────────────────────────────

LOCKFACE_PASSWORD = "lockface"

LOCKFACE_LOOK = """[look]
id = "e2e-face"
name = "E2E face"
version = "1.0.0"
kind = "style"

[lock]
face = "face/lock.scn"
anchor = "left-third"
motion = "continuous"
"""

# A face that moves: a dark wash over the lock's backdrop, the time, and a
# square that sweeps along the top (it reads `time`, so it says
# `motion = "continuous"`).
LOCKFACE_SCENE = """language 0.9
import "../lib/tokens.scn"
scene E2EFace {
    surface { size: full, full }
    include "../lib/theme.scn"
    fact ow = 0
    fact oh = 0
    fact zone.x = 0
    fact zone.y = 0
    fact zone.w = 0
    fact zone.h = 0
    text clock_text = ""
    box { from: 0, 0; size: ow, oh; color: #203a5c }
    box { from: 80 + (ow - 240) * (0.5 + 0.5 * sin(time * 3)), 40; size: 80, 80; corner: 8; color: #f0c040 }
    text clock_text { at: ow * 2 / 3, oh / 2; anchor: center center; size: 72; color: #ffffff; family: font }
}
"""


class LockDaemon:
    """The real victi-lock's daemon (a debug build with `test-auth`), on the
    session's limen, with its stdout lines kept."""

    def __init__(self, s):
        lock = binary("VICTI_LOCK", os.path.basename(REPO), "lock", "target", "debug", "victi-lock")
        self.socket = os.path.join(s.rt, "victi-lock-e2e-face.sock")
        env = dict(s.env, VICTI_LOCK_TEST_PASSWORD=LOCKFACE_PASSWORD, VICTI_LOCK_SOCKET=self.socket)
        # An earlier daemon's socket, left behind when it was stopped, would
        # be taken for this one's before it listens.
        if os.path.exists(self.socket):
            os.remove(self.socket)
        self.p = s.spawn("victi-lock-daemon", [lock, "--daemon", "--idle-after", "86400",
                                               "--scene", os.path.join(REPO, "lock", "lock.scn"),
                                               "--config-dir", s.config], env=env, keep_stdout=True)
        self.lines = []
        import threading
        threading.Thread(target=lambda: [self.lines.append(l.strip()) for l in self.p.stdout], daemon=True).start()
        s.until(lambda: os.path.exists(self.socket), "the lock daemon's socket", timeout=60)

    def count(self, line):
        return sum(1 for l in self.lines if l == line)

    def lock(self):
        import socket as sk
        c = sk.socket(sk.AF_UNIX, sk.SOCK_STREAM)
        c.settimeout(30)
        c.connect(self.socket)
        c.sendall(b"lock\n")
        answer = c.makefile().readline().strip()
        c.close()
        return answer


def lock_face(s):
    """A look with a face applied: the real lock locks with its own face
    first, then shows the look's, moving, around its own zone; the password
    typed while the face moves unlocks; the look reverted, the next lock
    has the lock's own face again."""
    looks_dir = os.path.join(s.env["XDG_DATA_HOME"], "victi", "looks", "e2e-face")
    os.makedirs(os.path.join(looks_dir, "face"), exist_ok=True)
    with open(os.path.join(looks_dir, "look.toml"), "w") as f:
        f.write(LOCKFACE_LOOK)
    with open(os.path.join(looks_dir, "face", "lock.scn"), "w") as f:
        f.write(LOCKFACE_SCENE)
    d = LockDaemon(s)
    s.until(lambda: d.count("face none") + d.count("face ready") >= 1, "the lock to prepare VictiDE's own look", timeout=60)
    out = look_order(s, "apply", "e2e-face")
    check(out == "ok", f"msg look apply e2e-face ({out})")
    s.until(lambda: look_status(s)["state"] == "applied", "the look applied (its trial over)", timeout=120)
    s.until(lambda: d.count("face ready") >= 1, "the lock to prepare the look's face", timeout=90)
    check(True, "applying the look prepares its face in the lock")

    check(d.lock() == "locked", "the lock locks")
    s.until(lambda: d.count("shown") == 1, "the lock's own picture", timeout=60)
    s.until(lambda: d.count("face shown") == 1, "the look's face", timeout=60)
    check(d.lines.index("shown") < d.lines.index("face shown"), "locked with the lock's own face first, then the look's")
    a = s.shot("lockface-1-face")
    time.sleep(0.4)
    b = s.shot("lockface-2-face-moving")
    check(open(a, "rb").read() != open(b, "rb").read(), "the face moves")
    # Typed while it moves: the lock's field, the unlock.
    s.type(LOCKFACE_PASSWORD[:3])
    time.sleep(0.3)
    s.shot("lockface-3-typing")
    s.type(LOCKFACE_PASSWORD[3:])
    s.key("Return")
    s.until(lambda: d.count("unlocked") == 1, "the unlock, typed while the face moves", timeout=60)
    check("face fallback" not in d.lines, "the face was not dropped")
    s.shot("lockface-4-unlocked")

    out = look_order(s, "revert")
    check(out == "ok", f"msg look revert ({out})")
    s.until(lambda: look_status(s)["state"] == "applied", "VictiDE's own look applied again", timeout=120)
    s.until(lambda: d.lines[-1:] == ["face none"], "the lock to prepare VictiDE's own look again", timeout=60)
    check(d.lock() == "locked", "the lock locks again")
    s.until(lambda: d.count("shown") == 2, "the lock's own picture", timeout=60)
    time.sleep(1.5)
    s.shot("lockface-5-builtin")
    check(d.count("face shown") == 1, "the built-in face after the revert")
    s.type(LOCKFACE_PASSWORD)
    s.key("Return")
    s.until(lambda: d.count("unlocked") == 2, "the unlock", timeout=60)
    d.p.terminate()
    import shutil
    shutil.rmtree(looks_dir)
    print("lock face: passed", flush=True)


# ── Vitreus as a shell look (victi-session's looks/vitreus) ─────────────

VITREUS = "vitreus"


def look_pids(s, token=None):
    """The session's processes that carry a shell look's token
    (`VICTI_LOOK_TOKEN`, any or this one): pid → (comm, token)."""
    out = {}
    for pid, comm in s.leftovers():
        try:
            with open(f"/proc/{pid}/environ", "rb") as f:
                env = f.read().split(b"\0")
        except OSError:
            continue
        for v in env:
            if v.startswith(b"VICTI_LOOK_TOKEN="):
                t = v.split(b"=", 1)[1].decode()
                if token is None or t == token:
                    out[pid] = (comm, t)
    return out


def environ_of(pid):
    with open(f"/proc/{pid}/environ", "rb") as f:
        return dict(v.decode(errors="replace").split("=", 1) for v in f.read().split(b"\0") if b"=" in v)


def part_pid(s, key):
    """The pid `msg status` gives a process of its own (`KEY: pid N`)."""
    for line in s.msg("status").splitlines():
        if line.startswith(key + ": pid "):
            return int(line.split(": pid ")[1].split()[0])
    return None


def panel(s):
    """Vitreus's open panel (`fact panel`), as its scene says; asked again,
    as `vget` does, while its render is too busy to answer within its
    second ("?" if it never does). That answer is no panel's name: read as
    one, a panel open was taken for closed and toggled shut (a run under
    load: "Vitreus's Settings open again")."""
    for _ in range(3):
        out = s.say(VITREUS, "get panel").strip()
        if out != "? the render does not answer":
            return out.split()[-1] if out else ""
        time.sleep(0.5)
    return "?"


def notifications_owner(s):
    r = subprocess.run(["gdbus", "call", "--session", "--dest", "org.freedesktop.DBus", "--object-path",
                        "/org/freedesktop/DBus", "--method", "org.freedesktop.DBus.GetConnectionUnixProcessID",
                        "org.freedesktop.Notifications"], env=s.env, capture_output=True, text=True, timeout=10)
    if r.returncode != 0:
        return None, ""
    pid = int(r.stdout.strip().strip("(),").split()[-1].rstrip(","))
    try:
        with open(f"/proc/{pid}/cmdline", "rb") as f:
            return pid, f.read().replace(b"\0", b" ").decode()
    except OSError:
        return pid, ""


def look_wakeups(s, seconds, token=None):
    """Wake-ups a second of every process of the session but the fixtures
    (limen, metator, the buses, the sound server), the look's helpers
    included (python3 among them), each process's threads summed."""
    fixtures = ("limen", "metator", "dbus-daemon", "fake-pulse", "sleep")
    looks_own = set(look_pids(s, token)) if token else set()
    a, t0 = threads_of(s), time.time()
    time.sleep(seconds)
    b, dt = threads_of(s), time.time() - t0
    total, each = 0.0, {}
    for key in b:
        if key[1] in fixtures or (key[1] == "python3" and key[0] not in looks_own):
            continue
        before = a.get(key, {})
        n = sum(c - before.get(t, c) for t, c in b[key].items() if not t[1].startswith(DRIVER_THREADS))
        rate = n / dt
        total += rate
        if rate > 0:
            each[f"{key[1]}[{key[0]}]"] = round(rate, 2)
    return total, each


def solid_png(path, rgb, accent=None):
    """A small PNG of one colour (with a band of `accent`): a wallpaper
    whose colours are known."""
    from PIL import Image
    im = Image.new("RGB", (320, 180), rgb)
    if accent:
        for x in range(120, 200):
            for y in range(60, 120):
                im.putpixel((x, y), accent)
    im.save(path)
    return path


def vitreus_daily_use(s, hypr, look_env, report):
    """Defects found in daily use with Vitreus applied (2026-12-07), each checked
    as they met it: the launcher and what it starts on the pointer's
    output (5), windows kept clear of the bar and the frame and every edge
    of them taking its own clicks (6), the mode keys and Vitreus's layout
    control (4), the colours following the wallpaper chosen in VictiDE (3)."""
    second = next(o["name"] for o in s.metator_state()["outputs"] if o["name"] != "HEADLESS-1")
    s.say(VITREUS, "fact panel none")

    # 5: the focus on the first output, the pointer on the second: Super+D
    # opens Vitreus's launcher there, and what it starts opens there.
    for name, x in (("HEADLESS-1", SIZE[0] // 2), (second, SIZE[0] + SIZE[0] // 2)):
        s.wm_action("focus-output", "HEADLESS-1")
        s.pointer(x, SIZE[1] // 2)
        time.sleep(0.5)
        s.chord("LeftMeta", "d")
        s.until(lambda: panel(s) == "launch", "Vitreus's launcher", timeout=20)
        time.sleep(1)
        scr = float(s.say(VITREUS, "get panel_scr").strip().split()[-1] or -1)
        want = 0.0 if name == "HEADLESS-1" else 1.0
        s.shot(f"5-vitreus-launcher-{name}")
        check(scr == want, f"Super+D with the pointer on {name} opens the launcher there (copy {scr}, want {want})")
        app = f"daily5-{name.lower()}"
        subprocess.run([hypr, "dispatch", f'hl.dsp.exec_cmd("{s.stub} --window {app}=3f7f5f")'], env=look_env,
                       capture_output=True, timeout=10)
        s.until(lambda: windows_of(s, app), f"the program it started ({app})", timeout=30)
        s.until(lambda: window_output(s, app) is not None, f"{app} placed")
        out = window_output(s, app)
        check(out == name, f"what it starts opens on the pointer's output ({app} on {out}, want {name})")
        s.say(VITREUS, "fact panel none")
        time.sleep(1)
    for w in s.metator_state()["windows"]:
        if w["app_id"].startswith("daily5-"):
            s.wm_action("close-window", w["id"])

    # 6: two windows on each output, in every mode, the Island and the
    # Frame: none under Vitreus's surfaces, every edge of each taking its
    # own presses.
    for i, out in enumerate(("HEADLESS-1", "HEADLESS-1", second, second)):
        s.wm_action("focus-output", out)
        s.window(f"daily6-{i}", "2f4f8f")
    for pos, label in ((0, "island"), (1, "frame")):
        s.say(VITREUS, f"emit bar_pick_pos {pos}")
        time.sleep(4)
        for mode in ("scrolling", "tiling", "stacking"):
            s.wm_action("set-mode", mode)
            s.settle()
            time.sleep(1)
            ms = s.metator_state()
            usable = {o["name"]: o["usable_area"] for o in ms["outputs"]}
            if label == "frame":
                check(all(u[0] - o["rect"][0] >= 40 and u[1] - o["rect"][1] >= 10 for o in ms["outputs"] for u in [usable[o["name"]]]),
                      f"[{label} {mode}] the frame's room is kept on every output ({usable})")
            else:
                check(all(u[1] - o["rect"][1] >= 62 for o in ms["outputs"] for u in [usable[o["name"]]]),
                      f"[{label} {mode}] the bar's room is kept on every output ({usable})")
            bad, n = edge_presses(s, "daily6-")
            s.shot(f"6-vitreus-{label}-{mode}")
            check(not bad, f"[{label} {mode}] every edge of every window takes its own presses ({len(bad)}/{n}: {bad[:4]})")
        if label == "frame":
            # The room is held by victi-hypr's daemon: ended, it is started
            # again and holds it again (metator lets a process's struts go
            # when it ends).
            pid = part_pid(s, "look:hypr")
            check(pid is not None, "victi-hypr's daemon runs")
            os.kill(pid, signal.SIGKILL)
            s.until(lambda: part_pid(s, "look:hypr") not in (None, pid), "victi-hypr's daemon started again", timeout=30)
            time.sleep(2)
            s.until(lambda: all(o["usable_area"][0] - o["rect"][0] >= 40 for o in s.metator_state()["outputs"]),
                    "the frame's room held again by the new daemon", timeout=20)
    s.say(VITREUS, "emit bar_pick_pos 0")
    s.wm_action("set-mode", "scrolling")
    for w in s.metator_state()["windows"]:
        if w["app_id"].startswith("daily6-"):
            s.wm_action("close-window", w["id"])
    time.sleep(2)

    # 4: the mode keys stay metator's, and the compat folder says the mode
    # (Vitreus's Settings shows it as VictiDE's Windows page's row:
    # vitreus_settings).
    def mode():
        return s.metator_state()["mode"]
    s.pointer(SIZE[0] // 2, SIZE[1] // 2)
    s.wm_action("focus-output", "HEADLESS-1")
    before = mode()
    s.chord("LeftMeta", " ")
    s.until(lambda: mode() != before, "Super+Space to switch the mode", timeout=10)
    now = mode()
    r = subprocess.run([hypr, "getoption", "general:layout"], env=look_env, capture_output=True, text=True, timeout=10)
    check(f"str: {now}" in r.stdout, f"general:layout is metator's mode ({r.stdout.strip()}, mode {now})")
    s.wm_action("set-mode", "scrolling")

    # 1: Display's Apply hands the layout to VictiDE's Settings, whose own
    # dialog keeps or reverts it (`victi-settings --try-displays`).
    s.stand_in("victi-settings", f'echo "$@" >> {s.rt}/victi-settings.ran')
    opened = len(s.ran("victi-settings"))
    s.say(VITREUS, "emit settings_toggle")
    s.until(lambda: panel(s) == "settings", "Vitreus's Settings", timeout=20)
    s.say(VITREUS, "fact set_page pg_disp")
    time.sleep(2)
    # Another scale for the first output, then Apply.
    s.say(VITREUS, "emit disp_pick_mon 0")
    s.say(VITREUS, "emit disp_pick_scale 3")
    time.sleep(0.5)
    s.say(VITREUS, "emit disp_apply")
    s.until(lambda: len(s.ran("victi-settings")) > opened, "VictiDE's Settings asked to try the displays", timeout=15)
    tried = s.ran("victi-settings")[-1]
    check(tried.startswith("--try-displays ") and "HEADLESS-1,on" in tried,
          f"Display's Apply asks VictiDE's Settings to try the layout ({tried})")
    s.stand_in("victi-settings", None)
    s.say(VITREUS, "fact panel none")

    # 3: the colours follow the wallpaper chosen in VictiDE's Settings
    # (`msg wallpaper`): Vitreus shows it (awww) and takes its colours
    # (bin/iris, VictiDE's port of Iris where Iris is not installed).
    def mint():
        return tuple(s.say(VITREUS, f"get pal_mint_{c}").strip().split()[-1] for c in "rgb")
    def shown():
        return subprocess.run(["awww", "query"], env=look_env, capture_output=True, text=True).stdout
    first = re.search(r"image: (\S+)", shown())
    seen, prev = [], mint()
    for name, rgb, acc in (("daily3-red", (60, 12, 16), (230, 120, 30)), ("daily3-blue", (10, 22, 60), (40, 200, 160))):
        pic = solid_png(os.path.join(s.out, name + ".png"), rgb, acc)
        s.msg("wallpaper", "set", pic)
        s.until(lambda: pic in subprocess.run(["awww", "query"], env=look_env, capture_output=True, text=True).stdout,
                f"Vitreus to show {name}", timeout=30)
        s.until(lambda: mint() != prev, f"Vitreus's colours from {name}", timeout=40)
        prev = mint()
        seen.append(prev)
        s.shot(f"3-vitreus-{name}")
    check(len(set(seen)) == 2, f"two wallpapers, two accents ({seen})")
    report["wallpaper_accents"] = seen
    # The wallpaper it showed before, back: the pictures of its Settings
    # that follow are not taken over a test picture's coloured band.
    if first:
        s.msg("wallpaper", "set", first.group(1))
        s.until(lambda: first.group(1) in shown(), "Vitreus's own wallpaper back", timeout=30)


# Vitreus's own pages of its Settings (rc2's had the Hyprland, Idle, Night
# mode, Lock screen, Greeter and Keybinds pages; patch 0012 draws VictiDE's
# pages in their place).
VITREUS_OWN_PAGES = ("pg_wall", "pg_glass", "pg_disp", "pg_hypr", "pg_idle", "pg_night", "pg_lock", "pg_keys",
                     "pg_greet", "pg_bar", "pg_ws", "pg_clock", "pg_theme", "pg_style", "pg_nt", "pg_vpn", "pg_sys",
                     "pg_addons", "pg_about")


def vget(s, name):
    """A fact, text or property of Vitreus's scene, as it says it. Asked
    again, up to three times, when its render was too busy to answer within
    the second the scene gives it (a loaded machine, not a wrong answer)."""
    for _ in range(3):
        said = s.say(VITREUS, f"get {name}").strip()
        if said != "? the render does not answer":
            return said
        time.sleep(0.5)
    return said


def said_number(said, what):
    """The number an answer of Vitreus's scene ends with; a failure that
    says what came instead (an empty answer, a word, an error)."""
    words = said.split()
    try:
        return float(words[-1])
    except (IndexError, ValueError):
        raise Failure(f"{what} of Vitreus's scene: not a number, it said {said!r}") from None


def vnum(s, name):
    """A number of Vitreus's scene (`said_number`)."""
    return said_number(vget(s, name), name)


# Vitreus's session buttons: the Power window of its control centre
# (Super+Escape through [shell.msg] "session"), each tile held as a person
# holds it (Vitreus acts on a tile held for 0.7 s, its one confirmation).
POWER_TILES = {0: "Lock", 1: "Sleep", 2: "Log out", 3: "Restart", 4: "Power off"}


def vitreus_zone_at(s, name, output=None):
    """A zone of Vitreus's scene by name, its centre on the desktop: in the
    copy of the scene on `output`, else in the one that shows its panel
    (`panel_scr`; each copy's surface covers its output)."""
    parts = s.describe(VITREUS)
    if output is None:
        output = copy_name(s, vget(s, "panel_scr").split()[-1]) or "HEADLESS-1"
    rect = next(o["rect"] for o in s.metator_state()["outputs"] if o["name"] == output)
    copy = copy_on(s, output)

    def walk(nodes):
        for n in nodes:
            if n.get("name", "").split("#")[0] == name and n.get("role") != "text":
                yield n
            yield from walk(n.get("children", []))
    # One part a copy, named for it: "main (screen N)".
    found = [(p.get("name", ""), n) for p in parts for n in walk(p.get("nodes", []))]
    if not found:
        return None
    node = next((n for name, n in found if copy is not None and name.endswith(f"(screen {copy})")), found[0][1])
    return centre(node["box"], (rect[0], rect[1]))


def hold_at(s, x, y, seconds, shot=None):
    """The left button held at (x, y) for `seconds` (a picture taken
    half-way, if named), then let go."""
    s.pointer(int(x), int(y))
    time.sleep(0.2)
    s.debug(f"button {BTN_LEFT} press")
    time.sleep(seconds / 2)
    if shot:
        s.shot(shot)
    time.sleep(seconds / 2)
    s.debug(f"button {BTN_LEFT} release")


def vitreus_session_buttons(s, report):
    """Every session button of Vitreus pressed as a person presses it: the
    control centre's Power window opened by Super+Escape, each tile held
    with the pointer; the dashboard's power card; the launcher's Suspend
    and Lock session typed and chosen with Enter; `msg session reboot` and
    victi-hypr's `exec` of the session's words. Each leads to VictiDE's own
    request: the lock program, the (fake) logind's call, SIGTERM to the
    (stand-in) session launcher; never to `systemctl` or `loginctl` run by
    the look (stand-ins here: nothing on this machine is ever asked).
    Log out last: it ends the stand-in launcher. Pictures of the Power
    window, a tile half-held, the dashboard's card and a refusal."""
    first = "HEADLESS-1"
    rect = next(o["rect"] for o in s.metator_state()["outputs"] if o["name"] == first)
    mid = (rect[0] + rect[2] // 2, rect[1] + rect[3] // 2)
    for name in ("systemctl", "loginctl"):
        s.stand_in(name, f'echo "$@" >> {s.rt}/{name}.ran')
    out = report.setdefault("session_buttons", {})
    log_at = len(open(os.path.join(s.out, "shell.log"), errors="replace").read())

    def shell_log():
        with open(os.path.join(s.out, "shell.log"), errors="replace") as f:
            return f.read()[log_at:]

    def seen(ok, what, timeout=20):
        try:
            s.until(ok, what, timeout=timeout)
            return True
        except Failure as e:
            print(f"  --  {e}", flush=True)
            return False

    def logind_calls(name):
        return sum(1 for l in s.logind_lines if l.startswith(f"call {name} "))

    def power_window(by_key_only=False):
        s.say(VITREUS, "fact panel none")
        s.until(lambda: panel(s) == "none", "Vitreus's panels closed", timeout=20)
        s.pointer(*mid)
        time.sleep(0.5)
        s.chord("LeftMeta", "Escape")
        is_open = lambda: panel(s) == "controls" and vget(s, "panel_sub").endswith("powview")
        ok = seen(is_open, "Super+Escape to open Vitreus's Power window")
        if not ok and not by_key_only:
            # (An older package opened by its two facts can miss: the
            # buttons are still tried, the window opened by hand.)
            out.setdefault("Super+Escape missed; opened by hand", 0)
            out["Super+Escape missed; opened by hand"] += 1
            s.say(VITREUS, "fact panel controls")
            time.sleep(0.8)
            s.say(VITREUS, "fact panel_sub powview")
            seen(is_open, "the Power window opened by hand")
        time.sleep(1.6)
        return ok or (not by_key_only and is_open())

    def expect(what):
        """What a request of each kind leaves behind, read before the press."""
        n_lock = len(s.ran("victi-lock"))
        n = {k: logind_calls(k) for k in ("Suspend", "Reboot", "PowerOff")}
        n_sys = len(s.ran("systemctl")) + len(s.ran("loginctl"))
        return {
            "lock": lambda: len(s.ran("victi-lock")) > n_lock,
            "suspend": lambda: logind_calls("Suspend") > n["Suspend"],
            "reboot": lambda: logind_calls("Reboot") > n["Reboot"],
            "poweroff": lambda: logind_calls("PowerOff") > n["PowerOff"],
            "logout": lambda: s.launcher.poll() is not None,
            "system": lambda: len(s.ran("systemctl")) + len(s.ran("loginctl")) > n_sys,
        }

    def outcome(e, want, label):
        """Waits for `want`; says what came instead."""
        got = seen(e[want], f"{label}: VictiDE's {want}", timeout=15)
        extra = []
        if e["system"]():
            extra.append(f"the look ran {(s.ran('systemctl') + s.ran('loginctl'))[-1:]}")
        out[label] = "ok" if got and not extra else ("; ".join(extra) or "nothing happened")
        check(got and not extra, f"{label} leads to VictiDE's {want} ({out[label]})")
        return got

    # The Power window, its tiles where they are drawn.
    opened = power_window(by_key_only=True)
    out["Super+Escape opens the Power window"] = "ok" if opened else "no"
    check(opened, "Super+Escape opens Vitreus's Power window")
    s.shot("vitreus-session-01-power-window")
    s.dump("vitreus-session-power-window", VITREUS)
    # The keyboard: the window has it (Escape closes it), and opened again
    # by the same key it is the Power window again.
    s.key("Escape")
    closed = seen(lambda: panel(s) == "none", "Escape to close the Power window", timeout=5)
    out["Escape closes it"] = "ok" if closed else "no (the window has no keyboard)"
    check(closed, "Escape closes the Power window opened by Super+Escape (it has the keyboard)")
    again = power_window(by_key_only=True)
    out["Super+Escape again opens the Power window"] = "ok" if again else "no"
    check(again, "Super+Escape opens the Power window again after it was closed")
    # Right twice: the ring on Sleep; Return held: suspended.
    if again:
        s.key("Right")
        time.sleep(0.3)
        out["after Right"] = [vget(s, n) for n in ("pw_kf", "pw_kd", "panel_sub", "showing_sub", "panel")]
        s.key("Right")
        ring = seen(lambda: vget(s, "pw_kf").split()[-1:] in (["1"], ["1.0"]), "Right twice to put the ring on Sleep", timeout=5)
        time.sleep(0.6)
        s.shot("vitreus-session-07-keyboard-ring-on-sleep")
        e = expect("suspend")
        s.debug(f"key {KEYS['Return']} press")
        time.sleep(0.5)
        s.shot("vitreus-session-08-keyboard-return-held")
        time.sleep(0.6)
        s.debug(f"key {KEYS['Return']} release")
        if ring:
            outcome(e, "suspend", "Power window: Return held on Sleep")
        else:
            out["Power window: Return held on Sleep"] = f"no ring ({vget(s, 'pw_kf')})"
            check(False, "the keyboard's ring on Sleep")
            # Return alone, the ring put there by the scene's fact.
            s.say(VITREUS, "fact pw_kf 1")
            time.sleep(0.5)
            e = expect("suspend")
            s.debug(f"key {KEYS['Return']} press")
            time.sleep(1.1)
            s.debug(f"key {KEYS['Return']} release")
            out["Return held, the ring set by a fact"] = "suspended" if seen(e["suspend"], "Return held on Sleep", timeout=10) else "nothing"
        # Return let go early does nothing.
        if power_window():
            s.key("Right")
            e = expect("lock")
            s.debug(f"key {KEYS['Return']} press")
            time.sleep(0.3)
            s.debug(f"key {KEYS['Return']} release")
            time.sleep(2)
            out["Power window: Return let go early on Lock"] = "nothing (as meant)" if not e["lock"]() else "locked"
            check(not e["lock"](), "Return let go before 0.7 s does nothing")

    for i, want in ((1, "suspend"), (3, "reboot"), (4, "poweroff"), (0, "lock")):
        label = f"Power window: {POWER_TILES[i]} held"
        if not power_window():
            out[label] = "the window did not open"
            check(False, label)
            continue
        at = vitreus_zone_at(s, f"pw_t{i}")
        if at is None:
            out[label] = "no such tile"
            check(False, f"{label}: the tile is drawn")
            continue
        under = s.debug(f"under {int(at[0])} {int(at[1])}")
        out[label + " (under)"] = under
        e = expect(want)
        hold_at(s, *at, 1.0, shot=f"vitreus-session-02-held-{POWER_TILES[i].lower().replace(' ', '-')}" if i in (1, 4) else None)
        outcome(e, want, label)
        seen(lambda: panel(s) == "none", "the window to close once the tile shattered", timeout=10)
    # A short press does nothing (each tile acts only once held).
    power_window()
    at = vitreus_zone_at(s, "pw_t4")
    e = expect("poweroff")
    if at:
        s.click(int(at[0]), int(at[1]))
        time.sleep(2.5)
    out["Power window: Power off clicked, not held"] = "nothing (as meant)" if not e["poweroff"]() else "powered off"
    check(not e["poweroff"](), "a click on Power off without holding it does nothing")

    # A refusal is said: poweroff left out of [session] actions.
    s.write_config("shell.toml", SHELL_TOML + '[session]\nactions = ["lock", "logout", "suspend", "reboot"]\n')
    time.sleep(2)
    if power_window():
        at = vitreus_zone_at(s, "pw_t4")
        e = expect("poweroff")
        hold_at(s, *at, 1.0)
        time.sleep(3)
        s.shot("vitreus-session-03-refused")
        refused = not e["poweroff"]() and "not among the actions" in json.dumps(s.describe(VITREUS))
        out["Power off refused by [session] actions"] = "said in a notification" if refused else "not said"
        check(refused, "Power off left out of [session] actions: nothing done, and Vitreus's notification says why")
    s.write_config("shell.toml", SHELL_TOML)
    time.sleep(2)

    # The dashboard's power card: the power button slides the session row in.
    s.say(VITREUS, "fact panel none")
    s.say(VITREUS, "emit dash_toggle")
    if seen(lambda: vget(s, "dash_open").endswith("true"), "the dashboard"):
        time.sleep(1.5)
        pb = vitreus_zone_at(s, "dsh_pb")
        if pb:
            s.click(int(pb[0]), int(pb[1]))
            seen(lambda: vget(s, "dsh_pw").endswith("true"), "the dashboard's session row")
            time.sleep(1.2)
            s.shot("vitreus-session-04-dashboard-card")
            # dsh_po.$o, labelled with what each does.
            nodes = []
            def walk(ns):
                for n in ns:
                    if n.get("name", "").split("#")[0].startswith("dsh_po") and n.get("role") != "text":
                        nodes.append(n)
                    walk(n.get("children", []))
            for p in s.describe(VITREUS):
                walk(p.get("nodes", []))
            sleep = next((n for n in nodes if n.get("label") == "Sleep"), None)
            if sleep:
                e = expect("suspend")
                hold_at(s, *centre(sleep["box"], (rect[0], rect[1])), 1.0, shot="vitreus-session-05-dashboard-held")
                outcome(e, "suspend", "Dashboard: Sleep held")
            else:
                out["Dashboard: Sleep held"] = "no Sleep button"
                check(False, "the dashboard's Sleep button")
        if vget(s, "dash_open").endswith("true"):
            s.say(VITREUS, "emit dash_toggle")

    # The launcher, from the keyboard: Suspend, and Lock session.
    # (Words only those entries have: "Settings: Lock & power" has the others.)
    # (Its commands are a mode of their own: ">" first, as its chips say.)
    for query, want in (("suspend standby", "suspend"), ("lock session secure", "lock")):
        s.say(VITREUS, "fact panel none")
        s.pointer(*mid)
        time.sleep(0.3)
        s.chord("LeftMeta", "d")
        if seen(lambda: panel(s) == "launch", "the launcher"):
            # Typed once the look's surface has the keyboard: on a loaded
            # host the keys came before it and went nowhere (the field
            # empty, Enter did nothing).
            seen(lambda: any(l.get("focused") and l.get("mapped") for l in s.state().get("layers", [])),
                 "the launcher with the keyboard")
            time.sleep(1)
            # Its first key typed until it stays: the scene focuses the
            # field as the launcher opens, and its logic empties the field
            # when it hears of the opening; under load that came 1.5 s
            # later and emptied what had been typed meanwhile (the field
            # empty, Enter did nothing).
            for _ in range(4):
                s.chord("LeftShift", ".")
                if seen(lambda: vget(s, "lq") == ">", "the first key in the launcher's field", timeout=5):
                    time.sleep(1)
                    if vget(s, "lq") == ">":
                        break
                # Where the keys went: the keyboard's focus as the compositor has it.
                st = s.state()
                print("  --  the keyboard: " + json.dumps({
                    "wm": (st.get("wm") or {}).get("focus"),
                    "keyboard": {k: (st.get("keyboard") or {}).get(k) for k in ("grabbed", "popup")},
                    "layers": [
                        {k: l.get(k) for k in ("namespace", "layer", "focused", "keyboard_interactivity", "mapped")}
                        for l in st.get("layers", []) if l.get("mapped")
                    ],
                    "windows": [w.get("app_id") or w.get("title") for w in st.get("windows", []) if w.get("focused")],
                })[:1500], flush=True)
            s.type(query)
            time.sleep(1.2)
            s.shot(f"vitreus-session-09-launcher-{query.split()[0]}")
            out[f"Launcher: {query!r} typed"] = vget(s, "lq")
            e = expect(want)
            s.key("Return")
            outcome(e, want, f"Launcher: {query!r} and Enter")

    # VictiDE's own order without `now`: the look's own Power window opens,
    # nothing is done before it is held there.
    s.say(VITREUS, "fact panel none")
    time.sleep(1)
    e = expect("reboot")
    r = subprocess.run([s.shell, "msg", "session", "reboot"], env=s.env, capture_output=True, text=True, timeout=10)
    opens = seen(lambda: panel(s) == "controls" and vget(s, "panel_sub").endswith("powview"),
                 "msg session reboot to open Vitreus's Power window", timeout=10)
    out["msg session reboot"] = (f"exit {r.returncode} {r.stderr.strip()[:120]}; "
                                 + ("opens Vitreus's Power window" if opens else "nothing opens")
                                 + ("; rebooted at once" if e["reboot"]() else ""))
    check(r.returncode == 0 and opens and not e["reboot"](), f"msg session reboot opens Vitreus's own Power window ({out['msg session reboot']})")
    s.say(VITREUS, "fact panel none")

    # victi-hypr: a Hyprland shell's `exec` of the session's words.
    entry = part_pid(s, "look:entry")
    look_env = dict(s.env, **{k: v for k, v in environ_of(entry).items()
                              if k in ("PATH", "HYPRLAND_INSTANCE_SIGNATURE", "VICTI_LOOK_DIR", "VICTI_LOOK_TOKEN")})
    hypr = shutil.which("hyprctl", path=look_env["PATH"])
    for cmd, want in (("systemctl poweroff", "poweroff"), ("hyprlock", "lock"), ("loginctl lock-session", "lock")):
        e = expect(want)
        r = subprocess.run([hypr, "dispatch", "exec", cmd], env=look_env, capture_output=True, text=True, timeout=10)
        outcome(e, want, f"hyprctl dispatch exec {cmd}")
    check("asked past an inhibitor: Firefox" in shell_log(), "the restart past Firefox's inhibitor is said in the log")

    # Log out, last: held on the Power window, the session launcher is told
    # to end (SIGTERM), as VictiDE's session menu tells it.
    label = "Power window: Log out held"
    if power_window():
        at = vitreus_zone_at(s, "pw_t2")
        e = expect("logout")
        hold_at(s, *at, 1.0, shot="vitreus-session-06-held-log-out")
        if outcome(e, "logout", label):
            check(s.launcher.returncode == -signal.SIGTERM, f"log out sends SIGTERM to the session launcher ({s.launcher.returncode})")
    else:
        out[label] = "the window did not open"
        check(False, label)
    with open(os.path.join(s.out, "vitreus-session.json"), "w") as f:
        json.dump(out, f, indent=1)
    for k, v in out.items():
        print(f"  {k}: {v}", flush=True)


def vitreus_own_pages(s, prefix):
    """Every page of Vitreus's own Settings it has (those `fact set_page`
    takes), photographed as OUTDIR/PREFIX-PAGE.png."""
    s.say(VITREUS, "fact panel none")
    time.sleep(1)
    s.say(VITREUS, "emit settings_toggle")
    s.until(lambda: panel(s) == "settings", "Vitreus's Settings", timeout=20)
    had = []
    for p in VITREUS_OWN_PAGES:
        s.say(VITREUS, f"fact set_page {p}")
        time.sleep(1.5)
        if vget(s, "set_page").split()[-1:] != [p]:
            continue
        s.shot(f"{prefix}-{p}")
        had.append(p)
    s.say(VITREUS, "fact panel none")
    return had


def vitreus_settings(s, report, run_dir):
    """VictiDE's settings in Vitreus's Settings (patch 0012, `msg settings`):
    every page of the interface in its sidebar, each drawn and photographed;
    no setting twice; a row of each kind changed there, its file and its
    effect checked (metator.toml, limen.toml, shell.toml, victi.toml, each
    taken without logging in again); VictiDE's Settings window shows a
    change made there and the row follows a change made in the window."""
    conf = s.config

    def conf_text(name):
        try:
            with open(os.path.join(conf, name)) as f:
                return f.read()
        except OSError:
            return ""

    # rc2's pages that were VictiDE's are gone: their settings are drawn once,
    # from VictiDE's settings interface.
    for gone in ("hyprland", "idle", "nightmode", "lockscreen", "greeter", "keybinds", "niri"):
        check(not os.path.exists(os.path.join(run_dir, "pages", f"{gone}.plm")), f"Vitreus's {gone} page is gone")
    # The earlier checks' windows go first: under the panel's glass they
    # showed as a coloured block across the pages photographed here.
    stubs = set()
    for name, p in s.procs:
        if name.startswith("stub-") and p.poll() is None:
            stubs.add(name[len("stub-"):])
            p.terminate()
    s.until(lambda: not [w for w in s.windows() if w["app_id"] in stubs], "the earlier checks' windows gone", timeout=20)
    pages = json.loads(s.msg("settings", "pages"))
    rows_of = {p["id"]: json.loads(s.msg("settings", "rows", p["id"])) for p in pages}
    ids = [r["id"] for rows in rows_of.values() for r in rows]
    check(len(ids) == len(set(ids)), f"no setting on two pages ({len(ids)} rows, "
          f"{sorted({i for i in ids if ids.count(i) > 1})[:6]} twice)")
    report["settings_pages"] = {p["id"]: len(rows_of[p["id"]]) for p in pages}

    s.say(VITREUS, "fact panel none")
    time.sleep(1)
    s.say(VITREUS, "emit settings_toggle")
    s.until(lambda: panel(s) == "settings", "Vitreus's Settings", timeout=20)
    s.until(lambda: vget(s, "vd_ok").endswith("true"), "VictiDE's pages in Vitreus's sidebar", timeout=30)
    n = int(vnum(s, "vd_n"))
    check(n == min(len(pages), 18), f"every page of VictiDE's in the sidebar ({n} of {len(pages)})")
    ats = {int(vnum(s, f"vd_at_{g}")) for g in range(18)}
    # Every page the settings interface lists has a glyph in the sidebar
    # (its own, or the generic one for an icon Vitreus has none for), and
    # every icon VictiDE gives its pages is one Vitreus draws.
    glyphs = int(vnum(s, "vd_glyphs"))
    generic = int(vnum(s, "vd_generic"))
    check(glyphs == n, f"every page in the sidebar has a glyph ({glyphs} of {n})")
    icons = sorted({p.get("icon", "") for p in pages[:n]})
    check(generic == 0, f"each page its own glyph, none the generic one ({generic}; VictiDE's icons {icons})")
    check(all(i in ats for i in range(n)), f"each of VictiDE's pages with its glyph (rows {sorted(ats)})")
    def page_index(pid):
        return next(i for i, p in enumerate(pages) if p["id"] == pid)

    def shown(rows):
        """The rows as the page draws them (logic/victi_settings.luau,
        `expand`): a list's or a set of records' row, then a row for each of
        its entries."""
        out = []
        for r in rows:
            out.append(r)
            if r["kind"] in ("list", "records"):
                out.extend({"id": r["id"], "kind": "item", "label": it.get("label") or ""}
                           for it in r.get("items") or [])
        return out

    # The scene draws a page's rows in 16 slots, row r in slot r mod 16, for
    # the rows round the part in view (logic/victi_settings.luau, `fill`).
    base = []

    def slot(i, field):
        return vget(s, f"vd_rows.{i % 16 + base[0]}.{field}")

    def drawn(i):
        return slot(i, "idx").split()[-1:] == [str(i)]

    def number(name):
        try:
            return float(vget(s, name).split()[-1])
        except (ValueError, IndexError):
            return None
    # The logic says when the slots hold the rows round a scroll
    # (`vd_filled`) and how many rows the page has laid out (`vd_laid`,
    # patch 0046): waited on, as long as the machine's load asks, in place
    # of a fixed pause that a busy machine outran (a page read short of its
    # rows). A package without them: the pause.
    signals = number("vd_filled") is not None

    def patience():
        try:
            return max(1.0, os.getloadavg()[0] / (os.cpu_count() or 1))
        except OSError:
            return 1.0

    def scrolled(y):
        s.say(VITREUS, f"fact vd_scroll_to {y}", f"emit vd_scrolled {y}")
        if signals:
            s.until(lambda: number("vd_filled") == float(y), f"the rows round {y} in their slots",
                    timeout=20 * patience())
        else:
            time.sleep(0.4)

    def scroll_to(i):
        y, h = 0, vnum(s, "vd_h")
        while y <= h:
            scrolled(y)
            if drawn(i):
                return
            y += 200
        raise Failure(f"row {i} never drawn")

    def row(i, field):
        """Row i of the page open, as drawn (scrolled to it if it is not)."""
        if not drawn(i):
            scroll_to(i)
        return slot(i, field)

    def open_page(pid):
        i = page_index(pid)
        s.until(lambda: panel(s) != "?", "Vitreus's scene to answer", timeout=20 * patience())
        if panel(s) not in ("settings", "?"):
            s.say(VITREUS, "emit settings_toggle")
            s.until(lambda: panel(s) == "settings", "Vitreus's Settings open again", timeout=20 * patience())
        s.say(VITREUS, "fact set_page pg_victi", f"fact vd_sel {i}", f"emit vd_page {i}")
        want = pages[i]["title"]
        s.until(lambda: vget(s, "vd_title").endswith(want), f"VictiDE's {pid} page drawn", timeout=20 * patience())
        # The page as it is now: a change made on another page can change
        # its rows (the Shortcuts page's Plugins section, say).
        rows_of[pid] = json.loads(s.msg("settings", "rows", pid))
        rows = rows_of[pid]
        if not base:
            first = rows[0]["label"]
            s.until(lambda: vget(s, "vd_rows.0.label").endswith(first) or vget(s, "vd_rows.1.label").endswith(first),
                    "the first row drawn", timeout=20 * patience())
            base.append(0 if vget(s, "vd_rows.0.label").endswith(first) else 1)
        s.until(lambda: slot(0, "label").endswith(rows[0]["label"]) and drawn(0), f"the first row of {pid} drawn",
                timeout=20 * patience())
        if signals:
            n = len(shown(rows))
            try:
                s.until(lambda: number("vd_laid") == n, f"VictiDE's {pid} page laid out ({n} rows)", timeout=20 * patience())
            except Failure:
                raise Failure(f"VictiDE's {pid} page: {number('vd_laid')} rows laid out, the interface has {n} "
                              f"(now {len(shown(json.loads(s.msg('settings', 'rows', pid))))})")

    def walk(pid):
        """Every row of the page drawn, scrolling down it: what each slot shows is its row's."""
        rows, seen, bad = shown(rows_of[pid]), set(), []
        h = vnum(s, "vd_h")
        y = 0
        while True:
            scrolled(y)
            for k in range(16):
                name = f"vd_rows.{k + base[0]}"
                if not vget(s, f"{name}.use").endswith("true"):
                    continue
                r = int(vnum(s, f"{name}.idx"))
                label = vget(s, f"{name}.label")
                if r < len(rows) and label.endswith(rows[r]["label"]):
                    seen.add(r)
                else:
                    bad.append((r, label))
            if y >= h - 480:
                break
            y = min(y + 300, max(0, h - 480))
        scrolled(0)
        return seen, bad

    # Every page walked, and photographed (the first screen of each).
    for p in pages:
        open_page(p["id"])
        time.sleep(1)
        s.shot(f"uset-after-{p['id']}")
        h = vnum(s, "vd_h")
        if h > 640:
            # and its next screen, for a long page
            y = min(440, h - 480)
            scrolled(y)
            time.sleep(1)
            s.shot(f"uset-after-{p['id']}-2")
        seen, bad = walk(p["id"])
        drawn_rows = shown(rows_of[p["id"]])
        check(len(seen) == len(drawn_rows) and not bad,
              f"every row of {p['id']} drawn ({len(seen)} of {len(drawn_rows)}; wrong: {bad[:3]})")
    s.say(VITREUS, "fact panel none")
    time.sleep(1)
    report["vitreus_own_pages"] = vitreus_own_pages(s, "uset-after")

    def index(pid, rid):
        return next(i for i, r in enumerate(shown(rows_of[pid])) if r["id"] == rid)

    def live_row(rid):
        return json.loads(s.msg("settings", "get", rid))

    def logged(name):
        try:
            with open(os.path.join(s.out, f"{name}.log"), errors="replace") as f:
                return f.read()
        except OSError:
            return ""

    kinds = {}
    # What did not hold, said at the end (the other kinds are still tried).
    problems = []

    def soft(ok, what, timeout=15 * patience()):
        try:
            s.until(ok, what, timeout=timeout)
            return True
        except Failure as e:
            problems.append(str(e))
            print(f"  --  {e}", flush=True)
            return False

    # A choice side by side (metator.toml): the arrangement, taken at once.
    open_page("windows")
    i = index("windows", "wm_mode")
    s.say(VITREUS, f"emit vd_pick {i * 10 + 1}")
    s.until(lambda: re.search(r'(?m)^mode = "tiling"', conf_text("metator.toml")), "wm_mode written to metator.toml", timeout=15 * patience())
    soft(lambda: s.metator_state()["mode"] == "tiling", "metator in the tiling arrangement, at once")
    s.until(lambda: row(i, "sel").endswith("1"), "the row showing Tiling", timeout=10)
    kinds["choice (side by side)"] = "wm_mode: metator.toml, metator tiles at once"

    # A switch (metator.toml): focus follows the mouse, at once.
    for k in range(2):
        s.wm_action("focus-output", "HEADLESS-1")
        s.window(f"uset-{k}", "2f4f8f" if k else "8f4f2f")
    s.say(VITREUS, "fact panel none")
    time.sleep(1)
    i = index("windows", "follows_mouse")
    s.say(VITREUS, f"emit vd_toggle {i}")
    s.until(lambda: "follows_mouse = true" in conf_text("metator.toml"), "follows_mouse written to metator.toml", timeout=15 * patience())
    time.sleep(1)
    rects = {w["app_id"]: w["rect"] for w in s.windows() if w["app_id"].startswith("uset-")}
    followed = True
    for app in ("uset-1", "uset-0"):
        x, y, w, h = rects[app][:4]
        s.pointer(int(x + w / 2), int(y + h / 2))
        if not soft(lambda: (s.metator_state().get("focus") or {}).get("app_id") == app,
                    f"{app} focused by the pointer alone", timeout=10):
            followed = False
            s.shot("uset-follows-mouse")
            print(f"  --  rects {rects}, under the pointer: {s.debug(f'under {int(x + w / 2)} {int(y + h / 2)}')}, "
                  f"metator's focus {s.metator_state().get('focus')}", flush=True)
            break
    kinds["switch"] = "follows_mouse: metator.toml" + (", the pointer focuses at once" if followed else ", NOT followed")

    # A slider (metator.toml): the windows' corners, drawn at once.
    i = index("windows", "effects_corner_radius")
    s.say(VITREUS, f"emit vd_slide {i * 1000 + 250}")
    s.until(lambda: re.search(r"(?m)^corner_radius = 16", conf_text("metator.toml")), "the corners written to metator.toml", timeout=15 * patience())

    def radii():
        w = next((w for w in s.windows() if w["app_id"] == "uset-0"), {})
        return (w.get("effects") or {}).get("radii")
    soft(lambda: radii() and max(radii()) >= 15, "the window's corners round at once")
    s.until(lambda: "16" in row(i, "shown"), "the slider's value shown", timeout=10)
    kinds["slider"] = f"effects_corner_radius: metator.toml, limen draws radii {radii()}"
    s.say(VITREUS, f"emit vd_reset {i}")
    s.until(lambda: "corner_radius" not in conf_text("metator.toml"), "Reset takes the key out of the file", timeout=15 * patience())

    # A switch (limen.toml): window animations, taken without logging in again.
    page = next(p for p, rows in rows_of.items() if any(r["id"] == "motion_enabled" for r in rows))
    open_page(page)
    applied = logged("limen").count("settings applied")
    i = index(page, "motion_enabled")
    s.say(VITREUS, f"emit vd_toggle {i}")
    s.until(lambda: re.search(r"(?m)^enabled = false", conf_text("limen.toml")), "motion_enabled written to limen.toml", timeout=15 * patience())
    soft(lambda: logged("limen").count("settings applied") > applied, "limen to take limen.toml at once")
    s.say(VITREUS, f"emit vd_reset {i}")
    s.until(lambda: "enabled" not in conf_text("limen.toml"), "and back", timeout=15 * patience())
    kinds["switch (limen.toml)"] = "motion_enabled: limen.toml, limen: settings applied"

    # A command typed (shell.toml): the lock, run by the session's Lock at
    # once (`msg session lock`: the session menu's and Vitreus's power
    # menu's; Super+L is a binding of metator's that runs victi-lock itself).
    open_page("lock")
    i = index("lock", "lock_command")
    s.say(VITREUS, f"emit vd_edit {i}")
    s.until(lambda: vget(s, "vd_ed").endswith("true"), "the editor open", timeout=10)
    s.say(VITREUS, "text vd_field victi-lock --from-vitreus", "emit vd_save")
    s.until(lambda: re.search(r'(?m)^lock_command = \["victi-lock", "--from-vitreus"\]', conf_text("shell.toml")),
            "lock_command written to shell.toml (as its words)", timeout=15 * patience())
    s.say(VITREUS, "fact panel none")
    time.sleep(1)
    n0 = len(s.ran("victi-lock"))
    s.msg("session", "lock")
    if soft(lambda: len(s.ran("victi-lock")) > n0, "the session's Lock to lock", timeout=20 * patience()):
        soft(lambda: "--from-vitreus" in s.ran("victi-lock")[-1], f"the lock command set in Vitreus run at once ({s.ran('victi-lock')[-1:]})", timeout=1)
    kinds["typed (words)"] = "lock_command: shell.toml, the session's Lock runs it at once"
    open_page("lock")
    s.say(VITREUS, f"emit vd_reset {i}")
    s.until(lambda: "--from-vitreus" not in conf_text("shell.toml"), "the lock command reset", timeout=15 * patience())

    # A value refused: why, under the row, nothing written.
    before = conf_text("shell.toml")
    page = next(p for p, rows in rows_of.items() if any(r["id"] == "idle_after" for r in rows))
    open_page(page)
    i = index(page, "idle_after")
    s.say(VITREUS, f"emit vd_edit {i}", "text vd_field -5", "emit vd_save")
    s.until(lambda: vget(s, "vd_ed_bad").endswith("true"), "the value refused", timeout=10)
    check(conf_text("shell.toml") == before, f"a refused value writes nothing ({vget(s, 'vd_ed_msg')})")
    s.say(VITREUS, "emit vd_cancel")

    # What Vitreus has a control of its own for (its manifest's
    # [shell.owns]): the row says which of its pages, and is a way there,
    # not a second control. The accent, the font and the wallpaper: once.
    open_page("appearance")
    rows_of["appearance"] = json.loads(s.msg("settings", "rows", "appearance"))
    owned = {r["id"]: r["owner"] for r in rows_of["appearance"] if r.get("owner")}
    check(owned.get("accent") == "Theme" and owned.get("font") == "Theme" and owned.get("wp_path") == "Wallpaper"
          and "wp_login_screen" not in owned, f"the accent, the font and the wallpaper are Vitreus's own pages' ({owned})")
    i = index("appearance", "accent")
    s.until(lambda: said_number(row(i, "kind"), f"row {i}'s kind") == 6 and "Theme" in row(i, "shown"), "the accent row a way to Theme", timeout=10)
    s.say(VITREUS, f"emit vd_open {i}")
    s.until(lambda: vget(s, "set_page").endswith("pg_theme"), "the accent row opens Vitreus's Theme page", timeout=10)
    time.sleep(2)
    s.shot("uset-owned-theme")
    open_page("appearance")
    i = index("appearance", "wp_path")
    s.say(VITREUS, f"emit vd_open {i}")
    s.until(lambda: vget(s, "set_page").endswith("pg_wall"), "the wallpaper rows open Vitreus's Wallpaper page", timeout=10)
    # The accent is still VictiDE's setting, set and read through the
    # interface as any other (VictiDE's Settings window keeps its own row).
    r = json.loads(s.msg("settings", "set", "accent", "#3f7fbf"))
    check(r["owner"] == "Theme" and '"#3f7fbf"' in conf_text("victi.toml"), "the accent still written to victi.toml through the interface")
    s.msg("settings", "reset", "accent")
    kinds["owned"] = f"accent, font, wallpaper: Vitreus's {sorted(set(owned.values()))} pages; the rows open them"

    # A choice stepped through (a list longer than three, or long names).
    step = next(((p, j, r) for p, rows in rows_of.items() for j, r in enumerate(shown(rows))
                 if r["kind"] == "choice" and r["id"] != "look" and r["enabled"] and not r.get("owner")
                 and (len(r["choices"]) > 3 or any(len(c["label"]) > 9 for c in r["choices"]))), None)
    if step:
        p, j, r = step
        open_page(p)
        s.say(VITREUS, f"emit vd_step {j * 10 + 1}")
        s.until(lambda: live_row(r["id"])["value"] != r["value"], f"{r['id']} stepped to its next choice", timeout=15 * patience())
        check(live_row(r["id"])["modified"] or live_row(r["id"])["value"] != r["default"], f"{r['id']} written to {r['file']}")
        kinds["choice (stepped)"] = f"{r['id']}: {r['file']}"
        s.say(VITREUS, f"emit vd_reset {j}")

    # A shortcut (metator.toml): recorded from the keys pressed, metator obeys it at once.
    open_page("shortcuts")
    rows_of["shortcuts"] = json.loads(s.msg("settings", "rows", "shortcuts"))
    rows = shown(rows_of["shortcuts"])
    j = next(j for j, r in enumerate(rows) if r["kind"] == "binding" and "close" in (r["label"] + r["help"]).lower())
    old = rows[j]
    s.say(VITREUS, f"emit vd_edit {j}")
    s.until(lambda: vget(s, "vd_rec").endswith("true"), "the shortcut's recorder", timeout=10)
    s.chord("LeftCtrl", "LeftAlt", "k")
    recorded = False
    try:
        s.until(lambda: vget(s, "vd_field").endswith("Ctrl+Alt+K"), "the keys recorded", timeout=5)
        recorded = True
    except Failure:
        s.say(VITREUS, "text vd_field Ctrl+Alt+K")
    s.say(VITREUS, "emit vd_save")
    s.until(lambda: "Ctrl+Alt+K" in conf_text("metator.toml"), "the shortcut written to metator.toml", timeout=15 * patience())
    s.say(VITREUS, "fact panel none")
    time.sleep(1.5)
    x, y, w, h = rects["uset-1"][:4]
    s.click(int(x + w / 2), int(y + h / 2))
    soft(lambda: (s.metator_state().get("focus") or {}).get("app_id") == "uset-1", "uset-1 focused by a click", timeout=10)
    s.chord("LeftCtrl", "LeftAlt", "k")
    soft(lambda: not windows_of(s, "uset-1"), "the new shortcut closes the window at once")
    kinds["shortcut"] = f"{old['id']} ({old['label']}): metator.toml, metator obeys Ctrl+Alt+K at once" + \
        ("" if recorded else " (typed: the keys did not reach the recorder)")
    open_page("shortcuts")
    rows = shown(json.loads(s.msg("settings", "rows", "shortcuts")))
    j = next(j for j, r in enumerate(rows) if r["id"] == old["id"])
    s.say(VITREUS, f"emit vd_edit {j}", f"text vd_field {old['value'] or ''}", "emit vd_save")
    s.until(lambda: "Ctrl+Alt+K" not in conf_text("metator.toml"), "the shortcut set back", timeout=15 * patience())

    # A shortcut added: it alone is marked changed (not a default that does
    # the same thing as another), and its own page removes it (patch 0018).
    s.msg("settings", "add", "bindings", '{ action = "spawn", chord = "Ctrl+Alt+J", command = "true" }')
    s.until(lambda: "Ctrl+Alt+J" in conf_text("metator.toml"), "the added shortcut written", timeout=15 * patience())
    open_page("shortcuts")
    rows_of["shortcuts"] = json.loads(s.msg("settings", "rows", "shortcuts"))
    rows = shown(rows_of["shortcuts"])
    dots = [r["value"] for r in rows if r["kind"] == "binding" and r.get("modified")]
    check(dots == ["Ctrl+Alt+J"], f"only the added shortcut is marked changed ({dots})")
    j = next(j for j, r in enumerate(rows) if r["kind"] == "binding" and r.get("value") == "Ctrl+Alt+J")
    scroll_to(j)
    # in view, not only among the rows drawn round it
    y = max(0, said_number(slot(j, "y"), f"row {j}'s y") - 300)
    scrolled(y)
    time.sleep(1)
    s.shot("uset-after-shortcuts-added")
    record = rows[j]["record"]
    s.say(VITREUS, f"emit vd_item {j * 10 + 3}")
    fields = json.loads(s.msg("settings", "rows", record))
    k = len(fields) + 1
    s.until(lambda: drawn(1) and "\u2039" in slot(0, "label") and slot(1, "label").endswith(fields[0]["label"]),
            "the added shortcut's own page", timeout=15 * patience())
    scroll_to(k)
    s.until(lambda: slot(k, "label").endswith("Remove this shortcut"), "Remove on the shortcut's own page", timeout=15 * patience())
    time.sleep(1)
    s.shot("uset-after-shortcut-own-page-remove")
    s.say(VITREUS, f"emit vd_open {k}")
    s.until(lambda: "Ctrl+Alt+J" not in conf_text("metator.toml"), "the added shortcut removed from its own page", timeout=15 * patience())
    rows_of["shortcuts"] = json.loads(s.msg("settings", "rows", "shortcuts"))
    check(not any(r.get("modified") for r in shown(rows_of["shortcuts"]) if r["kind"] == "binding"),
          "after its removal no shortcut is marked changed")

    # A new window rule's page: each field's example in its own units.
    open_page("rules")
    rows_of["rules"] = json.loads(s.msg("settings", "rows", "rules"))
    j = next(j for j, r in enumerate(shown(rows_of["rules"])) if r["kind"] == "records")
    s.say(VITREUS, f"emit vd_open {j}")
    s.until(lambda: drawn(0) and "\u2039" in slot(0, "label") and slot(0, "label").endswith("Window rules"),
            "a new window rule's page", timeout=15 * patience())
    time.sleep(1)
    s.shot("uset-after-rule-new")
    fields = {r["id"].split(":")[-1]: r for r in json.loads(s.msg("settings", "rows", "rules:new", "{ }"))}
    examples = {k: fields[k].get("placeholder") for k in ("blur", "corner", "opacity") if k in fields}
    check(examples == {"blur": "16", "corner": "12", "opacity": "0.9"},
          f"a new rule's fields give examples in their units ({examples})")
    h = vnum(s, "vd_h")
    y = max(0, h - 480)
    scrolled(y)
    time.sleep(1)
    s.shot("uset-after-rule-new-end")
    s.say(VITREUS, "fact vd_scroll_to 0", "emit vd_scrolled 0", "emit vd_open 0")

    # The parts only VictiDE's Settings draws: one button, that opens it there.
    s.stand_in("victi-settings", f'echo "$@" >> {s.rt}/victi-settings.ran')
    hand = next(((p, j, r) for p, rows in rows_of.items() for j, r in enumerate(shown(rows))
                 if r["kind"] == "open" and r["id"] != "open:displays:arrangement" and not r.get("owner")), None)
    if hand:
        p, j, r = hand
        opened = len(s.ran("victi-settings"))
        open_page(p)
        s.say(VITREUS, f"emit vd_open {j}")
        s.until(lambda: len(s.ran("victi-settings")) > opened, f"{r['id']} to open VictiDE's Settings", timeout=15 * patience())
        check(r["value"] in s.ran("victi-settings")[-1] and panel(s) == "none",
              f"{r['id']} opens VictiDE's Settings on {r['value']} and the panel goes ({s.ran('victi-settings')[-1]})")
        kinds["button (hand-off)"] = f"{r['id']}: victi-settings {s.ran('victi-settings')[-1]}"
    s.stand_in("victi-settings", None)
    open_page("displays")
    i = index("displays", "open:displays:arrangement")
    s.say(VITREUS, f"emit vd_open {i}")
    s.until(lambda: vget(s, "set_page").endswith("pg_disp"), "Arrange opens Vitreus's own Display page", timeout=10)

    # VictiDE's Settings window and the row, in step both ways (victi.toml).
    settings_bin = os.environ.get("VICTI_SETTINGS") or os.path.join(ROOT, "victi-settings", "target", "release", "victi-settings")
    if os.path.exists(settings_bin):
        s.say(VITREUS, "fact panel none")
        time.sleep(1)
        log = os.path.join(s.out, "victi-settings.log")
        s.spawn("victi-settings", [settings_bin, "--config-dir", conf, "--page", "appearance"],
                env=dict(s.env, VICTI_SETTINGS_DEBUG_KEYS="1"))
        s.until(lambda: any(w["app_id"] == "victi-settings" and w["focused"] for w in s.windows()), "VictiDE's Settings focused", timeout=60)

        def said():
            try:
                return open(log, errors="replace").read()
            except OSError:
                return ""

        def focus_scheme():
            mark = len(said())
            s.key("Right")
            time.sleep(0.4)
            for _ in range(8):
                if "focus row scheme" in said()[mark:]:
                    break
                s.key("Down")
                time.sleep(0.3)
            return said()[mark:]
        out = focus_scheme()
        check("focus row scheme" in out, "the window's Style row focused")
        open_page("appearance")
        i = index("appearance", "scheme")
        theirs = "light" if "shows scheme dark" in out.lower() else "dark"
        s.say(VITREUS, f"emit vd_pick {i * 10 + (0 if theirs == 'light' else 1)}")
        s.until(lambda: f'scheme = "{theirs}"' in conf_text("victi.toml"), f"Style {theirs} written to victi.toml", timeout=15 * patience())
        s.say(VITREUS, "fact panel none")
        s.until(lambda: "reloaded victi.toml" in said(), "VictiDE's Settings to read it at once", timeout=15 * patience())
        mark = len(said())
        s.key("Down")
        time.sleep(0.4)
        s.key("Up")
        s.until(lambda: f"shows scheme {theirs}" in said()[mark:].lower(), f"VictiDE's Settings showing Style {theirs}", timeout=15 * patience())
        s.shot("uset-app-follows-vitreus")
        back = "dark" if theirs == "light" else "light"
        s.key("Right" if back == "dark" else "Left")
        s.until(lambda: f'scheme = "{back}"' in conf_text("victi.toml"), "the window setting it back", timeout=15 * patience())
        s.until(lambda: row(i, "sel").endswith("1" if back == "dark" else "0"), "Vitreus's row following the window", timeout=15 * patience())
        kinds["window and row in step"] = f"scheme: set {theirs} in Vitreus, shown by VictiDE's Settings; set {back} there, shown by Vitreus"
        s.say(VITREUS, "emit settings_toggle")
        time.sleep(1)
        s.say(VITREUS, "fact set_page pg_victi")
        time.sleep(2)
        s.shot("uset-vitreus-follows-app")
        s.say(VITREUS, "fact panel none")
        w = next((w for w in s.windows() if w["app_id"] == "victi-settings"), None)
        if w:
            s.wm_action("close-window", str(w["id"]))
    else:
        print(f"  --  no victi-settings at {settings_bin}: the window's side not checked", flush=True)

    for w in s.windows():
        if w["app_id"].startswith("uset-"):
            s.wm_action("close-window", str(w["id"]))
    s.wm_action("set-mode", "scrolling")
    report["settings_kinds"] = kinds
    report["settings_problems"] = problems
    for k, v in kinds.items():
        print(f"  ..  {k}: {v}", flush=True)
    check(not problems, f"every kind's change taken at once ({problems})")


def vitreus_plugins(s, report):
    """A plugin under Vitreus, with no patch to either: its indicator a tray
    item on both outputs (title, its own picture as pixels, its menu with a
    submenu), a press opening its popup drawn by VictiDE in Vitreus's style
    at the press, inside the room, away from the bar; a theme change
    restyling the open popup; Escape and a press outside closing it; its
    widget inside the room under Vitreus's panels; disabled, the item, the
    popup and the widget gone."""
    POP = "victi-plugpop"
    for pid in ("e2e-kit",):
        r = subprocess.run([s.victi_plugin, "approve", pid], env=s.env, capture_output=True, text=True, timeout=20)
        check(r.returncode == 0, f"victi-plugin approve {pid} ({r.stderr.strip()})")
    check(s.msg("plugin", "enable", "e2e-kit") == "", "e2e-kit turned on under Vitreus")
    s.until(lambda: plugin_list(s)["e2e-kit"]["state"] == "running", "e2e-kit running", timeout=30)

    def items(prefix="Kit"):
        out = []

        def walk(nodes):
            for n in nodes:
                if (n.get("label") or "").startswith(prefix) and n.get("role") != "text":
                    yield n
                yield from walk(n.get("children", []))
        for p in s.describe(VITREUS):
            m = re.search(r"screen (\d+)", p.get("name", ""))
            k = int(m.group(1)) if m else 0
            out += [(k, n["box"]) for n in walk(p.get("nodes", [])) if not n.get("off_view") and n.get("active", True)]
        return sorted(out)
    s.say(VITREUS, "fact panel none")
    s.until(lambda: len({k for k, _ in items()}) >= 2, "its tray item on both outputs", timeout=60)
    check(True, f"the plugin's item in Vitreus's tray on both outputs ({items()})")
    s.shot("vitreus-plugin-tray")

    def style():
        return json.loads(s.msg("look", "style"))
    packed = lambda c: int(c.lstrip("#"), 16)
    k, box = items()[0]
    at = centre(box, (SIZE[0] * k, 0))
    s.click(*at)
    s.until(lambda: s.get(POP, "pop.key") == "e2e-kit" and s.get(POP, "shown") == "true", "its popup open", timeout=20)
    # The tray says where it was clicked (Activate x y, scaena's press point),
    # so the popup goes by the icon, not the middle of the bar's edge.
    ax, ay = float(s.get(POP, "pop.ax")), float(s.get(POP, "pop.ay"))
    gx, gy = box[0] + SIZE[0] * k, box[1]
    report["popup_anchor"] = {"anchor": [ax, ay], "icon": [gx, gy, box[2], box[3]],
                              "popup": [s.get(POP, f"pop.{c}") for c in "xywh"]}
    check(gx <= ax <= gx + box[2] and gy <= ay <= gy + box[3],
          f"the popup's anchor in the icon's rect ({report['popup_anchor']})")
    px, pw = float(s.get(POP, "pop.x")), float(s.get(POP, "pop.w"))
    check(px <= ax - SIZE[0] * k <= px + pw, f"and the popup across it ({report['popup_anchor']})")
    st = style()
    check(int(float(s.get(POP, "ls_fg"))) == packed(st["colors"]["fg"])
          and int(float(s.get(POP, "ls_surface_0"))) == packed(st["colors"]["surface_0"]),
          "the popup is in Vitreus's colours")
    check(float(s.get(POP, "ls_r_panel")) == float(st["radius"]["panel"]), "and its corners")
    y = float(s.get(POP, "pop.y"))
    check(y >= st["room"]["top"], f"under Vitreus's bar, inside the room ({y} >= {st['room']['top']})")
    pic = s.get(POP, "plg_pic0")
    report["popup_picture"] = {"path": pic, "shown": s.get(POP, "plg_p0"), "exists": os.path.exists(pic),
                               "box": [s.get(POP, f"plg_p0{c}") for c in "xywh"]}
    check(os.path.exists(pic) and s.get(POP, "plg_p0") == "true", f"its canvas's picture given to the popup ({report['popup_picture']})")
    time.sleep(1.5)
    s.settle()
    s.shot("vitreus-plugin-popup")
    # The keyboard in it: Tab along, Space presses the switch.
    s.key("Tab")
    s.until(lambda: float(s.get(POP, "pk") or -1) >= 0, "the ring in the popup")
    # A theme change restyles it while it is open.
    data = os.path.join(s.env["XDG_DATA_HOME"], "pleamar", "vitreus")
    themes = json.load(open(os.path.join(data, "themes.json")))["themes"]
    retro = next(i for i, t in enumerate(themes) if t.get("id") == "retro")
    s.say(VITREUS, f"emit theme_pick {retro}")
    s.until(lambda: style().get("shape") == "retro", "Retro's style told", timeout=30)
    s.until(lambda: int(float(s.get(POP, "ls_fg"))) == packed(style()["colors"]["fg"]), "the open popup restyled", timeout=10)
    check(s.get(POP, "scheme") in ("light", "1"), f"in Retro's scheme ({s.get(POP, 'scheme')})")
    time.sleep(1.5)
    s.settle()
    s.shot("vitreus-plugin-popup-retro")
    s.key("Escape")
    s.until(lambda: s.get(POP, "shown") == "false", "Escape closed it")
    # A press on the item again opens it; a second press closes it.
    s.click(*at)
    s.until(lambda: s.get(POP, "shown") == "true", "opened again")
    s.say(VITREUS, "fact panel none")
    s.click(*at)
    s.until(lambda: s.get(POP, "shown") == "false", "a second press closed it")
    s.say(VITREUS, f"emit theme_pick 0")
    s.until(lambda: style().get("shape") == "glass", "Glass again", timeout=30)

    # Its widget: inside the room, below the look's panels.
    wid = s.msg("widgets", "add", "plugin:e2e-kit", "HEADLESS-1")
    check(wid.startswith("plugin"), f"a widget of the plugin ({wid!r})")
    WID = "victi-widgets-HEADLESS-1"
    def placed():
        # Read whole: the scene's text may be asked while it is set.
        try:
            lay = json.loads(s.get(WID, "wid.layout") or "")
        except ValueError:
            return None
        return next((x for x in lay if isinstance(x, dict) and x.get("kind") == "plugin:e2e-kit"), None)
    # The widgets' scene may be started again as the new kind comes: the
    # place kept from the read that found it.
    found = {}
    s.until(lambda: found.setdefault("w", placed()) is not None or found.pop("w"), "the widget's scene", timeout=60)
    w = found["w"]
    room = style()["room"]
    check(w["y"] >= room["top"] and w["x"] >= room["left"], f"the widget inside the room ({w['x']}, {w['y']}; {room})")
    s.until(lambda: s.layer(WID) is not None, f"the widgets' surface ({s.mapped_layers()})", timeout=30)
    lw = s.layer(WID)
    check(lw.get("layer") in ("background", "bottom"), f"on the desktop's level, under the look's panels ({lw.get('layer')})")
    time.sleep(3)
    s.settle()
    s.shot("vitreus-plugin-widget")
    report["plugin_widget"] = w

    # Disabled: the item, the popup and the widget go.
    s.click(*at)
    s.until(lambda: s.get(POP, "shown") == "true", "its popup open before it goes")
    s.msg("plugin", "disable", "e2e-kit")
    s.until(lambda: not items(), "its tray item gone", timeout=30)
    s.until(lambda: "pop" not in s.msg("status") or s.get(POP, "shown") != "true", "its popup gone", timeout=30)
    s.until(lambda: "plugin:e2e-kit" not in (s.get(WID, "plugins.widgets") or ""), "its widget's content gone", timeout=30)
    s.msg("widgets", "remove", wid)
    check(True, "disabled: the item, the popup and the widget are gone")
    mode_panel_under_look(s, "vitreus")


def vitreus_style(s, report):
    """Vitreus tells VictiDE its style (its patch 0031, `msg look style`):
    its palette in VictiDE's roles, its glass, corners, typeface and the
    bar's room; VictiDE's own surfaces that stay take its accent (the lock's
    file too), and a theme change or the glass made flat restyles it at
    once. Only the look's own processes may set it."""
    def style():
        try:
            return json.loads(s.msg("look", "style"))
        except (Failure, ValueError):
            return None
    s.until(lambda: style() is not None, "Vitreus's style told to VictiDE", timeout=60)
    st = style()
    report["style"] = st
    data = os.path.join(s.env["XDG_DATA_HOME"], "pleamar", "vitreus")
    pal = json.load(open(os.path.join(data, "palette.json")))
    check(st["look"] == VITREUS and st["version"] == 1, f"the style is Vitreus's ({st['look']}, version {st['version']})")
    check(st["colors"]["accent"].lower() == pal["mint"].lower() and st["colors"]["fg"].lower() == pal["ink"].lower()
          and st["colors"]["surface_0"].lower() == pal["tint"].lower(),
          f"its roles are its palette (accent {st['colors']['accent']} / {pal['mint']}, fg, surface_0)")
    check(st["font"]["family"] == "Space Grotesk" and os.path.exists(st["font"].get("file", "")),
          f"its typeface, with the run copy's file ({st['font']})")
    check(st["room"]["top"] == 56 and st["glass"]["on"] is True, f"the Island's room and its glass ({st['room']}, {st['glass']})")
    kept = os.path.join(s.rt, "victi", "look-style.json")
    check(os.path.exists(kept) and json.load(open(kept)) == st, "kept for VictiDE's other programs (look-style.json)")
    accent = open(os.path.join(s.rt, "victi", "look-accent")).read().strip().lower()
    check(accent == st["colors"]["accent"].lower(), f"the lock's and the dialogs' accent is Vitreus's ({accent})")

    # A theme with its own palette (Retro: light, square), then the glass
    # made flat, then back: each told at once.
    themes = json.load(open(os.path.join(data, "themes.json")))["themes"]
    k = next(i for i, t in enumerate(themes) if t.get("id") == "retro")
    s.say(VITREUS, f"emit theme_pick {k}")
    s.until(lambda: (style() or {}).get("shape") == "retro", "Retro's style told", timeout=30)
    st2 = style()
    report["style_retro"] = st2
    # (Retro's accent as its theme has it, in the theme list: the look's
    # patches may change it, as one did to hold 4.5:1 on its own plates)
    red = str((themes[k].get("palette") or {}).get("mint", "")).lower()
    check(st2["colors"]["accent"].lower() == red and st2["scheme"] == "light" and st2["radius"]["window"] == 3,
          f"Retro restyles it live: its accent ({red}), a light scheme, its corners ({st2['colors']['accent']}, {st2['scheme']}, {st2['radius']})")
    s.until(lambda: open(os.path.join(s.rt, "victi", "look-accent")).read().strip().lower() == red,
            "the lock's accent follows the theme", timeout=10)
    s.say(VITREUS, "emit glass_obs_toggle")
    s.until(lambda: (style() or {}).get("glass", {}).get("on") is False, "the glass made flat, told", timeout=30)
    s.say(VITREUS, "emit glass_obs_toggle")
    s.until(lambda: (style() or {}).get("glass", {}).get("on") is True, "the glass back, told", timeout=30)
    s.say(VITREUS, "emit theme_pick 0")
    s.until(lambda: (style() or {}).get("shape") == "glass", "Glass's style told again", timeout=30)
    s.say(VITREUS, "emit bar_pick_pos 1")
    s.until(lambda: (style() or {}).get("room", {}).get("left") == 76, "the Frame's room told", timeout=30)
    s.say(VITREUS, "emit bar_pick_pos 0")
    s.until(lambda: (style() or {}).get("room", {}).get("top") == 56, "the Island's room told again", timeout=30)

    # Nobody but the look's own processes.
    r = subprocess.run([s.shell, "msg", "look", "style", "set", json.dumps(st)], env=s.env, capture_output=True, text=True, timeout=10)
    check(r.returncode != 0 and "own processes" in r.stderr, f"refused from a process that is not the look's ({r.stderr.strip()})")


def vitreus_tray(s, report):
    """A status-notifier item in Vitreus's bar (its patch 0030), as plugins'
    indicators come: in every layout (the Island, the Frame on each edge,
    the Notches) on both outputs, its icon by name and as pixels, what it
    says on hover, a change of icon, title and status (an idle one left off
    the bar, one asking for attention marked), the left button (Activate),
    the middle one (SecondaryActivate), the wheel (Scroll), and its menu
    (dbusmenu: a submenu in a submenu, checkmarks and radio items, separators,
    a disabled row) with each row reaching the item."""
    fifo = os.path.join(s.rt, "sni-control")
    os.mkfifo(fifo)
    heard = {"rich": [], "pix": []}
    import threading
    for key, title, extra in (("rich", "Rich item", {"SNI_MENU": "rich", "SNI_CONTROL": fifo}),
                              ("pix", "Pixel item", {"SNI_PIXMAP": "1", "SNI_ID": "victi-test-pixels"})):
        p = s.spawn(f"tray-{key}", [sys.executable, os.path.join(HERE, "sni_item.py"), "applications-games", title],
                    env=dict(s.env, **extra), keep_stdout=True)
        threading.Thread(target=lambda p=p, key=key: [heard[key].append(l.strip()) for l in p.stdout], daemon=True).start()

    def order(line):
        with open(fifo, "w") as f:
            f.write(line + "\n")

    def found(label, hidden=False):
        """Every copy of a zone with that label: (its monitor, its box), the
        first monitor's first. Each copy of the scene fills its monitor
        ("main (screen N)"). `hidden`: those scrolled out of view too."""
        out = []

        def walk(nodes):
            for n in nodes:
                if n.get("label") == label and n.get("role") != "text":
                    yield n
                yield from walk(n.get("children", []))
        for p in s.describe(VITREUS):
            m = re.search(r"screen (\d+)", p.get("name", ""))
            k = int(m.group(1)) if m else 0
            out += [(k, n["box"]) for n in walk(p.get("nodes", [])) if (hidden or not n.get("off_view")) and n.get("active", True)]
        return sorted(out)

    def where(label):
        """Its centre on the whole desktop, on the first monitor that has it."""
        copies = found(label)
        if not copies:
            return None
        k, box = copies[0]
        return centre(box, (SIZE[0] * k, 0))

    def shown(a, b, box):
        """Whether the two pictures differ inside `box` (x, y, w, h): something drawn there in one."""
        from PIL import Image, ImageChops, ImageStat
        x, y, w, h = (int(v) for v in box)
        with Image.open(a) as ia, Image.open(b) as ib:
            d = ImageChops.difference(ia.convert("RGB").crop((x, y, x + w, y + h)), ib.convert("RGB").crop((x, y, x + w, y + h)))
            return sum(ImageStat.Stat(d).mean) / 3

    s.say(VITREUS, "fact panel none")
    s.until(lambda: len(found("Rich item")) >= 2 and len(found("Pixel item")) >= 2, "both items in the bar on both outputs", timeout=60)
    s.dump("vitreus-tray", VITREUS)
    names = {0: "island", 1: "frame-left", 2: "frame-right", 3: "frame-top", 4: "frame-bottom", 5: "notches"}
    seen = {}
    for pos, name in names.items():
        s.say(VITREUS, f"emit bar_pick_pos {pos}")
        time.sleep(4)
        s.until(lambda: len(found("Rich item")) >= 2 and len(found("Pixel item")) >= 2,
                f"[{name}] both items on both outputs", timeout=30)
        seen[name] = {"rich": found("Rich item"), "pix": found("Pixel item")}
        s.dump(f"vitreus-tray-{name}", VITREUS)
        s.shot(f"tray-{pos}-{name}")
        check(True, f"[{name}] the item by name and the item by pixels in the bar on both outputs ({seen[name]['rich']})")
    report["tray_layouts"] = seen
    s.say(VITREUS, "emit bar_pick_pos 0")
    time.sleep(4)

    # The buttons and the wheel.
    at = where("Rich item")
    s.click(*at)
    s.until(lambda: "activate" in heard["rich"], "the left button to reach the item (Activate)")
    check(True, "the left button activates the item")
    s.say(VITREUS, "fact panel none")
    time.sleep(0.5)
    s.click(*at, button=BTN_MIDDLE)
    s.until(lambda: "secondary" in heard["rich"], "the middle button to reach the item (SecondaryActivate)")
    check(True, "the middle button is its second action")
    s.pointer(*at)
    time.sleep(0.3)
    s.debug("axis vertical 15")
    s.until(lambda: any(l.startswith("scroll ") for l in heard["rich"]), "the wheel to reach the item (Scroll)")
    check(True, f"the wheel scrolls it ({[l for l in heard['rich'] if l.startswith('scroll')]})")

    # What it says on hover: a plate under the icon, there only while the
    # pointer is on it.
    s.say(VITREUS, "fact panel none")
    s.pointer(SIZE[0] // 2, SIZE[1] // 2)
    time.sleep(1.2)
    away = s.shot("tray-no-hover")
    s.pointer(*at)
    time.sleep(1.2)
    over = s.shot("tray-hover")
    s.pointer(SIZE[0] // 2, SIZE[1] // 2)
    under = (at[0] - 90, at[1] + 30, 180, 50)
    diff = shown(away, over, under)
    check(diff > 8, f"what it says on hover is shown under it (the place under it changed by {diff:.1f})")

    # Its menu: the right button opens Vitreus's panel with the item's rows.
    s.click(*where("Rich item"), button=BTN_RIGHT)
    s.until(lambda: where("Open window") is not None, "the item's menu", timeout=20)
    time.sleep(1)
    s.shot("tray-menu")
    s.dump("vitreus-tray-menu", VITREUS)
    rows = {label: bool(found(label)) for label in ("Open window", "Mute alerts", "Show badge", "Speed", "Quit")}
    report["tray_menu_rows"] = rows
    check(all(rows.values()), f"every row is shown ({rows})")
    check(not found("Not now"), "a disabled row is shown and cannot be pressed")
    # Submenus open in place, one inside another.
    s.click(*where("Speed"))
    s.until(lambda: found("Deeper") and found("Slow") and found("Normal"), "the submenu opened in place", timeout=10)
    s.click(*where("Deeper"))
    s.until(lambda: found("Deepest row", hidden=True), "the submenu inside it", timeout=10)
    # The menu is taller than the panel's list now: the wheel brings its foot into view.
    s.pointer(*where("Open window"))
    for _ in range(12):
        if found("Deepest row"):
            break
        s.debug("axis vertical 15")
        time.sleep(0.4)
    s.until(lambda: found("Deepest row"), "the row two submenus deep in view", timeout=10)
    time.sleep(1)
    s.shot("tray-menu-submenus")
    check(True, "a submenu and the one inside it open in place")
    s.click(*where("Deepest row"))
    s.until(lambda: any(l.startswith("menu 541") for l in heard["rich"]), "a row two submenus deep to reach the item")
    check(True, "a row two submenus deep reaches the item (dbusmenu)")
    s.say(VITREUS, "fact panel none")
    time.sleep(1)
    s.click(*where("Rich item"), button=BTN_RIGHT)
    s.until(lambda: where("Mute alerts") is not None, "the menu again", timeout=20)
    time.sleep(1)
    s.click(*where("Mute alerts"))
    s.until(lambda: any(l.startswith("menu 2") for l in heard["rich"]), "a checkmark row to reach the item")
    check(True, "a checkmark row reaches the item")
    s.say(VITREUS, "fact panel none")
    time.sleep(1)
    report["tray_heard"] = heard

    # Changes: the title, the icon, the status.
    order("title Renamed item")
    s.until(lambda: found("Renamed item"), "the new title in the bar", timeout=20)
    check(True, "a new title is taken (NewTitle)")
    order("icon audio-card")
    time.sleep(2)
    s.shot("tray-new-icon")
    order("pixmap e01b24")
    time.sleep(2)
    calm = s.shot("tray-new-pixmap")
    order("status NeedsAttention")
    time.sleep(2)
    loud = s.shot("tray-attention")
    k, box = found("Renamed item")[0]
    cx, cy = centre(box)
    diff = shown(calm, loud, (cx + 2, cy - 17, 14, 14))       # (the dot, at the icon's top right)
    check(diff > 8, f"one asking for attention is marked (its corner changed by {diff:.1f})")
    order("status Passive")
    s.until(lambda: not found("Renamed item"), "an idle item off the bar", timeout=20)
    check(found("Pixel item"), "an idle item is left off the bar, the others stay")
    s.shot("tray-passive")
    order("status Active")
    s.until(lambda: found("Renamed item"), "an active item back on the bar", timeout=20)
    check(True, "an item made active again comes back")



def vitreus_workspaces(s, report):
    """Workspaces as VictiDE has them (dynamic: each output its own, an
    empty one at the end, empty ones gone) in Vitreus's bar (its patch
    0050): each copy shows its own output's, the trailing empty one too,
    the shown one marked; a click, the wheel and Super+N switch; a workspace
    emptied goes from the bar; fixed and dynamic switched live, no window
    lost; every bar layout photographed in dynamic mode."""
    def marks():
        """Each copy's workspace marks (copy = output, in order): numbers."""
        out = {}

        def walk(nodes):
            for n in nodes:
                if re.fullmatch(r"Workspace \d+", n.get("label") or "") and n.get("role") != "text":
                    yield n
                yield from walk(n.get("children", []))
        for p in s.describe(VITREUS):
            m = re.search(r"screen (\d+)", p.get("name", ""))
            k = int(m.group(1)) if m else 0
            for n in walk(p.get("nodes", [])):
                if not n.get("off_view") and n.get("active", True):
                    out.setdefault(k, {})[int(n["label"].split()[1])] = n["box"]
        return out

    def outputs():
        return sorted(s.metator_state()["outputs"], key=lambda o: o["rect"][0])

    def truth():
        """What metator has: each output's number of workspaces, and the
        place of the one it shows."""
        return [(len(o["workspaces"]), next(i + 1 for i, w in enumerate(o["workspaces"]) if w["active"]))
                for o in outputs()]

    def shown():
        m = marks()
        return [(len(m.get(k, {})), int(float(s.get(VITREUS, f"wsd.{k}.act") or 0))) for k in range(len(outputs()))]

    def agree(what):
        s.until(lambda: shown() == truth(), f"{what}: the bar shows each output's workspaces", timeout=30)
        return truth()

    def click(k, place):
        """A click on a mark once the bar has come to rest under the pointer
        (the module grows where the pointer is, moving the marks)."""
        s.pointer(*centre(marks()[k][place], (SIZE[0] * k, 0)))
        last = None
        for _ in range(20):
            time.sleep(0.4)
            box = marks()[k][place]
            if box == last:
                break
            last = box
        s.click(*centre(box, (SIZE[0] * k, 0)))

    def wins():
        return sorted(w["app_id"] for w in s.metator_state()["windows"])

    s.say(VITREUS, "fact panel none")
    s.say(VITREUS, "emit bar_pick_pos 0")
    s.msg("settings", "set", "fixed_workspaces", "0")
    s.until(lambda: s.get(VITREUS, "ws_dyn") == "true", "Vitreus to take dynamic workspaces", timeout=30)
    for w in list(s.metator_state()["windows"]):
        s.wm_action("close-window", w["id"])
    s.until(lambda: not s.metator_state()["windows"], "no windows", timeout=20)
    first, second = (o["name"] for o in outputs())
    t = agree("at the start")
    check(t == [(1, 1), (1, 1)], f"an empty workspace on each output, one mark each ({t})")

    # A window on the first output: its workspace, and the empty one after it.
    s.wm_action("focus-output", first)
    s.window("ws-a", "2f5f8f")
    t = agree("a window on the first output")
    check(t == [(2, 1), (1, 1)], f"the first output: its window's workspace and the empty one ({t})")
    s.settle()
    s.shot("vitreus-ws-01-one-window")
    # A click on the trailing empty one shows it; Super+1 goes back.
    click(0, 2)
    s.until(lambda: truth()[0][1] == 2, "a click on the empty mark shows it", timeout=20)
    agree("after the click")
    s.window("ws-b", "8f2f5f")
    t = agree("a window on the second workspace")
    check(t[0] == (3, 2), f"three on the first output now, the second shown ({t})")
    s.chord("LeftMeta", "1")
    s.until(lambda: truth()[0][1] == 1, "Super+1 shows the first output's first", timeout=20)
    agree("after Super+1")
    # The wheel over a mark: the next one, and back.
    box = marks()[0][1]
    s.pointer(*centre(box))
    s.debug("axis vertical 15")
    s.until(lambda: truth()[0][1] == 2, "the wheel down shows the next", timeout=20)
    s.debug("axis vertical -15")
    s.until(lambda: truth()[0][1] == 1, "the wheel up the one before", timeout=20)
    # The first emptied while another is shown: it goes, from the bar too.
    click(0, 2)
    s.until(lambda: truth()[0][1] == 2, "the second shown", timeout=20)
    for n, p in [(n, p) for n, p in s.procs if n == "stub-ws-a"]:
        p.terminate()
        p.wait(10)
    s.until(lambda: "ws-a" not in wins(), "ws-a closed", timeout=20)
    t = agree("a workspace emptied")
    check(t[0] == (2, 1), f"the emptied workspace gone: ws-b's first, the empty one after ({t})")

    # The second output: its own marks, its own clicks.
    s.wm_action("focus-output", second)
    s.window("ws-c", "2f8f5f")
    t = agree("a window on the second output")
    check(t == [(2, 1), (2, 1)], f"each output its own workspaces ({t})")
    click(1, 2)
    s.until(lambda: truth()[1][1] == 2, "a click on the second output's empty mark shows it there", timeout=20)
    check(truth()[0][1] == 1, "and the first output keeps its own")
    agree("after a click on the second output")
    before = wins()

    # Every bar layout, in dynamic mode, on both outputs.
    names = {0: "island", 1: "frame-left", 2: "frame-right", 3: "frame-top", 4: "frame-bottom", 5: "notches"}
    pictures = {}
    for pos, name in names.items():
        s.say(VITREUS, f"emit bar_pick_pos {pos}")
        time.sleep(4)
        agree(f"[{name}]")
        s.pointer(SIZE[0] - 5, SIZE[1] // 2)
        time.sleep(1)
        s.settle()
        pictures[name] = os.path.basename(s.shot(f"vitreus-ws-layout-{name}"))
        # A click works in each layout.
        for place in (2, 1):
            click(0, place)
            s.until(lambda: truth()[0][1] == place, f"[{name}] a click on the first output's mark {place}", timeout=20)
    report["workspace_layouts"] = pictures
    s.say(VITREUS, "emit bar_pick_pos 0")
    time.sleep(3)

    # Fixed ten, live: the windows stay; dynamic again: as before.
    s.msg("settings", "set", "fixed_workspaces", "10")
    s.until(lambda: s.get(VITREUS, "ws_dyn") == "false", "Vitreus to take ten fixed workspaces", timeout=30)
    s.until(lambda: sum(len(o["workspaces"]) for o in outputs()) == 10, "ten workspaces in all", timeout=30)
    check(wins() == before, f"no window lost going fixed ({wins()})")
    time.sleep(2)
    s.settle()
    s.shot("vitreus-ws-02-fixed")
    m = marks()
    check(all(m.get(k) for k in range(2)), f"marks on both outputs in fixed mode ({ {k: sorted(v) for k, v in m.items()} })")
    s.msg("settings", "set", "fixed_workspaces", "0")
    s.until(lambda: s.get(VITREUS, "ws_dyn") == "true", "Vitreus back to dynamic workspaces", timeout=30)
    check(wins() == before, f"no window lost going dynamic ({wins()})")
    t = agree("dynamic again")
    check(all(n >= 2 for n, _ in t), f"each output its windows' workspaces and the empty one ({t})")
    s.settle()
    s.shot("vitreus-ws-03-dynamic-again")
    report["workspaces"] = {"dynamic_again": t}
    for name in ("ws-b", "ws-c"):
        for n, p in [(n, p) for n, p in s.procs if n == f"stub-{name}"]:
            p.terminate()
            p.wait(10)


def vitreus_revert_in_settings(s):
    """The Look row of VictiDE's Appearance page, in Vitreus's Settings: VictiDE's
    own look chosen there; the panel goes first, then the look."""
    rows = json.loads(s.msg("settings", "rows", "appearance"))
    i = next(i for i, r in enumerate(rows) if r["id"] == "look")
    j = next(j for j, c in enumerate(rows[i]["choices"]) if c["value"] == "victi")
    pages = json.loads(s.msg("settings", "pages"))
    k = next(k for k, p in enumerate(pages) if p["id"] == "appearance")
    s.say(VITREUS, "emit settings_toggle")
    s.until(lambda: panel(s) == "settings", "Vitreus's Settings", timeout=20)
    s.say(VITREUS, "fact set_page pg_victi", f"fact vd_sel {k}", f"emit vd_page {k}")
    time.sleep(2)
    s.shot("uset-look-row")
    s.say(VITREUS, f"emit vd_pick {i * 10 + j}")


# Vitreus's weather (its calendar's card): the place and the forecast it
# asks of the internet with curl, answered here instead, the same in every
# run. Asked of the internet, the card showed the machine's own place, and
# its sky followed the hour and the weather outside: words over a starry
# night sky in one run, over a white overcast day in the next (the
# hourly strip at 8.85:1, then 1.92:1).
VITREUS_WEATHER = r"""
import json, sys, time
args = sys.argv[1:]
out = args[args.index("-o") + 1] if "-o" in args else None
url = args[-1]
now = time.time()
if "ipwho.is" in url:
    answer = {"success": True, "city": "Berlin", "latitude": 52.52, "longitude": 13.41}
else:
    g = time.gmtime(now)
    # Night all through a run of hours: sunrise and sunset in an hour well
    # away from this one (the card's clock is UTC: no offset).
    rise, set_ = ("23:00", "23:30") if 6 <= g.tm_hour < 22 else ("12:00", "12:30")
    hours = [time.gmtime(now - g.tm_min * 60 - g.tm_sec + (k - 1) * 3600) for k in range(49)]
    days = [time.gmtime(now + k * 86400) for k in range(7)]
    answer = {
        "utc_offset_seconds": 0, "timezone": "GMT",
        "current": {"temperature_2m": 9.4, "weather_code": 2, "is_day": 0, "apparent_temperature": 7.1,
                    "relative_humidity_2m": 84, "wind_speed_10m": 6, "wind_direction_10m": 250},
        "daily": {"time": [time.strftime("%Y-%m-%d", d) for d in days],
                  "weather_code": [2, 3, 61, 3, 2, 1, 0],
                  "temperature_2m_max": [13, 12, 10, 11, 12, 14, 15],
                  "temperature_2m_min": [6, 5, 4, 4, 6, 7, 8],
                  "precipitation_probability_max": [20, 35, 80, 40, 15, 5, 0],
                  "sunrise": [time.strftime("%Y-%m-%dT", d) + rise for d in days],
                  "sunset": [time.strftime("%Y-%m-%dT", d) + set_ for d in days]},
        "hourly": {"time": [time.strftime("%Y-%m-%dT%H:00", h) for h in hours],
                   "temperature_2m": [9 + 3 * ((k % 24) - 12) ** 2 / 144 for k in range(49)],
                   "weather_code": [2] * 49,
                   "precipitation_probability": [10] * 49},
    }
data = json.dumps(answer)
if out:
    with open(out, "w") as f:
        f.write(data)
else:
    print(data)
"""


def vitreus_weather_stand_in(s):
    """curl, for Vitreus's place and forecast (`VITREUS_WEATHER`); anything
    else asked of it goes to the real one."""
    helper = os.path.join(s.rt, "vitreus-weather.py")
    with open(helper, "w") as f:
        f.write(VITREUS_WEATHER)
    real = os.path.join(s.rt, "system-bin", "curl")
    s.stand_in("curl", 'case "$*" in\n'
                       f'  *ipwho.is*|*api.open-meteo.com/v1/forecast*) exec python3 {helper} "$@" ;;\n'
                       f'  *) exec {real} "$@" ;;\n'
                       'esac')


def look_vitreus(s, package, victi_look):
    """Vitreus (the look package `package`): installed, applied, every
    surface opened and closed by its bindings, the lock VictiDE's, nothing
    of its own on other programs' PATH, its notifications server alone on
    the bus, its wake-ups at rest against VictiDE's own shell; reverted with
    nothing of it left running; its entry scene crashing, turned back."""
    report = {}
    s.until(lambda: "starting" not in s.msg("status"), "every scene running", timeout=120)
    check(look_status(s)["id"] == "victi", "VictiDE's own look at the start")
    time.sleep(5)
    s.settle()
    s.shot("vitreus-00-victide")
    wake0 = min(look_wakeups(s, 10)[0] for _ in range(3))
    report["victide_wakeups_per_s"] = round(wake0, 2)
    own_owner = notifications_owner(s)

    vitreus_weather_stand_in(s)
    r = subprocess.run([victi_look, "install", package, "--yes"], env=s.env, capture_output=True, text=True, timeout=120)
    check(r.returncode == 0, f"victi-look install ({r.stderr.strip()[-400:]})")
    with open(os.path.join(s.out, "vitreus-install.txt"), "w") as f:
        f.write(r.stdout + r.stderr)
    ids = [l["id"] for l in json.loads(s.msg("look", "list"))]
    if VITREUS not in ids:
        r = subprocess.run([victi_look, "list"], env=s.env, capture_output=True, text=True, timeout=60)
        ids.append((r.stdout + r.stderr).strip()[-600:])
    check(VITREUS in ids, f"Vitreus is listed ({ids})")

    check(look_order(s, "apply", VITREUS) == "ok", "msg look apply vitreus")
    s.until(lambda: s.bar_layer() is None, "VictiDE's bar to go", timeout=60)
    s.until(lambda: panel(s) not in ("", "?"), "Vitreus's scene to answer", timeout=180)
    s.until(lambda: look_status(s)["state"] != "trial", "the trial to end", timeout=240)
    st = look_status(s)
    check(st["state"] == "applied", f"Vitreus applied after its trial ({st['state']}: {st.get('reason', '')})")
    with open(os.path.join(s.out, "shell.log"), errors="replace") as f:
        log = f.read()
    starts = log.count("look:entry: started")
    # Once: VictiDE fits its entry to the two outputs before starting it
    # ([shell] fit_screens), so it does not start itself again to fit them,
    # and the desktop widgets it would stop with it stay.
    check(starts == 1, f"its entry is started once ({starts} starts)")
    check("its entry fitted to 2 outputs" in log, "its entry fitted to the two outputs")
    exits = [l for l in log.splitlines() if l.startswith("victi-shell: look:") and ": exited" in l]
    check(not exits, f"none of its processes ended during the trial ({exits[:4]})")
    time.sleep(5)
    only = os.environ.get("VICTI_VITREUS_ONLY", "")
    if os.environ.get("VICTI_VITREUS_SESSION_ONLY"):
        only = (only + ",session").strip(",")
    if only:
        # Only the checks named (`style`, `tray`, `session`, separated by
        # commas), for a quicker run of one of them.
        if "style" in only.split(","):
            vitreus_style(s, report)
        if "tray" in only.split(","):
            vitreus_tray(s, report)
        if "session" in only.split(","):
            vitreus_session_buttons(s, report)
        if "ws" in only.split(","):
            vitreus_workspaces(s, report)
        if "plugins" in only.split(","):
            vitreus_plugins(s, report)
        with open(os.path.join(s.out, "vitreus-report.json"), "w") as f:
            json.dump(report, f, indent=1)
        return
    if os.environ.get("VICTI_VITREUS_SETTINGS_SHOTS"):
        # Only pictures of every page of its Settings, named by it.
        prefix = os.environ["VICTI_VITREUS_SETTINGS_SHOTS"]
        print(f"  pages photographed: {vitreus_own_pages(s, prefix)}", flush=True)
        return

    def copies():
        n = 0
        for pid in look_pids(s):
            try:
                argv = open(f"/proc/{pid}/cmdline", "rb").read().split(b"\0")
            except OSError:
                continue
            n += any(a == b"--scene" and b.endswith(b"/vitreus.plm") for a, b in zip(argv, argv[1:]))
        return n
    check(copies() == 1, f"one copy of Vitreus's scene runs ({copies()})")
    token = next(iter({t for _, t in look_pids(s).values()}), None)
    check(token is not None, "the look's processes carry its token")
    status = s.msg("status")
    with open(os.path.join(s.out, "vitreus-status.txt"), "w") as f:
        f.write(status)
    check(any(l.startswith("polkit:") for l in status.splitlines()), "the polkit dialog is still VictiDE's")
    for gone in ("bar:", "dock:", "launcher", "notifications", "osd"):
        check(not any(l.startswith(gone) for l in status.splitlines()), f"VictiDE's {gone.rstrip(':')} does not run")
    entry = part_pid(s, "look:entry")
    check(entry is not None, f"the entry scene runs ({status})")
    with open(f"/proc/{entry}/cmdline", "rb") as f:
        argv = f.read().split(b"\0")
    check(os.path.basename(argv[0]) == b"pleamar" and argv[1] == b"--scene",
          f"run by the compat folder's pleamar, as its keepers look for it ({argv[:3]})")
    env = environ_of(entry)
    run_dir = env.get("VICTI_LOOK_DIR", "")
    check(run_dir.startswith(s.env["XDG_STATE_HOME"]), f"it runs from its copy in the state folder ({run_dir})")
    check(env["PATH"].startswith(os.path.join(run_dir, "bin") + ":"), "its bin/ first on its own PATH")
    check(os.path.join(run_dir, "bin") not in s.env["PATH"], "and not on the session's")

    # Its notifications server alone on the bus.
    s.until(lambda: "vitreus.plm" in notifications_owner(s)[1], "Vitreus's scene to have the notifications", timeout=30)
    report["notifications_owner_victide"] = own_owner[1][:120]
    subprocess.run(["notify-send", "-a", "e2e", "Vitreus", "a notification"], env=s.env, timeout=10)
    time.sleep(2)
    s.shot("vitreus-01-toast")
    out = s.say(VITREUS, "get panel")
    report["notify_panel"] = out.strip()

    # Every surface, opened and closed: VictiDE's own bindings (answered
    # through [shell.msg]) and Vitreus's own events (its Hyprland binds).
    surfaces = [
        ("launcher", ("LeftMeta", "d"), None, "launch"),
        ("notifications", ("LeftMeta", "n"), None, "calendar"),
        ("session", ("LeftMeta", "Escape"), None, "controls"),
        ("clipboard", ("LeftMeta", "v"), None, "launch"),
        ("settings", None, "emit settings_toggle", "settings"),
        ("controls", None, "emit controls_toggle", "controls"),
    ]
    opened = {}
    for name, chord, event, want in surfaces:
        s.say(VITREUS, "fact panel none")
        time.sleep(1)
        if chord:
            s.chord(*chord)
        else:
            s.say(VITREUS, event)
        try:
            s.until(lambda: panel(s) == want, f"{name}: Vitreus's {want}", timeout=20)
            opened[name] = "opened"
        except Failure as e:
            opened[name] = f"not opened ({panel(s)})"
            print(f"  {name}: {e}", flush=True)
        time.sleep(1.5)
        s.shot(f"vitreus-surface-{name}")
        if chord and opened[name] == "opened":
            s.chord(*chord) if name not in ("session",) else s.say(VITREUS, "fact panel none")
        else:
            s.say(VITREUS, "fact panel none")
        s.until(lambda: panel(s) == "none", f"{name} closed", timeout=20)
    for name, event in (("wallpaper picker", "emit wp_picker_toggle"), ("overview", "emit ov_toggle"),
                        ("dashboard", "emit dash_toggle"), ("desktop", "emit desk_toggle")):
        s.say(VITREUS, event)
        time.sleep(2)
        s.shot(f"vitreus-surface-{name.replace(' ', '-')}")
        s.say(VITREUS, event)
        time.sleep(1)
        opened[name] = "shown"
    report["surfaces"] = opened
    check(all(v in ("opened", "shown") for v in opened.values()), f"every surface opened ({opened})")

    # Every surface photographed as victi-session's compat trial photographs
    # the original (tests/compat/vitreus-surfaces.txt), to compare them.
    surfaces_file = os.environ.get("VITREUS_SURFACES") or os.path.join(ROOT, "victi-session", "tests", "compat", "vitreus-surfaces.txt")
    if os.path.exists(surfaces_file):
        gallery = {}
        for line in open(surfaces_file):
            if line.startswith("#") or "|" not in line:
                continue
            name, open_lines, close_lines = (p.strip() for p in line.split("|"))
            for l in filter(None, (x.strip() for x in open_lines.split(";"))):
                s.say(VITREUS, l)
            time.sleep(4)
            s.shot(f"gallery-{name}")
            gallery[name] = panel(s)
            for l in filter(None, (x.strip() for x in close_lines.split(";"))):
                s.say(VITREUS, l)
            time.sleep(2)
        report["gallery"] = gallery

    # The volume keys: the look's command changes it, Vitreus shows it.
    before = s.pactl("get-sink-volume", "@DEFAULT_SINK@")
    s.debug("key 115 press")
    s.debug("key 115 release")
    s.until(lambda: s.pactl("get-sink-volume", "@DEFAULT_SINK@") != before, "the volume key to turn it up", timeout=20)
    time.sleep(0.5)
    s.shot("vitreus-surface-osd-volume")

    # The lock is VictiDE's: Super+L, and Vitreus's own power menu.
    ran = os.path.join(s.rt, "victi-lock.ran")
    n0 = len(open(ran).readlines()) if os.path.exists(ran) else 0
    s.chord("LeftMeta", "l")
    s.until(lambda: os.path.exists(ran) and len(open(ran).readlines()) > n0, "Super+L to run VictiDE's lock", timeout=20)
    n1 = len(open(ran).readlines())
    s.say(VITREUS, "emit pow_press 0")
    s.until(lambda: len(open(ran).readlines()) > n1, "Vitreus's power menu Lock to run VictiDE's lock", timeout=20)

    # What Vitreus starts for itself keeps its environment; an application
    # it launches gets the desktop's: no bin/, no stand-in hyprctl, no token.
    compat = os.path.join(PREFIX, "lib", "victi", "compat", "bin") if PREFIX else os.path.join(s.rt, "compat-bin")
    hypr = os.path.join(compat, "hyprctl")
    look_env = dict(s.env, **{k: v for k, v in env.items() if k in ("PATH", "HYPRLAND_INSTANCE_SIGNATURE", "VICTI_LOOK_DIR", "VICTI_LOOK_TOKEN")})
    r = subprocess.run([hypr, "dispatch", f'hl.dsp.exec_cmd("export PATH=\\"$HOME/.local/bin:$PATH\\"; {s.stub} --window vitreus-app=3f7f5f")'],
                       env=look_env, capture_output=True, text=True, timeout=10)
    check(r.returncode == 0, f"hyprctl dispatch exec_cmd ({r.stdout.strip()} {r.stderr.strip()})")
    s.until(lambda: windows_of(s, "vitreus-app"), "the application Vitreus launched", timeout=30)
    app = next(pid for pid, comm in s.leftovers() if comm.startswith("stub-client") and b"vitreus-app" in open(f"/proc/{pid}/cmdline", "rb").read())
    app_env = environ_of(app)
    check(run_dir not in app_env.get("PATH", "") and compat not in app_env.get("PATH", ""),
          f"the application's PATH has neither the look's bin/ nor the compat folder ({app_env.get('PATH')})")
    check("VICTI_LOOK_TOKEN" not in app_env and "HYPRLAND_INSTANCE_SIGNATURE" not in app_env,
          "nor the look's token or Hyprland's instance")
    os.kill(app, signal.SIGTERM)

    # Switching workspace as Vitreus does (hyprctl, answered by victi-hypr
    # with metator's actions): drawn once, by metator, as for every look.
    def hypr_workspace(where):
        r = subprocess.run([hypr, "dispatch", "workspace", where], env=look_env, capture_output=True, text=True, timeout=10)
        check(r.returncode == 0, f"hyprctl dispatch workspace {where} ({r.stdout.strip()} {r.stderr.strip()})")
    workspace_switch(s, "vitreus", lambda: hypr_workspace("e+1"), lambda: hypr_workspace("e-1"))

    # The hyprctl calls of Vitreus's bin/ helpers (vitreus-view, -keep,
    # -report), as they make them, answered by victi-hypr: what each gets.
    a = next((w.get("address") for w in json.loads(subprocess.run([hypr, "-j", "clients"], env=look_env, capture_output=True,
                                                                  text=True, timeout=10).stdout or "[]")), "0x0")
    calls = {
        "vitreus-report: hyprctl version": [hypr, "version"],
        "vitreus-report: hyprctl monitors": [hypr, "monitors"],
        "vitreus-report: hyprctl layers": [hypr, "layers"],
        "vitreus-view: hyprctl -j clients": [hypr, "-j", "clients"],
        "vitreus-view: hyprctl --batch setfloating/resizewindowpixel/movewindowpixel":
            [hypr, "--batch", f"dispatch setfloating address:{a}; dispatch resizewindowpixel exact 800 600,address:{a}; "
                              f"dispatch movewindowpixel exact 40 40,address:{a}"],
        "vitreus-keep: hyprctl eval (gaps-undo.lua)": [hypr, "eval", 'hl.config({ general = { gaps_out = 10 } })'],
        "vitreus-keep: hyprctl reload": [hypr, "reload"],
    }
    helpers = {}
    for name, argv in calls.items():
        r = subprocess.run(argv, env=look_env, capture_output=True, text=True, timeout=10)
        helpers[name] = {"exit": r.returncode, "answer": (r.stdout + r.stderr).strip()[:160]}
    report["helpers_hyprctl"] = helpers

    vitreus_style(s, report)
    vitreus_tray(s, report)
    vitreus_workspaces(s, report)
    vitreus_plugins(s, report)
    vitreus_daily_use(s, hypr, look_env, report)
    vitreus_settings(s, report, run_dir)
    # The session's buttons; Log out last, which ends the stand-in launcher.
    vitreus_session_buttons(s, report)

    # Its desktop widgets, its bar and its panels read over a light, a dark
    # and a busy picture: the calendar's days, the clock's digits and every
    # word of the bar, the Control Center, the launcher and the calendar at
    # WCAG's thresholds.
    print("look vitreus: the widgets' legibility", flush=True)
    # (on an empty workspace: the checks above leave windows, one of them
    # over the calendar)
    s.wm_action("focus-output", "HEADLESS-1")
    s.wm_action("focus-workspace", "5")
    time.sleep(1)
    vitreus_start_cards(s, hypr, look_env, run_dir)
    # A light, a dark and a busy wallpaper.
    vitreus_legibility(s, ["bright-flat", "dark", "bright-busy"], strict=True)
    s.msg("wallpaper", "reset")
    s.wm_action("focus-workspace", "1")

    # At rest with the look: every process, its helpers too.
    s.say(VITREUS, "fact panel none")
    s.pointer(SIZE[0] // 2, SIZE[1] // 2)
    time.sleep(10)
    rest = [look_wakeups(s, 10, token) for _ in range(3)]
    wake1, each = min(rest, key=lambda r: r[0])
    report["vitreus_wakeups_per_s"] = round(wake1, 2)
    report["vitreus_wakeups_each"] = each
    print(f"  wake-ups at rest: VictiDE's shell {wake0:.1f}/s, Vitreus {wake1:.1f}/s ({each})", flush=True)
    # VictiDE's supervisor itself is as quiet as without the look: it knocks
    # on no look process.
    sup = sum(v for k, v in each.items() if k.startswith("victi-shell["))
    check(sup < 2, f"victi-shell's own wake-ups with the look applied ({sup:.1f}/s)")
    s.shot("vitreus-02-rest")
    with open(os.path.join(s.out, "vitreus-report.json"), "w") as f:
        json.dump(report, f, indent=1)

    # Reverted: VictiDE's shell back, nothing of the look left. The Frame
    # layout on first: the room its daemon held goes with it.
    s.say(VITREUS, "emit bar_pick_pos 1")
    s.until(lambda: all(o["usable_area"][0] - o["rect"][0] >= 40 for o in s.metator_state()["outputs"]),
            "the frame's room before the revert", timeout=20)
    # Where what it starts opens, the launcher used on the second monitor.
    print("look vitreus: launch output", flush=True)
    launch_output(s, look=True)
    # From inside Vitreus's Settings: the Look row, VictiDE's own chosen.
    vitreus_revert_in_settings(s)
    s.until(lambda: all(o["usable_area"][0] == o["rect"][0] for o in s.metator_state()["outputs"]),
            "the room Vitreus's frame held let go on revert", timeout=30)
    s.until(lambda: s.bar_layer() is not None, "VictiDE's bar back", timeout=90)
    s.until(lambda: look_status(s)["id"] == "victi", "VictiDE's own look applied again", timeout=90)
    s.until(lambda: look_status(s)["state"] == "applied", "VictiDE's own look through its trial", timeout=120)
    s.until(lambda: not look_pids(s), "every process of the look to end", timeout=30)
    check(s.msg("look", "style") == "null" and not os.path.exists(os.path.join(s.rt, "victi", "look-style.json")),
          "the style Vitreus gave goes with it")
    s.until(lambda: "vitreus.plm" not in notifications_owner(s)[1] and notifications_owner(s)[0] is not None,
            "VictiDE's notifications back on the bus", timeout=30)
    report["notifications_owner_after"] = notifications_owner(s)[1][:120]

    # Its entry scene crashing in the trial: turned back, saying why.
    s.until(lambda: "starting" not in s.msg("status"), "every scene running", timeout=120)
    check(look_order(s, "apply", VITREUS) == "ok", "Vitreus applied again")
    for _ in range(6):
        if look_status(s)["state"] == "turned-back":
            break
        s.until(lambda: part_pid(s, "look:entry") is not None, "the entry running", timeout=60)
        try:
            os.kill(part_pid(s, "look:entry"), signal.SIGKILL)
        except (OSError, TypeError):
            pass
        time.sleep(2)
    s.until(lambda: look_status(s)["state"] == "turned-back", "the look to be turned back", timeout=120)
    st = look_status(s)
    # Killed every 2 s, it either keeps stopping or never stays up for the
    # trial's 20 s: either way it is turned back, and the reason says which.
    why = st.get("reason") or ""
    check(st["id"] == "victi" and ("kept stopping" in why or "did not start" in why), f"turned back to VictiDE's own ({why})")
    s.until(lambda: s.bar_layer() is not None, "VictiDE's bar back", timeout=90)
    s.until(lambda: not look_pids(s), "nothing of the look left after the turn back", timeout=30)
    with open(os.path.join(s.out, "vitreus-report.json"), "w") as f:
        json.dump(report, f, indent=1)
    print("look vitreus: passed", flush=True)


# ── the pointer at a mouse's report rate ────────────────────────

def proc_name(pid, comm):
    """A process's name for the tables: a scene's `--answer-as`, else its
    command (`pleamar` is a look's scene run through the compat folder)."""
    if comm in ("scaena", "pleamar"):
        try:
            with open(f"/proc/{pid}/cmdline", "rb") as f:
                words = f.read().split(b"\0")
            if b"--answer-as" in words:
                return f"{comm} " + words[words.index(b"--answer-as") + 1].decode()
            if b"--scene" in words:
                return f"{comm} " + os.path.basename(words[words.index(b"--scene") + 1].decode())
        except (OSError, IndexError):
            pass
    return comm


def cpu_of(s):
    """Every process of the session: name → (CPU ticks of its own threads,
    of the card driver's threads, context switches of its own threads)."""
    out = {}
    for pid, comm in s.leftovers():
        own = drv = ctx = 0
        try:
            for tid in os.listdir(f"/proc/{pid}/task"):
                try:
                    with open(f"/proc/{pid}/task/{tid}/stat") as f:
                        st = f.read()
                    name = st[st.index("(") + 1:st.rindex(")")]
                    fields = st[st.rindex(")") + 2:].split()
                    ticks = int(fields[11]) + int(fields[12])
                    with open(f"/proc/{pid}/task/{tid}/status") as f:
                        sw = dict(l.split(":", 1) for l in f if ":" in l)
                    n = int(sw["voluntary_ctxt_switches"]) + int(sw["nonvoluntary_ctxt_switches"])
                except (OSError, KeyError, ValueError):
                    continue
                if name.startswith(DRIVER_THREADS):
                    drv += ticks
                else:
                    own += ticks
                    ctx += n
        except OSError:
            continue
        key = f"{proc_name(pid, comm)}[{pid}]"
        out[key] = (own, drv, ctx, pid)
    return out


def load_sample(s):
    return {"t": time.time(), "cpu": cpu_of(s), "wakes": s.debug("wakes"),
            "feed": s.debug("test-feed-motion status")}


def load_diff(a, b):
    """What happened between two samples, a second: CPU % of each process
    (its own threads, the driver's), its wake-ups, and limen's counters."""
    dt = b["t"] - a["t"]
    hz = os.sysconf("SC_CLK_TCK")
    procs = {}
    for k, (own, drv, ctx, pid) in b["cpu"].items():
        if k not in a["cpu"]:
            continue
        o0, d0, c0, _ = a["cpu"][k]
        procs[k] = {"cpu": round(100 * (own - o0) / hz / dt, 1), "driver_cpu": round(100 * (drv - d0) / hz / dt, 1),
                    "wakes": round((ctx - c0) / dt, 1), "pid": pid}
    wa, wb = a["wakes"], b["wakes"]
    rate = lambda m0, m1: {k: round((v - m0.get(k, 0)) / dt, 1) for k, v in m1.items() if v != m0.get(k, 0)}
    ra, rb = wa.get("render", {}), wb.get("render", {})
    limen = {
        "render": {k: round((rb[k] - ra.get(k, 0)) / dt, 1) for k in ("rendered", "unchanged", "draws", "pixels")
                   if k in rb} | {k: bool(rb.get(k)) for k in ("material_pointer", "material_animated")},
        "woke": rate(wa["woke"], wb["woke"]),
        "counts": rate(wa.get("counts", {}), wb.get("counts", {})),
        # Where in limen frames were asked for (`wakes::asked`).
        "asked": rate(wa.get("frames_asked_by", {}), wb.get("frames_asked_by", {})),
        "spent_ms": {k: round((v - wa.get("spent_ms", {}).get(k, 0)) / dt, 2) for k, v in wb.get("spent_ms", {}).items()},
        "frames": {o["name"]: round((o["frames"] - next((p["frames"] for p in wa["outputs"] if p["name"] == o["name"]), o["frames"])) / dt, 1)
                   for o in wb["outputs"]},
    }
    by_pid = {}
    names = {v["pid"]: k for k, v in procs.items()}
    for c in wb["clients"]:
        before = next((x for x in wa["clients"] if x["id"] == c["id"]), None)
        if before is None:
            continue
        who = names.get(c["pid"], f"pid {c['pid']}")
        e = by_pid.setdefault(who, {"pointer_events": 0.0, "frame_asks": 0.0, "commits": 0.0})
        for key in e:
            e[key] += round((c.get(key, 0) - before.get(key, 0)) / dt, 1)
    fa, fb = a["feed"], b["feed"]
    feed = {"fed": round((fb["fed"] - fa["fed"]) / dt, 1), "dispatches": round((fb["dispatches"] - fa["dispatches"]) / dt, 1)}
    return {"seconds": round(dt, 2), "procs": procs, "limen": limen, "clients": by_pid, "feed": feed}


LOAD_PROCS = ("limen", "metator", "victi-shell", "scaena", "pleamar", "xwayland-satellite")


def load_line(label, row):
    """One row of the table: the processes that matter, then limen's own."""
    procs = row["procs"]
    parts = []
    for k, v in sorted(procs.items()):
        if not k.startswith(LOAD_PROCS) or (v["cpu"] < 0.5 and v["wakes"] < 5 and not k.startswith(("limen", "pleamar"))):
            continue
        parts.append(f"{k.split('[')[0]} {v['cpu']}%+{v['driver_cpu']}% {v['wakes']:.0f}w")
    l = row["limen"]
    c = l["counts"]
    clients = ", ".join(f"{k.split('[')[0]} {v['pointer_events']:.0f}ev {v['frame_asks']:.0f}fr"
                        for k, v in sorted(row["clients"].items()) if v["pointer_events"] or v["frame_asks"])
    return (f"LOAD {label:34} fed {row['feed']['fed']:7.0f}/s in {row['feed']['dispatches']:6.0f} dispatches | "
            + " | ".join(parts)
            + f" | limen loop {l['woke'].get('loop', 0):.0f}/s hit-tests {c.get('hit-tests', 0):.0f}/s wm-updates {c.get('wm-updates', 0):.0f}/s"
            + f" frames {l['frames']} rendered {l['render'].get('rendered', 0):.0f}/s"
            + f" {l['render'].get('pixels', 0) / 1e6:.2f} Mpx/s flushes {c.get('pointer-flushes', 0):.0f}/s"
            + f" material reads pointer {l['render'].get('material_pointer', False)}"
            + f" spent ms/s {l['spent_ms']} | to clients: {clients}"
            + " | asked " + ", ".join(f"{k.split('/')[-1]} {v:.0f}" for k, v in sorted(l.get("asked", {}).items(), key=lambda kv: -kv[1])[:4]))


def scene_counts(s, scenes):
    """Each scene's render counters (`frames`) and what kept it awake
    (`awake`), as scaena says them."""
    return {n: (s.say(n, "frames").strip(), s.say(n, "awake").strip()) for n in scenes}


def frames_said(text):
    """`painted N committed N ... rounds N` as numbers."""
    w = text.split()
    return {w[i]: int(w[i + 1]) for i in range(0, len(w) - 1, 2) if w[i + 1].isdigit()}


def pointer_load(s, label, cases, rates=(0, 125, 1000, 8000), seconds=4.0, batch=1, scenes=()):
    """Each case (name, x, y, radius, before): the pointer put at x, y, then
    moved along a circle of that radius at each rate (motions a second,
    from limen's test feed, `test-feed-motion`) for `seconds`, then left
    still: a row while it moves and one at rest after it."""
    rows = []
    for name, x, y, radius, before in cases:
        if before:
            before()
        for rate in rates:
            s.debug(f"pointer {x + radius} {y}")
            time.sleep(1.5)
            said_a = scene_counts(s, scenes)
            a = load_sample(s)
            if rate:
                s.debug(f"test-feed-motion {rate} {seconds} {radius} {batch}")
                time.sleep(seconds + 0.2)
            else:
                time.sleep(seconds)
            b = load_sample(s)
            said_b = scene_counts(s, scenes)
            for n in scenes:
                fa, fb = frames_said(said_a[n][0]), frames_said(said_b[n][0])
                dt = b["t"] - a["t"]
                rates_ = {k: round((fb[k] - fa.get(k, 0)) / dt, 1) for k in ("rounds", "painted", "committed", "rests")
                          if k in fb}
                awake = said_b[n][1].split(" · its logic woken by:")[0]
                print(f"SCENE {label} {name} {rate}/s {n}: {rates_} | {awake[-700:]}", flush=True)
            time.sleep(1.0)
            c = load_sample(s)
            time.sleep(2.0)
            d = load_sample(s)
            moving, rest = load_diff(a, b), load_diff(c, d)
            tag = f"{label} {name} {rate}/s"
            print(load_line(tag, moving), flush=True)
            if rate:
                print(load_line(tag + " after", rest), flush=True)
            rows.append({"label": label, "case": name, "rate": rate, "batch": batch, "moving": moving, "rest": rest,
                         "feed_sum": b["feed"]["sum"]})
    with open(os.path.join(s.out, f"pointer-load-{label}.json"), "w") as f:
        json.dump(rows, f, indent=1)
    return rows


def vitreus_prepare(s, out):
    """What a session with Vitreus needs before it starts: two 1920×1080
    outputs, as its screenshots are; the trial shortened; the compat folder
    (installed, or made of this build's programs); every hyprctl call it
    makes logged with its answer (victi-hypr). Returns victi-look."""
    globals()["SIZE"] = (1920, 1080)
    s.env["VICTI_LOOK_TRIAL"] = "20"
    if PREFIX:
        # As installed: scaena finds the compat folder beside
        # itself (PREFIX/lib/victi/compat/bin: pleamar, hyprctl,
        # victi-hypr), the session's PATH has PREFIX/bin.
        victi_look = installed("bin", "victi-look")
        installed("lib", "victi", "compat", "bin", "victi-hypr")
        for name in ("pleamar", "hyprctl"):
            installed("lib", "victi", "compat", "bin", name)
        print(f"  the installed layout: {PREFIX}", flush=True)
    else:
        victi_look = binary("VICTI_LOOK", "victi-session", "look", "target", "release", "victi-look")
        hypr = binary("VICTI_HYPR", "victi-session", "compat", "hypr", "target", "release", "victi-hypr")
        compat = os.path.join(s.rt, "compat-bin")
        os.makedirs(compat)
        os.symlink(s.scaena, os.path.join(compat, "pleamar"))
        os.symlink(hypr, os.path.join(compat, "hyprctl"))
        s.env["SCAENA_COMPAT_BIN"] = compat
        s.extra_bin = {"victi-hypr": hypr, "victi-shell": s.shell}
    s.env["VICTI_HYPR_LOG"] = os.path.join(out, "hyprctl-calls.log")
    return victi_look


def vitreus_apply(s, package, victi_look):
    """Vitreus installed from `package` and applied, its trial over."""
    s.until(lambda: "starting" not in s.msg("status"), "every scene running", timeout=120)
    vitreus_weather_stand_in(s)
    r = subprocess.run([victi_look, "install", package, "--yes"], env=s.env, capture_output=True, text=True, timeout=120)
    check(r.returncode == 0, f"victi-look install ({r.stderr.strip()[-400:]})")
    check(look_order(s, "apply", VITREUS) == "ok", "msg look apply vitreus")
    s.until(lambda: s.bar_layer() is None, "VictiDE's bar to go", timeout=60)
    s.until(lambda: panel(s) not in ("", "?"), "Vitreus's scene to answer", timeout=180)
    s.until(lambda: look_status(s)["state"] != "trial", "the trial to end", timeout=240)
    check(look_status(s)["state"] == "applied", "Vitreus applied after its trial")
    time.sleep(5)


def pointer_load_victide(s, seconds):
    """VictiDE's own shell: two outputs (the second at 100 Hz), the pointer
    over the wallpaper of each, the bar, a window, and two windows with
    focus following the mouse off and on."""
    s.debug("output-add 1280x720+1280+0:hz=100")
    s.until(lambda: len(s.state()["outputs"]) == 2, "a second output")
    s.until(lambda: "starting" not in s.msg("status"), "every scene running", timeout=90)
    s.wm_action("focus-workspace", "8")
    time.sleep(3)
    bar = s.bar_layer()["rect"]
    cases = [
        ("wallpaper-60Hz", 640, 420, 100, None),
        ("wallpaper-100Hz", 1280 + 640, 420, 100, None),
        ("bar", 640, bar[1] + bar[3] // 2, max(2, bar[3] // 2 - 6), None),
    ]
    # The dock, where it is shown: its magnification follows the pointer.
    dock = s.layer(DOCK)
    if dock is not None:
        d = dock["rect"]
        cases.append(("dock", d[0] + d[2] // 2, d[1] + d[3] * 2 // 3, max(2, min(d[2] // 4, d[3] // 4)), None))
    pointer_load(s, "victide", cases, seconds=seconds)
    s.window("victi-load-a", "30506f")
    win = next(w for w in s.windows() if w["app_id"] == "victi-load-a")["rect"]
    cx, cy = win[0] + win[2] // 2, win[1] + win[3] // 2
    pointer_load(s, "victide-window", [("window", cx, cy, 100, None)], seconds=seconds)
    s.window("victi-load-b", "6f3050")
    s.settle()
    ws = sorted((w["rect"] for w in s.windows() if w["app_id"].startswith("victi-load-") and w["visible"]), key=lambda r: r[0])
    edge = (ws[0][0] + ws[0][2] + ws[1][0]) // 2 if len(ws) > 1 else cx
    mid_y = ws[0][1] + ws[0][3] // 2
    pointer_load(s, "victide-ffm-off", [("two-windows", edge, mid_y, 150, None)], seconds=seconds)
    s.write_config("metator.toml", METATOR_TOML + "[focus]\nfollows_mouse = true\n")
    time.sleep(3)
    pointer_load(s, "victide-ffm-on", [("two-windows", edge, mid_y, 150, None)], seconds=seconds)
    s.write_config("metator.toml", METATOR_TOML)
    time.sleep(2)


def pointer_load_vitreus(s, package, victi_look, seconds):
    """Vitreus applied (its Frame layout), two 1920×1080 outputs, the second
    at 100 Hz: the pointer over its desktop on each, its frame, its bar and a
    window."""
    s.until(lambda: "starting" not in s.msg("status"), "every scene running", timeout=120)
    vitreus_weather_stand_in(s)
    r = subprocess.run([victi_look, "install", package, "--yes"], env=s.env, capture_output=True, text=True, timeout=120)
    check(r.returncode == 0, f"victi-look install ({r.stderr.strip()[-400:]})")
    check(look_order(s, "apply", VITREUS) == "ok", "msg look apply vitreus")
    s.until(lambda: s.bar_layer() is None, "VictiDE's bar to go", timeout=60)
    s.until(lambda: panel(s) not in ("", "?"), "Vitreus's scene to answer", timeout=180)
    s.until(lambda: look_status(s)["state"] != "trial", "the trial to end", timeout=240)
    s.say(VITREUS, "fact panel none")
    s.say(VITREUS, "emit bar_pick_pos 1")
    s.until(lambda: all(o["usable_area"][0] - o["rect"][0] >= 40 for o in s.metator_state()["outputs"]),
            "the Frame layout's room", timeout=30)
    s.wm_action("focus-workspace", "8")
    time.sleep(5)
    layers = [(l["namespace"], l["layer"], l["rect"], l.get("output")) for l in s.state()["layers"] if l.get("mapped")]
    with open(os.path.join(s.out, "pointer-load-layers.json"), "w") as f:
        json.dump(layers, f, indent=1)
    for l in layers:
        print(f"  layer {l}", flush=True)
    usable = s.metator_state()["outputs"][0]["usable_area"]
    for x, y in ((960, 540), (usable[0] // 2, 540), (960, usable[1] // 2), (1920 + 960, 540)):
        print(f"  under {x},{y}: {s.debug(f'under {x} {y}')}", flush=True)
    cases = [
        ("desktop-60Hz", 960, 540, 150, None),
        ("desktop-100Hz", 1920 + 960, 540, 150, None),
        ("frame-left", max(4, usable[0] // 2), 540, max(2, usable[0] // 2 - 4), None),
        ("frame-top", 960, max(4, usable[1] // 2), max(2, usable[1] // 2 - 4), None),
    ]
    pointer_load(s, "vitreus", cases, seconds=seconds, scenes=("vitreus",))
    s.window("victi-load-a", "30506f")
    win = next(w for w in s.windows() if w["app_id"] == "victi-load-a")["rect"]
    pointer_load(s, "vitreus-window", [("window", win[0] + win[2] // 2, win[1] + win[3] // 2, 150, None)], seconds=seconds)
    s.shot("pointer-load-vitreus")


def main():
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    out = os.path.abspath(sys.argv[1])
    s = Session(out)
    failed = None
    try:
        # No return in here: the session is stopped (and what it left is
        # looked for) below, and only then is "passed" said.
        if "--idle" in sys.argv:
            defaults = os.path.join(ROOT, "victi-config", "defaults", "shell.toml")
            s.start(shell_toml=open(defaults).read() if os.path.exists(defaults) else SHELL_TOML)
            at = sys.argv.index("--idle")
            idle(s, float(sys.argv[at + 1]) if len(sys.argv) > at + 1 else 30.0)
        elif "--measure" in sys.argv:
            if os.environ.get("VICTI_E2E_MEASURE_PLUGINS"):
                plugins_prepare(s)
            s.start()
            measure(s)
        elif "--dock" in sys.argv:
            s.start()
            print("dock:", flush=True)
            dock(s)
        elif "--player" in sys.argv:
            # lrclib.net stands in on this machine, so the test can tell
            # whether anything was asked at all.
            s.lrclib = Lrclib()
            s.env["VICTI_SHELL_LYRICS_URL"] = f"http://127.0.0.1:{s.lrclib.port}/api"
            s.start()
            print("player:", flush=True)
            try:
                player(s)
            finally:
                s.lrclib.close()
        elif "--night-light" in sys.argv:
            s.start()
            print("night light:", flush=True)
            night_light(s)
        elif "--polkit" in sys.argv:
            # At the debug level too: the password must not reach even the
            # most talkative log.
            os.environ["VICTI_SHELL_LOG"] = "debug"
            s.env["VICTI_SHELL_LOG"] = "debug"
            s.start(polkit=True)
            print("polkit:", flush=True)
            polkit(s)
        elif "--widgets" in sys.argv:
            s.start()
            print("desktop widgets:", flush=True)
            widgets(s)
        elif "--files" in sys.argv:
            files_fixture(s)
            s.start()
            print("the launcher's files:", flush=True)
            files(s)
        elif "--glass-dim" in sys.argv:
            s.start()
            print("glass dim:", flush=True)
            glass_dim(s)
        elif "--materials" in sys.argv:
            s.limen_extra = ["--material-budget", "1000"]
            s.start()
            print("materials:", flush=True)
            materials(s)
        elif "--status" in sys.argv:
            s.start(fakes=("nm", "bluez", "ppd"))
            print("status sheets:", flush=True)
            status_sheets(s)
        elif "--netagent" in sys.argv:
            s.start(fakes=("nm", "bluez"))
            print("network dialog:", flush=True)
            netagent(s)
        elif "--updates" in sys.argv:
            global UPDATES_TOML
            UPDATES_TOML = UPDATES_TOML_TEMPLATE.replace("RT", s.rt)
            bin_dir = os.path.join(s.rt, "upd-bin")
            os.makedirs(bin_dir, exist_ok=True)
            with open(os.path.join(bin_dir, "fake-checkupdates"), "w") as f:
                f.write(f"#!/bin/sh\necho run >> {s.rt}/updates.runs\ncat {s.rt}/updates.out 2>/dev/null\n"
                        f"exit $(cat {s.rt}/updates.code 2>/dev/null || echo 2)\n")
            with open(os.path.join(bin_dir, "fake-update"), "w") as f:
                f.write(f"#!/bin/sh\necho \"$@\" >> {s.rt}/fake-update.ran\nsleep 1\n")
            for name in ("fake-checkupdates", "fake-update"):
                os.chmod(os.path.join(bin_dir, name), 0o755)
            s.env["VICTI_UPDATES_SETTLE"] = "0"
            s.start(shell_toml=UPDATES_TOML, fakes=("nm",))
            print("updates:", flush=True)
            updates(s)
        elif "--looks" in sys.argv:
            # The trial is shortened: three times this, a minute by default.
            s.env["VICTI_LOOK_TRIAL"] = "10"
            looks_prepare(s)
            s.start()
            print("looks:", flush=True)
            looks(s)
            print("lock face:", flush=True)
            lock_face(s)
            print("look approvals:", flush=True)
            look_approvals(s)
            print("switching workspace under Victi Classic:", flush=True)
            s.until(lambda: "starting" not in s.msg("status"), "every scene running", timeout=90)
            # The look before on trial no more (a look is not applied over one on trial).
            s.until(lambda: look_status(s)["state"] == "applied", "the look before applied", timeout=90)
            check(look_order(s, "apply", "victi-classic") == "ok", "Victi Classic applied for the switch")
            s.until(lambda: (s.bar_layer() or {}).get("exclusive_zone") == 38, "Classic's bar", timeout=60)
            workspace_switch(s, "classic", lambda: s.wm_action("switch-workspace-down"),
                             lambda: s.wm_action("switch-workspace-up"))
            print("places under Victi Classic:", flush=True)
            arrange_shell_bar(s, "classic", "victi-bar-HEADLESS-1")
            print("look planum:", flush=True)
            look_planum(s)
        elif "--plugins" in sys.argv:
            s.env["VICTI_LOOK_TRIAL"] = "10"
            s.env["VICTI_LOOKS_SYSTEM"] = os.path.join(REPO, "looks")
            plugins_prepare(s)
            s.start(polkit=True)
            print("plugins:", flush=True)
            plugins(s)
        elif "--planum-shots" in sys.argv:
            # Planum's pictures: --look-planum with more of them in each
            # hero (PLANUM_SHOTS), and polkit's fake for its dialog.
            global PLANUM_SHOTS
            PLANUM_SHOTS = True
            s.env["VICTI_LOOK_TRIAL"] = "10"
            s.env["VICTI_LOOKS_SYSTEM"] = os.path.join(REPO, "looks")
            s.start(polkit=True)
            print("planum shots:", flush=True)
            look_planum(s)
        elif "--look-planum" in sys.argv:
            # Planum alone, as in --looks: the shipped looks from this
            # repository, the trial shortened.
            s.env["VICTI_LOOK_TRIAL"] = "10"
            s.env["VICTI_LOOKS_SYSTEM"] = os.path.join(REPO, "looks")
            plugins_prepare(s)
            s.start()
            print("look planum:", flush=True)
            look_planum(s)
            if look_status(s).get("state") in ("applied", "turned-back", "refused"):
                check(look_order(s, "apply", PLANUM) == "ok", "Planum applied for a plugin's keyboard mode")
                s.until(lambda: (s.bar_layer() or {}).get("exclusive_zone") == 44, "Planum's panel", timeout=90)
                s.until(lambda: "starting" not in s.msg("status"), "every scene running with Planum", timeout=90)
                mode_panel_under_look(s, "planum")
                s.until(lambda: look_status(s)["state"] == "applied", "Planum's trial to end", timeout=120)
                check(look_order(s, "apply", "victi") == "ok", "back to VictiDE's look")
        elif "--pointer-load" in sys.argv:
            at = sys.argv.index("--pointer-load")
            seconds = float(sys.argv[at + 1]) if len(sys.argv) > at + 1 and not sys.argv[at + 1].startswith("-") else 4.0
            # Material shaders stay on whatever lavapipe's speed; the
            # cursor drawn into the frames, as on DRM without a cursor plane.
            s.limen_extra = ["--material-budget", "1000", "--draw-cursor"]
            # The renderer's work left out (`test-render stub`): what
            # handling the pointer costs, apart from lavapipe's drawing.
            stub = "--render-stub" in sys.argv
            # `--primary-hz N`: the first output refreshes N times a second
            # (a 240 Hz gaming monitor beside the 100 Hz second one).
            hz = None
            if "--primary-hz" in sys.argv:
                hz = int(sys.argv[sys.argv.index("--primary-hz") + 1])
            if "--with-vitreus" in sys.argv:
                package = os.environ.get("VICTI_LOOK_VITREUS", "")
                if not os.path.exists(package):
                    skipped("pointer load with Vitreus", "VICTI_LOOK_VITREUS names no package")
                else:
                    victi_look = vitreus_prepare(s, out)
                    if hz:
                        s.limen_extra += ["--outputs", f"{SIZE[0]}x{SIZE[1]}:hz={hz}"]
                    s.start()
                    if stub:
                        s.debug("test-render stub")
                    s.debug("output-add 1920x1080+1920+0:hz=100")
                    s.until(lambda: len(s.state()["outputs"]) == 2, "a second output")
                    print("pointer load with Vitreus:", flush=True)
                    pointer_load_vitreus(s, package, victi_look, seconds)
            else:
                if hz:
                    s.limen_extra += ["--outputs", f"{SIZE[0]}x{SIZE[1]}:hz={hz}"]
                s.start()
                if stub:
                    s.debug("test-render stub")
                print("pointer load:", flush=True)
                pointer_load_victide(s, seconds)
        elif "--launch-output" in sys.argv:
            # Only where programs open: VictiDE's own shell, then (in a
            # session of its own, if VICTI_LOOK_VITREUS names the package)
            # Vitreus.
            s.start()
            print("launch output:", flush=True)
            launch_output(s)
            package = os.environ.get("VICTI_LOOK_VITREUS", "")
            if os.path.exists(package):
                s.stop()
                s = Session(os.path.join(out, "vitreus"))
                victi_look = vitreus_prepare(s, s.out)
                s.start()
                s.debug(f"output-add 1600x900+{SIZE[0]}+0")
                s.until(lambda: len(s.state()["outputs"]) == 2, "a second output")
                print("launch output with Vitreus:", flush=True)
                vitreus_apply(s, package, victi_look)
                launch_output(s, look=True)
            else:
                skipped("launch output with Vitreus", "VICTI_LOOK_VITREUS names no package")
        elif "--look-vitreus" in sys.argv:
            # Vitreus, the look package victi-session's looks/vitreus/build.sh
            # makes: named by VICTI_LOOK_VITREUS, else skipped (it is not
            # part of this repository). Two 1920×1080 outputs, as its
            # screenshots are; the trial shortened.
            package = os.environ.get("VICTI_LOOK_VITREUS", "")
            if not os.path.exists(package):
                skipped("look vitreus", "VICTI_LOOK_VITREUS names no package")
            else:
                victi_look = vitreus_prepare(s, out)
                plugins_prepare(s)
                s.start()
                s.debug("output-add 1920x1080+1920+0")
                s.until(lambda: len(s.state()["outputs"]) == 2, "a second output")
                print("look vitreus:", flush=True)
                look_vitreus(s, package, victi_look)
        elif "--previews" in sys.argv:
            s.env["VICTI_LOOK_TRIAL"] = "10"
            s.env["VICTI_LOOKS_SYSTEM"] = os.path.join(REPO, "looks")
            s.start()
            print("previews:", flush=True)
            previews(s)
        elif "--contrast" in sys.argv:
            s.start()
            print("text on glass:", flush=True)
            glass_contrast(s)
        elif "--surfaces" in sys.argv:
            # Every surface's words over the test pictures, every theme: a
            # table (OUT/*-legibility.txt), nothing failed. Vitreus's (if
            # VICTI_LOOK_VITREUS names its package), then VictiDE's own looks
            # in a session of their own; `--surfaces vitreus` or `victide`
            # for one. VICTI_LEG_WALLPAPERS, VICTI_LEG_THEMES,
            # VICTI_LEG_SURFACES, VICTI_LEG_LAYOUTS (themes whose bar is
            # measured in every layout), VICTI_LEG_LOOKS: lists, separated by
            # commas, of what to take. VICTI_LEG_MATERIALS: "budget" (the
            # default: material shaders kept on, as on a graphics card),
            # "default" (limen's own budget: on lavapipe the shaders are
            # switched off for time) or "off" (`[render] material_shaders =
            # false`: none from the start).
            at = sys.argv.index("--surfaces")
            only = sys.argv[at + 1] if len(sys.argv) > at + 1 and not sys.argv[at + 1].startswith("-") else None

            def listed(var, default):
                v = os.environ.get(var, "")
                return [x for x in v.split(",") if x] if v else default
            every = listed("VICTI_LEG_WALLPAPERS", ["bright-busy", "bright-flat", "dark", "split", "saturated", "stock-light"])
            materials = os.environ.get("VICTI_LEG_MATERIALS", "budget")

            def prepare(s):
                if materials == "budget":
                    s.limen_extra = ["--material-budget", "1000"]

            def no_shaders(s):
                if materials == "off":
                    s.write_config("limen.toml", LIMEN_TOML + "[render]\nmaterial_shaders = false\n")
                    time.sleep(2)
            package = os.environ.get("VICTI_LOOK_VITREUS", "")
            first = True
            if only in (None, "vitreus") and os.path.exists(package):
                prepare(s)
                victi_look = vitreus_prepare(s, s.out)
                vitreus_widgets_placed(s)
                s.start()
                s.debug("output-add 1920x1080+1920+0")
                s.until(lambda: len(s.state()["outputs"]) == 2, "a second output")
                no_shaders(s)
                vitreus_apply(s, package, victi_look)
                print("every surface of Vitreus:", flush=True)
                vitreus_surfaces_legibility(s, every, listed("VICTI_LEG_THEMES", VITREUS_THEMES),
                                            surfaces=listed("VICTI_LEG_SURFACES", None),
                                            layouts=listed("VICTI_LEG_LAYOUTS", ["glass"]),
                                            few=listed("VICTI_LEG_FEW", None))
                first = False
            elif only in (None, "vitreus"):
                print("every surface of Vitreus: skipped (VICTI_LOOK_VITREUS names no package)", flush=True)
            if only in (None, "victide"):
                if not first:
                    s.stop()
                    globals()["SIZE"] = (1280, 720)
                    s = Session(os.path.join(out, "victide"))
                prepare(s)
                s.env["VICTI_LOOK_TRIAL"] = "10"
                s.env["VICTI_LOOKS_SYSTEM"] = os.path.join(REPO, "looks")
                s.start(fakes=("nm", "bluez", "ppd"))
                no_shaders(s)
                s.until(lambda: "starting" not in s.msg("status"), "every scene running", timeout=90)
                print("every surface of VictiDE's looks:", flush=True)
                victide_surfaces_legibility(s, listed("VICTI_LEG_LOOKS", ["victi", "victi-classic"]), every)
        elif "--legibility" in sys.argv:
            # The desktop widgets' words over every test picture, in every
            # scheme: a table (OUT/*-legibility.txt) and a picture of each
            # case, nothing failed. VictiDE's own, then (in a session of its
            # own, if VICTI_LOOK_VITREUS names the package) Vitreus's;
            # `--legibility victide` or `vitreus` for one.
            at = sys.argv.index("--legibility")
            only = sys.argv[at + 1] if len(sys.argv) > at + 1 and not sys.argv[at + 1].startswith("-") else None
            every = ["bright-busy", "bright-flat", "dark", "split", "saturated", "stock-light"]
            # Material shaders stay on whatever lavapipe's speed, as on a
            # graphics card that keeps to limen's budget.
            s.limen_extra = ["--material-budget", "1000"]
            if only in (None, "victide"):
                s.start()
                print("legibility, VictiDE's widgets:", flush=True)
                victide_legibility(s, every, strict=False)
            package = os.environ.get("VICTI_LOOK_VITREUS", "")
            if only in (None, "vitreus") and os.path.exists(package):
                if only is None:
                    s.stop()
                    s = Session(os.path.join(out, "vitreus"))
                    s.limen_extra = ["--material-budget", "1000"]
                victi_look = vitreus_prepare(s, s.out)
                vitreus_widgets_placed(s)
                s.start()
                s.debug("output-add 1920x1080+1920+0")
                s.until(lambda: len(s.state()["outputs"]) == 2, "a second output")
                vitreus_apply(s, package, victi_look)
                print("legibility, Vitreus's widgets:", flush=True)
                vitreus_legibility(s, every, themes=("glass", "milk"), strict=False)
            elif only in (None, "vitreus"):
                skipped("legibility with Vitreus", "VICTI_LOOK_VITREUS names no package")
        else:
            s.start()
            print("checks:", flush=True)
            checks(s)
            features(s)
            print("places:", flush=True)
            arrange_shell_bar(s, "victi", "victi-bar-HEADLESS-1")
            if "--gallery" in sys.argv:
                print("gallery:", flush=True)
                gallery(s)
            print("restart:", flush=True)
            restart(s)
            print("clipboard races:", flush=True)
            clipboard_race(s)
            print("do not disturb from shell.toml:", flush=True)
            dnd_setting(s)
            print("a key let go after its popup closed:", flush=True)
            key_let_go_late(s)
            print("the supervisor killed:", flush=True)
            supervisor_killed(s)
            print("Caps Lock and Num Lock:", flush=True)
            lock_keys(s)
            print("the desktop widgets' legibility:", flush=True)
            victide_legibility(s, ["bright-flat", "dark", "split"], strict=True)
            print("launch output:", flush=True)
            launch_output(s)
            print("switching workspace:", flush=True)
            workspace_switch(s, "victide", lambda: s.wm_action("switch-workspace-down"),
                             lambda: s.wm_action("switch-workspace-up"))
            print("lock face:", flush=True)
            lock_face(s)
    except Failure as e:
        failed = e
        try:
            s.shot("failure")
        except Exception:
            pass
        try:
            for line in s.health():
                print(f"  health: {line}", flush=True)
        except Exception as e:
            print(f"  health: not known ({e})", flush=True)
    finally:
        try:
            s.stop()
        except Failure as e:
            failed = failed or e
    if SOFT_FAILED and not failed:
        failed = Failure(f"{len(SOFT_FAILED)} checks: {SOFT_FAILED}")
    for line in SKIPPED:
        print(f"SKIPPED: {line}", flush=True)
    if SKIPPED and not failed and os.environ.get("VICTI_TEST_STRICT") == "1":
        failed = Failure(f"{len(SKIPPED)} part(s) skipped, which VICTI_TEST_STRICT=1 forbids")
    if failed:
        print(f"FAILED: {failed}\n(logs and pictures in {out})", flush=True)
        sys.exit(1)
    print(f"passed (pictures in {out})")


if __name__ == "__main__":
    main()
