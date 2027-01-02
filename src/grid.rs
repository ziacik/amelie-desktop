//! Navigation and drawing share the same logical row positions.
use crate::{Desktop, Msg, Proposal, search::Group};
use amelie_desktop::{
	focus::{Request, Thumbnail},
	theme::*,
};
use iced::{Size, Task, widget::operation};

pub const FIRST_ROW: f32 = 54.;
pub const SECTION: f32 = 78.;
pub const RESULT_PITCH: f32 = 68.;
pub const WINDOW_HEADER: f32 = 68.;
pub const WINDOW_INSET: f32 = 12.;
pub const WINDOW_LABEL: f32 = 72.;

#[derive(Clone, Copy)]
pub struct Cards {
	pub width: f32,
	pub height: f32,
	pub columns: usize,
}

impl Cards {
	pub fn row_width(self, count: usize) -> f32 {
		(self.width + PREVIEW_GAP) * count.min(self.columns) as f32 - PREVIEW_GAP
	}

	fn block(self, count: usize) -> f32 {
		WINDOW_HEADER + count.div_ceil(self.columns) as f32 * (self.height + INSET)
	}
}

#[derive(Clone, Copy)]
pub struct Grid {
	pub width: f32,
	pub top: f32,
	pub height: f32,
	pub columns: usize,
	pub pins: usize,
	pub viewport: f32,
	pub fixed: bool,
}

impl Grid {
	pub fn new(d: &Desktop, size: Size) -> Self {
		let width = FOCUS_WIDTH.min(size.width - 2. * INSET);
		let searching = !d.query.trim().is_empty() || d.local.attached.is_some();
		let columns = if searching {
			1
		} else {
			(((width - 2. * INSET + 10.) / TILE_PITCH.0) as usize).clamp(1, 7)
		};
		let pins = if searching { 0 } else { d.home.pins.len() };
		// Keep the query in place across home, catalog, local matches and review.
		let minimum_top = if size.height >= 480. {
			PANEL_TOP + PANEL_HEIGHT + INSET
		} else {
			INSET
		};
		let top = (size.height - HOME_HEIGHT - INSET).clamp(minimum_top, FOCUS_TOP);
		let available = size.height - top - INSET;
		let windows = !d.local.groups.is_empty() && matches!(d.proposal, Proposal::Idle);
		let desired = if d.catalog {
			HOME_HEIGHT + 2. * TILE_PITCH.1
		} else if windows {
			HOME_HEIGHT + RESULT_PITCH
		} else {
			HOME_HEIGHT
		};
		let height = desired.min(available);
		let body = height - SEARCH_HEIGHT - SHORTCUT_HEIGHT - 2. * HAIRLINE;
		let fixed = d.catalog && pins <= columns && body >= 340.;
		let mut grid = Self {
			width,
			top,
			height,
			columns,
			pins,
			viewport: body,
			fixed,
		};
		if fixed {
			grid.viewport -= grid.catalog_start();
		} else if windows {
			let unused = (grid.viewport - grid.result_height(d)).max(0.);
			grid.viewport -= unused;
			grid.height -= unused;
		}
		grid
	}

	pub fn cards(self, group: &Group) -> Cards {
		let room = self.width - 2. * INSET;
		let columns = if room >= PREVIEW_SIZE.0 * 2. + PREVIEW_GAP {
			2
		} else {
			1
		};
		let height = if group.items.iter().any(|w| w.preview) {
			(self.viewport - WINDOW_HEADER - GAP).clamp(100., PREVIEW_SIZE.1)
		} else if self.width < 600. {
			68.
		} else {
			104.
		};
		Cards {
			width: PREVIEW_SIZE.0.min(room),
			height,
			columns,
		}
	}

	pub fn result_height(self, d: &Desktop) -> f32 {
		let windows: f32 = d
			.local
			.groups
			.iter()
			.map(|g| self.cards(g).block(g.items.len()))
			.sum();
		if d.results.is_empty() {
			windows
		} else {
			windows + FIRST_ROW + RESULT_PITCH * d.results.len() as f32 - GAP + INSET
		}
	}

	fn result_offset(self, d: &Desktop) -> f32 {
		let mut top = 0.;
		let mut height = RESULT_PITCH;
		for group in &d.local.groups {
			let layout = self.cards(group);
			if d.selected < group.start + group.items.len() {
				let row = (d.selected - group.start) / layout.columns;
				top += WINDOW_HEADER + row as f32 * (layout.height + INSET);
				height = layout.height;
				break;
			}
			top += layout.block(group.items.len());
		}
		if d.selected >= d.local.count() {
			top += FIRST_ROW + (d.selected - d.local.count()) as f32 * RESULT_PITCH;
		}
		if d.selected == 0 {
			0.
		} else {
			d.scroll_y
				.min(top)
				.max(top + height - self.viewport)
				.max(0.)
		}
	}

	pub fn pin_spacing(self) -> f32 {
		if self.pins == 0 { GAP } else { INSET }
	}

	pub fn catalog_start(self) -> f32 {
		let rows = self.pins.div_ceil(self.columns);
		let tiles = if rows == 0 {
			0.
		} else {
			rows as f32 * TILE_PITCH.1 - 10.
		};
		FIRST_ROW + tiles + SECTION - INSET + self.pin_spacing()
	}

	fn row(self, index: usize) -> (usize, usize) {
		let start = if index < self.pins { 0 } else { self.pins };
		(
			start + (index - start) / self.columns * self.columns,
			(index - start) % self.columns,
		)
	}

	fn vertical(self, index: usize, down: bool, len: usize) -> usize {
		let (start, column) = self.row(index);
		let next = if down {
			let end = if start < self.pins { self.pins } else { len };
			let after = (start + self.columns).min(end);
			if after >= len { 0 } else { after }
		} else {
			self.row(start.checked_sub(1).unwrap_or(len - 1)).0
		};
		let end = if next < self.pins { self.pins } else { len };
		(next + column).min(end - 1)
	}

	fn offset(self, index: usize, current: f32) -> f32 {
		let (top, height) = if index < self.pins {
			if self.fixed {
				return 0.;
			}
			(
				FIRST_ROW + (index / self.columns) as f32 * TILE_PITCH.1,
				TILE_SIZE.1,
			)
		} else {
			let start = if self.fixed { 0. } else { self.catalog_start() };
			(
				start + ((index - self.pins) / self.columns) as f32 * TILE_PITCH.1,
				TILE_SIZE.1,
			)
		};
		if index == 0 {
			0.
		} else {
			current.min(top).max(top + height - self.viewport).max(0.)
		}
	}
}

impl Desktop {
	pub fn scroll(&mut self, offset: f32) -> Task<Msg> {
		self.scroll_y = offset;
		operation::scroll_to("apps", operation::AbsoluteOffset { x: 0., y: offset })
	}

	pub fn navigate(&mut self, step: isize, vertical: bool) -> Task<Msg> {
		self.local.pending = None;
		let len = self.result_count();
		if len == 0 {
			return Task::none();
		}
		let grid = Grid::new(self, self.size);
		self.selected = if self.local.stale {
			self.local.stale = false;
			if step > 0 { 0 } else { len - 1 }
		} else if vertical {
			grid.vertical(self.selected, step > 0, len)
		} else {
			(self.selected as isize + step).rem_euclid(len as isize) as usize
		};
		self.error = None;
		self.reveal_selection()
	}

	pub fn reveal_selection(&mut self) -> Task<Msg> {
		let grid = Grid::new(self, self.size);
		let offset = if self.query.trim().is_empty() && self.local.attached.is_none() {
			grid.offset(self.selected, self.scroll_y)
		} else {
			grid.result_offset(self)
		};
		self.scroll(offset)
	}

	pub fn present_cards(&mut self, visible: Vec<Thumbnail>) {
		let Some(channel) = &self.connection else {
			return;
		};
		// RedrawRequested precedes presentation. Clear old slots when the
		// layout changes and wait for the next frame before drawing new ones.
		if self.drawn_previews != visible {
			if !self.drawn_previews.is_empty()
				&& !self.previews_pending
				&& channel.try_send(Request::Thumbnails(vec![])).is_err()
			{
				return;
			}
			self.previews_pending = !visible.is_empty();
			self.drawn_previews = visible;
		} else if self.previews_pending {
			self.previews_pending = channel.try_send(Request::Thumbnails(visible)).is_err();
		}
	}

	pub fn thumbnails(&self) -> Vec<Thumbnail> {
		let mut slots = Vec::new();
		if !self.open
			|| self.edit.is_some()
			|| !matches!(self.proposal, Proposal::Idle)
			|| self.local.groups.is_empty()
		{
			return slots;
		}
		let grid = Grid::new(self, self.size);
		let clip_top = grid.top + SEARCH_HEIGHT + HAIRLINE;
		let clip_bottom = clip_top + grid.viewport;
		let mut top = clip_top - self.scroll_y;
		for group in &self.local.groups {
			let cards = grid.cards(group);
			let left = (self.size.width - cards.row_width(group.items.len())) / 2.;
			let height = cards.height - WINDOW_LABEL - WINDOW_INSET;
			for (i, w) in group.items.iter().enumerate() {
				let x =
					left + (i % cards.columns) as f32 * (cards.width + PREVIEW_GAP) + WINDOW_INSET;
				let y = top
					+ WINDOW_HEADER
					+ (i / cards.columns) as f32 * (cards.height + INSET)
					+ WINDOW_INSET;
				if w.preview && y < clip_bottom && y + height > clip_top {
					slots.push(Thumbnail {
						handle: w.handle,
						x: x.round() as i32,
						y: y.round() as i32,
						width: (cards.width - 2. * WINDOW_INSET) as i32,
						height: height as i32,
						clip_top: clip_top as i32,
						clip_bottom: clip_bottom as i32,
					});
				}
			}
			top += cards.block(group.items.len());
		}
		slots
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn reflow_keeps_the_two_sections_distinct_and_selection_visible() {
		let grid = Grid {
			width: 508.,
			top: 85.,
			height: 397.,
			columns: 4,
			pins: 7,
			viewport: 240.,
			fixed: false,
		};
		assert_eq!(grid.vertical(3, true, 21), 6);
		assert_eq!(grid.vertical(6, true, 21), 9);
		assert_eq!(grid.vertical(9, false, 21), 6);
		assert_eq!(grid.vertical(0, false, 21), 19);
		assert_eq!(grid.vertical(20, true, 21), 1);
		let offset = grid.offset(20, 0.);
		assert!(offset > 400.);
		assert_eq!(grid.offset(0, offset), 0.);
	}
}
