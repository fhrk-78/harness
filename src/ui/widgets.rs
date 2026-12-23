//! Small helpers shared by the views: icons, captions, status labels.

use nsh_base::{dialog, theme};
use nsh_core::prelude::*;
use nsh_icon_tabler::{Icon, Tabler, icon};

use crate::workspace::ProposalKind;

pub(super) fn truncate(text: &str, max_chars: usize) -> String {
	if text.chars().count() <= max_chars {
		text.to_string()
	} else {
		let mut out: String = text.chars().take(max_chars).collect();
		out.push_str("\n…(省略)");
		out
	}
}

pub(super) fn display_path(path: &str) -> String {
	path.strip_prefix(r"\\?\").unwrap_or(path).to_string()
}

/// An icon beside its label, both in `color`. Icons come from
/// `nsh-icon-tabler` and are drawn in the current text color.
pub(super) fn icon_label<T: IntoReactive<AdaptiveColor> + 'static>(
	glyph: Icon,
	label: &str,
	color: T,
) -> impl IntoElement + use<T> {
	view()
		.flex_row()
		.items_center()
		.gap_2()
		.text_color(color)
		.child(icon(glyph).size(px(16.0)))
		.child(text(label.to_string()))
}

/// The left sidebar width in points: 280 on desktop surfaces, and a share of
/// the window clamped to 168–280 in the terminal (TUI) idiom so the chat
/// column keeps enough width to wrap user messages on narrow terminals.
pub(super) fn sidebar_width(window_width: f32, terminal: bool) -> f32 {
	if terminal {
		(window_width * 0.22).clamp(168.0, 280.0)
	} else {
		280.0
	}
}

/// The right review pane width in points: 420 on desktop surfaces, and a
/// share of the window clamped to 184–420 in the terminal idiom.
pub(super) fn review_pane_width(window_width: f32, terminal: bool) -> f32 {
	if terminal {
		(window_width * 0.29).clamp(184.0, 420.0)
	} else {
		420.0
	}
}

/// A tool call's icon, by its name.
pub(super) fn tool_icon(name: &str) -> Icon {
	if name.starts_with(crate::agent::mcp::TOOL_PREFIX) {
		return Tabler::PlugConnected;
	}
	match name {
		"write_file" | "replace_in_file" => Tabler::FilePlus,
		"run_command" => Tabler::Terminal,
		"read_file" => Tabler::FileText,
		"read_skill" => Tabler::Book,
		"list_files" => Tabler::Folder,
		"search_files" => Tabler::FileSearch,
		"ask_user" => Tabler::MessageQuestion,
		_ => Tabler::Code,
	}
}

pub(super) fn proposal_title(kind: &ProposalKind) -> String {
	match kind {
		ProposalKind::File { path, .. } => path.clone(),
		ProposalKind::Command { command } => format!("$ {command}"),
		ProposalKind::McpCall { server, tool, .. } => format!("MCP: {server}/{tool}"),
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn terminal_pane_widths_leave_chat_room_on_narrow_windows() {
		for width in [640.0_f32, 800.0, 960.0, 1280.0] {
			let sidebar = sidebar_width(width, true);
			let review = review_pane_width(width, true);
			assert!(sidebar <= 280.0, "{width}: sidebar {sidebar}");
			assert!(sidebar >= 168.0, "{width}: sidebar {sidebar}");
			assert!(review <= 420.0, "{width}: review {review}");
			assert!(review >= 184.0, "{width}: review {review}");
			assert!(
				width - sidebar - review >= 280.0,
				"{width}: chat left {}",
				width - sidebar - review
			);
		}
		assert_eq!(sidebar_width(640.0, false), 280.0);
		assert_eq!(review_pane_width(640.0, false), 420.0);
	}
}

pub(super) fn label(glyph: Icon, text_value: &str) -> impl IntoElement {
	view()
		.flex_row()
		.items_center()
		.gap_2()
		.text_color(move || theme().muted_foreground)
		.child(icon(glyph).size(px(14.0)))
		.child(
			text(text_value.to_string())
				.text_size(px(12.0))
				.font_weight(FontWeight::SEMIBOLD),
		)
}

/// A small caption above a dialog field.
pub(super) fn field_caption(caption: &str) -> impl IntoElement {
	text(caption.to_string())
		.text_size(px(12.0))
		.text_color(move || theme().muted_foreground)
}

/// The shared modal frame: fades in, dims and blurs the app behind it, and
/// centers `panel` in a window-sized box. The session delete confirmation
/// dialog uses this frame.
pub(super) fn modal_frame(label: &'static str, panel: impl IntoElement) -> impl IntoElement {
	dialog().label(label).animation(ModalAnimation::Fade).child(
		view()
			.w(move || Length::from(window().width))
			.h(move || Length::from(window().height))
			.flex_col()
			.items_center()
			.justify_center()
			.bg(rgba(0x00000073))
			.backdrop_blur(px(12.0))
			.on_press(|| {})
			.child(panel),
	)
}
