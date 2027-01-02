use super::*;
use crate::{
	Msg,
	grid::Grid,
	pins::{Edit, Input, Row},
};
use amelie_desktop::{rasterize, theme};
use iced::Point;

#[test]
fn the_visible_gap_is_the_saved_position_on_wrapped_and_scrolled_rows() {
	theme::load_fonts();
	let mut d = specimen();
	let _ = d.update(Msg::Resize(Size::new(540., 480.)));
	let original = d.home.pins.clone();
	let id = original[0];
	for (scroll, at, x, y) in [
		(0., Point::new(380., 351.), 378, 348),
		(200., Point::new(501., 139.), 508, 139),
	] {
		d.scroll_y = scroll;
		let grid = Grid::new(&d, d.size);
		let row = Row::new(grid, d.size.width, scroll);
		assert_eq!(row.destination(at).unwrap().0, 7);
		assert!(row.destination(Point::new(10., at.y)).is_none());
		assert!(row.destination(Point::new(at.x, 410.)).is_none());
		let _ = d.pin_input(Input::Press(id, Point::new(108., 262.)));
		let _ = d.pin_input(Input::Move(id, at));
		assert!(matches!(d.edit, Some(Edit::Dragging { .. })));
		assert_eq!(d.home.pins, original);
		for scale in [1, 2] {
			let rgba = rasterize(
				ui::snapshot(&d),
				&d.theme(),
				Size::new(540, 480),
				scale,
				Color::BLACK,
			)
			.unwrap();
			let at = ((540 * scale * y + x) * scale * 4) as usize;
			assert_eq!(rgba[at..at + 3], [117, 239, 208]);
		}
		let _ = d.update(Msg::Close);
		let _ = d.pin_input(Input::Release(id, true));
		assert_eq!(d.home.pins, original);
		assert!(d.edit.is_none() && d.open);
	}
	d.scroll_y = 0.;
	let _ = d.pin_input(Input::Press(id, Point::new(108., 262.)));
	let _ = d.pin_input(Input::Move(id, Point::new(380., 351.)));
	let _ = d.pin_input(Input::Release(id, false));
	assert_eq!(d.home.pins.last(), Some(&id));
	assert_eq!(d.home.pins[..6], original[1..]);
}
