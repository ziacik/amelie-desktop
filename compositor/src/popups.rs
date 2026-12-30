use super::{Desktop, Mapped, geometry::Position};
use smithay::{
	backend::renderer::utils::with_renderer_surface_state,
	desktop::{
		PopupGrab, PopupKeyboardGrab, PopupKind, PopupManager, PopupPointerGrab,
		PopupUngrabStrategy, find_popup_root_surface, get_popup_toplevel_coords,
	},
	input::pointer::Focus,
	output::Output,
	reexports::wayland_server::{
		Resource,
		protocol::{wl_seat::WlSeat, wl_surface::WlSurface},
	},
	utils::{SERIAL_COUNTER, Serial},
	wayland::{
		compositor::{get_parent, get_role, with_states},
		shell::xdg::{
			PopupSurface, PositionerState, SurfaceCachedState, XDG_POPUP_ROLE, XDG_TOPLEVEL_ROLE,
		},
	},
};

#[derive(Default)]
pub(super) struct Popups {
	manager: PopupManager,
	mapped: Vec<MappedPopup>,
	grab: Option<PopupGrab<Desktop>>,
	press: Option<(Serial, WlSurface)>,
	release: Option<(Serial, WlSurface)>,
}

#[derive(PartialEq)]
struct MappedPopup {
	surface: WlSurface,
	output: Output,
	window: amelie_actions::WindowId,
	offset: Position,
}

impl Popups {
	pub fn clear_input(&mut self) {
		self.press = None;
		self.release = None;
	}

	fn valid_serial(&self, root: &WlSurface, serial: Serial) -> bool {
		// Submenus can reuse the event that opened their parent.
		if self.grab.as_ref().is_some_and(|g| g.serial() == serial) {
			return true;
		}
		self.press.iter().chain(&self.release).any(|(s, focus)| {
			*s == serial && focus.is_alive() && focus.id().same_client_as(&root.id())
		})
	}

	// A client can request its grab after the matching release was dispatched.
	pub fn record_input(&mut self, serial: Serial, focus: Option<WlSurface>, pressed: bool) {
		let event = focus.map(|s| (serial, s));
		if pressed {
			self.press = event;
			self.release = None;
		} else {
			self.release = event;
		}
	}
}

fn geometry_offset(surface: &WlSurface) -> Position {
	with_states(surface, |states| {
		states
			.cached_state
			.get::<SurfaceCachedState>()
			.current()
			.geometry
			.map(|g| g.loc)
			.unwrap_or_default()
	})
}

impl Desktop {
	pub fn popup_owner(&self, surface: &WlSurface) -> Option<&Mapped> {
		let root = self
			.popups
			.manager
			.find_popup(surface)
			.and_then(|kind| find_popup_root_surface(&kind).ok());
		self.windows
			.iter()
			.find(|w| w.surface.wl_surface() == root.as_ref().unwrap_or(surface))
	}

	pub fn window_scene<'a>(
		&'a self,
		w: &'a Mapped,
	) -> impl Iterator<Item = (&'a WlSurface, Position)> {
		let origin = self.origin(w);
		self.popups
			.mapped
			.iter()
			.rev()
			.filter(move |popup| popup.window == w.id)
			.map(move |popup| (&popup.surface, origin + popup.offset))
			.chain(std::iter::once((w.surface.wl_surface(), origin)))
	}

	// Rebuild only on layout or popup changes. Smithay supplies committed
	// offsets through the entire tree. Siblings stack in creation order.
	pub fn arrange_popups(&mut self) -> bool {
		let mut mapped = Vec::new();
		for popup in self.shell.popup_surfaces() {
			let surface = popup.wl_surface();
			if !with_renderer_surface_state(surface, |s| s.buffer().is_some()).unwrap_or(false) {
				continue;
			}
			let Ok(root) = find_popup_root_surface(&PopupKind::Xdg(popup.clone())) else {
				continue;
			};
			let Some(w) = self
				.windows
				.iter()
				.find(|w| w.surface.wl_surface() == &root)
			else {
				continue;
			};
			let Some(screen) = w.output.and_then(|id| self.screen(id)) else {
				continue;
			};
			let Some((kind, offset)) = PopupManager::popups_for_surface(&root)
				.find(|(kind, _)| kind.wl_surface() == surface)
			else {
				continue;
			};
			self.position_popup(popup, None);
			mapped.push(MappedPopup {
				surface: surface.clone(),
				output: screen.output.clone(),
				window: w.id,
				offset: geometry_offset(&root) + offset - kind.geometry().loc,
			});
		}
		if mapped == self.popups.mapped {
			return false;
		}
		for old in &self.popups.mapped {
			if !mapped
				.iter()
				.any(|p| p.surface == old.surface && p.output == old.output)
			{
				old.output.leave(&old.surface);
			}
		}
		for popup in &mapped {
			popup.output.enter(&popup.surface);
		}
		self.popups.mapped = mapped;
		true
	}

	pub fn remove_popup(&mut self) {
		self.popups.manager.cleanup();
		self.layout();
	}

	pub fn track_popup(&mut self, popup: PopupSurface) {
		let kind = PopupKind::Xdg(popup.clone());
		if popup
			.get_parent_surface()
			.is_none_or(|parent| self.popup_owner(&parent).is_none())
			|| self.popups.manager.track_popup(kind).is_err()
		{
			popup.send_popup_done();
		}
	}

	pub fn position_popup(&self, popup: &PopupSurface, reposition: Option<(PositionerState, u32)>) {
		if reposition.is_none()
			&& popup.is_initial_configure_sent()
			&& !popup.with_pending_state(|s| s.positioner.reactive)
		{
			return;
		}
		let Some(w) = self.popup_owner(popup.wl_surface()) else {
			return;
		};
		let Some(screen) = w.output.and_then(|id| self.screen(id)) else {
			return;
		};
		let mut target = if w.fullscreen {
			screen.rect
		} else {
			screen.area
		};
		target.loc -= self.origin(w)
			+ geometry_offset(w.surface.wl_surface())
			+ get_popup_toplevel_coords(&PopupKind::Xdg(popup.clone()));
		popup.with_pending_state(|state| {
			if let Some((positioner, _)) = reposition {
				state.positioner = positioner;
			}
			state.geometry = state.positioner.get_unconstrained_geometry(target);
		});
		if let Some((_, token)) = reposition {
			popup.send_repositioned(token);
		} else {
			let _ = popup.send_pending_configure();
		}
	}

	pub fn commit_popup(&mut self, surface: &WlSurface) {
		if self.shell.popup_surfaces().is_empty() {
			return;
		}
		match get_role(surface) {
			Some(XDG_TOPLEVEL_ROLE) => {
				// The parent may have committed a new decoration inset or output.
				if self.arrange_popups() {
					self.refresh_pointer();
				}
				return;
			}
			Some(XDG_POPUP_ROLE) => {}
			_ => return,
		}
		let Some(PopupKind::Xdg(popup)) = self.popups.manager.find_popup(surface) else {
			return;
		};
		if with_renderer_surface_state(surface, |s| s.buffer().is_some()).unwrap_or(false) {
			if self.arrange_popups() {
				self.refresh_pointer();
			}
		} else if self.popups.mapped.iter().any(|p| &p.surface == surface) {
			if let Some(grab) = &mut self.popups.grab
				&& grab.current_grab().as_ref() == Some(surface)
			{
				grab.ungrab(PopupUngrabStrategy::Topmost);
			}
			self.layout();
		} else if !popup.is_initial_configure_sent() {
			self.position_popup(&popup, None);
		}
	}

	pub fn grab_popup(&mut self, popup: PopupSurface, seat: WlSeat, serial: Serial) {
		let Some(kind) = self.popups.manager.find_popup(popup.wl_surface()) else {
			return;
		};
		let Ok(root) = find_popup_root_surface(&kind) else {
			return;
		};
		let pointer = self.seat.get_pointer().unwrap();
		let keyboard = self.seat.get_keyboard().unwrap();
		if !self.seat.owns(&seat)
			|| self.drag.is_some()
			|| !self.popups.valid_serial(&root, serial)
			|| self.locked()
			|| self.authorizing()
			|| !self.focused
			|| self.exclusive.is_some()
			|| self
				.front_to_back()
				.next()
				.is_none_or(|w| w.surface.wl_surface() != &root)
			|| keyboard.current_focus() != popup.get_parent_surface()
			|| (self.popups.grab.is_none()
				&& (keyboard.is_grabbed() || (pointer.is_grabbed() && !pointer.has_grab(serial))))
		{
			let _ = PopupManager::dismiss_popup(&root, &kind);
			return;
		}
		let Ok(grab) = self
			.popups
			.manager
			.grab_popup(root, kind, &self.seat, serial)
		else {
			return;
		};
		// Replacing a Smithay pointer grab also releases its keyboard grab.
		// Avoid a spurious keyboard enter on the toplevel between submenus.
		if self.popups.grab.is_some() {
			keyboard.unset_grab(self);
		}
		pointer.set_grab(self, PopupPointerGrab::new(&grab), serial, Focus::Keep);
		keyboard.set_grab(self, PopupKeyboardGrab::new(&grab), serial);
		self.cancel_switch();
		keyboard.set_focus(self, grab.current_grab(), SERIAL_COUNTER.next_serial());
		self.popups.grab = Some(grab);
	}

	pub fn popup_focus(&mut self, focus: Option<&WlSurface>) -> Option<WlSurface> {
		let grab = self.popups.grab.as_ref()?;
		if !grab.has_ended()
			&& grab.keyboard_grab_start_data().focus.as_ref() == focus
			&& grab.current_grab().as_ref() != focus
		{
			return grab.current_grab();
		}
		self.end_popup_grab();
		None
	}

	fn end_popup_grab(&mut self) {
		let Some(mut grab) = self.popups.grab.take() else {
			return;
		};
		grab.ungrab(PopupUngrabStrategy::All);
		let pointer = self.seat.get_pointer().unwrap();
		if pointer.has_grab(grab.serial()) {
			pointer.unset_grab(
				self,
				SERIAL_COUNTER.next_serial(),
				self.clock.now().as_millis(),
			);
		}
		let keyboard = self.seat.get_keyboard().unwrap();
		if keyboard.has_grab(grab.serial()) {
			keyboard.unset_grab(self);
		}
	}

	pub fn dismiss_outside_popup(&mut self) {
		if self.popups.grab.is_none() {
			return;
		}
		if let Some(mut surface) = self.seat.get_pointer().unwrap().current_focus() {
			while let Some(parent) = get_parent(&surface) {
				surface = parent;
			}
			if self.popups.mapped.iter().any(|p| p.surface == surface) {
				return;
			}
		}
		self.end_popup_grab();
		self.layout();
	}

	pub fn dismiss_popups(&mut self, root: &WlSurface) {
		if self
			.popups
			.grab
			.as_ref()
			.is_some_and(|g| g.keyboard_grab_start_data().focus.as_ref() == Some(root))
		{
			self.end_popup_grab();
		}
		for (popup, _) in PopupManager::popups_for_surface(root) {
			let _ = PopupManager::dismiss_popup(root, &popup);
		}
	}
}
