use crate::{Action, ActionError, Outcome};
use std::{sync::Arc, time::Instant};

#[derive(Default, Clone, Copy)]
pub struct Grants {
	pub discover: bool,
	pub titles: bool,
	pub mutate: bool,
}

/// A capability retained by the shell. Never serialize it into a provider request.
pub struct Approval(Arc<()>);

struct Pending {
	token: Arc<()>,
	action: Action,
	expires: Instant,
}

/// Owned by the trusted session for one agent. Keep this object out of provider code.
/// Check and execute synchronously on the desktop owner, after any queueing.
#[derive(Default)]
pub struct Dispatcher {
	grants: Grants,
	locked: bool,
	pending: Option<Pending>,
}

impl Dispatcher {
	pub fn set_grants(&mut self, grants: Grants) {
		self.cancel();
		self.grants = grants;
	}

	pub fn set_locked(&mut self, locked: bool) {
		if locked {
			self.cancel();
		}
		self.locked = locked;
	}

	pub fn cancel(&mut self) {
		self.pending = None;
	}

	/// Called by the shell only after the user confirms the displayed mutation.
	pub fn approve(&mut self, action: Action, expires: Instant) -> Result<Approval, ActionError> {
		if self.locked || !self.grants.mutate || action.discovery() {
			return Err(ActionError::Denied);
		}
		let token = Arc::new(());
		self.pending = Some(Pending {
			token: token.clone(),
			action,
			expires,
		});
		Ok(Approval(token))
	}

	/// Only the trusted manual input path may call this entry point.
	pub fn manual(
		&self,
		action: Action,
		run: impl FnOnce(Action) -> Result<Outcome, ActionError>,
	) -> Result<Outcome, ActionError> {
		if self.locked {
			return Err(ActionError::Denied);
		}
		run(action)
	}

	pub fn agent(
		&mut self,
		action: Action,
		approval: Option<&Approval>,
		run: impl FnOnce(Action) -> Result<Outcome, ActionError>,
	) -> Result<Outcome, ActionError> {
		if self.locked {
			return Err(ActionError::Denied);
		}
		if action.discovery() {
			if !self.grants.discover {
				return Err(ActionError::Denied);
			}
		} else {
			self.consume(&action, approval.ok_or(ActionError::Denied)?)?;
		}

		let mut outcome = run(action.clone())?;
		match (&action, &mut outcome) {
			(Action::ListWindows, Outcome::Windows(windows)) if !self.grants.titles => {
				for window in windows {
					window.title = None;
				}
			}
			(Action::ListWindows, Outcome::Windows(_))
			| (Action::ListApps, Outcome::Apps(_))
			| (Action::ListOutputs, Outcome::Outputs(_)) => {}
			(_, Outcome::Apps(_) | Outcome::Outputs(_) | Outcome::Windows(_)) => {
				return Err(ActionError::Denied);
			}
			_ if action.discovery() => return Err(ActionError::Unconfirmed),
			_ => {}
		}
		Ok(outcome)
	}

	fn consume(&mut self, action: &Action, approval: &Approval) -> Result<(), ActionError> {
		let pending = self.pending.as_ref().ok_or(ActionError::Denied)?;
		if !self.grants.mutate
			|| &pending.action != action
			|| !Arc::ptr_eq(&pending.token, &approval.0)
		{
			return Err(ActionError::Denied);
		}
		let expired = Instant::now() >= pending.expires;
		self.cancel();
		if expired {
			return Err(ActionError::TimedOut);
		}
		Ok(())
	}
}

/// A confirmed, immutable list. Only the next action has a live token.
/// Dropping the list also drops the only copy of that token outside the dispatcher.
pub struct Sequence {
	remaining: std::vec::IntoIter<Action>,
	next: Option<Approval>,
	expires: Instant,
}

impl Sequence {
	/// Apply exactly one reviewed mutation. true means the list is complete.
	/// A failure consumes the current token and leaves no path to a retry.
	pub fn advance(
		&mut self,
		dispatcher: &mut Dispatcher,
		run: impl FnOnce(Action) -> Result<Outcome, ActionError>,
	) -> Result<bool, ActionError> {
		let approval = self.next.take().ok_or(ActionError::Cancelled)?;
		let action = self.remaining.next().ok_or(ActionError::Cancelled)?;
		dispatcher.agent(action, Some(&approval), run)?;
		let Some(next) = self.remaining.as_slice().first() else {
			return Ok(true);
		};
		self.next = Some(dispatcher.approve(next.clone(), self.expires)?);
		Ok(false)
	}
}

impl Dispatcher {
	/// Called only after the user has reviewed the exact order and targets.
	pub fn approve_sequence(
		&mut self,
		actions: Vec<Action>,
		expires: Instant,
	) -> Result<Sequence, ActionError> {
		let first = actions.first().ok_or(ActionError::InvalidTargets)?;
		if actions.iter().any(Action::discovery) {
			return Err(ActionError::InvalidTargets);
		}
		let approval = self.approve(first.clone(), expires)?;
		Ok(Sequence {
			remaining: actions.into_iter(),
			next: Some(approval),
			expires,
		})
	}
}
