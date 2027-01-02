use super::*;
use crate::{
	grid::{Cards, WINDOW_HEADER, WINDOW_LABEL},
	search::{Attachment, Group},
};
use iced::widget::{column, rich_text, span};

fn count(n: usize) -> String {
	let word = match n {
		1 => "okno",
		2..=4 => "okná",
		_ => "okien",
	};
	format!("{n} {word}")
}

pub(super) fn chip(selection: &Attachment, compact: bool) -> Ui<'static> {
	let name = if compact {
		count(selection.handles.len())
	} else {
		format!("{} · {}", selection.name, count(selection.handles.len()))
	};
	let label = two_lines(&name, 190., Type::Section);
	let content = row![
		Type::Section.text(label).width(iced::Length::Shrink),
		Type::Answer.text("×").color(SECONDARY)
	]
	.spacing(INSET)
	.align_y(Center)
	.padding([0., INSET]);
	flat(
		container(content)
			.max_width(246)
			.center_y(50)
			.style(|_| container::background(SELECTION).border(iced::border::rounded(12))),
		Msg::Detach,
		State::default(),
	)
	.into()
}

fn card<'a>(d: &'a Desktop, group: &'a Group, slot: usize, layout: Cards) -> Ui<'a> {
	let window = &group.items[slot];
	let index = group.start + slot;
	let state = State {
		focused: d.selected == index && !d.local.stale,
		hover: (d.hovered == Some(index)).then_some(d.hover_fill),
		..State::default()
	};
	let title = if window.title.trim().is_empty() {
		format!("Okno {}", window.handle.0)
	} else if group
		.items
		.iter()
		.any(|w| w.handle != window.handle && w.title == window.title)
	{
		format!("{} · {}", window.handle.0, window.title)
	} else {
		window.title.clone()
	};
	let short = two_lines(&title, (layout.width - 112.).max(40.), Type::Title);
	let clipped = short != title;
	let label: iced::widget::text::Rich<'_, (), Msg> =
		rich_text([span(short).underline(state.hover.is_some())])
			.size(19)
			.font(if state.focused { BOLD } else { REGULAR })
			.line_height(iced::widget::text::LineHeight::Absolute(26.into()))
			.wrapping(iced::widget::text::Wrapping::WordOrGlyph)
			.width(Fill);
	let mut caption = row![].align_y(Center).spacing(INSET).padding([0., INSET]);
	if let Some(app) = group.app {
		caption = caption.push(icon(&d.apps[app], 32., &d.theme()));
	}
	caption = caption.push(container(label).width(Fill).max_height(52).clip(true));
	if state.focused {
		caption = caption.push(Type::Answer.text("↵").color(d.palette.accent));
	}
	let label = container(caption).center_y(WINDOW_LABEL);
	let contents = if window.preview {
		container(label).align_bottom(Fill)
	} else {
		container(label).center_y(Fill)
	};
	let surface = flat(contents, Msg::Activate(window.handle), state)
		.width(Fill)
		.height(Fill);
	let tile = container(surface)
		.width(layout.width)
		.height(layout.height)
		.style(|_| container::background(CARD).border(iced::border::rounded(CARD_RADIUS)));
	let target = mouse_area(tile)
		.on_enter(Msg::Hover(index))
		.on_exit(Msg::Leave(index));
	if clipped {
		tooltip(target, Type::Panel.text(title), tooltip::Position::Top)
			.padding(GAP)
			.style(|_| container::background(KEY).border(iced::border::rounded(KEY_RADIUS)))
			.into()
	} else {
		target.into()
	}
}

pub(super) fn group<'a>(d: &'a Desktop, grid: Grid, group: &'a Group) -> Ui<'a> {
	let cards = grid.cards(group);
	let n = group.items.len();
	let compact = grid.width < 600.;
	let label = if compact {
		group.name.clone()
	} else {
		format!("{}   ·   {}", group.name, count(n))
	};
	let mut header = row![
		container(
			Type::Section
				.text(label)
				.color(SECONDARY)
				.wrapping(iced::widget::text::Wrapping::None)
		)
		.width(Fill)
		.clip(true)
	]
	.align_y(Center)
	.spacing(GAP)
	.padding([0., if compact { INSET } else { TEXT_INSET }]);
	if d.local.attached.is_none() {
		let caption = match n {
			1 => "Vybrať okno",
			2 => "Vybrať obe okná",
			_ => "Vybrať všetky okná",
		};
		let mut action = row![Type::Section.text(caption)]
			.align_y(Center)
			.spacing(INSET)
			.padding([0., INSET]);
		if d.group_at(d.selected)
			.is_some_and(|g| g.start == group.start)
			&& !d.local.stale
		{
			action = action.push(key("Tab"));
		}
		header = header.push(flat(
			container(action)
				.center_y(40)
				.style(|_| container::background(SELECTION).border(iced::border::rounded(11))),
			Msg::Attach(group.items.iter().map(|w| w.handle).collect()),
			State::default(),
		));
	} else {
		header = header.push(Type::Hint.text("Len na tomto zariadení").color(SECONDARY));
	}
	let mut block = column![container(header).center_y(WINDOW_HEADER).width(Fill)]
		.width(Fill)
		.align_x(Center);
	for start in (0..n).step_by(cards.columns) {
		let line = row((start..(start + cards.columns).min(n)).map(|i| card(d, group, i, cards)))
			.spacing(PREVIEW_GAP)
			.width(cards.row_width(n));
		block = block.push(line).push(space().height(INSET));
	}
	block.into()
}
