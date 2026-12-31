//! The "プロバイダー" settings tab: inner tabs for genai adapters and
//! user-defined OpenAI-compatible providers.

mod custom;
mod genai;

use nsh_base::{tab, tabs, theme};
use nsh_core::geometry::Axis;
use nsh_core::prelude::*;
use nsh_icon_tabler::{Icon, Tabler};

use super::super::controller::{Controller, ProviderTab};
use super::super::widgets::icon_label;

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
					.child(genai::genai_providers_panel(&genai_ctrl))
			},
		))
		.child(when(
			move || custom_ctrl.provider_tab.get() == ProviderTab::Custom,
			move || {
				view()
					.test_id("provider-custom-panel")
					.w_full()
					.child(custom::custom_providers_section(&custom_ctrl))
			},
		))
		.into_element()
}

/// The inner tab bar switching between genai adapters and custom providers.
fn provider_tabs(ctrl: &Controller) -> impl IntoElement + use<> {
	let ctrl = ctrl.clone();
	view().test_id("provider-source-tabs").w_full().child(
		tabs()
			.accessibility_label(t!("providers.source_tabs_a11y"))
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
				t!("providers.custom_tab"),
			)),
	)
}

fn provider_tab_item(
	ctrl: &Controller,
	provider_tab: ProviderTab,
	test_id: &str,
	glyph: Icon,
	title: impl IntoReactive<SharedString> + 'static,
) -> impl IntoElement {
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
