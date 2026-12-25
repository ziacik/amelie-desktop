use super::{
	Desktop,
	geometry::{Placement, Position, Rect},
};
use amelie_actions::{Action, WindowId};
use smithay::{
	backend::input::{
		AbsolutePositionEvent, Axis, ButtonState, Event, InputBackend, InputEvent, KeyState,
		KeyboardKeyEvent, PointerAxisEvent, PointerButtonEvent, PointerMotionEvent,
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

const LEFT: u32 = 0x110;
const RIGHT: u32 = 0x111;

pub struct Drag {
	pub id: WindowId,
	button: u32,
	start: Position,
	initial: Rect,
	saved: Rect,
	snap: Option<Placement>,
}

enum Shortcut {
	Cycle(bool),
	Minimize,
	Restore,
	Maximize,
}

impl Desktop {
	pub fn preview(&self) -> Option<Rect> {
		let edge = self.drag.as_ref()?.snap?;
		let window = self.front_to_back().next()?;
		let mut target = window.bounds_for(edge, self.area.size);
		target.loc += self.area.loc;
		Some(target)
	}

	fn drag_motion(&mut self, point: Position) {
		let drag = self.drag.as_mut().unwrap();
		let window = self.windows.iter_mut().find(|w| w.id == drag.id).unwrap();
		let delta = point - drag.start;
		let mut rect = drag.initial;
		if drag.button == LEFT {
			rect.loc += delta;
			drag.snap = Placement::edge(rect, delta, self.area.size);
		} else {
			rect.size.w = (rect.size.w + delta.x).min(self.area.size.w - rect.loc.x);
			rect.size.h = (rect.size.h + delta.y).min(self.area.size.h - rect.loc.y);
		}
		window.placement = Placement::Floating;
		window.floating = rect;
		window.floating = window.bounds(self.area.size);
		self.layout();
	}

	pub(super) fn button(&mut self, button: u32, state: ButtonState, time: u32) {
		let pointer = self.seat.get_pointer().unwrap();
		if let Some(drag) = &self.drag {
			if button == drag.button && state == ButtonState::Released {
				if let Some(edge) = drag.snap {
					let window = self.windows.iter_mut().find(|w| w.id == drag.id).unwrap();
					window.placement = edge;
					window.floating = drag.saved;
				}
				self.drag = None;
				self.layout();
			}
			return;
		}
		if state == ButtonState::Pressed {
			self.click();
			let location = pointer.current_location();
			if matches!(button, LEFT | RIGHT)
				&& self.focused
				&& !pointer.is_grabbed()
				&& self.seat.get_keyboard().unwrap().modifier_state().logo
				&& let Some((_, _, id)) = self.hit(location)
				&& let Some(w) = self.windows.last().filter(|w| w.id == id)
			{
				let start = location.to_i32_round() - self.area.loc;
				let mut initial = w.bounds(self.area.size);
				if button == LEFT && w.placement != Placement::Floating {
					let size = w.bounds_for(Placement::Floating, self.area.size).size;
					initial.loc.x = start.x - (start.x - initial.loc.x) * size.w / initial.size.w;
					initial.loc.y = start.y - (start.y - initial.loc.y) * size.h / initial.size.h;
					initial.size = size;
				}
				let drag = Drag {
					id,
					button,
					start,
					initial,
					saved: w.floating,
					snap: None,
				};
				self.drag = Some(drag);
				return;
			}
		}
		pointer.button(
			self,
			&ButtonEvent {
				button,
				state,
				serial: SERIAL_COUNTER.next_serial(),
				time,
			},
		);
		pointer.frame(self);
	}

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
		if self.visible_layers.iter().any(|(root, loc)| {
			under_from_surface_tree(root, point, *loc, WindowSurfaceType::ALL).is_some()
		}) {
			return None;
		}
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
		if self.drag.is_some() {
			return;
		}
		let pointer = self.seat.get_pointer().unwrap();
		self.motion(pointer.current_location(), self.clock.now().as_millis());
	}

	pub(super) fn motion(&mut self, location: Point<f64, Logical>, time: u32) {
		let pointer = self.seat.get_pointer().unwrap();
		let focus = if self.drag.is_some() {
			self.drag_motion(location.to_i32_round() - self.area.loc);
			None
		} else {
			self.scene().find_map(|(root, loc)| {
				under_from_surface_tree(root, location, loc, WindowSurfaceType::ALL)
					.map(|(surface, origin)| (surface, origin.to_f64()))
			})
		};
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
		let shortcut = keyboard.input(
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
				if desktop.consumed.contains(&code) {
					if state == KeyState::Released {
						desktop.consumed.retain(|key| *key != code);
					}
					return FilterResult::Intercept(None);
				}
				if desktop.exclusive.is_none()
					&& state == KeyState::Pressed
					&& mods.alt
					&& !mods.ctrl
					&& !mods.logo
				{
					let action = match key.modified_sym() {
						Keysym::Tab | Keysym::ISO_Left_Tab => Shortcut::Cycle(mods.shift),
						Keysym::F8 => Shortcut::Restore,
						Keysym::F9 => Shortcut::Minimize,
						Keysym::F10 => Shortcut::Maximize,
						_ => return FilterResult::Forward,
					};
					desktop.consumed.push(code);
					return FilterResult::Intercept(Some(action));
				}
				FilterResult::Forward
			},
		);
		let Some(Some(action)) = shortcut else { return };
		if self.drag.is_some() || !self.focused {
			return;
		}
		let active = self
			.front_to_back()
			.next()
			.map(|w| (w.surface.clone(), w.placement));
		match action {
			Shortcut::Cycle(reverse) => self.switch(reverse),
			Shortcut::Restore => {
				if let Some(window) = self
					.windows
					.iter()
					.rev()
					.find(|w| w.minimized)
					.map(|w| w.id)
				{
					self.cycle.clear();
					let _ = self.manual(Action::ActivateWindow { window });
				}
			}
			Shortcut::Minimize => {
				if let Some((surface, _)) = active {
					self.minimize(surface);
				}
			}
			Shortcut::Maximize => {
				if let Some((surface, placement)) = active {
					self.maximize(surface, placement == Placement::Floating);
				}
			}
		}
	}

	fn switch(&mut self, reverse: bool) {
		if self.front_to_back().count() < 2 {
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

	pub fn pointer_motion(&mut self, mut location: Point<f64, Logical>, time: u32) {
		if self.size.is_empty() {
			return;
		}
		location.x = location.x.clamp(0., f64::from(self.size.w - 1));
		location.y = location.y.clamp(0., f64::from(self.size.h - 1));
		self.motion(location, time);
	}

	pub fn input<B: InputBackend>(&mut self, event: InputEvent<B>) {
		let pointer = self.seat.get_pointer().unwrap();
		match event {
			InputEvent::Keyboard { event } => {
				self.key(event.key_code(), event.state(), event.time_msec());
			}
			InputEvent::PointerMotion { event } => {
				self.pointer_motion(
					pointer.current_location() + event.delta(),
					event.time_msec(),
				);
			}
			InputEvent::PointerMotionAbsolute { event } => {
				self.pointer_motion(event.position_transformed(self.size), event.time_msec());
			}
			InputEvent::PointerButton { event } => {
				self.button(event.button_code(), event.state(), event.time_msec());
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
