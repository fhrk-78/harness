//! Composer controls: candidate panels, attachments and mode/approval/model pickers.

use super::super::widgets::labeled_icon_reactive;
use nsh_base::{SelectEntry, SelectGroup, SelectItem, button, select, theme};
use nsh_core::prelude::*;
use nsh_icon_tabler::{Tabler, icon};

use crate::agent::{AgentMode, ApprovalPolicy};
use crate::ui::controller::{Controller, matching_slash_commands};

/// Candidate panels above the composer: the `@` mention panel while an `@`
/// mention is being typed, otherwise the slash command panel. Pressing one
/// fills the input and returns focus.
pub(super) fn composer_candidates(ctrl: &Controller, input_ref: ElementRef) -> AnyElement {
	if !ctrl.mention_candidates().is_empty() {
		return mention_candidates(ctrl, input_ref);
	}
	slash_command_candidates(ctrl, input_ref)
}

/// The composer button that opens the system file picker for attachments.
pub(super) fn attach_file_button(ctrl: &Controller) -> AnyElement {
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
			labeled_icon_reactive(Tabler::Paperclip, move || t!("composer.attach_file"))
				.size(px(16.0))
				.text_color(move || theme().foreground),
		)
		.into_element()
}

/// Files picked for the next message, shown as removable rows above the
/// composer input.
pub(super) fn pending_attachments_panel(ctrl: &Controller) -> AnyElement {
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
					view().flex_1().min_w_0().child(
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
							labeled_icon_reactive(Tabler::X, move || {
								t!("composer.remove_attachment")
							})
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
pub(super) fn mention_candidates(ctrl: &Controller, input_ref: ElementRef) -> AnyElement {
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
							text(move || t!("composer.mention_title"))
								.text_size(px(11.0))
								.text_color(move || theme().muted_foreground),
						),
				)
				.child(
					text(move || t!("composer.candidate_hint"))
						.text_size(px(10.0))
						.text_color(move || theme().muted_foreground),
				),
		);
	for (index, candidate) in candidates.into_iter().enumerate() {
		let highlighted = index == selected;
		let press_ctrl = ctrl.clone();
		let label = candidate.label();
		let press_label = label.clone();
		let kind = t!(candidate.kind_label());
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
					.child(text(kind).text_size(px(10.0)).text_color(move || {
						if highlighted {
							theme().primary_foreground
						} else {
							theme().muted_foreground
						}
					})),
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
pub(super) fn slash_command_candidates(ctrl: &Controller, input_ref: ElementRef) -> AnyElement {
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
							text(move || t!("composer.slash_title"))
								.text_size(px(11.0))
								.text_color(move || theme().muted_foreground),
						),
				)
				.child(
					text(move || t!("composer.candidate_hint"))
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
					text(t!(command.description))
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
pub(super) fn mode_toggle(ctrl: &Controller) -> AnyElement {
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

pub(super) fn mode_button(ctrl: &Controller, mode: AgentMode, test_id: &str) -> impl IntoElement {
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
			text(t!(mode.label_key()))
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

pub(super) fn approval_policy_width(label: &str) -> f32 {
	(text_width(label, 12.0) + 76.0).clamp(112.0, 160.0)
}

/// The approval-policy selector in the composer's lower row, next to the
/// mode switch and model selector.
pub(super) fn approval_policy_select(ctrl: &Controller) -> AnyElement {
	let ctrl = ctrl.clone();
	let items: Vec<SelectItem> = [
		ApprovalPolicy::Manual,
		ApprovalPolicy::Auto,
		ApprovalPolicy::FullAccess,
	]
	.into_iter()
	.map(|policy| SelectItem::new(policy.key(), t!(policy.label_key())))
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
		.accessibility_label(t!("composer.approval_policy_a11y"))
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
					text(move || t!(trigger_ctrl.approval_policy.get().label_key()))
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
			px(approval_policy_width(&t!(width_ctrl
				.approval_policy
				.get()
				.label_key())))
		})
		.into_element()
}

/// Separates the provider and model inside a chat model-select value.
const MODEL_KEY_SEPARATOR: char = '\u{1f}';

pub(super) fn model_key(provider: &str, model: &str) -> String {
	format!("{provider}{MODEL_KEY_SEPARATOR}{model}")
}

pub(super) fn text_width(text: &str, font_size: f32) -> f32 {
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
pub(super) fn model_selector_width(label: &str) -> f32 {
	(text_width(label, 12.0) + 76.0).clamp(128.0, 280.0)
}

pub(super) fn selector_label(ctrl: &Controller) -> String {
	let model = ctrl.selected_model.get();
	match ctrl.selected_provider.get() {
		Some(provider) if !model.is_empty() => {
			format!("{} / {model}", ctrl.provider_label(&provider))
		}
		_ => t!("composer.select_model"),
	}
}

/// The composer's model selector: a grouped dropdown over every enabled
/// provider's loaded models (genai adapters and custom providers, with the
/// provider name as the group header), shown next to the message input.
/// Empty (not rendered) when no provider has models.
pub(super) fn model_selector(ctrl: &Controller) -> AnyElement {
	let ctrl = ctrl.clone();
	let providers = ctrl.enabled_provider_models();
	let mut items = Vec::new();
	let mut options_width: f32 = 0.0;
	for provider in &providers {
		let label = &provider.label;
		let key = &provider.key;
		options_width = options_width.max(text_width(label, 11.0) + 32.0);
		for model in &provider.models {
			options_width = options_width.max(text_width(model, 12.0) + 40.0);
			items.push(SelectItem::new(model_key(key, model), model.clone()).group(label.clone()));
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
		.accessibility_label(t!("composer.model_a11y"))
		.searchable(true)
		.search_placeholder(t!("composer.model_search"))
		.search_accessibility_label(t!("composer.model_search"))
		.search_test_id("chat-model-search")
		.empty(
			text(move || t!("composer.model_no_match"))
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
