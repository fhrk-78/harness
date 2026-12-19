//! Generates a concise session title with a configured mini model through
//! the OpenAI-compatible provider in Chat mode (no tools). Nothing here
//! depends on NSH.

use crate::providers::ProviderApi;
use crate::session;

fn title_prompt(user_message: &str) -> String {
	let request: String = user_message.chars().take(4_000).collect();
	format!(
		"Write a concise title for the following user request. \
Reply with only the title, in the same language as the request, \
at most 28 characters, without quotes or trailing punctuation.\n\n\
User request:\n{request}"
	)
}

/// Cleans a model's title output: first non-empty line, no surrounding
/// quotes, no `Title:` prefix, whitespace collapsed, at most 28 characters.
pub fn clean_title(raw: &str) -> Option<String> {
	let mut line = raw.lines().map(str::trim).find(|line| !line.is_empty())?;
	for prefix in ["Title:", "title:", "タイトル:", "タイトル："] {
		if let Some(rest) = line.strip_prefix(prefix) {
			line = rest.trim();
			break;
		}
	}
	let line = line
		.trim_matches(|c: char| {
			matches!(c, '"' | '\'' | '`' | '“' | '”' | '「' | '」' | '『' | '』')
		})
		.trim();
	if line.is_empty() {
		None
	} else {
		Some(session::short_title(line))
	}
}

/// Calls `model` (through `api`) in Chat mode to generate a title for
/// `user_message`, sending `extra_headers` (e.g. OpenCode Go's session
/// header). The returned title is cleaned and capped to 28 characters.
pub fn generate_title(
	api: ProviderApi,
	base_url: &str,
	api_key: &str,
	model: &str,
	extra_headers: &[(String, String)],
	user_message: &str,
) -> Result<String, String> {
	let raw = crate::agent::complete_text(
		api,
		base_url,
		api_key,
		model,
		extra_headers,
		&title_prompt(user_message),
	)?;
	clean_title(&raw).ok_or_else(|| "タイトルを生成できませんでした".into())
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn cleans_model_titles() {
		assert_eq!(
			clean_title("\"Fix login bug\"").as_deref(),
			Some("Fix login bug")
		);
		assert_eq!(
			clean_title("Title: `Add user export`\n\nThanks").as_deref(),
			Some("Add user export")
		);
		assert_eq!(
			clean_title("「日本語のタイトル」").as_deref(),
			Some("日本語のタイトル")
		);
		assert_eq!(clean_title("  \n "), None);
		let long = clean_title(&"a".repeat(40)).unwrap();
		assert_eq!(long.chars().count(), 29);
		assert!(long.ends_with('…'));
	}

	#[test]
	fn generates_a_title_with_a_local_chat_server() {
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
				body.starts_with("POST /v1/responses HTTP/1.1"),
				"{body}"
			);
			assert!(body.contains("\"model\":\"mini-model\""), "{body}");
			assert!(body.contains("\"instructions\""), "{body}");
			assert!(!body.contains("\"tools\""), "{body}");
			assert!(body.contains("Write a concise title"), "{body}");
			assert!(body.contains("Fix the login bug"), "{body}");
			let response_body = concat!(
				"data: {\"type\":\"response.output_text.delta\",\"delta\":\"\\\"Fix login bug\\\"\"}\n\n",
				"data: {\"type\":\"response.completed\",\"response\":{}}\n\n",
			);
			write!(
				stream,
				"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
				response_body.len(),
				response_body
			)
			.unwrap();
		});

		let title = generate_title(
			ProviderApi::OpenAICompatible,
			&format!("http://{addr}/v1"),
			"test-key",
			"mini-model",
			&[],
			"Fix the login bug",
		)
		.unwrap();
		server.join().unwrap();
		assert_eq!(title, "Fix login bug");
	}
}
