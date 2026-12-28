use super::{
	Desktop, Mapped, Screen,
	geometry::{self, Extent, Placement, Rect, ResizeEdge},
	input::Operation,
};
use amelie_actions::{Action, ActionError, Outcome, OutputId};
use smithay::{
	backend::renderer::utils::with_renderer_surface_state,
	delegate_output, delegate_shm, delegate_xdg_shell,
	reexports::{
		wayland_protocols::xdg::shell::server::xdg_toplevel::State,
		wayland_server::protocol::{
			wl_buffer::WlBuffer, wl_output::WlOutput, wl_seat::WlSeat, wl_surface::WlSurface,
		},
	},
	utils::{Logical, Point, SERIAL_COUNTER, Serial},
	wayland::{
		buffer::BufferHandler,
		compositor::with_states,
		output::OutputHandler,
		shell::xdg::{
			PopupSurface, PositionerState, SurfaceCachedState, ToplevelState, ToplevelSurface,
			XdgShellHandler, XdgShellState, XdgToplevelSurfaceData,
		},
		shm::{ShmHandler, ShmState},
	},
};

pub struct Resize {
	pub edge: ResizeEdge,
	pub finished: Option<Serial>,
}

pub(super) fn hints(surface: &ToplevelSurface) -> SurfaceCachedState {
	with_states(surface.wl_surface(), |states| {
		*states.cached_state.get::<SurfaceCachedState>().current()
	})
}

fn committed_geometry(surface: &ToplevelSurface) -> Rect {
	hints(surface).geometry.unwrap_or_else(|| {
		let bbox = smithay::desktop::utils::bbox_from_surface_tree(surface.wl_surface(), (0, 0));
		Rect::from_size(bbox.size)
	})
}

impl Mapped {
	pub fn committed_bounds(&self, area: Extent) -> Rect {
		let bounds = self.bounds(area);
		let size = self.committed_geometry.size;
		if size.is_empty() {
			return bounds;
		}
		if let Some(resize) = &self.resize {
			geometry::anchored(bounds, resize.edge, size)
		} else {
			// A client restoring from maximized can choose a larger floating
			// size. Keep it reachable without overwriting the saved rectangle.
			let mut loc = bounds.loc;
			if self.placement == Placement::Floating {
				loc.x = loc.x.min((area.w - size.w).max(0));
				loc.y = loc.y.min((area.h - size.h).max(0));
			}
			Rect::new(loc, size)
		}
	}

	pub fn bounds(&self, area: Extent) -> Rect {
		self.bounds_for(self.placement, area)
	}
	pub fn bounds_for(&self, placement: Placement, area: Extent) -> Rect {
		placement.bounds(self.floating, area, hints(&self.surface))
	}
}

impl Desktop {
	pub fn area(&self, window: &Mapped) -> Rect {
		window
			.output
			.and_then(|id| self.screen(id))
			.map(|s| s.area)
			.unwrap_or_default()
	}

	pub(super) fn visible(&self, w: &Mapped) -> bool {
		!self.locked() && !self.showing_desktop && !w.minimized
	}

	pub fn front_to_back(&self) -> impl Iterator<Item = &Mapped> {
		self.windows.iter().rev().filter(|w| self.visible(w))
	}

	pub fn manual(&mut self, action: Action) -> Result<Outcome, ActionError> {
		let dispatcher = self.dispatcher.clone();
		dispatcher.manual(action, |action| self.execute(action))
	}

	pub(super) fn execute(&mut self, action: Action) -> Result<Outcome, ActionError> {
		if self.locked() {
			return Err(ActionError::Denied);
		}
		let window = match action {
			Action::ActivateWindow { window } | Action::MoveWindowToOutput { window, .. } => window,
			Action::ListWindows => {
				let windows = self
					.windows
					.iter()
					.rev()
					.filter(|w| w.surface.alive())
					.filter_map(|w| {
						let output = w.output?;
						with_states(w.surface.wl_surface(), |states| {
							let attributes = states
								.data_map
								.get::<XdgToplevelSurfaceData>()?
								.lock()
								.ok()?;
							Some(amelie_actions::Window {
								id: w.id,
								output,
								app_id: attributes.app_id.clone(),
								title: attributes.title.clone(),
							})
						})
					})
					.collect();
				return Ok(Outcome::Windows(windows));
			}
		};
		let index = self
			.windows
			.iter()
			.position(|w| w.id == window && w.surface.alive())
			.ok_or(ActionError::StaleWindow)?;
		let keyboard = self.seat.get_keyboard().unwrap();
		if !self.focused || self.exclusive.is_some() || keyboard.is_grabbed() {
			return Err(ActionError::Denied);
		}
		if let Action::MoveWindowToOutput { output, .. } = action {
			self.screen(output).ok_or(ActionError::StaleOutput)?;
			if self.windows[index].output != Some(output) {
				// A deliberate desktop move supersedes the client's preferred display.
				self.windows[index]
					.surface
					.with_pending_state(|state| state.fullscreen_output = None);
				self.windows[index].restore_output = None;
				self.move_to_output(index, output);
				self.layout();
			}
			return Ok(Outcome::Moved { window, output });
		}
		if self.screens.is_empty() || self.modal_target(window) != window {
			return Err(ActionError::Denied);
		}
		let raised = self.windows[index].minimized || index + 1 != self.windows.len();
		self.showing_desktop = false;
		self.windows[index].minimized = false;
		self.windows[index..].rotate_left(1);
		self.layout();
		let top = self.windows.last().unwrap();
		if top.id != window || keyboard.current_focus().as_ref() != Some(top.surface.wl_surface()) {
			return Err(ActionError::Denied);
		}
		Ok(Outcome::Activated { window, raised })
	}

	pub(super) fn move_to_output(&mut self, index: usize, output: OutputId) {
		// Moving a parent also carries its descendants. A deliberate move of
		// the dialog alone leaves the parent where the user placed it.
		let mut pending = vec![index];
		while let Some(i) = pending.pop() {
			let mapped = &self.windows[i];
			pending.extend(
				self.windows
					.iter()
					.enumerate()
					.filter_map(|(j, w)| (w.parent == Some(mapped.id)).then_some(j)),
			);
			if mapped.output == Some(output) {
				continue;
			}
			let root = mapped.surface.wl_surface();
			if let Some(old) = mapped.output.and_then(|id| self.screen(id)) {
				old.output.leave(root);
			}
			self.screen(output).unwrap().output.enter(root);
			self.windows[i].output = Some(output);
		}
	}

	fn target_screen(&self, state: &ToplevelState, window: Option<&Mapped>) -> Option<&Screen> {
		let preferred = if state.states.contains(State::Fullscreen) {
			state.fullscreen_output.as_ref().and_then(|output| {
				self.screens
					.iter()
					.find(|screen| screen.output.owns(output))
			})
		} else {
			window
				.and_then(|w| w.restore_output)
				.and_then(|id| self.screen(id))
		};
		preferred
			.or_else(|| window.and_then(|w| w.output).and_then(|id| self.screen(id)))
			.or_else(|| self.pointer_screen())
	}

	fn configure_size(&self, surface: &ToplevelSurface, window: Option<&Mapped>) {
		// Read client hints before Smithay locks the surface for the pending state.
		let limits = hints(surface);
		let dialog = window.is_none() && self.mapped_parent(surface).is_some();
		surface.with_pending_state(|state| {
			let Some(screen) = self.target_screen(state, window) else {
				return;
			};
			if dialog
				&& !state.states.contains(State::Fullscreen)
				&& !state.states.contains(State::Maximized)
			{
				// Let the toolkit choose a natural size before centering the first buffer.
				state.size = None;
				return;
			}
			state.size = Some(if state.states.contains(State::Fullscreen) {
				screen.rect.size
			} else if let Some(w) = window {
				w.placement
					.bounds(w.floating, screen.area.size, limits)
					.size
			} else if state.states.contains(State::Maximized) {
				screen.area.size
			} else {
				geometry::initial(screen.area.size, 0).size
			});
		});
	}

	fn fullscreen(&mut self, surface: ToplevelSurface, enabled: bool, output: Option<WlOutput>) {
		surface.with_pending_state(|state| {
			if enabled {
				state.states.set(State::Fullscreen);
			} else {
				state.states.unset(State::Fullscreen);
			}
			state.fullscreen_output = output;
		});
		// Before the first empty commit, fold the request into the initial configure.
		if surface.is_initial_configure_sent() {
			let window = self.windows.iter().find(|w| w.surface == surface);
			self.configure_size(&surface, window);
			// Even an unchanged or repeated request requires a configure.
			surface.send_configure();
		}
	}

	// Client-side decorations can extend above or to the left of the root buffer.
	pub fn origin(&self, window: &Mapped) -> Point<i32, Logical> {
		if window.fullscreen
			&& let Some(screen) = window.output.and_then(|id| self.screen(id))
		{
			let rect = hints(&window.surface).geometry.unwrap_or_else(|| {
				smithay::desktop::utils::bbox_from_surface_tree(window.surface.wl_surface(), (0, 0))
			});
			let gap = screen.rect.size - rect.size;
			return screen.rect.loc + Point::from((gap.w / 2, gap.h / 2)) - rect.loc;
		}
		let area = self.area(window);
		window.committed_bounds(area.size).loc + area.loc - window.committed_geometry.loc
	}

	pub fn maximize(&mut self, surface: ToplevelSurface, enabled: bool) {
		if let Some(w) = self.windows.iter_mut().find(|w| w.surface == surface) {
			w.resize = None;
			w.placement = if enabled {
				Placement::Maximized
			} else {
				Placement::Floating
			};
			self.layout();
		} else {
			surface.with_pending_state(|state| {
				if enabled {
					state.states.set(State::Maximized);
				} else {
					state.states.unset(State::Maximized);
				}
			});
			self.configure_size(&surface, None);
		}
		surface.send_configure();
	}

	pub fn minimize(&mut self, surface: ToplevelSurface) {
		if let Some(w) = self.windows.iter_mut().find(|w| w.surface == surface) {
			// Hiding just the modal dialog would leave its parent unusable.
			if w.modal && w.parent.is_some() {
				return;
			}
			w.minimized = true;
			self.cancel_switch();
			self.layout();
		}
	}

	fn commit_fullscreen(&mut self, index: usize, state: &ToplevelState) {
		let fullscreen = state.states.contains(State::Fullscreen);
		// Keep drawing and targeting the old surface until the client commits
		// the acknowledged configure, including on a cross-output transition.
		let w = &self.windows[index];
		let output = self.target_screen(state, Some(w)).map(|s| s.id);
		let moved = output != w.output;
		let changed = fullscreen != w.fullscreen;
		if changed {
			self.windows[index].restore_output = if fullscreen { w.output } else { None };
			self.windows[index].fullscreen = fullscreen;
		}
		if moved && let Some(output) = output {
			self.move_to_output(index, output);
		}
		if changed || moved {
			self.windows[index].resize = None;
			if self
				.drag
				.as_ref()
				.is_some_and(|drag| drag.id == self.windows[index].id)
			{
				self.drag = None;
				self.layout();
				return;
			}
			self.refresh_pointer();
		}
	}

	// The release can precede both the last interactive buffer and the
	// final non-resizing configure. Keep the anchor through both commits.
	fn commit_resize(&mut self, index: usize) {
		let w = &self.windows[index];
		let Some(end) = w.resize.as_ref().and_then(|r| r.finished) else {
			return;
		};
		let serial = with_states(w.surface.wl_surface(), |states| {
			states
				.data_map
				.get::<XdgToplevelSurfaceData>()
				.unwrap()
				.lock()
				.unwrap()
				.current_serial
		});
		if serial.is_some_and(|s| s >= end) {
			let actual = w.committed_bounds(self.area(w).size);
			// Keep the requested floating size for cell-based clients unless
			// rounding also moved the origin and we must preserve the far edge.
			if actual.loc != w.floating.loc {
				self.windows[index].floating = actual;
			}
			self.windows[index].resize = None;
		}
	}

	pub fn committed(&mut self, surface: &WlSurface) {
		let Some(window) = self
			.shell
			.toplevel_surfaces()
			.iter()
			.find(|w| w.wl_surface() == surface)
			.cloned()
		else {
			return;
		};
		let mapped =
			with_renderer_surface_state(surface, |state| state.buffer().is_some()).unwrap_or(false);
		let state = window.current_state();
		if let Some(index) = self.windows.iter().position(|w| w.surface == window) {
			if !mapped {
				self.remove(&window);
				return;
			}
			let geometry = committed_geometry(&window);
			let changed = self.windows[index].committed_geometry != geometry;
			self.windows[index].committed_geometry = geometry;
			self.commit_fullscreen(index, &state);
			self.commit_resize(index);
			if changed {
				self.refresh_pointer();
			}
			// Size limits can change while a newer configure is still in flight.
			self.configure_size(&window, Some(&self.windows[index]));
			window.send_pending_configure();
		} else if mapped {
			let parent = self.mapped_parent(&window);
			let screen = parent
				.and_then(|w| self.screen(w.output?))
				.or_else(|| self.target_screen(&state, None));
			let parent = parent.map(|w| w.id);
			if let Some(screen) = screen {
				screen.output.enter(surface);
			}
			let output = screen.map(|s| s.id);
			let size = screen.map(|s| s.area.size).unwrap_or((960, 600).into());
			let slot = (0..=4)
				.find(|slot| {
					self.windows
						.iter()
						.all(|w| w.output != output || w.slot != *slot)
				})
				.unwrap_or(self.windows.len() % 5);
			let placement = if state.states.contains(State::Maximized) {
				Placement::Maximized
			} else {
				Placement::Floating
			};
			// An application opening behind the lock must not steal the return focus.
			let index = if self.locked() {
				self.windows
					.iter()
					.rposition(|w| !w.minimized)
					.unwrap_or(self.windows.len())
			} else {
				self.showing_desktop = false;
				self.windows.len()
			};
			self.windows.insert(
				index,
				Mapped {
					parent,
					modal: super::dialogs::modal(&window),
					output,
					placement,
					fullscreen: state.states.contains(State::Fullscreen),
					restore_output: None,
					floating: geometry::initial(size, slot),
					committed_geometry: committed_geometry(&window),
					resize: None,
					minimized: false,
					id: self.ids.window(),
					surface: window,
					slot,
				},
			);
			self.place_dialog(index);
			self.cancel_switch();
			self.layout();
		} else if !window.is_initial_configure_sent() {
			self.configure_size(&window, None);
			window.send_configure();
		}
	}

	fn remove(&mut self, window: &ToplevelSurface) {
		let Some(index) = self.windows.iter().position(|w| &w.surface == window) else {
			return;
		};
		self.dismiss_popups(window.wl_surface());
		let was_active = self
			.front_to_back()
			.next()
			.is_some_and(|w| &w.surface == window);
		let removed = self.windows.remove(index);
		self.detach_dialogs(&removed, was_active);
		if let Some(screen) = removed.output.and_then(|id| self.screen(id)) {
			screen.output.leave(window.wl_surface());
		}
		self.cancel_switch();
		self.layout();
	}

	pub fn layout(&mut self) {
		self.arrange_dialogs();
		self.publish_title();
		let active = self.front_to_back().next().map(|w| w.id);
		if self
			.drag
			.as_ref()
			.is_some_and(|d| Some(d.id) != active || !self.focused)
		{
			self.drag = None;
		}
		let focus = if !self.focused || self.screens.is_empty() {
			None
		} else if self.locked() {
			self.lock_keyboard_focus()
		} else {
			self.exclusive.clone().or_else(|| {
				self.front_to_back()
					.next()
					.map(|w| w.surface.wl_surface().clone())
			})
		};
		let keyboard = self.seat.get_keyboard().unwrap();
		let target = self.popup_focus(focus.as_ref()).or_else(|| focus.clone());
		if keyboard.current_focus() != target {
			self.cancel_switch();
			keyboard.set_focus(self, target, SERIAL_COUNTER.next_serial());
		}
		for index in 0..self.windows.len() {
			let mapped = &self.windows[index];
			let resizing = self
				.drag
				.as_ref()
				.is_some_and(|drag| drag.resizing(mapped.id));
			let window = &mapped.surface;
			self.configure_size(window, Some(mapped));
			window.with_pending_state(|state| {
				if resizing {
					state.states.set(State::Resizing);
				} else {
					state.states.unset(State::Resizing);
				}
				// Without a tiled edge, terminals may round the preview to a cell grid.
				for (placement, edge) in [
					(Placement::Left, State::TiledLeft),
					(Placement::Right, State::TiledRight),
					(Placement::Top, State::TiledTop),
					(Placement::Bottom, State::TiledBottom),
				] {
					if mapped.placement == placement {
						state.states.set(edge);
					} else {
						state.states.unset(edge);
					}
				}
				if mapped.placement == Placement::Maximized {
					state.states.set(State::Maximized);
				} else {
					state.states.unset(State::Maximized);
				}
				if Some(window.wl_surface()) == focus.as_ref() {
					state.states.set(State::Activated);
				} else {
					state.states.unset(State::Activated);
				}
			});
			let serial = window.send_pending_configure();
			if !resizing
				&& let Some(resize) = &mut self.windows[index].resize
				&& resize.finished.is_none()
			{
				resize.finished = serial;
			}
		}
		self.arrange_popups();
		self.refresh_pointer();
		self.redraw = true;
	}
}

impl XdgShellHandler for Desktop {
	fn xdg_shell_state(&mut self) -> &mut XdgShellState {
		&mut self.shell
	}
	fn move_request(&mut self, surface: ToplevelSurface, seat: WlSeat, serial: Serial) {
		self.client_drag(surface, seat, serial, Operation::Move);
	}
	fn resize_request(
		&mut self,
		surface: ToplevelSurface,
		seat: WlSeat,
		serial: Serial,
		edges: ResizeEdge,
	) {
		if edges != ResizeEdge::None {
			self.client_drag(surface, seat, serial, Operation::Resize(edges));
		}
	}
	fn maximize_request(&mut self, surface: ToplevelSurface) {
		self.maximize(surface, true);
	}
	fn unmaximize_request(&mut self, surface: ToplevelSurface) {
		self.maximize(surface, false);
	}
	fn fullscreen_request(&mut self, surface: ToplevelSurface, output: Option<WlOutput>) {
		self.fullscreen(surface, true, output);
	}
	fn unfullscreen_request(&mut self, surface: ToplevelSurface) {
		self.fullscreen(surface, false, None);
	}
	fn minimize_request(&mut self, surface: ToplevelSurface) {
		self.minimize(surface);
	}
	fn new_toplevel(&mut self, _: ToplevelSurface) {}
	fn title_changed(&mut self, _: ToplevelSurface) {
		self.publish_title();
	}
	fn app_id_changed(&mut self, _: ToplevelSurface) {
		self.publish_title();
	}
	fn parent_changed(&mut self, surface: ToplevelSurface) {
		self.reparent(surface);
	}
	fn toplevel_destroyed(&mut self, window: ToplevelSurface) {
		self.remove(&window);
	}
	fn new_popup(&mut self, popup: PopupSurface, _: PositionerState) {
		self.track_popup(popup);
	}
	fn grab(&mut self, popup: PopupSurface, seat: WlSeat, serial: Serial) {
		self.grab_popup(popup, seat, serial);
	}
	fn reposition_request(&mut self, popup: PopupSurface, positioner: PositionerState, token: u32) {
		self.position_popup(&popup, Some((positioner, token)));
	}
	fn popup_destroyed(&mut self, _: PopupSurface) {
		self.remove_popup();
	}
}
impl OutputHandler for Desktop {}
impl ShmHandler for Desktop {
	fn shm_state(&self) -> &ShmState {
		&self.shm
	}
}
impl BufferHandler for Desktop {
	fn buffer_destroyed(&mut self, _: &WlBuffer) {}
}
delegate_output!(Desktop);
delegate_shm!(Desktop);
delegate_xdg_shell!(Desktop);
