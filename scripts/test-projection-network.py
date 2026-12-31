"""Only the private Wi-Fi Direct objects used by the projection exercise."""
import os
import time
from pathlib import Path
from gi.repository import Gio, GLib

root = Path(os.environ["AMELIE_PROJECTION_TEST"])
address = os.environ["DBUS_SESSION_BUS_ADDRESS"]
assert str(root).startswith("/tmp/amelie-projection.")
assert str(root) == os.environ["HOME"] == os.environ["XDG_RUNTIME_DIR"]
assert address.startswith(f"unix:path={root}/bus") and address == os.environ["DBUS_SYSTEM_BUS_ADDRESS"]
bus = Gio.bus_get_sync(Gio.BusType.SESSION)
variant = GLib.Variant
NM = "org.freedesktop.NetworkManager"
BASE = "/org/freedesktop/NetworkManager"
RADIO = BASE + "/Devices/3"
ACTIVE = BASE + "/ActiveConnection/3"
IP = BASE + "/IP4Config/3"
PEERS = [BASE + f"/WifiP2PPeer/{i}" for i in range(5)]
P2P = NM + ".Device.WifiP2P"
state = {"finder": False, "owner": None, "searches": 0}


def event(name):
	with (root / "events").open("a") as out:
		print(name, file=out, flush=True)


def objects():
	on = bool(state["owner"])
	found = state["finder"]
	nodes = {
		BASE: {NM: {"WirelessEnabled": variant("b", True), "WirelessHardwareEnabled": variant("b", True)}},
		RADIO: {
			NM + ".Device": {
				"HwAddress": variant("s", ""), "Interface": variant("s", "p2p-dev-demo"),
				"IpInterface": variant("s", "lo"), "State": variant("u", 100 if on else 30),
				"ActiveConnection": variant("o", ACTIVE if on else "/"), "Ip4Config": variant("o", IP),
			},
			P2P: {"Peers": variant("ao", PEERS if found else []), "HwAddress": variant("s", "")},
		},
	}
	if found:
		for i, peer in enumerate(PEERS):
			# One available sink, one busy sink, one source, a PIN-only device and one malformed IE.
			info = [17, 1, 16, 17, 17][i]
			ies = [0, 0, 6, 0, info, 28, 68, 0, 200] if i != 4 else [0, 0, 6]
			nodes[peer] = {NM + ".WifiP2PPeer": dict(
				HwAddress=variant("s", f"02:99:00:00:00:0{i}"),
				Name=variant("s", ["Obývačka", "Projektor", "Počítač", "TV s PIN", "Chybné"][i]),
				WfdIEs=variant("ay", ies), Flags=variant("u", 8 if i == 3 else 4))}
		if (root / "change-after-choice").exists() and (root / "chosen").exists():
			event("changed")
			del nodes[PEERS[0]]
		elif (root / "vanished").exists():
			del nodes[PEERS[0]]
	if on:
		nodes[ACTIVE] = {NM + ".Connection.Active": dict(
			Type=variant("s", "wifi-p2p"), SpecificObject=variant("o", PEERS[0]), State=variant("u", 2))}
		nodes[IP] = {NM + ".IP4Config": dict(Gateway=variant("s", "127.0.0.2"),
			AddressData=variant("aa{sv}", [dict(address=variant("s", "127.0.0.1"), prefix=variant("u", 8))]))}
	return nodes


def reveal():
	state["finder"] = True
	event("found")
	return GLib.SOURCE_REMOVE


def method(_bus, sender, path, iface, name, args, call):
	if name == "GetManagedObjects":
		if state["searches"] == 1 and time.monotonic() >= state["deadline"] and not state["finished"]:
			state["finished"] = True
			event("final-read")
		call.return_value(variant("(a{oa{sa{sv}}})", (objects(),)))
		return
	if name == "StartFind":
		assert args.unpack() == ({"timeout": 20},)
		state["searches"] += 1
		assert state["searches"] <= 2
		if state["searches"] == 1:
			# A fast acknowledgement and no results for the whole interval.
			state["deadline"] = time.monotonic() + 20
			state["finished"] = False
			event("find")
		else:
			event("again")
			GLib.timeout_add(2100, reveal)
	elif name == "AddAndActivateConnection2":
		settings, adapter, peer, options = args.unpack()
		assert state["owner"] is None and state["finder"]
		assert adapter == RADIO and peer == PEERS[0]
		assert options == {"persist": "volatile", "bind-activation": "dbus-client"}
		assert settings["connection"]["permissions"][0].startswith("user:")
		assert not settings["connection"]["autoconnect"]
		assert settings["ipv4"]["never-default"] and settings["ipv6"]["never-default"]
		assert settings["wifi-p2p"]["peer"] == "02:99:00:00:00:00"
		assert settings["wifi-p2p"]["wps-method"] == 4
		assert list(settings["wifi-p2p"]["wfd-ies"])[5:7] == [28, 68]
		assert not (root / "vanished").exists()
		if (root / "denied").exists():
			event("denied")
			call.return_dbus_error("org.freedesktop.DBus.Error.AccessDenied", "Test refusal")
			return
		state["owner"] = sender
		event("pair")
		if (root / "pending").exists():
			state["pending"] = call
			return
		call.return_value(variant("(ooa{sv})", (BASE + "/Settings/3", ACTIVE, {})))
		return
	elif name == "DeactivateConnection":
		assert args.unpack() == (ACTIVE,) and sender == state["owner"]
		state["owner"] = None
		event("end")
	else:
		raise AssertionError(name)
	call.return_value(None)


def gone(_bus, _name, _path, _iface, _signal, args):
	name, _old, new = args.unpack()
	if name == state["owner"] and not new:
		if pending := state.pop("pending", None):
			pending.return_dbus_error("org.freedesktop.DBus.Error.Canceled", "Test cancellation")
		state["owner"] = None
		event("end")


def register(path, interface, xml):
	node = Gio.DBusNodeInfo.new_for_xml(f'<node><interface name="{interface}">{xml}</interface></node>')
	bus.register_object(path, node.interfaces[0], method, None, None)


register("/org/freedesktop", "org.freedesktop.DBus.ObjectManager",
	'<method name="GetManagedObjects"><arg type="a{oa{sa{sv}}}" direction="out"/></method>')
register(RADIO, P2P, '<method name="StartFind"><arg type="a{sv}"/></method>')
register(BASE, NM, """
	<method name="AddAndActivateConnection2">
		<arg type="a{sa{sv}}"/><arg type="o"/><arg type="o"/><arg type="a{sv}"/>
		<arg type="o" direction="out"/><arg type="o" direction="out"/><arg type="a{sv}" direction="out"/>
	</method><method name="DeactivateConnection"><arg type="o"/></method>""")
bus.signal_subscribe("org.freedesktop.DBus", "org.freedesktop.DBus", "NameOwnerChanged",
	"/org/freedesktop/DBus", None, 0, gone)
result = bus.call_sync("org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus",
	"RequestName", variant("(su)", (NM, 4)), GLib.VariantType.new("(u)"), 0, 3000, None)
assert result.unpack() == (1,)
(root / "events").touch()
(root / "ready").touch()
GLib.MainLoop().run()
