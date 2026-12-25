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
mod tests {
	use super::*;
	use crate::agent::ToolCall;

	fn user(content: &str) -> ProviderMessage {
		ProviderMessage::User {
			content: content.into(),
			attachments: Vec::new(),
		}
	}

	fn assistant(content: &str) -> ProviderMessage {
		ProviderMessage::Assistant {
			content: content.into(),
			tool_calls: Vec::new(),
		}
	}

	fn tool_call(id: &str, name: &str, arguments: &str) -> ProviderMessage {
		ProviderMessage::Assistant {
			content: String::new(),
			tool_calls: vec![ToolCall {
				id: id.into(),
				name: name.into(),
				arguments: arguments.into(),
			}],
		}
	}

	fn tool_result(call_id: &str, content: &str) -> ProviderMessage {
		ProviderMessage::Tool {
			call_id: call_id.into(),
			content: content.into(),
		}
	}

	#[test]
	fn keeps_recent_messages_and_skips_tool_boundaries() {
		let short = vec![user("u1"), assistant("a1"), user("u2"), assistant("a2")];
		assert_eq!(split_point(&short), None);
		assert!(!can_compress(&short));
		assert_eq!(compacted_messages(&short, "sum"), short);

		let six = vec![
			user("u1"),
			assistant("a1"),
			user("u2"),
			assistant("a2"),
			user("u3"),
			assistant("a3"),
		];
		let split = split_point(&six).unwrap();
		assert_eq!(split, 2);
		let compacted = compacted_messages(&six, " まとめ ");
		assert_eq!(
			compacted,
			vec![
				ProviderMessage::Summary {
					content: "まとめ".into()
				},
				user("u2"),
				assistant("a2"),
				user("u3"),
				assistant("a3"),
			]
		);

		// A split must not start on a tool result: the kept suffix starts
		// after the tool exchange instead.
		let tool_loop = vec![
			user("u1"),
			tool_call("c1", "read_file", r#"{"path":"a.txt"}"#),
			tool_result("c1", "data"),
			assistant("a1"),
			user("u2"),
			assistant("a2"),
		];
		assert_eq!(split_point(&tool_loop), Some(3));
		let compacted = compacted_messages(&tool_loop, "summary");
		assert_eq!(compacted.len(), 4);
		assert!(matches!(compacted[0], ProviderMessage::Summary { .. }));
		assert!(matches!(
			&compacted[1],
			ProviderMessage::Assistant { content, .. } if content == "a1"
		));

		// A conversation ending on a tool result keeps the whole tool exchange
		// (and the assistant answer before it) verbatim.
		let ended_on_tool = vec![
			user("u1"),
			assistant("a1"),
			user("u2"),
			tool_call("c1", "read_file", "{}"),
			tool_result("c1", "data"),
		];
		assert_eq!(split_point(&ended_on_tool), Some(1));
		let compacted = compacted_messages(&ended_on_tool, "summary");
		assert_eq!(&compacted[1..], &ended_on_tool[1..]);
	}

	#[test]
	fn transcript_includes_roles_and_clips_long_text() {
		let messages = vec![
			user("hello"),
			assistant("checking"),
			tool_call("c1", "read_file", r#"{"path":"a.txt"}"#),
			tool_result("c1", &"x".repeat(5_000)),
			ProviderMessage::Summary {
				content: "old summary".into(),
			},
		];
		let text = transcript(&messages);
		assert!(text.contains("ユーザー:\nhello"));
		assert!(text.contains("アシスタント:\nchecking"));
		assert!(text.contains(r#"ツール呼び出し: read_file {"path":"a.txt"}"#));
		assert!(text.contains("ツール結果:\n"));
		assert!(text.contains("これまでの会話の要約:\nold summary"));
		assert!(text.contains("…(省略)"));
		assert!(!text.contains(&"x".repeat(4_100)));

		let huge = transcript(&[user(&"あ".repeat(30_000))]);
		assert!(huge.chars().count() <= MAX_TRANSCRIPT_CHARS + 10);

		// Attachments are noted by label and size, not by full content.
		let attached = ProviderMessage::User {
			content: "look".into(),
			attachments: vec![crate::mentions::ContextAttachment::new(
				"@/README.md",
				"# Readme\n",
			)],
		};
		let text = transcript(&[attached]);
		assert!(text.contains("ユーザー:\nlook"), "{text}");
		assert!(text.contains("添付: @/README.md（9 文字）"), "{text}");
		assert!(!text.contains("# Readme"), "{text}");
	}

	#[test]
	fn generates_a_summary_with_a_local_chat_server() {
		use std::io::{Read, Write};
		use std::net::TcpListener;

		let listener = TcpListener::bind("127.0.0.1:0").unwrap();
		let addr = listener.local_addr().unwrap();
		let server = std::thread::spawn(move || {
			let (mut stream, _) = listener.accept().unwrap();
			let mut request = Vec::new();
			let mut buffer = [0u8; 4096];
			loop {
				let n = stream.read(&mut buffer).unwrap();
				if n == 0 {
					break;
				}
				request.extend_from_slice(&buffer[..n]);
				let text = String::from_utf8_lossy(&request);
				if let Some(head) = text.find("\r\n\r\n") {
					let length = text[..head]
						.lines()
						.find_map(|line| {
							line.to_ascii_lowercase()
								.strip_prefix("content-length:")
								.and_then(|v| v.trim().parse::<usize>().ok())
						})
						.unwrap_or(0);
					if request.len() >= head + 4 + length {
						break;
					}
				}
			}
			let body = String::from_utf8_lossy(&request).into_owned();
			assert!(
				body.starts_with("POST /v1/chat/completions HTTP/1.1"),
				"{body}"
			);
			assert!(body.contains("Bearer test-key"), "{body}");
			assert!(body.contains("\"model\":\"summary-model\""), "{body}");
			assert!(!body.contains("\"tools\""), "{body}");
			assert!(body.contains("hello from user"), "{body}");
			let response_body = r#"{"id":"chatcmpl-test","object":"chat.completion","created":0,"model":"summary-model","choices":[{"index":0,"message":{"role":"assistant","content":"要約テキスト"},"finish_reason":"stop"}]}"#;
			write!(
				stream,
				"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
				response_body.len(),
				response_body
			)
			.unwrap();
		});

		let messages = vec![
			user("hello from user"),
			assistant("hello from assistant"),
			user("second"),
			assistant("second answer"),
			user("recent"),
			assistant("recent answer"),
		];
		let kind = AdapterKind::OpenAI;
		let client = genai::Client::builder()
			.append_provider_config(
				kind,
				(
					genai::resolver::Endpoint::from_owned(format!("http://{addr}/v1/")),
					genai::resolver::AuthData::from_single("test-key"),
				),
			)
			.build()
			.unwrap();
		let summary =
			summarize_with_client(&client, kind, "summary-model", &messages).unwrap();
		server.join().unwrap();
		assert_eq!(summary, "要約テキスト");

		let short = vec![user("only"), assistant("two")];
		assert_eq!(
			summarize(
				&CompletionTarget::genai("openai", "m", &BTreeMap::new()),
				&short
			),
			Err("圧縮できる会話がありません。".into())
		);
	}
}
