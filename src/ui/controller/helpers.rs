//! Pure controller helpers: slash commands, mention candidates, picked
//! attachments, MCP form conversion, notifications and command formatting.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use genai::adapter::AdapterKind;
use nsh_core::picker::{PickedFile, PickedStatus};
use nsh_core::prelude::Appearance;

use crate::agent::ProviderMessage;
use crate::agent::mcp;
use crate::core::custom_provider::{self, CustomProviderConfig};
use crate::core::mentions;
use crate::core::session;
use crate::core::settings::{self, McpTransport, ThemeMode};
use crate::core::skills::SkillCatalog;
use crate::core::workspace::{CommandOutput, ProposalStatus, Workspace};
use crate::ui::widgets::{translate_or_key_args, truncate};

use super::McpDraftTransport;

/// A slash command offered as a candidate in the chat composer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::ui) struct SlashCommand {
	/// The command text, including the leading `/`.
	pub(in crate::ui) name: &'static str,
	/// One-line explanation shown beside the command.
	pub(in crate::ui) description: &'static str,
}

/// Slash commands the composer handles locally, in candidate order.
pub(in crate::ui) const SLASH_COMMANDS: &[SlashCommand] = &[
	SlashCommand {
		name: "/compact",
		description: "slash.compact",
	},
	SlashCommand {
		name: "/exit",
		description: "slash.exit",
	},
];

/// Slash command candidates matching the composer input: shown while the
/// input is a partial `/...` command on one line, hidden once it exactly
/// matches a command or is not a slash command.
pub(in crate::ui) fn matching_slash_commands(input: &str) -> Vec<SlashCommand> {
	let prefix = input.trim();
	if !prefix.starts_with('/') || prefix.contains('\n') {
		return Vec::new();
	}
	SLASH_COMMANDS
		.iter()
		.copied()
		.filter(|command| command.name.starts_with(prefix) && command.name != prefix)
		.collect()
}

/// How many `@` mention candidates the composer panel shows at once.
pub(in crate::ui) const MAX_MENTION_CANDIDATES: usize = 20;

/// How many files one system-picker request may return for chat attachments.
pub(in crate::ui) const MAX_PICKED_ATTACHMENTS: u32 = 20;

/// Largest picked attachment (in bytes) read into context.
pub(in crate::ui) const MAX_PICKED_ATTACHMENT_BYTES: u64 = 1024 * 1024;

/// One candidate offered by the composer's `@` mention panel: a workspace file
/// (`@/path`) or a skill (`@skill-name`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::ui) enum MentionCandidate {
	/// A workspace file, relative to the workspace root (`/` separators).
	File { path: String },
	/// A recognized skill with its catalog description.
	Skill { name: String, description: String },
}

impl MentionCandidate {
	/// The mention text inserted into the composer (`@/README.md`, `@nsh-gui`).
	pub(in crate::ui) fn label(&self) -> String {
		match self {
			MentionCandidate::File { path } => format!("@/{path}"),
			MentionCandidate::Skill { name, .. } => format!("@{name}"),
		}
	}

	/// The caption shown after the label (`ファイル` / `スキル`).
	pub(in crate::ui) fn kind_label(&self) -> &'static str {
		match self {
			MentionCandidate::File { .. } => "controller.mention_file",
			MentionCandidate::Skill { .. } => "controller.mention_skill",
		}
	}

	/// The secondary line: the skill description (`None` for files).
	pub(in crate::ui) fn description(&self) -> Option<&str> {
		match self {
			MentionCandidate::File { .. } => None,
			MentionCandidate::Skill { description, .. } => Some(description),
		}
	}
}

/// The `@` mention candidates for `query` (the text after `@`): `@/...`
/// matches workspace files by path, any other text matches skills by name.
/// Both are case-insensitive substring matches capped at
/// [`MAX_MENTION_CANDIDATES`].
pub(in crate::ui) fn mention_candidates_for(
	query: &str,
	workspace: Option<&str>,
	skills: &SkillCatalog,
) -> Vec<MentionCandidate> {
	if let Some(filter) = query.strip_prefix('/') {
		let Some(workspace) = workspace.and_then(|root| Workspace::open(root).ok()) else {
			return Vec::new();
		};
		let filter = filter.to_lowercase();
		return workspace
			.list(None)
			.unwrap_or_default()
			.into_iter()
			.filter(|path| path.to_lowercase().contains(&filter))
			.take(MAX_MENTION_CANDIDATES)
			.map(|path| MentionCandidate::File { path })
			.collect();
	}
	let query = query.to_lowercase();
	skills
		.skills()
		.iter()
		.filter(|skill| skill.name.contains(&query))
		.take(MAX_MENTION_CANDIDATES)
		.map(|skill| MentionCandidate::Skill {
			name: skill.name.clone(),
			description: skill.description.clone(),
		})
		.collect()
}

/// Turns files returned by the system picker into context attachments:
/// UTF-8 text only, truncated by [`mentions::attachment_from_bytes`]. Files
/// that are too large or not UTF-8 are reported as errors and skipped.
pub(in crate::ui) fn collect_picked_attachments(
	files: Vec<PickedFile>,
) -> (Vec<mentions::ContextAttachment>, Vec<String>) {
	let mut attachments = Vec::new();
	let mut errors = Vec::new();
	for file in files {
		if matches!(file.status, PickedStatus::TooLarge) {
			errors.push(translate_or_key_args(
				"controller.attachment_too_large",
				&[("name", file.name)],
			));
			continue;
		}
		match mentions::attachment_from_bytes(&file.name, file.data.bytes()) {
			Ok(attachment) => {
				if !attachments.contains(&attachment) {
					attachments.push(attachment);
				}
			}
			Err(error) => errors.push(error),
		}
	}
	(attachments, errors)
}

pub(in crate::ui) fn env_lines(env: &BTreeMap<String, String>) -> String {
	env.iter()
		.map(|(key, value)| format!("{key}={value}"))
		.collect::<Vec<_>>()
		.join("\n")
}

pub(in crate::ui) fn header_lines(headers: &BTreeMap<String, String>) -> String {
	headers
		.iter()
		.map(|(name, value)| format!("{name}: {value}"))
		.collect::<Vec<_>>()
		.join("\n")
}

/// Builds an MCP transport from the add/edit form drafts (or a validation
/// error to show in the form).
pub(in crate::ui) fn build_mcp_transport(
	transport: McpDraftTransport,
	command: &str,
	args: &str,
	env_text: &str,
	url: &str,
	headers_text: &str,
) -> Result<McpTransport, String> {
	match transport {
		McpDraftTransport::Stdio => {
			let command = command.trim().to_string();
			if command.is_empty() {
				return Err(translate_or_key_args("mcp.command_required", &[]));
			}
			let args = args.split_whitespace().map(str::to_string).collect();
			let env = mcp::parse_env_lines(env_text)?;
			Ok(McpTransport::Stdio { command, args, env })
		}
		McpDraftTransport::Http => {
			let url = url.trim().to_string();
			if url.is_empty() {
				return Err(translate_or_key_args("mcp.url_required", &[]));
			}
			let headers = mcp::parse_header_lines(headers_text)?;
			Ok(McpTransport::Http { url, headers })
		}
	}
}

/// What the agent is doing right now, shown as the chat header's status.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::ui) enum AgentStatus {
	/// Streaming the model's reply.
	Responding,
	/// A tool call is executing (read-only tool, approved command, MCP call
	/// or sub-agent).
	RunningTools,
}

impl AgentStatus {
	/// The label shown in the chat header.
	pub(in crate::ui) fn label_key(self) -> &'static str {
		match self {
			AgentStatus::Responding => "chat.status_responding",
			AgentStatus::RunningTools => "chat.status_running_tools",
		}
	}
}

/// The status to show in the chat header: streaming a reply wins over a
/// running tool; with neither there is nothing to show (idle, or waiting for
/// the user's approval or answer).
pub(in crate::ui) fn agent_status(streaming: bool, tools_running: bool) -> Option<AgentStatus> {
	if streaming {
		Some(AgentStatus::Responding)
	} else if tools_running {
		Some(AgentStatus::RunningTools)
	} else {
		None
	}
}

/// Waits until `cancel` becomes true, polling every 100 ms.
pub(in crate::ui) async fn wait_until_cancelled(cancel: &Arc<AtomicBool>) {
	while !cancel.load(Ordering::SeqCst) {
		tokio::time::sleep(Duration::from_millis(100)).await;
	}
}

/// A one-line preview of the latest assistant text for response
/// notifications, collapsed whitespace and truncated to 120 characters.
pub(in crate::ui) fn notification_preview(messages: &[ProviderMessage]) -> String {
	let content = messages
		.iter()
		.rev()
		.find_map(|message| match message {
			ProviderMessage::Assistant { content, .. } if !content.trim().is_empty() => {
				Some(content.as_str())
			}
			_ => None,
		})
		.unwrap_or_default();
	collapse_preview(content, 120)
}

/// Collapses whitespace in `text` and truncates it to `max_chars` (+ `…`).
pub(in crate::ui) fn collapse_preview(text: &str, max_chars: usize) -> String {
	let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
	if collapsed.is_empty() {
		return String::new();
	}
	let count = collapsed.chars().count();
	let mut preview: String = collapsed.chars().take(max_chars).collect();
	if count > max_chars {
		preview.push('…');
	}
	preview
}

/// Builds a notification body from the session title and preview, omitting
/// the default title and using `fallback` when both are empty.
pub(in crate::ui) fn notification_body(
	session_title: &str,
	preview: String,
	fallback: &str,
) -> String {
	match (
		session_title.is_empty() || session_title == session::DEFAULT_TITLE,
		preview.is_empty(),
	) {
		(true, true) => fallback.to_string(),
		(true, false) => preview,
		(false, true) => session_title.to_string(),
		(false, false) => format!("{session_title}: {preview}"),
	}
}

/// Parses `ask_user` arguments: a `questions` array of strings (the schema)
/// or a singular `question` string. Empty/whitespace questions are dropped.
pub(in crate::ui) fn parse_questions(arguments: &serde_json::Value) -> Vec<String> {
	let mut questions: Vec<String> = arguments
		.get("questions")
		.and_then(|value| value.as_array())
		.map(|items| {
			items
				.iter()
				.filter_map(|item| item.as_str())
				.map(str::trim)
				.filter(|question| !question.is_empty())
				.map(str::to_string)
				.collect()
		})
		.unwrap_or_default();
	if questions.is_empty()
		&& let Some(question) = arguments.get("question").and_then(|value| value.as_str())
	{
		let question = question.trim();
		if !question.is_empty() {
			questions.push(question.to_string());
		}
	}
	questions
}

/// Text of one user or assistant message for copying (`None` for tool
/// results, summaries and empty messages).
pub(in crate::ui) fn message_copy_text(message: &ProviderMessage) -> Option<&str> {
	match message {
		ProviderMessage::User { content, .. } | ProviderMessage::Assistant { content, .. }
			if !content.trim().is_empty() =>
		{
			Some(content)
		}
		_ => None,
	}
}

/// Resolves the selected model's context window from cached custom-provider
/// metadata. Returns `None` for genai/none providers, disabled providers,
/// unknown models and models whose metadata has no positive max context.
pub(in crate::ui) fn context_limit_for(
	custom_providers: &[CustomProviderConfig],
	selected_provider: Option<&str>,
	selected_model: &str,
) -> Option<usize> {
	let provider_key = selected_provider?;
	let id = custom_provider::provider_id_from_key(provider_key)?;
	let model = selected_model.trim();
	if model.is_empty() {
		return None;
	}
	custom_providers
		.iter()
		.find(|provider| provider.id == id && provider.enabled)?
		.models
		.iter()
		.find(|metadata| metadata.id == model)?
		.max_context_tokens
		.and_then(|tokens| usize::try_from(tokens).ok())
		.filter(|tokens| *tokens > 0)
}

/// Deterministic model catalogs for headless E2E tests (no network calls).
pub(in crate::ui) fn mock_provider_models(kind: AdapterKind) -> Vec<String> {
	match kind {
		AdapterKind::OpenAI => vec![
			"gpt-4o-mini".to_string(),
			"gpt-4o".to_string(),
			"o3-mini".to_string(),
		],
		AdapterKind::OpenAIResp => vec!["gpt-5-mini".to_string(), "gpt-5".to_string()],
		AdapterKind::Anthropic => vec![
			"claude-sonnet-4-5".to_string(),
			"claude-haiku-4-5".to_string(),
		],
		AdapterKind::Groq => vec![
			"llama-3.3-70b-versatile".to_string(),
			"openai/gpt-oss-20b".to_string(),
		],
		AdapterKind::Ollama => vec!["llama3.2".to_string(), "qwen2.5-coder".to_string()],
		other => {
			let key = other.as_lower_str();
			vec![format!("{key}-model-a"), format!("{key}-model-b")]
		}
	}
}

/// The NSH appearance for a theme setting.
pub(in crate::ui) fn theme_appearance(mode: ThemeMode) -> Appearance {
	match mode {
		ThemeMode::System => Appearance::System,
		ThemeMode::Light => Appearance::Light,
		ThemeMode::Dark => Appearance::Dark,
	}
}

/// The text shown in a font-size input for the applied `size` (in points):
/// trimmed without trailing zeros, or empty for the default.
pub(in crate::ui) fn format_font_size(size: Option<f32>) -> String {
	match size {
		Some(size) => {
			let text = format!("{size}");
			text.trim_end_matches('0').trim_end_matches('.').to_string()
		}
		None => String::new(),
	}
}

/// The result of reading a font-size input: an accepted size in points, or
/// `None` for blank (the default); `Err` when the text is not a number in
/// [`settings::MIN_FONT_SIZE_PT`]..=[`settings::MAX_FONT_SIZE_PT`].
pub(in crate::ui) fn parse_font_size(input: &str) -> Result<Option<f32>, String> {
	let text = input.trim().trim_end_matches("pt").trim();
	if text.is_empty() {
		return Ok(None);
	}
	let Ok(size) = text.parse::<f32>() else {
		return Err(translate_or_key_args(
			"interface.font_size_not_number",
			&[("text", text.to_string())],
		));
	};
	if !size.is_finite()
		|| !(settings::MIN_FONT_SIZE_PT..=settings::MAX_FONT_SIZE_PT).contains(&size)
	{
		return Err(translate_or_key_args(
			"interface.font_size_out_of_range",
			&[
				("min", settings::MIN_FONT_SIZE_PT.to_string()),
				("max", settings::MAX_FONT_SIZE_PT.to_string()),
			],
		));
	}
	Ok(Some(size))
}

/// The font-family stack to apply for a stored `family`: `None` keeps the
/// app's default font.
pub(in crate::ui) fn apply_font_family(family: &str) -> Option<&str> {
	let family = family.trim();
	(!family.is_empty()).then_some(family)
}

/// Whether two stored workspace roots name the same folder (Windows paths
/// compare case-insensitively).
pub(in crate::ui) fn same_workspace(a: &str, b: &str) -> bool {
	if cfg!(windows) {
		a.eq_ignore_ascii_case(b)
	} else {
		a == b
	}
}

/// Turns a finished command into its proposal status and tool result text.
pub(in crate::ui) fn command_result(output: &CommandOutput) -> (ProposalStatus, String) {
	let mut detail = String::new();
	if !output.stdout.trim().is_empty() {
		detail.push_str("stdout:\n");
		detail.push_str(&truncate(&output.stdout, 8_000));
		detail.push('\n');
	}
	if !output.stderr.trim().is_empty() {
		detail.push_str("stderr:\n");
		detail.push_str(&truncate(&output.stderr, 8_000));
		detail.push('\n');
	}
	if output.cancelled {
		let reason = translate_or_key_args("controller.command_cancelled", &[]);
		let content = if detail.trim().is_empty() {
			"Cancelled by the user. The command was stopped.".to_string()
		} else {
			format!(
				"Cancelled by the user. The command was stopped.\n{}",
				detail.trim()
			)
		};
		return (ProposalStatus::Failed(reason), content);
	}
	if output.timed_out {
		let reason = translate_or_key_args("controller.command_timeout", &[]);
		return (
			ProposalStatus::Failed(reason.clone()),
			format!("Command failed ({reason}):\n{}", detail.trim()),
		);
	}
	let code = output
		.exit_code
		.map(|code| code.to_string())
		.unwrap_or_else(|| "none".into());
	if output.success {
		(
			ProposalStatus::Applied,
			format!("Command finished (exit code {code}):\n{}", detail.trim()),
		)
	} else {
		let reason =
			translate_or_key_args("controller.command_exit_code", &[("code", code.clone())]);
		(
			ProposalStatus::Failed(reason.clone()),
			format!("Command failed ({reason}):\n{}", detail.trim()),
		)
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn parses_and_formats_font_sizes() {
		assert_eq!(parse_font_size(""), Ok(None));
		assert_eq!(parse_font_size("   "), Ok(None));
		assert_eq!(parse_font_size("16"), Ok(Some(16.0)));
		assert_eq!(parse_font_size(" 15.5pt "), Ok(Some(15.5)));
		assert_eq!(
			parse_font_size(&format!("{}", settings::MIN_FONT_SIZE_PT)),
			Ok(Some(settings::MIN_FONT_SIZE_PT))
		);
		assert_eq!(
			parse_font_size(&format!("{}", settings::MAX_FONT_SIZE_PT)),
			Ok(Some(settings::MAX_FONT_SIZE_PT))
		);
		assert!(parse_font_size("abc").is_err());
		assert!(parse_font_size("5").is_err());
		assert!(parse_font_size("49").is_err());
		assert!(parse_font_size("NaN").is_err());
		assert!(parse_font_size("inf").is_err());

		assert_eq!(format_font_size(None), "");
		assert_eq!(format_font_size(Some(16.0)), "16");
		assert_eq!(format_font_size(Some(15.5)), "15.5");
		assert_eq!(format_font_size(Some(12.25)), "12.25");
	}

	#[test]
	fn trims_font_families_and_keeps_fallbacks() {
		assert_eq!(apply_font_family("   "), None);
		assert_eq!(apply_font_family(""), None);
		assert_eq!(
			apply_font_family(" Inter, 'Noto Sans JP', sans-serif "),
			Some("Inter, 'Noto Sans JP', sans-serif")
		);
	}

	#[test]
	fn shows_a_status_only_while_working() {
		assert_eq!(agent_status(false, false), None);
		assert_eq!(agent_status(true, false), Some(AgentStatus::Responding));
		assert_eq!(agent_status(false, true), Some(AgentStatus::RunningTools));
		// Streaming a reply wins over a tool that is still finishing.
		assert_eq!(agent_status(true, true), Some(AgentStatus::Responding));
		assert_eq!(
			AgentStatus::Responding.label_key(),
			"chat.status_responding"
		);
		assert_eq!(
			AgentStatus::RunningTools.label_key(),
			"chat.status_running_tools"
		);
	}
}
