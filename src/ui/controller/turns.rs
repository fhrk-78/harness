//! Chat turns: provider building, context tokens, compaction, notifications and cancellation.

use super::*;

impl Controller {
	/// Resolves a provider key (genai or `custom:<id>`) and model into a
	/// one-shot completion target, checking that the provider is enabled.
	pub(super) fn make_completion_target(
		&self,
		provider_key: &str,
		model: &str,
	) -> Result<CompletionTarget, String> {
		if let Some(id) = custom_provider::provider_id_from_key(provider_key) {
			let provider = self
				.custom_provider_untracked(id)
				.ok_or_else(|| t!("chat.provider_not_found", provider = provider_key))?;
			if !provider.enabled {
				return Err(t!("chat.provider_disabled", provider = provider.name));
			}
			let model = model.trim();
			if model.is_empty() {
				return Err(t!("chat.model_not_selected"));
			}
			return Ok(CompletionTarget {
				provider_key: custom_provider::provider_key(id),
				model: model.to_string(),
				api_keys: self.provider_api_keys.get_untracked(),
				custom_endpoint: Some(CustomEndpoint {
					base_url: provider.base_url,
					api_key: provider.api_key,
					api: provider.api,
				}),
			});
		}
		let kind = genai_provider::parse_adapter_key(provider_key)
			.ok_or_else(|| t!("chat.provider_not_found", provider = provider_key))?;
		if !self.provider_enabled_untracked(kind) {
			return Err(t!("chat.provider_disabled", provider = kind.as_str()));
		}
		let model = model.trim();
		if model.is_empty() {
			return Err(t!("chat.model_not_selected"));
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
	pub(super) fn active_helper_target(&self) -> Result<Option<CompletionTarget>, String> {
		match self.selected_provider.get_untracked() {
			None if self.mock_available => Ok(None),
			None => Err(t!("chat.provider_not_selected").into()),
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
	pub(super) fn active_provider(&self) -> Result<Box<dyn AgentProvider>, String> {
		self.build_provider(ToolScope::All)
	}

	/// Builds the provider for a read-only sub-agent turn: the same model,
	/// keys and prompts, but only the read-only tools are offered (and no MCP
	/// tools).
	pub(super) fn subagent_provider(&self) -> Result<Box<dyn AgentProvider>, String> {
		self.build_provider(ToolScope::ReadOnly)
	}

	pub(super) fn build_provider(
		&self,
		tool_scope: ToolScope,
	) -> Result<Box<dyn AgentProvider>, String> {
		let mode = self.mode.get_untracked();
		match self.selected_provider.get_untracked() {
			None if self.mock_available => Ok(Box::new(
				agent::mock::MockProvider::new(mode).with_scope(tool_scope),
			)),
			None => Err(t!("chat.provider_not_selected").into()),
			Some(key) => {
				let model = self.selected_model.get_untracked().trim().to_string();
				if model.is_empty() {
					return Err(t!("chat.model_not_selected"));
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
							.ok_or_else(|| t!("chat.provider_not_found", provider = key))?;
						if !provider.enabled {
							return Err(t!("chat.provider_disabled", provider = provider.name));
						}
						(
							genai_provider::custom_adapter_kind(provider.api),
							Some(CustomEndpoint {
								base_url: provider.base_url,
								api_key: provider.api_key,
								api: provider.api,
							}),
						)
					} else {
						let kind = genai_provider::parse_adapter_key(&key)
							.ok_or_else(|| t!("chat.provider_not_found", provider = key))?;
						if !self.provider_enabled_untracked(kind) {
							return Err(t!("chat.provider_disabled", provider = kind.as_str()));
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
					goal: self.goal.get_untracked(),
					todos: self.todos.get_untracked(),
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
	pub(in crate::ui) fn system_prompt_tokens(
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
		let skills =
			SkillCatalog::discover(home.as_deref(), workspace.as_ref().map(Workspace::root))
				.without(&disabled_skills);
		let skills_catalog = skills.prompt_section();
		let mcp_tools = agent::mcp_tool_specs(&self.mcp_tool_specs());
		context::system_tokens_with_state(
			settings,
			agents_md.as_deref(),
			skills_catalog.as_deref(),
			mode,
			&mcp_tools,
			system_prompt::PromptState {
				goal: self.goal.get().as_deref(),
				todos: &self.todos.get(),
			},
		)
	}

	/// The selected model's maximum context window in tokens. Only custom
	/// providers expose this metadata; genai providers, missing models and
	/// models without a fetched context length disable the context display.
	pub(in crate::ui) fn context_limit_tokens(&self) -> Option<usize> {
		context_limit_for(
			&self.custom_providers.get(),
			self.selected_provider.get().as_deref(),
			&self.selected_model.get(),
		)
	}

	/// Estimated tokens of the system prompt and the active conversation.
	pub(super) fn context_used_tokens(&self) -> usize {
		let workspace = self.workspace.get_untracked();
		let settings = self.prompt_settings.get_untracked();
		let mode = self.mode.get_untracked();
		let system_tokens = self.system_prompt_tokens(workspace.as_deref(), &settings, mode);
		system_tokens.saturating_add(context::messages_tokens(&self.conversation.get_untracked()))
	}

	/// Compresses older conversation messages into a summary, keeping the
	/// most recent messages. Only idle turns with older messages compress.
	pub(in crate::ui) fn compact_context(&self) {
		if self.compacting.get_untracked() {
			return;
		}
		if self.busy.get_untracked() {
			self.error.set(Some(t!("chat.compact_busy")));
			return;
		}
		if let Err(error) = self.start_compaction() {
			self.error.set(Some(error));
		}
	}

	/// Starts automatic compression after a turn ends when enabled and the
	/// estimated context usage has reached the threshold.
	pub(super) fn maybe_auto_compact(&self) {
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
	pub(super) fn notify_user(&self, id: String, body: String) {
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

	pub(super) fn session_notification_id(&self, prefix: &str) -> String {
		format!(
			"{prefix}-{}",
			self.active_session
				.get_untracked()
				.unwrap_or_else(|| "current".to_string())
		)
	}

	/// Shows an OS notification with the latest agent response after a
	/// completed response when enabled.
	pub(super) fn maybe_notify_response(&self) {
		if !self.notify_response.get_untracked() || Self::is_terminal_idiom() {
			return;
		}
		let session_title = self.current_conversation_title();
		let preview = notification_preview(&self.conversation.get_untracked());
		let body = notification_body(&session_title, preview, &t!("notify.response_done"));
		self.notify_user(self.session_notification_id("response"), body);
	}

	/// Shows an OS notification when the agent asks the user a clarifying
	/// question (`ask_user`) and notifications are enabled.
	pub(super) fn maybe_notify_question(&self, questions: &[String]) {
		if !self.notify_response.get_untracked() || Self::is_terminal_idiom() {
			return;
		}
		let session_title = self.current_conversation_title();
		let preview = collapse_preview(&questions.join(" / "), 120);
		let body = notification_body(&session_title, preview, &t!("notify.question"));
		self.notify_user(self.session_notification_id("question"), body);
	}

	/// Summarizes the older prefix of the conversation in the background
	/// and replaces it with a `Summary` message on success.
	pub(super) fn start_compaction(&self) -> Result<(), String> {
		if !compact::can_compress(&self.conversation.get_untracked()) {
			return Err(t!("chat.compact_nothing"));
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
					.unwrap_or_else(|_| Err(t!("chat.compact_receive_failed")));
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
							ctrl.tool_group_pages.set(BTreeMap::new());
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
							ctrl.error
								.set(Some(t!("chat.compact_failed", error = error)));
						});
					}
				}
			});
		});
		Ok(())
	}

	/// What the agent is doing right now for the chat header's status: the
	/// model's reply streaming (`応答中`), a tool call executing (`ツール実行中`)
	/// or nothing (idle, compaction, or waiting for the user's approval or
	/// answer).
	pub(in crate::ui) fn agent_status(&self) -> Option<AgentStatus> {
		let tools_running = self.tool_running.get()
			|| self
				.proposals
				.get()
				.iter()
				.any(|proposal| proposal.status == ProposalStatus::Running);
		agent_status(self.streaming.get(), tools_running)
	}
	/// Cancels the in-flight worker (if any) and ignores its late events.
	pub(super) fn cancel_active(&self) {
		if let Some(flag) = self.cancel.borrow_mut().take() {
			flag.store(true, Ordering::SeqCst);
		}
		self.compacting.set(false);
		self.streaming.set(false);
		self.tool_running.set(false);
		self.generation.set(self.generation.get() + 1);
		self.subagent_manager.cancel_all();
		self.refresh_subagents();
	}
}
