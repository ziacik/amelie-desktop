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

#[derive(Debug, PartialEq, Eq)]
pub enum PinError {
	Full,
	Missing,
	Changed,
	Save,
}

impl PinError {
	pub fn message(&self) -> &'static str {
		match self {
			Self::Full => "Už máš 7 pripnutých aplikácií. Najprv jednu odopni.",
			Self::Missing => "Aplikácia už nie je dostupná. Otvor Focus znova.",
			Self::Changed => "Pripnuté aplikácie sa zmenili. Otvor Focus znova.",
			Self::Save => "Zmenu sa nepodarilo uložiť. Skontroluj súbor amelie/pins.",
		}
	}
}

impl From<io::Error> for PinError {
	fn from(_: io::Error) -> Self {
		Self::Save
	}
}

fn read_pins(dir: &Path) -> io::Result<Option<String>> {
	match fs::read_to_string(dir.join("pins")) {
		Ok(pins) => Ok(Some(pins)),
		Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
		Err(e) => Err(e),
	}
}

fn launch_counts() -> BTreeMap<String, u64> {
	directory("XDG_STATE_HOME", ".local/state")
		.map(|path| counts(&path))
		.unwrap_or_default()
}

impl Home {
	pub fn load(apps: &[App]) -> Self {
		let pins = directory("XDG_CONFIG_HOME", ".config")
			.and_then(|path| read_pins(&path).ok().flatten());
		Self::rank(apps, pins.as_deref(), &launch_counts())
	}

	fn pin_order(apps: &[App], saved: Option<&str>) -> Vec<usize> {
		// An existing file is the entire selection, including zero lines.
		let find = |id: &str| apps.iter().position(|app| app.id == id);
		let mut seen = std::collections::HashSet::new();
		let unique = |i: &usize| seen.insert(*i);
		match saved {
			Some(ids) => ids
				.lines()
				.map(str::trim)
				.filter_map(find)
				.filter(unique)
				.take(PINS)
				.collect(),
			None => DEFAULTS
				.iter()
				.copied()
				.filter_map(find)
				.chain(0..apps.len())
				.filter(unique)
				.take(PINS)
				.collect(),
		}
	}

	fn rank(apps: &[App], saved: Option<&str>, counts: &BTreeMap<String, u64>) -> Self {
		Self::with_pins(apps, Self::pin_order(apps, saved), counts)
	}

	fn with_pins(apps: &[App], pins: Vec<usize>, counts: &BTreeMap<String, u64>) -> Self {
		let mut other: Vec<_> = (0..apps.len()).filter(|i| !pins.contains(i)).collect();
		other.sort_by_key(|&i| {
			std::cmp::Reverse(counts.get(&apps[i].id).copied().unwrap_or_default())
		});
		other.truncate(2 * PINS);
		Self {
			pins,
			frequent: other,
		}
	}

	pub fn items(&self) -> Vec<usize> {
		[&self.pins[..], &self.frequent].concat()
	}

	pub fn catalog(&self, len: usize) -> Vec<usize> {
		self.pins
			.iter()
			.copied()
			.chain((0..len).filter(|i| !self.pins.contains(i)))
			.collect()
	}

	fn changed(&self, index: usize, before: Option<usize>) -> Result<Vec<usize>, PinError> {
		let mut next = self.pins.clone();
		let old = next.iter().position(|&i| i == index);
		if let Some(i) = old {
			next.remove(i);
		} else if next.len() == PINS {
			return Err(PinError::Full);
		}
		// A drop identifies a gap in the original row. Removing a tile
		// to its left shifts that gap back by one.
		if let Some(gap) = before {
			if gap > self.pins.len() {
				return Err(PinError::Changed);
			}
			let at = gap - usize::from(old.is_some_and(|i| i < gap));
			next.insert(at, index);
		} else if old.is_none() {
			next.push(index);
		}
		Ok(next)
	}

	pub fn edit(
		&self,
		apps: &[App],
		index: usize,
		before: Option<usize>,
		persist: bool,
	) -> Result<Self, PinError> {
		let next = self.changed(index, before)?;
		if persist && next != self.pins {
			let dir = directory("XDG_CONFIG_HOME", ".config").ok_or(PinError::Save)?;
			self.save(&dir, apps, &super::installed(), index, &next)?;
		}
		Ok(Self::with_pins(apps, next, &launch_counts()))
	}

	fn save(
		&self,
		dir: &Path,
		apps: &[App],
		live: &[App],
		index: usize,
		next: &[usize],
	) -> Result<(), PinError> {
		let target = apps.get(index).ok_or(PinError::Missing)?;
		if target.desktop_id().is_err() || !live.iter().any(|a| a.id == target.id) {
			return Err(PinError::Missing);
		}
		fs::create_dir_all(dir)?;
		let path = dir.join("pins");
		// Don't replace a link to a managed config or a read-only selection.
		if let Ok(meta) = path.symlink_metadata()
			&& (!meta.is_file() || meta.permissions().readonly())
		{
			return Err(PinError::Save);
		}
		let saved = read_pins(dir)?;
		let current = Self::pin_order(live, saved.as_deref());
		if current
			.iter()
			.map(|&i| &live[i].id)
			.ne(self.pins.iter().map(|&i| &apps[i].id))
		{
			return Err(PinError::Changed);
		}
		let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
		for &i in next {
			let app = &apps[i];
			if app.id.trim() != app.id || app.desktop_id().is_err() {
				return Err(PinError::Save);
			}
			writeln!(tmp, "{}", app.id)?;
		}
		tmp.persist(path).map_err(|_| PinError::Save)?;
		Ok(())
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
	fn drops_use_gaps_in_the_displayed_order_even_at_capacity() {
		let mut home = Home::default();
		assert_eq!(home.changed(1, Some(0)), Ok(vec![1]));
		home.pins = vec![1, 3];
		assert_eq!(home.changed(2, Some(1)), Ok(vec![1, 2, 3]));
		assert_eq!(home.changed(1, Some(3)), Err(PinError::Changed));
		home.pins = (0..PINS).collect();
		assert_eq!(home.changed(7, Some(2)), Err(PinError::Full));
		assert_eq!(home.changed(0, Some(7)), Ok(vec![1, 2, 3, 4, 5, 6, 0]));
		assert_eq!(home.changed(4, Some(1)), Ok(vec![0, 4, 1, 2, 3, 5, 6]));
		for i in 0..PINS {
			for gap in [i, i + 1] {
				assert_eq!(home.changed(i, Some(gap)).unwrap(), home.pins);
			}
		}
	}

	#[test]
	fn pins_have_priority_and_frequency_uses_only_visible_non_pins() {
		let apps: Vec<_> = (0..32).map(|i| App::sample(&i.to_string())).collect();
		let dir = tempfile::tempdir().unwrap();
		for id in ["31", "gone", "30", "30", "25", "bad\n8\t28"] {
			increment(dir.path(), id).unwrap();
		}
		let data = counts(dir.path());
		assert_eq!(data.len(), 4);
		let home = Home::rank(&apps, Some("gone\n31\n31\n2"), &data);
		assert_eq!(home.pins, [31, 2]);
		assert_eq!(home.frequent.len(), 14);
		assert_eq!(home.frequent[..3], [30, 25, 0]);
		assert_eq!(
			home.items()
				.into_iter()
				.collect::<std::collections::HashSet<_>>()
				.len(),
			16
		);
		assert_eq!(Home::rank(&apps[..3], None, &data).pins, [0, 1, 2]);
		assert_eq!(
			Home::rank(&apps, Some(""), &data).frequent[..3],
			[30, 25, 31]
		);
	}

	#[test]
	fn an_empty_file_stays_empty_and_missing_files_get_defaults() {
		let apps: Vec<_> = (0..10).map(|i| App::sample(&i.to_string())).collect();
		let dir = tempfile::tempdir().unwrap();
		let path = dir.path();
		let read = || Home::rank(&apps, read_pins(path).unwrap().as_deref(), &BTreeMap::new());
		assert_eq!(read().pins, [0, 1, 2, 3, 4, 5, 6]);
		assert_eq!(read().changed(8, None), Err(PinError::Full));
		assert!(!path.join("pins").exists());
		for id in 0..7 {
			let home = read();
			home.save(path, &apps, &apps, id, &home.changed(id, None).unwrap())
				.unwrap();
			assert!(!read().pins.contains(&id));
		}
		assert!(read().pins.is_empty());
		assert_eq!(read().frequent.len(), 10);
		assert_eq!(fs::read(path.join("pins")).unwrap(), b"");
		for id in [5, 2, 8] {
			let home = read();
			home.save(path, &apps, &apps, id, &home.changed(id, None).unwrap())
				.unwrap();
		}
		assert_eq!(read().pins, [5, 2, 8]);
		assert_eq!(fs::read_to_string(path.join("pins")).unwrap(), "5\n2\n8\n");
		assert_eq!(read().catalog(apps.len()), [5, 2, 8, 0, 1, 3, 4, 6, 7, 9]);
	}

	#[test]
	fn failed_edits_do_not_replace_an_existing_selection() {
		let apps = ["editor", "files", "other", "bad\nid"].map(App::sample);
		let dir = tempfile::tempdir().unwrap();
		let name = dir.path().join("pins");
		fs::write(&name, "editor\n").unwrap();
		let home = Home::rank(&apps, Some("editor"), &BTreeMap::new());
		let save = |i, live: &[App]| {
			home.save(dir.path(), &apps, live, i, &home.changed(i, None).unwrap())
		};
		assert_eq!(save(1, &apps[..1]), Err(PinError::Missing));
		assert_eq!(save(3, &apps), Err(PinError::Missing));
		assert_eq!(fs::read_to_string(&name).unwrap(), "editor\n");
		fs::write(&name, "files\n").unwrap();
		assert_eq!(save(2, &apps), Err(PinError::Changed));
		assert_eq!(fs::read_to_string(&name).unwrap(), "files\n");
		let real = dir.path().join("original");
		fs::rename(&name, &real).unwrap();
		std::os::unix::fs::symlink(&real, &name).unwrap();
		assert_eq!(save(0, &apps), Err(PinError::Save));
		assert!(name.is_symlink());
		assert_eq!(fs::read_to_string(&real).unwrap(), "files\n");
		assert_eq!(home.pins, [0]);
	}
}
