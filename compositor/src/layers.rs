use super::{Desktop, Mapped, Screen, geometry::Position};
use smithay::{
	backend::renderer::utils::with_renderer_surface_state,
	delegate_layer_shell,
	desktop::{LayerSurface, layer_map_for_output},
	reexports::wayland_server::Resource,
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
		output: Option<WlOutput>,
		layer: Layer,
		namespace: String,
	) {
		if layer == Layer::Background {
			// Bind the helper to its requested output. It never joins the input
			// or work-area maps, even if it later requests another layer.
			if self.wallpaper_namespace.as_ref() == Some(&namespace)
				&& let Some(resource) = output
				&& let Some(screen) = self.screens.iter_mut().find(|s| s.output.owns(&resource))
			{
				if let Some(old) = screen.wallpaper.replace(surface) {
					old.send_close();
				}
			} else {
				surface.send_close();
			}
			return;
		}
		if self.focus_mode == Some("smithay-focus") {
			let owner = match layer {
				Layer::Top => self.panel_pid,
				Layer::Overlay => self.launcher.as_ref().map(|l| l.pid),
				_ => None,
			};
			let pid = surface
				.wl_surface()
				.client()
				.and_then(|client| client.get_credentials(&self.clients).ok())
				.map(|credentials| credentials.pid as u32);
			if owner.is_none() || pid != owner {
				surface.send_close();
				return;
			}
		}
		let screen = match output {
			Some(resource) => self.screens.iter().find(|s| s.output.owns(&resource)),
			None => self.pointer_screen(),
		};
		if matches!(layer, Layer::Top | Layer::Overlay)
			&& let Some(screen) = screen
		{
			self.layer_targets
				.insert(surface.wl_surface().clone(), screen.id);
		} else {
			surface.send_close();
		}
	}

	fn layer_destroyed(&mut self, surface: Surface) {
		self.remove_layer(surface.wl_surface());
		self.layer_targets.remove(surface.wl_surface());
	}
}
delegate_layer_shell!(Desktop);

impl Desktop {
	pub fn detach_layers(&mut self, screen: &Screen) {
		let mut old = layer_map_for_output(&screen.output);
		let layers: Vec<_> = old.layers().cloned().collect();
		for layer in &layers {
			old.unmap_layer(layer);
		}
		drop(old);
		if let Some(first) = self.screens.first() {
			for target in self.layer_targets.values_mut() {
				if *target == screen.id {
					*target = first.id;
				}
			}
			let mut map = layer_map_for_output(&first.output);
			for layer in layers {
				map.map_layer(&layer).expect("detached from old output");
			}
		} else {
			for surface in self.layers.layer_surfaces() {
				if self.layer_targets.get(surface.wl_surface()) == Some(&screen.id) {
					surface.send_close();
				}
			}
			self.layer_targets.retain(|_, id| *id != screen.id);
		}
	}

	pub fn remove_layer(&mut self, root: &WlSurface) {
		if let Some(screen) = self.screens.iter_mut().find(|s| s.owns_wallpaper(root)) {
			screen.wallpaper = None;
			screen.frame_dirty = true;
			return;
		}
		let Some(screen) = self.layer_targets.get(root).and_then(|id| self.screen(*id)) else {
			return;
		};
		let mut map = layer_map_for_output(&screen.output);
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
		let Some(screen) = self.layer_targets.get(root).and_then(|id| self.screen(*id)) else {
			return;
		};
		let existing = layer_map_for_output(&screen.output)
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
			let mut size = screen.rect.size;
			if request.size.h > 0 {
				size.h = size.h.min(request.size.h);
			}
			surface.with_pending_state(|s| s.size = Some(size));
			surface.send_pending_configure();
			return;
		}
		if existing.is_none() {
			layer_map_for_output(&screen.output)
				.map_layer(&layer)
				.expect("fresh layer");
		}
		self.arrange_layers();
	}

	pub fn arrange_layers(&mut self) {
		let mut changed = false;
		let mut layers = Vec::new();
		let mut focus = None;
		for screen in &mut self.screens {
			let mut map = layer_map_for_output(&screen.output);
			map.arrange();
			let mut area = map.non_exclusive_zone();
			area.loc += screen.rect.loc;
			area.size.w = area.size.w.max(1);
			area.size.h = area.size.h.max(1);
			changed |= screen.area != area;
			screen.area = area;
			for kind in [Layer::Overlay, Layer::Top] {
				for layer in map.layers_on(kind).rev() {
					if focus.is_none()
						&& layer.cached_state().keyboard_interactivity
							== KeyboardInteractivity::Exclusive
					{
						focus = Some(layer.wl_surface().clone());
					}
					let loc = map.layer_geometry(layer).unwrap().loc - layer.bbox().loc;
					layers.push((
						screen.id,
						layer.wl_surface().clone(),
						screen.rect.loc + loc,
						kind,
					));
				}
			}
		}
		if !changed && focus == self.exclusive && layers == self.visible_layers {
			return;
		}
		self.drag = None;
		self.cancel_switch();
		// A tap spanning a layer change must not undo the change on release.
		if self.exclusive != focus && self.exclusive.is_some() {
			self.super_tap = None;
		}
		self.exclusive = focus;
		self.visible_layers = layers;
		self.layout();
	}

	pub fn paint_order<'a>(
		&'a self,
		screen: &'a Screen,
	) -> impl Iterator<Item = (&'a WlSurface, Position)> {
		// Choose exactly one scene. Blank to the opaque clear color before the
		// first lock buffer, during a restart and on a newly attached output.
		let root = if self.locked() {
			screen.lock_root()
		} else if self.scene_windows(screen).any(|w| w.fullscreen) {
			None
		} else {
			screen.wallpaper.as_ref().map(|layer| layer.wl_surface())
		};
		self.scene(screen)
			.chain(root.map(|root| (root, screen.rect.loc)))
	}

	pub fn scene_windows(&self, screen: &Screen) -> impl Iterator<Item = &Mapped> {
		let id = screen.id;
		// Reveal the live wallpaper only on the Focus output. Keep the stack
		// intact for window discovery and activation while Focus is open.
		let reveal_wallpaper = screen.wallpaper.is_some()
			&& self
				.exclusive
				.as_ref()
				.and_then(|root| self.layer_targets.get(root))
				== Some(&id);
		// A translucent or undersized fullscreen buffer must not expose
		// other windows or accept clicks through to them.
		self.stack
			.iter()
			.map(|&i| &self.windows[i])
			.filter(move |w| self.visible(w) && !reveal_wallpaper && w.output == Some(id))
			.scan(false, |covered, w| {
				if *covered {
					return None;
				}
				*covered = w.fullscreen;
				Some(w)
			})
	}

	fn scene_layers(&self, screen: &Screen) -> impl Iterator<Item = (&WlSurface, Position)> {
		let id = screen.id;
		let fullscreen = self
			.scene_windows(screen)
			.next()
			.is_some_and(|w| w.fullscreen);
		self.visible_layers
			.iter()
			.filter(move |(output, _, _, layer)| {
				!self.locked() && *output == id && (!fullscreen || *layer == Layer::Overlay)
			})
			.map(|(_, root, loc, _)| (root, *loc))
	}

	pub fn scene(&self, screen: &Screen) -> impl Iterator<Item = (&WlSurface, Position)> {
		self.scene_layers(screen).chain(
			self.scene_windows(screen)
				.flat_map(|w| self.window_scene(w)),
		)
	}
}

impl Screen {
	pub fn owns_wallpaper(&self, root: &WlSurface) -> bool {
		self.wallpaper
			.as_ref()
			.is_some_and(|layer| layer.wl_surface() == root)
	}

	pub fn configure_wallpaper(&self) {
		if let Some(layer) = &self.wallpaper {
			layer.with_pending_state(|state| state.size = Some(self.rect.size));
			layer.send_pending_configure();
		}
	}
}
