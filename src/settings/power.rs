//! Profile changes belong to Settings. They never touch session lock or suspend.
mod profiles;
#[cfg(test)]
mod tests;
mod view;

use super::{
	Message, Named, Page, Settings, Target, Task,
	bus::{Failure, Result},
};
use crate::battery::{self, Battery};
use std::{
	fs,
	path::Path,
	time::{Duration, Instant},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Profile {
	Saver,
	Balanced,
	Performance,
}

impl Profile {
	const ALL: [Self; 3] = [Self::Saver, Self::Balanced, Self::Performance];

	fn name(self) -> &'static str {
		match self {
			Self::Saver => "power-saver",
			Self::Balanced => "balanced",
			Self::Performance => "performance",
		}
	}

	fn label(self) -> &'static str {
		match self {
			Self::Saver => "Úsporný",
			Self::Balanced => "Vyvážený",
			Self::Performance => "Výkonný",
		}
	}
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Status {
	Normal,
	Inhibited,
	Reduced,
	Temperature,
	Lap,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Profiles {
	api: profiles::Api,
	owner: String,
	choices: Vec<Profile>,
	active: Profile,
	status: Status,
	held: bool,
}

impl Profiles {
	fn enabled(&self, target: Profile) -> bool {
		self.choices.contains(&target)
			&& !(target == Profile::Performance && self.status == Status::Inhibited)
	}

	fn selectable(&self) -> impl Iterator<Item = Profile> + '_ {
		self.choices.iter().copied().filter(|p| self.enabled(*p))
	}
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) struct Supply {
	battery: Option<Battery>,
	connected: Option<bool>,
}

impl Supply {
	fn read(root: &Path) -> Self {
		let mut connected = None;
		let Ok(entries) = fs::read_dir(root) else {
			return Self::default();
		};
		for entry in entries.flatten() {
			let path = entry.path();
			let field = |key| fs::read_to_string(path.join(key)).unwrap_or_default();
			if field("scope").trim() == "Device"
				|| !matches!(
					field("type").trim(),
					"Mains" | "USB" | "USB_C" | "USB_PD" | "USB_PD_DRP" | "Wireless"
				) {
				continue;
			}
			match field("online").trim() {
				"1" | "2" => {
					connected = Some(true);
					break;
				}
				"0" => connected = Some(false),
				_ => {}
			}
		}
		Self {
			battery: battery::read(root),
			connected,
		}
	}
}

#[derive(Clone, Debug)]
pub(super) enum Event {
	Choose(u64, Profile),
	Loaded(u64, Supply, Box<Result<Profiles>>, Option<Failure>),
}

#[derive(Default)]
pub(super) struct Model {
	id: u64,
	supply: Option<Supply>,
	list: Option<Profiles>,
	unavailable: Option<Failure>,
	change_error: Option<Failure>,
	writing: Option<Profile>,
	task: Option<iced::task::Handle>,
	next: Option<Instant>,
}

impl Model {
	pub(super) fn leave(&mut self) {
		*self = Self {
			id: self.id + 1,
			..Self::default()
		};
	}

	pub(super) fn selected(&self) -> Option<Profile> {
		let list = self.list.as_ref()?;
		if list.enabled(list.active) {
			Some(list.active)
		} else {
			list.selectable().next()
		}
	}

	pub(super) fn key(&self, current: Profile, key: Named, activate: bool) -> Option<Message> {
		let list = self.list.as_ref()?;
		let options: Vec<_> = list.selectable().collect();
		let i = options.iter().position(|p| *p == current)?;
		if activate {
			return Some(self.choose(current));
		}
		let count = options.len();
		Some(Message::Focus(Target::Profile(
			options[match key {
				Named::Home => 0,
				Named::End => count - 1,
				Named::ArrowDown => (i + 1) % count,
				Named::ArrowUp => (i + count - 1) % count,
				_ => return None,
			}],
		)))
	}

	fn choose(&self, target: Profile) -> Message {
		Message::Power(Event::Choose(self.id, target))
	}

	pub(super) fn poll(&mut self) -> Task<Message> {
		if self.task.is_some() || self.next.is_some_and(|t| t > Instant::now()) {
			return Task::none();
		}
		self.request(None)
	}

	fn request(&mut self, change: Option<(Profiles, Profile)>) -> Task<Message> {
		self.writing = change.as_ref().map(|(_, p)| *p);
		let id = self.id;
		let (task, handle) = Task::perform(
			async move {
				let supply = tokio::task::spawn_blocking(|| {
					Supply::read(Path::new("/sys/class/power_supply"))
				});
				let (profiles, failed) = profiles::sample(change).await;
				(supply.await.unwrap_or_default(), profiles, failed)
			},
			move |(supply, profiles, failed)| {
				Message::Power(Event::Loaded(id, supply, Box::new(profiles), failed))
			},
		)
		.abortable();
		self.task = Some(handle.abort_on_drop());
		task
	}
}

impl Settings {
	pub(super) fn power_update(&mut self, event: Event) -> Task<Message> {
		let m = &mut self.power;
		match event {
			Event::Choose(id, target) if id == m.id && m.writing.is_none() => {
				let Some(list) = m.list.as_ref().filter(|l| l.enabled(target)) else {
					return Task::none();
				};
				self.focus = Target::Profile(target);
				m.change_error = None;
				if list.active != target {
					m.id += 1;
					return m.request(Some((list.clone(), target)));
				}
			}
			Event::Loaded(id, supply, profiles, failed) if id == m.id => {
				m.task = None;
				m.next = Some(Instant::now() + Duration::from_secs(2));
				m.supply = Some(supply);
				let profiles = *profiles;
				let changed = m.list.as_ref() != profiles.as_ref().ok();
				if changed {
					m.id += 1;
					m.change_error = None;
				}
				if m.writing.take().is_some() {
					m.change_error = failed;
				}
				m.unavailable = profiles.as_ref().err().copied();
				m.list = profiles.ok();
				if let Target::Profile(target) = self.focus
					&& m.list.as_ref().is_none_or(|list| !list.enabled(target))
				{
					self.focus = Target::Page(Page::Power);
				}
			}
			_ => {}
		}
		Task::none()
	}
}

pub(super) fn examples() -> Vec<(&'static str, Settings)> {
	use crate::battery::State;
	use amelie_desktop::theme::Motion;
	let state = || {
		let mut s = Settings::new(Motion::Reduced);
		s.page = Page::Power;
		s.focus = Target::Profile(Profile::Saver);
		s.power.supply = Some(Supply {
			battery: Some(Battery {
				percent: Some(82),
				state: State::Charging,
			}),
			connected: Some(true),
		});
		s.power.list = Some(Profiles {
			api: profiles::CURRENT,
			owner: ":1.1".into(),
			choices: Profile::ALL.to_vec(),
			active: Profile::Balanced,
			status: Status::Normal,
			held: false,
		});
		s
	};
	let mut small = state();
	small.size = iced::Size::new(560., 420.);
	small.power.supply = Some(Supply {
		battery: Some(Battery {
			percent: Some(14),
			state: State::Discharging,
		}),
		connected: Some(false),
	});
	let hot = small.power.list.as_mut().unwrap();
	hot.status = Status::Temperature;
	hot.active = Profile::Performance;
	let mut offline = state();
	offline.size = small.size;
	offline.focus = Target::Page(Page::Power);
	offline.power.supply = Some(Supply {
		battery: None,
		connected: Some(true),
	});
	offline.power.list = None;
	offline.power.unavailable = Some(Failure::Unavailable);
	let mut denied = state();
	denied.power.change_error = Some(Failure::Denied);
	vec![
		("power", state()),
		("power-small", small),
		("power-offline", offline),
		("power-denied", denied),
	]
}
