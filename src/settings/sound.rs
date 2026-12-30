//! The registry supplies display names. An action carries a live node ID
//! and serial, never a row index, description or a command from a device.
use amelie_desktop::audio::{nodes, volume, wpctl};
use serde_json::Value;
use std::{io, thread, time::Duration};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
	Output,
	Input,
}

impl Direction {
	pub fn title(self) -> &'static str {
		match self {
			Self::Output => "Zvuk",
			Self::Input => "Mikrofón",
		}
	}

	fn default_node(self) -> &'static str {
		match self {
			Self::Output => "@DEFAULT_AUDIO_SINK@",
			Self::Input => "@DEFAULT_AUDIO_SOURCE@",
		}
	}

	fn matches(self, class: &str) -> bool {
		match self {
			Self::Output => matches!(class, "Audio/Sink" | "Audio/Sink/Virtual"),
			Self::Input => matches!(class, "Audio/Source" | "Audio/Source/Virtual"),
		}
	}
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Endpoint {
	pub id: u32,
	pub serial: u64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Device {
	pub key: Endpoint,
	pub label: String,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Level {
	pub percent: u32,
	pub muted: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Devices {
	pub items: Vec<Device>,
	pub current: Option<Endpoint>,
	pub level: Option<Level>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Change {
	Select,
	Volume(u8),
	Mute(bool),
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Request {
	pub target: Endpoint,
	pub change: Change,
}

impl Request {
	fn observed(self, state: &Devices) -> bool {
		state.current == Some(self.target)
			&& match self.change {
				Change::Select => true,
				Change::Volume(n) => state.level.is_some_and(|l| l.percent == u32::from(n)),
				Change::Mute(muted) => state.level.is_some_and(|l| l.muted == muted),
			}
	}

	pub fn coalesces(self, next: Request) -> bool {
		self.target == next.target
			&& matches!(
				(self.change, next.change),
				(Change::Volume(_), Change::Volume(_)) | (Change::Mute(_), Change::Mute(_))
			)
	}
}

fn unavailable() -> io::Error {
	io::Error::from(io::ErrorKind::InvalidData)
}

fn number(value: &Value) -> Option<u64> {
	value.as_u64().or_else(|| value.as_str()?.parse().ok())
}

fn list(data: &[u8], kind: Direction) -> io::Result<Vec<Device>> {
	let registry: Vec<Value> = serde_json::from_slice(data)?;
	let mut devices: Vec<_> = registry
		.iter()
		.filter_map(|node| {
			if node["type"] != "PipeWire:Interface:Node" {
				return None;
			}
			let props = &node["info"]["props"];
			if !kind.matches(props["media.class"].as_str()?) {
				return None;
			}
			let key = Endpoint {
				id: number(&node["id"])?.try_into().ok()?,
				serial: number(&props["object.serial"])?,
			};
			let label = ["node.description", "node.nick", "node.name"]
				.iter()
				.filter_map(|k| props[*k].as_str())
				.find(|s| !s.trim().is_empty())
				.unwrap_or("Zvukové zariadenie")
				.split_whitespace()
				.collect::<Vec<_>>()
				.join(" ")
				.chars()
				.filter(|c| !c.is_control())
				.take(160)
				.collect();
			Some(Device { key, label })
		})
		.collect();
	devices.sort_by_key(|d| d.key.serial);
	// Two identical USB devices must still be individually selectable.
	let mut names = std::collections::HashMap::new();
	for d in &devices {
		*names.entry(d.label.clone()).or_insert(0) += 1;
	}
	for d in &mut devices {
		if names[&d.label] > 1 {
			d.label = format!("#{} · {}", d.key.id, d.label);
		}
	}
	Ok(devices)
}

fn inspected(info: &str, kind: Direction) -> Option<Endpoint> {
	let id = info.strip_prefix("id ")?.split_once(',')?.0.parse().ok()?;
	let field = |key| {
		info.lines()
			.filter_map(|line| line.trim_start_matches([' ', '*', '\t']).split_once(" = "))
			.find(|(name, _)| *name == key)
			.map(|(_, v)| v.trim().trim_matches('"'))
	};
	if !kind.matches(field("media.class")?) {
		return None;
	}
	Some(Endpoint {
		id,
		serial: field("object.serial")?.parse().ok()?,
	})
}

pub fn read(kind: Direction) -> io::Result<Devices> {
	let items = list(&nodes()?, kind)?;
	if items.is_empty() {
		return Ok(Devices::default());
	}
	let current = wpctl(&["inspect", kind.default_node()])
		.ok()
		.and_then(|s| inspected(&s, kind))
		.filter(|k| items.iter().any(|d| d.key == *k));
	let level = current
		.and_then(|key| volume(&key.id.to_string()).ok())
		.map(|(percent, muted)| Level { percent, muted });
	Ok(Devices {
		items,
		current,
		level,
	})
}

fn write(
	kind: Direction,
	request: Request,
	mut call: impl FnMut(&[&str]) -> io::Result<String>,
) -> io::Result<()> {
	let id = request.target.id.to_string();
	// A stale slider must never follow a newly plugged-in default device.
	let inspect = if request.change == Change::Select {
		&id
	} else {
		kind.default_node()
	};
	if inspected(&call(&["inspect", inspect])?, kind) != Some(request.target) {
		return Err(unavailable());
	}
	match request.change {
		Change::Select => call(&["set-default", &id])?,
		Change::Volume(n) if n <= 100 => call(&["set-volume", &id, &format!("{n}%")])?,
		Change::Mute(on) => call(&["set-mute", &id, if on { "1" } else { "0" }])?,
		_ => return Err(unavailable()),
	};
	Ok(())
}

/// A successful command can precede the policy manager updating the default.
/// Always publish the observed state, including on failure.
pub fn exchange(kind: Direction, request: Option<Request>) -> (Option<Devices>, bool) {
	let accepted = request.is_none_or(|r| write(kind, r, wpctl).is_ok());
	let mut state = read(kind).ok();
	let Some(request) = request else {
		return (state, true);
	};
	if accepted {
		for ms in [50, 120, 240] {
			let Some(devices) = &state else { break };
			if request.observed(devices) {
				break;
			}
			if !devices.items.iter().any(|d| d.key == request.target) {
				break;
			}
			thread::sleep(Duration::from_millis(ms));
			state = read(kind).ok();
		}
	}
	let confirmed = accepted && state.as_ref().is_some_and(|s| request.observed(s));
	(state, confirmed)
}

#[cfg(test)]
mod tests;
