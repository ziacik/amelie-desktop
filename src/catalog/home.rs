//! Keep pin order stable across launches. Never use a saved ID to launch an
//! application without resolving it in the current, visible XDG catalog.
use super::App;
use std::{
	collections::BTreeMap,
	env, fs,
	io::{self, Write},
	path::{Path, PathBuf},
};

pub const PINS: usize = 7;

const DEFAULTS: &[&str] = &[
	"firefox",
	"org.mozilla.firefox",
	"org.gnome.Nautilus",
	"org.gnome.TextEditor",
	"org.gnome.gedit",
	"foot",
	"org.gnome.Music",
	"vlc",
	"thunderbird",
	"org.gnome.Geary",
	"org.gnome.Calendar",
	"com.microsoft.VSCode",
	"org.gnome.Calculator",
];

fn directory(key: &str, fallback: &str) -> Option<PathBuf> {
	env::var_os(key)
		.map(PathBuf::from)
		.filter(|p| p.is_absolute())
		.or_else(|| env::home_dir().map(|p| p.join(fallback)))
		.map(|p| p.join("amelie"))
}

#[derive(Default)]
pub struct Home {
	pub pins: Vec<usize>,
	pub frequent: Vec<usize>,
}

impl Home {
	pub fn load(apps: &[App]) -> Self {
		let pins = directory("XDG_CONFIG_HOME", ".config")
			.and_then(|path| fs::read_to_string(path.join("pins")).ok())
			.unwrap_or_default();
		let counts = directory("XDG_STATE_HOME", ".local/state")
			.map(|path| counts(&path))
			.unwrap_or_default();
		Self::rank(apps, &pins, &counts)
	}

	fn rank(apps: &[App], pins: &str, counts: &BTreeMap<String, u64>) -> Self {
		let mut home = Self::default();
		let preferred = pins
			.lines()
			.map(str::trim)
			.chain(DEFAULTS.iter().copied())
			.filter_map(|id| apps.iter().position(|app| app.id == id));
		for i in preferred.chain(0..apps.len()) {
			if !home.pins.contains(&i) {
				home.pins.push(i);
			}
			if home.pins.len() == PINS {
				break;
			}
		}
		let mut other: Vec<_> = (0..apps.len()).filter(|i| !home.pins.contains(i)).collect();
		other.sort_by_key(|&i| {
			std::cmp::Reverse(counts.get(&apps[i].id).copied().unwrap_or_default())
		});
		other.truncate(2 * PINS);
		home.frequent = other;
		home
	}

	pub fn items(&self) -> Vec<usize> {
		[&self.pins[..], &self.frequent].concat()
	}
}

fn counts(dir: &Path) -> BTreeMap<String, u64> {
	fs::read_to_string(dir.join("launches"))
		.unwrap_or_default()
		.lines()
		.filter_map(|line| {
			let (n, id) = line.split_once('\t')?;
			Some((id.to_owned(), n.parse().ok()?))
		})
		.collect()
}

impl App {
	pub fn record_launch(&self) {
		if let Some(dir) = directory("XDG_STATE_HOME", ".local/state") {
			let _ = increment(&dir, &self.id);
		}
	}
}

fn increment(dir: &Path, id: &str) -> io::Result<()> {
	if id.is_empty() || id.chars().any(char::is_control) {
		return Ok(());
	}
	fs::create_dir_all(dir)?;
	let mut data = counts(dir);
	let n = data.entry(id.to_owned()).or_default();
	*n = n.saturating_add(1);
	let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
	for (key, value) in data {
		writeln!(tmp, "{value}\t{key}")?;
	}
	tmp.persist(dir.join("launches"))?;
	Ok(())
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn pins_have_priority_and_frequency_uses_only_visible_non_pins() {
		let apps: Vec<_> = (0..32).map(|i| App::sample(&i.to_string())).collect();
		let dir = tempfile::tempdir().unwrap();
		for id in ["31", "gone", "30", "30", "25", "bad\n8\t28"] {
			increment(dir.path(), id).unwrap();
		}
		let data = counts(dir.path());
		assert_eq!(data.len(), 4);
		let home = Home::rank(&apps, "gone\n31\n31\n2", &data);
		assert_eq!(home.pins, [31, 2, 0, 1, 3, 4, 5]);
		assert_eq!(home.frequent.len(), 14);
		assert_eq!(home.frequent[..3], [30, 25, 6]);
		assert_eq!(
			home.items()
				.into_iter()
				.collect::<std::collections::HashSet<_>>()
				.len(),
			21
		);
		assert_eq!(Home::rank(&apps[..3], "", &data).items(), [0, 1, 2]);
	}
}
