//! A system sleep transition can start outside the shell. Only the monitor
//! owns the logind delay FD. The display thread merely confirms page flips.
use super::{
	worker::{MANAGER, NAME, PATH},
	*,
};
use async_io::Timer;
use futures_lite::{StreamExt, future};
use zbus::{
	Connection, Proxy,
	proxy::{Builder, CacheProperties, SignalStream},
	zvariant::OwnedFd,
};

pub(crate) struct Cycle {
	id: Arc<()>,
	protected: Option<async_channel::Sender<()>>,
}

// The guard can hide all windows with an opaque clear even when its
// authentication client is unavailable or has just been replaced.
#[derive(Clone, PartialEq)]
pub(crate) struct Protection {
	guard: Arc<()>,
	client: Option<ClientId>,
}

impl Desktop {
	pub(super) fn prepare_sleep(&mut self, cycle: Cycle) {
		self.enter_guard();
		let guard = self.guard.as_mut().unwrap();
		guard.button = Button::default();
		// An explicit request already sent to logind will see this same
		// signal. Revoke any unspent permit instead of submitting it later.
		guard.suspend = guard
			.suspend
			.take()
			.filter(|s| matches!(s.state, Phase::Submitted));
		guard.cycle = Some(cycle);
		self.layout();
		self.redraw = true;
	}

	pub(super) fn finish_sleep(&mut self, id: Arc<()>) -> bool {
		let Some(guard) = self.guard.as_mut() else {
			return false;
		};
		if !guard
			.cycle
			.as_ref()
			.is_some_and(|c| Arc::ptr_eq(&c.id, &id))
		{
			return false;
		}
		guard.cycle = None;
		self.layout();
		self.redraw = true;
		true
	}

	pub(crate) fn protection(&self) -> Option<Protection> {
		Some(Protection {
			guard: self.guard.as_ref()?.id.clone(),
			client: self.lock_client().cloned(),
		})
	}

	// Called only for a complete scanout set. The external delay covers
	// opaque presentation, while the shell additionally requires a live,
	// confirmed and mapped locker for its own Suspend request.
	pub(crate) fn check_protection<'a>(
		&mut self,
		frames: impl ExactSizeIterator<Item = Option<&'a Protection>> + Clone,
	) -> bool {
		let Some(guard) = &self.guard else {
			return false;
		};
		if frames.len() != self.screens.len()
			|| !frames
				.clone()
				.all(|p| p.is_some_and(|p| Arc::ptr_eq(&p.guard, &guard.id)))
		{
			return false;
		}
		self.release_delay();
		let clients = frames.map(|p| p.and_then(|p| p.client.as_ref()));
		self.confirm_lock(clients.clone());
		self.lock_client()
			.is_some_and(|id| clients.into_iter().all(|c| c == Some(id)))
	}

	pub(crate) fn release_delay(&mut self) {
		if let Some(cycle) = self.guard.as_mut().and_then(|g| g.cycle.as_mut())
			&& let Some(tx) = cycle.protected.take()
		{
			let _ = tx.try_send(());
		}
	}

	// The result may already have been queued on the Wayland socket when
	// the compositor handled a sleep and wake in a single dispatch.
	pub(in crate::lock) fn fresh_authentication(&mut self) -> bool {
		let keyboard = self.seat.get_keyboard().unwrap();
		let Some(enter) = keyboard.last_enter() else {
			return false;
		};
		if !self.focused || keyboard.current_focus() != self.lock_keyboard_focus() {
			return false;
		}
		self.guard
			.as_mut()
			.and_then(|g| g.locker.as_mut())
			.is_some_and(|l| l.update(None).is_ok() && l.authenticated.take() == Some(enter))
	}
}

type Events = channel::Sender<Event>;

pub(crate) fn watch_sleep(events: Events) -> io::Result<()> {
	std::thread::Builder::new()
		.name("sleep-monitor".into())
		.spawn(move || async_io::block_on(monitor(&events, zbus::connection::Builder::system)))?;
	Ok(())
}

async fn monitor<'a>(
	events: &Events,
	connect: impl Fn() -> zbus::Result<zbus::connection::Builder<'a>>,
) {
	let mut retry = 1;
	loop {
		let result = async {
			let bus = connect()?
				.method_timeout(Duration::from_secs(3))
				.build()
				.await?;
			watch(&bus, events, &mut retry).await
		}
		.await;
		if result.is_ok() {
			return;
		}
		if retry == 1 {
			eprintln!("Sledovanie uspania cez logind je nedostupné. Skúšam sa znova pripojiť.");
		}
		Timer::after(Duration::from_secs(retry)).await;
		retry = (retry * 2).min(10);
	}
}

fn lost() -> zbus::Error {
	zbus::Error::Failure("Spojenie s logind sa prerušilo.".into())
}

async fn watch(bus: &Connection, events: &Events, retry: &mut u64) -> zbus::Result<()> {
	let manager = Builder::<Proxy<'_>>::new(bus)
		.destination(NAME)?
		.path(PATH)?
		.interface(MANAGER)?
		.cache_properties(CacheProperties::No)
		.build()
		.await?;
	let mut owners = manager.receive_owner_changed().await?;
	let mut signals = manager.receive_signal("PrepareForSleep").await?;
	future::or(
		async {
			owners.next().await;
			Err(lost())
		},
		async {
			let max: u64 = manager.get_property("InhibitDelayMaxUSec").await?;
			let budget =
				Duration::from_micros(max.saturating_sub(100_000)).min(Duration::from_secs(5));
			*retry = 1;
			let mut first = true;
			loop {
				// Poll the signal stream even while Inhibit is in flight.
				// Keep the pending call and any received FD alive until
				// protection, cancellation, service loss or the deadline.
				let inhibit = async {
					let args = ("sleep", "Amélie", "Zamknutie obrazoviek", "delay");
					let delay = manager.call::<_, _, OwnedFd>("Inhibit", &args).await;
					if delay.is_err() {
						eprintln!("Logind nepovolil odklad. Uspatie môže predbehnúť zámok.");
					}
					future::pending().await
				};
				let Some((_finish, resumed)) = future::or(
					inhibit,
					prepare(&manager, &mut signals, events, first, budget),
				)
				.await?
				else {
					return Ok(());
				};
				first = false;
				if !resumed {
					future::or(until(&mut signals, false), check_resume(&manager)).await?;
				}
			}
		},
	)
	.await
}

async fn prepare<'a>(
	manager: &Proxy<'_>,
	signals: &mut SignalStream<'_>,
	events: &'a Events,
	first: bool,
	budget: Duration,
) -> zbus::Result<Option<(Finish<'a>, bool)>> {
	// On a fresh subscription the original signal might have preceded it.
	future::or(until(signals, true), async {
		if first && manager.get_property::<bool>("PreparingForSleep").await? {
			Ok(())
		} else {
			future::pending().await
		}
	})
	.await?;
	let (tx, rx) = async_channel::bounded(1);
	let id = Arc::new(());
	if events
		.send(Event::Prepare(Cycle {
			id: id.clone(),
			protected: Some(tx),
		}))
		.is_err()
	{
		return Ok(None);
	}
	let finish = Finish(id, events);
	let resumed = future::or(
		async { until(signals, false).await.map(|()| true) },
		async {
			let confirmed = future::or(async { rx.recv().await.is_ok() }, async {
				Timer::after(budget).await;
				false
			})
			.await;
			if !confirmed {
				eprintln!(
					"Pred uspatím chýba potvrdenie ochrany obrazoviek. Plocha zostáva zamknutá."
				);
			}
			Ok(false)
		},
	)
	.await?;
	Ok(Some((finish, resumed)))
}

// The monotonic timer pauses during sleep. Recover a lost wake
// signal from system state, never from elapsed time alone.
async fn check_resume(manager: &Proxy<'_>) -> zbus::Result<()> {
	loop {
		Timer::after(Duration::from_secs(30)).await;
		if !manager.get_property::<bool>("PreparingForSleep").await? {
			return Ok(());
		}
	}
}

async fn until(signals: &mut SignalStream<'_>, active: bool) -> zbus::Result<()> {
	while let Some(message) = signals.next().await {
		if message.body().deserialize::<bool>()? == active {
			return Ok(());
		}
	}
	Err(lost())
}

// A cancelled sleep or disappeared service must also end the transition.
// Only fresh PAM authentication can subsequently remove the guard.
struct Finish<'a>(Arc<()>, &'a Events);
impl Drop for Finish<'_> {
	fn drop(&mut self) {
		let _ = self.1.send(Event::Resume(self.0.clone()));
	}
}

#[cfg(test)]
pub(in crate::lock) mod tests;
