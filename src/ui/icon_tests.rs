use super::*;
use amelie_desktop::rasterize;
use iced::{Color, Size, Theme};
use std::{env, fs, path::Path, process::Command};

fn install(root: &Path, theme: &str, name: &str, color: [u8; 3]) -> PathBuf {
	let folder = root.join("icons").join(theme);
	let apps = folder.join("96x96/apps");
	fs::create_dir_all(&apps).unwrap();
	let parents = if theme.starts_with("Papirus-") {
		"TestParent,hicolor"
	} else {
		""
	};
	let index = format!(
		"[Icon Theme]\nName={theme}\nInherits={parents}\nDirectories=96x96/apps\n\n\
		 [96x96/apps]\nSize=96\nType=Fixed\nContext=Applications\n"
	);
	fs::write(folder.join("index.theme"), index).unwrap();
	let path = apps.join(format!("{name}.png"));
	::image::RgbImage::from_pixel(96, 96, ::image::Rgb(color))
		.save(&path)
		.unwrap();
	path
}

fn pixels(app: &App, theme: &Theme) -> Vec<u8> {
	rasterize(
		icon(app, 52., theme),
		theme,
		Size::new(52, 52),
		1,
		Color::BLACK,
	)
	.unwrap()
}

fn check_fixture(variants: bool) {
	theme::load_fonts();
	let dark = theme::iced_theme(Color::WHITE);
	let mut app = App::sample("Ukážka");
	app.icon = Some("amelie-fixture".into());
	let red = [255, 0, 0];
	let blue = [0, 0, 255];
	let green = [0, 255, 0];
	let center = |app: &App, t: &Theme| {
		let p = pixels(app, t);
		let i = (52 * 26 + 26) * 4;
		[p[i], p[i + 1], p[i + 2]]
	};
	// The same application must resolve differently without restarting.
	for (surface, expected) in [(&dark, red), (&Theme::Light, blue), (&dark, red)] {
		assert_eq!(
			center(&app, surface),
			if variants { expected } else { green }
		);
	}
	if variants {
		app.icon = Some("amelie-parent".into());
		assert_eq!(center(&app, &dark), [255, 255, 0]);
	}
	app.icon = Some("amelie-fallback".into());
	assert_eq!(center(&app, &dark), green);
	app.icon = env::var("AMELIE_EXPLICIT_ICON").ok();
	assert_eq!(center(&app, &dark), [255, 0, 255]);
	assert_eq!(center(&app, &Theme::Light), [255, 0, 255]);
	let placeholder = pixels(&App::sample("Ukážka"), &dark);
	assert!(placeholder.as_chunks::<4>().0.iter().any(|p| p[1] > 200));
	for name in ["amelie-fixture-missing", "/nonexistent/amelie-fixture.png"] {
		app.icon = Some(name.into());
		assert!(pixels(&app, &dark) == placeholder);
	}
}

#[test]
fn application_icons_follow_the_surface_and_preserve_fallbacks() {
	// The library indexes XDG directories once per process. Isolate that
	// index from other parallel tests and the user's installed themes.
	if let Ok(mode) = env::var("AMELIE_ICON_FIXTURE") {
		return check_fixture(mode == "variants");
	}
	for mode in ["variants", "fallback"] {
		let dir = tempfile::tempdir().unwrap();
		let root = dir.path();
		if mode == "variants" {
			install(root, "Papirus-Dark", "amelie-fixture", [255, 0, 0]);
			install(root, "Papirus-Light", "amelie-fixture", [0, 0, 255]);
			install(root, "TestParent", "amelie-parent", [255, 255, 0]);
		}
		install(root, "hicolor", "amelie-fixture", [0, 255, 0]);
		install(root, "hicolor", "amelie-fallback", [0, 255, 0]);
		let explicit = install(root, "Explicit", "amelie-fixture", [255, 0, 255]);
		let status = Command::new(env::current_exe().unwrap())
			.arg("--exact")
			.arg(std::thread::current().name().unwrap())
			.env("HOME", root)
			.env("XDG_DATA_HOME", root.join("user"))
			.env("XDG_DATA_DIRS", root)
			.env("AMELIE_ICON_FIXTURE", mode)
			.env("AMELIE_EXPLICIT_ICON", explicit)
			.status()
			.unwrap();
		assert!(status.success(), "{mode}");
	}
}
