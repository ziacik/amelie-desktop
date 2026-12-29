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
 login) if test -f "$PATH/offline"; then /bin/sleep 0.6; exit 1; fi; echo 'Logged in using ChatGPT' >&2 ;;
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

fn type_text(server: &mut Server<()>, question: &str) {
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
	type_text(server, question);
	chord(&mut server.state.desktop, &[37, 36]); // Ctrl+Enter
	settle(server);
	assert!(!request.exists());
	chord(&mut server.state.desktop, &[36]); // send once
	wait(server, |_| request.exists());
	if !answer.contains("launch") && !answer.contains("answer") {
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

#[test]
#[ignore = "requires built shell and surfaceless EGL"]
fn conversation_reviews_each_follow_up_and_forgets_it_on_reset() -> Result<()> {
	let dir = tempfile::tempdir()?;
	let root = dir.path();
	fixtures(root)?;
	let mut server = Server::bind(
		(),
		Signals::new(&[])?,
		root.join("display").display().to_string(),
	)?;
	server
		.events
		.handle()
		.insert_source(Timer::immediate(), |_, _, _| {
			TimeoutAction::ToDuration(Duration::from_millis(10))
		})?;
	server.state.desktop.configure_nested((960, 600).into(), 1);
	let _focus = ask(
		&mut server,
		root,
		"kolko je tucet",
		r#"{"action":"answer","text":"Dvanásť."}"#,
	)?;
	let request = root.join("request");
	fs::remove_file(&request)?;
	let mut renderer = capture::renderer()?;
	// A finished CLI process does not imply a committed Iced frame. Check
	// the footer and body on the actual 960x600 output before sending keys.
	let mut rendered =
		|server: &mut Server<()>, name: &str, ready: &dyn Fn(&[u8]) -> bool| -> Result<_> {
			let start = Instant::now();
			loop {
				let frame = capture::frame(&server.state.desktop, &mut renderer, name)?;
				if ready(&frame) {
					return Ok(frame);
				}
				assert!(start.elapsed() < Duration::from_secs(8), "{name}");
				settle(server);
			}
		};
	let pixel = |frame: &[u8], x: usize, y: usize| {
		<[u8; 3]>::try_from(&frame[(y * 960 + x) * 4..][..3]).unwrap()
	};
	let chat = |f: &[u8]| pixel(f, 240, 554) == [43, 69, 76]; // Ctrl+N
	rendered(&mut server, "focus-chat.png", &chat)?;
	type_text(&mut server, "a dva");
	chord(&mut server.state.desktop, &[37, 36]);
	settle(&mut server);
	rendered(&mut server, "focus-history.png", &|f| {
		pixel(f, 750, 548) == [117, 239, 208] && pixel(f, 500, 370) == [27, 51, 60]
	})?;
	chord(&mut server.state.desktop, &[9]);
	settle(&mut server);
	assert!(!request.exists());
	fs::write(
		root.join("response"),
		r#"{"action":"launch","app":"IntelliJ"}"#,
	)?;
	chord(&mut server.state.desktop, &[37, 36]);
	chord(&mut server.state.desktop, &[36]);
	wait(&mut server, |_| request.exists());
	// Only the second answer has a divider before the previous turn.
	rendered(&mut server, "focus-chat-follow-up.png", &|f| {
		chat(f) && (260..510).any(|y| pixel(f, 505, y) == [53, 73, 80])
	})?;
	assert!(
		fs::read_to_string(&request)?
			.ends_with("Ty\nkolko je tucet\n\nAmélie\nDvanásť.\n\nTy\na dva\n")
	);
	assert!(!root.join("launched").exists());
	assert!(
		server
			.state
			.desktop
			.launcher
			.as_ref()
			.unwrap()
			.preview
			.pending
			.is_none()
	);
	fs::remove_file(&request)?;
	chord(&mut server.state.desktop, &[37, 57]); // Ctrl+N
	let long = (1..=42)
		.map(|i| format!("Riadok {i}"))
		.collect::<Vec<_>>()
		.join("\n");
	fs::write(root.join("response"), long)?;
	type_text(&mut server, "nova otazka");
	chord(&mut server.state.desktop, &[37, 36]);
	chord(&mut server.state.desktop, &[36]);
	wait(&mut server, |_| request.exists());
	settle(&mut server);
	let fresh = fs::read_to_string(&request)?;
	assert!(fresh.ends_with("Ty\nnova otazka\n"));
	assert!(!fresh.contains("Dvanásť"));
	let long_answer = |f: &[u8]| chat(f) && pixel(f, 500, 370) == [27, 51, 60];
	let page = rendered(&mut server, "focus-chat-start.png", &long_answer)?;
	chord(&mut server.state.desktop, &[117]); // Page Down
	let body = 200 * 960 * 4..475 * 960 * 4;
	rendered(&mut server, "focus-chat-page.png", &|f| {
		long_answer(f)
			&& page[body.clone()]
				.iter()
				.zip(&f[body.clone()])
				.filter(|(a, b)| a != b)
				.count()
				> 2000
	})?;
	fs::remove_file(&request)?;
	fs::write(root.join("offline"), "")?;
	type_text(&mut server, "este raz");
	chord(&mut server.state.desktop, &[37, 36]);
	chord(&mut server.state.desktop, &[36]);
	// Escape while login is still pending cancels the request and remains
	// in chat. Wait for the actual error, including on busy CI machines.
	rendered(&mut server, "focus-chat-offline.png", &|f| {
		chat(f)
			&& f.as_chunks::<4>()
				.0
				.iter()
				.any(|p| p[..3] == [255, 171, 163])
	})?;
	assert!(!request.exists());
	chord(&mut server.state.desktop, &[9]); // back to local search
	rendered(&mut server, "focus-local-again.png", &|f| !chat(f))?;
	chord(&mut server.state.desktop, &[37, 38]); // select draft
	type_text(&mut server, "idea");
	settle(&mut server);
	assert!(!root.join("launched").exists());
	rendered(&mut server, "focus-offline-app.png", &|f| {
		!chat(f) && f.as_chunks::<4>().0.iter().any(|p| p[..3] == [37, 65, 74])
	})?;
	confirm(&mut server);
	wait(&mut server, |_| root.join("launched").exists());
	Ok(())
}

#[test]
#[ignore = "requires built shell, foot and surfaceless EGL"]
fn reviewed_layout_freezes_targets_and_can_stop_between_steps() -> Result<()> {
	let dir = tempfile::tempdir()?;
	let root = dir.path();
	fixtures(root)?;
	fs::write(
		root.join("applications/editor.desktop"),
		"[Desktop Entry]\nType=Application\nName=Editor\nCategories=TextEditor;\nExec=/usr/bin/foot\n",
	)?;
	let display = root.join("display");
	let mut server = Server::bind((), Signals::new(&[])?, display.display().to_string())?;
	server
		.events
		.handle()
		.insert_source(Timer::immediate(), |_, _, _| {
			TimeoutAction::ToDuration(Duration::from_millis(10))
		})?;
	server.state.desktop.configure_nested((1920, 600).into(), 2);
	let left = server.state.desktop.screens[0].id;
	let right = server.state.desktop.screens[1].id;
	let open = |server: &mut Server<()>, app: &str, title: &str, color: &str| {
		let count = server.state.desktop.windows.len();
		let client = TestClient(
			Command::new("foot")
				.env_remove("WAYLAND_SOCKET")
				.env("WAYLAND_DISPLAY", &display)
				.args([
					"-c",
					"/dev/null",
					"-a",
					app,
					"-T",
					title,
					"sh",
					"-c",
					r#"printf '\033]11;#%s\007\033[2J' "$1"; exec sleep 120"#,
					"sh",
					color,
				])
				.spawn()
				.unwrap(),
		);
		wait(server, |d| d.windows.len() == count + 1);
		(client, server.state.desktop.windows[count].id)
	};
	let close = |server: &mut Server<()>| {
		chord(&mut server.state.desktop, &[9]); // leave report or cancel review
		settle(server);
		chord(&mut server.state.desktop, &[9]); // leave Focus
		wait(server, |d| d.launcher.is_none() && d.exclusive.is_none());
	};
	let (_first, firefox) = open(&mut server, "firefox", "Inbox", "1856a0");
	let (_second, editor) = open(&mut server, "editor", "Notes", "b65618");
	server
		.state
		.desktop
		.manual(amelie_actions::Action::MoveWindowToOutput {
			window: editor,
			output: right,
		})
		.unwrap();
	let pair = |server: &mut Server<()>| {
		ask(
			server,
			root,
			"daj vedla seba firefox a editor",
			r#"{"action":"pair","left":"Firefox","right":"@editor"}"#,
		)
	};
	let _focus = pair(&mut server)?;
	let mut renderer = capture::renderer()?;
	settle(&mut server);
	capture::frame(&server.state.desktop, &mut renderer, "focus-plan.png")?;
	close(&mut server);
	assert!(
		server
			.state
			.desktop
			.windows
			.iter()
			.all(|w| w.placement == Placement::Floating)
	);

	let _focus = pair(&mut server)?;
	chord(&mut server.state.desktop, &[36]);
	wait(&mut server, |d| d.windows[0].placement == Placement::Left);
	chord(&mut server.state.desktop, &[9]); // stop before the second action
	for _ in 0..4 {
		settle(&mut server);
	}
	assert_eq!(server.state.desktop.windows[1].output, Some(right));
	assert_eq!(
		server.state.desktop.windows[1].placement,
		Placement::Floating
	);
	capture::frame(&server.state.desktop, &mut renderer, "focus-stopped.png")?;
	close(&mut server);

	let _focus = pair(&mut server)?;
	chord(&mut server.state.desktop, &[36]);
	wait(&mut server, |d| d.windows[1].placement == Placement::Right);
	settle(&mut server);
	assert!(server.state.desktop.exclusive.is_some());
	capture::frame(&server.state.desktop, &mut renderer, "focus-complete.png")?;
	close(&mut server);
	settle(&mut server);
	let d = &server.state.desktop;
	assert!(d.windows.iter().all(|w| w.output == Some(left)));
	let area = d.screens[0].rect.size;
	let a = d.windows[0].committed_bounds(area);
	let b = d.windows[1].committed_bounds(area);
	assert!(a.loc.x + a.size.w <= b.loc.x && b.loc.x >= area.w / 2);
	let pixels = capture::frame(d, &mut renderer, "focus-layout.png")?;
	let pixel = |x: usize| &pixels[(350 * 960 + x) * 4..][..3];
	assert_eq!(pixel(215), [24, 86, 160]);
	assert_eq!(pixel(735), [182, 86, 24]);

	let (_third, firefox2) = open(&mut server, "firefox", "Inbox", "986233");
	let all = |server: &mut Server<()>| {
		ask(
			server,
			root,
			"presun vsetky okna firefoxu na pravy monitor",
			r#"{"action":"move_all","app":"Firefox","output":"@right"}"#,
		)
	};
	let _focus = all(&mut server)?;
	let (_late, extra) = open(&mut server, "firefox", "Inbox", "559855");
	chord(&mut server.state.desktop, &[36]);
	wait(&mut server, |d| {
		d.windows.iter().filter(|w| w.output == Some(right)).count() == 2
	});
	settle(&mut server);
	close(&mut server);
	for w in &server.state.desktop.windows {
		let expected = if [firefox, firefox2].contains(&w.id) {
			right
		} else {
			left
		};
		assert_eq!(w.output, Some(expected));
	}
	assert_ne!(firefox2, extra);

	// Drop the second reviewed client after the first acknowledgment.
	server
		.state
		.desktop
		.manual(amelie_actions::Action::MoveWindowToOutput {
			window: firefox,
			output: left,
		})
		.unwrap();
	let _focus = all(&mut server)?;
	chord(&mut server.state.desktop, &[36]);
	wait(&mut server, |d| {
		d.windows
			.iter()
			.all(|w| w.id != extra || w.output == Some(right))
	});
	drop(_third);
	wait(&mut server, |d| !d.windows.iter().any(|w| w.id == firefox2));
	for _ in 0..5 {
		settle(&mut server);
	}
	capture::frame(&server.state.desktop, &mut renderer, "focus-partial.png")?;
	assert!(
		server
			.state
			.desktop
			.windows
			.iter()
			.any(|w| w.id == firefox && w.output == Some(left))
	);
	assert!(server.state.desktop.exclusive.is_some());
	close(&mut server);
	Ok(())
}
