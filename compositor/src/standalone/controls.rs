use smithay::{backend::input::KeyState, input::keyboard::Keycode};
use std::{
	collections::HashMap,
	env, io,
	os::unix::net::UnixDatagram,
	path::{Path, PathBuf},
	sync::{
		Arc, Weak,
		mpsc::{self, Receiver, RecvTimeoutError, SyncSender},
	},
	thread,
	time::{Duration, Instant},
};

mod audio;
mod brightness;

use audio::Audio;
use brightness::Brightness;
type Feedback = (&'static str, Option<u32>);

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
enum Key {
	Audio(Audio),
	Brightness(Brightness),
}

impl Key {
	fn adjust(self) -> io::Result<Feedback> {
		match self {
			Self::Audio(action) => audio::adjust(action),
			Self::Brightness(action) => {
				brightness::adjust(action).map(|(label, level)| (label, Some(level)))
			}
		}
	}

	fn repeats(self) -> bool {
		match self {
			Self::Audio(action) => matches!(action, Audio::Lower | Audio::Raise),
			Self::Brightness(action) => action != Brightness::ToggleKeyboard,
		}
	}

	fn from_code(code: Keycode) -> Option<Self> {
		// Smithay adds the XKB offset to Linux input-event-codes.
		match code.raw().checked_sub(8)? {
			113 => Some(Self::Audio(Audio::Mute)),
			114 => Some(Self::Audio(Audio::Lower)),
			115 => Some(Self::Audio(Audio::Raise)),
			248 => Some(Self::Audio(Audio::MuteMic)),
			224 => Some(Self::Brightness(Brightness::Dim)),
			225 => Some(Self::Brightness(Brightness::Brighten)),
			228 => Some(Self::Brightness(Brightness::ToggleKeyboard)),
			229 => Some(Self::Brightness(Brightness::DimKeyboard)),
			230 => Some(Self::Brightness(Brightness::BrightenKeyboard)),
			_ => None,
		}
	}
}

// A quick tap must survive release, but a seat change invalidates even queued
// presses. Neither cancellation relies on space in the worker queue.
struct Press {
	key: Key,
	seat: Weak<()>,
	held: Weak<()>,
}

pub(super) struct Controls {
	seat: Arc<()>,
	held: HashMap<Key, Arc<()>>,
	tx: SyncSender<Press>,
}

impl Controls {
	pub(super) fn start(display: &str) -> io::Result<Self> {
		let runtime = env::var_os("XDG_RUNTIME_DIR").ok_or(io::ErrorKind::NotFound)?;
		let panel = PathBuf::from(runtime).join(format!("amelie-{display}.feedback"));
		let (controls, rx) = Self::channel();
		thread::Builder::new()
			.name("controls".into())
			.spawn(move || run(rx, &panel, Key::adjust))?;
		Ok(controls)
	}

	fn channel() -> (Self, Receiver<Press>) {
		let (tx, rx) = mpsc::sync_channel(16);
		(
			Self {
				seat: Arc::new(()),
				held: HashMap::new(),
				tx,
			},
			rx,
		)
	}

	pub(super) fn reset(&mut self) {
		self.held.clear();
		self.seat = Arc::new(());
	}

	pub(super) fn input(&mut self, code: Keycode, state: KeyState) -> bool {
		let Some(key) = Key::from_code(code) else {
			return false;
		};
		match state {
			KeyState::Pressed => {
				self.held.entry(key).or_insert_with(|| {
					let held = Arc::new(());
					let _ = self.tx.try_send(Press {
						key,
						seat: Arc::downgrade(&self.seat),
						held: Arc::downgrade(&held),
					});
					held
				});
			}
			KeyState::Released => {
				self.held.remove(&key);
			}
		}
		true
	}
}

const DELAY: Duration = Duration::from_millis(400);
const INTERVAL: Duration = Duration::from_millis(80);

fn feedback(panel: &Path, label: &str, percent: Option<u32>) -> io::Result<()> {
	let socket = UnixDatagram::unbound()?;
	socket.set_nonblocking(true)?;
	let percent = percent.map(|p| p.to_string()).unwrap_or_default();
	socket.send_to(format!("{label}\t{percent}").as_bytes(), panel)?;
	Ok(())
}

fn run(rx: Receiver<Press>, panel: &Path, mut adjust: impl FnMut(Key) -> io::Result<Feedback>) {
	let mut repeats: Vec<(Instant, Press)> = Vec::new();
	loop {
		repeats.retain(|(_, press)| press.held.strong_count() > 0);
		repeats.sort_by_key(|(due, _)| std::cmp::Reverse(*due));
		let next = match repeats.last() {
			Some((due, _)) => rx.recv_timeout(due.saturating_duration_since(Instant::now())),
			None => rx.recv().map_err(Into::into),
		};
		let (press, delay) = match next {
			Ok(press) => (press, DELAY),
			Err(RecvTimeoutError::Disconnected) => return,
			Err(RecvTimeoutError::Timeout) => {
				let (_, press) = repeats.pop().unwrap();
				if press.held.strong_count() == 0 {
					continue;
				}
				(press, INTERVAL)
			}
		};
		if press.seat.strong_count() == 0 {
			continue;
		}
		match adjust(press.key) {
			Ok((label, percent)) => {
				if press.seat.strong_count() > 0 {
					// A restarting panel must not interrupt the hardware keys.
					let _ = feedback(panel, label, percent);
				}
				if press.key.repeats() {
					repeats.push((Instant::now() + delay, press));
				}
			}
			Err(error) => eprintln!("Ovládanie jasu alebo zvuku zlyhalo: {error}"),
		}
	}
}

#[cfg(test)]
mod tests;
