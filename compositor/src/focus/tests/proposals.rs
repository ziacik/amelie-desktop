use super::*;
use crate::{geometry::Placement, tests::dialog_client};
use std::os::unix::fs::{PermissionsExt, symlink};

// The only executable named codex on the child's PATH is this offline double.
fn fixtures(root: &Path) -> Result<()> {
	fs::create_dir(root.join("applications"))?;
	fs::write(
		root.join("applications/foot.desktop"),
		"[Desktop Entry]\nType=Application\nName=Foot\nCategories=TerminalEmulator;\nExec=/usr/bin/foot\n",
	)?;
	fs::write(
		root.join("applications/idea.desktop"),
		format!(
			"[Desktop Entry]\nType=Application\nName=IntelliJ IDEA\nExec=/usr/bin/touch {}/launched\n",
			root.display()
		),
	)?;
	symlink("/usr/bin/gio", root.join("gio"))?;
	let fake = root.join("codex");
	fs::write(
		&fake,
		r#"#!/bin/sh
case "$1" in
 login) echo 'Logged in using ChatGPT' >&2 ;;
 exec) /bin/cat > "$PATH/request"; /bin/cat "$PATH/response" ;;
 *) exit 1 ;;
esac
"#,
	)?;
	fs::set_permissions(fake, fs::Permissions::from_mode(0o700))?;
	Ok(())
}

fn settle(server: &mut Server<()>) {
	let start = Instant::now();
	wait(server, |_| start.elapsed() > Duration::from_millis(300));
}

fn ask(server: &mut Server<()>, root: &Path, question: &str, answer: &str) -> Result<TestClient> {
	let (channel, input) = UnixStream::pair()?;
	let client = TestClient(
		Command::new(Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/debug/amelie-desktop"))
			.arg("codex")
			.env_remove("WAYLAND_SOCKET")
			.env("PATH", root)
			.env("XDG_RUNTIME_DIR", root)
			.env("XDG_DATA_HOME", root)
			.env("XDG_DATA_DIRS", root)
			.env("XDG_STATE_HOME", root)
			.env("XDG_CONFIG_HOME", root)
			.env("WAYLAND_DISPLAY", "display")
			.env("ICED_BACKEND", "tiny-skia")
			.env("AMELIE_REDUCED_MOTION", "1")
			.stdin(OwnedFd::from(input))
			.spawn()?,
	);
	server.attach_focus(channel, client.0.id())?;
	wait(server, |d| {
		d.launcher.as_ref().is_some_and(|l| l.last.is_some())
	});
	let request = root.join("request");
	if request.exists() {
		fs::remove_file(&request)?;
	}
	fs::write(root.join("response"), answer)?;
	for letter in question.chars() {
		let key = [
			(24, "qwertyuiop"),
			(38, "asdfghjkl"),
			(52, "zxcvbnm"),
			(65, " "),
		]
		.into_iter()
		.find_map(|(start, row)| row.find(letter).map(|pos| start + pos as u32))
		.unwrap();
		chord(&mut server.state.desktop, &[key]);
	}
	chord(&mut server.state.desktop, &[37, 36]); // Ctrl+Enter
	settle(server);
	assert!(!request.exists());
	chord(&mut server.state.desktop, &[36]); // send once
	wait(server, |_| request.exists());
	if !answer.contains("launch") {
		wait(server, |d| {
			d.launcher
				.as_ref()
				.is_some_and(|l| l.preview.pending.is_some())
		});
	}
	settle(server);
	let shared = fs::read_to_string(request)?;
	assert_eq!(shared.lines().last(), Some(question));
	assert!(!shared.contains("Secret"));
	assert!(!shared.contains("Dialóg"));
	Ok(client)
}

fn confirm(server: &mut Server<()>) {
	chord(&mut server.state.desktop, &[36]);
	wait(server, |d| d.exclusive.is_none() && d.launcher.is_none());
}

#[test]
#[ignore = "requires built shell, GTK, foot and surfaceless EGL"]
fn reviewed_operations_keep_local_targets_and_recheck_the_display() -> Result<()> {
	let dir = tempfile::tempdir()?;
	let root = dir.path();
	fixtures(root)?;
	let display = root.join("display");
	let mut server = Server::bind((), Signals::new(&[])?, display.display().to_string())?;
	server
		.events
		.handle()
		.insert_source(Timer::immediate(), |_, _, _| {
			TimeoutAction::ToDuration(Duration::from_millis(10))
		})?;
	server.state.desktop.configure_nested((1920, 600).into(), 2);
	let _terminal = TestClient(
		Command::new("foot")
			.env_remove("WAYLAND_SOCKET")
			.env("WAYLAND_DISPLAY", &display)
			.args([
				"-c",
				"/dev/null",
				"-a",
				"foot",
				"-T",
				"Secret",
				"sleep",
				"120",
			])
			.spawn()?,
	);
	wait(&mut server, |d| d.windows.len() == 1);
	let terminal = server.state.desktop.windows[0].id;
	let _gtk = dialog_client(root, &display);
	wait(&mut server, |d| d.windows.len() == 2);
	let gtk = server.state.desktop.windows[1].id;
	let _focus = ask(
		&mut server,
		root,
		"zvacsi aktualne okno",
		r#"{"action":"maximize","window":"@active"}"#,
	)?;
	assert_eq!(
		server.state.desktop.windows[1].placement,
		Placement::Floating
	);
	confirm(&mut server);
	assert_eq!(server.state.desktop.windows[1].id, gtk);
	assert_eq!(
		server.state.desktop.windows[1].placement,
		Placement::Maximized
	);

	let _focus = ask(
		&mut server,
		root,
		"prepni do terminalu",
		r#"{"action":"activate","window":"@terminal"}"#,
	)?;
	assert_eq!(server.state.desktop.windows[1].id, gtk);
	confirm(&mut server);
	assert_eq!(server.state.desktop.windows[1].id, terminal);

	let move_right = r#"{"action":"move","window":"Foot","output":"@right"}"#;
	let _focus = ask(
		&mut server,
		root,
		"presun foot na pravy monitor",
		move_right,
	)?;
	let mut renderer = capture::renderer()?;
	capture::frame(&server.state.desktop, &mut renderer, "focus-move.png")?;
	assert!(
		server
			.state
			.desktop
			.launcher
			.as_ref()
			.unwrap()
			.preview
			.pending
			.is_some()
	);
	let first = server.state.desktop.screens[0].id;
	server.state.desktop.configure_nested((960, 600).into(), 1);
	server.state.desktop.configure_nested((1920, 600).into(), 2);
	chord(&mut server.state.desktop, &[36]);
	wait(&mut server, |d| {
		d.launcher
			.as_ref()
			.is_some_and(|l| l.preview.pending.is_none())
	});
	settle(&mut server);
	assert_eq!(server.state.desktop.windows[1].output, Some(first));
	assert!(server.state.desktop.exclusive.is_some());
	chord(&mut server.state.desktop, &[9]);
	wait(&mut server, |d| d.launcher.is_none());

	let _focus = ask(
		&mut server,
		root,
		"presun foot na pravy monitor",
		move_right,
	)?;
	confirm(&mut server);
	let right = server.state.desktop.screens[1].id;
	assert_eq!(server.state.desktop.windows[1].output, Some(right));
	let _focus = ask(
		&mut server,
		root,
		"otvor intellij",
		r#"{"action":"launch","app":"IntelliJ"}"#,
	)?;
	assert!(!root.join("launched").exists());
	confirm(&mut server);
	wait(&mut server, |_| root.join("launched").exists());
	Ok(())
}
