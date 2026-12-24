//! The controller: all state of one app instance and the actions that change it.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use genai::adapter::AdapterKind;
use nsh_core::file_dialog::{FileFilter, SaveDialog};
use nsh_core::picker::{FilePickRequest, PickedFile, PickedStatus};
use nsh_core::notifications::{Notification, NotificationPermission};
use nsh_core::prelude::*;

use crate::agent::genai_provider;
use crate::agent::mcp::{
	self, McpEvent, McpManager, McpServerState, McpToolSpec,
};
use crate::agent::{
	self, AgentMode, AgentProvider, ApprovalPolicy, CompletionTarget, CustomEndpoint,
	ProviderConfig, ProviderEvent, ProviderMessage, ToolCall, ToolScope,
};
use crate::approval::{self, RiskLevel};
use crate::compact;
use crate::context;
use crate::custom_provider::{self, CustomProviderConfig};
use crate::export;
use crate::mentions;
use crate::session::{self, PendingQuestion, SessionData, SessionMeta};
use crate::settings::{
	self, AppSettings, McpServerConfig, McpTransport, ModelChoice, SendKey, ThemeMode,
};
use crate::skills::SkillCatalog;
use crate::storage;
use crate::subagent::{self, SubagentEvent, SubagentInfo, SubagentManager};
use crate::system_prompt;
use crate::title;
use crate::workspace::{ChangeProposal, CommandOutput, ProposalKind, ProposalStatus, Workspace};

use super::widgets::{display_path, truncate};

/// A slash command offered as a candidate in the chat composer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct SlashCommand {
	/// The command text, including the leading `/`.
	pub(super) name: &'static str,
	/// One-line explanation shown beside the command.
	pub(super) description: &'static str,
}

/// Slash commands the composer handles locally, in candidate order.
pub(super) const SLASH_COMMANDS: &[SlashCommand] = &[
	SlashCommand {
		name: "/compact",
		description: "古い会話を要約してコンテキストを圧縮",
	},
	SlashCommand {
		name: "/exit",
		description: "アプリを終了",
	},
];

/// Slash command candidates matching the composer input: shown while the
/// input is a partial `/...` command on one line, hidden once it exactly
/// matches a command or is not a slash command.
pub(super) fn matching_slash_commands(input: &str) -> Vec<SlashCommand> {
	let prefix = input.trim();
	if !prefix.starts_with('/') || prefix.contains('\n') {
		return Vec::new();
	}
	SLASH_COMMANDS
		.iter()
		.copied()
		.filter(|command| command.name.starts_with(prefix) && command.name != prefix)
		.collect()
}

/// The settings dialog's tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum SettingsTab {
	/// General settings (empty for now).
	#[default]
	General,
	/// Provider catalog, model switching and on/off / API-key settings.
	Providers,
	/// External MCP servers and their connection status.
	Mcp,
	/// User-added system prompt segments.
	SystemPrompt,
	/// Currently recognized skills with on/off toggles.
	Skills,
	/// App version, author and source repository information.
	About,
}

/// The provider settings tab's inner tabs: genai adapters or custom
/// OpenAI-compatible providers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum ProviderTab {
	/// Built-in genai adapters (default).
	#[default]
	Genai,
	/// User-defined OpenAI-compatible providers.
	Custom,
}

/// The transport selected in the MCP tab's add-server form.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum McpDraftTransport {
	#[default]
	Stdio,
	Http,
}

/// How many `@` mention candidates the composer panel shows at once.
pub(super) const MAX_MENTION_CANDIDATES: usize = 20;

/// How many files one system-picker request may return for chat attachments.
pub(super) const MAX_PICKED_ATTACHMENTS: u32 = 20;

/// Largest picked attachment (in bytes) read into context.
pub(super) const MAX_PICKED_ATTACHMENT_BYTES: u64 = 1024 * 1024;

/// One candidate offered by the composer's `@` mention panel: a workspace file
/// (`@/path`) or a skill (`@skill-name`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum MentionCandidate {
	/// A workspace file, relative to the workspace root (`/` separators).
	File { path: String },
	/// A recognized skill with its catalog description.
	Skill { name: String, description: String },
}

impl MentionCandidate {
	/// The mention text inserted into the composer (`@/README.md`, `@nsh-gui`).
	pub(super) fn label(&self) -> String {
		match self {
			MentionCandidate::File { path } => format!("@/{path}"),
			MentionCandidate::Skill { name, .. } => format!("@{name}"),
		}
	}

	/// The caption shown after the label (`ファイル` / `スキル`).
	pub(super) fn kind_label(&self) -> &'static str {
		match self {
			MentionCandidate::File { .. } => "ファイル",
			MentionCandidate::Skill { .. } => "スキル",
		}
	}

	/// The secondary line: the skill description (`None` for files).
	pub(super) fn description(&self) -> Option<&str> {
		match self {
			MentionCandidate::File { .. } => None,
			MentionCandidate::Skill { description, .. } => Some(description),
		}
	}
}

/// The `@` mention candidates for `query` (the text after `@`): `@/...`
/// matches workspace files by path, any other text matches skills by name.
/// Both are case-insensitive substring matches capped at
/// [`MAX_MENTION_CANDIDATES`].
fn mention_candidates_for(
	query: &str,
	workspace: Option<&str>,
	skills: &SkillCatalog,
) -> Vec<MentionCandidate> {
	if let Some(filter) = query.strip_prefix('/') {
		let Some(workspace) = workspace.and_then(|root| Workspace::open(root).ok()) else {
			return Vec::new();
		};
		let filter = filter.to_lowercase();
		return workspace
			.list(None)
			.unwrap_or_default()
			.into_iter()
			.filter(|path| path.to_lowercase().contains(&filter))
			.take(MAX_MENTION_CANDIDATES)
			.map(|path| MentionCandidate::File { path })
			.collect();
	}
	let query = query.to_lowercase();
	skills
		.skills()
		.iter()
		.filter(|skill| skill.name.contains(&query))
		.take(MAX_MENTION_CANDIDATES)
		.map(|skill| MentionCandidate::Skill {
			name: skill.name.clone(),
			description: skill.description.clone(),
		})
		.collect()
}

/// Turns files returned by the system picker into context attachments:
/// UTF-8 text only, truncated by [`mentions::attachment_from_bytes`]. Files
/// that are too large or not UTF-8 are reported as errors and skipped.
fn collect_picked_attachments(
	files: Vec<PickedFile>,
) -> (Vec<mentions::ContextAttachment>, Vec<String>) {
	let mut attachments = Vec::new();
	let mut errors = Vec::new();
	for file in files {
		if matches!(file.status, PickedStatus::TooLarge) {
			errors.push(format!(
				"{}: ファイルが大きすぎます（最大 1 MiB）",
				file.name
			));
			continue;
		}
		match mentions::attachment_from_bytes(&file.name, file.data.bytes()) {
			Ok(attachment) => {
				if !attachments.contains(&attachment) {
					attachments.push(attachment);
				}
			}
			Err(error) => errors.push(error),
		}
	}
	(attachments, errors)
}

fn env_lines(env: &BTreeMap<String, String>) -> String {
	env.iter()
		.map(|(key, value)| format!("{key}={value}"))
		.collect::<Vec<_>>()
		.join("\n")
}

fn header_lines(headers: &BTreeMap<String, String>) -> String {
	headers
		.iter()
		.map(|(name, value)| format!("{name}: {value}"))
		.collect::<Vec<_>>()
		.join("\n")
}

/// Builds an MCP transport from the add/edit form drafts (or a validation
/// error to show in the form).
fn build_mcp_transport(
	transport: McpDraftTransport,
	command: &str,
	args: &str,
	env_text: &str,
	url: &str,
	headers_text: &str,
) -> Result<McpTransport, String> {
	match transport {
		McpDraftTransport::Stdio => {
			let command = command.trim().to_string();
			if command.is_empty() {
				return Err("MCP サーバーのコマンドを入力してください。".into());
			}
			let args = args.split_whitespace().map(str::to_string).collect();
			let env = mcp::parse_env_lines(env_text)?;
			Ok(McpTransport::Stdio {
				command,
				args,
				env,
			})
		}
		McpDraftTransport::Http => {
			let url = url.trim().to_string();
			if url.is_empty() {
				return Err("MCP サーバーの URL を入力してください。".into());
			}
			let headers = mcp::parse_header_lines(headers_text)?;
			Ok(McpTransport::Http { url, headers })
		}
	}
}

/// The fetched model list / loading state of one genai provider.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(super) struct ProviderModelState {
	pub loading: bool,
	pub models: Vec<String>,
	pub error: Option<String>,
}

/// The enabled models of one provider (genai or custom) for the model
/// selectors: `key` is the stored provider key, `label` its group name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ProviderModels {
	pub key: String,
	pub label: String,
	pub models: Vec<String>,
}

/// One `subagent` tool call (`action=wait`) waiting for a sub-agent to finish.
struct SubagentWait {
	call_id: String,
	subagent_id: String,
	generation: u64,
}

/// The controller: all state of one app instance and the actions that change it.
#[derive(Clone)]
pub(crate) struct Controller {
	pub(super) workspace: Signal<Option<String>>,
	pub(super) workspace_input: Signal<String>,
	/// Every session's id, workspace folder and title, in sidebar order.
	pub(super) sessions: Signal<Vec<SessionMeta>>,
	/// The active session's id (`None`: no session created yet).
	pub(super) active_session: Signal<Option<String>>,
	/// Full data of every session (the active one's live fields are in the
	/// signals above and synced here when saving or switching).
	store: Rc<RefCell<Vec<SessionData>>>,
	/// Whether the settings dialog is open and which tab it shows.
	pub(super) show_settings: Signal<bool>,
	pub(super) settings_tab: Signal<SettingsTab>,
	/// API key overrides per genai provider key (empty/missing uses env).
	pub(super) provider_api_keys: Signal<BTreeMap<String, String>>,
	/// Explicit provider on/off overrides per genai provider key.
	pub(super) provider_enabled: Signal<BTreeMap<String, bool>>,
	/// Fetched models (and loading/error state) per genai provider key.
	pub(super) provider_models: Signal<BTreeMap<String, ProviderModelState>>,
	/// User-defined OpenAI-compatible providers and their cached models
	/// (with pricing and maximum context from `/models`).
	pub(super) custom_providers: Signal<Vec<CustomProviderConfig>>,
	/// Custom provider ids whose model refresh is in flight.
	pub(super) custom_provider_loading: Signal<BTreeSet<String>>,
	/// Transient custom-model fetch errors per custom provider id.
	pub(super) custom_provider_errors: Signal<BTreeMap<String, String>>,
	/// Expanded custom provider model-list accordions, keyed by provider id
	/// (all collapsed by default and reset when settings reopens).
	pub(super) custom_provider_models_expanded: Signal<BTreeSet<String>>,
	/// Draft API keys per custom provider id (written to the provider and
	/// settings on blur/Enter/refresh, so typing does not rebuild the list).
	pub(super) custom_provider_key_drafts: Signal<BTreeMap<String, String>>,
	/// Draft fields of the custom provider add form and its error.
	pub(super) new_custom_provider_name: Signal<String>,
	pub(super) new_custom_provider_url: Signal<String>,
	pub(super) new_custom_provider_key: Signal<String>,
	pub(super) custom_provider_error: Signal<Option<String>>,
	/// The inner tab selected in the provider settings tab.
	pub(super) provider_tab: Signal<ProviderTab>,
	/// The text typed in the providers tab's provider search field.
	pub(super) provider_search: Signal<String>,
	/// The selected genai provider key (`None`: built-in Mock in headless
	/// tests, otherwise no provider selected).
	pub(super) selected_provider: Signal<Option<String>>,
	/// The selected model name in the selected provider.
	pub(super) selected_model: Signal<String>,
	/// Action (tools) or Chat (no tools) for the active session.
	pub(super) mode: Signal<AgentMode>,
	/// Manual approval, risk-based Auto or FullAccess for the active session.
	pub(super) approval_policy: Signal<ApprovalPolicy>,
	/// Whether the built-in Mock provider is available (headless tests only:
	/// `data_dir()` is `None`; real runs never show or use Mock).
	pub(super) mock_available: bool,
	/// The session awaiting delete confirmation.
	pub(super) session_delete: Signal<Option<SessionMeta>>,
	pub(super) input_text: Signal<String>,
	/// Files picked from the composer's attach button, waiting to be sent
	/// with the next user message (cleared on send and session switch).
	pub(super) pending_attachments: Signal<Vec<mentions::ContextAttachment>>,
	/// Highlighted candidate in the composer's slash command candidate panel.
	pub(super) slash_candidate_index: Signal<usize>,
	/// Highlighted candidate in the composer's `@` mention candidate panel.
	pub(super) mention_candidate_index: Signal<usize>,
	/// Whether the message input has the keyboard focus (Ctrl+Enter send).
	pub(super) composer_focused: Signal<bool>,
	/// Which key sends a chat message (Enter or Ctrl+Enter).
	pub(super) send_key: Signal<SendKey>,
	/// System, light or dark appearance.
	pub(super) theme_mode: Signal<ThemeMode>,
	/// System prompt settings: user-added segments and disabled defaults.
	pub(super) prompt_settings: Signal<system_prompt::PromptSettings>,
	/// Skill names turned off in the skills settings tab.
	pub(super) disabled_skills: Signal<Vec<String>>,
	/// Configured MCP servers (stdio commands and Streamable HTTP URLs,
	/// including stdio environment variables and HTTP headers).
	pub(super) mcp_servers: Signal<Vec<McpServerConfig>>,
	/// Connection state and discovered tools per MCP server name.
	pub(super) mcp_status: Signal<BTreeMap<String, McpServerState>>,
	/// The text typed in the MCP tab's server search field.
	pub(super) mcp_search: Signal<String>,
	/// The MCP template currently loaded into the add-server form.
	pub(super) mcp_template: Signal<Option<mcp::McpTemplate>>,
	/// Purpose keys (`"search"`, `"browseruse"`) of the template accordions
	/// currently expanded in the MCP tab.
	pub(super) mcp_templates_expanded: Signal<BTreeSet<String>>,
	/// Draft name in the MCP tab's add-server form.
	pub(super) new_mcp_name: Signal<String>,
	/// Selected transport in the MCP tab's add-server form.
	pub(super) new_mcp_transport: Signal<McpDraftTransport>,
	/// Draft command in the MCP tab's stdio add-server form.
	pub(super) new_mcp_command: Signal<String>,
	/// Draft arguments (whitespace separated) for a stdio MCP server.
	pub(super) new_mcp_args: Signal<String>,
	/// Draft environment variables (`KEY=VALUE` lines) for a stdio server.
	pub(super) new_mcp_env: Signal<String>,
	/// Draft URL in the MCP tab's Streamable HTTP add-server form.
	pub(super) new_mcp_url: Signal<String>,
	/// Draft HTTP headers (`Name: Value` lines) for an HTTP server.
	pub(super) new_mcp_headers: Signal<String>,
	/// Original name of the MCP server open in the edit modal (`None`: closed).
	pub(super) edit_mcp_target: Signal<Option<String>>,
	/// Draft name in the MCP edit modal.
	pub(super) edit_mcp_name: Signal<String>,
	/// Selected transport in the MCP edit modal.
	pub(super) edit_mcp_transport: Signal<McpDraftTransport>,
	/// Draft command in the MCP edit modal.
	pub(super) edit_mcp_command: Signal<String>,
	/// Draft arguments (whitespace separated) in the MCP edit modal.
	pub(super) edit_mcp_args: Signal<String>,
	/// Draft environment variables (`KEY=VALUE` lines) in the MCP edit modal.
	pub(super) edit_mcp_env: Signal<String>,
	/// Draft URL in the MCP edit modal.
	pub(super) edit_mcp_url: Signal<String>,
	/// Draft HTTP headers (`Name: Value` lines) in the MCP edit modal.
	pub(super) edit_mcp_headers: Signal<String>,
	/// Validation error shown inside the MCP edit modal.
	pub(super) edit_mcp_error: Signal<Option<String>>,
	/// The provider/model used to generate session titles (`None`: derive
	/// titles from the first user message).
	pub(super) title_model: Signal<Option<ModelChoice>>,
	/// The provider/model used to judge risk in the Auto approval policy
	/// (`None`: fall back to manual approval).
	pub(super) judge_model: Signal<Option<ModelChoice>>,
	/// Whether older conversation messages are automatically compressed at
	/// the auto threshold when a turn ends.
	pub(super) auto_compact: Signal<bool>,
	/// Whether an OS notification is shown when an agent response completes.
	pub(super) notify_response: Signal<bool>,
	/// Draft title of the new system prompt segment.
	pub(super) new_prompt_segment_title: Signal<String>,
	/// Draft content of the new system prompt segment.
	pub(super) new_prompt_segment_content: Signal<String>,
	pub(super) conversation: Signal<Vec<ProviderMessage>>,
	/// Tool-group accordion keys currently expanded in the chat thread (all
	/// collapsed by default).
	pub(super) expanded_tool_groups: Signal<BTreeSet<String>>,
	/// Text of the short-lived notice shown at the top of the screen after
	/// copying a chat message (`None`: hidden).
	pub(super) copy_notice: Signal<Option<String>>,
	/// Whether the conversation export modal is open, the chosen save path,
	/// and its validation/write error.
	pub(super) export_open: Signal<bool>,
	pub(super) export_path: Signal<String>,
	pub(super) export_error: Signal<Option<String>>,
	/// The pending `ask_user` question, the draft answer, and its error.
	pub(super) pending_question: Signal<Option<PendingQuestion>>,
	pub(super) question_answer: Signal<String>,
	pub(super) question_error: Signal<Option<String>>,
	/// Read-only background sub-agents started through the `subagent` tool,
	/// as reported to the UI (`id` order).
	pub(super) subagents: Signal<Vec<SubagentInfo>>,
	/// `subagent` tool calls waiting for a running sub-agent to finish
	/// (`action=wait`): answered when the sub-agent reports `Finished`.
	pending_subagent_waits: Rc<RefCell<Vec<SubagentWait>>>,
	pub(super) proposals: Signal<Vec<ChangeProposal>>,
	pub(super) busy: Signal<bool>,
	/// Whether a context compression request is in flight.
	pub(super) compacting: Signal<bool>,
	pub(super) error: Signal<Option<String>>,
	generation: Rc<Cell<u64>>,
	/// Bumped for every copy notice so an older hide timer does not clear a
	/// newer notice.
	copy_notice_generation: Rc<Cell<u64>>,
	cancel: Rc<RefCell<Option<Arc<AtomicBool>>>>,
	/// Cancellation flag for the currently running approved command, if any.
	command_cancel: Rc<RefCell<Option<Arc<AtomicBool>>>>,
	/// The App component's owner: tasks spawned under it survive the
	/// re-rendering of dynamic regions (such as the review pane's buttons).
	owner: Owner,
	/// Running MCP client connections and their tool caches.
	mcp: McpManager,
	/// Background sub-agents started by the `subagent` tool.
	subagent_manager: SubagentManager,
	/// Monotonic counter for new custom provider ids (`custom-1`, ...).
	custom_provider_seq: Rc<Cell<u64>>,
	/// Generation of the latest `/models` request per custom provider id, so
	/// an older in-flight response cannot overwrite a newer one (or report a
	/// stale error after a successful refresh).
	custom_provider_fetch_seqs: Rc<RefCell<BTreeMap<String, u64>>>,
	/// Generation of the latest `/models` request per genai adapter key, for
	/// the same stale-response protection.
	provider_fetch_seqs: Rc<RefCell<BTreeMap<String, u64>>>,
	/// API key inputs whose contents are currently revealed (`provider:<key>`,
	/// `custom:<index>`, `custom:new`). Masked by default.
	pub(super) revealed_api_keys: Signal<BTreeSet<String>>,
	/// Where the session and providers are kept (`None` in headless tests).
	data_dir: Option<PathBuf>,
}

impl Controller {
	pub(crate) fn new() -> Self {
		let data_dir = data_dir();
		let mock_available = data_dir.is_none();
		let prompt_settings = data_dir
			.as_deref()
			.map(system_prompt::load)
			.unwrap_or_default();
		let app_settings = data_dir.as_deref().map(settings::load).unwrap_or_default();
		let auto_compact = app_settings.auto_compact;
		let send_key = app_settings.send_key;
		let theme_mode = app_settings.theme_mode;
		let loaded = data_dir
			.as_deref()
			.map(session::load_all)
			.unwrap_or_default();
		let session_metas: Vec<SessionMeta> =
			loaded.sessions.iter().map(SessionData::meta).collect();
		let active_on_disk = loaded.active;
		let (mcp_events_tx, mcp_events_rx) = tokio::sync::mpsc::unbounded_channel();
		let mcp = McpManager::new(mcp_events_tx, mock_available);
		let (subagent_events_tx, subagent_events_rx) = tokio::sync::mpsc::unbounded_channel();
		let subagent_manager = SubagentManager::new(subagent_events_tx);
		let custom_providers = app_settings.custom_providers;
		let custom_provider_key_drafts = custom_providers
			.iter()
			.map(|provider| (provider.id.clone(), provider.api_key.clone()))
			.collect();
		let custom_provider_seq = custom_providers
			.iter()
			.filter_map(|provider| {
				provider
					.id
					.strip_prefix("custom-")
					.and_then(|number| number.parse::<u64>().ok())
			})
			.max()
			.unwrap_or(0);
		let ctrl = Self {
			workspace: signal(None),
			workspace_input: signal(String::new()),
			sessions: signal(session_metas),
			active_session: signal(None),
			store: Rc::new(RefCell::new(loaded.sessions)),
			show_settings: signal(false),
			settings_tab: signal(SettingsTab::General),
			provider_api_keys: signal(app_settings.provider_api_keys),
			provider_enabled: signal(app_settings.provider_enabled),
			provider_models: signal(BTreeMap::new()),
			custom_providers: signal(custom_providers),
			custom_provider_loading: signal(BTreeSet::new()),
			custom_provider_errors: signal(BTreeMap::new()),
			custom_provider_models_expanded: signal(BTreeSet::new()),
			custom_provider_key_drafts: signal(custom_provider_key_drafts),
			new_custom_provider_name: signal(String::new()),
			new_custom_provider_url: signal(String::new()),
			new_custom_provider_key: signal(String::new()),
			custom_provider_error: signal(None),
			provider_tab: signal(ProviderTab::Genai),
			provider_search: signal(String::new()),
			selected_provider: signal(None),
			selected_model: signal(String::new()),
			mode: signal(AgentMode::Action),
			approval_policy: signal(ApprovalPolicy::Manual),
			mock_available,
			session_delete: signal(None),
			input_text: signal(String::new()),
			pending_attachments: signal(Vec::new()),
			slash_candidate_index: signal(0),
			mention_candidate_index: signal(0),
			composer_focused: signal(false),
			send_key: signal(send_key),
			theme_mode: signal(theme_mode),
			prompt_settings: signal(prompt_settings),
			disabled_skills: signal(app_settings.disabled_skills),
			mcp_servers: signal(app_settings.mcp_servers),
			mcp_status: signal(BTreeMap::new()),
			mcp_search: signal(String::new()),
			mcp_template: signal(None),
			mcp_templates_expanded: signal(BTreeSet::new()),
			new_mcp_name: signal(String::new()),
			new_mcp_transport: signal(McpDraftTransport::Stdio),
			new_mcp_command: signal(String::new()),
			new_mcp_args: signal(String::new()),
			new_mcp_env: signal(String::new()),
			new_mcp_url: signal(String::new()),
			new_mcp_headers: signal(String::new()),
			edit_mcp_target: signal(None),
			edit_mcp_name: signal(String::new()),
			edit_mcp_transport: signal(McpDraftTransport::Stdio),
			edit_mcp_command: signal(String::new()),
			edit_mcp_args: signal(String::new()),
			edit_mcp_env: signal(String::new()),
			edit_mcp_url: signal(String::new()),
			edit_mcp_headers: signal(String::new()),
			edit_mcp_error: signal(None),
			title_model: signal(app_settings.title_model),
			judge_model: signal(app_settings.judge_model),
			auto_compact: signal(auto_compact),
			notify_response: signal(app_settings.notify_response),
			new_prompt_segment_title: signal(String::new()),
			new_prompt_segment_content: signal(String::new()),
			conversation: signal(Vec::new()),
			expanded_tool_groups: signal(BTreeSet::new()),
			copy_notice: signal(None),
			export_open: signal(false),
			export_path: signal(String::new()),
			export_error: signal(None),
			pending_question: signal(None),
			question_answer: signal(String::new()),
			question_error: signal(None),
			subagents: signal(Vec::new()),
			pending_subagent_waits: Rc::new(RefCell::new(Vec::new())),
			proposals: signal(Vec::new()),
			busy: signal(false),
			compacting: signal(false),
			error: signal(None),
			generation: Rc::new(Cell::new(0)),
			copy_notice_generation: Rc::new(Cell::new(0)),
			cancel: Rc::new(RefCell::new(None)),
			command_cancel: Rc::new(RefCell::new(None)),
			owner: Owner::current(),
			mcp,
			subagent_manager,
			custom_provider_seq: Rc::new(Cell::new(custom_provider_seq)),
			custom_provider_fetch_seqs: Rc::new(RefCell::new(BTreeMap::new())),
			provider_fetch_seqs: Rc::new(RefCell::new(BTreeMap::new())),
			revealed_api_keys: signal(BTreeSet::new()),
			data_dir: data_dir.clone(),
		};
		set_color_scheme(theme_appearance(theme_mode));
		ctrl.reconcile_model_settings();
		ctrl.start_mcp_events(mcp_events_rx);
		ctrl.start_subagent_events(subagent_events_rx);
		ctrl.sync_mcp_servers();
		// Restore the active session when its workspace still exists.
		if let Some(active_id) = &active_on_disk {
			let saved = ctrl
				.store
				.borrow()
				.iter()
				.find(|session| &session.id == active_id)
				.cloned();
			if let Some(saved) = saved {
				let workspace_ok = saved
					.workspace
					.as_deref()
					.map(|path| std::path::Path::new(path).is_dir())
					.unwrap_or(false);
				if workspace_ok {
					ctrl.show_session(&saved);
				}
			}
		}
		ctrl.refresh_enabled_provider_models();
		ctrl.refresh_enabled_custom_provider_models();
		ctrl
	}

	/// Resolves the provider key and model saved in a session against the
	/// genai and custom providers; an unknown or disabled provider falls
	/// back to none.
	fn resolve_provider_selection(
		&self,
		provider: Option<&str>,
		model: &str,
	) -> (Option<String>, String) {
		match provider {
			Some(key) => {
				if let Some(kind) = genai_provider::parse_adapter_key(key) {
					if self.provider_enabled_untracked(kind) {
						(Some(genai_provider::adapter_key(kind)), model.to_string())
					} else {
						(None, String::new())
					}
				} else if let Some(id) = custom_provider::provider_id_from_key(key) {
					if self.custom_provider_enabled_untracked(id) {
						(Some(custom_provider::provider_key(id)), model.to_string())
					} else {
						(None, String::new())
					}
				} else {
					(None, String::new())
				}
			}
			None => (None, model.to_string()),
		}
	}

	/// Loads `session` into the active view signals without cancelling any
	/// worker (callers cancel before switching sessions).
	fn show_session(&self, session: &SessionData) {
		let (provider, model) = self.resolve_provider_selection(
			session.selected_provider.as_deref(),
			&session.selected_model,
		);
		let pending_question = session.pending_question.clone();
		let pending = pending_question.is_some()
			|| session
				.proposals
				.iter()
				.any(|p| matches!(p.status, ProposalStatus::Pending | ProposalStatus::Running));
		batch(|| {
			self.active_session.set(Some(session.id.clone()));
			self.workspace_input.set(
				session
					.workspace
					.as_deref()
					.map(display_path)
					.unwrap_or_default(),
			);
			self.workspace.set(session.workspace.clone());
			self.conversation.set(session.conversation.clone());
			self.expanded_tool_groups.set(BTreeSet::new());
			self.pending_attachments.set(Vec::new());
			self.proposals.set(session.proposals.clone());
			self.pending_question.set(pending_question);
			self.question_answer.set(String::new());
			self.question_error.set(None);
			self.busy.set(pending);
			self.selected_provider.set(provider);
			self.selected_model.set(model);
			self.mode.set(session.mode);
			self.approval_policy.set(session.approval_policy);
			self.error.set(None);
		});
	}

	/// Syncs the active signals into the session store (updating the title
	/// from the first user message while it is still the default), refreshes
	/// the sidebar list and writes the active session and index to disk.
	fn save_session(&self) {
		let workspace = self.workspace.get_untracked();
		let provider = self.selected_provider.get_untracked();
		let model = self.selected_model.get_untracked();
		let mode = self.mode.get_untracked();
		let approval_policy = self.approval_policy.get_untracked();
		let conversation = self.conversation.get_untracked();
		let proposals = self.proposals.get_untracked();
		let pending_question = self.pending_question.get_untracked();
		let active = self.active_session.get_untracked();
		let mut store = self.store.borrow_mut();
		if let Some(id) = &active {
			if let Some(data) = store.iter_mut().find(|session| &session.id == id) {
				data.workspace = workspace;
				data.selected_provider = provider;
				data.selected_model = model;
				data.mode = mode;
				data.approval_policy = approval_policy;
				data.conversation = conversation;
				data.proposals = proposals;
				data.pending_question = pending_question;
				if data.title.is_empty() || data.title == session::DEFAULT_TITLE {
					let derived = session::title_from_messages(&data.conversation);
					if derived != session::DEFAULT_TITLE {
						data.title = derived;
					}
				}
				data.updated_at = session::now_millis();
			}
		}
		let metas: Vec<SessionMeta> = store.iter().map(SessionData::meta).collect();
		let mut save_error = None;
		if let Some(dir) = &self.data_dir {
			if let Some(id) = &active {
				if let Some(data) = store.iter().find(|session| &session.id == id) {
					if let Err(error) = session::save_one(dir, data) {
						save_error = Some(error);
					}
				}
			}
			if let Err(error) = session::save_index(dir, active.as_deref(), &store) {
				save_error.get_or_insert(error);
			}
		}
		drop(store);
		if let Some(error) = save_error {
			self.error.set(Some(error));
		}
		self.sessions.set(metas);
	}

	/// Creates an empty session attached to `workspace` with the current
	/// provider and model selected.
	fn new_session_data(&self, workspace: Option<String>) -> SessionData {
		SessionData {
			schema_version: session::SCHEMA_VERSION,
			id: session::new_id(),
			workspace,
			title: session::DEFAULT_TITLE.to_string(),
			selected_provider: self.selected_provider.get_untracked(),
			selected_model: self.selected_model.get_untracked(),
			mode: self.mode.get_untracked(),
			approval_policy: self.approval_policy.get_untracked(),
			conversation: Vec::new(),
			proposals: Vec::new(),
			pending_question: None,
			updated_at: session::now_millis(),
		}
	}

	fn find_session_slot(&self, predicate: impl Fn(&SessionData) -> bool) -> Option<usize> {
		self.store
			.borrow()
			.iter()
			.position(|session| predicate(session))
	}

	fn provider_enabled_from(
		overrides: &BTreeMap<String, bool>,
		keys: &BTreeMap<String, String>,
		mock_available: bool,
		kind: AdapterKind,
	) -> bool {
		let key = kind.as_lower_str();
		if let Some(enabled) = overrides.get(key) {
			return *enabled;
		}
		if keys.get(key).is_some_and(|value| !value.trim().is_empty()) {
			return true;
		}
		if mock_available {
			return false;
		}
		genai_provider::env_api_key_present(kind)
	}

	/// Whether the genai provider `kind` is enabled (tracks settings signals).
	pub(super) fn provider_enabled(&self, kind: AdapterKind) -> bool {
		let overrides = self.provider_enabled.get();
		let keys = self.provider_api_keys.get();
		Self::provider_enabled_from(&overrides, &keys, self.mock_available, kind)
	}

	fn provider_enabled_untracked(&self, kind: AdapterKind) -> bool {
		let overrides = self.provider_enabled.get_untracked();
		let keys = self.provider_api_keys.get_untracked();
		Self::provider_enabled_from(&overrides, &keys, self.mock_available, kind)
	}

	fn custom_provider_untracked(&self, id: &str) -> Option<CustomProviderConfig> {
		self.custom_providers
			.get_untracked()
			.iter()
			.find(|provider| provider.id == id)
			.cloned()
	}

	fn custom_provider_enabled_untracked(&self, id: &str) -> bool {
		self.custom_providers
			.get_untracked()
			.iter()
			.any(|provider| provider.id == id && provider.enabled)
	}

	fn provider_key_enabled_untracked(&self, key: &str) -> bool {
		if let Some(kind) = genai_provider::parse_adapter_key(key) {
			return self.provider_enabled_untracked(kind);
		}
		custom_provider::provider_id_from_key(key)
			.is_some_and(|id| self.custom_provider_enabled_untracked(id))
	}

	/// The display label for a stored provider key: the genai adapter label
	/// or the custom provider's name. Reactive for UI labels.
	pub(super) fn provider_label(&self, key: &str) -> String {
		if genai_provider::parse_adapter_key(key).is_some() {
			return genai_provider::adapter_label_from_key(key);
		}
		if let Some(id) = custom_provider::provider_id_from_key(key) {
			return self
				.custom_providers
				.get()
				.iter()
				.find(|provider| provider.id == id)
				.map(|provider| provider.name.clone())
				.unwrap_or_else(|| key.to_string());
		}
		key.to_string()
	}

	/// The stored API-key override for `kind` (empty when unset).
	pub(super) fn provider_api_key(&self, kind: AdapterKind) -> String {
		self.provider_api_keys
			.get()
			.get(kind.as_lower_str())
			.cloned()
			.unwrap_or_default()
	}

	/// The fetched model state for `kind` (tracks signals).
	pub(super) fn provider_model_state(&self, kind: AdapterKind) -> ProviderModelState {
		self.provider_models
			.get()
			.get(kind.as_lower_str())
			.cloned()
			.unwrap_or_default()
	}

	/// Enabled providers (genai and custom) with their loaded models, for the
	/// model selectors.
	pub(super) fn enabled_provider_models(&self) -> Vec<ProviderModels> {
		let states = self.provider_models.get();
		let overrides = self.provider_enabled.get();
		let keys = self.provider_api_keys.get();
		let mut providers = Vec::new();
		for &kind in genai_provider::all_adapters() {
			if !Self::provider_enabled_from(&overrides, &keys, self.mock_available, kind) {
				continue;
			}
			let models = states
				.get(kind.as_lower_str())
				.map(|state| state.models.clone())
				.unwrap_or_default();
			if !models.is_empty() {
				providers.push(ProviderModels {
					key: kind.as_lower_str().to_string(),
					label: kind.as_str().to_string(),
					models,
				});
			}
		}
		for provider in self.custom_providers.get() {
			if !provider.enabled {
				continue;
			}
			let models: Vec<String> = provider
				.models
				.iter()
				.map(|model| model.id.clone())
				.collect();
			if !models.is_empty() {
				providers.push(ProviderModels {
					key: custom_provider::provider_key(&provider.id),
					label: provider.name.clone(),
					models,
				});
			}
		}
		providers
	}

	/// Stores an API-key override for `kind` and saves settings.
	pub(super) fn set_provider_api_key(&self, kind: AdapterKind, value: String) {
		let key = kind.as_lower_str().to_string();
		let mut keys = self.provider_api_keys.get_untracked();
		if value.trim().is_empty() {
			if keys.remove(&key).is_none() {
				return;
			}
		} else {
			keys.insert(key, value);
		}
		self.provider_api_keys.set(keys);
		self.save_settings();
	}

	/// Turns a genai provider on/off. Disabling the selected provider clears
	/// the selection; enabling it fetches its models.
	pub(super) fn toggle_provider(&self, kind: AdapterKind) {
		let key = kind.as_lower_str().to_string();
		let next = !self.provider_enabled_untracked(kind);
		let was_selected =
			self.selected_provider.get_untracked().as_deref() == Some(key.as_str());
		batch(|| {
			self.provider_enabled.update(|overrides| {
				overrides.insert(key.clone(), next);
			});
			if !next && was_selected {
				self.selected_provider.set(None);
				self.selected_model.set(String::new());
			}
		});
		self.save_settings();
		if !next && was_selected {
			self.save_session();
		}
		if next {
			self.refresh_provider_models(kind);
		}
	}

	/// Selects an enabled provider (and its first loaded model if needed).
	pub(super) fn select_provider(&self, kind: AdapterKind) {
		if !self.provider_enabled_untracked(kind) {
			return;
		}
		let key = kind.as_lower_str().to_string();
		let current_model = self.selected_model.get_untracked();
		let keep_model = self.selected_provider.get_untracked().as_deref() == Some(key.as_str())
			&& !current_model.trim().is_empty();
		let model = if keep_model {
			current_model
		} else {
			self.provider_models
				.get_untracked()
				.get(key.as_str())
				.and_then(|state| state.models.first().cloned())
				.unwrap_or_default()
		};
		batch(|| {
			self.selected_provider.set(Some(key));
			self.selected_model.set(model);
		});
		self.save_session();
		if !self
			.provider_models
			.get_untracked()
			.contains_key(kind.as_lower_str())
		{
			self.refresh_provider_models(kind);
		}
	}

	/// Selects the model of the current provider.
	pub(super) fn select_model(&self, model: String) {
		self.selected_model.set(model);
		self.save_session();
	}

	/// Selects a provider key and one of its models in one step (used by the
	/// chat composer's grouped model selector and custom model rows).
	/// Disabled or unknown providers are ignored.
	pub(super) fn select_provider_model(&self, provider: &str, model: String) {
		let key = if let Some(kind) = genai_provider::parse_adapter_key(provider) {
			if !self.provider_enabled_untracked(kind) {
				return;
			}
			genai_provider::adapter_key(kind)
		} else if let Some(id) = custom_provider::provider_id_from_key(provider) {
			if !self.custom_provider_enabled_untracked(id) {
				return;
			}
			custom_provider::provider_key(id)
		} else {
			return;
		};
		let model = model.trim().to_string();
		if model.is_empty() {
			return;
		}
		batch(|| {
			self.selected_provider.set(Some(key));
			self.selected_model.set(model);
		});
		self.save_session();
	}

	/// Fetches models for every enabled provider (no-op in headless tests
	/// unless an override enabled a provider).
	fn refresh_enabled_provider_models(&self) {
		for &kind in genai_provider::all_adapters() {
			if self.provider_enabled_untracked(kind) {
				self.refresh_provider_models(kind);
			}
		}
	}

	/// Loads the model list of `kind` when it is enabled. Headless tests get a
	/// deterministic catalog; real runs ask genai's `all_model_names`.
	pub(super) fn refresh_provider_models(&self, kind: AdapterKind) {
		if !self.provider_enabled_untracked(kind) {
			return;
		}
		let key = kind.as_lower_str().to_string();
		if self.mock_available {
			self.provider_models.update(|states| {
				states.insert(
					key,
					ProviderModelState {
						loading: false,
						models: mock_provider_models(kind),
						error: None,
					},
				);
			});
			return;
		}
		self.provider_models.update(|states| {
			let state = states.entry(key.clone()).or_default();
			state.loading = true;
			state.error = None;
		});
		let generation = {
			let mut seqs = self.provider_fetch_seqs.borrow_mut();
			let entry = seqs.entry(key.clone()).or_insert(0);
			*entry += 1;
			*entry
		};
		let api_keys = self.provider_api_keys.get_untracked();
		let (tx, rx) = tokio::sync::oneshot::channel();
		std::thread::spawn(move || {
			let result = genai_provider::list_models(kind, &api_keys);
			let _ = tx.send(result);
		});
		let ctrl = self.clone();
		let owner = self.owner;
		owner.run(move || {
			spawn(async move {
				let result = rx
					.await
					.unwrap_or_else(|_| Err("モデル一覧の取得結果を受け取れませんでした".into()));
				ctrl.apply_provider_models(&key, generation, result);
			});
		});
	}

	fn apply_provider_models(
		&self,
		key: &str,
		generation: u64,
		result: Result<Vec<String>, String>,
	) {
		if self
			.provider_fetch_seqs
			.borrow()
			.get(key)
			.copied()
			!= Some(generation)
		{
			return;
		}
		if genai_provider::parse_adapter_key(key)
			.is_some_and(|kind| !self.provider_enabled_untracked(kind))
		{
			return;
		}
		self.provider_models.update(|states| {
			let state = states.entry(key.to_string()).or_default();
			state.loading = false;
			match result {
				Ok(models) => {
					state.models = models;
					state.error = None;
				}
				Err(error) => {
					state.models.clear();
					state.error = Some(error);
				}
			}
		});
		// If the provider was selected before its models arrived, pick its
		// first model now so the chat selector has a usable selection.
		if self.selected_provider.get_untracked().as_deref() == Some(key)
			&& self.selected_model.get_untracked().trim().is_empty()
			&& let Some(first) = self
				.provider_models
				.get_untracked()
				.get(key)
				.and_then(|state| state.models.first().cloned())
		{
			self.selected_model.set(first);
			self.save_session();
		}
	}

	/// Fetches models for every enabled custom provider on startup.
	fn refresh_enabled_custom_provider_models(&self) {
		let ids: Vec<String> = self
			.custom_providers
			.get_untracked()
			.iter()
			.filter(|provider| provider.enabled)
			.map(|provider| provider.id.clone())
			.collect();
		for id in ids {
			self.refresh_custom_provider_models(&id);
		}
	}

	/// Updates the draft name of the add-custom-provider form.
	pub(super) fn set_custom_provider_name(&self, value: &str) {
		batch(|| {
			self.new_custom_provider_name.set(value.to_string());
			self.custom_provider_error.set(None);
		});
	}

	/// Updates the draft base URL of the add-custom-provider form.
	pub(super) fn set_custom_provider_url(&self, value: &str) {
		batch(|| {
			self.new_custom_provider_url.set(value.to_string());
			self.custom_provider_error.set(None);
		});
	}

	/// Updates the draft API key of the add-custom-provider form.
	pub(super) fn set_custom_provider_key(&self, value: &str) {
		batch(|| {
			self.new_custom_provider_key.set(value.to_string());
			self.custom_provider_error.set(None);
		});
	}

	/// Clears the add-custom-provider form and its error.
	pub(super) fn clear_custom_provider_draft(&self) {
		batch(|| {
			self.new_custom_provider_name.set(String::new());
			self.new_custom_provider_url.set(String::new());
			self.new_custom_provider_key.set(String::new());
			self.custom_provider_error.set(None);
		});
	}

	/// Fills the custom provider add form from a template (name and base
	/// URL; the API key draft is left untouched).
	pub(super) fn apply_custom_provider_template(&self, name: &str, base_url: &str) {
		batch(|| {
			self.new_custom_provider_name.set(name.to_string());
			self.new_custom_provider_url.set(base_url.to_string());
			self.custom_provider_error.set(None);
		});
	}

	/// Registers a new custom provider from the add form and fetches its
	/// `/models` metadata when it is enabled.
	pub(super) fn add_custom_provider(&self) {
		let name = self.new_custom_provider_name.get_untracked().trim().to_string();
		if name.is_empty() {
			self.custom_provider_error
				.set(Some("独自プロバイダーの名前を入力してください。".into()));
			return;
		}
		let base_url = match custom_provider::validate_base_url(
			&self.new_custom_provider_url.get_untracked(),
		) {
			Ok(base_url) => base_url,
			Err(error) => {
				self.custom_provider_error.set(Some(error));
				return;
			}
		};
		if self
			.custom_providers
			.get_untracked()
			.iter()
			.any(|provider| provider.name.eq_ignore_ascii_case(&name))
		{
			self.custom_provider_error
				.set(Some("同じ名前の独自プロバイダーがすでにあります。".into()));
			return;
		}
		let id = {
			let mut next = self.custom_provider_seq.get() + 1;
			loop {
				let candidate = format!("custom-{next}");
				if !self
					.custom_providers
					.get_untracked()
					.iter()
					.any(|provider| provider.id == candidate)
				{
					self.custom_provider_seq.set(next);
					break candidate;
				}
				next += 1;
			}
		};
		let api_key = self.new_custom_provider_key.get_untracked().trim().to_string();
		let provider = CustomProviderConfig {
			id: id.clone(),
			name,
			base_url,
			api_key: api_key.clone(),
			enabled: true,
			models: Vec::new(),
			models_fetched_at: None,
		};
		batch(|| {
			self.custom_providers.update(|providers| providers.push(provider));
			self.custom_provider_key_drafts.update(|drafts| {
				drafts.insert(id.clone(), api_key);
			});
			self.new_custom_provider_name.set(String::new());
			self.new_custom_provider_url.set(String::new());
			self.new_custom_provider_key.set(String::new());
			self.custom_provider_error.set(None);
		});
		self.save_settings();
		self.refresh_custom_provider_models(&id);
	}

	/// Removes a custom provider, its cached metadata and any selection.
	pub(super) fn remove_custom_provider(&self, id: &str) {
		let key = custom_provider::provider_key(id);
		let was_selected = self.selected_provider.get_untracked().as_deref() == Some(key.as_str());
		batch(|| {
			self.custom_providers
				.update(|providers| providers.retain(|provider| provider.id != id));
			self.custom_provider_key_drafts.update(|drafts| {
				drafts.remove(id);
			});
			self.custom_provider_loading.update(|loading| {
				loading.remove(id);
			});
			self.custom_provider_errors.update(|errors| {
				errors.remove(id);
			});
			self.custom_provider_models_expanded.update(|expanded| {
				expanded.remove(id);
			});
			self.custom_provider_fetch_seqs.borrow_mut().remove(id);
			if was_selected {
				self.selected_provider.set(None);
				self.selected_model.set(String::new());
			}
		});
		self.save_settings();
		if was_selected {
			self.save_session();
		}
	}

	/// Updates the draft API key for an existing custom provider. The value is
	/// committed to the provider and settings on blur/Enter/refresh.
	pub(super) fn set_custom_provider_key_draft(&self, id: &str, value: &str) {
		self.custom_provider_key_drafts.update(|drafts| {
			drafts.insert(id.to_string(), value.to_string());
		});
	}

	/// The draft API key shown for a custom provider card.
	pub(super) fn custom_provider_key_draft(&self, id: &str) -> String {
		self.custom_provider_key_drafts
			.get()
			.get(id)
			.cloned()
			.unwrap_or_default()
	}

	/// Writes the draft API key into the provider config; returns whether it
	/// changed.
	fn sync_custom_provider_key_draft(&self, id: &str) -> bool {
		let draft = self
			.custom_provider_key_drafts
			.get_untracked()
			.get(id)
			.cloned()
			.unwrap_or_default()
			.trim()
			.to_string();
		let mut changed = false;
		self.custom_providers.update(|providers| {
			if let Some(provider) = providers.iter_mut().find(|provider| provider.id == id)
				&& provider.api_key != draft
			{
				provider.api_key = draft;
				changed = true;
			}
		});
		changed
	}

	/// Commits a custom provider's draft API key and refreshes its models when
	/// the key changed.
	pub(super) fn commit_custom_provider_api_key(&self, id: &str) {
		if !self.sync_custom_provider_key_draft(id) {
			return;
		}
		self.save_settings();
		if self.custom_provider_enabled_untracked(id) {
			self.refresh_custom_provider_models(id);
		}
	}

	/// Turns a custom provider on/off. Disabling the selected provider clears
	/// the selection; enabling it fetches its models.
	pub(super) fn toggle_custom_provider(&self, id: &str) {
		let _ = self.sync_custom_provider_key_draft(id);
		let Some(provider) = self.custom_provider_untracked(id) else {
			return;
		};
		let next = !provider.enabled;
		let key = provider.key();
		let was_selected = self.selected_provider.get_untracked().as_deref() == Some(key.as_str());
		batch(|| {
			self.custom_providers.update(|providers| {
				if let Some(provider) = providers.iter_mut().find(|provider| provider.id == id) {
					provider.enabled = next;
				}
			});
			if !next && was_selected {
				self.selected_provider.set(None);
				self.selected_model.set(String::new());
			}
		});
		self.save_settings();
		if !next && was_selected {
			self.save_session();
		}
		if next {
			self.refresh_custom_provider_models(id);
		}
	}

	/// Selects an enabled custom provider and its first model if needed.
	pub(super) fn select_custom_provider(&self, id: &str) {
		let Some(provider) = self.custom_provider_untracked(id) else {
			return;
		};
		if !provider.enabled {
			return;
		}
		let key = provider.key();
		let current_model = self.selected_model.get_untracked();
		let keep_model = self.selected_provider.get_untracked().as_deref() == Some(key.as_str())
			&& !current_model.trim().is_empty();
		let model = if keep_model {
			current_model
		} else {
			provider
				.models
				.first()
				.map(|model| model.id.clone())
				.unwrap_or_default()
		};
		batch(|| {
			self.selected_provider.set(Some(key));
			self.selected_model.set(model);
		});
		self.save_session();
		if provider.models.is_empty() {
			self.refresh_custom_provider_models(id);
		}
	}

	/// Fetches `/models` for `id` when it is enabled. Headless tests use a
	/// deterministic sample with pricing and context length.
	pub(super) fn refresh_custom_provider_models(&self, id: &str) {
		let Some(provider) = self.custom_provider_untracked(id) else {
			return;
		};
		if !provider.enabled {
			return;
		}
		if self.mock_available {
			let models = custom_provider::mock_models();
			batch(|| {
				self.custom_provider_loading.update(|loading| {
					loading.remove(id);
				});
				self.custom_provider_errors.update(|errors| {
					errors.remove(id);
				});
				self.custom_providers.update(|providers| {
					if let Some(provider) =
						providers.iter_mut().find(|provider| provider.id == id)
					{
						provider.models = models.clone();
						provider.models_fetched_at = Some(session::now_millis());
					}
				});
			});
			self.save_settings();
			self.ensure_custom_provider_model(id);
			return;
		}
		batch(|| {
			self.custom_provider_loading.update(|loading| {
				loading.insert(id.to_string());
			});
			self.custom_provider_errors.update(|errors| {
				errors.remove(id);
			});
		});
		let base_url = provider.base_url;
		let api_key = provider.api_key;
		let id_owned = id.to_string();
		let generation = {
			let mut seqs = self.custom_provider_fetch_seqs.borrow_mut();
			let entry = seqs.entry(id_owned.clone()).or_insert(0);
			*entry += 1;
			*entry
		};
		let (tx, rx) = tokio::sync::oneshot::channel();
		std::thread::spawn(move || {
			let result = custom_provider::fetch_models(&base_url, &api_key);
			let _ = tx.send(result);
		});
		let ctrl = self.clone();
		let owner = self.owner;
		owner.run(move || {
			spawn(async move {
				let result = rx
					.await
					.unwrap_or_else(|_| Err("モデル一覧の取得結果を受け取れませんでした".into()));
				ctrl.apply_custom_provider_models(&id_owned, generation, result);
			});
		});
	}

	fn apply_custom_provider_models(
		&self,
		id: &str,
		generation: u64,
		result: Result<Vec<custom_provider::ModelMetadata>, String>,
	) {
		if self
			.custom_provider_fetch_seqs
			.borrow()
			.get(id)
			.copied()
			!= Some(generation)
		{
			return;
		}
		let mut saved = false;
		batch(|| {
			self.custom_provider_loading.update(|loading| {
				loading.remove(id);
			});
			match result {
				Ok(models) => {
					saved = true;
					self.custom_provider_errors.update(|errors| {
						errors.remove(id);
					});
					self.custom_providers.update(|providers| {
						if let Some(provider) =
							providers.iter_mut().find(|provider| provider.id == id)
						{
							provider.models = models;
							provider.models_fetched_at = Some(session::now_millis());
						}
					});
				}
				Err(error) => {
					self.custom_provider_errors.update(|errors| {
						errors.insert(id.to_string(), error);
					});
				}
			}
		});
		if saved {
			self.save_settings();
			self.ensure_custom_provider_model(id);
		}
	}

	/// Picks the first fetched model when this custom provider is selected
	/// without a model yet.
	fn ensure_custom_provider_model(&self, id: &str) {
		let key = custom_provider::provider_key(id);
		if self.selected_provider.get_untracked().as_deref() != Some(key.as_str())
			|| !self.selected_model.get_untracked().trim().is_empty()
		{
			return;
		}
		if let Some(first) = self
			.custom_provider_untracked(id)
			.and_then(|provider| provider.models.first().map(|model| model.id.clone()))
		{
			self.selected_model.set(first);
			self.save_session();
		}
	}

	/// Switches between Action mode (tools offered) and Chat mode (no tools).
	pub(super) fn select_mode(&self, mode: AgentMode) {
		if self.mode.get_untracked() == mode {
			return;
		}
		self.mode.set(mode);
		self.save_session();
	}

	/// Switches the approval policy of the active session and saves it.
	pub(super) fn select_approval_policy(&self, policy: ApprovalPolicy) {
		if self.approval_policy.get_untracked() == policy {
			return;
		}
		self.approval_policy.set(policy);
		self.save_session();
	}

	/// Normalizes a helper model selection to a known provider key and
	/// trimmed model name (genai adapter or registered custom provider).
	fn valid_model_choice(&self, selection: Option<ModelChoice>) -> Option<ModelChoice> {
		let selection = selection?;
		let provider = if let Some(kind) = genai_provider::parse_adapter_key(&selection.provider) {
			genai_provider::adapter_key(kind)
		} else if let Some(id) = custom_provider::provider_id_from_key(&selection.provider) {
			if self
				.custom_providers
				.get_untracked()
				.iter()
				.any(|provider| provider.id == id)
			{
				custom_provider::provider_key(id)
			} else {
				return None;
			}
		} else {
			return None;
		};
		let model = selection.model.trim();
		if model.is_empty() {
			None
		} else {
			Some(ModelChoice {
				provider,
				model: model.to_string(),
			})
		}
	}

	/// Validates a model selection that can be chosen now: its provider
	/// must exist and be enabled.
	fn selectable_model_choice(&self, selection: Option<ModelChoice>) -> Option<ModelChoice> {
		let choice = self.valid_model_choice(selection)?;
		self.provider_key_enabled_untracked(&choice.provider)
			.then_some(choice)
	}

	/// Selects the mini model used for session titles (`None`: derive from
	/// the first user message) and saves the setting.
	pub(super) fn select_title_model(&self, selection: Option<ModelChoice>) {
		let selection = self.selectable_model_choice(selection);
		self.title_model.set(selection);
		self.save_settings();
	}

	/// Selects the mini model used for Auto approval risk judgement (`None`:
	/// fall back to manual approval) and saves the setting.
	pub(super) fn select_judge_model(&self, selection: Option<ModelChoice>) {
		let selection = self.selectable_model_choice(selection);
		self.judge_model.set(selection);
		self.save_settings();
	}

	/// Turns automatic context compression on/off and saves the setting.
	pub(super) fn select_auto_compact(&self, enabled: bool) {
		if self.auto_compact.get_untracked() == enabled {
			return;
		}
		self.auto_compact.set(enabled);
		self.save_settings();
	}

	/// Turns OS response notifications on/off and saves the setting.
	pub(super) fn select_notify_response(&self, enabled: bool) {
		if self.notify_response.get_untracked() == enabled {
			return;
		}
		self.notify_response.set(enabled);
		self.save_settings();
	}

	/// Whether the app runs in the terminal (TUI) idiom.
	pub(super) fn is_terminal_idiom() -> bool {
		nsh_core::element::idiom() == nsh_core::platform::Idiom::Terminal
	}

	/// The send key in effect: TUI always sends with Enter because terminals
	/// cannot reliably distinguish Ctrl+Enter.
	pub(super) fn effective_send_key(&self) -> SendKey {
		self.send_key.get().effective(Self::is_terminal_idiom())
	}

	/// Selects which key sends a chat message and saves the setting. The
	/// Ctrl+Enter choice is unavailable in the TUI.
	pub(super) fn select_send_key(&self, send_key: SendKey) {
		if Self::is_terminal_idiom() && !send_key.available_in_terminal() {
			return;
		}
		if self.send_key.get_untracked() == send_key {
			return;
		}
		self.send_key.set(send_key);
		self.save_settings();
	}

	/// Selects the appearance (system, light or dark), applies it immediately
	/// and saves the setting.
	pub(super) fn select_theme_mode(&self, theme_mode: ThemeMode) {
		if self.theme_mode.get_untracked() == theme_mode {
			return;
		}
		self.theme_mode.set(theme_mode);
		set_color_scheme(theme_appearance(theme_mode));
		self.save_settings();
	}

	/// The skills currently discovered for the active workspace (including
	/// disabled ones, for the skills settings tab).
	pub(super) fn discovered_skills(&self) -> SkillCatalog {
		let home = storage::home_dir();
		let workspace = self.workspace.get();
		SkillCatalog::discover(home.as_deref(), workspace.as_deref().map(std::path::Path::new))
	}

	/// Turns a skill on/off and saves the setting. Disabled skills are left
	/// out of the skill catalog and `read_skill`.
	pub(super) fn toggle_skill(&self, name: &str) {
		let mut disabled = self.disabled_skills.get_untracked();
		if let Some(index) = disabled.iter().position(|skill| skill == name) {
			disabled.remove(index);
		} else {
			disabled.push(name.to_string());
			disabled.sort();
			disabled.dedup();
		}
		self.disabled_skills.set(disabled);
		self.save_settings();
	}

	/// Updates the composer text and resets the slash command highlight to
	/// the first matching candidate.
	pub(super) fn set_input_text(&self, value: &str) {
		self.input_text.set(value.to_string());
		self.slash_candidate_index.set(0);
		self.mention_candidate_index.set(0);
	}

	/// Fills the composer with a slash command chosen from the candidate list.
	pub(super) fn select_slash_command(&self, command: &str) {
		self.input_text.set(command.to_string());
		self.slash_candidate_index.set(0);
		self.mention_candidate_index.set(0);
	}

	/// Moves the slash command candidate highlight by `delta`, wrapping
	/// around the matching candidates. Does nothing when none match.
	pub(super) fn move_slash_candidate(&self, delta: isize) {
		let commands = matching_slash_commands(&self.input_text.get_untracked());
		if commands.is_empty() {
			return;
		}
		let current = self
			.slash_candidate_index
			.get_untracked()
			.min(commands.len() - 1) as isize;
		let next = (current + delta).rem_euclid(commands.len() as isize) as usize;
		self.slash_candidate_index.set(next);
	}

	/// Completes the composer with the highlighted slash command candidate.
	/// Returns false when no candidates match.
	pub(super) fn accept_slash_candidate(&self) -> bool {
		let commands = matching_slash_commands(&self.input_text.get_untracked());
		let Some(index) = (!commands.is_empty())
			.then_some(self.slash_candidate_index.get_untracked().min(commands.len() - 1))
		else {
			return false;
		};
		self.select_slash_command(commands[index].name);
		true
	}

	/// The `@` mention candidates matching the mention being typed at the end
	/// of the composer (`@/...` workspace files, `@name` skills). Empty when
	/// the input does not end with an `@` mention.
	pub(super) fn mention_candidates(&self) -> Vec<MentionCandidate> {
		let input = self.input_text.get();
		let Some(query) = mentions::trailing_mention(&input) else {
			return Vec::new();
		};
		let workspace = self.workspace.get();
		let skills = SkillCatalog::discover(
			storage::home_dir().as_deref(),
			workspace.as_deref().map(std::path::Path::new),
		)
		.without(&self.disabled_skills.get());
		mention_candidates_for(query, workspace.as_deref(), &skills)
	}

	/// Moves the `@` mention candidate highlight by `delta`, wrapping around
	/// the matching candidates. Does nothing when none match.
	pub(super) fn move_mention_candidate(&self, delta: isize) {
		let candidates = self.mention_candidates();
		if candidates.is_empty() {
			return;
		}
		let current = self
			.mention_candidate_index
			.get_untracked()
			.min(candidates.len() - 1) as isize;
		let next = (current + delta).rem_euclid(candidates.len() as isize) as usize;
		self.mention_candidate_index.set(next);
	}

	/// Replaces the `@` mention being typed with `label` followed by a space
	/// and resets the candidate highlight. Returns false when no mention is
	/// being typed.
	pub(super) fn accept_mention(&self, label: &str) -> bool {
		let input = self.input_text.get_untracked();
		let Some((start, _)) = mentions::trailing_token(&input) else {
			return false;
		};
		if mentions::trailing_mention(&input).is_none() {
			return false;
		}
		let mut next = String::with_capacity(input.len() + label.len() + 1);
		next.push_str(&input[..start]);
		next.push_str(label);
		next.push(' ');
		self.set_input_text(&next);
		true
	}

	/// Replaces the `@` mention being typed with the highlighted candidate.
	/// Returns false when no candidates match.
	pub(super) fn accept_mention_candidate(&self) -> bool {
		let candidates = self.mention_candidates();
		if candidates.is_empty() {
			return false;
		}
		let index = self
			.mention_candidate_index
			.get_untracked()
			.min(candidates.len() - 1);
		self.accept_mention(&candidates[index].label())
	}

	/// Opens the system file picker and adds the chosen text files to the
	/// composer's pending attachments. Unreadable files are reported in the
	/// sidebar error while the valid ones are still attached.
	pub(super) fn pick_attachments(&self) {
		let request = FilePickRequest::new(true, MAX_PICKED_ATTACHMENTS)
			.max_size(MAX_PICKED_ATTACHMENT_BYTES);
		let ctrl = self.clone();
		let owner = self.owner;
		owner.run(move || {
			spawn(async move {
				let files = pick_files(request).await;
				if files.is_empty() {
					return;
				}
				let (added, errors) = collect_picked_attachments(files);
				if !added.is_empty() {
					ctrl.pending_attachments.update(|pending| {
						for attachment in added {
							if !pending.contains(&attachment) {
								pending.push(attachment);
							}
						}
					});
				}
				if errors.is_empty() {
					ctrl.error.set(None);
				} else {
					ctrl.error.set(Some(errors.join(" / ")));
				}
			});
		});
	}

	/// Removes one pending attachment by its index in the composer list.
	pub(super) fn remove_pending_attachment(&self, index: usize) {
		self.pending_attachments.update(|pending| {
			if index < pending.len() {
				pending.remove(index);
			}
		});
	}

	/// Resolves the `@` mentions in `input` into attachments: `@/path` reads a
	/// workspace file, `@skill-name` reads a skill's `SKILL.md` body (disabled
	/// skills are left out). Mentions that cannot be resolved are reported in
	/// the returned error list and skipped.
	fn resolve_mentions(&self, input: &str) -> (Vec<mentions::ContextAttachment>, Vec<String>) {
		let mut attachments = Vec::new();
		let mut errors = Vec::new();
		let workspace = self
			.workspace
			.get_untracked()
			.and_then(|root| Workspace::open(root).ok());
		for mention in mentions::parse_mentions(input) {
			let label = mention.label();
			match mention {
				mentions::Mention::File(path) => {
					let Some(workspace) = workspace.as_ref() else {
						errors.push(format!("{label}: ワークスペースが開かれていません"));
						continue;
					};
					match workspace.read(&path) {
						Ok(Some(content)) => {
							attachments.push(mentions::ContextAttachment::new(&label, &content))
						}
						Ok(None) => errors.push(format!("{label}: ファイルが見つかりません")),
						Err(error) => errors.push(format!("{label}: {error}")),
					}
				}
				mentions::Mention::Skill(name) => {
					let catalog = SkillCatalog::discover(
						storage::home_dir().as_deref(),
						workspace.as_ref().map(Workspace::root),
					)
					.without(&self.disabled_skills.get_untracked());
					match catalog.doc_body(&name) {
						Ok(content) => {
							attachments.push(mentions::ContextAttachment::new(&label, &content))
						}
						Err(_) => errors.push(format!("{label}: スキルが見つかりません")),
					}
				}
			}
		}
		(attachments, errors)
	}

	/// Copies one user or assistant message at `index` to the clipboard.
	pub(super) fn copy_message(&self, index: usize) {
		let messages = self.conversation.get_untracked();
		let Some(text) = messages.get(index).and_then(message_copy_text) else {
			return;
		};
		let _ = set_clipboard_text(text.to_string());
		self.show_copy_notice("コピーしました");
	}

	/// Shows a short-lived notice at the top of the screen that hides itself
	/// after a few seconds. A newer notice replaces an older one and its timer.
	pub(super) fn show_copy_notice(&self, message: &str) {
		let generation = self.copy_notice_generation.get() + 1;
		self.copy_notice_generation.set(generation);
		self.copy_notice.set(Some(message.to_string()));
		let ctrl = self.clone();
		let owner = self.owner;
		owner.run(move || {
			set_timeout(Duration::from_secs(3), move || {
				if ctrl.copy_notice_generation.get() == generation {
					ctrl.copy_notice.set(None);
				}
			});
		});
	}

	/// The current session's display title: the sidebar title when known,
	/// otherwise derived from the first user message.
	fn current_conversation_title(&self) -> String {
		if let Some(id) = self.active_session.get_untracked()
			&& let Some(title) = self
				.sessions
				.get_untracked()
				.into_iter()
				.find(|session| session.id == id)
				.map(|session| session.title)
			&& !title.trim().is_empty()
		{
			return title;
		}
		session::title_from_messages(&self.conversation.get_untracked())
	}

	/// Opens the conversation export modal prefilled with a suggested
	/// Markdown path (workspace folder or home, titled file name).
	pub(super) fn open_export_dialog(&self) {
		if self.conversation.get_untracked().is_empty() {
			return;
		}
		let title = self.current_conversation_title();
		let workspace = self.workspace.get_untracked();
		let home = storage::home_dir();
		let path = export::default_path(workspace.as_deref(), home.as_deref(), &title);
		batch(|| {
			self.export_path
				.set(display_path(&path.to_string_lossy()));
			self.export_error.set(None);
			self.export_open.set(true);
		});
	}

	/// Updates the export path draft and clears a shown error.
	pub(super) fn set_export_path(&self, value: &str) {
		batch(|| {
			self.export_path.set(value.to_string());
			self.export_error.set(None);
		});
	}

	/// Closes the export modal without writing anything.
	pub(super) fn close_export_dialog(&self) {
		batch(|| {
			self.export_open.set(false);
			self.export_path.set(String::new());
			self.export_error.set(None);
		});
	}

	/// Opens the system save dialog and fills the export path when a file is
	/// chosen. Platforms without a save dialog report the error in the modal.
	pub(super) fn pick_export_path(&self) {
		let title = self.current_conversation_title();
		let file_name = export::suggested_file_name(&title);
		let current = self.export_path.get_untracked();
		let directory = Path::new(&current)
			.parent()
			.filter(|parent| !parent.as_os_str().is_empty())
			.map(Path::to_path_buf);
		let mut dialog = SaveDialog::new()
			.title("会話をエクスポート")
			.file_name(file_name)
			.filter(FileFilter::new("Markdown", [export::EXPORT_EXTENSION]))
			.button_label("エクスポート");
		if let Some(directory) = directory {
			dialog = dialog.directory(directory);
		}
		let ctrl = self.clone();
		let owner = self.owner;
		owner.run(move || {
			spawn(async move {
				match pick_save_path(dialog).await {
					Ok(Some(path)) => {
						batch(|| {
							ctrl.export_path
								.set(display_path(&path.to_string_lossy()));
							ctrl.export_error.set(None);
						});
					}
					Ok(None) => {}
					Err(error) => {
						ctrl.export_error
							.set(Some(format!("保存先を選択できません: {error}")));
					}
				}
			});
		});
	}

	/// Writes the active conversation as Markdown to the chosen path, closes
	/// the export modal and shows a short success notice.
	pub(super) fn confirm_export(&self) {
		let raw_path = self.export_path.get_untracked().trim().to_string();
		if raw_path.is_empty() {
			self.export_error.set(Some("保存先を入力してください。".into()));
			return;
		}
		let messages = self.conversation.get_untracked();
		if messages.is_empty() {
			self.export_error
				.set(Some("エクスポートできる会話がありません。".into()));
			return;
		}
		let title = self.current_conversation_title();
		let workspace = self.workspace.get_untracked();
		let workspace_display = workspace.as_deref().map(display_path);
		let content = export::markdown(&title, workspace_display.as_deref(), &messages);
		match std::fs::write(&raw_path, content) {
			Ok(()) => {
				batch(|| {
					self.export_open.set(false);
					self.export_path.set(String::new());
					self.export_error.set(None);
				});
				self.show_copy_notice("エクスポートしました");
			}
			Err(error) => {
				self.export_error
					.set(Some(format!("エクスポートできません: {error}")));
			}
		}
	}

	/// Toggles the user's answer to the active `ask_user` question.
	pub(super) fn set_question_answer(&self, value: &str) {
		batch(|| {
			self.question_answer.set(value.to_string());
			self.question_error.set(None);
		});
	}

	/// Sends the typed answer to the waiting `ask_user` tool call and
	/// continues the turn.
	pub(super) fn answer_question(&self) {
		let Some(question) = self.pending_question.get_untracked() else {
			return;
		};
		let answer = self.question_answer.get_untracked().trim().to_string();
		if answer.is_empty() {
			self.question_error
				.set(Some("回答を入力してください。".into()));
			return;
		}
		batch(|| {
			self.conversation.update(|messages| {
				messages.push(ProviderMessage::Tool {
					call_id: question.call_id.clone(),
					content: format!("User answered:\n{answer}"),
				});
			});
			self.pending_question.set(None);
			self.question_answer.set(String::new());
			self.question_error.set(None);
			self.busy.set(true);
			self.maybe_continue_turn();
		});
		self.save_session();
	}

	/// Whether the tool-group accordion item with `key` is expanded.
	pub(super) fn tool_group_expanded(&self, key: &str) -> bool {
		self.expanded_tool_groups.get().contains(key)
	}

	/// The configured model when its provider is enabled.
	fn effective_model_choice(&self, signal: Signal<Option<ModelChoice>>) -> Option<ModelChoice> {
		let selection = self.valid_model_choice(signal.get_untracked())?;
		self.provider_key_enabled_untracked(&selection.provider)
			.then_some(selection)
	}

	fn effective_title_model(&self) -> Option<ModelChoice> {
		self.effective_model_choice(self.title_model)
	}

	fn effective_judge_model(&self) -> Option<ModelChoice> {
		self.effective_model_choice(self.judge_model)
	}

	/// Normalizes configured helper models, clearing unknown provider keys.
	fn reconcile_model_settings(&self) {
		let title = self.valid_model_choice(self.title_model.get_untracked());
		if title != self.title_model.get_untracked() {
			self.title_model.set(title);
			self.save_settings();
		}
		let judge = self.valid_model_choice(self.judge_model.get_untracked());
		if judge != self.judge_model.get_untracked() {
			self.judge_model.set(judge);
			self.save_settings();
		}
	}

	/// Saves the app-wide settings into the data directory.
	fn save_settings(&self) {
		let Some(dir) = &self.data_dir else {
			return;
		};
		let settings = AppSettings {
			schema_version: settings::SCHEMA_VERSION,
			title_model: self.title_model.get_untracked(),
			judge_model: self.judge_model.get_untracked(),
			auto_compact: self.auto_compact.get_untracked(),
			notify_response: self.notify_response.get_untracked(),
			send_key: self.send_key.get_untracked(),
			theme_mode: self.theme_mode.get_untracked(),
			provider_api_keys: self.provider_api_keys.get_untracked(),
			provider_enabled: self.provider_enabled.get_untracked(),
			disabled_skills: self.disabled_skills.get_untracked(),
			mcp_servers: self.mcp_servers.get_untracked(),
			custom_providers: self.custom_providers.get_untracked(),
		};
		if let Err(error) = settings::save(dir, &settings) {
			self.error.set(Some(error));
		}
	}

	/// Starts the task receiving MCP connection-state events from the manager.
	fn start_mcp_events(&self, mut rx: tokio::sync::mpsc::UnboundedReceiver<McpEvent>) {
		let ctrl = self.clone();
		let owner = self.owner;
		owner.run(move || {
			spawn(async move {
				while let Some(McpEvent::State { server, state }) = rx.recv().await {
					ctrl.mcp_status.update(|states| {
						states.insert(server, state);
					});
				}
			});
		});
	}

	/// Applies the configured MCP servers to the running manager.
	fn sync_mcp_servers(&self) {
		self.mcp.sync_servers(&self.mcp_servers.get_untracked());
	}

	/// Starts the task receiving finished-sub-agent events from the
	/// sub-agent manager and refreshing the UI's sub-agent list. Any
	/// `subagent` tool call waiting for that sub-agent is answered here.
	fn start_subagent_events(&self, mut rx: tokio::sync::mpsc::UnboundedReceiver<SubagentEvent>) {
		let ctrl = self.clone();
		let owner = self.owner;
		owner.run(move || {
			spawn(async move {
				while let Some(SubagentEvent::Finished) = rx.recv().await {
					ctrl.refresh_subagents();
					ctrl.answer_finished_subagent_waits();
				}
			});
		});
	}

	/// Mirrors the sub-agent manager's registry into the `subagents` signal
	/// shown in the review pane.
	fn refresh_subagents(&self) {
		self.subagents
			.set(self.subagent_manager.status(None).unwrap_or_default());
	}

	/// Whether any `subagent` tool call is waiting for a sub-agent to finish.
	fn has_pending_subagent_waits(&self) -> bool {
		!self.pending_subagent_waits.borrow().is_empty()
	}

	/// Answers `subagent` tool calls waiting for a sub-agent that has now
	/// finished: appends the result as a `Tool` message and continues the turn
	/// once nothing else is open.
	fn answer_finished_subagent_waits(&self) {
		let generation = self.generation.get();
		let mut ready: Vec<SubagentWait> = Vec::new();
		{
			let mut waits = self
				.pending_subagent_waits
				.borrow_mut();
			let mut index = 0;
			while index < waits.len() {
				let finished = self
					.subagent_manager
					.info(&waits[index].subagent_id)
					.is_none_or(|info| info.status != subagent::SubagentStatus::Running);
				if finished {
					ready.push(waits.remove(index));
				} else {
					index += 1;
				}
			}
		}
		if ready.is_empty() {
			return;
		}
		let answers: Vec<(String, String)> = ready
			.into_iter()
			.filter(|wait| wait.generation == generation)
			.filter_map(|wait| {
				self.subagent_manager
					.info(&wait.subagent_id)
					.map(|info| (wait.call_id, info.result_text()))
			})
			.collect();
		if answers.is_empty() {
			return;
		}
		batch(|| {
			self.conversation.update(|messages| {
				for (call_id, content) in answers {
					messages.push(ProviderMessage::Tool { call_id, content });
				}
			});
			self.maybe_continue_turn();
		});
		self.save_session();
	}

	/// The MCP tool specs currently offered to the model (tracks signals).
	pub(super) fn mcp_tool_specs(&self) -> Vec<McpToolSpec> {
		mcp::collect_tool_specs(&self.mcp_servers.get(), &self.mcp_status.get())
	}

	fn mcp_tool_specs_untracked(&self) -> Vec<McpToolSpec> {
		mcp::collect_tool_specs(
			&self.mcp_servers.get_untracked(),
			&self.mcp_status.get_untracked(),
		)
	}

	/// Selects the transport shown in the MCP tab's add-server form.
	pub(super) fn select_mcp_transport(&self, transport: McpDraftTransport) {
		batch(|| {
			self.new_mcp_transport.set(transport);
			self.mcp_template.set(None);
		});
	}

	/// Clears every MCP add-server draft field, template selection and error.
	fn reset_mcp_draft_fields(&self) {
		self.new_mcp_name.set(String::new());
		self.new_mcp_transport.set(McpDraftTransport::Stdio);
		self.mcp_template.set(None);
		self.new_mcp_command.set(String::new());
		self.new_mcp_args.set(String::new());
		self.new_mcp_env.set(String::new());
		self.new_mcp_url.set(String::new());
		self.new_mcp_headers.set(String::new());
		self.error.set(None);
	}

	/// Clears the MCP tab's add-server form fields.
	pub(super) fn clear_mcp_draft(&self) {
		batch(|| self.reset_mcp_draft_fields());
	}

	/// Loads an MCP template into the MCP tab's add-server form. Registered
	/// templates cannot be selected again.
	pub(super) fn apply_mcp_template(&self, template: mcp::McpTemplate) {
		if template.is_registered(&self.mcp_servers.get_untracked()) {
			return;
		}
		let transport = template.transport();
		batch(|| {
			self.new_mcp_name.set(template.name().to_string());
			match transport {
				McpTransport::Stdio { command, args, env } => {
					self.new_mcp_transport.set(McpDraftTransport::Stdio);
					self.new_mcp_command.set(command);
					self.new_mcp_args.set(args.join(" "));
					self.new_mcp_env.set(env_lines(&env));
					self.new_mcp_url.set(String::new());
					self.new_mcp_headers.set(String::new());
				}
				McpTransport::Http { url, headers } => {
					self.new_mcp_transport.set(McpDraftTransport::Http);
					self.new_mcp_url.set(url);
					self.new_mcp_headers.set(header_lines(&headers));
					self.new_mcp_command.set(String::new());
					self.new_mcp_args.set(String::new());
					self.new_mcp_env.set(String::new());
				}
			}
			self.mcp_template.set(Some(template));
			self.error.set(None);
		});
	}

	/// Adds a server from the MCP tab's form, saves settings and connects.
	pub(super) fn add_mcp_server(&self) {
		let name = self.new_mcp_name.get_untracked().trim().to_string();
		if name.is_empty() {
			self.error.set(Some("MCP サーバー名を入力してください。".into()));
			return;
		}
		if self
			.mcp_servers
			.get_untracked()
			.iter()
			.any(|server| server.name.eq_ignore_ascii_case(&name))
		{
			self.error
				.set(Some(format!("同じ名前の MCP サーバーが既にあります: {name}")));
			return;
		}
		let transport = match build_mcp_transport(
			self.new_mcp_transport.get_untracked(),
			&self.new_mcp_command.get_untracked(),
			&self.new_mcp_args.get_untracked(),
			&self.new_mcp_env.get_untracked(),
			&self.new_mcp_url.get_untracked(),
			&self.new_mcp_headers.get_untracked(),
		) {
			Ok(transport) => transport,
			Err(error) => {
				self.error.set(Some(error));
				return;
			}
		};
		if let Err(error) = mcp::validate_search_template_requirements(&transport) {
			self.error.set(Some(error));
			return;
		}
		let purpose = self
			.mcp_template
			.get_untracked()
			.map(|template| template.purpose().key().to_string());
		self.mcp_servers.update(|servers| {
			servers.push(McpServerConfig {
				name,
				enabled: true,
				purpose,
				transport,
			});
		});
		batch(|| self.reset_mcp_draft_fields());
		self.save_settings();
		self.sync_mcp_servers();
	}

	/// Opens the MCP edit modal prefilled with the server named `name`.
	pub(super) fn open_edit_mcp_server(&self, name: &str) {
		let Some(server) = self
			.mcp_servers
			.get_untracked()
			.into_iter()
			.find(|server| server.name == name)
		else {
			return;
		};
		let McpServerConfig {
			name: server_name,
			transport,
			..
		} = server;
		batch(|| {
			self.edit_mcp_target.set(Some(server_name.clone()));
			self.edit_mcp_name.set(server_name);
			match transport {
				McpTransport::Stdio { command, args, env } => {
					self.edit_mcp_transport.set(McpDraftTransport::Stdio);
					self.edit_mcp_command.set(command);
					self.edit_mcp_args.set(args.join(" "));
					self.edit_mcp_env.set(env_lines(&env));
					self.edit_mcp_url.set(String::new());
					self.edit_mcp_headers.set(String::new());
				}
				McpTransport::Http { url, headers } => {
					self.edit_mcp_transport.set(McpDraftTransport::Http);
					self.edit_mcp_url.set(url);
					self.edit_mcp_headers.set(header_lines(&headers));
					self.edit_mcp_command.set(String::new());
					self.edit_mcp_args.set(String::new());
					self.edit_mcp_env.set(String::new());
				}
			}
			self.edit_mcp_error.set(None);
		});
	}

	/// Selects the transport shown in the MCP edit modal.
	pub(super) fn select_edit_mcp_transport(&self, transport: McpDraftTransport) {
		batch(|| {
			self.edit_mcp_transport.set(transport);
			self.edit_mcp_error.set(None);
		});
	}

	/// Closes the MCP edit modal without saving.
	pub(super) fn close_edit_mcp_server(&self) {
		batch(|| {
			self.edit_mcp_target.set(None);
			self.edit_mcp_error.set(None);
		});
	}

	/// Saves the edited MCP server (preserving its position and on/off state),
	/// persists settings and reconnects.
	pub(super) fn save_edit_mcp_server(&self) {
		let Some(target) = self.edit_mcp_target.get_untracked() else {
			return;
		};
		let name = self.edit_mcp_name.get_untracked().trim().to_string();
		if name.is_empty() {
			self.edit_mcp_error
				.set(Some("MCP サーバー名を入力してください。".into()));
			return;
		}
		let duplicate = self
			.mcp_servers
			.get_untracked()
			.iter()
			.any(|server| server.name != target && server.name.eq_ignore_ascii_case(&name));
		if duplicate {
			self.edit_mcp_error
				.set(Some(format!("同じ名前の MCP サーバーが既にあります: {name}")));
			return;
		}
		let transport = match build_mcp_transport(
			self.edit_mcp_transport.get_untracked(),
			&self.edit_mcp_command.get_untracked(),
			&self.edit_mcp_args.get_untracked(),
			&self.edit_mcp_env.get_untracked(),
			&self.edit_mcp_url.get_untracked(),
			&self.edit_mcp_headers.get_untracked(),
		) {
			Ok(transport) => transport,
			Err(error) => {
				self.edit_mcp_error.set(Some(error));
				return;
			}
		};
		if let Err(error) = mcp::validate_search_template_requirements(&transport) {
			self.edit_mcp_error.set(Some(error));
			return;
		}
		let mut updated = false;
		self.mcp_servers.update(|servers| {
			if let Some(server) = servers.iter_mut().find(|server| server.name == target) {
				server.name = name;
				server.transport = transport;
				updated = true;
			}
		});
		if !updated {
			self.close_edit_mcp_server();
			return;
		}
		self.close_edit_mcp_server();
		self.save_settings();
		self.sync_mcp_servers();
	}

	/// Deletes the configured MCP server `name`, saves settings and disconnects.
	pub(super) fn remove_mcp_server(&self, name: &str) {
		let before = self.mcp_servers.get_untracked().len();
		self.mcp_servers
			.update(|servers| servers.retain(|server| server.name != name));
		if self.mcp_servers.get_untracked().len() == before {
			return;
		}
		self.save_settings();
		self.sync_mcp_servers();
	}

	/// Enables or disables the MCP server `name`, saves settings and
	/// connects or disconnects accordingly.
	pub(super) fn toggle_mcp_server(&self, name: &str) {
		let mut changed = false;
		self.mcp_servers.update(|servers| {
			if let Some(server) = servers.iter_mut().find(|server| server.name == name) {
				server.enabled = !server.enabled;
				changed = true;
			}
		});
		if !changed {
			return;
		}
		self.save_settings();
		self.sync_mcp_servers();
	}

	/// Whether the API key input identified by `id` is currently revealed.
	pub(super) fn api_key_revealed(&self, id: &str) -> bool {
		self.revealed_api_keys.get().contains(id)
	}

	/// Toggles mask/reveal for the API key input identified by `id`.
	pub(super) fn toggle_api_key_visibility(&self, id: &str) {
		self.revealed_api_keys.update(|visible| {
			if !visible.remove(id) {
				visible.insert(id.to_string());
			}
		});
	}

	/// Opens the settings dialog on its first tab (全般).
	pub(super) fn open_settings(&self) {
		batch(|| {
			self.settings_tab.set(SettingsTab::General);
			self.show_settings.set(true);
			self.provider_tab.set(ProviderTab::Genai);
			self.provider_search.set(String::new());
			self.custom_provider_models_expanded.set(BTreeSet::new());
			self.revealed_api_keys.set(BTreeSet::new());
			self.mcp_search.set(String::new());
			self.mcp_templates_expanded.set(BTreeSet::new());
			self.reset_mcp_draft_fields();
			self.edit_mcp_target.set(None);
			self.edit_mcp_error.set(None);
		});
	}

	/// Closes the settings dialog.
	pub(super) fn close_settings(&self) {
		batch(|| {
			self.show_settings.set(false);
			self.revealed_api_keys.set(BTreeSet::new());
			self.edit_mcp_target.set(None);
			self.edit_mcp_error.set(None);
			self.error.set(None);
		});
	}

	/// Appends a new user system prompt segment (title + content) and saves it.
	pub(super) fn add_prompt_segment(&self) {
		let Some(segment) = system_prompt::new_segment(
			&self.new_prompt_segment_title.get_untracked(),
			&self.new_prompt_segment_content.get_untracked(),
		) else {
			return;
		};
		batch(|| {
			self.prompt_settings
				.update(|settings| settings.segments.push(segment));
			self.new_prompt_segment_title.set(String::new());
			self.new_prompt_segment_content.set(String::new());
		});
		self.save_system_prompt();
	}

	/// Removes the user system prompt segment at `index` and saves it.
	pub(super) fn remove_prompt_segment(&self, index: usize) {
		let mut settings = self.prompt_settings.get_untracked();
		if index >= settings.segments.len() {
			return;
		}
		settings.segments.remove(index);
		self.prompt_settings.set(settings);
		self.save_system_prompt();
	}

	/// Toggles the user system prompt segment at `index` on/off and saves it.
	pub(super) fn toggle_prompt_segment(&self, index: usize) {
		self.prompt_settings.update(|settings| {
			if let Some(segment) = settings.segments.get_mut(index) {
				segment.enabled = !segment.enabled;
			}
		});
		self.save_system_prompt();
	}

	/// Toggles the built-in system prompt segment with `id` on/off and saves it.
	pub(super) fn toggle_default_prompt_segment(&self, id: &str) {
		self.prompt_settings
			.update(|settings| settings.toggle_default(id));
		self.save_system_prompt();
	}

	/// Saves the system prompt settings into the app's data directory.
	fn save_system_prompt(&self) {
		let Some(dir) = &self.data_dir else {
			return;
		};
		if let Err(error) = system_prompt::save(dir, &self.prompt_settings.get_untracked()) {
			self.error.set(Some(error));
		}
	}

	/// Resolves a provider key (genai or `custom:<id>`) and model into a
	/// one-shot completion target, checking that the provider is enabled.
	fn make_completion_target(
		&self,
		provider_key: &str,
		model: &str,
	) -> Result<CompletionTarget, String> {
		if let Some(id) = custom_provider::provider_id_from_key(provider_key) {
			let provider = self
				.custom_provider_untracked(id)
				.ok_or_else(|| format!("プロバイダが見つかりません: {provider_key}"))?;
			if !provider.enabled {
				return Err(format!("プロバイダはオフになっています: {}", provider.name));
			}
			let model = model.trim();
			if model.is_empty() {
				return Err("モデルが選択されていません。".into());
			}
			return Ok(CompletionTarget {
				provider_key: custom_provider::provider_key(id),
				model: model.to_string(),
				api_keys: self.provider_api_keys.get_untracked(),
				custom_endpoint: Some(CustomEndpoint {
					base_url: provider.base_url,
					api_key: provider.api_key,
				}),
			});
		}
		let kind = genai_provider::parse_adapter_key(provider_key)
			.ok_or_else(|| format!("プロバイダが見つかりません: {provider_key}"))?;
		if !self.provider_enabled_untracked(kind) {
			return Err(format!("プロバイダはオフになっています: {}", kind.as_str()));
		}
		let model = model.trim();
		if model.is_empty() {
			return Err("モデルが選択されていません。".into());
		}
		Ok(CompletionTarget {
			provider_key: genai_provider::adapter_key(kind),
			model: model.to_string(),
			api_keys: self.provider_api_keys.get_untracked(),
			custom_endpoint: None,
		})
	}

	/// The selected provider/model as a one-shot helper target (`None`: the
	/// headless-test Mock).
	fn active_helper_target(&self) -> Result<Option<CompletionTarget>, String> {
		match self.selected_provider.get_untracked() {
			None if self.mock_available => Ok(None),
			None => Err(
				"プロバイダが選択されていません。設定の「プロバイダー」タブでプロバイダをオンにして API キーを設定するか、環境変数を設定してください。"
					.into(),
			),
			Some(key) => {
				let model = self.selected_model.get_untracked();
				self.make_completion_target(&key, &model).map(Some)
			}
		}
	}

	/// Builds the provider of the current selection. The workspace's
	/// `AGENTS.md` and the user/workspace skill catalog are read here, before
	/// each turn, and passed to the model. The built-in Mock provider is only
	/// available in headless tests.
	fn active_provider(&self) -> Result<Box<dyn AgentProvider>, String> {
		self.build_provider(ToolScope::All)
	}

	/// Builds the provider for a read-only sub-agent turn: the same model,
	/// keys and prompts, but only the read-only tools are offered (and no MCP
	/// tools).
	fn subagent_provider(&self) -> Result<Box<dyn AgentProvider>, String> {
		self.build_provider(ToolScope::ReadOnly)
	}

	fn build_provider(&self, tool_scope: ToolScope) -> Result<Box<dyn AgentProvider>, String> {
		let mode = self.mode.get_untracked();
		match self.selected_provider.get_untracked() {
			None if self.mock_available => {
				Ok(Box::new(agent::mock::MockProvider::new(mode).with_scope(tool_scope)))
			}
			None => Err(
				"プロバイダが選択されていません。設定の「プロバイダー」タブでプロバイダをオンにして API キーを設定するか、環境変数を設定してください。"
					.into(),
			),
			Some(key) => {
				let model = self.selected_model.get_untracked().trim().to_string();
				if model.is_empty() {
					return Err("モデルが選択されていません。".into());
				}
				let workspace = self
					.workspace
					.get_untracked()
					.and_then(|root| Workspace::open(&root).ok());
				let agents_md = workspace
					.as_ref()
					.and_then(Workspace::agents_md)
					.map(|text| truncate(&text, 20_000));
				let home = storage::home_dir();
				let disabled_skills = self.disabled_skills.get_untracked();
				let skills = SkillCatalog::discover(
					home.as_deref(),
					workspace.as_ref().map(Workspace::root),
				)
				.without(&disabled_skills);
				let skills_catalog = skills.prompt_section();
				let (kind, custom_endpoint) =
					if let Some(id) = custom_provider::provider_id_from_key(&key) {
						let provider = self
							.custom_provider_untracked(id)
							.ok_or_else(|| format!("プロバイダが見つかりません: {key}"))?;
						if !provider.enabled {
							return Err(format!(
								"プロバイダはオフになっています: {}",
								provider.name
							));
						}
						(
							AdapterKind::OpenAI,
							Some(CustomEndpoint {
								base_url: provider.base_url,
								api_key: provider.api_key,
							}),
						)
					} else {
						let kind = genai_provider::parse_adapter_key(&key)
							.ok_or_else(|| format!("プロバイダが見つかりません: {key}"))?;
						if !self.provider_enabled_untracked(kind) {
							return Err(format!(
								"プロバイダはオフになっています: {}",
								kind.as_str()
							));
						}
						(kind, None)
					};
				let config = ProviderConfig {
					kind,
					model,
					api_keys: self.provider_api_keys.get_untracked(),
					agents_md,
					skills_catalog,
					prompt_settings: self.prompt_settings.get_untracked(),
					mode,
					mcp_tools: self.mcp_tool_specs_untracked(),
					tool_scope,
					custom_endpoint,
				};
				Ok(Box::new(agent::genai_provider::GenaiProvider::new(config)))
			}
		}
	}

	/// Estimated token count of the system prompt for `settings` and
	/// `workspace_root`: active segments, `AGENTS.md`, the skill catalog and
	/// the tool definitions. Used by the review pane's context estimate.
	pub(super) fn system_prompt_tokens(
		&self,
		workspace_root: Option<&str>,
		settings: &system_prompt::PromptSettings,
		mode: AgentMode,
	) -> usize {
		let workspace = workspace_root.and_then(|root| Workspace::open(root).ok());
		let agents_md = workspace
			.as_ref()
			.and_then(Workspace::agents_md)
			.map(|text| truncate(&text, 20_000));
		let home = storage::home_dir();
		let disabled_skills = self.disabled_skills.get();
		let skills = SkillCatalog::discover(
			home.as_deref(),
			workspace.as_ref().map(Workspace::root),
		)
		.without(&disabled_skills);
		let skills_catalog = skills.prompt_section();
		let mcp_tools = agent::mcp_tool_specs(&self.mcp_tool_specs());
		context::system_tokens_with_tools(
			settings,
			agents_md.as_deref(),
			skills_catalog.as_deref(),
			mode,
			&mcp_tools,
		)
	}

	/// The selected model's maximum context window in tokens. Only custom
	/// providers expose this metadata; genai providers, missing models and
	/// models without a fetched context length disable the context display.
	pub(super) fn context_limit_tokens(&self) -> Option<usize> {
		context_limit_for(
			&self.custom_providers.get(),
			self.selected_provider.get().as_deref(),
			&self.selected_model.get(),
		)
	}

	/// Estimated tokens of the system prompt and the active conversation.
	fn context_used_tokens(&self) -> usize {
		let workspace = self.workspace.get_untracked();
		let settings = self.prompt_settings.get_untracked();
		let mode = self.mode.get_untracked();
		let system_tokens = self.system_prompt_tokens(workspace.as_deref(), &settings, mode);
		system_tokens.saturating_add(context::messages_tokens(&self.conversation.get_untracked()))
	}

	/// Compresses older conversation messages into a summary, keeping the
	/// most recent messages. Only idle turns with older messages compress.
	pub(super) fn compact_context(&self) {
		if self.compacting.get_untracked() {
			return;
		}
		if self.busy.get_untracked() {
			self.error
				.set(Some("応答中はコンテキストを圧縮できません。".into()));
			return;
		}
		if let Err(error) = self.start_compaction() {
			self.error.set(Some(error));
		}
	}

	/// Starts automatic compression after a turn ends when enabled and the
	/// estimated context usage has reached the threshold.
	fn maybe_auto_compact(&self) {
		if !self.auto_compact.get_untracked()
			|| self.busy.get_untracked()
			|| self.compacting.get_untracked()
		{
			return;
		}
		let Some(limit) = self.context_limit_tokens() else {
			return;
		};
		let used = self.context_used_tokens();
		if !context::should_auto_compact(used, limit) {
			return;
		}
		if !compact::can_compress(&self.conversation.get_untracked()) {
			return;
		}
		if let Err(error) = self.start_compaction() {
			self.error.set(Some(error));
		}
	}

	/// Shows an OS notification via `nsh`'s Notifications when the response
	/// notification setting is on and a terminal is not in use. Permission is
	/// requested when needed.
	fn notify_user(&self, id: String, body: String) {
		if !self.notify_response.get_untracked() || Self::is_terminal_idiom() {
			return;
		}
		let notification = Notification::new(id, "fhrk-78/harness", body);
		let owner = self.owner;
		owner.run(move || {
			spawn(async move {
				let permission = notification_permission().await;
				let permission = if permission == NotificationPermission::Default {
					request_notification_permission().await
				} else {
					permission
				};
				if permission == NotificationPermission::Granted {
					let _ = show_notification(notification).await;
				}
			});
		});
	}

	fn session_notification_id(&self, prefix: &str) -> String {
		format!(
			"{prefix}-{}",
			self.active_session
				.get_untracked()
				.unwrap_or_else(|| "current".to_string())
		)
	}

	/// Shows an OS notification with the latest agent response after a
	/// completed response when enabled.
	fn maybe_notify_response(&self) {
		if !self.notify_response.get_untracked() || Self::is_terminal_idiom() {
			return;
		}
		let session_title = self.current_conversation_title();
		let preview = notification_preview(&self.conversation.get_untracked());
		let body = notification_body(&session_title, preview, "応答が完了しました");
		self.notify_user(self.session_notification_id("response"), body);
	}

	/// Shows an OS notification when the agent asks the user a clarifying
	/// question (`ask_user`) and notifications are enabled.
	fn maybe_notify_question(&self, questions: &[String]) {
		if !self.notify_response.get_untracked() || Self::is_terminal_idiom() {
			return;
		}
		let session_title = self.current_conversation_title();
		let preview = collapse_preview(&questions.join(" / "), 120);
		let body = notification_body(&session_title, preview, "質問があります");
		self.notify_user(self.session_notification_id("question"), body);
	}

	/// Summarizes the older prefix of the conversation in the background
	/// and replaces it with a `Summary` message on success.
	fn start_compaction(&self) -> Result<(), String> {
		if !compact::can_compress(&self.conversation.get_untracked()) {
			return Err("圧縮できる会話がありません。".into());
		}
		let target = self.active_helper_target()?;
		let messages = self.conversation.get_untracked();
		let generation = self.generation.get() + 1;
		self.generation.set(generation);
		if let Some(flag) = self.cancel.borrow_mut().take() {
			flag.store(true, Ordering::SeqCst);
		}
		batch(|| {
			self.compacting.set(true);
			self.busy.set(true);
			self.error.set(None);
		});
		let (tx, rx) = tokio::sync::oneshot::channel();
		std::thread::spawn(move || {
			let result = match target {
				None => Ok(compact::MOCK_SUMMARY.to_string()),
				Some(target) => compact::summarize(&target, &messages),
			};
			let _ = tx.send(result);
		});
		let ctrl = self.clone();
		let owner = self.owner;
		owner.run(move || {
			spawn(async move {
				let result = rx
					.await
					.unwrap_or_else(|_| Err("要約の結果を受け取れませんでした".into()));
				if ctrl.generation.get() != generation {
					return;
				}
				match result {
					Ok(summary) => {
						let messages = ctrl.conversation.get_untracked();
						let compacted = compact::compacted_messages(&messages, &summary);
						batch(|| {
							ctrl.conversation.set(compacted);
							ctrl.expanded_tool_groups.set(BTreeSet::new());
							ctrl.compacting.set(false);
							ctrl.busy.set(false);
							ctrl.error.set(None);
						});
						ctrl.save_session();
					}
					Err(error) => {
						batch(|| {
							ctrl.compacting.set(false);
							ctrl.busy.set(false);
							ctrl.error.set(Some(format!(
								"コンテキストの圧縮に失敗しました: {error}"
							)));
						});
					}
				}
			});
		});
		Ok(())
	}

	/// Cancels the in-flight worker (if any) and ignores its late events.
	fn cancel_active(&self) {
		if let Some(flag) = self.cancel.borrow_mut().take() {
			flag.store(true, Ordering::SeqCst);
		}
		self.compacting.set(false);
		self.generation.set(self.generation.get() + 1);
		self.subagent_manager.cancel_all();
		self.refresh_subagents();
	}

	/// Opens the folder typed in the workspace input: selects the session
	/// already linked to that folder (if any) or creates a new one.
	pub(super) fn open_workspace(&self) {
		let raw = self.workspace_input.get_untracked();
		match Workspace::open(raw.trim()) {
			Ok(workspace) => {
				self.cancel_active();
				// Keep the current session's state before switching.
				self.save_session();
				let root = workspace.root().to_string_lossy().into_owned();
				let existing = self
					.find_session_slot(|session| {
						session
							.workspace
							.as_deref()
							.is_some_and(|ws| same_workspace(ws, &root))
					})
					.and_then(|index| self.store.borrow().get(index).cloned());
				if let Some(session) = existing {
					self.show_session(&session);
				} else {
					let session = self.new_session_data(Some(root));
					self.store.borrow_mut().insert(0, session.clone());
					self.show_session(&session);
				}
				self.save_session();
			}
			Err(error) => self.error.set(Some(error)),
		}
	}

	/// Selects a session from the sidebar: restores its workspace, provider,
	/// conversation and proposals.
	pub(super) fn select_session(&self, id: &str) {
		if self.active_session.get_untracked().as_deref() == Some(id) {
			return;
		}
		let target = self
			.store
			.borrow()
			.iter()
			.find(|session| session.id == id)
			.cloned();
		let Some(target) = target else {
			return;
		};
		if let Some(workspace) = target.workspace.as_deref() {
			if !std::path::Path::new(workspace).is_dir() {
				self.error.set(Some(format!(
					"セッションのワークスペースが見つかりません: {}",
					display_path(workspace)
				)));
				return;
			}
		}
		self.cancel_active();
		self.save_session();
		self.show_session(&target);
		self.save_session();
	}

	/// Asks for confirmation before deleting session `id`.
	pub(super) fn ask_delete_session(&self, id: &str) {
		let Some(meta) = self
			.sessions
			.get_untracked()
			.into_iter()
			.find(|session| session.id == id)
		else {
			return;
		};
		batch(|| {
			self.session_delete.set(Some(meta));
			self.error.set(None);
		});
	}

	/// Closes the session delete confirmation without deleting anything.
	pub(super) fn cancel_delete_session(&self) {
		self.session_delete.set(None);
	}

	/// Deletes the session awaiting confirmation. If it was the active
	/// session, switches to a remaining session (or clears the workspace when
	/// none are left).
	pub(super) fn confirm_delete_session(&self) {
		let Some(meta) = self.session_delete.get_untracked() else {
			return;
		};
		let id = meta.id;
		let deleting_active = self.active_session.get_untracked().as_deref() == Some(id.as_str());
		if deleting_active {
			self.cancel_active();
		}
		let mut removed_index = None;
		{
			let mut store = self.store.borrow_mut();
			if let Some(index) = store.iter().position(|session| session.id == id) {
				store.remove(index);
				removed_index = Some(index);
			}
		}
		self.session_delete.set(None);
		let mut delete_error = None;
		if let Some(dir) = &self.data_dir {
			if let Err(error) = session::delete_one(dir, &id) {
				delete_error = Some(error);
			}
		}
		if !deleting_active {
			if let Some(error) = delete_error {
				self.error.set(Some(error));
			}
			self.save_session();
			return;
		}
		let next = {
			let store = self.store.borrow();
			if store.is_empty() {
				None
			} else {
				let start = removed_index.unwrap_or(0).min(store.len() - 1);
				let mut order: Vec<usize> = (0..store.len()).collect();
				order.sort_by_key(|&index| index.abs_diff(start));
				order
					.into_iter()
					.find(|&index| {
						store[index].workspace.as_deref().is_none_or(|path| {
							std::path::Path::new(path).is_dir()
						})
					})
					.map(|index| store[index].clone())
			}
		};
		if let Some(session) = next {
			self.show_session(&session);
		} else {
			batch(|| {
				self.active_session.set(None);
				self.workspace.set(None);
				self.workspace_input.set(String::new());
				self.conversation.set(Vec::new());
				self.expanded_tool_groups.set(BTreeSet::new());
				self.pending_attachments.set(Vec::new());
				self.proposals.set(Vec::new());
				self.pending_question.set(None);
				self.question_answer.set(String::new());
				self.question_error.set(None);
				self.input_text.set(String::new());
				self.busy.set(false);
				self.error.set(None);
			});
		}
		if let Some(error) = delete_error {
			self.error.set(Some(error));
		}
		self.save_session();
	}

	/// Applies a command's outcome to a session the user switched away from
	/// while the command was running: updates its stored state and files
	/// without touching the currently active signals.
	fn apply_stored_command_result(
		&self,
		session_id: &str,
		id: u64,
		status: ProposalStatus,
		call_id: &str,
		content: &str,
	) {
		let mut store = self.store.borrow_mut();
		let Some(session) = store.iter_mut().find(|session| session.id == session_id) else {
			return;
		};
		if let Some(proposal) = session.proposals.iter_mut().find(|p| p.id == id) {
			proposal.status = status;
		}
		session.conversation.push(ProviderMessage::Tool {
			call_id: call_id.to_string(),
			content: content.to_string(),
		});
		session.updated_at = session::now_millis();
		let mut save_error = None;
		if let Some(dir) = &self.data_dir {
			if let Err(error) = session::save_one(dir, session) {
				save_error = Some(error);
			}
			if let Err(error) =
				session::save_index(dir, self.active_session.get_untracked().as_deref(), &store)
			{
				save_error.get_or_insert(error);
			}
		}
		drop(store);
		if let Some(error) = save_error {
			self.error.set(Some(error));
		}
	}

	/// Starts a new empty session for the open workspace (a no-op when the
	/// active session is still empty).
	pub(super) fn new_conversation(&self) {
		self.cancel_active();
		self.save_session();
		let workspace = self.workspace.get_untracked();
		let active_empty = self.active_session.get_untracked().is_some_and(|id| {
			self.store
				.borrow()
				.iter()
				.find(|session| session.id == id)
				.is_some_and(|session| {
					session.conversation.is_empty() && session.proposals.is_empty()
				})
		});
		if active_empty {
			batch(|| {
				self.busy.set(false);
				self.error.set(None);
			});
			return;
		}
		let session = self.new_session_data(workspace);
		self.store.borrow_mut().insert(0, session.clone());
		self.show_session(&session);
		self.save_session();
	}

	/// Sends the composer's text as a user message. Slash commands in the
	/// input are handled locally instead: `/exit` quits the app and
	/// `/compact` compresses older conversation messages.
	pub(super) fn send(&self) {
		let text = self.input_text.get_untracked().trim().to_string();
		let pending_attachments = self.pending_attachments.get_untracked();
		if text.is_empty() && pending_attachments.is_empty() {
			return;
		}
		// Slash commands apply only to plain text; a message carrying file
		// attachments is sent normally even if its text starts with `/`.
		if pending_attachments.is_empty() {
			if text == "/exit" {
				nsh_core::element::desktop::quit();
				self.input_text.set(String::new());
				return;
			}
			if text == "/compact" {
				self.input_text.set(String::new());
				self.compact_context();
				return;
			}
		}
		if self.busy.get_untracked() {
			return;
		}
		if self.workspace.get_untracked().is_none() {
			self.error
				.set(Some("先にワークスペースを開いてください。".into()));
			return;
		}
		self.input_text.set(String::new());
		self.pending_attachments.set(Vec::new());
		self.error.set(None);
		let first_user_message = !self
			.conversation
			.get_untracked()
			.iter()
			.any(|message| matches!(message, ProviderMessage::User { .. }));
		if self.active_session.get_untracked().is_none() {
			let session = self.new_session_data(self.workspace.get_untracked());
			self.active_session.set(Some(session.id.clone()));
			self.store.borrow_mut().insert(0, session);
		}
		let user_text = text.clone();
		let title_source = if user_text.trim().is_empty() {
			pending_attachments
				.first()
				.map(|attachment| attachment.label.clone())
				.unwrap_or_default()
		} else {
			user_text.clone()
		};
		let (mention_attachments, mention_errors) = self.resolve_mentions(&text);
		let mut attachments = pending_attachments;
		attachments.extend(mention_attachments);
		self.conversation
			.update(|messages| messages.push(ProviderMessage::User {
				content: text,
				attachments,
			}));
		let messages = self.conversation.get_untracked();
		self.start_turn(messages);
		if !mention_errors.is_empty() && self.error.get_untracked().is_none() {
			self.error.set(Some(mention_errors.join(" / ")));
		}
		self.save_session();
		if first_user_message {
			self.request_session_title(title_source);
		}
	}

	/// Starts a background mini-model request for a session title. The
	/// result updates the stored session by id (even if the user switched
	/// sessions meanwhile); failures leave the fallback title in place.
	fn request_session_title(&self, user_text: String) {
		let Some(selection) = self.effective_title_model() else {
			return;
		};
		let Ok(target) = self.make_completion_target(&selection.provider, &selection.model) else {
			return;
		};
		let Some(session_id) = self.active_session.get_untracked() else {
			return;
		};
		let (tx, rx) = tokio::sync::oneshot::channel();
		std::thread::spawn(move || {
			let result = title::generate_title(&target, &user_text);
			let _ = tx.send(result);
		});
		let ctrl = self.clone();
		let owner = self.owner;
		owner.run(move || {
			spawn(async move {
				if let Ok(Ok(generated)) = rx.await {
					ctrl.apply_generated_title(&session_id, generated);
				}
			});
		});
	}

	/// Replaces a session's fallback title with the mini model's title and
	/// persists the sidebar/session file.
	fn apply_generated_title(&self, session_id: &str, title: String) {
		let mut store = self.store.borrow_mut();
		let Some(index) = store.iter().position(|session| session.id == session_id) else {
			return;
		};
		{
			let session = &mut store[index];
			let fallback = session::title_from_messages(&session.conversation);
			if session.title != session::DEFAULT_TITLE && session.title != fallback {
				return;
			}
			session.title = title;
			session.updated_at = session::now_millis();
		}
		let metas: Vec<SessionMeta> = store.iter().map(SessionData::meta).collect();
		let active = self.active_session.get_untracked();
		let mut save_error = None;
		if let Some(dir) = &self.data_dir {
			if let Err(error) = session::save_one(dir, &store[index]) {
				save_error = Some(error);
			}
			if let Err(error) = session::save_index(dir, active.as_deref(), &store) {
				save_error.get_or_insert(error);
			}
		}
		drop(store);
		if let Some(error) = save_error {
			self.error.set(Some(error));
		}
		self.sessions.set(metas);
	}

	/// Stops the current turn. Pending proposals are rejected without being
	/// applied, and their tool calls are answered so the conversation stays
	/// valid for the next message.
	pub(super) fn stop(&self) {
		if let Some(flag) = self.command_cancel.borrow().as_ref() {
			flag.store(true, Ordering::SeqCst);
		}
		self.cancel_active();
		let proposals = self.proposals.get_untracked();
		let pending: Vec<ChangeProposal> = proposals
			.iter()
			.filter(|p| p.status == ProposalStatus::Pending)
			.cloned()
			.collect();
		// A command already running keeps the turn alive until it finishes.
		let running = proposals
			.iter()
			.any(|p| p.status == ProposalStatus::Running);
		// `subagent` tool calls waiting for a sub-agent that was just cancelled
		// are answered so the conversation stays valid.
		let waited: Vec<SubagentWait> = std::mem::take(&mut *self.pending_subagent_waits.borrow_mut());
		let question = self.pending_question.get_untracked();
		batch(|| {
			if !pending.is_empty() {
				self.proposals.update(|list| {
					for proposal in list.iter_mut() {
						if proposal.status == ProposalStatus::Pending {
							proposal.status = ProposalStatus::Rejected;
						}
					}
				});
				self.conversation.update(|messages| {
					for proposal in &pending {
						let cancelled = match &proposal.kind {
							ProposalKind::File { .. } => {
								"Cancelled by the user before approval. The file was not changed."
							}
							ProposalKind::Command { .. } => {
								"Cancelled by the user before approval. The command was not run."
							}
							ProposalKind::McpCall { .. } => {
								"Cancelled by the user before approval. The MCP tool was not run."
							}
						};
						messages.push(ProviderMessage::Tool {
							call_id: proposal.call_id.clone(),
							content: cancelled.into(),
						});
					}
				});
			}
			if !waited.is_empty() {
				self.conversation.update(|messages| {
					for wait in &waited {
						messages.push(ProviderMessage::Tool {
							call_id: wait.call_id.clone(),
							content: "Cancelled by the user. The sub-agent was stopped.".into(),
						});
					}
				});
			}
			if let Some(question) = &question {
				self.conversation.update(|messages| {
					messages.push(ProviderMessage::Tool {
						call_id: question.call_id.clone(),
						content: "Cancelled by the user. The question was not answered.".into(),
					});
				});
			}
			self.pending_question.set(None);
			self.question_answer.set(String::new());
			self.question_error.set(None);
			self.busy.set(running);
		});
		self.save_session();
	}

	/// Streams one provider turn and applies its events to the signals.
	fn start_turn(&self, messages: Vec<ProviderMessage>) {
		let provider = match self.active_provider() {
			Ok(provider) => provider,
			Err(error) => {
				self.error.set(Some(error));
				self.busy.set(false);
				self.save_session();
				return;
			}
		};
		if let Some(flag) = self.cancel.borrow_mut().take() {
			flag.store(true, Ordering::SeqCst);
		}
		let generation = self.generation.get() + 1;
		self.generation.set(generation);
		let cancel = Arc::new(AtomicBool::new(false));
		*self.cancel.borrow_mut() = Some(cancel.clone());
		let cancel_watch = cancel.clone();
		let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
		std::thread::spawn(move || provider.stream_turn(&messages, cancel, tx));
		self.busy.set(true);
		self.error.set(None);

		let ctrl = self.clone();
		let owner = self.owner;
		owner.run(move || {
			spawn(async move {
				let mut assistant_open = false;
				loop {
					let event = tokio::select! {
						event = rx.recv() => event,
						_ = wait_until_cancelled(&cancel_watch) => return,
						_ = tokio::time::sleep(Duration::from_secs(300)) => {
							cancel_watch.store(true, Ordering::SeqCst);
							ctrl.error.set(Some("応答がタイムアウトしました (300秒)".into()));
							ctrl.busy.set(false);
							ctrl.cancel.borrow_mut().take();
							ctrl.save_session();
							return;
						}
					};
					let Some(event) = event else {
						break;
					};
					if ctrl.generation.get() != generation {
						return;
					}
					match event {
						ProviderEvent::TextDelta(delta) => {
							ctrl.error.set(None);
							ctrl.conversation.update(|messages| {
								if !assistant_open {
									messages.push(ProviderMessage::Assistant {
										content: String::new(),
										tool_calls: Vec::new(),
									});
									assistant_open = true;
								}
								if let Some(ProviderMessage::Assistant { content, .. }) =
									messages.last_mut()
								{
									content.push_str(&delta);
								}
							});
						}
						ProviderEvent::ToolCalls(calls) => {
							if ctrl.mode.get_untracked() != AgentMode::Action {
								ctrl.error
									.set(Some("Chat モードではツールを利用できません。".into()));
								ctrl.busy.set(false);
								ctrl.cancel.borrow_mut().take();
								ctrl.save_session();
								return;
							}
							ctrl.conversation.update(|messages| {
								if !assistant_open {
									messages.push(ProviderMessage::Assistant {
										content: String::new(),
										tool_calls: Vec::new(),
									});
									assistant_open = true;
								}
								if let Some(ProviderMessage::Assistant { tool_calls, .. }) =
									messages.last_mut()
								{
									tool_calls.extend(calls.clone());
								}
							});
							ctrl.handle_tool_calls(calls).await;
							ctrl.save_session();
							return;
						}
						ProviderEvent::Done => {
							ctrl.busy.set(false);
							ctrl.cancel.borrow_mut().take();
							ctrl.save_session();
							ctrl.maybe_notify_response();
							ctrl.maybe_auto_compact();
							return;
						}
						ProviderEvent::Error(message) => {
							ctrl.error.set(Some(message));
							ctrl.busy.set(false);
							ctrl.cancel.borrow_mut().take();
							ctrl.save_session();
							return;
						}
					}
				}
				if ctrl.generation.get() == generation
					&& ctrl.busy.get_untracked()
					&& !ctrl.has_pending_subagent_waits()
					&& !ctrl
						.proposals
						.get_untracked()
						.iter()
						.any(|p| p.status == ProposalStatus::Pending)
				{
					ctrl.busy.set(false);
					ctrl.save_session();
					ctrl.maybe_notify_response();
					ctrl.maybe_auto_compact();
				}
			});
		});
	}

	/// Handles the `subagent` tool: starts a background read-only sub-agent
	/// (`run`) or reports, waits for, cancels or lists sub-agents.
	///
	/// Returns the tool result text, or `None` when the call is `action=wait`
	/// on a still-running sub-agent: the call is recorded in
	/// `pending_subagent_waits` and answered when the sub-agent finishes.
	fn run_subagent_tool(&self, call_id: &str, arg: &dyn Fn(&str) -> Option<String>) -> Option<String> {
		let action = arg("action").unwrap_or_default();
		let action = action.trim();
		Some(match action {
			"run" => {
				let Some(prompt) = arg("prompt").filter(|prompt| !prompt.trim().is_empty()) else {
					return Some("Error: prompt が必要です".into());
				};
				let Some(root) = self.workspace.get_untracked() else {
					return Some("Error: ワークスペースが開かれていません".into());
				};
				let provider = match self.subagent_provider() {
					Ok(provider) => provider,
					Err(error) => return Some(format!("Error: {error}")),
				};
				let home = storage::home_dir();
				let skills = SkillCatalog::discover(home.as_deref(), Some(std::path::Path::new(&root)))
					.without(&self.disabled_skills.get_untracked());
				let id = self.subagent_manager.start(
					arg("name"),
					prompt,
					PathBuf::from(root),
					skills,
					provider,
				);
				self.refresh_subagents();
				format!(
					"Started sub-agent {id}. Use action=status or action=wait with id={id} to collect its result."
				)
			}
			"status" | "wait" => {
				let id = arg("id");
				let Some(id) = id.as_deref().filter(|id| !id.trim().is_empty()) else {
					return Some(self.describe_subagents());
				};
				let Some(info) = self.subagent_manager.info(id) else {
					return Some(format!("Error: サブエージェントが見つかりません: {id}"));
				};
				if action == "wait" && info.status == subagent::SubagentStatus::Running {
					self.pending_subagent_waits.borrow_mut().push(SubagentWait {
						call_id: call_id.to_string(),
						subagent_id: id.to_string(),
						generation: self.generation.get(),
					});
					return None;
				}
				if action == "wait" {
					info.result_text()
				} else {
					info.describe()
				}
			}
			"cancel" => {
				let Some(id) = arg("id").filter(|id| !id.trim().is_empty()) else {
					return Some("Error: id が必要です".into());
				};
				match self.subagent_manager.cancel(&id) {
					Ok(()) => format!("Sub-agent {id} に停止を要求しました。"),
					Err(error) => format!("Error: {error}"),
				}
			}
			"list" => self.describe_subagents(),
			other => format!(
				"Error: 不明な action です: {other}（run / status / wait / cancel / list）"
			),
		})
	}

	/// Asks the running sub-agent `id` to stop (UI button).
	pub(super) fn cancel_subagent(&self, id: &str) {
		if self.subagent_manager.cancel(id).is_ok() {
			self.refresh_subagents();
		}
	}

	/// The `list` / `status` (without id) text: one line per sub-agent.
	fn describe_subagents(&self) -> String {
		let agents = self.subagent_manager.status(None).unwrap_or_default();
		if agents.is_empty() {
			return "(サブエージェントはありません)".to_string();
		}
		agents
			.iter()
			.map(SubagentInfo::summary)
			.collect::<Vec<_>>()
			.join("\n")
	}

	/// Runs the tools a model turn asked for: read-only ones in background
	/// threads, mutating ones as proposals awaiting approval.
	async fn handle_tool_calls(&self, calls: Vec<ToolCall>) {
		let Some(root) = self.workspace.get_untracked() else {
			self.error
				.set(Some("ワークスペースが開かれていません。".into()));
			self.busy.set(false);
			return;
		};
		let workspace = match Workspace::open(&root) {
			Ok(workspace) => workspace,
			Err(error) => {
				self.error.set(Some(error));
				self.busy.set(false);
				return;
			}
		};
		let mut results: Vec<(String, String)> = Vec::new();
		let mut added: Vec<ChangeProposal> = Vec::new();
		let mut waiting_on_subagent = false;
		let mut waiting_on_question = false;
		let mut next_id = self
			.proposals
			.get_untracked()
			.iter()
			.map(|p| p.id)
			.max()
			.unwrap_or(0)
			+ 1;

		for call in calls {
			let arguments: serde_json::Value =
				serde_json::from_str(&call.arguments).unwrap_or_else(|_| serde_json::json!({}));
			let arg = |name: &str| -> Option<String> {
				arguments
					.get(name)
					.and_then(|v| v.as_str())
					.map(str::to_owned)
			};
			match call.name.as_str() {
				other if agent::is_read_only_tool(other) => {
					let root = root.clone();
					let name = other.to_string();
					let disabled = self.disabled_skills.get_untracked();
					let (tx, rx) = tokio::sync::oneshot::channel();
					std::thread::spawn(move || {
						let output = match Workspace::open(&root) {
							Ok(workspace) => {
								let home = storage::home_dir();
								let skills = SkillCatalog::discover(
									home.as_deref(),
									Some(workspace.root()),
								)
								.without(&disabled);
								agent::run_read_only_tool(&workspace, &skills, &name, &arguments)
									.unwrap_or_else(|| {
										format!("Error: 未知のツールです: {name}")
									})
							}
							Err(error) => format!("Error: {error}"),
						};
						let _ = tx.send(output);
					});
					let output = rx.await.unwrap_or_else(|_| {
						"Error: ツールの実行結果を受け取れませんでした".into()
					});
					results.push((call.id, output));
				}
				"subagent" => match self.run_subagent_tool(&call.id, &arg) {
					Some(output) => results.push((call.id, output)),
					None => {
						// `action=wait` on a running sub-agent: the call is
						// answered when the sub-agent finishes, so no result
						// is pushed and the turn waits for it.
						waiting_on_subagent = true;
					}
				},
				"ask_user" => {
					let questions = parse_questions(&arguments);
					if questions.is_empty() {
						results.push((call.id, "Error: questions が必要です".into()));
					} else if self.pending_question.get_untracked().is_some() {
						results.push((
							call.id,
							"Error: すでに別の質問を待っています".into(),
						));
					} else {
						self.pending_question.set(Some(PendingQuestion {
							call_id: call.id.clone(),
							questions: questions.clone(),
						}));
						self.question_answer.set(String::new());
						self.question_error.set(None);
						self.maybe_notify_question(&questions);
						waiting_on_question = true;
					}
				}
				"write_file" => {
					let Some(path) = arg("path") else {
						results.push((call.id, "Error: path が必要です".into()));
						continue;
					};
					let content = arg("content").unwrap_or_default();
					match workspace.read(&path) {
						Ok(before) => {
							added.push(ChangeProposal {
								id: next_id,
								call_id: call.id,
								kind: ProposalKind::File {
									path,
									before,
									after: content,
								},
								status: ProposalStatus::Pending,
							});
							next_id += 1;
						}
						Err(error) => results.push((call.id, format!("Error: {error}"))),
					}
				}
				"run_command" => {
					let Some(command) = arg("command").filter(|command| !command.trim().is_empty())
					else {
						results.push((call.id, "Error: command が必要です".into()));
						continue;
					};
					added.push(ChangeProposal {
						id: next_id,
						call_id: call.id,
						kind: ProposalKind::Command { command },
						status: ProposalStatus::Pending,
					});
					next_id += 1;
				}
				"replace_in_file" => {
					let (Some(path), Some(old_text), Some(new_text)) =
						(arg("path"), arg("old_text"), arg("new_text"))
					else {
						results
							.push((call.id, "Error: path, old_text, new_text が必要です".into()));
						continue;
					};
					match workspace.read(&path) {
						Ok(Some(before)) => {
							if old_text.is_empty() {
								results.push((call.id, "Error: old_text が空です".into()));
								continue;
							}
							let count = before.matches(&old_text).count();
							if count != 1 {
								results.push((
									call.id,
									format!(
										"Error: old_text は {path} に一意に一致する必要があります（{count} 件一致）"
									),
								));
								continue;
							}
							let after = before.replacen(&old_text, &new_text, 1);
							added.push(ChangeProposal {
								id: next_id,
								call_id: call.id,
								kind: ProposalKind::File {
									path,
									before: Some(before),
									after,
								},
								status: ProposalStatus::Pending,
							});
							next_id += 1;
						}
						Ok(None) => results
							.push((call.id, format!("Error: ファイルが見つかりません: {path}"))),
						Err(error) => results.push((call.id, format!("Error: {error}"))),
					}
				}
				other if other.starts_with(mcp::TOOL_PREFIX) => {
					let Some(spec) = self
						.mcp_tool_specs_untracked()
						.into_iter()
						.find(|spec| spec.exposed_name == other)
					else {
						results.push((
							call.id,
							format!("Error: 利用できない MCP ツールです: {other}"),
						));
						continue;
					};
					let server_fingerprint = self
						.mcp_servers
						.get_untracked()
						.iter()
						.find(|server| server.name == spec.server)
						.map(mcp::fingerprint)
						.unwrap_or_default();
					added.push(ChangeProposal {
						id: next_id,
						call_id: call.id,
						kind: ProposalKind::McpCall {
							server: spec.server,
							tool: spec.tool,
							arguments: arguments.clone(),
							server_fingerprint,
						},
						status: ProposalStatus::Pending,
					});
					next_id += 1;
				}
				other => results.push((call.id, format!("Error: 未知のツールです: {other}"))),
			}
		}

		if !results.is_empty() {
			self.conversation.update(|messages| {
				for (call_id, content) in results {
					messages.push(ProviderMessage::Tool { call_id, content });
				}
			});
		}
		if waiting_on_subagent {
			// The `wait` call is answered when its sub-agent finishes;
			// keep the turn alive until then.
			return;
		}
		if waiting_on_question {
			// The `ask_user` call is answered when the user replies. Keep
			// any other proposals from this batch so no tool call is lost.
			if !added.is_empty() {
				self.proposals.update(|proposals| proposals.extend(added));
			}
			return;
		}
		if added.is_empty() {
			let messages = self.conversation.get_untracked();
			self.start_turn(messages);
		} else {
			let policy = self.approval_policy.get_untracked();
			let ids: Vec<u64> = added.iter().map(|proposal| proposal.id).collect();
			let to_judge = added.clone();
			self.proposals.update(|proposals| proposals.extend(added));
			match policy {
				ApprovalPolicy::Manual => {}
				ApprovalPolicy::FullAccess => {
					for id in ids {
						self.resolve_proposal(id, true);
					}
				}
				ApprovalPolicy::Auto => {
					for proposal in &to_judge {
						self.request_risk_judgement(proposal);
					}
				}
			}
		}
	}

	/// Asks the configured judge model for a risk level of `proposal` in the
	/// Auto approval policy. Low risk is approved automatically; medium/high
	/// risk (or judge failures / no judge model) stay pending for the user.
	fn request_risk_judgement(&self, proposal: &ChangeProposal) {
		let Some(selection) = self.effective_judge_model() else {
			return;
		};
		let Ok(target) = self.make_completion_target(&selection.provider, &selection.model) else {
			return;
		};
		let Some(session_id) = self.active_session.get_untracked() else {
			return;
		};
		let proposal_id = proposal.id;
		let proposal_for_judge = proposal.clone();
		let (tx, rx) = tokio::sync::oneshot::channel();
		std::thread::spawn(move || {
			let result = approval::judge_action(&target, &proposal_for_judge);
			let _ = tx.send(result);
		});
		let ctrl = self.clone();
		let owner = self.owner;
		owner.run(move || {
			spawn(async move {
				if let Ok(Ok(RiskLevel::Low)) = rx.await
					&& ctrl.active_session.get_untracked().as_deref() == Some(session_id.as_str())
				{
					let still_pending = ctrl.proposals.get_untracked().iter().any(|proposal| {
						proposal.id == proposal_id && proposal.status == ProposalStatus::Pending
					});
					if still_pending {
						ctrl.resolve_proposal(proposal_id, true);
					}
				}
			});
		});
	}

	/// Changes the status of proposal `id`.
	fn set_proposal_status(&self, id: u64, status: ProposalStatus) {
		self.proposals.update(|proposals| {
			if let Some(item) = proposals.iter_mut().find(|p| p.id == id) {
				item.status = status;
			}
		});
	}

	/// Continues the turn once every proposal has been decided and no command
	/// is still running.
	fn maybe_continue_turn(&self) {
		if !self.busy.get_untracked() {
			return;
		}
		if self
			.proposals
			.get_untracked()
			.iter()
			.any(|p| matches!(p.status, ProposalStatus::Pending | ProposalStatus::Running))
		{
			return;
		}
		if self.has_pending_subagent_waits() {
			return;
		}
		if self.pending_question.get_untracked().is_some() {
			return;
		}
		let messages = self.conversation.get_untracked();
		self.start_turn(messages);
	}

	/// Records a decision on proposal `id`, answers the model's tool call and
	/// continues the turn if nothing else is open.
	fn finish_decision(&self, id: u64, call_id: String, status: ProposalStatus, content: String) {
		batch(|| {
			self.set_proposal_status(id, status);
			self.conversation.update(|messages| {
				messages.push(ProviderMessage::Tool { call_id, content });
			});
			self.maybe_continue_turn();
		});
		self.save_session();
	}

	/// Approves or rejects a pending proposal, answers the model, and continues
	/// the turn once no proposal is pending.
	pub(super) fn resolve_proposal(&self, id: u64, approve: bool) {
		let Some(proposal) = self
			.proposals
			.get_untracked()
			.into_iter()
			.find(|p| p.id == id && p.status == ProposalStatus::Pending)
		else {
			return;
		};
		match proposal.kind {
			ProposalKind::File {
				path,
				before,
				after,
			} => {
				let (status, result) = if approve {
					let root = self.workspace.get_untracked().unwrap_or_default();
					match Workspace::open(&root)
						.and_then(|workspace| workspace.apply(&path, before.as_deref(), &after))
					{
						Ok(()) => (ProposalStatus::Applied, format!("Applied: wrote {path}")),
						Err(error) => (
							ProposalStatus::Failed(error.clone()),
							format!("Apply failed: {error}"),
						),
					}
				} else {
					(
						ProposalStatus::Rejected,
						"Rejected by the user. The file was not changed.".to_string(),
					)
				};
				self.finish_decision(id, proposal.call_id, status, result);
			}
			ProposalKind::Command { command } => {
				if !approve {
					self.finish_decision(
						id,
						proposal.call_id,
						ProposalStatus::Rejected,
						"Rejected by the user. The command was not run.".to_string(),
					);
					return;
				}
				let root = self.workspace.get_untracked().unwrap_or_default();
				let workspace = match Workspace::open(&root) {
					Ok(workspace) => workspace,
					Err(error) => {
						self.finish_decision(
							id,
							proposal.call_id,
							ProposalStatus::Failed(error.clone()),
							format!("Command failed: {error}"),
						);
						return;
					}
				};
				self.set_proposal_status(id, ProposalStatus::Running);
				self.save_session();
				let session_id = self.active_session.get_untracked();
				let call_id = proposal.call_id;
				let cancel = Arc::new(AtomicBool::new(false));
				*self.command_cancel.borrow_mut() = Some(cancel.clone());
				let thread_cancel = cancel.clone();
				let (tx, rx) = tokio::sync::oneshot::channel();
				std::thread::spawn(move || {
					let result = workspace.run_command_with_cancel(
						&command,
						Duration::from_secs(120),
						Some(&thread_cancel),
					);
					let _ = tx.send(result);
				});
				let ctrl = self.clone();
				let owner = self.owner;
				owner.run(move || {
					spawn(async move {
						let result = rx
							.await
							.unwrap_or_else(|_| Err("コマンドの結果を受け取れませんでした".into()));
						if ctrl
							.command_cancel
							.borrow()
							.as_ref()
							.is_some_and(|flag| Arc::ptr_eq(flag, &cancel))
						{
							ctrl.command_cancel.borrow_mut().take();
						}
						let cancelled =
							matches!(&result, Ok(output) if output.cancelled);
						let (status, content) = match result {
							Ok(output) => command_result(&output),
							Err(error) => (
								ProposalStatus::Failed(error.clone()),
								format!("Command failed: {error}"),
							),
						};
						let still_active = session_id.is_some()
							&& ctrl.active_session.get_untracked() == session_id;
						if still_active {
							batch(|| {
								ctrl.set_proposal_status(id, status);
								ctrl.conversation.update(|messages| {
									messages.push(ProviderMessage::Tool { call_id, content });
								});
								if cancelled {
									ctrl.busy.set(false);
								} else {
									ctrl.maybe_continue_turn();
								}
							});
							ctrl.save_session();
						} else if let Some(session_id) = &session_id {
							ctrl.apply_stored_command_result(
								session_id, id, status, &call_id, &content,
							);
						}
					});
				});
			}
			ProposalKind::McpCall {
				server,
				tool,
				arguments,
				server_fingerprint,
			} => {
				if !approve {
					self.finish_decision(
						id,
						proposal.call_id,
						ProposalStatus::Rejected,
						"Rejected by the user. The MCP tool was not run.".to_string(),
					);
					return;
				}
				let current_fingerprint = self
					.mcp_servers
					.get_untracked()
					.iter()
					.find(|config| config.name == server)
					.map(mcp::fingerprint)
					.unwrap_or_default();
				if server_fingerprint.is_empty() || current_fingerprint != server_fingerprint {
					let error = "MCP サーバーの設定が提案の作成後に変更されました。再度依頼してください。";
					self.finish_decision(
						id,
						proposal.call_id,
						ProposalStatus::Failed(error.to_string()),
						format!("MCP tool failed: {error}"),
					);
					return;
				}
				self.set_proposal_status(id, ProposalStatus::Running);
				self.save_session();
				let session_id = self.active_session.get_untracked();
				let call_id = proposal.call_id;
				let mcp = self.mcp.clone();
				let tool_name = tool.clone();
				let (tx, rx) = tokio::sync::oneshot::channel();
				std::thread::spawn(move || {
					let result = mcp.call_tool(&server, &tool, arguments);
					let _ = tx.send(result);
				});
				let ctrl = self.clone();
				let owner = self.owner;
				owner.run(move || {
					spawn(async move {
						let result = rx.await.unwrap_or_else(|_| {
							Err("MCP ツールの結果を受け取れませんでした".into())
						});
						let (status, content) = match result {
							Ok(text) => (
								ProposalStatus::Applied,
								format!("MCP tool finished ({tool_name}):\n{text}"),
							),
							Err(error) => (
								ProposalStatus::Failed(error.clone()),
								format!("MCP tool failed: {error}"),
							),
						};
						let still_active = session_id.is_some()
							&& ctrl.active_session.get_untracked() == session_id;
						if still_active {
							batch(|| {
								ctrl.set_proposal_status(id, status);
								ctrl.conversation.update(|messages| {
									messages.push(ProviderMessage::Tool { call_id, content });
								});
								ctrl.maybe_continue_turn();
							});
							ctrl.save_session();
						} else if let Some(session_id) = &session_id {
							ctrl.apply_stored_command_result(
								session_id, id, status, &call_id, &content,
							);
						}
					});
				});
			}
		}
	}
}

/// Waits until `cancel` becomes true, polling every 100 ms.
async fn wait_until_cancelled(cancel: &Arc<AtomicBool>) {
	while !cancel.load(Ordering::SeqCst) {
		tokio::time::sleep(Duration::from_millis(100)).await;
	}
}

/// A one-line preview of the latest assistant text for response
/// notifications, collapsed whitespace and truncated to 120 characters.
fn notification_preview(messages: &[ProviderMessage]) -> String {
	let content = messages
		.iter()
		.rev()
		.find_map(|message| match message {
			ProviderMessage::Assistant { content, .. } if !content.trim().is_empty() => {
				Some(content.as_str())
			}
			_ => None,
		})
		.unwrap_or_default();
	collapse_preview(content, 120)
}

/// Collapses whitespace in `text` and truncates it to `max_chars` (+ `…`).
fn collapse_preview(text: &str, max_chars: usize) -> String {
	let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
	if collapsed.is_empty() {
		return String::new();
	}
	let count = collapsed.chars().count();
	let mut preview: String = collapsed.chars().take(max_chars).collect();
	if count > max_chars {
		preview.push('…');
	}
	preview
}

/// Builds a notification body from the session title and preview, omitting
/// the default title and using `fallback` when both are empty.
fn notification_body(session_title: &str, preview: String, fallback: &str) -> String {
	match (
		session_title.is_empty() || session_title == session::DEFAULT_TITLE,
		preview.is_empty(),
	) {
		(true, true) => fallback.to_string(),
		(true, false) => preview,
		(false, true) => session_title.to_string(),
		(false, false) => format!("{session_title}: {preview}"),
	}
}

/// Parses `ask_user` arguments: a `questions` array of strings (the schema)
/// or a singular `question` string. Empty/whitespace questions are dropped.
fn parse_questions(arguments: &serde_json::Value) -> Vec<String> {
	let mut questions: Vec<String> = arguments
		.get("questions")
		.and_then(|value| value.as_array())
		.map(|items| {
			items
				.iter()
				.filter_map(|item| item.as_str())
				.map(str::trim)
				.filter(|question| !question.is_empty())
				.map(str::to_string)
				.collect()
		})
		.unwrap_or_default();
	if questions.is_empty()
		&& let Some(question) = arguments.get("question").and_then(|value| value.as_str())
	{
		let question = question.trim();
		if !question.is_empty() {
			questions.push(question.to_string());
		}
	}
	questions
}

/// Text of one user or assistant message for copying (`None` for tool
/// results, summaries and empty messages).
fn message_copy_text(message: &ProviderMessage) -> Option<&str> {
	match message {
		ProviderMessage::User { content, .. } | ProviderMessage::Assistant { content, .. }
			if !content.trim().is_empty() =>
		{
			Some(content)
		}
		_ => None,
	}
}

/// Resolves the selected model's context window from cached custom-provider
/// metadata. Returns `None` for genai/none providers, disabled providers,
/// unknown models and models whose metadata has no positive max context.
fn context_limit_for(
	custom_providers: &[CustomProviderConfig],
	selected_provider: Option<&str>,
	selected_model: &str,
) -> Option<usize> {
	let provider_key = selected_provider?;
	let id = custom_provider::provider_id_from_key(provider_key)?;
	let model = selected_model.trim();
	if model.is_empty() {
		return None;
	}
	custom_providers
		.iter()
		.find(|provider| provider.id == id && provider.enabled)?
		.models
		.iter()
		.find(|metadata| metadata.id == model)?
		.max_context_tokens
		.and_then(|tokens| usize::try_from(tokens).ok())
		.filter(|tokens| *tokens > 0)
}

/// Deterministic model catalogs for headless E2E tests (no network calls).
fn mock_provider_models(kind: AdapterKind) -> Vec<String> {
	match kind {
		AdapterKind::OpenAI => vec![
			"gpt-4o-mini".to_string(),
			"gpt-4o".to_string(),
			"o3-mini".to_string(),
		],
		AdapterKind::OpenAIResp => vec!["gpt-5-mini".to_string(), "gpt-5".to_string()],
		AdapterKind::Anthropic => vec![
			"claude-sonnet-4-5".to_string(),
			"claude-haiku-4-5".to_string(),
		],
		AdapterKind::Groq => vec![
			"llama-3.3-70b-versatile".to_string(),
			"openai/gpt-oss-20b".to_string(),
		],
		AdapterKind::Ollama => vec!["llama3.2".to_string(), "qwen2.5-coder".to_string()],
		other => {
			let key = other.as_lower_str();
			vec![format!("{key}-model-a"), format!("{key}-model-b")]
		}
	}
}

/// The NSH appearance for a theme setting.
fn theme_appearance(mode: ThemeMode) -> Appearance {
	match mode {
		ThemeMode::System => Appearance::System,
		ThemeMode::Light => Appearance::Light,
		ThemeMode::Dark => Appearance::Dark,
	}
}

/// Whether two stored workspace roots name the same folder (Windows paths
/// compare case-insensitively).
fn same_workspace(a: &str, b: &str) -> bool {
	if cfg!(windows) {
		a.eq_ignore_ascii_case(b)
	} else {
		a == b
	}
}

/// Turns a finished command into its proposal status and tool result text.
fn command_result(output: &CommandOutput) -> (ProposalStatus, String) {
	let mut detail = String::new();
	if !output.stdout.trim().is_empty() {
		detail.push_str("stdout:\n");
		detail.push_str(&truncate(&output.stdout, 8_000));
		detail.push('\n');
	}
	if !output.stderr.trim().is_empty() {
		detail.push_str("stderr:\n");
		detail.push_str(&truncate(&output.stderr, 8_000));
		detail.push('\n');
	}
	if output.cancelled {
		let reason = "キャンセルされました".to_string();
		let content = if detail.trim().is_empty() {
			"Cancelled by the user. The command was stopped.".to_string()
		} else {
			format!(
				"Cancelled by the user. The command was stopped.\n{}",
				detail.trim()
			)
		};
		return (ProposalStatus::Failed(reason), content);
	}
	if output.timed_out {
		let reason = "タイムアウト (120秒)".to_string();
		return (
			ProposalStatus::Failed(reason.clone()),
			format!("Command failed ({reason}):\n{}", detail.trim()),
		);
	}
	let code = output
		.exit_code
		.map(|code| code.to_string())
		.unwrap_or_else(|| "none".into());
	if output.success {
		(
			ProposalStatus::Applied,
			format!("Command finished (exit code {code}):\n{}", detail.trim()),
		)
	} else {
		let reason = format!("終了コード {code}");
		(
			ProposalStatus::Failed(reason.clone()),
			format!("Command failed ({reason}):\n{}", detail.trim()),
		)
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn notification_preview_collapses_and_truncates_latest_assistant_text() {
		assert_eq!(notification_preview(&[]), "");
		let messages = vec![
			ProviderMessage::Assistant {
				content: "first response".into(),
				tool_calls: Vec::new(),
			},
			ProviderMessage::Tool {
				call_id: "call-1".into(),
				content: "tool output".into(),
			},
			ProviderMessage::Assistant {
				content: "  latest\n  response  ".into(),
				tool_calls: Vec::new(),
			},
		];
		assert_eq!(notification_preview(&messages), "latest response");

		let long = "あ".repeat(130);
		let preview = notification_preview(&[ProviderMessage::Assistant {
			content: long,
			tool_calls: Vec::new(),
		}]);
		assert_eq!(preview.chars().count(), 121);
		assert!(preview.ends_with('…'));
	}

	#[test]
	fn resolves_context_limit_only_for_enabled_custom_models_with_metadata() {
		let provider = CustomProviderConfig {
			id: "custom-1".into(),
			name: "Custom".into(),
			base_url: "https://custom.test/v1".into(),
			api_key: String::new(),
			enabled: true,
			models: vec![
				custom_provider::ModelMetadata {
					id: "with-context".into(),
					max_context_tokens: Some(128_000),
					pricing: Default::default(),
				},
				custom_provider::ModelMetadata {
					id: "without-context".into(),
					max_context_tokens: None,
					pricing: Default::default(),
				},
			],
			models_fetched_at: None,
		};
		let providers = vec![provider.clone()];
		assert_eq!(
			context_limit_for(&providers, Some("custom:custom-1"), "with-context"),
			Some(128_000)
		);
		assert_eq!(
			context_limit_for(&providers, Some("custom:custom-1"), "without-context"),
			None
		);
		assert_eq!(
			context_limit_for(&providers, Some("custom:custom-1"), "missing"),
			None
		);
		assert_eq!(context_limit_for(&providers, Some("custom:custom-1"), ""), None);
		assert_eq!(context_limit_for(&providers, Some("openai"), "gpt-4o"), None);
		assert_eq!(context_limit_for(&providers, None, "with-context"), None);
		let disabled = vec![CustomProviderConfig {
			enabled: false,
			..provider
		}];
		assert_eq!(
			context_limit_for(&disabled, Some("custom:custom-1"), "with-context"),
			None
		);
	}

	#[test]
	fn parses_ask_user_questions_and_builds_notification_bodies() {
		let arguments = serde_json::json!({ "questions": ["  どのファイル？ ", "", "期限は？"] });
		assert_eq!(parse_questions(&arguments), vec!["どのファイル？", "期限は？"]);
		let singular = serde_json::json!({ "question": "  目的は？ " });
		assert_eq!(parse_questions(&singular), vec!["目的は？"]);
		assert!(parse_questions(&serde_json::json!({ "questions": [] })).is_empty());

		assert_eq!(notification_body("会話", "確認".into(), "fallback"), "会話: 確認");
		assert_eq!(
			notification_body(session::DEFAULT_TITLE, "確認".into(), "fallback"),
			"確認"
		);
		assert_eq!(
			notification_body(session::DEFAULT_TITLE, String::new(), "質問があります"),
			"質問があります"
		);
		assert_eq!(collapse_preview(" a\n b ", 120), "a b");
	}
}
