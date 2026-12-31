//! A local receiver choice and a fresh portal grant for a single monitor.
//! NetworkManager owns the Wi-Fi Direct group. The encoder has no system-bus
//! role, and only receives coordinates of the confirmed group over stdin.
mod network;
mod worker;

use super::{Action, Failure, Result, Row, Service, Snapshot, bus::*, wifi};
use std::{
	sync::{Arc, Mutex},
	time::Instant,
};
use tokio::time::{Duration, timeout};

#[derive(Clone, PartialEq, Eq)]
pub(super) struct Adapter {
	pub path: Path,
	pub interface: String,
}

#[derive(Clone, PartialEq, Eq)]
pub(super) struct Receiver {
	pub adapter: Adapter,
	pub path: Path,
	pub address: String,
	pub name: String,
}

#[derive(Clone, PartialEq, Eq)]
pub(super) enum Command {
	Scan(Vec<Adapter>),
	Mirror(Receiver),
}

pub(super) const FIND_SECONDS: u32 = 20;

// StartFind acknowledges the request, not completion. NM has a timeout and
// peer events but no per-client "finished" signal. Keep results selectable
// throughout the requested interval and do one last read at the deadline.
#[derive(Clone, Default)]
pub(super) enum Search {
	#[default]
	Idle,
	Looking {
		adapters: Vec<Adapter>,
		until: Instant,
		seconds: u32,
	},
	Refreshing,
	Complete,
}

impl Search {
	pub fn start(adapters: Vec<Adapter>, now: Instant) -> Self {
		Self::Looking {
			adapters,
			until: now + Duration::from_secs(u64::from(FIND_SECONDS)),
			seconds: FIND_SECONDS,
		}
	}

	pub fn tick(&mut self, now: Instant) -> bool {
		let Self::Looking { until, seconds, .. } = self else {
			return false;
		};
		let remaining = until.saturating_duration_since(now);
		if remaining.is_zero() {
			*self = Self::Refreshing;
			return true;
		}
		*seconds = remaining.as_secs_f32().ceil() as u32;
		false
	}

	pub fn waiting(&self) -> bool {
		matches!(self, Self::Looking { .. } | Self::Refreshing)
	}

	pub fn observed(&mut self, state: &Snapshot) {
		let Some(Action::Projection(Command::Scan(radios))) = &state.scan else {
			*self = Self::Idle;
			return;
		};
		match self {
			Self::Looking { adapters, .. } if adapters != radios => *self = Self::Idle,
			Self::Refreshing => *self = Self::Complete,
			_ => {}
		}
	}
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Stage {
	Monitor,
	Pair,
	Negotiate,
	Live,
}

#[derive(Clone)]
pub(super) struct Projection {
	pub receiver: Receiver,
	stage: Arc<Mutex<Stage>>,
}

impl Projection {
	pub fn new(receiver: Receiver) -> Self {
		Self {
			receiver,
			stage: Arc::new(Mutex::new(Stage::Monitor)),
		}
	}

	pub fn stage(&self) -> Stage {
		*self.stage.lock().unwrap()
	}

	pub fn set(&self, value: Stage) {
		*self.stage.lock().unwrap() = value;
	}

	async fn verify(&self, service: &Service) -> Result<()> {
		service.verify().await?;
		let snapshot = network::read(service).await?;
		let expected = Action::Projection(Command::Mirror(self.receiver.clone()));
		if !snapshot.contains(&expected) {
			return Err(Failure::Changed);
		}
		Ok(())
	}

	pub async fn run(self, previous: Service) -> Result<()> {
		// The lifetime of this connection bounds the temporary group, including
		// window closure, an aborted task and process exit.
		let service = timeout(Duration::from_secs(5), async {
			let service = Service::connect(wifi::NAME).await?;
			if service.owner != previous.owner {
				return Err(Failure::Changed);
			}
			self.verify(&service).await?;
			Ok(service)
		})
		.await
		.map_err(|_| Failure::Timeout)??;
		let mut video = worker::Video::start()?;
		video.select().await?;
		// No network activation before the local output selection.
		let pairing = timeout(Duration::from_secs(8), async {
			self.verify(&service).await?;
			self.set(Stage::Pair);
			network::activate(&service, &self.receiver).await
		});
		// Monitor loss, lock or Stop also cancel a pending activation.
		// Losing the dedicated bus client revokes the volatile request.
		use futures::future::{Either, select};
		let active = match select(Box::pin(video.status()), Box::pin(pairing)).await {
			Either::Left((Err(Failure::Cancelled), _)) => return Ok(()),
			Either::Left((Err(error), _)) => return Err(error),
			Either::Left((Ok(_), _)) => return Err(Failure::Projection),
			Either::Right((reply, _)) => reply.map_err(|_| Failure::Timeout)??,
		};
		let result = video.serve(&self, &service, &active).await;
		drop(video);
		// Only release our own activation. The dbus-client lifetime is a
		// second cleanup path if the service disappeared or the task ended.
		let _ = timeout(Duration::from_secs(2), network::end(&service, &active)).await;
		result
	}
}

pub(super) async fn read(service: &Service) -> Result<Snapshot> {
	let state = network::read(service).await?;
	if state.scan.is_some() {
		worker::available().await?;
	}
	Ok(state)
}

pub(super) async fn scan(service: &Service, adapters: Vec<Adapter>) -> Result<Search> {
	network::scan(service, &adapters).await?;
	Ok(Search::start(adapters, Instant::now()))
}
