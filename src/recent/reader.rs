//! Dedicated receiver for a verified synthetic example on standard input.
use super::documents::SAMPLES;
use crate::catalog::sample::{ID, READER};
use amelie_desktop::{
	controls::{Control, State},
	theme::{self, *},
};
use iced::{
	Element, Fill, Task, keyboard,
	widget::{column, container, row, space},
	window,
};
use std::{
	error::Error,
	io::{self, Read},
};

#[derive(Debug, Clone)]
enum Message {
	Close,
	Drag,
	Hover(bool),
}

struct Reader {
	sample: &'static str,
	hover: bool,
}

impl Reader {
	fn view(&self) -> Element<'_, Message> {
		let close = Control::new(
			State {
				hover: self.hover.then_some(1.),
				..Default::default()
			},
			Message::Hover(true),
			Message::Hover(true),
			Message::Hover(false),
		)
		.button("Zavrieť", Message::Close, false);
		let label = iced::widget::mouse_area(
			container(Type::Section.text(READER).color(ACCENT))
				.center_y(BUTTON_HEIGHT)
				.width(Fill),
		)
		.on_press(Message::Drag);
		let body = column![
			row![label, container(close).width(124)].align_y(iced::Alignment::Center),
			Type::Title.text(self.sample),
			space().height(Fill),
			Type::Label
				.text("Skúšobný dokument  ·  iba na čítanie")
				.color(SECONDARY)
		]
		.spacing(GROUP)
		.padding(GROUP);
		container(body)
			.width(Fill)
			.height(Fill)
			.style(theme::focus)
			.into()
	}

	fn update(&mut self, message: Message) -> Task<Message> {
		match message {
			Message::Close => iced::exit(),
			Message::Drag => window::latest().and_then(window::drag),
			Message::Hover(on) => {
				self.hover = on;
				Task::none()
			}
		}
	}
}

pub fn run() -> Result<(), Box<dyn Error>> {
	let mut input = String::new();
	if std::fs::metadata("/proc/self/fd/0").is_ok_and(|m| m.is_file() && m.len() <= 4096) {
		io::stdin().take(4096).read_to_string(&mut input)?;
	}
	let (name, sample) = SAMPLES
		.iter()
		.find(|(_, _, s)| *s == input)
		.map_or(("Ukážky", "Vyber ukážku vo Focuse."), |(n, _, s)| {
			(*n, *s)
		});
	let mut settings = window::Settings {
		decorations: false,
		transparent: true,
		size: iced::Size::new(700., 420.),
		..Default::default()
	};
	settings.platform_specific.application_id = ID.into();
	iced::application(
		move || Reader {
			sample,
			hover: false,
		},
		Reader::update,
		Reader::view,
	)
	.title(move |_: &Reader| format!("{name} · {READER}"))
	.window(settings)
	.font(REGULAR_BYTES)
	.font(BOLD_BYTES)
	.theme(|_: &Reader| theme::iced_theme(ACCENT))
	.subscription(|_| {
		keyboard::listen().filter_map(|e| {
			matches!(
				e,
				keyboard::Event::KeyPressed {
					key: keyboard::Key::Named(keyboard::key::Named::Escape),
					..
				}
			)
			.then_some(Message::Close)
		})
	})
	.run()?;
	Ok(())
}
