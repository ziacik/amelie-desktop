use super::{Desktop, geometry::Position};
use smithay::{
	backend::renderer::utils::with_renderer_surface_state,
	delegate_layer_shell,
	desktop::{LayerSurface, layer_map_for_output},
	output::Output,
	reexports::wayland_server::protocol::{wl_output::WlOutput, wl_surface::WlSurface},
	wayland::shell::wlr_layer::{
		KeyboardInteractivity, Layer, LayerSurface as Surface, WlrLayerShellHandler,
		WlrLayerShellState,
	},
};

impl WlrLayerShellHandler for Desktop {
	fn shell_state(&mut self) -> &mut WlrLayerShellState {
		&mut self.layers
	}

	fn new_layer_surface(
		&mut self,
		surface: Surface,
		_: Option<WlOutput>,
		layer: Layer,
		_: String,
	) {
		// The nested desktop has one active output and hosts the two shell layers.
		if !matches!(layer, Layer::Top | Layer::Overlay) {
			surface.send_close();
		}
	}

	fn layer_destroyed(&mut self, surface: Surface) {
		self.remove_layer(surface.wl_surface());
	}
}
delegate_layer_shell!(Desktop);

impl Desktop {
	pub fn move_layers(&self, output: &Output) {
		let mut old = layer_map_for_output(&self.output);
		let layers: Vec<_> = old.layers().cloned().collect();
		for layer in &layers {
			old.unmap_layer(layer);
		}
		drop(old);
		let mut target = layer_map_for_output(output);
		for layer in layers {
			target.map_layer(&layer).expect("detached from old output");
		}
	}

	pub fn remove_layer(&mut self, root: &WlSurface) {
		let mut map = layer_map_for_output(&self.output);
		let layer = map.layers().find(|l| l.wl_surface() == root).cloned();
		if let Some(layer) = layer {
			map.unmap_layer(&layer);
			drop(map);
			self.arrange_layers();
		}
	}

	pub fn commit_layer(&mut self, root: &WlSurface) {
		let Some(surface) = self
			.layers
			.layer_surfaces()
			.find(|l| l.wl_surface() == root)
		else {
			return;
		};
		let existing = layer_map_for_output(&self.output)
			.layers()
			.find(|l| l.wl_surface() == root)
			.cloned();
		let layer = existing
			.clone()
			.unwrap_or_else(|| LayerSurface::new(surface.clone(), String::new()));
		let request = layer.cached_state();
		if !matches!(request.layer, Layer::Top | Layer::Overlay) {
			self.remove_layer(root);
			surface.send_close();
			return;
		}
		let mapped = with_renderer_surface_state(root, |s| s.buffer().is_some()).unwrap_or(false);
		if !mapped {
			if existing.is_some() {
				self.remove_layer(root);
				return;
			}
			// Only configure on the initial empty commit. Wait for a buffer
			// before reserving space or giving the shell keyboard focus.
			let mut size = self.size;
			if request.size.h > 0 {
				size.h = size.h.min(request.size.h);
			}
			surface.with_pending_state(|s| s.size = Some(size));
			surface.send_pending_configure();
			return;
		}
		if existing.is_none() {
			layer_map_for_output(&self.output)
				.map_layer(&layer)
				.expect("fresh layer");
		}
		self.arrange_layers();
	}

	pub fn arrange_layers(&mut self) {
		let mut map = layer_map_for_output(&self.output);
		map.arrange();
		let mut area = map.non_exclusive_zone();
		area.size.w = area.size.w.max(1);
		area.size.h = area.size.h.max(1);
		let mut layers = Vec::new();
		let mut focus = None;
		for kind in [Layer::Overlay, Layer::Top] {
			for layer in map.layers_on(kind).rev() {
				if focus.is_none()
					&& layer.cached_state().keyboard_interactivity
						== KeyboardInteractivity::Exclusive
				{
					focus = Some(layer.wl_surface().clone());
				}
				let loc = map.layer_geometry(layer).unwrap().loc - layer.bbox().loc;
				layers.push((layer.wl_surface().clone(), loc));
			}
		}
		drop(map);
		if area == self.area && focus == self.exclusive && layers == self.visible_layers {
			return;
		}
		self.drag = None;
		self.cycle.clear();
		self.area = area;
		self.exclusive = focus;
		self.visible_layers = layers;
		self.layout();
	}

	pub fn scene(&self) -> impl Iterator<Item = (&WlSurface, Position)> {
		self.visible_layers
			.iter()
			.map(|(root, loc)| (root, *loc))
			.chain(
				self.front_to_back()
					.map(|w| (w.surface.wl_surface(), self.origin(w))),
			)
	}
}
