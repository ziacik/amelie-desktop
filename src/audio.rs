//! Bounded PipeWire commands used by the panel, settings and hardware keys.
//! Run these on a worker, never on a compositor or UI event loop.
use std::{
	io,
	process::{Command, Stdio},
};

pub fn wpctl(args: &[&str]) -> io::Result<String> {
	let output = run("/usr/bin/wpctl", args)?;
	String::from_utf8(output).map_err(io::Error::other)
}

pub fn nodes() -> io::Result<Vec<u8>> {
	run("/usr/bin/pw-dump", &["-N"])
}

fn run(binary: &str, args: &[&str]) -> io::Result<Vec<u8>> {
	let output = Command::new("/usr/bin/timeout")
		.args(["-k", "1", "2", binary])
		.args(args)
		.stdin(Stdio::null())
		.env("LC_ALL", "C")
		.output()?;
	if !output.status.success() {
		return Err(io::Error::other(format!(
			"{binary} {}: {}",
			args[0], output.status
		)));
	}
	Ok(output.stdout)
}

pub fn parse_volume(raw: &str) -> io::Result<(u32, bool)> {
	let invalid = || io::Error::from(io::ErrorKind::InvalidData);
	let value = raw.trim().strip_prefix("Volume: ").ok_or_else(invalid)?;
	let level = value.strip_suffix(" [MUTED]").unwrap_or(value);
	let volume = level.parse::<f64>().map_err(|_| invalid())?;
	if !volume.is_finite() || volume < 0. {
		return Err(invalid());
	}
	Ok(((volume * 100.).round() as u32, level != value))
}

pub fn volume(id: &str) -> io::Result<(u32, bool)> {
	parse_volume(&wpctl(&["get-volume", id])?)
}
