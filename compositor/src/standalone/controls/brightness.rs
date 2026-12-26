use super::Key;
use std::{fs, io, path::Path, process::Command};

fn target(key: Key, current: u32, max: u32) -> u32 {
	// Keep the panel lit at the bottom of its range, even on coarse hardware.
	let step = (f64::from(max) / 20.).round().max(1.) as u32;
	match key {
		Key::Dim => current.saturating_sub(step).max(1),
		Key::Brighten => current.saturating_add(step).min(max),
		Key::DimKeyboard => current.saturating_sub(1),
		Key::BrightenKeyboard => current.saturating_add(1).min(max),
		Key::ToggleKeyboard if current == 0 => max,
		Key::ToggleKeyboard => 0,
	}
}

fn read(path: &Path) -> io::Result<u32> {
	fs::read_to_string(path)?
		.trim()
		.parse()
		.map_err(io::Error::other)
}

pub(super) fn adjust(key: Key) -> io::Result<(&'static str, u32)> {
	change(
		key,
		Path::new("/sys/class"),
		Path::new("/usr/bin/brightnessctl"),
	)
}

pub(super) fn change(key: Key, root: &Path, program: &Path) -> io::Result<(&'static str, u32)> {
	let (class, label) = match key {
		Key::Dim | Key::Brighten => ("backlight", "Jas"),
		_ => ("leds", "Klávesnica"),
	};
	let name = fs::read_dir(root.join(class))?
		.filter_map(Result::ok)
		.map(|entry| entry.file_name())
		.filter(|name| class == "backlight" || name.to_string_lossy().contains("kbd_backlight"))
		.min()
		.ok_or(io::ErrorKind::NotFound)?;
	let device = root.join(class).join(&name);
	let max = read(&device.join("max_brightness"))?;
	let path = device.join("brightness");
	let current = read(&path)?;
	if max == 0 || current > max {
		return Err(io::ErrorKind::InvalidData.into());
	}
	let level = target(key, current, max);
	if level != current {
		let status = Command::new(program)
			.args(["-q", "-c", class, "-d"])
			.arg(&name)
			.arg("set")
			.arg(level.to_string())
			.status()?;
		if !status.success() || read(&path)? != level {
			return Err(io::Error::other("Zariadenie nepotvrdilo zmenu jasu."));
		}
	}
	Ok((
		label,
		(100. * f64::from(level) / f64::from(max)).round() as u32,
	))
}
