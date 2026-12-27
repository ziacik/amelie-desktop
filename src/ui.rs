use crate::{BAR, Desktop, Mode, Msg, catalog::App};
use chrono::Datelike;
use iced::{
	Alignment::Center,
	Background, Border, Color, ContentFit, Element, Fill, Font, Shadow, Vector, color, font, mouse,
	widget::{
		button, column, container, image, mouse_area, opaque, row, space, stack, svg, text,
		text_input, tooltip,
	},
};
use std::path::PathBuf;

type Ui<'a> = Element<'a, Msg>;
const WHITE: Color = color!(0xf9f8f8);
const MUTED: Color = color!(0xbbb8bc);
const ACCENT: Color = color!(0xffac98);
const SEMI: Font = Font {
	weight: font::Weight::Semibold,
	..Font::DEFAULT
};

const CLEAR: Color = Color::TRANSPARENT;

fn fill(c: Color) -> container::Style {
	container::Style::default().background(c)
}
fn action(_: &iced::Theme, status: button::Status) -> button::Style {
	let bg = match status {
		button::Status::Pressed => color!(0x59434a),
		button::Status::Hovered => color!(0x332f33),
		_ => CLEAR,
	};
	button::Style {
		background: Some(bg.into()),
		text_color: WHITE,
		border: Border::default().rounded(8),
		..Default::default()
	}
}

fn glyph(path: &str, size: u32) -> Ui<'static> {
	let source = format!(
		r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="{path}" stroke="#cdcbce" stroke-width="1.8" fill="none" stroke-linecap="round" stroke-linejoin="round"/></svg>"##
	);
	svg(svg::Handle::from_memory(source.into_bytes()))
		.width(size)
		.height(size)
		.into()
}

fn icon(app: &App, size: f32, alpha: f32) -> Ui<'static> {
	let file = app.icon.as_ref().and_then(|id| {
		if id.starts_with('/') {
			Some(PathBuf::from(id))
		} else {
			freedesktop_icons::lookup(id)
				.with_cache()
				.with_size(96)
				.find()
		}
	});
	if let Some(path) = file.filter(|p| p.is_file()) {
		match path.extension().and_then(|ext| ext.to_str()) {
			Some("svg") => {
				return svg(svg::Handle::from_path(path))
					.width(size)
					.height(size)
					.opacity(alpha)
					.into();
			}
			Some("png") => {
				return image(image::Handle::from_path(path))
					.width(size)
					.height(size)
					.opacity(alpha)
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
		.size(size * 0.5)
		.color(ACCENT.scale_alpha(alpha)),
	)
	.center(size)
	.style(move |_| {
		fill(color!(0x4c3036).scale_alpha(alpha)).border(Border::default().rounded(size / 4.))
	})
	.into()
}

fn indicator(d: &Desktop) -> Ui<'_> {
	use iced::widget::progress_bar;
	let Some(value) = &d.feedback else {
		return space().width(Fill).into();
	};
	let accent = d.palette.accent;
	let mut content = row![].spacing(10).align_y(Center);
	let icon = match value.label.as_str() {
		"Hlasitosť" => "M3 9h4l5-4v14l-5-4H3z M16 9q3 3 0 6 M19 6q6 6 0 12",
		"Stíšené" => "M3 9h4l5-4v14l-5-4H3z M16 9l6 6m0-6-6 6",
		"Jas" => {
			"M7 12a5 5 0 1 0 10 0a5 5 0 1 0-10 0 M12 1v2m0 18v2M1 12h2m18 0h2M4 4l2 2m12 12 2 2M4 20l2-2M18 6l2-2"
		}
		"Klávesnica" => "M2 5h20v14H2z M6 9h.1m4 0h.1m4 0h.1m4 0h.1 M7 14h10",
		_ => "M5 12l5 5L20 7",
	};
	content = content
		.push(glyph(icon, 18))
		.push(text(value.label.as_str()).size(14).font(SEMI).color(WHITE));
	if let Some(percent) = value.percent {
		content = content
			.push(
				progress_bar(0.0..=100.0, f32::from(percent))
					.length(116)
					.girth(6)
					.style(move |_| progress_bar::Style {
						background: WHITE.scale_alpha(0.16).into(),
						bar: accent.into(),
						border: Border::default().rounded(3),
					}),
			)
			.push(
				text(format!("{percent} %"))
					.font(SEMI)
					.size(14)
					.color(accent),
			);
	}
	container(
		container(content)
			.padding([5, 12])
			.style(move |_| fill(accent.scale_alpha(0.11)).border(Border::default().rounded(16))),
	)
	.center_x(Fill)
	.into()
}

fn battery_status(battery: crate::battery::Battery) -> Ui<'static> {
	use crate::battery::State;
	let mark = match battery.state {
		State::Charging => "M11 8l-3 5h4l-2 4 5-6h-4l2-3",
		State::Discharging => "M10 8v8m-3-3 3 3 3-3",
		State::Full => "M6 12l3 3 5-6",
		State::Idle => "M7 12h6",
		State::Unknown => "",
	};
	let icon = glyph(
		&format!("M4 5h12q2 0 2 2v10q0 2-2 2H4q-2 0-2-2V7q0-2 2-2 M21 10v4 {mark}"),
		22,
	);
	let level = battery
		.percent
		.map_or_else(|| "—".into(), |p| format!("{p} %"));
	let label = if battery.low() {
		text(format!("Slabá batéria · {level}"))
			.color(color!(0xffaba3))
			.font(SEMI)
	} else {
		text(level).color(WHITE)
	};
	row![icon, label.size(14)].spacing(6).align_y(Center).into()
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
			text("Amélie").font(SEMI).size(15).color(d.palette.accent)
		]
		.spacing(8)
		.align_y(Center),
	)
	.padding([4, 10])
	.style(action)
	.on_press(Msg::Toggle);
	let day =
		["Po", "Ut", "St", "Št", "Pi", "So", "Ne"][d.now.weekday().num_days_from_monday() as usize];
	let month = [
		"jan", "feb", "mar", "apr", "máj", "jún", "júl", "aug", "sep", "okt", "nov", "dec",
	][d.now.month0() as usize];
	let mut status = row![].align_y(Center).spacing(14);
	if let Some(battery) = d.battery {
		status = status.push(battery_status(battery));
	}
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
			.style(action)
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
	if let Some(layout) = d.layout {
		let switch = button(
			text(layout)
				.size(14)
				.font(SEMI)
				.color(d.palette.accent)
				.center(),
		)
		.width(44)
		.padding([6, 0])
		.style(action)
		.on_press(Msg::SwitchLayout);
		status = status.push(
			tooltip(
				switch,
				text("Prepnúť klávesnicu · Super + medzerník")
					.size(14)
					.color(WHITE),
				tooltip::Position::Left,
			)
			.gap(6)
			.padding(8)
			.style(|_| fill(color!(0x25414a)).border(Border::default().rounded(8))),
		);
	}
	let session: Ui = if d.panel_channel {
		let control = |label: &'static str, msg| {
			button(text(label).size(14))
				.padding([5, 10])
				.style(action)
				.on_press(msg)
		};
		if d.confirm_logout {
			row![
				control("Zrušiť", Msg::CancelLogout),
				control("Odhlásiť sa?", Msg::Logout)
			]
			.spacing(8)
			.into()
		} else {
			row![
				control("Zamknúť", Msg::Lock),
				control("Odhlásiť sa", Msg::Logout)
			]
			.spacing(8)
			.into()
		}
	} else {
		space().into()
	};
	container(row![apps, session, indicator(d), status].align_y(Center))
		.padding(iced::Padding::default().left(8).right(22))
		.center_y(BAR)
		.width(Fill)
		.style(|_| fill(d.palette.tint(0.19).scale_alpha(0.94)))
		.into()
}

fn orbit(d: &Desktop, width: f32) -> Ui<'_> {
	let pitch = (width / 8.5).min(142.);
	let scale = (pitch / 120.).min(1.);
	let mut track = stack![space().width(Fill).height(Fill)];
	for (slot, index) in crate::slots(d.results.len(), d.selected) {
		let app = &d.apps[d.results[index]];
		let pos = slot as f32 + d.offset;
		let distance = pos.abs();
		let emphasis = (1. - distance).max(0.);
		let size = scale * (58. + emphasis * 31. - distance * 5.);
		let alpha = (1. - distance * 0.085).clamp(0., 1.) * (4. - distance).clamp(0., 1.);
		let side = scale * (84. + 32. * emphasis);
		let x = width * 0.5 + pitch * pos;
		if x < side / 2. || x > width - side / 2. {
			continue;
		}
		let y = 69.
			+ scale * (distance * distance * 7. + (1. - emphasis) * 19.)
			+ (1. - d.progress) * 35.;
		let tile = button(container(icon(app, size, alpha)).center(side))
			.padding(0)
			.style(move |_, status| {
				let hover = matches!(status, button::Status::Hovered | button::Status::Pressed);
				let a = if hover { 1. } else { emphasis };
				button::Style {
					background: Some(d.palette.accent.scale_alpha(a * 0.21).into()),
					border: Border {
						width: 1.,
						radius: (0.28 * side).into(),
						color: d.palette.accent.scale_alpha(0.52 * a),
					},
					shadow: Shadow {
						color: Color::BLACK.scale_alpha(a * 0.24),
						offset: Vector::new(0., 10.),
						blur_radius: 28.,
					},
					..Default::default()
				}
			})
			.on_press(Msg::Select(index));
		track = track.push(iced::widget::pin(tile).x(x - side / 2.).y(y - side / 2.));
	}
	track.into()
}

fn launcher(d: &Desktop) -> Ui<'_> {
	let search = text_input("Hľadať aplikáciu…", &d.query)
		.id("query")
		.on_input(Msg::Search)
		.size(17)
		.padding(0)
		.style(|_, _| text_input::Style {
			background: Background::Color(CLEAR),
			border: Border::default(),
			icon: MUTED,
			placeholder: color!(0xe1dade),
			value: WHITE,
			selection: d.palette.tint(0.53),
		});
	let field = container(
		row![
			glyph(
				"M16.5 16.5 22 22 M18.5 10.5a8 8 0 1 1-16 0 8 8 0 1 1 16 0",
				21
			),
			search
		]
		.spacing(13)
		.align_y(Center),
	)
	.padding([14, 21])
	.max_width(372)
	.width(Fill)
	.style(|_| {
		fill(d.palette.tint(0.22).scale_alpha(0.81)).border(Border {
			radius: 28.into(),
			width: 1.,
			color: d.palette.accent.scale_alpha(0.36),
		})
	});
	use crate::Proposal;
	if !matches!(d.proposal, Proposal::Idle) {
		let mut card = column![
			field,
			text(match d.planner {
				Some(crate::Planner::Codex) => "OpenAI · Codex cez ChatGPT",
				_ => "Skúšobný návrh · Len na tomto zariadení",
			})
			.size(16)
			.color(color!(0xb2ccce))
		]
		.spacing(16)
		.align_x(Center);
		let mut controls = row![].spacing(8);
		if !matches!(d.proposal, Proposal::Sending) {
			controls = controls.push(
				button("Zrušiť  Esc")
					.on_press(Msg::Close)
					.padding(12)
					.style(action),
			);
		}
		let (heading, label, confirm) = match &d.proposal {
			Proposal::Choose(rows, i) => {
				let step = |label: &'static str, n| {
					button(label)
						.padding(12)
						.style(action)
						.on_press(Msg::Step(n))
				};
				controls = controls.push(step("↑", -1)).push(step("↓", 1));
				(
					format!("Vyber okno ({} z {})", i + 1, rows.len()),
					rows[*i].as_str(),
					Some("Vybrať"),
				)
			}
			Proposal::Review(label, _) => {
				("Aktivovať okno?".into(), label.as_str(), Some("Aktivovať"))
			}
			Proposal::Share => (
				"Odoslať tento text do OpenAI?".into(),
				d.query.as_str(),
				Some("Odoslať raz"),
			),
			Proposal::Planning { .. } => ("Pripravujem návrh…".into(), "", None),
			Proposal::Loading => ("Hľadám okná…".into(), "", None),
			Proposal::Sending => ("Aktivujem okno…".into(), "", None),
			Proposal::Idle => unreachable!(),
		};
		if let Some(caption) = confirm {
			controls = controls.push(
				button(text(caption).font(SEMI))
					.on_press(Msg::Run)
					.padding(12)
					.style(|theme, status| button::Style {
						background: Some(
							if status == button::Status::Hovered {
								color!(0xb2ffed)
							} else {
								color!(0x75efd0)
							}
							.into(),
						),
						text_color: color!(0x10232a),
						border: Border::default().rounded(13),
						..action(theme, status)
					}),
			);
		}
		card = card
			.push(text(heading).font(SEMI).size(19).color(color!(0xf5ffff)))
			.push(text(label).size(18).color(color!(0xf5ffff)).center())
			.push(controls);
		return container(opaque(
			container(card)
				.padding(24)
				.width(Fill)
				.max_width(560)
				.style(|_| fill(color!(0x10232a)).border(Border::default().rounded(24))),
		))
		.padding(16)
		.center(Fill)
		.into();
	}
	let name = d
		.results
		.get(d.selected)
		.map(|&id| d.apps[id].name.as_str())
		.unwrap_or("Žiadne výsledky");
	let mut caption = row![].align_y(Center).spacing(13);
	let arrow = |path, step| {
		button(glyph(path, 20))
			.padding(9)
			.on_press(Msg::Step(step))
			.style(action)
	};
	if d.results.len() > 1 {
		caption = caption.push(arrow("M15 5l-7 7 7 7", -1));
	}
	caption = caption.push(text(name).font(SEMI).size(22).color(WHITE).center());
	if d.results.len() > 1 {
		caption = caption.push(arrow("M9 5l7 7-7 7", 1));
	}
	let arc = container(iced::widget::responsive(move |size| orbit(d, size.width)))
		.width(Fill)
		.height(206);
	let marker = container(space())
		.width(26)
		.height(3)
		.style(|_| fill(d.palette.accent).border(Border::default().rounded(2)));
	let stage = stack![
		arc,
		container(column![marker, caption].spacing(6).align_x(Center))
			.center_x(Fill)
			.padding(iced::Padding::default().top(141))
	];
	let mut body = column![stage, space().height(40), opaque(field)].align_x(Center);
	if let Some(planner) = d.planner {
		body = body.push(opaque(
			button(match planner {
				crate::Planner::Codex => "Skontrolovať text pre Codex · Ctrl+Enter",
				crate::Planner::Fixture => "Skúšobný návrh · Ctrl+Enter",
			})
			.on_press(Msg::Ask)
			.style(action),
		));
	}
	if let Some(error) = &d.error {
		body = body.push(text(error).color(ACCENT).size(15));
	}
	let content = container(body).width(Fill).align_bottom(Fill).padding(
		iced::Padding::default()
			.bottom(18. * d.progress)
			.left(14)
			.right(14),
	);
	mouse_area(content)
		.on_scroll(|change| match change {
			mouse::ScrollDelta::Lines { x, y } => Msg::Step(if x.abs() > y.abs() {
				-x.signum() as isize
			} else {
				-y.signum() as isize
			}),
			mouse::ScrollDelta::Pixels { x, y } => {
				Msg::Wheel(if x.abs() > y.abs() { -x } else { -y })
			}
		})
		.into()
}
pub fn view(d: &Desktop) -> Ui<'_> {
	if d.mode == Mode::Panel {
		return panel(d);
	}
	let backdrop: Ui = if d.mode == Mode::Preview {
		static WALL: std::sync::OnceLock<image::Handle> = std::sync::OnceLock::new();
		image(
			WALL.get_or_init(|| {
				image::Handle::from_bytes(&include_bytes!("../assets/montmartre.png")[..])
			})
			.clone(),
		)
		.width(Fill)
		.height(Fill)
		.content_fit(ContentFit::Cover)
		.into()
	} else {
		container(space())
			.width(Fill)
			.height(Fill)
			.style(|_| fill(CLEAR))
			.into()
	};
	let mut layers = stack![mouse_area(backdrop).on_press(Msg::Close)];
	if d.open {
		let opacity = d.progress;
		let shade = container(space()).width(Fill).height(Fill).style(move |_| {
			let shade = iced::gradient::Linear::new(std::f32::consts::PI)
				.add_stop(0., color!(0x130e18).scale_alpha(0.12 * opacity))
				.add_stop(0.3, color!(0x120e17).scale_alpha(0.2 * opacity))
				.add_stop(0.69, d.palette.tint(0.16).scale_alpha(0.82 * opacity))
				.add_stop(1., d.palette.tint(0.09).scale_alpha(0.96 * opacity));
			container::Style::default().background(shade)
		});
		layers = layers.push(shade).push(launcher(d));
	}
	if d.mode == Mode::Preview {
		layers = layers.push(panel(d));
	}
	layers.into()
}
