use super::{Capture, Extent};
use crate::{Result, State};
use amelie_desktop::screenshot::{self, Bitmap, Toolbar};
use calloop::{LoopHandle, channel};
use image::{
	ImageEncoder, RgbaImage,
	codecs::png::{CompressionType, FilterType, PngEncoder},
};
use std::sync::mpsc;

pub(super) enum Job {
	Controls {
		toolbar: Option<Toolbar>,
		dimensions: Option<Extent>,
	},
	Encode(RgbaImage),
}

pub(super) enum Reply {
	Assets {
		error: Option<Bitmap>,
		handle: Bitmap,
	},
	Controls {
		toolbar: Option<(Toolbar, Bitmap)>,
		dimensions: Option<(Extent, Bitmap)>,
	},
	ControlsFailed,
	Encoded(Option<(Vec<u8>, Bitmap)>),
}

fn controls(
	toolbar: Option<Toolbar>,
	dimensions: Option<Extent>,
) -> std::result::Result<Reply, &'static str> {
	let toolbar = toolbar
		.map(|t| t.render().map(|pixels| (t, pixels)))
		.transpose()?;
	let dimensions = dimensions
		.map(|s| screenshot::dimensions(s.w, s.h).map(|pixels| (s, pixels)))
		.transpose()?;
	Ok(Reply::Controls {
		toolbar,
		dimensions,
	})
}

fn encode(frame: RgbaImage) -> Option<(Vec<u8>, Bitmap)> {
	let (w, h) = frame.dimensions();
	let mut png = Vec::new();
	PngEncoder::new_with_quality(&mut png, CompressionType::Fast, FilterType::Adaptive)
		.write_image(&frame, w, h, image::ExtendedColorType::Rgba8)
		.ok()?;
	let scale = (144. / w as f64).min(92. / h as f64);
	let thumb = image::imageops::resize(
		&frame,
		(w as f64 * scale).round().max(1.) as u32,
		(h as f64 * scale).round().max(1.) as u32,
		image::imageops::FilterType::Nearest,
	);
	Some((png, screenshot::confirmation(w, h, thumb).ok()?))
}

fn handle() -> Bitmap {
	let image = RgbaImage::from_fn(20, 20, |x, y| {
		let r = (x as f32 - 9.5).hypot(y as f32 - 9.5);
		image::Rgba(if r < 7. {
			[245, 255, 255, 255]
		} else if r < 10. {
			[16, 35, 42, 255]
		} else {
			[0; 4]
		})
	});
	Bitmap {
		size: (20, 20),
		pixels: image.into_raw(),
	}
}

impl Capture {
	pub fn start<B: 'static>(&mut self, events: &LoopHandle<'static, State<B>>) -> Result<()> {
		let (jobs, queue) = mpsc::channel();
		let (updates, replies) = channel::channel();
		events.insert_source(replies, |event, _, state| {
			if let channel::Event::Msg(reply) = event {
				state.desktop.capture_reply(reply)
			}
		})?;
		std::thread::Builder::new()
			.name("screenshot".into())
			.spawn(move || {
				amelie_desktop::theme::load_fonts();
				let _ = updates.send(Reply::Assets {
					error: screenshot::failure().ok(),
					handle: handle(),
				});
				while let Ok(job) = queue.recv() {
					let reply = match job {
						Job::Encode(frame) => Reply::Encoded(encode(frame)),
						Job::Controls {
							toolbar,
							dimensions,
						} => controls(toolbar, dimensions).unwrap_or(Reply::ControlsFailed),
					};
					if updates.send(reply).is_err() {
						break;
					}
				}
			})?;
		self.jobs = Some(jobs);
		Ok(())
	}
}
