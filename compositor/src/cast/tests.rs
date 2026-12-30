//! Run a normal Wayland client on a private pair of outputs. Exercise the
//! real broker, not a process claiming to be org.freedesktop.portal.Desktop.
use super::*;
use crate::{
	ClientState, new_desktop, send_frames,
	tests::{TestClient, capture, chord},
};
use smithay::{
	backend::input::ButtonState,
	reexports::wayland_server::{Display, ListeningSocket},
};
use std::{env, path::PathBuf, process::Command, thread};

#[test]
#[ignore = "scripts/test-cast.sh owns the private bus and media server"]
fn private_portal() -> Result<()> {
	let root = PathBuf::from(env::var("AMELIE_CAST_TEST")?);
	assert_eq!(root, PathBuf::from(env::var("XDG_RUNTIME_DIR")?));
	let path = root.join("display");
	let socket = ListeningSocket::bind_absolute(path.clone())?;
	let mut renderer = capture::renderer()?;
	let (tx, rx) = channel::channel();
	portal::listen(tx)?;
	for mode in [
		"decline",
		"cancel",
		"stop",
		"close",
		"exit",
		"disconnect",
		"lock",
	] {
		let mut display = Display::<Desktop>::new()?;
		let mut d = new_desktop(display.handle())?;
		d.focus_mode = Some("smithay-focus");
		d.configure_nested((1280, 480).into(), 2);
		let mut child = TestClient(
			Command::new("python3")
				.env("WAYLAND_DISPLAY", &path)
				.arg(concat!(
					env!("CARGO_MANIFEST_DIR"),
					"/../scripts/test-cast.py"
				))
				.arg(mode)
				.spawn()?,
		);
		let start = Instant::now();
		let mut accepted = false;
		let mut moved = false;
		let mut stopped = false;
		let mut choice = false;
		loop {
			assert!(
				start.elapsed() < Duration::from_secs(30),
				"{mode} timed out"
			);
			while let Some(stream) = socket.accept()? {
				display
					.handle()
					.insert_client(stream, Arc::new(ClientState::default()))?;
			}
			d.dispatch_clients(&mut display)?;
			for screen in &d.screens {
				send_frames(&d, screen);
			}
			display.flush_clients()?;
			while let Ok(event) = rx.try_recv() {
				d.cast_event(event);
			}
			d.prepare_cast(&mut renderer);
			if d.choosing_cast() && !choice {
				choice = true;
				assert_eq!(d.windows.len(), 1);
				let image = capture::frame(&d, &mut renderer, "cast-choice.png")?;
				assert!(
					image
						.as_chunks::<4>()
						.0
						.iter()
						.any(|p| p[..3] == [117, 239, 208])
				);
				chord(&mut d, &[36]); // Plain Enter is never consent.
				assert!(d.choosing_cast());
				if mode == "decline" {
					chord(&mut d, &[9]);
					assert!(d.cast.is_none());
				} else if mode == "cancel" {
					std::fs::write(root.join("cancel.ready"), [])?;
				} else {
					chord(&mut d, &[23]); // Tab to the second screen.
				}
			}
			if mode == "cancel" && choice && d.cast.is_none() {
				std::fs::write(root.join("cancel.done"), [])?;
			}
			if mode != "cancel"
				&& !accepted
				&& let Some(Cast {
					phase: Phase::Choose { after, .. },
					..
				}) = &d.cast
				&& Instant::now() >= *after
			{
				accepted = true;
				if mode == "stop" {
					d.pointer_motion((1020., 300.).into(), 1);
					d.button(0x110, ButtonState::Pressed, 1);
					d.button(0x110, ButtonState::Released, 2);
				} else {
					chord(&mut d, &[37, 36]);
				}
				assert!(!d.choosing_cast());
				let image = capture::frame_on(&d, &mut renderer, "cast-stop.png", 1)?;
				assert!(
					image
						.as_chunks::<4>()
						.0
						.iter()
						.any(|p| p[..3] == [255, 171, 163])
				);
			}
			if !moved && root.join(format!("{mode}.move")).exists() {
				moved = true;
				chord(&mut d, &[64, 50, 114]);
				assert_eq!(d.windows[0].output, Some(d.screens[1].id));
			}
			if !stopped && root.join(format!("{mode}.seen")).exists() {
				stopped = true;
				match mode {
					"stop" => {
						d.pointer_motion((1000., 434.).into(), 4);
						d.button(0x110, ButtonState::Pressed, 4);
						d.button(0x110, ButtonState::Released, 5);
						assert!(d.cast.is_none());
					}
					"lock" => {
						d.request_lock();
						assert!(d.locked() && d.cast.is_none());
					}
					"disconnect" => {
						d.configure_nested((640, 480).into(), 1);
						assert!(d.cast.is_none());
					}
					_ => {}
				}
			}
			if let Some(status) = child.0.try_wait()? {
				assert!(status.success(), "{mode} exited {status}");
				assert!(choice && (matches!(mode, "decline" | "cancel") || (moved && stopped)));
				if d.cast.is_none() {
					break;
				}
			}
			thread::sleep(Duration::from_millis(6));
		}
	}
	Ok(())
}
