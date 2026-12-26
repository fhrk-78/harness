//! Best-effort context window usage estimation for the review pane footer.
//!
//! Exact token counts are not available from every endpoint, so this module
//! estimates tokens from character counts and compares them against the
//! selected model's context window (when the provider reports one).

use crate::agent::{AgentMode, ProviderMessage};
use crate::core::system_prompt::{self, PromptSettings};
use serde_json::Value;

/// Estimated usage percentage at which the next idle moment automatically
/// compresses older conversation messages.
pub const AUTO_COMPACT_PERCENT: u32 = 80;

const MESSAGE_OVERHEAD_TOKENS: usize = 4;
const TOOL_CALL_OVERHEAD_TOKENS: usize = 8;

/// Rough token estimate for a best-effort context budget. Non-ASCII characters
/// (Japanese, emoji, etc.) count as about one token each; ASCII word characters
/// are grouped in runs of about four, while punctuation and line breaks count
/// as tokens because code and structured text split around them.
pub fn estimate_tokens(text: &str) -> usize {
	let mut tokens = 0usize;
	let mut word_chars = 0usize;
	let flush_word = |word_chars: &mut usize, tokens: &mut usize| {
		if *word_chars > 0 {
			*tokens += (*word_chars).div_ceil(4);
			*word_chars = 0;
		}
	};
	for ch in text.chars() {
		if !ch.is_ascii() {
			flush_word(&mut word_chars, &mut tokens);
			tokens += 1;
		} else if ch.is_ascii_alphanumeric() || ch == '_' {
			word_chars += 1;
		} else {
			flush_word(&mut word_chars, &mut tokens);
			if ch == '\n' || ch == '\t' {
				tokens += 1;
			} else if !ch.is_ascii_whitespace() {
				tokens += 1;
			}
		}
	}
	flush_word(&mut word_chars, &mut tokens);
	tokens
}

/// Estimated tokens of the conversation messages, including tool calls and
/// per-message overhead.
pub fn messages_tokens(messages: &[ProviderMessage]) -> usize {
	messages
		.iter()
		.map(|message| match message {
			ProviderMessage::User {
				content,
				attachments,
			} => {
				let attached = attachments
					.iter()
					.map(|attachment| {
						estimate_tokens(&attachment.label)
							+ estimate_tokens(&attachment.content)
							+ MESSAGE_OVERHEAD_TOKENS
					})
					.sum::<usize>();
				estimate_tokens(content) + attached + MESSAGE_OVERHEAD_TOKENS
			}
			ProviderMessage::Assistant {
				content,
				tool_calls,
			} => {
				let calls = tool_calls
					.iter()
					.map(|call| {
						estimate_tokens(&call.name)
							+ estimate_tokens(&call.arguments)
							+ TOOL_CALL_OVERHEAD_TOKENS
					})
					.sum::<usize>();
				estimate_tokens(content) + calls + MESSAGE_OVERHEAD_TOKENS
			}
			ProviderMessage::Tool { content, .. } => {
				estimate_tokens(content) + MESSAGE_OVERHEAD_TOKENS
			}
			ProviderMessage::Summary { content } => {
				estimate_tokens(content) + MESSAGE_OVERHEAD_TOKENS
			}
		})
		.sum()
}

/// Estimated tokens of the system prompt (the active segments, `AGENTS.md`,
/// the skill catalog in Action mode and the tool definitions in Action mode).
#[cfg(test)]
pub fn system_tokens(
	settings: &PromptSettings,
	agents_md: Option<&str>,
	skills_catalog: Option<&str>,
	mode: AgentMode,
) -> usize {
	system_tokens_with_tools(settings, agents_md, skills_catalog, mode, &Value::Null)
}

/// Like `system_tokens`, also counting `extra_tool_specs` (MCP tools in the
/// flat tool-spec array shape) when tools are enabled.
#[cfg(test)]
pub fn system_tokens_with_tools(
	settings: &PromptSettings,
	agents_md: Option<&str>,
	skills_catalog: Option<&str>,
	mode: AgentMode,
	extra_tool_specs: &Value,
) -> usize {
	system_tokens_with_state(
		settings,
		agents_md,
		skills_catalog,
		mode,
		extra_tool_specs,
		system_prompt::PromptState::default(),
	)
}

/// Like `system_tokens_with_tools`, also counting the session goal and
/// todo list sections when they are set (Action mode only).
pub fn system_tokens_with_state(
	settings: &PromptSettings,
	agents_md: Option<&str>,
	skills_catalog: Option<&str>,
	mode: AgentMode,
	extra_tool_specs: &Value,
	state: system_prompt::PromptState<'_>,
) -> usize {
	let prompt =
		system_prompt::compose_with_state(agents_md, skills_catalog, settings, mode, state);
	if mode.tools_enabled() {
		let mut tools = crate::agent::tool_specs();
		if let (Some(tools), Some(extra)) = (tools.as_array_mut(), extra_tool_specs.as_array()) {
			tools.extend(extra.iter().cloned());
		}
		estimate_tokens(&prompt) + estimate_tokens(&tools.to_string())
	} else {
		estimate_tokens(&prompt)
	}
}

/// Whether estimated usage has reached the automatic compression threshold.
pub fn should_auto_compact(used: usize, limit: usize) -> bool {
	percent(used, limit) >= AUTO_COMPACT_PERCENT
}

/// Percentage of `limit` used, rounded up so any non-zero usage shows at
/// least 1%, clamped to 100.
pub fn percent(used: usize, limit: usize) -> u32 {
	if limit == 0 || used == 0 {
		return 0;
	}
	let percent = (used as u128 * 100).div_ceil(limit as u128);
	percent.min(100) as u32
}

/// Compact token count for display (e.g. `840`, `1.5k`, `128k`).
pub fn format_tokens(tokens: usize) -> String {
	if tokens < 1000 {
		tokens.to_string()
	} else {
		let k = tokens as f32 / 1000.0;
		if (k.fract() * 10.0).round() == 0.0 {
			format!("{}k", k.round() as usize)
		} else {
			format!("{k:.1}k")
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::agent::ToolCall;

	#[test]
	fn estimates_ascii_and_non_ascii_tokens() {
		assert_eq!(estimate_tokens(""), 0);
		assert_eq!(estimate_tokens("abcd"), 1);
		assert_eq!(estimate_tokens("abcde"), 2);
		assert_eq!(estimate_tokens("あいう"), 3);
		assert_eq!(estimate_tokens("あa"), 2);
		// Punctuation and line breaks cost tokens like code tokenizers.
		assert_eq!(estimate_tokens("fn main() {}"), 6);
		assert_eq!(estimate_tokens("a\nb"), 3);
		assert_eq!(estimate_tokens("a, b"), 3);
		assert_eq!(estimate_tokens("hello world"), 4);
	}

	#[test]
	fn counts_messages_and_tool_calls() {
		let messages = vec![
			ProviderMessage::User {
				content: "hello".into(),
				attachments: Vec::new(),
			},
			ProviderMessage::Assistant {
				content: "calling".into(),
				tool_calls: vec![ToolCall {
					id: "c1".into(),
					name: "read_file".into(),
					arguments: r#"{"path":"a.txt"}"#.into(),
				}],
			},
			ProviderMessage::Tool {
				call_id: "c1".into(),
				content: "data".into(),
			},
			ProviderMessage::Summary {
				content: "summary".into(),
			},
		];
		let user = estimate_tokens("hello") + MESSAGE_OVERHEAD_TOKENS;
		let tool_result = estimate_tokens("data") + MESSAGE_OVERHEAD_TOKENS;
		let summary = estimate_tokens("summary") + MESSAGE_OVERHEAD_TOKENS;
		let assistant = estimate_tokens("calling")
			+ estimate_tokens("read_file")
			+ estimate_tokens(r#"{"path":"a.txt"}"#)
			+ TOOL_CALL_OVERHEAD_TOKENS
			+ MESSAGE_OVERHEAD_TOKENS;
		assert_eq!(
			messages_tokens(&messages),
			user + assistant + tool_result + summary
		);
		assert!(messages_tokens(&messages) > 0);
		// Attached context counts toward the user message.
		let attached = vec![ProviderMessage::User {
			content: "hello".into(),
			attachments: vec![crate::core::mentions::ContextAttachment::new(
				"@/README.md",
				"# Readme\n\nSome text.",
			)],
		}];
		let expected = estimate_tokens("hello")
			+ estimate_tokens("@/README.md")
			+ estimate_tokens("# Readme\n\nSome text.")
			+ MESSAGE_OVERHEAD_TOKENS * 2;
		assert_eq!(messages_tokens(&attached), expected);
	}

	#[test]
	fn auto_compact_triggers_at_the_threshold() {
		assert!(!should_auto_compact(0, 128_000));
		assert!(!should_auto_compact(101_000, 128_000));
		assert!(should_auto_compact(102_400, 128_000));
		assert!(should_auto_compact(128_000, 128_000));
		assert!(!should_auto_compact(1, 0));
	}

	#[test]
	fn system_tokens_include_custom_segments_agents_and_skills() {
		let base = system_tokens(&PromptSettings::default(), None, None, AgentMode::Action);
		assert!(base > 0);

		let mut settings = PromptSettings::default();
		settings.segments.push(
			crate::core::system_prompt::new_segment("言語", "Reply in the user's language")
				.unwrap(),
		);
		let with_custom = system_tokens(&settings, None, None, AgentMode::Action);
		assert!(with_custom > base);

		let with_agents =
			system_tokens(&settings, Some("Workspace rules."), None, AgentMode::Action);
		assert!(with_agents > with_custom);

		let with_skills = system_tokens(
			&settings,
			Some("Workspace rules."),
			Some("# Skills\n\n<available_skills></available_skills>"),
			AgentMode::Action,
		);
		assert!(with_skills > with_agents);

		// Disabling a default segment lowers the estimate.
		settings.toggle_default("role");
		assert!(system_tokens(&settings, None, None, AgentMode::Action) < with_custom);

		// Chat mode has no skill catalog or tool definitions, so it is smaller.
		let chat = system_tokens(
			&PromptSettings::default(),
			None,
			Some("# Skills\n\n<available_skills></available_skills>"),
			AgentMode::Chat,
		);
		assert!(chat < base);
	}

	#[test]
	fn system_tokens_include_extra_mcp_tools_only_in_action_mode() {
		let settings = PromptSettings::default();
		let base = system_tokens(&settings, None, None, AgentMode::Action);
		let extra = serde_json::json!([{
			"name": "mcp__mock__echo",
			"description": "Echoes text",
			"parameters": { "type": "object", "properties": { "text": { "type": "string" } } }
		}]);
		let with_mcp = system_tokens_with_tools(&settings, None, None, AgentMode::Action, &extra);
		assert!(with_mcp > base);

		let chat_base = system_tokens(&settings, None, None, AgentMode::Chat);
		let chat_with_mcp =
			system_tokens_with_tools(&settings, None, None, AgentMode::Chat, &extra);
		assert_eq!(chat_with_mcp, chat_base);
	}

	#[test]
	fn percent_rounds_up_and_clamps() {
		assert_eq!(percent(0, 128_000), 0);
		assert_eq!(percent(1, 128_000), 1);
		assert_eq!(percent(1280, 128_000), 1);
		assert_eq!(percent(1281, 128_000), 2);
		assert_eq!(percent(128_000, 128_000), 100);
		assert_eq!(percent(200_000, 128_000), 100);
		assert_eq!(percent(10, 0), 0);
	}

	#[test]
	fn formats_token_counts_compactly() {
		assert_eq!(format_tokens(0), "0");
		assert_eq!(format_tokens(999), "999");
		assert_eq!(format_tokens(1500), "1.5k");
		assert_eq!(format_tokens(128_000), "128k");
	}

	#[test]
	fn custom_limit_changes_usage_percentage_and_threshold() {
		assert_eq!(percent(64_000, 256_000), 25);
		assert_eq!(percent(128_000, 256_000), 50);
		assert_eq!(percent(256_000, 256_000), 100);
		assert!(!should_auto_compact(150_000, 256_000));
		assert!(should_auto_compact(204_800, 256_000));
	}
}
