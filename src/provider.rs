use serde::Deserialize;
use std::time::Duration;

#[derive(Clone, Copy)]
pub enum Planner {
	Fixture,
	Llama,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Intent {
	ActivateFirefox,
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
					Ok(Intent::ActivateFirefox)
				} else {
					Err("Pre tento text nie je pripravený skúšobný návrh.")
				}
			}
			Self::Llama => llama(&input, 8080, Duration::from_secs(15)).await,
		}
	}
}

const INVALID: &str = "Model nevrátil podporovaný návrh. Skús požiadať o aktiváciu Firefoxu.";
const OFFLINE: &str = "Lokálny model neodpovedá. Skontroluj llama-server.";
const INSTRUCTION: &str = "Classify the user's Slovak request. Reply only ACTIVATE_FIREFOX if they want to focus an existing Firefox window. For everything else reply NONE.";

#[derive(Deserialize)]
struct Completion {
	choices: [Choice; 1],
}

#[derive(Deserialize)]
struct Choice {
	finish_reason: String,
	message: Message,
}

#[derive(Deserialize)]
struct Message {
	content: String,
	tool_calls: Option<serde_json::Value>,
	function_call: Option<serde_json::Value>,
}

fn parse(body: &[u8]) -> Plan {
	let Completion { choices: [choice] } = serde_json::from_slice(body).map_err(|_| INVALID)?;
	let message = choice.message;
	if choice.finish_reason == "stop"
		&& message.tool_calls.is_none()
		&& message.function_call.is_none()
		&& message.content.trim() == "ACTIVATE_FIREFOX"
	{
		Ok(Intent::ActivateFirefox)
	} else {
		Err(INVALID)
	}
}

async fn llama(input: &str, port: u16, timeout: Duration) -> Plan {
	let client = reqwest::Client::builder()
		.no_proxy()
		.redirect(reqwest::redirect::Policy::none())
		.timeout(timeout)
		.build()
		.map_err(|_| OFFLINE)?;
	let mut response = client
		.post(format!("http://127.0.0.1:{port}/v1/chat/completions"))
		.json(&serde_json::json!({
			"messages": [
				{"role":"system","content":INSTRUCTION},
				{"role":"user","content":input}
			],
			"temperature":0, "max_tokens":16, "stream":false
		}))
		.send()
		.await
		.map_err(|_| OFFLINE)?;
	if !response.status().is_success() {
		return Err(OFFLINE);
	}
	let mut body = Vec::new();
	while let Some(chunk) = response.chunk().await.map_err(|_| OFFLINE)? {
		if body.len() + chunk.len() > 16384 {
			return Err(INVALID);
		}
		body.extend_from_slice(&chunk);
	}
	parse(&body)
}

#[cfg(test)]
mod tests {
	use super::*;
	use std::{
		io::{BufRead, BufReader, Read, Write},
		net::TcpListener,
	};

	const OK: &str =
		r#"{"choices":[{"finish_reason":"stop","message":{"content":"ACTIVATE_FIREFOX"}}]}"#;

	#[test]
	fn only_complete_single_intent_is_accepted() {
		for response in [
			"oops".into(),
			OK.replace("stop", "length"),
			OK.replace("ACTIVATE_FIREFOX", "MOVE_WINDOW"),
			OK.replace("ACTIVATE_FIREFOX", "ACTIVATE_FIREFOX; sh"),
			OK.replace("\"content\"", "\"tool_calls\":[{}],\"content\""),
			OK.replace("\"content\"", "\"function_call\":{},\"content\""),
			format!("{OK} extra"),
		] {
			assert_eq!(parse(response.as_bytes()), Err(INVALID));
		}
	}

	#[test]
	fn loopback_receives_only_instruction_and_explicit_input() {
		let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
		let port = listener.local_addr().unwrap().port();
		let input = "Prepni na \"Firefox\"";
		let server = std::thread::spawn(move || {
			let (mut stream, _) = listener.accept().unwrap();
			stream
				.set_read_timeout(Some(Duration::from_secs(3)))
				.unwrap();
			let mut reader = BufReader::new(&stream);
			let mut headers = reader.by_ref().lines().map(Result::unwrap);
			assert_eq!(
				headers.next().unwrap(),
				"POST /v1/chat/completions HTTP/1.1"
			);
			let mut length = 0;
			for header in headers.take_while(|line| !line.is_empty()) {
				if let Some(size) = header.to_lowercase().strip_prefix("content-length: ") {
					length = size.parse().unwrap();
				}
			}
			let mut body = vec![0; length];
			reader.read_exact(&mut body).unwrap();
			assert_eq!(
				serde_json::from_slice::<serde_json::Value>(&body).unwrap(),
				serde_json::json!({
				"messages":[{"role":"system","content":INSTRUCTION},{"role":"user","content":input}],
				"temperature":0,"max_tokens":16,"stream":false
				})
			);
			write!(
				stream,
				"HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{OK}",
				OK.len()
			)
			.unwrap();
		});
		let runtime = tokio::runtime::Builder::new_current_thread()
			.enable_all()
			.build()
			.unwrap();
		assert_eq!(
			runtime.block_on(llama(input, port, Duration::from_secs(3))),
			Ok(Intent::ActivateFirefox)
		);
		server.join().unwrap();
	}

	#[test]
	fn silent_server_times_out() {
		let listener = TcpListener::bind(("127.0.0.1", 0)).unwrap();
		let port = listener.local_addr().unwrap().port();
		let runtime = tokio::runtime::Builder::new_current_thread()
			.enable_all()
			.build()
			.unwrap();
		assert_eq!(
			runtime.block_on(llama("Firefox", port, Duration::from_millis(50))),
			Err(OFFLINE)
		);
		listener.set_nonblocking(true).unwrap();
		assert!(listener.accept().is_ok());
	}
}
