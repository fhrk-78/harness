//! The "スキル" tab: the currently recognized skills with on/off toggles.

use nsh_base::theme;
use nsh_core::prelude::*;
use nsh_icon_tabler::Tabler;

use crate::core::skills::SkillScope;

use super::super::controller::Controller;
use super::super::widgets::label_key;
use super::segment_toggle_button;
pub(super) fn skills_panel(ctrl: &Controller) -> impl IntoElement + use<> {
	let ctrl = ctrl.clone();
	view()
		.flex_col()
		.gap_3()
		.child(label_key(Tabler::Book, "skills.title"))
		.child(
			text(move || t!("skills.description"))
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
						text(move || t!("skills.empty"))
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
				let scope_key = match skill.scope {
					SkillScope::User => "skills.scope_user",
					SkillScope::Workspace => "skills.scope_workspace",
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
						.bg(move || if enabled { theme().card } else { theme().muted })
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
									text(move || t!("skills.scope", scope = t!(scope_key)))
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
