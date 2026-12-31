use super::*;
use crate::settings::{Ui, view::drag};
use amelie_desktop::{
	controls::{self, Control},
	theme::*,
};
use iced::{
	Alignment::Center,
	Fill, Padding, border,
	widget::{column, container, row, scrollable, text::Wrapping, tooltip},
};

const PASSWORD: &str = "network-secret";

impl Failure {
	fn label(self, page: Page) -> &'static str {
		match self {
			Self::Unavailable if page == Page::Network => {
				"Sieťová služba nie je dostupná. Skontroluj NetworkManager."
			}
			Self::Unavailable if page == Page::Bluetooth => {
				"Bluetooth nie je dostupný. Skontroluj službu BlueZ."
			}
			Self::Unavailable => "Služba nie je dostupná.",
			Self::Denied => "Systém zamietol zmenu. Skontroluj oprávnenia.",
			Self::Changed => "Zariadenie alebo profil sa zmenili. Vyber ich znova.",
			Self::Failed => "Zmena zlyhala. Skontroluj pripojenie a skús to znova.",
			Self::Timeout => "Služba neodpovedala včas. Skontroluj aktuálny stav.",
			Self::Cancelled => "Požiadavka bola zrušená.",
		}
	}
}

impl Review {
	fn copy(&self) -> (&'static str, &'static str) {
		use wifi::Command::*;
		match &self.action {
			Action::Wifi(Power(true)) => ("Zapnúť", "Zapnúť Wi-Fi na tomto počítači?"),
			Action::Wifi(Power(false)) => {
				("Vypnúť", "Vypnutie Wi-Fi odpojí všetky bezdrôtové siete.")
			}
			Action::Wifi(Disconnect { .. }) => (
				"Odpojiť",
				"Odpojiť túto sieť? Prebiehajúce prenosy sa môžu prerušiť.",
			),
			Action::Wifi(Reconnect { .. }) => (
				"Pripojiť",
				"Použije sa existujúci profil. Aktuálne pripojenie sa môže prerušiť.",
			),
			Action::Wifi(Join(ap)) => (
				"Pripojiť",
				match ap.security {
					wifi::Security::Open => {
						"Sieť nie je šifrovaná. Pripojenie môže nahradiť aktuálnu sieť."
					}
					wifi::Security::Personal => {
						"Heslo má 8 až 63 znakov ASCII alebo 64 šestnástkových číslic. Pripojenie môže nahradiť aktuálnu sieť."
					}
					_ => "Pripojenie môže nahradiť aktuálnu sieť.",
				},
			),
			Action::Wifi(Scan(_)) => ("Hľadať", ""),
			Action::Bluetooth(command) => {
				use bluetooth::{Command::*, Intent::*};
				match command {
					Power(_, true) => ("Zapnúť", "Zapnúť Bluetooth na tomto počítači?"),
					Power(_, false) => (
						"Vypnúť",
						"Vypnutie Bluetooth odpojí aj pripojené klávesnice a myši.",
					),
					Device(_, Pair) => (
						"Spárovať",
						"Spustiť párovanie? Skontroluj názov aj adresu zariadenia.",
					),
					Device(_, Connect) => ("Pripojiť", "Pripojiť spárované zariadenie?"),
					Device(_, Disconnect) => {
						("Odpojiť", "Odpojiť zariadenie? Spárovanie sa zachová.")
					}
					Scan(_) => ("Hľadať", ""),
				}
			}
		}
	}
}

impl Settings {
	fn link_control(&self, target: Target) -> Control<Message> {
		self.control(Focus::Link(target))
	}

	fn link_button(&self, target: Target, label: &'static str, primary: bool) -> Ui {
		self.link_control(target)
			.button(label, self.connections.activate(target), primary)
	}

	fn links_height(&self) -> f32 {
		// Reserve two lines for a service error and keep rows fully visible.
		let reserved = if self.compact() { 192. } else { 208. }
			+ if self.connections.error.is_some() {
				52.
			} else {
				0.
			};
		let pitch = BUTTON_HEIGHT + UNIT;
		((self.size.height - reserved + UNIT) / pitch)
			.floor()
			.max(1.)
			* pitch
			- UNIT
	}

	pub(in crate::settings) fn focus_link(
		&mut self,
		previous: Focus,
		current: Focus,
	) -> Task<Message> {
		if current == Focus::Link(Target::Secret) {
			return operation::focus(PASSWORD);
		}
		if previous == Focus::Link(Target::Secret) {
			return operation::focus("no-input");
		}
		if let Focus::Link(Target::Item(i)) = current {
			let top = i as f32 * (BUTTON_HEIGHT + UNIT);
			let y = self
				.scroll
				.min(top)
				.max(top + BUTTON_HEIGHT - self.links_height())
				.max(0.);
			if (self.scroll - y).abs() >= 0.5 {
				self.scroll = y;
				return operation::scroll_to("connections", operation::AbsoluteOffset { x: 0., y });
			}
		}
		Task::none()
	}

	fn link_review(&self, r: &Review) -> Ui {
		let (verb, description) = r.copy();
		let id = self.connections.id;
		let mut body = column![
			Type::Title
				.text(r.name.clone())
				.wrapping(Wrapping::WordOrGlyph),
			Type::Panel
				.text(description)
				.wrapping(Wrapping::WordOrGlyph),
		]
		.width(Fill)
		.spacing(INSET);
		if let Action::Bluetooth(bluetooth::Command::Device(device, _)) = &r.action {
			body = body.push(Type::Panel.text(device.address.clone()).color(ACCENT));
		}
		if matches!(r.action, Action::Wifi(wifi::Command::Join(_))) {
			body = body.push(
				Type::Label
					.text("Dočasný profil je iba pre tvoj účet. Po odpojení zanikne.")
					.color(SECONDARY),
			);
		}
		if r.needs_secret() {
			body = body.push(self.link_control(Target::Secret).password(
				PASSWORD,
				"Heslo siete",
				r.secret.text(),
				move |s| message(id, Change::Edit(Secret(Arc::new(Zeroizing::new(s))))),
				self.connections.activate(Target::Confirm),
			));
		}
		let mut actions = row![self.link_button(Target::Cancel, "Zrušiť", false)]
			.spacing(GAP)
			.align_y(Center);
		if r.valid() {
			actions = actions.push(self.link_button(Target::Confirm, verb, true));
		} else {
			actions = actions
				.push(container(Type::Label.text("Doplň heslo").color(SECONDARY)).center_x(Fill));
		}
		column![
			scrollable(body.padding(Padding::ZERO.right(12))).height(Fill),
			actions
		]
		.spacing(INSET)
		.into()
	}

	fn pair_review(&self, pair: &pairing::Session) -> Ui {
		use pairing::Kind;
		let mut body = column![
			Type::Title
				.text(pair.device.name.clone())
				.wrapping(Wrapping::WordOrGlyph),
			Type::Label
				.text(pair.device.address.clone())
				.color(SECONDARY)
		]
		.width(Fill)
		.spacing(GAP);
		let mut actions = row![self.link_button(Target::Cancel, "Zrušiť", false)].spacing(GAP);
		if let Some(prompt) = &pair.shown {
			let (caption, code, verb) = match &prompt.kind {
				Kind::Compare(code) => (
					"Zhoduje sa kód na oboch zariadeniach?",
					Some(code),
					Some("Zhoduje sa"),
				),
				Kind::Display(code) => ("Zadaj tento kód na druhom zariadení.", Some(code), None),
				Kind::Authorize => (
					"Zariadenie žiada o spárovanie bez kódu. Poznáš ho?",
					None,
					Some("Povoliť"),
				),
			};
			body = body.push(Type::Panel.text(caption));
			if let Some(code) = code {
				body = body.push(
					Type::QueryWithSelection
						.text(code.clone())
						.font(BOLD)
						.color(ACCENT),
				);
			}
			if let Some(verb) = verb {
				actions = actions.push(self.link_button(Target::Accept(prompt.serial), verb, true));
			}
		} else {
			body = body.push(Type::Panel.text("Čakám na zariadenie…").color(SECONDARY));
		}
		column![
			scrollable(body.padding(Padding::ZERO.right(12))).height(Fill),
			actions
		]
		.spacing(INSET)
		.into()
	}

	fn link_rows(&self, s: &Snapshot) -> Ui {
		let items = s
			.rows
			.iter()
			.enumerate()
			.map(|(i, r)| {
				let target = Target::Item(i);
				let focused = self.focus == Focus::Link(target);
				let title = Type::Panel
					.text(r.name.clone())
					.font(if focused { BOLD } else { REGULAR })
					.wrapping(Wrapping::None);
				let detail = if self.compact() && self.page == Page::Bluetooth {
					r.detail.rsplit_once(" · ").map_or(&r.detail[..], |v| v.1)
				} else {
					&r.detail
				};
				let name = column![
					title,
					Type::Hint
						.text(detail.to_owned())
						.color(SECONDARY)
						.wrapping(Wrapping::None)
				]
				.spacing(0);
				let label = tooltip(
					container(name).center_y(46).width(Fill).clip(true),
					Type::Label.text(format!("{} · {}", r.name, r.detail)),
					tooltip::Position::Top,
				)
				.style(|_| container::background(SELECTION).border(border::rounded(8)))
				.gap(4)
				.delay(Duration::from_millis(650));
				let tag = Type::Hint
					.text(r.tag)
					.color(if r.active { ACCENT } else { SECONDARY });
				let line = row![label, tag].align_y(Center).spacing(GAP);
				(
					line.into(),
					self.control_enabled(Focus::Link(target), r.action.is_some()),
				)
			})
			.collect();
		let menu = controls::menu_rows(items, |i| self.connections.activate(Target::Item(i)));
		scrollable(container(menu).width(Fill).padding(Padding::ZERO.right(12)))
			.id("connections")
			.height(self.links_height())
			.on_scroll(|v| Message::Scrolled(v.absolute_offset().y))
			.into()
	}

	fn link_list(&self, s: &Snapshot) -> Ui {
		let mut actions = row![].spacing(GAP).align_y(Center);
		if let Some((on, _)) = &s.power {
			actions = actions.push(self.link_control(Target::Power).switch(
				if self.page == Page::Bluetooth {
					"Bluetooth"
				} else {
					"Wi-Fi"
				},
				*on,
				self.connections.activate(Target::Power),
			));
		}
		if s.scan.is_some() {
			actions = actions.push(
				container(self.link_button(
					Target::Scan,
					if self.connections.discovery.is_some() {
						"Zastaviť"
					} else {
						"Hľadať"
					},
					false,
				))
				.width(132),
			);
		}
		let mut body =
			column![Type::Section.text(s.summary.clone()).color(ACCENT), actions].spacing(GAP);
		if s.rows.is_empty() {
			body = body.push(Type::Panel.text(s.empty).color(SECONDARY));
		} else {
			body = body.push(self.link_rows(s));
		}
		if let Some(error) = self.connections.error {
			body = body.push(Type::Label.text(error.label(self.page)).color(ERROR));
		}
		body.width(Fill).into()
	}

	pub(in crate::settings) fn connection_content(&self) -> Ui {
		let header = row![
			drag(self.page.title()),
			container(
				self.control(Focus::Close)
					.button("×", Message::Close, false)
			)
			.width(48)
		]
		.align_y(Center);
		let m = &self.connections;
		let content: Ui = if let Some(review) = &m.review {
			self.link_review(review)
		} else if let Some(pair) = &m.pairing {
			self.pair_review(pair)
		} else if m.writing.is_some() {
			Type::Panel
				.text("Čakám na potvrdenie služby…")
				.color(SECONDARY)
				.into()
		} else if let Some(snapshot) = &m.snapshot {
			self.link_list(snapshot)
		} else if let Some(error) = m.error {
			column![
				Type::Panel.text(error.label(self.page)).color(ERROR),
				container(self.link_button(Target::Retry, "Skúsiť znova", false)).width(196)
			]
			.spacing(INSET)
			.into()
		} else {
			Type::Panel.text("Načítavam…").color(SECONDARY).into()
		};
		column![header, content]
			.width(Fill)
			.height(Fill)
			.spacing(if self.compact() { GAP } else { INSET })
			.padding(Padding::from([if self.compact() { 12 } else { 20 }, 24]).right(16))
			.into()
	}
}
