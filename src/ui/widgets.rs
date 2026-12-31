//! Small helpers shared by the views: icons, captions, status labels.

use nsh_base::{dialog, theme};
use nsh_core::element::ImageSrc;
use nsh_core::prelude::*;
use nsh_icon_tabler::{Icon, Tabler, icon};

use crate::core::workspace::ProposalKind;

/// Default line height of a `DiffView` row, in points (its `line_height`
/// prop's default, 20pt at the default code size 13pt).
const DIFF_DEFAULT_LINE_HEIGHT_PT: f32 = 20.0;

/// The line height of code blocks in `nsh_base::TextView` (its `CODE_LINE`
/// multiple of the code size).
const CODE_BLOCK_LINE: f32 = 1.6;

/// The scale the core multiplies every text size by: the custom UI font
/// size over [`UI_DEFAULT_FONT_SIZE_PT`], or the system's text size when
/// unset (`nsh_core::element::font_scale()`); a terminal keeps its cells.
pub(super) fn text_scale() -> f32 {
	if nsh_core::element::idiom() == nsh_core::platform::Idiom::Terminal {
		return 1.0;
	}
	nsh_core::element::font_scale().max(0.01)
}

/// The size to give code so that, multiplied by `scale`, it comes out at
/// `target` points.
pub(super) fn code_view_font_size(target: f32, scale: f32) -> Points {
	px(target / scale)
}

/// The line height of a code block at `target` points, divided by `scale`
/// (the core grows both by the scale).
pub(super) fn code_view_line_height(target: f32, scale: f32) -> Points {
	px(target * CODE_BLOCK_LINE / scale)
}

/// The `DiffView` font size at `target` points, divided by `scale` (the
/// view grows its fonts and row height by the scale itself).
pub(super) fn diff_font_size(target: f32, scale: f32) -> Points {
	px(target / scale)
}

/// The `DiffView` row height to match [`diff_font_size`]: its default 20pt
/// row scaled with the code size, divided by `scale`.
pub(super) fn diff_line_height(target: f32, scale: f32) -> Points {
	px(
		target * (DIFF_DEFAULT_LINE_HEIGHT_PT / crate::core::settings::CODE_DEFAULT_FONT_SIZE_PT)
			/ scale,
	)
}

pub(super) fn truncate(text: &str, max_chars: usize) -> String {
	if text.chars().count() <= max_chars {
		text.to_string()
	} else {
		let mut out: String = text.chars().take(max_chars).collect();
		out.push('\n');
		out.push_str(&translate_or_key("common.truncated"));
		out
	}
}

/// The catalog text of `key`, or the key itself when outside the engine
/// (unit tests of pure helpers run without NSH's reactive runtime, where
/// `t!` would panic).
pub(super) fn translate_or_key(key: &str) -> String {
	if nsh_core::element::try_global::<nsh_core::i18n::Translations>().is_none() {
		return key.to_string();
	}
	nsh_core::i18n::translate(key, None, &[])
}

/// [`translate_or_key`] with `%{name}` arguments filled, used by the pure
/// controller helpers that unit tests also call.
pub(super) fn translate_or_key_args(key: &str, args: &[(&str, String)]) -> String {
	if nsh_core::element::try_global::<nsh_core::i18n::Translations>().is_none() {
		return key.to_string();
	}
	let args: Vec<(&str, &dyn std::fmt::Display)> = args
		.iter()
		.map(|(name, value)| (*name, value as &dyn std::fmt::Display))
		.collect();
	nsh_core::i18n::translate(key, None, &args)
}

pub(super) fn display_path(path: &str) -> String {
	path.strip_prefix(r"\\?\").unwrap_or(path).to_string()
}

/// An icon beside its label, both in `color`. Icons come from
/// `nsh-icon-tabler` and are drawn in the current text color. The label
/// may be a `t!` key's text (`String`), a `&'static str`, or a closure
/// (`move || t!("key")`) so a language switch re-renders it.
pub(super) fn icon_label<T, L>(glyph: Icon, label: L, color: T) -> impl IntoElement + use<T, L>
where
	T: IntoReactive<AdaptiveColor> + 'static,
	L: IntoReactive<SharedString> + 'static,
{
	view()
		.flex_row()
		.items_center()
		.gap_2()
		.text_color(color)
		.child(icon(glyph).size(px(16.0)))
		.child(text(label))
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

/// [`nsh_icon_tabler::labeled_icon`] whose label is a closure
/// (`move || t!("key")`) so a language switch re-renders it.
pub(super) fn labeled_icon_reactive(
	src: impl IntoReactive<ImageSrc>,
	label: impl IntoReactive<SharedString>,
) -> Svg {
	svg(src)
		.size(px(nsh_icon::DEFAULT_SIZE))
		.flex_shrink_0()
		.accessible(true)
		.role(AccessibilityRole::Image)
		.label(label)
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
		"set_goal" => Tabler::Target,
		"set_todo" => Tabler::ListCheck,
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

	#[test]
	fn code_font_sizes_are_divided_by_the_text_scale() {
		// The core multiplies every text size by the UI text scale, so code
		// sizes passed to TextView / DiffView are divided by it to stay the
		// configured size; terminal cells are not scaled.
		assert_eq!(code_view_font_size(18.0, 1.5), px(12.0));
		assert_eq!(code_view_font_size(13.0, 1.0), px(13.0));
		assert_eq!(diff_font_size(18.0, 1.5), px(12.0));
		// Diff rows keep its default 20pt row per 13pt code.
		let line = diff_line_height(13.0, 1.0);
		assert!((line.0 - 20.0).abs() < 0.001, "{line:?}");
		let line = diff_line_height(26.0, 2.0);
		assert!((line.0 - 20.0).abs() < 0.001, "{line:?}");
		// Code blocks use nsh/base's 1.6x line height at the code size.
		let line = code_view_line_height(13.0, 1.0);
		assert!((line.0 - 20.8).abs() < 0.001, "{line:?}");
		let line = code_view_line_height(13.0, 2.0);
		assert!((line.0 - 10.4).abs() < 0.001, "{line:?}");
	}
}

/// A section heading: an icon beside a caption. The caption may be a plain
/// string or a closure (`move || t!("key")`) so a language switch
/// re-renders it.
pub(super) fn label<L: IntoReactive<SharedString>>(
	glyph: Icon,
	text_value: L,
) -> impl IntoElement + use<L> {
	view()
		.flex_row()
		.items_center()
		.gap_2()
		.text_color(move || theme().muted_foreground)
		.child(icon(glyph).size(px(14.0)))
		.child(
			text(text_value)
				.text_size(px(12.0))
				.font_weight(FontWeight::SEMIBOLD),
		)
}

/// [`label`] whose caption is a catalog key (`locales/`): the caption
/// follows the language the app shows, so it re-renders when the language
/// changes.
pub(super) fn label_key(glyph: Icon, key: &'static str) -> impl IntoElement {
	view()
		.flex_row()
		.items_center()
		.gap_2()
		.text_color(move || theme().muted_foreground)
		.child(icon(glyph).size(px(14.0)))
		.child(
			text(move || t!(key))
				.text_size(px(12.0))
				.font_weight(FontWeight::SEMIBOLD),
		)
}

/// A small caption above a dialog field.
pub(super) fn field_caption<L: IntoReactive<SharedString>>(
	caption: L,
) -> impl IntoElement + use<L> {
	text(caption)
		.text_size(px(12.0))
		.text_color(move || theme().muted_foreground)
}

/// The shared modal frame: fades in, dims and blurs the app behind it, and
/// centers `panel` in a window-sized box. The session delete confirmation
/// dialog uses this frame.
pub(super) fn modal_frame(
	label: impl IntoReactive<SharedString>,
	panel: impl IntoElement,
) -> impl IntoElement {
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
