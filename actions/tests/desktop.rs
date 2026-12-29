use amelie_actions::{
	Action, ActionError, Dispatcher, Grants, Outcome, OutputId, SessionIds, Window, WindowId,
	unique_window,
};
use std::time::{Duration, Instant};

#[derive(Clone, PartialEq)]
struct Desktop {
	// Bottom to top.
	windows: Vec<Window>,
	active: WindowId,
	outputs: Vec<OutputId>,
}

impl Desktop {
	fn new(ids: &mut SessionIds) -> Self {
		let outputs = vec![ids.output(), ids.output()];
		let windows: Vec<_> = ["Editor", "Editor", "Browser"]
			.into_iter()
			.map(|title| Window {
				id: ids.window(),
				output: outputs[0],
				app_id: None,
				title: Some(title.into()),
			})
			.collect();
		Self {
			active: windows[2].id,
			windows,
			outputs,
		}
	}

	fn index(&self, id: WindowId) -> Result<usize, ActionError> {
		self.windows
			.iter()
			.position(|w| w.id == id)
			.ok_or(ActionError::StaleWindow)
	}

	fn run(&mut self, action: Action) -> Result<Outcome, ActionError> {
		match action {
			Action::ListWindows => Ok(Outcome::Windows(self.windows.clone())),
			Action::ActivateWindow { window } => {
				let index = self.index(window)?;
				let raised = index + 1 != self.windows.len();
				let target = self.windows.remove(index);
				self.active = target.id;
				self.windows.push(target);
				Ok(Outcome::Activated {
					window: self.active,
					raised,
				})
			}
			Action::MoveWindowToOutput { window, output } => {
				let index = self.index(window)?;
				if !self.outputs.contains(&output) {
					return Err(ActionError::StaleOutput);
				}
				self.windows[index].output = output;
				Ok(Outcome::Moved { window, output })
			}
			_ => Err(ActionError::UnknownAction),
		}
	}
}

#[test]
fn rejects_unknown_or_malformed_proposals_before_execution() {
	let mut desktop = Desktop::new(&mut SessionIds::new(1));
	let before = desktop.clone();
	let window = Some(desktop.active);
	let output = Some(desktop.outputs[1]);
	for (name, w, o, error) in [
		("CloseWindow", window, None, ActionError::UnknownAction),
		("ListWindows", window, None, ActionError::InvalidTargets),
		("ActivateWindow", None, None, ActionError::InvalidTargets),
		(
			"ActivateWindow",
			window,
			output,
			ActionError::InvalidTargets,
		),
		(
			"MoveWindowToOutput",
			window,
			None,
			ActionError::InvalidTargets,
		),
	] {
		let result = Action::from_parts(name, w, o, None).and_then(|action| desktop.run(action));
		assert_eq!(result.err(), Some(error));
		assert!(desktop == before);
	}
}

#[test]
fn duplicate_names_require_explicit_selection_and_only_that_window_changes() {
	let mut desktop = Desktop::new(&mut SessionIds::new(1));
	let list = Action::from_parts("ListWindows", None, None, None).unwrap();
	let Outcome::Windows(snapshot) = desktop.run(list).unwrap() else {
		panic!()
	};
	assert_eq!(
		unique_window(&snapshot, "Editor"),
		Err(ActionError::AmbiguousName)
	);
	assert_eq!(unique_window(&snapshot, "Browser"), Ok(desktop.active));
	assert_eq!(
		unique_window(&snapshot, "Missing"),
		Err(ActionError::NoMatch)
	);

	let window = snapshot[1].id;
	let activate = Action::from_parts("ActivateWindow", Some(window), None, None).unwrap();
	for raised in [true, false] {
		assert!(desktop.run(activate.clone()).unwrap() == Outcome::Activated { window, raised });
		assert_eq!(desktop.active, window);
		assert_eq!(desktop.windows.last().unwrap().id, window);
	}
	let output = desktop.outputs[1];
	let action =
		Action::from_parts("MoveWindowToOutput", Some(window), Some(output), None).unwrap();
	assert!(desktop.run(action).unwrap() == Outcome::Moved { window, output });
	assert_eq!(desktop.windows.last().unwrap().output, output);
	assert!(desktop.windows[0] == snapshot[0]);
}

#[test]
fn replacement_and_previous_session_ids_never_retarget_an_action() {
	let mut ids = SessionIds::new(1);
	let mut desktop = Desktop::new(&mut ids);
	let closed = desktop.windows[0].id;
	desktop.windows[0].id = ids.window();
	let unplugged = desktop.outputs[1];
	desktop.outputs[1] = ids.output();
	let previous = Desktop::new(&mut SessionIds::new(2));
	let before = desktop.clone();
	for window in [closed, previous.active] {
		let output = desktop.outputs[1];
		for action in [
			Action::ActivateWindow { window },
			Action::MoveWindowToOutput { window, output },
		] {
			assert_eq!(desktop.run(action).err(), Some(ActionError::StaleWindow));
		}
	}
	for output in [unplugged, previous.outputs[1]] {
		let action = Action::MoveWindowToOutput {
			window: desktop.active,
			output,
		};
		assert_eq!(desktop.run(action).err(), Some(ActionError::StaleOutput));
	}
	assert!(desktop == before);
}

fn expiry() -> Instant {
	Instant::now() + Duration::from_secs(60)
}

#[test]
fn discovery_and_titles_require_separate_grants() {
	let mut desktop = Desktop::new(&mut SessionIds::new(1));
	let mut dispatcher = Dispatcher::default();
	for (discover, titles) in [(false, false), (false, true), (true, false), (true, true)] {
		dispatcher.set_grants(Grants {
			discover,
			titles,
			mutate: false,
		});
		let mut calls = 0;
		let result = dispatcher.agent(Action::ListWindows, None, |action| {
			calls += 1;
			desktop.run(action)
		});
		assert_eq!(calls, usize::from(discover));
		if !discover {
			assert_eq!(result.err(), Some(ActionError::Denied));
			continue;
		}
		let Outcome::Windows(windows) = result.unwrap() else {
			panic!()
		};
		assert_eq!(windows.len(), desktop.windows.len());
		assert_eq!(windows[0].title.as_deref(), titles.then_some("Editor"));
		assert!(windows.iter().all(|w| w.title.is_some() == titles));
		assert!(!format!("{windows:?}").contains("Editor"));
	}
}

#[test]
fn approval_is_bound_to_the_caller_operation_and_both_targets() {
	let mut desktop = Desktop::new(&mut SessionIds::new(1));
	let window = desktop.windows[0].id;
	let output = desktop.outputs[1];
	let action = Action::MoveWindowToOutput { window, output };
	let mut dispatcher = Dispatcher::default();
	assert_eq!(
		dispatcher.approve(action.clone(), expiry()).err(),
		Some(ActionError::Denied)
	);
	let grants = Grants {
		mutate: true,
		..Grants::default()
	};
	dispatcher.set_grants(grants);
	let approval = dispatcher.approve(action.clone(), expiry()).unwrap();
	let mut other = Dispatcher::default();
	other.set_grants(grants);
	let _other_approval = other.approve(action.clone(), expiry()).unwrap();
	assert_eq!(
		other
			.agent(action.clone(), Some(&approval), |_| unreachable!())
			.err(),
		Some(ActionError::Denied)
	);
	assert_eq!(
		dispatcher
			.agent(action.clone(), None, |_| unreachable!())
			.err(),
		Some(ActionError::Denied)
	);
	for changed in [
		Action::ActivateWindow { window },
		Action::MoveWindowToOutput {
			window: desktop.windows[1].id,
			output,
		},
		Action::MoveWindowToOutput {
			window,
			output: desktop.outputs[0],
		},
	] {
		assert_eq!(
			dispatcher
				.agent(changed, Some(&approval), |_| unreachable!())
				.err(),
			Some(ActionError::Denied)
		);
	}
	assert!(matches!(
		dispatcher.agent(action.clone(), Some(&approval), |a| desktop.run(a)),
		Ok(Outcome::Moved { .. })
	));
	assert_eq!(desktop.windows[0].output, output);
	assert_eq!(
		dispatcher
			.agent(action.clone(), Some(&approval), |_| unreachable!())
			.err(),
		Some(ActionError::Denied)
	);
}

#[test]
fn expired_revoked_cancelled_and_locked_approvals_cannot_run() {
	let mut desktop = Desktop::new(&mut SessionIds::new(1));
	let action = Action::ActivateWindow {
		window: desktop.windows[0].id,
	};
	let mut dispatcher = Dispatcher::default();
	let grants = Grants {
		mutate: true,
		..Grants::default()
	};
	dispatcher.set_grants(grants);
	let expired = dispatcher.approve(action.clone(), Instant::now()).unwrap();
	assert_eq!(
		dispatcher
			.agent(action.clone(), Some(&expired), |_| unreachable!())
			.err(),
		Some(ActionError::TimedOut)
	);
	let assert_denied = |dispatcher: &mut Dispatcher, old: &amelie_actions::Approval| {
		assert_eq!(
			dispatcher
				.agent(action.clone(), Some(old), |_| unreachable!())
				.err(),
			Some(ActionError::Denied)
		);
	};
	let revoked = dispatcher.approve(action.clone(), expiry()).unwrap();
	dispatcher.set_grants(Grants::default());
	dispatcher.set_grants(grants);
	assert_denied(&mut dispatcher, &revoked);
	let cancelled = dispatcher.approve(action.clone(), expiry()).unwrap();
	dispatcher.cancel();
	assert_denied(&mut dispatcher, &cancelled);
	let locked = dispatcher.approve(action.clone(), expiry()).unwrap();
	dispatcher.set_locked(true);
	assert_eq!(
		dispatcher.manual(action.clone(), |_| unreachable!()).err(),
		Some(ActionError::Denied)
	);
	dispatcher.set_locked(false);
	assert_denied(&mut dispatcher, &locked);
	let fresh = dispatcher.approve(action.clone(), expiry()).unwrap();
	desktop.windows.remove(0);
	assert_eq!(
		dispatcher
			.agent(action.clone(), Some(&fresh), |a| desktop.run(a))
			.err(),
		Some(ActionError::StaleWindow)
	);
	assert_eq!(
		dispatcher
			.agent(action.clone(), Some(&fresh), |_| unreachable!())
			.err(),
		Some(ActionError::Denied)
	);
	dispatcher.set_grants(Grants::default());
	assert!(
		dispatcher
			.manual(Action::ListWindows, |a| desktop.run(a))
			.is_ok()
	);
}

fn moves(desktop: &Desktop) -> Vec<Action> {
	desktop
		.windows
		.iter()
		.map(|w| Action::MoveWindowToOutput {
			window: w.id,
			output: desktop.outputs[1],
		})
		.collect()
}

fn allow_mutations(dispatcher: &mut Dispatcher) {
	dispatcher.set_grants(Grants {
		mutate: true,
		..Grants::default()
	});
}

#[test]
fn the_reviewed_order_and_membership_are_frozen_until_finished() {
	let mut ids = SessionIds::new(1);
	let mut desktop = Desktop::new(&mut ids);
	let mut dispatcher = Dispatcher::default();
	allow_mutations(&mut dispatcher);
	let actions = moves(&desktop);
	let mut plan = dispatcher
		.approve_sequence(actions.clone(), expiry())
		.unwrap();
	let mut extra = desktop.windows[0].clone();
	extra.id = ids.window();
	desktop.windows.insert(0, extra.clone());
	let mut executed = vec![];
	for i in 1..=actions.len() {
		let done = plan
			.advance(&mut dispatcher, |action| {
				executed.push(action.clone());
				desktop.run(action)
			})
			.unwrap();
		assert_eq!(done, i == actions.len());
		assert_eq!(executed, actions[..i]);
	}
	assert_eq!(desktop.windows[0], extra);
	assert_eq!(
		plan.advance(&mut dispatcher, |_| unreachable!()),
		Err(ActionError::Cancelled)
	);
}

#[test]
fn closed_target_disconnected_output_or_revocation_stops_without_retry() {
	for failure in [
		ActionError::StaleWindow,
		ActionError::StaleOutput,
		ActionError::Denied,
		ActionError::Cancelled,
		ActionError::Unconfirmed,
	] {
		let mut ids = SessionIds::new(1);
		let mut desktop = Desktop::new(&mut ids);
		let mut dispatcher = Dispatcher::default();
		allow_mutations(&mut dispatcher);
		let mut plan = dispatcher
			.approve_sequence(moves(&desktop), expiry())
			.unwrap();
		assert_eq!(plan.advance(&mut dispatcher, |a| desktop.run(a)), Ok(false));
		match failure {
			ActionError::StaleWindow => desktop.windows[1].id = ids.window(),
			ActionError::StaleOutput => desktop.outputs[1] = ids.output(),
			ActionError::Denied => {
				dispatcher.set_locked(true);
				dispatcher.set_locked(false);
			}
			ActionError::Cancelled => dispatcher.cancel(),
			_ => {}
		}
		let before = desktop.clone();
		let result = plan.advance(&mut dispatcher, |a| {
			if failure == ActionError::Unconfirmed {
				Err(failure)
			} else {
				desktop.run(a)
			}
		});
		let expected = if failure == ActionError::Cancelled {
			ActionError::Denied
		} else {
			failure
		};
		assert_eq!(result, Err(expected));
		assert_eq!(
			plan.advance(&mut dispatcher, |_| unreachable!()),
			Err(ActionError::Cancelled)
		);
		assert!(desktop == before);
	}
}

#[test]
fn old_sequence_cannot_consume_replacement_or_survive_permission_changes() {
	let mut desktop = Desktop::new(&mut SessionIds::new(1));
	let mut dispatcher = Dispatcher::default();
	assert!(
		dispatcher
			.approve_sequence(moves(&desktop), expiry())
			.is_err()
	);
	allow_mutations(&mut dispatcher);
	assert!(dispatcher.approve_sequence(vec![], expiry()).is_err());
	assert!(
		dispatcher
			.approve_sequence(
				vec![moves(&desktop)[0].clone(), Action::ListWindows],
				expiry()
			)
			.is_err()
	);
	let mut old = dispatcher
		.approve_sequence(moves(&desktop), expiry())
		.unwrap();
	let mut new = dispatcher
		.approve_sequence(moves(&desktop), expiry())
		.unwrap();
	assert_eq!(
		old.advance(&mut dispatcher, |_| unreachable!()),
		Err(ActionError::Denied)
	);
	assert_eq!(new.advance(&mut dispatcher, |a| desktop.run(a)), Ok(false));
	dispatcher.set_grants(Grants::default());
	allow_mutations(&mut dispatcher);
	assert_eq!(
		new.advance(&mut dispatcher, |_| unreachable!()),
		Err(ActionError::Denied)
	);
	let mut expired = dispatcher
		.approve_sequence(moves(&desktop), Instant::now())
		.unwrap();
	assert_eq!(
		expired.advance(&mut dispatcher, |_| unreachable!()),
		Err(ActionError::TimedOut)
	);
}
