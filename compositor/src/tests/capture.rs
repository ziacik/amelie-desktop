//! Render the same scene as the desktop into an offscreen EGL target.
use crate::{Desktop, Result, render};
use smithay::{
	backend::{
		allocator::Fourcc,
		egl::{EGLContext, EGLDisplay, native::EGLSurfacelessDisplay},
		renderer::{
			Bind, ExportMem, Offscreen,
			gles::{GlesRenderbuffer, GlesRenderer},
		},
	},
	utils::{Rectangle, Transform},
};
use std::path::Path;

pub(crate) fn renderer() -> Result<GlesRenderer> {
	// SAFETY: this test owns the surfaceless context on this thread.
	let egl = unsafe { EGLDisplay::new(EGLSurfacelessDisplay)? };
	Ok(unsafe { GlesRenderer::new(EGLContext::new(&egl)?)? })
}

pub(crate) fn frame(d: &Desktop, renderer: &mut GlesRenderer, name: &str) -> Result<Vec<u8>> {
	frame_on(d, renderer, name, 0)
}

pub(crate) fn frame_on(
	d: &Desktop,
	renderer: &mut GlesRenderer,
	name: &str,
	index: usize,
) -> Result<Vec<u8>> {
	let screen = &d.screens[index];
	let size = screen.rect.size.to_buffer(1, Transform::Normal);
	let mut target: GlesRenderbuffer = renderer.create_buffer(Fourcc::Abgr8888, size)?;
	let mut frame = renderer.bind(&mut target)?;
	let _ = render(
		d,
		renderer,
		&mut frame,
		screen.rect,
		Transform::Normal,
		None,
	)?;
	let mapping =
		renderer.copy_framebuffer(&frame, Rectangle::from_size(size), Fourcc::Abgr8888)?;
	let pixels = renderer.map_texture(&mapping)?;
	image::save_buffer(
		Path::new(env!("CARGO_MANIFEST_DIR"))
			.join("../target")
			.join(name),
		pixels,
		size.w as u32,
		size.h as u32,
		image::ColorType::Rgba8,
	)?;
	Ok(pixels.to_vec())
}
