//! One-shot Chat-mode completion (no tools) for small helper-model tasks
//! such as session titles and approval risk judgement. Nothing here depends
//! on NSH.

use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use crate::providers::ApiFlavor;
use crate::system_prompt::PromptSettings;

use super::{AgentMode, AgentProvider, ProviderConfig, ProviderEvent, ProviderMessage};

/// Sends one user prompt to `model` in Chat mode (no tools, default chat
/// prompt) and returns the streamed text.
pub(crate) fn complete_text(
	api: ApiFlavor,
	base_url: &str,
	api_key: &str,
	model: &str,
	prompt: &str,
) -> Result<String, String> {
	let config = ProviderConfig {
		base_url: base_url.to_string(),
		api_key: api_key.to_string(),
		model: model.to_string(),
		agents_md: None,
		skills_catalog: None,
		prompt_settings: PromptSettings::default(),
		mode: AgentMode::Chat,
	};
	let provider: Box<dyn AgentProvider> = match api {
		ApiFlavor::ChatCompletions => Box::new(crate::agent::openai::OpenAiProvider::new(config)),
		ApiFlavor::Responses => Box::new(crate::agent::responses::ResponsesProvider::new(config)),
	};
	let messages = vec![ProviderMessage::User {
		content: prompt.to_string(),
	}];
	let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
	let cancel = Arc::new(AtomicBool::new(false));
	provider.stream_turn(&messages, cancel, tx.clone());
	drop(tx);
	let mut text = String::new();
	while let Some(event) = rx.blocking_recv() {
		match event {
			ProviderEvent::TextDelta(delta) => text.push_str(&delta),
			ProviderEvent::ToolCalls(_) => {
				return Err("補助モデルでツール呼び出しが返されました".into());
			}
			ProviderEvent::Error(error) => return Err(error),
			ProviderEvent::Done => break,
		}
	}
	Ok(text)
}
