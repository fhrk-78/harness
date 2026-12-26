//! The "全般" tab: helper models for session titles and Auto approval
//! judgement, the send key, automatic context compression and response
//! notifications.

use nsh_base::{SelectEntry, SelectGroup, SelectItem, select, theme};
use nsh_core::prelude::*;
use nsh_icon_tabler::{Icon, Tabler, icon};

use crate::core::settings::{ModelChoice, SendKey};

use super::super::controller::Controller;
use super::super::widgets::label;
use super::segment_toggle_button;
pub(super) fn general_panel(ctrl: &Controller) -> impl IntoElement + use<> {
	let ctrl = ctrl.clone();
	view()
		.flex_col()
		.gap_3()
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
				}))
				.child(send_key_note()),
		)
		.child(
			view()
				.flex_col()
				.gap_2()
				.child(label(Tabler::Fold, "自動圧縮"))
				.child(
					text("モデルのコンテキスト上限が取得できるとき、コンテキスト使用量が80%以上になったらターン終了後に古い会話を自動で要約します。")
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
		.child(
			view()
				.flex_col()
				.gap_2()
				.child(label(Tabler::Bell, "レスポンス通知"))
				.child(
					text("エージェントの応答が完了したとき、OS の通知で知らせます。TUI では通知されません。")
						.text_size(px(12.0))
						.text_color(move || theme().muted_foreground),
				)
				.child(dynamic({
					let ctrl = ctrl.clone();
					move || {
						let enabled = ctrl.notify_response.get();
						let press_ctrl = ctrl.clone();
						segment_toggle_button("toggle-notify-response", enabled, move || {
							press_ctrl
								.select_notify_response(!press_ctrl.notify_response.get_untracked());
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

/// A note under the send-key selector in the terminal (TUI) idiom where
/// Ctrl+Enter cannot be distinguished reliably.
fn send_key_note() -> AnyElement {
	if !Controller::is_terminal_idiom() {
		return view().into_element();
	}
	view()
		.child(
			text("TUI では Ctrl+Enter を区別できないため、Enter で送信します。")
				.text_size(px(11.0))
				.text_color(move || theme().muted_foreground),
		)
		.into_element()
}

/// The send-key dropdown: Enter sends or Ctrl+Enter sends (disabled in TUI).
fn send_key_select(ctrl: &Controller) -> AnyElement {
	let terminal = Controller::is_terminal_idiom();
	let items: Vec<SelectItem> = SendKey::ALL
		.iter()
		.map(|&send_key| {
			let available = !terminal || send_key.available_in_terminal();
			let label = if available {
				send_key.label().to_string()
			} else {
				format!("{}（TUI では利用不可）", send_key.label())
			};
			SelectItem::new(send_key.key(), label).disabled(!available)
		})
		.collect();
	let value_ctrl = ctrl.clone();
	let trigger_ctrl = ctrl.clone();
	let change_ctrl = ctrl.clone();
	select()
		.test_id("send-key-select")
		.items(items)
		.value(move || Some(SharedString::from(value_ctrl.effective_send_key().key())))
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
					text(move || trigger_ctrl.effective_send_key().label())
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
				&& (!terminal || send_key.available_in_terminal())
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
	let providers = ctrl.enabled_provider_models();
	let selected = kind.selected(ctrl).filter(|choice| {
		providers.iter().any(|provider| {
			provider.key == choice.provider
				&& provider.models.iter().any(|model| model == &choice.model)
		})
	});
	let mut items = vec![SelectItem::new("", kind.unset_label())];
	for provider in &providers {
		let key = provider.key.as_str();
		let group = provider.label.clone();
		for model in &provider.models {
			items.push(
				SelectItem::new(helper_model_key(key, model), model.clone()).group(group.clone()),
			);
		}
	}
	let selected_value = selected
		.as_ref()
		.map(|choice| SharedString::from(helper_model_key(&choice.provider, &choice.model)))
		.unwrap_or_else(|| SharedString::from(""));
	let label = selected
		.as_ref()
		.map(|choice| {
			format!(
				"{} / {}",
				ctrl.provider_label(&choice.provider),
				choice.model
			)
		})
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
