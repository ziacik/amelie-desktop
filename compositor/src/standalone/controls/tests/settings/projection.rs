//! Two outputs, the real Settings process, a private desktop portal and a
//! loopback receiver. No captures from the login session or physical radios.
use super::*;
use crate::tests::TestClient;
use std::{path::PathBuf, process::Command};

struct Trial {
	root: PathBuf,
	server: Server<()>,
	renderer: GlesRenderer,
}

impl Trial {
	fn new() -> Result<Self> {
		let root = env::var("AMELIE_PROJECTION_TEST")?;
		assert!(root.starts_with("/tmp/amelie-projection."));
		assert_eq!(root, env::var("HOME")?);
		assert_eq!(root, env::var("XDG_RUNTIME_DIR")?);
		let bus = env::var("DBUS_SYSTEM_BUS_ADDRESS")?;
		assert!(bus.starts_with(&format!("unix:path={root}/bus")) && !bus.contains(';'));
		assert_ne!(bus, env::var("DBUS_SESSION_BUS_ADDRESS")?);
		let mut server = Server::bind((), Signals::new(&[])?, "amelie-projection".into())?;
		server
			.events
			.handle()
			.insert_source(Timer::immediate(), |_, _, _| {
				TimeoutAction::ToDuration(Duration::from_millis(12))
			})?;
		server.state.desktop.focus_mode = Some("smithay-focus");
		server.state.desktop.configure_nested((2880, 900).into(), 2);
		crate::cast::start(&server.events.handle())?;
		server.launch_panel()?;
		Ok(Self {
			root: root.into(),
			server,
			renderer: capture::renderer()?,
		})
	}

	fn d(&mut self) -> &mut Desktop {
		&mut self.server.state.desktop
	}

	fn event(&self, name: &str) -> bool {
		fs::read_to_string(self.root.join("events"))
			.unwrap()
			.lines()
			.any(|e| e == name)
	}

	#[track_caller]
	fn until(&mut self, mut ready: impl FnMut(&mut Self) -> bool) {
		let now = Instant::now();
		loop {
			self.server.dispatch().unwrap();
			let d = &mut self.server.state.desktop;
			for output in &d.screens {
				send_frames(d, output);
			}
			d.prepare_cast(&mut self.renderer);
			if ready(self) {
				break;
			}
			if now.elapsed() > Duration::from_secs(32) {
				self.save("projection-failed.png");
				panic!(
					"No expected frame or event, service events {:?}",
					fs::read_to_string(self.root.join("events"))
				);
			}
		}
	}

	fn save(&mut self, name: &str) {
		capture::frame(&self.server.state.desktop, &mut self.renderer, name).unwrap();
	}

	fn color(&mut self, x: i32, y: i32, w: i32, h: i32) -> usize {
		accent(
			&self
				.server
				.state
				.desktop
				.read_monitor(&mut self.renderer, Rect::new((x, y).into(), (w, h).into()))
				.unwrap(),
		)
	}

	fn list_ready(&mut self) -> bool {
		// The status page also has an accent heading and an outlined button.
		// Wait for all three rows, including after the available TV returns.
		self.color(672, 295, 58, 32) > 25
			&& self
				.server
				.state
				.desktop
				.read_monitor(
					&mut self.renderer,
					Rect::new((535, 492).into(), (150, 25).into()),
				)
				.unwrap()
				.as_chunks::<4>()
				.0
				.iter()
				.filter(|p| p[0] > 170)
				.count()
				> 60
	}

	fn delay(&mut self, millis: u64) {
		let start = Instant::now();
		self.until(|_| start.elapsed() >= Duration::from_millis(millis));
	}

	fn open(&mut self) {
		self.until(|s| !s.d().visible_layers.is_empty());
		self.delay(260);
		click(self.d(), 354., 43.);
		self.until(|s| s.d().windows.len() == 1 && s.d().panel_title.contains("Nastavenia"));
		click(self.d(), 380., 530.);
		self.until(|s| s.color(530, 295, 250, 32) > 40);
		self.save("projection-ready.png");
		click(self.d(), 596., 349.);
		self.until(|s| s.event("find"));
		let started = Instant::now();
		// The first operation returns at once but finds no peers. Wait for
		// the growing accent bar. A second click cannot start another scan.
		self.until(|s| s.color(725, 337, 360, 32) > 85);
		assert!(!self.list_ready());
		self.save("projection-search.png");
		click(self.d(), 596., 349.);
		self.until(|s| s.color(725, 337, 360, 32) > 1400);
		self.until(|s| {
			s.event("final-read")
				&& s.color(725, 337, 360, 32) == 0
				// Wait for the wider rescan button, past the transitional
				// frame asking NetworkManager for its final list.
				&& s.server.state.desktop.read_monitor(&mut s.renderer,
					Rect::new((680, 336).into(), (1, 1).into())).unwrap()[(0, 0)][1] >= 51
		});
		assert!(started.elapsed() >= Duration::from_secs(19));
		assert!(!self.event("again"));
		self.save("projection-empty.png");
		click(self.d(), 596., 349.);
		self.until(|s| s.event("again"));
		self.until(|s| s.event("found") && s.list_ready());
		assert!(self.color(725, 337, 360, 32) > 50);
		self.save("projection-list.png");
	}

	fn select(&mut self) {
		self.until(Self::list_ready);
		click(self.d(), 599., 411.);
		self.until(|s| s.color(828, 691, 15, 36) > 40 && s.color(530, 295, 250, 32) == 0);
		self.save("projection-review.png");
	}

	fn grant(&mut self, allow: bool) {
		chord(self.d(), &[36]);
		self.until(|s| s.d().choosing_cast());
		assert!(!self.event("pair"));
		self.save("projection-picker.png");
		if !allow {
			chord(self.d(), &[9]);
			self.until(|s| s.d().cast.is_none() && s.list_ready());
			assert!(!self.event("pair"));
			return;
		}
		chord(self.d(), &[23]);
		if self.root.join("change-after-choice").exists() {
			fs::write(self.root.join("chosen"), []).unwrap();
		}
		self.delay(if self.root.join("denied").exists() {
			4300
		} else {
			400
		});
		chord(self.d(), &[37, 36]);
		self.until(|s| s.d().cast_stop().is_some());
	}

	fn project(&mut self, mode: &str) -> Result<()> {
		fs::write(self.root.join("events"), [])?;
		for flag in ["move", "seen"] {
			let path = self.root.join(flag);
			if path.exists() {
				fs::remove_file(path)?;
			}
		}
		self.select();
		self.grant(true);
		self.until(|s| s.event("pair"));
		if mode == "cancel" {
			// NetworkManager has the request but has not replied. Stop sharing
			// through the compositor before any receiver can connect.
			let pos = self.d().cast_stop().unwrap().loc;
			click(self.d(), f64::from(pos.x + 185), f64::from(pos.y + 25));
			self.until(|s| s.event("end") && s.d().cast.is_none() && s.list_ready());
			assert_eq!(fs::read_to_string(self.root.join("events"))?, "pair\nend\n");
			return Ok(());
		}
		let mut sink = TestClient(
			Command::new("/usr/bin/python3")
				.env("WAYLAND_DISPLAY", &self.server.name)
				.args([
					"-I",
					concat!(env!("CARGO_MANIFEST_DIR"), "/../scripts/test-projection.py"),
					mode,
				])
				.spawn()?,
		);
		self.until(|s| s.root.join("move").exists() && s.d().windows.len() == 2);
		chord(self.d(), &[64, 50, 114]);
		self.until(|s| s.root.join("seen").exists());
		assert!(!self.event("end") || mode == "loss");
		match mode {
			"stop" => {
				self.save("projection-live.png");
				let screen = &self.server.state.desktop;
				capture::frame_on(screen, &mut self.renderer, "projection-output.png", 1)?;
				let pos = self.d().cast_stop().unwrap().loc;
				click(self.d(), f64::from(pos.x + 185), f64::from(pos.y + 25));
			}
			"unplug" => self.d().configure_nested((1440, 900).into(), 1),
			"vanish" => fs::write(self.root.join("vanished"), [])?,
			"lock" => {
				self.d().request_lock();
				assert!(self.d().locked() && self.d().cast.is_none());
			}
			"settings" => click(self.d(), 959., 705.),
			"loss" => (),
			_ => unreachable!(),
		}
		self.until(|s| s.event("end") && s.d().cast.is_none() && s.d().windows.len() == 1);
		self.until(|_| {
			sink.0.try_wait().unwrap().is_some_and(|status| {
				assert!(status.success());
				true
			})
		});
		if mode == "unplug" {
			self.d().configure_nested((2880, 900).into(), 2);
		}
		if mode == "vanish" {
			fs::remove_file(self.root.join("vanished"))?;
		}
		if mode != "lock" {
			self.until(Self::list_ready);
		}
		assert_eq!(fs::read_to_string(self.root.join("events"))?, "pair\nend\n");
		Ok(())
	}
}

#[test]
#[ignore = "scripts/test-projection.sh supplies synthetic Wi-Fi Direct, portal and receiver"]
fn project_to_receiver() -> Result<()> {
	let mut trial = Trial::new()?;
	trial.open();
	trial.select();
	chord(trial.d(), &[9]);
	trial.until(Trial::list_ready);
	assert!(!trial.event("pair"));
	trial.select();
	trial.grant(false);
	// A receiver that vanished while the portal chooser was visible must
	// not get a network activation or an encoded frame.
	trial.select();
	fs::write(trial.root.join("change-after-choice"), [])?;
	trial.grant(true);
	trial.until(|s| s.event("changed") && s.d().cast.is_none());
	assert!(!trial.event("pair"));
	fs::remove_file(trial.root.join("change-after-choice"))?;
	fs::write(trial.root.join("denied"), [])?;
	trial.select();
	trial.grant(true);
	trial.until(|s| s.event("denied") && s.d().cast.is_none() && s.list_ready());
	fs::remove_file(trial.root.join("denied"))?;
	trial.save("projection-denied.png");
	fs::write(trial.root.join("pending"), [])?;
	trial.project("cancel")?;
	fs::remove_file(trial.root.join("pending"))?;
	for mode in ["stop", "loss", "unplug", "settings", "vanish", "lock"] {
		trial.project(mode)?;
	}
	// The last case leaves the synthetic seat locked. Ask the test
	// client to exit through its toplevel instead of sending more input.
	trial.d().windows[0].surface.send_close();
	trial.until(|s| s.d().windows.is_empty());
	trial
		.d()
		.panel_channel
		.take()
		.unwrap()
		.shutdown(std::net::Shutdown::Write)?;
	trial.until(|s| s.d().panel_pid.is_none());
	Ok(())
}
