use crate::{Desktop, Mode, ui};
use iced::advanced::renderer::{Headless, Style};
use iced::{Color, Font, Renderer, Size, Theme, mouse};
use iced_runtime::user_interface::{Cache, UserInterface};

pub fn save(path: String) -> Result<(), Box<dyn std::error::Error>> {
	let state = Desktop::new(Mode::Preview);
	render(path, &state)
}

fn render(path: String, state: &Desktop) -> Result<(), Box<dyn std::error::Error>> {
	crate::gallery::load_fonts();
	save_view(
		path,
		ui::view(state),
		&state.theme(),
		Size::new(1440, 900),
		1,
	)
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

fn specimen() -> Desktop {
	use crate::{
		battery::{Battery, State},
		catalog::{App, Home},
	};
	use chrono::TimeZone;
	let names = [
		"Firefox",
		"Súbory",
		"Poznámky",
		"Terminál",
		"Hudba",
		"Pošta",
		"Kalendár",
		"VS Code",
		"Telegram",
		"Kalkulačka",
		"Fotky",
		"Nastavenia",
		"VLC",
		"Dokumenty",
		"Discord",
		"Tabuľky",
		"GIMP",
		"Mapy",
		"Počasie",
		"Hodiny",
		"Kamera",
		"Správca rozšírení pracovného prostredia",
	];
	let mut apps = names.map(App::sample);
	apps.sort_by(|a, b| a.name.cmp(&b.name));
	let order = names.map(|name| apps.iter().position(|a| a.name == name).unwrap());
	let mut d = Desktop::with_apps(
		Mode::Preview,
		apps.into(),
		Home {
			pins: order[..7].to_vec(),
			frequent: order[7..21].to_vec(),
		},
	);
	d.now = chrono::Local
		.with_ymd_and_hms(2026, 9, 11, 18, 42, 0)
		.unwrap();
	d.palette.accent = amelie_desktop::theme::ACCENT;
	d.layout = Some("SK");
	d.battery = Some(Battery {
		percent: Some(82),
		state: State::Discharging,
	});
	d.volume = Some("65 %".into());
	d.panel_channel = true;
	d.planner = Some(crate::Planner::Codex);
	d
}

pub fn shell(dir: &std::path::Path, scale: u32) -> Result<(), Box<dyn std::error::Error>> {
	let mut d = specimen();
	let save = |name: &str, d: &Desktop, size| {
		save_view(
			dir.join(format!("{name}-{scale}x.png")),
			ui::view(d),
			&d.theme(),
			size,
			scale,
		)
	};
	save("home", &d, Size::new(1920, 1080))?;
	let small = Size::new(540, 480);
	save("small", &d, small)?;
	let _ = d.update(crate::Msg::Catalog);
	save("catalog", &d, Size::new(1024, 720))?;
	d.search("fire".into());
	save("results", &d, small)?;
	d.search("Prepni ma do Firefoxu".into());
	d.proposal = crate::Proposal::Share;
	save("share", &d, small)?;
	d.open = false;
	d.confirm_logout = true;
	d.feedback = Some(crate::feedback::Notice {
		label: "Hlasitosť".into(),
		percent: Some(65),
	});
	save("panel", &d, Size::new(960, 100))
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
	fn home_matches_d2_and_the_query_stays_put_across_views() {
		use crate::grid::Grid;
		let mut d = specimen();
		for (size, width, top, columns) in [
			(Size::new(1920., 1080.), 804., 230., 7),
			(Size::new(540., 480.), 508., 85., 4),
		] {
			d.search(String::new());
			let grid = Grid::new(&d, size);
			assert_eq!((grid.width, grid.top, grid.columns), (width, top, columns));
			assert!(grid.height + top <= size.height - 16.);
			let _ = d.update(Msg::Catalog);
			let catalog = Grid::new(&d, size);
			assert_eq!(catalog.top, top);
			assert_eq!(catalog.fixed, columns == 7);
			d.search("fire".into());
			assert_eq!(Grid::new(&d, size).top, top);
			assert_eq!(d.apps[d.results[0]].name, "Firefox");
			let _ = d.update(Msg::Ask);
			assert!(matches!(d.proposal, crate::Proposal::Share));
			assert_eq!(Grid::new(&d, size).top, top);
			let _ = d.update(Msg::Close);
			assert_eq!(d.query, "fire");
			assert_eq!(d.generation, 0);
		}
	}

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
		let mut state = specimen();
		state.mode = Mode::Launcher;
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
		let release = Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left));
		let at = |x, y| mouse::Cursor::Available(Point::new(x, y));
		assert!(
			!send(at(512., 220.), press.clone())
				.iter()
				.any(|m| matches!(m, Msg::Close))
		);
		for (x, y, expected) in [
			(296., 350., Some(1)),
			(188., 520., Some(7)),
			(820., 440., None),
		] {
			let _ = send(at(x, y), press.clone());
			let messages = send(at(x, y), release.clone());
			assert!(
				messages.iter().any(|m| match m {
					Msg::Select(i) => Some(*i) == expected,
					Msg::Catalog => expected.is_none(),
					_ => false,
				}),
				"{x} {y} {messages:?}"
			);
		}
		assert!(
			send(at(600., 120.), press)
				.iter()
				.any(|m| matches!(m, Msg::Close))
		);
	}
}
