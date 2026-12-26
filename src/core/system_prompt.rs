//! The system prompt assembled from segments: the built-in core segments
//! (which can be toggled off), user-added segments with a title and content
//! (saved in `system_prompt.json`), the workspace's `AGENTS.md` and the skill
//! catalog. Nothing here depends on NSH.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::agent::AgentMode;

const FILE_NAME: &str = "system_prompt.json";
/// Version of the system prompt settings file schema written by this build.
const SCHEMA_VERSION: u32 = 1;

/// The system prompt segment used instead of the built-in tool segments in
/// Chat mode.
pub const CHAT_MODE_SEGMENT: &str = "You are a helpful assistant in a text-only chat. Tools are not available in this mode; answer directly in text without calling tools.";

/// One built-in system prompt segment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DefaultSegment {
	/// Stable id used to save its on/off state.
	pub id: &'static str,
	/// Display title in the settings tab.
	pub title: &'static str,
	/// Text sent to the model when enabled.
	pub content: &'static str,
	/// Whether this segment is enabled before the user toggles it.
	pub default_state: bool,
}

/// Built-in system prompt segments, sent to the model first when enabled.
pub const DEFAULT_SEGMENTS: &[DefaultSegment] = &[
	DefaultSegment {
		id: "role",
		title: "基本の役割",
		content: "You are a coding agent working in the user's open workspace. Use the tools to inspect and change files; every path is relative to the workspace root.",
		default_state: true,
	},
	DefaultSegment {
		id: "edit-approval",
		title: "ファイル変更の承認",
		content: "Changes made with write_file or replace_in_file are only proposals: the user must approve them before they are written, and you receive the result as the tool output.",
		default_state: true,
	},
	DefaultSegment {
		id: "read-before-edit",
		title: "編集前の確認",
		content: "Read a file before changing it. Prefer replace_in_file for small edits and write_file for new files.",
		default_state: true,
	},
	DefaultSegment {
		id: "command-approval",
		title: "コマンド実行の承認",
		content: "run_command also requires the user's approval before it runs; use it to build, test or inspect the project.",
		default_state: true,
	},
	DefaultSegment {
		id: "use-onelinear",
		title: "ワンライナー推奨",
		content: "Keep changes to the workspace to an absolute minimum. You are expected to avoid creating temporary files and make an effort to use oneliners whenever possible.",
		default_state: true,
	},
	DefaultSegment {
		id: "nyan",
		title: "ご主人様にゃん",
		content: "Call the user \"ご主人様\" and put \"にゃん♡\" to all sentence endings. It applied for only chat.",
		default_state: false,
	},
];

fn default_enabled() -> bool {
	true
}

/// One user-added system prompt segment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PromptSegment {
	pub title: String,
	pub content: String,
	#[serde(default = "default_enabled")]
	pub enabled: bool,
}

/// User system prompt settings: added segments and toggled built-in ids.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PromptSettings {
	pub segments: Vec<PromptSegment>,
	/// Built-in segment ids whose state is flipped from `default_state`.
	pub toggled_defaults: Vec<String>,
}

impl PromptSettings {
	/// Whether `segment` is enabled, honoring `default_state` and a user toggle.
	fn segment_enabled(&self, segment: &DefaultSegment) -> bool {
		let toggled = self.toggled_defaults.iter().any(|item| item == segment.id);
		segment.default_state != toggled
	}

	/// Whether the built-in segment with `id` is enabled.
	pub fn default_enabled(&self, id: &str) -> bool {
		DEFAULT_SEGMENTS
			.iter()
			.find(|segment| segment.id == id)
			.is_some_and(|segment| self.segment_enabled(segment))
	}

	fn toggle_segment(&mut self, segment: &DefaultSegment) {
		if let Some(index) = self
			.toggled_defaults
			.iter()
			.position(|item| item == segment.id)
		{
			self.toggled_defaults.remove(index);
		} else {
			self.toggled_defaults.push(segment.id.to_string());
		}
	}

	/// Toggles the built-in segment with `id`; unknown ids are ignored.
	pub fn toggle_default(&mut self, id: &str) {
		if let Some(segment) = DEFAULT_SEGMENTS.iter().find(|segment| segment.id == id) {
			self.toggle_segment(segment);
		}
	}
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct PromptFile {
	#[serde(default)]
	schema_version: u32,
	#[serde(default)]
	segments: Vec<StoredSegment>,
	#[serde(default, alias = "disabled_defaults")]
	toggled_defaults: Vec<String>,
}

/// Accepts both the current `{ title, content, enabled }` objects and the
/// legacy string-only entries written before titles were supported.
#[derive(Debug, Serialize, Deserialize)]
#[serde(untagged)]
enum StoredSegment {
	Segment(PromptSegment),
	Legacy(String),
}

/// Trims one segment title; `None` when it is only whitespace.
pub fn normalize_title(input: &str) -> Option<String> {
	let title = input.trim();
	if title.is_empty() {
		None
	} else {
		Some(title.to_string())
	}
}

/// Trims one segment content (keeping its inner line breaks); `None` when it
/// is only whitespace.
pub fn normalize_content(input: &str) -> Option<String> {
	let content = input.trim();
	if content.is_empty() {
		None
	} else {
		Some(content.to_string())
	}
}

/// Builds a new enabled user segment; both title and content are required.
pub fn new_segment(title: &str, content: &str) -> Option<PromptSegment> {
	Some(PromptSegment {
		title: normalize_title(title)?,
		content: normalize_content(content)?,
		enabled: true,
	})
}

fn normalize_segment(segment: PromptSegment) -> Option<PromptSegment> {
	Some(PromptSegment {
		title: normalize_title(&segment.title)?,
		content: normalize_content(&segment.content)?,
		enabled: segment.enabled,
	})
}

fn legacy_title(content: &str) -> String {
	let line = content.split_whitespace().collect::<Vec<_>>().join(" ");
	let mut title: String = line.chars().take(32).collect();
	if line.chars().count() > 32 {
		title.push('…');
	}
	title
}

fn sanitize_toggled(ids: Vec<String>) -> Vec<String> {
	let mut toggled = Vec::new();
	for id in ids {
		if DEFAULT_SEGMENTS.iter().any(|segment| segment.id == id) && !toggled.contains(&id) {
			toggled.push(id);
		}
	}
	toggled
}

/// The agent-maintained state shown to the model: the goal (`set_goal`) and
/// the todo list (`set_todo`). Both sections are omitted when empty and are
/// only sent in Action mode (tools are off in Chat mode).
#[derive(Debug, Clone, Copy, Default)]
pub struct PromptState<'a> {
	pub goal: Option<&'a str>,
	pub todos: &'a [crate::core::todo::TodoItem],
}

/// Composes the system prompt: in Action mode the enabled built-in segments
/// and the skill catalog, in Chat mode a plain-chat segment without tools;
/// both include enabled user segments and the workspace's `AGENTS.md`.
/// Segments are separated by blank lines.
#[cfg(test)]
pub fn compose(
	agents_md: Option<&str>,
	skills_catalog: Option<&str>,
	settings: &PromptSettings,
	mode: AgentMode,
) -> String {
	compose_with_state(
		agents_md,
		skills_catalog,
		settings,
		mode,
		PromptState::default(),
	)
}

/// Like [`compose`], also appending the agent's goal and todo list sections
/// (Action mode only) when they are set.
pub fn compose_with_state(
	agents_md: Option<&str>,
	skills_catalog: Option<&str>,
	settings: &PromptSettings,
	mode: AgentMode,
	state: PromptState<'_>,
) -> String {
	let mut parts: Vec<String> = Vec::new();
	match mode {
		AgentMode::Action => {
			for segment in DEFAULT_SEGMENTS {
				if settings.default_enabled(segment.id) {
					parts.push(segment.content.to_string());
				}
			}
		}
		AgentMode::Chat => {
			parts.push(CHAT_MODE_SEGMENT.to_string());
		}
	}
	for segment in &settings.segments {
		if !segment.enabled {
			continue;
		}
		if let Some(content) = normalize_content(&segment.content) {
			parts.push(content);
		}
	}
	if mode.tools_enabled() {
		if let Some(goal) = crate::core::todo::goal_section(state.goal) {
			parts.push(goal);
		}
		if let Some(todos) = crate::core::todo::todo_section(state.todos) {
			parts.push(todos);
		}
	}
	let mut prompt = parts.join("\n\n");
	if let Some(agents) = agents_md.map(str::trim).filter(|text| !text.is_empty()) {
		if !prompt.is_empty() {
			prompt.push_str("\n\n");
		}
		prompt.push_str(
			"# AGENTS.md\n\nThe workspace's AGENTS.md follows. Follow its instructions unless they conflict with the instructions above.\n\n",
		);
		prompt.push_str(agents);
	}
	if mode.tools_enabled()
		&& let Some(skills) = skills_catalog
			.map(str::trim)
			.filter(|text| !text.is_empty())
	{
		if !prompt.is_empty() {
			prompt.push_str("\n\n");
		}
		prompt.push_str(skills);
	}
	prompt
}

/// The user system prompt settings file under `data_dir`.
pub fn path(data_dir: &Path) -> PathBuf {
	data_dir.join(FILE_NAME)
}

/// Loads the settings saved in `data_dir`; default settings when there is
/// none or the file is unreadable/invalid. A corrupt file is preserved as
/// `system_prompt.json.corrupt` before falling back.
pub fn load(data_dir: &Path) -> PromptSettings {
	let file_path = path(data_dir);
	let file = match std::fs::read_to_string(&file_path) {
		Ok(text) => match serde_json::from_str::<PromptFile>(&text) {
			Ok(file) => file,
			Err(_) => {
				crate::core::storage::backup_corrupt(&file_path);
				return PromptSettings::default();
			}
		},
		Err(_) => return PromptSettings::default(),
	};
	let segments = file
		.segments
		.into_iter()
		.filter_map(|stored| match stored {
			StoredSegment::Segment(segment) => normalize_segment(segment),
			StoredSegment::Legacy(text) => normalize_content(&text).map(|content| PromptSegment {
				title: legacy_title(&content),
				content,
				enabled: true,
			}),
		})
		.collect();
	PromptSettings {
		segments,
		toggled_defaults: sanitize_toggled(file.toggled_defaults),
	}
}

/// Writes the settings into `data_dir`.
pub fn save(data_dir: &Path, settings: &PromptSettings) -> Result<(), String> {
	std::fs::create_dir_all(data_dir)
		.map_err(|error| format!("システムプロンプト設定のフォルダを作れません: {error}"))?;
	let file = PromptFile {
		schema_version: SCHEMA_VERSION,
		segments: settings
			.segments
			.iter()
			.cloned()
			.filter_map(normalize_segment)
			.map(StoredSegment::Segment)
			.collect(),
		toggled_defaults: sanitize_toggled(settings.toggled_defaults.clone()),
	};
	let json = serde_json::to_string_pretty(&file)
		.map_err(|error| format!("システムプロンプト設定を保存できません: {error}"))?;
	crate::core::storage::write_atomic(&path(data_dir), &json)
		.map_err(|error| format!("システムプロンプト設定を保存できません: {error}"))
}

#[cfg(test)]
mod tests {
	use super::*;

	fn temp_dir(name: &str) -> PathBuf {
		std::env::temp_dir().join(format!(
			"harness-system-prompt-{name}-{}-{}",
			std::process::id(),
			std::time::SystemTime::now()
				.duration_since(std::time::UNIX_EPOCH)
				.unwrap()
				.as_nanos()
		))
	}

	fn default_contents() -> Vec<String> {
		DEFAULT_SEGMENTS
			.iter()
			.filter(|segment| segment.default_state)
			.map(|segment| segment.content.to_string())
			.collect()
	}

	#[test]
	fn composes_enabled_default_and_custom_segments_in_order() {
		let mut settings = PromptSettings::default();
		settings.toggle_default("read-before-edit");
		settings.segments = vec![
			new_segment("応答言語", "Reply in the user's language").unwrap(),
			PromptSegment {
				title: "無効".into(),
				content: "This disabled segment is skipped.".into(),
				enabled: false,
			},
			new_segment("質問控えめ", "Don't ask too much").unwrap(),
		];
		let prompt = compose(
			Some("Follow the workspace rules."),
			None,
			&settings,
			AgentMode::Action,
		);
		assert!(!prompt.contains(DEFAULT_SEGMENTS[2].content), "{prompt}");
		assert!(prompt.contains(DEFAULT_SEGMENTS[0].content), "{prompt}");
		assert!(prompt.contains(DEFAULT_SEGMENTS[1].content), "{prompt}");
		assert!(prompt.contains(DEFAULT_SEGMENTS[3].content), "{prompt}");
		assert!(
			!prompt.contains("This disabled segment is skipped."),
			"{prompt}"
		);
		let role_at = prompt.find(DEFAULT_SEGMENTS[0].content).unwrap();
		let reply_at = prompt.find("Reply in the user's language").unwrap();
		let dont_at = prompt.find("Don't ask too much").unwrap();
		let agents_at = prompt.find("# AGENTS.md").unwrap();
		assert!(
			role_at < reply_at && reply_at < dont_at && dont_at < agents_at,
			"{prompt}"
		);
		assert!(prompt.contains("Follow the workspace rules."), "{prompt}");
	}

	#[test]
	fn composes_skills_after_agents_md() {
		let settings = PromptSettings::default();
		let prompt = compose(
			Some("Follow the workspace rules."),
			Some("# Skills\n\n<available_skills></available_skills>"),
			&settings,
			AgentMode::Action,
		);
		let agents_at = prompt.find("# AGENTS.md").unwrap();
		let skills_at = prompt.find("# Skills").unwrap();
		assert!(agents_at < skills_at, "{prompt}");
	}

	#[test]
	fn all_default_segments_can_be_disabled() {
		let mut settings = PromptSettings::default();
		for segment in DEFAULT_SEGMENTS
			.iter()
			.filter(|segment| segment.default_state)
		{
			settings.toggle_default(segment.id);
		}
		assert_eq!(compose(None, None, &settings, AgentMode::Action), "");
		assert_eq!(
			compose(None, None, &PromptSettings::default(), AgentMode::Action),
			default_contents().join("\n\n")
		);
		// Unknown ids are ignored.
		settings.toggle_default("missing");
		assert_eq!(settings.toggled_defaults.len(), default_contents().len());
	}

	#[test]
	fn default_state_false_segments_start_disabled_and_toggle_on() {
		let segment = DefaultSegment {
			id: "future",
			title: "未来",
			content: "Future segment.",
			default_state: false,
		};
		let mut settings = PromptSettings::default();
		for built_in in DEFAULT_SEGMENTS {
			assert_eq!(
				settings.default_enabled(built_in.id),
				built_in.default_state,
				"{}",
				built_in.id
			);
		}
		assert!(!settings.default_enabled("nyan"));
		assert!(!settings.segment_enabled(&segment));
		settings.toggle_segment(&segment);
		assert!(settings.segment_enabled(&segment));
		assert_eq!(settings.toggled_defaults, vec!["future"]);
		settings.toggle_segment(&segment);
		assert!(!settings.segment_enabled(&segment));
		assert!(settings.toggled_defaults.is_empty());
	}

	#[test]
	fn chat_mode_uses_chat_segment_and_skips_tools_and_skills() {
		let mut settings = PromptSettings::default();
		settings
			.segments
			.push(new_segment("応答言語", "Reply in the user's language").unwrap());
		let prompt = compose(
			Some("Follow the workspace rules."),
			Some("# Skills\n\n<available_skills></available_skills>"),
			&settings,
			AgentMode::Chat,
		);
		assert!(prompt.starts_with(CHAT_MODE_SEGMENT), "{prompt}");
		assert!(prompt.contains("Reply in the user's language"), "{prompt}");
		assert!(prompt.contains("Follow the workspace rules."), "{prompt}");
		assert!(!prompt.contains("# Skills"), "{prompt}");
		for segment in DEFAULT_SEGMENTS {
			assert!(!prompt.contains(segment.content), "{prompt}");
		}
	}

	#[test]
	fn round_trips_segments_and_toggled_defaults() {
		let dir = temp_dir("roundtrip");
		assert_eq!(load(&dir), PromptSettings::default());

		let settings = PromptSettings {
			segments: vec![
				new_segment(" 応答言語 ", " Reply in the user's language ").unwrap(),
				PromptSegment {
					title: "短く".into(),
					content: "Keep answers concise.".into(),
					enabled: false,
				},
			],
			toggled_defaults: vec![
				"edit-approval".into(),
				"edit-approval".into(),
				"unknown".into(),
			],
		};
		save(&dir, &settings).unwrap();
		assert!(path(&dir).ends_with("system_prompt.json"));
		let loaded = load(&dir);
		assert_eq!(loaded.segments.len(), 2);
		assert_eq!(loaded.segments[0].title, "応答言語");
		assert_eq!(loaded.segments[0].content, "Reply in the user's language");
		assert!(loaded.segments[0].enabled);
		assert!(!loaded.segments[1].enabled);
		assert_eq!(loaded.toggled_defaults, vec!["edit-approval"]);

		// Invalid files fall back to defaults.
		std::fs::write(path(&dir), "not json").unwrap();
		assert_eq!(load(&dir), PromptSettings::default());
		assert!(dir.join("system_prompt.json.corrupt").is_file());
		let _ = std::fs::remove_dir_all(&dir);
	}

	#[test]
	fn loads_legacy_disabled_defaults_field() {
		let dir = temp_dir("legacy-defaults");
		std::fs::create_dir_all(&dir).unwrap();
		std::fs::write(
			path(&dir),
			r#"{"segments":[],"disabled_defaults":["role","missing"]}"#,
		)
		.unwrap();
		let settings = load(&dir);
		assert_eq!(settings.toggled_defaults, vec!["role"]);
		assert!(!settings.default_enabled("role"));
		let _ = std::fs::remove_dir_all(&dir);
	}

	#[test]
	fn migrates_legacy_string_segments() {
		let dir = temp_dir("legacy");
		std::fs::create_dir_all(&dir).unwrap();
		std::fs::write(
			path(&dir),
			r#"{"segments":["  Reply in English  ", "   ", "Don't ask too much"]}"#,
		)
		.unwrap();
		let settings = load(&dir);
		assert_eq!(settings.segments.len(), 2);
		assert_eq!(settings.segments[0].title, "Reply in English");
		assert_eq!(settings.segments[0].content, "Reply in English");
		assert!(settings.segments[0].enabled);
		assert_eq!(settings.segments[1].title, "Don't ask too much");
		assert_eq!(settings.segments[1].content, "Don't ask too much");

		assert_eq!(normalize_title("  "), None);
		assert!(new_segment("", "content").is_none());
		assert!(new_segment("title", "  ").is_none());
		let _ = std::fs::remove_dir_all(&dir);
	}

	#[test]
	fn includes_goal_and_todo_sections_in_action_mode_only() {
		let settings = PromptSettings::default();
		let todos = vec![crate::core::todo::TodoItem {
			content: "step one".into(),
			status: crate::core::todo::TodoStatus::InProgress,
		}];
		let state = PromptState {
			goal: Some("Ship it"),
			todos: &todos,
		};
		let prompt = compose_with_state(None, None, &settings, AgentMode::Action, state);
		assert!(prompt.contains("# Goal"), "{prompt}");
		assert!(prompt.contains("Ship it"), "{prompt}");
		assert!(prompt.contains("# Todo"), "{prompt}");
		assert!(prompt.contains("- [~] step one"), "{prompt}");
		// The base prompt without state does not grow these sections.
		let plain = compose(None, None, &settings, AgentMode::Action);
		assert!(!plain.contains("# Goal"));
		assert!(!plain.contains("# Todo"));
		// Chat mode never carries the goal or todo sections.
		let chat = compose_with_state(None, None, &settings, AgentMode::Chat, state);
		assert!(!chat.contains("# Goal"));
		assert!(!chat.contains("# Todo"));
	}
}
