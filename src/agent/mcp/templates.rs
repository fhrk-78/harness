//! Search / browser MCP server templates (`McpPurpose`, `McpTemplate`) that
//! fill the add-server form, plus the server classification helpers.

use std::collections::BTreeMap;

use crate::core::settings::{
	MCP_PURPOSE_BROWSERUSE, MCP_PURPOSE_SEARCH, McpServerConfig, McpTransport,
};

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
	pub(crate) fn label_key(self) -> &'static str {
		match self {
			McpPurpose::Search => "enum.mcp_purpose_search",
			McpPurpose::BrowserUse => "enum.mcp_purpose_browseruse",
		}
	}

	/// Empty-state text when no server is in this category.
	pub(crate) fn empty_label_key(self) -> &'static str {
		match self {
			McpPurpose::Search => "enum.mcp_purpose_search_empty",
			McpPurpose::BrowserUse => "enum.mcp_purpose_browseruse_empty",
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
				headers: BTreeMap::from([("Authorization".to_string(), "Bearer ".to_string())]),
			},
			McpTemplate::Perplexity => McpTransport::Http {
				url: PERPLEXITY_MCP_URL.to_string(),
				headers: BTreeMap::from([("Authorization".to_string(), "Bearer ".to_string())]),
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
