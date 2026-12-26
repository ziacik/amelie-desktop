use super::{Desktop, Result};
use std::{
	ffi::OsStr,
	path::Path,
	process::{Command, Stdio},
};

impl Desktop {
	pub fn wallpaper_command(&mut self, display: &OsStr, helper: &Path) -> Result<Command> {
		// Each selection starts a new player. Give the supervisor's children a
		// private layer namespace so other clients can't replace the wallpaper.
		let mut bytes = [0; 16];
		getrandom::fill(&mut bytes).map_err(|e| e.to_string())?;
		let namespace = format!("amelie-wallpaper-{:032x}", u128::from_ne_bytes(bytes));
		let mut command = Command::new("/usr/bin/env");
		command
			.arg("--default-signal=INT,TERM,CHLD")
			.arg(helper)
			.env_remove("WAYLAND_SOCKET")
			.env("WAYLAND_DISPLAY", display)
			.env("AMELIE_WALLPAPER_NAMESPACE", &namespace)
			.stdin(Stdio::piped());
		self.wallpaper_namespace = Some(namespace);
		Ok(command)
	}
}

#[cfg(test)]
mod tests;
