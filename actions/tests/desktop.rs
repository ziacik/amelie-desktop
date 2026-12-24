use amelie_actions::{
	Action, ActionError, Outcome, OutputId, SessionIds, Window, WindowId, unique_window,
};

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
		let result = Action::from_parts(name, w, o).and_then(|action| desktop.run(action));
		assert_eq!(result.err(), Some(error));
		assert!(desktop == before);
	}
}

#[test]
fn duplicate_names_require_explicit_selection_and_only_that_window_changes() {
	let mut desktop = Desktop::new(&mut SessionIds::new(1));
	let list = Action::from_parts("ListWindows", None, None).unwrap();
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
	let activate = Action::from_parts("ActivateWindow", Some(window), None).unwrap();
	for raised in [true, false] {
		assert!(desktop.run(activate).unwrap() == Outcome::Activated { window, raised });
		assert_eq!(desktop.active, window);
		assert_eq!(desktop.windows.last().unwrap().id, window);
	}
	let output = desktop.outputs[1];
	let action = Action::from_parts("MoveWindowToOutput", Some(window), Some(output)).unwrap();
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
