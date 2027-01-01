//! A lock belongs to the compositor. Its private authentication client can be replaced
//! without ever making the desktop visible between attempts.
#[cfg(feature = "standalone")]
use super::Result;
use super::{ClientState, Desktop, Screen};
#[cfg(feature = "standalone")]
use smithay::reexports::wayland_server::backend::DisconnectReason;
use smithay::{
	backend::{input::KeyState, renderer::utils::with_renderer_surface_state},
	delegate_session_lock,
	reexports::wayland_server::{
		DisplayHandle, Resource,
		backend::ClientId,
		protocol::{wl_output::WlOutput, wl_surface::WlSurface},
	},
	utils::SERIAL_COUNTER,
	wayland::session_lock::{
		LockSurface, SessionLockHandler, SessionLockManagerState, SessionLocker,
	},
};
use std::process::Child;
#[cfg(feature = "standalone")]
pub(crate) mod suspend;
#[cfg(feature = "standalone")]
use std::{
	os::{
		fd::OwnedFd,
		unix::net::{UnixDatagram, UnixStream},
	},
	process::{Command, Stdio},
	sync::Arc,
	time::{Duration, Instant},
};

pub(super) fn manager(display: &DisplayHandle) -> SessionLockManagerState {
	SessionLockManagerState::new::<Desktop, _>(display, |client| {
		client.get_data::<ClientState>().is_some_and(|s| s.locker)
	})
}

#[derive(Default)]
pub(super) struct Guard {
	#[cfg(feature = "standalone")]
	suspend: Option<suspend::Attempt>,
	#[cfg(feature = "standalone")]
	cycle: Option<suspend::Cycle>,
	#[cfg(feature = "standalone")]
	id: Arc<()>,
	#[cfg(feature = "standalone")]
	button: suspend::Button,
	locker: Option<Locker>,
	attempts: u8,
	desktop_group: u32,
}

struct Locker {
	#[cfg(feature = "standalone")]
	status: UnixDatagram,
	#[cfg(feature = "standalone")]
	authenticated: Option<smithay::utils::Serial>,
	#[cfg(feature = "standalone")]
	busy: bool,
	#[cfg(feature = "standalone")]
	ready: bool,
	client: ClientId,
	child: Child,
	#[cfg(feature = "standalone")]
	started: Instant,
	confirmation: Option<SessionLocker>,
	confirmed: bool,
}

impl Screen {
	pub fn configure_lock(&self) {
		if let Some(surface) = &self.lock_surface {
			let size = self.rect.size;
			surface.with_pending_state(|s| s.size = Some((size.w as u32, size.h as u32).into()));
			surface.send_configure();
		}
	}

	pub fn lock_root(&self) -> Option<&WlSurface> {
		let surface = self.lock_surface.as_ref()?;
		let root = surface.wl_surface();
		(surface.alive()
			&& with_renderer_surface_state(root, |s| s.buffer().is_some()).unwrap_or(false))
		.then_some(root)
	}
}

impl Desktop {
	// This is the immediate input and rendering policy. Only confirm_lock can
	// acknowledge presentation to the locker.
	pub fn locked(&self) -> bool {
		self.guard.is_some()
	}

	pub fn request_lock(&mut self) {
		if self.focused && self.focus_mode == Some("smithay-focus") {
			self.enter_guard();
		}
	}

	// An inactive VT can also receive a system sleep notification.
	fn enter_guard(&mut self) {
		if let Some(guard) = &mut self.guard {
			if guard.locker.is_none() {
				guard.attempts = 0;
			}
			return;
		}
		let keyboard = self.seat.get_keyboard().unwrap();
		self.guard = Some(Guard {
			desktop_group: keyboard.modifier_state().serialized.layout_effective,
			..Guard::default()
		});
		self.launch_focus = false;
		self.super_tap = None;
		self.cancel_switch();
		self.cancel_capture();
		#[cfg(feature = "standalone")]
		{
			self.stop_cast();
			self.hide_volume();
			self.cancel_authorization();
		}
		self.drag = None;
		self.cancel_focus();
		keyboard.unset_grab(self);
		let pointer = self.seat.get_pointer().unwrap();
		pointer.unset_grab(
			self,
			SERIAL_COUNTER.next_serial(),
			self.clock.now().as_millis(),
		);
		self.layout();
		keyboard.with_xkb_state(self, |mut state| {
			state.set_layout(smithay::input::keyboard::Layout(0))
		});
		// Clear implicit button grabs with no application under the pointer.
		for button in std::mem::take(&mut self.pressed_buttons) {
			self.button(
				button,
				smithay::backend::input::ButtonState::Released,
				self.clock.now().as_millis(),
			);
		}
	}

	// The lock client commits the video and the clock on separate child surfaces.
	// An animation frame should only schedule its own output.
	pub fn commit_lock(&mut self, surface: &WlSurface) -> bool {
		let parent = smithay::wayland::compositor::get_parent(surface);
		let root = parent.as_ref().unwrap_or(surface);
		let Some(screen) = self.screens.iter_mut().find(|s| {
			s.lock_surface
				.as_ref()
				.is_some_and(|l| l.wl_surface() == root)
		}) else {
			return false;
		};
		screen.frame_dirty = true;
		if parent.is_none() && self.seat.get_keyboard().unwrap().current_focus().is_none() {
			self.layout();
		}
		true
	}

	pub fn lock_keyboard_focus(&self) -> Option<WlSurface> {
		#[cfg(feature = "standalone")]
		if self.suspending() {
			return None;
		}
		let locker = self.guard.as_ref()?.locker.as_ref()?;
		if !locker.confirmed {
			return None;
		}
		self.screens.iter().find_map(Screen::lock_root).cloned()
	}

	#[cfg(feature = "standalone")]
	pub fn maintain_lock(&mut self) {
		self.check_locker(|| {
			let mut command = Command::new("/usr/bin/env");
			command
				.arg("--default-signal=INT,TERM,CHLD")
				.env("AMELIE_REQUIRE_GPU", "1")
				.arg(std::env::current_exe()?.with_file_name("amelie-lock"));
			Ok(command)
		});
	}

	#[cfg(feature = "standalone")]
	fn check_locker(&mut self, command: impl FnOnce() -> Result<Command>) {
		let Some(guard) = &mut self.guard else { return };
		if let Some(locker) = &mut guard.locker {
			let handle = self.clients.backend_handle();
			let connected = handle.get_client_data(locker.client.clone()).is_ok();
			let starting =
				!locker.confirmed || self.screens.iter().all(|s| s.lock_root().is_none());
			if !starting || self.screens.is_empty() || !self.focused {
				locker.started = Instant::now();
			}
			let timed_out = starting
				&& !self.screens.is_empty()
				&& locker.started.elapsed() > Duration::from_secs(10);
			if connected && !timed_out && matches!(locker.child.try_wait(), Ok(None)) {
				return;
			}
			if connected {
				handle.kill_client(locker.client.clone(), DisconnectReason::ConnectionClosed);
			}
			guard.button = Default::default();
			let mut failed = guard.locker.take().unwrap();
			let _ = failed.child.kill();
			std::thread::spawn(move || {
				let _ = failed.child.wait();
			});
			for screen in &mut self.screens {
				screen.lock_surface = None;
			}
			self.abort_pending_suspend();
			self.layout();
			eprintln!("Zámok neodpovedá. Skúste Super+L.");
		}
		let guard = self.guard.as_mut().unwrap();
		if guard.attempts >= 2 || self.screens.is_empty() {
			return;
		}
		guard.attempts += 1;
		match command().and_then(|mut cmd| Locker::start(&mut self.clients, &mut cmd)) {
			Ok(locker) => guard.locker = Some(locker),
			Err(error) => {
				self.abort_pending_suspend();
				eprintln!("Zámok sa nepodarilo spustiť: {error}. Skúste Super+L.");
			}
		}
	}

	#[cfg(feature = "standalone")]
	pub fn lock_client(&self) -> Option<&ClientId> {
		Some(&self.guard.as_ref()?.locker.as_ref()?.client)
	}

	// Only completed page flips count. A queued application frame, a new connector
	// or a flip from a previous locker must never complete this handshake.
	#[cfg(feature = "standalone")]
	pub fn confirm_lock<'a>(
		&mut self,
		mut frames: impl ExactSizeIterator<Item = Option<&'a ClientId>>,
	) {
		let Some(locker) = self.guard.as_mut().and_then(|g| g.locker.as_mut()) else {
			return;
		};
		if self.focused
			&& !self.screens.is_empty()
			&& locker.confirmation.is_some()
			&& frames.len() == self.screens.len()
			&& frames.all(|id| id == Some(&locker.client))
		{
			locker.confirmation.take().unwrap().lock();
			locker.confirmed = true;
			self.layout();
		}
	}
}

#[cfg(feature = "standalone")]
impl Locker {
	fn start(display: &mut DisplayHandle, command: &mut Command) -> Result<Self> {
		let (server, socket) = UnixStream::pair()?;
		let (status, writer) = UnixDatagram::pair()?;
		status.set_nonblocking(true)?;
		let client = display.insert_client(
			server,
			Arc::new(ClientState {
				locker: true,
				..Default::default()
			}),
		)?;
		let child = command
			.arg("--session")
			.env_remove("WAYLAND_DISPLAY")
			.env_remove("WAYLAND_DEBUG")
			.env("WAYLAND_SOCKET", "0")
			.stdin(OwnedFd::from(socket))
			.stdout(Stdio::from(OwnedFd::from(writer)))
			.spawn()?;
		Ok(Self {
			status,
			authenticated: None,
			ready: false,
			busy: false,
			child,
			client: client.id(),
			started: Instant::now(),
			confirmation: None,
			confirmed: false,
		})
	}
}

impl SessionLockHandler for Desktop {
	fn lock_state(&mut self) -> &mut SessionLockManagerState {
		&mut self.lock_manager
	}

	fn lock(&mut self, confirmation: SessionLocker) {
		if let Some(locker) = self.guard.as_mut().and_then(|g| g.locker.as_mut())
			&& !locker.confirmed
			&& locker.confirmation.is_none()
			&& confirmation
				.ext_session_lock()
				.client()
				.is_some_and(|c| c.id() == locker.client)
		{
			locker.confirmation = Some(confirmation);
			self.redraw = true;
		}
	}

	fn new_surface(&mut self, surface: LockSurface, output: WlOutput) {
		if let Some(locker) = self.guard.as_ref().and_then(|g| g.locker.as_ref())
			&& surface
				.wl_surface()
				.client()
				.is_some_and(|c| c.id() == locker.client)
			&& let Some(screen) = self.screens.iter_mut().find(|s| s.output.owns(&output))
		{
			screen.lock_surface = Some(surface);
			screen.configure_lock();
		}
	}

	fn unlock(&mut self) {
		#[cfg(feature = "standalone")]
		if self.suspending() || !self.fresh_authentication() {
			return;
		}
		if !self
			.guard
			.as_ref()
			.and_then(|g| g.locker.as_ref())
			.is_some_and(|l| l.confirmed)
		{
			return;
		}
		// Never include keys still held during authentication in wl_keyboard.enter
		// for the restored application, or forward their matching releases to it.
		let keyboard = self.seat.get_keyboard().unwrap();
		for code in keyboard.pressed_keys() {
			self.key(code, KeyState::Released, self.clock.now().as_millis());
			self.consumed.push(code);
		}
		let guard = self.guard.take().unwrap();
		#[cfg(feature = "standalone")]
		self.cancel_authorization();
		keyboard.with_xkb_state(self, |mut state| {
			state.set_layout(smithay::input::keyboard::Layout(guard.desktop_group))
		});
		self.publish_layout();
		let mut locker = guard.locker.unwrap();
		std::thread::spawn(move || {
			let _ = locker.child.wait();
		});
		for screen in &mut self.screens {
			screen.lock_surface = None;
		}
		self.layout();
	}
}
delegate_session_lock!(Desktop);

#[cfg(all(test, feature = "standalone"))]
mod tests;
