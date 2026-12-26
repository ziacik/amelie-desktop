use crate::Result;
use ab_glyph::{Font, FontArc, ScaleFont, point};
use chrono::{Datelike, Local};
use image::RgbImage;
use std::{env, path::PathBuf};
use tiny_skia::{Color, Paint, PathBuilder, PixmapMut, Transform};

pub fn font() -> Result<FontArc> {
	for path in [
		"/usr/share/fonts/TTF/DejaVuSans.ttf",
		"/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
	] {
		if let Ok(bytes) = std::fs::read(path) {
			return Ok(FontArc::try_from_vec(bytes)?);
		}
	}
	Err("Install ttf-dejavu".into())
}

pub fn wallpaper() -> (Option<RgbImage>, Option<PathBuf>) {
	let dir = env::var_os("XDG_CONFIG_HOME")
		.map(PathBuf::from)
		.unwrap_or_else(|| PathBuf::from(env::var_os("HOME").unwrap_or_default()).join(".config"));
	let state: serde_json::Value = std::fs::read(dir.join("ai-wallpaper/state.json"))
		.ok()
		.and_then(|data| serde_json::from_slice(&data).ok())
		.unwrap_or_default();
	let path = |key: &str| {
		let id = state["activeId"].as_str()?;
		let item = state["history"]
			.as_array()?
			.iter()
			.find(|item| item["id"] == id)?;
		let file = PathBuf::from(item[key].as_str()?);
		(file.is_absolute() && file.is_file()).then_some(file)
	};
	let image = path("file").and_then(|p| image::open(p).ok()).or_else(|| {
		image::load_from_memory(include_bytes!("../../../../../assets/montmartre.png")).ok()
	});
	(image.map(|i| i.into_rgb8()), path("videoFile"))
}

pub fn background(buf: &mut [u8], w: u32, h: u32, photo: Option<&RgbImage>) {
	let Some(photo) = photo else {
		for p in buf.as_chunks_mut::<4>().0 {
			p.copy_from_slice(&[32, 22, 27, 255]);
		}
		return;
	};
	let ratio = (photo.width() as f64 / w as f64).min(photo.height() as f64 / h as f64);
	let offset = |dim: u32, total: u32| (dim as f64 - total as f64 * ratio) * 0.5;
	let left = offset(photo.width(), w);
	let top = offset(photo.height(), h);
	for (y, line) in buf.chunks_exact_mut(w as usize * 4).enumerate() {
		for (x, p) in line.as_chunks_mut::<4>().0.iter_mut().enumerate() {
			let [r, g, b] = photo
				.get_pixel(
					(left + x as f64 * ratio) as u32,
					(top + y as f64 * ratio) as u32,
				)
				.0;
			p.copy_from_slice(&[b, g, r, 255]);
		}
	}
}

fn label(canvas: &mut PixmapMut<'_>, font: &FontArc, text: &str, mid: f32, size: f32, alpha: f32) {
	let f = font.as_scaled(size);
	let width: f32 = text.chars().map(|c| f.h_advance(f.glyph_id(c))).sum();
	let mut x = (canvas.width() as f32 - width) / 2.;
	let y = mid + (f.ascent() + f.descent()) / 2.;
	for c in text.chars() {
		let mut glyph = f.scaled_glyph(c);
		glyph.position = point(x, y);
		x += f.h_advance(glyph.id);
		if let Some(g) = f.outline_glyph(glyph) {
			let bounds = g.px_bounds();
			g.draw(|dx, dy, a| {
				let px = (bounds.min.x as i32 + dx as i32) as u32;
				let py = (bounds.min.y as i32 + dy as i32) as u32;
				if px >= canvas.width() || py >= canvas.height() {
					return;
				}
				let i = ((py * canvas.width() + px) * 4) as usize;
				for v in &mut canvas.data_mut()[i..i + 4] {
					*v = (*v as f32 + (255. - *v as f32) * a * alpha).round() as u8;
				}
			});
		}
	}
}

pub struct Face<'a> {
	pub font: &'a FontArc,
	pub count: usize,
	pub status: &'a str,
	pub hint: &'a str,
}
impl Face<'_> {
	pub fn draw(&self, buf: &mut [u8], w: u32, h: u32, scale: i32) {
		let Some(mut canvas) = PixmapMut::from_bytes(buf, w, h) else {
			return;
		};
		canvas.fill(Color::from_rgba8(21, 14, 18, 106));
		let s = (scale as f32).min(w as f32 / 370.).min(h as f32 / 400.);
		let mid = h as f32 * 0.47;
		let now = Local::now();
		let day = [
			"pondelok", "utorok", "streda", "štvrtok", "piatok", "sobota", "nedeľa",
		][now.weekday().num_days_from_monday() as usize];
		let month = [
			"januára",
			"februára",
			"marca",
			"apríla",
			"mája",
			"júna",
			"júla",
			"augusta",
			"septembra",
			"októbra",
			"novembra",
			"decembra",
		][now.month0() as usize];
		label(
			&mut canvas,
			self.font,
			&now.format("%H:%M").to_string(),
			mid - 74. * s,
			108. * s,
			1.,
		);
		label(
			&mut canvas,
			self.font,
			&format!("{day}, {}. {month}", now.day()),
			mid - 9. * s,
			23. * s,
			0.93,
		);
		let y = mid + 85. * s;
		for (extra, rgba) in [(1., [255, 255, 255, 65]), (0., [27, 21, 24, 226])] {
			let r = (25. + extra) * s;
			let x = w as f32 / 2.;
			let mut path = PathBuilder::new();
			path.push_circle(x - 112. * s, y, r);
			path.push_circle(x + 112. * s, y, r);
			path.push_rect(
				tiny_skia::Rect::from_xywh(x - 112. * s, y - r, 224. * s, 2. * r).unwrap(),
			);
			let mut paint = Paint::default();
			paint.set_color_rgba8(rgba[0], rgba[1], rgba[2], rgba[3]);
			canvas.fill_path(
				&path.finish().unwrap(),
				&paint,
				tiny_skia::FillRule::Winding,
				Transform::identity(),
				None,
			);
		}
		let prompt = if !self.status.is_empty() {
			self.status.to_owned()
		} else if self.count == 0 {
			"Heslo".into()
		} else {
			"•".repeat(self.count.min(20))
		};
		label(&mut canvas, self.font, &prompt, y, 18. * s, 0.96);
		label(
			&mut canvas,
			self.font,
			self.hint,
			y + 48. * s,
			15. * s,
			0.88,
		);
	}
}
