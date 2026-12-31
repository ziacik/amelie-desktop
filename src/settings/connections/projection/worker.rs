use super::{Failure, Path, Projection, Result, Service, Stage, network};
use std::{process::Stdio, sync::OnceLock};
use tokio::{
	io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines},
	process::{Child, ChildStdout, Command},
	time::{Duration, Instant, timeout},
};

// One short-lived media worker per approval. Only constant source code is
// passed to Python, never a receiver name, destination URI or user command.
const SCRIPT: &str = concat!(include_str!("wfd.py"), "\n", include_str!("screen.py"));

fn worker() -> Command {
	let mut command = Command::new("/usr/bin/python3");
	command
		.args(["-I", "-u", "-c", SCRIPT])
		.kill_on_drop(true)
		.env("DBUS_SYSTEM_BUS_ADDRESS", "unix:path=/nonexistent")
		.env_remove("GST_DEBUG")
		.env_remove("GST_DEBUG_FILE")
		.stderr(Stdio::null())
		.stdout(Stdio::piped());
	command
}

pub(super) async fn available() -> Result<()> {
	static READY: OnceLock<()> = OnceLock::new();
	if READY.get().is_none() {
		let probe = worker()
			.stdin(Stdio::null())
			.arg("probe")
			.output()
			.await
			.map_err(|_| Failure::Encoder)?;
		if !probe.status.success() || probe.stdout != b"ready\n" {
			return Err(Failure::Encoder);
		}
		let _ = READY.set(());
	}
	let portal = zbus::Connection::session()
		.await
		.map_err(|_| Failure::Portal)?;
	let types = portal
		.call_method(
			Some("org.freedesktop.portal.Desktop"),
			"/org/freedesktop/portal/desktop",
			Some("org.freedesktop.DBus.Properties"),
			"Get",
			&("org.freedesktop.portal.ScreenCast", "AvailableSourceTypes"),
		)
		.await
		.map_err(|_| Failure::Portal)?
		.body()
		.deserialize::<zbus::zvariant::OwnedValue>()
		.map_err(|_| Failure::Portal)?;
	if u32::try_from(types).unwrap_or_default() & 1 == 0 {
		return Err(Failure::Portal);
	}
	Ok(())
}

pub(super) struct Video {
	child: Child,
	lines: Lines<BufReader<ChildStdout>>,
}

impl Video {
	pub(super) fn start() -> Result<Self> {
		let mut child = worker()
			.stdin(Stdio::piped())
			.spawn()
			.map_err(|_| Failure::Encoder)?;
		let lines = BufReader::new(child.stdout.take().ok_or(Failure::Failed)?).lines();
		Ok(Self { child, lines })
	}

	pub(super) async fn status(&mut self) -> Result<Stage> {
		match self
			.lines
			.next_line()
			.await
			.map_err(|_| Failure::Failed)?
			.as_deref()
		{
			Some("selected") => Ok(Stage::Pair),
			Some("streaming") => Ok(Stage::Live),
			Some("cancelled" | "stopped") => Err(Failure::Cancelled),
			Some("timeout") => Err(Failure::Timeout),
			Some("codec") => Err(Failure::Encoder),
			Some("service") => Err(Failure::Portal),
			Some("lost") => Err(Failure::ReceiverLost),
			_ => Err(Failure::Projection),
		}
	}

	pub(super) async fn select(&mut self) -> Result<()> {
		let status = timeout(Duration::from_secs(95), self.status())
			.await
			.map_err(|_| Failure::Timeout)??;
		if status != Stage::Pair {
			return Err(Failure::Projection);
		}
		Ok(())
	}

	pub(super) async fn serve(
		&mut self,
		current: &Projection,
		service: &Service,
		active: &Path,
	) -> Result<()> {
		let mut link = None;
		let mut until = Instant::now() + Duration::from_secs(52);
		loop {
			if current.stage() != Stage::Live && Instant::now() >= until {
				return Err(Failure::Timeout);
			}
			if let Ok(status) = timeout(Duration::from_millis(450), self.status()).await {
				match status {
					Ok(Stage::Live) if current.stage() == Stage::Negotiate => {
						current.set(Stage::Live)
					}
					Err(Failure::Cancelled) => return Ok(()),
					Err(error) => return Err(error),
					_ => return Err(Failure::Projection),
				}
			}
			let actual = timeout(
				Duration::from_secs(3),
				network::inspect(service, &current.receiver, active),
			)
			.await
			.map_err(|_| Failure::Timeout)??;
			match (&link, actual) {
				(None, None) => {}
				(None, Some(endpoint)) => {
					let mut data = serde_json::to_vec(&endpoint).map_err(|_| Failure::Failed)?;
					data.push(b'\n');
					self.child
						.stdin
						.as_mut()
						.ok_or(Failure::Failed)?
						.write_all(&data)
						.await
						.map_err(|_| Failure::ReceiverLost)?;
					link = Some(endpoint);
					current.set(Stage::Negotiate);
					until = Instant::now() + Duration::from_secs(52);
				}
				(Some(expected), Some(endpoint)) if expected == &endpoint => {}
				_ => return Err(Failure::ReceiverLost),
			}
		}
	}
}
