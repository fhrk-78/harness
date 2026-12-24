//! The "プロバイダー" settings tab: genai adapters and user-defined
//! OpenAI-compatible providers, separated by inner tabs.

use genai::adapter::AdapterKind;
use nsh_base::{
	SelectEntry, SelectItem, accordion, accordion_header, accordion_item, accordion_panel,
	accordion_trigger, button, input, select, tab, tabs, theme,
};
use nsh_core::geometry::Axis;
use nsh_core::prelude::*;
use nsh_icon_tabler::{Icon, Tabler, icon, labeled_icon};

use crate::agent::genai_provider;
use crate::custom_provider;

use super::controller::{Controller, ProviderTab};
use super::settings_dialog::segment_toggle_button;
use super::widgets::{field_caption, icon_label, label};

/// The "プロバイダー" tab: inner tabs for genai adapters and custom
/// OpenAI-compatible providers.
pub(super) fn providers_panel(ctrl: &Controller) -> AnyElement {
	let ctrl = ctrl.clone();
	let genai_ctrl = ctrl.clone();
	let custom_ctrl = ctrl.clone();
	view()
		.flex_col()
		.gap_3()
		.child(provider_tabs(&ctrl))
		.child(when(
			move || genai_ctrl.provider_tab.get() == ProviderTab::Genai,
			move || {
				view()
					.test_id("provider-genai-panel")
					.w_full()
					.child(genai_providers_panel(&genai_ctrl))
			},
		))
		.child(when(
			move || custom_ctrl.provider_tab.get() == ProviderTab::Custom,
			move || {
				view()
					.test_id("provider-custom-panel")
					.w_full()
					.child(custom_providers_section(&custom_ctrl))
			},
		))
		.into_element()
}

/// The inner tab bar switching between genai adapters and custom providers.
fn provider_tabs(ctrl: &Controller) -> impl IntoElement + use<> {
	let ctrl = ctrl.clone();
	view()
		.test_id("provider-source-tabs")
		.w_full()
		.child(
			tabs()
				.accessibility_label("プロバイダー種別")
				.orientation(Axis::Horizontal)
				.flex_row()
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
				.child(provider_tab_item(
					&ctrl,
					ProviderTab::Genai,
					"provider-tab-genai",
					Tabler::Plug,
					"genai",
				))
				.child(provider_tab_item(
					&ctrl,
					ProviderTab::Custom,
					"provider-tab-custom",
					Tabler::World,
					"独自プロバイダー",
				)),
		)
}

fn provider_tab_item(
	ctrl: &Controller,
	provider_tab: ProviderTab,
	test_id: &str,
	glyph: Icon,
	title: &str,
) -> impl IntoElement + use<> {
	let select_ctrl = ctrl.clone();
	let press_ctrl = ctrl.clone();
	let color_ctrl = ctrl.clone();
	tab()
		.test_id(test_id)
		.selected(move || select_ctrl.provider_tab.get() == provider_tab)
		.on_press(move |_: &()| press_ctrl.provider_tab.set(provider_tab))
		.flex_1()
		.flex_row()
		.items_center()
		.justify_center()
		.px_3()
		.py_2()
		.rounded_md()
		.child(icon_label(glyph, title, move || {
			if color_ctrl.provider_tab.get() == provider_tab {
				theme().primary_foreground
			} else {
				theme().foreground
			}
		}))
}

/// The genai adapter catalog: description, search and provider cards.
fn genai_providers_panel(ctrl: &Controller) -> AnyElement {
	let search_ctrl = ctrl.clone();
	let change_ctrl = ctrl.clone();
	let cards_ctrl = ctrl.clone();
	view()
		.flex_col()
		.gap_2()
		.child(
			text("genai が対応するプロバイダです。API キーは環境変数を使い、ここで入力したキーがあれば上書きします。オンのプロバイダのモデルが選択肢に表示されます。")
				.text_size(px(12.0))
				.text_color(move || theme().muted_foreground),
		)
		.child(
			input()
				.test_id("provider-search-input")
				.w_full()
				.placeholder("プロバイダーを検索…")
				.value(move || search_ctrl.provider_search.get())
				.on_change(move |value: &str| {
					change_ctrl.provider_search.set(value.to_string())
				}),
		)
		.child(dynamic(move || provider_cards(&cards_ctrl)))
		.into_element()
}

/// User-defined OpenAI-compatible providers: templates, an add form and
/// provider cards showing cached models with maximum context and pricing.
fn custom_providers_section(ctrl: &Controller) -> AnyElement {
	let name_value = ctrl.clone();
	let name_change = ctrl.clone();
	let url_value = ctrl.clone();
	let url_change = ctrl.clone();
	let key_value = ctrl.clone();
	let key_change = ctrl.clone();
	let error_ctrl = ctrl.clone();
	let add_submit_ctrl = ctrl.clone();
	let add_ctrl = ctrl.clone();
	let clear_ctrl = ctrl.clone();
	let cards_ctrl = ctrl.clone();
	view()
		.test_id("custom-providers-section")
		.flex_col()
		.gap_3()
		.child(
			text("OpenAI 互換の /models エンドポイントからモデル一覧・最大コンテキスト・料金を取得して保持します。追加したプロバイダは genai と同様にモデル選択へ表示されます。")
				.text_size(px(12.0))
				.text_color(move || theme().muted_foreground),
		)
		.child(custom_provider_templates(ctrl))
		.child(
			view()
				.test_id("add-custom-provider-form")
				.flex_col()
				.gap_2()
				.p_3()
				.rounded_md()
				.border_1()
				.border_color(move || theme().border)
				.child(field_caption("名前"))
				.child(
					input()
						.test_id("custom-provider-name-input")
						.w_full()
						.placeholder("例: My Gateway")
						.value(move || name_value.new_custom_provider_name.get())
						.on_change(move |value: &str| name_change.set_custom_provider_name(value)),
				)
				.child(field_caption("ベース URL"))
				.child(
					input()
						.test_id("custom-provider-url-input")
						.w_full()
						.placeholder("例: https://example.com/v1")
						.value(move || url_value.new_custom_provider_url.get())
						.on_change(move |value: &str| url_change.set_custom_provider_url(value)),
				)
				.child(field_caption("API キー（任意）"))
				.child(
					view()
						.flex_row()
						.items_center()
						.gap_2()
						.child(
							input()
								.test_id("custom-provider-key-input")
								.flex_1()
								.min_w_0()
								.masked({
									let masked_ctrl = ctrl.clone();
									move || !masked_ctrl.api_key_revealed("custom:new")
								})
								.placeholder("例: sk-...（不要なら空）")
								.value(move || key_value.new_custom_provider_key.get())
								.on_change(move |value: &str| key_change.set_custom_provider_key(value))
								.on_submit(move |_: &str| add_submit_ctrl.add_custom_provider()),
						)
						.child(api_key_visibility_button(
							ctrl,
							"custom:new".to_string(),
							"toggle-custom-provider-key-visible-draft".to_string(),
						)),
				)
				.child(dynamic(move || match error_ctrl.custom_provider_error.get() {
					Some(error) => text(format!("エラー: {error}"))
						.test_id("custom-provider-add-error")
						.text_size(px(12.0))
						.text_color(move || theme().destructive)
						.into_element(),
					None => view().into_element(),
				}))
				.child(
					view()
						.flex_row()
						.items_center()
						.justify_end()
						.gap_2()
						.child(
							button()
								.test_id("clear-custom-provider-draft")
								.px_3()
								.py_2()
								.rounded_md()
								.border_1()
								.border_color(move || theme().border)
								.bg(move || theme().card)
								.on_press(move || clear_ctrl.clear_custom_provider_draft())
								.child(icon_label(Tabler::Eraser, "クリア", move || {
									theme().foreground
								})),
						)
						.child(
							button()
								.test_id("add-custom-provider")
								.px_3()
								.py_2()
								.rounded_md()
								.bg(move || theme().primary)
								.on_press(move || add_ctrl.add_custom_provider())
								.child(icon_label(Tabler::Plus, "追加", move || {
									theme().primary_foreground
								})),
						),
				),
		)
		.child(dynamic(move || custom_provider_cards(&cards_ctrl)))
		.into_element()
}

/// Preset templates grouped by category (cloud / gateway / local). Pressing
/// one fills the add form's name and base URL.
fn custom_provider_templates(ctrl: &Controller) -> AnyElement {
	let mut columns = view()
		.test_id("custom-provider-templates")
		.flex_col()
		.gap_2()
		.child(label(Tabler::Template, "テンプレートから追加"));
	let mut categories = view().w_full().flex_row().items_start().gap_2();
	for &category in custom_provider::ProviderTemplateCategory::ALL {
		let glyph = match category {
			custom_provider::ProviderTemplateCategory::Cloud => Tabler::Cloud,
			custom_provider::ProviderTemplateCategory::Gateway => Tabler::Network,
			custom_provider::ProviderTemplateCategory::Local => Tabler::DeviceDesktop,
		};
		let mut buttons = view().flex_col().gap_1();
		for template in custom_provider::TEMPLATES
			.iter()
			.filter(|template| template.category == category)
		{
			buttons = buttons.child(custom_provider_template_button(ctrl, template));
		}
		categories = categories.child(
			view()
				.test_id(&format!("custom-template-category-{}", category.key()))
				.flex_1()
				.min_w_0()
				.flex_col()
				.gap_2()
				.p_3()
				.rounded_md()
				.border_1()
				.border_color(move || theme().border)
				.bg(move || theme().card)
				.child(label(glyph, category.label()))
				.child(buttons),
		);
	}
	columns = columns.child(categories);
	columns.into_element()
}

fn custom_provider_template_button(
	ctrl: &Controller,
	template: &'static custom_provider::ProviderTemplate,
) -> AnyElement {
	let press_ctrl = ctrl.clone();
	let bg_ctrl = ctrl.clone();
	let color_ctrl = ctrl.clone();
	let name = template.name;
	let base_url = template.base_url;
	button()
		.test_id(&template.test_id())
		.w_full()
		.px_2()
		.py_2()
		.rounded_md()
		.border_1()
		.border_color(move || theme().border)
		.bg(move || {
			if bg_ctrl.new_custom_provider_name.get() == name
				&& bg_ctrl.new_custom_provider_url.get() == base_url
			{
				theme().primary
			} else {
				theme().card
			}
		})
		.on_press(move || press_ctrl.apply_custom_provider_template(name, base_url))
		.child(
			view()
				.flex_col()
				.items_start()
				.gap_1()
				.text_color(move || {
					if color_ctrl.new_custom_provider_name.get() == name
						&& color_ctrl.new_custom_provider_url.get() == base_url
					{
						theme().primary_foreground
					} else {
						theme().foreground
					}
				})
				.child(
					text(name)
						.text_size(px(12.0))
						.font_weight(FontWeight::SEMIBOLD),
				)
				.child(
					text(base_url)
						.text_size(px(10.0))
						.number_of_lines(1),
				),
		)
		.into_element()
}

fn custom_provider_cards(ctrl: &Controller) -> AnyElement {
	let providers = ctrl.custom_providers.get();
	if providers.is_empty() {
		return view()
			.child(
				text("独自プロバイダーは登録されていません。")
					.text_size(px(12.0))
					.text_color(move || theme().muted_foreground),
			)
			.into_element();
	}
	let mut column = view().flex_col().gap_2();
	for (index, provider) in providers.into_iter().enumerate() {
		column = column.child(custom_provider_card(ctrl, index, provider));
	}
	column.into_element()
}

fn custom_provider_card(
	ctrl: &Controller,
	index: usize,
	provider: custom_provider::CustomProviderConfig,
) -> AnyElement {
	let id = provider.id.clone();
	let key = provider.key();
	let enabled = provider.enabled;

	let select_ctrl = ctrl.clone();
	let select_id = id.clone();
	let bg_ctrl = ctrl.clone();
	let bg_key = key.clone();
	let color_ctrl = ctrl.clone();
	let color_key = key.clone();
	let hint_ctrl = ctrl.clone();
	let hint_key = key.clone();
	let toggle_ctrl = ctrl.clone();
	let toggle_id = id.clone();

	let key_value_ctrl = ctrl.clone();
	let key_value_id = id.clone();
	let key_change_ctrl = ctrl.clone();
	let key_change_id = id.clone();
	let key_blur_ctrl = ctrl.clone();
	let key_blur_id = id.clone();
	let key_submit_ctrl = ctrl.clone();
	let key_submit_id = id.clone();

	let refresh_ctrl = ctrl.clone();
	let refresh_id = id.clone();
	let remove_ctrl = ctrl.clone();
	let remove_id = id.clone();

	let count = provider.models.len();
	let mut card = view()
		.test_id(&format!("custom-provider-card-{index}"))
		.flex_col()
		.gap_2()
		.p_3()
		.rounded_md()
		.border_1()
		.border_color(move || theme().border)
		.child(
			view()
				.flex_row()
				.items_center()
				.gap_2()
				.child(
					button()
						.test_id(&format!("custom-provider-{index}"))
						.flex_1()
						.min_w_0()
						.px_3()
						.py_2()
						.rounded_md()
						.border_1()
						.border_color(move || theme().border)
						.bg(move || {
							if bg_ctrl.selected_provider.get().as_deref()
								== Some(bg_key.as_str())
							{
								theme().primary
							} else if enabled {
								theme().card
							} else {
								theme().muted
							}
						})
						.on_press(move || select_ctrl.select_custom_provider(&select_id))
						.child(
							view()
								.flex_row()
								.items_center()
								.gap_2()
								.flex_1()
								.min_w_0()
								.text_color(move || {
									if color_ctrl.selected_provider.get().as_deref()
										== Some(color_key.as_str())
									{
										theme().primary_foreground
									} else if enabled {
										theme().foreground
									} else {
										theme().muted_foreground
									}
								})
								.child(icon(Tabler::World).size(px(14.0)))
								.child(
									view()
										.flex_col()
										.items_start()
										.gap_1()
										.flex_1()
										.min_w_0()
										.child(
											text(provider.name.clone())
												.text_size(px(12.0))
												.font_weight(FontWeight::SEMIBOLD),
										)
										.child(
											text(format!("{} / モデル {count} 件", provider.base_url))
												.text_size(px(11.0))
												.text_color(move || {
													if hint_ctrl.selected_provider.get().as_deref()
														== Some(hint_key.as_str())
													{
														theme().primary_foreground
													} else {
														theme().muted_foreground
													}
												}),
										),
								),
						),
				)
				.child(segment_toggle_button(
					&format!("toggle-custom-provider-{index}"),
					enabled,
					move || toggle_ctrl.toggle_custom_provider(&toggle_id),
				)),
		)
		.child(
			view()
				.flex_row()
				.items_center()
				.gap_2()
				.child(
					input()
						.test_id(&format!("custom-provider-key-input-{index}"))
						.flex_1()
						.min_w_0()
						.masked({
							let masked_ctrl = ctrl.clone();
							let reveal_key = format!("custom:{index}");
							move || !masked_ctrl.api_key_revealed(&reveal_key)
						})
						.placeholder("API キー（ローカルなら不要）")
						.value(move || key_value_ctrl.custom_provider_key_draft(&key_value_id))
						.on_change(move |value: &str| {
							key_change_ctrl.set_custom_provider_key_draft(&key_change_id, value)
						})
						.on_blur(move || key_blur_ctrl.commit_custom_provider_api_key(&key_blur_id))
						.on_submit(move |_: &str| {
							key_submit_ctrl.commit_custom_provider_api_key(&key_submit_id)
						}),
				)
				.child(api_key_visibility_button(
					ctrl,
					format!("custom:{index}"),
					format!("toggle-custom-provider-key-visible-{index}"),
				)),
		)
		.child(
			view()
				.flex_row()
				.items_center()
				.justify_end()
				.gap_2()
				.child(
					button()
						.test_id(&format!("refresh-custom-provider-{index}"))
						.px_2()
						.py_1()
						.rounded_md()
						.border_1()
						.border_color(move || theme().border)
						.bg(move || theme().card)
						.on_press(move || {
							refresh_ctrl.refresh_custom_provider_models(&refresh_id)
						})
						.child(icon_label(Tabler::Refresh, "再取得", move || {
							theme().foreground
						})),
				)
				.child(
					button()
						.test_id(&format!("remove-custom-provider-{index}"))
						.px_2()
						.py_1()
						.rounded_md()
						.border_1()
						.border_color(move || theme().border)
						.bg(move || theme().card)
						.on_press(move || remove_ctrl.remove_custom_provider(&remove_id))
						.child(icon_label(Tabler::Trash, "削除", move || {
							theme().destructive
						})),
				),
		);
	let status_ctrl = ctrl.clone();
	let status_id = id.clone();
	let status_count = count;
	card = card.child(dynamic(move || {
		if !enabled {
			return view().into_element();
		}
		if status_ctrl.custom_provider_loading.get().contains(&status_id) {
			return text("モデルを読み込み中…")
				.text_size(px(11.0))
				.text_color(move || theme().muted_foreground)
				.into_element();
		}
		if let Some(error) = status_ctrl
			.custom_provider_errors
			.get()
			.get(&status_id)
			.cloned()
		{
			return text(format!("モデルを取得できません: {error}"))
				.text_size(px(11.0))
				.text_color(move || theme().destructive)
				.into_element();
		}
		if status_count == 0 {
			text("モデルがありません")
				.text_size(px(11.0))
				.text_color(move || theme().muted_foreground)
				.into_element()
		} else {
			text("モデル・料金・最大コンテキストを保持しています")
				.text_size(px(11.0))
				.text_color(move || theme().muted_foreground)
				.into_element()
		}
	}));
	let models_ctrl = ctrl.clone();
	let models_id = id;
	card.child(dynamic(move || {
		let key = custom_provider::provider_key(&models_id);
		if models_ctrl.selected_provider.get().as_deref() != Some(key.as_str()) {
			return view().into_element();
		}
		let Some(provider) = models_ctrl
			.custom_providers
			.get()
			.into_iter()
			.find(|provider| provider.id == models_id)
		else {
			return view().into_element();
		};
		let loading = models_ctrl.custom_provider_loading.get().contains(&models_id);
		let error = models_ctrl
			.custom_provider_errors
			.get()
			.get(&models_id)
			.cloned();
		custom_provider_models_section(&models_ctrl, &provider, index, loading, error)
	}))
	.into_element()
}

fn custom_provider_models_section(
	ctrl: &Controller,
	provider: &custom_provider::CustomProviderConfig,
	index: usize,
	loading: bool,
	error: Option<String>,
) -> AnyElement {
	let key = provider.key();
	let provider_id = provider.id.clone();
	let provider_name = provider.name.clone();
	let model_count = provider.models.len();
	let accordion_id = provider_id.clone();
	let item_value = SharedString::from(accordion_id.clone());
	let item_value_for_item = item_value.clone();
	let item_value_for_value = item_value.clone();
	let value_ctrl = ctrl.clone();
	let value_id = provider_id.clone();
	let change_ctrl = ctrl.clone();
	let change_id = provider_id.clone();
	let chevron_ctrl = ctrl.clone();
	let chevron_id = provider_id;
	let body: AnyElement = if provider.models.is_empty() {
		if loading {
			text("モデルを読み込み中…")
				.text_size(px(12.0))
				.text_color(move || theme().muted_foreground)
				.into_element()
		} else if let Some(error) = error {
			text(format!("モデルを取得できません: {error}"))
				.text_size(px(12.0))
				.text_color(move || theme().destructive)
				.into_element()
		} else {
			text("モデルがありません")
				.text_size(px(12.0))
				.text_color(move || theme().muted_foreground)
				.into_element()
		}
	} else {
		let mut rows = view().flex_col().gap_2();
		for (model_index, model) in provider.models.iter().enumerate() {
			let model_id = model.id.clone();
			let press_id = model_id.clone();
			let press_key = key.clone();
			let press_ctrl = ctrl.clone();
			let bg_ctrl = ctrl.clone();
			let bg_key = key.clone();
			let bg_id = model_id.clone();
			let color_ctrl = ctrl.clone();
			let color_key = key.clone();
			let color_id = model_id.clone();
			let context_line = custom_provider::format_context(model);
			let pricing_line = custom_provider::format_pricing(&model.pricing);
			rows = rows.child(
				button()
					.test_id(&format!("custom-model-{model_index}"))
					.w_full()
					.flex_col()
					.items_start()
					.gap_1()
					.p_2()
					.rounded_md()
					.border_1()
					.border_color(move || theme().border)
					.bg(move || {
						if bg_ctrl.selected_provider.get().as_deref() == Some(bg_key.as_str())
							&& bg_ctrl.selected_model.get() == bg_id
						{
							theme().primary
						} else {
							theme().muted
						}
					})
					.on_press(move || {
						press_ctrl.select_provider_model(&press_key, press_id.clone())
					})
					.child(
						view()
							.flex_col()
							.items_start()
							.gap_1()
							.text_color(move || {
								if color_ctrl.selected_provider.get().as_deref()
									== Some(color_key.as_str())
									&& color_ctrl.selected_model.get() == color_id
								{
									theme().primary_foreground
								} else {
									theme().foreground
								}
							})
							.child(
								text(model_id)
									.text_size(px(12.0))
									.font_weight(FontWeight::SEMIBOLD),
							)
							.child(text(context_line).text_size(px(11.0)))
							.child(text(pricing_line).text_size(px(11.0))),
					),
			);
		}
		rows.into_element()
	};
	accordion()
		.test_id("custom-provider-models")
		.flex_col()
		.value(move || {
			if value_ctrl
				.custom_provider_models_expanded
				.get()
				.contains(&value_id)
			{
				vec![item_value_for_value.clone()]
			} else {
				Vec::new()
			}
		})
		.on_change(move |next: &Vec<SharedString>| {
			let expanded = next.iter().any(|item| item.as_str() == accordion_id);
			change_ctrl
				.custom_provider_models_expanded
				.update(|keys| {
					if expanded {
						keys.insert(change_id.clone());
					} else {
						keys.remove(&change_id);
					}
				});
		})
		.child(
			accordion_item()
				.value(item_value_for_item)
				.child(
					accordion_header().child(
						accordion_trigger()
							.test_id(&format!("toggle-custom-provider-models-{index}"))
							.w_full()
							.flex_row()
							.items_center()
							.justify_between()
							.gap_2()
							.px_3()
							.py_2()
							.rounded_md()
							.border_1()
							.border_color(move || theme().border)
							.bg(move || theme().muted)
							.child(
								view()
									.flex_row()
									.items_center()
									.gap_2()
									.child(
										icon(Tabler::Cpu)
											.size(px(14.0))
											.text_color(move || theme().muted_foreground),
									)
									.child(
										text(format!("モデル（{provider_name}）"))
											.text_size(px(12.0))
											.font_weight(FontWeight::SEMIBOLD)
											.text_color(move || theme().muted_foreground),
									)
									.child(
										text(format!("{model_count} 件"))
											.text_size(px(11.0))
											.text_color(move || theme().muted_foreground),
									),
							)
							.child(dynamic(move || {
								let glyph = if chevron_ctrl
									.custom_provider_models_expanded
									.get()
									.contains(&chevron_id)
								{
									Tabler::ChevronDown
								} else {
									Tabler::ChevronRight
								};
								icon(glyph)
									.size(px(14.0))
									.text_color(move || theme().muted_foreground)
									.into_element()
							})),
					),
				)
				.child(
					accordion_panel()
						.accessibility_label("モデル一覧")
						.child(view().flex_col().gap_2().pt_2().child(body)),
				),
		)
		.into_element()
}

/// The provider cards matching the providers-tab search query (provider
/// label, adapter key or environment variable name, case-insensitive).
fn provider_cards(ctrl: &Controller) -> AnyElement {
	let query = ctrl.provider_search.get().trim().to_lowercase();
	let mut providers = view().flex_col().gap_2();
	let mut shown = 0usize;
	for &kind in genai_provider::all_adapters() {
		if !provider_matches(kind, &query) {
			continue;
		}
		shown += 1;
		providers = providers.child(provider_card(ctrl, kind));
	}
	if shown == 0 {
		providers = providers.child(
			text("一致するプロバイダーがありません")
				.text_size(px(12.0))
				.text_color(move || theme().muted_foreground),
		);
	}
	providers.into_element()
}

fn provider_matches(kind: AdapterKind, query: &str) -> bool {
	if query.is_empty() {
		return true;
	}
	kind.as_str().to_lowercase().contains(query)
		|| kind.as_lower_str().contains(query)
		|| genai_provider::adapter_env_name(kind)
			.is_some_and(|env| env.to_lowercase().contains(query))
}

/// Eye button that toggles whether the API key input `key` is masked.
fn api_key_visibility_button(
	ctrl: &Controller,
	key: String,
	test_id: String,
) -> impl IntoElement + use<> {
	let press_ctrl = ctrl.clone();
	let press_key = key.clone();
	let view_ctrl = ctrl.clone();
	button()
		.test_id(&test_id)
		.px_2()
		.py_2()
		.rounded_md()
		.border_1()
		.border_color(move || theme().border)
		.bg(move || theme().card)
		.on_press(move || press_ctrl.toggle_api_key_visibility(&press_key))
		.child(dynamic(move || {
			let visible = view_ctrl.api_key_revealed(&key);
			labeled_icon(
				if visible { Tabler::EyeOff } else { Tabler::Eye },
				if visible { "APIキーを隠す" } else { "APIキーを表示" },
			)
			.size(px(16.0))
			.text_color(move || theme().muted_foreground)
		}))
}

fn provider_card(ctrl: &Controller, kind: AdapterKind) -> AnyElement {
	let key = kind.as_lower_str().to_string();
	let label_text = kind.as_str().to_string();
	let env_name = genai_provider::adapter_env_name(kind).map(str::to_string);
	let env_hint = match &env_name {
		Some(name) => format!("環境変数: {name}"),
		None => "APIキー不要（ローカル）".to_string(),
	};
	let placeholder = match &env_name {
		Some(name) => format!("APIキー（未入力なら {name}）"),
		None => "APIキー（不要・任意）".to_string(),
	};
	let key_input_id = format!("provider-key-input-{key}");

	let select_ctrl = ctrl.clone();
	let bg_ctrl = ctrl.clone();
	let bg_key = key.clone();
	let color_ctrl = ctrl.clone();
	let color_key = key.clone();
	let hint_ctrl = ctrl.clone();
	let hint_key = key.clone();
	let toggle_ctrl = ctrl.clone();
	let toggle_key = key.clone();
	let value_ctrl = ctrl.clone();
	let change_ctrl = ctrl.clone();
	let blur_ctrl = ctrl.clone();
	let submit_ctrl = ctrl.clone();
	let status_ctrl = ctrl.clone();
	let models_ctrl = ctrl.clone();

	view()
		.flex_col()
		.gap_2()
		.p_3()
		.rounded_md()
		.border_1()
		.border_color(move || theme().border)
		.child(
			view()
				.flex_row()
				.items_center()
				.gap_2()
				.child(
					button()
						.test_id(&format!("provider-{key}"))
						.flex_1()
						.min_w_0()
						.px_3()
						.py_2()
						.rounded_md()
						.border_1()
						.border_color(move || theme().border)
						.bg(move || {
							if bg_ctrl.selected_provider.get().as_deref() == Some(bg_key.as_str())
							{
								theme().primary
							} else if bg_ctrl.provider_enabled(kind) {
								theme().card
							} else {
								theme().muted
							}
						})
						.on_press(move || select_ctrl.select_provider(kind))
						.child(
							view()
								.flex_row()
								.items_center()
								.gap_2()
								.flex_1()
								.min_w_0()
								.text_color(move || {
									if color_ctrl.selected_provider.get().as_deref()
										== Some(color_key.as_str())
									{
										theme().primary_foreground
									} else if color_ctrl.provider_enabled(kind) {
										theme().foreground
									} else {
										theme().muted_foreground
									}
								})
								.child(icon(Tabler::Api).size(px(14.0)))
								.child(
									view()
										.flex_col()
										.items_start()
										.gap_1()
										.flex_1()
										.min_w_0()
										.child(
											text(label_text)
												.text_size(px(12.0))
												.font_weight(FontWeight::SEMIBOLD),
										)
										.child(
											text(env_hint)
												.text_size(px(11.0))
												.text_color(move || {
													if hint_ctrl.selected_provider.get().as_deref()
														== Some(hint_key.as_str())
													{
														theme().primary_foreground
													} else {
														theme().muted_foreground
													}
												}),
										),
								),
						),
				)
				.child(dynamic(move || {
					let enabled = toggle_ctrl.provider_enabled(kind);
					let press_ctrl = toggle_ctrl.clone();
					segment_toggle_button(
						&format!("toggle-provider-{toggle_key}"),
						enabled,
						move || press_ctrl.toggle_provider(kind),
					)
				})),
		)
		.child(
			view()
				.flex_row()
				.items_center()
				.gap_2()
				.child(
					input()
						.test_id(&key_input_id)
						.flex_1()
						.min_w_0()
						.masked({
							let masked_ctrl = ctrl.clone();
							let reveal_key = format!("provider:{key}");
							move || !masked_ctrl.api_key_revealed(&reveal_key)
						})
						.placeholder(placeholder)
						.value(move || value_ctrl.provider_api_key(kind))
						.on_change(move |value: &str| {
							change_ctrl.set_provider_api_key(kind, value.to_string())
						})
						.on_blur(move || blur_ctrl.refresh_provider_models(kind))
						.on_submit(move |_: &str| submit_ctrl.refresh_provider_models(kind)),
				)
				.child(api_key_visibility_button(
					ctrl,
					format!("provider:{key}"),
					format!("toggle-provider-key-visible-{key}"),
				)),
		)
		.child(dynamic(move || {
			let state = status_ctrl.provider_model_state(kind);
			if state.loading {
				return text("モデルを読み込み中…")
					.text_size(px(11.0))
					.text_color(move || theme().muted_foreground)
					.into_element();
			}
			if let Some(error) = state.error {
				return text(format!("モデルを取得できません: {error}"))
					.text_size(px(11.0))
					.text_color(move || theme().destructive)
					.into_element();
			}
			view().into_element()
		}))
		.child(dynamic(move || {
			if models_ctrl.selected_provider.get().as_deref() != Some(key.as_str()) {
				return view().into_element();
			}
			provider_models_section(&models_ctrl, kind)
		}))
		.into_element()
}

fn provider_models_section(ctrl: &Controller, kind: AdapterKind) -> AnyElement {
	let state = ctrl.provider_model_state(kind);
	let mut column = view()
		.flex_col()
		.gap_2()
		.child(label(Tabler::Cpu, &format!("モデル（{}）", kind.as_str())));
	if state.loading && state.models.is_empty() {
		return column
			.child(
				text("モデルを読み込み中…")
					.text_size(px(12.0))
					.text_color(move || theme().muted_foreground),
			)
			.into_element();
	}
	if let Some(error) = &state.error {
		column = column.child(
			text(format!("モデルを取得できません: {error}"))
				.text_size(px(12.0))
				.text_color(move || theme().destructive),
		);
	}
	if state.models.is_empty() {
		if state.error.is_none() {
			column = column.child(
				text("モデルがありません")
					.text_size(px(12.0))
					.text_color(move || theme().muted_foreground),
			);
		}
		return column.into_element();
	}
	column.child(provider_model_select(ctrl, kind)).into_element()
}

/// The selected provider's model picker: a searchable dropdown whose trigger
/// is empty while no model is selected.
fn provider_model_select(ctrl: &Controller, kind: AdapterKind) -> AnyElement {
	let state = ctrl.provider_model_state(kind);
	let items: Vec<SelectItem> = state
		.models
		.into_iter()
		.map(|model| SelectItem::new(model.clone(), model))
		.collect();
	let key = kind.as_lower_str().to_string();
	let key_value = key.clone();
	let key_trigger = key;
	let value_ctrl = ctrl.clone();
	let trigger_ctrl = ctrl.clone();
	let change_ctrl = ctrl.clone();
	select()
		.test_id("provider-model-select")
		.items(items)
		.value(move || {
			if value_ctrl.selected_provider.get().as_deref() != Some(key_value.as_str()) {
				return None;
			}
			let model = value_ctrl.selected_model.get();
			if model.is_empty() {
				None
			} else {
				Some(SharedString::from(model))
			}
		})
		.accessibility_label("モデル")
		.searchable(true)
		.search_placeholder("モデルを検索")
		.search_accessibility_label("モデルを検索")
		.search_test_id("provider-model-search")
		.empty(
			text("一致するモデルがありません")
				.text_size(px(12.0))
				.text_color(move || theme().muted_foreground),
		)
		.trigger(
			view()
				.test_id("provider-model-trigger")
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
				.child(icon(Tabler::Cpu).size(px(14.0)))
				.child(
					text(move || {
						if trigger_ctrl.selected_provider.get().as_deref()
							== Some(key_trigger.as_str())
						{
							trigger_ctrl.selected_model.get()
						} else {
							String::new()
						}
					})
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
			if let Some(value) = value {
				change_ctrl.select_model(value.to_string());
			}
		})
		.w_full()
		.into_element()
}
