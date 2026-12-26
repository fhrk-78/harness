//! Context compression: replaces older conversation messages with a model
//! generated summary while keeping the most recent messages intact.
//!
//! Nothing here depends on NSH.

#[cfg(test)]
use std::collections::BTreeMap;

#[cfg(test)]
use genai::adapter::AdapterKind;

use crate::agent::{CompletionTarget, ProviderMessage, complete_text};

/// How many messages at the end of the conversation are kept verbatim.
pub const KEEP_RECENT_MESSAGES: usize = 4;
/// The longest text taken from one message for the summarization prompt.
const MAX_MESSAGE_CHARS: usize = 4_000;
/// The longest transcript sent to the summarization model.
const MAX_TRANSCRIPT_CHARS: usize = 80_000;
/// The deterministic summary used by the headless-test Mock provider.
pub(crate) const MOCK_SUMMARY: &str = "（Mock の要約）これまでの会話の要約です。";

fn clip(text: &str) -> String {
	if text.chars().count() <= MAX_MESSAGE_CHARS {
		text.to_string()
	} else {
		let mut out: String = text.chars().take(MAX_MESSAGE_CHARS).collect();
		out.push_str("\n…(省略)");
		out
	}
}

/// The readable transcript of `messages` sent to the summarization model,
/// with long messages and the whole transcript bounded.
fn transcript(messages: &[ProviderMessage]) -> String {
	let mut out = String::new();
	for message in messages {
		match message {
			ProviderMessage::User {
				content,
				attachments,
			} => {
				out.push_str("ユーザー:\n");
				out.push_str(&clip(content));
				for attachment in attachments {
					out.push_str(&format!(
						"\n\n添付: {}（{} 文字）",
						attachment.label,
						attachment.content.chars().count()
					));
				}
				out.push_str("\n\n");
			}
			ProviderMessage::Assistant {
				content,
				tool_calls,
			} => {
				if !content.trim().is_empty() {
					out.push_str("アシスタント:\n");
					out.push_str(&clip(content));
					out.push_str("\n\n");
				}
				for call in tool_calls {
					out.push_str(&format!(
						"ツール呼び出し: {} {}\n",
						call.name,
						clip(&call.arguments)
					));
				}
				if !tool_calls.is_empty() {
					out.push('\n');
				}
			}
			ProviderMessage::Tool { content, .. } => {
				out.push_str("ツール結果:\n");
				out.push_str(&clip(content));
				out.push_str("\n\n");
			}
			ProviderMessage::Summary { content } => {
				out.push_str("これまでの会話の要約:\n");
				out.push_str(&clip(content));
				out.push_str("\n\n");
			}
		}
	}
	let count = out.chars().count();
	if count > MAX_TRANSCRIPT_CHARS {
		let mut shortened: String = out.chars().take(MAX_TRANSCRIPT_CHARS).collect();
		shortened.push_str("\n…(省略)");
		shortened
	} else {
		out
	}
}

/// Whether a kept suffix may start at `messages[index]`: it must not begin
/// with a tool result, or an assistant tool call separated from its result.
fn is_safe_boundary(messages: &[ProviderMessage], index: usize) -> bool {
	match &messages[index] {
		ProviderMessage::User { .. } | ProviderMessage::Summary { .. } => true,
		ProviderMessage::Assistant { tool_calls, .. } => tool_calls.is_empty(),
		ProviderMessage::Tool { .. } => false,
	}
}

/// The index where the kept recent suffix starts, or `None` when the
/// conversation is too short or has no safe split point. The older prefix
/// `messages[..index]` is summarized; the suffix is kept verbatim.
pub fn split_point(messages: &[ProviderMessage]) -> Option<usize> {
	if messages.len() <= KEEP_RECENT_MESSAGES {
		return None;
	}
	let target = messages.len() - KEEP_RECENT_MESSAGES;
	for index in target..messages.len() {
		if index > 0 && is_safe_boundary(messages, index) {
			return Some(index);
		}
	}
	for index in (1..target).rev() {
		if is_safe_boundary(messages, index) {
			return Some(index);
		}
	}
	None
}

/// Whether there are older messages that can be compressed.
pub fn can_compress(messages: &[ProviderMessage]) -> bool {
	split_point(messages).is_some()
}

/// The conversation after compression: one summary message followed by the
/// recent messages kept verbatim. Unchanged when nothing can be compressed.
pub fn compacted_messages(messages: &[ProviderMessage], summary: &str) -> Vec<ProviderMessage> {
	let Some(split) = split_point(messages) else {
		return messages.to_vec();
	};
	let mut out = Vec::with_capacity(messages.len() - split + 1);
	out.push(ProviderMessage::Summary {
		content: summary.trim().to_string(),
	});
	out.extend_from_slice(&messages[split..]);
	out
}

fn summary_prompt(transcript: &str) -> String {
	format!(
		"Summarize the earlier conversation between the user and the coding agent \
so the work can continue without the full history. Preserve the user's goals and \
preferences, decisions made, files read or changed and their paths, commands and \
their outcomes, important findings, and remaining tasks or open issues. \
Reply with only the summary, in the same language as the conversation.\n\n\
Conversation:\n{transcript}"
	)
}

/// Summarizes the messages before [`split_point`] with the target model in
/// Chat mode (no tools), returning only the trimmed summary text.
pub fn summarize(
	target: &CompletionTarget,
	messages: &[ProviderMessage],
) -> Result<String, String> {
	let Some(split) = split_point(messages) else {
		return Err("圧縮できる会話がありません。".into());
	};
	let transcript = transcript(&messages[..split]);
	let raw = complete_text(target, &summary_prompt(&transcript))?;
	let summary = raw.trim();
	if summary.is_empty() {
		return Err("要約を生成できませんでした。".into());
	}
	Ok(summary.to_string())
}

/// Like [`summarize`] but with an already-configured genai client (used by
/// tests pointing the OpenAI adapter at a local server).
#[cfg(test)]
pub(crate) fn summarize_with_client(
	client: &genai::Client,
	kind: AdapterKind,
	model: &str,
	messages: &[ProviderMessage],
) -> Result<String, String> {
	let Some(split) = split_point(messages) else {
		return Err("圧縮できる会話がありません。".into());
	};
	let transcript = transcript(&messages[..split]);
	let raw = crate::agent::genai_provider::complete_text_with_client(
		client,
		kind,
		None,
		model,
		&summary_prompt(&transcript),
	)?;
	let summary = raw.trim();
	if summary.is_empty() {
		return Err("要約を生成できませんでした。".into());
	}
	Ok(summary.to_string())
}

#[cfg(test)]
mod tests;
