//! Expand finite layout requests into immutable, individually authorized steps.
use super::*;
use amelie_actions::{OutputId, Sequence, Window as Live};
use amelie_desktop::focus::Arrangement;
use std::collections::HashSet;

pub(in crate::focus) enum Candidate {
	Single(Action),
	Steps(Vec<(Action, OutputId)>),
}

pub(super) struct Running {
	sequence: Sequence,
	sources: std::vec::IntoIter<OutputId>,
	overlay: WlSurface,
	left: Option<(WindowId, OutputId)>,
}

impl Running {
	pub(super) fn start(
		dispatcher: &mut Dispatcher,
		steps: Vec<(Action, OutputId)>,
		expires: Instant,
		overlay: WlSurface,
	) -> Result<Self, ActionError> {
		if Instant::now() >= expires {
			return Err(ActionError::TimedOut);
		}
		let (actions, sources): (_, Vec<_>) = steps.into_iter().unzip();
		Ok(Self {
			sequence: dispatcher.approve_sequence(actions, expires)?,
			sources: sources.into_iter(),
			overlay,
			left: None,
		})
	}

	pub(super) fn advance(
		&mut self,
		dispatcher: &mut Dispatcher,
		desktop: &mut Desktop,
		overlay: &WlSurface,
	) -> Result<bool, ActionError> {
		if overlay != &self.overlay {
			return Err(ActionError::Denied);
		}
		let source = self.sources.next().ok_or(ActionError::Denied)?;
		self.sequence.advance(dispatcher, |action| {
			if let Some((window, output)) = self.left {
				let index = desktop.check_arrangement(
					&Action::SnapWindow {
						window,
						side: Side::Left,
					},
					output,
				)?;
				let partner = &desktop.windows[index];
				if partner.output != Some(output)
					|| partner.placement != crate::geometry::Placement::Left
				{
					return Err(ActionError::InvalidTargets);
				}
			}
			let outcome = desktop.arrange_reviewed(action, overlay, source)?;
			if let Outcome::Snapped {
				window,
				side: Side::Left,
			} = outcome
			{
				self.left = Some((window, source));
			}
			Ok(outcome)
		})
	}
}

struct Target {
	id: WindowId,
	output: OutputId,
	name: String,
}

struct Step {
	action: Action,
	source: OutputId,
	label: String,
}

impl Target {
	fn move_to(&self, output: OutputId, display: &str) -> Step {
		Step {
			action: Action::MoveWindowToOutput {
				window: self.id,
				output,
			},
			source: self.output,
			label: format!("Presunúť na {display} · {}", self.name),
		}
	}

	fn snap(&self, side: Side, output: OutputId, display: &str) -> Step {
		let position = match side {
			Side::Left => "vľavo",
			Side::Right => "vpravo",
		};
		Step {
			action: Action::SnapWindow {
				window: self.id,
				side,
			},
			source: output,
			label: format!("Prichytiť {position} · {display} · {}", self.name),
		}
	}
}

fn display_name(index: usize, output: &Output) -> String {
	format!("monitor {index} ({})", label(Some(output.name.clone()), 80))
}

impl Preview {
	fn targets(&self, handles: &[Handle], windows: &[Live]) -> Result<Vec<Target>, ActionError> {
		if handles.is_empty() {
			return Err(ActionError::NoMatch);
		}
		if handles.len() > u8::MAX as usize {
			return Err(ActionError::InvalidTargets);
		}
		let mut seen = HashSet::new();
		handles
			.iter()
			.map(|&h| {
				let id = self.resolve(h)?;
				if !seen.insert(id) {
					return Err(ActionError::InvalidTargets);
				}
				let window = windows
					.iter()
					.find(|w| w.id == id)
					.ok_or(ActionError::StaleWindow)?;
				Ok(Target {
					id,
					output: window.output,
					name: window_name(window, h),
				})
			})
			.collect()
	}

	pub(super) fn arrange(
		&mut self,
		desktop: &mut Desktop,
		arrangement: Arrangement,
	) -> Result<Reply, ActionError> {
		let Outcome::Windows(windows) = self
			.dispatcher
			.agent(Action::ListWindows, None, |a| desktop.execute(a))?
		else {
			return Err(ActionError::Denied);
		};
		let Outcome::Outputs(outputs) = self
			.dispatcher
			.agent(Action::ListOutputs, None, |a| desktop.execute(a))?
		else {
			return Err(ActionError::Denied);
		};

		let mut candidates = Vec::new();
		let mut choices = Vec::new();
		let mut count = 0;
		let mut offer = |steps: Vec<Step>| -> Result<(), ActionError> {
			// Bound both the private message size and the time needed inside
			// the original 60-second review deadline. Never truncate a set.
			count += steps.len();
			if steps.len() > 64 || count > 2048 || choices.len() == u8::MAX as usize {
				return Err(ActionError::InvalidTargets);
			}
			for step in &steps {
				desktop.check_arrangement(&step.action, step.source)?;
			}
			let (actions, labels) = steps
				.into_iter()
				.map(|s| ((s.action, s.source), s.label))
				.unzip();
			candidates.push(Candidate::Steps(actions));
			choices.push(labels);
			Ok(())
		};
		match arrangement {
			Arrangement::Pair { left, right } => {
				let left = self.targets(&left, &windows)?;
				let right = self.targets(&right, &windows)?;
				for a in &left {
					let (index, output) = outputs
						.iter()
						.enumerate()
						.find(|(_, o)| o.id == a.output)
						.ok_or(ActionError::StaleOutput)?;
					let display = display_name(index + 1, output);
					for b in right.iter().filter(|b| b.id != a.id) {
						let mut steps = vec![a.snap(Side::Left, a.output, &display)];
						if b.output != a.output {
							steps.push(b.move_to(a.output, &display));
						}
						steps.push(b.snap(Side::Right, a.output, &display));
						offer(steps)?;
					}
				}
			}
			Arrangement::MoveAll { groups, output } => {
				let displays = destinations(outputs, &output)?;
				for group in groups {
					let targets = self.targets(&group, &windows)?;
					for (number, output) in &displays {
						let display = display_name(*number, output);
						offer(
							targets
								.iter()
								.map(|t| t.move_to(output.id, &display))
								.collect(),
						)?;
					}
				}
			}
		}
		if choices.is_empty() {
			return Err(ActionError::NoMatch);
		}
		self.pending = Some((Instant::now() + Duration::from_secs(60), candidates));
		Ok(Reply::Plans(choices))
	}
}
