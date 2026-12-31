//! App-wide settings saved in `data_dir/settings.json`. Nothing here
//! depends on NSH.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::core::custom_provider::{self, CustomProviderConfig};

const FILE_NAME: &str = "settings.json";
/// Version of the settings file schema written by this build.
pub(crate) const SCHEMA_VERSION: u32 = 1;
/// `schema_version` of onboarding choices kept in the app's key-value
/// storage (`nsh/storage`).
const ONBOARDING_STORAGE_VERSION: u32 = 1;
/// Key of the onboarding entry in the app's key-value storage.
pub(crate) const ONBOARDING_STORAGE_KEY: &str = "onboarding";

/// The choices made on the first-launch onboarding screen, kept in the
/// app's storage (`nsh/storage`, `storage.json` in `data_dir`) so they
/// apply when the headless test runner has no `data_dir` either. A missing
/// or unreadable entry means "show onboarding", which is what a first
/// launch sees.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OnboardingSettings {
	/// Schema version of the stored entry.
	#[serde(default)]
	pub schema_version: u32,
	pub theme_mode: ThemeMode,
	pub send_key: SendKey,
	pub notify_response: bool,
}

impl Default for OnboardingSettings {
	fn default() -> Self {
		Self {
			schema_version: ONBOARDING_STORAGE_VERSION,
			theme_mode: ThemeMode::default(),
			send_key: SendKey::default(),
			notify_response: false,
		}
	}
}

/// Applies onboarding choices to an [`AppSettings`] (used when the
/// settings could not be saved yet, e.g. no data directory).
impl AppSettings {
	/// The settings with `onboarding`'s choices applied.
	pub fn with_onboarding(mut self, onboarding: &OnboardingSettings) -> Self {
		self.theme_mode = onboarding.theme_mode;
		self.send_key = onboarding.send_key;
		self.notify_response = onboarding.notify_response;
		self
	}
}

/// Parses the stored onboarding entry. `None` when the text is missing or
/// not valid onboarding JSON (the screen is shown again).
pub fn parse_onboarding(text: Option<&str>) -> Option<OnboardingSettings> {
	let mut onboarding: OnboardingSettings = serde_json::from_str(text?).ok()?;
	onboarding.schema_version = ONBOARDING_STORAGE_VERSION;
	Some(onboarding)
}

/// Serializes onboarding choices for storage.
pub fn onboarding_to_json(onboarding: &OnboardingSettings) -> String {
	serde_json::to_string(&OnboardingSettings {
		schema_version: ONBOARDING_STORAGE_VERSION,
		..onboarding.clone()
	})
	.unwrap_or_default()
}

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

	/// The catalog key (`locales/`) of the label shown in the settings
	/// dropdown.
	pub fn label_key(self) -> &'static str {
		match self {
			ThemeMode::System => "enum.theme_mode_system",
			ThemeMode::Light => "enum.theme_mode_light",
			ThemeMode::Dark => "enum.theme_mode_dark",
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

	/// The catalog key (`locales/`) of the label shown in the settings
	/// dropdown.
	pub fn label_key(self) -> &'static str {
		match self {
			SendKey::Enter => "enum.send_key_enter",
			SendKey::CtrlEnter => "enum.send_key_ctrl_enter",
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
		Self::ALL
			.iter()
			.copied()
			.find(|send_key| send_key.key() == key)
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
	/// context usage reaches [`crate::core::context::AUTO_COMPACT_PERCENT`].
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
	/// The language the app shows its text in (a BCP 47 tag such as `ja` or
	/// `en`). `None` follows the user's preferred languages matched against
	/// the available languages, falling back to English.
	pub language: Option<String>,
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
			language: None,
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
	size.filter(|size| size.is_finite() && (MIN_FONT_SIZE_PT..=MAX_FONT_SIZE_PT).contains(size))
}

fn normalize_language(language: Option<&str>) -> Option<String> {
	let language = language?.trim();
	(!language.is_empty()).then(|| language.to_string())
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
			McpTransport::Stdio { command, args, env } => {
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
				crate::core::storage::backup_corrupt(&file);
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
	settings.language = normalize_language(settings.language.as_deref());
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
		language: normalize_language(settings.language.as_deref()),
		provider_api_keys: normalize_api_keys(&settings.provider_api_keys),
		provider_enabled: normalize_enabled(&settings.provider_enabled),
		disabled_skills: normalize_disabled_skills(&settings.disabled_skills),
		mcp_servers: normalize_mcp_servers(&settings.mcp_servers),
		custom_providers: custom_provider::normalize_providers(&settings.custom_providers),
	};
	let json = serde_json::to_string_pretty(&settings)
		.map_err(|error| format!("設定を保存できません: {error}"))?;
	crate::core::storage::write_atomic(&path(data_dir), &json)
		.map_err(|error| format!("設定を保存できません: {error}"))
}

#[cfg(test)]
mod tests;
