use super::*;
use crate::{
	ClientState, new_desktop, render, send_frames,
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
	reexports::wayland_server::{Display, ListeningSocket},
	utils::{Rectangle, Transform},
};
use std::{
	fs,
	os::unix::fs::symlink,
	sync::Arc,
	thread,
	time::{Duration, Instant},
};

#[test]
#[ignore = "requires built players, foot, ffmpeg and surfaceless EGL"]
fn playback_on_smithay() -> Result<()> {
	playback(Mode::Software)
}

#[cfg(feature = "standalone")]
#[test]
#[ignore = "requires a GPU with H.264 decoding, built players, foot and ffmpeg"]
fn accelerated_playback_on_smithay() -> Result<()> {
	playback(Mode::Hardware)
}

#[test]
#[ignore = "requires built players, foot, ffmpeg and software EGL"]
fn software_renderer_falls_back_to_still() -> Result<()> {
	playback(Mode::Fallback)
}

#[derive(PartialEq)]
enum Mode {
	Software,
	Hardware,
	Fallback,
}

const VIDEO: &str = "color=red:s=1920x1080:r=30,drawbox=color=blue:t=fill:enable='gte(t,0.5)'";

fn generate(root: &Path, filter: &str, file: &str) -> Result<()> {
	let status = Command::new("ffmpeg")
		.current_dir(root)
		.args([
			"-v", "error", "-f", "lavfi", "-i", filter, "-t", "1", "-threads", "1", file,
		])
		.status()?;
	assert!(status.success());
	Ok(())
}

fn playback(mode: Mode) -> Result<()> {
	let accelerated = mode == Mode::Hardware;
	let size = if accelerated { (3840, 720) } else { (384, 96) };
	let dir = tempfile::tempdir()?;
	let root = dir.path();
	let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
	for (file, source) in [
		("wallpaper", "session/wallpaper"),
		("amelie-video", "target/amelie-video"),
		("amelie-still", "target/amelie-still"),
		("montmartre.png", "assets/montmartre.png"),
	] {
		symlink(repo.join(source), root.join(file))?;
	}
	generate(
		root,
		if accelerated {
			VIDEO
		} else {
			"color=red:s=160x90:r=12,drawbox=color=blue:t=fill:enable='gte(t,0.5)'"
		},
		"test.mp4",
	)?;
	generate(
		root,
		"color=red:s=640x80:r=1,drawbox=x=200:y=0:w=240:h=80:color=lime:t=fill",
		"still.png",
	)?;
	fs::create_dir(root.join("ai-wallpaper"))?;
	let select = |video: &str| -> Result<()> {
		let base = root.display();
		fs::write(
			root.join("next"),
			format!(
				r#"{{"activeId":"a","history":[{{"id":"a","file":"{base}/still.png","videoFile":"{base}/{video}"}}]}}"#
			),
		)?;
		fs::rename(root.join("next"), root.join("ai-wallpaper/state.json"))?;
		Ok(())
	};
	select(if mode == Mode::Fallback {
		"test.mp4"
	} else {
		"missing.mp4"
	})?;
	let path = root.join("display");
	let socket = ListeningSocket::bind_absolute(path.clone())?;
	let mut display = Display::<Desktop>::new()?;
	let mut desktop = new_desktop(display.handle())?;
	desktop.focus_mode = Some("smithay-focus");
	desktop.configure_nested(size.into(), 3);
	let _terminal = map_terminal(&socket, &path, &mut display, &mut desktop);
	chord(&mut desktop, &[133, 40]); // Keep Show Desktop active throughout playback.
	let mut command = desktop.wallpaper_command(path.as_os_str(), &root.join("wallpaper"))?;
	if mode == Mode::Fallback {
		command.env("LIBGL_ALWAYS_SOFTWARE", "1");
	}
	if mode != Mode::Software {
		command.env("AMELIE_REQUIRE_GPU", "1");
	}
	let mut helper = command.env("XDG_CONFIG_HOME", root).spawn()?;

	// SAFETY: this test exclusively owns the surfaceless context on this thread.
	let egl = unsafe { EGLDisplay::new(EGLSurfacelessDisplay)? };
	let context = EGLContext::new(&egl)?;
	let renderer = std::rc::Rc::new(std::cell::RefCell::new(unsafe {
		GlesRenderer::new(context)?
	}));
	#[cfg(feature = "standalone")]
	if accelerated {
		use smithay::backend::egl::EGLDevice;
		let node = EGLDevice::device_for_display(&egl)?
			.try_get_render_node()?
			.ok_or("no GPU")?;
		desktop.enable_dmabuf(renderer.clone(), node.dev_id())?;
	}
	let mut observe = |d: &mut Desktop, expected: &[usize]| -> Result<()> {
		let start = Instant::now();
		let mut colors = vec![vec![]; d.screens.len()];
		while colors.iter().any(|seen| seen.len() < expected.len()) {
			assert!(
				start.elapsed() < Duration::from_secs(18),
				"expected {expected:?}, saw {colors:?}"
			);
			while let Some(stream) = socket.accept()? {
				display
					.handle()
					.insert_client(stream, Arc::new(ClientState::default()))?;
			}
			d.dispatch_clients(&mut display)?;
			let mut renderer = renderer.borrow_mut();
			let redraw = std::mem::take(&mut d.redraw);
			for (index, seen) in colors.iter_mut().enumerate() {
				let dirty = std::mem::take(&mut d.screens[index].frame_dirty);
				let screen = &d.screens[index];
				if (!redraw && !dirty) || screen.wallpaper.is_none() {
					continue;
				}
				assert_eq!(screen.area, screen.rect);
				assert!(d.scene(screen).next().is_none());
				assert!(d.exclusive.is_none());
				let size = screen.rect.size.to_buffer(1, Transform::Normal);
				let mut target: GlesRenderbuffer =
					renderer.create_buffer(Fourcc::Abgr8888, size)?;
				let mut frame = renderer.bind(&mut target)?;
				let _ = render(
					d,
					&mut renderer,
					&mut frame,
					screen.rect,
					Transform::Normal,
					None,
				)?;
				let mapping = renderer.copy_framebuffer(
					&frame,
					Rectangle::from_size(size),
					Fourcc::Abgr8888,
				)?;
				let pixels = renderer.map_texture(&mapping)?;
				if let Some(&channel) = expected.get(seen.len())
					&& pixels.as_chunks::<4>().0.iter().all(|p| p[channel] > 180)
				{
					seen.push(channel);
				}
				send_frames(d, screen);
			}
			display.flush_clients()?;
			thread::sleep(Duration::from_millis(20));
		}
		println!("Rendered channels on Smithay outputs: {colors:?}");
		Ok(())
	};
	observe(&mut desktop, &[1])?;
	if mode == Mode::Fallback {
		assert!(!root.join("display.amelie-video").exists());
		assert!(helper.wait()?.success());
		return Ok(());
	}
	if mode == Mode::Software {
		let status = Command::new("bash")
			.arg(repo.join("scripts/test-wallpaper-session.sh"))
			.arg(&path)
			.status()?;
		assert!(status.success());
	}
	select("test.mp4")?;
	observe(&mut desktop, &[0, 2, 0, 2, 0])?;
	if accelerated {
		let status = fs::read_to_string(root.join("display.amelie-video"))?;
		println!("{status}");
		for index in 0..3 {
			assert!(status.contains(&format!("output={index} hwdec-current=")));
		}
		assert!(!status.contains("hwdec-current=no"));
	}
	// Withhold callbacks long enough for the decoder to pause, then resume.
	desktop.host_focus(false);
	thread::sleep(Duration::from_millis(2300));
	desktop.host_focus(true);
	observe(&mut desktop, &[2, 0])?;
	desktop.configure_nested(size.into(), 2);
	observe(&mut desktop, &[2, 0])?;
	desktop.configure_nested(size.into(), 3);
	observe(&mut desktop, &[0, 2])?;
	desktop.set_outputs(vec![]);
	desktop.configure_nested(size.into(), 3);
	observe(&mut desktop, &[0, 2])?;
	fs::write(root.join("bad.mp4"), b"broken")?;
	select("bad.mp4")?;
	observe(&mut desktop, &[1])?;
	chord(&mut desktop, &[133, 40]);
	assert_eq!(desktop.front_to_back().count(), 1);
	assert!(helper.wait()?.success());
	assert!(!root.join("display.amelie-palette").exists());
	Ok(())
}

#[cfg(feature = "standalone")]
#[test]
#[ignore = "requires built shell and player, GPU, ffmpeg and a private Wayland runtime"]
fn video_visible_through_focus() -> Result<()> {
	use crate::{Server, tests::TestClient};
	use calloop::{
		signals::Signals,
		timer::{TimeoutAction, Timer},
	};
	use smithay::backend::egl::EGLDevice;

	let dir = tempfile::tempdir()?;
	let video = dir.path().join("colors.mp4");
	generate(dir.path(), VIDEO, "colors.mp4")?;
	let mut server = Server::new((), Signals::new(&[])?)?;
	server
		.events
		.handle()
		.insert_source(Timer::immediate(), |_, _, _| {
			TimeoutAction::ToDuration(Duration::from_millis(20))
		})
		.unwrap();
	let d = &mut server.state.desktop;
	d.configure_nested((960, 600).into(), 1);
	d.focus_mode = Some("smithay-focus");
	// SAFETY: this test owns the surfaceless context on this thread.
	let egl = unsafe { EGLDisplay::new(EGLSurfacelessDisplay)? };
	let context = EGLContext::new(&egl)?;
	let renderer = std::rc::Rc::new(std::cell::RefCell::new(unsafe {
		GlesRenderer::new(context)?
	}));
	let node = EGLDevice::device_for_display(&egl)?
		.try_get_render_node()?
		.ok_or("no GPU")?;
	d.enable_dmabuf(renderer.clone(), node.dev_id())?;
	let player = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/amelie-video");
	let _video = TestClient(
		d.wallpaper_command(server.name.as_ref(), &player)?
			.arg(video)
			.spawn()?,
	);
	let size = d.screens[0].rect.size.to_buffer(1, Transform::Normal);
	let mut target: GlesRenderbuffer = renderer
		.borrow_mut()
		.create_buffer(Fourcc::Abgr8888, size)?;
	let mut requested = false;
	let mut mapped = None;
	let start = Instant::now();
	let mut seen = Vec::new();
	while seen.len() < 3 {
		server.dispatch()?;
		let d = &server.state.desktop;
		let screen = &d.screens[0];
		let mut renderer = renderer.borrow_mut();
		let mut frame = renderer.bind(&mut target)?;
		let _ = render(
			d,
			&mut renderer,
			&mut frame,
			screen.rect,
			Transform::Normal,
			None,
		)?;
		send_frames(d, screen);
		let mapping = renderer.copy_framebuffer(
			&frame,
			Rectangle::new((60, 100).into(), (1, 1).into()),
			Fourcc::Abgr8888,
		)?;
		let pixel = renderer.map_texture(&mapping)?;
		assert!(
			start.elapsed() < Duration::from_secs(10),
			"requested {requested}, mapped {mapped:?}, channels {seen:?}, pixel {pixel:?}"
		);
		if !requested && pixel[0] > 180 {
			chord(&mut server.state.desktop, &[133]);
			requested = true;
		} else if d.exclusive.is_some()
			&& mapped.get_or_insert_with(Instant::now).elapsed() > Duration::from_millis(500)
		{
			let channel = [0, 2, 0][seen.len()];
			if pixel[channel] > 100 && pixel[2 - channel] < 80 {
				seen.push(channel);
			}
		}
	}
	Ok(())
}
