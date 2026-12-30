//! Manual seat-local capture. Only an explicit confirmation reaches readback.
mod picker;
mod render;
mod worker;

use super::{
	Desktop, WindowId,
	geometry::{Extent, Position, Rect},
};
use amelie_desktop::screenshot::{Mode, Toolbar};
use picker::Picker;
use render::Sprite;
use smithay::{
	backend::renderer::gles::GlesRenderer,
	reexports::rustix::{
		event::{PollFd, PollFlags, Timespec, poll},
		fs::{OFlags, fcntl_getfl, fcntl_setfl},
		io::{Errno, write},
	},
	wayland::selection::data_device::set_data_device_selection,
};
use std::{
	os::fd::OwnedFd,
	sync::{Arc, mpsc},
	time::{Duration, Instant},
};
use worker::{Job, Reply};

#[derive(Clone, Copy, PartialEq, Eq)]
struct Target {
	rect: Rect,
	window: Option<WindowId>,
}

impl Target {
	fn area(rect: Rect) -> Self {
		Self { rect, window: None }
	}
}

struct Notice {
	background: Sprite,
	output: Rect,
	until: Instant,
}

#[derive(Default)]
pub struct Capture {
	pub picker: Option<Picker>,
	pending: Option<Target>,
	// At most one frame is being encoded. Invalidation keeps its slot occupied
	// until the worker replies, without retaining any pixels on the seat.
	encoding: Option<Encoding>,
	jobs: Option<mpsc::Sender<Job>>,
	updating: bool,
	bar: Option<(Toolbar, Sprite)>,
	badge: Option<(Extent, Sprite)>,
	handle: Option<Sprite>,
	error: Option<Sprite>,
	notice: Option<Notice>,
	transfers: Arc<()>,
	pub png: Option<Arc<Vec<u8>>>,
}

enum Encoding {
	Active,
	Cancelled,
}

impl Capture {
	pub fn selected_window(&self) -> Option<WindowId> {
		self.picker.as_ref()?.target?.window
	}

	pub fn timeout(&self) -> Option<Duration> {
		self.notice
			.as_ref()
			.map(|n| n.until.saturating_duration_since(Instant::now()))
	}

	pub fn dismiss_notice(&mut self) -> bool {
		self.notice.take().is_some()
	}

	pub fn superseded(&mut self) {
		if self.encoding.is_some() {
			self.encoding = Some(Encoding::Cancelled);
		}
		self.pending = None;
	}

	fn submit(&self, job: Job) -> bool {
		self.jobs
			.as_ref()
			.is_some_and(|jobs| jobs.send(job).is_ok())
	}

	fn update_controls(&mut self) -> bool {
		let Some(picker) = &self.picker else {
			return true;
		};
		if self.updating {
			return true;
		}
		let bar = picker.toolbar();
		let size = picker.region.size;
		let toolbar = (self.bar.as_ref().is_none_or(|(t, _)| *t != bar)).then_some(bar);
		let dimensions = (bar.mode == Mode::Region
			&& self.badge.as_ref().is_none_or(|(s, _)| *s != size))
		.then_some(size);
		if toolbar.is_some() || dimensions.is_some() {
			self.updating = self.submit(Job::Controls {
				toolbar,
				dimensions,
			});
			return self.updating;
		}
		true
	}

	pub fn send_png(&self, fd: OwnedFd, png: Arc<Vec<u8>>) {
		// Slow or abandoned paste requests must never stall input or start
		// unbounded threads. The seat holds the first reference.
		if Arc::strong_count(&self.transfers) > 4 {
			return;
		}
		let permit = self.transfers.clone();
		let _ = std::thread::Builder::new()
			.name("png-paste".into())
			.spawn(move || {
				let _permit = permit;
				let _ = transfer(fd, &png);
			});
	}
}

fn transfer(fd: OwnedFd, mut bytes: &[u8]) -> smithay::reexports::rustix::io::Result<()> {
	fcntl_setfl(&fd, fcntl_getfl(&fd)? | OFlags::NONBLOCK)?;
	let until = Instant::now() + Duration::from_secs(10);
	while !bytes.is_empty() {
		let Some(left) = until.checked_duration_since(Instant::now()) else {
			break;
		};
		match write(&fd, bytes) {
			Ok(0) => break,
			Ok(n) => bytes = &bytes[n..],
			Err(Errno::INTR) => continue,
			Err(Errno::AGAIN) => {
				let timeout = Timespec::try_from(left).unwrap();
				if poll(&mut [PollFd::new(&fd, PollFlags::OUT)], Some(&timeout))? == 0 {
					break;
				}
			}
			Err(err) => return Err(err),
		}
	}
	Ok(())
}

impl Desktop {
	pub fn window_target(&self, id: WindowId) -> Option<Rect> {
		let w = self.windows.iter().find(|w| w.id == id)?;
		let screen = self.screen(w.output?)?;
		if !self.scene_windows(screen).any(|w| w.id == id) {
			return None;
		}
		let mut rect = w.committed_geometry;
		rect.loc += self.origin(w);
		rect.intersection(screen.rect)
	}

	pub fn start_capture(&mut self, interactive: bool) {
		if self.locked()
			|| self.authorizing()
			|| !self.focused
			|| self.capture.encoding.is_some()
			|| !self.pressed_buttons.is_empty()
			|| self.seat.get_pointer().unwrap().is_grabbed()
		{
			return;
		}
		let Some(output) = self.pointer_screen().map(|s| s.rect) else {
			return;
		};
		self.capture.notice = None;
		self.redraw = true;
		if interactive {
			self.capture.pending = None;
			self.capture.picker = Some(Picker::new(output));
			self.refresh_pointer();
		} else {
			self.capture.pending = Some(Target::area(Rect::from_size(self.size)));
		}
	}

	pub fn cancel_capture(&mut self) {
		self.capture.superseded();
		self.redraw |= self.capture.dismiss_notice();
		if self.capture.picker.take().is_some() {
			self.redraw = true;
			self.refresh_pointer();
		}
	}

	pub fn expire_notice(&mut self) {
		if self.capture.timeout() == Some(Duration::ZERO) {
			self.capture.notice = None;
			self.redraw = true;
		}
	}

	fn show_notice(&mut self, background: Sprite) {
		if let Some(screen) = self.pointer_screen() {
			self.capture.notice = Some(Notice {
				background,
				output: screen.rect,
				until: Instant::now() + Duration::from_secs(3),
			});
			self.redraw = true;
		}
	}

	fn capture_failed(&mut self) {
		if let Some(error) = self.capture.error.clone() {
			self.show_notice(error);
		}
		eprintln!("Snímku sa nepodarilo skopírovať.");
	}

	pub fn prepare_capture(&mut self, renderer: &mut GlesRenderer) {
		if self.locked() || !self.focused {
			return;
		}
		if let Some(id) = self.capture.selected_window() {
			let target = self.window_target(id).map(|rect| Target {
				rect,
				window: Some(id),
			});
			self.capture.picker.as_mut().unwrap().target = target;
		}
		if !self.capture.update_controls() {
			self.cancel_capture();
			self.capture_failed();
			return;
		}
		let Some(target) = self.capture.pending.take() else {
			return;
		};
		if let Ok(frame) = self.read_pixels(renderer, target)
			&& self.capture.submit(Job::Encode(frame))
		{
			self.capture.encoding = Some(Encoding::Active);
		} else {
			self.capture_failed();
		}
	}

	fn capture_reply(&mut self, reply: Reply) {
		let state = &mut self.capture;
		match reply {
			Reply::Assets { error, handle } => {
				state.error = error.map(Sprite::from);
				state.handle = Some(Sprite::from(handle));
			}
			Reply::Controls {
				toolbar,
				dimensions,
			} => {
				state.updating = false;
				if let Some((key, image)) = toolbar {
					state.bar = Some((key, image.into()));
				}
				if let Some((size, image)) = dimensions {
					state.badge = Some((size, image.into()));
				}
				self.redraw |= state.picker.is_some();
			}
			Reply::ControlsFailed => {
				state.updating = false;
				if state.picker.is_some() {
					self.cancel_capture();
					self.capture_failed();
				}
			}
			Reply::Encoded(result) => {
				if !matches!(state.encoding.take(), Some(Encoding::Active))
					|| self.locked()
					|| !self.focused
				{
					return;
				}
				let Some((png, notice)) = result else {
					self.capture_failed();
					return;
				};
				self.clipboard_owner = None;
				let png = Arc::new(png);
				set_data_device_selection(
					&self.clients,
					&self.seat,
					vec!["image/png".into()],
					Arc::downgrade(&png),
				);
				self.capture.png = Some(png);
				self.show_notice(notice.into());
			}
		}
	}
}

#[cfg(test)]
mod tests;
