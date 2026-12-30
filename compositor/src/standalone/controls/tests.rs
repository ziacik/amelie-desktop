use super::*;
mod settings;
use KeyState::{Pressed, Released};
use std::{fs, os::unix::fs::PermissionsExt};

fn code(evdev: u32) -> Keycode {
	Keycode::new(evdev + 8)
}

#[test]
fn routes_hardware_keys_and_consumes_both_edges() {
	let (mut controls, rx) = Controls::channel();
	assert!(!controls.input(code(30), Pressed));
	assert!(!controls.input(code(30), Released));
	for (raw, key) in [
		(113, Key::Audio(Audio::Mute)),
		(114, Key::Audio(Audio::Lower)),
		(115, Key::Audio(Audio::Raise)),
		(248, Key::Audio(Audio::MuteMic)),
		(224, Key::Brightness(Brightness::Dim)),
		(225, Key::Brightness(Brightness::Brighten)),
		(228, Key::Brightness(Brightness::ToggleKeyboard)),
		(229, Key::Brightness(Brightness::DimKeyboard)),
		(230, Key::Brightness(Brightness::BrightenKeyboard)),
	] {
		assert!(controls.input(code(raw), Pressed));
		assert!(controls.input(code(raw), Pressed));
		assert!(controls.input(code(raw), Released));
		let press = rx.try_recv().unwrap();
		assert_eq!(press.key, key);
		assert_eq!(press.held.strong_count(), 0);
		assert!(rx.try_recv().is_err());
	}
}

#[test]
fn repeats_until_release_or_seat_loss_but_never_repeats_a_toggle() {
	let (mut controls, rx) = Controls::channel();
	let dir = tempfile::tempdir().unwrap();
	let panel = dir.path().join("panel");
	let (tx, events) = mpsc::channel();
	let (resume, wait) = mpsc::channel();
	let worker = thread::spawn(move || {
		run(rx, &panel, |key| {
			tx.send(key).unwrap();
			wait.recv_timeout(Duration::from_secs(3)).unwrap();
			Ok(("Jas", Some(50)))
		})
	});
	let next = || events.recv_timeout(Duration::from_secs(3)).unwrap();
	for (raw, key) in [
		(228, Key::Brightness(Brightness::ToggleKeyboard)),
		(113, Key::Audio(Audio::Mute)),
		(248, Key::Audio(Audio::MuteMic)),
	] {
		controls.input(code(raw), Pressed);
		assert_eq!(next(), key);
		resume.send(()).unwrap();
	}
	for (raw, key) in [
		(225, Key::Brightness(Brightness::Brighten)),
		(229, Key::Brightness(Brightness::DimKeyboard)),
		(115, Key::Audio(Audio::Raise)),
		(114, Key::Audio(Audio::Lower)),
	] {
		controls.input(code(raw), Pressed);
		assert_eq!(next(), key);
		resume.send(()).unwrap();
		assert_eq!(next(), key);
		if raw == 225 || raw == 115 {
			controls.input(code(raw), Released);
		} else {
			controls.reset();
		}
		resume.send(()).unwrap();
		assert_eq!(
			events.recv_timeout(INTERVAL * 3),
			Err(RecvTimeoutError::Timeout)
		);
	}
	controls.input(code(228), Pressed);
	assert_eq!(next(), Key::Brightness(Brightness::ToggleKeyboard));
	resume.send(()).unwrap();
	drop(controls);
	worker.join().unwrap();
}

#[test]
fn a_new_seat_discards_queued_work_but_a_quick_tap_updates_the_panel() {
	let dir = tempfile::tempdir().unwrap();
	let panel = dir.path().join("panel");
	let socket = UnixDatagram::bind(&panel).unwrap();
	socket
		.set_read_timeout(Some(Duration::from_secs(3)))
		.unwrap();
	let (mut controls, rx) = Controls::channel();
	controls.input(code(225), Pressed);
	controls.reset();
	for raw in [224, 230] {
		controls.input(code(raw), Pressed);
		controls.input(code(raw), Released);
	}
	let worker = thread::spawn(move || {
		run(rx, &panel, |key| match key {
			Key::Brightness(Brightness::Dim) => Err(io::ErrorKind::PermissionDenied.into()),
			Key::Brightness(Brightness::BrightenKeyboard) => Ok(("Klávesnica", Some(67))),
			_ => panic!("unexpected key"),
		});
	});
	let mut buf = [0; 64];
	let n = socket.recv(&mut buf).unwrap();
	assert_eq!(&buf[..n], "Klávesnica\t67".as_bytes());
	drop(controls);
	worker.join().unwrap();
}

#[test]
fn independent_levels_limits_and_readback() {
	let dir = tempfile::tempdir().unwrap();
	let root = dir.path();
	let program = root.join("brightnessctl");
	fs::write(
		&program,
		r#"#!/bin/sh
set -eu
test "$1 $2 $4 $6" = "-q -c -d set"
echo "$7" > "${0%/*}/$3/$5/brightness"
"#,
	)
	.unwrap();
	fs::set_permissions(&program, fs::Permissions::from_mode(0o700)).unwrap();
	let adjust = |key| brightness::change(key, root, &program);
	let device = |name, current: &str, max: &str| {
		let path = root.join(name);
		fs::create_dir_all(&path).unwrap();
		fs::write(path.join("brightness"), current).unwrap();
		fs::write(path.join("max_brightness"), max).unwrap();
	};
	device("leds/input::capslock", "1", "1");
	assert!(adjust(Brightness::ToggleKeyboard).is_err());
	assert!(adjust(Brightness::Dim).is_err());
	device("backlight/intel_backlight", "200", "400");
	device("leds/vendor::kbd_backlight", "1", "3");
	assert_eq!(adjust(Brightness::Brighten).unwrap(), ("Jas", 55));
	assert_eq!(
		adjust(Brightness::BrightenKeyboard).unwrap(),
		("Klávesnica", 67)
	);
	assert_eq!(adjust(Brightness::Dim).unwrap(), ("Jas", 50));
	assert_eq!(adjust(Brightness::DimKeyboard).unwrap().1, 33);
	assert_eq!(adjust(Brightness::ToggleKeyboard).unwrap().1, 0);
	assert_eq!(adjust(Brightness::DimKeyboard).unwrap().1, 0);
	assert_eq!(adjust(Brightness::ToggleKeyboard).unwrap().1, 100);
	assert_eq!(adjust(Brightness::BrightenKeyboard).unwrap().1, 100);
	device("backlight/intel_backlight", "393", "400");
	assert_eq!(adjust(Brightness::Brighten).unwrap().1, 100);
	device("backlight/intel_backlight", "2", "400");
	adjust(Brightness::Dim).unwrap();
	assert_eq!(
		fs::read_to_string(root.join("backlight/intel_backlight/brightness")).unwrap(),
		"1\n"
	);
	for program in ["/bin/false", "/bin/true"] {
		assert!(brightness::change(Brightness::Brighten, root, Path::new(program)).is_err());
	}
}
