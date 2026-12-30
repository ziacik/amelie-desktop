//! Fixed, noninteractive feedback for the installed desktop. Only an audio
//! value crosses the private panel pipe. No arbitrary text or drawing commands.
use crate::theme::{self, *};
use iced::{
	Alignment::Center,
	Element, Fill, border,
	widget::{container, progress_bar, row},
};

pub const SIZE: (i32, i32) = (320, 56);
pub const SPEAKER: &str = "M3 9h4l5-4v14l-5-4H3z M16 9q3 3 0 6 M19 6q6 6 0 12";
pub const MUTED: &str = "M3 9h4l5-4v14l-5-4H3z M16 9l6 6m0-6-6 6";
pub const MIC: &str =
	"M8 6a4 4 0 0 1 8 0v5a4 4 0 0 1-8 0z M5 10v1a7 7 0 0 0 14 0v-1 M12 18v4 M9 22h6";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Cue {
	Volume(u8),
	Input(u8),
	Muted,
	Microphone(bool),
}

impl Cue {
	pub fn from_notice(label: &str, percent: Option<u16>) -> Option<Self> {
		match label {
			"Hlasitosť" => percent.filter(|p| *p <= 100).map(|p| Self::Volume(p as u8)),
			"Mikrofón" => percent.filter(|p| *p <= 100).map(|p| Self::Input(p as u8)),
			"Stíšené" => Some(Self::Muted),
			"Mikrofón vypnutý" => Some(Self::Microphone(false)),
			"Mikrofón zapnutý" => Some(Self::Microphone(true)),
			_ => None,
		}
	}

	// Each request must fit in one byte, even when a lock interrupts input.
	// Reserve the whole ASCII uppercase range for panel commands.
	pub fn byte(self) -> u8 {
		match self {
			Self::Input(n) if n < b'A' => n,
			Self::Input(n) => n.min(100) + 26,
			Self::Volume(n) => 128 + n.min(100),
			Self::Muted => 229,
			Self::Microphone(false) => 230,
			Self::Microphone(true) => 231,
		}
	}
	pub fn decode(byte: u8) -> Option<Self> {
		match byte {
			0..=64 => Some(Self::Input(byte)),
			91..=126 => Some(Self::Input(byte - 26)),
			128..=228 => Some(Self::Volume(byte - 128)),
			229 => Some(Self::Muted),
			230 | 231 => Some(Self::Microphone(byte == 231)),
			_ => None,
		}
	}
	pub fn view(self) -> Element<'static, ()> {
		let line = match self {
			Self::Volume(n) | Self::Input(n) => row![
				glyph(
					if matches!(self, Self::Input(_)) {
						MIC
					} else {
						SPEAKER
					},
					22
				),
				progress_bar(0.0..=100., f32::from(n))
					.girth(7)
					.length(176)
					.style(|_| progress_bar::Style {
						background: DIVIDER.into(),
						bar: ACCENT.into(),
						border: border::rounded(4)
					}),
				Type::Section
					.text(format!("{n} %"))
					.width(56)
					.align_x(iced::alignment::Horizontal::Right)
			],
			Self::Muted => row![glyph(MUTED, 24), Type::Section.text("Stíšené")],
			Self::Microphone(on) => row![
				glyph(MIC, 22),
				Type::Section.text(if on {
					"Mikrofón zapnutý"
				} else {
					"Mikrofón vypnutý"
				})
			],
		}
		.align_y(Center)
		.spacing(12);
		container(line)
			.center(Fill)
			.style(|_| {
				container::background(theme::SURFACE)
					.border(border::rounded(16).color(DIVIDER).width(HAIRLINE))
			})
			.into()
	}
}

#[test]
fn feedback_does_not_overlap_panel_commands() {
	for byte in 0..=255 {
		if let Some(cue) = Cue::decode(byte) {
			assert!(!byte.is_ascii_uppercase());
			assert_eq!(cue.byte(), byte);
		}
	}
	for n in 0..=100 {
		for cue in [Cue::Input(n), Cue::Volume(n)] {
			assert_eq!(Cue::decode(cue.byte()), Some(cue));
		}
	}
	assert_eq!(
		Cue::from_notice("Hlasitosť", Some(65)),
		Some(Cue::Volume(65))
	);
	assert_eq!(Cue::from_notice("Hlasitosť", Some(101)), None);
	assert_eq!(Cue::from_notice("Jas", Some(65)), None);
}
