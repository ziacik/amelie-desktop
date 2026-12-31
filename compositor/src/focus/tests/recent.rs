use super::*;
use crate::geometry::Rect;
use smithay::backend::renderer::gles::GlesRenderer;

fn accented(d: &Desktop, renderer: &mut GlesRenderer, x: i32, y: i32, width: i32) -> usize {
	let rect = Rect::new((x, y).into(), (width, 1).into());
	d.read_monitor(renderer, rect)
		.unwrap()
		.as_raw()
		.as_chunks::<4>()
		.0
		.iter()
		.filter(|p| p[..3] == [117, 239, 208])
		.count()
}

fn step(
	server: &mut Server<()>,
	renderer: &mut GlesRenderer,
	keys: &[u32],
	previous: &[u8],
) -> Vec<u8> {
	chord(&mut server.state.desktop, keys);
	// The loading stage has no approval button. Never press through a
	// stage before the new question and affirmative button are both visible.
	let mut header = Vec::new();
	wait(server, |d| {
		if d.exclusive.is_none() || accented(d, renderer, 939, 784, 160) < 130 {
			return false;
		}
		header = d
			.read_monitor(renderer, Rect::new((350, 370).into(), (640, 36).into()))
			.unwrap()
			.into_raw();
		header != previous
	});
	header
}

fn start(server: &mut Server<()>, renderer: &mut GlesRenderer) -> Result<Vec<u8>> {
	let share = step(server, renderer, &[37, 36], &[]);
	capture::frame(&server.state.desktop, renderer, "recent-request.png")?;
	let permit = step(server, renderer, &[36], &share);
	capture::frame(&server.state.desktop, renderer, "recent-consent.png")?;
	Ok(permit)
}

fn cancel(server: &mut Server<()>, renderer: &mut GlesRenderer) {
	chord(&mut server.state.desktop, &[9]);
	wait(server, |d| accented(d, renderer, 939, 784, 160) < 30);
	assert!(server.state.desktop.windows.is_empty());
}

fn click(server: &mut Server<()>, x: f64, y: f64) {
	let d = &mut server.state.desktop;
	d.pointer_motion((x, y).into(), 1);
	d.button(0x110, ButtonState::Pressed, 2);
	d.button(0x110, ButtonState::Released, 3);
}

fn pointer_choice(server: &mut Server<()>, renderer: &mut GlesRenderer) -> Result<()> {
	let permit = start(server, renderer)?;
	let choices = step(server, renderer, &[36], &permit);
	wait(server, |d| accented(d, renderer, 360, 462, 700) > 670);
	click(server, 510., 535.);
	step(server, renderer, &[], &choices);
	Ok(())
}

fn wait_for_error(server: &mut Server<()>, renderer: &mut GlesRenderer) {
	wait(server, |d| {
		d.exclusive.is_some()
			&& d.windows.is_empty()
			&& d.read_monitor(renderer, Rect::new((320, 320).into(), (790, 508).into()))
				.unwrap()
				.as_raw()
				.as_chunks::<4>()
				.0
				.iter()
				.filter(|p| p[..3] == [255, 171, 163])
				.count()
				> 20
	});
}

#[test]
#[ignore = "scripts/try-recent.sh --test supplies a private catalog and synthetic documents"]
fn local_document() -> Result<()> {
	let root = std::env::var("AMELIE_RECENT_EXAMPLE")?;
	assert_eq!(root, std::env::var("HOME")?);
	assert_eq!(root, std::env::var("XDG_RUNTIME_DIR")?);
	let mut server = Server::bind((), Signals::new(&[])?, "amelie-documents".into())?;
	server
		.events
		.handle()
		.insert_source(Timer::immediate(), |_, _, _| {
			TimeoutAction::ToDuration(Duration::from_millis(12))
		})?;
	let d = &mut server.state.desktop;
	d.focus_mode = Some("recent");
	d.configure_nested((1440, 900).into(), 1);
	let mut renderer = capture::renderer()?;
	server.launch_focus("recent")?;
	wait(&mut server, |d| d.exclusive.is_some());
	// Cancelling the first prompt must leave the local field usable.
	step(&mut server, &mut renderer, &[37, 36], &[]);
	cancel(&mut server, &mut renderer);
	if std::env::var("AMELIE_RECENT_CLIENT").is_ok_and(|value| value == format!("{root}/missing")) {
		step(&mut server, &mut renderer, &[37, 36], &[]);
		chord(&mut server.state.desktop, &[36]);
		wait_for_error(&mut server, &mut renderer);
		capture::frame(
			&server.state.desktop,
			&mut renderer,
			"recent-unavailable.png",
		)?;
		chord(&mut server.state.desktop, &[9]);
		wait(&mut server, |d| {
			d.launcher.is_none() && d.windows.is_empty()
		});
		return Ok(());
	}
	start(&mut server, &mut renderer)?;
	cancel(&mut server, &mut renderer);
	// Select a different row with the mouse. Even an identical replacement
	// at the same desktop path must invalidate the second confirmation.
	pointer_choice(&mut server, &mut renderer)?;
	let data = Path::new(&root).join("data");
	assert_eq!(data, Path::new(&std::env::var("XDG_DATA_HOME")?));
	let entry = data.join("applications/org.amelie.RecentSample.desktop");
	let replacement = data.join("replacement");
	fs::copy(&entry, &replacement)?;
	fs::rename(replacement, entry)?;
	click(&mut server, 1010., 784.);
	wait_for_error(&mut server, &mut renderer);
	capture::frame(&server.state.desktop, &mut renderer, "recent-changed.png")?;
	pointer_choice(&mut server, &mut renderer)?;
	cancel(&mut server, &mut renderer);
	let permit = start(&mut server, &mut renderer)?;
	let choices = step(&mut server, &mut renderer, &[36], &permit);
	wait(&mut server, |d| {
		accented(d, &mut renderer, 360, 462, 700) > 670
	});
	chord(&mut server.state.desktop, &[116]);
	wait(&mut server, |d| {
		accented(d, &mut renderer, 360, 514, 700) > 670
	});
	capture::frame(&server.state.desktop, &mut renderer, "recent-choices.png")?;
	let _ = step(&mut server, &mut renderer, &[36], &choices);
	capture::frame(&server.state.desktop, &mut renderer, "recent-confirm.png")?;
	assert!(server.state.desktop.windows.is_empty());
	chord(&mut server.state.desktop, &[36]);
	wait(&mut server, |d| {
		d.launcher.is_none()
			&& d.windows.len() == 1
			&& d.read_monitor(&mut renderer, Rect::new((0, 0).into(), (1440, 900).into()))
				.unwrap()
				.as_raw()
				.as_chunks::<4>()
				.0
				.iter()
				.filter(|p| p[..3] == [117, 239, 208])
				.count()
				> 20
	});
	assert_eq!(
		server.state.desktop.windows[0].label(),
		"CV – práca.txt · Ukážkový čítač"
	);
	capture::frame(&server.state.desktop, &mut renderer, "recent-result.png")?;
	chord(&mut server.state.desktop, &[9]);
	wait(&mut server, |d| d.windows.is_empty());
	server.launch_focus("recent")?;
	wait(&mut server, |d| d.exclusive.is_some());
	pointer_choice(&mut server, &mut renderer)?;
	server.state.desktop.host_focus(false);
	wait(&mut server, |d| {
		d.launcher.is_none() && d.exclusive.is_none()
	});
	server.state.desktop.host_focus(true);
	assert!(server.state.desktop.windows.is_empty());

	server.launch_focus("recent")?;
	wait(&mut server, |d| d.exclusive.is_some());
	pointer_choice(&mut server, &mut renderer)?;
	let d = &mut server.state.desktop;
	// Exercise the real session lock boundary without starting a locker.
	d.focus_mode = Some("smithay-focus");
	d.request_lock();
	assert!(d.locked());
	let mut launcher = d.launcher.take().unwrap();
	assert!(launcher.cancelled);
	assert!(matches!(
		launcher.preview.request(d, Request::CheckDocument(1)),
		Err(ActionError::Denied)
	));
	assert!(d.windows.is_empty());
	Ok(())
}
