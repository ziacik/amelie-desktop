use super::*;
use std::collections::HashMap;
use zbus::zvariant::Value;

const ROOT: &str = "/org/freedesktop";
const NM: &str = "/org/freedesktop/NetworkManager";
const DEVICE: &str = "org.freedesktop.NetworkManager.Device";
const P2P: &str = "org.freedesktop.NetworkManager.Device.WifiP2P";
const PEER: &str = "org.freedesktop.NetworkManager.WifiP2PPeer";
const ACTIVE: &str = "org.freedesktop.NetworkManager.Connection.Active";
const IP4: &str = "org.freedesktop.NetworkManager.IP4Config";
// WFD Device Information. Source, session available, preferred connectivity
// over Wi-Fi Direct, RTSP control port 7236, maximum throughput 200 Mbit/s.
const SOURCE: &[u8] = &[0, 0, 6, 0, 0x10, 0x1c, 0x44, 0, 200];

fn device_info(mut ies: &[u8]) -> Option<u16> {
	while let [id, hi, lo, rest @ ..] = ies {
		let len = usize::from(u16::from_be_bytes([*hi, *lo]));
		let (data, tail) = rest.split_at_checked(len)?;
		if *id == 0 {
			let [a, b, _, _, _, _] = data else {
				return None;
			};
			return Some(u16::from_be_bytes([*a, *b]));
		}
		ies = tail;
	}
	None
}

fn address(fields: &Properties) -> Option<String> {
	let text: String = value(fields, "HwAddress")?;
	(text.len() == 17
		&& text
			.split(':')
			.all(|v| v.len() == 2 && v.bytes().all(|b| b.is_ascii_hexdigit())))
	.then_some(text)
}

fn row(adapter: &Adapter, path: Path, fields: &Properties) -> Option<Row> {
	let ies = value::<Vec<u8>>(fields, "WfdIEs")?;
	let info = device_info(&ies)?;
	if !matches!(info & 3, 1 | 3) {
		return None;
	}
	let address = address(fields)?;
	let name = label(&value::<String>(fields, "Name")?)?;
	let wps = value::<u32>(fields, "Flags").unwrap_or(0);
	let problem = if info & 0x30 != 0x10 {
		Some("Obsadené")
	} else if wps & 8 != 0 && wps & 4 == 0 {
		Some("Iba PIN")
	} else {
		None
	};
	let receiver = Receiver {
		adapter: adapter.clone(),
		path,
		address: address.clone(),
		name: name.clone(),
	};
	Some(Row {
		name,
		detail: address,
		tag: problem.unwrap_or("Vybrať"),
		active: false,
		action: problem
			.is_none()
			.then_some(Action::Projection(Command::Mirror(receiver))),
	})
}

fn snapshot(objects: &Objects) -> Result<Snapshot> {
	let manager = objects
		.iter()
		.find(|(path, _)| path.as_str() == NM)
		.and_then(|(_, interfaces)| interfaces.get(wifi::NAME))
		.ok_or(Failure::Unavailable)?;
	let mut state = Snapshot::new("Miracast · Wi-Fi Direct");
	if value::<bool>(manager, "WirelessEnabled") != Some(true)
		|| value::<bool>(manager, "WirelessHardwareEnabled") != Some(true)
	{
		state.empty = "Zapni Wi-Fi na stránke Sieť a skontroluj prepínač v zariadení.";
		return Ok(state);
	}
	let mut radios = vec![];
	let mut detected = false;
	for (path, interfaces) in objects {
		let Some(fields) = interfaces.get(P2P) else {
			continue;
		};
		detected = true;
		let Some(dev) = interfaces.get(DEVICE) else {
			continue;
		};
		if value::<u32>(dev, "State") != Some(30)
			|| value::<Path>(dev, "ActiveConnection").is_some_and(|p| p.as_str() != "/")
		{
			continue;
		}
		// A managed p2p-dev-* may have no hardware address until a group
		// exists. Pin the management interface on this service owner instead.
		let Some(interface) = value::<String>(dev, "Interface").and_then(|s| label(&s)) else {
			continue;
		};
		let adapter = Adapter {
			path: path.clone(),
			interface,
		};
		for peer in value::<Vec<Path>>(fields, "Peers").unwrap_or_default() {
			if let Some(fields) = objects.get(&peer).and_then(|v| v.get(PEER))
				&& let Some(r) = row(&adapter, peer, fields)
			{
				state.rows.push(r);
			}
		}
		radios.push(adapter);
	}
	radios.sort_by(|a, b| a.path.as_str().cmp(b.path.as_str()));
	state
		.rows
		.sort_by(|a, b| (&a.name, &a.detail).cmp(&(&b.name, &b.detail)));
	state.empty = if !detected {
		"Adaptér alebo ovládač neponúka Wi-Fi Direct. Skontroluj podporu P2P v NetworkManageri."
	} else if radios.is_empty() {
		"Wi-Fi Direct nie je pripravené alebo sa už používa."
	} else {
		state.scan = Some(Action::Projection(Command::Scan(radios)));
		"Zapni na TV alebo projektore režim Miracast a vyber Hľadať. Vyhľadávanie môže dočasne spomaliť Wi-Fi."
	};
	Ok(state)
}

pub(super) async fn read(service: &Service) -> Result<Snapshot> {
	snapshot(&service.objects(ROOT).await?)
}

pub(super) async fn scan(service: &Service, adapters: &[Adapter]) -> Result<()> {
	for adapter in adapters {
		let options = HashMap::from([("timeout", Value::from(FIND_SECONDS as i32))]);
		let (): () = service
			.call(adapter.path.as_str(), P2P, "StartFind", &(options,))
			.await?;
	}
	Ok(())
}

pub(super) async fn activate(service: &Service, target: &Receiver) -> Result<Path> {
	let user = wifi::user_name().await?;
	let settings = HashMap::from([
		(
			"connection",
			HashMap::from([
				("type", Value::from("wifi-p2p")),
				("autoconnect", Value::from(false)),
				("permissions", Value::from(vec![format!("user:{user}:")])),
				("zone", Value::from("P2P-WiFi-Display")),
			]),
		),
		(
			"wifi-p2p",
			HashMap::from([
				("peer", Value::from(target.address.as_str())),
				("wps-method", Value::from(4u32)),
				("wfd-ies", Value::from(SOURCE)),
			]),
		),
		(
			"ipv4",
			HashMap::from([
				("method", Value::from("auto")),
				("never-default", Value::from(true)),
			]),
		),
		(
			"ipv6",
			HashMap::from([
				("method", Value::from("disabled")),
				("never-default", Value::from(true)),
			]),
		),
	]);
	let options = HashMap::from([
		("persist", Value::from("volatile")),
		("bind-activation", Value::from("dbus-client")),
	]);
	let (_, active, _): (Path, Path, Properties) = service
		.call(
			NM,
			wifi::NAME,
			"AddAndActivateConnection2",
			&(settings, &target.adapter.path, &target.path, options),
		)
		.await?;
	Ok(active)
}

#[derive(serde::Serialize, PartialEq, Eq)]
pub(super) struct Link {
	address: std::net::Ipv4Addr,
	prefix: u32,
	interface: String,
	gateway: Option<std::net::Ipv4Addr>,
}

fn link(objects: &Objects, target: &Receiver, active: &Path) -> Option<Option<Link>> {
	let connection = objects.get(active)?.get(ACTIVE)?;
	if value::<String>(connection, "Type")? != "wifi-p2p"
		|| value::<Path>(connection, "SpecificObject")? != target.path
	{
		return None;
	}
	let peer = objects.get(&target.path)?.get(PEER)?;
	if address(peer)? != target.address {
		return None;
	}
	let interfaces = objects.get(&target.adapter.path)?;
	let dev = interfaces.get(DEVICE)?;
	interfaces.get(P2P)?;
	if value::<String>(dev, "Interface")? != target.adapter.interface {
		return None;
	}
	match value::<u32>(connection, "State")? {
		1 => return Some(None),
		2 => {}
		_ => return None,
	}
	if value::<Path>(dev, "ActiveConnection")? != *active {
		return None;
	}
	let ip = value::<Path>(dev, "Ip4Config")?;
	let config = objects.get(&ip)?.get(IP4)?;
	let data: Vec<Properties> = value(config, "AddressData")?;
	let assignment = data.first()?;
	let address = value::<String>(assignment, "address")?.parse().ok()?;
	let prefix = value(assignment, "prefix")?;
	let gateway = value::<String>(config, "Gateway").filter(|s| !s.is_empty() && s != "0.0.0.0");
	let interface = label(&value::<String>(dev, "IpInterface")?)?;
	Some(Some(Link {
		address,
		prefix,
		interface,
		gateway: match gateway {
			Some(g) => Some(g.parse().ok()?),
			None => None,
		},
	}))
}

pub(super) async fn inspect(
	service: &Service,
	receiver: &Receiver,
	active: &Path,
) -> Result<Option<Link>> {
	service.verify().await?;
	link(&service.objects(ROOT).await?, receiver, active).ok_or(Failure::ReceiverLost)
}

pub(super) async fn end(service: &Service, active: &Path) -> Result<()> {
	service.verify().await?;
	service
		.call(NM, wifi::NAME, "DeactivateConnection", &(active,))
		.await
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn only_explicit_wfd_sink_information_counts() {
		assert_eq!(device_info(&[]), None);
		assert_eq!(device_info(&[0, 0, 6, 0, 17]), None);
		assert_eq!(
			device_info(&[4, 0, 1, 7, 0, 0, 6, 0, 17, 28, 68, 0, 200]),
			Some(17)
		);
		assert_eq!(device_info(SOURCE), Some(16));
	}
}
