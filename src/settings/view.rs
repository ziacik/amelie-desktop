use super::*;
use crate::ui::glyph;
use amelie_desktop::{
	controls,
	theme::{self, *},
};
use iced::{
	Alignment::Center,
	Fill, Padding, border,
	widget::{column, container, mouse_area, row, scrollable, space, text::Wrapping, tooltip},
};

use amelie_desktop::volume::{MIC, SPEAKER};
const CHECK: &str = "M4 13l5 5L20 6";

fn icon(page: Page) -> Ui {
	glyph(
		match page {
			OUTPUT => SPEAKER,
			INPUT => MIC,
			Page::Power => "M2 6h18v12H2z M22 10v4 M12 7l-4 5h5l-3 5",
			Page::Projection => {
				"M3 8V5a1 1 0 0 1 1-1h16a1 1 0 0 1 1 1v13a1 1 0 0 1-1 1h-6M3 11a9 9 0 0 1 9 9M3 15a5 5 0 0 1 5 5M3 19h1v1H3z"
			}
			Page::Bluetooth => "M5 6l14 11-7 5V2l7 5-14 11",
			Page::Network => "M2 8q10-9 20 0M5 12q7-6 14 0M8 16q4-3 8 0M12 20h.1",
		},
		20,
	)
}

pub(super) fn drag(title: &'static str) -> Ui {
	mouse_area(
		container(Type::QueryWithSelection.text(title).font(BOLD))
			.center_y(48)
			.width(Fill),
	)
	.on_press(Message::Drag)
	.into()
}

impl Settings {
	fn sidebar(&self) -> Ui {
		let sections = PAGES
			.into_iter()
			.map(|page| {
				let id = Target::Page(page);
				let label = Type::Panel
					.label(page.title(), self.hover == Some(id))
					.font(if self.focus == id { BOLD } else { REGULAR })
					.color(if self.page == page { ACCENT } else { TEXT });
				let line = row![icon(page), label].spacing(12).align_y(Center);
				(line.into(), self.control(id))
			})
			.collect();
		column![
			container(drag("Nastavenia")).padding([0, 8]),
			controls::menu_rows(sections, |n| Message::Page(PAGES[n]))
		]
		.spacing(18)
		.padding(Padding::from([16, 16]).top(20))
		.width(208)
		.height(Fill)
		.into()
	}

	pub(super) fn compact(&self) -> bool {
		self.size.height < 500. || self.size.width < 700.
	}

	pub(super) fn list_height(&self) -> f32 {
		// Header, labels, controls, footer and their margins take a fixed height.
		let reserved = if self.compact() { 300. } else { 332. };
		let row = BUTTON_HEIGHT + UNIT;
		let visible = ((self.size.height - reserved + UNIT) / row).floor().max(1.);
		let count = self.devices.as_ref().map_or(1, |d| d.items.len());
		visible.min(count as f32) * row - UNIT
	}

	fn list(&self, devices: &Devices) -> Ui {
		let options = devices
			.items
			.iter()
			.map(|d| {
				let selected = devices.current == Some(d.key);
				let target = Target::Device(d.key);
				let title = Type::Panel
					.text(d.label.clone())
					.font(if self.focus == target { BOLD } else { REGULAR })
					.wrapping(Wrapping::WordOrGlyph);
				let text = container(title).center_y(44).width(Fill).clip(true);
				let text = tooltip(
					text,
					Type::Label.text(d.label.clone()),
					tooltip::Position::Top,
				)
				.style(|_| container::background(SELECTION).border(border::rounded(8)))
				.gap(4)
				.delay(Duration::from_millis(650));
				let mut line = row![icon(self.page), text].align_y(Center).spacing(10);
				if selected {
					line = line
						.push(glyph(CHECK, 16))
						.push(Type::Label.text("Vybrané").font(BOLD).color(ACCENT));
				}
				(line.into(), self.control(target))
			})
			.collect();
		let menu = controls::menu_rows(options, |i| {
			Message::Change(Request {
				target: devices.items[i].key,
				change: Change::Select,
			})
		});
		let rows = container(menu).width(Fill).padding(Padding::ZERO.right(12));
		scrollable(rows)
			.id("devices")
			.height(self.list_height())
			.on_scroll(|v| Message::Scrolled(v.absolute_offset().y))
			.into()
	}

	fn sound_controls(&self, target: Endpoint, level: Level) -> Ui {
		let output = self.page == OUTPUT;
		let caption = if output {
			"Hlasitosť výstupu"
		} else {
			"Hlasitosť vstupu"
		};
		let label = if output {
			"Stíšiť výstup"
		} else {
			"Vypnúť mikrofón"
		};
		let (percent, pending_mute) = self.display_level(target, level);
		let slider = self
			.control(Target::Volume)
			.slider_with(icon(self.page), percent, move |n| {
				Message::Change(Request {
					target,
					change: Change::Volume(n),
				})
			});
		let mute = self.control(Target::Mute).switch(
			label,
			// In particular, never claim that a microphone is muted before
			// the audio server confirms it.
			level.muted,
			Message::Change(Request {
				target,
				change: Change::Mute(!pending_mute),
			}),
		);
		column![Type::Section.text(caption), slider, mute]
			.spacing(10)
			.padding(Padding::ZERO.right(12))
			.into()
	}

	fn content(&self) -> Ui {
		if self.page == Page::Power {
			return self.power_content();
		}
		if self.page.connections() {
			return self.connection_content();
		}
		let output = self.page == OUTPUT;
		let caption = if output {
			"Výstupné zariadenie"
		} else {
			"Vstupné zariadenie"
		};
		let mut body = column![
			row![
				drag(self.page.title()),
				container(
					self.control(Target::Close)
						.button("×", Message::Close, false)
				)
				.width(48)
			]
			.align_y(Center),
			Type::Section.text(caption)
		]
		.spacing(if self.compact() { 8 } else { 12 });
		let hint = if !self.sampled {
			"Načítavam zariadenia…"
		} else if let Some(devices) = &self.devices {
			if devices.items.is_empty() {
				if output {
					"Nenašiel sa žiadny zvukový výstup."
				} else {
					"Nenašiel sa žiadny mikrofón."
				}
			} else {
				body = body.push(self.list(devices));
				if let (Some(key), Some(level)) = (devices.current, devices.level) {
					body = body.push(self.sound_controls(key, level));
					if self.failed && self.writing.is_none() {
						"Zmenu sa nepodarilo potvrdiť. Skús to znova."
					} else if level.percent > 100 {
						"Hlasitosť je nad 100 %. Posuvník ju môže znížiť."
					} else if self.compact() {
						"Tab  ďalej    ↑ ↓  výber    Enter  zvoliť"
					} else {
						"Tab   ďalší prvok       ↑ ↓   výber       Enter   potvrdiť"
					}
				} else if devices.current.is_none() {
					"Vyber predvolené zariadenie."
				} else {
					"Hlasitosť zariadenia sa nedá načítať."
				}
			}
		} else {
			"Zvuková služba nie je dostupná. Skontroluj PipeWire a WirePlumber."
		};
		let text = Type::Label.text(hint).color(
			if self.failed || (self.sampled && self.devices.is_none()) {
				ERROR
			} else {
				SECONDARY
			},
		);
		if self.retry() {
			body = body.push(text).push(
				container(self.control(Target::Retry).button(
					"Skúsiť znova",
					Message::Refresh,
					false,
				))
				.width(196),
			);
		} else {
			body = body.push(space().height(Fill)).push(text);
		}
		body.width(Fill)
			.height(Fill)
			.padding(Padding::from([if self.compact() { 12 } else { 20 }, 24]).right(16))
			.into()
	}

	pub(super) fn view(&self) -> Element<'_, Message> {
		let divider = container(space())
			.width(1)
			.height(Fill)
			.style(|_| container::background(DIVIDER));
		container(row![self.sidebar(), divider, self.content()])
			.width(Fill)
			.height(Fill)
			.style(|_| {
				container::background(SURFACE).border(
					border::rounded(FOCUS_RADIUS)
						.width(HAIRLINE)
						.color(theme::TEXT.scale_alpha(0.18)),
				)
			})
			.into()
	}
}
