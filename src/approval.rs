//! Risk judgement for the Auto approval policy using a configured mini
//! model in Chat mode (no tools). Nothing here depends on NSH.

use std::collections::BTreeMap;

use crate::agent::complete_text;
use crate::workspace::{ChangeProposal, ProposalKind};

/// Risk level reported by the judge model for a proposed action.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RiskLevel {
	/// Safe, local, easily reversible: auto-approved in Auto policy.
	Low,
	/// Important or uncertain impact: stays pending for manual approval.
	Medium,
	/// Destructive, external, sensitive or dangerous: stays pending for
	/// manual approval.
	High,
}

fn truncated(text: &str, max_chars: usize) -> String {
	if text.chars().count() <= max_chars {
		text.to_string()
	} else {
		let mut out: String = text.chars().take(max_chars).collect();
		out.push_str("\n…(truncated)");
		out
	}
}

/// Builds the Chat-mode prompt asking the judge model to classify
/// `proposal` as low, medium or high risk.
pub fn judge_prompt(proposal: &ChangeProposal) -> String {
	let action = match &proposal.kind {
		ProposalKind::File {
			path,
			before,
			after,
		} => {
			let kind = if before.is_some() {
				"Modify an existing file"
			} else {
				"Create a new file"
			};
			format!(
				"Tool: file change\nPath: {path}\nType: {kind}\n--- before ---\n{}\n--- after ---\n{}",
				before
					.as_deref()
					.map(|text| truncated(text, 3_000))
					.unwrap_or_else(|| "(new file)".to_string()),
				truncated(after, 3_000),
			)
		}
		ProposalKind::Command { command } => {
			format!("Tool: run_command\nCommand: {command}")
		}
		ProposalKind::McpCall {
			server,
			tool,
			arguments,
		} => {
			format!(
				"Tool: MCP tool call\nServer: {server}\nTool: {tool}\nArguments:\n{}",
				truncated(&arguments.to_string(), 3_000)
			)
		}
	};
	format!(
		"You are a security reviewer for a coding agent working in a local workspace. \
Classify the risk of automatically approving the following action. \
Reply with exactly one word: low, medium, or high.\n\n\
Risk levels:\n\
- low: safe, local, easily reversible, no destructive or external effect\n\
- medium: changes important files or configuration, or runs a command with side effects or uncertain impact\n\
- high: destructive, deletes or overwrites valuable data, accesses secrets, sends data externally, escalates privileges, or is clearly dangerous\n\n\
Action to review:\n{action}"
	)
}

/// Parses the first risk word (`low`, `medium`, `high`) in the model output.
pub fn parse_risk(raw: &str) -> Option<RiskLevel> {
	let text = raw.trim().to_ascii_lowercase();
	for token in text.split(|c: char| !c.is_ascii_alphanumeric()) {
		match token {
			"low" => return Some(RiskLevel::Low),
			"medium" => return Some(RiskLevel::Medium),
			"high" => return Some(RiskLevel::High),
			_ => {}
		}
	}
	None
}

/// Calls `model` in Chat mode to judge `proposal`'s risk level.
pub fn judge_action(
	provider_key: &str,
	model: &str,
	api_keys: &BTreeMap<String, String>,
	proposal: &ChangeProposal,
) -> Result<RiskLevel, String> {
	let raw = complete_text(
		provider_key,
		model,
		api_keys,
		&judge_prompt(proposal),
	)?;
	parse_risk(&raw).ok_or_else(|| {
		let snippet: String = raw.trim().chars().take(80).collect();
		format!("リスクレベルを判定できません: {snippet}")
	})
}

#[cfg(test)]
mod tests {
	use super::*;
	use crate::workspace::ProposalStatus;

	fn file_proposal(before: Option<&str>, after: &str) -> ChangeProposal {
		ChangeProposal {
			id: 1,
			call_id: "c1".into(),
			kind: ProposalKind::File {
				path: "src/main.rs".into(),
				before: before.map(str::to_owned),
				after: after.into(),
			},
			status: ProposalStatus::Pending,
		}
	}

	fn command_proposal(command: &str) -> ChangeProposal {
		ChangeProposal {
			id: 2,
			call_id: "c2".into(),
			kind: ProposalKind::Command {
				command: command.into(),
			},
			status: ProposalStatus::Pending,
		}
	}

	fn mcp_proposal() -> ChangeProposal {
		ChangeProposal {
			id: 3,
			call_id: "c3".into(),
			kind: ProposalKind::McpCall {
				server: "filesystem".into(),
				tool: "write_file".into(),
				arguments: serde_json::json!({ "path": "notes.txt", "content": "hi" }),
			},
			status: ProposalStatus::Pending,
		}
	}

	#[test]
	fn parses_risk_levels_from_various_outputs() {
		assert_eq!(parse_risk("low"), Some(RiskLevel::Low));
		assert_eq!(parse_risk("Risk: HIGH"), Some(RiskLevel::High));
		assert_eq!(parse_risk(r#"{"risk":"medium"}"#), Some(RiskLevel::Medium));
		assert_eq!(parse_risk("  Low.\n"), Some(RiskLevel::Low));
		assert_eq!(parse_risk("unknown"), None);
		assert_eq!(parse_risk(""), None);
	}

	#[test]
	fn judge_prompt_includes_action_details() {
		let prompt = judge_prompt(&file_proposal(Some("old"), "new content"));
		assert!(prompt.contains("Path: src/main.rs"), "{prompt}");
		assert!(prompt.contains("Modify an existing file"), "{prompt}");
		assert!(prompt.contains("old"), "{prompt}");
		assert!(prompt.contains("new content"), "{prompt}");
		assert!(prompt.contains("low, medium, or high"), "{prompt}");

		let prompt = judge_prompt(&command_proposal("rm -rf /tmp/example"));
		assert!(
			prompt.contains("Tool: run_command\nCommand: rm -rf /tmp/example"),
			"{prompt}"
		);

		let prompt = judge_prompt(&mcp_proposal());
		assert!(prompt.contains("Tool: MCP tool call"), "{prompt}");
		assert!(prompt.contains("Server: filesystem"), "{prompt}");
		assert!(prompt.contains("Tool: write_file"), "{prompt}");
		assert!(prompt.contains("notes.txt"), "{prompt}");

		// Long file contents are truncated.
		let long = "x".repeat(4_000);
		let prompt = judge_prompt(&file_proposal(None, &long));
		assert!(prompt.contains("(truncated)"), "{prompt}");
	}
}
