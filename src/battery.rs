use std::{fs, path::Path};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
	Charging,
	Discharging,
	Full,
	Idle,
	Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Battery {
	pub percent: Option<u8>,
	pub state: State,
}

impl Battery {
	pub fn low(self) -> bool {
		self.state == State::Discharging && self.percent.is_some_and(|p| p <= 15)
	}
}

// Re-enumerate on each panel tick so resume and hotplug need no cached device or daemon.
pub fn read(root: &Path) -> Option<Battery> {
	let mut supplies: Vec<_> = fs::read_dir(root)
		.ok()?
		.flatten()
		.map(|e| e.path())
		.collect();
	supplies.sort();
	for path in supplies {
		let field = |key| {
			fs::read_to_string(path.join(key))
				.ok()
				.map(|s| s.trim().to_owned())
		};
		if field("type").as_deref() != Some("Battery")
			|| field("scope").as_deref() == Some("Device")
			|| field("present").as_deref() == Some("0")
		{
			continue;
		}
		let percent = field("capacity")
			.and_then(|s| s.parse().ok())
			.filter(|p| *p <= 100);
		let state = match field("status").as_deref() {
			Some("Charging") => State::Charging,
			Some("Discharging") => State::Discharging,
			Some("Full") => State::Full,
			Some("Not charging") => State::Idle,
			_ => State::Unknown,
		};
		return Some(Battery { percent, state });
	}
	None
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn power_changes_and_recovery() {
		let dir = tempfile::tempdir().unwrap();
		let sample = || read(dir.path());
		assert_eq!(sample(), None);
		let bat = dir.path().join("BAT0");
		fs::create_dir(&bat).unwrap();
		let set = |key, value: &str| fs::write(bat.join(key), value).unwrap();
		set("type", "Battery\n");
		set("scope", "Device");
		assert_eq!(sample(), None);
		fs::remove_file(bat.join("scope")).unwrap();
		assert_eq!(
			sample(),
			Some(Battery {
				percent: None,
				state: State::Unknown
			})
		);
		set("capacity", "101");
		assert_eq!(sample().unwrap().percent, None);
		set("capacity", "15\n");
		set("status", "Discharging\n");
		let low = sample().unwrap();
		assert!(low.low());
		assert_eq!(sample(), Some(low));
		set("status", "Charging");
		assert!(!sample().unwrap().low());
		set("status", "Discharging");
		set("capacity", "16");
		assert!(!sample().unwrap().low());
		set("present", "0");
		assert_eq!(sample(), None);
		set("present", "1");
		set("status", "Full");
		assert_eq!(sample().unwrap().state, State::Full);
	}
}
