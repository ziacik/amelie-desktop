# GIO's command-line launcher has no option to supply a pinned stdin fd.
# Only the fixed, verified sample viewer uses this adapter.
import os
import sys
from gi.repository import GLib

try:
	from gi.repository import GioUnix
except ImportError:
	from gi.repository import Gio as GioUnix

data = sys.argv[1]
key = GLib.KeyFile.new()
key.load_from_data(data, len(data.encode()), GLib.KeyFileFlags.NONE)
app = GioUnix.DesktopAppInfo.new_from_keyfile(key)
# Use a separate source descriptor. With fd 0 and the default spawn
# flags GLib can substitute /dev/null for the viewer's standard input.
document = os.dup(0)
if not app.launch_uris_as_manager_with_fds(
	[], None, GLib.SpawnFlags.SEARCH_PATH, None, None, None, None, document, -1, -1
):
	sys.exit(1)
