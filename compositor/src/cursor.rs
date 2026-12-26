use super::{
	Desktop,
	geometry::{Position, Rect},
};
use smithay::{
	backend::{
		allocator::Fourcc,
		renderer::{
			element::{
				Kind,
				memory::{MemoryRenderBuffer, MemoryRenderBufferRenderElement},
				render_elements,
				surface::{WaylandSurfaceRenderElement, render_elements_from_surface_tree},
			},
			gles::GlesRenderer,
		},
	},
	input::pointer::{CursorIcon, CursorImageStatus, CursorImageSurfaceData},
	reexports::wayland_server::protocol::wl_surface::WlSurface,
	utils::Transform,
	wayland::compositor::{SurfaceAttributes, with_states},
};
use std::{collections::HashMap, env, fs};
use xcursor::{CursorTheme, parser::parse_xcursor};

impl smithay::wayland::tablet_manager::TabletSeatHandler for Desktop {}
smithay::delegate_cursor_shape!(Desktop);

pub fn apply_offset(surface: &WlSurface) {
	with_states(surface, |states| {
		let mut attrs = states.cached_state.get::<SurfaceAttributes>();
		if let Some(delta) = attrs.current().buffer_delta.take()
			&& let Some(data) = states.data_map.get::<CursorImageSurfaceData>()
		{
			data.lock().unwrap().hotspot -= delta;
		}
	});
}

fn hotspot(surface: &WlSurface) -> Position {
	with_states(surface, |states| {
		states
			.data_map
			.get::<CursorImageSurfaceData>()
			.expect("Smithay cursor attributes")
			.lock()
			.unwrap()
			.hotspot
	})
}

render_elements! {
	pub CursorElement<=GlesRenderer>;
	Named=MemoryRenderBufferRenderElement<GlesRenderer>,
	Surface=WaylandSurfaceRenderElement<GlesRenderer>,
}

impl Desktop {
	pub fn cursor_elements(
		&self,
		renderer: &mut GlesRenderer,
		viewport: Rect,
		theme: Option<&mut Theme>,
	) -> super::Result<Vec<CursorElement>> {
		// Project the same image onto each output. The frame clips to its viewport,
		// including when the hotspot is on the other side of a seam.
		let point = self
			.seat
			.get_pointer()
			.unwrap()
			.current_location()
			.to_i32_floor()
			- viewport.loc;
		match (self.cursor_status(), theme) {
			(CursorImageStatus::Surface(root), _) => Ok(render_elements_from_surface_tree(
				renderer,
				&root,
				(point - hotspot(&root)).to_physical(1),
				1.0,
				1.0,
				Kind::Cursor,
			)),
			(CursorImageStatus::Named(icon), Some(theme)) => {
				let image = theme.image(icon);
				let origin = (point - image.hotspot).to_physical(1);
				let element = MemoryRenderBufferRenderElement::from_buffer(
					renderer,
					origin.to_f64(),
					&image.buffer,
					None,
					None,
					None,
					Kind::Cursor,
				)?;
				Ok(vec![element.into()])
			}
			_ => Ok(Vec::new()),
		}
	}
}

struct Image {
	hotspot: Position,
	buffer: MemoryRenderBuffer,
}

pub struct Theme {
	theme: CursorTheme,
	size: u32,
	arrow: Image,
	icons: HashMap<CursorIcon, Option<Image>>,
}

impl Default for Theme {
	fn default() -> Self {
		let size = env::var("XCURSOR_SIZE")
			.ok()
			.and_then(|v| v.parse().ok())
			.filter(|s| *s > 0)
			.unwrap_or(24);
		let theme = env::var("XCURSOR_THEME")
			.ok()
			.filter(|name| !name.is_empty())
			.map(|name| CursorTheme::load(&name))
			.filter(|theme| names(&CursorIcon::Default).any(|n| theme.load_icon(n).is_some()))
			.unwrap_or_else(|| CursorTheme::load("default"));
		Self::new(theme, size)
	}
}

impl Theme {
	pub fn new(theme: CursorTheme, size: u32) -> Self {
		let arrow = load(&theme, CursorIcon::Default, size).unwrap_or_else(fallback);
		Self {
			theme,
			size,
			arrow,
			icons: HashMap::new(),
		}
	}

	fn image(&mut self, icon: CursorIcon) -> &Image {
		if icon == CursorIcon::Default {
			return &self.arrow;
		}
		self.icons
			.entry(icon)
			.or_insert_with(|| load(&self.theme, icon, self.size))
			.as_ref()
			.unwrap_or(&self.arrow)
	}
}

fn names(icon: &CursorIcon) -> impl Iterator<Item = &'static str> {
	std::iter::once(icon.name()).chain(icon.alt_names().iter().copied())
}

fn load(theme: &CursorTheme, icon: CursorIcon, size: u32) -> Option<Image> {
	names(&icon).find_map(|name| {
		let bytes = fs::read(theme.load_icon(name)?).ok()?;
		let image = parse_xcursor(&bytes)?
			.into_iter()
			.min_by_key(|i| i.size.abs_diff(size))?;
		// Xcursor stores premultiplied ARGB8888 in little-endian file order.
		Some(Image {
			hotspot: (image.xhot as i32, image.yhot as i32).into(),
			buffer: MemoryRenderBuffer::from_slice(
				&image.pixels_rgba,
				Fourcc::Argb8888,
				(image.width as i32, image.height as i32),
				1,
				Transform::Normal,
				None,
			),
		})
	})
}

fn fallback() -> Image {
	let rows = [
		"W",
		"WW",
		"WBW",
		"WBBW",
		"WBBBW",
		"WBBBBW",
		"WBBBBBW",
		"WBBBBBBW",
		"WBBBBBBBW",
		"WBBBBBBBBW",
		"WBBBBBBBBBW",
		"WBBBBBBBBBBW",
		"WBBBBBBBWWWWW",
		"WBBBWBBBW",
		"WBBW WBBBW",
		"WBW  WBBBW",
		"WW    WBBBW",
		"W     WBBBW",
		"       WWW",
	];
	let mut pixels = [0u8; 13 * 19 * 4];
	for (y, row) in rows.iter().enumerate() {
		for (x, pixel) in row.bytes().enumerate() {
			let i = (y * 13 + x) * 4;
			match pixel {
				b'W' => pixels[i..i + 4].fill(255),
				b'B' => pixels[i + 3] = 255,
				_ => {}
			}
		}
	}
	Image {
		hotspot: (0, 0).into(),
		buffer: MemoryRenderBuffer::from_slice(
			&pixels,
			Fourcc::Argb8888,
			(13, 19),
			1,
			Transform::Normal,
			None,
		),
	}
}

#[cfg(test)]
mod tests;
