//! Single-use local authorization for the synthetic Focus exercise.
mod documents;
mod planner;
pub mod reader;
#[cfg(test)]
mod tests;
pub mod view;

use crate::{
	Desktop, Msg, Proposal,
	catalog::{actions, sample::Reader},
};
use amelie_actions::{Action, ActionError, Approval, Grants, Outcome};
use amelie_desktop::focus::{Reply, Request};
use documents::{Match, Samples};
use iced::{Task, widget::operation};
use std::{
	fs::File,
	time::{Duration, Instant, SystemTime},
};

pub const QUERY: &str = "Otvor mi nedávny životopis.";
const EXPIRED: &str = "Čas na potvrdenie vypršal. Skús to znova.";
const DENIED: &str = "Prístup bol zrušený. Skús to znova.";
const UNAVAILABLE: &str = "Ukážkový čítač nie je dostupný.";
const CHANGED: &str = "Súbor alebo čítač sa zmenil. Vyber ich znova.";
const LIFETIME: Duration = Duration::from_secs(60);

#[derive(Clone, Copy)]
pub enum Source {
	Fixture,
	CodexLab,
}

impl Source {
	pub fn selected() -> Self {
		if std::env::var_os("AMELIE_RECENT_PLANNER").as_deref() == Some("codex".as_ref()) {
			Self::CodexLab
		} else {
			Self::Fixture
		}
	}
}

enum Phase {
	Share,
	Planning { _handle: iced::task::Handle },
	Permission(Samples),
	CheckSearch(Samples),
	Choose(Samples, Vec<Match>, usize),
	Review(Samples, Match, Reader),
	CheckOpen(Action, Approval, Box<Approved>),
}

pub struct Review {
	until: Instant,
	phase: Phase,
}

// The grant can only be constructed here, after the second confirmation.
// It is consumed by value at the shared launch point, alongside a distinct
// short-lived approval for the receiving app.
pub struct Approved {
	samples: Samples,
	chosen: Match,
	reader: Reader,
	until: Instant,
}

impl Approved {
	pub fn open(self) -> Result<(Reader, File, Instant), ActionError> {
		if self.until <= Instant::now() {
			return Err(ActionError::TimedOut);
		}
		let file = self.samples.open(&self.chosen)?;
		Ok((self.reader, file, self.until))
	}
}

impl Desktop {
	pub fn ask_document(&mut self) -> Task<Msg> {
		if self.query != QUERY || self.local.attached.is_some() {
			self.error = Some(format!("Skúšobná požiadavka je „{QUERY}“"));
			return Task::none();
		}
		let until = Instant::now() + LIFETIME;
		let show = self.show_document(Review {
			until,
			phase: Phase::Share,
		});
		Task::batch([
			show,
			Task::perform(
				async move {
					tokio::time::sleep_until(until.into()).await;
				},
				move |_| Msg::ExpireDocument(until),
			),
		])
	}

	fn show_document(&mut self, review: Review) -> Task<Msg> {
		self.generation += 1;
		self.confirm_hover = false;
		self.proposal = Proposal::Document(Box::new(review));
		self.top_of_reply()
	}

	fn document_error(&mut self, reason: &str) -> Task<Msg> {
		self.cancel_proposal();
		self.error = Some(reason.into());
		Task::none()
	}

	pub fn expire_document(&mut self, until: Instant) -> Task<Msg> {
		if matches!(&self.proposal, Proposal::Document(r) if r.until == until && Instant::now() >= until)
		{
			return self.document_error(EXPIRED);
		}
		Task::none()
	}

	pub fn step_document(&mut self, n: isize) -> Task<Msg> {
		if let Proposal::Document(r) = &mut self.proposal
			&& let Phase::Choose(_, items, i) = &mut r.phase
		{
			*i = (*i as isize + n).rem_euclid(items.len() as isize) as usize;
			self.generation += 1;
			// The three possible rows fit together below the introduction.
			return operation::scroll_to("reply", operation::AbsoluteOffset { x: 0., y: f32::MAX });
		}
		Task::none()
	}

	fn check_document(&mut self, review: Review) -> Task<Msg> {
		// request() advances the generation. The reply must match this
		// specific check on the original, exclusive and unlocked Focus layer.
		let task = self.request(Request::CheckDocument(self.generation + 1));
		if self.waiting {
			self.proposal = Proposal::Document(Box::new(review));
		} else {
			self.dispatcher.cancel();
		}
		task
	}

	fn request_search_permission(&mut self, until: Instant) -> Task<Msg> {
		let Ok(samples) = Samples::create() else {
			return self.document_error("Ukážky sa nepodarilo pripraviť.");
		};
		self.show_document(Review {
			until,
			phase: Phase::Permission(samples),
		})
	}

	pub fn document_proposed(&mut self, id: u64, valid: bool) -> Task<Msg> {
		let Proposal::Document(r) = &self.proposal else {
			return Task::none();
		};
		if id != self.generation || !matches!(r.phase, Phase::Planning { .. }) {
			return Task::none();
		}
		if Instant::now() >= r.until {
			return self.document_error(EXPIRED);
		}
		if !valid || self.query != QUERY || !matches!(self.trial, Some(Source::CodexLab)) {
			return self.document_error("Miestna skúška zlyhala. Skontroluj Codex a Bubblewrap.");
		}
		// Create this review's samples only after the provider exits.
		self.request_search_permission(r.until)
	}

	pub fn decide_document(&mut self, revision: u64, index: Option<usize>) -> Task<Msg> {
		if self.waiting
			|| revision != self.generation
			|| !matches!(&self.proposal, Proposal::Document(r) if !matches!(r.phase, Phase::Planning { .. }))
		{
			return Task::none();
		}
		let Proposal::Document(review) = std::mem::take(&mut self.proposal) else {
			unreachable!()
		};
		let Review { until, phase } = *review;
		if Instant::now() >= until {
			return self.document_error(EXPIRED);
		}
		let next = match phase {
			Phase::Share if index.is_none() && self.query == QUERY => match self.trial {
				Some(Source::Fixture) => return self.request_search_permission(until),
				Some(Source::CodexLab) => {
					let id = self.generation + 1;
					let (task, handle) = Task::perform(planner::request(), move |valid| {
						Msg::DocumentProposed(id, valid)
					})
					.abortable();
					let phase = Phase::Planning {
						_handle: handle.abort_on_drop(),
					};
					return Task::batch([task, self.show_document(Review { until, phase })]);
				}
				None => return self.document_error(DENIED),
			},
			Phase::Permission(samples) if index.is_none() => {
				return self.check_document(Review {
					until,
					phase: Phase::CheckSearch(samples),
				});
			}
			Phase::Choose(samples, mut items, position) => {
				let i = index.unwrap_or(position);
				if i >= items.len() {
					return self.document_error(DENIED);
				}
				let Ok(reader) = Reader::current() else {
					return self.document_error(UNAVAILABLE);
				};
				Phase::Review(samples, items.remove(i), reader)
			}
			Phase::Review(samples, chosen, reader) if index.is_none() => {
				self.dispatcher.set_grants(Grants {
					mutate: true,
					..Grants::default()
				});
				let action = Action::LaunchApp {
					app: reader.app.clone(),
				};
				let Ok(approval) = self.dispatcher.approve(action.clone(), until) else {
					return self.document_error(DENIED);
				};
				let grant = Box::new(Approved {
					samples,
					chosen,
					reader,
					until,
				});
				return self.check_document(Review {
					until,
					phase: Phase::CheckOpen(action, approval, grant),
				});
			}
			_ => return self.document_error(DENIED),
		};
		self.show_document(Review { until, phase: next })
	}

	pub fn document_ready(&mut self, review: Review, reply: Option<Reply>) -> Task<Msg> {
		if !matches!(reply, Some(Reply::DocumentReady(id)) if id == self.generation) {
			return self.document_error(DENIED);
		}
		if Instant::now() >= review.until {
			return self.document_error(EXPIRED);
		}
		match review.phase {
			Phase::CheckSearch(samples) => {
				let Ok(found) = samples.search(SystemTime::now()) else {
					return self.document_error(CHANGED);
				};
				if found.is_empty() {
					return self
						.document_error("V priečinku Ukážky nie je žiadny nedávny životopis.");
				}
				self.show_document(Review {
					until: review.until,
					phase: Phase::Choose(samples, found, 0),
				})
			}
			Phase::CheckOpen(action, approval, grant) => {
				let result = self
					.dispatcher
					.agent(action, Some(&approval), move |action| {
						actions::deliver_sample(action, grant)
					});
				match result {
					Ok(Outcome::LaunchAccepted { .. }) => self.close(),
					Err(ActionError::TimedOut) => self.document_error(EXPIRED),
					Err(ActionError::LauncherUnavailable | ActionError::LaunchFailed) => {
						self.document_error(UNAVAILABLE)
					}
					_ => self.document_error(CHANGED),
				}
			}
			_ => self.document_error(DENIED),
		}
	}
}
