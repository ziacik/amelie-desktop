pub mod actions;
mod home;
pub mod sample;
use freedesktop_desktop_entry as xdg;
pub use home::{Home, PINS};
use std::{
	collections::HashSet,
	env,
	path::{Path, PathBuf},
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
	wm_class: Option<String>,
	categories: Vec<String>,
	pub tile_label: std::sync::OnceLock<String>,
	pub name: String,
	pub icon: Option<String>,
	path: PathBuf,
	dbus: bool,
	new_window: Option<Vec<String>>,
	directory: Option<PathBuf>,
	key: String,
	terms: String,
}

pub fn fold(value: &str) -> String {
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
	let entries = xdg::Iter::new(xdg::default_paths())
		.filter_map(|path| read_entry(path, &langs))
		.collect();
	collect(entries, &langs, &desktop)
}

fn read_entry(path: PathBuf, langs: &[String]) -> Option<xdg::DesktopEntry> {
	let mut source = std::fs::read_to_string(&path).ok()?;
	match xdg::DesktopEntry::from_str(&path, &source, Some(langs)) {
		Ok(entry) => Some(entry),
		Err(xdg::DecodeError::KeyDoesNotExist) => {
			// Some launchers ship only translated Keywords. Supply an empty
			// fallback in memory and leave all other parsing to the library.
			let offset = missing_keywords(&source)?;
			source.insert_str(offset, "Keywords=\n");
			xdg::DesktopEntry::from_str(path, &source, Some(langs)).ok()
		}
		Err(_) => None,
	}
}

fn missing_keywords(source: &str) -> Option<usize> {
	let mut main = false;
	let mut first = None;
	let mut offset = 0;
	for line in source.split_inclusive('\n') {
		match xdg::parse_line(line.trim_end()).ok()? {
			xdg::Line::Group(name) => main = name == "Desktop Entry",
			xdg::Line::Entry(key, _) if main => {
				if key.trim() == "Keywords" {
					return None;
				}
				if key.starts_with("Keywords[") && key.ends_with(']') {
					first.get_or_insert(offset);
				}
			}
			_ => {}
		}
		offset += line.len();
	}
	first
}

fn collect(entries: Vec<xdg::DesktopEntry>, langs: &[String], desktop: &str) -> Vec<App> {
	let mut seen = HashSet::new();
	let matches = |list: Vec<&str>| {
		desktop
			.split(':')
			// Amelie is the installed login name. A desktop file uses the
			// vendor prefix until that name is registered by freedesktop.
			.any(|d| {
				!d.is_empty()
					&& (list.contains(&d) || (d == "Amelie" && list.contains(&"X-Amelie")))
			})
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
			"{} {} {} {} {}",
			name,
			e.id(),
			e.startup_wm_class().unwrap_or_default(),
			e.generic_name(langs).unwrap_or_default(),
			e.keywords(langs).unwrap_or_default().join(" ")
		));
		apps.push(App {
			id: e.id().to_owned(),
			wm_class: e.startup_wm_class().map(str::to_owned),
			categories: e
				.categories()
				.unwrap_or_default()
				.into_iter()
				.map(str::to_owned)
				.collect(),
			tile_label: Default::default(),
			key: fold(&name),
			name,
			terms,
			icon: e.icon().map(str::to_owned),
			new_window: new_window_action(&e),
			dbus: e.dbus_activatable(),
			directory: e.path().filter(|p| !p.is_empty()).map(PathBuf::from),
			path: e.path,
		});
	}
	apps.sort_by(|a, b| a.key.cmp(&b.key));
	apps
}

// Never infer a command from a window's client-supplied app ID or title.
fn new_window_action(entry: &xdg::DesktopEntry) -> Option<Vec<String>> {
	if entry.terminal() {
		return None;
	}
	let actions = entry.actions()?;
	["new-window", "new-empty-window"]
		.into_iter()
		.filter(|name| actions.contains(name))
		.find_map(|name| entry.parse_exec_action(name).ok())
}

pub fn for_window(apps: &[App], id: &str) -> Option<usize> {
	let id = id.strip_suffix(".desktop").unwrap_or(id);
	if id.is_empty() {
		return None;
	}
	if let Some(i) = apps.iter().position(|a| a.id == id) {
		return Some(i);
	}
	let mut matches = apps.iter().enumerate().filter(|(_, app)| {
		app.id.eq_ignore_ascii_case(id)
			|| app
				.wm_class
				.as_deref()
				.is_some_and(|name| name.eq_ignore_ascii_case(id))
	});
	let (index, _) = matches.next()?;
	matches.next().is_none().then_some(index)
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
	pub fn supports_new_window(&self) -> bool {
		self.new_window.is_some()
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
	fn registered_alias_is_specific_to_amelie_and_applies_to_both_visibility_rules() {
		let visible = |desktop| {
			collect(
				vec![
					entry("only", "Settings", "OnlyShowIn=X-Amelie;"),
					entry("except", "Other", "NotShowIn=X-Amelie;"),
				],
				&[],
				desktop,
			)
		};
		for desktop in ["Amelie", "X-Amelie", "GNOME:Amelie"] {
			let apps = visible(desktop);
			assert_eq!(apps.len(), 1);
			assert_eq!(apps[0].name, "Settings");
		}
		for desktop in ["GNOME", "AmelieExtra", ""] {
			let apps = visible(desktop);
			assert_eq!(apps.len(), 1);
			assert_eq!(apps[0].name, "Other");
		}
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
	fn localized_only_keywords_keep_visibility_and_launch_identity() {
		let dir = tempfile::tempdir().unwrap();
		let path = dir.path().join("org.test.Store.desktop");
		let langs = ["sk".to_owned()];
		let read = |flags: &str| {
			let source = format!(
				"[Desktop Entry]\r\nType=Application\r\nName=Store\r\nName[sk]=Softvér\r\n\
				 Keywords[de]=Paket;\r\nKeywords[sk]=Aktualizácie;Obchod;\r\n\
				 Exec=/usr/bin/true --private\r\nStartupWMClass=test-store\r\n{flags}\r\n\
				 Actions=updates;\r\n[Desktop Action updates]\r\nName=Update\r\nExec=/usr/bin/true\r\n"
			);
			std::fs::write(&path, &source).unwrap();
			let entry = read_entry(path.clone(), &langs);
			assert_eq!(std::fs::read_to_string(&path).unwrap(), source);
			entry
		};
		let apps = collect(vec![read("").unwrap()], &langs, "Amelie");
		assert_eq!(apps[0].name, "Softvér");
		assert_eq!(apps[0].path, path);
		assert_eq!(
			apps[0].desktop_id().unwrap().as_str(),
			"org.test.Store.desktop"
		);
		for query in [
			"test-store",
			"aktualizacie",
			"Softvér obchod",
			"org.test.store",
		] {
			assert_eq!(search(&apps, query), [0], "{query}");
		}
		for query in ["Paket", "--private", "/usr/bin/true"] {
			assert!(search(&apps, query).is_empty());
		}
		for flags in [
			"NoDisplay=true",
			"Hidden=true",
			"OnlyShowIn=Other;",
			"NotShowIn=Amelie;",
			"TryExec=/missing/amelie-test",
		] {
			let entries = vec![read(flags).unwrap(), entry("org.test.Store", "System", "")];
			assert!(collect(entries, &langs, "Amelie").is_empty(), "{flags}");
		}
		assert!(read("GenericName[sk]=iné").is_none());
		assert!(read("invalid line").is_none());
		assert!(missing_keywords("[Desktop Entry]\nKeywords=x;\nKeywords[sk]=y;").is_none());
		assert!(missing_keywords("[Desktop Action other]\nKeywords[sk]=y;").is_none());
	}

	#[test]
	#[ignore = "requires the installed Manjaro Pamac desktop files"]
	fn installed_pamac_search() {
		let apps = installed();
		let lookup = |q: &str| {
			let found = search(&apps, q);
			for &i in &found {
				println!("{q}: {} ({})", apps[i].name, apps[i].id);
			}
			found
		};
		let i = apps
			.iter()
			.position(|a| a.id == "org.manjaro.pamac.manager")
			.expect("missing Pamac manager");
		assert!(lookup("pamac").contains(&i));
		assert!(lookup(&apps[i].name).contains(&i));
		assert!(lookup("pamac-manager").contains(&i));
		assert!(apps.iter().all(|app| app.id != "pamac-installer"));
	}

	#[test]
	fn new_window_actions_require_a_known_unambiguous_application() {
		let action = "Actions=new-empty-window;\n[Desktop Action new-empty-window]\nName=New window\nExec=editor --new-window %F";
		let apps = collect(
			vec![
				entry(
					"org.test.Editor",
					"A",
					&format!("StartupWMClass=MyEditor\n{action}"),
				),
				entry(
					"org.test.Shell",
					"B",
					&format!("Terminal=true\nStartupWMClass=Shared\n{action}"),
				),
				entry("org.test.Other", "C", "StartupWMClass=shared"),
			],
			&[],
			"",
		);
		assert_eq!(for_window(&apps, "org.test.Editor.desktop"), Some(0));
		assert_eq!(for_window(&apps, "myeditor"), Some(0));
		assert_eq!(for_window(&apps, "Shared"), None);
		assert_eq!(for_window(&apps, ""), None);
		assert_eq!(for_window(&apps, "editor --new-window"), None);
		assert_eq!(
			apps[0].new_window.as_ref().unwrap(),
			&["editor", "--new-window"]
		);
		assert!(!apps[1].supports_new_window());
	}

	#[test]
	fn stale_advertised_actions_cannot_bypass_the_current_entry() {
		let old = collect(
			vec![entry(
				"test",
				"Probe",
				"Actions=new-window;\n[Desktop Action new-window]\nName=New window\nExec=/usr/bin/true",
			)],
			&[],
			"",
		);
		assert!(old[0].supports_new_window());
		let id = old[0].desktop_id().unwrap();
		for flags in ["", "Hidden=true", "TryExec=/no-such-directory/program"] {
			let current = collect(vec![entry("test", "Probe", flags)], &[], "");
			assert!(actions::launch_entry(&id, &current, actions::Launch::NewWindow).is_err());
		}
	}

	#[test]
	fn new_window_only_uses_an_advertised_desktop_action() {
		let dir = tempfile::tempdir().unwrap();
		let marker = dir.path().join("new window");
		let action = format!(
			"[Desktop Action new-window]\nName=New window\nExec=/usr/bin/touch \"{}\" %u",
			marker.display()
		);
		let apps = collect(
			vec![
				entry(
					"one",
					"One",
					&format!("Actions=new-private-window;new-window;\n{action}"),
				),
				entry("two", "Two", &action),
				entry("zero", "Zero", "Actions=new-window;"),
			],
			&[],
			"",
		);
		let run = |index: usize| {
			actions::launch_entry(
				&apps[index].desktop_id().unwrap(),
				&apps,
				actions::Launch::NewWindow,
			)
		};
		assert!(run(1).is_err());
		assert!(run(2).is_err());
		assert!(!marker.exists());
		run(0).unwrap();
		for _ in 0..100 {
			if marker.exists() {
				break;
			}
			std::thread::sleep(std::time::Duration::from_millis(10));
		}
		assert!(marker.exists());
	}
}
