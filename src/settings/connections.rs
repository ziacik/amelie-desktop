//! Connection pages run on the Settings executor. The compositor never handles
//! credentials, pairing replies or system service traffic.
mod bluetooth;
use super::bus;
pub(super) mod examples;
mod pairing;
mod projection;
#[cfg(test)]
mod tests;
mod view;
mod wifi;

use super::{Message, Named, Page, Settings, Target as Focus, Task, operation};
use bus::{Failure, Result, Service};
use std::{
	fmt,
	sync::Arc,
	time::{Duration, Instant},
};
use zeroize::Zeroizing;

#[derive(Default, Clone)]
struct Secret(Arc<Zeroizing<String>>);

impl Secret {
	fn text(&self) -> &str {
		&self.0
	}
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Target {
	Power,
	Scan,
	Item(usize),
	Secret,
	Confirm,
	Accept(u64),
	Cancel,
	Retry,
}

#[derive(Clone, PartialEq, Eq)]
enum Action {
	Wifi(wifi::Command),
	Bluetooth(bluetooth::Command),
	Projection(projection::Command),
}

#[derive(Clone, PartialEq, Eq)]
struct Row {
	name: String,
	detail: String,
	tag: &'static str,
	active: bool,
	action: Option<Action>,
}

#[derive(Clone, PartialEq, Eq)]
struct Snapshot {
	summary: String,
	power: Option<(bool, Action)>,
	scan: Option<Action>,
	rows: Vec<Row>,
	empty: &'static str,
}

impl Snapshot {
	fn new(summary: &str) -> Self {
		Self {
			summary: summary.into(),
			power: None,
			scan: None,
			rows: vec![],
			empty: "",
		}
	}

	fn choice(&self, target: Target) -> Option<(&Action, &str)> {
		match target {
			Target::Power => self.power.as_ref().map(|(_, action)| {
				(
					action,
					match action {
						Action::Wifi(_) => "Wi-Fi",
						Action::Bluetooth(_) => "Bluetooth",
						Action::Projection(_) => "Miracast",
					},
				)
			}),
			Target::Scan => self.scan.as_ref().map(|action| (action, "")),
			Target::Item(i) => {
				let row = self.rows.get(i)?;
				Some((row.action.as_ref()?, &row.name))
			}
			_ => None,
		}
	}

	fn contains(&self, action: &Action) -> bool {
		self.scan.as_ref() == Some(action)
			|| self.power.as_ref().is_some_and(|(_, a)| a == action)
			|| self.rows.iter().any(|r| r.action.as_ref() == Some(action))
	}
}

struct Review {
	action: Action,
	name: String,
	secret: Secret,
}

impl Review {
	fn needs_secret(&self) -> bool {
		match &self.action {
			Action::Wifi(command) => command.needs_password(),
			Action::Bluetooth(_) | Action::Projection(_) => false,
		}
	}

	fn valid(&self) -> bool {
		match &self.action {
			Action::Wifi(command) => command.valid(&self.secret),
			Action::Bluetooth(_) | Action::Projection(_) => self.secret.text().is_empty(),
		}
	}
}

#[derive(Clone)]
pub(super) struct Event {
	id: u64,
	change: Change,
}

#[derive(Clone)]
enum Change {
	Loaded(Box<Result<(Service, Snapshot)>>),
	Activate(Target),
	Edit(Secret),
	Applied(Box<Result<Option<Discovery>>>),
}

#[derive(Clone)]
enum Discovery {
	Bluetooth(bluetooth::Scan),
	Miracast(projection::Search),
}

impl fmt::Debug for Event {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str("Connection event")
	}
}

fn message(id: u64, change: Change) -> Message {
	Message::Connections(Event { id, change })
}

#[derive(Default)]
pub(super) struct Model {
	id: u64,
	service: Option<Service>,
	snapshot: Option<Snapshot>,
	reading: Option<iced::task::Handle>,
	writing: Option<iced::task::Handle>,
	next: Option<Instant>,
	review: Option<Review>,
	error: Option<Failure>,
	discovery: Option<bluetooth::Scan>,
	search: projection::Search,
	pairing: Option<pairing::Session>,
	projection: Option<projection::Projection>,
}

impl Model {
	pub(super) fn leave(&mut self) {
		*self = Self {
			id: self.id + 1,
			..Self::default()
		};
	}

	fn stop_discovery(&mut self) -> Task<Message> {
		let Some(scan) = self.discovery.take() else {
			return Task::none();
		};
		self.next = None;
		Task::perform(
			async move {
				let _ = tokio::time::timeout(Duration::from_secs(3), scan.stop()).await;
			},
			|()| Message::Refresh,
		)
	}

	fn version(&mut self) {
		self.id += 1;
		self.reading = None;
		self.next = None;
	}

	pub(super) fn can_cancel(&self) -> bool {
		self.review.is_some() || self.pairing.is_some() || self.projection.is_some()
	}

	pub(super) fn order(&self) -> Vec<Target> {
		let mut items = vec![];
		if self.projection.is_some() {
			return vec![Target::Cancel];
		}
		if let Some(pair) = &self.pairing {
			items.push(Target::Cancel);
			if let Some(prompt) = &pair.shown
				&& !matches!(prompt.kind, pairing::Kind::Display(_))
			{
				items.push(Target::Accept(prompt.serial));
			}
			return items;
		}
		if self.writing.is_some() {
			return items;
		}
		if let Some(review) = &self.review {
			if review.needs_secret() {
				items.push(Target::Secret);
			}
			if review.valid() {
				items.push(Target::Confirm);
			}
			items.push(Target::Cancel);
		} else if let Some(s) = &self.snapshot {
			if s.power.is_some() {
				items.push(Target::Power);
			}
			if s.scan.is_some() && !self.search.waiting() {
				items.push(Target::Scan);
			}
			items.extend(
				s.rows
					.iter()
					.enumerate()
					.filter(|(_, r)| r.action.is_some())
					.map(|(i, _)| Target::Item(i)),
			);
		} else if self.error.is_some() {
			items.push(Target::Retry);
		}
		items
	}

	fn activate(&self, target: Target) -> Message {
		message(self.id, Change::Activate(target))
	}

	pub(super) fn key(&self, target: Target, key: Named, activate: bool) -> Option<Message> {
		if activate && target != Target::Secret {
			return Some(self.activate(target));
		}
		if target == Target::Secret {
			return None;
		}
		let items = self.order();
		let i = items.iter().position(|v| *v == target)?;
		let n = items.len();
		Some(Message::Focus(Focus::Link(
			items[match key {
				Named::Home => 0,
				Named::End => n - 1,
				Named::ArrowDown => (i + 1) % n,
				Named::ArrowUp => (i + n - 1) % n,
				_ => return None,
			}],
		)))
	}
}

async fn read(page: Page, service: &Service) -> Result<Snapshot> {
	match page {
		Page::Network => wifi::read(service).await,
		Page::Projection => projection::read(service).await,
		Page::Bluetooth => bluetooth::read(service).await,
		_ => Err(Failure::Unavailable),
	}
}

async fn load(page: Page, current: Option<Service>) -> Result<(Service, Snapshot)> {
	let service = match current {
		Some(service) => service,
		None => {
			Service::connect(match page {
				Page::Network | Page::Projection => wifi::NAME,
				Page::Bluetooth => bluetooth::NAME,
				_ => return Err(Failure::Unavailable),
			})
			.await?
		}
	};
	service.verify().await?;
	let snapshot = read(page, &service).await?;
	Ok((service, snapshot))
}

async fn apply(
	page: Page,
	service: Service,
	review: Review,
	driver: Option<pairing::Driver>,
) -> Result<Option<Discovery>> {
	service.verify().await?;
	let current = read(page, &service).await?;
	if !review.valid() || !current.contains(&review.action) {
		return Err(Failure::Changed);
	}
	match review.action {
		Action::Wifi(command) => wifi::apply(&service, &command, &review.secret)
			.await
			.map(|_| None),
		Action::Bluetooth(command) => bluetooth::apply(&service, command, driver)
			.await
			.map(|v| v.map(Discovery::Bluetooth)),
		Action::Projection(projection::Command::Scan(radios)) => projection::scan(&service, radios)
			.await
			.map(|s| Some(Discovery::Miracast(s))),
		Action::Projection(projection::Command::Mirror(_)) => Err(Failure::Denied),
	}
}

impl Settings {
	pub(super) fn poll_connections(&mut self) -> Task<Message> {
		let m = &mut self.connections;
		if m.review.is_none() && m.writing.is_none() && m.search.tick(Instant::now()) {
			// A read already in flight can predate the final peer update.
			m.version();
		}
		if m.discovery
			.as_ref()
			.is_some_and(|s| Instant::now() >= s.until)
		{
			return Task::batch([m.stop_discovery(), self.poll_connections()]);
		}
		if let Some(pair) = &mut m.pairing
			&& pair.refresh()
		{
			// A fresh challenge never inherits an affirmative focus.
			return self.focus(Focus::Link(Target::Cancel));
		}
		if m.review.is_some()
			|| m.reading.is_some()
			|| m.writing.is_some()
			|| m.next.is_some_and(|next| Instant::now() < next)
		{
			return Task::none();
		}
		let (id, page, service) = (m.id, self.page, m.service.clone());
		let (task, handle) = Task::perform(
			async move {
				tokio::time::timeout(Duration::from_secs(5), load(page, service))
					.await
					.unwrap_or(Err(Failure::Timeout))
			},
			move |result| message(id, Change::Loaded(Box::new(result))),
		)
		.abortable();
		m.reading = Some(handle.abort_on_drop());
		task
	}

	pub(super) fn cancel_connection(&mut self) -> Task<Message> {
		let m = &mut self.connections;
		if let Some(pair) = &mut m.pairing {
			pair.cancel();
			return self.focus(Focus::Page(self.page));
		}
		m.version();
		if m.projection.take().is_some() {
			m.writing = None;
			m.snapshot = None;
		}
		m.review = None;
		self.scroll = 0.;
		let focus = self.focus(Focus::Page(self.page));
		Task::batch([focus, self.poll_connections()])
	}

	fn submit_connection(&mut self, review: Review) -> Task<Message> {
		let m = &mut self.connections;
		let Some(service) = m.service.clone() else {
			return self.cancel_connection();
		};
		m.version();
		m.error = None;
		if let Action::Projection(projection::Command::Mirror(receiver)) = &review.action {
			let projection = projection::Projection::new(receiver.clone());
			m.projection = Some(projection.clone());
			let id = m.id;
			let (task, handle) = Task::perform(projection.run(service), move |result| {
				message(id, Change::Applied(Box::new(result.map(|_| None))))
			})
			.abortable();
			m.writing = Some(handle.abort_on_drop());
			return Task::batch([task, self.focus(Focus::Link(Target::Cancel))]);
		}
		let driver = match &review.action {
			Action::Bluetooth(bluetooth::Command::Device(device, bluetooth::Intent::Pair)) => {
				let (session, driver) = pairing::Session::start(device.clone());
				m.pairing = Some(session);
				Some(driver)
			}
			_ => None,
		};
		let (id, page) = (m.id, self.page);
		let (task, handle) = Task::perform(
			async move {
				tokio::time::timeout(
					Duration::from_secs(35),
					apply(page, service, review, driver),
				)
				.await
				.unwrap_or(Err(Failure::Timeout))
			},
			move |status| message(id, Change::Applied(Box::new(status))),
		)
		.abortable();
		m.writing = Some(handle.abort_on_drop());
		Task::batch([task, self.focus(Focus::Page(page))])
	}

	pub(super) fn connection_update(&mut self, event: Event) -> Task<Message> {
		let m = &mut self.connections;
		if event.id != m.id {
			return Task::none();
		}
		match event.change {
			Change::Loaded(result) => {
				m.reading = None;
				m.next = (!m.search.waiting()).then(|| Instant::now() + Duration::from_secs(3));
				match *result {
					Ok((service, state)) => {
						m.search.observed(&state);
						if m.snapshot.as_ref() != Some(&state) {
							if let Focus::Link(Target::Item(i)) = self.focus {
								let old = m
									.snapshot
									.as_ref()
									.and_then(|s| s.rows.get(i))
									.and_then(|r| r.action.as_ref());
								self.focus = old
									.and_then(|action| {
										state
											.rows
											.iter()
											.position(|row| row.action.as_ref() == Some(action))
									})
									.map_or(Focus::Page(self.page), |i| {
										Focus::Link(Target::Item(i))
									});
							}
							m.id += 1;
						}
						if m.service.is_none() {
							m.error = None;
						}
						if let Some(scan) = &m.discovery
							&& !state.contains(&Action::Bluetooth(bluetooth::Command::Scan(
								scan.adapter.clone(),
							))) {
							m.discovery = None;
						}
						m.service = Some(service);
						m.snapshot = Some(state);
					}
					Err(error) => {
						m.id += 1;
						m.discovery = None;
						m.search = projection::Search::Idle;
						m.service = None;
						m.snapshot = None;
						m.error = Some(error);
					}
				}
				if let Focus::Link(target) = self.focus
					&& !m.order().contains(&target)
				{
					self.focus = Focus::Page(self.page);
				}
				return self.focus(self.focus);
			}
			Change::Applied(result) => {
				m.version();
				m.writing = None;
				// Don't briefly present the old connection as current while
				// waiting for the first read after a write.
				m.snapshot = None;
				m.pairing = None;
				m.projection = None;
				match *result {
					Ok(Some(Discovery::Bluetooth(scan))) => m.discovery = Some(scan),
					Ok(Some(Discovery::Miracast(search))) => m.search = search,
					Ok(None) => {}
					Err(error) => m.error = Some(error),
				}
				self.focus = Focus::Page(self.page);
				return self.poll_connections();
			}
			Change::Edit(secret) => {
				if let Some(review) = &mut m.review
					&& review.needs_secret()
				{
					review.secret = secret;
				}
			}
			Change::Activate(target) if m.order().contains(&target) => match target {
				Target::Cancel => return self.cancel_connection(),
				Target::Accept(serial) => {
					if let Some(pair) = &mut m.pairing {
						pair.accept(serial);
					}
					return self.focus(Focus::Page(self.page));
				}
				Target::Scan if m.discovery.is_some() => return m.stop_discovery(),
				Target::Confirm => {
					if let Some(review) = m.review.take() {
						return self.submit_connection(review);
					}
				}
				Target::Retry => {
					m.next = None;
					return self.poll_connections();
				}
				Target::Secret => return self.focus(Focus::Link(Target::Secret)),
				_ => {
					let Some((action, name)) = m.snapshot.as_ref().and_then(|s| s.choice(target))
					else {
						return Task::none();
					};
					let review = Review {
						action: action.clone(),
						name: name.to_owned(),
						secret: Secret::default(),
					};
					if target == Target::Scan {
						return self.submit_connection(review);
					}
					let target = if review.needs_secret() {
						Target::Secret
					} else {
						Target::Confirm
					};
					m.version();
					m.review = Some(review);
					m.error = None;
					return self.focus(Focus::Link(target));
				}
			},
			_ => {}
		}
		Task::none()
	}
}
