#!/usr/bin/env python3
"""A StatusNotifierItem with a small dbusmenu, for the end-to-end test.

Registers with org.kde.StatusNotifierWatcher on the session bus it is given
(the test's private one, never the user's), shows an icon from the icon
theme, and writes what is done to it (activate, menu clicks) to stdout, one
line each, so the test can check that the bar's clicks reached it.

    sni_item.py ICON_NAME TITLE [ROWS]

With ROWS, the menu is that many plain rows, "Row 1" to "Row ROWS" (a menu
taller than the room under the bar). Needs dbus-python and PyGObject.

Two more, for a tray's whole agreement (a look's own tray, Vitreus's):

    SNI_MENU=rich      a menu with a submenu inside a submenu, checkmarks and
                       radio items on and off, separators and disabled rows
    SNI_PIXMAP=1       no icon name: its picture as pixels (IconPixmap), as
                       Electron and Telegram give theirs
    SNI_CONTROL=FIFO   it reads orders from that named pipe, a line each, and
                       says the change on the bus as items do (NewIcon,
                       NewTitle, NewStatus, NewToolTip):
                         icon NAME | pixmap RRGGBB | title WORDS |
                         status Active|Passive|NeedsAttention | tooltip WORDS

What is done to it is written as a line each: `activate`,
`secondary`, `scroll DELTA ORIENTATION`, `context`, `menu ID LABEL`,
`about-to-show ID`.
"""

import os
import sys

import dbus
import dbus.service
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib

ITEM = "org.kde.StatusNotifierItem"
MENU = "com.canonical.dbusmenu"

# id, label, enabled, kind ("" | "separator" | "checkmark"), toggled, children
MENU_TREE = [
    (1, "Open window", True, "", False, []),
    (2, "Mute alerts", True, "checkmark", True, []),
    (3, "", True, "separator", False, []),
    (4, "More", True, "", False, [(5, "About", True, "", False, [])]),
    (6, "Quit", True, "", False, []),
]


RICH_TREE = [
    (1, "Open window", True, "", False, []),
    (2, "Mute alerts", True, "checkmark", True, []),
    (3, "Show badge", True, "checkmark", False, []),
    (4, "", True, "separator", False, []),
    (5, "Speed", True, "", False, [
        (51, "Slow", True, "radio", False, []),
        (52, "Normal", True, "radio", True, []),
        (53, "", True, "separator", False, []),
        (54, "Deeper", True, "", False, [(541, "Deepest row", True, "", False, [])]),
    ]),
    (6, "Not now", False, "", False, []),
    (7, "", True, "separator", False, []),
    (8, "Quit", True, "", False, []),
]


def say(*words):
    print(*words, flush=True)


def pixmap(rgb):
    """A 22 and a 44 pixel square of that colour with a white diagonal, as
    ARGB32 in network order (the agreement's IconPixmap)."""
    r, g, b = (int(rgb[k:k + 2], 16) for k in (0, 2, 4))
    out = []
    for side in (22, 44):
        data = bytearray()
        for y in range(side):
            for x in range(side):
                if abs(x - y) <= side // 11:
                    data += bytes((255, 255, 255, 255))
                else:
                    data += bytes((255, r, g, b))
        out.append(dbus.Struct((dbus.Int32(side), dbus.Int32(side), dbus.Array(bytes(data), signature="y")), signature=None))
    return dbus.Array(out, signature="(iiay)")


class Item(dbus.service.Object):
    def __init__(self, bus, icon, title):
        super().__init__(bus, "/StatusNotifierItem")
        self.icon = icon
        self.title = title
        self.status = "Active"
        self.tip = "A test item"
        self.pixels = pixmap("3584e4") if os.environ.get("SNI_PIXMAP") else dbus.Array([], signature="(iiay)")
        if os.environ.get("SNI_PIXMAP"):
            self.icon = ""

    def props(self):
        return {
            "Category": "ApplicationStatus",
            "Id": os.environ.get("SNI_ID", "victi-test-item"),
            "Title": self.title,
            "Status": self.status,
            "IconName": self.icon,
            "IconPixmap": self.pixels,
            "AttentionIconName": "",
            "IconThemePath": "",
            "Menu": dbus.ObjectPath("/MenuBar"),
            "ItemIsMenu": False,
            "ToolTip": dbus.Struct(("", dbus.Array([], signature="(iiay)"), self.title, self.tip), signature=None),
        }

    def order(self, line):
        """One line of SNI_CONTROL: the property changed, the signal given."""
        word, _, rest = line.strip().partition(" ")
        if word == "icon":
            self.icon, self.pixels = rest, dbus.Array([], signature="(iiay)")
            self.NewIcon()
        elif word == "pixmap":
            self.icon, self.pixels = "", pixmap(rest)
            self.NewIcon()
        elif word == "title":
            self.title = rest
            self.NewTitle()
        elif word == "status":
            self.status = rest
            self.NewStatus(rest)
        elif word == "tooltip":
            self.tip = rest
            self.NewToolTip()
        else:
            return
        say("changed", word, rest)

    @dbus.service.signal(ITEM)
    def NewIcon(self):
        pass

    @dbus.service.signal(ITEM)
    def NewTitle(self):
        pass

    @dbus.service.signal(ITEM, signature="s")
    def NewStatus(self, status):
        pass

    @dbus.service.signal(ITEM)
    def NewToolTip(self):
        pass

    @dbus.service.method(dbus.PROPERTIES_IFACE, in_signature="ss", out_signature="v")
    def Get(self, iface, name):
        return self.props()[name]

    @dbus.service.method(dbus.PROPERTIES_IFACE, in_signature="s", out_signature="a{sv}")
    def GetAll(self, iface):
        return self.props()

    @dbus.service.method(ITEM, in_signature="ii")
    def Activate(self, x, y):
        say("activate")

    @dbus.service.method(ITEM, in_signature="ii")
    def SecondaryActivate(self, x, y):
        say("secondary")

    @dbus.service.method(ITEM, in_signature="ii")
    def ContextMenu(self, x, y):
        say("context")

    @dbus.service.method(ITEM, in_signature="is")
    def Scroll(self, delta, orientation):
        say("scroll", delta, orientation)


class Menu(dbus.service.Object):
    def __init__(self, bus):
        super().__init__(bus, "/MenuBar")
        self.revision = 1

    def node(self, entry, depth):
        ident, label, enabled, kind, toggled, children = entry
        props = {"label": label, "enabled": enabled, "visible": True}
        if kind == "separator":
            props = {"type": "separator", "visible": True}
        elif kind in ("checkmark", "radio"):
            props["toggle-type"] = kind
            props["toggle-state"] = dbus.Int32(1 if toggled else 0)
        if children:
            props["children-display"] = "submenu"
        kids = [self.node(c, depth - 1) for c in children] if depth != 0 else []
        return dbus.Struct((dbus.Int32(ident), dbus.Dictionary(props, signature="sv"), dbus.Array(kids, signature="v")), signature=None)

    def find(self, ident, entries=None):
        for e in entries if entries is not None else MENU_TREE:
            if e[0] == ident:
                return e
            found = self.find(ident, e[5])
            if found:
                return found
        return None

    @dbus.service.method(MENU, in_signature="iias", out_signature="u(ia{sv}av)")
    def GetLayout(self, parent, depth, names):
        if parent == 0:
            kids = [self.node(e, depth - 1 if depth > 0 else -1) for e in MENU_TREE]
            root = dbus.Struct((dbus.Int32(0), dbus.Dictionary({"children-display": "submenu"}, signature="sv"), dbus.Array(kids, signature="v")), signature=None)
        else:
            root = self.node(self.find(parent), depth)
        return dbus.UInt32(self.revision), root

    @dbus.service.method(MENU, in_signature="aias", out_signature="a(ia{sv})")
    def GetGroupProperties(self, ids, names):
        out = []
        for i in ids:
            e = self.find(i)
            if e:
                out.append(dbus.Struct((dbus.Int32(i), self.node(e, 0)[1]), signature=None))
        return dbus.Array(out, signature="(ia{sv})")

    @dbus.service.method(MENU, in_signature="isvu")
    def Event(self, ident, event, data, timestamp):
        if event == "clicked":
            e = self.find(ident)
            say("menu", ident, e[1] if e else "?")

    @dbus.service.method(MENU, in_signature="i", out_signature="b")
    def AboutToShow(self, ident):
        say("about-to-show", ident)
        return False

    @dbus.service.method(dbus.PROPERTIES_IFACE, in_signature="ss", out_signature="v")
    def Get(self, iface, name):
        return {"Version": dbus.UInt32(3), "Status": "normal", "TextDirection": "ltr"}[name]

    @dbus.service.method(dbus.PROPERTIES_IFACE, in_signature="s", out_signature="a{sv}")
    def GetAll(self, iface):
        return {"Version": dbus.UInt32(3), "Status": "normal", "TextDirection": "ltr"}


def main():
    global MENU_TREE
    icon = sys.argv[1] if len(sys.argv) > 1 else "audio-card"
    title = sys.argv[2] if len(sys.argv) > 2 else "Test item"
    if len(sys.argv) > 3:
        MENU_TREE = [(100 + k, f"Row {k + 1}", True, "", False, []) for k in range(int(sys.argv[3]))]
    elif os.environ.get("SNI_MENU") == "rich":
        MENU_TREE = RICH_TREE
    DBusGMainLoop(set_as_default=True)
    bus = dbus.SessionBus()
    name = f"org.kde.StatusNotifierItem-{os.getpid()}-1"
    held = dbus.service.BusName(name, bus)
    item = Item(bus, icon, title)
    Menu(bus)
    loop = GLib.MainLoop()

    control = os.environ.get("SNI_CONTROL")
    if control:
        # Opened read-write so that it never sees an end when a writer goes.
        fd = os.open(control, os.O_RDWR | os.O_NONBLOCK)
        pending = [b""]

        def readable(_fd, _cond):
            try:
                pending[0] += os.read(fd, 4096)
            except BlockingIOError:
                return True
            while b"\n" in pending[0]:
                line, pending[0] = pending[0].split(b"\n", 1)
                item.order(line.decode(errors="replace"))
            return True

        GLib.io_add_watch(fd, GLib.IO_IN, readable)

    def register():
        try:
            watcher = bus.get_object("org.kde.StatusNotifierWatcher", "/StatusNotifierWatcher")
            watcher.RegisterStatusNotifierItem(name, dbus_interface="org.kde.StatusNotifierWatcher")
            say("registered", name)
            return False
        except dbus.DBusException:
            return True  # no watcher yet: try again

    GLib.timeout_add(200, register)

    # A new watcher (a bar started again) knows nothing of us: register
    # again, as real items do.
    def owner_changed(owner):
        if owner:
            GLib.timeout_add(100, register)

    bus.watch_name_owner("org.kde.StatusNotifierWatcher", owner_changed)
    _ = held
    loop.run()


if __name__ == "__main__":
    main()
