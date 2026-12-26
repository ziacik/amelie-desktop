use super::*;
use crate::{ClientState, new_desktop, render, send_frames};
use smithay::{
	backend::{
		egl::{EGLContext, EGLDisplay, native::EGLSurfacelessDisplay},
		renderer::{Bind, ExportMem, Offscreen, gles::GlesRenderbuffer},
	},
	input::pointer::MotionEvent,
	reexports::wayland_server::Display,
	utils::{Rectangle, SERIAL_COUNTER},
};
use std::{
	io::Write,
	os::{fd::AsFd, unix::net::UnixStream},
	sync::Arc,
};
use wayland_client::{
	Connection, Dispatch, Proxy, QueueHandle, delegate_noop,
	protocol::{
		wl_buffer, wl_callback, wl_compositor, wl_pointer, wl_registry, wl_seat, wl_shm,
		wl_shm_pool, wl_surface,
	},
};
use wayland_protocols::wp::cursor_shape::v1::client::{
	wp_cursor_shape_device_v1::{Shape, WpCursorShapeDeviceV1},
	wp_cursor_shape_manager_v1::WpCursorShapeManagerV1,
};

#[test]
fn legacy_theme_alias_uses_nearest_size_and_survives_removal() {
	let dir = tempfile::tempdir().unwrap();
	let cursors = dir.path().join("cursors");
	fs::create_dir(&cursors).unwrap();
	// Two 2x1 images with distinct hotspots, nominally 16 and 32 pixels.
	let mut file = b"Xcur".to_vec();
	let image = 0xfffd_0002;
	let mut write = |words: &[u32]| file.extend(words.iter().flat_map(|w| w.to_le_bytes()));
	write(&[16, 0x10000, 2]); // Header
	write(&[image, 16, 40, image, 32, 84]); // Table of contents
	for (size, hotspot) in [(16, 0), (32, 1)] {
		write(&[
			36, image, size, 1, 2, 1, hotspot, 0, 0, 0xffffffff, 0xffffffff,
		]);
	}
	fs::write(cursors.join("xterm"), file).unwrap();
	fs::write(cursors.join("text"), b"broken").unwrap();
	let mut theme = Theme::new(CursorTheme::load(dir.path().to_str().unwrap()), 28);
	assert_eq!(theme.image(CursorIcon::Text).hotspot, (1, 0).into());
	dir.close().unwrap();
	assert_eq!(theme.image(CursorIcon::Text).hotspot, (1, 0).into());
}

#[derive(Default)]
struct Probe {
	globals: HashMap<String, u32>,
	frame: bool,
}

impl Dispatch<wl_registry::WlRegistry, ()> for Probe {
	fn event(
		state: &mut Self,
		_: &wl_registry::WlRegistry,
		event: wl_registry::Event,
		_: &(),
		_: &Connection,
		_: &QueueHandle<Self>,
	) {
		if let wl_registry::Event::Global {
			name, interface, ..
		} = event
		{
			state.globals.insert(interface, name);
		}
	}
}

impl Dispatch<wl_callback::WlCallback, ()> for Probe {
	fn event(
		state: &mut Self,
		_: &wl_callback::WlCallback,
		_: wl_callback::Event,
		_: &(),
		_: &Connection,
		_: &QueueHandle<Self>,
	) {
		state.frame = true;
	}
}

delegate_noop!(Probe: ignore wl_compositor::WlCompositor);
delegate_noop!(Probe: ignore wl_surface::WlSurface);
delegate_noop!(Probe: ignore wl_seat::WlSeat);
delegate_noop!(Probe: ignore wl_pointer::WlPointer);
delegate_noop!(Probe: ignore wl_shm::WlShm);
delegate_noop!(Probe: ignore wl_shm_pool::WlShmPool);
delegate_noop!(Probe: ignore wl_buffer::WlBuffer);
delegate_noop!(Probe: ignore WpCursorShapeManagerV1);
delegate_noop!(Probe: ignore WpCursorShapeDeviceV1);

#[test]
#[ignore = "requires surfaceless EGL, exercised by scripts/test-compositor.sh"]
fn cursor_across_outputs() -> crate::Result<()> {
	// Keep the server and client on this thread. Drive pointer focus explicitly.
	let mut display = Display::<Desktop>::new()?;
	let mut handle = display.handle();
	let mut desktop = new_desktop(handle.clone())?;
	desktop.configure_nested((128, 48).into(), 2);
	let (server, socket) = UnixStream::pair()?;
	server.set_nonblocking(true)?;
	socket.set_nonblocking(true)?;
	let client = handle.insert_client(server, Arc::new(ClientState::default()))?;
	let conn = Connection::from_socket(socket)?;
	let mut queue = conn.new_event_queue::<Probe>();
	let qh = queue.handle();
	let registry = conn.display().get_registry(&qh, ());
	let mut dispatch = |d: &mut Desktop| -> crate::Result<()> {
		conn.flush()?;
		d.dispatch_clients(&mut display)?;
		display.flush_clients()?;
		Ok(())
	};
	dispatch(&mut desktop)?;
	let mut probe = Probe::default();
	queue.prepare_read().unwrap().read()?;
	queue.dispatch_pending(&mut probe)?;
	let globals = &probe.globals;
	let seat: wl_seat::WlSeat = registry.bind(globals["wl_seat"], 1, &qh, ());
	let compositor: wl_compositor::WlCompositor =
		registry.bind(globals["wl_compositor"], 5, &qh, ());
	let shm: wl_shm::WlShm = registry.bind(globals["wl_shm"], 1, &qh, ());
	let manager: WpCursorShapeManagerV1 =
		registry.bind(globals["wp_cursor_shape_manager_v1"], 1, &qh, ());
	let pointer = seat.get_pointer(&qh, ());
	let shapes = manager.get_pointer(&pointer, &qh, ());
	let window = compositor.create_surface(&qh, ());
	let surface = compositor.create_surface(&qh, ());
	dispatch(&mut desktop)?;
	let target: WlSurface = client.object_from_protocol_id(&handle, window.id().protocol_id())?;
	let serial = SERIAL_COUNTER.next_serial();
	desktop.seat.get_pointer().unwrap().motion(
		&mut desktop,
		Some((target, (0., 0.).into())),
		&MotionEvent {
			location: (65., 12.).into(),
			serial,
			time: 1,
		},
	);
	for (shape, icon) in [
		(Shape::Text, CursorIcon::Text),
		(Shape::Pointer, CursorIcon::Pointer),
		(Shape::Grabbing, CursorIcon::Grabbing),
		(Shape::SeResize, CursorIcon::SeResize),
	] {
		desktop.redraw = false;
		shapes.set_shape(serial.into(), shape);
		dispatch(&mut desktop)?;
		assert!(desktop.redraw);
		assert_eq!(desktop.cursor_status(), CursorImageStatus::Named(icon));
	}

	// Position a solid red 6x4 cursor across the seam between two 64px outputs.
	let mut file = tempfile::tempfile()?;
	file.write_all(&[0, 0, 255, 255].repeat(24))?;
	let pool = shm.create_pool(file.as_fd(), 96, &qh, ());
	let buffer = pool.create_buffer(0, 6, 4, 24, wl_shm::Format::Argb8888, &qh, ());
	pointer.set_cursor(serial.into(), Some(&surface), 4, 2);
	surface.attach(Some(&buffer), 0, 0);
	surface.damage(0, 0, 6, 4);
	surface.frame(&qh, ());
	surface.commit();
	dispatch(&mut desktop)?;

	// SAFETY: this test exclusively owns the surfaceless context on this thread.
	let egl = unsafe { EGLDisplay::new(EGLSurfacelessDisplay)? };
	let context = EGLContext::new(&egl)?;
	let mut renderer = unsafe { GlesRenderer::new(context)? };
	let size = (64, 48).into();
	let mut target: GlesRenderbuffer = renderer.create_buffer(Fourcc::Abgr8888, size)?;
	let mut theme = Theme::new(CursorTheme::load("amelie-missing-theme"), 24);
	let mut pixels = |d: &Desktop, output: usize| -> crate::Result<Vec<u8>> {
		let mut frame = renderer.bind(&mut target)?;
		let _ = render(
			d,
			&mut renderer,
			&mut frame,
			d.screens[output].rect,
			Transform::Normal,
			Some(&mut theme),
		)?;
		let mapping =
			renderer.copy_framebuffer(&frame, Rectangle::from_size(size), Fourcc::Abgr8888)?;
		Ok(renderer.map_texture(&mapping)?.to_vec())
	};
	let red = |frame: &[u8]| {
		frame
			.as_chunks::<4>()
			.0
			.iter()
			.copied()
			.enumerate()
			.filter(|(_, pixel)| *pixel == [255, 0, 0, 255])
			.map(|(i, _)| (i % 64, i / 64))
			.collect::<Vec<_>>()
	};
	let block = |start, width| {
		(10..14)
			.flat_map(|y| (start..start + width).map(move |x| (x, y)))
			.collect::<Vec<_>>()
	};
	assert_eq!(red(&pixels(&desktop, 0)?), block(61, 3));
	assert_eq!(red(&pixels(&desktop, 1)?), block(0, 3));
	send_frames(&desktop, &desktop.screens[1]);
	dispatch(&mut desktop)?;
	queue.prepare_read().unwrap().read()?;
	queue.dispatch_pending(&mut probe)?;
	assert!(probe.frame);

	desktop.redraw = false;
	pointer.set_cursor(serial.into(), Some(&surface), 2, 2);
	dispatch(&mut desktop)?;
	assert!(desktop.redraw);
	assert_eq!(red(&pixels(&desktop, 0)?), block(63, 1));
	surface.offset(1, 0);
	surface.commit();
	dispatch(&mut desktop)?;
	assert!(red(&pixels(&desktop, 0)?).is_empty());
	assert_eq!(red(&pixels(&desktop, 1)?), block(0, 6));
	surface.destroy();
	dispatch(&mut desktop)?;
	assert_eq!(desktop.cursor_status(), CursorImageStatus::default_named());
	pointer.set_cursor(serial.into(), None, 0, 0);
	dispatch(&mut desktop)?;
	assert_eq!(desktop.cursor_status(), CursorImageStatus::Hidden);
	let background = pixels(&desktop, 1)?;
	assert_eq!(background, [16, 35, 42, 255].repeat(64 * 48));

	desktop.pointer_motion((127., 47.).into(), 2);
	shapes.set_shape(serial.into(), Shape::Text);
	dispatch(&mut desktop)?;
	assert_eq!(desktop.cursor_status(), CursorImageStatus::default_named());
	assert_eq!(pixels(&desktop, 0)?, background);
	let corner = pixels(&desktop, 1)?;
	assert_eq!(
		&corner[..corner.len() - 4],
		&background[..background.len() - 4]
	);
	assert_eq!(&corner[corner.len() - 4..], &[255; 4]);
	desktop.pointer_motion((32., 12.).into(), 3);
	assert_eq!(pixels(&desktop, 1)?, background);
	let arrow = pixels(&desktop, 0)?;
	let pixel = |x: usize, y: usize| &arrow[(y * 64 + x) * 4..][..4];
	assert_eq!(pixel(32, 12), &[255; 4]);
	assert_eq!(pixel(33, 14), &[0, 0, 0, 255]);
	Ok(())
}
