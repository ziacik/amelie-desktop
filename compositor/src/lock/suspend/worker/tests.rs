use super::*;
use std::{
	io::{BufRead, BufReader},
	process::{Child, Command, Stdio},
	sync::atomic::{AtomicUsize, Ordering},
};
use zbus::{connection::Builder, object_server::SignalEmitter};

struct Bus(Child);

impl Drop for Bus {
	fn drop(&mut self) {
		let _ = self.0.kill();
		let _ = self.0.wait();
	}
}

struct Login {
	sent: Arc<AtomicUsize>,
	allowed: bool,
	reject: bool,
}

#[zbus::interface(name = "org.freedesktop.login1.Manager")]
impl Login {
	fn can_suspend(&self) -> &str {
		if self.allowed { "yes" } else { "challenge" }
	}

	async fn suspend(
		&self,
		interactive: bool,
		#[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
	) -> zbus::fdo::Result<()> {
		assert!(!interactive);
		if self.sent.fetch_add(1, Ordering::SeqCst) == 0 && self.reject {
			return Err(zbus::fdo::Error::AccessDenied("denied".into()));
		}
		Self::prepare_for_sleep(&emitter, true).await.unwrap();
		Self::prepare_for_sleep(&emitter, false).await.unwrap();
		Ok(())
	}

	#[zbus(signal)]
	async fn prepare_for_sleep(emitter: &SignalEmitter<'_>, active: bool) -> zbus::Result<()>;
}

pub(in crate::lock) fn private_login() -> (zbus::Connection, Arc<AtomicUsize>) {
	let path = format!(
		"unix:path={}/login-bus",
		std::env::var("XDG_RUNTIME_DIR").unwrap()
	);
	assert_eq!(std::env::var("DBUS_SYSTEM_BUS_ADDRESS").unwrap(), path);
	assert!(
		std::env::var("DBUS_SESSION_BUS_ADDRESS")
			.unwrap()
			.starts_with(&path)
	);
	let sent = Arc::new(AtomicUsize::new(0));
	let service = async_io::block_on(
		Builder::address(path.as_str())
			.unwrap()
			.name(NAME)
			.unwrap()
			.serve_at(
				PATH,
				Login {
					sent: sent.clone(),
					allowed: true,
					reject: true,
				},
			)
			.unwrap()
			.build(),
	)
	.unwrap();
	(service, sent)
}

#[test]
fn private_login_service_requires_a_fresh_permit_and_reports_refusal_and_resume() {
	for (allowed, reject, expected) in [
		(false, false, Err(Failure::Refused)),
		(true, true, Err(Failure::Refused)),
		(true, false, Ok(())),
	] {
		// Never fall back to the host system bus, even when setup fails.
		let mut bus = Bus(Command::new("dbus-daemon")
			.args(["--session", "--nofork", "--print-address=1"])
			.stdout(Stdio::piped())
			.spawn()
			.unwrap());
		let mut address = String::new();
		BufReader::new(bus.0.stdout.take().unwrap())
			.read_line(&mut address)
			.unwrap();
		let sent = Arc::new(AtomicUsize::new(0));
		async_io::block_on(future::or(
			async {
				let connect = || Builder::address(address.trim()).unwrap();
				let _service = connect()
					.name(NAME)
					.unwrap()
					.serve_at(
						PATH,
						Login {
							sent: sent.clone(),
							allowed,
							reject,
						},
					)
					.unwrap()
					.build()
					.await
					.unwrap();
				let client = connect().build().await.unwrap();
				let deadline = Instant::now() + Duration::from_secs(8);
				if allowed {
					assert_eq!(
						request(&client, deadline, |_| Ok(())).await,
						Err(Failure::Lock)
					);
					assert_eq!(
						request(&client, Instant::now(), |tx| {
							tx.try_send(()).unwrap();
							Ok(())
						})
						.await,
						Err(Failure::Timeout)
					);
				}
				let status = request(&client, deadline, |permit| {
					assert!(allowed);
					assert_eq!(sent.load(Ordering::SeqCst), 0);
					permit.try_send(()).unwrap();
					Ok(())
				})
				.await;
				assert_eq!(status, expected);
				assert_eq!(sent.load(Ordering::SeqCst), usize::from(allowed));
			},
			async {
				Timer::after(Duration::from_secs(12)).await;
				panic!("private service timed out");
			},
		));
	}
}
