//! Shared OpenAI-compatible helpers: the system prompt assembly, the flat
//! tool definitions every API wraps, and the `/models` listing. The actual
//! inference requests go through the Responses API adapter
//! ([`super::responses`]).

use std::time::Duration;

use serde_json::{Value, json};

use super::AgentMode;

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

/// The function tools every OpenAI-compatible model is offered, in the flat
/// shape (name, description, parameters); the Responses API wraps them with
/// `type: "function"`.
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

/// Fetches the model ids an OpenAI-compatible endpoint lists at
/// `GET {base_url}/models`, sending `extra_headers` (e.g. OpenCode Go's
/// `x-opencode-session`) as well as the Bearer token.
pub fn fetch_models(
	base_url: &str,
	api_key: &str,
	extra_headers: &[(String, String)],
) -> Result<Vec<String>, String> {
	let base = base_url.trim().trim_end_matches('/');
	if base.is_empty() {
		return Err("ベースURLを入力してください".into());
	}
	let url = format!("{base}/models");
	let agent: ureq::Agent = ureq::Agent::config_builder()
		.http_status_as_error(false)
		.timeout_global(Some(Duration::from_secs(30)))
		.timeout_connect(Some(Duration::from_secs(15)))
		.build()
		.into();
	let mut request = agent.get(&url).header("Accept", "application/json");
	let token = api_key.trim();
	if !token.is_empty() {
		request = request.header("Authorization", &format!("Bearer {token}"));
	}
	for (name, value) in extra_headers {
		request = request.header(name.as_str(), value.as_str());
	}
	let mut response = request
		.call()
		.map_err(|error| format!("モデル一覧を取得できません: {error}"))?;
	let status = response.status();
	let text = response.body_mut().read_to_string().unwrap_or_default();
	if !status.is_success() {
		let message = serde_json::from_str::<Value>(&text)
			.ok()
			.and_then(|value| {
				value
					.pointer("/error/message")
					.and_then(|message| message.as_str())
					.map(str::to_owned)
			})
			.unwrap_or_else(|| text.chars().take(200).collect());
		return Err(format!(
			"モデル一覧を取得できません (HTTP {status}): {message}"
		));
	}
	parse_models_response(&text)
}

/// Parses an OpenAI-compatible `GET /models` response
/// (`{ "data": [{ "id": "…" }] }`; also accepts `models[].id` / `name`),
/// returning the ids sorted and deduplicated.
pub fn parse_models_response(text: &str) -> Result<Vec<String>, String> {
	let value: Value = serde_json::from_str(text)
		.map_err(|error| format!("モデル一覧の応答が不正です: {error}"))?;
	let list = value
		.get("data")
		.and_then(|data| data.as_array())
		.or_else(|| value.get("models").and_then(|models| models.as_array()))
		.ok_or_else(|| "モデル一覧の応答に data がありません".to_string())?;
	let mut models = Vec::new();
	for item in list {
		let id = item
			.as_str()
			.map(str::to_owned)
			.or_else(|| item.get("id").and_then(|id| id.as_str()).map(str::to_owned))
			.or_else(|| {
				item.get("name")
					.and_then(|name| name.as_str())
					.map(str::to_owned)
			});
		if let Some(id) = id {
			let id = id.trim().to_string();
			if !id.is_empty() && !models.contains(&id) {
				models.push(id);
			}
		}
	}
	models.sort();
	Ok(models)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn parses_models_lists_sorted_and_deduplicated() {
		let text =
			r#"{"object":"list","data":[{"id":"model-b"},{"id":"model-a"},{"id":"model-b"}]}"#;
		assert_eq!(
			parse_models_response(text).unwrap(),
			vec!["model-a", "model-b"]
		);
		let alt = r#"{"models":[{"name":"m2"},{"id":"m1"}]}"#;
		assert_eq!(parse_models_response(alt).unwrap(), vec!["m1", "m2"]);
		assert!(parse_models_response("{}").is_err());
		assert!(parse_models_response("not json").is_err());
	}

	#[test]
	fn fetches_models_from_a_local_compatible_server() {
		use std::io::{Read, Write};
		use std::net::TcpListener;

		let listener = TcpListener::bind("127.0.0.1:0").unwrap();
		let addr = listener.local_addr().unwrap();
		let server = std::thread::spawn(move || {
			let (mut stream, _) = listener.accept().unwrap();
			let mut buffer = [0u8; 4096];
			let n = stream.read(&mut buffer).unwrap();
			let request = String::from_utf8_lossy(&buffer[..n]).into_owned();
			assert!(request.starts_with("GET /v1/models HTTP/1.1"), "{request}");
			assert!(request.contains("Bearer test-key"), "{request}");
			assert!(request.contains("x-opencode-session: ses_test"), "{request}");
			let body = r#"{"object":"list","data":[{"id":"model-b"},{"id":"model-a"}]}"#;
			write!(
				stream,
				"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
				body.len(),
				body
			)
			.unwrap();
		});
		let models = fetch_models(
			&format!("http://{addr}/v1/"),
			"test-key",
			&[("x-opencode-session".into(), "ses_test".into())],
		)
		.unwrap();
		server.join().unwrap();
		assert_eq!(models, vec!["model-a", "model-b"]);
	}
}
