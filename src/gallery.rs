//! An isolated specimen. No app discovery, desktop actions or provider.
mod sound;
use crate::{palette, snapshot};
use amelie_desktop::theme::{self, Fade, Motion, Type};
use iced::{
	Alignment::Center,
	Color, ContentFit, Element, Fill, Size, Subscription, Theme,
	keyboard::{self, Key, key::Named},
	mouse,
	time::{self, Duration, Instant},
	widget::{column, container, image, mouse_area, row, space, stack, svg},
};
use sound::{Sound, Target};
use std::{error::Error, path::PathBuf, sync::LazyLock};

const SIZE: Size<u32> = Size::new(1120, 700);
const TITLES: [&str; 2] = [
	"Žiadosť o predĺženie platnosti\nelektronického podpisu",
	"Štvrťročné vyúčtovanie služieb\na údržby spoločných priestorov",
];
type Ui = Element<'static, Message>;

struct Gallery {
	selected: usize,
	sound: Option<Sound>,
	hovered: Option<Target>,
	hover_start: Option<Instant>,
	hover_fill: f32,
	motion: Motion,
	live: bool,
	accent: Color,
}

#[derive(Clone, Debug)]
enum Message {
	Next,
	Select(usize),
	Page,
	Tab(bool),
	Enter(Target),
	Leave(Target),
	Focus(Target),
	Edit(String),
	Volume(u8),
	Output(usize),
	Toggle,
	Save,
	Dismiss(bool),
	Tick(Instant),
	Motion,
	Palette,
	Refresh,
	Exit,
}

impl Gallery {
	fn fixed() -> Self {
		Self {
			selected: 0,
			sound: None,
			hovered: None,
			hover_start: None,
			hover_fill: 0.,
			motion: Motion::Reduced,
			live: false,
			accent: theme::ACCENT,
		}
	}

	fn theme(&self) -> Theme {
		theme::iced_theme(self.accent)
	}

	fn shortcut(event: keyboard::Event) -> Option<Message> {
		let keyboard::Event::KeyPressed {
			key,
			modifiers,
			repeat: false,
			..
		} = event
		else {
			return None;
		};
		match key.as_ref() {
			Key::Named(Named::Escape) => Some(Message::Exit),
			Key::Named(Named::F2) => Some(Message::Page),
			Key::Named(Named::Tab) => Some(Message::Tab(modifiers.shift())),
			Key::Named(Named::ArrowLeft | Named::ArrowRight) => Some(Message::Next),
			Key::Character("m") => Some(Message::Motion),
			Key::Character("p") => Some(Message::Palette),
			_ => None,
		}
	}

	fn subscription(&self) -> Subscription<Message> {
		let mut subscriptions = vec![keyboard::listen().filter_map(Self::shortcut)];
		if self.live {
			subscriptions.push(time::every(Duration::from_secs(1)).map(|_| Message::Refresh));
		}
		if self.hover_start.is_some() {
			subscriptions.push(iced::window::frames().map(Message::Tick));
		}
		Subscription::batch(subscriptions)
	}

	fn update(&mut self, message: Message) -> iced::Task<Message> {
		match message {
			Message::Page => {
				if !self.sound.as_ref().is_some_and(Sound::modal) {
					self.sound = if self.sound.is_none() {
						Some(Sound::default())
					} else {
						None
					};
					self.hovered = None;
				}
			}
			Message::Next | Message::Tab(_) if self.sound.is_none() => {
				self.selected = 1 - self.selected
			}
			Message::Select(i) => self.selected = i,
			Message::Leave(id) => {
				if self.hovered == Some(id) {
					self.hovered = None;
					self.hover_start = None;
				}
			}
			Message::Enter(id) => {
				self.hovered = Some(id);
				self.hover_start = (self.motion == Motion::Full).then(Instant::now);
				self.hover_fill = Fade::Hover.progress(self.motion, Duration::ZERO);
			}
			Message::Tick(now) => {
				if let Some(start) = self.hover_start {
					self.hover_fill =
						Fade::Hover.progress(self.motion, now.saturating_duration_since(start));
					if self.hover_fill >= 1. {
						self.hover_start = None;
					}
				}
			}
			Message::Motion => {
				self.motion = match self.motion {
					Motion::Reduced => Motion::Full,
					Motion::Full => Motion::Reduced,
				};
				self.hover_start = None;
				self.hover_fill = 1.;
			}
			Message::Palette => {
				self.live = !self.live;
				self.accent = if self.live {
					palette::read()
				} else {
					theme::ACCENT
				};
			}
			Message::Refresh if self.live => self.accent = palette::read(),
			Message::Refresh => {}
			Message::Exit if self.sound.as_ref().is_some_and(Sound::modal) => {
				return self.update(Message::Dismiss(false));
			}
			Message::Exit => return iced::exit(),
			other => {
				if let Some(sound) = &mut self.sound {
					let was_modal = sound.modal();
					let task = sound.update(other);
					if sound.modal() != was_modal {
						self.hovered = None;
						self.hover_start = None;
					}
					return task;
				}
			}
		}
		iced::Task::none()
	}

	fn card(&self, index: usize) -> Ui {
		let selected = self.selected == index;
		let hover = self.hovered == Some(Target::Card(index));
		let amount = if selected {
			1.
		} else if hover {
			self.hover_fill
		} else {
			0.
		};
		let label = Type::Action
			.label(TITLES[index], hover)
			.font(if selected {
				theme::BOLD
			} else {
				theme::REGULAR
			})
			.color(theme::TEXT);
		// Iced draws borders inward. Reserve half the outline on each side so
		// the two text origins stay fixed when the selection changes.
		let edge = theme::OUTLINE / 2.;
		let inset = if selected { 0. } else { edge };
		let card = container(label)
			.padding([0., theme::INSET + edge - inset])
			.width(Fill)
			.center_y(80. + theme::OUTLINE - 2. * inset)
			.style(move |t: &Theme| {
				let fill = theme::hover_fill(amount);
				let mut border = iced::border::rounded(theme::CARD_RADIUS);
				if selected {
					border = border.color(t.palette().primary).width(theme::OUTLINE);
				}
				container::background(fill).border(border)
			});
		mouse_area(container(card).padding(inset).width(Fill))
			.on_press(Message::Select(index))
			.on_enter(Message::Enter(Target::Card(index)))
			.on_exit(Message::Leave(Target::Card(index)))
			.interaction(mouse::Interaction::Pointer)
			.into()
	}

	fn choices(&self) -> Ui {
		column![
			container(Type::Title.text("Vyber okno")).padding([0., theme::UNIT]),
			row![self.card(0), self.card(1)]
				.spacing(theme::INSET - theme::OUTLINE)
				.padding([0., theme::OUTLINE / 2.])
		]
		.spacing(theme::INSET)
		.padding(
			iced::Padding::default()
				.left(theme::GROUP)
				.right(theme::GROUP)
				.bottom(theme::OUTLINE),
		)
		.into()
	}

	fn view(&self) -> Element<'_, Message> {
		// tiny-skia 0.14 paints shadows outside the damaged rectangle on
		// partial redraws. Keep the rim in the window, show elevation in full frames.
		self.scene(|t| theme::focus(t).shadow(iced::Shadow::default()))
	}

	fn scene(&self, style: fn(&Theme) -> container::Style) -> Ui {
		static WALL: LazyLock<image::Handle> = LazyLock::new(|| {
			image::Handle::from_bytes(&include_bytes!("../assets/montmartre.png")[..])
		});
		let wallpaper = image(WALL.clone())
			.content_fit(ContentFit::Cover)
			.width(Fill)
			.height(Fill);
		let scrim = container(space())
			.width(Fill)
			.height(Fill)
			.style(|_| container::background(theme::SCRIM));
		if let Some(sound) = &self.sound {
			return stack![
				wallpaper,
				scrim,
				iced::widget::responsive(|size| if size.height >= 620. {
					panel("Nastavenia")
				} else {
					space().into()
				}),
				container(sound.view(self)).center(Fill)
			]
			.into();
		}
		let palette = match (self.live, self.accent == theme::ACCENT) {
			(false, _) => "Pevná farba",
			(true, true) => "Náhradná farba",
			(true, false) => "Farba tapety",
		};
		let motion = if self.motion == Motion::Reduced {
			"Bez pohybu"
		} else {
			"Pohyb zapnutý"
		};
		let query = row![
			svg(svg::Handle::from_memory(
				include_bytes!("../assets/search.svg").as_slice()
			))
			.width(24)
			.height(24)
			.style(|t: &Theme, _| svg::Style {
				color: Some(t.palette().primary)
			}),
			Type::Query.text("Poznámky"),
			space().width(Fill),
			key("Esc")
		]
		.align_y(Center)
		.spacing(theme::INSET)
		.height(theme::SEARCH_HEIGHT)
		.padding([0., theme::TEXT_INSET]);
		let divider = || {
			container(space())
				.width(Fill)
				.height(theme::HAIRLINE)
				.style(|_| container::background(theme::DIVIDER))
		};
		let shortcuts = row![
			hint("←  →", "Výber"),
			space().width(Fill),
			page_hint("Ovládanie"),
			space().width(Fill),
			hint("P", palette),
			space().width(Fill),
			hint("M", motion)
		]
		.align_y(Center)
		.height(theme::SHORTCUT_HEIGHT)
		.padding([0., theme::TEXT_INSET]);
		let focus = container(column![
			query,
			divider(),
			space().height(theme::GROUP),
			self.choices(),
			space().height(theme::GROUP),
			divider(),
			shortcuts
		])
		.width(theme::FOCUS_WIDTH)
		.style(style);
		stack![
			wallpaper,
			scrim,
			panel("Poznámky"),
			container(focus).center(Fill)
		]
		.into()
	}
}

fn key(label: &'static str) -> Ui {
	container(Type::Key.text(label).font(theme::BOLD))
		.padding([0, 12])
		.center_y(theme::KEY_HEIGHT)
		.style(|_| {
			container::background(theme::KEY).border(iced::border::rounded(theme::KEY_RADIUS))
		})
		.into()
}

fn page_hint(label: &'static str) -> Ui {
	mouse_area(hint("F2", label))
		.on_press(Message::Page)
		.interaction(mouse::Interaction::Pointer)
		.into()
}

fn hint(shortcut: &'static str, label: &'static str) -> Ui {
	row![
		key(shortcut),
		Type::Hint.text(label).color(theme::SECONDARY)
	]
	.spacing(theme::GAP)
	.align_y(Center)
	.into()
}

fn panel(title: &'static str) -> Ui {
	let mark = svg(svg::Handle::from_memory(
		include_bytes!("../assets/mark.svg").as_slice(),
	))
	.width(26)
	.height(26);
	let contents = row![
		mark,
		Type::Action.text("Amélie"),
		space().width(theme::GROUP),
		Type::Panel.text("Okná"),
		space().width(Fill),
		Type::Section.text(title),
		space().width(Fill),
		Type::Panel.text("Pi  11. sep").color(theme::SECONDARY),
		space().width(theme::GAP),
		Type::Action.text("18:42")
	]
	.spacing(theme::GAP)
	.align_y(Center);
	let panel = container(contents)
		.padding([0., theme::GROUP])
		.width(theme::PANEL_WIDTH)
		.center_y(theme::PANEL_HEIGHT)
		.style(theme::panel);
	container(panel)
		.center_x(Fill)
		.padding([theme::PANEL_TOP, theme::INSET])
		.into()
}

fn checks() -> Ui {
	let sample = |selected, background| {
		let gallery = Gallery {
			selected,
			..Gallery::fixed()
		};
		let sheet = container(gallery.choices())
			.width(752)
			.center_y(162)
			.style(|_| {
				container::background(theme::SURFACE)
					.border(iced::border::rounded(theme::FOCUS_RADIUS))
			});
		container(sheet)
			.center_x(Fill)
			.center_y(198)
			.style(move |_| container::background(background))
	};
	column![
		sample(0, iced::color!(0xfafafa)),
		sample(1, iced::color!(0x080b10))
	]
	.into()
}

pub fn run() -> Result<(), Box<dyn Error>> {
	iced::application(
		|| Gallery {
			motion: Motion::preference(),
			..Gallery::fixed()
		},
		Gallery::update,
		Gallery::view,
	)
	.title("Amélie · Galéria")
	.window(iced::window::Settings {
		size: Size::new(SIZE.width as f32, SIZE.height as f32),
		min_size: Some(Size::new(840., 540.)),
		..Default::default()
	})
	.font(theme::REGULAR_BYTES)
	.font(theme::BOLD_BYTES)
	.theme(Gallery::theme)
	.subscription(Gallery::subscription)
	.run()?;
	Ok(())
}

pub fn load_fonts() {
	let mut fonts = iced::advanced::graphics::text::font_system()
		.write()
		.unwrap();
	fonts.load_font(theme::REGULAR_BYTES.into());
	fonts.load_font(theme::BOLD_BYTES.into());
}

pub fn save(dir: PathBuf) -> Result<(), Box<dyn Error>> {
	std::fs::create_dir_all(&dir)?;
	load_fonts();
	let gallery = Gallery::fixed();
	for scale in [1, 2] {
		snapshot::shell(&dir, scale)?;
		let mut controls = Gallery {
			sound: Some(Sound::default()),
			..Gallery::fixed()
		};
		let _ = controls.update(Message::Enter(Target::Alerts));
		let _ = controls.update(Message::Focus(Target::Output(1)));
		let demo = controls.scene(theme::focus);
		let _ = controls.update(Message::Leave(Target::Alerts));
		let _ = controls.update(Message::Edit(String::new()));
		let _ = controls.update(Message::Focus(Target::Volume));
		let invalid = controls.scene(theme::focus);
		let _ = controls.update(Message::Edit("Doma".into()));
		let _ = controls.update(Message::Save);
		let dialog = controls.scene(theme::focus);
		for (name, view, size) in [
			("gallery", gallery.scene(theme::focus), SIZE),
			("controls", demo, SIZE),
			("invalid", invalid, SIZE),
			("dialog", dialog, SIZE),
			("focus", checks(), Size::new(800, 396)),
		] {
			snapshot::save_view(
				dir.join(format!("{name}-{scale}x.png")),
				view,
				&gallery.theme(),
				size,
				scale,
			)?;
		}
	}
	Ok(())
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn keyboard_selection_does_not_wait_for_hover_and_reducing_motion_finishes_it() {
		let mut gallery = Gallery::fixed();
		let _ = gallery.update(Message::Motion);
		let _ = gallery.update(Message::Enter(Target::Card(0)));
		assert!(gallery.hover_start.is_some());
		let _ = gallery.update(Message::Next);
		assert_eq!(gallery.selected, 1);
		assert_eq!(gallery.hovered, Some(Target::Card(0)));
		let _ = gallery.update(Message::Motion);
		assert!(gallery.hover_start.is_none());
		assert_eq!(gallery.hover_fill, 1.);
		let _ = gallery.update(Message::Enter(Target::Card(1)));
		assert!(gallery.hover_start.is_none());
		assert_eq!(gallery.hover_fill, 1.);
	}

	#[test]
	fn both_selections_match_the_reference_fills_and_outlines_at_each_scale() {
		load_fonts();
		let dir = tempfile::tempdir().unwrap();
		let path = dir.path().join("checks.png");
		for scale in [1, 2] {
			snapshot::save_view(
				&path,
				checks(),
				&Gallery::fixed().theme(),
				Size::new(800, 396),
				scale,
			)
			.unwrap();
			let actual = ::image::open(&path).unwrap().to_rgb8();
			let reference = ::image::open(format!("docs/design/checks/focus-{scale}x.png"))
				.unwrap()
				.to_rgb8();
			assert_eq!(actual.dimensions(), reference.dimensions());
			// Between baselines, the entire row is independent of glyph rasterization.
			for y in [120 * scale, 318 * scale] {
				for x in 0..actual.width() {
					assert_eq!(
						actual.get_pixel(x, y),
						reference.get_pixel(x, y),
						"{scale}x at ({x}, {y})"
					);
				}
			}
		}
	}

	#[test]
	fn fixed_gallery_ignores_late_palette_ticks() {
		let mut gallery = Gallery::fixed();
		let _ = gallery.update(Message::Refresh);
		assert_eq!(gallery.theme().palette().primary, theme::ACCENT);
	}
}
