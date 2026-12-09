#!/usr/bin/env python3
"""Rounds of run.py's key_let_go_late opening: the bar's calendar opened by
a click and Escape pressed, round after round, with run.py's Session (the
same binaries and environment variables as run.py).

    escape_race.py OUTDIR ROUNDS [--fixed] [--idle-after N]

Each round writes a line to OUTDIR/rounds.tsv: how long the scene took to
say the calendar is open, whether the bar's layer had the keyboard when
Escape was pressed (as limen's state says just after), and whether the
press closed the calendar.

Without --fixed, Escape is pressed as soon as the scene says the calendar
is open, as key_let_go_late did before: under load the bar's exclusive
keyboard comes with its next commit, a frame or more later, and a press in
between goes to whatever had the keyboard, so the calendar stays open
(at a load average near 40: the calendar left open in 16 rounds of 30
with the current limen and metator, 9 of 30 with the previous ones, every
time with the bar without the keyboard at the press). With --fixed, the
press waits for the bar's keyboard, as key_let_go_late does now (closed
in 30 rounds of 30 with either, under the same load).
"""
import os
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import run  # noqa: E402

out, rounds = sys.argv[1], int(sys.argv[2])
fixed = "--fixed" in sys.argv
os.makedirs(out, exist_ok=True)
s = run.Session(out)
BAR = "victi-bar-HEADLESS-1"
fails = 0
with open(os.path.join(out, "rounds.tsv"), "w") as log:
    log.write("round\tload\topen_ms\tbar_keyboard_at_press\tclosed\n")
    try:
        s.start()
        s.settle()
        z = s.zone(BAR, name="clock_hit")
        bar = s.bar_layer()["rect"]
        x, y = run.centre(z["box"], (bar[0], bar[1]))
        for i in range(rounds):
            load = open("/proc/loadavg").read().split()[0]
            t0 = time.time()
            s.click(x, y)
            s.until(lambda: s.get(BAR, "cal_open") == "true", "the calendar")
            t_open = time.time()
            if fixed:
                s.until(lambda: (s.bar_layer() or {}).get("focused"), "the bar's keyboard")
            s.debug(f"key {run.KEYS['Escape']} press")
            focused = (s.bar_layer() or {}).get("focused")
            closed = False
            end = time.time() + 5
            while time.time() < end:
                if s.get(BAR, "cal_open") == "false":
                    closed = True
                    break
                time.sleep(0.05)
            s.debug(f"key {run.KEYS['Escape']} release")
            if not closed:
                fails += 1
                s.until(lambda: (s.bar_layer() or {}).get("focused"), "the bar's keyboard")
                s.key("Escape")
                s.until(lambda: s.get(BAR, "cal_open") == "false", "closed after the round")
            log.write(f"{i}\t{load}\t{(t_open - t0) * 1000:.0f}\t{focused}\t{closed}\n")
            log.flush()
            time.sleep(0.6)
    finally:
        s.stop()
print(f"rounds {rounds}, the calendar left open {fails}", flush=True)
sys.exit(1 if fails else 0)
