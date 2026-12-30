//! Exercise the real listener and the same offscreen renderer as screen
//! sharing. The private authority and authentication responses are test-only.
use super::*;
use crate::{
	new_desktop,
	tests::{capture, chord, map_terminal},
};
use calloop::EventLoop;
use smithay::{
	backend::input::{ButtonState, KeyState},
	input::keyboard::Keycode,
	reexports::wayland_server::{Display, ListeningSocket},
};
use std::{env, fs, path::PathBuf};

fn prompt(d: &Desktop) -> Option<&Dialog> {
	d.agent.as_ref()?.prompt.as_ref()
}

struct Seat {
	root: PathBuf,
	events: EventLoop<'static, State<()>>,
	state: State<()>,
}

impl Seat {
	fn wait(&mut self, what: &str, ready: impl Fn(&Desktop) -> bool) -> Result<()> {
		let start = Instant::now();
		while !ready(&self.state.desktop) {
			assert!(
				start.elapsed() < Duration::from_secs(8),
				"Timed out waiting for {what}"
			);
			self.events
				.dispatch(Duration::from_millis(10), &mut self.state)?;
		}
		Ok(())
	}

	fn stage(&mut self, stage: Stage) -> Result<()> {
		self.wait("agent stage", |d| {
			prompt(d).is_some_and(|p| p.stage == stage && Instant::now() >= p.accept_after)
		})
	}

	fn start(&mut self, name: &str) -> Result<()> {
		fs::write(self.root.join(format!("{name}.start")), [])?;
		self.stage(Stage::Review)
	}

	fn done(&mut self, name: &str) -> Result<()> {
		let done = self.root.join(format!("{name}.done"));
		self.wait(name, |d| !d.authorizing() && done.exists())
	}

	fn begin(&mut self) -> Result<()> {
		chord(&mut self.state.desktop, &[37, 36]);
		self.stage(Stage::Secret)
	}
}

#[test]
#[ignore = "scripts/test-polkit.sh binds a private authority and a synthetic PAM conversation"]
fn private_agent() -> Result<()> {
	let root = PathBuf::from(env::var("AMELIE_POLKIT_TEST")?);
	assert_eq!(root, PathBuf::from(env::var("XDG_RUNTIME_DIR")?));
	assert_eq!(
		env::var("DBUS_SYSTEM_BUS_ADDRESS")?,
		env::var("DBUS_SESSION_BUS_ADDRESS")?
	);
	let path = root.join("display");
	let socket = ListeningSocket::bind_absolute(path.clone())?;
	let mut display = Display::<Desktop>::new()?;
	let mut d = new_desktop(display.handle())?;
	d.focus_mode = Some("smithay-focus");
	d.configure_nested((1600, 600).into(), 2);
	let _client = map_terminal(&socket, &path, &mut display, &mut d);
	let keyboard = d.seat.get_keyboard().unwrap();
	let client = keyboard.current_focus().expect("mapped terminal");
	let events = EventLoop::try_new()?;
	let mut cmd = Command::new("python3");
	cmd.arg(concat!(
		env!("CARGO_MANIFEST_DIR"),
		"/../scripts/test-polkit.py"
	))
	.arg(root.join("agent"))
	.arg("--disconnect");
	d.agent = Some(attach(&events.handle(), &mut cmd)?);
	let mut renderer = capture::renderer()?;
	d.pointer_motion((40., 230.).into(), 1);
	let output = d.screens[0].rect;
	let base = d.read_monitor(&mut renderer, output)?;
	let mut seat = Seat {
		root,
		events,
		state: State {
			desktop: d,
			backend: (),
		},
	};
	seat.start("disconnect")?;
	seat.begin()?;
	fs::write(seat.root.join("disconnect.now"), [])?;
	seat.stage(Stage::Cancelled)?;
	seat.wait("helper exit", |d| d.agent.as_ref().unwrap().input.is_none())?;
	assert!(keyboard.current_focus().is_none());
	chord(&mut seat.state.desktop, &[9]);
	assert!(keyboard.current_focus().is_some());
	assert!(seat.root.join("--disconnect.done").exists());
	let mut cmd = Command::new("python3");
	cmd.arg(concat!(
		env!("CARGO_MANIFEST_DIR"),
		"/../scripts/test-polkit.py"
	))
	.arg(seat.root.join("agent"))
	.arg("--graphical");
	seat.state.desktop.agent = Some(attach(&seat.events.handle(), &mut cmd)?);
	if env::var_os("AMELIE_TEST_PAMAC").is_some() {
		seat.start("pamac")?;
		seat.begin()?;
		chord(&mut seat.state.desktop, &[9]);
		seat.done("pamac")?;
		println!("Installed Pamac client received denial after Escape on the isolated seat");
	}
	seat.start("submit")?;
	let d = &mut seat.state.desktop;
	assert!(keyboard.current_focus().is_none());
	assert!(d.seat.get_pointer().unwrap().current_focus().is_none());
	assert!(d.clipboard_owner.is_none());
	assert!(prompt(d).unwrap().multiple);
	let rendered = capture::frame(d, &mut renderer, "authorization-review.png")?;
	assert_ne!(rendered, base.as_raw().as_slice());
	assert!(d.read_monitor(&mut renderer, output)? == base);
	chord(d, &[36]);
	assert!(!prompt(d).unwrap().waiting);
	chord(d, &[114]);
	seat.wait("second identity", |d| {
		prompt(d).is_some_and(|p| p.step == 2)
	})?;
	seat.stage(Stage::Review)?;
	seat.begin()?;
	let d = &mut seat.state.desktop;
	let empty = capture::frame(d, &mut renderer, "authorization-empty.png")?;
	for key in [133, 107, 38, 39, 40, 22] {
		chord(d, &[key]);
	}
	chord(d, &[37, 55]); // Ctrl+V
	chord(d, &[64, 23]);
	d.start_capture(true);
	assert!(!d.launch_focus && d.capture.picker.is_none() && d.selection.is_none());
	assert_eq!(prompt(d).unwrap().count, 2);
	assert!(keyboard.current_focus().is_none());
	let typed = capture::frame(d, &mut renderer, "authorization-typing.png")?;
	// Only the two mask dots survive Backspace. Check the actual composed
	// pixels so a card covering its own field can't pass the input test.
	let origin = prompt(d).unwrap().bounds.loc - output.loc + Position::from(ui::DOT_ORIGIN);
	let mut changed = [0; 2];
	for (i, (a, b)) in empty
		.as_chunks::<4>()
		.0
		.iter()
		.zip(typed.as_chunks::<4>().0)
		.enumerate()
	{
		if a == b {
			continue;
		}
		let x = i as i32 % output.size.w - origin.x;
		let y = i as i32 / output.size.w - origin.y;
		assert!((0..ui::DOT.1).contains(&y) && x >= 0 && x % 12 < ui::DOT.0);
		changed[(x / 12) as usize] += 1;
	}
	assert!(changed.iter().all(|n| *n >= 30), "{changed:?}");
	assert!(d.read_monitor(&mut renderer, output)? == base);
	chord(d, &[36]);
	seat.stage(Stage::Retry)?;
	capture::frame(
		&seat.state.desktop,
		&mut renderer,
		"authorization-retry.png",
	)?;
	seat.begin()?;
	let d = &mut seat.state.desktop;
	assert_eq!(prompt(d).unwrap().count, 0);
	chord(d, &[56]);
	chord(d, &[27]);
	d.auth_key(Keysym::aacute, false, true);
	chord(d, &[57]);
	chord(d, &[38]);
	chord(d, &[36]);
	seat.done("submit")?;
	assert_eq!(keyboard.current_focus(), Some(client.clone()));

	seat.start("withdraw")?;
	seat.begin()?;
	let d = &mut seat.state.desktop;
	d.key(Keycode::new(38), KeyState::Pressed, 5);
	fs::write(seat.root.join("withdraw.now"), [])?;
	seat.stage(Stage::Cancelled)?;
	let d = &mut seat.state.desktop;
	chord(d, &[39]);
	assert!(keyboard.current_focus().is_none());
	assert_eq!(prompt(d).unwrap().count, 0);
	chord(d, &[9]);
	d.key(Keycode::new(38), KeyState::Released, 6);
	seat.done("withdraw")?;
	assert_eq!(keyboard.current_focus(), Some(client));

	seat.start("click")?;
	let d = &mut seat.state.desktop;
	let at = prompt(d).unwrap().bounds.loc + Position::from((124, 315));
	d.pointer_motion(at.to_f64(), 7);
	d.button(0x110, ButtonState::Pressed, 8);
	d.button(0x110, ButtonState::Released, 9);
	seat.done("click")?;

	seat.start("switch")?;
	seat.begin()?;
	seat.state.desktop.host_focus(false);
	seat.done("switch")?;
	fs::write(seat.root.join("background.start"), [])?;
	seat.done("background")?;
	seat.state.desktop.host_focus(true);

	seat.start("lock")?;
	seat.begin()?;
	chord(&mut seat.state.desktop, &[133, 46]);
	assert!(seat.state.desktop.locked());
	seat.done("lock")?;
	fs::write(seat.root.join("locked.start"), [])?;
	seat.done("locked")?;
	seat.done("--graphical")?;
	assert!(
		seat.state
			.desktop
			.read_monitor(&mut renderer, output)
			.is_err()
	);
	assert!(seat.state.desktop.locked());
	Ok(())
}
