//! Unit tests for the `genai_provider` module.

use super::*;
use genai::chat::ChatRole;
use std::io::{Read, Write};
use std::net::TcpListener;

fn test_client(kind: AdapterKind, addr: std::net::SocketAddr) -> Client {
	Client::builder()
		.append_provider_config(
			kind,
			(
				genai::resolver::Endpoint::from_owned(format!("http://{addr}/v1/")),
				AuthData::from_single("test-key"),
			),
		)
		.build()
		.unwrap()
}

fn base_config() -> ProviderConfig {
	ProviderConfig {
		kind: AdapterKind::OpenAI,
		model: "test-model".into(),
		api_keys: BTreeMap::new(),
		agents_md: None,
		skills_catalog: None,
		prompt_settings: Default::default(),
		goal: None,
		todos: Vec::new(),
		mode: AgentMode::Action,
		mcp_tools: Vec::new(),
		tool_scope: ToolScope::All,
		custom_endpoint: None,
	}
}

#[test]
fn parses_provider_keys_and_aliases() {
	assert_eq!(parse_adapter_key("openai"), Some(AdapterKind::OpenAI));
	assert_eq!(parse_adapter_key("XAI"), Some(AdapterKind::Xai));
	assert_eq!(
		parse_adapter_key("openrouter"),
		Some(AdapterKind::OpenRouter)
	);
	assert_eq!(
		parse_adapter_key("opencode-go"),
		Some(AdapterKind::OpenCodeGo)
	);
	assert_eq!(parse_adapter_key("qwen"), Some(AdapterKind::QwenCloud));
	assert_eq!(parse_adapter_key("unknown"), None);
	assert_eq!(adapter_key(AdapterKind::OpenRouter), "open_router");
	assert_eq!(adapter_label_from_key("xai"), "Xai");
	assert_eq!(adapter_label_from_key("unknown"), "unknown");
	assert!(all_adapters().contains(&AdapterKind::Xai));
	assert_eq!(adapter_env_name(AdapterKind::Groq), Some("GROQ_API_KEY"));
}

#[test]
fn stores_api_key_overrides_on_the_genai_client() {
	let mut keys = BTreeMap::new();
	keys.insert("openai".to_string(), "override-key".to_string());
	let client = build_client(&keys).unwrap();
	let target =
		block_on(client.resolve_service_target(ModelIden::new(AdapterKind::OpenAI, "m"))).unwrap();
	assert!(matches!(target.auth, AuthData::Key(key) if key == "override-key"));

	let default_client = build_client(&BTreeMap::new()).unwrap();
	let target =
		block_on(default_client.resolve_service_target(ModelIden::new(AdapterKind::OpenAI, "m")))
			.unwrap();
	assert!(matches!(target.auth, AuthData::FromEnv(name) if name == "OPENAI_API_KEY"));
}

#[test]
fn builds_custom_endpoint_clients_with_the_provider_token() {
	use crate::core::custom_provider::CustomProviderApi;
	let client = build_custom_client(
		CustomProviderApi::OpenAi,
		"https://gateway.test/v1/",
		"custom-key",
	)
	.unwrap();
	let target =
		block_on(client.resolve_service_target(ModelIden::new(AdapterKind::OpenAI, "model-a")))
			.unwrap();
	assert_eq!(target.endpoint.base_url(), "https://gateway.test/v1/");
	assert!(target.model.model_name.as_str() == "model-a");
	assert!(matches!(target.auth, AuthData::Key(key) if key == "custom-key"));

	// Empty keys use a placeholder token because the OpenAI adapter
	// requires auth data; local servers that need no auth ignore it.
	let client =
		build_custom_client(CustomProviderApi::OpenAi, "http://localhost:11434/v1", "").unwrap();
	let target =
		block_on(client.resolve_service_target(ModelIden::new(AdapterKind::OpenAI, "local")))
			.unwrap();
	assert_eq!(target.endpoint.base_url(), "http://localhost:11434/v1/");
	assert!(matches!(target.auth, AuthData::Key(key) if key == "local"));

	// Gemini custom providers use genai's Gemini adapter with the same
	// trailing-slash endpoint and the provider key.
	let client = build_custom_client(
		CustomProviderApi::Gemini,
		"https://generativelanguage.googleapis.com/v1beta",
		"gemini-key",
	)
	.unwrap();
	let target = block_on(
		client.resolve_service_target(ModelIden::new(AdapterKind::Gemini, "gemini-2.5-flash")),
	)
	.unwrap();
	assert_eq!(
		target.endpoint.base_url(),
		"https://generativelanguage.googleapis.com/v1beta/"
	);
	assert!(matches!(target.auth, AuthData::Key(key) if key == "gemini-key"));

	// Claude custom providers use genai's Anthropic adapter with the same
	// trailing-slash endpoint and the provider key.
	let client = build_custom_client(
		CustomProviderApi::Claude,
		"https://api.anthropic.com/v1",
		"claude-key",
	)
	.unwrap();
	let target = block_on(
		client.resolve_service_target(ModelIden::new(AdapterKind::Anthropic, "claude-sonnet-4-5")),
	)
	.unwrap();
	assert_eq!(target.endpoint.base_url(), "https://api.anthropic.com/v1/");
	assert!(matches!(target.auth, AuthData::Key(key) if key == "claude-key"));
}

#[test]
fn builds_chat_request_with_summary_tools_and_tool_results() {
	let mut config = base_config();
	config.agents_md = Some("Follow AGENTS.md.".into());
	config.skills_catalog = Some("# Skills\n\n<available_skills></available_skills>".into());
	config
		.prompt_settings
		.segments
		.push(crate::core::system_prompt::new_segment("質問控えめ", "Don't ask too much").unwrap());
	let messages = vec![
		ProviderMessage::User {
			content: "hi".into(),
			attachments: Vec::new(),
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
		ProviderMessage::Summary {
			content: "earlier".into(),
		},
	];
	let request = build_chat_request(&config, &messages);
	let system = request.system.as_deref().unwrap();
	assert!(system.contains("Don't ask too much"), "{system}");
	assert!(system.contains("Follow AGENTS.md."), "{system}");
	assert!(system.contains("# Skills"), "{system}");
	let tools = request.tools.as_ref().unwrap();
	assert_eq!(tools.len(), 11);
	assert!(tools.iter().any(|tool| tool.name.as_str() == "set_goal"));
	assert!(tools.iter().any(|tool| tool.name.as_str() == "set_todo"));
	assert!(tools.iter().any(|tool| tool.name.as_str() == "ask_user"));
	assert!(tools.iter().any(|tool| tool.name.as_str() == "subagent"));
	assert!(tools.iter().any(|tool| tool.name.as_str() == "read_skill"));
	assert!(
		tools
			.iter()
			.any(|tool| tool.name.as_str() == "search_files")
	);

	// MCP tools are appended in Action mode only.
	config.mcp_tools.push(crate::agent::mcp::McpToolSpec {
		exposed_name: "mcp__mock__echo".into(),
		server: "mock".into(),
		tool: "echo".into(),
		description: "Echoes text (MCP server: mock)".into(),
		schema: serde_json::json!({
			"type": "object",
			"properties": { "text": { "type": "string" } }
		}),
	});
	let request = build_chat_request(&config, &messages);
	let tools = request.tools.as_ref().unwrap();
	assert_eq!(tools.len(), 12);
	let mcp_tool = tools
		.iter()
		.find(|tool| tool.name.as_str() == "mcp__mock__echo")
		.expect("MCP tool");
	assert!(
		mcp_tool
			.description
			.as_deref()
			.is_some_and(|text| text.contains("mock"))
	);
	assert_eq!(
		mcp_tool
			.schema
			.as_ref()
			.and_then(|schema| schema.get("properties"))
			.and_then(|properties| properties.get("text")),
		Some(&serde_json::json!({ "type": "string" }))
	);
	assert_eq!(request.messages.len(), 4);
	assert_eq!(request.messages[0].role, ChatRole::User);
	assert_eq!(request.messages[0].content.first_text(), Some("hi"));
	assert_eq!(request.messages[1].role, ChatRole::Assistant);
	assert_eq!(request.messages[1].content.first_text(), Some("calling"));
	let calls = request.messages[1].content.tool_calls();
	assert_eq!(calls.len(), 1);
	assert_eq!(calls[0].fn_name, "read_file");
	assert_eq!(calls[0].fn_arguments, serde_json::json!({"path": "a"}));
	assert_eq!(request.messages[2].role, ChatRole::Tool);
	let responses = request.messages[2].content.tool_responses();
	assert_eq!(responses.len(), 1);
	assert_eq!(responses[0].call_id, "c1");
	assert_eq!(responses[0].content, "data");
	assert_eq!(request.messages[3].role, ChatRole::User);
	let summary = request.messages[3].content.first_text().unwrap();
	assert!(summary.contains("Summary of the earlier conversation"));
	assert!(summary.contains("earlier"));

	// `@` mention attachments are appended to the user message text.
	let attached = vec![ProviderMessage::User {
		content: "look at this".into(),
		attachments: vec![crate::core::mentions::ContextAttachment::new(
			"@/README.md",
			"# Readme\n",
		)],
	}];
	let request = build_chat_request(&config, &attached);
	let text = request.messages[0].content.first_text().unwrap();
	assert!(text.starts_with("look at this"), "{text}");
	assert!(
		text.contains("[Attached context: @/README.md]\n# Readme"),
		"{text}"
	);

	let mut chat = config.clone();
	chat.mode = AgentMode::Chat;
	let request = build_chat_request(&chat, &messages);
	assert!(request.tools.is_none());
	let system = request.system.as_deref().unwrap();
	assert!(system.starts_with(crate::core::system_prompt::CHAT_MODE_SEGMENT));
	assert!(!system.contains("# Skills"));
	assert!(system.contains("Don't ask too much"));

	// Read-only sub-agent scope: only the read-only built-in tools, no
	// mutating tools and no MCP tools.
	let mut subagent = config.clone();
	subagent.tool_scope = ToolScope::ReadOnly;
	let request = build_chat_request(&subagent, &messages);
	let tools = request.tools.as_ref().unwrap();
	let names: Vec<&str> = tools.iter().map(|tool| tool.name.as_str()).collect();
	assert_eq!(
		names,
		vec!["list_files", "search_files", "read_file", "read_skill"]
	);
	assert!(!names.contains(&"ask_user"));
	assert!(!names.contains(&"write_file"));
	assert!(!names.contains(&"run_command"));
	assert!(!names.contains(&"mcp__mock__echo"));
}

#[test]
fn adds_opencode_go_session_header_and_sends_it_on_chat_requests() {
	let options = with_opencode_go_session(
		AdapterKind::OpenCodeGo,
		None,
		ChatOptions::default().with_capture_tool_calls(true),
	);
	let session = options
		.extra_headers
		.as_ref()
		.and_then(|headers| {
			headers
				.iter()
				.find(|(name, _)| name.as_str() == "x-opencode-session")
				.map(|(_, value)| value.clone())
		})
		.expect("x-opencode-session header");
	assert!(session.starts_with("ses_"));
	let again = with_opencode_go_session(AdapterKind::OpenCodeGo, None, ChatOptions::default());
	assert!(again.extra_headers.as_ref().is_some_and(|headers| {
		headers
			.iter()
			.any(|(name, value)| name.as_str() == "x-opencode-session" && value == &session)
	}));
	let openai = with_opencode_go_session(AdapterKind::OpenAI, None, ChatOptions::default());
	assert!(openai.extra_headers.is_none());

	// A custom provider configured with the OpenCode Go endpoint also
	// receives the required session header, while other endpoints do not.
	let custom = with_opencode_go_session(
		AdapterKind::OpenAI,
		Some("https://opencode.ai/inference/go/v1/"),
		ChatOptions::default(),
	);
	assert!(custom.extra_headers.is_some());
	let other_custom = with_opencode_go_session(
		AdapterKind::OpenAI,
		Some("https://api.openai.com/v1"),
		ChatOptions::default(),
	);
	assert!(other_custom.extra_headers.is_none());
	assert!(is_opencode_go_endpoint(
		"https://opencode.ai/inference/go/v1"
	));
	assert!(!is_opencode_go_endpoint(
		"https://opencode.ai/inference/openai/v1"
	));
	assert!(!is_opencode_go_endpoint(
		"https://example.test/inference/go/v1"
	));

	// Verify the real HTTP request carries the header through genai.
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
		let raw = String::from_utf8_lossy(&request).into_owned();
		assert!(
			raw.starts_with("POST /v1/chat/completions HTTP/1.1"),
			"{raw}"
		);
		assert!(
			raw.to_ascii_lowercase()
				.contains("x-opencode-session: ses_"),
			"{raw}"
		);
		let response_body = r#"{"id":"chatcmpl-test","object":"chat.completion","created":0,"model":"glm-5","choices":[{"index":0,"message":{"role":"assistant","content":"Hi"},"finish_reason":"stop"}]}"#;
		write!(
			stream,
			"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
			response_body.len(),
			response_body
		)
		.unwrap();
	});
	let client = test_client(AdapterKind::OpenCodeGo, addr);
	let answer =
		complete_text_with_client(&client, AdapterKind::OpenCodeGo, None, "glm-5", "hello")
			.unwrap();
	server.join().unwrap();
	assert_eq!(answer, "Hi");
}

#[test]
fn sends_opencode_go_session_for_custom_provider_streaming_and_completion() {
	let custom_url = "https://opencode.ai/inference/go/v1";

	// Streaming chat through a custom provider pointing at OpenCode Go.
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
		let raw = String::from_utf8_lossy(&request).into_owned();
		assert!(
			raw.starts_with("POST /v1/chat/completions HTTP/1.1"),
			"{raw}"
		);
		assert!(
			raw.to_ascii_lowercase()
				.contains("x-opencode-session: ses_"),
			"{raw}"
		);
		let body = concat!(
			"data: {\"id\":\"chatcmpl-1\",\"object\":\"chat.completion.chunk\",\"created\":0,\"model\":\"test-model\",\"choices\":[{\"index\":0,\"delta\":{\"role\":\"assistant\",\"content\":\"Hi\"},\"finish_reason\":null}]}\n\n",
			"data: {\"id\":\"chatcmpl-1\",\"object\":\"chat.completion.chunk\",\"created\":0,\"model\":\"test-model\",\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}]}\n\n",
			"data: [DONE]\n\n",
		);
		write!(
			stream,
			"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
			body.len(),
			body
		)
		.unwrap();
	});
	let mut config = base_config();
	config.model = "test-model".into();
	config.custom_endpoint = Some(crate::agent::CustomEndpoint {
		base_url: custom_url.into(),
		api_key: "sk-custom".into(),
		api: crate::core::custom_provider::CustomProviderApi::OpenAi,
	});
	let client = test_client(AdapterKind::OpenAI, addr);
	let provider = GenaiProvider::with_client(config, client);
	let cancel = Arc::new(AtomicBool::new(false));
	let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
	let messages = vec![ProviderMessage::User {
		content: "hi".into(),
		attachments: Vec::new(),
	}];
	provider.stream_turn(&messages, cancel, tx.clone());
	drop(tx);
	let mut events = Vec::new();
	while let Some(event) = rx.blocking_recv() {
		events.push(event);
	}
	server.join().unwrap();
	assert_eq!(events[0], ProviderEvent::TextDelta("Hi".into()));
	assert_eq!(events[1], ProviderEvent::Done);

	// Helper completions (title/judge/compact) with a custom endpoint.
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
		let raw = String::from_utf8_lossy(&request).into_owned();
		assert!(
			raw.to_ascii_lowercase()
				.contains("x-opencode-session: ses_"),
			"{raw}"
		);
		let body = r#"{"id":"chatcmpl-test","object":"chat.completion","created":0,"model":"test-model","choices":[{"index":0,"message":{"role":"assistant","content":"Hi"},"finish_reason":"stop"}]}"#;
		write!(
			stream,
			"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
			body.len(),
			body
		)
		.unwrap();
	});
	let client = test_client(AdapterKind::OpenAI, addr);
	let answer = complete_text_with_client(
		&client,
		AdapterKind::OpenAI,
		Some(custom_url),
		"test-model",
		"hello",
	)
	.unwrap();
	server.join().unwrap();
	assert_eq!(answer, "Hi");
}

#[test]
fn completes_text_through_a_gemini_custom_endpoint() {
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
		let raw = String::from_utf8_lossy(&request).into_owned();
		assert!(
			raw.starts_with("POST /v1beta/models/gemini-2.5-flash:generateContent HTTP/1.1"),
			"{raw}"
		);
		assert!(
			raw.to_ascii_lowercase()
				.contains("x-goog-api-key: gemini-key"),
			"{raw}"
		);
		let body = r#"{"candidates":[{"content":{"role":"model","parts":[{"text":"Hi"}]}}]}"#;
		write!(
			stream,
			"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
			body.len(),
			body
		)
		.unwrap();
	});
	let client = Client::builder()
		.append_provider_config(
			AdapterKind::Gemini,
			(
				genai::resolver::Endpoint::from_owned(format!("http://{addr}/v1beta/")),
				AuthData::from_single("gemini-key"),
			),
		)
		.build()
		.unwrap();
	let answer = complete_text_with_client(
		&client,
		AdapterKind::Gemini,
		None,
		"gemini-2.5-flash",
		"hello",
	)
	.unwrap();
	server.join().unwrap();
	assert_eq!(answer, "Hi");
}

#[test]
fn completes_text_through_a_claude_custom_endpoint() {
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
		let raw = String::from_utf8_lossy(&request).into_owned();
		assert!(raw.starts_with("POST /v1/messages HTTP/1.1"), "{raw}");
		let lower = raw.to_ascii_lowercase();
		assert!(lower.contains("x-api-key: claude-key"), "{raw}");
		assert!(lower.contains("anthropic-version: 2023-06-01"), "{raw}");
		assert!(!lower.contains("authorization:"), "{raw}");
		assert!(raw.contains("\"model\":\"claude-sonnet-4-5\""), "{raw}");
		let body = r#"{"id":"msg_1","type":"message","role":"assistant","model":"claude-sonnet-4-5","content":[{"type":"text","text":"Hi"}],"stop_reason":"end_turn","usage":{"input_tokens":10,"output_tokens":2}}"#;
		write!(
			stream,
			"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
			body.len(),
			body
		)
		.unwrap();
	});
	let client = Client::builder()
		.append_provider_config(
			AdapterKind::Anthropic,
			(
				genai::resolver::Endpoint::from_owned(format!("http://{addr}/v1/")),
				AuthData::from_single("claude-key"),
			),
		)
		.build()
		.unwrap();
	let answer = complete_text_with_client(
		&client,
		AdapterKind::Anthropic,
		None,
		"claude-sonnet-4-5",
		"hello",
	)
	.unwrap();
	server.join().unwrap();
	assert_eq!(answer, "Hi");
}

#[test]
fn sends_claude_custom_provider_streaming_requests() {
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
		let raw = String::from_utf8_lossy(&request).into_owned();
		assert!(raw.starts_with("POST /v1/messages HTTP/1.1"), "{raw}");
		let lower = raw.to_ascii_lowercase();
		assert!(lower.contains("x-api-key: claude-key"), "{raw}");
		assert!(lower.contains("anthropic-version: 2023-06-01"), "{raw}");
		assert!(raw.contains("\"stream\":true"), "{raw}");
		let body = concat!(
			"event: message_start\ndata: {\"type\":\"message_start\",\"message\":{\"id\":\"msg_1\",\"type\":\"message\",\"role\":\"assistant\",\"model\":\"claude-sonnet-4-5\",\"content\":[],\"stop_reason\":null,\"usage\":{\"input_tokens\":10,\"output_tokens\":1}}}\n\n",
			"event: content_block_start\ndata: {\"type\":\"content_block_start\",\"index\":0,\"content_block\":{\"type\":\"text\",\"text\":\"\"}}\n\n",
			"event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"Hi\"}}\n\n",
			"event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\" there\"}}\n\n",
			"event: content_block_stop\ndata: {\"type\":\"content_block_stop\",\"index\":0}\n\n",
			"event: message_delta\ndata: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"end_turn\"},\"usage\":{\"output_tokens\":3}}\n\n",
			"event: message_stop\ndata: {\"type\":\"message_stop\"}\n\n",
		);
		write!(
			stream,
			"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
			body.len(),
			body
		)
		.unwrap();
	});
	let client = Client::builder()
		.append_provider_config(
			AdapterKind::Anthropic,
			(
				genai::resolver::Endpoint::from_owned(format!("http://{addr}/v1/")),
				AuthData::from_single("claude-key"),
			),
		)
		.build()
		.unwrap();
	let mut config = base_config();
	config.kind = AdapterKind::Anthropic;
	config.model = "claude-sonnet-4-5".into();
	config.custom_endpoint = Some(crate::agent::CustomEndpoint {
		base_url: format!("http://{addr}/v1"),
		api_key: "claude-key".into(),
		api: crate::core::custom_provider::CustomProviderApi::Claude,
	});
	let provider = GenaiProvider::with_client(config, client);
	let cancel = Arc::new(AtomicBool::new(false));
	let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
	let messages = vec![ProviderMessage::User {
		content: "hi".into(),
		attachments: Vec::new(),
	}];
	provider.stream_turn(&messages, cancel, tx.clone());
	drop(tx);
	let mut events = Vec::new();
	while let Some(event) = rx.blocking_recv() {
		events.push(event);
	}
	server.join().unwrap();
	assert_eq!(events[0], ProviderEvent::TextDelta("Hi".into()));
	assert_eq!(events[1], ProviderEvent::TextDelta(" there".into()));
	assert_eq!(events[2], ProviderEvent::Done);
}

#[test]
fn sends_gemini_custom_provider_requests_with_the_goog_api_key_header() {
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
		let raw = String::from_utf8_lossy(&request).into_owned();
		assert!(
			raw.starts_with(
				"POST /v1beta/models/gemini-2.5-flash:streamGenerateContent?alt=sse HTTP/1.1"
			),
			"{raw}"
		);
		let lower = raw.to_ascii_lowercase();
		assert!(lower.contains("x-goog-api-key: gemini-key"), "{raw}");
		assert!(!lower.contains("authorization:"), "{raw}");
		let body = concat!(
			"data: {\"candidates\":[{\"content\":{\"role\":\"model\",\"parts\":[{\"text\":\"Hi\"}]}}]}\n\n",
			"data: {\"candidates\":[{\"content\":{\"role\":\"model\",\"parts\":[{\"text\":\" there\"}]},\"finishReason\":\"STOP\"}]}\n\n",
		);
		write!(
			stream,
			"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
			body.len(),
			body
		)
		.unwrap();
	});
	let client = Client::builder()
		.append_provider_config(
			AdapterKind::Gemini,
			(
				genai::resolver::Endpoint::from_owned(format!("http://{addr}/v1beta/")),
				AuthData::from_single("gemini-key"),
			),
		)
		.build()
		.unwrap();
	let mut config = base_config();
	config.kind = AdapterKind::Gemini;
	config.model = "gemini-2.5-flash".into();
	config.custom_endpoint = Some(crate::agent::CustomEndpoint {
		base_url: format!("http://{addr}/v1beta"),
		api_key: "gemini-key".into(),
		api: crate::core::custom_provider::CustomProviderApi::Gemini,
	});
	let provider = GenaiProvider::with_client(config, client);
	let cancel = Arc::new(AtomicBool::new(false));
	let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
	let messages = vec![ProviderMessage::User {
		content: "hi".into(),
		attachments: Vec::new(),
	}];
	provider.stream_turn(&messages, cancel, tx.clone());
	drop(tx);
	let mut events = Vec::new();
	while let Some(event) = rx.blocking_recv() {
		events.push(event);
	}
	server.join().unwrap();
	assert_eq!(events[0], ProviderEvent::TextDelta("Hi".into()));
	assert_eq!(events[1], ProviderEvent::TextDelta(" there".into()));
	assert_eq!(events[2], ProviderEvent::Done);
}

#[test]
fn lists_models_from_a_local_compatible_server() {
	let listener = TcpListener::bind("127.0.0.1:0").unwrap();
	let addr = listener.local_addr().unwrap();
	let server = std::thread::spawn(move || {
		let (mut stream, _) = listener.accept().unwrap();
		let mut buffer = [0u8; 4096];
		let n = stream.read(&mut buffer).unwrap();
		let request = String::from_utf8_lossy(&buffer[..n]).into_owned();
		assert!(request.starts_with("GET /v1/models HTTP/1.1"), "{request}");
		assert!(request.contains("Bearer test-key"), "{request}");
		let body =
			r#"{"object":"list","data":[{"id":"model-b"},{"id":"model-a"},{"id":"model-b"}]}"#;
		write!(
			stream,
			"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
			body.len(),
			body
		)
		.unwrap();
	});
	let client = test_client(AdapterKind::OpenAI, addr);
	let models = list_models_with_client(&client, AdapterKind::OpenAI).unwrap();
	server.join().unwrap();
	assert_eq!(models, vec!["model-a", "model-b"]);
}

#[test]
fn streams_text_and_tool_calls_from_a_local_compatible_server() {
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
		let body_req = String::from_utf8_lossy(&request).into_owned();
		assert!(
			body_req.starts_with("POST /v1/chat/completions HTTP/1.1"),
			"{body_req}"
		);
		assert!(body_req.contains("Bearer test-key"), "{body_req}");
		assert!(body_req.contains("\"model\":\"test-model\""), "{body_req}");
		assert!(body_req.contains("\"stream\":true"), "{body_req}");
		assert!(body_req.contains("\"tools\""), "{body_req}");
		assert!(body_req.contains("\"hi\""), "{body_req}");
		let response_body = concat!(
			"data: {\"id\":\"chatcmpl-1\",\"object\":\"chat.completion.chunk\",\"created\":0,\"model\":\"test-model\",\"choices\":[{\"index\":0,\"delta\":{\"role\":\"assistant\",\"content\":\"Hi\"},\"finish_reason\":null}]}\n\n",
			"data: {\"id\":\"chatcmpl-1\",\"object\":\"chat.completion.chunk\",\"created\":0,\"model\":\"test-model\",\"choices\":[{\"index\":0,\"delta\":{\"tool_calls\":[{\"index\":0,\"id\":\"call_1\",\"type\":\"function\",\"function\":{\"name\":\"read_file\",\"arguments\":\"\"}}]},\"finish_reason\":null}]}\n\n",
			"data: {\"id\":\"chatcmpl-1\",\"object\":\"chat.completion.chunk\",\"created\":0,\"model\":\"test-model\",\"choices\":[{\"index\":0,\"delta\":{\"tool_calls\":[{\"index\":0,\"function\":{\"arguments\":\"{\\\"path\\\":\\\"a.txt\\\"}\"}}]},\"finish_reason\":null}]}\n\n",
			"data: {\"id\":\"chatcmpl-1\",\"object\":\"chat.completion.chunk\",\"created\":0,\"model\":\"test-model\",\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"tool_calls\"}]}\n\n",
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
	let client = test_client(AdapterKind::OpenAI, addr);
	let provider = GenaiProvider::with_client(base_config(), client);
	let cancel = Arc::new(AtomicBool::new(false));
	let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
	let messages = vec![ProviderMessage::User {
		content: "hi".into(),
		attachments: Vec::new(),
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
