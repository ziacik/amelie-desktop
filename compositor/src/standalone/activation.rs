use std::process::Command;

const DESKTOP: [&str; 2] = ["XDG_CURRENT_DESKTOP=Amelie", "XDG_SESSION_DESKTOP=amelie"];

pub(super) struct Display(String);

impl Display {
	pub(super) fn publish(socket: &str) -> Self {
		let display = Self(format!("WAYLAND_DISPLAY={socket}"));
		// Keep direct Wayland clients usable even if the session bus is unavailable.
		let mut command = Command::new("dbus-update-activation-environment");
		command.args(["--systemd", &display.0]).args(DESKTOP);
		run(command);
		display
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
		let contains = |entry: &str| {
			manager
				.stdout
				.split(|b| *b == b'\n')
				.any(|line| line == entry.as_bytes())
		};
		if !manager.status.success() || !contains(&self.0) {
			return;
		}
		// D-Bus can replace a value but cannot remove a variable.
		let mut bus = Command::new("dbus-update-activation-environment");
		let mut manager = Command::new("systemctl");
		manager.args(["--user", "unset-environment", "WAYLAND_DISPLAY"]);
		bus.arg("WAYLAND_DISPLAY=");
		for entry in DESKTOP {
			if contains(entry) {
				let (name, _) = entry.split_once('=').unwrap();
				bus.arg(format!("{name}="));
				manager.arg(name);
			}
		}
		run(bus);
		run(manager);
	}
}

fn run(mut command: Command) {
	if !command.status().is_ok_and(|status| status.success()) {
		eprintln!(
			"Nepodarilo sa aktualizovať prostredie relácie cez {}.",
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
	echo XDG_CURRENT_DESKTOP=Amelie
	echo XDG_SESSION_DESKTOP=amelie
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
		"dbus-update-activation-environment --systemd WAYLAND_DISPLAY=amelie-123 XDG_CURRENT_DESKTOP=Amelie XDG_SESSION_DESKTOP=amelie\n\
		systemctl --user show-environment\n\
		dbus-update-activation-environment --systemd WAYLAND_DISPLAY=amelie-1234 XDG_CURRENT_DESKTOP=Amelie XDG_SESSION_DESKTOP=amelie\n\
		systemctl --user show-environment\n\
		dbus-update-activation-environment WAYLAND_DISPLAY= XDG_CURRENT_DESKTOP= XDG_SESSION_DESKTOP=\n\
		systemctl --user unset-environment WAYLAND_DISPLAY XDG_CURRENT_DESKTOP XDG_SESSION_DESKTOP\n"
	);
}
