use std::process::Command;

#[derive(Debug, PartialEq)]
pub struct Window {
	address: u64,
	pub label: String,
}

const FILTER: &str = r#"
	sort_by(if .focusHistoryID >= 0 then .focusHistoryID else 2147483647 end)[]
	| select(.mapped and (.hidden | not) and .workspace.id > 0)
	| [.address, .workspace.name, .class, .title]
	| map((. // "") | tostring | gsub("[[:cntrl:]]"; " "))
	| join("\t")
"#;

fn parse(line: &str) -> Option<Window> {
	let mut fields = line.splitn(4, '\t');
	let address = u64::from_str_radix(fields.next()?.strip_prefix("0x")?, 16).ok()?;
	let workspace = fields.next()?;
	let app = fields.next()?;
	let title = fields.next()?;
	let label = format!("{workspace}   ·   {app}   {title}");
	Some(Window { address, label })
}

fn decode(json: &[u8]) -> Option<Vec<Window>> {
	use std::{io::Write, process::Stdio};
	let mut child = Command::new("jq")
		.args(["-r", FILTER])
		.stdin(Stdio::piped())
		.stdout(Stdio::piped())
		.spawn()
		.ok()?;
	let written = child.stdin.take()?.write_all(json);
	let output = child.wait_with_output().ok()?;
	written.ok()?;
	if !output.status.success() {
		return None;
	}
	String::from_utf8_lossy(&output.stdout)
		.lines()
		.map(parse)
		.collect()
}

pub fn list() -> Option<Vec<Window>> {
	let output = Command::new("hyprctl")
		.args(["-j", "clients"])
		.output()
		.ok()?;
	if !output.status.success() {
		return None;
	}
	decode(&output.stdout)
}

impl Window {
	pub fn focus(&self) -> bool {
		let selector = format!("address:0x{:x}", self.address);
		let script = format!(
			"hl.dispatch(hl.dsp.focus({{ window = '{selector}' }})) \
			 hl.dispatch(hl.dsp.window.alter_zorder({{ mode = 'top', window = '{selector}' }}))"
		);
		Command::new("hyprctl")
			.args(["eval", &script])
			.output()
			.is_ok_and(|out| out.status.success() && out.stdout.trim_ascii() == b"ok")
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn list_by_focus_and_keep_titles_out_of_commands() {
		let rows = decode(
			br#"[
				{"mapped":true,"address":"0xf","workspace":{"id":2,"name":"2"},"focusHistoryID":1},
				{"mapped":true,"hidden":true,"workspace":{"id":1}},
				{"mapped":false,"workspace":{"id":1}},
				{"mapped":true,"workspace":{"id":-1}},
				{"mapped":true,"address":"0xa","workspace":{"id":1,"name":"1"},
				 "focusHistoryID":0,"class":"foot","title":"a\nb\tc"}
			]"#,
		)
		.unwrap();
		assert_eq!(rows.len(), 2);
		assert_eq!(rows[0].address, 10);
		assert_eq!(rows[0].label, "1   ·   foot   a b c");
		assert_eq!(rows[1].address, 15);
		assert!(parse("0x1'\t1\tapp\ttitle").is_none());
	}
}
