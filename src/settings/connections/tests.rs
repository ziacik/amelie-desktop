use super::*;

#[test]
#[ignore = "read-only check of the installed network service, no discovery or writes"]
fn observed_network() {
	let runtime = tokio::runtime::Builder::new_current_thread()
		.enable_all()
		.build()
		.unwrap();
	let (_, snapshot) = runtime.block_on(load(Page::Network, None)).unwrap();
	println!(
		"Network service read: {} rows, adapter {}",
		snapshot.rows.len(),
		snapshot.power.is_some()
	);
}

#[test]
fn no_edit_reaches_a_different_review_or_debug_output() {
	let mut s = examples::network();
	let choose = s.connections.activate(Target::Item(1));
	let _ = s.update(choose.clone());
	assert_eq!(s.focus, Focus::Link(Target::Secret));
	let confirm = s.connections.activate(Target::Confirm);
	let _ = s.update(confirm.clone());
	assert!(s.connections.review.is_some());
	let key = "test-fixture-pass";
	let secret = message(
		s.connections.id,
		Change::Edit(Secret(Arc::new(Zeroizing::new(key.into())))),
	);
	assert!(!format!("{secret:?}").contains(key));
	let _ = s.update(secret.clone());
	assert!(s.connections.review.as_ref().unwrap().valid());
	let _ = s.update(Message::Escape);
	assert!(s.connections.review.is_none());
	let _ = s.update(choose);
	assert!(s.connections.review.is_none());
	let _ = s.update(s.connections.activate(Target::Item(1)));
	let _ = s.update(secret);
	let _ = s.update(confirm);
	assert!(
		s.connections
			.review
			.as_ref()
			.unwrap()
			.secret
			.text()
			.is_empty()
	);
	let _ = s.update(Message::Page(crate::settings::OUTPUT));
	assert!(s.connections.review.is_none() && s.connections.snapshot.is_none());
}

#[test]
fn a_new_page_cannot_receive_an_old_refresh() {
	let mut s = examples::network();
	let old = message(
		s.connections.id,
		Change::Loaded(Box::new(Err(Failure::Unavailable))),
	);
	let _ = s.update(Message::Page(crate::settings::INPUT));
	let _ = s.update(Message::Page(Page::Network));
	let _ = s.update(old);
	assert!(s.connections.error.is_none());
	assert!(s.connections.reading.is_some());
}

#[test]
fn a_row_change_never_retargets_approval() {
	let mut s = examples::network();
	let _ = s.update(s.connections.activate(Target::Item(1)));
	let review = s.connections.review.as_ref().unwrap();
	let state = s.connections.snapshot.as_mut().unwrap();
	assert!(state.contains(&review.action));
	let row = &mut state.rows[1];
	row.action = state_action_replacement(&review.action);
	assert!(!state.contains(&review.action));
}

fn state_action_replacement(action: &Action) -> Option<Action> {
	let Action::Wifi(wifi::Command::Join(ap)) = action else {
		panic!()
	};
	let mut ap = ap.clone();
	ap.address = "changed".into();
	Some(Action::Wifi(wifi::Command::Join(ap)))
}

fn private_root() -> std::path::PathBuf {
	use std::env::var;
	let root = var("AMELIE_CONNECTIONS_TEST").unwrap();
	assert!(root.starts_with("/tmp/amelie-connections."));
	assert_eq!(root, var("XDG_RUNTIME_DIR").unwrap());
	assert_eq!(root, var("HOME").unwrap());
	let bus = var("DBUS_SYSTEM_BUS_ADDRESS").unwrap();
	assert_eq!(bus, var("DBUS_SESSION_BUS_ADDRESS").unwrap());
	assert_eq!(
		bus.split(',').next().unwrap(),
		format!("unix:path={root}/bus")
	);
	assert!(!bus.contains(';'));
	root.into()
}

#[test]
#[ignore = "scripts/test-connections.sh supplies both private services"]
fn private_services() {
	let root = private_root();
	let runtime = tokio::runtime::Builder::new_current_thread()
		.enable_all()
		.build()
		.unwrap();
	runtime.block_on(async {
		assert!(matches!(
			Service::connect("org.amelie.NoService").await,
			Err(Failure::Unavailable)
		));
		tokio::time::timeout(Duration::from_secs(14), test_network(&root))
			.await
			.unwrap();
		tokio::time::timeout(Duration::from_secs(14), test_bluetooth(&root))
			.await
			.unwrap();
	});
}

fn review(action: &Action, password: &str) -> Review {
	Review {
		action: action.clone(),
		name: String::new(),
		secret: Secret(Arc::new(Zeroizing::new(password.to_string()))),
	}
}

async fn test_network(root: &std::path::Path) {
	use std::fs;
	let (service, s) = load(Page::Network, None).await.unwrap();
	assert_eq!(
		s.rows.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(),
		["Doma", "Ateliér", "Knižnica", "Univerzita"]
	);
	assert!(s.rows[0].active && s.rows[3].action.is_none());
	assert!(!root.join("events").exists());
	let request = |r: Review| {
		let service = service.clone();
		async move { apply(Page::Network, service, r, None).await.map(|_| ()) }
	};
	let scan = s.scan.as_ref().unwrap();
	request(review(scan, "")).await.unwrap();
	let join = s.rows[1].action.as_ref().unwrap();
	assert_eq!(request(review(join, "short")).await, Err(Failure::Changed));
	fs::write(root.join("changed"), "").unwrap();
	assert_eq!(
		request(review(join, "abcdefgh")).await,
		Err(Failure::Changed)
	);
	fs::remove_file(root.join("changed")).unwrap();
	assert_eq!(
		fs::read_to_string(root.join("events")).unwrap(),
		"RequestScan\n"
	);
	fs::write(root.join("refuse"), "").unwrap();
	assert_eq!(
		request(review(join, "abcdefgh")).await,
		Err(Failure::Denied)
	);
	fs::remove_file(root.join("refuse")).unwrap();
	request(review(join, "abcdefgh")).await.unwrap();
	let current = wifi::read(&service).await.unwrap();
	assert_eq!(current.rows[0].name, "Ateliér");
	assert!(current.rows[0].active);
	request(review(current.rows[0].action.as_ref().unwrap(), ""))
		.await
		.unwrap();
	let disconnected = wifi::read(&service).await.unwrap();
	assert!(disconnected.rows.iter().all(|r| !r.active));
	let reconnect = disconnected.rows[0].action.as_ref().unwrap();
	assert!(matches!(
		reconnect,
		Action::Wifi(wifi::Command::Reconnect { .. })
	));
	request(review(reconnect, "")).await.unwrap();
	let open = s.rows[2].action.as_ref().unwrap();
	fs::write(root.join("auth-failed"), "").unwrap();
	assert_eq!(request(review(open, "")).await, Err(Failure::Failed));
	fs::remove_file(root.join("auth-failed")).unwrap();
	let power = &s.power.unwrap().1;
	request(review(power, "")).await.unwrap();
	let off = wifi::read(&service).await.unwrap();
	assert!(off.rows.is_empty() && off.scan.is_none());
	request(review(&off.power.unwrap().1, "")).await.unwrap();
	request(review(reconnect, "")).await.unwrap();
	fs::write(root.join("denied"), "").unwrap();
	assert!(matches!(wifi::read(&service).await, Err(Failure::Denied)));
	fs::remove_file(root.join("denied")).unwrap();
	let events = fs::read_to_string(root.join("events")).unwrap();
	assert_eq!(
		events,
		"RequestScan\njoin-protected\nDisconnect\nreconnect\njoin-open\nwifi-power\nwifi-power\nreconnect\n"
	);
}

#[test]
#[ignore = "read-only check of the installed Bluetooth service without discovery"]
fn observed_bluetooth() {
	let runtime = tokio::runtime::Builder::new_current_thread()
		.enable_all()
		.build()
		.unwrap();
	let (_, snapshot) = runtime.block_on(load(Page::Bluetooth, None)).unwrap();
	println!(
		"Bluetooth service read: {} rows, adapter {}",
		snapshot.rows.len(),
		snapshot.power.is_some()
	);
}

async fn test_bluetooth(root: &std::path::Path) {
	use std::fs;
	let page = Page::Bluetooth;
	let (service, s) = load(page, None).await.unwrap();
	let mut replaced = service.clone();
	replaced.owner = ":9.999".into();
	assert!(matches!(
		load(page, Some(replaced)).await,
		Err(Failure::Changed)
	));
	fs::write(root.join("denied"), "").unwrap();
	assert!(matches!(load(page, None).await, Err(Failure::Denied)));
	fs::remove_file(root.join("denied")).unwrap();
	assert_eq!(
		s.rows.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(),
		["Slúchadlá", "Myš", "Klávesnica"]
	);
	let run = |r: Review| apply(page, service.clone(), r, None);
	let Discovery::Bluetooth(scan) = run(review(s.scan.as_ref().unwrap(), ""))
		.await
		.unwrap()
		.unwrap()
	else {
		panic!("Expected a Bluetooth scan")
	};
	let found = bluetooth::read(&service).await.unwrap();
	assert_eq!(found.rows.len(), 4);
	assert!(found.summary.contains("Hľadám"));
	scan.stop().await.unwrap();
	let act = |s: &Snapshot, i: usize| review(s.rows[i].action.as_ref().unwrap(), "");
	let changed = run(act(&s, 0)).await;
	assert!(changed.is_ok());
	let after = bluetooth::read(&service).await.unwrap();
	assert!(after.rows.iter().all(|r| !r.active));
	let reconnect = after
		.rows
		.iter()
		.position(|r| r.name == "Slúchadlá")
		.unwrap();
	fs::write(root.join("refuse"), "").unwrap();
	assert!(matches!(
		run(act(&after, reconnect)).await,
		Err(Failure::Denied)
	));
	fs::remove_file(root.join("refuse")).unwrap();
	run(act(&after, reconnect)).await.unwrap();
	let Action::Bluetooth(bluetooth::Command::Device(device, bluetooth::Intent::Pair)) =
		act(&s, 2).action
	else {
		panic!()
	};
	fs::write(root.join("renamed"), "").unwrap();
	assert!(matches!(run(act(&s, 2)).await, Err(Failure::Changed)));
	fs::remove_file(root.join("renamed")).unwrap();
	assert!(matches!(run(act(&s, 2)).await, Err(Failure::Denied)));
	fs::write(root.join("wrong-device"), "").unwrap();
	let (_session, driver) = pairing::Session::start(device.clone());
	assert!(matches!(
		apply(page, service.clone(), act(&s, 2), Some(driver)).await,
		Err(Failure::Denied)
	));
	fs::remove_file(root.join("wrong-device")).unwrap();

	for confirm in [false, true] {
		let (mut session, driver) = pairing::Session::start(device.clone());
		let task = apply(page, service.clone(), act(&s, 2), Some(driver));
		let answer = async {
			while !session.refresh() {
				tokio::time::sleep(Duration::from_millis(12)).await;
			}
			let prompt = session.shown.clone().unwrap();
			assert!(matches!(prompt.kind, pairing::Kind::Compare(ref s) if s == "004321"));
			session.accept(prompt.serial + 1);
			assert!(session.shown.is_some());
			if confirm {
				session.accept(prompt.serial);
				session.accept(prompt.serial);
			} else {
				session.cancel();
			}
		};
		let (result, ()) = futures::join!(task, answer);
		if confirm {
			result.unwrap();
		} else {
			assert!(matches!(result, Err(Failure::Cancelled | Failure::Denied)));
			assert!(
				bluetooth::read(&service)
					.await
					.unwrap()
					.contains(&act(&s, 2).action)
			);
		}
	}
	let state = bluetooth::read(&service).await.unwrap();
	assert!(
		state
			.rows
			.iter()
			.any(|r| r.name == "Klávesnica" && r.tag == "Pripojiť")
	);
	run(review(&s.power.as_ref().unwrap().1, "")).await.unwrap();
	let off = bluetooth::read(&service).await.unwrap();
	assert!(off.rows.is_empty() && off.scan.is_none());
	run(review(&off.power.unwrap().1, "")).await.unwrap();
	run(act(&after, reconnect)).await.unwrap();
	fs::write(root.join("missing"), "").unwrap();
	let missing = bluetooth::read(&service).await.unwrap();
	assert!(missing.rows.is_empty() && missing.power.is_none());
	fs::remove_file(root.join("missing")).unwrap();

	let events = fs::read_to_string(root.join("events")).unwrap();
	assert_eq!(events.lines().filter(|v| *v == "pair-confirmed").count(), 1);
	assert_eq!(
		events.lines().filter(|v| *v == "UnregisterAgent").count(),
		3
	);
	assert!(!events.contains("4321"));
}

#[test]
fn a_fast_find_ack_is_not_a_completed_miracast_search() {
	use projection::Search;
	let (mut app, receiver) = examples::projection_example();
	let now = Instant::now();
	let m = &mut app.connections;
	let state = m.snapshot.as_mut().unwrap();
	state.rows.clear();
	m.search = Search::start(vec![receiver.adapter.clone()], now);
	assert!(!m.search.tick(now + Duration::from_millis(100)));
	m.search.observed(state);
	assert!(matches!(m.search, Search::Looking { seconds: 20, .. }));
	assert!(!m.order().contains(&Target::Scan));
	let _ = app.update(app.connections.activate(Target::Scan));
	assert!(app.connections.writing.is_none());

	let late = examples::projection_example()
		.0
		.connections
		.snapshot
		.unwrap();
	let m = &mut app.connections;
	assert!(!m.search.tick(now + Duration::from_millis(19_999)));
	m.search.observed(&late);
	m.snapshot = Some(late);
	assert!(matches!(m.search, Search::Looking { seconds: 1, .. }));
	assert!(m.order().contains(&Target::Item(0)));
	assert!(m.search.tick(now + Duration::from_secs(20)));
	assert!(matches!(m.search, Search::Refreshing));
	assert!(!m.order().contains(&Target::Scan));
	m.search.observed(m.snapshot.as_ref().unwrap());
	assert!(matches!(m.search, Search::Complete));
	assert!(m.order().contains(&Target::Scan));

	m.search = Search::start(vec![receiver.adapter.clone()], now);
	m.search.observed(&Snapshot::new("Wi-Fi vypnuté"));
	assert!(matches!(m.search, Search::Idle));
	m.search = Search::start(vec![receiver.adapter], now);
	m.leave();
	assert!(matches!(m.search, Search::Idle));
}

#[test]
#[ignore = "read only, prints feature flags and counts without initiating discovery or capture"]
fn observed_projection() {
	let runtime = tokio::runtime::Builder::new_current_thread()
		.enable_all()
		.build()
		.unwrap();
	let (_, snapshot) = runtime.block_on(load(Page::Projection, None)).unwrap();
	println!(
		"Miracast service read: {} receivers, ready to scan {}, empty-state {}",
		snapshot.rows.len(),
		snapshot.scan.is_some(),
		snapshot.empty
	);
}
