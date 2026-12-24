use std::{env, error::Error, os::fd::AsFd, process, sync::Arc};

use calloop::{
	EventLoop, Interest, Mode, PostAction,
	generic::Generic,
	signals::{Signal, Signals},
};
use smithay::{
	backend::{
		renderer::{Color32F, Frame, Renderer, gles::GlesRenderer},
		winit::{self, WinitEvent, WinitGraphicsBackend},
	},
	delegate_compositor,
	reexports::{
		wayland_server::{Client, Display, backend::ClientData, protocol::wl_surface::WlSurface},
		winit::{dpi::LogicalSize, window::Window},
	},
	utils::{Rectangle, Transform},
	wayland::{
		compositor::{CompositorClientState, CompositorHandler, CompositorState},
		socket::ListeningSocketSource,
	},
};

struct Desktop {
	compositor: CompositorState,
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

	fn commit(&mut self, _: &WlSurface) {}
}

delegate_compositor!(Desktop);

fn draw(host: &mut WinitGraphicsBackend<GlesRenderer>) -> Result<(), Box<dyn Error>> {
	let size = host.window_size();
	if size.is_empty() {
		return Ok(());
	}
	let (renderer, mut buffer) = host.bind()?;
	let mut frame = renderer.render(&mut buffer, size, Transform::Flipped180)?;
	let background = Color32F::new(16.0 / 255.0, 35.0 / 255.0, 42.0 / 255.0, 1.0);
	frame.clear(background, &[Rectangle::from_size(size)])?;
	let _ = frame.finish()?;
	drop(buffer);
	host.submit(None)?;
	Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
	// Winit also supports X11. Require a host Wayland display before selecting a backend.
	if env::var("WAYLAND_DISPLAY").unwrap_or_default().is_empty() {
		return Err("Chýba WAYLAND_DISPLAY. Spustite Amélie v relácii Wayland.".into());
	}

	// Block signals before EGL starts worker threads so shutdown drops the listening socket.
	let signals = Signals::new(&[Signal::SIGINT, Signal::SIGTERM])?;
	let attributes = Window::default_attributes()
		.with_title("Amélie – vnorená plocha")
		.with_inner_size(LogicalSize::new(960, 600));
	let (mut host, events) = winit::init_from_attributes::<GlesRenderer>(attributes)?;
	let mut display = Display::<Desktop>::new()?;
	let mut clients = display.handle();
	let mut desktop = Desktop {
		compositor: CompositorState::new::<Desktop>(&clients),
		redraw: false,
		quit: false,
	};

	let mut event_loop = EventLoop::<Desktop>::try_new()?;
	let handle = event_loop.handle();
	handle.insert_source(signals, |_, _, desktop| desktop.quit = true)?;
	handle.insert_source(events, |event, _, desktop| match event {
		WinitEvent::CloseRequested => desktop.quit = true,
		WinitEvent::Resized { .. } | WinitEvent::Redraw => desktop.redraw = true,
		_ => {}
	})?;

	let name = format!("amelie-{}", process::id());
	let socket = ListeningSocketSource::with_name(&name)?;
	handle.insert_source(socket, move |stream, _, _| {
		if let Err(error) = clients.insert_client(stream, Arc::new(ClientState::default())) {
			eprintln!("Pripojenie klienta zlyhalo: {error}");
		}
	})?;
	let requests = Generic::new(
		display.as_fd().try_clone_to_owned()?,
		Interest::READ,
		Mode::Level,
	);
	handle.insert_source(requests, move |_, _, desktop| {
		display.dispatch_clients(desktop)?;
		display.flush_clients()?;
		Ok(PostAction::Continue)
	})?;

	draw(&mut host)?;
	println!("WAYLAND_DISPLAY={name}");
	loop {
		event_loop.dispatch(None, &mut desktop)?;
		if desktop.quit {
			return Ok(());
		}
		if desktop.redraw {
			draw(&mut host)?;
			desktop.redraw = false;
		}
	}
}
