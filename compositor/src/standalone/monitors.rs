use super::*;

pub(super) fn select_mode(modes: &[(Mode, bool)], hz: Option<u16>) -> Result<usize> {
	if modes.is_empty() {
		return Err("Monitor nemá dostupný režim.".into());
	}
	let preferred = modes
		.iter()
		.position(|(_, preferred)| *preferred)
		.unwrap_or(0);
	let Some(hz) = hz else { return Ok(preferred) };
	let resolution = modes[preferred].0.size;
	let target = i32::from(hz) * 1000;
	// Match e.g. 59.94 Hz to 60 Hz without inventing timings or lowering resolution.
	modes
		.iter()
		.enumerate()
		.filter(|(_, (mode, _))| mode.size == resolution && mode.refresh.abs_diff(target) <= 500)
		.min_by_key(|(_, (mode, _))| mode.refresh.abs_diff(target))
		.map(|(i, _)| i)
		.ok_or_else(|| {
			format!(
				"Monitor pri rozlíšení {}×{} nepodporuje {hz} Hz.",
				resolution.w, resolution.h
			)
			.into()
		})
}

#[derive(Debug, PartialEq)]
pub(super) struct Monitor {
	pub connector: connector::Info,
	pub crtc: crtc::Handle,
	pub mode: control::Mode,
}

// A later connector may only work on a CRTC already assigned to a more flexible
// connector. Try unused controllers first and reroute only when necessary.
pub(super) fn controllers<T: Copy + Eq>(
	candidates: &[Vec<T>],
	mut chosen: Vec<Option<T>>,
) -> Vec<Option<T>> {
	fn assign<T: Copy + Eq>(
		index: usize,
		candidates: &[Vec<T>],
		chosen: &mut [Option<T>],
		seen: &mut Vec<T>,
	) -> bool {
		for &candidate in &candidates[index] {
			if !chosen.contains(&Some(candidate)) {
				chosen[index] = Some(candidate);
				return true;
			}
		}
		for &candidate in &candidates[index] {
			if seen.contains(&candidate) {
				continue;
			}
			seen.push(candidate);
			let owner = chosen
				.iter()
				.position(|&id| id == Some(candidate))
				.expect("all candidates in use");
			if assign(owner, candidates, chosen, seen) {
				chosen[index] = Some(candidate);
				return true;
			}
		}
		false
	}
	for i in 0..candidates.len() {
		if chosen[i].is_none() {
			assign(i, candidates, &mut chosen, &mut Vec::new());
		}
	}
	chosen
}

impl Monitor {
	pub fn detect(
		fd: &impl Device,
		hz: Option<u16>,
		force_probe: bool,
		active: &[Scanout],
	) -> Result<Vec<Self>> {
		let resources = fd.resource_handles()?;
		let mut connected = Vec::new();
		let mut candidates = Vec::new();
		let mut current = Vec::new();
		for &handle in resources.connectors() {
			let connector = fd.get_connector(handle, force_probe)?;
			if connector.state() != connector::State::Connected || connector.modes().is_empty() {
				continue;
			}
			let mut available = Vec::new();
			for &encoder in connector.encoders() {
				let encoder = fd.get_encoder(encoder)?;
				for crtc in resources.filter_crtcs(encoder.possible_crtcs()) {
					if !available.contains(&crtc) {
						available.push(crtc);
					}
				}
			}
			// Reserve working controllers before considering new connectors,
			// even if the new connector appears first in the DRM resource list.
			let previous = active
				.iter()
				.find(|s| s.monitor.connector.handle() == handle)
				.map(|s| s.monitor.crtc)
				.filter(|crtc| available.contains(crtc));
			current.push(previous);
			candidates.push(available);
			connected.push(connector);
		}
		let mut monitors = Vec::new();
		for (connector, controller) in connected.into_iter().zip(controllers(&candidates, current))
		{
			let Some(crtc) = controller else {
				eprintln!("Pre výstup {connector} nie je voľný radič.");
				continue;
			};
			let modes: Vec<_> = connector
				.modes()
				.iter()
				.map(|mode| {
					(
						Mode::from(*mode),
						mode.mode_type().contains(ModeTypeFlags::PREFERRED),
					)
				})
				.collect();
			let index = match select_mode(&modes, hz) {
				Ok(i) => i,
				Err(error) => {
					eprintln!("{connector}: {error} Použijem predvolený režim.");
					select_mode(&modes, None)?
				}
			};
			let mode = connector.modes()[index];
			monitors.push(Self {
				connector,
				crtc,
				mode,
			});
		}
		Ok(monitors)
	}

	pub fn output(&self) -> Output {
		let (w, h) = self.connector.size().unwrap_or_default();
		Output::new(
			self.connector.to_string(),
			PhysicalProperties {
				size: (w as i32, h as i32).into(),
				subpixel: Subpixel::Unknown,
				make: "Amélie".into(),
				model: self.connector.to_string(),
			},
		)
	}
}
