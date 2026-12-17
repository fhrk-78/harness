//! The chat column: the conversation thread, composer and controls.

use nsh_base::text_view::{MarkdownOptions, text_view};
use nsh_base::{button, input, theme};
use nsh_core::prelude::*;
use nsh_icon_tabler::{Tabler, icon};

use crate::agent::ProviderMessage;
use crate::workspace::ProposalStatus;

use super::controller::Controller;
use super::widgets::{icon_label, tool_icon, truncate};

/// The chat column: thread, composer and controls.
pub(super) fn chat_pane(ctrl: &Controller) -> impl IntoElement {
	let ctrl = ctrl.clone();
	let thread_ref = element_ref();
	{
		let ctrl = ctrl.clone();
		effect(move || {
			ctrl.conversation.get();
			thread_ref.scroll_to_end(false);
		});
	}
	view()
		.flex_1()
		.h_full()
		.flex_col()
		.min_w_0()
		.child(
			view()
				.flex_row()
				.items_center()
				.justify_between()
				.px_4()
				.py_3()
				.border_b_1()
				.border_color(move || theme().border)
				.child(icon_label(Tabler::MessageDots, "チャット", move || {
					theme().foreground
				}))
				.child(
					view()
						.flex_row()
						.items_center()
						.gap_3()
						.child(dynamic({
							let ctrl = ctrl.clone();
							move || {
								let count = ctrl
									.proposals
									.get()
									.iter()
									.filter(|p| p.status == ProposalStatus::Pending)
									.count();
								icon_label(
									Tabler::FileDiff,
									&format!("承認待ち: {count} 件"),
									move || theme().muted_foreground,
								)
							}
						}))
						.child(
							button()
								.test_id("new-conversation")
								.px_3()
								.py_2()
								.rounded_md()
								.border_1()
								.border_color(move || theme().border)
								.bg(move || theme().card)
								.on_press({
									let ctrl = ctrl.clone();
									move || ctrl.new_conversation()
								})
								.child(
									view()
										.flex_row()
										.items_center()
										.gap_2()
										.text_color(move || theme().foreground)
										.child(icon(Tabler::MessagePlus).size(px(14.0)))
										.child(text("新しい会話").text_size(px(12.0))),
								),
						),
				),
		)
		.child(
			scroll()
				.element_ref(&thread_ref)
				.flex_1()
				.w_full()
				.min_h_0()
				.child(dynamic({
					let ctrl = ctrl.clone();
					move || {
						let messages = ctrl.conversation.get();
						let mut column = view().flex_col().gap_3().p_4().w_full();
						if messages.is_empty() {
							column = column.child(
								text("メッセージを入力して、エージェントに依頼してください。")
									.text_color(move || theme().muted_foreground),
							);
						}
						for message in messages {
							column = column.child(render_message(message));
						}
						column
					}
				})),
		)
		.child(
			view()
				.flex_row()
				.items_center()
				.gap_2()
				.p_3()
				.border_t_1()
				.border_color(move || theme().border)
				.child(
					input()
						.test_id("message-input")
						.flex_1()
						.value(move || ctrl.input_text.get())
						.placeholder("エージェントに依頼する…")
						.on_change({
							let ctrl = ctrl.clone();
							move |value: &str| ctrl.input_text.set(value.to_string())
						})
						.on_submit({
							let ctrl = ctrl.clone();
							move |_: &str| ctrl.send()
						}),
				)
				.child(dynamic({
					let ctrl = ctrl.clone();
					move || {
						if ctrl.busy.get() {
							button()
								.test_id("stop")
								.px_4()
								.py_2()
								.rounded_md()
								.border_1()
								.border_color(move || theme().border)
								.bg(move || theme().card)
								.on_press({
									let ctrl = ctrl.clone();
									move || ctrl.stop()
								})
								.child(icon_label(Tabler::PlayerStop, "停止", move || {
									theme().foreground
								}))
						} else {
							button()
								.test_id("send")
								.px_4()
								.py_2()
								.rounded_md()
								.bg(move || theme().primary)
								.on_press({
									let ctrl = ctrl.clone();
									move || ctrl.send()
								})
								.child(icon_label(Tabler::Send, "送信", move || {
									theme().primary_foreground
								}))
						}
					}
				})),
		)
}

/// One message of the conversation thread.
fn render_message(message: ProviderMessage) -> AnyElement {
	match message {
		ProviderMessage::User { content } => view()
			.w_full()
			.flex_col()
			.items_end()
			.child(
				view()
					.max_w(px(560.0))
					.rounded_lg()
					.px_4()
					.py_3()
					.bg(move || theme().secondary)
					.child(
						text(content)
							.text_size(px(14.0))
							.text_color(move || theme().secondary_foreground),
					),
			)
			.into_element(),
		ProviderMessage::Assistant {
			content,
			tool_calls,
		} => {
			let empty = content.is_empty() && tool_calls.is_empty();
			let mut column = view().w_full().flex_col().gap_2();
			if !content.is_empty() {
				column = column.child(
					text_view()
						.markdown(content)
						.options(MarkdownOptions {
							streaming: true,
							..Default::default()
						})
						.w_full(),
				);
			}
			for call in &tool_calls {
				let summary = format!("ツール: {} {}", call.name, truncate(&call.arguments, 300));
				let glyph = tool_icon(&call.name);
				column = column.child(
					view()
						.w_full()
						.flex_row()
						.items_center()
						.gap_2()
						.rounded_md()
						.p_3()
						.bg(move || theme().muted)
						.text_color(move || theme().muted_foreground)
						.child(icon(glyph).size(px(14.0)))
						.child(text(summary).text_size(px(12.0))),
				);
			}
			if empty {
				column = column.child(icon_label(
					Tabler::Loader2,
					"応答を待っています…",
					move || theme().muted_foreground,
				));
			}
			column.into_element()
		}
		ProviderMessage::Tool { content, .. } => {
			let ok = content.starts_with("Applied") || content.starts_with("Command finished");
			let glyph = if ok {
				Tabler::CircleCheck
			} else {
				Tabler::CircleX
			};
			view()
				.w_full()
				.flex_row()
				.items_center()
				.gap_2()
				.rounded_md()
				.p_3()
				.bg(move || theme().muted)
				.text_color(move || theme().muted_foreground)
				.child(icon(glyph).size(px(14.0)))
				.child(text(format!("ツール結果: {}", truncate(&content, 400))).text_size(px(12.0)))
				.into_element()
		}
	}
}
