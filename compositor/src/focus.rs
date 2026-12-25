//! Private channel to one compositor-launched Focus.
use super::{Desktop, Server};
use amelie_actions::{Action, ActionError, Dispatcher, Grants, Outcome, WindowId};
use calloop::{Interest, Mode, PostAction, generic::Generic};
use smithay::reexports::wayland_server::Resource;
use std::{
	io::{self, Read, Write},
	os::{fd::OwnedFd, unix::net::UnixStream},
	process::Command,
	time::{Duration, Instant},
};

pub(super) struct Preview {
	pid: u32,
	dispatcher: Dispatcher,
	pending: Option<(Instant, Vec<WindowId>)>,
}

impl Preview {
	pub fn new(pid: u32) -> Self {
		let mut dispatcher = Dispatcher::default();
		dispatcher.set_grants(Grants {
			discover: true,
			titles: true,
			mutate: true,
		});
		Self {
			pid,
			dispatcher,
			pending: None,
		}
	}

	pub fn request(&mut self, desktop: &mut Desktop, choice: u8) -> Result<String, ActionError> {
		let pending = self.pending.take();
		let overlay = desktop.exclusive.clone().ok_or(ActionError::Denied)?;
		let pid = overlay
			.client()
			.and_then(|c| c.get_credentials(&desktop.clients).ok())
			.map(|c| c.pid as u32);
		if pid != Some(self.pid)
			|| !desktop.focused
			|| desktop.seat.get_keyboard().unwrap().is_grabbed()
		{
			return Err(ActionError::Denied);
		}
		if choice == 0 {
			let Outcome::Windows(windows) =
				self.dispatcher
					.agent(Action::ListWindows, None, |a| desktop.execute(a))?
			else {
				return Err(ActionError::Denied);
			};
			let mut targets = Vec::new();
			let mut rows = String::new();
			let mut fixture = include_str!("../../fixtures/activate.tsv")
				.trim()
				.split('\t');
			let label = fixture.nth(1).unwrap();
			for w in windows {
				if !w
					.app_id
					.as_ref()
					.is_some_and(|id| fixture.clone().any(|app| id.eq_ignore_ascii_case(app)))
				{
					continue;
				}
				if targets.len() == u8::MAX as usize {
					return Err(ActionError::Denied);
				}
				targets.push(w.id);
				let title: String = w
					.title
					.unwrap_or_default()
					.chars()
					.filter(|c| !c.is_control())
					.take(100)
					.collect();
				rows.push_str(&format!("{label} · okno {} · {title}\n", targets.len()));
			}
			self.pending = Some((Instant::now() + Duration::from_secs(60), targets));
			return Ok(rows);
		}
		let (expires, targets) = pending.ok_or(ActionError::Denied)?;
		let window = *targets
			.get(usize::from(choice) - 1)
			.ok_or(ActionError::InvalidTargets)?;
		let action = Action::ActivateWindow { window };
		let approval = self.dispatcher.approve(action, expires)?;
		self.dispatcher.agent(action, Some(&approval), |a| {
			if !desktop
				.windows
				.iter()
				.any(|w| w.id == window && w.surface.alive())
			{
				return Err(ActionError::StaleWindow);
			}
			desktop.remove_layer(&overlay);
			desktop.execute(a)
		})?;
		Ok("ok\n".into())
	}
}

pub(super) struct Launcher {
	pub pid: u32,
	channel: UnixStream,
}

impl Desktop {
	pub(super) fn toggle_focus(&mut self) {
		if let Some(launcher) = &self.launcher {
			// End replies only for this launcher. Its exit unmaps the layer.
			if let Err(error) = launcher.channel.shutdown(std::net::Shutdown::Write) {
				eprintln!("Focus sa nepodarilo zavrieť: {error}");
			}
		} else if self.exclusive.is_none() {
			self.launch_focus = !self.launch_focus;
		}
	}
}

impl<B: 'static> Server<B> {
	fn shell_child(&self, mode: &str) -> super::Result<(UnixStream, u32)> {
		let (channel, child) = UnixStream::pair()?;
		channel.set_nonblocking(true)?;
		// Do not pass calloop's blocked signals on to Focus and its children.
		let mut command = Command::new("/usr/bin/env");
		// GDM may omit the directory used by the per-user Codex installer.
		if matches!(mode, "codex" | "smithay-focus")
			&& let Some(home) = std::env::home_dir()
			&& let Some(path) = std::env::var_os("PATH")
		{
			let paths = std::env::split_paths(&path).chain([home.join(".local/bin")]);
			command.env("PATH", std::env::join_paths(paths)?);
		}
		#[cfg(test)]
		let executable =
			std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/debug/amelie-desktop");
		if matches!(mode, "smithay-panel" | "smithay-focus") {
			command.env("ICED_BACKEND", "tiny-skia");
		}
		#[cfg(not(test))]
		let executable = std::env::current_exe()?.with_file_name("amelie-desktop");
		let mut launcher = command
			.arg("--default-signal=INT,TERM,CHLD")
			.arg(executable)
			.arg(mode)
			.env_remove("WAYLAND_SOCKET")
			.env("WAYLAND_DISPLAY", &self.name)
			.stdin(OwnedFd::from(child))
			.spawn()?;
		let pid = launcher.id();
		std::thread::spawn(move || {
			let _ = launcher.wait();
		});
		Ok((channel, pid))
	}
	#[cfg(any(feature = "standalone", test))]
	pub fn launch_panel(&mut self) -> super::Result<()> {
		let (channel, pid) = self.shell_child("smithay-panel")?;
		self.events.handle().insert_source(
			Generic::new(channel, Interest::READ, Mode::Level),
			move |_, source, state| {
				let mut stream: &UnixStream = source;
				let desktop = &mut state.desktop;
				let mut byte = [0];
				match stream.read(&mut byte) {
					Ok(1) => match byte[0] {
						b'F' => desktop.launch_focus = true,
						b'Q' if desktop.focused && desktop.exclusive.is_none() => {
							desktop.quit = true
						}
						_ => {}
					},
					Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
					_ => {
						desktop.panel_pid = None;
						return Ok(PostAction::Remove);
					}
				}
				Ok(PostAction::Continue)
			},
		)?;
		self.state.desktop.panel_pid = Some(pid);
		Ok(())
	}

	pub fn launch_focus(&mut self, mode: &str) -> super::Result<()> {
		let (channel, pid) = self.shell_child(mode)?;
		let control = channel.try_clone()?;
		let mut preview = Preview::new(pid);
		self.events.handle().insert_source(
			Generic::new(channel, Interest::READ, Mode::Level),
			move |_, source, state| {
				let mut stream: &UnixStream = source;
				let mut byte = [0];
				match stream.read(&mut byte) {
					Ok(1) => {}
					Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
						return Ok(PostAction::Continue);
					}
					_ => {
						state.desktop.launcher = None;
						return Ok(PostAction::Remove);
					}
				}
				let mut reply = match preview.request(&mut state.desktop, byte[0]) {
					Ok(rows) => rows,
					Err(ActionError::StaleWindow) => "stale\n".into(),
					Err(ActionError::TimedOut) => "expired\n".into(),
					Err(_) => "denied\n".into(),
				};
				reply.push('\n');
				Ok(if stream.write_all(reply.as_bytes()).is_ok() {
					PostAction::Continue
				} else {
					state.desktop.launcher = None;
					PostAction::Remove
				})
			},
		)?;
		self.state.desktop.launcher = Some(Launcher {
			pid,
			channel: control,
		});
		Ok(())
	}
}
