//! One stream per approval. Only request a frame when a viewer is attached.
use super::{Event, Lease, Rect};
use std::{
	ffi::c_void,
	ptr::NonNull,
	sync::{Arc, Once, mpsc},
	time::{Duration, Instant},
};

unsafe extern "C" {
	fn amelie_cast_init();
	fn amelie_cast_new(w: u32, h: u32) -> *mut c_void;
	fn amelie_cast_free(s: *mut c_void);
	fn amelie_cast_poll(s: *mut c_void, node: *mut u32) -> i32;
	fn amelie_cast_frame(s: *mut c_void, pixels: *const u8, size: usize) -> i32;
}

struct Stream(NonNull<c_void>);

impl Drop for Stream {
	fn drop(&mut self) {
		// SAFETY: this is the unique owner on the creating thread.
		unsafe { amelie_cast_free(self.0.as_ptr()) }
	}
}

impl Stream {
	fn run(lease: &Arc<Lease>, rect: Rect) -> Option<()> {
		static INITIALIZE: Once = Once::new();
		// SAFETY: PipeWire process state lives until compositor exit.
		INITIALIZE.call_once(|| unsafe { amelie_cast_init() });
		// SAFETY: constructor validates dimensions. Only this worker runs the loop.
		let stream = Self(NonNull::new(unsafe {
			amelie_cast_new(rect.size.w as u32, rect.size.h as u32)
		})?);
		let deadline = Instant::now() + Duration::from_secs(12);
		let mut published = false;
		let mut last_viewer = None;
		let mut next = Instant::now();
		let (tx, rx) = mpsc::sync_channel::<Vec<u8>>(1);
		let mut waiting = false;
		while lease.live() {
			let mut node = u32::MAX;
			// SAFETY: the loop and the output variable live through this call.
			let state = unsafe { amelie_cast_poll(stream.0.as_ptr(), &mut node) };
			if state < 0 || !lease.live() || (last_viewer.is_none() && Instant::now() >= deadline) {
				return None;
			}
			if !published && node != u32::MAX {
				lease.answer.try_send(Ok((node, rect))).ok()?;
				published = true;
			}
			if state == 0 {
				// Negotiation may briefly pause the stream. Supply no frames
				// during a pause, even if a readback was in flight.
				if waiting && rx.try_recv().is_ok() {
					waiting = false;
				}
				if last_viewer.is_some_and(|t: Instant| t.elapsed() > Duration::from_secs(2)) {
					return None;
				}
				continue;
			}
			last_viewer = Some(Instant::now());
			if state == 2 {
				continue;
			}
			if waiting {
				if let Ok(frame) = rx.try_recv() {
					// SAFETY: the frame is copied during this call, after checking the exact length.
					if !lease.live()
						|| unsafe {
							amelie_cast_frame(stream.0.as_ptr(), frame.as_ptr(), frame.len())
						} < 0
					{
						return None;
					}
					waiting = false;
				}
			} else if Instant::now() >= next {
				lease
					.events
					.send(Event::Frame(lease.clone(), tx.clone()))
					.ok()?;
				waiting = true;
				next = Instant::now() + Duration::from_nanos(1_000_000_000 / 15);
			}
		}
		Some(())
	}
}

pub(super) fn start(lease: Arc<Lease>, rect: Rect) -> std::io::Result<()> {
	std::thread::Builder::new()
		.name("cast-stream".into())
		.spawn(move || {
			if lease.live() && Stream::run(&lease, rect).is_none() {
				let _ = lease.answer.try_send(Err(2));
			}
			lease.stop();
		})?;
	Ok(())
}
