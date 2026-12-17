//! The app's semi-persistent storage directory.
//!
//! The data directory is decided as `~/.fhrk78-harness` (on Windows
//! `%USERPROFILE%\.fhrk78-harness`, matching `nsh.json` `"dataDir":
//! "${homeDir}/.fhrk78-harness"`). It holds:
//! - `providers.json`: registered provider profiles
//! - `settings.json`: app settings (helper models for session titles and approval risk judgement)
//! - `system_prompt.json`: system prompt segments (titles/content/default toggles)
//! - `sessions/index.json`: sessions and their workspace folder mapping
//! - `sessions/<id>.json`: each session's conversation and proposals

use std::path::PathBuf;

/// The directory name under the user's home used for `nsh.json` `"dataDir"`.
pub const DATA_DIR_NAME: &str = ".fhrk78-harness";

/// The user's home directory (`USERPROFILE` on Windows, else `HOME`).
pub fn home_dir() -> Option<PathBuf> {
	std::env::var_os("USERPROFILE")
		.filter(|value| !value.is_empty())
		.or_else(|| std::env::var_os("HOME").filter(|value| !value.is_empty()))
		.map(PathBuf::from)
}

/// Resolves `~/.fhrk78-harness` for the native runner (`cargo run`), so it
/// uses the same data directory as `nsh run` (which reads `nsh.json`).
/// Headless tests keep `data_dir()` as `None` and do not touch this path.
pub fn default_data_dir() -> Option<PathBuf> {
	Some(home_dir()?.join(DATA_DIR_NAME))
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn default_data_dir_is_under_the_home_directory() {
		let dir = default_data_dir().expect("USERPROFILE or HOME is set");
		assert!(dir.is_absolute());
		assert!(dir.ends_with(DATA_DIR_NAME));
	}
}
