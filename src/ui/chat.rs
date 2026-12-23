//! The chat column: the conversation thread, composer and controls.

use nsh_base::text_view::{MarkdownOptions, text_view};
use nsh_base::{
	SelectEntry, SelectGroup, SelectItem, accordion, accordion_header, accordion_item,
	accordion_panel, accordion_trigger, button, input, select, theme,
};
use nsh_core::prelude::*;
use nsh_icon_tabler::{Icon, Tabler, icon, labeled_icon};

use crate::agent::genai_provider;
use crate::agent::{AgentMode, ApprovalPolicy, ProviderMessage, ToolCall};
use crate::settings::SendKey;
use crate::workspace::ProposalStatus;

use super::controller::{Controller, matching_slash_commands};
use super::widgets::{field_caption, icon_label, modal_frame, tool_icon, truncate};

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
						let column = view()
							.selectable(true)
							.flex_col()
							.gap_3()
							.p_4()
							.w_full();
						if messages.is_empty() {
							return column.child(
								text("メッセージを入力して、エージェントに依頼してください。")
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
									change_ctrl.expanded_tool_groups.set(
										next.iter().map(|key| key.to_string()).collect(),
									);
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
										.placeholder("エージェントに依頼する…")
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
												.child(icon_label(
													Tabler::PlayerStop,
													"停止",
													move || theme().foreground,
												))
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

/// The chat header's export button: opens the Markdown export modal when the
/// conversation has messages.
fn export_button(ctrl: &Controller) -> AnyElement {
	let disabled_ctrl = ctrl.clone();
	let bg_ctrl = ctrl.clone();
	let color_ctrl = ctrl.clone();
	let press_ctrl = ctrl.clone();
	button()
		.test_id("export-conversation")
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
		.on_press(move || press_ctrl.open_export_dialog())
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
				.child(icon(Tabler::FileExport).size(px(14.0)))
				.child(text("エクスポート").text_size(px(12.0))),
		)
		.into_element()
}

/// The modal for exporting the active conversation as a Markdown file:
/// suggested path input, optional system save dialog and confirm/cancel.
pub(super) fn export_dialog(ctrl: &Controller) -> impl IntoElement {
	let ctrl = ctrl.clone();
	when(
		{
			let ctrl = ctrl.clone();
			move || ctrl.export_open.get()
		},
		move || export_dialog_panel(&ctrl),
	)
}

fn export_dialog_panel(ctrl: &Controller) -> AnyElement {
	let close_ctrl = ctrl.clone();
	let cancel_ctrl = ctrl.clone();
	let confirm_ctrl = ctrl.clone();
	let pick_ctrl = ctrl.clone();
	let path_value = ctrl.clone();
	let path_change = ctrl.clone();
	let submit_ctrl = ctrl.clone();
	let error_ctrl = ctrl.clone();
	modal_frame("会話をエクスポート", {
		view()
			.test_id("export-dialog")
			.w(px(520.0))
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
						Tabler::FileExport,
						"会話をエクスポート",
						move || theme().foreground,
					))
					.child(
						button()
							.test_id("close-export-dialog")
							.px_2()
							.py_2()
							.rounded_md()
							.on_press(move || close_ctrl.close_export_dialog())
							.child(
								labeled_icon(Tabler::X, "閉じる")
									.size(px(16.0))
									.text_color(move || theme().muted_foreground),
							),
					),
			)
			.child(
				text("会話を Markdown ファイルとして保存します。")
					.text_size(px(12.0))
					.text_color(move || theme().muted_foreground),
			)
			.child(field_caption("保存先"))
			.child(
				view()
					.w_full()
					.flex_row()
					.items_center()
					.gap_2()
					.child(
						input()
							.test_id("export-path-input")
							.flex_1()
							.min_w_0()
							.placeholder("例: C:\\Users\\...\\conversation.md")
							.value(move || path_value.export_path.get())
							.on_change(move |value: &str| path_change.set_export_path(value))
							.on_submit(move |_: &str| submit_ctrl.confirm_export()),
					)
					.child(
						button()
							.test_id("pick-export-path")
							.px_3()
							.py_2()
							.rounded_md()
							.border_1()
							.border_color(move || theme().border)
							.bg(move || theme().card)
							.on_press(move || pick_ctrl.pick_export_path())
							.child(icon_label(Tabler::FolderSearch, "参照", move || {
								theme().foreground
							})),
					),
			)
			.child(dynamic(move || match error_ctrl.export_error.get() {
				Some(error) => text(format!("エラー: {error}"))
					.test_id("export-error")
					.text_size(px(12.0))
					.text_color(move || theme().destructive)
					.into_element(),
				None => view().into_element(),
			}))
			.child(
				view()
					.flex_row()
					.justify_end()
					.gap_2()
					.child(
						button()
							.test_id("cancel-export-dialog")
							.px_4()
							.py_2()
							.rounded_md()
							.border_1()
							.border_color(move || theme().border)
							.bg(move || theme().card)
							.on_press(move || cancel_ctrl.close_export_dialog())
							.child(icon_label(Tabler::X, "キャンセル", move || {
								theme().foreground
							})),
					)
					.child(
						button()
							.test_id("confirm-export-dialog")
							.px_4()
							.py_2()
							.rounded_md()
							.bg(move || theme().primary)
							.on_press(move || confirm_ctrl.confirm_export())
							.child(icon_label(
								Tabler::FileExport,
								"エクスポート",
								move || theme().primary_foreground,
							)),
					),
			)
	})
	.into_element()
}

/// Candidate panels above the composer: the `@` mention panel while an `@`
/// mention is being typed, otherwise the slash command panel. Pressing one
/// fills the input and returns focus.
fn composer_candidates(ctrl: &Controller, input_ref: ElementRef) -> AnyElement {
	if !ctrl.mention_candidates().is_empty() {
		return mention_candidates(ctrl, input_ref);
	}
	slash_command_candidates(ctrl, input_ref)
}

/// The composer button that opens the system file picker for attachments.
fn attach_file_button(ctrl: &Controller) -> AnyElement {
	let press_ctrl = ctrl.clone();
	button()
		.test_id("attach-file")
		.px_3()
		.py_2()
		.rounded_md()
		.border_1()
		.border_color(move || theme().border)
		.bg(move || theme().card)
		.on_press(move || press_ctrl.pick_attachments())
		.child(
			labeled_icon(Tabler::Paperclip, "ファイルを添付")
				.size(px(16.0))
				.text_color(move || theme().foreground),
		)
		.into_element()
}

/// Files picked for the next message, shown as removable rows above the
/// composer input.
fn pending_attachments_panel(ctrl: &Controller) -> AnyElement {
	let attachments = ctrl.pending_attachments.get();
	if attachments.is_empty() {
		return view().into_element();
	}
	let mut panel = view()
		.test_id("pending-attachments")
		.w_full()
		.flex_col()
		.gap_1()
		.pt_2();
	for (index, attachment) in attachments.into_iter().enumerate() {
		let remove_ctrl = ctrl.clone();
		panel = panel.child(
			view()
				.test_id(&format!("pending-attachment-{index}"))
				.w_full()
				.flex_row()
				.items_center()
				.gap_2()
				.px_2()
				.py_1()
				.rounded_md()
				.border_1()
				.border_color(move || theme().border)
				.bg(move || theme().card)
				.child(
					icon(Tabler::Paperclip)
						.size(px(14.0))
						.text_color(move || theme().muted_foreground),
				)
				.child(
					view()
						.flex_1()
						.min_w_0()
						.child(
							text(attachment.label)
								.w_full()
								.truncate()
								.text_size(px(12.0))
								.text_color(move || theme().foreground),
						),
				)
				.child(
					button()
						.test_id(&format!("remove-pending-attachment-{index}"))
						.px_1()
						.py_1()
						.rounded_md()
						.bg(move || theme().muted)
						.on_press(move || remove_ctrl.remove_pending_attachment(index))
						.child(
							labeled_icon(Tabler::X, "添付を削除")
								.size(px(12.0))
								.text_color(move || theme().muted_foreground),
						),
				),
		);
	}
	panel.into_element()
}

/// `@` mention candidates shown above the composer while an `@` mention is
/// being typed at the end of the input: `@/...` lists workspace files and
/// `@name` lists recognized skills.
fn mention_candidates(ctrl: &Controller, input_ref: ElementRef) -> AnyElement {
	let candidates = ctrl.mention_candidates();
	if candidates.is_empty() {
		return view().into_element();
	}
	let selected = ctrl
		.mention_candidate_index
		.get()
		.min(candidates.len().saturating_sub(1));
	let mut panel = view()
		.test_id("mention-candidates")
		.w_full()
		.flex_col()
		.gap_1()
		.p_2()
		.rounded_md()
		.border_1()
		.border_color(move || theme().border)
		.bg(move || theme().card)
		.child(
			view()
				.flex_row()
				.items_center()
				.justify_between()
				.gap_2()
				.child(
					view()
						.flex_row()
						.items_center()
						.gap_1()
						.child(
							icon(Tabler::At)
								.size(px(12.0))
								.text_color(move || theme().muted_foreground),
						)
						.child(
							text("ファイル・スキルを追加")
								.text_size(px(11.0))
								.text_color(move || theme().muted_foreground),
						),
				)
				.child(
					text("↑↓ 選択 / Enter・Tab 決定")
						.text_size(px(10.0))
						.text_color(move || theme().muted_foreground),
				),
		);
	for (index, candidate) in candidates.into_iter().enumerate() {
		let highlighted = index == selected;
		let press_ctrl = ctrl.clone();
		let label = candidate.label();
		let press_label = label.clone();
		let kind = candidate.kind_label();
		let description = candidate.description().map(str::to_string);
		let test_id = format!(
			"mention-candidate-{}",
			label.trim_start_matches('@').trim_start_matches('/')
		);
		let mut row = button()
			.test_id(&test_id)
			.w_full()
			.flex_row()
			.items_center()
			.justify_between()
			.gap_3()
			.px_2()
			.py_1()
			.rounded_md()
			.bg(move || {
				if highlighted {
					theme().primary
				} else {
					theme().muted
				}
			})
			.on_press(move || {
				press_ctrl.accept_mention(&press_label);
				input_ref.focus();
			})
			.child(
				view()
					.flex_row()
					.items_center()
					.gap_2()
					.min_w_0()
					.child(
						text(label)
							.text_size(px(12.0))
							.font_weight(FontWeight::SEMIBOLD)
							.number_of_lines(1)
							.text_color(move || {
								if highlighted {
									theme().primary_foreground
								} else {
									theme().foreground
								}
							}),
					)
					.child(
						text(kind)
							.text_size(px(10.0))
							.text_color(move || {
								if highlighted {
									theme().primary_foreground
								} else {
									theme().muted_foreground
								}
							}),
					),
			);
		if let Some(description) = description {
			row = row.child(
				text(description)
					.text_size(px(11.0))
					.number_of_lines(1)
					.text_color(move || {
						if highlighted {
							theme().primary_foreground
						} else {
							theme().muted_foreground
						}
					}),
			);
		}
		panel = panel.child(row);
	}
	view().w_full().pb_2().child(panel).into_element()
}

/// Candidate slash commands shown above the composer while the input is a
/// partial `/...` command. Pressing one fills the input and returns focus.
fn slash_command_candidates(ctrl: &Controller, input_ref: ElementRef) -> AnyElement {
	let commands = matching_slash_commands(&ctrl.input_text.get());
	if commands.is_empty() {
		return view().into_element();
	}
	let selected = ctrl
		.slash_candidate_index
		.get()
		.min(commands.len().saturating_sub(1));
	let mut panel = view()
		.test_id("slash-command-candidates")
		.w_full()
		.flex_col()
		.gap_1()
		.p_2()
		.rounded_md()
		.border_1()
		.border_color(move || theme().border)
		.bg(move || theme().card)
		.child(
			view()
				.flex_row()
				.items_center()
				.justify_between()
				.gap_2()
				.child(
					view()
						.flex_row()
						.items_center()
						.gap_1()
						.child(
							icon(Tabler::Command)
								.size(px(12.0))
								.text_color(move || theme().muted_foreground),
						)
						.child(
							text("スラッシュコマンド")
								.text_size(px(11.0))
								.text_color(move || theme().muted_foreground),
						),
				)
				.child(
					text("↑↓ 選択 / Enter・Tab 決定")
						.text_size(px(10.0))
						.text_color(move || theme().muted_foreground),
				),
		);
	for (index, command) in commands.into_iter().enumerate() {
		let highlighted = index == selected;
		let press_ctrl = ctrl.clone();
		let name = command.name;
		panel = panel.child(
			button()
				.test_id(&format!("slash-candidate-{}", &name[1..]))
				.w_full()
				.flex_row()
				.items_center()
				.justify_between()
				.gap_3()
				.px_2()
				.py_1()
				.rounded_md()
				.bg(move || {
					if highlighted {
						theme().primary
					} else {
						theme().muted
					}
				})
				.on_press(move || {
					press_ctrl.select_slash_command(name);
					input_ref.focus();
				})
				.child(
					text(name)
						.text_size(px(12.0))
						.font_weight(FontWeight::SEMIBOLD)
						.text_color(move || {
							if highlighted {
								theme().primary_foreground
							} else {
								theme().foreground
							}
						}),
				)
				.child(
					text(command.description)
						.text_size(px(11.0))
						.text_color(move || {
							if highlighted {
								theme().primary_foreground
							} else {
								theme().muted_foreground
							}
						}),
				),
		);
	}
	view().w_full().pb_2().child(panel).into_element()
}

/// The Action/Chat mode switch next to the model selector in the composer.
fn mode_toggle(ctrl: &Controller) -> AnyElement {
	let ctrl = ctrl.clone();
	view()
		.test_id("chat-mode-toggle")
		.flex_row()
		.items_center()
		.gap_1()
		.p_1()
		.rounded_md()
		.border_1()
		.border_color(move || theme().border)
		.bg(move || theme().card)
		.child(mode_button(&ctrl, AgentMode::Action, "chat-mode-action"))
		.child(mode_button(&ctrl, AgentMode::Chat, "chat-mode-chat"))
		.into_element()
}

fn mode_button(ctrl: &Controller, mode: AgentMode, test_id: &str) -> impl IntoElement {
	let bg_ctrl = ctrl.clone();
	let color_ctrl = ctrl.clone();
	let press_ctrl = ctrl.clone();
	button()
		.test_id(test_id)
		.px_2()
		.py_2()
		.rounded_md()
		.bg(move || {
			if bg_ctrl.mode.get() == mode {
				theme().primary
			} else {
				theme().card
			}
		})
		.on_press(move || press_ctrl.select_mode(mode))
		.child(
			text(mode.label().to_string())
				.text_size(px(12.0))
				.font_weight(FontWeight::SEMIBOLD)
				.text_color(move || {
					if color_ctrl.mode.get() == mode {
						theme().primary_foreground
					} else {
						theme().muted_foreground
					}
				}),
		)
}

fn approval_policy_width(label: &str) -> f32 {
	(text_width(label, 12.0) + 76.0).clamp(112.0, 160.0)
}

/// The approval-policy selector in the composer's lower row, next to the
/// mode switch and model selector.
fn approval_policy_select(ctrl: &Controller) -> AnyElement {
	let ctrl = ctrl.clone();
	let items: Vec<SelectItem> = [
		ApprovalPolicy::Manual,
		ApprovalPolicy::Auto,
		ApprovalPolicy::FullAccess,
	]
	.into_iter()
	.map(|policy| SelectItem::new(policy.key(), policy.label()))
	.collect();
	let change_ctrl = ctrl.clone();
	let trigger_ctrl = ctrl.clone();
	let width_ctrl = ctrl.clone();
	select()
		.test_id("approval-policy-select")
		.items(items)
		.value({
			let ctrl = ctrl.clone();
			move || Some(SharedString::from(ctrl.approval_policy.get().key()))
		})
		.accessibility_label("承認ポリシー")
		.trigger(
			view()
				.test_id("approval-policy-trigger")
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
				.child(icon(Tabler::ShieldCheck).size(px(14.0)))
				.child(
					text(move || trigger_ctrl.approval_policy.get().label())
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
				&& let Some(policy) = ApprovalPolicy::from_key(value)
			{
				change_ctrl.select_approval_policy(policy);
			}
		})
		.w(move || {
			px(approval_policy_width(
				width_ctrl.approval_policy.get().label(),
			))
		})
		.into_element()
}

/// Separates the provider and model inside a chat model-select value.
const MODEL_KEY_SEPARATOR: char = '\u{1f}';

fn model_key(provider: &str, model: &str) -> String {
	format!("{provider}{MODEL_KEY_SEPARATOR}{model}")
}

fn text_width(text: &str, font_size: f32) -> f32 {
	text.chars()
		.map(|c| {
			if c.is_ascii() {
				font_size * 0.62
			} else {
				font_size
			}
		})
		.sum()
}

/// Width of the model selector for its current label: grows with the
/// character count (ASCII narrower than full-width characters), clamped so
/// the composer still has room.
fn model_selector_width(label: &str) -> f32 {
	(text_width(label, 12.0) + 76.0).clamp(128.0, 280.0)
}

fn selector_label(ctrl: &Controller) -> String {
	let model = ctrl.selected_model.get();
	match ctrl.selected_provider.get() {
		Some(provider) if !model.is_empty() => {
			format!("{} / {model}", genai_provider::adapter_label_from_key(&provider))
		}
		_ => "モデルを選択".to_string(),
	}
}

/// The composer's model selector: a grouped dropdown over every enabled
/// genai provider's loaded models (provider name as the group header), shown
/// next to the message input. Empty (not rendered) when no provider has
/// models.
fn model_selector(ctrl: &Controller) -> AnyElement {
	let ctrl = ctrl.clone();
	let providers = ctrl.enabled_provider_models();
	let mut items = Vec::new();
	let mut options_width: f32 = 0.0;
	for (kind, models) in &providers {
		let label = kind.as_str();
		let key = kind.as_lower_str();
		options_width = options_width.max(text_width(label, 11.0) + 32.0);
		for model in models {
			options_width = options_width.max(text_width(model, 12.0) + 40.0);
			items.push(
				SelectItem::new(model_key(key, model), model.clone()).group(label.to_string()),
			);
		}
	}
	if items.is_empty() {
		return view().into_element();
	}
	let popup_width = options_width.clamp(160.0, 320.0);
	let change_ctrl = ctrl.clone();
	let trigger_ctrl = ctrl.clone();
	let width_ctrl = ctrl.clone();
	select()
		.test_id("chat-model-select")
		.items(items)
		.value({
			let ctrl = ctrl.clone();
			move || {
				let provider = ctrl.selected_provider.get()?;
				let model = ctrl.selected_model.get();
				Some(SharedString::from(model_key(&provider, &model)))
			}
		})
		.accessibility_label("モデル")
		.searchable(true)
		.search_placeholder("モデルを検索")
		.search_accessibility_label("モデルを検索")
		.search_test_id("chat-model-search")
		.empty(
			text("一致するモデルがありません")
				.text_size(px(12.0))
				.text_color(move || theme().muted_foreground),
		)
		.trigger(
			view()
				.test_id("chat-model-trigger")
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
				.child(icon(Tabler::Cpu).size(px(14.0)))
				.child(
					text(move || selector_label(&trigger_ctrl))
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
		.popup_style(move |style| {
			style
				.min_w(px(popup_width))
				.bg(move || theme().popover)
				.text_color(move || theme().popover_foreground)
				.border_1()
				.border_color(move || theme().border)
				.rounded_md()
				.p_1()
		})
		.on_change(move |value: &Option<SharedString>| {
			if let Some(value) = value
				&& let Some((provider, model)) = value.split_once(MODEL_KEY_SEPARATOR)
			{
				change_ctrl.select_provider_model(provider, model.to_string());
			}
		})
		.w(move || px(model_selector_width(&selector_label(&width_ctrl))))
		.into_element()
}

/// A small icon button that copies one chat message to the clipboard.
fn copy_message_button(
	ctrl: &Controller,
	index: usize,
	accessibility_label: &'static str,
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
			labeled_icon(Tabler::Copy, accessibility_label)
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
	let copy = copy_message_button(ctrl, index, "AI のメッセージをコピー");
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

enum ToolEntry {
	Call(ToolCall),
	Result(String),
}

/// One collapsed accordion grouping all consecutive tool calls and results
/// in the thread (across multiple assistant tool-call steps).
fn render_tool_group(ctrl: &Controller, index: usize, entries: Vec<ToolEntry>) -> AnyElement {
	let key = format!("tool-group-{index}");
	let total = entries.len();
	let first_glyph = match entries.first() {
		Some(ToolEntry::Call(call)) => tool_icon(&call.name),
		Some(ToolEntry::Result(content)) if tool_result_ok(content) => Tabler::CircleCheck,
		Some(ToolEntry::Result(_)) | None => Tabler::CircleX,
	};
	let mut panel = view().w_full().flex_col().gap_2().pt_2();
	for entry in &entries {
		match entry {
			ToolEntry::Call(call) => {
				let summary =
					format!("ツール: {} {}", call.name, truncate(&call.arguments, 300));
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
					"ツール結果（成功）"
				} else {
					"ツール結果（失敗）"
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
									text(label.to_string())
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
	view()
		.w_full()
		.child(
			accordion_item()
				.value(SharedString::from(key.clone()))
				.child(
					accordion_header().child(thread_trigger(
						ctrl,
						&key,
						&format!("toggle-tool-calls-{index}"),
						first_glyph,
						format!("ツール呼び出し・結果（{total} 件）"),
					)),
				)
				.child(
					accordion_panel()
						.accessibility_label("ツール呼び出し・結果")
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
			let copy = copy_message_button(ctrl, index, "ユーザーメッセージをコピー");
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
						"応答を待っています…",
						move || theme().muted_foreground,
					))
					.into_element();
			}
			render_assistant_response(ctrl, index, content)
		}
		ProviderMessage::Tool { .. } => view().into_element(),
		ProviderMessage::Summary { content } => view()
			.w_full()
			.flex_col()
			.gap_2()
			.rounded_md()
			.border_1()
			.border_color(move || theme().border)
			.bg(move || theme().muted)
			.p_3()
			.child(icon_label(Tabler::Fold, "会話の要約", move || {
				theme().muted_foreground
			}))
			.child(
				view().w_full().child(
					text_view()
						.markdown(content)
						.options(MarkdownOptions::default())
						.w_full(),
				),
			)
			.into_element(),
	}
}
