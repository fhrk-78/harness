//! Unit tests for the `compact` module.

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
		attachments: vec![crate::core::mentions::ContextAttachment::new(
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
	let summary = summarize_with_client(&client, kind, "summary-model", &messages).unwrap();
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
