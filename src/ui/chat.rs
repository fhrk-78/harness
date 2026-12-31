//! The chat column: the conversation thread, composer and controls.

use nsh_base::text_view::{MarkdownOptions, text_view};
use nsh_base::{
	TextViewPart, TextViewParts, accordion, accordion_header, accordion_item, accordion_panel,
	accordion_trigger, button, input, theme,
};
use nsh_core::prelude::*;
use nsh_icon_tabler::{Icon, Tabler, icon};

use crate::agent::{ProviderMessage, ToolCall};
use crate::core::settings::SendKey;

use super::controller::{Controller, matching_slash_commands};
use super::widgets::{
	code_view_font_size, code_view_line_height, icon_label, labeled_icon_reactive, text_scale,
	tool_icon, truncate,
};
mod composer;
mod export;

use composer::*;
use export::export_button;
pub(super) use export::export_dialog;

/// The chat column: thread, composer and controls.
pub(super) fn chat_pane(ctrl: &Controller) -> impl IntoElement {
	let ctrl = ctrl.clone();
	let thread_ref = element_ref();
	let input_ref = element_ref();
	{
		let ctrl = ctrl.clone();
		effect(move || {
			ctrl.conversation.get();
			thread_ref.scroll_to_end(false);
		});
	}
	// Ctrl+Enter sends while the message input is focused in the
	// "Enter+Ctrl" setting on desktops. The binding is only active for that
	// setting so the input's native Enter handling stays untouched otherwise.
	// The TUI has no reliable Ctrl+Enter key, so effective_send_key stays
	// Enter there and this binding is not installed.
	{
		let ctrl = ctrl.clone();
		effect(move || {
			if ctrl.effective_send_key() != SendKey::CtrlEnter {
				return;
			}
			let press_ctrl = ctrl.clone();
			on_key_with(
				"ctrl+enter",
				KeyOptions {
					when: nsh_core::keymap::When::Always,
					..Default::default()
				},
				move |_| {
					if press_ctrl.composer_focused.get_untracked()
						&& !press_ctrl.show_settings.get_untracked()
					{
						press_ctrl.send();
					}
				},
			);
		});
	}
	// Up/Down move the slash command candidate highlight, and Enter/Tab
	// accept the highlighted candidate, only while candidates are visible
	// and the composer has the focus.
	{
		let ctrl = ctrl.clone();
		effect(move || {
			if ctrl.show_settings.get() || !ctrl.composer_focused.get() {
				return;
			}
			let mentions_active = !ctrl.mention_candidates().is_empty();
			if !mentions_active && matching_slash_commands(&ctrl.input_text.get()).is_empty() {
				return;
			}
			let options = |repeat: bool| KeyOptions {
				when: nsh_core::keymap::When::Always,
				repeat,
				for_focus: true,
				..Default::default()
			};
			for (keys, delta) in [("up", -1isize), ("down", 1isize)] {
				let move_ctrl = ctrl.clone();
				on_key_with(keys, options(true), move |_| {
					if mentions_active {
						move_ctrl.move_mention_candidate(delta);
					} else {
						move_ctrl.move_slash_candidate(delta);
					}
				});
			}
			for keys in ["enter", "tab"] {
				let accept_ctrl = ctrl.clone();
				on_key_with(keys, options(false), move |_| {
					if mentions_active {
						let _ = accept_ctrl.accept_mention_candidate();
					} else {
						let _ = accept_ctrl.accept_slash_candidate();
					}
				});
			}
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
				.child(icon_label(
					Tabler::MessageDots,
					move || t!("chat.title"),
					move || theme().foreground,
				))
				.child(
					view()
						.flex_row()
						.items_center()
						.gap_3()
						.child(dynamic({
							let ctrl = ctrl.clone();
							move || match ctrl.agent_status() {
								Some(status) => view()
									.test_id("chat-status")
									.child(icon_label(
										Tabler::Loader2,
										t!(status.label_key()),
										move || theme().muted_foreground,
									))
									.into_element(),
								None => view().into_element(),
							}
						}))
						.child(scroll_to_latest_button(&ctrl, thread_ref))
						.child(export_button(&ctrl))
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
										.child(
											text(move || t!("chat.new_conversation"))
												.text_size(px(12.0)),
										),
								),
						),
				),
		)
		.child(
			scroll()
				.element_ref(&thread_ref)
				.test_id("chat-thread")
				.flex_1()
				.w_full()
				.min_h_0()
				.child(dynamic({
					let ctrl = ctrl.clone();
					move || {
						let messages = ctrl.conversation.get();
						let column = view().selectable(true).flex_col().gap_3().p_4().w_full();
						if messages.is_empty() {
							return column.child(
								text(move || t!("chat.empty"))
									.text_color(move || theme().muted_foreground),
							);
						}
						let mut thread = accordion()
							.test_id("chat-thread-accordion")
							.multiple(true)
							.flex_col()
							.gap_3()
							.w_full()
							.value({
								let value_ctrl = ctrl.clone();
								move || {
									value_ctrl
										.expanded_tool_groups
										.get()
										.into_iter()
										.map(SharedString::from)
										.collect::<Vec<_>>()
								}
							})
							.on_change({
								let change_ctrl = ctrl.clone();
								move |next: &Vec<SharedString>| {
									change_ctrl
										.expanded_tool_groups
										.set(next.iter().map(|key| key.to_string()).collect());
								}
							});
						let mut index = 0;
						let mut tool_group_start: Option<usize> = None;
						let mut tool_entries: Vec<ToolEntry> = Vec::new();
						while index < messages.len() {
							match &messages[index] {
								ProviderMessage::Assistant {
									content,
									tool_calls,
								} if !tool_calls.is_empty() => {
									if tool_group_start.is_none() {
										tool_group_start = Some(index);
									}
									if !content.is_empty() {
										thread = thread.child(render_assistant_response(
											&ctrl,
											index,
											content.clone(),
										));
									}
									for call in tool_calls {
										tool_entries.push(ToolEntry::Call(call.clone()));
									}
									index += 1;
								}
								ProviderMessage::Tool { content, .. } => {
									if tool_group_start.is_none() {
										tool_group_start = Some(index);
									}
									tool_entries.push(ToolEntry::Result(content.clone()));
									index += 1;
								}
								_ => {
									if let Some(start) = tool_group_start.take() {
										thread = thread.child(render_tool_group(
											&ctrl,
											start,
											std::mem::take(&mut tool_entries),
										));
									}
									thread = thread.child(render_message(
										&ctrl,
										index,
										messages[index].clone(),
									));
									index += 1;
								}
							}
						}
						if let Some(start) = tool_group_start {
							thread = thread.child(render_tool_group(&ctrl, start, tool_entries));
						}
						column.child(thread)
					}
				})),
		)
		.child(
			view()
				.flex_col()
				.gap_2()
				.p_3()
				.border_t_1()
				.border_color(move || theme().border)
				.child(
					view()
						.w_full()
						.flex_col()
						.child(dynamic({
							let ctrl = ctrl.clone();
							move || composer_candidates(&ctrl, input_ref)
						}))
						.child(dynamic({
							let ctrl = ctrl.clone();
							move || pending_attachments_panel(&ctrl)
						}))
						.child(
							view()
								.w_full()
								.flex_row()
								.items_center()
								.gap_2()
								.child(dynamic({
									let ctrl = ctrl.clone();
									move || attach_file_button(&ctrl)
								}))
								.child(
									input()
										.element_ref(&input_ref)
										.test_id("message-input")
										.flex_1()
										.multiline(true)
										.value(move || ctrl.input_text.get())
										.placeholder(move || t!("chat.input_placeholder"))
										.submit_behavior({
											let ctrl = ctrl.clone();
											move || match ctrl.effective_send_key() {
												SendKey::Enter => SubmitBehavior::Submit,
												SendKey::CtrlEnter => SubmitBehavior::Newline,
											}
										})
										.on_change({
											let ctrl = ctrl.clone();
											move |value: &str| ctrl.set_input_text(value)
										})
										.on_submit({
											let ctrl = ctrl.clone();
											move |_: &str| ctrl.send()
										})
										.on_focus({
											let ctrl = ctrl.clone();
											move || ctrl.composer_focused.set(true)
										})
										.on_blur({
											let ctrl = ctrl.clone();
											move || ctrl.composer_focused.set(false)
										}),
								)
								.child(dynamic({
									let ctrl = ctrl.clone();
									move || {
										if ctrl.busy.get() {
											view()
												.flex_row()
												.gap_1()
												.child(
													button()
														.test_id("queue-message")
														.px_3()
														.py_2()
														.rounded_md()
														.border_1()
														.border_color(move || theme().border)
														.bg(move || theme().card)
														.on_press({
															let ctrl = ctrl.clone();
															move || ctrl.queue_message()
														})
														.child(icon_label(
															Tabler::List,
															move || t!("chat.queue"),
															move || theme().foreground,
														)),
												)
												.child(
													button()
														.test_id("immediate-send")
														.px_3()
														.py_2()
														.rounded_md()
														.bg(move || theme().primary)
														.on_press({
															let ctrl = ctrl.clone();
															move || ctrl.interrupt_send()
														})
														.child(icon_label(
															Tabler::Bolt,
															move || t!("chat.send_now"),
															move || theme().primary_foreground,
														)),
												)
												.child(
													button()
														.test_id("stop")
														.px_3()
														.py_2()
														.rounded_md()
														.border_1()
														.border_color(move || theme().border)
														.bg(move || theme().card)
														.on_press({
															let ctrl = ctrl.clone();
															move || ctrl.stop()
														})
														.child(icon_label(
															Tabler::PlayerStop,
															move || t!("chat.stop"),
															move || theme().foreground,
														)),
												)
												.into_element()
										} else {
											view()
												.flex_row()
												.gap_1()
												.child(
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
														.child(icon_label(
															Tabler::Send,
															move || t!("chat.send"),
															move || theme().primary_foreground,
														)),
												)
												.child(dynamic({
													let ctrl = ctrl.clone();
													move || {
														let count =
															ctrl.queued_messages.get().len();
														if count == 0 {
															view().into_element()
														} else {
															button()
																.test_id("resume-queue")
																.px_3()
																.py_2()
																.rounded_md()
																.border_1()
																.border_color(move || {
																	theme().border
																})
																.bg(move || theme().card)
																.on_press({
																	let ctrl = ctrl.clone();
																	move || ctrl.resume_queue()
																})
																.child(icon_label(
																	Tabler::ListDetails,
																	t!(
																		"chat.resume_queue",
																		count = count
																	),
																	move || theme().foreground,
																))
																.into_element()
														}
													}
												}))
												.into_element()
										}
									}
								})),
						),
				)
				.child(
					view()
						.w_full()
						.flex_row()
						.items_center()
						.gap_2()
						.child(dynamic({
							let ctrl = ctrl.clone();
							move || mode_toggle(&ctrl)
						}))
						.child(dynamic({
							let ctrl = ctrl.clone();
							move || approval_policy_select(&ctrl)
						}))
						.child(dynamic({
							let ctrl = ctrl.clone();
							move || model_selector(&ctrl)
						})),
				),
		)
}

/// The chat header's button that scrolls the thread back to the newest
/// message (disabled while the conversation is empty).
fn scroll_to_latest_button(ctrl: &Controller, thread_ref: ElementRef) -> AnyElement {
	let disabled_ctrl = ctrl.clone();
	let bg_ctrl = ctrl.clone();
	let color_ctrl = ctrl.clone();
	button()
		.test_id("scroll-to-latest")
		.px_3()
		.py_2()
		.rounded_md()
		.border_1()
		.border_color(move || theme().border)
		.disabled(move || disabled_ctrl.conversation.get().is_empty())
		.bg(move || {
			if bg_ctrl.conversation.get().is_empty() {
				theme().muted
			} else {
				theme().card
			}
		})
		.on_press(move || thread_ref.scroll_to_end(false))
		.child(
			view()
				.flex_row()
				.items_center()
				.gap_2()
				.text_color(move || {
					if color_ctrl.conversation.get().is_empty() {
						theme().muted_foreground
					} else {
						theme().foreground
					}
				})
				.child(icon(Tabler::ArrowBarDown).size(px(14.0)))
				.child(
					text(move || t!("chat.scroll_to_latest"))
						.text_size(px(12.0)),
				),
		)
		.into_element()
}

/// A small icon button that copies one chat message to the clipboard.
fn copy_message_button<L: IntoReactive<SharedString> + 'static>(
	ctrl: &Controller,
	index: usize,
	accessibility_label: L,
) -> impl IntoElement {
	let press_ctrl = ctrl.clone();
	button()
		.test_id(&format!("copy-message-{index}"))
		.px_2()
		.py_2()
		.rounded_md()
		.border_1()
		.border_color(move || theme().border)
		.bg(move || theme().card)
		.on_press(move || press_ctrl.copy_message(index))
		.child(
			labeled_icon_reactive(Tabler::Copy, accessibility_label)
				.size(px(14.0))
				.text_color(move || theme().muted_foreground),
		)
}

/// A collapsed-by-default trigger for one grouped tool call/result accordion
/// in the chat thread.
fn thread_trigger(
	ctrl: &Controller,
	key: &str,
	test_id: &str,
	glyph: Icon,
	title: String,
) -> impl IntoElement + use<> {
	let chevron_ctrl = ctrl.clone();
	let key = key.to_string();
	accordion_trigger()
		.test_id(test_id)
		.w_full()
		.flex_row()
		.items_center()
		.gap_2()
		.px_3()
		.py_2()
		.rounded_md()
		.border_1()
		.border_color(move || theme().border)
		.bg(move || theme().muted)
		.child(dynamic(move || {
			let glyph = if chevron_ctrl.tool_group_expanded(&key) {
				Tabler::ChevronDown
			} else {
				Tabler::ChevronRight
			};
			icon(glyph)
				.size(px(14.0))
				.text_color(move || theme().muted_foreground)
				.into_element()
		}))
		.child(
			icon(glyph)
				.size(px(14.0))
				.text_color(move || theme().muted_foreground),
		)
		.child(
			text(title)
				.text_size(px(12.0))
				.text_color(move || theme().muted_foreground),
		)
}

fn tool_result_ok(content: &str) -> bool {
	content.starts_with("Applied")
		|| content.starts_with("Command finished")
		|| content.starts_with("MCP tool finished")
}

fn render_assistant_response(ctrl: &Controller, index: usize, content: String) -> AnyElement {
	let copy = copy_message_button(ctrl, index, || t!("chat.copy_ai_message"));
	apply_code_font_parts(ctrl);
	view()
		.w_full()
		.flex_col()
		.gap_2()
		.child(
			text_view()
				.test_id(&format!("chat-message-{index}"))
				.markdown(content)
				.options(MarkdownOptions {
					streaming: true,
					..Default::default()
				})
				.w_full(),
		)
		.child(view().w_full().flex_row().justify_start().child(copy))
		.into_element()
}

/// Provides the code parts' font size for a `TextView` made below: inline
/// code, code blocks and keyboard keys use the configured code font size,
/// divided by the core's text scale (which multiplies every text size).
fn apply_code_font_parts(ctrl: &Controller) {
	provide_context(code_text_view_parts(ctrl));
}

fn code_text_view_parts(ctrl: &Controller) -> TextViewParts {
	let size_ctrl = ctrl.clone();
	let keyboard_ctrl = ctrl.clone();
	let block_ctrl = ctrl.clone();
	let body_size_ctrl = ctrl.clone();
	let body_line_ctrl = ctrl.clone();
	TextViewParts::new()
		.part(TextViewPart::Code, move |s| {
			let ctrl = size_ctrl.clone();
			s.text_size(move || {
				code_view_font_size(
					crate::core::settings::code_font_size(ctrl.code_font_size.get()),
					text_scale(),
				)
			})
		})
		.part(TextViewPart::Keyboard, move |s| {
			let ctrl = keyboard_ctrl.clone();
			s.text_size(move || {
				code_view_font_size(
					crate::core::settings::code_font_size(ctrl.code_font_size.get()),
					text_scale(),
				)
			})
		})
		.part(TextViewPart::CodeBlock, move |s| {
			let ctrl = block_ctrl.clone();
			s.line_height(move || {
				nsh_core::LineHeight::Points(code_view_line_height(
					crate::core::settings::code_font_size(ctrl.code_font_size.get()),
					text_scale(),
				))
			})
		})
		.part(TextViewPart::CodeBlockCode, move |s| {
			let size_ctrl = body_size_ctrl.clone();
			let line_ctrl = body_line_ctrl.clone();
			s.text_size(move || {
				code_view_font_size(
					crate::core::settings::code_font_size(size_ctrl.code_font_size.get()),
					text_scale(),
				)
			})
			.line_height(move || {
				nsh_core::LineHeight::Points(code_view_line_height(
					crate::core::settings::code_font_size(line_ctrl.code_font_size.get()),
					text_scale(),
				))
			})
		})
}

enum ToolEntry {
	Call(ToolCall),
	Result(String),
}

/// Number of `ToolEntry` items in one page of a tool group.
const TOOL_GROUP_PAGE_SIZE: usize = 10;

/// Splits `entries` into newest-first pages of [`TOOL_GROUP_PAGE_SIZE`]
/// entries while keeping chronological order inside each page. `extra_pages`
/// is the number of older pages already revealed by "もっと表示".
fn tool_entry_pages<T>(entries: &[T], extra_pages: usize) -> (Vec<&[T]>, bool) {
	let len = entries.len();
	let page_count = len.div_ceil(TOOL_GROUP_PAGE_SIZE);
	let visible = extra_pages.saturating_add(1).min(page_count);
	let mut pages = Vec::with_capacity(visible);
	for offset in 0..visible {
		let end = len.saturating_sub(offset.saturating_mul(TOOL_GROUP_PAGE_SIZE));
		let start = end.saturating_sub(TOOL_GROUP_PAGE_SIZE);
		pages.push(&entries[start..end]);
	}
	(pages, page_count > visible)
}

/// One collapsed accordion grouping all consecutive tool calls and results
/// in the thread (across multiple assistant tool-call steps). The panel shows
/// the newest 10 entries first; older pages are revealed by "もっと表示".
fn render_tool_group(ctrl: &Controller, index: usize, entries: Vec<ToolEntry>) -> AnyElement {
	let key = format!("tool-group-{index}");
	let total = entries.len();
	let extra_pages = ctrl.tool_group_extra_pages(&key);
	let (pages, has_more) = tool_entry_pages(&entries, extra_pages);
	let first_glyph = match entries.first() {
		Some(ToolEntry::Call(call)) => tool_icon(&call.name),
		Some(ToolEntry::Result(content)) if tool_result_ok(content) => Tabler::CircleCheck,
		Some(ToolEntry::Result(_)) | None => Tabler::CircleX,
	};
	let mut panel = view().w_full().flex_col().gap_2().pt_2();
	for page in pages {
		for entry in page {
			match entry {
				ToolEntry::Call(call) => {
					let summary = t!(
						"chat.tool_call_summary",
						name = call.name,
						args = truncate(&call.arguments, 300)
					);
					let glyph = tool_icon(&call.name);
					panel = panel.child(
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
				ToolEntry::Result(content) => {
					let ok = tool_result_ok(content);
					let glyph = if ok {
						Tabler::CircleCheck
					} else {
						Tabler::CircleX
					};
					let label = if ok {
						t!("chat.tool_result_ok")
					} else {
						t!("chat.tool_result_error")
					};
					panel = panel.child(
						view()
							.w_full()
							.flex_col()
							.gap_1()
							.rounded_md()
							.p_3()
							.bg(move || theme().muted)
							.child(
								view()
									.w_full()
									.flex_row()
									.items_center()
									.gap_2()
									.child(
										icon(glyph)
											.size(px(14.0))
											.text_color(move || theme().muted_foreground),
									)
									.child(
										text(label)
											.text_size(px(12.0))
											.text_color(move || theme().muted_foreground),
									),
							)
							.child(
								text(truncate(content, 4_000))
									.text_size(px(12.0))
									.text_color(move || theme().muted_foreground),
							),
					);
				}
			}
		}
	}
	if has_more {
		let more_ctrl = ctrl.clone();
		let more_key = key.clone();
		panel = panel.child(
			button()
				.test_id(&format!("show-more-tool-calls-{index}"))
				.w_full()
				.px_3()
				.py_2()
				.rounded_md()
				.border_1()
				.border_color(move || theme().border)
				.bg(move || theme().card)
				.on_press(move || more_ctrl.show_more_tool_group(&more_key))
				.child(icon_label(
					Tabler::ChevronDown,
					move || t!("chat.show_more"),
					move || theme().foreground,
				)),
		);
	}
	view()
		.w_full()
		.child(
			accordion_item()
				.value(SharedString::from(key.clone()))
				.child(accordion_header().child(thread_trigger(
					ctrl,
					&key,
					&format!("toggle-tool-calls-{index}"),
					first_glyph,
					t!("chat.tool_group_title", count = total),
				)))
				.child(
					accordion_panel()
						.accessibility_label(t!("chat.tool_group_a11y"))
						.child(panel),
				),
		)
		.into_element()
}

/// One message of the conversation thread. User and assistant messages and
/// summaries stay visible; tool calls and results are grouped into collapsed
/// accordions by the thread renderer.
fn render_message(ctrl: &Controller, index: usize, message: ProviderMessage) -> AnyElement {
	match message {
		ProviderMessage::User {
			content,
			attachments,
		} => {
			let copy = copy_message_button(ctrl, index, || t!("chat.copy_user_message"));
			let mut bubble = view()
				.test_id(&format!("chat-message-{index}"))
				.max_w(px(560.0))
				.flex_col()
				.gap_1()
				.rounded_lg()
				.px_4()
				.py_3()
				.bg(move || theme().secondary)
				.child(
					text(content)
						.text_size(px(14.0))
						.text_color(move || theme().secondary_foreground),
				);
			for attachment in attachments {
				let glyph = if attachment.label.starts_with('@') {
					Tabler::At
				} else {
					Tabler::Paperclip
				};
				bubble = bubble.child(
					view()
						.test_id("message-attachment")
						.flex_row()
						.items_center()
						.gap_1()
						.px_2()
						.py_1()
						.rounded_md()
						.bg(move || theme().muted)
						.child(
							icon(glyph)
								.size(px(12.0))
								.text_color(move || theme().muted_foreground),
						)
						.child(
							text(attachment.label)
								.text_size(px(12.0))
								.text_color(move || theme().muted_foreground),
						),
				);
			}
			view()
				.w_full()
				.flex_col()
				.items_end()
				.gap_1()
				.child(bubble)
				.child(view().w_full().flex_row().justify_end().child(copy))
				.into_element()
		}
		ProviderMessage::Assistant { content, .. } => {
			if content.is_empty() {
				return view()
					.w_full()
					.child(icon_label(
						Tabler::Loader2,
						move || t!("chat.waiting_response"),
						move || theme().muted_foreground,
					))
					.into_element();
			}
			render_assistant_response(ctrl, index, content)
		}
		ProviderMessage::Tool { .. } => view().into_element(),
		ProviderMessage::Summary { content } => {
			apply_code_font_parts(ctrl);
			view()
				.w_full()
				.flex_col()
				.gap_2()
				.rounded_md()
				.border_1()
				.border_color(move || theme().border)
				.bg(move || theme().muted)
				.p_3()
				.child(icon_label(
					Tabler::Fold,
					move || t!("chat.summary"),
					move || theme().muted_foreground,
				))
				.child(
					view().w_full().child(
						text_view()
							.markdown(content)
							.options(MarkdownOptions::default())
							.w_full(),
					),
				)
				.into_element()
		}
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn tool_entry_pages_show_latest_page_first_and_reveal_older_pages() {
		let entries: Vec<usize> = (0..25).collect();
		let (pages, has_more) = tool_entry_pages(&entries, 0);
		assert_eq!(pages, vec![&entries[15..25]]);
		assert!(has_more);

		let (pages, has_more) = tool_entry_pages(&entries, 1);
		assert_eq!(pages, vec![&entries[15..25], &entries[5..15]]);
		assert!(has_more);

		let (pages, has_more) = tool_entry_pages(&entries, 2);
		assert_eq!(
			pages,
			vec![&entries[15..25], &entries[5..15], &entries[0..5]]
		);
		assert!(!has_more);

		let (pages, has_more) = tool_entry_pages(&entries, 99);
		assert_eq!(pages.len(), 3);
		assert!(!has_more);

		let (pages, has_more) = tool_entry_pages::<usize>(&entries[..10], 0);
		assert_eq!(pages, vec![&entries[..10]]);
		assert!(!has_more);

		let (pages, has_more) = tool_entry_pages::<usize>(&[], 0);
		assert!(pages.is_empty());
		assert!(!has_more);
	}
}
