//! A display-only overlay never becomes a Wayland surface or input target.
use crate::{Desktop, OutputId, Result, State, geometry::Rect};
use amelie_desktop::{
	render_overlay,
	screenshot::Bitmap,
	volume::{Cue, SIZE},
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
	utils::Transform,
};
use std::{
	sync::{
		Arc,
		atomic::{AtomicU8, Ordering},
		mpsc,
	},
	time::{Duration, Instant},
};

struct Notice {
	output: OutputId,
	cue: Cue,
	until: Instant,
	buffer: Option<MemoryRenderBuffer>,
}
pub(super) struct Volume {
	wake: mpsc::SyncSender<()>,
	last: Arc<AtomicU8>,
	current: Option<Notice>,
}

impl Volume {
	#[cfg(test)]
	pub(crate) fn presented(&self) -> Option<Cue> {
		self.current
			.as_ref()
			.filter(|n| n.buffer.is_some())
			.map(|n| n.cue)
	}

	pub(super) fn start<B: 'static>(handle: &LoopHandle<'static, State<B>>) -> Result<Self> {
		let (tx, rx) = channel::channel::<(Cue, Bitmap)>();
		handle.insert_source(rx, |message, _, state| {
			if let channel::Event::Msg((cue, bitmap)) = message
				&& let Some(n) = state
					.desktop
					.volume
					.as_mut()
					.and_then(|v| v.current.as_mut())
				&& n.cue == cue
				&& Instant::now() < n.until
			{
				n.buffer = Some(MemoryRenderBuffer::from_slice(
					&bitmap.pixels,
					Fourcc::Abgr8888,
					bitmap.size,
					1,
					Transform::Normal,
					None,
				));
				state.desktop.redraw = true;
			}
		})?;
		let (wake, events) = mpsc::sync_channel(1);
		let last = Arc::new(AtomicU8::new(0));
		let pending = last.clone();
		std::thread::Builder::new()
			.name("volume".into())
			.spawn(move || {
				while events.recv().is_ok() {
					let Some(cue) = Cue::decode(pending.load(Ordering::Acquire)) else {
						continue;
					};
					if let Ok(bitmap) = render_overlay(cue.view(), SIZE)
						&& tx.send((cue, bitmap)).is_err()
					{
						break;
					}
				}
			})?;
		Ok(Self {
			wake,
			last,
			current: None,
		})
	}

	pub(super) fn timeout(&self) -> Option<Duration> {
		Some(
			self.current
				.as_ref()?
				.until
				.saturating_duration_since(Instant::now()),
		)
	}
}

impl Desktop {
	pub(super) fn show_volume(&mut self, cue: Cue) {
		if !self.focused
			|| self.locked()
			|| self.authorizing()
			|| self.choosing_cast()
			|| self.capture.picker.is_some()
		{
			return;
		}
		let Some(output) = self
			.front_to_back()
			.next()
			.and_then(|w| w.output)
			.or_else(|| self.pointer_screen().map(|s| s.id))
		else {
			return;
		};
		let Some(volume) = &mut self.volume else {
			return;
		};
		let until = Instant::now() + Duration::from_millis(1400);
		if let Some(current) = &mut volume.current
			&& current.output == output
			&& current.cue == cue
		{
			current.until = until;
			return;
		}
		volume.current = Some(Notice {
			output,
			cue,
			until,
			buffer: None,
		});
		volume.last.store(cue.byte(), Ordering::Release);
		let _ = volume.wake.try_send(());
	}
	pub(super) fn hide_volume(&mut self) {
		if let Some(v) = &mut self.volume
			&& v.current.take().is_some()
		{
			self.redraw = true;
		}
	}

	pub(super) fn volume_element(
		&self,
		renderer: &mut GlesRenderer,
		viewport: Rect,
	) -> Result<Option<MemoryRenderBufferRenderElement<GlesRenderer>>> {
		let Some(n) = self.volume.as_ref().and_then(|v| v.current.as_ref()) else {
			return Ok(None);
		};
		let Some(buffer) = &n.buffer else {
			return Ok(None);
		};
		if self.locked()
			|| self.authorizing()
			|| self.capture.picker.is_some()
			|| self.choosing_cast()
			|| self.screen(n.output).is_none_or(|s| s.rect != viewport)
		{
			return Ok(None);
		}
		let x = (viewport.size.w - SIZE.0) / 2;
		let bottom = self
			.cast_stop()
			.filter(|s| viewport.overlaps(*s))
			.map_or(viewport.size.h - 32, |stop| {
				stop.loc.y - viewport.loc.y - 12
			});
		let y = bottom - SIZE.1;
		if x < 0 || y < 0 {
			return Ok(None);
		}
		Ok(Some(MemoryRenderBufferRenderElement::from_buffer(
			renderer,
			(x as f64, y as f64),
			buffer,
			None,
			None,
			None,
			Kind::Unspecified,
		)?))
	}
}
