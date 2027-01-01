use super::*;
use std::path::Path;

fn pixels(d: &Desktop, renderer: &mut GlesRenderer, x: i32, y: i32, w: i32, h: i32) -> usize {
	accent(
		&d.read_monitor(renderer, Rect::new((x, y).into(), (w, h).into()))
			.unwrap(),
	)
}

fn key(server: &mut Server<()>, code: u32) {
	chord(&mut server.state.desktop, &[code]);
}

fn network_ready(server: &mut Server<()>, renderer: &mut GlesRenderer) {
	wait(server, |d| pixels(d, renderer, 995, 387, 118, 45) > 10);
}

#[test]
#[ignore = "scripts/test-connections.sh provides synthetic networks on a private D-Bus"]
fn connection_pages() -> Result<()> {
	let root = env::var("AMELIE_CONNECTIONS_TEST")?;
	assert!(root.starts_with("/tmp/amelie-connections."));
	assert_eq!(root, env::var("XDG_RUNTIME_DIR")?);
	assert_eq!(root, env::var("HOME")?);
	let bus = env::var("DBUS_SYSTEM_BUS_ADDRESS")?;
	assert_eq!(bus, env::var("DBUS_SESSION_BUS_ADDRESS")?);
	assert!(bus.starts_with(&format!("unix:path={root}/bus")) && !bus.contains(';'));
	let events = || fs::read_to_string(Path::new(&root).join("events")).unwrap();
	let mut server = Server::bind((), Signals::new(&[])?, "amelie-connection-test".into())?;
	server
		.events
		.handle()
		.insert_source(Timer::immediate(), |_, _, _| {
			TimeoutAction::ToDuration(Duration::from_millis(12))
		})?;
	let d = &mut server.state.desktop;
	d.focus_mode = Some("smithay-focus");
	d.configure_nested((1440, 900).into(), 1);
	let mut renderer = capture::renderer()?;
	server.launch_panel()?;
	wait(&mut server, |d| !d.visible_layers.is_empty());
	settle(&mut server, 250);
	click(&mut server.state.desktop, 354., 43.);
	wait(&mut server, |d| {
		d.windows.len() == 1 && d.panel_title.contains("Nastavenia")
	});
	assert_eq!(
		server
			.state
			.desktop
			.origin(&server.state.desktop.windows[0]),
		(300, 214).into()
	);
	key(&mut server, 116);
	key(&mut server, 116);
	key(&mut server, 36);
	network_ready(&mut server, &mut renderer);
	capture::frame(&server.state.desktop, &mut renderer, "network-observed.png")?;
	// Pointer review of the current network and cancellation must not disconnect it.
	click(&mut server.state.desktop, 666., 408.);
	wait(&mut server, |d| {
		pixels(d, &mut renderer, 540, 687, 570, 47) > 300
	});
	key(&mut server, 9);
	network_ready(&mut server, &mut renderer);
	assert!(events().is_empty());
	for keycode in [23, 23, 23, 116, 36] {
		key(&mut server, keycode);
	}
	wait(&mut server, |d| {
		pixels(d, &mut renderer, 531, 415, 592, 154) > 550
	});
	assert!(events().is_empty());
	for code in [38, 56, 54, 40, 26, 41, 42, 43] {
		key(&mut server, code);
	}
	wait(&mut server, |d| {
		pixels(d, &mut renderer, 875, 693, 210, 28) > 3200
	});
	capture::frame(&server.state.desktop, &mut renderer, "network-password.png")?;
	assert!(events().is_empty());
	key(&mut server, 36);
	wait(&mut server, |_| events().contains("join-protected"));
	network_ready(&mut server, &mut renderer);
	capture::frame(
		&server.state.desktop,
		&mut renderer,
		"network-connected.png",
	)?;
	assert_eq!(events(), "join-protected\n");
	// The new device appears only during our own discovery session.
	click(&mut server.state.desktop, 385., 476.);
	wait(&mut server, |d| {
		pixels(d, &mut renderer, 316, 456, 178, 46) > 250
			&& pixels(d, &mut renderer, 995, 387, 118, 45) > 10
	});
	click(&mut server.state.desktop, 1030., 350.);
	wait(&mut server, |_| events().contains("StartDiscovery"));
	network_ready(&mut server, &mut renderer);
	capture::frame(
		&server.state.desktop,
		&mut renderer,
		"bluetooth-discovery.png",
	)?;
	// Opening a device doesn't start pairing. A second confirmation
	// compares the BlueZ challenge before the fake device accepts.
	click(&mut server.state.desktop, 666., 563.);
	wait(&mut server, |d| {
		pixels(d, &mut renderer, 840, 683, 279, 54) > 460
	});
	assert!(!events().contains("Pair"));
	key(&mut server, 36);
	wait(&mut server, |_| events().contains("Pair"));
	wait(&mut server, |d| {
		pixels(d, &mut renderer, 875, 693, 210, 28) > 3200
			&& pixels(d, &mut renderer, 531, 377, 180, 90) > 60
	});
	capture::frame(
		&server.state.desktop,
		&mut renderer,
		"bluetooth-confirm.png",
	)?;
	assert!(!events().contains("pair-confirmed"));
	key(&mut server, 9);
	wait(&mut server, |_| events().contains("UnregisterAgent"));
	network_ready(&mut server, &mut renderer);
	assert!(!events().contains("pair-confirmed"));
	click(&mut server.state.desktop, 666., 563.);
	wait(&mut server, |d| {
		pixels(d, &mut renderer, 840, 683, 279, 54) > 460
	});
	click(&mut server.state.desktop, 956., 708.);
	wait(&mut server, |_| {
		events().lines().filter(|v| *v == "Pair").count() == 2
	});
	// Leave the primary button before checking its resting colour.
	server.state.desktop.pointer_motion((200., 580.).into(), 5);
	wait(&mut server, |d| {
		pixels(d, &mut renderer, 875, 693, 210, 28) > 3200
			&& pixels(d, &mut renderer, 531, 377, 180, 90) > 60
	});
	key(&mut server, 23);
	key(&mut server, 36);
	wait(&mut server, |_| events().contains("pair-confirmed"));
	network_ready(&mut server, &mut renderer);
	capture::frame(&server.state.desktop, &mut renderer, "bluetooth-paired.png")?;
	click(&mut server.state.desktop, 1030., 350.);
	wait(&mut server, |_| events().contains("StopDiscovery"));
	assert_eq!(
		events().lines().filter(|v| *v == "pair-confirmed").count(),
		1
	);
	// The separate profile service acknowledges a change before applying it.
	let active = |d: &Desktop, renderer: &mut GlesRenderer, index: i32| {
		pixels(d, renderer, 1040, 420 + 52 * index, 78, 28) > 18
	};
	let mode = |value| fs::write(Path::new(&root).join("power-mode"), value).unwrap();
	click(&mut server.state.desktop, 385., 584.);
	wait(&mut server, |d| active(d, &mut renderer, 1));
	key(&mut server, 23);
	key(&mut server, 116);
	settle(&mut server, 140);
	capture::frame(&server.state.desktop, &mut renderer, "power-browse.png")?;
	assert!(!events().contains("requested-"));
	assert!(active(&server.state.desktop, &mut renderer, 1));
	key(&mut server, 36);
	wait(&mut server, |d| {
		events().contains("active-performance") && active(d, &mut renderer, 2)
	});
	assert!(!active(&server.state.desktop, &mut renderer, 1));
	mode("denied");
	click(&mut server.state.desktop, 620., 434.);
	wait(&mut server, |d| {
		events().contains("requested-power-saver")
			&& d.read_monitor(
				&mut renderer,
				Rect::new((533, 688).into(), (520, 60).into()),
			)
			.unwrap()
			.as_chunks::<4>()
			.0
			.iter()
			.filter(|p| p[0..3] == [255, 171, 163])
			.count()
				> 25
	});
	assert!(active(&server.state.desktop, &mut renderer, 2));
	capture::frame(&server.state.desktop, &mut renderer, "power-refused.png")?;
	mode("external");
	wait(&mut server, |d| active(d, &mut renderer, 1));
	mode("");
	click(&mut server.state.desktop, 620., 434.);
	wait(&mut server, |d| {
		events().contains("active-power-saver") && active(d, &mut renderer, 0)
	});
	capture::frame(&server.state.desktop, &mut renderer, "power-saver.png")?;
	click(&mut server.state.desktop, 1100., 259.);
	wait(&mut server, |d| d.windows.is_empty());
	server
		.state
		.desktop
		.panel_channel
		.take()
		.unwrap()
		.shutdown(std::net::Shutdown::Write)?;
	wait(&mut server, |d| d.panel_pid.is_none());
	Ok(())
}
