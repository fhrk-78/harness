//! The app's semi-persistent storage directory.
//!
//! The data directory is decided as `~/.fhrk78-harness` (on Windows
//! `%USERPROFILE%\.fhrk78-harness`, matching `nsh.json` `"dataDir":
//! "${homeDir}/.fhrk78-harness"`). It holds:
//! - `settings.json`: app settings (helper models, theme, provider on/off
//!   and API-key overrides)
//! - `system_prompt.json`: system prompt segments (titles/content/default toggles)
//! - `sessions/index.json`: sessions and their workspace folder mapping
//! - `sessions/<id>.json`: each session's conversation and proposals

use std::io::Read;
use std::path::{Path, PathBuf};

/// The directory name under the user's home used for `nsh.json` `"dataDir"`.
pub const DATA_DIR_NAME: &str = ".fhrk78-harness";

/// Upper bound for text files read into memory by tools and mentions.
pub(crate) const MAX_READ_BYTES: u64 = 1_048_576;

/// Reads at most `max_bytes` from `path`; larger files are refused instead of
/// being loaded into memory. Used by workspace/skill reads so a huge file
/// cannot freeze or exhaust the app.
pub(crate) fn read_bytes_limited(path: &Path, max_bytes: u64) -> Result<Vec<u8>, String> {
	let file = std::fs::File::open(path).map_err(|error| error.to_string())?;
	let mut bytes = Vec::new();
	file.take(max_bytes.saturating_add(1))
		.read_to_end(&mut bytes)
		.map_err(|error| error.to_string())?;
	if bytes.len() as u64 > max_bytes {
		return Err(format!(
			"ファイルが大きすぎます ({} KiB 上限)",
			max_bytes.div_ceil(1024)
		));
	}
	Ok(bytes)
}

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
	fn read_bytes_limited_refuses_files_over_the_limit() {
		let dir = std::env::temp_dir().join(format!(
			"harness-storage-limit-{}-{}",
			std::process::id(),
			std::time::SystemTime::now()
				.duration_since(std::time::UNIX_EPOCH)
				.unwrap()
				.as_nanos()
		));
		std::fs::create_dir_all(&dir).unwrap();
		let file = dir.join("data.txt");
		std::fs::write(&file, b"0123456789").unwrap();
		assert_eq!(read_bytes_limited(&file, 10).unwrap(), b"0123456789");
		let error = read_bytes_limited(&file, 9).unwrap_err();
		assert!(error.contains("大きすぎます"), "{error}");
		let _ = std::fs::remove_dir_all(&dir);
	}

	#[test]
	fn default_data_dir_is_under_the_home_directory() {
		let dir = default_data_dir().expect("USERPROFILE or HOME is set");
		assert!(dir.is_absolute());
		assert!(dir.ends_with(DATA_DIR_NAME));
	}
}
