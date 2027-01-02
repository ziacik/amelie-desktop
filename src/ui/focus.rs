use super::{Ui, icon};
mod conversation;
mod progress;
mod windows;
use crate::{
	Desktop, Msg, Planner, Proposal,
	grid::{FIRST_ROW, Grid, RESULT_PITCH, SECTION},
};
use amelie_desktop::{
	controls::{Control, State, flat, hint, key},
	theme::{self, Type, *},
};
use iced::{
	Alignment::Center,
	Fill, Length, Padding, Rectangle, Renderer, Size, Theme,
	advanced::{Layout, Widget, layout, mouse, renderer, widget::Tree},
	keyboard::{self, Key, key::Named},
	widget::{column, container, mouse_area, opaque, row, scrollable, space, stack, svg, tooltip},
};

fn shortcut(event: &keyboard::Event, empty: bool, attached: bool, browsing: bool) -> Option<Msg> {
	let keyboard::Event::KeyPressed {
		key,
		modifiers,
		repeat,
		..
	} = event
	else {
		return None;
	};
	if let Key::Character(c) = key
		&& *modifiers == keyboard::Modifiers::CTRL
		&& !repeat
	{
		if c.eq_ignore_ascii_case("n") {
			return Some(Msg::NewWindow);
		}
		if c.eq_ignore_ascii_case("p") && browsing && !attached {
			return Some(Msg::PinSelected);
		}
	}
	let Key::Named(key) = key else { return None };
	Some(match key {
		Named::Tab if !repeat && !attached && browsing => Msg::Catalog,
		Named::Backspace if !repeat && attached && empty && browsing => Msg::Detach,
		Named::Escape => Msg::Close,
		Named::ArrowLeft if empty => Msg::Horizontal(-1),
		Named::ArrowRight if empty => Msg::Horizontal(1),
		Named::ArrowUp => Msg::Step(-1),
		Named::ArrowDown => Msg::Step(1),
		Named::Enter if *repeat => return None,
		Named::Enter if modifiers.control() => Msg::Ask,
		Named::Enter => Msg::Run,
		Named::PageDown => Msg::Page(1),
		Named::PageUp => Msg::Page(-1),
		Named::F1 => Msg::Shortcut(0),
		Named::F2 => Msg::Shortcut(1),
		Named::F3 => Msg::Shortcut(2),
		Named::F4 => Msg::Shortcut(3),
		Named::F5 => Msg::Shortcut(4),
		Named::F6 => Msg::Shortcut(5),
		Named::F7 => Msg::Shortcut(6),
		_ => return None,
	})
}

fn divider() -> Ui<'static> {
	container(space())
		.height(HAIRLINE)
		.width(Fill)
		.style(|_| container::background(DIVIDER))
		.into()
}

fn query(d: &Desktop, compact: bool) -> Ui<'static> {
	let state = State {
		focused: true,
		..State::default()
	};
	let empty = d.query.is_empty();
	let attached = d.local.attached.is_some();
	let browsing = matches!(d.proposal, Proposal::Idle);
	let document = matches!(d.proposal, Proposal::Document(_)).then_some(d.generation);
	let input = Control::new(state, Msg::Editing, Msg::Editing, Msg::Editing).query(
		"query",
		if d.conversation.is_some() {
			"Ďalšia otázka…"
		} else if attached {
			"Zadaj pokyn…"
		} else if compact {
			"Hľadaj…"
		} else {
			"Hľadaj alebo sa opýtaj Amélie…"
		},
		&d.query,
		Msg::Search,
		attached,
		move |event| match (shortcut(event, empty, attached, browsing), document) {
			(Some(Msg::Run), Some(id)) => Some(Msg::DecideDocument(id, None)),
			(action, _) => action,
		},
	);
	let mark = svg(svg::Handle::from_memory(
		include_bytes!("../../assets/spark.svg").as_slice(),
	))
	.width(26)
	.height(26)
	.style(|t: &iced::Theme, _| svg::Style {
		color: Some(t.palette().primary),
	});
	let leading: Ui = if let Some(attached) = &d.local.attached {
		windows::chip(attached, compact)
	} else {
		mark.into()
	};
	row![
		leading,
		input,
		flat(
			key("Esc"),
			Msg::Close,
			State {
				disabled: matches!(d.proposal, Proposal::Sending(_)),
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

fn pin_label(pinned: bool) -> &'static str {
	if pinned { "Odopnúť" } else { "Pripnúť" }
}

fn pin_button(id: usize, pinned: bool) -> Ui<'static> {
	let path = if pinned {
		"M3 3l18 18 M8 8l-1 4-3 3h11 M10 4h7l-2 2 1 4 M10 15l-1 6"
	} else {
		"M7 3h10l-2 3 1 6 3 3H5l3-3 1-6z M12 15v6"
	};
	let button = flat(
		super::glyph(path, 16),
		Msg::Pin(id, pinned),
		State::default(),
	)
	.padding(5);
	tooltip(
		button,
		Type::Panel.text(pin_label(pinned)),
		tooltip::Position::Top,
	)
	.padding(GAP)
	.style(|_| container::background(KEY).border(iced::border::rounded(KEY_RADIUS)))
	.into()
}

fn tile<'a>(d: &'a Desktop, index: usize, list: bool, surface: &Theme) -> Ui<'a> {
	let id = d.results[index];
	let index = index + d.local.count();
	let app = &d.apps[id];
	let state = State {
		focused: d.selected == index && !d.local.stale,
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
			icon(app, 40., surface),
			Type::Panel
				.label(&app.name, state.hover.is_some())
				.color(TEXT)
				.font(face)
				.width(Fill)
				.wrapping(iced::widget::text::Wrapping::WordOrGlyph),
			Type::Hint
				.text(if d.local.groups.is_empty() {
					"Otvoriť"
				} else {
					"Otvoriť aplikáciu"
				})
				.color(SECONDARY)
		]
		.padding([0., INSET])
		.height(RESULT_PITCH - GAP)
		.spacing(INSET)
		.align_y(Center)
		.into()
	} else {
		// Center the rich label as a whole. Its underline is relative to
		// the paragraph origin, even when the glyphs have been centered.
		let tile = column![
			icon(app, APP_ICON, surface),
			label
				.align_x(Center)
				.line_height(iced::widget::text::LineHeight::Absolute(18.into()))
				.wrapping(iced::widget::text::Wrapping::WordOrGlyph)
		]
		.spacing(1)
		.width(Fill)
		.align_x(Center);
		container(tile)
			.width(TILE_SIZE.0)
			.height(TILE_SIZE.1)
			.padding(Padding::default().top(5.))
			.into()
	};
	let action = if list {
		Msg::Open(id)
	} else {
		Msg::Select(index)
	};
	let target = flat(content, action, state);
	let launch: Ui = if app.label() != app.name {
		tooltip(target, Type::Panel.text(&app.name), tooltip::Position::Top)
			.padding(GAP)
			.style(|_| container::background(KEY).border(iced::border::rounded(KEY_RADIUS)))
			.into()
	} else {
		target.into()
	};
	let pinned = d.home.pins.contains(&id);
	let entry: Ui = if list {
		let edit = flat(
			Type::Hint.text(pin_label(pinned)).color(SECONDARY),
			Msg::Pin(id, pinned),
			State::default(),
		)
		.padding([12., GAP]);
		row![launch, edit].align_y(Center).spacing(GAP).into()
	} else {
		// Keep the launch button in the same widget tree when entering a tile.
		let mut tile = stack![launch];
		if state.focused || state.hover.is_some() {
			tile = tile.push(
				container(pin_button(id, pinned))
					.align_right(Fill)
					.padding(2),
			);
		}
		tile.into()
	};
	let area = mouse_area(entry)
		.on_enter(Msg::Hover(index))
		.on_exit(Msg::Leave(index));
	// A pressed button must not follow a reordered tile into another app.
	iced::widget::keyed_column([((id, pinned), area.into())]).into()
}

fn tiles(d: &Desktop, grid: Grid, range: std::ops::Range<usize>) -> Ui<'_> {
	let surface = d.theme();
	let mut rows = column![]
		.spacing(TILE_PITCH.1 - TILE_SIZE.1)
		.align_x(Center)
		.width(Fill);
	for start in range.clone().step_by(grid.columns) {
		let mut line = row![]
			.spacing(TILE_PITCH.0 - TILE_SIZE.0)
			.width(TILE_PITCH.0 * grid.columns as f32 - 10.);
		for index in start..(start + grid.columns).min(range.end) {
			line = line.push(tile(d, index, false, &surface));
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
		section(if grid.pins == 0 {
			"Pripnuté · Zatiaľ žiadne"
		} else {
			"Pripnuté"
		}),
		tiles(d, grid, 0..grid.pins),
		space().height(grid.pin_spacing()),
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
	if d.local.stale && d.local.attached.is_some() {
		return container(
			column![
				Type::Section
					.text("Vybrané okno už nie je dostupné.")
					.color(ERROR),
				flat(
					hint("Esc", "Odstrániť výber"),
					Msg::Detach,
					State::default()
				)
				.padding(GAP),
			]
			.spacing(INSET)
			.align_x(Center),
		)
		.center(Fill)
		.into();
	}
	if d.result_count() == 0 {
		return container(
			Type::Hint
				.text(if d.apps.is_empty() && d.query.trim().is_empty() {
					"Nenašli sa žiadne aplikácie."
				} else {
					"Žiadne výsledky. Skús iný názov."
				})
				.color(SECONDARY),
		)
		.center(Fill)
		.into();
	}
	if d.query.trim().is_empty() && d.local.attached.is_none() {
		return browse(d, grid, compact);
	}
	let mut body = column![].width(Fill);
	for group in &d.local.groups {
		body = body.push(windows::group(d, grid, group));
	}
	if d.results.is_empty() {
		return scroll(body.into());
	}
	let surface = d.theme();
	let mut list = column![].spacing(GAP).padding([0., GROUP]);
	for index in 0..d.results.len() {
		list = list.push(tile(d, index, true, &surface));
	}
	scroll(
		body.push(section("Aplikácie · Miestne výsledky"))
			.push(list)
			.push(space().height(INSET))
			.into(),
	)
}

fn shortcuts(d: &Desktop, compact: bool) -> Ui<'_> {
	let mut line = row![]
		.height(SHORTCUT_HEIGHT)
		.align_y(Center)
		.spacing(GAP)
		.padding([0., if compact { INSET } else { TEXT_INSET }]);
	if d.local.stale {
		let message = if d.local.attached.is_some() {
			"Výber sa nezmení automaticky."
		} else {
			"Okno už nie je dostupné. Vyber iné šípkami alebo kliknutím."
		};
		return line.push(Type::Hint.text(message).color(ERROR)).into();
	}
	if let Some(error) = &d.error {
		return line
			.push(Type::Section.text(format!("!  {error}")).color(ERROR))
			.into();
	}
	let switching = d.group_at(d.selected).is_some();
	let app = d.selected_app().filter(|_| !switching);
	let new_window = d.local.attached.is_none()
		&& d.selected_app()
			.is_some_and(|id| d.apps[id].supports_new_window());
	let short = compact && app.is_some() && new_window;
	if d.result_count() > 0 {
		line = line.push(
			if compact && (app.is_some() || new_window && d.planner.is_some()) {
				key("Enter")
			} else {
				hint("Enter", if switching { "Prepnúť" } else { "Otvoriť" })
			},
		);
		if let Some(id) = app {
			let pinned = d.home.pins.contains(&id);
			line = line.push(
				flat(
					hint("Ctrl + P", pin_label(pinned)),
					Msg::Pin(id, pinned),
					State::default(),
				)
				.padding(6),
			);
		}
		if let Some(app) = app
			&& d.query.is_empty()
			&& d.apps[app].label() != d.apps[app].name
		{
			return line
				.push(
					scrollable(Type::Label.text(&d.apps[app].name))
						.width(Fill)
						.height(44),
				)
				.into();
		} else if !compact && d.query.is_empty() && !switching && !new_window {
			line = line
				.push(space().width(INSET))
				.push(hint("Tab", if d.catalog { "Späť" } else { "Katalóg" }));
		} else if new_window {
			line = line.push(
				flat(
					if short {
						key("Ctrl + N")
					} else {
						hint("Ctrl + N", "Nové okno")
					},
					Msg::NewWindow,
					State::default(),
				)
				.padding(6),
			);
		}
	}
	line = line.push(space().width(Fill));
	if let Some(planner) = d.planner {
		let caption = match planner {
			_ if d.trial.is_some() => "Skúsiť dokument",
			Planner::Fixture if compact => "Ukážka",
			Planner::Fixture => "Skúšobný návrh",
			Planner::Codex if compact => "Codex",
			Planner::Codex => "Opýtať sa Amélie",
		};
		line = line.push(
			flat(
				if short {
					key("Ctrl + Enter")
				} else {
					hint("Ctrl + Enter", caption)
				},
				Msg::Ask,
				State {
					disabled: d.waiting,
					..State::default()
				},
			)
			.padding(6),
		);
	} else if !compact || d.result_count() == 0 {
		line = line.push(Type::Hint.text("AI je vypnutá").color(SECONDARY));
	}
	line.into()
}

fn proposal(d: &Desktop) -> (Ui<'_>, Ui<'static>) {
	let shared = matches!(d.proposal, Proposal::Share).then(|| d.outbound());
	let (title, details, confirm) = match &d.proposal {
		Proposal::Share => (
			if d.conversation.is_some() {
				"Odoslať otázku aj uvedenú históriu?"
			} else {
				"Odoslať tento text do OpenAI?"
			}
			.into(),
			shared.as_deref().unwrap_or_default(),
			Some("Odoslať raz"),
		),
		Proposal::Choose(rows, i) => (
			format!("Vyber cieľ ({} z {})", i + 1, rows.len()),
			rows[*i].label.as_str(),
			Some("Vybrať"),
		),
		Proposal::Review(choice)
			if let crate::proposal::Target::Steps(_, steps) = &choice.target =>
		{
			(
				format!("Potvrdiť plán?  ·  Počet krokov {}", steps.len()),
				choice.label.as_str(),
				Some("Potvrdiť plán"),
			)
		}
		Proposal::Review(choice) => (
			"Potvrdiť akciu?".into(),
			choice.label.as_str(),
			Some("Potvrdiť"),
		),
		Proposal::Loading => ("Hľadám okná…".into(), "", None),
		Proposal::Planning { .. } => ("Čakám na odpoveď…".into(), "", None),
		Proposal::Sending(_) => ("Vykonávam akciu…".into(), "", None),
		Proposal::Idle | Proposal::Conversation | Proposal::Document(_) | Proposal::Progress(_) => {
			unreachable!()
		}
	};
	let origin = match d.planner {
		_ if matches!(d.proposal, Proposal::Sending(_)) => "Len na tomto zariadení",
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
					.text(details.to_owned())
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
				.text("Amélie pridá pokyn pre Codex. Názvy ani obsah okien neodošle.")
				.color(SECONDARY),
		);
	}
	let mut actions = row![]
		.align_y(Center)
		.height(SHORTCUT_HEIGHT)
		.padding([0., INSET]);
	if !matches!(d.proposal, Proposal::Sending(_)) {
		actions =
			actions.push(flat(hint("Esc", "Zrušiť"), Msg::Close, State::default()).padding(GAP));
	}
	if matches!(d.proposal, Proposal::Choose(..)) {
		let step = |label, n| {
			flat(Type::Action.text(label), Msg::Step(n), State::default()).padding([8, 16])
		};
		actions = actions.push(row![step("↑", -1), step("↓", 1)].spacing(GAP));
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
	(
		scrollable(body).id("reply").height(Fill).into(),
		actions.into(),
	)
}

struct Surface {
	snapshot: bool,
}

impl Widget<Msg, Theme, Renderer> for Surface {
	fn size(&self) -> Size<Length> {
		Size::new(Fill, Fill)
	}

	fn layout(&mut self, _: &mut Tree, _: &Renderer, limits: &layout::Limits) -> layout::Node {
		layout::atomic(limits, Fill, Fill)
	}

	fn draw(
		&self,
		_: &Tree,
		renderer: &mut Renderer,
		theme: &Theme,
		_: &renderer::Style,
		layout: Layout<'_>,
		_: mouse::Cursor,
		_: &Rectangle,
	) {
		let mut style = theme::focus(theme);
		// On partial redraws tiny-skia 0.14 paints shadows outside the damaged
		// region. Check the actual renderer, including fallback after wgpu fails.
		if !self.snapshot && matches!(renderer, Renderer::Secondary(_)) {
			style.shadow = iced::Shadow::default();
		}
		container::draw_background(renderer, &style, layout.bounds());
	}
}

pub fn view(d: &Desktop, size: Size, snapshot: bool) -> Ui<'_> {
	let grid = Grid::new(d, size);
	let compact = grid.width < 680.;
	let (body, footer) = if matches!(d.proposal, Proposal::Idle) {
		(local(d, grid, compact), shortcuts(d, compact))
	} else if matches!(d.proposal, Proposal::Conversation) {
		conversation::view(d, compact)
	} else if let Proposal::Document(r) = &d.proposal {
		crate::recent::view::document(d, r, compact)
	} else if let Proposal::Progress(p) = &d.proposal {
		progress::view(d, p)
	} else {
		proposal(d)
	};
	let card = stack![
		Ui::new(Surface { snapshot }),
		column![query(d, compact), divider(), body, divider(), footer]
	]
	.width(grid.width)
	.height(grid.height);
	container(opaque(card))
		.center_x(Fill)
		.padding(Padding::default().top(grid.top))
		.into()
}
