//! History belongs only to the current Focus. Review and transmission use
//! the same text, including every question and answer in the active thread.
use crate::{Desktop, Msg, Proposal};
use iced::{Task, widget::operation};
use std::fmt::Write;

pub const MAX_CONTEXT: usize = 64 * 1024;

#[derive(Default)]
pub struct Conversation {
	pub turns: Vec<(String, String)>,
}

impl Conversation {
	pub fn transcript(&self, draft: &str) -> String {
		let mut text = String::new();
		for (question, answer) in &self.turns {
			let _ = writeln!(text, "Ty\n{question}\n\nAmélie\n{answer}\n");
		}
		text.push_str("Ty\n");
		text.push_str(draft);
		text
	}
}

impl Desktop {
	pub fn outbound(&self) -> String {
		self.conversation
			.as_ref()
			.map_or_else(|| self.query.clone(), |chat| chat.transcript(&self.query))
	}

	pub fn show_answer(&mut self, text: String) -> Task<Msg> {
		let question = std::mem::take(&mut self.query);
		self.conversation
			.get_or_insert_default()
			.turns
			.push((question, text));
		self.local.attached = None;
		self.local.stale = false;
		self.proposal = Proposal::Conversation;
		self.error = None;
		self.top_of_reply()
	}

	pub fn top_of_reply(&self) -> Task<Msg> {
		Task::batch([
			operation::focus("query"),
			operation::scroll_to("reply", operation::AbsoluteOffset { x: 0., y: 0. }),
		])
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::{
		Intent, Mode, Planner,
		catalog::{App, Home},
	};

	fn desktop() -> Desktop {
		let mut d = Desktop::with_apps(Mode::Preview, vec![App::sample("Editor")], Home::default());
		d.planner = Some(Planner::Codex);
		d
	}

	fn submit(d: &mut Desktop, question: &str) -> (u64, Task<Msg>) {
		let _ = d.update(Msg::Search(question.into()));
		let _ = d.update(Msg::Ask);
		assert!(matches!(d.proposal, Proposal::Share));
		let task = d.update(Msg::Run);
		assert!(matches!(d.proposal, Proposal::Planning { .. }));
		(d.generation, task)
	}

	#[test]
	fn follow_up_reviews_all_text_and_only_a_new_chat_forgets_it() {
		let mut d = desktop();
		let (generation, _task) = submit(&mut d, "Koľko je tucet?");
		let _ = d.update(Msg::Proposed(
			generation,
			Ok(Intent::Answer {
				text: "Dvanásť.".into(),
			}),
		));
		assert!(matches!(d.proposal, Proposal::Conversation));
		assert!(d.query.is_empty());
		let _ = d.update(Msg::Search("A dva?".into()));
		assert_eq!(d.generation, generation);
		let _ = d.update(Msg::Ask);
		assert_eq!(
			d.outbound(),
			"Ty\nKoľko je tucet?\n\nAmélie\nDvanásť.\n\nTy\nA dva?"
		);
		let _ = d.update(Msg::Close);
		assert_eq!(d.query, "A dva?");
		assert!(matches!(d.proposal, Proposal::Conversation));
		let (next, _task) = submit(&mut d, "A dva?");
		let _ = d.update(Msg::Proposed(
			next,
			Ok(Intent::Answer {
				text: "Dvadsaťštyri.".into(),
			}),
		));
		assert_eq!(d.conversation.as_ref().unwrap().turns.len(), 2);
		let _ = d.update(Msg::NewWindow); // Ctrl+N inside a conversation
		assert_eq!(d.outbound(), "Ty\n");
		let _ = d.update(Msg::Close);
		assert!(d.conversation.is_none());
		assert!(matches!(d.proposal, Proposal::Idle));
	}

	#[test]
	fn chat_cannot_request_a_mutation_and_late_answers_cannot_replace_the_draft() {
		let mut d = desktop();
		let (tx, rx) = std::sync::mpsc::sync_channel(4);
		d.connection = Some(tx);
		d.conversation = Some(Conversation::default());
		d.proposal = Proposal::Conversation;
		let (id, _task) = submit(&mut d, "Čo je okno?");
		let _ = d.update(Msg::Proposed(
			id,
			Ok(Intent::Maximize {
				window: "@active".into(),
			}),
		));
		assert!(rx.try_recv().is_err());
		assert!(d.error.is_some());
		let (id, _task) = submit(&mut d, "Skús znova");
		let _ = d.update(Msg::Search("Zmena textu".into()));
		let _ = d.update(Msg::Proposed(
			id,
			Ok(Intent::Answer {
				text: "Stará odpoveď".into(),
			}),
		));
		assert_eq!(d.outbound(), "Ty\nZmena textu");
		let _ = d.update(Msg::Close);
		d.search("edi".into());
		assert_eq!(d.results, [0]);
	}

	#[test]
	fn unavailable_provider_keeps_search_and_cancelled_requests_offline() {
		let mut d = desktop();
		let (id, _task) = submit(&mut d, "Kde je Poprad?");
		let _ = d.update(Msg::Proposed(id, Err("Codex nie je dostupný.")));
		assert!(d.error.is_some() && d.conversation.is_none());
		d.search("editor".into());
		assert_eq!(d.results, [0]);
		let (id, _task) = submit(&mut d, "Kde je Poprad?");
		let _ = d.update(Msg::Close);
		let _ = d.update(Msg::Proposed(
			id,
			Ok(Intent::Answer {
				text: "Na Slovensku.".into(),
			}),
		));
		assert!(d.conversation.is_none());
	}
}
