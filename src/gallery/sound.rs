//! An in-memory settings sample. Never reads or changes audio devices.
use super::{Gallery, Message, Ui, hint, page_hint};
use amelie_desktop::{
	controls::{self, Control, State},
	theme::{self, Type},
};
use iced::{
	Alignment::Center,
	Fill, Task, Theme,
	widget::{column, container, operation, row, space},
};

const OUTPUTS: [&str; 3] = ["Vstavané reproduktory", "Slúchadlá", "Monitor"];
const NAME: &str = "profile-name";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Target {
	Card(usize),
	Output(usize),
	Name,
	Alerts,
	Volume,
	Save,
	Cancel,
	Confirm,
}
use Target::*;

pub(super) struct Sound {
	focus: Target,
	name: String,
	output: usize,
	volume: u8,
	alerts: bool,
	saved: bool,
}

impl Default for Sound {
	fn default() -> Self {
		Self {
			focus: Output(0),
			name: "Doma".into(),
			output: 0,
			volume: 65,
			alerts: true,
			saved: false,
		}
	}
}

impl Sound {
	pub fn modal(&self) -> bool {
		matches!(self.focus, Cancel | Confirm)
	}

	fn error(&self) -> Option<&'static str> {
		if self.name.trim().is_empty() {
			Some("⚠  Pred uložením zadaj názov profilu.")
		} else if self.name.trim().chars().count() > 32 {
			Some("⚠  Skráť názov profilu na najviac 32 znakov.")
		} else {
			None
		}
	}

	fn tab(&self, reverse: bool) -> Target {
		let menu = Output(self.output);
		let order: &[Target] = if self.modal() {
			&[Cancel, Confirm]
		} else if self.error().is_none() {
			&[menu, Name, Alerts, Volume, Save]
		} else {
			&[menu, Name, Alerts, Volume]
		};
		let current = order
			.iter()
			.position(|&id| id == self.focus || matches!((id, self.focus), (Output(_), Output(_))))
			.unwrap_or(0);
		let step = if reverse { order.len() - 1 } else { 1 };
		order[(current + step) % order.len()]
	}

	pub fn update(&mut self, message: Message) -> Task<Message> {
		let old = self.focus;
		let tab = matches!(message, Message::Tab(_));
		match message {
			Message::Tab(reverse) => self.focus = self.tab(reverse),
			Message::Focus(id) => self.focus = id,
			Message::Edit(name) => {
				self.name = name;
				self.saved = false;
			}
			Message::Output(index) => {
				self.output = index;
				self.saved = false;
			}
			Message::Volume(level) => {
				self.volume = level;
				self.saved = false;
			}
			Message::Toggle => {
				self.alerts = !self.alerts;
				self.saved = false;
			}
			Message::Save if self.error().is_none() && !self.modal() => self.focus = Cancel,
			Message::Dismiss(saved) if self.modal() => {
				self.saved = saved;
				self.focus = Save;
			}
			_ => {}
		}
		// Native clicks already place the caret at the clicked glyph.
		if old == Name && self.focus != Name {
			return iced_runtime::task::effect(iced_runtime::Action::widget(
				iced::advanced::widget::operation::focusable::unfocus(),
			));
		}
		if self.focus == Name && tab {
			return operation::focus(NAME);
		}
		Task::none()
	}

	pub fn view(&self, gallery: &Gallery) -> Ui {
		let error = self.error();
		let control = |id| {
			let state = State {
				focused: self.focus == id,
				hover: (gallery.hovered == Some(id)).then_some(gallery.hover_fill),
				disabled: id == Save && error.is_some(),
				invalid: id == Name && error.is_some(),
			};
			Control::new(
				state,
				Message::Focus(id),
				Message::Enter(id),
				Message::Leave(id),
			)
		};
		if self.modal() {
			let details = column![
				Type::Action.text(self.name.trim().to_owned()),
				Type::Panel.text(OUTPUTS[self.output]),
				Type::Panel.text(format!("Hlasitosť {} %", self.volume)),
				Type::Panel.text(if self.alerts {
					"Zvuky oznámení zapnuté"
				} else {
					"Zvuky oznámení vypnuté"
				}),
				Type::Hint
					.text("Zmena platí iba v galérii.")
					.color(theme::SECONDARY),
			]
			.spacing(theme::GAP);
			return controls::dialog(
				"Uložiť profil?",
				details.into(),
				(control(Cancel), Message::Dismiss(false)),
				(control(Confirm), "Uložiť", Message::Dismiss(true)),
			);
		}
		let menu = controls::menu(
			OUTPUTS
				.iter()
				.enumerate()
				.map(|(i, &s)| (s, control(Output(i))))
				.collect(),
			self.output,
			Message::Output,
		);
		let left = column![Type::Section.text("Výstupné zariadenie"), menu]
			.width(Fill)
			.spacing(theme::GAP);
		let right = column![
			Type::Section
				.label("Názov profilu", gallery.hovered == Some(Name))
				.color(theme::TEXT),
			control(Name).input(NAME, "Zadaj názov", &self.name, Message::Edit),
			control(Alerts).switch("Zvuky oznámení", self.alerts, Message::Toggle),
			control(Volume).slider("Hlasitosť", self.volume, Message::Volume),
		]
		.width(Fill)
		.spacing(theme::GAP);
		let status = if let Some(reason) = error {
			Type::Hint.text(reason).color(theme::ERROR)
		} else if self.saved {
			Type::Section
				.text("Profil uložený v galérii.")
				.color(gallery.accent)
		} else {
			Type::Hint
				.text("Ukážka nemení zvuk systému.")
				.color(theme::SECONDARY)
		};
		let actions = row![
			status,
			space().width(Fill),
			container(control(Save).button("Uložiť profil", Message::Save, true)).width(192)
		]
		.align_y(Center);
		let keys = row![
			hint("Tab", "Ďalší prvok"),
			space().width(Fill),
			hint("↑  ↓", "Výber"),
			space().width(Fill),
			page_hint("Okná")
		]
		.align_y(Center);
		let form = column![
			Type::Query.text("Zvuk"),
			row![left, right].spacing(theme::GROUP),
			actions,
			container(space())
				.height(theme::HAIRLINE)
				.width(Fill)
				.style(|_| container::background(theme::DIVIDER)),
			keys
		]
		.padding(theme::TEXT_INSET)
		.spacing(theme::GROUP);
		container(form)
			.width(theme::FOCUS_WIDTH)
			.style(|t: &Theme| theme::focus(t).shadow(iced::Shadow::default()))
			.into()
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use futures::{StreamExt, executor::block_on};
	use iced::{
		Event, Font, Point, Renderer, Size,
		advanced::{clipboard, renderer::Headless},
		keyboard::{
			self, Key,
			key::{self, Named},
		},
		mouse,
	};
	use iced_runtime::{Action, UserInterface, task, user_interface::Cache};

	struct Trial {
		gallery: Gallery,
		renderer: Renderer,
		cache: Cache,
		cursor: mouse::Cursor,
	}

	impl Trial {
		fn new() -> Self {
			super::super::load_fonts();
			let mut gallery = Gallery::fixed();
			let _ = gallery.update(Message::Page);
			Self {
				gallery,
				renderer: block_on(<Renderer as Headless>::new(
					Font::DEFAULT,
					16.into(),
					Some("tiny-skia"),
				))
				.unwrap(),
				cache: Cache::default(),
				cursor: mouse::Cursor::Unavailable,
			}
		}

		fn sound(&self) -> &Sound {
			self.gallery.sound.as_ref().unwrap()
		}

		fn send(&mut self, event: Event) {
			let mut ui = UserInterface::build(
				self.gallery.scene(theme::focus),
				Size::new(1120., 700.),
				std::mem::take(&mut self.cache),
				&mut self.renderer,
			);
			let mut messages = vec![];
			let (_, status) = ui.update(
				std::slice::from_ref(&event),
				self.cursor,
				&mut self.renderer,
				&mut clipboard::Null,
				&mut messages,
			);
			if status[0] == iced::event::Status::Ignored
				&& let Event::Keyboard(key) = event
				&& let Some(message) = Gallery::shortcut(key)
			{
				messages.push(message);
			}
			for message in messages {
				if let Some(mut actions) = task::into_stream(self.gallery.update(message)) {
					while let Some(action) = block_on(actions.next()) {
						let Action::Widget(mut operation) = action else {
							panic!("unexpected desktop action")
						};
						ui.operate(&self.renderer, operation.as_mut());
					}
				}
			}
			self.cache = ui.into_cache();
		}

		fn key(&mut self, key: Key, reverse: bool) {
			let text = match &key {
				Key::Character(s) => Some(s.clone()),
				_ => None,
			};
			self.send(Event::Keyboard(keyboard::Event::KeyPressed {
				key: key.clone(),
				modified_key: key,
				physical_key: key::Physical::Code(key::Code::KeyM),
				location: keyboard::Location::Standard,
				modifiers: if reverse {
					keyboard::Modifiers::SHIFT
				} else {
					keyboard::Modifiers::empty()
				},
				text,
				repeat: false,
			}));
		}

		fn press(&mut self, key: Named) {
			self.key(Key::Named(key), false);
		}

		fn click(&mut self, x: f32, y: f32) {
			self.cursor = mouse::Cursor::Available(Point::new(x, y));
			self.send(Event::Mouse(mouse::Event::ButtonPressed(
				mouse::Button::Left,
			)));
			self.send(Event::Mouse(mouse::Event::ButtonReleased(
				mouse::Button::Left,
			)));
		}
	}

	#[test]
	fn keyboard_browses_edits_and_returns_from_both_dialog_actions() {
		use Named::*;
		let mut t = Trial::new();
		t.cursor = mouse::Cursor::Available(Point::new(740., 375.));
		t.send(Event::Mouse(mouse::Event::CursorMoved {
			position: Point::new(740., 375.),
		}));
		t.press(ArrowDown);
		assert_eq!(t.sound().focus, Output(1));
		assert_eq!(t.sound().output, 0);
		assert_eq!(t.sound().volume, 65);
		assert_eq!(t.gallery.hovered, Some(Volume));
		t.press(Enter);
		assert_eq!(t.sound().output, 1);
		t.press(Tab);
		t.key(Key::Character("m".into()), false);
		assert_eq!(t.sound().name, "Domam");
		assert!(t.gallery.motion == theme::Motion::Reduced);
		t.press(Tab);
		t.press(Space);
		assert!(!t.sound().alerts);
		t.press(Tab);
		t.press(End);
		t.press(ArrowRight);
		assert_eq!(t.sound().volume, 100);
		t.press(Home);
		t.press(ArrowDown);
		assert_eq!(t.sound().volume, 0);
		t.press(ArrowUp);
		assert_eq!(t.sound().volume, 1);
		t.press(Tab);
		t.press(Enter);
		assert_eq!(t.sound().focus, Target::Cancel);
		t.key(Key::Named(Tab), true);
		assert_eq!(t.sound().focus, Confirm);
		t.press(Tab);
		assert_eq!(t.sound().focus, Target::Cancel);
		t.press(F2);
		t.press(Escape);
		assert_eq!(t.sound().focus, Target::Save);
		assert!(!t.sound().saved);
		t.press(Space);
		t.press(Tab);
		t.press(Enter);
		assert_eq!(t.sound().focus, Target::Save);
		assert!(t.sound().saved);
	}

	#[test]
	fn pointer_and_keyboard_share_actions_and_skip_disabled_save() {
		use Named::*;
		let mut t = Trial::new();
		t.click(300., 360.);
		assert_eq!(t.sound().output, 2);
		t.click(790., 318.);
		assert!(!t.sound().alerts);
		t.click(690., 375.);
		assert!(t.sound().volume < 25);
		t.click(810., 260.);
		for _ in 0..4 {
			t.press(Backspace);
		}
		assert!(t.sound().error().is_some());
		t.click(800., 445.);
		assert_eq!(t.sound().focus, Name);
		t.key(Key::Named(Tab), true);
		assert_eq!(t.sound().focus, Output(2));
		t.key(Key::Named(Tab), true);
		assert_eq!(t.sound().focus, Volume);
		t.press(Tab);
		assert_eq!(t.sound().focus, Output(2));
		t.press(Tab);
		t.key(Key::Character("p".into()), false);
		assert_eq!(t.sound().name, "p");
		assert!(!t.gallery.live);
		t.click(800., 445.);
		assert_eq!(t.sound().focus, Target::Cancel);
		t.click(300., 360.);
		assert_eq!(t.sound().focus, Target::Cancel);
	}

	#[test]
	fn form_and_dialog_keep_legible_values_and_distinct_states_at_both_scales() {
		super::super::load_fonts();
		let dir = tempfile::tempdir().unwrap();
		let path = dir.path().join("controls.png");
		let gallery = Gallery {
			hovered: Some(Alerts),
			hover_fill: 1.,
			..Gallery::fixed()
		};
		for scale in [1, 2] {
			let check = |sound: &Sound, regions: &[(u32, u32, u32, u32, iced::Color)]| {
				crate::snapshot::save_view(
					&path,
					sound.view(&gallery),
					&gallery.theme(),
					Size::new(804, 480),
					scale,
				)
				.unwrap();
				let pixels = image::open(&path).unwrap().to_rgba8();
				for &(x, y, w, h, color) in regions {
					let matches = (x * scale..(x + w) * scale).any(|i| {
						(y * scale..(y + h) * scale)
							.any(|j| pixels.get_pixel(i, j).0 == color.into_rgba8())
					});
					assert!(matches, "missing {color:?} at ({x}, {y}) at {scale}x");
				}
			};
			let mut sound = Sound::default();
			check(
				&sound,
				&[
					(32, 138, 2, 10, theme::ACCENT),    // menu focus
					(420, 190, 5, 8, theme::SELECTION), // independent switch hover
					(708, 240, 50, 30, theme::TEXT),    // slider percentage
				],
			);
			sound.name.clear();
			check(
				&sound,
				&[
					(414, 138, 2, 10, theme::ERROR),
					(32, 306, 300, 42, theme::ERROR),
					(590, 310, 180, 38, theme::SECONDARY),
				],
			);
			sound.name = "Doma".into();
			sound.focus = Target::Cancel;
			check(
				&sound,
				&[
					(32, 82, 70, 24, theme::TEXT),   // profile name
					(32, 140, 130, 24, theme::TEXT), // volume
				],
			);
		}
	}
}
