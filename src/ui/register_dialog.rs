//! The provider registration/edit dialog and the delete confirmation dialog.

use nsh_base::{SelectEntry, SelectItem, button, input, select, theme};
use nsh_core::prelude::*;
use nsh_icon_tabler::{Tabler, icon, labeled_icon};

use crate::providers::{ProviderApi, ProviderPreset};

use super::controller::Controller;
use super::widgets::{field_caption, icon_label, modal_frame};

/// The provider preset dropdown: choosing one fills the name and base URL.
fn preset_select(ctrl: &Controller) -> AnyElement {
	let items: Vec<SelectItem> = ProviderPreset::ALL
		.iter()
		.map(|preset| SelectItem::new(preset.key(), preset.label()))
		.collect();
	let value_ctrl = ctrl.clone();
	let trigger_ctrl = ctrl.clone();
	let change_ctrl = ctrl.clone();
	select()
		.test_id("provider-preset-select")
		.items(items)
		.value(move || Some(SharedString::from(value_ctrl.new_preset.get().key())))
		.accessibility_label("プロバイダ")
		.trigger(
			view()
				.test_id("provider-preset-trigger")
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
				.child(icon(Tabler::Plug).size(px(14.0)))
				.child(
					text(move || trigger_ctrl.new_preset.get().label())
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
				&& let Some(preset) = ProviderPreset::from_key(value)
			{
				change_ctrl.select_provider_preset(preset);
			}
		})
		.w_full()
		.into_element()
}

/// The API kind dropdown. Only OpenAI Compatible is available for now;
/// future API families can be added to [`ProviderApi::ALL`].
fn api_select(ctrl: &Controller) -> AnyElement {
	let items: Vec<SelectItem> = ProviderApi::ALL
		.iter()
		.map(|api| SelectItem::new(api.key(), api.label()))
		.collect();
	let value_ctrl = ctrl.clone();
	let trigger_ctrl = ctrl.clone();
	let change_ctrl = ctrl.clone();
	select()
		.test_id("provider-api-select")
		.items(items)
		.value(move || Some(SharedString::from(value_ctrl.new_api.get().key())))
		.accessibility_label("API の種類")
		.trigger(
			view()
				.test_id("provider-api-trigger")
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
				.child(icon(Tabler::Api).size(px(14.0)))
				.child(
					text(move || trigger_ctrl.new_api.get().label())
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
				&& let Some(api) = ProviderApi::from_key(value)
			{
				change_ctrl.new_api.set(api);
			}
		})
		.w_full()
		.into_element()
}

/// The provider registration dialog, shown over the app while its signal is
/// open. It dims the app and centers a panel holding the fields, the error
/// message and the cancel/register (or delete/cancel/save when editing)
/// buttons.
pub(super) fn register_dialog(ctrl: &Controller) -> impl IntoElement {
	let ctrl = ctrl.clone();
	when(
		move || ctrl.show_register.get(),
		move || {
			let close_ctrl = ctrl.clone();
			let cancel_ctrl = ctrl.clone();
			let submit_ctrl = ctrl.clone();
			let delete_ctrl = ctrl.clone();
			let editing = ctrl.editing_provider.get_untracked();
			let title = if editing.is_some() {
				"プロバイダを編集"
			} else {
				"プロバイダを登録"
			};
			let title_icon = if editing.is_some() {
				Tabler::Pencil
			} else {
				Tabler::Plus
			};
			let submit_label = if editing.is_some() {
				"保存"
			} else {
				"登録"
			};

			let mut footer = view().flex_row().items_center().justify_between();
			if editing.is_some() {
				footer = footer.child(
					button()
						.test_id("delete-provider")
						.px_4()
						.py_2()
						.rounded_md()
						.bg(move || theme().destructive)
						.on_press(move || delete_ctrl.ask_delete_provider())
						.child(icon_label(Tabler::Trash, "削除", move || {
							AdaptiveColor::rgb(0xffffff, 0xffffff)
						})),
				);
			} else {
				footer = footer.child(view());
			}
			footer = footer.child(
				view()
					.flex_row()
					.gap_2()
					.child(
						button()
							.test_id("cancel-register-provider")
							.px_4()
							.py_2()
							.rounded_md()
							.border_1()
							.border_color(move || theme().border)
							.bg(move || theme().card)
							.on_press(move || cancel_ctrl.close_register())
							.child(icon_label(Tabler::X, "キャンセル", move || {
								theme().foreground
							})),
					)
					.child(
						button()
							.test_id("register-provider")
							.px_4()
							.py_2()
							.rounded_md()
							.bg(move || theme().primary)
							.on_press(move || submit_ctrl.register_provider())
							.child(icon_label(Tabler::Check, submit_label, move || {
								theme().primary_foreground
							})),
					),
			);

			modal_frame(title, {
				view()
					.test_id("register-dialog")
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
							.child(icon_label(title_icon, title, move || theme().foreground))
							.child(
								button()
									.test_id("close-register-dialog")
									.px_2()
									.py_2()
									.rounded_md()
									.on_press(move || close_ctrl.close_register())
									.child(
										labeled_icon(Tabler::X, "閉じる")
											.size(px(16.0))
											.text_color(move || theme().muted_foreground),
									),
							),
					)
					.child(
						view()
							.flex_col()
							.gap_1()
							.child(field_caption("プロバイダ"))
							.child(preset_select(&ctrl)),
					)
					.child(
						view()
							.flex_col()
							.gap_1()
							.child(field_caption("名前"))
							.child(
								input()
									.test_id("provider-name-input")
									.w_full()
									.value({
										let ctrl = ctrl.clone();
										move || ctrl.new_name.get()
									})
									.placeholder("例: Local")
									.on_change({
										let ctrl = ctrl.clone();
										move |value: &str| ctrl.new_name.set(value.to_string())
									}),
							),
					)
					.child(
						view()
							.flex_col()
							.gap_1()
							.child(field_caption("ベースURL"))
							.child(
								input()
									.test_id("provider-base-url-input")
									.w_full()
									.value({
										let ctrl = ctrl.clone();
										move || ctrl.new_base_url.get()
									})
									.placeholder("https://api.openai.com/v1")
									.on_change({
										let ctrl = ctrl.clone();
										move |value: &str| ctrl.new_base_url.set(value.to_string())
									}),
							),
					)
					.child(
						view()
							.flex_col()
							.gap_1()
							.child(field_caption("トークン (空でも可)"))
							.child(
								input()
									.test_id("provider-token-input")
									.w_full()
									.value({
										let ctrl = ctrl.clone();
										move || ctrl.new_token.get()
									})
									.placeholder("Bearer トークン")
									.on_change({
										let ctrl = ctrl.clone();
										move |value: &str| ctrl.new_token.set(value.to_string())
									}),
							),
					)
					.child(
						view()
							.flex_col()
							.gap_1()
							.child(
								view()
									.flex_row()
									.items_center()
									.justify_between()
									.child(field_caption("モデル名 (カンマ区切り)"))
									.child(
										button()
											.test_id("fetch-models")
											.px_2()
											.py_2()
											.rounded_md()
											.border_1()
											.border_color(move || theme().border)
											.bg(move || theme().card)
											.on_press({
												let ctrl = ctrl.clone();
												move || ctrl.fetch_models()
											})
											.child(dynamic({
												let ctrl = ctrl.clone();
												move || {
													let busy = ctrl.fetching_models.get();
													let glyph = if busy {
														Tabler::Loader2
													} else {
														Tabler::Refresh
													};
													view()
														.flex_row()
														.items_center()
														.gap_2()
														.text_color(move || {
															if busy {
																theme().muted_foreground
															} else {
																theme().foreground
															}
														})
														.child(icon(glyph).size(px(14.0)))
														.child(text(if busy {
															"取得中…"
														} else {
															"モデルを取得"
														}))
												}
											})),
									),
							)
							.child(
								input()
									.test_id("provider-models-input")
									.w_full()
									.value({
										let ctrl = ctrl.clone();
										move || ctrl.new_models.get()
									})
									.placeholder("gpt-4o-mini, gpt-4o")
									.on_change({
										let ctrl = ctrl.clone();
										move |value: &str| ctrl.new_models.set(value.to_string())
									}),
							),
					)
					.child(
						view()
							.flex_col()
							.gap_1()
							.child(field_caption("API の種類"))
							.child(api_select(&ctrl)),
					)
					.child(when(
						{
							let ctrl = ctrl.clone();
							move || ctrl.error.get().is_some()
						},
						{
							let ctrl = ctrl.clone();
							move || {
								text(move || {
									format!("エラー: {}", ctrl.error.get().unwrap_or_default())
								})
								.text_size(px(12.0))
								.text_color(move || theme().destructive)
							}
						},
					))
					.child(footer)
			})
		},
	)
}

/// The delete confirmation dialog, using the same modal frame as the
/// registration dialog.
pub(super) fn confirm_delete_dialog(ctrl: &Controller) -> impl IntoElement {
	let ctrl = ctrl.clone();
	when(
		move || ctrl.confirm_delete.get().is_some(),
		move || {
			let name = ctrl.confirm_delete.get_untracked().unwrap_or_default();
			let close_ctrl = ctrl.clone();
			let cancel_ctrl = ctrl.clone();
			let confirm_ctrl = ctrl.clone();
			modal_frame("プロバイダを削除", {
				view()
					.test_id("confirm-delete-dialog")
					.w(px(420.0))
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
								Tabler::AlertTriangle,
								"プロバイダを削除",
								move || theme().foreground,
							))
							.child(
								button()
									.test_id("close-confirm-delete-dialog")
									.px_2()
									.py_2()
									.rounded_md()
									.on_press(move || close_ctrl.cancel_delete_provider())
									.child(
										labeled_icon(Tabler::X, "閉じる")
											.size(px(16.0))
											.text_color(move || theme().muted_foreground),
									),
							),
					)
					.child(
						text(format!("「{name}」を削除しますか？"))
							.text_size(px(14.0))
							.font_weight(FontWeight::SEMIBOLD),
					)
					.child(
						text("この操作は取り消せません。")
							.text_size(px(12.0))
							.text_color(move || theme().muted_foreground),
					)
					.child(
						view()
							.flex_row()
							.justify_end()
							.gap_2()
							.child(
								button()
									.test_id("cancel-delete-provider")
									.px_4()
									.py_2()
									.rounded_md()
									.border_1()
									.border_color(move || theme().border)
									.bg(move || theme().card)
									.on_press(move || cancel_ctrl.cancel_delete_provider())
									.child(icon_label(Tabler::X, "キャンセル", move || {
										theme().foreground
									})),
							)
							.child(
								button()
									.test_id("confirm-delete-provider")
									.px_4()
									.py_2()
									.rounded_md()
									.bg(move || theme().destructive)
									.on_press(move || confirm_ctrl.confirm_delete_provider())
									.child(icon_label(Tabler::Trash, "削除する", move || {
										AdaptiveColor::rgb(0xffffff, 0xffffff)
									})),
							),
					)
			})
		},
	)
}
