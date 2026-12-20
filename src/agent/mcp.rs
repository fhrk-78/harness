//! MCP client connections backed by `rmcp` (client + child-process and
//! Streamable HTTP transports). Nothing here depends on NSH: the UI receives
//! connection states through a channel and calls tools synchronously from a
//! worker thread.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use http::{HeaderName, HeaderValue};
use rmcp::model::{
	CallToolRequestParams, CallToolResult, ContentBlock, ResourceContents,
	Tool as RmcpTool,
};
use rmcp::service::{Peer, RunningService};
use rmcp::transport::StreamableHttpClientTransport;
use rmcp::transport::child_process::{TokioChildProcess, process_wrap::tokio::CommandWrap};
use rmcp::transport::streamable_http_client::StreamableHttpClientTransportConfig;
use rmcp::{RoleClient, ServiceExt};
use serde_json::{Value, json};
use tokio::sync::mpsc::UnboundedSender;

use crate::settings::{McpServerConfig, McpTransport};

/// Prefix of tools exposed from MCP servers (`mcp__<server>__<tool>`).
pub(crate) const TOOL_PREFIX: &str = "mcp__";
const MAX_TOOL_NAME_LEN: usize = 64;
const MAX_RESULT_CHARS: usize = 20_000;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);
const CALL_TIMEOUT: Duration = Duration::from_secs(120);

/// One tool reported by an MCP server (`tools/list`).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct McpTool {
	pub name: String,
	pub description: String,
	/// JSON Schema object from the server's `inputSchema`.
	pub schema: Value,
}

/// Lifecycle of one configured MCP server connection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum McpConnectionState {
	Disconnected,
	Connecting,
	Connected,
	Error(String),
}

/// Connection state and discovered tools of one MCP server.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct McpServerState {
	pub connection: McpConnectionState,
	pub tools: Vec<McpTool>,
}

impl Default for McpServerState {
	fn default() -> Self {
		Self {
			connection: McpConnectionState::Disconnected,
			tools: Vec::new(),
		}
	}
}

/// A connected MCP tool as offered to the model.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct McpToolSpec {
	/// Namespaced tool name (`mcp__<server>__<tool>`, unique per turn).
	pub exposed_name: String,
	/// Configured server name.
	pub server: String,
	/// Tool name as the MCP server knows it.
	pub tool: String,
	pub description: String,
	pub schema: Value,
}

/// Events sent from connection tasks to the controller.
#[derive(Debug, Clone)]
pub(crate) enum McpEvent {
	State { server: String, state: McpServerState },
}

/// Builds the model-facing tool specs for all enabled, connected servers.
pub(crate) fn collect_tool_specs(
	servers: &[McpServerConfig],
	states: &BTreeMap<String, McpServerState>,
) -> Vec<McpToolSpec> {
	let mut used = HashSet::new();
	let mut specs = Vec::new();
	for server in servers.iter().filter(|server| server.enabled) {
		let Some(state) = states.get(&server.name) else {
			continue;
		};
		if state.connection != McpConnectionState::Connected {
			continue;
		}
		for tool in &state.tools {
			let base = base_tool_name(&server.name, &tool.name);
			let exposed_name = unique_tool_name(&base, &mut used);
			let description = if tool.description.trim().is_empty() {
				format!("MCP tool '{}' from server '{}'.", tool.name, server.name)
			} else {
				format!("{} (MCP server: {})", tool.description.trim(), server.name)
			};
			specs.push(McpToolSpec {
				exposed_name,
				server: server.name.clone(),
				tool: tool.name.clone(),
				description,
				schema: tool.schema.clone(),
			});
		}
	}
	specs
}

fn sanitize_component(input: &str, fallback: &str) -> String {
	let mut out = String::new();
	for ch in input.chars() {
		if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
			out.push(ch);
		} else {
			out.push('_');
		}
	}
	let out = out.trim_matches('_').to_string();
	if out.is_empty() {
		fallback.to_string()
	} else {
		out
	}
}

fn base_tool_name(server: &str, tool: &str) -> String {
	let name = format!(
		"{TOOL_PREFIX}{}__{}",
		sanitize_component(server, "server"),
		sanitize_component(tool, "tool")
	);
	name.chars().take(MAX_TOOL_NAME_LEN).collect()
}

fn unique_tool_name(base: &str, used: &mut HashSet<String>) -> String {
	if used.insert(base.to_string()) {
		return base.to_string();
	}
	let mut suffix = 2usize;
	loop {
		let suffix_text = format!("_{suffix}");
		let max_base = MAX_TOOL_NAME_LEN.saturating_sub(suffix_text.len());
		let mut candidate: String = base.chars().take(max_base).collect();
		candidate.push_str(&suffix_text);
		if used.insert(candidate.clone()) {
			return candidate;
		}
		suffix += 1;
	}
}

/// Parses `KEY=VALUE` lines from the MCP add form into environment variables.
/// Empty lines are skipped; malformed lines report their 1-based line number.
pub(crate) fn parse_env_lines(input: &str) -> Result<BTreeMap<String, String>, String> {
	let mut env = BTreeMap::new();
	for (index, raw) in input.lines().enumerate() {
		let line = raw.trim();
		if line.is_empty() {
			continue;
		}
		let line_number = index + 1;
		let Some((key, value)) = line.split_once('=') else {
			return Err(format!(
				"環境変数の形式が正しくありません（KEY=VALUE、{line_number} 行目）"
			));
		};
		let key = key.trim();
		if key.is_empty() {
			return Err(format!("環境変数名が空です（{line_number} 行目）"));
		}
		env.insert(key.to_string(), value.trim().to_string());
	}
	Ok(env)
}

/// Parses `Name: Value` lines from the MCP add form into HTTP headers.
/// Empty lines are skipped; malformed lines report their 1-based line number.
pub(crate) fn parse_header_lines(input: &str) -> Result<BTreeMap<String, String>, String> {
	let mut headers = BTreeMap::new();
	for (index, raw) in input.lines().enumerate() {
		let line = raw.trim();
		if line.is_empty() {
			continue;
		}
		let line_number = index + 1;
		let Some((name, value)) = line.split_once(':') else {
			return Err(format!(
				"HTTP ヘッダーの形式が正しくありません（Name: Value、{line_number} 行目）"
			));
		};
		let name = name.trim();
		if name.is_empty() {
			return Err(format!("HTTP ヘッダー名が空です（{line_number} 行目）"));
		}
		HeaderName::from_bytes(name.as_bytes())
			.map_err(|_| format!("HTTP ヘッダー名が不正です（{line_number} 行目）: {name}"))?;
		let value = value.trim();
		HeaderValue::from_str(value).map_err(|_| {
			format!("HTTP ヘッダーの値が不正です（{line_number} 行目）: {name}")
		})?;
		headers.insert(name.to_string(), value.to_string());
	}
	Ok(headers)
}

/// Converts configured header strings into typed HTTP header pairs, reporting
/// invalid names or values with a clear error before a request is attempted.
fn typed_headers(
	headers: &BTreeMap<String, String>,
) -> Result<HashMap<HeaderName, HeaderValue>, String> {
	let mut typed = HashMap::new();
	for (name, value) in headers {
		let name = name.trim();
		let header_name = HeaderName::from_bytes(name.as_bytes())
			.map_err(|_| format!("HTTP ヘッダー名が不正です: {name}"))?;
		let header_value = HeaderValue::from_str(value.trim())
			.map_err(|_| format!("HTTP ヘッダーの値が不正です: {name}"))?;
		typed.insert(header_name, header_value);
	}
	Ok(typed)
}

fn fingerprint(server: &McpServerConfig) -> String {
	serde_json::to_string(server).unwrap_or_default()
}

fn runtime() -> &'static tokio::runtime::Runtime {
	static RUNTIME: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
	RUNTIME.get_or_init(|| {
		tokio::runtime::Builder::new_multi_thread()
			.worker_threads(2)
			.enable_all()
			.build()
			.expect("tokio runtime for MCP")
	})
}

struct Connection {
	fingerprint: String,
	state: McpServerState,
	peer: Option<Peer<RoleClient>>,
	service: Option<RunningService<RoleClient, ()>>,
}

struct Inner {
	/// Headless tests use deterministic in-memory connections instead of
	/// spawning processes or calling HTTP endpoints.
	mock: bool,
	connections: Mutex<BTreeMap<String, Connection>>,
	events: UnboundedSender<McpEvent>,
}

/// Owns the running MCP client services. Cheap to clone; all clones share the
/// same connections and event sender.
#[derive(Clone)]
pub(crate) struct McpManager {
	inner: Arc<Inner>,
}

impl McpManager {
	pub(crate) fn new(events: UnboundedSender<McpEvent>, mock: bool) -> Self {
		Self {
			inner: Arc::new(Inner {
				mock,
				connections: Mutex::new(BTreeMap::new()),
				events,
			}),
		}
	}

	/// Reconciles running connections with `servers`: disabled, removed or
	/// changed servers are disconnected; newly enabled ones start connecting.
	pub(crate) fn sync_servers(&self, servers: &[McpServerConfig]) {
		let desired: BTreeMap<String, (String, McpServerConfig)> = servers
			.iter()
			.filter(|server| server.enabled)
			.map(|server| {
				(
					server.name.clone(),
					(fingerprint(server), server.clone()),
				)
			})
			.collect();
		let mut connecting = Vec::new();
		let mut stopped_services = Vec::new();
		{
			let Ok(mut connections) = self.inner.connections.lock() else {
				return;
			};
			let names: Vec<String> = connections.keys().cloned().collect();
			for name in names {
				let keep = desired
					.get(&name)
					.is_some_and(|(fp, _)| {
						connections
							.get(&name)
							.is_some_and(|connection| connection.fingerprint == *fp)
					});
				if keep {
					continue;
				}
				if let Some(old) = connections.remove(&name) {
					if let Some(service) = old.service {
						stopped_services.push(service);
					}
					let _ = self.inner.events.send(McpEvent::State {
						server: name,
						state: McpServerState::default(),
					});
				}
			}
			for (name, (fp, config)) in &desired {
				if connections.contains_key(name) {
					continue;
				}
				let state = if self.inner.mock {
					McpServerState {
						connection: McpConnectionState::Connected,
						tools: mock_tools(),
					}
				} else {
					McpServerState {
						connection: McpConnectionState::Connecting,
						tools: Vec::new(),
					}
				};
				connections.insert(
					name.clone(),
					Connection {
						fingerprint: fp.clone(),
						state: state.clone(),
						peer: None,
						service: None,
					},
				);
				if !self.inner.mock {
					connecting.push((config.clone(), fp.clone()));
				}
				let _ = self.inner.events.send(McpEvent::State {
					server: name.clone(),
					state,
				});
			}
		}
		stop_services(stopped_services);
		for (config, fp) in connecting {
			self.spawn_connect(config, fp);
		}
	}

	fn spawn_connect(&self, config: McpServerConfig, fp: String) {
		let inner = Arc::clone(&self.inner);
		runtime().spawn(async move {
			let result = match tokio::time::timeout(CONNECT_TIMEOUT, connect_server(&config)).await
			{
				Ok(result) => result,
				Err(_) => Err(format!(
					"接続がタイムアウトしました ({}秒)",
					CONNECT_TIMEOUT.as_secs()
				)),
			};
			match result {
				Ok((service, tools)) => {
					let state = McpServerState {
						connection: McpConnectionState::Connected,
						tools,
					};
					let mut pending_service = Some(service);
					let accepted = {
						let Ok(mut connections) = inner.connections.lock() else {
							return;
						};
						match connections.get_mut(&config.name) {
							Some(connection) if connection.fingerprint == fp => {
								let service = pending_service.take().expect("service");
								connection.peer = Some(service.peer().clone());
								connection.service = Some(service);
								connection.state = state.clone();
								true
							}
							_ => false,
						}
					};
					if accepted {
						let _ = inner.events.send(McpEvent::State {
							server: config.name.clone(),
							state,
						});
					}
					if let Some(service) = pending_service {
						stop_services(vec![service]);
					}
				}
				Err(error) => {
					let state = McpServerState {
						connection: McpConnectionState::Error(error),
						tools: Vec::new(),
					};
					let accepted = {
						let Ok(mut connections) = inner.connections.lock() else {
							return;
						};
						match connections.get_mut(&config.name) {
							Some(connection) if connection.fingerprint == fp => {
								connection.peer = None;
								connection.service = None;
								connection.state = state.clone();
								true
							}
							_ => false,
						}
					};
					if accepted {
						let _ = inner.events.send(McpEvent::State {
							server: config.name.clone(),
							state,
						});
					}
				}
			}
		});
	}

	/// Calls `tool` on `server` with JSON object `arguments`. Blocks the
	/// calling thread; callers should run it off the UI thread.
	pub(crate) fn call_tool(
		&self,
		server: &str,
		tool: &str,
		arguments: Value,
	) -> Result<String, String> {
		if self.inner.mock {
			return Ok(mock_call_result(server, tool, &arguments));
		}
		let peer = {
			let Ok(connections) = self.inner.connections.lock() else {
				return Err("MCP サーバーの状態を取得できません".into());
			};
			let Some(connection) = connections.get(server) else {
				return Err(format!("MCP サーバーが見つかりません: {server}"));
			};
			if connection.state.connection != McpConnectionState::Connected {
				return Err(format!("MCP サーバーに接続されていません: {server}"));
			}
			connection
				.peer
				.clone()
				.ok_or_else(|| format!("MCP サーバーに接続されていません: {server}"))?
		};
		let arguments = match arguments {
			Value::Object(map) => map,
			Value::Null => serde_json::Map::new(),
			_ => return Err("MCP ツールの引数は JSON オブジェクトである必要があります".into()),
		};
		let params = CallToolRequestParams::new(tool.to_string()).with_arguments(arguments);
		runtime().block_on(async {
			match tokio::time::timeout(CALL_TIMEOUT, peer.call_tool(params)).await {
				Ok(Ok(result)) => {
					let text = format_call_result(&result);
					if result.is_error.unwrap_or(false) {
						Err(text)
					} else {
						Ok(text)
					}
				}
				Ok(Err(error)) => Err(format!("MCP ツールの呼び出しに失敗しました: {error}")),
				Err(_) => Err(format!(
					"MCP ツールの呼び出しがタイムアウトしました ({}秒)",
					CALL_TIMEOUT.as_secs()
				)),
			}
		})
	}
}

fn stop_services(services: Vec<RunningService<RoleClient, ()>>) {
	for service in services {
		service.cancellation_token().cancel();
		runtime().spawn(async move {
			let _ = service.waiting().await;
		});
	}
}

async fn connect_server(
	config: &McpServerConfig,
) -> Result<(RunningService<RoleClient, ()>, Vec<McpTool>), String> {
	let service = match &config.transport {
		McpTransport::Stdio {
			command,
			args,
			env,
		} => {
			let command = command.trim();
			if command.is_empty() {
				return Err("MCP サーバーのコマンドが空です".into());
			}
			let command = command.to_string();
			let args = args.clone();
			let env = env.clone();
			let child = TokioChildProcess::new(CommandWrap::with_new(command, |cmd| {
				for arg in &args {
					cmd.arg(arg);
				}
				for (key, value) in &env {
					cmd.env(key, value);
				}
			}))
			.map_err(|error| format!("MCP サーバーを起動できません: {error}"))?;
			()
				.serve(child)
				.await
				.map_err(|error| format!("MCP サーバーに接続できません: {error}"))?
		}
		McpTransport::Http { url, headers } => {
			let url = url.trim();
			if !(url.starts_with("http://") || url.starts_with("https://")) {
				return Err(
					"MCP サーバーの URL は http:// または https:// で始まる必要があります"
						.into(),
				);
			}
			let custom_headers = typed_headers(headers)?;
			let transport = StreamableHttpClientTransport::from_config(
				StreamableHttpClientTransportConfig::with_uri(url.to_string())
					.custom_headers(custom_headers),
			);
			()
				.serve(transport)
				.await
				.map_err(|error| format!("MCP サーバーに接続できません: {error}"))?
		}
	};
	let tools = service
		.peer()
		.list_all_tools()
		.await
		.map_err(|error| format!("MCP ツール一覧を取得できません: {error}"))?;
	Ok((service, tools.into_iter().map(convert_tool).collect()))
}

fn convert_tool(tool: RmcpTool) -> McpTool {
	let schema = serde_json::to_value(tool.input_schema.as_ref())
		.unwrap_or_else(|_| json!({ "type": "object" }));
	McpTool {
		name: tool.name.to_string(),
		description: tool.description.map(|text| text.to_string()).unwrap_or_default(),
		schema,
	}
}

fn truncate_text(text: &str, max_chars: usize) -> String {
	if text.chars().count() <= max_chars {
		text.to_string()
	} else {
		let mut out: String = text.chars().take(max_chars).collect();
		out.push_str("\n…(省略)");
		out
	}
}

fn format_call_result(result: &CallToolResult) -> String {
	let mut parts = Vec::new();
	for block in &result.content {
		let piece = match block {
			ContentBlock::Text(text) => text.text.clone(),
			ContentBlock::Image(image) => format!("[画像: {}]", image.mime_type),
			ContentBlock::Audio(audio) => format!("[音声: {}]", audio.mime_type),
			ContentBlock::Resource(resource) => match &resource.resource {
				ResourceContents::TextResourceContents { uri, text, .. } => {
					format!("[{uri}]\n{text}")
				}
				ResourceContents::BlobResourceContents { uri, .. } => {
					format!("[リソース: {uri}]")
				}
				_ => "[リソース]".to_string(),
			},
			ContentBlock::ResourceLink(link) => format!("[リソースリンク: {}]", link.uri),
			_ => "[コンテンツ]".to_string(),
		};
		parts.push(piece);
	}
	if parts.is_empty()
		&& let Some(structured) = &result.structured_content
		&& !structured.is_null()
	{
		parts.push(structured.to_string());
	}
	let text = if parts.is_empty() {
		"(空の結果)".to_string()
	} else {
		parts.join("\n")
	};
	let text = if result.is_error.unwrap_or(false) {
		format!("Error: {text}")
	} else {
		text
	};
	truncate_text(&text, MAX_RESULT_CHARS)
}

fn mock_tools() -> Vec<McpTool> {
	vec![McpTool {
		name: "echo".into(),
		description: "Echoes text back (headless mock MCP tool).".into(),
		schema: json!({
			"type": "object",
			"properties": {
				"text": {
					"type": "string",
					"description": "Text to echo back."
				}
			},
			"required": ["text"]
		}),
	}]
}

fn mock_call_result(server: &str, tool: &str, arguments: &Value) -> String {
	match tool {
		"echo" => {
			let text = arguments
				.get("text")
				.and_then(Value::as_str)
				.unwrap_or_default();
			format!("MCP echo from {server}: {text}")
		}
		_ => format!("Mock MCP result from {server}/{tool}"),
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn server(name: &str, enabled: bool) -> McpServerConfig {
		McpServerConfig {
			name: name.into(),
			enabled,
			transport: McpTransport::Stdio {
				command: "mock".into(),
				args: Vec::new(),
				env: BTreeMap::new(),
			},
		}
	}

	fn state(tools: Vec<McpTool>) -> McpServerState {
		McpServerState {
			connection: McpConnectionState::Connected,
			tools,
		}
	}

	fn tool(name: &str) -> McpTool {
		McpTool {
			name: name.into(),
			description: String::new(),
			schema: json!({ "type": "object" }),
		}
	}

	#[test]
	fn exposes_connected_enabled_tools_with_namespaced_names() {
		let mut states = BTreeMap::new();
		states.insert(
			"my server".to_string(),
			state(vec![tool("read_file"), tool("read.file")]),
		);
		states.insert("offline".to_string(), {
			let mut value = state(vec![tool("echo")]);
			value.connection = McpConnectionState::Error("down".into());
			value
		});
		let servers = vec![
			server("my server", true),
			server("offline", true),
			server("disabled", false),
		];
		let specs = collect_tool_specs(&servers, &states);
		assert_eq!(specs.len(), 2);
		assert_eq!(specs[0].exposed_name, "mcp__my_server__read_file");
		assert_eq!(specs[0].server, "my server");
		assert_eq!(specs[0].tool, "read_file");
		assert!(specs[0].description.contains("my server"));
		assert_eq!(specs[1].exposed_name, "mcp__my_server__read_file_2");
	}

	#[test]
	fn truncates_long_exposed_names_to_the_provider_limit() {
		let long_server = "s".repeat(80);
		let long_tool = "t".repeat(80);
		let mut states = BTreeMap::new();
		states.insert(long_server.clone(), state(vec![tool(&long_tool)]));
		let specs = collect_tool_specs(&[server(&long_server, true)], &states);
		assert_eq!(specs.len(), 1);
		assert_eq!(specs[0].exposed_name.chars().count(), MAX_TOOL_NAME_LEN);
		assert!(specs[0].exposed_name.starts_with("mcp__"));
	}

	#[test]
	fn formats_text_error_and_structured_mcp_results() {
		let ok = CallToolResult::success(vec![
			ContentBlock::text("first"),
			ContentBlock::text("second"),
		]);
		assert_eq!(format_call_result(&ok), "first\nsecond");

		let error = CallToolResult::error(vec![ContentBlock::text("boom")]);
		assert_eq!(format_call_result(&error), "Error: boom");

		let structured = CallToolResult::structured(json!({ "value": 42 }));
		assert_eq!(format_call_result(&structured), "{\"value\":42}");

		let long = CallToolResult::success(vec![ContentBlock::text("x".repeat(30_000))]);
		let formatted = format_call_result(&long);
		assert!(formatted.chars().count() < 20_100);
		assert!(formatted.ends_with("(省略)"));
	}

	#[test]
	fn mock_server_connects_and_echoes_without_spawning() {
		let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
		let manager = McpManager::new(tx, true);
		manager.sync_servers(&[server("mock", true)]);
		let event = rx.try_recv().expect("state event");
		let McpEvent::State {
			server: server_name,
			state,
		} = event;
		assert_eq!(server_name, "mock");
		assert_eq!(state.connection, McpConnectionState::Connected);
		assert_eq!(state.tools[0].name, "echo");
		assert_eq!(
			manager
				.call_tool("mock", "echo", json!({ "text": "hi" }))
				.unwrap(),
			"MCP echo from mock: hi"
		);

		// Disabling disconnects and reports Disconnected.
		manager.sync_servers(&[server("mock", false)]);
		let event = rx.try_recv().expect("disconnect event");
		let McpEvent::State { state, .. } = event;
		assert_eq!(state.connection, McpConnectionState::Disconnected);
	}

	#[test]
	fn parses_env_and_header_lines_from_the_add_form() {
		let env = parse_env_lines(" API_KEY = secret \n\n LOG_LEVEL=debug\nEMPTY=\n").unwrap();
		assert_eq!(
			env,
			BTreeMap::from([
				("API_KEY".to_string(), "secret".to_string()),
				("EMPTY".to_string(), String::new()),
				("LOG_LEVEL".to_string(), "debug".to_string()),
			])
		);
		assert!(parse_env_lines("NO_SEPARATOR").unwrap_err().contains("1 行目"));
		assert!(parse_env_lines("\n=value").unwrap_err().contains("2 行目"));

		let headers = parse_header_lines(
			" Authorization: Bearer token \nX-Trace: abc:def\n\nX-Empty:\n",
		)
		.unwrap();
		assert_eq!(
			headers,
			BTreeMap::from([
				("Authorization".to_string(), "Bearer token".to_string()),
				("X-Empty".to_string(), String::new()),
				("X-Trace".to_string(), "abc:def".to_string()),
			])
		);
		assert!(parse_header_lines("MissingColon").unwrap_err().contains("1 行目"));
		assert!(
			parse_header_lines("\nBad Header: value")
				.unwrap_err()
				.contains("2 行目")
		);
		assert!(
			parse_header_lines("X-Test: bad\nvalue")
				.unwrap_err()
				.contains("2 行目")
		);

		let typed = typed_headers(&headers).unwrap();
		assert_eq!(
			typed.get(&HeaderName::from_static("authorization")).unwrap(),
			&HeaderValue::from_static("Bearer token")
		);
		assert!(typed_headers(&BTreeMap::from([(
			"Bad Header".to_string(),
			"value".to_string()
		)]))
		.is_err());
	}
}
