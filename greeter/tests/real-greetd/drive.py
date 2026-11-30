#!/usr/bin/env python3
"""Drives the login screen run.sh started under the real greetd, and checks
what greetd did. Arguments: the run directory and greetd's pid.

Steps: the login screen comes up (greetd started it, `GREETD_SOCK` reached
it); the only account is picked at once and greetd's conversation shows
pam_echo's info message and asks for the password; a wrong one is refused
(auth_error), the conversation is cancelled (greetd answers that cancel
with an error: its worker has gone) and a new one begins, asking again; the
right one starts the session greetd runs (its environment holds the four
variables the greeter names and nothing of the login screen); when it ends
greetd starts the login screen again; and when the login screen dies
(SIGABRT) greetd exits ("greeter exited without creating a session")
instead of starting it again, which is why greetd.service has
Restart=always.
"""

import json
import os
import signal
import socket
import sys
import time

W = sys.argv[1]
GREETD = int(sys.argv[2])
LOG = os.path.join(W, "greetd.log")
DEBUG = os.path.join(W, "debug")
TIMEOUT = 90

KEYS = {c: 2 + i for i, c in enumerate("1234567890")}
KEYS.update({c: 16 + i for i, c in enumerate("qwertyuiop")})
KEYS.update({c: 30 + i for i, c in enumerate("asdfghjkl")})
KEYS.update({c: 44 + i for i, c in enumerate("zxcvbnm")})
KEYS[" "] = 57
ENTER = 28


def fail(why):
    print(f"FAIL: {why}", flush=True)
    sys.exit(1)


def log():
    with open(LOG, encoding="utf-8", errors="replace") as f:
        return f.read().splitlines()


def alive(pid):
    try:
        os.kill(pid, 0)
    except ProcessLookupError:
        return False
    # A zombie is not alive.
    try:
        with open(f"/proc/{pid}/stat") as f:
            return f.read().split(") ", 1)[1][0] != "Z"
    except OSError:
        return False


def wait(what, done, timeout=TIMEOUT):
    end = time.time() + timeout
    while time.time() < end:
        if done():
            print(f"ok: {what}", flush=True)
            return
        if not alive(GREETD):
            fail(f"greetd is gone while waiting for {what}")
        time.sleep(0.05)
    fail(f"timed out waiting for {what}")


def count(line):
    return sum(1 for l in log() if l == line)


def wait_count(line, n):
    wait(f"{line!r} x{n}", lambda: count(line) >= n)


def request(line):
    with socket.socket(socket.AF_UNIX) as s:
        s.connect(DEBUG)
        s.sendall((line + "\n").encode())
        reply = b""
        while not reply.endswith(b"\n"):
            chunk = s.recv(65536)
            if not chunk:
                break
            reply += chunk
    value = json.loads(reply)
    if value.get("ok") is not True:
        fail(f"{line}: {reply!r}")
    return value


def key(code):
    request(f"key {code} press")
    request(f"key {code} release")


def type_text(text):
    for c in text:
        key(KEYS[c])


def greeter_pids():
    out = []
    for p in os.listdir("/proc"):
        if not p.isdigit():
            continue
        try:
            with open(f"/proc/{p}/cmdline", "rb") as f:
                argv = f.read().split(b"\0")
        except OSError:
            continue
        if argv and argv[0].endswith(b"/victi-greeter") and any(W.encode() in a for a in argv):
            out.append(int(p))
    return out


# 1. The login screen, started by greetd.
wait_count("shown", 1)
wait("limen's debug socket", lambda: os.path.exists(DEBUG))
# One account: picked at once; pam_echo's message acknowledged, then the
# password asked for.
wait_count("create_session", 1)
wait_count("acknowledge", 1)
wait_count("phase prompt", 1)

# 2. A wrong password.
type_text("wrong")
key(ENTER)
wait_count("cancel_session", 1)
wait_count("create_session", 2)
wait_count("phase failed", 1)
if count("started") != 0:
    fail("a wrong password started a session")

# 3. The right one: greetd starts the session.
type_text("correct horse")
key(ENTER)
wait_count("start_session", 1)
wait_count("started", 1)
env_file = os.path.join(W, "session-env")
wait("the session ran", lambda: os.path.exists(env_file))
with open(env_file) as f:
    env = dict(l.split("=", 1) for l in f.read().splitlines() if "=" in l)
for name, value in [
    ("XDG_SESSION_TYPE", "wayland"),
    ("XDG_SESSION_DESKTOP", "test"),
    ("DESKTOP_SESSION", "test"),
    ("XDG_CURRENT_DESKTOP", "test"),
    ("XDG_SEAT", "seat0"),
    ("USER", "root"),
]:
    if env.get(name) != value:
        fail(f"the session has {name}={env.get(name)!r}, not {value!r}")
for name in env:
    if name in ("GREETD_SOCK", "WAYLAND_DISPLAY", "WAYLAND_SOCKET", "DISPLAY") or name.startswith("LIMEN"):
        fail(f"the session has the login screen's {name}")
if "XDG_SESSION_CLASS" in env:
    fail("greetd left XDG_SESSION_CLASS in the session")
print("ok: the session's environment", flush=True)

# 4. The session ended: greetd starts the login screen again.
wait_count("shown", 2)
print("ok: the login screen is back after the session", flush=True)

# 5. The login screen dies: greetd does not start it again, it exits.
wait("the second greeter's process", lambda: len(greeter_pids()) == 1)
os.kill(greeter_pids()[0], signal.SIGABRT)
wait("greetd to exit", lambda: not alive(GREETD), timeout=30)
if not any("greeter exited without creating a session" in l for l in log()):
    fail("greetd did not say why it exited")
print("ok: greetd exits when the login screen dies (systemd's Restart= starts it again)", flush=True)
for p in greeter_pids():
    fail(f"a greeter is left: {p}")
print("PASS", flush=True)
