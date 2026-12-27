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

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// The directory name under the user's home used for `nsh.json` `"dataDir"`.
pub const DATA_DIR_NAME: &str = ".fhrk78-harness";

/// The folder under the data directory used as the default workspace when
/// the workspace path is empty or no session exists yet.
pub const DEFAULT_WORKSPACE_NAME: &str = "defaultworkspace";

/// Upper bound for text files read into memory by tools and mentions.
pub(crate) const MAX_READ_BYTES: u64 = 1_048_576;

/// Writes `content` to a temporary file in the same directory and renames it
/// over `path`, so a crash or full disk cannot leave a half-written JSON file
/// in place. Parent folders are created as needed.
pub(crate) fn write_atomic(path: &Path, content: &str) -> Result<(), String> {
	static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);
	let parent = path
		.parent()
		.ok_or_else(|| "保存先のフォルダを特定できません".to_string())?;
	std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
	let file_name = path
		.file_name()
		.and_then(|name| name.to_str())
		.unwrap_or("file");
	let sequence = NEXT_TEMP.fetch_add(1, Ordering::Relaxed);
	let temp = parent.join(format!(
		".{file_name}.{}.{}.tmp",
		std::process::id(),
		sequence
	));
	let result = (|| -> std::io::Result<()> {
		let mut file = std::fs::File::create(&temp)?;
		file.write_all(content.as_bytes())?;
		file.sync_all()?;
		std::fs::rename(&temp, path)
	})();
	if result.is_err() {
		let _ = std::fs::remove_file(&temp);
	}
	result.map_err(|error| error.to_string())
}

/// Preserves a corrupt JSON file next to the original (`<name>.corrupt`) so
/// the user can recover it instead of silently overwriting it with defaults.
pub(crate) fn backup_corrupt(path: &Path) {
	let Some(file_name) = path.file_name().and_then(|name| name.to_str()) else {
		return;
	};
	let backup = path.with_file_name(format!("{file_name}.corrupt"));
	let _ = std::fs::copy(path, backup);
}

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

/// The default workspace folder under `data_dir`
/// (`<data_dir>/defaultworkspace`). The caller creates it when missing.
pub fn default_workspace_dir(data_dir: &Path) -> PathBuf {
	data_dir.join(DEFAULT_WORKSPACE_NAME)
}

/// Creates the default workspace folder under `data_dir` when missing and
/// returns its canonical path.
pub fn ensure_default_workspace(data_dir: &Path) -> Result<PathBuf, String> {
	let dir = default_workspace_dir(data_dir);
	std::fs::create_dir_all(&dir).map_err(|error| {
		format!(
			"デフォルトワークスペースを作れません ({}): {error}",
			dir.display()
		)
	})?;
	std::fs::canonicalize(&dir).map_err(|error| {
		format!(
			"デフォルトワークスペースを開けません ({}): {error}",
			dir.display()
		)
	})
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn write_atomic_replaces_files_and_backs_up_corrupt_ones() {
		let dir = std::env::temp_dir().join(format!(
			"harness-storage-atomic-{}-{}",
			std::process::id(),
			std::time::SystemTime::now()
				.duration_since(std::time::UNIX_EPOCH)
				.unwrap()
				.as_nanos()
		));
		let path = dir.join("settings.json");
		write_atomic(&path, "first").unwrap();
		write_atomic(&path, "second").unwrap();
		assert_eq!(std::fs::read_to_string(&path).unwrap(), "second");
		backup_corrupt(&path);
		assert_eq!(
			std::fs::read_to_string(dir.join("settings.json.corrupt")).unwrap(),
			"second"
		);
		let leftovers: Vec<_> = std::fs::read_dir(&dir)
			.unwrap()
			.filter_map(|entry| entry.ok().map(|entry| entry.file_name()))
			.filter(|name| name.to_string_lossy().ends_with(".tmp"))
			.collect();
		assert!(leftovers.is_empty(), "{leftovers:?}");
		let _ = std::fs::remove_dir_all(&dir);
	}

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

	#[test]
	fn resolves_and_creates_the_default_workspace_under_the_data_dir() {
		let dir = std::env::temp_dir().join(format!(
			"harness-storage-default-ws-{}-{}",
			std::process::id(),
			std::time::SystemTime::now()
				.duration_since(std::time::UNIX_EPOCH)
				.unwrap()
				.as_nanos()
		));
		let expected = dir.join(DEFAULT_WORKSPACE_NAME);
		assert_eq!(default_workspace_dir(&dir), expected);
		assert!(expected.ends_with("defaultworkspace"));
		// The folder is created on demand and returned canonicalized.
		let created = ensure_default_workspace(&dir).unwrap();
		assert!(created.is_dir());
		assert_eq!(created, std::fs::canonicalize(&expected).unwrap());
		assert_eq!(ensure_default_workspace(&dir).unwrap(), created);
		let _ = std::fs::remove_dir_all(&dir);
	}
}
