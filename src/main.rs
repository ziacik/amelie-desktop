mod catalog;
mod snapshot;
mod ui;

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

const PAGE: usize = 6;
const BAR: u32 = 42;

#[derive(Clone, Copy, PartialEq)]
enum Mode {
	Preview,
	Panel,
	Launcher,
}

#[iced_layershell::to_layer_message]
#[derive(Clone, Debug)]
enum Msg {
	Tick,
	Toggle,
	Focus,
	Close,
	Search(String),
	Step(isize),
	Select(usize),
	Run,
	Volume(Option<String>),
	Mute,
}

struct Desktop {
	mode: Mode,
	open: bool,
	now: DateTime<Local>,
	volume: Option<String>,
	apps: Vec<catalog::App>,
	results: Vec<usize>,
	selected: usize,
	query: String,
	error: Option<String>,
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

impl Desktop {
	fn new(mode: Mode) -> Self {
		let apps = if mode == Mode::Panel {
			vec![]
		} else {
			catalog::installed()
		};
		Self {
			mode,
			open: mode != Mode::Panel,
			now: Local::now(),
			volume: None,
			results: (0..apps.len()).collect(),
			apps,
			selected: 0,
			query: String::new(),
			error: None,
		}
	}

	fn boot(mode: Mode) -> (Self, Task<Msg>) {
		let task = if mode == Mode::Panel {
			sound_task(false)
		} else {
			operation::focus("query")
		};
		(Self::new(mode), task)
	}

	fn search(&mut self, query: String) {
		self.results = catalog::search(&self.apps, &query);
		self.query = query;
		self.selected = 0;
		self.error = None;
	}

	fn close(&mut self) -> Task<Msg> {
		if self.mode == Mode::Launcher {
			return iced::exit();
		}
		self.open = false;
		self.search(String::new());
		Task::none()
	}

	fn update(&mut self, msg: Msg) -> Task<Msg> {
		match msg {
			Msg::Tick => {
				self.now = Local::now();
				if self.mode == Mode::Panel {
					return sound_task(false);
				}
			}
			Msg::Volume(v) => self.volume = v,
			Msg::Mute => return sound_task(true),
			Msg::Toggle if self.mode == Mode::Panel => {
				match env::current_exe().and_then(|exe| Command::new(exe).arg("launcher").spawn()) {
					Ok(mut child) => {
						std::thread::spawn(move || {
							let _ = child.wait();
						});
					}
					Err(e) => eprintln!("launcher: {e}"),
				}
			}
			Msg::Focus => return operation::focus("query"),
			Msg::Close => return self.close(),
			Msg::Toggle if self.open => return self.close(),
			Msg::Toggle => {
				self.open = true;
				return operation::focus("query");
			}
			Msg::Search(query) => self.search(query),
			Msg::Step(n) if !self.results.is_empty() => {
				self.selected =
					(self.selected as isize + n).rem_euclid(self.results.len() as isize) as usize;
				self.error = None;
			}
			Msg::Select(i) => {
				self.selected = i;
				return self.update(Msg::Run);
			}
			Msg::Run if self.open => {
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
			Mode::Launcher => Subscription::none(),
			_ => time::every(Duration::from_secs(3)).map(|_| Msg::Tick),
		};
		let keys = if self.open {
			iced::event::listen_with(|event, _, _| match event {
				Event::Window(iced::window::Event::Opened { .. }) => Some(Msg::Focus),
				Event::Keyboard(keyboard::Event::KeyPressed {
					key: Key::Named(key),
					..
				}) => match key {
					Named::Escape => Some(Msg::Close),
					Named::ArrowUp => Some(Msg::Step(-1)),
					Named::ArrowDown => Some(Msg::Step(1)),
					Named::Enter => Some(Msg::Run),
					_ => None,
				},
				_ => None,
			})
		} else {
			Subscription::none()
		};
		Subscription::batch([clock, keys])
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
		"panel" => Mode::Panel,
		"launcher" => Mode::Launcher,
		"snapshot" => return snapshot::save(args.next().ok_or("Missing output PNG path")?),
		"--help" | "-h" => {
			println!("amelie-desktop [preview | panel [OUTPUT] | launcher | snapshot FILE.png]");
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
	iced_layershell::application(
		move || Desktop::boot(mode),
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
