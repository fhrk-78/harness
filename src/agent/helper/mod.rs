//! One-shot helper-model tasks: sending a single Chat-mode prompt
//! (`complete_text`) and the features built on it — session titles
//! (`title`), approval risk judgement (`approval`) and context compression
//! (`compact`). Nothing here depends on NSH.

pub mod approval;
pub mod compact;
pub mod title;

use super::CompletionTarget;

/// Sends one user prompt to the target model in Chat mode (no tools, default
/// chat prompt) through the provider and returns the response text.
pub(crate) fn complete_text(target: &CompletionTarget, prompt: &str) -> Result<String, String> {
	super::genai_provider::complete_text(target, prompt)
}
