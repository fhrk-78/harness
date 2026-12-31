//! The genai half of the "プロバイダー" tab: search, provider cards,
//! API-key overrides, on/off toggles and model catalogs for built-in
//! adapters.

use genai::adapter::AdapterKind;
use nsh_base::{SelectEntry, SelectItem, button, input, select, theme};
use nsh_core::prelude::*;
use nsh_icon_tabler::{Tabler, icon, labeled_icon};

use crate::agent::genai_provider;

use super::super::super::controller::Controller;
use super::super::super::widgets::label;
use super::super::segment_toggle_button;

/// The genai adapter catalog: description, search and provider cards.
pub(super) fn genai_providers_panel(ctrl: &Controller) -> AnyElement {
	let search_ctrl = ctrl.clone();
	let change_ctrl = ctrl.clone();
	let cards_ctrl = ctrl.clone();
	view()
		.flex_col()
		.gap_2()
		.child(
			text(move || t!("providers.genai_description"))
				.text_size(px(12.0))
				.text_color(move || theme().muted_foreground),
		)
		.child(
			input()
				.test_id("provider-search-input")
				.w_full()
				.placeholder(move || t!("providers.genai_search_placeholder"))
				.value(move || search_ctrl.provider_search.get())
				.on_change(move |value: &str| change_ctrl.provider_search.set(value.to_string())),
		)
		.child(dynamic(move || provider_cards(&cards_ctrl)))
		.into_element()
}

/// The provider cards matching the providers-tab search query (provider
/// label, adapter key or environment variable name, case-insensitive).
pub(super) fn provider_cards(ctrl: &Controller) -> AnyElement {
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
			text(move || t!("providers.genai_no_match"))
				.text_size(px(12.0))
				.text_color(move || theme().muted_foreground),
		);
	}
	providers.into_element()
}

pub(super) fn provider_matches(kind: AdapterKind, query: &str) -> bool {
	if query.is_empty() {
		return true;
	}
	kind.as_str().to_lowercase().contains(query)
		|| kind.as_lower_str().contains(query)
		|| genai_provider::adapter_env_name(kind)
			.is_some_and(|env| env.to_lowercase().contains(query))
}

/// Eye button that toggles whether the API key input `key` is masked.
pub(super) fn api_key_visibility_button(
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
				if visible {
					t!("providers.api_key_hide")
				} else {
					t!("providers.api_key_show")
				},
			)
			.size(px(16.0))
			.text_color(move || theme().muted_foreground)
		}))
}

pub(super) fn provider_card(ctrl: &Controller, kind: AdapterKind) -> AnyElement {
	let key = kind.as_lower_str().to_string();
	let label_text = kind.as_str().to_string();
	let env_name = genai_provider::adapter_env_name(kind).map(str::to_string);
	let env_hint = match &env_name {
		Some(name) => t!("providers.env_hint", name = name),
		None => t!("providers.env_none_local"),
	};
	let placeholder = match &env_name {
		Some(name) => t!("providers.api_key_placeholder_env", name = name),
		None => t!("providers.api_key_placeholder_optional"),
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
							if bg_ctrl.selected_provider.get().as_deref() == Some(bg_key.as_str()) {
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
										.child(text(env_hint).text_size(px(11.0)).text_color(
											move || {
												if hint_ctrl.selected_provider.get().as_deref()
													== Some(hint_key.as_str())
												{
													theme().primary_foreground
												} else {
													theme().muted_foreground
												}
											},
										)),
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
				return text(t!("providers.models_loading"))
					.text_size(px(11.0))
					.text_color(move || theme().muted_foreground)
					.into_element();
			}
			if let Some(error) = state.error {
				return text(t!("providers.models_error", error = error))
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

pub(super) fn provider_models_section(ctrl: &Controller, kind: AdapterKind) -> AnyElement {
	let state = ctrl.provider_model_state(kind);
	let mut column = view().flex_col().gap_2().child(label(
		Tabler::Cpu,
		t!("providers.models_label", provider = kind.as_str()),
	));
	if state.loading && state.models.is_empty() {
		return column
			.child(
				text(t!("providers.models_loading"))
					.text_size(px(12.0))
					.text_color(move || theme().muted_foreground),
			)
			.into_element();
	}
	if let Some(error) = &state.error {
		column = column.child(
			text(t!("providers.models_error", error = error))
				.text_size(px(12.0))
				.text_color(move || theme().destructive),
		);
	}
	if state.models.is_empty() {
		if state.error.is_none() {
			column = column.child(
				text(t!("providers.no_models"))
					.text_size(px(12.0))
					.text_color(move || theme().muted_foreground),
			);
		}
		return column.into_element();
	}
	column
		.child(provider_model_select(ctrl, kind))
		.into_element()
}

/// The selected provider's model picker: a searchable dropdown whose trigger
/// is empty while no model is selected.
pub(super) fn provider_model_select(ctrl: &Controller, kind: AdapterKind) -> AnyElement {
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
		.accessibility_label(t!("composer.model_a11y"))
		.searchable(true)
		.search_placeholder(t!("composer.model_search"))
		.search_accessibility_label(t!("composer.model_search"))
		.search_test_id("provider-model-search")
		.empty(
			text(move || t!("composer.model_no_match"))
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
