//! The left sidebar: workspace picker, status and the settings button.

use nsh_base::{button, input, theme};
use nsh_core::file_dialog::OpenDialog;
use nsh_core::prelude::*;
use nsh_icon_tabler::{Tabler, icon, labeled_icon};

use super::controller::Controller;
use super::widgets::{display_path, icon_label, label, status_text};

/// The left sidebar: workspace picker and status on a scrollable body, with
/// the settings button pinned to the bottom.
pub(super) fn sidebar(ctrl: &Controller) -> impl IntoElement {
	let ctrl = ctrl.clone();
	let pick_folder = {
		let ctrl = ctrl.clone();
		move || {
			let ctrl = ctrl.clone();
			spawn(async move {
				match pick_paths(OpenDialog::folders()).await {
					Ok(Some(paths)) => {
						if let Some(path) = paths.first() {
							ctrl.workspace_input
								.set(path.to_string_lossy().into_owned());
							ctrl.open_workspace();
						}
					}
					Ok(None) => {}
					Err(error) => ctrl.error.set(Some(error)),
				}
			});
		}
	};

	view()
		.w(px(280.0))
		.h_full()
		.flex_shrink_0()
		.flex_col()
		.bg(move || theme().sidebar)
		.border_r_1()
		.border_color(move || theme().sidebar_border)
		// Scrollable body
		.child(
			scroll().flex_1().min_h_0().w_full().child(
				view()
					.w_full()
					.flex_col()
					.gap_3()
					.p_3()
					.text_color(move || theme().sidebar_foreground)
					// Header
					.child(
						view()
							.flex_col()
							.gap_1()
							.child(
								view()
									.flex_row()
									.items_center()
									.gap_2()
									.child(
										icon(Tabler::Robot)
											.size(px(22.0))
											.text_color(move || theme().primary),
									)
									.child(
										text("fhrk-78/harness")
											.text_size(px(20.0))
											.font_weight(FontWeight::SEMIBOLD),
									),
							)
							.child(
								text("AI コーディングハーネス")
									.text_size(px(12.0))
									.text_color(move || theme().muted_foreground),
							),
					)
					// Workspace
					.child(
						view()
							.flex_col()
							.gap_2()
							.child(label(Tabler::FolderOpen, "ワークスペース"))
							.child(
								view()
									.flex_row()
									.items_center()
									.gap_2()
									.child(
										input()
											.test_id("workspace-input")
											.flex_1()
											.min_w_0()
											.value(move || ctrl.workspace_input.get())
											.placeholder("フォルダのパス (Enter で適用)")
											.on_change({
												let ctrl = ctrl.clone();
												move |value: &str| {
													ctrl.workspace_input.set(value.to_string())
												}
											})
											.on_submit({
												let ctrl = ctrl.clone();
												move |_: &str| ctrl.open_workspace()
											}),
									)
									.child(
										button()
											.test_id("pick-folder")
											.px_3()
											.py_2()
											.rounded_md()
											.border_1()
											.border_color(move || theme().border)
											.bg(move || theme().card)
											.on_press(pick_folder)
											.child(
												labeled_icon(
													Tabler::FolderSearch,
													"フォルダを選択",
												)
												.size(px(16.0))
												.text_color(move || theme().foreground),
											),
									),
							)
							.child(dynamic({
								let ctrl = ctrl.clone();
								move || match ctrl.workspace.get() {
									Some(path) => {
										text(format!("開いているフォルダ: {}", display_path(&path)))
											.text_size(px(12.0))
											.text_color(move || theme().muted_foreground)
									}
									None => text("フォルダが選択されていません")
										.text_size(px(12.0))
										.text_color(move || theme().muted_foreground),
								}
							})),
					)
					// Status
					.child(
						view()
							.flex_col()
							.gap_1()
							.child(label(Tabler::Activity, "状態"))
							.child(dynamic({
								let ctrl = ctrl.clone();
								move || {
									text(status_text(&ctrl))
										.text_size(px(12.0))
										.text_color(move || theme().foreground)
								}
							}))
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
							)),
					),
			),
		)
		// Settings button pinned at the bottom
		.child(
			view()
				.w_full()
				.p_3()
				.border_t_1()
				.border_color(move || theme().sidebar_border)
				.child(
					button()
						.test_id("open-settings-dialog")
						.w_full()
						.px_3()
						.py_2()
						.rounded_md()
						.border_1()
						.border_color(move || theme().border)
						.bg(move || theme().card)
						.on_press({
							let ctrl = ctrl.clone();
							move || ctrl.open_settings()
						})
						.child(icon_label(Tabler::Settings, "設定", move || {
							theme().foreground
						})),
				),
		)
}
