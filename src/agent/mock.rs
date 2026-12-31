//! A deterministic provider for tests and demos: it proposes creating
//! `hello.txt` (or, when asked about a command, running `echo`), then finishes
//! once the proposal is decided.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use tokio::sync::mpsc::UnboundedSender;

use super::{AgentMode, AgentProvider, ProviderEvent, ProviderMessage, ToolCall, ToolScope};

pub struct MockProvider {
	mode: AgentMode,
	tool_scope: ToolScope,
}

impl MockProvider {
	pub fn new(mode: AgentMode) -> Self {
		Self {
			mode,
			tool_scope: ToolScope::All,
		}
	}

	/// Restricts the mock to a tool scope (read-only for sub-agents).
	pub fn with_scope(mut self, tool_scope: ToolScope) -> Self {
		self.tool_scope = tool_scope;
		self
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
		let tool_scope = self.tool_scope;
		std::thread::spawn(move || {
			let send = |event: ProviderEvent| -> bool { tx.send(event).is_ok() };
			// Long pauses for the "ゆっくり" prompt so E2E can observe the
			// in-progress status before the mock finishes.
			let slow = matches!(
				&last,
				Some(ProviderMessage::User { content, .. }) if content.contains("ゆっくり")
			);
			let sleep = move |cancel: &Arc<AtomicBool>| -> bool {
				let step = if slow { 40 } else { 1 };
				for _ in 0..10 {
					if cancel.load(Ordering::SeqCst) {
						return false;
					}
					std::thread::sleep(Duration::from_millis(step));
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
				// Sub-agent turns only offer the read-only tools: answer a
				// prompt that mentions サブエージェント directly without tools,
				// and use `search_files` for anything else.
				Some(ProviderMessage::User { content, .. })
					if tool_scope == ToolScope::ReadOnly =>
				{
					for chunk in ["サブエージェントが調査しました。", " 結果を返します。"]
					{
						if !sleep(&cancel) || !send(ProviderEvent::TextDelta(chunk.into())) {
							return;
						}
					}
					if content.contains("ファイル検索") {
						let arguments =
							serde_json::json!({ "pattern": "Search Target" }).to_string();
						let _ = send(ProviderEvent::ToolCalls(vec![ToolCall {
							id: "mock-sub-search-1".into(),
							name: "search_files".into(),
							arguments,
						}]));
					} else {
						let _ = send(ProviderEvent::Done);
					}
				}
				Some(ProviderMessage::User { content, .. }) if content.contains("質問して") => {
					for chunk in ["確認したいことがあります。", " 質問に答えてください。"]
					{
						if !sleep(&cancel) || !send(ProviderEvent::TextDelta(chunk.into())) {
							return;
						}
					}
					let arguments = serde_json::json!({
						"questions": [
							"どのファイルを編集しますか？",
							"変更の期限や条件はありますか？"
						]
					})
					.to_string();
					let _ = send(ProviderEvent::ToolCalls(vec![ToolCall {
						id: "mock-question-1".into(),
						name: "ask_user".into(),
						arguments,
					}]));
				}
				Some(ProviderMessage::User { content, .. })
					if content.contains("サブエージェント") =>
				{
					for chunk in ["了解しました。", " サブエージェントを呼び出します。"]
					{
						if !sleep(&cancel) || !send(ProviderEvent::TextDelta(chunk.into())) {
							return;
						}
					}
					let arguments = serde_json::json!({
						"action": "run",
						"name": "調査",
						"prompt": if content.contains("待機") {
							"ファイル検索をして ゆっくり README を確認"
						} else {
							"README を確認"
						},
					})
					.to_string();
					let _ = send(ProviderEvent::ToolCalls(vec![ToolCall {
						id: "mock-subagent-1".into(),
						name: "subagent".into(),
						arguments,
					}]));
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
					let arguments = serde_json::json!({ "text": "hello mcp" }).to_string();
					let _ = send(ProviderEvent::ToolCalls(vec![ToolCall {
						id: "mock-mcp-1".into(),
						name: "mcp__mock__echo".into(),
						arguments,
					}]));
				}
				Some(ProviderMessage::User { content, .. }) if content.contains("大量検索") => {
					for chunk in ["了解しました。", " まとめて検索します。"] {
						if !sleep(&cancel) || !send(ProviderEvent::TextDelta(chunk.into())) {
							return;
						}
					}
					let calls = (1..=6)
						.map(|number| ToolCall {
							id: format!("mock-many-{number}"),
							name: "search_files".into(),
							arguments: serde_json::json!({
								"pattern": format!("Search Target {number}")
							})
							.to_string(),
						})
						.collect();
					let _ = send(ProviderEvent::ToolCalls(calls));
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
					let arguments = serde_json::json!({ "pattern": "Search Target" }).to_string();
					let _ = send(ProviderEvent::ToolCalls(vec![ToolCall {
						id: "mock-search-1".into(),
						name: "search_files".into(),
						arguments,
					}]));
				}
				Some(ProviderMessage::User { content, .. }) if content.contains("TODO 完了") => {
					for chunk in ["了解しました。", " TODO をすべて完了にします。"]
					{
						if !sleep(&cancel) || !send(ProviderEvent::TextDelta(chunk.into())) {
							return;
						}
					}
					let todo_arguments = serde_json::json!({
						"todos": [
							{ "content": "調査", "status": "completed" },
							{ "content": "実装", "status": "completed" }
						]
					})
					.to_string();
					let _ = send(ProviderEvent::ToolCalls(vec![ToolCall {
						id: "mock-todo-all-1".into(),
						name: "set_todo".into(),
						arguments: todo_arguments,
					}]));
				}
				Some(ProviderMessage::User { content, .. }) if content.contains("TODO") => {
					for chunk in ["了解しました。", " 目標と TODO を設定します。"]
					{
						if !sleep(&cancel) || !send(ProviderEvent::TextDelta(chunk.into())) {
							return;
						}
					}
					let goal_arguments = serde_json::json!({ "goal": "UI を整える" }).to_string();
					let todo_arguments = serde_json::json!({
						"todos": [
							{ "content": "調査", "status": "completed" },
							{ "content": "実装", "status": "in_progress" },
							{ "content": "テスト", "status": "pending" }
						]
					})
					.to_string();
					let _ = send(ProviderEvent::ToolCalls(vec![
						ToolCall {
							id: "mock-goal-1".into(),
							name: "set_goal".into(),
							arguments: goal_arguments,
						},
						ToolCall {
							id: "mock-todo-1".into(),
							name: "set_todo".into(),
							arguments: todo_arguments,
						},
					]));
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
				Some(ProviderMessage::Tool { call_id, .. }) if call_id == "mock-sub-search-1" => {
					if send(ProviderEvent::TextDelta(
						"サブエージェントのファイル検索が完了しました。".into(),
					)) {
						let _ = send(ProviderEvent::Done);
					}
				}
				Some(ProviderMessage::Tool { call_id, .. }) if call_id == "mock-chain-1" => {
					for chunk in ["1件目を確認しました。", " 続けて検索します。"]
					{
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
				Some(ProviderMessage::Tool { call_id, .. }) if call_id == "mock-question-1" => {
					if send(ProviderEvent::TextDelta(
						"回答ありがとうございます。完了です。".into(),
					)) {
						let _ = send(ProviderEvent::Done);
					}
				}
				Some(ProviderMessage::Tool { call_id, .. }) if call_id == "mock-search-1" => {
					if send(ProviderEvent::TextDelta("検索しました。完了です。".into()))
					{
						let _ = send(ProviderEvent::Done);
					}
				}
				Some(ProviderMessage::Tool { call_id, .. })
					if call_id.starts_with("mock-many-") =>
				{
					if send(ProviderEvent::TextDelta("大量検索が完了しました。".into()))
					{
						let _ = send(ProviderEvent::Done);
					}
				}
				Some(ProviderMessage::Tool { call_id, .. }) if call_id == "mock-chain-2" => {
					if send(ProviderEvent::TextDelta("連続検索が完了しました。".into()))
					{
						let _ = send(ProviderEvent::Done);
					}
				}
				Some(ProviderMessage::Tool { content, .. })
					if content.starts_with("Started sub-agent") =>
				{
					for chunk in ["サブエージェントを開始しました。", " 完了を待ちます。"]
					{
						if !sleep(&cancel) || !send(ProviderEvent::TextDelta(chunk.into())) {
							return;
						}
					}
					let arguments =
						serde_json::json!({ "action": "wait", "id": "sub-1" }).to_string();
					let _ = send(ProviderEvent::ToolCalls(vec![ToolCall {
						id: "mock-subagent-wait-1".into(),
						name: "subagent".into(),
						arguments,
					}]));
				}
				Some(ProviderMessage::Tool { content, .. }) if content.starts_with("Sub-agent") => {
					let reply = if content.contains("completed") {
						"サブエージェントの結果を受け取りました。完了です。"
					} else {
						"サブエージェントは結果を返しませんでした。"
					};
					if send(ProviderEvent::TextDelta(reply.into())) {
						let _ = send(ProviderEvent::Done);
					}
				}
				Some(ProviderMessage::Tool { call_id, .. }) if call_id == "mock-todo-all-1" => {
					for chunk in ["TODO をすべて完了にしました。", " 完了です。"]
					{
						if !sleep(&cancel) || !send(ProviderEvent::TextDelta(chunk.into())) {
							return;
						}
					}
					let _ = send(ProviderEvent::Done);
				}
				Some(ProviderMessage::Tool { call_id, .. }) if call_id == "mock-todo-1" => {
					for chunk in ["目標と TODO を設定しました。", " 完了です。"] {
						if !sleep(&cancel) || !send(ProviderEvent::TextDelta(chunk.into())) {
							return;
						}
					}
					let _ = send(ProviderEvent::Done);
				}
				Some(ProviderMessage::Tool { call_id, .. }) if call_id == "mock-goal-1" => {
					let _ = send(ProviderEvent::Done);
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
