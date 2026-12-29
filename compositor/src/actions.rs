//! Resolve live handles and apply the same policy for input and reviewed actions.
use super::{Desktop, Mapped, geometry::Placement};
use amelie_actions::{Action, ActionError, Outcome, Output, OutputId, Side, Window, WindowId};
use smithay::wayland::{compositor::with_states, shell::xdg::XdgToplevelSurfaceData};

impl Desktop {
	pub fn manual(&mut self, action: Action) -> Result<Outcome, ActionError> {
		let dispatcher = self.dispatcher.clone();
		dispatcher.manual(action, |action| self.execute(action))
	}

	pub(super) fn execute(&mut self, action: Action) -> Result<Outcome, ActionError> {
		if self.locked() {
			return Err(ActionError::Denied);
		}
		match action {
			// XDG discovery and GIO belong to the launcher process.
			Action::ListApps | Action::LaunchApp { .. } => Err(ActionError::UnknownAction),
			Action::ListWindows => Ok(Outcome::Windows(
				self.windows.iter().rev().filter_map(snapshot).collect(),
			)),
			Action::ListOutputs => Ok(Outcome::Outputs(
				self.screens
					.iter()
					.map(|screen| Output {
						id: screen.id,
						name: screen.output.name(),
					})
					.collect(),
			)),
			Action::ActivateWindow { window } => self.activate_window(window),
			Action::MoveWindowToOutput { window, output } => self.move_window(window, output),
			Action::MinimizeWindow { window } => {
				let index = self.target(window)?;
				let w = &self.windows[index];
				if w.modal && w.parent.is_some() {
					return Err(ActionError::Denied);
				}
				self.minimize(w.surface.clone());
				if !self.observed(window)?.minimized {
					return Err(ActionError::Unconfirmed);
				}
				Ok(Outcome::Minimized { window })
			}
			Action::RestoreWindow { window } => {
				// Alt+F8 reveals the previous placement. Alt+F10 restores the
				// saved floating bounds of a visible maximized or tiled window.
				if self.observed(window)?.minimized {
					self.activate_window(window)?;
				} else {
					self.place_window(window, Placement::Floating)?;
				}
				Ok(Outcome::Restored { window })
			}
			Action::MaximizeWindow { window } => {
				self.place_window(window, Placement::Maximized)?;
				Ok(Outcome::Maximized { window })
			}
			Action::SnapWindow { window, side } => {
				let placement = match side {
					Side::Left => Placement::Left,
					Side::Right => Placement::Right,
				};
				self.place_window(window, placement)?;
				Ok(Outcome::Snapped { window, side })
			}
		}
	}

	fn target(&self, window: WindowId) -> Result<usize, ActionError> {
		let index = self
			.windows
			.iter()
			.position(|w| w.id == window && w.surface.alive())
			.ok_or(ActionError::StaleWindow)?;
		if self.windows[index].output.is_none() {
			return Err(ActionError::StaleOutput);
		}
		if !self.focused
			|| self.exclusive.is_some()
			|| self.seat.get_keyboard().unwrap().is_grabbed()
			|| self.capture.picker.is_some()
			|| self.modal_target(window) != window
		{
			return Err(ActionError::Denied);
		}
		Ok(index)
	}

	// Layout may reorder windows when it redirects focus to a modal dialog.
	fn observed(&self, window: WindowId) -> Result<&Mapped, ActionError> {
		self.windows
			.iter()
			.find(|w| w.id == window && w.surface.alive())
			.ok_or(ActionError::StaleWindow)
	}

	fn activate_window(&mut self, window: WindowId) -> Result<Outcome, ActionError> {
		let index = self.target(window)?;
		let raised = self.windows[index].minimized || index + 1 != self.windows.len();
		self.showing_desktop = false;
		self.windows[index].minimized = false;
		self.windows[index..].rotate_left(1);
		self.layout();
		let top = self.windows.last().unwrap();
		let keyboard = self.seat.get_keyboard().unwrap();
		if top.id != window || keyboard.current_focus().as_ref() != Some(top.surface.wl_surface()) {
			return Err(ActionError::Unconfirmed);
		}
		Ok(Outcome::Activated { window, raised })
	}

	fn move_window(&mut self, window: WindowId, output: OutputId) -> Result<Outcome, ActionError> {
		let index = self.target(window)?;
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
		if self.observed(window)?.output != Some(output) {
			return Err(ActionError::Unconfirmed);
		}
		Ok(Outcome::Moved { window, output })
	}

	fn place_window(&mut self, window: WindowId, placement: Placement) -> Result<(), ActionError> {
		let index = self.target(window)?;
		let w = &mut self.windows[index];
		if w.minimized {
			return Err(ActionError::Minimized);
		}
		if w.fullscreen {
			return Err(ActionError::Fullscreen);
		}
		w.resize = None;
		w.placement = placement;
		self.layout();
		// Reports compositor placement. The client commits its new buffer later.
		if self.observed(window)?.placement != placement {
			return Err(ActionError::Unconfirmed);
		}
		Ok(())
	}
}

fn snapshot(w: &Mapped) -> Option<Window> {
	if !w.surface.alive() {
		return None;
	}
	with_states(w.surface.wl_surface(), |states| {
		let attributes = states
			.data_map
			.get::<XdgToplevelSurfaceData>()?
			.lock()
			.ok()?;
		Some(Window {
			id: w.id,
			output: w.output?,
			app_id: attributes.app_id.clone(),
			title: attributes.title.clone(),
		})
	})
}
