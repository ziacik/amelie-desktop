//! Fixed, local error messages can be rendered even without a lock client.
use crate::theme::{self, *};
use iced::{
	Color, Element, Size,
	widget::{column, container},
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Failure {
	Lock,
	Timeout,
	Refused,
	Unconfirmed,
}

pub const SIZE: Size<u32> = Size::new(440, 104);

impl Failure {
	pub fn message(self) -> (&'static str, &'static str) {
		match self {
			Self::Lock => (
				"Zámok sa nepodarilo spustiť",
				"Počítač zostáva zapnutý. Zámok skús znova cez Super+L.",
			),
			Self::Timeout => (
				"Zámok sa nepotvrdil včas",
				"Počítač zostáva zapnutý. Skontroluj monitory a skús Super+L.",
			),
			Self::Refused => (
				"Uspatie nie je dostupné",
				"Po odomknutí skontroluj oprávnenia a aplikácie, ktoré bránia uspatiu.",
			),
			Self::Unconfirmed => (
				"Uspatie sa nepotvrdilo",
				"Pred ďalším pokusom skontroluj napájanie a systémový denník.",
			),
		}
	}

	pub fn view(self) -> Element<'static, ()> {
		let (title, hint) = self.message();
		container(
			column![
				Type::Action.text(title).color(ERROR),
				Type::Hint.text(hint).color(TEXT),
			]
			.spacing(GAP),
		)
		.padding(INSET)
		.width(SIZE.width as f32)
		.height(SIZE.height as f32)
		.style(|_| {
			container::background(SURFACE).border(
				iced::border::rounded(CARD_RADIUS)
					.color(DIVIDER)
					.width(HAIRLINE),
			)
		})
		.into()
	}

	pub fn render(self) -> Result<Vec<u8>, &'static str> {
		theme::load_fonts();
		crate::rasterize(
			self.view(),
			&iced_theme(ACCENT),
			SIZE,
			1,
			Color::TRANSPARENT,
		)
	}
}
