//! Exercise the same InputEvent filter as the physical seat. Calling
//! Desktop::pointer_motion directly would skip the lock policy.
use crate::Desktop;
use smithay::backend::{input::*, winit::WinitVirtualDevice};

pub(super) fn absolute(d: &mut Desktop, x: f64, y: f64) {
	d.input::<Pointer>(InputEvent::PointerMotionAbsolute {
		event: Motion(x, y),
	});
}

pub(super) fn relative(d: &mut Desktop, dx: f64, dy: f64) {
	d.input::<Pointer>(InputEvent::PointerMotion {
		event: Motion(dx, dy),
	});
}

pub(super) fn button(d: &mut Desktop, code: u32, state: ButtonState) {
	d.input::<Pointer>(InputEvent::PointerButton {
		event: Click(code, state),
	});
}

struct Pointer;
struct Motion(f64, f64);
struct Click(u32, ButtonState);

impl InputBackend for Pointer {
	type Device = WinitVirtualDevice;
	type PointerMotionEvent = Motion;
	type PointerMotionAbsoluteEvent = Motion;
	type PointerButtonEvent = Click;
	type PointerAxisEvent = UnusedEvent;
	type KeyboardKeyEvent = UnusedEvent;
	type GestureSwipeBeginEvent = UnusedEvent;
	type GestureSwipeUpdateEvent = UnusedEvent;
	type GestureSwipeEndEvent = UnusedEvent;
	type GesturePinchBeginEvent = UnusedEvent;
	type GesturePinchUpdateEvent = UnusedEvent;
	type GesturePinchEndEvent = UnusedEvent;
	type GestureHoldBeginEvent = UnusedEvent;
	type GestureHoldEndEvent = UnusedEvent;
	type TouchDownEvent = UnusedEvent;
	type TouchUpEvent = UnusedEvent;
	type TouchMotionEvent = UnusedEvent;
	type TouchCancelEvent = UnusedEvent;
	type TouchFrameEvent = UnusedEvent;
	type TabletToolAxisEvent = UnusedEvent;
	type TabletToolProximityEvent = UnusedEvent;
	type TabletToolTipEvent = UnusedEvent;
	type TabletToolButtonEvent = UnusedEvent;
	type SwitchToggleEvent = UnusedEvent;
	type SpecialEvent = UnusedEvent;
}

impl Event<Pointer> for Click {
	fn time(&self) -> u64 {
		2000
	}
	fn device(&self) -> WinitVirtualDevice {
		WinitVirtualDevice
	}
}
impl PointerButtonEvent<Pointer> for Click {
	fn button_code(&self) -> u32 {
		self.0
	}
	fn state(&self) -> ButtonState {
		self.1
	}
}

impl Event<Pointer> for Motion {
	fn time(&self) -> u64 {
		1000
	}
	fn device(&self) -> WinitVirtualDevice {
		WinitVirtualDevice
	}
}
impl AbsolutePositionEvent<Pointer> for Motion {
	fn x(&self) -> f64 {
		self.0
	}
	fn y(&self) -> f64 {
		self.1
	}
	fn x_transformed(&self, _: i32) -> f64 {
		self.0
	}
	fn y_transformed(&self, _: i32) -> f64 {
		self.1
	}
}
impl PointerMotionAbsoluteEvent<Pointer> for Motion {}
impl PointerMotionEvent<Pointer> for Motion {
	fn delta_x(&self) -> f64 {
		self.0
	}
	fn delta_y(&self) -> f64 {
		self.1
	}
	fn delta_x_unaccel(&self) -> f64 {
		self.0
	}
	fn delta_y_unaccel(&self) -> f64 {
		self.1
	}
}
