//! The app's Rust UI: a coding-agent harness.
//!
//! Left: workspace and provider selection. Middle: the chat. Right: the
//! review pane where proposed file changes wait for approval.
//!
//! The agent layer (`agent`) and the workspace (`workspace`) do not depend on
//! NSH; this module is the controller that wires them to signals and views.

mod agent;
mod providers;
mod session;
mod workspace;

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use nsh_base::text_view::{MarkdownOptions, text_view};
use nsh_base::{DiffLayout, button, dialog, diff_view, input, theme};
use nsh_core::element::desktop::window as app_window;
use nsh_core::file_dialog::OpenDialog;
use nsh_core::prelude::*;
use nsh_icon_tabler::{Icon, Tabler, icon, labeled_icon};

use agent::{AgentProvider, ProviderConfig, ProviderEvent, ProviderMessage, ToolCall};
use providers::ProviderProfile;
use workspace::{ChangeProposal, CommandOutput, ProposalKind, ProposalStatus, Workspace};

/// The app's UI set (`nsh.json` `"rust"`): what a TSX entry may import from
/// `harness/native` (`README.md`, "Adding a TSX entry").
#[native_module("harness/native")]
fn native(registry: &mut Registry) {
	registry.register::<App>();
}

/// The controller: all state of one app instance and the actions that change it.
#[derive(Clone)]
struct Controller {
	workspace: Signal<Option<String>>,
	workspace_input: Signal<String>,
	/// Registered OpenAI-compatible providers.
	profiles: Signal<Vec<ProviderProfile>>,
	/// The selected profile's name (`None`: the built-in Mock provider).
	selected_provider: Signal<Option<String>>,
	/// The selected model of the selected profile.
	selected_model: Signal<String>,
	/// The registration form's fields and whether its dialog is open.
	show_register: Signal<bool>,
	new_name: Signal<String>,
	new_base_url: Signal<String>,
	new_token: Signal<String>,
	new_models: Signal<String>,
	input_text: Signal<String>,
	conversation: Signal<Vec<ProviderMessage>>,
	proposals: Signal<Vec<ChangeProposal>>,
	busy: Signal<bool>,
	error: Signal<Option<String>>,
	generation: Rc<Cell<u64>>,
	cancel: Rc<RefCell<Option<Arc<AtomicBool>>>>,
	/// The App component's owner: tasks spawned under it survive the
	/// re-rendering of dynamic regions (such as the review pane's buttons).
	owner: Owner,
	/// Where the session and providers are kept (`None` in headless tests).
	data_dir: Option<PathBuf>,
}

impl Controller {
	fn new() -> Self {
		let data_dir = data_dir();
		let saved_profiles = data_dir.as_deref().map(providers::load).unwrap_or_default();
		let profiles = if saved_profiles.is_empty() {
			providers::seed_from_env()
		} else {
			saved_profiles
		};
		let ctrl = Self {
			workspace: signal(None),
			workspace_input: signal(String::new()),
			profiles: signal(profiles),
			selected_provider: signal(None),
			selected_model: signal(String::new()),
			show_register: signal(false),
			new_name: signal(String::new()),
			new_base_url: signal(String::new()),
			new_token: signal(String::new()),
			new_models: signal(String::new()),
			input_text: signal(String::new()),
			conversation: signal(Vec::new()),
			proposals: signal(Vec::new()),
			busy: signal(false),
			error: signal(None),
			generation: Rc::new(Cell::new(0)),
			cancel: Rc::new(RefCell::new(None)),
			owner: Owner::current(),
			data_dir: data_dir.clone(),
		};
		// Restore the last session when its workspace still exists.
		if let Some(dir) = &data_dir {
			if let Some(saved) = session::load(dir) {
				let workspace_ok = saved
					.workspace
					.as_deref()
					.map(|path| std::path::Path::new(path).is_dir())
					.unwrap_or(false);
				if workspace_ok {
					let pending = saved
						.proposals
						.iter()
						.any(|p| p.status == ProposalStatus::Pending);
					ctrl.workspace_input.set(
						saved
							.workspace
							.as_deref()
							.map(display_path)
							.unwrap_or_default(),
					);
					ctrl.workspace.set(saved.workspace);
					ctrl.conversation.set(saved.conversation);
					ctrl.proposals.set(saved.proposals);
					ctrl.busy.set(pending);
					// Restore the selected provider and model if the profile
					// still exists; otherwise fall back to the Mock provider.
					if let Some(name) = saved.selected_provider {
						if let Some(profile) = ctrl
							.profiles
							.get_untracked()
							.iter()
							.find(|p| p.name == name)
						{
							let model = profile.resolve_model(&saved.selected_model);
							ctrl.selected_provider.set(Some(name));
							ctrl.selected_model.set(model);
						}
					} else {
						ctrl.selected_model.set(saved.selected_model);
					}
				}
			}
		}
		ctrl
	}

	/// Writes the current session to the app's data directory.
	fn save_session(&self) {
		let Some(dir) = &self.data_dir else {
			return;
		};
		let data = session::SessionData {
			workspace: self.workspace.get_untracked(),
			selected_provider: self.selected_provider.get_untracked(),
			selected_model: self.selected_model.get_untracked(),
			conversation: self.conversation.get_untracked(),
			proposals: self.proposals.get_untracked(),
		};
		let _ = session::save(dir, &data);
	}

	/// Saves the registered provider profiles into the app's data directory.
	fn save_profiles(&self) {
		let Some(dir) = &self.data_dir else {
			return;
		};
		if let Err(error) = providers::save(dir, &self.profiles.get_untracked()) {
			self.error.set(Some(error));
		}
	}

	/// Selects a provider profile (`None`: the built-in Mock), choosing a
	/// model the profile offers.
	fn select_provider(&self, name: Option<String>) {
		match &name {
			Some(name) => {
				let profiles = self.profiles.get_untracked();
				let Some(profile) = profiles.iter().find(|p| p.name == *name) else {
					return;
				};
				let model = profile.resolve_model(&self.selected_model.get_untracked());
				self.selected_provider.set(Some(name.clone()));
				self.selected_model.set(model);
			}
			None => self.selected_provider.set(None),
		}
		self.save_session();
	}

	/// Selects the model of the current profile.
	fn select_model(&self, model: String) {
		self.selected_model.set(model);
		self.save_session();
	}

	/// Opens the provider registration dialog with a clean error state.
	fn open_register(&self) {
		self.error.set(None);
		self.show_register.set(true);
	}

	/// Closes the provider registration dialog.
	fn close_register(&self) {
		self.show_register.set(false);
		self.error.set(None);
	}

	/// Registers (or updates) a provider profile from the form, selects it
	/// and saves the profiles. Closes the dialog on success.
	fn register_provider(&self) {
		let name = self.new_name.get_untracked();
		let base_url = self.new_base_url.get_untracked();
		let token = self.new_token.get_untracked();
		let models = self.new_models.get_untracked();
		match providers::profile_from_form(&name, &base_url, &token, &models) {
			Ok(profile) => {
				let mut list = self.profiles.get_untracked();
				providers::upsert(&mut list, profile.clone());
				let default_model = profile.models.first().cloned().unwrap_or_default();
				batch(|| {
					self.profiles.set(list);
					self.selected_provider.set(Some(profile.name.clone()));
					self.selected_model.set(default_model);
					self.show_register.set(false);
					self.new_name.set(String::new());
					self.new_base_url.set(String::new());
					self.new_token.set(String::new());
					self.new_models.set(String::new());
					self.error.set(None);
				});
				self.save_profiles();
				self.save_session();
			}
			Err(error) => self.error.set(Some(error)),
		}
	}

	/// Removes the profile named `name`; if it was selected, falls back to
	/// the built-in Mock provider.
	fn remove_provider(&self, name: &str) {
		let mut list = self.profiles.get_untracked();
		if !providers::remove(&mut list, name) {
			return;
		}
		let was_selected = self.selected_provider.get_untracked().as_deref() == Some(name);
		batch(|| {
			self.profiles.set(list);
			if was_selected {
				self.selected_provider.set(None);
				self.selected_model.set(String::new());
			}
		});
		self.save_profiles();
		self.save_session();
	}

	/// Builds the provider of the current selection.
	fn active_provider(&self) -> Result<Box<dyn AgentProvider>, String> {
		match self.selected_provider.get_untracked() {
			None => Ok(Box::new(agent::mock::MockProvider)),
			Some(name) => {
				let profiles = self.profiles.get_untracked();
				let profile = profiles
					.iter()
					.find(|p| p.name == name)
					.ok_or_else(|| format!("プロバイダが見つかりません: {name}"))?;
				let model = profile.resolve_model(&self.selected_model.get_untracked());
				Ok(Box::new(agent::openai::OpenAiProvider::new(
					ProviderConfig {
						base_url: profile.base_url.clone(),
						api_key: profile.token.clone(),
						model,
					},
				)))
			}
		}
	}

	/// Cancels the in-flight worker (if any) and ignores its late events.
	fn cancel_active(&self) {
		if let Some(flag) = self.cancel.borrow_mut().take() {
			flag.store(true, Ordering::SeqCst);
		}
		self.generation.set(self.generation.get() + 1);
	}

	/// Opens the folder typed in the workspace input.
	fn open_workspace(&self) {
		let raw = self.workspace_input.get_untracked();
		match Workspace::open(raw.trim()) {
			Ok(workspace) => {
				self.cancel_active();
				let root = workspace.root().to_string_lossy().into_owned();
				self.workspace_input.set(display_path(&root));
				self.workspace.set(Some(root));
				batch(|| {
					self.conversation.set(Vec::new());
					self.proposals.set(Vec::new());
					self.busy.set(false);
					self.error.set(None);
				});
				self.save_session();
			}
			Err(error) => self.error.set(Some(error)),
		}
	}

	/// Clears the conversation and proposals, keeping the open workspace.
	fn new_conversation(&self) {
		self.cancel_active();
		batch(|| {
			self.conversation.set(Vec::new());
			self.proposals.set(Vec::new());
			self.busy.set(false);
			self.error.set(None);
		});
		self.save_session();
	}

	/// Sends the composer's text as a user message.
	fn send(&self) {
		if self.busy.get_untracked() {
			return;
		}
		let text = self.input_text.get_untracked().trim().to_string();
		if text.is_empty() {
			return;
		}
		if self.workspace.get_untracked().is_none() {
			self.error
				.set(Some("先にワークスペースを開いてください。".into()));
			return;
		}
		self.input_text.set(String::new());
		self.error.set(None);
		self.conversation
			.update(|messages| messages.push(ProviderMessage::User { content: text }));
		let messages = self.conversation.get_untracked();
		self.start_turn(messages);
		self.save_session();
	}

	/// Stops the current turn. Pending proposals are rejected without being
	/// applied, and their tool calls are answered so the conversation stays
	/// valid for the next message.
	fn stop(&self) {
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
						};
						messages.push(ProviderMessage::Tool {
							call_id: proposal.call_id.clone(),
							content: cancelled.into(),
						});
					}
				});
			}
			self.busy.set(running);
		});
		self.save_session();
	}

	/// Streams one provider turn and applies its events to the signals.
	fn start_turn(&self, messages: Vec<ProviderMessage>) {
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
		let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
		std::thread::spawn(move || provider.stream_turn(&messages, cancel, tx));
		self.busy.set(true);
		self.error.set(None);

		let ctrl = self.clone();
		let owner = self.owner;
		owner.run(move || {
			spawn(async move {
				let mut assistant_open = false;
				while let Some(event) = rx.recv().await {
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
							ctrl.handle_tool_calls(calls);
							ctrl.save_session();
							return;
						}
						ProviderEvent::Done => {
							ctrl.busy.set(false);
							ctrl.cancel.borrow_mut().take();
							ctrl.save_session();
							return;
						}
						ProviderEvent::Error(message) => {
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
					&& !ctrl
						.proposals
						.get_untracked()
						.iter()
						.any(|p| p.status == ProposalStatus::Pending)
				{
					ctrl.busy.set(false);
					ctrl.save_session();
				}
			});
		});
	}

	/// Runs the tools a model turn asked for: read-only ones immediately,
	/// mutating ones as proposals awaiting approval.
	fn handle_tool_calls(&self, calls: Vec<ToolCall>) {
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
		let mut results: Vec<(String, String)> = Vec::new();
		let mut added: Vec<ChangeProposal> = Vec::new();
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
				"list_files" => {
					let path = arg("path");
					let output = match workspace.list(path.as_deref()) {
						Ok(files) if files.is_empty() => "(ファイルはありません)".to_string(),
						Ok(files) => files.join("\n"),
						Err(error) => format!("Error: {error}"),
					};
					results.push((call.id, output));
				}
				"read_file" => {
					let path = match arg("path") {
						Some(path) => path,
						None => {
							results.push((call.id, "Error: path が必要です".into()));
							continue;
						}
					};
					let output = match workspace.read(&path) {
						Ok(Some(content)) => truncate(&content, 20_000),
						Ok(None) => format!("Error: ファイルが見つかりません: {path}"),
						Err(error) => format!("Error: {error}"),
					};
					results.push((call.id, output));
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
		if added.is_empty() {
			let messages = self.conversation.get_untracked();
			self.start_turn(messages);
		} else {
			self.proposals.update(|proposals| proposals.extend(added));
		}
	}

	/// Changes the status of proposal `id`.
	fn set_proposal_status(&self, id: u64, status: ProposalStatus) {
		self.proposals.update(|proposals| {
			if let Some(item) = proposals.iter_mut().find(|p| p.id == id) {
				item.status = status;
			}
		});
	}

	/// Continues the turn once every proposal has been decided and no command
	/// is still running.
	fn maybe_continue_turn(&self) {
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
		let messages = self.conversation.get_untracked();
		self.start_turn(messages);
	}

	/// Records a decision on proposal `id`, answers the model's tool call and
	/// continues the turn if nothing else is open.
	fn finish_decision(&self, id: u64, call_id: String, status: ProposalStatus, content: String) {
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
	fn resolve_proposal(&self, id: u64, approve: bool) {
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
				let call_id = proposal.call_id;
				let (tx, rx) = tokio::sync::oneshot::channel();
				std::thread::spawn(move || {
					let result = workspace.run_command(&command, Duration::from_secs(120));
					let _ = tx.send(result);
				});
				let ctrl = self.clone();
				let owner = self.owner;
				owner.run(move || {
					spawn(async move {
						let result = rx
							.await
							.unwrap_or_else(|_| Err("コマンドの結果を受け取れませんでした".into()));
						let (status, content) = match result {
							Ok(output) => command_result(&output),
							Err(error) => (
								ProposalStatus::Failed(error.clone()),
								format!("Command failed: {error}"),
							),
						};
						batch(|| {
							ctrl.set_proposal_status(id, status);
							ctrl.conversation.update(|messages| {
								messages.push(ProviderMessage::Tool { call_id, content });
							});
							ctrl.maybe_continue_turn();
						});
						ctrl.save_session();
					});
				});
			}
		}
	}
}

/// Turns a finished command into its proposal status and tool result text.
fn command_result(output: &CommandOutput) -> (ProposalStatus, String) {
	let mut detail = String::new();
	if !output.stdout.trim().is_empty() {
		detail.push_str("stdout:\n");
		detail.push_str(&truncate(&output.stdout, 8_000));
		detail.push('\n');
	}
	if !output.stderr.trim().is_empty() {
		detail.push_str("stderr:\n");
		detail.push_str(&truncate(&output.stderr, 8_000));
		detail.push('\n');
	}
	if output.timed_out {
		let reason = "タイムアウト (120秒)".to_string();
		return (
			ProposalStatus::Failed(reason.clone()),
			format!("Command failed ({reason}):\n{}", detail.trim()),
		);
	}
	let code = output
		.exit_code
		.map(|code| code.to_string())
		.unwrap_or_else(|| "none".into());
	if output.success {
		(
			ProposalStatus::Applied,
			format!("Command finished (exit code {code}):\n{}", detail.trim()),
		)
	} else {
		let reason = format!("終了コード {code}");
		(
			ProposalStatus::Failed(reason.clone()),
			format!("Command failed ({reason}):\n{}", detail.trim()),
		)
	}
}

fn truncate(text: &str, max_chars: usize) -> String {
	if text.chars().count() <= max_chars {
		text.to_string()
	} else {
		let mut out: String = text.chars().take(max_chars).collect();
		out.push_str("\n…(省略)");
		out
	}
}

fn display_path(path: &str) -> String {
	path.strip_prefix(r"\\?\").unwrap_or(path).to_string()
}

/// An icon beside its label, both in `color`. Icons come from
/// `nsh-icon-tabler` and are drawn in the current text color.
fn icon_label<T: IntoReactive<AdaptiveColor> + 'static>(
	glyph: Icon,
	label: &str,
	color: T,
) -> impl IntoElement + use<T> {
	view()
		.flex_row()
		.items_center()
		.gap_2()
		.text_color(color)
		.child(icon(glyph).size(px(16.0)))
		.child(text(label.to_string()))
}

/// A tool call's icon, by its name.
fn tool_icon(name: &str) -> Icon {
	match name {
		"write_file" | "replace_in_file" => Tabler::FilePlus,
		"run_command" => Tabler::Terminal,
		"read_file" => Tabler::FileText,
		"list_files" => Tabler::Folder,
		_ => Tabler::Code,
	}
}

fn status_text(ctrl: &Controller) -> String {
	if ctrl.busy.get() {
		let proposals = ctrl.proposals.get();
		if proposals
			.iter()
			.any(|p| p.status == ProposalStatus::Pending)
		{
			"承認待ち".into()
		} else if proposals
			.iter()
			.any(|p| p.status == ProposalStatus::Running)
		{
			"コマンド実行中…".into()
		} else {
			"応答を待っています…".into()
		}
	} else {
		"待機中".into()
	}
}

fn proposal_title(kind: &ProposalKind) -> String {
	match kind {
		ProposalKind::File { path, .. } => path.clone(),
		ProposalKind::Command { command } => format!("$ {command}"),
	}
}

fn decided_status_text(kind: &ProposalKind, status: &ProposalStatus) -> String {
	match (kind, status) {
		(ProposalKind::Command { .. }, ProposalStatus::Applied) => "実行済み".into(),
		(ProposalKind::File { .. }, ProposalStatus::Applied) => "適用済み".into(),
		(_, ProposalStatus::Rejected) => "拒否".into(),
		(_, ProposalStatus::Failed(error)) => format!("失敗: {error}"),
		(_, ProposalStatus::Running) => "実行中".into(),
		(_, ProposalStatus::Pending) => "承認待ち".into(),
	}
}

/// The application's root component: the first window's content on the
/// desktops, the app's screen off them.
#[component]
pub fn App() -> impl IntoElement {
	let ctrl = Controller::new();
	let content = move || {
		view()
			.relative()
			.flex_1()
			.flex_row()
			.bg(move || theme().background)
			.text_color(move || theme().foreground)
			.p_safe_area()
			.child(sidebar(&ctrl))
			.child(main_pane(&ctrl))
			.child(register_dialog(&ctrl))
	};
	app_window().id("main").content(content)
}

/// The left sidebar: workspace picker, provider profiles and models, status.
fn sidebar(ctrl: &Controller) -> impl IntoElement {
	let ctrl = ctrl.clone();
	let pick_folder = {
		let ctrl = ctrl.clone();
		move || {
			let ctrl = ctrl.clone();
			spawn(async move {
				match pick_paths(OpenDialog::folders()).await {
					Ok(Some(paths)) => {
						if let Some(path) = paths.first() {
							ctrl.workspace_input
								.set(path.to_string_lossy().into_owned());
							ctrl.open_workspace();
						}
					}
					Ok(None) => {}
					Err(error) => ctrl.error.set(Some(error)),
				}
			});
		}
	};

	scroll()
		.w(px(280.0))
		.h_full()
		.flex_shrink_0()
		.bg(move || theme().sidebar)
		.border_r_1()
		.border_color(move || theme().sidebar_border)
		.child(
			view()
				.w_full()
				.flex_col()
				.gap_3()
				.p_3()
				.text_color(move || theme().sidebar_foreground)
				// Header
				.child(
					view()
						.flex_col()
						.gap_1()
						.child(
							view()
								.flex_row()
								.items_center()
								.gap_2()
								.child(
									icon(Tabler::Robot)
										.size(px(22.0))
										.text_color(move || theme().primary),
								)
								.child(
									text("harness")
										.text_size(px(20.0))
										.font_weight(FontWeight::SEMIBOLD),
								),
						)
						.child(
							text("AI コーディングハーネス")
								.text_size(px(12.0))
								.text_color(move || theme().muted_foreground),
						),
				)
				// Workspace
				.child(
					view()
						.flex_col()
						.gap_2()
						.child(label(Tabler::FolderOpen, "ワークスペース"))
						.child(
							view()
								.flex_row()
								.items_center()
								.gap_2()
								.child(
									input()
										.test_id("workspace-input")
										.flex_1()
										.min_w_0()
										.value(move || ctrl.workspace_input.get())
										.placeholder("フォルダのパス (Enter で適用)")
										.on_change({
											let ctrl = ctrl.clone();
											move |value: &str| {
												ctrl.workspace_input.set(value.to_string())
											}
										})
										.on_submit({
											let ctrl = ctrl.clone();
											move |_: &str| ctrl.open_workspace()
										}),
								)
								.child(
									button()
										.test_id("pick-folder")
										.px_3()
										.py_2()
										.rounded_md()
										.border_1()
										.border_color(move || theme().border)
										.bg(move || theme().card)
										.on_press(pick_folder)
										.child(
											labeled_icon(Tabler::FolderSearch, "フォルダを選択")
												.size(px(16.0))
												.text_color(move || theme().foreground),
										),
								),
						)
						.child(dynamic({
							let ctrl = ctrl.clone();
							move || match ctrl.workspace.get() {
								Some(path) => {
									text(format!("開いているフォルダ: {}", display_path(&path)))
										.text_size(px(12.0))
										.text_color(move || theme().muted_foreground)
								}
								None => text("フォルダが選択されていません")
									.text_size(px(12.0))
									.text_color(move || theme().muted_foreground),
							}
						})),
				)
				// Provider profiles
				.child(
					view()
						.flex_col()
						.gap_2()
						.child(label(Tabler::Plug, "プロバイダ"))
						.child(dynamic({
							let ctrl = ctrl.clone();
							move || {
								let profiles = ctrl.profiles.get();
								let mut column = view().flex_col().gap_2();
								column = column.child(provider_button(
									&ctrl,
									None,
									providers::MOCK_NAME,
									"provider-mock",
								));
								for (index, profile) in profiles.iter().enumerate() {
									let delete_ctrl = ctrl.clone();
									let delete_name = profile.name.clone();
									column = column.child(
										view()
											.flex_row()
											.items_center()
											.gap_2()
											.child(view().flex_1().child(provider_button(
												&ctrl,
												Some(profile.name.clone()),
												&profile.name,
												&format!("provider-profile-{index}"),
											)))
											.child(
												button()
													.test_id(&format!("delete-provider-{index}"))
													.px_2()
													.py_2()
													.rounded_md()
													.border_1()
													.border_color(move || theme().border)
													.bg(move || theme().card)
													.on_press(move || {
														delete_ctrl.remove_provider(&delete_name)
													})
													.child(
														labeled_icon(Tabler::Trash, "削除")
															.size(px(14.0))
															.text_color(move || {
																theme().muted_foreground
															}),
													),
											),
									);
								}
								column
							}
						}))
						.child(dynamic({
							let ctrl = ctrl.clone();
							move || {
								let profile = ctrl.selected_provider.get().and_then(|name| {
									ctrl.profiles.get().into_iter().find(|p| p.name == name)
								});
								let summary = match profile {
									Some(profile) => format!(
										"{} / {}\n{}",
										profile.name,
										ctrl.selected_model.get(),
										profile.base_url
									),
									None => "テスト・デモ用の応答を返します".to_string(),
								};
								text(summary)
									.text_size(px(12.0))
									.text_color(move || theme().muted_foreground)
							}
						}))
						.child(dynamic({
							let ctrl = ctrl.clone();
							move || {
								let models = ctrl
									.selected_provider
									.get()
									.and_then(|name| {
										ctrl.profiles.get().into_iter().find(|p| p.name == name)
									})
									.map(|p| p.models)
									.unwrap_or_default();
								let mut column = view().flex_col().gap_2();
								if models.is_empty() {
									return column;
								}
								let selected_model = ctrl.selected_model.get();
								column = column.child(label(Tabler::Cpu, "モデル"));
								for (index, model) in models.into_iter().enumerate() {
									let active = model == selected_model;
									let model_ctrl = ctrl.clone();
									let pressed_model = model.clone();
									column = column.child(
										button()
											.test_id(&format!("model-{index}"))
											.w_full()
											.flex_row()
											.items_center()
											.gap_2()
											.px_3()
											.py_2()
											.rounded_md()
											.border_1()
											.border_color(move || theme().border)
											.bg(move || {
												if active {
													theme().primary
												} else {
													theme().card
												}
											})
											.on_press(move || {
												model_ctrl.select_model(pressed_model.clone())
											})
											.child(text(model).text_size(px(12.0)).text_color(
												move || {
													if active {
														theme().primary_foreground
													} else {
														theme().foreground
													}
												},
											)),
									);
								}
								column
							}
						})),
				)
				// Register a provider (dialog)
				.child(
					button()
						.test_id("open-register-dialog")
						.w_full()
						.px_3()
						.py_2()
						.rounded_md()
						.border_1()
						.border_color(move || theme().border)
						.bg(move || theme().card)
						.on_press({
							let ctrl = ctrl.clone();
							move || ctrl.open_register()
						})
						.child(icon_label(
							Tabler::Plus,
							"プロバイダを登録",
							move || theme().foreground,
						)),
				)
				// Status
				.child(
					view()
						.flex_col()
						.gap_1()
						.child(label(Tabler::Activity, "状態"))
						.child(dynamic({
							let ctrl = ctrl.clone();
							move || {
								text(status_text(&ctrl))
									.text_size(px(12.0))
									.text_color(move || theme().foreground)
							}
						}))
						.child(when(
							{
								let ctrl = ctrl.clone();
								move || ctrl.error.get().is_some()
							},
							{
								let ctrl = ctrl.clone();
								move || {
									text(move || {
										format!("エラー: {}", ctrl.error.get().unwrap_or_default())
									})
									.text_size(px(12.0))
									.text_color(move || theme().destructive)
								}
							},
						)),
				),
		)
}

fn label(glyph: Icon, text_value: &str) -> impl IntoElement {
	view()
		.flex_row()
		.items_center()
		.gap_2()
		.text_color(move || theme().muted_foreground)
		.child(icon(glyph).size(px(14.0)))
		.child(
			text(text_value.to_string())
				.text_size(px(12.0))
				.font_weight(FontWeight::SEMIBOLD),
		)
}

fn provider_button(
	ctrl: &Controller,
	name: Option<String>,
	label: &str,
	test_id: &str,
) -> impl IntoElement {
	let ctrl = ctrl.clone();
	let selection_for_bg = name.clone();
	let selection_for_color = name.clone();
	let glyph = if name.is_some() {
		Tabler::Api
	} else {
		Tabler::Flask
	};
	button()
		.test_id(test_id)
		.w_full()
		.px_3()
		.py_2()
		.rounded_md()
		.border_1()
		.border_color(move || theme().border)
		.bg(move || {
			if ctrl.selected_provider.get() == selection_for_bg {
				theme().primary
			} else {
				theme().card
			}
		})
		.on_press({
			let ctrl = ctrl.clone();
			move || ctrl.select_provider(name.clone())
		})
		.child(icon_label(glyph, label, move || {
			if ctrl.selected_provider.get() == selection_for_color {
				theme().primary_foreground
			} else {
				theme().foreground
			}
		}))
}

/// The middle column and the review pane.
fn main_pane(ctrl: &Controller) -> impl IntoElement {
	let ctrl = ctrl.clone();
	view()
		.flex_1()
		.h_full()
		.flex_row()
		.min_w_0()
		.child(chat_pane(&ctrl))
		.child(review_pane(&ctrl))
}

/// The chat column: thread, composer and controls.
fn chat_pane(ctrl: &Controller) -> impl IntoElement {
	let ctrl = ctrl.clone();
	let thread_ref = element_ref();
	{
		let ctrl = ctrl.clone();
		effect(move || {
			ctrl.conversation.get();
			thread_ref.scroll_to_end(false);
		});
	}
	view()
		.flex_1()
		.h_full()
		.flex_col()
		.min_w_0()
		.child(
			view()
				.flex_row()
				.items_center()
				.justify_between()
				.px_4()
				.py_3()
				.border_b_1()
				.border_color(move || theme().border)
				.child(icon_label(Tabler::MessageDots, "チャット", move || {
					theme().foreground
				}))
				.child(
					view()
						.flex_row()
						.items_center()
						.gap_3()
						.child(dynamic({
							let ctrl = ctrl.clone();
							move || {
								let count = ctrl
									.proposals
									.get()
									.iter()
									.filter(|p| p.status == ProposalStatus::Pending)
									.count();
								icon_label(
									Tabler::FileDiff,
									&format!("承認待ち: {count} 件"),
									move || theme().muted_foreground,
								)
							}
						}))
						.child(
							button()
								.test_id("new-conversation")
								.px_3()
								.py_2()
								.rounded_md()
								.border_1()
								.border_color(move || theme().border)
								.bg(move || theme().card)
								.on_press({
									let ctrl = ctrl.clone();
									move || ctrl.new_conversation()
								})
								.child(
									view()
										.flex_row()
										.items_center()
										.gap_2()
										.text_color(move || theme().foreground)
										.child(icon(Tabler::MessagePlus).size(px(14.0)))
										.child(text("新しい会話").text_size(px(12.0))),
								),
						),
				),
		)
		.child(
			scroll()
				.element_ref(&thread_ref)
				.flex_1()
				.w_full()
				.min_h_0()
				.child(dynamic({
					let ctrl = ctrl.clone();
					move || {
						let messages = ctrl.conversation.get();
						let mut column = view().flex_col().gap_3().p_4().w_full();
						if messages.is_empty() {
							column = column.child(
								text("メッセージを入力して、エージェントに依頼してください。")
									.text_color(move || theme().muted_foreground),
							);
						}
						for message in messages {
							column = column.child(render_message(message));
						}
						column
					}
				})),
		)
		.child(
			view()
				.flex_row()
				.items_center()
				.gap_2()
				.p_3()
				.border_t_1()
				.border_color(move || theme().border)
				.child(
					input()
						.test_id("message-input")
						.flex_1()
						.value(move || ctrl.input_text.get())
						.placeholder("エージェントに依頼する…")
						.on_change({
							let ctrl = ctrl.clone();
							move |value: &str| ctrl.input_text.set(value.to_string())
						})
						.on_submit({
							let ctrl = ctrl.clone();
							move |_: &str| ctrl.send()
						}),
				)
				.child(dynamic({
					let ctrl = ctrl.clone();
					move || {
						if ctrl.busy.get() {
							button()
								.test_id("stop")
								.px_4()
								.py_2()
								.rounded_md()
								.border_1()
								.border_color(move || theme().border)
								.bg(move || theme().card)
								.on_press({
									let ctrl = ctrl.clone();
									move || ctrl.stop()
								})
								.child(icon_label(Tabler::PlayerStop, "停止", move || {
									theme().foreground
								}))
						} else {
							button()
								.test_id("send")
								.px_4()
								.py_2()
								.rounded_md()
								.bg(move || theme().primary)
								.on_press({
									let ctrl = ctrl.clone();
									move || ctrl.send()
								})
								.child(icon_label(Tabler::Send, "送信", move || {
									theme().primary_foreground
								}))
						}
					}
				})),
		)
}

/// One message of the conversation thread.
fn render_message(message: ProviderMessage) -> AnyElement {
	match message {
		ProviderMessage::User { content } => view()
			.w_full()
			.flex_col()
			.items_end()
			.child(
				view()
					.max_w(px(560.0))
					.rounded_lg()
					.px_4()
					.py_3()
					.bg(move || theme().secondary)
					.child(
						text(content)
							.text_size(px(14.0))
							.text_color(move || theme().secondary_foreground),
					),
			)
			.into_element(),
		ProviderMessage::Assistant {
			content,
			tool_calls,
		} => {
			let empty = content.is_empty() && tool_calls.is_empty();
			let mut column = view().w_full().flex_col().gap_2();
			if !content.is_empty() {
				column = column.child(
					text_view()
						.markdown(content)
						.options(MarkdownOptions {
							streaming: true,
							..Default::default()
						})
						.w_full(),
				);
			}
			for call in &tool_calls {
				let summary = format!("ツール: {} {}", call.name, truncate(&call.arguments, 300));
				let glyph = tool_icon(&call.name);
				column = column.child(
					view()
						.w_full()
						.flex_row()
						.items_center()
						.gap_2()
						.rounded_md()
						.p_3()
						.bg(move || theme().muted)
						.text_color(move || theme().muted_foreground)
						.child(icon(glyph).size(px(14.0)))
						.child(text(summary).text_size(px(12.0))),
				);
			}
			if empty {
				column = column.child(icon_label(
					Tabler::Loader2,
					"応答を待っています…",
					move || theme().muted_foreground,
				));
			}
			column.into_element()
		}
		ProviderMessage::Tool { content, .. } => {
			let ok = content.starts_with("Applied") || content.starts_with("Command finished");
			let glyph = if ok {
				Tabler::CircleCheck
			} else {
				Tabler::CircleX
			};
			view()
				.w_full()
				.flex_row()
				.items_center()
				.gap_2()
				.rounded_md()
				.p_3()
				.bg(move || theme().muted)
				.text_color(move || theme().muted_foreground)
				.child(icon(glyph).size(px(14.0)))
				.child(text(format!("ツール結果: {}", truncate(&content, 400))).text_size(px(12.0)))
				.into_element()
		}
	}
}

/// The right review pane: the first pending proposal's diff with approve and
/// reject buttons, and the history of decided proposals.
fn review_pane(ctrl: &Controller) -> impl IntoElement {
	let ctrl = ctrl.clone();
	view()
		.w(px(420.0))
		.h_full()
		.flex_col()
		.flex_shrink_0()
		.bg(move || theme().card)
		.border_l_1()
		.border_color(move || theme().border)
		.child(
			view()
				.px_4()
				.py_3()
				.border_b_1()
				.border_color(move || theme().border)
				.child(icon_label(
					Tabler::FileDiff,
					"変更のレビュー",
					move || theme().card_foreground,
				)),
		)
		.child(dynamic({
			let ctrl = ctrl.clone();
			move || {
				let proposals = ctrl.proposals.get();
				let Some(proposal) = proposals
					.iter()
					.find(|p| p.status == ProposalStatus::Pending)
					.cloned()
				else {
					if let Some(running) = proposals
						.iter()
						.find(|p| p.status == ProposalStatus::Running)
					{
						return view().p_4().child(icon_label(
							Tabler::Loader2,
							&format!("実行中: {}", proposal_title(&running.kind)),
							move || theme().muted_foreground,
						));
					}
					return view().p_4().child(icon_label(
						Tabler::CircleCheck,
						"承認待ちの変更はありません。",
						move || theme().muted_foreground,
					));
				};
				let id = proposal.id;
				let (title, note, approve_label) = match &proposal.kind {
					ProposalKind::File { path, before, .. } => (
						path.clone(),
						if before.is_none() {
							"新規ファイル"
						} else {
							"更新"
						},
						"承認して適用",
					),
					ProposalKind::Command { .. } => {
						("コマンド".to_string(), "実行の承認", "承認して実行")
					}
				};
				let body: AnyElement = match &proposal.kind {
					ProposalKind::File { before, after, .. } => {
						let old_for_diff = before.clone().unwrap_or_default();
						let new_for_diff = after.clone();
						view()
							.flex_1()
							.min_h_0()
							.rounded_md()
							.border_1()
							.border_color(move || theme().border)
							.overflow_hidden()
							.child(
								diff_view()
									.old_value(move || SharedString::from(old_for_diff.clone()))
									.new_value(move || SharedString::from(new_for_diff.clone()))
									.layout(DiffLayout::Unified)
									.flex_1(),
							)
							.into_element()
					}
					ProposalKind::Command { command } => view()
						.flex_1()
						.min_h_0()
						.flex_row()
						.items_center()
						.gap_2()
						.rounded_md()
						.border_1()
						.border_color(move || theme().border)
						.p_3()
						.text_color(move || theme().card_foreground)
						.child(icon(Tabler::Terminal).size(px(16.0)))
						.child(text(format!("$ {command}")).font_weight(FontWeight::SEMIBOLD))
						.into_element(),
				};
				let proposal_icon = match &proposal.kind {
					ProposalKind::File { .. } => Tabler::FileDiff,
					ProposalKind::Command { .. } => Tabler::Terminal,
				};
				let approve_ctrl = ctrl.clone();
				let reject_ctrl = ctrl.clone();
				view()
					.flex_1()
					.flex_col()
					.gap_2()
					.p_3()
					.min_h_0()
					.child(
						view()
							.flex_row()
							.gap_2()
							.items_center()
							.text_color(move || theme().card_foreground)
							.child(icon(proposal_icon).size(px(16.0)))
							.child(text(title).font_weight(FontWeight::SEMIBOLD))
							.child(
								text(note)
									.text_size(px(12.0))
									.text_color(move || theme().muted_foreground),
							),
					)
					.child(body)
					.child(
						view()
							.flex_row()
							.gap_2()
							.child(
								button()
									.test_id("approve")
									.px_4()
									.py_2()
									.rounded_md()
									.bg(move || theme().primary)
									.on_press(move || approve_ctrl.resolve_proposal(id, true))
									.child(icon_label(Tabler::Check, approve_label, move || {
										theme().primary_foreground
									})),
							)
							.child(
								button()
									.test_id("reject")
									.px_4()
									.py_2()
									.rounded_md()
									.border_1()
									.border_color(move || theme().border)
									.bg(move || theme().secondary)
									.on_press(move || reject_ctrl.resolve_proposal(id, false))
									.child(icon_label(Tabler::X, "拒否", move || {
										theme().secondary_foreground
									})),
							),
					)
			}
		}))
		.child(
			view()
				.flex_col()
				.gap_1()
				.p_3()
				.border_t_1()
				.border_color(move || theme().border)
				.child(label(Tabler::History, "履歴"))
				.child(dynamic({
					let ctrl = ctrl.clone();
					move || {
						let decided: Vec<ChangeProposal> = ctrl
							.proposals
							.get()
							.into_iter()
							.filter(|p| {
								!matches!(
									p.status,
									ProposalStatus::Pending | ProposalStatus::Running
								)
							})
							.collect();
						let mut column = view().flex_col().gap_1();
						if decided.is_empty() {
							column = column.child(
								text("まだありません")
									.text_size(px(12.0))
									.text_color(move || theme().muted_foreground),
							);
						}
						for proposal in decided {
							let line = format!(
								"{} — {}",
								proposal_title(&proposal.kind),
								decided_status_text(&proposal.kind, &proposal.status)
							);
							column = column.child(
								text(line)
									.text_size(px(12.0))
									.text_color(move || theme().muted_foreground),
							);
						}
						column
					}
				})),
		)
}

/// A small caption above a dialog field.
fn field_caption(caption: &str) -> impl IntoElement {
	text(caption.to_string())
		.text_size(px(12.0))
		.text_color(move || theme().muted_foreground)
}

/// The provider registration dialog, shown over the app while its signal is
/// open. It dims the app and centers a panel holding the four fields, the
/// error message and the cancel/register buttons.
fn register_dialog(ctrl: &Controller) -> impl IntoElement {
	let ctrl = ctrl.clone();
	when(
		move || ctrl.show_register.get(),
		move || {
			let close_ctrl = ctrl.clone();
			let cancel_ctrl = ctrl.clone();
			let submit_ctrl = ctrl.clone();
			dialog().label("プロバイダを登録").child(
				view()
					.w(move || Length::from(window().width))
					.h(move || Length::from(window().height))
					.flex_col()
					.items_center()
					.justify_center()
					.bg(rgba(0x00000073))
					.on_press(|| {})
					.child(
						view()
							.test_id("register-dialog")
							.w(px(460.0))
							.flex_col()
							.gap_3()
							.rounded_lg()
							.border_1()
							.border_color(move || theme().border)
							.bg(move || theme().background)
							.text_color(move || theme().foreground)
							.p_4()
							.child(
								view()
									.flex_row()
									.items_center()
									.justify_between()
									.child(icon_label(
										Tabler::Plus,
										"プロバイダを登録",
										move || theme().foreground,
									))
									.child(
										button()
											.test_id("close-register-dialog")
											.px_2()
											.py_2()
											.rounded_md()
											.on_press(move || close_ctrl.close_register())
											.child(
												labeled_icon(Tabler::X, "閉じる")
													.size(px(16.0))
													.text_color(move || theme().muted_foreground),
											),
									),
							)
							.child(
								view()
									.flex_col()
									.gap_1()
									.child(field_caption("名前"))
									.child(
										input()
											.test_id("provider-name-input")
											.w_full()
											.value({
												let ctrl = ctrl.clone();
												move || ctrl.new_name.get()
											})
											.placeholder("例: Local")
											.on_change({
												let ctrl = ctrl.clone();
												move |value: &str| {
													ctrl.new_name.set(value.to_string())
												}
											}),
									),
							)
							.child(
								view()
									.flex_col()
									.gap_1()
									.child(field_caption("ベースURL"))
									.child(
										input()
											.test_id("provider-base-url-input")
											.w_full()
											.value({
												let ctrl = ctrl.clone();
												move || ctrl.new_base_url.get()
											})
											.placeholder("https://api.openai.com/v1")
											.on_change({
												let ctrl = ctrl.clone();
												move |value: &str| {
													ctrl.new_base_url.set(value.to_string())
												}
											}),
									),
							)
							.child(
								view()
									.flex_col()
									.gap_1()
									.child(field_caption("トークン (空でも可)"))
									.child(
										input()
											.test_id("provider-token-input")
											.w_full()
											.value({
												let ctrl = ctrl.clone();
												move || ctrl.new_token.get()
											})
											.placeholder("Bearer トークン")
											.on_change({
												let ctrl = ctrl.clone();
												move |value: &str| {
													ctrl.new_token.set(value.to_string())
												}
											}),
									),
							)
							.child(
								view()
									.flex_col()
									.gap_1()
									.child(field_caption("モデル名 (カンマ区切り)"))
									.child(
										input()
											.test_id("provider-models-input")
											.w_full()
											.value({
												let ctrl = ctrl.clone();
												move || ctrl.new_models.get()
											})
											.placeholder("gpt-4o-mini, gpt-4o")
											.on_change({
												let ctrl = ctrl.clone();
												move |value: &str| {
													ctrl.new_models.set(value.to_string())
												}
											}),
									),
							)
							.child(when(
								{
									let ctrl = ctrl.clone();
									move || ctrl.error.get().is_some()
								},
								{
									let ctrl = ctrl.clone();
									move || {
										text(move || {
											format!(
												"エラー: {}",
												ctrl.error.get().unwrap_or_default()
											)
										})
										.text_size(px(12.0))
										.text_color(move || theme().destructive)
									}
								},
							))
							.child(
								view()
									.flex_row()
									.justify_end()
									.gap_2()
									.child(
										button()
											.test_id("cancel-register-provider")
											.px_4()
											.py_2()
											.rounded_md()
											.border_1()
											.border_color(move || theme().border)
											.bg(move || theme().card)
											.on_press(move || cancel_ctrl.close_register())
											.child(icon_label(
												Tabler::X,
												"キャンセル",
												move || theme().foreground,
											)),
									)
									.child(
										button()
											.test_id("register-provider")
											.px_4()
											.py_2()
											.rounded_md()
											.bg(move || theme().primary)
											.on_press(move || submit_ctrl.register_provider())
											.child(icon_label(
												Tabler::Check,
												"登録",
												move || theme().primary_foreground,
											)),
									),
							),
					),
			)
		},
	)
}
