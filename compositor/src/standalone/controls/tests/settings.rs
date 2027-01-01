use super::*;
mod connections;
mod projection;
use crate::{
	Desktop, Result, Server,
	geometry::Rect,
	send_frames,
	tests::{capture, chord},
};
use amelie_desktop::audio::{volume, wpctl};
use amelie_desktop::volume::Cue;
use calloop::{
	signals::Signals,
	timer::{TimeoutAction, Timer},
};
use smithay::backend::{input::ButtonState, renderer::gles::GlesRenderer};

const OUT: &str = "@DEFAULT_AUDIO_SINK@";
const INPUT: &str = "@DEFAULT_AUDIO_SOURCE@";

fn accent(pixels: &[u8]) -> usize {
	pixels
		.as_chunks::<4>()
		.0
		.iter()
		.filter(|p| p[0..3] == [117, 239, 208])
		.count()
}

fn line(pixels: &[u8], y: usize, left: usize, right: usize) -> usize {
	accent(&pixels[(1440 * y + left) * 4..(1440 * y + right) * 4])
}

fn slider(d: &Desktop, renderer: &mut GlesRenderer) -> usize {
	let pixels = d
		.read_monitor(renderer, Rect::new((570, 495).into(), (465, 1).into()))
		.unwrap();
	accent(&pixels)
}

fn selected(d: &Desktop, renderer: &mut GlesRenderer, row: i32) -> bool {
	let label = Rect::new((1020, 340 + row * 52).into(), (80, 24).into());
	accent(&d.read_monitor(renderer, label).unwrap()) > 10
}

fn named(kind: &str, name: &str) -> bool {
	wpctl(&["inspect", kind]).is_ok_and(|s| s.contains(name))
}

fn presented(d: &Desktop) -> Option<Cue> {
	d.volume.as_ref().and_then(crate::volume::Volume::presented)
}

fn click(d: &mut Desktop, x: f64, y: f64) {
	d.pointer_motion((x, y).into(), 1);
	d.button(0x110, ButtonState::Pressed, 2);
	d.button(0x110, ButtonState::Released, 3);
}

#[track_caller]
fn wait(server: &mut Server<()>, mut ready: impl FnMut(&Desktop) -> bool) {
	let start = Instant::now();
	loop {
		server.dispatch().unwrap();
		let d = &server.state.desktop;
		send_frames(d, &d.screens[0]);
		if ready(d) {
			break;
		}
		assert!(
			start.elapsed() < Duration::from_secs(12),
			"windows {}, panel {}, locked {}",
			d.windows.len(),
			d.panel_pid.is_some(),
			d.locked()
		);
	}
}

fn settle(server: &mut Server<()>, ms: u64) {
	let now = Instant::now();
	wait(server, |_| now.elapsed() >= Duration::from_millis(ms));
}

#[test]
#[ignore = "scripts/test-audio.sh provides virtual devices and a temporary XDG catalog"]
fn settings_and_keys() -> Result<()> {
	let root = env::var("AMELIE_AUDIO_TEST")?;
	assert_eq!(root, env::var("XDG_RUNTIME_DIR")?);
	assert_eq!(root, env::var("HOME")?);
	let name = "amelie-audio-test".to_string();
	let mut controls = Controls::start(&name)?;
	let mut server = Server::bind((), Signals::new(&[])?, name)?;
	server
		.events
		.handle()
		.insert_source(Timer::immediate(), |_, _, _| {
			TimeoutAction::ToDuration(Duration::from_millis(12))
		})?;
	let d = &mut server.state.desktop;
	d.focus_mode = Some("smithay-focus");
	d.configure_nested((1440, 900).into(), 1);
	let mut renderer = capture::renderer()?;
	server.launch_panel()?;
	wait(&mut server, |d| !d.visible_layers.is_empty());
	settle(&mut server, 250);
	capture::frame(&server.state.desktop, &mut renderer, "sound-panel.png")?;
	click(&mut server.state.desktop, 354., 43.);
	wait(&mut server, |d| {
		d.windows.len() == 1 && d.panel_title.contains("Nastavenia")
	});
	wait(&mut server, |d| {
		(264..=272).contains(&slider(d, &mut renderer))
	});
	let d = &server.state.desktop;
	assert_eq!(d.origin(&d.windows[0]), (300, 214).into());
	assert!(selected(d, &mut renderer, 0));
	assert!(!selected(d, &mut renderer, 1));
	let before = capture::frame(d, &mut renderer, "sound-settings.png")?;
	let keyboard = server.state.desktop.seat.get_keyboard().unwrap();
	let focused = keyboard
		.current_focus()
		.expect("settings has keyboard focus");
	assert_eq!(volume(OUT)?, (60, false));
	chord(&mut server.state.desktop, &[23]);
	chord(&mut server.state.desktop, &[116]);
	let border = Rect::new((555, 381).into(), (525, 1).into());
	wait(&mut server, |d| {
		accent(&d.read_monitor(&mut renderer, border).unwrap()) > 500
	});
	assert!(named(OUT, "test.Speakers"));
	assert!(selected(&server.state.desktop, &mut renderer, 0));
	capture::frame(&server.state.desktop, &mut renderer, "sound-browse.png")?;
	controls.input(code(115), Pressed);
	controls.input(code(115), Released);
	wait(&mut server, |d| {
		presented(d) == Some(Cue::Volume(65)) && (285..=293).contains(&slider(d, &mut renderer))
	});
	assert_eq!(volume(OUT)?, (65, false));
	assert_eq!(keyboard.current_focus(), Some(focused));
	let d = &server.state.desktop;
	let live = capture::frame(d, &mut renderer, "sound-volume.png")?;
	assert!((110..=116).contains(&line(&live, 840, 560, 880)));
	assert!((285..=293).contains(&line(&live, 495, 570, 1035)));
	assert!(
		(26..58).any(|y| {
			let range = (1440 * y + 927) * 4..(1440 * y + 1008) * 4;
			before[range.clone()] != live[range]
		}),
		"the panel did not update its volume"
	);
	let overlay = Rect::new((560, 812).into(), (320, 56).into());
	assert_eq!(accent(&d.read_monitor(&mut renderer, overlay)?), 0);
	wait(&mut server, |d| {
		d.volume
			.as_ref()
			.and_then(crate::volume::Volume::timeout)
			.is_none()
	});
	let gone = capture::frame(&server.state.desktop, &mut renderer, "sound-after.png")?;
	assert_eq!(line(&gone, 840, 560, 880), 0);
	chord(&mut server.state.desktop, &[36]);
	wait(&mut server, |d| selected(d, &mut renderer, 1));
	assert!(named(OUT, "test.Headphones"));
	capture::frame(&server.state.desktop, &mut renderer, "sound-changed.png")?;
	// Keyboard repeats combine before the next worker readback. A mute must
	// still apply to that device after the volume change.
	for key in [23, 113, 113, 113, 23, 65] {
		chord(&mut server.state.desktop, &[key]);
	}
	wait(&mut server, |_| volume(OUT).ok() == Some((64, true)));
	click(&mut server.state.desktop, 405., 376.);
	wait(&mut server, |d| {
		selected(d, &mut renderer, 0) && (264..=272).contains(&slider(d, &mut renderer))
	});
	click(&mut server.state.desktop, 740., 405.);
	wait(&mut server, |d| selected(d, &mut renderer, 1));
	assert!(named(INPUT, "test.Headset"));
	click(&mut server.state.desktop, 1040., 552.);
	let switch = Rect::new((1050, 546).into(), (46, 16).into());
	wait(&mut server, |d| {
		presented(d) == Some(Cue::Microphone(false))
			&& accent(&d.read_monitor(&mut renderer, switch).unwrap()) > 80
	});
	assert_eq!(volume(INPUT)?, (67, true));
	assert_eq!(volume(OUT)?, (64, true));
	controls.input(code(248), Pressed);
	controls.input(code(248), Released);
	wait(&mut server, |d| {
		presented(d) == Some(Cue::Microphone(true))
			&& accent(&d.read_monitor(&mut renderer, switch).unwrap()) == 0
	});
	assert_eq!(volume(INPUT)?, (67, false));
	click(&mut server.state.desktop, 810., 495.);
	wait(&mut server, |_| {
		volume(INPUT).is_ok_and(|(level, muted)| !muted && (49..=53).contains(&level))
	});
	wait(&mut server, |d| {
		matches!(presented(d), Some(Cue::Input(49..=53)))
			&& (217..=239).contains(&slider(d, &mut renderer))
	});
	let mic = capture::frame(&server.state.desktop, &mut renderer, "sound-microphone.png")?;
	assert!((84..=94).contains(&line(&mic, 840, 560, 880)));
	chord(&mut server.state.desktop, &[9]);
	wait(&mut server, |d| d.windows.is_empty());
	chord(&mut server.state.desktop, &[133]);
	wait(&mut server, |d| d.exclusive.is_some());
	for key in [57, 38, 39, 28, 38, 55, 26, 57, 31, 38] {
		chord(&mut server.state.desktop, &[key]);
	}
	settle(&mut server, 260);
	capture::frame(&server.state.desktop, &mut renderer, "sound-focus.png")?;
	chord(&mut server.state.desktop, &[36]);
	wait(&mut server, |d| {
		d.launcher.is_none() && d.windows.len() == 1 && d.panel_title == "Nastavenia"
	});
	wait(&mut server, |d| selected(d, &mut renderer, 1));
	click(&mut server.state.desktop, 1100., 259.);
	wait(&mut server, |d| d.windows.is_empty());
	server
		.state
		.desktop
		.panel_channel
		.take()
		.unwrap()
		.shutdown(std::net::Shutdown::Write)?;
	wait(&mut server, |d| d.panel_pid.is_none());
	Ok(())
}

#[test]
#[ignore = "scripts/test-audio.sh provides an isolated panel and no system bus"]
fn panel_suspend() -> Result<()> {
	let root = env::var("AMELIE_AUDIO_TEST")?;
	assert_eq!(root, env::var("XDG_RUNTIME_DIR")?);
	assert_eq!(root, env::var("HOME")?);
	assert_eq!(
		env::var("DBUS_SYSTEM_BUS_ADDRESS")?,
		format!("unix:path={root}/no-system-bus")
	);
	assert!(!std::path::Path::new(&root).join("no-system-bus").exists());

	let mut renderer = capture::renderer()?;
	for (width, x, name) in [
		(1440, 596., "panel-suspend.png"),
		(540, 172., "panel-moon.png"),
	] {
		let mut server = Server::bind((), Signals::new(&[])?, format!("amelie-power-{width}"))?;
		server
			.events
			.handle()
			.insert_source(Timer::immediate(), |_, _, _| {
				TimeoutAction::ToDuration(Duration::from_millis(12))
			})?;
		let d = &mut server.state.desktop;
		d.focus_mode = Some("smithay-focus");
		d.configure_nested((width, 600).into(), 1);
		server.start_desktop_panel(|_| panic!("no system service in this fixture"))?;
		wait(&mut server, |d| !d.visible_layers.is_empty());
		settle(&mut server, 300);
		capture::frame(&server.state.desktop, &mut renderer, name)?;
		click(&mut server.state.desktop, x, 43.);
		// Locking alone would leave this fixture blank. The banner proves
		// the actual panel request reached the suspend worker and failed safely.
		wait(&mut server, |d| {
			d.locked()
				&& d.lock_notice(&mut renderer, d.screens[0].rect)
					.unwrap()
					.is_some()
		});
		assert!(!server.state.desktop.quit);
		server
			.state
			.desktop
			.panel_channel
			.take()
			.unwrap()
			.shutdown(std::net::Shutdown::Write)?;
		wait(&mut server, |d| d.panel_pid.is_none());
	}
	Ok(())
}
