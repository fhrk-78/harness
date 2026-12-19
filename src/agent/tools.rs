//! Shared prompt and tool definitions for every genai provider.

use serde_json::{Value, json};

use super::AgentMode;
use super::mcp::McpToolSpec;

/// The system instructions sent to the model: the enabled built-in
/// segments, enabled user segments, the workspace's `AGENTS.md` and the
/// skill catalog.
pub(crate) fn system_prompt(
	agents_md: Option<&str>,
	skills_catalog: Option<&str>,
	prompt_settings: &crate::system_prompt::PromptSettings,
	mode: AgentMode,
) -> String {
	crate::system_prompt::compose(agents_md, skills_catalog, prompt_settings, mode)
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
			"description": "Proposes running a shell command in the workspace root (cmd /C on Windows, sh -c elsewhere). The user must approve it before it runs; its exit code, stdout and stderr are returned.",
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
