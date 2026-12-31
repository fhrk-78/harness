//! The "MCP" tab: search MCP templates, the custom add-server form, then a
//! search field and the configured servers with connection status,
//! discovered tools and the edit modal.

mod templates;

use nsh_base::{button, input, theme};
use nsh_core::prelude::*;
use nsh_icon_tabler::{Icon, Tabler, icon};

use crate::agent::mcp::{McpConnectionState, McpPurpose, McpServerState, purpose_of};
use crate::core::settings::{McpServerConfig, McpTransport};

use super::super::controller::{Controller, McpDraftTransport};
use super::super::widgets::{field_caption, icon_label, label, labeled_icon_reactive, modal_frame};
use super::segment_toggle_button;
use templates::{add_server_form, templates_section};

/// The "MCP" tab.
pub(super) fn mcp_panel(ctrl: &Controller) -> AnyElement {
	let ctrl = ctrl.clone();
	let search_ctrl = ctrl.clone();
	let change_ctrl = ctrl.clone();
	view()
		.flex_col()
		.gap_3()
		.child(label(Tabler::PlugConnected, move || t!("mcp.server_title")))
		.child(
			text(move || t!("mcp.server_description"))
				.text_size(px(12.0))
				.text_color(move || theme().muted_foreground),
		)
		.child(templates_section(&ctrl, McpPurpose::Search))
		.child(templates_section(&ctrl, McpPurpose::BrowserUse))
		.child(add_server_form(&ctrl))
		.child(
			input()
				.test_id("mcp-search-input")
				.w_full()
				.placeholder(move || t!("mcp.search_placeholder"))
				.value(move || search_ctrl.mcp_search.get())
				.on_change(move |value: &str| change_ctrl.mcp_search.set(value.to_string())),
		)
		.child(dynamic({
			let ctrl = ctrl.clone();
			move || mcp_server_list(&ctrl)
		}))
		.into_element()
}

/// Whether `server` matches the MCP tab's search query (name, transport,
/// URL/command/args, configured env/header names, status, or tools).
fn server_matches(
	server: &McpServerConfig,
	state: &McpServerState,
	transport_text: &str,
	status_text: &str,
	query: &str,
) -> bool {
	if query.is_empty() {
		return true;
	}
	let mut fields = vec![server.name.as_str(), transport_text, status_text];
	match &server.transport {
		McpTransport::Stdio { command, args, env } => {
			fields.push(command);
			fields.extend(args.iter().map(String::as_str));
			fields.extend(env.keys().map(String::as_str));
		}
		McpTransport::Http { url, headers } => {
			fields.push(url);
			fields.extend(headers.keys().map(String::as_str));
		}
	}
	for tool in &state.tools {
		fields.push(&tool.name);
		fields.push(&tool.description);
	}
	fields
		.iter()
		.any(|field| field.to_lowercase().contains(query))
}

fn mcp_server_list(ctrl: &Controller) -> AnyElement {
	let servers = ctrl.mcp_servers.get();
	let states = ctrl.mcp_status.get();
	let query = ctrl.mcp_search.get().trim().to_lowercase();
	if servers.is_empty() {
		return view()
			.child(
				text(move || t!("mcp.no_servers"))
					.text_size(px(12.0))
					.text_color(move || theme().muted_foreground),
			)
			.into_element();
	}
	let mut search_column = view().flex_col().gap_2();
	let mut browser_column = view().flex_col().gap_2();
	let mut general_column = view().flex_col().gap_2();
	let mut shown = 0usize;
	let mut search_shown = 0usize;
	let mut browser_shown = 0usize;
	let mut general_shown = 0usize;
	for (index, server) in servers.into_iter().enumerate() {
		let category = purpose_of(&server);
		let state = states.get(&server.name).cloned().unwrap_or_default();
		let enabled = server.enabled;
		let status_text = if !server.enabled {
			t!("common.off")
		} else {
			match &state.connection {
				McpConnectionState::Disconnected => t!("mcp.state_disconnected"),
				McpConnectionState::Connecting => t!("mcp.state_connecting"),
				McpConnectionState::Connected => {
					t!("mcp.state_connected", count = state.tools.len())
				}
				McpConnectionState::Error(error) => {
					t!("mcp.state_error", error = error)
				}
			}
		};
		let transport_text = match &server.transport {
			McpTransport::Stdio { command, args, .. } if args.is_empty() => {
				format!("stdio: {command}")
			}
			McpTransport::Stdio { command, args, .. } => {
				format!("stdio: {command} {}", args.join(" "))
			}
			McpTransport::Http { url, .. } => format!("Streamable HTTP: {url}"),
		};
		if !server_matches(&server, &state, &transport_text, &status_text, &query) {
			continue;
		}
		shown += 1;
		let is_error = enabled && matches!(state.connection, McpConnectionState::Error(_));
		let extra_names = match &server.transport {
			McpTransport::Stdio { env, .. } if !env.is_empty() => {
				let names = env.keys().cloned().collect::<Vec<_>>().join(", ");
				Some(t!("mcp.env_names", names = names))
			}
			McpTransport::Http { headers, .. } if !headers.is_empty() => {
				let names = headers.keys().cloned().collect::<Vec<_>>().join(", ");
				Some(t!("mcp.header_names", names = names))
			}
			_ => None,
		};
		let toggle_ctrl = ctrl.clone();
		let toggle_name = server.name.clone();
		let edit_ctrl = ctrl.clone();
		let edit_name = server.name.clone();
		let remove_ctrl = ctrl.clone();
		let remove_name = server.name.clone();
		let mut summary = view()
			.flex_1()
			.min_w_0()
			.flex_col()
			.gap_1()
			.child(
				text(server.name.clone())
					.text_size(px(13.0))
					.font_weight(FontWeight::SEMIBOLD)
					.text_color(move || {
						if enabled {
							theme().card_foreground
						} else {
							theme().muted_foreground
						}
					}),
			)
			.child(
				text(transport_text)
					.text_size(px(11.0))
					.text_color(move || theme().muted_foreground),
			);
		if let Some(names) = extra_names {
			summary = summary.child(
				text(names)
					.text_size(px(11.0))
					.text_color(move || theme().muted_foreground),
			);
		}
		summary = summary.child(text(status_text).text_size(px(11.0)).text_color(move || {
			if is_error {
				theme().destructive
			} else {
				theme().muted_foreground
			}
		}));
		let mut card = view()
			.test_id(&format!("mcp-server-{index}"))
			.flex_col()
			.gap_2()
			.p_3()
			.rounded_md()
			.border_1()
			.border_color(move || theme().border)
			.bg(move || if enabled { theme().card } else { theme().muted })
			.child(
				view()
					.flex_row()
					.items_center()
					.gap_2()
					.child(
						icon(Tabler::PlugConnected)
							.size(px(16.0))
							.text_color(move || {
								if enabled {
									theme().card_foreground
								} else {
									theme().muted_foreground
								}
							}),
					)
					.child(summary)
					.child(segment_toggle_button(
						&format!("toggle-mcp-server-{index}"),
						enabled,
						move || toggle_ctrl.toggle_mcp_server(&toggle_name),
					))
					.child(
						button()
							.test_id(&format!("edit-mcp-server-{index}"))
							.px_2()
							.py_2()
							.rounded_md()
							.border_1()
							.border_color(move || theme().border)
							.bg(move || theme().card)
							.on_press(move || edit_ctrl.open_edit_mcp_server(&edit_name))
							.child(
								labeled_icon_reactive(Tabler::Pencil, move || t!("common.edit"))
									.size(px(14.0))
									.text_color(move || theme().muted_foreground),
							),
					)
					.child(
						button()
							.test_id(&format!("remove-mcp-server-{index}"))
							.px_2()
							.py_2()
							.rounded_md()
							.border_1()
							.border_color(move || theme().border)
							.bg(move || theme().card)
							.on_press(move || remove_ctrl.remove_mcp_server(&remove_name))
							.child(
								labeled_icon_reactive(Tabler::Trash, move || t!("common.delete"))
									.size(px(14.0))
									.text_color(move || theme().muted_foreground),
							),
					),
			);
		if enabled && state.connection == McpConnectionState::Connected && !state.tools.is_empty() {
			let mut tools = view()
				.flex_col()
				.gap_1()
				.p_2()
				.rounded_md()
				.bg(move || theme().muted);
			for tool in &state.tools {
				let description = if tool.description.trim().is_empty() {
					t!("mcp.no_description")
				} else {
					tool.description.clone()
				};
				tools = tools.child(
					view()
						.flex_col()
						.gap_1()
						.child(
							text(tool.name.clone())
								.text_size(px(12.0))
								.font_weight(FontWeight::SEMIBOLD)
								.text_color(move || theme().card_foreground),
						)
						.child(
							text(description)
								.text_size(px(11.0))
								.text_color(move || theme().muted_foreground),
						),
				);
			}
			card = card.child(tools);
		}
		match category {
			Some(McpPurpose::Search) => {
				search_shown += 1;
				search_column = search_column.child(card);
			}
			Some(McpPurpose::BrowserUse) => {
				browser_shown += 1;
				browser_column = browser_column.child(card);
			}
			None => {
				general_shown += 1;
				general_column = general_column.child(card);
			}
		}
	}
	let mut result = view().flex_col().gap_3();
	if shown == 0 {
		result = result.child(
			text(move || t!("mcp.no_match"))
				.text_size(px(12.0))
				.text_color(move || theme().muted_foreground),
		);
		return result.into_element();
	}
	for (purpose, shown_in_category, column) in [
		(McpPurpose::Search, search_shown, search_column),
		(McpPurpose::BrowserUse, browser_shown, browser_column),
	] {
		let (section_id, glyph) = match purpose {
			McpPurpose::Search => ("mcp-search-providers", Tabler::Search),
			McpPurpose::BrowserUse => ("mcp-browser-providers", Tabler::Browser),
		};
		let mut section = view()
			.test_id(section_id)
			.flex_col()
			.gap_2()
			.child(label(glyph, t!(purpose.label_key())));
		if shown_in_category == 0 {
			section = section.child(
				text(t!(purpose.empty_label_key()))
					.text_size(px(12.0))
					.text_color(move || theme().muted_foreground),
			);
		} else {
			section = section.child(column);
		}
		result = result.child(section);
	}
	let mut general_section = view()
		.test_id("mcp-mcp-list")
		.flex_col()
		.gap_2()
		.child(label(Tabler::PlugConnected, move || {
			t!("mcp.general_category")
		}));
	if general_shown == 0 {
		general_section = general_section.child(
			text(move || t!("mcp.general_empty"))
				.text_size(px(12.0))
				.text_color(move || theme().muted_foreground),
		);
	} else {
		general_section = general_section.child(general_column);
	}
	result.child(general_section).into_element()
}

/// The modal for editing a configured MCP server.
pub(in crate::ui) fn edit_mcp_dialog(ctrl: &Controller) -> impl IntoElement {
	let ctrl = ctrl.clone();
	when(
		{
			let ctrl = ctrl.clone();
			move || ctrl.edit_mcp_target.get().is_some()
		},
		move || edit_mcp_dialog_panel(&ctrl),
	)
}

fn edit_transport_button(
	ctrl: &Controller,
	transport: McpDraftTransport,
	test_id: &str,
	glyph: Icon,
	title: &'static str,
) -> AnyElement {
	let bg_ctrl = ctrl.clone();
	let color_ctrl = ctrl.clone();
	let press_ctrl = ctrl.clone();
	button()
		.test_id(test_id)
		.flex_1()
		.px_3()
		.py_2()
		.rounded_md()
		.border_1()
		.border_color(move || theme().border)
		.bg(move || {
			if bg_ctrl.edit_mcp_transport.get() == transport {
				theme().primary
			} else {
				theme().card
			}
		})
		.on_press(move || press_ctrl.select_edit_mcp_transport(transport))
		.child(icon_label(glyph, title, move || {
			if color_ctrl.edit_mcp_transport.get() == transport {
				theme().primary_foreground
			} else {
				theme().foreground
			}
		}))
		.into_element()
}

fn edit_mcp_dialog_panel(ctrl: &Controller) -> AnyElement {
	let close_ctrl = ctrl.clone();
	let cancel_ctrl = ctrl.clone();
	let save_ctrl = ctrl.clone();
	let name_value = ctrl.clone();
	let name_change = ctrl.clone();
	let command_value = ctrl.clone();
	let command_change = ctrl.clone();
	let args_value = ctrl.clone();
	let args_change = ctrl.clone();
	let env_value = ctrl.clone();
	let env_change = ctrl.clone();
	let url_value = ctrl.clone();
	let url_change = ctrl.clone();
	let headers_value = ctrl.clone();
	let headers_change = ctrl.clone();
	let stdio_cond = ctrl.clone();
	let http_cond = ctrl.clone();
	modal_frame(t!("mcp.edit_title"), {
		view()
			.test_id("edit-mcp-server-dialog")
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
						Tabler::Pencil,
						move || t!("mcp.edit_title"),
						move || theme().foreground,
					))
					.child(
						button()
							.test_id("close-edit-mcp-server")
							.px_2()
							.py_2()
							.rounded_md()
							.on_press(move || close_ctrl.close_edit_mcp_server())
							.child(
								labeled_icon_reactive(Tabler::X, move || t!("common.close"))
									.size(px(16.0))
									.text_color(move || theme().muted_foreground),
							),
					),
			)
			.child(
				text(move || t!("mcp.edit_description"))
					.text_size(px(12.0))
					.text_color(move || theme().muted_foreground),
			)
			.child(field_caption(move || t!("mcp.name_label")))
			.child(
				input()
					.test_id("mcp-edit-name-input")
					.w_full()
					.placeholder(move || t!("mcp.name_placeholder"))
					.value(move || name_value.edit_mcp_name.get())
					.on_change(move |value: &str| name_change.edit_mcp_name.set(value.to_string())),
			)
			.child(field_caption(move || t!("mcp.transport_label")))
			.child(
				view()
					.flex_row()
					.gap_2()
					.child(edit_transport_button(
						ctrl,
						McpDraftTransport::Stdio,
						"mcp-edit-transport-stdio",
						Tabler::Terminal,
						"stdio",
					))
					.child(edit_transport_button(
						ctrl,
						McpDraftTransport::Http,
						"mcp-edit-transport-http",
						Tabler::World,
						"Streamable HTTP",
					)),
			)
			.child(when(
				move || stdio_cond.edit_mcp_transport.get() == McpDraftTransport::Stdio,
				move || {
					view()
						.flex_col()
						.gap_2()
						.child(field_caption(move || t!("mcp.command_label")))
						.child(
							input()
								.test_id("mcp-edit-command-input")
								.w_full()
								.placeholder(move || t!("mcp.command_placeholder"))
								.value(move || command_value.edit_mcp_command.get())
								.on_change(move |value: &str| {
									command_change.edit_mcp_command.set(value.to_string())
								}),
						)
						.child(field_caption(move || t!("mcp.args_label")))
						.child(
							input()
								.test_id("mcp-edit-args-input")
								.w_full()
								.placeholder(move || t!("mcp.args_placeholder"))
								.value(move || args_value.edit_mcp_args.get())
								.on_change(move |value: &str| {
									args_change.edit_mcp_args.set(value.to_string())
								}),
						)
						.child(field_caption(move || t!("mcp.env_label")))
						.child(
							input()
								.test_id("mcp-edit-env-input")
								.w_full()
								.multiline(true)
								.min_h(px(64.0))
								.placeholder(move || t!("mcp.env_placeholder"))
								.value(move || env_value.edit_mcp_env.get())
								.on_change(move |value: &str| {
									env_change.edit_mcp_env.set(value.to_string())
								}),
						)
				},
			))
			.child(when(
				move || http_cond.edit_mcp_transport.get() == McpDraftTransport::Http,
				move || {
					view()
						.flex_col()
						.gap_2()
						.child(field_caption("URL"))
						.child(
							input()
								.test_id("mcp-edit-url-input")
								.w_full()
								.placeholder(move || t!("mcp.url_placeholder"))
								.value(move || url_value.edit_mcp_url.get())
								.on_change(move |value: &str| {
									url_change.edit_mcp_url.set(value.to_string())
								}),
						)
						.child(field_caption(move || t!("mcp.headers_label")))
						.child(
							input()
								.test_id("mcp-edit-headers-input")
								.w_full()
								.multiline(true)
								.min_h(px(64.0))
								.placeholder(move || t!("mcp.headers_placeholder"))
								.value(move || headers_value.edit_mcp_headers.get())
								.on_change(move |value: &str| {
									headers_change.edit_mcp_headers.set(value.to_string())
								}),
						)
				},
			))
			.child(dynamic({
				let error_ctrl = ctrl.clone();
				move || match error_ctrl.edit_mcp_error.get() {
					Some(error) => text(t!("common.error", error = error))
						.test_id("mcp-edit-error")
						.text_size(px(12.0))
						.text_color(move || theme().destructive)
						.into_element(),
					None => view().into_element(),
				}
			}))
			.child(
				view()
					.flex_row()
					.justify_end()
					.gap_2()
					.child(
						button()
							.test_id("cancel-edit-mcp-server")
							.px_4()
							.py_2()
							.rounded_md()
							.border_1()
							.border_color(move || theme().border)
							.bg(move || theme().card)
							.on_press(move || cancel_ctrl.close_edit_mcp_server())
							.child(icon_label(
								Tabler::X,
								move || t!("common.cancel"),
								move || theme().foreground,
							)),
					)
					.child(
						button()
							.test_id("save-edit-mcp-server")
							.px_4()
							.py_2()
							.rounded_md()
							.bg(move || theme().primary)
							.on_press(move || save_ctrl.save_edit_mcp_server())
							.child(icon_label(
								Tabler::Check,
								move || t!("common.update"),
								move || theme().primary_foreground,
							)),
					),
			)
	})
	.into_element()
}
