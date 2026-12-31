//! Sending messages: queue, streaming turns, session titles and stopping.

use super::*;

impl Controller {
	/// Sends the composer's text as a user message. Slash commands in the
	/// input are handled locally instead: `/exit` quits the app and
	/// `/compact` compresses older conversation messages.
	pub(in crate::ui) fn send(&self) {
		let text = self.input_text.get_untracked().trim().to_string();
		let pending_attachments = self.pending_attachments.get_untracked();
		if text.is_empty() && pending_attachments.is_empty() {
			return;
		}
		// Slash commands apply only to plain text; a message carrying file
		// attachments is sent normally even if its text starts with `/`.
		if pending_attachments.is_empty() {
			if text == "/exit" {
				nsh_core::element::desktop::quit();
				self.input_text.set(String::new());
				return;
			}
			if text == "/compact" {
				self.input_text.set(String::new());
				self.compact_context();
				return;
			}
		}
		if self.busy.get_untracked() {
			self.queue_message();
			return;
		}
		self.send_composer_message(false);
	}

	/// Queues the composer contents to run after the current agent turn.
	pub(in crate::ui) fn queue_message(&self) {
		if !self.busy.get_untracked() {
			self.send();
			return;
		}
		self.send_composer_message(true);
	}

	pub(in crate::ui) fn resume_queue(&self) {
		if self.busy.get_untracked() {
			return;
		}
		self.busy.set(true);
		if !self.start_next_queued_message() {
			self.busy.set(false);
		}
	}

	/// Interrupts a streaming response and immediately sends the composer text.
	/// Tool and question waits are left to finish through the normal queue path.
	pub(in crate::ui) fn interrupt_send(&self) {
		if !self.streaming.get_untracked()
			|| self.pending_question.get_untracked().is_some()
			|| self.has_pending_subagent_waits()
			|| self
				.proposals
				.get_untracked()
				.iter()
				.any(|p| matches!(p.status, ProposalStatus::Pending | ProposalStatus::Running))
		{
			self.error.set(Some(t!("chat.send_now_unavailable")));
			return;
		}
		self.immediate_send.set(true);
		self.send_composer_message(true);
	}

	pub(super) fn send_composer_message(&self, while_busy: bool) {
		let text = self.input_text.get_untracked().trim().to_string();
		let pending_attachments = self.pending_attachments.get_untracked();
		if text.is_empty() && pending_attachments.is_empty() {
			self.immediate_send.set(false);
			return;
		}
		if self.workspace.get_untracked().is_none() {
			// An empty workspace path falls back to the default workspace.
			self.open_default_workspace();
		}
		if self.workspace.get_untracked().is_none() {
			self.error.set(Some(t!("chat.workspace_required")));
			return;
		}
		self.input_text.set(String::new());
		self.pending_attachments.set(Vec::new());
		self.error.set(None);
		let first_user_message = !self
			.conversation
			.get_untracked()
			.iter()
			.any(|message| matches!(message, ProviderMessage::User { .. }));
		if self.active_session.get_untracked().is_none() {
			let session = self.new_session_data(self.workspace.get_untracked());
			self.active_session.set(Some(session.id.clone()));
			self.store.borrow_mut().insert(0, session);
		}
		let user_text = text.clone();
		let title_source = if user_text.trim().is_empty() {
			pending_attachments
				.first()
				.map(|attachment| attachment.label.clone())
				.unwrap_or_default()
		} else {
			user_text.clone()
		};
		let (mention_attachments, mention_errors) = self.resolve_mentions(&text);
		let mut attachments = pending_attachments;
		attachments.extend(mention_attachments);
		let user_message = ProviderMessage::User {
			content: text,
			attachments,
		};
		if while_busy && !self.immediate_send.replace(false) {
			self.queued_messages
				.update(|queue| queue.push(user_message));
			self.save_session();
			return;
		}
		// A finished todo list (every item completed) belongs to the previous
		// message: a new user message clears it before the turn starts.
		self.clear_finished_todos();
		self.conversation
			.update(|messages| messages.push(user_message));
		let messages = self.conversation.get_untracked();
		if while_busy {
			if let Some(flag) = self.cancel.borrow().as_ref() {
				flag.store(true, Ordering::SeqCst);
			}
			self.generation.set(self.generation.get() + 1);
			self.cancel.borrow_mut().take();
		}
		self.start_turn(messages);
		if !mention_errors.is_empty() && self.error.get_untracked().is_none() {
			self.error.set(Some(mention_errors.join(" / ")));
		}
		self.save_session();
		if first_user_message {
			self.request_session_title(title_source);
		}
	}

	/// Starts a background mini-model request for a session title. The
	/// result updates the stored session by id (even if the user switched
	/// sessions meanwhile); failures leave the fallback title in place.
	pub(super) fn request_session_title(&self, user_text: String) {
		let Some(selection) = self.effective_title_model() else {
			return;
		};
		let Ok(target) = self.make_completion_target(&selection.provider, &selection.model) else {
			return;
		};
		let Some(session_id) = self.active_session.get_untracked() else {
			return;
		};
		let (tx, rx) = tokio::sync::oneshot::channel();
		std::thread::spawn(move || {
			let result = title::generate_title(&target, &user_text);
			let _ = tx.send(result);
		});
		let ctrl = self.clone();
		let owner = self.owner;
		owner.run(move || {
			spawn(async move {
				if let Ok(Ok(generated)) = rx.await {
					ctrl.apply_generated_title(&session_id, generated);
				}
			});
		});
	}

	/// Replaces a session's fallback title with the mini model's title and
	/// persists the sidebar/session file.
	pub(super) fn apply_generated_title(&self, session_id: &str, title: String) {
		let mut store = self.store.borrow_mut();
		let Some(index) = store.iter().position(|session| session.id == session_id) else {
			return;
		};
		{
			let session = &mut store[index];
			let fallback = session::title_from_messages(&session.conversation);
			if session.title != session::DEFAULT_TITLE && session.title != fallback {
				return;
			}
			session.title = title;
			session.updated_at = session::now_millis();
		}
		let metas: Vec<SessionMeta> = store.iter().map(SessionData::meta).collect();
		let active = self.active_session.get_untracked();
		let mut save_error = None;
		if let Some(dir) = &self.data_dir {
			if let Err(error) = session::save_one(dir, &store[index]) {
				save_error = Some(error);
			}
			if let Err(error) = session::save_index(dir, active.as_deref(), &store) {
				save_error.get_or_insert(error);
			}
		}
		drop(store);
		if let Some(error) = save_error {
			self.error.set(Some(error));
		}
		self.sessions.set(metas);
	}

	/// Stops the current turn. Pending proposals are rejected without being
	/// applied, and their tool calls are answered so the conversation stays
	/// valid for the next message.
	pub(in crate::ui) fn stop(&self) {
		if let Some(flag) = self.command_cancel.borrow().as_ref() {
			flag.store(true, Ordering::SeqCst);
		}
		self.cancel_active();
		let proposals = self.proposals.get_untracked();
		let pending: Vec<ChangeProposal> = proposals
			.iter()
			.filter(|p| p.status == ProposalStatus::Pending)
			.cloned()
			.collect();
		// A command already running keeps the turn alive until it finishes.
		let running = proposals
			.iter()
			.any(|p| p.status == ProposalStatus::Running);
		// `subagent` tool calls waiting for a sub-agent that was just cancelled
		// are answered so the conversation stays valid.
		let waited: Vec<SubagentWait> =
			std::mem::take(&mut *self.pending_subagent_waits.borrow_mut());
		let question = self.pending_question.get_untracked();
		batch(|| {
			if !pending.is_empty() {
				self.proposals.update(|list| {
					for proposal in list.iter_mut() {
						if proposal.status == ProposalStatus::Pending {
							proposal.status = ProposalStatus::Rejected;
						}
					}
				});
				self.conversation.update(|messages| {
					for proposal in &pending {
						let cancelled = match &proposal.kind {
							ProposalKind::File { .. } => {
								"Cancelled by the user before approval. The file was not changed."
							}
							ProposalKind::Command { .. } => {
								"Cancelled by the user before approval. The command was not run."
							}
							ProposalKind::McpCall { .. } => {
								"Cancelled by the user before approval. The MCP tool was not run."
							}
						};
						messages.push(ProviderMessage::Tool {
							call_id: proposal.call_id.clone(),
							content: cancelled.into(),
						});
					}
				});
			}
			if !waited.is_empty() {
				self.conversation.update(|messages| {
					for wait in &waited {
						messages.push(ProviderMessage::Tool {
							call_id: wait.call_id.clone(),
							content: "Cancelled by the user. The sub-agent was stopped.".into(),
						});
					}
				});
			}
			if let Some(question) = &question {
				self.conversation.update(|messages| {
					messages.push(ProviderMessage::Tool {
						call_id: question.call_id.clone(),
						content: "Cancelled by the user. The question was not answered.".into(),
					});
				});
			}
			self.pending_question.set(None);
			self.question_answer.set(String::new());
			self.question_error.set(None);
			self.busy.set(running);
		});
		self.save_session();
	}

	/// Streams one provider turn and applies its events to the signals.
	pub(super) fn start_turn(&self, messages: Vec<ProviderMessage>) {
		let provider = match self.active_provider() {
			Ok(provider) => provider,
			Err(error) => {
				self.error.set(Some(error));
				self.busy.set(false);
				self.save_session();
				return;
			}
		};
		if let Some(flag) = self.cancel.borrow_mut().take() {
			flag.store(true, Ordering::SeqCst);
		}
		let generation = self.generation.get() + 1;
		self.generation.set(generation);
		let cancel = Arc::new(AtomicBool::new(false));
		*self.cancel.borrow_mut() = Some(cancel.clone());
		let cancel_watch = cancel.clone();
		let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
		std::thread::spawn(move || provider.stream_turn(&messages, cancel, tx));
		self.busy.set(true);
		self.streaming.set(true);
		self.tool_running.set(false);
		self.error.set(None);

		let ctrl = self.clone();
		let owner = self.owner;
		owner.run(move || {
			spawn(async move {
				let mut assistant_open = false;
				loop {
					let event = tokio::select! {
						event = rx.recv() => event,
						_ = wait_until_cancelled(&cancel_watch) => return,
						_ = tokio::time::sleep(Duration::from_secs(300)) => {
							cancel_watch.store(true, Ordering::SeqCst);
							ctrl.error.set(Some(t!("chat.response_timeout")));
							ctrl.busy.set(false);
							ctrl.tool_running.set(false);
							ctrl.cancel.borrow_mut().take();
							ctrl.save_session();
							return;
						}
					};
					let Some(event) = event else {
						break;
					};
					if ctrl.generation.get() != generation {
						return;
					}
					match event {
						ProviderEvent::TextDelta(delta) => {
							ctrl.error.set(None);
							ctrl.conversation.update(|messages| {
								if !assistant_open {
									messages.push(ProviderMessage::Assistant {
										content: String::new(),
										tool_calls: Vec::new(),
									});
									assistant_open = true;
								}
								if let Some(ProviderMessage::Assistant { content, .. }) =
									messages.last_mut()
								{
									content.push_str(&delta);
								}
							});
						}
						ProviderEvent::ToolCalls(calls) => {
							ctrl.streaming.set(false);
							if ctrl.mode.get_untracked() != AgentMode::Action {
								ctrl.error.set(Some(t!("chat.chat_mode_no_tools")));
								ctrl.busy.set(false);
								ctrl.cancel.borrow_mut().take();
								ctrl.save_session();
								return;
							}
							ctrl.conversation.update(|messages| {
								if !assistant_open {
									messages.push(ProviderMessage::Assistant {
										content: String::new(),
										tool_calls: Vec::new(),
									});
									assistant_open = true;
								}
								if let Some(ProviderMessage::Assistant { tool_calls, .. }) =
									messages.last_mut()
								{
									tool_calls.extend(calls.clone());
								}
							});
							ctrl.handle_tool_calls(calls).await;
							ctrl.save_session();
							return;
						}
						ProviderEvent::Done => {
							ctrl.streaming.set(false);
							ctrl.tool_running.set(false);
							if ctrl.start_next_queued_message() {
								return;
							}
							ctrl.busy.set(false);
							ctrl.cancel.borrow_mut().take();
							ctrl.save_session();
							ctrl.maybe_notify_response();
							ctrl.maybe_auto_compact();
							return;
						}
						ProviderEvent::Error(message) => {
							ctrl.streaming.set(false);
							ctrl.tool_running.set(false);
							ctrl.error.set(Some(message));
							ctrl.busy.set(false);
							ctrl.cancel.borrow_mut().take();
							ctrl.save_session();
							return;
						}
					}
				}
				if ctrl.generation.get() == generation
					&& ctrl.busy.get_untracked()
					&& !ctrl.has_pending_subagent_waits()
					&& !ctrl
						.proposals
						.get_untracked()
						.iter()
						.any(|p| p.status == ProposalStatus::Pending)
				{
					ctrl.streaming.set(false);
					ctrl.busy.set(false);
					ctrl.tool_running.set(false);
					ctrl.save_session();
					ctrl.maybe_notify_response();
					ctrl.maybe_auto_compact();
				}
			});
		});
	}

	/// Starts the next queued user message after a complete assistant turn.
	pub(super) fn start_next_queued_message(&self) -> bool {
		let Some(next) = self.queued_messages.get_untracked().first().cloned() else {
			return false;
		};
		self.queued_messages.update(|queue| {
			queue.remove(0);
		});
		self.clear_finished_todos();
		self.conversation.update(|messages| messages.push(next));
		self.save_session();
		self.start_turn(self.conversation.get_untracked());
		true
	}

	/// Clears the session's todo list when every item is completed (the
	/// list is finished work): a new user message starts a new task, so the
	/// review pane and the system prompt do not keep the old checklist.
	pub(super) fn clear_finished_todos(&self) {
		if todo::all_completed(&self.todos.get_untracked()) {
			self.todos.set(Vec::new());
		}
	}
}
