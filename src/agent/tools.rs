//! Shared prompt and tool definitions for every genai provider.

use serde_json::{Value, json};

use super::AgentMode;
use super::mcp::McpToolSpec;
use crate::core::skills::SkillCatalog;
use crate::core::workspace::Workspace;

/// The system instructions sent to the model: the enabled built-in
/// segments, enabled user segments, the workspace's `AGENTS.md`, the
/// skill catalog, and (in Action mode) the session goal and todo list.
pub(crate) fn system_prompt(
	agents_md: Option<&str>,
	skills_catalog: Option<&str>,
	prompt_settings: &crate::core::system_prompt::PromptSettings,
	mode: AgentMode,
	state: crate::core::system_prompt::PromptState<'_>,
) -> String {
	crate::core::system_prompt::compose_with_state(
		agents_md,
		skills_catalog,
		prompt_settings,
		mode,
		state,
	)
}

/// The function tools the agent offers: flat specs (name, description,
/// parameters). [`super::genai_provider`] converts them to genai tools; the
/// context estimator counts their JSON.
pub(crate) fn tool_specs() -> Value {
	json!([
		{
			"name": "list_files",
			"description": "Lists files in the workspace, up to 200 entries.",
			"parameters": {
				"type": "object",
				"properties": {
					"path": {
						"type": "string",
						"description": "Folder relative to the workspace root (omit for the root)."
					}
				}
			}
		},
		{
			"name": "search_files",
			"description": "Searches text files in the workspace with a regular expression and returns matching lines as path:line: text. Pass path to a single file to search just that file, or a folder to search recursively (the whole workspace when omitted). Read-only; no approval is needed.",
			"parameters": {
				"type": "object",
				"properties": {
					"pattern": {
						"type": "string",
						"description": "Regular expression (Rust regex syntax) matched against each line."
					},
					"path": {
						"type": "string",
						"description": "Optional file or folder relative to the workspace root (default: the whole workspace). A file searches that file only; a folder searches recursively."
					},
					"include": {
						"type": "string",
						"description": "Optional regular expression matched against workspace-relative file paths when searching a folder (e.g. \\.rs$)."
					}
				},
				"required": ["pattern"]
			}
		},
		{
			"name": "read_file",
			"description": "Reads a text file from the workspace.",
			"parameters": {
				"type": "object",
				"properties": {
					"path": { "type": "string", "description": "Path relative to the workspace root." }
				},
				"required": ["path"]
			}
		},
		{
			"name": "read_skill",
			"description": "Reads a skill's instructions from the available skills catalog. Omit path to read the skill's SKILL.md; pass a relative path to read a bundled file inside the skill's folder.",
			"parameters": {
				"type": "object",
				"properties": {
					"name": { "type": "string", "description": "The skill's name from the available skills catalog." },
					"path": { "type": "string", "description": "Optional path relative to the skill's folder (default: SKILL.md)." }
				},
				"required": ["name"]
			}
		},
		{
			"name": "ask_user",
			"description": "Asks the user clarifying questions when the request is ambiguous or missing key details. Use this on the first turn in response to a new request, before changing files or running commands, and wait for the user's answer. Pass one or more concise questions about the unclear points; the user's reply is returned as the tool result.",
			"parameters": {
				"type": "object",
				"properties": {
					"questions": {
						"type": "array",
						"items": { "type": "string" },
						"description": "One or more concise questions for the user about the unclear points."
					}
				},
				"required": ["questions"]
			}
		},
		{
			"name": "subagent",
			"description": "Starts and manages background read-only research sub-agents. action=run starts a new sub-agent with a prompt and returns its id immediately; action=status returns one sub-agent's state (id) or all of them (no id); action=wait returns the final result of a sub-agent, waiting until it finishes when it is still running; action=cancel stops a running sub-agent; action=list lists every sub-agent. Sub-agents can use the read-only tools (list_files, search_files, read_file, read_skill) only, cannot change files or run commands, and report their final answer as text.",
			"parameters": {
				"type": "object",
				"properties": {
					"action": {
						"type": "string",
						"enum": ["run", "status", "wait", "cancel", "list"],
						"description": "What to do: run, status, wait, cancel or list."
					},
					"prompt": {
						"type": "string",
						"description": "The task for the new sub-agent (required for action=run)."
					},
					"name": {
						"type": "string",
						"description": "Optional short label for the sub-agent (action=run)."
					},
					"id": {
						"type": "string",
						"description": "The sub-agent id (required for status, wait and cancel)."
					}
				},
				"required": ["action"]
			}
		},
		{
			"name": "set_goal",
			"description": "Sets the session's goal: the objective you are working towards. Call it at the start of a multi-step task with a short goal statement and refine it when the objective changes. Pass an empty goal to clear it. The goal is kept for you across turns and is not shown in the UI.",
			"parameters": {
				"type": "object",
				"properties": {
					"goal": {
						"type": "string",
						"description": "The goal to work towards (an empty string clears the goal)."
					}
				},
				"required": ["goal"]
			}
		},
		{
			"name": "set_todo",
			"description": "Replaces your todo list with the given items. Use it to plan multi-step work and keep it current: mark the step you are working on in_progress, completed steps completed, and re-pending anything that still needs work. The list is shown to the user in the review pane and repeated in your prompt. Pass an empty list to clear it.",
			"parameters": {
				"type": "object",
				"properties": {
					"todos": {
						"type": "array",
						"description": "The full todo list in order (at most 20 items).",
						"items": {
							"type": "object",
							"properties": {
								"content": {
									"type": "string",
									"description": "What the step is."
								},
								"status": {
									"type": "string",
									"enum": ["pending", "in_progress", "completed"],
									"description": "Where the step is: pending, in_progress or completed."
								}
							},
							"required": ["content", "status"]
						}
					}
				},
				"required": ["todos"]
			}
		},
		{
			"name": "write_file",
			"description": "Proposes creating or replacing a file with the given full content. The user must approve the change before it is written.",
			"parameters": {
				"type": "object",
				"properties": {
					"path": { "type": "string", "description": "Path relative to the workspace root." },
					"content": { "type": "string", "description": "The file's full new content." }
				},
				"required": ["path", "content"]
			}
		},
		{
			"name": "replace_in_file",
			"description": "Proposes replacing one exact occurrence of old_text with new_text in an existing file. The user must approve the change before it is written.",
			"parameters": {
				"type": "object",
				"properties": {
					"path": { "type": "string", "description": "Path relative to the workspace root." },
					"old_text": { "type": "string", "description": "The exact text to replace; it must occur exactly once." },
					"new_text": { "type": "string", "description": "The replacement text." }
				},
				"required": ["path", "old_text", "new_text"]
			}
		},
		{
			"name": "run_command",
			"description": "Proposes running a shell command in the workspace root (PowerShell on Windows, preferring pwsh.exe then powershell.exe with cmd.exe fallback; sh -c elsewhere). The user must approve it before it runs; its exit code, stdout and stderr are returned.",
			"parameters": {
				"type": "object",
				"properties": {
					"command": { "type": "string", "description": "The command line to run." }
				},
				"required": ["command"]
			}
		}
	])
}

/// The built-in tools that only read: they run immediately without the
/// approval flow. These are the only tools offered to sub-agents.
pub(crate) fn is_read_only_tool(name: &str) -> bool {
	matches!(
		name,
		"list_files" | "search_files" | "read_file" | "read_skill"
	)
}

/// Runs one read-only built-in tool (`list_files`, `search_files`,
/// `read_file`, `read_skill`) and returns its output text, or `None` when
/// `name` is not a read-only tool.
pub(crate) fn run_read_only_tool(
	workspace: &Workspace,
	skills: &SkillCatalog,
	name: &str,
	arguments: &Value,
) -> Option<String> {
	let arg = |key: &str| -> Option<String> {
		arguments
			.get(key)
			.and_then(|value| value.as_str())
			.map(str::to_owned)
	};
	match name {
		"list_files" => {
			let path = arg("path");
			let output = match workspace.list(path.as_deref()) {
				Ok(files) if files.is_empty() => "(ファイルはありません)".to_string(),
				Ok(files) => files.join("\n"),
				Err(error) => format!("Error: {error}"),
			};
			Some(output)
		}
		"search_files" => {
			let Some(pattern) = arg("pattern") else {
				return Some("Error: pattern が必要です".into());
			};
			let path = arg("path");
			let include = arg("include");
			let output = match workspace.search(&pattern, path.as_deref(), include.as_deref()) {
				Ok(result) if result.matches.is_empty() => "(一致する行はありません)".to_string(),
				Ok(result) => {
					let mut lines: Vec<String> = result
						.matches
						.iter()
						.map(|item| {
							format!(
								"{}:{}: {}",
								item.path,
								item.line,
								truncate_search_line(&item.text)
							)
						})
						.collect();
					if result.truncated {
						lines.push(format!(
							"…(一致が {} 件に達したため打ち切り)",
							result.matches.len()
						));
					}
					lines.join("\n")
				}
				Err(error) => format!("Error: {error}"),
			};
			Some(output)
		}
		"read_file" => {
			let Some(path) = arg("path") else {
				return Some("Error: path が必要です".into());
			};
			let output = match workspace.read(&path) {
				Ok(Some(content)) => truncate(&content, 20_000),
				Ok(None) => format!("Error: ファイルが見つかりません: {path}"),
				Err(error) => format!("Error: {error}"),
			};
			Some(output)
		}
		"read_skill" => {
			let Some(name) = arg("name") else {
				return Some("Error: name が必要です".into());
			};
			let path = arg("path");
			let output = match skills.read(&name, path.as_deref()) {
				Ok(content) => content,
				Err(error) => format!("Error: {error}"),
			};
			Some(output)
		}
		_ => None,
	}
}

/// Truncates `text` to `max_chars` characters, appending a note when it was
/// cut.
fn truncate(text: &str, max_chars: usize) -> String {
	if text.chars().count() <= max_chars {
		return text.to_string();
	}
	let mut out: String = text.chars().take(max_chars).collect();
	out.push_str("\n…(省略)");
	out
}

/// Truncates one search result line to 300 characters for the tool result.
fn truncate_search_line(line: &str) -> String {
	if line.chars().count() <= 300 {
		line.to_string()
	} else {
		let mut out: String = line.chars().take(300).collect();
		out.push('…');
		out
	}
}

/// MCP tools in the same flat spec shape as [`tool_specs`].
pub(crate) fn mcp_tool_specs(tools: &[McpToolSpec]) -> Value {
	Value::Array(
		tools
			.iter()
			.map(|tool| {
				json!({
					"name": tool.exposed_name,
					"description": tool.description,
					"parameters": tool.schema.clone(),
				})
			})
			.collect(),
	)
}
