# An assistive technology's side for the dock's checks in run.py (after
# metator's tests/e2e/atspi.py): on the AT-SPI bus the session's bus leads to,
#   menu NAME   prints the subtree of the first node with role "menu" and that
#               name (any application, any window) as JSON lines: depth, role,
#               name, states; nothing if there is none within 5 s
import json, sys, time
import gi
gi.require_version("Atspi", "2.0")
from gi.repository import Atspi

STATES = [("focused", Atspi.StateType.FOCUSED), ("checked", Atspi.StateType.CHECKED),
          ("expandable", Atspi.StateType.EXPANDABLE), ("expanded", Atspi.StateType.EXPANDED),
          ("selected", Atspi.StateType.SELECTED), ("enabled", Atspi.StateType.ENABLED),
          ("checkable", Atspi.StateType.CHECKABLE)]


def find(o, role, name, depth=0):
    if o is None or depth > 40:
        return None
    try:
        if o.get_role_name() == role and o.get_name() == name:
            return o
        for i in range(o.get_child_count()):
            r = find(o.get_child_at_index(i), role, name, depth + 1)
            if r is not None:
                return r
    except Exception:
        return None
    return None


def walk(o, depth, out):
    s = o.get_state_set()
    out.append({"depth": depth, "role": o.get_role_name(), "name": o.get_name() or "",
                "states": [n for n, t in STATES if s.contains(t)]})
    for i in range(o.get_child_count()):
        c = o.get_child_at_index(i)
        if c is not None:
            walk(c, depth + 1, out)


if sys.argv[1] == "menu":
    end = time.time() + 5
    while time.time() < end:
        node = find(Atspi.get_desktop(0), "menu", sys.argv[2])
        if node is not None:
            out = []
            walk(node, 0, out)
            for n in out:
                print(json.dumps(n))
            break
        time.sleep(0.2)
