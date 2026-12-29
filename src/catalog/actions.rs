//! The shell owns XDG discovery and GIO. Neither runs on the compositor thread.
use super::{App, installed};
use amelie_actions::{Action, ActionError, Application, DesktopId, Dispatcher, Outcome};
use std::process::{Command, Stdio};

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

	pub fn launch(&self, dispatcher: &Dispatcher) -> Result<(), String> {
		self.desktop_id()
			.and_then(|app| dispatcher.manual(Action::LaunchApp { app }, execute))
			.map(|_| ())
			.map_err(|error| match error {
				ActionError::MissingApp => {
					"Aplikácia už nie je dostupná. Otvor Focus znova.".into()
				}
				ActionError::LauncherUnavailable => "Spúšťač aplikácií GIO nie je dostupný.".into(),
				_ => format!("Nepodarilo sa spustiť aplikáciu {}.", self.name),
			})
	}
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
			// Recheck visibility, overrides and TryExec after the review. Do not
			// fall back to a name, StartupWMClass or a client-supplied app ID.
			let entry = apps
				.into_iter()
				.find(|entry| app.as_str().strip_suffix(".desktop") == Some(entry.id.as_str()))
				.ok_or(ActionError::MissingApp)?;
			// Only GIO interprets the desktop entry, including field codes and
			// D-Bus activation. Its sole operand is the locally discovered path.
			let status = Command::new("gio")
				.stdin(Stdio::null())
				.arg("launch")
				.arg(entry.path)
				.status()
				.map_err(|_| ActionError::LauncherUnavailable)?;
			if !status.success() {
				return Err(ActionError::LaunchFailed);
			}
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
