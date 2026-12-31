//! The session's agent-maintained state: the goal (`set_goal` tool) and the
//! todo list (`set_todo` tool, shown in the review pane and kept in the
//! system prompt). Nothing here depends on NSH.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Most todo items kept for one session.
pub const MAX_TODOS: usize = 20;
/// Longest todo item content kept, in characters.
pub const MAX_TODO_CHARS: usize = 200;
/// Longest goal kept, in characters.
pub const MAX_GOAL_CHARS: usize = 2_000;

/// Where one todo item is in its life.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TodoStatus {
	/// Not started yet.
	#[default]
	Pending,
	/// Being worked on right now.
	InProgress,
	/// Done.
	Completed,
}

impl TodoStatus {
	/// The catalog key (`locales/`) of the label shown in the review pane.
	pub fn label_key(self) -> &'static str {
		match self {
			TodoStatus::Pending => "enum.todo_status_pending",
			TodoStatus::InProgress => "enum.todo_status_in_progress",
			TodoStatus::Completed => "enum.todo_status_completed",
		}
	}

	/// Parses a `set_todo` status value (also tolerates a few aliases).
	pub fn from_key(key: &str) -> Option<Self> {
		match key.trim().to_ascii_lowercase().as_str() {
			"pending" | "todo" => Some(TodoStatus::Pending),
			"in_progress" | "in-progress" | "inprogress" | "doing" => Some(TodoStatus::InProgress),
			"completed" | "complete" | "done" => Some(TodoStatus::Completed),
			_ => None,
		}
	}

	/// The checkbox mark used in the system prompt section.
	pub fn mark(self) -> &'static str {
		match self {
			TodoStatus::Pending => "[ ]",
			TodoStatus::InProgress => "[~]",
			TodoStatus::Completed => "[x]",
		}
	}
}

/// One item of the agent's todo list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TodoItem {
	/// What the step is, trimmed (non-empty).
	pub content: String,
	/// Where the step is in its life.
	#[serde(default)]
	pub status: TodoStatus,
}

/// Truncates `text` to `max_chars` characters.
fn truncate_chars(text: &str, max_chars: usize) -> String {
	if text.chars().count() <= max_chars {
		text.to_string()
	} else {
		text.chars().take(max_chars).collect()
	}
}

/// Normalizes a goal text: trimmed, truncated; empty clears the goal.
pub fn normalize_goal(input: &str) -> Option<String> {
	let trimmed = input.trim();
	if trimmed.is_empty() {
		None
	} else {
		Some(truncate_chars(trimmed, MAX_GOAL_CHARS))
	}
}

/// Parses the `set_goal` tool arguments (`{ goal }`) into the new goal;
/// an empty string clears it.
pub fn parse_goal(arguments: &Value) -> Result<Option<String>, String> {
	let goal = arguments
		.get("goal")
		.and_then(Value::as_str)
		.ok_or_else(|| "goal が必要です".to_string())?;
	Ok(normalize_goal(goal))
}

/// Parses the `set_todo` tool arguments (`{ todos: [{ content, status }] }`)
/// into the new list. Items without content are skipped, unknown statuses
/// fall back to `pending`, and the list is capped at [`MAX_TODOS`]. An empty
/// array clears the list.
pub fn parse_todos(arguments: &Value) -> Result<Vec<TodoItem>, String> {
	let items = arguments
		.get("todos")
		.and_then(Value::as_array)
		.ok_or_else(|| "todos は配列で指定してください".to_string())?;
	let mut todos = Vec::new();
	for item in items {
		if todos.len() >= MAX_TODOS {
			break;
		}
		let Some(content) = item
			.get("content")
			.and_then(Value::as_str)
			.map(str::trim)
			.filter(|content| !content.is_empty())
		else {
			continue;
		};
		let status = item
			.get("status")
			.and_then(Value::as_str)
			.and_then(TodoStatus::from_key)
			.unwrap_or_default();
		todos.push(TodoItem {
			content: truncate_chars(content, MAX_TODO_CHARS),
			status,
		});
	}
	Ok(todos)
}

/// The goal section of the system prompt (`None` when there is no goal).
pub fn goal_section(goal: Option<&str>) -> Option<String> {
	let goal = goal.map(str::trim).filter(|goal| !goal.is_empty())?;
	Some(format!(
		"# Goal\n\nThe user's objective for this session:\n\n{goal}"
	))
}

/// The todo section of the system prompt (`None` when the list is empty).
pub fn todo_section(todos: &[TodoItem]) -> Option<String> {
	if todos.is_empty() {
		return None;
	}
	let lines = todos
		.iter()
		.map(|item| format!("- {} {}", item.status.mark(), item.content))
		.collect::<Vec<_>>()
		.join("\n");
	Some(format!(
		"# Todo\n\nYour current todo list ([ ] pending, [~] in progress, [x] done):\n\n{lines}"
	))
}

/// Whether every todo item is completed (and the list is not empty): the
/// list is finished work, so a new user message clears it.
pub fn all_completed(todos: &[TodoItem]) -> bool {
	!todos.is_empty()
		&& todos
			.iter()
			.all(|item| item.status == TodoStatus::Completed)
}

/// A one-line summary of the todo list for the tool result, e.g.
/// `2 件 (完了 1 / 進行中 1 / 未着手 0)`.
pub fn summarize(todos: &[TodoItem]) -> String {
	let count = |status: TodoStatus| todos.iter().filter(|item| item.status == status).count();
	format!(
		"{} 件 (完了 {} / 進行中 {} / 未着手 {})",
		todos.len(),
		count(TodoStatus::Completed),
		count(TodoStatus::InProgress),
		count(TodoStatus::Pending)
	)
}

#[cfg(test)]
mod tests {
	use super::*;
	use serde_json::json;

	#[test]
	fn parses_goals_and_clears_with_an_empty_string() {
		assert_eq!(
			parse_goal(&json!({ "goal": "  Refactor the UI  " })),
			Ok(Some("Refactor the UI".into()))
		);
		assert_eq!(parse_goal(&json!({ "goal": "   " })), Ok(None));
		assert!(parse_goal(&json!({})).is_err());
		let long = "a".repeat(MAX_GOAL_CHARS + 10);
		assert_eq!(
			parse_goal(&json!({ "goal": long }))
				.unwrap()
				.unwrap()
				.chars()
				.count(),
			MAX_GOAL_CHARS
		);
	}

	#[test]
	fn parses_todos_with_statuses_and_skips_empty_items() {
		let todos = parse_todos(&json!({
			"todos": [
				{ "content": " first ", "status": "completed" },
				{ "content": "", "status": "pending" },
				{ "content": "second", "status": "in_progress" },
				{ "content": "third", "status": "nonsense" },
				{ "content": "fourth" },
			]
		}))
		.unwrap();
		assert_eq!(
			todos,
			vec![
				TodoItem {
					content: "first".into(),
					status: TodoStatus::Completed
				},
				TodoItem {
					content: "second".into(),
					status: TodoStatus::InProgress
				},
				TodoItem {
					content: "third".into(),
					status: TodoStatus::Pending
				},
				TodoItem {
					content: "fourth".into(),
					status: TodoStatus::Pending
				},
			]
		);
		assert_eq!(parse_todos(&json!({ "todos": [] })).unwrap(), Vec::new());
		assert!(parse_todos(&json!({ "todos": "x" })).is_err());
		assert!(parse_todos(&json!({})).is_err());

		let many = json!({
			"todos": (0..MAX_TODOS + 5)
				.map(|index| json!({ "content": format!("item {index}"), "status": "pending" }))
				.collect::<Vec<_>>()
		});
		assert_eq!(parse_todos(&many).unwrap().len(), MAX_TODOS);
	}

	#[test]
	fn renders_the_prompt_sections_and_summary() {
		assert_eq!(goal_section(None), None);
		assert_eq!(goal_section(Some("  ")), None);
		assert_eq!(
			goal_section(Some(" Ship it ")).unwrap(),
			"# Goal\n\nThe user's objective for this session:\n\nShip it"
		);
		assert_eq!(todo_section(&[]), None);
		let todos = vec![
			TodoItem {
				content: "one".into(),
				status: TodoStatus::Completed,
			},
			TodoItem {
				content: "two".into(),
				status: TodoStatus::InProgress,
			},
			TodoItem {
				content: "three".into(),
				status: TodoStatus::Pending,
			},
		];
		assert_eq!(
			todo_section(&todos).unwrap(),
			"# Todo\n\nYour current todo list ([ ] pending, [~] in progress, [x] done):\n\n- [x] one\n- [~] two\n- [ ] three"
		);
		// Every item completed clears the list on the next message; an empty
		// list or one with unfinished items does not.
		assert!(!all_completed(&[]));
		assert!(!all_completed(&todos));
		assert!(all_completed(&[TodoItem {
			content: "one".into(),
			status: TodoStatus::Completed,
		}]));
		assert_eq!(summarize(&todos), "3 件 (完了 1 / 進行中 1 / 未着手 1)");
		assert_eq!(TodoStatus::from_key("DONE"), Some(TodoStatus::Completed));
		assert_eq!(
			TodoStatus::from_key("in-progress"),
			Some(TodoStatus::InProgress)
		);
		assert_eq!(TodoStatus::from_key("what"), None);
		assert_eq!(TodoStatus::Pending.label_key(), "enum.todo_status_pending");
	}
}
