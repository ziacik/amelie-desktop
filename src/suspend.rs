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

pub const MOON: &str = "M21 13A9 9 0 1 1 11 3a7 7 0 0 0 10 10Z";
pub const DIAMETER: i32 = 44;
pub const BUTTON: (i32, i32) = (148, DIAMETER);

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Appearance {
	Rest,
	Hover,
	Focus,
	Pressed,
	Waiting,
}

impl Appearance {
	pub const ALL: [Self; 5] = [
		Self::Rest,
		Self::Hover,
		Self::Focus,
		Self::Pressed,
		Self::Waiting,
	];

	pub fn width(self) -> i32 {
		match self {
			Self::Rest => DIAMETER,
			Self::Waiting => BUTTON.0,
			_ => 108,
		}
	}

	pub fn view(self) -> Element<'static, ()> {
		use crate::controls::{State, flat};
		use iced::{
			Alignment::Center,
			Fill,
			widget::{button, row},
		};
		let label = (self != Self::Rest).then(|| {
			let text = if self == Self::Waiting {
				"Uspávam…"
			} else {
				"Uspať"
			};
			Type::Panel
				.text(text)
				.font(if self == Self::Focus { BOLD } else { REGULAR })
		});
		let content = row![]
			.push(label)
			.push(container(glyph(MOON, 21)).center(DIAMETER as f32))
			.align_y(Center);
		let face = flat(container(content).align_right(Fill), (), State::default())
			.width(self.width() as f32)
			.height(DIAMETER as f32)
			.style(move |_, _| {
				let (opacity, edge, thickness) = match self {
					Self::Focus => (218, ACCENT, OUTLINE),
					Self::Pressed => (240, TEXT, OUTLINE),
					Self::Hover => (208, Color::from_rgba8(255, 255, 255, 0.47), HAIRLINE),
					_ => (150, Color::from_rgba8(255, 255, 255, 0.22), HAIRLINE),
				};
				button::Style {
					background: Some(Color::from_rgba8(27, 21, 24, opacity as f32 / 255.).into()),
					border: iced::border::rounded(DIAMETER as f32 / 2.)
						.color(edge)
						.width(thickness),
					text_color: TEXT,
					..Default::default()
				}
			});
		container(face).align_right(Fill).into()
	}
}

#[test]
fn the_lock_action_remains_legible_on_bright_and_dark_wallpapers() {
	use iced::widget::container;
	theme::load_fonts();
	for scale in [1, 2] {
		// The lock face already dims the wallpaper.
		for background in [Color::from_rgb8(157, 154, 156), Color::from_rgb8(8, 11, 16)] {
			for appearance in Appearance::ALL {
				let size = Size::new(BUTTON.0 as u32, BUTTON.1 as u32);
				let image = crate::rasterize(
					container(appearance.view())
						.style(move |_| container::background(background))
						.into(),
					&iced_theme(ACCENT),
					size,
					scale,
					background,
				)
				.unwrap();
				let pixels = image.as_chunks::<4>().0;
				let offset = (size.height / 2 * size.width * scale * scale
					+ (size.width - 5) * scale) as usize;
				let [r, g, b, _] = pixels[offset];
				assert!(Color::from_rgb8(r, g, b).relative_contrast(TEXT) >= 4.5);
				assert!(
					pixels
						.iter()
						.filter(|p| p[0] > 220 && p[1] > 220 && p[2] > 220)
						.count()
						> 15
				);
			}
		}
	}
}
