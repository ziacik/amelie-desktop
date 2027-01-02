use super::*;
use amelie_desktop::{rasterize, theme};

// Keep this optional local check independent of the installed favorites
// and launch history. Only the Teams entry comes from the real catalog.
#[test]
#[ignore = "requires installed teams-for-linux and Papirus-Dark"]
fn installed_teams_in_focus() {
	theme::load_fonts();
	let mut d = specimen();
	let teams = crate::catalog::installed()
		.into_iter()
		.find(|app| app.icon.as_deref() == Some("teams-for-linux"))
		.expect("Teams entry");
	let id = d.results[1];
	d.apps[id] = teams;
	let size = Size::new(1024, 768);
	let render =
		|d: &Desktop| rasterize(ui::snapshot(d), &d.theme(), size, 1, Color::BLACK).unwrap();
	let actual = render(&d);
	image::save_buffer(
		"target/focus-teams.png",
		&actual,
		size.width,
		size.height,
		image::ColorType::Rgba8,
	)
	.unwrap();
	let papirus = freedesktop_icons::lookup("teams-for-linux")
		.with_size(96)
		.with_theme("Papirus-Dark")
		.find()
		.unwrap();
	assert!(
		papirus
			.components()
			.any(|c| c.as_os_str() == "Papirus-Dark")
	);
	d.apps[id].icon = Some(papirus.to_string_lossy().into_owned());
	assert!(
		actual == render(&d),
		"named Teams icon does not match the Papirus artwork"
	);
}
