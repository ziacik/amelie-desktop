#[cfg(feature = "standalone")]
mod nautilus;
mod pins;
mod proposals;
#[cfg(feature = "standalone")]
mod recent;
use super::*;
use crate::{
	Result, send_frames,
	tests::{TestClient, capture, chord},
};
use calloop::{
	signals::Signals,
	timer::{TimeoutAction, Timer},
};
use smithay::backend::input::ButtonState;
use std::{
	fs,
	path::Path,
	time::{Duration, Instant},
};

#[track_caller]
fn wait(server: &mut Server<()>, mut ready: impl FnMut(&Desktop) -> bool) {
	let start = Instant::now();
	loop {
		server.dispatch().unwrap();
		let d = &server.state.desktop;
		send_frames(d, &d.screens[0]);
		if ready(d) {
			return;
		}
		assert!(
			start.elapsed() < Duration::from_secs(20),
			"windows {}, layers {}, previews {}, published {:?}",
			d.windows.len(),
			d.visible_layers.len(),
			previews(d),
			d.launcher
				.as_ref()
				.and_then(|l| l.last.as_ref())
				.map(Vec::len)
		);
	}
}

fn previews(d: &Desktop) -> usize {
	d.launcher.as_ref().map_or(0, |l| l.thumbnails.len())
}

fn open_focus(root: &Path, server: &mut Server<()>) -> Result<TestClient> {
	let (channel, input) = UnixStream::pair()?;
	let client = TestClient(
		Command::new(Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/debug/amelie-desktop"))
			.arg("fixture")
			.env_remove("WAYLAND_SOCKET")
			.env("XDG_RUNTIME_DIR", root)
			.env("XDG_DATA_HOME", root)
			.env("XDG_DATA_DIRS", root)
			.env("XDG_STATE_HOME", root)
			.env("XDG_CONFIG_HOME", root)
			.env("WAYLAND_DISPLAY", "display")
			.env("ICED_BACKEND", "tiny-skia")
			.env("AMELIE_REDUCED_MOTION", "1")
			.stdin(OwnedFd::from(input))
			.spawn()?,
	);
	server.attach_focus(channel, client.0.id())?;
	wait(server, |d| d.exclusive.is_some());
	Ok(client)
}

#[test]
#[ignore = "requires built shell, foot and surfaceless EGL"]
fn local_focus_search() -> Result<()> {
	let dir = tempfile::tempdir()?;
	let root = dir.path();
	let display = root.join("display");
	let mut server = Server::bind((), Signals::new(&[])?, display.display().to_string())?;
	server
		.events
		.handle()
		.insert_source(Timer::immediate(), |_, _, _| {
			TimeoutAction::ToDuration(Duration::from_millis(10))
		})?;
	server
		.state
		.desktop
		.configure_nested((1920, 1080).into(), 1);
	server
		.state
		.desktop
		.switcher
		.as_mut()
		.unwrap()
		.private
		.clear();
	let terminal = |color: &str| {
		TestClient(
			Command::new("foot")
				.env_remove("WAYLAND_SOCKET")
				.env("WAYLAND_DISPLAY", &display)
				.args([
					"-c",
					"/dev/null",
					"-a",
					"firefox",
					"-T",
					"Inbox",
					"sh",
					"-c",
					r#"printf '\033]11;#%s\007\033[2J\033[3;5HInbox\n' "$1"; exec sleep 120"#,
					"sh",
					color,
				])
				.spawn()
				.unwrap(),
		)
	};
	let first = terminal("1856a0");
	wait(&mut server, |d| d.windows.len() == 1);
	let first_id = server.state.desktop.windows[0].id;
	let _second = terminal("b65618");
	wait(&mut server, |d| d.windows.len() == 2);
	fs::create_dir(root.join("applications"))?;
	fs::write(
		root.join("applications/firefox.desktop"),
		format!(
			"[Desktop Entry]\nType=Application\nName=Firefox\nExec=/usr/bin/touch {0}/launch\nActions=new-window;\n[Desktop Action new-window]\nName=New window\nExec=/usr/bin/touch {0}/new\n",
			root.display()
		),
	)?;
	let open = |server: &mut Server<()>| open_focus(root, server);
	let search = |server: &mut Server<()>| -> Result<TestClient> {
		let client = open(server)?;
		for key in [41, 31, 27, 26] {
			chord(&mut server.state.desktop, &[key]);
		}
		wait(server, |d| previews(d) == 2);
		Ok(client)
	};
	let _focus = search(&mut server)?;
	let mut renderer = capture::renderer()?;
	let pixels = capture::frame(&server.state.desktop, &mut renderer, "focus-windows.png")?;
	let pixel = |x: usize, y: usize| &pixels[(y * 1920 + x) * 4..][..3];
	assert_eq!(pixel(765, 500), [182, 86, 24]);
	assert_eq!(pixel(1155, 500), [24, 86, 160]);
	assert_eq!(pixel(765, 389), [117, 239, 208]);
	let d = &mut server.state.desktop;
	// Even a previously submitted slot must obey the current privacy policy.
	d.switcher.as_mut().unwrap().private = "firefox".into();
	let hidden = capture::frame(d, &mut renderer, "focus-private.png")?;
	assert_eq!(&hidden[(500 * 1920 + 765) * 4..][..3], [37, 65, 74]);
	assert_eq!(&hidden[(500 * 1920 + 1155) * 4..][..3], [27, 51, 60]);
	d.switcher.as_mut().unwrap().private.clear();
	d.pointer_motion((1155., 500.).into(), 1);
	d.button(0x110, ButtonState::Pressed, 2);
	d.button(0x110, ButtonState::Released, 3);
	let closed = |d: &Desktop| d.launcher.is_none() && d.exclusive.is_none();
	wait(&mut server, closed);
	let d = &server.state.desktop;
	assert_eq!(d.windows.last().unwrap().id, first_id);
	assert_eq!(
		d.seat.get_keyboard().unwrap().current_focus().as_ref(),
		Some(d.windows.last().unwrap().surface.wl_surface())
	);
	assert!(!root.join("launch").exists());

	let _focus = search(&mut server)?;
	let original = server
		.state
		.desktop
		.launcher
		.as_ref()
		.unwrap()
		.thumbnails
		.clone();
	chord(&mut server.state.desktop, &[23]); // Tab
	// Attaching hides the app row and shortens the viewport. Wait for the
	// shell to present that layout before adding a third matching window.
	wait(&mut server, |d| {
		d.launcher.as_ref().is_some_and(|l| {
			l.thumbnails.len() == 2 && l.thumbnails[0].clip_bottom < original[0].clip_bottom
		})
	});
	let _third = terminal("14aa28");
	wait(&mut server, |d| {
		d.launcher
			.as_ref()
			.and_then(|l| l.last.as_ref())
			.is_some_and(|w| w.len() == 3)
	});
	let attached = capture::frame(&server.state.desktop, &mut renderer, "focus-attached.png")?;
	let slots = &server.state.desktop.launcher.as_ref().unwrap().thumbnails;
	assert!(
		slots
			.iter()
			.map(|s| s.handle)
			.eq(original.iter().map(|s| s.handle))
	);
	// The selection chip is in the single field, above the results.
	assert_eq!(&attached[(260 * 1920 + 610) * 4..][..3], [37, 65, 74]);
	drop(first);
	wait(&mut server, |d| d.windows.len() == 2 && previews(d) == 0);
	let stale = capture::frame(&server.state.desktop, &mut renderer, "focus-stale.png")?;
	assert!(
		stale
			.as_chunks::<4>()
			.0
			.iter()
			.any(|p| p[..3] == [255, 171, 163])
	);
	chord(&mut server.state.desktop, &[22]); // Backspace
	wait(&mut server, |d| previews(d) == 2);
	chord(&mut server.state.desktop, &[37, 57]); // Ctrl+N
	wait(&mut server, |d| closed(d) && root.join("new").exists());
	assert!(!root.join("launch").exists());
	let _focus = search(&mut server)?;
	let d = &mut server.state.desktop;
	let second = d.launcher.as_ref().unwrap().thumbnails[1].handle;
	d.configure_nested((540, 480).into(), 1);
	wait(&mut server, |d| previews(d) == 1);
	chord(&mut server.state.desktop, &[116]); // Down to the second, stacked card.
	wait(&mut server, |d| {
		d.launcher
			.as_ref()
			.is_some_and(|l| l.thumbnails.len() == 1 && l.thumbnails[0].handle == second)
	});
	let compact = capture::frame(&server.state.desktop, &mut renderer, "focus-small.png")?;
	assert_eq!(&compact[(295 * 540 + 270) * 4..][..3], [182, 86, 24]);
	assert_eq!(&compact[(252 * 540 + 270) * 4..][..3], [117, 239, 208]);
	// Scrolling the results must not darken the stationary query icon.
	assert_eq!(&compact[(132 * 540 + 42) * 4..][..3], [117, 239, 208]);
	chord(&mut server.state.desktop, &[116]); // Down to the separate app row.
	chord(&mut server.state.desktop, &[36]);
	wait(&mut server, |d| closed(d) && root.join("launch").exists());
	// A localized-only Keywords field used to drop this app both at search
	// time and during the final lookup before GIO started the desktop file.
	fs::write(
		root.join("applications/org.test.store.desktop"),
		format!(
			"[Desktop Entry]\nType=Application\nName=Software\nKeywords[sk]=Obchod;\nStartupWMClass=test-store\nExec=/usr/bin/touch {}/store\n",
			root.display()
		),
	)?;
	let _focus = open(&mut server)?;
	for key in [28, 26, 39, 28, 20, 39, 28, 32, 27, 26, 36] {
		chord(&mut server.state.desktop, &[key]);
	} // test-store, Enter
	wait(&mut server, |d| closed(d) && root.join("store").exists());
	Ok(())
}
