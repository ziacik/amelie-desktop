"""GTK title bar and corner on the native drag test socket."""
import gi

gi.require_version("Gtk", "3.0")
from gi.repository import Gtk

window = Gtk.Window()
window.set_titlebar(Gtk.HeaderBar())
window.set_default_size(360, 240)
window.show_all()
Gtk.main()
