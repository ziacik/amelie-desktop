use smithay::reexports::input::{Device, TapButtonMap};

#[derive(Debug, PartialEq)]
struct Settings {
	tap: bool,
	natural: bool,
}

fn settings(touchpad: bool, fingers: u32, natural_supported: bool) -> Settings {
	Settings {
		tap: touchpad && fingers > 0,
		natural: touchpad && natural_supported,
	}
}

pub(super) fn configure(device: &mut Device) {
	// SAFETY: this device comes from our udev-backed libinput context.
	let touchpad = unsafe { device.udev_device() }.is_some_and(|dev| {
		dev.property_value("ID_INPUT_TOUCHPAD")
			.is_some_and(|v| v == "1")
	});
	let settings = settings(
		touchpad,
		device.config_tap_finger_count(),
		device.config_scroll_has_natural_scroll(),
	);
	// Each option is independent. A rejected setting must never block login.
	if settings.tap {
		let _ = device.config_tap_set_button_map(TapButtonMap::LeftRightMiddle);
		let _ = device.config_tap_set_enabled(true);
		let _ = device.config_tap_set_drag_enabled(true);
		let _ = device.config_tap_set_drag_lock_enabled(false);
	}
	if settings.natural {
		let _ = device.config_scroll_set_natural_scroll_enabled(true);
	}
}

#[test]
fn only_configure_supported_touchpad_features() {
	assert_eq!(
		settings(false, 0, true),
		Settings {
			tap: false,
			natural: false
		}
	);
	assert_eq!(
		settings(true, 3, true),
		Settings {
			tap: true,
			natural: true
		}
	);
	assert_eq!(
		settings(true, 1, false),
		Settings {
			tap: true,
			natural: false
		}
	);
	assert_eq!(
		settings(true, 0, true),
		Settings {
			tap: false,
			natural: true
		}
	);
}
