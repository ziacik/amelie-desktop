use std::process::Command;

pub(super) struct Display(String);

impl Display {
	pub(super) fn publish(socket: &str) -> Self {
		let display = Self(format!("WAYLAND_DISPLAY={socket}"));
		// Keep direct Wayland clients usable even if the session bus is unavailable.
		let mut command = Command::new("dbus-update-activation-environment");
		command.args(["--systemd", &display.0]);
		run(command);
		display
	}

	fn owns_display(&self, environment: &[u8]) -> bool {
		environment
			.split(|b| *b == b'\n')
			.any(|line| line == self.0.as_bytes())
	}
}

impl Drop for Display {
	fn drop(&mut self) {
		let Ok(manager) = Command::new("systemctl")
			.args(["--user", "show-environment"])
			.output()
		else {
			eprintln!("Nepodarilo sa overiť prostredie používateľskej relácie.");
			return;
		};
		if !manager.status.success() || !self.owns_display(&manager.stdout) {
			return;
		}
		// D-Bus can replace a value but cannot remove a variable.
		let mut bus = Command::new("dbus-update-activation-environment");
		bus.arg("WAYLAND_DISPLAY=");
		run(bus);
		let mut manager = Command::new("systemctl");
		manager.args(["--user", "unset-environment", "WAYLAND_DISPLAY"]);
		run(manager);
	}
}

fn run(mut command: Command) {
	if !command.status().is_ok_and(|status| status.success()) {
		eprintln!(
			"Nepodarilo sa aktualizovať WAYLAND_DISPLAY cez {}.",
			command.get_program().to_string_lossy()
		);
	}
}

#[test]
fn activation_lifecycle() {
	use std::{env, fs, os::unix::fs::PermissionsExt};

	// Run with private command stubs without changing the test runner's environment.
	if env::var_os("AMELIE_TEST_ACTIVATION").is_some() {
		drop(Display::publish("amelie-123"));
		drop(Display::publish("amelie-1234"));
		return;
	}
	let dir = tempfile::tempdir().unwrap();
	for name in ["dbus-update-activation-environment", "systemctl"] {
		let path = dir.path().join(name);
		fs::write(
			&path,
			r#"#!/bin/sh
echo "${0##*/} $*" >> calls
if [ "$2" = show-environment ]; then
	echo WAYLAND_DISPLAY=amelie-1234
fi
"#,
		)
		.unwrap();
		fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
	}
	let status = Command::new(env::current_exe().unwrap())
		.current_dir(dir.path())
		.env("PATH", dir.path())
		.env("AMELIE_TEST_ACTIVATION", "1")
		.args(["--exact", "standalone::activation::activation_lifecycle"])
		.status()
		.unwrap();
	assert!(status.success());
	assert_eq!(
		fs::read_to_string(dir.path().join("calls")).unwrap(),
		"dbus-update-activation-environment --systemd WAYLAND_DISPLAY=amelie-123\n\
		systemctl --user show-environment\n\
		dbus-update-activation-environment --systemd WAYLAND_DISPLAY=amelie-1234\n\
		systemctl --user show-environment\n\
		dbus-update-activation-environment WAYLAND_DISPLAY=\n\
		systemctl --user unset-environment WAYLAND_DISPLAY\n"
	);
}
