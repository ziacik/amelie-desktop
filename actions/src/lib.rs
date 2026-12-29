//! Shared desktop requests and observed results. Authorization belongs to the dispatcher.

mod dispatcher;
pub use dispatcher::{Approval, Dispatcher, Grants, Sequence};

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

/// A desktop file ID, including its suffix. Only the local catalog can
/// resolve it to a file. Syntactic validity alone never authorizes a launch.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct DesktopId(String);

impl DesktopId {
	pub fn new(id: &str) -> Result<Self, ActionError> {
		let stem = id
			.strip_suffix(".desktop")
			.ok_or(ActionError::InvalidTargets)?;
		if stem.trim().is_empty()
			|| stem.starts_with('-')
			|| stem.contains(['/', '\\'])
			|| stem.chars().any(char::is_control)
		{
			return Err(ActionError::InvalidTargets);
		}
		Ok(Self(id.into()))
	}

	pub fn as_str(&self) -> &str {
		&self.0
	}
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Side {
	Left,
	Right,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Action {
	ListApps,
	ListWindows,
	ListOutputs,
	LaunchApp { app: DesktopId },
	ActivateWindow { window: WindowId },
	MoveWindowToOutput { window: WindowId, output: OutputId },
	MaximizeWindow { window: WindowId },
	MinimizeWindow { window: WindowId },
	RestoreWindow { window: WindowId },
	SnapWindow { window: WindowId, side: Side },
}

impl Action {
	fn discovery(&self) -> bool {
		matches!(self, Self::ListApps | Self::ListWindows | Self::ListOutputs)
	}

	/// Translate a proposal after its opaque references have been resolved locally.
	pub fn from_parts(
		name: &str,
		window: Option<WindowId>,
		output: Option<OutputId>,
		app: Option<DesktopId>,
	) -> Result<Self, ActionError> {
		match (name, window, output, app) {
			("ListApps", None, None, None) => Ok(Self::ListApps),
			("ListWindows", None, None, None) => Ok(Self::ListWindows),
			("ListOutputs", None, None, None) => Ok(Self::ListOutputs),
			("LaunchApp", None, None, Some(app)) => Ok(Self::LaunchApp { app }),
			("ActivateWindow", Some(window), None, None) => Ok(Self::ActivateWindow { window }),
			("MoveWindowToOutput", Some(window), Some(output), None) => {
				Ok(Self::MoveWindowToOutput { window, output })
			}
			("MaximizeWindow", Some(window), None, None) => Ok(Self::MaximizeWindow { window }),
			("MinimizeWindow", Some(window), None, None) => Ok(Self::MinimizeWindow { window }),
			("RestoreWindow", Some(window), None, None) => Ok(Self::RestoreWindow { window }),
			("SnapLeft", Some(window), None, None) => Ok(Self::SnapWindow {
				window,
				side: Side::Left,
			}),
			("SnapRight", Some(window), None, None) => Ok(Self::SnapWindow {
				window,
				side: Side::Right,
			}),
			(
				"ListApps" | "ListWindows" | "ListOutputs" | "LaunchApp" | "ActivateWindow"
				| "MoveWindowToOutput" | "MaximizeWindow" | "MinimizeWindow" | "RestoreWindow"
				| "SnapLeft" | "SnapRight",
				..,
			) => Err(ActionError::InvalidTargets),
			_ => Err(ActionError::UnknownAction),
		}
	}
}

#[derive(Clone, Eq, PartialEq)]
pub struct Application {
	pub id: DesktopId,
	pub name: String,
}

#[derive(Clone, Eq, PartialEq)]
pub struct Output {
	pub id: OutputId,
	pub name: String,
}

#[derive(Clone, Eq, PartialEq)]
pub struct Window {
	pub id: WindowId,
	pub output: OutputId,
	pub app_id: Option<String>,
	/// Absent when unavailable or outside the caller's scope.
	pub title: Option<String>,
}

fn unique<T>(mut matches: impl Iterator<Item = T>) -> Result<T, ActionError> {
	let first = matches.next().ok_or(ActionError::NoMatch)?;
	if matches.next().is_some() {
		return Err(ActionError::AmbiguousName);
	}
	Ok(first)
}

/// Resolve local selections only within an already permitted snapshot.
pub fn unique_window(windows: &[Window], title: &str) -> Result<WindowId, ActionError> {
	unique(
		windows
			.iter()
			.filter(|w| w.title.as_deref() == Some(title))
			.map(|w| w.id),
	)
}

pub fn unique_app(apps: &[Application], name: &str) -> Result<DesktopId, ActionError> {
	unique(apps.iter().filter(|a| a.name == name).map(|a| a.id.clone()))
}

pub fn unique_output(outputs: &[Output], name: &str) -> Result<OutputId, ActionError> {
	unique(outputs.iter().filter(|o| o.name == name).map(|o| o.id))
}

/// Report only confirmed state. Activation requires focus and stacking to agree.
#[derive(Clone, Eq, PartialEq)]
pub enum Outcome {
	Apps(Vec<Application>),
	Windows(Vec<Window>),
	Outputs(Vec<Output>),
	/// The local launcher accepted the request. A new window is not guaranteed.
	LaunchAccepted {
		app: DesktopId,
	},
	Activated {
		window: WindowId,
		raised: bool,
	},
	Moved {
		window: WindowId,
		output: OutputId,
	},
	Maximized {
		window: WindowId,
	},
	Minimized {
		window: WindowId,
	},
	Restored {
		window: WindowId,
	},
	Snapped {
		window: WindowId,
		side: Side,
	},
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ActionError {
	UnknownAction,
	InvalidTargets,
	NoMatch,
	AmbiguousName,
	MissingApp,
	LauncherUnavailable,
	LaunchFailed,
	StaleWindow,
	StaleOutput,
	Fullscreen,
	Minimized,
	Unconfirmed,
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
