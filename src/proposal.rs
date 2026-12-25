use crate::provider::Provider;
use crate::{Desktop, Msg};
use iced::Task;
use std::{
	io::{self, BufRead, BufReader, Write},
	os::{fd::AsFd, unix::net::UnixStream},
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

#[derive(Clone)]
pub enum Reply {
	Choices(Vec<String>),
	Activated,
	Error(&'static str),
}

impl std::fmt::Debug for Reply {
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		f.write_str("Focus reply")
	}
}

fn exchange(choice: u8) -> io::Result<Reply> {
	let stream = UnixStream::from(io::stdin().as_fd().try_clone_to_owned()?);
	stream.set_read_timeout(Some(Duration::from_secs(2)))?;
	read_reply(stream, choice)
}

fn read_reply(mut stream: UnixStream, choice: u8) -> io::Result<Reply> {
	stream.write_all(&[choice])?;
	let mut lines = BufReader::new(stream).lines();
	let mut rows = Vec::new();
	loop {
		let row = lines.next().ok_or(io::ErrorKind::UnexpectedEof)??;
		if row.is_empty() {
			break;
		}
		rows.push(row);
	}
	Ok(match rows.first().map(String::as_str) {
		Some("ok") if choice != 0 => Reply::Activated,
		Some("stale") => Reply::Error("Okno už nie je otvorené. Vyber iné."),
		Some("expired") => Reply::Error("Čas na potvrdenie vypršal. Skús to znova."),
		Some("denied") => Reply::Error("Akcia nie je povolená."),
		None => Reply::Error("Žiadne zodpovedajúce okno nie je otvorené."),
		_ if choice == 0 => Reply::Choices(rows),
		_ => return Err(io::ErrorKind::InvalidData.into()),
	})
}

impl Desktop {
	pub fn request(&mut self, choice: u8) -> Task<Msg> {
		self.waiting = true;
		self.error = None;
		self.proposal = if choice == 0 {
			Proposal::Loading
		} else {
			Proposal::Sending
		};
		let (tx, rx) = futures::channel::oneshot::channel();
		std::thread::spawn(move || {
			let _ = tx.send(exchange(choice));
		});
		Task::perform(
			async move { rx.await.ok().and_then(Result::ok) },
			Msg::Planned,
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
		let (stream, _silent_planner) = UnixStream::pair().unwrap();
		stream
			.set_read_timeout(Some(Duration::from_millis(20)))
			.unwrap();
		let reply = read_reply(stream, 0);
		assert!(matches!(
			reply.as_ref().unwrap_err().kind(),
			io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
		));
		let _ = d.update(Msg::Planned(reply.ok()));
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
