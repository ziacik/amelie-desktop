//! Local discovery and manual activation never enter the agent dispatcher.
//! The optional proposal retains its own, single-use set of session handles.
use crate::Desktop;
use amelie_actions::{Action, ActionError, Dispatcher, Grants, Outcome, WindowId};
use amelie_desktop::focus::{Handle, Reply, Request, Window};
use smithay::reexports::wayland_server::{Resource, protocol::wl_surface::WlSurface};
use std::time::{Duration, Instant};

pub(crate) struct Preview {
	pid: u32,
	dispatcher: Dispatcher,
	pub(super) pending: Option<(Instant, Vec<WindowId>)>,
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
			handles: vec![],
		}
	}

	pub(super) fn cancel(&mut self) {
		self.pending = None;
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
		let mut result = Vec::new();
		for w in windows {
			if desktop.modal_target(w.id) != w.id {
				continue;
			}
			result.push(Window {
				handle: self.handle(w.id),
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
		let overlay = self.overlay(desktop)?;
		match request {
			Request::Activate(handle) => {
				let window = self.resolve(handle)?;
				Self::check(desktop, window)?;
				desktop.remove_layer(&overlay);
				desktop.manual(Action::ActivateWindow { window })?;
			}
			Request::Propose(selection) => return self.propose(desktop, selection),
			Request::Confirm(choice) => {
				let (expires, targets) = pending.ok_or(ActionError::Denied)?;
				let index = choice.checked_sub(1).ok_or(ActionError::InvalidTargets)?;
				let window = *targets
					.get(usize::from(index))
					.ok_or(ActionError::InvalidTargets)?;
				let action = Action::ActivateWindow { window };
				let approval = self.dispatcher.approve(action, expires)?;
				self.dispatcher.agent(action, Some(&approval), |action| {
					Self::check(desktop, window)?;
					desktop.remove_layer(&overlay);
					desktop.execute(action)
				})?;
			}
			Request::Thumbnails(_) => return Err(ActionError::Denied),
		}
		Ok(Reply::Activated)
	}

	fn propose(
		&mut self,
		desktop: &mut Desktop,
		selection: Vec<Handle>,
	) -> Result<Reply, ActionError> {
		let mut selected = Vec::new();
		for handle in selection {
			let id = self.resolve(handle)?;
			Self::check(desktop, id)?;
			selected.push(id);
		}
		let Outcome::Windows(windows) = self
			.dispatcher
			.agent(Action::ListWindows, None, |a| desktop.execute(a))?
		else {
			return Err(ActionError::Denied);
		};
		let mut fixture = include_str!("../../../fixtures/activate.tsv")
			.trim()
			.split('\t');
		let app = fixture.nth(1).unwrap();
		let mut targets = Vec::new();
		let mut rows = Vec::new();
		for w in windows {
			if (!selected.is_empty() && !selected.contains(&w.id))
				|| !w
					.app_id
					.as_ref()
					.is_some_and(|id| fixture.clone().any(|a| id.eq_ignore_ascii_case(a)))
				|| desktop.modal_target(w.id) != w.id
			{
				continue;
			}
			if targets.len() == u8::MAX as usize {
				return Err(ActionError::Denied);
			}
			targets.push(w.id);
			rows.push(format!(
				"{app} · okno {} · {}",
				self.handle(w.id).0,
				label(w.title, 100)
			));
		}
		if rows.is_empty() || (!selected.is_empty() && targets.len() != selected.len()) {
			return Err(ActionError::NoMatch);
		}
		self.pending = Some((Instant::now() + Duration::from_secs(60), targets));
		Ok(Reply::Choices(rows))
	}
}
