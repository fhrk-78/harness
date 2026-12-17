//! The left sidebar: workspace picker, provider profiles, models and status.

use nsh_base::{button, input, theme};
use nsh_core::file_dialog::OpenDialog;
use nsh_core::prelude::*;
use nsh_icon_tabler::{Tabler, icon, labeled_icon};

use crate::providers;

use super::controller::Controller;
use super::widgets::{display_path, icon_label, label, status_text};

/// The left sidebar: workspace picker, provider profiles and models, status.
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

	scroll()
		.w(px(280.0))
		.h_full()
		.flex_shrink_0()
		.bg(move || theme().sidebar)
		.border_r_1()
		.border_color(move || theme().sidebar_border)
		.child(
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
											labeled_icon(Tabler::FolderSearch, "フォルダを選択")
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
				// Provider profiles
				.child(
					view()
						.flex_col()
						.gap_2()
						.child(label(Tabler::Plug, "プロバイダ"))
						.child(dynamic({
							let ctrl = ctrl.clone();
							move || {
								let profiles = ctrl.profiles.get();
								let mut column = view().flex_col().gap_2();
								column = column.child(provider_button(
									&ctrl,
									None,
									providers::MOCK_NAME,
									"provider-mock",
								));
								for (index, profile) in profiles.iter().enumerate() {
									let edit_ctrl = ctrl.clone();
									let edit_name = profile.name.clone();
									column = column.child(
										view()
											.flex_row()
											.items_center()
											.gap_2()
											.child(view().flex_1().child(provider_button(
												&ctrl,
												Some(profile.name.clone()),
												&profile.name,
												&format!("provider-profile-{index}"),
											)))
											.child(
												button()
													.test_id(&format!("edit-provider-{index}"))
													.px_2()
													.py_2()
													.rounded_md()
													.border_1()
													.border_color(move || theme().border)
													.bg(move || theme().card)
													.on_press(move || {
														edit_ctrl.open_edit(&edit_name)
													})
													.child(
														labeled_icon(Tabler::Pencil, "編集")
															.size(px(14.0))
															.text_color(move || {
																theme().muted_foreground
															}),
													),
											),
									);
								}
								column
							}
						}))
						.child(dynamic({
							let ctrl = ctrl.clone();
							move || {
								let profile = ctrl.selected_provider.get().and_then(|name| {
									ctrl.profiles.get().into_iter().find(|p| p.name == name)
								});
								let summary = match profile {
									Some(profile) => format!(
										"{} / {}\n{} · {}",
										profile.name,
										ctrl.selected_model.get(),
										profile.base_url,
										profile.api.label()
									),
									None => "テスト・デモ用の応答を返します".to_string(),
								};
								text(summary)
									.text_size(px(12.0))
									.text_color(move || theme().muted_foreground)
							}
						}))
						.child(dynamic({
							let ctrl = ctrl.clone();
							move || {
								let models = ctrl
									.selected_provider
									.get()
									.and_then(|name| {
										ctrl.profiles.get().into_iter().find(|p| p.name == name)
									})
									.map(|p| p.models)
									.unwrap_or_default();
								let mut column = view().flex_col().gap_2();
								if models.is_empty() {
									return column;
								}
								let selected_model = ctrl.selected_model.get();
								column = column.child(label(Tabler::Cpu, "モデル"));
								for (index, model) in models.into_iter().enumerate() {
									let active = model == selected_model;
									let model_ctrl = ctrl.clone();
									let pressed_model = model.clone();
									column = column.child(
										button()
											.test_id(&format!("model-{index}"))
											.w_full()
											.flex_row()
											.items_center()
											.gap_2()
											.px_3()
											.py_2()
											.rounded_md()
											.border_1()
											.border_color(move || theme().border)
											.bg(move || {
												if active {
													theme().primary
												} else {
													theme().card
												}
											})
											.on_press(move || {
												model_ctrl.select_model(pressed_model.clone())
											})
											.child(text(model).text_size(px(12.0)).text_color(
												move || {
													if active {
														theme().primary_foreground
													} else {
														theme().foreground
													}
												},
											)),
									);
								}
								column
							}
						})),
				)
				// Register a provider (dialog)
				.child(
					button()
						.test_id("open-register-dialog")
						.w_full()
						.px_3()
						.py_2()
						.rounded_md()
						.border_1()
						.border_color(move || theme().border)
						.bg(move || theme().card)
						.on_press({
							let ctrl = ctrl.clone();
							move || ctrl.open_register()
						})
						.child(icon_label(
							Tabler::Plus,
							"プロバイダを登録",
							move || theme().foreground,
						)),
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
										format!("エラー: {}", ctrl.error.get().unwrap_or_default())
									})
									.text_size(px(12.0))
									.text_color(move || theme().destructive)
								}
							},
						)),
				),
		)
}

fn provider_button(
	ctrl: &Controller,
	name: Option<String>,
	label: &str,
	test_id: &str,
) -> impl IntoElement {
	let ctrl = ctrl.clone();
	let selection_for_bg = name.clone();
	let selection_for_color = name.clone();
	let glyph = if name.is_some() {
		Tabler::Api
	} else {
		Tabler::Flask
	};
	button()
		.test_id(test_id)
		.w_full()
		.px_3()
		.py_2()
		.rounded_md()
		.border_1()
		.border_color(move || theme().border)
		.bg(move || {
			if ctrl.selected_provider.get() == selection_for_bg {
				theme().primary
			} else {
				theme().card
			}
		})
		.on_press({
			let ctrl = ctrl.clone();
			move || ctrl.select_provider(name.clone())
		})
		.child(icon_label(glyph, label, move || {
			if ctrl.selected_provider.get() == selection_for_color {
				theme().primary_foreground
			} else {
				theme().foreground
			}
		}))
}
