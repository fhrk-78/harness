//! One-shot Chat-mode completion (no tools) for small helper-model tasks
//! such as session titles, approval risk judgement and context compression.
//! Nothing here depends on NSH.

use std::collections::BTreeMap;

/// Sends one user prompt to `model` in Chat mode (no tools, default chat
/// prompt) through the provider and returns the response text.
pub(crate) fn complete_text(
	provider_key: &str,
	model: &str,
	api_keys: &BTreeMap<String, String>,
	prompt: &str,
) -> Result<String, String> {
	super::genai_provider::complete_text(provider_key, model, api_keys, prompt)
}
