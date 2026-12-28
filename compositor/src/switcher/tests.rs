use super::*;
use crate::{
	render,
	tests::{TestClient, TestDisplay, chord},
};
use smithay::{
	backend::input::KeyState::Pressed,
	backend::{
		egl::{EGLContext, EGLDisplay, native::EGLSurfacelessDisplay},
		renderer::{Bind, ExportMem, Offscreen, gles::GlesRenderbuffer},
	},
	input::keyboard::Keycode,
	utils::Rectangle,
};
use std::{
	process::Command,
	time::{Duration, Instant},
};

#[test]
#[ignore = "requires foot and surfaceless EGL"]
fn composed_switcher() -> Result<()> {
	let dir = tempfile::tempdir()?;
	let (mut desktop, mut display) = TestDisplay::new(dir.path());
	desktop.configure_nested((1920, 1080).into(), 1);
	let mut events = calloop::EventLoop::try_new()?;
	let mut worker = Worker::start(&events.handle())?;
	worker.private = "private".into();
	desktop.switcher = Some(worker);
	let mut clients = Vec::new();
	for (title, app, color) in [
		("Vlak do Žiliny", "private", "44;97"),
		("Výstava plagátov", "public", "43;30"),
		("Víkend v Žiline", "notes", "47;30"),
	] {
		let child = Command::new("foot")
			.env_remove("WAYLAND_SOCKET")
			.env("WAYLAND_DISPLAY", dir.path().join("display"))
			.args([
				"-c",
				"/dev/null",
				"-a",
				app,
				"-T",
				title,
				"sh",
				"-c",
				r#"printf '\033[%sm\033[2J\033[3;5H%s\n' "$1" "$2"; exec sleep 60"#,
				"sh",
				color,
				title,
			])
			.spawn()?;
		clients.push(TestClient(child));
		display.wait(&mut desktop, |d| d.windows.len() == clients.len());
	}
	let mut state = State {
		desktop,
		backend: (),
	};
	state.desktop.key(Keycode::new(64), Pressed, 1);
	chord(&mut state.desktop, &[23]);
	chord(&mut state.desktop, &[23]);
	chord(&mut state.desktop, &[50, 23]);
	let start = Instant::now();
	while state.desktop.selection.as_ref().unwrap().sheet.is_none() {
		events.dispatch(Duration::from_millis(100), &mut state)?;
		assert!(start.elapsed() < Duration::from_secs(10));
	}
	let d = &mut state.desktop;
	let screen = &d.screens[0];
	let size = screen.rect.size.to_buffer(1, Transform::Normal);
	// SAFETY: this test owns the surfaceless context on this thread.
	let egl = unsafe { EGLDisplay::new(EGLSurfacelessDisplay)? };
	let mut renderer = unsafe { GlesRenderer::new(EGLContext::new(&egl)?)? };
	let mut target: GlesRenderbuffer = renderer.create_buffer(Fourcc::Abgr8888, size)?;
	let mut frame = renderer.bind(&mut target)?;
	let _ = render(
		d,
		&mut renderer,
		&mut frame,
		screen.rect,
		Transform::Normal,
		None,
	)?;
	let mapping =
		renderer.copy_framebuffer(&frame, Rectangle::from_size(size), Fourcc::Abgr8888)?;
	let pixels = renderer.map_texture(&mapping)?;
	image::save_buffer(
		std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/switcher.png"),
		pixels,
		1920,
		1080,
		image::ColorType::Rgba8,
	)?;
	let pixel = |x: usize, y: usize| &pixels[(y * 1920 + x) * 4..][..3];
	let accent = [117, 239, 208];
	assert_eq!(pixel(960, 409), accent);
	assert!(
		(600..620).any(|y| (1074..1094).any(|x| pixel(x, y) == accent)),
		"missing check mark"
	);
	assert_eq!(pixel(1272, 500), [27, 51, 60]); // No pixels from the private window.
	assert_ne!(pixel(960, 500), [37, 65, 74]); // Live surface in selected card.
	assert_ne!(pixel(648, 500), [27, 51, 60]);
	chord(d, &[9]);
	assert!(
		d.switcher_elements(&mut renderer, d.screens[0].rect)?
			.is_none()
	);
	Ok(())
}
