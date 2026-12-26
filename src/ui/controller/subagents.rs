//! Sub-agent events, status refresh and the `subagent` tool call handling.

use super::*;

impl Controller {
	/// Starts the task receiving finished-sub-agent events from the
	/// sub-agent manager and refreshing the UI's sub-agent list. Any
	/// `subagent` tool call waiting for that sub-agent is answered here.
	pub(super) fn start_subagent_events(
		&self,
		mut rx: tokio::sync::mpsc::UnboundedReceiver<SubagentEvent>,
	) {
		let ctrl = self.clone();
		let owner = self.owner;
		owner.run(move || {
			spawn(async move {
				while let Some(SubagentEvent::Finished) = rx.recv().await {
					ctrl.refresh_subagents();
					ctrl.answer_finished_subagent_waits();
				}
			});
		});
	}

	/// Mirrors the sub-agent manager's registry into the `subagents` signal
	/// shown in the review pane.
	pub(super) fn refresh_subagents(&self) {
		self.subagents
			.set(self.subagent_manager.status(None).unwrap_or_default());
	}

	/// Whether any `subagent` tool call is waiting for a sub-agent to finish.
	pub(super) fn has_pending_subagent_waits(&self) -> bool {
		!self.pending_subagent_waits.borrow().is_empty()
	}

	/// Answers `subagent` tool calls waiting for a sub-agent that has now
	/// finished: appends the result as a `Tool` message and continues the turn
	/// once nothing else is open.
	pub(super) fn answer_finished_subagent_waits(&self) {
		let generation = self.generation.get();
		let mut ready: Vec<SubagentWait> = Vec::new();
		{
			let mut waits = self.pending_subagent_waits.borrow_mut();
			let mut index = 0;
			while index < waits.len() {
				let finished = self
					.subagent_manager
					.info(&waits[index].subagent_id)
					.is_none_or(|info| info.status != subagent::SubagentStatus::Running);
				if finished {
					ready.push(waits.remove(index));
				} else {
					index += 1;
				}
			}
		}
		if ready.is_empty() {
			return;
		}
		let answers: Vec<(String, String)> = ready
			.into_iter()
			.filter(|wait| wait.generation == generation)
			.filter_map(|wait| {
				self.subagent_manager
					.info(&wait.subagent_id)
					.map(|info| (wait.call_id, info.result_text()))
			})
			.collect();
		if answers.is_empty() {
			return;
		}
		batch(|| {
			self.conversation.update(|messages| {
				for (call_id, content) in answers {
					messages.push(ProviderMessage::Tool { call_id, content });
				}
			});
			self.maybe_continue_turn();
		});
		self.save_session();
	}

	/// Handles the `subagent` tool: starts a background read-only sub-agent
	/// (`run`) or reports, waits for, cancels or lists sub-agents.
	///
	/// Returns the tool result text, or `None` when the call is `action=wait`
	/// on a still-running sub-agent: the call is recorded in
	/// `pending_subagent_waits` and answered when the sub-agent finishes.
	pub(super) fn run_subagent_tool(
		&self,
		call_id: &str,
		arg: &dyn Fn(&str) -> Option<String>,
	) -> Option<String> {
		let action = arg("action").unwrap_or_default();
		let action = action.trim();
		Some(match action {
			"run" => {
				let Some(prompt) = arg("prompt").filter(|prompt| !prompt.trim().is_empty()) else {
					return Some("Error: prompt が必要です".into());
				};
				let Some(root) = self.workspace.get_untracked() else {
					return Some("Error: ワークスペースが開かれていません".into());
				};
				let provider = match self.subagent_provider() {
					Ok(provider) => provider,
					Err(error) => return Some(format!("Error: {error}")),
				};
				let home = storage::home_dir();
				let skills =
					SkillCatalog::discover(home.as_deref(), Some(std::path::Path::new(&root)))
						.without(&self.disabled_skills.get_untracked());
				let id = self.subagent_manager.start(
					arg("name"),
					prompt,
					PathBuf::from(root),
					skills,
					provider,
				);
				self.refresh_subagents();
				format!(
					"Started sub-agent {id}. Use action=status or action=wait with id={id} to collect its result."
				)
			}
			"status" | "wait" => {
				let id = arg("id");
				let Some(id) = id.as_deref().filter(|id| !id.trim().is_empty()) else {
					return Some(self.describe_subagents());
				};
				let Some(info) = self.subagent_manager.info(id) else {
					return Some(format!("Error: サブエージェントが見つかりません: {id}"));
				};
				if action == "wait" && info.status == subagent::SubagentStatus::Running {
					self.pending_subagent_waits.borrow_mut().push(SubagentWait {
						call_id: call_id.to_string(),
						subagent_id: id.to_string(),
						generation: self.generation.get(),
					});
					return None;
				}
				if action == "wait" {
					info.result_text()
				} else {
					info.describe()
				}
			}
			"cancel" => {
				let Some(id) = arg("id").filter(|id| !id.trim().is_empty()) else {
					return Some("Error: id が必要です".into());
				};
				match self.subagent_manager.cancel(&id) {
					Ok(()) => format!("Sub-agent {id} に停止を要求しました。"),
					Err(error) => format!("Error: {error}"),
				}
			}
			"list" => self.describe_subagents(),
			other => {
				format!("Error: 不明な action です: {other}（run / status / wait / cancel / list）")
			}
		})
	}

	/// Asks the running sub-agent `id` to stop (UI button).
	pub(in crate::ui) fn cancel_subagent(&self, id: &str) {
		if self.subagent_manager.cancel(id).is_ok() {
			self.refresh_subagents();
		}
	}

	/// The `list` / `status` (without id) text: one line per sub-agent.
	pub(super) fn describe_subagents(&self) -> String {
		let agents = self.subagent_manager.status(None).unwrap_or_default();
		if agents.is_empty() {
			return "(サブエージェントはありません)".to_string();
		}
		agents
			.iter()
			.map(SubagentInfo::summary)
			.collect::<Vec<_>>()
			.join("\n")
	}

	/// Runs the tools a model turn asked for: read-only ones in background
	/// threads, mutating ones as proposals awaiting approval.
	pub(super) async fn handle_tool_calls(&self, calls: Vec<ToolCall>) {
		let Some(root) = self.workspace.get_untracked() else {
			self.error
				.set(Some("ワークスペースが開かれていません。".into()));
			self.busy.set(false);
			return;
		};
		let workspace = match Workspace::open(&root) {
			Ok(workspace) => workspace,
			Err(error) => {
				self.error.set(Some(error));
				self.busy.set(false);
				return;
			}
		};
		self.tool_running.set(true);
		let mut results: Vec<(String, String)> = Vec::new();
		let mut added: Vec<ChangeProposal> = Vec::new();
		let mut waiting_on_subagent = false;
		let mut waiting_on_question = false;
		let mut next_id = self
			.proposals
			.get_untracked()
			.iter()
			.map(|p| p.id)
			.max()
			.unwrap_or(0)
			+ 1;

		for call in calls {
			let arguments: serde_json::Value =
				serde_json::from_str(&call.arguments).unwrap_or_else(|_| serde_json::json!({}));
			let arg = |name: &str| -> Option<String> {
				arguments
					.get(name)
					.and_then(|v| v.as_str())
					.map(str::to_owned)
			};
			match call.name.as_str() {
				other if agent::is_read_only_tool(other) => {
					let root = root.clone();
					let name = other.to_string();
					let disabled = self.disabled_skills.get_untracked();
					let (tx, rx) = tokio::sync::oneshot::channel();
					std::thread::spawn(move || {
						let output = match Workspace::open(&root) {
							Ok(workspace) => {
								let home = storage::home_dir();
								let skills =
									SkillCatalog::discover(home.as_deref(), Some(workspace.root()))
										.without(&disabled);
								agent::run_read_only_tool(&workspace, &skills, &name, &arguments)
									.unwrap_or_else(|| format!("Error: 未知のツールです: {name}"))
							}
							Err(error) => format!("Error: {error}"),
						};
						let _ = tx.send(output);
					});
					let output = rx
						.await
						.unwrap_or_else(|_| "Error: ツールの実行結果を受け取れませんでした".into());
					results.push((call.id, output));
				}
				"subagent" => match self.run_subagent_tool(&call.id, &arg) {
					Some(output) => results.push((call.id, output)),
					None => {
						// `action=wait` on a running sub-agent: the call is
						// answered when the sub-agent finishes, so no result
						// is pushed and the turn waits for it.
						waiting_on_subagent = true;
					}
				},
				"set_goal" => match todo::parse_goal(&arguments) {
					Ok(goal) => {
						let summary = match &goal {
							Some(goal) => format!("Goal set: {goal}"),
							None => "Goal cleared.".to_string(),
						};
						self.goal.set(goal);
						self.save_session();
						results.push((call.id, summary));
					}
					Err(error) => results.push((call.id, format!("Error: {error}"))),
				},
				"set_todo" => match todo::parse_todos(&arguments) {
					Ok(todos) => {
						let summary = if todos.is_empty() {
							"Todo list cleared.".to_string()
						} else {
							format!("Todo list updated: {}", todo::summarize(&todos))
						};
						self.todos.set(todos);
						self.save_session();
						results.push((call.id, summary));
					}
					Err(error) => results.push((call.id, format!("Error: {error}"))),
				},
				"ask_user" => {
					let questions = parse_questions(&arguments);
					if questions.is_empty() {
						results.push((call.id, "Error: questions が必要です".into()));
					} else if self.pending_question.get_untracked().is_some() {
						results.push((call.id, "Error: すでに別の質問を待っています".into()));
					} else {
						self.pending_question.set(Some(PendingQuestion {
							call_id: call.id.clone(),
							questions: questions.clone(),
						}));
						self.question_answer.set(String::new());
						self.question_error.set(None);
						self.maybe_notify_question(&questions);
						waiting_on_question = true;
					}
				}
				"write_file" => {
					let Some(path) = arg("path") else {
						results.push((call.id, "Error: path が必要です".into()));
						continue;
					};
					let content = arg("content").unwrap_or_default();
					match workspace.read(&path) {
						Ok(before) => {
							added.push(ChangeProposal {
								id: next_id,
								call_id: call.id,
								kind: ProposalKind::File {
									path,
									before,
									after: content,
								},
								status: ProposalStatus::Pending,
							});
							next_id += 1;
						}
						Err(error) => results.push((call.id, format!("Error: {error}"))),
					}
				}
				"run_command" => {
					let Some(command) = arg("command").filter(|command| !command.trim().is_empty())
					else {
						results.push((call.id, "Error: command が必要です".into()));
						continue;
					};
					added.push(ChangeProposal {
						id: next_id,
						call_id: call.id,
						kind: ProposalKind::Command { command },
						status: ProposalStatus::Pending,
					});
					next_id += 1;
				}
				"replace_in_file" => {
					let (Some(path), Some(old_text), Some(new_text)) =
						(arg("path"), arg("old_text"), arg("new_text"))
					else {
						results
							.push((call.id, "Error: path, old_text, new_text が必要です".into()));
						continue;
					};
					match workspace.read(&path) {
						Ok(Some(before)) => {
							if old_text.is_empty() {
								results.push((call.id, "Error: old_text が空です".into()));
								continue;
							}
							let count = before.matches(&old_text).count();
							if count != 1 {
								results.push((
									call.id,
									format!(
										"Error: old_text は {path} に一意に一致する必要があります（{count} 件一致）"
									),
								));
								continue;
							}
							let after = before.replacen(&old_text, &new_text, 1);
							added.push(ChangeProposal {
								id: next_id,
								call_id: call.id,
								kind: ProposalKind::File {
									path,
									before: Some(before),
									after,
								},
								status: ProposalStatus::Pending,
							});
							next_id += 1;
						}
						Ok(None) => results
							.push((call.id, format!("Error: ファイルが見つかりません: {path}"))),
						Err(error) => results.push((call.id, format!("Error: {error}"))),
					}
				}
				other if other.starts_with(mcp::TOOL_PREFIX) => {
					let Some(spec) = self
						.mcp_tool_specs_untracked()
						.into_iter()
						.find(|spec| spec.exposed_name == other)
					else {
						results.push((
							call.id,
							format!("Error: 利用できない MCP ツールです: {other}"),
						));
						continue;
					};
					let server_fingerprint = self
						.mcp_servers
						.get_untracked()
						.iter()
						.find(|server| server.name == spec.server)
						.map(mcp::fingerprint)
						.unwrap_or_default();
					added.push(ChangeProposal {
						id: next_id,
						call_id: call.id,
						kind: ProposalKind::McpCall {
							server: spec.server,
							tool: spec.tool,
							arguments: arguments.clone(),
							server_fingerprint,
						},
						status: ProposalStatus::Pending,
					});
					next_id += 1;
				}
				other => results.push((call.id, format!("Error: 未知のツールです: {other}"))),
			}
		}

		if !results.is_empty() {
			self.conversation.update(|messages| {
				for (call_id, content) in results {
					messages.push(ProviderMessage::Tool { call_id, content });
				}
			});
		}
		// The sub-agent keeps running in the background, so the status stays
		// ツール実行中 until it reports back.
		if waiting_on_subagent {
			// The `wait` call is answered when its sub-agent finishes;
			// keep the turn alive until then.
			return;
		}
		self.tool_running.set(false);
		if waiting_on_question {
			// The `ask_user` call is answered when the user replies. Keep
			// any other proposals from this batch so no tool call is lost.
			if !added.is_empty() {
				self.proposals.update(|proposals| proposals.extend(added));
			}
			return;
		}
		if added.is_empty() {
			let messages = self.conversation.get_untracked();
			self.start_turn(messages);
		} else {
			let policy = self.approval_policy.get_untracked();
			let ids: Vec<u64> = added.iter().map(|proposal| proposal.id).collect();
			let to_judge = added.clone();
			self.proposals.update(|proposals| proposals.extend(added));
			match policy {
				ApprovalPolicy::Manual => {}
				ApprovalPolicy::FullAccess => {
					for id in ids {
						self.resolve_proposal(id, true);
					}
				}
				ApprovalPolicy::Auto => {
					for proposal in &to_judge {
						self.request_risk_judgement(proposal);
					}
				}
			}
		}
	}
}
