//! Desktop Notifications over the installed session's bus. The method worker
//! waits for the event loop's decision, never the other way around.
use super::queue::{Error, Notice, Signal};
use amelie_desktop::notification::Card;
use calloop::channel;
use std::{collections::HashMap, sync::Arc, time::Duration};
use zbus::{
	connection::Builder,
	fdo::{self, RequestNameFlags},
	message::Header,
	object_server::SignalEmitter,
	zvariant::OwnedValue,
};

pub(super) const NAME: &str = "org.freedesktop.Notifications";
const PATH: &str = "/org/freedesktop/Notifications";
type Hints = HashMap<String, OwnedValue>;

pub(super) enum Operation {
	Notify(u32, Notice),
	Close(String, u32),
}

pub(super) struct Request {
	pub op: Operation,
	pub reply: async_channel::Sender<Result<u32, Error>>,
}

struct Server(channel::SyncSender<Request>);

fn owner(header: &Header<'_>) -> fdo::Result<String> {
	header
		.sender()
		.map(|name| name.to_string())
		.ok_or_else(|| fdo::Error::AccessDenied("Chýba odosielateľ.".into()))
}

// The service advertises plain text only. Keep control characters, bidi
// overrides and oversized strings away from the trusted desktop controls.
fn label(input: &str, max: usize) -> String {
	let mut text = String::new();
	let mut space = false;
	for c in input.chars().take(max) {
		if c.is_whitespace() {
			space = !text.is_empty();
		} else if !c.is_control()
			&& !matches!(c, '\u{061c}' | '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
		{
			if space {
				text.push(' ');
				space = false;
			}
			text.push(c);
		}
	}
	text
}

fn notice(
	owner: String,
	app: &str,
	summary: &str,
	body: &str,
	actions: &[String],
	hints: &Hints,
	timeout: i32,
) -> fdo::Result<Notice> {
	if timeout < -1 || actions.len() > 16 || !actions.len().is_multiple_of(2) {
		return Err(fdo::Error::InvalidArgs(
			"Neplatné akcie alebo trvanie.".into(),
		));
	}
	let mut keys = vec![];
	let mut labels = vec![];
	for pair in actions.as_chunks::<2>().0 {
		let key = &pair[0];
		let title = label(&pair[1], 100);
		if key.is_empty()
			|| key.len() > 256
			|| keys.contains(key)
			|| (title.is_empty() && key != "default")
		{
			return Err(fdo::Error::InvalidArgs("Neplatná akcia.".into()));
		}
		if key == "default" {
			keys.insert(0, key.clone());
			labels.insert(0, "Otvoriť".into());
		} else {
			keys.push(key.clone());
			labels.push(title);
		}
	}
	let urgency = hints
		.get("urgency")
		.and_then(|v| u8::try_from(v).ok())
		.unwrap_or(1);
	let lifetime = match (timeout, urgency) {
		(0, _) | (-1, 2) => None,
		(-1, 0) => Some(Duration::from_secs(5)),
		(-1, _) => Some(Duration::from_secs(8)),
		(n, _) => Some(Duration::from_millis(n as u64)),
	};
	let app = label(app, 64);
	let summary = label(summary, 180);
	let card = Card {
		app: if app.is_empty() {
			"Aplikácia".into()
		} else {
			app
		},
		summary: if summary.is_empty() {
			"Upozornenie".into()
		} else {
			summary
		},
		body: label(body, 512),
		critical: urgency == 2,
		calendar: hints
			.get("category")
			.and_then(|v| <&str>::try_from(v).ok())
			.is_some_and(|s| matches!(s, "calendar" | "appointment" | "appointment.reminder")),
		actions: labels,
	};
	Ok(Notice {
		owner,
		keys,
		lifetime,
		card: Arc::new(card),
		resident: hints
			.get("resident")
			.and_then(|v| bool::try_from(v).ok())
			.unwrap_or(false),
	})
}

impl Server {
	async fn execute(&self, op: Operation) -> fdo::Result<u32> {
		let (reply, result) = async_channel::bounded(1);
		self.0
			.try_send(Request { op, reply })
			.map_err(|_| fdo::Error::LimitsExceeded("Služba je zaneprázdnená.".into()))?;
		result
			.recv()
			.await
			.map_err(|_| fdo::Error::Failed("Relácia skončila.".into()))?
			.map_err(|error| match error {
				Error::Capacity => fdo::Error::LimitsExceeded("Priveľa upozornení.".into()),
				Error::NotFound => {
					fdo::Error::InvalidArgs("Upozornenie už nie je dostupné.".into())
				}
				Error::Foreign => {
					fdo::Error::AccessDenied("Upozornenie patrí inému odosielateľovi.".into())
				}
			})
	}
}

#[zbus::interface(name = "org.freedesktop.Notifications", spawn = false)]
impl Server {
	fn get_capabilities(&self) -> Vec<&str> {
		vec!["actions", "body"]
	}

	#[zbus(out_args("name", "vendor", "version", "spec_version"))]
	fn get_server_information(&self) -> (&str, &str, &str, &str) {
		("Amélie", "Amélie", env!("CARGO_PKG_VERSION"), "1.3")
	}

	#[allow(clippy::too_many_arguments)]
	async fn notify(
		&self,
		app_name: &str,
		replaces_id: u32,
		_app_icon: &str,
		summary: &str,
		body: &str,
		actions: Vec<String>,
		hints: Hints,
		expire_timeout: i32,
		#[zbus(header)] header: Header<'_>,
	) -> fdo::Result<u32> {
		let content = notice(
			owner(&header)?,
			app_name,
			summary,
			body,
			&actions,
			&hints,
			expire_timeout,
		)?;
		self.execute(Operation::Notify(replaces_id, content)).await
	}

	async fn close_notification(
		&self,
		id: u32,
		#[zbus(header)] header: Header<'_>,
	) -> fdo::Result<()> {
		self.execute(Operation::Close(owner(&header)?, id))
			.await
			.map(|_| ())
	}

	#[zbus(signal)]
	async fn notification_closed(
		emitter: &SignalEmitter<'_>,
		id: u32,
		reason: u32,
	) -> zbus::Result<()>;

	#[zbus(signal)]
	async fn action_invoked(
		emitter: &SignalEmitter<'_>,
		id: u32,
		action_key: &str,
	) -> zbus::Result<()>;
}

pub(super) async fn serve(
	requests: channel::SyncSender<Request>,
	signals: async_channel::Receiver<Signal>,
) -> zbus::Result<()> {
	let bus = Builder::session()?
		.serve_at(PATH, Server(requests))?
		.build()
		.await?;
	bus.request_name_with_flags(NAME, RequestNameFlags::DoNotQueue.into())
		.await?;
	let emitter = SignalEmitter::new(&bus, PATH)?;
	while let Ok(signal) = signals.recv().await {
		// Target the original unique owner even if the well-known name
		// changes hands or the action key looks like a URI or command.
		let client = match &signal {
			Signal::Closed(name, ..) | Signal::Invoked(name, ..) => name,
		};
		let to = emitter.clone().set_destination(client.as_str().try_into()?);
		match signal {
			Signal::Closed(_, id, reason) => Server::notification_closed(&to, id, reason).await?,
			Signal::Invoked(_, id, ref key) => Server::action_invoked(&to, id, key).await?,
		}
	}
	Ok(())
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn accept_only_complete_and_unambiguous_offers() {
		let parse = |a: &[&str]| {
			notice(
				":1.2".into(),
				"",
				"Stretnutie",
				" x\n\u{202e} y",
				&a.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
				&Hints::new(),
				-1,
			)
		};
		assert!(parse(&["one"]).is_err());
		assert!(parse(&["id", "A", "id", "B"]).is_err());
		assert!(parse(&["id", "\n"]).is_err());
		let n = parse(&["accepted", "Áno", "default", ""]).unwrap();
		assert_eq!(n.keys, ["default", "accepted"]);
		assert_eq!(n.card.actions, ["Otvoriť", "Áno"]);
		assert_eq!(n.card.body, "x y");
		assert_eq!(n.lifetime, Some(Duration::from_secs(8)));
	}
}
