mod provider;
use provider::{Intent, Plan, Planner};
mod proposal;
use proposal::{Proposal, Reply};
mod catalog;
mod feedback;
mod palette;
mod session;
mod snapshot;
use session::Action;
mod ui;
mod windows;

use chrono::{DateTime, Local};
use iced::{
	Color, Event, Size, Subscription, Task, Theme,
	keyboard::{self, Key, key::Named},
	time,
	widget::operation,
};
use iced_layershell::{
	reexport::{Anchor, KeyboardInteractivity, Layer},
	settings::{LayerShellSettings, StartMode},
};
use std::{env, error::Error, fs::File, path::PathBuf, process::Command, time::Duration};

const PAGE: usize = 7;
const BAR: u32 = 42;

#[derive(Clone, Copy, PartialEq)]
enum Mode {
	Preview,
	Panel,
	Launcher,
	Windows,
}

#[iced_layershell::to_layer_message]
#[derive(Clone, Debug)]
enum Msg {
	Ask,
	Proposed(u64, Plan),
	Planned(Option<Reply>),
	Tick,
	Sample,
	Fade,
	Toggle,
	ShowWindows,
	Focus,
	Animate,
	Close,
	DismissFocus,
	Search(String),
	Step(isize),
	Horizontal(isize),
	Wheel(f32),
	Page(isize),
	Shortcut(usize),
	Select(usize),
	Session(Action),
	CancelSession,
	SessionDone(Result<(), &'static str>),
	Run,
	Volume(Option<String>),
	Feedback(Option<feedback::Notice>),
	Mute,
}

struct Desktop {
	smithay: bool,
	planner: Option<Planner>,
	generation: u64,
	waiting: bool,
	proposal: Proposal,
	palette: palette::Palette,
	mode: Mode,
	open: bool,
	reveal: Option<std::time::Instant>,
	progress: f32,
	slide: Option<(std::time::Instant, f32)>,
	offset: f32,
	wheel: f32,
	now: DateTime<Local>,
	volume: Option<String>,
	feedback: Option<feedback::Notice>,
	windows: Vec<windows::Window>,
	apps: Vec<catalog::App>,
	results: Vec<usize>,
	selected: usize,
	query: String,
	error: Option<String>,
	confirm: Option<Action>,
	busy: bool,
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

fn read_volume() -> Option<String> {
	let output = Command::new("wpctl")
		.args(["get-volume", "@DEFAULT_AUDIO_SINK@"])
		.env("LC_ALL", "C")
		.output()
		.ok()?;
	if !output.status.success() {
		return None;
	}
	let raw = String::from_utf8_lossy(&output.stdout);
	if raw.contains("[MUTED]") {
		return Some("Stíšené".into());
	}
	let volume = raw.split_whitespace().nth(1)?.parse::<f32>().ok()?;
	Some(format!("{:.0} %", volume * 100.))
}

fn sound_task(toggle: bool) -> Task<Msg> {
	Task::perform(
		async move {
			if toggle {
				let _ = Command::new("wpctl")
					.args(["set-mute", "@DEFAULT_AUDIO_SINK@", "toggle"])
					.status();
			}
			read_volume()
		},
		Msg::Volume,
	)
}

// One slot per app, even when the search returns fewer than seven results.
fn slots(count: usize, selected: usize) -> impl Iterator<Item = (isize, usize)> {
	let len = count.min(PAGE) as isize;
	let first = -(len / 2);
	(first..first + len).map(move |pos| {
		(
			pos,
			(selected as isize + pos).rem_euclid(count as isize) as usize,
		)
	})
}

impl Desktop {
	fn window_page(&self) -> std::ops::Range<usize> {
		let first = self.selected / PAGE * PAGE;
		first..(first + PAGE).min(self.windows.len())
	}

	fn new(mode: Mode) -> Self {
		let apps = if matches!(mode, Mode::Panel | Mode::Windows) {
			vec![]
		} else {
			catalog::installed()
		};
		Self {
			mode,
			smithay: false,
			planner: None,
			generation: 0,
			waiting: false,
			proposal: Proposal::Idle,
			palette: palette::Palette::new(mode == Mode::Preview),
			open: mode != Mode::Panel,
			reveal: None,
			progress: 1.,
			slide: None,
			offset: 0.,
			wheel: 0.,
			now: Local::now(),
			volume: None,
			feedback: None,
			results: (0..apps.len()).collect(),
			windows: vec![],
			apps,
			selected: 0,
			query: String::new(),
			error: None,
			confirm: None,
			busy: false,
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
			Task::batch([sound_task(false), Task::stream(rx).map(Msg::Feedback)])
		} else if mode == Mode::Windows {
			if let Some(rows) = windows::list() {
				desktop.results = (0..rows.len()).collect();
				desktop.windows = rows;
			} else {
				desktop.error = Some("Okná sa nepodarilo načítať.".into());
			}
			Task::none()
		} else {
			desktop.update(Msg::Focus)
		};
		(desktop, task)
	}

	fn search(&mut self, query: String) {
		self.proposal = Proposal::Idle;
		self.results = catalog::search(&self.apps, &query);
		self.confirm = None;
		self.query = query;
		self.offset = 0.;
		self.slide = None;
		self.wheel = 0.;
		self.selected = 0;
		self.error = None;
	}

	fn close(&mut self) -> Task<Msg> {
		if matches!(self.mode, Mode::Launcher | Mode::Windows) {
			return iced::exit();
		}
		self.open = false;
		self.search(String::new());
		Task::none()
	}

	fn advance_slide(&mut self, seconds: f32, from: f32) {
		let t = (seconds / 0.22).clamp(0., 1.);
		self.offset = from * (1. - t).powi(3);
		if t == 1. {
			self.slide = None;
		}
	}
	fn update(&mut self, msg: Msg) -> Task<Msg> {
		if self.busy && !matches!(msg, Msg::SessionDone(_)) {
			return Task::none();
		}
		match msg {
			Msg::DismissFocus => return iced::exit(),
			Msg::Proposed(id, plan) => {
				if id == self.generation && matches!(self.proposal, Proposal::Planning { .. }) {
					self.proposal = Proposal::Idle;
					match plan {
						Ok(Intent::ActivateFirefox) => return self.request(0),
						Err(message) => self.error = Some(message.into()),
					}
				}
			}
			Msg::Planned(reply) => {
				self.waiting = false;
				let current = std::mem::take(&mut self.proposal);
				match reply {
					None => {
						self.planner = None;
						if matches!(current, Proposal::Loading | Proposal::Sending) {
							self.error = Some(
								"Odpoveď neprišla. Vyhľadávanie aplikácií funguje ďalej.".into(),
							);
						}
					}
					Some(Reply::Activated) if matches!(current, Proposal::Sending) => {
						return self.close();
					}
					Some(Reply::Error(message)) if !matches!(current, Proposal::Idle) => {
						self.error = Some(message.into())
					}
					Some(Reply::Choices(mut rows)) if matches!(current, Proposal::Loading) => {
						self.proposal = if rows.len() == 1 {
							Proposal::Review(rows.remove(0), 1)
						} else {
							Proposal::Choose(rows, 0)
						};
					}
					_ => {}
				}
			}
			_ if matches!(self.proposal, Proposal::Sending) => {}
			Msg::Close if !matches!(self.proposal, Proposal::Idle) => {
				self.proposal = Proposal::Idle
			}
			Msg::Step(n) if let Proposal::Choose(rows, i) = &mut self.proposal => {
				*i = (*i as isize + n).rem_euclid(rows.len() as isize) as usize
			}
			Msg::Run if matches!(self.proposal, Proposal::Share) => {
				return self.plan(Planner::Codex);
			}
			Msg::Run if let Proposal::Choose(rows, i) = &self.proposal => {
				self.proposal = Proposal::Review(rows[*i].clone(), (*i + 1) as u8)
			}
			Msg::Run if let Proposal::Review(_, choice) = self.proposal => {
				return self.request(choice);
			}
			Msg::Ask
				if self.open
					&& !self.waiting
					&& self.mode != Mode::Windows
					&& self.confirm.is_none()
					&& matches!(self.proposal, Proposal::Idle) =>
			{
				return self.ask();
			}
			Msg::Run | Msg::Select(_) | Msg::Shortcut(_) | Msg::Session(_)
				if !matches!(self.proposal, Proposal::Idle) => {}
			Msg::CancelSession => self.confirm = None,
			Msg::Session(Action::Logout) if self.smithay && self.mode == Mode::Panel => {
				if self.confirm == Some(Action::Logout) {
					self.confirm = None;
					panel_request(b'Q');
				} else {
					self.confirm = Some(Action::Logout);
				}
			}
			Msg::Session(_) if self.smithay => {}
			Msg::Session(action) if self.open => {
				self.error = None;
				if self.mode != Mode::Launcher {
					self.error = Some("V náhľade sú systémové akcie vypnuté.".into());
				} else if matches!(action, Action::Logout | Action::PowerOff)
					&& self.confirm != Some(action)
				{
					self.confirm = Some(action);
				} else {
					self.confirm = None;
					self.busy = true;
					return Task::perform(async move { action.run() }, Msg::SessionDone);
				}
			}
			Msg::SessionDone(result) => {
				self.busy = false;
				match result {
					Ok(()) => return self.close(),
					Err(error) => self.error = Some(error.into()),
				}
			}
			Msg::Sample => self.palette.refresh(),
			Msg::Fade => self.palette.advance(),
			Msg::Tick => {
				self.now = Local::now();
				if self.mode == Mode::Panel {
					return sound_task(false);
				}
			}
			Msg::Volume(v) => self.volume = v,
			Msg::Feedback(notice) => {
				if let Some(value) = &notice {
					match value.label.as_str() {
						"Hlasitosť" => self.volume = value.percent.map(|p| format!("{p} %")),
						"Stíšené" => self.volume = Some(value.label.clone()),
						_ => {}
					}
				}
				self.feedback = notice;
			}
			Msg::Mute => return sound_task(true),
			Msg::Toggle if self.smithay && self.mode == Mode::Panel => {
				self.confirm = None;
				panel_request(b'F');
			}
			Msg::ShowWindows if self.smithay => {}
			Msg::Toggle | Msg::ShowWindows if self.mode == Mode::Panel => {
				let command = match msg {
					Msg::ShowWindows => "windows",
					_ => "launcher",
				};
				match env::current_exe().and_then(|exe| Command::new(exe).arg(command).spawn()) {
					Ok(mut child) => {
						std::thread::spawn(move || {
							let _ = child.wait();
						});
					}
					Err(e) => eprintln!("{command}: {e}"),
				}
			}
			Msg::Focus if self.mode != Mode::Windows => {
				self.reveal = Some(std::time::Instant::now());
				self.progress = 0.;
				return operation::focus("query");
			}
			Msg::Animate => {
				if let Some((start, from)) = self.slide {
					self.advance_slide(start.elapsed().as_secs_f32(), from);
				}

				if let Some(start) = self.reveal {
					let t = (start.elapsed().as_secs_f32() / 0.18).min(1.);
					self.progress = 1. - (1. - t).powi(3);
					if t >= 1. {
						self.reveal = None;
					}
				}
			}
			Msg::Close => return self.close(),
			Msg::Toggle if self.open => return self.close(),
			Msg::Toggle => {
				self.open = true;
				return self.update(Msg::Focus);
			}
			Msg::Search(query) => self.search(query),
			Msg::Wheel(pixels) => {
				self.wheel += pixels;
				if self.wheel.abs() >= 36. {
					let step = self.wheel.signum() as isize;
					self.wheel = 0.;
					return self.update(Msg::Step(step));
				}
			}
			Msg::Horizontal(n) if self.query.is_empty() => return self.update(Msg::Step(n)),
			Msg::Step(n) if self.results.len() > 1 => {
				self.offset = (self.offset + n as f32).clamp(-1.5, 1.5);
				self.slide = Some((std::time::Instant::now(), self.offset));
				self.selected =
					(self.selected as isize + n).rem_euclid(self.results.len() as isize) as usize;
				self.error = None;
			}
			Msg::Page(delta) if !self.results.is_empty() => {
				self.selected = (self.selected as isize + delta * PAGE as isize)
					.rem_euclid(self.results.len() as isize)
					as usize;
				self.error = None;
				self.slide = None;
				self.offset = 0.;
			}
			Msg::Shortcut(slot) if self.mode == Mode::Windows => {
				if let Some(index) = self.window_page().nth(slot) {
					return self.update(Msg::Select(index));
				}
			}
			Msg::Shortcut(slot) if slot < PAGE => {
				if let Some((_, index)) = slots(self.results.len(), self.selected).nth(slot) {
					return self.update(Msg::Select(index));
				}
			}
			Msg::Select(i) => {
				self.selected = i;
				return self.update(Msg::Run);
			}
			Msg::Run if self.mode == Mode::Windows => {
				if let Some(window) = self.windows.get(self.selected) {
					if window.focus() {
						return self.close();
					}
					self.error = Some("Okno sa nepodarilo aktivovať.".into());
				}
			}
			Msg::Run if self.open && self.confirm.is_none() => {
				if let Some(&app) = self.results.get(self.selected) {
					match self.apps[app].launch() {
						Ok(()) => return self.close(),
						Err(e) => self.error = Some(e),
					}
				}
			}
			_ => {}
		}
		Task::none()
	}

	fn subscription(&self) -> Subscription<Msg> {
		let clock = match self.mode {
			Mode::Launcher | Mode::Windows => Subscription::none(),
			_ => time::every(Duration::from_secs(3)).map(|_| Msg::Tick),
		};
		let keys = if self.open {
			iced::event::listen_with(|event, _, _| match event {
				Event::Window(iced::window::Event::Opened { .. }) => Some(Msg::Focus),
				Event::Keyboard(keyboard::Event::KeyPressed {
					key: Key::Named(key),
					modifiers,
					repeat,
					..
				}) => match key {
					Named::Escape => Some(Msg::Close),
					Named::ArrowLeft => Some(Msg::Horizontal(-1)),
					Named::ArrowRight => Some(Msg::Horizontal(1)),
					Named::ArrowUp => Some(Msg::Step(-1)),
					Named::ArrowDown => Some(Msg::Step(1)),
					Named::Enter if repeat => None,
					Named::Enter if modifiers.control() => Some(Msg::Ask),
					Named::Enter => Some(Msg::Run),
					Named::PageDown => Some(Msg::Page(1)),
					Named::PageUp => Some(Msg::Page(-1)),
					Named::F1 => Some(Msg::Shortcut(0)),
					Named::F2 => Some(Msg::Shortcut(1)),
					Named::F3 => Some(Msg::Shortcut(2)),
					Named::F4 => Some(Msg::Shortcut(3)),
					Named::F5 => Some(Msg::Shortcut(4)),
					Named::F6 => Some(Msg::Shortcut(5)),
					Named::F7 => Some(Msg::Shortcut(6)),
					_ => None,
				},
				_ => None,
			})
		} else {
			Subscription::none()
		};
		let motion = if self.reveal.is_some() || self.slide.is_some() {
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
		Subscription::batch([clock, keys, motion, sample, fade])
	}
}

// Observe the compositor closing its end without consuming proposal replies.
fn focus_dismissal() -> Task<Msg> {
	use rustix::event::{PollFd, PollFlags, poll};
	let (tx, rx) = futures::channel::oneshot::channel();
	std::thread::spawn(move || {
		let stdin = std::io::stdin();
		let mut fds = [PollFd::new(&stdin, PollFlags::RDHUP)];
		while poll(&mut fds, None) == Err(rustix::io::Errno::INTR) {}
		let _ = tx.send(());
	});
	Task::perform(rx, |_| Msg::DismissFocus)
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
		"feedback" => {
			let label = args.next().ok_or("Missing feedback label")?;
			feedback::send(&label, &args.next().unwrap_or_default())?;
			return Ok(());
		}
		"lock" if args.next().is_none() => return Action::Lock.run().map_err(Into::into),
		"launcher" | "fixture" | "codex" | "smithay-focus" => Mode::Launcher,
		"windows" => Mode::Windows,
		"snapshot" => return snapshot::save(args.next().ok_or("Missing output PNG path")?),
		"--help" | "-h" => {
			println!(
				"amelie-desktop [preview | panel [OUTPUT] | launcher | windows | lock | snapshot FILE.png]"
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
				min_size: Some(Size::new(540., 580.)),
				..Default::default()
			})
			.theme(|_: &Desktop| Theme::Dark)
			.subscription(Desktop::subscription)
			.run()?;
		return Ok(());
	}
	if env::var_os("WAYLAND_DISPLAY").is_none() {
		return Err("A Wayland session with layer-shell is required".into());
	}
	// Avoid opening multiple keyboard-grabbing overlays on repeated shortcuts.
	let _guard = if matches!(mode, Mode::Launcher | Mode::Windows) {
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
	let smithay = matches!(command.as_str(), "smithay-focus" | "smithay-panel");
	let planner = match command.as_str() {
		"fixture" => Some(Planner::Fixture),
		"codex" | "smithay-focus" => Some(Planner::Codex),
		_ => None,
	};
	iced_layershell::application(
		move || {
			let (mut d, t) = Desktop::boot(mode);
			d.smithay = smithay;
			d.planner = planner;
			if smithay && mode == Mode::Launcher {
				return (d, Task::batch([t, focus_dismissal()]));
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
	fn session_actions_guard_preview_and_confirm_destructive_choices() {
		let mut d = Desktop::new(Mode::Panel);
		d.open = true;
		d.mode = Mode::Preview;
		let _ = d.update(Msg::Session(Action::Lock));
		assert!(d.error.is_some() && !d.busy);
		d.mode = Mode::Launcher;
		for choice in [Action::Logout, Action::PowerOff] {
			let _ = d.update(Msg::Session(choice));
			assert_eq!(d.confirm, Some(choice));
			assert!(!d.busy);
			let _ = d.update(Msg::CancelSession);
			assert_eq!(d.confirm, None);
		}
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
	fn carousel_wraps_and_does_not_duplicate_search_results() {
		assert_eq!(slots(0, 0).count(), 0);
		assert_eq!(slots(3, 0).collect::<Vec<_>>(), [(-1, 2), (0, 0), (1, 1)]);
		for count in 1..=15 {
			for selected in 0..count {
				let ring = slots(count, selected).collect::<Vec<_>>();
				assert_eq!(ring.len(), PAGE.min(count));
				assert!(ring.contains(&(0, selected)));
				assert_eq!(
					ring.iter()
						.map(|(_, i)| i)
						.collect::<std::collections::HashSet<_>>()
						.len(),
					ring.len()
				);
			}
		}
	}
	#[test]
	fn navigation_keeps_the_caret_free_and_settles_after_reversing() {
		let mut d = Desktop::new(Mode::Panel);
		d.results = (0..12).collect();
		let _ = d.update(Msg::Horizontal(-1));
		assert_eq!(d.selected, 11);
		let _ = d.update(Msg::Wheel(40.));
		assert_eq!(d.selected, 0);
		d.advance_slide(0.23, 1.);
		assert_eq!(d.offset, 0.);
		assert!(d.slide.is_none());
		d.query = "abc".into();
		let _ = d.update(Msg::Horizontal(1));
		assert_eq!(d.selected, 0);
		let _ = d.update(Msg::Page(1));
		assert_eq!(d.selected, 7);
		let _ = d.update(Msg::Shortcut(3));
		assert_eq!(d.selected, 7);
	}
	#[test]
	fn selection_wraps_and_empty_search_is_safe() {
		let mut desktop = Desktop::new(Mode::Panel);
		desktop.open = true;
		desktop.results = (0..8).collect();
		let _ = desktop.update(Msg::Step(-1));
		assert_eq!(desktop.selected, 7);
		let _ = desktop.update(Msg::Step(1));
		assert_eq!(desktop.selected, 0);
		let _ = desktop.update(Msg::Search("empty".into()));
		let _ = desktop.update(Msg::Step(1));
		let _ = desktop.update(Msg::Run);
		assert!(desktop.open);
		assert_eq!(desktop.selected, 0);
		let _ = desktop.update(Msg::Close);
		assert!(desktop.query.is_empty() && !desktop.open);
	}
}
