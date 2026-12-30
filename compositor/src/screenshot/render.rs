use super::{Capture, Desktop, Extent, Position, Rect, Target, picker::handles};
use crate::{Pass, Result, render_scene};
use amelie_desktop::{
	screenshot::{Bitmap, Mode},
	theme,
};
use image::RgbaImage;
use smithay::{
	backend::{
		allocator::Fourcc,
		renderer::{
			Bind, Color32F, ExportMem, Offscreen,
			element::{
				Kind,
				memory::{MemoryRenderBuffer, MemoryRenderBufferRenderElement},
			},
			gles::{GlesFrame, GlesRenderbuffer, GlesRenderer},
		},
	},
	utils::{Rectangle, Transform},
};

impl Desktop {
	#[cfg(feature = "standalone")]
	pub(crate) fn read_monitor(
		&self,
		renderer: &mut GlesRenderer,
		rect: Rect,
	) -> Result<RgbaImage> {
		self.read_pixels(renderer, Target::area(rect))
	}

	pub(super) fn read_pixels(
		&self,
		renderer: &mut GlesRenderer,
		target: Target,
	) -> Result<RgbaImage> {
		let rect = target.rect;
		let (w, h) = (rect.size.w, rect.size.h);
		if self.locked()
			|| !self.focused
			|| rect.is_empty()
			|| rect.intersection(Rect::from_size(self.size)) != Some(rect)
			|| target
				.window
				.is_some_and(|id| self.window_target(id) != Some(rect))
			|| i64::from(w) * i64::from(h) > 64 * 1024 * 1024
		{
			return Err("Neplatný výber snímky.".into());
		}
		// Limit GPU allocations even when the desktop spans several 4K monitors.
		// Normal offscreen rendering already maps the first row to the top of the PNG.
		let mut pixels = RgbaImage::new(w as u32, h as u32);
		for y in (0..h).step_by(4096) {
			for x in (0..w).step_by(4096) {
				let tile = Rect::new(
					rect.loc + Position::from((x, y)),
					((w - x).min(4096), (h - y).min(4096)).into(),
				);
				let size = tile.size.to_buffer(1, Transform::Normal);
				let mut buffer: GlesRenderbuffer =
					renderer.create_buffer(Fourcc::Abgr8888, size)?;
				let mut frame = renderer.bind(&mut buffer)?;
				let _ = render_scene(
					self,
					renderer,
					&mut frame,
					tile,
					Transform::Normal,
					Pass::Capture(target.window),
				)?;
				let mapping = renderer.copy_framebuffer(
					&frame,
					Rectangle::from_size(size),
					Fourcc::Abgr8888,
				)?;
				let bytes = renderer.map_texture(&mapping)?;
				for (row, data) in bytes.chunks_exact(size.w as usize * 4).enumerate() {
					let offset = ((y as usize + row) * w as usize + x as usize) * 4;
					pixels.as_mut()[offset..offset + data.len()].copy_from_slice(data);
				}
			}
		}
		Ok(pixels)
	}
}

#[derive(Clone)]
pub(super) struct Sprite {
	buffer: MemoryRenderBuffer,
	size: Extent,
}
impl From<Bitmap> for Sprite {
	fn from(image: Bitmap) -> Self {
		Self {
			size: image.size.into(),
			buffer: MemoryRenderBuffer::from_slice(
				&image.pixels,
				Fourcc::Abgr8888,
				image.size,
				1,
				Transform::Normal,
				None,
			),
		}
	}
}

type Element = MemoryRenderBufferRenderElement<GlesRenderer>;

impl Capture {
	pub fn elements(
		&self,
		renderer: &mut GlesRenderer,
		viewport: Rect,
		screens: &[crate::Screen],
	) -> Result<Vec<Element>> {
		let mut elements = Vec::new();
		let mut add = |sprite: &Sprite, location: Position| -> Result<()> {
			if viewport.overlaps(Rect::new(location, sprite.size)) {
				elements.push(Element::from_buffer(
					renderer,
					(location - viewport.loc).to_physical(1).to_f64(),
					&sprite.buffer,
					None,
					None,
					None,
					Kind::Unspecified,
				)?);
			}
			Ok(())
		};
		if let Some(p) = &self.picker {
			if let Some((toolbar, bar)) = &self.bar
				&& toolbar.compact == p.toolbar.compact
			{
				add(bar, p.bar().loc)?;
			}
			if p.toolbar.mode == Mode::Region {
				let r = p.region;
				if let Some((size, badge)) = &self.badge
					&& *size == r.size
				{
					let center = r.loc.x + r.size.w / 2;
					let screen = screens
						.iter()
						.find(|s| s.rect.contains((center, 0)))
						.map_or(p.output, |s| s.rect);
					let x = (center - badge.size.w / 2).clamp(
						screen.loc.x,
						screen.loc.x + (screen.size.w - badge.size.w).max(0),
					);
					let bottom = r.loc.y + r.size.h;
					let y = if r.loc.y >= 60 {
						(r.loc.y - 58).min((screen.size.h - 48).max(0))
					} else if bottom + 60 <= screen.size.h {
						bottom + 18
					} else {
						16
					};
					add(badge, (x, y).into())?;
				}
				if let Some(handle) = &self.handle {
					for (pos, _, _) in handles(r) {
						add(handle, pos - Position::from((10, 10)))?
					}
				}
			}
		} else if let Some(n) = &self.notice {
			let origin = n.output.loc
				+ Position::from((
					(n.output.size.w - n.background.size.w - 32).max(0),
					94.min((n.output.size.h - n.background.size.h).max(0)),
				));
			add(&n.background, origin)?;
		}
		Ok(elements)
	}

	pub fn draw_selection(&self, frame: &mut GlesFrame<'_, '_>, viewport: Rect) -> Result<()> {
		let Some(p) = &self.picker else { return Ok(()) };
		let mut fill = |rect: Rect, color: Color32F| -> Result<()> {
			if let Some(mut r) = rect.intersection(viewport) {
				r.loc -= viewport.loc;
				let r = r.to_physical(1);
				frame.draw_solid(r, &[Rectangle::from_size(r.size)], color)?;
			}
			Ok(())
		};
		let s = theme::SCRIM;
		let shade = Color32F::new(s.r, s.g, s.b, 1.) * 0.58;
		let Some(target) = p.target else {
			return fill(viewport, shade);
		};
		let r = target.rect;
		for piece in viewport.subtract_rect(r) {
			fill(piece, shade)?;
		}
		let a = theme::ACCENT;
		let color = Color32F::new(a.r, a.g, a.b, 1.);
		let outer = Rect::new(
			r.loc - Position::from((2, 2)),
			(r.size.w + 4, r.size.h + 4).into(),
		);
		for line in outer.subtract_rect(r) {
			fill(line, color)?;
		}
		Ok(())
	}
}
