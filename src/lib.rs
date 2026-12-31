//! Shared Iced building blocks for Amélie surfaces.
pub mod audio;
pub mod authorization;
pub mod cast;
pub mod controls;
pub mod focus;
pub mod notification;
pub mod screenshot;
pub mod suspend;
pub mod switcher;
pub mod theme;
pub mod volume;

pub const SETTINGS_ID: &str = "org.amelie.Settings";
pub const SETTINGS_SIZE: iced::Size<u32> = iced::Size::new(840, 540);

pub fn render_overlay(
	view: iced::Element<'_, ()>,
	size: (i32, i32),
) -> Result<screenshot::Bitmap, &'static str> {
	theme::load_fonts();
	let pixels = crate::rasterize(
		view,
		&theme::iced_theme(theme::ACCENT),
		Size::new(size.0 as u32, size.1 as u32),
		1,
		Color::TRANSPARENT,
	)?;
	Ok(screenshot::Bitmap { size, pixels })
}

use iced::advanced::renderer::{Headless, Style};
use iced::{Color, Font, Renderer, Size, Theme, mouse};
use iced_runtime::user_interface::{Cache, UserInterface};

/// Shared software path for the gallery and the compositor's switcher worker.
pub fn rasterize<Message>(
	view: iced::Element<'_, Message>,
	theme: &Theme,
	logical: Size<u32>,
	scale: u32,
	background: Color,
) -> Result<Vec<u8>, &'static str> {
	let mut renderer = futures::executor::block_on(<Renderer as Headless>::new(
		Font::DEFAULT,
		16.into(),
		Some("tiny-skia"),
	))
	.ok_or("Missing software renderer")?;
	let size = Size::new(logical.width * scale, logical.height * scale);
	let mut ui = UserInterface::build(
		view,
		Size::new(logical.width as f32, logical.height as f32),
		Cache::default(),
		&mut renderer,
	);
	ui.draw(
		&mut renderer,
		theme,
		&Style::default(),
		mouse::Cursor::Unavailable,
	);
	let pixels = renderer.screenshot(size, scale as f32, background);
	Ok(pixels)
}
