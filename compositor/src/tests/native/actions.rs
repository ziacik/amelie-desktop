use super::*;
use amelie_actions::{Grants, Side, unique_output, unique_window};

fn agent() -> Dispatcher {
	let mut agent = Dispatcher::default();
	agent.set_grants(Grants {
		discover: true,
		titles: true,
		mutate: true,
	});
	agent
}

fn expiry() -> Instant {
	Instant::now() + Duration::from_secs(60)
}

#[test]
fn manual_and_approved_actions_agree_on_focus_output_and_configured_bounds() {
	for manual in [true, false] {
		let mut display = Display::new().unwrap();
		let mut d = new_desktop(display.handle()).unwrap();
		d.configure_nested((1920, 600).into(), 2);
		let (q, mut sync) = connect(&mut display);
		let mut c = Client::default();
		sync(&mut d, &mut c);
		let editor = open(&mut d, &mut c, &q, &mut sync, None, (720, 450));
		let other = open(&mut d, &mut c, &q, &mut sync, None, (600, 400));
		editor.top.set_app_id("org.test.Editor".into());
		editor.top.set_title("Notes".into());
		other.top.set_title("Notes".into());
		sync(&mut d, &mut c);
		let mut agent = agent();
		let Outcome::Windows(windows) = agent
			.agent(Action::ListWindows, None, |a| d.execute(a))
			.unwrap()
		else {
			panic!()
		};
		assert_eq!(
			unique_window(&windows, "Notes"),
			Err(ActionError::AmbiguousName)
		);
		assert_eq!(windows[1].app_id.as_deref(), Some("org.test.Editor"));
		let window = windows[1].id;
		assert_eq!(window, editor.id);
		let Outcome::Outputs(outputs) = agent
			.agent(Action::ListOutputs, None, |a| d.execute(a))
			.unwrap()
		else {
			panic!()
		};
		assert_eq!(windows[1].output, outputs[0].id);
		let output = unique_output(&outputs, "Virtual-2").unwrap();
		let mut run = |d: &mut Desktop, action: Action| {
			if manual {
				return d.manual(action);
			}
			let approval = agent.approve(action.clone(), expiry()).unwrap();
			agent.agent(action, Some(&approval), |a| d.execute(a))
		};
		assert!(
			run(&mut d, Action::ActivateWindow { window }).unwrap()
				== Outcome::Activated {
					window,
					raised: true
				}
		);
		sync(&mut d, &mut c);
		assert_eq!(c.keyboard.as_ref(), Some(&editor.root));
		assert!(
			run(&mut d, Action::MoveWindowToOutput { window, output }).unwrap()
				== Outcome::Moved { window, output }
		);
		assert_eq!(scene(&d, 0), [other.id]);
		assert_eq!(scene(&d, 1), [window]);

		let map = buffer_mapper(&c, &q);
		for (action, outcome, width, x, state) in [
			(
				Action::MaximizeWindow { window },
				Outcome::Maximized { window },
				960,
				960,
				State::Maximized,
			),
			(
				Action::SnapWindow {
					window,
					side: Side::Left,
				},
				Outcome::Snapped {
					window,
					side: Side::Left,
				},
				480,
				960,
				State::TiledLeft,
			),
			(
				Action::SnapWindow {
					window,
					side: Side::Right,
				},
				Outcome::Snapped {
					window,
					side: Side::Right,
				},
				480,
				1440,
				State::TiledRight,
			),
		] {
			assert!(run(&mut d, action).unwrap() == outcome);
			sync(&mut d, &mut c);
			assert_eq!(c.size, (width, 600));
			map(&editor.root, &editor.xdg, width, 600);
			sync(&mut d, &mut c);
			let w = d.windows.last().unwrap();
			assert!(w.surface.current_state().states.contains(state));
			assert_eq!(d.origin(w), (x - 8, -8).into());
		}

		assert!(
			run(&mut d, Action::MinimizeWindow { window }).unwrap()
				== Outcome::Minimized { window }
		);
		sync(&mut d, &mut c);
		assert_eq!(c.keyboard.as_ref(), Some(&other.root));
		assert!(scene(&d, 1).is_empty());
		assert_eq!(
			run(&mut d, Action::MaximizeWindow { window }).err(),
			Some(ActionError::Minimized)
		);
		assert!(
			run(&mut d, Action::RestoreWindow { window }).unwrap() == Outcome::Restored { window }
		);
		sync(&mut d, &mut c);
		assert_eq!(c.keyboard.as_ref(), Some(&editor.root));
		assert_eq!(d.origin(d.windows.last().unwrap()), (1432, -8).into());
		assert!(
			run(&mut d, Action::RestoreWindow { window }).unwrap() == Outcome::Restored { window }
		);
		sync(&mut d, &mut c);
		assert_eq!(c.size, (720, 450));
		assert_eq!(d.origin(d.windows.last().unwrap()), (952, -8).into());
	}
}

#[test]
fn approved_actions_cannot_follow_a_reconnected_display_or_a_replacement_window() {
	let mut display = Display::new().unwrap();
	let mut d = new_desktop(display.handle()).unwrap();
	d.configure_nested((1920, 600).into(), 2);
	let (q, mut sync) = connect(&mut display);
	let mut c = Client::default();
	sync(&mut d, &mut c);
	let original = open(&mut d, &mut c, &q, &mut sync, None, (600, 400));
	let window = original.id;
	let mut agent = agent();
	let output = d.screens[1].id;
	let action = Action::MoveWindowToOutput { window, output };
	let approval = agent.approve(action.clone(), expiry()).unwrap();
	d.configure_nested((960, 600).into(), 1);
	d.configure_nested((1920, 600).into(), 2);
	assert_ne!(d.screens[1].id, output);
	assert_eq!(
		agent
			.agent(action.clone(), Some(&approval), |a| d.execute(a))
			.err(),
		Some(ActionError::StaleOutput)
	);
	assert_eq!(
		agent.agent(action, Some(&approval), |a| d.execute(a)).err(),
		Some(ActionError::Denied)
	);
	assert_eq!(scene(&d, 0), [window]);
	assert!(scene(&d, 1).is_empty());

	let snap = Action::SnapWindow {
		window,
		side: Side::Right,
	};
	let expired = agent.approve(snap.clone(), Instant::now()).unwrap();
	assert_eq!(
		agent
			.agent(snap.clone(), Some(&expired), |a| d.execute(a))
			.err(),
		Some(ActionError::TimedOut)
	);
	let approval = agent.approve(snap.clone(), expiry()).unwrap();
	original.close();
	sync(&mut d, &mut c);
	let replacement = open(&mut d, &mut c, &q, &mut sync, None, (600, 400));
	assert_ne!(window, replacement.id);
	assert_eq!(
		agent
			.agent(snap.clone(), Some(&approval), |a| d.execute(a))
			.err(),
		Some(ActionError::StaleWindow)
	);
	assert_eq!(d.manual(snap).err(), Some(ActionError::StaleWindow));
	assert_eq!(d.windows[0].placement, geometry::Placement::Floating);
	assert_eq!(c.keyboard.as_ref(), Some(&replacement.root));
}
