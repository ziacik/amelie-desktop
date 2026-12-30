"""Native GTK test app using the public ScreenCast interface and restricted fd."""
import json
import os
import pathlib
import subprocess
import sys
import time

import gi
gi.require_version("Gtk", "3.0")
from gi.repository import Gio, GLib, Gtk

app = Gtk.Window()
app.set_decorated(False)
app.set_default_size(360, 300)
style = Gtk.CssProvider()
style.load_from_data(b"window { background: #00cc44; }")
app.get_style_context().add_provider(style, Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION)
app.show_all()

mode = sys.argv[1]
folder = pathlib.Path(os.environ["AMELIE_CAST_TEST"])
assert str(folder) == os.environ["XDG_RUNTIME_DIR"]
bus = Gio.bus_get_sync(Gio.BusType.SESSION)
service = "org.freedesktop.portal.Desktop"
desktop = "/org/freedesktop/portal/desktop"
cast = "org.freedesktop.portal.ScreenCast"
responses = {}
closed = set()
variant = GLib.Variant
flags = Gio.DBusCallFlags.NONE


def pump(predicate):
    end = time.monotonic() + 15
    ctx = GLib.MainContext.default()
    while not predicate():
        ctx.iteration(False)
        time.sleep(0.002)
        assert time.monotonic() < end, (mode, responses, closed)


def response(_bus, _name, path, _iface, _signal, args):
    responses[path] = args.unpack()


def close(_bus, _name, path, *_args):
    closed.add(path)


bus.signal_subscribe(None, "org.freedesktop.portal.Request", "Response", None,
                     None, Gio.DBusSignalFlags.NONE, response)
bus.signal_subscribe(None, "org.freedesktop.portal.Session", "Closed", None,
                     None, Gio.DBusSignalFlags.NONE, close)


def request(method, signature, args):
    path, = bus.call_sync(service, desktop, cast, method, variant(signature, args),
                          None, flags, 15000).unpack()
    if mode == "cancel" and method == "Start":
        pump(lambda: (folder / "cancel.ready").exists())
        bus.call_sync(service, path, "org.freedesktop.portal.Request", "Close",
                      None, None, flags, 5000)
        pump(lambda: (folder / "cancel.done").exists())
        assert path not in responses
        print("Cancelled the pending request without a grant", flush=True)
        sys.exit(0)
    pump(lambda: path in responses)
    code, values = responses.pop(path)
    if mode == "decline" and method == "Start":
        assert code != 0 and not values, (code, values)
        print("Declined without a stream", flush=True)
        sys.exit(0)
    assert code == 0, (method, code, values)
    return values


# Direct calls to the private implementation must not create sessions.
for i in range(250):
    if bus.call_sync("org.freedesktop.DBus", "/org/freedesktop/DBus",
                     "org.freedesktop.DBus", "NameHasOwner",
                     variant("(s)", ("org.freedesktop.impl.portal.desktop.amelie",)),
                     None, flags, 1000).unpack()[0]:
        break
    time.sleep(.02)
direct = bus.call_sync("org.freedesktop.impl.portal.desktop.amelie", desktop,
                       "org.freedesktop.impl.portal.ScreenCast", "CreateSession",
                       variant("(oosa{sv})", (desktop + "/request/bad", desktop + "/session/bad", "", {})),
                       None, flags, 3000).unpack()
assert direct[0] != 0
session = request("CreateSession", "(a{sv})", ({
    "session_handle_token": variant("s", "amelie_" + mode),
},))["session_handle"]
request("SelectSources", "(oa{sv})", (session, {
    "types": variant("u", 1), "multiple": variant("b", False),
    "cursor_mode": variant("u", 1),
}))
streams = request("Start", "(osa{sv})", (session, "", {}))["streams"]
node, properties = streams[0]
assert len(streams) == 1 and properties["size"] == (640, 480), streams
assert properties["position"] == (640, 0), streams
assert properties["source_type"] == 1
print(mode, "approved", streams, flush=True)


def sources():
    # Inspect the private test server independently of the restricted viewer.
    graph = json.loads(subprocess.check_output(["pw-dump"], timeout=3))
    return [obj["id"] for obj in graph if obj["type"] == "PipeWire:Interface:Node"
            and obj["info"]["props"].get("node.name") == "amelie.screen"]


assert sources() == [node]
reply, fds = bus.call_with_unix_fd_list_sync(
    service, desktop, cast, "OpenPipeWireRemote", variant("(oa{sv})", (session, {})),
    None, flags, 5000, None)
fd = fds.get(reply.unpack()[0])
frames = folder / (mode + ".rgba")
reader = subprocess.Popen([
    "gst-launch-1.0", "-q", "pipewiresrc", f"fd={fd}", f"path={node}",
    "!", "video/x-raw,format=RGBA", "!", "filesink", "buffer-mode=unbuffered",
    "location=" + str(frames),
], pass_fds=(fd,), stderr=subprocess.PIPE)
os.close(fd)
size = 640 * 480 * 4
try:
    pump(lambda: reader.poll() is not None or (frames.exists() and frames.stat().st_size >= size))
    assert reader.poll() is None, reader.stderr.read().decode()
    with frames.open("rb") as source:
        first = source.read(size)
        assert first == bytes([16, 35, 42, 255]) * (640 * 480), first[:16]
        (folder / (mode + ".move")).touch()

        def moved():
            if frames.stat().st_size < source.tell() + size:
                return False
            frame = source.read(size)
            return frame.count(bytes([0, 204, 68, 255])) > 40000

        pump(moved)
    print(mode, "saw only the selected display, then the moving native client", flush=True)
    (folder / (mode + ".seen")).touch()
    if mode == "close":
        bus.call_sync(service, session, "org.freedesktop.portal.Session", "Close",
                      None, None, flags, 5000)
    elif mode == "exit":
        # Lose the client connection while the viewer remains attached.
        bus.set_exit_on_close(False)
        bus.close_sync(None)
    else:
        pump(lambda: session in closed)
    # Some pipewiresrc versions wait for a new producer after removal.
    # Check revocation at the producer and the viewer before cleanup.
    pump(lambda: not sources())
    time.sleep(.2)  # Drain buffers queued before revocation.
    final_size = frames.stat().st_size
    time.sleep(.5)
    assert frames.stat().st_size == final_size, mode
    print(mode, "source removed and frame delivery stopped", flush=True)
finally:
    if reader.poll() is None:
        reader.terminate()
    try:
        reader.wait(timeout=5)
    except subprocess.TimeoutExpired:
        reader.kill()
        reader.wait()
