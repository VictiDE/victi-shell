#!/usr/bin/env python3
"""A stand-in for polkit on a private bus, and for polkit's helper, for
tests/e2e/run.py --polkit.

    fake_polkit.py BUS_ADDRESS HELPER_SOCKET PASSWORD

Takes org.freedesktop.PolicyKit1 on that bus (never the machine's: the test
starts a dbus-daemon of its own for it) and answers what an authentication
agent asks of polkitd: RegisterAuthenticationAgent (refused, as polkitd
refuses it, while told the session is taken by another agent) and
UnregisterAuthenticationAgent. It listens on HELPER_SOCKET as polkit 126's
helper does (/run/polkit/agent-helper.socket): the agent writes the user and
the cookie, a line each; it is asked "Password: ", and the answer is
PASSWORD or not. Nothing here asks PAM, and the real polkit is never touched.

Orders on standard input, a line each:

    begin COOKIE UID ACTION MESSAGE...   polkitd asks the agent (BeginAuthentication)
    cancel COOKIE                        polkitd gives up on it (CancelAuthentication)
    taken 1|0                            another agent holds the session, or not
    restart                              polkit leaves the bus and comes back

What it says on standard output, a line each:

    ready
    registered SENDER SESSION PATH       an agent registered (or `refused SENDER`)
    agent-gone SENDER                    the registered agent's connection went
    helper COOKIE USER right|wrong       an answer the helper got (never the answer)
    result COOKIE ok|ERROR               BeginAuthentication's reply
"""
import os
import socket
import sys
import threading

import dbus
import dbus.service
from dbus.mainloop.glib import DBusGMainLoop
from gi.repository import GLib

DBusGMainLoop(set_as_default=True)
BUS = dbus.bus.BusConnection(sys.argv[1])
HELPER = sys.argv[2]
PASSWORD = sys.argv[3]
NAME = "org.freedesktop.PolicyKit1"
IFACE = "org.freedesktop.PolicyKit1.Authority"
AGENT_IFACE = "org.freedesktop.PolicyKit1.AuthenticationAgent"

said = threading.Lock()
state = {"taken": False, "agent": None, "cookies": {}}


def say(line):
    with said:
        print(line, flush=True)


class Authority(dbus.service.Object):
    def __init__(self):
        super().__init__(BUS, "/org/freedesktop/PolicyKit1/Authority")

    # polkit's own signature: the agent's object path travels as a string.
    @dbus.service.method(IFACE, in_signature="(sa{sv})ss", sender_keyword="sender")
    def RegisterAuthenticationAgent(self, subject, locale, path, sender=None):
        if state["taken"]:
            say(f"refused {sender}")
            raise dbus.exceptions.DBusException(
                "An authentication agent already exists for the given subject",
                name="org.freedesktop.PolicyKit1.Error.Failed",
            )
        session = str(subject[1].get("session-id", ""))
        state["agent"] = (str(sender), str(path))
        say(f"registered {sender} {session} {path}")

    @dbus.service.method(IFACE, in_signature="(sa{sv})s", sender_keyword="sender")
    def UnregisterAuthenticationAgent(self, subject, path, sender=None):
        if state["agent"] and state["agent"][0] == sender:
            state["agent"] = None
            say(f"unregistered {sender}")


def owner_changed(name, old, new):
    agent = state["agent"]
    if agent and name == agent[0] and not new:
        state["agent"] = None
        say(f"agent-gone {name}")


def begin(cookie, uid, action, message):
    agent = state["agent"]
    if agent is None:
        say(f"result {cookie} no-agent")
        return
    state["cookies"][cookie] = int(uid)
    proxy = BUS.get_object(agent[0], agent[1])
    who = dbus.Dictionary({"uid": dbus.UInt32(int(uid))}, signature="sv")
    identities = dbus.Array([dbus.Struct(("unix-user", who), signature="sa{sv}")], signature="(sa{sv})")
    proxy.BeginAuthentication(
        action, message, "drive-harddisk", dbus.Dictionary({}, signature="ss"), cookie, identities,
        dbus_interface=AGENT_IFACE, timeout=3600,
        reply_handler=lambda: say(f"result {cookie} ok"),
        error_handler=lambda e: say(f"result {cookie} {e.get_dbus_name()}"),
    )


def cancel(cookie):
    agent = state["agent"]
    if agent is None:
        return
    proxy = BUS.get_object(agent[0], agent[1])
    proxy.CancelAuthentication(cookie, dbus_interface=AGENT_IFACE,
                               reply_handler=lambda: None, error_handler=lambda e: None)


def restart():
    # polkitd forgets its agents when it goes.
    state["agent"] = None
    BUS.release_name(NAME)
    GLib.timeout_add(300, lambda: BUS.request_name(NAME) and False)


pending = b""


def order(source, condition):
    """Every whole line that has come on standard input (read from the
    descriptor: a buffered readline would keep a second line in Python's
    buffer, where the watch never sees it)."""
    global pending
    chunk = os.read(sys.stdin.fileno(), 65536)
    if not chunk:
        GLib.idle_add(loop.quit)
        return False
    pending += chunk
    while b"\n" in pending:
        raw, pending = pending.split(b"\n", 1)
        words = raw.decode().split()
        if not words:
            continue
        if words[0] == "begin" and len(words) >= 5:
            begin(words[1], words[2], words[3], " ".join(words[4:]))
        elif words[0] == "cancel" and len(words) == 2:
            cancel(words[1])
        elif words[0] == "taken" and len(words) == 2:
            state["taken"] = words[1] == "1"
        elif words[0] == "restart":
            restart()
    return True


def helper():
    """polkit 126's helper socket: user, cookie; then PAM's conversation."""
    if os.path.exists(HELPER):
        os.remove(HELPER)
    srv = socket.socket(socket.AF_UNIX)
    srv.bind(HELPER)
    os.chmod(HELPER, 0o600)
    srv.listen(8)
    while True:
        conn, _ = srv.accept()
        threading.Thread(target=attend, args=(conn,), daemon=True).start()


def attend(conn):
    f = conn.makefile("rw", encoding="utf-8", newline="\n")
    try:
        user = f.readline().rstrip("\n")
        cookie = f.readline().rstrip("\n")
        f.write("PAM_TEXT_INFO The stand-in for polkit's helper\n")
        f.write("PAM_PROMPT_ECHO_OFF Password: \n")
        f.flush()
        answer = f.readline()
        if not answer:
            return
        right = answer.rstrip("\n") == PASSWORD and cookie in state["cookies"]
        answer = None
        say(f"helper {cookie} {user} {'right' if right else 'wrong'}")
        f.write("SUCCESS\n" if right else "FAILURE\n")
        f.flush()
    except OSError:
        pass
    finally:
        conn.close()


authority = Authority()
name = dbus.service.BusName(NAME, BUS)
BUS.add_signal_receiver(owner_changed, signal_name="NameOwnerChanged", dbus_interface="org.freedesktop.DBus")
threading.Thread(target=helper, daemon=True).start()
loop = GLib.MainLoop()
GLib.io_add_watch(sys.stdin.fileno(), GLib.IO_IN | GLib.IO_HUP, order)
say("ready")
loop.run()
