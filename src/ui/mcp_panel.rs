//! The "MCP" settings tab: search MCP templates, the custom add-server form,
//! then a search field and the configured servers with connection status and
//! discovered tools.

use nsh_base::{
	accordion, accordion_header, accordion_item, accordion_panel, accordion_trigger, button,
	input, theme,
};
use nsh_core::prelude::*;
use nsh_icon_tabler::{Icon, Tabler, icon, labeled_icon};

use crate::agent::mcp::{
	McpConnectionState, McpPurpose, McpServerState, McpTemplate, purpose_of,
};
use crate::settings::{McpServerConfig, McpTransport};

use super::controller::{Controller, McpDraftTransport};
use super::settings_dialog::segment_toggle_button;
use super::widgets::{field_caption, icon_label, label, modal_frame};

/// The "MCP" tab.
pub(super) fn mcp_panel(ctrl: &Controller) -> AnyElement {
	let ctrl = ctrl.clone();
	let search_ctrl = ctrl.clone();
	let change_ctrl = ctrl.clone();
	view()
		.flex_col()
		.gap_3()
		.child(label(Tabler::PlugConnected, "MCP サーバー"))
		.child(
			text("外部の MCP サーバー（stdio コマンドまたは Streamable HTTP の URL）を登録します。接続済みサーバーのツールは Action モードで mcp__<サーバー名>__<ツール名> として公開され、実行前に必ず承認を求めます。")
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
				.placeholder("MCP サーバーを検索…")
				.value(move || search_ctrl.mcp_search.get())
				.on_change(move |value: &str| {
					change_ctrl.mcp_search.set(value.to_string())
				}),
		)
		.child(dynamic({
			let ctrl = ctrl.clone();
			move || mcp_server_list(&ctrl)
		}))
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

fn template_registered(ctrl: &Controller, template: McpTemplate) -> bool {
	template.is_registered(&ctrl.mcp_servers.get())
}

fn template_test_id(template: McpTemplate) -> &'static str {
	match template {
		McpTemplate::Tavily => "mcp-template-tavily",
		McpTemplate::Exa => "mcp-template-exa",
		McpTemplate::BraveSearch => "mcp-template-brave",
		McpTemplate::Perplexity => "mcp-template-perplexity",
		McpTemplate::Playwright => "mcp-template-playwright",
		McpTemplate::ChromeDevtools => "mcp-template-chrome-devtools",
		McpTemplate::FirefoxMcp => "mcp-template-firefox",
	}
}

fn template_glyph(template: McpTemplate) -> Icon {
	match template.purpose() {
		McpPurpose::Search => Tabler::Search,
		McpPurpose::BrowserUse => Tabler::Browser,
	}
}

fn template_button(
	ctrl: &Controller,
	template: McpTemplate,
	test_id: &str,
) -> AnyElement {
	let registered_ctrl = ctrl.clone();
	let bg_ctrl = ctrl.clone();
	let icon_color_ctrl = ctrl.clone();
	let name_color_ctrl = ctrl.clone();
	let hint_ctrl = ctrl.clone();
	let hint_color_ctrl = ctrl.clone();
	let press_ctrl = ctrl.clone();
	let glyph = template_glyph(template);
	button()
		.test_id(test_id)
		.w_full()
		.min_w_0()
		.px_3()
		.py_2()
		.rounded_md()
		.border_1()
		.border_color(move || theme().border)
		.disabled(move || template_registered(&registered_ctrl, template))
		.bg(move || {
			if template_registered(&bg_ctrl, template) {
				theme().muted
			} else if bg_ctrl.mcp_template.get() == Some(template) {
				theme().primary
			} else {
				theme().card
			}
		})
		.on_press(move || press_ctrl.apply_mcp_template(template))
		.child(
			view()
				.flex_row()
				.items_center()
				.gap_2()
				.child(
					icon(glyph)
						.size(px(16.0))
						.text_color(move || {
							if template_registered(&icon_color_ctrl, template) {
								theme().muted_foreground
							} else if icon_color_ctrl.mcp_template.get() == Some(template) {
								theme().primary_foreground
							} else {
								theme().muted_foreground
							}
						}),
				)
				.child(
					view()
						.flex_col()
						.items_start()
						.gap_1()
						.child(
							text(template.name())
								.text_size(px(12.0))
								.font_weight(FontWeight::SEMIBOLD)
								.text_color(move || {
									if template_registered(&name_color_ctrl, template) {
										theme().muted_foreground
									} else if name_color_ctrl.mcp_template.get() == Some(template) {
										theme().primary_foreground
									} else {
										theme().foreground
									}
								}),
						)
						.child(
							text(move || {
								if template_registered(&hint_ctrl, template) {
									"登録済み".to_string()
								} else {
									template.requirement().to_string()
								}
							})
							.text_size(px(10.0))
							.text_color(move || {
								if template_registered(&hint_color_ctrl, template) {
									theme().muted_foreground
								} else if hint_color_ctrl.mcp_template.get() == Some(template) {
									theme().primary_foreground
								} else {
									theme().muted_foreground
								}
							}),
						),
				),
		)
		.into_element()
}

fn templates_section(ctrl: &Controller, purpose: McpPurpose) -> AnyElement {
	let mut templates = view().flex_col().gap_2();
	for &template in purpose.templates() {
		templates = templates.child(template_button(ctrl, template, template_test_id(template)));
	}
	let key = purpose.key().to_string();
	let accordion_id = format!("{key}-mcp-templates");
	let toggle_test_id = match purpose {
		McpPurpose::Search => "mcp-search-templates-toggle",
		McpPurpose::BrowserUse => "mcp-browser-templates-toggle",
	};
	let card_test_id = match purpose {
		McpPurpose::Search => "mcp-search-templates",
		McpPurpose::BrowserUse => "mcp-browser-templates",
	};
	let title = match purpose {
		McpPurpose::Search => "検索 MCP を追加",
		McpPurpose::BrowserUse => "ブラウザ操作 MCP を追加",
	};
	let description = match purpose {
		McpPurpose::Search => {
			"検索用の MCP サーバーをテンプレートから追加します。選ぶと下の「サーバーを追加」フォームに設定が入るので、必須のトークンや API キーを入力して追加してください。登録済みのテンプレートは選べません。"
		}
		McpPurpose::BrowserUse => {
			"ブラウザ操作（Browser-Use）用の MCP サーバーをテンプレートから追加します。選ぶと下の「サーバーを追加」フォームに設定が入るので、内容を確認して追加してください。登録済みのテンプレートは選べません。"
		}
	};
	let glyph = template_glyph_for(purpose);
	let value_ctrl = ctrl.clone();
	let change_ctrl = ctrl.clone();
	let chevron_ctrl = ctrl.clone();
	let value_key = key.clone();
	let change_key = key.clone();
	let chevron_key = key.clone();
	let item_value = SharedString::from(accordion_id.clone());
	let item_value_for_item = item_value.clone();
	let item_value_for_value = item_value.clone();
	accordion()
		.test_id(card_test_id)
		.flex_col()
		.p_3()
		.rounded_md()
		.border_1()
		.border_color(move || theme().border)
		.value(move || {
			if value_ctrl.mcp_templates_expanded.get().contains(&value_key) {
				vec![item_value_for_value.clone()]
			} else {
				Vec::new()
			}
		})
		.on_change(move |next: &Vec<SharedString>| {
			let expanded = next.iter().any(|item| item.as_str() == accordion_id);
			change_ctrl.mcp_templates_expanded.update(|keys| {
				if expanded {
					keys.insert(change_key.clone());
				} else {
					keys.remove(&change_key);
				}
			});
		})
		.child(
			accordion_item()
				.value(item_value_for_item)
				.child(
					accordion_header().child(
						accordion_trigger()
							.test_id(toggle_test_id)
							.w_full()
							.flex_row()
							.items_center()
							.justify_between()
							.gap_2()
							.child(
								view()
									.flex_row()
									.items_center()
									.gap_2()
									.child(
										icon(glyph)
											.size(px(14.0))
											.text_color(move || theme().muted_foreground),
									)
									.child(
										text(title)
											.text_size(px(12.0))
											.font_weight(FontWeight::SEMIBOLD)
											.text_color(move || theme().muted_foreground),
									),
							)
							.child(dynamic(move || {
								let glyph = if chevron_ctrl
									.mcp_templates_expanded
									.get()
									.contains(&chevron_key)
								{
									Tabler::ChevronUp
								} else {
									Tabler::ChevronDown
								};
								icon(glyph)
									.size(px(14.0))
									.text_color(move || theme().muted_foreground)
									.into_element()
							})),
					),
				)
				.child(
					accordion_panel()
						.accessibility_label(match purpose {
							McpPurpose::Search => "検索 MCP テンプレート",
							McpPurpose::BrowserUse => "ブラウザ操作 MCP テンプレート",
						})
						.child(
							view()
								.flex_col()
								.gap_2()
								.pt_3()
								.child(
									text(description)
										.text_size(px(11.0))
										.text_color(move || theme().muted_foreground),
								)
								.child(templates),
						),
				),
		)
		.into_element()
}

fn template_glyph_for(purpose: McpPurpose) -> Icon {
	match purpose {
		McpPurpose::Search => Tabler::Search,
		McpPurpose::BrowserUse => Tabler::Browser,
	}
}

fn add_server_form(ctrl: &Controller) -> AnyElement {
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
	let add_ctrl = ctrl.clone();
	let clear_ctrl = ctrl.clone();
	let error_ctrl = ctrl.clone();
	let stdio_cond = ctrl.clone();
	let http_cond = ctrl.clone();
	view()
		.test_id("mcp-add-server-form")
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
					.child(field_caption("環境変数（KEY=VALUE、1行に1つ）"))
					.child(
						input()
							.test_id("mcp-env-input")
							.w_full()
							.multiline(true)
							.min_h(px(64.0))
							.placeholder("例: API_KEY=xxx")
							.value(move || env_value.new_mcp_env.get())
							.on_change(move |value: &str| {
								env_change.new_mcp_env.set(value.to_string())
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
					.child(field_caption("HTTP ヘッダー（Name: Value、1行に1つ）"))
					.child(
						input()
							.test_id("mcp-headers-input")
							.w_full()
							.multiline(true)
							.min_h(px(64.0))
							.placeholder("例: Authorization: Bearer xxx")
							.value(move || headers_value.new_mcp_headers.get())
							.on_change(move |value: &str| {
								headers_change
									.new_mcp_headers
									.set(value.to_string())
							}),
					)
			},
		))
		.child(dynamic(move || match error_ctrl.error.get() {
			Some(error) => text(format!("エラー: {error}"))
				.test_id("mcp-error")
				.text_size(px(12.0))
				.text_color(move || theme().destructive)
				.into_element(),
			None => view().into_element(),
		}))
		.child(
			view()
				.flex_row()
				.items_center()
				.justify_end()
				.gap_2()
				.child(
					button()
						.test_id("clear-mcp-draft")
						.px_3()
						.py_2()
						.rounded_md()
						.border_1()
						.border_color(move || theme().border)
						.bg(move || theme().card)
						.on_press(move || clear_ctrl.clear_mcp_draft())
						.child(icon_label(Tabler::Eraser, "クリア", move || {
							theme().foreground
						})),
				)
				.child(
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
				text("MCP サーバーは登録されていません。")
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
			McpTransport::Stdio { env, .. } if !env.is_empty() => Some(format!(
				"環境変数: {}",
				env.keys().cloned().collect::<Vec<_>>().join(", ")
			)),
			McpTransport::Http { headers, .. } if !headers.is_empty() => Some(format!(
				"ヘッダー: {}",
				headers.keys().cloned().collect::<Vec<_>>().join(", ")
			)),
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
		summary = summary.child(
			text(status_text)
				.text_size(px(11.0))
				.text_color(move || {
					if is_error {
						theme().destructive
					} else {
						theme().muted_foreground
					}
				}),
		);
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
								labeled_icon(Tabler::Pencil, "編集")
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
			text("一致する MCP サーバーがありません")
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
			.child(label(glyph, purpose.label()));
		if shown_in_category == 0 {
			section = section.child(
				text(purpose.empty_label())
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
		.child(label(Tabler::PlugConnected, "MCP一覧"));
	if general_shown == 0 {
		general_section = general_section.child(
			text("登録済みの MCP サーバーはありません。")
				.text_size(px(12.0))
				.text_color(move || theme().muted_foreground),
		);
	} else {
		general_section = general_section.child(general_column);
	}
	result.child(general_section).into_element()
}

/// The modal for editing a configured MCP server.
pub(super) fn edit_mcp_dialog(ctrl: &Controller) -> impl IntoElement {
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
	modal_frame("MCP サーバーを編集", {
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
						"MCP サーバーを編集",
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
								labeled_icon(Tabler::X, "閉じる")
									.size(px(16.0))
									.text_color(move || theme().muted_foreground),
							),
					),
			)
			.child(
				text("登録済みの MCP サーバー設定を変更します。保存すると新しい設定で再接続します。")
					.text_size(px(12.0))
					.text_color(move || theme().muted_foreground),
			)
			.child(field_caption("名前"))
			.child(
				input()
					.test_id("mcp-edit-name-input")
					.w_full()
					.placeholder("例: filesystem")
					.value(move || name_value.edit_mcp_name.get())
					.on_change(move |value: &str| {
						name_change.edit_mcp_name.set(value.to_string())
					}),
			)
			.child(field_caption("接続方式"))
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
						.child(field_caption("コマンド"))
						.child(
							input()
								.test_id("mcp-edit-command-input")
								.w_full()
								.placeholder("例: npx")
								.value(move || command_value.edit_mcp_command.get())
								.on_change(move |value: &str| {
									command_change
										.edit_mcp_command
										.set(value.to_string())
								}),
						)
						.child(field_caption("引数（空白区切り）"))
						.child(
							input()
								.test_id("mcp-edit-args-input")
								.w_full()
								.placeholder("例: -y @modelcontextprotocol/server-filesystem .")
								.value(move || args_value.edit_mcp_args.get())
								.on_change(move |value: &str| {
									args_change.edit_mcp_args.set(value.to_string())
								}),
						)
						.child(field_caption("環境変数（KEY=VALUE、1行に1つ）"))
						.child(
							input()
								.test_id("mcp-edit-env-input")
								.w_full()
								.multiline(true)
								.min_h(px(64.0))
								.placeholder("例: API_KEY=xxx")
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
								.placeholder("例: http://localhost:8000/mcp")
								.value(move || url_value.edit_mcp_url.get())
								.on_change(move |value: &str| {
									url_change.edit_mcp_url.set(value.to_string())
								}),
						)
						.child(field_caption("HTTP ヘッダー（Name: Value、1行に1つ）"))
						.child(
							input()
								.test_id("mcp-edit-headers-input")
								.w_full()
								.multiline(true)
								.min_h(px(64.0))
								.placeholder("例: Authorization: Bearer xxx")
								.value(move || headers_value.edit_mcp_headers.get())
								.on_change(move |value: &str| {
									headers_change
										.edit_mcp_headers
										.set(value.to_string())
								}),
						)
				},
			))
			.child(dynamic({
				let error_ctrl = ctrl.clone();
				move || match error_ctrl.edit_mcp_error.get() {
					Some(error) => text(format!("エラー: {error}"))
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
							.child(icon_label(Tabler::X, "キャンセル", move || {
								theme().foreground
							})),
					)
					.child(
						button()
							.test_id("save-edit-mcp-server")
							.px_4()
							.py_2()
							.rounded_md()
							.bg(move || theme().primary)
							.on_press(move || save_ctrl.save_edit_mcp_server())
							.child(icon_label(Tabler::Check, "更新", move || {
								theme().primary_foreground
							})),
					),
			)
	})
	.into_element()
}
