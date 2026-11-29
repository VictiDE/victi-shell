#!/usr/bin/env python3
"""The shell end to end, headless: limen, metator and victi-shell on a
private runtime directory, a private session bus and a private sound server,
driven through limen's debug socket like a person would, and photographed.

    tests/e2e/run.py OUTDIR            the checks (exit status 1 on a failure)
    tests/e2e/run.py OUTDIR --gallery  the checks, then pictures of every
                                       surface in dark, light, high contrast
                                       and a large font

The programs come from the environment (defaults: the side-by-side
checkouts' release builds under ../):

    VICTI_LIMEN  VICTI_STUB_CLIENT  VICTI_METATOR  VICTI_SCAENA  VICTI_SHELL

Rendering is software Vulkan (lavapipe) unless VICTI_E2E_GPU=hardware.
Nothing of the caller's session is used: XDG_RUNTIME_DIR is a fresh 0700
directory, DBUS_SESSION_BUS_ADDRESS a dbus-daemon started here, the system
bus an address that does not exist, the sound server a pipewire +
pipewire-pulse + wireplumber of the test's own with every hardware monitor
off and a null sink as the only output. At the end the test fails if any
process with that runtime directory is still alive.

Needs python3 with PIL (pictures), dbus-python and PyGObject (the tray item,
sni_item.py), dbus-daemon, notify-send, pipewire, wireplumber, pactl.
"""

import json
import os
import shutil
import signal
import socket
import subprocess
import sys
import tempfile
import time

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.dirname(os.path.dirname(HERE))
ROOT = os.path.dirname(REPO)
SIZE = (1280, 720)
TIMEOUT = 40

KEYS = {
    "a": 30, "b": 48, "c": 46, "d": 32, "e": 18, "f": 33, "g": 34, "h": 35, "i": 23, "j": 36,
    "k": 37, "l": 38, "m": 50, "n": 49, "o": 24, "p": 25, "q": 16, "r": 19, "s": 31, "t": 20,
    "u": 22, "v": 47, "w": 17, "x": 45, "y": 21, "z": 44, " ": 57,
    "Return": 28, "Escape": 1, "Up": 103, "Down": 108, "Left": 105, "Right": 106, "Tab": 15,
    "LeftMeta": 125,
}
BTN_LEFT, BTN_RIGHT = 0x110, 0x111

SHELL_TOML = """version = 1
[bar]
modules_left = ["workspaces", "title"]
modules_center = ["clock"]
modules_right = ["tray", "network", "volume", "battery"]
[bar.clock]
show_date = true
[notifications]
timeout_ms = 60000
"""

METATOR_TOML = """version = 1
mode = "tiling"
[columns]
default_width = 0.5
gap = 8.0
outer_gap = 8.0
"""

WIREPLUMBER_CONF = """wireplumber.profiles = {
  main = {
    monitor.alsa = disabled
    monitor.alsa-midi = disabled
    monitor.bluez = disabled
    monitor.bluez.seat-monitoring = disabled
    monitor.v4l2 = disabled
    monitor.libcamera = disabled
    support.reserve-device = disabled
    support.logind = disabled
  }
}
"""


def binary(var, *rel):
    path = os.environ.get(var) or os.path.join(ROOT, *rel)
    if not os.path.exists(path):
        sys.exit(f"e2e: {var} not found at {path}: build it, or set {var}")
    return path


class Failure(Exception):
    pass


class Session:
    def __init__(self, out):
        self.out = out
        os.makedirs(out, exist_ok=True)
        self.limen = binary("VICTI_LIMEN", "limen", "target", "release", "limen")
        self.stub = binary("VICTI_STUB_CLIENT", "limen", "target", "release", "stub-client")
        self.metator = binary("VICTI_METATOR", "metator", "target", "release", "metator")
        self.scaena = binary("VICTI_SCAENA", "scaena", "target", "release", "scaena")
        self.shell = binary("VICTI_SHELL", os.path.basename(REPO), "supervisor", "target", "release", "victi-shell")
        self.rt = tempfile.mkdtemp(prefix="victi-shell-e2e-", dir="/tmp")
        os.chmod(self.rt, 0o700)
        self.config = os.path.join(self.rt, "config")
        os.makedirs(self.config)
        self.procs = []
        self.debug_sock = None
        self.env = self.make_env()

    # ── the environment ─────────────────────────────────────────

    def make_env(self):
        env = {k: v for k, v in os.environ.items() if not k.startswith(("WAYLAND_", "DBUS_", "PULSE_", "PIPEWIRE_", "XDG_"))}
        env.pop("DISPLAY", None)
        data = os.path.join(self.rt, "data")
        os.makedirs(os.path.join(data, "applications"))
        with open(os.path.join(data, "applications", "victi-test-stub.desktop"), "w") as f:
            f.write(f"[Desktop Entry]\nType=Application\nName=Stub Window\nGenericName=A window for the test\n"
                    f"Exec={self.stub} --window launched=4a7fd0\nIcon=utilities-terminal\nKeywords=test;\n")
        wp = os.path.join(self.rt, "xdg-config", "wireplumber", "wireplumber.conf.d")
        os.makedirs(wp)
        with open(os.path.join(wp, "90-victi-test.conf"), "w") as f:
            f.write(WIREPLUMBER_CONF)
        env.update({
            "XDG_RUNTIME_DIR": self.rt,
            "XDG_CONFIG_HOME": os.path.join(self.rt, "xdg-config"),
            "XDG_DATA_HOME": data,
            "XDG_DATA_DIRS": "/usr/local/share:/usr/share",
            "XDG_CACHE_HOME": os.path.join(self.rt, "cache"),
            "XDG_STATE_HOME": os.path.join(self.rt, "state"),
            "DBUS_SESSION_BUS_ADDRESS": f"unix:path={self.rt}/bus",
            "DBUS_SYSTEM_BUS_ADDRESS": f"unix:path={self.rt}/no-system-bus",
            "PIPEWIRE_RUNTIME_DIR": self.rt,
            "PULSE_RUNTIME_PATH": os.path.join(self.rt, "pulse"),
            "PLEAMAR_NO_PORTAL": "1",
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

    def start(self, victi_toml=""):
        self.write_config("shell.toml", SHELL_TOML)
        self.write_config("metator.toml", METATOR_TOML)
        self.write_config("victi.toml", victi_toml or "version = 1\n")
        self.spawn("dbus", ["dbus-daemon", "--session", f"--address=unix:path={self.rt}/bus", "--nofork", "--nopidfile"])
        self.wait_path(os.path.join(self.rt, "bus"), "the session bus")
        self.spawn("pipewire", ["pipewire"])
        self.wait_path(os.path.join(self.rt, "pipewire-0"), "pipewire")
        self.spawn("wireplumber", ["wireplumber"])
        self.spawn("pipewire-pulse", ["pipewire-pulse"])
        self.wait_path(os.path.join(self.rt, "pulse", "native"), "pipewire-pulse")
        self.pactl("load-module", "module-null-sink", "sink_name=victi_test", "sink_properties=device.description=Speakers")
        self.until(lambda: "victi_test" in self.pactl("get-default-sink"), "the null sink to be the default")
        self.pactl("set-sink-volume", "@DEFAULT_SINK@", "62%")

        limen_env = dict(self.env)
        self.spawn("limen", [self.limen, "--backend", "headless", "--socket", "e2e", "--wm-socket", "e2e-wm",
                             "--size", f"{SIZE[0]}x{SIZE[1]}", "--debug-socket", "e2e-debug"], env=limen_env)
        self.wait_path(os.path.join(self.rt, "e2e-debug"), "limen's debug socket")
        self.debug_sock = socket.socket(socket.AF_UNIX)
        self.debug_sock.connect(os.path.join(self.rt, "e2e-debug"))
        self.debug_file = self.debug_sock.makefile("rw")
        wm_env = dict(self.env, WAYLAND_DISPLAY="e2e-wm", LIMEN_WM_DISPLAY="e2e-wm")
        self.spawn("metator", [self.metator, "--config-dir", self.config], env=wm_env)
        self.until(lambda: self.state()["wm"]["bound"] is True, "metator to bind")
        self.env["WAYLAND_DISPLAY"] = "e2e"
        self.spawn("shell", [self.shell, "--scenes", REPO, "--scaena", self.scaena, "--config-dir", self.config])
        self.until(lambda: self.bar_layer() is not None, "the bar")
        self.until(lambda: self.zone("victi-bar-HEADLESS-1", name="clock_hit") is not None, "the bar's clock to be laid out", timeout=60)

    def stop(self):
        """Stops everything; fails if a process of the session is left."""
        shell = [p for n, p in self.procs if n == "shell"]
        for p in shell:
            p.send_signal(signal.SIGTERM)
            try:
                p.wait(10)
            except subprocess.TimeoutExpired:
                raise Failure("victi-shell did not stop on SIGTERM")
            if p.returncode != 0:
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
        left = self.leftovers()
        for pid, _ in left:
            try:
                os.kill(pid, signal.SIGKILL)
            except OSError:
                pass
        shutil.rmtree(self.rt, ignore_errors=True)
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
                    raise Failure(f"{name} exited ({p.returncode}) while waiting for {what}")
            time.sleep(0.1)
        raise Failure(f"timed out waiting for {what}" + (f" (last: {last})" if last else ""))

    def wait_path(self, path, what):
        self.until(lambda: os.path.exists(path), what)

    def settle(self):
        """Waits for the scenes' springs to come to rest (they run under a
        second), then for limen to have shown the result."""
        time.sleep(0.8)
        self.until(lambda: self.state()["settled"] is True, "limen to settle")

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
        code = KEYS[name]
        self.debug(f"key {code} press")
        self.debug(f"key {code} release")
        time.sleep(0.03)

    def type(self, text):
        for c in text:
            self.key(c)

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

    def get(self, scene, name):
        return self.say(scene, f"get {name}").strip()

    def pactl(self, *args):
        r = subprocess.run(["pactl", *args], env=self.env, capture_output=True, text=True, timeout=10)
        return r.stdout.strip()

    def window(self, app_id, color):
        env = dict(self.env)
        self.spawn(f"stub-{app_id}", [self.stub, "--window", f"{app_id}={color}"], env=env)
        self.until(lambda: any(w["app_id"] == app_id and w["visible"] for w in self.windows()), f"window {app_id}")

    def metator_state(self):
        r = subprocess.run([self.metator, "msg", "state"], env=dict(self.env, WAYLAND_DISPLAY="e2e"), capture_output=True, text=True, timeout=10)
        return json.loads(r.stdout)["state"]


def centre(box, origin=(0, 0)):
    x, y, w, h = box
    return origin[0] + x + w / 2, origin[1] + y + h / 2


def check(cond, what):
    if not cond:
        raise Failure(what)
    print(f"  ok  {what}", flush=True)


def audit(s, scene, what):
    """Everything a surface tells assistive technology and agents that is not a
    loose text (a zone, a field) has a role and a label. A list that scrolls
    (a column with a `view:`) cannot carry a label of its own in the language:
    it is read through its items, which do."""
    bad = []

    def walk(nodes):
        for n in nodes:
            role = n.get("role")
            if role not in ("text", "list") and (not role or not (n.get("label") or "").strip()):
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
    check(bar["exclusive_zone"] == 40 and round(bar["rect"][3]) == 40, "the bar is a 40 px top layer that reserves its height")
    names = s.mapped_layers()
    check(names == ["victi-bar-HEADLESS-1"], f"nothing else is mapped while closed ({names})")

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

    # The mode indicator.
    mode = s.zone(BAR, name="mode_hit")
    s.click(*centre(mode["box"]))
    s.until(lambda: s.metator_state()["mode"] == "stacking", "stacking after a click on the mode")
    s.click(*centre(mode["box"]))
    s.until(lambda: s.metator_state()["mode"] == "tiling", "tiling again")
    check(True, "the mode indicator switches tiling and stacking")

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
    s.until(lambda: any(p.get("name") == "calendar" for p in s.describe(BAR)), "the calendar popup on screen")
    s.settle()
    s.shot("e2e-03-calendar")
    s.dump("bar-calendar", BAR)
    audit(s, BAR, "the bar and its calendar")
    s.click(*centre(clock["box"]))
    s.until(lambda: s.get(BAR, "cal_open") == "false", "the calendar to close")
    check(True, "the clock opens and closes the calendar")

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
    tray = s.zone(BAR, label="Test item")
    s.click(*centre(tray["box"]))
    s.until(lambda: "activate" in lines, "the item to hear its click")
    check(True, "a click on a tray icon activates its item")
    s.click(*centre(tray["box"]), button=BTN_RIGHT)
    s.until(lambda: s.get(BAR, "menu_open") == "true", "the item's menu to open")
    s.settle()
    s.shot("e2e-04-tray-menu")
    audit(s, BAR, "the bar and the tray menu")
    row = s.zone(BAR, label="Open window", part="tray_menu")
    check(row is not None, "the menu shows the item's rows")
    s.say(BAR, f"press {row['name']}")
    s.until(lambda: any(l.startswith("menu 1") for l in lines), "the item to hear the menu click")
    check(True, "a menu row reaches the item (dbusmenu)")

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

    # The launcher: toggled from outside, typed into, Enter starts the entry.
    s.msg("launcher", "toggle")
    s.until(lambda: (s.layer("victi-launcher") or {}).get("keyboard_interactivity") == "exclusive", "the launcher with the keyboard")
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
    s.until(lambda: s.mapped_layers() == ["victi-bar-HEADLESS-1"], "the closed launcher and the notifications to be unmapped")
    check(True, f"closed surfaces are unmapped, only the bar is on screen ({s.mapped_layers()})")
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


THEMES = [
    ("dark", "version = 1\n[appearance]\nscheme = \"dark\"\n"),
    ("light", "version = 1\n[appearance]\nscheme = \"light\"\n"),
    ("contrast", "version = 1\n[appearance]\nscheme = \"dark\"\nhigh_contrast = true\n"),
    ("large", "version = 1\n[appearance]\nscheme = \"dark\"\nfont_size = 16\n"),
]


def gallery(s):
    """The final states of every surface, per theme, for people to look at."""
    BAR = "victi-bar-HEADLESS-1"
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


def restart(s):
    """A scene that dies is started again. Last, because afterwards the bar is
    the newest layer surface: limen arranges layer surfaces in the order they
    were made, so a popup made before it is no longer placed below the bar's
    reserved strip (see the note at the end)."""
    BAR = "victi-bar-HEADLESS-1"
    pid = int(s.msg("status").split("bar:HEADLESS-1: pid ")[1].split()[0])
    os.kill(pid, signal.SIGKILL)
    s.until(lambda: "pid" in s.msg("status") and f"pid {pid}" not in s.msg("status"), "the bar to be started again")
    s.until(lambda: s.zone(BAR, label="Workspace 1") is not None, "the new bar to show the workspaces again")
    s.until(lambda: s.zone(BAR, label="Test item") is not None, "the tray item in the new bar")
    check(True, "a bar that dies is started again, told the state, and its tray filled again")

    # What limen does with it: a surface made before the bar (the notifications,
    # here, which have shown a popup already) is no longer put below its strip.
    # Not this repository's to fix (limen: arrange the exclusive zones of every
    # layer surface first, as wlroots does, or map a layer surface again at
    # the end when it is unmapped and remapped); said, not failed.
    subprocess.run(["notify-send", "-a", "Mail", "-u", "critical", "After the restart", "Where does this popup go?"], env=s.env, timeout=10)
    s.until(lambda: s.layer("victi-notifications") is not None, "a popup after the restart")
    top = s.layer("victi-notifications")["rect"][1]
    if top < 40:
        print(f"  KNOWN ISSUE: after a bar restart the popups are placed at y={top:.0f}, over the bar (limen arranges layer surfaces in creation order)", flush=True)
    else:
        print(f"  ok  the popups are still placed below the bar after it restarted (y={top:.0f})", flush=True)


def main():
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    out = os.path.abspath(sys.argv[1])
    s = Session(out)
    failed = None
    try:
        s.start()
        print("checks:", flush=True)
        checks(s)
        if "--gallery" in sys.argv:
            print("gallery:", flush=True)
            gallery(s)
        print("restart:", flush=True)
        restart(s)
    except Failure as e:
        failed = e
        try:
            s.shot("failure")
        except Exception:
            pass
    finally:
        try:
            s.stop()
        except Failure as e:
            failed = failed or e
    if failed:
        print(f"FAILED: {failed}\n(logs and pictures in {out})", flush=True)
        sys.exit(1)
    print(f"passed (pictures in {out})")


if __name__ == "__main__":
    main()
