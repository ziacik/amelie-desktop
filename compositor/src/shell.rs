use super::{
	Desktop, Mapped,
	geometry::{self, Extent, Placement, Rect},
};
use amelie_actions::{Action, ActionError, Outcome};
use smithay::{
	backend::renderer::utils::with_renderer_surface_state,
	delegate_output, delegate_shm, delegate_xdg_shell,
	reexports::{
		wayland_protocols::xdg::shell::server::xdg_toplevel::State,
		wayland_server::protocol::{wl_buffer::WlBuffer, wl_seat::WlSeat, wl_surface::WlSurface},
	},
	utils::{Logical, Point, SERIAL_COUNTER, Serial},
	wayland::{
		buffer::BufferHandler,
		compositor::with_states,
		output::OutputHandler,
		shell::xdg::{
			PopupSurface, PositionerState, SurfaceCachedState, ToplevelSurface, XdgShellHandler,
			XdgShellState,
		},
		shm::{ShmHandler, ShmState},
	},
};

fn hints(surface: &ToplevelSurface) -> SurfaceCachedState {
	with_states(surface.wl_surface(), |states| {
		*states.cached_state.get::<SurfaceCachedState>().current()
	})
}

impl Mapped {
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

	pub fn front_to_back(&self) -> impl Iterator<Item = &Mapped> {
		self.windows
			.iter()
			.rev()
			.filter(|w| !self.locked() && !self.showing_desktop && !w.minimized)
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
								.get::<smithay::wayland::shell::xdg::XdgToplevelSurfaceData>()?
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
			let target = self.screen(output).ok_or(ActionError::StaleOutput)?;
			let mapped = &self.windows[index];
			if mapped.output != Some(output) {
				let root = mapped.surface.wl_surface();
				if let Some(old) = mapped.output.and_then(|id| self.screen(id)) {
					old.output.leave(root);
				}
				target.output.enter(root);
				self.windows[index].output = Some(output);
				self.layout();
			}
			return Ok(Outcome::Moved { window, output });
		}
		if self.screens.is_empty() {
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

	fn configure_initial(&self, surface: &ToplevelSurface) {
		let Some(screen) = self.pointer_screen() else {
			return;
		};
		surface.with_pending_state(|state| {
			state.size = Some(if state.states.contains(State::Maximized) {
				screen.area.size
			} else {
				geometry::initial(screen.area.size, 0).size
			});
		});
	}

	// Client-side decorations can extend above or to the left of the root buffer.
	pub fn origin(&self, window: &Mapped) -> Point<i32, Logical> {
		let offset = hints(&window.surface)
			.geometry
			.map(|g| g.loc)
			.unwrap_or_default();
		let area = self.area(window);
		window.bounds(area.size).loc + area.loc - offset
	}

	pub fn maximize(&mut self, surface: ToplevelSurface, enabled: bool) {
		if let Some(w) = self.windows.iter_mut().find(|w| w.surface == surface) {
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
			self.configure_initial(&surface);
		}
		surface.send_configure();
	}

	pub fn minimize(&mut self, surface: ToplevelSurface) {
		if let Some(w) = self.windows.iter_mut().find(|w| w.surface == surface) {
			w.minimized = true;
			self.cycle.clear();
			self.layout();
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
		if let Some(w) = self.windows.iter().find(|w| w.surface == window) {
			if !mapped {
				self.remove(&window);
			} else {
				// A client may change its size limits on any commit.
				let Some(screen) = w.output.and_then(|id| self.screen(id)) else {
					return;
				};
				let size = w.bounds(screen.area.size).size;
				window.with_pending_state(|state| state.size = Some(size));
				window.send_pending_configure();
			}
		} else if mapped {
			let screen = self.pointer_screen();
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
			let placement = if window.current_state().states.contains(State::Maximized) {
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
					output,
					placement,
					floating: geometry::initial(size, slot),
					minimized: false,
					id: self.ids.window(),
					surface: window,
					slot,
				},
			);
			self.cycle.clear();
			self.layout();
		} else if !window.is_initial_configure_sent() {
			self.configure_initial(&window);
			window.send_configure();
		}
	}

	fn remove(&mut self, window: &ToplevelSurface) {
		let Some(index) = self.windows.iter().position(|w| &w.surface == window) else {
			return;
		};
		let removed = self.windows.remove(index);
		if let Some(screen) = removed.output.and_then(|id| self.screen(id)) {
			screen.output.leave(window.wl_surface());
		}
		self.cycle.clear();
		self.layout();
	}

	pub fn layout(&mut self) {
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
		if keyboard.current_focus() != focus {
			keyboard.set_focus(self, focus.clone(), SERIAL_COUNTER.next_serial());
		}
		for mapped in &self.windows {
			let window = &mapped.surface;
			let Some(screen) = mapped.output.and_then(|id| self.screen(id)) else {
				continue;
			};
			let bounds = mapped.bounds(screen.area.size);
			window.with_pending_state(|state| {
				state.size = Some(bounds.size);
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
			window.send_pending_configure();
		}
		self.refresh_pointer();
		self.redraw = true;
	}
}

impl XdgShellHandler for Desktop {
	fn xdg_shell_state(&mut self) -> &mut XdgShellState {
		&mut self.shell
	}
	fn maximize_request(&mut self, surface: ToplevelSurface) {
		self.maximize(surface, true);
	}
	fn unmaximize_request(&mut self, surface: ToplevelSurface) {
		self.maximize(surface, false);
	}
	fn minimize_request(&mut self, surface: ToplevelSurface) {
		self.minimize(surface);
	}
	fn new_toplevel(&mut self, _: ToplevelSurface) {}
	fn toplevel_destroyed(&mut self, window: ToplevelSurface) {
		self.remove(&window);
	}
	fn new_popup(&mut self, popup: PopupSurface, _: PositionerState) {
		popup.send_popup_done();
	}
	fn grab(&mut self, _: PopupSurface, _: WlSeat, _: Serial) {}
	fn reposition_request(&mut self, _: PopupSurface, _: PositionerState, _: u32) {}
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
