//! One-shot Chat-mode completion (no tools) for small helper-model tasks
//! such as session titles, approval risk judgement and context compression.
//! Nothing here depends on NSH.

use super::CompletionTarget;

/// Sends one user prompt to the target model in Chat mode (no tools, default
/// chat prompt) through the provider and returns the response text.
pub(crate) fn complete_text(
	target: &CompletionTarget,
	prompt: &str,
) -> Result<String, String> {
	super::genai_provider::complete_text(target, prompt)
}
