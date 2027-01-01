use super::{
	Desktop,
	geometry::{Position, Rect},
};
use amelie_actions::OutputId;
use smithay::{
	output::{Mode, Output, PhysicalProperties, Subpixel},
	reexports::wayland_server::backend::GlobalId,
	utils::{Logical, Physical, Point, Size},
	wayland::shell::wlr_layer::LayerSurface,
};

pub struct Screen {
	pub id: OutputId,
	pub output: Output,
	pub rect: Rect,
	pub area: Rect,
	pub wallpaper: Option<LayerSurface>,
	pub lock_surface: Option<smithay::wayland::session_lock::LockSurface>,
	pub frame_dirty: bool,
	global: GlobalId,
}

pub fn virtual_output(name: &str) -> Output {
	Output::new(
		name.into(),
		PhysicalProperties {
			size: (0, 0).into(),
			subpixel: Subpixel::Unknown,
			make: "Amélie".into(),
			model: "Wayland".into(),
		},
	)
}

impl Desktop {
	pub fn screen(&self, id: OutputId) -> Option<&Screen> {
		self.screens.iter().find(|s| s.id == id)
	}

	pub fn screen_at(&self, point: Point<f64, Logical>) -> Option<&Screen> {
		self.screens
			.iter()
			.find(|s| s.rect.contains(point.to_i32_floor()))
	}

	pub fn pointer_screen(&self) -> Option<&Screen> {
		self.screen_at(self.seat.get_pointer().unwrap().current_location())
			.or_else(|| self.screens.first())
	}

	pub fn configure_nested(&mut self, size: Size<i32, Physical>, count: usize) {
		if size.is_empty() || size.w < count as i32 {
			return;
		}
		let mut outputs = Vec::new();
		for i in 0..count {
			let output = self
				.screens
				.get(i)
				.map(|s| s.output.clone())
				.unwrap_or_else(|| {
					if count == 1 {
						virtual_output("Amélie")
					} else {
						virtual_output(&format!("Virtual-{}", i + 1))
					}
				});
			let edge = |n: usize| size.w * n as i32 / count as i32;
			outputs.push((
				output,
				Mode {
					size: (edge(i + 1) - edge(i), size.h).into(),
					refresh: 60_000,
				},
			));
		}
		self.set_outputs(outputs);
	}

	// Retain live globals and handles across mode and position changes. A disconnected
	// connector gets a fresh Output object and a fresh handle when it comes back.
	pub fn set_outputs(&mut self, outputs: Vec<(Output, Mode)>) {
		#[cfg(feature = "standalone")]
		if outputs.len() != self.screens.len()
			|| outputs
				.iter()
				.zip(&self.screens)
				.any(|((output, mode), s)| {
					s.output != *output || output.current_mode() != Some(*mode)
				}) {
			self.reset_lock_button();
			self.stop_cast();
			self.hide_volume();
			self.cancel_authorization();
		}
		self.cancel_switch();
		self.cancel_capture();
		let mut old = std::mem::take(&mut self.screens);
		let mut offset = 0;
		self.size = Size::default();
		self.drag = None;
		for (output, mode) in outputs {
			let loc = Position::from((offset, 0));
			let rect = Rect::new(loc, mode.size.to_logical(1));
			offset += rect.size.w;
			self.size.w = offset;
			self.size.h = self.size.h.max(rect.size.h);
			let previous = output.current_mode();
			output.set_preferred(mode);
			output.change_current_state(Some(mode), None, None, Some(loc));
			if let Some(previous) = previous
				&& previous != mode
			{
				output.delete_mode(previous);
			}
			let screen = if let Some(index) = old.iter().position(|s| s.output == output) {
				let mut screen = old.remove(index);
				screen.rect = rect;
				screen.area = rect;
				screen.configure_wallpaper();
				screen.configure_lock();
				screen
			} else {
				Screen {
					id: self.ids.output(),
					global: output.create_global::<Desktop>(&self.clients),
					output,
					wallpaper: None,
					lock_surface: None,
					frame_dirty: false,
					rect,
					area: rect,
				}
			};
			self.screens.push(screen);
		}
		for screen in old {
			for w in &mut self.windows {
				if w.output == Some(screen.id) {
					screen.output.leave(w.surface.wl_surface());
					w.output = None;
				}
			}
			if let Some(layer) = &screen.wallpaper {
				layer.send_close();
			}
			self.detach_layers(&screen);
			self.clients.remove_global::<Desktop>(screen.global);
		}
		// Park windows, including minimized ones, if the last display went away.
		if let Some(first) = self.screens.first() {
			for w in &mut self.windows {
				if w.output.is_none() {
					w.output = Some(first.id);
					first.output.enter(w.surface.wl_surface());
				}
			}
		}
		self.arrange_layers();
		self.layout();
	}
}
