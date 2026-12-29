use amelie_actions::{
	Action, ActionError, Application, DesktopId, Dispatcher, Grants, Outcome, Output, SessionIds,
	Side, unique_app, unique_output,
};
use std::time::{Duration, Instant};

#[test]
fn proposals_accept_only_typed_targets_for_the_named_operation() {
	let mut ids = SessionIds::new(1);
	let window = ids.window();
	let output = ids.output();
	let app = DesktopId::new("org.test.Editor.desktop").unwrap();
	for invalid in [
		"",
		".desktop",
		"editor",
		"editor.desktop --new",
		"/usr/bin/editor",
		"../editor.desktop",
		"foo\n.desktop",
		"--help.desktop",
	] {
		assert_eq!(DesktopId::new(invalid), Err(ActionError::InvalidTargets));
	}
	for name in [
		"Exec",
		"LaunchCommand",
		"sh -c",
		"/usr/bin/editor",
		"LaunchApp --new",
	] {
		assert_eq!(
			Action::from_parts(name, None, None, Some(app.clone())),
			Err(ActionError::UnknownAction)
		);
	}
	for (name, action) in [
		("MaximizeWindow", Action::MaximizeWindow { window }),
		("MinimizeWindow", Action::MinimizeWindow { window }),
		("RestoreWindow", Action::RestoreWindow { window }),
		(
			"SnapLeft",
			Action::SnapWindow {
				window,
				side: Side::Left,
			},
		),
		(
			"SnapRight",
			Action::SnapWindow {
				window,
				side: Side::Right,
			},
		),
	] {
		assert_eq!(
			Action::from_parts(name, Some(window), None, None),
			Ok(action)
		);
		for (w, o, a) in [
			(None, None, None),
			(Some(window), Some(output), None),
			(Some(window), None, Some(app.clone())),
		] {
			assert_eq!(
				Action::from_parts(name, w, o, a),
				Err(ActionError::InvalidTargets)
			);
		}
	}
	assert_eq!(
		Action::from_parts("LaunchApp", Some(window), None, Some(app.clone())),
		Err(ActionError::InvalidTargets)
	);
	assert_eq!(
		Action::from_parts("LaunchApp", None, None, Some(app.clone())),
		Ok(Action::LaunchApp { app })
	);
}

#[test]
fn discovery_never_grants_a_mutation_or_guesses_a_duplicate_name() {
	let mut ids = SessionIds::new(8);
	let apps = ["a.desktop", "b.desktop"].map(|id| Application {
		id: DesktopId::new(id).unwrap(),
		name: "Editor".into(),
	});
	let outputs = [ids.output(), ids.output()].map(|id| Output {
		id,
		name: "HDMI".into(),
	});
	assert_eq!(unique_app(&apps, "Editor"), Err(ActionError::AmbiguousName));
	assert_eq!(unique_app(&apps, "Unknown"), Err(ActionError::NoMatch));
	assert_eq!(
		unique_output(&outputs, "HDMI"),
		Err(ActionError::AmbiguousName)
	);
	assert_eq!(
		unique_output(&outputs, "Unknown"),
		Err(ActionError::NoMatch)
	);
	let mut dispatcher = Dispatcher::default();
	let expires = Instant::now() + Duration::from_secs(60);
	for action in [Action::ListApps, Action::ListOutputs] {
		assert_eq!(
			dispatcher.agent(action, None, |_| unreachable!()).err(),
			Some(ActionError::Denied)
		);
	}
	dispatcher.set_grants(Grants {
		discover: true,
		mutate: true,
		titles: false,
	});
	assert_eq!(
		dispatcher
			.agent(Action::ListApps, None, |_| Ok(Outcome::Windows(vec![])))
			.err(),
		Some(ActionError::Denied)
	);
	assert_eq!(
		dispatcher.approve(Action::ListOutputs, expires).err(),
		Some(ActionError::Denied)
	);
	let launch = |i: usize| Action::LaunchApp {
		app: apps[i].id.clone(),
	};
	let approval = dispatcher.approve(launch(0), expires).unwrap();
	assert_eq!(
		dispatcher
			.agent(launch(1), Some(&approval), |_| unreachable!())
			.err(),
		Some(ActionError::Denied)
	);
	let window = ids.window();
	let snap = |side| Action::SnapWindow { window, side };
	let approval = dispatcher.approve(snap(Side::Left), expires).unwrap();
	assert_eq!(
		dispatcher
			.agent(snap(Side::Right), Some(&approval), |_| unreachable!())
			.err(),
		Some(ActionError::Denied)
	);
}
