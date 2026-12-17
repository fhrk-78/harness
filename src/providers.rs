//! Provider profiles: each a named OpenAI-compatible endpoint with its token
//! and the models it offers, kept in `data_dir()/providers.json`.
//!
//! Nothing here depends on NSH: the UI and the agent layer share these types.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

const FILE_NAME: &str = "providers.json";

/// The name the built-in, key-less Mock provider uses in the UI.
pub const MOCK_NAME: &str = "Mock";

/// Which OpenAI API a provider speaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ApiFlavor {
	/// The Chat Completions API (`/chat/completions`).
	#[default]
	ChatCompletions,
	/// The Responses API (`/responses`).
	Responses,
}

impl ApiFlavor {
	/// The label shown in the UI.
	pub fn label(self) -> &'static str {
		match self {
			ApiFlavor::ChatCompletions => "Chat Completions",
			ApiFlavor::Responses => "Responses API",
		}
	}
}

/// One registered provider: a set of name, base URL, token, API flavor and
/// model names.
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
	/// it default to Chat Completions.
	#[serde(default)]
	pub api: ApiFlavor,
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
	api: ApiFlavor,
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
		api: ApiFlavor::ChatCompletions,
	}]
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
			ApiFlavor::ChatCompletions,
		)
		.unwrap();
		assert_eq!(profile.name, "Local");
		assert_eq!(profile.base_url, "http://localhost:11434/v1");
		assert_eq!(profile.token, "tok");
		assert_eq!(profile.models, vec!["m1", "m2"]);

		assert!(
			profile_from_form("", "https://x/v1", "", "m", ApiFlavor::ChatCompletions).is_err()
		);
		assert!(
			profile_from_form("mock", "https://x/v1", "", "m", ApiFlavor::ChatCompletions).is_err()
		);
		assert!(profile_from_form("A", "ftp://x", "", "m", ApiFlavor::ChatCompletions).is_err());
		assert!(
			profile_from_form("A", "https://x/v1", "", " , ", ApiFlavor::ChatCompletions).is_err()
		);
		// An empty token is allowed for local endpoints.
		assert!(
			profile_from_form(
				"Local",
				"http://localhost:1234/v1",
				"",
				"m",
				ApiFlavor::ChatCompletions
			)
			.is_ok()
		);
	}

	#[test]
	fn upserts_by_name_and_removes() {
		let mut profiles = Vec::new();
		let first =
			profile_from_form("A", "https://a/v1", "", "m1", ApiFlavor::ChatCompletions).unwrap();
		let second =
			profile_from_form("B", "https://b/v1", "", "m2", ApiFlavor::ChatCompletions).unwrap();
		upsert(&mut profiles, first);
		upsert(&mut profiles, second);
		assert_eq!(profiles.len(), 2);
		let updated = profile_from_form(
			"a",
			"https://a2/v1",
			"t",
			"m1, m3",
			ApiFlavor::ChatCompletions,
		)
		.unwrap();
		upsert(&mut profiles, updated);
		assert_eq!(profiles.len(), 2);
		assert_eq!(profiles[0].base_url, "https://a2/v1");
		assert_eq!(profiles[0].models, vec!["m1", "m3"]);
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
			ApiFlavor::ChatCompletions,
		)
		.unwrap();
		assert_eq!(profile.resolve_model("m2"), "m2");
		assert_eq!(profile.resolve_model("other"), "m1");
		assert_eq!(profile.resolve_model(""), "m1");
	}

	#[test]
	fn round_trips_profiles() {
		let dir = temp_dir("roundtrip");
		assert!(load(&dir).is_empty());
		let profiles = vec![
			profile_from_form(
				"A",
				"https://a/v1",
				"tok",
				"m1, m2",
				ApiFlavor::ChatCompletions,
			)
			.unwrap(),
			profile_from_form("R", "https://r/v1", "", "m1", ApiFlavor::Responses).unwrap(),
		];
		save(&dir, &profiles).unwrap();
		assert_eq!(load(&dir), profiles);
		// Old files without `api` default to Chat Completions.
		std::fs::write(
			path(&dir),
			r#"[{"name":"Old","base_url":"https://o/v1","token":"","models":["m"]}]"#,
		)
		.unwrap();
		let old = load(&dir);
		assert_eq!(old.len(), 1);
		assert_eq!(old[0].api, ApiFlavor::ChatCompletions);
		std::fs::write(path(&dir), "not json").unwrap();
		assert!(load(&dir).is_empty());
		let _ = std::fs::remove_dir_all(&dir);
	}
}
