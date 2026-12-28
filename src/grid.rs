//! Navigation and drawing share the same logical row positions.
use crate::{Desktop, Msg};
use amelie_desktop::theme::*;
use iced::{Size, Task, widget::operation};

pub const FIRST_ROW: f32 = 54.;
pub const SECTION: f32 = 78.;
pub const RESULT_PITCH: f32 = 68.;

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
		let searching = !d.query.trim().is_empty();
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
		let desired = if d.catalog {
			HOME_HEIGHT + 2. * TILE_PITCH.1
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
		}
		grid
	}

	fn catalog_start(self) -> f32 {
		FIRST_ROW + self.pins.div_ceil(self.columns) as f32 * TILE_PITCH.1 - 10. + SECTION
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
		let (top, height) = if self.pins == 0 {
			(FIRST_ROW + index as f32 * RESULT_PITCH, RESULT_PITCH)
		} else if index < self.pins {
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
		let len = self.results.len();
		if len == 0 {
			return Task::none();
		}
		let grid = Grid::new(self, self.size);
		self.selected = if vertical {
			grid.vertical(self.selected, step > 0, len)
		} else {
			(self.selected as isize + step).rem_euclid(len as isize) as usize
		};
		self.error = None;
		self.scroll(grid.offset(self.selected, self.scroll_y))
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
