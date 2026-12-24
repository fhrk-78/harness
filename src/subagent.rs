//! Background read-only sub-agents started and managed through the
//! `subagent` tool. A sub-agent runs its own model turns with only the
//! read-only built-in tools (no file changes, no commands, no MCP tools) and
//! reports a final answer. Nothing here depends on NSH.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::Value;
use tokio::sync::mpsc::UnboundedSender;

use crate::agent::{self, AgentProvider, ProviderEvent, ProviderMessage, ToolCall};
use crate::skills::SkillCatalog;
use crate::workspace::Workspace;

/// The most model turns one sub-agent may run before it is stopped.
pub const MAX_STEPS: usize = 12;
/// The longest a sub-agent may run before it is stopped.
pub const MAX_RUNTIME: Duration = Duration::from_secs(300);
/// Sub-agent results are truncated to this many characters.
pub const MAX_RESULT_CHARS: usize = 20_000;
/// The longest prompt excerpt shown in a sub-agent's one-line summary.
const MAX_PROMPT_SUMMARY_CHARS: usize = 80;

/// Where a sub-agent is in its life.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SubagentStatus {
	/// Still running its turns.
	Running,
	/// Finished with its final answer text.
	Completed(String),
	/// Stopped by an error or a limit.
	Failed(String),
	/// Stopped by `cancel` (or when the session was switched / stopped).
	Cancelled,
}

impl SubagentStatus {
	/// The short status word used in tool results.
	pub fn label(&self) -> &'static str {
		match self {
			SubagentStatus::Running => "running",
			SubagentStatus::Completed(_) => "completed",
			SubagentStatus::Failed(_) => "failed",
			SubagentStatus::Cancelled => "cancelled",
		}
	}
}

/// One sub-agent as reported to the model and the UI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubagentInfo {
	/// The generated id (`sub-1`, `sub-2`, ...).
	pub id: String,
	/// The short display name (given by the model or derived from the prompt).
	pub name: String,
	/// The task prompt the sub-agent was started with.
	pub prompt: String,
	/// Where the sub-agent is in its life.
	pub status: SubagentStatus,
}

impl SubagentInfo {
	/// The full description returned by `status` and `wait`.
	pub fn describe(&self) -> String {
		let mut out = format!(
			"id: {}\nname: {}\nstatus: {}\nprompt: {}",
			self.id,
			self.name,
			self.status.label(),
			self.prompt.trim()
		);
		match &self.status {
			SubagentStatus::Completed(text) => {
				out.push_str("\nresult:\n");
				out.push_str(text);
			}
			SubagentStatus::Failed(error) => {
				out.push_str("\nerror: ");
				out.push_str(error);
			}
			_ => {}
		}
		out
	}

	/// The tool result text once the sub-agent is no longer running.
	pub fn result_text(&self) -> String {
		match &self.status {
			SubagentStatus::Completed(text) => {
				format!("Sub-agent {} completed:\n{}", self.id, text)
			}
			SubagentStatus::Failed(error) => {
				format!("Sub-agent {} failed: {}", self.id, error)
			}
			SubagentStatus::Cancelled => format!("Sub-agent {} was cancelled.", self.id),
			SubagentStatus::Running => format!("Sub-agent {} is still running.", self.id),
		}
	}

	/// The one-line summary used by `list` and `status` without an id.
	pub fn summary(&self) -> String {
		format!(
			"- id={} name={} status={} prompt={}",
			self.id,
			self.name,
			self.status.label(),
			truncate(self.prompt.trim(), MAX_PROMPT_SUMMARY_CHARS)
		)
	}
}

/// Events sent from finished sub-agents back to the controller.
#[derive(Debug, Clone)]
pub enum SubagentEvent {
	/// A sub-agent finished (completed, failed or cancelled).
	Finished,
}

struct Subagent {
	info: SubagentInfo,
	cancel: Arc<AtomicBool>,
}

struct Inner {
	agents: Mutex<BTreeMap<String, Subagent>>,
	next_id: AtomicU64,
	events: UnboundedSender<SubagentEvent>,
}

/// Owns the running sub-agents. Cheap to clone; all clones share the same
/// registry and event sender.
#[derive(Clone)]
pub struct SubagentManager {
	inner: Arc<Inner>,
}

impl SubagentManager {
	/// Creates a manager that reports finished sub-agents on `events`.
	pub fn new(events: UnboundedSender<SubagentEvent>) -> Self {
		Self {
			inner: Arc::new(Inner {
				agents: Mutex::new(BTreeMap::new()),
				next_id: AtomicU64::new(0),
				events,
			}),
		}
	}

	/// Starts a new sub-agent in a background thread and returns its id.
	/// The provider must be configured for read-only sub-agent turns.
	pub fn start(
		&self,
		name: Option<String>,
		prompt: String,
		workspace_root: PathBuf,
		skills: SkillCatalog,
		provider: Box<dyn AgentProvider>,
	) -> String {
		let sequence = self.inner.next_id.fetch_add(1, Ordering::SeqCst) + 1;
		let id = format!("sub-{sequence}");
		let name = name
			.map(|name| name.trim().to_string())
			.filter(|name| !name.is_empty())
			.unwrap_or_else(|| default_name(&prompt));
		let cancel = Arc::new(AtomicBool::new(false));
		{
			let mut agents = self.inner.agents.lock().unwrap_or_else(|e| e.into_inner());
			agents.insert(
				id.clone(),
				Subagent {
					info: SubagentInfo {
						id: id.clone(),
						name,
						prompt: prompt.clone(),
						status: SubagentStatus::Running,
					},
					cancel: cancel.clone(),
				},
			);
		}
		let inner = self.inner.clone();
		let thread_id = id.clone();
		std::thread::spawn(move || {
			let status = run_subagent(&provider, &prompt, &workspace_root, &skills, &cancel);
			let finished = {
				let mut agents = inner.agents.lock().unwrap_or_else(|e| e.into_inner());
				if let Some(agent) = agents.get_mut(&thread_id) {
					agent.info.status = status;
					true
				} else {
					false
				}
			};
			if finished {
				let _ = inner.events.send(SubagentEvent::Finished);
			}
		});
		id
	}

	/// The sub-agent `id`, or every sub-agent in id order when `None`.
	pub fn status(&self, id: Option<&str>) -> Result<Vec<SubagentInfo>, String> {
		let agents = self.inner.agents.lock().unwrap_or_else(|e| e.into_inner());
		match id {
			Some(id) => agents
				.get(id)
				.map(|agent| vec![agent.info.clone()])
				.ok_or_else(|| format!("サブエージェントが見つかりません: {id}")),
			None => Ok(agents.values().map(|agent| agent.info.clone()).collect()),
		}
	}

	/// One sub-agent's info.
	pub fn info(&self, id: &str) -> Option<SubagentInfo> {
		let agents = self.inner.agents.lock().unwrap_or_else(|e| e.into_inner());
		agents.get(id).map(|agent| agent.info.clone())
	}

	/// Asks the running sub-agent `id` to stop. Fails when it is unknown or
	/// already finished.
	pub fn cancel(&self, id: &str) -> Result<(), String> {
		let agents = self.inner.agents.lock().unwrap_or_else(|e| e.into_inner());
		let Some(agent) = agents.get(id) else {
			return Err(format!("サブエージェントが見つかりません: {id}"));
		};
		if agent.info.status != SubagentStatus::Running {
			return Err(format!("サブエージェントは既に終了しています: {id}"));
		}
		agent.cancel.store(true, Ordering::SeqCst);
		Ok(())
	}

	/// Asks every running sub-agent to stop.
	pub fn cancel_all(&self) {
		let agents = self.inner.agents.lock().unwrap_or_else(|e| e.into_inner());
		for agent in agents.values() {
			if agent.info.status == SubagentStatus::Running {
				agent.cancel.store(true, Ordering::SeqCst);
			}
		}
	}
}

/// The default sub-agent name: the prompt's first line, shortened.
fn default_name(prompt: &str) -> String {
	let line = prompt.split_whitespace().collect::<Vec<_>>().join(" ");
	let line = truncate(&line, 24);
	if line.is_empty() {
		"サブエージェント".to_string()
	} else {
		line
	}
}

fn truncate(text: &str, max_chars: usize) -> String {
	if text.chars().count() <= max_chars {
		return text.to_string();
	}
	let mut out: String = text.chars().take(max_chars).collect();
	out.push('…');
	out
}

/// Runs the sub-agent's turns until it answers, fails, is cancelled or hits
/// a limit.
fn run_subagent(
	provider: &Box<dyn AgentProvider>,
	prompt: &str,
	workspace_root: &std::path::Path,
	skills: &SkillCatalog,
	cancel: &Arc<AtomicBool>,
) -> SubagentStatus {
	let workspace = match Workspace::open(workspace_root) {
		Ok(workspace) => workspace,
		Err(error) => return SubagentStatus::Failed(error),
	};
	let mut messages = vec![ProviderMessage::User {
		content: prompt.to_string(),
		attachments: Vec::new(),
	}];
	let deadline = Instant::now() + MAX_RUNTIME;
	for _ in 0..MAX_STEPS {
		if cancel.load(Ordering::SeqCst) {
			return SubagentStatus::Cancelled;
		}
		if Instant::now() >= deadline {
			return SubagentStatus::Failed("サブエージェントがタイムアウトしました。".into());
		}
		let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
		provider.stream_turn(&messages, cancel.clone(), tx);
		let mut text = String::new();
		let mut calls: Option<Vec<ToolCall>> = None;
		let mut error: Option<String> = None;
		loop {
			if cancel.load(Ordering::SeqCst) {
				return SubagentStatus::Cancelled;
			}
			if Instant::now() >= deadline {
				cancel.store(true, Ordering::SeqCst);
				return SubagentStatus::Failed("サブエージェントがタイムアウトしました。".into());
			}
			match rx.try_recv() {
				Ok(ProviderEvent::TextDelta(delta)) => text.push_str(&delta),
				Ok(ProviderEvent::ToolCalls(list)) => {
					calls = Some(list);
					break;
				}
				Ok(ProviderEvent::Done) => break,
				Ok(ProviderEvent::Error(message)) => {
					error = Some(message);
					break;
				}
				Err(tokio::sync::mpsc::error::TryRecvError::Empty) => {
					std::thread::sleep(Duration::from_millis(10));
				}
				Err(tokio::sync::mpsc::error::TryRecvError::Disconnected) => break,
			}
		}
		if cancel.load(Ordering::SeqCst) {
			return SubagentStatus::Cancelled;
		}
		if let Some(message) = error {
			return SubagentStatus::Failed(message);
		}
		let Some(calls) = calls else {
			let text = text.trim().to_string();
			let text = if text.is_empty() {
				"(サブエージェントからの出力はありません)".to_string()
			} else {
				truncate(&text, MAX_RESULT_CHARS)
			};
			return SubagentStatus::Completed(text);
		};
		messages.push(ProviderMessage::Assistant {
			content: text,
			tool_calls: calls.clone(),
		});
		for call in calls {
			let arguments: Value =
				serde_json::from_str(&call.arguments).unwrap_or_else(|_| serde_json::json!({}));
			let output = if agent::is_read_only_tool(&call.name) {
				agent::run_read_only_tool(&workspace, skills, &call.name, &arguments)
					.unwrap_or_else(|| format!("Error: 未知のツールです: {}", call.name))
			} else {
				format!(
					"Error: サブエージェントは {} を利用できません（読み取り専用ツールのみ利用できます）",
					call.name
				)
			};
			messages.push(ProviderMessage::Tool {
				call_id: call.id.clone(),
				content: output,
			});
		}
	}
	SubagentStatus::Failed("サブエージェントのステップ上限に達しました。".into())
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn formats_status_and_result_texts() {
		let info = SubagentInfo {
			id: "sub-1".into(),
			name: "調査".into(),
			prompt: "  README を読んで  ".into(),
			status: SubagentStatus::Completed("README の内容".into()),
		};
		assert_eq!(info.status.label(), "completed");
		let described = info.describe();
		assert!(described.contains("id: sub-1"), "{described}");
		assert!(described.contains("name: 調査"), "{described}");
		assert!(described.contains("status: completed"), "{described}");
		assert!(described.contains("prompt: README を読んで"), "{described}");
		assert!(described.contains("result:\nREADME の内容"), "{described}");
		assert_eq!(
			info.result_text(),
			"Sub-agent sub-1 completed:\nREADME の内容"
		);
		assert!(info.summary().starts_with("- id=sub-1 name=調査 status=completed"));

		let failed = SubagentInfo {
			status: SubagentStatus::Failed("API エラー".into()),
			..info.clone()
		};
		assert!(failed.describe().contains("error: API エラー"));
		assert_eq!(failed.result_text(), "Sub-agent sub-1 failed: API エラー");

		let cancelled = SubagentInfo {
			status: SubagentStatus::Cancelled,
			..info.clone()
		};
		assert_eq!(cancelled.result_text(), "Sub-agent sub-1 was cancelled.");

		let running = SubagentInfo {
			status: SubagentStatus::Running,
			..info
		};
		assert_eq!(running.result_text(), "Sub-agent sub-1 is still running.");
	}

	#[test]
	fn default_names_come_from_the_prompt() {
		assert_eq!(default_name("  README を読んで  "), "README を読んで");
		assert_eq!(default_name("   "), "サブエージェント");
		let long = "あ".repeat(40);
		assert_eq!(default_name(&long).chars().count(), 25);
	}

	/// A deterministic provider for manager tests: it asks for `list_files`
	/// when the prompt mentions 一覧, then answers with the tool result.
	struct FakeProvider {
		tools: Arc<Mutex<Vec<String>>>,
	}

	impl crate::agent::AgentProvider for FakeProvider {
		fn stream_turn(
			&self,
			messages: &[ProviderMessage],
			_cancel: Arc<AtomicBool>,
			tx: UnboundedSender<ProviderEvent>,
		) {
			let tools = self.tools.clone();
			let messages = messages.to_vec();
			std::thread::spawn(move || {
				match messages.last() {
					Some(ProviderMessage::User { content, .. }) if content.contains("一覧") => {
						let arguments = serde_json::json!({}).to_string();
						tools
							.lock()
							.unwrap()
							.push("list_files".to_string());
						let _ = tx.send(ProviderEvent::ToolCalls(vec![ToolCall {
							id: "fake-1".into(),
							name: "list_files".into(),
							arguments,
						}]));
					}
					Some(ProviderMessage::Tool { content, .. }) => {
						let _ = tx.send(ProviderEvent::TextDelta(format!(
							"ツール結果: {}",
							content.trim()
						)));
						let _ = tx.send(ProviderEvent::Done);
					}
					_ => {
						let _ = tx.send(ProviderEvent::TextDelta("完了しました".into()));
						let _ = tx.send(ProviderEvent::Done);
					}
				}
			});
		}
	}

	fn wait_for_finish(manager: &SubagentManager, id: &str) -> SubagentInfo {
		for _ in 0..500 {
			let info = manager.info(id).expect("sub-agent");
			if info.status != SubagentStatus::Running {
				return info;
			}
			std::thread::sleep(Duration::from_millis(5));
		}
		panic!("sub-agent did not finish");
	}

	fn temp_workspace(name: &str) -> PathBuf {
		let base = std::env::temp_dir().join(format!(
			"harness-subagent-{name}-{}-{}",
			std::process::id(),
			std::time::SystemTime::now()
				.duration_since(std::time::UNIX_EPOCH)
				.unwrap()
				.as_nanos()
		));
		std::fs::create_dir_all(&base).unwrap();
		base
	}

	#[test]
	fn runs_read_only_subagents_and_reports_results() {
		let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
		let manager = SubagentManager::new(tx);
		let workspace = temp_workspace("run");
		std::fs::write(workspace.join("README.md"), "readme\n").unwrap();
		let tools = Arc::new(Mutex::new(Vec::new()));
		let provider: Box<dyn crate::agent::AgentProvider> = Box::new(FakeProvider {
			tools: tools.clone(),
		});
		let skills = SkillCatalog::discover(None, Some(&workspace));
		let id = manager.start(
			Some(" 調査 ".into()),
			"ファイル一覧を調べて".into(),
			workspace.clone(),
			skills,
			provider,
		);
		assert_eq!(id, "sub-1");
		let info = wait_for_finish(&manager, &id);
		assert_eq!(info.name, "調査");
		assert_eq!(
			info.status,
			SubagentStatus::Completed("ツール結果: README.md".into())
		);
		assert_eq!(*tools.lock().unwrap(), vec!["list_files".to_string()]);
		assert!(manager.status(None).unwrap().len() == 1);
		assert_eq!(manager.status(Some("missing")).unwrap_err(), "サブエージェントが見つかりません: missing");
		// The finished event was sent so the UI can refresh.
		assert!(rx.try_recv().is_ok());
		// A finished sub-agent cannot be cancelled again.
		assert!(manager.cancel(&id).is_err());
		let _ = std::fs::remove_dir_all(&workspace);
	}

	#[test]
	fn cancels_running_subagents_and_refuses_unknown_ones() {
		let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
		let manager = SubagentManager::new(tx);
		let workspace = temp_workspace("cancel");
		// A provider that never finishes on its own.
		struct HangingProvider;
		impl crate::agent::AgentProvider for HangingProvider {
			fn stream_turn(
				&self,
				_messages: &[ProviderMessage],
				cancel: Arc<AtomicBool>,
				_tx: UnboundedSender<ProviderEvent>,
			) {
				std::thread::spawn(move || {
					for _ in 0..1000 {
						if cancel.load(Ordering::SeqCst) {
							return;
						}
						std::thread::sleep(Duration::from_millis(2));
					}
				});
			}
		}
		let id = manager.start(
			None,
			"待って".into(),
			workspace.clone(),
			SkillCatalog::default(),
			Box::new(HangingProvider),
		);
		assert_eq!(manager.info(&id).unwrap().name, "待って");
		manager.cancel(&id).unwrap();
		let info = wait_for_finish(&manager, &id);
		assert_eq!(info.status, SubagentStatus::Cancelled);
		assert_eq!(
			manager.cancel("missing").unwrap_err(),
			"サブエージェントが見つかりません: missing"
		);
		// cancel_all asks every running sub-agent to stop.
		let id2 = manager.start(
			None,
			"待って".into(),
			workspace.clone(),
			SkillCatalog::default(),
			Box::new(HangingProvider),
		);
		manager.cancel_all();
		assert_eq!(wait_for_finish(&manager, &id2).status, SubagentStatus::Cancelled);
		let _ = std::fs::remove_dir_all(&workspace);
	}

	#[test]
	fn reports_a_failure_when_the_workspace_is_missing() {
		let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
		let manager = SubagentManager::new(tx);
		let missing = std::env::temp_dir().join("harness-subagent-missing-workspace-xyz");
		let provider: Box<dyn crate::agent::AgentProvider> = Box::new(FakeProvider {
			tools: Arc::new(Mutex::new(Vec::new())),
		});
		let id = manager.start(
			None,
			"調査".into(),
			missing,
			SkillCatalog::default(),
			provider,
		);
		let info = wait_for_finish(&manager, &id);
		assert!(matches!(info.status, SubagentStatus::Failed(_)), "{info:?}");
	}
}
