"""Private system authority for the real polkit listener registration."""
import os
import pathlib
import struct
import subprocess
import sys
import time

from gi.repository import Gio, GLib

assert os.environ["DBUS_SYSTEM_BUS_ADDRESS"] == os.environ["DBUS_SESSION_BUS_ADDRESS"]
assert pathlib.Path(sys.argv[1]).parent == pathlib.Path(os.environ["XDG_RUNTIME_DIR"])
bus = Gio.bus_get_sync(Gio.BusType.SESSION)
authority = "org.freedesktop.PolicyKit1"
base = "/org/freedesktop/PolicyKit1/Authority"
iface = authority + ".AuthenticationAgent"
flags = Gio.DBusCallFlags.NONE
node = Gio.DBusNodeInfo.new_for_xml("""
<node>
  <interface name="org.freedesktop.PolicyKit1.Authority">
    <method name="RegisterAuthenticationAgent">
      <arg type="(sa{sv})" direction="in"/><arg type="s" direction="in"/><arg type="s" direction="in"/>
    </method>
    <method name="RegisterAuthenticationAgentWithOptions">
      <arg type="(sa{sv})" direction="in"/><arg type="s" direction="in"/><arg type="s" direction="in"/>
      <arg type="a{sv}" direction="in"/>
    </method>
    <method name="UnregisterAuthenticationAgent">
      <arg type="(sa{sv})" direction="in"/><arg type="s" direction="in"/>
    </method>
  </interface>
</node>""")
agents = {}
finished = {}


def service(_, sender, path, interface, name, args, invocation):
    values = args.unpack()
    assert values[0] == ("unix-session", {"session-id": "isolated"}), values[0]
    if name.startswith("Register"):
        if agents:
            invocation.return_dbus_error(authority + ".Error.Failed", "An agent already exists")
            return
        agents[sender] = values[2]
    else:
        assert agents.pop(sender) == values[1]
    invocation.return_value(None)


def pump(predicate):
    end = time.monotonic() + 8
    while not predicate():
        GLib.MainContext.default().iteration(False)
        time.sleep(.002)
        assert time.monotonic() < end, (agents, finished)


def challenge(cookie, ids=(1001, 1002), action="org.test.action"):
    identities = [("unix-user", {"uid": GLib.Variant("u", i)}) for i in ids]
    if not ids:
        identities = [("unix-group", {"gid": GLib.Variant("u", 42115)})]
    sender, path = next(iter(agents.items()))

    def result(conn, reply):
        try:
            conn.call_finish(reply)
            finished[cookie] = "ok"
        except GLib.Error as error:
            finished[cookie] = Gio.DBusError.get_remote_error(error) or "local-error"

    bus.call(sender, path, iface, "BeginAuthentication",
             GLib.Variant("(sssa{ss}sa(sa{sv}))", (action, "Test\nchange", "",
                                                     {}, cookie, identities)),
             None, flags, 10000, None, result)


def cancel(cookie):
    sender, path = next(iter(agents.items()))
    bus.call_sync(sender, path, iface, "CancelAuthentication",
                  GLib.Variant("(s)", (cookie,)), None, flags, 3000)


def launch():
    return subprocess.Popen([sys.argv[1]], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                            stderr=subprocess.PIPE, bufsize=0)


def verify(child):
    os.set_blocking(child.stdout.fileno(), False)
    buf = bytearray()

    def screen(stage, uid=1001):
        def available():
            buf.extend(child.stdout.read(4096) or b"")
            if child.poll() is not None and not buf:
                raise RuntimeError(child.stderr.read().decode())
            return b"\n" in buf

        pump(available)
        fields = bytes(buf[:buf.index(10)]).decode().split("\t")
        del buf[:buf.index(10) + 1]
        assert len(fields) == 8 and fields[2] == stage and fields[3] == '2', fields
        assert fields[4].endswith(f"(UID {uid})"), fields
        assert fields[5:7] == ["org.test.action", "Test change"]
        return int(fields[0]), int(fields[1])

    def send(token, key):
        child.stdin.write(struct.pack("=III", *token, key))

    def enter(token, value):
        for char in value:
            send(token, ord(char))
        send(token, 13)

    pump(lambda: bool(agents) or child.poll() is not None)
    if child.poll() is not None:
        raise RuntimeError(child.stderr.read().decode())
    other = launch()
    pump(lambda: other.poll() is not None)
    assert other.returncode != 0 and len(agents) == 1
    challenge("no-user", ())
    pump(lambda: "no-user" in finished)
    challenge("dismiss")
    old = screen("R")
    send(old, 27)
    screen("X")
    pump(lambda: "dismiss" in finished)
    challenge("attempt")
    review = screen("R")
    send(old, 13)  # A previous request cannot confirm the new one.
    send(review, 2)
    choose = screen("R", 1002)
    send(review, 13)
    send(choose, 13)
    screen("B", 1002)
    prompt = screen("P", 1002)
    challenge("parallel")
    pump(lambda: "parallel" in finished)
    enter(prompt, "wrong")
    screen("B", 1002)
    retry = screen("F", 1002)
    send(retry, 13)
    screen("B", 1002)
    again = screen("P", 1002)
    send(prompt, 13)
    enter(again, "bráň\bna")
    screen("B", 1002)
    screen("D", 1002)
    pump(lambda: "attempt" in finished)
    challenge("revoked")
    send(screen("R"), 13)
    screen("B")
    typing = screen("P")
    send(typing, ord("a"))
    cancel("revoked")
    screen("X")
    pump(lambda: "revoked" in finished)
    challenge("exhausted")
    for i in range(3):
        send(screen("F" if i else "R"), 13)
        screen("B")
        enter(screen("P"), "wrong")
        screen("B")
    screen("X")
    pump(lambda: "exhausted" in finished)
    assert finished["attempt"] == "ok", finished
    for key in ("no-user", "revoked", "dismiss", "parallel", "exhausted"):
        assert finished[key].endswith(".Cancelled"), finished
    challenge("logout")
    send(screen("R"), 13)
    screen("B")
    send(screen("P"), ord("a"))
    child.stdin.close()
    screen("X")
    pump(lambda: child.poll() is not None)
    assert child.returncode == 0 and not agents
    errors = child.stderr.read().decode()
    assert not errors, errors
    print("Private polkit registration, identity, rejection, retry, cancellation and logout passed")


daemon = "org.manjaro.pamac.daemon"
pamac_node = Gio.DBusNodeInfo.new_for_xml("""
<node>
  <interface name="org.manjaro.pamac.daemon">
    <method name="SetEnvironmentVariables"><arg type="a{ss}" direction="in"/></method>
    <method name="GetSender"><arg type="s" direction="out"/></method>
    <method name="GetAuthorization"><arg type="b" direction="out"/></method>
    <method name="RemoveAuthorization"/>
  </interface>
</node>""")


def pamac_request():
    pending = []

    def handle(_, sender, path, interface, name, args, request):
        if name == "GetSender":
            request.return_value(GLib.Variant("(s)", (sender,)))
        elif name == "GetAuthorization":
            pending.append(request)
            challenge("pamac", (49101,), "org.manjaro.pamac.commit")
        else:
            request.return_value(None)

    bus.register_object("/org/manjaro/pamac/daemon", pamac_node.interfaces[0], handle, None, None)
    bus.call_sync("org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus",
                  "RequestName", GLib.Variant("(su)", (daemon, 4)), None, flags, 3000)
    client = pathlib.Path(__file__).with_name("pamac-authorization.py")
    with subprocess.Popen([sys.executable, client], stdin=subprocess.DEVNULL,
                          stdout=subprocess.DEVNULL) as child:
        pump(lambda: "pamac" in finished or child.poll() is not None)
        assert finished.get("pamac", "").endswith(".Cancelled") and len(pending) == 1
        pending[0].return_value(GLib.Variant("(b)", (False,)))
        pump(lambda: child.poll() is not None)
        assert child.returncode == 0


def graphical():
    # Carry the actual listener's two pipes through to the test compositor.
    root = pathlib.Path(os.environ["AMELIE_POLKIT_TEST"])
    with subprocess.Popen([sys.argv[1]]) as child:
        try:
            pump(lambda: bool(agents))
            if sys.argv[2] == "--graphical" and os.environ.get("AMELIE_TEST_PAMAC"):
                pump((root / "pamac.start").exists)
                pamac_request()
                (root / "pamac.done").touch()
            sequence = ("disconnect",) if sys.argv[2] == "--disconnect" else (
                "submit", "withdraw", "click", "switch", "background", "lock", "locked")
            for name in sequence:
                pump((root / (name + ".start")).exists)
                challenge(name, (49101, 49102), "org.manjaro.pamac.commit")
                if name == "withdraw":
                    pump((root / "withdraw.now").exists)
                    cancel(name)
                if name == "disconnect":
                    pump((root / "disconnect.now").exists)
                    break
                pump(lambda: name in finished)
                if name == "submit":
                    assert finished[name] == "ok"
                else:
                    assert finished[name].endswith(".Cancelled")
                (root / (name + ".done")).touch()
        finally:
            child.kill()
    (root / (sys.argv[2] + ".done")).touch()


bus.register_object(base, node.interfaces[0], service, None, None)
bus.call_sync("org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus",
              "RequestName", GLib.Variant("(su)", (authority, 4)), None, flags, 3000)
if len(sys.argv) > 2:
    graphical()
else:
    with launch() as child:
        try:
            verify(child)
        finally:
            if child.poll() is None:
                child.kill()
