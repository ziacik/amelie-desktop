use super::{Desktop, Extent, Position, Rect, Target};
use amelie_desktop::screenshot::{Action, Mode, Toolbar};
use smithay::input::{keyboard::Keysym, pointer::CursorIcon};

pub struct Picker {
	pub(super) toolbar: Toolbar,
	pub(super) output: Rect,
	pub(super) region: Rect,
	pub(super) target: Option<Target>,
	drag: Option<Drag>,
}

#[derive(Clone, Copy)]
struct Drag {
	start: Position,
	original: Rect,
	kind: Kind,
}

#[derive(Clone, Copy)]
enum Kind {
	Draw,
	Move,
	Resize(i32, i32),
}

pub(super) fn handles(rect: Rect) -> impl Iterator<Item = (Position, i32, i32)> {
	[-1, 0, 1].into_iter().flat_map(move |x| {
		[-1, 0, 1].into_iter().filter_map(move |y| {
			let pos =
				rect.loc + Position::from(((x + 1) * rect.size.w / 2, (y + 1) * rect.size.h / 2));
			(x != 0 || y != 0).then_some((pos, x, y))
		})
	})
}

fn moved(mut rect: Rect, delta: Position, extent: Extent) -> Rect {
	rect.loc.x = (rect.loc.x + delta.x).clamp(0, extent.w - rect.size.w);
	rect.loc.y = (rect.loc.y + delta.y).clamp(0, extent.h - rect.size.h);
	rect
}

impl Drag {
	fn apply(self, p: Position, extent: Extent) -> Rect {
		let delta = p - self.start;
		let mut rect = self.original;
		match self.kind {
			Kind::Move => return moved(rect, delta, extent),
			Kind::Draw => {
				let a = self.start;
				let edge = |v: i32, max: i32| if v == max - 1 { max } else { v };
				let x = edge(p.x.max(a.x), extent.w);
				let y = edge(p.y.max(a.y), extent.h);
				rect.loc = (p.x.min(a.x), p.y.min(a.y)).into();
				rect.size = ((x - rect.loc.x).max(1), (y - rect.loc.y).max(1)).into();
			}
			Kind::Resize(x, y) => {
				let axis = |dir, start: i32, len: i32, delta: i32, max: i32, pointer: i32| {
					let end = start + len;
					match dir {
						-1 => {
							let left = (start + delta).clamp(0, end - 1);
							(left, end - left)
						}
						1 if pointer == max - 1 => (start, max - start),
						1 => (start, (len + delta).clamp(1, max - start)),
						_ => (start, len),
					}
				};
				(rect.loc.x, rect.size.w) =
					axis(x, rect.loc.x, rect.size.w, delta.x, extent.w, p.x);
				(rect.loc.y, rect.size.h) =
					axis(y, rect.loc.y, rect.size.h, delta.y, extent.h, p.y);
			}
		}
		rect
	}
}

impl Picker {
	pub fn new(output: Rect) -> Self {
		let size = output.size;
		let region = Rect::new(
			output.loc + Position::from((size.w / 4, size.h / 4)),
			((size.w / 2).max(1), (size.h / 2).max(1)).into(),
		);
		let mut toolbar = Toolbar {
			mode: Mode::Region,
			hover: None,
			compact: false,
			available: true,
		};
		toolbar.compact = toolbar.size().0 + 32 > size.w;
		Self {
			region,
			output,
			toolbar,
			target: Some(Target::area(region)),
			drag: None,
		}
	}

	pub fn toolbar(&self) -> Toolbar {
		Toolbar {
			available: self.target.is_some(),
			..self.toolbar
		}
	}

	pub fn bar(&self) -> Rect {
		let (w, h) = self.toolbar.size();
		let s = self.output.size;
		let gap = 44.min((s.h - h).max(0) / 4);
		let mut rect = Rect::new(
			self.output.loc + Position::from(((s.w - w) / 2, (s.h - h - gap).max(0))),
			(w, h).into(),
		);
		if let Some(t) = self.target
			&& t.rect.overlaps(rect)
			&& t.rect.loc.y >= self.output.loc.y + gap + h + 12
		{
			rect.loc.y = self.output.loc.y + gap;
		}
		rect
	}

	fn action(&self, point: Position) -> Option<Action> {
		let local = point - self.bar().loc;
		self.toolbar().hit(local.x, local.y)
	}

	fn kind(&self, p: Position) -> Kind {
		if let Some((_, x, y)) = handles(self.region)
			.filter(|(pos, _, _)| (pos.x - p.x).abs() <= 13 && (pos.y - p.y).abs() <= 13)
			.min_by_key(|(pos, _, _)| (pos.x - p.x).abs() + (pos.y - p.y).abs())
		{
			Kind::Resize(x, y)
		} else if self.region.contains(p) {
			Kind::Move
		} else {
			Kind::Draw
		}
	}

	pub fn cursor(&self, p: Position) -> CursorIcon {
		if self.drag.is_none() && self.bar().contains(p) {
			return if self.action(p).is_some() {
				CursorIcon::Pointer
			} else {
				CursorIcon::Default
			};
		}
		if self.toolbar.mode != Mode::Region {
			return CursorIcon::Pointer;
		}
		match self.drag.map(|d| d.kind).unwrap_or_else(|| self.kind(p)) {
			Kind::Draw => CursorIcon::Crosshair,
			Kind::Move => CursorIcon::Move,
			Kind::Resize(0, _) => CursorIcon::NsResize,
			Kind::Resize(_, 0) => CursorIcon::EwResize,
			Kind::Resize(x, y) if x == y => CursorIcon::NwseResize,
			Kind::Resize(_, _) => CursorIcon::NeswResize,
		}
	}

	fn update_region(&mut self, rect: Rect) {
		self.region = rect;
		self.target = Some(Target::area(rect));
	}

	pub fn motion(&mut self, p: Position, extent: Extent) {
		if let Some(drag) = self.drag {
			self.update_region(drag.apply(p, extent));
		}
		self.toolbar.hover = if self.drag.is_none() {
			self.action(p)
		} else {
			None
		};
	}
}

impl Desktop {
	fn choose_target(&self, mode: Mode, point: Option<Position>) -> Option<Target> {
		let picker = self.capture.picker.as_ref()?;
		match mode {
			Mode::Region => Some(Target::area(picker.region)),
			Mode::Screen => Some(Target::area(
				point
					.and_then(|p| self.screen_at(p.to_f64()))
					.map_or(picker.output, |s| s.rect),
			)),
			Mode::Window => {
				let window = if let Some(p) = point {
					let id = self.hit(p.to_f64())?.2;
					self.windows.iter().find(|w| w.id == id)?
				} else {
					self.scene_windows(self.screen_at(picker.output.loc.to_f64())?)
						.next()?
				};
				Some(Target {
					rect: self.window_target(window.id)?,
					window: Some(window.id),
				})
			}
		}
	}

	fn capture_action(&mut self, action: Action, point: Option<Position>) {
		match action {
			Action::Select(mode) => {
				let target = self.choose_target(mode, point);
				let picker = self.capture.picker.as_mut().unwrap();
				picker.target = target;
				picker.toolbar.mode = mode;
				picker.drag = None;
				self.redraw = true;
			}
			Action::Cancel => self.cancel_capture(),
			Action::Capture => {
				if let Some(target) = self.capture.picker.as_ref().and_then(|p| p.target) {
					self.cancel_capture();
					self.capture.pending = Some(target);
				}
			}
		}
	}

	pub fn capture_button(&mut self, pressed: bool) {
		let p = self
			.seat
			.get_pointer()
			.unwrap()
			.current_location()
			.to_i32_floor();
		let Some(picker) = &mut self.capture.picker else {
			return;
		};
		if !pressed {
			picker.drag = None;
			picker.motion(p, self.size);
			self.redraw = true;
		} else if let Some(action) = picker.action(p) {
			self.capture_action(action, None);
		} else if !picker.bar().contains(p) {
			let mode = picker.toolbar.mode;
			if mode == Mode::Region {
				picker.drag = Some(Drag {
					start: p,
					original: picker.region,
					kind: picker.kind(p),
				});
				self.redraw = true;
			} else {
				self.capture_action(Action::Select(mode), Some(p));
			}
		}
	}

	pub fn capture_key(&mut self, key: Keysym, shift: bool) {
		let Some(picker) = &mut self.capture.picker else {
			return;
		};
		let step = if shift { 10 } else { 1 };
		let action = match key {
			Keysym::Escape => Action::Cancel,
			Keysym::Return | Keysym::KP_Enter | Keysym::Print | Keysym::space => Action::Capture,
			Keysym::Tab | Keysym::ISO_Left_Tab => {
				let mode = match (picker.toolbar.mode, shift) {
					(Mode::Region, false) | (Mode::Screen, true) => Mode::Window,
					(Mode::Window, false) | (Mode::Region, true) => Mode::Screen,
					_ => Mode::Region,
				};
				Action::Select(mode)
			}
			_ if picker.toolbar.mode == Mode::Region => {
				let delta = match key {
					Keysym::Left => (-step, 0),
					Keysym::Right => (step, 0),
					Keysym::Up => (0, -step),
					Keysym::Down => (0, step),
					_ => return,
				};
				picker.update_region(moved(picker.region, delta.into(), self.size));
				self.redraw = true;
				return;
			}
			_ => return,
		};
		self.capture_action(action, None);
	}
}
