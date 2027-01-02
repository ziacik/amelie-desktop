//! A pin edit belongs to one app for its whole lifetime. Only releasing
//! over a valid destination or explicitly choosing the menu action saves it.
use crate::{
	Desktop, Msg, Proposal, Target,
	catalog::PINS,
	grid::{FIRST_ROW, Grid, RESULT_PITCH},
};
use amelie_desktop::theme::*;
use iced::{Point, Rectangle, Task};

#[derive(Debug, Clone, Copy)]
pub enum Edit {
	Menu { app: usize, anchor: Point },
	Pressed { app: usize, start: Point },
	Dragging { app: usize, at: Point },
}

#[derive(Debug, Clone, Copy)]
pub enum Input {
	Menu(usize, Point),
	SelectedMenu,
	Confirm(usize),
	Press(usize, Point),
	Move(usize, Point),
	Release(usize, bool),
	Cancel,
}

#[derive(Clone, Copy)]
pub struct Row {
	pub area: Rectangle,
	pub compact: bool,
	grid: Grid,
	scroll: f32,
	pub pitch: f32,
}

impl Row {
	/// Keep the usual slots when all are visible. Otherwise the drag
	/// temporarily borrows the query row, without scrolling the source.
	pub fn new(grid: Grid, width: f32, scroll: f32) -> Self {
		let rows = grid.pins.div_ceil(grid.columns).max(1);
		let last = FIRST_ROW + (rows - 1) as f32 * TILE_PITCH.1;
		let compact = !grid.fixed && (scroll > 0. || grid.viewport < last + APP_ICON);
		let pitch = if compact {
			((grid.width - 2. * INSET) / PINS as f32).clamp(INSET, 68.)
		} else {
			TILE_PITCH.0
		};
		let top = grid.top + SEARCH_HEIGHT + HAIRLINE;
		let area = Rectangle {
			x: (width - grid.width) / 2. + INSET,
			y: if compact { grid.top } else { top },
			width: grid.width - 2. * INSET,
			height: if compact {
				SEARCH_HEIGHT
			} else {
				FIRST_ROW + grid.pin_spacing()
			},
		};
		Self {
			area,
			compact,
			grid,
			scroll,
			pitch,
		}
	}

	/// Return the gap and its visible insertion line together. Wrapped
	/// pins and a scrolled catalog keep the same targets as the artwork.
	pub fn destination(self, point: Point) -> Option<(usize, Rectangle)> {
		let grid = self.grid;
		let area = self.area;
		let center = area.center_x();
		let marker = |first: usize, columns: usize, pitch: f32, top: f32, bottom: f32| {
			let left = center - columns as f32 * pitch / 2.;
			let nearest = ((point.x - left) / pitch).round() as usize;
			let col = nearest.min(columns).min(grid.pins - first);
			let line = Rectangle {
				x: left + col as f32 * pitch - OUTLINE,
				y: top,
				width: UNIT,
				height: bottom - top,
			};
			(first + col, line)
		};
		if (self.compact || grid.pins == 0) && area.contains(point) {
			let top = area.y
				+ if self.compact && grid.pins > 0 {
					TEXT_INSET
				} else {
					GAP
				};
			let columns = if self.compact { PINS } else { grid.columns };
			return Some(marker(
				0,
				columns,
				self.pitch,
				top,
				area.y + area.height - GAP,
			));
		}
		let body = grid.top + SEARCH_HEIGHT + HAIRLINE;
		let bottom = grid.top + grid.height - SHORTCUT_HEIGHT - HAIRLINE;
		if !(body..bottom).contains(&point.y) || !(area.x..area.x + area.width).contains(&point.x) {
			return None;
		}
		let y = body + FIRST_ROW - if grid.fixed { 0. } else { self.scroll };
		let margin = (TILE_PITCH.1 - TILE_SIZE.1) / 2.;
		let row = ((point.y - y + margin) / TILE_PITCH.1).floor();
		let first = row as usize * grid.columns;
		if row < 0. || first >= grid.pins {
			return None;
		}
		let top = y + row * TILE_PITCH.1;
		Some(marker(
			first,
			grid.columns,
			TILE_PITCH.0,
			top.max(body),
			(top + TILE_SIZE.1).min(bottom),
		))
	}
}

impl Desktop {
	pub fn app_bounds(&self, grid: Grid, width: f32, index: usize) -> Rectangle {
		let top = grid.top + SEARCH_HEIGHT + HAIRLINE;
		let center = width / 2.;
		if !self.query.trim().is_empty() {
			let start =
				grid.result_height(self) - self.results.len() as f32 * RESULT_PITCH + GAP - INSET;
			return Rectangle {
				x: center - grid.width / 2. + GROUP,
				y: top + start + index as f32 * RESULT_PITCH - self.scroll_y,
				width: grid.width - GROUP * 2.,
				height: RESULT_PITCH - GAP,
			};
		}
		let (offset, start) = if index < grid.pins {
			(
				index,
				FIRST_ROW - if grid.fixed { 0. } else { self.scroll_y },
			)
		} else {
			(index - grid.pins, grid.catalog_start() - self.scroll_y)
		};
		Rectangle {
			x: center
				+ ((offset % grid.columns) as f32 + 0.5 - grid.columns as f32 / 2.) * TILE_PITCH.0
				- TILE_SIZE.0 / 2.,
			y: top + start + (offset / grid.columns) as f32 * TILE_PITCH.1,
			width: TILE_SIZE.0,
			height: TILE_SIZE.1,
		}
	}

	pub fn pin_input(&mut self, input: Input) -> Task<Msg> {
		use Edit::*;
		if !self.open || !matches!(self.proposal, Proposal::Idle) {
			return Task::none();
		}
		match (self.edit, input) {
			(None, Input::SelectedMenu) if !self.local.stale => {
				if let Some(Target::App(app)) = self.target(self.selected) {
					let index = self.selected - self.local.count();
					let bounds =
						self.app_bounds(Grid::new(self, self.size), self.size.width, index);
					return self.pin_input(Input::Menu(app, bounds.center()));
				}
			}
			(None, Input::Menu(app, anchor)) if self.results.contains(&app) => {
				self.local.pending = None;
				self.edit = Some(Menu { app, anchor });
			}
			(Some(Menu { app, .. }), Input::Confirm(id)) if app == id => {
				self.edit = None;
				if self.results.contains(&app) {
					return self.pin(app, None);
				}
			}
			(None, Input::Press(app, start)) if self.results.contains(&app) => {
				self.local.pending = None;
				self.edit = Some(Pressed { app, start });
			}
			(Some(Pressed { app, start }), Input::Move(id, at))
				if id == app && start.distance(at) >= 6. =>
			{
				self.edit = Some(Dragging { app, at });
				self.hovered = None;
				self.hover_start = None;
			}
			(Some(Dragging { app, .. }), Input::Move(id, at)) if id == app => {
				self.edit = Some(Dragging { app, at });
			}
			(Some(Pressed { app, .. }), Input::Release(id, inside)) if id == app => {
				self.edit = None;
				if inside && self.results.contains(&app) {
					return self.update(Msg::Open(app));
				}
			}
			(Some(Dragging { app, at }), Input::Release(id, _)) if id == app => {
				self.edit = None;
				let grid = Grid::new(self, self.size);
				let row = Row::new(grid, self.size.width, self.scroll_y);
				if let Some((gap, _)) = row.destination(at)
					&& self.results.contains(&app)
				{
					return self.pin(app, Some(gap));
				}
			}
			(_, Input::Cancel) => self.edit = None,
			_ => {}
		}
		Task::none()
	}
}
