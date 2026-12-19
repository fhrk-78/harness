//! App-wide settings saved in `data_dir/settings.json`. Nothing here
//! depends on NSH.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

const FILE_NAME: &str = "settings.json";

/// The provider/model pair for a configured helper model (title generation
/// or approval risk judgement).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelChoice {
	pub provider: String,
	pub model: String,
}

/// Settings editable in the settings dialog.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
	/// `None`: titles are derived from the first user message (no model).
	pub title_model: Option<ModelChoice>,
	/// `None`: the Auto approval policy falls back to manual approval.
	pub judge_model: Option<ModelChoice>,
	/// Automatically summarize older conversation messages when estimated
	/// context usage reaches [`crate::context::AUTO_COMPACT_PERCENT`].
	pub auto_compact: bool,
}

impl Default for AppSettings {
	fn default() -> Self {
		Self {
			title_model: None,
			judge_model: None,
			auto_compact: true,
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

/// The settings file under `data_dir`.
pub fn path(data_dir: &Path) -> PathBuf {
	data_dir.join(FILE_NAME)
}

/// Loads the settings saved in `data_dir`; defaults when there is none or
/// the file is unreadable/invalid.
pub fn load(data_dir: &Path) -> AppSettings {
	let mut settings = std::fs::read_to_string(path(data_dir))
		.ok()
		.and_then(|text| serde_json::from_str::<AppSettings>(&text).ok())
		.unwrap_or_default();
	settings.title_model = normalize(settings.title_model);
	settings.judge_model = normalize(settings.judge_model);
	settings
}

/// Writes the settings into `data_dir`.
pub fn save(data_dir: &Path, settings: &AppSettings) -> Result<(), String> {
	std::fs::create_dir_all(data_dir)
		.map_err(|error| format!("設定のフォルダを作れません: {error}"))?;
	let settings = AppSettings {
		title_model: normalize(settings.title_model.clone()),
		judge_model: normalize(settings.judge_model.clone()),
		auto_compact: settings.auto_compact,
	};
	let json = serde_json::to_string_pretty(&settings)
		.map_err(|error| format!("設定を保存できません: {error}"))?;
	std::fs::write(path(data_dir), json).map_err(|error| format!("設定を保存できません: {error}"))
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

		let settings = AppSettings {
			title_model: Some(ModelChoice {
				provider: " Local ".into(),
				model: " mini-title ".into(),
			}),
			judge_model: Some(ModelChoice {
				provider: " Judge ".into(),
				model: " mini-judge ".into(),
			}),
			auto_compact: false,
		};
		save(&dir, &settings).unwrap();
		assert!(path(&dir).ends_with("settings.json"));
		assert_eq!(
			load(&dir),
			AppSettings {
				title_model: Some(ModelChoice {
					provider: "Local".into(),
					model: "mini-title".into(),
				}),
				judge_model: Some(ModelChoice {
					provider: "Judge".into(),
					model: "mini-judge".into(),
				}),
				auto_compact: false,
			}
		);

		// Older files without `auto_compact` default it to on.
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

		std::fs::write(path(&dir), "not json").unwrap();
		assert_eq!(load(&dir), AppSettings::default());
		std::fs::write(
			path(&dir),
			r#"{"title_model":{"provider":" ","model":"m"},"judge_model":{"provider":"p","model":""}}"#,
		)
		.unwrap();
		assert_eq!(load(&dir), AppSettings::default());
		let _ = std::fs::remove_dir_all(&dir);
	}
}
