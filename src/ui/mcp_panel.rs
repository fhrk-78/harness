//! The "MCP" settings tab: configured external MCP servers, connection
//! status, discovered tools and the add-server form.

use nsh_base::{button, input, theme};
use nsh_core::prelude::*;
use nsh_icon_tabler::{Icon, Tabler, icon, labeled_icon};

use crate::agent::mcp::McpConnectionState;
use crate::settings::McpTransport;

use super::controller::{Controller, McpDraftTransport};
use super::settings_dialog::segment_toggle_button;
use super::widgets::{field_caption, icon_label, label};

/// The "MCP" tab.
pub(super) fn mcp_panel(ctrl: &Controller) -> AnyElement {
	let ctrl = ctrl.clone();
	view()
		.flex_col()
		.gap_3()
		.child(label(Tabler::PlugConnected, "MCP サーバー"))
		.child(
			text("外部の MCP サーバー（stdio コマンドまたは Streamable HTTP の URL）を登録します。接続済みサーバーのツールは Action モードで mcp__<サーバー名>__<ツール名> として公開され、実行前に必ず承認を求めます。")
				.text_size(px(12.0))
				.text_color(move || theme().muted_foreground),
		)
		.child(dynamic({
			let ctrl = ctrl.clone();
			move || mcp_server_list(&ctrl)
		}))
		.child(add_server_form(&ctrl))
		.into_element()
}

fn transport_button(
	ctrl: &Controller,
	transport: McpDraftTransport,
	test_id: &str,
	glyph: Icon,
	title: &str,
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
			if bg_ctrl.new_mcp_transport.get() == transport {
				theme().primary
			} else {
				theme().card
			}
		})
		.on_press(move || press_ctrl.select_mcp_transport(transport))
		.child(icon_label(glyph, title, move || {
			if color_ctrl.new_mcp_transport.get() == transport {
				theme().primary_foreground
			} else {
				theme().foreground
			}
		}))
		.into_element()
}

fn add_server_form(ctrl: &Controller) -> AnyElement {
	let name_value = ctrl.clone();
	let name_change = ctrl.clone();
	let command_value = ctrl.clone();
	let command_change = ctrl.clone();
	let args_value = ctrl.clone();
	let args_change = ctrl.clone();
	let url_value = ctrl.clone();
	let url_change = ctrl.clone();
	let add_ctrl = ctrl.clone();
	let stdio_cond = ctrl.clone();
	let http_cond = ctrl.clone();
	view()
		.flex_col()
		.gap_2()
		.p_3()
		.rounded_md()
		.border_1()
		.border_color(move || theme().border)
		.child(label(Tabler::Plus, "サーバーを追加"))
		.child(field_caption("名前"))
		.child(
			input()
				.test_id("mcp-name-input")
				.w_full()
				.placeholder("例: filesystem")
				.value(move || name_value.new_mcp_name.get())
				.on_change(move |value: &str| name_change.new_mcp_name.set(value.to_string())),
		)
		.child(field_caption("接続方式"))
		.child(
			view()
				.flex_row()
				.gap_2()
				.child(transport_button(
					ctrl,
					McpDraftTransport::Stdio,
					"mcp-transport-stdio",
					Tabler::Terminal,
					"stdio",
				))
				.child(transport_button(
					ctrl,
					McpDraftTransport::Http,
					"mcp-transport-http",
					Tabler::World,
					"Streamable HTTP",
				)),
		)
		.child(when(
			move || stdio_cond.new_mcp_transport.get() == McpDraftTransport::Stdio,
			move || {
				view()
					.flex_col()
					.gap_2()
					.child(field_caption("コマンド"))
					.child(
						input()
							.test_id("mcp-command-input")
							.w_full()
							.placeholder("例: npx")
							.value(move || command_value.new_mcp_command.get())
							.on_change(
								move |value: &str| {
									command_change.new_mcp_command.set(value.to_string())
								},
							),
					)
					.child(field_caption("引数（空白区切り）"))
					.child(
						input()
							.test_id("mcp-args-input")
							.w_full()
							.placeholder("例: -y @modelcontextprotocol/server-filesystem .")
							.value(move || args_value.new_mcp_args.get())
							.on_change(move |value: &str| {
								args_change.new_mcp_args.set(value.to_string())
							}),
					)
			},
		))
		.child(when(
			move || http_cond.new_mcp_transport.get() == McpDraftTransport::Http,
			move || {
				view()
					.flex_col()
					.gap_2()
					.child(field_caption("URL"))
					.child(
						input()
							.test_id("mcp-url-input")
							.w_full()
							.placeholder("例: http://localhost:8000/mcp")
							.value(move || url_value.new_mcp_url.get())
							.on_change(move |value: &str| {
								url_change.new_mcp_url.set(value.to_string())
							}),
					)
			},
		))
		.child(
			view().flex_row().justify_end().child(
				button()
					.test_id("add-mcp-server")
					.px_3()
					.py_2()
					.rounded_md()
					.bg(move || theme().primary)
					.on_press(move || add_ctrl.add_mcp_server())
					.child(icon_label(Tabler::Plus, "追加", move || {
						theme().primary_foreground
					})),
			),
		)
		.into_element()
}

fn mcp_server_list(ctrl: &Controller) -> AnyElement {
	let servers = ctrl.mcp_servers.get();
	let states = ctrl.mcp_status.get();
	if servers.is_empty() {
		return view()
			.child(
				text("MCP サーバーは登録されていません。")
					.text_size(px(12.0))
					.text_color(move || theme().muted_foreground),
			)
			.into_element();
	}
	let mut column = view().flex_col().gap_2();
	for (index, server) in servers.into_iter().enumerate() {
		let state = states.get(&server.name).cloned().unwrap_or_default();
		let enabled = server.enabled;
		let status_text = if !server.enabled {
			"オフ".to_string()
		} else {
			match &state.connection {
				McpConnectionState::Disconnected => "未接続".to_string(),
				McpConnectionState::Connecting => "接続中…".to_string(),
				McpConnectionState::Connected => {
					format!("接続済み（{} ツール）", state.tools.len())
				}
				McpConnectionState::Error(error) => {
					format!("接続エラー: {error}")
				}
			}
		};
		let is_error = enabled && matches!(state.connection, McpConnectionState::Error(_));
		let transport_text = match &server.transport {
			McpTransport::Stdio { command, args } if args.is_empty() => {
				format!("stdio: {command}")
			}
			McpTransport::Stdio { command, args } => {
				format!("stdio: {command} {}", args.join(" "))
			}
			McpTransport::Http { url } => format!("Streamable HTTP: {url}"),
		};
		let toggle_ctrl = ctrl.clone();
		let toggle_name = server.name.clone();
		let remove_ctrl = ctrl.clone();
		let remove_name = server.name.clone();
		let mut card = view()
			.test_id(&format!("mcp-server-{index}"))
			.flex_col()
			.gap_2()
			.p_3()
			.rounded_md()
			.border_1()
			.border_color(move || theme().border)
			.bg(move || {
				if enabled {
					theme().card
				} else {
					theme().muted
				}
			})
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
					.child(
						view()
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
							)
							.child(
								text(status_text)
									.text_size(px(11.0))
									.text_color(move || {
										if is_error {
											theme().destructive
										} else {
											theme().muted_foreground
										}
									}),
							),
					)
					.child(segment_toggle_button(
						&format!("toggle-mcp-server-{index}"),
						enabled,
						move || toggle_ctrl.toggle_mcp_server(&toggle_name),
					))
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
								labeled_icon(Tabler::Trash, "削除")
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
					"(説明なし)".to_string()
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
		column = column.child(card);
	}
	column.into_element()
}
