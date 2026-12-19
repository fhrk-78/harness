//! The settings dialog: tabs for "全般" (empty for now), "プロバイダー"
//! (provider profiles, model switching and registration) and
//! "システムプロンプト" (user-added prompt segments).

use nsh_base::{SelectEntry, SelectGroup, SelectItem, button, input, select, theme};
use nsh_core::prelude::*;
use nsh_icon_tabler::{Icon, Tabler, icon, labeled_icon};

use crate::providers;
use crate::settings::{ModelChoice, SendKey, ThemeMode};
use crate::system_prompt;

use super::controller::{Controller, SettingsTab};
use super::widgets::{field_caption, icon_label, label, modal_frame};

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
							))
							.child(tab_button(
								&ctrl,
								SettingsTab::SystemPrompt,
								"settings-tab-system-prompt",
								Tabler::Message2,
								"システムプロンプト",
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
										{
											let ctrl = ctrl.clone();
											move || general_panel(&ctrl)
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
									))
									.child(when(
										{
											let ctrl = ctrl.clone();
											move || {
												ctrl.settings_tab.get() == SettingsTab::SystemPrompt
											}
										},
										{
											let ctrl = ctrl.clone();
											move || system_prompt_panel(&ctrl)
										},
									)),
							),
						),
					)
			})
		},
	)
}

/// The "全般" tab: the appearance, send key, mini models used for session
/// titles and Auto approval risk judgement, and automatic context
/// compression.
fn general_panel(ctrl: &Controller) -> impl IntoElement + use<> {
	let ctrl = ctrl.clone();
	view()
		.flex_col()
		.gap_3()
		.child(
			view()
				.flex_col()
				.gap_2()
				.child(label(Tabler::SunMoon, "テーマ"))
				.child(
					text("アプリの外観を選択します。システムは OS のライト/ダーク設定に従います。")
						.text_size(px(12.0))
						.text_color(move || theme().muted_foreground),
				)
				.child(dynamic({
					let ctrl = ctrl.clone();
					move || theme_select(&ctrl)
				})),
		)
		.child(
			view()
				.flex_col()
				.gap_2()
				.child(label(Tabler::Sparkles, "セッションタイトル"))
				.child(
					text("セッションタイトルを生成するミニモデルを選択します。未設定の場合は最初のユーザーメッセージから生成します。")
						.text_size(px(12.0))
						.text_color(move || theme().muted_foreground),
				)
				.child(dynamic({
					let ctrl = ctrl.clone();
					move || helper_model_select(&ctrl, HelperModelKind::Title)
				})),
		)
		.child(
			view()
				.flex_col()
				.gap_2()
				.child(label(Tabler::ShieldCheck, "承認判定モデル"))
				.child(
					text("「自動判断」の承認ポリシーで提案のリスクレベルを判定するミニモデルを選択します。未設定の場合は手動承認になります。")
						.text_size(px(12.0))
						.text_color(move || theme().muted_foreground),
				)
				.child(dynamic({
					let ctrl = ctrl.clone();
					move || helper_model_select(&ctrl, HelperModelKind::Judge)
				})),
		)
		.child(
			view()
				.flex_col()
				.gap_2()
				.child(label(Tabler::Keyboard, "送信キー"))
				.child(
					text("メッセージを送信するキーを選択します。どちらの設定でも Shift+Enter で改行できます。")
						.text_size(px(12.0))
						.text_color(move || theme().muted_foreground),
				)
				.child(dynamic({
					let ctrl = ctrl.clone();
					move || send_key_select(&ctrl)
				})),
		)
		.child(
			view()
				.flex_col()
				.gap_2()
				.child(label(Tabler::Fold, "自動圧縮"))
				.child(
					text("コンテキスト使用量が80%以上になったとき、ターン終了後に古い会話を自動で要約します。")
						.text_size(px(12.0))
						.text_color(move || theme().muted_foreground),
				)
				.child(dynamic({
					let ctrl = ctrl.clone();
					move || {
						let enabled = ctrl.auto_compact.get();
						let press_ctrl = ctrl.clone();
						segment_toggle_button("toggle-auto-compact", enabled, move || {
							press_ctrl.select_auto_compact(!press_ctrl.auto_compact.get_untracked());
						})
					}
				})),
		)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HelperModelKind {
	Title,
	Judge,
}

impl HelperModelKind {
	fn test_prefix(self) -> &'static str {
		match self {
			HelperModelKind::Title => "title-model",
			HelperModelKind::Judge => "judge-model",
		}
	}

	fn glyph(self) -> Icon {
		match self {
			HelperModelKind::Title => Tabler::Sparkles,
			HelperModelKind::Judge => Tabler::ShieldCheck,
		}
	}

	fn accessibility_label(self) -> &'static str {
		match self {
			HelperModelKind::Title => "タイトル生成モデル",
			HelperModelKind::Judge => "承認判定モデル",
		}
	}

	fn unset_label(self) -> &'static str {
		match self {
			HelperModelKind::Title => "使用しない（先頭のメッセージから生成）",
			HelperModelKind::Judge => "未設定（手動承認へフォールバック）",
		}
	}

	fn selected(self, ctrl: &Controller) -> Option<ModelChoice> {
		match self {
			HelperModelKind::Title => ctrl.title_model.get(),
			HelperModelKind::Judge => ctrl.judge_model.get(),
		}
	}

	fn set(self, ctrl: &Controller, selection: Option<ModelChoice>) {
		match self {
			HelperModelKind::Title => ctrl.select_title_model(selection),
			HelperModelKind::Judge => ctrl.select_judge_model(selection),
		}
	}
}

/// The appearance dropdown: system, light or dark.
fn theme_select(ctrl: &Controller) -> AnyElement {
	let items: Vec<SelectItem> = ThemeMode::ALL
		.iter()
		.map(|mode| SelectItem::new(mode.key(), mode.label()))
		.collect();
	let value_ctrl = ctrl.clone();
	let trigger_ctrl = ctrl.clone();
	let change_ctrl = ctrl.clone();
	select()
		.test_id("theme-select")
		.items(items)
		.value(move || Some(SharedString::from(value_ctrl.theme_mode.get().key())))
		.accessibility_label("テーマ")
		.trigger(
			view()
				.test_id("theme-trigger")
				.w_full()
				.flex_row()
				.items_center()
				.gap_2()
				.px_3()
				.py_2()
				.rounded_md()
				.border_1()
				.border_color(move || theme().border)
				.bg(move || theme().card)
				.text_color(move || theme().foreground)
				.child(icon(Tabler::SunMoon).size(px(14.0)))
				.child(
					text(move || trigger_ctrl.theme_mode.get().label())
						.text_size(px(12.0))
						.number_of_lines(1),
				)
				.child(icon(Tabler::ChevronDown).size(px(14.0))),
		)
		.render_item(|entry: &SelectEntry| text(entry.title.clone()))
		.popup_style(|style| {
			style
				.bg(move || theme().popover)
				.text_color(move || theme().popover_foreground)
				.border_1()
				.border_color(move || theme().border)
				.rounded_md()
				.p_1()
		})
		.on_change(move |value: &Option<SharedString>| {
			if let Some(value) = value
				&& let Some(mode) = ThemeMode::from_key(value)
			{
				change_ctrl.select_theme_mode(mode);
			}
		})
		.w_full()
		.into_element()
}

/// The send-key dropdown: Enter sends or Ctrl+Enter sends.
fn send_key_select(ctrl: &Controller) -> AnyElement {
	let items: Vec<SelectItem> = SendKey::ALL
		.iter()
		.map(|send_key| SelectItem::new(send_key.key(), send_key.label()))
		.collect();
	let value_ctrl = ctrl.clone();
	let trigger_ctrl = ctrl.clone();
	let change_ctrl = ctrl.clone();
	select()
		.test_id("send-key-select")
		.items(items)
		.value(move || Some(SharedString::from(value_ctrl.send_key.get().key())))
		.accessibility_label("送信キー")
		.trigger(
			view()
				.test_id("send-key-trigger")
				.w_full()
				.flex_row()
				.items_center()
				.gap_2()
				.px_3()
				.py_2()
				.rounded_md()
				.border_1()
				.border_color(move || theme().border)
				.bg(move || theme().card)
				.text_color(move || theme().foreground)
				.child(icon(Tabler::Keyboard).size(px(14.0)))
				.child(
					text(move || trigger_ctrl.send_key.get().label())
						.text_size(px(12.0))
						.number_of_lines(1),
				)
				.child(icon(Tabler::ChevronDown).size(px(14.0))),
		)
		.render_item(|entry: &SelectEntry| text(entry.title.clone()))
		.popup_style(|style| {
			style
				.bg(move || theme().popover)
				.text_color(move || theme().popover_foreground)
				.border_1()
				.border_color(move || theme().border)
				.rounded_md()
				.p_1()
		})
		.on_change(move |value: &Option<SharedString>| {
			if let Some(value) = value
				&& let Some(send_key) = SendKey::from_key(value)
			{
				change_ctrl.select_send_key(send_key);
			}
		})
		.w_full()
		.into_element()
}

const HELPER_MODEL_SEPARATOR: char = '\u{1f}';

fn helper_model_key(provider: &str, model: &str) -> String {
	format!("{provider}{HELPER_MODEL_SEPARATOR}{model}")
}

fn helper_model_select(ctrl: &Controller, kind: HelperModelKind) -> AnyElement {
	let profiles = ctrl.profiles.get();
	let selected = kind.selected(ctrl).filter(|choice| {
		profiles.iter().any(|profile| {
			profile.enabled
				&& profile.name == choice.provider
				&& profile.models.iter().any(|model| model == &choice.model)
		})
	});
	let mut items = vec![SelectItem::new("", kind.unset_label())];
	for profile in &profiles {
		if !profile.enabled {
			continue;
		}
		for model in &profile.models {
			items.push(
				SelectItem::new(helper_model_key(&profile.name, model), model.clone())
					.group(profile.name.clone()),
			);
		}
	}
	let selected_value = selected
		.as_ref()
		.map(|choice| SharedString::from(helper_model_key(&choice.provider, &choice.model)))
		.unwrap_or_else(|| SharedString::from(""));
	let label = selected
		.as_ref()
		.map(|choice| format!("{} / {}", choice.provider, choice.model))
		.unwrap_or_else(|| kind.unset_label().to_string());
	let change_ctrl = ctrl.clone();
	let prefix = kind.test_prefix();
	let glyph = kind.glyph();
	select()
		.test_id(&format!("{prefix}-select"))
		.items(items)
		.value(move || Some(selected_value.clone()))
		.accessibility_label(kind.accessibility_label())
		.searchable(true)
		.search_placeholder("モデルを検索")
		.search_accessibility_label(kind.accessibility_label())
		.search_test_id(format!("{prefix}-search"))
		.empty(
			text("一致するモデルがありません")
				.text_size(px(12.0))
				.text_color(move || theme().muted_foreground),
		)
		.trigger(
			view()
				.test_id(&format!("{prefix}-trigger"))
				.w_full()
				.flex_row()
				.items_center()
				.gap_2()
				.px_3()
				.py_2()
				.rounded_md()
				.border_1()
				.border_color(move || theme().border)
				.bg(move || theme().card)
				.text_color(move || theme().foreground)
				.child(icon(glyph).size(px(14.0)))
				.child(text(label).text_size(px(12.0)).number_of_lines(1))
				.child(icon(Tabler::ChevronDown).size(px(14.0))),
		)
		.render_item(|entry: &SelectEntry| text(entry.title.clone()))
		.render_group(|group: &SelectGroup| {
			view().px_2().py_1().w_full().child(
				text(group.title.clone())
					.text_size(px(11.0))
					.font_weight(FontWeight::SEMIBOLD)
					.text_color(move || theme().muted_foreground),
			)
		})
		.popup_style(|style| {
			style
				.bg(move || theme().popover)
				.text_color(move || theme().popover_foreground)
				.border_1()
				.border_color(move || theme().border)
				.rounded_md()
				.p_1()
		})
		.on_change(move |value: &Option<SharedString>| {
			let Some(value) = value else {
				return;
			};
			if value.is_empty() {
				kind.set(&change_ctrl, None);
			} else if let Some((provider, model)) = value.split_once(HELPER_MODEL_SEPARATOR) {
				kind.set(
					&change_ctrl,
					Some(ModelChoice {
						provider: provider.to_string(),
						model: model.to_string(),
					}),
				);
			}
		})
		.w_full()
		.into_element()
}

/// An on/off button for a system prompt segment.
fn segment_toggle_button<T: Fn() + 'static>(
	test_id: &str,
	enabled: bool,
	on_press: T,
) -> impl IntoElement + use<T> {
	let glyph = if enabled { Tabler::Check } else { Tabler::X };
	let label = if enabled { "オン" } else { "オフ" };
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

/// The "システムプロンプト" tab: built-in segments with on/off toggles and
/// user-defined segments with a title and content.
fn system_prompt_panel(ctrl: &Controller) -> impl IntoElement + use<> {
	let ctrl = ctrl.clone();
	view()
		.flex_col()
		.gap_3()
		.child(
			view()
				.flex_col()
				.gap_2()
				.child(label(Tabler::ListDetails, "デフォルトセグメント"))
				.child(
					text("基本の指示です。オン/オフを切り替えられます。")
						.text_size(px(12.0))
						.text_color(move || theme().muted_foreground),
				)
				.child(dynamic({
					let ctrl = ctrl.clone();
					move || {
						let settings = ctrl.prompt_settings.get();
						let mut column = view().flex_col().gap_2();
						for segment in system_prompt::DEFAULT_SEGMENTS {
							let enabled = settings.default_enabled(segment.id);
							let toggle_ctrl = ctrl.clone();
							let id = segment.id.to_string();
							column = column.child(
								view()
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
											.justify_between()
											.gap_2()
											.child(
												text(segment.title.to_string())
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
											.child(segment_toggle_button(
												&format!(
													"toggle-default-segment-{}",
													segment.id
												),
												enabled,
												move || {
													toggle_ctrl
														.toggle_default_prompt_segment(&id)
												},
											)),
									)
									.child(
										text(segment.content.to_string())
											.text_size(px(12.0))
											.text_color(move || {
												if enabled {
													theme().card_foreground
												} else {
													theme().muted_foreground
												}
											}),
									),
							);
						}
						column
					}
				})),
		)
		.child(
			view()
				.flex_col()
				.gap_2()
				.child(label(Tabler::Plus, "追加セグメント"))
				.child(
					text("タイトルと内容を入力して追加します。追加したセグメントもオン/オフを切り替えられます。")
						.text_size(px(12.0))
						.text_color(move || theme().muted_foreground),
				)
				.child(field_caption("タイトル"))
				.child(
					input()
						.test_id("system-prompt-title-input")
						.w_full()
						.value({
							let ctrl = ctrl.clone();
							move || ctrl.new_prompt_segment_title.get()
						})
						.placeholder("例: 応答言語")
						.on_change({
							let ctrl = ctrl.clone();
							move |value: &str| {
								ctrl.new_prompt_segment_title.set(value.to_string())
							}
						}),
				)
				.child(field_caption("内容"))
				.child(
					input()
						.test_id("system-prompt-content-input")
						.w_full()
						.multiline(true)
						.min_h(px(72.0))
						.value({
							let ctrl = ctrl.clone();
							move || ctrl.new_prompt_segment_content.get()
						})
						.placeholder("例: Reply in the user's language")
						.on_change({
							let ctrl = ctrl.clone();
							move |value: &str| {
								ctrl.new_prompt_segment_content.set(value.to_string())
							}
						}),
				)
				.child(
					view().flex_row().justify_end().child(
						button()
							.test_id("add-system-prompt-segment")
							.px_3()
							.py_2()
							.rounded_md()
							.bg(move || theme().primary)
							.on_press({
								let ctrl = ctrl.clone();
								move || ctrl.add_prompt_segment()
							})
							.child(icon_label(Tabler::Plus, "追加", move || {
								theme().primary_foreground
							})),
					),
				),
		)
		.child(dynamic({
			let ctrl = ctrl.clone();
			move || {
				let segments = ctrl.prompt_settings.get().segments;
				let mut column = view().flex_col().gap_2();
				if segments.is_empty() {
					return column.child(
						text("追加されたセグメントはありません。「Reply in the user's language」や「Don't ask too much」などを追加できます。")
							.text_size(px(12.0))
							.text_color(move || theme().muted_foreground),
					);
				}
				for (index, segment) in segments.into_iter().enumerate() {
					let enabled = segment.enabled;
					let toggle_ctrl = ctrl.clone();
					let remove_ctrl = ctrl.clone();
					column = column.child(
						view()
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
										view()
											.flex_1()
											.min_w_0()
											.flex_col()
											.gap_1()
											.child(
												text(segment.title)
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
												text(segment.content)
													.text_size(px(12.0))
													.text_color(move || {
														if enabled {
															theme().card_foreground
														} else {
															theme().muted_foreground
														}
													}),
											),
									)
									.child(segment_toggle_button(
										&format!("toggle-system-prompt-segment-{index}"),
										enabled,
										move || toggle_ctrl.toggle_prompt_segment(index),
									))
									.child(
										button()
											.test_id(&format!(
												"remove-system-prompt-segment-{index}"
											))
											.px_2()
											.py_2()
											.rounded_md()
											.border_1()
											.border_color(move || theme().border)
											.bg(move || theme().card)
											.on_press(move || {
												remove_ctrl.remove_prompt_segment(index)
											})
											.child(
												labeled_icon(Tabler::Trash, "削除")
													.size(px(14.0))
													.text_color(move || {
														theme().muted_foreground
													}),
											),
									),
							),
					);
				}
				column
			}
		}))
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
								true,
							));
						}
						for (index, profile) in profiles.iter().enumerate() {
							let edit_ctrl = ctrl.clone();
							let edit_name = profile.name.clone();
							let toggle_ctrl = ctrl.clone();
							let toggle_name = profile.name.clone();
							let enabled = profile.enabled;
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
										enabled,
									)))
									.child(segment_toggle_button(
										&format!("toggle-provider-{index}"),
										enabled,
										move || toggle_ctrl.toggle_provider(&toggle_name),
									))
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
						column = column.child(label(Tabler::Cpu, "モデル"));
						column = column.child(
							input()
								.test_id("provider-model-filter-input")
								.w_full()
								.placeholder("モデル名で絞り込み…")
								.value({
									let ctrl = ctrl.clone();
									move || ctrl.provider_model_filter.get()
								})
								.on_change({
									let ctrl = ctrl.clone();
									move |value: &str| {
										ctrl.provider_model_filter.set(value.to_string())
									}
								}),
						);
						column = column.child(dynamic({
							let ctrl = ctrl.clone();
							move || {
								let models = ctrl
									.selected_provider
									.get()
									.and_then(|name| {
										ctrl.profiles
											.get()
											.into_iter()
											.find(|p| p.name == name)
									})
									.map(|p| p.models)
									.unwrap_or_default();
								let selected_model = ctrl.selected_model.get();
								let filter =
									ctrl.provider_model_filter.get().trim().to_lowercase();
								let mut list = view().flex_col().gap_2();
								let mut shown = 0usize;
								for (index, model) in models.into_iter().enumerate() {
									if !filter.is_empty()
										&& !model.to_lowercase().contains(&filter)
									{
										continue;
									}
									shown += 1;
									let active = model == selected_model;
									let model_ctrl = ctrl.clone();
									let pressed_model = model.clone();
									list = list.child(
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
								if shown == 0 {
									list = list.child(
										text("一致するモデルがありません")
											.text_size(px(12.0))
											.text_color(move || theme().muted_foreground),
									);
								}
								list
							}
						}));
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
	enabled: bool,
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
			} else if enabled {
				theme().card
			} else {
				theme().muted
			}
		})
		.on_press({
			let ctrl = ctrl.clone();
			move || ctrl.select_provider(name.clone())
		})
		.child(icon_label(glyph, label, move || {
			if ctrl.selected_provider.get() == selection_for_color {
				theme().primary_foreground
			} else if enabled {
				theme().foreground
			} else {
				theme().muted_foreground
			}
		}))
}
