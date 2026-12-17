//! Saving and restoring the one running session: the open workspace, the
//! selected provider and model, the conversation and the proposals with
//! their decisions.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::agent::ProviderMessage;
use crate::workspace::ChangeProposal;

const FILE_NAME: &str = "session.json";

/// The state kept between runs.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SessionData {
	/// The canonical root of the open workspace.
	pub workspace: Option<String>,
	/// The selected provider profile's name (`None`: the built-in Mock).
	pub selected_provider: Option<String>,
	/// The selected model of that profile.
	pub selected_model: String,
	/// The conversation so far.
	pub conversation: Vec<ProviderMessage>,
	/// The proposals the agent made and how they were decided.
	pub proposals: Vec<ChangeProposal>,
}

/// The path of the session file in `data_dir`.
pub fn path(data_dir: &Path) -> PathBuf {
	data_dir.join(FILE_NAME)
}

/// Reads the session saved in `data_dir`; `None` when there is none or it is
/// unreadable.
pub fn load(data_dir: &Path) -> Option<SessionData> {
	let text = std::fs::read_to_string(path(data_dir)).ok()?;
	serde_json::from_str(&text).ok()
}

/// Writes `session` into `data_dir`.
pub fn save(data_dir: &Path, session: &SessionData) -> Result<(), String> {
	std::fs::create_dir_all(data_dir)
		.map_err(|error| format!("セッションのフォルダを作れません: {error}"))?;
	let json = serde_json::to_string_pretty(session)
		.map_err(|error| format!("セッションを保存できません: {error}"))?;
	std::fs::write(path(data_dir), json)
		.map_err(|error| format!("セッションを保存できません: {error}"))
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn round_trips_a_session() {
		let dir = std::env::temp_dir().join(format!(
			"harness-session-test-{}-{}",
			std::process::id(),
			std::time::SystemTime::now()
				.duration_since(std::time::UNIX_EPOCH)
				.unwrap()
				.as_nanos()
		));
		assert_eq!(load(&dir), None);
		let session = SessionData {
			workspace: Some("C:\\work\\demo".into()),
			selected_provider: Some("Local".into()),
			selected_model: "model-b".into(),
			conversation: vec![
				ProviderMessage::User {
					content: "hello".into(),
				},
				ProviderMessage::Assistant {
					content: "hi".into(),
					tool_calls: Vec::new(),
				},
			],
			proposals: Vec::new(),
		};
		save(&dir, &session).unwrap();
		assert_eq!(load(&dir), Some(session));
		// A corrupt file reads as no session rather than failing.
		std::fs::write(path(&dir), "{ not json").unwrap();
		assert_eq!(load(&dir), None);
		// An old session file without the provider fields still parses.
		std::fs::write(path(&dir), r#"{"provider":"Mock"}"#).unwrap();
		assert_eq!(load(&dir).unwrap().selected_provider, None);
		let _ = std::fs::remove_dir_all(&dir);
	}
}
