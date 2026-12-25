//! Shared desktop requests and observed results. Authorization belongs to the dispatcher.

mod dispatcher;
pub use dispatcher::{Approval, Dispatcher, Grants};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct WindowId(u128, u64);

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct OutputId(u128, u64);

/// The desktop owner keeps one issuer per session and retires IDs on removal.
pub struct SessionIds {
	session: u128,
	serial: u64,
}

impl SessionIds {
	/// Supply a fresh session identifier even when restarting the desktop.
	pub fn new(session: u128) -> Self {
		Self { session, serial: 0 }
	}

	fn next_serial(&mut self) -> u64 {
		self.serial = self.serial.checked_add(1).expect("session IDs exhausted");
		self.serial
	}

	pub fn window(&mut self) -> WindowId {
		WindowId(self.session, self.next_serial())
	}

	pub fn output(&mut self) -> OutputId {
		OutputId(self.session, self.next_serial())
	}
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Action {
	ListWindows,
	ActivateWindow { window: WindowId },
	MoveWindowToOutput { window: WindowId, output: OutputId },
}

impl Action {
	/// Translate a proposal after its opaque references have been resolved locally.
	pub fn from_parts(
		name: &str,
		window: Option<WindowId>,
		output: Option<OutputId>,
	) -> Result<Self, ActionError> {
		match (name, window, output) {
			("ListWindows", None, None) => Ok(Self::ListWindows),
			("ActivateWindow", Some(window), None) => Ok(Self::ActivateWindow { window }),
			("MoveWindowToOutput", Some(window), Some(output)) => {
				Ok(Self::MoveWindowToOutput { window, output })
			}
			("ListWindows" | "ActivateWindow" | "MoveWindowToOutput", _, _) => {
				Err(ActionError::InvalidTargets)
			}
			_ => Err(ActionError::UnknownAction),
		}
	}
}

#[derive(Clone, Eq, PartialEq)]
pub struct Window {
	pub id: WindowId,
	pub output: OutputId,
	pub app_id: Option<String>,
	/// Absent when unavailable or outside the caller's scope.
	pub title: Option<String>,
}

/// Resolve a local selection only within an already permitted snapshot.
pub fn unique_window(windows: &[Window], title: &str) -> Result<WindowId, ActionError> {
	let mut matches = windows.iter().filter(|w| w.title.as_deref() == Some(title));
	let first = matches.next().ok_or(ActionError::NoMatch)?;
	if matches.next().is_some() {
		return Err(ActionError::AmbiguousName);
	}
	Ok(first.id)
}

/// Report only confirmed state. Activation requires focus and stacking to agree.
#[derive(Clone, Eq, PartialEq)]
pub enum Outcome {
	Windows(Vec<Window>),
	Activated { window: WindowId, raised: bool },
	Moved { window: WindowId, output: OutputId },
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ActionError {
	UnknownAction,
	InvalidTargets,
	NoMatch,
	AmbiguousName,
	StaleWindow,
	StaleOutput,
	Denied,
	Cancelled,
	TimedOut,
}

impl std::fmt::Debug for Window {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		f.debug_struct("Window")
			.field("id", &self.id)
			.field("output", &self.output)
			.finish_non_exhaustive()
	}
}
