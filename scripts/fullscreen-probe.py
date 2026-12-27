"""A native GTK client for the nested fullscreen and input test."""
from pathlib import Path

import gi

gi.require_version("Gtk", "3.0")
gi.require_version("Gdk", "3.0")
from gi.repository import Gdk, Gtk


def key_press(window, event):
	if event.keyval == Gdk.KEY_F11:
		window.fullscreen()
	elif event.keyval == Gdk.KEY_F2:
		window.fullscreen_on_monitor(window.get_screen(), 1)
	elif event.keyval == Gdk.KEY_Escape:
		window.unfullscreen()
	elif event.keyval == Gdk.KEY_a:
		Path("typed").touch()


def click(window, event):
	if event.button == 1:
		Path("clicked").touch()


window = Gtk.Window()
window.set_decorated(False)
window.add_events(Gdk.EventMask.BUTTON_PRESS_MASK)
window.connect("button-press-event", click)
window.connect("key-press-event", key_press)
window.set_default_size(360, 240)
window.fullscreen()
window.show_all()
Gtk.main()
