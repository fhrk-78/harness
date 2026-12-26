//! The "情報" tab: application name and version, author, website and source
//! repository links.

use nsh_base::{link, theme};
use nsh_core::prelude::*;
use nsh_icon_tabler::Tabler;

use super::super::widgets::label;
pub(super) fn about_panel() -> impl IntoElement + use<> {
	view()
		.flex_col()
		.gap_3()
		.child(label(Tabler::InfoCircle, "アプリ情報"))
		.child(
			view()
				.flex_col()
				.gap_3()
				.p_3()
				.rounded_md()
				.border_1()
				.border_color(move || theme().border)
				.bg(move || theme().card)
				.child(about_row(
					"アプリ名",
					view()
						.test_id("about-app-name")
						.child(
							text("fhrk-78/harness")
								.text_size(px(13.0))
								.font_weight(FontWeight::SEMIBOLD)
								.text_color(move || theme().card_foreground),
						)
						.into_element(),
				))
				.child(about_row(
					"バージョン",
					view()
						.test_id("about-version")
						.child(
							text(env!("CARGO_PKG_VERSION"))
								.text_size(px(13.0))
								.text_color(move || theme().card_foreground),
						)
						.into_element(),
				))
				.child(about_row(
					"作者",
					view()
						.test_id("about-author")
						.child(
							text("春原はぴ")
								.text_size(px(13.0))
								.text_color(move || theme().card_foreground),
						)
						.into_element(),
				))
				.child(about_row(
					"ウェブサイト",
					about_link("about-author-url", "https://hapichan.dev"),
				))
				.child(about_row(
					"リポジトリ",
					about_link(
						"about-repository-link",
						"https://github.com/fhrk-78/harness",
					),
				)),
		)
}

fn about_row(title: &str, value: impl IntoElement) -> impl IntoElement {
	view()
		.flex_row()
		.items_center()
		.gap_3()
		.child(
			text(title.to_string())
				.w(px(96.0))
				.text_size(px(12.0))
				.text_color(move || theme().muted_foreground),
		)
		.child(view().flex_1().min_w_0().child(value))
}

fn about_link(test_id: &str, href: &'static str) -> impl IntoElement {
	link()
		.test_id(test_id)
		.href(href)
		.text_color(move || theme().primary)
		.child(text(href).text_size(px(12.0)))
}
