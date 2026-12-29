use super::*;
mod actions;
mod dialogs;
mod drag;
mod switcher;
use smithay::backend::input::ButtonState;
use std::os::unix::net::UnixStream;
use wayland_client::{
	Connection, Dispatch, QueueHandle, WEnum, delegate_noop,
	protocol::{
		wl_buffer, wl_compositor, wl_keyboard, wl_pointer, wl_registry, wl_seat, wl_shm,
		wl_shm_pool, wl_surface,
	},
};
use wayland_protocols::xdg::dialog::v1::client::{xdg_dialog_v1, xdg_wm_dialog_v1};
use wayland_protocols::xdg::shell::client::{
	xdg_popup, xdg_positioner, xdg_surface, xdg_toplevel, xdg_wm_base,
};

#[derive(Default)]
struct Client {
	dialogs: Option<xdg_wm_dialog_v1::XdgWmDialogV1>,
	wm: Option<xdg_wm_base::XdgWmBase>,
	compositor: Option<wl_compositor::WlCompositor>,
	shm: Option<wl_shm::WlShm>,
	seat: Option<wl_seat::WlSeat>,
	serial: u32,
	size: (i32, i32),
	resizing: bool,
	pointer: Option<wl_surface::WlSurface>,
	keyboard: Option<wl_surface::WlSurface>,
	keys: Vec<u32>,
	releases: Vec<u32>,
	closes: usize,
	key_serial: u32,
	configured: Vec<(i32, i32)>,
	token: Option<u32>,
	done: Vec<xdg_popup::XdgPopup>,
}

impl Dispatch<wl_registry::WlRegistry, ()> for Client {
	fn event(
		c: &mut Self,
		registry: &wl_registry::WlRegistry,
		event: wl_registry::Event,
		_: &(),
		_: &Connection,
		q: &QueueHandle<Self>,
	) {
		if let wl_registry::Event::Global {
			name, interface, ..
		} = event
		{
			match interface.as_str() {
				"wl_compositor" => c.compositor = Some(registry.bind(name, 4, q, ())),
				"wl_shm" => c.shm = Some(registry.bind(name, 1, q, ())),
				"wl_seat" => {
					let seat: wl_seat::WlSeat = registry.bind(name, 5, q, ());
					seat.get_keyboard(q, ());
					seat.get_pointer(q, ());
					c.seat = Some(seat);
				}
				"xdg_wm_dialog_v1" => c.dialogs = Some(registry.bind(name, 1, q, ())),
				"xdg_wm_base" => c.wm = Some(registry.bind(name, 3, q, ())),
				_ => {}
			}
		}
	}
}

delegate_noop!(Client: ignore wl_compositor::WlCompositor);
delegate_noop!(Client: ignore wl_shm::WlShm);
delegate_noop!(Client: ignore wl_shm_pool::WlShmPool);
delegate_noop!(Client: ignore wl_buffer::WlBuffer);
delegate_noop!(Client: ignore wl_seat::WlSeat);
delegate_noop!(Client: ignore wl_surface::WlSurface);
delegate_noop!(Client: ignore xdg_wm_dialog_v1::XdgWmDialogV1);
delegate_noop!(Client: ignore xdg_dialog_v1::XdgDialogV1);
delegate_noop!(Client: ignore xdg_wm_base::XdgWmBase);
delegate_noop!(Client: ignore xdg_positioner::XdgPositioner);
impl Dispatch<xdg_toplevel::XdgToplevel, ()> for Client {
	fn event(
		c: &mut Self,
		_: &xdg_toplevel::XdgToplevel,
		e: xdg_toplevel::Event,
		_: &(),
		_: &Connection,
		_: &QueueHandle<Self>,
	) {
		if matches!(e, xdg_toplevel::Event::Close) {
			c.closes += 1;
		}
		if let xdg_toplevel::Event::Configure {
			width,
			height,
			states,
		} = e
		{
			c.size = (width, height);
			c.resizing = states
				.as_chunks::<4>()
				.0
				.contains(&(xdg_toplevel::State::Resizing as u32).to_ne_bytes());
		}
	}
}

impl Dispatch<xdg_surface::XdgSurface, ()> for Client {
	fn event(
		_: &mut Self,
		s: &xdg_surface::XdgSurface,
		e: xdg_surface::Event,
		_: &(),
		_: &Connection,
		_: &QueueHandle<Self>,
	) {
		if let xdg_surface::Event::Configure { serial } = e {
			s.ack_configure(serial);
		}
	}
}
impl Dispatch<xdg_popup::XdgPopup, ()> for Client {
	fn event(
		c: &mut Self,
		p: &xdg_popup::XdgPopup,
		e: xdg_popup::Event,
		_: &(),
		_: &Connection,
		_: &QueueHandle<Self>,
	) {
		match e {
			xdg_popup::Event::Configure { x, y, .. } => c.configured.push((x, y)),
			xdg_popup::Event::Repositioned { token } => c.token = Some(token),
			xdg_popup::Event::PopupDone => c.done.push(p.clone()),
			_ => {}
		}
	}
}
impl Dispatch<wl_keyboard::WlKeyboard, ()> for Client {
	fn event(
		c: &mut Self,
		_: &wl_keyboard::WlKeyboard,
		e: wl_keyboard::Event,
		_: &(),
		_: &Connection,
		_: &QueueHandle<Self>,
	) {
		match e {
			wl_keyboard::Event::Enter { surface, .. } => c.keyboard = Some(surface),
			wl_keyboard::Event::Leave { .. } => c.keyboard = None,
			wl_keyboard::Event::Key {
				key,
				serial,
				state: WEnum::Value(wl_keyboard::KeyState::Pressed),
				..
			} => {
				c.key_serial = serial;
				c.keys.push(key);
			}
			wl_keyboard::Event::Key {
				key,
				state: WEnum::Value(wl_keyboard::KeyState::Released),
				..
			} => c.releases.push(key),
			_ => {}
		}
	}
}
impl Dispatch<wl_pointer::WlPointer, ()> for Client {
	fn event(
		c: &mut Self,
		_: &wl_pointer::WlPointer,
		e: wl_pointer::Event,
		_: &(),
		_: &Connection,
		_: &QueueHandle<Self>,
	) {
		match e {
			wl_pointer::Event::Enter { surface, .. } => c.pointer = Some(surface),
			wl_pointer::Event::Leave { .. } => c.pointer = None,
			wl_pointer::Event::Button {
				serial,
				state: WEnum::Value(wl_pointer::ButtonState::Pressed),
				..
			} => c.serial = serial,
			_ => {}
		}
	}
}

fn connect(
	display: &mut Display<Desktop>,
) -> (
	QueueHandle<Client>,
	impl FnMut(&mut Desktop, &mut Client) + '_,
) {
	let (server, socket) = UnixStream::pair().unwrap();
	display
		.handle()
		.insert_client(server, Arc::new(ClientState::default()))
		.unwrap();
	let conn = Connection::from_socket(socket).unwrap();
	let mut queue = conn.new_event_queue();
	let q = queue.handle();

	conn.display().get_registry(&q, ());
	let sync = move |d: &mut Desktop, c: &mut Client| {
		conn.flush().unwrap();
		d.dispatch_clients(display).unwrap();
		display.flush_clients().unwrap();
		if let Err(err) = queue.prepare_read().unwrap().read() {
			assert!(
				matches!(err, wayland_client::backend::WaylandError::Io(ref e) if e.kind() == std::io::ErrorKind::WouldBlock),
				"{err}"
			);
		}
		queue.dispatch_pending(c).unwrap();
	};

	(q, sync)
}

fn buffer_mapper(
	c: &Client,
	q: &QueueHandle<Client>,
) -> impl Fn(&wl_surface::WlSurface, &xdg_surface::XdgSurface, i32, i32) + use<> {
	let q = q.clone();
	let file = tempfile::tempfile().unwrap();
	file.set_len(1024 * 640 * 4).unwrap();
	let pool = c
		.shm
		.as_ref()
		.unwrap()
		.create_pool(file.as_fd(), 1024 * 640 * 4, &q, ());
	move |root: &wl_surface::WlSurface, xdg: &xdg_surface::XdgSurface, w, h| {
		let buffer = pool.create_buffer(
			0,
			w + 16,
			h + 16,
			(w + 16) * 4,
			wl_shm::Format::Xrgb8888,
			&q,
			(),
		);
		xdg.set_window_geometry(8, 8, w, h);
		root.attach(Some(&buffer), 0, 0);
		root.commit();
	}
}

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

#[test]
fn native_popups() {
	let mut display = Display::new().unwrap();
	let mut d = new_desktop(display.handle()).unwrap();
	d.configure_nested((960, 600).into(), 1);
	let (q, mut sync) = connect(&mut display);
	let mut c = Client::default();
	sync(&mut d, &mut c);
	let compositor = c.compositor.clone().unwrap();
	let wm = c.wm.clone().unwrap();
	let seat = c.seat.clone().unwrap();
	let surface = || {
		let root = compositor.create_surface(&q, ());
		let xdg = wm.get_xdg_surface(&root, &q, ());
		(root, xdg)
	};
	let map = buffer_mapper(&c, &q);
	let (main, top) = surface();
	let role = top.get_toplevel(&q, ());
	main.commit();
	sync(&mut d, &mut c);
	map(&main, &top, 960, 600);
	sync(&mut d, &mut c);
	let click = |d: &mut Desktop, x, y| {
		d.motion((x, y).into(), 1);
		d.button(0x110, ButtonState::Pressed, 2);
		d.button(0x110, ButtonState::Released, 3);
	};
	click(&mut d, 940., 580.);
	sync(&mut d, &mut c);
	assert_ne!(c.serial, 0);
	let position = |x, y| {
		let p = wm.create_positioner(&q, ());
		p.set_size(120, 80);
		p.set_anchor_rect(x, y, 10, 10);
		p.set_anchor(xdg_positioner::Anchor::BottomRight);
		p.set_gravity(xdg_positioner::Gravity::BottomRight);
		p.set_constraint_adjustment(
			xdg_positioner::ConstraintAdjustment::FlipX
				| xdg_positioner::ConstraintAdjustment::FlipY,
		);
		p
	};
	let open = |parent: &xdg_surface::XdgSurface, x, y, serial| {
		let (root, xdg) = surface();
		let menu = xdg.get_popup(Some(parent), &position(x, y), &q, ());
		menu.grab(&seat, serial);
		root.commit();
		(root, xdg, menu)
	};
	let (root, xdg, menu) = open(&top, 930, 570, c.serial);
	sync(&mut d, &mut c);
	assert_eq!(c.configured, [(810, 490)]);
	map(&root, &xdg, 120, 80);
	sync(&mut d, &mut c);
	let origin = |d: &Desktop| d.paint_order(&d.screens[0]).next().unwrap().1;
	assert_eq!(origin(&d), (802, 482).into());
	menu.reposition(&position(110, 90), 42);
	sync(&mut d, &mut c);
	assert_eq!(c.token, Some(42));
	assert_eq!(c.configured.last(), Some(&(120, 100)));
	assert_eq!(origin(&d), (802, 482).into());
	root.commit();
	sync(&mut d, &mut c);
	assert_eq!(origin(&d), (112, 92).into());
	d.motion((150., 140.).into(), 1);
	d.button(0x110, ButtonState::Pressed, 2);
	sync(&mut d, &mut c);
	role._move(&seat, c.serial);
	sync(&mut d, &mut c);
	assert!(d.drag.is_none());
	assert!(d.seat.get_keyboard().unwrap().is_grabbed());
	d.button(0x110, ButtonState::Released, 3);
	sync(&mut d, &mut c);
	assert_eq!(c.pointer.as_ref(), Some(&root));
	assert_eq!(c.keyboard.as_ref(), Some(&root));
	let (child, sub, submenu) = open(&xdg, 70, 30, c.serial);
	sync(&mut d, &mut c);
	map(&child, &sub, 120, 80);
	sync(&mut d, &mut c);
	assert_eq!(origin(&d), (192, 132).into());
	click(&mut d, 210., 150.);
	chord(&mut d, &[64, 70]);
	chord(&mut d, &[9]);
	sync(&mut d, &mut c);
	assert_eq!(c.keyboard, Some(child));
	assert_eq!(c.pointer, c.keyboard);
	assert_eq!(c.closes, 0);
	assert_eq!(c.keys, [56, 1]); // A client handles Escape by destroying the top menu.
	submenu.destroy();
	sync(&mut d, &mut c);
	assert_eq!(c.keyboard, Some(root));
	click(&mut d, 30., 30.);
	sync(&mut d, &mut c);
	assert_eq!(c.done, std::slice::from_ref(&menu));
	assert_eq!(c.keyboard, Some(main.clone()));
	menu.destroy();
	sync(&mut d, &mut c);

	// A guessed serial cannot redirect input.
	let (_, _, denied) = open(&top, 40, 40, 0);
	sync(&mut d, &mut c);
	assert_eq!(c.done.last(), Some(&denied));
	assert_eq!(c.keyboard.as_ref(), Some(&main));
	assert!(!d.seat.get_keyboard().unwrap().is_grabbed());
	denied.destroy();
	sync(&mut d, &mut c);

	// Firefox-style panels accept clicks without a keyboard grab.
	let (panel, base) = surface();
	let anchor = position(600, 20);
	anchor.set_reactive();
	let passive = base.get_popup(Some(&top), &anchor, &q, ());
	panel.commit();
	sync(&mut d, &mut c);
	map(&panel, &base, 120, 80);
	sync(&mut d, &mut c);
	assert_eq!(origin(&d), (602, 22).into());
	d.configure_nested((1360, 600).into(), 2);
	sync(&mut d, &mut c);
	assert_eq!(c.configured.last(), Some(&(480, 30)));
	panel.commit();
	sync(&mut d, &mut c);
	assert_eq!(origin(&d), (472, 22).into());
	// Even a passive popup from the same client is a separate surface tree.
	d.motion((510., 55.).into(), 1);
	d.button(0x110, ButtonState::Pressed, 2);
	sync(&mut d, &mut c);
	role._move(&seat, c.serial);
	sync(&mut d, &mut c);
	assert!(d.drag.is_none());
	d.button(0x110, ButtonState::Released, 3);
	sync(&mut d, &mut c);
	assert_eq!(c.pointer, Some(panel));
	assert_eq!(c.keyboard, Some(main.clone()));
	assert_eq!(d.windows.len(), 1);
	passive.destroy();
	sync(&mut d, &mut c);
	assert_eq!(c.pointer.as_ref(), Some(&main));
	// Open with the keyboard and reuse its serial for a hover submenu.
	chord(&mut d, &[135]);
	sync(&mut d, &mut c);
	assert_ne!(c.key_serial, 0);
	let (root, xdg, menu) = open(&top, 30, 30, c.key_serial);
	sync(&mut d, &mut c);
	map(&root, &xdg, 120, 80);
	sync(&mut d, &mut c);
	assert_eq!(c.keyboard, Some(root));
	// Parent unmap also tears down an active nested grab, child first.
	let (child, sub, submenu) = open(&xdg, 70, 30, c.key_serial);
	sync(&mut d, &mut c);
	map(&child, &sub, 120, 80);
	sync(&mut d, &mut c);
	assert_eq!(c.keyboard, Some(child));
	main.attach(None, 0, 0);
	main.commit();
	sync(&mut d, &mut c);
	assert!(c.done.ends_with(&[submenu, menu]));
	assert!(d.paint_order(&d.screens[0]).next().is_none());
	assert!(c.keyboard.is_none());
	assert!(!d.seat.get_keyboard().unwrap().is_grabbed());
	assert!(!d.seat.get_pointer().unwrap().is_grabbed());
}

#[test]
fn alt_f4_allows_declining_and_retrying_close() {
	let mut display = Display::new().unwrap();
	let mut d = new_desktop(display.handle()).unwrap();
	d.configure_nested((960, 600).into(), 1);
	chord(&mut d, &[64, 70]);
	let (q, mut sync) = connect(&mut display);
	let mut c = Client::default();
	sync(&mut d, &mut c);
	let root = c.compositor.as_ref().unwrap().create_surface(&q, ());
	let xdg = c.wm.as_ref().unwrap().get_xdg_surface(&root, &q, ());
	let _role = xdg.get_toplevel(&q, ());
	root.commit();
	sync(&mut d, &mut c);
	buffer_mapper(&c, &q)(&root, &xdg, 400, 300);
	sync(&mut d, &mut c);

	chord(&mut d, &[133, 40]); // Show Desktop
	chord(&mut d, &[64, 70]);
	chord(&mut d, &[133, 40]);
	sync(&mut d, &mut c);
	assert_eq!(c.closes, 0);
	c.keys.clear();
	c.releases.clear();

	let (alt, f4) = (Keycode::new(64), Keycode::new(70));
	d.key(alt, Pressed, 1);
	d.key(f4, Pressed, 2);
	d.key(f4, Pressed, 3);
	d.key(alt, Released, 4);
	d.key(f4, Released, 5);
	// Ignore close and keep typing in the same window.
	chord(&mut d, &[38]);
	sync(&mut d, &mut c);
	assert_eq!(c.closes, 1);
	assert_eq!(c.keyboard.as_ref(), Some(&root));
	assert_eq!(c.keys, [56, 30]);
	assert_eq!(c.releases, [56, 30]);
	chord(&mut d, &[64, 70]);
	sync(&mut d, &mut c);
	assert_eq!(c.closes, 2);

	d.focus_mode = Some("smithay-focus");
	d.request_lock();
	chord(&mut d, &[64, 70]);
	sync(&mut d, &mut c);
	assert_eq!(c.closes, 2);
}
