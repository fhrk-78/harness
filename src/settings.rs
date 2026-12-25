//! App-wide settings saved in `data_dir/settings.json`. Nothing here
//! depends on NSH.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::custom_provider::{self, CustomProviderConfig};

const FILE_NAME: &str = "settings.json";
/// Version of the settings file schema written by this build.
pub(crate) const SCHEMA_VERSION: u32 = 1;

/// Default text size in points for the app's UI (`None` in the settings
/// follows the system's text size, which is this at scale 1).
pub const UI_DEFAULT_FONT_SIZE_PT: f32 = 14.0;
/// Default text size in points for Markdown code and diff views.
pub const CODE_DEFAULT_FONT_SIZE_PT: f32 = 13.0;
/// Smallest custom text size accepted in `settings.json` and the settings UI.
pub const MIN_FONT_SIZE_PT: f32 = 6.0;
/// Largest custom text size accepted in `settings.json` and the settings UI.
pub const MAX_FONT_SIZE_PT: f32 = 48.0;

/// The provider/model pair for a configured helper model (title generation
/// or approval risk judgement).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelChoice {
	pub provider: String,
	pub model: String,
}

/// Which appearance the app uses: the system's or a fixed one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ThemeMode {
	/// Follow the operating system's light/dark setting.
	#[default]
	System,
	/// Always light.
	Light,
	/// Always dark.
	Dark,
}

impl ThemeMode {
	/// Every choice, in selector order.
	pub const ALL: &'static [ThemeMode] = &[ThemeMode::System, ThemeMode::Light, ThemeMode::Dark];

	/// The label shown in the settings dropdown.
	pub fn label(self) -> &'static str {
		match self {
			ThemeMode::System => "システム",
			ThemeMode::Light => "ライト",
			ThemeMode::Dark => "ダーク",
		}
	}

	/// Stable value used in the selector's item list.
	pub fn key(self) -> &'static str {
		match self {
			ThemeMode::System => "system",
			ThemeMode::Light => "light",
			ThemeMode::Dark => "dark",
		}
	}

	/// Parses a selector value.
	pub fn from_key(key: &str) -> Option<Self> {
		Self::ALL.iter().copied().find(|mode| mode.key() == key)
	}
}

/// Which key sends a chat message (Shift+Enter always inserts a newline).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SendKey {
	/// Enter sends; Shift+Enter inserts a newline.
	#[default]
	Enter,
	/// Ctrl+Enter sends; Enter and Shift+Enter insert a newline.
	CtrlEnter,
}

impl SendKey {
	/// Every choice, in selector order.
	pub const ALL: &'static [SendKey] = &[SendKey::Enter, SendKey::CtrlEnter];

	/// The label shown in the settings dropdown.
	pub fn label(self) -> &'static str {
		match self {
			SendKey::Enter => "Enterで送信（デフォルト）",
			SendKey::CtrlEnter => "Enter+Ctrlで送信",
		}
	}

	/// Stable value used in the selector's item list.
	pub fn key(self) -> &'static str {
		match self {
			SendKey::Enter => "enter",
			SendKey::CtrlEnter => "ctrl-enter",
		}
	}

	/// Parses a selector value.
	pub fn from_key(key: &str) -> Option<Self> {
		Self::ALL.iter().copied().find(|send_key| send_key.key() == key)
	}

	/// Whether this key choice works in a terminal UI. A terminal cannot
	/// reliably tell Ctrl+Enter from other control/Enter sequences, so only
	/// Enter-to-send is available there.
	pub fn available_in_terminal(self) -> bool {
		matches!(self, SendKey::Enter)
	}

	/// The send key in effect: the terminal (TUI) idiom always sends with
	/// Enter, falling back from a stored Ctrl+Enter preference.
	pub fn effective(self, terminal: bool) -> Self {
		if terminal { SendKey::Enter } else { self }
	}
}

/// How the app connects to one MCP server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "kebab-case")]
pub enum McpTransport {
	/// Spawn a local command and talk MCP over stdin/stdout.
	Stdio {
		command: String,
		#[serde(default)]
		args: Vec<String>,
		/// Extra environment variables passed to the child process.
		#[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
		env: BTreeMap<String, String>,
	},
	/// Connect to a Streamable HTTP MCP endpoint.
	Http {
		url: String,
		/// Extra HTTP headers sent with every request.
		#[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
		headers: BTreeMap<String, String>,
	},
}

/// Internal purpose tag persisted as the `for` field (e.g. `"search"` for
/// search MCP template servers, `"browseruse"` for browser automation ones).
pub const MCP_PURPOSE_SEARCH: &str = "search";
/// Purpose tag for servers added from the browser automation templates.
pub const MCP_PURPOSE_BROWSERUSE: &str = "browseruse";

/// One configured MCP server in `settings.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpServerConfig {
	/// Unique display name, also used in the exposed tool prefix.
	pub name: String,
	/// Whether the app connects to this server and offers its tools.
	#[serde(default = "default_enabled")]
	pub enabled: bool,
	/// Internal purpose tag, saved as JSON `"for"` (e.g. `"search"`). `None`
	/// for ordinary MCP servers added without a template.
	#[serde(rename = "for", default, skip_serializing_if = "Option::is_none")]
	pub purpose: Option<String>,
	/// Transport configuration.
	pub transport: McpTransport,
}

fn default_enabled() -> bool {
	true
}

impl McpServerConfig {
	/// A stdio server using `command` and `args`.
	#[cfg(test)]
	pub fn stdio(name: &str, command: &str, args: Vec<String>) -> Self {
		Self {
			name: name.trim().to_string(),
			enabled: true,
			purpose: None,
			transport: McpTransport::Stdio {
				command: command.trim().to_string(),
				args,
				env: BTreeMap::new(),
			},
		}
	}

	/// A Streamable HTTP server at `url`.
	#[cfg(test)]
	pub fn http(name: &str, url: &str) -> Self {
		Self {
			name: name.trim().to_string(),
			enabled: true,
			purpose: None,
			transport: McpTransport::Http {
				url: url.trim().to_string(),
				headers: BTreeMap::new(),
			},
		}
	}
}

/// The code font size in effect: the configured size or the default 13pt.
pub fn code_font_size(size: Option<f32>) -> f32 {
	size.unwrap_or(CODE_DEFAULT_FONT_SIZE_PT)
}

/// Settings editable in the settings dialog.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
	/// Schema version of the saved settings file.
	#[serde(default)]
	pub schema_version: u32,
	/// `None`: titles are derived from the first user message (no model).
	pub title_model: Option<ModelChoice>,
	/// `None`: the Auto approval policy falls back to manual approval.
	pub judge_model: Option<ModelChoice>,
	/// Automatically summarize older conversation messages when estimated
	/// context usage reaches [`crate::context::AUTO_COMPACT_PERCENT`].
	pub auto_compact: bool,
	/// Show an OS notification (`nsh`'s `Notifications`) when an agent
	/// response completes. Terminals (TUI) have no notifications.
	pub notify_response: bool,
	/// Which key sends a chat message.
	pub send_key: SendKey,
	/// System, light or dark appearance.
	pub theme_mode: ThemeMode,
	/// Custom font family stack (CSS `font-family` list) for the app's UI.
	/// `None` (or blank) keeps the system font.
	pub ui_font_family: Option<String>,
	/// Custom base text size in points for the app's UI. `None` follows the
	/// system's text size ([`UI_DEFAULT_FONT_SIZE_PT`] at scale 1).
	pub ui_font_size: Option<f32>,
	/// Custom font family stack for Markdown code and diff views. `None`
	/// (or blank) keeps the default monospaced font.
	pub code_font_family: Option<String>,
	/// Custom text size in points for Markdown code and diff views. `None`
	/// keeps [`CODE_DEFAULT_FONT_SIZE_PT`].
	pub code_font_size: Option<f32>,
	/// API key overrides per provider key (genai `AdapterKind` lowercase).
	/// Missing or empty falls back to the adapter's environment variable.
	pub provider_api_keys: BTreeMap<String, String>,
	/// Explicit provider on/off overrides per provider key. Missing means the
	/// provider is enabled when an API key is available (or the user typed an
	/// override key).
	pub provider_enabled: BTreeMap<String, bool>,
	/// Skill names turned off in the skills settings tab. Disabled skills are
	/// omitted from the skill catalog and `read_skill`.
	pub disabled_skills: Vec<String>,
	/// Configured external MCP servers (stdio commands and Streamable HTTP
	/// endpoints). Disabled servers are neither connected nor offered to the
	/// model.
	pub mcp_servers: Vec<McpServerConfig>,
	/// User-defined OpenAI-compatible model providers, with the models and
	/// pricing/context metadata cached from their `/models` endpoint.
	pub custom_providers: Vec<CustomProviderConfig>,
}

impl Default for AppSettings {
	fn default() -> Self {
		Self {
			schema_version: SCHEMA_VERSION,
			title_model: None,
			judge_model: None,
			auto_compact: true,
			notify_response: false,
			send_key: SendKey::Enter,
			theme_mode: ThemeMode::System,
			ui_font_family: None,
			ui_font_size: None,
			code_font_family: None,
			code_font_size: None,
			provider_api_keys: BTreeMap::new(),
			provider_enabled: BTreeMap::new(),
			disabled_skills: Vec::new(),
			mcp_servers: Vec::new(),
			custom_providers: Vec::new(),
		}
	}
}

fn normalize(selection: Option<ModelChoice>) -> Option<ModelChoice> {
	let selection = selection?;
	let provider = selection.provider.trim();
	let model = selection.model.trim();
	if provider.is_empty() || model.is_empty() {
		None
	} else {
		Some(ModelChoice {
			provider: provider.to_string(),
			model: model.to_string(),
		})
	}
}

fn normalize_font_family(family: Option<&str>) -> Option<String> {
	let family = family?.trim();
	(!family.is_empty()).then(|| family.to_string())
}

fn normalize_font_size(size: Option<f32>) -> Option<f32> {
	size.filter(|size| {
		size.is_finite() && (MIN_FONT_SIZE_PT..=MAX_FONT_SIZE_PT).contains(size)
	})
}

fn normalize_api_keys(keys: &BTreeMap<String, String>) -> BTreeMap<String, String> {
	keys.iter()
		.filter_map(|(provider, key)| {
			let provider = provider.trim().to_ascii_lowercase();
			let key = key.trim().to_string();
			if provider.is_empty() || key.is_empty() {
				None
			} else {
				Some((provider, key))
			}
		})
		.collect()
}

fn normalize_enabled(enabled: &BTreeMap<String, bool>) -> BTreeMap<String, bool> {
	enabled
		.iter()
		.filter_map(|(provider, enabled)| {
			let provider = provider.trim().to_ascii_lowercase();
			(!provider.is_empty()).then_some((provider, *enabled))
		})
		.collect()
}

fn normalize_disabled_skills(skills: &[String]) -> Vec<String> {
	let mut normalized: Vec<String> = skills
		.iter()
		.map(|skill| skill.trim().to_string())
		.filter(|skill| !skill.is_empty())
		.collect();
	normalized.sort();
	normalized.dedup();
	normalized
}

fn normalize_mcp_purpose(purpose: Option<&str>) -> Option<String> {
	let purpose = purpose?.trim();
	if purpose.is_empty() {
		None
	} else {
		Some(purpose.to_ascii_lowercase())
	}
}

fn normalize_mcp_map(values: &BTreeMap<String, String>) -> BTreeMap<String, String> {
	values
		.iter()
		.filter_map(|(key, value)| {
			let key = key.trim();
			if key.is_empty() {
				None
			} else {
				Some((key.to_string(), value.trim().to_string()))
			}
		})
		.collect()
}

fn normalize_mcp_servers(servers: &[McpServerConfig]) -> Vec<McpServerConfig> {
	let mut normalized: Vec<McpServerConfig> = Vec::new();
	for server in servers {
		let name = server.name.trim();
		if name.is_empty()
			|| normalized
				.iter()
				.any(|existing| existing.name.eq_ignore_ascii_case(name))
		{
			continue;
		}
		let transport = match &server.transport {
			McpTransport::Stdio {
				command,
				args,
				env,
			} => {
				let command = command.trim();
				if command.is_empty() {
					continue;
				}
				let args: Vec<String> = args
					.iter()
					.map(|arg| arg.trim().to_string())
					.filter(|arg| !arg.is_empty())
					.collect();
				McpTransport::Stdio {
					command: command.to_string(),
					args,
					env: normalize_mcp_map(env),
				}
			}
			McpTransport::Http { url, headers } => {
				let url = url.trim();
				if url.is_empty() {
					continue;
				}
				McpTransport::Http {
					url: url.to_string(),
					headers: normalize_mcp_map(headers),
				}
			}
		};
		normalized.push(McpServerConfig {
			name: name.to_string(),
			enabled: server.enabled,
			purpose: normalize_mcp_purpose(server.purpose.as_deref()),
			transport,
		});
	}
	normalized
}

/// The settings file under `data_dir`.
pub fn path(data_dir: &Path) -> PathBuf {
	data_dir.join(FILE_NAME)
}

/// Loads the settings saved in `data_dir`; defaults when there is none or
/// the file is unreadable/invalid. A corrupt file is preserved as
/// `settings.json.corrupt` before falling back.
pub fn load(data_dir: &Path) -> AppSettings {
	let file = path(data_dir);
	let mut settings = match std::fs::read_to_string(&file) {
		Ok(text) => match serde_json::from_str::<AppSettings>(&text) {
			Ok(settings) => settings,
			Err(_) => {
				crate::storage::backup_corrupt(&file);
				AppSettings::default()
			}
		},
		Err(_) => AppSettings::default(),
	};
	settings.schema_version = SCHEMA_VERSION;
	settings.title_model = normalize(settings.title_model);
	settings.judge_model = normalize(settings.judge_model);
	settings.ui_font_family = normalize_font_family(settings.ui_font_family.as_deref());
	settings.ui_font_size = normalize_font_size(settings.ui_font_size);
	settings.code_font_family = normalize_font_family(settings.code_font_family.as_deref());
	settings.code_font_size = normalize_font_size(settings.code_font_size);
	settings.provider_api_keys = normalize_api_keys(&settings.provider_api_keys);
	settings.provider_enabled = normalize_enabled(&settings.provider_enabled);
	settings.disabled_skills = normalize_disabled_skills(&settings.disabled_skills);
	settings.mcp_servers = normalize_mcp_servers(&settings.mcp_servers);
	settings.custom_providers = custom_provider::normalize_providers(&settings.custom_providers);
	settings
}

/// Writes the settings into `data_dir`.
pub fn save(data_dir: &Path, settings: &AppSettings) -> Result<(), String> {
	std::fs::create_dir_all(data_dir)
		.map_err(|error| format!("設定のフォルダを作れません: {error}"))?;
	let settings = AppSettings {
		schema_version: SCHEMA_VERSION,
		title_model: normalize(settings.title_model.clone()),
		judge_model: normalize(settings.judge_model.clone()),
		auto_compact: settings.auto_compact,
		notify_response: settings.notify_response,
		send_key: settings.send_key,
		theme_mode: settings.theme_mode,
		ui_font_family: normalize_font_family(settings.ui_font_family.as_deref()),
		ui_font_size: normalize_font_size(settings.ui_font_size),
		code_font_family: normalize_font_family(settings.code_font_family.as_deref()),
		code_font_size: normalize_font_size(settings.code_font_size),
		provider_api_keys: normalize_api_keys(&settings.provider_api_keys),
		provider_enabled: normalize_enabled(&settings.provider_enabled),
		disabled_skills: normalize_disabled_skills(&settings.disabled_skills),
		mcp_servers: normalize_mcp_servers(&settings.mcp_servers),
		custom_providers: custom_provider::normalize_providers(&settings.custom_providers),
	};
	let json = serde_json::to_string_pretty(&settings)
		.map_err(|error| format!("設定を保存できません: {error}"))?;
	crate::storage::write_atomic(&path(data_dir), &json)
		.map_err(|error| format!("設定を保存できません: {error}"))
}

#[cfg(test)]
mod tests {
	use super::*;

	fn temp_dir(name: &str) -> PathBuf {
		std::env::temp_dir().join(format!(
			"harness-settings-{name}-{}-{}",
			std::process::id(),
			std::time::SystemTime::now()
				.duration_since(std::time::UNIX_EPOCH)
				.unwrap()
				.as_nanos()
		))
	}

	#[test]
	fn round_trips_helper_models_and_falls_back_on_invalid_files() {
		let dir = temp_dir("roundtrip");
		assert_eq!(load(&dir), AppSettings::default());

		let mut api_keys = BTreeMap::new();
		api_keys.insert(" OpenAI ".into(), " sk-test ".into());
		api_keys.insert("empty".into(), "   ".into());
		let mut provider_enabled = BTreeMap::new();
		provider_enabled.insert("Groq".into(), false);
		let settings = AppSettings {
			schema_version: SCHEMA_VERSION,
			title_model: Some(ModelChoice {
				provider: " Local ".into(),
				model: " mini-title ".into(),
			}),
			judge_model: Some(ModelChoice {
				provider: " Judge ".into(),
				model: " mini-judge ".into(),
			}),
			auto_compact: false,
			notify_response: true,
			send_key: SendKey::CtrlEnter,
			theme_mode: ThemeMode::Dark,
			ui_font_family: Some(" Inter, 'Noto Sans JP', sans-serif ".into()),
			ui_font_size: Some(15.0),
			code_font_family: Some(" 'JetBrains Mono', monospace ".into()),
			code_font_size: Some(12.5),
			provider_api_keys: api_keys,
			provider_enabled,
			disabled_skills: vec![
				" hide-skill ".into(),
				"alpha".into(),
				"alpha".into(),
				"".into(),
			],
			mcp_servers: vec![
				McpServerConfig {
					name: " files ".into(),
					enabled: true,
					purpose: Some(" Search ".into()),
					transport: McpTransport::Stdio {
						command: " npx ".into(),
						args: vec![" -y ".into(), "".into()],
						env: BTreeMap::from([
							(" API_KEY ".into(), " secret ".into()),
							("   ".into(), "ignored".into()),
						]),
					},
				},
				McpServerConfig {
					name: "remote".into(),
					enabled: true,
					purpose: Some("   ".into()),
					transport: McpTransport::Http {
						url: " https://example.test/mcp ".into(),
						headers: BTreeMap::from([(
							" Authorization ".into(),
							" Bearer token ".into(),
						)]),
					},
				},
				McpServerConfig {
					name: "FILES".into(),
					enabled: false,
					purpose: Some("search".into()),
					transport: McpTransport::Http {
						url: "https://duplicate.test".into(),
						headers: BTreeMap::new(),
					},
				},
				McpServerConfig::stdio("", "npx", Vec::new()),
				McpServerConfig::stdio("empty-command", "   ", Vec::new()),
			],
			custom_providers: vec![
				CustomProviderConfig {
					id: " custom-1 ".into(),
					name: " My Gateway ".into(),
					base_url: " https://gateway.test/v1/ ".into(),
					api_key: " sk-custom ".into(),
					enabled: true,
					models: vec![custom_provider::ModelMetadata {
						id: " model-a ".into(),
						max_context_tokens: Some(128_000),
						pricing: custom_provider::ModelPricing {
							input: Some(0.000001),
							output: Some(0.000002),
							cache_read: Some(0.0000001),
							cache_write: Some(0.0000002),
						},
					}],
					models_fetched_at: Some(99),
				},
				CustomProviderConfig {
					id: "custom-2".into(),
					name: "MY GATEWAY".into(),
					base_url: "https://duplicate.test/v1".into(),
					api_key: String::new(),
					enabled: true,
					models: Vec::new(),
					models_fetched_at: None,
				},
			],
		};
		save(&dir, &settings).unwrap();
		assert!(path(&dir).ends_with("settings.json"));
		let raw = std::fs::read_to_string(path(&dir)).unwrap();
		assert!(raw.contains("\"for\": \"search\""), "{raw}");
		assert!(!raw.contains("\"purpose\""), "{raw}");
		assert!(raw.contains("\"custom_providers\""), "{raw}");
		assert!(raw.contains("\"max_context_tokens\": 128000"), "{raw}");
		assert!(raw.contains("\"input\": 1e-6"), "{raw}");
		let mut expected_api_keys = BTreeMap::new();
		expected_api_keys.insert("openai".to_string(), "sk-test".to_string());
		let mut expected_provider_enabled = BTreeMap::new();
		expected_provider_enabled.insert("groq".to_string(), false);
		assert_eq!(
			load(&dir),
			AppSettings {
				schema_version: SCHEMA_VERSION,
				title_model: Some(ModelChoice {
					provider: "Local".into(),
					model: "mini-title".into(),
				}),
				judge_model: Some(ModelChoice {
					provider: "Judge".into(),
					model: "mini-judge".into(),
				}),
				auto_compact: false,
				notify_response: true,
				send_key: SendKey::CtrlEnter,
				theme_mode: ThemeMode::Dark,
				ui_font_family: Some("Inter, 'Noto Sans JP', sans-serif".into()),
				ui_font_size: Some(15.0),
				code_font_family: Some("'JetBrains Mono', monospace".into()),
				code_font_size: Some(12.5),
				provider_api_keys: expected_api_keys,
				provider_enabled: expected_provider_enabled,
				disabled_skills: vec!["alpha".into(), "hide-skill".into()],
				mcp_servers: vec![
					McpServerConfig {
						name: "files".into(),
						enabled: true,
						purpose: Some("search".into()),
						transport: McpTransport::Stdio {
							command: "npx".into(),
							args: vec!["-y".into()],
							env: BTreeMap::from([("API_KEY".into(), "secret".into())]),
						},
					},
					McpServerConfig {
						name: "remote".into(),
						enabled: true,
						purpose: None,
						transport: McpTransport::Http {
							url: "https://example.test/mcp".into(),
							headers: BTreeMap::from([(
								"Authorization".into(),
								"Bearer token".into(),
							)]),
						},
					},
				],
				custom_providers: vec![CustomProviderConfig {
					id: "custom-1".into(),
					name: "My Gateway".into(),
					base_url: "https://gateway.test/v1".into(),
					api_key: "sk-custom".into(),
					enabled: true,
					models: vec![custom_provider::ModelMetadata {
						id: "model-a".into(),
						max_context_tokens: Some(128_000),
						pricing: custom_provider::ModelPricing {
							input: Some(0.000001),
							output: Some(0.000002),
							cache_read: Some(0.0000001),
							cache_write: Some(0.0000002),
						},
					}],
					models_fetched_at: Some(99),
				}],
			}
		);

		// Older files without `auto_compact`/`send_key`/`theme_mode`/provider
		// maps default to on, Enter-to-send, system appearance and empty maps.
		std::fs::write(
			path(&dir),
			r#"{"title_model":{"provider":"p","model":"m"}}"#,
		)
		.unwrap();
		let loaded = load(&dir);
		assert_eq!(loaded.title_model, Some(ModelChoice {
			provider: "p".into(),
			model: "m".into(),
		}));
		assert!(loaded.auto_compact);
		assert!(!loaded.notify_response);
		assert_eq!(loaded.send_key, SendKey::Enter);
		assert_eq!(loaded.theme_mode, ThemeMode::System);
		assert_eq!(loaded.ui_font_family, None);
		assert_eq!(loaded.ui_font_size, None);
		assert_eq!(loaded.code_font_family, None);
		assert_eq!(loaded.code_font_size, None);
		assert!(loaded.provider_api_keys.is_empty());
		assert!(loaded.provider_enabled.is_empty());
		assert!(loaded.disabled_skills.is_empty());
		assert!(loaded.mcp_servers.is_empty());
		assert!(loaded.custom_providers.is_empty());

		assert_eq!(ThemeMode::default(), ThemeMode::System);
		assert_eq!(ThemeMode::ALL.len(), 3);
		for mode in ThemeMode::ALL {
			assert_eq!(ThemeMode::from_key(mode.key()), Some(*mode));
		}
		assert_eq!(ThemeMode::from_key("unknown"), None);
		assert_eq!(
			serde_json::to_string(&ThemeMode::Light).unwrap(),
			"\"light\""
		);
		assert_eq!(
			serde_json::from_str::<ThemeMode>("\"dark\"").unwrap(),
			ThemeMode::Dark
		);

		assert_eq!(SendKey::default(), SendKey::Enter);
		assert_eq!(SendKey::ALL.len(), 2);
		for key in SendKey::ALL {
			assert_eq!(SendKey::from_key(key.key()), Some(*key));
		}
		assert_eq!(SendKey::from_key("unknown"), None);
		assert_eq!(
			serde_json::from_str::<SendKey>("\"ctrl-enter\"").unwrap(),
			SendKey::CtrlEnter
		);
		assert_eq!(
			serde_json::to_string(&SendKey::CtrlEnter).unwrap(),
			"\"ctrl-enter\""
		);

		// The TUI cannot reliably distinguish Ctrl+Enter, so it always sends
		// with Enter and disables the Ctrl+Enter option.
		assert!(SendKey::Enter.available_in_terminal());
		assert!(!SendKey::CtrlEnter.available_in_terminal());
		assert_eq!(SendKey::CtrlEnter.effective(true), SendKey::Enter);
		assert_eq!(SendKey::CtrlEnter.effective(false), SendKey::CtrlEnter);
		assert_eq!(SendKey::Enter.effective(false), SendKey::Enter);

		std::fs::write(path(&dir), "not json").unwrap();
		assert_eq!(load(&dir), AppSettings::default());
		assert!(dir.join("settings.json.corrupt").is_file());
		std::fs::write(
			path(&dir),
			r#"{"title_model":{"provider":" ","model":"m"},"judge_model":{"provider":"p","model":""}}"#,
		)
		.unwrap();
		assert_eq!(load(&dir), AppSettings::default());
		// Old files with a manual context limit are ignored gracefully.
		std::fs::write(path(&dir), r#"{"context_limit_tokens":0}"#).unwrap();
		assert_eq!(load(&dir), AppSettings::default());
		let _ = std::fs::remove_dir_all(&dir);
	}

	#[test]
	fn normalizes_font_settings() {
		let dir = temp_dir("fonts");
		std::fs::create_dir_all(&dir).unwrap();
		std::fs::write(
			path(&dir),
			r#"{
				"ui_font_family": "   ",
				"ui_font_size": 2.0,
				"code_font_family": "  'JetBrains Mono', monospace  ",
				"code_font_size": 99.0
			}"#,
		)
		.unwrap();
		let loaded = load(&dir);
		assert_eq!(loaded.ui_font_family, None);
		assert_eq!(loaded.ui_font_size, None);
		assert_eq!(
			loaded.code_font_family.as_deref(),
			Some("'JetBrains Mono', monospace")
		);
		assert_eq!(loaded.code_font_size, None);

		// The settings UI and `settings.json` share the accepted range.
		assert_eq!(
			normalize_font_size(Some(MIN_FONT_SIZE_PT)),
			Some(MIN_FONT_SIZE_PT)
		);
		assert_eq!(
			normalize_font_size(Some(MAX_FONT_SIZE_PT)),
			Some(MAX_FONT_SIZE_PT)
		);
		assert_eq!(normalize_font_size(Some(f32::NAN)), None);
		assert_eq!(normalize_font_size(Some(f32::INFINITY)), None);
		let _ = std::fs::remove_dir_all(&dir);
	}

	#[test]
	fn legacy_mcp_transports_default_to_empty_env_and_headers() {
		let dir = temp_dir("mcp-legacy");
		std::fs::create_dir_all(&dir).unwrap();
		std::fs::write(
			path(&dir),
			r#"{
				"mcp_servers": [
					{"name": "s", "transport": {"type": "stdio", "command": "npx", "args": ["-y"]}},
					{"name": "h", "transport": {"type": "http", "url": "https://example.test/mcp"}}
				]
			}"#,
		)
		.unwrap();
		let loaded = load(&dir);
		assert_eq!(loaded.mcp_servers.len(), 2);
		assert_eq!(
			loaded.mcp_servers[0].transport,
			McpTransport::Stdio {
				command: "npx".into(),
				args: vec!["-y".into()],
				env: BTreeMap::new(),
			}
		);
		assert_eq!(loaded.mcp_servers[0].purpose, None);
		assert_eq!(loaded.mcp_servers[1].purpose, None);
		assert!(
			matches!(&loaded.mcp_servers[1].transport, McpTransport::Http { url, headers } if url == "https://example.test/mcp" && headers.is_empty())
		);
		assert_eq!(
			McpServerConfig::http("h", " https://example.test/mcp ").transport,
			loaded.mcp_servers[1].transport
		);
		let _ = std::fs::remove_dir_all(&dir);
	}
}
