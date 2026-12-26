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
	let generate = |filter: &str, file: &str| -> Result<()> {
		let status = Command::new("ffmpeg")
			.current_dir(root)
			.args([
				"-v", "error", "-f", "lavfi", "-i", filter, "-t", "1", "-threads", "1", file,
			])
			.status()?;
		assert!(status.success());
		Ok(())
	};
	generate(
		"color=red:s=160x90:r=12,drawbox=color=blue:t=fill:enable='gte(t,0.5)'",
		"test.mp4",
	)?;
	generate(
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
	select("missing.mp4")?;
	let path = root.join("display");
	let socket = ListeningSocket::bind_absolute(path.clone())?;
	let mut display = Display::<Desktop>::new()?;
	let mut desktop = new_desktop(display.handle())?;
	desktop.focus_mode = Some("smithay-focus");
	desktop.configure_nested((384, 96).into(), 3);
	let _terminal = map_terminal(&socket, &path, &mut display, &mut desktop);
	chord(&mut desktop, &[133, 40]); // Keep Show Desktop active throughout playback.
	let mut helper = desktop
		.wallpaper_command(path.as_os_str(), &root.join("wallpaper"))?
		.env("XDG_CONFIG_HOME", root)
		.spawn()?;

	// SAFETY: this test exclusively owns the surfaceless context on this thread.
	let egl = unsafe { EGLDisplay::new(EGLSurfacelessDisplay)? };
	let context = EGLContext::new(&egl)?;
	let mut renderer = unsafe { GlesRenderer::new(context)? };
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
			let redraw = std::mem::take(&mut d.redraw);
			for (index, seen) in colors.iter_mut().enumerate() {
				let dirty = std::mem::take(&mut d.screens[index].wallpaper_dirty);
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
	select("test.mp4")?;
	observe(&mut desktop, &[0, 2, 0, 2, 0])?;
	// Withhold callbacks long enough for the decoder to pause, then resume.
	desktop.host_focus(false);
	thread::sleep(Duration::from_millis(2300));
	desktop.host_focus(true);
	observe(&mut desktop, &[2, 0])?;
	desktop.configure_nested((384, 96).into(), 2);
	observe(&mut desktop, &[2, 0])?;
	desktop.configure_nested((384, 96).into(), 3);
	observe(&mut desktop, &[0, 2])?;
	desktop.set_outputs(vec![]);
	desktop.configure_nested((384, 96).into(), 3);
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
