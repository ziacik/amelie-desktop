pub(super) mod capture;
mod native;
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

pub(super) struct TestClient(pub(super) Child);

impl Drop for TestClient {
	fn drop(&mut self) {
		let _ = self.0.kill();
		let _ = self.0.wait();
	}
}

pub(super) fn dialog_client(
	dir: &std::path::Path,
	display: impl AsRef<std::ffi::OsStr>,
) -> TestClient {
	TestClient(
		Command::new("/usr/bin/python3")
			.arg(concat!(
				env!("CARGO_MANIFEST_DIR"),
				"/../scripts/dialog-probe.py"
			))
			.arg("--test")
			.current_dir(dir)
			.env_remove("WAYLAND_SOCKET")
			.env("XDG_RUNTIME_DIR", dir)
			.env("HOME", dir)
			.env("GSETTINGS_BACKEND", "memory")
			.env("GIO_USE_VFS", "local")
			.env("WAYLAND_DISPLAY", display)
			.env("GDK_BACKEND", "wayland")
			.spawn()
			.unwrap(),
	)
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
	desktop.configure_nested((960, 600).into(), 1);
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
		matches!(desktop.manual(select_editor.clone()), Ok(Outcome::Activated {window, raised: true}) if window == front)
	);
	assert_active(&desktop, front);
	assert!(matches!(
		desktop.manual(select_editor.clone()),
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
	assert_active(&desktop, newest);
	desktop.key(tab, Pressed, 5);
	desktop.key(tab, Released, 6);
	assert_active(&desktop, newest);
	desktop.key(shift, Pressed, 7);
	desktop.key(tab, Pressed, 8);
	desktop.key(alt, Released, 9);
	desktop.key(tab, Released, 10);
	desktop.key(shift, Released, 11);
	assert_active(&desktop, front);
	assert!(desktop.consumed.is_empty());
	let f4 = Keycode::new(70);
	desktop.key(alt, Pressed, 12);
	desktop.key(f4, Pressed, 13);
	wait(&mut desktop, 2);
	assert_active(&desktop, newest);
	// A held F4 must not close the newly focused terminal.
	desktop.key(f4, Pressed, 14);
	desktop.key(alt, Released, 15);
	desktop.key(f4, Released, 16);
	assert!(desktop.consumed.is_empty());
	drop(editor);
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
	assert_active(&desktop, newest);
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
		let screen = desktop.screen(w.output.unwrap()).unwrap();
		send_frames(desktop, screen);
		if state.size == Some(w.bounds(screen.area.size).size)
			&& state.states.contains(State::Maximized)
				== (w.placement == geometry::Placement::Maximized)
		{
			return;
		}
		assert!(
			start.elapsed() < Duration::from_secs(5),
			"client did not commit {:?}",
			w.bounds(screen.area.size)
		);
		thread::sleep(Duration::from_millis(5));
	}
}

pub(super) fn map_terminal(
	socket: &ListeningSocket,
	path: &std::path::Path,
	display: &mut Display<Desktop>,
	desktop: &mut Desktop,
) -> TestClient {
	let handle = display.handle();
	let before = desktop.windows.len();
	let terminal = TestClient(
		Command::new("foot")
			.env_remove("WAYLAND_SOCKET")
			.env("WAYLAND_DISPLAY", path)
			.args(["-c", "/dev/null", "-o", "csd.preferred=none", "sleep", "60"])
			.spawn()
			.unwrap(),
	);
	let start = Instant::now();
	while desktop.windows.len() == before {
		assert!(start.elapsed() < Duration::from_secs(10));
		if let Some(stream) = socket.accept().unwrap() {
			handle
				.clone()
				.insert_client(stream, Arc::new(ClientState::default()))
				.unwrap();
		}
		display.dispatch_clients(desktop).unwrap();
		display.flush_clients().unwrap();
		thread::sleep(Duration::from_millis(5));
	}
	terminal
}

#[test]
#[ignore = "requires foot, exercised by scripts/test-compositor.sh"]
fn floating_client() {
	use geometry::Rect;
	use smithay::{backend::input::ButtonState, input::pointer::CursorIcon};

	let dir = tempfile::tempdir().unwrap();
	let path = dir.path().join("display");
	let socket = ListeningSocket::bind_absolute(path.clone()).unwrap();
	let mut display = Display::<Desktop>::new().unwrap();
	let handle = display.handle();
	let mut desktop = new_desktop(handle.clone()).unwrap();
	desktop.configure_nested((960, 600).into(), 1);
	let _terminal = map_terminal(&socket, &path, &mut display, &mut desktop);
	let id = desktop.windows[0].id;
	let alt = Keycode::new(64);
	desktop.focus_mode = Some("smithay-focus");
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
		let icon = if button == 0x110 {
			CursorIcon::Grabbing
		} else {
			CursorIcon::SeResize
		};
		assert_eq!(desktop.cursor_status(), CursorImageStatus::Named(icon));
		desktop.motion(end.into(), 4);
		assert_eq!(desktop.cursor_status(), CursorImageStatus::Named(icon));
		assert_eq!(desktop.preview(), preview);
		desktop.button(button, ButtonState::Released, 5);
		assert_eq!(desktop.cursor_status(), CursorImageStatus::default_named());
		desktop.key(super_key, Released, 6);
		assert!(!desktop.launch_focus);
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
	desktop.set_outputs(vec![(
		outputs::virtual_output("Small"),
		smithay::output::Mode {
			size: (480, 320).into(),
			refresh: 60_000,
		},
	)]);
	shortcut(&mut desktop, 74);
	settle(&mut display, &mut desktop);
	assert_eq!(
		desktop.windows[0].bounds(desktop.size),
		Rect::from_size(desktop.size)
	);
	assert_eq!(desktop.hit((40., 40.).into()).unwrap().2, id);
	assert_eq!(desktop.windows[0].floating, saved);
}

pub(super) struct TestDisplay {
	socket: ListeningSocket,
	display: Display<Desktop>,
}

impl TestDisplay {
	pub(super) fn new(path: &std::path::Path) -> (Desktop, Self) {
		let socket = ListeningSocket::bind_absolute(path.join("display")).unwrap();
		let display = Display::<Desktop>::new().unwrap();
		let mut desktop = new_desktop(display.handle()).unwrap();
		desktop.configure_nested((960, 600).into(), 1);
		(desktop, Self { socket, display })
	}

	#[track_caller]
	pub(super) fn wait(&mut self, desktop: &mut Desktop, ready: impl Fn(&Desktop) -> bool) {
		let Self { socket, display } = self;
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
			desktop.dispatch_clients(display).unwrap();
			for screen in &desktop.screens {
				send_frames(desktop, screen);
			}
			display.flush_clients().unwrap();
			thread::sleep(Duration::from_millis(5));
		}
	}
}

#[test]
#[ignore = "requires GTK 3, PyGObject and the built shell, exercised by scripts/test-compositor.sh"]
fn clipboard_between_clients() {
	let dir = tempfile::tempdir().unwrap();
	let (mut desktop, mut display) = TestDisplay::new(dir.path());
	let launch = |name| {
		TestClient(
			Command::new("/usr/bin/python3")
				.args([
					concat!(env!("CARGO_MANIFEST_DIR"), "/../scripts/clipboard-probe.py"),
					name,
				])
				.current_dir(dir.path())
				.env_remove("WAYLAND_SOCKET")
				.env("GDK_BACKEND", "wayland")
				.env("WAYLAND_DISPLAY", dir.path().join("display"))
				.spawn()
				.unwrap(),
		)
	};
	let tap = |d: &mut Desktop, code| {
		d.key(Keycode::new(code), Pressed, 1);
		d.key(Keycode::new(code), Released, 2);
	};
	let switch = |d: &mut Desktop| {
		d.key(Keycode::new(64), Pressed, 1);
		tap(d, 23);
		d.key(Keycode::new(64), Released, 3);
	};
	let _first = launch("first");
	display.wait(&mut desktop, |d| d.windows.len() == 1);
	let second = launch("second");
	display.wait(&mut desktop, |d| d.windows.len() == 2);
	let first_id = desktop.windows[0].id;
	let check = |display: &mut TestDisplay, d: &mut Desktop, name: &str, code| {
		let marker = dir.path().join(name);
		tap(d, code);
		display.wait(d, |_| {
			marker.exists() || dir.path().join("unexpected").exists()
		});
		assert!(marker.exists(), "failed {name}");
	};
	tap(&mut desktop, 67); // F1 copies the focused client's sample
	display.wait(&mut desktop, |d| d.clipboard_owner.is_some());
	let previous = desktop.clipboard_owner.clone();
	desktop.motion((930., 300.).into(), 1);
	desktop.click();
	assert_active(&desktop, first_id);
	check(&mut display, &mut desktop, "first.pasted", 68);
	tap(&mut desktop, 67);
	display.wait(&mut desktop, |d| {
		d.clipboard_owner.is_some() && d.clipboard_owner != previous
	});
	switch(&mut desktop);
	desktop.host_focus(false);
	desktop.host_focus(true);
	let mut focus = TestClient(
		Command::new(concat!(
			env!("CARGO_MANIFEST_DIR"),
			"/../target/debug/amelie-desktop"
		))
		.arg("launcher")
		.env_remove("WAYLAND_SOCKET")
		.env("XDG_RUNTIME_DIR", dir.path())
		.env("WAYLAND_DISPLAY", "display")
		.env("ICED_BACKEND", "tiny-skia")
		.spawn()
		.unwrap(),
	);
	display.wait(&mut desktop, |d| d.exclusive.is_some());
	tap(&mut desktop, 9);
	display.wait(&mut desktop, |d| d.exclusive.is_none());
	assert!(focus.0.wait().unwrap().success());
	check(&mut display, &mut desktop, "second.pasted", 68);
	switch(&mut desktop);
	tap(&mut desktop, 69); // F3 clears the owner's selection
	display.wait(&mut desktop, |d| d.clipboard_owner.is_none());
	switch(&mut desktop);
	check(&mut display, &mut desktop, "second.empty", 70);
	tap(&mut desktop, 67);
	display.wait(&mut desktop, |d| d.clipboard_owner.is_some());
	switch(&mut desktop);
	drop(second);
	display.wait(&mut desktop, |d| d.windows.len() == 1);
	check(&mut display, &mut desktop, "first.empty", 70);
}

#[test]
#[ignore = "requires foot and the built shell, exercised by scripts/test-compositor.sh"]
fn panel_and_focus() {
	let dir = tempfile::tempdir().unwrap();
	let (mut desktop, mut display) = TestDisplay::new(dir.path());
	let mut wait = |d: &mut Desktop, ready: &dyn Fn(&Desktop) -> bool| display.wait(d, ready);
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
			&& d.windows[0].surface.current_state().size == Some((960, 531).into())
	});
	assert_active(&desktop, id);
	assert_eq!(desktop.origin(&desktop.windows[0]).y, 69);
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
	chord(&mut desktop, &[64, 70]);
	assert_eq!(keyboard.current_focus(), desktop.exclusive);
	assert_eq!(
		desktop.scene(&desktop.screens[0]).next().unwrap().0,
		desktop.exclusive.as_ref().unwrap()
	);
	assert!(desktop.hit((480., 300.).into()).is_none());
	assert_eq!(desktop.screens[0].area.size, (960, 531).into());
	desktop.host_focus(false);
	assert!(keyboard.current_focus().is_none());
	desktop.host_focus(true);
	assert_eq!(keyboard.current_focus(), desktop.exclusive);
	desktop.configure_nested((900, 540).into(), 1);
	wait(&mut desktop, &|d| {
		let map = smithay::desktop::layer_map_for_output(&d.screens[0].output);
		map.layers().all(|l| {
			let height = if Some(l.wl_surface()) == d.exclusive.as_ref() {
				540
			} else {
				69
			};
			l.layer_surface().current_state().size == Some((900, height).into())
		})
	});
	assert_eq!(desktop.screens[0].area.size, (900, 471).into());
	assert_eq!(keyboard.current_focus(), desktop.exclusive);
	chord(&mut desktop, &[133, 65]); // Switch to Slovak inside Focus.
	assert_eq!(keyboard.modifier_state().serialized.layout_effective, 1);
	tap(&mut desktop, 53); // X belongs to Focus
	tap(&mut desktop, 9); // Escape
	wait(&mut desktop, &|d| d.exclusive.is_none());
	assert!(focus.0.wait().unwrap().success());
	assert_eq!(desktop.visible_layers.len(), 1);
	assert_active(&desktop, id);
	tap(&mut desktop, 56); // B
	wait(&mut desktop, &|_| std::fs::read(&typed).unwrap().len() >= 2);
	assert_eq!(std::fs::read(&typed).unwrap(), b"ab");
	desktop.focus_mode = Some("smithay-focus");
	for code in [11, 12, 13, 14, 15, 29, 52] {
		tap(&mut desktop, code);
	}
	chord(&mut desktop, &[133, 65]);
	tap(&mut desktop, 11);
	let expected = "abľščťžyz2".as_bytes();
	wait(&mut desktop, &|_| {
		std::fs::read(&typed).unwrap().len() >= expected.len()
	});
	assert_eq!(std::fs::read(&typed).unwrap(), expected);
	tap(&mut desktop, 73); // F7 reaches foot.
	wait(&mut desktop, &|_| {
		std::fs::read(&typed).unwrap().ends_with(b"\x1b[18~")
	});
	desktop.focus_mode = None;
	drop(panel);
	wait(&mut desktop, &|d| {
		d.visible_layers.is_empty() && d.windows[0].surface.current_state().size == Some(d.size)
	});
	assert_active(&desktop, id);

	// Two identical titles, plus a non-browser window. Keep the snapshot
	// bound to the original surfaces across close and replacement.
	let browser = || {
		launch(
			"foot",
			&[
				"-c",
				"/dev/null",
				"-a",
				"firefox",
				"-T",
				"Inbox",
				"sleep",
				"60",
			],
		)
	};
	// F7 belongs to clients unless the session explicitly enables Focus.
	tap(&mut desktop, 73);
	assert!(!desktop.launch_focus);
	desktop.focus_mode = Some("codex");
	tap(&mut desktop, 73);
	assert!(std::mem::take(&mut desktop.launch_focus));
	assert!(!desktop.consumed.contains(&Keycode::new(73)));
	// Only the test double is on the launcher's PATH. Never use a real account in CI.
	use std::os::unix::fs::PermissionsExt;
	let fake = dir.path().join("codex");
	std::fs::write(
		&fake,
		r#"#!/bin/sh
echo "$1" >> "$PATH/calls"
case "$1" in
 login) echo 'Logged in using ChatGPT' >&2 ;;
 exec) /bin/cat > "$PATH/request"; echo '{"action":"activate","window":"Firefox"}' ;;
 *) exit 1 ;;
esac
"#,
	)
	.unwrap();
	std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o700)).unwrap();
	for mode in ["fixture", "codex"] {
		let first = browser();
		wait(&mut desktop, &|d| d.windows.len() == 2);
		let second = browser();
		wait(&mut desktop, &|d| d.windows.len() == 3);
		let selected = desktop.windows.last().unwrap().id;
		use amelie_desktop::focus::{Event, Operation, Reply, Request, receive, send};
		use std::os::{fd::OwnedFd, unix::net::UnixStream};
		let (mut channel, child) = UnixStream::pair().unwrap();
		let mut overlay = TestClient(
			Command::new(shell)
				.arg(mode)
				.env("PATH", dir.path())
				.env_remove("WAYLAND_SOCKET")
				.env("XDG_RUNTIME_DIR", dir.path())
				.env("WAYLAND_DISPLAY", "display")
				.env("ICED_BACKEND", "tiny-skia")
				.stdin(OwnedFd::from(child))
				.spawn()
				.unwrap(),
		);
		wait(&mut desktop, &|d| d.exclusive.is_some());
		tap(&mut desktop, 73);
		assert!(!desktop.launch_focus);
		let mut preview = focus::Preview::new(overlay.0.id());
		let windows = preview.windows(&mut desktop).unwrap();
		assert_eq!(windows.len(), 3);
		assert_ne!(windows[0].handle, windows[1].handle);
		// The same private review accepts a non-browser target. No implicit
		// fallback to other windows when the shell found no matches.
		assert_eq!(
			preview.request(&mut desktop, Request::Propose(Operation::Activate, vec![])),
			Err(ActionError::NoMatch)
		);
		let terminal = windows[2].handle;
		assert_eq!(
			preview.request(
				&mut desktop,
				Request::Propose(Operation::Activate, vec![terminal, terminal])
			),
			Err(ActionError::InvalidTargets)
		);
		assert!(matches!(
			preview.request(&mut desktop, Request::Propose(Operation::Activate, vec![terminal])),
			Ok(Reply::Choices(rows)) if rows.len() == 1 && rows[0].contains("okno 3")
		));
		let attached = vec![windows[0].handle, windows[1].handle];
		let Reply::Choices(rows) = preview
			.request(
				&mut desktop,
				Request::Propose(Operation::Activate, attached.clone()),
			)
			.unwrap()
		else {
			panic!()
		};
		assert_eq!(rows.len(), 2);
		assert_ne!(rows[0], rows[1]);
		drop(first);
		wait(&mut desktop, &|d| d.windows.len() == 2);
		let replacement = browser();
		wait(&mut desktop, &|d| d.windows.len() == 3);
		let before = desktop.windows.last().unwrap().id;
		assert_eq!(
			preview.request(&mut desktop, Request::Confirm(2)),
			Err(ActionError::StaleWindow)
		);
		assert_eq!(
			preview.request(&mut desktop, Request::Confirm(1)),
			Err(ActionError::Denied)
		);
		let live = preview.windows(&mut desktop).unwrap();
		assert_ne!(live[0].handle, attached[1]);
		assert_eq!(live[1].handle, attached[0]);
		assert_eq!(
			preview.request(&mut desktop, Request::Activate(attached[1])),
			Err(ActionError::StaleWindow)
		);
		assert_eq!(
			preview.request(
				&mut desktop,
				Request::Propose(Operation::Activate, attached)
			),
			Err(ActionError::StaleWindow)
		);
		let selection = vec![live[0].handle, live[1].handle];
		send(&mut channel, &Event::Windows(live)).unwrap();
		assert_eq!(desktop.windows.last().unwrap().id, before);
		assert!(desktop.exclusive.is_some());
		if mode == "codex" {
			let start = Instant::now();
			wait(&mut desktop, &|_| {
				start.elapsed() > Duration::from_millis(350)
			});
			for key in [41, 31, 27, 26, 23] {
				// fire, Tab
				tap(&mut desktop, key);
			}
		}
		// Type "aktivuj firefox", then request, select and confirm through Iced.
		for code in [38, 45, 28, 31, 55, 30, 44, 65, 41, 31, 27, 26, 41, 32, 53] {
			tap(&mut desktop, code);
		}
		let ask = |desktop: &mut Desktop| {
			desktop.key(Keycode::new(37), Pressed, 3);
			tap(desktop, 36);
			desktop.key(Keycode::new(37), Released, 4);
		};
		ask(&mut desktop);
		if mode == "codex" {
			tap(&mut desktop, 9);
			let start = Instant::now();
			wait(&mut desktop, &|_| {
				start.elapsed() > Duration::from_millis(350)
			});
			assert!(!dir.path().join("calls").exists());
			ask(&mut desktop);
			tap(&mut desktop, 36);
		}
		// The display pump enforces the deadline while the shell is drawing.
		// Keep the reader alive between proposal and confirmation.
		let mut reader = channel.try_clone().unwrap();
		let (tx, rx) = std::sync::mpsc::channel();
		thread::spawn(move || {
			while let Ok(request) = receive::<Request>(&mut reader) {
				if !matches!(request, Request::Thumbnails(_)) && tx.send(request).is_err() {
					break;
				}
			}
		});
		let receive_request = &rx;
		let received = |expected| {
			move |_: &Desktop| match receive_request.try_recv() {
				Ok(actual) => {
					assert_eq!(actual, expected);
					true
				}
				Err(std::sync::mpsc::TryRecvError::Empty) => false,
				Err(_) => panic!("{mode} Focus disconnected before {expected:?}"),
			}
		};
		wait(
			&mut desktop,
			&received(Request::Propose(Operation::Activate, selection.clone())),
		);
		if mode == "codex" {
			assert_eq!(
				std::fs::read_to_string(dir.path().join("calls")).unwrap(),
				"login\nexec\n"
			);
			let request = std::fs::read_to_string(dir.path().join("request")).unwrap();
			assert_eq!(request.lines().nth(1), Some("aktivuj firefox"));
			assert!(!request.contains("Inbox"));
		}
		let later = (mode == "codex").then(browser);
		if later.is_some() {
			wait(&mut desktop, &|d| d.windows.len() == 4);
		}
		let rows = preview
			.request(
				&mut desktop,
				Request::Propose(Operation::Activate, selection),
			)
			.unwrap();
		// A replacement must have the same number on its card and in review.
		let Reply::Choices(labels) = &rows else {
			panic!()
		};
		assert_eq!(
			labels,
			&[
				"Aktivovať · Firefox · okno 4 · Inbox",
				"Aktivovať · Firefox · okno 1 · Inbox"
			]
		);
		send(&mut channel, &Event::Reply(rows)).unwrap();
		let start = Instant::now();
		wait(&mut desktop, &|_| {
			start.elapsed() > Duration::from_millis(350)
		});
		tap(&mut desktop, 116);
		tap(&mut desktop, 36);
		tap(&mut desktop, 36);
		wait(&mut desktop, &received(Request::Confirm(2)));
		let result = preview.request(&mut desktop, Request::Confirm(2)).unwrap();
		send(&mut channel, &Event::Reply(result)).unwrap();
		wait(&mut desktop, &|d| d.visible_layers.is_empty());
		assert!(overlay.0.wait().unwrap().success());
		assert_active(&desktop, selected);
		assert_eq!(
			preview.request(&mut desktop, Request::Confirm(2)),
			Err(ActionError::Denied)
		);
		drop(overlay);
		drop(later);
		drop(replacement);
		drop(second);
		wait(&mut desktop, &|d| {
			d.windows.len() == 1 && d.visible_layers.is_empty()
		});
		assert_active(&desktop, id);
	}
	// A panel reserves space only on its own output. Removing that output
	// transfers the reservation and leaves the terminal focused.
	desktop.configure_nested((2700, 540).into(), 3);
	let _panel = launch(shell, &["panel", "Virtual-3"]);
	wait(&mut desktop, &|d| d.visible_layers.len() == 1);
	assert_eq!(desktop.screens[0].area.size, (900, 540).into());
	assert_eq!(desktop.screens[2].area.loc, (1800, 69).into());
	assert_eq!(desktop.screens[2].area.size, (900, 471).into());
	desktop.configure_nested((1800, 540).into(), 2);
	wait(&mut desktop, &|d| {
		d.windows[0].surface.current_state().size == Some((900, 471).into())
	});
	assert_eq!(desktop.screens[0].area.loc, (0, 69).into());
	assert_eq!(desktop.screens[1].area.size, (900, 540).into());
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
	desktop.set_outputs(vec![(outputs::virtual_output("Test"), mode)]);
	assert_eq!(desktop.screens[0].output.current_mode(), Some(mode));
	desktop.pointer_motion((0.25, 100.75).into(), 2);
	assert_eq!(pointer.current_location(), (0.25, 100.75).into());
	desktop.pointer_motion((-2., 2000.).into(), 3);
	assert_eq!(pointer.current_location(), (0., 1079.).into());
	desktop.pointer_motion((2000., -30.).into(), 4);
	assert_eq!(pointer.current_location(), (1919., 0.).into());
}

pub(super) fn chord(desktop: &mut Desktop, keys: &[u32]) {
	for &key in keys {
		desktop.key(Keycode::new(key), Pressed, 1);
	}
	for &key in keys.iter().rev() {
		desktop.key(Keycode::new(key), Released, 2);
	}
}

#[test]
fn show_desktop_consumes_one_chord_even_when_super_is_released_first() {
	let display = Display::<Desktop>::new().unwrap();
	let mut d = new_desktop(display.handle()).unwrap();
	d.configure_nested((960, 600).into(), 1);
	d.focus_mode = Some("smithay-focus");
	let logo = Keycode::new(133);
	let key = Keycode::new(40);
	d.key(logo, Pressed, 1);
	d.key(key, Pressed, 2);
	assert!(d.showing_desktop);
	d.key(key, Pressed, 3);
	d.key(logo, Released, 4);
	assert_eq!(d.consumed, [key]);
	d.key(key, Released, 5);
	assert!(d.consumed.is_empty());
	assert!(d.showing_desktop);
	assert!(!d.launch_focus);
	for modifier in [37, 50, 64] {
		// Ctrl, Shift, Alt
		chord(&mut d, &[133, modifier, 40]);
		assert!(d.showing_desktop);
		assert!(!d.launch_focus);
	}
}

#[test]
#[ignore = "requires foot, exercised by scripts/test-compositor.sh"]
fn show_desktop_preserves_the_live_stack_across_outputs() {
	use smithay::backend::input::ButtonState;
	let dir = tempfile::tempdir().unwrap();
	let (mut d, mut display) = TestDisplay::new(dir.path());
	d.focus_mode = Some("smithay-focus");
	d.configure_nested((1920, 600).into(), 2);
	let launch = || {
		TestClient(
			Command::new("foot")
				.env_remove("WAYLAND_SOCKET")
				.env("WAYLAND_DISPLAY", dir.path().join("display"))
				.args(["-c", "/dev/null", "sleep", "60"])
				.spawn()
				.unwrap(),
		)
	};
	let _first = launch();
	display.wait(&mut d, |d| d.windows.len() == 1);
	let _minimized = launch();
	display.wait(&mut d, |d| d.windows.len() == 2);
	chord(&mut d, &[64, 75]); // Alt+F9
	d.pointer_motion((1440., 300.).into(), 1);
	let last = launch();
	display.wait(&mut d, |d| d.windows.len() == 3);
	chord(&mut d, &[64, 76]); // Alt+F10
	let keyboard = d.seat.get_keyboard().unwrap();
	let pointer = d.seat.get_pointer().unwrap();
	let top = d.windows[2].surface.wl_surface().clone();
	assert_eq!(pointer.current_focus().as_ref(), Some(&top));
	let stack = |d: &Desktop| {
		d.windows
			.iter()
			.map(|w| (w.id, w.output, w.floating, w.placement, w.minimized))
			.collect::<Vec<_>>()
	};
	let before = stack(&d);
	assert_ne!(before[0].1, before[2].1);
	assert!(d.windows[1].minimized);
	d.button(0x110, ButtonState::Pressed, 1);
	chord(&mut d, &[133, 40]); // Preserve the implicit pointer grab.
	assert_eq!(keyboard.current_focus().as_ref(), Some(&top));
	d.button(0x110, ButtonState::Released, 2);
	chord(&mut d, &[133, 40]); // Super+D
	assert!(!d.launch_focus);
	assert!(pointer.current_focus().is_none());
	assert!(keyboard.current_focus().is_none());
	for screen in &d.screens {
		assert_eq!(d.paint_order(screen).count(), 0);
	}
	d.pointer_motion((480., 300.).into(), 2);
	d.button(0x110, ButtonState::Pressed, 3);
	d.button(0x110, ButtonState::Released, 4);
	chord(&mut d, &[64, 23]); // Alt+Tab
	d.host_focus(false);
	d.host_focus(true);
	assert!(d.hit((480., 300.).into()).is_none());
	assert!(pointer.current_focus().is_none());
	assert!(keyboard.current_focus().is_none());
	chord(&mut d, &[134, 40]);
	assert!(!d.launch_focus);
	assert_eq!(stack(&d), before);
	assert_eq!(keyboard.current_focus().as_ref(), Some(&top));
	assert_eq!(
		pointer.current_focus().as_ref(),
		Some(d.windows[0].surface.wl_surface())
	);

	chord(&mut d, &[133, 40]);
	d.configure_nested((960, 600).into(), 1);
	assert!(keyboard.current_focus().is_none());
	assert_eq!(d.windows[2].output, Some(d.screens[0].id));
	chord(&mut d, &[133, 40]);
	assert_active(&d, d.windows[2].id);
	chord(&mut d, &[133, 40]);
	drop(last);
	display.wait(&mut d, |d| d.windows.len() == 2);
	assert!(keyboard.current_focus().is_none());
	chord(&mut d, &[133, 40]);
	assert_active(&d, d.windows[0].id);
	chord(&mut d, &[133, 40]);
	let _new = launch();
	display.wait(&mut d, |d| d.windows.len() == 3);
	assert_active(&d, d.windows[2].id);
	assert!(d.windows[1].minimized);
	chord(&mut d, &[133, 40]);
	let window = d.windows[0].id;
	d.manual(Action::ActivateWindow { window }).unwrap();
	assert_active(&d, window);
}

#[test]
#[ignore = "requires foot, exercised by scripts/test-compositor.sh"]
fn three_outputs_move_disconnect_restore_and_reconnect() {
	use smithay::backend::input::ButtonState;
	let dir = tempfile::tempdir().unwrap();
	let path = dir.path().join("display");
	let socket = ListeningSocket::bind_absolute(path.clone()).unwrap();
	let mut display = Display::<Desktop>::new().unwrap();
	let mut desktop = new_desktop(display.handle()).unwrap();
	let output = |name, w, h, refresh| {
		(
			outputs::virtual_output(name),
			smithay::output::Mode {
				size: (w, h).into(),
				refresh,
			},
		)
	};
	let left = output("Left", 800, 600, 60_000);
	let middle = output("Middle", 1024, 768, 59_940);
	let right = output("Right", 1280, 720, 120_000);
	desktop.set_outputs(vec![left.clone(), middle.clone(), right.clone()]);
	let _terminal = map_terminal(&socket, &path, &mut display, &mut desktop);
	settle(&mut display, &mut desktop);
	let window = desktop.windows[0].id;
	let first = desktop.screens[0].id;
	let second = desktop.screens[1].id;
	let third = desktop.screens[2].id;
	assert_eq!(desktop.windows[0].output, Some(first));
	assert_eq!(
		desktop.screens[2].output.current_location(),
		(1824, 0).into()
	);
	assert_eq!(
		desktop.screens[1].output.current_mode().unwrap().refresh,
		59_940
	);
	chord(&mut desktop, &[64, 50, 114]); // Alt+Shift+Right
	assert_eq!(desktop.windows[0].output, Some(second));
	assert!(desktop.hit((100., 100.).into()).is_none());
	assert_eq!(desktop.hit((900., 100.).into()).unwrap().2, window);
	assert!(desktop.scene(&desktop.screens[0]).next().is_none());
	// Super drag across the second seam, keeping the offset inside the window.
	desktop.key(Keycode::new(133), Pressed, 3);
	desktop.pointer_motion((900., 100.).into(), 4);
	desktop.button(0x110, ButtonState::Pressed, 5);
	assert!(desktop.drag.is_some());
	desktop.pointer_motion((2050., 180.).into(), 6);
	desktop.button(0x110, ButtonState::Released, 7);
	desktop.key(Keycode::new(133), Released, 8);
	assert_eq!(desktop.windows[0].output, Some(third));
	assert_eq!(desktop.windows[0].floating.loc, (126, 80).into());
	let saved = desktop.windows[0].floating;
	chord(&mut desktop, &[64, 76]); // maximize on the third display
	settle(&mut display, &mut desktop);
	assert_eq!(
		desktop.windows[0].surface.current_state().size,
		Some((1280, 720).into())
	);
	desktop.pointer_motion((3100., 760.).into(), 9);
	assert_eq!(
		desktop.seat.get_pointer().unwrap().current_location(),
		(3100., 719.).into()
	);
	chord(&mut desktop, &[64, 75]);
	desktop.set_outputs(vec![left.clone(), middle.clone()]);
	assert_eq!(desktop.screens[1].id, second);
	assert_eq!(desktop.windows[0].output, Some(first));
	assert!(desktop.windows[0].minimized);
	assert!(
		desktop
			.seat
			.get_keyboard()
			.unwrap()
			.current_focus()
			.is_none()
	);
	chord(&mut desktop, &[64, 74]);
	settle(&mut display, &mut desktop);
	assert_active(&desktop, window);
	assert_eq!(
		desktop.windows[0].surface.current_state().size,
		Some((800, 600).into())
	);
	assert_eq!(desktop.windows[0].floating, saved);
	desktop.set_outputs(vec![
		left,
		middle.clone(),
		output("Right", 1280, 720, 120_000),
	]);
	let reconnected = desktop.screens[2].id;
	assert_ne!(reconnected, third);
	assert!(matches!(
		desktop.manual(Action::MoveWindowToOutput {
			window,
			output: third
		}),
		Err(ActionError::StaleOutput)
	));
	let moved = desktop.manual(Action::MoveWindowToOutput {
		window,
		output: reconnected,
	});
	assert!(matches!(
		moved,
		Ok(Outcome::Moved { window: w, output: o }) if w == window && o == reconnected
	));
	settle(&mut display, &mut desktop);
	assert_eq!(desktop.hit((3000., 400.).into()).unwrap().2, window);
	// Removing a different output shifts the remaining origins without replacing them.
	let right = desktop.screens[2].output.clone();
	desktop.set_outputs(vec![middle, (right.clone(), right.current_mode().unwrap())]);
	assert_eq!(desktop.windows[0].output, Some(reconnected));
	assert_eq!(desktop.hit((1100., 400.).into()).unwrap().2, window);
	desktop.set_outputs(vec![]);
	assert_eq!(desktop.windows[0].output, None);
	assert!(
		desktop
			.seat
			.get_keyboard()
			.unwrap()
			.current_focus()
			.is_none()
	);
	desktop.set_outputs(vec![output("Middle", 1024, 768, 59_940)]);
	settle(&mut display, &mut desktop);
	assert_ne!(desktop.screens[0].id, second);
	assert_active(&desktop, window);
	assert_eq!(
		desktop.windows[0].surface.current_state().size,
		Some((1024, 768).into())
	);
}

#[test]
#[ignore = "requires built shell, GTK 3, PyGObject, foot and a Wayland runtime directory"]
fn smithay_session_panel_opens_focus_confirms_logout_and_locks() {
	use calloop::timer::{TimeoutAction, Timer};
	use smithay::backend::input::ButtonState;
	let mut server = Server::new((), Signals::new(&[]).unwrap()).unwrap();
	let desktop = &mut server.state.desktop;
	desktop.configure_nested((960, 600).into(), 1);
	desktop.switcher.as_mut().unwrap().private.clear();
	desktop.focus_mode = Some("smithay-focus");
	server
		.events
		.handle()
		.insert_source(
			Timer::from_duration(Duration::from_millis(10)),
			|_, _, _| TimeoutAction::ToDuration(Duration::from_millis(10)),
		)
		.unwrap();
	server.launch_panel().unwrap();
	let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
		.parent()
		.unwrap();
	let mut background = Command::new(repo.join("target/amelie-still"));
	background
		.arg(repo.join("assets/montmartre.png"))
		.env("WAYLAND_DISPLAY", &server.name)
		.env("AMELIE_WALLPAPER_NAMESPACE", "test-background")
		.env_remove("WAYLAND_SOCKET");
	server.state.desktop.wallpaper_namespace = Some("test-background".into());
	let _still = TestClient(background.spawn().unwrap());
	let wait = |server: &mut Server<()>, ready: &dyn Fn(&Desktop) -> bool| {
		let start = Instant::now();
		loop {
			server.dispatch().unwrap();
			let d = &mut server.state.desktop;
			send_frames(d, &d.screens[0]);
			assert!(
				start.elapsed() < Duration::from_secs(10),
				"layers {}, panel {:?}, focus {:?}",
				d.visible_layers.len(),
				d.panel_pid,
				d.launcher.as_ref().map(|l| l.pid)
			);
			if ready(d) {
				break;
			}
		}
	};
	wait(&mut server, &|d| {
		d.visible_layers.len() == 1
			&& d.screens[0].wallpaper.as_ref().is_some_and(|layer| {
				smithay::backend::renderer::utils::with_renderer_surface_state(
					layer.wl_surface(),
					|state| state.buffer().is_some(),
				)
				.unwrap_or(false)
			})
	});
	let click = |server: &mut Server<()>, x: f64| {
		let d = &mut server.state.desktop;
		d.pointer_motion((x, 43.).into(), 1);
		d.button(0x110, ButtonState::Pressed, 2);
		d.button(0x110, ButtonState::Released, 3);
	};
	let tap = |server: &mut Server<()>, code| {
		let d = &mut server.state.desktop;
		d.key(Keycode::new(code), Pressed, 4);
		d.key(Keycode::new(code), Released, 5);
	};
	let _terminal = TestClient(
		Command::new("foot")
			.args(["-c", "/dev/null", "sleep", "60"])
			.env("WAYLAND_DISPLAY", &server.name)
			.env_remove("WAYLAND_SOCKET")
			.spawn()
			.unwrap(),
	);
	wait(&mut server, &|d| d.windows.len() == 1);
	let keyboard = server.state.desktop.seat.get_keyboard().unwrap();
	let terminal = keyboard.current_focus().unwrap();
	// The layout button stays at the right edge regardless of battery and audio status.
	for group in [1, 0] {
		click(&mut server, 916.);
		wait(&mut server, &|_| {
			keyboard.modifier_state().serialized.layout_effective == group
		});
		assert_eq!(keyboard.current_focus().as_ref(), Some(&terminal));
	}
	let d = &server.state.desktop;
	let id = d.windows[0].id;
	let screen = &d.screens[0];
	let stack: Vec<_> = d.paint_order(screen).map(|(root, _)| root).collect();
	assert_eq!(
		stack,
		[
			&d.visible_layers[0].1,
			d.windows[0].surface.wl_surface(),
			screen.wallpaper.as_ref().unwrap().wl_surface()
		]
	);
	chord(&mut server.state.desktop, &[133, 40]);
	let d = &server.state.desktop;
	let screen = &d.screens[0];
	assert_eq!(
		d.paint_order(screen)
			.map(|(root, _)| root)
			.collect::<Vec<_>>(),
		[
			&d.visible_layers[0].1,
			screen.wallpaper.as_ref().unwrap().wl_surface()
		]
	);
	click(&mut server, 50.);
	wait(&mut server, &|d| d.exclusive.is_some());
	tap(&mut server, 9);
	wait(&mut server, &|d| {
		d.launcher.is_none() && d.exclusive.is_none()
	});
	assert!(
		server
			.state
			.desktop
			.seat
			.get_keyboard()
			.unwrap()
			.current_focus()
			.is_none()
	);
	chord(&mut server.state.desktop, &[133, 40]);
	assert_active(&server.state.desktop, id);
	tap(&mut server, 133);
	wait(&mut server, &|d| d.exclusive.is_some());
	let d = &server.state.desktop;
	let screen = &d.screens[0];
	assert_eq!(
		d.paint_order(screen)
			.map(|(root, _)| root)
			.collect::<Vec<_>>(),
		[
			d.exclusive.as_ref().unwrap(),
			&d.visible_layers[1].1,
			screen.wallpaper.as_ref().unwrap().wl_surface()
		]
	);
	let pid = d.launcher.as_ref().unwrap().pid;
	let d = &mut server.state.desktop;
	d.key(Keycode::new(133), Pressed, 6);
	tap(&mut server, 38);
	server.state.desktop.key(Keycode::new(133), Released, 7);
	let start = Instant::now();
	wait(&mut server, &|_| {
		start.elapsed() > Duration::from_millis(200)
	});
	assert_eq!(server.state.desktop.launcher.as_ref().unwrap().pid, pid);
	assert!(server.state.desktop.exclusive.is_some());
	tap(&mut server, 134);
	wait(&mut server, &|d| {
		d.launcher.is_none() && d.exclusive.is_none()
	});
	assert_active(&server.state.desktop, id);
	let d = &server.state.desktop;
	assert_eq!(
		d.paint_order(&d.screens[0]).nth(1).unwrap().0,
		d.windows[0].surface.wl_surface()
	);
	click(&mut server, 50.);
	wait(&mut server, &|d| d.exclusive.is_some());
	tap(&mut server, 133);
	wait(&mut server, &|d| {
		d.launcher.is_none() && d.exclusive.is_none()
	});
	assert_active(&server.state.desktop, id);
	// Search across applications. Identical titles are two independent targets.
	let display_name = server.name.clone();
	let dir = tempfile::tempdir().unwrap();
	let runtime = std::path::PathBuf::from(std::env::var_os("XDG_RUNTIME_DIR").unwrap());
	let gtk = dialog_client(dir.path(), runtime.join(&display_name));
	wait(&mut server, &|d| d.windows.len() == 2);
	let gtk_id = server.state.desktop.windows[1].id;
	let note = || {
		TestClient(
			Command::new("foot")
				.args([
					"-c",
					"/dev/null",
					"-a",
					"amelie-probe",
					"-T",
					"Žltý zošit",
					"sleep",
					"60",
				])
				.env("WAYLAND_DISPLAY", &display_name)
				.env_remove("WAYLAND_SOCKET")
				.spawn()
				.unwrap(),
		)
	};
	let first = note();
	wait(&mut server, &|d| d.windows.len() == 3);
	let first_id = server.state.desktop.windows[2].id;
	let second = note();
	wait(&mut server, &|d| d.windows.len() == 4);
	tap(&mut server, 133);
	wait(&mut server, &|d| d.exclusive.is_some());
	for key in [52, 46, 28, 29] {
		// zlty
		tap(&mut server, key);
	}
	wait(&mut server, &|d| {
		d.launcher.as_ref().is_some_and(|l| l.thumbnails.len() == 2)
	});
	tap(&mut server, 116);
	tap(&mut server, 36);
	wait(&mut server, &|d| {
		d.launcher.is_none() && d.exclusive.is_none()
	});
	assert_active(&server.state.desktop, first_id);

	// Switch from the terminal to a real GTK entry by part of its title.
	tap(&mut server, 133);
	wait(&mut server, &|d| d.exclusive.is_some());
	for key in [40, 31, 38, 46, 32, 42, 65, 41, 10, 36] {
		// dialog f1, Enter
		tap(&mut server, key);
	}
	wait(&mut server, &|d| {
		d.launcher.is_none() && d.exclusive.is_none()
	});
	assert_eq!(server.state.desktop.windows.last().unwrap().id, gtk_id);
	tap(&mut server, 38); // a
	wait(&mut server, &|_| dir.path().join("typed").exists());
	drop((first, second, gtk));
	wait(&mut server, &|d| d.windows.len() == 1);
	assert_active(&server.state.desktop, id);
	click(&mut server, 402.); // after Nastavenia and Zamknúť
	let start = Instant::now();
	wait(&mut server, &|_| {
		start.elapsed() > Duration::from_millis(300)
	});
	assert!(!server.state.desktop.quit);
	click(&mut server, 290.); // the confirmation replaces all session actions
	wait(&mut server, &|d| d.quit);
	// The test server has no hardware run loop. Keep it alive for a panel lock.
	server.state.desktop.quit = false;
	click(&mut server, 312.);
	wait(&mut server, &|d| d.locked());
	let d = &server.state.desktop;
	assert!(!d.quit && !d.launch_focus);
	assert!(d.paint_order(&d.screens[0]).next().is_none());
	assert!(d.seat.get_keyboard().unwrap().current_focus().is_none());
}

#[test]
fn smithay_focus_requires_an_uninterrupted_super_tap() {
	use smithay::backend::input::ButtonState;
	let display = Display::<Desktop>::new().unwrap();
	let mut d = new_desktop(display.handle()).unwrap();
	d.configure_nested((960, 600).into(), 1);
	let left = Keycode::new(133);
	let right = Keycode::new(134);
	let f7 = Keycode::new(73);
	let tap = |d: &mut Desktop, key| {
		d.key(key, Pressed, 2);
		d.key(key, Released, 3);
	};
	d.focus_mode = Some("codex");
	tap(&mut d, left);
	assert!(!d.launch_focus);
	tap(&mut d, f7);
	assert!(std::mem::take(&mut d.launch_focus));

	d.focus_mode = Some("smithay-focus");
	// Both taps can arrive before the event loop starts the launcher.
	tap(&mut d, left);
	tap(&mut d, right);
	assert!(!d.launch_focus);
	for key in [left, right] {
		d.key(key, Pressed, 1);
		assert!(!d.launch_focus);
		d.key(key, Released, 2);
		assert!(std::mem::take(&mut d.launch_focus));
		d.key(key, Released, 3);
		assert!(!d.launch_focus);
	}
	d.key(f7, Pressed, 1);
	assert!(!d.consumed.contains(&f7));
	tap(&mut d, left);
	d.key(f7, Released, 4);
	assert!(!d.launch_focus);

	for other in [right, Keycode::new(38), Keycode::new(9)] {
		d.key(left, Pressed, 1);
		tap(&mut d, other);
		d.key(left, Released, 4);
		assert!(!d.launch_focus);
	}
	d.key(left, Pressed, 1);
	tap(&mut d, left);
	assert!(!d.launch_focus);
	d.key(left, Pressed, 1);
	d.button(0x112, ButtonState::Pressed, 2);
	d.key(left, Released, 3);
	tap(&mut d, right);
	d.button(0x112, ButtonState::Released, 4);
	assert!(!d.launch_focus);
	d.key(left, Pressed, 1);
	d.axis(
		smithay::input::pointer::AxisFrame::new(2)
			.value(smithay::backend::input::Axis::Vertical, 10.),
	);
	d.key(left, Released, 3);
	assert!(!d.launch_focus);
	d.key(left, Pressed, 1);
	d.host_focus(false);
	d.host_focus(true);
	d.key(left, Released, 4);
	assert!(!d.launch_focus);
	tap(&mut d, right);
	assert!(d.launch_focus);
}

#[test]
fn scroll_stops_only_present_finger_axes() {
	use input::scroll_axis;
	use smithay::{
		backend::input::{
			Axis::{Horizontal, Vertical},
			AxisSource,
		},
		input::pointer::AxisFrame,
	};
	let finger = || AxisFrame::new(1).source(AxisSource::Finger);
	let horizontal = scroll_axis(finger(), Horizontal, Some(0.), None);
	assert_eq!(horizontal.stop, (true, false));
	assert_eq!(
		scroll_axis(horizontal, Vertical, Some(0.), None).stop,
		(true, true)
	);
	let vertical = scroll_axis(finger(), Vertical, Some(0.), None);
	assert_eq!(
		scroll_axis(vertical, Horizontal, None, None).stop,
		(false, true)
	);
	let mixed = scroll_axis(
		scroll_axis(finger(), Horizontal, Some(-2.), None),
		Vertical,
		Some(0.),
		None,
	);
	assert_eq!(mixed.axis, (-2., 0.));
	assert_eq!(mixed.stop, (false, true));
	let wheel = scroll_axis(
		AxisFrame::new(2).source(AxisSource::Wheel),
		Vertical,
		Some(0.),
		Some(120.),
	);
	assert_eq!(wheel.axis, (0., 15.));
	assert_eq!(wheel.v120, Some((0, 120)));
	assert_eq!(wheel.stop, (false, false));
	let continuous = scroll_axis(
		AxisFrame::new(3).source(AxisSource::Continuous),
		Horizontal,
		Some(0.),
		None,
	);
	assert_eq!(continuous.stop, (false, false));
}

#[test]
fn lock_cuts_off_desktop_immediately_across_output_changes() {
	use smithay::backend::input::ButtonState;
	let display = Display::<Desktop>::new().unwrap();
	let mut d = new_desktop(display.handle()).unwrap();
	d.configure_nested((960, 600).into(), 3);
	chord(&mut d, &[133, 46]);
	assert!(!d.locked(), "a nested shortcut cannot lock the host");
	d.focus_mode = Some("smithay-focus");
	chord(&mut d, &[133, 50, 46]);
	assert!(!d.locked());
	d.launch_focus = true;
	d.button(0x110, ButtonState::Pressed, 1);
	chord(&mut d, &[134, 46]);
	assert!(d.locked() && !d.launch_focus && d.super_tap.is_none());
	assert!(d.pressed_buttons.is_empty());
	assert!(matches!(
		d.cursor_status(),
		smithay::input::pointer::CursorImageStatus::Hidden
	));
	assert!(matches!(
		d.manual(Action::ListWindows),
		Err(ActionError::Denied)
	));
	chord(&mut d, &[133, 40]);
	chord(&mut d, &[133]);
	assert!(!d.showing_desktop && !d.launch_focus);
	d.host_focus(false);
	d.host_focus(true);
	d.configure_nested((1200, 600).into(), 2);
	d.configure_nested((1200, 600).into(), 3);
	assert!(d.screens.iter().all(|s| d.paint_order(s).next().is_none()));
	assert!(d.seat.get_keyboard().unwrap().current_focus().is_none());
}

#[cfg(feature = "standalone")]
#[test]
fn keyboard_leds_follow_xkb_on_both_edges() {
	use smithay::reexports::input::Led;
	use std::{cell::Cell, rc::Rc};

	let display = Display::<Desktop>::new().unwrap();
	let mut desktop = new_desktop(display.handle()).unwrap();
	let first = Rc::new(Cell::new(Led::all()));
	let second = Rc::new(Cell::new(Led::all()));
	desktop.add_keyboard_leds("first", {
		let first = first.clone();
		move |leds| first.set(leds)
	});
	assert_eq!(first.get(), Led::empty());
	let toggle = |desktop: &mut Desktop, code| {
		desktop.key(Keycode::new(code), Pressed, 1);
		desktop.key(Keycode::new(code), Released, 2);
	};
	toggle(&mut desktop, 66); // Caps Lock
	assert_eq!(first.get(), Led::CAPSLOCK);
	desktop.add_keyboard_leds("second", {
		let second = second.clone();
		move |leds| second.set(leds)
	});
	assert_eq!(second.get(), Led::CAPSLOCK);
	for (code, expected) in [
		(77, Led::CAPSLOCK | Led::NUMLOCK),
		(66, Led::NUMLOCK),
		(77, Led::empty()),
	] {
		toggle(&mut desktop, code);
		let mods = desktop.seat.get_keyboard().unwrap().modifier_state();
		assert_eq!(mods.caps_lock, expected.contains(Led::CAPSLOCK));
		assert_eq!(mods.num_lock, expected.contains(Led::NUMLOCK));
		assert_eq!(first.get(), expected);
		assert_eq!(second.get(), expected);
	}
}

#[test]
#[ignore = "requires GTK 3, PyGObject and the built panel, exercised by scripts/test-compositor.sh"]
fn native_fullscreen() {
	use smithay::backend::input::ButtonState;
	let dir = tempfile::tempdir().unwrap();
	let (mut d, mut display) = TestDisplay::new(dir.path());
	d.configure_nested((1921, 600).into(), 2);
	let launch = |app: &str, arg: &str| {
		TestClient(
			Command::new(app)
				.arg(arg)
				.current_dir(dir.path())
				.env_remove("WAYLAND_SOCKET")
				.env("XDG_RUNTIME_DIR", dir.path())
				.env("WAYLAND_DISPLAY", "display")
				.env("GDK_BACKEND", "wayland")
				.env("ICED_BACKEND", "tiny-skia")
				.spawn()
				.unwrap(),
		)
	};
	let _panel = launch(
		concat!(
			env!("CARGO_MANIFEST_DIR"),
			"/../target/debug/amelie-desktop"
		),
		"panel",
	);
	display.wait(&mut d, |d| d.screens[0].area.loc.y == 69);
	let _client = launch(
		"/usr/bin/python3",
		concat!(
			env!("CARGO_MANIFEST_DIR"),
			"/../scripts/fullscreen-probe.py"
		),
	);
	display.wait(&mut d, |d| {
		d.windows.len() == 1
			&& d.windows[0]
				.surface
				.current_state()
				.states
				.contains(State::Activated)
	});
	let id = d.windows[0].id;
	let surface = d.windows[0].surface.clone();
	let is_fullscreen = || surface.current_state().states.contains(State::Fullscreen);
	assert!(
		is_fullscreen(),
		"the initial configure should honor fullscreen"
	);
	chord(&mut d, &[9]);
	display.wait(&mut d, |_| !is_fullscreen());
	let click = |d: &mut Desktop, x, y| {
		d.motion((x, y).into(), 1);
		d.button(0x110, ButtonState::Pressed, 2);
		d.button(0x110, ButtonState::Released, 3);
	};
	for maximized in [false, true] {
		if maximized {
			d.maximize(surface.clone(), true);
			display.wait(&mut d, |_| {
				surface.current_state().states.contains(State::Maximized)
			});
		}
		let size = surface.current_state().size;
		let origin = d.origin(&d.windows[0]);
		assert_eq!(origin.y, 69);
		for (key, output) in [(95, 0), (68, 1)] {
			chord(&mut d, &[key]); // F11 or an explicit output
			display.wait(&mut d, |_| is_fullscreen());
			let screen = &d.screens[output];
			assert_eq!(d.windows[0].output, Some(screen.id));
			assert_eq!(surface.current_state().size, Some(screen.rect.size));
			assert_eq!(d.origin(&d.windows[0]), screen.rect.loc);
			assert_eq!(
				d.paint_order(screen).next().unwrap().0,
				surface.wl_surface()
			);
			let x = f64::from(screen.rect.loc.x) + 100.;
			assert_eq!(d.hit((x, 20.).into()).unwrap().2, id);
			click(&mut d, x, 20.);
			display.wait(&mut d, |_| dir.path().join("clicked").exists());
			std::fs::remove_file(dir.path().join("clicked")).unwrap();
			chord(&mut d, &[9]); // Escape
			display.wait(&mut d, |_| !is_fullscreen());
			assert_eq!(d.windows[0].output, Some(d.screens[0].id));
			assert_eq!(surface.current_state().size, size);
			assert_eq!(
				surface.current_state().states.contains(State::Maximized),
				maximized
			);
			assert_eq!(d.origin(&d.windows[0]), origin);
			assert!(d.hit((100., 20.).into()).is_none());
			assert_eq!(
				d.seat.get_keyboard().unwrap().current_focus().as_ref(),
				Some(surface.wl_surface())
			);
			click(&mut d, 100., 100.);
			chord(&mut d, &[38]);
			for marker in ["clicked", "typed"] {
				let path = dir.path().join(marker);
				display.wait(&mut d, |_| path.exists());
				std::fs::remove_file(path).unwrap();
			}
		}
	}
	// Unplug the requested output while the video is still fullscreen.
	chord(&mut d, &[68]);
	display.wait(&mut d, |_| is_fullscreen());
	d.configure_nested((960, 600).into(), 1);
	display.wait(&mut d, |_| {
		surface.current_state().size == Some((960, 600).into())
	});
	assert!(is_fullscreen());
	assert_eq!(d.hit((100., 20.).into()).unwrap().2, id);
	d.focus_mode = Some("smithay-focus");
	d.request_lock();
	assert!(d.paint_order(&d.screens[0]).next().is_none());
	assert!(d.hit((100., 20.).into()).is_none());
	assert!(d.seat.get_keyboard().unwrap().current_focus().is_none());
}

#[test]
fn super_space_switches_once_and_reports_the_current_group() {
	use std::{io::Read, os::unix::net::UnixStream};
	let display = Display::<Desktop>::new().unwrap();
	let mut d = new_desktop(display.handle()).unwrap();
	d.configure_nested((960, 600).into(), 1);
	d.focus_mode = Some("smithay-focus");
	let (output, mut panel) = UnixStream::pair().unwrap();
	panel.set_nonblocking(true).unwrap();
	d.panel_channel = Some(output);
	d.publish_layout();
	let (logo, space) = (Keycode::new(133), Keycode::new(65));
	d.key(logo, Pressed, 1);
	d.key(space, Pressed, 2);
	d.key(space, Pressed, 3);
	d.key(logo, Released, 4);
	d.key(space, Released, 5);
	assert!(!d.launch_focus && d.consumed.is_empty());
	d.publish_layout(); // Panel reconnects.
	chord(&mut d, &[134, 65]);
	let mut groups = [0; 4];
	panel.read_exact(&mut groups).unwrap();
	assert_eq!(groups, [0, 1, 1, 0]);
	assert!(!d.launch_focus);
	chord(&mut d, &[133]);
	assert!(d.launch_focus);
}
