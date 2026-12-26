//! The right review pane: the first pending proposal (diff, command or MCP
//! call) with approve/reject buttons, and the context usage footer.

use nsh_base::{DiffLayout, button, diff_view, input, theme};
use nsh_core::prelude::*;
use nsh_icon_tabler::{Tabler, icon};

use crate::core::context;
use crate::core::workspace::{ProposalKind, ProposalStatus};

use super::controller::Controller;
use super::widgets::{
	diff_font_size, diff_line_height, field_caption, icon_label, proposal_title, text_scale,
	truncate,
};

/// The right review pane: the first pending proposal with approve and reject
/// buttons, and the context usage footer.
pub(super) fn review_pane(ctrl: &Controller) -> impl IntoElement {
	let ctrl = ctrl.clone();
	let width = move || {
		px(super::widgets::review_pane_width(
			window().width.0,
			nsh_core::element::idiom() == nsh_core::platform::Idiom::Terminal,
		))
	};
	view()
		.w(width)
		.h_full()
		.flex_col()
		.flex_shrink_0()
		.bg(move || theme().card)
		.border_l_1()
		.border_color(move || theme().border)
		.child(
			view()
				.px_4()
				.py_3()
				.border_b_1()
				.border_color(move || theme().border)
				.child(dynamic({
					let ctrl = ctrl.clone();
					move || {
						if ctrl.pending_question.get().is_some() {
							icon_label(Tabler::MessageQuestion, "確認", move || {
								theme().card_foreground
							})
							.into_element()
						} else {
							icon_label(Tabler::FileDiff, "変更のレビュー", move || {
								theme().card_foreground
							})
							.into_element()
						}
					}
				})),
		)
		.child(dynamic({
			let ctrl = ctrl.clone();
			move || todo_section(&ctrl)
		}))
		.child(dynamic({
			let ctrl = ctrl.clone();
			move || {
				if ctrl.pending_question.get().is_some() {
					return question_panel(&ctrl);
				}
				let proposals = ctrl.proposals.get();
				let Some(proposal) = proposals
					.iter()
					.find(|p| p.status == ProposalStatus::Pending)
					.cloned()
				else {
					if let Some(running) = proposals
						.iter()
						.find(|p| p.status == ProposalStatus::Running)
					{
						return view()
							.flex_1()
							.p_4()
							.child(icon_label(
								Tabler::Loader2,
								&format!("実行中: {}", proposal_title(&running.kind)),
								move || theme().muted_foreground,
							))
							.into_element();
					}
					return view()
						.flex_1()
						.p_4()
						.child(icon_label(
							Tabler::CircleCheck,
							"承認待ちの変更はありません。",
							move || theme().muted_foreground,
						))
						.into_element();
				};
				let id = proposal.id;
				let (title, note, approve_label) = match &proposal.kind {
					ProposalKind::File { path, before, .. } => (
						path.clone(),
						if before.is_none() {
							"新規ファイル"
						} else {
							"更新"
						},
						"承認して適用",
					),
					ProposalKind::Command { .. } => {
						("コマンド".to_string(), "実行の承認", "承認して実行")
					}
					ProposalKind::McpCall { server, tool, .. } => (
						format!("MCP: {server}/{tool}"),
						"外部ツール実行の承認",
						"承認して実行",
					),
				};
				let body: AnyElement = match &proposal.kind {
					ProposalKind::File { before, after, .. } => {
						let old_for_diff = before.clone().unwrap_or_default();
						let new_for_diff = after.clone();
						let size_ctrl = ctrl.clone();
						let line_ctrl = ctrl.clone();
						view()
							.flex_1()
							.min_h_0()
							.rounded_md()
							.border_1()
							.border_color(move || theme().border)
							.overflow_hidden()
							.child(
								diff_view()
									.old_value(move || SharedString::from(old_for_diff.clone()))
									.new_value(move || SharedString::from(new_for_diff.clone()))
									.layout(DiffLayout::Unified)
									.font_size(move || {
										diff_font_size(
											crate::core::settings::code_font_size(
												size_ctrl.code_font_size.get(),
											),
											text_scale(),
										)
									})
									.line_height(move || {
										diff_line_height(
											crate::core::settings::code_font_size(
												line_ctrl.code_font_size.get(),
											),
											text_scale(),
										)
									})
									.flex_1(),
							)
							.into_element()
					}
					ProposalKind::Command { command } => view()
						.flex_1()
						.min_h_0()
						.flex_row()
						.items_center()
						.gap_2()
						.rounded_md()
						.border_1()
						.border_color(move || theme().border)
						.p_3()
						.text_color(move || theme().card_foreground)
						.child(icon(Tabler::Terminal).size(px(16.0)))
						.child(text(format!("$ {command}")).font_weight(FontWeight::SEMIBOLD))
						.into_element(),
					ProposalKind::McpCall {
						server,
						tool,
						arguments,
						..
					} => {
						let details = format!(
							"MCP サーバー: {server}\nツール: {tool}\n引数:\n{}",
							serde_json::to_string_pretty(arguments)
								.unwrap_or_else(|_| arguments.to_string())
						);
						let details = truncate(&details, 4_000);
						view()
							.flex_1()
							.min_h_0()
							.flex_col()
							.gap_2()
							.rounded_md()
							.border_1()
							.border_color(move || theme().border)
							.p_3()
							.text_color(move || theme().card_foreground)
							.child(
								view()
									.flex_row()
									.items_center()
									.gap_2()
									.child(icon(Tabler::PlugConnected).size(px(16.0)))
									.child(
										text(format!("{server} / {tool}"))
											.font_weight(FontWeight::SEMIBOLD),
									),
							)
							.child(
								text(details)
									.text_size(px(12.0))
									.text_color(move || theme().card_foreground),
							)
							.into_element()
					}
				};
				let proposal_icon = match &proposal.kind {
					ProposalKind::File { .. } => Tabler::FileDiff,
					ProposalKind::Command { .. } => Tabler::Terminal,
					ProposalKind::McpCall { .. } => Tabler::PlugConnected,
				};
				let approve_ctrl = ctrl.clone();
				let reject_ctrl = ctrl.clone();
				view()
					.flex_1()
					.flex_col()
					.gap_2()
					.p_3()
					.min_h_0()
					.child(
						view()
							.flex_row()
							.gap_2()
							.items_center()
							.text_color(move || theme().card_foreground)
							.child(icon(proposal_icon).size(px(16.0)))
							.child(text(title).font_weight(FontWeight::SEMIBOLD))
							.child(
								text(note)
									.text_size(px(12.0))
									.text_color(move || theme().muted_foreground),
							),
					)
					.child(body)
					.child(
						view()
							.flex_row()
							.gap_2()
							.child(
								button()
									.test_id("approve")
									.px_4()
									.py_2()
									.rounded_md()
									.bg(move || theme().primary)
									.on_press(move || approve_ctrl.resolve_proposal(id, true))
									.child(icon_label(Tabler::Check, approve_label, move || {
										theme().primary_foreground
									})),
							)
							.child(
								button()
									.test_id("reject")
									.px_4()
									.py_2()
									.rounded_md()
									.border_1()
									.border_color(move || theme().border)
									.bg(move || theme().secondary)
									.on_press(move || reject_ctrl.resolve_proposal(id, false))
									.child(icon_label(Tabler::X, "拒否", move || {
										theme().secondary_foreground
									})),
							),
					)
					.into_element()
			}
		}))
		.child(dynamic({
			let ctrl = ctrl.clone();
			move || subagent_section(&ctrl)
		}))
		.child(context_footer(&ctrl))
}

/// The pending `ask_user` clarifying questions with an answer field, shown
/// in place of the proposal area until the user answers.
fn question_panel(ctrl: &Controller) -> AnyElement {
	let Some(question) = ctrl.pending_question.get() else {
		return view().into_element();
	};
	let mut questions = view().w_full().flex_col().gap_2();
	for (index, prompt) in question.questions.iter().enumerate() {
		questions = questions.child(
			view()
				.test_id(&format!("question-item-{index}"))
				.w_full()
				.p_3()
				.rounded_md()
				.bg(move || theme().muted)
				.child(
					text(prompt.clone())
						.text_size(px(13.0))
						.text_color(move || theme().card_foreground),
				),
		);
	}
	let answer_value = ctrl.clone();
	let answer_change = ctrl.clone();
	let submit_ctrl = ctrl.clone();
	let error_ctrl = ctrl.clone();
	view()
		.test_id("question-panel")
		.flex_1()
		.min_h_0()
		.flex_col()
		.gap_3()
		.p_4()
		.child(icon_label(
			Tabler::MessageQuestion,
			"エージェントからの質問",
			move || theme().card_foreground,
		))
		.child(
			text("不明瞭な点を確認します。回答を入力して送信してください。")
				.text_size(px(12.0))
				.text_color(move || theme().muted_foreground),
		)
		.child(questions)
		.child(field_caption("回答"))
		.child(
			input()
				.test_id("question-answer-input")
				.w_full()
				.multiline(true)
				.min_h(px(80.0))
				.placeholder("回答を入力…")
				.value(move || answer_value.question_answer.get())
				.on_change(move |value: &str| answer_change.set_question_answer(value)),
		)
		.child(dynamic(move || match error_ctrl.question_error.get() {
			Some(error) => text(format!("エラー: {error}"))
				.test_id("question-error")
				.text_size(px(12.0))
				.text_color(move || theme().destructive)
				.into_element(),
			None => view().into_element(),
		}))
		.child(
			view().w_full().flex_row().justify_end().child(
				button()
					.test_id("answer-question")
					.px_4()
					.py_2()
					.rounded_md()
					.bg(move || theme().primary)
					.on_press(move || submit_ctrl.answer_question())
					.child(icon_label(Tabler::Send, "回答する", move || {
						theme().primary_foreground
					})),
			),
		)
		.into_element()
}

/// The sub-agents started through the `subagent` tool, shown between the
/// proposal area and the context footer (empty when there are none).
fn subagent_section(ctrl: &Controller) -> AnyElement {
	let agents = ctrl.subagents.get();
	if agents.is_empty() {
		return view().into_element();
	}
	let mut section = view()
		.test_id("subagent-list")
		.w_full()
		.flex_col()
		.gap_2()
		.px_4()
		.py_3()
		.border_t_1()
		.border_color(move || theme().border)
		.child(icon_label(
			Tabler::Robot,
			"サブエージェント",
			move || theme().card_foreground,
		));
	for agent in agents {
		let id = agent.id.clone();
		let name = agent.name.clone();
		let status = agent.status.label();
		let running = agent.status == crate::core::subagent::SubagentStatus::Running;
		let detail = match &agent.status {
			crate::core::subagent::SubagentStatus::Completed(text) => truncate(text, 400),
			crate::core::subagent::SubagentStatus::Failed(error) => truncate(error, 400),
			_ => agent.prompt.clone(),
		};
		let cancel_ctrl = ctrl.clone();
		let mut row =
			view()
				.test_id(&format!("subagent-{id}"))
				.w_full()
				.flex_col()
				.gap_1()
				.p_2()
				.rounded_md()
				.bg(move || theme().muted)
				.child(
					view()
						.flex_row()
						.items_center()
						.justify_between()
						.gap_2()
						.child(
							text(format!("{name} ({id})"))
								.text_size(px(12.0))
								.font_weight(FontWeight::SEMIBOLD)
								.text_color(move || theme().card_foreground),
						)
						.child(text(status.to_string()).text_size(px(11.0)).text_color(
							move || {
								if running {
									theme().muted_foreground
								} else {
									theme().card_foreground
								}
							},
						)),
				)
				.child(
					text(detail)
						.text_size(px(11.0))
						.text_color(move || theme().muted_foreground),
				);
		if running {
			row = row.child(
				button()
					.test_id(&format!("cancel-subagent-{id}"))
					.px_2()
					.py_1()
					.rounded_md()
					.border_1()
					.border_color(move || theme().border)
					.bg(move || theme().card)
					.on_press(move || cancel_ctrl.cancel_subagent(&id))
					.child(icon_label(Tabler::X, "停止", move || theme().foreground)),
			);
		}
		section = section.child(row);
	}
	section.into_element()
}

/// The todo list the agent maintains with the `set_todo` tool, shown at the
/// top of the review pane (empty when there is none).
fn todo_section(ctrl: &Controller) -> AnyElement {
	let todos = ctrl.todos.get();
	if todos.is_empty() {
		return view().into_element();
	}
	let done = todos
		.iter()
		.filter(|item| item.status == crate::core::todo::TodoStatus::Completed)
		.count();
	let mut section = view()
		.test_id("todo-list")
		.w_full()
		.flex_col()
		.gap_2()
		.px_4()
		.py_3()
		.border_b_1()
		.border_color(move || theme().border)
		.child(
			view()
				.flex_row()
				.items_center()
				.justify_between()
				.child(icon_label(Tabler::ListCheck, "ToDo", move || {
					theme().card_foreground
				}))
				.child(
					text(format!("{done}/{}", todos.len()))
						.text_size(px(11.0))
						.text_color(move || theme().muted_foreground),
				),
		);
	for (index, item) in todos.iter().enumerate() {
		let status = item.status;
		let completed = status == crate::core::todo::TodoStatus::Completed;
		let in_progress = status == crate::core::todo::TodoStatus::InProgress;
		let glyph = if completed {
			Tabler::CircleCheck
		} else if in_progress {
			Tabler::Loader2
		} else {
			Tabler::Circle
		};
		section = section.child(
			view()
				.test_id(&format!("todo-item-{index}"))
				.w_full()
				.flex_row()
				.items_center()
				.gap_2()
				.child(icon(glyph).size(px(14.0)).text_color(move || {
					if completed {
						theme().muted_foreground
					} else if in_progress {
						theme().primary
					} else {
						theme().card_foreground
					}
				}))
				.child(
					text(item.content.clone())
						.text_size(px(12.0))
						.font_weight(if in_progress {
							FontWeight::SEMIBOLD
						} else {
							FontWeight::NORMAL
						})
						.text_color(move || {
							if completed {
								theme().muted_foreground
							} else {
								theme().card_foreground
							}
						}),
				)
				.child(
					text(status.label())
						.text_size(px(11.0))
						.text_color(move || theme().muted_foreground),
				),
		);
	}
	section.into_element()
}

/// The bottom footer showing estimated context window usage. The system
/// prompt part is recomputed only when the workspace or prompt settings
/// change; the conversation part updates with each message.
fn context_footer(ctrl: &Controller) -> impl IntoElement + use<> {
	let ctrl = ctrl.clone();
	view()
		.test_id("context-usage")
		.flex_col()
		.gap_1()
		.px_3()
		.py_2()
		.border_t_1()
		.border_color(move || theme().border)
		.child(dynamic({
			let ctrl = ctrl.clone();
			move || {
				let workspace = ctrl.workspace.get();
				let settings = ctrl.prompt_settings.get();
				let mode = ctrl.mode.get();
				let system_tokens =
					ctrl.system_prompt_tokens(workspace.as_deref(), &settings, mode);
				let limit = ctrl.context_limit_tokens();
				view()
					.flex_col()
					.gap_1()
					.child(dynamic({
						let ctrl = ctrl.clone();
						move || {
							let Some(limit) = limit else {
								return view()
									.flex_row()
									.items_center()
									.justify_between()
									.child(icon_label(
										Tabler::Gauge,
										"コンテキスト",
										move || theme().muted_foreground,
									))
									.child(
										view()
											.flex_row()
											.items_center()
											.gap_2()
											.child(
												text("無効")
													.test_id("context-usage-disabled")
													.text_size(px(12.0))
													.font_weight(FontWeight::SEMIBOLD)
													.text_color(move || theme().muted_foreground),
											)
											.child(compact_context_button(&ctrl)),
									)
									.into_element();
							};
							let used = system_tokens
								.saturating_add(context::messages_tokens(&ctrl.conversation.get()));
							let percent = context::percent(used, limit);
							let fraction = (used as f32 / limit.max(1) as f32).clamp(0.0, 1.0);
							let danger = percent >= 90;
							view()
								.flex_col()
								.gap_1()
								.child(
									view()
										.flex_row()
										.items_center()
										.justify_between()
										.child(icon_label(
											Tabler::Gauge,
											"コンテキスト",
											move || theme().muted_foreground,
										))
										.child(
											view()
												.flex_row()
												.items_center()
												.gap_2()
												.child(
													text(format!("{percent}%"))
														.text_size(px(12.0))
														.font_weight(FontWeight::SEMIBOLD)
														.text_color(move || {
															if danger {
																theme().destructive
															} else {
																theme().card_foreground
															}
														}),
												)
												.child(compact_context_button(&ctrl)),
										),
								)
								.child(
									view()
										.w_full()
										.h(px(6.0))
										.rounded_md()
										.bg(move || theme().muted)
										.overflow_hidden()
										.child(
											view()
												.h_full()
												.w(move || Length::from(relative(fraction)))
												.bg(move || {
													if danger {
														theme().destructive
													} else {
														theme().primary
													}
												}),
										),
								)
								.child(
									view().test_id("context-usage-summary").child(
										text(format!(
											"推定 {} / {} トークン",
											context::format_tokens(used),
											context::format_tokens(limit)
										))
										.text_size(px(11.0))
										.text_color(move || theme().muted_foreground),
									),
								)
								.into_element()
						}
					}))
					.into_element()
			}
		}))
}

/// The manual context compression button shown in the context footer (also
/// available as `/compact` when context display is disabled).
fn compact_context_button(ctrl: &Controller) -> impl IntoElement + use<> {
	let label_ctrl = ctrl.clone();
	let press_ctrl = ctrl.clone();
	button()
		.test_id("compact-context")
		.px_2()
		.py_1()
		.rounded_md()
		.border_1()
		.border_color(move || theme().border)
		.bg(move || theme().card)
		.on_press(move || press_ctrl.compact_context())
		.child(
			view()
				.flex_row()
				.items_center()
				.gap_2()
				.text_color(move || {
					if label_ctrl.compacting.get() {
						theme().muted_foreground
					} else {
						theme().card_foreground
					}
				})
				.child(icon(Tabler::Fold).size(px(14.0)))
				.child(
					text(move || {
						if label_ctrl.compacting.get() {
							"圧縮中…".to_string()
						} else {
							"圧縮".to_string()
						}
					})
					.text_size(px(12.0)),
				),
		)
}
