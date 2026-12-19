//! An OpenAI-compatible Responses API provider: `POST {base_url}/responses`
//! with `stream: true` and function tools, reading Server-Sent Events on a
//! worker thread and forwarding them as [`ProviderEvent`]s.

use std::io::{BufRead, BufReader};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde_json::{Value, json};
use tokio::sync::mpsc::UnboundedSender;

use super::openai::{system_prompt, tool_specs};
use super::{AgentMode, AgentProvider, ProviderConfig, ProviderEvent, ProviderMessage, ToolCall};

/// The provider for any OpenAI-compatible Responses endpoint.
pub struct ResponsesProvider {
	config: ProviderConfig,
}

impl ResponsesProvider {
	pub fn new(config: ProviderConfig) -> Self {
		Self { config }
	}
}

impl AgentProvider for ResponsesProvider {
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
			if let Err(error) = stream_responses(&config, &messages, &cancel, &tx) {
				if !cancel.load(Ordering::SeqCst) {
					let _ = send(ProviderEvent::Error(error));
				}
			}
		});
	}
}

/// The Responses API tools: the flat specs with `type: "function"`.
fn tools() -> Value {
	Value::Array(
		tool_specs()
			.as_array()
			.map(|specs| {
				specs
					.iter()
					.map(|spec| {
						let mut object = spec.clone();
						if let Some(map) = object.as_object_mut() {
							map.insert("type".into(), json!("function"));
						}
						object
					})
					.collect()
			})
			.unwrap_or_default(),
	)
}

/// Builds the Responses API request body, with the user's prompt segment
/// settings, `agents_md` (the workspace's `AGENTS.md`) and `skills_catalog`
/// (available skills) included in `instructions`. Tools are included only in
/// Action mode.
pub fn request_body(
	model: &str,
	agents_md: Option<&str>,
	skills_catalog: Option<&str>,
	prompt_settings: &crate::system_prompt::PromptSettings,
	mode: AgentMode,
	messages: &[ProviderMessage],
) -> Value {
	let mut input = Vec::new();
	for message in messages {
		match message {
			ProviderMessage::User { content } => {
				input.push(json!({ "role": "user", "content": content }));
			}
			ProviderMessage::Assistant {
				content,
				tool_calls,
			} => {
				if !content.is_empty() {
					input.push(json!({ "role": "assistant", "content": content }));
				}
				for call in tool_calls {
					input.push(json!({
						"type": "function_call",
						"call_id": call.id,
						"name": call.name,
						"arguments": call.arguments,
					}));
				}
			}
			ProviderMessage::Tool { call_id, content } => {
				input.push(json!({
					"type": "function_call_output",
					"call_id": call_id,
					"output": content,
				}));
			}
			ProviderMessage::Summary { content } => {
				input.push(json!({
					"role": "user",
					"content": super::summary_prompt(content),
				}));
			}
		}
	}
	let mut body = json!({
		"model": model,
		"instructions": system_prompt(agents_md, skills_catalog, prompt_settings, mode),
		"input": input,
		"stream": true,
	});
	if mode.tools_enabled() {
		body["tools"] = tools();
	}
	body
}

fn stream_responses(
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
	let url = format!("{}/responses", config.base_url.trim_end_matches('/'));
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
	for (name, value) in &config.extra_headers {
		request = request.header(name.as_str(), value.as_str());
	}
	let mut response = request
		.send(body)
		.map_err(|error| format!("API に接続できません: {error}"))?;

	let status = response.status();
	if !status.is_success() {
		let text = response.body_mut().read_to_string().unwrap_or_default();
		let message = serde_json::from_str::<Value>(&text)
			.ok()
			.and_then(|value| {
				value
					.pointer("/error/message")
					.and_then(|message| message.as_str())
					.map(str::to_owned)
			})
			.unwrap_or_else(|| text.chars().take(500).collect());
		return Err(format!("API エラー ({status}): {message}"));
	}

	let reader = BufReader::new(response.into_body().into_reader());
	let mut accumulator = ResponsesAccumulator::default();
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
		match accumulator.apply_event(data) {
			Ok(Some(delta)) => {
				if tx.send(ProviderEvent::TextDelta(delta)).is_err() {
					return Ok(());
				}
			}
			Ok(None) => {}
			Err(error) => return Err(error),
		}
		if accumulator.is_complete() {
			break;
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

/// Accumulates the events of a streaming Responses API response.
#[derive(Debug, Default)]
pub struct ResponsesAccumulator {
	complete: bool,
	/// Function calls in the order they appeared:
	/// `(item_id, call_id, name, arguments)`.
	calls: Vec<(String, String, String, String)>,
}

impl ResponsesAccumulator {
	/// Whether the response reached `response.completed` (or `incomplete`).
	pub fn is_complete(&self) -> bool {
		self.complete
	}

	fn slot(&mut self, item_id: &str) -> &mut (String, String, String, String) {
		let index = match self.calls.iter().position(|call| call.0 == item_id) {
			Some(index) => index,
			None => {
				self.calls.push((
					item_id.to_string(),
					String::new(),
					String::new(),
					String::new(),
				));
				self.calls.len() - 1
			}
		};
		&mut self.calls[index]
	}

	fn apply_item(&mut self, item: &Value) {
		if item.get("type").and_then(|kind| kind.as_str()) != Some("function_call") {
			return;
		}
		let item_id = item
			.get("id")
			.and_then(|id| id.as_str())
			.unwrap_or("")
			.to_string();
		let call_id = item
			.get("call_id")
			.and_then(|id| id.as_str())
			.filter(|id| !id.is_empty())
			.map(str::to_owned);
		let name = item
			.get("name")
			.and_then(|name| name.as_str())
			.filter(|name| !name.is_empty())
			.map(str::to_owned);
		let arguments = item
			.get("arguments")
			.and_then(|arguments| arguments.as_str())
			.map(str::to_owned);
		let slot = self.slot(&item_id);
		if let Some(call_id) = call_id {
			slot.1 = call_id;
		}
		if let Some(name) = name {
			slot.2 = name;
		}
		if let Some(arguments) = arguments {
			slot.3 = arguments;
		}
	}

	/// Applies one `data:` JSON event; returns the text delta it carried, if any.
	pub fn apply_event(&mut self, data: &str) -> Result<Option<String>, String> {
		let value: Value =
			serde_json::from_str(data).map_err(|error| format!("応答 JSON が不正です: {error}"))?;
		let kind = value
			.get("type")
			.and_then(|kind| kind.as_str())
			.unwrap_or("");
		match kind {
			"response.output_text.delta" => Ok(value
				.get("delta")
				.and_then(|delta| delta.as_str())
				.filter(|delta| !delta.is_empty())
				.map(str::to_owned)),
			"response.output_item.added" | "response.output_item.done" => {
				if let Some(item) = value.get("item") {
					self.apply_item(item);
				}
				Ok(None)
			}
			"response.function_call_arguments.delta" => {
				let item_id = value
					.get("item_id")
					.and_then(|id| id.as_str())
					.unwrap_or("")
					.to_string();
				if let Some(delta) = value.get("delta").and_then(|delta| delta.as_str()) {
					self.slot(&item_id).3.push_str(delta);
				}
				Ok(None)
			}
			"response.function_call_arguments.done" => {
				let item_id = value
					.get("item_id")
					.and_then(|id| id.as_str())
					.unwrap_or("")
					.to_string();
				if let Some(arguments) = value.get("arguments").and_then(|a| a.as_str()) {
					self.slot(&item_id).3 = arguments.to_string();
				}
				Ok(None)
			}
			"response.completed" | "response.incomplete" => {
				self.complete = true;
				Ok(None)
			}
			"response.failed" => {
				let message = value
					.pointer("/response/error/message")
					.and_then(|message| message.as_str())
					.unwrap_or("応答に失敗しました");
				Err(format!("API エラー: {message}"))
			}
			"error" => {
				let message = value
					.get("message")
					.and_then(|message| message.as_str())
					.or_else(|| {
						value
							.pointer("/error/message")
							.and_then(|message| message.as_str())
					})
					.unwrap_or("不明なエラー");
				Err(format!("API エラー: {message}"))
			}
			_ => Ok(None),
		}
	}

	/// The function calls the stream produced, in order.
	pub fn finish(self) -> Vec<ToolCall> {
		self.calls
			.into_iter()
			.filter(|(_, _, name, _)| !name.is_empty())
			.enumerate()
			.map(|(index, (item_id, call_id, name, arguments))| ToolCall {
				id: if call_id.is_empty() {
					if item_id.is_empty() {
						format!("call_{index}")
					} else {
						item_id
					}
				} else {
					call_id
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
	fn request_body_maps_a_summary_to_an_input_message() {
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
		assert_eq!(body["input"][0]["role"], "user");
		let content = body["input"][0]["content"].as_str().unwrap();
		assert!(content.contains("Summary of the earlier conversation"), "{content}");
		assert!(content.contains("earlier work"), "{content}");
	}

	#[test]
	fn request_body_maps_messages_to_input_items() {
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
		assert!(body["instructions"].as_str().is_some());
		assert_eq!(body["input"][0]["role"], "user");
		assert_eq!(body["input"][1]["role"], "assistant");
		assert_eq!(body["input"][2]["type"], "function_call");
		assert_eq!(body["input"][2]["call_id"], "c1");
		assert_eq!(body["input"][3]["type"], "function_call_output");
		assert_eq!(body["input"][3]["output"], "data");
		assert_eq!(body["tools"][0]["type"], "function");
		assert_eq!(body["tools"][0]["name"], "list_files");
		assert_eq!(body["tools"].as_array().unwrap().len(), 6);
		assert!(
			body["tools"]
				.as_array()
				.unwrap()
				.iter()
				.any(|tool| tool["name"] == "read_skill")
		);

		// The workspace's AGENTS.md is appended to the instructions.
		let with_agents = request_body(
			"test-model",
			Some("Follow AGENTS.md."),
			None,
			&Default::default(),
			AgentMode::Action,
			&messages,
		);
		let instructions = with_agents["instructions"].as_str().unwrap();
		assert!(instructions.contains("Follow AGENTS.md."), "{instructions}");
		assert!(instructions.contains("# AGENTS.md"), "{instructions}");

		// User segments come before AGENTS.md; the skill catalog follows it.
		let mut settings = crate::system_prompt::PromptSettings::default();
		settings
			.segments
			.push(crate::system_prompt::new_segment("質問控えめ", "Don't ask too much").unwrap());
		let with_skills = request_body(
			"test-model",
			Some("Follow AGENTS.md."),
			Some("# Skills\n\n<available_skills></available_skills>"),
			&settings,
			AgentMode::Action,
			&messages,
		);
		let instructions = with_skills["instructions"].as_str().unwrap();
		let segment_at = instructions.find("Don't ask too much").unwrap();
		let agents_at = instructions.find("# AGENTS.md").unwrap();
		let skills_at = instructions.find("# Skills").unwrap();
		assert!(
			segment_at < agents_at && agents_at < skills_at,
			"{instructions}"
		);
		assert!(
			instructions.contains("<available_skills></available_skills>"),
			"{instructions}"
		);

		// Chat mode omits tools and the skill catalog.
		let chat = request_body(
			"test-model",
			Some("Follow AGENTS.md."),
			Some("# Skills\n\n<available_skills></available_skills>"),
			&settings,
			AgentMode::Chat,
			&messages,
		);
		assert!(chat.get("tools").is_none());
		let instructions = chat["instructions"].as_str().unwrap();
		assert!(
			instructions.starts_with(crate::system_prompt::CHAT_MODE_SEGMENT),
			"{instructions}"
		);
		assert!(
			instructions.contains("Don't ask too much"),
			"{instructions}"
		);
		assert!(!instructions.contains("# Skills"), "{instructions}");
	}

	#[test]
	fn accumulates_text_and_function_call_events() {
		let mut accumulator = ResponsesAccumulator::default();
		let text = accumulator
			.apply_event(r#"{"type":"response.output_text.delta","delta":"Hel"}"#)
			.unwrap();
		assert_eq!(text.as_deref(), Some("Hel"));
		accumulator
			.apply_event(
				r#"{"type":"response.output_item.added","item":{"id":"fc_1","type":"function_call","call_id":"call_1","name":"write_file","arguments":""}}"#,
			)
			.unwrap();
		accumulator
			.apply_event(
				r#"{"type":"response.function_call_arguments.delta","item_id":"fc_1","delta":"{\"path\":\"a.txt\","}"#,
			)
			.unwrap();
		accumulator
			.apply_event(
				r#"{"type":"response.function_call_arguments.delta","item_id":"fc_1","delta":"\"content\":\"hi\"}"}"#,
			)
			.unwrap();
		accumulator
			.apply_event(r#"{"type":"response.completed","response":{}}"#)
			.unwrap();
		assert!(accumulator.is_complete());
		let calls = accumulator.finish();
		assert_eq!(calls.len(), 1);
		assert_eq!(calls[0].id, "call_1");
		assert_eq!(calls[0].name, "write_file");
		assert_eq!(calls[0].arguments, r#"{"path":"a.txt","content":"hi"}"#);
	}

	#[test]
	fn reports_error_events() {
		let mut accumulator = ResponsesAccumulator::default();
		let error = accumulator
			.apply_event(r#"{"type":"response.failed","response":{"error":{"message":"bad key"}}}"#)
			.unwrap_err();
		assert!(error.contains("bad key"), "{error}");
		let error = accumulator
			.apply_event(r#"{"type":"error","message":"overloaded"}"#)
			.unwrap_err();
		assert!(error.contains("overloaded"), "{error}");
	}

	#[test]
	fn streams_from_a_local_compatible_server() {
		use std::io::{Read, Write};
		use std::net::TcpListener;

		let listener = TcpListener::bind("127.0.0.1:0").unwrap();
		let addr = listener.local_addr().unwrap();
		let server = std::thread::spawn(move || {
			let (mut stream, _) = listener.accept().unwrap();
			let mut request = Vec::new();
			let mut buffer = [0u8; 4096];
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
			assert!(body.starts_with("POST /v1/responses HTTP/1.1"), "{body}");
			assert!(body.contains("Bearer test-key"), "{body}");
			assert!(body.contains("x-opencode-session: ses_test"), "{body}");
			assert!(body.contains("\"stream\":true"), "{body}");
			let response_body = concat!(
				"event: response.output_text.delta\n",
				"data: {\"type\":\"response.output_text.delta\",\"delta\":\"Hi\"}\n\n",
				"event: response.output_item.added\n",
				"data: {\"type\":\"response.output_item.added\",\"item\":{\"id\":\"fc_1\",\"type\":\"function_call\",\"call_id\":\"call_1\",\"name\":\"read_file\",\"arguments\":\"\"}}\n\n",
				"event: response.function_call_arguments.delta\n",
				"data: {\"type\":\"response.function_call_arguments.delta\",\"item_id\":\"fc_1\",\"delta\":\"{\\\"path\\\":\\\"a.txt\\\"}\"}\n\n",
				"event: response.completed\n",
				"data: {\"type\":\"response.completed\",\"response\":{}}\n\n",
			);
			write!(
				stream,
				"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
				response_body.len(),
				response_body
			)
			.unwrap();
		});

		let provider = ResponsesProvider::new(ProviderConfig {
			base_url: format!("http://{addr}/v1"),
			api_key: "test-key".into(),
			model: "test-model".into(),
			agents_md: None,
			skills_catalog: None,
			prompt_settings: Default::default(),
			mode: AgentMode::Action,
			extra_headers: vec![("x-opencode-session".into(), "ses_test".into())],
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
		assert_eq!(events[0], ProviderEvent::TextDelta("Hi".into()));
		match &events[1] {
			ProviderEvent::ToolCalls(calls) => {
				assert_eq!(calls.len(), 1);
				assert_eq!(calls[0].id, "call_1");
				assert_eq!(calls[0].name, "read_file");
				assert_eq!(calls[0].arguments, r#"{"path":"a.txt"}"#);
			}
			other => panic!("expected tool calls, got {other:?}"),
		}
		assert_eq!(events.len(), 2);
	}
}
