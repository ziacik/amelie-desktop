use super::*;
use amelie_actions::{Action, ActionError, Outcome};
use smithay::{
	backend::input::KeyState::{Pressed, Released},
	reexports::{
		wayland_protocols::xdg::shell::server::xdg_toplevel::State, wayland_server::ListeningSocket,
	},
};
use std::{
	process::{Child, Command},
	thread,
	time::{Duration, Instant},
};

struct TestClient(Child);

impl Drop for TestClient {
	fn drop(&mut self) {
		let _ = self.0.kill();
		let _ = self.0.wait();
	}
}

fn assert_active(desktop: &Desktop, id: WindowId) {
	let top = desktop.front_to_back().next().unwrap();
	assert_eq!(top.id, id);
	assert_eq!(desktop.hit((480., 300.).into()).unwrap().2, id);
	assert_eq!(
		desktop
			.seat
			.get_keyboard()
			.unwrap()
			.current_focus()
			.as_ref(),
		Some(top.surface.wl_surface())
	);
}

#[test]
#[ignore = "requires foot, exercised by scripts/test-compositor.sh"]
fn overlapping_clients() {
	let dir = tempfile::tempdir().unwrap();
	let path = dir.path().join("display");
	let socket = ListeningSocket::bind_absolute(path.clone()).unwrap();
	let mut display = Display::<Desktop>::new().unwrap();
	let mut desktop = new_desktop(display.handle()).unwrap();
	desktop.output.create_global::<Desktop>(&display.handle());
	desktop.configure_output(desktop.output.clone(), (960, 600).into());
	let mut wait = |desktop: &mut Desktop, count| {
		let start = Instant::now();
		while desktop.windows.len() != count {
			assert!(
				start.elapsed() < Duration::from_secs(10),
				"expected {count} mapped clients"
			);
			if let Some(stream) = socket.accept().unwrap() {
				display
					.handle()
					.insert_client(stream, Arc::new(ClientState::default()))
					.unwrap();
			}
			display.dispatch_clients(desktop).unwrap();
			display.flush_clients().unwrap();
			thread::sleep(Duration::from_millis(5));
		}
	};
	let launch = |name: &str, maximized| {
		let mut command = Command::new("foot");
		command
			.env_remove("WAYLAND_SOCKET")
			.env("WAYLAND_DISPLAY", &path)
			.args(["-c", "/dev/null", "-T", name]);
		if maximized {
			command.arg("-m");
		}
		TestClient(command.args(["sleep", "60"]).spawn().unwrap())
	};
	// Real xdg clients with the geometry of a maximized browser and a floating editor.
	let browser = launch("Browser", true);
	wait(&mut desktop, 1);
	let back = desktop.windows[0].id;
	assert!(
		desktop.windows[0]
			.surface
			.current_state()
			.states
			.contains(State::Maximized)
	);
	let editor = launch("Editor", false);
	wait(&mut desktop, 2);
	let front = desktop.windows[1].id;
	let select_editor = Action::ActivateWindow { window: front };
	let origin = desktop.origin(&desktop.windows[1]);
	assert_active(&desktop, front);
	desktop.motion((930., 300.).into(), 1);
	desktop.click();
	assert_active(&desktop, back);
	assert_eq!(desktop.origin(&desktop.windows[0]), origin);
	assert!(
		matches!(desktop.manual(select_editor), Ok(Outcome::Activated {window, raised: true}) if window == front)
	);
	assert_active(&desktop, front);
	assert!(matches!(
		desktop.manual(select_editor),
		Ok(Outcome::Activated { raised: false, .. })
	));

	let third = launch("Third", false);
	wait(&mut desktop, 3);
	let newest = desktop.windows[2].id;
	desktop.minimize(desktop.windows[2].surface.clone());
	assert_active(&desktop, front);
	assert_eq!(desktop.front_to_back().count(), 2);
	desktop
		.manual(Action::ActivateWindow { window: newest })
		.unwrap();
	assert_active(&desktop, newest);
	// XKB keycodes for left Alt, Tab and left Shift.
	let (alt, tab, shift) = (Keycode::new(64), Keycode::new(23), Keycode::new(50));
	desktop.key(alt, Pressed, 2);
	desktop.key(tab, Pressed, 3);
	desktop.key(tab, Released, 4);
	assert_active(&desktop, front);
	desktop.key(tab, Pressed, 5);
	desktop.key(tab, Released, 6);
	assert_active(&desktop, back);
	desktop.key(shift, Pressed, 7);
	desktop.key(tab, Pressed, 8);
	desktop.key(alt, Released, 9);
	desktop.key(tab, Released, 10);
	desktop.key(shift, Released, 11);
	assert_active(&desktop, front);
	assert!(desktop.consumed.is_empty());
	drop(editor);
	wait(&mut desktop, 2);
	assert_active(&desktop, back);
	assert!(matches!(
		desktop.manual(select_editor),
		Err(ActionError::StaleWindow)
	));
	desktop.host_focus(false);
	assert!(matches!(
		desktop.manual(Action::ActivateWindow { window: newest }),
		Err(ActionError::Denied)
	));
	desktop.host_focus(true);
	assert_active(&desktop, back);
	drop(browser);
	wait(&mut desktop, 1);
	assert_active(&desktop, newest);
	drop(third);
	wait(&mut desktop, 0);
	assert!(
		desktop
			.seat
			.get_keyboard()
			.unwrap()
			.current_focus()
			.is_none()
	);
}

fn settle(display: &mut Display<Desktop>, desktop: &mut Desktop) {
	let start = Instant::now();
	loop {
		display.flush_clients().unwrap();
		display.dispatch_clients(desktop).unwrap();
		let w = desktop.windows.last().unwrap();
		let state = w.surface.current_state();
		send_frames_surface_tree(
			w.surface.wl_surface(),
			&desktop.output,
			desktop.clock.now(),
			None,
			|_, _| Some(desktop.output.clone()),
		);
		if state.size == Some(w.bounds(desktop.size).size)
			&& state.states.contains(State::Maximized)
				== (w.placement == geometry::Placement::Maximized)
		{
			return;
		}
		assert!(
			start.elapsed() < Duration::from_secs(5),
			"client did not commit {:?}",
			w.bounds(desktop.size)
		);
		thread::sleep(Duration::from_millis(5));
	}
}

#[test]
#[ignore = "requires foot, exercised by scripts/test-compositor.sh"]
fn floating_client() {
	use geometry::Rect;
	use smithay::backend::input::ButtonState;

	let dir = tempfile::tempdir().unwrap();
	let path = dir.path().join("display");
	let socket = ListeningSocket::bind_absolute(path.clone()).unwrap();
	let mut display = Display::<Desktop>::new().unwrap();
	let handle = display.handle();
	let mut desktop = new_desktop(handle.clone()).unwrap();
	let original = desktop.output.create_global::<Desktop>(&handle);
	desktop.configure_output(desktop.output.clone(), (960, 600).into());
	let _terminal = TestClient(
		Command::new("foot")
			.env_remove("WAYLAND_SOCKET")
			.env("WAYLAND_DISPLAY", path)
			.args(["-c", "/dev/null", "-o", "csd.preferred=none", "sleep", "60"])
			.spawn()
			.unwrap(),
	);
	let start = Instant::now();
	while desktop.windows.is_empty() {
		assert!(start.elapsed() < Duration::from_secs(10));
		if let Some(stream) = socket.accept().unwrap() {
			handle
				.clone()
				.insert_client(stream, Arc::new(ClientState::default()))
				.unwrap();
		}
		display.dispatch_clients(&mut desktop).unwrap();
		display.flush_clients().unwrap();
		thread::sleep(Duration::from_millis(5));
	}
	let id = desktop.windows[0].id;
	let alt = Keycode::new(64);
	let super_key = Keycode::new(133); // XKB Super_L
	desktop.key(alt, Pressed, 1);
	desktop.motion((300., 200.).into(), 2);
	for button in [0x110, 0x111] {
		desktop.button(button, ButtonState::Pressed, 3);
		assert!(
			desktop.drag.is_none(),
			"Alt must leave the drag to the client"
		);
		desktop.button(button, ButtonState::Released, 4);
	}
	desktop.key(alt, Released, 5);
	let drag = |desktop: &mut Desktop, button, end: (f64, f64), preview| {
		desktop.key(super_key, Pressed, 1);
		desktop.motion((300., 200.).into(), 2);
		desktop.button(button, ButtonState::Pressed, 3);
		desktop.motion(end.into(), 4);
		assert_eq!(desktop.preview(), preview);
		desktop.button(button, ButtonState::Released, 5);
		desktop.key(super_key, Released, 6);
		assert!(desktop.preview().is_none());
	};
	let shortcut = |desktop: &mut Desktop, code| {
		desktop.key(alt, Pressed, 5);
		desktop.key(Keycode::new(code), Pressed, 6);
		desktop.key(Keycode::new(code), Released, 7);
		desktop.key(alt, Released, 8);
	};
	drag(&mut desktop, 0x110, (400., 270.), None);
	drag(&mut desktop, 0x111, (180., 150.), None);
	let saved = Rect::new((100, 70).into(), (600, 400).into());
	assert_eq!(desktop.windows[0].floating, saved);
	settle(&mut display, &mut desktop);
	for (point, loc, size) in [
		((200., 200.), (0, 0), (480, 600)),
		((560., 200.), (480, 0), (480, 600)),
		((300., 130.), (0, 0), (960, 300)),
		((300., 330.), (0, 300), (960, 300)),
	] {
		let target = Rect::new(loc.into(), size.into());
		drag(&mut desktop, 0x110, point, Some(target));
		settle(&mut display, &mut desktop);
		assert_eq!(desktop.windows[0].bounds(desktop.size), target);
		// A client can acknowledge the configure but still round to whole cells.
		let root = desktop.windows[0].surface.wl_surface();
		let actual =
			smithay::backend::renderer::utils::with_renderer_surface_state(root, |state| {
				state.surface_size()
			})
			.flatten();
		assert_eq!(actual, Some(target.size));
		assert_eq!(
			desktop
				.hit((loc.0 as f64 + 80., loc.1 as f64 + 80.).into())
				.unwrap()
				.2,
			id
		);
		shortcut(&mut desktop, 76); // F10
		settle(&mut display, &mut desktop);
		assert_eq!(desktop.windows[0].bounds(desktop.size), saved);
	}
	shortcut(&mut desktop, 76);
	settle(&mut display, &mut desktop);
	assert_eq!(
		desktop.windows[0].bounds(desktop.size),
		Rect::from_size(desktop.size)
	);
	shortcut(&mut desktop, 75); // F9
	assert!(desktop.hit((300., 200.).into()).is_none());
	assert!(
		desktop
			.seat
			.get_keyboard()
			.unwrap()
			.current_focus()
			.is_none()
	);
	shortcut(&mut desktop, 74); // F8
	assert_active(&desktop, id);
	shortcut(&mut desktop, 76);
	settle(&mut display, &mut desktop);
	assert_eq!(desktop.windows[0].bounds(desktop.size), saved);

	// Replace the nested wl_output with a smaller one while minimized.
	shortcut(&mut desktop, 75);
	let replacement = Output::new("Small".into(), desktop.output.physical_properties());
	replacement.create_global::<Desktop>(&handle);
	desktop.configure_output(replacement, (480, 320).into());
	handle.remove_global::<Desktop>(original);
	shortcut(&mut desktop, 74);
	settle(&mut display, &mut desktop);
	assert_eq!(
		desktop.windows[0].bounds(desktop.size),
		Rect::from_size(desktop.size)
	);
	assert_eq!(desktop.hit((40., 40.).into()).unwrap().2, id);
	assert_eq!(desktop.windows[0].floating, saved);
}

#[test]
#[ignore = "requires foot and the built shell, exercised by scripts/test-compositor.sh"]
fn panel_and_focus() {
	let dir = tempfile::tempdir().unwrap();
	let socket = ListeningSocket::bind_absolute(dir.path().join("display")).unwrap();
	let mut display = Display::<Desktop>::new().unwrap();
	let mut desktop = new_desktop(display.handle()).unwrap();
	desktop.output.create_global::<Desktop>(&display.handle());
	desktop.configure_output(desktop.output.clone(), (960, 600).into());
	let mut wait = |desktop: &mut Desktop, ready: &dyn Fn(&Desktop) -> bool| {
		let start = Instant::now();
		while !ready(desktop) {
			assert!(
				start.elapsed() < Duration::from_secs(20),
				"windows: {}, layers: {}",
				desktop.windows.len(),
				desktop.visible_layers.len()
			);
			if let Some(stream) = socket.accept().unwrap() {
				display
					.handle()
					.insert_client(stream, Arc::new(ClientState::default()))
					.unwrap();
			}
			display.dispatch_clients(desktop).unwrap();
			for (root, _) in desktop.scene() {
				send_frames_surface_tree(
					root,
					&desktop.output,
					desktop.clock.now(),
					None,
					|_, _| Some(desktop.output.clone()),
				);
			}
			display.flush_clients().unwrap();
			thread::sleep(Duration::from_millis(5));
		}
	};
	let launch = |app: &str, args: &[&str]| {
		TestClient(
			Command::new(app)
				.args(args)
				.env_remove("WAYLAND_SOCKET")
				.env("XDG_RUNTIME_DIR", dir.path())
				.env("WAYLAND_DISPLAY", "display")
				.env("ICED_BACKEND", "tiny-skia")
				.spawn()
				.unwrap(),
		)
	};
	let typed = dir.path().join("typed");
	let _terminal = launch(
		"foot",
		&[
			"-c",
			"/dev/null",
			"-m",
			"-o",
			"csd.preferred=none",
			"sh",
			"-c",
			"stty raw -echo; cat > \"$XDG_RUNTIME_DIR/typed\"",
		],
	);
	wait(&mut desktop, &|d| d.windows.len() == 1 && typed.exists());
	let id = desktop.windows[0].id;
	let shell = concat!(
		env!("CARGO_MANIFEST_DIR"),
		"/../target/debug/amelie-desktop"
	);
	let panel = launch(shell, &["panel"]);
	wait(&mut desktop, &|d| {
		d.visible_layers.len() == 1
			&& d.windows[0].surface.current_state().size == Some((960, 558).into())
	});
	assert_active(&desktop, id);
	assert_eq!(desktop.origin(&desktop.windows[0]).y, 42);
	assert!(desktop.hit((100., 20.).into()).is_none());
	let tap = |desktop: &mut Desktop, code| {
		desktop.key(Keycode::new(code), Pressed, 1);
		desktop.key(Keycode::new(code), Released, 2);
	};
	tap(&mut desktop, 38); // A
	wait(&mut desktop, &|_| std::fs::read(&typed).unwrap() == b"a");
	let mut focus = launch(shell, &["launcher"]);
	wait(&mut desktop, &|d| d.exclusive.is_some());
	let keyboard = desktop.seat.get_keyboard().unwrap();
	assert_eq!(keyboard.current_focus(), desktop.exclusive);
	assert_eq!(
		desktop.scene().next().unwrap().0,
		desktop.exclusive.as_ref().unwrap()
	);
	assert!(desktop.hit((480., 300.).into()).is_none());
	assert_eq!(desktop.area.size, (960, 558).into());
	desktop.host_focus(false);
	assert!(keyboard.current_focus().is_none());
	desktop.host_focus(true);
	assert_eq!(keyboard.current_focus(), desktop.exclusive);
	desktop.configure_output(desktop.output.clone(), (900, 540).into());
	wait(&mut desktop, &|d| {
		let map = smithay::desktop::layer_map_for_output(&d.output);
		map.layers().all(|l| {
			let height = if Some(l.wl_surface()) == d.exclusive.as_ref() {
				540
			} else {
				42
			};
			l.layer_surface().current_state().size == Some((900, height).into())
		})
	});
	assert_eq!(desktop.area.size, (900, 498).into());
	assert_eq!(keyboard.current_focus(), desktop.exclusive);
	tap(&mut desktop, 53); // X belongs to Focus
	tap(&mut desktop, 9); // Escape
	wait(&mut desktop, &|d| d.exclusive.is_none());
	assert!(focus.0.wait().unwrap().success());
	assert_eq!(desktop.visible_layers.len(), 1);
	assert_active(&desktop, id);
	tap(&mut desktop, 56); // B
	wait(&mut desktop, &|_| std::fs::read(&typed).unwrap().len() >= 2);
	assert_eq!(std::fs::read(&typed).unwrap(), b"ab");
	drop(panel);
	wait(&mut desktop, &|d| {
		d.visible_layers.is_empty() && d.windows[0].surface.current_state().size == Some(d.size)
	});
	assert_active(&desktop, id);
}

#[test]
fn actual_output_refresh_and_pointer_bounds() {
	let display = Display::<Desktop>::new().unwrap();
	let mut desktop = new_desktop(display.handle()).unwrap();
	let pointer = desktop.seat.get_pointer().unwrap();
	desktop.pointer_motion((40., 50.).into(), 1);
	assert_eq!(pointer.current_location(), (0., 0.).into());
	let mode = smithay::output::Mode {
		size: (1920, 1080).into(),
		refresh: 59_940,
	};
	desktop.set_output_mode(desktop.output.clone(), mode);
	assert_eq!(desktop.output.current_mode(), Some(mode));
	desktop.pointer_motion((0.25, 100.75).into(), 2);
	assert_eq!(pointer.current_location(), (0.25, 100.75).into());
	desktop.pointer_motion((-2., 2000.).into(), 3);
	assert_eq!(pointer.current_location(), (0., 1079.).into());
	desktop.pointer_motion((2000., -30.).into(), 4);
	assert_eq!(pointer.current_location(), (1919., 0.).into());
}
