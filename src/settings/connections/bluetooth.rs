//! BlueZ controls. Discovery and pairing each use a private connection, so
//! closing Settings cannot affect another application's scan or agent.
use super::{Action, Row, Snapshot, bus::*, pairing};
use std::time::{Duration, Instant};

pub(super) const NAME: &str = "org.bluez";
const ADAPTER: &str = "org.bluez.Adapter1";
pub(super) const DEVICE: &str = "org.bluez.Device1";

#[derive(Clone, PartialEq, Eq)]
pub(super) struct Adapter {
	pub path: Path,
	pub address: String,
}

#[derive(Clone, PartialEq, Eq)]
pub(super) struct Device {
	pub adapter: Adapter,
	pub path: Path,
	pub address: String,
	pub name: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Intent {
	Pair,
	Connect,
	Disconnect,
}

#[derive(Clone, PartialEq, Eq)]
pub(super) enum Command {
	Power(Adapter, bool),
	Scan(Adapter),
	Device(Device, Intent),
}

fn address(fields: &Properties) -> Option<String> {
	let addr = value::<String>(fields, "Address")?;
	(addr.len() == 17
		&& addr
			.split(':')
			.all(|s| s.len() == 2 && s.bytes().all(|b| b.is_ascii_hexdigit())))
	.then_some(addr)
}

impl Device {
	fn from_fields(adapter: &Adapter, path: &Path, fields: &Properties) -> Option<Self> {
		if value::<Path>(fields, "Adapter")? != adapter.path {
			return None;
		}
		let address = address(fields)?;
		let name = value::<String>(fields, "Alias")
			.or_else(|| value(fields, "Name"))
			.and_then(|s| label(&s))
			.unwrap_or_else(|| address.clone());
		Some(Self {
			adapter: adapter.clone(),
			path: path.clone(),
			address,
			name,
		})
	}

	fn row(self, fields: &Properties) -> Option<Row> {
		let connected = value::<bool>(fields, "Connected")?;
		let paired = value::<bool>(fields, "Paired")?;
		let (tag, intent) = if value::<bool>(fields, "Blocked") == Some(true) {
			("Blokované", None)
		} else if connected {
			("Pripojené", Some(Intent::Disconnect))
		} else if paired {
			("Pripojiť", Some(Intent::Connect))
		} else {
			("Spárovať", Some(Intent::Pair))
		};
		let state = if paired {
			"Spárované"
		} else {
			"Nespárované"
		};
		Some(Row {
			name: self.name.clone(),
			detail: format!("{state} · {}", self.address),
			tag,
			active: connected,
			action: intent.map(|i| Action::Bluetooth(Command::Device(self, i))),
		})
	}
}

fn snapshot(objects: &Objects) -> Snapshot {
	let adapter = objects
		.iter()
		.filter_map(|(path, i)| {
			let fields = i.get(ADAPTER)?;
			let adapter = Adapter {
				path: path.clone(),
				address: address(fields)?,
			};
			Some((
				adapter,
				value::<bool>(fields, "Powered")?,
				value::<bool>(fields, "Discovering").unwrap_or(false),
			))
		})
		.min_by(|a, b| (!a.1, a.0.path.as_str()).cmp(&(!b.1, b.0.path.as_str())));
	let Some((adapter, on, searching)) = adapter else {
		let mut state = Snapshot::new("Bez adaptéra");
		state.empty = "Adaptér Bluetooth nie je dostupný.";
		return state;
	};
	let mut state = Snapshot::new(if !on {
		"Vypnuté"
	} else if searching {
		"Hľadám zariadenia…"
	} else {
		"Zapnuté"
	});
	state.power = Some((on, Action::Bluetooth(Command::Power(adapter.clone(), !on))));
	if !on {
		state.empty = "Zapni Bluetooth a vyhľadaj zariadenia.";
		return state;
	}
	state.scan = Some(Action::Bluetooth(Command::Scan(adapter.clone())));
	state.empty = "Zatiaľ žiadne zariadenia. Zapni režim párovania na zariadení a vyber Hľadať.";
	state.rows = objects
		.iter()
		.filter_map(|(path, i)| {
			let fields = i.get(DEVICE)?;
			Device::from_fields(&adapter, path, fields)?.row(fields)
		})
		.collect();
	state.rows.sort_by(|a, b| {
		let order = |row: &Row| {
			(
				!row.active,
				!matches!(
					row.action,
					Some(Action::Bluetooth(Command::Device(_, Intent::Connect)))
				),
			)
		};
		(order(a), &a.name, &a.detail).cmp(&(order(b), &b.name, &b.detail))
	});
	state
}

pub(super) async fn read(service: &Service) -> Result<Snapshot> {
	Ok(snapshot(&service.objects("/").await?))
}

#[derive(Clone)]
pub(super) struct Scan {
	service: Service,
	pub adapter: Adapter,
	pub until: Instant,
}

impl Scan {
	pub async fn stop(self) -> Result<()> {
		self.service
			.call(self.adapter.path.as_str(), ADAPTER, "StopDiscovery", &())
			.await
	}
}

pub(super) async fn fresh(service: &Service) -> Result<Service> {
	let new = Service::connect(NAME).await?;
	if new.owner != service.owner {
		return Err(Failure::Changed);
	}
	Ok(new)
}

pub(super) async fn apply(
	service: &Service,
	command: Command,
	pair: Option<pairing::Driver>,
) -> Result<Option<Scan>> {
	match command {
		Command::Power(adapter, on) => {
			service
				.set(adapter.path.as_str(), ADAPTER, "Powered", on)
				.await?;
			service
				.wait_for("/", |objects| {
					let fields = objects.get(&adapter.path)?.get(ADAPTER)?;
					(address(fields)? == adapter.address)
						.then_some(value::<bool>(fields, "Powered")? == on)
				})
				.await?;
		}
		Command::Scan(adapter) => {
			let service = fresh(service).await?;
			let (): () = service
				.call(adapter.path.as_str(), ADAPTER, "StartDiscovery", &())
				.await?;
			return Ok(Some(Scan {
				service,
				adapter,
				until: Instant::now() + Duration::from_secs(20),
			}));
		}
		Command::Device(device, intent) => {
			let (field, expected) = match intent {
				Intent::Pair => {
					let driver = pair.ok_or(Failure::Denied)?;
					driver.run(service, &device).await?;
					("Paired", true)
				}
				Intent::Connect | Intent::Disconnect => {
					let connect = intent == Intent::Connect;
					let method = if connect { "Connect" } else { "Disconnect" };
					let (): () = service
						.call(device.path.as_str(), DEVICE, method, &())
						.await?;
					("Connected", connect)
				}
			};
			service
				.wait_for("/", |objects| {
					let fields = objects.get(&device.path)?.get(DEVICE)?;
					if value::<Path>(fields, "Adapter")? != device.adapter.path
						|| address(fields)? != device.address
					{
						return None;
					}
					Some(value::<bool>(fields, field)? == expected)
				})
				.await?;
		}
	}
	Ok(None)
}
