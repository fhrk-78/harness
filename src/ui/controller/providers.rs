//! Provider verification, model catalogs and model selection (genai adapters).

use super::*;

impl Controller {
	/// Resolves the provider key and model saved in a session against the
	/// genai and custom providers; an unknown or disabled provider falls
	/// back to none.
	pub(super) fn resolve_provider_selection(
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

	pub(super) fn provider_enabled_from(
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
	pub(in crate::ui) fn provider_enabled(&self, kind: AdapterKind) -> bool {
		let overrides = self.provider_enabled.get();
		let keys = self.provider_api_keys.get();
		Self::provider_enabled_from(&overrides, &keys, self.mock_available, kind)
	}

	pub(super) fn provider_enabled_untracked(&self, kind: AdapterKind) -> bool {
		let overrides = self.provider_enabled.get_untracked();
		let keys = self.provider_api_keys.get_untracked();
		Self::provider_enabled_from(&overrides, &keys, self.mock_available, kind)
	}

	pub(super) fn custom_provider_untracked(&self, id: &str) -> Option<CustomProviderConfig> {
		self.custom_providers
			.get_untracked()
			.iter()
			.find(|provider| provider.id == id)
			.cloned()
	}

	pub(super) fn custom_provider_enabled_untracked(&self, id: &str) -> bool {
		self.custom_providers
			.get_untracked()
			.iter()
			.any(|provider| provider.id == id && provider.enabled)
	}

	pub(super) fn provider_key_enabled_untracked(&self, key: &str) -> bool {
		if let Some(kind) = genai_provider::parse_adapter_key(key) {
			return self.provider_enabled_untracked(kind);
		}
		custom_provider::provider_id_from_key(key)
			.is_some_and(|id| self.custom_provider_enabled_untracked(id))
	}

	/// The display label for a stored provider key: the genai adapter label
	/// or the custom provider's name. Reactive for UI labels.
	pub(in crate::ui) fn provider_label(&self, key: &str) -> String {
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
	pub(in crate::ui) fn provider_api_key(&self, kind: AdapterKind) -> String {
		self.provider_api_keys
			.get()
			.get(kind.as_lower_str())
			.cloned()
			.unwrap_or_default()
	}

	/// The fetched model state for `kind` (tracks signals).
	pub(in crate::ui) fn provider_model_state(&self, kind: AdapterKind) -> ProviderModelState {
		self.provider_models
			.get()
			.get(kind.as_lower_str())
			.cloned()
			.unwrap_or_default()
	}

	/// Enabled providers (genai and custom) with their loaded models, for the
	/// model selectors.
	pub(in crate::ui) fn enabled_provider_models(&self) -> Vec<ProviderModels> {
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
	pub(in crate::ui) fn set_provider_api_key(&self, kind: AdapterKind, value: String) {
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
	pub(in crate::ui) fn toggle_provider(&self, kind: AdapterKind) {
		let key = kind.as_lower_str().to_string();
		let next = !self.provider_enabled_untracked(kind);
		let was_selected = self.selected_provider.get_untracked().as_deref() == Some(key.as_str());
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
	pub(in crate::ui) fn select_provider(&self, kind: AdapterKind) {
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
	pub(in crate::ui) fn select_model(&self, model: String) {
		self.selected_model.set(model);
		self.save_session();
	}

	/// Selects a provider key and one of its models in one step (used by the
	/// chat composer's grouped model selector and custom model rows).
	/// Disabled or unknown providers are ignored.
	pub(in crate::ui) fn select_provider_model(&self, provider: &str, model: String) {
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
	pub(super) fn refresh_enabled_provider_models(&self) {
		for &kind in genai_provider::all_adapters() {
			if self.provider_enabled_untracked(kind) {
				self.refresh_provider_models(kind);
			}
		}
	}

	/// Loads the model list of `kind` when it is enabled. Headless tests get a
	/// deterministic catalog; real runs ask genai's `all_model_names`.
	pub(in crate::ui) fn refresh_provider_models(&self, kind: AdapterKind) {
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
					.unwrap_or_else(|_| Err(t!("providers.models_receive_failed")));
				ctrl.apply_provider_models(&key, generation, result);
			});
		});
	}

	pub(super) fn apply_provider_models(
		&self,
		key: &str,
		generation: u64,
		result: Result<Vec<String>, String>,
	) {
		if self.provider_fetch_seqs.borrow().get(key).copied() != Some(generation) {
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
}
