use smithay::{
	utils::{Logical, Point, Rectangle, Size},
	wayland::shell::xdg::SurfaceCachedState,
};

pub type Rect = Rectangle<i32, Logical>;
pub type Extent = Size<i32, Logical>;
pub type Position = Point<i32, Logical>;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Placement {
	Floating,
	Maximized,
	Left,
	Right,
	Top,
	Bottom,
}

impl Placement {
	// Use the proposed rectangle before clamping. Ignore edges parallel to
	// the drag, so a window already touching the top can slide sideways.
	pub fn edge(rect: Rect, delta: Position, area: Extent) -> Option<Self> {
		let distances = [
			(rect.loc.x, delta.x < 0, Self::Left),
			(area.w - rect.loc.x - rect.size.w, delta.x > 0, Self::Right),
			(rect.loc.y, delta.y < 0, Self::Top),
			(area.h - rect.loc.y - rect.size.h, delta.y > 0, Self::Bottom),
		];
		distances
			.into_iter()
			.filter(|&(gap, toward, _)| toward && gap <= 0)
			.min_by_key(|&(gap, _, _)| gap)
			.map(|(_, _, edge)| edge)
	}

	pub fn bounds(self, floating: Rect, area: Extent, hints: SurfaceCachedState) -> Rect {
		let mut rect = Rect::from_size(area);
		match self {
			Self::Floating => rect = floating,
			Self::Maximized => return rect,
			Self::Left => rect.size.w /= 2,
			Self::Right => rect.size.w -= area.w / 2,
			Self::Top => rect.size.h /= 2,
			Self::Bottom => rect.size.h -= area.h / 2,
		}
		// Prefer a reachable top left corner even if the client cannot fit.
		let limit = |value: i32, available: i32, min: i32, max: i32| {
			let upper = if max > 0 {
				max.min(available)
			} else {
				available
			};
			value.min(upper).max(min).max(1)
		};
		rect.size.w = limit(rect.size.w, area.w, hints.min_size.w, hints.max_size.w);
		rect.size.h = limit(rect.size.h, area.h, hints.min_size.h, hints.max_size.h);
		let x = (area.w - rect.size.w).max(0);
		let y = (area.h - rect.size.h).max(0);
		rect.loc.x = if self == Self::Right {
			x
		} else {
			rect.loc.x.clamp(0, x)
		};
		rect.loc.y = if self == Self::Bottom {
			y
		} else {
			rect.loc.y.clamp(0, y)
		};
		rect
	}
}

pub fn initial(area: Extent, slot: usize) -> Rect {
	let step = slot as i32;
	Rect::new(
		(area.w * step / 16, area.h * step / 16).into(),
		((area.w * 3 / 4).max(1), (area.h * 3 / 4).max(1)).into(),
	)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn client_limits_and_small_outputs() {
		let area = (801, 601).into();
		let hints = SurfaceCachedState {
			min_size: (480, 160).into(),
			max_size: (0, 400).into(),
			..Default::default()
		};
		let floating = Rect::new((750, 590).into(), (1, 900).into());
		assert_eq!(
			Placement::Floating.bounds(floating, area, hints),
			Rect::new((321, 201).into(), (480, 400).into())
		);
		assert_eq!(Placement::Right.bounds(floating, area, hints).loc.x, 321);
		assert_eq!(
			Placement::Floating.bounds(floating, (300, 120).into(), hints),
			Rect::from_size((480, 160).into())
		);
		assert_eq!(
			Placement::Bottom.bounds(floating, area, Default::default()),
			Rect::new((0, 300).into(), (801, 301).into())
		);
	}

	#[test]
	fn snap_only_on_contact_in_the_drag_direction() {
		let area = (960, 600).into();
		let rect = |x, y| Rect::new((x, y).into(), (600, 400).into());
		assert_eq!(Placement::edge(rect(1, 0), (-99, 0).into(), area), None);
		assert_eq!(
			Placement::edge(rect(0, 0), (-100, 0).into(), area),
			Some(Placement::Left)
		);
		assert_eq!(
			Placement::edge(rect(370, -2), (270, -72).into(), area),
			Some(Placement::Right)
		);
		assert_eq!(Placement::edge(rect(20, 20), (-80, -50).into(), area), None);
	}
}
