use super::{Phase, Review, Source};
use crate::{Desktop, Msg, catalog::sample::READER};
use amelie_desktop::{
	controls::{Control, State, flat, hint},
	theme::*,
};
use chrono::{DateTime, Local};
use iced::{
	Alignment::Center,
	Element, Fill,
	widget::{column, container, row, scrollable, space},
};

type Ui = Element<'static, Msg>;

pub fn document(d: &Desktop, r: &Review, compact: bool) -> (Ui, Ui) {
	let codex = matches!(d.trial, Some(Source::CodexLab));
	let caller = if codex {
		"Codex · miestna skúška"
	} else {
		"Miestna ukážka  ·  bez internetu"
	};
	let (title, details, confirm) = match &r.phase {
		Phase::Share if codex => (
			"Odoslať otázku skúšobnému modelu?",
			format!(
				"„{}“\n\nMiestny model dostane otázku a opis prázdneho skúšobného prostredia. Bez účtu, internetu a prístupu k tvojim súborom.",
				d.query
			),
			Some("Odoslať raz"),
		),
		Phase::Share => (
			"Použiť skúšobný návrh?",
			format!(
				"„{}“\n\nUkážka používa pevnú odpoveď na tomto zariadení. Nevyžaduje prístup k súborom.",
				d.query
			),
			Some("Pokračovať"),
		),
		Phase::Planning { .. } => ("Čakám na miestny návrh…", String::new(), None),
		Phase::Permission(samples) => (
			"Vyhľadať životopis?",
			format!(
				"Focus skontroluje iba názvy a dátumy ukážok za posledných 30 dní.\n{}\n\nVýsledky ostanú vo Focuse. Povolenie platí raz, najviac 60 sekúnd.",
				samples.path.display()
			),
			Some("Povoliť raz"),
		),
		Phase::CheckSearch(_) => ("Overujem prístup…", String::new(), None),
		Phase::Choose(..) => (
			"Vyber životopis",
			"Názvy a dátumy vidíš iba tu.".into(),
			Some("Vybrať"),
		),
		Phase::Review(samples, chosen, _) => (
			"Otvoriť tento súbor?",
			format!(
				"{}\n{}\n\nAplikácia {READER} získa obsah iba tohto súboru. Povolenie platí na jedno otvorenie.",
				chosen.name,
				samples.path.display()
			),
			Some("Otvoriť raz"),
		),
		Phase::CheckOpen(..) => ("Overujem súbor a čítač…", String::new(), None),
	};
	let mut body = column![
		Type::Section.text(caller).color(d.palette.accent),
		Type::Title.text(title),
		Type::Answer
			.text(details)
			.wrapping(iced::widget::text::Wrapping::WordOrGlyph)
	]
	.spacing(if compact { GAP } else { INSET })
	.width(Fill)
	.padding([INSET, if compact { INSET } else { TEXT_INSET }]);
	if let Phase::Choose(_, items, selected) = &r.phase {
		let mut rows = column![].spacing(UNIT);
		for (index, entry) in items.iter().enumerate() {
			let date: DateTime<Local> = entry.modified.into();
			let name = Type::Panel
				.text(entry.name.clone())
				.font(if *selected == index { BOLD } else { REGULAR });
			let line = row![
				name,
				space().width(Fill),
				Type::Label
					.text(date.format("%d. %m. %Y").to_string())
					.color(SECONDARY)
			]
			.align_y(Center)
			.spacing(GAP);
			rows = rows.push(
				flat(
					line,
					Msg::DecideDocument(d.generation, Some(index)),
					State {
						focused: *selected == index,
						..State::default()
					},
				)
				.width(Fill)
				.height(BUTTON_HEIGHT)
				.padding([8, 12]),
			);
		}
		body = body.push(rows);
	}
	let label = if matches!(r.phase, Phase::Permission(_)) {
		"Zamietnuť"
	} else {
		"Zrušiť"
	};
	let mut actions = row![flat(hint("Esc", label), Msg::Close, State::default()).padding(GAP)]
		.align_y(Center)
		.spacing(INSET)
		.height(SHORTCUT_HEIGHT)
		.padding([0., INSET]);
	if !compact && matches!(r.phase, Phase::Choose(..)) {
		actions = actions.push(hint("↑ ↓", "výber"));
	}
	if let Some(label) = confirm {
		let button = Control::new(
			State {
				hover: d.confirm_hover.then_some(1.),
				..State::default()
			},
			Msg::Editing,
			Msg::ConfirmHover(true),
			Msg::ConfirmHover(false),
		)
		.button(label, Msg::DecideDocument(d.generation, None), true);
		actions = actions
			.push(space().width(Fill))
			.push(container(button).width(174));
	}
	(
		scrollable(body).id("reply").height(Fill).into(),
		actions.into(),
	)
}
