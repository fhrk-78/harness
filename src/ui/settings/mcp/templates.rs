//! The MCP tab templates (search / browser), their shared transport toggle
//! and the custom add-server form.

use nsh_base::{
	accordion, accordion_header, accordion_item, accordion_panel, accordion_trigger, button, input,
	theme,
};
use nsh_core::prelude::*;
use nsh_icon_tabler::{Icon, Tabler, icon};

use crate::agent::mcp::{McpPurpose, McpTemplate};

use super::super::super::controller::{Controller, McpDraftTransport};
use super::super::super::widgets::{field_caption, icon_label, label};

pub(super) fn transport_button(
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

pub(super) fn template_registered(ctrl: &Controller, template: McpTemplate) -> bool {
	template.is_registered(&ctrl.mcp_servers.get())
}

pub(super) fn template_test_id(template: McpTemplate) -> &'static str {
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

pub(super) fn template_glyph(template: McpTemplate) -> Icon {
	match template.purpose() {
		McpPurpose::Search => Tabler::Search,
		McpPurpose::BrowserUse => Tabler::Browser,
	}
}

pub(super) fn template_button(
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
				.child(icon(glyph).size(px(16.0)).text_color(move || {
					if template_registered(&icon_color_ctrl, template) {
						theme().muted_foreground
					} else if icon_color_ctrl.mcp_template.get() == Some(template) {
						theme().primary_foreground
					} else {
						theme().muted_foreground
					}
				}))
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
									t!("mcp_templates.registered")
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

pub(super) fn templates_section(ctrl: &Controller, purpose: McpPurpose) -> AnyElement {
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
	let title = t!(match purpose {
		McpPurpose::Search => "mcp_templates.search_title",
		McpPurpose::BrowserUse => "mcp_templates.browser_title",
	});
	let description = t!(match purpose {
		McpPurpose::Search => "mcp_templates.search_description",
		McpPurpose::BrowserUse => "mcp_templates.browser_description",
	});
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
						.accessibility_label(t!(match purpose {
							McpPurpose::Search => "mcp_templates.search_a11y",
							McpPurpose::BrowserUse => "mcp_templates.browser_a11y",
						}))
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

pub(super) fn template_glyph_for(purpose: McpPurpose) -> Icon {
	match purpose {
		McpPurpose::Search => Tabler::Search,
		McpPurpose::BrowserUse => Tabler::Browser,
	}
}

pub(super) fn add_server_form(ctrl: &Controller) -> AnyElement {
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
		.child(label(Tabler::Plus, move || t!("mcp_templates.add_server")))
		.child(field_caption(move || t!("mcp.name_label")))
		.child(
			input()
				.test_id("mcp-name-input")
				.w_full()
				.placeholder(move || t!("mcp.name_placeholder"))
				.value(move || name_value.new_mcp_name.get())
				.on_change(move |value: &str| name_change.new_mcp_name.set(value.to_string())),
		)
		.child(field_caption(move || t!("mcp.transport_label")))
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
					.child(field_caption(move || t!("mcp.command_label")))
					.child(
						input()
							.test_id("mcp-command-input")
							.w_full()
							.placeholder(move || t!("mcp.command_placeholder"))
							.value(move || command_value.new_mcp_command.get())
							.on_change(move |value: &str| {
								command_change.new_mcp_command.set(value.to_string())
							}),
					)
					.child(field_caption(move || t!("mcp.args_label")))
					.child(
						input()
							.test_id("mcp-args-input")
							.w_full()
							.placeholder(move || t!("mcp.args_placeholder"))
							.value(move || args_value.new_mcp_args.get())
							.on_change(move |value: &str| {
								args_change.new_mcp_args.set(value.to_string())
							}),
					)
					.child(field_caption(move || t!("mcp.env_label")))
					.child(
						input()
							.test_id("mcp-env-input")
							.w_full()
							.multiline(true)
							.min_h(px(64.0))
							.placeholder(move || t!("mcp.env_placeholder"))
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
							.placeholder(move || t!("mcp.url_placeholder"))
							.value(move || url_value.new_mcp_url.get())
							.on_change(move |value: &str| {
								url_change.new_mcp_url.set(value.to_string())
							}),
					)
					.child(field_caption(move || t!("mcp.headers_label")))
					.child(
						input()
							.test_id("mcp-headers-input")
							.w_full()
							.multiline(true)
							.min_h(px(64.0))
							.placeholder(move || t!("mcp.headers_placeholder"))
							.value(move || headers_value.new_mcp_headers.get())
							.on_change(move |value: &str| {
								headers_change.new_mcp_headers.set(value.to_string())
							}),
					)
			},
		))
		.child(dynamic(move || match error_ctrl.error.get() {
			Some(error) => text(t!("common.error", error = error))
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
						.child(icon_label(
							Tabler::Eraser,
							move || t!("common.clear"),
							move || theme().foreground,
						)),
				)
				.child(
					button()
						.test_id("add-mcp-server")
						.px_3()
						.py_2()
						.rounded_md()
						.bg(move || theme().primary)
						.on_press(move || add_ctrl.add_mcp_server())
						.child(icon_label(
							Tabler::Plus,
							move || t!("common.add"),
							move || theme().primary_foreground,
						)),
				),
		)
		.into_element()
}
