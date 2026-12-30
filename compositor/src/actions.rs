//! Resolve live handles and apply the same policy for input and reviewed actions.
use super::{Desktop, Mapped, geometry::Placement};
use amelie_actions::{Action, ActionError, Outcome, Output, OutputId, Side, Window, WindowId};
use smithay::wayland::{compositor::with_states, shell::xdg::XdgToplevelSurfaceData};

impl Desktop {
	pub(super) fn reused_window(&self, window: WindowId, app_id: &str, owner: u32) -> bool {
		use smithay::reexports::wayland_server::Resource;
		let mut matches = self
			.windows
			.iter()
			.filter(|w| snapshot(w).is_some_and(|s| s.app_id.as_deref() == Some(app_id)));
		let Some(w) = matches.next() else {
			return false;
		};
		w.id == window
			&& w.minimized
			&& matches.next().is_none()
			&& w.surface
				.wl_surface()
				.client()
				.and_then(|c| c.get_credentials(&self.clients).ok())
				.is_some_and(|c| c.pid > 0 && c.pid as u32 == owner)
	}

	pub fn manual(&mut self, action: Action) -> Result<Outcome, ActionError> {
		let dispatcher = self.dispatcher.clone();
		dispatcher.manual(action, |action| self.execute(action))
	}

	pub(super) fn execute(&mut self, action: Action) -> Result<Outcome, ActionError> {
		if self.locked() || self.authorizing() {
			return Err(ActionError::Denied);
		}
		match action {
			Action::ListWindows => {
				return Ok(Outcome::Windows(
					self.windows.iter().rev().filter_map(snapshot).collect(),
				));
			}
			Action::ListOutputs => {
				return Ok(Outcome::Outputs(
					self.screens
						.iter()
						.map(|screen| Output {
							id: screen.id,
							name: screen.output.name(),
						})
						.collect(),
				));
			}
			_ => {}
		}
		if self.exclusive.is_some() {
			return Err(ActionError::Denied);
		}
		let index = self.validate_target(&action)?;
		self.apply(index, action)
	}

	// Only a live, exclusive Focus review may keep its keyboard focus while
	// placing windows. These two operations never activate another client.
	pub(super) fn arrange_reviewed(
		&mut self,
		action: Action,
		overlay: &smithay::reexports::wayland_server::protocol::wl_surface::WlSurface,
		source: OutputId,
	) -> Result<Outcome, ActionError> {
		if self.exclusive.as_ref() != Some(overlay)
			|| !matches!(
				action,
				Action::MoveWindowToOutput { .. } | Action::SnapWindow { .. }
			) {
			return Err(ActionError::Denied);
		}
		let index = self.check_arrangement(&action, source)?;
		if self.windows[index].output != Some(source) {
			return Err(ActionError::StaleOutput);
		}
		self.apply(index, action)
	}

	pub(super) fn check_arrangement(
		&self,
		action: &Action,
		source: OutputId,
	) -> Result<usize, ActionError> {
		let index = self.validate_target(action)?;
		let area = self
			.screen(source)
			.ok_or(ActionError::StaleOutput)?
			.area
			.size;
		self.no_implicit_moves(action)?;
		if let Action::SnapWindow { side, .. } = action {
			let (placement, width) = match side {
				Side::Left => (Placement::Left, area.w / 2),
				Side::Right => (Placement::Right, area.w - area.w / 2),
			};
			let size = self.windows[index].bounds_for(placement, area).size;
			if size.w > width || size.h > area.h {
				return Err(ActionError::InvalidTargets);
			}
		}
		Ok(index)
	}

	// Manual moves carry descendants. An unreviewed dialog must never
	// begin moving just because it appeared during a confirmation.
	pub(super) fn no_implicit_moves(&self, action: &Action) -> Result<(), ActionError> {
		if let Action::MoveWindowToOutput { window, .. } = action
			&& self.windows.iter().any(|w| w.parent == Some(*window))
		{
			return Err(ActionError::Denied);
		}
		Ok(())
	}

	fn apply(&mut self, index: usize, action: Action) -> Result<Outcome, ActionError> {
		let w = &self.windows[index];
		let window = w.id;
		match action {
			Action::ActivateWindow { .. } => self.activate_window(index),
			Action::MoveWindowToOutput { output, .. } => self.move_window(index, output),
			Action::MinimizeWindow { .. } => {
				self.minimize(w.surface.clone());
				if !self.observed(window)?.minimized {
					return Err(ActionError::Unconfirmed);
				}
				Ok(Outcome::Minimized { window })
			}
			Action::RestoreWindow { .. } => {
				// Revealing a minimized window preserves its previous placement.
				if w.minimized {
					self.activate_window(index)?;
				} else {
					self.place_window(index, Placement::Floating)?;
				}
				Ok(Outcome::Restored { window })
			}
			Action::MaximizeWindow { .. } => {
				self.place_window(index, Placement::Maximized)?;
				Ok(Outcome::Maximized { window })
			}
			Action::SnapWindow { side, .. } => {
				let placement = match side {
					Side::Left => Placement::Left,
					Side::Right => Placement::Right,
				};
				self.place_window(index, placement)?;
				Ok(Outcome::Snapped { window, side })
			}
			_ => Err(ActionError::UnknownAction),
		}
	}

	// Focus can surface a stale target without first dismissing the review.
	pub(super) fn validate_target(&self, action: &Action) -> Result<usize, ActionError> {
		let window = match *action {
			Action::ActivateWindow { window }
			| Action::MoveWindowToOutput { window, .. }
			| Action::MaximizeWindow { window }
			| Action::MinimizeWindow { window }
			| Action::RestoreWindow { window }
			| Action::SnapWindow { window, .. } => window,
			_ => return Err(ActionError::UnknownAction),
		};
		let index = self
			.windows
			.iter()
			.position(|w| w.id == window && w.surface.alive())
			.ok_or(ActionError::StaleWindow)?;
		let w = &self.windows[index];
		if w.output.is_none() {
			return Err(ActionError::StaleOutput);
		}
		if self.locked()
			|| self.authorizing()
			|| !self.focused
			|| self.seat.get_keyboard().unwrap().is_grabbed()
			|| self.capture.picker.is_some()
			|| self.modal_target(window) != window
		{
			return Err(ActionError::Denied);
		}
		match *action {
			Action::MoveWindowToOutput { output, .. } if self.screen(output).is_none() => {
				Err(ActionError::StaleOutput)
			}
			Action::MinimizeWindow { .. } if w.modal && w.parent.is_some() => {
				Err(ActionError::Denied)
			}
			Action::MaximizeWindow { .. } | Action::SnapWindow { .. } if w.minimized => {
				Err(ActionError::Minimized)
			}
			Action::MaximizeWindow { .. }
			| Action::SnapWindow { .. }
			| Action::RestoreWindow { .. }
				if w.fullscreen && !w.minimized =>
			{
				Err(ActionError::Fullscreen)
			}
			_ => Ok(index),
		}
	}

	// Layout may reorder windows when it redirects focus to a modal dialog.
	fn observed(&self, window: WindowId) -> Result<&Mapped, ActionError> {
		self.windows
			.iter()
			.find(|w| w.id == window && w.surface.alive())
			.ok_or(ActionError::StaleWindow)
	}

	fn activate_window(&mut self, index: usize) -> Result<Outcome, ActionError> {
		let window = self.windows[index].id;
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

	fn move_window(&mut self, index: usize, output: OutputId) -> Result<Outcome, ActionError> {
		let window = self.windows[index].id;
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

	fn place_window(&mut self, index: usize, placement: Placement) -> Result<(), ActionError> {
		let window = self.windows[index].id;
		let w = &mut self.windows[index];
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
