mod auth;
mod input;
mod paint;
#[path = "../../player.rs"]
mod player;
#[path = "../../poll.rs"]
mod poll;
use player::{Display, Player};
use smithay_client_toolkit::{
	compositor::{CompositorHandler, CompositorState},
	delegate_compositor, delegate_output, delegate_registry, delegate_session_lock, delegate_shm,
	delegate_subcompositor,
	output::{OutputHandler, OutputState},
	registry::{ProvidesRegistryState, RegistryState},
	registry_handlers,
	seat::SeatState,
	session_lock::{
		SessionLock, SessionLockHandler, SessionLockState, SessionLockSurface,
		SessionLockSurfaceConfigure,
	},
	shm::{Shm, ShmHandler, slot::SlotPool},
	subcompositor::SubcompositorState,
};
use std::{
	ffi::{CStr, CString},
	io::{self, Write},
	os::{
		fd::{AsFd, FromRawFd, OwnedFd},
		unix::ffi::OsStrExt,
		unix::net::UnixDatagram,
	},
	rc::Rc,
};
use wayland_client::{
	Connection, QueueHandle,
	globals::registry_queue_init,
	protocol::{
		wl_output::{Transform, WlOutput},
		wl_shm::Format,
		wl_subsurface::WlSubsurface,
		wl_surface::WlSurface,
	},
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
type Q = QueueHandle<App>;

struct Child(WlSubsurface, WlSurface);
impl Drop for Child {
	fn drop(&mut self) {
		self.0.destroy();
		self.1.destroy();
	}
}

struct Screen {
	player: Option<Player>,
	video: Child,
	face: Child,
	root: SessionLockSurface,
	output: WlOutput,
	size: (u32, u32),
	scale: i32,
	redraw: bool,
	failed: bool,
	pending: Option<std::time::Instant>,
	dirty: bool,
}
impl Screen {
	fn draw(
		&mut self,
		pool: &mut SlotPool,
		photo: Option<&image::RgbImage>,
		face: &paint::Face,
		changed: bool,
	) -> Result<()> {
		let (w, h) = self.size;
		if w == 0 || h == 0 || !(self.redraw || changed) {
			return Ok(());
		}
		let (w, h) = (w * self.scale as u32, h * self.scale as u32);
		let root = self.root.wl_surface();
		if self.redraw {
			let (buffer, data) =
				pool.create_buffer(w as i32, h as i32, 4 * w as i32, Format::Xrgb8888)?;
			paint::background(data, w, h, photo);
			root.set_buffer_scale(self.scale);
			root.damage(0, 0, i32::MAX, i32::MAX);
			buffer.attach_to(root)?;
		}
		let (buffer, data) =
			pool.create_buffer(w as i32, h as i32, 4 * w as i32, Format::Argb8888)?;
		face.draw(data, w, h, self.scale);
		let surface = &self.face.1;
		surface.set_buffer_scale(self.scale);
		buffer.attach_to(surface)?;
		surface.damage(0, 0, i32::MAX, i32::MAX);
		surface.commit();
		root.commit();
		self.redraw = false;
		Ok(())
	}

	fn animate(&mut self, gpu: &Rc<Display>, file: &CStr, q: &Q) -> Result<()> {
		if self.failed || self.size.0 == 0 || self.size.1 == 0 {
			return Ok(());
		}
		let size = (
			self.size.0 as i32 * self.scale,
			self.size.1 as i32 * self.scale,
		);
		let surface = &self.video.1;
		if self.player.is_none() {
			self.player = Some(Player::new(gpu.clone(), surface, size, file, 0)?);
		}
		let player = self.player.as_mut().unwrap();
		if player.update()? || player.needs_resize(size) {
			player.render(size)?;
			self.dirty = true;
		}
		player.pause(
			self.pending
				.is_some_and(|sent| sent.elapsed().as_secs() >= 2),
		)?;
		if self.dirty && self.pending.is_none() {
			surface.set_buffer_scale(self.scale);
			surface.frame(q, surface.clone());
			surface.damage(0, 0, i32::MAX, i32::MAX);
			player.present()?;
			self.pending = Some(std::time::Instant::now());
			self.dirty = false;
		}
		Ok(())
	}
}

struct App {
	screens: Vec<Screen>,
	compositor: CompositorState,
	subs: SubcompositorState,
	outputs: OutputState,
	seats: SeatState,
	registry: RegistryState,
	shm: Shm,
	input: input::Input,
	status: Option<UnixDatagram>,
	lock: Option<SessionLock>,
	finished: bool,
}
impl App {
	fn add(&mut self, output: WlOutput, q: &Q) {
		let Some(lock) = &self.lock else { return };
		if self.screens.iter().any(|s| s.output == output) {
			return;
		}
		let surface = self.compositor.create_surface(q);
		let root = lock.create_lock_surface(surface.clone(), &output, q);
		let child = || {
			let (role, wl) = self.subs.create_subsurface(surface.clone(), q);
			Child(role, wl)
		};
		let video = child();
		video.0.set_desync();
		let face = child();
		let scale = self
			.outputs
			.info(&output)
			.map_or(1, |info| info.scale_factor.max(1));
		self.screens.push(Screen {
			player: None,
			video,
			face,
			root,
			output,
			size: (0, 0),
			scale,
			redraw: true,
			failed: false,
			pending: None,
			dirty: false,
		});
	}
}
impl SessionLockHandler for App {
	fn locked(&mut self, _: &Connection, _: &Q, _: SessionLock) {}
	fn finished(&mut self, _: &Connection, _: &Q, _: SessionLock) {
		self.finished = true;
	}
	fn configure(
		&mut self,
		_: &Connection,
		_: &Q,
		surface: SessionLockSurface,
		config: SessionLockSurfaceConfigure,
		_: u32,
	) {
		if let Some(s) = self
			.screens
			.iter_mut()
			.find(|s| s.root.wl_surface() == surface.wl_surface())
		{
			s.size = config.new_size;
			s.redraw = true;
		}
	}
}
impl OutputHandler for App {
	fn output_state(&mut self) -> &mut OutputState {
		&mut self.outputs
	}
	fn new_output(&mut self, _: &Connection, q: &Q, output: WlOutput) {
		self.add(output, q)
	}
	fn update_output(&mut self, _: &Connection, _: &Q, _: WlOutput) {}
	fn output_destroyed(&mut self, _: &Connection, _: &Q, output: WlOutput) {
		self.screens.retain(|s| s.output != output)
	}
}
impl CompositorHandler for App {
	fn scale_factor_changed(&mut self, _: &Connection, _: &Q, wl: &WlSurface, scale: i32) {
		if let Some(s) = self.screens.iter_mut().find(|s| s.root.wl_surface() == wl) {
			s.scale = scale.max(1);
			s.redraw = true;
		}
	}
	fn frame(&mut self, _: &Connection, _: &Q, wl: &WlSurface, _: u32) {
		if let Some(s) = self.screens.iter_mut().find(|s| &s.video.1 == wl) {
			s.pending = None;
		}
	}
	fn transform_changed(&mut self, _: &Connection, _: &Q, _: &WlSurface, _: Transform) {}
	fn surface_enter(&mut self, _: &Connection, _: &Q, _: &WlSurface, _: &WlOutput) {}
	fn surface_leave(&mut self, _: &Connection, _: &Q, _: &WlSurface, _: &WlOutput) {}
}
delegate_compositor!(App);
delegate_subcompositor!(App);
delegate_session_lock!(App);
delegate_shm!(App);
delegate_output!(App);
delegate_registry!(App);
impl ProvidesRegistryState for App {
	fn registry(&mut self) -> &mut RegistryState {
		&mut self.registry
	}
	registry_handlers!(OutputState, SeatState);
}
impl ShmHandler for App {
	fn shm_state(&mut self) -> &mut Shm {
		&mut self.shm
	}
}

fn main() -> Result<()> {
	if std::env::args().nth(1).as_deref() == Some("--check") {
		paint::font()?;
		println!("Amélie lock, libmpv API {}", player::version());
		return Ok(());
	}
	// Never use USER or LOGNAME to select the account to authenticate.
	let user = uzers::get_user_by_uid(uzers::get_current_uid()).ok_or("Missing account")?;
	let name = user.name().to_str().ok_or("Invalid account")?.to_owned();
	let font = paint::font()?;
	let conn = Connection::connect_to_env()?;
	let (globals, mut events) = registry_queue_init::<App>(&conn)?;
	let q = events.handle();
	let compositor = CompositorState::bind(&globals, &q)?;
	// Only the compositor supplies a private datagram socket on stdout.
	// Never send keyboard events, account data or password length over it.
	let status = if std::env::args().nth(1).as_deref() == Some("--session") {
		let socket = UnixDatagram::from(io::stdout().as_fd().try_clone_to_owned()?);
		socket.set_nonblocking(true)?;
		Some(socket)
	} else {
		None
	};
	let mut app = App {
		status,
		screens: vec![],
		subs: SubcompositorState::bind(compositor.wl_compositor().clone(), &globals, &q)?,
		compositor,
		outputs: OutputState::new(&globals, &q),
		seats: SeatState::new(&globals, &q),
		registry: RegistryState::new(&globals),
		shm: Shm::bind(&globals, &q)?,
		input: input::Input::new(name),
		lock: None,
		finished: false,
	};
	let mut pool = SlotPool::new(4096, &app.shm)?;
	let manager = SessionLockState::new(&globals, &q);
	events.roundtrip(&mut app)?;
	events.roundtrip(&mut app)?;
	if app.input.keyboards.is_empty() || app.outputs.outputs().next().is_none() {
		return Err("No keyboard or output".into());
	}
	// SAFETY: eventfd returns a fresh descriptor or -1.
	let fd = unsafe { libc::eventfd(0, libc::EFD_CLOEXEC | libc::EFD_NONBLOCK) };
	if fd < 0 {
		return Err(io::Error::last_os_error().into());
	}
	let wake = unsafe { OwnedFd::from_raw_fd(fd) };
	let lock = manager.lock(&q)?;
	app.lock = Some(lock.clone());
	for output in app.outputs.outputs().collect::<Vec<_>>() {
		app.add(output, &q);
	}
	conn.flush()?;
	let media = std::thread::spawn(paint::wallpaper);
	let mut media = Some(media);
	let mut photo = None;
	let mut animation = None;
	let mut announced = false;
	let mut busy = false;
	let mut minute = -1;
	loop {
		events.dispatch_pending(&mut app)?;
		if app.finished {
			return Err("Lock refused or terminated by compositor".into());
		}
		if app.input.authenticated() && lock.is_locked() {
			if let Some(status) = &app.status {
				// Bind the successful transaction to this keyboard focus. A
				// queued unlock must not survive a sleep/wake or VT switch.
				let Some(serial) = app.input.focus else {
					continue;
				};
				let mut reply = [b'U'; 5];
				reply[1..].copy_from_slice(&serial.to_ne_bytes());
				status.send(&reply)?;
			}
			lock.unlock();
			conn.roundtrip()?;
			return Ok(());
		}
		if media.as_ref().is_some_and(|job| job.is_finished()) {
			let (still, video) = media.take().unwrap().join().unwrap_or_default();
			photo = still;
			for screen in &mut app.screens {
				screen.redraw = true
			}
			if let Some(path) = video
				&& let Ok(file) = CString::new(path.as_os_str().as_bytes())
				&& let Ok(gpu) = Display::new(conn.clone(), wake.try_clone()?)
			{
				animation = Some((gpu, file));
			}
		}
		if busy != app.input.busy() {
			busy = app.input.busy();
			if let Some(status) = &app.status {
				status.send(if busy { b"B" } else { b"I" })?;
			}
		}
		let now = chrono::Local::now().timestamp() / 60;
		let changed = std::mem::take(&mut app.input.changed) || minute != now;
		minute = now;
		let face = app.input.face(&font);
		for screen in &mut app.screens {
			screen.draw(&mut pool, photo.as_ref(), &face, changed)?;
		}
		conn.flush()?;
		if !announced
			&& lock.is_locked()
			&& !app.screens.is_empty()
			&& app.screens.iter().all(|s| !s.redraw)
		{
			// The desktop waits for this acknowledgement before requesting suspend.
			if let Some(status) = &app.status {
				status.send(b"\n")?;
			} else {
				io::stdout().write_all(b"\n")?;
			}
			announced = true;
		}
		if announced && let Some((gpu, file)) = &animation {
			for screen in &mut app.screens {
				if screen.animate(gpu, file, &q).is_err() {
					screen.failed = true;
					screen.player = None;
					screen.video.1.attach(None, 0, 0);
					screen.video.1.commit();
				}
			}
		}
		conn.flush()?;
		let timeout = if app.input.busy() || media.is_some() {
			50
		} else {
			1000
		};
		poll::wait(&conn, &wake, timeout)?;
	}
}
