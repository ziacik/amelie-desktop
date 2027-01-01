use super::{
	Desktop,
	geometry::{self, Placement, Position, Rect, ResizeEdge},
	shell::{Resize, hints},
};
use amelie_actions::{Action, Side, WindowId};
use smithay::{
	backend::input::{
		AbsolutePositionEvent, Axis, AxisSource, ButtonState, Event, InputBackend, InputEvent,
		KeyState, KeyboardKeyEvent, PointerAxisEvent, PointerButtonEvent, PointerMotionEvent,
	},
	delegate_data_device, delegate_seat,
	desktop::{WindowSurfaceType, utils::under_from_surface_tree},
	input::{
		Seat, SeatHandler, SeatState,
		keyboard::{FilterResult, Keycode, Keysym},
		pointer::{AxisFrame, ButtonEvent, ClickGrab, CursorIcon, CursorImageStatus, MotionEvent},
	},
	reexports::wayland_server::{
		Resource,
		protocol::{wl_seat::WlSeat, wl_surface::WlSurface},
	},
	utils::{Logical, Point, SERIAL_COUNTER, Serial},
	wayland::selection::{
		SelectionHandler, SelectionSource, SelectionTarget,
		data_device::{
			ClientDndGrabHandler, DataDeviceHandler, DataDeviceState, ServerDndGrabHandler,
			clear_data_device_selection, set_data_device_focus,
		},
	},
	wayland::{compositor::get_parent, shell::xdg::ToplevelSurface},
};

pub(super) fn scroll_axis(
	frame: AxisFrame,
	axis: Axis,
	amount: Option<f64>,
	steps: Option<f64>,
) -> AxisFrame {
	match (steps, amount) {
		(Some(steps), _) => frame
			.v120(axis, steps as i32)
			.value(axis, steps / 120.0 * 15.0),
		// Only a present finger axis with zero delta ends a gesture.
		(None, Some(0.0)) if frame.source == Some(AxisSource::Finger) => frame.stop(axis),
		(None, Some(amount)) => frame.value(axis, amount),
		(None, None) => frame,
	}
}

const LEFT: u32 = 0x110;
const RIGHT: u32 = 0x111;

#[derive(Clone, Copy, PartialEq)]
pub enum Operation {
	Move,
	Resize(ResizeEdge),
}

pub struct Drag {
	pub id: WindowId,
	button: u32,
	operation: Operation,
	start: Position,
	initial: Rect,
	saved: Rect,
	snap: Option<Placement>,
}

impl Drag {
	pub fn resizing(&self, id: WindowId) -> bool {
		self.id == id && matches!(self.operation, Operation::Resize(_))
	}

	fn cursor(&self) -> CursorIcon {
		let Operation::Resize(edge) = self.operation else {
			return CursorIcon::Grabbing;
		};
		match edge {
			ResizeEdge::Top => CursorIcon::NResize,
			ResizeEdge::Bottom => CursorIcon::SResize,
			ResizeEdge::Left => CursorIcon::WResize,
			ResizeEdge::Right => CursorIcon::EResize,
			ResizeEdge::TopLeft => CursorIcon::NwResize,
			ResizeEdge::TopRight => CursorIcon::NeResize,
			ResizeEdge::BottomLeft => CursorIcon::SwResize,
			ResizeEdge::BottomRight => CursorIcon::SeResize,
			_ => CursorIcon::Default,
		}
	}
}

enum Shortcut {
	#[cfg(feature = "standalone")]
	Cast(Keysym, bool),
	#[cfg(feature = "standalone")]
	Authorize(Keysym, bool, bool),
	Screenshot(bool),
	Picker(Keysym, bool),
	Lock,
	#[cfg(feature = "standalone")]
	SuspendLocked,
	ShowDesktop,
	SwitchLayout,
	Cycle(bool),
	Move(bool),
	Close,
	Minimize,
	Restore,
	Maximize,
}

impl Desktop {
	#[cfg(not(feature = "standalone"))]
	fn choosing_cast(&self) -> bool {
		false
	}

	#[cfg(not(feature = "standalone"))]
	pub(super) fn authorizing(&self) -> bool {
		false
	}

	pub fn cursor_status(&self) -> CursorImageStatus {
		if self.locked() {
			#[cfg(feature = "standalone")]
			if self.lock_pointer_visible() {
				return CursorImageStatus::Named(CursorIcon::Default);
			}
			return CursorImageStatus::Hidden;
		}
		#[cfg(feature = "standalone")]
		if self.authorizing()
			|| self.notification_at(
				self.seat
					.get_pointer()
					.unwrap()
					.current_location()
					.to_i32_floor(),
			)
			|| self.cast_at(
				self.seat
					.get_pointer()
					.unwrap()
					.current_location()
					.to_i32_floor(),
			) {
			return CursorImageStatus::Named(CursorIcon::Default);
		}
		if let Some(picker) = &self.capture.picker {
			return CursorImageStatus::Named(
				picker.cursor(
					self.seat
						.get_pointer()
						.unwrap()
						.current_location()
						.to_i32_floor(),
				),
			);
		}
		match &self.drag {
			Some(drag) => CursorImageStatus::Named(drag.cursor()),
			None => self.cursor.clone(),
		}
	}

	pub fn preview(&self) -> Option<Rect> {
		let edge = self.drag.as_ref()?.snap?;
		let window = self.front_to_back().next()?;
		let area = self.area(window);
		let mut target = window.bounds_for(edge, area.size);
		target.loc += area.loc;
		Some(target)
	}

	pub fn client_drag(
		&mut self,
		surface: ToplevelSurface,
		seat: WlSeat,
		serial: Serial,
		operation: Operation,
	) {
		let pointer = self.seat.get_pointer().unwrap();
		let keyboard = self.seat.get_keyboard().unwrap();
		if !self.seat.owns(&seat)
			|| !self.focused
			|| self.exclusive.is_some()
			|| self.drag.is_some()
			|| keyboard.is_grabbed()
			|| keyboard.current_focus().as_ref() != Some(surface.wl_surface())
			|| self.locked()
			|| self.authorizing()
			|| self.showing_desktop
			|| self
				.windows
				.last()
				.is_none_or(|w| w.surface != surface || w.fullscreen || w.minimized)
			|| self.screens.is_empty()
		{
			return;
		}
		// Only the original implicit press can be handed over. A popup or DnD
		// grab can carry the same serial but owns a different interaction.
		let Some(press) = pointer
			.with_grab(|s, grab| {
				(s == serial && grab.is::<ClickGrab<Desktop>>()).then(|| grab.start_data().clone())
			})
			.flatten()
		else {
			return;
		};
		let Some((mut root, _)) = press.focus else {
			return;
		};
		if !root.is_alive() || self.pressed_buttons != [press.button] {
			return;
		}
		while let Some(parent) = get_parent(&root) {
			root = parent;
		}
		if &root != surface.wl_surface() {
			return;
		}

		self.popups.clear_input();
		let location = pointer.current_location();
		let time = self.clock.now().as_millis();
		// Clear pending focus before dropping the implicit grab. Balance Smithay's
		// button bookkeeping while no client has focus, even if the drag is cancelled.
		pointer.motion(
			self,
			None,
			&MotionEvent {
				location,
				serial: SERIAL_COUNTER.next_serial(),
				time,
			},
		);
		pointer.unset_grab(self, SERIAL_COUNTER.next_serial(), time);
		pointer.button(
			self,
			&ButtonEvent {
				button: press.button,
				state: ButtonState::Released,
				serial: SERIAL_COUNTER.next_serial(),
				time,
			},
		);
		pointer.frame(self);
		let w = self.windows.last().unwrap();
		self.start_drag(
			operation,
			press.button,
			press.location.to_i32_round(),
			w.committed_bounds(self.area(w).size),
		);
		if location != press.location || matches!(operation, Operation::Resize(_)) {
			self.drag_motion(location);
		}
	}

	fn start_drag(
		&mut self,
		operation: Operation,
		button: u32,
		start: Position,
		mut initial: Rect,
	) {
		let w = self.windows.last().unwrap();
		let area = self.area(w);
		initial.loc += area.loc;
		if operation == Operation::Move && w.placement != Placement::Floating {
			let size = w.bounds_for(Placement::Floating, area.size).size;
			initial.loc.x = start.x - (start.x - initial.loc.x) * size.w / initial.size.w;
			initial.loc.y = start.y - (start.y - initial.loc.y) * size.h / initial.size.h;
			initial.size = size;
		}
		self.drag = Some(Drag {
			id: w.id,
			button,
			operation,
			start,
			initial,
			saved: w.floating,
			snap: None,
		});
		self.drag_buttons.push(button);
		self.redraw = true;
	}

	fn drag_motion(&mut self, location: Point<f64, Logical>) {
		let drag = self.drag.as_ref().unwrap();
		let id = drag.id;
		if drag.operation == Operation::Move
			&& let Some(screen) = self.screen_at(location)
			&& self
				.windows
				.last()
				.is_some_and(|w| w.output != Some(screen.id))
		{
			let _ = self.manual(Action::MoveWindowToOutput {
				window: id,
				output: screen.id,
			});
		}
		let Some(window) = self.windows.last().filter(|w| w.id == id) else {
			return;
		};
		let area = self.area(window);
		let Some(drag) = self.drag.as_mut() else {
			return;
		};
		let delta = location.to_i32_round() - drag.start;
		let mut rect = drag.initial;
		rect.loc -= area.loc;
		let window = self.windows.last_mut().unwrap();
		window.placement = Placement::Floating;
		match drag.operation {
			Operation::Move => {
				rect.loc += delta;
				drag.snap = Placement::edge(rect, delta, area.size);
				window.resize = None;
				window.floating =
					Placement::Floating.bounds(rect, area.size, hints(&window.surface));
			}
			Operation::Resize(edge) => {
				window.resize = Some(Resize {
					edge,
					finished: None,
				});
				window.floating =
					geometry::resize(rect, edge, delta, area.size, hints(&window.surface));
			}
		}
		self.layout();
	}

	fn finish_drag(&mut self, drag: Drag) {
		let window = drag.id;
		let side = match drag.snap {
			Some(Placement::Left) => Side::Left,
			Some(Placement::Right) => Side::Right,
			Some(edge) => {
				if let Some(w) = self.windows.iter_mut().find(|w| w.id == window) {
					w.placement = edge;
					w.floating = drag.saved;
				}
				return self.layout();
			}
			None => return self.layout(),
		};
		if self.manual(Action::SnapWindow { window, side }).is_err() {
			return self.layout();
		}
		// Tiled bounds are independent of the restore rectangle.
		if let Some(w) = self.windows.iter_mut().find(|w| w.id == window) {
			w.floating = drag.saved;
		}
	}

	pub(super) fn button(&mut self, button: u32, state: ButtonState, time: u32) {
		self.super_tap = None;
		match state {
			ButtonState::Pressed => self.pressed_buttons.push(button),
			ButtonState::Released => self.pressed_buttons.retain(|b| *b != button),
		}
		let pointer = self.seat.get_pointer().unwrap();
		#[cfg(feature = "standalone")]
		if self.locked() && (state == ButtonState::Pressed || self.drag_buttons.contains(&button)) {
			// Consume both halves of a lock click, even if authentication
			// finishes before release. Earlier application grabs are cleared
			// by request_lock with a synthetic release and no pointer target.
			let pressed = state == ButtonState::Pressed;
			if pressed {
				self.drag_buttons.push(button);
			} else {
				self.drag_buttons.retain(|b| *b != button);
			}
			if button == LEFT {
				self.lock_button_press(pressed);
			}
			return;
		}
		#[cfg(feature = "standalone")]
		if state == ButtonState::Pressed && self.notification_press(button == LEFT) {
			self.drag_buttons.push(button);
			return;
		}
		#[cfg(feature = "standalone")]
		if state == ButtonState::Released && button == LEFT && self.drag_buttons.contains(&button) {
			self.notification_release();
		}
		#[cfg(feature = "standalone")]
		if state == ButtonState::Pressed
			&& self.drag.is_none()
			&& self.cast_at(pointer.current_location().to_i32_floor())
		{
			self.drag_buttons.push(button);
			if button == LEFT {
				self.cast_click(pointer.current_location().to_i32_floor());
			}
			return;
		}
		#[cfg(feature = "standalone")]
		if state == ButtonState::Pressed && self.authorizing() {
			self.drag_buttons.push(button);
			if button == LEFT {
				self.auth_click(pointer.current_location().to_i32_floor());
			}
			return;
		}
		if self.capture.picker.is_some() {
			if state == ButtonState::Pressed {
				self.drag_buttons.push(button);
			} else {
				self.drag_buttons.retain(|b| *b != button);
			}
			if button == LEFT {
				self.capture_button(state == ButtonState::Pressed);
			}
			return;
		}
		// Consume matching releases even if the window vanished mid-drag.
		if state == ButtonState::Released && self.drag_buttons.contains(&button) {
			self.drag_buttons.retain(|b| *b != button);
			if let Some(drag) = self.drag.take_if(|drag| drag.button == button) {
				self.finish_drag(drag);
			}
			return;
		}
		if self.drag.is_some() {
			if state == ButtonState::Pressed {
				self.drag_buttons.push(button);
			}
			return;
		}
		if state == ButtonState::Pressed {
			self.cancel_switch();
			self.dismiss_outside_popup();
			self.click();
			let location = pointer.current_location();
			if matches!(button, LEFT | RIGHT)
				&& self.focused
				&& !pointer.is_grabbed()
				&& self.seat.get_keyboard().unwrap().modifier_state().logo
				&& let Some((_, _, id)) = self.hit(location)
				&& let Some(w) = self.windows.last().filter(|w| w.id == id && !w.fullscreen)
			{
				let operation = if button == LEFT {
					Operation::Move
				} else {
					Operation::Resize(ResizeEdge::BottomRight)
				};
				// Keep terminal cell rounding out of Super drags. If a larger
				// client moved the visible origin, start there to avoid a jump.
				let area = self.area(w).size;
				let saved = w.bounds(area);
				let visible = w.committed_bounds(area);
				let initial = if visible.loc == saved.loc {
					saved
				} else {
					visible
				};
				self.start_drag(operation, button, location.to_i32_round(), initial);
				if button == RIGHT {
					self.layout();
				}
				return;
			}
		}
		let serial = SERIAL_COUNTER.next_serial();
		self.popups.record_input(
			serial,
			pointer.current_focus(),
			state == ButtonState::Pressed,
		);
		pointer.button(
			self,
			&ButtonEvent {
				button,
				state,
				serial,
				time,
			},
		);
		pointer.frame(self);
	}

	// A background owner can disconnect without a keyboard focus change.
	pub fn clear_disconnected_clipboard(&mut self) {
		if let Some(owner) = &self.clipboard_owner
			&& self
				.clients
				.backend_handle()
				.get_client_data(owner.clone())
				.is_err()
		{
			self.clipboard_owner = None;
			clear_data_device_selection(&self.clients, &self.seat);
		}
	}

	pub fn host_focus(&mut self, focused: bool) {
		#[cfg(feature = "standalone")]
		let changed = self.focused != focused;
		self.focused = focused;
		#[cfg(feature = "standalone")]
		if changed {
			self.reset_lock_button();
			self.hide_volume();
			self.cancel_authorization();
		}
		if !focused {
			if self.focus_mode == Some("recent") {
				self.cancel_focus();
			}
			#[cfg(feature = "standalone")]
			self.stop_cast();
			self.cancel_capture();
			self.cancel_switch();
			self.super_tap = None;
			self.launch_focus = false;
			for button in std::mem::take(&mut self.pressed_buttons) {
				self.button(button, ButtonState::Released, self.clock.now().as_millis());
			}
			let keyboard = self.seat.get_keyboard().unwrap();
			for key in keyboard.pressed_keys() {
				self.key(key, KeyState::Released, self.clock.now().as_millis());
			}
		}
		self.layout();
	}

	fn surface_at(
		&self,
		point: Point<f64, Logical>,
	) -> Option<(WlSurface, Point<f64, Logical>, Option<WindowId>)> {
		let screen = self.screen_at(point)?;
		for (root, location) in self.scene(screen) {
			if let Some((surface, origin)) =
				under_from_surface_tree(root, point, location, WindowSurfaceType::ALL)
			{
				return Some((
					surface,
					origin.to_f64(),
					self.popup_owner(root).map(|w| w.id),
				));
			}
		}
		None
	}

	pub(super) fn hit(
		&self,
		point: Point<f64, Logical>,
	) -> Option<(WlSurface, Point<f64, Logical>, WindowId)> {
		let (surface, origin, id) = self.surface_at(point)?;
		Some((surface, origin, id?))
	}

	pub fn refresh_pointer(&mut self) {
		if self.drag.is_some() {
			return;
		}
		let pointer = self.seat.get_pointer().unwrap();
		let location = pointer.current_location();
		let time = self.clock.now().as_millis();
		if self.screens.is_empty() {
			self.motion(location, time);
		} else {
			self.pointer_motion(location, time);
		}
	}

	pub(super) fn motion(&mut self, location: Point<f64, Logical>, time: u32) {
		let pointer = self.seat.get_pointer().unwrap();
		if location != pointer.current_location()
			&& matches!(self.cursor, CursorImageStatus::Surface(_))
		{
			self.redraw = true;
		}
		#[cfg(feature = "standalone")]
		if self.locked() {
			self.lock_button_motion(location);
			self.redraw |= pointer.current_location() != location;
		}
		#[cfg(feature = "standalone")]
		let over_overlay =
			self.cast_at(location.to_i32_floor()) || self.notification_at(location.to_i32_floor());
		#[cfg(not(feature = "standalone"))]
		let over_overlay = false;
		let focus = if self.locked() {
			None
		} else if self.authorizing() {
			self.redraw |= pointer.current_location() != location;
			None
		} else if over_overlay && self.drag.is_none() {
			None
		} else if let Some(picker) = &mut self.capture.picker {
			picker.motion(location.to_i32_floor(), self.size);
			self.redraw = true;
			None
		} else if self.drag.is_some() {
			self.drag_motion(location);
			None
		} else {
			// A blocked parent still occludes windows below it. A click can
			// raise its modal dialog without delivering the press to either.
			self.surface_at(location).and_then(|(surface, origin, id)| {
				if id.is_some_and(|id| self.modal_target(id) != id) {
					return None;
				}
				Some((surface, origin))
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
			self.cancel_switch();
			let _ = self.manual(Action::ActivateWindow {
				window: self.modal_target(id),
			});
		}
	}

	pub(super) fn switch_layout(&mut self) {
		let keyboard = self.seat.get_keyboard().unwrap();
		keyboard.with_xkb_state(self, |mut state| state.cycle_next_layout());
		self.publish_layout();
	}

	pub(super) fn publish_layout(&self) {
		use std::io::Write;
		if let Some(mut channel) = self.panel_channel.as_ref() {
			let group = self
				.seat
				.get_keyboard()
				.unwrap()
				.modifier_state()
				.serialized
				.layout_effective;
			let _ = channel.write_all(&[group as u8]);
		}
	}

	pub(super) fn key(&mut self, code: Keycode, state: KeyState, time: u32) {
		let keyboard = self.seat.get_keyboard().unwrap();
		// Observe the state before Smithay adds this key. Forward both halves
		// so Super remains a normal modifier for clients and window drags.
		let standalone = self.focus_mode == Some("smithay-focus");
		let pending = self.super_tap.take();
		let is_super = matches!(code.raw(), 133 | 134); // XKB Super_L / Super_R
		if standalone
			&& self.capture.picker.is_none()
			&& !self.choosing_cast()
			&& !self.authorizing()
			&& !self.locked()
			&& self.focused
			&& (self.exclusive.is_none() || self.launcher.is_some())
			&& self.drag.is_none()
			&& self.pressed_buttons.is_empty()
		{
			match state {
				KeyState::Pressed if is_super && keyboard.pressed_keys().is_empty() => {
					self.super_tap = Some(code);
				}
				KeyState::Released if pending == Some(code) => self.toggle_focus(),
				_ => {}
			}
		}
		let keyboard_serial = SERIAL_COUNTER.next_serial();
		let shortcut = keyboard.input(
			self,
			code,
			state,
			keyboard_serial,
			time,
			|desktop, mods, key| {
				if desktop.selection.is_some()
					&& state == KeyState::Pressed
					&& key.modified_sym() == Keysym::Escape
				{
					desktop.cancel_switch();
					desktop.consumed.push(code);
					return FilterResult::Intercept(None);
				}
				// Consume repeats and the matching release even after modifier release.
				if desktop.consumed.contains(&code) {
					if state == KeyState::Released {
						desktop.consumed.retain(|key| *key != code);
					}
					return FilterResult::Intercept(None);
				}
				if standalone
					&& state == KeyState::Pressed
					&& mods.logo
					&& !mods.alt
					&& !mods.ctrl
					&& !mods.shift
					&& key.raw_latin_sym_or_raw_current_sym() == Some(Keysym::l)
				{
					desktop.consumed.push(code);
					return FilterResult::Intercept(Some(Shortcut::Lock));
				}
				if desktop.locked() {
					#[cfg(feature = "standalone")]
					if state == KeyState::Pressed
						&& let Some(activate) = desktop.lock_button_key(
							key.modified_sym(),
							!mods.alt && !mods.ctrl && !mods.logo,
						) {
						desktop.consumed.push(code);
						return FilterResult::Intercept(
							activate.then_some(Shortcut::SuspendLocked),
						);
					}
					return FilterResult::Forward;
				}
				#[cfg(feature = "standalone")]
				if desktop.authorizing() {
					if state == KeyState::Released {
						// Only keys held before the prompt can get here. With no
						// client focused, clear Smithay's forwarded key state.
						return FilterResult::Forward;
					}
					desktop.consumed.push(code);
					let action = if mods.logo
						&& !mods.alt
						&& !mods.ctrl
						&& !mods.shift
						&& key.modified_sym() == Keysym::space
					{
						Shortcut::SwitchLayout
					} else {
						Shortcut::Authorize(
							key.modified_sym(),
							mods.ctrl && !mods.alt && !mods.logo && !mods.shift,
							!mods.ctrl && !mods.alt && !mods.logo,
						)
					};
					return FilterResult::Intercept(Some(action));
				}
				if state == KeyState::Pressed {
					let key = key.modified_sym();
					#[cfg(feature = "standalone")]
					if desktop.choosing_cast() {
						desktop.consumed.push(code);
						return FilterResult::Intercept(Some(Shortcut::Cast(
							key,
							mods.ctrl && !mods.alt && !mods.logo && !mods.shift,
						)));
					}
					if desktop.capture.picker.is_some() {
						desktop.consumed.push(code);
						return FilterResult::Intercept(Some(Shortcut::Picker(key, mods.shift)));
					}
					// XKB maps the physical Print key to Sys_Req on some layouts.
					if !mods.ctrl
						&& !mods.alt
						&& !mods.logo
						&& (key == Keysym::Print || code == Keycode::new(107))
					{
						desktop.consumed.push(code);
						return FilterResult::Intercept(Some(Shortcut::Screenshot(mods.shift)));
					}
				}
				if !standalone
					&& desktop.focus_mode.is_some()
					&& code == Keycode::new(73)
					&& state == KeyState::Pressed
					&& !mods.ctrl
					&& !mods.alt
					&& !mods.logo
					&& !mods.shift
				{
					desktop.consumed.push(code);
					if desktop.exclusive.is_none() && desktop.focused && desktop.drag.is_none() {
						desktop.launch_focus = true;
					}
					return FilterResult::Intercept(None);
				}
				if state == KeyState::Pressed && mods.logo && !mods.alt && !mods.ctrl && !mods.shift
				{
					let action = match key.raw_latin_sym_or_raw_current_sym() {
						Some(Keysym::space) => Shortcut::SwitchLayout,
						Some(Keysym::d) if desktop.exclusive.is_none() => Shortcut::ShowDesktop,
						_ => return FilterResult::Forward,
					};
					desktop.consumed.push(code);
					return FilterResult::Intercept(Some(action));
				}
				if state == KeyState::Pressed && mods.alt && !mods.ctrl && !mods.logo {
					let action = match key.modified_sym() {
						Keysym::F4 if !mods.shift => Shortcut::Close,
						_ if desktop.exclusive.is_some() => return FilterResult::Forward,
						Keysym::Tab | Keysym::ISO_Left_Tab => Shortcut::Cycle(mods.shift),
						Keysym::Left if mods.shift => Shortcut::Move(false),
						Keysym::Right if mods.shift => Shortcut::Move(true),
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
		if shortcut.is_none() {
			self.popups.record_input(
				keyboard_serial,
				keyboard.current_focus(),
				state == KeyState::Pressed,
			);
		}
		// Smithay first forwards the matching Alt release to its original recipient.
		if self.selection.is_some() && state == KeyState::Released && !keyboard.modifier_state().alt
		{
			self.finish_switch();
		}
		let Some(Some(action)) = shortcut else { return };
		if !matches!(action, Shortcut::Cycle(_)) {
			self.cancel_switch();
		}
		if !self.focused || (self.drag.is_some() && !matches!(action, Shortcut::Lock)) {
			return;
		}
		let active = self
			.front_to_back()
			.next()
			.map(|w| (w.id, w.surface.clone(), w.placement));
		match action {
			#[cfg(feature = "standalone")]
			Shortcut::Cast(key, ctrl) => self.cast_key(key, ctrl),
			#[cfg(feature = "standalone")]
			Shortcut::Authorize(key, ctrl, plain) => self.auth_key(key, ctrl, plain),
			Shortcut::Lock => self.request_lock(),
			#[cfg(feature = "standalone")]
			Shortcut::SuspendLocked => self.suspend_from_lock(),
			Shortcut::Screenshot(interactive) => self.start_capture(interactive),
			Shortcut::Picker(key, shift) => self.capture_key(key, shift),
			Shortcut::SwitchLayout => self.switch_layout(),
			Shortcut::ShowDesktop => {
				// An implicit grab keeps sending motion to the pressed surface.
				if !self.seat.get_pointer().unwrap().is_grabbed() && !keyboard.is_grabbed() {
					self.showing_desktop = !self.showing_desktop;
					self.layout();
				}
			}
			Shortcut::Cycle(reverse) => self.switch(reverse),
			Shortcut::Move(right) => {
				let Some(window) = self.front_to_back().next() else {
					return;
				};
				let Some(index) = self
					.screens
					.iter()
					.position(|s| Some(s.id) == window.output)
				else {
					return;
				};
				if let Some(next) = index
					.checked_add_signed(if right { 1 } else { -1 })
					.and_then(|i| self.screens.get(i))
				{
					let _ = self.manual(Action::MoveWindowToOutput {
						window: window.id,
						output: next.id,
					});
				}
			}
			Shortcut::Restore => {
				if let Some(window) = self
					.windows
					.iter()
					.rev()
					.find(|w| w.minimized)
					.map(|w| w.id)
				{
					let _ = self.manual(Action::RestoreWindow { window });
				}
			}
			Shortcut::Close => {
				if let Some((_, surface, _)) = active
					&& self.exclusive.is_none()
					&& !keyboard.is_grabbed()
					&& keyboard.current_focus().as_ref() == Some(surface.wl_surface())
				{
					surface.send_close();
				}
			}
			Shortcut::Minimize => {
				if let Some((window, _, _)) = active {
					let _ = self.manual(Action::MinimizeWindow { window });
				}
			}
			Shortcut::Maximize => {
				if let Some((window, _, placement)) = active {
					let _ = self.manual(if placement == Placement::Floating {
						Action::MaximizeWindow { window }
					} else {
						Action::RestoreWindow { window }
					});
				}
			}
		}
	}

	pub fn pointer_motion(&mut self, mut location: Point<f64, Logical>, time: u32) {
		if self.size.is_empty() {
			return;
		}
		location.x = location.x.clamp(0., f64::from(self.size.w - 1));
		let Some(screen) = self.screen_at((location.x, 0.).into()) else {
			return;
		};
		location.y = location.y.clamp(0., f64::from(screen.rect.size.h - 1));
		self.motion(location, time);
	}

	pub(super) fn axis(&mut self, frame: AxisFrame) {
		if self.capture.picker.is_some() || self.choosing_cast() || self.authorizing() {
			return;
		}
		self.super_tap = None;
		let pointer = self.seat.get_pointer().unwrap();
		pointer.axis(self, frame);
		pointer.frame(self);
	}

	pub fn input<B: InputBackend>(&mut self, event: InputEvent<B>) {
		let pointer = self.seat.get_pointer().unwrap();
		match event {
			InputEvent::DeviceRemoved { .. } => {
				#[cfg(feature = "standalone")]
				self.reset_lock_button();
				self.cancel_capture();
				self.super_tap = None;
				self.cancel_switch();
			}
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
			InputEvent::PointerAxis { event } if !self.locked() => {
				let mut frame = AxisFrame::new(event.time_msec()).source(event.source());
				for axis in [Axis::Horizontal, Axis::Vertical] {
					frame = scroll_axis(frame, axis, event.amount(axis), event.amount_v120(axis))
						.relative_direction(axis, event.relative_direction(axis));
				}
				self.axis(frame);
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
	fn focus_changed(&mut self, seat: &Seat<Self>, focus: Option<&WlSurface>) {
		self.popups.clear_input();
		let owner = focus.filter(|_| !self.locked()).and_then(Resource::client);
		set_data_device_focus(&self.clients, seat, owner);
	}
	#[cfg(feature = "standalone")]
	fn led_state_changed(&mut self, _: &Seat<Self>, state: smithay::input::keyboard::LedState) {
		let leds = state.into();
		for update in self.keyboard_leds.values_mut() {
			update(leds);
		}
	}
	fn cursor_image(&mut self, _: &Seat<Self>, image: CursorImageStatus) {
		// A repeated set_cursor on the same surface can change just its hotspot.
		self.cursor = image;
		self.redraw = true;
	}
}
impl SelectionHandler for Desktop {
	// Outstanding Wayland offers must not keep old screenshots alive.
	type SelectionUserData = std::sync::Weak<Vec<u8>>;

	fn send_selection(
		&mut self,
		target: SelectionTarget,
		mime: String,
		fd: std::os::fd::OwnedFd,
		_seat: Seat<Self>,
		data: &Self::SelectionUserData,
	) {
		if target == SelectionTarget::Clipboard
			&& mime == "image/png"
			&& !self.locked()
			&& self.focused
			&& let Some(png) = data.upgrade()
			&& self
				.capture
				.png
				.as_ref()
				.is_some_and(|active| std::sync::Arc::ptr_eq(active, &png))
		{
			self.capture.send_png(fd, png);
		}
	}

	fn new_selection(
		&mut self,
		target: SelectionTarget,
		source: Option<SelectionSource>,
		seat: Seat<Self>,
	) {
		if target == SelectionTarget::Clipboard {
			self.capture.png = None;
			self.redraw |= self.capture.dismiss_notice();
			self.capture.superseded();
			// Smithay only accepts wl_data_device.set_selection from the focused client.
			self.clipboard_owner = source.and_then(|_| {
				seat.get_keyboard()?
					.current_focus()?
					.client()
					.map(|client| client.id())
			});
		}
	}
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
