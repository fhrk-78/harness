//! MCP servers: connection events, add/edit/remove, tool specs and API-key visibility.

use super::*;

impl Controller {
	/// Starts the task receiving MCP connection-state events from the manager.
	pub(super) fn start_mcp_events(&self, mut rx: tokio::sync::mpsc::UnboundedReceiver<McpEvent>) {
		let ctrl = self.clone();
		let owner = self.owner;
		owner.run(move || {
			spawn(async move {
				while let Some(McpEvent::State { server, state }) = rx.recv().await {
					ctrl.mcp_status.update(|states| {
						states.insert(server, state);
					});
				}
			});
		});
	}

	/// Applies the configured MCP servers to the running manager.
	pub(super) fn sync_mcp_servers(&self) {
		self.mcp.sync_servers(&self.mcp_servers.get_untracked());
	}

	/// The MCP tool specs currently offered to the model (tracks signals).
	pub(in crate::ui) fn mcp_tool_specs(&self) -> Vec<McpToolSpec> {
		mcp::collect_tool_specs(&self.mcp_servers.get(), &self.mcp_status.get())
	}

	pub(super) fn mcp_tool_specs_untracked(&self) -> Vec<McpToolSpec> {
		mcp::collect_tool_specs(
			&self.mcp_servers.get_untracked(),
			&self.mcp_status.get_untracked(),
		)
	}

	/// Selects the transport shown in the MCP tab's add-server form.
	pub(in crate::ui) fn select_mcp_transport(&self, transport: McpDraftTransport) {
		batch(|| {
			self.new_mcp_transport.set(transport);
			self.mcp_template.set(None);
		});
	}

	/// Clears every MCP add-server draft field, template selection and error.
	pub(super) fn reset_mcp_draft_fields(&self) {
		self.new_mcp_name.set(String::new());
		self.new_mcp_transport.set(McpDraftTransport::Stdio);
		self.mcp_template.set(None);
		self.new_mcp_command.set(String::new());
		self.new_mcp_args.set(String::new());
		self.new_mcp_env.set(String::new());
		self.new_mcp_url.set(String::new());
		self.new_mcp_headers.set(String::new());
		self.error.set(None);
	}

	/// Clears the MCP tab's add-server form fields.
	pub(in crate::ui) fn clear_mcp_draft(&self) {
		batch(|| self.reset_mcp_draft_fields());
	}

	/// Loads an MCP template into the MCP tab's add-server form. Registered
	/// templates cannot be selected again.
	pub(in crate::ui) fn apply_mcp_template(&self, template: mcp::McpTemplate) {
		if template.is_registered(&self.mcp_servers.get_untracked()) {
			return;
		}
		let transport = template.transport();
		batch(|| {
			self.new_mcp_name.set(template.name().to_string());
			match transport {
				McpTransport::Stdio { command, args, env } => {
					self.new_mcp_transport.set(McpDraftTransport::Stdio);
					self.new_mcp_command.set(command);
					self.new_mcp_args.set(args.join(" "));
					self.new_mcp_env.set(env_lines(&env));
					self.new_mcp_url.set(String::new());
					self.new_mcp_headers.set(String::new());
				}
				McpTransport::Http { url, headers } => {
					self.new_mcp_transport.set(McpDraftTransport::Http);
					self.new_mcp_url.set(url);
					self.new_mcp_headers.set(header_lines(&headers));
					self.new_mcp_command.set(String::new());
					self.new_mcp_args.set(String::new());
					self.new_mcp_env.set(String::new());
				}
			}
			self.mcp_template.set(Some(template));
			self.error.set(None);
		});
	}

	/// Adds a server from the MCP tab's form, saves settings and connects.
	pub(in crate::ui) fn add_mcp_server(&self) {
		let name = self.new_mcp_name.get_untracked().trim().to_string();
		if name.is_empty() {
			self.error
				.set(Some("MCP サーバー名を入力してください。".into()));
			return;
		}
		if self
			.mcp_servers
			.get_untracked()
			.iter()
			.any(|server| server.name.eq_ignore_ascii_case(&name))
		{
			self.error.set(Some(format!(
				"同じ名前の MCP サーバーが既にあります: {name}"
			)));
			return;
		}
		let transport = match build_mcp_transport(
			self.new_mcp_transport.get_untracked(),
			&self.new_mcp_command.get_untracked(),
			&self.new_mcp_args.get_untracked(),
			&self.new_mcp_env.get_untracked(),
			&self.new_mcp_url.get_untracked(),
			&self.new_mcp_headers.get_untracked(),
		) {
			Ok(transport) => transport,
			Err(error) => {
				self.error.set(Some(error));
				return;
			}
		};
		if let Err(error) = mcp::validate_search_template_requirements(&transport) {
			self.error.set(Some(error));
			return;
		}
		let purpose = self
			.mcp_template
			.get_untracked()
			.map(|template| template.purpose().key().to_string());
		self.mcp_servers.update(|servers| {
			servers.push(McpServerConfig {
				name,
				enabled: true,
				purpose,
				transport,
			});
		});
		batch(|| self.reset_mcp_draft_fields());
		self.save_settings();
		self.sync_mcp_servers();
	}

	/// Opens the MCP edit modal prefilled with the server named `name`.
	pub(in crate::ui) fn open_edit_mcp_server(&self, name: &str) {
		let Some(server) = self
			.mcp_servers
			.get_untracked()
			.into_iter()
			.find(|server| server.name == name)
		else {
			return;
		};
		let McpServerConfig {
			name: server_name,
			transport,
			..
		} = server;
		batch(|| {
			self.edit_mcp_target.set(Some(server_name.clone()));
			self.edit_mcp_name.set(server_name);
			match transport {
				McpTransport::Stdio { command, args, env } => {
					self.edit_mcp_transport.set(McpDraftTransport::Stdio);
					self.edit_mcp_command.set(command);
					self.edit_mcp_args.set(args.join(" "));
					self.edit_mcp_env.set(env_lines(&env));
					self.edit_mcp_url.set(String::new());
					self.edit_mcp_headers.set(String::new());
				}
				McpTransport::Http { url, headers } => {
					self.edit_mcp_transport.set(McpDraftTransport::Http);
					self.edit_mcp_url.set(url);
					self.edit_mcp_headers.set(header_lines(&headers));
					self.edit_mcp_command.set(String::new());
					self.edit_mcp_args.set(String::new());
					self.edit_mcp_env.set(String::new());
				}
			}
			self.edit_mcp_error.set(None);
		});
	}

	/// Selects the transport shown in the MCP edit modal.
	pub(in crate::ui) fn select_edit_mcp_transport(&self, transport: McpDraftTransport) {
		batch(|| {
			self.edit_mcp_transport.set(transport);
			self.edit_mcp_error.set(None);
		});
	}

	/// Closes the MCP edit modal without saving.
	pub(in crate::ui) fn close_edit_mcp_server(&self) {
		batch(|| {
			self.edit_mcp_target.set(None);
			self.edit_mcp_error.set(None);
		});
	}

	/// Saves the edited MCP server (preserving its position and on/off state),
	/// persists settings and reconnects.
	pub(in crate::ui) fn save_edit_mcp_server(&self) {
		let Some(target) = self.edit_mcp_target.get_untracked() else {
			return;
		};
		let name = self.edit_mcp_name.get_untracked().trim().to_string();
		if name.is_empty() {
			self.edit_mcp_error
				.set(Some("MCP サーバー名を入力してください。".into()));
			return;
		}
		let duplicate = self
			.mcp_servers
			.get_untracked()
			.iter()
			.any(|server| server.name != target && server.name.eq_ignore_ascii_case(&name));
		if duplicate {
			self.edit_mcp_error.set(Some(format!(
				"同じ名前の MCP サーバーが既にあります: {name}"
			)));
			return;
		}
		let transport = match build_mcp_transport(
			self.edit_mcp_transport.get_untracked(),
			&self.edit_mcp_command.get_untracked(),
			&self.edit_mcp_args.get_untracked(),
			&self.edit_mcp_env.get_untracked(),
			&self.edit_mcp_url.get_untracked(),
			&self.edit_mcp_headers.get_untracked(),
		) {
			Ok(transport) => transport,
			Err(error) => {
				self.edit_mcp_error.set(Some(error));
				return;
			}
		};
		if let Err(error) = mcp::validate_search_template_requirements(&transport) {
			self.edit_mcp_error.set(Some(error));
			return;
		}
		let mut updated = false;
		self.mcp_servers.update(|servers| {
			if let Some(server) = servers.iter_mut().find(|server| server.name == target) {
				server.name = name;
				server.transport = transport;
				updated = true;
			}
		});
		if !updated {
			self.close_edit_mcp_server();
			return;
		}
		self.close_edit_mcp_server();
		self.save_settings();
		self.sync_mcp_servers();
	}

	/// Deletes the configured MCP server `name`, saves settings and disconnects.
	pub(in crate::ui) fn remove_mcp_server(&self, name: &str) {
		let before = self.mcp_servers.get_untracked().len();
		self.mcp_servers
			.update(|servers| servers.retain(|server| server.name != name));
		if self.mcp_servers.get_untracked().len() == before {
			return;
		}
		self.save_settings();
		self.sync_mcp_servers();
	}

	/// Enables or disables the MCP server `name`, saves settings and
	/// connects or disconnects accordingly.
	pub(in crate::ui) fn toggle_mcp_server(&self, name: &str) {
		let mut changed = false;
		self.mcp_servers.update(|servers| {
			if let Some(server) = servers.iter_mut().find(|server| server.name == name) {
				server.enabled = !server.enabled;
				changed = true;
			}
		});
		if !changed {
			return;
		}
		self.save_settings();
		self.sync_mcp_servers();
	}

	/// Whether the API key input identified by `id` is currently revealed.
	pub(in crate::ui) fn api_key_revealed(&self, id: &str) -> bool {
		self.revealed_api_keys.get().contains(id)
	}

	/// Toggles mask/reveal for the API key input identified by `id`.
	pub(in crate::ui) fn toggle_api_key_visibility(&self, id: &str) {
		self.revealed_api_keys.update(|visible| {
			if !visible.remove(id) {
				visible.insert(id.to_string());
			}
		});
	}
}
