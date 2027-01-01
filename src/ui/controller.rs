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
use nsh_core::notifications::{Notification, NotificationPermission};
use nsh_core::picker::FilePickRequest;
use nsh_core::prelude::*;

use crate::agent::genai_provider;
use crate::agent::helper::approval::{self, RiskLevel};
use crate::agent::helper::compact;
use crate::agent::helper::title;
use crate::agent::mcp::{self, McpEvent, McpManager, McpServerState, McpToolSpec};
use crate::agent::{
	self, AgentMode, AgentProvider, ApprovalPolicy, CompletionTarget, CustomEndpoint,
	ProviderConfig, ProviderEvent, ProviderMessage, ToolCall, ToolScope,
};
use crate::core::context;
use crate::core::custom_provider::{self, CustomProviderConfig};
use crate::core::export;
use crate::core::localization;
use crate::core::mentions;
use crate::core::session::{self, PendingQuestion, SessionData, SessionMeta};
use crate::core::settings::{
	self, AppSettings, McpServerConfig, McpTransport, ModelChoice, SendKey, ThemeMode,
};
use crate::core::skills::SkillCatalog;
use crate::core::storage;
use crate::core::subagent::{self, SubagentEvent, SubagentInfo, SubagentManager};
use crate::core::system_prompt;
use crate::core::todo;
use crate::core::todo::TodoItem;
use crate::core::workspace::{ChangeProposal, ProposalKind, ProposalStatus, Workspace};

use super::widgets::{display_path, truncate};

/// The settings dialog's tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum SettingsTab {
	/// General settings (empty for now).
	#[default]
	General,
	/// Appearance: theme and custom UI / code fonts.
	Interface,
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

/// The steps of the first-launch onboarding screen, in screen order: theme,
/// send key and response notifications.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum OnboardingStep {
	/// Choose the appearance (system, light or dark).
	#[default]
	Theme,
	/// Choose which key sends a chat message.
	SendKey,
	/// Choose whether to show OS notifications when a response completes.
	NotifyResponse,
}

impl OnboardingStep {
	/// Every step, in screen order.
	pub(super) const ALL: &'static [OnboardingStep] = &[
		OnboardingStep::Theme,
		OnboardingStep::SendKey,
		OnboardingStep::NotifyResponse,
	];

	/// The 1-based position shown in the step caption.
	pub(super) fn number(self) -> usize {
		Self::ALL
			.iter()
			.position(|step| *step == self)
			.map_or(1, |index| index + 1)
	}

	/// The step after this one (`None` on the last step).
	pub(super) fn next(self) -> Option<OnboardingStep> {
		Self::ALL
			.iter()
			.position(|step| *step == self)
			.and_then(|index| Self::ALL.get(index + 1))
			.copied()
	}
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
	/// API shape chosen in the add form's dropdown (OpenAI-compatible by
	/// default; a template also sets it).
	pub(super) new_custom_provider_api: Signal<custom_provider::CustomProviderApi>,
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
	/// Messages queued to run after the current turn.
	pub(super) queued_messages: Signal<Vec<ProviderMessage>>,
	/// The session goal the agent set with the `set_goal` tool (kept for the
	/// agent; not shown in the UI).
	pub(super) goal: Signal<Option<String>>,
	/// The todo list the agent maintains with the `set_todo` tool, shown in the
	/// review pane.
	pub(super) todos: Signal<Vec<TodoItem>>,
	immediate_send: Rc<Cell<bool>>,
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
	/// Custom font family stack for the app's UI (the text after the first
	/// comma is its fallback list). Empty keeps the system font.
	pub(super) ui_font_family: Signal<String>,
	/// Draft text of the font-family inputs, committed on blur / Enter.
	pub(super) ui_font_family_draft: Signal<String>,
	/// Custom base text size in points for the app's UI. `None` follows the
	/// system's text size.
	pub(super) ui_font_size: Signal<Option<f32>>,
	/// Custom font family stack for Markdown code and diff views.
	pub(super) code_font_family: Signal<String>,
	/// Draft text of the code font-family input, committed on blur / Enter.
	pub(super) code_font_family_draft: Signal<String>,
	/// Custom text size in points for Markdown code and diff views.
	pub(super) code_font_size: Signal<Option<f32>>,
	/// Draft text of the font-size inputs (kept while the text is invalid).
	pub(super) ui_font_size_draft: Signal<String>,
	pub(super) code_font_size_draft: Signal<String>,
	/// The language the app shows its text in (a BCP 47 tag, `None`: follow
	/// the user's preferred languages).
	pub(super) language: Signal<Option<String>>,
	/// Validation errors shown under the font inputs in the interface tab.
	pub(super) ui_font_size_error: Signal<Option<String>>,
	pub(super) code_font_size_error: Signal<Option<String>>,
	/// The app's design tokens before the custom fonts are laid over them.
	base_tokens: Rc<nsh_core::element::Tokens>,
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
	/// Extra "もっと表示" pages revealed per tool-group key (0 = latest 10
	/// entries; each additional page reveals the next 10 older entries).
	pub(super) tool_group_pages: Signal<BTreeMap<String, usize>>,
	/// Text of the short-lived notice shown at the top of the screen after
	/// copying a chat message (`None`: hidden).
	pub(super) copy_notice: Signal<Option<String>>,
	/// Where the first-launch onboarding screen stands: `Some(step)` while it
	/// is shown (`None`: main screen).
	pub(super) onboarding: Signal<Option<OnboardingStep>>,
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
	streaming: Signal<bool>,
	/// Whether a tool call (read-only tool, approved command, MCP call or
	/// sub-agent) is executing right now; shown as the header's status.
	pub(super) tool_running: Signal<bool>,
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
		// First-launch onboarding: its stored choices put the theme, send key
		// and notifications in place before the first paint; with nothing
		// stored the onboarding screen is shown.
		let stored_onboarding = settings::parse_onboarding(
			nsh_core::storage::Storage::get_item(settings::ONBOARDING_STORAGE_KEY).as_deref(),
		);
		let app_settings = match data_dir.as_deref().map(settings::load) {
			// The settings file is the source of truth when it exists (it is
			// written during onboarding too, so a quit mid-way keeps the picks).
			Some(saved) => saved,
			// Without a settings file (headless runs), the stored onboarding
			// choices are the saved values.
			None => AppSettings::default()
				.with_onboarding(&stored_onboarding.clone().unwrap_or_default()),
		};
		// The stored entry marks onboarding as finished; without it the screen
		// is shown again (even with a settings file from a quit mid-way).
		let onboarding_step = stored_onboarding
			.is_none()
			.then_some(OnboardingStep::default());
		let auto_compact = app_settings.auto_compact;
		let send_key = app_settings.send_key;
		let theme_mode = app_settings.theme_mode;
		let ui_font_family = app_settings.ui_font_family.clone().unwrap_or_default();
		let ui_font_size = app_settings.ui_font_size;
		let code_font_family = app_settings.code_font_family.clone().unwrap_or_default();
		let code_font_size = app_settings.code_font_size;
		let language = app_settings.language.clone();
		let base_tokens = Rc::new(untracked(|| (*nsh_core::element::tokens()).clone()));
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
			new_custom_provider_api: signal(custom_provider::CustomProviderApi::OpenAi),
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
			queued_messages: signal(Vec::new()),
			goal: signal(None),
			todos: signal(Vec::new()),
			immediate_send: Rc::new(Cell::new(false)),
			pending_attachments: signal(Vec::new()),
			slash_candidate_index: signal(0),
			mention_candidate_index: signal(0),
			composer_focused: signal(false),
			send_key: signal(send_key),
			theme_mode: signal(theme_mode),
			ui_font_family: signal(ui_font_family.clone()),
			ui_font_family_draft: signal(ui_font_family),
			ui_font_size: signal(ui_font_size),
			code_font_family: signal(code_font_family.clone()),
			code_font_family_draft: signal(code_font_family),
			code_font_size: signal(code_font_size),
			language: signal(language),
			ui_font_size_draft: signal(format_font_size(ui_font_size)),
			code_font_size_draft: signal(format_font_size(code_font_size)),
			ui_font_size_error: signal(None),
			code_font_size_error: signal(None),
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
			tool_group_pages: signal(BTreeMap::new()),
			copy_notice: signal(None),
			onboarding: signal(onboarding_step),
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
			streaming: signal(false),
			compacting: signal(false),
			tool_running: signal(false),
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
			base_tokens,
			data_dir: data_dir.clone(),
		};
		set_color_scheme(theme_appearance(theme_mode));
		ctrl.apply_language();
		ctrl.apply_font_settings();
		ctrl.reconcile_model_settings();
		ctrl.start_mcp_events(mcp_events_rx);
		ctrl.start_subagent_events(subagent_events_rx);
		ctrl.sync_mcp_servers();
		// Restore the active session when its workspace still exists. On a
		// first launch (or when no saved session can be restored) open the
		// default workspace so the app starts ready to use.
		let mut restored = false;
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
					restored = true;
				}
			}
		}
		if !restored {
			ctrl.open_default_workspace();
		}
		ctrl.refresh_enabled_provider_models();
		ctrl.refresh_enabled_custom_provider_models();
		ctrl
	}
}

mod app_settings;
mod custom_providers;
mod helpers;
mod input;
mod mcp_servers;
mod proposals;
mod providers;
mod sending;
mod sessions;
mod subagents;
#[cfg(test)]
mod tests;
mod turns;

pub(super) use helpers::*;
