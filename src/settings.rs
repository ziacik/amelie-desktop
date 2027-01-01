//! Native Settings, opened like any other visible desktop application.
mod bus;
mod connections;
mod power;
mod sound;
#[cfg(test)]
mod tests;
mod view;

use amelie_desktop::{
	controls::Control,
	theme::{self, Fade, Motion},
};
use iced::{
	Element, Size, Subscription, Task, Theme,
	keyboard::{self, Key, key::Named},
	time,
	widget::operation,
	window,
};
use sound::{Change, Devices, Direction, Endpoint, Level, Request};
use std::{
	collections::VecDeque,
	error::Error,
	time::{Duration, Instant},
};

use amelie_desktop::{SETTINGS_ID, SETTINGS_SIZE as SIZE};
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Page {
	Sound(Direction),
	Network,
	Bluetooth,
	Projection,
	Power,
}

const OUTPUT: Page = Page::Sound(Direction::Output);
const INPUT: Page = Page::Sound(Direction::Input);
const PAGES: [Page; 6] = [
	OUTPUT,
	INPUT,
	Page::Network,
	Page::Bluetooth,
	Page::Projection,
	Page::Power,
];

impl Page {
	fn title(self) -> &'static str {
		match self {
			Self::Sound(direction) => direction.title(),
			Self::Network => "Sieť",
			Self::Bluetooth => "Bluetooth",
			Self::Projection => "Premietanie",
			Self::Power => "Napájanie",
		}
	}

	fn connections(self) -> bool {
		matches!(self, Self::Network | Self::Bluetooth | Self::Projection)
	}
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Target {
	Page(Page),
	Link(connections::Target),
	Profile(power::Profile),
	Device(Endpoint),
	Volume,
	Mute,
	Retry,
	Close,
}

#[derive(Clone, Debug)]
enum Message {
	Tab(bool),
	Key(Named, bool),
	Focus(Target),
	Enter(Target),
	Leave(Target),
	Frame(Instant),
	Page(Page),
	Connections(connections::Event),
	Power(power::Event),
	Escape,
	Change(Request),
	Refresh,
	Sampled(Direction, Option<Devices>, bool),
	Scrolled(f32),
	Resized(Size),
	Drag,
	Close,
}

type Ui = Element<'static, Message>;

struct Settings {
	page: Page,
	connections: connections::Model,
	power: power::Model,
	focus: Target,
	hover: Option<Target>,
	hover_start: Option<Instant>,
	fill: f32,
	motion: Motion,
	devices: Option<Devices>,
	scroll: f32,
	size: Size,
	sampled: bool,
	failed: bool,
	busy: bool,
	writing: Option<Request>,
	pending: VecDeque<Request>,
}

impl Settings {
	fn new(motion: Motion) -> Self {
		Self {
			page: OUTPUT,
			connections: connections::Model::default(),
			power: power::Model::default(),
			focus: Target::Page(OUTPUT),
			hover: None,
			hover_start: None,
			fill: 1.,
			motion,
			devices: None,
			scroll: 0.,
			size: Size::new(SIZE.width as f32, SIZE.height as f32),
			sampled: false,
			failed: false,
			busy: false,
			writing: None,
			pending: VecDeque::new(),
		}
	}

	fn boot() -> (Self, Task<Message>) {
		let mut state = Self::new(Motion::preference());
		let task = state.poll();
		(state, task)
	}

	fn control(&self, id: Target) -> Control<Message> {
		self.control_enabled(id, true)
	}

	fn control_enabled(&self, id: Target, enabled: bool) -> Control<Message> {
		Control::new(
			amelie_desktop::controls::State {
				focused: self.focus == id,
				hover: (self.hover == Some(id)).then_some(self.fill),
				disabled: !enabled,
				..Default::default()
			},
			Message::Focus(id),
			Message::Enter(id),
			Message::Leave(id),
		)
		.surface_keys()
	}

	fn tab(&self, reverse: bool) -> Target {
		let mut order = vec![Target::Page(self.page)];
		if self.page.connections() {
			order.extend(self.connections.order().into_iter().map(Target::Link));
		}
		if self.page == Page::Power
			&& let Some(profile) = self.power.selected()
		{
			order.push(Target::Profile(profile));
		}
		if let Some(d) = &self.devices {
			if let Some(key) = d.current.or_else(|| d.items.first().map(|d| d.key)) {
				order.push(Target::Device(key));
			}
			if d.level.is_some() {
				order.extend([Target::Volume, Target::Mute]);
			}
		}
		if self.retry() {
			order.push(Target::Retry);
		}
		order.push(Target::Close);
		let index = order
			.iter()
			.position(|t| match (t, self.focus) {
				(Target::Page(_), Target::Page(_))
				| (Target::Device(_), Target::Device(_))
				| (Target::Profile(_), Target::Profile(_)) => true,
				_ => *t == self.focus,
			})
			.unwrap_or(0);
		order[(index + if reverse { order.len() - 1 } else { 1 }) % order.len()]
	}

	fn retry(&self) -> bool {
		matches!(self.page, Page::Sound(_))
			&& self.sampled
			&& self.devices.as_ref().is_none_or(|d| d.level.is_none())
	}

	fn focus(&mut self, target: Target) -> Task<Message> {
		let previous = self.focus;
		self.focus = target;
		if self.page.connections() {
			return self.focus_link(previous, target);
		}
		match target {
			Target::Device(key) => self.reveal(key),
			_ => Task::none(),
		}
	}

	fn reveal(&mut self, key: Endpoint) -> Task<Message> {
		let Some(row) = self
			.devices
			.as_ref()
			.and_then(|d| d.items.iter().position(|v| v.key == key))
		else {
			return Task::none();
		};
		let top = row as f32 * (theme::BUTTON_HEIGHT + theme::UNIT);
		let offset = self
			.scroll
			.min(top)
			.max(top + theme::BUTTON_HEIGHT - self.list_height())
			.max(0.);
		if (self.scroll - offset).abs() < 0.5 {
			return Task::none();
		}
		self.scroll = offset;
		operation::scroll_to("devices", operation::AbsoluteOffset { x: 0., y: offset })
	}

	fn subscription(&self) -> Subscription<Message> {
		let mut events = vec![
			window::resize_events().map(|(_, size)| Message::Resized(size)),
			time::every(Duration::from_millis(800)).map(|_| Message::Refresh),
			iced::event::listen_with(|event, _, _| match event {
				iced::Event::Keyboard(keyboard::Event::KeyPressed {
					key: Key::Named(Named::Escape),
					repeat: false,
					..
				}) => Some(Message::Escape),
				_ => None,
			}),
			keyboard::listen().filter_map(|event| match event {
				keyboard::Event::KeyPressed {
					key: Key::Named(Named::Tab),
					modifiers,
					..
				} => Some(Message::Tab(modifiers.shift())),
				keyboard::Event::KeyPressed {
					key: Key::Named(key),
					repeat,
					modifiers,
					..
				} if !modifiers.command() && !modifiers.alt() && !modifiers.logo() => {
					Some(Message::Key(key, repeat))
				}
				_ => None,
			}),
		];
		if self.hover_start.is_some() {
			events.push(window::frames().map(Message::Frame));
		}
		Subscription::batch(events)
	}

	// Tab and the next key may arrive before the first redraw. Resolve each
	// key against the current target, including after a device disappears.
	fn key(&self, key: Named, repeat: bool) -> Option<Message> {
		let activate = !repeat && matches!(key, Named::Enter | Named::Space);
		let browse = |position: usize, len: usize| match key {
			Named::Home => Some(0),
			Named::End => Some(len - 1),
			Named::ArrowDown => Some((position + 1) % len),
			Named::ArrowUp => Some((position + len - 1) % len),
			_ => None,
		};
		match self.focus {
			Target::Page(page) if activate => Some(Message::Page(page)),
			Target::Page(page) => {
				let i = browse(PAGES.iter().position(|p| *p == page)?, PAGES.len())?;
				Some(Message::Focus(Target::Page(PAGES[i])))
			}
			Target::Link(target) => self.connections.key(target, key, activate),
			Target::Profile(current) => self.power.key(current, key, activate),
			Target::Device(target) if activate => Some(Message::Change(Request {
				target,
				change: Change::Select,
			})),
			Target::Device(endpoint) => {
				let devices = &self.devices.as_ref()?.items;
				let i = browse(
					devices.iter().position(|d| d.key == endpoint)?,
					devices.len(),
				)?;
				Some(Message::Focus(Target::Device(devices[i].key)))
			}
			Target::Volume | Target::Mute => {
				let devices = self.devices.as_ref()?;
				let target = devices.current?;
				let (level, muted) = self.display_level(target, devices.level?);
				let change = match (self.focus, key) {
					(Target::Mute, _) if activate => Change::Mute(!muted),
					(Target::Volume, Named::Home) => Change::Volume(0),
					(Target::Volume, Named::End) => Change::Volume(100),
					(Target::Volume, Named::ArrowDown | Named::ArrowLeft) => {
						Change::Volume(level.saturating_sub(1))
					}
					(Target::Volume, Named::ArrowUp | Named::ArrowRight) => {
						Change::Volume((level + 1).min(100))
					}
					_ => return None,
				};
				Some(Message::Change(Request { target, change }))
			}
			Target::Retry if activate => Some(Message::Refresh),
			Target::Close if activate => Some(Message::Close),
			_ => None,
		}
	}

	fn update(&mut self, message: Message) -> Task<Message> {
		match message {
			Message::Key(key, repeat) => {
				if let Some(next) = self.key(key, repeat) {
					return self.update(next);
				}
			}
			Message::Tab(reverse) => return self.focus(self.tab(reverse)),
			Message::Focus(target) => return self.focus(target),
			Message::Enter(id) => {
				self.hover = Some(id);
				self.hover_start = (self.motion == Motion::Full).then(Instant::now);
				self.fill = Fade::Hover.progress(self.motion, Duration::ZERO);
			}
			Message::Leave(id) if self.hover == Some(id) => {
				self.hover = None;
				self.hover_start = None;
			}
			Message::Leave(_) => {}
			Message::Frame(now) => {
				if let Some(start) = self.hover_start {
					self.fill =
						Fade::Hover.progress(self.motion, now.saturating_duration_since(start));
					if self.fill >= 1. {
						self.hover_start = None;
					}
				}
			}
			Message::Scrolled(y) => self.scroll = y,
			Message::Resized(size) => {
				self.size = size;
				return self.focus(self.focus);
			}
			Message::Escape if self.page.connections() && self.connections.can_cancel() => {
				return self.cancel_connection();
			}
			Message::Escape | Message::Close => return iced::exit(),
			Message::Connections(event) if self.page.connections() => {
				return self.connection_update(event);
			}
			Message::Power(event) if self.page == Page::Power => return self.power_update(event),
			Message::Connections(_) | Message::Power(_) => {}
			Message::Drag => return window::latest().and_then(window::drag),
			Message::Refresh => return self.poll(),
			Message::Page(page) => {
				self.focus = Target::Page(page);
				if self.page != page {
					self.connections.leave();
					self.power.leave();
					self.page = page;
					self.pending.clear();
					self.sampled = false;
					self.failed = false;
					self.scroll = 0.;
					self.devices = None;
					return self.poll();
				}
			}
			Message::Change(request) => {
				if !self.accepts(request) {
					return Task::none();
				}
				if let Some(last) = self
					.pending
					.back_mut()
					.filter(|last| last.coalesces(request))
				{
					*last = request;
				} else if self.pending.len() < 8 {
					self.pending.push_back(request);
				}
				return self.poll();
			}
			Message::Sampled(page, devices, confirmed) => {
				self.busy = false;
				let writing = self.writing.take();
				if Page::Sound(page) != self.page {
					return self.poll();
				}
				self.sampled = true;
				if writing.is_some() {
					self.failed = !confirmed;
				}
				let previous = self.devices.as_ref().and_then(|d| d.current);
				self.devices = devices;
				match self.focus {
					Target::Device(key) if !self.has(key) => self.focus = Target::Page(self.page),
					Target::Volume | Target::Mute if self.retry() => {
						self.focus = Target::Page(self.page)
					}
					Target::Retry if !self.retry() => self.focus = Target::Page(self.page),
					_ => {}
				}
				let current = self.devices.as_ref().and_then(|d| d.current);
				let reveal = match self.focus {
					Target::Device(key) if writing.is_some() => self.reveal(key),
					Target::Device(_) => Task::none(),
					_ if current != previous => {
						current.map_or_else(Task::none, |key| self.reveal(key))
					}
					_ => Task::none(),
				};
				if self.pending.is_empty() {
					return reveal;
				}
				return Task::batch([reveal, self.poll()]);
			}
		}
		Task::none()
	}

	fn display_level(&self, target: Endpoint, level: Level) -> (u8, bool) {
		let mut percent = level.percent.min(100) as u8;
		let mut muted = level.muted;
		for r in self
			.writing
			.iter()
			.chain(&self.pending)
			.filter(|r| r.target == target)
		{
			match r.change {
				Change::Volume(n) => percent = n,
				Change::Mute(m) => muted = m,
				_ => {}
			}
		}
		(percent, muted)
	}

	fn has(&self, key: Endpoint) -> bool {
		self.devices
			.as_ref()
			.is_some_and(|d| d.items.iter().any(|d| d.key == key))
	}
	fn accepts(&self, request: Request) -> bool {
		match request.change {
			Change::Select => self.has(request.target),
			_ => self
				.devices
				.as_ref()
				.is_some_and(|d| d.current == Some(request.target) && d.level.is_some()),
		}
	}

	// Serialize changes and coalesce the intermediate positions of a drag.
	fn poll(&mut self) -> Task<Message> {
		if self.page == Page::Power {
			return self.power.poll();
		}
		let Page::Sound(page) = self.page else {
			return self.poll_connections();
		};
		if self.busy {
			return Task::none();
		}
		while let Some(next) = self.pending.pop_front() {
			if self.accepts(next) {
				self.writing = Some(next);
				break;
			}
			self.failed = true;
		}
		self.busy = true;
		let write = self.writing;
		Task::perform(
			async move {
				let (state, confirmed) = tokio::task::spawn_blocking(move || {
					let (state, confirmed) = sound::exchange(page, write);
					if let Some(request) = write
						&& confirmed
						&& let Some(level) = state.as_ref().and_then(|s| s.level)
					{
						notify(page, request.change, level);
					}
					(state, confirmed)
				})
				.await
				.unwrap_or((None, false));
				Message::Sampled(page, state, confirmed)
			},
			std::convert::identity,
		)
	}
}

fn notify(page: Direction, change: Change, level: Level) {
	let percent = Some(level.percent);
	let (label, level) = match (page, change, level.muted) {
		(Direction::Output, _, true) => ("Stíšené", None),
		(Direction::Output, _, false) => ("Hlasitosť", percent),
		(Direction::Input, _, true) => ("Mikrofón vypnutý", None),
		(Direction::Input, Change::Mute(_), false) => ("Mikrofón zapnutý", None),
		(Direction::Input, _, _) => ("Mikrofón", percent),
	};
	let _ = crate::feedback::announce(label, level);
}

fn appearance(_: &Settings) -> Theme {
	theme::iced_theme(theme::ACCENT)
}

pub fn samples(dir: &std::path::Path, scale: u32) -> Result<(), Box<dyn Error>> {
	let mut s = Settings::new(Motion::Reduced);
	let save = |s: &Settings, name: &str, size| {
		crate::snapshot::save_view(
			dir.join(format!("{name}-{scale}x.png")),
			s.view(),
			&appearance(s),
			size,
			scale,
		)
	};
	let key = |id| Endpoint {
		id,
		serial: id.into(),
	};
	s.sampled = true;
	s.devices = Some(Devices {
		items: vec![
			sound::Device {
				key: key(1),
				label: "Vstavané reproduktory".into(),
			},
			sound::Device {
				key: key(2),
				label: "Bluetooth slúchadlá".into(),
			},
		],
		current: Some(key(1)),
		level: Some(Level {
			percent: 65,
			muted: false,
		}),
	});
	save(&s, "settings", SIZE)?;
	s.size = Size::new(560., 420.);
	s.focus = Target::Device(key(2));
	s.page = INPUT;
	s.devices.as_mut().unwrap().items[0].label = "Vstavaný mikrofón".into();
	s.devices.as_mut().unwrap().items[1].label = "Mikrofón v slúchadlách".into();
	save(&s, "settings-small", Size::new(560, 420))?;
	s.devices = None;
	s.focus = Target::Retry;
	save(&s, "settings-offline", Size::new(640, 420))?;
	connections::examples::render(dir, scale)?;
	for (name, state) in power::examples() {
		save(
			&state,
			name,
			Size::new(state.size.width as u32, state.size.height as u32),
		)?;
	}
	Ok(())
}

pub fn run() -> Result<(), Box<dyn Error>> {
	let mut window = window::Settings {
		size: Size::new(SIZE.width as f32, SIZE.height as f32),
		min_size: Some(Size::new(560., 420.)),
		decorations: false,
		transparent: true,
		..Default::default()
	};
	window.platform_specific.application_id = SETTINGS_ID.into();
	iced::application(Settings::boot, Settings::update, Settings::view)
		.title("Nastavenia")
		.window(window)
		.font(theme::REGULAR_BYTES)
		.font(theme::BOLD_BYTES)
		.theme(appearance)
		.style(|_, _: &Theme| iced::theme::Style {
			background_color: iced::Color::TRANSPARENT,
			text_color: theme::TEXT,
		})
		.subscription(Settings::subscription)
		.run()?;
	Ok(())
}
