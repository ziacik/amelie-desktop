use super::*;
use smithay::backend::renderer::gles::GlesRenderer;

// Use a separate XDG config and visible application list on a private display.
fn frame(
	server: &mut Server<()>,
	renderer: &mut GlesRenderer,
	name: &str,
	ready: impl Fn(&[u8]) -> bool,
) -> Result<()> {
	let start = Instant::now();
	loop {
		let check = Instant::now();
		wait(server, |_| check.elapsed() > Duration::from_millis(70));
		let pixels = capture::frame(&server.state.desktop, renderer, name)?;
		if ready(&pixels) {
			return Ok(());
		}
		assert!(start.elapsed() < Duration::from_secs(12), "{name}");
	}
}

fn has_error(pixels: &[u8]) -> bool {
	pixels
		.as_chunks::<4>()
		.0
		.iter()
		.any(|p| p[..3] == [255, 171, 163])
}

fn click(d: &mut Desktop, x: f64, y: f64) {
	d.pointer_motion((x, y).into(), 1);
	d.button(0x110, ButtonState::Pressed, 2);
	d.button(0x110, ButtonState::Released, 3);
}

fn context(d: &mut Desktop, x: f64, y: f64) {
	d.pointer_motion((x, y).into(), 1);
	d.button(0x111, ButtonState::Pressed, 2);
	d.button(0x111, ButtonState::Released, 3);
}

fn drag(d: &mut Desktop, from: (f64, f64), to: (f64, f64)) {
	d.pointer_motion(from.into(), 1);
	d.button(0x110, ButtonState::Pressed, 2);
	d.pointer_motion(to.into(), 3);
}

fn release(d: &mut Desktop) {
	d.button(0x110, ButtonState::Released, 4);
}

fn menu_key(d: &mut Desktop) {
	chord(d, &[50, 76]); // Shift+F10
}

#[test]
#[ignore = "requires built shell and surfaceless EGL"]
fn edit_focus_pins() -> Result<()> {
	let dir = tempfile::tempdir()?;
	let root = dir.path();
	let mut server = Server::bind(
		(),
		Signals::new(&[])?,
		root.join("display").display().to_string(),
	)?;
	server
		.events
		.handle()
		.insert_source(Timer::immediate(), |_, _, _| {
			TimeoutAction::ToDuration(Duration::from_millis(10))
		})?;
	server.state.desktop.configure_nested((1024, 768).into(), 1);
	let apps = root.join("applications");
	fs::create_dir(&apps)?;
	let app = |id: &str, hidden: bool| {
		fs::write(
			apps.join(format!("{id}.desktop")),
			format!(
				"[Desktop Entry]\nType=Application\nName=App {id}\nNoDisplay={hidden}\nExec=/usr/bin/touch {}/launch\n",
				root.display()
			),
		)
	};
	for id in [
		"alpha", "bravo", "charlie", "delta", "echo", "foxtrot", "golf", "hotel", "india",
	] {
		app(id, false)?;
	}
	app("masked", true)?;
	let config = root.join("amelie");
	fs::create_dir(&config)?;
	let pins = config.join("pins");
	fs::write(&pins, "alpha\nalpha\nmasked\nmissing\n")?;
	let saved = |ids: &str| fs::read_to_string(&pins).as_deref().ok() == Some(ids);
	let mut renderer = capture::renderer()?;
	let selected = |x: usize, y: usize| {
		move |frame: &[u8]| {
			let i = (1024 * y + x) * 4;
			frame[i..i + 3] == [117, 239, 208]
		}
	};
	let close = |s: &mut Server<()>| {
		chord(&mut s.state.desktop, &[9]);
		wait(s, |d| d.launcher.is_none() && d.exclusive.is_none());
	};
	let _first = open_focus(root, &mut server)?;
	frame(
		&mut server,
		&mut renderer,
		"focus-pins.png",
		selected(188, 300),
	)?;
	// The pointer targets Bravo while the keyboard still selects Alpha.
	context(&mut server.state.desktop, 188., 512.);
	frame(&mut server, &mut renderer, "focus-context.png", |pixels| {
		selected(188, 300)(pixels) && selected(260, 576)(pixels)
	})?;
	chord(&mut server.state.desktop, &[9]);
	frame(&mut server, &mut renderer, "focus-dismiss.png", |pixels| {
		selected(188, 300)(pixels) && !selected(260, 576)(pixels)
	})?;
	assert!(saved("alpha\nalpha\nmasked\nmissing\n"));
	context(&mut server.state.desktop, 188., 512.);
	frame(
		&mut server,
		&mut renderer,
		"focus-context.png",
		selected(260, 576),
	)?;
	click(&mut server.state.desktop, 260., 589.);
	wait(&mut server, |_| saved("alpha\nbravo\n"));
	// Successful edits follow the same app into its new section.
	chord(&mut server.state.desktop, &[135]); // Menu
	chord(&mut server.state.desktop, &[36]);
	wait(&mut server, |_| saved("alpha\n"));
	context(&mut server.state.desktop, 188., 345.);
	chord(&mut server.state.desktop, &[36]);
	wait(&mut server, |_| saved(""));
	close(&mut server);
	let _second = open_focus(root, &mut server)?;
	frame(
		&mut server,
		&mut renderer,
		"focus-no-pins.png",
		selected(188, 370),
	)?;
	chord(&mut server.state.desktop, &[37, 33]); // Ctrl+P no longer edits
	drag(&mut server.state.desktop, (188., 405.), (252., 280.));
	frame(
		&mut server,
		&mut renderer,
		"focus-pins-first.png",
		selected(134, 275),
	)?;
	assert!(saved(""));
	release(&mut server.state.desktop);
	wait(&mut server, |_| saved("alpha\n"));
	chord(&mut server.state.desktop, &[23]); // Tab to first non-pin in catalog
	frame(
		&mut server,
		&mut renderer,
		"focus-pins-catalog.png",
		selected(188, 472),
	)?;
	drag(&mut server.state.desktop, (188., 512.), (150., 320.));
	frame(
		&mut server,
		&mut renderer,
		"focus-pins-insert.png",
		selected(134, 320),
	)?;
	assert!(saved("alpha\n"));
	release(&mut server.state.desktop);
	wait(&mut server, |_| saved("bravo\nalpha\n"));
	for code in [56, 27, 38, 55, 32] {
		// bravo
		chord(&mut server.state.desktop, &[code]);
	}
	frame(
		&mut server,
		&mut renderer,
		"focus-pins-search.png",
		|pixels| selected(180, 300)(pixels) && selected(545, 300)(pixels),
	)?;
	context(&mut server.state.desktop, 848., 328.);
	chord(&mut server.state.desktop, &[36]);
	wait(&mut server, |_| saved("alpha\n"));
	app("bravo", true)?;
	menu_key(&mut server.state.desktop);
	chord(&mut server.state.desktop, &[36]);
	frame(
		&mut server,
		&mut renderer,
		"focus-pin-missing.png",
		has_error,
	)?;
	assert!(saved("alpha\n"));
	close(&mut server);
	let full = "alpha\ncharlie\ndelta\necho\nfoxtrot\ngolf\nhotel\n";
	fs::write(&pins, full)?;
	let _third = open_focus(root, &mut server)?;
	frame(
		&mut server,
		&mut renderer,
		"focus-pins-full-row.png",
		selected(188, 300),
	)?;
	// Escape and a return to the source after leaving it must never launch.
	drag(&mut server.state.desktop, (188., 344.), (880., 340.));
	frame(
		&mut server,
		&mut renderer,
		"focus-pins-reorder.png",
		selected(890, 340),
	)?;
	chord(&mut server.state.desktop, &[9]);
	server.state.desktop.pointer_motion((188., 344.).into(), 4);
	release(&mut server.state.desktop);
	frame(&mut server, &mut renderer, "focus-pins-cancel.png", |p| {
		!selected(890, 340)(p)
	})?;
	assert!(saved(full));
	drag(&mut server.state.desktop, (188., 344.), (680., 511.));
	release(&mut server.state.desktop);
	chord(&mut server.state.desktop, &[116]); // Down to first frequent app
	menu_key(&mut server.state.desktop);
	chord(&mut server.state.desktop, &[36]);
	frame(&mut server, &mut renderer, "focus-pins-full.png", has_error)?;
	assert!(saved(full));
	drag(&mut server.state.desktop, (188., 344.), (880., 340.));
	frame(
		&mut server,
		&mut renderer,
		"focus-pins-reorder.png",
		selected(890, 340),
	)?;
	release(&mut server.state.desktop);
	let reordered = "charlie\ndelta\necho\nfoxtrot\ngolf\nhotel\nalpha\n";
	wait(&mut server, |_| saved(reordered));
	close(&mut server);
	// Reopen on a narrow output. All seven pins are now on two rows.
	server.state.desktop.configure_nested((540, 480).into(), 1);
	let _narrow = open_focus(root, &mut server)?;
	let narrow = |x: usize, y: usize| {
		move |frame: &[u8]| {
			let i = (540 * y + x) * 4;
			frame[i..i + 3] == [117, 239, 208]
		}
	};
	frame(
		&mut server,
		&mut renderer,
		"focus-pins-narrow.png",
		narrow(108, 230),
	)?;
	// Move the reopened Alpha from the very last slot back to the first.
	drag(&mut server.state.desktop, (324., 361.), (80., 257.));
	frame(
		&mut server,
		&mut renderer,
		"focus-pins-up.png",
		narrow(54, 280),
	)?;
	release(&mut server.state.desktop);
	wait(&mut server, |_| saved(full));
	// In the scrolled catalog the compact target replaces the field.
	chord(&mut server.state.desktop, &[23]);
	frame(
		&mut server,
		&mut renderer,
		"focus-pins-scrolled.png",
		narrow(108, 304),
	)?;
	drag(&mut server.state.desktop, (108., 343.), (174., 145.));
	frame(
		&mut server,
		&mut renderer,
		"focus-pins-compact.png",
		has_error,
	)?;
	release(&mut server.state.desktop);
	assert!(saved(full));
	chord(&mut server.state.desktop, &[23]);
	close(&mut server);
	server.state.desktop.configure_nested((1024, 768).into(), 1);
	let original = config.join("original");
	fs::rename(&pins, &original)?;
	std::os::unix::fs::symlink(&original, &pins)?;
	let _fourth = open_focus(root, &mut server)?;
	frame(
		&mut server,
		&mut renderer,
		"focus-pins-reopened.png",
		selected(188, 300),
	)?;
	for key in [38, 46, 33, 43, 38] {
		// alpha
		chord(&mut server.state.desktop, &[key]);
	}
	frame(
		&mut server,
		&mut renderer,
		"focus-pins-reopened-search.png",
		selected(180, 300),
	)?;
	menu_key(&mut server.state.desktop);
	chord(&mut server.state.desktop, &[36]);
	frame(&mut server, &mut renderer, "focus-pin-save.png", has_error)?;
	assert!(saved(full) && pins.is_symlink());
	assert!(!root.join("launch").exists());
	assert!(!config.join("launches").exists());
	close(&mut server);
	// An ordinary click must still use the real, revalidated launch path.
	let _last = open_focus(root, &mut server)?;
	frame(
		&mut server,
		&mut renderer,
		"focus-pins-click.png",
		selected(188, 300),
	)?;
	context(&mut server.state.desktop, 188., 345.);
	frame(
		&mut server,
		&mut renderer,
		"focus-pins-outside.png",
		selected(260, 409),
	)?;
	click(&mut server.state.desktop, 620., 341.);
	frame(
		&mut server,
		&mut renderer,
		"focus-pins-still-open.png",
		|p| selected(188, 300)(p) && !selected(260, 409)(p),
	)?;
	assert!(!root.join("launch").exists());
	click(&mut server.state.desktop, 188., 345.);
	wait(&mut server, |d| {
		d.launcher.is_none() && root.join("launch").exists()
	});
	Ok(())
}
