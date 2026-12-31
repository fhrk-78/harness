//! The "全般" tab: helper models for session titles and Auto approval
//! judgement, the send key, automatic context compression and response
//! notifications.

use nsh_base::{SelectEntry, SelectGroup, SelectItem, select, theme};
use nsh_core::prelude::*;
use nsh_icon_tabler::{Icon, Tabler, icon};

use crate::core::settings::{ModelChoice, SendKey};

use super::super::controller::Controller;
use super::super::widgets::label_key;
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
				.child(label_key(Tabler::Sparkles, "general.title_model"))
				.child(
					text(move || t!("general.title_model_description"))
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
				.child(label_key(Tabler::ShieldCheck, "general.judge_model"))
				.child(
					text(move || t!("general.judge_model_description"))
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
				.child(label_key(Tabler::Keyboard, "general.send_key"))
				.child(
					text(move || t!("general.send_key_description"))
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
				.child(label_key(Tabler::Fold, "general.auto_compact"))
				.child(
					text(move || t!("general.auto_compact_description"))
						.text_size(px(12.0))
						.text_color(move || theme().muted_foreground),
				)
				.child(dynamic({
					let ctrl = ctrl.clone();
					move || {
						let enabled = ctrl.auto_compact.get();
						let press_ctrl = ctrl.clone();
						segment_toggle_button("toggle-auto-compact", enabled, move || {
							press_ctrl
								.select_auto_compact(!press_ctrl.auto_compact.get_untracked());
						})
					}
				})),
		)
		.child(
			view()
				.flex_col()
				.gap_2()
				.child(label_key(Tabler::Bell, "general.notify_response"))
				.child(
					text(move || t!("general.notify_response_description"))
						.text_size(px(12.0))
						.text_color(move || theme().muted_foreground),
				)
				.child(dynamic({
					let ctrl = ctrl.clone();
					move || {
						let enabled = ctrl.notify_response.get();
						let press_ctrl = ctrl.clone();
						segment_toggle_button("toggle-notify-response", enabled, move || {
							press_ctrl.select_notify_response(
								!press_ctrl.notify_response.get_untracked(),
							);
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

	fn accessibility_label_key(self) -> &'static str {
		match self {
			HelperModelKind::Title => "general.title_model_a11y",
			HelperModelKind::Judge => "general.judge_model_a11y",
		}
	}

	fn unset_label_key(self) -> &'static str {
		match self {
			HelperModelKind::Title => "general.title_model_unset",
			HelperModelKind::Judge => "general.judge_model_unset",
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
			text(move || t!("general.send_key_tui_note"))
				.text_size(px(11.0))
				.text_color(move || theme().muted_foreground),
		)
		.into_element()
}

/// The send-key dropdown: Enter sends or Ctrl+Enter sends (disabled in TUI).
pub(in crate::ui) fn send_key_select(ctrl: &Controller) -> AnyElement {
	let terminal = Controller::is_terminal_idiom();
	let items: Vec<SelectItem> = SendKey::ALL
		.iter()
		.map(|&send_key| {
			let available = !terminal || send_key.available_in_terminal();
			let label = if available {
				t!(send_key.label_key())
			} else {
				let label = t!(send_key.label_key());
				t!("general.send_key_unavailable", label = label)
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
		.accessibility_label(t!("general.send_key"))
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
					text(move || t!(trigger_ctrl.effective_send_key().label_key()))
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
	let mut items = vec![SelectItem::new("", t!(kind.unset_label_key()))];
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
		.unwrap_or_else(|| t!(kind.unset_label_key()));
	let change_ctrl = ctrl.clone();
	let prefix = kind.test_prefix();
	let glyph = kind.glyph();
	let accessibility_label = t!(kind.accessibility_label_key());
	let search_accessibility_label = t!(kind.accessibility_label_key());
	select()
		.test_id(&format!("{prefix}-select"))
		.items(items)
		.value(move || Some(selected_value.clone()))
		.accessibility_label(accessibility_label)
		.searchable(true)
		.search_placeholder(t!("general.model_search"))
		.search_accessibility_label(search_accessibility_label)
		.search_test_id(format!("{prefix}-search"))
		.empty(
			text(move || t!("general.model_no_match"))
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
