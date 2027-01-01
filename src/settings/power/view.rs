use super::*;
use crate::{
	battery::State,
	settings::{Ui, view::drag},
	ui::glyph,
};
use amelie_desktop::{controls, theme::*};
use iced::{
	Alignment::Center,
	Fill, Padding, border,
	widget::{column, container, row, space},
};

const BATTERY: &str = "M2 6h18v12H2z M22 10v4 M5 9v6m4-6v6m4-6v6";
const PLUG: &str = "M6 9h12v3a6 6 0 0 1-12 0z M9 4v5m6-5v5m-3 9v4";
const CHECK: &str = "M4 13l5 5L20 6";

impl Supply {
	pub(super) fn label(self) -> String {
		let Some(battery) = self.battery else {
			return "Batéria sa nenašla".into();
		};
		let state = match battery.state {
			State::Charging => "Nabíja sa",
			State::Discharging if battery.low() => "Slabá batéria",
			State::Discharging => "Vybíja sa",
			State::Full => "Nabitá",
			State::Idle => "Nenabíja sa",
			State::Unknown => "Neznámy stav",
		};
		match battery.percent {
			Some(p) => format!("{p} %  ·  {state}"),
			None => format!("—  ·  {state}"),
		}
	}

	fn view(self) -> Ui {
		let connected = match self.connected {
			Some(true) => "Externé napájanie je pripojené",
			Some(false) => "Bez externého napájania",
			None => "Zdroj napájania nie je známy",
		};
		let low = self.battery.is_some_and(|b| b.low());
		let icon = if self.connected == Some(true) {
			PLUG
		} else {
			BATTERY
		};
		let lines = column![
			Type::Action
				.text(self.label())
				.color(if low { ERROR } else { TEXT }),
			Type::Label.text(connected).color(SECONDARY)
		];
		container(row![glyph(icon, 24), lines].spacing(12).align_y(Center))
			.width(Fill)
			.padding([10, 14])
			.style(|_| container::background(CARD).border(border::rounded(TILE_RADIUS)))
			.into()
	}
}

impl Model {
	pub(super) fn hint(&self) -> (&'static str, bool) {
		if self.writing.is_some() {
			return ("Overujem zvolený profil…", false);
		}
		if let Some(error) = self.change_error.or(self.unavailable) {
			return (
				match error {
					Failure::Denied => "Systém zamietol prístup k profilom napájania.",
					Failure::Unavailable => {
						"Profily nie sú dostupné. Skontroluj službu power-profiles-daemon."
					}
					Failure::Timeout => {
						"Služba nepotvrdila výsledok včas. Skontroluj aktívny profil."
					}
					Failure::Changed => "Ponuka profilov sa zmenila. Vyber profil znova.",
					Failure::Cancelled => "Zmena profilu bola zrušená.",
					_ => "Profily napájania sa nepodarilo overiť.",
				},
				true,
			);
		}
		let Some(list) = &self.list else {
			return ("Načítavam profily…", false);
		};
		match list.status {
			Status::Inhibited => ("Výkonný profil je dočasne nedostupný.", true),
			Status::Temperature => ("Systém obmedzil výkon pre vysokú teplotu.", true),
			Status::Lap => ("Systém obmedzil výkon pri používaní na kolenách.", true),
			Status::Reduced => ("Systém dočasne obmedzil výkon.", true),
			Status::Normal if list.held => (
				"Aplikácia si vyžiadala profil. Ručná zmena jej požiadavku zruší.",
				false,
			),
			Status::Normal => ("Tab  ďalej     ↑ ↓  výber     Enter  použiť", false),
		}
	}
}

impl Settings {
	fn profile_list(&self, list: &Profiles) -> Ui {
		let options = list
			.choices
			.iter()
			.map(|&profile| {
				let active = profile == list.active;
				let target = Target::Profile(profile);
				let label = Type::Panel
					.text(profile.label())
					.font(if self.focus == target { BOLD } else { REGULAR });
				let mut line = row![label].align_y(Center).spacing(10);
				if !self.compact() {
					let description = match profile {
						Profile::Saver => "Dlhšia výdrž batérie",
						Profile::Balanced => "Bežná práca",
						Profile::Performance => "Vyššia spotreba",
					};
					line = line.push(Type::Label.text(description).color(SECONDARY));
				}
				line = line.push(space().width(Fill));
				if active {
					line = line
						.push(glyph(CHECK, 16))
						.push(Type::Label.text("Aktívny").font(BOLD).color(ACCENT));
				}
				(
					line.into(),
					self.control_enabled(
						target,
						list.enabled(profile) && self.power.writing.is_none(),
					),
				)
			})
			.collect();
		controls::menu_rows(options, |i| self.power.choose(list.choices[i]))
	}

	pub(in crate::settings) fn power_content(&self) -> Ui {
		let m = &self.power;
		let mut body = column![
			row![
				drag("Napájanie"),
				container(
					self.control(Target::Close)
						.button("×", Message::Close, false)
				)
				.width(48)
			]
			.align_y(Center)
		]
		.spacing(if self.compact() { 8 } else { 14 });
		if let Some(supply) = m.supply {
			body = body.push(supply.view());
		}
		body = body.push(Type::Section.text("Profil napájania"));
		if let Some(list) = &m.list {
			body = body.push(self.profile_list(list));
		}
		let (hint, error) = m.hint();
		body.push(space().height(Fill))
			.push(
				Type::Label
					.text(hint)
					.color(if error { ERROR } else { SECONDARY }),
			)
			.width(Fill)
			.height(Fill)
			.padding(Padding::from([if self.compact() { 12 } else { 20 }, 24]).right(16))
			.into()
	}
}
