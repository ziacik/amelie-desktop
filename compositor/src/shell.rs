use super::Desktop;
use smithay::{
	backend::renderer::utils::with_renderer_surface_state,
	delegate_output, delegate_shm, delegate_xdg_shell,
	output::Mode,
	reexports::{
		wayland_protocols::xdg::shell::server::xdg_toplevel::State,
		wayland_server::protocol::{wl_buffer::WlBuffer, wl_seat::WlSeat, wl_surface::WlSurface},
	},
	utils::{Logical, Physical, Point, Rectangle, SERIAL_COUNTER, Serial, Size},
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

	// Temporary non-overlapping layout until floating windows (#10, #11).
	fn slot(&self, index: usize) -> Rectangle<i32, Logical> {
		let edge = |i| (i * self.size.w as usize / self.windows.len()) as i32;
		let x = edge(index);
		Rectangle::new(
			(x, 0).into(),
			((edge(index + 1) - x).max(1), self.size.h).into(),
		)
	}

	// Client-side decorations can extend above or to the left of the root buffer.
	pub fn origin(&self, index: usize) -> Point<i32, Logical> {
		let offset = with_states(self.windows[index].wl_surface(), |states| {
			states
				.cached_state
				.get::<SurfaceCachedState>()
				.current()
				.geometry
				.map(|g| g.loc)
				.unwrap_or_default()
		});
		self.slot(index).loc - offset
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
		if self.windows.contains(&window) {
			if !mapped {
				self.remove(&window);
			}
		} else if mapped {
			self.output.enter(surface);
			self.windows.push(window);
			self.active = Some(surface.clone());
			self.layout();
		} else if !window.is_initial_configure_sent() {
			window.with_pending_state(|state| {
				state.size = Some(self.size);
				state.states.set(State::Maximized);
			});
			window.send_configure();
		}
	}

	fn remove(&mut self, window: &ToplevelSurface) {
		let Some(index) = self.windows.iter().position(|w| w == window) else {
			return;
		};
		self.windows.remove(index);
		self.output.leave(window.wl_surface());
		if self.active.as_ref() == Some(window.wl_surface()) {
			self.active = self.windows.last().map(|w| w.wl_surface().clone());
		}
		self.layout();
	}

	pub fn layout(&mut self) {
		let focus = self.active.clone().filter(|_| self.focused);
		let keyboard = self.seat.get_keyboard().unwrap();
		if keyboard.current_focus() != focus {
			keyboard.set_focus(self, focus.clone(), SERIAL_COUNTER.next_serial());
		}
		for (index, window) in self.windows.iter().enumerate() {
			window.with_pending_state(|state| {
				state.size = Some(self.slot(index).size);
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
