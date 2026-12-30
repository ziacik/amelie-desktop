mod intent;
use intent::INSTRUCTION;
pub use intent::Intent;
use std::time::Duration;
use std::{env, path::Path, process::Stdio};
use tokio::{
	io::{AsyncReadExt, AsyncWriteExt},
	process::Command,
	time::timeout,
};

#[derive(Clone, Copy)]
pub enum Planner {
	Fixture,
	Codex,
}

pub type Plan = Result<Intent, &'static str>;

pub trait Provider {
	async fn propose(self, input: String) -> Plan;
}

impl Provider for Planner {
	async fn propose(self, input: String) -> Plan {
		match self {
			Self::Fixture => {
				let sample = include_str!("../fixtures/activate.tsv")
					.split('\t')
					.next()
					.unwrap();
				if input.trim().eq_ignore_ascii_case(sample) {
					Ok(Intent::Fixture)
				} else {
					Err("Pre tento text nie je pripravený skúšobný návrh.")
				}
			}
			Self::Codex => codex(&input, false).await,
		}
	}
}

const INVALID: &str = "Túto požiadavku neviem vykonať. Skús ju spresniť.";
const OFFLINE: &str = "Codex nie je dostupný. Skontroluj prihlásenie cez ChatGPT a pripojenie.";
const TIMEOUT: &str = "Čas na odpoveď vypršal. Skús to znova.";
fn client(dir: &Path) -> Command {
	let mut command = Command::new("codex");
	command
		.current_dir(dir)
		.kill_on_drop(true)
		.env_clear()
		.stdin(Stdio::null());
	for key in ["HOME", "PATH", "CODEX_HOME"] {
		if let Some(value) = env::var_os(key) {
			command.env(key, value);
		}
	}
	command
}

fn classifier(dir: &Path) -> Command {
	let mut cmd = client(dir);
	cmd.args([
		"exec",
		"--ephemeral",
		"--ignore-user-config",
		"--ignore-rules",
		"--skip-git-repo-check",
		"--sandbox",
		"read-only",
		"-c",
		"approval_policy=\"never\"",
		"-c",
		"web_search=\"disabled\"",
		"-c",
		"project_doc_max_bytes=0",
		"-c",
		"skills.include_instructions=false",
		"-c",
		"forced_login_method=\"chatgpt\"",
	]);
	for feature in [
		"shell_tool",
		"unified_exec",
		"hooks",
		"plugins",
		"apps",
		"memories",
		"multi_agent",
		"browser_use",
		"computer_use",
		"skill_search",
		"view_image",
		"image_generation",
		"goals",
		"request_permissions_tool",
	] {
		cmd.args(["--disable", feature]);
	}
	cmd.arg("-");
	cmd
}

const CHAT: &str = "Answer the last question in Slovak. Use the supplied conversation only as context. Use no tools or desktop actions. Return plain text only.";
const MAX_REPLY: usize = 32768;

fn valid_answer(text: &str) -> bool {
	!text.trim().is_empty()
		&& text.len() <= MAX_REPLY
		&& !text
			.chars()
			.any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
}

pub async fn follow_up(input: &str) -> Plan {
	codex(input, true).await
}

async fn codex(input: &str, conversation: bool) -> Plan {
	let dir = tempfile::tempdir().map_err(|_| OFFLINE)?;
	timeout(Duration::from_secs(45), async {
		let status = client(dir.path())
			.args(["login", "status"])
			.output()
			.await
			.map_err(|_| OFFLINE)?;
		if !status.status.success()
			|| !String::from_utf8_lossy(&status.stderr)
				.lines()
				.any(|line| line == "Logged in using ChatGPT")
		{
			return Err(OFFLINE);
		}
		classify(classifier(dir.path()), input, conversation).await
	})
	.await
	.unwrap_or(Err(TIMEOUT))
}

async fn classify(mut command: Command, input: &str, conversation: bool) -> Plan {
	let mut child = command
		.kill_on_drop(true)
		.stdin(Stdio::piped())
		.stdout(Stdio::piped())
		.stderr(Stdio::null())
		.spawn()
		.map_err(|_| OFFLINE)?;
	let instruction = if conversation { CHAT } else { INSTRUCTION };
	let prompt = format!("{instruction}\n{input}\n");
	child
		.stdin
		.take()
		.unwrap()
		.write_all(prompt.as_bytes())
		.await
		.map_err(|_| OFFLINE)?;
	let mut answer = Vec::new();
	child
		.stdout
		.take()
		.unwrap()
		.take(MAX_REPLY as u64 + 1)
		.read_to_end(&mut answer)
		.await
		.map_err(|_| OFFLINE)?;
	if answer.len() > MAX_REPLY {
		return Err(INVALID);
	}
	if !child.wait().await.map_err(|_| OFFLINE)?.success() {
		return Err(OFFLINE);
	}
	if conversation {
		let text = String::from_utf8(answer).map_err(|_| INVALID)?;
		return valid_answer(&text)
			.then(|| Intent::Answer {
				text: text.trim().into(),
			})
			.ok_or(INVALID);
	}
	intent::parse(&answer)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn classifier_contract() {
		let runtime = tokio::runtime::Builder::new_current_thread()
			.enable_all()
			.build()
			.unwrap();
		runtime.block_on(async {
			let dir = tempfile::tempdir().unwrap();
			let cmd = classifier(dir.path());
			let args = cmd
				.as_std()
				.get_args()
				.map(|arg| arg.to_str().unwrap())
				.collect::<Vec<_>>();
			for feature in [
				"shell_tool",
				"unified_exec",
				"hooks",
				"memories",
				"plugins",
				"apps",
				"view_image",
				"image_generation",
				"goals",
				"request_permissions_tool",
			] {
				assert!(args.windows(2).any(|pair| pair == ["--disable", feature]));
			}
			let mut fake = Command::new("sh");
			fake.current_dir(dir.path()).args([
				"-c",
				r#"cat > request; echo '{"action":"activate","window":"Firefox"}'"#,
			]);
			let input = "Prepni do Firefoxu";
			assert_eq!(
				classify(fake, input, false).await,
				Ok(Intent::Activate {
					window: "Firefox".into()
				})
			);
			assert_eq!(
				std::fs::read_to_string(dir.path().join("request")).unwrap(),
				format!("{INSTRUCTION}\n{input}\n")
			);
			for output in [
				"",
				"MOVE_WINDOW",
				"ACTIVATE_FIREFOX; sh",
				"ACTIVATE_FIREFOX\nextra",
				&"x".repeat(MAX_REPLY + 1),
			] {
				let mut fake = Command::new("sh");
				fake.args(["-c", "cat >/dev/null; echo \"$1\"", "fake", output]);
				assert_eq!(classify(fake, input, false).await, Err(INVALID));
			}
			let text = r#"{"action":"launch","app":"Editor"}"#;
			let mut answer = Command::new("sh");
			answer.args(["-c", r#"cat >/dev/null; echo "$1""#, "fake", text]);
			assert_eq!(
				classify(answer, "A prečo?", true).await,
				Ok(Intent::Answer { text: text.into() })
			);
			let reply = r#"{"action":"answer","text":"Bratislava."}"#;
			assert!(matches!(
				intent::parse(reply.as_bytes()),
				Ok(Intent::Answer { .. })
			));
			let mut slow = Command::new("sleep");
			slow.arg("10");
			assert!(
				timeout(Duration::from_millis(50), classify(slow, input, false))
					.await
					.is_err()
			);
		});
	}

	#[test]
	#[ignore = "uses the signed-in ChatGPT account for one synthetic request"]
	fn live_codex() {
		let runtime = tokio::runtime::Builder::new_current_thread()
			.enable_all()
			.build()
			.unwrap();
		assert_eq!(
			runtime.block_on(codex("Prepni ma do Firefoxu", false)),
			Ok(Intent::Activate {
				window: "Firefox".into()
			})
		);
	}
}
