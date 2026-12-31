//! The app's UI: the controller (state and actions) and the views drawn
//! from it, split by region: sidebar, chat, review pane, full-page settings
//! view, with small shared helpers in `widgets`.

mod chat;
pub(crate) mod controller;
mod onboarding;
mod review;
mod settings;
mod sidebar;
mod widgets;

use nsh_base::theme;
use nsh_core::prelude::*;
use nsh_icon_tabler::Tabler;

use crate::ui::widgets::icon_label;

pub(crate) use controller::Controller;

/// The app's content: the workspace layout (sidebar, chat column, review
/// pane) or the full-page settings view, plus the session delete dialog.
pub(crate) fn shell(ctrl: &Controller) -> impl IntoElement + use<> {
	let ctrl = ctrl.clone();
	view()
		.relative()
		.flex_1()
		.h_full()
		.min_h_0()
		.flex_col()
		.bg(move || theme().background)
		.text_color(move || theme().foreground)
		.p_safe_area()
		.child(dynamic({
			let ctrl = ctrl.clone();
			move || {
				if ctrl.onboarding.get().is_some() {
					onboarding::onboarding_page(&ctrl).into_element()
				} else if ctrl.show_settings.get() {
					settings::settings_page(&ctrl).into_element()
				} else {
					app_layout(&ctrl).into_element()
				}
			}
		}))
		.child(sidebar::confirm_delete_session_dialog(&ctrl))
		.child(settings::edit_mcp_dialog(&ctrl))
		.child(chat::export_dialog(&ctrl))
		.child(copy_notice(&ctrl))
}

/// A short-lived notice at the top of the screen (e.g. after copying a chat
/// message). Hidden while `copy_notice` is empty; it does not take presses.
fn copy_notice(ctrl: &Controller) -> impl IntoElement + use<> {
	let ctrl = ctrl.clone();
	when(
		move || ctrl.copy_notice.get().is_some() && !ctrl.show_settings.get(),
		move || {
			overlay()
				.left_0()
				.right_0()
				.top_0()
				.flex_col()
				.items_center()
				.pt_4()
				.pointer_events(PointerEvents::None)
				.child(
					view()
						.test_id("copy-notice")
						.px_4()
						.py_2()
						.rounded_md()
						.border_1()
						.border_color(move || theme().border)
						.bg(move || theme().card)
						.shadow_lg()
						.child(icon_label(
							Tabler::Check,
							ctrl.copy_notice.get_untracked().unwrap_or_default(),
							move || theme().foreground,
						)),
				)
		},
	)
}

/// The normal workspace: sidebar on the left, chat and review on the right.
fn app_layout(ctrl: &Controller) -> impl IntoElement + use<> {
	view()
		.flex_1()
		.h_full()
		.min_h_0()
		.w_full()
		.flex_row()
		.child(sidebar::sidebar(ctrl))
		.child(main_pane(ctrl))
}

/// The middle column (chat) and the right review pane.
fn main_pane(ctrl: &Controller) -> impl IntoElement + use<> {
	view()
		.flex_1()
		.h_full()
		.flex_row()
		.min_w_0()
		.child(chat::chat_pane(ctrl))
		.child(review::review_pane(ctrl))
}
