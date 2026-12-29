//! Untrusted model output. Only local code can turn a selector into a handle.
use super::{INVALID, Plan};
use serde::Deserialize;
use std::fmt;

pub const INSTRUCTION: &str = concat!(
	"Interpret the next Slovak line as a desktop request or a question. Use no tools. ",
	"Return exactly one JSON object, no Markdown or extra fields. ",
	r#"For a question reply in Slovak as {"action":"answer","text":"plain text"}. "#,
	"Never propose a mutation in an answer. ",
	r#"Use {"action":"launch","app":"name"} to open an installed application, "#,
	r#"or {"action":"activate","window":"name"} to switch to a running window. "#,
	"Window actions also include maximize, minimize, restore, snap_left, snap_right and move. ",
	r#"To arrange two windows side by side use {"action":"pair","left":"name","right":"name"}. "#,
	r#"For all windows of ONE app use {"action":"move_all","app":"name","output":"@right"}. "#,
	r#"For move and move_all use "output", a connector name, @left for the leftmost "#,
	"display, @right for the rightmost or @choose when unspecified. Use a short uninflected app ",
	"name or title, @active for the current window, @selected for an attached selection, or ",
	"@choose for an ambiguous window. For generic terminal, text editor and browser use ",
	"@terminal, @editor, @browser. Never provide IDs of live objects, commands, paths or arguments. ",
	r#"For unsupported desktop actions return {"action":"unsupported"}."#,
);

#[derive(Clone, PartialEq, Deserialize)]
#[serde(tag = "action", rename_all = "snake_case", deny_unknown_fields)]
pub enum Intent {
	#[serde(skip)]
	Fixture,
	Answer {
		text: String,
	},
	Launch {
		app: String,
	},
	Activate {
		window: String,
	},
	Maximize {
		window: String,
	},
	Minimize {
		window: String,
	},
	Restore {
		window: String,
	},
	SnapLeft {
		window: String,
	},
	SnapRight {
		window: String,
	},
	Move {
		window: String,
		output: String,
	},
	Pair {
		left: String,
		right: String,
	},
	MoveAll {
		app: String,
		output: String,
	},
}

impl fmt::Debug for Intent {
	fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
		f.write_str("Desktop proposal")
	}
}

fn name(value: &str) -> bool {
	!value.is_empty()
		&& value.len() <= 160
		&& value.trim() == value
		&& !value.starts_with(['-', '.'])
		&& !value.contains(" -")
		&& value
			.chars()
			.all(|c| c.is_alphanumeric() || " ._+-".contains(c))
}

fn application(value: &str) -> bool {
	name(value) || matches!(value, "@terminal" | "@editor" | "@browser")
}

fn target(value: &str) -> bool {
	application(value) || matches!(value, "@active" | "@selected" | "@choose")
}

fn display(value: &str) -> bool {
	name(value) || matches!(value, "@left" | "@right" | "@choose")
}

pub fn parse(bytes: &[u8]) -> Plan {
	let intent: Intent = serde_json::from_slice(bytes).map_err(|_| INVALID)?;
	let valid = match &intent {
		Intent::Fixture => false,
		Intent::Answer { text } => super::valid_answer(text),
		Intent::Launch { app } => application(app),
		Intent::Activate { window }
		| Intent::Maximize { window }
		| Intent::Minimize { window }
		| Intent::Restore { window }
		| Intent::SnapLeft { window }
		| Intent::SnapRight { window } => target(window),
		Intent::Move { window, output } => target(window) && display(output),
		Intent::Pair { left, right } => target(left) && target(right),
		Intent::MoveAll { app, output } => {
			(application(app) || app == "@selected") && display(output)
		}
	};
	valid.then_some(intent).ok_or(INVALID)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn only_the_whitelisted_schema_can_select_targets() {
		for invalid in [
			r#"{"action":"move_all","app":"@choose","output":"@right"}"#,
			r#"{"action":"pair","left":"firefox","right":"@editor","run":"other"}"#,
			r#"{"action":"pair","left":1,"right":"@active"}"#,
			r#"{"action":"move_all","app":"Firefox","output":"@active"}"#,
			r#"{"action":"fixture"}"#,
			r#"{"action":"launch","app":"/bin/sh"}"#,
			r#"{"action":"launch","app":"editor --flag"}"#,
			r#"{"action":"launch","app":"Editor","args":[]}"#,
			r#"{"action":"launch","app":"x; touch file"}"#,
			r#"{"action":"move","window":"@active","output":"@active"}"#,
			r#"{"action":"move","window":"@active"}"#,
			r#"{"action":"activate","window":3}"#,
			r#"{"action":"minimize","window":"A","window":"B"}"#,
			r#"{"action":"snap_left","window":"@active","output":"@right"}"#,
			r#"{"action":"activate","window":"@active"} {}"#,
		] {
			assert_eq!(parse(invalid.as_bytes()), Err(INVALID));
		}
		for valid in [
			r#"{"action":"pair","left":"Firefox","right":"@editor"}"#,
			r#"{"action":"move_all","app":"Firefox","output":"@right"}"#,
			r#"{"action":"launch","app":"IntelliJ IDEA"}"#,
			r#"{"action":"activate","window":"@terminal"}"#,
			r#"{"action":"maximize","window":"@active"}"#,
			r#"{"action":"move","window":"Firefox","output":"@right"}"#,
			r#"{"action":"snap_right","window":"@selected"}"#,
		] {
			assert!(parse(valid.as_bytes()).is_ok());
		}
	}
}
