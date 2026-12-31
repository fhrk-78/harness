//! Settings: mode, approval policy, theme, fonts, skills, model choices and prompt segments.

use super::*;

impl Controller {
	/// Switches between Action mode (tools offered) and Chat mode (no tools).
	pub(in crate::ui) fn select_mode(&self, mode: AgentMode) {
		if self.mode.get_untracked() == mode {
			return;
		}
		self.mode.set(mode);
		self.save_session();
	}

	/// Switches the approval policy of the active session and saves it.
	pub(in crate::ui) fn select_approval_policy(&self, policy: ApprovalPolicy) {
		if self.approval_policy.get_untracked() == policy {
			return;
		}
		self.approval_policy.set(policy);
		self.save_session();
	}

	/// Normalizes a helper model selection to a known provider key and
	/// trimmed model name (genai adapter or registered custom provider).
	pub(super) fn valid_model_choice(&self, selection: Option<ModelChoice>) -> Option<ModelChoice> {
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
	pub(super) fn selectable_model_choice(
		&self,
		selection: Option<ModelChoice>,
	) -> Option<ModelChoice> {
		let choice = self.valid_model_choice(selection)?;
		self.provider_key_enabled_untracked(&choice.provider)
			.then_some(choice)
	}

	/// Selects the mini model used for session titles (`None`: derive from
	/// the first user message) and saves the setting.
	pub(in crate::ui) fn select_title_model(&self, selection: Option<ModelChoice>) {
		let selection = self.selectable_model_choice(selection);
		self.title_model.set(selection);
		self.save_settings();
	}

	/// Selects the mini model used for Auto approval risk judgement (`None`:
	/// fall back to manual approval) and saves the setting.
	pub(in crate::ui) fn select_judge_model(&self, selection: Option<ModelChoice>) {
		let selection = self.selectable_model_choice(selection);
		self.judge_model.set(selection);
		self.save_settings();
	}

	/// Turns automatic context compression on/off and saves the setting.
	pub(in crate::ui) fn select_auto_compact(&self, enabled: bool) {
		if self.auto_compact.get_untracked() == enabled {
			return;
		}
		self.auto_compact.set(enabled);
		self.save_settings();
	}

	/// Turns OS response notifications on/off and saves the setting.
	pub(in crate::ui) fn select_notify_response(&self, enabled: bool) {
		if self.notify_response.get_untracked() == enabled {
			return;
		}
		self.notify_response.set(enabled);
		self.save_settings();
	}

	/// Whether the app runs in the terminal (TUI) idiom.
	pub(in crate::ui) fn is_terminal_idiom() -> bool {
		nsh_core::element::idiom() == nsh_core::platform::Idiom::Terminal
	}

	/// The send key in effect: TUI always sends with Enter because terminals
	/// cannot reliably distinguish Ctrl+Enter.
	pub(in crate::ui) fn effective_send_key(&self) -> SendKey {
		self.send_key.get().effective(Self::is_terminal_idiom())
	}

	/// Selects which key sends a chat message and saves the setting. The
	/// Ctrl+Enter choice is unavailable in the TUI.
	pub(in crate::ui) fn select_send_key(&self, send_key: SendKey) {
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
	pub(in crate::ui) fn select_theme_mode(&self, theme_mode: ThemeMode) {
		if self.theme_mode.get_untracked() == theme_mode {
			return;
		}
		self.theme_mode.set(theme_mode);
		set_color_scheme(theme_appearance(theme_mode));
		self.save_settings();
	}

	/// The languages the app's selector offers: the listed languages plus
	/// any extra tag the app's `locales/` files carry.
	pub(in crate::ui) fn language_options(&self) -> Vec<localization::Language> {
		localization::options(&available_locales())
	}

	/// The language tag the app currently shows its text in: the one chosen
	/// in the settings, else the first of the user's preferred languages the
	/// app offers, else English.
	pub(in crate::ui) fn shown_language(&self) -> String {
		let available: Vec<String> = available_locales();
		if let Some(chosen) = self.language.get()
			&& localization::is_available(&chosen, &available)
		{
			return chosen;
		}
		let preferred: Vec<String> = nsh_core::element::locale_settings()
			.languages
			.iter()
			.map(|locale| locale.as_str().to_string())
			.collect();
		localization::match_tag(preferred.iter().map(String::as_str), &available)
			.unwrap_or_else(|| localization::DEFAULT_LOCALE.to_string())
	}

	/// The text the language selector's trigger shows: the shown language's
	/// own name (`日本語`, `English`).
	pub(in crate::ui) fn language_trigger_label(&self) -> String {
		let shown = self.shown_language();
		match self
			.language_options()
			.into_iter()
			.find(|language| language.tag == shown)
		{
			Some(language) => language.display_name().to_string(),
			None => shown,
		}
	}

	/// Selects the language the app shows its text in and saves it. `None`
	/// follows the user's preferred languages again.
	pub(in crate::ui) fn select_language(&self, language: Option<String>) {
		let language = language
			.map(|tag| tag.trim().to_string())
			.filter(|tag| !tag.is_empty());
		if self.language.get_untracked() == language {
			return;
		}
		self.language.set(language);
		self.apply_language();
		self.save_settings();
	}

	/// Applies the chosen language to NSH's `t!` texts (and the layout
	/// direction and number formatting that follow the shown language):
	/// `None` follows the user's preferred languages again.
	pub(in crate::ui) fn apply_language(&self) {
		let locale = self
			.language
			.get_untracked()
			.and_then(|tag| nsh_core::platform::Locale::parse(&tag));
		set_locale(locale);
	}

	/// Sets the custom UI font family stack (committed on blur / Enter) and
	/// applies it at once. Blank restores the system font.
	pub(in crate::ui) fn commit_ui_font_family(&self) {
		let family = self.ui_font_family_draft.get_untracked().trim().to_string();
		self.ui_font_family_draft.set(family.clone());
		if self.ui_font_family.get_untracked() == family {
			return;
		}
		self.ui_font_family.set(family);
		self.apply_font_settings();
		self.save_settings();
	}

	/// Sets the custom code font family stack (committed on blur / Enter) and
	/// applies it at once. Blank restores the default monospaced font.
	pub(in crate::ui) fn commit_code_font_family(&self) {
		let family = self
			.code_font_family_draft
			.get_untracked()
			.trim()
			.to_string();
		self.code_font_family_draft.set(family.clone());
		if self.code_font_family.get_untracked() == family {
			return;
		}
		self.code_font_family.set(family);
		self.apply_font_settings();
		self.save_settings();
	}

	/// Updates the UI font-size draft and shows a validation error while the
	/// text is invalid (valid text is applied when committed).
	pub(in crate::ui) fn set_ui_font_size_draft(&self, text: String) {
		self.ui_font_size_draft.set(text.clone());
		let error = parse_font_size(&text).err();
		if error != self.ui_font_size_error.get_untracked() {
			self.ui_font_size_error.set(error);
		}
	}

	/// Commits the UI font-size input: a valid number in points applies
	/// (blank restores the default); invalid text keeps the current size.
	pub(in crate::ui) fn commit_ui_font_size(&self) {
		match parse_font_size(&self.ui_font_size_draft.get_untracked()) {
			Ok(size) => {
				self.ui_font_size_error.set(None);
				self.ui_font_size_draft.set(format_font_size(size));
				if self.ui_font_size.get_untracked() == size {
					return;
				}
				self.ui_font_size.set(size);
				self.apply_font_settings();
				self.save_settings();
			}
			Err(error) => self.ui_font_size_error.set(Some(error)),
		}
	}

	/// Updates the code font-size draft like [`Self::set_ui_font_size_draft`].
	pub(in crate::ui) fn set_code_font_size_draft(&self, text: String) {
		self.code_font_size_draft.set(text.clone());
		let error = parse_font_size(&text).err();
		if error != self.code_font_size_error.get_untracked() {
			self.code_font_size_error.set(error);
		}
	}

	/// Commits the code font-size input like [`Self::commit_ui_font_size`].
	pub(in crate::ui) fn commit_code_font_size(&self) {
		match parse_font_size(&self.code_font_size_draft.get_untracked()) {
			Ok(size) => {
				self.code_font_size_error.set(None);
				self.code_font_size_draft.set(format_font_size(size));
				if self.code_font_size.get_untracked() == size {
					return;
				}
				self.code_font_size.set(size);
				self.apply_font_settings();
				self.save_settings();
			}
			Err(error) => self.code_font_size_error.set(Some(error)),
		}
	}

	/// Applies the custom UI / code font families and the UI text size:
	/// the families go in the theme's `font-sans` / `font-mono` tokens (which
	/// the core's default font, `TextView` and `DiffView` read), and a custom
	/// UI size sets the core's text scale (unset follows the system's).
	pub(in crate::ui) fn apply_font_settings(&self) {
		let mut tokens = (*self.base_tokens).clone();
		if let Some(family) = apply_font_family(&self.ui_font_family.get_untracked()) {
			tokens.set_font(nsh_core::element::FONT_SANS, family);
		}
		if let Some(family) = apply_font_family(&self.code_font_family.get_untracked()) {
			tokens.set_font(nsh_core::element::FONT_MONO, family);
		}
		nsh_core::element::set_tokens(tokens);
		match self.ui_font_size.get_untracked() {
			Some(size) => set_font_scale(Some(size / settings::UI_DEFAULT_FONT_SIZE_PT)),
			None => set_font_scale(None),
		}
	}

	/// The skills currently discovered for the active workspace (including
	/// disabled ones, for the skills settings tab).
	pub(in crate::ui) fn discovered_skills(&self) -> SkillCatalog {
		let home = storage::home_dir();
		let workspace = self.workspace.get();
		SkillCatalog::discover(
			home.as_deref(),
			workspace.as_deref().map(std::path::Path::new),
		)
	}

	/// Turns a skill on/off and saves the setting. Disabled skills are left
	/// out of the skill catalog and `read_skill`.
	pub(in crate::ui) fn toggle_skill(&self, name: &str) {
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

	/// The configured model when its provider is enabled.
	pub(super) fn effective_model_choice(
		&self,
		signal: Signal<Option<ModelChoice>>,
	) -> Option<ModelChoice> {
		let selection = self.valid_model_choice(signal.get_untracked())?;
		self.provider_key_enabled_untracked(&selection.provider)
			.then_some(selection)
	}

	pub(super) fn effective_title_model(&self) -> Option<ModelChoice> {
		self.effective_model_choice(self.title_model)
	}

	pub(super) fn effective_judge_model(&self) -> Option<ModelChoice> {
		self.effective_model_choice(self.judge_model)
	}

	/// Normalizes configured helper models, clearing unknown provider keys.
	pub(super) fn reconcile_model_settings(&self) {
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
	pub(super) fn save_settings(&self) {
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
			ui_font_family: apply_font_family(&self.ui_font_family.get_untracked())
				.map(str::to_string),
			ui_font_size: self.ui_font_size.get_untracked(),
			code_font_family: apply_font_family(&self.code_font_family.get_untracked())
				.map(str::to_string),
			code_font_size: self.code_font_size.get_untracked(),
			language: self.language.get_untracked(),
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

	/// Opens the settings dialog on its first tab (全般).
	pub(in crate::ui) fn open_settings(&self) {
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
			self.ui_font_size_draft
				.set(format_font_size(self.ui_font_size.get_untracked()));
			self.code_font_size_draft
				.set(format_font_size(self.code_font_size.get_untracked()));
			self.ui_font_family_draft
				.set(self.ui_font_family.get_untracked());
			self.code_font_family_draft
				.set(self.code_font_family.get_untracked());
			self.ui_font_size_error.set(None);
			self.code_font_size_error.set(None);
		});
	}

	/// Closes the settings dialog.
	pub(in crate::ui) fn close_settings(&self) {
		batch(|| {
			self.show_settings.set(false);
			self.revealed_api_keys.set(BTreeSet::new());
			self.edit_mcp_target.set(None);
			self.edit_mcp_error.set(None);
			self.error.set(None);
		});
	}

	/// Advances the first-launch onboarding screen to its next step, or
	/// finishes it after the last one. Finishing writes the chosen theme,
	/// send key and response notifications to the app's storage so later
	/// launches skip the screen, and saves the settings file too.
	pub(in crate::ui) fn onboarding_next(&self) {
		let Some(step) = self.onboarding.get_untracked() else {
			return;
		};
		match step.next() {
			Some(next) => self.onboarding.set(Some(next)),
			None => self.finish_onboarding(),
		}
	}

	/// Steps the onboarding screen back to the previous step; ignored on the
	/// first step.
	pub(in crate::ui) fn onboarding_back(&self) {
		let Some(step) = self.onboarding.get_untracked() else {
			return;
		};
		let previous = OnboardingStep::ALL
			.iter()
			.position(|candidate| *candidate == step)
			.and_then(|index| index.checked_sub(1))
			.and_then(|index| OnboardingStep::ALL.get(index))
			.copied();
		if let Some(previous) = previous {
			self.onboarding.set(Some(previous));
		}
	}

	/// Leaves the onboarding screen from its final step, keeping the choices
	/// made so far (the theme, send key and response notifications already
	/// applied as they were picked).
	pub(in crate::ui) fn finish_onboarding(&self) {
		let choices = settings::OnboardingSettings {
			theme_mode: self.theme_mode.get_untracked(),
			send_key: self.send_key.get_untracked(),
			notify_response: self.notify_response.get_untracked(),
			..Default::default()
		};
		let _ = nsh_core::storage::Storage::set_item(
			settings::ONBOARDING_STORAGE_KEY,
			settings::onboarding_to_json(&choices),
		);
		self.save_settings();
		self.onboarding.set(None);
	}

	/// Appends a new user system prompt segment (title + content) and saves it.
	pub(in crate::ui) fn add_prompt_segment(&self) {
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
	pub(in crate::ui) fn remove_prompt_segment(&self, index: usize) {
		let mut settings = self.prompt_settings.get_untracked();
		if index >= settings.segments.len() {
			return;
		}
		settings.segments.remove(index);
		self.prompt_settings.set(settings);
		self.save_system_prompt();
	}

	/// Toggles the user system prompt segment at `index` on/off and saves it.
	pub(in crate::ui) fn toggle_prompt_segment(&self, index: usize) {
		self.prompt_settings.update(|settings| {
			if let Some(segment) = settings.segments.get_mut(index) {
				segment.enabled = !segment.enabled;
			}
		});
		self.save_system_prompt();
	}

	/// Toggles the built-in system prompt segment with `id` on/off and saves it.
	pub(in crate::ui) fn toggle_default_prompt_segment(&self, id: &str) {
		self.prompt_settings
			.update(|settings| settings.toggle_default(id));
		self.save_system_prompt();
	}

	/// Saves the system prompt settings into the app's data directory.
	pub(super) fn save_system_prompt(&self) {
		let Some(dir) = &self.data_dir else {
			return;
		};
		if let Err(error) = system_prompt::save(dir, &self.prompt_settings.get_untracked()) {
			self.error.set(Some(error));
		}
	}
}
