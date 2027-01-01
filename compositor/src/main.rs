mod actions;
#[cfg(feature = "standalone")]
mod authorization;
#[cfg(feature = "standalone")]
mod cast;
mod cursor;
mod dialogs;
mod focus;
mod geometry;
mod input;
mod layers;
mod lock;
#[cfg(feature = "standalone")]
mod notifications;
mod outputs;
mod popups;
mod screenshot;
mod shell;
#[cfg(feature = "standalone")]
mod standalone;
mod switcher;
#[cfg(test)]
mod tests;
#[cfg(feature = "standalone")]
mod volume;
#[cfg(any(feature = "standalone", test))]
mod wallpaper;

use std::{env, error::Error, os::fd::AsFd, process, sync::Arc};

use amelie_actions::{Dispatcher, OutputId, SessionIds, WindowId};
use calloop::{
	EventLoop, Interest, Mode, PostAction,
	generic::Generic,
	signals::{Signal, Signals},
};
use outputs::Screen;
use smithay::{
	backend::{
		input::{InputEvent, KeyState, KeyboardKeyEvent},
		renderer::{
			Color32F, Frame, Renderer,
			element::{
				Kind,
				surface::{WaylandSurfaceRenderElement, render_elements_from_surface_tree},
				utils::CropRenderElement,
			},
			gles::{GlesRenderer, GlesTarget},
			sync::SyncPoint,
			utils::{draw_render_elements, on_commit_buffer_handler},
		},
		winit::{self, WinitEvent, WinitGraphicsBackend},
	},
	delegate_compositor,
	desktop::utils::send_frames_surface_tree,
	input::{Seat, SeatState, keyboard::Keycode, pointer::CursorImageStatus},
	reexports::{
		wayland_server::{
			Client, Display, DisplayHandle,
			backend::{ClientData, ClientId},
			protocol::wl_surface::WlSurface,
		},
		winit::{dpi::LogicalSize, window::Window},
	},
	utils::{Clock, Logical, Monotonic, Rectangle, Size, Transform},
	wayland::{
		compositor::{CompositorClientState, CompositorHandler, CompositorState},
		output::OutputManagerState,
		selection::data_device::DataDeviceState,
		shell::wlr_layer::{Layer, WlrLayerShellState},
		shell::xdg::{ToplevelSurface, XdgShellState},
		shm::ShmState,
		socket::ListeningSocketSource,
	},
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

struct Mapped {
	parent: Option<WindowId>,
	modal: bool,
	id: WindowId,
	output: Option<OutputId>,
	surface: ToplevelSurface,
	slot: usize,
	floating: geometry::Rect,
	committed_geometry: geometry::Rect,
	resize: Option<shell::Resize>,
	placement: geometry::Placement,
	// The committed fullscreen state is independent of the normal placement.
	fullscreen: bool,
	restore_output: Option<OutputId>,
	minimized: bool,
}

struct Desktop {
	compositor: CompositorState,
	shm: ShmState,
	#[cfg(feature = "standalone")]
	dmabuf: standalone::Buffers,
	#[cfg(feature = "standalone")]
	keyboard_leds: standalone::KeyboardLeds,
	shell: XdgShellState,
	popups: popups::Popups,
	devices: DataDeviceState,
	lock_manager: smithay::wayland::session_lock::SessionLockManagerState,
	guard: Option<lock::Guard>,
	#[cfg(feature = "standalone")]
	suspend_events: Option<calloop::channel::Sender<lock::suspend::Event>>,
	#[cfg(feature = "standalone")]
	lock_buttons: Option<lock::suspend::Images>,
	clipboard_owner: Option<ClientId>,
	capture: screenshot::Capture,
	#[cfg(feature = "standalone")]
	cast: Option<cast::Cast>,
	#[cfg(feature = "standalone")]
	agent: Option<authorization::Agent>,
	#[cfg(feature = "standalone")]
	volume: Option<volume::Volume>,
	#[cfg(feature = "standalone")]
	notifications: Option<notifications::Notifications>,
	seats: SeatState<Self>,
	seat: Seat<Self>,
	cursor: CursorImageStatus,
	clients: DisplayHandle,
	screens: Vec<Screen>,
	size: Size<i32, Logical>,
	layers: WlrLayerShellState,
	layer_targets: std::collections::HashMap<WlSurface, OutputId>,
	visible_layers: Vec<(OutputId, WlSurface, geometry::Position, Layer)>,
	exclusive: Option<WlSurface>,
	// Least to most recently activated. The derived scene visits children first.
	windows: Vec<Mapped>,
	stack: Vec<usize>,
	showing_desktop: bool,
	ids: SessionIds,
	dispatcher: Arc<Dispatcher>,
	selection: Option<switcher::Selection>,
	switcher: Option<switcher::Worker>,
	consumed: Vec<Keycode>,
	super_tap: Option<Keycode>,
	pressed_buttons: Vec<u32>,
	drag_buttons: Vec<u32>,
	drag: Option<input::Drag>,
	focused: bool,
	clock: Clock<Monotonic>,
	redraw: bool,
	quit: bool,
	focus_mode: Option<&'static str>,
	#[cfg(feature = "standalone")]
	restart_panel: bool,
	wallpaper_namespace: Option<String>,
	panel_pid: Option<u32>,
	panel_channel: Option<std::os::unix::net::UnixStream>,
	panel_title: String,
	launcher: Option<focus::Launcher>,
	launch_focus: bool,
}

#[derive(Default)]
struct ClientState {
	locker: bool,
	compositor: CompositorClientState,
}

impl ClientData for ClientState {}

impl CompositorHandler for Desktop {
	fn compositor_state(&mut self) -> &mut CompositorState {
		&mut self.compositor
	}

	fn client_compositor_state<'a>(&self, client: &'a Client) -> &'a CompositorClientState {
		&client
			.get_data::<ClientState>()
			.expect("registered client")
			.compositor
	}

	fn destroyed(&mut self, surface: &WlSurface) {
		if matches!(&self.cursor, CursorImageStatus::Surface(root) if root == surface) {
			self.cursor = CursorImageStatus::default_named();
			self.redraw = true;
		}
		if let Some(screen) = self.screens.iter_mut().find(|s| {
			s.lock_surface
				.as_ref()
				.is_some_and(|l| l.wl_surface() == surface)
		}) {
			screen.lock_surface = None;
			self.layout();
		}
		self.remove_layer(surface);
		self.layer_targets.remove(surface);
	}
	fn commit(&mut self, surface: &WlSurface) {
		on_commit_buffer_handler::<Self>(surface);
		if matches!(&self.cursor, CursorImageStatus::Surface(root) if root == surface) {
			cursor::apply_offset(surface);
		}
		if let Some(screen) = self.screens.iter_mut().find(|s| s.owns_wallpaper(surface)) {
			screen.configure_wallpaper();
			screen.frame_dirty = true;
			return;
		}
		if self.locked() && self.commit_lock(surface) {
			return;
		}
		self.commit_layer(surface);
		self.committed(surface);
		self.commit_popup(surface);
		self.redraw = true;
	}
}

delegate_compositor!(Desktop);
smithay::delegate_viewporter!(Desktop);

fn render(
	desktop: &Desktop,
	renderer: &mut GlesRenderer,
	buffer: &mut GlesTarget<'_>,
	viewport: geometry::Rect,
	transform: Transform,
	theme: Option<&mut cursor::Theme>,
) -> Result<SyncPoint> {
	render_scene(
		desktop,
		renderer,
		buffer,
		viewport,
		transform,
		Pass::Display(theme),
	)
}

enum Pass<'a> {
	Display(Option<&'a mut cursor::Theme>),
	Capture(Option<WindowId>),
}

type SurfaceElement = CropRenderElement<WaylandSurfaceRenderElement<GlesRenderer>>;

fn surface_elements(
	renderer: &mut GlesRenderer,
	root: &WlSurface,
	position: geometry::Position,
	clip: geometry::Rect,
) -> impl Iterator<Item = SurfaceElement> {
	let tree: Vec<WaylandSurfaceRenderElement<GlesRenderer>> = render_elements_from_surface_tree(
		renderer,
		root,
		position.to_physical(1),
		1.,
		1.,
		Kind::Unspecified,
	);
	tree.into_iter().filter_map(move |element| {
		CropRenderElement::from_element(element, 1., clip.to_physical(1))
	})
}

fn render_scene(
	desktop: &Desktop,
	renderer: &mut GlesRenderer,
	buffer: &mut GlesTarget<'_>,
	viewport: geometry::Rect,
	transform: Transform,
	pass: Pass<'_>,
) -> Result<SyncPoint> {
	let size = viewport.size.to_physical(1);
	let mut elements = Vec::new();
	let mut cards = Vec::new();
	if !matches!(pass, Pass::Capture(Some(_))) {
		for screen in &desktop.screens {
			if !screen.rect.overlaps(viewport) {
				continue;
			}
			let crop = geometry::Rect::new(screen.rect.loc - viewport.loc, screen.rect.size);
			for (root, position) in desktop.paint_order(screen) {
				elements.extend(surface_elements(
					renderer,
					root,
					position - viewport.loc,
					crop,
				));
			}
		}
		desktop.focus_cards(viewport, |w, target, clip| {
			w.add_thumbnail(renderer, target, clip, &mut cards);
		});
	}
	// Repaint the selected root over any occluding windows without changing focus.
	// Use precisely the same crop and background in the PNG.
	let selected = match pass {
		Pass::Capture(id) => id,
		Pass::Display(_) => desktop.capture.selected_window(),
	};
	let isolated = selected.and_then(|id| {
		let window = desktop.windows.iter().find(|w| w.id == id)?;
		let mut clip = desktop.window_target(id)?.intersection(viewport)?;
		clip.loc -= viewport.loc;
		let origin = desktop.origin(window) - viewport.loc;
		let tree = surface_elements(renderer, window.surface.wl_surface(), origin, clip)
			.collect::<Vec<_>>();
		Some((clip.to_physical(1), tree))
	});
	let overlays = if let Pass::Display(theme) = pass {
		Some((
			desktop.switcher_elements(renderer, viewport)?,
			desktop.cursor_elements(renderer, viewport, theme)?,
			desktop
				.capture
				.elements(renderer, viewport, &desktop.screens)?,
		))
	} else {
		None
	};
	#[cfg(feature = "standalone")]
	let notification = if overlays.is_some() {
		desktop.notification_element(renderer, viewport)?
	} else {
		None
	};
	#[cfg(feature = "standalone")]
	let volume = if overlays.is_some() {
		desktop.volume_element(renderer, viewport)?
	} else {
		None
	};
	#[cfg(feature = "standalone")]
	let lock_buttons = if overlays.is_some() {
		desktop.lock_button_elements(renderer, viewport)?
	} else {
		Vec::new()
	};
	#[cfg(feature = "standalone")]
	let notice = if overlays.is_some() {
		desktop.lock_notice(renderer, viewport)?
	} else {
		None
	};
	#[cfg(feature = "standalone")]
	let authorization = if overlays.is_some() {
		desktop.auth_elements(renderer, viewport)?
	} else {
		Vec::new()
	};
	#[cfg(feature = "standalone")]
	let casting = if overlays.is_some() {
		desktop.cast_elements(renderer, viewport)?
	} else {
		Vec::new()
	};
	let mut frame = renderer.render(buffer, size, transform)?;
	let background = Color32F::new(16.0 / 255.0, 35.0 / 255.0, 42.0 / 255.0, 1.0);
	frame.clear(background, &[Rectangle::from_size(size)])?;
	draw_render_elements(&mut frame, 1.0, &elements, &[Rectangle::from_size(size)])?;
	draw_render_elements(&mut frame, 1.0, &cards, &[Rectangle::from_size(size)])?;
	if let Some((bounds, isolated)) = isolated {
		frame.draw_solid(bounds, &[Rectangle::from_size(bounds.size)], background)?;
		draw_render_elements(&mut frame, 1., &isolated, &[Rectangle::from_size(size)])?;
	}
	let Some((switcher, cursor, controls)) = overlays else {
		return Ok(frame.finish()?);
	};
	if let Some(mut bounds) = desktop.preview().and_then(|b| b.intersection(viewport)) {
		bounds.loc -= viewport.loc;
		let target = bounds.to_physical(1);
		let accent = Color32F::new(0.459, 0.937, 0.816, 1.0);
		frame.draw_solid(target, &[Rectangle::from_size(target.size)], accent * 0.28)?;
	}
	// Delimit the virtual monitors only when they share one host window.
	for screen in desktop.screens.iter().skip(1) {
		let x = screen.rect.loc.x - viewport.loc.x;
		if x > 0 && x < size.w {
			let line = Rectangle::new((x, 0).into(), (1, size.h).into());
			frame.draw_solid(
				line,
				&[Rectangle::from_size(line.size)],
				Color32F::new(53. / 255., 73. / 255., 80. / 255., 1.),
			)?;
		}
	}
	if let Some(overlay) = switcher {
		let target = overlay.backdrop.to_physical(1);
		let shade = amelie_desktop::theme::SCRIM;
		frame.draw_solid(
			target,
			&[Rectangle::from_size(target.size)],
			Color32F::new(shade.r, shade.g, shade.b, 1.) * shade.a,
		)?;
		let damage = [Rectangle::from_size(size)];
		draw_render_elements(&mut frame, 1., &[overlay.sheet], &damage)?;
		draw_render_elements(&mut frame, 1., &overlay.previews, &damage)?;
	}
	desktop.capture.draw_selection(&mut frame, viewport)?;
	draw_render_elements(&mut frame, 1., &controls, &[Rectangle::from_size(size)])?;
	#[cfg(feature = "standalone")]
	{
		let damage = [Rectangle::from_size(size)];
		if desktop.choosing_cast() || desktop.authorizing() {
			let s = amelie_desktop::theme::SCRIM;
			frame.draw_solid(damage[0], &damage, Color32F::new(s.r, s.g, s.b, 1.) * s.a)?;
		}
		draw_render_elements(&mut frame, 1., &authorization, &damage)?;
		draw_render_elements(&mut frame, 1., &lock_buttons, &damage)?;
		draw_render_elements(&mut frame, 1., &casting, &damage)?;
		if let Some(notification) = notification {
			draw_render_elements(&mut frame, 1., &[notification], &damage)?;
		}
		if let Some(volume) = volume {
			draw_render_elements(&mut frame, 1., &[volume], &damage)?;
		}
	}
	draw_render_elements(&mut frame, 1.0, &cursor, &[Rectangle::from_size(size)])?;
	#[cfg(feature = "standalone")]
	if let Some(notice) = notice {
		draw_render_elements(&mut frame, 1., &[notice], &[Rectangle::from_size(size)])?;
	}
	Ok(frame.finish()?)
}

fn send_frames(desktop: &Desktop, screen: &Screen) {
	let time = desktop.clock.now();
	if let CursorImageStatus::Surface(root) = desktop.cursor_status()
		&& desktop.pointer_screen().is_some_and(|s| s.id == screen.id)
	{
		send_frames_surface_tree(&root, &screen.output, time, None, |_, _| {
			Some(screen.output.clone())
		});
	}
	let notify = |root: &WlSurface| {
		send_frames_surface_tree(root, &screen.output, time, None, |_, _| {
			Some(screen.output.clone())
		});
	};
	for (root, _) in desktop.paint_order(screen) {
		notify(root);
	}
	// Focus reveals the wallpaper underneath, so previewed windows can be
	// absent from the regular scene. Keep only the visible cards updating.
	desktop.focus_cards(screen.rect, |w, _, _| notify(w.surface.wl_surface()));
}

impl Desktop {
	fn dispatch_clients(&mut self, display: &mut Display<Self>) -> std::io::Result<()> {
		display.dispatch_clients(self)?;
		self.clear_disconnected_clipboard();
		Ok(())
	}
}

struct State<B> {
	desktop: Desktop,
	backend: B,
}

struct Server<B: 'static> {
	state: State<B>,
	events: EventLoop<'static, State<B>>,
	clients: DisplayHandle,
	name: String,
}

impl<B: 'static> Server<B> {
	fn new(backend: B, signals: Signals) -> Result<Self> {
		Self::bind(backend, signals, format!("amelie-{}", process::id()))
	}

	fn bind(backend: B, signals: Signals, name: String) -> Result<Self> {
		let mut display = Display::<Desktop>::new()?;
		let mut clients = display.handle();
		let mut desktop = new_desktop(clients.clone())?;
		let events = EventLoop::<State<B>>::try_new()?;
		let handle = events.handle();
		desktop.switcher = Some(switcher::Worker::start(&handle)?);
		desktop.capture.start(&handle)?;
		handle.insert_source(signals, |signal, _, state| {
			if signal.signal() != Signal::SIGCHLD {
				state.desktop.quit = true;
			}
		})?;
		let socket = ListeningSocketSource::with_name(&name)?;
		handle.insert_source(socket, move |stream, _, _| {
			if let Err(error) = clients.insert_client(stream, Arc::new(ClientState::default())) {
				eprintln!("Pripojenie klienta zlyhalo: {error}");
			}
		})?;
		let clients = display.handle();
		let requests = Generic::new(
			display.as_fd().try_clone_to_owned()?,
			Interest::READ,
			Mode::Level,
		);
		handle.insert_source(requests, move |_, _, state| {
			state.desktop.dispatch_clients(&mut display)?;
			Ok(PostAction::Continue)
		})?;

		Ok(Self {
			state: State { desktop, backend },
			events,
			clients,
			name,
		})
	}

	fn dispatch(&mut self) -> Result<()> {
		self.clients.flush_clients()?;
		let timeout = self.state.desktop.capture.timeout();
		#[cfg(feature = "standalone")]
		let timeout = timeout
			.into_iter()
			.chain(
				self.state
					.desktop
					.volume
					.as_ref()
					.and_then(volume::Volume::timeout),
			)
			.chain(
				self.state
					.desktop
					.notifications
					.as_ref()
					.and_then(notifications::Notifications::timeout),
			)
			.min();
		self.events.dispatch(timeout, &mut self.state)?;
		self.state.desktop.expire_notice();
		#[cfg(feature = "standalone")]
		self.state.desktop.refresh_notifications();
		#[cfg(feature = "standalone")]
		if self
			.state
			.desktop
			.volume
			.as_ref()
			.and_then(volume::Volume::timeout)
			.is_some_and(|t| t.is_zero())
		{
			self.state.desktop.hide_volume();
		}
		self.state.desktop.publish_windows();
		if std::mem::take(&mut self.state.desktop.launch_focus)
			&& let Some(mode) = self.state.desktop.focus_mode
			&& !self.state.desktop.locked()
			&& self.state.desktop.launcher.is_none()
			&& self.state.desktop.focused
			&& !self.state.desktop.quit
			&& self.state.desktop.exclusive.is_none()
			&& let Err(e) = self.launch_focus(mode)
		{
			eprintln!("Focus sa nepodarilo spustiť: {e}");
		}

		Ok(())
	}
}

fn main() -> Result<()> {
	let args: Vec<_> = env::args_os().skip(1).collect();
	match args.as_slice() {
		[arg, ..] if arg == "--standalone" => {
			#[cfg(feature = "standalone")]
			return standalone::run(&args[1..], false);
			#[cfg(not(feature = "standalone"))]
			return Err("Samostatná relácia vyžaduje zostavenie s --features standalone.".into());
		}
		#[cfg(feature = "standalone")]
		[arg] if arg == "--desktop" => standalone::run(&[], true),
		[] => nested(false, None),
		[arg] if arg == "--virtual-outputs" => nested(true, None),
		[arg] if arg == "--focus-fixture" => nested(false, Some("fixture")),
		[arg] if arg == "--focus-codex" => nested(false, Some("codex")),
		[arg] if arg == "--focus-recent" => nested(false, Some("recent")),
		_ => Err(
			"Použitie: amelie-compositor [--desktop | --standalone [--refresh Hz] | --virtual-outputs | --focus-fixture | --focus-codex]"
				.into(),
		),
	}
}

impl State<WinitGraphicsBackend<GlesRenderer>> {
	fn toggle_virtual_output(&mut self) {
		let count = if self.desktop.screens.len() == 3 {
			2
		} else {
			3
		};
		self.desktop
			.configure_nested(self.backend.window_size(), count);
	}
}

fn nested(virtual_outputs: bool, focus: Option<&'static str>) -> Result<()> {
	// Winit also supports X11. Require a host Wayland display before selecting a backend.
	if env::var("WAYLAND_DISPLAY").unwrap_or_default().is_empty() {
		return Err("Chýba WAYLAND_DISPLAY. Spustite Amélie v relácii Wayland.".into());
	}

	// Block signals before EGL starts worker threads so shutdown drops the listening socket.
	let signals = Signals::new(&[Signal::SIGINT, Signal::SIGTERM])?;
	let toggle = virtual_outputs
		.then(|| Signals::new(&[Signal::SIGUSR1]))
		.transpose()?;
	let attributes = Window::default_attributes()
		.with_title(if virtual_outputs {
			"Amélie – F6 pripojí alebo odpojí tretí monitor"
		} else {
			"Amélie – vnorená plocha"
		})
		.with_inner_size(LogicalSize::new(
			if virtual_outputs { 1500 } else { 960 },
			600,
		));
	let (host, events) = winit::init_from_attributes::<GlesRenderer>(attributes)?;
	let mut server = Server::new(host, signals)?;
	let State { desktop, backend } = &mut server.state;
	let count = if virtual_outputs { 3 } else { 1 };
	desktop.focus_mode = focus;
	desktop.configure_nested(backend.window_size(), count);
	if let Some(toggle) = toggle {
		server
			.events
			.handle()
			.insert_source(toggle, |_, _, state| {
				state.toggle_virtual_output();
			})?;
	}
	server
		.events
		.handle()
		.insert_source(events, move |event, _, state| {
			let desktop = &mut state.desktop;
			match event {
				WinitEvent::CloseRequested => desktop.quit = true,
				WinitEvent::Resized { size, .. } => {
					desktop.configure_nested(size, desktop.screens.len().max(1))
				}
				WinitEvent::Redraw => desktop.redraw = true,
				WinitEvent::Focus(focused) => desktop.host_focus(focused),
				WinitEvent::Input(InputEvent::Keyboard { event })
					if virtual_outputs && event.key_code() == Keycode::new(72) =>
				{
					if event.state() == KeyState::Pressed {
						state.toggle_virtual_output(); // F6
					}
				}
				WinitEvent::Input(event) => desktop.input(event),
			}
		})?;

	let mut host_cursor = Some(Default::default());
	draw_nested(desktop, backend, &mut host_cursor)?;
	println!("WAYLAND_DISPLAY={}", server.name);
	loop {
		server.dispatch()?;
		let State { desktop, backend } = &mut server.state;
		if desktop.quit {
			return Ok(());
		}
		if desktop.redraw || desktop.screens.iter().any(|s| s.frame_dirty) {
			draw_nested(desktop, backend, &mut host_cursor)?;
		}
	}
}

fn draw_nested(
	desktop: &mut Desktop,
	host: &mut WinitGraphicsBackend<GlesRenderer>,
	host_cursor: &mut Option<smithay::input::pointer::CursorIcon>,
) -> Result<()> {
	// Winit owns named cursors. Hide its pointer while we draw a client surface.
	let icon = match desktop.cursor_status() {
		CursorImageStatus::Named(icon) => Some(icon),
		_ => None,
	};
	if icon != *host_cursor {
		if let Some(icon) = icon {
			host.window().set_cursor(icon);
		}
		if icon.is_some() != host_cursor.is_some() {
			host.window().set_cursor_visible(icon.is_some());
		}
		*host_cursor = icon;
	}
	let size = host.window_size();
	if !size.is_empty() {
		desktop.prepare_capture(host.renderer());
		let (renderer, mut buffer) = host.bind()?;
		let _ = render(
			desktop,
			renderer,
			&mut buffer,
			Rectangle::from_size(size.to_logical(1)),
			Transform::Flipped180,
			None,
		)?;
		drop(buffer);
		host.submit(None)?;
		for screen in &desktop.screens {
			send_frames(desktop, screen);
		}
	}
	for screen in &mut desktop.screens {
		screen.frame_dirty = false;
	}
	desktop.redraw = false;
	Ok(())
}

fn new_desktop(clients: DisplayHandle) -> Result<Desktop> {
	let mut seats = SeatState::new();
	let mut seat = seats.new_wl_seat(&clients, "Amélie");
	let keymap = smithay::input::keyboard::XkbConfig {
		layout: "us,sk",
		variant: ",qwerty",
		options: Some(String::new()),
		..Default::default()
	};
	seat.add_keyboard(keymap, 400, 25)?;
	seat.add_pointer();
	smithay::wayland::cursor_shape::CursorShapeManagerState::new::<Desktop>(&clients);
	let mut session = [0; 16];
	getrandom::fill(&mut session).map_err(|e| e.to_string())?;
	smithay::wayland::viewporter::ViewporterState::new::<Desktop>(&clients);
	smithay::wayland::shell::xdg::dialog::XdgDialogState::new::<Desktop>(&clients);
	OutputManagerState::new_with_xdg_output::<Desktop>(&clients);
	Ok(Desktop {
		layers: WlrLayerShellState::new::<Desktop>(&clients),
		visible_layers: vec![],
		exclusive: None,
		layer_targets: Default::default(),
		#[cfg(feature = "standalone")]
		dmabuf: Default::default(),
		#[cfg(feature = "standalone")]
		keyboard_leds: Default::default(),
		shm: ShmState::new::<Desktop>(&clients, vec![]),
		shell: XdgShellState::new::<Desktop>(&clients),
		popups: Default::default(),
		devices: DataDeviceState::new::<Desktop>(&clients),
		lock_manager: lock::manager(&clients),
		guard: None,
		#[cfg(feature = "standalone")]
		suspend_events: None,
		#[cfg(feature = "standalone")]
		lock_buttons: None,
		clipboard_owner: None,
		capture: Default::default(),
		#[cfg(feature = "standalone")]
		cast: None,
		#[cfg(feature = "standalone")]
		agent: None,
		#[cfg(feature = "standalone")]
		volume: None,
		#[cfg(feature = "standalone")]
		notifications: None,
		seats,
		seat,
		cursor: CursorImageStatus::default_named(),
		clients: clients.clone(),
		screens: Vec::new(),
		size: Size::default(),
		windows: Vec::new(),
		stack: Vec::new(),
		showing_desktop: false,
		ids: SessionIds::new(u128::from_ne_bytes(session)),
		dispatcher: Arc::default(),
		selection: None,
		switcher: None,
		consumed: Vec::new(),
		super_tap: None,
		pressed_buttons: Vec::new(),
		drag_buttons: Vec::new(),
		drag: None,
		focused: true,
		clock: Clock::new(),
		compositor: CompositorState::new::<Desktop>(&clients),
		redraw: false,
		quit: false,
		focus_mode: None,
		#[cfg(feature = "standalone")]
		restart_panel: false,
		wallpaper_namespace: None,
		panel_pid: None,
		panel_channel: None,
		panel_title: String::new(),
		launcher: None,
		launch_focus: false,
	})
}
