"""Two senders and a real typing target on a private session bus and display."""
import os
from pathlib import Path
import time

import gi
gi.require_version("Gtk", "3.0")
gi.require_version("Gdk", "3.0")
gi.require_version("Notify", "0.7")
from gi.repository import Gdk, Gio, GLib, Gtk, Notify

root = Path(os.environ["AMELIE_NOTIFICATION_TEST"])
address = os.environ["DBUS_SESSION_BUS_ADDRESS"]
assert str(root).startswith("/tmp/amelie-notifications.") and root == Path.home()
assert address.startswith(f"unix:path={root}/bus") and ";" not in address
assert os.environ["WAYLAND_DISPLAY"] == "amelie-notifications"
name = "org.freedesktop.Notifications"
path = "/org/freedesktop/Notifications"


def mark(state):
	(root / state).touch()


def wait(condition):
	end = time.monotonic() + 8
	context = GLib.MainContext.default()
	while time.monotonic() < end:
		while context.pending():
			context.iteration(False)
		if condition():
			return
		time.sleep(.005)
	raise AssertionError((sorted(p.name for p in root.iterdir()), replies, foreign))


def step(state):
	wait(lambda: (root / state).exists())
	assert not foreign and not (root / "click-through").exists(), (foreign, state)


def connect(events):
	flags = Gio.DBusConnectionFlags.AUTHENTICATION_CLIENT | Gio.DBusConnectionFlags.MESSAGE_BUS_CONNECTION
	bus = Gio.DBusConnection.new_for_address_sync(address, flags, None, None)
	bus.signal_subscribe(None, name, None, path, None, Gio.DBusSignalFlags.NONE,
		lambda _bus, _sender, _path, _iface, member, args: events.append((member, *args.unpack())))
	return bus


def call(bus, method, args=None):
	return bus.call_sync(name, path, name, method, args, None, Gio.DBusCallFlags.NO_AUTO_START, 3000, None).unpack()


def notify(summary, actions=(), replace=0, expire=0, resident=False, bus=None):
	hints = {"category": GLib.Variant("s", "appointment.reminder"), "resident": GLib.Variant("b", resident)}
	args = ("Kalendár", replace, "ignored", summary, "O 15 minút · Hlavný vchod", actions, hints, expire)
	return call(bus or first, "Notify", GLib.Variant("(susssasa{sv}i)", args))[0]


def close(bus, identifier):
	call(bus, "CloseNotification", GLib.Variant("(u)", (identifier,)))


def denied(kind, run):
	try:
		run()
	except GLib.Error as e:
		assert Gio.DBusError.get_remote_error(e) == "org.freedesktop.DBus.Error." + kind, e
		return
	raise AssertionError("an invalid request was accepted")


def expect(*signals):
	wait(lambda: len(replies) >= len(signals))
	assert replies == list(signals), replies
	assert not foreign, foreign
	replies.clear()


window = Gtk.Window(title="Poznámky")
window.set_decorated(False)
window.maximize()
def backdrop(css):
	style = Gtk.CssProvider()
	style.load_from_data(("window { background: " + css + "; }").encode())
	window.get_style_context().add_provider(style, Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION)


backdrop("#090d12")
area = Gtk.EventBox()
area.add_events(Gdk.EventMask.BUTTON_PRESS_MASK)
area.connect("button-press-event", lambda *_: mark("click-through"))
entry = Gtk.Entry(placeholder_text="Pokračujte v písaní")
entry.set_valign(Gtk.Align.CENTER)
entry.set_halign(Gtk.Align.CENTER)
entry.connect("changed", lambda field: mark("typed-" + field.get_text()))
area.add(entry)
window.add(area)
window.show_all()
entry.grab_focus()
replies, foreign = [], []
first, other = connect(replies), connect(foreign)
assert first.get_unique_name() != other.get_unique_name()
step("typed-a")
assert call(first, "GetServerInformation")[0] == "Amélie"
assert sorted(call(first, "GetCapabilities")[0]) == ["actions", "body"]
denied("InvalidArgs", lambda: notify("Zlý tvar", ["solo"]))
denied("InvalidArgs", lambda: notify("Zlý čas", expire=-2))
old = notify("Stretnutie pred galériou", ["default", ""])
assert old != 0
denied("AccessDenied", lambda: notify("Cudzia zmena", replace=old, bus=other))
denied("AccessDenied", lambda: close(other, old))
mark("first")
step("bright")
backdrop("#fafafa")
step("busy")
backdrop("repeating-linear-gradient(45deg, #650920 0px, #f8ad56 68px, #650920 116px)")
step("dark")
backdrop("#090d12")
step("replace")
assert notify("Stretnutie v parku", ["unexpected", "Iná akcia"], replace=old) == old
mark("second")
step("typed-ab")
step("dismissed")
expect(("NotificationClosed", old, 2))
denied("InvalidArgs", lambda: close(first, old))

one = notify("Termín potvrdený", ["default", "Otvoriť"])
expect(("ActionInvoked", one, "default"), ("NotificationClosed", one, 2))
key = "example://only-an-opaque-key"
two = notify("Stretnutie s tímom", [key, "Prijať", "default", ""], resident=True)
expect(("ActionInvoked", two, key))
mark("resident")
step("snoozed")
assert notify("Nový termín", replace=two) == two
mark("updated-snooze")
step("close-snooze")
close(first, two)
expect(("NotificationClosed", two, 3))

empty = notify("Bez akcie")
step("no-action")
assert not replies
mark("no-action-checked")
expect(("NotificationClosed", empty, 2))
step("hover-test")
reading = notify("Čítam oznámenie", ["default", "Otvoriť"], expire=950)
step("reading")
assert not replies
mark("still-visible")
expect(("NotificationClosed", reading, 1))
withdraw = notify("Na odvolanie", expire=950)
step("withdraw")
close(first, withdraw)
expect(("NotificationClosed", withdraw, 3))
step("untouched")
short = notify("Len na chvíľu", expire=650)
expect(("NotificationClosed", short, 1))
mark("expired")
before = notify("Súkromný text", ["default", ""])
step("locked")
close(first, before)
expect(("NotificationClosed", before, 3))
secret = notify("Skrytá pripomienka", ["default", ""], expire=450)
mark("private")
step("still-locked")
assert not replies
mark("unlock")
expect(("NotificationClosed", secret, 1))
step("typed-abc")
# A normal GTK application using libnotify owns a third D-Bus connection.
assert Notify.init("Kalendár")
assert "actions" in Notify.get_server_caps()
message = Notify.Notification.new("Skúška oznámenia", "O 15 minút · Hlavný vchod")
message.set_category("appointment.reminder")
invoked = []
message.add_action("default", "Otvoriť", lambda _message, key, *_: invoked.append(key), None)
assert message.show()
wait(lambda: invoked)
assert invoked == ["default"] and not foreign and not replies
Notify.uninit()
mark("done")
