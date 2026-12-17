//! Small helpers shared by the views: icons, captions, status labels.

use nsh_base::{dialog, theme};
use nsh_core::prelude::*;
use nsh_icon_tabler::{Icon, Tabler, icon};

use crate::workspace::{ProposalKind, ProposalStatus};

use super::controller::Controller;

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

/// A tool call's icon, by its name.
pub(super) fn tool_icon(name: &str) -> Icon {
	match name {
		"write_file" | "replace_in_file" => Tabler::FilePlus,
		"run_command" => Tabler::Terminal,
		"read_file" => Tabler::FileText,
		"list_files" => Tabler::Folder,
		_ => Tabler::Code,
	}
}

pub(super) fn status_text(ctrl: &Controller) -> String {
	if ctrl.busy.get() {
		let proposals = ctrl.proposals.get();
		if proposals
			.iter()
			.any(|p| p.status == ProposalStatus::Pending)
		{
			"承認待ち".into()
		} else if proposals
			.iter()
			.any(|p| p.status == ProposalStatus::Running)
		{
			"コマンド実行中…".into()
		} else {
			"応答を待っています…".into()
		}
	} else {
		"待機中".into()
	}
}

pub(super) fn proposal_title(kind: &ProposalKind) -> String {
	match kind {
		ProposalKind::File { path, .. } => path.clone(),
		ProposalKind::Command { command } => format!("$ {command}"),
	}
}

pub(super) fn decided_status_text(kind: &ProposalKind, status: &ProposalStatus) -> String {
	match (kind, status) {
		(ProposalKind::Command { .. }, ProposalStatus::Applied) => "実行済み".into(),
		(ProposalKind::File { .. }, ProposalStatus::Applied) => "適用済み".into(),
		(_, ProposalStatus::Rejected) => "拒否".into(),
		(_, ProposalStatus::Failed(error)) => format!("失敗: {error}"),
		(_, ProposalStatus::Running) => "実行中".into(),
		(_, ProposalStatus::Pending) => "承認待ち".into(),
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
/// centers `panel` in a window-sized box. The settings, registration/edit and
/// delete confirmation dialogs use this frame.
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
