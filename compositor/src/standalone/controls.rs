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

mod brightness;

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
enum Key {
	Dim,
	Brighten,
	ToggleKeyboard,
	DimKeyboard,
	BrightenKeyboard,
}

impl Key {
	fn from_code(code: Keycode) -> Option<Self> {
		// Smithay adds the XKB offset to Linux input-event-codes.
		match code.raw().checked_sub(8)? {
			224 => Some(Self::Dim),
			225 => Some(Self::Brighten),
			228 => Some(Self::ToggleKeyboard),
			229 => Some(Self::DimKeyboard),
			230 => Some(Self::BrightenKeyboard),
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
			.spawn(move || run(rx, &panel, brightness::adjust))?;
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

fn feedback(panel: &Path, label: &str, percent: u32) -> io::Result<()> {
	let socket = UnixDatagram::unbound()?;
	socket.set_nonblocking(true)?;
	socket.send_to(format!("{label}\t{percent}").as_bytes(), panel)?;
	Ok(())
}

fn run(
	rx: Receiver<Press>,
	panel: &Path,
	mut adjust: impl FnMut(Key) -> io::Result<(&'static str, u32)>,
) {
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
				if press.key != Key::ToggleKeyboard {
					repeats.push((Instant::now() + delay, press));
				}
			}
			Err(error) => eprintln!("Ovládanie jasu zlyhalo: {error}"),
		}
	}
}

#[cfg(test)]
mod tests;
