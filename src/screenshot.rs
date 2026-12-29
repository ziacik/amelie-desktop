//! Small Iced surfaces. The compositor owns the actual selection and input.
use crate::{
	controls::{State, flat},
	theme::{self, *},
};
use iced::{
	Alignment::Center,
	Color, Element, Fill, Size,
	widget::{column, container, row, space, svg},
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
	Region,
	Window,
	Screen,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
	Select(Mode),
	Capture,
	Cancel,
}

const ITEMS: [(Action, &str, i32, &str); 5] = [
	(
		Action::Select(Mode::Region),
		"Oblasť",
		138,
		"M8 3H4Q2 3 2 5V9M16 3H20Q22 3 22 5V9M2 15V19Q2 21 4 21H8M16 21H20Q22 21 22 19V15M8 12H16M12 8V16",
	),
	(
		Action::Select(Mode::Window),
		"Okno",
		126,
		"M5 3H19Q22 3 22 6V18Q22 21 19 21H5Q2 21 2 18V6Q2 3 5 3M2 9H22M6 6H7",
	),
	(
		Action::Select(Mode::Screen),
		"Obrazovka",
		174,
		"M4 3H20Q22 3 22 5V15Q22 17 20 17H4Q2 17 2 15V5Q2 3 4 3M12 17V21M7 21H17",
	),
	(
		Action::Capture,
		"Zachytiť",
		160,
		"M3 6H7L9 3H15L17 6H21Q23 6 23 8V19Q23 21 21 21H3Q1 21 1 19V8Q1 6 3 6ZM16 13A4 4 0 1 1 8 13A4 4 0 1 1 16 13",
	),
	(Action::Cancel, "", 54, "M5 5L19 19M5 19L19 5"),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Toolbar {
	pub mode: Mode,
	pub hover: Option<Action>,
	pub compact: bool,
	pub available: bool,
}

impl Toolbar {
	fn items(self) -> impl Iterator<Item = (Action, &'static str, i32, &'static str)> {
		ITEMS
			.map(|(action, label, w, path)| {
				if self.compact {
					(action, "", 48, path)
				} else {
					(action, label, w, path)
				}
			})
			.into_iter()
	}

	pub fn size(self) -> (i32, i32) {
		(
			self.items().map(|(_, _, w, _)| w).sum::<i32>() + 28 + 4 * 6 + 21,
			84,
		)
	}

	pub fn hit(self, mut x: i32, y: i32) -> Option<Action> {
		if !(14..70).contains(&y) {
			return None;
		}
		x -= 14;
		for (action, _, width, _) in self.items() {
			if action == Action::Capture {
				x -= 21;
			}
			if (0..width).contains(&x) {
				return (action != Action::Capture || self.available).then_some(action);
			}
			x -= width + 6;
		}
		None
	}

	pub fn render(self) -> Result<Bitmap, &'static str> {
		let mut buttons = row![].align_y(Center).spacing(6);
		for (action, label, width, path) in self.items() {
			let primary = action == Action::Capture;
			let selected = action == Action::Select(self.mode);
			let hovered = self.hover == Some(action);
			if primary {
				buttons = buttons.push(
					container(
						container(space())
							.width(1)
							.height(34)
							.style(|_| container::background(DIVIDER)),
					)
					.center_x(15),
				);
			}
			let disabled = primary && !self.available;
			let color = if disabled {
				SECONDARY
			} else if primary {
				ON_ACCENT
			} else if selected {
				ACCENT
			} else {
				TEXT
			};
			let source = format!(
				r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24">
				<path d="{path}" stroke="white" stroke-width="1.9" fill="none"
				 stroke-linecap="round" stroke-linejoin="round"/></svg>"#
			);
			let icon = svg(svg::Handle::from_memory(source.into_bytes()))
				.width(24)
				.height(24)
				.style(move |_, _| svg::Style { color: Some(color) });
			let label = if disabled && !self.compact {
				"Vyber okno"
			} else {
				label
			};
			let mut content = row![icon].align_y(Center).spacing(10);
			if !label.is_empty() {
				content = content.push(
					Type::Action
						.label(label, hovered)
						.font(if primary || selected { BOLD } else { REGULAR })
						.color(color),
				);
			}
			let mut button = flat(
				container(content).center(Fill),
				(),
				State {
					focused: selected,
					disabled,
					hover: hovered.then_some(1.),
					..State::default()
				},
			)
			.width(width as u32)
			.height(56);
			if primary {
				button = button.style(move |_, _| iced::widget::button::Style {
					background: Some(if disabled { CARD } else { ACCENT }.into()),
					border: iced::border::rounded(TILE_RADIUS),
					..Default::default()
				});
			}
			buttons = buttons.push(button);
		}
		surface(buttons.into(), self.size())
	}
}

pub struct Bitmap {
	pub size: (i32, i32),
	pub pixels: Vec<u8>,
}

fn surface(content: Element<'_, ()>, size: (i32, i32)) -> Result<Bitmap, &'static str> {
	let view = container(content)
		.center(Fill)
		.style(|t| theme::focus(t).shadow(iced::Shadow::default()));
	let pixels = crate::rasterize(
		view.into(),
		&iced_theme(ACCENT),
		Size::new(size.0 as u32, size.1 as u32),
		1,
		Color::TRANSPARENT,
	)?;
	Ok(Bitmap { size, pixels })
}

pub fn dimensions(width: i32, height: i32) -> Result<Bitmap, &'static str> {
	surface(
		Type::Section.text(format!("{width} × {height} px")).into(),
		(
			if width >= 10000 || height >= 10000 {
				180
			} else if width >= 1000 || height >= 1000 {
				156
			} else {
				136
			},
			40,
		),
	)
}

pub fn confirmation(w: u32, h: u32, thumb: image::RgbaImage) -> Result<Bitmap, &'static str> {
	use iced::widget::image::{Handle, Image};
	let width = thumb.width();
	let preview =
		Image::new(Handle::from_rgba(width, thumb.height(), thumb.into_raw())).border_radius(9);
	surface(
		row![
			preview,
			column![
				Type::Action.text("Snímka je v schránke"),
				Type::Panel
					.text(format!("{w} × {h} px  ·  PNG"))
					.color(SECONDARY)
			]
			.spacing(6)
		]
		.spacing(18)
		.align_y(Center)
		.into(),
		(width as i32 + 252, 124),
	)
}

pub fn failure() -> Result<Bitmap, &'static str> {
	surface(
		Type::Action
			.text("Snímku sa nepodarilo skopírovať.")
			.color(ERROR)
			.into(),
		(358, 72),
	)
}
