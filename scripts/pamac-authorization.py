"""Invoke only the installed Pamac client library's authorization check."""
import gi
import os
import sys
from gi.repository import GLib

assert os.environ["DBUS_SESSION_BUS_ADDRESS"] == os.environ["DBUS_SYSTEM_BUS_ADDRESS"]
assert os.environ["AMELIE_POLKIT_TEST"] == os.environ["HOME"] == os.environ["XDG_RUNTIME_DIR"]
gi.require_version("Pamac", "12")
from gi.repository import Pamac

result = []
loop = GLib.MainLoop()
database = Pamac.Database.new(Pamac.Config.new("/etc/pamac.conf"))
transaction = Pamac.Transaction.new(database)


def received(source, reply, *_):
    result.append(source.get_authorization_finish(reply))
    loop.quit()


transaction.get_authorization_async(received, None)
GLib.timeout_add_seconds(7, loop.quit)
loop.run()
sys.exit(0 if result == [False] else 1)
