use super::*;

#[test]
#[ignore = "read only, report actual profile support without switching profiles"]
fn observed_power() {
	let runtime = tokio::runtime::Builder::new_current_thread()
		.enable_all()
		.build()
		.unwrap();
	let supply = Supply::read(Path::new("/sys/class/power_supply"));
	let list = runtime.block_on(profiles::observe()).unwrap();
	println!(
		"Power service read: {} options, active {}, battery {}, charger {:?}",
		list.choices.len(),
		list.active.name(),
		supply.label(),
		supply.connected
	);
}

#[test]
fn charger_and_system_battery_are_independent() {
	let temp = tempfile::tempdir().unwrap();
	let root = temp.path();
	let battery = root.join("BAT0");
	let ac = root.join("AC");
	let other = root.join("USB");
	let read = || Supply::read(root);
	assert_eq!(read(), Supply::default());
	fs::create_dir(&ac).unwrap();
	fs::write(ac.join("type"), "Mains\n").unwrap();
	fs::write(ac.join("online"), "1").unwrap();
	assert_eq!(read().connected, Some(true));
	assert_eq!(read().label(), "Batéria sa nenašla");
	fs::create_dir(&battery).unwrap();
	fs::write(battery.join("type"), "Battery").unwrap();
	fs::write(battery.join("status"), "Charging").unwrap();
	fs::write(battery.join("capacity"), "76").unwrap();
	assert_eq!(read().label(), "76 %  ·  Nabíja sa");
	fs::write(battery.join("status"), "Not charging").unwrap();
	assert_eq!(read().label(), "76 %  ·  Nenabíja sa");
	assert_eq!(read().connected, Some(true));
	fs::write(ac.join("online"), "0").unwrap();
	fs::write(battery.join("status"), "Discharging").unwrap();
	fs::write(battery.join("capacity"), "14").unwrap();
	assert_eq!(read().label(), "14 %  ·  Slabá batéria");
	fs::create_dir(&other).unwrap();
	fs::write(other.join("type"), "USB_PD").unwrap();
	fs::write(other.join("online"), "1").unwrap();
	fs::write(other.join("scope"), "Device").unwrap();
	assert_eq!(read().connected, Some(false));
	fs::write(other.join("scope"), "System").unwrap();
	assert_eq!(read().connected, Some(true));
	fs::write(battery.join("present"), "0").unwrap();
	assert!(read().battery.is_none());
}

#[test]
fn navigation_rejection_and_old_page_replies_keep_the_observed_choice() {
	let mut s = examples().remove(0).1;
	s.focus = Target::Page(Page::Power);
	let _ = s.update(Message::Tab(false));
	assert_eq!(s.focus, Target::Profile(Profile::Balanced));
	let _ = s.update(Message::Key(Named::ArrowDown, false));
	assert_eq!(s.focus, Target::Profile(Profile::Performance));
	let _ = s.update(Message::Key(Named::Enter, true));
	assert!(s.power.writing.is_none());
	let list = s.power.list.clone().unwrap();
	let active = || Box::new(Ok(list.clone()));
	let stale = s.power.choose(Profile::Performance);
	let _ = s.update(Message::Key(Named::Enter, false));
	assert_eq!(s.power.writing, Some(Profile::Performance));
	assert_eq!(s.power.selected(), Some(Profile::Balanced));
	let supply = s.power.supply.unwrap();
	let id = s.power.id;
	let _ = s.update(Message::Power(Event::Loaded(
		id,
		supply,
		active(),
		Some(Failure::Denied),
	)));
	assert!(s.power.hint().0.contains("zamietol"));
	let _ = s.update(stale);
	assert!(s.power.writing.is_none());
	assert_eq!(s.power.selected(), Some(Profile::Balanced));
	let mut changed = list.clone();
	changed.choices.pop();
	let _ = s.update(Message::Power(Event::Loaded(
		id,
		supply,
		Box::new(Ok(changed)),
		None,
	)));
	assert_eq!(s.focus, Target::Page(Page::Power));
	let _ = s.update(Message::Page(Page::Network));
	let _ = s.update(Message::Page(Page::Power));
	let _ = s.update(Message::Power(Event::Loaded(id, supply, active(), None)));
	assert!(s.power.list.is_none());
	let _ = s.update(Message::Power(Event::Loaded(
		s.power.id,
		supply,
		Box::new(Err(Failure::Unavailable)),
		None,
	)));
	assert_eq!(s.power.supply, Some(supply));
	assert!(s.power.hint().0.contains("power-profiles-daemon"));
	assert_eq!(s.tab(false), Target::Close);
}

#[test]
#[ignore = "scripts/test-connections.sh supplies a private profile service"]
fn private_profiles() {
	let dir = std::env::var("AMELIE_CONNECTIONS_TEST").unwrap();
	let bus = std::env::var("DBUS_SYSTEM_BUS_ADDRESS").unwrap();
	assert!(dir.starts_with("/tmp/amelie-connections."));
	assert_eq!(dir, std::env::var("HOME").unwrap());
	assert!(bus.starts_with(&format!("unix:path={dir}/bus")) && !bus.contains(';'));
	assert_eq!(bus, std::env::var("DBUS_SESSION_BUS_ADDRESS").unwrap());
	let root = Path::new(&dir);
	let mode = |value| fs::write(root.join("power-mode"), value).unwrap();
	let events = || fs::read_to_string(root.join("events")).unwrap();
	let runtime = tokio::runtime::Builder::new_current_thread()
		.enable_all()
		.build()
		.unwrap();
	runtime.block_on(async {
		let service = |name: &str| {
			let request = root.join("power-name");
			let pending = root.join("power-name.tmp");
			fs::write(&pending, name).unwrap();
			fs::rename(&pending, &request).unwrap();
			let expected = if name.is_empty() { "absent" } else { name };
			let start = Instant::now();
			while fs::read_to_string(root.join("power-ready")).as_deref().ok() != Some(expected) {
				assert!(start.elapsed() < Duration::from_secs(4));
				std::thread::sleep(Duration::from_millis(15));
			}
		};
		service("");
		assert_eq!(profiles::observe().await, Err(Failure::Unavailable));
		service("net.hadess.PowerProfiles");
		let legacy = profiles::observe().await.unwrap();
		assert_eq!(legacy.api, profiles::LEGACY);
		service("org.freedesktop.UPower.PowerProfiles");
		assert!(
			profiles::switch(&legacy, Profile::Performance)
				.await
				.is_err()
		);
		let first = profiles::observe().await.unwrap();
		assert_eq!(first.api, profiles::CURRENT);
		assert_eq!(first.active, Profile::Balanced);
		assert_eq!(first.choices, Profile::ALL);
		let prior = events();
		mode("short");
		assert_eq!(profiles::observe().await.unwrap().choices.len(), 2);
		assert_eq!(
			profiles::switch(&first, Profile::Performance).await,
			Err(Failure::Changed)
		);
		mode("inhibited");
		let blocked = profiles::observe().await.unwrap();
		assert!(!blocked.enabled(Profile::Performance));
		assert_eq!(
			profiles::switch(&blocked, Profile::Performance).await,
			Err(Failure::Changed)
		);
		mode("held");
		assert!(profiles::observe().await.unwrap().held);
		assert_eq!(
			profiles::switch(&first, Profile::Saver).await,
			Err(Failure::Changed)
		);
		mode("");
		let mut other = first.clone();
		other.owner = ":9.99".into();
		assert_eq!(
			profiles::switch(&other, Profile::Saver).await,
			Err(Failure::Changed)
		);
		assert_eq!(prior, events());
		mode("denied");
		let (state, failure) = profiles::sample(Some((first.clone(), Profile::Saver))).await;
		assert_eq!(failure, Some(Failure::Denied));
		assert_eq!(state.as_ref().unwrap(), &first);
		mode("ignored");
		let (state, failure) = profiles::sample(Some((first.clone(), Profile::Performance))).await;
		assert_eq!(failure, Some(Failure::Timeout));
		assert_eq!(state.as_ref().unwrap(), &first);
		mode("");
		let performance = profiles::switch(&first, Profile::Performance)
			.await
			.unwrap();
		assert_eq!(performance.active, Profile::Performance);
		assert!(events().contains("active-performance"));
		mode("hot");
		assert_eq!(
			profiles::observe().await.unwrap().status,
			Status::Temperature
		);
		mode("external");
		assert_eq!(profiles::observe().await.unwrap(), first);
		mode("");
	});
}
