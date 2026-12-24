use super::Desktop;
use amelie_actions::{Action, WindowId};
use smithay::{
	backend::{
		input::{
			AbsolutePositionEvent, Axis, ButtonState, Event, InputEvent, KeyState,
			KeyboardKeyEvent, PointerAxisEvent, PointerButtonEvent,
		},
		winit::WinitInput,
	},
	delegate_data_device, delegate_seat,
	desktop::{WindowSurfaceType, utils::under_from_surface_tree},
	input::{
		Seat, SeatHandler, SeatState,
		keyboard::{FilterResult, Keycode, Keysym},
		pointer::{AxisFrame, ButtonEvent, CursorImageStatus, MotionEvent},
	},
	reexports::wayland_server::protocol::wl_surface::WlSurface,
	utils::{Logical, Point, SERIAL_COUNTER},
	wayland::selection::{
		SelectionHandler,
		data_device::{
			ClientDndGrabHandler, DataDeviceHandler, DataDeviceState, ServerDndGrabHandler,
		},
	},
};

impl Desktop {
	pub fn host_focus(&mut self, focused: bool) {
		self.focused = focused;
		if !focused {
			let keyboard = self.seat.get_keyboard().unwrap();
			for key in keyboard.pressed_keys() {
				self.key(key, KeyState::Released, self.clock.now().as_millis());
			}
		}
		self.layout();
	}

	pub(super) fn hit(
		&self,
		point: Point<f64, Logical>,
	) -> Option<(WlSurface, Point<f64, Logical>, WindowId)> {
		for window in self.front_to_back() {
			let root = window.surface.wl_surface();
			if let Some((surface, origin)) =
				under_from_surface_tree(root, point, self.origin(window), WindowSurfaceType::ALL)
			{
				return Some((surface, origin.to_f64(), window.id));
			}
		}
		None
	}

	pub fn refresh_pointer(&mut self) {
		let pointer = self.seat.get_pointer().unwrap();
		self.motion(pointer.current_location(), self.clock.now().as_millis());
	}

	pub(super) fn motion(&mut self, location: Point<f64, Logical>, time: u32) {
		let pointer = self.seat.get_pointer().unwrap();
		let focus = self
			.hit(location)
			.map(|(surface, origin, _)| (surface, origin));
		pointer.motion(
			self,
			focus,
			&MotionEvent {
				location,
				serial: SERIAL_COUNTER.next_serial(),
				time,
			},
		);
		pointer.frame(self);
	}

	pub(super) fn click(&mut self) {
		let pointer = self.seat.get_pointer().unwrap();
		if !pointer.is_grabbed()
			&& let Some((_, _, id)) = self.hit(pointer.current_location())
		{
			self.cycle.clear();
			let _ = self.manual(Action::ActivateWindow { window: id });
		}
	}

	pub(super) fn key(&mut self, code: Keycode, state: KeyState, time: u32) {
		let keyboard = self.seat.get_keyboard().unwrap();
		let switch = keyboard.input(
			self,
			code,
			state,
			SERIAL_COUNTER.next_serial(),
			time,
			|desktop, mods, key| {
				if !mods.alt {
					desktop.cycle.clear();
				}
				// Consume the matching release even if Alt was released first.
				if desktop.switch_key == Some(code) {
					if state == KeyState::Released {
						desktop.switch_key = None;
					}
					return FilterResult::Intercept(None);
				}
				if state == KeyState::Pressed
					&& mods.alt
					&& !mods.ctrl
					&& !mods.logo
					&& matches!(key.modified_sym(), Keysym::Tab | Keysym::ISO_Left_Tab)
				{
					desktop.switch_key = Some(code);
					return FilterResult::Intercept(Some(mods.shift));
				}
				FilterResult::Forward
			},
		);
		if let Some(Some(reverse)) = switch {
			self.switch(reverse);
		}
	}

	fn switch(&mut self, reverse: bool) {
		if self.windows.len() < 2 {
			return;
		}
		// Freeze most-recent order while Alt is held so raising cannot skip a window.
		if self.cycle.is_empty() {
			self.cycle = self.front_to_back().map(|w| w.id).collect();
		}
		if reverse {
			self.cycle.rotate_right(1);
		} else {
			self.cycle.rotate_left(1);
		}
		let _ = self.manual(Action::ActivateWindow {
			window: self.cycle[0],
		});
	}

	pub fn input(&mut self, event: InputEvent<WinitInput>) {
		let pointer = self.seat.get_pointer().unwrap();
		match event {
			InputEvent::Keyboard { event } => {
				self.key(event.key_code(), event.state(), event.time_msec());
			}
			InputEvent::PointerMotionAbsolute { event } => {
				self.motion(event.position_transformed(self.size), event.time_msec())
			}
			InputEvent::PointerButton { event } => {
				if event.state() == ButtonState::Pressed {
					self.click();
				}
				pointer.button(
					self,
					&ButtonEvent {
						button: event.button_code(),
						state: event.state(),
						serial: SERIAL_COUNTER.next_serial(),
						time: event.time_msec(),
					},
				);
				pointer.frame(self);
			}
			InputEvent::PointerAxis { event } => {
				let mut frame = AxisFrame::new(event.time_msec()).source(event.source());
				for axis in [Axis::Horizontal, Axis::Vertical] {
					if let Some(steps) = event.amount_v120(axis) {
						frame = frame
							.v120(axis, steps as i32)
							.value(axis, steps / 120.0 * 15.0);
					} else if let Some(amount) = event.amount(axis) {
						frame = frame.value(axis, amount);
					}
				}
				pointer.axis(self, frame);
				pointer.frame(self);
			}
			_ => {}
		}
	}
}
impl SeatHandler for Desktop {
	type KeyboardFocus = WlSurface;
	type PointerFocus = WlSurface;
	type TouchFocus = WlSurface;
	fn seat_state(&mut self) -> &mut SeatState<Self> {
		&mut self.seats
	}
	fn focus_changed(&mut self, _: &Seat<Self>, _: Option<&WlSurface>) {}
	fn cursor_image(&mut self, _: &Seat<Self>, _: CursorImageStatus) {}
}
impl SelectionHandler for Desktop {
	type SelectionUserData = ();
}
impl DataDeviceHandler for Desktop {
	fn data_device_state(&self) -> &DataDeviceState {
		&self.devices
	}
}
impl ClientDndGrabHandler for Desktop {}
impl ServerDndGrabHandler for Desktop {}
delegate_seat!(Desktop);
delegate_data_device!(Desktop);
