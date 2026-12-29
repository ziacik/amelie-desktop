use super::*;
use crate::proposal::progress::{Progress, State as Phase};
use iced::widget::{column, text::Wrapping};

pub(super) fn view<'a>(d: &Desktop, progress: &'a Progress) -> (Ui<'a>, Ui<'static>) {
	let title = match progress.state {
		Phase::Running => "Usporiadavam okná…",
		Phase::Stopping => "Zastavujem plán…",
		Phase::Cancelled => "Plán zastavený",
		Phase::Failed(_) => "Plán sa nepodarilo dokončiť",
		Phase::Unknown => "Výsledok kroku sa nepodarilo overiť",
		Phase::Finished => "Plán dokončený",
	};
	let mut body = column![
		Type::Section
			.text("Len na tomto zariadení")
			.color(d.palette.accent),
		Type::Title.text(title),
	]
	.spacing(GAP)
	.padding([INSET, TEXT_INSET])
	.width(Fill);
	if let Phase::Failed(reason) = progress.state {
		body = body.push(Type::Section.text(reason).color(ERROR));
	}
	for (i, label) in progress.steps.iter().enumerate() {
		let color = if i < progress.completed {
			d.palette.accent
		} else if i == progress.completed
			&& matches!(progress.state, Phase::Failed(_) | Phase::Unknown)
		{
			ERROR
		} else {
			SECONDARY
		};
		body = body.push(
			container(
				row![
					Type::Section
						.text(format!("{}. {}", i + 1, progress.status(i)))
						.width(132)
						.color(color),
					Type::Panel
						.text(label)
						.width(Fill)
						.wrapping(Wrapping::WordOrGlyph)
				]
				.align_y(Center)
				.spacing(GAP),
			)
			.padding([GAP, INSET])
			.width(Fill)
			.style(|_| container::background(CARD).border(iced::border::rounded(CARD_RADIUS))),
		);
	}
	let label = if progress.active() {
		"Zastaviť"
	} else {
		"Späť"
	};
	let mut summary = format!("Hotovo {} z {}", progress.completed, progress.steps.len());
	if !progress.active() && progress.completed < progress.steps.len() {
		let attempted = usize::from(matches!(progress.state, Phase::Failed(_) | Phase::Unknown));
		let skipped = progress.steps.len() - progress.completed - attempted;
		if skipped > 0 {
			summary.push_str(&format!("  ·  Vynechané {skipped}"));
		}
	}
	let actions = row![
		flat(hint("Esc", label), Msg::Close, State::default()).padding(GAP),
		space().width(Fill),
		Type::Section.text(summary).color(SECONDARY)
	]
	.align_y(Center)
	.height(SHORTCUT_HEIGHT)
	.padding([0., INSET]);
	(
		scrollable(body).id("reply").height(Fill).into(),
		actions.into(),
	)
}
