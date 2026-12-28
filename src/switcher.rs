//! Non-interactive overlay. Smithay owns the selection and composites live surfaces
//! into the spaces above the labels. Iced only sees bounded, local labels.
use crate::{
	controls::{State, flat, hint, key},
	theme::{self, Type, *},
};
use iced::{
	Alignment::Center,
	Color, Element, Fill, Size,
	widget::{column, container, row, space, svg},
};

const MARGIN: i32 = 30;
const GAP_X: i32 = 12;
const HEADER: i32 = 72;
const FOOTER: i32 = 106;
const LABEL: i32 = 56;
const INSET_X: i32 = 12;

pub struct Card {
	pub title: String,
	pub preview: bool,
}

#[derive(Clone, Copy)]
pub struct Layout {
	pub width: i32,
	pub height: i32,
	pub first: usize,
	pub count: usize,
	card: i32,
}

impl Layout {
	pub fn new(width: i32, height: i32, total: usize, selected: usize) -> Self {
		assert!(selected < total);
		let available = (width - 2 * MARGIN - 32).max(1);
		let count = total.min(((available + GAP_X) / 232).clamp(1, 3) as usize);
		let card = ((available + GAP_X) / count as i32 - GAP_X).clamp(1, 300);
		Self {
			width: 2 * MARGIN + (card + GAP_X) * count as i32 - GAP_X,
			height: (height - 32).clamp(HEADER + FOOTER + LABEL, 406),
			first: selected.saturating_sub(count / 2).min(total - count),
			count,
			card,
		}
	}

	/// Relative to the top left of the sheet, in output pixels.
	pub fn preview(self, slot: usize) -> (i32, i32, i32, i32) {
		(
			MARGIN + slot as i32 * (self.card + GAP_X) + INSET_X,
			HEADER + INSET_X,
			self.card - 2 * INSET_X,
			self.height - HEADER - FOOTER - INSET_X - LABEL,
		)
	}

	pub fn rasterize(
		self,
		cards: &[Card],
		selected: usize,
		total: usize,
	) -> Result<Vec<u8>, &'static str> {
		crate::rasterize(
			self.view(cards, selected, total),
			&iced_theme(ACCENT),
			Size::new(self.width as u32, self.height as u32),
			1,
			Color::TRANSPARENT,
		)
	}

	fn view(self, items: &[Card], selected: usize, total: usize) -> Element<'static, ()> {
		let head = row![
			Type::Action.text("Otvorené okná"),
			space().width(Fill),
			Type::Hint
				.text(format!("{} z {total}", selected + 1))
				.color(SECONDARY),
		]
		.align_y(Center)
		.padding([0, MARGIN as u16]);
		let mut cards = row![].spacing(GAP_X as u32).padding([0, MARGIN as u16]);
		for (slot, item) in items.iter().enumerate() {
			let focused = self.first + slot == selected;
			let caption = if focused { Type::Section } else { Type::Panel };
			let title = two_lines(&item.title, (self.card - 60).max(1) as f32, caption);
			let mut text = caption.text(title).width(Fill);
			if !item.preview {
				text = text.align_x(Center);
			}
			let mut label = row![container(text).clip(true).width(Fill).max_height(44)]
				.align_y(Center)
				.spacing(GAP);
			if focused {
				let check = svg(svg::Handle::from_memory(
					br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 20 20"><path d="M3 10l5 5 9-11" stroke="#75efd0" stroke-width="2.5" fill="none"/></svg>"##.as_slice()
				)).width(20).height(20);
				label = label.push(check);
			}
			let contents = container(label).center_y(LABEL as u32).padding([0, 16]);
			let contents = if item.preview {
				container(contents).align_bottom(Fill)
			} else {
				container(contents).center_y(Fill)
			};
			let tile = flat(
				contents,
				(),
				State {
					focused,
					..State::default()
				},
			)
			.width(Fill)
			.height(Fill);
			cards = cards.push(
				container(tile)
					.width(self.card as u32)
					.height(Fill)
					.style(|_| {
						container::background(CARD).border(iced::border::rounded(CARD_RADIUS))
					}),
			);
		}
		let mut hints = row![hint("Esc", "Zrušiť"), space().width(Fill)].align_y(Center);
		if self.width >= 580 {
			hints = hints
				.push(hint("Tab", "Ďalšie okno"))
				.push(space().width(Fill));
		}
		let release = if self.width >= 740 {
			"Prepni uvoľnením klávesu"
		} else {
			"Uvoľni"
		};
		hints = hints
			.push(Type::Hint.text(release).color(SECONDARY))
			.push(space().width(GAP))
			.push(key("Alt"));
		let body = column![
			container(head).center_y(HEADER as u32),
			cards.height(Fill),
			space().height(26),
			container(space())
				.height(HAIRLINE)
				.width(Fill)
				.style(|_| container::background(DIVIDER)),
			container(hints).center_y(79).padding([0, MARGIN as u16]),
		];
		container(body)
			.width(Fill)
			.height(Fill)
			.style(|t| theme::focus(t).shadow(iced::Shadow::default()))
			.into()
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn selected_card_stays_visible_on_small_outputs_and_long_lists() {
		for (width, count) in [(360, 1), (640, 2), (1920, 3)] {
			for selected in 0..8 {
				let layout = Layout::new(width, 320, 8, selected);
				assert_eq!(layout.count, count);
				assert!(layout.width <= width - 32 && layout.height <= 288);
				assert!((layout.first..layout.first + count).contains(&selected));
				assert!(layout.first + count <= 8);
				let (x, y, w, h) = layout.preview(selected - layout.first);
				assert!(x + w < layout.width && y + h < layout.height);
			}
		}
		let title = "Vlak do Žiliny a ďalšie spojenia medzi mestami ".repeat(2);
		load_fonts();
		assert!(two_lines(&title, 180., Type::Section).ends_with('…'));
		let small = Layout::new(360, 320, 8, 7);
		let pixels = small
			.rasterize(
				&[Card {
					title,
					preview: false,
				}],
				7,
				8,
			)
			.unwrap();
		let top = ((HEADER * small.width + small.width / 2) * 4) as usize;
		assert_eq!(&pixels[top..top + 3], &[117, 239, 208]);
	}
}
