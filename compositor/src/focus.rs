//! Private channel to one compositor-launched Focus in the nested trial.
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

impl<B: 'static> Server<B> {
	pub fn launch_focus(&self, mode: &str) -> super::Result<()> {
		let (channel, child) = UnixStream::pair()?;
		channel.set_nonblocking(true)?;
		let mut launcher = Command::new(std::env::current_exe()?.with_file_name("amelie-desktop"))
			.arg(mode)
			.env_remove("WAYLAND_SOCKET")
			.env("WAYLAND_DISPLAY", &self.name)
			.stdin(OwnedFd::from(child))
			.spawn()?;
		let mut preview = Preview::new(launcher.id());
		std::thread::spawn(move || {
			let _ = launcher.wait();
		});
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
					_ => return Ok(PostAction::Remove),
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
					PostAction::Remove
				})
			},
		)?;
		Ok(())
	}
}
