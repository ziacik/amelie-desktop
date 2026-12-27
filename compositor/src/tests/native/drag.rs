use super::*;
use xdg_toplevel::ResizeEdge::{
	Bottom, BottomLeft, BottomRight, Left, Right, Top, TopLeft, TopRight,
};

#[test]
fn client_drag() {
	let mut display = Display::new().unwrap();
	let mut d = new_desktop(display.handle()).unwrap();
	d.configure_nested((960, 600).into(), 1);
	let (q, mut sync) = connect(&mut display);
	let mut c = Client::default();
	sync(&mut d, &mut c);
	let seat = c.seat.clone().unwrap();
	let root = c.compositor.as_ref().unwrap().create_surface(&q, ());
	let xdg = c.wm.as_ref().unwrap().get_xdg_surface(&root, &q, ());
	let top = xdg.get_toplevel(&q, ());
	let map = buffer_mapper(&c, &q);
	root.commit();
	sync(&mut d, &mut c);
	map(&root, &xdg, 400, 300);
	sync(&mut d, &mut c);
	let pointer = d.seat.get_pointer().unwrap();
	d.motion((30., 10.).into(), 1);
	d.button(0x110, ButtonState::Pressed, 2);
	sync(&mut d, &mut c);
	assert_ne!(c.serial, 0);
	top._move(&seat, c.serial + 1);
	sync(&mut d, &mut c);
	assert!(d.drag.is_none());
	// The client may wait for a drag threshold before requesting the move.
	d.motion((50., 15.).into(), 3);
	top._move(&seat, c.serial);
	sync(&mut d, &mut c);
	assert!(d.drag.is_some());
	assert!(c.pointer.is_none());
	assert!(!pointer.is_grabbed());
	d.motion((130., 110.).into(), 4);
	d.button(0x110, ButtonState::Released, 5);
	sync(&mut d, &mut c);
	assert_eq!(d.origin(&d.windows[0]), (92, 92).into());
	assert_eq!(c.pointer.as_ref(), Some(&root));
	top._move(&seat, c.serial);
	sync(&mut d, &mut c);
	assert!(d.drag.is_none());
	d.motion((101., 101.).into(), 6);
	d.button(0x110, ButtonState::Pressed, 7);
	sync(&mut d, &mut c);
	top.resize(&seat, c.serial, TopLeft);
	sync(&mut d, &mut c);
	assert!(c.resizing);
	assert_eq!(c.size, (400, 300));
	d.motion((151., 131.).into(), 8);
	sync(&mut d, &mut c);
	assert_eq!(c.size, (350, 270));
	assert_eq!(d.origin(&d.windows[0]), (92, 92).into());
	d.button(0x110, ButtonState::Released, 9);
	// Commit the last interactive response before acknowledging the release.
	map(&root, &xdg, 348, 268);
	sync(&mut d, &mut c);
	assert!(!c.resizing);
	assert_eq!(d.origin(&d.windows[0]), (144, 124).into());
	assert!(d.windows[0].resize.is_some());
	// A late commit rounds to whole cells, keeping the far corner fixed.
	map(&root, &xdg, 340, 260);
	sync(&mut d, &mut c);
	assert_eq!(d.origin(&d.windows[0]), (152, 132).into());
	assert!(c.pointer.is_none());
	assert!(d.hit((507., 407.).into()).is_some());
	assert!(d.hit((509., 409.).into()).is_none());
	assert!(d.windows[0].resize.is_none());

	top.set_fullscreen(None);
	sync(&mut d, &mut c);
	map(&root, &xdg, 960, 600);
	sync(&mut d, &mut c);
	assert!(d.windows[0].fullscreen);
	d.button(0x110, ButtonState::Pressed, 10);
	sync(&mut d, &mut c);
	top.resize(&seat, c.serial, Left);
	top._move(&seat, c.serial);
	sync(&mut d, &mut c);
	assert!(d.drag.is_none());
	d.button(0x110, ButtonState::Released, 11);
	assert!(!pointer.is_grabbed());

	top.unset_fullscreen();
	sync(&mut d, &mut c);
	map(&root, &xdg, 340, 260);
	sync(&mut d, &mut c);
	d.motion((180., 150.).into(), 12);
	d.button(0x110, ButtonState::Pressed, 13);
	sync(&mut d, &mut c);
	top.resize(&seat, c.serial, Left);
	sync(&mut d, &mut c);
	assert!(d.drag.is_some());
	d.focus_mode = Some("smithay-focus");
	d.request_lock();
	top._move(&seat, c.serial);
	sync(&mut d, &mut c);
	assert!(d.locked() && d.drag.is_none() && !c.resizing);
	assert!(!pointer.is_grabbed() && d.drag_buttons.is_empty());
}

#[test]
fn resize_edges_respect_limits() {
	for (edge, loc, size) in [
		(Left, (50, 0), (350, 300)),
		(Right, (0, 0), (450, 300)),
		(Top, (0, 40), (400, 260)),
		(Bottom, (0, 0), (400, 340)),
		(TopLeft, (50, 40), (350, 260)),
		(TopRight, (0, 40), (450, 260)),
		(BottomLeft, (50, 0), (350, 340)),
		(BottomRight, (0, 0), (450, 340)),
	] {
		let mut display = Display::new().unwrap();
		let mut d = new_desktop(display.handle()).unwrap();
		d.configure_nested((960, 600).into(), 1);
		let (q, mut sync) = connect(&mut display);
		let mut c = Client::default();
		sync(&mut d, &mut c);
		let seat = c.seat.clone().unwrap();
		let root = c.compositor.as_ref().unwrap().create_surface(&q, ());
		let xdg = c.wm.as_ref().unwrap().get_xdg_surface(&root, &q, ());
		let top = xdg.get_toplevel(&q, ());
		let map = buffer_mapper(&c, &q);
		top.set_min_size(350, 260);
		top.set_max_size(450, 340);
		root.commit();
		sync(&mut d, &mut c);
		map(&root, &xdg, 400, 300);
		sync(&mut d, &mut c);
		d.motion((10., 10.).into(), 1);
		d.button(0x110, ButtonState::Pressed, 2);
		sync(&mut d, &mut c);
		top.resize(&seat, c.serial, edge);
		sync(&mut d, &mut c);
		d.motion((110., 110.).into(), 3);
		sync(&mut d, &mut c);
		assert_eq!(c.size, size, "{edge:?}");
		assert!(c.resizing);
		map(&root, &xdg, size.0, size.1);
		sync(&mut d, &mut c);
		assert_eq!(
			d.origin(&d.windows[0]),
			(loc.0 - 8, loc.1 - 8).into(),
			"{edge:?}"
		);
		d.button(0x110, ButtonState::Released, 4);
		sync(&mut d, &mut c);
		assert!(!c.resizing);
		root.commit();
		sync(&mut d, &mut c);
		assert!(d.windows[0].resize.is_none());
		assert!(!d.seat.get_pointer().unwrap().is_grabbed());
	}
}

#[test]
fn cancelled_client_drag() {
	let mut display = Display::new().unwrap();
	let mut d = new_desktop(display.handle()).unwrap();
	d.configure_nested((1920, 600).into(), 2);
	let (q, mut sync) = connect(&mut display);
	let mut c = Client::default();
	sync(&mut d, &mut c);
	let seat = c.seat.clone().unwrap();
	let map = buffer_mapper(&c, &q);
	let window = || {
		let root = c.compositor.as_ref().unwrap().create_surface(&q, ());
		let xdg = c.wm.as_ref().unwrap().get_xdg_surface(&root, &q, ());
		let top = xdg.get_toplevel(&q, ());
		root.commit();
		(root, xdg, top)
	};
	let (back, bx, other) = window();
	let (front, fx, top) = window();
	sync(&mut d, &mut c);
	map(&back, &bx, 400, 300);
	map(&front, &fx, 400, 300);
	sync(&mut d, &mut c);
	let pointer = d.seat.get_pointer().unwrap();
	d.motion((100., 60.).into(), 1);
	d.button(0x110, ButtonState::Pressed, 2);
	sync(&mut d, &mut c);
	assert_eq!(c.pointer.as_ref(), Some(&front));
	other._move(&seat, c.serial);
	sync(&mut d, &mut c);
	assert!(d.drag.is_none());
	assert!(pointer.is_grabbed());
	top._move(&seat, c.serial);
	sync(&mut d, &mut c);
	d.motion((1100., 60.).into(), 3);
	assert_eq!(d.windows[1].output, Some(d.screens[1].id));
	d.motion((1120., 20.).into(), 4);
	assert!(d.preview().is_some());
	front.attach(None, 0, 0);
	front.commit();
	sync(&mut d, &mut c);
	assert!(d.drag.is_none() && d.preview().is_none());
	assert!(!pointer.is_grabbed());
	d.motion((50., 50.).into(), 5);
	d.button(0x110, ButtonState::Released, 6);
	d.button(0x110, ButtonState::Pressed, 7);
	sync(&mut d, &mut c);
	assert_eq!(c.pointer.as_ref(), Some(&back));
	other.resize(&seat, c.serial, Right);
	sync(&mut d, &mut c);
	assert!(d.drag.is_some());
	d.motion((65., 60.).into(), 8);
	drop(map);
	drop(q);
	drop(sync);
	let start = Instant::now();
	while !d.windows.is_empty() {
		assert!(
			start.elapsed() < Duration::from_secs(2),
			"disconnected window still mapped"
		);
		d.dispatch_clients(&mut display).unwrap();
		thread::sleep(Duration::from_millis(1));
	}
	assert!(d.drag.is_none() && !pointer.is_grabbed());
	d.button(0x110, ButtonState::Released, 9);
	assert!(d.drag_buttons.is_empty());
}

#[test]
#[ignore = "requires GTK 3 and PyGObject, exercised by scripts/test-compositor.sh"]
fn gtk_header_and_corner() {
	let dir = tempfile::tempdir().unwrap();
	let (mut d, mut display) = TestDisplay::new(dir.path());
	let _gtk = TestClient(
		Command::new("/usr/bin/python3")
			.arg(concat!(
				env!("CARGO_MANIFEST_DIR"),
				"/../scripts/drag-probe.py"
			))
			.env_remove("WAYLAND_SOCKET")
			.env("XDG_RUNTIME_DIR", dir.path())
			.env("WAYLAND_DISPLAY", "display")
			.env("GTK_THEME", "Adwaita")
			.env("GDK_BACKEND", "wayland")
			.spawn()
			.unwrap(),
	);
	display.wait(&mut d, |d| {
		d.windows
			.first()
			.is_some_and(|w| w.surface.current_state().states.contains(State::Activated))
	});
	let bounds = |d: &Desktop| d.windows[0].committed_bounds(d.size);
	let initial = bounds(&d);
	d.motion((80., 20.).into(), 100);
	d.button(0x110, ButtonState::Pressed, 110);
	d.motion((120., 60.).into(), 130);
	display.wait(&mut d, |d| d.drag.is_some());
	d.motion((160., 80.).into(), 140);
	d.button(0x110, ButtonState::Released, 150);
	let moved = bounds(&d);
	assert_eq!(moved.loc, (80, 60).into());
	assert_eq!(moved.size, initial.size);
	d.motion((78., 58.).into(), 1000);
	d.button(0x110, ButtonState::Pressed, 1010);
	display.wait(&mut d, |d| {
		d.drag.as_ref().is_some_and(|g| g.resizing(d.windows[0].id))
	});
	d.motion((108., 78.).into(), 1020);
	d.button(0x110, ButtonState::Released, 1030);
	display.wait(&mut d, |d| d.windows[0].resize.is_none());
	let resized = bounds(&d);
	assert_eq!(resized.loc, (110, 80).into());
	assert_eq!(
		resized.size,
		(initial.size.w - 30, initial.size.h - 20).into()
	);
	assert!(!d.seat.get_pointer().unwrap().is_grabbed());
}

#[test]
fn restored_client_can_commit_a_larger_floating_size() {
	let mut display = Display::new().unwrap();
	let mut d = new_desktop(display.handle()).unwrap();
	d.configure_nested((960, 600).into(), 1);
	let (q, mut sync) = connect(&mut display);
	let mut c = Client::default();
	sync(&mut d, &mut c);
	let seat = c.seat.clone().unwrap();
	let root = c.compositor.as_ref().unwrap().create_surface(&q, ());
	let xdg = c.wm.as_ref().unwrap().get_xdg_surface(&root, &q, ());
	let top = xdg.get_toplevel(&q, ());
	let map = buffer_mapper(&c, &q);
	top.set_maximized();
	root.commit();
	sync(&mut d, &mut c);
	map(&root, &xdg, 960, 600);
	sync(&mut d, &mut c);
	d.motion((400., 20.).into(), 1);
	d.button(0x110, ButtonState::Pressed, 2);
	sync(&mut d, &mut c);
	top._move(&seat, c.serial);
	sync(&mut d, &mut c);
	d.motion((500., 120.).into(), 3);
	d.button(0x110, ButtonState::Released, 4);
	sync(&mut d, &mut c);
	assert_eq!(c.size, (720, 450));
	// Firefox can restore its own larger size on leaving maximized mode.
	map(&root, &xdg, 900, 560);
	sync(&mut d, &mut c);
	assert_eq!(d.origin(&d.windows[0]), (52, 32).into());
	d.key(Keycode::new(133), Pressed, 5);
	d.button(0x110, ButtonState::Pressed, 6);
	d.motion((490., 110.).into(), 7);
	d.button(0x110, ButtonState::Released, 8);
	d.key(Keycode::new(133), Released, 9);
	assert_eq!(d.origin(&d.windows[0]), (42, 22).into());
	d.motion((48., 28.).into(), 10);
	d.button(0x110, ButtonState::Pressed, 11);
	sync(&mut d, &mut c);
	top.resize(&seat, c.serial, TopLeft);
	sync(&mut d, &mut c);
	d.motion((98., 68.).into(), 12);
	sync(&mut d, &mut c);
	assert_eq!(c.size, (850, 520));
	map(&root, &xdg, 850, 520);
	sync(&mut d, &mut c);
	assert_eq!(d.origin(&d.windows[0]), (92, 62).into());
	d.button(0x110, ButtonState::Released, 13);
}
