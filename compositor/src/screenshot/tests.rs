use super::*;
use crate::{
	Result, State, new_desktop,
	tests::{TestClient, TestDisplay, capture, chord},
};
use calloop::EventLoop;
use smithay::{
	backend::input::ButtonState::{Pressed, Released},
	reexports::wayland_server::Display,
	wayland::selection::data_device::current_data_device_selection_userdata as contents,
};
use std::process::Command;

fn select(d: &mut Desktop) {
	chord(d, &[50, 107]);
	assert!(d.capture.picker.is_some());
}

fn drag(d: &mut Desktop, start: (i32, i32), end: (i32, i32)) {
	d.motion(Position::from(start).to_f64(), 1);
	d.button(0x110, Pressed, 2);
	d.motion(Position::from(end).to_f64(), 3);
	d.button(0x110, Released, 4);
	assert!(d.pressed_buttons.is_empty() && d.drag_buttons.is_empty());
}

#[test]
fn region_input_and_cancellation() -> Result<()> {
	let display = Display::<Desktop>::new()?;
	let mut d = new_desktop(display.handle())?;
	d.configure_nested((1920, 1080).into(), 2);
	d.focus_mode = Some("smithay-focus");
	select(&mut d);
	let region = |d: &Desktop| d.capture.picker.as_ref().unwrap().region;
	drag(&mut d, (1100, 800), (800, 100));
	assert_eq!(region(&d), Rect::new((800, 100).into(), (300, 700).into()));
	drag(&mut d, (800, 450), (700, 460));
	assert_eq!(region(&d), Rect::new((700, 100).into(), (400, 700).into()));
	drag(&mut d, (1100, 800), (1300, 810));
	drag(&mut d, (900, 450), (950, 470));
	chord(&mut d, &[50, 113]);
	assert_eq!(region(&d), Rect::new((740, 120).into(), (600, 710).into()));
	chord(&mut d, &[23]);
	assert!(d.capture.picker.as_ref().unwrap().target.is_none());
	chord(&mut d, &[23]);
	drag(&mut d, (1500, 100), (1500, 100));
	assert_eq!(
		d.capture.picker.as_ref().unwrap().target.unwrap().rect,
		d.screens[1].rect
	);
	chord(&mut d, &[23]);
	assert_eq!(region(&d).loc, Position::from((740, 120)));
	chord(&mut d, &[9]);
	assert!(d.capture.picker.is_none() && d.capture.pending.is_none());
	assert!(d.consumed.is_empty());
	select(&mut d);
	d.configure_nested((960, 600).into(), 1);
	assert!(d.capture.picker.is_none());
	chord(&mut d, &[107]);
	assert_eq!(d.capture.pending.unwrap().rect, d.screens[0].rect);
	d.host_focus(false);
	assert!(d.capture.pending.is_none());
	d.host_focus(true);
	select(&mut d);
	chord(&mut d, &[133, 46]);
	assert!(d.locked() && d.capture.picker.is_none());
	chord(&mut d, &[107]);
	chord(&mut d, &[50, 107]);
	assert!(d.capture.pending.is_none() && d.capture.picker.is_none());
	Ok(())
}

#[test]
fn late_result_cannot_replace_the_clipboard() -> Result<()> {
	let display = Display::<Desktop>::new()?;
	let mut d = new_desktop(display.handle())?;
	d.configure_nested((960, 600).into(), 1);
	d.focus_mode = Some("smithay-focus");
	let old = Arc::new(vec![1, 2, 3]);
	set_data_device_selection(
		&d.clients,
		&d.seat,
		vec!["image/png".into()],
		Arc::downgrade(&old),
	);
	for event in 0..4 {
		d.capture.encoding = Some(Encoding::Active);
		match event {
			0 => d.configure_nested((1500, 600).into(), 3),
			1 => {
				d.host_focus(false);
				d.host_focus(true)
			}
			2 => d.capture.superseded(),
			_ => d.request_lock(),
		}
		let bitmap = || amelie_desktop::screenshot::Bitmap {
			size: (1, 1),
			pixels: vec![0; 4],
		};
		d.capture_reply(Reply::Encoded(Some((vec![4], bitmap()))));
		assert!(Arc::ptr_eq(
			&contents(&d.seat).unwrap().upgrade().unwrap(),
			&old
		));
		assert!(d.capture.notice.is_none() && d.capture.encoding.is_none());
	}
	Ok(())
}

fn wait(
	events: &mut EventLoop<'static, State<()>>,
	state: &mut State<()>,
	ready: impl Fn(&Capture) -> bool,
) -> Result<()> {
	let start = Instant::now();
	while !ready(&state.desktop.capture) {
		events.dispatch(Duration::from_millis(100), state)?;
		assert!(start.elapsed() < Duration::from_secs(10));
	}
	Ok(())
}

#[test]
#[ignore = "requires surfaceless EGL and a native GTK 3 client"]
fn paste_png_from_multiple_outputs() -> Result<()> {
	let dir = tempfile::tempdir()?;
	let (mut desktop, mut display) = TestDisplay::new(dir.path());
	let mut events = EventLoop::try_new()?;
	desktop.capture.start(&events.handle())?;
	let mut renderer = capture::renderer()?;
	let launch = |name: &str| -> Result<TestClient> {
		Ok(TestClient(
			Command::new("/usr/bin/python3")
				.args([
					concat!(env!("CARGO_MANIFEST_DIR"), "/../scripts/clipboard-probe.py"),
					name,
				])
				.current_dir(dir.path())
				.env_remove("WAYLAND_SOCKET")
				.env("GDK_BACKEND", "wayland")
				.env("WAYLAND_DISPLAY", dir.path().join("display"))
				.spawn()?,
		))
	};
	let _client = launch("capture")?;
	display.wait(&mut desktop, |d| {
		d.windows.len() == 1 && d.windows[0].committed_geometry.size == d.size
	});
	let mut state = State {
		desktop,
		backend: (),
	};
	let d = &mut state.desktop;
	chord(d, &[67]);
	display.wait(d, |d| d.clipboard_owner.is_some());
	select(d);
	d.prepare_capture(&mut renderer);
	wait(&mut events, &mut state, |c| {
		c.bar.is_some() && c.badge.is_some()
	})?;
	let d = &mut state.desktop;
	let overlay = capture::frame(d, &mut renderer, "screenshot-region.png")?;
	assert_eq!(&overlay[(300 * 960 + 240) * 4..][..3], &[245, 255, 255]);
	chord(d, &[9]);
	assert!(d.clipboard_owner.is_some());
	chord(d, &[107]);
	let mut paste =
		|state: &mut State<()>, display: &mut TestDisplay| -> Result<image::RgbaImage> {
			let d = &mut state.desktop;
			assert!(d.capture.picker.is_none() && d.capture.pending.is_some());
			d.prepare_capture(&mut renderer);
			assert!(d.capture.notice.is_none());
			wait(&mut events, state, |c| c.encoding.is_none())?;
			let d = &mut state.desktop;
			assert!(d.clipboard_owner.is_none() && d.capture.notice.is_some());
			let path = dir.path().join("paste.png");
			chord(d, &[71]); // F5 asks GTK for image/png over the Wayland data device.
			display.wait(d, |_| {
				path.exists() || dir.path().join("unexpected").exists()
			});
			let pasted = std::fs::read(&path)?;
			std::fs::remove_file(path)?;
			assert_eq!(
				pasted.as_slice(),
				contents(&d.seat).unwrap().upgrade().unwrap().as_slice()
			);
			Ok(image::load_from_memory(&pasted)?.into_rgba8())
		};
	let full = paste(&mut state, &mut display)?;
	assert_eq!(full.dimensions(), (960, 600));
	let top = full[(400, 100)];
	let bottom = full[(400, 500)];
	assert_eq!(top.0, [25, 128, 166, 255]);
	assert_eq!(bottom.0, [217, 77, 38, 255]);
	let d = &mut state.desktop;
	d.configure_nested((1920, 600).into(), 2);
	chord(d, &[107]);
	let both = paste(&mut state, &mut display)?;
	assert_eq!(both.dimensions(), (1920, 600));
	assert_eq!(
		image::imageops::crop_imm(&both, 0, 0, 960, 600).to_image(),
		full
	);
	assert!(
		both.rows()
			.all(|row| row.skip(960).all(|p| p.0 == [16, 35, 42, 255]))
	);
	let d = &mut state.desktop;
	select(d);
	drag(d, (800, 100), (1300, 580));
	chord(d, &[36]);
	let region = paste(&mut state, &mut display)?;
	assert_eq!(region.dimensions(), (500, 480));
	assert_eq!(
		region,
		image::imageops::crop_imm(&both, 800, 100, 500, 480).to_image()
	);
	let d = &mut state.desktop;
	d.configure_nested((960, 600).into(), 1);
	let back = d.windows[0].id;
	let _front = launch("second")?;
	display.wait(d, |d| d.windows.len() == 2);
	let focused = d.windows[1].id;
	d.motion((50., 100.).into(), 1);
	select(d);
	chord(d, &[23]);
	assert_eq!(d.capture.selected_window(), Some(focused));
	drag(d, (10, 10), (10, 10));
	assert_eq!(d.capture.selected_window(), Some(back));
	assert_eq!(d.front_to_back().next().unwrap().id, focused);
	chord(d, &[36]);
	let window = paste(&mut state, &mut display)?;
	assert!(window == full, "a covering window leaked into the PNG");
	capture::frame(&state.desktop, &mut renderer, "screenshot-notice.png")?;
	let d = &mut state.desktop;
	let offer = contents(&d.seat).unwrap().clone();
	select(d);
	chord(d, &[9]);
	assert!(offer.ptr_eq(&contents(&d.seat).unwrap()));
	chord(d, &[67]);
	display.wait(d, |d| d.clipboard_owner.is_some());
	assert!(d.capture.png.is_none() && contents(&d.seat).is_none());
	assert!(offer.upgrade().is_none());
	Ok(())
}

#[test]
#[ignore = "requires the built panel, still wallpaper and surfaceless EGL"]
fn composed_selection() -> Result<()> {
	let dir = tempfile::tempdir()?;
	let (mut desktop, mut display) = TestDisplay::new(dir.path());
	desktop.configure_nested((1920, 1080).into(), 1);
	desktop.wallpaper_namespace = Some("test-capture".into());
	let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
		.parent()
		.unwrap();
	let launch = |name: &str, arg: &std::ffi::OsStr| -> Result<TestClient> {
		Ok(TestClient(
			Command::new(repo.join(name))
				.arg(arg)
				.env_remove("WAYLAND_SOCKET")
				.env("XDG_RUNTIME_DIR", dir.path())
				.env("WAYLAND_DISPLAY", "display")
				.env("ICED_BACKEND", "tiny-skia")
				.env("AMELIE_WALLPAPER_NAMESPACE", "test-capture")
				.spawn()?,
		))
	};
	let _panel = launch("target/debug/amelie-desktop", "panel".as_ref())?;
	let _still = launch(
		"target/amelie-still",
		repo.join("assets/montmartre.png").as_os_str(),
	)?;
	display.wait(&mut desktop, |d| {
		d.visible_layers.len() == 1
			&& d.screens[0].wallpaper.as_ref().is_some_and(|layer| {
				smithay::backend::renderer::utils::with_renderer_surface_state(
					layer.wl_surface(),
					|s| s.buffer().is_some(),
				)
				.unwrap_or(false)
			})
	});
	let mut events = EventLoop::try_new()?;
	desktop.capture.start(&events.handle())?;
	let mut renderer = capture::renderer()?;
	select(&mut desktop);
	drag(&mut desktop, (1852, 894), (1100, 142));
	desktop.prepare_capture(&mut renderer);
	let mut state = State {
		desktop,
		backend: (),
	};
	wait(&mut events, &mut state, |c| {
		c.bar.is_some() && c.badge.is_some()
	})?;
	let d = &mut state.desktop;
	let overlay = capture::frame(d, &mut renderer, "screenshot-montmartre.png")?;
	let bar = d.capture.picker.as_ref().unwrap().bar();
	let button = bar.loc + Position::from((560, 42));
	drag(d, button.into(), button.into());
	assert!(d.capture.picker.is_none());
	d.prepare_capture(&mut renderer);
	wait(&mut events, &mut state, |c| c.encoding.is_none())?;
	let d = &mut state.desktop;
	let png = image::load_from_memory(d.capture.png.as_ref().unwrap())?.into_rgba8();
	assert_eq!(png.dimensions(), (752, 752));
	for y in 12..740 {
		let i = ((y + 142) * 1920 + 1112) * 4;
		let j = (y * 752 + 12) * 4;
		assert!(overlay[i..i + 728 * 4] == png.as_raw()[j..j + 728 * 4]);
	}
	capture::frame(d, &mut renderer, "screenshot-confirmation.png")?;
	d.capture.notice.as_mut().unwrap().until = Instant::now();
	d.expire_notice();
	assert!(d.capture.notice.is_none() && contents(&d.seat).is_some());
	Ok(())
}

#[test]
fn compact_controls_and_interrupted_drag_balance_input() -> Result<()> {
	let display = Display::<Desktop>::new()?;
	let mut d = new_desktop(display.handle())?;
	d.configure_nested((1500, 600).into(), 3);
	d.motion((1100., 100.).into(), 1);
	select(&mut d);
	let picker = d.capture.picker.as_ref().unwrap();
	assert!(picker.toolbar.compact && d.screens[2].rect.contains_rect(picker.bar()));
	let screen = picker.bar().loc + Position::from((146, 42));
	drag(&mut d, screen.into(), screen.into());
	assert_eq!(
		d.capture.picker.as_ref().unwrap().target.unwrap().rect,
		d.screens[2].rect
	);
	chord(&mut d, &[23]);
	drag(&mut d, (0, 0), (1499, 599));
	assert_eq!(
		d.capture.picker.as_ref().unwrap().region,
		Rect::from_size(d.size)
	);
	d.button(0x110, Pressed, 4);
	chord(&mut d, &[9]);
	d.button(0x110, Released, 5);
	assert!(d.capture.picker.is_none() && d.capture.pending.is_none());
	assert!(d.pressed_buttons.is_empty() && d.drag_buttons.is_empty() && d.consumed.is_empty());
	Ok(())
}

#[test]
#[ignore = "requires surfaceless EGL"]
fn tiled_readback_and_failed_capture_preserve_previous_offer() -> Result<()> {
	let display = Display::<Desktop>::new()?;
	let mut d = new_desktop(display.handle())?;
	let mut renderer = capture::renderer()?;
	d.configure_nested((4101, 32).into(), 3);
	let frame = d.read_pixels(&mut renderer, Target::area(Rect::from_size(d.size)))?;
	assert_eq!(frame.dimensions(), (4101, 32));
	assert!(frame.pixels().all(|pixel| pixel.0 == [16, 35, 42, 255]));
	let previous = Arc::new(vec![1, 2, 3]);
	d.capture.png = Some(previous.clone());
	set_data_device_selection(
		&d.clients,
		&d.seat,
		vec!["image/png".into()],
		Arc::downgrade(&previous),
	);
	// No worker is attached to this fixture. A failed submission cannot claim success.
	chord(&mut d, &[107]);
	d.prepare_capture(&mut renderer);
	assert!(d.capture.notice.is_none() && d.capture.encoding.is_none());
	assert!(Arc::ptr_eq(
		&contents(&d.seat).unwrap().upgrade().unwrap(),
		&previous
	));
	d.configure_nested((16384, 8192).into(), 2);
	assert!(
		d.read_pixels(&mut renderer, Target::area(Rect::from_size(d.size)))
			.is_err()
	);
	d.focus_mode = Some("smithay-focus");
	d.request_lock();
	assert!(
		d.read_pixels(
			&mut renderer,
			Target::area(Rect::from_size((10, 10).into()))
		)
		.is_err()
	);
	Ok(())
}
