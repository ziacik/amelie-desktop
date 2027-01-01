//! A bounded in-memory queue. Application actions are opaque tokens owned by
//! the original session-bus connection. Nothing in a notification is a launch.
use amelie_desktop::notification::{Card, Choice};
use std::{
	collections::VecDeque,
	sync::Arc,
	time::{Duration, Instant},
};

pub(super) const LIMIT: usize = 64;
const SNOOZE: Duration = Duration::from_secs(5 * 60);

pub(super) struct Notice {
	pub owner: String,
	pub card: Arc<Card>,
	pub keys: Vec<String>,
	pub lifetime: Option<Duration>,
	pub resident: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) struct Ticket {
	pub id: u32,
	revision: u64,
}

#[derive(Clone, Copy)]
enum Expiry {
	Running(Instant),
	Paused(Duration),
}

pub(super) struct Entry {
	pub ticket: Ticket,
	pub notice: Notice,
	pub index: usize,
	pub reminded: bool,
	expires: Option<Expiry>,
	snoozed: Option<Instant>,
}

#[derive(PartialEq, Eq, Debug)]
pub(super) enum Error {
	Capacity,
	NotFound,
	Foreign,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Signal {
	Closed(String, u32, u32),
	Invoked(String, u32, String),
}

#[derive(Default)]
pub(super) struct Queue {
	next: u32,
	revision: u64,
	items: VecDeque<Entry>,
}

impl Queue {
	fn owned(&self, id: u32, owner: &str) -> Result<usize, Error> {
		let i = self
			.items
			.iter()
			.position(|v| v.ticket.id == id)
			.ok_or(Error::NotFound)?;
		if self.items[i].notice.owner != owner {
			return Err(Error::Foreign);
		}
		Ok(i)
	}

	pub fn notify(&mut self, replaces: u32, notice: Notice) -> Result<u32, Error> {
		let existing = if replaces == 0 {
			if self.items.len() >= LIMIT {
				return Err(Error::Capacity);
			}
			self.next = self.next.checked_add(1).ok_or(Error::Capacity)?;
			None
		} else {
			Some(self.owned(replaces, &notice.owner)?)
		};
		let id = if existing.is_some() {
			replaces
		} else {
			self.next
		};
		self.revision += 1;
		let mut entry = Entry {
			ticket: Ticket {
				id,
				revision: self.revision,
			},
			index: 0,
			notice,
			expires: None,
			snoozed: None,
			reminded: false,
		};
		if let Some(i) = existing {
			// A replacement does not bypass the user's five-minute snooze.
			entry.snoozed = self.items[i].snoozed;
			entry.reminded = self.items[i].reminded;
			self.items[i] = entry;
		} else {
			self.items.push_front(entry);
		}
		Ok(id)
	}

	fn remove(&mut self, i: usize, reason: u32) -> Signal {
		let entry = self.items.remove(i).unwrap();
		Signal::Closed(entry.notice.owner, entry.ticket.id, reason)
	}

	pub fn failed(&mut self, ticket: Ticket) -> Vec<Signal> {
		self.items
			.iter()
			.position(|e| e.ticket == ticket)
			.map(|i| self.remove(i, 4))
			.into_iter()
			.collect()
	}

	pub fn close(&mut self, owner: &str, id: u32) -> Result<Signal, Error> {
		let i = self.owned(id, owner)?;
		Ok(self.remove(i, 3))
	}

	pub fn current(&self) -> Option<&Entry> {
		self.items.iter().find(|entry| entry.snoozed.is_none())
	}

	// Start the timer when the actual card can be seen. In particular,
	// time spent waiting for unlock is not presentation time.
	pub fn presented(&mut self, ticket: Ticket, now: Instant) {
		if let Some(entry) = self.items.iter_mut().find(|e| e.ticket == ticket)
			&& entry.snoozed.is_none()
			&& entry.expires.is_none()
		{
			entry.expires = entry
				.notice
				.lifetime
				.map(|life| Expiry::Running(now + life));
		}
	}

	// Track the visible card as a whole. Moving between its text, margins
	// and controls must never reset the remaining lifetime.
	pub fn hover(&mut self, over: Option<Ticket>, now: Instant) {
		for entry in &mut self.items {
			match (entry.expires, over == Some(entry.ticket)) {
				(Some(Expiry::Running(deadline)), true) if deadline > now => {
					entry.expires = Some(Expiry::Paused(deadline - now));
				}
				(Some(Expiry::Paused(left)), false) => {
					entry.expires = Some(Expiry::Running(now + left));
				}
				_ => {}
			}
		}
	}

	pub fn choose(&mut self, ticket: Ticket, choice: Choice, now: Instant) -> Vec<Signal> {
		let mut signals = self.tick(now);
		let Some(i) = self.items.iter().position(|entry| entry.snoozed.is_none()) else {
			return signals;
		};
		let entry = &mut self.items[i];
		// A click on a prior render cannot act on a different notification
		// or a newly supplied action with the same notification identifier.
		if entry.ticket != ticket {
			return signals;
		}
		match choice {
			Choice::Dismiss => signals.push(self.remove(i, 2)),
			Choice::Snooze => {
				entry.expires = None;
				entry.snoozed = Some(now + SNOOZE);
			}
			Choice::Next if entry.notice.keys.len() > 1 => {
				entry.index = (entry.index + 1) % entry.notice.keys.len();
				self.revision += 1;
				entry.ticket.revision = self.revision;
			}
			Choice::Invoke => {
				if let Some(key) = entry.notice.keys.get(entry.index) {
					signals.push(Signal::Invoked(
						entry.notice.owner.clone(),
						ticket.id,
						key.clone(),
					));
					if !entry.notice.resident {
						signals.push(self.remove(i, 2));
					}
				}
			}
			Choice::Next => {}
		}
		signals
	}

	pub fn timeout(&self, now: Instant) -> Option<Duration> {
		self.items
			.iter()
			.filter_map(|v| match v.expires {
				Some(Expiry::Running(deadline)) => Some(deadline),
				_ => v.snoozed,
			})
			.min()
			.map(|deadline| deadline.saturating_duration_since(now))
	}

	pub fn tick(&mut self, now: Instant) -> Vec<Signal> {
		let mut signals = vec![];
		let mut wake = vec![];
		let mut i = 0;
		while i < self.items.len() {
			if matches!(self.items[i].expires, Some(Expiry::Running(deadline)) if deadline <= now) {
				signals.push(self.remove(i, 1));
			} else if self.items[i].snoozed.is_some_and(|t| t <= now) {
				let mut entry = self.items.remove(i).unwrap();
				entry.snoozed = None;
				entry.reminded = true;
				self.revision += 1;
				entry.ticket.revision = self.revision;
				wake.push(entry);
			} else {
				i += 1;
			}
		}
		for entry in wake.into_iter().rev() {
			self.items.push_front(entry);
		}
		signals
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn notice() -> Notice {
		Notice {
			owner: ":1.5".into(),
			card: Arc::new(Card::default()),
			keys: vec!["default".into(), "later".into()],
			lifetime: Some(Duration::from_secs(8)),
			resident: false,
		}
	}

	#[test]
	fn hover_freezes_only_the_remaining_time_of_the_visible_revision() {
		let mut queue = Queue::default();
		let start = Instant::now();
		let at = |s| start + Duration::from_secs(s);
		let id = queue.notify(0, notice()).unwrap();
		let first = queue.current().unwrap().ticket;
		queue.presented(first, start);
		queue.hover(Some(first), at(5));
		queue.hover(Some(first), at(17));
		assert_eq!(queue.timeout(at(17)), None);
		assert!(queue.tick(at(20)).is_empty());
		queue.hover(None, at(20));
		assert_eq!(queue.timeout(at(20)), Some(Duration::from_secs(3)));
		queue.hover(Some(first), at(22));
		queue.notify(id, notice()).unwrap();
		let next = queue.current().unwrap().ticket;
		queue.presented(next, at(42));
		queue.hover(Some(first), at(42));
		assert_eq!(queue.timeout(at(42)), Some(Duration::from_secs(8)));
		queue.hover(Some(next), at(48));
		queue.hover(None, at(66));
		assert!(queue.tick(at(67)).is_empty());
		assert_eq!(
			queue.tick(at(68)),
			vec![Signal::Closed(":1.5".into(), id, 1)]
		);
	}

	#[test]
	fn delivery_snooze_and_expiry_have_separate_deadlines() {
		let mut queue = Queue::default();
		let now = Instant::now();
		let id = queue.notify(0, notice()).unwrap();
		let first = queue.current().unwrap().ticket;
		assert!(queue.timeout(now).is_none());
		let unlocked = now + Duration::from_secs(60);
		assert!(queue.tick(unlocked).is_empty());
		queue.presented(first, unlocked);
		assert_eq!(queue.timeout(unlocked), Some(Duration::from_secs(8)));
		assert!(queue.choose(first, Choice::Snooze, unlocked).is_empty());
		queue.notify(id, notice()).unwrap();
		assert!(queue.current().is_none());
		assert_eq!(queue.timeout(unlocked), Some(Duration::from_secs(300)));
		let wake = unlocked + SNOOZE;
		queue.tick(wake - Duration::from_millis(1));
		assert!(queue.current().is_none());
		queue.tick(wake);
		let second = queue.current().unwrap();
		assert!(second.reminded);
		assert_ne!(first, second.ticket);
		queue.presented(second.ticket, wake);
		assert_eq!(
			queue.tick(wake + Duration::from_secs(8)),
			vec![Signal::Closed(":1.5".into(), id, 1)]
		);
		assert!(queue.current().is_none());
	}

	#[test]
	fn only_the_current_offer_can_send_an_action_or_replace_a_card() {
		let mut queue = Queue::default();
		let now = Instant::now();
		let id = queue.notify(0, notice()).unwrap();
		let old = queue.current().unwrap().ticket;
		let forged = Notice {
			owner: ":1.6".into(),
			..notice()
		};
		assert_eq!(queue.notify(id, forged), Err(Error::Foreign));
		assert_eq!(queue.close(":1.6", id), Err(Error::Foreign));
		queue.notify(id, notice()).unwrap();
		assert!(queue.choose(old, Choice::Invoke, now).is_empty());
		let first = queue.current().unwrap().ticket;
		queue.choose(first, Choice::Next, now);
		assert!(queue.choose(first, Choice::Invoke, now).is_empty());
		let next = queue.current().unwrap().ticket;
		assert_eq!(
			queue.choose(next, Choice::Invoke, now),
			vec![
				Signal::Invoked(":1.5".into(), id, "later".into()),
				Signal::Closed(":1.5".into(), id, 2),
			]
		);
		assert_eq!(queue.close(":1.5", id), Err(Error::NotFound));
	}

	#[test]
	fn a_resident_offer_survives_actions_and_a_newer_card() {
		let mut queue = Queue::default();
		let now = Instant::now();
		let id = queue
			.notify(
				0,
				Notice {
					resident: true,
					lifetime: None,
					..notice()
				},
			)
			.unwrap();
		let ticket = queue.current().unwrap().ticket;
		queue.presented(ticket, now);
		let one = queue.choose(ticket, Choice::Invoke, now);
		assert_eq!(
			one,
			vec![Signal::Invoked(":1.5".into(), id, "default".into())]
		);
		let next = queue.notify(0, notice()).unwrap();
		assert!(queue.choose(ticket, Choice::Dismiss, now).is_empty());
		assert_eq!(
			queue.close(":1.5", next),
			Ok(Signal::Closed(":1.5".into(), next, 3))
		);
		assert_eq!(queue.current().unwrap().ticket, ticket);
		assert!(queue.timeout(now).is_none());
		for _ in 1..LIMIT {
			queue.notify(0, notice()).unwrap();
		}
		assert_eq!(queue.notify(0, notice()), Err(Error::Capacity));
		assert_eq!(queue.notify(id, notice()), Ok(id));
	}
}
