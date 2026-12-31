//! The left sidebar: workspace picker, status and the settings button.

use nsh_base::{button, input, theme};
use nsh_core::file_dialog::OpenDialog;
use nsh_core::prelude::*;
use nsh_icon_tabler::Tabler;

use super::controller::Controller;
use super::widgets::{display_path, icon_label, label, labeled_icon_reactive, modal_frame};
use crate::core::session::SessionMeta;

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

	let terminal = nsh_core::element::idiom() == nsh_core::platform::Idiom::Terminal;
	let width = move || {
		px(super::widgets::sidebar_width(
			window().width.0,
			nsh_core::element::idiom() == nsh_core::platform::Idiom::Terminal,
		))
	};
	let workspace_input = input()
		.test_id("workspace-input")
		.flex_1()
		.min_w_0()
		.value(move || ctrl.workspace_input.get())
		.placeholder(move || t!("sidebar.workspace_placeholder"))
		.on_change({
			let ctrl = ctrl.clone();
			move |value: &str| ctrl.workspace_input.set(value.to_string())
		})
		.on_submit({
			let ctrl = ctrl.clone();
			move |_: &str| ctrl.open_workspace()
		});
	let pick_button = button()
		.test_id("pick-folder")
		.px_3()
		.py_2()
		.rounded_md()
		.border_1()
		.border_color(move || theme().border)
		.bg(move || theme().card)
		.on_press(pick_folder)
		.child(
			labeled_icon_reactive(Tabler::FolderSearch, move || t!("sidebar.pick_folder"))
				.size(px(16.0))
				.text_color(move || theme().foreground),
		);
	let workspace_controls: AnyElement = if terminal {
		view()
			.flex_col()
			.gap_2()
			.child(workspace_input)
			.child(pick_button)
			.into_element()
	} else {
		view()
			.flex_row()
			.items_center()
			.gap_2()
			.child(workspace_input)
			.child(pick_button)
			.into_element()
	};
	view()
		.w(width)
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
						view().flex_col().gap_1().child(
							text("fhrk-78/harness")
								.text_size(px(20.0))
								.font_weight(FontWeight::SEMIBOLD),
						),
					)
					// Workspace
					.child(
						view()
							.flex_col()
							.gap_2()
							.child(label(Tabler::FolderOpen, move || t!("sidebar.workspace")))
							.child(workspace_controls),
					)
					// Sessions
					.child(
						view()
							.flex_col()
							.gap_2()
							.child(label(Tabler::Messages, move || t!("sidebar.sessions")))
							.child(dynamic({
								let ctrl = ctrl.clone();
								move || {
									let sessions = ctrl.sessions.get();
									let active = ctrl.active_session.get();
									let mut column = view().flex_col().gap_1();
									if sessions.is_empty() {
										return column.child(
											text(move || t!("sidebar.no_sessions"))
												.text_size(px(12.0))
												.text_color(move || theme().muted_foreground),
										);
									}
									let mut groups: Vec<(
										Option<String>,
										String,
										Vec<(usize, SessionMeta)>,
									)> = Vec::new();
									for (index, session) in sessions.into_iter().enumerate() {
										let group_key = session.workspace.as_deref().map(|path| {
											if cfg!(windows) {
												path.to_ascii_lowercase()
											} else {
												path.to_string()
											}
										});
										let group_label = session
											.workspace
											.as_deref()
											.map(folder_name)
											.unwrap_or_else(|| t!("sidebar.no_folder"));
										if let Some((_, _, items)) =
											groups.iter_mut().find(|(key, _, _)| *key == group_key)
										{
											items.push((index, session));
										} else {
											groups.push((
												group_key,
												group_label,
												vec![(index, session)],
											));
										}
									}
									for (group_index, (_, group_label, items)) in
										groups.into_iter().enumerate()
									{
										let mut group = view()
											.test_id(&format!("session-group-{group_index}"))
											.flex_col()
											.gap_1()
											.child(
												view()
													.test_id(&format!(
														"session-group-header-{group_index}"
													))
													.w_full()
													.child(label(Tabler::Folder, group_label)),
											);
										for (index, session) in items {
											let selected =
												active.as_deref() == Some(session.id.as_str());
											let click_ctrl = ctrl.clone();
											let delete_ctrl = ctrl.clone();
											let id = session.id.clone();
											let delete_id = session.id.clone();
											group = group.child(
												view()
													.flex_row()
													.items_center()
													.gap_1()
													.child(
														view().flex_1().min_w_0().child(
															button()
																.test_id(&format!(
																	"session-{index}"
																))
																.w_full()
																.flex_col()
																.items_start()
																.gap_1()
																.px_3()
																.py_2()
																.rounded_md()
																.border_1()
																.border_color(move || {
																	theme().border
																})
																.bg(move || {
																	if selected {
																		theme().primary
																	} else {
																		theme().card
																	}
																})
																.on_press(move || {
																	click_ctrl.select_session(&id)
																})
																.child(
																	text(session.title)
																		.w_full()
																		.truncate()
																		.text_size(px(12.0))
																		.font_weight(
																			FontWeight::SEMIBOLD,
																		)
																		.text_color(move || {
																			if selected {
																				theme()
																					.primary_foreground
																			} else {
																				theme().foreground
																			}
																		}),
																),
														),
													)
													.child(
														button()
															.test_id(&format!(
																"delete-session-{index}"
															))
															.px_2()
															.py_2()
															.rounded_md()
															.border_1()
															.border_color(move || theme().border)
															.bg(move || theme().card)
															.on_press(move || {
																delete_ctrl
																	.ask_delete_session(&delete_id)
															})
															.child(
																labeled_icon_reactive(
																	Tabler::Trash,
																	move || {
																		t!("sidebar.delete_session")
																	},
																)
																.size(px(14.0))
																.text_color(move || {
																	theme().muted_foreground
																}),
															),
													),
											);
										}
										column = column.child(group);
									}
									column
								}
							})),
					)
					// Errors (shown only when there is one)
					.child(when(
						{
							let ctrl = ctrl.clone();
							move || ctrl.error.get().is_some()
						},
						{
							let ctrl = ctrl.clone();
							move || {
								text(move || {
									t!("common.error", error = ctrl.error.get().unwrap_or_default())
								})
								.text_size(px(12.0))
								.text_color(move || theme().destructive)
							}
						},
					)),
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
						.child(icon_label(
							Tabler::Settings,
							move || t!("sidebar.settings"),
							move || theme().foreground,
						)),
				),
		)
}

/// The confirmation dialog for deleting a session.
pub(super) fn confirm_delete_session_dialog(ctrl: &Controller) -> impl IntoElement {
	let ctrl = ctrl.clone();
	when(
		{
			let ctrl = ctrl.clone();
			move || ctrl.session_delete.get().is_some()
		},
		move || {
			let title = ctrl
				.session_delete
				.get_untracked()
				.map(|meta| meta.title)
				.unwrap_or_default();
			let close_ctrl = ctrl.clone();
			let cancel_ctrl = ctrl.clone();
			let confirm_ctrl = ctrl.clone();
			modal_frame(t!("sidebar.delete_session"), {
				view()
					.test_id("confirm-delete-session-dialog")
					.w(px(420.0))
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
								Tabler::AlertTriangle,
								move || t!("sidebar.delete_session"),
								move || theme().foreground,
							))
							.child(
								button()
									.test_id("close-confirm-delete-session")
									.px_2()
									.py_2()
									.rounded_md()
									.on_press(move || close_ctrl.cancel_delete_session())
									.child(
										labeled_icon_reactive(Tabler::X, move || {
											t!("common.close")
										})
										.size(px(16.0))
										.text_color(move || theme().muted_foreground),
									),
							),
					)
					.child(
						text(t!("sidebar.delete_confirm", title = title))
							.text_size(px(14.0))
							.font_weight(FontWeight::SEMIBOLD),
					)
					.child(
						text(move || t!("sidebar.delete_irreversible"))
							.text_size(px(12.0))
							.text_color(move || theme().muted_foreground),
					)
					.child(
						view()
							.flex_row()
							.justify_end()
							.gap_2()
							.child(
								button()
									.test_id("cancel-delete-session")
									.px_4()
									.py_2()
									.rounded_md()
									.border_1()
									.border_color(move || theme().border)
									.bg(move || theme().card)
									.on_press(move || cancel_ctrl.cancel_delete_session())
									.child(icon_label(
										Tabler::X,
										move || t!("common.cancel"),
										move || theme().foreground,
									)),
							)
							.child(
								button()
									.test_id("confirm-delete-session")
									.px_4()
									.py_2()
									.rounded_md()
									.bg(move || theme().destructive)
									.on_press(move || confirm_ctrl.confirm_delete_session())
									.child(icon_label(
										Tabler::Trash,
										move || t!("sidebar.delete_confirm_button"),
										move || AdaptiveColor::rgb(0xffffff, 0xffffff),
									)),
							),
					)
			})
		},
	)
}

/// The last path component of a workspace path for the session rows.
fn folder_name(path: &str) -> String {
	let path = display_path(path);
	let name = path
		.rsplit(['\\', '/'])
		.find(|part| !part.is_empty())
		.unwrap_or("");
	if name.is_empty() {
		path
	} else {
		name.to_string()
	}
}
