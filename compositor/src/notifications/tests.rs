//! Real D-Bus messages and GTK key events, with a private Wayland display.
use super::*;
use crate::{
	Server, send_frames,
	tests::{TestClient, capture, chord},
};
use calloop::{
	signals::Signals,
	timer::{TimeoutAction, Timer},
};
use smithay::backend::input::ButtonState::{Pressed, Released};
use std::{env, fs, path::PathBuf, process::Command};

struct Trial {
	root: PathBuf,
	server: Server<()>,
	client: TestClient,
	renderer: GlesRenderer,
}

impl Trial {
	fn new() -> Result<Self> {
		let root = env::var("AMELIE_NOTIFICATION_TEST")?;
		assert!(root.starts_with("/tmp/amelie-notifications."));
		assert_eq!(root, env::var("HOME")?);
		assert_eq!(root, env::var("XDG_RUNTIME_DIR")?);
		let bus = env::var("DBUS_SESSION_BUS_ADDRESS")?;
		assert!(bus.starts_with(&format!("unix:path={root}/bus")) && !bus.contains(';'));
		let mut server = Server::bind((), Signals::new(&[])?, "amelie-notifications".into())?;
		let handle = server.events.handle();
		handle.insert_source(Timer::immediate(), |_, _, _| {
			TimeoutAction::ToDuration(Duration::from_millis(12))
		})?;
		let d = &mut server.state.desktop;
		d.focus_mode = Some("smithay-focus");
		d.configure_nested((1440, 900).into(), 1);
		d.notifications = Some(Notifications::start(&handle)?);
		let client = TestClient(
			Command::new("/usr/bin/python3")
				.args([
					"-I",
					concat!(
						env!("CARGO_MANIFEST_DIR"),
						"/../scripts/test-notifications.py"
					),
				])
				.env("WAYLAND_DISPLAY", &server.name)
				.spawn()?,
		);
		Ok(Self {
			root: root.into(),
			server,
			client,
			renderer: capture::renderer()?,
		})
	}

	fn d(&mut self) -> &mut Desktop {
		&mut self.server.state.desktop
	}

	fn n(&self) -> &Notifications {
		self.server.state.desktop.notifications.as_ref().unwrap()
	}

	fn mark(&self, name: &str) {
		fs::write(self.root.join(name), b"").unwrap();
	}

	#[track_caller]
	fn until(&mut self, ready: impl Fn(&mut Self) -> bool) {
		let start = Instant::now();
		loop {
			self.server.dispatch().unwrap();
			let d = &self.server.state.desktop;
			send_frames(d, &d.screens[0]);
			if ready(self) {
				return;
			}
			assert!(
				self.client.0.try_wait().unwrap().is_none(),
				"test client ended"
			);
			assert!(
				start.elapsed() < Duration::from_secs(8),
				"current {:?}, pending {}, shown {}, locked {}",
				self.n().queue.current().map(|e| &e.notice.card.summary),
				self.n().pending,
				self.n().visible().is_some(),
				self.server.state.desktop.locked()
			);
		}
	}

	#[track_caller]
	fn wait(&mut self, name: &str) {
		self.until(|s| s.root.join(name).exists());
	}

	#[track_caller]
	fn see(&mut self, text: &str, index: usize) {
		self.until(|s| {
			let n = s.n();
			n.queue.current().is_some_and(|e| {
				e.notice.card.summary == text
					&& e.index == index
					&& n.shown.as_ref().is_some_and(|card| {
						card.look.ticket == e.ticket
							&& card.since.elapsed() >= Duration::from_millis(215)
					})
			})
		});
	}

	fn frame(&mut self, name: &str) -> Vec<u8> {
		capture::frame(&self.server.state.desktop, &mut self.renderer, name).unwrap()
	}

	fn captured(&mut self, area: Rect) -> Vec<u8> {
		self.server
			.state
			.desktop
			.read_monitor(&mut self.renderer, area)
			.unwrap()
			.into_raw()
	}

	fn press(&mut self, x: i32, y: i32) {
		let bounds = self.n().visible().unwrap().bounds;
		let point = bounds.loc + Position::from((x, y));
		self.d().pointer_motion(point.to_f64(), 1);
		self.d().button(0x110, Pressed, 2);
	}

	fn release(&mut self) {
		self.d().button(0x110, Released, 3);
	}

	fn click(&mut self, x: i32, y: i32) {
		self.press(x, y);
		self.release();
	}
}

#[test]
#[ignore = "scripts/test-notifications.sh provides an isolated session bus and desktop"]
fn private_notifications() -> Result<()> {
	let mut t = Trial::new()?;
	t.until(|s| s.server.state.desktop.windows.len() == 1);
	let keyboard = t.d().seat.get_keyboard().unwrap();
	let focused = keyboard.current_focus().expect("typing target");
	let area = Rect::new((992, 92).into(), SIZE.into());
	let clean = t.captured(area);
	chord(t.d(), &[38]);
	t.wait("first");
	t.see("Stretnutie pred galériou", 0);
	assert_eq!(keyboard.current_focus(), Some(focused.clone()));
	assert_eq!(t.n().visible().unwrap().bounds, area);
	assert_eq!(t.captured(area), clean);
	let shown = t.frame("notification-calendar.png");
	let pixel = (1440 * 120 + 1100) * 4;
	assert_ne!(
		shown[pixel..pixel + 3],
		clean[(416 * 28 + 108) * 4..(416 * 28 + 108) * 4 + 3]
	);
	// Keep the card readable on both reference backgrounds and a pattern.
	let card_pixel = (1440 * 120 + 1008) * 4;
	t.mark("bright");
	t.until(|s| s.captured(area)[0] > 240);
	let bright = t.frame("notification-bright.png");
	t.mark("busy");
	t.until(|s| {
		let bg = s.captured(area);
		bg[0] != bg[4 * 50] && bg[0] < 250
	});
	let busy = t.frame("notification-busy.png");
	for scene in [bright, busy] {
		assert_eq!(
			scene[card_pixel..card_pixel + 3],
			shown[card_pixel..card_pixel + 3]
		);
	}
	t.mark("dark");
	t.until(|s| s.captured(area) == clean);
	t.press(273, 164);
	assert!(t.n().held.is_some());
	t.mark("replace");
	t.wait("second");
	t.see("Stretnutie v parku", 0);
	t.release();
	assert!(t.n().held.is_none());
	assert_ne!(shown, t.frame("notification-replaced.png"));
	assert_eq!(keyboard.current_focus(), Some(focused.clone()));
	chord(t.d(), &[56]);
	t.wait("typed-ab");
	t.click(388, 24);
	t.mark("dismissed");
	t.see("Termín potvrdený", 0);
	t.click(270, 165);
	t.see("Stretnutie s tímom", 0);
	t.click(375, 163);
	t.see("Stretnutie s tímom", 1);
	t.frame("notification-actions.png");
	t.click(255, 164);
	t.wait("resident");
	assert!(t.n().visible().is_some());
	t.click(152, 165);
	t.until(|s| s.n().visible().is_none());
	t.mark("snoozed");
	t.wait("updated-snooze");
	assert!(t.n().queue.current().is_none());
	assert_eq!(t.captured(area), clean);
	assert!(t.n().timeout().unwrap() > Duration::from_secs(290));
	t.mark("close-snooze");
	t.see("Bez akcie", 0);
	t.click(270, 165);
	t.mark("no-action");
	t.wait("no-action-checked");
	t.click(388, 24);
	t.d().pointer_motion((120., 460.).into(), 4);
	t.mark("hover-test");
	t.see("Čítam oznámenie", 0);
	let current = t.n().queue.current().unwrap().ticket;
	for (x, y, duration) in [(100, 88, 1100), (10, 95, 140), (270, 165, 310)] {
		t.d()
			.pointer_motion((area.loc + Position::from((x, y))).to_f64(), 5);
		let start = Instant::now();
		t.until(|s| {
			assert_eq!(s.n().queue.current().map(|e| e.ticket), Some(current));
			assert!(s.n().visible().is_some() && s.n().timeout().is_none());
			assert_eq!(keyboard.current_focus(), Some(focused.clone()));
			start.elapsed() >= Duration::from_millis(duration)
		});
	}
	t.mark("reading");
	t.wait("still-visible");
	t.d().pointer_motion((120., 460.).into(), 6);
	t.see("Na odvolanie", 0);
	t.d().pointer_motion((1150., 189.).into(), 7);
	t.until(|s| s.n().timeout().is_none());
	t.mark("withdraw");
	t.until(|s| s.n().visible().is_none());
	t.d().pointer_motion((120., 460.).into(), 8);
	t.mark("untouched");
	t.see("Len na chvíľu", 0);
	t.wait("expired");
	t.see("Súkromný text", 0);
	assert_eq!(keyboard.current_focus(), Some(focused.clone()));
	t.press(270, 165);
	t.d().request_lock();
	assert!(t.d().locked());
	assert!(!t.d().notification_at((1262, 257).into()));
	let locked = t.frame("notification-locked.png");
	assert!(locked.as_chunks::<4>().0.iter().all(|p| p == &locked[..4]));
	t.mark("locked");
	t.wait("private");
	let start = Instant::now();
	t.until(|_| start.elapsed() > Duration::from_millis(550));
	assert!(t.n().visible().is_none());
	assert_eq!(locked, t.frame("notification-private.png"));
	t.mark("still-locked");
	t.wait("unlock");
	// This fixture has no PAM process. End the simulated lock and verify
	// that the waiting notification is presented before its timer starts.
	t.d().pointer_motion((120., 460.).into(), 10);
	t.d().guard = None;
	t.d().layout();
	t.see("Skrytá pripomienka", 0);
	assert_eq!(keyboard.current_focus(), Some(focused));
	chord(t.d(), &[54]);
	t.see("Skúška oznámenia", 0);
	t.click(270, 165);
	t.wait("done");
	assert!(t.client.0.wait()?.success());
	assert!(t.n().visible().is_none());
	Ok(())
}
