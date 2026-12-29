"""Native GTK test window on the compositor test's private Wayland socket."""
from pathlib import Path
import sys

import gi

gi.require_version("Gtk", "3.0")
gi.require_version("Gdk", "3.0")
from gi.repository import Gdk, Gtk

name = sys.argv[1]
clipboard = Gtk.Clipboard.get(Gdk.SELECTION_CLIPBOARD)


def key_press(window, event):
	if event.keyval == Gdk.KEY_F1:
		clipboard.set_text("Žltý kôň " + name, -1)
	elif event.keyval == Gdk.KEY_F2:
		text = clipboard.wait_for_text()
		expected = "second" if name == "first" else "first"
		if text == "Žltý kôň " + expected:
			Path(name + ".pasted").touch()
		else:
			Path("unexpected").touch()
	elif event.keyval == Gdk.KEY_F3:
		clipboard.clear()
	elif event.keyval == Gdk.KEY_F5:
		data = clipboard.wait_for_contents(Gdk.Atom.intern("image/png", False))
		if data and data.get_length() > 0:
			Path("image.tmp").write_bytes(data.get_data())
			Path("image.tmp").rename("paste.png")
		else:
			Path("unexpected").touch()
	elif event.keyval == Gdk.KEY_F4:
		if not clipboard.wait_is_text_available():
			Path(name + ".empty").touch()
		else:
			Path("unexpected").touch()


window = Gtk.Window()
window.connect("key-press-event", key_press)
window.set_default_size(360, 240)
if name == "capture":
	window.set_decorated(False)
	style = Gtk.CssProvider()
	style.load_from_data(b"window { background-image: linear-gradient(to bottom, #1980a6 50%, #d94d26 50%); }")
	window.get_style_context().add_provider(style, Gtk.STYLE_PROVIDER_PRIORITY_APPLICATION)
if name in ("first", "capture"):
	window.maximize()
window.show_all()
Gtk.main()
