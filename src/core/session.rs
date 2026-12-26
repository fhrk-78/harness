//! Sessions saved in the app's semi-persistent data directory: an index
//! mapping each session to its workspace folder, and one JSON file per
//! session with its conversation and proposals.
//!
//! Layout under `data_dir`:
//! - `sessions/index.json`: `{ active, sessions: [{ id, workspace, title, updated_at }] }`
//! - `sessions/<id>.json`: the full [`SessionData`]
//!
//! A legacy single `session.json` is migrated into this layout on first load.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::agent::{AgentMode, ApprovalPolicy, ProviderMessage};
use crate::core::todo::TodoItem;
use crate::core::workspace::ChangeProposal;

const LEGACY_FILE: &str = "session.json";
/// The directory under `data_dir` holding the index and session files.
pub const SESSIONS_DIR: &str = "sessions";
const INDEX_FILE: &str = "index.json";
/// Version of the session/index JSON schema written by this build.
pub(crate) const SCHEMA_VERSION: u32 = 1;
/// The title of a session that has no user message yet.
pub const DEFAULT_TITLE: &str = "新しい会話";
const TITLE_MAX_CHARS: usize = 28;

/// The metadata of one session: the link between the session id, the
/// workspace folder and the sidebar's title.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SessionMeta {
	/// The session id (also the file name under `sessions/`).
	pub id: String,
	/// The canonical root of the session's workspace folder.
	#[serde(default)]
	pub workspace: Option<String>,
	/// The sidebar title (the first user message, shortened).
	#[serde(default = "default_title")]
	pub title: String,
	/// When the session was last saved, in milliseconds since the epoch.
	#[serde(default)]
	pub updated_at: u64,
}

/// A clarifying question from the `ask_user` tool waiting for the user's
/// answer; saved with the session so it can be answered after a restart.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingQuestion {
	/// The `ask_user` tool call waiting for the answer.
	pub call_id: String,
	/// The questions shown to the user, in order.
	pub questions: Vec<String>,
}

/// The full state of one session.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SessionData {
	/// Schema version of this session file.
	#[serde(default)]
	pub schema_version: u32,
	/// The session id.
	pub id: String,
	/// The canonical root of the session's workspace folder.
	pub workspace: Option<String>,
	/// The sidebar title (the first user message, shortened).
	pub title: String,
	/// The selected provider profile's name (`None`: the built-in Mock).
	pub selected_provider: Option<String>,
	/// The selected model of that profile.
	pub selected_model: String,
	/// Action (tools) or Chat (no tools).
	pub mode: AgentMode,
	/// Manual approval, risk-based Auto, or FullAccess.
	pub approval_policy: ApprovalPolicy,
	/// The conversation so far.
	pub conversation: Vec<ProviderMessage>,
	/// The proposals the agent made and how they were decided.
	pub proposals: Vec<ChangeProposal>,
	/// The pending `ask_user` question waiting for the user's answer.
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub pending_question: Option<PendingQuestion>,
	/// User messages waiting for the current turn to finish.
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub queued_messages: Vec<ProviderMessage>,
	/// The session goal the agent set with the `set_goal` tool (kept for
	/// the agent; not shown in the UI).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub goal: Option<String>,
	/// The todo list the agent maintains with the `set_todo` tool, shown in
	/// the review pane.
	#[serde(default, skip_serializing_if = "Vec::is_empty")]
	pub todos: Vec<TodoItem>,
	/// When the session was last saved, in milliseconds since the epoch.
	pub updated_at: u64,
}

impl Default for SessionData {
	fn default() -> Self {
		Self {
			schema_version: SCHEMA_VERSION,
			id: String::new(),
			workspace: None,
			title: default_title(),
			selected_provider: None,
			selected_model: String::new(),
			mode: AgentMode::default(),
			approval_policy: ApprovalPolicy::default(),
			conversation: Vec::new(),
			proposals: Vec::new(),
			pending_question: None,
			goal: None,
			todos: Vec::new(),
			queued_messages: Vec::new(),
			updated_at: 0,
		}
	}
}

impl SessionData {
	/// The metadata for the index and the sidebar.
	pub fn meta(&self) -> SessionMeta {
		SessionMeta {
			id: self.id.clone(),
			workspace: self.workspace.clone(),
			title: if self.title.is_empty() {
				default_title()
			} else {
				self.title.clone()
			},
			updated_at: self.updated_at,
		}
	}
}

/// The index file: the active session and each session's folder mapping.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct SessionIndex {
	/// Schema version of this index file.
	#[serde(default)]
	pub schema_version: u32,
	/// The session that was active when the app last saved.
	pub active: Option<String>,
	/// Every session's metadata, in display order.
	pub sessions: Vec<SessionMeta>,
}

/// What was loaded from the data directory at startup.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LoadedSessions {
	/// Full session data, in index order.
	pub sessions: Vec<SessionData>,
	/// The session id that was active last time.
	pub active: Option<String>,
}

fn default_title() -> String {
	DEFAULT_TITLE.to_string()
}

/// Milliseconds since the Unix epoch (0 if the clock is before it).
pub fn now_millis() -> u64 {
	SystemTime::now()
		.duration_since(UNIX_EPOCH)
		.map(|duration| duration.as_millis() as u64)
		.unwrap_or(0)
}

/// Generates a unique session id (`s-<millis in hex>-<sequence in hex>`).
pub fn new_id() -> String {
	static SEQUENCE: AtomicU64 = AtomicU64::new(0);
	let millis = now_millis();
	let sequence = SEQUENCE.fetch_add(1, Ordering::Relaxed);
	format!("s-{millis:x}-{sequence:x}")
}

/// Whether `id` is safe to use as a file name.
fn valid_id(id: &str) -> bool {
	!id.is_empty()
		&& id.len() <= 128
		&& id
			.chars()
			.all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
}

/// The title derived from the first user message: whitespace collapsed,
/// truncated to `TITLE_MAX_CHARS` with an ellipsis; `DEFAULT_TITLE` when
/// there is no user message yet.
pub fn title_from_messages(messages: &[ProviderMessage]) -> String {
	for message in messages {
		if let ProviderMessage::User {
			content,
			attachments,
		} = message
		{
			let title = short_title(content);
			if title != DEFAULT_TITLE {
				return title;
			}
			if let Some(label) = attachments
				.first()
				.map(|attachment| attachment.label.as_str())
			{
				let title = short_title(label);
				if title != DEFAULT_TITLE {
					return title;
				}
			}
		}
	}
	default_title()
}

/// Collapses whitespace and truncates `text` to the session-title limit
/// (`DEFAULT_TITLE` when only whitespace).
pub fn short_title(text: &str) -> String {
	let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
	if line.is_empty() {
		return default_title();
	}
	let count = line.chars().count();
	let mut title: String = line.chars().take(TITLE_MAX_CHARS).collect();
	if count > TITLE_MAX_CHARS {
		title.push('…');
	}
	title
}

/// The `sessions/` directory under `data_dir`.
pub fn sessions_dir(data_dir: &Path) -> PathBuf {
	data_dir.join(SESSIONS_DIR)
}

/// The path of the session index file in `data_dir`.
pub fn index_path(data_dir: &Path) -> PathBuf {
	sessions_dir(data_dir).join(INDEX_FILE)
}

/// The path of one session file in `data_dir`.
pub fn session_path(data_dir: &Path, id: &str) -> PathBuf {
	sessions_dir(data_dir).join(format!("{id}.json"))
}

/// Loads all sessions and the active id from `data_dir`. When the index
/// does not exist yet, a legacy `session.json` is migrated into the new
/// layout and written to disk.
pub fn load_all(data_dir: &Path) -> LoadedSessions {
	let index_file = index_path(data_dir);
	if let Ok(text) = std::fs::read_to_string(&index_file) {
		match serde_json::from_str::<SessionIndex>(&text) {
			Ok(index) => {
				let mut sessions = Vec::new();
				for meta in index.sessions {
					if let Some(data) = load_one(data_dir, &meta.id) {
						sessions.push(data);
					}
				}
				return LoadedSessions {
					sessions,
					active: index.active,
				};
			}
			Err(_) => crate::core::storage::backup_corrupt(&index_file),
		}
	}
	migrate_legacy(data_dir)
}

/// Loads one session file, or `None` when it is missing or unreadable.
pub fn load_one(data_dir: &Path, id: &str) -> Option<SessionData> {
	if !valid_id(id) {
		return None;
	}
	let file = session_path(data_dir, id);
	let text = std::fs::read_to_string(&file).ok()?;
	let mut data: SessionData = match serde_json::from_str(&text) {
		Ok(data) => data,
		Err(_) => {
			crate::core::storage::backup_corrupt(&file);
			return None;
		}
	};
	data.schema_version = SCHEMA_VERSION;
	if data.id.is_empty() {
		data.id = id.to_string();
	}
	if data.title.is_empty() {
		data.title = title_from_messages(&data.conversation);
	}
	Some(data)
}

/// Converts the old single `session.json` into the sessions layout.
fn migrate_legacy(data_dir: &Path) -> LoadedSessions {
	let Ok(text) = std::fs::read_to_string(data_dir.join(LEGACY_FILE)) else {
		return LoadedSessions::default();
	};
	let Ok(mut legacy) = serde_json::from_str::<SessionData>(&text) else {
		return LoadedSessions::default();
	};
	legacy.id = new_id();
	if legacy.title.is_empty() || legacy.title == DEFAULT_TITLE {
		legacy.title = title_from_messages(&legacy.conversation);
	}
	legacy.updated_at = now_millis();
	legacy.schema_version = SCHEMA_VERSION;
	let loaded = LoadedSessions {
		active: Some(legacy.id.clone()),
		sessions: vec![legacy],
	};
	let _ = save_all(data_dir, &loaded.sessions, loaded.active.as_deref());
	loaded
}

/// Writes one session file into `data_dir/sessions/`.
pub fn save_one(data_dir: &Path, session: &SessionData) -> Result<(), String> {
	if !valid_id(&session.id) {
		return Err(format!("セッションIDが不正です: {}", session.id));
	}
	let dir = sessions_dir(data_dir);
	std::fs::create_dir_all(&dir)
		.map_err(|error| format!("セッションのフォルダを作れません: {error}"))?;
	let json = serde_json::to_string_pretty(session)
		.map_err(|error| format!("セッションを保存できません: {error}"))?;
	crate::core::storage::write_atomic(&session_path(data_dir, &session.id), &json)
		.map_err(|error| format!("セッションを保存できません: {error}"))
}

/// Removes the session file for `id` under `data_dir`; a missing file is not
/// an error. Returns the filesystem error as a user-facing message.
pub fn delete_one(data_dir: &Path, id: &str) -> Result<(), String> {
	if !valid_id(id) {
		return Err(format!("セッションIDが不正です: {id}"));
	}
	match std::fs::remove_file(session_path(data_dir, id)) {
		Ok(()) => Ok(()),
		Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
		Err(error) => Err(format!("セッションを削除できません: {error}")),
	}
}

/// Writes `sessions/index.json`: the active id and each session's folder
/// mapping and title.
pub fn save_index(
	data_dir: &Path,
	active: Option<&str>,
	sessions: &[SessionData],
) -> Result<(), String> {
	let dir = sessions_dir(data_dir);
	std::fs::create_dir_all(&dir)
		.map_err(|error| format!("セッションのフォルダを作れません: {error}"))?;
	let index = SessionIndex {
		schema_version: SCHEMA_VERSION,
		active: active.map(str::to_owned),
		sessions: sessions.iter().map(SessionData::meta).collect(),
	};
	let json = serde_json::to_string_pretty(&index)
		.map_err(|error| format!("セッションの索引を保存できません: {error}"))?;
	crate::core::storage::write_atomic(&index_path(data_dir), &json)
		.map_err(|error| format!("セッションの索引を保存できません: {error}"))
}

/// Writes every session file and the index.
pub fn save_all(
	data_dir: &Path,
	sessions: &[SessionData],
	active: Option<&str>,
) -> Result<(), String> {
	for session in sessions {
		save_one(data_dir, session)?;
	}
	save_index(data_dir, active, sessions)
}

#[cfg(test)]
mod tests {
	use super::*;

	fn temp_dir(name: &str) -> PathBuf {
		std::env::temp_dir().join(format!(
			"harness-session-{name}-{}-{}",
			std::process::id(),
			SystemTime::now()
				.duration_since(UNIX_EPOCH)
				.unwrap()
				.as_nanos()
		))
	}

	fn sample(workspace: &str, text: &str) -> SessionData {
		let conversation = vec![
			ProviderMessage::User {
				content: text.into(),
				attachments: Vec::new(),
			},
			ProviderMessage::Assistant {
				content: "hi".into(),
				tool_calls: Vec::new(),
			},
			ProviderMessage::Summary {
				content: "earlier summary".into(),
			},
		];
		SessionData {
			schema_version: SCHEMA_VERSION,
			id: new_id(),
			workspace: Some(workspace.into()),
			title: title_from_messages(&conversation),
			selected_provider: Some("Local".into()),
			selected_model: "model-b".into(),
			mode: AgentMode::Action,
			approval_policy: ApprovalPolicy::Manual,
			conversation,
			proposals: Vec::new(),
			pending_question: None,
			queued_messages: Vec::new(),
			goal: None,
			todos: Vec::new(),
			updated_at: 42,
		}
	}

	#[test]
	fn round_trips_sessions_and_the_folder_index() {
		let dir = temp_dir("roundtrip");
		assert_eq!(load_all(&dir), LoadedSessions::default());
		let first = sample("C:\\work\\alpha", "alpha の作業");
		let mut second = sample("D:\\work\\beta", "beta の作業");
		second.mode = AgentMode::Chat;
		second.approval_policy = ApprovalPolicy::FullAccess;
		second.pending_question = Some(PendingQuestion {
			call_id: "q1".into(),
			questions: vec!["どのファイル？".into()],
		});
		let sessions = vec![second.clone(), first.clone()];
		save_all(&dir, &sessions, Some(&second.id)).unwrap();

		let loaded = load_all(&dir);
		assert_eq!(loaded.active.as_deref(), Some(second.id.as_str()));
		assert_eq!(loaded.sessions, sessions);

		// The index saves each session's folder mapping.
		let index_text = std::fs::read_to_string(index_path(&dir)).unwrap();
		let index: SessionIndex = serde_json::from_str(&index_text).unwrap();
		assert_eq!(index.sessions.len(), 2);
		assert_eq!(
			index.sessions[0].workspace.as_deref(),
			Some("D:\\work\\beta")
		);
		assert_eq!(index.sessions[1].title, "alpha の作業");
		assert!(session_path(&dir, &first.id).is_file());
		let _ = std::fs::remove_dir_all(&dir);
	}

	#[test]
	fn deletes_a_session_file_and_ignores_missing_files() {
		let dir = temp_dir("delete");
		let session = sample("C:\\work\\alpha", "alpha");
		save_one(&dir, &session).unwrap();
		let path = session_path(&dir, &session.id);
		assert!(path.is_file());

		delete_one(&dir, &session.id).unwrap();
		assert!(!path.is_file());
		// Deleting a file that is already gone is not an error.
		delete_one(&dir, &session.id).unwrap();
		// An unsafe id is refused.
		assert!(delete_one(&dir, "../escape").is_err());
		let _ = std::fs::remove_dir_all(&dir);
	}

	#[test]
	fn migrates_a_legacy_session_file() {
		let dir = temp_dir("legacy");
		std::fs::create_dir_all(&dir).unwrap();
		let legacy = r#"{
			"workspace": "C:\\work\\old",
			"selected_provider": null,
			"selected_model": "",
			"conversation": [{"User": {"content": "古い会話の最初のメッセージ"}}],
			"proposals": []
		}"#;
		std::fs::write(dir.join(LEGACY_FILE), legacy).unwrap();

		let loaded = load_all(&dir);
		assert_eq!(loaded.sessions.len(), 1);
		let session = &loaded.sessions[0];
		assert_eq!(session.workspace.as_deref(), Some("C:\\work\\old"));
		assert_eq!(session.title, "古い会話の最初のメッセージ");
		// Files saved before modes/policies existed default to Action/manual.
		assert_eq!(session.mode, AgentMode::Action);
		assert_eq!(session.approval_policy, ApprovalPolicy::Manual);
		assert_eq!(loaded.active.as_deref(), Some(session.id.as_str()));
		// The migrated layout is written, and the second load reads it.
		assert!(index_path(&dir).is_file());
		assert!(session_path(&dir, &session.id).is_file());
		let again = load_all(&dir);
		assert_eq!(again.active, loaded.active);
		assert_eq!(again.sessions[0].id, session.id);
		let _ = std::fs::remove_dir_all(&dir);
	}

	#[test]
	fn rejects_unsafe_ids_and_corrupt_files() {
		let dir = temp_dir("corrupt");
		let mut bad = sample("C:\\work\\alpha", "x");
		bad.id = "../escape".into();
		assert!(save_one(&dir, &bad).is_err());
		std::fs::create_dir_all(sessions_dir(&dir)).unwrap();
		std::fs::write(index_path(&dir), "not json").unwrap();
		assert_eq!(load_all(&dir), LoadedSessions::default());
		assert!(sessions_dir(&dir).join("index.json.corrupt").is_file());
		std::fs::write(
			index_path(&dir),
			r#"{"active":null,"sessions":[{"id":"s-1","workspace":"C:\\w","title":"t"}]}"#,
		)
		.unwrap();
		std::fs::write(session_path(&dir, "s-1"), "not json").unwrap();
		assert_eq!(load_all(&dir), LoadedSessions::default());
		assert!(sessions_dir(&dir).join("s-1.json.corrupt").is_file());
		let _ = std::fs::remove_dir_all(&dir);
	}

	#[test]
	fn titles_come_from_the_first_user_message() {
		assert_eq!(title_from_messages(&[]), DEFAULT_TITLE);
		let messages = vec![
			ProviderMessage::Assistant {
				content: "hi".into(),
				tool_calls: Vec::new(),
			},
			ProviderMessage::User {
				content: "  hello\n  world  ".into(),
				attachments: Vec::new(),
			},
		];
		assert_eq!(title_from_messages(&messages), "hello world");
		let long = "あ".repeat(40);
		let title = title_from_messages(&[ProviderMessage::User {
			content: long,
			attachments: Vec::new(),
		}]);
		assert_eq!(title.chars().count(), TITLE_MAX_CHARS + 1);
		assert!(title.ends_with('…'));
		let attachment_title = title_from_messages(&[ProviderMessage::User {
			content: "   ".into(),
			attachments: vec![crate::core::mentions::ContextAttachment::new(
				"notes.txt",
				"body",
			)],
		}]);
		assert_eq!(attachment_title, "notes.txt");
		assert_ne!(new_id(), new_id());
	}

	#[test]
	fn round_trips_the_goal_and_todo_list() {
		let mut session = sample("ws", "hello");
		session.goal = Some("Ship it".into());
		session.todos = vec![
			crate::core::todo::TodoItem {
				content: "調査".into(),
				status: crate::core::todo::TodoStatus::Completed,
			},
			crate::core::todo::TodoItem {
				content: "実装".into(),
				status: crate::core::todo::TodoStatus::InProgress,
			},
		];
		let json = serde_json::to_string(&session).unwrap();
		assert!(json.contains("Ship it"));
		assert!(json.contains("in_progress"));
		let loaded: SessionData = serde_json::from_str(&json).unwrap();
		assert_eq!(loaded.goal.as_deref(), Some("Ship it"));
		assert_eq!(loaded.todos, session.todos);

		// Older session files without goal / todos load as empty.
		let legacy = r#"{"id":"s-1","workspace":null,"title":"t","selected_provider":null,"selected_model":"","mode":"action","approval_policy":"manual","conversation":[],"proposals":[],"updated_at":1}"#;
		let loaded: SessionData = serde_json::from_str(legacy).unwrap();
		assert_eq!(loaded.goal, None);
		assert!(loaded.todos.is_empty());
	}
}
