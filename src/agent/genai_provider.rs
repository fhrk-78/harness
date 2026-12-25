//! genai-based provider integration: adapter metadata, API-key overrides,
//! model listing, one-shot completions and streaming chat with tools.

use std::collections::{BTreeMap, HashMap};
use std::future::Future;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use futures::StreamExt;
use genai::adapter::AdapterKind;
use genai::chat::{
	ChatMessage, ChatOptions, ChatRequest, ChatStreamEvent, ContentPart, MessageContent, Tool,
	ToolCall as GenaiToolCall, ToolResponse,
};
use genai::resolver::{AuthData, Endpoint};
use genai::{Client, Headers, ModelIden};
use serde_json::Value;
use tokio::sync::mpsc::UnboundedSender;

use super::mcp::McpToolSpec;
use super::tools::{mcp_tool_specs, system_prompt, tool_specs};
use super::{
	AgentMode, AgentProvider, CompletionTarget, ProviderConfig, ProviderEvent, ProviderMessage,
	ToolCall, ToolScope,
};

/// Every built-in genai provider, in genai's canonical order.
pub(crate) fn all_adapters() -> &'static [AdapterKind] {
	AdapterKind::all()
}

/// The stable key stored in settings/sessions for `kind` (e.g. `"openai"`).
pub(crate) fn adapter_key(kind: AdapterKind) -> String {
	kind.as_lower_str().to_string()
}

/// Parses a stored provider key into an [`AdapterKind`], accepting the
/// canonical lowercase genai names plus a few aliases from older preset keys.
pub(crate) fn parse_adapter_key(key: &str) -> Option<AdapterKind> {
	let trimmed = key.trim();
	if trimmed.is_empty() {
		return None;
	}
	if let Some(kind) = AdapterKind::from_lower_str(trimmed) {
		return Some(kind);
	}
	let lower = trimmed.to_ascii_lowercase();
	if let Some(kind) = AdapterKind::from_lower_str(&lower) {
		return Some(kind);
	}
	match lower.as_str() {
		"opencode-go" | "opencodego" => Some(AdapterKind::OpenCodeGo),
		"openrouter" => Some(AdapterKind::OpenRouter),
		"qwen" => Some(AdapterKind::QwenCloud),
		"openairesp" => Some(AdapterKind::OpenAIResp),
		_ => None,
	}
}

/// The display label for a stored provider key (falls back to the key).
pub(crate) fn adapter_label_from_key(key: &str) -> String {
	parse_adapter_key(key)
		.map(|kind| kind.as_str().to_string())
		.unwrap_or_else(|| key.to_string())
}

/// The default environment variable genai reads the API key from, if any.
pub(crate) fn adapter_env_name(kind: AdapterKind) -> Option<&'static str> {
	kind.default_key_env_name()
}

/// Whether the adapter's default environment variable currently has a
/// non-empty value.
pub(crate) fn env_api_key_present(kind: AdapterKind) -> bool {
	adapter_env_name(kind).is_some_and(|name| {
		std::env::var(name)
			.map(|value| !value.trim().is_empty())
			.unwrap_or(false)
	})
}

fn runtime() -> &'static tokio::runtime::Runtime {
	static RUNTIME: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
	RUNTIME.get_or_init(|| {
		tokio::runtime::Builder::new_multi_thread()
			.worker_threads(2)
			.enable_all()
			.build()
			.expect("tokio runtime for genai")
	})
}

/// Runs a genai async operation from the app's synchronous worker threads.
pub(crate) fn block_on<F: Future>(future: F) -> F::Output {
	runtime().block_on(future)
}

/// Builds a genai client whose auth resolver prefers the app's stored API-key
/// overrides and otherwise returns `None` so genai uses the adapter's default
/// environment variable.
pub(crate) fn build_client(api_keys: &BTreeMap<String, String>) -> Result<Client, String> {
	let overrides: HashMap<AdapterKind, String> = api_keys
		.iter()
		.filter_map(|(key, value)| {
			let kind = parse_adapter_key(key)?;
			let value = value.trim();
			if value.is_empty() {
				None
			} else {
				Some((kind, value.to_string()))
			}
		})
		.collect();
	Client::builder()
		.with_auth_resolver_fn(move |model: ModelIden| {
			Ok(overrides
				.get(&model.adapter_kind)
				.map(|key| AuthData::from_single(key.clone())))
		})
		.build()
		.map_err(|error| format!("genai クライアントを初期化できません: {error}"))
}

/// Builds a genai client for a custom OpenAI-compatible endpoint, sending the
/// custom provider's key as a Bearer token. genai requires a non-empty key for
/// the OpenAI adapter, so anonymous local endpoints receive a placeholder
/// token (servers that require no auth ignore it).
pub(crate) fn build_custom_client(base_url: &str, api_key: &str) -> Result<Client, String> {
	let endpoint = crate::custom_provider::genai_endpoint(base_url);
	let key = api_key.trim();
	let auth = if key.is_empty() {
		AuthData::from_single("local")
	} else {
		AuthData::from_single(key)
	};
	Client::builder()
		.append_provider_config(AdapterKind::OpenAI, (Endpoint::from_owned(endpoint), auth))
		.build()
		.map_err(|error| format!("genai クライアントを初期化できません: {error}"))
}

fn sorted_models(result: Result<Vec<String>, genai::Error>) -> Result<Vec<String>, String> {
	let mut models = result.map_err(|error| format!("モデル一覧を取得できません: {error}"))?;
	for model in &mut models {
		*model = model.trim().to_string();
	}
	models.retain(|model| !model.is_empty());
	models.sort();
	models.dedup();
	Ok(models)
}

/// Lists the models of `kind` using a client built with the app's API-key
/// overrides (or genai's environment defaults).
pub(crate) fn list_models(
	kind: AdapterKind,
	api_keys: &BTreeMap<String, String>,
) -> Result<Vec<String>, String> {
	let client = build_client(api_keys)?;
	list_models_with_client(&client, kind)
}

/// Lists the models of `kind` with an already-configured client. Tests use a
/// client whose endpoint points at a local server.
pub(crate) fn list_models_with_client(
	client: &Client,
	kind: AdapterKind,
) -> Result<Vec<String>, String> {
	sorted_models(block_on(
		client.all_model_names(kind, genai::resolver::ProviderConfig::default()),
	))
}

fn unknown_adapter_key(key: &str) -> String {
	format!("プロバイダが見つかりません: {key}")
}

/// Sends one Chat-mode (no tools) prompt to `model` through the target's
/// provider and returns the response text.
pub(crate) fn complete_text(target: &CompletionTarget, prompt: &str) -> Result<String, String> {
	let (client, kind, custom_base_url) = if let Some(custom) = &target.custom_endpoint {
		(
			build_custom_client(&custom.base_url, &custom.api_key)?,
			AdapterKind::OpenAI,
			Some(custom.base_url.as_str()),
		)
	} else {
		let kind = parse_adapter_key(&target.provider_key)
			.ok_or_else(|| unknown_adapter_key(&target.provider_key))?;
		(build_client(&target.api_keys)?, kind, None)
	};
	complete_text_with_client(&client, kind, custom_base_url, &target.model, prompt)
}

/// Sends one Chat-mode prompt with an already-configured client (used by tests
/// with a local endpoint). `custom_base_url` is set for custom providers so
/// OpenCode Go endpoints receive the session header too.
pub(crate) fn complete_text_with_client(
	client: &Client,
	kind: AdapterKind,
	custom_base_url: Option<&str>,
	model: &str,
	prompt: &str,
) -> Result<String, String> {
	let system = system_prompt(None, None, &Default::default(), AgentMode::Chat);
	let request = ChatRequest::from_user(prompt).with_system(system);
	let model = ModelIden::new(kind, model.to_string());
	let options = with_opencode_go_session(kind, custom_base_url, ChatOptions::default());
	let response = block_on(client.exec_chat(model, request, Some(&options)))
		.map_err(|error| format!("API エラー: {error}"))?;
	response
		.into_first_text()
		.ok_or_else(|| "モデルから応答がありませんでした".into())
}

const OPENCODE_GO_SESSION_HEADER: &str = "x-opencode-session";

/// OpenCode Go rejects chat requests without `x-opencode-session` with HTTP
/// 400 `MissingSessionID`. genai 0.7.7 predates the upstream fix (PR #421,
/// included in later releases), so add its process-wide fallback session id
/// through the supported per-request `extra_headers` option.
fn opencode_go_session_id() -> &'static str {
	static SESSION_ID: OnceLock<String> = OnceLock::new();
	SESSION_ID.get_or_init(|| {
		let nanos = std::time::SystemTime::now()
			.duration_since(std::time::UNIX_EPOCH)
			.map(|duration| duration.as_nanos())
			.unwrap_or_default();
		format!("ses_{:x}_{:x}", std::process::id(), nanos)
	})
}

fn is_opencode_go_endpoint(base_url: &str) -> bool {
	let Ok(url) = reqwest::Url::parse(base_url.trim()) else {
		return false;
	};
	matches!(url.scheme(), "http" | "https")
		&& url.port().is_none()
		&& url
			.host_str()
			.is_some_and(|host| host.eq_ignore_ascii_case("opencode.ai"))
		&& url.path().trim_end_matches('/') == "/inference/go/v1"
}

fn with_opencode_go_session(
	kind: AdapterKind,
	custom_base_url: Option<&str>,
	options: ChatOptions,
) -> ChatOptions {
	let needs_session = kind == AdapterKind::OpenCodeGo
		|| custom_base_url.is_some_and(is_opencode_go_endpoint);
	if !needs_session {
		return options;
	}
	options.with_extra_headers(Headers::from((
		OPENCODE_GO_SESSION_HEADER.to_string(),
		opencode_go_session_id().to_string(),
	)))
}

/// The streaming chat provider backed by genai.
pub struct GenaiProvider {
	config: ProviderConfig,
	/// Tests inject a client pointing at a local server; production builds a
	/// client from the app's API-key overrides.
	client: Option<Client>,
}

impl GenaiProvider {
	pub(crate) fn new(config: ProviderConfig) -> Self {
		Self {
			config,
			client: None,
		}
	}

	#[cfg(test)]
	fn with_client(config: ProviderConfig, client: Client) -> Self {
		Self {
			config,
			client: Some(client),
		}
	}
}

impl AgentProvider for GenaiProvider {
	fn stream_turn(
		&self,
		messages: &[ProviderMessage],
		cancel: Arc<AtomicBool>,
		tx: UnboundedSender<ProviderEvent>,
	) {
		let config = self.config.clone();
		let client = self.client.clone();
		let messages = messages.to_vec();
		std::thread::spawn(move || {
			let client = match client {
				Some(client) => client,
				None => {
					let built = match &config.custom_endpoint {
						Some(custom) => {
							build_custom_client(&custom.base_url, &custom.api_key)
						}
						None => build_client(&config.api_keys),
					};
					match built {
						Ok(client) => client,
						Err(error) => {
							if !cancel.load(Ordering::SeqCst) {
								let _ = tx.send(ProviderEvent::Error(error));
							}
							return;
						}
					}
				}
			};
			let result = stream_turn_with_client(&client, &config, &messages, &cancel, &tx);
			if let Err(error) = result
				&& !cancel.load(Ordering::SeqCst)
			{
				let _ = tx.send(ProviderEvent::Error(error));
			}
		});
	}
}

/// Converts the harness messages into a genai chat request, including the
/// system prompt, AGENTS.md, skills catalog and (in Action mode) the tools.
pub(crate) fn build_chat_request(
	config: &ProviderConfig,
	messages: &[ProviderMessage],
) -> ChatRequest {
	let system = system_prompt(
		config.agents_md.as_deref(),
		config.skills_catalog.as_deref(),
		&config.prompt_settings,
		config.mode,
	);
	let mut request = ChatRequest::from_system(system);
	for message in messages {
		request = request.append_message(convert_message(message));
	}
	if config.scope().tools_enabled() {
		request = request.with_tools(tool_definitions(config.scope(), &config.mcp_tools));
	}
	request
}

fn convert_message(message: &ProviderMessage) -> ChatMessage {
	match message {
		ProviderMessage::User {
			content,
			attachments,
		} => ChatMessage::user(super::message_with_attachments(content, attachments)),
		ProviderMessage::Summary { content } => {
			ChatMessage::user(super::summary_prompt(content))
		}
		ProviderMessage::Assistant {
			content,
			tool_calls,
		} => {
			let mut parts = MessageContent::default();
			if !content.is_empty() {
				parts = parts.append(ContentPart::Text(content.clone()));
			}
			for call in tool_calls {
				let arguments = serde_json::from_str::<Value>(&call.arguments)
					.unwrap_or_else(|_| Value::String(call.arguments.clone()));
				parts = parts.append(ContentPart::ToolCall(GenaiToolCall {
					call_id: call.id.clone(),
					fn_name: call.name.clone(),
					fn_arguments: arguments,
					thought_signatures: None,
				}));
			}
			ChatMessage::assistant(parts)
		}
		ProviderMessage::Tool { call_id, content } => {
			ChatMessage::from(ToolResponse::new(call_id.clone(), content.clone()))
		}
	}
}

fn tool_definitions(scope: ToolScope, mcp_tools: &[McpToolSpec]) -> Vec<Tool> {
	let mut tools: Vec<Tool> = tool_specs()
		.as_array()
		.map(|specs| {
			specs
				.iter()
				.filter(|spec| {
					let name = spec.get("name").and_then(|value| value.as_str()).unwrap_or("");
					scope.all_tools() || crate::agent::is_read_only_tool(name)
				})
				.filter_map(|spec| {
					let name = spec.get("name")?.as_str()?;
					let description = spec
						.get("description")
						.and_then(|value| value.as_str())
						.map(str::to_string);
					let schema = spec.get("parameters").cloned();
					let mut tool = Tool::new(name);
					if let Some(description) = description {
						tool = tool.with_description(description);
					}
					if let Some(schema) = schema {
						tool = tool.with_schema(schema);
					}
					Some(tool)
				})
				.collect()
		})
		.unwrap_or_default();
	if !scope.all_tools() {
		return tools;
	}
	for spec in mcp_tool_specs(mcp_tools)
		.as_array()
		.map(Vec::as_slice)
		.unwrap_or_default()
	{
		let Some(name) = spec.get("name").and_then(|value| value.as_str()) else {
			continue;
		};
		let mut tool = Tool::new(name);
		if let Some(description) = spec.get("description").and_then(|value| value.as_str()) {
			tool = tool.with_description(description);
		}
		if let Some(schema) = spec.get("parameters").cloned() {
			tool = tool.with_schema(schema);
		}
		tools.push(tool);
	}
	tools
}

/// `Tool::new` accepts anything `Into<ToolName>`; this keeps the call site
/// explicit without importing `ToolName` at the top.
fn stream_turn_with_client(
	client: &Client,
	config: &ProviderConfig,
	messages: &[ProviderMessage],
	cancel: &Arc<AtomicBool>,
	tx: &UnboundedSender<ProviderEvent>,
) -> Result<(), String> {
	let request = build_chat_request(config, messages);
	let options = with_opencode_go_session(
		config.kind,
		config
			.custom_endpoint
			.as_ref()
			.map(|endpoint| endpoint.base_url.as_str()),
		ChatOptions::default().with_capture_tool_calls(true),
	);
	let model = ModelIden::new(config.kind, config.model.clone());
	let stream_turn = async {
		if cancel.load(Ordering::SeqCst) {
			return Ok(());
		}
		let response = tokio::select! {
			response = client.exec_chat_stream(model, request, Some(&options)) => {
				response.map_err(|error| format!("API に接続できません: {error}"))?
			}
			_ = wait_for_cancel(cancel) => return Ok(()),
		};
		let mut stream = response.stream;
		let mut tool_calls: Vec<ToolCall> = Vec::new();
		loop {
			if cancel.load(Ordering::SeqCst) {
				return Ok(());
			}
			tokio::select! {
				_ = tokio::time::sleep(Duration::from_millis(100)) => {
					continue;
				}
				item = stream.next() => {
					match item {
						Some(Ok(ChatStreamEvent::Chunk(chunk))) => {
							if tx.send(ProviderEvent::TextDelta(chunk.content)).is_err() {
								return Ok(());
							}
						}
						Some(Ok(ChatStreamEvent::End(end))) => {
							tool_calls = end
								.captured_tool_calls()
								.unwrap_or_default()
								.into_iter()
								.map(|call| ToolCall {
									id: call.call_id.clone(),
									name: call.fn_name.clone(),
									arguments: serde_json::to_string(&call.fn_arguments)
										.unwrap_or_else(|_| "{}".to_string()),
								})
								.collect();
							break;
						}
						Some(Ok(_)) => {}
						Some(Err(error)) => {
							return Err(format!("API エラー: {error}"));
						}
						None => break,
					}
				}
			}
		}
		if cancel.load(Ordering::SeqCst) {
			return Ok(());
		}
		if tool_calls.is_empty() {
			let _ = tx.send(ProviderEvent::Done);
		} else {
			let _ = tx.send(ProviderEvent::ToolCalls(tool_calls));
		}
		Ok(())
	};
	block_on(stream_turn)
}

async fn wait_for_cancel(cancel: &Arc<AtomicBool>) {
	while !cancel.load(Ordering::SeqCst) {
		tokio::time::sleep(Duration::from_millis(100)).await;
	}
}

#[cfg(test)]
mod tests {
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
		let target = block_on(
			client.resolve_service_target(ModelIden::new(AdapterKind::OpenAI, "m")),
		)
		.unwrap();
		assert!(matches!(target.auth, AuthData::Key(key) if key == "override-key"));

		let default_client = build_client(&BTreeMap::new()).unwrap();
		let target = block_on(
			default_client.resolve_service_target(ModelIden::new(AdapterKind::OpenAI, "m")),
		)
		.unwrap();
		assert!(matches!(target.auth, AuthData::FromEnv(name) if name == "OPENAI_API_KEY"));
	}

	#[test]
	fn builds_custom_endpoint_clients_with_the_provider_token() {
		let client = build_custom_client("https://gateway.test/v1/", "custom-key").unwrap();
		let target = block_on(
			client.resolve_service_target(ModelIden::new(AdapterKind::OpenAI, "model-a")),
		)
		.unwrap();
		assert_eq!(target.endpoint.base_url(), "https://gateway.test/v1/");
		assert!(target.model.model_name.as_str() == "model-a");
		assert!(matches!(target.auth, AuthData::Key(key) if key == "custom-key"));

		// Empty keys use a placeholder token because the OpenAI adapter
		// requires auth data; local servers that need no auth ignore it.
		let client = build_custom_client("http://localhost:11434/v1", "").unwrap();
		let target = block_on(
			client.resolve_service_target(ModelIden::new(AdapterKind::OpenAI, "local")),
		)
		.unwrap();
		assert_eq!(target.endpoint.base_url(), "http://localhost:11434/v1/");
		assert!(matches!(target.auth, AuthData::Key(key) if key == "local"));
	}

	#[test]
	fn builds_chat_request_with_summary_tools_and_tool_results() {
		let mut config = base_config();
		config.agents_md = Some("Follow AGENTS.md.".into());
		config.skills_catalog =
			Some("# Skills\n\n<available_skills></available_skills>".into());
		config.prompt_settings.segments.push(
			crate::system_prompt::new_segment("質問控えめ", "Don't ask too much").unwrap(),
		);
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
		assert_eq!(tools.len(), 9);
		assert!(tools.iter().any(|tool| tool.name.as_str() == "ask_user"));
		assert!(tools.iter().any(|tool| tool.name.as_str() == "subagent"));
		assert!(tools.iter().any(|tool| tool.name.as_str() == "read_skill"));
		assert!(tools.iter().any(|tool| tool.name.as_str() == "search_files"));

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
		assert_eq!(tools.len(), 10);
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
			attachments: vec![crate::mentions::ContextAttachment::new(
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
		assert!(system.starts_with(crate::system_prompt::CHAT_MODE_SEGMENT));
		assert!(!system.contains("# Skills"));
		assert!(system.contains("Don't ask too much"));

		// Read-only sub-agent scope: only the read-only built-in tools, no
		// mutating tools and no MCP tools.
		let mut subagent = config.clone();
		subagent.tool_scope = ToolScope::ReadOnly;
		let request = build_chat_request(&subagent, &messages);
		let tools = request.tools.as_ref().unwrap();
		let names: Vec<&str> = tools.iter().map(|tool| tool.name.as_str()).collect();
		assert_eq!(names, vec!["list_files", "search_files", "read_file", "read_skill"]);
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
		let again = with_opencode_go_session(
			AdapterKind::OpenCodeGo,
			None,
			ChatOptions::default(),
		);
		assert!(
			again
				.extra_headers
				.as_ref()
				.is_some_and(|headers| headers.iter().any(|(name, value)| {
					name.as_str() == "x-opencode-session" && value == &session
				}))
		);
		let openai =
			with_opencode_go_session(AdapterKind::OpenAI, None, ChatOptions::default());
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
		assert!(!is_opencode_go_endpoint("https://example.test/inference/go/v1"));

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
		let answer = complete_text_with_client(
			&client,
			AdapterKind::OpenCodeGo,
			None,
			"glm-5",
			"hello",
		)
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
			assert!(raw.starts_with("POST /v1/chat/completions HTTP/1.1"), "{raw}");
			assert!(raw.to_ascii_lowercase().contains("x-opencode-session: ses_"), "{raw}");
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
			assert!(raw.to_ascii_lowercase().contains("x-opencode-session: ses_"), "{raw}");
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
}
