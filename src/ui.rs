use crate::{BAR, Desktop, Mode, Msg, PAGE, catalog::App};
use chrono::Datelike;
use iced::{
	Alignment::Center,
	Background, Border, Color, ContentFit, Element, Fill, Font, Shadow, Vector, color, font, mouse,
	widget::{
		button, column, container, image, mouse_area, opaque, row, space, stack, svg, text,
		text_input,
	},
};
use std::path::PathBuf;

type Ui<'a> = Element<'a, Msg>;
const WHITE: Color = color!(0xf7fbf9);
const MUTED: Color = color!(0xa7bab5);
const MINT: Color = color!(0x96e3c5);
const SEMI: Font = Font {
	weight: font::Weight::Semibold,
	..Font::DEFAULT
};
const LINE: Color = color!(0x35433f);
const CLEAR: Color = Color::TRANSPARENT;

fn fill(c: Color) -> container::Style {
	container::Style::default().background(c)
}
fn action(active: bool) -> impl Fn(&iced::Theme, button::Status) -> button::Style {
	move |_, status| {
		let bg = match status {
			button::Status::Pressed => color!(0x375d50),
			button::Status::Hovered => color!(0x2a403b),
			_ if active => color!(0x23493e),
			_ => CLEAR,
		};
		button::Style {
			background: Some(bg.into()),
			text_color: WHITE,
			border: Border::default().rounded(10),
			..Default::default()
		}
	}
}

fn glyph(path: &str, size: u32) -> Ui<'static> {
	let source = format!(
		r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="{path}" stroke="#c1dfd5" stroke-width="1.8" fill="none" stroke-linecap="round" stroke-linejoin="round"/></svg>"##
	);
	svg(svg::Handle::from_memory(source.into_bytes()))
		.width(size)
		.height(size)
		.into()
}

fn icon(app: &App) -> Ui<'static> {
	let file = app.icon.as_ref().and_then(|id| {
		if id.starts_with('/') {
			Some(PathBuf::from(id))
		} else {
			freedesktop_icons::lookup(id)
				.with_cache()
				.with_size(48)
				.find()
		}
	});
	if let Some(path) = file.filter(|p| p.is_file()) {
		match path.extension().and_then(|ext| ext.to_str()) {
			Some("svg") => {
				return svg(svg::Handle::from_path(path))
					.width(30)
					.height(30)
					.into();
			}
			Some("png") => {
				return image(image::Handle::from_path(path))
					.width(30)
					.height(30)
					.into();
			}
			_ => {}
		}
	}
	container(
		text(
			app.name
				.chars()
				.next()
				.unwrap_or('?')
				.to_uppercase()
				.to_string(),
		)
		.font(SEMI)
		.size(16)
		.color(MINT),
	)
	.center(30)
	.style(|_| fill(color!(0x29413d)).border(Border::default().rounded(8)))
	.into()
}

fn panel(d: &Desktop) -> Ui<'_> {
	let logo = svg(svg::Handle::from_memory(
		&include_bytes!("../assets/mark.svg")[..],
	))
	.width(24)
	.height(24);
	let apps = button(
		row![
			logo,
			text("Amélie").font(SEMI).size(15),
			space().width(5),
			glyph("M3 3h7v7H3z M14 3h7v7h-7z M3 14h7v7H3z M14 14h7v7h-7z", 15),
			text("Aplikácie").size(14)
		]
		.spacing(9)
		.align_y(Center),
	)
	.padding([4, 10])
	.style(action(false))
	.on_press(Msg::Toggle);
	let day =
		["Po", "Ut", "St", "Št", "Pi", "So", "Ne"][d.now.weekday().num_days_from_monday() as usize];
	let month = [
		"jan", "feb", "mar", "apr", "máj", "jún", "júl", "aug", "sep", "okt", "nov", "dec",
	][d.now.month0() as usize];
	let mut status = row![].align_y(Center).spacing(14);
	if let Some(volume) = &d.volume {
		let sound = if volume == "Stíšené" {
			"M3 9h4l5-4v14l-5-4H3z M16 9l6 6m0-6-6 6"
		} else {
			"M3 9h4l5-4v14l-5-4H3z M16 9q3 3 0 6 M19 6q6 6 0 12"
		};
		status = status.push(
			button(
				row![glyph(sound, 18), text(volume).size(13)]
					.spacing(7)
					.align_y(Center),
			)
			.on_press(Msg::Mute)
			.style(action(false))
			.padding([5, 8]),
		);
	}
	let date = format!("{day}  {}. {month}", d.now.day());
	status = status.push(text(date).size(14).color(MUTED)).push(
		text(d.now.format("%H:%M").to_string())
			.size(15)
			.font(SEMI)
			.color(WHITE),
	);
	container(row![apps, space().width(Fill), status].align_y(Center))
		.padding(iced::Padding::default().left(8).right(22))
		.center_y(BAR)
		.width(Fill)
		.style(|_| fill(color!(0x0c1817)))
		.into()
}

fn line() -> Ui<'static> {
	container(space())
		.height(1)
		.width(Fill)
		.style(|_| fill(LINE))
		.into()
}

fn key(label: &'static str) -> Ui<'static> {
	container(text(label).size(12).color(WHITE))
		.padding([2, 6])
		.style(|_| {
			fill(color!(0x23312e)).border(Border {
				radius: 5.into(),
				width: 1.,
				color: LINE,
			})
		})
		.into()
}

fn launcher(d: &Desktop) -> Ui<'_> {
	let search = text_input("Vyhľadať aplikáciu…", &d.query)
		.id("query")
		.on_input(Msg::Search)
		.size(20)
		.padding(0)
		.style(|_, _| text_input::Style {
			background: Background::Color(CLEAR),
			border: Border::default(),
			icon: MUTED,
			placeholder: MUTED,
			value: WHITE,
			selection: color!(0x346d5b),
		});
	let close = button(key("Esc"))
		.padding(0)
		.style(action(false))
		.on_press(Msg::Close);
	let head = row![
		glyph(
			"M16.5 16.5 22 22 M18.5 10.5a8 8 0 1 1-16 0 8 8 0 1 1 16 0",
			24
		),
		search,
		close
	]
	.align_y(Center)
	.spacing(15)
	.padding([20, 22]);
	let start = d.selected / PAGE * PAGE;
	let count = d.results.len();
	let label = if d.query.is_empty() {
		"Aplikácie"
	} else {
		"Výsledky"
	};
	let sub = row![
		text(label).size(13).font(SEMI).color(MINT),
		space().width(Fill),
		text(format!("{} / {}", (d.selected + 1).min(count), count))
			.size(13)
			.color(MUTED)
	]
	.padding(iced::Padding::default().left(12).right(12).top(2).bottom(6));
	let mut list = column![sub].spacing(3).padding(12);
	for (i, &id) in d.results.iter().enumerate().skip(start).take(PAGE) {
		let app = &d.apps[id];
		let current = i == d.selected;
		let mut content = row![
			icon(app),
			text(&app.name)
				.size(16)
				.color(WHITE)
				.wrapping(text::Wrapping::None)
				.width(Fill)
		]
		.align_y(Center)
		.spacing(15);
		if current {
			content = content.push(glyph("M20 5v10H4m5-5-5 5 5 5", 18));
		}
		list = list.push(
			button(content)
				.on_press(Msg::Select(i))
				.width(Fill)
				.style(action(current))
				.padding([9, 13]),
		);
	}
	if count == 0 {
		list = list.push(
			container(text("Nenašla sa žiadna aplikácia").size(16).color(MUTED))
				.center_x(Fill)
				.center_y(105),
		);
	}
	let results = mouse_area(list.height(354)).on_scroll(|change| {
		let y = match change {
			mouse::ScrollDelta::Lines { y, .. } | mouse::ScrollDelta::Pixels { y, .. } => y,
		};
		Msg::Step(if y > 0. {
			-1
		} else if y < 0. {
			1
		} else {
			0
		})
	});
	let foot: Ui = if let Some(error) = &d.error {
		container(text(error).size(14).color(color!(0xff9082)))
			.padding([14, 21])
			.into()
	} else {
		row![
			key("↑"),
			key("↓"),
			text("Výber").size(13).color(MUTED),
			space().width(Fill),
			key("Enter"),
			text("Otvoriť").size(13).color(MUTED)
		]
		.spacing(7)
		.padding([12, 23])
		.align_y(Center)
		.into()
	};
	let card = container(column![head, line(), results, line(), foot])
		.max_width(548)
		.width(Fill)
		.padding(1)
		.style(|_| container::Style {
			background: Some(color!(0x11201e).into()),
			border: Border {
				radius: 20.into(),
				width: 1.,
				color: color!(0x49605a),
			},
			shadow: Shadow {
				color: Color::BLACK.scale_alpha(0.35),
				offset: Vector::new(0., 14.),
				blur_radius: 45.,
			},
			..Default::default()
		});
	container(opaque(card)).center(Fill).padding(14).into()
}

pub fn view(d: &Desktop) -> Ui<'_> {
	if d.mode == Mode::Panel {
		return panel(d);
	}
	let backdrop: Ui = if d.mode == Mode::Preview {
		svg(svg::Handle::from_memory(
			&include_bytes!("../assets/velours.svg")[..],
		))
		.width(Fill)
		.height(Fill)
		.content_fit(ContentFit::Cover)
		.into()
	} else {
		container(space())
			.width(Fill)
			.height(Fill)
			.style(|_| fill(Color::BLACK.scale_alpha(0.28)))
			.into()
	};
	let mut layers = stack![mouse_area(backdrop).on_press(Msg::Close)];
	if d.open {
		layers = layers.push(launcher(d));
	}
	if d.mode == Mode::Preview {
		layers = layers.push(panel(d));
	}
	layers.into()
}
