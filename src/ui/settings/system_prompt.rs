//! The "システムプロンプト" tab: built-in prompt segments with on/off
//! toggles and user-added segments with a title and content.

use nsh_base::{button, input, theme};
use nsh_core::prelude::*;
use nsh_icon_tabler::{Tabler, labeled_icon};

use crate::core::system_prompt;

use super::super::controller::Controller;
use super::super::widgets::{field_caption, icon_label, label};
use super::segment_toggle_button;
/// The "システムプロンプト" tab: built-in segments with on/off toggles and
/// user-defined segments with a title and content.
pub(super) fn system_prompt_panel(ctrl: &Controller) -> impl IntoElement + use<> {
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
