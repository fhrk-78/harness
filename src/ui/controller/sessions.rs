//! Sessions and workspace switching: load/save, open workspace, switch, delete.

use super::*;

impl Controller {
	/// Loads `session` into the active view signals without cancelling any
	/// worker (callers cancel before switching sessions).
	pub(super) fn show_session(&self, session: &SessionData) {
		let (provider, model) = self.resolve_provider_selection(
			session.selected_provider.as_deref(),
			&session.selected_model,
		);
		let pending_question = session.pending_question.clone();
		let queued_messages = session.queued_messages.clone();
		let goal = session.goal.clone();
		let todos = session.todos.clone();
		let pending = pending_question.is_some()
			|| session
				.proposals
				.iter()
				.any(|p| matches!(p.status, ProposalStatus::Pending | ProposalStatus::Running));
		batch(|| {
			self.active_session.set(Some(session.id.clone()));
			self.workspace_input.set(
				session
					.workspace
					.as_deref()
					.map(display_path)
					.unwrap_or_default(),
			);
			self.workspace.set(session.workspace.clone());
			self.conversation.set(session.conversation.clone());
			self.expanded_tool_groups.set(BTreeSet::new());
			self.tool_group_pages.set(BTreeMap::new());
			self.pending_attachments.set(Vec::new());
			self.proposals.set(session.proposals.clone());
			self.pending_question.set(pending_question);
			self.queued_messages.set(queued_messages);
			self.goal.set(goal);
			self.todos.set(todos);
			self.question_answer.set(String::new());
			self.question_error.set(None);
			self.busy.set(pending);
			self.tool_running.set(false);
			self.selected_provider.set(provider);
			self.selected_model.set(model);
			self.mode.set(session.mode);
			self.approval_policy.set(session.approval_policy);
			self.error.set(None);
		});
	}

	/// Syncs the active signals into the session store (updating the title
	/// from the first user message while it is still the default), refreshes
	/// the sidebar list and writes the active session and index to disk.
	pub(super) fn save_session(&self) {
		let workspace = self.workspace.get_untracked();
		let provider = self.selected_provider.get_untracked();
		let model = self.selected_model.get_untracked();
		let mode = self.mode.get_untracked();
		let approval_policy = self.approval_policy.get_untracked();
		let conversation = self.conversation.get_untracked();
		let proposals = self.proposals.get_untracked();
		let pending_question = self.pending_question.get_untracked();
		let queued_messages = self.queued_messages.get_untracked();
		let goal = self.goal.get_untracked();
		let todos = self.todos.get_untracked();
		let active = self.active_session.get_untracked();
		let mut store = self.store.borrow_mut();
		if let Some(id) = &active {
			if let Some(data) = store.iter_mut().find(|session| &session.id == id) {
				data.workspace = workspace;
				data.selected_provider = provider;
				data.selected_model = model;
				data.mode = mode;
				data.approval_policy = approval_policy;
				data.conversation = conversation;
				data.proposals = proposals;
				data.pending_question = pending_question;
				data.queued_messages = queued_messages;
				data.goal = goal;
				data.todos = todos;
				if data.title.is_empty() || data.title == session::DEFAULT_TITLE {
					let derived = session::title_from_messages(&data.conversation);
					if derived != session::DEFAULT_TITLE {
						data.title = derived;
					}
				}
				data.updated_at = session::now_millis();
			}
		}
		let metas: Vec<SessionMeta> = store.iter().map(SessionData::meta).collect();
		let mut save_error = None;
		if let Some(dir) = &self.data_dir {
			if let Some(id) = &active {
				if let Some(data) = store.iter().find(|session| &session.id == id) {
					if let Err(error) = session::save_one(dir, data) {
						save_error = Some(error);
					}
				}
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

	/// Creates an empty session attached to `workspace` with the current
	/// provider and model selected.
	pub(super) fn new_session_data(&self, workspace: Option<String>) -> SessionData {
		SessionData {
			schema_version: session::SCHEMA_VERSION,
			id: session::new_id(),
			workspace,
			title: session::DEFAULT_TITLE.to_string(),
			selected_provider: self.selected_provider.get_untracked(),
			selected_model: self.selected_model.get_untracked(),
			mode: self.mode.get_untracked(),
			approval_policy: self.approval_policy.get_untracked(),
			conversation: Vec::new(),
			proposals: Vec::new(),
			pending_question: None,
			queued_messages: Vec::new(),
			goal: None,
			todos: Vec::new(),
			updated_at: session::now_millis(),
		}
	}

	pub(super) fn find_session_slot(
		&self,
		predicate: impl Fn(&SessionData) -> bool,
	) -> Option<usize> {
		self.store
			.borrow()
			.iter()
			.position(|session| predicate(session))
	}

	/// The folder for the default workspace (`<data_dir>/defaultworkspace`),
	/// created when missing. `None` in headless runs without a data directory.
	fn default_workspace(&self) -> Option<Result<PathBuf, String>> {
		let dir = self.data_dir.as_deref()?;
		Some(storage::ensure_default_workspace(dir))
	}

	/// Opens the folder typed in the workspace input: selects the session
	/// already linked to that folder (if any) or creates a new one. An empty
	/// input uses the default workspace under the data directory.
	pub(in crate::ui) fn open_workspace(&self) {
		let raw = self.workspace_input.get_untracked();
		let path = if raw.trim().is_empty() {
			match self.default_workspace() {
				Some(Ok(path)) => path,
				Some(Err(error)) => {
					self.error.set(Some(error));
					return;
				}
				None => PathBuf::from(raw.trim()),
			}
		} else {
			PathBuf::from(raw.trim())
		};
		self.open_workspace_path(&path);
	}

	/// Opens the default workspace (`<data_dir>/defaultworkspace`, created when
	/// missing) at startup: reuses the session already linked to it, or
	/// creates one. Does nothing in headless runs without a data directory.
	pub(super) fn open_default_workspace(&self) {
		match self.default_workspace() {
			Some(Ok(path)) => {
				self.workspace_input
					.set(display_path(&path.to_string_lossy()));
				self.open_workspace_path(&path);
			}
			Some(Err(error)) => self.error.set(Some(error)),
			None => {}
		}
	}

	/// Opens `path` as the workspace: selects the session already linked to
	/// that folder or creates a new one.
	fn open_workspace_path(&self, path: &Path) {
		match Workspace::open(path) {
			Ok(workspace) => {
				self.cancel_active();
				// Keep the current session's state before switching.
				self.save_session();
				let root = workspace.root().to_string_lossy().into_owned();
				let existing = self
					.find_session_slot(|session| {
						session
							.workspace
							.as_deref()
							.is_some_and(|ws| same_workspace(ws, &root))
					})
					.and_then(|index| self.store.borrow().get(index).cloned());
				if let Some(session) = existing {
					self.show_session(&session);
				} else {
					let session = self.new_session_data(Some(root));
					self.store.borrow_mut().insert(0, session.clone());
					self.show_session(&session);
				}
				self.save_session();
			}
			Err(error) => self.error.set(Some(error)),
		}
	}

	/// Selects a session from the sidebar: restores its workspace, provider,
	/// conversation and proposals.
	pub(in crate::ui) fn select_session(&self, id: &str) {
		if self.active_session.get_untracked().as_deref() == Some(id) {
			return;
		}
		let target = self
			.store
			.borrow()
			.iter()
			.find(|session| session.id == id)
			.cloned();
		let Some(target) = target else {
			return;
		};
		if let Some(workspace) = target.workspace.as_deref() {
			if !std::path::Path::new(workspace).is_dir() {
				self.error.set(Some(t!(
					"session.workspace_missing",
					path = display_path(workspace)
				)));
				return;
			}
		}
		self.cancel_active();
		self.save_session();
		self.show_session(&target);
		self.save_session();
	}

	/// Asks for confirmation before deleting session `id`.
	pub(in crate::ui) fn ask_delete_session(&self, id: &str) {
		let Some(meta) = self
			.sessions
			.get_untracked()
			.into_iter()
			.find(|session| session.id == id)
		else {
			return;
		};
		batch(|| {
			self.session_delete.set(Some(meta));
			self.error.set(None);
		});
	}

	/// Closes the session delete confirmation without deleting anything.
	pub(in crate::ui) fn cancel_delete_session(&self) {
		self.session_delete.set(None);
	}

	/// Deletes the session awaiting confirmation. If it was the active
	/// session, switches to a remaining session (or clears the workspace when
	/// none are left).
	pub(in crate::ui) fn confirm_delete_session(&self) {
		let Some(meta) = self.session_delete.get_untracked() else {
			return;
		};
		let id = meta.id;
		let deleting_active = self.active_session.get_untracked().as_deref() == Some(id.as_str());
		if deleting_active {
			self.cancel_active();
		}
		let mut removed_index = None;
		{
			let mut store = self.store.borrow_mut();
			if let Some(index) = store.iter().position(|session| session.id == id) {
				store.remove(index);
				removed_index = Some(index);
			}
		}
		self.session_delete.set(None);
		let mut delete_error = None;
		if let Some(dir) = &self.data_dir {
			if let Err(error) = session::delete_one(dir, &id) {
				delete_error = Some(error);
			}
		}
		if !deleting_active {
			if let Some(error) = delete_error {
				self.error.set(Some(error));
			}
			self.save_session();
			return;
		}
		let next = {
			let store = self.store.borrow();
			if store.is_empty() {
				None
			} else {
				let start = removed_index.unwrap_or(0).min(store.len() - 1);
				let mut order: Vec<usize> = (0..store.len()).collect();
				order.sort_by_key(|&index| index.abs_diff(start));
				order
					.into_iter()
					.find(|&index| {
						store[index]
							.workspace
							.as_deref()
							.is_none_or(|path| std::path::Path::new(path).is_dir())
					})
					.map(|index| store[index].clone())
			}
		};
		if let Some(session) = next {
			self.show_session(&session);
		} else {
			batch(|| {
				self.active_session.set(None);
				self.workspace.set(None);
				self.workspace_input.set(String::new());
				self.conversation.set(Vec::new());
				self.expanded_tool_groups.set(BTreeSet::new());
				self.tool_group_pages.set(BTreeMap::new());
				self.pending_attachments.set(Vec::new());
				self.proposals.set(Vec::new());
				self.pending_question.set(None);
				self.goal.set(None);
				self.todos.set(Vec::new());
				self.question_answer.set(String::new());
				self.question_error.set(None);
				self.input_text.set(String::new());
				self.busy.set(false);
				self.tool_running.set(false);
				self.error.set(None);
			});
		}
		if let Some(error) = delete_error {
			self.error.set(Some(error));
		}
		self.save_session();
	}

	/// Applies a command's outcome to a session the user switched away from
	/// while the command was running: updates its stored state and files
	/// without touching the currently active signals.
	pub(super) fn apply_stored_command_result(
		&self,
		session_id: &str,
		id: u64,
		status: ProposalStatus,
		call_id: &str,
		content: &str,
	) {
		let mut store = self.store.borrow_mut();
		let Some(session) = store.iter_mut().find(|session| session.id == session_id) else {
			return;
		};
		if let Some(proposal) = session.proposals.iter_mut().find(|p| p.id == id) {
			proposal.status = status;
		}
		session.conversation.push(ProviderMessage::Tool {
			call_id: call_id.to_string(),
			content: content.to_string(),
		});
		session.updated_at = session::now_millis();
		let mut save_error = None;
		if let Some(dir) = &self.data_dir {
			if let Err(error) = session::save_one(dir, session) {
				save_error = Some(error);
			}
			if let Err(error) =
				session::save_index(dir, self.active_session.get_untracked().as_deref(), &store)
			{
				save_error.get_or_insert(error);
			}
		}
		drop(store);
		if let Some(error) = save_error {
			self.error.set(Some(error));
		}
	}

	/// Starts a new empty session for the open workspace (a no-op when the
	/// active session is still empty). With no workspace open, the default
	/// workspace is opened first so the new session has one.
	pub(in crate::ui) fn new_conversation(&self) {
		if self.workspace.get_untracked().is_none() {
			// No workspace open yet: open the default one (which creates a
			// session for it if there is none).
			self.open_default_workspace();
		}
		self.cancel_active();
		self.save_session();
		let workspace = self.workspace.get_untracked();
		let active_empty = self.active_session.get_untracked().is_some_and(|id| {
			self.store
				.borrow()
				.iter()
				.find(|session| session.id == id)
				.is_some_and(|session| {
					session.conversation.is_empty() && session.proposals.is_empty()
				})
		});
		if active_empty {
			batch(|| {
				self.busy.set(false);
				self.tool_running.set(false);
				self.error.set(None);
			});
			return;
		}
		let session = self.new_session_data(workspace);
		self.store.borrow_mut().insert(0, session.clone());
		self.show_session(&session);
		self.save_session();
	}
}
