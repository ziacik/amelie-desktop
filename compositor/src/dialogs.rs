//! A transient stays above its ancestors even when its parent owns the keyboard.
use super::{
	Desktop, Mapped,
	geometry::{Placement, Position, Rect},
	shell::hints,
};
use amelie_actions::WindowId;
use smithay::{
	delegate_xdg_dialog,
	reexports::wayland_server::protocol::wl_surface::WlSurface,
	wayland::{
		compositor::with_states,
		shell::xdg::{ToplevelSurface, XdgToplevelSurfaceData, dialog::XdgDialogHandler},
	},
};

impl XdgDialogHandler for Desktop {
	fn modal_changed(&mut self, surface: ToplevelSurface, modal: bool) {
		if let Some(w) = self.windows.iter_mut().find(|w| w.surface == surface) {
			w.modal = modal;
			self.cancel_switch();
			self.layout();
		}
	}
}
delegate_xdg_dialog!(Desktop);

pub(super) fn modal(surface: &ToplevelSurface) -> bool {
	with_states(surface.wl_surface(), |states| {
		states
			.data_map
			.get::<XdgToplevelSurfaceData>()
			.unwrap()
			.lock()
			.unwrap()
			.modal
	})
}

// Keep Smithay's parent chain current for its cycle checks and subsequent set_parent calls.
fn set_parent(surface: &ToplevelSurface, parent: Option<WlSurface>) {
	with_states(surface.wl_surface(), |states| {
		states
			.data_map
			.get::<XdgToplevelSurfaceData>()
			.unwrap()
			.lock()
			.unwrap()
			.parent = parent;
	});
}

impl Desktop {
	pub(super) fn mapped_parent(&self, surface: &ToplevelSurface) -> Option<&Mapped> {
		let root = surface.parent()?;
		self.windows
			.iter()
			.find(|w| w.surface.wl_surface() == &root)
	}

	pub(super) fn reparent(&mut self, surface: ToplevelSurface) {
		let parent = self.mapped_parent(&surface).map(|w| w.id);
		if parent.is_none() {
			// A parent that is not mapped at request time counts as null.
			set_parent(&surface, None);
		}
		let Some(index) = self.windows.iter().position(|w| w.surface == surface) else {
			return;
		};
		self.windows[index].parent = parent;
		self.place_dialog(index);
		self.cancel_switch();
		self.layout();
	}

	pub(super) fn place_dialog(&mut self, index: usize) {
		let Some(id) = self.windows[index].parent else {
			return;
		};
		let Some(parent) = self.windows.iter().find(|p| p.id == id) else {
			return;
		};
		let Some(output) = parent.output else { return };
		let area = self.area(parent);
		let bounds = if parent.fullscreen {
			Rect::from_size(area.size)
		} else {
			parent.committed_bounds(area.size)
		};
		if self.windows[index].output != Some(output) {
			self.move_to_output(index, output);
		}
		let w = &mut self.windows[index];
		let size = w.committed_geometry.size;
		if size.is_empty() {
			return;
		}
		let mut rect = Rect::from_size(size);
		rect.loc = bounds.loc
			+ Position::from(((bounds.size.w - size.w) / 2, (bounds.size.h - size.h) / 2));
		w.floating = Placement::Floating.bounds(rect, area.size, hints(&w.surface));
	}

	pub(super) fn detach_dialogs(&mut self, removed: &Mapped, was_active: bool) {
		let parent = removed.surface.parent();
		// Include children still waiting for their first buffer.
		for child in self.shell.toplevel_surfaces() {
			if child.parent().as_ref() == Some(removed.surface.wl_surface()) {
				set_parent(child, parent.clone());
			}
		}
		set_parent(&removed.surface, None);
		for w in &mut self.windows {
			if w.parent == Some(removed.id) {
				w.parent = removed.parent;
			}
		}
		if was_active
			&& let Some(index) = self
				.windows
				.iter()
				.position(|w| Some(w.id) == removed.parent && !w.minimized)
		{
			self.windows[index..].rotate_left(1);
		}
	}

	pub(super) fn modal_target(&self, mut id: WindowId) -> WindowId {
		while let Some(child) = self
			.windows
			.iter()
			.rev()
			.find(|w| w.modal && !w.minimized && w.parent == Some(id))
		{
			id = child.id;
		}
		id
	}

	// Derive the scene from activation order, once per layout. Insert each
	// branch immediately above the first ancestor already in the scene.
	pub(super) fn arrange_dialogs(&mut self) {
		let active = self.front_to_back().next().map(|w| w.id);
		if let Some(active) = active {
			let target = self.modal_target(active);
			if target != active
				&& let Some(index) = self.windows.iter().position(|w| w.id == target)
			{
				self.windows[index..].rotate_left(1);
			}
		}
		self.stack.clear();
		if self.windows.iter().all(|w| w.parent.is_none()) {
			self.stack.extend((0..self.windows.len()).rev());
			return;
		}
		for (i, w) in self.windows.iter().enumerate().rev() {
			if w.minimized || self.stack.contains(&i) {
				continue;
			}
			let start = self.stack.len();
			self.stack.push(i);
			let mut parent = w.parent;
			while let Some(id) = parent {
				let Some(index) = self.windows.iter().position(|p| p.id == id) else {
					break;
				};
				if let Some(pos) = self.stack.iter().position(|&n| n == index) {
					let branch_len = self.stack.len() - start;
					self.stack[pos..].rotate_right(branch_len);
					break;
				}
				self.stack.push(index);
				parent = self.windows[index].parent;
			}
		}
	}
}
