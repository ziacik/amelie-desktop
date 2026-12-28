use super::{Ui, icon};
use crate::{
	Desktop, Msg, Planner, Proposal,
	grid::{FIRST_ROW, Grid, RESULT_PITCH, SECTION},
};
use amelie_desktop::{
	controls::{Control, State, flat},
	theme::{self, Type, *},
};
use iced::{
	Alignment::Center,
	Fill, Padding, Size,
	widget::{column, container, mouse_area, opaque, row, scrollable, space, svg, tooltip},
};

fn divider() -> Ui<'static> {
	container(space())
		.height(HAIRLINE)
		.width(Fill)
		.style(|_| container::background(DIVIDER))
		.into()
}

fn key(label: &'static str) -> Ui<'static> {
	container(Type::Key.text(label).font(BOLD))
		.padding([0, 10])
		.center_y(KEY_HEIGHT)
		.style(|_| container::background(KEY).border(iced::border::rounded(KEY_RADIUS)))
		.into()
}

fn hint(shortcut: &'static str, label: &'static str) -> Ui<'static> {
	row![key(shortcut), Type::Hint.text(label).color(SECONDARY)]
		.spacing(GAP)
		.align_y(Center)
		.into()
}

fn query(d: &Desktop, compact: bool) -> Ui<'static> {
	let state = State {
		focused: true,
		..State::default()
	};
	let input = Control::new(state, Msg::Editing, Msg::Editing, Msg::Editing).query(
		"query",
		if compact {
			"Hľadaj…"
		} else {
			"Hľadaj alebo sa opýtaj Amélie…"
		},
		&d.query,
		Msg::Search,
	);
	let mark = svg(svg::Handle::from_memory(
		include_bytes!("../../assets/spark.svg").as_slice(),
	))
	.width(26)
	.height(26)
	.style(|t: &iced::Theme, _| svg::Style {
		color: Some(t.palette().primary),
	});
	row![
		mark,
		input,
		flat(
			key("Esc"),
			Msg::Close,
			State {
				disabled: matches!(d.proposal, Proposal::Sending),
				..State::default()
			}
		)
	]
	.align_y(Center)
	.height(SEARCH_HEIGHT)
	.spacing(INSET)
	.padding([0., if compact { INSET } else { TEXT_INSET }])
	.into()
}

fn tile(d: &Desktop, index: usize, list: bool) -> Ui<'_> {
	let app = &d.apps[d.results[index]];
	let state = State {
		focused: d.selected == index,
		hover: (d.hovered == Some(index)).then_some(d.hover_fill),
		..State::default()
	};
	let face = if state.focused { BOLD } else { REGULAR };
	let label = Type::Label
		.label(app.label(), state.hover.is_some())
		.font(face)
		.color(TEXT);
	let content: Ui = if list {
		row![
			icon(app, 40.),
			Type::Panel
				.label(&app.name, state.hover.is_some())
				.color(TEXT)
				.font(face)
				.width(Fill)
				.wrapping(iced::widget::text::Wrapping::WordOrGlyph),
			Type::Hint.text("Otvoriť").color(SECONDARY)
		]
		.padding([0., INSET])
		.height(RESULT_PITCH - GAP)
		.spacing(INSET)
		.align_y(Center)
		.into()
	} else {
		let tile = column![
			icon(app, APP_ICON),
			label
				.width(Fill)
				.align_x(Center)
				.line_height(iced::widget::text::LineHeight::Absolute(18.into()))
				.wrapping(iced::widget::text::Wrapping::WordOrGlyph)
		]
		.spacing(1)
		.align_x(Center);
		container(tile)
			.width(TILE_SIZE.0)
			.height(TILE_SIZE.1)
			.padding(Padding::default().top(5.))
			.into()
	};
	let target = mouse_area(flat(content, Msg::Select(index), state))
		.on_enter(Msg::Hover(index))
		.on_exit(Msg::Leave(index));
	if app.label() != app.name {
		tooltip(target, Type::Panel.text(&app.name), tooltip::Position::Top)
			.padding(GAP)
			.style(|_| container::background(KEY).border(iced::border::rounded(KEY_RADIUS)))
			.into()
	} else {
		target.into()
	}
}

fn tiles(d: &Desktop, grid: Grid, range: std::ops::Range<usize>) -> Ui<'_> {
	let mut rows = column![]
		.spacing(TILE_PITCH.1 - TILE_SIZE.1)
		.align_x(Center)
		.width(Fill);
	for start in range.clone().step_by(grid.columns) {
		let mut line = row![]
			.spacing(TILE_PITCH.0 - TILE_SIZE.0)
			.width(TILE_PITCH.0 * grid.columns as f32 - 10.);
		for index in start..(start + grid.columns).min(range.end) {
			line = line.push(tile(d, index, false));
		}
		rows = rows.push(line);
	}
	rows.into()
}

fn section(label: &'static str) -> Ui<'static> {
	container(Type::Section.text(label).color(SECONDARY))
		.padding(Padding::default().left(TEXT_INSET).top(GROUP))
		.height(FIRST_ROW)
		.into()
}

fn browse(d: &Desktop, grid: Grid, compact: bool) -> Ui<'_> {
	let catalog = if d.catalog {
		"Späť"
	} else {
		"Všetky aplikácie"
	};
	let switch = flat(
		container(Type::Section.text(catalog))
			.padding([0., INSET])
			.center_y(38.)
			.style(|_| container::background(SELECTION).border(iced::border::rounded(10))),
		Msg::Catalog,
		State::default(),
	);
	let mut header = row![]
		.align_y(Center)
		.padding([0., if compact { INSET } else { TEXT_INSET }]);
	if grid.width >= 380. || d.catalog {
		header = header.push(
			Type::Section
				.text(if d.catalog {
					"Všetky aplikácie"
				} else {
					"Často používané"
				})
				.color(SECONDARY),
		);
	}
	header = header.push(space().width(Fill)).push(switch);
	let pins = column![
		section("Pripnuté"),
		tiles(d, grid, 0..grid.pins),
		space().height(INSET),
		container(divider()).padding([0., TEXT_INSET]),
		space().height(INSET),
		header,
		space().height(SECTION - 2. * INSET - HAIRLINE - 38.)
	];
	let rest = column![
		tiles(d, grid, grid.pins..d.results.len()),
		space().height(INSET)
	];
	if grid.fixed {
		column![pins, scroll(rest.into())].into()
	} else {
		scroll(pins.push(rest).into())
	}
}

fn scroll(body: Ui<'_>) -> Ui<'_> {
	scrollable(body)
		.id("apps")
		.width(Fill)
		.height(Fill)
		.on_scroll(|viewport| Msg::Scrolled(viewport.absolute_offset().y))
		.into()
}

fn local(d: &Desktop, grid: Grid, compact: bool) -> Ui<'_> {
	if d.results.is_empty() {
		return container(
			Type::Hint
				.text(if d.apps.is_empty() {
					"Nenašli sa žiadne aplikácie."
				} else {
					"Žiadne výsledky. Skús iný názov."
				})
				.color(SECONDARY),
		)
		.center(Fill)
		.into();
	}
	if d.query.trim().is_empty() {
		return browse(d, grid, compact);
	}
	let mut list = column![].spacing(GAP).padding([0., GROUP]);
	for index in 0..d.results.len() {
		list = list.push(tile(d, index, true));
	}
	scroll(
		column![
			section("Aplikácie · Miestne výsledky"),
			list,
			space().height(INSET)
		]
		.into(),
	)
}

fn shortcuts(d: &Desktop, compact: bool) -> Ui<'_> {
	let mut line = row![]
		.height(SHORTCUT_HEIGHT)
		.align_y(Center)
		.spacing(GAP)
		.padding([0., if compact { INSET } else { TEXT_INSET }]);
	if let Some(error) = &d.error {
		return line
			.push(Type::Section.text(format!("!  {error}")).color(ERROR))
			.into();
	}
	if let Some(&app) = d.results.get(d.selected) {
		line = line.push(hint("Enter", "Otvoriť"));
		if d.query.is_empty() && d.apps[app].label() != d.apps[app].name {
			return line
				.push(
					scrollable(Type::Label.text(&d.apps[app].name))
						.width(Fill)
						.height(44),
				)
				.into();
		} else if !compact && d.query.is_empty() {
			line = line.push(space().width(INSET)).push(hint(
				"Tab",
				if d.catalog {
					"Späť"
				} else {
					"Všetky aplikácie"
				},
			));
		}
	}
	line = line.push(space().width(Fill));
	if let Some(planner) = d.planner {
		let caption = match planner {
			Planner::Fixture => "Skúšobný návrh",
			Planner::Codex if compact => "Codex",
			Planner::Codex => "Opýtať sa Amélie",
		};
		line = line.push(
			flat(
				hint("Ctrl + Enter", caption),
				Msg::Ask,
				State {
					disabled: d.waiting,
					..State::default()
				},
			)
			.padding(6),
		);
	} else if !compact || d.results.is_empty() {
		line = line.push(Type::Hint.text("AI je vypnutá").color(SECONDARY));
	}
	line.into()
}

fn proposal(d: &Desktop) -> (Ui<'_>, Ui<'static>) {
	let (title, details, confirm) = match &d.proposal {
		Proposal::Share => (
			"Odoslať tento text do OpenAI?".to_string(),
			d.query.as_str(),
			Some("Odoslať raz"),
		),
		Proposal::Choose(rows, i) => (
			format!("Vyber okno ({} z {})", i + 1, rows.len()),
			rows[*i].as_str(),
			Some("Vybrať"),
		),
		Proposal::Review(label, _) => ("Aktivovať okno?".into(), label.as_str(), Some("Aktivovať")),
		Proposal::Loading => ("Hľadám okná…".into(), "", None),
		Proposal::Planning { .. } => ("Pripravujem návrh…".into(), "", None),
		Proposal::Sending => ("Aktivujem okno…".into(), "", None),
		Proposal::Idle => unreachable!(),
	};
	let origin = match d.planner {
		Some(Planner::Codex) => "Externá AI · OpenAI · Codex cez ChatGPT",
		_ => "Skúšobný návrh · Len na tomto zariadení",
	};
	let mut body = column![
		Type::Section.text(origin).color(d.palette.accent),
		Type::Title.text(title)
	]
	.spacing(INSET)
	.padding([INSET, TEXT_INSET])
	.width(Fill);
	if !details.is_empty() {
		body = body.push(
			container(
				Type::Answer
					.text(details)
					.wrapping(iced::widget::text::Wrapping::WordOrGlyph),
			)
			.width(Fill)
			.padding(INSET)
			.style(|_| container::background(CARD).border(iced::border::rounded(CARD_RADIUS))),
		);
	}
	if matches!(d.proposal, Proposal::Share) {
		body = body.push(
			Type::Hint
				.text(
					"Amélie pridá len pokyn na rozpoznanie akcie. Názvy ani obsah okien neodošle.",
				)
				.color(SECONDARY),
		);
	}
	if matches!(d.proposal, Proposal::Choose(..)) {
		let step = |label, n| {
			flat(Type::Action.text(label), Msg::Step(n), State::default()).padding([8, 16])
		};
		body = body.push(row![step("↑", -1), step("↓", 1)].spacing(GAP));
	}
	let mut actions = row![]
		.align_y(Center)
		.height(SHORTCUT_HEIGHT)
		.padding([0., INSET]);
	if !matches!(d.proposal, Proposal::Sending) {
		actions =
			actions.push(flat(hint("Esc", "Zrušiť"), Msg::Close, State::default()).padding(GAP));
	}
	if let Some(label) = confirm {
		let action = Control::new(
			State {
				hover: d.confirm_hover.then_some(1.),
				..State::default()
			},
			Msg::Editing,
			Msg::ConfirmHover(true),
			Msg::ConfirmHover(false),
		)
		.button(label, Msg::Run, true);
		actions = actions
			.push(space().width(Fill))
			.push(container(action).width(180));
	}
	(scrollable(body).height(Fill).into(), actions.into())
}

pub fn view(d: &Desktop, size: Size) -> Ui<'_> {
	let grid = Grid::new(d, size);
	let compact = grid.width < 680.;
	let (body, footer) = if matches!(d.proposal, Proposal::Idle) {
		(local(d, grid, compact), shortcuts(d, compact))
	} else {
		proposal(d)
	};
	let card = container(column![
		query(d, compact),
		divider(),
		body,
		divider(),
		footer
	])
	.width(grid.width)
	.height(grid.height)
	.style(theme::focus);
	container(opaque(card))
		.center_x(Fill)
		.padding(Padding::default().top(grid.top))
		.into()
}
