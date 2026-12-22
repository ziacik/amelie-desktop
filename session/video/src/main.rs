mod player;
use player::{Display, Player};
use smithay_client_toolkit::{
	compositor::{CompositorHandler, CompositorState, Region},
	delegate_compositor, delegate_layer, delegate_output, delegate_registry,
	output::{OutputHandler, OutputState},
	registry::{ProvidesRegistryState, RegistryState},
	registry_handlers,
	shell::{
		WaylandSurface,
		wlr_layer::{
			Anchor, Layer, LayerShell, LayerShellHandler, LayerSurface, LayerSurfaceConfigure,
		},
	},
};
use std::{
	env,
	ffi::{CStr, CString},
	io,
	os::{
		fd::{AsRawFd, FromRawFd, OwnedFd},
		unix::ffi::OsStrExt,
	},
	path::Path,
	ptr,
	rc::Rc,
	time::{Duration, Instant},
};
use wayland_client::{
	Connection, QueueHandle,
	globals::registry_queue_init,
	protocol::{
		wl_output::{Transform, WlOutput},
		wl_surface::WlSurface,
	},
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
type Q = QueueHandle<App>;

struct Output {
	// Drop the EGL window before destroying its Wayland surface.
	player: Option<Player>,
	layer: LayerSurface,
	monitor: WlOutput,
	index: u32,
	logical: (u32, u32),
	scale: i32,
	pending: Option<Instant>,
	dirty: bool,
	started: bool,
}
impl Output {
	fn tick(&mut self, gpu: &Rc<Display>, q: &Q, path: &CStr) -> Result<()> {
		let (w, h) = self.logical;
		if w == 0 || h == 0 {
			return Ok(());
		}
		let size = (
			i32::try_from(w)?.saturating_mul(self.scale),
			i32::try_from(h)?.saturating_mul(self.scale),
		);
		let wl = self.layer.wl_surface();
		if self.player.is_none() {
			self.player = Some(Player::new(gpu.clone(), wl, size, path, self.index)?);
		}
		let player = self.player.as_mut().unwrap();
		// Do not commit an empty EGL buffer while the decoder is still opening.
		let frame = player.update()?;
		self.started |= frame;

		if !self.started {
			return Ok(());
		}
		// Always service libmpv promptly. Wayland frame callbacks throttle only
		// the final blit, so an occluded output cannot stall a video decoder.
		if frame || player.needs_resize(size) {
			player.render(size)?;
			self.dirty = true;
		}
		// At most one outstanding frame per monitor. If it is occluded the
		// compositor withholds the callback until that monitor is visible.
		if let Some(sent) = self.pending {
			player.pause(sent.elapsed() >= Duration::from_secs(2))?;
		} else {
			player.pause(false)?;
			if self.dirty {
				wl.set_buffer_scale(self.scale);
				wl.damage(0, 0, i32::MAX, i32::MAX);
				wl.frame(q, wl.clone());
				player.present()?;
				self.pending = Some(Instant::now());
				self.dirty = false;
			}
		}
		Ok(())
	}
}

struct App {
	screens: Vec<Output>,
	compositor: CompositorState,
	shell: LayerShell,
	region: Region,
	opaque: Region,
	registry: RegistryState,
	outputs: OutputState,
	next: u32,
}

impl OutputHandler for App {
	fn output_state(&mut self) -> &mut OutputState {
		&mut self.outputs
	}
	fn new_output(&mut self, _: &Connection, q: &Q, monitor: WlOutput) {
		let surface = self.compositor.create_surface(q);
		let layer = self.shell.create_layer_surface(
			q,
			surface,
			Layer::Background,
			Some("amelie-wallpaper"),
			Some(&monitor),
		);
		layer.set_anchor(Anchor::all());
		layer.set_exclusive_zone(-1);
		layer.set_input_region(Some(self.region.wl_region()));
		layer.set_opaque_region(Some(self.opaque.wl_region()));
		layer.commit();
		let scale = self
			.outputs
			.info(&monitor)
			.map_or(1, |info| info.scale_factor.max(1));
		self.screens.push(Output {
			player: None,
			layer,
			monitor,
			index: self.next,
			logical: (0, 0),
			scale,
			pending: None,
			dirty: true,
			started: false,
		});
		self.next += 1;
	}
	fn update_output(&mut self, _: &Connection, _: &Q, _: WlOutput) {}
	fn output_destroyed(&mut self, _: &Connection, _: &Q, monitor: WlOutput) {
		self.screens.retain(|s| s.monitor != monitor);
	}
}

impl LayerShellHandler for App {
	fn closed(&mut self, _: &Connection, _: &Q, l: &LayerSurface) {
		self.screens.retain(|s| &s.layer != l);
	}
	fn configure(
		&mut self,
		_: &Connection,
		_: &Q,
		l: &LayerSurface,
		c: LayerSurfaceConfigure,
		_: u32,
	) {
		if let Some(s) = self.screens.iter_mut().find(|s| &s.layer == l) {
			s.logical = c.new_size;
			s.dirty = true;
		}
	}
}

impl CompositorHandler for App {
	fn scale_factor_changed(&mut self, _: &Connection, _: &Q, wl: &WlSurface, scale: i32) {
		if let Some(s) = self.screens.iter_mut().find(|s| s.layer.wl_surface() == wl) {
			s.scale = scale.max(1);
			s.dirty = true;
		}
	}
	fn frame(&mut self, _: &Connection, _: &Q, wl: &WlSurface, _: u32) {
		if let Some(s) = self.screens.iter_mut().find(|s| s.layer.wl_surface() == wl) {
			s.pending = None;
		}
	}
	fn transform_changed(&mut self, _: &Connection, _: &Q, _: &WlSurface, _: Transform) {}
	fn surface_enter(&mut self, _: &Connection, _: &Q, _: &WlSurface, _: &WlOutput) {}
	fn surface_leave(&mut self, _: &Connection, _: &Q, _: &WlSurface, _: &WlOutput) {}
}
delegate_compositor!(App);
delegate_layer!(App);
delegate_output!(App);
delegate_registry!(App);
impl ProvidesRegistryState for App {
	fn registry(&mut self) -> &mut RegistryState {
		&mut self.registry
	}
	registry_handlers!(OutputState);
}

fn wait(conn: &Connection, wake: &OwnedFd, timeout: i32) -> Result<()> {
	let Some(guard) = conn.prepare_read() else {
		return Ok(());
	};
	let readable = |fd| libc::pollfd {
		fd,
		events: libc::POLLIN,
		revents: 0,
	};
	let mut fds = [
		readable(guard.connection_fd().as_raw_fd()),
		readable(wake.as_raw_fd()),
	];
	// poll borrows both descriptors; dropping the guard cancels a pending read.
	let ready = unsafe { libc::poll(fds.as_mut_ptr(), 2, timeout) };
	if ready < 0 {
		let e = io::Error::last_os_error();
		if e.kind() != io::ErrorKind::Interrupted {
			return Err(e.into());
		}
		return Ok(());
	}
	if fds[1].revents != 0 {
		let mut n = 0u64;
		unsafe {
			libc::read(wake.as_raw_fd(), ptr::from_mut(&mut n).cast(), 8);
		}
	}
	if fds[0].revents != 0 {
		guard.read()?;
	}
	Ok(())
}

fn main() -> Result<()> {
	let file = env::args_os()
		.nth(1)
		.ok_or("expected an absolute video path")?;
	if file == "--check" {
		println!(
			"libmpv API {}, Wayland EGL/OpenGL, hwdec=auto",
			player::version()
		);
		return Ok(());
	}
	if !Path::new(&file).is_absolute() {
		return Err("expected an absolute video path".into());
	}
	let path = CString::new(file.as_bytes())?;
	let conn = Connection::connect_to_env()?;
	let (globals, mut events) = registry_queue_init::<App>(&conn)?;
	let q = events.handle();
	let compositor = CompositorState::bind(&globals, &q)?;
	let opaque = Region::new(&compositor)?;
	opaque.add(0, 0, i32::MAX, i32::MAX);
	let mut app = App {
		screens: Vec::new(),
		opaque,
		region: Region::new(&compositor)?,
		compositor,
		shell: LayerShell::bind(&globals, &q)?,
		registry: RegistryState::new(&globals),
		outputs: OutputState::new(&globals, &q),
		next: 0,
	};
	// eventfd is owned only here, then shared with all players via Display.
	let fd = unsafe { libc::eventfd(0, libc::EFD_CLOEXEC | libc::EFD_NONBLOCK) };
	if fd < 0 {
		return Err(io::Error::last_os_error().into());
	}
	let gpu = Display::new(conn.clone(), unsafe { OwnedFd::from_raw_fd(fd) })?;
	loop {
		events.dispatch_pending(&mut app)?;
		let mut timeout = -1;
		for screen in &mut app.screens {
			screen.tick(&gpu, &q, &path)?;
			if let Some(sent) = screen.pending {
				let left = Duration::from_secs(2).saturating_sub(sent.elapsed());
				if !left.is_zero() {
					let ms = left.as_millis() as i32 + 1;
					timeout = if timeout < 0 { ms } else { timeout.min(ms) };
				}
			}
		}
		conn.flush()?;
		wait(&conn, &gpu.wake, timeout)?;
	}
}
