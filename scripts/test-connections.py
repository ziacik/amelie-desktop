"""Synthetic services on the dedicated private bus from test-connections.sh."""
import os
from pathlib import Path
from gi.repository import Gio, GLib

root = Path(os.environ["AMELIE_CONNECTIONS_TEST"])
address = os.environ["DBUS_SESSION_BUS_ADDRESS"]
assert str(root) == os.environ["HOME"] == os.environ["XDG_RUNTIME_DIR"]
assert address.startswith(f"unix:path={root}/bus") and address == os.environ["DBUS_SYSTEM_BUS_ADDRESS"]
bus = Gio.bus_get_sync(Gio.BusType.SESSION)
variant = GLib.Variant


def own(name):
	reply = bus.call_sync("org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus",
		"RequestName", variant("(su)", (name, 4)), GLib.VariantType.new("(u)"), 0, 3000, None)
	assert reply.unpack() == (1,)


def register(path, interface, xml, method, setter=None):
	node = Gio.DBusNodeInfo.new_for_xml(f'<node><interface name="{interface}">{xml}</interface></node>')
	bus.register_object(path, node.interfaces[0], method, None, setter)


def report(event):
	with (root / "events").open("a") as log:
		print(event, file=log, flush=True)


def deny(call):
	call.return_dbus_error("org.freedesktop.DBus.Error.AccessDenied", "Test refusal")


def manager(path, objects):
	def read(_, sender, target, interface, member, parameters, call):
		if (root / "denied").exists():
			deny(call)
		else:
			call.return_value(variant("(a{oa{sa{sv}}})", (objects(),)))

	register(path, "org.freedesktop.DBus.ObjectManager",
		'<method name="GetManagedObjects"><arg type="a{oa{sa{sv}}}" direction="out"/></method>', read)


NM = "org.freedesktop.NetworkManager"
BASE = "/org/freedesktop/NetworkManager"
DEVICE = BASE + "/Devices/1"
ACTIVE = BASE + "/ActiveConnection/1"
SAVED = BASE + "/Settings/1"
AP = BASE + "/AccessPoint/"
WIFI = "802-11-wireless"
SECURITY = WIFI + "-security"


class Network:
	def __init__(self):
		self.powered = True
		self.connected = AP + "1"
		self.names = ["Doma", "Ateliér", "Knižnica", "Univerzita", "Doma", "CV\u202e.txt"]
		manager("/org/freedesktop", self.objects)
		register(BASE, NM, """
			<property name="WirelessEnabled" type="b" access="readwrite"/>
			<method name="ActivateConnection">
				<arg type="o"/><arg type="o"/><arg type="o"/><arg type="o" direction="out"/>
			</method>
			<method name="AddAndActivateConnection2">
				<arg type="a{sa{sv}}"/><arg type="o"/><arg type="o"/><arg type="a{sv}"/>
				<arg type="o" direction="out"/><arg type="o" direction="out"/>
				<arg type="a{sv}" direction="out"/>
			</method>""", self.method, self.set)
		register(DEVICE, NM + ".Device", '<method name="Disconnect"/>', self.method)
		register(DEVICE, NM + ".Device.Wireless",
			'<method name="RequestScan"><arg type="a{sv}"/></method>', self.method)
		register(SAVED, NM + ".Settings.Connection",
			'<method name="GetSettings"><arg type="a{sa{sv}}" direction="out"/></method>', self.method)

	def objects(self):
		nodes = {BASE: {NM: dict(
			State=variant("u", 70 if self.connected else 20),
			Connectivity=variant("u", 4 if self.connected else 1),
			WirelessEnabled=variant("b", self.powered),
			WirelessHardwareEnabled=variant("b", True)
		)}}
		points = []
		for i, name in enumerate(self.names, 1):
			point = AP + str(i)
			if i == 2 and (root / "changed").exists():
				continue
			flags = 0 if i == 3 else 0x200 if i == 4 else 0x100
			nodes[point] = {NM + ".AccessPoint": dict(
				Ssid=variant("ay", name.encode()), Flags=variant("u", int(bool(flags))),
				WpaFlags=variant("u", 0), RsnFlags=variant("u", flags),
				HwAddress=variant("s", f"02:00:00:00:00:{i:02}"), Strength=variant("y", [90, 81, 56, 33, 75, 12][i-1])
			)}
			points.append(point)
		nodes[DEVICE] = {
			NM + ".Device": dict(State=variant("u", 100 if self.connected else 30),
				Interface=variant("s", "wlan0"), AvailableConnections=variant("ao", [SAVED]),
				ActiveConnection=variant("o", ACTIVE if self.connected else "/")),
			NM + ".Device.Wireless": dict(AccessPoints=variant("ao", points),
				ActiveAccessPoint=variant("o", self.connected or "/"))
		}
		if self.connected:
			state = 4 if (root / "auth-failed").exists() else 2
			nodes[ACTIVE] = {NM + ".Connection.Active": dict(State=variant("u", state))}
		return nodes

	def set(self, _, sender, path, interface, prop, value):
		assert interface == NM and prop == "WirelessEnabled"
		self.powered = value.unpack()
		if not self.powered:
			self.connected = None
		report("wifi-power")
		return True

	def method(self, _, sender, path, interface, method, params, call):
		if method == "GetSettings":
			call.return_value(variant("(a{sa{sv}})", ({
				"connection": {"type": variant("s", WIFI), "uuid": variant("s", "saved")},
				WIFI: {"ssid": variant("ay", b"Doma")},
				SECURITY: {"key-mgmt": variant("s", "wpa-psk")}},)))
			return
		if (root / "refuse").exists():
			deny(call)
			return
		if method == "Disconnect":
			assert self.connected
			self.connected = None
		elif method == "ActivateConnection":
			assert params.unpack() == (SAVED, DEVICE, AP + "1")
			self.connected = AP + "1"
			report("reconnect")
			call.return_value(variant("(o)", (ACTIVE,)))
			return
		elif method == "AddAndActivateConnection2":
			settings, device, point, options = params.unpack()
			assert device == DEVICE and point in (AP + "2", AP + "3")
			assert options == {"persist": "volatile"}
			assert settings["connection"]["autoconnect"] is False
			assert settings["connection"]["permissions"][0].startswith("user:")
			assert bytes(settings[WIFI]["ssid"]).decode() == self.names[int(point[-1])-1]
			if point == AP + "2":
				assert settings[SECURITY]["key-mgmt"] == "wpa-psk"
				assert settings[SECURITY]["psk"] == "abcdefgh"
				report("join-protected")
			else:
				assert SECURITY not in settings
				report("join-open")
			self.connected = point
			call.return_value(variant("(ooa{sv})", (BASE + "/Settings/2", ACTIVE, {})))
			return
		else:
			assert method == "RequestScan"
		report(method)
		call.return_value(None)



BLUE = "org.bluez"
ADAPTER = "/org/bluez/hci0"
DEV = [f"{ADAPTER}/dev_02_01_00_00_00_0{i}" for i in range(4)]
AGENT = "org.bluez.Agent1"


class Bluetooth:
	def __init__(self):
		self.on = True
		self.paired = {0, 1}
		self.connected = {0}
		self.agent = None
		self.discover = None
		self.pairing = None
		manager("/", self.objects)
		register("/org/bluez", BLUE + ".AgentManager1", """
			<method name="RegisterAgent"><arg type="o"/><arg type="s"/></method>
			<method name="UnregisterAgent"><arg type="o"/></method>""", self.manage)
		register(ADAPTER, BLUE + ".Adapter1", """
			<property name="Powered" type="b" access="readwrite"/>
			<method name="StartDiscovery"/><method name="StopDiscovery"/>""", self.adapter, self.set)
		for path in DEV:
			register(path, BLUE + ".Device1", """
				<method name="Connect"/><method name="Disconnect"/>
				<method name="Pair"/><method name="CancelPairing"/>""", self.device)

	def objects(self):
		if (root / "missing").exists():
			return {}
		nodes = {ADAPTER: {BLUE + ".Adapter1": dict(
			Address=variant("s", "02:00:00:00:00:01"), Powered=variant("b", self.on),
			Discovering=variant("b", bool(self.discover))
		)}}
		for i, path in enumerate(DEV):
			if i == 3 and not self.discover and i not in self.paired:
				continue
			alias = ["Slúchadlá", "Myš", "Klávesnica", "Reproduktor"][i]
			if i == 2 and (root / "renamed").exists():
				alias = "Iné zariadenie"
			nodes[path] = {BLUE + ".Device1": dict(
				Adapter=variant("o", ADAPTER), Address=variant("s", f"02:01:00:00:00:0{i}"),
				Alias=variant("s", alias), Connected=variant("b", i in self.connected),
				Paired=variant("b", i in self.paired), Blocked=variant("b", False)
			)}
		return nodes

	def set(self, _, sender, path, interface, prop, value):
		assert prop == "Powered"
		self.on = value.unpack()
		if not self.on:
			self.connected.clear()
		report("bt-power")
		return True

	def manage(self, _, sender, path, interface, method, params, call):
		if method == "RegisterAgent":
			agent, capability = params.unpack()
			assert capability == "DisplayYesNo" and self.agent is None
			self.agent = (sender, agent)
		else:
			assert (sender, params.unpack()[0]) == self.agent
			self.agent = None
		report(method)
		call.return_value(None)

	def adapter(self, _, sender, path, interface, method, params, call):
		if method == "StartDiscovery":
			assert self.discover is None
			self.discover = sender
		else:
			assert self.discover == sender
			self.discover = None
		report(method)
		call.return_value(None)

	def device(self, _, sender, path, interface, method, params, call):
		if (root / "refuse").exists():
			deny(call)
			return
		i = DEV.index(path)
		if method == "Disconnect":
			self.connected.remove(i)
		elif method == "Connect":
			assert i in self.paired
			self.connected.add(i)
		elif method == "Pair":
			assert self.agent[0] == sender and i not in self.paired and self.pairing is None
			self.pairing = call
			report(method)
			self.ask(sender, path, i, call)
			return
		else:
			assert method == "CancelPairing"
			if self.pairing is not None:
				self.pairing.return_dbus_error(BLUE + ".Error.AuthenticationCanceled", "Cancelled")
				self.pairing = None
		report(method)
		call.return_value(None)

	def ask(self, sender, path, i, call):
		def confirmed(connection, response):
			try:
				connection.call_finish(response)
			except GLib.Error:
				if self.pairing == call:
					self.pairing = None
					report("pair-rejected")
					call.return_dbus_error(BLUE + ".Error.AuthenticationRejected", "Rejected")
			else:
				if self.pairing == call:
					self.pairing = None
					assert not (root / "wrong-device").exists()
					self.paired.add(i)
					report("pair-confirmed")
					call.return_value(None)

		device = DEV[0] if (root / "wrong-device").exists() else path
		bus.call(sender, self.agent[1], AGENT, "RequestConfirmation", variant("(ou)", (device, 4321)),
			GLib.VariantType.new("()"), 0, 15000, None, confirmed)


# A private power service has no route to hardware. Changes can be refused,
# acknowledged without applying, or delayed beyond the Properties.Set reply.
POWER = "org.freedesktop.UPower.PowerProfiles"
LEGACY = "net.hadess.PowerProfiles"


class Power:
	def __init__(self):
		self.active = "balanced"
		for name in (POWER, LEGACY):
			register("/" + name.replace(".", "/"), "org.freedesktop.DBus.Properties", """
				<method name="GetAll"><arg type="s"/><arg type="a{sv}" direction="out"/></method>
				<method name="Set"><arg type="s"/><arg type="s"/><arg type="v"/></method>
			""", self.method)
		self.owned = None
		GLib.timeout_add(25, self.service)

	def service(self):
		target = (root / "power-name").read_text() if (root / "power-name").exists() else ""
		if self.owned != target:
			if self.owned:
				bus.call_sync("org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus",
					"ReleaseName", variant("(s)", (self.owned,)), GLib.VariantType.new("(u)"), 0, 3000, None)
			if target:
				assert target in (POWER, LEGACY)
				own(target)
			self.owned = target
			(root / "power-ready").write_text(target or "absent")
		return True

	def apply(self, target):
		self.active = target
		report("active-" + target)
		return False

	def method(self, _, sender, path, interface, method, params, call):
		args = params.unpack()
		assert args[0] in (POWER, LEGACY) and path == '/' + args[0].replace('.', '/')
		mode = (root / "power-mode").read_text().strip() if (root / "power-mode").exists() else ""
		if method == "GetAll":
			choices = ["power-saver", "balanced"]
			if mode != "short":
				choices.append("performance")
			if mode == "external":
				self.active = "balanced"
			properties = {
				"Profiles": variant("aa{sv}", [{"Profile": variant("s", name)} for name in choices]),
				"ActiveProfile": variant("s", self.active),
				"PerformanceDegraded": variant("s", "high-operating-temperature" if mode == "hot" else ""),
				"PerformanceInhibited": variant("s", "firmware" if mode == "inhibited" else ""),
				"ActiveProfileHolds": variant("aa{sv}", [{"Profile": variant("s", self.active)}] if mode == "held" else []),
			}
			call.return_value(variant("(a{sv})", (properties,)))
			return
		assert method == "Set" and args[1] == "ActiveProfile"
		target = args[2]
		report("requested-" + target)
		if mode == "denied":
			deny(call)
			return
		call.return_value(variant("()", ()))
		if mode != "ignored":
			GLib.timeout_add(260, self.apply, target)


power = Power()
network = Network()
bluetooth = Bluetooth()
own(NM)
own(BLUE)
(root / "ready").touch()
GLib.MainLoop().run()
