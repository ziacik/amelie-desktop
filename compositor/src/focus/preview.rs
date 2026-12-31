//! Local discovery and manual activation never enter the agent dispatcher.
//! The optional proposal retains its own, single-use set of session handles.
mod arrange;
use crate::Desktop;
use amelie_actions::{Action, ActionError, Dispatcher, Grants, Outcome, Output, Side, WindowId};
use amelie_desktop::focus::{Handle, Operation, Reply, Request, Window, fixture_app};
pub(super) use arrange::Candidate;
use arrange::Running;
use smithay::reexports::wayland_server::{Resource, protocol::wl_surface::WlSurface};
use std::time::{Duration, Instant};

pub(crate) struct Preview {
	pid: u32,
	dispatcher: Dispatcher,
	pub(super) pending: Option<(Instant, Vec<Candidate>)>,
	running: Option<Running>,
	// Append only for this launcher's lifetime. Never assign a retired slot again.
	handles: Vec<WindowId>,
}

fn label(value: Option<String>, limit: usize) -> String {
	value
		.unwrap_or_default()
		.chars()
		.filter(|c| !c.is_control())
		.take(limit)
		.collect()
}

fn window_name(window: &amelie_actions::Window, handle: Handle) -> String {
	let id = label(window.app_id.clone(), 100);
	let app = fixture_app(&id).unwrap_or(if id.is_empty() { "Aplikácia" } else { &id });
	format!(
		"{app} · okno {} · {}",
		handle.0,
		label(window.title.clone(), 100)
	)
}

impl Preview {
	pub fn new(pid: u32) -> Self {
		let mut dispatcher = Dispatcher::default();
		dispatcher.set_grants(Grants {
			discover: true,
			titles: true,
			mutate: true,
		});
		Self {
			pid,
			dispatcher,
			pending: None,
			running: None,
			handles: vec![],
		}
	}

	pub(super) fn dismiss(&mut self) {
		self.pending = None;
		self.running = None;
		self.dispatcher.cancel();
	}

	pub(super) fn cancel(&mut self) {
		self.dismiss();
		self.dispatcher.set_locked(true);
	}

	pub(super) fn overlay(&self, desktop: &Desktop) -> Result<WlSurface, ActionError> {
		let overlay = desktop.exclusive.as_ref().ok_or(ActionError::Denied)?;
		let pid = overlay
			.client()
			.and_then(|client| client.get_credentials(&desktop.clients).ok())
			.map(|c| c.pid as u32);
		let keyboard = desktop.seat.get_keyboard().unwrap();
		if desktop.locked()
			|| pid != Some(self.pid)
			|| !desktop.focused
			|| keyboard.is_grabbed()
			|| keyboard.current_focus().as_ref() != Some(overlay)
		{
			return Err(ActionError::Denied);
		}
		Ok(overlay.clone())
	}

	fn handle(&mut self, window: WindowId) -> Handle {
		if let Some(index) = self.handles.iter().position(|&id| id == window) {
			return Handle(index as u64 + 1);
		}
		self.handles.push(window);
		Handle(self.handles.len() as u64)
	}

	pub fn windows(&mut self, desktop: &mut Desktop) -> Result<Vec<Window>, ActionError> {
		self.overlay(desktop)?;
		let Outcome::Windows(windows) = desktop.manual(Action::ListWindows)? else {
			return Err(ActionError::Denied);
		};
		let active = desktop.front_to_back().next().map(|w| w.id);
		let mut result = Vec::new();
		for w in windows {
			if desktop.modal_target(w.id) != w.id {
				continue;
			}
			result.push(Window {
				handle: self.handle(w.id),
				active: active == Some(w.id),
				app_id: label(w.app_id, 256),
				title: label(w.title, 512),
				preview: desktop.preview_window(w.id).is_some(),
			});
		}
		Ok(result)
	}

	pub(crate) fn resolve(&self, handle: Handle) -> Result<WindowId, ActionError> {
		let index = usize::try_from(handle.0)
			.ok()
			.and_then(|i| i.checked_sub(1))
			.ok_or(ActionError::InvalidTargets)?;
		self.handles
			.get(index)
			.copied()
			.ok_or(ActionError::InvalidTargets)
	}

	fn check(desktop: &Desktop, window: WindowId) -> Result<(), ActionError> {
		if !desktop
			.windows
			.iter()
			.any(|w| w.id == window && w.surface.alive() && w.output.is_some())
		{
			return Err(ActionError::StaleWindow);
		}
		if desktop.modal_target(window) != window {
			return Err(ActionError::Denied);
		}
		Ok(())
	}

	pub fn request(
		&mut self,
		desktop: &mut Desktop,
		request: Request,
	) -> Result<Reply, ActionError> {
		let pending = self.pending.take();
		let running = self.running.take();
		let overlay = self.overlay(desktop)?;
		match request {
			Request::Arrange(arrangement) => return self.arrange(desktop, arrangement),
			Request::Advance => {
				let mut plan = running.ok_or(ActionError::Denied)?;
				if plan.advance(&mut self.dispatcher, desktop, &overlay)? {
					return Ok(Reply::Done);
				}
				self.running = Some(plan);
				return Ok(Reply::Advanced);
			}
			Request::Activate(handle) => {
				let window = self.resolve(handle)?;
				Self::check(desktop, window)?;
				desktop.remove_layer(&overlay);
				desktop.manual(Action::ActivateWindow { window })?;
			}
			Request::Relaunch {
				handle,
				app_id,
				owner,
			} => {
				// GIO has already accepted the launch. Restore only the same
				// minimized toplevel, still unique and owned by the bus service.
				let window = self.resolve(handle)?;
				if desktop.reused_window(window, &app_id, owner) {
					Self::check(desktop, window)?;
					desktop.remove_layer(&overlay);
					desktop.manual(Action::ActivateWindow { window })?;
				}
			}
			Request::Propose(operation, selection) => {
				return self.propose(desktop, operation, selection);
			}
			Request::CheckLaunch => return Ok(Reply::Ready),
			Request::CheckDocument(revision) => return Ok(Reply::DocumentReady(revision)),
			Request::Confirm(choice) => {
				let (expires, targets) = pending.ok_or(ActionError::Denied)?;
				let index = choice.checked_sub(1).ok_or(ActionError::InvalidTargets)?;
				let candidate = targets
					.into_iter()
					.nth(usize::from(index))
					.ok_or(ActionError::InvalidTargets)?;
				let action = match candidate {
					Candidate::Single(action) => action,
					Candidate::Steps(steps) => {
						self.running = Some(Running::start(
							&mut self.dispatcher,
							steps,
							expires,
							overlay,
						)?);
						return Ok(Reply::Started);
					}
				};
				let approval = self.dispatcher.approve(action.clone(), expires)?;
				self.dispatcher.agent(action, Some(&approval), |action| {
					desktop.validate_target(&action)?;
					desktop.no_implicit_moves(&action)?;
					desktop.remove_layer(&overlay);
					desktop.execute(action)
				})?;
			}
			Request::Cancel | Request::Thumbnails(_) => return Err(ActionError::Denied),
		}
		Ok(Reply::Done)
	}

	fn propose(
		&mut self,
		desktop: &mut Desktop,
		operation: Operation,
		selection: Vec<Handle>,
	) -> Result<Reply, ActionError> {
		if selection.is_empty() {
			return Err(ActionError::NoMatch);
		}
		if selection.len() > u8::MAX as usize {
			return Err(ActionError::InvalidTargets);
		}
		let mut selected = Vec::new();
		for handle in selection {
			let id = self.resolve(handle)?;
			Self::check(desktop, id)?;
			if selected.contains(&id) {
				return Err(ActionError::InvalidTargets);
			}
			selected.push(id);
		}
		let Outcome::Windows(windows) = self
			.dispatcher
			.agent(Action::ListWindows, None, |a| desktop.execute(a))?
		else {
			return Err(ActionError::Denied);
		};
		let outputs = if let Operation::Move(ref selector) = operation {
			let Outcome::Outputs(outputs) =
				self.dispatcher
					.agent(Action::ListOutputs, None, |a| desktop.execute(a))?
			else {
				return Err(ActionError::Denied);
			};
			destinations(outputs, selector)?
		} else {
			vec![]
		};
		let mut targets = Vec::new();
		let mut rows = Vec::new();
		for w in windows {
			if !selected.contains(&w.id) {
				continue;
			}
			let name = window_name(&w, self.handle(w.id));
			let window = w.id;
			let (verb, action) = match operation {
				Operation::Activate => ("Aktivovať", Action::ActivateWindow { window }),
				Operation::Maximize => ("Maximalizovať", Action::MaximizeWindow { window }),
				Operation::Minimize => ("Minimalizovať", Action::MinimizeWindow { window }),
				Operation::Restore => ("Obnoviť", Action::RestoreWindow { window }),
				Operation::SnapLeft => (
					"Prichytiť vľavo",
					Action::SnapWindow {
						window,
						side: Side::Left,
					},
				),
				Operation::SnapRight => (
					"Prichytiť vpravo",
					Action::SnapWindow {
						window,
						side: Side::Right,
					},
				),
				Operation::Move(_) => {
					for (number, output) in &outputs {
						targets.push(Action::MoveWindowToOutput {
							window,
							output: output.id,
						});
						rows.push(format!(
							"Presunúť na monitor {number} ({}) · {name}",
							output.name
						));
					}
					continue;
				}
			};
			targets.push(action);
			rows.push(format!("{verb} · {name}"));
		}
		if targets.len() != selected.len() * outputs.len().max(1) {
			return Err(ActionError::NoMatch);
		}
		if targets.len() > u8::MAX as usize {
			return Err(ActionError::InvalidTargets);
		}
		self.pending = Some((
			Instant::now() + Duration::from_secs(60),
			targets.into_iter().map(Candidate::Single).collect(),
		));
		Ok(Reply::Choices(rows))
	}
}

fn destinations(outputs: Vec<Output>, selector: &str) -> Result<Vec<(usize, Output)>, ActionError> {
	let count = outputs.len();
	let choices: Vec<_> = (1..)
		.zip(outputs)
		.filter(|(i, output)| match selector {
			"@left" => count > 1 && *i == 1,
			"@right" => count > 1 && *i == count,
			"@choose" => true,
			_ => output.name.eq_ignore_ascii_case(selector),
		})
		.collect();
	if choices.is_empty() {
		return Err(ActionError::StaleOutput);
	}
	Ok(choices)
}

#[test]
fn resolve_display_order_and_preserve_ambiguous_names() {
	let mut ids = amelie_actions::SessionIds::new(1);
	let outputs = ["Dock", "Panel", "Dock"].map(|name| Output {
		id: ids.output(),
		name: name.into(),
	});
	let choices = |selector| {
		destinations(outputs.to_vec(), selector)
			.unwrap()
			.into_iter()
			.map(|(i, o)| (i, o.id))
			.collect::<Vec<_>>()
	};
	assert_eq!(choices("@left"), [(1, outputs[0].id)]);
	assert_eq!(choices("@right"), [(3, outputs[2].id)]);
	assert_eq!(choices("dock"), [(1, outputs[0].id), (3, outputs[2].id)]);
	assert_eq!(choices("@choose").len(), 3);
	assert_eq!(
		destinations(outputs.to_vec(), "missing").err(),
		Some(ActionError::StaleOutput)
	);
}
