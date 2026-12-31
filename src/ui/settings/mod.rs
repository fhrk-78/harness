//! The full-page settings view, split by tab: `general` (全般), `interface`
//! (インターフェイス — theme and UI / code fonts), `providers` (プロバイダー),
//! `mcp` (MCP), `system_prompt` (システムプロンプト), `skills` (スキル) and
//! `about` (情報). It replaces the workspace while `show_settings` is true.

mod about;
mod general;
mod interface;
mod mcp;
mod providers;
mod skills;
mod system_prompt;

pub(in crate::ui) use general::send_key_select;
pub(in crate::ui) use interface::theme_select;
pub(in crate::ui) use mcp::edit_mcp_dialog;

use nsh_base::{button, tab, tabs, theme};
use nsh_core::geometry::Axis;
use nsh_core::prelude::*;
use nsh_icon_tabler::{Icon, Tabler};

use super::controller::{Controller, SettingsTab};
use super::widgets::{icon_label, label};

/// One item in the settings page's vertical tab list.
fn tab_item(
	ctrl: &Controller,
	settings_tab: SettingsTab,
	test_id: &str,
	glyph: Icon,
	title: impl IntoReactive<SharedString> + 'static,
) -> impl IntoElement {
	let select_ctrl = ctrl.clone();
	let press_ctrl = ctrl.clone();
	let color_ctrl = ctrl.clone();
	let selected_tab = settings_tab;
	let pressed_tab = settings_tab;
	let current_tab = settings_tab;
	tab()
		.test_id(test_id)
		.selected(move || select_ctrl.settings_tab.get() == selected_tab)
		.on_press(move |_: &()| press_ctrl.settings_tab.set(pressed_tab))
		.w_full()
		.px_3()
		.py_2()
		.rounded_md()
		.child(icon_label(glyph, title, move || {
			if color_ctrl.settings_tab.get() == current_tab {
				theme().primary_foreground
			} else {
				theme().foreground
			}
		}))
}

/// The vertical tab list of the settings page, backed by `nsh/base` `Tabs`
/// so arrow keys, roles and the sliding indicator work natively.
fn settings_tabs(ctrl: &Controller) -> impl IntoElement + use<> {
	let ctrl = ctrl.clone();
	tabs()
		.accessibility_label(t!("settings.title"))
		.orientation(Axis::Vertical)
		.flex_col()
		.gap_1()
		.w_full()
		.indicator_style(|style| {
			style
				.left(px(0.0))
				.right(px(0.0))
				.top(px(2.0))
				.bottom(px(2.0))
				.rounded_md()
				.bg(theme().primary)
		})
		.child(tab_item(
			&ctrl,
			SettingsTab::General,
			"settings-tab-general",
			Tabler::Adjustments,
			t!("settings.tab_general"),
		))
		.child(tab_item(
			&ctrl,
			SettingsTab::Interface,
			"settings-tab-interface",
			Tabler::Palette,
			t!("settings.tab_interface"),
		))
		.child(tab_item(
			&ctrl,
			SettingsTab::Providers,
			"settings-tab-providers",
			Tabler::Plug,
			t!("settings.tab_providers"),
		))
		.child(tab_item(
			&ctrl,
			SettingsTab::Mcp,
			"settings-tab-mcp",
			Tabler::PlugConnected,
			"MCP",
		))
		.child(tab_item(
			&ctrl,
			SettingsTab::SystemPrompt,
			"settings-tab-system-prompt",
			Tabler::Message2,
			t!("settings.tab_system_prompt"),
		))
		.child(tab_item(
			&ctrl,
			SettingsTab::Skills,
			"settings-tab-skills",
			Tabler::Book,
			t!("settings.tab_skills"),
		))
		.child(tab_item(
			&ctrl,
			SettingsTab::About,
			"settings-tab-about",
			Tabler::InfoCircle,
			t!("settings.tab_about"),
		))
}

/// The full-page settings view, shown instead of the workspace while
/// `show_settings` is true. The root keeps the `settings-dialog` test id for
/// compatibility with existing tests and flows.
pub(super) fn settings_page(ctrl: &Controller) -> impl IntoElement + use<> {
	let ctrl = ctrl.clone();
	let close_ctrl = ctrl.clone();
	view()
		.test_id("settings-dialog")
		.flex_1()
		.min_h_0()
		.w_full()
		.flex_col()
		.bg(move || theme().background)
		.text_color(move || theme().foreground)
		// Page header
		.child(
			view()
				.flex_row()
				.items_center()
				.justify_between()
				.px_6()
				.py_3()
				.border_b_1()
				.border_color(move || theme().border)
				.child(icon_label(
					Tabler::Settings,
					move || t!("settings.title"),
					move || theme().foreground,
				))
				.child(
					button()
						.test_id("close-settings-dialog")
						.px_3()
						.py_2()
						.rounded_md()
						.border_1()
						.border_color(move || theme().border)
						.bg(move || theme().card)
						.on_press(move || close_ctrl.close_settings())
						.child(icon_label(
							Tabler::ArrowLeft,
							move || t!("settings.back"),
							move || theme().foreground,
						)),
				),
		)
		// Body: vertical tab list on the left, centered scrollable content on
		// the right.
		.child(
			view()
				.flex_1()
				.min_h_0()
				.w_full()
				.flex_row()
				.child(
					view()
						.w(px(220.0))
						.h_full()
						.flex_col()
						.gap_2()
						.p_3()
						.border_r_1()
						.border_color(move || theme().border)
						.bg(move || theme().card)
						.child(label(Tabler::ListDetails, move || {
							t!("settings.categories")
						}))
						.child(settings_tabs(&ctrl)),
				)
				.child(
					view()
						.flex_1()
						.min_w_0()
						.min_h_0()
						.h_full()
						.flex_col()
						.role(AccessibilityRole::TabPanel)
						.child(
							scroll()
								.test_id("settings-content")
								.flex_1()
								.min_h_0()
								.w_full()
								.child(
									view().w_full().flex_col().items_center().p_6().child(
										view()
											.w_full()
											.max_w(px(760.0))
											.flex_col()
											.gap_4()
											.child(when(
												{
													let ctrl = ctrl.clone();
													move || {
														ctrl.settings_tab.get()
															== SettingsTab::General
													}
												},
												{
													let ctrl = ctrl.clone();
													move || general::general_panel(&ctrl)
												},
											))
											.child(when(
												{
													let ctrl = ctrl.clone();
													move || {
														ctrl.settings_tab.get()
															== SettingsTab::Interface
													}
												},
												{
													let ctrl = ctrl.clone();
													move || interface::interface_panel(&ctrl)
												},
											))
											.child(when(
												{
													let ctrl = ctrl.clone();
													move || {
														ctrl.settings_tab.get()
															== SettingsTab::Providers
													}
												},
												{
													let ctrl = ctrl.clone();
													move || providers::providers_panel(&ctrl)
												},
											))
											.child(when(
												{
													let ctrl = ctrl.clone();
													move || {
														ctrl.settings_tab.get() == SettingsTab::Mcp
													}
												},
												{
													let ctrl = ctrl.clone();
													move || mcp::mcp_panel(&ctrl)
												},
											))
											.child(when(
												{
													let ctrl = ctrl.clone();
													move || {
														ctrl.settings_tab.get()
															== SettingsTab::SystemPrompt
													}
												},
												{
													let ctrl = ctrl.clone();
													move || {
														system_prompt::system_prompt_panel(&ctrl)
													}
												},
											))
											.child(when(
												{
													let ctrl = ctrl.clone();
													move || {
														ctrl.settings_tab.get()
															== SettingsTab::Skills
													}
												},
												{
													let ctrl = ctrl.clone();
													move || skills::skills_panel(&ctrl)
												},
											))
											.child(when(
												{
													let ctrl = ctrl.clone();
													move || {
														ctrl.settings_tab.get()
															== SettingsTab::About
													}
												},
												move || about::about_panel(),
											)),
									),
								),
						),
				),
		)
}

/// An on/off button for a system prompt segment or provider, shared by the
/// settings tabs.
pub(in crate::ui) fn segment_toggle_button<T: Fn() + 'static>(
	test_id: &str,
	enabled: bool,
	on_press: T,
) -> impl IntoElement + use<T> {
	let glyph = if enabled { Tabler::Check } else { Tabler::X };
	let label = if enabled {
		t!("common.on")
	} else {
		t!("common.off")
	};
	button()
		.test_id(test_id)
		.px_2()
		.py_2()
		.rounded_md()
		.border_1()
		.border_color(move || theme().border)
		.bg(move || {
			if enabled {
				theme().secondary
			} else {
				theme().card
			}
		})
		.on_press(on_press)
		.child(icon_label(glyph, label, move || {
			if enabled {
				theme().secondary_foreground
			} else {
				theme().muted_foreground
			}
		}))
}
