//! The app's UI: the controller (state and actions) and the views drawn
//! from it, split by region: sidebar, chat, review pane, full-page settings
//! view, with small shared helpers in `widgets`.

mod chat;
pub(crate) mod controller;
mod mcp_panel;
mod providers_panel;
mod review;
mod settings_dialog;
mod sidebar;
mod widgets;

use nsh_base::theme;
use nsh_core::prelude::*;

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
				if ctrl.show_settings.get() {
					settings_dialog::settings_page(&ctrl).into_element()
				} else {
					app_layout(&ctrl).into_element()
				}
			}
		}))
		.child(sidebar::confirm_delete_session_dialog(&ctrl))
		.child(mcp_panel::edit_mcp_dialog(&ctrl))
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
fn main_pane(ctrl: &Controller) -> impl IntoElement {
	view()
		.flex_1()
		.h_full()
		.flex_row()
		.min_w_0()
		.child(chat::chat_pane(ctrl))
		.child(review::review_pane(ctrl))
}
