//! Only the launcher knows the visible XDG catalog and the private window list.
use super::{Choice, Proposal, Target};
use crate::{
	Desktop, Intent, Msg,
	catalog::{self, App, fold},
};
use amelie_actions::{Action, Grants, Outcome};
use amelie_desktop::focus::{Arrangement, Handle, Operation, Request, Window, fixture_app};
use iced::Task;
use std::time::{Duration, Instant};

fn matches(apps: &[App], window: &Window, selector: &str) -> bool {
	match selector {
		"@active" => window.active,
		"@selected" | "@choose" => true,
		_ => {
			let term = fold(selector);
			!term.is_empty()
				&& (fold(&window.app_id).contains(&term)
					|| fold(&window.title).contains(&term)
					|| catalog::for_window(apps, &window.app_id)
						.is_some_and(|i| apps[i].matches_selector(selector)))
		}
	}
}

pub(super) fn candidates(
	apps: &[App],
	windows: &[Window],
	selected: &[Handle],
	selector: &str,
) -> Vec<Handle> {
	if selector == "@selected" && selected.is_empty() {
		return Vec::new();
	}
	windows
		.iter()
		.filter(|w| selected.is_empty() || selected.contains(&w.handle))
		.filter(|w| matches(apps, w, selector))
		.map(|w| w.handle)
		.collect()
}

// A document title containing an app name cannot include its window in a
// move-all request. Ambiguous apps are alternatives, never a combined set.
fn app_groups(
	apps: &[App],
	windows: &[Window],
	selected: &[Handle],
	selector: &str,
) -> Vec<Vec<Handle>> {
	if selector == "@selected" {
		return if !selected.is_empty()
			&& selected
				.iter()
				.all(|h| windows.iter().any(|w| w.handle == *h))
		{
			vec![selected.to_vec()]
		} else {
			vec![]
		};
	}
	let term = fold(selector);
	let mut groups = std::collections::BTreeMap::<String, Vec<Handle>>::new();
	for w in windows {
		if !selected.is_empty() && !selected.contains(&w.handle) {
			continue;
		}
		let id = fold(&w.app_id);
		let app = catalog::for_window(apps, &w.app_id).map(|i| &apps[i]);
		if (!term.is_empty() && id.contains(&term))
			|| app.is_some_and(|a| a.matches_selector(selector))
		{
			let group = app
				.and_then(|a| a.desktop_id().ok())
				.map_or(id, |a| a.as_str().to_owned());
			groups.entry(group).or_default().push(w.handle);
		}
	}
	groups.into_values().collect()
}

impl Desktop {
	pub(super) fn resolve(&mut self, intent: Intent, windows: &[Window]) -> Task<Msg> {
		let selected = self.local.selection();
		let (operation, selector) = match intent {
			Intent::Answer { .. } => return Task::none(),
			Intent::Fixture => {
				let mut handles: Vec<_> = windows
					.iter()
					.filter(|w| selected.is_empty() || selected.contains(&w.handle))
					.filter(|w| fixture_app(&w.app_id).is_some())
					.map(|w| w.handle)
					.collect();
				if !selected.is_empty() && handles.len() != selected.len() {
					handles.clear();
				}
				return self.request(Request::Propose(Operation::Activate, handles));
			}
			Intent::Launch { app } => {
				if !selected.is_empty() {
					self.error =
						Some("Ak chceš otvoriť aplikáciu, najprv odober výber okien.".into());
					return Task::none();
				}
				return self.review_app(&app);
			}
			Intent::Activate { window } => (Operation::Activate, window),
			Intent::Maximize { window } => (Operation::Maximize, window),
			Intent::Minimize { window } => (Operation::Minimize, window),
			Intent::Restore { window } => (Operation::Restore, window),
			Intent::SnapLeft { window } => (Operation::SnapLeft, window),
			Intent::SnapRight { window } => (Operation::SnapRight, window),
			Intent::Move { window, output } => (Operation::Move(output), window),
			Intent::Pair { left, right } => {
				let left = candidates(&self.apps, windows, selected, &left);
				let right = candidates(&self.apps, windows, selected, &right);
				return self.request(Request::Arrange(Arrangement::Pair { left, right }));
			}
			Intent::MoveAll { app, output } => {
				let groups = app_groups(&self.apps, windows, selected, &app);
				return self.request(Request::Arrange(Arrangement::MoveAll { groups, output }));
			}
		};
		let targets = candidates(&self.apps, windows, selected, &selector);
		self.request(Request::Propose(operation, targets))
	}

	fn review_app(&mut self, selector: &str) -> Task<Msg> {
		self.dispatcher.set_grants(Grants {
			discover: true,
			titles: false,
			mutate: true,
		});
		let Ok(Outcome::Apps(visible)) =
			self.dispatcher
				.agent(Action::ListApps, None, catalog::actions::execute)
		else {
			self.error = Some("Zoznam aplikácií nie je dostupný. Otvor Focus znova.".into());
			return Task::none();
		};
		let expires = Instant::now() + Duration::from_secs(60);
		let choices: Vec<_> = self
			.apps
			.iter()
			.filter(|app| app.matches_selector(selector))
			.filter_map(|app| {
				let id = app.desktop_id().ok()?;
				let entry = visible.iter().find(|entry| entry.id == id)?;
				Some(Choice {
					label: format!("Spustiť aplikáciu {} · {}", entry.name, id.as_str()),
					target: Target::App(id, expires),
				})
			})
			.collect();
		if choices.is_empty() {
			self.error = Some("Aplikáciu som nenašla. Skontroluj názov alebo inštaláciu.".into());
		} else {
			self.proposal = Proposal::options(choices);
		}
		Task::none()
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn generic_aliases_and_frozen_scope_preserve_every_ambiguous_match() {
		let window = |id, app: &str| Window {
			handle: Handle(id),
			app_id: app.into(),
			title: "Poznámky".into(),
			preview: false,
			active: id == 2,
		};
		let apps = [App::sample("Editor"), App::sample("Term")];
		let windows = [window(1, "Editor"), window(2, "Term"), window(3, "Editor")];
		let find = |selected: &[Handle], query| candidates(&apps, &windows, selected, query);
		assert_eq!(find(&[], "editor"), [Handle(1), Handle(3)]);
		assert_eq!(find(&[], "@active"), [Handle(2)]);
		assert_eq!(find(&[Handle(3)], "poznamky"), [Handle(3)]);
		assert_eq!(find(&[Handle(1)], "@selected"), [Handle(1)]);
		assert!(find(&[], "@selected").is_empty());
		assert!(find(&[Handle(1)], "@active").is_empty());
		assert!(find(&[Handle(4)], "@choose").is_empty());
		assert_eq!(
			app_groups(&apps, &windows, &[], "editor"),
			[vec![Handle(1), Handle(3)]]
		);
		assert!(app_groups(&apps, &windows, &[], "poznamky").is_empty());
		assert_eq!(app_groups(&apps, &windows, &[], "e").len(), 2);
		assert_eq!(
			app_groups(&apps, &windows, &[Handle(3)], "editor"),
			[vec![Handle(3)]]
		);
		assert!(app_groups(&apps, &windows, &[Handle(4)], "@selected").is_empty());
	}
}
