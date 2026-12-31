//! The "インターフェイス" tab: the appearance (theme) and the custom UI /
//! code fonts and text sizes.

use nsh_base::{SelectEntry, SelectItem, input, select, theme};
use nsh_core::prelude::*;
use nsh_icon_tabler::{Tabler, icon};

use crate::core::localization;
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
				.child(label(Tabler::SunMoon, move || t!("interface.theme")))
				.child(
					text(move || t!("interface.theme_description"))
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
				.child(label(Tabler::Typography, move || t!("interface.ui_font")))
				.child(
					text(move || t!("interface.ui_font_description"))
						.text_size(px(12.0))
						.text_color(move || theme().muted_foreground),
				)
				.child(field_caption(move || t!("interface.font_family_label")))
				.child(
					input()
						.test_id("ui-font-family-input")
						.w_full()
						.placeholder(move || t!("interface.ui_font_family_placeholder"))
						.value({
							let ctrl = ctrl.clone();
							move || ctrl.ui_font_family_draft.get()
						})
						.on_change({
							let ctrl = ctrl.clone();
							move |value: &str| ctrl.ui_font_family_draft.set(value.to_string())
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
				.child(field_caption(move || t!("interface.font_size_label")))
				.child(
					input()
						.test_id("ui-font-size-input")
						.w_full()
						.placeholder(move || t!("interface.ui_font_size_placeholder"))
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
				.child(label(Tabler::Code, move || t!("interface.code_font")))
				.child(
					text(move || t!("interface.code_font_description"))
						.text_size(px(12.0))
						.text_color(move || theme().muted_foreground),
				)
				.child(field_caption(move || t!("interface.font_family_label")))
				.child(
					input()
						.test_id("code-font-family-input")
						.w_full()
						.placeholder(move || t!("interface.code_font_family_placeholder"))
						.value({
							let ctrl = ctrl.clone();
							move || ctrl.code_font_family_draft.get()
						})
						.on_change({
							let ctrl = ctrl.clone();
							move |value: &str| ctrl.code_font_family_draft.set(value.to_string())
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
				.child(field_caption(move || t!("interface.font_size_label")))
				.child(
					input()
						.test_id("code-font-size-input")
						.w_full()
						.placeholder(move || t!("interface.code_font_size_placeholder"))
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
		Some(error) => text(t!("common.error", error = error))
			.test_id(test_id)
			.text_size(px(12.0))
			.text_color(move || theme().destructive)
			.into_element(),
		None => view().into_element(),
	}
}

/// The language dropdown: the language the app shows its text in, plus a
/// first entry that follows the user's preferred languages again.
fn language_select(ctrl: &Controller) -> AnyElement {
	let languages = ctrl.language_options();
	let mut items: Vec<SelectItem> = vec![SelectItem::new(
		FOLLOW_SYSTEM_VALUE,
		t!("settings.language.follow_system"),
	)];
	for language in &languages {
		items.push(SelectItem::new(
			language.tag.clone(),
			language.display_name().to_string(),
		));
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
pub(in crate::ui) fn theme_select(ctrl: &Controller) -> AnyElement {
	let items: Vec<SelectItem> = ThemeMode::ALL
		.iter()
		.map(|mode| SelectItem::new(mode.key(), t!(mode.label_key())))
		.collect();
	let value_ctrl = ctrl.clone();
	let trigger_ctrl = ctrl.clone();
	let change_ctrl = ctrl.clone();
	select()
		.test_id("theme-select")
		.items(items)
		.value(move || Some(SharedString::from(value_ctrl.theme_mode.get().key())))
		.accessibility_label(t!("interface.theme"))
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
					text(move || t!(trigger_ctrl.theme_mode.get().label_key()))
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
