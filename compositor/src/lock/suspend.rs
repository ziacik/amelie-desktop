//! Only the physical desktop enables the panel and lock-screen commands.
//! The lock guard owns the request, including its non-transferable permit.
mod button;
mod external;
mod worker;
use super::*;
use amelie_desktop::suspend::{Failure, SIZE};
pub(super) use button::Button;
pub(crate) use button::{Images, prepare_buttons};
use calloop::channel;
pub(super) use external::Cycle;
#[cfg(test)]
pub(super) use external::tests::{private_login, simulate_prepare};
pub(crate) use external::{Protection, watch_sleep};
use smithay::utils::Serial;
use smithay::{
	backend::{
		allocator::Fourcc,
		renderer::{
			element::{
				Kind,
				memory::{MemoryRenderBuffer, MemoryRenderBufferRenderElement},
			},
			gles::GlesRenderer,
		},
	},
	utils::Transform,
};
use std::io;

pub(crate) enum Event {
	Buttons(Vec<Vec<u8>>),
	Prepare(Cycle),
	Resume(Arc<()>),
	Ready(Arc<()>, async_channel::Sender<()>),
	Finished(Arc<()>, std::result::Result<(), Failure>),
	Banner(Arc<()>, Failure, Vec<u8>),
}

pub(super) struct Attempt {
	id: Arc<()>,
	deadline: Instant,
	state: Phase,
}

enum Phase {
	Withdrawing(Serial),
	Starting,
	Armed(async_channel::Sender<()>),
	Submitted,
	Failed(Failure, Option<MemoryRenderBuffer>),
}

impl Attempt {
	fn new() -> Self {
		Self {
			id: Arc::new(()),
			deadline: Instant::now() + Duration::from_secs(12),
			state: Phase::Starting,
		}
	}

	fn waiting(&self) -> bool {
		matches!(
			self.state,
			Phase::Withdrawing(_) | Phase::Starting | Phase::Armed(_)
		)
	}

	fn start(&mut self, tx: &channel::Sender<Event>) {
		self.state = Phase::Starting;
		if worker::start(tx.clone(), self.id.clone(), self.deadline).is_err() {
			self.fail(Failure::Refused, Some(tx));
		}
	}

	fn fail(&mut self, reason: Failure, events: Option<&channel::Sender<Event>>) {
		if matches!(self.state, Phase::Failed(..)) {
			return;
		}
		// Dropping the sender invalidates an outstanding request even if
		// the service or the locker recovers immediately afterwards.
		self.state = Phase::Failed(reason, None);
		let (title, hint) = reason.message();
		eprintln!("{title}. {hint}");
		if let Some(tx) = events.cloned() {
			let id = self.id.clone();
			let _ = std::thread::Builder::new()
				.name("lock-notice".into())
				.spawn(move || {
					if let Ok(pixels) = reason.render() {
						let _ = tx.send(Event::Banner(id, reason, pixels));
					}
				});
		}
	}
}

impl Locker {
	// Datagram boundaries distinguish the initial ready byte, changes in PAM
	// state, authentication for a specific wl_keyboard.enter and a reply
	// for one specific wl_keyboard.leave serial.
	fn update(&mut self, expected: Option<Serial>) -> io::Result<bool> {
		let mut confirmed = false;
		let mut bytes = [0; 6];
		loop {
			match self.status.recv(&mut bytes) {
				Ok(1) => match bytes[0] {
					b'\n' => self.ready = true,
					b'B' => self.busy = true,
					b'I' => self.busy = false,
					_ => return Err(io::ErrorKind::InvalidData.into()),
				},
				Ok(5) if bytes[0] == b'U' => {
					self.authenticated =
						Some(u32::from_ne_bytes(bytes[1..5].try_into().unwrap()).into());
				}
				Ok(4) => {
					let serial = u32::from_ne_bytes(bytes[..4].try_into().unwrap());
					confirmed |= expected == Some(serial.into());
				}
				Err(e) if e.kind() == io::ErrorKind::WouldBlock => return Ok(confirmed),
				_ => return Err(io::ErrorKind::InvalidData.into()),
			}
		}
	}
}

impl Desktop {
	pub(crate) fn request_suspend(&mut self) {
		let Some(tx) = self.suspend_events.clone() else {
			return;
		};
		if self.locked() || self.exclusive.is_some() || !self.focused || self.screens.is_empty() {
			return;
		}
		self.request_lock();
		let Some(guard) = self.guard.as_mut() else {
			return;
		};
		let mut attempt = Attempt::new();
		attempt.start(&tx);
		guard.suspend = Some(attempt);
	}

	pub(super) fn suspending(&self) -> bool {
		self.guard.as_ref().is_some_and(|g| {
			g.cycle.is_some()
				|| g.suspend
					.as_ref()
					.is_some_and(|s| !matches!(s.state, Phase::Failed(..)))
		})
	}

	pub(crate) fn abort_pending_suspend(&mut self) {
		if let Some(s) = self.guard.as_mut().and_then(|g| g.suspend.as_mut())
			&& s.waiting()
		{
			s.fail(Failure::Lock, self.suspend_events.as_ref());
			self.layout();
		}
	}

	// Run after checking the child and connector set, on the desktop owner.
	pub(crate) fn check_suspend(&mut self, presented: bool) {
		let Some(guard) = &mut self.guard else { return };
		if let Some(locker) = &mut guard.locker {
			let before = (locker.ready, locker.busy);
			let expected = guard.suspend.as_ref().and_then(|s| match s.state {
				Phase::Withdrawing(serial) => Some(serial),
				_ => None,
			});
			let reply = locker.update(expected);
			if before != (locker.ready, locker.busy) {
				guard.button = Button::default();
				self.redraw = true;
			}
			if reply.is_err() {
				self.abort_pending_suspend();
				return;
			}
			if expected.is_some() {
				if locker.busy {
					guard.suspend = None;
					self.layout();
					return;
				}
				if matches!(reply, Ok(true))
					&& let Some(tx) = &self.suspend_events
				{
					guard.suspend.as_mut().unwrap().start(tx);
				}
			}
		}
		let Some(s) = &mut guard.suspend else { return };
		if !s.waiting() {
			return;
		}
		let error = if !self.focused {
			Failure::Lock
		} else if Instant::now() >= s.deadline {
			Failure::Timeout
		} else {
			let Some(locker) = &mut guard.locker else {
				return;
			};
			if !presented
				|| !locker.ready
				|| !locker.confirmed
				|| self.screens.is_empty()
				|| self.screens.iter().any(|o| o.lock_root().is_none())
			{
				return;
			}
			let Phase::Armed(permit) = &s.state else {
				return;
			};
			if !locker.busy
				&& matches!(locker.child.try_wait(), Ok(None))
				&& self
					.clients
					.backend_handle()
					.get_client_data(locker.client.clone())
					.is_ok()
				&& permit.try_send(()).is_ok()
			{
				s.state = Phase::Submitted;
				return;
			}
			Failure::Lock
		};
		s.fail(error, self.suspend_events.as_ref());
		self.layout();
	}

	// Returns true only after a matched prepare/resume pair.
	pub(crate) fn suspend_event(&mut self, event: Event) -> bool {
		match event {
			Event::Buttons(frames) => {
				self.lock_buttons = Some(Images::new(frames));
				self.redraw |= self.locked();
				return false;
			}
			Event::Prepare(cycle) => {
				self.prepare_sleep(cycle);
				return false;
			}
			Event::Resume(id) => return self.finish_sleep(id),
			_ => {}
		}
		let Some(guard) = &mut self.guard else {
			return false;
		};
		let Some(s) = &mut guard.suspend else {
			return false;
		};
		let mut resumed = false;
		match event {
			Event::Ready(id, permit)
				if Arc::ptr_eq(&id, &s.id) && matches!(s.state, Phase::Starting) =>
			{
				s.state = Phase::Armed(permit);
			}
			Event::Finished(id, result) if Arc::ptr_eq(&id, &s.id) => match result {
				Ok(()) if matches!(s.state, Phase::Submitted) => {
					guard.suspend = None;
					resumed = true;
				}
				Err(reason) => s.fail(reason, self.suspend_events.as_ref()),
				_ => return false,
			},
			Event::Banner(id, reason, pixels) if Arc::ptr_eq(&id, &s.id) => {
				if let Phase::Failed(current, buffer) = &mut s.state
					&& *current == reason
				{
					*buffer = Some(MemoryRenderBuffer::from_slice(
						&pixels,
						Fourcc::Abgr8888,
						(SIZE.width as i32, SIZE.height as i32),
						1,
						Transform::Normal,
						None,
					));
				}
			}
			_ => return false,
		}
		self.layout();
		self.redraw = true;
		resumed
	}

	pub(crate) fn lock_notice(
		&self,
		renderer: &mut GlesRenderer,
		viewport: crate::geometry::Rect,
	) -> Result<Option<MemoryRenderBufferRenderElement<GlesRenderer>>> {
		let Some(Attempt {
			state: Phase::Failed(_, Some(buffer)),
			..
		}) = self.guard.as_ref().and_then(|g| g.suspend.as_ref())
		else {
			return Ok(None);
		};
		// Don't obscure the clock or cover the action when its label opens.
		let w = viewport.size.w as f64;
		let h = viewport.size.h as f64;
		let margin = (h / 60.).min(16.);
		let scale = 1_f64.min(w / 370.).min(h / 400.);
		let below = self.lock_button_available()
			&& w < SIZE.width as f64 + 2. * (amelie_desktop::suspend::BUTTON.0 as f64 + 24.);
		let available = if below {
			h * 0.53 - 156. * scale - margin
		} else {
			h * 0.47 - 114. * scale - 2. * margin
		};
		let factor = 1_f64
			.min(w / SIZE.width as f64)
			.min(available / SIZE.height as f64);
		let width = (SIZE.width as f64 * factor).round().max(1.) as i32;
		let height = (SIZE.height as f64 * factor).round().max(1.) as i32;
		let y = if below {
			h - height as f64 - margin
		} else {
			margin
		};
		let origin = ((w - width as f64) / 2., y);
		Ok(Some(MemoryRenderBufferRenderElement::from_buffer(
			renderer,
			origin,
			buffer,
			None,
			Some(smithay::utils::Rectangle::from_size(
				(SIZE.width as f64, SIZE.height as f64).into(),
			)),
			Some((width, height).into()),
			Kind::Unspecified,
		)?))
	}
}

#[cfg(test)]
pub(super) fn arm_test(d: &mut Desktop) -> (Arc<()>, async_channel::Receiver<()>) {
	let s = Attempt::new();
	let id = s.id.clone();
	d.guard.as_mut().expect("lock requested").suspend = Some(s);
	let (tx, rx) = async_channel::bounded(1);
	assert!(!d.suspend_event(Event::Ready(id.clone(), tx)));
	(id, rx)
}

#[cfg(test)]
pub(super) fn armed(d: &Desktop) -> bool {
	d.guard
		.as_ref()
		.and_then(|g| g.suspend.as_ref())
		.is_some_and(|s| matches!(s.state, Phase::Armed(_)))
}

#[cfg(test)]
mod tests {
	use super::*;
	use smithay::reexports::wayland_server::Display;

	#[test]
	fn refusal_timeout_lost_seat_and_failed_locker_invalidate_the_permit() {
		for reason in [
			Failure::Lock,
			Failure::Refused,
			Failure::Timeout,
			Failure::Unconfirmed,
		] {
			let display = Display::<Desktop>::new().unwrap();
			let mut d = crate::new_desktop(display.handle()).unwrap();
			d.configure_nested((960, 600).into(), 1);
			d.focus_mode = Some("smithay-focus");
			d.request_suspend();
			assert!(!d.locked(), "no hardware capability installed");
			d.request_lock();
			let (id, rx) = arm_test(&mut d);
			assert!(d.suspending());
			d.suspend_event(Event::Finished(Arc::new(()), Err(Failure::Refused)));
			assert!(d.suspending());
			match reason {
				Failure::Lock => {
					d.check_locker(|| Ok(Command::new("/no-such-directory/amelie-lock")))
				}
				Failure::Timeout => {
					d.guard.as_mut().unwrap().suspend.as_mut().unwrap().deadline = Instant::now();
					d.check_suspend(false);
				}
				Failure::Unconfirmed => {
					d.host_focus(false);
					d.check_suspend(true);
				}
				Failure::Refused => {
					d.suspend_event(Event::Finished(id.clone(), Err(reason)));
				}
			}
			assert!(rx.is_closed() && rx.is_empty());
			assert!(d.locked() && !d.suspending());
			assert!(!d.suspend_event(Event::Finished(id.clone(), Ok(()))));
			let (tx, late) = async_channel::bounded(1);
			d.suspend_event(Event::Ready(id, tx));
			d.check_suspend(true);
			assert!(late.is_closed() && late.is_empty());
			d.unlock();
			assert!(d.locked());
		}
	}

	#[test]
	#[ignore = "scripts/test-video.sh provides surfaceless EGL"]
	fn lock_on_smithay_shows_a_failure_without_a_locker() -> Result<()> {
		let display = Display::<Desktop>::new()?;
		let mut d = crate::new_desktop(display.handle())?;
		d.configure_nested((960, 600).into(), 1);
		d.focus_mode = Some("smithay-focus");
		d.request_lock();
		let (id, rx) = arm_test(&mut d);
		d.check_locker(|| Ok(Command::new("/no-such-directory/amelie-lock")));
		assert!(rx.is_closed() && rx.is_empty());
		d.suspend_event(Event::Banner(id, Failure::Lock, Failure::Lock.render()?));
		let mut renderer = crate::tests::capture::renderer()?;
		let frame = crate::tests::capture::frame(&d, &mut renderer, "suspend-failed.png")?;
		assert!(
			frame
				.as_chunks::<4>()
				.0
				.iter()
				.any(|p| p[..3] == [255, 171, 163])
		);
		assert_eq!(&frame[(330 * 960 + 480) * 4..][..3], &[16, 35, 42]);
		Ok(())
	}
}
