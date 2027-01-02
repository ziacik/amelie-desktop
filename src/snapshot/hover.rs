use super::*;
use crate::{Msg, catalog::App};
use amelie_desktop::{rasterize, theme};
use image::RgbaImage;

fn render_grid(d: &Desktop, scale: u32) -> RgbaImage {
	let pixels = rasterize(
		ui::snapshot(d),
		&d.theme(),
		Size::new(540, 480),
		scale,
		Color::BLACK,
	)
	.unwrap();
	RgbaImage::from_raw(540 * scale, 480 * scale, pixels).unwrap()
}

#[test]
fn centered_grid_hover_underlines_only_the_text_on_each_line() {
	theme::load_fonts();
	let mut d = specimen();
	d.mode = Mode::Launcher;
	d.motion = theme::Motion::Reduced;
	let names = [
		"Konzola",
		"Správca nastavení",
		"Správca rozšírení pracovného prostredia",
	];
	for (i, name) in names.into_iter().enumerate() {
		d.apps[d.results[i + 1]] = App::sample(name);
	}
	assert!(d.apps[d.results[3]].label().ends_with('…'));
	assert_eq!(d.selected, 0);
	for scale in [1, 2] {
		let before = render_grid(&d, scale);
		for (i, lines) in [(1, 1), (2, 2), (3, 2)] {
			let _ = d.update(Msg::Hover(i));
			assert_eq!(d.selected, 0);
			let over = render_grid(&d, scale);
			// The neighboring Firefox tile keeps its keyboard outline.
			for y in 230 * scale..324 * scale {
				for x in 59 * scale..157 * scale {
					assert_eq!(before[(x, y)], over[(x, y)]);
				}
			}
			// 540×480 shows four 98×94 tiles, separated by 10 px. The
			// first row starts at y=230, with 58 px above the label.
			let left = (59 + 108 * i as u32) * scale;
			let right = left + 98 * scale;
			// Hover changes the background, leaving the artwork in place.
			for y in 240 * scale..280 * scale {
				for x in left + 31 * scale..left + 67 * scale {
					assert_eq!(before[(x, y)], over[(x, y)]);
				}
			}
			// No extra control appears in the upper corner on hover.
			for y in 232 * scale..256 * scale {
				for x in right - 21 * scale..right {
					assert!(before[(x, y)][0].abs_diff(over[(x, y)][0]) <= 26);
				}
			}
			for line in 0..lines {
				let top = (288 + line * 18) * scale;
				// Above the underline only the fill can change. A shifted
				// glyph would cause a much larger contrast change.
				for y in top..top + 14 * scale {
					for x in left..right {
						assert!(before[(x, y)][0].abs_diff(over[(x, y)][0]) <= 26);
					}
				}
				let mut text = (left..right)
					.filter(|&x| (top..top + 18 * scale).any(|y| before[(x, y)][0] > 130));
				let glyphs = (text.next().unwrap(), text.next_back().unwrap());
				let underline = (top + 14 * scale..top + 18 * scale)
					.map(|y| {
						let mut xs = (left..right).filter(|&x| over[(x, y)][0] > 120);
						let count = xs.clone().count() as u32;
						let start = xs.next().unwrap_or(left);
						let end = xs.next_back().unwrap_or(start);
						(count, start, end)
					})
					.max()
					.unwrap();
				assert_eq!(
					underline.0,
					underline.2 - underline.1 + 1,
					"continuous underline"
				);
				assert!(
					glyphs.0.abs_diff(underline.1) <= 3 * scale
						&& glyphs.1.abs_diff(underline.2) <= 3 * scale,
					"tile {i}, line {line}, {scale}×: glyphs {glyphs:?}, underline {underline:?}"
				);
			}
			let _ = d.update(Msg::Leave(i));
			assert_eq!(d.selected, 0);
			assert!(d.hovered.is_none());
		}
		assert!(render_grid(&d, scale) == before);
	}
}
