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
	let command = || {
		let mut cmd =
			Command::new(Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/amelie-lock"));
		cmd.env("XDG_CONFIG_HOME", &config)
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
	Ok(())
}
