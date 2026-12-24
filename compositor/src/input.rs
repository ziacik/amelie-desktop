use super::Desktop;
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
		keyboard::FilterResult,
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
				keyboard.input::<(), _>(
					self,
					key,
					KeyState::Released,
					SERIAL_COUNTER.next_serial(),
					self.clock.now().as_millis(),
					|_, _, _| FilterResult::Forward,
				);
			}
		}
		self.layout();
	}

	fn hit(
		&self,
		point: Point<f64, Logical>,
	) -> Option<(WlSurface, Point<f64, Logical>, WlSurface)> {
		for (index, window) in self.windows.iter().enumerate().rev() {
			let root = window.wl_surface();
			if let Some((surface, origin)) =
				under_from_surface_tree(root, point, self.origin(index), WindowSurfaceType::ALL)
			{
				return Some((surface, origin.to_f64(), root.clone()));
			}
		}
		None
	}

	pub fn refresh_pointer(&mut self) {
		let pointer = self.seat.get_pointer().unwrap();
		self.motion(pointer.current_location(), self.clock.now().as_millis());
	}

	fn motion(&mut self, location: Point<f64, Logical>, time: u32) {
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

	pub fn input(&mut self, event: InputEvent<WinitInput>) {
		let pointer = self.seat.get_pointer().unwrap();
		match event {
			InputEvent::Keyboard { event } => {
				self.seat.get_keyboard().unwrap().input::<(), _>(
					self,
					event.key_code(),
					event.state(),
					SERIAL_COUNTER.next_serial(),
					event.time_msec(),
					|_, _, _| FilterResult::Forward,
				);
			}
			InputEvent::PointerMotionAbsolute { event } => {
				self.motion(event.position_transformed(self.size), event.time_msec())
			}
			InputEvent::PointerButton { event } => {
				if event.state() == ButtonState::Pressed
					&& !pointer.is_grabbed()
					&& let Some((_, _, root)) = self.hit(pointer.current_location())
				{
					self.active = Some(root);
					self.layout();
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
