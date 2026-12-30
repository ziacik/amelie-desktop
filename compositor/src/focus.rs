//! Private channel to one compositor-launched Focus.
use super::{
	Desktop, Mapped, Server,
	geometry::{Position, Rect},
};
use std::{
	io::Write,
	os::{fd::OwnedFd, unix::net::UnixStream},
	process::Command,
};

mod preview;
use amelie_actions::ActionError;
use amelie_desktop::focus::{Event, Reply, Request, Thumbnail, Window, receive, send};
pub(super) use preview::Preview;
use std::sync::mpsc;

pub(super) struct Launcher {
	pub pid: u32,
	channel: UnixStream,
	preview: Preview,
	outgoing: mpsc::SyncSender<Event>,
	dirty: bool,
	last: Option<Vec<Window>>,
	pub thumbnails: Vec<Thumbnail>,
	cancelled: bool,
}

impl Launcher {
	fn cancel(&mut self) {
		self.cancelled = true;
		self.preview.cancel();
		self.thumbnails.clear();
		let _ = self.channel.shutdown(std::net::Shutdown::Both);
	}

	fn request(&mut self, desktop: &mut Desktop, request: Request) {
		if self.cancelled {
			return;
		}
		if request == Request::Cancel {
			self.preview.dismiss();
			return;
		}
		if let Request::Thumbnails(slots) = request {
			if self.preview.overlay(desktop).is_ok() {
				self.thumbnails = slots;
				desktop.redraw = true;
			}
			return;
		}
		let reply = match self.preview.request(desktop, request) {
			Ok(reply) => reply,
			Err(ActionError::StaleWindow) => Reply::Stale,
			Err(ActionError::Unconfirmed) => Reply::Unconfirmed,
			Err(ActionError::InvalidTargets) => Reply::InvalidTargets,
			Err(ActionError::StaleOutput) => Reply::MissingOutput,
			Err(ActionError::Minimized) => Reply::Minimized,
			Err(ActionError::Fullscreen) => Reply::Fullscreen,
			Err(ActionError::TimedOut) => Reply::Expired,
			Err(ActionError::NoMatch) => Reply::NoMatch,
			Err(_) => Reply::Denied,
		};
		if self.outgoing.try_send(Event::Reply(reply)).is_err() {
			self.cancel();
		}
	}
}

impl Desktop {
	/// Recheck ownership, privacy and clipping at draw and frame-callback time.
	pub fn focus_cards(&self, viewport: Rect, mut visit: impl FnMut(&Mapped, Rect, Rect)) {
		let Some(launcher) = self.launcher.as_ref().filter(|l| !l.thumbnails.is_empty()) else {
			return;
		};
		let Ok(root) = launcher.preview.overlay(self) else {
			return;
		};
		let Some(screen) = self
			.layer_targets
			.get(&root)
			.and_then(|id| self.screen(*id))
			.filter(|s| s.rect.overlaps(viewport))
		else {
			return;
		};
		let origin = screen.rect.loc - viewport.loc;
		let size = screen.rect.size;
		for slot in &launcher.thumbnails {
			let Ok(id) = launcher.preview.resolve(slot.handle) else {
				continue;
			};
			if !(1..=size.w).contains(&slot.width)
				|| !(1..=size.h).contains(&slot.height)
				|| !(0..=size.w - slot.width).contains(&slot.x)
				|| !(-slot.height..size.h).contains(&slot.y)
				|| !(0..size.h).contains(&slot.clip_top)
				|| !(slot.clip_top..=size.h).contains(&slot.clip_bottom)
			{
				continue;
			}
			let target = Rect::new(
				origin + Position::from((slot.x, slot.y)),
				(slot.width, slot.height).into(),
			);
			let clip = Rect::new(
				origin + Position::from((0, slot.clip_top)),
				(size.w, slot.clip_bottom - slot.clip_top).into(),
			);
			if target.overlaps(clip)
				&& let Some(window) = self.preview_window(id)
			{
				visit(window, target, clip);
			}
		}
	}

	/// Group updates are one byte (0 or 1). A title is a bounded UTF-8 line
	/// prefixed with T. Client control characters never enter the protocol.
	pub fn publish_title(&mut self) {
		// Layout, title and app ID changes can affect any search result.
		if let Some(launcher) = &mut self.launcher {
			launcher.dirty = true;
		}
		let Some(mut channel) = self.panel_channel.as_ref() else {
			return;
		};
		let title = self
			.front_to_back()
			.next()
			.map(super::Mapped::label)
			.unwrap_or_default();
		if self.panel_title != title && channel.write_all(format!("T{title}\n").as_bytes()).is_ok()
		{
			self.panel_title = title;
		}
	}

	// Publish at most once per event-loop dispatch, after keyboard focus settles.
	pub fn publish_windows(&mut self) {
		let Some(mut launcher) = self.launcher.take() else {
			return;
		};
		if !launcher.cancelled
			&& std::mem::take(&mut launcher.dirty)
			&& let Ok(windows) = launcher.preview.windows(self)
			&& launcher.last.as_ref() != Some(&windows)
		{
			match launcher.outgoing.try_send(Event::Windows(windows.clone())) {
				Ok(()) => launcher.last = Some(windows),
				Err(mpsc::TrySendError::Full(_)) => launcher.dirty = true,
				Err(mpsc::TrySendError::Disconnected(_)) => launcher.cancel(),
			}
		}
		self.launcher = Some(launcher);
	}

	pub(super) fn cancel_focus(&mut self) {
		if let Some(launcher) = &mut self.launcher {
			launcher.cancel();
			self.redraw = true;
		}
	}

	pub(super) fn toggle_focus(&mut self) {
		if self.launcher.is_some() {
			self.cancel_focus();
		} else if self.exclusive.is_none() {
			self.launch_focus = !self.launch_focus;
		}
	}
}

impl<B: 'static> Server<B> {
	fn shell_child(&self, mode: &str) -> super::Result<(UnixStream, u32)> {
		let (channel, child) = UnixStream::pair()?;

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
			// Softbuffer uses opaque XRGB on Wayland. Prefer alpha for the floating panel and Focus.
			command.env("ICED_BACKEND", "wgpu,tiny-skia");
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
		use calloop::{Interest, Mode, PostAction, generic::Generic};
		use std::io::{self, Read};
		#[cfg(feature = "standalone")]
		if self.state.desktop.volume.is_none() {
			self.state.desktop.volume = Some(crate::volume::Volume::start(&self.events.handle())?);
		}
		let (channel, pid) = self.shell_child("smithay-panel")?;
		channel.set_nonblocking(true)?;
		let output = channel.try_clone()?;
		self.events.handle().insert_source(
			Generic::new(channel, Interest::READ, Mode::Level),
			move |_, source, state| {
				let mut stream: &UnixStream = source;
				let desktop = &mut state.desktop;
				let mut byte = [0];
				match stream.read(&mut byte) {
					Ok(1) if desktop.locked() || (desktop.authorizing() && byte[0] != b'L') => {}
					Ok(1) => match byte[0] {
						b'K' if desktop.focused && desktop.drag.is_none() => {
							desktop.switch_layout()
						}
						b'L' => desktop.request_lock(),
						#[cfg(feature = "standalone")]
						b'S' => desktop.request_suspend(),
						#[cfg(feature = "standalone")]
						b if !b.is_ascii_uppercase() => {
							if let Some(cue) = amelie_desktop::volume::Cue::decode(b) {
								desktop.show_volume(cue)
							}
						}
						b'F' => desktop.launch_focus = true,
						b'Q' if desktop.focused && desktop.exclusive.is_none() => {
							desktop.quit = true
						}
						_ => {}
					},
					Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
					_ => {
						desktop.panel_pid = None;
						desktop.panel_channel = None;
						desktop.panel_title.clear();
						return Ok(PostAction::Remove);
					}
				}
				Ok(PostAction::Continue)
			},
		)?;
		self.state.desktop.panel_pid = Some(pid);
		self.state.desktop.panel_channel = Some(output);
		#[cfg(feature = "standalone")]
		if self.state.desktop.suspend_events.is_some()
			&& let Some(channel) = &mut self.state.desktop.panel_channel
		{
			channel.write_all(b"S")?;
		}
		self.state.desktop.publish_layout();
		self.state.desktop.publish_title();
		Ok(())
	}

	pub fn launch_focus(&mut self, mode: &str) -> super::Result<()> {
		let (channel, pid) = self.shell_child(mode)?;
		self.attach_focus(channel, pid)
	}

	fn attach_focus(&mut self, channel: UnixStream, pid: u32) -> super::Result<()> {
		// Keep framing, reads and backpressure off the compositor thread.
		let mut input = channel.try_clone()?;
		let mut output = channel.try_clone()?;
		let (tx, requests) = calloop::channel::sync_channel(16);
		let (outgoing, rx) = mpsc::sync_channel::<Event>(8);
		self.events
			.handle()
			.insert_source(requests, move |event, _, state| {
				let desktop = &mut state.desktop;
				if let Some(mut launcher) = desktop.launcher.take() {
					if let calloop::channel::Event::Msg(request) = event {
						launcher.request(desktop, request);
						desktop.launcher = Some(launcher);
					} else {
						desktop.redraw = true;
					}
				}
			})?;
		std::thread::spawn(move || {
			while let Ok(request) = receive(&mut input) {
				if tx.send(request).is_err() {
					break;
				}
			}
		});
		std::thread::spawn(move || {
			for event in rx {
				if send(&mut output, &event).is_err() {
					break;
				}
			}
			let _ = output.shutdown(std::net::Shutdown::Both);
		});
		self.state.desktop.launcher = Some(Launcher {
			pid,
			channel,
			preview: Preview::new(pid),
			outgoing,
			dirty: true,
			last: None,
			thumbnails: Vec::new(),
			cancelled: false,
		});
		Ok(())
	}
}

#[cfg(test)]
mod tests;

#[test]
fn locking_discards_pending_focus_requests_and_closes_the_channel() {
	use smithay::reexports::wayland_server::Display;
	use std::io::Read;
	let display = Display::<Desktop>::new().unwrap();
	let mut d = super::new_desktop(display.handle()).unwrap();
	d.focus_mode = Some("smithay-focus");
	let (channel, mut peer) = UnixStream::pair().unwrap();
	use std::time::{Duration, Instant};
	let mut preview = Preview::new(1);
	preview.pending = Some((
		Instant::now() + Duration::from_secs(60),
		vec![preview::Candidate::Single(
			amelie_actions::Action::ActivateWindow {
				window: d.ids.window(),
			},
		)],
	));
	d.launcher = Some(Launcher {
		pid: 1,
		channel,
		preview,
		outgoing: mpsc::sync_channel(1).0,
		dirty: false,
		last: None,
		thumbnails: Vec::new(),
		cancelled: false,
	});
	d.request_lock();
	let mut launcher = d.launcher.take().unwrap();
	assert!(launcher.preview.pending.is_none());
	assert_eq!(
		launcher.preview.request(&mut d, Request::Confirm(1)),
		Err(ActionError::Denied)
	);
	assert_eq!(peer.read(&mut [0]).unwrap(), 0);
}
