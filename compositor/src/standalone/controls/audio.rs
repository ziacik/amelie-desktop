use super::Feedback;
use std::{io, process::Command};

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub(super) enum Audio {
	Lower,
	Raise,
	Mute,
	MuteMic,
}

pub(super) fn adjust(action: Audio) -> io::Result<Feedback> {
	change(action, |args| {
		let output = Command::new("/usr/bin/timeout")
			.args(["-k", "1", "2", "/usr/bin/wpctl"])
			.args(args)
			.env("LC_ALL", "C")
			.output()?;
		if !output.status.success() {
			return Err(io::Error::other(format!(
				"wpctl {}: {}",
				args[0], output.status
			)));
		}
		String::from_utf8(output.stdout).map_err(io::Error::other)
	})
}

fn state(raw: &str) -> io::Result<(u32, bool)> {
	let invalid = || io::Error::from(io::ErrorKind::InvalidData);
	let value = raw.trim().strip_prefix("Volume: ").ok_or_else(invalid)?;
	let level = value.strip_suffix(" [MUTED]").unwrap_or(value);
	let volume = level.parse::<f64>().map_err(|_| invalid())?;
	if !volume.is_finite() || volume < 0. {
		return Err(invalid());
	}
	Ok(((volume * 100.).round() as u32, level != value))
}

fn change(
	action: Audio,
	mut wpctl: impl FnMut(&[&str]) -> io::Result<String>,
) -> io::Result<Feedback> {
	let default = match action {
		Audio::MuteMic => "@DEFAULT_AUDIO_SOURCE@",
		_ => "@DEFAULT_AUDIO_SINK@",
	};
	// Pin only this adjustment to a node. A repeat resolves the default again.
	let info = wpctl(&["inspect", default])?;
	let id = info
		.strip_prefix("id ")
		.and_then(|s| s.split_once(','))
		.map(|(id, _)| id)
		.filter(|id| id.parse::<u32>().is_ok())
		.ok_or(io::ErrorKind::InvalidData)?;
	let (level, muted) = state(&wpctl(&["get-volume", id])?)?;
	let (target, target_muted) = match action {
		Audio::Lower => (level.saturating_sub(5).min(100), muted),
		Audio::Raise => (level.saturating_add(5).min(100), muted),
		Audio::Mute | Audio::MuteMic => (level, !muted),
	};
	if (target, target_muted) != (level, muted) {
		match action {
			Audio::Lower | Audio::Raise => wpctl(&["set-volume", id, &format!("{target}%")])?,
			Audio::Mute | Audio::MuteMic => {
				wpctl(&["set-mute", id, if target_muted { "1" } else { "0" }])?
			}
		};
		if state(&wpctl(&["get-volume", id])?)? != (target, target_muted) {
			return Err(io::Error::other("Zariadenie nepotvrdilo zmenu zvuku."));
		}
	}
	match (action, target_muted) {
		(Audio::MuteMic, true) => Ok(("Mikrofón vypnutý", None)),
		(Audio::MuteMic, false) => Ok(("Mikrofón zapnutý", None)),
		(Audio::Mute, true) => Ok(("Stíšené", None)),
		(_, true) => Ok(("Stíšené", Some(target))),
		(_, false) => Ok(("Hlasitosť", Some(target))),
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn follows_defaults_between_steps_and_checks_the_same_node_after_writing() {
		let mut calls = [
			(
				"inspect @DEFAULT_AUDIO_SINK@",
				"id 11, type PipeWire:Interface:Node",
			),
			("get-volume 11", "Volume: 0.60"),
			("set-volume 11 65%", ""),
			("get-volume 11", "Volume: 0.65\n"),
			(
				"inspect @DEFAULT_AUDIO_SINK@",
				"id 22, type PipeWire:Interface:Node",
			),
			("get-volume 22", "Volume: 0.97 [MUTED]"),
			("set-volume 22 100%", ""),
			("get-volume 22", "Volume: 1.00 [MUTED]"),
			(
				"inspect @DEFAULT_AUDIO_SINK@",
				"id 22, type PipeWire:Interface:Node",
			),
			("get-volume 22", "Volume: 0.03"),
			("set-volume 22 0%", ""),
			("get-volume 22", "Volume: 0.00"),
		]
		.into_iter();
		let mut step = |action| {
			change(action, |args| {
				let (command, output) = calls.next().unwrap();
				assert_eq!(args.join(" "), command);
				Ok(output.into())
			})
			.unwrap()
		};
		assert_eq!(step(Audio::Raise), ("Hlasitosť", Some(65)));
		assert_eq!(step(Audio::Raise), ("Stíšené", Some(100)));
		assert_eq!(step(Audio::Lower), ("Hlasitosť", Some(0)));
		assert_eq!(calls.next(), None);
	}

	#[test]
	fn toggles_output_and_microphone_independently() {
		let mut muted = [false; 2];
		let mut toggle = |action| {
			change(action, |args| match args {
				["inspect", "@DEFAULT_AUDIO_SINK@"] => Ok("id 0, type Node".into()),
				["inspect", "@DEFAULT_AUDIO_SOURCE@"] => Ok("id 1, type Node".into()),
				["get-volume", id] => Ok(if muted[id.parse::<usize>().unwrap()] {
					"Volume: 0.45 [MUTED]"
				} else {
					"Volume: 0.45"
				}
				.into()),
				["set-mute", id, value] => {
					muted[id.parse::<usize>().unwrap()] = *value == "1";
					Ok(String::new())
				}
				_ => panic!("{args:?}"),
			})
			.unwrap()
		};
		assert_eq!(toggle(Audio::Mute), ("Stíšené", None));
		assert_eq!(toggle(Audio::MuteMic), ("Mikrofón vypnutý", None));
		assert_eq!(toggle(Audio::Mute), ("Hlasitosť", Some(45)));
		assert_eq!(toggle(Audio::MuteMic), ("Mikrofón zapnutý", None));
	}

	#[test]
	fn no_feedback_for_missing_device_service_failure_or_unconfirmed_change() {
		for failed in 0..4 {
			let mut call = 0;
			assert!(
				change(Audio::Raise, |_| {
					if call == failed {
						return Err(io::ErrorKind::NotConnected.into());
					}
					call += 1;
					Ok(["id 42, type Node", "Volume: 0.50", ""][call - 1].into())
				})
				.is_err()
			);
		}
		for response in ["Volume: 0.50", "Volume: NaN", "Volume: 0.55 unknown", ""] {
			let mut replies = ["id 42, type Node", "Volume: 0.50", "", response].into_iter();
			assert!(change(Audio::Raise, |_| Ok(replies.next().unwrap().into())).is_err());
		}
	}
}
