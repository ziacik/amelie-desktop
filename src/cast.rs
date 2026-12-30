//! Trusted controls painted above clients and omitted from a shared frame.
use crate::{
	controls::{Control, State},
	screenshot::Bitmap,
	theme::{self, *},
};
use iced::{
	Alignment::Center,
	Color, Element, Fill, Size,
	widget::{column, container, row, space},
};

pub const CARD_SIZE: (i32, i32) = (384, 220);
pub const STOP_SIZE: (i32, i32) = (256, 52);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Choice {
	Share,
	Cancel,
}

pub fn hit(x: i32, y: i32) -> Option<Choice> {
	if !(152..200).contains(&y) {
		return None;
	}
	match x {
		20..186 => Some(Choice::Cancel),
		198..364 => Some(Choice::Share),
		_ => None,
	}
}

fn requester(app: &str) -> &str {
	if app.is_empty()
		|| app.len() > 44
		|| !app
			.bytes()
			.all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
	{
		"Lokálna aplikácia"
	} else {
		app
	}
}

pub fn card<'a>(app: &'a str, display: &'a str, selected: bool) -> Element<'a, ()> {
	let button = |label, primary| {
		container(Control::new(State::default(), (), (), ()).button(label, (), primary)).width(166)
	};
	let header = column![
		Type::Title.text("Zdieľať túto obrazovku?").color(TEXT),
		Type::Panel
			.text(requester(app))
			.color(SECONDARY)
			.wrapping(iced::widget::text::Wrapping::None),
	]
	.spacing(4);
	let description = column![
		Type::Action.text(display).color(ACCENT),
		Type::Hint
			.text("Tab  ·  prepnúť      Ctrl+Enter  ·  zdieľať")
			.color(SECONDARY),
	]
	.spacing(4);
	container(
		column![
			header,
			space().height(Fill),
			description,
			space().height(Fill),
			row![button("Zrušiť", false), button("Zdieľať", true)].spacing(12),
		]
		.height(Fill),
	)
	.padding(20)
	.width(CARD_SIZE.0 as f32)
	.height(CARD_SIZE.1 as f32)
	.style(move |_| {
		container::background(SURFACE).border(
			iced::border::rounded(FOCUS_RADIUS)
				.color(if selected { ACCENT } else { DIVIDER })
				.width(if selected { OUTLINE } else { HAIRLINE }),
		)
	})
	.into()
}

pub fn stop() -> Element<'static, ()> {
	let dot = container(space())
		.width(10)
		.height(10)
		.style(|_| container::background(ERROR).border(iced::border::rounded(5)));
	container(
		row![
			dot,
			Type::Panel.text("Zdieľaš").color(TEXT),
			container(Type::Section.text("Zastaviť").color(ON_ACCENT))
				.center_x(108)
				.center_y(36)
				.style(|_| container::background(ERROR).border(iced::border::rounded(18)))
		]
		.align_y(Center)
		.spacing(14),
	)
	.center_x(STOP_SIZE.0 as f32)
	.center_y(STOP_SIZE.1 as f32)
	.style(theme::panel)
	.into()
}

pub fn render(view: Element<'_, ()>, size: (i32, i32)) -> Result<Bitmap, &'static str> {
	theme::load_fonts();
	let pixels = crate::rasterize(
		view,
		&iced_theme(ACCENT),
		Size::new(size.0 as u32, size.1 as u32),
		1,
		Color::TRANSPARENT,
	)?;
	Ok(Bitmap { size, pixels })
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn only_the_explicit_confirm_button_grants_access() {
		assert_eq!(hit(198, 152), Some(Choice::Share));
		assert_eq!(hit(363, 199), Some(Choice::Share));
		assert_eq!(hit(198, 151), None);
		assert_eq!(hit(190, 160), None);
		assert_eq!(hit(364, 160), None);
		assert_eq!(hit(32, 180), Some(Choice::Cancel));
		assert_eq!(requester("org.mozilla.firefox"), "org.mozilla.firefox");
		assert_eq!(requester("a\nZdieľať"), "Lokálna aplikácia");
	}
}
