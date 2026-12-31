//! Composer actions: input text, slash/mention candidates, attachments, export, tool groups and questions.

use super::*;

impl Controller {
	/// Updates the composer text and resets the slash command highlight to
	/// the first matching candidate.
	pub(in crate::ui) fn set_input_text(&self, value: &str) {
		self.input_text.set(value.to_string());
		self.slash_candidate_index.set(0);
		self.mention_candidate_index.set(0);
	}

	/// Fills the composer with a slash command chosen from the candidate list.
	pub(in crate::ui) fn select_slash_command(&self, command: &str) {
		self.input_text.set(command.to_string());
		self.slash_candidate_index.set(0);
		self.mention_candidate_index.set(0);
	}

	/// Moves the slash command candidate highlight by `delta`, wrapping
	/// around the matching candidates. Does nothing when none match.
	pub(in crate::ui) fn move_slash_candidate(&self, delta: isize) {
		let commands = matching_slash_commands(&self.input_text.get_untracked());
		if commands.is_empty() {
			return;
		}
		let current = self
			.slash_candidate_index
			.get_untracked()
			.min(commands.len() - 1) as isize;
		let next = (current + delta).rem_euclid(commands.len() as isize) as usize;
		self.slash_candidate_index.set(next);
	}

	/// Completes the composer with the highlighted slash command candidate.
	/// Returns false when no candidates match.
	pub(in crate::ui) fn accept_slash_candidate(&self) -> bool {
		let commands = matching_slash_commands(&self.input_text.get_untracked());
		let Some(index) = (!commands.is_empty()).then_some(
			self.slash_candidate_index
				.get_untracked()
				.min(commands.len() - 1),
		) else {
			return false;
		};
		self.select_slash_command(commands[index].name);
		true
	}

	/// The `@` mention candidates matching the mention being typed at the end
	/// of the composer (`@/...` workspace files, `@name` skills). Empty when
	/// the input does not end with an `@` mention.
	pub(in crate::ui) fn mention_candidates(&self) -> Vec<MentionCandidate> {
		let input = self.input_text.get();
		let Some(query) = mentions::trailing_mention(&input) else {
			return Vec::new();
		};
		let workspace = self.workspace.get();
		let skills = SkillCatalog::discover(
			storage::home_dir().as_deref(),
			workspace.as_deref().map(std::path::Path::new),
		)
		.without(&self.disabled_skills.get());
		mention_candidates_for(query, workspace.as_deref(), &skills)
	}

	/// Moves the `@` mention candidate highlight by `delta`, wrapping around
	/// the matching candidates. Does nothing when none match.
	pub(in crate::ui) fn move_mention_candidate(&self, delta: isize) {
		let candidates = self.mention_candidates();
		if candidates.is_empty() {
			return;
		}
		let current = self
			.mention_candidate_index
			.get_untracked()
			.min(candidates.len() - 1) as isize;
		let next = (current + delta).rem_euclid(candidates.len() as isize) as usize;
		self.mention_candidate_index.set(next);
	}

	/// Replaces the `@` mention being typed with `label` followed by a space
	/// and resets the candidate highlight. Returns false when no mention is
	/// being typed.
	pub(in crate::ui) fn accept_mention(&self, label: &str) -> bool {
		let input = self.input_text.get_untracked();
		let Some((start, _)) = mentions::trailing_token(&input) else {
			return false;
		};
		if mentions::trailing_mention(&input).is_none() {
			return false;
		}
		let mut next = String::with_capacity(input.len() + label.len() + 1);
		next.push_str(&input[..start]);
		next.push_str(label);
		next.push(' ');
		self.set_input_text(&next);
		true
	}

	/// Replaces the `@` mention being typed with the highlighted candidate.
	/// Returns false when no candidates match.
	pub(in crate::ui) fn accept_mention_candidate(&self) -> bool {
		let candidates = self.mention_candidates();
		if candidates.is_empty() {
			return false;
		}
		let index = self
			.mention_candidate_index
			.get_untracked()
			.min(candidates.len() - 1);
		self.accept_mention(&candidates[index].label())
	}

	/// Opens the system file picker and adds the chosen text files to the
	/// composer's pending attachments. Unreadable files are reported in the
	/// sidebar error while the valid ones are still attached.
	pub(in crate::ui) fn pick_attachments(&self) {
		let request = FilePickRequest::new(true, MAX_PICKED_ATTACHMENTS)
			.max_size(MAX_PICKED_ATTACHMENT_BYTES);
		let ctrl = self.clone();
		let owner = self.owner;
		owner.run(move || {
			spawn(async move {
				let files = pick_files(request).await;
				if files.is_empty() {
					return;
				}
				let (added, errors) = collect_picked_attachments(files);
				if !added.is_empty() {
					ctrl.pending_attachments.update(|pending| {
						for attachment in added {
							if !pending.contains(&attachment) {
								pending.push(attachment);
							}
						}
					});
				}
				if errors.is_empty() {
					ctrl.error.set(None);
				} else {
					ctrl.error.set(Some(errors.join(" / ")));
				}
			});
		});
	}

	/// Removes one pending attachment by its index in the composer list.
	pub(in crate::ui) fn remove_pending_attachment(&self, index: usize) {
		self.pending_attachments.update(|pending| {
			if index < pending.len() {
				pending.remove(index);
			}
		});
	}

	/// Resolves the `@` mentions in `input` into attachments: `@/path` reads a
	/// workspace file, `@skill-name` reads a skill's `SKILL.md` body (disabled
	/// skills are left out). Mentions that cannot be resolved are reported in
	/// the returned error list and skipped.
	pub(super) fn resolve_mentions(
		&self,
		input: &str,
	) -> (Vec<mentions::ContextAttachment>, Vec<String>) {
		let mut attachments = Vec::new();
		let mut errors = Vec::new();
		let workspace = self
			.workspace
			.get_untracked()
			.and_then(|root| Workspace::open(root).ok());
		for mention in mentions::parse_mentions(input) {
			let label = mention.label();
			match mention {
				mentions::Mention::File(path) => {
					let Some(workspace) = workspace.as_ref() else {
						errors.push(t!("controller.mention_no_workspace", label = label));
						continue;
					};
					match workspace.read(&path) {
						Ok(Some(content)) => {
							attachments.push(mentions::ContextAttachment::new(&label, &content))
						}
						Ok(None) => {
							errors.push(t!("controller.mention_file_not_found", label = label))
						}
						Err(error) => errors.push(format!("{label}: {error}")),
					}
				}
				mentions::Mention::Skill(name) => {
					let catalog = SkillCatalog::discover(
						storage::home_dir().as_deref(),
						workspace.as_ref().map(Workspace::root),
					)
					.without(&self.disabled_skills.get_untracked());
					match catalog.doc_body(&name) {
						Ok(content) => {
							attachments.push(mentions::ContextAttachment::new(&label, &content))
						}
						Err(_) => {
							errors.push(t!("controller.mention_skill_not_found", label = label))
						}
					}
				}
			}
		}
		(attachments, errors)
	}

	/// Copies one user or assistant message at `index` to the clipboard.
	pub(in crate::ui) fn copy_message(&self, index: usize) {
		let messages = self.conversation.get_untracked();
		let Some(text) = messages.get(index).and_then(message_copy_text) else {
			return;
		};
		let _ = set_clipboard_text(text.to_string());
		self.show_copy_notice(&t!("controller.copied"));
	}

	/// Shows a short-lived notice at the top of the screen that hides itself
	/// after a few seconds. A newer notice replaces an older one and its timer.
	pub(in crate::ui) fn show_copy_notice(&self, message: &str) {
		let generation = self.copy_notice_generation.get() + 1;
		self.copy_notice_generation.set(generation);
		self.copy_notice.set(Some(message.to_string()));
		let ctrl = self.clone();
		let owner = self.owner;
		owner.run(move || {
			set_timeout(Duration::from_secs(3), move || {
				if ctrl.copy_notice_generation.get() == generation {
					ctrl.copy_notice.set(None);
				}
			});
		});
	}

	/// The current session's display title: the sidebar title when known,
	/// otherwise derived from the first user message.
	pub(super) fn current_conversation_title(&self) -> String {
		if let Some(id) = self.active_session.get_untracked()
			&& let Some(title) = self
				.sessions
				.get_untracked()
				.into_iter()
				.find(|session| session.id == id)
				.map(|session| session.title)
			&& !title.trim().is_empty()
		{
			return title;
		}
		session::title_from_messages(&self.conversation.get_untracked())
	}

	/// Opens the conversation export modal prefilled with a suggested
	/// Markdown path (workspace folder or home, titled file name).
	pub(in crate::ui) fn open_export_dialog(&self) {
		if self.conversation.get_untracked().is_empty() {
			return;
		}
		let title = self.current_conversation_title();
		let workspace = self.workspace.get_untracked();
		let home = storage::home_dir();
		let path = export::default_path(workspace.as_deref(), home.as_deref(), &title);
		batch(|| {
			self.export_path.set(display_path(&path.to_string_lossy()));
			self.export_error.set(None);
			self.export_open.set(true);
		});
	}

	/// Updates the export path draft and clears a shown error.
	pub(in crate::ui) fn set_export_path(&self, value: &str) {
		batch(|| {
			self.export_path.set(value.to_string());
			self.export_error.set(None);
		});
	}

	/// Closes the export modal without writing anything.
	pub(in crate::ui) fn close_export_dialog(&self) {
		batch(|| {
			self.export_open.set(false);
			self.export_path.set(String::new());
			self.export_error.set(None);
		});
	}

	/// Opens the system save dialog and fills the export path when a file is
	/// chosen. Platforms without a save dialog report the error in the modal.
	pub(in crate::ui) fn pick_export_path(&self) {
		let title = self.current_conversation_title();
		let file_name = export::suggested_file_name(&title);
		let current = self.export_path.get_untracked();
		let directory = Path::new(&current)
			.parent()
			.filter(|parent| !parent.as_os_str().is_empty())
			.map(Path::to_path_buf);
		let mut dialog = SaveDialog::new()
			.title(t!("export.title"))
			.file_name(file_name)
			.filter(FileFilter::new("Markdown", [export::EXPORT_EXTENSION]))
			.button_label(t!("export.action"));
		if let Some(directory) = directory {
			dialog = dialog.directory(directory);
		}
		let ctrl = self.clone();
		let owner = self.owner;
		owner.run(move || {
			spawn(async move {
				match pick_save_path(dialog).await {
					Ok(Some(path)) => {
						batch(|| {
							ctrl.export_path.set(display_path(&path.to_string_lossy()));
							ctrl.export_error.set(None);
						});
					}
					Ok(None) => {}
					Err(error) => {
						ctrl.export_error
							.set(Some(t!("export.pick_failed", error = error)));
					}
				}
			});
		});
	}

	/// Writes the active conversation as Markdown to the chosen path, closes
	/// the export modal and shows a short success notice.
	pub(in crate::ui) fn confirm_export(&self) {
		let raw_path = self.export_path.get_untracked().trim().to_string();
		if raw_path.is_empty() {
			self.export_error.set(Some(t!("export.path_required")));
			return;
		}
		let messages = self.conversation.get_untracked();
		if messages.is_empty() {
			self.export_error.set(Some(t!("export.empty")));
			return;
		}
		let title = self.current_conversation_title();
		let workspace = self.workspace.get_untracked();
		let workspace_display = workspace.as_deref().map(display_path);
		let content = export::markdown(&title, workspace_display.as_deref(), &messages);
		match std::fs::write(&raw_path, content) {
			Ok(()) => {
				batch(|| {
					self.export_open.set(false);
					self.export_path.set(String::new());
					self.export_error.set(None);
				});
				self.show_copy_notice(&t!("export.done"));
			}
			Err(error) => {
				self.export_error
					.set(Some(t!("export.failed", error = error)));
			}
		}
	}

	/// Toggles the user's answer to the active `ask_user` question.
	pub(in crate::ui) fn set_question_answer(&self, value: &str) {
		batch(|| {
			self.question_answer.set(value.to_string());
			self.question_error.set(None);
		});
	}

	/// Sends the typed answer to the waiting `ask_user` tool call and
	/// continues the turn.
	pub(in crate::ui) fn answer_question(&self) {
		let Some(question) = self.pending_question.get_untracked() else {
			return;
		};
		let answer = self.question_answer.get_untracked().trim().to_string();
		if answer.is_empty() {
			self.question_error.set(Some(t!("review.answer_required")));
			return;
		}
		batch(|| {
			self.conversation.update(|messages| {
				messages.push(ProviderMessage::Tool {
					call_id: question.call_id.clone(),
					content: format!("User answered:\n{answer}"),
				});
			});
			self.pending_question.set(None);
			self.question_answer.set(String::new());
			self.question_error.set(None);
			self.busy.set(true);
			self.maybe_continue_turn();
		});
		self.save_session();
	}

	/// Whether the tool-group accordion item with `key` is expanded.
	pub(in crate::ui) fn tool_group_expanded(&self, key: &str) -> bool {
		self.expanded_tool_groups.get().contains(key)
	}

	/// How many extra "もっと表示" pages are revealed for the tool group `key`.
	pub(in crate::ui) fn tool_group_extra_pages(&self, key: &str) -> usize {
		self.tool_group_pages.get().get(key).copied().unwrap_or(0)
	}

	/// Reveals the next older page (up to 10 tool entries) in tool group `key`.
	pub(in crate::ui) fn show_more_tool_group(&self, key: &str) {
		self.tool_group_pages.update(|pages| {
			let entry = pages.entry(key.to_string()).or_insert(0);
			*entry += 1;
		});
	}
}
