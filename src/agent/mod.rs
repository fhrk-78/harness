//! Provider-independent agent types and the trait every backend implements.
//!
//! Nothing here depends on NSH: the UI talks only in these types and events.

pub mod mock;
pub mod openai;

use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use serde::{Deserialize, Serialize};
use tokio::sync::mpsc::UnboundedSender;

/// One message of the conversation, in the provider-independent form.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProviderMessage {
	/// What the user asked.
	User { content: String },
	/// What the model said, optionally asking for tools.
	Assistant {
		content: String,
		tool_calls: Vec<ToolCall>,
	},
	/// The harness's answer to a tool call.
	Tool { call_id: String, content: String },
}

/// A tool call the model asked for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolCall {
	pub id: String,
	pub name: String,
	/// The JSON arguments as the model wrote them.
	pub arguments: String,
}

/// What a provider reports while a turn runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProviderEvent {
	/// More assistant text arrived.
	TextDelta(String),
	/// The model ended its turn asking for these tools.
	ToolCalls(Vec<ToolCall>),
	/// The turn ended with no tool calls.
	Done,
	/// The turn failed; the message is shown to the user.
	Error(String),
}

/// A backend that streams one model turn at a time.
pub trait AgentProvider: Send + Sync {
	/// Runs one turn for `messages` in a background thread, sending events to
	/// `tx`. It must stop as soon as `cancel` becomes true.
	fn stream_turn(
		&self,
		messages: &[ProviderMessage],
		cancel: Arc<AtomicBool>,
		tx: UnboundedSender<ProviderEvent>,
	);
}

/// Which provider the UI selected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ProviderKind {
	#[default]
	Mock,
	OpenAi,
}

impl ProviderKind {
	pub fn label(self) -> &'static str {
		match self {
			ProviderKind::Mock => "Mock",
			ProviderKind::OpenAi => "OpenAI互換",
		}
	}
}

/// Settings of the OpenAI-compatible provider, read from the environment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderConfig {
	pub base_url: String,
	pub api_key: String,
	pub model: String,
}

impl ProviderConfig {
	/// Reads `OPENAI_BASE_URL`, `OPENAI_API_KEY` and `OPENAI_MODEL`.
	pub fn openai_from_env() -> Self {
		let env = |name: &str| {
			std::env::var(name)
				.ok()
				.filter(|value| !value.trim().is_empty())
		};
		Self {
			base_url: env("OPENAI_BASE_URL").unwrap_or_else(|| "https://api.openai.com/v1".into()),
			api_key: env("OPENAI_API_KEY").unwrap_or_default(),
			model: env("OPENAI_MODEL").unwrap_or_else(|| "gpt-4o-mini".into()),
		}
	}

	/// Whether an API key is present.
	pub fn configured(&self) -> bool {
		!self.api_key.trim().is_empty()
	}
}

/// Makes the provider `kind` uses.
pub fn build_provider(kind: ProviderKind, config: ProviderConfig) -> Box<dyn AgentProvider> {
	match kind {
		ProviderKind::Mock => Box::new(mock::MockProvider),
		ProviderKind::OpenAi => Box::new(openai::OpenAiProvider::new(config)),
	}
}
