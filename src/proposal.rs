pub mod progress;
mod resolve;
use crate::provider::Provider;
use crate::{Desktop, Msg};
use amelie_actions::{Action, ActionError, Approval, DesktopId, Outcome};
use amelie_desktop::focus::{Event, Request, receive, send};
use amelie_desktop::focus::{Reply, Window};
use iced::Task;
use std::time::Instant;
use std::{
	io,
	os::{fd::AsFd, unix::net::UnixStream},
	sync::mpsc,
	time::Duration,
};

#[derive(Clone)]
pub enum Target {
	Window(u8),
	Steps(u8, Vec<String>),
	App(DesktopId, Instant),
}

#[derive(Clone)]
pub struct Choice {
	pub label: String,
	pub target: Target,
}

#[derive(Default)]
pub enum Proposal {
	#[default]
	Idle,
	Conversation,
	Share,
	Document(Box<crate::recent::Review>),
	Planning {
		_handle: iced::task::Handle,
		windows: Vec<Window>,
	},
	Loading,
	Choose(Vec<Choice>, usize),
	Review(Choice),
	Progress(progress::Progress),
	Sending(Option<(Action, Approval)>),
}

impl Proposal {
	fn options(mut rows: Vec<Choice>) -> Self {
		if rows.len() == 1 {
			Self::Review(rows.remove(0))
		} else {
			Self::Choose(rows, 0)
		}
	}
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
	pub fn cancel_proposal(&mut self) {
		if matches!(
			self.proposal,
			Proposal::Choose(..) | Proposal::Review(_) | Proposal::Loading | Proposal::Progress(_)
		) && let Some(channel) = &self.connection
		{
			let _ = channel.try_send(Request::Cancel);
		}
		self.dispatcher.cancel();
		self.proposal = if self.conversation.is_some() {
			Proposal::Conversation
		} else {
			Proposal::Idle
		};
	}

	pub fn request(&mut self, request: Request) -> Task<Msg> {
		if self.waiting {
			return Task::none();
		}
		let discovery = matches!(request, Request::Propose(..) | Request::Arrange(_));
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
			Proposal::Sending(None)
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
		if self.trial.is_some() {
			return self.ask_document();
		}
		if matches!(provider, crate::Planner::Codex) {
			if self.query.chars().any(char::is_control) {
				self.error = Some("Zadaj otázku v jednom riadku.".into());
				return Task::none();
			}
			if self.outbound().len() > crate::conversation::MAX_CONTEXT {
				self.error = Some("Rozhovor je príliš dlhý. Začni nový cez Ctrl+N.".into());
				return Task::none();
			}
			self.proposal = Proposal::Share;
			return self.top_of_reply();
		}
		self.plan(provider)
	}
	pub fn plan(&mut self, provider: crate::Planner) -> Task<Msg> {
		self.generation += 1;
		let id = self.generation;
		let input = self.outbound();
		let chat = self.conversation.is_some();
		let (task, handle) = Task::perform(
			async move {
				if chat {
					crate::provider::follow_up(&input).await
				} else {
					provider.propose(input).await
				}
			},
			move |plan| Msg::Proposed(id, plan),
		)
		.abortable();
		self.proposal = Proposal::Planning {
			_handle: handle.abort_on_drop(),
			windows: if chat {
				Vec::new()
			} else {
				self.local.live.clone()
			},
		};
		task
	}

	pub fn proposed(&mut self, id: u64, plan: crate::Plan) -> Task<Msg> {
		if id != self.generation || !matches!(self.proposal, Proposal::Planning { .. }) {
			return Task::none();
		}
		let Proposal::Planning { windows, .. } = std::mem::take(&mut self.proposal) else {
			unreachable!()
		};
		if self.conversation.is_some() {
			self.proposal = Proposal::Conversation;
		}
		match plan {
			Ok(crate::Intent::Answer { text }) => self.show_answer(text),
			Ok(_) if self.conversation.is_some() => {
				self.error = Some("V rozhovore sú dostupné len textové odpovede.".into());
				Task::none()
			}
			Ok(intent) => self.resolve(intent, &windows),
			Err(message) => {
				self.error = Some(message.into());
				Task::none()
			}
		}
	}

	pub fn confirm(&mut self, target: Target) -> Task<Msg> {
		match target {
			Target::Window(index) => self.request(Request::Confirm(index)),
			Target::Steps(index, steps) => self.start_steps(index, steps),
			Target::App(app, expires) => {
				let action = Action::LaunchApp { app };
				let Ok(approval) = self.dispatcher.approve(action.clone(), expires) else {
					self.proposal = Proposal::Idle;
					self.error = Some("Spustenie nie je povolené.".into());
					return Task::none();
				};
				// Require the original exclusive Focus layer on an unlocked seat.
				let task = self.request(Request::CheckLaunch);
				if self.waiting {
					self.proposal = Proposal::Sending(Some((action, approval)));
				} else {
					self.dispatcher.cancel();
				}
				task
			}
		}
	}

	pub fn planned(&mut self, reply: Option<Reply>) -> Task<Msg> {
		self.waiting = false;
		let current = std::mem::take(&mut self.proposal);
		match (reply, current) {
			(reply, Proposal::Document(review)) => return self.document_ready(*review, reply),
			(reply, Proposal::Progress(p)) => return self.progress(p, reply),
			(Some(Reply::Plans(plans)), Proposal::Loading)
				if (1..=255).contains(&plans.len())
					&& plans.iter().all(|p| (1..=64).contains(&p.len())) =>
			{
				self.proposal = Proposal::options(
					plans
						.into_iter()
						.zip(1u8..=255)
						.map(|(steps, index)| {
							let label = (1..)
								.zip(&steps)
								.map(|(i, label)| format!("{i}. {label}"))
								.collect::<Vec<_>>()
								.join("\n\n");
							Choice {
								label,
								target: Target::Steps(index, steps),
							}
						})
						.collect(),
				);
				return self.top_of_reply();
			}

			(None, old) => {
				self.planner = None;
				self.local = Default::default();
				self.refresh_results();
				self.selected = 0;
				if matches!(old, Proposal::Loading | Proposal::Sending(_)) {
					self.error =
						Some("Odpoveď neprišla. Vyhľadávanie aplikácií funguje ďalej.".into());
				}
			}
			(Some(Reply::Done), Proposal::Sending(None)) => return self.close(),
			(Some(Reply::Ready), Proposal::Sending(Some((action, approval)))) => {
				match self.dispatcher.agent(
					action,
					Some(&approval),
					crate::catalog::actions::execute,
				) {
					Ok(Outcome::LaunchAccepted { app }) => {
						if self.mode == crate::Mode::Launcher
							&& let Some(entry) = self
								.apps
								.iter()
								.find(|e| e.desktop_id().as_ref() == Ok(&app))
						{
							entry.record_launch();
						}
						return self.close();
					}
					Err(ActionError::TimedOut) => {
						self.error = Some("Čas na potvrdenie vypršal. Skús to znova.".into())
					}
					Err(ActionError::MissingApp) => {
						self.error = Some("Aplikácia už nie je dostupná. Otvor Focus znova.".into())
					}
					_ => self.error = Some("Spustenie zlyhalo. Skontroluj aplikáciu a GIO.".into()),
				}
			}
			(Some(Reply::Choices(rows)), Proposal::Loading) if (1..=255).contains(&rows.len()) => {
				self.proposal = Proposal::options(
					rows.into_iter()
						.zip(1u8..=255)
						.map(|(label, index)| Choice {
							label,
							target: Target::Window(index),
						})
						.collect(),
				);
			}
			(_, Proposal::Idle) => {}
			(Some(reply), _) => {
				let message = reason(reply);
				self.error = Some(message.into());
			}
		}
		self.dispatcher.cancel();
		Task::none()
	}
}

fn reason(reply: Reply) -> &'static str {
	match reply {
		Reply::Stale => "Okno už nie je otvorené. Vyber iné.",
		Reply::Unconfirmed => "Výsledok akcie sa nepodarilo overiť. Skontroluj okno.",
		Reply::InvalidTargets => "Skontroluj veľkosť a výber okien alebo spresni požiadavku.",
		Reply::Expired => "Čas na potvrdenie vypršal. Skús to znova.",
		Reply::NoMatch => "Žiadne zodpovedajúce okno nie je otvorené.",
		Reply::MissingOutput => "Monitor nie je dostupný. Skontroluj pripojenie a vyber iný.",
		Reply::Fullscreen => "Najprv ukonči režim celej obrazovky.",
		Reply::Minimized => "Najprv obnov minimalizované okno.",
		_ => "Akcia nie je povolená.",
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
		let _ = d.update(Msg::Proposed(old, Ok(crate::Intent::Fixture)));
		assert!(matches!(d.proposal, Proposal::Planning { .. }));
		assert!(!d.waiting);
		d.search("editor".into());
		let _ = d.update(Msg::Proposed(d.generation, Ok(crate::Intent::Fixture)));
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
		assert!(
			matches!(&d.proposal,Proposal::Review(Choice {label, target: Target::Window(2)}) if label=="B")
		);
		let _ = d.update(Msg::Close);
		assert!(matches!(d.proposal, Proposal::Idle));
		assert!(!d.waiting);
	}
}
