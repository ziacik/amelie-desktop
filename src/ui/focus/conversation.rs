use super::*;
use iced::widget::{column, text::Wrapping};

pub(super) fn view(d: &Desktop, compact: bool) -> (Ui<'_>, Ui<'static>) {
	let mut body = column![
		row![
			Type::Section.text("Amélie").color(d.palette.accent),
			space().width(Fill),
			Type::Hint
				.text("OpenAI · Codex cez ChatGPT")
				.color(SECONDARY)
		]
		.align_y(Center),
	]
	.spacing(INSET)
	.padding([INSET, TEXT_INSET])
	.width(Fill);
	if let Some(error) = &d.error {
		body = body.push(Type::Section.text(error).color(ERROR));
	}
	let chat = d.conversation.as_ref().unwrap();
	if chat.turns.is_empty() {
		body = body.push(Type::Answer.text("Čo by si chcel vedieť?")).push(
			Type::Hint
				.text(
					"Pred odoslaním uvidíš celý text. Po zatvorení rozhovoru Amélie históriu zahodí.",
				)
				.color(SECONDARY),
		);
	}
	for (index, (question, answer)) in chat.turns.iter().rev().enumerate() {
		if index == 1 {
			body = body
				.push(divider())
				.push(Type::Section.text("Predchádzajúce otázky").color(SECONDARY));
		}
		body = body.push(
			Type::Section
				.text(question)
				.wrapping(Wrapping::WordOrGlyph)
				.color(SECONDARY),
		);
		// Keep model output inert. Emphasize a short lead and group multiline
		// paragraphs without interpreting links, markup or action syntax.
		for (part, paragraph) in answer.splitn(32, "\n\n").enumerate() {
			let text = Type::Answer.text(paragraph).wrapping(Wrapping::WordOrGlyph);
			if index == 0 && part == 0 && paragraph.chars().count() <= 120 {
				body = body.push(
					text.font(BOLD)
						.size(24)
						.line_height(iced::widget::text::LineHeight::Absolute(32.into())),
				);
			} else if paragraph.contains('\n') {
				body = body.push(container(text).width(Fill).padding(INSET).style(|_| {
					container::background(CARD).border(iced::border::rounded(CARD_RADIUS))
				}));
			} else {
				body = body.push(text);
			}
		}
	}
	let actions = row![
		flat(
			hint("Esc", if compact { "Späť" } else { "Ukončiť" }),
			Msg::Close,
			State::default()
		)
		.padding(GAP),
		flat(
			if compact {
				key("Ctrl + N")
			} else {
				hint("Ctrl + N", "Nový rozhovor")
			},
			Msg::NewConversation,
			State::default()
		)
		.padding(GAP),
		space().width(Fill),
		flat(
			if compact {
				key("Ctrl + Enter")
			} else {
				hint("Ctrl + Enter", "Ďalšia otázka")
			},
			Msg::Ask,
			State {
				disabled: d.query.trim().is_empty(),
				..State::default()
			}
		)
		.padding(GAP),
	]
	.height(SHORTCUT_HEIGHT)
	.align_y(Center)
	.padding([0., INSET]);
	(
		scrollable(body).id("reply").height(Fill).into(),
		actions.into(),
	)
}
