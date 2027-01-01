//! Bound the session manager call and never queue a suspend without a live permit.
use super::{Event, Failure};
use async_channel::Sender;
use async_io::Timer;
use futures_lite::{StreamExt, future};
use std::{
	sync::Arc,
	time::{Duration, Instant},
};

pub(super) const NAME: &str = "org.freedesktop.login1";
pub(super) const PATH: &str = "/org/freedesktop/login1";
pub(super) const MANAGER: &str = "org.freedesktop.login1.Manager";

pub(super) fn start(
	events: calloop::channel::Sender<Event>,
	id: Arc<()>,
	deadline: Instant,
) -> std::io::Result<()> {
	std::thread::Builder::new()
		.name("suspend".into())
		.spawn(move || {
			let status = async_io::block_on(future::or(
				async {
					let bus = zbus::Connection::system()
						.await
						.map_err(|_| Failure::Refused)?;
					request(&bus, deadline, |permit| {
						events
							.send(Event::Ready(id.clone(), permit))
							.map_err(|_| Failure::Lock)
					})
					.await
				},
				async {
					Timer::at(deadline + Duration::from_secs(30)).await;
					Err(Failure::Unconfirmed)
				},
			));
			let _ = events.send(Event::Finished(id, status));
		})?;
	Ok(())
}

async fn request(
	bus: &zbus::Connection,
	deadline: Instant,
	ready: impl FnOnce(Sender<()>) -> Result<(), Failure>,
) -> Result<(), Failure> {
	let manager = zbus::Proxy::new(bus, NAME, PATH, MANAGER)
		.await
		.map_err(|_| Failure::Refused)?;
	let allowed: String = manager
		.call("CanSuspend", &())
		.await
		.map_err(|_| Failure::Refused)?;
	if allowed != "yes" {
		return Err(Failure::Refused);
	}
	// Subscribe before requesting sleep. The method return alone says
	// nothing about the screen or the state of the seat on resume.
	let mut signals = manager
		.receive_signal("PrepareForSleep")
		.await
		.map_err(|_| Failure::Refused)?;
	let (send, receive) = async_channel::bounded(1);
	ready(send)?;
	// An external preparation that raced this permit supersedes it.
	future::or(
		async {
			while let Some(signal) = signals.next().await {
				if matches!(signal.body().deserialize::<bool>(), Ok(true)) {
					break;
				}
			}
			Err(Failure::Lock)
		},
		async { receive.recv().await.map_err(|_| Failure::Lock) },
	)
	.await?;
	if Instant::now() >= deadline {
		return Err(Failure::Timeout);
	}
	let (): () = manager
		.call("Suspend", &(false,))
		.await
		.map_err(|_| Failure::Refused)?;
	let mut preparing = false;
	while let Some(signal) = signals.next().await {
		match signal.body().deserialize::<bool>() {
			Ok(true) => preparing = true,
			Ok(false) if preparing => return Ok(()),
			_ => {}
		}
	}
	Err(Failure::Unconfirmed)
}

#[cfg(test)]
mod tests;
