use crate::{Desktop, Mode, ui};
use iced::advanced::renderer::{Headless, Style};
use iced::{Color, Font, Renderer, Size, Theme, mouse};
use iced_runtime::user_interface::{Cache, UserInterface};

pub fn save(path: String) -> Result<(), Box<dyn std::error::Error>> {
	let state = Desktop::new(Mode::Preview);
	let mut renderer = futures::executor::block_on(<Renderer as Headless>::new(
		Font::DEFAULT,
		16.into(),
		Some("tiny-skia"),
	))
	.ok_or("Missing software renderer")?;
	let size = Size::new(1440u32, 900u32);
	let mut ui = UserInterface::build(
		ui::view(&state),
		Size::new(1440., 900.),
		Cache::default(),
		&mut renderer,
	);
	ui.draw(
		&mut renderer,
		&Theme::Dark,
		&Style::default(),
		mouse::Cursor::Unavailable,
	);
	let pixels = renderer.screenshot(size, 1., Color::BLACK);
	image::save_buffer_with_format(
		path,
		&pixels,
		size.width,
		size.height,
		image::ColorType::Rgba8,
		image::ImageFormat::Png,
	)?;
	Ok(())
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::Msg;
	use iced::{
		Event, Point,
		advanced::{clipboard, widget::operation::focusable},
		keyboard::{self, Key, key},
	};

	#[test]
	fn launcher_accepts_text_and_distinguishes_inside_and_outside_clicks() {
		let mut state = Desktop::new(Mode::Panel);
		state.mode = Mode::Launcher;
		state.open = true;
		let mut renderer = futures::executor::block_on(<Renderer as Headless>::new(
			Font::DEFAULT,
			16.into(),
			Some("tiny-skia"),
		))
		.unwrap();
		let mut view = UserInterface::build(
			ui::view(&state),
			Size::new(1024., 768.),
			Cache::default(),
			&mut renderer,
		);
		view.operate(&renderer, &mut focusable::focus("query".into()));
		let mut send = |cursor, event| {
			let mut messages = vec![];
			let _ = view.update(
				&[event],
				cursor,
				&mut renderer,
				&mut clipboard::Null,
				&mut messages,
			);
			messages
		};
		let letter = Key::Character("a".into());
		let input = Event::Keyboard(keyboard::Event::KeyPressed {
			key: letter.clone(),
			modified_key: letter,
			physical_key: key::Physical::Code(key::Code::KeyA),
			location: keyboard::Location::Standard,
			modifiers: keyboard::Modifiers::default(),
			text: Some("a".into()),
			repeat: false,
		});
		assert!(
			matches!(send(mouse::Cursor::Unavailable,input).as_slice(),[Msg::Search(s)] if s=="a")
		);
		let press = Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
		assert!(
			send(
				mouse::Cursor::Available(Point::new(500., 350.)),
				press.clone()
			)
			.is_empty()
		);
		assert!(matches!(
			send(mouse::Cursor::Available(Point::new(20., 50.)), press).as_slice(),
			[Msg::Close]
		));
	}
}
