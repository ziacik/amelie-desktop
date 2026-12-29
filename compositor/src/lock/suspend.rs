//! Only the physical desktop can install this private panel command.
//! The lock guard owns the request, including its non-transferable permit.
mod worker;
use super::*;
use amelie_desktop::suspend::{Failure, SIZE};
use calloop::channel;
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
use std::io::{self, Read};

pub(crate) enum Event {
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
		matches!(self.state, Phase::Starting | Phase::Armed(_))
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
	fn acknowledged(&mut self) -> io::Result<bool> {
		if !self.ready {
			let mut byte = [0];
			match self.status.read(&mut byte) {
				Ok(1) if byte[0] == b'\n' => self.ready = true,
				Err(e) if e.kind() == io::ErrorKind::WouldBlock => return Ok(false),
				_ => return Err(io::ErrorKind::InvalidData.into()),
			}
		}
		Ok(true)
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
		if worker::start(tx, attempt.id.clone(), attempt.deadline).is_err() {
			attempt.fail(Failure::Refused, self.suspend_events.as_ref());
		}
		guard.suspend = Some(attempt);
	}

	pub(super) fn suspending(&self) -> bool {
		self.guard
			.as_ref()
			.and_then(|g| g.suspend.as_ref())
			.is_some_and(|s| !matches!(s.state, Phase::Failed(..)))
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
		let Some(s) = &mut guard.suspend else { return };
		if !s.waiting() {
			return;
		}
		let error = if !self.focused || guard.attempts > 1 {
			Failure::Lock
		} else if Instant::now() >= s.deadline {
			Failure::Timeout
		} else {
			let Some(locker) = &mut guard.locker else {
				return;
			};
			if !presented
				|| !locker.confirmed
				|| self.screens.is_empty()
				|| self.screens.iter().any(|o| o.lock_root().is_none())
			{
				return;
			}
			let Phase::Armed(permit) = &s.state else {
				return;
			};
			match locker.acknowledged() {
				Ok(false) => return,
				Ok(true)
					if matches!(locker.child.try_wait(), Ok(None))
						&& self
							.clients
							.backend_handle()
							.get_client_data(locker.client.clone())
							.is_ok()
						&& permit.try_send(()).is_ok() =>
				{
					s.state = Phase::Submitted;
					return;
				}
				_ => Failure::Lock,
			}
		};
		s.fail(error, self.suspend_events.as_ref());
		self.layout();
	}

	// Returns true only after a matched prepare/resume pair.
	pub(crate) fn suspend_event(&mut self, event: Event) -> bool {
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
		let width = (SIZE.width as i32).min(viewport.size.w);
		let height = width * SIZE.height as i32 / SIZE.width as i32;
		let origin = ((viewport.size.w - width) as f64 / 2., 16.);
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
