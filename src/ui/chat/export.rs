//! Conversation Markdown export button and modal.

use nsh_base::{button, input, theme};
use nsh_core::prelude::*;
use nsh_icon_tabler::{Tabler, icon};

use crate::ui::controller::Controller;
use crate::ui::widgets::{field_caption, icon_label, labeled_icon_reactive, modal_frame};

/// The chat header's export button: opens the Markdown export modal when the
/// conversation has messages.
pub(in crate::ui) fn export_button(ctrl: &Controller) -> AnyElement {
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
				.child(text(move || t!("export.action")).text_size(px(12.0))),
		)
		.into_element()
}

/// The modal for exporting the active conversation as a Markdown file:
/// suggested path input, optional system save dialog and confirm/cancel.
pub(in crate::ui) fn export_dialog(ctrl: &Controller) -> impl IntoElement {
	let ctrl = ctrl.clone();
	when(
		{
			let ctrl = ctrl.clone();
			move || ctrl.export_open.get()
		},
		move || export_dialog_panel(&ctrl),
	)
}

pub(in crate::ui) fn export_dialog_panel(ctrl: &Controller) -> AnyElement {
	let close_ctrl = ctrl.clone();
	let cancel_ctrl = ctrl.clone();
	let confirm_ctrl = ctrl.clone();
	let pick_ctrl = ctrl.clone();
	let path_value = ctrl.clone();
	let path_change = ctrl.clone();
	let submit_ctrl = ctrl.clone();
	let error_ctrl = ctrl.clone();
	modal_frame(t!("export.title"), {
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
						move || t!("export.title"),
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
								labeled_icon_reactive(Tabler::X, move || t!("common.close"))
									.size(px(16.0))
									.text_color(move || theme().muted_foreground),
							),
					),
			)
			.child(
				text(move || t!("export.description"))
					.text_size(px(12.0))
					.text_color(move || theme().muted_foreground),
			)
			.child(field_caption(move || t!("export.path")))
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
							.placeholder(move || t!("export.path_placeholder"))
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
							.child(icon_label(
								Tabler::FolderSearch,
								move || t!("export.browse"),
								move || theme().foreground,
							)),
					),
			)
			.child(dynamic(move || match error_ctrl.export_error.get() {
				Some(error) => text(t!("common.error", error = error))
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
							.child(icon_label(
								Tabler::X,
								move || t!("common.cancel"),
								move || theme().foreground,
							)),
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
								move || t!("export.action"),
								move || theme().primary_foreground,
							)),
					),
			)
	})
	.into_element()
}
