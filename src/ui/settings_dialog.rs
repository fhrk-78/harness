//! The settings dialog: a "全般" tab (empty for now) and a "プロバイダー" tab
//! holding provider profiles, model switching and provider registration.

use nsh_base::{button, theme};
use nsh_core::prelude::*;
use nsh_icon_tabler::{Icon, Tabler, labeled_icon};

use crate::providers;

use super::controller::{Controller, SettingsTab};
use super::widgets::{icon_label, label, modal_frame};

/// A tab button in the settings dialog's tab row.
fn tab_button(
	ctrl: &Controller,
	tab: SettingsTab,
	test_id: &str,
	glyph: Icon,
	title: &str,
) -> impl IntoElement {
	let bg_ctrl = ctrl.clone();
	let press_ctrl = ctrl.clone();
	let color_ctrl = ctrl.clone();
	button()
		.test_id(test_id)
		.px_4()
		.py_2()
		.rounded_md()
		.border_1()
		.border_color(move || theme().border)
		.bg(move || {
			if bg_ctrl.settings_tab.get() == tab {
				theme().primary
			} else {
				theme().card
			}
		})
		.child(icon_label(glyph, title, move || {
			if color_ctrl.settings_tab.get() == tab {
				theme().primary_foreground
			} else {
				theme().foreground
			}
		}))
		.on_press(move || press_ctrl.settings_tab.set(tab))
}

/// The settings dialog, shown over the app while `show_settings` is true.
pub(super) fn settings_dialog(ctrl: &Controller) -> impl IntoElement {
	let ctrl = ctrl.clone();
	when(
		move || ctrl.show_settings.get(),
		move || {
			let close_ctrl = ctrl.clone();
			modal_frame("設定", {
				view()
					.test_id("settings-dialog")
					.w(px(560.0))
					.h(px(520.0))
					.flex_col()
					.rounded_lg()
					.border_1()
					.border_color(move || theme().border)
					.bg(move || theme().background)
					.text_color(move || theme().foreground)
					.overflow_hidden()
					// Header
					.child(
						view()
							.flex_row()
							.items_center()
							.justify_between()
							.px_4()
							.py_3()
							.border_b_1()
							.border_color(move || theme().border)
							.child(icon_label(Tabler::Settings, "設定", move || {
								theme().foreground
							}))
							.child(
								button()
									.test_id("close-settings-dialog")
									.px_2()
									.py_2()
									.rounded_md()
									.on_press(move || close_ctrl.close_settings())
									.child(
										labeled_icon(Tabler::X, "閉じる")
											.size(px(16.0))
											.text_color(move || theme().muted_foreground),
									),
							),
					)
					// Tabs
					.child(
						view()
							.flex_row()
							.items_center()
							.gap_2()
							.px_4()
							.pt_3()
							.child(tab_button(
								&ctrl,
								SettingsTab::General,
								"settings-tab-general",
								Tabler::Adjustments,
								"全般",
							))
							.child(tab_button(
								&ctrl,
								SettingsTab::Providers,
								"settings-tab-providers",
								Tabler::Plug,
								"プロバイダー",
							)),
					)
					// Tab content
					.child(
						view().flex_1().min_h_0().w_full().child(
							scroll().flex_1().w_full().child(
								view()
									.flex_col()
									.gap_3()
									.p_4()
									.child(when(
										{
											let ctrl = ctrl.clone();
											move || ctrl.settings_tab.get() == SettingsTab::General
										},
										move || {
											view().flex_col().gap_2().child(
												text("全般の設定はまだありません。")
													.text_size(px(13.0))
													.text_color(move || theme().muted_foreground),
											)
										},
									))
									.child(when(
										{
											let ctrl = ctrl.clone();
											move || {
												ctrl.settings_tab.get() == SettingsTab::Providers
											}
										},
										{
											let ctrl = ctrl.clone();
											move || providers_panel(&ctrl)
										},
									)),
							),
						),
					)
			})
		},
	)
}

/// The "プロバイダー" tab: provider profiles, the selected provider's
/// summary and models, and the register button.
fn providers_panel(ctrl: &Controller) -> impl IntoElement + use<> {
	let ctrl = ctrl.clone();
	view()
		.flex_col()
		.gap_3()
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
						// The Mock provider exists only in headless tests.
						if ctrl.mock_available {
							column = column.child(provider_button(
								&ctrl,
								None,
								providers::MOCK_NAME,
								"provider-mock",
							));
						}
						for (index, profile) in profiles.iter().enumerate() {
							let edit_ctrl = ctrl.clone();
							let edit_name = profile.name.clone();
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
											.test_id(&format!("edit-provider-{index}"))
											.px_2()
											.py_2()
											.rounded_md()
											.border_1()
											.border_color(move || theme().border)
											.bg(move || theme().card)
											.on_press(move || edit_ctrl.open_edit(&edit_name))
											.child(
												labeled_icon(Tabler::Pencil, "編集")
													.size(px(14.0))
													.text_color(move || theme().muted_foreground),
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
								"{} / {}\n{} · {}",
								profile.name,
								ctrl.selected_model.get(),
								profile.base_url,
								profile.api.label()
							),
							None if ctrl.mock_available => {
								"テスト・デモ用の応答を返します".to_string()
							}
							None => "プロバイダが選択されていません。「プロバイダを登録」から追加してください。"
								.to_string(),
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
									.child(text(model).text_size(px(12.0)).text_color(move || {
										if active {
											theme().primary_foreground
										} else {
											theme().foreground
										}
									})),
							);
						}
						column
					}
				})),
		)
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
