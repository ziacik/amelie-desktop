//! Desktop notifications are compositor overlays. They never own a seat,
//! appear as a surface, execute an action locally or enter a captured frame.
mod bus;
mod queue;
#[cfg(test)]
mod tests;

use crate::{
	Desktop, OutputId, Result, State,
	geometry::{Position, Rect},
};
use amelie_desktop::{
	notification::{Card, Choice, SIZE},
	render_overlay,
	screenshot::Bitmap,
};
use calloop::{LoopHandle, channel};
use queue::{Queue, Signal, Ticket};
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
use std::{
	sync::{Arc, mpsc},
	time::{Duration, Instant},
};

#[derive(Clone, Copy, PartialEq, Eq)]
struct Look {
	ticket: Ticket,
	hover: Option<Choice>,
}

struct Paint {
	look: Look,
	card: Arc<Card>,
	index: usize,
	reminded: bool,
}

struct Shown {
	look: Look,
	buffer: MemoryRenderBuffer,
	since: Instant,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Place {
	output: OutputId,
	bounds: Rect,
}

pub(super) struct Notifications {
	queue: Queue,
	signals: async_channel::Sender<Signal>,
	paint: mpsc::SyncSender<Paint>,
	pending: bool,
	place: Option<Place>,
	shown: Option<Shown>,
	held: Option<(Ticket, Choice)>,
}

impl Notifications {
	pub(super) fn start<B: 'static>(handle: &LoopHandle<'static, State<B>>) -> Result<Self> {
		let (requests, events) = channel::sync_channel::<bus::Request>(32);
		let (signals, outgoing) = async_channel::bounded(256);
		handle.insert_source(events, |event, _, state| {
			if let channel::Event::Msg(request) = event
				&& let Some(n) = &mut state.desktop.notifications
			{
				let answer = if n.congested() {
					Err(queue::Error::Capacity)
				} else {
					match request.op {
						bus::Operation::Notify(id, notice) => n.queue.notify(id, notice),
						bus::Operation::Close(owner, id) => {
							n.queue.close(&owner, id).map(|closed| {
								let _ = n.signals.try_send(closed);
								id
							})
						}
					}
				};
				let _ = request.reply.try_send(answer);
			}
		})?;
		std::thread::Builder::new()
			.name("notifications".into())
			.spawn(move || {
				if async_io::block_on(bus::serve(requests, outgoing)).is_err() {
					eprintln!("Služba upozornení nie je dostupná.");
				}
			})?;

		// At most one rasterization in flight. If a replacement or a pointer
		// move arrives meanwhile, the next pass paints only the latest state.
		let (paint, jobs) = mpsc::sync_channel::<Paint>(1);
		let (tx, frames) = channel::channel::<(Look, Option<Bitmap>)>();
		handle.insert_source(frames, |message, _, state| {
			let channel::Event::Msg((look, bitmap)) = message else {
				return;
			};
			if let Some(n) = &mut state.desktop.notifications {
				n.pending = false;
				if n.queue.current().is_some_and(|e| e.ticket == look.ticket)
					&& let Some(place) = n.place
				{
					let Some(bitmap) = bitmap else {
						// Fail closed if there is no way to display a choice.
						let failed = n.queue.failed(look.ticket);
						n.emit(failed);
						return;
					};
					let now = Instant::now();
					let since = n
						.shown
						.as_ref()
						.filter(|s| s.look.ticket == look.ticket)
						.map_or(now, |s| s.since);
					let first = n.shown.is_none();
					n.shown = Some(Shown {
						look,
						since,
						buffer: MemoryRenderBuffer::from_slice(
							&bitmap.pixels,
							Fourcc::Abgr8888,
							bitmap.size,
							1,
							Transform::Normal,
							None,
						),
					});
					state.desktop.redraw = true;
					if first && place.bounds.contains(state.desktop.notification_pointer()) {
						state.desktop.refresh_pointer();
					}
				}
			}
		})?;
		std::thread::Builder::new()
			.name("notification-card".into())
			.spawn(move || {
				while let Ok(job) = jobs.recv() {
					let stamp = if job.reminded { "pripomienka" } else { "teraz" };
					let view = job.card.view(job.index, job.look.hover, stamp);
					if tx
						.send((job.look, render_overlay(view, SIZE).ok()))
						.is_err()
					{
						break;
					}
				}
			})?;
		Ok(Self {
			queue: Queue::default(),
			signals,
			paint,
			pending: false,
			place: None,
			shown: None,
			held: None,
		})
	}

	// Leave room for all outstanding close signals even on a stalled bus.
	fn congested(&self) -> bool {
		self.signals.len() >= 256 - queue::LIMIT - 2 || self.signals.is_closed()
	}

	fn emit(&self, signals: Vec<Signal>) {
		for signal in signals {
			let _ = self.signals.try_send(signal);
		}
	}

	pub(super) fn timeout(&self) -> Option<Duration> {
		self.queue.timeout(Instant::now())
	}

	fn target(&self, point: Position) -> Option<(Ticket, Choice)> {
		let shown = self.shown.as_ref()?;
		let entry = self.queue.current()?;
		if shown.look.ticket != entry.ticket {
			return None;
		}
		let relative = point - self.place?.bounds.loc;
		Some((entry.ticket, entry.notice.card.hit(relative.x, relative.y)?))
	}

	fn update(&mut self, place: Option<Place>, pointer: Position, now: Instant) {
		if self.place != place {
			self.place = place;
			self.held = None;
		}
		let Some(place) = place else {
			self.shown = None;
			return;
		};
		let Some(entry) = self.queue.current() else {
			return;
		};
		let ticket = entry.ticket;
		let relative = pointer - place.bounds.loc;
		let look = Look {
			ticket,
			hover: entry.notice.card.hit(relative.x, relative.y),
		};
		if self.shown.as_ref().is_some_and(|s| s.look.ticket != ticket) {
			// Keep the old image until its atomic replacement is ready, but
			// disarm it immediately. New IDs never inherit an old image.
			self.held = None;
			self.shown.take_if(|s| s.look.ticket.id != ticket.id);
		}
		if !self.pending && self.shown.as_ref().is_none_or(|s| s.look != look) {
			self.pending = self
				.paint
				.try_send(Paint {
					look,
					card: entry.notice.card.clone(),
					index: entry.index,
					reminded: entry.reminded,
				})
				.is_ok();
		}
		if self.shown.as_ref().is_some_and(|s| s.look.ticket == ticket) {
			self.queue.presented(ticket, now);
		}
	}

	fn visible(&self) -> Option<Place> {
		self.shown.as_ref()?;
		self.place
	}
}

impl Desktop {
	fn notification_pointer(&self) -> Position {
		self.seat
			.get_pointer()
			.unwrap()
			.current_location()
			.to_i32_floor()
	}

	fn allow_notification(&self) -> bool {
		self.focused
			&& !self.locked()
			&& !self.authorizing()
			&& !self.choosing_cast()
			&& self.capture.picker.is_none()
			&& self.launcher.is_none()
			&& !self.launch_focus
			&& self.selection.is_none()
			&& self.exclusive.is_none()
			&& self.drag.is_none()
	}

	fn notification_place(&self, n: &Notifications) -> Option<Place> {
		n.queue.current()?;
		if !self.allow_notification() {
			return None;
		}
		let screen = n
			.place
			.and_then(|p| self.screen(p.output))
			.or_else(|| {
				self.front_to_back()
					.next()
					.and_then(|w| self.screen(w.output?))
			})
			.or_else(|| self.pointer_screen())?;
		let rect = screen.rect;
		if rect.size.w < SIZE.0 || rect.size.h < SIZE.1 + 64 {
			return None;
		}
		let x = (rect.size.w - SIZE.0 - 32).max(0);
		let y = 92.min(rect.size.h - SIZE.1);
		let bounds = Rect::new(rect.loc + Position::from((x, y)), SIZE.into());
		if self.cast_stop().is_some_and(|stop| stop.overlaps(bounds)) {
			return None;
		}
		Some(Place {
			output: screen.id,
			bounds,
		})
	}

	pub(super) fn refresh_notifications(&mut self) {
		let Some(mut n) = self.notifications.take() else {
			return;
		};
		let now = Instant::now();
		let signals = n.queue.tick(now);
		n.emit(signals);
		let old = n.visible();
		let place = self.notification_place(&n);
		let pointer = self.notification_pointer();
		n.update(place, pointer, now);
		let new = n.visible();
		let hovered = new
			.filter(|p| p.bounds.contains(pointer))
			.and_then(|_| n.shown.as_ref().map(|card| card.look.ticket));
		n.queue.hover(hovered, now);
		self.notifications = Some(n);
		if old != new {
			self.redraw = true;
			if [old, new]
				.into_iter()
				.flatten()
				.any(|p| p.bounds.contains(pointer))
			{
				self.refresh_pointer();
			}
		}
	}

	pub(super) fn notification_at(&self, point: Position) -> bool {
		self.notifications
			.as_ref()
			.and_then(Notifications::visible)
			.is_some_and(|p| p.bounds.contains(point) && self.allow_notification())
	}

	pub(super) fn notification_press(&mut self, left: bool) -> bool {
		let point = self.notification_pointer();
		if !self.notification_at(point) || self.seat.get_pointer().unwrap().is_grabbed() {
			return false;
		}
		if left && let Some(n) = &mut self.notifications {
			n.held = n.target(point).filter(|(_, choice)| {
				*choice != Choice::Invoke
					|| n.shown
						.as_ref()
						.is_some_and(|s| s.since.elapsed() >= Duration::from_millis(200))
			});
		}
		true
	}

	pub(super) fn notification_release(&mut self) {
		let point = self.notification_pointer();
		let available = self.notification_at(point);
		if let Some(n) = &mut self.notifications
			&& let Some((ticket, choice)) = n.held.take()
			&& available
			&& n.target(point) == Some((ticket, choice))
			&& !n.congested()
		{
			let signals = n.queue.choose(ticket, choice, Instant::now());
			n.emit(signals);
		}
	}

	pub(super) fn notification_element(
		&self,
		renderer: &mut GlesRenderer,
		viewport: Rect,
	) -> Result<Option<MemoryRenderBufferRenderElement<GlesRenderer>>> {
		let Some(n) = &self.notifications else {
			return Ok(None);
		};
		let (Some(place), Some(shown)) = (n.place, &n.shown) else {
			return Ok(None);
		};
		if !self.allow_notification()
			|| self.screen(place.output).is_none_or(|s| s.rect != viewport)
		{
			return Ok(None);
		}
		let at = place.bounds.loc - viewport.loc;
		Ok(Some(MemoryRenderBufferRenderElement::from_buffer(
			renderer,
			(at.x as f64, at.y as f64),
			&shown.buffer,
			None,
			None,
			None,
			Kind::Unspecified,
		)?))
	}
}
