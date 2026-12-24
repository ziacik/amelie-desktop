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

struct Terminal(Child);

impl Drop for Terminal {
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
	desktop.resize((960, 600).into());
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
		Terminal(command.args(["sleep", "60"]).spawn().unwrap())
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
	assert!(desktop.switch_key.is_none());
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
