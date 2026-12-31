//! The first-launch onboarding screen: theme, send key and response
//! notifications, one step at a time. Shown instead of the workspace while
//! `Controller::onboarding` is `Some(step)`.

use nsh_base::{button, theme};
use nsh_core::prelude::*;
use nsh_icon_tabler::Tabler;

use super::controller::{Controller, OnboardingStep};
use super::settings::{segment_toggle_button, send_key_select, theme_select};
use super::widgets::icon_label;

/// The onboarding screen for the current step: a centered card with the
/// app name, the step's controls and the Back / Next footer.
pub(super) fn onboarding_page(ctrl: &Controller) -> impl IntoElement + use<> {
	let ctrl = ctrl.clone();
	view()
		.test_id("onboarding")
		.flex_1()
		.w_full()
		.h_full()
		.flex_col()
		.items_center()
		.justify_center()
		.bg(move || theme().background)
		.text_color(move || theme().foreground)
		.child(
			view()
				.test_id("onboarding-card")
				.w(px(520.0))
				.flex_col()
				.rounded_lg()
				.border_1()
				.border_color(move || theme().border)
				.bg(move || theme().card)
				.p_6()
				.gap_4()
				.child(header())
				.child(dynamic({
					let ctrl = ctrl.clone();
					move || step_body(&ctrl)
				}))
				.child(footer(&ctrl)),
		)
}

/// The card's heading: the app name and a one-line welcome.
fn header() -> impl IntoElement + use<> {
	view()
		.flex_col()
		.gap_1()
		.child(icon_label(
			Tabler::Rocket,
			move || t!("onboarding.title"),
			move || theme().foreground,
		))
		.child(
			text(move || t!("onboarding.description"))
				.text_size(px(12.0))
				.text_color(move || theme().muted_foreground),
		)
}

/// The current step's caption and controls.
fn step_body(ctrl: &Controller) -> AnyElement {
	let Some(step) = ctrl.onboarding.get() else {
		return view().into_element();
	};
	view()
		.test_id("onboarding-step")
		.flex_col()
		.gap_3()
		.child(
			view()
				.flex_row()
				.items_center()
				.gap_2()
				.child(
					text(move || {
						t!(
							"onboarding.step",
							current = step.number(),
							total = OnboardingStep::ALL.len()
						)
					})
					.text_size(px(11.0))
					.text_color(move || theme().muted_foreground),
				)
				.child(
					text(move || step_title(step))
						.text_size(px(14.0))
						.font_weight(FontWeight::SEMIBOLD)
						.text_color(move || theme().foreground),
				),
		)
		.child(
			text(move || step_description(step))
				.text_size(px(12.0))
				.text_color(move || theme().muted_foreground),
		)
		.child(step_controls(ctrl, step))
		.into_element()
}

fn step_title(step: OnboardingStep) -> String {
	match step {
		OnboardingStep::Theme => t!("onboarding.theme_title"),
		OnboardingStep::SendKey => t!("onboarding.send_key_title"),
		OnboardingStep::NotifyResponse => t!("onboarding.notify_response_title"),
	}
}

fn step_description(step: OnboardingStep) -> String {
	match step {
		OnboardingStep::Theme => t!("onboarding.theme_description"),
		OnboardingStep::SendKey => t!("onboarding.send_key_description"),
		OnboardingStep::NotifyResponse => t!("onboarding.notify_response_description"),
	}
}

/// The controls of one step: the same selectors and toggle the settings
/// pages use, so the onboarding picks the values the settings store.
fn step_controls(ctrl: &Controller, step: OnboardingStep) -> AnyElement {
	match step {
		OnboardingStep::Theme => theme_select(ctrl),
		OnboardingStep::SendKey => send_key_select(ctrl),
		OnboardingStep::NotifyResponse => {
			let press_ctrl = ctrl.clone();
			view()
				.test_id("onboarding-notify-response")
				.flex_col()
				.gap_2()
				.child(segment_toggle_button(
					"onboarding-notify-response-toggle",
					ctrl.notify_response.get(),
					move || press_ctrl.select_notify_response(
						!press_ctrl.notify_response.get_untracked(),
					),
				))
				.into_element()
		}
	}
}

/// The card's footer: Back (hidden on the first step) and Next / Start.
fn footer(ctrl: &Controller) -> impl IntoElement + use<> {
	let ctrl = ctrl.clone();
	view()
		.flex_row()
		.items_center()
		.justify_between()
		.w_full()
		.child(dynamic({
			let ctrl = ctrl.clone();
			move || match ctrl.onboarding.get() {
				Some(step) if step != OnboardingStep::default() => {
					let press_ctrl = ctrl.clone();
					button()
						.test_id("onboarding-back")
						.px_4()
						.py_2()
						.rounded_md()
						.border_1()
						.border_color(move || theme().border)
						.bg(move || theme().card)
						.on_press(move || press_ctrl.onboarding_back())
						.child(icon_label(
							Tabler::ArrowLeft,
							move || t!("onboarding.back"),
							move || theme().foreground,
						))
						.into_element()
				}
				_ => view().into_element(),
			}
		}))
		.child(dynamic({
			let ctrl = ctrl.clone();
			move || {
				let last = ctrl
					.onboarding
					.get()
					.is_some_and(|step| step.next().is_none());
				let press_ctrl = ctrl.clone();
				button()
					.test_id("onboarding-next")
					.px_4()
					.py_2()
					.rounded_md()
					.bg(move || theme().primary)
					.on_press(move || press_ctrl.onboarding_next())
					.child(icon_label(
						Tabler::ArrowRight,
						move || {
							if last {
								t!("onboarding.start")
							} else {
								t!("onboarding.next")
							}
						},
						move || theme().primary_foreground,
					))
					.into_element()
			}
		}))
}
