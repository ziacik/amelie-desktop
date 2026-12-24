use super::{Desktop, Mapped};
use amelie_actions::{Action, ActionError, Outcome};
use smithay::{
	backend::renderer::utils::with_renderer_surface_state,
	delegate_output, delegate_shm, delegate_xdg_shell,
	output::Mode,
	reexports::{
		wayland_protocols::xdg::shell::server::xdg_toplevel::State,
		wayland_server::protocol::{wl_buffer::WlBuffer, wl_seat::WlSeat, wl_surface::WlSurface},
	},
	utils::{Logical, Physical, Point, SERIAL_COUNTER, Serial, Size},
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

impl Desktop {
	pub fn resize(&mut self, size: Size<i32, Physical>) {
		if size.is_empty() {
			return;
		}
		if let Some(old) = self.output.current_mode() {
			self.output.delete_mode(old);
		}
		let mode = Mode {
			size,
			refresh: 60_000,
		};
		self.output.set_preferred(mode);
		self.output
			.change_current_state(Some(mode), None, None, None);
		self.size = size.to_logical(1);
		self.layout();
	}

	pub fn front_to_back(&self) -> impl Iterator<Item = &Mapped> {
		self.windows.iter().rev()
	}

	pub fn manual(&mut self, action: Action) -> Result<Outcome, ActionError> {
		let dispatcher = self.dispatcher.clone();
		dispatcher.manual(action, |action| self.execute(action))
	}

	fn execute(&mut self, action: Action) -> Result<Outcome, ActionError> {
		let Action::ActivateWindow { window } = action else {
			return Err(ActionError::UnknownAction);
		};
		let index = self
			.windows
			.iter()
			.position(|w| w.id == window && w.surface.alive())
			.ok_or(ActionError::StaleWindow)?;
		let keyboard = self.seat.get_keyboard().unwrap();
		if !self.focused || keyboard.is_grabbed() {
			return Err(ActionError::Denied);
		}
		let raised = index + 1 != self.windows.len();
		self.windows[index..].rotate_left(1);
		self.layout();
		let top = self.windows.last().unwrap();
		if top.id != window || keyboard.current_focus().as_ref() != Some(top.surface.wl_surface()) {
			return Err(ActionError::Denied);
		}
		Ok(Outcome::Activated { window, raised })
	}

	fn configure(&self, surface: &ToplevelSurface) {
		surface.with_pending_state(|state| {
			let mut size = self.size;
			if !state.states.contains(State::Maximized) {
				size.w = (size.w * 3 / 4).max(1);
				size.h = (size.h * 3 / 4).max(1);
			}
			state.size = Some(size);
		});
	}

	// Client-side decorations can extend above or to the left of the root buffer.
	pub fn origin(&self, window: &Mapped) -> Point<i32, Logical> {
		let offset = with_states(window.surface.wl_surface(), |states| {
			states
				.cached_state
				.get::<SurfaceCachedState>()
				.current()
				.geometry
				.map(|g| g.loc)
				.unwrap_or_default()
		});
		let mut origin = Point::default();
		if !window
			.surface
			.current_state()
			.states
			.contains(State::Maximized)
		{
			// Keep placement independent of stacking until interactive geometry (#11).
			let step = window.slot as i32;
			origin = (self.size.w * step / 16, self.size.h * step / 16).into();
		}
		origin - offset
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
		if self.windows.iter().any(|w| w.surface == window) {
			if !mapped {
				self.remove(&window);
			}
		} else if mapped {
			self.output.enter(surface);
			let slot = (0..=4)
				.find(|slot| self.windows.iter().all(|w| w.slot != *slot))
				.unwrap_or(self.windows.len() % 5);
			self.windows.push(Mapped {
				id: self.ids.window(),
				surface: window,
				slot,
			});
			self.cycle.clear();
			self.layout();
		} else if !window.is_initial_configure_sent() {
			self.configure(&window);
			window.send_configure();
		}
	}

	fn remove(&mut self, window: &ToplevelSurface) {
		let Some(index) = self.windows.iter().position(|w| &w.surface == window) else {
			return;
		};
		self.windows.remove(index);
		self.output.leave(window.wl_surface());
		self.cycle.clear();
		self.layout();
	}

	pub fn layout(&mut self) {
		let focus = self
			.windows
			.last()
			.filter(|_| self.focused)
			.map(|w| w.surface.wl_surface().clone());
		let keyboard = self.seat.get_keyboard().unwrap();
		if keyboard.current_focus() != focus {
			keyboard.set_focus(self, focus.clone(), SERIAL_COUNTER.next_serial());
		}
		for mapped in &self.windows {
			let window = &mapped.surface;
			self.configure(window);
			window.with_pending_state(|state| {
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
		surface.with_pending_state(|state| state.states.set(State::Maximized));
		self.configure(&surface);
		surface.send_configure();
	}
	fn unmaximize_request(&mut self, surface: ToplevelSurface) {
		surface.with_pending_state(|state| state.states.unset(State::Maximized));
		self.configure(&surface);
		surface.send_configure();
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
