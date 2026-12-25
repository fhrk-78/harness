//! The full-page settings view: tabs for "全般", "プロバイダー" (genai
//! provider catalog, on/off and API-key overrides), "MCP" (external MCP
//! servers), "システムプロンプト" (user-added prompt segments), "スキル"
//! (recognized skills on/off) and "情報" (app version, author and repository
//! links). It replaces the workspace while `show_settings` is true.

use nsh_base::{
	SelectEntry, SelectGroup, SelectItem, button, input, link, select, tab, tabs, theme,
};
use nsh_core::geometry::Axis;
use nsh_core::prelude::*;
use nsh_icon_tabler::{Icon, Tabler, icon, labeled_icon};

use crate::settings::{ModelChoice, SendKey, ThemeMode};
use crate::skills::SkillScope;
use crate::system_prompt;

use super::controller::{Controller, SettingsTab};
use super::widgets::{field_caption, icon_label, label};

/// One item in the settings page's vertical tab list.
fn tab_item(
	ctrl: &Controller,
	settings_tab: SettingsTab,
	test_id: &str,
	glyph: Icon,
	title: &str,
) -> impl IntoElement + use<> {
	let select_ctrl = ctrl.clone();
	let press_ctrl = ctrl.clone();
	let color_ctrl = ctrl.clone();
	let selected_tab = settings_tab;
	let pressed_tab = settings_tab;
	let current_tab = settings_tab;
	tab()
		.test_id(test_id)
		.selected(move || select_ctrl.settings_tab.get() == selected_tab)
		.on_press(move |_: &()| press_ctrl.settings_tab.set(pressed_tab))
		.w_full()
		.px_3()
		.py_2()
		.rounded_md()
		.child(icon_label(glyph, title, move || {
			if color_ctrl.settings_tab.get() == current_tab {
				theme().primary_foreground
			} else {
				theme().foreground
			}
		}))
}

/// The vertical tab list of the settings page, backed by `nsh/base` `Tabs`
/// so arrow keys, roles and the sliding indicator work natively.
fn settings_tabs(ctrl: &Controller) -> impl IntoElement + use<> {
	let ctrl = ctrl.clone();
	tabs()
		.accessibility_label("設定")
		.orientation(Axis::Vertical)
		.flex_col()
		.gap_1()
		.w_full()
		.indicator_style(|style| {
			style
				.left(px(0.0))
				.right(px(0.0))
				.top(px(2.0))
				.bottom(px(2.0))
				.rounded_md()
				.bg(theme().primary)
		})
		.child(tab_item(
			&ctrl,
			SettingsTab::General,
			"settings-tab-general",
			Tabler::Adjustments,
			"全般",
		))
		.child(tab_item(
			&ctrl,
			SettingsTab::Interface,
			"settings-tab-interface",
			Tabler::Palette,
			"インターフェイス",
		))
		.child(tab_item(
			&ctrl,
			SettingsTab::Providers,
			"settings-tab-providers",
			Tabler::Plug,
			"プロバイダー",
		))
		.child(tab_item(
			&ctrl,
			SettingsTab::Mcp,
			"settings-tab-mcp",
			Tabler::PlugConnected,
			"MCP",
		))
		.child(tab_item(
			&ctrl,
			SettingsTab::SystemPrompt,
			"settings-tab-system-prompt",
			Tabler::Message2,
			"システムプロンプト",
		))
		.child(tab_item(
			&ctrl,
			SettingsTab::Skills,
			"settings-tab-skills",
			Tabler::Book,
			"スキル",
		))
		.child(tab_item(
			&ctrl,
			SettingsTab::About,
			"settings-tab-about",
			Tabler::InfoCircle,
			"情報",
		))
}

/// The full-page settings view, shown instead of the workspace while
/// `show_settings` is true. The root keeps the `settings-dialog` test id for
/// compatibility with existing tests and flows.
pub(super) fn settings_page(ctrl: &Controller) -> impl IntoElement + use<> {
	let ctrl = ctrl.clone();
	let close_ctrl = ctrl.clone();
	view()
		.test_id("settings-dialog")
		.flex_1()
		.min_h_0()
		.w_full()
		.flex_col()
		.bg(move || theme().background)
		.text_color(move || theme().foreground)
		// Page header
		.child(
			view()
				.flex_row()
				.items_center()
				.justify_between()
				.px_6()
				.py_3()
				.border_b_1()
				.border_color(move || theme().border)
				.child(icon_label(Tabler::Settings, "設定", move || {
					theme().foreground
				}))
				.child(
					button()
						.test_id("close-settings-dialog")
						.px_3()
						.py_2()
						.rounded_md()
						.border_1()
						.border_color(move || theme().border)
						.bg(move || theme().card)
						.on_press(move || close_ctrl.close_settings())
						.child(icon_label(Tabler::ArrowLeft, "戻る", move || {
							theme().foreground
						})),
				),
		)
		// Body: vertical tab list on the left, centered scrollable content on
		// the right.
		.child(
			view()
				.flex_1()
				.min_h_0()
				.w_full()
				.flex_row()
				.child(
					view()
						.w(px(220.0))
						.h_full()
						.flex_col()
						.gap_2()
						.p_3()
						.border_r_1()
						.border_color(move || theme().border)
						.bg(move || theme().card)
						.child(label(Tabler::ListDetails, "カテゴリ"))
						.child(settings_tabs(&ctrl)),
				)
				.child(
					view()
						.flex_1()
						.min_w_0()
						.min_h_0()
						.h_full()
						.flex_col()
						.role(AccessibilityRole::TabPanel)
						.child(
							scroll()
								.test_id("settings-content")
								.flex_1()
								.min_h_0()
								.w_full()
								.child(
									view()
										.w_full()
										.flex_col()
										.items_center()
										.p_6()
										.child(
											view()
												.w_full()
												.max_w(px(760.0))
												.flex_col()
												.gap_4()
												.child(when(
													{
														let ctrl = ctrl.clone();
														move || {
															ctrl.settings_tab.get()
																== SettingsTab::General
														}
													},
													{
														let ctrl = ctrl.clone();
														move || general_panel(&ctrl)
													},
												))
												.child(when(
													{
														let ctrl = ctrl.clone();
														move || {
															ctrl.settings_tab.get()
																== SettingsTab::Interface
														}
													},
													{
														let ctrl = ctrl.clone();
														move || interface_panel(&ctrl)
													},
												))
												.child(when(
													{
														let ctrl = ctrl.clone();
														move || {
															ctrl.settings_tab.get()
																== SettingsTab::Providers
														}
													},
													{
														let ctrl = ctrl.clone();
														move || {
															super::providers_panel::providers_panel(
																&ctrl,
															)
														}
													},
												))
												.child(when(
													{
														let ctrl = ctrl.clone();
														move || {
															ctrl.settings_tab.get()
																== SettingsTab::Mcp
														}
													},
													{
														let ctrl = ctrl.clone();
														move || {
															super::mcp_panel::mcp_panel(
																&ctrl,
															)
														}
													},
												))
												.child(when(
													{
														let ctrl = ctrl.clone();
														move || {
															ctrl.settings_tab.get()
																== SettingsTab::SystemPrompt
														}
													},
													{
														let ctrl = ctrl.clone();
														move || system_prompt_panel(&ctrl)
													},
												))
												.child(when(
													{
														let ctrl = ctrl.clone();
														move || {
															ctrl.settings_tab.get()
																== SettingsTab::Skills
														}
													},
													{
														let ctrl = ctrl.clone();
														move || skills_panel(&ctrl)
													},
												))
												.child(when(
													{
														let ctrl = ctrl.clone();
														move || {
															ctrl.settings_tab.get()
																== SettingsTab::About
														}
													},
													move || about_panel(),
												)),
										),
								),
						),
				),
		)
}

/// The "スキル" tab: the currently recognized skills with on/off buttons.
/// Disabled skills are left out of the prompt catalog and `read_skill`.
fn skills_panel(ctrl: &Controller) -> impl IntoElement + use<> {
	let ctrl = ctrl.clone();
	view()
		.flex_col()
		.gap_3()
		.child(label(Tabler::Book, "スキル"))
		.child(
			text("現在認識しているスキルです。オフにしたスキルはスキルカタログと read_skill から除外されます。")
				.text_size(px(12.0))
				.text_color(move || theme().muted_foreground),
		)
		.child(dynamic(move || {
			let catalog = ctrl.discovered_skills();
			let disabled = ctrl.disabled_skills.get();
			if catalog.is_empty() {
				return view()
					.flex_col()
					.gap_2()
					.child(
						text("認識しているスキルはありません。~/.agents/skills やワークスペースの .agents/skills に <name>/SKILL.md を置くと表示されます。")
							.text_size(px(12.0))
							.text_color(move || theme().muted_foreground),
					)
					.into_element();
			}
			let mut column = view().flex_col().gap_2();
			for skill in catalog.skills() {
				let enabled = !disabled.iter().any(|name| name == &skill.name);
				let toggle_ctrl = ctrl.clone();
				let skill_name = skill.name.clone();
				let scope = match skill.scope {
					SkillScope::User => "ユーザー",
					SkillScope::Workspace => "ワークスペース",
				};
				column = column.child(
					view()
						.flex_row()
						.items_center()
						.gap_3()
						.p_3()
						.rounded_md()
						.border_1()
						.border_color(move || theme().border)
						.bg(move || {
							if enabled {
								theme().card
							} else {
								theme().muted
							}
						})
						.child(
							view()
								.flex_1()
								.min_w_0()
								.flex_col()
								.gap_1()
								.child(
									text(skill.name.clone())
										.text_size(px(13.0))
										.font_weight(FontWeight::SEMIBOLD)
										.text_color(move || {
											if enabled {
												theme().card_foreground
											} else {
												theme().muted_foreground
											}
										}),
								)
								.child(
									text(skill.description.clone())
										.text_size(px(12.0))
										.text_color(move || {
											if enabled {
												theme().card_foreground
											} else {
												theme().muted_foreground
											}
										}),
								)
								.child(
									text(format!("スコープ: {scope}"))
										.text_size(px(11.0))
										.text_color(move || theme().muted_foreground),
								),
						)
						.child(segment_toggle_button(
							&format!("toggle-skill-{}", skill.name),
							enabled,
							move || toggle_ctrl.toggle_skill(&skill_name),
						)),
				);
			}
			column.into_element()
		}))
}

/// The "情報" tab: application name and version, author, website and source
/// repository links.
fn about_panel() -> impl IntoElement + use<> {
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

/// The "インターフェイス" tab: the appearance (theme) and the custom UI /
/// code fonts and text sizes.
fn interface_panel(ctrl: &Controller) -> impl IntoElement + use<> {
	let ctrl = ctrl.clone();
	view()
		.flex_col()
		.gap_3()
		.child(
			view()
				.flex_col()
				.gap_2()
				.child(label(Tabler::SunMoon, "テーマ"))
				.child(
					text("アプリの外観を選択します。システムは OS のライト/ダーク設定に従います。")
						.text_size(px(12.0))
						.text_color(move || theme().muted_foreground),
				)
				.child(dynamic({
					let ctrl = ctrl.clone();
					move || theme_select(&ctrl)
				})),
		)
		.child(
			view()
				.flex_col()
				.gap_2()
				.child(label(Tabler::Typography, "UI フォント"))
				.child(
					text("アプリの文字に使うフォントです。カンマ区切りでフォールバックを指定でき、空欄なら従来のフォントのままです。文字サイズは pt で、空欄なら OS の文字サイズに従います。")
						.text_size(px(12.0))
						.text_color(move || theme().muted_foreground),
				)
				.child(field_caption("フォントファミリー（フォールバックもカンマ区切り）"))
				.child(
					input()
						.test_id("ui-font-family-input")
						.w_full()
						.placeholder("例: Inter, 'Noto Sans JP', sans-serif")
						.value({
							let ctrl = ctrl.clone();
							move || ctrl.ui_font_family_draft.get()
						})
						.on_change({
							let ctrl = ctrl.clone();
							move |value: &str| {
								ctrl.ui_font_family_draft.set(value.to_string())
							}
						})
						.on_blur({
							let ctrl = ctrl.clone();
							move || ctrl.commit_ui_font_family()
						})
						.on_submit({
							let ctrl = ctrl.clone();
							move |_: &str| ctrl.commit_ui_font_family()
						}),
				)
				.child(field_caption("文字サイズ (pt)"))
				.child(
					input()
						.test_id("ui-font-size-input")
						.w_full()
						.placeholder("既定 (14)")
						.value({
							let ctrl = ctrl.clone();
							move || ctrl.ui_font_size_draft.get()
						})
						.on_change({
							let ctrl = ctrl.clone();
							move |value: &str| ctrl.set_ui_font_size_draft(value.to_string())
						})
						.on_blur({
							let ctrl = ctrl.clone();
							move || ctrl.commit_ui_font_size()
						})
						.on_submit({
							let ctrl = ctrl.clone();
							move |_: &str| ctrl.commit_ui_font_size()
						}),
				)
				.child(dynamic({
					let ctrl = ctrl.clone();
					move || font_error(ctrl.ui_font_size_error.get(), "ui-font-size-error")
				})),
		)
		.child(
			view()
				.flex_col()
				.gap_2()
				.child(label(Tabler::Code, "コードフォント"))
				.child(
					text("Markdown のコードブロック・インラインコードと差分ビューに使うフォントです。カンマ区切りでフォールバックを指定でき、空欄なら従来のフォントのままです。文字サイズは pt で、空欄なら 13pt のままです。")
						.text_size(px(12.0))
						.text_color(move || theme().muted_foreground),
				)
				.child(field_caption("フォントファミリー（フォールバックもカンマ区切り）"))
				.child(
					input()
						.test_id("code-font-family-input")
						.w_full()
						.placeholder("例: 'JetBrains Mono', Consolas, monospace")
						.value({
							let ctrl = ctrl.clone();
							move || ctrl.code_font_family_draft.get()
						})
						.on_change({
							let ctrl = ctrl.clone();
							move |value: &str| {
								ctrl.code_font_family_draft.set(value.to_string())
							}
						})
						.on_blur({
							let ctrl = ctrl.clone();
							move || ctrl.commit_code_font_family()
						})
						.on_submit({
							let ctrl = ctrl.clone();
							move |_: &str| ctrl.commit_code_font_family()
						}),
				)
				.child(field_caption("文字サイズ (pt)"))
				.child(
					input()
						.test_id("code-font-size-input")
						.w_full()
						.placeholder("既定 (13)")
						.value({
							let ctrl = ctrl.clone();
							move || ctrl.code_font_size_draft.get()
						})
						.on_change({
							let ctrl = ctrl.clone();
							move |value: &str| ctrl.set_code_font_size_draft(value.to_string())
						})
						.on_blur({
							let ctrl = ctrl.clone();
							move || ctrl.commit_code_font_size()
						})
						.on_submit({
							let ctrl = ctrl.clone();
							move |_: &str| ctrl.commit_code_font_size()
						}),
				)
				.child(dynamic({
					let ctrl = ctrl.clone();
					move || font_error(ctrl.code_font_size_error.get(), "code-font-size-error")
				})),
		)
}

/// A font-size validation error shown under its input (`None`: nothing).
fn font_error(error: Option<String>, test_id: &'static str) -> AnyElement {
	match error {
		Some(error) => text(format!("エラー: {error}"))
			.test_id(test_id)
			.text_size(px(12.0))
			.text_color(move || theme().destructive)
			.into_element(),
		None => view().into_element(),
	}
}

/// The "全般" tab: the appearance, send key, mini models used for session
/// titles and Auto approval risk judgement, and automatic context
/// compression.
fn general_panel(ctrl: &Controller) -> impl IntoElement + use<> {
	let ctrl = ctrl.clone();
	view()
		.flex_col()
		.gap_3()
		.child(
			view()
				.flex_col()
				.gap_2()
				.child(label(Tabler::Sparkles, "セッションタイトル"))
				.child(
					text("セッションタイトルを生成するミニモデルを選択します。未設定の場合は最初のユーザーメッセージから生成します。")
						.text_size(px(12.0))
						.text_color(move || theme().muted_foreground),
				)
				.child(dynamic({
					let ctrl = ctrl.clone();
					move || helper_model_select(&ctrl, HelperModelKind::Title)
				})),
		)
		.child(
			view()
				.flex_col()
				.gap_2()
				.child(label(Tabler::ShieldCheck, "承認判定モデル"))
				.child(
					text("「自動判断」の承認ポリシーで提案のリスクレベルを判定するミニモデルを選択します。未設定の場合は手動承認になります。")
						.text_size(px(12.0))
						.text_color(move || theme().muted_foreground),
				)
				.child(dynamic({
					let ctrl = ctrl.clone();
					move || helper_model_select(&ctrl, HelperModelKind::Judge)
				})),
		)
		.child(
			view()
				.flex_col()
				.gap_2()
				.child(label(Tabler::Keyboard, "送信キー"))
				.child(
					text("メッセージを送信するキーを選択します。どちらの設定でも Shift+Enter で改行できます。")
						.text_size(px(12.0))
						.text_color(move || theme().muted_foreground),
				)
				.child(dynamic({
					let ctrl = ctrl.clone();
					move || send_key_select(&ctrl)
				}))
				.child(send_key_note()),
		)
		.child(
			view()
				.flex_col()
				.gap_2()
				.child(label(Tabler::Fold, "自動圧縮"))
				.child(
					text("モデルのコンテキスト上限が取得できるとき、コンテキスト使用量が80%以上になったらターン終了後に古い会話を自動で要約します。")
						.text_size(px(12.0))
						.text_color(move || theme().muted_foreground),
				)
				.child(dynamic({
					let ctrl = ctrl.clone();
					move || {
						let enabled = ctrl.auto_compact.get();
						let press_ctrl = ctrl.clone();
						segment_toggle_button("toggle-auto-compact", enabled, move || {
							press_ctrl.select_auto_compact(!press_ctrl.auto_compact.get_untracked());
						})
					}
				})),
		)
		.child(
			view()
				.flex_col()
				.gap_2()
				.child(label(Tabler::Bell, "レスポンス通知"))
				.child(
					text("エージェントの応答が完了したとき、OS の通知で知らせます。TUI では通知されません。")
						.text_size(px(12.0))
						.text_color(move || theme().muted_foreground),
				)
				.child(dynamic({
					let ctrl = ctrl.clone();
					move || {
						let enabled = ctrl.notify_response.get();
						let press_ctrl = ctrl.clone();
						segment_toggle_button("toggle-notify-response", enabled, move || {
							press_ctrl
								.select_notify_response(!press_ctrl.notify_response.get_untracked());
						})
					}
				})),
		)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HelperModelKind {
	Title,
	Judge,
}

impl HelperModelKind {
	fn test_prefix(self) -> &'static str {
		match self {
			HelperModelKind::Title => "title-model",
			HelperModelKind::Judge => "judge-model",
		}
	}

	fn glyph(self) -> Icon {
		match self {
			HelperModelKind::Title => Tabler::Sparkles,
			HelperModelKind::Judge => Tabler::ShieldCheck,
		}
	}

	fn accessibility_label(self) -> &'static str {
		match self {
			HelperModelKind::Title => "タイトル生成モデル",
			HelperModelKind::Judge => "承認判定モデル",
		}
	}

	fn unset_label(self) -> &'static str {
		match self {
			HelperModelKind::Title => "使用しない（先頭のメッセージから生成）",
			HelperModelKind::Judge => "未設定（手動承認へフォールバック）",
		}
	}

	fn selected(self, ctrl: &Controller) -> Option<ModelChoice> {
		match self {
			HelperModelKind::Title => ctrl.title_model.get(),
			HelperModelKind::Judge => ctrl.judge_model.get(),
		}
	}

	fn set(self, ctrl: &Controller, selection: Option<ModelChoice>) {
		match self {
			HelperModelKind::Title => ctrl.select_title_model(selection),
			HelperModelKind::Judge => ctrl.select_judge_model(selection),
		}
	}
}

/// The appearance dropdown: system, light or dark.
fn theme_select(ctrl: &Controller) -> AnyElement {
	let items: Vec<SelectItem> = ThemeMode::ALL
		.iter()
		.map(|mode| SelectItem::new(mode.key(), mode.label()))
		.collect();
	let value_ctrl = ctrl.clone();
	let trigger_ctrl = ctrl.clone();
	let change_ctrl = ctrl.clone();
	select()
		.test_id("theme-select")
		.items(items)
		.value(move || Some(SharedString::from(value_ctrl.theme_mode.get().key())))
		.accessibility_label("テーマ")
		.trigger(
			view()
				.test_id("theme-trigger")
				.w_full()
				.flex_row()
				.items_center()
				.gap_2()
				.px_3()
				.py_2()
				.rounded_md()
				.border_1()
				.border_color(move || theme().border)
				.bg(move || theme().card)
				.text_color(move || theme().foreground)
				.child(icon(Tabler::SunMoon).size(px(14.0)))
				.child(
					text(move || trigger_ctrl.theme_mode.get().label())
						.text_size(px(12.0))
						.number_of_lines(1),
				)
				.child(icon(Tabler::ChevronDown).size(px(14.0))),
		)
		.render_item(|entry: &SelectEntry| text(entry.title.clone()))
		.popup_style(|style| {
			style
				.bg(move || theme().popover)
				.text_color(move || theme().popover_foreground)
				.border_1()
				.border_color(move || theme().border)
				.rounded_md()
				.p_1()
		})
		.on_change(move |value: &Option<SharedString>| {
			if let Some(value) = value
				&& let Some(mode) = ThemeMode::from_key(value)
			{
				change_ctrl.select_theme_mode(mode);
			}
		})
		.w_full()
		.into_element()
}

/// A note under the send-key selector in the terminal (TUI) idiom where
/// Ctrl+Enter cannot be distinguished reliably.
fn send_key_note() -> AnyElement {
	if !Controller::is_terminal_idiom() {
		return view().into_element();
	}
	view()
		.child(
			text("TUI では Ctrl+Enter を区別できないため、Enter で送信します。")
				.text_size(px(11.0))
				.text_color(move || theme().muted_foreground),
		)
		.into_element()
}

/// The send-key dropdown: Enter sends or Ctrl+Enter sends (disabled in TUI).
fn send_key_select(ctrl: &Controller) -> AnyElement {
	let terminal = Controller::is_terminal_idiom();
	let items: Vec<SelectItem> = SendKey::ALL
		.iter()
		.map(|&send_key| {
			let available = !terminal || send_key.available_in_terminal();
			let label = if available {
				send_key.label().to_string()
			} else {
				format!("{}（TUI では利用不可）", send_key.label())
			};
			SelectItem::new(send_key.key(), label).disabled(!available)
		})
		.collect();
	let value_ctrl = ctrl.clone();
	let trigger_ctrl = ctrl.clone();
	let change_ctrl = ctrl.clone();
	select()
		.test_id("send-key-select")
		.items(items)
		.value(move || Some(SharedString::from(value_ctrl.effective_send_key().key())))
		.accessibility_label("送信キー")
		.trigger(
			view()
				.test_id("send-key-trigger")
				.w_full()
				.flex_row()
				.items_center()
				.gap_2()
				.px_3()
				.py_2()
				.rounded_md()
				.border_1()
				.border_color(move || theme().border)
				.bg(move || theme().card)
				.text_color(move || theme().foreground)
				.child(icon(Tabler::Keyboard).size(px(14.0)))
				.child(
					text(move || trigger_ctrl.effective_send_key().label())
						.text_size(px(12.0))
						.number_of_lines(1),
				)
				.child(icon(Tabler::ChevronDown).size(px(14.0))),
		)
		.render_item(|entry: &SelectEntry| text(entry.title.clone()))
		.popup_style(|style| {
			style
				.bg(move || theme().popover)
				.text_color(move || theme().popover_foreground)
				.border_1()
				.border_color(move || theme().border)
				.rounded_md()
				.p_1()
		})
		.on_change(move |value: &Option<SharedString>| {
			if let Some(value) = value
				&& let Some(send_key) = SendKey::from_key(value)
				&& (!terminal || send_key.available_in_terminal())
			{
				change_ctrl.select_send_key(send_key);
			}
		})
		.w_full()
		.into_element()
}

const HELPER_MODEL_SEPARATOR: char = '\u{1f}';

fn helper_model_key(provider: &str, model: &str) -> String {
	format!("{provider}{HELPER_MODEL_SEPARATOR}{model}")
}

fn helper_model_select(ctrl: &Controller, kind: HelperModelKind) -> AnyElement {
	let providers = ctrl.enabled_provider_models();
	let selected = kind.selected(ctrl).filter(|choice| {
		providers.iter().any(|provider| {
			provider.key == choice.provider
				&& provider.models.iter().any(|model| model == &choice.model)
		})
	});
	let mut items = vec![SelectItem::new("", kind.unset_label())];
	for provider in &providers {
		let key = provider.key.as_str();
		let group = provider.label.clone();
		for model in &provider.models {
			items.push(
				SelectItem::new(helper_model_key(key, model), model.clone()).group(group.clone()),
			);
		}
	}
	let selected_value = selected
		.as_ref()
		.map(|choice| SharedString::from(helper_model_key(&choice.provider, &choice.model)))
		.unwrap_or_else(|| SharedString::from(""));
	let label = selected
		.as_ref()
		.map(|choice| {
			format!(
				"{} / {}",
				ctrl.provider_label(&choice.provider),
				choice.model
			)
		})
		.unwrap_or_else(|| kind.unset_label().to_string());
	let change_ctrl = ctrl.clone();
	let prefix = kind.test_prefix();
	let glyph = kind.glyph();
	select()
		.test_id(&format!("{prefix}-select"))
		.items(items)
		.value(move || Some(selected_value.clone()))
		.accessibility_label(kind.accessibility_label())
		.searchable(true)
		.search_placeholder("モデルを検索")
		.search_accessibility_label(kind.accessibility_label())
		.search_test_id(format!("{prefix}-search"))
		.empty(
			text("一致するモデルがありません")
				.text_size(px(12.0))
				.text_color(move || theme().muted_foreground),
		)
		.trigger(
			view()
				.test_id(&format!("{prefix}-trigger"))
				.w_full()
				.flex_row()
				.items_center()
				.gap_2()
				.px_3()
				.py_2()
				.rounded_md()
				.border_1()
				.border_color(move || theme().border)
				.bg(move || theme().card)
				.text_color(move || theme().foreground)
				.child(icon(glyph).size(px(14.0)))
				.child(text(label).text_size(px(12.0)).number_of_lines(1))
				.child(icon(Tabler::ChevronDown).size(px(14.0))),
		)
		.render_item(|entry: &SelectEntry| text(entry.title.clone()))
		.render_group(|group: &SelectGroup| {
			view().px_2().py_1().w_full().child(
				text(group.title.clone())
					.text_size(px(11.0))
					.font_weight(FontWeight::SEMIBOLD)
					.text_color(move || theme().muted_foreground),
			)
		})
		.popup_style(|style| {
			style
				.bg(move || theme().popover)
				.text_color(move || theme().popover_foreground)
				.border_1()
				.border_color(move || theme().border)
				.rounded_md()
				.p_1()
		})
		.on_change(move |value: &Option<SharedString>| {
			let Some(value) = value else {
				return;
			};
			if value.is_empty() {
				kind.set(&change_ctrl, None);
			} else if let Some((provider, model)) = value.split_once(HELPER_MODEL_SEPARATOR) {
				kind.set(
					&change_ctrl,
					Some(ModelChoice {
						provider: provider.to_string(),
						model: model.to_string(),
					}),
				);
			}
		})
		.w_full()
		.into_element()
}

/// An on/off button for a system prompt segment or provider.
pub(super) fn segment_toggle_button<T: Fn() + 'static>(
	test_id: &str,
	enabled: bool,
	on_press: T,
) -> impl IntoElement + use<T> {
	let glyph = if enabled { Tabler::Check } else { Tabler::X };
	let label = if enabled { "オン" } else { "オフ" };
	button()
		.test_id(test_id)
		.px_2()
		.py_2()
		.rounded_md()
		.border_1()
		.border_color(move || theme().border)
		.bg(move || {
			if enabled {
				theme().secondary
			} else {
				theme().card
			}
		})
		.on_press(on_press)
		.child(icon_label(glyph, label, move || {
			if enabled {
				theme().secondary_foreground
			} else {
				theme().muted_foreground
			}
		}))
}

/// The "システムプロンプト" tab: built-in segments with on/off toggles and
/// user-defined segments with a title and content.
fn system_prompt_panel(ctrl: &Controller) -> impl IntoElement + use<> {
	let ctrl = ctrl.clone();
	view()
		.flex_col()
		.gap_3()
		.child(
			view()
				.flex_col()
				.gap_2()
				.child(label(Tabler::ListDetails, "デフォルトセグメント"))
				.child(
					text("基本の指示です。オン/オフを切り替えられます。")
						.text_size(px(12.0))
						.text_color(move || theme().muted_foreground),
				)
				.child(dynamic({
					let ctrl = ctrl.clone();
					move || {
						let settings = ctrl.prompt_settings.get();
						let mut column = view().flex_col().gap_2();
						for segment in system_prompt::DEFAULT_SEGMENTS {
							let enabled = settings.default_enabled(segment.id);
							let toggle_ctrl = ctrl.clone();
							let id = segment.id.to_string();
							column = column.child(
								view()
									.flex_col()
									.gap_2()
									.p_3()
									.rounded_md()
									.border_1()
									.border_color(move || theme().border)
									.bg(move || {
										if enabled {
											theme().card
										} else {
											theme().muted
										}
									})
									.child(
										view()
											.flex_row()
											.items_center()
											.justify_between()
											.gap_2()
											.child(
												text(segment.title.to_string())
													.text_size(px(13.0))
													.font_weight(FontWeight::SEMIBOLD)
													.text_color(move || {
														if enabled {
															theme().card_foreground
														} else {
															theme().muted_foreground
														}
													}),
											)
											.child(segment_toggle_button(
												&format!(
													"toggle-default-segment-{}",
													segment.id
												),
												enabled,
												move || {
													toggle_ctrl
														.toggle_default_prompt_segment(&id)
												},
											)),
									)
									.child(
										text(segment.content.to_string())
											.text_size(px(12.0))
											.text_color(move || {
												if enabled {
													theme().card_foreground
												} else {
													theme().muted_foreground
												}
											}),
									),
							);
						}
						column
					}
				})),
		)
		.child(
			view()
				.flex_col()
				.gap_2()
				.child(label(Tabler::Plus, "追加セグメント"))
				.child(
					text("タイトルと内容を入力して追加します。追加したセグメントもオン/オフを切り替えられます。")
						.text_size(px(12.0))
						.text_color(move || theme().muted_foreground),
				)
				.child(field_caption("タイトル"))
				.child(
					input()
						.test_id("system-prompt-title-input")
						.w_full()
						.value({
							let ctrl = ctrl.clone();
							move || ctrl.new_prompt_segment_title.get()
						})
						.placeholder("例: 応答言語")
						.on_change({
							let ctrl = ctrl.clone();
							move |value: &str| {
								ctrl.new_prompt_segment_title.set(value.to_string())
							}
						}),
				)
				.child(field_caption("内容"))
				.child(
					input()
						.test_id("system-prompt-content-input")
						.w_full()
						.multiline(true)
						.min_h(px(72.0))
						.value({
							let ctrl = ctrl.clone();
							move || ctrl.new_prompt_segment_content.get()
						})
						.placeholder("例: Reply in the user's language")
						.on_change({
							let ctrl = ctrl.clone();
							move |value: &str| {
								ctrl.new_prompt_segment_content.set(value.to_string())
							}
						}),
				)
				.child(
					view().flex_row().justify_end().child(
						button()
							.test_id("add-system-prompt-segment")
							.px_3()
							.py_2()
							.rounded_md()
							.bg(move || theme().primary)
							.on_press({
								let ctrl = ctrl.clone();
								move || ctrl.add_prompt_segment()
							})
							.child(icon_label(Tabler::Plus, "追加", move || {
								theme().primary_foreground
							})),
					),
				),
		)
		.child(dynamic({
			let ctrl = ctrl.clone();
			move || {
				let segments = ctrl.prompt_settings.get().segments;
				let mut column = view().flex_col().gap_2();
				if segments.is_empty() {
					return column.child(
						text("追加されたセグメントはありません。「Reply in the user's language」や「Don't ask too much」などを追加できます。")
							.text_size(px(12.0))
							.text_color(move || theme().muted_foreground),
					);
				}
				for (index, segment) in segments.into_iter().enumerate() {
					let enabled = segment.enabled;
					let toggle_ctrl = ctrl.clone();
					let remove_ctrl = ctrl.clone();
					column = column.child(
						view()
							.flex_col()
							.gap_2()
							.p_3()
							.rounded_md()
							.border_1()
							.border_color(move || theme().border)
							.bg(move || {
								if enabled {
									theme().card
								} else {
									theme().muted
								}
							})
							.child(
								view()
									.flex_row()
									.items_center()
									.gap_2()
									.child(
										view()
											.flex_1()
											.min_w_0()
											.flex_col()
											.gap_1()
											.child(
												text(segment.title)
													.text_size(px(13.0))
													.font_weight(FontWeight::SEMIBOLD)
													.text_color(move || {
														if enabled {
															theme().card_foreground
														} else {
															theme().muted_foreground
														}
													}),
											)
											.child(
												text(segment.content)
													.text_size(px(12.0))
													.text_color(move || {
														if enabled {
															theme().card_foreground
														} else {
															theme().muted_foreground
														}
													}),
											),
									)
									.child(segment_toggle_button(
										&format!("toggle-system-prompt-segment-{index}"),
										enabled,
										move || toggle_ctrl.toggle_prompt_segment(index),
									))
									.child(
										button()
											.test_id(&format!(
												"remove-system-prompt-segment-{index}"
											))
											.px_2()
											.py_2()
											.rounded_md()
											.border_1()
											.border_color(move || theme().border)
											.bg(move || theme().card)
											.on_press(move || {
												remove_ctrl.remove_prompt_segment(index)
											})
											.child(
												labeled_icon(Tabler::Trash, "削除")
													.size(px(14.0))
													.text_color(move || {
														theme().muted_foreground
													}),
											),
									),
							),
					);
				}
				column
			}
		}))
}
