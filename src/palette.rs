use iced::{Color, color};
use std::{env, fs, path::PathBuf};

const DEFAULT: Color = color!(0xffac98);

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
				.unwrap_or(DEFAULT)
		} else {
			read()
		};
		Self {
			accent,
			target: accent,
		}
	}

	pub fn refresh(&mut self) {
		self.target = read();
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
		self.accent = Color::from_rgb(step(a.r, b.r), step(a.g, b.g), step(a.b, b.b));
	}

	pub fn tint(self, strength: f32) -> Color {
		let channel = |x: f32| 0.045 + strength * (x - 0.35);
		let c = self.accent;
		Color::from_rgb(channel(c.r), channel(c.g), channel(c.b))
	}
}

fn read() -> Color {
	let path = || {
		let mut socket = PathBuf::from(env::var_os("WAYLAND_DISPLAY")?);
		if socket.is_relative() {
			socket = PathBuf::from(env::var_os("XDG_RUNTIME_DIR")?).join(socket);
		}
		let mut name = socket.into_os_string();
		name.push(".amelie-palette");
		fs::read(name).ok()
	};
	path().as_deref().map(sample).unwrap_or(DEFAULT)
}

// Weight chromatic pixels so letterboxing and white highlights don't wash out the hue.
fn sample(rgba: &[u8]) -> Color {
	if rgba.len() != 16 * 16 * 4 {
		return DEFAULT;
	}
	let mut sum = [0.; 3];
	for pixel in rgba.as_chunks::<4>().0 {
		let [r, g, b] = [pixel[0], pixel[1], pixel[2]];
		let chroma = r.max(g).max(b) - r.min(g).min(b);
		let weight = f32::from(chroma) * f32::from(pixel[3]);
		for (total, value) in sum.iter_mut().zip(pixel) {
			*total += f32::from(*value) * weight;
		}
	}
	let [r, g, b] = sum;
	let low = r.min(g).min(b);
	let high = r.max(g).max(b);
	if high == 0. || high - low < high * 0.08 {
		return DEFAULT;
	}
	let channel = |x: f32| 0.54 + 0.44 * (x - low) / (high - low);
	Color::from_rgb(channel(r), channel(g), channel(b))
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn neutral_and_partial_samples_fall_back() {
		assert_eq!(sample(&[]), DEFAULT);
		assert_eq!(sample(&[255; 1024]), DEFAULT);
	}

	#[test]
	fn blue_stays_blue_and_fades_without_overshoot() {
		let target = sample(&[12, 32, 180, 255].repeat(256));
		assert!(target.b > target.g && target.g > target.r);
		let mut p = Palette {
			accent: DEFAULT,
			target,
		};
		p.advance();
		assert!(p.accent.b > DEFAULT.b && p.accent.b < target.b);
		for _ in 0..100 {
			p.advance();
		}
		assert!(!p.changing());
	}
}
