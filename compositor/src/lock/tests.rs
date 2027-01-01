mod pointer;
use super::*;
use crate::{
	new_desktop, render, send_frames,
	tests::{chord, map_terminal},
};
use smithay::{
	backend::{
		allocator::Fourcc,
		egl::{EGLContext, EGLDisplay, native::EGLSurfacelessDisplay},
		renderer::{
			Bind, ExportMem, Offscreen,
			gles::{GlesRenderbuffer, GlesRenderer},
		},
	},
	input::keyboard::Keycode,
	reexports::wayland_server::{Display, ListeningSocket},
	utils::{Rectangle, Transform},
};
use std::{env, path::Path, thread};

#[test]
fn failed_launch_stays_locked_and_bounds_retries() {
	let display = Display::<Desktop>::new().unwrap();
	let mut d = new_desktop(display.handle()).unwrap();
	d.configure_nested((960, 600).into(), 1);
	d.focus_mode = Some("smithay-focus");
	d.request_lock();
	for _ in 0..4 {
		d.check_locker(|| Ok(Command::new("/no-such-directory/amelie-lock")));
		d.unlock();
		assert!(d.locked() && d.lock_client().is_none());
	}
	assert_eq!(d.guard.as_ref().unwrap().attempts, 2);
	chord(&mut d, &[133, 46]);
	assert_eq!(d.guard.as_ref().unwrap().attempts, 0);
	assert!(d.locked());
}

#[test]
#[ignore = "scripts/test-video.sh provides the private PAM stack and synthetic clip"]
fn lock_on_smithay() -> Result<()> {
	let wrapper = env::var("AMELIE_TEST_PAM_WRAPPER")?;
	let pam = env::var("AMELIE_TEST_PAM_DIR")?;
	let config = env::var("AMELIE_TEST_CONFIG")?;
	assert!(Path::new(&wrapper).is_file() && Path::new(&pam).join("system-auth").is_file());
	let still = tempfile::tempdir()?;
	let use_still = std::cell::Cell::new(false);
	let command = || {
		let mut cmd =
			Command::new(Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/amelie-lock"));
		cmd.env(
			"XDG_CONFIG_HOME",
			if use_still.get() {
				still.path()
			} else {
				Path::new(&config)
			},
		)
		.env("LD_PRELOAD", &wrapper)
		.env("PAM_WRAPPER", "1")
		.env("PAM_WRAPPER_SERVICE_DIR", &pam);
		Ok(cmd)
	};
	let dir = tempfile::tempdir()?;
	let path = dir.path().join("display");
	let socket = ListeningSocket::bind_absolute(path.clone())?;
	let mut display = Display::<Desktop>::new()?;
	let mut d = new_desktop(display.handle())?;
	d.focus_mode = Some("smithay-focus");
	d.configure_nested((1440, 480).into(), 3);
	let _terminal = map_terminal(&socket, &path, &mut display, &mut d);
	let keyboard = d.seat.get_keyboard().unwrap();
	let saved = keyboard.current_focus().unwrap();
	chord(&mut d, &[133, 65]);
	assert_eq!(keyboard.modifier_state().serialized.layout_effective, 1);
	d.pointer_motion((200., 220.).into(), 0);
	chord(&mut d, &[133, 46]);
	let (attempt, suspended) = suspend::arm_test(&mut d);
	chord(&mut d, &[133, 65]);
	assert_eq!(keyboard.modifier_state().serialized.layout_effective, 0);
	assert!(d.locked() && keyboard.current_focus().is_none());
	assert!(d.screens.iter().all(|s| d.paint_order(s).next().is_none()));
	assert!(d.seat.get_pointer().unwrap().current_focus().is_none());
	let _late_terminal = map_terminal(&socket, &path, &mut display, &mut d);
	assert!(keyboard.current_focus().is_none() && d.front_to_back().next().is_none());
	let mut dispatch = |d: &mut Desktop| -> Result<()> {
		d.dispatch_clients(&mut display)?;
		d.check_locker(command);
		display.flush_clients()?;
		thread::sleep(Duration::from_millis(8));
		Ok(())
	};
	let wait = |d: &mut Desktop,
	            dispatch: &mut dyn FnMut(&mut Desktop) -> Result<()>,
	            ready: &dyn Fn(&Desktop) -> bool|
	 -> Result<()> {
		let start = Instant::now();
		while !ready(d) {
			assert!(
				start.elapsed() < Duration::from_secs(12),
				"locker timed out"
			);
			dispatch(d)?;
		}
		Ok(())
	};
	let mapped = |d: &Desktop| d.screens.iter().all(|s| s.lock_root().is_some());
	wait(&mut d, &mut dispatch, &mapped)?;
	let first = d.lock_client().unwrap().clone();
	d.confirm_lock([Some(&first), None, Some(&first)].into_iter());
	d.check_suspend(true);
	assert!(suspended.is_empty());
	assert!(keyboard.current_focus().is_none());
	d.confirm_lock([Some(&first); 3].into_iter());
	d.check_suspend(false);
	assert!(keyboard.current_focus().is_none() && suspended.is_empty());
	let start = Instant::now();
	while suspended.is_empty() {
		assert!(
			start.elapsed() < Duration::from_secs(8),
			"missing locker acknowledgment"
		);
		dispatch(&mut d)?;
		d.check_suspend(true);
	}
	suspended.try_recv().unwrap();
	d.check_suspend(true);
	d.unlock();
	assert!(d.locked() && suspended.is_empty() && keyboard.current_focus().is_none());
	d.configure_nested((1440, 480).into(), 2);
	assert!(d.suspend_event(suspend::Event::Finished(attempt, Ok(()))));
	assert!(d.locked() && d.front_to_back().next().is_none());
	d.configure_nested((1440, 480).into(), 3);
	assert!(d.paint_order(&d.screens[2]).next().is_none());
	wait(&mut d, &mut dispatch, &mapped)?;
	assert_eq!(keyboard.current_focus().as_ref(), d.screens[0].lock_root());

	// SAFETY: this test owns a surfaceless EGL context on this thread.
	let egl = unsafe { EGLDisplay::new(EGLSurfacelessDisplay)? };
	let context = EGLContext::new(&egl)?;
	let mut renderer = unsafe { GlesRenderer::new(context)? };
	let mut observe =
		|d: &mut Desktop, dispatch: &mut dyn FnMut(&mut Desktop) -> Result<()>| -> Result<()> {
			let start = Instant::now();
			let mut seen = vec![vec![]; d.screens.len()];
			while seen.iter().any(|colors| colors.len() < 3) {
				assert!(
					start.elapsed() < Duration::from_secs(18),
					"lock frames {seen:?}"
				);
				dispatch(d)?;
				assert!(d.locked() && d.front_to_back().next().is_none());
				let redraw = std::mem::take(&mut d.redraw);
				for (index, colors) in seen.iter_mut().enumerate() {
					let dirty = std::mem::take(&mut d.screens[index].frame_dirty);
					if !dirty && !redraw {
						continue;
					}
					let s = &d.screens[index];
					let Some(root) = s.lock_root() else { continue };
					assert!(d.paint_order(s).eq([(root, s.rect.loc)]));
					let size = s.rect.size.to_buffer(1, Transform::Normal);
					let mut target: GlesRenderbuffer =
						renderer.create_buffer(Fourcc::Abgr8888, size)?;
					let mut frame = renderer.bind(&mut target)?;
					let _ = render(
						d,
						&mut renderer,
						&mut frame,
						s.rect,
						Transform::Normal,
						None,
					)?;
					let mapping = renderer.copy_framebuffer(
						&frame,
						Rectangle::from_size(size),
						Fourcc::Abgr8888,
					)?;
					let pixels = renderer.map_texture(&mapping)?;
					// The face dims the video but its clock must stay on top.
					let [r, g, b, _] = pixels.as_chunks::<4>().0[0];
					let channel = if r > 115 && b < 40 && g < 40 {
						Some(0)
					} else if b > 115 && r < 40 && g < 40 {
						Some(2)
					} else {
						None
					};
					if let Some(channel) = channel
						&& colors.last() != Some(&channel)
					{
						assert!(
							pixels
								.as_chunks::<4>()
								.0
								.iter()
								.any(|p| p[0] > 230 && p[1] > 230 && p[2] > 230)
						);
						colors.push(channel);
					}
					send_frames(d, s);
				}
			}
			println!("Animated lock frames: {seen:?}");
			Ok(())
		};
	observe(&mut d, &mut dispatch)?;
	// Enter the incorrect fixture password, then keep checking animation.
	for key in [25, 27, 32, 57, 42, 36] {
		chord(&mut d, &[key]);
	}
	observe(&mut d, &mut dispatch)?;
	d.configure_nested((1440, 480).into(), 2);
	observe(&mut d, &mut dispatch)?;
	d.configure_nested((1440, 480).into(), 3);
	assert!(d.paint_order(&d.screens[2]).next().is_none());
	observe(&mut d, &mut dispatch)?;
	d.set_outputs(vec![]);
	assert!(d.locked() && keyboard.current_focus().is_none());
	d.configure_nested((1440, 480).into(), 3);
	observe(&mut d, &mut dispatch)?;
	assert_eq!(keyboard.current_focus().as_ref(), d.screens[0].lock_root());
	d.guard
		.as_mut()
		.unwrap()
		.locker
		.as_mut()
		.unwrap()
		.child
		.kill()?;
	wait(&mut d, &mut dispatch, &|d| d.lock_client() != Some(&first))?;
	assert!(d.locked() && keyboard.current_focus().is_none());
	assert!(d.screens.iter().all(|s| d.paint_order(s).next().is_none()));
	wait(&mut d, &mut dispatch, &mapped)?;
	d.confirm_lock([Some(&first); 3].into_iter());
	assert!(keyboard.current_focus().is_none());
	let second = d.lock_client().unwrap().clone();
	d.confirm_lock([Some(&second); 3].into_iter());
	observe(&mut d, &mut dispatch)?;
	let (tx, events) = calloop::channel::channel();
	let (_login, sent) = suspend::private_login(tx.clone());
	suspend::prepare_buttons(tx.clone());
	d.suspend_events = Some(tx);
	locked_suspend(&mut d, &mut renderer, &mut dispatch, &events, &sent)?;
	// Keep Enter held through successful PAM authentication.
	for key in [38, 58, 26, 46, 31, 26, 28, 26, 39, 28] {
		chord(&mut d, &[key]);
	}
	d.key(Keycode::new(36), KeyState::Pressed, 3);
	wait(&mut d, &mut dispatch, &|d| !d.locked())?;
	assert_eq!(keyboard.modifier_state().serialized.layout_effective, 1);
	assert_eq!(keyboard.current_focus(), Some(saved));
	assert!(keyboard.pressed_keys().is_empty());
	d.key(Keycode::new(36), KeyState::Released, 4);
	assert!(d.consumed.is_empty());
	assert!(d.screens.iter().all(|s| s.lock_surface.is_none()));

	// A fresh still lock must render the same action without animation,
	// and retain keyboard editing after leaving the action with Escape.
	use_still.set(true);
	d.configure_nested((1200, 720).into(), 1);
	let (cycle, delay) = suspend::simulate_prepare(&mut d);
	assert!(d.suspending() && d.locked() && keyboard.current_focus().is_none());
	assert!(d.front_to_back().next().is_none());
	let opaque = crate::tests::capture::frame(&d, &mut renderer, "external-sleep-guard.png")?;
	assert!(
		opaque
			.as_chunks::<4>()
			.0
			.iter()
			.all(|p| p[..3] == [16, 35, 42])
	);
	let protection = d.protection();
	assert!(!d.check_protection([protection.as_ref()].into_iter()));
	delay.try_recv().unwrap();
	wait(&mut d, &mut dispatch, &mapped)?;
	let third = d.lock_client().unwrap().clone();
	d.confirm_lock([Some(&third)].into_iter());
	assert!(keyboard.current_focus().is_none());
	assert!(d.suspend_event(suspend::Event::Resume(cycle)));
	let start = Instant::now();
	loop {
		dispatch(&mut d)?;
		d.check_suspend(true);
		assert!(start.elapsed() < Duration::from_secs(8));
		if d.lock_button_available()
			&& (std::mem::take(&mut d.redraw) || std::mem::take(&mut d.screens[0].frame_dirty))
		{
			let frame =
				crate::tests::capture::frame(&d, &mut renderer, "locked-suspend-still.png")?;
			if frame
				.as_chunks::<4>()
				.0
				.iter()
				.take(1200 * 200)
				.filter(|p| p[0] > 80 && p[1] < 40)
				.count()
				> 2000
			{
				break;
			}
		}
	}
	// A pre-sleep PAM result already queued at the time of a fast
	// prepare/resume pair cannot unlock under a new keyboard focus.
	let old = keyboard.last_enter().unwrap();
	chord(&mut d, &[25]);
	let (cycle, delay) = suspend::simulate_prepare(&mut d);
	let protected = d.protection();
	assert!(d.check_protection([protected.as_ref()].into_iter()));
	delay.try_recv().unwrap();
	assert!(d.suspend_event(suspend::Event::Resume(cycle)));
	assert_ne!(keyboard.last_enter(), Some(old));
	d.guard
		.as_mut()
		.unwrap()
		.locker
		.as_mut()
		.unwrap()
		.authenticated = Some(old);
	d.unlock();
	assert!(d.locked() && !d.suspending());
	pointer::absolute(&mut d, 1154., 46.);
	let hover = crate::tests::capture::frame(&d, &mut renderer, "locked-suspend-hover.png")?;
	pointer::relative(&mut d, -804., 404.);
	let idle = crate::tests::capture::frame(&d, &mut renderer, "locked-suspend-away.png")?;
	let name = |frame: &[u8]| {
		frame
			.as_chunks::<4>()
			.0
			.as_chunks::<1200>()
			.0
			.iter()
			.skip(28)
			.take(36)
			.flat_map(|r| &r[1068..1130])
			.filter(|p| p[0] > 225 && p[1] > 225 && p[2] > 225)
			.count()
	};
	assert!(name(&hover) > 40 && name(&idle) == 0);
	chord(&mut d, &[23]);
	crate::tests::capture::frame(&d, &mut renderer, "locked-suspend-key.png")?;
	chord(&mut d, &[9]);
	for key in [38, 58, 26, 46, 31, 26, 28, 26, 39, 28, 36] {
		chord(&mut d, &[key]);
	}
	wait(&mut d, &mut dispatch, &|d| !d.locked())?;

	// Exercise the unlocked panel path with the same monitor still active.
	// The private service waits for its delay FD before simulating wake.
	d.request_suspend();
	assert!(d.suspending() && d.locked());
	let start = Instant::now();
	while d.suspending() {
		dispatch(&mut d)?;
		while let Ok(event) = events.try_recv() {
			d.suspend_event(event);
		}
		let frame = d.protection();
		let presented = d.check_protection([frame.as_ref()].into_iter());
		d.check_suspend(presented);
		assert!(start.elapsed() < Duration::from_secs(8));
	}
	assert_eq!(sent.load(std::sync::atomic::Ordering::SeqCst), 4);
	assert!(d.lock_button_available() && d.locked());
	assert!(d.guard.as_ref().unwrap().suspend.is_none());
	for key in [38, 58, 26, 46, 31, 26, 28, 26, 39, 28, 36] {
		chord(&mut d, &[key]);
	}
	wait(&mut d, &mut dispatch, &|d| !d.locked())?;
	Ok(())
}

fn locked_suspend(
	d: &mut Desktop,
	renderer: &mut GlesRenderer,
	dispatch: &mut dyn FnMut(&mut Desktop) -> Result<()>,
	rx: &calloop::channel::Channel<suspend::Event>,
	sent: &std::sync::atomic::AtomicUsize,
) -> Result<()> {
	use crate::tests::capture::frame_on;
	use smithay::backend::input::ButtonState::{Pressed, Released};
	use std::sync::atomic::Ordering::SeqCst;
	let client = d.lock_client().unwrap().clone();
	let keyboard = d.seat.get_keyboard().unwrap();
	let mut until =
		|d: &mut Desktop, protected, ready: &mut dyn FnMut(&Desktop) -> bool| -> Result<()> {
			let start = Instant::now();
			loop {
				dispatch(d)?;
				while let Ok(event) = rx.try_recv() {
					d.suspend_event(event);
				}
				let frame = d.protection();
				let presented = protected && d.check_protection([frame.as_ref(); 3].into_iter());
				d.check_suspend(presented);
				assert_eq!(d.lock_client(), Some(&client));
				assert!(d.locked() && d.front_to_back().next().is_none());
				if ready(d) {
					return Ok(());
				}
				assert!(
					start.elapsed() < Duration::from_secs(8),
					"lock action timed out after {} calls",
					sent.load(SeqCst)
				);
			}
		};
	until(d, true, &mut |d| d.lock_button_available())?;
	d.request_suspend(); // Even a current panel cannot act through the lock.
	assert!(!d.suspending());
	let idle = frame_on(d, renderer, "locked-suspend.png", 1)?;
	let count = |image: &[u8], rgb: [u8; 3]| {
		image
			.as_chunks::<4>()
			.0
			.iter()
			.take(80 * 480)
			.filter(|p| p[..3] == rgb)
			.count()
	};
	assert!(count(&idle, [245, 255, 255]) > 8);
	// A mismatched release over the same button on another screen cancels.
	pointer::absolute(d, 434., 46.);
	let cursor = d.seat.get_pointer().unwrap();
	assert_eq!(cursor.current_location(), (434., 46.).into());
	assert!(matches!(
		d.cursor_status(),
		smithay::input::pointer::CursorImageStatus::Named(_)
	));
	let mut theme = crate::cursor::Theme::default();
	assert!(
		!d.cursor_elements(renderer, d.screens[0].rect, Some(&mut theme))?
			.is_empty()
	);
	pointer::button(d, 0x111, Pressed);
	pointer::button(d, 0x111, Released);
	assert!(!d.suspending());
	pointer::button(d, 0x110, Pressed);
	pointer::relative(d, 480., 0.);
	assert_eq!(cursor.current_location(), (914., 46.).into());
	pointer::button(d, 0x110, Released);
	assert!(!d.suspending());
	assert!(d.seat.get_pointer().unwrap().current_focus().is_none());
	chord(d, &[23]);
	chord(d, &[9]);
	chord(d, &[25]); // Partial password must not survive refusal.
	pointer::button(d, 0x110, Pressed);
	pointer::button(d, 0x110, Released);
	assert!(d.suspending() && keyboard.current_focus().is_none());
	d.suspend_from_lock();
	d.unlock();
	until(d, true, &mut |d| {
		d.lock_notice(renderer, d.screens[1].rect)
			.unwrap()
			.is_some()
	})?;
	assert!(d.lock_button_available());
	assert_eq!(sent.load(SeqCst), 1);
	let error = frame_on(d, renderer, "locked-suspend-refused.png", 1)?;
	assert!(
		error
			.as_chunks::<4>()
			.0
			.iter()
			.skip(370 * 480)
			.any(|p| p[..3] == [255, 171, 163])
	);
	assert!(
		!error
			.as_chunks::<4>()
			.0
			.iter()
			.skip(110 * 480)
			.take(16 * 480)
			.any(|p| p[..3] == [16, 35, 42])
	);
	chord(d, &[25]);
	chord(d, &[23]);
	let focus = frame_on(d, renderer, "locked-suspend-selected.png", 1)?;
	assert!(count(&focus, [117, 239, 208]) > 100);
	chord(d, &[36]);
	assert!(d.suspending() && keyboard.current_focus().is_none());
	until(d, false, &mut |d| suspend::armed(d))?;
	assert_eq!(
		sent.load(SeqCst),
		1,
		"an unconfirmed output must block the permit"
	);
	frame_on(d, renderer, "locked-suspend-wait.png", 1)?;
	pointer::button(d, 0x110, Pressed);
	pointer::button(d, 0x110, Released);
	until(d, true, &mut |d| d.lock_button_available())?;
	assert_eq!(sent.load(SeqCst), 2);
	assert!(d.guard.as_ref().unwrap().suspend.is_none());
	assert_eq!(keyboard.current_focus().as_ref(), d.screens[0].lock_root());
	// The same guard can sleep again. Successful PAM below proves both
	// password fragments were cleared and the real session stayed usable.
	pointer::button(d, 0x110, Pressed);
	pointer::button(d, 0x110, Released);
	until(d, true, &mut |d| d.lock_button_available())?;
	assert_eq!(sent.load(SeqCst), 3);
	assert!(d.guard.as_ref().unwrap().suspend.is_none());
	Ok(())
}
