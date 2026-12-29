use crate::provider::Provider;
use crate::{Desktop, Msg};
use amelie_desktop::focus::{Event, Request, receive, send};
use iced::Task;
use std::{
	io,
	os::{fd::AsFd, unix::net::UnixStream},
	sync::mpsc,
	time::Duration,
};

#[derive(Default)]
pub enum Proposal {
	#[default]
	Idle,
	Share,
	Planning {
		_handle: iced::task::Handle,
	},
	Loading,
	Choose(Vec<String>, usize),
	Review(String, u8),
	Sending,
}

pub fn connect() -> io::Result<(mpsc::SyncSender<Request>, Task<Msg>)> {
	let mut reader = UnixStream::from(io::stdin().as_fd().try_clone_to_owned()?);
	let mut writer = reader.try_clone()?;
	let (requests, outgoing) = mpsc::sync_channel::<Request>(16);
	let (tx, rx) = futures::channel::mpsc::unbounded();
	std::thread::spawn(move || {
		for request in outgoing {
			if send(&mut writer, &request).is_err() {
				break;
			}
		}
	});
	std::thread::spawn(move || {
		while let Ok(event) = receive(&mut reader) {
			let message = match event {
				Event::Windows(windows) => Msg::Windows(windows),
				Event::Reply(reply) => Msg::Planned(Some(reply)),
			};
			if tx.unbounded_send(message).is_err() {
				return;
			}
		}
		let _ = tx.unbounded_send(Msg::DismissFocus);
	});
	Ok((requests, Task::stream(rx)))
}

impl Desktop {
	pub fn request(&mut self, request: Request) -> Task<Msg> {
		if self.waiting {
			return Task::none();
		}
		let discovery = matches!(request, Request::ProposeActivation(_));
		if !self
			.connection
			.as_ref()
			.is_some_and(|channel| channel.try_send(request).is_ok())
		{
			self.error = Some("Okná nie sú dostupné. Skús znova otvoriť Focus.".into());
			self.proposal = Proposal::Idle;
			return Task::none();
		}
		self.waiting = true;
		self.error = None;
		self.proposal = if discovery {
			Proposal::Loading
		} else {
			Proposal::Sending
		};
		self.generation += 1;
		let id = self.generation;
		Task::perform(
			async { tokio::time::sleep(Duration::from_secs(2)).await },
			move |_| Msg::Timeout(id),
		)
	}

	pub fn ask(&mut self) -> Task<Msg> {
		let Some(provider) = self.planner else {
			self.error = Some("AI je vypnutá.".into());
			return Task::none();
		};
		if self.query.trim().is_empty() || self.query.len() > 2048 {
			self.error = Some("Zadaj krátku požiadavku.".into());
			return Task::none();
		}
		self.error = None;
		if matches!(provider, crate::Planner::Codex) {
			if self.query.chars().count() > 120 || self.query.chars().any(char::is_control) {
				self.error = Some("Zadaj jeden riadok do 120 znakov.".into());
				return Task::none();
			}
			self.proposal = Proposal::Share;
			return Task::none();
		}
		self.plan(provider)
	}
	pub fn plan(&mut self, provider: crate::Planner) -> Task<Msg> {
		self.generation += 1;
		let id = self.generation;
		let (task, handle) = Task::perform(provider.propose(self.query.clone()), move |plan| {
			Msg::Proposed(id, plan)
		})
		.abortable();
		self.proposal = Proposal::Planning {
			_handle: handle.abort_on_drop(),
		};
		task
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::{Mode, catalog::App};
	use amelie_desktop::focus::Reply;

	#[test]
	fn cancelled_model_cannot_replace_new_plan() {
		let mut d = Desktop::new(Mode::Panel);
		d.mode = Mode::Launcher;
		d.open = true;
		d.planner = Some(crate::Planner::Codex);
		d.search("Firefox".into());
		let _ = d.update(Msg::Ask);
		assert!(matches!(d.proposal, Proposal::Share));
		assert_eq!(d.generation, 0);
		let _ = d.update(Msg::Close);
		assert_eq!(d.generation, 0);
		let _ = d.update(Msg::Ask);
		let _first = d.update(Msg::Run);
		let old = d.generation;
		let _ = d.update(Msg::Close);
		let _ = d.update(Msg::Ask);
		let _second = d.update(Msg::Run);
		let _ = d.update(Msg::Proposed(old, Ok(crate::Intent::ActivateFirefox)));
		assert!(matches!(d.proposal, Proposal::Planning { .. }));
		assert!(!d.waiting);
		d.search("editor".into());
		let _ = d.update(Msg::Proposed(
			d.generation,
			Ok(crate::Intent::ActivateFirefox),
		));
		assert!(matches!(d.proposal, Proposal::Idle));
		assert!(!d.waiting);
	}

	#[test]
	fn search_survives_disabled_cancelled_and_timed_out_plans() {
		let mut d = Desktop::new(Mode::Panel);
		d.mode = Mode::Launcher;
		d.open = true;
		d.apps = vec![App::sample("Editor"), App::sample("Firefox")];
		let _ = d.update(Msg::Ask);
		assert!(d.error.is_some());
		d.search("fire".into());
		assert_eq!(d.results, [1]);
		d.planner = Some(crate::Planner::Fixture);
		d.proposal = Proposal::Loading;
		d.waiting = true;
		let _ = d.update(Msg::Close);
		let _ = d.update(Msg::Planned(Some(Reply::Choices(vec!["A".into()]))));
		assert!(matches!(d.proposal, Proposal::Idle));
		d.proposal = Proposal::Loading;
		d.waiting = true;
		let _ = d.update(Msg::Timeout(d.generation + 1));
		assert!(d.waiting && d.planner.is_some());
		let _ = d.update(Msg::Timeout(d.generation));
		assert!(d.planner.is_none());
		assert!(d.error.is_some());
		d.search("edi".into());
		assert_eq!(d.results, [0]);
	}

	#[test]
	fn duplicate_choice_requires_separate_confirmation() {
		let mut d = Desktop::new(Mode::Panel);
		d.mode = Mode::Launcher;
		d.open = true;
		d.proposal = Proposal::Loading;
		let _ = d.update(Msg::Planned(Some(Reply::Choices(vec![
			"A".into(),
			"B".into(),
		]))));
		let _ = d.update(Msg::Step(1));
		let _ = d.update(Msg::Run);
		assert!(matches!(&d.proposal,Proposal::Review(label,2) if label=="B"));
		let _ = d.update(Msg::Close);
		assert!(matches!(d.proposal, Proposal::Idle));
		assert!(!d.waiting);
	}
}
