//! A non-focusing desktop reminder. No app-provided images, markup or URLs.
use crate::{
	controls::{self, State},
	theme::{self, *},
};
use iced::{
	Alignment::Center,
	Element, Fill, Padding, border,
	widget::{column, container, row, text::Wrapping},
};

pub const SIZE: (i32, i32) = (416, 200);
const BELL: &str = "M18 9a6 6 0 0 0-12 0v3l-2 5h16l-2-5z M10 20q2 2 4 0";
const CALENDAR: &str = "M5 5h14a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2Z M3 10h18M8 3v4m8-4v4M8 14h2m4 0h2m-8 3h2";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Choice {
	Dismiss,
	Snooze,
	Invoke,
	Next,
}

#[derive(Clone, Default)]
pub struct Card {
	pub app: String,
	pub summary: String,
	pub body: String,
	pub actions: Vec<String>,
	pub calendar: bool,
	pub critical: bool,
}

impl Card {
	pub fn hit(&self, x: i32, y: i32) -> Option<Choice> {
		match (x, y) {
			(368..408, 8..48) => Some(Choice::Dismiss),
			(48..214, 140..188) => Some(Choice::Snooze),
			(220..346, 140..188) if !self.actions.is_empty() => Some(Choice::Invoke),
			(346..400, 140..188) if self.actions.len() == 1 => Some(Choice::Invoke),
			(352..400, 140..188) if self.actions.len() > 1 => Some(Choice::Next),
			_ => None,
		}
	}

	pub fn view(&self, index: usize, hover: Option<Choice>, stamp: &str) -> Element<'static, ()> {
		theme::load_fonts();
		let button = |choice, title: String, width: f32, height: f32| {
			let active = hover == Some(choice);
			let state = State {
				hover: active.then_some(1.),
				..State::default()
			};
			let label = Type::Label
				.text(title)
				.font(if active || choice == Choice::Snooze {
					BOLD
				} else {
					REGULAR
				})
				.wrapping(Wrapping::WordOrGlyph)
				.align_x(Center);
			let content = container(label).center_x(width).center_y(height).clip(true);
			container(controls::flat(content, (), state)).style(move |_| {
				if choice == Choice::Snooze {
					container::background(CARD).border(border::rounded(TILE_RADIUS))
				} else {
					container::Style::default()
				}
			})
		};
		let mark = if self.calendar { CALENDAR } else { BELL };
		let header = row![
			glyph(mark, 24),
			container(Type::Panel.text(self.app.clone()).wrapping(Wrapping::None))
				.width(Fill)
				.center_y(36)
				.clip(true),
			Type::Hint
				.text(stamp.to_owned())
				.color(if self.critical { ERROR } else { SECONDARY }),
			button(Choice::Dismiss, "×".into(), 40., 40.),
		]
		.spacing(GAP)
		.align_y(Center)
		.padding(Padding::ZERO.left(16).right(8));
		let title = two_lines(&self.summary, 352., Type::Section);
		let body = two_lines(&self.body, 352., Type::Hint);
		let description = column![
			Type::Section.text(title).wrapping(Wrapping::WordOrGlyph),
			Type::Hint
				.text(body)
				.color(SECONDARY)
				.wrapping(Wrapping::WordOrGlyph),
		]
		.width(352);
		let mut buttons = row![button(
			Choice::Snooze,
			"Odložiť o 5 minút".into(),
			166.,
			48.
		)]
		.spacing(6);
		if let Some(action) = self.actions.get(index) {
			let more = self.actions.len() > 1;
			let width = if more { 126. } else { 180. };
			let title = two_lines(action, width - 8., Type::Label);
			buttons = buttons.push(button(Choice::Invoke, title, width, 48.));
			if more {
				buttons = buttons.push(button(
					Choice::Next,
					format!("{}/{} ›", index + 1, self.actions.len()),
					48.,
					48.,
				));
			}
		}
		let text = container(description).center_y(92).clip(true);
		let contents = container(column![text, buttons]).padding(Padding::ZERO.left(48).right(16));
		container(column![header, contents])
			.width(SIZE.0 as f32)
			.height(SIZE.1 as f32)
			.padding(Padding::ZERO.top(8))
			.style(|_| {
				container::background(SURFACE)
					.border(border::rounded(CARD_RADIUS).color(DIVIDER).width(HAIRLINE))
			})
			.into()
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn an_empty_card_never_offers_a_default_action() {
		let mut card = Card::default();
		assert_eq!(card.hit(390, 24), Some(Choice::Dismiss));
		assert_eq!(card.hit(60, 148), Some(Choice::Snooze));
		assert_eq!(card.hit(303, 154), None);
		card.actions.push("Otvoriť".into());
		assert_eq!(card.hit(390, 154), Some(Choice::Invoke));
		card.actions.push("Prijať".into());
		assert_eq!(card.hit(230, 154), Some(Choice::Invoke));
		assert_eq!(card.hit(390, 154), Some(Choice::Next));
		assert_eq!(card.hit(348, 154), None);
	}
}
