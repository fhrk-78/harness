//! The app's UI: the controller (state and actions) and the views drawn
//! from it, split by region: sidebar, chat, review pane and settings
//! dialog, with small shared helpers in `widgets`.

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

/// The app's content: sidebar, chat column, review pane and dialogs.
pub(crate) fn shell(ctrl: &Controller) -> impl IntoElement + use<> {
	view()
		.relative()
		.flex_1()
		.flex_row()
		.bg(move || theme().background)
		.text_color(move || theme().foreground)
		.p_safe_area()
		.child(sidebar::sidebar(ctrl))
		.child(main_pane(ctrl))
		.child(settings_dialog::settings_dialog(ctrl))
		.child(sidebar::confirm_delete_session_dialog(ctrl))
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
