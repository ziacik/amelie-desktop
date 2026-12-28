"""Exercise a native GTK file chooser with F1 and check keyboard focus after Escape."""
import sys
from pathlib import Path

import gi

gi.require_version("Gtk", "3.0")
gi.require_version("Gdk", "3.0")
from gi.repository import Gdk, Gtk


def key_press(window, event):
	if event.keyval == Gdk.KEY_F1:
		dialog = Gtk.FileChooserDialog(
			title="Otvoriť", transient_for=window, action=Gtk.FileChooserAction.OPEN
		)
		dialog.add_button("Zrušiť", Gtk.ResponseType.CANCEL)
		dialog.set_current_folder(str(Path.cwd()))
		dialog.run()
		dialog.destroy()


def text_changed(entry):
	if entry.get_text() == "a":
		Path("typed").touch()


window = Gtk.Window(title="Dialóg · F1 otvoriť")
window.connect("destroy", Gtk.main_quit)
entry = Gtk.Entry(placeholder_text="Po zatvorení dialógu sem píšte")
if "--test" in sys.argv:
	entry.connect("changed", text_changed)
window.add(entry)
window.connect("key-press-event", key_press)
window.set_default_size(360, 240)
window.show_all()
Gtk.main()
