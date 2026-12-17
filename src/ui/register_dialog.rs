//! The provider registration dialog.

use nsh_base::{button, dialog, input, theme};
use nsh_core::prelude::*;
use nsh_icon_tabler::{Tabler, icon, labeled_icon};

use super::controller::Controller;
use super::widgets::{field_caption, icon_label};

/// The provider registration dialog, shown over the app while its signal is
/// open. It dims the app and centers a panel holding the four fields, the
/// error message and the cancel/register buttons.
pub(super) fn register_dialog(ctrl: &Controller) -> impl IntoElement {
	let ctrl = ctrl.clone();
	when(
		move || ctrl.show_register.get(),
		move || {
			let close_ctrl = ctrl.clone();
			let cancel_ctrl = ctrl.clone();
			let submit_ctrl = ctrl.clone();
			dialog()
				.label("プロバイダを登録")
				.animation(ModalAnimation::Fade)
				.child(
					view()
						.w(move || Length::from(window().width))
						.h(move || Length::from(window().height))
						.flex_col()
						.items_center()
						.justify_center()
						.bg(rgba(0x00000073))
						.backdrop_blur(px(12.0))
						.on_press(|| {})
						.child(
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
										.child(icon_label(
											Tabler::Plus,
											"プロバイダを登録",
											move || theme().foreground,
										))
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
														.text_color(move || {
															theme().muted_foreground
														}),
												),
										),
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
													move |value: &str| {
														ctrl.new_name.set(value.to_string())
													}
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
													move |value: &str| {
														ctrl.new_base_url.set(value.to_string())
													}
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
													move |value: &str| {
														ctrl.new_token.set(value.to_string())
													}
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
																let busy =
																	ctrl.fetching_models.get();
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
																	.child(
																		icon(glyph).size(px(14.0)),
																	)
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
													move |value: &str| {
														ctrl.new_models.set(value.to_string())
													}
												}),
										),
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
												format!(
													"エラー: {}",
													ctrl.error.get().unwrap_or_default()
												)
											})
											.text_size(px(12.0))
											.text_color(move || theme().destructive)
										}
									},
								))
								.child(
									view()
										.flex_row()
										.justify_end()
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
												.child(icon_label(
													Tabler::X,
													"キャンセル",
													move || theme().foreground,
												)),
										)
										.child(
											button()
												.test_id("register-provider")
												.px_4()
												.py_2()
												.rounded_md()
												.bg(move || theme().primary)
												.on_press(move || submit_ctrl.register_provider())
												.child(icon_label(
													Tabler::Check,
													"登録",
													move || theme().primary_foreground,
												)),
										),
								),
						),
				)
		},
	)
}
