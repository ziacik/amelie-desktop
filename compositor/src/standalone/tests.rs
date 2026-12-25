use super::*;

#[test]
fn picks_advertised_timings_at_the_preferred_resolution() {
	let mode = |w, h, refresh| Mode {
		size: (w, h).into(),
		refresh,
	};
	let modes = [
		(mode(1280, 720, 60_000), false),
		(mode(1920, 1080, 120_000), true),
		(mode(1920, 1080, 59_940), false),
		(mode(1920, 1080, 60_000), false),
	];
	assert_eq!(select_mode(&modes, None).unwrap(), 1);
	assert_eq!(select_mode(&modes[..3], Some(60)).unwrap(), 2);
	assert_eq!(select_mode(&modes, Some(60)).unwrap(), 3);
	assert_eq!(select_mode(&modes[2..], None).unwrap(), 0);
	assert!(select_mode(&modes[..2], Some(60)).is_err());
	assert!(select_mode(&modes, Some(75)).is_err());
	assert!(select_mode(&[], None).is_err());
}

#[test]
#[ignore = "requires read access to a single-monitor DRM device on seat0"]
fn cached_monitor_modes() -> Result<()> {
	use std::{
		fs::File,
		os::fd::{AsFd, BorrowedFd},
	};
	struct Card(File);
	impl AsFd for Card {
		fn as_fd(&self) -> BorrowedFd<'_> {
			self.0.as_fd()
		}
	}
	impl smithay::reexports::drm::Device for Card {}
	impl Device for Card {}

	// Never request DRM master, change the mode or force a connector probe.
	let card = Card(File::open(primary_gpu("seat0")?.ok_or("no GPU")?)?);
	let monitor = Monitor::detect(&card, None, false)?;
	let preferred = Mode::from(monitor.mode);
	println!("{} preferred: {preferred:?}", monitor.connector);
	for mode in monitor.connector.modes().iter().copied().map(Mode::from) {
		if mode.size == preferred.size && mode.refresh < preferred.refresh {
			let hz = ((mode.refresh + 500) / 1000) as u16;
			let selected = Mode::from(Monitor::detect(&card, Some(hz), false)?.mode);
			assert_eq!(selected.size, preferred.size);
			assert!(selected.refresh.abs_diff(i32::from(hz) * 1000) <= 500);
			println!("{hz} Hz: {selected:?}");
		}
	}
	Ok(())
}

#[test]
#[ignore = "requires a GBM render node on seat0"]
fn offscreen_frame() -> Result<()> {
	use smithay::{
		backend::{
			allocator::{Allocator, Modifier, dmabuf::AsDmabuf},
			drm::{DrmNode, NodeType},
			renderer::ExportMem,
		},
		reexports::wayland_server::Display,
		utils::Rectangle,
	};
	let path = primary_gpu("seat0")?.ok_or("no GPU")?;
	let node = DrmNode::from_path(path)?
		.dev_path_with_type(NodeType::Render)
		.ok_or("no render node")?;
	let gbm = GbmDevice::new(std::sync::Arc::new(
		std::fs::File::options().read(true).write(true).open(node)?,
	))?;
	let mut renderer = create_renderer(gbm.clone())?;
	let mut allocator = GbmAllocator::new(gbm, GbmBufferFlags::RENDERING);
	let mut buffer = allocator
		.create_buffer(64, 64, Fourcc::Argb8888, &[Modifier::Linear])?
		.export()?;
	let mut target = renderer.bind(&mut buffer)?;
	let display = Display::<Desktop>::new()?;
	let desktop = crate::new_desktop(display.handle())?;
	render(
		&desktop,
		&mut renderer,
		&mut target,
		(64, 64).into(),
		Transform::Normal,
		Some((18, 20).into()),
	)?
	.wait()?;
	let image = renderer.copy_framebuffer(
		&target,
		Rectangle::from_size((64, 64).into()),
		Fourcc::Abgr8888,
	)?;
	let pixels = renderer.map_texture(&image)?;
	let pixel = |x: usize, y: usize| &pixels[(y * 64 + x) * 4..][..4];
	assert_eq!(pixel(0, 0), &[16, 35, 42, 255]);
	assert_eq!(pixel(18, 20), &[255; 4]);
	assert_eq!(pixel(20, 22), &[0, 0, 0, 255]);
	Ok(())
}
