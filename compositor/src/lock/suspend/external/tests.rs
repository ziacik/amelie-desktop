use super::*;
use smithay::reexports::wayland_server::Display;
use std::{
	io::{BufRead, BufReader, Read},
	process::Child,
	sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst},
};
use zbus::{connection, object_server::SignalEmitter};

struct Bus(Child);
impl Drop for Bus {
	fn drop(&mut self) {
		let _ = self.0.kill();
		let _ = self.0.wait();
	}
}

struct Service {
	preparing: Arc<AtomicBool>,
	reject: Arc<AtomicBool>,
	inhibits: async_channel::Sender<Option<UnixStream>>,
	calls: Arc<AtomicUsize>,
	own: Option<async_channel::Receiver<Option<UnixStream>>>,
}

#[zbus::interface(name = "org.freedesktop.login1.Manager")]
impl Service {
	#[zbus(property, name = "InhibitDelayMaxUSec")]
	fn max_delay(&self) -> u64 {
		1_600_000
	}

	#[zbus(property)]
	fn preparing_for_sleep(&self) -> bool {
		self.preparing.load(SeqCst)
	}

	fn inhibit(&self, what: &str, who: &str, why: &str, mode: &str) -> zbus::fdo::Result<OwnedFd> {
		assert_eq!((what, who, mode), ("sleep", "Amélie", "delay"));
		assert!(!why.is_empty());
		if self.reject.load(SeqCst) {
			self.inhibits.try_send(None).unwrap();
			return Err(zbus::fdo::Error::AccessDenied("denied".into()));
		}
		let (read, write) = UnixStream::pair().unwrap();
		read.set_nonblocking(true).unwrap();
		self.inhibits.try_send(Some(read)).unwrap();
		Ok(std::os::fd::OwnedFd::from(write).into())
	}

	fn can_suspend(&self) -> &str {
		"yes"
	}

	async fn suspend(
		&self,
		interactive: bool,
		#[zbus(signal_emitter)] emitter: SignalEmitter<'_>,
	) -> zbus::fdo::Result<()> {
		assert!(!interactive);
		if self.calls.fetch_add(1, SeqCst) == 0 {
			return Err(zbus::fdo::Error::AccessDenied("denied".into()));
		}
		// Simulate logind waiting for the actual delay FD on shell requests.
		let peer = self.own.as_ref().unwrap().recv().await.unwrap().unwrap();
		assert!(held(&peer));
		let start = Instant::now();
		self.preparing.store(true, SeqCst);
		Self::prepare_for_sleep(&emitter, true).await.unwrap();
		released(&peer).await;
		assert!(
			start.elapsed() < Duration::from_secs(1),
			"already protected screen waited for the delay timeout"
		);
		self.preparing.store(false, SeqCst);
		Self::prepare_for_sleep(&emitter, false).await.unwrap();
		Ok(())
	}

	#[zbus(signal)]
	async fn prepare_for_sleep(emitter: &SignalEmitter<'_>, active: bool) -> zbus::Result<()>;
}

async fn event(events: &channel::Channel<Event>) -> Event {
	loop {
		if let Ok(event) = events.try_recv() {
			return event;
		}
		Timer::after(Duration::from_millis(2)).await;
	}
}

fn held(mut peer: &UnixStream) -> bool {
	match peer.read(&mut [0]) {
		Ok(0) => false,
		Err(e) if e.kind() == io::ErrorKind::WouldBlock => true,
		other => panic!("unexpected delay FD result {other:?}"),
	}
}

async fn released(peer: &UnixStream) {
	while held(peer) {
		Timer::after(Duration::from_millis(2)).await;
	}
}

#[test]
fn private_sleep_monitor_releases_rearms_and_recovers_without_submitting_suspend() {
	let mut bus = Bus(Command::new("dbus-daemon")
		.args(["--session", "--nofork", "--print-address=1"])
		.stdout(Stdio::piped())
		.spawn()
		.unwrap());
	let mut address = String::new();
	BufReader::new(bus.0.stdout.take().unwrap())
		.read_line(&mut address)
		.unwrap();
	let connect = || connection::Builder::address(address.trim());
	let preparing = Arc::new(AtomicBool::new(false));
	let reject = Arc::new(AtomicBool::new(false));
	let calls = Arc::new(AtomicUsize::new(0));
	let (tx, rx) = async_channel::unbounded();
	let serve = || {
		connect()
			.unwrap()
			.name(NAME)
			.unwrap()
			.serve_at(
				PATH,
				Service {
					preparing: preparing.clone(),
					reject: reject.clone(),
					inhibits: tx.clone(),
					calls: calls.clone(),
					own: None,
				},
			)
			.unwrap()
			.build()
	};
	let (events, queue) = channel::channel();
	let display = Display::<Desktop>::new().unwrap();
	let mut d = crate::new_desktop(display.handle()).unwrap();
	d.focus_mode = Some("smithay-focus");
	d.configure_nested((1440, 480).into(), 3);
	async_io::block_on(future::or(
		async {
			let service = serve().await.unwrap();
			let emitter = SignalEmitter::new(&service, PATH).unwrap();
			future::or(
				async {
					let fd = rx.recv().await.unwrap().unwrap();
					assert!(held(&fd));
					assert!(!d.locked());
					preparing.store(true, SeqCst);
					Service::prepare_for_sleep(&emitter, true).await.unwrap();
					let start = Instant::now();
					assert!(!d.suspend_event(event(&queue).await));
					assert!(d.suspending() && d.locked());
					let frame = d.protection().unwrap();
					let old = Protection {
						guard: Arc::new(()),
						client: None,
					};
					for missing in [None, Some(&old)] {
						assert!(
							!d.check_protection([Some(&frame), missing, Some(&frame)].into_iter())
						);
					}
					assert!(!d.check_protection([Some(&frame); 2].into_iter()));
					d.check_locker(|| Ok(Command::new("/no-such-directory/amelie-lock")));
					assert!(held(&fd));
					// With the locker missing a solid guard still protects all three outputs.
					assert!(!d.check_protection([Some(&frame); 3].into_iter()));
					released(&fd).await;
					assert!(start.elapsed() < Duration::from_secs(1));
					assert!(d.locked() && d.suspending());
					assert!(!d.suspend_event(Event::Resume(Arc::new(()))));
					assert!(d.suspending());
					preparing.store(false, SeqCst);
					Service::prepare_for_sleep(&emitter, false).await.unwrap();
					assert!(d.suspend_event(event(&queue).await));
					assert!(d.locked() && !d.suspending());

					// An existing shell permit is cancelled by an external request.
					// Stall presentation and verify that the monitor itself bounds the delay.
					let fd = rx.recv().await.unwrap().unwrap();
					let (_, permit) = arm_test(&mut d);
					let start = Instant::now();
					Service::prepare_for_sleep(&emitter, true).await.unwrap();
					assert!(!d.suspend_event(event(&queue).await));
					assert!(permit.is_closed() && permit.is_empty());
					assert!(held(&fd));
					released(&fd).await;
					assert!(start.elapsed() >= Duration::from_secs(1));
					assert!(start.elapsed() < Duration::from_secs(4));
					d.unlock();
					assert!(d.locked() && d.suspending());
					Service::prepare_for_sleep(&emitter, false).await.unwrap();
					assert!(d.suspend_event(event(&queue).await));

					// Service loss during preparation closes the FD and retires only
					// the transition. A replacement already preparing must be detected.
					let fd = rx.recv().await.unwrap().unwrap();
					Service::prepare_for_sleep(&emitter, true).await.unwrap();
					assert!(!d.suspend_event(event(&queue).await));
					assert!(held(&fd));
					assert!(service.release_name(NAME).await.unwrap());
					assert!(d.suspend_event(event(&queue).await));
					released(&fd).await;
					assert!(d.locked() && !d.suspending());
					d.guard = None;
					d.host_focus(false);
					preparing.store(true, SeqCst);
					let replacement = serve().await.unwrap();
					let emitter = SignalEmitter::new(&replacement, PATH).unwrap();
					let fd = rx.recv().await.unwrap().unwrap();
					assert!(!d.suspend_event(event(&queue).await));
					assert!(d.locked() && d.suspending());
					d.release_delay();
					released(&fd).await;
					d.host_focus(true);
					reject.store(true, SeqCst);
					preparing.store(false, SeqCst);
					Service::prepare_for_sleep(&emitter, false).await.unwrap();
					assert!(d.suspend_event(event(&queue).await));
					assert!(rx.recv().await.unwrap().is_none());
					// The signal still guards the session when policy denies Inhibit.
					d.guard = None;
					Service::prepare_for_sleep(&emitter, true).await.unwrap();
					Service::prepare_for_sleep(&emitter, false).await.unwrap();
					assert!(!d.suspend_event(event(&queue).await));
					assert!(d.locked() && d.suspending());
					assert!(d.suspend_event(event(&queue).await));
					assert!(d.locked() && !d.suspending());
					assert_eq!(calls.load(SeqCst), 0);
				},
				monitor(&events, connect),
			)
			.await
		},
		async {
			Timer::after(Duration::from_secs(15)).await;
			panic!("private sleep monitor timed out");
		},
	));
}

pub(in crate::lock) fn private_login(events: Events) -> (zbus::Connection, Arc<AtomicUsize>) {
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
	let (tx, rx) = async_channel::unbounded();
	let service = async_io::block_on(
		connection::Builder::address(path.as_str())
			.unwrap()
			.name(NAME)
			.unwrap()
			.serve_at(
				PATH,
				Service {
					calls: sent.clone(),
					preparing: Arc::new(AtomicBool::new(false)),
					reject: Arc::new(AtomicBool::new(false)),
					inhibits: tx,
					own: Some(rx),
				},
			)
			.unwrap()
			.build(),
	)
	.unwrap();
	std::thread::spawn(move || {
		async_io::block_on(async {
			let client = connection::Builder::address(path.as_str())
				.unwrap()
				.build()
				.await
				.unwrap();
			let _ = watch(&client, &events, &mut 1).await;
		})
	});
	(service, sent)
}

pub(in crate::lock) fn simulate_prepare(d: &mut Desktop) -> (Arc<()>, async_channel::Receiver<()>) {
	let id = Arc::new(());
	let (tx, rx) = async_channel::bounded(1);
	assert!(!d.suspend_event(Event::Prepare(Cycle {
		id: id.clone(),
		protected: Some(tx)
	})));
	(id, rx)
}
