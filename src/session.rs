use std::{
	io::{self, Read},
	os::{fd::OwnedFd, unix::net::UnixStream},
	process::Command,
	time::Duration,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
	Lock,
	Suspend,
	Logout,
	PowerOff,
}

fn lock(mut locker: Command) -> io::Result<()> {
	// swaylock writes a newline only once the compositor confirms the lock.
	let (mut signal, writer) = UnixStream::pair()?;
	signal.set_read_timeout(Some(Duration::from_secs(8)))?;
	let mut child = locker.stdout(OwnedFd::from(writer)).spawn()?;
	drop(locker);
	let mut ready = [0];
	signal.read_exact(&mut ready)?;
	if ready[0] != b'\n' || child.try_wait()?.is_some() {
		return Err(io::Error::other("Lock not confirmed"));
	}
	// Both the launcher and the shortcut helper exit, leaving swaylock running.
	Ok(())
}

impl Action {
	pub fn run(self) -> Result<(), &'static str> {
		match self {
			Self::Lock | Self::Suspend => {
				let mut locker = Command::new("/usr/bin/swaylock");
				locker.args([
					"-C",
					"/dev/null",
					"-c",
					"171619",
					"-i",
					"/usr/local/lib/amelie-desktop/montmartre.png",
					"--show-keyboard-layout",
					"-R",
					"1",
				]);
				lock(locker).map_err(|_| "Obrazovku sa nepodarilo zamknúť.")?;
				if self == Self::Suspend
					&& !Command::new("/usr/bin/systemctl")
						.arg("suspend")
						.status()
						.is_ok_and(|status| status.success())
				{
					return Err("Počítač sa nepodarilo uspať.");
				}
			}
			Self::Logout | Self::PowerOff => {
				let mut shutdown = Command::new("/usr/bin/hyprshutdown");
				if self == Self::PowerOff {
					shutdown.args(["--post-cmd", "/usr/bin/systemctl poweroff"]);
				}
				shutdown
					.spawn()
					.map_err(|_| "Nepodarilo sa spustiť hyprshutdown.")?;
			}
		}
		Ok(())
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn lock_requires_explicit_readiness() {
		for script in ["exit 0", "exit 1", "printf x"] {
			let mut locker = Command::new("sh");
			locker.args(["-c", script]);
			assert!(lock(locker).is_err());
		}
	}
}
