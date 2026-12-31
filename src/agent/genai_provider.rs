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

/// Builds a genai client for a custom endpoint, sending the custom provider's
/// key as its credential (Bearer for OpenAI-compatible, `x-goog-api-key` for
/// Gemini, `x-api-key` for Claude). genai requires a non-empty key for these
/// adapters, so anonymous local endpoints receive a placeholder token (servers
/// that require no auth ignore it).
pub(crate) fn build_custom_client(
	api: crate::core::custom_provider::CustomProviderApi,
	base_url: &str,
	api_key: &str,
) -> Result<Client, String> {
	use crate::core::custom_provider::CustomProviderApi;
	let kind = custom_adapter_kind(api);
	let endpoint = match api {
		CustomProviderApi::OpenAi => crate::core::custom_provider::genai_endpoint(base_url),
		CustomProviderApi::Gemini => crate::core::custom_provider::gemini_endpoint(base_url),
		CustomProviderApi::Claude => crate::core::custom_provider::claude_endpoint(base_url),
	};
	let key = api_key.trim();
	let auth = if key.is_empty() {
		AuthData::from_single("local")
	} else {
		AuthData::from_single(key)
	};
	Client::builder()
		.append_provider_config(kind, (Endpoint::from_owned(endpoint), auth))
		.build()
		.map_err(|error| format!("genai クライアントを初期化できません: {error}"))
}

/// The genai adapter used for a custom provider API shape.
pub(crate) fn custom_adapter_kind(
	api: crate::core::custom_provider::CustomProviderApi,
) -> AdapterKind {
	use crate::core::custom_provider::CustomProviderApi;
	match api {
		CustomProviderApi::OpenAi => AdapterKind::OpenAI,
		CustomProviderApi::Gemini => AdapterKind::Gemini,
		CustomProviderApi::Claude => AdapterKind::Anthropic,
	}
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
			build_custom_client(custom.api, &custom.base_url, &custom.api_key)?,
			custom_adapter_kind(custom.api),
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
	let system = system_prompt(
		None,
		None,
		&Default::default(),
		AgentMode::Chat,
		Default::default(),
	);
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
	let needs_session =
		kind == AdapterKind::OpenCodeGo || custom_base_url.is_some_and(is_opencode_go_endpoint);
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
							build_custom_client(custom.api, &custom.base_url, &custom.api_key)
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
		crate::core::system_prompt::PromptState {
			goal: config.goal.as_deref(),
			todos: &config.todos,
		},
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
		ProviderMessage::Summary { content } => ChatMessage::user(super::summary_prompt(content)),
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
					let name = spec
						.get("name")
						.and_then(|value| value.as_str())
						.unwrap_or("");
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
mod tests;
