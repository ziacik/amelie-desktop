//! NetworkManager is the sole owner of profiles, authentication and routes.
use super::{Action, Row, Secret, Snapshot, bus::*};
use std::collections::{BTreeMap, HashMap};
use zbus::zvariant::{ObjectPath, Value};

pub(super) const NAME: &str = "org.freedesktop.NetworkManager";
const ROOT: &str = "/org/freedesktop";
const NM: &str = "/org/freedesktop/NetworkManager";
const DEVICE: &str = "org.freedesktop.NetworkManager.Device";
const WIRELESS: &str = "org.freedesktop.NetworkManager.Device.Wireless";
const POINT: &str = "org.freedesktop.NetworkManager.AccessPoint";
const PROFILE: &str = "org.freedesktop.NetworkManager.Settings.Connection";
const WIFI: &str = "802-11-wireless";
const SECURITY: &str = "802-11-wireless-security";
const ACTIVATED: u32 = 100;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub(super) enum Security {
	Open,
	EnhancedOpen,
	Personal,
	Sae,
	Enterprise,
	Unsupported,
}

impl Security {
	fn from_flags(flags: u32, wpa: u32, rsn: u32) -> Self {
		let auth = wpa | rsn;
		if auth & 0x2200 != 0 {
			Self::Enterprise
		} else if auth & 0x100 != 0 {
			Self::Personal
		} else if rsn & 0x400 != 0 {
			Self::Sae
		} else if rsn & 0x800 != 0 {
			Self::EnhancedOpen
		} else if flags & 1 == 0 && auth == 0 {
			Self::Open
		} else {
			Self::Unsupported
		}
	}

	pub fn label(self) -> &'static str {
		match self {
			Self::Open => "Otvorená",
			Self::EnhancedOpen => "OWE",
			Self::Personal => "WPA",
			Self::Sae => "WPA3",
			Self::Enterprise => "Podniková",
			Self::Unsupported => "Nepodporovaná",
		}
	}

	fn key(self) -> Option<&'static str> {
		match self {
			Self::Personal => Some("wpa-psk"),
			Self::Sae => Some("sae"),
			Self::EnhancedOpen => Some("owe"),
			_ => None,
		}
	}

	fn matches(self, key: Option<&str>) -> bool {
		match self {
			Self::Open => key.is_none(),
			Self::Enterprise => matches!(key, Some("wpa-eap" | "wpa-eap-suite-b-192")),
			Self::Unsupported => false,
			_ => key == self.key(),
		}
	}

	pub fn password(self) -> bool {
		matches!(self, Self::Personal | Self::Sae)
	}

	pub fn accepts(self, password: &str) -> bool {
		if password.chars().any(char::is_control) {
			return false;
		}
		match self {
			Self::Personal => {
				password.is_ascii()
					&& ((8..=63).contains(&password.len())
						|| (password.len() == 64
							&& password.bytes().all(|c| c.is_ascii_hexdigit())))
			}
			Self::Sae => (1..=256).contains(&password.len()),
			Self::Open | Self::EnhancedOpen => password.is_empty(),
			_ => false,
		}
	}
}

// Bind actions to the selected device and live access point. Neither a display
// label nor a previous row index is ever passed to the activation API.
#[derive(Clone, PartialEq, Eq)]
pub(super) struct Access {
	pub device: Path,
	pub point: Path,
	pub ssid: Vec<u8>,
	pub address: String,
	pub security: Security,
}

#[derive(Clone, PartialEq, Eq)]
pub(super) enum Command {
	Power(bool),
	Scan(Vec<Path>),
	Join(Access),
	Reconnect {
		device: Path,
		access: Option<Access>,
		profile: Path,
		uuid: String,
	},
	Disconnect {
		device: Path,
		active: Path,
	},
}

impl Command {
	pub fn needs_password(&self) -> bool {
		matches!(self, Self::Join(ap) if ap.security.password())
	}

	pub fn valid(&self, secret: &Secret) -> bool {
		match self {
			Self::Join(ap) => ap.security.accepts(secret.text()),
			_ => secret.text().is_empty(),
		}
	}
}

struct Profile {
	path: Path,
	uuid: String,
	ssid: Option<Vec<u8>>,
	key: Option<String>,
	address: Option<Vec<u8>>,
}

impl Profile {
	fn matches(&self, ap: &Access) -> bool {
		self.ssid.as_ref() == Some(&ap.ssid)
			&& ap.security.matches(self.key.as_deref())
			&& self.address.as_ref().is_none_or(|bssid| {
				bssid
					.iter()
					.map(|b| format!("{b:02X}"))
					.collect::<Vec<_>>()
					.join(":")
					.eq_ignore_ascii_case(&ap.address)
			})
	}
}

async fn profiles(service: &Service, device: &Properties, wifi: bool) -> Vec<Profile> {
	let mut profiles = vec![];
	let available: Vec<Path> = value(device, "AvailableConnections").unwrap_or_default();
	for path in available.into_iter().take(64) {
		// GetSettings excludes secrets. Read only candidates already associated
		// with this device and let NetworkManager handle their stored credentials.
		let result: Result<HashMap<String, Properties>> = service
			.call(path.as_str(), PROFILE, "GetSettings", &())
			.await;
		let Ok(map) = result else { continue };
		let Some(connection) = map.get("connection") else {
			continue;
		};
		let kind: Option<String> = value(connection, "type");
		if kind.as_deref() != Some(if wifi { WIFI } else { "802-3-ethernet" }) {
			continue;
		}
		let Some(uuid) = value(connection, "uuid") else {
			continue;
		};
		let key = map
			.get(SECURITY)
			.map(|p| value(p, "key-mgmt").unwrap_or_default());
		profiles.push(Profile {
			path,
			uuid,
			key,
			ssid: map.get(WIFI).and_then(|p| value(p, "ssid")),
			address: map.get(WIFI).and_then(|p| value(p, "bssid")),
		});
	}
	profiles
}

fn summary(state: u32, connectivity: u32) -> &'static str {
	match (state, connectivity) {
		(_, 2) => "Sieť vyžaduje prihlásenie v prehliadači.",
		(70, 4 | 0) => "Pripojené na internet",
		(50..=70, _) => "Pripojené · obmedzený prístup",
		(40, _) => "Pripájam…",
		(30, _) => "Odpájam…",
		(10, _) => "Sieť je vypnutá",
		(20, _) => "Bez pripojenia",
		_ => "Stav siete nie je známy",
	}
}

fn identify(point: &Properties, path: &Path, device: &Path) -> Option<(Access, String, u8)> {
	let ssid: Vec<u8> = value(point, "Ssid")?;
	if ssid.len() > 32 {
		return None;
	}
	let name = label(std::str::from_utf8(&ssid).ok()?)?;
	let security = Security::from_flags(
		value(point, "Flags")?,
		value(point, "WpaFlags")?,
		value(point, "RsnFlags")?,
	);
	let access = Access {
		ssid,
		security,
		point: path.clone(),
		device: device.clone(),
		address: value(point, "HwAddress")?,
	};
	Some((access, name, value::<u8>(point, "Strength")?.min(100)))
}

fn networks(objects: &Objects, path: &Path, wireless: &Properties) -> Vec<(Access, String, u8)> {
	let mut groups = BTreeMap::new();
	let current = value::<Path>(wireless, "ActiveAccessPoint");
	let points: Vec<Path> = value(wireless, "AccessPoints").unwrap_or_default();
	for point in points {
		let Some(fields) = objects.get(&point).and_then(|i| i.get(POINT)) else {
			continue;
		};
		let Some((access, name, strength)) = identify(fields, &point, path) else {
			continue;
		};
		let rank = (current.as_ref() == Some(&point), strength);
		let entry = groups
			.entry((name, access.security))
			.or_insert_with(|| (rank, access.clone()));
		if rank > entry.0 {
			*entry = (rank, access);
		}
	}
	let mut items: Vec<_> = groups
		.into_iter()
		.map(|((name, _), (rank, ap))| (ap, name, rank.1))
		.collect();
	items.sort_by_key(|(ap, _, strength)| {
		(
			current.as_ref() != Some(&ap.point),
			std::cmp::Reverse(*strength),
		)
	});
	items
}

pub(super) async fn read(service: &Service) -> Result<Snapshot> {
	let objects = service.objects(ROOT).await?;
	let manager = objects
		.iter()
		.find(|(path, _)| path.as_str() == NM)
		.and_then(|(_, interfaces)| interfaces.get(NAME))
		.ok_or(Failure::Unavailable)?;
	let enabled = value(manager, "WirelessEnabled").unwrap_or(false);
	let hardware = value(manager, "WirelessHardwareEnabled").unwrap_or(false);
	let state = value(manager, "State").unwrap_or(0);
	let mut snapshot = Snapshot::new(summary(state, value(manager, "Connectivity").unwrap_or(0)));
	let mut radios = vec![];
	let mut devices: Vec<_> = objects
		.iter()
		.filter(|(_, i)| i.contains_key(DEVICE))
		.collect();
	devices.sort_by_key(|(p, _)| p.as_str());
	for (path, interfaces) in devices {
		let dev = &interfaces[DEVICE];
		let iface = value::<String>(dev, "Interface")
			.and_then(|s| label(&s))
			.unwrap_or_default();
		let active = value::<Path>(dev, "ActiveConnection").filter(|p| p.as_str() != "/");
		let status = value::<u32>(dev, "State").unwrap_or_default();
		let linked = status == ACTIVATED;
		let disconnect = || {
			active.clone().map(|active| Command::Disconnect {
				device: path.clone(),
				active,
			})
		};
		if let Some(wireless) = interfaces.get(WIRELESS) {
			radios.push(path.clone());
			if !enabled || !hardware || status < 30 {
				continue;
			}
			let current = value::<Path>(wireless, "ActiveAccessPoint");
			let points = networks(&objects, path, wireless);
			let known = if points.is_empty() {
				vec![]
			} else {
				profiles(service, dev, true).await
			};
			for (ap, name, strength) in points {
				let selected = current.as_ref() == Some(&ap.point);
				let saved = known.iter().find(|profile| profile.matches(&ap));
				let (operation, tag) = if selected && linked {
					(disconnect(), "Pripojené")
				} else if selected && (40..100).contains(&status) {
					(None, "Pripájam…")
				} else if let Some(profile) = saved {
					(
						Some(Command::Reconnect {
							device: path.clone(),
							access: Some(ap.clone()),
							profile: profile.path.clone(),
							uuid: profile.uuid.clone(),
						}),
						"Známa sieť",
					)
				} else if matches!(ap.security, Security::Unsupported | Security::Enterprise) {
					(None, "Vyžaduje profil")
				} else {
					(Some(Command::Join(ap.clone())), "Pripojiť")
				};
				snapshot.rows.push(Row {
					name,
					detail: format!("{} · {strength} % · {iface}", ap.security.label()),
					tag,
					active: selected && linked,
					action: operation.map(Action::Wifi),
				});
			}
		} else if value::<u32>(dev, "DeviceType") == Some(1) {
			let carrier = interfaces
				.get("org.freedesktop.NetworkManager.Device.Wired")
				.and_then(|p| value::<bool>(p, "Carrier"))
				.unwrap_or(false);
			let (operation, tag) = if linked {
				(disconnect(), "Pripojené")
			} else if !carrier {
				(None, "Bez kábla")
			} else if let Some(profile) = profiles(service, dev, false).await.first() {
				(
					Some(Command::Reconnect {
						device: path.clone(),
						access: None,
						profile: profile.path.clone(),
						uuid: profile.uuid.clone(),
					}),
					"Pripojiť",
				)
			} else {
				(None, "Bez profilu")
			};
			snapshot.rows.push(Row {
				name: "Ethernet".to_owned(),
				detail: iface,
				tag,
				active: linked,
				action: operation.map(Action::Wifi),
			});
		}
	}
	snapshot.rows.sort_by_key(|r| !r.active);
	snapshot.empty = if radios.is_empty() {
		"Adaptér Wi-Fi nie je dostupný."
	} else if !hardware {
		"Wi-Fi je zablokovaná. Skontroluj prepínač v zariadení."
	} else if state == 10 {
		"Sieťová služba má vypnuté pripojenia."
	} else {
		snapshot.power = Some((enabled, Action::Wifi(Command::Power(!enabled))));
		if enabled {
			snapshot.scan = Some(Action::Wifi(Command::Scan(radios)));
			"Nenašli sa žiadne viditeľné siete Wi-Fi."
		} else {
			"Wi-Fi je vypnutá."
		}
	};
	Ok(snapshot)
}

type ProfileData<'a> = HashMap<&'static str, HashMap<&'static str, Value<'a>>>;

fn profile_data<'a>(ap: &'a Access, password: &'a Secret, user: &str) -> Result<ProfileData<'a>> {
	if !ap.security.accepts(password.text()) || user.is_empty() || user.contains(':') {
		return Err(Failure::Denied);
	}
	let mut profile = HashMap::from([
		(
			"connection",
			HashMap::from([
				("type", Value::from(WIFI)),
				("autoconnect", Value::from(false)),
				("permissions", Value::from(vec![format!("user:{user}:")])),
			]),
		),
		(
			WIFI,
			HashMap::from([("ssid", Value::from(ap.ssid.as_slice()))]),
		),
	]);
	if let Some(key) = ap.security.key() {
		let mut auth = HashMap::from([("key-mgmt", Value::from(key))]);
		if ap.security.password() {
			auth.insert("psk", Value::from(password.text()));
		}
		profile.insert(SECURITY, auth);
	}
	Ok(profile)
}

pub(super) async fn user_name() -> Result<String> {
	let output = tokio::process::Command::new("/usr/bin/id")
		.arg("-un")
		.env_clear()
		.kill_on_drop(true)
		.output()
		.await
		.map_err(|_| Failure::Failed)?;
	if !output.status.success() {
		return Err(Failure::Failed);
	}
	let text = std::str::from_utf8(&output.stdout).map_err(|_| Failure::Failed)?;
	label(text.trim_end()).ok_or(Failure::Failed)
}

pub(super) async fn apply(service: &Service, command: &Command, password: &Secret) -> Result<()> {
	let (device, active) = match command {
		Command::Scan(radios) => {
			for radio in radios {
				let options: Properties = HashMap::new();
				let (): () = service
					.call(radio.as_str(), WIRELESS, "RequestScan", &(options,))
					.await?;
			}
			return Ok(());
		}
		Command::Power(enabled) => {
			service.set(NM, NAME, "WirelessEnabled", *enabled).await?;
			return service
				.wait_for(ROOT, |objects| {
					let manager = objects
						.iter()
						.find(|(path, _)| path.as_str() == NM)?
						.1
						.get(NAME)?;
					Some(value::<bool>(manager, "WirelessEnabled")? == *enabled)
				})
				.await;
		}
		Command::Disconnect { device, active } => {
			let (): () = service
				.call(device.as_str(), DEVICE, "Disconnect", &())
				.await?;
			return service
				.wait_for(ROOT, |objects| {
					let actual =
						value::<Path>(objects.get(device)?.get(DEVICE)?, "ActiveConnection")?;
					Some(&actual != active)
				})
				.await;
		}
		Command::Reconnect {
			device,
			access,
			profile,
			..
		} => {
			let point = access.as_ref().map_or_else(
				|| ObjectPath::from_static_str_unchecked("/"),
				|ap| ap.point.as_ref().clone(),
			);
			let active: Path = service
				.call(NM, NAME, "ActivateConnection", &(profile, device, point))
				.await?;
			(device, active)
		}
		Command::Join(ap) => {
			let settings = profile_data(ap, password, &user_name().await?)?;
			let options = HashMap::from([("persist", Value::from("volatile"))]);
			let (_, active, _): (Path, Path, Properties) = service
				.call(
					NM,
					NAME,
					"AddAndActivateConnection2",
					&(settings, &ap.device, &ap.point, options),
				)
				.await?;
			(&ap.device, active)
		}
	};
	// NetworkManager returns before authentication has necessarily finished.
	// Only the specific activation on the requested adapter counts as success.
	loop {
		let objects = service.objects(ROOT).await?;
		let connection = objects
			.get(&active)
			.and_then(|o| o.get("org.freedesktop.NetworkManager.Connection.Active"))
			.ok_or(Failure::Failed)?;
		let state = value::<u32>(connection, "State").ok_or(Failure::Failed)?;
		if state == 2 {
			let actual = objects
				.get(device)
				.and_then(|i| i.get(DEVICE))
				.and_then(|d| value::<Path>(d, "ActiveConnection"));
			return if actual.as_ref() == Some(&active) {
				Ok(())
			} else {
				Err(Failure::Changed)
			};
		}
		if state != 1 {
			return Err(Failure::Failed);
		}
		tokio::time::sleep(std::time::Duration::from_millis(450)).await;
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn security_comes_from_the_flags_and_never_implicitly_downgrades() {
		use Security::*;
		for (privacy, wpa, rsn, expected) in [
			(0, 0, 0, Open),
			(1, 0, 0, Unsupported),
			(1, 0x100, 0, Personal),
			(1, 0, 0x400, Sae),
			(1, 0, 0x800, EnhancedOpen),
			(1, 0x200, 0x100, Enterprise),
			(1, 0, 0x2000, Enterprise),
			(0, 0, 0x4000, Unsupported),
		] {
			assert_eq!(Security::from_flags(privacy, wpa, rsn), expected);
		}
		assert!(!Open.matches(Some("wpa-psk")));
		assert!(!Personal.matches(None));
		assert!(!Unsupported.matches(None));
		assert!(Enterprise.matches(Some("wpa-eap")));
		assert!(!Enterprise.accepts("password"));
		assert!(!Personal.accepts("krátučké"));
		assert!(Personal.accepts(&"a".repeat(64)));
		assert!(!Personal.accepts(&"g".repeat(64)));
		assert!(Sae.accepts("ž"));
		assert!(!Sae.accepts("line\nbreak"));
		assert!(!Open.accepts("superfluous"));
	}

	#[test]
	fn captive_portal_and_offline_are_distinct() {
		assert_eq!(summary(20, 1), "Bez pripojenia");
		assert!(summary(60, 2).contains("prihlásenie"));
		assert!(summary(60, 3).contains("obmedzený"));
		assert!(summary(70, 4).contains("internet"));
	}
}
