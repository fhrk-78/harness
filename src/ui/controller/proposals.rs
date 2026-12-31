//! Tool proposals: risk judgement, approve/reject and continuing the turn.

use super::*;

impl Controller {
	/// Asks the configured judge model for a risk level of `proposal` in the
	/// Auto approval policy. Low risk is approved automatically; medium/high
	/// risk (or judge failures / no judge model) stay pending for the user.
	pub(super) fn request_risk_judgement(&self, proposal: &ChangeProposal) {
		let Some(selection) = self.effective_judge_model() else {
			return;
		};
		let Ok(target) = self.make_completion_target(&selection.provider, &selection.model) else {
			return;
		};
		let Some(session_id) = self.active_session.get_untracked() else {
			return;
		};
		let proposal_id = proposal.id;
		let proposal_for_judge = proposal.clone();
		let (tx, rx) = tokio::sync::oneshot::channel();
		std::thread::spawn(move || {
			let result = approval::judge_action(&target, &proposal_for_judge);
			let _ = tx.send(result);
		});
		let ctrl = self.clone();
		let owner = self.owner;
		owner.run(move || {
			spawn(async move {
				if let Ok(Ok(RiskLevel::Low)) = rx.await
					&& ctrl.active_session.get_untracked().as_deref() == Some(session_id.as_str())
				{
					let still_pending = ctrl.proposals.get_untracked().iter().any(|proposal| {
						proposal.id == proposal_id && proposal.status == ProposalStatus::Pending
					});
					if still_pending {
						ctrl.resolve_proposal(proposal_id, true);
					}
				}
			});
		});
	}

	/// Changes the status of proposal `id`.
	pub(super) fn set_proposal_status(&self, id: u64, status: ProposalStatus) {
		self.proposals.update(|proposals| {
			if let Some(item) = proposals.iter_mut().find(|p| p.id == id) {
				item.status = status;
			}
		});
	}

	/// Continues the turn once every proposal has been decided and no command
	/// is still running.
	pub(super) fn maybe_continue_turn(&self) {
		if !self.busy.get_untracked() {
			return;
		}
		if self
			.proposals
			.get_untracked()
			.iter()
			.any(|p| matches!(p.status, ProposalStatus::Pending | ProposalStatus::Running))
		{
			return;
		}
		if self.has_pending_subagent_waits() {
			return;
		}
		if self.pending_question.get_untracked().is_some() {
			return;
		}
		let messages = self.conversation.get_untracked();
		self.start_turn(messages);
	}

	/// Records a decision on proposal `id`, answers the model's tool call and
	/// continues the turn if nothing else is open.
	pub(super) fn finish_decision(
		&self,
		id: u64,
		call_id: String,
		status: ProposalStatus,
		content: String,
	) {
		batch(|| {
			self.set_proposal_status(id, status);
			self.conversation.update(|messages| {
				messages.push(ProviderMessage::Tool { call_id, content });
			});
			self.maybe_continue_turn();
		});
		self.save_session();
	}

	/// Approves or rejects a pending proposal, answers the model, and continues
	/// the turn once no proposal is pending.
	pub(in crate::ui) fn resolve_proposal(&self, id: u64, approve: bool) {
		let Some(proposal) = self
			.proposals
			.get_untracked()
			.into_iter()
			.find(|p| p.id == id && p.status == ProposalStatus::Pending)
		else {
			return;
		};
		match proposal.kind {
			ProposalKind::File {
				path,
				before,
				after,
			} => {
				let (status, result) = if approve {
					let root = self.workspace.get_untracked().unwrap_or_default();
					match Workspace::open(&root)
						.and_then(|workspace| workspace.apply(&path, before.as_deref(), &after))
					{
						Ok(()) => (ProposalStatus::Applied, format!("Applied: wrote {path}")),
						Err(error) => (
							ProposalStatus::Failed(error.clone()),
							format!("Apply failed: {error}"),
						),
					}
				} else {
					(
						ProposalStatus::Rejected,
						"Rejected by the user. The file was not changed.".to_string(),
					)
				};
				self.finish_decision(id, proposal.call_id, status, result);
			}
			ProposalKind::Command { command } => {
				if !approve {
					self.finish_decision(
						id,
						proposal.call_id,
						ProposalStatus::Rejected,
						"Rejected by the user. The command was not run.".to_string(),
					);
					return;
				}
				let root = self.workspace.get_untracked().unwrap_or_default();
				let workspace = match Workspace::open(&root) {
					Ok(workspace) => workspace,
					Err(error) => {
						self.finish_decision(
							id,
							proposal.call_id,
							ProposalStatus::Failed(error.clone()),
							format!("Command failed: {error}"),
						);
						return;
					}
				};
				self.set_proposal_status(id, ProposalStatus::Running);
				self.save_session();
				let session_id = self.active_session.get_untracked();
				let call_id = proposal.call_id;
				let cancel = Arc::new(AtomicBool::new(false));
				*self.command_cancel.borrow_mut() = Some(cancel.clone());
				let thread_cancel = cancel.clone();
				let (tx, rx) = tokio::sync::oneshot::channel();
				std::thread::spawn(move || {
					let result = workspace.run_command_with_cancel(
						&command,
						Duration::from_secs(120),
						Some(&thread_cancel),
					);
					let _ = tx.send(result);
				});
				let ctrl = self.clone();
				let owner = self.owner;
				owner.run(move || {
					spawn(async move {
						let result = rx.await.unwrap_or_else(|_| {
							Err(t!("controller.command_result_receive_failed"))
						});
						if ctrl
							.command_cancel
							.borrow()
							.as_ref()
							.is_some_and(|flag| Arc::ptr_eq(flag, &cancel))
						{
							ctrl.command_cancel.borrow_mut().take();
						}
						let cancelled = matches!(&result, Ok(output) if output.cancelled);
						let (status, content) = match result {
							Ok(output) => command_result(&output),
							Err(error) => (
								ProposalStatus::Failed(error.clone()),
								format!("Command failed: {error}"),
							),
						};
						let still_active = session_id.is_some()
							&& ctrl.active_session.get_untracked() == session_id;
						if still_active {
							batch(|| {
								ctrl.set_proposal_status(id, status);
								ctrl.conversation.update(|messages| {
									messages.push(ProviderMessage::Tool { call_id, content });
								});
								if cancelled {
									ctrl.busy.set(false);
								} else {
									ctrl.maybe_continue_turn();
								}
							});
							ctrl.save_session();
						} else if let Some(session_id) = &session_id {
							ctrl.apply_stored_command_result(
								session_id, id, status, &call_id, &content,
							);
						}
					});
				});
			}
			ProposalKind::McpCall {
				server,
				tool,
				arguments,
				server_fingerprint,
			} => {
				if !approve {
					self.finish_decision(
						id,
						proposal.call_id,
						ProposalStatus::Rejected,
						"Rejected by the user. The MCP tool was not run.".to_string(),
					);
					return;
				}
				let current_fingerprint = self
					.mcp_servers
					.get_untracked()
					.iter()
					.find(|config| config.name == server)
					.map(mcp::fingerprint)
					.unwrap_or_default();
				if server_fingerprint.is_empty() || current_fingerprint != server_fingerprint {
					let error = t!("controller.mcp_config_changed");
					self.finish_decision(
						id,
						proposal.call_id,
						ProposalStatus::Failed(error.to_string()),
						format!("MCP tool failed: {error}"),
					);
					return;
				}
				self.set_proposal_status(id, ProposalStatus::Running);
				self.save_session();
				let session_id = self.active_session.get_untracked();
				let call_id = proposal.call_id;
				let mcp = self.mcp.clone();
				let tool_name = tool.clone();
				let (tx, rx) = tokio::sync::oneshot::channel();
				std::thread::spawn(move || {
					let result = mcp.call_tool(&server, &tool, arguments);
					let _ = tx.send(result);
				});
				let ctrl = self.clone();
				let owner = self.owner;
				owner.run(move || {
					spawn(async move {
						let result = rx
							.await
							.unwrap_or_else(|_| Err(t!("controller.mcp_result_receive_failed")));
						let (status, content) = match result {
							Ok(text) => (
								ProposalStatus::Applied,
								format!("MCP tool finished ({tool_name}):\n{text}"),
							),
							Err(error) => (
								ProposalStatus::Failed(error.clone()),
								format!("MCP tool failed: {error}"),
							),
						};
						let still_active = session_id.is_some()
							&& ctrl.active_session.get_untracked() == session_id;
						if still_active {
							batch(|| {
								ctrl.set_proposal_status(id, status);
								ctrl.conversation.update(|messages| {
									messages.push(ProviderMessage::Tool { call_id, content });
								});
								ctrl.maybe_continue_turn();
							});
							ctrl.save_session();
						} else if let Some(session_id) = &session_id {
							ctrl.apply_stored_command_result(
								session_id, id, status, &call_id, &content,
							);
						}
					});
				});
			}
		}
	}
}
