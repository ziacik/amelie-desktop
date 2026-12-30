use super::*;
use amelie_actions::Action;
use std::env;

fn focus(server: &mut Server<()>) -> Result<TestClient> {
	let (channel, input) = UnixStream::pair()?;
	let client = TestClient(
		Command::new(Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/debug/amelie-desktop"))
			.arg("fixture")
			.env("ICED_BACKEND", "tiny-skia")
			.env("AMELIE_REDUCED_MOTION", "1")
			.stdin(OwnedFd::from(input))
			.spawn()?,
	);
	server.attach_focus(channel, client.0.id())?;
	wait(server, |d| {
		d.exclusive.is_some() && d.launcher.as_ref().is_some_and(|l| l.last.is_some())
	});
	Ok(client)
}

fn search_files(server: &mut Server<()>) -> Result<TestClient> {
	let focus = focus(server)?;
	for key in [57, 38, 30, 28, 31, 46, 30, 39] {
		chord(&mut server.state.desktop, &[key]);
	} // nautilus
	wait(server, |d| previews(d) == 1);
	Ok(focus)
}

#[test]
#[ignore = "scripts/test-nautilus.sh supplies a private bus and home"]
fn relaunch() -> Result<()> {
	let root = env::var("AMELIE_NAUTILUS_TEST")?;
	assert_eq!(root, env::var("HOME")?);
	assert_eq!(root, env::var("XDG_RUNTIME_DIR")?);
	let mut server = Server::bind((), Signals::new(&[])?, format!("{root}/display"))?;
	server
		.events
		.handle()
		.insert_source(Timer::immediate(), |_, _, _| {
			TimeoutAction::ToDuration(Duration::from_millis(12))
		})?;
	server.state.desktop.configure_nested((1400, 900).into(), 1);
	let closed = |d: &Desktop| d.launcher.is_none() && d.exclusive.is_none();
	let files = TestClient(
		Command::new("nautilus")
			.arg("--gapplication-service")
			.spawn()?,
	);
	let bus = zbus::blocking::Connection::session()?;
	let dbus = zbus::blocking::fdo::DBusProxy::new(&bus)?;
	let name = "org.gnome.Nautilus";
	wait(&mut server, |_| {
		dbus.name_has_owner(name.try_into().unwrap()).unwrap()
	});
	let _focus = focus(&mut server)?;
	chord(&mut server.state.desktop, &[67]);
	wait(&mut server, |d| closed(d) && d.windows.len() == 1);
	let d = &mut server.state.desktop;
	let id = d.windows[0].id;
	d.manual(Action::MinimizeWindow { window: id }).unwrap();
	assert!(d.windows[0].minimized);
	assert!(!d.reused_window(id, name, std::process::id()));
	assert!(!d.reused_window(id, "other", files.0.id()));
	assert!(d.reused_window(id, name, files.0.id()));
	let other = TestClient(
		Command::new("foot")
			.args(["-c", "/dev/null", "-T", "Other", "sleep", "120"])
			.spawn()?,
	);
	wait(&mut server, |d| d.windows.len() == 2);
	assert_ne!(server.state.desktop.front_to_back().next().unwrap().id, id);
	// A direct background activation cannot give itself focus.
	assert!(
		Command::new("gio")
			.args([
				"launch",
				"/usr/share/applications/org.gnome.Nautilus.desktop"
			])
			.status()?
			.success()
	);
	let _focus = focus(&mut server)?;
	assert!(server.state.desktop.windows[0].minimized);
	chord(&mut server.state.desktop, &[67]); // F1 activates the pinned app entry.
	wait(&mut server, closed);
	let d = &mut server.state.desktop;
	assert_eq!(d.windows.len(), 2);
	let top = d.front_to_back().next().unwrap();
	assert_eq!(top.id, id);
	assert_eq!(
		d.seat.get_keyboard().unwrap().current_focus().as_ref(),
		Some(top.surface.wl_surface())
	);
	assert!(!d.reused_window(id, name, files.0.id()));
	chord(d, &[37, 46]); // Ctrl+L
	chord(d, &[37, 38]); // Ctrl+A
	for key in [33, 27, 32, 32, 41, 36] {
		chord(d, &[key]);
	} // proof, Enter
	let mut renderer = capture::renderer()?;
	wait(&mut server, |d| {
		d.front_to_back()
			.next()
			.is_some_and(|w| w.id == id && w.label() == "proof")
	});
	drop(other);
	wait(&mut server, |d| d.windows.len() == 1);
	let d = &mut server.state.desktop;
	capture::frame(d, &mut renderer, "nautilus-reopened.png")?;
	assert_eq!(d.windows[0].label(), "proof");
	d.manual(Action::MinimizeWindow { window: id }).unwrap();
	let _focus = search_files(&mut server)?;
	chord(&mut server.state.desktop, &[116]); // Down to the app row.
	chord(&mut server.state.desktop, &[36]);
	wait(&mut server, closed);
	let d = &mut server.state.desktop;
	assert_eq!(d.windows.len(), 1);
	assert_eq!(d.front_to_back().next().unwrap().id, id);
	d.manual(Action::MinimizeWindow { window: id }).unwrap();
	let _focus = search_files(&mut server)?;
	chord(&mut server.state.desktop, &[36]); // Select the live window card.
	wait(&mut server, closed);
	let d = &mut server.state.desktop;
	assert_eq!(d.windows.len(), 1);
	assert_eq!(d.windows[0].id, id);
	assert!(!d.windows[0].minimized);
	assert_eq!(
		d.seat.get_keyboard().unwrap().current_focus().as_ref(),
		Some(d.windows[0].surface.wl_surface())
	);
	d.manual(Action::MinimizeWindow { window: id }).unwrap();
	let _focus = focus(&mut server)?;
	chord(&mut server.state.desktop, &[37, 57]); // Ctrl+N, explicitly new.
	wait(&mut server, |d| closed(d) && d.windows.len() == 2);
	let d = &server.state.desktop;
	assert!(d.windows.iter().any(|w| w.id == id && w.minimized));
	assert_ne!(d.front_to_back().next().unwrap().id, id);
	assert!(!d.reused_window(id, name, files.0.id()));
	Ok(())
}
