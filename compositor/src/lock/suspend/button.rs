//! The lock keeps the pointer and Tab navigation in the compositor. The
//! private PAM client continues to receive ordinary password keystrokes.
use super::*;
use crate::{OutputId, geometry::Rect};
use amelie_desktop::{
	render_overlay,
	suspend::{Appearance, BUTTON},
};
use smithay::input::keyboard::Keysym;

#[derive(Default)]
pub(in crate::lock) struct Button {
	focused: bool,
	pressed: Option<OutputId>,
	hovered: Option<OutputId>,
}

pub(crate) struct Images(Vec<MemoryRenderBuffer>);

pub(crate) fn prepare_buttons(tx: channel::Sender<Event>) {
	let _ = std::thread::Builder::new()
		.name("lock-button".into())
		.spawn(move || {
			let mut frames = Vec::new();
			for appearance in Appearance::ALL {
				let Ok(bitmap) = render_overlay(appearance.view(), BUTTON) else {
					return;
				};
				frames.push(bitmap.pixels);
			}
			let _ = tx.send(Event::Buttons(frames));
		});
}

impl Images {
	pub(super) fn new(frames: Vec<Vec<u8>>) -> Self {
		Self(
			frames
				.into_iter()
				.map(|pixels| {
					MemoryRenderBuffer::from_slice(
						&pixels,
						Fourcc::Abgr8888,
						BUTTON,
						1,
						Transform::Normal,
						None,
					)
				})
				.collect(),
		)
	}
}

// The moon stays at the same coordinate as the label opens to its left.
fn bounds(screen: Rect, width: i32) -> Rect {
	let inset = 24.min(screen.size.h / 20).min(screen.size.w / 20);
	let w = width.min(screen.size.w - inset * 2);
	let h = BUTTON.1.min(screen.size.h - inset * 2);
	Rect::new(
		(
			screen.loc.x + screen.size.w - w - inset,
			screen.loc.y + inset,
		)
			.into(),
		(w, h).into(),
	)
}

impl Button {
	fn appearance(&self, id: OutputId) -> Appearance {
		if self.pressed == Some(id) && self.hovered == Some(id) {
			Appearance::Pressed
		} else if self.focused {
			Appearance::Focus
		} else if self.hovered == Some(id) {
			Appearance::Hover
		} else {
			Appearance::Rest
		}
	}
}

impl Desktop {
	pub(crate) fn lock_pointer_visible(&self) -> bool {
		self.focused
			&& !self.suspending()
			&& self
				.guard
				.as_ref()
				.and_then(|g| g.locker.as_ref())
				.is_some_and(|l| l.confirmed && l.ready)
			&& self.screens.iter().any(|s| s.lock_root().is_some())
	}

	pub(crate) fn lock_button_available(&self) -> bool {
		self.lock_buttons.is_some()
			&& self.suspend_events.is_some()
			&& self.lock_pointer_visible()
			&& self
				.guard
				.as_ref()
				.and_then(|g| g.locker.as_ref())
				.is_some_and(|l| !l.busy)
	}

	pub(crate) fn reset_lock_button(&mut self) {
		if let Some(guard) = &mut self.guard {
			guard.button = Button::default();
		}
	}

	pub(crate) fn lock_button_motion(
		&mut self,
		location: smithay::utils::Point<f64, smithay::utils::Logical>,
	) {
		if !self.lock_button_available() {
			return;
		}
		let button = &self.guard.as_ref().unwrap().button;
		let target = self
			.screen_at(location)
			.filter(|s| {
				s.lock_root().is_some()
					&& bounds(s.rect, button.appearance(s.id).width())
						.contains(location.to_i32_floor())
			})
			.map(|s| s.id);
		self.guard.as_mut().unwrap().button.hovered = target;
	}

	pub(crate) fn lock_button_press(&mut self, pressed: bool) {
		if !self.lock_button_available() {
			self.reset_lock_button();
			return;
		}
		self.lock_button_motion(self.seat.get_pointer().unwrap().current_location());
		let button = &mut self.guard.as_mut().unwrap().button;
		let target = button.hovered;
		self.redraw = true;
		if pressed {
			button.focused = false;
			button.pressed = target;
			return;
		}
		if button.pressed.take().is_some_and(|id| target == Some(id)) {
			self.suspend_from_lock();
		}
	}

	// Called inside the keyboard filter. Change focus only after it returns.
	pub(crate) fn lock_button_key(&mut self, key: Keysym, plain: bool) -> Option<bool> {
		if !self.lock_button_available() {
			return None;
		}
		let button = &mut self.guard.as_mut().unwrap().button;
		if plain && matches!(key, Keysym::Tab | Keysym::ISO_Left_Tab) {
			button.focused = !button.focused;
			button.pressed = None;
			self.redraw = true;
			return Some(false);
		}
		if button.focused
			&& plain
			&& matches!(key, Keysym::Return | Keysym::KP_Enter | Keysym::space)
		{
			return Some(true);
		}
		if button.focused && !matches!(key, Keysym::Shift_L | Keysym::Shift_R) {
			button.focused = false;
			self.redraw = true;
			if key == Keysym::Escape {
				return Some(false);
			}
		}
		None
	}

	pub(crate) fn suspend_from_lock(&mut self) {
		if !self.lock_button_available() {
			return;
		}
		let keyboard = self.seat.get_keyboard().unwrap();
		if keyboard.current_focus() != self.lock_keyboard_focus() {
			return;
		}
		let serial = SERIAL_COUNTER.next_serial();
		let guard = self.guard.as_mut().unwrap();
		guard.button = Button::default();
		guard.suspend = Some(Attempt {
			state: Phase::Withdrawing(serial),
			..Attempt::new()
		});
		keyboard.set_focus(self, None, serial);
		self.layout();
	}

	pub(crate) fn lock_button_elements(
		&self,
		renderer: &mut GlesRenderer,
		viewport: Rect,
	) -> Result<Vec<MemoryRenderBufferRenderElement<GlesRenderer>>> {
		let (Some(guard), Some(images)) = (&self.guard, &self.lock_buttons) else {
			return Ok(vec![]);
		};
		let waiting = self.suspending();
		if !self.lock_button_available()
			&& !(waiting && guard.locker.as_ref().is_some_and(|l| l.confirmed))
		{
			return Ok(vec![]);
		}
		let mut elements = vec![];
		for screen in &self.screens {
			let area = bounds(screen.rect, BUTTON.0);
			if screen.lock_root().is_none() || !viewport.overlaps(area) || area.size.is_empty() {
				continue;
			}
			let state = if waiting {
				Appearance::Waiting
			} else {
				guard.button.appearance(screen.id)
			};
			let pos = area.loc - viewport.loc;
			elements.push(MemoryRenderBufferRenderElement::from_buffer(
				renderer,
				(pos.x as f64, pos.y as f64),
				&images.0[state as usize],
				None,
				None,
				Some((area.size.w, area.size.h).into()),
				Kind::Unspecified,
			)?);
		}
		Ok(elements)
	}
}

#[test]
fn revealing_the_name_does_not_move_the_moon_on_any_monitor() {
	for (width, height) in [(240, 200), (360, 640), (1280, 400), (1920, 1080)] {
		let monitor = Rect::new((123, 80).into(), (width, height).into());
		let idle = bounds(monitor, Appearance::Rest.width());
		for state in Appearance::ALL {
			let area = bounds(monitor, state.width());
			assert_eq!(monitor.intersection(area), Some(area));
			assert_eq!(idle.loc.y, area.loc.y);
			assert_eq!(idle.loc.x + idle.size.w, area.loc.x + area.size.w);
		}
	}
}
