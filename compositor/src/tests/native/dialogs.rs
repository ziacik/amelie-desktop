use super::*;

struct Window {
	root: wl_surface::WlSurface,
	xdg: xdg_surface::XdgSurface,
	top: xdg_toplevel::XdgToplevel,
	id: WindowId,
}

impl Window {
	fn close(self) {
		self.top.destroy();
		self.xdg.destroy();
		self.root.destroy();
	}
}

fn open(
	d: &mut Desktop,
	c: &mut Client,
	q: &QueueHandle<Client>,
	sync: &mut impl FnMut(&mut Desktop, &mut Client),
	parent: Option<&Window>,
	(w, h): (i32, i32),
) -> Window {
	let root = c.compositor.as_ref().unwrap().create_surface(q, ());
	let xdg = c.wm.as_ref().unwrap().get_xdg_surface(&root, q, ());
	let top = xdg.get_toplevel(q, ());
	top.set_parent(parent.map(|p| &p.top));
	root.commit();
	sync(d, c);
	buffer_mapper(c, q)(&root, &xdg, w, h);
	sync(d, c);
	assert_eq!(c.keyboard.as_ref(), Some(&root));
	Window {
		root,
		xdg,
		top,
		id: d.windows.last().unwrap().id,
	}
}

fn scene(d: &Desktop, output: usize) -> Vec<WindowId> {
	d.scene_windows(&d.screens[output]).map(|w| w.id).collect()
}

fn click(d: &mut Desktop, x: f64, y: f64) {
	d.motion((x, y).into(), 1);
	d.button(0x110, ButtonState::Pressed, 2);
	d.button(0x110, ButtonState::Released, 3);
}

#[test]
fn parent_and_dialog_share_output_but_both_accept_input() {
	let mut display = Display::new().unwrap();
	let mut d = new_desktop(display.handle()).unwrap();
	d.configure_nested((1920, 600).into(), 2);
	let (q, mut sync) = connect(&mut display);
	let mut c = Client::default();
	sync(&mut d, &mut c);
	let parent = open(&mut d, &mut c, &q, &mut sync, None, (600, 400));
	let other = open(&mut d, &mut c, &q, &mut sync, None, (600, 400));
	d.manual(Action::MoveWindowToOutput {
		window: parent.id,
		output: d.screens[1].id,
	})
	.unwrap();
	let dialog = open(&mut d, &mut c, &q, &mut sync, Some(&parent), (200, 100));
	assert_eq!(scene(&d, 1), [dialog.id, parent.id]);
	assert_eq!(d.origin(d.windows.last().unwrap()), (1152, 142).into());

	click(&mut d, 980., 20.);
	chord(&mut d, &[38]);
	sync(&mut d, &mut c);
	assert_eq!(c.keyboard.as_ref(), Some(&parent.root));
	assert_eq!(c.pointer, c.keyboard);
	assert_eq!(scene(&d, 1), [dialog.id, parent.id]);
	click(&mut d, 1200., 190.);
	sync(&mut d, &mut c);
	assert_eq!(c.keyboard.as_ref(), Some(&dialog.root));
	assert_eq!(c.pointer, c.keyboard);

	for output in [0, 1] {
		d.manual(Action::MoveWindowToOutput {
			window: parent.id,
			output: d.screens[output].id,
		})
		.unwrap();
		assert_eq!(&scene(&d, output)[..2], &[dialog.id, parent.id]);
	}
	d.configure_nested((960, 600).into(), 1);
	assert_eq!(scene(&d, 0), [dialog.id, parent.id, other.id]);
	d.manual(Action::ActivateWindow { window: other.id })
		.unwrap();
	assert_eq!(scene(&d, 0), [other.id, dialog.id, parent.id]);
	d.manual(Action::ActivateWindow { window: parent.id })
		.unwrap();
	assert_eq!(d.hit((250., 190.).into()).unwrap().2, dialog.id);
	d.manual(Action::ActivateWindow { window: other.id })
		.unwrap();
	d.manual(Action::ActivateWindow { window: dialog.id })
		.unwrap();
	assert_eq!(scene(&d, 0), [dialog.id, parent.id, other.id]);
	dialog.close();
	sync(&mut d, &mut c);
	assert_eq!(c.keyboard, Some(parent.root));
}

#[test]
fn only_explicit_modality_blocks_parent_input() {
	let mut display = Display::new().unwrap();
	let mut d = new_desktop(display.handle()).unwrap();
	d.configure_nested((960, 600).into(), 1);
	let (q, mut sync) = connect(&mut display);
	let mut c = Client::default();
	sync(&mut d, &mut c);
	let parent = open(&mut d, &mut c, &q, &mut sync, None, (600, 400));
	let dialog = open(&mut d, &mut c, &q, &mut sync, Some(&parent), (200, 100));
	let hint = c
		.dialogs
		.as_ref()
		.unwrap()
		.get_xdg_dialog(&dialog.top, &q, ());
	click(&mut d, 20., 20.);
	sync(&mut d, &mut c);
	assert_eq!(c.keyboard.as_ref(), Some(&parent.root));
	let last_click = c.serial;
	hint.set_modal();
	sync(&mut d, &mut c);
	click(&mut d, 20., 20.);
	sync(&mut d, &mut c);
	assert_eq!(c.serial, last_click);
	assert!(c.pointer.is_none());
	assert_eq!(c.keyboard.as_ref(), Some(&dialog.root));
	assert!(matches!(
		d.manual(Action::ActivateWindow { window: parent.id }),
		Err(ActionError::Denied)
	));
	dialog.top.set_minimized();
	sync(&mut d, &mut c);
	assert_eq!(scene(&d, 0), [dialog.id, parent.id]);
	let other = open(&mut d, &mut c, &q, &mut sync, None, (380, 240));
	chord(&mut d, &[64, 23]); // Alt+Tab skips the blocked parent.
	sync(&mut d, &mut c);
	assert_eq!(c.keyboard.as_ref(), Some(&dialog.root));
	chord(&mut d, &[64, 23]);
	sync(&mut d, &mut c);
	assert_eq!(c.keyboard.as_ref(), Some(&other.root));
	click(&mut d, 20., 20.);
	sync(&mut d, &mut c);
	assert_eq!(c.keyboard.as_ref(), Some(&dialog.root));
	assert_eq!(c.serial, last_click);
	hint.unset_modal();
	sync(&mut d, &mut c);
	click(&mut d, 20., 20.);
	sync(&mut d, &mut c);
	assert_eq!(c.keyboard, Some(parent.root));
	assert_ne!(c.serial, last_click);
}

#[test]
fn reparent_clear_and_unmap_do_not_reconnect_stale_links() {
	let mut display = Display::new().unwrap();
	let mut d = new_desktop(display.handle()).unwrap();
	d.configure_nested((1920, 600).into(), 2);
	let (q, mut sync) = connect(&mut display);
	let mut c = Client::default();
	sync(&mut d, &mut c);
	let first = open(&mut d, &mut c, &q, &mut sync, None, (180, 120));
	let second = open(&mut d, &mut c, &q, &mut sync, None, (400, 300));
	d.manual(Action::MoveWindowToOutput {
		window: second.id,
		output: d.screens[1].id,
	})
	.unwrap();
	let dialog = open(&mut d, &mut c, &q, &mut sync, Some(&first), (300, 230));
	// Larger than the parent in the top left corner, with client shadows.
	assert_eq!(d.origin(d.windows.last().unwrap()), (-8, -8).into());
	dialog.top.set_parent(Some(&second.top));
	sync(&mut d, &mut c);
	assert_eq!(scene(&d, 1), [dialog.id, second.id]);
	assert_eq!(scene(&d, 0), [first.id]);
	dialog.top.set_parent(None);
	sync(&mut d, &mut c);
	d.manual(Action::ActivateWindow { window: second.id })
		.unwrap();
	assert_eq!(scene(&d, 1), [second.id, dialog.id]);
	dialog.top.set_parent(Some(&second.top));
	sync(&mut d, &mut c);
	assert_eq!(scene(&d, 1), [dialog.id, second.id]);
	assert_eq!(c.keyboard.as_ref(), Some(&second.root));
	let child = open(&mut d, &mut c, &q, &mut sync, Some(&dialog), (150, 100));
	dialog.root.attach(None, 0, 0);
	dialog.root.commit();
	sync(&mut d, &mut c);
	assert_eq!(scene(&d, 1), [child.id, second.id]);
	assert_eq!(d.windows.last().unwrap().parent, Some(second.id));
	assert_eq!(c.keyboard.as_ref(), Some(&child.root));
	dialog.root.commit();
	sync(&mut d, &mut c);
	buffer_mapper(&c, &q)(&dialog.root, &dialog.xdg, 300, 230);
	sync(&mut d, &mut c);
	assert_eq!(d.windows.last().unwrap().parent, None);
	assert_eq!(scene(&d, 1), [child.id, second.id]);
	second.close();
	sync(&mut d, &mut c);
	assert_eq!(scene(&d, 1), [child.id]);
	assert!(d.windows.iter().all(|w| w.parent.is_none()));
	assert_eq!(c.keyboard.as_ref(), Some(&dialog.root));
	child.close();
	sync(&mut d, &mut c);
	assert_eq!(c.keyboard, Some(dialog.root));
}

#[test]
#[ignore = "requires GTK 3 and PyGObject, exercised by scripts/test-compositor.sh"]
fn gtk_file_chooser() {
	let dir = tempfile::tempdir().unwrap();
	let (mut d, mut display) = TestDisplay::new(dir.path());
	d.configure_nested((2400, 800).into(), 2);
	let _gtk = TestClient(
		Command::new("/usr/bin/python3")
			.arg(concat!(
				env!("CARGO_MANIFEST_DIR"),
				"/../scripts/dialog-probe.py"
			))
			.arg("--test")
			.current_dir(dir.path())
			.env_remove("WAYLAND_SOCKET")
			.env("XDG_RUNTIME_DIR", dir.path())
			.env("HOME", dir.path())
			.env("GSETTINGS_BACKEND", "memory")
			.env("GIO_USE_VFS", "local")
			.env("WAYLAND_DISPLAY", "display")
			.env("GDK_BACKEND", "wayland")
			.spawn()
			.unwrap(),
	);
	display.wait(&mut d, |d| {
		d.windows
			.first()
			.is_some_and(|w| w.surface.current_state().states.contains(State::Activated))
	});
	let parent = d.windows[0].id;
	d.manual(Action::MoveWindowToOutput {
		window: parent,
		output: d.screens[1].id,
	})
	.unwrap();
	chord(&mut d, &[67]); // F1
	display.wait(&mut d, |d| {
		d.windows.len() == 2
			&& d.windows[1]
				.surface
				.current_state()
				.states
				.contains(State::Activated)
	});
	let dialog = &d.windows[1];
	assert_eq!(dialog.parent, Some(parent));
	assert_eq!(scene(&d, 1), [dialog.id, parent]);
	let area = d.area(dialog);
	let bounds = dialog.committed_bounds(area.size);
	assert!(bounds.loc.x >= 0 && bounds.loc.y >= 0);
	assert!(
		bounds.loc.x + bounds.size.w <= area.size.w && bounds.loc.y + bounds.size.h <= area.size.h
	);
	chord(&mut d, &[9]); // Escape
	display.wait(&mut d, |d| {
		d.windows.len() == 1
			&& d.windows[0]
				.surface
				.current_state()
				.states
				.contains(State::Activated)
	});
	chord(&mut d, &[38]);
	display.wait(&mut d, |_| dir.path().join("typed").is_file());
}
