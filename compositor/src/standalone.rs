use super::{Desktop, Result, Server, State, render, send_frames};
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
		input::{ButtonState, InputEvent, KeyState, KeyboardKeyEvent, PointerButtonEvent},
		libinput::{LibinputInputBackend, LibinputSessionInterface},
		renderer::{Bind, gles::GlesRenderer},
		session::{Event, Session, libseat::LibSeatSession},
		udev::primary_gpu,
	},
	input::keyboard::Keycode,
	output::{Mode, Output, PhysicalProperties, Subpixel},
	reexports::{
		drm::control::{self, Device, ModeTypeFlags, connector, crtc},
		input::Libinput,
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

fn select_mode(modes: &[(Mode, bool)], hz: Option<u16>) -> Result<usize> {
	if modes.is_empty() {
		return Err("Monitor nemá dostupný režim.".into());
	}
	let preferred = modes
		.iter()
		.position(|(_, preferred)| *preferred)
		.unwrap_or(0);
	let Some(hz) = hz else { return Ok(preferred) };
	let resolution = modes[preferred].0.size;
	let target = i32::from(hz) * 1000;
	// Match e.g. 59.94 Hz to 60 Hz without inventing timings or lowering resolution.
	modes
		.iter()
		.enumerate()
		.filter(|(_, (mode, _))| mode.size == resolution && mode.refresh.abs_diff(target) <= 500)
		.min_by_key(|(_, (mode, _))| mode.refresh.abs_diff(target))
		.map(|(i, _)| i)
		.ok_or_else(|| {
			format!(
				"Monitor pri rozlíšení {}×{} nepodporuje {hz} Hz.",
				resolution.w, resolution.h
			)
			.into()
		})
}

struct Monitor {
	connector: connector::Info,
	crtc: crtc::Handle,
	mode: control::Mode,
}

impl Monitor {
	fn detect(fd: &impl Device, hz: Option<u16>, force_probe: bool) -> Result<Self> {
		let resources = fd.resource_handles()?;
		let mut connected = None;
		for &handle in resources.connectors() {
			let info = fd.get_connector(handle, force_probe)?;
			if info.state() != connector::State::Connected {
				continue;
			}
			if connected.is_some() {
				return Err(
					"Testovacia relácia zatiaľ podporuje iba jeden pripojený monitor.".into(),
				);
			}
			connected = Some(info);
		}
		let connector = connected.ok_or("Nenašiel sa pripojený monitor.")?;
		let modes: Vec<_> = connector
			.modes()
			.iter()
			.map(|mode| {
				(
					Mode::from(*mode),
					mode.mode_type().contains(ModeTypeFlags::PREFERRED),
				)
			})
			.collect();
		let mode = connector.modes()[select_mode(&modes, hz)?];
		for &encoder in connector.encoders() {
			let encoder = fd.get_encoder(encoder)?;
			if let Some(&crtc) = resources.filter_crtcs(encoder.possible_crtcs()).first() {
				return Ok(Self {
					connector,
					crtc,
					mode,
				});
			}
		}
		Err("Pre monitor nie je dostupný radič zobrazenia.".into())
	}

	fn output(&self) -> Output {
		let (w, h) = self.connector.size().unwrap_or_default();
		Output::new(
			self.connector.to_string(),
			PhysicalProperties {
				size: (w as i32, h as i32).into(),
				subpixel: Subpixel::Unknown,
				make: "Amélie".into(),
				model: self.connector.to_string(),
			},
		)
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
	Background,
	Client,
}

struct Hardware {
	surface: GbmBufferedSurface<GbmAllocator<DrmDeviceFd>, Frame>,
	renderer: GlesRenderer,
	drm: DrmDevice,
	input: Libinput,
	pressed: Vec<u32>,
	pending: bool,
	presented: Option<Frame>,
	keyboard_used: bool,
	error: Option<Box<dyn std::error::Error>>,
}

impl Hardware {
	fn open(
		fd: DrmDeviceFd,
		monitor: &Monitor,
		session: LibSeatSession,
	) -> Result<(Self, DrmDeviceNotifier)> {
		let seat = session.seat();
		let mut input = Libinput::new_with_udev(LibinputSessionInterface::from(session));
		input
			.udev_assign_seat(&seat)
			.map_err(|_| "Nepodarilo sa pripojiť vstupné zariadenia.")?;
		let gbm = GbmDevice::new(fd.clone())?;
		let renderer = create_renderer(gbm.clone())?;
		let formats =
			Bind::<Dmabuf>::supported_formats(&renderer).ok_or("Chýbajú formáty DMA-BUF.")?;
		let allocator = GbmAllocator::new(gbm, GbmBufferFlags::RENDERING | GbmBufferFlags::SCANOUT);
		let (mut drm, flips) = DrmDevice::new(fd, true)?;
		let surface =
			drm.create_surface(monitor.crtc, monitor.mode, &[monitor.connector.handle()])?;
		let surface = GbmBufferedSurface::new(
			surface,
			allocator,
			&[Fourcc::Argb8888, Fourcc::Xrgb8888],
			formats,
		)?;
		let hardware = Self {
			surface,
			renderer,
			drm,
			input,
			pressed: Vec::new(),
			pending: false,
			presented: None,
			keyboard_used: false,
			error: None,
		};
		Ok((hardware, flips))
	}

	fn page_flip(&mut self, event: DrmEvent) -> Result<()> {
		match event {
			DrmEvent::Error(error) => return Err(error.into()),
			DrmEvent::VBlank(crtc) if crtc == self.surface.crtc() && self.pending => {
				if let Some(frame) = self.surface.frame_submitted()? {
					self.pending = false;
					self.presented = Some(frame);
				}
			}
			DrmEvent::VBlank(_) => {}
		}
		Ok(())
	}

	fn draw(&mut self, desktop: &mut Desktop) -> Result<()> {
		if !self.drm.is_active() || self.pending || !desktop.redraw {
			return Ok(());
		}
		let (mut buffer, _) = self.surface.next_buffer()?;
		let mut target = self.renderer.bind(&mut buffer)?;
		let cursor = desktop.seat.get_pointer().unwrap().current_location();
		let sync = render(
			desktop,
			&mut self.renderer,
			&mut target,
			desktop.size.to_physical(1),
			Transform::Normal,
			Some(cursor.to_i32_round().to_physical(1)),
		)?;
		drop(target);
		let frame = if desktop.windows.is_empty() {
			Frame::Background
		} else {
			Frame::Client
		};
		self.surface.queue_buffer(Some(sync), None, frame)?;
		self.pending = true;
		desktop.redraw = false;
		send_frames(desktop);
		Ok(())
	}

	fn session_event(&mut self, desktop: &mut Desktop, event: Event) -> Result<()> {
		match event {
			Event::PauseSession => {
				self.input.suspend();
				desktop.host_focus(false);
				for button in self.pressed.drain(..) {
					desktop.button(
						button,
						ButtonState::Released,
						desktop.clock.now().as_millis(),
					);
				}
				self.drm.pause();
			}
			Event::ActivateSession => {
				self.drm.activate(true)?;
				// A page flip can be lost when another VT takes over the display.
				if self.pending {
					self.surface.frame_submitted()?;
					self.pending = false;
				}
				self.input
					.resume()
					.map_err(|_| "Nepodarilo sa obnoviť vstupné zariadenia.")?;
				desktop.host_focus(true);
				desktop.redraw = true;
			}
		}
		Ok(())
	}

	fn input_event(&mut self, desktop: &mut Desktop, event: InputEvent<LibinputInputBackend>) {
		if !self.drm.is_active() {
			return;
		}
		match &event {
			InputEvent::Keyboard { event } => {
				self.keyboard_used = true;
				let mods = desktop.seat.get_keyboard().unwrap().modifier_state();
				// Emergency exit even during a grab or when no client has focus.
				if mods.ctrl
					&& mods.alt
					&& event.key_code() == Keycode::new(22)
					&& event.state() == KeyState::Pressed
				{
					desktop.quit = true;
					return;
				}
			}
			InputEvent::PointerButton { event } => {
				let button = event.button_code();
				if event.state() == ButtonState::Pressed {
					self.pressed.push(button);
				} else {
					self.pressed.retain(|b| *b != button);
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

pub fn run(args: &[OsString]) -> Result<()> {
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
	let monitor = Monitor::detect(&fd, hz, true)?;
	let (hardware, flips) = Hardware::open(fd, &monitor, session)?;
	let devices = LibinputInputBackend::new(hardware.input.clone());
	let mut server = Server::new(hardware, signals)?;
	let output = monitor.output();
	let mode = Mode::from(monitor.mode);
	output.create_global::<Desktop>(&server.clients);
	let desktop = &mut server.state.desktop;
	desktop.set_output_mode(output, mode);
	desktop.pointer_motion((mode.size.w as f64 / 2., mode.size.h as f64 / 2.).into(), 0);
	desktop.redraw = true;
	let handle = server.events.handle();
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
			if state.backend.presented != Some(Frame::Client) {
				state.backend.error = Some("Monitor alebo terminál neodpovedá.".into());
			}
			TimeoutAction::Drop
		},
	)?;

	// Return to the greeter if a seat with no working keyboard would trap the user.
	handle.insert_source(
		Timer::from_duration(Duration::from_secs(60)),
		|_, _, state| {
			if !state.backend.keyboard_used {
				state.backend.error = Some("Do minúty neprišiel žiadny vstup z klávesnice.".into());
			}
			TimeoutAction::Drop
		},
	)?;
	run_session(server)
}

fn run_session(mut server: Server<Hardware>) -> Result<()> {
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
		} else if backend.presented.is_some() && backend.drm.is_active() {
			let mode = desktop.output.current_mode().expect("configured output");
			println!(
				"{} {}×{} {} mHz",
				desktop.output.name(),
				mode.size.w,
				mode.size.h,
				mode.refresh
			);
			terminal = Some(Terminal::start(&server.name)?);
		}
		backend.draw(desktop)?;
		server.dispatch()?;
	}
}

#[cfg(test)]
mod tests;
