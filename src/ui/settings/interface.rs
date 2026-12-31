//! The "インターフェイス" tab: the appearance (theme) and the custom UI /
//! code fonts and text sizes.

use nsh_base::{SelectEntry, SelectGroup, SelectItem, input, select, theme};
use nsh_core::prelude::*;
use nsh_icon_tabler::{Tabler, icon};

use crate::core::localization::{self, Translation};
use crate::core::settings::ThemeMode;

use super::super::controller::Controller;
use super::super::widgets::{field_caption, label, label_key};
pub(super) fn interface_panel(ctrl: &Controller) -> impl IntoElement + use<> {
	let ctrl = ctrl.clone();
	view()
		.flex_col()
		.gap_3()
		.child(
			view()
				.flex_col()
				.gap_2()
				.child(label_key(Tabler::Language, "settings.interface.language"))
				.child(
					text(move || t!("settings.interface.language_description"))
						.text_size(px(12.0))
						.text_color(move || theme().muted_foreground),
				)
				.child(dynamic({
					let ctrl = ctrl.clone();
					move || language_select(&ctrl)
				})),
		)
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
				.child(label(Tabler::Typography, "UI フォント"))
				.child(
					text("アプリの文字に使うフォントです。カンマ区切りでフォールバックを指定でき、空欄なら従来のフォントのままです。文字サイズは pt で、空欄なら OS の文字サイズに従います。")
						.text_size(px(12.0))
						.text_color(move || theme().muted_foreground),
				)
				.child(field_caption("フォントファミリー（フォールバックもカンマ区切り）"))
				.child(
					input()
						.test_id("ui-font-family-input")
						.w_full()
						.placeholder("例: Inter, 'Noto Sans JP', sans-serif")
						.value({
							let ctrl = ctrl.clone();
							move || ctrl.ui_font_family_draft.get()
						})
						.on_change({
							let ctrl = ctrl.clone();
							move |value: &str| {
								ctrl.ui_font_family_draft.set(value.to_string())
							}
						})
						.on_blur({
							let ctrl = ctrl.clone();
							move || ctrl.commit_ui_font_family()
						})
						.on_submit({
							let ctrl = ctrl.clone();
							move |_: &str| ctrl.commit_ui_font_family()
						}),
				)
				.child(field_caption("文字サイズ (pt)"))
				.child(
					input()
						.test_id("ui-font-size-input")
						.w_full()
						.placeholder("既定 (14)")
						.value({
							let ctrl = ctrl.clone();
							move || ctrl.ui_font_size_draft.get()
						})
						.on_change({
							let ctrl = ctrl.clone();
							move |value: &str| ctrl.set_ui_font_size_draft(value.to_string())
						})
						.on_blur({
							let ctrl = ctrl.clone();
							move || ctrl.commit_ui_font_size()
						})
						.on_submit({
							let ctrl = ctrl.clone();
							move |_: &str| ctrl.commit_ui_font_size()
						}),
				)
				.child(dynamic({
					let ctrl = ctrl.clone();
					move || font_error(ctrl.ui_font_size_error.get(), "ui-font-size-error")
				})),
		)
		.child(
			view()
				.flex_col()
				.gap_2()
				.child(label(Tabler::Code, "コードフォント"))
				.child(
					text("Markdown のコードブロック・インラインコードと差分ビューに使うフォントです。カンマ区切りでフォールバックを指定でき、空欄なら従来のフォントのままです。文字サイズは pt で、空欄なら 13pt のままです。")
						.text_size(px(12.0))
						.text_color(move || theme().muted_foreground),
				)
				.child(field_caption("フォントファミリー（フォールバックもカンマ区切り）"))
				.child(
					input()
						.test_id("code-font-family-input")
						.w_full()
						.placeholder("例: 'JetBrains Mono', Consolas, monospace")
						.value({
							let ctrl = ctrl.clone();
							move || ctrl.code_font_family_draft.get()
						})
						.on_change({
							let ctrl = ctrl.clone();
							move |value: &str| {
								ctrl.code_font_family_draft.set(value.to_string())
							}
						})
						.on_blur({
							let ctrl = ctrl.clone();
							move || ctrl.commit_code_font_family()
						})
						.on_submit({
							let ctrl = ctrl.clone();
							move |_: &str| ctrl.commit_code_font_family()
						}),
				)
				.child(field_caption("文字サイズ (pt)"))
				.child(
					input()
						.test_id("code-font-size-input")
						.w_full()
						.placeholder("既定 (13)")
						.value({
							let ctrl = ctrl.clone();
							move || ctrl.code_font_size_draft.get()
						})
						.on_change({
							let ctrl = ctrl.clone();
							move |value: &str| ctrl.set_code_font_size_draft(value.to_string())
						})
						.on_blur({
							let ctrl = ctrl.clone();
							move || ctrl.commit_code_font_size()
						})
						.on_submit({
							let ctrl = ctrl.clone();
							move |_: &str| ctrl.commit_code_font_size()
						}),
				)
				.child(dynamic({
					let ctrl = ctrl.clone();
					move || font_error(ctrl.code_font_size_error.get(), "code-font-size-error")
				})),
		)
}

/// A font-size validation error shown under its input (`None`: nothing).
fn font_error(error: Option<String>, test_id: &'static str) -> AnyElement {
	match error {
		Some(error) => text(format!("エラー: {error}"))
			.test_id(test_id)
			.text_size(px(12.0))
			.text_color(move || theme().destructive)
			.into_element(),
		None => view().into_element(),
	}
}

/// The language dropdown: the language the app shows its text in, with
/// the human translations and the machine translations in separate
/// sections, plus a first entry that follows the user's preferred
/// languages again.
fn language_select(ctrl: &Controller) -> AnyElement {
	let languages = ctrl.language_options();
	let mut items: Vec<SelectItem> = vec![SelectItem::new(
		FOLLOW_SYSTEM_VALUE,
		t!("settings.language.follow_system"),
	)];
	for kind in Translation::ALL {
		for language in &languages {
			if language.translation != *kind {
				continue;
			}
			items.push(
				SelectItem::new(language.tag.clone(), language.display_name().to_string())
					.group(t!(kind.group_key())),
			);
		}
	}
	let value_ctrl = ctrl.clone();
	let trigger_ctrl = ctrl.clone();
	let change_ctrl = ctrl.clone();
	select()
		.test_id("language-select")
		.items(items)
		.value(move || {
			Some(SharedString::from(
				value_ctrl
					.language
					.get()
					.filter(|tag| localization::is_available(tag, &available_locales()))
					.unwrap_or_else(|| FOLLOW_SYSTEM_VALUE.to_string()),
			))
		})
		.accessibility_label(t!("settings.interface.language"))
		.searchable(true)
		.search_placeholder(t!("settings.language.search"))
		.search_accessibility_label(t!("settings.language.search"))
		.search_test_id("language-search")
		.empty(
			text(move || t!("settings.language.empty"))
				.text_size(px(12.0))
				.text_color(move || theme().muted_foreground),
		)
		.trigger(
			view()
				.test_id("language-trigger")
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
				.child(icon(Tabler::Language).size(px(14.0)))
				.child(
					text(move || trigger_ctrl.language_trigger_label())
						.text_size(px(12.0))
						.number_of_lines(1),
				)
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
			if value.as_ref() == FOLLOW_SYSTEM_VALUE {
				change_ctrl.select_language(None);
			} else {
				change_ctrl.select_language(Some(value.to_string()));
			}
		})
		.w_full()
		.into_element()
}

/// The selector value of the "follow the user's languages" entry (cannot
/// clash with a language tag: tags never start with `@`).
const FOLLOW_SYSTEM_VALUE: &str = "@system";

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
