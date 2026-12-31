use super::*;
use crate::settings::appearance;
use amelie_desktop::theme::Motion;
use iced::Size;

pub(super) fn network() -> Settings {
	let mut s = Settings::new(Motion::Reduced);
	s.page = Page::Network;
	s.focus = Focus::Link(Target::Item(1));
	let mut snapshot = Snapshot::new("Pripojené na internet");
	let path = |name| bus::Path::try_from(name).unwrap();
	let device = path("/device");
	snapshot.power = Some((true, Action::Wifi(wifi::Command::Power(false))));
	snapshot.scan = Some(Action::Wifi(wifi::Command::Scan(vec![device.clone()])));
	snapshot.rows = vec![
		Row {
			name: "Doma".into(),
			detail: "WPA · 94 % · wlan0".into(),
			tag: "Pripojené",
			active: true,
			action: Some(Action::Wifi(wifi::Command::Disconnect {
				device: device.clone(),
				active: path("/connection"),
			})),
		},
		Row {
			name: "Ateliér".into(),
			detail: "WPA · 81 % · wlan0".into(),
			tag: "Pripojiť",
			active: false,
			action: Some(Action::Wifi(wifi::Command::Join(wifi::Access {
				device: device.clone(),
				point: path("/sample"),
				address: "sample".into(),
				ssid: "Ateliér".as_bytes().to_vec(),
				security: wifi::Security::Personal,
			}))),
		},
		Row {
			name: "Knižnica".into(),
			detail: "Otvorená · 56 % · wlan0".into(),
			tag: "Pripojiť",
			active: false,
			action: Some(Action::Wifi(wifi::Command::Join(wifi::Access {
				device,
				point: path("/open"),
				address: "sample".into(),
				ssid: b"sample".to_vec(),
				security: wifi::Security::Open,
			}))),
		},
		Row {
			name: "Univerzita".into(),
			detail: "Podniková · 33 % · wlan0".into(),
			tag: "Vyžaduje profil",
			active: false,
			action: None,
		},
	];
	s.connections.snapshot = Some(snapshot);
	s
}

pub(super) fn bluetooth() -> Settings {
	use bluetooth::{Adapter, Command::*, Intent::*};
	let mut s = Settings::new(Motion::Reduced);
	s.page = Page::Bluetooth;
	s.focus = Focus::Link(Target::Item(2));
	let mut snapshot = Snapshot::new("Zapnuté");
	let adapter = Adapter {
		path: bus::Path::try_from("/adapter").unwrap(),
		address: "02:00:00:00:00:01".into(),
	};
	snapshot.power = Some((true, Action::Bluetooth(Power(adapter.clone(), false))));
	snapshot.scan = Some(Action::Bluetooth(Scan(adapter.clone())));
	for (i, (name, tag, intent)) in [
		("Slúchadlá", "Pripojené", Disconnect),
		("Myš", "Pripojiť", Connect),
		("Klávesnica", "Spárovať", Pair),
	]
	.into_iter()
	.enumerate()
	{
		let device = bluetooth::Device {
			adapter: adapter.clone(),
			path: bus::Path::try_from(format!("/dev_{i}")).unwrap(),
			address: format!("02:01:00:00:00:0{i}"),
			name: name.into(),
		};
		let status = if intent == Pair {
			"Nespárované"
		} else {
			"Spárované"
		};
		snapshot.rows.push(Row {
			name: name.into(),
			tag,
			active: intent == Disconnect,
			detail: format!("{status} · {}", device.address),
			action: Some(Action::Bluetooth(Device(device, intent))),
		});
	}
	s.connections.snapshot = Some(snapshot);
	s
}

pub(super) fn projection_example() -> (Settings, projection::Receiver) {
	let mut s = Settings::new(Motion::Reduced);
	s.page = Page::Projection;
	s.focus = Focus::Link(Target::Item(0));
	let mut snapshot = Snapshot::new("Miracast · Wi-Fi Direct");
	let receiver = projection::Receiver {
		adapter: projection::Adapter {
			path: bus::Path::try_from("/adapter").unwrap(),
			interface: "p2p-dev-example".into(),
		},
		path: bus::Path::try_from("/display").unwrap(),
		name: "Obývačka".into(),
		address: "02:00:00:00:00:01".into(),
	};
	snapshot.scan = Some(Action::Projection(projection::Command::Scan(vec![
		receiver.adapter.clone(),
	])));
	snapshot.rows = vec![
		Row {
			name: receiver.name.clone(),
			detail: receiver.address.clone(),
			tag: "Vybrať",
			active: false,
			action: Some(Action::Projection(projection::Command::Mirror(
				receiver.clone(),
			))),
		},
		Row {
			name: "Projektor".into(),
			detail: "02:00:00:00:00:02".into(),
			tag: "Obsadené",
			active: false,
			action: None,
		},
	];
	s.connections.snapshot = Some(snapshot);
	(s, receiver)
}

pub(in crate::settings) fn render(
	dir: &std::path::Path,
	scale: u32,
) -> std::result::Result<(), Box<dyn std::error::Error>> {
	let save = |s: &Settings, name: &str| {
		crate::snapshot::save_view(
			dir.join(format!("{name}-{scale}x.png")),
			s.view(),
			&appearance(s),
			Size::new(s.size.width as u32, s.size.height as u32),
			scale,
		)
	};
	let mut s = network();
	save(&s, "network")?;
	let _ = s.update(s.connections.activate(Target::Item(1)));
	let _ = s.update(message(
		s.connections.id,
		Change::Edit(Secret(Arc::new(Zeroizing::new("ukazkove".to_owned())))),
	));
	save(&s, "network-password")?;
	let mut small = network();
	small.size = Size::new(560., 420.);
	small.connections.error = Some(Failure::Denied);
	save(&small, "network-small")?;
	let mut bt = bluetooth();
	save(&bt, "bluetooth")?;
	bt.size = Size::new(560., 420.);
	save(&bt, "bluetooth-small")?;
	let Action::Bluetooth(bluetooth::Command::Device(device, _)) =
		bt.connections.snapshot.as_ref().unwrap().rows[2]
			.action
			.clone()
			.unwrap()
	else {
		unreachable!()
	};
	let (mut session, _driver) = pairing::Session::start(device);
	session.shown = Some(pairing::Prompt {
		serial: 1,
		kind: pairing::Kind::Compare("004321".into()),
	});
	bt.connections.pairing = Some(session);
	bt.focus = Focus::Link(Target::Cancel);
	save(&bt, "bluetooth-code-small")?;
	bt.size = s.size;
	save(&bt, "bluetooth-code")?;
	let (mut p, receiver) = projection_example();
	save(&p, "projection")?;
	let (mut finding, _) = projection_example();
	let now = Instant::now();
	finding.size = Size::new(560., 420.);
	finding.focus = Focus::Page(Page::Projection);
	finding.connections.search = projection::Search::start(vec![receiver.adapter.clone()], now);
	finding
		.connections
		.search
		.tick(now + Duration::from_secs(8));
	save(&finding, "projection-search")?;
	finding.connections.snapshot.as_mut().unwrap().rows.clear();
	finding.connections.search = projection::Search::Complete;
	save(&finding, "projection-empty")?;
	let _ = p.update(p.connections.activate(Target::Item(0)));
	save(&p, "projection-review")?;
	p.size = Size::new(560., 420.);
	save(&p, "projection-small")?;
	p.connections.review = None;
	let active = projection::Projection::new(receiver);
	active.set(projection::Stage::Live);
	p.connections.projection = Some(active);
	p.focus = Focus::Link(Target::Cancel);
	save(&p, "projection-live")?;
	Ok(())
}
