//! DESIGN.md in logical pixels and sRGB. Only the renderer applies output scale.
use iced::{
	Border, Color, Font, Shadow, Theme, Vector, color, font,
	widget::{Text, container, rich_text, span, text},
};
use std::time::Duration;

pub fn glyph<M: 'static>(path: &str, size: u32) -> iced::Element<'static, M> {
	use iced::widget::svg;
	let source = format!(
		r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path d="{path}" stroke="#f5ffff" stroke-width="1.8" fill="none" stroke-linecap="round" stroke-linejoin="round"/></svg>"##
	);
	svg(svg::Handle::from_memory(source.into_bytes()))
		.width(size)
		.height(size)
		.into()
}

pub const SURFACE: Color = color!(0x10232a);
pub const CARD: Color = color!(0x1b333c);
pub const SELECTION: Color = color!(0x25414a);
pub const KEY: Color = color!(0x2b454c);
pub const DIVIDER: Color = color!(0x354950);
pub const TEXT: Color = color!(0xf5ffff);
pub const SECONDARY: Color = color!(0xb2ccce);
pub const ACCENT: Color = color!(0x75efd0);
pub const ON_ACCENT: Color = SURFACE;
pub const ERROR: Color = color!(0xffaba3);
pub const SCRIM: Color = Color::from_rgba8(9, 15, 24, 0.45);
pub const BACKDROP_BLUR: f32 = 10.;

pub fn readable_accent(candidate: Color) -> Color {
	// Accent text can occur on any fill, including pressed keys. The outline
	// touches the surface and selection, so these checks also cover its 3:1 floor.
	if candidate.a == 1.
		&& [SURFACE, CARD, SELECTION, KEY, ON_ACCENT]
			.into_iter()
			.all(|background| candidate.relative_contrast(background) >= 4.5)
	{
		candidate
	} else {
		ACCENT
	}
}

pub fn iced_theme(accent: Color) -> Theme {
	Theme::custom(
		"Amélie",
		iced::theme::Palette {
			background: SURFACE,
			text: TEXT,
			primary: readable_accent(accent),
			success: ACCENT,
			warning: ERROR,
			danger: ERROR,
		},
	)
}

pub const UNIT: f32 = 4.;
pub const GAP: f32 = 8.;
pub const INSET: f32 = 16.;
pub const GROUP: f32 = 24.;
pub const TEXT_INSET: f32 = 32.;
pub const HAIRLINE: f32 = 1.;
pub const OUTLINE: f32 = 2.;

pub const PANEL_WIDTH: f32 = 1020.;
pub const PANEL_HEIGHT: f32 = 52.;
pub const PANEL_TOP: f32 = 17.;
pub const FOCUS_RADIUS: f32 = 24.;
pub const FOCUS_WIDTH: f32 = 804.;
pub const FOCUS_TOP: f32 = 230.;
pub const SEARCH_HEIGHT: f32 = 90.;
pub const HOME_HEIGHT: f32 = 597.;
pub const SHORTCUT_HEIGHT: f32 = 65.;
pub const TILE_SIZE: (f32, f32) = (98., 94.);
pub const TILE_PITCH: (f32, f32) = (108., 104.);
pub const TILE_RADIUS: f32 = 14.;
pub const APP_ICON: f32 = 52.;
pub const PREVIEW_SIZE: (f32, f32) = (368., 288.);
pub const PREVIEW_GAP: f32 = 22.;
pub const CARD_RADIUS: f32 = 15.;
pub const BUTTON_HEIGHT: f32 = 48.;
pub const BUTTON_RADIUS: f32 = 13.;
pub const KEY_HEIGHT: f32 = 30.;
pub const KEY_RADIUS: f32 = 7.;

pub fn hover_fill(amount: f32) -> Color {
	let mix = |a: f32, b: f32| a + amount * (b - a);
	Color::from_rgb(
		mix(CARD.r, SELECTION.r),
		mix(CARD.g, SELECTION.g),
		mix(CARD.b, SELECTION.b),
	)
}

pub fn panel(_: &Theme) -> container::Style {
	container::background(SURFACE).border(iced::border::rounded(PANEL_HEIGHT / 2.))
}

pub fn focus(_: &Theme) -> container::Style {
	container::background(SURFACE)
		.border(Border {
			color: Color::from_rgba8(0xa7, 0xdf, 0xdb, 0.25),
			width: HAIRLINE,
			radius: FOCUS_RADIUS.into(),
		})
		.shadow(Shadow {
			color: Color::from_rgba8(0x10, 0x0b, 0x15, 0.38),
			offset: Vector::new(0., 12.),
			blur_radius: 36.,
		})
}

pub const REGULAR_BYTES: &[u8] = include_bytes!("../assets/fonts/AmelieAdwaitaSans-Regular.ttf");
pub const BOLD_BYTES: &[u8] = include_bytes!("../assets/fonts/AmelieAdwaitaSans-Bold.ttf");
pub const REGULAR: Font = Font::with_name("Amelie Adwaita Sans");
pub const BOLD: Font = Font {
	weight: font::Weight::Bold,
	..REGULAR
};

#[derive(Clone, Copy)]
pub enum Type {
	Query,
	QueryWithSelection,
	Answer,
	Title,
	Action,
	Panel,
	Section,
	Hint,
	Label,
	Key,
}

impl Type {
	pub(crate) fn metrics(self) -> (u32, u32, Font) {
		match self {
			Self::Query => (26, 34, REGULAR),
			Self::QueryWithSelection => (24, 32, REGULAR),
			Self::Answer => (20, 28, REGULAR),
			Self::Title => (19, 26, BOLD),
			Self::Action => (18, 24, BOLD),
			Self::Section => (16, 22, BOLD),
			Self::Panel | Self::Hint => (16, 22, REGULAR),
			Self::Label | Self::Key => (15, 20, REGULAR),
		}
	}

	pub fn label<'a, M>(self, value: &'a str, underline: bool) -> text::Rich<'a, (), M> {
		let (size, height, face) = self.metrics();
		rich_text([span(value).underline(underline)])
			.font(face)
			.size(size)
			.line_height(text::LineHeight::Absolute(height.into()))
	}

	pub fn text<'a>(self, value: impl text::IntoFragment<'a>) -> Text<'a> {
		let (size, height, face) = self.metrics();
		text(value)
			.font(face)
			.size(size)
			.line_height(text::LineHeight::Absolute(height.into()))
			.color(TEXT)
	}
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Motion {
	Full,
	Reduced,
}

impl Motion {
	pub fn preference() -> Self {
		if std::env::var("AMELIE_REDUCED_MOTION").as_deref() == Ok("1") {
			Self::Reduced
		} else {
			Self::Full
		}
	}
}

#[derive(Clone, Copy)]
pub enum Fade {
	Open,
	Hover,
	Dismiss,
}

impl Fade {
	pub fn duration(self, motion: Motion) -> Duration {
		if motion == Motion::Reduced {
			return Duration::ZERO;
		}
		Duration::from_millis(match self {
			Self::Open => 140,
			Self::Hover => 80,
			Self::Dismiss => 100,
		})
	}

	pub fn progress(self, motion: Motion, elapsed: Duration) -> f32 {
		let duration = self.duration(motion);
		if elapsed >= duration {
			return 1.;
		}
		let t = elapsed.as_secs_f32() / duration.as_secs_f32();
		match self {
			Self::Dismiss => t.powi(3),
			Self::Open | Self::Hover => 1. - (1. - t).powi(3),
		}
	}
}

pub fn two_lines(name: &str, width: f32, role: Type) -> String {
	use iced::advanced::text::{self, Paragraph};
	let (size, height, _) = role.metrics();
	let fits = |content: &str| {
		let p = iced::advanced::graphics::text::Paragraph::with_text(text::Text {
			content,
			bounds: iced::Size::new(width, f32::INFINITY),
			size: size.into(),
			line_height: text::LineHeight::Absolute(height.into()),
			font: BOLD,
			align_x: text::Alignment::Center,
			align_y: iced::alignment::Vertical::Center,
			shaping: text::Shaping::Advanced,
			wrapping: text::Wrapping::WordOrGlyph,
		});
		p.min_height() <= 2. * height as f32
	};
	if fits(name) {
		return name.into();
	}
	let mut short: String = name.chars().take(80).collect();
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

pub fn load_fonts() {
	let mut fonts = iced::advanced::graphics::text::font_system()
		.write()
		.unwrap();
	fonts.load_font(REGULAR_BYTES.into());
	fonts.load_font(BOLD_BYTES.into());
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn contrast_includes_pressed_and_selected_surfaces() {
		for color in [TEXT, SECONDARY, ERROR, ACCENT] {
			for surface in [SURFACE, CARD, SELECTION, KEY] {
				assert!(color.relative_contrast(surface) >= 4.5);
			}
		}
		let marginal = color!(0x999999);
		assert!(marginal.relative_contrast(SURFACE) >= 4.5);
		assert_eq!(readable_accent(marginal), ACCENT);
		assert_eq!(readable_accent(TEXT.scale_alpha(0.5)), ACCENT);
		assert_eq!(iced_theme(ERROR).palette().primary, ERROR);
	}

	#[test]
	fn fades_settle_immediately_with_reduced_motion() {
		for (fade, ms) in [(Fade::Open, 140), (Fade::Hover, 80), (Fade::Dismiss, 100)] {
			assert_eq!(fade.duration(Motion::Full), Duration::from_millis(ms));
			assert_eq!(fade.progress(Motion::Full, Duration::ZERO), 0.);
			assert_eq!(
				fade.progress(Motion::Full, Duration::from_millis(ms / 2)),
				if ms == 100 { 0.125 } else { 0.875 }
			);
			assert_eq!(fade.duration(Motion::Reduced), Duration::ZERO);
			assert_eq!(fade.progress(Motion::Reduced, Duration::ZERO), 1.);
		}
	}
}
