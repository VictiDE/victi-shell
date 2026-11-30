#!/usr/bin/env python3
"""A stand-in for `scaena host`, for tests/takeover.rs: as the real one
(scaena's victi/host.md) it listens on $PLEAMAR_SOCKETS/NAME.sock, or on
NAME-PID.sock when something already answers on NAME.sock; says where on
its standard output (`host   · listening on PATH`); answers `hello`, `add`,
`list`, `remove` and `quit`; gives each added scene a socket of its own
under the same rule, which takes what the supervisor says to it (`get`
answers a screen's name, `watch` stays open). Unlike the real one it is
slow to leave: on SIGTERM (which it gets when its supervisor dies) it keeps
every socket answering for FAKE_HOST_LINGER_MS (a range, `200-1500`) before
it exits, and one start in FAKE_HOST_DEAF_ONE_IN ignores SIGTERM outright
(only SIGKILL ends it). FAKE_HOST_SLOW_START_MS delays its socket."""

import os
import random
import signal
import socket
import sys
import threading
import time

SOCKETS = os.environ["PLEAMAR_SOCKETS"]
START = time.time()


def ms_range(var, default):
    lo, _, hi = os.environ.get(var, default).partition("-")
    return random.uniform(float(lo), float(hi or lo)) / 1000.0


def listen(name):
    """The rule of scaena's `listen`: a live namesake keeps its name."""
    path = os.path.join(SOCKETS, f"{name}.sock")
    probe = socket.socket(socket.AF_UNIX)
    try:
        probe.connect(path)
        taken = True
    except OSError:
        taken = False
    finally:
        probe.close()
    if taken:
        name = f"{name}-{os.getpid()}"
        path = os.path.join(SOCKETS, f"{name}.sock")
    try:
        os.unlink(path)
    except FileNotFoundError:
        pass
    s = socket.socket(socket.AF_UNIX)
    s.bind(path)
    s.listen(64)
    return name, path, s


def serve(listener, answer):
    def one(c):
        with c, c.makefile("rw") as f:
            for line in f:
                reply = answer(line.strip())
                if reply is None:
                    continue
                f.write(reply + "\n")
                f.flush()

    def loop():
        while True:
            try:
                c, _ = listener.accept()
            except OSError:
                return
            threading.Thread(target=one, args=(c,), daemon=True).start()

    threading.Thread(target=loop, daemon=True).start()


def scene_answer(line):
    if line.startswith("get "):
        return '"FAKE-1"'
    if line == "hello":
        return "scaena 0.0 · scene fake · pid %d · language 0.9 · hosted, run 1" % os.getpid()
    return None


def main():
    args = sys.argv[1:]
    name = args[args.index("--answer-as") + 1] if "--answer-as" in args else "scaena-host"
    leaving = threading.Event()
    deaf_one_in = int(os.environ.get("FAKE_HOST_DEAF_ONE_IN", "0") or 0)
    if deaf_one_in and random.randrange(deaf_one_in) == 0:
        signal.signal(signal.SIGTERM, signal.SIG_IGN)
    else:
        signal.signal(signal.SIGTERM, lambda *_: leaving.set())
    time.sleep(ms_range("FAKE_HOST_SLOW_START_MS", "0-0"))
    name, path, listener = listen(name)
    slots = {}
    lock = threading.Lock()

    def answer(line):
        words = line.split()
        if not words:
            return None
        with lock:
            if words[0] == "hello":
                return "scaena 0.0 · host %s · pid %d · %d scenes · up %.0fs · language 0.9" % (
                    name, os.getpid(), len(slots), time.time() - START)
            if words[0] == "add" and len(words) >= 2:
                scene = words[1]
                if scene in slots:
                    return f"ok unchanged {scene}"
                taken, spath, s = listen(scene)
                slots[scene] = (taken, spath, s)
                serve(s, scene_answer)
                if taken != scene:
                    return f"ok added {scene} (started; it answers as {taken}: {scene} is taken by another program)"
                return f"ok added {scene} (started)"
            if words[0] == "remove" and len(words) == 2:
                slot = slots.pop(words[1], None)
                if slot is None:
                    return f"? there is no scene {words[1]} here"
                slot[2].close()
                try:
                    os.unlink(slot[1])
                except FileNotFoundError:
                    pass
                return f"ok removed {words[1]}"
            if words[0] == "list":
                lines = [f"{n} running gen 1 up 1.0s restarts 0 scene fake" for n in slots]
                return "\n".join(lines + [f"ok {len(slots)} scenes"])
            if words[0] == "quit":
                leaving.set()
                return "ok"
            return "? what"

    serve(listener, answer)
    print(f"host   · listening on {path}", flush=True)
    leaving.wait()
    # Slow to leave: everything still answers meanwhile.
    time.sleep(ms_range("FAKE_HOST_LINGER_MS", "0-0"))
    for _, spath, s in slots.values():
        s.close()
        try:
            os.unlink(spath)
        except FileNotFoundError:
            pass
    listener.close()
    try:
        os.unlink(path)
    except FileNotFoundError:
        pass
    os._exit(0)


main()
