//! `@` mentions in the chat composer: `@/path` attaches a workspace file and
//! `@skill-name` attaches a skill's `SKILL.md` to the message's context.
//! Nothing here depends on NSH.

use serde::{Deserialize, Serialize};

/// Attached context is truncated to this many characters (the same limit as
/// the `read_file` / `read_skill` tool results).
pub const MAX_ATTACHMENT_CHARS: usize = 20_000;

/// One `@` mention written in the composer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mention {
	/// `@/relative/path`: a file of the open workspace.
	File(String),
	/// `@skill-name`: a skill of the skill catalog.
	Skill(String),
}

impl Mention {
	/// The mention as written in the composer (`@/README.md`, `@nsh-gui`).
	pub fn label(&self) -> String {
		match self {
			Mention::File(path) => format!("@/{path}"),
			Mention::Skill(name) => format!("@{name}"),
		}
	}
}

/// A resolved `@` mention attached to one user message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContextAttachment {
	/// The mention as typed (`@/README.md`, `@nsh-gui`).
	pub label: String,
	/// The attached text, truncated to [`MAX_ATTACHMENT_CHARS`].
	pub content: String,
}

impl ContextAttachment {
	/// Builds an attachment, truncating its content.
	pub fn new(label: &str, content: &str) -> Self {
		Self {
			label: label.to_string(),
			content: truncate(content, MAX_ATTACHMENT_CHARS),
		}
	}
}

/// Builds an attachment from a file the user picked in the system picker.
/// Only UTF-8 text files are accepted; `name` becomes the attachment label
/// and the content is truncated to [`MAX_ATTACHMENT_CHARS`].
pub fn attachment_from_bytes(name: &str, bytes: &[u8]) -> Result<ContextAttachment, String> {
	let name = name.trim();
	let label = if name.is_empty() { "file" } else { name };
	let text = std::str::from_utf8(bytes)
		.map_err(|_| format!("{label}: テキストファイルとして読み込めません"))?;
	Ok(ContextAttachment::new(label, text))
}

pub fn truncate(text: &str, max_chars: usize) -> String {
	if text.chars().count() <= max_chars {
		return text.to_string();
	}
	let mut out: String = text.chars().take(max_chars).collect();
	out.push_str("\n…(省略)");
	out
}

/// The byte range of the whitespace-separated token that ends `input`, or
/// `None` when `input` is empty or ends with whitespace.
pub fn trailing_token(input: &str) -> Option<(usize, usize)> {
	if input.is_empty() || input.ends_with(char::is_whitespace) {
		return None;
	}
	let start = input
		.char_indices()
		.rev()
		.find(|(_, ch)| ch.is_whitespace())
		.map(|(index, ch)| index + ch.len_utf8())
		.unwrap_or(0);
	Some((start, input.len()))
}

/// The `@` mention token being typed at the end of `input`, without its
/// leading `@` (`Some("")` right after typing `@`). `None` when the input does
/// not end with an `@` mention.
pub fn trailing_mention(input: &str) -> Option<&str> {
	let (start, end) = trailing_token(input)?;
	input[start..end].strip_prefix('@')
}

/// Every `@` mention in `input`, in order and deduplicated. Mentions are
/// whitespace-separated tokens: `@/...` names a workspace file and any other
/// `@name` names a skill.
pub fn parse_mentions(input: &str) -> Vec<Mention> {
	let mut mentions: Vec<Mention> = Vec::new();
	for token in input.split_whitespace() {
		let Some(rest) = token.strip_prefix('@') else {
			continue;
		};
		if rest.is_empty() {
			continue;
		}
		let mention = match rest.strip_prefix('/') {
			Some(path) if !path.is_empty() => Mention::File(path.to_string()),
			Some(_) => continue,
			None => Mention::Skill(rest.to_string()),
		};
		if !mentions.contains(&mention) {
			mentions.push(mention);
		}
	}
	mentions
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn parses_file_and_skill_mentions_in_order_and_deduplicates() {
		assert_eq!(parse_mentions(""), Vec::new());
		assert_eq!(parse_mentions("no mentions here"), Vec::new());
		assert_eq!(
			parse_mentions("@/README.md を読んで"),
			vec![Mention::File("README.md".into())]
		);
		assert_eq!(
			parse_mentions("見て @/src/hoge.rs と @nsh-gui と @/src/hoge.rs"),
			vec![
				Mention::File("src/hoge.rs".into()),
				Mention::Skill("nsh-gui".into()),
			]
		);
		assert_eq!(
			parse_mentions("@nsh-gui @/README.md"),
			vec![
				Mention::Skill("nsh-gui".into()),
				Mention::File("README.md".into()),
			]
		);
		// Bare `@` and `@/` are not mentions; e-mail-like tokens are skills.
		assert_eq!(parse_mentions("@ @/ "), Vec::new());
		assert_eq!(
			parse_mentions("@"),
			Vec::new()
		);
		assert_eq!(Mention::File("README.md".into()).label(), "@/README.md");
		assert_eq!(Mention::Skill("nsh-gui".into()).label(), "@nsh-gui");
	}

	#[test]
	fn finds_the_mention_being_typed_at_the_end_of_the_input() {
		assert_eq!(trailing_mention(""), None);
		assert_eq!(trailing_mention("hello"), None);
		assert_eq!(trailing_mention("@"), Some(""));
		assert_eq!(trailing_mention("@/"), Some("/"));
		assert_eq!(trailing_mention("hello @/README"), Some("/README"));
		assert_eq!(trailing_mention("hello @skill"), Some("skill"));
		// A trailing space ends the mention token.
		assert_eq!(trailing_mention("@/README "), None);
		assert_eq!(trailing_token("hello @a"), Some((6, 8)));
		assert_eq!(trailing_token("hello @a "), None);
	}

	#[test]
	fn truncates_long_attachment_content() {
		let long = "あ".repeat(MAX_ATTACHMENT_CHARS + 10);
		let attachment = ContextAttachment::new("@/long.txt", &long);
		assert_eq!(attachment.label, "@/long.txt");
		assert!(attachment.content.ends_with("…(省略)"));
		assert_eq!(
			attachment.content.chars().count(),
			MAX_ATTACHMENT_CHARS + "\n…(省略)".chars().count()
		);
		let short = ContextAttachment::new("@/a.txt", "hello");
		assert_eq!(short.content, "hello");
	}

	#[test]
	fn builds_attachments_from_picked_text_files() {
		let attachment = attachment_from_bytes("notes.txt", "こんにちは\n".as_bytes()).unwrap();
		assert_eq!(attachment.label, "notes.txt");
		assert_eq!(attachment.content, "こんにちは\n");

		let unnamed = attachment_from_bytes("   ", b"body").unwrap();
		assert_eq!(unnamed.label, "file");
		assert_eq!(unnamed.content, "body");

		let long = "x".repeat(MAX_ATTACHMENT_CHARS + 5);
		let truncated = attachment_from_bytes("long.txt", long.as_bytes()).unwrap();
		assert!(truncated.content.ends_with("…(省略)"));
		assert_eq!(
			truncated.content.chars().count(),
			MAX_ATTACHMENT_CHARS + "\n…(省略)".chars().count()
		);

		let binary = attachment_from_bytes("photo.png", &[0xff, 0xfe, 0x00]);
		assert_eq!(
			binary,
			Err("photo.png: テキストファイルとして読み込めません".into())
		);
	}
}
