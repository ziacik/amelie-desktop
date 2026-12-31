//! Private, duplex connection to one launcher. Only the compositor has the
//! mapping from these short-lived references to session WindowIds.
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
	fmt,
	io::{self, Read, Write},
};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub struct Handle(pub u64);

/// Local aliases for the recorded example. The provider receives no window data.
pub fn fixture_app(id: &str) -> Option<&'static str> {
	let mut fields = include_str!("../fixtures/activate.tsv").trim().split('\t');
	let name = fields.nth(1)?;
	fields
		.any(|alias| id.eq_ignore_ascii_case(alias))
		.then_some(name)
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Window {
	pub handle: Handle,
	pub active: bool,
	pub app_id: String,
	pub title: String,
	pub preview: bool,
}

impl fmt::Debug for Window {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.debug_struct("Window")
			.field("handle", &self.handle)
			.finish_non_exhaustive()
	}
}

/// Geometry in the Focus output's logical coordinates. No pixels cross the socket.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub struct Thumbnail {
	pub handle: Handle,
	pub x: i32,
	pub y: i32,
	pub width: i32,
	pub height: i32,
	pub clip_top: i32,
	pub clip_bottom: i32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Operation {
	Activate,
	Minimize,
	Maximize,
	Restore,
	SnapLeft,
	SnapRight,
	Move(String),
}

/// One group per matching application, or two sets of eligible partners.
/// Only Focus binds provider text to these private snapshot handles.
#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Arrangement {
	Pair {
		left: Vec<Handle>,
		right: Vec<Handle>,
	},
	MoveAll {
		groups: Vec<Vec<Handle>>,
		output: String,
	},
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Request {
	Activate(Handle),
	/// Successful explicit application launch. Never issued for Ctrl+N or a provider.
	Relaunch {
		handle: Handle,
		app_id: String,
		owner: u32,
	},
	Thumbnails(Vec<Thumbnail>),
	/// An explicit set of candidates. An empty set never widens the scope.
	Propose(Operation, Vec<Handle>),
	Arrange(Arrangement),
	Advance,
	CheckLaunch,
	CheckDocument(u64),
	Cancel,
	Confirm(u8),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum Event {
	Windows(Vec<Window>),
	Reply(Reply),
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Reply {
	Choices(Vec<String>),
	Plans(Vec<Vec<String>>),
	Started,
	Advanced,
	Unconfirmed,
	InvalidTargets,
	Done,
	Ready,
	DocumentReady(u64),
	MissingOutput,
	Fullscreen,
	Minimized,
	Stale,
	Expired,
	Denied,
	NoMatch,
}

impl fmt::Debug for Reply {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str("Focus reply")
	}
}

const LIMIT: usize = 4 * 1024 * 1024;

pub fn send(writer: &mut impl Write, value: &impl Serialize) -> io::Result<()> {
	let bytes = serde_json::to_vec(value)?;
	if bytes.len() > LIMIT {
		return Err(io::ErrorKind::InvalidData.into());
	}
	writer.write_all(&(bytes.len() as u32).to_be_bytes())?;
	writer.write_all(&bytes)
}

pub fn receive<T: DeserializeOwned>(reader: &mut impl Read) -> io::Result<T> {
	let mut length = [0; 4];
	reader.read_exact(&mut length)?;
	let length = u32::from_be_bytes(length) as usize;
	if length > LIMIT {
		return Err(io::ErrorKind::InvalidData.into());
	}
	let mut bytes = vec![0; length];
	reader.read_exact(&mut bytes)?;
	Ok(serde_json::from_slice(&bytes)?)
}

#[cfg(test)]
mod tests {
	use super::*;
	use std::io::Cursor;

	#[test]
	fn titles_cannot_change_the_private_message_stream_or_enter_debug_logs() {
		let title = "Personal\n\\\"Activated\\\"\tŽilina";
		let mut bytes = vec![];
		send(
			&mut bytes,
			&Event::Windows(vec![Window {
				handle: Handle(1),
				active: true,
				app_id: "org.test".into(),
				title: title.into(),
				preview: true,
			}]),
		)
		.unwrap();
		send(&mut bytes, &Event::Reply(Reply::Stale)).unwrap();
		let mut reader = Cursor::new(bytes);
		let Event::Windows(windows) = receive(&mut reader).unwrap() else {
			panic!()
		};
		assert_eq!(windows[0].title, title);
		assert!(!format!("{windows:?}").contains("Personal"));
		assert!(matches!(
			receive(&mut reader),
			Ok(Event::Reply(Reply::Stale))
		));
		assert!(receive::<Event>(&mut reader).is_err());
	}
}
