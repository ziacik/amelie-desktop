//! Offline, development-only request. No arbitrary argument or local result
//! travels across this boundary. A valid reply can only start another review.
use std::{env, io, path::Path, process::Stdio, time::Duration};
use tokio::{io::AsyncReadExt, process::Command, time::timeout};

const REQUEST: &[u8] = b"request_recent_cv\n";

pub(super) async fn request() -> bool {
	let root = Path::new(env!("CARGO_MANIFEST_DIR"));
	let Ok(exe) = env::current_exe() else {
		return false;
	};
	let Some(client) = env::var_os("AMELIE_RECENT_CLIENT") else {
		return false;
	};
	// Never rely on a working directory supplied by a launched application.
	// An installed or relocated shell has no development provider.
	if exe != root.join("target/debug/amelie-desktop") || !Path::new(&client).is_absolute() {
		return false;
	}
	let mut command = Command::new(root.join("scripts/test-codex-tools.sh"));
	command
		.arg("request")
		.current_dir(root)
		.env_clear()
		.env("PATH", "/usr/bin")
		.env("AMELIE_RECENT_CLIENT", client);
	matches!(
		timeout(Duration::from_secs(20), run(command)).await,
		Ok(Ok(true))
	)
}

async fn run(mut command: Command) -> io::Result<bool> {
	let mut child = command
		.kill_on_drop(true)
		.stdin(Stdio::null())
		.stdout(Stdio::piped())
		.stderr(Stdio::null())
		.spawn()?;
	let mut token = Vec::new();
	child
		.stdout
		.take()
		.unwrap()
		.take(REQUEST.len() as u64 + 1)
		.read_to_end(&mut token)
		.await?;
	Ok(token == REQUEST && child.wait().await?.success())
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn accept_one_complete_request_after_successful_exit_only() {
		let runtime = tokio::runtime::Builder::new_current_thread()
			.enable_all()
			.build()
			.unwrap();
		runtime.block_on(async {
			for (output, expected) in [
				("request_recent_cv\n", true),
				("request_recent_cv", false),
				("request_recent_cv\nrequest_recent_cv\n", false),
				("request_recent_cv /example\n", false),
				("request_other\n", false),
				("", false),
			] {
				let mut command = Command::new("/usr/bin/printf");
				command.args(["%s", output]);
				assert_eq!(run(command).await.unwrap(), expected);
			}
			let mut failed = Command::new("/usr/bin/sh");
			failed.args(["-c", "echo request_recent_cv && exit 1"]);
			assert!(!run(failed).await.unwrap());
			assert!(run(Command::new("/no-amelie-provider")).await.is_err());
			let mut slow = Command::new("/usr/bin/sleep");
			slow.arg("3");
			assert!(timeout(Duration::from_millis(50), run(slow)).await.is_err());
		});
	}

	#[test]
	fn the_review_matches_the_only_question_in_the_local_model() {
		let stub = include_str!("../../scripts/codex-tools.py");
		let query = format!("QUERY = \"{}\"", crate::recent::QUERY);
		assert!(stub.lines().any(|line| line == query));
	}
}
