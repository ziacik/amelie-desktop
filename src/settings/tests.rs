use super::*;

fn endpoint(id: u32) -> Endpoint {
	Endpoint {
		id,
		serial: 100 + u64::from(id),
	}
}

fn devices(current: u32) -> Devices {
	Devices {
		items: (1..=6)
			.map(|id| sound::Device {
				key: endpoint(id),
				label: format!("USB {id}"),
			})
			.collect(),
		current: Some(endpoint(current)),
		level: Some(Level {
			percent: 60,
			muted: false,
		}),
	}
}

fn state(current: u32) -> Settings {
	let mut s = Settings::new(Motion::Reduced);
	let _ = s.update(Message::Sampled(
		Direction::Output,
		Some(devices(current)),
		true,
	));
	s
}

#[test]
fn batched_navigation_does_not_change_the_default_and_scrolls_the_focused_row_into_view() {
	let mut s = state(6);
	assert!(s.scroll > 0.);
	assert_eq!(s.focus, Target::Page(Direction::Output));
	let _ = s.update(Message::Tab(false));
	let _ = s.update(Message::Key(Named::ArrowDown, false));
	assert_eq!(s.focus, Target::Device(endpoint(1)));
	assert_eq!(s.scroll, 0.);
	assert_eq!(s.devices.as_ref().unwrap().current, Some(endpoint(6)));
	assert!(s.writing.is_none());
	let _ = s.update(Message::Key(Named::Enter, true));
	assert!(s.writing.is_none());
	let _ = s.update(Message::Key(Named::Enter, false));
	assert_eq!(
		s.writing,
		Some(Request {
			target: endpoint(1),
			change: Change::Select
		})
	);
}

#[test]
fn rapid_steps_coalesce_but_do_not_swallow_mute_or_follow_a_new_default() {
	let mut s = state(1);
	let _ = s.update(Message::Focus(Target::Volume));
	for n in 0..10 {
		let _ = s.update(Message::Key(Named::ArrowRight, n != 0));
	}
	let _ = s.update(Message::Tab(false));
	let _ = s.update(Message::Key(Named::Space, false));
	assert_eq!(s.writing.unwrap().change, Change::Volume(61));
	assert_eq!(s.pending.len(), 2);
	assert_eq!(s.pending[0].change, Change::Volume(70));
	assert_eq!(s.pending[1].change, Change::Mute(true));
	let _ = s.update(Message::Sampled(Direction::Output, Some(devices(2)), false));
	assert!(s.pending.is_empty() && s.writing.is_none() && s.failed);
	assert_eq!(s.devices.as_ref().unwrap().current, Some(endpoint(2)));
	assert!(!s.accepts(Request {
		target: endpoint(1),
		change: Change::Mute(true)
	}));
}

#[test]
fn unavailable_devices_cancel_stale_focus_and_recover_without_writing() {
	let mut s = state(1);
	let _ = s.update(Message::Tab(false));
	let _ = s.update(Message::Sampled(
		Direction::Output,
		Some(Devices::default()),
		true,
	));
	assert_eq!(s.focus, Target::Page(Direction::Output));
	assert_eq!(s.tab(false), Target::Retry);
	let _ = s.update(Message::Sampled(Direction::Output, None, true));
	let _ = s.update(Message::Tab(false));
	assert_eq!(s.focus, Target::Retry);
	let _ = s.update(Message::Sampled(Direction::Output, Some(devices(4)), true));
	assert_eq!(s.tab(false), Target::Device(endpoint(4)));
	assert_eq!(s.tab(true), Target::Close);
	assert!(!s.busy && !s.retry());
}

#[test]
fn switching_pages_never_carries_over_a_pending_write_or_a_late_result() {
	let mut s = state(1);
	let _ = s.update(Message::Focus(Target::Volume));
	let _ = s.update(Message::Key(Named::Home, false));
	let _ = s.update(Message::Key(Named::End, false));
	let _ = s.update(Message::Page(Direction::Input));
	assert!(s.devices.is_none() && s.pending.is_empty());
	let _ = s.update(Message::Sampled(Direction::Output, Some(devices(2)), true));
	assert!(s.devices.is_none() && s.writing.is_none() && s.busy);
	let _ = s.update(Message::Sampled(Direction::Input, Some(devices(3)), true));
	assert_eq!(s.tab(false), Target::Device(endpoint(3)));
}

#[test]
#[ignore = "render the Settings examples alone"]
fn render_examples() -> Result<(), Box<dyn Error>> {
	theme::load_fonts();
	let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("target/audio-examples");
	std::fs::create_dir_all(&root)?;
	for scale in [1, 2] {
		samples(&root, scale)?;
	}
	Ok(())
}
