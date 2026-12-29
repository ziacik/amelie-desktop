//! One acknowledged step at a time, with an opportunity to stop before each.
use super::*;

pub enum State {
	Running,
	Stopping,
	Cancelled,
	Failed(&'static str),
	Unknown,
	Finished,
}

pub struct Progress {
	pub steps: Vec<String>,
	pub completed: usize,
	pub state: State,
}

impl Progress {
	pub fn active(&self) -> bool {
		matches!(self.state, State::Running | State::Stopping)
	}

	pub fn status(&self, index: usize) -> &'static str {
		if index < self.completed {
			return "Hotovo";
		}
		if index == self.completed {
			match self.state {
				State::Failed(_) => return "Zlyhalo",
				State::Unknown => return "Bez potvrdenia",
				State::Running => return "Nasleduje",
				State::Stopping => return "Čakám na výsledok",
				_ => {}
			}
		}
		if self.active() {
			"Čaká"
		} else {
			"Vynechané"
		}
	}
}

impl Desktop {
	pub(super) fn start_steps(&mut self, choice: u8, steps: Vec<String>) -> Task<Msg> {
		let task = self.request(Request::Confirm(choice));
		if self.waiting {
			self.proposal = Proposal::Progress(Progress {
				steps,
				completed: 0,
				state: State::Running,
			});
		}
		Task::batch([task, self.top_of_reply()])
	}

	pub fn advance(&mut self, id: u64) -> Task<Msg> {
		if self.generation != id
			|| self.waiting
			|| !matches!(&self.proposal, Proposal::Progress(p) if matches!(p.state, State::Running))
		{
			return Task::none();
		}
		let Proposal::Progress(mut progress) = std::mem::take(&mut self.proposal) else {
			unreachable!()
		};
		let task = self.request(Request::Advance);
		if !self.waiting {
			progress.state = State::Failed("Spojenie s plochou sa prerušilo.");
		}
		self.proposal = Proposal::Progress(progress);
		task
	}

	pub fn stop_steps(&mut self) {
		let Proposal::Progress(progress) = &mut self.proposal else {
			return;
		};
		progress.state = if self.waiting {
			State::Stopping
		} else {
			State::Cancelled
		};
		if let Some(channel) = &self.connection {
			let _ = channel.try_send(Request::Cancel);
		}
	}

	pub(super) fn progress(&mut self, mut p: Progress, reply: Option<Reply>) -> Task<Msg> {
		if !p.active() {
			self.proposal = Proposal::Progress(p);
			return Task::none();
		}
		match reply {
			Some(Reply::Started) if p.completed == 0 => {}
			Some(Reply::Advanced) if p.completed + 1 < p.steps.len() => p.completed += 1,
			Some(Reply::Done) if p.completed + 1 == p.steps.len() => {
				p.completed += 1;
				p.state = State::Finished;
			}
			Some(Reply::Unconfirmed) => p.state = State::Unknown,
			Some(failure) => p.state = State::Failed(reason(failure)),
			None => {
				// A lost acknowledgment is not evidence that a step failed.
				p.state = State::Unknown;
				self.planner = None;
			}
		}
		if matches!(p.state, State::Stopping) {
			p.state = State::Cancelled;
		}
		let running = p.active();
		self.proposal = Proposal::Progress(p);
		if running {
			let id = self.generation;
			Task::perform(
				async { tokio::time::sleep(Duration::from_millis(650)).await },
				move |_| Msg::Advance(id),
			)
		} else {
			self.top_of_reply()
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::Mode;

	fn plan() -> (Desktop, mpsc::Receiver<Request>) {
		let mut d = Desktop::new(Mode::Panel);
		d.mode = Mode::Launcher;
		d.open = true;
		let (tx, rx) = mpsc::sync_channel(10);
		d.connection = Some(tx);
		d.proposal = Proposal::Loading;
		let rows = vec!["A".into(), "B".into(), "C".into()];
		let _ = d.update(Msg::Planned(Some(Reply::Plans(vec![rows]))));
		assert!(matches!(d.proposal, Proposal::Review(_)));
		assert!(rx.try_recv().is_err());
		(d, rx)
	}

	fn start(d: &mut Desktop, rx: &mpsc::Receiver<Request>) {
		let _ = d.update(Msg::Run);
		assert_eq!(rx.try_recv(), Ok(Request::Confirm(1)));
		let _ = d.update(Msg::Planned(Some(Reply::Started)));
		let id = d.generation;
		let _ = d.update(Msg::Advance(id));
		let _ = d.update(Msg::Advance(id));
		assert_eq!(rx.try_recv(), Ok(Request::Advance));
		assert!(rx.try_recv().is_err());
	}

	#[test]
	fn ambiguous_pairs_need_a_choice_then_a_separate_confirmation() {
		let (mut d, rx) = plan();
		d.proposal = Proposal::Loading;
		let _ = d.update(Msg::Planned(Some(Reply::Plans(vec![
			vec!["A".into(), "B".into()],
			vec!["C".into(), "D".into()],
		]))));
		let _ = d.update(Msg::Step(1));
		let _ = d.update(Msg::Run);
		assert!(matches!(&d.proposal, Proposal::Review(c) if c.label == "1. C\n\n2. D"));
		assert!(rx.try_recv().is_err());
		let _ = d.update(Msg::Run);
		assert_eq!(rx.try_recv(), Ok(Request::Confirm(2)));
	}

	#[test]
	fn cancellation_in_review_during_execution_and_between_steps() {
		let (mut d, rx) = plan();
		let _ = d.update(Msg::Close);
		assert_eq!(rx.try_recv(), Ok(Request::Cancel));
		assert!(matches!(d.proposal, Proposal::Idle));
		for during in [true, false] {
			let (mut d, rx) = plan();
			start(&mut d, &rx);
			if during {
				let _ = d.update(Msg::Close);
			}
			let _ = d.update(Msg::Planned(Some(Reply::Advanced)));
			if !during {
				let _ = d.update(Msg::Close);
			}
			assert_eq!(rx.try_recv(), Ok(Request::Cancel));
			let _ = d.update(Msg::Advance(d.generation));
			assert!(rx.try_recv().is_err());
			let Proposal::Progress(p) = &d.proposal else {
				panic!()
			};
			assert_eq!(
				[p.status(0), p.status(1), p.status(2)],
				["Hotovo", "Vynechané", "Vynechané"]
			);
		}
	}

	#[test]
	fn an_unconfirmed_step_is_distinct_from_a_rejected_step_and_no_step_retries() {
		for (failure, status) in [
			(Some(Reply::Stale), "Zlyhalo"),
			(Some(Reply::MissingOutput), "Zlyhalo"),
			(None, "Bez potvrdenia"),
		] {
			let (mut d, rx) = plan();
			start(&mut d, &rx);
			let _ = d.update(Msg::Planned(Some(Reply::Advanced)));
			let _ = d.update(Msg::Advance(d.generation));
			assert_eq!(rx.try_recv(), Ok(Request::Advance));
			let _ = d.update(Msg::Planned(failure));
			let _ = d.update(Msg::Advance(d.generation));
			let _ = d.update(Msg::Run);
			assert!(rx.try_recv().is_err());
			let Proposal::Progress(p) = &d.proposal else {
				panic!()
			};
			assert_eq!(
				[p.status(0), p.status(1), p.status(2)],
				["Hotovo", status, "Vynechané"]
			);
		}
	}
}
