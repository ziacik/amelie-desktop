use super::*;
use crate::{
	catalog::PINS,
	pins::{Edit, Input, Row},
};
use iced::widget::column;
use iced::{
	Event, Point,
	advanced::{Clipboard, Shell, widget::tree},
};

struct Gesture<'a> {
	d: &'a Desktop,
	grid: Grid,
}

#[derive(Default)]
struct Held {
	point: Option<Point>,
	source: Option<(usize, Rectangle)>,
}

impl Gesture<'_> {
	fn hit(&self, at: Point, width: f32) -> Option<(usize, Rectangle)> {
		let grid = self.grid;
		let top = grid.top + SEARCH_HEIGHT + HAIRLINE;
		let bottom = grid.top + grid.height - SHORTCUT_HEIGHT - HAIRLINE;
		if at.y < top || at.y >= bottom {
			return None;
		}
		// Clipped catalog rows can be directly behind the fixed pins.
		let mut visible = if !grid.fixed {
			0..self.d.results.len()
		} else if at.y < top + grid.catalog_start() {
			0..grid.pins
		} else {
			grid.pins..self.d.results.len()
		};
		visible.find_map(|index| {
			let bounds = self.d.app_bounds(grid, width, index);
			bounds.contains(at).then(|| (self.d.results[index], bounds))
		})
	}
}

impl Widget<Msg, Theme, Renderer> for Gesture<'_> {
	fn tag(&self) -> tree::Tag {
		tree::Tag::of::<Held>()
	}
	fn state(&self) -> tree::State {
		tree::State::new(Held::default())
	}

	fn size(&self) -> Size<Length> {
		Size::new(Fill, Fill)
	}

	fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
		layout::atomic(limits, Fill, Fill)
	}

	fn draw(
		&self,
		_: &Tree,
		_: &mut Renderer,
		_: &Theme,
		_: &renderer::Style,
		_: Layout<'_>,
		_: mouse::Cursor,
		_: &Rectangle,
	) {
	}

	fn update(
		&mut self,
		tree: &mut Tree,
		event: &Event,
		layout: Layout<'_>,
		cursor: mouse::Cursor,
		_: &Renderer,
		_: &mut dyn Clipboard,
		shell: &mut Shell<'_, Msg>,
		_: &Rectangle,
	) {
		let held = tree.state.downcast_mut::<Held>();
		// Layer shell may deliver a press and multiple moves in one batch.
		// Iced supplies its final cursor to every event. Keep the actual
		// position at the press to avoid grabbing the destination instead.
		let input = match event {
			Event::Mouse(mouse::Event::CursorMoved { position }) => {
				held.point = Some(*position);
				let Some((app, _)) = held.source else { return };
				Input::Move(app, *position)
			}
			Event::Mouse(mouse::Event::ButtonPressed(button)) => {
				let Some(at) = held.point.take().or_else(|| cursor.position()) else {
					return;
				};
				if *button == mouse::Button::Left && !self.d.query.trim().is_empty() {
					return;
				}
				let Some((id, bounds)) = self.hit(at, layout.bounds().width) else {
					return;
				};
				match button {
					mouse::Button::Right => Input::Menu(id, at),
					mouse::Button::Left => {
						held.source = Some((id, bounds));
						Input::Press(id, at)
					}
					_ => return,
				}
			}
			Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
				let Some((app, bounds)) = held.source.take() else {
					return;
				};
				let at = held.point.take().or_else(|| cursor.position());
				Input::Release(app, at.is_some_and(|p| bounds.contains(p)))
			}
			Event::Mouse(mouse::Event::CursorLeft)
			| Event::Window(iced::window::Event::Unfocused) => {
				held.point = None;
				if held.source.take().is_none() {
					return;
				}
				Input::Cancel
			}
			Event::Window(iced::window::Event::RedrawRequested(_)) => {
				held.point = None;
				return;
			}
			_ => return,
		};
		shell.publish(Msg::Pins(input));
		shell.capture_event();
	}
}

fn place<'a>(child: impl Into<Ui<'a>>, x: f32, y: f32) -> Ui<'a> {
	container(child)
		.padding(Padding::default().left(x.max(0.)).top(y.max(0.)))
		.into()
}

fn menu(d: &Desktop, size: Size, app: usize, anchor: Point) -> Ui<'_> {
	let (label, path) = if d.home.pins.contains(&app) {
		(
			"Odopnúť",
			"M3 3l18 18 M8 8l-1 4-3 3h11 M10 4h7l-2 2 1 4 M10 15l-1 6",
		)
	} else {
		("Pripnúť", "M7 3h10l-2 3 1 6 3 3H5l3-3 1-6z M12 15v6")
	};
	let width = 216_f32.min(size.width - 2. * INSET);
	let title = container(
		Type::Hint
			.text(theme::two_lines(
				&d.apps[app].name,
				width - 4. * GAP,
				Type::Hint,
			))
			.wrapping(iced::widget::text::Wrapping::WordOrGlyph)
			.color(SECONDARY),
	)
	.width(Fill)
	.center_y(44)
	.clip(true)
	.padding([0., GAP]);
	let action = flat(
		row![
			super::super::glyph(path, 18),
			Type::Panel.text(label),
			space().width(Fill),
			key("Enter")
		]
		.align_y(Center)
		.spacing(GAP)
		.height(44)
		.padding([0., GAP]),
		Msg::Pins(Input::Confirm(app)),
		State {
			focused: true,
			..State::default()
		},
	);
	let sheet = container(column![title, action].width(Fill).spacing(UNIT))
		.width(width)
		.padding(GAP)
		.style(|_| {
			container::background(CARD).border(
				iced::border::rounded(CARD_RADIUS)
					.color(DIVIDER)
					.width(HAIRLINE),
			)
		});
	let x = (anchor.x + GAP).min(size.width - width - INSET);
	let y = (anchor.y + GAP).min(size.height - 108. - INSET);
	let close = Msg::Pins(Input::Cancel);
	let outside = mouse_area(space().width(Fill).height(Fill))
		.on_press(close.clone())
		.on_right_press(close)
		.on_scroll(|_| Msg::Pins(Input::Cancel));
	stack![outside, place(sheet, x, y)].into()
}

fn drag(d: &Desktop, size: Size, grid: Grid, app: usize, at: Point) -> Ui<'_> {
	let surface = d.theme();
	let zone = Row::new(grid, size.width, d.scroll_y);
	let area = zone.area;
	let destination = zone.destination(at);
	let full = grid.pins == PINS && !d.home.pins.contains(&app);
	let accent = if full { ERROR } else { d.palette.accent };
	let mut layers = stack![space().width(Fill).height(Fill)];
	if zone.compact || grid.pins == 0 {
		let mut content = column![
			Type::Section
				.text(if grid.pins == 0 {
					"Pripnuté · Potiahni sem prvú aplikáciu"
				} else {
					"Pripnuté"
				})
				.color(accent)
		]
		.spacing(UNIT)
		.align_x(Center);
		if grid.pins > 0 {
			let mut pins = row![];
			for &id in &d.home.pins {
				pins = pins.push(
					container(icon(&d.apps[id], (zone.pitch - GAP).min(40.), &surface))
						.center_x(zone.pitch),
				);
			}
			content = content.push(pins.width(zone.pitch * PINS as f32));
		}
		let strip = container(content)
			.center_x(area.width)
			.center_y(area.height)
			.style(move |_| {
				container::background(SURFACE).border(
					iced::border::rounded(TILE_RADIUS)
						.color(accent)
						.width(HAIRLINE),
				)
			});
		layers = layers.push(place(strip, area.x, area.y));
	}
	if let Some((_, line)) = destination
		&& !full
	{
		let marker = container(space())
			.width(line.width)
			.height(line.height)
			.style(move |_| container::background(accent).border(iced::border::rounded(OUTLINE)));
		layers = layers.push(place(marker, line.x, line.y));
	}
	let badge = container(icon(&d.apps[app], 36., &surface))
		.center(52.)
		.style(move |_| {
			container::background(CARD).border(
				iced::border::rounded(TILE_RADIUS)
					.color(accent)
					.width(OUTLINE),
			)
		});
	layers
		.push(place(
			badge,
			if at.x + INSET + 52. > size.width - GAP {
				at.x - INSET - 52.
			} else {
				at.x + INSET
			},
			(at.y + INSET).min(size.height - 52. - GAP),
		))
		.into()
}

pub(super) fn overlay<'a>(d: &'a Desktop, size: Size, grid: Grid, base: Ui<'a>) -> Ui<'a> {
	if !matches!(d.proposal, Proposal::Idle) {
		return stack![base].width(Fill).height(Fill).into();
	}
	let layers = stack![base, Ui::new(Gesture { d, grid })]
		.width(Fill)
		.height(Fill);
	let top = match d.edit {
		Some(Edit::Menu { app, anchor }) => menu(d, size, app, anchor),
		Some(Edit::Dragging { app, at }) => drag(d, size, grid, app, at),
		_ => return layers.into(),
	};
	layers.push(top).into()
}
