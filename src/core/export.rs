//! Conversation export: a readable Markdown transcript of a session's
//! messages and a suggested save path. Nothing here depends on NSH.

use std::path::{Path, PathBuf};

use crate::agent::ProviderMessage;

/// Extension of exported conversation files.
pub const EXPORT_EXTENSION: &str = "md";

/// Builds the Markdown transcript of `messages` with the session `title` and
/// optional workspace path. User messages include their resolved `@` mention
/// attachments; assistant text, tool calls and results, and summaries are
/// kept in conversation order.
pub fn markdown(title: &str, workspace: Option<&str>, messages: &[ProviderMessage]) -> String {
	let title = title.trim();
	let title = if title.is_empty() { "会話" } else { title };
	let mut sections = vec![format!("# {title}")];
	if let Some(workspace) = workspace.map(str::trim).filter(|path| !path.is_empty()) {
		sections.push(format!("- ワークスペース: {workspace}"));
	}
	for message in messages {
		match message {
			ProviderMessage::User {
				content,
				attachments,
			} => {
				let mut section = format!("## ユーザー\n\n{}", content.trim_end());
				for attachment in attachments {
					section.push_str(&format!(
						"\n\n### 添付: {}\n\n{}",
						attachment.label,
						attachment.content.trim_end()
					));
				}
				sections.push(section);
			}
			ProviderMessage::Assistant {
				content,
				tool_calls,
			} => {
				if content.trim().is_empty() && tool_calls.is_empty() {
					continue;
				}
				let mut section = String::from("## エージェント");
				if !content.trim().is_empty() {
					section.push_str("\n\n");
					section.push_str(content.trim_end());
				}
				if !tool_calls.is_empty() {
					section.push_str("\n\n### ツール呼び出し");
					for call in tool_calls {
						section.push_str(&format!(
							"\n\n#### {}\n\n{}",
							call.name,
							fenced_block(&call.arguments, "json")
						));
					}
				}
				sections.push(section);
			}
			ProviderMessage::Tool { content, .. } => {
				sections.push(format!("## ツール結果\n\n{}", content.trim_end()));
			}
			ProviderMessage::Summary { content } => {
				sections.push(format!("## 会話の要約\n\n{}", content.trim_end()));
			}
		}
	}
	let mut out = sections.join("\n\n");
	out.push('\n');
	out
}

/// A Markdown fenced code block whose fence is longer than any backtick run
/// inside `content`.
fn fenced_block(content: &str, language: &str) -> String {
	let mut longest = 0;
	let mut run = 0;
	for ch in content.chars() {
		if ch == '`' {
			run += 1;
			longest = longest.max(run);
		} else {
			run = 0;
		}
	}
	let fence = "`".repeat((longest + 1).max(3));
	format!(
		"{fence}{language}\n{}\n{fence}",
		content.trim_end_matches('\n')
	)
}

/// A safe file name for an exported conversation, based on `title`: Windows
/// reserved characters and control characters become `_`, trailing dots and
/// spaces are dropped, the name is capped at 80 characters and gets the
/// `.md` extension (unless it already ends in `.md`).
pub fn suggested_file_name(title: &str) -> String {
	let name: String = title
		.chars()
		.map(|ch| {
			if ch.is_control() || matches!(ch, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
			{
				'_'
			} else {
				ch
			}
		})
		.collect();
	let trimmed = name.trim().trim_end_matches(['.', ' ']);
	let fallback;
	let base = if trimmed.is_empty() {
		fallback = "conversation".to_string();
		fallback.as_str()
	} else {
		trimmed
	};
	let mut file_name: String = base.chars().take(80).collect();
	if !file_name
		.to_lowercase()
		.ends_with(&format!(".{EXPORT_EXTENSION}"))
	{
		file_name.push('.');
		file_name.push_str(EXPORT_EXTENSION);
	}
	file_name
}

/// The suggested export path: inside `workspace` when one is open, otherwise
/// under `home`, otherwise just the file name.
pub fn default_path(workspace: Option<&str>, home: Option<&Path>, title: &str) -> PathBuf {
	let name = suggested_file_name(title);
	if let Some(workspace) = workspace.map(str::trim).filter(|path| !path.is_empty()) {
		return Path::new(workspace).join(name);
	}
	if let Some(home) = home {
		return home.join(name);
	}
	PathBuf::from(name)
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::agent::ToolCall;
	use crate::core::mentions::ContextAttachment;

	#[test]
	fn exports_messages_and_attachments_as_markdown() {
		let messages = vec![
			ProviderMessage::User {
				content: "README を読んで".into(),
				attachments: vec![ContextAttachment::new("@/README.md", "# Readme\nbody")],
			},
			ProviderMessage::Assistant {
				content: "確認します。".into(),
				tool_calls: vec![ToolCall {
					id: "call-1".into(),
					name: "read_file".into(),
					arguments: r#"{"path":"README.md"}"#.into(),
				}],
			},
			ProviderMessage::Tool {
				call_id: "call-1".into(),
				content: "Applied README.md".into(),
			},
			ProviderMessage::Summary {
				content: "これまでの要約".into(),
			},
			ProviderMessage::Assistant {
				content: "完了しました。".into(),
				tool_calls: Vec::new(),
			},
		];
		let text = markdown("調査", Some("C:\\work\\app"), &messages);
		assert!(
			text.starts_with("# 調査\n\n- ワークスペース: C:\\work\\app\n\n"),
			"{text}"
		);
		assert!(
			text.contains(
				"## ユーザー\n\nREADME を読んで\n\n### 添付: @/README.md\n\n# Readme\nbody"
			)
		);
		assert!(
			text.contains(
				"## エージェント\n\n確認します。\n\n### ツール呼び出し\n\n#### read_file"
			)
		);
		assert!(
			text.contains("```json\n{\"path\":\"README.md\"}\n```"),
			"{text}"
		);
		assert!(text.contains("## ツール結果\n\nApplied README.md"));
		assert!(text.contains("## 会話の要約\n\nこれまでの要約"));
		assert!(text.ends_with("## エージェント\n\n完了しました。\n"));
	}

	#[test]
	fn uses_a_longer_fence_when_arguments_contain_backticks() {
		let messages = vec![ProviderMessage::Assistant {
			content: String::new(),
			tool_calls: vec![ToolCall {
				id: "call-1".into(),
				name: "write_file".into(),
				arguments: "```inside```".into(),
			}],
		}];
		let text = markdown("", None, &messages);
		assert!(text.starts_with("# 会話\n"), "{text}");
		assert!(!text.contains("- ワークスペース:"), "{text}");
		assert!(text.contains("````json\n```inside```\n````"), "{text}");
	}

	#[test]
	fn builds_safe_file_names_and_default_paths() {
		assert_eq!(
			suggested_file_name("hello: world? / test."),
			"hello_ world_ _ test.md"
		);
		assert_eq!(suggested_file_name("  .  "), "conversation.md");
		assert_eq!(suggested_file_name("already.md"), "already.md");
		let long = "a".repeat(100);
		assert_eq!(suggested_file_name(&long), format!("{}.md", "a".repeat(80)));

		let workspace = default_path(Some("C:\\work"), Some(Path::new("C:\\Users\\me")), "title");
		assert_eq!(workspace, PathBuf::from("C:\\work").join("title.md"));
		let home = default_path(None, Some(Path::new("C:\\Users\\me")), "title");
		assert_eq!(home, PathBuf::from("C:\\Users\\me").join("title.md"));
		assert_eq!(default_path(None, None, "title"), PathBuf::from("title.md"));
	}
}
