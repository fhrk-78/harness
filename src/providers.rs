//! Provider profiles: each a named OpenAI-compatible endpoint with its token
//! and the models it offers, kept in `data_dir()/providers.json`.
//!
//! Nothing here depends on NSH: the UI and the agent layer share these types.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

const FILE_NAME: &str = "providers.json";

/// The header OpenCode Go uses to route and cache one conversation.
pub const OPENCODE_SESSION_HEADER: &str = "x-opencode-session";

/// The name the built-in, key-less Mock provider uses in the UI.
pub const MOCK_NAME: &str = "Mock";

/// Which API an OpenAI-compatible provider speaks. OpenAI Compatible uses
/// the Responses API (`/responses`); the enum leaves room for other API
/// families later.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ProviderApi {
	/// The OpenAI-compatible Responses API. Profiles saved by older versions
	/// as `chat-completions` or `responses` load as this.
	#[default]
	#[serde(
		rename = "openai-compatible",
		alias = "chat-completions",
		alias = "responses"
	)]
	OpenAICompatible,
}

impl ProviderApi {
	/// Every supported API kind, in selector order.
	pub const ALL: &'static [ProviderApi] = &[ProviderApi::OpenAICompatible];

	/// The label shown in the UI.
	pub fn label(self) -> &'static str {
		match self {
			ProviderApi::OpenAICompatible => "OpenAI Compatible",
		}
	}

	/// Stable value used in the selector's item list.
	pub fn key(self) -> &'static str {
		match self {
			ProviderApi::OpenAICompatible => "openai-compatible",
		}
	}

	/// Parses a selector value.
	pub fn from_key(key: &str) -> Option<Self> {
		match key {
			"openai-compatible" => Some(ProviderApi::OpenAICompatible),
			_ => None,
		}
	}
}

/// Preset providers offered in the registration dropdown; selecting one
/// fills its name and base URL. `Custom` leaves both blank to type freely.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ProviderPreset {
	#[serde(rename = "openai")]
	OpenAI,
	#[serde(rename = "opencode")]
	OpenCode,
	#[serde(rename = "opencode-go")]
	OpenCodeGo,
	#[serde(rename = "ollama")]
	Ollama,
	#[serde(rename = "xai")]
	Xai,
	#[serde(rename = "groq")]
	Groq,
	#[serde(rename = "qwen")]
	Qwen,
	#[serde(rename = "openrouter")]
	OpenRouter,
	#[serde(rename = "vercel-ai-gateway")]
	VercelAiGateway,
	#[default]
	#[serde(rename = "custom")]
	Custom,
}

impl ProviderPreset {
	/// Every preset, in selector order.
	pub const ALL: &'static [ProviderPreset] = &[
		ProviderPreset::OpenAI,
		ProviderPreset::OpenCode,
		ProviderPreset::OpenCodeGo,
		ProviderPreset::Ollama,
		ProviderPreset::Xai,
		ProviderPreset::Groq,
		ProviderPreset::Qwen,
		ProviderPreset::OpenRouter,
		ProviderPreset::VercelAiGateway,
		ProviderPreset::Custom,
	];

	/// The label shown in the preset selector.
	pub fn label(self) -> &'static str {
		match self {
			ProviderPreset::OpenAI => "OpenAI",
			ProviderPreset::OpenCode => "OpenCode",
			ProviderPreset::OpenCodeGo => "OpenCode Go",
			ProviderPreset::Ollama => "Ollama",
			ProviderPreset::Xai => "xAI",
			ProviderPreset::Groq => "Groq",
			ProviderPreset::Qwen => "Qwen",
			ProviderPreset::OpenRouter => "OpenRouter",
			ProviderPreset::VercelAiGateway => "Vercel AI Gateway",
			ProviderPreset::Custom => "カスタム",
		}
	}

	/// The default name filled into the form (`Custom`: empty).
	pub fn name(self) -> &'static str {
		match self {
			ProviderPreset::Custom => "",
			_ => self.label(),
		}
	}

	/// The default base URL filled into the form (`Custom`: empty).
	pub fn base_url(self) -> &'static str {
		match self {
			ProviderPreset::OpenAI => "https://api.openai.com/v1",
			ProviderPreset::OpenCode => "http://opencode.ai/inference/openai/v1",
			ProviderPreset::OpenCodeGo => "https://opencode.ai/inference/go/openai/v1",
			ProviderPreset::Ollama => "http://localhost:11434/v1",
			ProviderPreset::Xai => "https://api.x.ai/v1",
			ProviderPreset::Groq => "https://api.groq.com/openai/v1",
			ProviderPreset::Qwen => "https://dashscope-intl.aliyuncs.com/compatible-mode/v1",
			ProviderPreset::OpenRouter => "https://openrouter.ai/api/v1",
			ProviderPreset::VercelAiGateway => "https://ai-gateway.vercel.sh/v1",
			ProviderPreset::Custom => "",
		}
	}

	/// Stable value used in the selector's item list.
	pub fn key(self) -> &'static str {
		match self {
			ProviderPreset::OpenAI => "openai",
			ProviderPreset::OpenCode => "opencode",
			ProviderPreset::OpenCodeGo => "opencode-go",
			ProviderPreset::Ollama => "ollama",
			ProviderPreset::Xai => "xai",
			ProviderPreset::Groq => "groq",
			ProviderPreset::Qwen => "qwen",
			ProviderPreset::OpenRouter => "openrouter",
			ProviderPreset::VercelAiGateway => "vercel-ai-gateway",
			ProviderPreset::Custom => "custom",
		}
	}

	/// Parses a selector value.
	pub fn from_key(key: &str) -> Option<Self> {
		Self::ALL.iter().copied().find(|preset| preset.key() == key)
	}

	/// Whether requests to this provider need the `x-opencode-session`
	/// header (only OpenCode Go does).
	pub fn requires_opencode_session(self) -> bool {
		matches!(self, ProviderPreset::OpenCodeGo)
	}
}

/// One registered provider: a set of name, base URL, token, API kind,
/// preset and model names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderProfile {
	/// The unique display name; also the key the session stores.
	pub name: String,
	/// The base URL an OpenAI-compatible endpoint hangs its API paths on.
	pub base_url: String,
	/// The Bearer token; may be empty for a local endpoint that needs none.
	#[serde(default)]
	pub token: String,
	/// The models the provider offers, in order.
	#[serde(default)]
	pub models: Vec<String>,
	/// Which API the provider speaks; older `providers.json` files without
	/// it default to OpenAI Compatible. Old `chat-completions` / `responses`
	/// values load as the same unified API.
	#[serde(default)]
	pub api: ProviderApi,
	/// The preset this profile was created from; old files default to
	/// Custom. OpenCode Go needs its session header on every request.
	#[serde(default)]
	pub preset: ProviderPreset,
	/// Whether the provider is enabled for selection and requests. Old
	/// `providers.json` files without it load as enabled.
	#[serde(default = "default_enabled")]
	pub enabled: bool,
}

/// Serde default for `ProviderProfile::enabled` (old files have none).
fn default_enabled() -> bool {
	true
}

impl ProviderProfile {
	/// The model to use under this profile: `preferred` when the profile
	/// offers it, else its first model.
	pub fn resolve_model(&self, preferred: &str) -> String {
		if self.models.iter().any(|model| model == preferred) {
			preferred.to_string()
		} else {
			self.models.first().cloned().unwrap_or_default()
		}
	}
}

/// Parses the models field of the registration form: comma or newline
/// separated, trimmed, empty entries dropped, duplicates removed in order.
pub fn parse_models(input: &str) -> Vec<String> {
	let mut models = Vec::new();
	for part in input.split([',', '\n', '\r']) {
		let model = part.trim();
		if !model.is_empty() && !models.iter().any(|existing| existing == model) {
			models.push(model.to_string());
		}
	}
	models
}

/// Validates the registration form into a [`ProviderProfile`].
pub fn profile_from_form(
	name: &str,
	base_url: &str,
	token: &str,
	models: &str,
	api: ProviderApi,
	preset: ProviderPreset,
) -> Result<ProviderProfile, String> {
	let name = name.trim();
	if name.is_empty() {
		return Err("プロバイダ名を入力してください".into());
	}
	if name.eq_ignore_ascii_case(MOCK_NAME) {
		return Err(format!("「{MOCK_NAME}」は組み込みプロバイダの名前です"));
	}
	let base_url = base_url.trim().trim_end_matches('/').to_string();
	if base_url.is_empty() {
		return Err("ベースURLを入力してください".into());
	}
	if !(base_url.starts_with("http://") || base_url.starts_with("https://")) {
		return Err("ベースURLは http:// または https:// で始まる必要があります".into());
	}
	let models = parse_models(models);
	if models.is_empty() {
		return Err("モデル名を1つ以上入力してください".into());
	}
	Ok(ProviderProfile {
		name: name.to_string(),
		base_url,
		token: token.trim().to_string(),
		models,
		api,
		preset,
		enabled: true,
	})
}

/// Inserts `profile`, replacing a profile of the same name (ignoring case).
pub fn upsert(profiles: &mut Vec<ProviderProfile>, profile: ProviderProfile) {
	if let Some(existing) = profiles
		.iter_mut()
		.find(|p| p.name.eq_ignore_ascii_case(&profile.name))
	{
		*existing = profile;
	} else {
		profiles.push(profile);
	}
}

/// Removes the profile named `name` (ignoring case); whether one was removed.
pub fn remove(profiles: &mut Vec<ProviderProfile>, name: &str) -> bool {
	let before = profiles.len();
	profiles.retain(|p| !p.name.eq_ignore_ascii_case(name));
	profiles.len() != before
}

/// The profile seeded from `OPENAI_API_KEY`, `OPENAI_BASE_URL` and
/// `OPENAI_MODEL` when no `providers.json` exists yet; empty without a key.
pub fn seed_from_env() -> Vec<ProviderProfile> {
	let env = |name: &str| {
		std::env::var(name)
			.ok()
			.filter(|value| !value.trim().is_empty())
	};
	let Some(token) = env("OPENAI_API_KEY") else {
		return Vec::new();
	};
	vec![ProviderProfile {
		name: "OpenAI (env)".into(),
		base_url: env("OPENAI_BASE_URL")
			.unwrap_or_else(|| "https://api.openai.com/v1".into())
			.trim_end_matches('/')
			.to_string(),
		token,
		models: vec![env("OPENAI_MODEL").unwrap_or_else(|| "gpt-4o-mini".into())],
		api: ProviderApi::OpenAICompatible,
		preset: ProviderPreset::Custom,
		enabled: true,
	}]
}

/// Builds the stable OpenCode session id for a conversation (the active
/// session id). It is opaque to OpenCode, the same for every request in one
/// conversation and different between conversations.
pub fn opencode_session_id(session: Option<&str>) -> String {
	let session = session.filter(|id| !id.is_empty()).unwrap_or("default");
	let scoped = format!("fhrk-78/harness:{session}");
	let high = fnv1a64(scoped.as_bytes(), 0xcbf29ce484222325);
	let low = fnv1a64(scoped.as_bytes(), 0x9e3779b97f4a7c15);
	format!("ses_{high:016x}{low:016x}")
}

fn fnv1a64(bytes: &[u8], seed: u64) -> u64 {
	let mut hash = seed;
	for &byte in bytes {
		hash ^= u64::from(byte);
		hash = hash.wrapping_mul(0x100000001b3);
	}
	hash
}

/// Extra HTTP headers a provider preset needs on every request.
pub fn preset_headers(preset: ProviderPreset, session: Option<&str>) -> Vec<(String, String)> {
	if preset.requires_opencode_session() {
		vec![(
			OPENCODE_SESSION_HEADER.to_string(),
			opencode_session_id(session),
		)]
	} else {
		Vec::new()
	}
}

/// Extra HTTP headers a registered profile needs on every request
/// (`x-opencode-session` for OpenCode Go).
pub fn request_headers(profile: &ProviderProfile, session: Option<&str>) -> Vec<(String, String)> {
	preset_headers(profile.preset, session)
}

/// The path of the providers file in `data_dir`.
pub fn path(data_dir: &Path) -> PathBuf {
	data_dir.join(FILE_NAME)
}

/// Reads the profiles saved in `data_dir`; empty when there is none or it is
/// unreadable.
pub fn load(data_dir: &Path) -> Vec<ProviderProfile> {
	std::fs::read_to_string(path(data_dir))
		.ok()
		.and_then(|text| serde_json::from_str::<Vec<ProviderProfile>>(&text).ok())
		.unwrap_or_default()
}

/// Writes `profiles` into `data_dir`.
pub fn save(data_dir: &Path, profiles: &[ProviderProfile]) -> Result<(), String> {
	std::fs::create_dir_all(data_dir)
		.map_err(|error| format!("プロバイダ設定のフォルダを作れません: {error}"))?;
	let json = serde_json::to_string_pretty(profiles)
		.map_err(|error| format!("プロバイダ設定を保存できません: {error}"))?;
	std::fs::write(path(data_dir), json)
		.map_err(|error| format!("プロバイダ設定を保存できません: {error}"))
}

#[cfg(test)]
mod tests {
	use super::*;

	fn temp_dir(name: &str) -> PathBuf {
		std::env::temp_dir().join(format!(
			"harness-providers-{name}-{}-{}",
			std::process::id(),
			std::time::SystemTime::now()
				.duration_since(std::time::UNIX_EPOCH)
				.unwrap()
				.as_nanos()
		))
	}

	#[test]
	fn parses_models_from_commas_and_newlines() {
		assert_eq!(
			parse_models(" gpt-4o-mini, gpt-4o ,\ngpt-4o-mini\r\n local-model "),
			vec!["gpt-4o-mini", "gpt-4o", "local-model"]
		);
		assert!(parse_models(" , \n ").is_empty());
	}

	#[test]
	fn validates_the_registration_form() {
		let profile = profile_from_form(
			" Local ",
			" http://localhost:11434/v1/ ",
			" tok ",
			"m1, m2",
			ProviderApi::OpenAICompatible,
			ProviderPreset::Custom,
		)
		.unwrap();
		assert_eq!(profile.name, "Local");
		assert_eq!(profile.base_url, "http://localhost:11434/v1");
		assert_eq!(profile.token, "tok");
		assert_eq!(profile.models, vec!["m1", "m2"]);
		assert_eq!(profile.api, ProviderApi::OpenAICompatible);
		assert_eq!(profile.preset, ProviderPreset::Custom);
		assert!(profile.enabled);

		let preset_profile = profile_from_form(
			"Ollama",
			"http://localhost:11434/v1",
			"",
			"m",
			ProviderApi::OpenAICompatible,
			ProviderPreset::Ollama,
		)
		.unwrap();
		assert_eq!(preset_profile.preset, ProviderPreset::Ollama);

		assert!(
			profile_from_form(
				"",
				"https://x/v1",
				"",
				"m",
				ProviderApi::OpenAICompatible,
				ProviderPreset::Custom,
			)
			.is_err()
		);
		assert!(
			profile_from_form(
				"mock",
				"https://x/v1",
				"",
				"m",
				ProviderApi::OpenAICompatible,
				ProviderPreset::Custom,
			)
			.is_err()
		);
		assert!(
			profile_from_form(
				"A",
				"ftp://x",
				"",
				"m",
				ProviderApi::OpenAICompatible,
				ProviderPreset::Custom,
			)
			.is_err()
		);
		assert!(
			profile_from_form(
				"A",
				"https://x/v1",
				"",
				" , ",
				ProviderApi::OpenAICompatible,
				ProviderPreset::Custom,
			)
			.is_err()
		);
		// An empty token is allowed for local endpoints.
		assert!(
			profile_from_form(
				"Local",
				"http://localhost:1234/v1",
				"",
				"m",
				ProviderApi::OpenAICompatible,
				ProviderPreset::Custom,
			)
			.is_ok()
		);
	}

	#[test]
	fn upserts_by_name_and_removes() {
		let mut profiles = Vec::new();
		let first = profile_from_form(
			"A",
			"https://a/v1",
			"",
			"m1",
			ProviderApi::OpenAICompatible,
			ProviderPreset::Custom,
		)
		.unwrap();
		let second = profile_from_form(
			"B",
			"https://b/v1",
			"",
			"m2",
			ProviderApi::OpenAICompatible,
			ProviderPreset::Custom,
		)
		.unwrap();
		upsert(&mut profiles, first);
		upsert(&mut profiles, second);
		assert_eq!(profiles.len(), 2);
		let updated = profile_from_form(
			"a",
			"https://a2/v1",
			"t",
			"m1, m3",
			ProviderApi::OpenAICompatible,
			ProviderPreset::OpenAI,
		)
		.unwrap();
		upsert(&mut profiles, updated);
		assert_eq!(profiles.len(), 2);
		assert_eq!(profiles[0].base_url, "https://a2/v1");
		assert_eq!(profiles[0].models, vec!["m1", "m3"]);
		assert_eq!(profiles[0].preset, ProviderPreset::OpenAI);
		assert!(remove(&mut profiles, "A"));
		assert_eq!(profiles.len(), 1);
		assert_eq!(profiles[0].name, "B");
		assert!(!remove(&mut profiles, "missing"));
	}

	#[test]
	fn resolves_the_model_to_use() {
		let profile = profile_from_form(
			"A",
			"https://a/v1",
			"",
			"m1, m2",
			ProviderApi::OpenAICompatible,
			ProviderPreset::Custom,
		)
		.unwrap();
		assert_eq!(profile.resolve_model("m2"), "m2");
		assert_eq!(profile.resolve_model("other"), "m1");
		assert_eq!(profile.resolve_model(""), "m1");
	}

	#[test]
	fn exposes_preset_defaults_and_the_unified_api() {
		assert_eq!(ProviderPreset::OpenAI.name(), "OpenAI");
		assert_eq!(ProviderPreset::OpenAI.base_url(), "https://api.openai.com/v1");
		assert_eq!(ProviderPreset::OpenCode.name(), "OpenCode");
		assert_eq!(
			ProviderPreset::OpenCode.base_url(),
			"http://opencode.ai/inference/openai/v1"
		);
		assert_eq!(ProviderPreset::OpenCodeGo.label(), "OpenCode Go");
		assert_eq!(
			ProviderPreset::OpenCodeGo.base_url(),
			"https://opencode.ai/inference/go/openai/v1"
		);
		assert_eq!(ProviderPreset::Ollama.name(), "Ollama");
		assert_eq!(
			ProviderPreset::Ollama.base_url(),
			"http://localhost:11434/v1"
		);
		assert_eq!(ProviderPreset::Xai.label(), "xAI");
		assert_eq!(ProviderPreset::Xai.name(), "xAI");
		assert_eq!(ProviderPreset::Xai.base_url(), "https://api.x.ai/v1");
		assert_eq!(ProviderPreset::Groq.label(), "Groq");
		assert_eq!(
			ProviderPreset::Groq.base_url(),
			"https://api.groq.com/openai/v1"
		);
		assert_eq!(ProviderPreset::Qwen.label(), "Qwen");
		assert_eq!(
			ProviderPreset::Qwen.base_url(),
			"https://dashscope-intl.aliyuncs.com/compatible-mode/v1"
		);
		assert_eq!(ProviderPreset::OpenRouter.label(), "OpenRouter");
		assert_eq!(
			ProviderPreset::OpenRouter.base_url(),
			"https://openrouter.ai/api/v1"
		);
		assert_eq!(
			ProviderPreset::VercelAiGateway.label(),
			"Vercel AI Gateway"
		);
		assert_eq!(
			ProviderPreset::VercelAiGateway.base_url(),
			"https://ai-gateway.vercel.sh/v1"
		);
		assert_eq!(ProviderPreset::Custom.label(), "カスタム");
		assert_eq!(ProviderPreset::Custom.name(), "");
		assert_eq!(ProviderPreset::Custom.base_url(), "");
		assert_eq!(ProviderPreset::ALL.len(), 10);
		for preset in ProviderPreset::ALL {
			assert_eq!(ProviderPreset::from_key(preset.key()), Some(*preset));
		}
		assert_eq!(ProviderPreset::from_key("unknown"), None);
		assert!(ProviderPreset::OpenCodeGo.requires_opencode_session());
		assert!(!ProviderPreset::OpenCode.requires_opencode_session());
		assert!(!ProviderPreset::OpenAI.requires_opencode_session());
		assert!(!ProviderPreset::VercelAiGateway.requires_opencode_session());

		assert_eq!(ProviderApi::OpenAICompatible.label(), "OpenAI Compatible");
		assert_eq!(ProviderApi::ALL, &[ProviderApi::OpenAICompatible]);
		assert_eq!(
			ProviderApi::from_key(ProviderApi::OpenAICompatible.key()),
			Some(ProviderApi::OpenAICompatible)
		);
		assert_eq!(ProviderApi::from_key("responses"), None);
		assert_eq!(
			serde_json::to_string(&ProviderApi::OpenAICompatible).unwrap(),
			"\"openai-compatible\""
		);
		for old in ["\"chat-completions\"", "\"responses\"", "\"openai-compatible\""] {
			assert_eq!(
				serde_json::from_str::<ProviderApi>(old).unwrap(),
				ProviderApi::OpenAICompatible
			);
		}
	}

	#[test]
	fn opencode_session_header_is_stable_per_session() {
		let first = preset_headers(ProviderPreset::OpenCodeGo, Some("s-abc"));
		assert_eq!(first.len(), 1);
		assert_eq!(first[0].0, OPENCODE_SESSION_HEADER);
		assert!(first[0].1.starts_with("ses_"), "{}", first[0].1);
		assert_eq!(first[0].1.len(), 4 + 32);
		assert!(first[0].1[4..].chars().all(|c| c.is_ascii_hexdigit()));
		assert_eq!(first, preset_headers(ProviderPreset::OpenCodeGo, Some("s-abc")));
		let second = preset_headers(ProviderPreset::OpenCodeGo, Some("s-def"));
		assert_ne!(first[0].1, second[0].1);
		assert_eq!(
			preset_headers(ProviderPreset::OpenCodeGo, None),
			preset_headers(ProviderPreset::OpenCodeGo, Some("default"))
		);
		assert!(preset_headers(ProviderPreset::OpenAI, Some("s-abc")).is_empty());
		assert!(preset_headers(ProviderPreset::OpenCode, Some("s-abc")).is_empty());
		assert!(preset_headers(ProviderPreset::Ollama, Some("s-abc")).is_empty());

		let profile = profile_from_form(
			"Go",
			"https://opencode.ai/inference/go/openai/v1",
			"tok",
			"m",
			ProviderApi::OpenAICompatible,
			ProviderPreset::OpenCodeGo,
		)
		.unwrap();
		assert_eq!(request_headers(&profile, Some("s-abc")), first);
	}

	#[test]
	fn round_trips_profiles() {
		let dir = temp_dir("roundtrip");
		assert!(load(&dir).is_empty());
		let mut profiles = vec![
			profile_from_form(
				"OpenAI",
				"https://api.openai.com/v1",
				"tok",
				"m1, m2",
				ProviderApi::OpenAICompatible,
				ProviderPreset::OpenAI,
			)
			.unwrap(),
			profile_from_form(
				"OpenCode Go",
				"https://opencode.ai/inference/go/openai/v1",
				"",
				"m1",
				ProviderApi::OpenAICompatible,
				ProviderPreset::OpenCodeGo,
			)
			.unwrap(),
		];
		profiles[1].enabled = false;
		save(&dir, &profiles).unwrap();
		let loaded = load(&dir);
		assert_eq!(loaded, profiles);
		assert!(loaded[0].enabled);
		assert!(!loaded[1].enabled);
		// Old files without `api`/`preset`/`enabled`, and old API flavor
		// values, load as OpenAI Compatible + Custom + enabled.
		std::fs::write(
			path(&dir),
			r#"[
				{"name":"Old","base_url":"https://o/v1","token":"","models":["m"]},
				{"name":"OldResponses","base_url":"https://r/v1","token":"","models":["m"],"api":"responses"},
				{"name":"OldChat","base_url":"https://c/v1","token":"","models":["m"],"api":"chat-completions"}
			]"#,
		)
		.unwrap();
		let old = load(&dir);
		assert_eq!(old.len(), 3);
		for profile in &old {
			assert_eq!(profile.api, ProviderApi::OpenAICompatible);
			assert_eq!(profile.preset, ProviderPreset::Custom);
			assert!(profile.enabled);
		}
		std::fs::write(path(&dir), "not json").unwrap();
		assert!(load(&dir).is_empty());
		let _ = std::fs::remove_dir_all(&dir);
	}
}
