//! The shell owns XDG discovery and GIO. Neither runs on the compositor thread.
use super::{App, installed};
use amelie_actions::{Action, ActionError, Application, DesktopId, Dispatcher, Outcome};
use std::process::{Command, Stdio};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Launch {
	Open,
	NewWindow,
}

impl App {
	pub fn desktop_id(&self) -> Result<DesktopId, ActionError> {
		// freedesktop-desktop-entry returns the ID without its final suffix.
		DesktopId::new(&format!("{}.desktop", self.id))
	}

	pub fn matches_selector(&self, selector: &str) -> bool {
		let category = match selector {
			"@terminal" => "TerminalEmulator",
			"@editor" => "TextEditor",
			"@browser" => "WebBrowser",
			_ => {
				let value = super::fold(selector);
				return !value.is_empty()
					&& (self.key.contains(&value) || super::fold(&self.id).contains(&value));
			}
		};
		self.categories.iter().any(|c| c == category)
	}

	/// Only an ordinary manual launch may hand off to a reused window.
	pub fn launch(&self, dispatcher: &Dispatcher, mode: Launch) -> Result<Option<String>, String> {
		let mut bus = None;
		self.desktop_id()
			.and_then(|app| {
				dispatcher.manual(Action::LaunchApp { app }, |action| {
					let Action::LaunchApp { app } = action else {
						return Err(ActionError::UnknownAction);
					};
					let apps = installed();
					let entry = launch_entry(&app, &apps, mode)?;
					if mode == Launch::Open && entry.dbus {
						bus = Some(entry.id.clone());
					}
					Ok(Outcome::LaunchAccepted { app })
				})
			})
			.map(|_| bus)
			.map_err(|error| match error {
				ActionError::MissingApp => {
					"Aplikácia už nie je dostupná. Otvor Focus znova.".into()
				}
				ActionError::LauncherUnavailable => "Spúšťač aplikácií GIO nie je dostupný.".into(),
				_ if mode == Launch::NewWindow => {
					format!("Nepodarilo sa otvoriť nové okno aplikácie {}.", self.name)
				}
				_ => format!("Nepodarilo sa spustiť aplikáciu {}.", self.name),
			})
	}
}

pub(super) fn launch_entry<'a>(
	app: &DesktopId,
	apps: &'a [App],
	mode: Launch,
) -> Result<&'a App, ActionError> {
	start(app, apps, Delivery::Application(mode))
}

enum Delivery {
	Application(Launch),
	Sample(Box<crate::recent::Approved>),
}

pub fn deliver_sample(
	action: Action,
	grant: Box<crate::recent::Approved>,
) -> Result<Outcome, ActionError> {
	let Action::LaunchApp { app } = action else {
		return Err(ActionError::UnknownAction);
	};
	start(&app, &installed(), Delivery::Sample(grant))?;
	Ok(Outcome::LaunchAccepted { app })
}

// Single point for launch policy. Only the current, visible XDG entry can
// supply a path, working directory or advertised action.
fn start<'a>(app: &DesktopId, apps: &'a [App], mode: Delivery) -> Result<&'a App, ActionError> {
	let entry = apps
		.iter()
		.find(|entry| app.as_str().strip_suffix(".desktop") == Some(entry.id.as_str()))
		.ok_or(ActionError::MissingApp)?;
	match mode {
		Delivery::Sample(grant) => {
			let (reader, document, expires) = grant.open()?;
			reader.receive(entry, document, expires)?;
		}
		Delivery::Application(Launch::Open) => {
			let status = Command::new("gio")
				.stdin(Stdio::null())
				.arg("launch")
				.arg(&entry.path)
				.status()
				.map_err(|_| ActionError::LauncherUnavailable)?;
			if !status.success() {
				return Err(ActionError::LaunchFailed);
			}
		}
		Delivery::Application(Launch::NewWindow) => {
			let Some([program, args @ ..]) = entry.new_window.as_deref() else {
				return Err(ActionError::LaunchFailed);
			};
			let mut command = Command::new(program);
			if let Some(path) = &entry.directory {
				command.current_dir(path);
			}
			let mut child = command
				.args(args)
				.stdin(Stdio::null())
				.spawn()
				.map_err(|_| ActionError::LaunchFailed)?;
			std::thread::spawn(move || {
				let _ = child.wait();
			});
		}
	}
	Ok(entry)
}

/// A client-selected app ID alone is insufficient. Ask the session bus for
/// the actual owner without activating an absent service.
pub async fn owner(name: &str) -> Option<u32> {
	let lookup = async {
		let bus = zbus::Connection::session().await.ok()?;
		let dbus = zbus::fdo::DBusProxy::new(&bus).await.ok()?;
		dbus.get_connection_unix_process_id(name.try_into().ok()?)
			.await
			.ok()
	};
	tokio::time::timeout(std::time::Duration::from_millis(500), lookup)
		.await
		.ok()
		.flatten()
}

pub fn execute(action: Action) -> Result<Outcome, ActionError> {
	execute_in(action, installed())
}

fn execute_in(action: Action, apps: Vec<App>) -> Result<Outcome, ActionError> {
	match action {
		Action::ListApps => Ok(Outcome::Apps(
			apps.into_iter()
				.filter_map(|entry| {
					Some(Application {
						id: entry.desktop_id().ok()?,
						name: entry.name,
					})
				})
				.collect(),
		)),
		Action::LaunchApp { app } => {
			launch_entry(&app, &apps, Launch::Open)?;
			Ok(Outcome::LaunchAccepted { app })
		}
		_ => Err(ActionError::UnknownAction),
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::catalog::{collect, xdg};
	use amelie_actions::{Grants, unique_app};
	use std::{
		fs,
		time::{Duration, Instant},
	};

	#[test]
	fn manual_and_approved_launch_only_the_visible_entry_by_id() {
		let dir = tempfile::tempdir().unwrap();
		let marker = dir.path().join("opened from Amélie");
		let path = dir.path().join("org.test.Editor.desktop");
		let entry = format!(
			"[Desktop Entry]\nType=Application\nName=Probe\nExec=/usr/bin/touch \"{}\"\n",
			marker.display()
		);
		fs::write(&path, &entry).unwrap();
		let run = |action| {
			let entries = xdg::DesktopEntry::from_path::<String>(&path, None)
				.into_iter()
				.collect();
			execute_in(action, collect(entries, &[], ""))
		};
		let mut dispatcher = Dispatcher::default();
		dispatcher.set_grants(Grants {
			discover: true,
			titles: false,
			mutate: true,
		});
		let Outcome::Apps(apps) = dispatcher.agent(Action::ListApps, None, run).unwrap() else {
			panic!()
		};
		let app = unique_app(&apps, "Probe").unwrap();
		assert_eq!(app.as_str(), "org.test.Editor.desktop");
		let launch = Action::LaunchApp { app: app.clone() };
		let expires = Instant::now() + Duration::from_secs(60);
		assert_eq!(
			dispatcher.agent(launch.clone(), None, run).err(),
			Some(ActionError::Denied)
		);
		for manual in [true, false] {
			assert!(!marker.exists());
			let result = if manual {
				dispatcher.manual(launch.clone(), run)
			} else {
				let approval = dispatcher.approve(launch.clone(), expires).unwrap();
				let result = dispatcher.agent(launch.clone(), Some(&approval), run);
				assert_eq!(
					dispatcher.agent(launch.clone(), Some(&approval), run).err(),
					Some(ActionError::Denied)
				);
				result
			};
			assert!(result.unwrap() == Outcome::LaunchAccepted { app: app.clone() });
			for _ in 0..100 {
				if marker.exists() {
					break;
				}
				std::thread::sleep(Duration::from_millis(10));
			}
			fs::remove_file(&marker).unwrap();
		}

		let approval = dispatcher.approve(launch.clone(), expires).unwrap();
		fs::write(&path, format!("{entry}Hidden=true\n")).unwrap();
		assert_eq!(
			dispatcher.agent(launch.clone(), Some(&approval), run).err(),
			Some(ActionError::MissingApp)
		);
		fs::write(&path, entry).unwrap();
		assert_eq!(
			dispatcher.agent(launch.clone(), Some(&approval), run).err(),
			Some(ActionError::Denied)
		);
		fs::remove_file(&path).unwrap();
		assert_eq!(
			dispatcher.manual(launch, run).err(),
			Some(ActionError::MissingApp)
		);
		assert!(!marker.exists());
	}
}
