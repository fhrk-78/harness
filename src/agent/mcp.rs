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

use crate::settings::{
	MCP_PURPOSE_BROWSERUSE, MCP_PURPOSE_SEARCH, McpServerConfig, McpTransport,
};

/// Prefix of tools exposed from MCP servers (`mcp__<server>__<tool>`).
pub(crate) const TOOL_PREFIX: &str = "mcp__";
const MAX_TOOL_NAME_LEN: usize = 64;
const MAX_RESULT_CHARS: usize = 20_000;
const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);
const CALL_TIMEOUT: Duration = Duration::from_secs(120);
const TAVILY_MCP_URL: &str = "https://mcp.tavily.com/mcp/";
const PERPLEXITY_MCP_URL: &str = "https://api.perplexity.ai/mcp";
const EXA_MCP_URL: &str = "https://mcp.exa.ai/mcp";
const BRAVE_SEARCH_PACKAGE: &str = "@brave/brave-search-mcp-server";
const BRAVE_API_KEY_ENV: &str = "BRAVE_API_KEY";
const PLAYWRIGHT_PACKAGE: &str = "@playwright/mcp";
const CHROME_DEVTOOLS_PACKAGE: &str = "chrome-devtools-mcp";
const FIREFOX_MCP_PACKAGE: &str = "@mozilla/firefox-mcp";

/// Purpose tag stored as JSON `"for"` for servers added from a template.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum McpPurpose {
	/// Search MCP templates (`"search"`).
	Search,
	/// Browser automation MCP templates (`"browseruse"`).
	BrowserUse,
}

impl McpPurpose {
	/// The value saved in JSON `"for"`.
	pub(crate) fn key(self) -> &'static str {
		match self {
			McpPurpose::Search => MCP_PURPOSE_SEARCH,
			McpPurpose::BrowserUse => MCP_PURPOSE_BROWSERUSE,
		}
	}

	/// The category heading shown in the server list.
	pub(crate) fn label(self) -> &'static str {
		match self {
			McpPurpose::Search => "検索プロバイダー",
			McpPurpose::BrowserUse => "ブラウザ操作",
		}
	}

	/// Empty-state text when no server is in this category.
	pub(crate) fn empty_label(self) -> &'static str {
		match self {
			McpPurpose::Search => "登録済みの検索プロバイダーはありません。",
			McpPurpose::BrowserUse => "登録済みのブラウザ操作プロバイダーはありません。",
		}
	}

	/// The purpose tag of a configured server: its explicit `for` tag when it
	/// names a known category, otherwise a template whose endpoint/command
	/// configuration still matches (legacy configs saved before `for`).
	pub(crate) fn of(server: &McpServerConfig) -> Option<McpPurpose> {
		match server.purpose.as_deref() {
			Some(tag) => Self::from_key(tag),
			None => Self::ALL
				.into_iter()
				.find(|purpose| {
					purpose
						.templates()
						.iter()
						.any(|template| template.matches_transport(&server.transport))
				})
				.or_else(|| {
					// A legacy config with no `for` tag that matches any template
					// keeps its category; an ordinary custom server has none.
					None
				}),
		}
	}

	/// Parses a stored `for` tag back to a category.
	pub(crate) fn from_key(key: &str) -> Option<McpPurpose> {
		match key.trim() {
			MCP_PURPOSE_SEARCH => Some(McpPurpose::Search),
			MCP_PURPOSE_BROWSERUSE => Some(McpPurpose::BrowserUse),
			_ => None,
		}
	}

	/// Every category, in display order.
	pub(crate) const ALL: [McpPurpose; 2] = [McpPurpose::Search, McpPurpose::BrowserUse];

	/// The templates offered for this category, in button order.
	pub(crate) fn templates(self) -> &'static [McpTemplate] {
		match self {
			McpPurpose::Search => &[
				McpTemplate::Tavily,
				McpTemplate::Exa,
				McpTemplate::BraveSearch,
				McpTemplate::Perplexity,
			],
			McpPurpose::BrowserUse => &[
				McpTemplate::Playwright,
				McpTemplate::ChromeDevtools,
				McpTemplate::FirefoxMcp,
			],
		}
	}
}

/// MCP server presets offered in the MCP tab's add-server form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum McpTemplate {
	/// Tavily's Streamable HTTP endpoint (requires a Bearer token).
	Tavily,
	/// Exa's Streamable HTTP endpoint (no authentication required).
	Exa,
	/// Brave Search's stdio server (requires `BRAVE_API_KEY`).
	BraveSearch,
	/// Perplexity's Streamable HTTP endpoint (requires a Bearer token).
	Perplexity,
	/// Playwright MCP stdio server (`npx @playwright/mcp@latest --headless`).
	Playwright,
	/// Chrome DevTools MCP stdio server (`npx -y chrome-devtools-mcp@latest --no-usage-statistics`).
	ChromeDevtools,
	/// Firefox MCP stdio server (`npx -y @mozilla/firefox-mcp@latest --headless --viewport 1280x720`).
	FirefoxMcp,
}

impl McpTemplate {
	/// Every template, in category order (used by tests to check each preset).
	#[cfg(test)]
	pub(crate) const ALL: &'static [McpTemplate] = &[
		McpTemplate::Tavily,
		McpTemplate::Exa,
		McpTemplate::BraveSearch,
		McpTemplate::Perplexity,
		McpTemplate::Playwright,
		McpTemplate::ChromeDevtools,
		McpTemplate::FirefoxMcp,
	];

	/// The category this template belongs to.
	pub(crate) fn purpose(self) -> McpPurpose {
		match self {
			McpTemplate::Tavily
			| McpTemplate::Exa
			| McpTemplate::BraveSearch
			| McpTemplate::Perplexity => McpPurpose::Search,
			McpTemplate::Playwright | McpTemplate::ChromeDevtools | McpTemplate::FirefoxMcp => {
				McpPurpose::BrowserUse
			}
		}
	}

	/// Display name, also used as the pre-filled server name.
	pub(crate) fn name(self) -> &'static str {
		match self {
			McpTemplate::Tavily => "Tavily",
			McpTemplate::Exa => "Exa",
			McpTemplate::BraveSearch => "Brave Search API",
			McpTemplate::Perplexity => "Perplexity",
			McpTemplate::Playwright => "Playwright",
			McpTemplate::ChromeDevtools => "Chrome Devtools",
			McpTemplate::FirefoxMcp => "Firefox MCP",
		}
	}

	/// One-line credential requirement shown on the template button.
	pub(crate) fn requirement(self) -> &'static str {
		match self {
			McpTemplate::Tavily | McpTemplate::Perplexity => "Bearer トークン必須",
			McpTemplate::Exa => "認証不要",
			McpTemplate::BraveSearch => "BRAVE_API_KEY 必須",
			McpTemplate::Playwright | McpTemplate::ChromeDevtools | McpTemplate::FirefoxMcp => {
				"認証不要"
			}
		}
	}

	/// Whether `transport` is one of the bundled endpoints or command
	/// configurations (ignores the server name and `for` tag).
	pub(crate) fn matches_transport(self, transport: &McpTransport) -> bool {
		match (self, transport) {
			(McpTemplate::Tavily, McpTransport::Http { url, .. }) => {
				same_endpoint(url, TAVILY_MCP_URL)
			}
			(McpTemplate::Perplexity, McpTransport::Http { url, .. }) => {
				same_endpoint(url, PERPLEXITY_MCP_URL)
			}
			(McpTemplate::Exa, McpTransport::Http { url, .. }) => same_endpoint(url, EXA_MCP_URL),
			(McpTemplate::BraveSearch, McpTransport::Stdio { command, args, .. }) => {
				stdio_uses_package(command, args, BRAVE_SEARCH_PACKAGE)
			}
			(McpTemplate::Playwright, McpTransport::Stdio { command, args, .. }) => {
				stdio_uses_package(command, args, PLAYWRIGHT_PACKAGE)
			}
			(McpTemplate::ChromeDevtools, McpTransport::Stdio { command, args, .. }) => {
				stdio_uses_package(command, args, CHROME_DEVTOOLS_PACKAGE)
			}
			(McpTemplate::FirefoxMcp, McpTransport::Stdio { command, args, .. }) => {
				stdio_uses_package(command, args, FIREFOX_MCP_PACKAGE)
			}
			_ => false,
		}
	}

	/// Whether `server` already represents this template: same template name
	/// (case-insensitive) or the same endpoint / command package.
	pub(crate) fn matches(self, server: &McpServerConfig) -> bool {
		server.name.trim().eq_ignore_ascii_case(self.name())
			|| self.matches_transport(&server.transport)
	}

	/// Whether any configured server (enabled or not) already represents this
	/// template, so its template button must not be selectable.
	pub(crate) fn is_registered(self, servers: &[McpServerConfig]) -> bool {
		servers.iter().any(|server| self.matches(server))
	}

	/// The preset transport configuration with blank credential placeholders.
	pub(crate) fn transport(self) -> McpTransport {
		match self {
			McpTemplate::Tavily => McpTransport::Http {
				url: TAVILY_MCP_URL.to_string(),
				headers: BTreeMap::from([(
					"Authorization".to_string(),
					"Bearer ".to_string(),
				)]),
			},
			McpTemplate::Perplexity => McpTransport::Http {
				url: PERPLEXITY_MCP_URL.to_string(),
				headers: BTreeMap::from([(
					"Authorization".to_string(),
					"Bearer ".to_string(),
				)]),
			},
			McpTemplate::Exa => McpTransport::Http {
				url: EXA_MCP_URL.to_string(),
				headers: BTreeMap::new(),
			},
			McpTemplate::BraveSearch => McpTransport::Stdio {
				command: "npx".to_string(),
				args: vec![
					"-y".to_string(),
					BRAVE_SEARCH_PACKAGE.to_string(),
					"--transport".to_string(),
					"stdio".to_string(),
				],
				env: BTreeMap::from([(BRAVE_API_KEY_ENV.to_string(), String::new())]),
			},
			McpTemplate::Playwright => McpTransport::Stdio {
				command: "npx".to_string(),
				args: vec![
					"@playwright/mcp@latest".to_string(),
					"--headless".to_string(),
				],
				env: BTreeMap::new(),
			},
			McpTemplate::ChromeDevtools => McpTransport::Stdio {
				command: "npx".to_string(),
				args: vec![
					"-y".to_string(),
					"chrome-devtools-mcp@latest".to_string(),
					"--no-usage-statistics".to_string(),
				],
				env: BTreeMap::new(),
			},
			McpTemplate::FirefoxMcp => McpTransport::Stdio {
				command: "npx".to_string(),
				args: vec![
					"-y".to_string(),
					"@mozilla/firefox-mcp@latest".to_string(),
					"--headless".to_string(),
					"--viewport".to_string(),
					"1280x720".to_string(),
				],
				env: BTreeMap::new(),
			},
		}
	}
}

/// Whether a stdio command runs `package` through `npx`: the command is `npx`
/// and one of the arguments is the package name, optionally pinned with a
/// version (`@playwright/mcp@latest` matches `@playwright/mcp`).
fn stdio_uses_package(command: &str, args: &[String], package: &str) -> bool {
	if command.trim() != "npx" {
		return false;
	}
	args.iter().any(|arg| {
		let arg = arg.trim();
		arg == package
			|| arg
				.strip_prefix(package)
				.is_some_and(|rest| rest.starts_with('@'))
	})
}

fn same_endpoint(left: &str, right: &str) -> bool {
	left.trim().trim_end_matches('/') == right.trim().trim_end_matches('/')
}

fn bearer_token(value: &str) -> Option<&str> {
	let mut parts = value.trim().splitn(2, ' ');
	let scheme = parts.next()?;
	let token = parts.next()?.trim();
	(!token.is_empty() && scheme.eq_ignore_ascii_case("bearer")).then_some(token)
}

/// The category a configured server belongs to: its explicit `for` tag when
/// known, otherwise a template whose endpoint/command configuration still
/// matches (legacy configs saved before `for` existed). Ordinary custom
/// servers return `None`.
pub(crate) fn purpose_of(server: &McpServerConfig) -> Option<McpPurpose> {
	McpPurpose::of(server)
}

/// Whether `server` belongs to the "search providers" category: it was added
/// from a search MCP template (`for: "search"`) or, for configs saved before
/// `for` existed, still matches a search endpoint/command package.
#[cfg(test)]
pub(crate) fn is_search_provider(server: &McpServerConfig) -> bool {
	purpose_of(server) == Some(McpPurpose::Search)
}

/// Whether `server` belongs to the "browser automation" category: it was
/// added from a browser MCP template (`for: "browseruse"`) or, for configs
/// saved before `for` existed, still matches a browser template's command.
#[cfg(test)]
pub(crate) fn is_browser_provider(server: &McpServerConfig) -> bool {
	purpose_of(server) == Some(McpPurpose::BrowserUse)
}

/// Checks that search MCP templates have their required credentials filled in:
/// Tavily and Perplexity need `Authorization: Bearer <token>` and Brave
/// Search API needs a non-empty `BRAVE_API_KEY`. Other servers (including
/// Exa) are unaffected.
pub(crate) fn validate_search_template_requirements(
	transport: &McpTransport,
) -> Result<(), String> {
	match transport {
		McpTransport::Http { url, headers } => {
			let bearer_provider = if same_endpoint(url, TAVILY_MCP_URL) {
				Some("Tavily")
			} else if same_endpoint(url, PERPLEXITY_MCP_URL) {
				Some("Perplexity")
			} else {
				None
			};
			if let Some(provider) = bearer_provider {
				let has_bearer = headers.iter().any(|(name, value)| {
					name.trim().eq_ignore_ascii_case("authorization")
						&& bearer_token(value).is_some()
				});
				if !has_bearer {
					return Err(format!(
						"{provider} は Bearer トークン必須です。HTTP ヘッダーに Authorization: Bearer <トークン> を入力してください。"
					));
				}
			}
		}
		McpTransport::Stdio { command, args, env } => {
			let is_brave = stdio_uses_package(command, args, BRAVE_SEARCH_PACKAGE);
			if is_brave {
				let has_key = env.iter().any(|(key, value)| {
					key.trim() == BRAVE_API_KEY_ENV && !value.trim().is_empty()
				});
				if !has_key {
					return Err(
						"Brave Search API は環境変数 BRAVE_API_KEY が必須です。値を入力してください。"
							.into(),
					);
				}
			}
		}
	}
	Ok(())
}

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

/// Stable hash of a server's configuration, used to detect changes between a
/// tool-call proposal and its approval without storing secret headers in the
/// session file.
pub(crate) fn fingerprint(server: &McpServerConfig) -> String {
	let bytes = serde_json::to_vec(server).unwrap_or_default();
	let mut hash: u64 = 0xcbf29ce484222325;
	for byte in bytes {
		hash ^= u64::from(byte);
		hash = hash.wrapping_mul(0x100000001b3);
	}
	format!("{hash:016x}")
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
			let child = spawn_stdio_child(&command, &args, &env)?;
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

#[cfg(not(target_os = "windows"))]
fn spawn_stdio_child(
	command: &str,
	args: &[String],
	env: &BTreeMap<String, String>,
) -> Result<TokioChildProcess, String> {
	TokioChildProcess::new(CommandWrap::with_new(command, |cmd| {
		for arg in args {
			cmd.arg(arg);
		}
		for (key, value) in env {
			cmd.env(key, value);
		}
	}))
	.map_err(|error| format!("MCP サーバーを起動できません: {error}"))
}

#[cfg(target_os = "windows")]
fn spawn_stdio_child(
	command: &str,
	args: &[String],
	env: &BTreeMap<String, String>,
) -> Result<TokioChildProcess, String> {
	let mut errors = Vec::new();
	for invocation in crate::shell::program_invocations(command, args) {
		let mut cmd = invocation.tokio_command();
		for (key, value) in env {
			cmd.env(key, value);
		}
		let mut wrapped = CommandWrap::from(cmd);
		// `TokioChildProcess` wraps the command in a Windows job object; use
		// process-wrap's creation-flags shim so `CREATE_NO_WINDOW` survives
		// the job-object setup and npx's cmd.exe console stays hidden.
		wrapped.wrap(rmcp::transport::child_process::process_wrap::tokio::CreationFlags(
			crate::shell::CREATE_NO_WINDOW,
		));
		match TokioChildProcess::new(wrapped) {
			Ok(child) => return Ok(child),
			Err(error) => {
				errors.push(format!("{}: {error}", invocation.shell.executable()));
			}
		}
	}
	Err(format!(
		"MCP サーバーを起動できません: {}",
		errors.join(" / ")
	))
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
			purpose: None,
			transport: McpTransport::Stdio {
				command: "mock".into(),
				args: Vec::new(),
				env: BTreeMap::new(),
			},
		}
	}

	#[test]
	fn fingerprints_hash_configs_without_leaking_headers() {
		let server = server("remote", true);
		let baseline = fingerprint(&server);
		assert_eq!(baseline.len(), 16);
		assert_eq!(baseline, fingerprint(&server.clone()));
		let mut changed = server;
		changed.transport = McpTransport::Http {
			url: "https://example.test/mcp".into(),
			headers: BTreeMap::from([(
				"Authorization".into(),
				"Bearer super-secret".into(),
			)]),
		};
		let changed_fingerprint = fingerprint(&changed);
		assert_ne!(baseline, changed_fingerprint);
		assert!(!changed_fingerprint.contains("secret"));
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
	fn search_templates_fill_expected_endpoints_and_require_credentials() {
		assert_eq!(McpTemplate::ALL.len(), 7);
		assert_eq!(McpPurpose::Search.templates().len(), 4);
		assert_eq!(McpPurpose::BrowserUse.templates().len(), 3);
		assert_eq!(
			McpPurpose::Search.templates(),
			&[
				McpTemplate::Tavily,
				McpTemplate::Exa,
				McpTemplate::BraveSearch,
				McpTemplate::Perplexity,
			]
		);
		assert_eq!(
			McpPurpose::BrowserUse.templates(),
			&[
				McpTemplate::Playwright,
				McpTemplate::ChromeDevtools,
				McpTemplate::FirefoxMcp,
			]
		);
		for &template in McpTemplate::ALL {
			assert!(template.purpose().templates().contains(&template));
			assert_eq!(
				McpPurpose::from_key(template.purpose().key()),
				Some(template.purpose())
			);
		}
		assert_eq!(McpPurpose::Search.key(), "search");
		assert_eq!(McpPurpose::BrowserUse.key(), "browseruse");

		let tavily = McpTemplate::Tavily.transport();
		assert_eq!(
			tavily,
			McpTransport::Http {
				url: "https://mcp.tavily.com/mcp/".into(),
				headers: BTreeMap::from([(
					"Authorization".to_string(),
					"Bearer ".to_string()
				)]),
			}
		);
		assert!(validate_search_template_requirements(&tavily).is_err());
		let missing_token = McpTransport::Http {
			url: "https://mcp.tavily.com/mcp/".into(),
			headers: BTreeMap::from([(
				"Authorization".to_string(),
				"Bearer ".to_string()
			)]),
		};
		let error = validate_search_template_requirements(&missing_token).unwrap_err();
		assert!(error.contains("Bearer トークン必須"));
		let with_token = McpTransport::Http {
			url: "https://mcp.tavily.com/mcp".into(),
			headers: BTreeMap::from([(
				"authorization".to_string(),
				"bearer tvly-secret".to_string()
			)]),
		};
		assert!(validate_search_template_requirements(&with_token).is_ok());

		let exa = McpTemplate::Exa.transport();
		assert_eq!(
			exa,
			McpTransport::Http {
				url: "https://mcp.exa.ai/mcp".into(),
				headers: BTreeMap::new(),
			}
		);
		assert!(validate_search_template_requirements(&exa).is_ok());
		assert!(
			validate_search_template_requirements(&McpTransport::Http {
				url: "https://example.test/mcp".into(),
				headers: BTreeMap::new(),
			})
			.is_ok()
		);

		let perplexity = McpTemplate::Perplexity.transport();
		assert_eq!(
			perplexity,
			McpTransport::Http {
				url: "https://api.perplexity.ai/mcp".into(),
				headers: BTreeMap::from([(
					"Authorization".to_string(),
					"Bearer ".to_string()
				)]),
			}
		);
		let error = validate_search_template_requirements(&perplexity).unwrap_err();
		assert!(error.contains("Perplexity は Bearer トークン必須"));
		let perplexity_with_token = McpTransport::Http {
			url: "https://api.perplexity.ai/mcp".into(),
			headers: BTreeMap::from([(
				"Authorization".to_string(),
				"Bearer pplx-secret".to_string()
			)]),
		};
		assert!(validate_search_template_requirements(&perplexity_with_token).is_ok());
		let perplexity_custom_name = McpServerConfig {
			name: "pplx".into(),
			enabled: true,
			purpose: None,
			transport: perplexity,
		};
		assert!(McpTemplate::Perplexity.matches(&perplexity_custom_name));

		let brave = McpTemplate::BraveSearch.transport();
		assert_eq!(
			brave,
			McpTransport::Stdio {
				command: "npx".into(),
				args: vec![
					"-y".into(),
					"@brave/brave-search-mcp-server".into(),
					"--transport".into(),
					"stdio".into(),
				],
				env: BTreeMap::from([("BRAVE_API_KEY".to_string(), String::new())]),
			}
		);
		let error = validate_search_template_requirements(&brave).unwrap_err();
		assert!(error.contains("BRAVE_API_KEY"));
		// Registered templates are detected by name, endpoint or command
		// package (regardless of whether the server is enabled).
		let tavily_server = McpServerConfig {
			name: "My Tavily".into(),
			enabled: false,
			purpose: None,
			transport: McpTemplate::Tavily.transport(),
		};
		assert!(McpTemplate::Tavily.matches(&tavily_server));
		assert!(!McpTemplate::Exa.matches(&tavily_server));
		assert!(McpTemplate::Tavily.is_registered(&[tavily_server]));
		let exa_named = McpServerConfig {
			name: "exa".into(),
			enabled: true,
			purpose: None,
			transport: McpTransport::Http {
				url: "https://custom.example/mcp".into(),
				headers: BTreeMap::new(),
			},
		};
		assert!(McpTemplate::Exa.matches(&exa_named));
		let brave_server = McpServerConfig {
			name: "search".into(),
			enabled: true,
			purpose: None,
			transport: McpTemplate::BraveSearch.transport(),
		};
		assert!(McpTemplate::BraveSearch.matches(&brave_server));
		assert!(
			!McpTemplate::BraveSearch.matches(&McpServerConfig::stdio("x", "node", Vec::new()))
		);
		assert!(!McpTemplate::ALL.iter().any(|template| {
			template.is_registered(&[McpServerConfig::http(
				"custom",
				"https://custom.example/mcp",
			)])
		}));

		let with_key = McpTransport::Stdio {
			command: "npx".into(),
			args: vec![
				"-y".into(),
				"@brave/brave-search-mcp-server".into(),
				"--transport".into(),
				"stdio".into(),
			],
			env: BTreeMap::from([("BRAVE_API_KEY".to_string(), "bsa-secret".to_string())]),
		};
		assert!(validate_search_template_requirements(&with_key).is_ok());

		// Search-category classification: the explicit `for: "search"` tag
		// stays search even after the config diverges from the template;
		// legacy configs without the tag still match by endpoint/package,
		// while ordinary custom servers stay in the general list.
		let tagged_custom = McpServerConfig {
			name: "custom-search".into(),
			enabled: true,
			purpose: Some(MCP_PURPOSE_SEARCH.into()),
			transport: McpTransport::Http {
				url: "https://custom.example/mcp".into(),
				headers: BTreeMap::new(),
			},
		};
		assert!(is_search_provider(&tagged_custom));
		let legacy_tavily = McpServerConfig {
			name: "legacy".into(),
			enabled: true,
			purpose: None,
			transport: McpTemplate::Tavily.transport(),
		};
		assert!(is_search_provider(&legacy_tavily));
		let ordinary = McpServerConfig::http("ordinary", "https://custom.example/mcp");
		assert!(!is_search_provider(&ordinary));
		let browseruse = McpServerConfig {
			name: "browser".into(),
			enabled: true,
			purpose: Some("browseruse".into()),
			transport: McpTransport::Http {
				url: "https://browser.example/mcp".into(),
				headers: BTreeMap::new(),
			},
		};
		assert!(!is_search_provider(&browseruse));
		assert!(is_browser_provider(&browseruse));
		assert_eq!(purpose_of(&browseruse), Some(McpPurpose::BrowserUse));
		assert_eq!(purpose_of(&tagged_custom), Some(McpPurpose::Search));
		assert_eq!(purpose_of(&ordinary), None);
		// Unknown `for` tags stay out of both template categories.
		let unknown = McpServerConfig {
			name: "unknown".into(),
			enabled: true,
			purpose: Some("other".into()),
			transport: McpTransport::Http {
				url: "https://other.example/mcp".into(),
				headers: BTreeMap::new(),
			},
		};
		assert_eq!(purpose_of(&unknown), None);
		assert!(!is_search_provider(&unknown));
		assert!(!is_browser_provider(&unknown));
	}

	#[test]
	fn browser_templates_fill_stdio_commands_and_classify_servers() {
		let playwright = McpTemplate::Playwright.transport();
		assert_eq!(
			playwright,
			McpTransport::Stdio {
				command: "npx".into(),
				args: vec!["@playwright/mcp@latest".into(), "--headless".into()],
				env: BTreeMap::new(),
			}
		);
		assert!(validate_search_template_requirements(&playwright).is_ok());
		let chrome = McpTemplate::ChromeDevtools.transport();
		assert_eq!(
			chrome,
			McpTransport::Stdio {
				command: "npx".into(),
				args: vec![
					"-y".into(),
					"chrome-devtools-mcp@latest".into(),
					"--no-usage-statistics".into(),
				],
				env: BTreeMap::new(),
			}
		);
		assert!(validate_search_template_requirements(&chrome).is_ok());
		let firefox = McpTemplate::FirefoxMcp.transport();
		assert_eq!(
			firefox,
			McpTransport::Stdio {
				command: "npx".into(),
				args: vec![
					"-y".into(),
					"@mozilla/firefox-mcp@latest".into(),
					"--headless".into(),
					"--viewport".into(),
					"1280x720".into(),
				],
				env: BTreeMap::new(),
			}
		);
		assert!(validate_search_template_requirements(&firefox).is_ok());

		assert_eq!(McpTemplate::Playwright.name(), "Playwright");
		assert_eq!(McpTemplate::ChromeDevtools.name(), "Chrome Devtools");
		assert_eq!(McpTemplate::FirefoxMcp.name(), "Firefox MCP");
		assert_eq!(McpTemplate::Playwright.purpose(), McpPurpose::BrowserUse);
		assert_eq!(McpTemplate::Playwright.requirement(), "認証不要");

		// Template matching accepts version-pinned packages and ignores the
		// server name; the server is classified as browseruse either by its
		// `for` tag or by the legacy command.
		for template in [
			McpTemplate::Playwright,
			McpTemplate::ChromeDevtools,
			McpTemplate::FirefoxMcp,
		] {
			assert!(template.matches_transport(&template.transport()));
			assert!(template.matches(&McpServerConfig {
				name: "custom".into(),
				enabled: true,
				purpose: None,
				transport: template.transport(),
			}));
			let tagged = McpServerConfig {
				name: template.name().into(),
				enabled: true,
				purpose: Some("browseruse".into()),
				transport: McpTransport::Stdio {
					command: "node".into(),
					args: vec!["server.js".into()],
					env: BTreeMap::new(),
				},
			};
			assert!(template.is_registered(&[tagged]));
		}
		let legacy_playwright = McpServerConfig {
			name: "browser".into(),
			enabled: true,
			purpose: None,
			transport: McpTemplate::Playwright.transport(),
		};
		assert!(is_browser_provider(&legacy_playwright));
		assert!(!is_search_provider(&legacy_playwright));
		assert_eq!(purpose_of(&legacy_playwright), Some(McpPurpose::BrowserUse));
		assert!(!McpTemplate::Playwright.matches(&McpServerConfig::stdio(
			"x",
			"node",
			Vec::new()
		)));
		assert!(!McpTemplate::Playwright.is_registered(&[McpServerConfig::stdio(
			"browser",
			"npx",
			vec!["@playwright/test".into()],
		)]));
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

	#[cfg(target_os = "windows")]
	#[test]
	fn spawns_stdio_children_through_the_windows_shell() {
		let env = BTreeMap::from([("HARNESS_MCP_TEST".to_string(), "1".to_string())]);
		runtime().block_on(async {
			let child = spawn_stdio_child("cmd.exe", &["/C".into(), "exit".into()], &env)
				.expect("stdio child through Windows shell");
			drop(child);
		});
	}
}
