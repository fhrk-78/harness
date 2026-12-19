//! The controller: all state of one app instance and the actions that change it.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use nsh_core::prelude::*;

use crate::agent::{
	self, AgentMode, AgentProvider, ApprovalPolicy, ProviderConfig, ProviderEvent, ProviderMessage,
	ToolCall,
};
use crate::approval::{self, RiskLevel};
use crate::compact;
use crate::context;
use crate::providers::{self, ProviderApi, ProviderPreset, ProviderProfile};
use crate::session::{self, SessionData, SessionMeta};
use crate::settings::{self, AppSettings, ModelChoice, SendKey, ThemeMode};
use crate::skills::SkillCatalog;
use crate::storage;
use crate::system_prompt;
use crate::title;
use crate::workspace::{ChangeProposal, CommandOutput, ProposalKind, ProposalStatus, Workspace};

use super::widgets::{display_path, truncate};

/// The settings dialog's tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum SettingsTab {
	/// General settings (empty for now).
	#[default]
	General,
	/// Provider profiles, model switching and registration.
	Providers,
	/// User-added system prompt segments.
	SystemPrompt,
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
	/// Registered OpenAI-compatible providers.
	pub(super) profiles: Signal<Vec<ProviderProfile>>,
	/// The selected profile's name (`None`: the built-in Mock provider).
	pub(super) selected_provider: Signal<Option<String>>,
	/// The selected model of the selected profile.
	pub(super) selected_model: Signal<String>,
	/// The model-name filter typed in the providers settings tab.
	pub(super) provider_model_filter: Signal<String>,
	/// Action (tools) or Chat (no tools) for the active session.
	pub(super) mode: Signal<AgentMode>,
	/// Manual approval, risk-based Auto or FullAccess for the active session.
	pub(super) approval_policy: Signal<ApprovalPolicy>,
	/// Whether the built-in Mock provider is available (headless tests only:
	/// `data_dir()` is `None`; real runs never show or use Mock).
	pub(super) mock_available: bool,
	/// The registration form's fields and whether its dialog is open.
	pub(super) show_register: Signal<bool>,
	/// Whether the form is fetching the endpoint's model list.
	pub(super) fetching_models: Signal<bool>,
	/// The provider profile being edited (`None`: registering a new one).
	pub(super) editing_provider: Signal<Option<String>>,
	/// The provider profile awaiting delete confirmation.
	pub(super) confirm_delete: Signal<Option<String>>,
	/// The session awaiting delete confirmation.
	pub(super) session_delete: Signal<Option<SessionMeta>>,
	pub(super) new_api: Signal<ProviderApi>,
	pub(super) new_preset: Signal<ProviderPreset>,
	pub(super) new_name: Signal<String>,
	pub(super) new_base_url: Signal<String>,
	pub(super) new_token: Signal<String>,
	pub(super) new_models: Signal<String>,
	pub(super) input_text: Signal<String>,
	/// Whether the message input has the keyboard focus (Ctrl+Enter send).
	pub(super) composer_focused: Signal<bool>,
	/// Which key sends a chat message (Enter or Ctrl+Enter).
	pub(super) send_key: Signal<SendKey>,
	/// System, light or dark appearance.
	pub(super) theme_mode: Signal<ThemeMode>,
	/// System prompt settings: user-added segments and disabled defaults.
	pub(super) prompt_settings: Signal<system_prompt::PromptSettings>,
	/// The provider/model used to generate session titles (`None`: derive
	/// titles from the first user message).
	pub(super) title_model: Signal<Option<ModelChoice>>,
	/// The provider/model used to judge risk in the Auto approval policy
	/// (`None`: fall back to manual approval).
	pub(super) judge_model: Signal<Option<ModelChoice>>,
	/// Whether older conversation messages are automatically compressed at
	/// the auto threshold when a turn ends.
	pub(super) auto_compact: Signal<bool>,
	/// Draft title of the new system prompt segment.
	pub(super) new_prompt_segment_title: Signal<String>,
	/// Draft content of the new system prompt segment.
	pub(super) new_prompt_segment_content: Signal<String>,
	pub(super) conversation: Signal<Vec<ProviderMessage>>,
	pub(super) proposals: Signal<Vec<ChangeProposal>>,
	pub(super) busy: Signal<bool>,
	/// Whether a context compression request is in flight.
	pub(super) compacting: Signal<bool>,
	pub(super) error: Signal<Option<String>>,
	generation: Rc<Cell<u64>>,
	cancel: Rc<RefCell<Option<Arc<AtomicBool>>>>,
	/// The App component's owner: tasks spawned under it survive the
	/// re-rendering of dynamic regions (such as the review pane's buttons).
	owner: Owner,
	/// Where the session and providers are kept (`None` in headless tests).
	data_dir: Option<PathBuf>,
}

impl Controller {
	pub(crate) fn new() -> Self {
		let data_dir = data_dir();
		let mock_available = data_dir.is_none();
		let saved_profiles = data_dir.as_deref().map(providers::load).unwrap_or_default();
		let profiles = if saved_profiles.is_empty() {
			providers::seed_from_env()
		} else {
			saved_profiles
		};
		let prompt_settings = data_dir
			.as_deref()
			.map(system_prompt::load)
			.unwrap_or_default();
		let app_settings = data_dir.as_deref().map(settings::load).unwrap_or_default();
		let valid_model = |selection: Option<ModelChoice>| {
			selection.filter(|choice| {
				profiles.iter().any(|profile| {
					profile.name == choice.provider
						&& profile.models.iter().any(|model| model == &choice.model)
				})
			})
		};
		let title_model = valid_model(app_settings.title_model);
		let judge_model = valid_model(app_settings.judge_model);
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
		let ctrl = Self {
			workspace: signal(None),
			workspace_input: signal(String::new()),
			sessions: signal(session_metas),
			active_session: signal(None),
			store: Rc::new(RefCell::new(loaded.sessions)),
			show_settings: signal(false),
			settings_tab: signal(SettingsTab::General),
			profiles: signal(profiles),
			selected_provider: signal(None),
			selected_model: signal(String::new()),
			provider_model_filter: signal(String::new()),
			mode: signal(AgentMode::Action),
			approval_policy: signal(ApprovalPolicy::Manual),
			mock_available,
			show_register: signal(false),
			fetching_models: signal(false),
			editing_provider: signal(None),
			confirm_delete: signal(None),
			session_delete: signal(None),
			new_api: signal(ProviderApi::OpenAICompatible),
			new_preset: signal(ProviderPreset::Custom),
			new_name: signal(String::new()),
			new_base_url: signal(String::new()),
			new_token: signal(String::new()),
			new_models: signal(String::new()),
			input_text: signal(String::new()),
			composer_focused: signal(false),
			send_key: signal(send_key),
			theme_mode: signal(theme_mode),
			prompt_settings: signal(prompt_settings),
			title_model: signal(title_model),
			judge_model: signal(judge_model),
			auto_compact: signal(auto_compact),
			new_prompt_segment_title: signal(String::new()),
			new_prompt_segment_content: signal(String::new()),
			conversation: signal(Vec::new()),
			proposals: signal(Vec::new()),
			busy: signal(false),
			compacting: signal(false),
			error: signal(None),
			generation: Rc::new(Cell::new(0)),
			cancel: Rc::new(RefCell::new(None)),
			owner: Owner::current(),
			data_dir: data_dir.clone(),
		};
		set_color_scheme(theme_appearance(theme_mode));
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
		ctrl
	}

	/// Resolves the provider and model saved in a session against the
	/// registered profiles; a missing profile falls back to the Mock.
	fn resolve_provider_selection(
		&self,
		provider: Option<&str>,
		model: &str,
	) -> (Option<String>, String) {
		match provider {
			Some(name) => {
				let profiles = self.profiles.get_untracked();
				if let Some(profile) = profiles
					.iter()
					.find(|p| p.name == name && p.enabled)
				{
					(Some(name.to_string()), profile.resolve_model(model))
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
		let pending = session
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
			self.proposals.set(session.proposals.clone());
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
		if let Some(dir) = &self.data_dir {
			if let Some(id) = &active {
				if let Some(data) = store.iter().find(|session| &session.id == id) {
					let _ = session::save_one(dir, data);
				}
			}
			let _ = session::save_index(dir, active.as_deref(), &store);
		}
		drop(store);
		self.sessions.set(metas);
	}

	/// Creates an empty session attached to `workspace` with the current
	/// provider and model selected.
	fn new_session_data(&self, workspace: Option<String>) -> SessionData {
		SessionData {
			id: session::new_id(),
			workspace,
			title: session::DEFAULT_TITLE.to_string(),
			selected_provider: self.selected_provider.get_untracked(),
			selected_model: self.selected_model.get_untracked(),
			mode: self.mode.get_untracked(),
			approval_policy: self.approval_policy.get_untracked(),
			conversation: Vec::new(),
			proposals: Vec::new(),
			updated_at: session::now_millis(),
		}
	}

	fn find_session_slot(&self, predicate: impl Fn(&SessionData) -> bool) -> Option<usize> {
		self.store
			.borrow()
			.iter()
			.position(|session| predicate(session))
	}

	/// Saves the registered provider profiles into the app's data directory.
	fn save_profiles(&self) {
		let Some(dir) = &self.data_dir else {
			return;
		};
		if let Err(error) = providers::save(dir, &self.profiles.get_untracked()) {
			self.error.set(Some(error));
		}
	}

	/// Selects a provider profile (`None`: the built-in Mock), choosing a
	/// model the profile offers. Disabled providers cannot be selected.
	pub(super) fn select_provider(&self, name: Option<String>) {
		match &name {
			Some(name) => {
				let profiles = self.profiles.get_untracked();
				let Some(profile) = profiles.iter().find(|p| p.name == *name && p.enabled) else {
					return;
				};
				let model = profile.resolve_model(&self.selected_model.get_untracked());
				batch(|| {
					self.selected_provider.set(Some(name.clone()));
					self.selected_model.set(model);
				});
			}
			None => self.selected_provider.set(None),
		}
		self.provider_model_filter.set(String::new());
		self.save_session();
	}

	/// Selects the model of the current profile.
	pub(super) fn select_model(&self, model: String) {
		self.selected_model.set(model);
		self.save_session();
	}

	/// Selects a provider profile and one of its models in one step (used by
	/// the chat composer's grouped model selector). Disabled providers are
	/// ignored.
	pub(super) fn select_provider_model(&self, provider: String, model: String) {
		let profiles = self.profiles.get_untracked();
		let Some(profile) = profiles
			.iter()
			.find(|profile| profile.name == provider && profile.enabled)
		else {
			return;
		};
		let model = profile.resolve_model(&model);
		batch(|| {
			self.selected_provider.set(Some(profile.name.clone()));
			self.selected_model.set(model);
			self.provider_model_filter.set(String::new());
		});
		self.save_session();
	}

	/// Turns a registered provider on/off and saves the profiles. Disabling
	/// the selected provider clears the selection (headless tests fall back
	/// to Mock); re-enabling makes it selectable again.
	pub(super) fn toggle_provider(&self, name: &str) {
		let mut list = self.profiles.get_untracked();
		let Some(profile) = list.iter_mut().find(|p| p.name == name) else {
			return;
		};
		profile.enabled = !profile.enabled;
		let enabled = profile.enabled;
		let was_selected = self.selected_provider.get_untracked().as_deref() == Some(name);
		batch(|| {
			self.profiles.set(list);
			if !enabled && was_selected {
				self.selected_provider.set(None);
				self.selected_model.set(String::new());
				self.provider_model_filter.set(String::new());
			}
		});
		self.save_profiles();
		if !enabled && was_selected {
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

	/// Validates a model selection against the registered profiles.
	fn valid_model_choice(&self, selection: Option<ModelChoice>) -> Option<ModelChoice> {
		selection.filter(|choice| {
			self.profiles.get_untracked().iter().any(|profile| {
				profile.name == choice.provider
					&& profile.models.iter().any(|model| model == &choice.model)
			})
		})
	}

	/// Validates a model selection that can be chosen now: its provider
	/// must exist and be enabled.
	fn selectable_model_choice(&self, selection: Option<ModelChoice>) -> Option<ModelChoice> {
		selection.filter(|choice| {
			self.profiles.get_untracked().iter().any(|profile| {
				profile.enabled
					&& profile.name == choice.provider
					&& profile.models.iter().any(|model| model == &choice.model)
			})
		})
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

	/// Selects which key sends a chat message and saves the setting.
	pub(super) fn select_send_key(&self, send_key: SendKey) {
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

	/// The configured model when its provider is enabled and the model
	/// still exists.
	fn effective_model_choice(&self, signal: Signal<Option<ModelChoice>>) -> Option<ModelChoice> {
		let selection = signal.get_untracked()?;
		let profiles = self.profiles.get_untracked();
		let profile = profiles
			.iter()
			.find(|profile| profile.name == selection.provider && profile.enabled)?;
		if profile.models.iter().any(|model| model == &selection.model) {
			Some(selection)
		} else {
			None
		}
	}

	fn effective_title_model(&self) -> Option<ModelChoice> {
		self.effective_model_choice(self.title_model)
	}

	fn effective_judge_model(&self) -> Option<ModelChoice> {
		self.effective_model_choice(self.judge_model)
	}

	/// Clears configured helper models whose provider/model was removed or
	/// renamed by a provider edit.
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
			title_model: self.title_model.get_untracked(),
			judge_model: self.judge_model.get_untracked(),
			auto_compact: self.auto_compact.get_untracked(),
			send_key: self.send_key.get_untracked(),
			theme_mode: self.theme_mode.get_untracked(),
		};
		if let Err(error) = settings::save(dir, &settings) {
			self.error.set(Some(error));
		}
	}

	/// Clears the provider registration form to a default new profile.
	fn clear_provider_form(&self) {
		self.new_preset.set(ProviderPreset::Custom);
		self.new_name.set(String::new());
		self.new_base_url.set(String::new());
		self.new_token.set(String::new());
		self.new_models.set(String::new());
		self.new_api.set(ProviderApi::OpenAICompatible);
	}

	/// Applies a provider preset to the registration form: fills the name
	/// and base URL (Custom leaves them blank) and remembers the preset.
	pub(super) fn select_provider_preset(&self, preset: ProviderPreset) {
		batch(|| {
			self.new_preset.set(preset);
			self.new_name.set(preset.name().to_string());
			self.new_base_url.set(preset.base_url().to_string());
			self.error.set(None);
		});
	}

	/// Opens the settings dialog on its first tab (全般).
	pub(super) fn open_settings(&self) {
		batch(|| {
			self.settings_tab.set(SettingsTab::General);
			self.show_settings.set(true);
			self.error.set(None);
		});
	}

	/// Closes the settings dialog.
	pub(super) fn close_settings(&self) {
		batch(|| {
			self.show_settings.set(false);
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

	/// Opens the provider registration dialog for a new profile with an
	/// empty form and a clean error state.
	pub(super) fn open_register(&self) {
		batch(|| {
			self.editing_provider.set(None);
			self.confirm_delete.set(None);
			self.clear_provider_form();
			self.error.set(None);
		});
		self.show_register.set(true);
	}

	/// Opens the registration dialog in edit mode, filled with the profile
	/// named `name`.
	pub(super) fn open_edit(&self, name: &str) {
		let profiles = self.profiles.get_untracked();
		let Some(profile) = profiles.iter().find(|p| p.name == name) else {
			return;
		};
		batch(|| {
			self.editing_provider.set(Some(profile.name.clone()));
			self.confirm_delete.set(None);
			self.new_name.set(profile.name.clone());
			self.new_base_url.set(profile.base_url.clone());
			self.new_token.set(profile.token.clone());
			self.new_models.set(profile.models.join(", "));
			self.new_api.set(profile.api);
			self.new_preset.set(profile.preset);
			self.error.set(None);
		});
		self.show_register.set(true);
	}

	/// Asks to delete the profile being edited: closes the edit dialog and
	/// opens the confirmation dialog.
	pub(super) fn ask_delete_provider(&self) {
		let Some(name) = self.editing_provider.get_untracked() else {
			return;
		};
		batch(|| {
			self.confirm_delete.set(Some(name));
			self.error.set(None);
		});
		self.show_register.set(false);
	}

	/// Cancels the delete confirmation and returns to the edit dialog with
	/// the form as it was.
	pub(super) fn cancel_delete_provider(&self) {
		batch(|| {
			self.confirm_delete.set(None);
			self.error.set(None);
		});
		if self.editing_provider.get_untracked().is_some() {
			self.show_register.set(true);
		}
	}

	/// Confirms deleting the profile, falling back to Mock if it was
	/// selected, and closes both dialogs.
	pub(super) fn confirm_delete_provider(&self) {
		let Some(name) = self.confirm_delete.get_untracked() else {
			return;
		};
		let mut list = self.profiles.get_untracked();
		let removed = providers::remove(&mut list, &name);
		let was_selected = self.selected_provider.get_untracked().as_deref() == Some(name.as_str());
		batch(|| {
			if removed {
				self.profiles.set(list);
				if was_selected {
					self.selected_provider.set(None);
					self.selected_model.set(String::new());
				}
				self.provider_model_filter.set(String::new());
			}
			self.confirm_delete.set(None);
			self.editing_provider.set(None);
			self.show_register.set(false);
			self.clear_provider_form();
			self.error.set(None);
		});
		if removed {
			self.save_profiles();
			self.save_session();
			self.reconcile_model_settings();
		}
	}

	/// Fetches the model ids from the form's base URL and token
	/// (`GET {base_url}/models`) in a worker thread and fills the models
	/// field with them.
	pub(super) fn fetch_models(&self) {
		if self.fetching_models.get_untracked() {
			return;
		}
		let base_url = self.new_base_url.get_untracked().trim().to_string();
		if base_url.is_empty() {
			self.error.set(Some("ベースURLを入力してください".into()));
			return;
		}
		if !(base_url.starts_with("http://") || base_url.starts_with("https://")) {
			self.error.set(Some(
				"ベースURLは http:// または https:// で始まる必要があります".into(),
			));
			return;
		}
		let token = self.new_token.get_untracked();
		let session = self.active_session.get_untracked();
		let headers = providers::preset_headers(self.new_preset.get_untracked(), session.as_deref());
		self.fetching_models.set(true);
		self.error.set(None);
		let (tx, rx) = tokio::sync::oneshot::channel();
		std::thread::spawn(move || {
			let result = agent::openai::fetch_models(&base_url, &token, &headers);
			let _ = tx.send(result);
		});
		let ctrl = self.clone();
		let owner = self.owner;
		owner.run(move || {
			spawn(async move {
				let result = rx
					.await
					.unwrap_or_else(|_| Err("モデル一覧の取得結果を受け取れませんでした".into()));
				ctrl.fetching_models.set(false);
				match result {
					Ok(models) if models.is_empty() => {
						if ctrl.show_register.get_untracked() {
							ctrl.error.set(Some("モデルが見つかりませんでした".into()));
						}
					}
					Ok(models) => {
						ctrl.new_models.set(models.join(", "));
						ctrl.error.set(None);
					}
					Err(error) => {
						if ctrl.show_register.get_untracked() {
							ctrl.error.set(Some(error));
						}
					}
				}
			});
		});
	}

	/// Closes the provider registration dialog, discarding the form.
	pub(super) fn close_register(&self) {
		batch(|| {
			self.show_register.set(false);
			self.editing_provider.set(None);
			self.confirm_delete.set(None);
			self.clear_provider_form();
			self.error.set(None);
		});
	}

	/// Registers a new provider profile (or saves the edited one) from the
	/// form, updates the selection and saves the profiles. Closes the dialog
	/// on success.
	pub(super) fn register_provider(&self) {
		let name = self.new_name.get_untracked();
		let base_url = self.new_base_url.get_untracked();
		let token = self.new_token.get_untracked();
		let models = self.new_models.get_untracked();
		let api = self.new_api.get_untracked();
		let preset = self.new_preset.get_untracked();
		match providers::profile_from_form(&name, &base_url, &token, &models, api, preset) {
			Ok(mut profile) => {
				let editing = self.editing_provider.get_untracked();
				let mut list = self.profiles.get_untracked();
				// Editing keeps the provider's on/off state.
				if let Some(old_name) = &editing
					&& let Some(existing) =
						list.iter().find(|p| p.name.eq_ignore_ascii_case(old_name))
				{
					profile.enabled = existing.enabled;
				}
				if let Some(old_name) = &editing {
					let renamed = !old_name.eq_ignore_ascii_case(&profile.name);
					if renamed
						&& list
							.iter()
							.any(|p| p.name.eq_ignore_ascii_case(&profile.name))
					{
						self.error.set(Some(format!(
							"「{}」は既に登録されています",
							profile.name.trim()
						)));
						return;
					}
					// Replace in place so renaming keeps the provider's position.
					if let Some(index) = list
						.iter()
						.position(|p| p.name.eq_ignore_ascii_case(old_name))
					{
						list[index] = profile.clone();
					} else {
						providers::upsert(&mut list, profile.clone());
					}
				} else {
					providers::upsert(&mut list, profile.clone());
				}
				let selected = self.selected_provider.get_untracked();
				let editing_selected = editing
					.as_deref()
					.is_some_and(|old_name| selected.as_deref() == Some(old_name));
				batch(|| {
					self.profiles.set(list);
					if editing_selected {
						self.selected_provider.set(Some(profile.name.clone()));
						let model = profile.resolve_model(&self.selected_model.get_untracked());
						self.selected_model.set(model);
						self.provider_model_filter.set(String::new());
					} else if editing.is_none() {
						// A newly registered provider is selected with its first model.
						self.selected_provider.set(Some(profile.name.clone()));
						self.selected_model
							.set(profile.models.first().cloned().unwrap_or_default());
						self.provider_model_filter.set(String::new());
					}
					self.show_register.set(false);
					self.editing_provider.set(None);
					self.confirm_delete.set(None);
					self.clear_provider_form();
					self.error.set(None);
				});
				self.save_profiles();
				self.save_session();
				self.reconcile_model_settings();
			}
			Err(error) => self.error.set(Some(error)),
		}
	}

	/// The API kind, endpoint, token, model and extra headers of the selected
	/// provider for a one-shot helper request (`None`: the headless-test Mock).
	fn active_helper_endpoint(
		&self,
	) -> Result<
		Option<(
			ProviderApi,
			String,
			String,
			String,
			Vec<(String, String)>,
		)>,
		String,
	> {
		match self.selected_provider.get_untracked() {
			None if self.mock_available => Ok(None),
			None => Err(
				"プロバイダが選択されていません。設定の「プロバイダー」タブで登録・選択してください。"
					.into(),
			),
			Some(name) => {
				let profiles = self.profiles.get_untracked();
				let profile = profiles
					.iter()
					.find(|p| p.name == name)
					.ok_or_else(|| format!("プロバイダが見つかりません: {name}"))?;
				if !profile.enabled {
					return Err(format!("プロバイダはオフになっています: {name}"));
				}
				let model = profile.resolve_model(&self.selected_model.get_untracked());
				let session = self.active_session.get_untracked();
				let headers = providers::request_headers(profile, session.as_deref());
				Ok(Some((
					profile.api,
					profile.base_url.clone(),
					profile.token.clone(),
					model,
					headers,
				)))
			}
		}
	}

	/// Builds the provider of the current selection. The workspace's
	/// `AGENTS.md` and the user/workspace skill catalog are read here, before
	/// each turn, and passed to the model. The built-in Mock provider is only
	/// available in headless tests.
	fn active_provider(&self) -> Result<Box<dyn AgentProvider>, String> {
		let mode = self.mode.get_untracked();
		match self.selected_provider.get_untracked() {
			None if self.mock_available => {
				Ok(Box::new(agent::mock::MockProvider::new(mode)))
			}
			None => Err(
				"プロバイダが選択されていません。設定の「プロバイダー」タブで登録・選択してください。"
					.into(),
			),
			Some(name) => {
				let profiles = self.profiles.get_untracked();
				let profile = profiles
					.iter()
					.find(|p| p.name == name)
					.ok_or_else(|| format!("プロバイダが見つかりません: {name}"))?;
				if !profile.enabled {
					return Err(format!("プロバイダはオフになっています: {name}"));
				}
				let model = profile.resolve_model(&self.selected_model.get_untracked());
				let workspace = self
					.workspace
					.get_untracked()
					.and_then(|root| Workspace::open(&root).ok());
				let agents_md = workspace
					.as_ref()
					.and_then(Workspace::agents_md)
					.map(|text| truncate(&text, 20_000));
				let home = storage::home_dir();
				let skills = SkillCatalog::discover(
					home.as_deref(),
					workspace.as_ref().map(Workspace::root),
				);
				let skills_catalog = skills.prompt_section();
				let session = self.active_session.get_untracked();
				let extra_headers = providers::request_headers(profile, session.as_deref());
				let config = ProviderConfig {
					base_url: profile.base_url.clone(),
					api_key: profile.token.clone(),
					model,
					agents_md,
					skills_catalog,
					prompt_settings: self.prompt_settings.get_untracked(),
					mode,
					extra_headers,
				};
				let provider: Box<dyn AgentProvider> = match profile.api {
					ProviderApi::OpenAICompatible => {
						Box::new(agent::responses::ResponsesProvider::new(config))
					}
				};
				Ok(provider)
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
		let skills =
			SkillCatalog::discover(home.as_deref(), workspace.as_ref().map(Workspace::root));
		let skills_catalog = skills.prompt_section();
		context::system_tokens(
			settings,
			agents_md.as_deref(),
			skills_catalog.as_deref(),
			mode,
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
		let used = self.context_used_tokens();
		if !context::should_auto_compact(used, context::DEFAULT_CONTEXT_LIMIT_TOKENS) {
			return;
		}
		if !compact::can_compress(&self.conversation.get_untracked()) {
			return;
		}
		if let Err(error) = self.start_compaction() {
			self.error.set(Some(error));
		}
	}

	/// Summarizes the older prefix of the conversation in the background
	/// and replaces it with a `Summary` message on success.
	fn start_compaction(&self) -> Result<(), String> {
		if !compact::can_compress(&self.conversation.get_untracked()) {
			return Err("圧縮できる会話がありません。".into());
		}
		let endpoint = self.active_helper_endpoint()?;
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
			let result = match endpoint {
				None => Ok(compact::MOCK_SUMMARY.to_string()),
				Some((api, base_url, api_key, model, headers)) => {
					compact::summarize(api, &base_url, &api_key, &model, &headers, &messages)
				}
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
				self.proposals.set(Vec::new());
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
		if let Some(dir) = &self.data_dir {
			let _ = session::save_one(dir, session);
			let _ =
				session::save_index(dir, self.active_session.get_untracked().as_deref(), &store);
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

	/// Sends the composer's text as a user message.
	pub(super) fn send(&self) {
		if self.busy.get_untracked() {
			return;
		}
		let text = self.input_text.get_untracked().trim().to_string();
		if text.is_empty() {
			return;
		}
		if self.workspace.get_untracked().is_none() {
			self.error
				.set(Some("先にワークスペースを開いてください。".into()));
			return;
		}
		self.input_text.set(String::new());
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
		self.conversation
			.update(|messages| messages.push(ProviderMessage::User { content: text }));
		let messages = self.conversation.get_untracked();
		self.start_turn(messages);
		self.save_session();
		if first_user_message {
			self.request_session_title(user_text);
		}
	}

	/// Starts a background mini-model request for a session title. The
	/// result updates the stored session by id (even if the user switched
	/// sessions meanwhile); failures leave the fallback title in place.
	fn request_session_title(&self, user_text: String) {
		let Some(selection) = self.effective_title_model() else {
			return;
		};
		let Some(session_id) = self.active_session.get_untracked() else {
			return;
		};
		let profiles = self.profiles.get_untracked();
		let Some(profile) = profiles
			.iter()
			.find(|profile| profile.name == selection.provider && profile.enabled)
		else {
			return;
		};
		let api = profile.api;
		let base_url = profile.base_url.clone();
		let api_key = profile.token.clone();
		let extra_headers = providers::request_headers(profile, Some(session_id.as_str()));
		let model = selection.model;
		let (tx, rx) = tokio::sync::oneshot::channel();
		std::thread::spawn(move || {
			let result = title::generate_title(
				api,
				&base_url,
				&api_key,
				&model,
				&extra_headers,
				&user_text,
			);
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
		if let Some(dir) = &self.data_dir {
			let _ = session::save_one(dir, &store[index]);
			let _ = session::save_index(dir, active.as_deref(), &store);
		}
		drop(store);
		self.sessions.set(metas);
	}

	/// Stops the current turn. Pending proposals are rejected without being
	/// applied, and their tool calls are answered so the conversation stays
	/// valid for the next message.
	pub(super) fn stop(&self) {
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
						};
						messages.push(ProviderMessage::Tool {
							call_id: proposal.call_id.clone(),
							content: cancelled.into(),
						});
					}
				});
			}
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
		let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
		std::thread::spawn(move || provider.stream_turn(&messages, cancel, tx));
		self.busy.set(true);
		self.error.set(None);

		let ctrl = self.clone();
		let owner = self.owner;
		owner.run(move || {
			spawn(async move {
				let mut assistant_open = false;
				while let Some(event) = rx.recv().await {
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
							ctrl.handle_tool_calls(calls);
							ctrl.save_session();
							return;
						}
						ProviderEvent::Done => {
							ctrl.busy.set(false);
							ctrl.cancel.borrow_mut().take();
							ctrl.save_session();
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
					&& !ctrl
						.proposals
						.get_untracked()
						.iter()
						.any(|p| p.status == ProposalStatus::Pending)
				{
					ctrl.busy.set(false);
					ctrl.save_session();
					ctrl.maybe_auto_compact();
				}
			});
		});
	}

	/// Runs the tools a model turn asked for: read-only ones immediately,
	/// mutating ones as proposals awaiting approval.
	fn handle_tool_calls(&self, calls: Vec<ToolCall>) {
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
				"list_files" => {
					let path = arg("path");
					let output = match workspace.list(path.as_deref()) {
						Ok(files) if files.is_empty() => "(ファイルはありません)".to_string(),
						Ok(files) => files.join("\n"),
						Err(error) => format!("Error: {error}"),
					};
					results.push((call.id, output));
				}
				"read_file" => {
					let path = match arg("path") {
						Some(path) => path,
						None => {
							results.push((call.id, "Error: path が必要です".into()));
							continue;
						}
					};
					let output = match workspace.read(&path) {
						Ok(Some(content)) => truncate(&content, 20_000),
						Ok(None) => format!("Error: ファイルが見つかりません: {path}"),
						Err(error) => format!("Error: {error}"),
					};
					results.push((call.id, output));
				}
				"read_skill" => {
					let Some(name) = arg("name") else {
						results.push((call.id, "Error: name が必要です".into()));
						continue;
					};
					let path = arg("path");
					let home = storage::home_dir();
					let skills = SkillCatalog::discover(home.as_deref(), Some(workspace.root()));
					let output = match skills.read(&name, path.as_deref()) {
						Ok(content) => content,
						Err(error) => format!("Error: {error}"),
					};
					results.push((call.id, output));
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
		let Some(session_id) = self.active_session.get_untracked() else {
			return;
		};
		let profiles = self.profiles.get_untracked();
		let Some(profile) = profiles
			.iter()
			.find(|profile| profile.name == selection.provider && profile.enabled)
		else {
			return;
		};
		let api = profile.api;
		let base_url = profile.base_url.clone();
		let api_key = profile.token.clone();
		let extra_headers = providers::request_headers(profile, Some(session_id.as_str()));
		let model = selection.model;
		let proposal_id = proposal.id;
		let proposal_for_judge = proposal.clone();
		let (tx, rx) = tokio::sync::oneshot::channel();
		std::thread::spawn(move || {
			let result = approval::judge_action(
				api,
				&base_url,
				&api_key,
				&model,
				&extra_headers,
				&proposal_for_judge,
			);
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
				let (tx, rx) = tokio::sync::oneshot::channel();
				std::thread::spawn(move || {
					let result = workspace.run_command(&command, Duration::from_secs(120));
					let _ = tx.send(result);
				});
				let ctrl = self.clone();
				let owner = self.owner;
				owner.run(move || {
					spawn(async move {
						let result = rx
							.await
							.unwrap_or_else(|_| Err("コマンドの結果を受け取れませんでした".into()));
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
