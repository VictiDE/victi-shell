#!/usr/bin/env python3
"""The dock's Quit of X11 programs, end to end: the session of run.py with
X11 (limen `--xwayland`, xwayland-satellite), and a GTK program of the
test's own (dock_app.py with GTK's X11 backend) that stays in the tray when
its window closes and has a helper process of its own.

    tests/e2e/dock_quit.py OUTDIR

Every X11 window is the satellite's to limen and metator, so the shell asks
the X server whose it is (X-Resource). Checked:

- started from the dock (a session of its own, as the launcher starts
  programs): Quit closes its window, then ends the program, its helper and
  its tray item;
- started by the test (in the test's own session: the program's descendants
  only): the same;
- one that refuses to close (it would ask to save): not signalled;
- with VICTI_SHELL_TEST_BIN (the supervisor's test binary), its test of a
  real X server run against this one: a window whose `_NET_WM_PID` lies is
  still found to be the test's own.

Needs what run.py needs, xwayland-satellite and GTK 3 built with X11.
Exits 0 with a `skipped:` line when xwayland-satellite is not installed.
"""

import os
import re
import shutil
import subprocess
import sys
import threading
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import run  # noqa: E402
from run import HERE, SHELL_TOML, Failure, Session, check, dock_click, dock_item  # noqa: E402

BAR = "victi-bar-HEADLESS-1"
APP = "victi-dock-x11"


class XSession(Session):
    """run.py's session with X11: limen serves X clients, and the session's
    parts (the shell) get its DISPLAY, as victi-session hands it on."""

    def make_env(self):
        env = super().make_env()
        bin_dir = os.path.join(self.rt, "x11-bin")
        os.makedirs(os.path.join(bin_dir, "prog"))
        # The program as a desktop entry runs it: a script that leaves a
        # helper behind and becomes the program. dock_app.py under the
        # program's name, as GTK makes WM_CLASS of it (`Victi-dock-x11`),
        # and xwayland-satellite the app id of that.
        for app, helper in (APP, 6061), (APP + "-t", 6062), (APP + "-stubborn", None):
            prog = os.path.join(bin_dir, "prog", app)
            os.symlink(os.path.join(HERE, "dock_app.py"), prog)
            if helper is None:
                continue
            path = os.path.join(bin_dir, app)
            with open(path, "w") as f:
                f.write(f"#!/bin/sh\nsleep {helper} &\nexec env GDK_BACKEND=x11 {sys.executable} {prog} {app} --tray\n")
            os.chmod(path, 0o755)
        with open(os.path.join(self.rt, "data", "applications", f"{APP}.desktop"), "w") as f:
            f.write(f"[Desktop Entry]\nType=Application\nName=Dock X11 App\nExec={bin_dir}/{APP}\n"
                    f"Icon=applications-games\nStartupWMClass={APP}\n")
        self.x11_bin = bin_dir
        return env

    def spawn(self, name, argv, env=None, keep_stdout=False):
        if name == "limen":
            argv = list(argv) + ["--xwayland"]
        p = super().spawn(name, argv, env, keep_stdout)
        if name == "limen":
            log = os.path.join(self.out, "limen.log")
            found = []

            def display():
                m = re.search(r"DISPLAY=(:\d+)", open(log).read())
                if m:
                    found.append(m.group(1))
                return bool(m)

            self.until(display, "limen's X display")
            self.env["DISPLAY"] = found[0]
        return p


def procs_of(s, *words):
    """The test's processes whose command line has all these words in it: pids."""
    want = f"XDG_RUNTIME_DIR={s.rt}".encode()
    out = []
    for pid in os.listdir("/proc"):
        if not pid.isdigit():
            continue
        try:
            with open(f"/proc/{pid}/cmdline", "rb") as f:
                cmd = f.read().split(b"\0")
            with open(f"/proc/{pid}/environ", "rb") as f:
                env = f.read().split(b"\0")
            with open(f"/proc/{pid}/stat") as f:
                if f.read().rsplit(")", 1)[1].split()[0] == "Z":
                    continue
        except OSError:
            continue
        line = b" ".join(cmd)
        if want in env and all(w.encode() in line for w in words):
            out.append(int(pid))
    return sorted(out)


def alive(pid):
    try:
        with open(f"/proc/{pid}/stat") as f:
            return f.read().rsplit(")", 1)[1].split()[0] != "Z"
    except OSError:
        return False


def session_of(pid):
    with open(f"/proc/{pid}/stat") as f:
        return int(f.read().rsplit(")", 1)[1].split()[3])


def comm(pid):
    with open(f"/proc/{pid}/comm") as f:
        return f.read().strip()


def x11_windows(s, app):
    return [w for w in s.metator_state()["windows"]
            if w["app_id"].lower() == app.lower() or w.get("title") == f"{app} window"]


def quit_(s, app_id, desktop="-"):
    """`victi-shell msg dock quit`, as the dock's menu asks (it waits for the
    windows, and the program, to go: up to some 16 s)."""
    r = subprocess.run([s.shell, "msg", "dock", "quit", app_id] + ([desktop] if desktop != "-" else []),
                       env=s.env, capture_output=True, text=True, timeout=30)
    if r.returncode != 0:
        raise Failure(f"victi-shell msg dock quit {app_id}: {r.stderr.strip()}")


def shell_log(s):
    return open(os.path.join(s.out, "shell.log")).read()


def quits(s, app, helper, how):
    """The program `app` (its window, tray item and helper `sleep HELPER`) is
    running: Quit it, and everything of it must go."""
    s.until(lambda: len(x11_windows(s, app)) == 1, f"{app}'s X11 window", timeout=60)
    w = x11_windows(s, app)[0]
    app_id = w["app_id"]
    check(w.get("pid") and comm(w["pid"]) == "xwayland-satell",
          f"limen and metator say the X11 window is the satellite's ({w.get('pid')}, app id {app_id})")
    s.until(lambda: s.zone(BAR, label="Dock test program") is not None, f"{app}'s tray item")
    s.until(lambda: len(procs_of(s, f"prog/{app} ")) == 1 and procs_of(s, "sleep", str(helper)), f"{app}'s processes")
    prog = procs_of(s, f"prog/{app} ")[0]
    sleeper = procs_of(s, "sleep", str(helper))[0]
    mine = os.getsid(0)
    print(f"  {app}: window {w['id']}, program {prog} (session {session_of(prog)}), helper {sleeper}; "
          f"the test's session {mine}, {how}", flush=True)
    before = len(shell_log(s))
    quit_(s, app_id, APP if app == APP else "-")
    s.until(lambda: not x11_windows(s, app), f"{app}'s window closed")
    s.until(lambda: not alive(prog), f"{app} ended")
    s.until(lambda: not alive(sleeper), f"{app}'s helper ended")
    s.until(lambda: s.zone(BAR, label="Dock test program") is None, f"{app}'s tray item gone")
    said = shell_log(s)[before:]
    check(f"pid {prog} by X-Resource" in said, f"the X server told the program's pid by X-Resource:\n{said}")
    check(f"SIGTERM to {prog} (python3)" in said or f"SIGTERM to {prog} (" in said, "SIGTERM to the program")
    check(f"SIGTERM to {sleeper} (sleep)" in said, "SIGTERM to its helper, once the program had gone")
    check("SIGKILL" not in said, "never SIGKILL")
    check(True, f"Quit of an X11 program {how}: its window, its process, its helper and its tray item gone")


def x11_quit(s):
    # Started from the dock: a session of its own.
    s.write_config("shell.toml", SHELL_TOML + f"[dock]\npinned = [\"{APP}\"]\n")
    s.until(lambda: dock_item(s, "Dock X11 App") is not None, "the X11 program kept in the dock")
    dock_click(s, "Dock X11 App")
    s.until(lambda: procs_of(s, f"prog/{APP} "), "the program started from the dock", timeout=60)
    prog = procs_of(s, f"prog/{APP} ")[0]
    check(session_of(prog) not in (os.getsid(0), 0), "started from the dock, it has a session of its own")
    quits(s, APP, 6061, "started from the dock")

    # Started by the test: its session is the test's, the shell's too.
    app = APP + "-t"
    s.spawn("x11-t", [os.path.join(s.x11_bin, app)], env=dict(s.env))
    s.until(lambda: procs_of(s, f"prog/{app} "), "the program started by the test", timeout=60)
    check(session_of(procs_of(s, f"prog/{app} ")[0]) == os.getsid(0), "started by the test, in the test's session")
    quits(s, app, 6062, "started from the test's session")

    # One that holds its window open is not signalled.
    app = APP + "-stubborn"
    stubborn = s.spawn("x11-stubborn", [sys.executable, os.path.join(s.x11_bin, "prog", app), app, "--refuse-close"],
                       env=dict(s.env, GDK_BACKEND="x11"), keep_stdout=True)
    said = []
    threading.Thread(target=lambda: [said.append(l.strip()) for l in stubborn.stdout], daemon=True).start()
    s.until(lambda: len(x11_windows(s, app)) == 1, "the stubborn X11 program's window", timeout=60)
    app_id = x11_windows(s, app)[0]["app_id"]
    quit_(s, app_id)
    s.until(lambda: "asked-to-close" in said, "it to be asked to close")
    time.sleep(2)
    check(stubborn.poll() is None and x11_windows(s, app), "an X11 program that holds its window open is not signalled")
    check(f"quit {app_id}: 1 window(s) still open" in shell_log(s), "and the shell says why")
    stubborn.terminate()
    stubborn.wait(5)

    # The supervisor's own test of a real X server, against this one.
    test_bin = os.environ.get("VICTI_SHELL_TEST_BIN")
    if test_bin:
        r = subprocess.run([test_bin, "x11::tests::a_real_server_tells_the_real_client", "--exact", "--nocapture"],
                           env=s.env, capture_output=True, text=True, timeout=60)
        out = r.stdout + r.stderr
        with open(os.path.join(s.out, "x11-unit-test.log"), "w") as f:
            f.write(out)
        check(r.returncode == 0 and "X-Resource found this process" in out,
              f"X-Resource tells the real client of a window whose _NET_WM_PID lies:\n{out[-2000:]}")
    else:
        print("  note: VICTI_SHELL_TEST_BIN not set: the real-server unit test was not run here", flush=True)


def main():
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    if not shutil.which("xwayland-satellite"):
        print("skipped: X11 Quit: xwayland-satellite is not installed")
        return
    out = os.path.abspath(sys.argv[1])
    s = XSession(out)
    failed = None
    try:
        s.start()
        print("dock quit, X11:", flush=True)
        x11_quit(s)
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
    print(f"passed (logs in {out})")


if __name__ == "__main__":
    main()
