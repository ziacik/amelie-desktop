use std::{env, fs, io, os::unix::net::UnixDatagram, path::PathBuf, time::Duration};

#[derive(Debug, Clone, PartialEq)]
pub struct Notice {
	pub label: String,
	pub percent: Option<u16>,
}

fn path() -> io::Result<PathBuf> {
	let runtime = env::var_os("XDG_RUNTIME_DIR").ok_or(io::ErrorKind::NotFound)?;
	let display = env::var("WAYLAND_DISPLAY").map_err(|_| io::ErrorKind::NotFound)?;
	Ok(PathBuf::from(runtime).join(format!("amelie-{}.feedback", display.replace('/', "_"))))
}

pub fn announce(label: &str, level: Option<u32>) -> io::Result<()> {
	let socket = UnixDatagram::unbound()?;
	socket.set_nonblocking(true)?;
	let level = level.map(|v| v.to_string()).unwrap_or_default();
	socket.send_to(format!("{label}\t{level}").as_bytes(), path()?)?;
	Ok(())
}

fn parse(data: &[u8]) -> Option<Notice> {
	let (label, value) = std::str::from_utf8(data).ok()?.split_once('\t')?;
	if label.is_empty() || label.chars().count() > 40 || label.chars().any(char::is_control) {
		return None;
	}
	Some(Notice {
		label: label.into(),
		percent: if value.is_empty() {
			None
		} else {
			Some(value.parse().ok()?)
		},
	})
}

// Block while idle. Each new value restarts the display interval.
fn receive(
	socket: UnixDatagram,
	delay: Duration,
	mut emit: impl FnMut(Option<Notice>) -> bool,
) -> io::Result<()> {
	let mut buf = [0; 256];
	loop {
		let event = match socket.recv(&mut buf) {
			Ok(n) => {
				let Some(notice) = parse(&buf[..n]) else {
					continue;
				};
				socket.set_read_timeout(Some(delay))?;
				Some(notice)
			}
			Err(e)
				if matches!(
					e.kind(),
					io::ErrorKind::TimedOut | io::ErrorKind::WouldBlock
				) =>
			{
				socket.set_read_timeout(None)?;
				None
			}
			Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
			Err(e) => return Err(e),
		};
		if !emit(event) {
			return Ok(());
		}
	}
}

pub fn listen(emit: impl FnMut(Option<Notice>) -> bool) -> io::Result<()> {
	let path = path()?;
	let guard = fs::File::options()
		.write(true)
		.create(true)
		.truncate(false)
		.open(path.with_extension("feedback.lock"))?;
	guard.try_lock()?;
	// Only the lock owner may clear a stale socket from a previous login.
	if path.exists() {
		fs::remove_file(&path)?;
	}
	let socket = UnixDatagram::bind(&path)?;
	let result = receive(socket, Duration::from_millis(1400), emit);
	let _ = fs::remove_file(path);
	result
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn replaces_then_hides() {
		let (tx, rx) = UnixDatagram::pair().unwrap();
		for data in ["Jas\t45", "Jas\tbad", "Stíšené\t"] {
			tx.send(data.as_bytes()).unwrap();
		}
		let mut events = Vec::new();
		receive(rx, Duration::from_millis(20), |event| {
			let visible = event.is_some();
			events.push(event);
			visible
		})
		.unwrap();
		assert_eq!(
			events,
			[
				Some(Notice {
					label: "Jas".into(),
					percent: Some(45)
				}),
				Some(Notice {
					label: "Stíšené".into(),
					percent: None
				}),
				None
			]
		);
	}
}
