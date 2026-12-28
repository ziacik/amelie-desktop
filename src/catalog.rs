mod home;
use freedesktop_desktop_entry as xdg;
pub use home::Home;
use std::{
	collections::HashSet,
	env,
	path::{Path, PathBuf},
	process::Command,
};
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

impl App {
	pub fn sample(name: &str) -> Self {
		Self {
			name: name.into(),
			id: name.into(),
			key: fold(name),
			terms: fold(name),
			..Self::default()
		}
	}
}
#[derive(Default)]
pub struct App {
	id: String,
	pub tile_label: std::sync::OnceLock<String>,
	pub name: String,
	pub icon: Option<String>,
	path: PathBuf,
	key: String,
	terms: String,
}

fn fold(value: &str) -> String {
	value
		.nfd()
		.filter(|c| !is_combining_mark(*c))
		.flat_map(char::to_lowercase)
		.collect()
}

fn executable(binary: &str) -> bool {
	use std::os::unix::fs::PermissionsExt;
	let valid = |p: &Path| {
		p.metadata()
			.is_ok_and(|f| f.is_file() && f.permissions().mode() & 0o111 != 0)
	};
	if binary.contains('/') {
		return valid(Path::new(binary));
	}
	env::split_paths(&env::var_os("PATH").unwrap_or_default()).any(|p| valid(&p.join(binary)))
}

pub fn installed() -> Vec<App> {
	let mut langs = xdg::get_languages_from_env();
	langs.extend(["sk_SK".into(), "sk".into()]);
	let desktop = env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
	collect(xdg::desktop_entries(&langs), &langs, &desktop)
}

fn collect(entries: Vec<xdg::DesktopEntry>, langs: &[String], desktop: &str) -> Vec<App> {
	let mut seen = HashSet::new();
	let matches = |list: Vec<&str>| {
		desktop
			.split(':')
			.any(|d| !d.is_empty() && list.contains(&d))
	};
	let mut apps = Vec::new();
	for e in entries {
		// Respect user overrides, including a Hidden entry masking a system app.
		if !seen.insert(e.id().to_owned())
			|| e.type_() != Some("Application")
			|| e.hidden()
			|| e.no_display()
			|| e.only_show_in().is_some_and(|v| !matches(v))
			|| e.not_show_in().is_some_and(matches)
			|| e.try_exec().is_some_and(|b| !executable(b))
			|| (e.exec().is_none() && !e.dbus_activatable())
		{
			continue;
		}
		let Some(name) = e
			.name(langs)
			.map(|s| s.trim().to_owned())
			.filter(|s| !s.is_empty())
		else {
			continue;
		};
		let terms = fold(&format!(
			"{} {} {} {}",
			name,
			e.id(),
			e.generic_name(langs).unwrap_or_default(),
			e.keywords(langs).unwrap_or_default().join(" ")
		));
		apps.push(App {
			id: e.id().to_owned(),
			tile_label: Default::default(),
			key: fold(&name),
			name,
			terms,
			icon: e.icon().map(str::to_owned),
			path: e.path,
		});
	}
	apps.sort_by(|a, b| a.key.cmp(&b.key));
	apps
}

pub fn search(apps: &[App], input: &str) -> Vec<usize> {
	let query = fold(input.trim());
	let words: Vec<_> = query.split_whitespace().collect();
	let mut results: Vec<_> = (0..apps.len())
		.filter(|&i| words.iter().all(|word| apps[i].terms.contains(word)))
		.collect();
	results.sort_by_key(|&i| {
		let k = &apps[i].key;
		if k == &query {
			0
		} else if k.starts_with(&query) {
			1
		} else if k.contains(&query) {
			2
		} else {
			3
		}
	});
	results
}

impl App {
	pub fn launch(&self) -> Result<(), String> {
		// GIO handles quoting, field codes, terminal applications and D-Bus activation.
		let result = Command::new("gio")
			.stdin(std::process::Stdio::null())
			.arg("launch")
			.arg(&self.path)
			.status()
			.map_err(|e| format!("gio launch – {e}"))?;
		if result.success() {
			Ok(())
		} else {
			Err(format!("Nepodarilo sa spustiť {}", self.name))
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	fn entry(id: &str, name: &str, flags: &str) -> xdg::DesktopEntry {
		xdg::DesktopEntry::from_str::<String>(
			format!("/usr/share/applications/{id}.desktop"),
			&format!("[Desktop Entry]\nType=Application\nName={name}\nExec=true\n{flags}\n"),
			None,
		)
		.unwrap()
	}
	#[test]
	fn visibility_and_overrides() {
		let apps = collect(
			vec![
				entry("a", "A", "Hidden=true"),
				entry("a", "A", ""),
				entry("b", "B", "OnlyShowIn=GNOME;"),
				entry("c", "C", "NotShowIn=Amelie;"),
				entry("d", "D", "NoDisplay=true"),
				entry("e", "E", "OnlyShowIn=Amelie;"),
				entry("f", "F", "TryExec=/missing/amelie-test"),
			],
			&[],
			"Amelie",
		);
		assert_eq!(apps.len(), 1);
		assert_eq!(apps[0].name, "E");
	}
	#[test]
	fn accent_insensitive_ranked_search() {
		let apps = collect(
			vec![
				entry("a", "Alpha", "Keywords=Amélie;"),
				entry("b", "Amélie Desktop", "Keywords=panel;plocha;"),
			],
			&[],
			"",
		);
		assert_eq!(search(&apps, "AMELIE"), [1, 0]);
		assert_eq!(search(&apps, "plocha   amé"), [1]);
		assert!(search(&apps, "foobar").is_empty());
	}

	#[test]
	fn gio_passes_quoted_arguments_to_an_application() {
		let dir = std::env::temp_dir().join(format!("amelie-launch-{}", std::process::id()));
		std::fs::create_dir(&dir).unwrap();
		let launcher = dir.join("example.desktop");
		let result = dir.join("opened from Amélie");
		let content = format!(
			"[Desktop Entry]\nType=Application\nName=Probe\nExec=/usr/bin/touch \"{}\"\n",
			result.display()
		);
		std::fs::write(&launcher, &content).unwrap();
		let entry = xdg::DesktopEntry::from_str::<String>(&launcher, &content, None).unwrap();
		let apps = collect(vec![entry], &[], "");
		apps[0].launch().unwrap();
		for _ in 0..100 {
			if result.exists() {
				break;
			}
			std::thread::sleep(std::time::Duration::from_millis(10));
		}
		let launched = result.exists();
		std::fs::remove_dir_all(dir).unwrap();
		assert!(launched);
	}
}
