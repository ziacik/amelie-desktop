mod focus;
use crate::{Desktop, Mode, Msg, catalog::App};
use amelie_desktop::{
	controls::{State, flat},
	theme::{self, Type},
};
use chrono::Datelike;
use iced::{
	Alignment::Center,
	Border, ContentFit, Element, Fill, Padding,
	widget::{container, image, mouse_area, opaque, responsive, row, space, stack, svg, tooltip},
};
use std::path::PathBuf;
type Ui<'a> = Element<'a, Msg>;

fn glyph(path: &str, size: u32) -> Ui<'static> {
	let source = format!(
		r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="{path}" stroke="#f5ffff" stroke-width="1.8" fill="none" stroke-linecap="round" stroke-linejoin="round"/></svg>"##
	);
	svg(svg::Handle::from_memory(source.into_bytes()))
		.width(size)
		.height(size)
		.into()
}

fn icon(app: &App, size: f32) -> Ui<'static> {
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
					.into();
			}
			Some("png") => {
				return image(image::Handle::from_path(path))
					.width(size)
					.height(size)
					.into();
			}
			_ => {}
		}
	}
	container(
		Type::Label
			.text(
				app.name
					.chars()
					.next()
					.unwrap_or('?')
					.to_uppercase()
					.to_string(),
			)
			.font(theme::BOLD)
			.size(size * 0.5)
			.color(theme::ACCENT),
	)
	.center(size)
	.style(move |_| container::background(theme::CARD).border(Border::default().rounded(size / 4.)))
	.into()
}

fn indicator(d: &Desktop, compact: bool) -> Ui<'_> {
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
	content = content.push(glyph(icon, 18));
	if !compact || value.percent.is_none() {
		content = content.push(Type::Label.text(value.label.as_str()).font(theme::BOLD));
	}
	if let Some(percent) = value.percent {
		content = content
			.push(
				progress_bar(0.0..=100.0, f32::from(percent))
					.length(if compact { 40 } else { 96 })
					.girth(6)
					.style(move |_| progress_bar::Style {
						background: theme::TEXT.scale_alpha(0.16).into(),
						bar: accent.into(),
						border: Border::default().rounded(3),
					}),
			)
			.push(
				Type::Label
					.text(format!("{percent} %"))
					.font(theme::BOLD)
					.size(14)
					.color(accent),
			);
	}
	container(
		container(content).padding([5, 12]).style(move |_| {
			container::background(theme::CARD).border(Border::default().rounded(16))
		}),
	)
	.center_x(Fill)
	.into()
}

fn battery_status(battery: crate::battery::Battery, compact: bool) -> Ui<'static> {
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
		Type::Label
			.text(if compact {
				format!("! {level}")
			} else {
				format!("Slabá batéria · {level}")
			})
			.color(theme::ERROR)
			.font(theme::BOLD)
	} else {
		Type::Label.text(level).color(theme::TEXT)
	};
	row![icon, label.size(14)].spacing(6).align_y(Center).into()
}

fn panel(d: &Desktop, width: f32) -> Ui<'_> {
	let width = (width - 2. * theme::INSET).min(theme::PANEL_WIDTH);
	let compact = width < 880.;
	let narrow = width < 690.;
	let tiny = width < 490.;
	let notice = d.feedback.is_some();
	let logo = svg(svg::Handle::from_memory(
		include_bytes!("../assets/mark.svg").as_slice(),
	))
	.width(26)
	.height(26);
	let mut brand = row![logo].align_y(Center).spacing(theme::GAP);
	if !narrow {
		brand = brand.push(Type::Action.text("Amélie"));
	}
	let mut bar = row![flat(brand, Msg::Toggle, State::default()).padding([6, 8])]
		.spacing(if compact { 4 } else { 8 })
		.align_y(Center);
	if d.panel_channel {
		let control = |label: &'static str, path: &str, msg| -> Ui {
			if narrow && !d.confirm_logout {
				let button = flat(glyph(path, 20), msg, State::default()).padding(8);
				tooltip(button, Type::Label.text(label), tooltip::Position::Right)
					.style(|_| {
						container::background(theme::SELECTION).border(iced::border::rounded(8))
					})
					.into()
			} else {
				flat(Type::Panel.text(label), msg, State::default())
					.padding(8)
					.into()
			}
		};
		if d.confirm_logout {
			bar = bar
				.push(control("Zrušiť", "", Msg::CancelLogout))
				.push(control("Odhlásiť sa?", "", Msg::Logout));
		} else {
			bar = bar
				.push(control(
					"Zamknúť",
					"M5 10h14v11H5z M8 10V7a4 4 0 0 1 8 0v3 M12 14v3",
					Msg::Lock,
				))
				.push(control(
					"Odhlásiť sa",
					"M9 4H4v16h5 M10 12h11m-5-5 5 5-5 5",
					Msg::Logout,
				));
		}
	}
	bar = if notice && !(tiny && d.confirm_logout) {
		bar.push(indicator(d, compact || d.battery.is_some_and(|b| b.low())))
	} else {
		bar.push(space().width(Fill))
	};
	if let Some(b) = d.battery
		&& !(tiny && (notice || d.confirm_logout))
	{
		bar = bar.push(battery_status(b, compact || notice));
	}
	if let Some(volume) = &d.volume
		&& !(tiny && (notice || d.confirm_logout))
	{
		let path = if volume == "Stíšené" {
			"M3 9h4l5-4v14l-5-4H3z M16 9l6 6m0-6-6 6"
		} else {
			"M3 9h4l5-4v14l-5-4H3z M16 9q3 3 0 6 M19 6q6 6 0 12"
		};
		let mut sound = row![glyph(path, 20)].spacing(6).align_y(Center);
		if !narrow && !(notice && compact) {
			sound = sound.push(Type::Panel.text(volume.as_str()));
		}
		bar = bar.push(flat(sound, Msg::Mute, State::default()).padding([7, 6]));
	}
	if !compact && !notice {
		let day = ["Po", "Ut", "St", "Št", "Pi", "So", "Ne"]
			[d.now.weekday().num_days_from_monday() as usize];
		let month = [
			"jan", "feb", "mar", "apr", "máj", "jún", "júl", "aug", "sep", "okt", "nov", "dec",
		][d.now.month0() as usize];
		bar = bar
			.push(
				Type::Panel
					.text(format!("{day}  {}. {month}", d.now.day()))
					.color(theme::SECONDARY),
			)
			.push(space().width(8));
	}
	if !tiny || !notice {
		bar = bar.push(Type::Action.text(d.now.format("%H:%M").to_string()));
	}
	if let Some(layout) = d.layout {
		let switch = flat(
			Type::Section
				.text(layout)
				.color(d.palette.accent)
				.width(40)
				.center(),
			Msg::SwitchLayout,
			State::default(),
		)
		.padding([7, 0]);
		bar = bar.push(
			tooltip(
				switch,
				Type::Label.text("Prepnúť klávesnicu · Super + medzerník"),
				tooltip::Position::Left,
			)
			.gap(6)
			.padding(8)
			.style(|_| container::background(theme::SELECTION).border(iced::border::rounded(8))),
		);
	}
	let pill = container(bar)
		.padding([0, 12])
		.center_y(theme::PANEL_HEIGHT)
		.width(width)
		.style(theme::panel);
	container(opaque(pill))
		.padding(Padding::default().top(theme::PANEL_TOP))
		.center_x(Fill)
		.into()
}

pub fn view(d: &Desktop) -> Ui<'_> {
	responsive(move |size| {
		if d.mode == Mode::Panel {
			return panel(d, size.width);
		}
		let backdrop: Ui = if d.mode == Mode::Preview {
			static WALL: std::sync::LazyLock<image::Handle> = std::sync::LazyLock::new(|| {
				image::Handle::from_bytes(include_bytes!("../assets/montmartre.png").as_slice())
			});
			image(WALL.clone())
				.width(Fill)
				.height(Fill)
				.content_fit(ContentFit::Cover)
				.into()
		} else {
			space().width(Fill).height(Fill).into()
		};
		let mut layers = stack![mouse_area(backdrop).on_press(Msg::Close)];
		if d.open {
			layers = layers.push(
				container(space())
					.width(Fill)
					.height(Fill)
					.style(move |_| container::background(theme::SCRIM.scale_alpha(d.progress))),
			);
		}
		if d.mode == Mode::Preview {
			layers = layers.push(panel(d, size.width));
		}
		if d.open {
			layers = layers.push(focus::view(d, size));
		}
		layers.into()
	})
	.into()
}

// Measure once in the wider selected face so the label does not reflow on focus.
impl App {
	pub fn label(&self) -> &str {
		self.tile_label.get_or_init(|| tile_label(&self.name))
	}
}
fn tile_label(name: &str) -> String {
	use iced::advanced::text::{self, Paragraph};
	let fits = |content: &str| {
		let p = iced::advanced::graphics::text::Paragraph::with_text(text::Text {
			content,
			bounds: iced::Size::new(theme::TILE_SIZE.0 - 6., f32::INFINITY),
			size: 15.into(),
			line_height: text::LineHeight::Absolute(20.into()),
			font: theme::BOLD,
			align_x: text::Alignment::Center,
			align_y: iced::alignment::Vertical::Center,
			shaping: text::Shaping::Advanced,
			wrapping: text::Wrapping::WordOrGlyph,
		});
		p.min_height() <= 40.
	};
	if fits(name) {
		return name.into();
	}
	let mut short: String = name.chars().take(40).collect();
	loop {
		short.push('…');
		if fits(&short) {
			return short;
		}
		short.pop();
		if short.pop().is_none() {
			return "…".into();
		}
	}
}
