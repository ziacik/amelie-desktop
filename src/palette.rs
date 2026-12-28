use amelie_desktop::theme::{ACCENT, Motion, readable_accent};
use iced::Color;
use std::{env, fs, path::PathBuf};

#[derive(Clone, Copy)]
pub struct Palette {
	pub accent: Color,
	target: Color,
}

impl Palette {
	pub fn new(preview: bool) -> Self {
		let accent = if preview {
			image::load_from_memory(include_bytes!("../assets/montmartre.png"))
				.ok()
				.map(|image| sample(&image.thumbnail_exact(16, 16).to_rgba8()))
				.unwrap_or(ACCENT)
		} else {
			read()
		};
		Self {
			accent,
			target: accent,
		}
	}

	pub fn refresh(&mut self, motion: Motion) {
		self.set_target(read(), motion);
	}

	fn set_target(&mut self, target: Color, motion: Motion) {
		self.target = target;
		if motion == Motion::Reduced || target == ACCENT {
			self.accent = target;
		}
	}

	pub fn changing(self) -> bool {
		self.accent != self.target
	}

	pub fn advance(&mut self) {
		let step = |a: f32, b: f32| {
			if (b - a).abs() < 0.003 {
				b
			} else {
				a + (b - a) * 0.08
			}
		};
		let a = self.accent;
		let b = self.target;
		let next = Color::from_rgb(step(a.r, b.r), step(a.g, b.g), step(a.b, b.b));
		// Two readable endpoints need not have a readable sRGB midpoint.
		self.accent = if readable_accent(next) == next {
			next
		} else {
			b
		};
	}

	pub fn tint(self, strength: f32) -> Color {
		let channel = |x: f32| (0.045 + strength * (x - 0.35)).clamp(0., 1.);
		let c = self.accent;
		Color::from_rgb(channel(c.r), channel(c.g), channel(c.b))
	}
}

pub fn read() -> Color {
	let path = || {
		let mut socket = PathBuf::from(env::var_os("WAYLAND_DISPLAY")?);
		if socket.is_relative() {
			socket = PathBuf::from(env::var_os("XDG_RUNTIME_DIR")?).join(socket);
		}
		let mut name = socket.into_os_string();
		name.push(".amelie-palette");
		fs::read(name).ok()
	};
	path().as_deref().map(sample).unwrap_or(ACCENT)
}

// Weight chromatic pixels so letterboxing and white highlights don't wash out the hue.
fn sample(rgba: &[u8]) -> Color {
	if rgba.len() != 16 * 16 * 4 {
		return ACCENT;
	}
	let mut sum = [0.; 3];
	let mut weights = 0.;
	for pixel in rgba.as_chunks::<4>().0 {
		let [r, g, b] = [pixel[0], pixel[1], pixel[2]];
		let chroma = r.max(g).max(b) - r.min(g).min(b);
		let weight = f32::from(chroma) * f32::from(pixel[3]);
		weights += weight;
		for (total, value) in sum.iter_mut().zip(pixel) {
			*total += f32::from(*value) * weight;
		}
	}
	let [r, g, b] = sum;
	let low = r.min(g).min(b);
	let high = r.max(g).max(b);
	if high == 0. || high - low < high * 0.08 {
		return ACCENT;
	}
	let channel = |x: f32| (x / weights / 255.).min(1.);
	readable_accent(Color::from_rgb(channel(r), channel(g), channel(b)))
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn neutral_and_partial_samples_fall_back() {
		assert_eq!(sample(&[]), ACCENT);
		assert_eq!(sample(&[255; 1024]), ACCENT);
	}

	#[test]
	fn unreadable_or_missing_samples_reset_a_live_accent_immediately() {
		let mut palette = Palette {
			accent: Color::WHITE,
			target: Color::WHITE,
		};
		for pixels in [
			vec![],
			[12, 32, 180, 255].repeat(256),
			[120, 220, 255, 0].repeat(256),
		] {
			palette.set_target(sample(&[120, 220, 255, 255].repeat(256)), Motion::Reduced);
			assert!(palette.accent.b > palette.accent.g);
			assert!(!palette.changing());
			palette.set_target(sample(&pixels), Motion::Full);
			assert_eq!(palette.accent, ACCENT);
			assert!(!palette.changing());
		}
	}

	#[test]
	fn blue_stays_blue_and_fades_without_overshoot() {
		let target = sample(&[120, 220, 255, 255].repeat(256));
		assert!(target.b > target.g && target.g > target.r);
		let mut p = Palette {
			accent: ACCENT,
			target,
		};
		p.advance();
		assert!(p.accent.b > ACCENT.b && p.accent.b < target.b);
		for _ in 0..100 {
			p.advance();
		}
		assert!(!p.changing());
	}
}
