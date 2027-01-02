mod conversation;
mod provider;
use provider::{Intent, Plan, Planner};
mod proposal;
mod recent;
use amelie_actions::Dispatcher;
use amelie_desktop::focus::{Handle, Reply, Request, Thumbnail, Window};
use proposal::Proposal;
use search::{Local as LocalSearch, Target};
mod battery;
mod catalog;
mod feedback;
mod gallery;
mod grid;
mod palette;
mod pins;
mod search;
mod settings;
mod snapshot;
mod ui;

use amelie_desktop::theme::{self, Fade, Motion};
use chrono::{DateTime, Local};
use iced::{Color, Event, Size, Subscription, Task, Theme, time, widget::operation};
use iced_layershell::{
	reexport::{Anchor, KeyboardInteractivity, Layer},
	settings::{LayerShellSettings, StartMode},
};
use std::{env, error::Error, fs::File, path::PathBuf, process::Command, time::Duration};

const PAGE: usize = 7;
const BAR: u32 = (theme::PANEL_TOP + theme::PANEL_HEIGHT) as u32;

#[derive(Clone, Copy, PartialEq)]
enum Mode {
	Preview,
	Panel,
	Launcher,
}

#[iced_layershell::to_layer_message]
#[derive(Clone, Debug)]
enum Msg {
	Ask,
	DecideDocument(u64, Option<usize>),
	DocumentProposed(u64, bool),
	ExpireDocument(std::time::Instant),
	NewConversation,
	Advance(u64),
	Proposed(u64, Plan),
	Planned(Option<Reply>),
	Timeout(u64),
	Windows(Vec<Window>),
	PresentCards(Vec<Thumbnail>),
	Activate(Handle),
	Launched(Handle, String, Option<u32>),
	Attach(Vec<Handle>),
	Detach,
	NewWindow,
	Pins(pins::Input),
	Open(usize),
	Tick,
	Sample,
	Fade,
	Toggle,
	Focus,
	Animate,
	Close,
	DismissFocus,
	Search(String),
	Step(isize),
	Horizontal(isize),
	Catalog,
	Resize(Size),
	Scrolled(f32),
	Hover(usize),
	Leave(usize),
	Editing,
	ConfirmHover(bool),
	Page(isize),
	Shortcut(usize),
	Select(usize),
	Lock,
	SuspendAvailable,
	Suspend,
	Logout,
	CancelLogout,
	Run,
	Volume(Option<String>),
	Battery(Option<battery::Battery>),
	Layout(&'static str),
	ActiveTitle(String),
	SwitchLayout,
	Feedback(Option<feedback::Notice>),
	Mute,
	Settings,
	SettingsOpened,
	PanelDisconnected,
}

struct Desktop {
	panel_channel: bool,
	opening_settings: bool,
	suspend_available: bool,
	active_title: String,
	planner: Option<Planner>,
	trial: Option<recent::Source>,
	generation: u64,
	waiting: bool,
	proposal: Proposal,
	conversation: Option<conversation::Conversation>,
	edit: Option<pins::Edit>,
	palette: palette::Palette,
	motion: Motion,
	mode: Mode,
	open: bool,
	reveal: Option<std::time::Instant>,
	progress: f32,
	home: catalog::Home,
	catalog: bool,
	size: Size,
	scroll_y: f32,
	hovered: Option<usize>,
	hover_start: Option<std::time::Instant>,
	hover_fill: f32,
	now: DateTime<Local>,
	volume: Option<String>,
	battery: Option<battery::Battery>,
	layout: Option<&'static str>,
	feedback: Option<feedback::Notice>,
	dispatcher: Dispatcher,
	apps: Vec<catalog::App>,
	results: Vec<usize>,
	local: LocalSearch,
	connection: Option<std::sync::mpsc::SyncSender<Request>>,
	drawn_previews: Vec<Thumbnail>,
	previews_pending: bool,
	selected: usize,
	query: String,
	error: Option<String>,
	confirm_logout: bool,
	confirm_hover: bool,
}

fn panel_request(byte: u8) {
	use std::{
		io::{self, Write},
		os::{fd::AsFd, unix::net::UnixStream},
	};
	if let Ok(fd) = io::stdin().as_fd().try_clone_to_owned() {
		let _ = UnixStream::from(fd).write_all(&[byte]);
	}
}

fn open_settings() -> Task<Msg> {
	Task::perform(
		async {
			let ok = tokio::task::spawn_blocking(|| {
				use amelie_actions::{Action, DesktopId};
				let Ok(app) = DesktopId::new(&format!("{}.desktop", amelie_desktop::SETTINGS_ID))
				else {
					return false;
				};
				Dispatcher::default()
					.manual(Action::LaunchApp { app }, catalog::actions::execute)
					.is_ok()
			})
			.await
			.unwrap_or(false);
			if !ok {
				let _ = feedback::announce("Nastavenia nie sú dostupné", None);
			}
		},
		|_| Msg::SettingsOpened,
	)
}

fn panel_sample() -> Task<Msg> {
	Task::batch([
		sound_task(false),
		Task::perform(
			async { battery::read(std::path::Path::new("/sys/class/power_supply")) },
			Msg::Battery,
		),
	])
}

fn panel_updates() -> Task<Msg> {
	use std::io::{BufRead, Read};
	let (tx, rx) = futures::channel::mpsc::unbounded();
	std::thread::spawn(move || {
		let mut input = std::io::stdin().lock();
		let mut byte = [0];
		while input.read_exact(&mut byte).is_ok() {
			let update = match byte[0] {
				0 => Msg::Layout("US"),
				1 => Msg::Layout("SK"),
				b'S' => Msg::SuspendAvailable,
				b'T' => {
					let mut line = String::new();
					if input.read_line(&mut line).is_err() {
						break;
					}
					Msg::ActiveTitle(line.trim_end().to_owned())
				}
				_ => continue,
			};
			if tx.unbounded_send(update).is_err() {
				return;
			}
		}
		let _ = tx.unbounded_send(Msg::PanelDisconnected);
	});
	Task::stream(rx)
}

fn sound_task(toggle: bool) -> Task<Msg> {
	Task::perform(
		async move {
			tokio::task::spawn_blocking(move || {
				use amelie_desktop::audio;
				let id = "@DEFAULT_AUDIO_SINK@";
				if toggle {
					audio::wpctl(&["set-mute", id, "toggle"]).ok()?;
				}
				let (level, muted) = audio::volume(id).ok()?;
				if toggle {
					let _ = if muted {
						feedback::announce("Stíšené", None)
					} else {
						feedback::announce("Hlasitosť", Some(level))
					};
				}
				Some(if muted {
					"Stíšené".into()
				} else {
					format!("{level} %")
				})
			})
			.await
			.ok()
			.flatten()
		},
		Msg::Volume,
	)
}

impl Desktop {
	fn new(mode: Mode) -> Self {
		let apps = if mode == Mode::Panel {
			vec![]
		} else {
			catalog::installed()
		};
		let home = if apps.is_empty() {
			catalog::Home::default()
		} else {
			catalog::Home::load(&apps)
		};
		Self::with_apps(mode, apps, home)
	}

	fn with_apps(mode: Mode, apps: Vec<catalog::App>, home: catalog::Home) -> Self {
		Self {
			mode,
			panel_channel: false,
			opening_settings: false,
			suspend_available: false,
			active_title: String::new(),
			planner: None,
			trial: None,
			generation: 0,
			waiting: false,
			proposal: Proposal::Idle,
			conversation: None,
			motion: Motion::preference(),
			edit: None,
			palette: palette::Palette::new(mode == Mode::Preview),
			open: mode != Mode::Panel,
			reveal: None,
			progress: 1.,
			catalog: false,
			size: Size::new(1920., 1080.),
			scroll_y: 0.,
			hovered: None,
			hover_start: None,
			hover_fill: 0.,
			now: Local::now(),
			volume: None,
			battery: None,
			layout: None,
			feedback: None,
			results: home.items(),
			local: LocalSearch::default(),
			connection: None,
			drawn_previews: vec![],
			previews_pending: false,
			home,
			dispatcher: Dispatcher::default(),
			apps,
			selected: 0,
			query: String::new(),
			error: None,
			confirm_logout: false,
			confirm_hover: false,
		}
	}

	fn boot(mode: Mode) -> (Self, Task<Msg>) {
		let mut desktop = Self::new(mode);
		let task = if mode == Mode::Panel {
			let (tx, rx) = futures::channel::mpsc::unbounded();
			std::thread::spawn(move || {
				if let Err(error) = feedback::listen(|notice| tx.unbounded_send(notice).is_ok()) {
					eprintln!("Panel feedback: {error}");
				}
			});
			Task::batch([panel_sample(), Task::stream(rx).map(Msg::Feedback)])
		} else {
			desktop.update(Msg::Focus)
		};
		(desktop, task)
	}

	fn search(&mut self, query: String) {
		self.edit = None;
		self.local.pending = None;
		self.cancel_proposal();
		self.confirm_hover = false;
		self.catalog = false;
		self.confirm_logout = false;
		self.query = query;
		if self.local.attached.is_none() {
			self.local.stale = false;
		}
		self.refresh_results();
		self.scroll_y = 0.;
		self.hovered = None;
		self.hover_start = None;
		self.selected = 0;
		self.error = None;
	}

	fn close(&mut self) -> Task<Msg> {
		self.conversation = None;
		self.cancel_proposal();
		self.open = false;
		self.edit = None;
		self.local.pending = None;
		if self.mode == Mode::Launcher {
			return iced::exit();
		}
		self.local = LocalSearch::default();
		self.reveal = None;
		self.search(String::new());
		Task::none()
	}

	fn theme(&self) -> Theme {
		theme::iced_theme(self.palette.accent)
	}

	fn update(&mut self, msg: Msg) -> Task<Msg> {
		match msg {
			Msg::Pins(input) => return self.pin_input(input),
			Msg::Close if self.edit.is_some() => self.edit = None,
			Msg::Run if let Some(pins::Edit::Menu { app, .. }) = self.edit => {
				return self.pin_input(pins::Input::Confirm(app));
			}
			Msg::Run
			| Msg::Ask
			| Msg::Select(_)
			| Msg::Open(_)
			| Msg::Activate(_)
			| Msg::NewWindow
			| Msg::Shortcut(_)
			| Msg::Attach(_)
			| Msg::Detach
			| Msg::Catalog
			| Msg::Horizontal(_)
			| Msg::Step(_)
			| Msg::Page(_)
			| Msg::Hover(_)
				if self.edit.is_some() => {}
			Msg::PresentCards(visible) if visible == self.thumbnails() => {
				self.present_cards(visible);
			}
			Msg::ConfirmHover(hover) => self.confirm_hover = hover,
			Msg::Windows(windows) => return self.windows(windows),
			Msg::Timeout(id) if self.waiting && self.generation == id => {
				self.connection = None;
				return self.update(Msg::Planned(None));
			}
			Msg::DismissFocus => return self.close(),
			Msg::Proposed(id, plan) => return self.proposed(id, plan),
			Msg::Planned(reply) => return self.planned(reply),
			Msg::DecideDocument(revision, index) => return self.decide_document(revision, index),
			Msg::DocumentProposed(id, valid) => return self.document_proposed(id, valid),
			Msg::ExpireDocument(until) => return self.expire_document(until),
			Msg::Launched(handle, app_id, pid)
				if self.open && matches!(self.proposal, Proposal::Sending(None)) =>
			{
				return match pid {
					Some(owner) => self.request(Request::Relaunch {
						handle,
						app_id,
						owner,
					}),
					None => self.close(),
				};
			}
			Msg::Advance(id) => return self.advance(id),
			_ if matches!(self.proposal, Proposal::Sending(_)) => {}
			Msg::Close if matches!(&self.proposal,Proposal::Progress(p) if p.active()) => {
				self.stop_steps();
				return self.top_of_reply();
			}
			Msg::Search(_) if matches!(&self.proposal,Proposal::Progress(p) if p.active()) => {}
			Msg::Close if matches!(self.proposal, Proposal::Conversation) => {
				self.conversation = None;
				let draft = std::mem::take(&mut self.query);
				self.search(draft);
				return operation::focus("query");
			}
			Msg::NewConversation | Msg::NewWindow
				if matches!(self.proposal, Proposal::Conversation) =>
			{
				self.conversation = Some(conversation::Conversation::default());
				self.query.clear();
				self.error = None;
				return self.top_of_reply();
			}
			Msg::Search(text) if self.conversation.is_some() => {
				self.cancel_proposal();
				self.query = text;
				self.error = None;
			}
			Msg::Ask | Msg::Run if matches!(self.proposal, Proposal::Conversation) => {
				return self.ask();
			}
			Msg::Page(step)
				if matches!(
					self.proposal,
					Proposal::Conversation
						| Proposal::Share
						| Proposal::Document(_)
						| Proposal::Review(_)
						| Proposal::Choose(..)
						| Proposal::Progress(_)
				) =>
			{
				let height = grid::Grid::new(self, self.size).viewport.max(80.);
				return operation::scroll_by(
					"reply",
					operation::AbsoluteOffset {
						x: 0.,
						y: step as f32 * height * 0.8,
					},
				);
			}
			Msg::Close if !matches!(self.proposal, Proposal::Idle) => {
				self.cancel_proposal();
				return operation::focus("query");
			}
			Msg::Step(n) if matches!(self.proposal, Proposal::Document(_)) => {
				return self.step_document(n);
			}
			Msg::Step(n) if let Proposal::Choose(rows, i) = &mut self.proposal => {
				*i = (*i as isize + n).rem_euclid(rows.len() as isize) as usize;
				return self.top_of_reply();
			}
			Msg::Run if matches!(self.proposal, Proposal::Share) => {
				return self.plan(Planner::Codex);
			}
			Msg::Run if let Proposal::Choose(rows, i) = &self.proposal => {
				self.proposal = Proposal::Review(rows[*i].clone());
				return self.top_of_reply();
			}
			Msg::Run if let Proposal::Review(choice) = &self.proposal => {
				return self.confirm(choice.target.clone());
			}
			Msg::Ask if self.local.stale && self.local.attached.is_some() => {}
			Msg::Ask if self.open && !self.waiting && matches!(self.proposal, Proposal::Idle) => {
				self.local.pending = None;
				self.confirm_hover = false;
				return self.ask();
			}
			Msg::Run
			| Msg::Activate(_)
			| Msg::Open(_)
			| Msg::Attach(_)
			| Msg::Detach
			| Msg::NewWindow
			| Msg::Select(_)
			| Msg::Shortcut(_)
			| Msg::Catalog
			| Msg::Horizontal(_)
			| Msg::Step(_)
			| Msg::Page(_)
				if !matches!(self.proposal, Proposal::Idle) => {}
			Msg::Lock if self.panel_channel && self.mode == Mode::Panel => {
				self.confirm_logout = false;
				panel_request(b'L');
			}
			Msg::SuspendAvailable if self.panel_channel && self.mode == Mode::Panel => {
				self.suspend_available = true;
			}
			Msg::Suspend
				if self.suspend_available && self.panel_channel && self.mode == Mode::Panel =>
			{
				self.confirm_logout = false;
				panel_request(b'S');
			}
			Msg::CancelLogout => self.confirm_logout = false,
			Msg::Logout if self.panel_channel && self.mode == Mode::Panel => {
				if self.confirm_logout {
					self.confirm_logout = false;
					panel_request(b'Q');
				} else {
					self.confirm_logout = true;
				}
			}
			Msg::Sample => self.palette.refresh(self.motion),
			Msg::Fade => self.palette.advance(),
			Msg::Tick => {
				self.now = Local::now();
				if self.mode == Mode::Panel {
					return panel_sample();
				}
			}
			Msg::SwitchLayout if self.panel_channel && self.mode == Mode::Panel => {
				panel_request(b'K')
			}
			Msg::Layout(label) => self.layout = Some(label),
			Msg::ActiveTitle(title) => self.active_title = title,
			Msg::Battery(value) => self.battery = value,
			Msg::Volume(v) => self.volume = v,
			Msg::Feedback(notice) => {
				if let Some(value) = &notice {
					match value.label.as_str() {
						"Hlasitosť" => self.volume = value.percent.map(|p| format!("{p} %")),
						"Stíšené" => self.volume = Some(value.label.clone()),
						_ => {}
					}
				}
				if self.panel_channel
					&& let Some(n) = &notice
					&& let Some(cue) = amelie_desktop::volume::Cue::from_notice(&n.label, n.percent)
				{
					panel_request(cue.byte());
					self.feedback = None;
					return Task::none();
				}
				self.feedback = notice;
			}
			Msg::Mute => return sound_task(true),
			Msg::Settings
				if self.panel_channel && self.mode == Mode::Panel && !self.opening_settings =>
			{
				self.opening_settings = true;
				return open_settings();
			}
			Msg::SettingsOpened => self.opening_settings = false,
			Msg::PanelDisconnected if self.panel_channel => return iced::exit(),
			Msg::Toggle if self.panel_channel && self.mode == Mode::Panel => {
				self.confirm_logout = false;
				panel_request(b'F');
			}
			Msg::Toggle if self.mode == Mode::Panel => {
				let command = "launcher";
				match env::current_exe().and_then(|exe| Command::new(exe).arg(command).spawn()) {
					Ok(mut child) => {
						std::thread::spawn(move || {
							let _ = child.wait();
						});
					}
					Err(e) => eprintln!("{command}: {e}"),
				}
			}
			Msg::Focus => {
				self.reveal = (self.motion == Motion::Full).then(std::time::Instant::now);
				self.progress = Fade::Open.progress(self.motion, Duration::ZERO);
				return operation::focus("query");
			}
			Msg::Animate => {
				if let Some(start) = self.hover_start {
					self.hover_fill = Fade::Hover.progress(self.motion, start.elapsed());
					if self.hover_fill >= 1. {
						self.hover_start = None;
					}
				}

				if let Some(start) = self.reveal {
					self.progress = Fade::Open.progress(self.motion, start.elapsed());
					if self.progress >= 1. {
						self.reveal = None;
					}
				}
			}
			Msg::Close if self.local.attached.is_some() => return self.detach(),
			Msg::Close if self.catalog => return self.update(Msg::Catalog),
			Msg::Close => return self.close(),
			Msg::Toggle if self.open => return self.close(),
			Msg::Toggle => {
				self.open = true;
				return self.update(Msg::Focus);
			}
			Msg::Search(query) => {
				self.search(query);
				return self.scroll(0.);
			}
			Msg::Resize(size) => {
				self.edit = None;
				self.size = size;
				if self.open && matches!(self.proposal, Proposal::Idle) {
					return Task::batch([operation::focus("query"), self.reveal_selection()]);
				}
			}
			Msg::Scrolled(y) => {
				if (self.scroll_y - y).abs() > 0.5 {
					self.edit = None;
				}
				self.scroll_y = y;
			}
			Msg::Hover(i) => {
				self.hovered = Some(i);
				self.hover_start = (self.motion == Motion::Full).then(std::time::Instant::now);
				self.hover_fill = Fade::Hover.progress(self.motion, Duration::ZERO);
			}
			Msg::Leave(i) if self.hovered == Some(i) => {
				self.hovered = None;
				self.hover_start = None;
			}
			Msg::Detach => return self.detach(),
			Msg::Attach(handles) => {
				if let Some(group) = self
					.local
					.groups
					.iter()
					.find(|g| g.items.iter().map(|w| w.handle).eq(handles.iter().copied()))
				{
					return self.attach(group.start);
				}
				self.error = Some("Zoznam okien sa zmenil. Vyber znova.".into());
			}
			Msg::Catalog if self.local.attached.is_some() || self.local.stale => {}
			Msg::Catalog if !self.query.trim().is_empty() => return self.attach(self.selected),
			Msg::Catalog => {
				self.catalog = !self.catalog;
				self.refresh_results();
				self.selected = if self.catalog && self.results.len() > self.home.pins.len() {
					self.home.pins.len()
				} else {
					0
				};
				self.hovered = None;
				self.error = None;
				return self.navigate(0, false);
			}
			Msg::Horizontal(n) if self.query.is_empty() => {
				return self.navigate(n, false);
			}
			Msg::Step(n) => return self.navigate(n, true),
			Msg::Page(delta) => return self.navigate(delta * PAGE as isize, false),
			Msg::Shortcut(slot) if slot < PAGE && slot < self.result_count() => {
				return self.update(Msg::Select(slot));
			}
			Msg::Select(i) if i < self.result_count() => {
				self.selected = i;
				self.local.stale = false;
				return self.update(Msg::Run);
			}
			Msg::Run if self.open && !self.local.stale => {
				if self.connection.is_some()
					&& !self.local.received
					&& !self.query.trim().is_empty()
				{
					self.local.pending = Some(search::Pending::FirstMatch);
					return Task::none();
				}
				match self.target(self.selected) {
					Some(Target::Window(handle)) => return self.update(Msg::Activate(handle)),
					Some(Target::App(app)) => return self.update(Msg::Open(app)),
					None => {}
				}
			}
			Msg::Activate(handle) if self.open => {
				return self.request(Request::Activate(handle));
			}
			Msg::NewWindow if self.open && !self.local.stale => {
				self.local.pending = None;
				if let Some(app) = self.selected_app() {
					return self.launch(app, catalog::actions::Launch::NewWindow);
				}
				self.error = Some("Vyber aplikáciu, ktorá ponúka nové okno.".into());
			}
			Msg::Open(app) if self.open => {
				if self.connection.is_some() && !self.local.received {
					self.local.pending = Some(search::Pending::Open(app));
				} else {
					return self.launch(app, catalog::actions::Launch::Open);
				}
			}
			_ => {}
		}
		Task::none()
	}

	fn launch(&mut self, app: usize, mode: catalog::actions::Launch) -> Task<Msg> {
		let Some(app) = self.apps.get(app) else {
			self.error = Some("Aplikácia už nie je dostupná. Otvor Focus znova.".into());
			return Task::none();
		};
		match app.launch(&self.dispatcher, mode) {
			Ok(bus) => {
				if self.mode == Mode::Launcher {
					app.record_launch();
				}
				if let Some(app_id) = bus
					&& self.connection.is_some()
					&& let Some(handle) = self.local.single_window(&app_id)
				{
					self.proposal = Proposal::Sending(None);
					return Task::perform(
						async move {
							let owner = catalog::actions::owner(&app_id).await;
							Msg::Launched(handle, app_id, owner)
						},
						std::convert::identity,
					);
				}
				self.close()
			}
			Err(error) => {
				self.error = Some(error);
				Task::none()
			}
		}
	}

	fn subscription(&self) -> Subscription<Msg> {
		let clock = match self.mode {
			Mode::Launcher => Subscription::none(),
			_ => time::every(Duration::from_secs(3)).map(|_| Msg::Tick),
		};
		let window = if self.open {
			iced::event::listen_with(|event, _, _| match event {
				Event::Window(
					iced::window::Event::Opened { size, .. } | iced::window::Event::Resized(size),
				) => Some(Msg::Resize(size)),
				Event::Window(iced::window::Event::Unfocused) => {
					Some(Msg::Pins(pins::Input::Cancel))
				}
				_ => None,
			})
		} else {
			Subscription::none()
		};
		let motion = if self.reveal.is_some() || self.hover_start.is_some() {
			time::every(Duration::from_millis(16)).map(|_| Msg::Animate)
		} else {
			Subscription::none()
		};
		let sample = if self.mode == Mode::Preview {
			Subscription::none()
		} else {
			time::every(Duration::from_secs(1)).map(|_| Msg::Sample)
		};
		let fade = if self.palette.changing() {
			time::every(Duration::from_millis(50)).map(|_| Msg::Fade)
		} else {
			Subscription::none()
		};
		let resize = if !self.open && self.mode == Mode::Preview {
			iced::window::resize_events().map(|(_, size)| Msg::Resize(size))
		} else {
			Subscription::none()
		};
		// A queued redraw can belong to the previous selection. Only present
		// the slots captured for that frame, never those of a subsequent edit.
		let visible = self.thumbnails();
		let cards = if self.connection.is_some()
			&& (self.previews_pending || self.drawn_previews != visible)
		{
			iced::window::frames()
				.with(visible)
				.map(|(slots, _)| Msg::PresentCards(slots))
		} else {
			Subscription::none()
		};
		Subscription::batch([clock, window, motion, sample, fade, resize, cards])
	}
}

fn settings(mode: Mode, output: Option<String>) -> LayerShellSettings {
	let panel = mode == Mode::Panel;
	let edges = Anchor::Left | Anchor::Right | Anchor::Top;
	LayerShellSettings {
		anchor: if panel { edges } else { edges | Anchor::Bottom },
		size: Some((0, if panel { BAR } else { 0 })),
		layer: if panel { Layer::Top } else { Layer::Overlay },
		exclusive_zone: if panel { BAR as i32 } else { -1 },
		keyboard_interactivity: if panel {
			KeyboardInteractivity::None
		} else {
			KeyboardInteractivity::Exclusive
		},
		start_mode: output.map(StartMode::TargetScreen).unwrap_or_default(),
		..Default::default()
	}
}

fn main() -> Result<(), Box<dyn Error>> {
	let mut args = env::args().skip(1);
	let command = args.next().unwrap_or_else(|| "preview".into());
	let mode = match command.as_str() {
		"preview" => Mode::Preview,
		"panel" | "smithay-panel" => Mode::Panel,
		"launcher" | "fixture" | "codex" | "smithay-focus" | "recent" => Mode::Launcher,
		"sample-reader" if args.len() == 0 => return recent::reader::run(),
		"sample-entry" if args.len() == 0 => {
			print!("{}", catalog::sample::entry_text()?);
			return Ok(());
		}
		"gallery" if args.len() == 0 => return gallery::run(),
		"settings" if args.len() == 0 => return settings::run(),
		"gallery-snapshots" if args.len() == 1 => {
			return gallery::save(PathBuf::from(args.next().unwrap()));
		}
		"snapshot" => return snapshot::save(args.next().ok_or("Missing output PNG path")?),
		"--help" | "-h" => {
			println!(
				"amelie-desktop [preview | panel [OUTPUT] | launcher | settings | snapshot FILE.png | gallery | gallery-snapshots DIR]"
			);
			return Ok(());
		}
		_ => return Err("Unknown command. Run amelie-desktop --help".into()),
	};
	let output = if mode == Mode::Panel {
		args.next()
	} else {
		None
	};
	if args.next().is_some() {
		return Err("Unexpected argument".into());
	}
	if mode == Mode::Preview {
		iced::application(|| Desktop::boot(Mode::Preview), Desktop::update, ui::view)
			.title("Amélie Desktop")
			.window(iced::window::Settings {
				size: Size::new(1160., 740.),
				min_size: Some(Size::new(540., 480.)),
				..Default::default()
			})
			.font(theme::REGULAR_BYTES)
			.font(theme::BOLD_BYTES)
			.theme(Desktop::theme)
			.subscription(Desktop::subscription)
			.run()?;
		return Ok(());
	}
	if env::var_os("WAYLAND_DISPLAY").is_none() {
		return Err("A Wayland session with layer-shell is required".into());
	}
	// Avoid opening multiple keyboard-grabbing overlays on repeated shortcuts.
	let _guard = if mode == Mode::Launcher {
		let runtime =
			PathBuf::from(env::var_os("XDG_RUNTIME_DIR").ok_or("Missing XDG_RUNTIME_DIR")?);
		let file = File::options()
			.create(true)
			.truncate(false)
			.write(true)
			.open(runtime.join("amelie-launcher.lock"))?;
		match file.try_lock() {
			Ok(()) => Some(file),
			Err(std::fs::TryLockError::WouldBlock) => return Ok(()),
			Err(e) => return Err(e.into()),
		}
	} else {
		None
	};
	let panel_channel = command == "smithay-panel";

	let trial = (command == "recent").then(recent::Source::selected);
	let focus_channel =
		trial.is_some() || matches!(command.as_str(), "smithay-focus" | "codex" | "fixture");
	let planner = match command.as_str() {
		"fixture" | "recent" => Some(Planner::Fixture),
		"codex" | "smithay-focus" => Some(Planner::Codex),
		_ => None,
	};
	iced_layershell::application(
		move || {
			let (mut d, t) = Desktop::boot(mode);
			d.panel_channel = panel_channel;
			d.planner = planner;
			d.trial = trial;
			if trial.is_some() {
				d.search(recent::QUERY.into());
			}
			if panel_channel {
				return (d, Task::batch([t, panel_updates()]));
			}
			if focus_channel {
				if let Ok((connection, events)) = proposal::connect() {
					d.connection = Some(connection);
					return (d, Task::batch([t, events]));
				}
				d.planner = None;
			}
			(d, t)
		},
		move || format!("amelie-{command}"),
		Desktop::update,
		ui::view,
	)
	.settings(iced_layershell::Settings {
		layer_settings: settings(mode, output),
		..Default::default()
	})
	.font(theme::REGULAR_BYTES)
	.font(theme::BOLD_BYTES)
	.theme(Desktop::theme)
	.style(|_, _: &Theme| iced::theme::Style {
		background_color: Color::TRANSPARENT,
		text_color: Color::WHITE,
	})
	.subscription(Desktop::subscription)
	.run()?;
	Ok(())
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn suspend_needs_a_capability_from_the_standalone_compositor() {
		let mut panel = Desktop::new(Mode::Panel);
		let _ = panel.update(Msg::SuspendAvailable);
		assert!(!panel.suspend_available);
		panel.panel_channel = true;
		let _ = panel.update(Msg::Suspend);
		assert!(!panel.suspend_available);
		let _ = panel.update(Msg::SuspendAvailable);
		assert!(panel.suspend_available);
	}

	#[test]
	fn only_the_session_panel_can_request_logout() {
		let mut panel = Desktop::new(Mode::Panel);
		let _ = panel.update(Msg::Logout);
		assert!(!panel.confirm_logout);
		panel.panel_channel = true;
		let _ = panel.update(Msg::Logout);
		assert!(panel.confirm_logout);
		let _ = panel.update(Msg::CancelLogout);
		assert!(!panel.confirm_logout);
	}

	#[test]
	fn panel_reserves_only_its_height_and_never_grabs_keys() {
		let s = settings(Mode::Panel, Some("DP-1".into()));
		assert_eq!(s.exclusive_zone, BAR as i32);
		assert_eq!(s.size, Some((0, BAR)));
		assert_eq!(s.keyboard_interactivity, KeyboardInteractivity::None);
		assert!(matches!(s.start_mode,StartMode::TargetScreen(ref name) if name=="DP-1"));
	}

	#[test]
	fn launcher_sits_above_windows_without_rearranging_them() {
		let s = settings(Mode::Launcher, None);
		assert_eq!(s.layer, Layer::Overlay);
		assert_eq!(s.exclusive_zone, -1);
		assert_eq!(s.keyboard_interactivity, KeyboardInteractivity::Exclusive);
	}

	#[test]
	fn catalog_search_and_escape_keep_one_local_selection() {
		let apps: Vec<_> = (0..42)
			.map(|i| catalog::App::sample(&format!("App {i}")))
			.collect();
		let mut d = Desktop::with_apps(
			Mode::Preview,
			apps,
			catalog::Home {
				pins: (0..7).collect(),
				frequent: (7..21).collect(),
			},
		);
		d.motion = Motion::Reduced;
		let _ = d.update(Msg::Focus);
		assert_eq!(d.progress, 1.);
		assert!(d.reveal.is_none());
		let _ = d.update(Msg::Step(1));
		assert_eq!(d.selected, 7);
		let _ = d.update(Msg::Catalog);
		assert_eq!(d.results, (0..42).collect::<Vec<_>>());
		assert_eq!(d.results[d.selected], 7);
		for _ in 0..4 {
			let _ = d.update(Msg::Step(1));
		}
		assert!(d.scroll_y > 0.);
		let _ = d.update(Msg::Close);
		assert!(d.open && !d.catalog);
		assert_eq!(d.results.len(), 21);
		let _ = d.update(Msg::Search("app 3".into()));
		assert_eq!(d.results[0], 3);
		let _ = d.update(Msg::Horizontal(1));
		assert_eq!(d.selected, 0);
		let _ = d.update(Msg::Step(1));
		assert_eq!(d.selected, 1);
		let _ = d.update(Msg::Search("xyz".into()));
		let _ = d.update(Msg::Run);
		assert!(d.open && d.results.is_empty());
		let _ = d.update(Msg::Close);
		assert!(!d.open && d.query.is_empty());
	}
}
