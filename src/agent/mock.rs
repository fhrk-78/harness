//! A deterministic provider for tests and demos: it proposes creating
//! `hello.txt` (or, when asked about a command, running `echo`), then finishes
//! once the proposal is decided.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use tokio::sync::mpsc::UnboundedSender;

use super::{AgentMode, AgentProvider, ProviderEvent, ProviderMessage, ToolCall};

pub struct MockProvider {
	mode: AgentMode,
}

impl MockProvider {
	pub fn new(mode: AgentMode) -> Self {
		Self { mode }
	}
}

impl AgentProvider for MockProvider {
	fn stream_turn(
		&self,
		messages: &[ProviderMessage],
		cancel: Arc<AtomicBool>,
		tx: UnboundedSender<ProviderEvent>,
	) {
		let last = messages.last().cloned();
		let mode = self.mode;
		std::thread::spawn(move || {
			let send = |event: ProviderEvent| -> bool { tx.send(event).is_ok() };
			let sleep = |cancel: &Arc<AtomicBool>| -> bool {
				for _ in 0..10 {
					if cancel.load(Ordering::SeqCst) {
						return false;
					}
					std::thread::sleep(Duration::from_millis(1));
				}
				true
			};
			match last {
				Some(ProviderMessage::User { .. }) if mode == AgentMode::Chat => {
					for chunk in ["了解しました。", " Chat モードのためツールは使用しません。"]
					{
						if !sleep(&cancel) || !send(ProviderEvent::TextDelta(chunk.into())) {
							return;
						}
					}
					let _ = send(ProviderEvent::Done);
				}
				Some(ProviderMessage::User { content, .. }) if content.contains("コマンド") => {
					for chunk in ["了解しました。", " コマンドの実行を提案します。"]
					{
						if !sleep(&cancel) || !send(ProviderEvent::TextDelta(chunk.into())) {
							return;
						}
					}
					let arguments =
						serde_json::json!({ "command": "echo mock-command-ok" }).to_string();
					let _ = send(ProviderEvent::ToolCalls(vec![ToolCall {
						id: "mock-command-1".into(),
						name: "run_command".into(),
						arguments,
					}]));
				}
				Some(ProviderMessage::User { content, .. }) if content.contains("MCP") => {
					for chunk in ["了解しました。", " MCP ツールの実行を提案します。"]
					{
						if !sleep(&cancel) || !send(ProviderEvent::TextDelta(chunk.into())) {
							return;
						}
					}
					let arguments =
						serde_json::json!({ "text": "hello mcp" }).to_string();
					let _ = send(ProviderEvent::ToolCalls(vec![ToolCall {
						id: "mock-mcp-1".into(),
						name: "mcp__mock__echo".into(),
						arguments,
					}]));
				}
				Some(ProviderMessage::User { content, .. }) if content.contains("連続検索") => {
					for chunk in ["了解しました。", " 順番に検索します。"] {
						if !sleep(&cancel) || !send(ProviderEvent::TextDelta(chunk.into())) {
							return;
						}
					}
					let arguments = serde_json::json!({ "pattern": "first" }).to_string();
					let _ = send(ProviderEvent::ToolCalls(vec![ToolCall {
						id: "mock-chain-1".into(),
						name: "search_files".into(),
						arguments,
					}]));
				}
				Some(ProviderMessage::User { content, .. }) if content.contains("検索") => {
					for chunk in ["了解しました。", " 正規表現でファイルを検索します。"]
					{
						if !sleep(&cancel) || !send(ProviderEvent::TextDelta(chunk.into())) {
							return;
						}
					}
					let arguments =
						serde_json::json!({ "pattern": "Search Target" }).to_string();
					let _ = send(ProviderEvent::ToolCalls(vec![ToolCall {
						id: "mock-search-1".into(),
						name: "search_files".into(),
						arguments,
					}]));
				}
				Some(ProviderMessage::User { .. }) => {
					for chunk in ["了解しました。", " `hello.txt` を作成する提案をします。"]
					{
						if !sleep(&cancel) || !send(ProviderEvent::TextDelta(chunk.into())) {
							return;
						}
					}
					let arguments = serde_json::json!({
						"path": "hello.txt",
						"content": "Hello from harness!\n",
					})
					.to_string();
					let _ = send(ProviderEvent::ToolCalls(vec![ToolCall {
						id: "mock-call-1".into(),
						name: "write_file".into(),
						arguments,
					}]));
				}
				Some(ProviderMessage::Tool { call_id, .. }) if call_id == "mock-chain-1" => {
					for chunk in ["1件目を確認しました。", " 続けて検索します。"] {
						if !sleep(&cancel) || !send(ProviderEvent::TextDelta(chunk.into())) {
							return;
						}
					}
					let arguments = serde_json::json!({ "pattern": "second" }).to_string();
					let _ = send(ProviderEvent::ToolCalls(vec![ToolCall {
						id: "mock-chain-2".into(),
						name: "search_files".into(),
						arguments,
					}]));
				}
				Some(ProviderMessage::Tool { call_id, .. }) if call_id == "mock-search-1" => {
					if send(ProviderEvent::TextDelta("検索しました。完了です。".into())) {
						let _ = send(ProviderEvent::Done);
					}
				}
				Some(ProviderMessage::Tool { call_id, .. }) if call_id == "mock-chain-2" => {
					if send(ProviderEvent::TextDelta("連続検索が完了しました。".into())) {
						let _ = send(ProviderEvent::Done);
					}
				}
				Some(ProviderMessage::Tool { content, .. }) => {
					if !sleep(&cancel) {
						return;
					}
					let reply = if content.starts_with("Command finished") {
						"コマンドを実行しました。完了です。"
					} else if content.starts_with("MCP tool finished") {
						"MCP ツールを実行しました。完了です。"
					} else if content.starts_with("MCP tool") && content.contains("failed") {
						"MCP ツールの実行に失敗しました。"
					} else if content.starts_with("Applied") {
						"変更を適用しました。完了です。"
					} else if content.starts_with("Rejected") && content.contains("MCP") {
						"MCP ツールは実行しませんでした。"
					} else if content.starts_with("Cancelled") && content.contains("MCP") {
						"MCP ツールは実行しませんでした。"
					} else {
						"変更は適用しませんでした。"
					};
					if send(ProviderEvent::TextDelta(reply.into())) {
						let _ = send(ProviderEvent::Done);
					}
				}
				_ => {
					let _ = send(ProviderEvent::TextDelta("（Mock プロバイダです）".into()));
					let _ = send(ProviderEvent::Done);
				}
			}
		});
	}
}
