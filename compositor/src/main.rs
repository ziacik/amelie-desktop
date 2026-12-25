mod geometry;
mod input;
mod layers;
mod shell;
#[cfg(feature = "standalone")]
mod standalone;
#[cfg(test)]
mod tests;

use std::{env, error::Error, os::fd::AsFd, process, sync::Arc};

use amelie_actions::{Dispatcher, SessionIds, WindowId};
use calloop::{
	EventLoop, Interest, Mode, PostAction,
	generic::Generic,
	signals::{Signal, Signals},
};
use smithay::{
	backend::{
		renderer::{
			Color32F, Frame, Renderer,
			element::{
				Kind,
				surface::{WaylandSurfaceRenderElement, render_elements_from_surface_tree},
			},
			gles::{GlesRenderer, GlesTarget},
			sync::SyncPoint,
			utils::{draw_render_elements, on_commit_buffer_handler},
		},
		winit::{self, WinitEvent, WinitGraphicsBackend},
	},
	delegate_compositor,
	desktop::utils::send_frames_surface_tree,
	input::{Seat, SeatState, keyboard::Keycode},
	output::{Output, PhysicalProperties, Subpixel},
	reexports::{
		wayland_server::{
			Client, Display, DisplayHandle, backend::ClientData, protocol::wl_surface::WlSurface,
		},
		winit::{dpi::LogicalSize, window::Window},
	},
	utils::{Clock, Logical, Monotonic, Physical, Rectangle, Size, Transform},
	wayland::{
		compositor::{CompositorClientState, CompositorHandler, CompositorState},
		output::OutputManagerState,
		selection::data_device::DataDeviceState,
		shell::wlr_layer::WlrLayerShellState,
		shell::xdg::{ToplevelSurface, XdgShellState},
		shm::ShmState,
		socket::ListeningSocketSource,
	},
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

struct Mapped {
	id: WindowId,
	surface: ToplevelSurface,
	slot: usize,
	floating: geometry::Rect,
	placement: geometry::Placement,
	minimized: bool,
}

struct Desktop {
	compositor: CompositorState,
	shm: ShmState,
	shell: XdgShellState,
	devices: DataDeviceState,
	seats: SeatState<Self>,
	seat: Seat<Self>,
	output: Output,
	size: Size<i32, Logical>,
	layers: WlrLayerShellState,
	visible_layers: Vec<(WlSurface, geometry::Position)>,
	exclusive: Option<WlSurface>,
	area: geometry::Rect,
	// Back to front, with geometry relative to the work area.
	windows: Vec<Mapped>,
	ids: SessionIds,
	dispatcher: Arc<Dispatcher>,
	cycle: Vec<WindowId>,
	consumed: Vec<Keycode>,
	drag: Option<input::Drag>,
	focused: bool,
	clock: Clock<Monotonic>,
	redraw: bool,
	quit: bool,
}

#[derive(Default)]
struct ClientState {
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
		self.remove_layer(surface);
	}
	fn commit(&mut self, surface: &WlSurface) {
		on_commit_buffer_handler::<Self>(surface);
		self.commit_layer(surface);
		self.committed(surface);
		self.redraw = true;
	}
}

delegate_compositor!(Desktop);
smithay::delegate_viewporter!(Desktop);

fn render(
	desktop: &Desktop,
	renderer: &mut GlesRenderer,
	buffer: &mut GlesTarget<'_>,
	size: Size<i32, Physical>,
	transform: Transform,
	cursor: Option<smithay::utils::Point<i32, Physical>>,
) -> Result<SyncPoint> {
	let mut elements = Vec::<WaylandSurfaceRenderElement<GlesRenderer>>::new();
	for (root, position) in desktop.scene() {
		let location = position.to_physical(1);
		elements.extend(render_elements_from_surface_tree(
			renderer,
			root,
			location,
			1.0,
			1.0,
			Kind::Unspecified,
		));
	}
	let mut frame = renderer.render(buffer, size, transform)?;
	let background = Color32F::new(16.0 / 255.0, 35.0 / 255.0, 42.0 / 255.0, 1.0);
	frame.clear(background, &[Rectangle::from_size(size)])?;
	draw_render_elements(&mut frame, 1.0, &elements, &[Rectangle::from_size(size)])?;
	if let Some(bounds) = desktop.preview() {
		let target = bounds.to_physical(1);
		let accent = Color32F::new(0.459, 0.937, 0.816, 1.0);
		frame.draw_solid(target, &[Rectangle::from_size(target.size)], accent * 0.28)?;
	}
	if let Some(point) = cursor {
		// A contrasting crosshair keeps the hotspot visible over light and dark clients.
		for (radius, color) in [(2, Color32F::BLACK), (1, Color32F::new(1., 1., 1., 1.))] {
			for (w, h) in [(10, radius), (radius, 10)] {
				let bar = Rectangle::new(point - Size::from((w, h)), (2 * w + 1, 2 * h + 1).into());
				frame.draw_solid(bar, &[Rectangle::from_size(bar.size)], color)?;
			}
		}
	}
	Ok(frame.finish()?)
}

fn send_frames(desktop: &Desktop) {
	let time = desktop.clock.now();
	for (root, _) in desktop.scene() {
		send_frames_surface_tree(root, &desktop.output, time, None, |_, _| {
			Some(desktop.output.clone())
		});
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
		let mut display = Display::<Desktop>::new()?;
		let mut clients = display.handle();
		let desktop = new_desktop(clients.clone())?;
		let events = EventLoop::<State<B>>::try_new()?;
		let handle = events.handle();
		handle.insert_source(signals, |signal, _, state| {
			if signal.signal() != Signal::SIGCHLD {
				state.desktop.quit = true;
			}
		})?;
		let name = format!("amelie-{}", process::id());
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
			display.dispatch_clients(&mut state.desktop)?;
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
		self.events.dispatch(None, &mut self.state)?;
		Ok(())
	}
}

fn main() -> Result<()> {
	let args: Vec<_> = env::args_os().skip(1).collect();
	match args.as_slice() {
		[arg, ..] if arg == "--standalone" => {
			#[cfg(feature = "standalone")]
			return standalone::run(&args[1..]);
			#[cfg(not(feature = "standalone"))]
			return Err("Samostatná relácia vyžaduje zostavenie s --features standalone.".into());
		}
		[] => nested(),
		_ => Err("Použitie: amelie-compositor [--standalone]".into()),
	}
}

fn nested() -> Result<()> {
	// Winit also supports X11. Require a host Wayland display before selecting a backend.
	if env::var("WAYLAND_DISPLAY").unwrap_or_default().is_empty() {
		return Err("Chýba WAYLAND_DISPLAY. Spustite Amélie v relácii Wayland.".into());
	}

	// Block signals before EGL starts worker threads so shutdown drops the listening socket.
	let signals = Signals::new(&[Signal::SIGINT, Signal::SIGTERM])?;
	let attributes = Window::default_attributes()
		.with_title("Amélie – vnorená plocha")
		.with_inner_size(LogicalSize::new(960, 600));
	let (host, events) = winit::init_from_attributes::<GlesRenderer>(attributes)?;
	let mut server = Server::new(host, signals)?;
	let State { desktop, backend } = &mut server.state;
	let output = desktop.output.clone();
	output.create_global::<Desktop>(&server.clients);
	desktop.configure_output(output.clone(), backend.window_size());
	server
		.events
		.handle()
		.insert_source(events, move |event, _, state| {
			let desktop = &mut state.desktop;
			match event {
				WinitEvent::CloseRequested => desktop.quit = true,
				WinitEvent::Resized { size, .. } => desktop.configure_output(output.clone(), size),
				WinitEvent::Redraw => desktop.redraw = true,
				WinitEvent::Focus(focused) => desktop.host_focus(focused),
				WinitEvent::Input(event) => desktop.input(event),
			}
		})?;

	draw_nested(desktop, backend)?;
	println!("WAYLAND_DISPLAY={}", server.name);
	loop {
		server.dispatch()?;
		let State { desktop, backend } = &mut server.state;
		if desktop.quit {
			return Ok(());
		}
		if desktop.redraw {
			draw_nested(desktop, backend)?;
		}
	}
}

fn draw_nested(desktop: &mut Desktop, host: &mut WinitGraphicsBackend<GlesRenderer>) -> Result<()> {
	let size = host.window_size();
	if !size.is_empty() {
		let (renderer, mut buffer) = host.bind()?;
		let _ = render(
			desktop,
			renderer,
			&mut buffer,
			size,
			Transform::Flipped180,
			None,
		)?;
		drop(buffer);
		host.submit(None)?;
		send_frames(desktop);
	}
	desktop.redraw = false;
	Ok(())
}

fn new_desktop(clients: DisplayHandle) -> Result<Desktop> {
	let mut seats = SeatState::new();
	let mut seat = seats.new_wl_seat(&clients, "Amélie");
	seat.add_keyboard(Default::default(), 400, 25)?;
	seat.add_pointer();
	let output = Output::new(
		"Amélie".into(),
		PhysicalProperties {
			size: (0, 0).into(),
			subpixel: Subpixel::Unknown,
			make: "Amélie".into(),
			model: "Wayland".into(),
		},
	);
	let mut session = [0; 16];
	getrandom::fill(&mut session).map_err(|e| e.to_string())?;
	smithay::wayland::viewporter::ViewporterState::new::<Desktop>(&clients);
	OutputManagerState::new_with_xdg_output::<Desktop>(&clients);
	Ok(Desktop {
		layers: WlrLayerShellState::new::<Desktop>(&clients),
		visible_layers: vec![],
		exclusive: None,
		area: Default::default(),
		shm: ShmState::new::<Desktop>(&clients, vec![]),
		shell: XdgShellState::new::<Desktop>(&clients),
		devices: DataDeviceState::new::<Desktop>(&clients),
		seats,
		seat,
		output,
		size: Size::default(),
		windows: Vec::new(),
		ids: SessionIds::new(u128::from_ne_bytes(session)),
		dispatcher: Arc::default(),
		cycle: Vec::new(),
		consumed: Vec::new(),
		drag: None,
		focused: true,
		clock: Clock::new(),
		compositor: CompositorState::new::<Desktop>(&clients),
		redraw: false,
		quit: false,
	})
}
