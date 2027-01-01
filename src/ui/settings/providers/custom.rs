//! The custom-provider half of the "プロバイダー" tab: templates, the add
//! form and the list of user-defined OpenAI-compatible providers.

use nsh_base::{
	SelectEntry, SelectItem, accordion, accordion_header, accordion_item, accordion_panel,
	accordion_trigger, button, input, select, theme,
};
use nsh_core::prelude::*;
use nsh_icon_tabler::{Tabler, icon};

use crate::core::custom_provider;

use super::super::super::controller::Controller;
use super::super::super::widgets::{field_caption, icon_label, label};
use super::super::segment_toggle_button;
use super::genai::api_key_visibility_button;

/// User-defined OpenAI-compatible providers: templates, an add form and
/// provider cards showing cached models with maximum context and pricing.
pub(super) fn custom_providers_section(ctrl: &Controller) -> AnyElement {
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
			text(move || t!("custom_providers.description"))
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
				.child(field_caption(move || t!("custom_providers.name_label")))
				.child(
					input()
						.test_id("custom-provider-name-input")
						.w_full()
						.placeholder(move || t!("custom_providers.name_placeholder"))
						.value(move || name_value.new_custom_provider_name.get())
						.on_change(move |value: &str| name_change.set_custom_provider_name(value)),
				)
				.child(field_caption(move || t!("custom_providers.base_url_label")))
				.child(
					input()
						.test_id("custom-provider-url-input")
						.w_full()
						.placeholder(move || t!("custom_providers.base_url_placeholder"))
						.value(move || url_value.new_custom_provider_url.get())
						.on_change(move |value: &str| url_change.set_custom_provider_url(value)),
				)
				.child(field_caption(move || t!("custom_providers.api_label")))
				.child(dynamic({
					let api_ctrl = ctrl.clone();
					move || custom_provider_api_select(&api_ctrl)
				}))
				.child(field_caption(move || t!("custom_providers.api_key_label")))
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
								.placeholder(move || t!("custom_providers.api_key_placeholder"))
								.value(move || key_value.new_custom_provider_key.get())
								.on_change(move |value: &str| {
									key_change.set_custom_provider_key(value)
								})
								.on_submit(move |_: &str| add_submit_ctrl.add_custom_provider()),
						)
						.child(api_key_visibility_button(
							ctrl,
							"custom:new".to_string(),
							"toggle-custom-provider-key-visible-draft".to_string(),
						)),
				)
				.child(dynamic(move || {
					match error_ctrl.custom_provider_error.get() {
						Some(error) => text(t!("common.error", error = error))
							.test_id("custom-provider-add-error")
							.text_size(px(12.0))
							.text_color(move || theme().destructive)
							.into_element(),
						None => view().into_element(),
					}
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
								.child(icon_label(
									Tabler::Eraser,
									move || t!("common.clear"),
									move || theme().foreground,
								)),
						)
						.child(
							button()
								.test_id("add-custom-provider")
								.px_3()
								.py_2()
								.rounded_md()
								.bg(move || theme().primary)
								.on_press(move || add_ctrl.add_custom_provider())
								.child(icon_label(
									Tabler::Plus,
									move || t!("common.add"),
									move || theme().primary_foreground,
								)),
						),
				),
		)
		.child(dynamic(move || custom_provider_cards(&cards_ctrl)))
		.into_element()
}

/// The API-shape dropdown of the add-provider form: OpenAI-compatible
/// (default), Gemini API or Claude API.
fn custom_provider_api_select(ctrl: &Controller) -> AnyElement {
	let items: Vec<SelectItem> = custom_provider::CustomProviderApi::ALL
		.iter()
		.map(|api| SelectItem::new(api.key(), t!(api.label_key())))
		.collect();
	let value_ctrl = ctrl.clone();
	let trigger_ctrl = ctrl.clone();
	let change_ctrl = ctrl.clone();
	select()
		.test_id("custom-provider-api-select")
		.items(items)
		.value(move || {
			Some(SharedString::from(
				value_ctrl.new_custom_provider_api.get().key(),
			))
		})
		.accessibility_label(t!("custom_providers.api_label"))
		.trigger(
			view()
				.test_id("custom-provider-api-trigger")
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
				.child(
					text(move || t!(trigger_ctrl.new_custom_provider_api.get().label_key()))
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
				&& let Some(api) = custom_provider::CustomProviderApi::from_key(value)
			{
				change_ctrl.set_custom_provider_api(api);
			}
		})
		.w_full()
		.into_element()
}

/// Preset templates grouped by category (cloud / gateway / local). Pressing
/// one fills the add form's name and base URL.
fn custom_provider_templates(ctrl: &Controller) -> AnyElement {
	let mut columns = view()
		.test_id("custom-provider-templates")
		.flex_col()
		.gap_2()
		.child(label(Tabler::Template, move || {
			t!("custom_providers.templates_title")
		}));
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
				.child(label(glyph, t!(category.label_key())))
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
	let api = template.api;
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
		.on_press(move || press_ctrl.apply_custom_provider_template(name, base_url, api))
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
				.child(text(base_url).text_size(px(10.0)).number_of_lines(1)),
		)
		.into_element()
}

fn custom_provider_cards(ctrl: &Controller) -> AnyElement {
	let providers = ctrl.custom_providers.get();
	if providers.is_empty() {
		return view()
			.child(
				text(move || t!("custom_providers.empty"))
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
							if bg_ctrl.selected_provider.get().as_deref() == Some(bg_key.as_str()) {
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
											text(format!(
												"{} / {}",
												t!(provider.api.label_key()),
												t!(
													"custom_providers.summary",
													url = provider.base_url,
													count = provider.models.len()
												)
											))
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
						.placeholder(move || t!("custom_providers.card_api_key_placeholder"))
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
						.on_press(move || refresh_ctrl.refresh_custom_provider_models(&refresh_id))
						.child(icon_label(
							Tabler::Refresh,
							move || t!("custom_providers.refresh"),
							move || theme().foreground,
						)),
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
						.child(icon_label(
							Tabler::Trash,
							move || t!("common.delete"),
							move || theme().destructive,
						)),
				),
		);
	let status_ctrl = ctrl.clone();
	let status_id = id.clone();
	let status_count = count;
	card = card.child(dynamic(move || {
		if !enabled {
			return view().into_element();
		}
		if status_ctrl
			.custom_provider_loading
			.get()
			.contains(&status_id)
		{
			return text(t!("providers.models_loading"))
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
			return text(t!("providers.models_error", error = error))
				.text_size(px(11.0))
				.text_color(move || theme().destructive)
				.into_element();
		}
		if status_count == 0 {
			text(t!("providers.no_models"))
				.text_size(px(11.0))
				.text_color(move || theme().muted_foreground)
				.into_element()
		} else {
			text(t!("custom_providers.models_ready"))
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
		let loading = models_ctrl
			.custom_provider_loading
			.get()
			.contains(&models_id);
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
			text(t!("providers.models_loading"))
				.text_size(px(12.0))
				.text_color(move || theme().muted_foreground)
				.into_element()
		} else if let Some(error) = error {
			text(t!("providers.models_error", error = error))
				.text_size(px(12.0))
				.text_color(move || theme().destructive)
				.into_element()
		} else {
			text(t!("providers.no_models"))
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
			change_ctrl.custom_provider_models_expanded.update(|keys| {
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
										text(t!(
											"custom_providers.models_accordion",
											name = provider_name
										))
										.text_size(px(12.0))
										.font_weight(FontWeight::SEMIBOLD)
										.text_color(move || theme().muted_foreground),
									)
									.child(
										text(t!(
											"custom_providers.model_count",
											count = model_count
										))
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
						.accessibility_label(t!("custom_providers.models_list_a11y"))
						.child(view().flex_col().gap_2().pt_2().child(body)),
				),
		)
		.into_element()
}
