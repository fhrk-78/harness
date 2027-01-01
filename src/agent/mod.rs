//! Provider-independent agent types and the trait every backend implements.
//!
//! Nothing here depends on NSH: the UI talks only in these types and events.

pub mod genai_provider;
pub mod helper;
pub mod mcp;
pub mod mock;
mod tools;

pub(crate) use helper::complete_text;
pub(crate) use tools::{is_read_only_tool, mcp_tool_specs, run_read_only_tool, tool_specs};

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use genai::adapter::AdapterKind;
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc::UnboundedSender;

use crate::core::mentions::ContextAttachment;
use crate::core::system_prompt::PromptSettings;

/// One message of the conversation, in the provider-independent form.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProviderMessage {
	/// What the user asked, with the `@` mention attachments resolved when it
	/// was sent (`@/path` workspace files, `@skill-name` skills).
	User {
		content: String,
		#[serde(default, skip_serializing_if = "Vec::is_empty")]
		attachments: Vec<ContextAttachment>,
	},
	/// What the model said, optionally asking for tools.
	Assistant {
		content: String,
		tool_calls: Vec<ToolCall>,
	},
	/// The harness's answer to a tool call.
	Tool { call_id: String, content: String },
	/// A summary of earlier conversation messages produced by context
	/// compression, standing in for the messages it replaced.
	Summary { content: String },
}

/// The text a [`ProviderMessage::Summary`] is sent to a provider as: the
/// summary clearly marked as context from the earlier conversation.
pub(crate) fn summary_prompt(content: &str) -> String {
	format!("[Summary of the earlier conversation]\n{content}")
}

/// The text a [`ProviderMessage::User`] with `@` mention attachments is sent
/// to a provider as: the message followed by the attached context.
pub(crate) fn message_with_attachments(
	content: &str,
	attachments: &[crate::core::mentions::ContextAttachment],
) -> String {
	if attachments.is_empty() {
		return content.to_string();
	}
	let mut out = content.to_string();
	for attachment in attachments {
		out.push_str("\n\n[Attached context: ");
		out.push_str(&attachment.label);
		out.push_str("]\n");
		out.push_str(&attachment.content);
	}
	out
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

/// How a chat turn is run: with the tool catalog (Action) or as plain chat
/// without any tools (Chat).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum AgentMode {
	/// The coding agent mode: tools are offered and follow the approval flow.
	#[default]
	Action,
	/// Plain chat: no tools are offered to the model.
	Chat,
}

impl AgentMode {
	/// The catalog key (`locales/`) of the label shown in the composer's
	/// mode switch.
	pub fn label_key(self) -> &'static str {
		match self {
			AgentMode::Action => "enum.agent_mode_action",
			AgentMode::Chat => "enum.agent_mode_chat",
		}
	}

	/// Whether tool definitions are sent to the provider.
	pub fn tools_enabled(self) -> bool {
		matches!(self, AgentMode::Action)
	}
}

/// Which tools a turn may use: the full catalog (Action), plain chat without
/// tools (Chat) or only the read-only tools (sub-agents).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ToolScope {
	/// Every built-in tool plus connected MCP tools.
	#[default]
	All,
	/// No tools at all.
	None,
	/// Only the read-only built-in tools (`list_files`, `search_files`,
	/// `read_file`, `read_skill`), used by sub-agents.
	ReadOnly,
}

impl ToolScope {
	/// Whether any tool definitions are sent to the provider.
	pub fn tools_enabled(self) -> bool {
		matches!(self, ToolScope::All | ToolScope::ReadOnly)
	}

	/// Whether the full tool catalog (including mutating and MCP tools) is
	/// offered.
	pub fn all_tools(self) -> bool {
		matches!(self, ToolScope::All)
	}
}

/// Approval policy for mutating tool calls (file changes and commands).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ApprovalPolicy {
	/// Every proposal waits for the user's manual approve/reject.
	#[default]
	Manual,
	/// A configured judge model classifies the risk: low is auto-approved,
	/// medium/high stay pending for manual approval.
	Auto,
	/// Every proposal is approved immediately (full access).
	FullAccess,
}

impl ApprovalPolicy {
	/// The catalog key (`locales/`) of the label shown in the composer's
	/// approval-policy selector.
	pub fn label_key(self) -> &'static str {
		match self {
			ApprovalPolicy::Manual => "enum.approval_policy_manual",
			ApprovalPolicy::Auto => "enum.approval_policy_auto",
			ApprovalPolicy::FullAccess => "enum.approval_policy_full_access",
		}
	}

	/// Stable value used in the selector's item list.
	pub fn key(self) -> &'static str {
		match self {
			ApprovalPolicy::Manual => "manual",
			ApprovalPolicy::Auto => "auto",
			ApprovalPolicy::FullAccess => "full-access",
		}
	}

	/// Parses a selector value back to a policy.
	pub fn from_key(key: &str) -> Option<Self> {
		match key {
			"manual" => Some(ApprovalPolicy::Manual),
			"auto" => Some(ApprovalPolicy::Auto),
			"full-access" => Some(ApprovalPolicy::FullAccess),
			_ => None,
		}
	}
}

/// A custom provider connection: a base URL, optional API key and the API
/// shape it speaks (OpenAI-compatible or the native Gemini API).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomEndpoint {
	pub base_url: String,
	pub api_key: String,
	/// Which API shape the provider speaks (`OpenAi` default).
	pub api: crate::core::custom_provider::CustomProviderApi,
}

/// The resolved provider/model target for one-shot helper completions
/// (titles, risk judgement and context compression). Custom providers carry
/// their endpoint; genai providers resolve through the adapter key and API-key
/// overrides.
#[derive(Debug, Clone)]
pub struct CompletionTarget {
	pub provider_key: String,
	pub model: String,
	pub api_keys: BTreeMap<String, String>,
	pub custom_endpoint: Option<CustomEndpoint>,
}

impl CompletionTarget {
	/// A genai provider target (no custom endpoint); used by tests.
	#[cfg(test)]
	pub fn genai(provider_key: &str, model: &str, api_keys: &BTreeMap<String, String>) -> Self {
		Self {
			provider_key: provider_key.to_string(),
			model: model.to_string(),
			api_keys: api_keys.clone(),
			custom_endpoint: None,
		}
	}
}

/// Settings of one model turn, resolved from the selected genai provider
/// and model and the app's API-key overrides.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderConfig {
	/// The genai adapter/provider kind.
	pub kind: AdapterKind,
	/// The model name passed to the adapter (without a namespace).
	pub model: String,
	/// Stored API key overrides per adapter key (environment variables are
	/// genai's default when an adapter has no override).
	pub api_keys: BTreeMap<String, String>,
	/// The workspace's `AGENTS.md` instructions, appended to the system
	/// prompt (`None` when the workspace has no `AGENTS.md`).
	pub agents_md: Option<String>,
	/// The `# Skills` catalog section (user + workspace skills), appended to
	/// the system prompt (`None` when no skills are available).
	pub skills_catalog: Option<String>,
	/// The session goal set with the `set_goal` tool (Action mode only;
	/// appended to the system prompt when set).
	pub goal: Option<String>,
	/// The todo list maintained with the `set_todo` tool (Action mode only;
	/// appended to the system prompt when non-empty).
	pub todos: Vec<crate::core::todo::TodoItem>,
	/// User system prompt settings (added segments and default on/off).
	pub prompt_settings: PromptSettings,
	/// Whether this turn runs with tools (Action) or plain chat (Chat).
	pub mode: AgentMode,
	/// Tools discovered from connected MCP servers (Action mode only).
	pub mcp_tools: Vec<mcp::McpToolSpec>,
	/// Which tools are offered (`All` for normal turns, `ReadOnly` for
	/// sub-agents, `None` for plain chat).
	pub tool_scope: ToolScope,
	/// Custom provider endpoint (`None` for built-in genai providers; when
	/// set, requests use this base URL and API key with the adapter matching
	/// `api` — `AdapterKind::OpenAI` for OpenAI-compatible providers,
	/// `AdapterKind::Gemini` for the native Gemini API).
	pub custom_endpoint: Option<CustomEndpoint>,
}

impl ProviderConfig {
	/// The tools this turn offers: plain chat never offers tools, otherwise
	/// the configured scope.
	pub fn scope(&self) -> ToolScope {
		match self.mode {
			AgentMode::Chat => ToolScope::None,
			AgentMode::Action => self.tool_scope,
		}
	}
}
