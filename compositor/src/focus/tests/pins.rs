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
	// The separate target in the corner must not open the tile beneath it.
	click(&mut server.state.desktop, 222., 314.);
	wait(&mut server, |_| saved(""));
	close(&mut server);
	let _second = open_focus(root, &mut server)?;
	frame(
		&mut server,
		&mut renderer,
		"focus-no-pins.png",
		selected(188, 370),
	)?;
	chord(&mut server.state.desktop, &[37, 33]); // Ctrl+P on first frequent app
	wait(&mut server, |_| saved("alpha\n"));
	chord(&mut server.state.desktop, &[23]); // Tab to first non-pin in catalog
	chord(&mut server.state.desktop, &[37, 33]);
	wait(&mut server, |_| saved("alpha\nbravo\n"));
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
	click(&mut server.state.desktop, 848., 328.);
	wait(&mut server, |_| saved("alpha\n"));
	app("bravo", true)?;
	chord(&mut server.state.desktop, &[37, 33]);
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
	chord(&mut server.state.desktop, &[116]); // Down to first frequent app
	chord(&mut server.state.desktop, &[37, 33]);
	frame(&mut server, &mut renderer, "focus-pins-full.png", has_error)?;
	assert!(saved(full));
	close(&mut server);
	let original = config.join("original");
	fs::rename(&pins, &original)?;
	std::os::unix::fs::symlink(&original, &pins)?;
	let _fourth = open_focus(root, &mut server)?;
	chord(&mut server.state.desktop, &[37, 33]);
	frame(&mut server, &mut renderer, "focus-pin-save.png", has_error)?;
	assert!(saved(full) && pins.is_symlink());
	assert!(!root.join("launch").exists());
	assert!(!config.join("launches").exists());
	close(&mut server);
	Ok(())
}
