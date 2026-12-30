//! A single short-lived, compositor-owned monitor choice. The portal and
//! PipeWire workers only hold a revocable lease, never desktop state.
mod pipewire;
mod portal;

use crate::{
	Desktop, OutputId, Result, State,
	geometry::{Position, Rect},
};
use amelie_desktop::{
	cast::{self, CARD_SIZE, Choice, STOP_SIZE},
	screenshot::Bitmap,
};
use calloop::{LoopHandle, channel};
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
	input::keyboard::Keysym,
	utils::Transform,
};
use std::{
	sync::{
		Arc,
		atomic::{AtomicBool, Ordering},
		mpsc,
	},
	time::{Duration, Instant},
};

type Answer = std::result::Result<(u32, Rect), u32>;

struct Lease {
	answer: async_channel::Sender<Answer>,
	events: channel::Sender<Event>,
	ended: async_channel::Sender<()>,
	stopped: AtomicBool,
}

impl Lease {
	fn live(&self) -> bool {
		!self.stopped.load(Ordering::Acquire)
	}
	fn stop(self: &Arc<Self>) {
		if !self.stopped.swap(true, Ordering::AcqRel) {
			self.answer.close();
			let _ = self.events.send(Event::Stop(self.clone()));
			let _ = self.ended.try_send(());
		}
	}
}

enum Event {
	Ask(Arc<Lease>, String),
	Painted(Arc<Lease>, Vec<[Bitmap; 2]>, Bitmap),
	Frame(Arc<Lease>, mpsc::SyncSender<Vec<u8>>),
	Stop(Arc<Lease>),
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Monitor {
	id: OutputId,
	rect: Rect,
}

impl Monitor {
	fn card(self) -> Rect {
		let area = self.rect;
		let origin = area.loc
			+ Position::from((
				(area.size.w - CARD_SIZE.0) / 2,
				(area.size.h - CARD_SIZE.1) / 2,
			));
		Rect::new(origin, CARD_SIZE.into())
	}
	fn stop(self) -> Rect {
		let area = self.rect;
		let origin = area.loc
			+ Position::from((
				(area.size.w - STOP_SIZE.0) / 2,
				area.size.h - STOP_SIZE.1 - 20,
			));
		Rect::new(origin, STOP_SIZE.into())
	}
}

pub(super) struct Cast {
	lease: Arc<Lease>,
	outputs: Vec<Monitor>,
	phase: Phase,
}

enum Phase {
	Preparing,
	Choose {
		cards: Vec<[MemoryRenderBuffer; 2]>,
		selected: usize,
		stop: MemoryRenderBuffer,
		after: Instant,
	},
	Live {
		source: Monitor,
		stop: MemoryRenderBuffer,
		next: Option<mpsc::SyncSender<Vec<u8>>>,
	},
}

impl Drop for Cast {
	fn drop(&mut self) {
		self.lease.stop();
	}
}

fn buffer(bitmap: Bitmap) -> MemoryRenderBuffer {
	MemoryRenderBuffer::from_slice(
		&bitmap.pixels,
		Fourcc::Abgr8888,
		bitmap.size,
		1,
		Transform::Normal,
		None,
	)
}

fn paint(
	lease: &Arc<Lease>,
	app: &str,
	outputs: &[Monitor],
) -> std::result::Result<(), &'static str> {
	let mut cards = Vec::new();
	for (i, s) in outputs.iter().enumerate() {
		if !lease.live() {
			return Ok(());
		}
		let label = format!(
			"Monitor {}  ·  {} × {}",
			i + 1,
			s.rect.size.w,
			s.rect.size.h
		);
		let render =
			|active| amelie_desktop::render_overlay(cast::card(app, &label, active), CARD_SIZE);
		cards.push([render(false)?, render(true)?]);
	}
	let stop = amelie_desktop::render_overlay(cast::stop(), STOP_SIZE)?;
	lease
		.events
		.send(Event::Painted(lease.clone(), cards, stop))
		.map_err(|_| "desktop closed")
}

pub(super) fn start<B: 'static>(handle: &LoopHandle<'static, State<B>>) -> Result<()> {
	let (tx, rx) = channel::channel();
	handle.insert_source(rx, |msg, _, state| {
		if let channel::Event::Msg(event) = msg {
			state.desktop.cast_event(event);
		}
	})?;
	portal::listen(tx)?;
	Ok(())
}

impl Desktop {
	fn can_choose(&self) -> bool {
		self.focused
			&& !self.locked()
			&& !self.authorizing()
			&& self.exclusive.is_none()
			&& self.launcher.is_none()
			&& self.drag.is_none()
			&& self.selection.is_none()
			&& self.capture.picker.is_none()
			&& self.pressed_buttons.is_empty()
			&& !self.seat.get_pointer().unwrap().is_grabbed()
			&& !self.seat.get_keyboard().unwrap().is_grabbed()
	}

	fn ask_cast(&mut self, lease: Arc<Lease>, app: String) {
		let outputs: Vec<_> = self
			.screens
			.iter()
			.map(|s| Monitor {
				id: s.id,
				rect: s.rect,
			})
			.collect();
		if self.cast.is_some()
			|| !self.can_choose()
			|| !lease.live()
			|| outputs.is_empty()
			|| outputs.iter().any(|o| {
				o.rect.size.w < CARD_SIZE.0
					|| o.rect.size.h < CARD_SIZE.1
					|| i64::from(o.rect.size.w) * i64::from(o.rect.size.h) > 16 * 1024 * 1024
			}) {
			lease.stop();
			return;
		}
		self.cast = Some(Cast {
			lease: lease.clone(),
			outputs: outputs.clone(),
			phase: Phase::Preparing,
		});
		if std::thread::Builder::new()
			.name("cast-picker".into())
			.spawn(move || {
				if paint(&lease, &app, &outputs).is_err() {
					lease.stop();
				}
			})
			.is_err()
		{
			self.stop_cast();
		}
	}

	fn cast_event(&mut self, event: Event) {
		let Some(cast) = &mut self.cast else {
			if let Event::Ask(lease, app) = event {
				self.ask_cast(lease, app);
			}
			return;
		};
		let ours = |lease: &Arc<Lease>| Arc::ptr_eq(lease, &cast.lease);
		match event {
			Event::Ask(lease, _) => lease.stop(),
			Event::Stop(lease) if ours(&lease) => self.stop_cast(),
			Event::Painted(lease, cards, stop)
				if ours(&lease) && lease.live() && matches!(cast.phase, Phase::Preparing) =>
			{
				if !self.can_choose() {
					self.stop_cast();
					return;
				}
				let selected = self.pointer_screen().map(|s| s.id);
				let cast = self.cast.as_mut().unwrap();
				cast.phase = Phase::Choose {
					cards: cards.into_iter().map(|images| images.map(buffer)).collect(),
					selected: cast
						.outputs
						.iter()
						.position(|o| Some(o.id) == selected)
						.unwrap_or(0),
					stop: buffer(stop),
					after: Instant::now() + Duration::from_millis(350),
				};
				self.super_tap = None;
				self.redraw = true;
				self.refresh_pointer();
			}
			Event::Frame(lease, tx) if ours(&lease) && lease.live() => {
				if let Phase::Live { next, .. } = &mut cast.phase {
					*next = Some(tx);
				}
			}
			_ => {}
		}
	}

	pub(super) fn stop_cast(&mut self) {
		if self.cast.take().is_some() {
			self.redraw = true;
			self.refresh_pointer();
		}
	}

	pub(super) fn choosing_cast(&self) -> bool {
		matches!(
			self.cast.as_ref().map(|c| &c.phase),
			Some(Phase::Choose { .. })
		)
	}

	fn agree_cast(&mut self, index: usize) {
		let Some(cast) = &mut self.cast else { return };
		let Phase::Choose { stop, after, .. } = &cast.phase else {
			return;
		};
		if Instant::now() < *after {
			return;
		}
		let source = cast.outputs[index];
		if !cast.lease.live()
			|| !self.focused
			|| self.guard.is_some()
			|| !self
				.screens
				.iter()
				.any(|s| s.id == source.id && s.rect == source.rect)
			|| pipewire::start(cast.lease.clone(), source.rect).is_err()
		{
			self.stop_cast();
			return;
		}
		cast.phase = Phase::Live {
			source,
			stop: stop.clone(),
			next: None,
		};
		self.redraw = true;
		self.refresh_pointer();
	}

	pub(super) fn cast_key(&mut self, key: Keysym, ctrl: bool) {
		let Some(cast) = &mut self.cast else { return };
		let Phase::Choose { selected, .. } = &mut cast.phase else {
			return;
		};
		let count = cast.outputs.len();
		let index = *selected;
		match key {
			Keysym::Escape => self.stop_cast(),
			Keysym::Tab | Keysym::Right | Keysym::Down => *selected = (index + 1) % count,
			Keysym::ISO_Left_Tab | Keysym::Left | Keysym::Up => {
				*selected = (index + count - 1) % count
			}
			Keysym::Return | Keysym::KP_Enter if ctrl => self.agree_cast(index),
			_ => return,
		}
		self.redraw = true;
	}

	pub(super) fn cast_stop(&self) -> Option<Rect> {
		match self.cast.as_ref()?.phase {
			Phase::Live { source, .. } => Some(source.stop()),
			_ => None,
		}
	}

	pub(super) fn cast_at(&self, p: Position) -> bool {
		self.cast.as_ref().is_some_and(|c| match c.phase {
			Phase::Preparing => false,
			Phase::Choose { .. } => true,
			Phase::Live { source, .. } => source.stop().contains(p),
		})
	}

	pub(super) fn cast_click(&mut self, p: Position) {
		let Some(cast) = &self.cast else { return };
		if let Phase::Live { source, .. } = cast.phase {
			if source.stop().contains(p) {
				self.stop_cast();
			}
			return;
		}
		for (i, o) in cast.outputs.iter().enumerate() {
			let offset = p - o.card().loc;
			match cast::hit(offset.x, offset.y) {
				Some(Choice::Share) => return self.agree_cast(i),
				Some(Choice::Cancel) => return self.stop_cast(),
				None => {}
			}
		}
	}

	pub(super) fn prepare_cast(&mut self, renderer: &mut GlesRenderer) {
		let Some(Cast {
			lease,
			phase: Phase::Live { source, next, .. },
			..
		}) = &mut self.cast
		else {
			return;
		};
		let Some(tx) = next.take() else { return };
		let source = *source;
		let lease = lease.clone();
		if lease.live()
			&& !self.locked()
			&& self.focused
			&& self
				.screen(source.id)
				.is_some_and(|s| s.rect == source.rect)
			&& let Ok(frame) = self.read_monitor(renderer, source.rect)
			&& lease.live()
			&& tx.try_send(frame.into_raw()).is_ok()
		{
			return;
		}
		self.stop_cast();
	}

	pub(super) fn cast_elements(
		&self,
		renderer: &mut GlesRenderer,
		viewport: Rect,
	) -> Result<Vec<MemoryRenderBufferRenderElement<GlesRenderer>>> {
		let mut elements = Vec::new();
		let Some(cast) = &self.cast else {
			return Ok(elements);
		};
		let mut add = |bounds: Rect, buffer: &MemoryRenderBuffer| -> Result<()> {
			if viewport.overlaps(bounds) {
				elements.push(MemoryRenderBufferRenderElement::from_buffer(
					renderer,
					(bounds.loc - viewport.loc).to_physical(1).to_f64(),
					buffer,
					None,
					None,
					None,
					Kind::Unspecified,
				)?);
			}
			Ok(())
		};
		match &cast.phase {
			Phase::Preparing => {}
			Phase::Choose {
				cards, selected, ..
			} => {
				for (i, output) in cast.outputs.iter().enumerate() {
					add(output.card(), &cards[i][usize::from(i == *selected)])?;
				}
			}
			Phase::Live { source, stop, .. } => add(source.stop(), stop)?,
		}
		Ok(elements)
	}
}

#[cfg(test)]
mod tests;
