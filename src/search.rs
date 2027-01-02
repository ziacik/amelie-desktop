//! Search locally. Group membership is frozen only when the user attaches it.
use crate::{
	Desktop, Msg, Proposal,
	catalog::{self, App},
};
use amelie_desktop::focus::{Handle, Window};
use iced::{Task, widget::operation};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
	Window(Handle),
	App(usize),
}

#[derive(Debug, PartialEq, Eq)]
pub enum Pending {
	FirstMatch,
	Open(usize),
}

#[derive(Default)]
pub struct Local {
	pub live: Vec<Window>,
	pub groups: Vec<Group>,
	pub attached: Option<Attachment>,
	pub stale: bool,
	pub received: bool,
	pub pending: Option<Pending>,
}

pub struct Group {
	pub name: String,
	pub app: Option<usize>,
	pub items: Vec<Window>,
	pub start: usize,
}

pub struct Attachment {
	pub name: String,
	pub handles: Vec<Handle>,
	query: String,
}

impl Local {
	pub fn single_window(&self, app_id: &str) -> Option<Handle> {
		let mut matching = self.live.iter().filter(|w| w.app_id == app_id);
		let handle = matching.next()?.handle;
		matching.next().is_none().then_some(handle)
	}

	pub fn count(&self) -> usize {
		self.groups.last().map_or(0, |g| g.start + g.items.len())
	}

	pub fn selection(&self) -> &[Handle] {
		self.attached.as_ref().map_or(&[], |a| &a.handles)
	}

	fn filter(&mut self, apps: &[App], query: &str, results: &[usize]) {
		self.groups.clear();
		if let Some(attached) = &self.attached {
			// A replacement with the same title or application is still a new target.
			let items: Option<Vec<_>> = attached
				.handles
				.iter()
				.map(|handle| self.live.iter().find(|w| w.handle == *handle).cloned())
				.collect();
			if let Some(items) = items.filter(|_| !self.stale) {
				self.groups.push(Group {
					name: attached.name.clone(),
					app: catalog::for_window(apps, &items[0].app_id),
					items,
					start: 0,
				});
			} else {
				self.stale = true;
			}
			return;
		}
		if query.trim().is_empty() {
			return;
		}
		let query = catalog::fold(query);
		for window in &self.live {
			let app = catalog::for_window(apps, &window.app_id);
			let name = app
				.map(|i| apps[i].name.as_str())
				.unwrap_or(if window.app_id.is_empty() {
					"Okno"
				} else {
					&window.app_id
				});
			let terms = catalog::fold(&format!("{name} {} {}", window.app_id, window.title));
			if !app.is_some_and(|i| results.contains(&i))
				&& !query.split_whitespace().all(|word| terms.contains(word))
			{
				continue;
			}
			if let Some(group) = self.groups.iter_mut().find(|g| {
				!window.app_id.is_empty() && g.items[0].app_id.eq_ignore_ascii_case(&window.app_id)
			}) {
				group.items.push(window.clone());
			} else {
				self.groups.push(Group {
					name: name.into(),
					app,
					items: vec![window.clone()],
					start: 0,
				});
			}
		}
		let mut start = 0;
		for group in &mut self.groups {
			group.start = start;
			start += group.items.len();
		}
	}
}

impl Desktop {
	pub fn result_count(&self) -> usize {
		self.local.count() + self.results.len()
	}

	pub fn group_at(&self, index: usize) -> Option<&Group> {
		self.local
			.groups
			.iter()
			.find(|g| (g.start..g.start + g.items.len()).contains(&index))
	}

	pub fn target(&self, index: usize) -> Option<Target> {
		if let Some(group) = self.group_at(index) {
			return Some(Target::Window(group.items[index - group.start].handle));
		}
		self.results
			.get(index.checked_sub(self.local.count())?)
			.copied()
			.map(Target::App)
	}

	pub fn selected_app(&self) -> Option<usize> {
		match self.target(self.selected)? {
			Target::Window(_) => self.group_at(self.selected)?.app,
			Target::App(i) => Some(i),
		}
	}

	pub fn refresh_results(&mut self) {
		self.results = if self.local.attached.is_some() {
			Vec::new()
		} else if self.catalog {
			self.home.catalog(self.apps.len())
		} else if self.query.trim().is_empty() {
			self.home.items()
		} else {
			catalog::search(&self.apps, &self.query)
		};
		self.local.filter(&self.apps, &self.query, &self.results);
	}

	pub fn pin(&mut self, index: usize, before: Option<usize>) -> Task<Msg> {
		self.local.pending = None;
		self.local.stale = false;
		self.hovered = None;
		self.hover_start = None;
		match self.home.edit(
			&self.apps,
			index,
			before,
			self.mode == crate::Mode::Launcher,
		) {
			Ok(home) => {
				self.home = home;
				self.error = None;
				self.refresh_results();
			}
			Err(error) => self.error = Some(error.message().into()),
		}
		// Follow the same app into its new section. An unpinned app may
		// fall outside the fourteen most frequent entries on the home page.
		self.selected = self
			.results
			.iter()
			.position(|&i| i == index)
			.map_or(0, |i| self.local.count() + i);
		self.reveal_selection()
	}

	pub fn windows(&mut self, windows: Vec<Window>) -> Task<Msg> {
		if !self.open {
			return Task::none();
		}
		let first = !self.local.received;
		self.local.received = true;
		self.local.live = windows;
		let pending = self
			.local
			.pending
			.take()
			.filter(|_| first && matches!(self.proposal, Proposal::Idle));
		if self.conversation.is_some() {
			return Task::none();
		}
		if let Some(Pending::Open(app)) = pending {
			return self.update(Msg::Open(app));
		}
		if self.query.trim().is_empty() && self.local.attached.is_none() {
			return Task::none();
		}
		let index = self.selected;
		let previous = self.target(index);
		self.refresh_results();
		self.hovered = None;
		self.selected = 0;
		if !first && let Some(previous) = previous {
			let found =
				(0..self.result_count()).find(|&index| self.target(index) == Some(previous));
			if let Some(index) = found {
				self.selected = index;
			} else {
				self.local.stale = true;
			}
		}
		if self.local.attached.is_some()
			&& self.local.stale
			&& !matches!(self.proposal, Proposal::Sending(_) | Proposal::Progress(_))
		{
			self.cancel_proposal();
		}
		if pending == Some(Pending::FirstMatch) {
			return self.update(Msg::Run);
		}
		if matches!(self.proposal, Proposal::Idle) {
			if !first && !self.local.stale && self.selected == index && previous.is_some() {
				// A browser may update its title while the user is scrolling.
				let grid = crate::grid::Grid::new(self, self.size);
				let end = (grid.result_height(self) - grid.viewport).max(0.);
				return if self.scroll_y > end {
					self.scroll(end)
				} else {
					Task::none()
				};
			}
			return self.reveal_selection();
		}
		Task::none()
	}

	pub fn attach(&mut self, index: usize) -> Task<Msg> {
		if self.local.attached.is_some() {
			return Task::none();
		}
		let Some(group) = self.group_at(index) else {
			return Task::none();
		};
		let selected = index - group.start;
		self.local.attached = Some(Attachment {
			name: group.name.clone(),
			handles: group.items.iter().map(|w| w.handle).collect(),
			query: self.query.clone(),
		});
		self.local.stale = false;
		self.search(String::new());
		self.selected = selected;
		Task::batch([operation::focus("query"), self.reveal_selection()])
	}

	pub fn detach(&mut self) -> Task<Msg> {
		let Some(attached) = self.local.attached.take() else {
			return Task::none();
		};
		let query = if self.query.is_empty() {
			attached.query
		} else {
			self.query.clone()
		};
		self.search(query);
		Task::batch([operation::focus("query"), self.scroll(0.)])
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::{
		Mode,
		catalog::{App, Home},
	};

	fn window(id: u64, app: &str, title: &str) -> Window {
		Window {
			handle: Handle(id),
			active: id == 1,
			app_id: app.into(),
			title: title.into(),
			preview: false,
		}
	}

	fn desktop() -> Desktop {
		let mut d = Desktop::with_apps(
			Mode::Preview,
			vec![App::sample("Editor"), App::sample("Firefox")],
			Home::default(),
		);
		let _ = d.update(Msg::Windows(vec![
			window(1, "firefox", "Žltý zošit"),
			window(2, "editor", "Žltý zošit"),
			window(3, "firefox", "Žltý zošit"),
			window(4, "org.example.viewer", "Obraz"),
		]));
		d
	}

	#[test]
	fn separate_targets_for_identical_titles_and_installed_app() {
		let mut d = desktop();
		d.search("ZLTY".into());
		assert_eq!(d.local.groups.len(), 2);
		assert_eq!(d.target(0), Some(Target::Window(Handle(1))));
		assert_eq!(d.target(1), Some(Target::Window(Handle(3))));
		assert_eq!(d.target(2), Some(Target::Window(Handle(2))));
		d.search("fire".into());
		assert_eq!(d.target(0), Some(Target::Window(Handle(1))));
		assert_eq!(d.target(2), Some(Target::App(1)));
		let _ = d.update(Msg::Step(1));
		assert_eq!(d.selected, 1);
		let _ = d.update(Msg::Step(1));
		assert_eq!(d.selected, 2);
		d.search("viewer obraz".into());
		assert_eq!(d.target(0), Some(Target::Window(Handle(4))));
		assert_eq!(d.selected_app(), None);
	}

	#[test]
	fn attached_handles_survive_typing_but_never_follow_a_replacement() {
		let mut d = desktop();
		d.search("fire".into());
		let _ = d.update(Msg::Catalog);
		assert_eq!(d.query, "");
		assert_eq!(d.local.selection(), [Handle(1), Handle(3)]);
		let _ = d.update(Msg::Horizontal(1));
		assert_eq!(d.target(d.selected), Some(Target::Window(Handle(3))));
		d.search("Aktivuj Firefox".into());
		let _ = d.update(Msg::Windows(vec![
			window(5, "firefox", "Žltý zošit"),
			window(3, "firefox", "Nový názov"),
			window(1, "firefox", "Žltý zošit"),
		]));
		assert_eq!(d.local.selection(), [Handle(1), Handle(3)]);
		assert_eq!(d.local.groups[0].items[1].title, "Nový názov");
		let _ = d.update(Msg::Windows(vec![
			window(5, "firefox", "Žltý zošit"),
			window(3, "firefox", "Nový názov"),
		]));
		assert!(d.local.stale);
		assert_eq!(d.target(0), None);
		let _ = d.update(Msg::Ask);
		assert!(matches!(d.proposal, Proposal::Idle));
		d.search(String::new());
		let _ = d.update(Msg::Detach);
		assert_eq!(d.query, "fire");
		assert!(d.local.selection().is_empty());
		assert_eq!(d.target(0), Some(Target::Window(Handle(5))));
	}

	#[test]
	fn early_app_selection_is_distinct_from_a_card_and_can_be_cancelled() {
		let mut d = Desktop::with_apps(
			Mode::Launcher,
			vec![App::sample("org.test.Example")],
			Home::default(),
		);
		let (tx, rx) = std::sync::mpsc::sync_channel(4);
		d.connection = Some(tx);
		let _ = d.update(Msg::Open(0));
		assert_eq!(d.local.pending, Some(Pending::Open(0)));
		assert!(d.open && d.error.is_none());
		d.search("new query".into());
		let _ = d.update(Msg::Windows(vec![window(1, "org.test.Example", "Example")]));
		assert_eq!(d.local.pending, None);
		assert!(rx.try_recv().is_err() && d.error.is_none());
		assert_eq!(d.local.single_window("org.test.Example"), Some(Handle(1)));
		assert_eq!(d.local.single_window("org.test.example"), None);
		assert_eq!(d.local.single_window("Example"), None);
		d.local.live.push(window(2, "org.test.Example", "Other"));
		assert_eq!(d.local.single_window("org.test.Example"), None);
	}

	#[test]
	fn quick_enter_waits_for_the_first_window_list_instead_of_launching_the_app() {
		let mut d =
			Desktop::with_apps(Mode::Preview, vec![App::sample("Firefox")], Home::default());
		let (tx, rx) = std::sync::mpsc::sync_channel(4);
		d.connection = Some(tx);
		d.search("fire".into());
		let _ = d.update(Msg::Run);
		assert!(d.open && d.error.is_none());
		let _ = d.update(Msg::Windows(vec![window(1, "firefox", "Inbox")]));
		assert_eq!(
			rx.try_recv().unwrap(),
			amelie_desktop::focus::Request::Activate(Handle(1))
		);
		assert!(rx.try_recv().is_err());
	}

	#[test]
	fn closing_before_the_first_list_cancels_pending_activation() {
		let mut d = Desktop::with_apps(Mode::Launcher, vec![], Home::default());
		let (tx, rx) = std::sync::mpsc::sync_channel(4);
		d.connection = Some(tx);
		d.search("fire".into());
		let _ = d.update(Msg::Run);
		assert_eq!(d.local.pending, Some(Pending::FirstMatch));
		let _ = d.update(Msg::Close);
		let _ = d.update(Msg::Windows(vec![window(1, "firefox", "Inbox")]));
		assert!(rx.try_recv().is_err());
	}

	#[test]
	fn a_title_update_does_not_scroll_away_from_the_rows_being_browsed() {
		let mut d = desktop();
		d.size = iced::Size::new(540., 480.);
		d.search("fire".into());
		let _ = d.update(Msg::Scrolled(100.));
		let mut live = d.local.live.clone();
		live[0].title = "Inbox".into();
		let _ = d.update(Msg::Windows(live));
		assert_eq!(d.scroll_y, 100.);
	}

	#[test]
	fn only_explicit_confirmation_can_request_a_proposal_for_the_attached_windows() {
		let mut d = desktop();
		let (tx, rx) = std::sync::mpsc::sync_channel(4);
		d.connection = Some(tx);
		d.planner = Some(crate::Planner::Codex);
		d.search("fire".into());
		let _ = d.update(Msg::Attach(vec![Handle(1), Handle(3)]));
		d.search("Aktivuj Firefox".into());
		let _ = d.update(Msg::Ask);
		assert!(matches!(d.proposal, Proposal::Share));
		assert!(rx.try_recv().is_err());
		let _ = d.update(Msg::Run);
		let mut live = d.local.live.clone();
		live.insert(0, window(10, "firefox", "Inbox"));
		let _ = d.update(Msg::Windows(live));
		let _ = d.update(Msg::Proposed(d.generation, Ok(crate::Intent::Fixture)));
		assert_eq!(
			rx.try_recv().unwrap(),
			amelie_desktop::focus::Request::Propose(
				amelie_desktop::focus::Operation::Activate,
				vec![Handle(1), Handle(3)]
			)
		);
		assert!(rx.try_recv().is_err());
	}

	#[test]
	fn keep_the_highlight_on_refresh_and_require_reselection_on_close() {
		let mut d = desktop();
		d.search("fire".into());
		let _ = d.update(Msg::Step(1));
		let _ = d.update(Msg::Windows(vec![window(3, "firefox", "Inbox")]));
		assert_eq!(d.target(d.selected), Some(Target::Window(Handle(3))));
		let _ = d.update(Msg::Windows(vec![window(8, "firefox", "Inbox")]));
		assert!(d.local.stale);
		let _ = d.update(Msg::Run);
		assert!(d.open && !d.waiting && d.local.stale);
		let _ = d.update(Msg::Step(1));
		assert!(!d.local.stale);
		assert_eq!(d.target(d.selected), Some(Target::Window(Handle(8))));
	}
}
