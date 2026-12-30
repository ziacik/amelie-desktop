//! Display-only polkit prompts. No credential text enters this view.
use crate::{
	controls::{Control, State},
	theme::{self, *},
};
use iced::{
	Alignment::Center,
	Element, Fill,
	widget::{column, container, row, space, text::Wrapping},
};

pub const SIZE: (i32, i32) = (480, 364);
pub const DOT: (i32, i32) = (8, 8);
pub const DOT_ORIGIN: (i32, i32) = (164, 230);
pub const MAX_DOTS: usize = 22;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Stage {
	Review,
	Secret,
	Busy,
	Retry,
	Cancelled,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Choice {
	Previous,
	Next,
	Cancel,
	Confirm,
}

pub struct Prompt<'a> {
	pub stage: Stage,
	pub action: &'a str,
	pub message: &'a str,
	pub identity: &'a str,
	pub multiple: bool,
	pub challenge: &'a str,
}

/// Never ask for a decision with an ambiguous, clipped action ID or account.
pub fn fits(p: &Prompt<'_>) -> bool {
	theme::load_fonts();
	let account_width = if p.multiple { 320. } else { 432. };
	two_lines(p.identity, account_width, Type::Section) == p.identity
		&& two_lines(p.action, 432., Type::Label) == p.action
}

pub fn hit(x: i32, y: i32, stage: Stage, multiple: bool) -> Option<Choice> {
	match (x, y) {
		(24..234, 292..340) => Some(Choice::Cancel),
		(246..456, 292..340) if !matches!(stage, Stage::Busy | Stage::Cancelled) => {
			Some(Choice::Confirm)
		}
		(24..72, 152..200) if multiple => Some(Choice::Previous),
		(408..456, 152..200) if multiple => Some(Choice::Next),
		_ => None,
	}
}

pub fn dot() -> Element<'static, ()> {
	container(space())
		.width(8)
		.height(8)
		.style(|_| container::background(TEXT).border(iced::border::rounded(4)))
		.into()
}

pub fn card<'a>(p: &Prompt<'a>, hover: Option<Choice>) -> Element<'a, ()> {
	let button = |choice, label, width, primary| {
		let state = State {
			hover: (hover == Some(choice)).then_some(1.0),
			..State::default()
		};
		container(Control::new(state, (), (), ()).button(label, (), primary)).width(width)
	};
	let mut account = row![].spacing(8).align_y(Center).height(48);
	if p.multiple {
		account = account.push(button(Choice::Previous, "‹", 48., false));
	}
	account = account.push(
		container(
			Type::Section
				.text(p.identity)
				.wrapping(Wrapping::WordOrGlyph)
				.align_x(Center),
		)
		.center(Fill)
		.clip(true)
		.style(|_| container::background(CARD).border(iced::border::rounded(BUTTON_RADIUS))),
	);
	if p.multiple {
		account = account.push(button(Choice::Next, "›", 48., false));
	}
	let (status, primary) = match p.stage {
		Stage::Review => ("Skontroluj akciu a účet.", Some("Pokračovať")),
		Stage::Retry => ("Overenie zlyhalo.", Some("Skúsiť znova")),
		Stage::Secret => {
			let label = match p
				.challenge
				.trim()
				.trim_end_matches(':')
				.to_lowercase()
				.as_str()
			{
				"" | "heslo" | "password" => "Heslo",
				_ => p.challenge,
			};
			(label, Some("Overiť"))
		}
		Stage::Busy => ("Prebieha overenie…", None),
		Stage::Cancelled => ("Žiadosť bola zrušená.", None),
	};
	let secret = p.stage == Stage::Secret;
	let status = container(
		Type::Panel
			.text(status)
			.wrapping(Wrapping::WordOrGlyph)
			.color(if p.stage == Stage::Retry {
				ERROR
			} else {
				SECONDARY
			}),
	)
	.width(if secret { 120. } else { 400. })
	.center_y(46)
	.clip(true);
	let field = container(status)
		.padding([0, 16])
		.width(Fill)
		.center_y(48)
		.style(move |_| {
			if secret {
				container::background(CARD).border(
					iced::border::rounded(BUTTON_RADIUS)
						.width(OUTLINE)
						.color(ACCENT),
				)
			} else {
				container::Style::default()
			}
		});
	let hint = match p.stage {
		Stage::Review | Stage::Retry if p.multiple => "← →  zmeniť účet     Ctrl+Enter  pokračovať",
		Stage::Review | Stage::Retry => "Esc  zrušiť      Ctrl+Enter  pokračovať",
		Stage::Secret => "Esc  zrušiť      Enter  overiť      Super+Space  jazyk",
		Stage::Busy => "Esc  zrušiť",
		Stage::Cancelled => "Esc  zavrieť",
	};
	let dismiss = if p.stage == Stage::Cancelled {
		"Zavrieť"
	} else {
		"Zrušiť"
	};
	let mut buttons = row![button(Choice::Cancel, dismiss, 210., false)].spacing(12);
	if let Some(label) = primary {
		buttons = buttons.push(button(Choice::Confirm, label, 210., true));
	}
	let description = match p.action {
		"org.manjaro.pamac.commit" => "Povoliť zmenu balíkov cez Pamac?",
		"com.shellyorg.shelly.pkexec.cli" => {
			"Povoliť spustenie nástroja Shelly s oprávneniami správcu?"
		}
		_ => p.message,
	};
	container(column![
		row![
			Type::Title.text("Overenie oprávnenia"),
			space().width(Fill),
			Type::Section.text("Amélie").color(ACCENT)
		]
		.height(32)
		.align_y(Center),
		container(
			Type::Label
				.text(p.action)
				.wrapping(Wrapping::WordOrGlyph)
				.color(ACCENT)
		)
		.height(44)
		.clip(true),
		container(
			Type::Panel
				.text(two_lines(description, 432., Type::Panel))
				.wrapping(Wrapping::WordOrGlyph)
		)
		.height(52)
		.clip(true),
		account,
		space().height(10),
		field,
		container(Type::Label.text(hint).color(SECONDARY)).center_y(34),
		buttons,
	])
	.padding(24)
	.width(SIZE.0 as f32)
	.height(SIZE.1 as f32)
	.style(|_| {
		container::background(SURFACE).border(
			iced::border::rounded(FOCUS_RADIUS)
				.color(theme::ACCENT)
				.width(OUTLINE),
		)
	})
	.into()
}

#[test]
fn clipping_a_confirmation_target_is_not_allowed() {
	let mut p = Prompt {
		stage: Stage::Review,
		action: "org.manjaro.pamac.commit",
		message: "",
		identity: "Správca (UID 1001)",
		multiple: true,
		challenge: "",
	};
	assert!(fits(&p));
	let long = "W".repeat(120);
	p.action = &long;
	assert!(!fits(&p));
	p.action = "org.test.action";
	p.identity = &long;
	assert!(!fits(&p));
}

#[test]
fn hit_regions_are_explicit() {
	assert_eq!(hit(42, 170, Stage::Review, true), Some(Choice::Previous));
	assert_eq!(hit(42, 170, Stage::Review, false), None);
	assert_eq!(hit(430, 170, Stage::Review, true), Some(Choice::Next));
	assert_eq!(hit(240, 318, Stage::Secret, false), None);
	assert_eq!(hit(248, 318, Stage::Secret, false), Some(Choice::Confirm));
	assert_eq!(hit(248, 318, Stage::Busy, false), None);
	assert_eq!(hit(104, 318, Stage::Cancelled, false), Some(Choice::Cancel));
}
