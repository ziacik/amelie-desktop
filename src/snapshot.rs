use crate::{Desktop, Mode, ui};
use iced::{Color, Size, Theme};

pub fn save(path: String) -> Result<(), Box<dyn std::error::Error>> {
	let state = Desktop::new(Mode::Preview);
	render(path, &state)
}

fn render(path: String, state: &Desktop) -> Result<(), Box<dyn std::error::Error>> {
	crate::gallery::load_fonts();
	save_view(
		path,
		ui::snapshot(state),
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
	let pixels = amelie_desktop::rasterize(view, theme, logical, scale, Color::BLACK)?;
	let size = Size::new(logical.width * scale, logical.height * scale);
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
	d.active_title = "Poznámky".into();
	d.planner = Some(crate::Planner::Codex);
	d
}

fn window_results(preview: bool) -> Desktop {
	use amelie_desktop::focus::{Handle, Window};
	let mut d = specimen();
	let _ = d.update(crate::Msg::Windows(
		[7, 9]
			.map(|id| Window {
				handle: Handle(id),
				active: id == 1,
				app_id: "firefox".into(),
				title: "Inbox".into(),
				preview,
			})
			.into(),
	));
	d.search("fire".into());
	d
}

pub fn shell(dir: &std::path::Path, scale: u32) -> Result<(), Box<dyn std::error::Error>> {
	let mut d = specimen();
	let save = |name: &str, d: &Desktop, size| {
		save_view(
			dir.join(format!("{name}-{scale}x.png")),
			ui::snapshot(d),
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
	let _ = d.update(crate::Msg::Resize(Size::new(1024., 720.)));
	let _ = d.pin_input(crate::pins::Input::SelectedMenu);
	save("pins-menu", &d, Size::new(1024, 720))?;
	let _ = d.update(crate::Msg::Run);
	save("pins-full", &d, small)?;
	let mut empty = specimen();
	empty.home.pins.clear();
	empty.home.frequent = (0..14).collect();
	empty.refresh_results();
	save("pins-empty", &empty, small)?;
	let mut drag = specimen();
	let id = drag.results[0];
	for (name, size, x, y) in [
		("pins-drop", Size::new(1024, 720), 457., 300.),
		("pins-reorder", small, 379., 351.),
	] {
		drag.edit = Some(crate::pins::Edit::Dragging {
			app: id,
			at: iced::Point::new(x, y),
		});
		save(name, &drag, size)?;
	}
	empty.edit = Some(crate::pins::Edit::Dragging {
		app: empty.results[2],
		at: iced::Point::new(154., 196.),
	});
	save("pins-first", &empty, small)?;
	d.search("fire".into());
	save("results", &d, small)?;
	// Composited previews are covered by the native Wayland test. These
	// specimens exercise the title-only layout used for private applications.
	let mut windows = window_results(false);
	save("windows", &windows, Size::new(1920, 1080))?;
	save("windows-small", &windows, small)?;
	let _ = windows.update(crate::Msg::Catalog);
	save("attached", &windows, Size::new(1920, 1080))?;
	d.search("Prepni ma do Firefoxu".into());
	d.proposal = crate::Proposal::Share;
	save("share", &d, small)?;
	let mut answer = specimen();
	answer.query = "Ktorá ponuka vyjde lacnejšie na dva roky?".into();
	let _ = answer.show_answer("S ponukou B ušetríš za dva roky 48 €.\n\nPonuka A  ·  24 × 19 € + 60 € = 516 €\nPonuka B  ·  6 × 12 € + 18 × 22 € = 468 €\n\nVýpočet zahŕňa inštaláciu. Router je v oboch cenách.".into());
	save("answer", &answer, Size::new(1920, 1080))?;
	answer.query = "Aká je cena po polroku?".into();
	let _ = answer.ask();
	save("follow-up", &answer, small)?;
	let mut plan = specimen();
	plan.query = "Daj vedľa seba Firefox a editor".into();
	plan.proposal = crate::Proposal::Loading;
	let steps: Vec<String> = [
		"Prichytiť vľavo · monitor 1 (eDP-1) · Firefox · okno 2 · Pošta",
		"Presunúť na monitor 1 (eDP-1) · Editor · okno 4 · Poznámky",
		"Prichytiť vpravo · monitor 1 (eDP-1) · Editor · okno 4 · Poznámky",
	]
	.map(String::from)
	.into();
	let _ = plan.planned(Some(crate::Reply::Plans(vec![steps.clone()])));
	save("plan", &plan, Size::new(1024, 720))?;
	plan.proposal = crate::Proposal::Progress(crate::proposal::progress::Progress {
		steps,
		completed: 1,
		state: crate::proposal::progress::State::Failed("Okno už nie je otvorené. Vyber iné."),
	});
	save("partial", &plan, small)?;
	d.open = false;
	d.suspend_available = true;
	save("suspend", &d, Size::new(1120, 100))?;
	save("suspend-small", &d, Size::new(540, 100))?;
	save_view(
		dir.join(format!("lock-error-{scale}x.png")),
		amelie_desktop::suspend::Failure::Lock.view(),
		&d.theme(),
		amelie_desktop::suspend::SIZE,
		scale,
	)?;
	d.suspend_available = false;
	use amelie_desktop::{authorization as auth, cast, notification};
	let notification = notification::Card {
		app: "Kalendár".into(),
		summary: "Stretnutie pred galériou".into(),
		body: "O 15 minút · Hlavný vchod".into(),
		actions: vec!["Otvoriť".into()],
		calendar: true,
		..Default::default()
	};
	let invitation = notification::Card {
		app: "Videohovory".into(),
		summary: "Pozvánka na poradu s tímom".into(),
		body: "Plán na ďalší mesiac a otvorené úlohy v piatok o 9.00".into(),
		actions: vec!["Prijať pozvanie".into(), "Odmietnuť".into()],
		..Default::default()
	};
	let review = auth::Prompt {
		stage: auth::Stage::Review,
		action: "org.manjaro.pamac.commit",
		message: "",
		identity: "Správca (UID 1001)",
		multiple: true,
		challenge: "",
	};
	for (name, view, (w, h)) in [
		(
			"cast",
			cast::card("org.mozilla.firefox", "Monitor 2  ·  1920 × 1080", true),
			cast::CARD_SIZE,
		),
		("cast-stop", cast::stop(), cast::STOP_SIZE),
		(
			"notification",
			notification.view(0, None, "teraz"),
			notification::SIZE,
		),
		(
			"notification-actions",
			invitation.view(0, Some(notification::Choice::Invoke), "pripomienka"),
			notification::SIZE,
		),
		("authorize", auth::card(&review, None), auth::SIZE),
		(
			"authorize-input",
			auth::card(
				&auth::Prompt {
					stage: auth::Stage::Secret,
					action: "com.shellyorg.shelly.pkexec.cli",
					multiple: false,
					..review
				},
				None,
			),
			auth::SIZE,
		),
	] {
		save_view(
			dir.join(format!("{name}-{scale}x.png")),
			view,
			&d.theme(),
			Size::new(w as u32, h as u32),
			scale,
		)?;
	}
	d.confirm_logout = true;
	d.feedback = Some(crate::feedback::Notice {
		label: "Hlasitosť".into(),
		percent: Some(65),
	});
	save("panel", &d, Size::new(960, 100))
}

#[cfg(test)]
mod hover;
#[cfg(test)]
mod icons;
#[cfg(test)]
mod pins;

#[cfg(test)]
mod tests {
	use super::*;
	use crate::{Msg, pins::Input};
	use iced::advanced::renderer::Headless;
	use iced::{
		Event, Point,
		advanced::{clipboard, widget::operation::focusable},
		keyboard::{self, Key, key},
	};
	use iced::{Font, Renderer, mouse};
	use iced_runtime::user_interface::{Cache, UserInterface};

	#[test]
	fn an_older_redraw_cannot_publish_new_or_obsolete_preview_slots() {
		use amelie_desktop::focus::Request;
		let mut d = window_results(true);
		let (tx, rx) = std::sync::mpsc::sync_channel(4);
		d.connection = Some(tx);
		let wide = d.thumbnails();
		let _ = d.update(Msg::Resize(Size::new(540., 480.)));
		let compact = d.thumbnails();
		let _ = d.update(Msg::PresentCards(wide));
		assert!(rx.try_recv().is_err());
		let _ = d.update(Msg::PresentCards(compact.clone()));
		assert!(rx.try_recv().is_err());
		let _ = d.update(Msg::PresentCards(compact.clone()));
		assert_eq!(rx.try_recv().unwrap(), Request::Thumbnails(compact));
		let _ = d.update(Msg::Step(1));
		let next = d.thumbnails();
		let _ = d.update(Msg::PresentCards(next.clone()));
		assert_eq!(rx.try_recv().unwrap(), Request::Thumbnails(vec![]));
		let _ = d.update(Msg::PresentCards(next.clone()));
		assert_eq!(rx.try_recv().unwrap(), Request::Thumbnails(next));
		let _ = d.update(Msg::Ask);
		let _ = d.update(Msg::PresentCards(Vec::new()));
		let _ = d.update(Msg::PresentCards(Vec::new()));
		assert_eq!(rx.try_recv().unwrap(), Request::Thumbnails(vec![]));
	}

	#[test]
	fn live_cards_align_with_the_preview_slots_and_click_by_handle() {
		use amelie_desktop::focus::Handle;
		let mut d = window_results(true);
		let slots = d.thumbnails();
		assert_eq!(slots.len(), 2);
		assert_eq!(
			(slots[0].x, slots[0].y, slots[0].width, slots[0].height),
			(593, 401, 344, 204)
		);
		assert_eq!(slots[1].x, 983);
		let mut renderer = futures::executor::block_on(<Renderer as Headless>::new(
			Font::DEFAULT,
			16.into(),
			Some("tiny-skia"),
		))
		.unwrap();
		let mut view = UserInterface::build(ui::view(&d), d.size, Cache::default(), &mut renderer);
		let mut click = |x, y| {
			let mut messages = vec![];
			let _ = view.update(
				&[
					Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
					Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
				],
				mouse::Cursor::Available(Point::new(x, y)),
				&mut renderer,
				&mut clipboard::Null,
				&mut messages,
			);
			messages
		};
		assert!(
			click(700., 490.)
				.iter()
				.any(|m| matches!(m, Msg::Activate(Handle(7))))
		);
		assert!(
			click(1100., 490.)
				.iter()
				.any(|m| matches!(m, Msg::Activate(Handle(9))))
		);
		assert!(
			click(1220., 355.)
				.iter()
				.any(|m| matches!(m, Msg::Attach(ids) if ids == &[Handle(7), Handle(9)]))
		);
		assert!(click(745., 770.).iter().any(|m| matches!(m, Msg::Open(_))));
		drop(view);
		let _ = d.update(Msg::Resize(Size::new(540., 480.)));
		assert_eq!(d.thumbnails().len(), 1);
		let _ = d.update(Msg::Step(1));
		assert!(d.scroll_y > 0.);
		let slots = d.thumbnails();
		assert_eq!(slots.last().unwrap().handle, Handle(9));
		assert!(
			slots.last().unwrap().y + slots.last().unwrap().height
				<= slots.last().unwrap().clip_bottom
		);
		let _ = d.update(Msg::Ask);
		assert!(d.thumbnails().is_empty());
	}

	#[test]
	fn pin_actions_follow_apps_without_opening_windows_or_changing_a_review() {
		let mut d = window_results(true);
		let rows = d.thumbnails();
		let original = d.home.pins.clone();
		let _ = d.pin_input(Input::SelectedMenu);
		assert!(d.edit.is_none());
		assert_eq!(d.home.pins, original);
		let _ = d.update(Msg::Step(1));
		let _ = d.update(Msg::Step(1));
		let firefox = d.results[0];
		assert_eq!(d.selected, 2);
		d.local.pending = Some(crate::search::Pending::Open(firefox));
		let _ = d.pin_input(Input::SelectedMenu);
		assert!(d.thumbnails().is_empty());
		let _ = d.update(Msg::Run);
		assert!(!d.home.pins.contains(&firefox));
		assert!(d.open && d.local.pending.is_none());
		assert_eq!(d.selected, 2);
		assert_eq!(d.query, "fire");
		assert_eq!(d.thumbnails(), rows);
		// A delayed click on Odopnúť must not pin the same item again.
		let _ = d.pin_input(Input::Confirm(firefox));
		assert!(!d.home.pins.contains(&firefox));
		let _ = d.update(Msg::Ask);
		let _ = d.pin_input(Input::Menu(firefox, Point::ORIGIN));
		let _ = d.pin_input(Input::Confirm(firefox));
		let _ = d.pin_input(Input::SelectedMenu);
		assert!(matches!(d.proposal, crate::Proposal::Share));
		assert!(!d.home.pins.contains(&firefox));
		let _ = d.update(Msg::Close);
		let _ = d.pin_input(Input::Menu(firefox, Point::ORIGIN));
		let _ = d.pin_input(Input::Confirm(firefox));
		assert_eq!(d.home.pins.last(), Some(&firefox));
		assert_eq!(&d.home.pins[..6], &original[1..]);
		assert!(!d.home.frequent.contains(&firefox));
	}

	#[test]
	fn empty_pins_keep_tile_navigation_in_the_narrow_catalog() {
		let mut d = specimen();
		let _ = d.update(Msg::Resize(Size::new(540., 480.)));
		for i in d.home.pins.clone() {
			let _ = d.pin_input(Input::Menu(i, Point::ORIGIN));
			let _ = d.pin_input(Input::Confirm(i));
		}
		assert!(d.home.pins.is_empty());
		let _ = d.update(Msg::Catalog);
		assert_eq!(d.selected, 0);
		assert_eq!(d.results.len(), d.apps.len());
		let _ = d.update(Msg::Step(1));
		assert_eq!(d.selected, 4);
		let grid = crate::grid::Grid::new(&d, d.size);
		assert!(d.scroll_y > 0. && d.scroll_y < 112.);
		assert_eq!(grid.columns, 4);
		let _ = d.pin_input(Input::SelectedMenu);
		let _ = d.update(Msg::Run);
		assert_eq!(d.home.pins, [4]);
		assert_eq!(d.results[0], 4);
		assert_eq!(d.selected, 0);
		assert_eq!(d.scroll_y, 0.);
		assert_eq!(d.results.len(), d.apps.len());
	}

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
		state.proposal = crate::Proposal::Review(crate::proposal::Choice {
			label: "Aktivovať · Firefox · okno 2 · Doručená pošta".into(),
			target: crate::proposal::Target::Window(2),
		});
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
			let start = send(at(x, y), press.clone());
			if let Some(index) = expected {
				assert!(start.iter().any(
					|m| matches!(m, Msg::Pins(Input::Press(id, _)) if state.results[index] == *id)
				));
			}
			let messages = send(at(x, y), release.clone());
			assert!(
				messages.iter().any(|m| match m {
					Msg::Pins(Input::Release(id, true)) =>
						expected.is_some_and(|i| state.results[i] == *id),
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
