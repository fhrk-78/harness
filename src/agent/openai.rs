//! An OpenAI-compatible provider: `POST {base_url}/chat/completions` with
//! `stream: true` and function tools, reading Server-Sent Events on a worker
//! thread and forwarding them as [`ProviderEvent`]s.

use std::io::{BufRead, BufReader};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde_json::{Value, json};
use tokio::sync::mpsc::UnboundedSender;

use super::{AgentMode, AgentProvider, ProviderConfig, ProviderEvent, ProviderMessage, ToolCall};

/// The system instructions sent to the model: the enabled built-in
/// segments, enabled user segments, the workspace's `AGENTS.md` and the
/// skill catalog.
pub(crate) fn system_prompt(
	agents_md: Option<&str>,
	skills_catalog: Option<&str>,
	prompt_settings: &crate::system_prompt::PromptSettings,
	mode: AgentMode,
) -> String {
	crate::system_prompt::compose(agents_md, skills_catalog, prompt_settings, mode)
}

/// The provider for any OpenAI-compatible Chat Completions endpoint.
pub struct OpenAiProvider {
	config: ProviderConfig,
}

impl OpenAiProvider {
	pub fn new(config: ProviderConfig) -> Self {
		Self { config }
	}
}

impl AgentProvider for OpenAiProvider {
	fn stream_turn(
		&self,
		messages: &[ProviderMessage],
		cancel: Arc<AtomicBool>,
		tx: UnboundedSender<ProviderEvent>,
	) {
		let config = self.config.clone();
		let messages = messages.to_vec();
		std::thread::spawn(move || {
			let send = |event: ProviderEvent| tx.send(event).is_ok();
			if let Err(error) = stream_openai(&config, &messages, &cancel, &tx) {
				if !cancel.load(Ordering::SeqCst) {
					let _ = send(ProviderEvent::Error(error));
				}
			}
		});
	}
}

/// Builds the Chat Completions request body, with the user's prompt segment
/// settings, `agents_md` (the workspace's `AGENTS.md`) and `skills_catalog`
/// (available skills) included in the system message. Tools are included
/// only in Action mode.
pub fn request_body(
	model: &str,
	agents_md: Option<&str>,
	skills_catalog: Option<&str>,
	prompt_settings: &crate::system_prompt::PromptSettings,
	mode: AgentMode,
	messages: &[ProviderMessage],
) -> Value {
	let mut out = vec![json!({
		"role": "system",
		"content": system_prompt(agents_md, skills_catalog, prompt_settings, mode),
	})];
	for message in messages {
		match message {
			ProviderMessage::User { content } => {
				out.push(json!({ "role": "user", "content": content }));
			}
			ProviderMessage::Assistant {
				content,
				tool_calls,
			} => {
				let mut object = json!({ "role": "assistant", "content": content });
				if !tool_calls.is_empty() {
					object["tool_calls"] = Value::Array(
						tool_calls
							.iter()
							.map(|call| {
								json!({
									"id": call.id,
									"type": "function",
									"function": {
										"name": call.name,
										"arguments": call.arguments,
									}
								})
							})
							.collect(),
					);
				}
				out.push(object);
			}
			ProviderMessage::Tool { call_id, content } => {
				out.push(json!({
					"role": "tool",
					"tool_call_id": call_id,
					"content": content,
				}));
			}
			ProviderMessage::Summary { content } => {
				out.push(json!({
					"role": "user",
					"content": super::summary_prompt(content),
				}));
			}
		}
	}
	let mut body = json!({
		"model": model,
		"stream": true,
		"messages": out,
	});
	if mode.tools_enabled() {
		body["tools"] = tools();
		body["tool_choice"] = json!("auto");
	}
	body
}

/// The function tools every OpenAI-compatible model is offered, in the flat
/// shape (name, description, parameters); each API wraps them as it needs.
pub(crate) fn tool_specs() -> Value {
	json!([
		{
			"name": "list_files",
			"description": "Lists files in the workspace, up to 200 entries.",
			"parameters": {
				"type": "object",
				"properties": {
					"path": {
						"type": "string",
						"description": "Folder relative to the workspace root (omit for the root)."
					}
				}
			}
		},
		{
			"name": "read_file",
			"description": "Reads a text file from the workspace.",
			"parameters": {
				"type": "object",
				"properties": {
					"path": { "type": "string", "description": "Path relative to the workspace root." }
				},
				"required": ["path"]
			}
		},
		{
			"name": "read_skill",
			"description": "Reads a skill's instructions from the available skills catalog. Omit path to read the skill's SKILL.md; pass a relative path to read a bundled file inside the skill's folder.",
			"parameters": {
				"type": "object",
				"properties": {
					"name": { "type": "string", "description": "The skill's name from the available skills catalog." },
					"path": { "type": "string", "description": "Optional path relative to the skill's folder (default: SKILL.md)." }
				},
				"required": ["name"]
			}
		},
		{
			"name": "write_file",
			"description": "Proposes creating or replacing a file with the given full content. The user must approve the change before it is written.",
			"parameters": {
				"type": "object",
				"properties": {
					"path": { "type": "string", "description": "Path relative to the workspace root." },
					"content": { "type": "string", "description": "The file's full new content." }
				},
				"required": ["path", "content"]
			}
		},
		{
			"name": "replace_in_file",
			"description": "Proposes replacing one exact occurrence of old_text with new_text in an existing file. The user must approve the change before it is written.",
			"parameters": {
				"type": "object",
				"properties": {
					"path": { "type": "string", "description": "Path relative to the workspace root." },
					"old_text": { "type": "string", "description": "The exact text to replace; it must occur exactly once." },
					"new_text": { "type": "string", "description": "The replacement text." }
				},
				"required": ["path", "old_text", "new_text"]
			}
		},
		{
			"name": "run_command",
			"description": "Proposes running a shell command in the workspace root (cmd /C on Windows, sh -c elsewhere). The user must approve it before it runs; its exit code, stdout and stderr are returned.",
			"parameters": {
				"type": "object",
				"properties": {
					"command": { "type": "string", "description": "The command line to run." }
				},
				"required": ["command"]
			}
		}
	])
}

/// The Chat Completions tools: each spec nested under `function`.
fn tools() -> Value {
	Value::Array(
		tool_specs()
			.as_array()
			.map(|specs| {
				specs
					.iter()
					.map(|spec| json!({ "type": "function", "function": spec }))
					.collect()
			})
			.unwrap_or_default(),
	)
}
fn stream_openai(
	config: &ProviderConfig,
	messages: &[ProviderMessage],
	cancel: &Arc<AtomicBool>,
	tx: &UnboundedSender<ProviderEvent>,
) -> Result<(), String> {
	let body = request_body(
		&config.model,
		config.agents_md.as_deref(),
		config.skills_catalog.as_deref(),
		&config.prompt_settings,
		config.mode,
		messages,
	)
	.to_string();
	let url = format!("{}/chat/completions", config.base_url.trim_end_matches('/'));
	let agent: ureq::Agent = ureq::Agent::config_builder()
		.http_status_as_error(false)
		.timeout_global(None)
		.timeout_connect(Some(Duration::from_secs(30)))
		.build()
		.into();
	let mut request = agent
		.post(&url)
		.header("Content-Type", "application/json")
		.header("Accept", "text/event-stream");
	let token = config.api_key.trim();
	if !token.is_empty() {
		request = request.header("Authorization", &format!("Bearer {token}"));
	}
	let mut response = request
		.send(body)
		.map_err(|error| format!("API に接続できません: {error}"))?;

	let status = response.status();
	if !status.is_success() {
		let text = response.body_mut().read_to_string().unwrap_or_default();
		let snippet: String = text.chars().take(500).collect();
		return Err(format!("API エラー ({status}): {snippet}"));
	}

	let reader = BufReader::new(response.into_body().into_reader());
	let mut accumulator = StreamAccumulator::default();
	for line in reader.lines() {
		if cancel.load(Ordering::SeqCst) {
			return Ok(());
		}
		let line = line.map_err(|error| format!("応答の読み取りに失敗しました: {error}"))?;
		let line = line.trim();
		let Some(data) = line.strip_prefix("data:") else {
			continue;
		};
		let data = data.trim();
		if data.is_empty() {
			continue;
		}
		if data == "[DONE]" {
			break;
		}
		match accumulator.apply_chunk(data) {
			Ok(Some(delta)) => {
				if tx.send(ProviderEvent::TextDelta(delta)).is_err() {
					return Ok(());
				}
			}
			Ok(None) => {}
			Err(error) => return Err(error),
		}
	}
	if cancel.load(Ordering::SeqCst) {
		return Ok(());
	}
	let tool_calls = accumulator.finish();
	if tool_calls.is_empty() {
		let _ = tx.send(ProviderEvent::Done);
	} else {
		let _ = tx.send(ProviderEvent::ToolCalls(tool_calls));
	}
	Ok(())
}

/// Fetches the model ids an OpenAI-compatible endpoint lists at
/// `GET {base_url}/models`.
pub fn fetch_models(base_url: &str, api_key: &str) -> Result<Vec<String>, String> {
	let base = base_url.trim().trim_end_matches('/');
	if base.is_empty() {
		return Err("ベースURLを入力してください".into());
	}
	let url = format!("{base}/models");
	let agent: ureq::Agent = ureq::Agent::config_builder()
		.http_status_as_error(false)
		.timeout_global(Some(Duration::from_secs(30)))
		.timeout_connect(Some(Duration::from_secs(15)))
		.build()
		.into();
	let mut request = agent.get(&url).header("Accept", "application/json");
	let token = api_key.trim();
	if !token.is_empty() {
		request = request.header("Authorization", &format!("Bearer {token}"));
	}
	let mut response = request
		.call()
		.map_err(|error| format!("モデル一覧を取得できません: {error}"))?;
	let status = response.status();
	let text = response.body_mut().read_to_string().unwrap_or_default();
	if !status.is_success() {
		let message = serde_json::from_str::<Value>(&text)
			.ok()
			.and_then(|value| {
				value
					.pointer("/error/message")
					.and_then(|message| message.as_str())
					.map(str::to_owned)
			})
			.unwrap_or_else(|| text.chars().take(200).collect());
		return Err(format!(
			"モデル一覧を取得できません (HTTP {status}): {message}"
		));
	}
	parse_models_response(&text)
}

/// Parses an OpenAI-compatible `GET /models` response
/// (`{ "data": [{ "id": "…" }] }`; also accepts `models[].id` / `name`),
/// returning the ids sorted and deduplicated.
pub fn parse_models_response(text: &str) -> Result<Vec<String>, String> {
	let value: Value = serde_json::from_str(text)
		.map_err(|error| format!("モデル一覧の応答が不正です: {error}"))?;
	let list = value
		.get("data")
		.and_then(|data| data.as_array())
		.or_else(|| value.get("models").and_then(|models| models.as_array()))
		.ok_or_else(|| "モデル一覧の応答に data がありません".to_string())?;
	let mut models = Vec::new();
	for item in list {
		let id = item
			.as_str()
			.map(str::to_owned)
			.or_else(|| item.get("id").and_then(|id| id.as_str()).map(str::to_owned))
			.or_else(|| {
				item.get("name")
					.and_then(|name| name.as_str())
					.map(str::to_owned)
			});
		if let Some(id) = id {
			let id = id.trim().to_string();
			if !id.is_empty() && !models.contains(&id) {
				models.push(id);
			}
		}
	}
	models.sort();
	Ok(models)
}

/// Accumulates the deltas of a streaming Chat Completions response.
#[derive(Debug, Default)]
pub struct StreamAccumulator {
	/// Tool calls by their `index`, as `(id, name, arguments)`.
	tool_calls: Vec<(String, String, String)>,
}

impl StreamAccumulator {
	/// Applies one `data:` JSON chunk; returns the text delta it carried, if any.
	pub fn apply_chunk(&mut self, data: &str) -> Result<Option<String>, String> {
		let value: Value =
			serde_json::from_str(data).map_err(|error| format!("応答 JSON が不正です: {error}"))?;
		if let Some(error) = value.get("error") {
			let message = error
				.get("message")
				.and_then(|m| m.as_str())
				.unwrap_or_else(|| "不明なエラー");
			return Err(format!("API エラー: {message}"));
		}
		let Some(choice) = value.get("choices").and_then(|c| c.get(0)) else {
			return Ok(None);
		};
		let Some(delta) = choice.get("delta") else {
			return Ok(None);
		};
		if let Some(tool_calls) = delta.get("tool_calls").and_then(|c| c.as_array()) {
			for call in tool_calls {
				let index = call.get("index").and_then(|i| i.as_u64()).unwrap_or(0) as usize;
				while self.tool_calls.len() <= index {
					self.tool_calls
						.push((String::new(), String::new(), String::new()));
				}
				let slot = &mut self.tool_calls[index];
				if let Some(id) = call.get("id").and_then(|i| i.as_str()) {
					if !id.is_empty() {
						slot.0 = id.to_string();
					}
				}
				if let Some(name) = call.pointer("/function/name").and_then(|n| n.as_str()) {
					slot.1.push_str(name);
				}
				if let Some(arguments) =
					call.pointer("/function/arguments").and_then(|a| a.as_str())
				{
					slot.2.push_str(arguments);
				}
			}
		}
		let content = delta
			.get("content")
			.and_then(|c| c.as_str())
			.filter(|c| !c.is_empty())
			.map(str::to_owned);
		Ok(content)
	}

	/// The tool calls the stream asked for, in `index` order.
	pub fn finish(self) -> Vec<ToolCall> {
		self.tool_calls
			.into_iter()
			.enumerate()
			.filter(|(_, (_, name, _))| !name.is_empty())
			.map(|(index, (id, name, arguments))| ToolCall {
				id: if id.is_empty() {
					format!("call_{index}")
				} else {
					id
				},
				name,
				arguments,
			})
			.collect()
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn parses_text_deltas_and_ignores_other_lines() {
		let mut accumulator = StreamAccumulator::default();
		let chunk = r#"{"choices":[{"delta":{"content":"Hello"}}]}"#;
		assert_eq!(
			accumulator.apply_chunk(chunk).unwrap(),
			Some("Hello".into())
		);
		let empty = r#"{"choices":[{"delta":{},"finish_reason":null}]}"#;
		assert_eq!(accumulator.apply_chunk(empty).unwrap(), None);
		assert!(accumulator.finish().is_empty());
	}

	#[test]
	fn joins_fragmented_tool_calls() {
		let mut accumulator = StreamAccumulator::default();
		for chunk in [
			r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"id":"call_a","type":"function","function":{"name":"write_file","arguments":""}}]}}]}"#,
			r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"{\"path\":\"a.txt\","}}]}}]}"#,
			r#"{"choices":[{"delta":{"tool_calls":[{"index":0,"function":{"arguments":"\"content\":\"hi\"}"}}]}}]}"#,
		] {
			assert_eq!(accumulator.apply_chunk(chunk).unwrap(), None);
		}
		let calls = accumulator.finish();
		assert_eq!(calls.len(), 1);
		assert_eq!(calls[0].id, "call_a");
		assert_eq!(calls[0].name, "write_file");
		assert_eq!(calls[0].arguments, r#"{"path":"a.txt","content":"hi"}"#);
	}

	#[test]
	fn reports_api_errors_in_the_stream() {
		let mut accumulator = StreamAccumulator::default();
		let error = accumulator
			.apply_chunk(r#"{"error":{"message":"invalid api key"}}"#)
			.unwrap_err();
		assert!(error.contains("invalid api key"), "{error}");
	}

	#[test]
	fn streams_sse_from_a_local_compatible_server() {
		use std::io::{Read, Write};
		use std::net::TcpListener;

		let listener = TcpListener::bind("127.0.0.1:0").unwrap();
		let addr = listener.local_addr().unwrap();
		let server = std::thread::spawn(move || {
			let (mut stream, _) = listener.accept().unwrap();
			let mut request = Vec::new();
			let mut buffer = [0u8; 4096];
			// Read headers and the whole body (Content-Length is always set).
			loop {
				let n = stream.read(&mut buffer).unwrap();
				if n == 0 {
					break;
				}
				request.extend_from_slice(&buffer[..n]);
				let text = String::from_utf8_lossy(&request);
				if let Some(head) = text.find("\r\n\r\n") {
					let length = text[..head]
						.lines()
						.find_map(|line| {
							line.to_ascii_lowercase()
								.strip_prefix("content-length:")
								.and_then(|v| v.trim().parse::<usize>().ok())
						})
						.unwrap_or(0);
					if request.len() >= head + 4 + length {
						break;
					}
				}
			}
			let body = String::from_utf8_lossy(&request).into_owned();
			assert!(
				body.starts_with("POST /v1/chat/completions HTTP/1.1"),
				"{body}"
			);
			assert!(body.contains("Bearer test-key"), "{body}");
			assert!(body.contains("\"stream\":true"), "{body}");
			let response_body = concat!(
				"data: {\"choices\":[{\"delta\":{\"content\":\"Hel\"}}]}\n\n",
				"data: {\"choices\":[{\"delta\":{\"content\":\"lo\"}}]}\n\n",
				"data: {\"choices\":[{\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"call_1\",\"type\":\"function\",\"function\":{\"name\":\"read_file\",\"arguments\":\"{\\\"path\\\":\\\"a.txt\\\"}\"}}]}}]}\n\n",
				"data: [DONE]\n\n",
			);
			write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                response_body.len(),
                response_body
            )
            .unwrap();
		});

		let provider = OpenAiProvider::new(ProviderConfig {
			base_url: format!("http://{addr}/v1"),
			api_key: "test-key".into(),
			model: "test-model".into(),
			agents_md: None,
			skills_catalog: None,
			prompt_settings: Default::default(),
			mode: AgentMode::Action,
		});
		let cancel = Arc::new(AtomicBool::new(false));
		let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
		let messages = vec![ProviderMessage::User {
			content: "hi".into(),
		}];
		provider.stream_turn(&messages, cancel, tx.clone());
		drop(tx);

		let mut events = Vec::new();
		while let Some(event) = rx.blocking_recv() {
			events.push(event);
		}
		server.join().unwrap();
		assert_eq!(events[0], ProviderEvent::TextDelta("Hel".into()));
		assert_eq!(events[1], ProviderEvent::TextDelta("lo".into()));
		match &events[2] {
			ProviderEvent::ToolCalls(calls) => {
				assert_eq!(calls.len(), 1);
				assert_eq!(calls[0].id, "call_1");
				assert_eq!(calls[0].name, "read_file");
				assert_eq!(calls[0].arguments, r#"{"path":"a.txt"}"#);
			}
			other => panic!("expected tool calls, got {other:?}"),
		}
		assert_eq!(events.len(), 3);
	}

	#[test]
	fn parses_models_lists_sorted_and_deduplicated() {
		let text =
			r#"{"object":"list","data":[{"id":"model-b"},{"id":"model-a"},{"id":"model-b"}]}"#;
		assert_eq!(
			parse_models_response(text).unwrap(),
			vec!["model-a", "model-b"]
		);
		let alt = r#"{"models":[{"name":"m2"},{"id":"m1"}]}"#;
		assert_eq!(parse_models_response(alt).unwrap(), vec!["m1", "m2"]);
		assert!(parse_models_response("{}").is_err());
		assert!(parse_models_response("not json").is_err());
	}

	#[test]
	fn fetches_models_from_a_local_compatible_server() {
		use std::io::{Read, Write};
		use std::net::TcpListener;

		let listener = TcpListener::bind("127.0.0.1:0").unwrap();
		let addr = listener.local_addr().unwrap();
		let server = std::thread::spawn(move || {
			let (mut stream, _) = listener.accept().unwrap();
			let mut buffer = [0u8; 4096];
			let n = stream.read(&mut buffer).unwrap();
			let request = String::from_utf8_lossy(&buffer[..n]).into_owned();
			assert!(request.starts_with("GET /v1/models HTTP/1.1"), "{request}");
			assert!(request.contains("Bearer test-key"), "{request}");
			let body = r#"{"object":"list","data":[{"id":"model-b"},{"id":"model-a"}]}"#;
			write!(
				stream,
				"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
				body.len(),
				body
			)
			.unwrap();
		});
		let models = fetch_models(&format!("http://{addr}/v1/"), "test-key").unwrap();
		server.join().unwrap();
		assert_eq!(models, vec!["model-a", "model-b"]);
	}

	#[test]
	fn request_body_maps_a_summary_to_a_user_message() {
		let messages = vec![ProviderMessage::Summary {
			content: "earlier work".into(),
		}];
		let body = request_body(
			"test-model",
			None,
			None,
			&Default::default(),
			AgentMode::Action,
			&messages,
		);
		assert_eq!(body["messages"][1]["role"], "user");
		let content = body["messages"][1]["content"].as_str().unwrap();
		assert!(content.contains("Summary of the earlier conversation"), "{content}");
		assert!(content.contains("earlier work"), "{content}");
	}

	#[test]
	fn request_body_maps_messages_and_tools() {
		let messages = vec![
			ProviderMessage::User {
				content: "hi".into(),
			},
			ProviderMessage::Assistant {
				content: "calling".into(),
				tool_calls: vec![ToolCall {
					id: "c1".into(),
					name: "read_file".into(),
					arguments: r#"{"path":"a"}"#.into(),
				}],
			},
			ProviderMessage::Tool {
				call_id: "c1".into(),
				content: "data".into(),
			},
		];
		let body = request_body(
			"test-model",
			None,
			None,
			&Default::default(),
			AgentMode::Action,
			&messages,
		);
		assert_eq!(body["model"], "test-model");
		assert_eq!(body["stream"], true);
		assert_eq!(body["messages"][0]["role"], "system");
		assert_eq!(
			body["messages"][2]["tool_calls"][0]["function"]["name"],
			"read_file"
		);
		assert_eq!(body["messages"][3]["tool_call_id"], "c1");
		assert_eq!(body["tools"].as_array().unwrap().len(), 6);
		assert!(
			body["tools"]
				.as_array()
				.unwrap()
				.iter()
				.any(|tool| tool["function"]["name"] == "read_skill")
		);
		assert_eq!(body["tool_choice"], "auto");

		// The workspace's AGENTS.md is appended to the system message.
		let with_agents = request_body(
			"test-model",
			Some("Always run the tests."),
			None,
			&Default::default(),
			AgentMode::Action,
			&messages,
		);
		let system = with_agents["messages"][0]["content"].as_str().unwrap();
		assert!(system.contains("Always run the tests."), "{system}");
		assert!(system.contains("# AGENTS.md"), "{system}");

		// User segments come before AGENTS.md; the skill catalog follows it.
		let mut settings = crate::system_prompt::PromptSettings::default();
		settings.segments.push(
			crate::system_prompt::new_segment("言語", "Reply in the user's language").unwrap(),
		);
		let with_skills = request_body(
			"test-model",
			Some("Always run the tests."),
			Some("# Skills\n\n<available_skills></available_skills>"),
			&settings,
			AgentMode::Action,
			&messages,
		);
		let system = with_skills["messages"][0]["content"].as_str().unwrap();
		let segment_at = system.find("Reply in the user's language").unwrap();
		let agents_at = system.find("# AGENTS.md").unwrap();
		let skills_at = system.find("# Skills").unwrap();
		assert!(segment_at < agents_at && agents_at < skills_at, "{system}");
		assert!(
			system.contains("<available_skills></available_skills>"),
			"{system}"
		);

		// Chat mode omits tools, tool_choice, the skill catalog and the
		// tool-oriented prompt segments, and uses the plain-chat segment.
		let chat = request_body(
			"test-model",
			Some("Always run the tests."),
			Some("# Skills\n\n<available_skills></available_skills>"),
			&settings,
			AgentMode::Chat,
			&messages,
		);
		assert!(chat.get("tools").is_none());
		assert!(chat.get("tool_choice").is_none());
		let system = chat["messages"][0]["content"].as_str().unwrap();
		assert!(
			system.starts_with(crate::system_prompt::CHAT_MODE_SEGMENT),
			"{system}"
		);
		assert!(system.contains("Reply in the user's language"), "{system}");
		assert!(system.contains("Always run the tests."), "{system}");
		assert!(!system.contains("# Skills"), "{system}");
	}
}
