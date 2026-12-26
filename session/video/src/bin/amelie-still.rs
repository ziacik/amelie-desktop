//! Static wallpaper independent of libmpv, EGL and the animation process.
use image::{DynamicImage, imageops::FilterType};
use smithay_client_toolkit::{
	compositor::{CompositorHandler, CompositorState, Region},
	delegate_compositor, delegate_layer, delegate_output, delegate_registry, delegate_shm,
	output::{OutputHandler, OutputState},
	registry::{ProvidesRegistryState, RegistryState},
	registry_handlers,
	shell::{
		WaylandSurface,
		wlr_layer::{
			Anchor, Layer, LayerShell, LayerShellHandler, LayerSurface, LayerSurfaceConfigure,
		},
	},
	shm::{Shm, ShmHandler, slot::SlotPool},
};
use std::{env, path::Path};
use wayland_client::{
	Connection, QueueHandle,
	globals::registry_queue_init,
	protocol::{
		wl_output::{Transform, WlOutput},
		wl_shm::Format,
		wl_surface::WlSurface,
	},
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
type Q = QueueHandle<App>;

struct Output {
	layer: LayerSurface,
	monitor: WlOutput,
	logical: (u32, u32),
	scale: i32,
	dirty: bool,
}

impl Output {
	fn draw(&mut self, image: &DynamicImage, shm: &Shm) -> Result<()> {
		let (w, h) = self.logical;
		if !self.dirty || w == 0 || h == 0 {
			return Ok(());
		}
		let width = i32::try_from(w)?.checked_mul(self.scale).ok_or("width")?;
		let height = i32::try_from(h)?.checked_mul(self.scale).ok_or("height")?;
		let stride = width.checked_mul(4).ok_or("stride")?;
		let len = stride.checked_mul(height).ok_or("buffer size")?;
		let mut pool = SlotPool::new(len as usize, shm)?;
		let (buffer, canvas) = pool.create_buffer(width, height, stride, Format::Xrgb8888)?;
		let frame = image.resize_to_fill(width as u32, height as u32, FilterType::Triangle);
		let (pixels, _) = canvas.as_chunks_mut::<4>();
		for (pixel, dest) in frame.to_rgb8().pixels().zip(pixels) {
			let [r, g, b] = pixel.0;
			*dest = u32::from_be_bytes([255, r, g, b]).to_ne_bytes();
		}
		let surface = self.layer.wl_surface();
		surface.set_buffer_scale(self.scale);
		surface.damage(0, 0, i32::MAX, i32::MAX);
		buffer.attach_to(surface)?;
		self.layer.commit();
		self.dirty = false;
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
	shm: Shm,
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
			Some(
				env::var("AMELIE_WALLPAPER_NAMESPACE")
					.unwrap_or_else(|_| "amelie-wallpaper".into()),
			),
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
			layer,
			monitor,
			logical: (0, 0),
			scale,
			dirty: true,
		});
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
	fn frame(&mut self, _: &Connection, _: &Q, _: &WlSurface, _: u32) {}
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

impl ShmHandler for App {
	fn shm_state(&mut self) -> &mut Shm {
		&mut self.shm
	}
}
delegate_shm!(App);

fn main() -> Result<()> {
	let file = env::args_os().nth(1).ok_or("missing still image")?;
	if !Path::new(&file).is_absolute() {
		return Err("expected an absolute image path".into());
	}
	let image = image::open(file)?;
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
		shm: Shm::bind(&globals, &q)?,
	};
	loop {
		events.blocking_dispatch(&mut app)?;
		for screen in &mut app.screens {
			screen.draw(&image, &app.shm)?;
		}
	}
}
