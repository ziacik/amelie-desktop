use crate::{Desktop, Mode, ui};
use iced::advanced::renderer::{Headless, Style};
use iced::{Color, Font, Renderer, Size, Theme, mouse};
use iced_runtime::user_interface::{Cache, UserInterface};

pub fn save(path: String) -> Result<(), Box<dyn std::error::Error>> {
	let state = Desktop::new(Mode::Preview);
	render(path, &state)
}

fn render(path: String, state: &Desktop) -> Result<(), Box<dyn std::error::Error>> {
	save_view(path, ui::view(state), &Theme::Dark, Size::new(1440, 900), 1)
}

pub fn save_view<Message>(
	path: impl AsRef<std::path::Path>,
	view: iced::Element<'_, Message>,
	theme: &Theme,
	logical: Size<u32>,
	scale: u32,
) -> Result<(), Box<dyn std::error::Error>> {
	let mut renderer = futures::executor::block_on(<Renderer as Headless>::new(
		Font::DEFAULT,
		16.into(),
		Some("tiny-skia"),
	))
	.ok_or("Missing software renderer")?;
	let size = Size::new(logical.width * scale, logical.height * scale);
	let mut ui = UserInterface::build(
		view,
		Size::new(logical.width as f32, logical.height as f32),
		Cache::default(),
		&mut renderer,
	);
	ui.draw(
		&mut renderer,
		theme,
		&Style::default(),
		mouse::Cursor::Unavailable,
	);
	let pixels = renderer.screenshot(size, scale as f32, Color::BLACK);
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
	#[ignore = "manual Smithay panel render"]
	fn render_smithay_panel() {
		let mut state = Desktop::new(Mode::Panel);
		state.panel_channel = true;
		state.layout = Some("SK");
		state.battery = crate::battery::read(std::path::Path::new("/sys/class/power_supply"));
		render("target/smithay-panel.png".into(), &state).unwrap();
		state.feedback = Some(crate::feedback::Notice {
			label: "Klávesnica".into(),
			percent: Some(67),
		});
		render("target/smithay-brightness.png".into(), &state).unwrap();
		state.volume = Some("65 %".into());
		for (name, label, percent) in [
			("volume", "Hlasitosť", Some(65)),
			("mic", "Mikrofón vypnutý", None),
		] {
			state.feedback = Some(crate::feedback::Notice {
				label: label.into(),
				percent,
			});
			render(format!("target/smithay-{name}.png"), &state).unwrap();
		}
		state.volume = None;
		state.feedback = None;
		state.confirm_logout = true;
		render("target/smithay-logout.png".into(), &state).unwrap();
	}

	#[test]
	#[ignore = "manual Focus render"]
	fn render_proposal() {
		let mut state = Desktop::new(Mode::Preview);
		state.query = "Aktivuj Firefox".into();
		state.proposal = crate::Proposal::Review("Firefox · okno 2 · Doručená pošta".into(), 2);
		render("target/fixture.png".into(), &state).unwrap();
		state.planner = Some(crate::Planner::Codex);
		state.proposal = crate::Proposal::Share;
		render("target/codex.png".into(), &state).unwrap();
	}

	#[test]
	fn launcher_accepts_text_and_distinguishes_inside_and_outside_clicks() {
		let mut state = Desktop::new(Mode::Panel);
		state.mode = Mode::Launcher;
		state.open = true;
		state.apps = ["Browser", "Editor", "Terminal"]
			.map(crate::catalog::App::sample)
			.into();
		state.results = (0..state.apps.len()).collect();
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
		let wheel = Event::Mouse(mouse::Event::WheelScrolled {
			delta: mouse::ScrollDelta::Lines { x: 0., y: -1. },
		});
		let right = mouse::Cursor::Available(Point::new(629., 539.));
		assert!(matches!(send(right, wheel).as_slice(), [Msg::Step(1)]));
		let press = Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left));
		assert!(
			send(
				mouse::Cursor::Available(Point::new(512., 724.)),
				press.clone()
			)
			.is_empty()
		);
		assert!(send(right, press.clone()).is_empty());
		let release = Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left));
		assert!(matches!(send(right, release).as_slice(), [Msg::Select(1)]));
		assert!(matches!(
			send(mouse::Cursor::Available(Point::new(600., 120.)), press).as_slice(),
			[Msg::Close]
		));
	}
}
