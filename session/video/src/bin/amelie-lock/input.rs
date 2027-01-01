use crate::{
	App, Q,
	auth::{Secret, verify},
	paint::Face,
};
use smithay_client_toolkit::{
	delegate_keyboard, delegate_seat,
	seat::{
		Capability, SeatHandler, SeatState,
		keyboard::{KeyEvent, KeyboardHandler, Keysym, Modifiers},
	},
};
use std::thread::JoinHandle;
use wayland_client::{
	Connection, Proxy,
	protocol::{wl_keyboard::WlKeyboard, wl_seat::WlSeat, wl_surface::WlSurface},
};
use zeroize::Zeroize;

pub struct Input {
	pub keyboards: Vec<(WlSeat, WlKeyboard)>,
	pub changed: bool,
	pub focus: Option<u32>,
	name: String,
	password: Secret,
	auth: Option<JoinHandle<bool>>,
	discard_result: bool,
	failed: bool,
	hint: &'static str,
}
impl Input {
	pub fn new(name: String) -> Self {
		Self {
			keyboards: vec![],
			changed: true,
			focus: None,
			name,
			password: Secret::new(String::with_capacity(513)),
			auth: None,
			discard_result: false,
			failed: false,
			hint: "",
		}
	}
	pub fn busy(&self) -> bool {
		self.auth.is_some()
	}
	pub fn authenticated(&mut self) -> bool {
		if self.auth.as_ref().is_some_and(|job| job.is_finished()) {
			let ok = self.auth.take().unwrap().join().unwrap_or(false);
			if std::mem::take(&mut self.discard_result) {
				self.changed = true;
				return false;
			}
			self.failed = !ok;
			self.changed = true;
			return ok;
		}
		false
	}
	fn lose_focus(&mut self) {
		self.focus = None;
		self.password.zeroize();
		self.discard_result = self.busy();
		self.failed = false;
		self.changed = true;
	}
	fn press(&mut self, key: Keysym, text: Option<&str>) {
		if self.busy() {
			return;
		}
		self.changed = true;
		match key {
			Keysym::Escape => self.password.zeroize(),
			Keysym::BackSpace => {
				self.password.pop();
			}
			Keysym::Return | Keysym::KP_Enter if !self.password.is_empty() => {
				let name = self.name.clone();
				let secret =
					std::mem::replace(&mut self.password, Secret::new(String::with_capacity(513)));
				self.auth = Some(std::thread::spawn(move || verify(name, secret)));
			}
			_ => {
				if let Some(value) = text
					&& !value.chars().any(char::is_control)
					&& self.password.len() + value.len() <= 512
				{
					self.password.push_str(value);
				} else {
					return;
				}
			}
		}
		self.failed = false;
	}
	pub fn face<'a>(&self, font: &'a ab_glyph::FontArc) -> Face<'a> {
		Face {
			font,
			count: self.password.chars().count(),
			status: if self.busy() {
				"Overujem…"
			} else if self.failed {
				"Overenie zlyhalo"
			} else {
				""
			},
			hint: self.hint,
		}
	}
}
impl SeatHandler for App {
	fn seat_state(&mut self) -> &mut SeatState {
		&mut self.seats
	}
	fn new_seat(&mut self, _: &Connection, _: &Q, _: WlSeat) {}
	fn remove_seat(&mut self, c: &Connection, q: &Q, seat: WlSeat) {
		self.remove_capability(c, q, seat, Capability::Keyboard);
	}
	fn new_capability(&mut self, _: &Connection, q: &Q, seat: WlSeat, cap: Capability) {
		if cap == Capability::Keyboard
			&& let Ok(keyboard) = self.seats.get_keyboard(q, &seat, None)
		{
			self.input.keyboards.push((seat, keyboard));
		}
	}
	fn remove_capability(&mut self, _: &Connection, _: &Q, seat: WlSeat, cap: Capability) {
		if cap == Capability::Keyboard {
			self.input.keyboards.retain(|(s, k)| {
				if *s == seat && k.version() >= 3 {
					k.release()
				}
				*s != seat
			});
			self.input.lose_focus();
		}
	}
}
impl KeyboardHandler for App {
	fn enter(
		&mut self,
		_: &Connection,
		_: &Q,
		_: &WlKeyboard,
		_: &WlSurface,
		serial: u32,
		_: &[u32],
		_: &[Keysym],
	) {
		self.input.focus = Some(serial);
	}
	fn leave(&mut self, _: &Connection, _: &Q, _: &WlKeyboard, _: &WlSurface, serial: u32) {
		self.input.lose_focus();
		// Confirm only this focus withdrawal. An authentication in progress
		// cannot unlock after a seat change or authorize a suspend.
		if let Some(status) = &self.status
			&& !self.input.busy()
		{
			let _ = status.send(&serial.to_ne_bytes());
		}
	}
	fn press_key(&mut self, _: &Connection, _: &Q, _: &WlKeyboard, _: u32, mut event: KeyEvent) {
		if self.lock.as_ref().is_some_and(|l| l.is_locked()) {
			self.input.press(event.keysym, event.utf8.as_deref());
		}
		event.utf8.zeroize();
	}
	fn release_key(&mut self, _: &Connection, _: &Q, _: &WlKeyboard, _: u32, _: KeyEvent) {}
	fn update_modifiers(
		&mut self,
		_: &Connection,
		_: &Q,
		_: &WlKeyboard,
		_: u32,
		mods: Modifiers,
		layout: u32,
	) {
		self.input.hint = match (layout, mods.caps_lock) {
			(0, false) => "US",
			(1, false) => "SK",
			(0, true) => "US    ·    Caps Lock",
			(1, true) => "SK    ·    Caps Lock",
			(_, true) => "Caps Lock",
			_ => "",
		};
		self.input.changed = true;
	}
}
delegate_seat!(App);
delegate_keyboard!(App);

#[cfg(test)]
mod tests {
	use super::*;
	#[test]
	fn losing_focus_drops_partial_password_and_late_authentication() {
		let mut i = Input::new("test".into());
		i.press(Keysym::a, Some("abc"));
		i.lose_focus();
		assert!(i.password.is_empty());
		i.auth = Some(std::thread::spawn(|| true));
		i.lose_focus();
		while i.busy() {
			assert!(!i.authenticated());
		}
		assert!(!i.failed);
		i.auth = Some(std::thread::spawn(|| true));
		while !i.authenticated() {
			assert!(i.busy());
		}
	}
	#[test]
	fn editing_cannot_unlock() {
		let mut i = Input::new("test".into());
		i.press(Keysym::a, Some("ľšč"));
		i.press(Keysym::BackSpace, None);
		assert_eq!(&**i.password, "ľš");
		i.press(Keysym::Escape, None);
		i.press(Keysym::Return, None);
		assert!(i.password.is_empty() && !i.busy() && !i.authenticated());
		i.auth = Some(std::thread::spawn(|| false));
		while i.busy() {
			assert!(!i.authenticated());
		}
		assert!(i.failed);
	}
}
