use super::{
	Desktop, Result, Server, State,
	lock::suspend::{Protection, watch_sleep},
	render, send_frames,
};
use calloop::{
	signals::{Signal, Signals},
	timer::{TimeoutAction, Timer},
};
use smithay::{
	backend::{
		allocator::{
			Fourcc,
			dmabuf::Dmabuf,
			gbm::{GbmAllocator, GbmBufferFlags, GbmDevice},
		},
		drm::{DrmDevice, DrmDeviceFd, DrmDeviceNotifier, DrmEvent, GbmBufferedSurface},
		egl::{EGLContext, EGLDisplay},
		input::{InputEvent, KeyState, KeyboardKeyEvent},
		libinput::{LibinputInputBackend, LibinputSessionInterface},
		renderer::{Bind, gles::GlesRenderer},
		session::{Event, Session, libseat::LibSeatSession},
		udev::{UdevBackend, UdevEvent, primary_gpu},
	},
	input::keyboard::Keycode,
	output::{Mode, Output, PhysicalProperties, Subpixel},
	reexports::{
		drm::control::{self, Device, ModeTypeFlags, connector, crtc},
		input::{DeviceCapability, Led, Libinput},
		rustix::fs::OFlags,
	},
	utils::Transform,
};
use std::{
	env,
	ffi::OsString,
	process::{Child, Command},
	time::Duration,
};

mod activation;
mod buffers;
mod controls;
pub(super) use buffers::Buffers;
use buffers::SharedRenderer;
mod monitors;
mod touchpad;
use monitors::Monitor;

pub(super) type KeyboardLeds = std::collections::HashMap<String, Box<dyn FnMut(Led)>>;

impl Desktop {
	pub(super) fn add_keyboard_leds(&mut self, name: &str, mut update: impl FnMut(Led) + 'static) {
		update(self.seat.get_keyboard().unwrap().led_state().into());
		self.keyboard_leds.insert(name.to_owned(), Box::new(update));
	}
}

fn create_renderer(
	gbm: GbmDevice<impl std::os::fd::AsFd + Send + 'static>,
) -> Result<GlesRenderer> {
	// SAFETY: Smithay exclusively owns EGL for this GBM device. The new context
	// stays on the event loop thread for its entire lifetime.
	let display = unsafe { EGLDisplay::new(gbm)? };
	let context = EGLContext::new(&display)?;
	Ok(unsafe { GlesRenderer::new(context)? })
}

#[derive(PartialEq)]
enum Frame {
	Locked(Protection),
	Background,
	Client,
}

struct Scanout {
	monitor: Monitor,
	output: Output,
	surface: GbmBufferedSurface<GbmAllocator<DrmDeviceFd>, Frame>,
	pending: bool,
	lock_presented: Option<Protection>,
	dirty: bool,
}

impl Scanout {
	fn draw(
		&mut self,
		desktop: &Desktop,
		screen: &super::Screen,
		renderer: &mut GlesRenderer,
		theme: &mut super::cursor::Theme,
	) -> Result<()> {
		if self.pending || !self.dirty {
			return Ok(());
		}
		let (mut buffer, _) = self.surface.next_buffer()?;
		let mut target = renderer.bind(&mut buffer)?;
		let sync = render(
			desktop,
			renderer,
			&mut target,
			screen.rect,
			Transform::Normal,
			Some(theme),
		)?;
		drop(target);
		let frame = if let Some(protection) = desktop.protection() {
			Frame::Locked(protection)
		} else if desktop.front_to_back().any(|w| w.output == Some(screen.id))
			|| desktop
				.visible_layers
				.iter()
				.any(|(output, ..)| *output == screen.id)
		{
			Frame::Client
		} else {
			Frame::Background
		};
		self.surface.queue_buffer(Some(sync), None, frame)?;
		self.pending = true;
		self.dirty = false;
		send_frames(desktop, screen);
		Ok(())
	}
}

struct Hardware {
	scanouts: Vec<Scanout>,
	allocator: GbmAllocator<DrmDeviceFd>,
	renderer: SharedRenderer,
	theme: super::cursor::Theme,
	drm: DrmDevice,
	input: Libinput,
	controls: Option<controls::Controls>,
	hz: Option<u16>,
	rescan: bool,
	outputs_incomplete: bool,
	presented: Option<Frame>,
	keyboard_used: bool,
	error: Option<Box<dyn std::error::Error>>,
}

impl Hardware {
	fn open(
		fd: DrmDeviceFd,
		hz: Option<u16>,
		session: LibSeatSession,
	) -> Result<(Self, DrmDeviceNotifier)> {
		let seat = session.seat();
		let mut input = Libinput::new_with_udev(LibinputSessionInterface::from(session));
		input
			.udev_assign_seat(&seat)
			.map_err(|_| "Nepodarilo sa pripojiť vstupné zariadenia.")?;
		let gbm = GbmDevice::new(fd.clone())?;
		let renderer = SharedRenderer::new(create_renderer(gbm.clone())?.into());
		let allocator = GbmAllocator::new(gbm, GbmBufferFlags::RENDERING | GbmBufferFlags::SCANOUT);
		let (drm, flips) = DrmDevice::new(fd, true)?;
		let hardware = Self {
			scanouts: Vec::new(),
			allocator,
			renderer,
			theme: Default::default(),
			drm,
			input,
			controls: None,
			hz,
			rescan: false,
			outputs_incomplete: false,
			presented: None,
			keyboard_used: false,
			error: None,
		};
		Ok((hardware, flips))
	}

	fn attach(&mut self, monitor: Monitor, output: Output) -> Result<Scanout> {
		let formats = Bind::<Dmabuf>::supported_formats(&*self.renderer.borrow())
			.ok_or("Chýbajú formáty DMA-BUF.")?;
		let surface =
			self.drm
				.create_surface(monitor.crtc, monitor.mode, &[monitor.connector.handle()])?;
		let surface = GbmBufferedSurface::new(
			surface,
			self.allocator.clone(),
			&[Fourcc::Argb8888, Fourcc::Xrgb8888],
			formats,
		)?;
		Ok(Scanout {
			monitor,
			output,
			surface,
			pending: false,
			lock_presented: None,
			dirty: true,
		})
	}

	fn configure(&mut self, desktop: &mut Desktop, monitors: Vec<Monitor>) {
		let same = |a: &Monitor, b: &Monitor| {
			a.connector.handle() == b.connector.handle() && a.mode == b.mode && a.crtc == b.crtc
		};
		if self.scanouts.len() == monitors.len()
			&& self
				.scanouts
				.iter()
				.zip(&monitors)
				.all(|(s, m)| same(&s.monitor, m))
		{
			return;
		}
		// Release obsolete planes first. Retain the Wayland identity of any
		// connector that only changes controller or mode.
		let outputs: Vec<_> = monitors
			.iter()
			.map(|m| {
				self.scanouts
					.iter()
					.find(|s| s.monitor.connector.handle() == m.connector.handle())
					.map(|s| s.output.clone())
					.unwrap_or_else(|| m.output())
			})
			.collect();
		let expected = monitors.len();
		let mut old = std::mem::take(&mut self.scanouts);
		old.retain(|s| monitors.iter().any(|m| same(&s.monitor, m)));
		for (monitor, output) in monitors.into_iter().zip(outputs) {
			if let Some(index) = old.iter().position(|s| same(&s.monitor, &monitor)) {
				self.scanouts.push(old.remove(index));
			} else {
				let name = output.name();
				match self.attach(monitor, output) {
					Ok(scanout) => self.scanouts.push(scanout),
					Err(error) => eprintln!("Výstup {name} sa nepodarilo spustiť: {error}"),
				}
			}
		}
		// Do not confirm a lock against a subset after an attach failure.
		self.outputs_incomplete = self.scanouts.len() != expected;
		self.publish_outputs(desktop);
	}

	fn publish_outputs(&self, desktop: &mut Desktop) {
		desktop.set_outputs(
			self.scanouts
				.iter()
				.map(|s| {
					let mode = Mode::from(s.monitor.mode);
					println!(
						"{} {}×{} {} mHz",
						s.output.name(),
						mode.size.w,
						mode.size.h,
						mode.refresh
					);
					(s.output.clone(), mode)
				})
				.collect(),
		);
	}

	fn page_flip(&mut self, event: DrmEvent) -> Result<()> {
		match event {
			DrmEvent::Error(error) => return Err(error.into()),
			DrmEvent::VBlank(crtc) => {
				if let Some(s) = self
					.scanouts
					.iter_mut()
					.find(|s| s.monitor.crtc == crtc && s.pending)
					&& let Some(frame) = s.surface.frame_submitted()?
				{
					s.pending = false;
					s.lock_presented = match &frame {
						Frame::Locked(protection) => Some(protection.clone()),
						_ => None,
					};
					if self.presented != Some(Frame::Client) {
						self.presented = Some(frame);
					}
				}
			}
		}
		Ok(())
	}

	fn draw(&mut self, desktop: &mut Desktop) -> Result<()> {
		if !self.drm.is_active() {
			// An inactive VT has no scanouts of its own. Its guard will
			// already be in force when the seat returns.
			desktop.release_delay();
			return Ok(());
		}
		if self.rescan {
			self.rescan = false;
			self.outputs_incomplete = false;
			match Monitor::detect(self.drm.device_fd(), self.hz, true, &self.scanouts) {
				Ok(monitors) => self.configure(desktop, monitors),
				Err(error) => {
					self.outputs_incomplete = true;
					eprintln!("Zisťovanie monitorov zlyhalo: {error}");
				}
			}
		}
		if desktop.locked() {
			let presented = !self.outputs_incomplete
				&& desktop
					.check_protection(self.scanouts.iter().map(|s| s.lock_presented.as_ref()));
			desktop.check_suspend(presented);
		}
		// A connector can disappear between the probe and queue_buffer. Keep
		// presenting on the other outputs while udev catches up.
		desktop.prepare_capture(&mut self.renderer.borrow_mut());
		if self.outputs_incomplete {
			desktop.stop_cast();
		} else {
			desktop.prepare_cast(&mut self.renderer.borrow_mut());
		}
		let redraw = std::mem::take(&mut desktop.redraw);
		for (scanout, screen) in self.scanouts.iter_mut().zip(&mut desktop.screens) {
			scanout.dirty |= redraw | std::mem::take(&mut screen.frame_dirty);
		}
		let mut screens = desktop.screens.iter();
		self.scanouts.retain_mut(|scanout| {
			let screen = screens.next().expect("published scanout");
			if let Err(error) = scanout.draw(
				desktop,
				screen,
				&mut self.renderer.borrow_mut(),
				&mut self.theme,
			) {
				eprintln!("Výstup {} zlyhal: {error}", scanout.output.name());
				if desktop.locked() {
					// Keep the failed output in the barrier until a probe confirms removal.
					scanout.lock_presented = None;
					self.outputs_incomplete = true;
					return true;
				}
				return false;
			}
			true
		});
		if self.scanouts.len() != desktop.screens.len() {
			self.outputs_incomplete = true;
			self.publish_outputs(desktop);
			// A connected but unusable last display would leave the user blind.
			if self.scanouts.is_empty()
				&& !Monitor::detect(self.drm.device_fd(), self.hz, true, &[])?.is_empty()
			{
				return Err("Zlyhalo zobrazenie na všetkých monitoroch.".into());
			}
		}
		Ok(())
	}

	fn session_event(&mut self, desktop: &mut Desktop, event: Event) -> Result<()> {
		match event {
			Event::PauseSession => {
				desktop.abort_pending_suspend();
				if let Some(controls) = &mut self.controls {
					controls.reset();
				}
				// Removal events can arrive while the session is inactive.
				desktop.keyboard_leds.clear();
				self.input.suspend();
				desktop.host_focus(false);
				self.drm.pause();
			}
			Event::ActivateSession => {
				self.drm.activate(true)?;
				// A page flip can be lost when another VT takes over the display.
				for s in &mut self.scanouts {
					s.lock_presented = None;
					if s.pending {
						s.surface.frame_submitted()?;
						s.pending = false;
					}
				}
				self.rescan = true;
				self.input
					.resume()
					.map_err(|_| "Nepodarilo sa obnoviť vstupné zariadenia.")?;
				desktop.host_focus(true);
				desktop.redraw = true;
			}
		}
		Ok(())
	}

	fn input_event(&mut self, desktop: &mut Desktop, mut event: InputEvent<LibinputInputBackend>) {
		if !self.drm.is_active() {
			return;
		}
		// Libinput rediscoveries after resume and reconnect also arrive here.
		match &mut event {
			InputEvent::DeviceAdded { device } => {
				touchpad::configure(device);
				if device.has_capability(DeviceCapability::Keyboard) {
					let mut keyboard = device.clone();
					desktop
						.add_keyboard_leds(device.sysname(), move |leds| keyboard.led_update(leds));
				}
			}
			InputEvent::DeviceRemoved { device } => {
				desktop.keyboard_leds.remove(device.sysname());
				if let Some(controls) = &mut self.controls {
					controls.reset();
				}
			}
			InputEvent::Keyboard { event } => {
				self.keyboard_used = true;
				if !desktop.locked()
					&& let Some(controls) = &mut self.controls
					&& controls.input(event.key_code(), event.state())
				{
					desktop.super_tap = None;
					return;
				}
				let mods = desktop.seat.get_keyboard().unwrap().modifier_state();
				// Emergency exit even during a grab or when no client has focus.
				if !desktop.locked()
					&& mods.ctrl
					&& mods.alt
					&& event.key_code() == Keycode::new(22)
					&& event.state() == KeyState::Pressed
				{
					desktop.quit = true;
					return;
				}
			}
			InputEvent::PointerMotion { .. } | InputEvent::PointerMotionAbsolute { .. } => {
				desktop.redraw = true
			}
			_ => {}
		}
		desktop.input(event);
	}
}

struct Terminal(Child);

impl Terminal {
	fn start(name: &str) -> Result<Self> {
		// Undo the signal mask inherited from calloop before starting a shell.
		Ok(Self(
			Command::new("/usr/bin/env")
				.args([
					"--default-signal=INT,TERM,CHLD",
					"/usr/bin/foot",
					"-c",
					"/dev/null",
					"--title=Amélie – do minúty stlačte kláves. Príkaz exit ukončí reláciu.",
				])
				.env("WAYLAND_DISPLAY", name)
				.env_remove("WAYLAND_SOCKET")
				.spawn()?,
		))
	}
}

impl Drop for Terminal {
	fn drop(&mut self) {
		let _ = self.0.kill();
		let _ = self.0.wait();
	}
}

impl<B: 'static> Server<B> {
	// Only --desktop starts the native panel with a suspend channel.
	// A replacement panel inherits the same capability through launch_panel.
	fn start_desktop_panel(&mut self, resume: fn(&mut B)) -> Result<()> {
		let (tx, rx) = calloop::channel::channel();
		self.events
			.handle()
			.insert_source(rx, move |event, _, state| {
				if let calloop::channel::Event::Msg(event) = event
					&& state.desktop.suspend_event(event)
				{
					resume(&mut state.backend);
				}
			})?;
		super::lock::suspend::prepare_buttons(tx.clone());
		self.state.desktop.suspend_events = Some(tx);
		self.launch_panel()
	}
}

pub fn run(args: &[OsString], smithay_shell: bool) -> Result<()> {
	let hz = match args {
		[] => None,
		[flag, hz] if flag == "--refresh" => Some(
			hz.to_str()
				.and_then(|s| s.parse::<u16>().ok())
				.filter(|&value| value > 0)
				.ok_or("Neplatná frekvencia v Hz.")?,
		),
		_ => return Err("Použitie: amelie-compositor --standalone [--refresh Hz]".into()),
	};
	if ["WAYLAND_DISPLAY", "WAYLAND_SOCKET", "DISPLAY"]
		.iter()
		.any(|key| env::var_os(key).is_some_and(|s| !s.is_empty()))
	{
		return Err("Samostatnú reláciu spustite z GDM alebo z voľnej virtuálnej konzoly.".into());
	}
	let signals = Signals::new(&[Signal::SIGINT, Signal::SIGTERM, Signal::SIGCHLD])?;
	let (mut session, notifier) = LibSeatSession::new()?;
	if !session.is_active() {
		return Err("Relácia nemá aktívny prístup k zariadeniam.".into());
	}
	let seat = session.seat();
	let path = primary_gpu(&seat)?.ok_or("Nenašla sa grafická karta.")?;
	let fd = session.open(
		&path,
		OFlags::RDWR | OFlags::CLOEXEC | OFlags::NONBLOCK | OFlags::NOCTTY,
	)?;
	let fd = DrmDeviceFd::new(fd.into());
	let udev = UdevBackend::new(&seat)?;
	let monitors = Monitor::detect(&fd, hz, true, &[])?;
	if monitors.is_empty() {
		return Err("Nenašiel sa pripojený monitor.".into());
	}
	if let Some(hz) = hz
		&& !monitors
			.iter()
			.any(|m| Mode::from(m.mode).refresh.abs_diff(i32::from(hz) * 1000) <= 500)
	{
		return Err(format!("Žiadny monitor nepodporuje {hz} Hz.").into());
	}
	let (hardware, flips) = Hardware::open(fd, hz, session)?;
	let devices = LibinputInputBackend::new(hardware.input.clone());
	let mut server = Server::new(hardware, signals)?;
	let State { desktop, backend } = &mut server.state;
	if let Err(error) = desktop.enable_dmabuf(backend.renderer.clone(), backend.drm.device_id()) {
		eprintln!("DMA-BUF nie je dostupné: {error}");
	}
	if smithay_shell {
		desktop.focus_mode = Some("smithay-focus");
		match controls::Controls::start(&server.name) {
			Ok(controls) => backend.controls = Some(controls),
			Err(error) => eprintln!("Ovládanie jasu a zvuku sa nepodarilo spustiť: {error}"),
		}
	}
	backend.configure(desktop, monitors);
	let first = desktop
		.screens
		.first()
		.ok_or("Nepodarilo sa spustiť žiadny výstup.")?;
	desktop.pointer_motion(
		(first.rect.size.w as f64 / 2., first.rect.size.h as f64 / 2.).into(),
		0,
	);
	let handle = server.events.handle();
	handle.insert_source(udev, |event, _, state| {
		let backend = &mut state.backend;
		match event {
			UdevEvent::Changed { device_id } if device_id == backend.drm.device_id() => {
				backend.rescan = true
			}
			UdevEvent::Removed { device_id } if device_id == backend.drm.device_id() => {
				backend.error = Some("Grafická karta bola odpojená.".into())
			}
			_ => {}
		}
	})?;
	handle.insert_source(devices, |event, _, state| {
		state.backend.input_event(&mut state.desktop, event)
	})?;
	handle.insert_source(notifier, |event, _, state| {
		if let Err(error) = state.backend.session_event(&mut state.desktop, event) {
			state.backend.error = Some(error);
		}
	})?;
	handle.insert_source(flips, |event, _, state| {
		if let Err(error) = state.backend.page_flip(event) {
			state.backend.error = Some(error);
		}
	})?;
	handle.insert_source(
		Timer::from_duration(Duration::from_secs(15)),
		|_, _, state| {
			if !state.desktop.locked() && state.backend.presented != Some(Frame::Client) {
				state.backend.error = Some("Monitor alebo klient neodpovedá.".into());
			}
			TimeoutAction::Drop
		},
	)?;

	// Only the installed desktop owns the user activation environment.
	let _activation = smithay_shell.then(|| activation::Display::publish(&server.name));
	let mut wallpaper = None;
	if smithay_shell {
		match super::notifications::Notifications::start(&handle) {
			Ok(service) => server.state.desktop.notifications = Some(service),
			Err(_) => eprintln!("Upozornenia nie sú dostupné."),
		}
		match super::authorization::start(&handle) {
			Ok(agent) => server.state.desktop.agent = Some(agent),
			Err(_) => eprintln!("Systémové overenie nie je dostupné."),
		}
		if let Err(error) = super::cast::start(&handle) {
			eprintln!("Zdieľanie obrazovky nie je dostupné: {error}");
		}
		server.start_desktop_panel(|hardware| {
			hardware.rescan = true;
			for output in &mut hardware.scanouts {
				output.lock_presented = None;
				output.dirty = true;
			}
		})?;
		if let Some(events) = server.state.desktop.suspend_events.clone()
			&& watch_sleep(events).is_err()
		{
			eprintln!("Sledovanie uspania cez logind sa nepodarilo spustiť.");
		}
		let helper = env::current_exe()?.with_file_name("wallpaper");
		let mut command = server
			.state
			.desktop
			.wallpaper_command(server.name.as_ref(), &helper)?;
		command.env("AMELIE_REQUIRE_GPU", "1");
		match command.spawn() {
			Ok(child) => wallpaper = Some(child),
			Err(error) => eprintln!("Tapetu sa nepodarilo spustiť: {error}"),
		}
		// A panel crash must not end the desktop or start an unbounded restart loop.
		handle.insert_source(
			Timer::from_duration(Duration::from_secs(3)),
			|_, _, state| {
				if state.desktop.locked() && state.backend.outputs_incomplete {
					state.backend.rescan = true;
				}
				if state.desktop.panel_pid.is_none() {
					state.desktop.restart_panel = true;
				}
				TimeoutAction::ToDuration(Duration::from_secs(3))
			},
		)?;
	} else {
		// Return to the greeter if a seat with no working keyboard would trap the user.
		handle.insert_source(
			Timer::from_duration(Duration::from_secs(60)),
			|_, _, state| {
				if !state.backend.keyboard_used {
					state.backend.error =
						Some("Do minúty neprišiel žiadny vstup z klávesnice.".into());
				}
				TimeoutAction::Drop
			},
		)?;
	}
	let result = run_session(server, smithay_shell);
	if let Some(mut child) = wallpaper {
		// wait drops the private stdin pipe, waking the supervisor on logout.
		let _ = child.wait();
	}
	result
}

fn run_session(mut server: Server<Hardware>, smithay_shell: bool) -> Result<()> {
	let mut terminal: Option<Terminal> = None;
	loop {
		let State { desktop, backend } = &mut server.state;
		if let Some(error) = backend.error.take() {
			return Err(error);
		}
		if desktop.quit {
			return Ok(());
		}
		if let Some(child) = &mut terminal {
			if let Some(status) = child.0.try_wait()? {
				if !status.success() {
					return Err(format!("Terminál skončil s chybou: {status}").into());
				}
				return Ok(());
			}
		} else if !smithay_shell && backend.presented.is_some() && backend.drm.is_active() {
			terminal = Some(Terminal::start(&server.name)?);
		}
		desktop.maintain_lock();
		backend.draw(desktop)?;
		let was_locked = desktop.locked();
		server.dispatch()?;
		if !was_locked
			&& server.state.desktop.locked()
			&& let Some(controls) = &mut server.state.backend.controls
		{
			controls.reset();
		}
		if std::mem::take(&mut server.state.desktop.restart_panel)
			&& !server.state.desktop.quit
			&& let Err(error) = server.launch_panel()
		{
			eprintln!("Panel sa nepodarilo obnoviť: {error}");
		}
	}
}

#[cfg(test)]
mod tests;
