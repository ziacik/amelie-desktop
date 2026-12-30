//! The desktop portal brokers the application and its restricted PipeWire
//! connection. No Wayland client can use the compositor as a capture API.
use super::{Answer, Event, Lease};
use async_io::Timer;
use calloop::channel;
use futures_lite::{StreamExt, future};
use std::{
	collections::HashMap,
	sync::{Arc, Mutex},
	time::{Duration, Instant},
};
use zbus::{
	Connection,
	fdo::DBusProxy,
	message::Header,
	zvariant::{OwnedObjectPath, OwnedValue, Value},
};

const BROKER: &str = "org.freedesktop.portal.Desktop";
pub(super) const NAME: &str = "org.freedesktop.impl.portal.desktop.amelie";
const DESKTOP: &str = "/org/freedesktop/portal/desktop";
type Dict = HashMap<String, OwnedValue>;
type Reply = (u32, Dict);
type Current = Arc<Mutex<Option<Session>>>;

struct Backend {
	current: Current,
	events: channel::Sender<Event>,
	ended: async_channel::Sender<()>,
}

struct Session {
	owner: String,
	path: OwnedObjectPath,
	app: String,
	lease: Arc<Lease>,
	phase: Phase,
	expires: Instant,
}

enum Phase {
	New(async_channel::Receiver<Answer>),
	Selected(async_channel::Receiver<Answer>),
	Starting,
	Sharing,
}

impl Session {
	fn matches(&self, path: &OwnedObjectPath, app: &str, header: &Header<'_>) -> bool {
		self.lease.live() && self.path == *path && self.app == app && sender(header) == self.owner
	}
}

fn sender<'a>(header: &'a Header<'_>) -> &'a str {
	header.sender().map_or("", |s| s.as_str())
}

fn empty(code: u32) -> Reply {
	(code, Dict::new())
}

fn allowed(options: &Dict) -> bool {
	let option = |name: &str| options.get(name).map_or(Some(1), |v| u32::try_from(v).ok());
	// "multiple" permits returning a single monitor. Never restore or save grants.
	option("types").is_some_and(|v| v & 1 != 0) && option("cursor_mode") == Some(1)
}

struct SessionObject(String, Arc<Lease>);
struct RequestObject(String, Arc<Lease>);

#[zbus::interface(name = "org.freedesktop.impl.portal.Session")]
impl SessionObject {
	fn close(&self, #[zbus(header)] header: Header<'_>) {
		if sender(&header) == self.0 {
			self.1.stop();
		}
	}
	#[zbus(property, name = "version")]
	fn version(&self) -> u32 {
		1
	}
	#[zbus(signal)]
	async fn closed(emitter: &zbus::object_server::SignalEmitter<'_>) -> zbus::Result<()>;
}

#[zbus::interface(name = "org.freedesktop.impl.portal.Request")]
impl RequestObject {
	fn close(&self, #[zbus(header)] header: Header<'_>) {
		if sender(&header) == self.0 {
			self.1.stop();
		}
	}
}

#[zbus::interface(name = "org.freedesktop.impl.portal.ScreenCast")]
impl Backend {
	#[zbus(property, name = "version")]
	fn version(&self) -> u32 {
		3
	}
	#[zbus(property)]
	fn available_source_types(&self) -> u32 {
		1
	}
	#[zbus(property)]
	fn available_cursor_modes(&self) -> u32 {
		1
	}

	async fn create_session(
		&self,
		_handle: OwnedObjectPath,
		session_handle: OwnedObjectPath,
		app_id: String,
		_options: Dict,
		#[zbus(connection)] bus: &Connection,
		#[zbus(header)] header: Header<'_>,
	) -> Reply {
		let Ok(proxy) = DBusProxy::new(bus).await else {
			return empty(2);
		};
		let Ok(owner) = proxy.get_name_owner(BROKER.try_into().unwrap()).await else {
			return empty(2);
		};
		if owner.as_str() != sender(&header)
			|| !session_handle
				.as_str()
				.starts_with("/org/freedesktop/portal/desktop/session/")
		{
			return empty(2);
		}
		let (answer, rx) = async_channel::bounded(1);
		let lease = Arc::new(Lease {
			answer,
			events: self.events.clone(),
			ended: self.ended.clone(),
			stopped: false.into(),
		});
		let owner = owner.to_string();
		{
			let mut current = self.current.lock().unwrap();
			if current.is_some() {
				return empty(2);
			}
			*current = Some(Session {
				owner: owner.clone(),
				path: session_handle.clone(),
				app: app_id,
				lease: lease.clone(),
				phase: Phase::New(rx),
				expires: Instant::now() + Duration::from_secs(90),
			});
		}
		let _ = self.ended.try_send(());
		if !matches!(
			bus.object_server()
				.at(&session_handle, SessionObject(owner, lease.clone()))
				.await,
			Ok(true)
		) {
			lease.stop();
			return empty(2);
		}
		let id = Value::from(session_handle.to_string());
		(
			0,
			Dict::from([("session_id".into(), id.try_into().unwrap())]),
		)
	}

	fn select_sources(
		&self,
		_handle: OwnedObjectPath,
		session_handle: OwnedObjectPath,
		app_id: String,
		options: Dict,
		#[zbus(header)] header: Header<'_>,
	) -> Reply {
		let mut current = self.current.lock().unwrap();
		let Some(s) = current
			.as_mut()
			.filter(|s| s.matches(&session_handle, &app_id, &header))
		else {
			return empty(2);
		};
		if let Phase::New(rx) = &s.phase
			&& allowed(&options)
		{
			s.phase = Phase::Selected(rx.clone());
			empty(0)
		} else {
			s.lease.stop();
			empty(2)
		}
	}

	#[allow(clippy::too_many_arguments)] // Required ScreenCast.Start signature.
	async fn start(
		&self,
		handle: OwnedObjectPath,
		session_handle: OwnedObjectPath,
		app_id: String,
		_parent_window: String,
		_options: Dict,
		#[zbus(connection)] bus: &Connection,
		#[zbus(header)] header: Header<'_>,
	) -> Reply {
		let (lease, rx, owner) = {
			let mut current = self.current.lock().unwrap();
			let Some(s) = current
				.as_mut()
				.filter(|s| s.matches(&session_handle, &app_id, &header))
			else {
				return empty(2);
			};
			let Phase::Selected(rx) = &s.phase else {
				return empty(2);
			};
			let result = (s.lease.clone(), rx.clone(), s.owner.clone());
			s.phase = Phase::Starting;
			result
		};
		let objects = bus.object_server();
		if !matches!(
			objects
				.at(&handle, RequestObject(owner, lease.clone()))
				.await,
			Ok(true)
		) {
			lease.stop();
			return empty(2);
		}
		let reply = if lease.events.send(Event::Ask(lease.clone(), app_id)).is_ok() {
			rx.recv().await.unwrap_or(Err(1))
		} else {
			Err(2)
		};
		let _ = objects.remove::<RequestObject, _>(&handle).await;
		let (node, rect) = match reply {
			Ok(x) => x,
			Err(code) => {
				lease.stop();
				return empty(code);
			}
		};
		let mut current = self.current.lock().unwrap();
		let Some(session) = current
			.as_mut()
			.filter(|s| Arc::ptr_eq(&s.lease, &lease) && lease.live())
		else {
			return empty(1);
		};
		session.phase = Phase::Sharing;
		let properties = Dict::from([
			(
				"position".into(),
				Value::from((rect.loc.x, rect.loc.y)).try_into().unwrap(),
			),
			(
				"size".into(),
				Value::from((rect.size.w, rect.size.h)).try_into().unwrap(),
			),
			("source_type".into(), 1u32.into()),
		]);
		let streams = Value::from(vec![(node, properties)]);
		(
			0,
			Dict::from([("streams".into(), streams.try_into().unwrap())]),
		)
	}
}

async fn serve(events: channel::Sender<Event>) -> zbus::Result<()> {
	let current = Current::default();
	let (ended, rx) = async_channel::bounded(1);
	let bus = zbus::connection::Builder::session()?
		.serve_at(
			DESKTOP,
			Backend {
				current: current.clone(),
				events,
				ended,
			},
		)?
		.build()
		.await?;
	let manager = DBusProxy::new(&bus).await?;
	let mut owners = manager
		.receive_name_owner_changed_with_args(&[(0, BROKER)])
		.await?;
	bus.request_name(NAME).await?;
	loop {
		let expires = current
			.lock()
			.unwrap()
			.as_ref()
			.and_then(|s| (!matches!(s.phase, Phase::Sharing)).then_some(s.expires));
		let change = future::or(async { owners.next().await.map(|_| true) }, async {
			future::or(
				async {
					rx.recv().await.ok();
				},
				async {
					if let Some(at) = expires {
						Timer::at(at).await;
					} else {
						std::future::pending::<()>().await;
					}
				},
			)
			.await;
			Some(false)
		})
		.await;
		let closing = {
			let mut guard = current.lock().unwrap();
			guard.take_if(|s| {
				change != Some(false)
					|| !s.lease.live()
					|| (!matches!(s.phase, Phase::Sharing) && Instant::now() >= s.expires)
			})
		};
		if let Some(session) = closing {
			session.lease.stop();
			if let Ok(emitter) = zbus::object_server::SignalEmitter::new(&bus, &session.path) {
				let _ = SessionObject::closed(&emitter).await;
			}
			let _ = bus
				.object_server()
				.remove::<SessionObject, _>(&session.path)
				.await;
		}
		if change.is_none() {
			break;
		}
	}
	Ok(())
}

pub(super) fn listen(events: channel::Sender<Event>) -> std::io::Result<()> {
	std::thread::Builder::new()
		.name("cast-portal".into())
		.spawn(move || {
			if let Err(error) = async_io::block_on(serve(events)) {
				eprintln!("Portál zdieľania obrazovky nie je dostupný: {error}");
			}
		})?;
	Ok(())
}

#[cfg(test)]
mod tests {
	use super::*;
	#[test]
	fn accept_only_monitor_requests_with_hidden_pointer_without_reusing_permissions() {
		assert!(allowed(&Dict::new()));
		let mut options = Dict::from([
			("types".into(), 3u32.into()),
			("multiple".into(), true.into()),
			("persist_mode".into(), 2u32.into()),
		]);
		assert!(allowed(&options));
		options.insert("types".into(), 2u32.into());
		assert!(!allowed(&options));
		options.insert("types".into(), 1u32.into());
		options.insert("cursor_mode".into(), 4u32.into());
		assert!(!allowed(&options));
	}
}
