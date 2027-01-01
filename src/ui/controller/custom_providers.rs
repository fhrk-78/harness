//! User-defined OpenAI-compatible providers: drafts, add/remove, model fetching.

use super::*;

impl Controller {
	/// Fetches models for every enabled custom provider on startup.
	pub(super) fn refresh_enabled_custom_provider_models(&self) {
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
	pub(in crate::ui) fn set_custom_provider_name(&self, value: &str) {
		batch(|| {
			self.new_custom_provider_name.set(value.to_string());
			self.custom_provider_error.set(None);
		});
	}

	/// Updates the draft base URL of the add-custom-provider form. The API
	/// shape is no longer guessed from the URL; it follows the dropdown
	/// (or a template).
	pub(in crate::ui) fn set_custom_provider_url(&self, value: &str) {
		batch(|| {
			self.new_custom_provider_url.set(value.to_string());
			self.custom_provider_error.set(None);
		});
	}

	/// Updates the API shape chosen in the add form's dropdown.
	pub(in crate::ui) fn set_custom_provider_api(&self, api: custom_provider::CustomProviderApi) {
		batch(|| {
			self.new_custom_provider_api.set(api);
			self.custom_provider_error.set(None);
		});
	}

	/// Updates the draft API key of the add-custom-provider form.
	pub(in crate::ui) fn set_custom_provider_key(&self, value: &str) {
		batch(|| {
			self.new_custom_provider_key.set(value.to_string());
			self.custom_provider_error.set(None);
		});
	}

	/// Clears the add-custom-provider form and its error.
	pub(in crate::ui) fn clear_custom_provider_draft(&self) {
		batch(|| {
			self.new_custom_provider_name.set(String::new());
			self.new_custom_provider_url.set(String::new());
			self.new_custom_provider_key.set(String::new());
			self.new_custom_provider_api
				.set(custom_provider::CustomProviderApi::OpenAi);
			self.custom_provider_error.set(None);
		});
	}

	/// Fills the custom provider add form from a template (name, base URL and
	/// API shape; the API key draft is left untouched).
	pub(in crate::ui) fn apply_custom_provider_template(
		&self,
		name: &str,
		base_url: &str,
		api: custom_provider::CustomProviderApi,
	) {
		batch(|| {
			self.new_custom_provider_name.set(name.to_string());
			self.new_custom_provider_url.set(base_url.to_string());
			self.new_custom_provider_api.set(api);
			self.custom_provider_error.set(None);
		});
	}

	/// Registers a new custom provider from the add form and fetches its
	/// `/models` metadata when it is enabled.
	pub(in crate::ui) fn add_custom_provider(&self) {
		let name = self
			.new_custom_provider_name
			.get_untracked()
			.trim()
			.to_string();
		if name.is_empty() {
			self.custom_provider_error
				.set(Some(t!("custom_providers.name_required")));
			return;
		}
		let base_url =
			match custom_provider::validate_base_url(&self.new_custom_provider_url.get_untracked())
			{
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
				.set(Some(t!("custom_providers.duplicate_name")));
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
		let api_key = self
			.new_custom_provider_key
			.get_untracked()
			.trim()
			.to_string();
		let api = self.new_custom_provider_api.get_untracked();
		let provider = CustomProviderConfig {
			id: id.clone(),
			name,
			base_url,
			api,
			api_key: api_key.clone(),
			enabled: true,
			models: Vec::new(),
			models_fetched_at: None,
		};
		batch(|| {
			self.custom_providers
				.update(|providers| providers.push(provider));
			self.custom_provider_key_drafts.update(|drafts| {
				drafts.insert(id.clone(), api_key);
			});
			self.new_custom_provider_name.set(String::new());
			self.new_custom_provider_url.set(String::new());
			self.new_custom_provider_key.set(String::new());
			self.new_custom_provider_api
				.set(custom_provider::CustomProviderApi::OpenAi);
			self.custom_provider_error.set(None);
		});
		self.save_settings();
		self.refresh_custom_provider_models(&id);
	}

	/// Removes a custom provider, its cached metadata and any selection.
	pub(in crate::ui) fn remove_custom_provider(&self, id: &str) {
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
	pub(in crate::ui) fn set_custom_provider_key_draft(&self, id: &str, value: &str) {
		self.custom_provider_key_drafts.update(|drafts| {
			drafts.insert(id.to_string(), value.to_string());
		});
	}

	/// The draft API key shown for a custom provider card.
	pub(in crate::ui) fn custom_provider_key_draft(&self, id: &str) -> String {
		self.custom_provider_key_drafts
			.get()
			.get(id)
			.cloned()
			.unwrap_or_default()
	}

	/// Writes the draft API key into the provider config; returns whether it
	/// changed.
	pub(super) fn sync_custom_provider_key_draft(&self, id: &str) -> bool {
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
	pub(in crate::ui) fn commit_custom_provider_api_key(&self, id: &str) {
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
	pub(in crate::ui) fn toggle_custom_provider(&self, id: &str) {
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
	pub(in crate::ui) fn select_custom_provider(&self, id: &str) {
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
	pub(in crate::ui) fn refresh_custom_provider_models(&self, id: &str) {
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
					if let Some(provider) = providers.iter_mut().find(|provider| provider.id == id)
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
		let api = provider.api;
		let id_owned = id.to_string();
		let generation = {
			let mut seqs = self.custom_provider_fetch_seqs.borrow_mut();
			let entry = seqs.entry(id_owned.clone()).or_insert(0);
			*entry += 1;
			*entry
		};
		let (tx, rx) = tokio::sync::oneshot::channel();
		std::thread::spawn(move || {
			let result = custom_provider::fetch_models(api, &base_url, &api_key);
			let _ = tx.send(result);
		});
		let ctrl = self.clone();
		let owner = self.owner;
		owner.run(move || {
			spawn(async move {
				let result = rx
					.await
					.unwrap_or_else(|_| Err(t!("providers.models_receive_failed")));
				ctrl.apply_custom_provider_models(&id_owned, generation, result);
			});
		});
	}

	pub(super) fn apply_custom_provider_models(
		&self,
		id: &str,
		generation: u64,
		result: Result<Vec<custom_provider::ModelMetadata>, String>,
	) {
		if self.custom_provider_fetch_seqs.borrow().get(id).copied() != Some(generation) {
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
	pub(super) fn ensure_custom_provider_model(&self, id: &str) {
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
}
