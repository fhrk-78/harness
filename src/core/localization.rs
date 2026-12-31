//! The app's languages: the locales it offers, which of them are human
//! translations and which are machine translations, and the helpers that
//! pick the language shown by default.
//!
//! The texts live in `locales/` (rust-i18n's formats, bundled and read by
//! NSH: `nsh_core::t!` / `set_locale` / `available_locales`), so nothing
//! here depends on NSH's UI.
//!
//! Adding a language: add its `locales/<tag>.yml` and a row in [`LANGUAGES`]
//! with its [`Translation`] quality. A tag that only exists in `locales/`
//! is still offered (as a machine translation named by its tag) by
//! [`options`].

/// How a language's text was made: by people, or by a machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Translation {
	/// Translated by people.
	Human,
	/// Translated automatically (machine translation).
	Machine,
}

impl Translation {
	/// Every kind, in selector order.
	pub const ALL: &'static [Translation] = &[Translation::Human, Translation::Machine];

	/// The catalog key of the selector section's caption.
	pub fn group_key(self) -> &'static str {
		match self {
			Translation::Human => "settings.language.group_human",
			Translation::Machine => "settings.language.group_machine",
		}
	}

	/// The catalog key of the quality word used in the trigger
	/// (`日本語（人間が翻訳）`).
	pub fn quality_key(self) -> &'static str {
		match self {
			Translation::Human => "settings.language.quality_human",
			Translation::Machine => "settings.language.quality_machine",
		}
	}
}

/// One language the app can show its text in: its tag, the name to show
/// in the selector (the language's own name) and who translated it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Language {
	/// The BCP 47 tag used in `locales/` (`en`, `ja`, `zh-Hant`).
	pub tag: String,
	/// The language's own name (`English`, `日本語`), shown in the selector
	/// whatever language the app shows.
	pub native_name: String,
	/// Whether people or a machine translated it.
	pub translation: Translation,
}

impl Language {
	/// The name to show in the selector list and the trigger.
	pub fn display_name(&self) -> &str {
		&self.native_name
	}
}

/// One row of [`LANGUAGES`]: tag, own name and translation quality.
pub type LanguageDef = (&'static str, &'static str, Translation);

/// The languages the app offers, in selector order. Japanese and English
/// are translated by people; the others are machine translations.
pub const LANGUAGES: &[LanguageDef] = &[
	("ja", "日本語", Translation::Human),
	("en", "English", Translation::Human),
	("zh-Hans", "简体中文", Translation::Machine),
	("zh-Hant", "繁體中文", Translation::Machine),
	("ko", "한국어", Translation::Machine),
	("de", "Deutsch", Translation::Machine),
	("fr", "Français", Translation::Machine),
	("es", "Español", Translation::Machine),
	("pt", "Português", Translation::Machine),
	("ru", "Русский", Translation::Machine),
];

/// The listed language for `tag`, if any.
pub fn language(tag: &str) -> Option<Language> {
	LANGUAGES
		.iter()
		.find(|def| def.0 == tag)
		.map(language_of_def)
}

fn language_of_def(def: &LanguageDef) -> Language {
	Language {
		tag: def.0.to_string(),
		native_name: def.1.to_string(),
		translation: def.2,
	}
}

/// The languages to offer in the selector: every language in [`LANGUAGES`]
/// (a language whose `locales/` file is missing yet shows English, NSH's
/// fallback), plus any tag only `locales/` lists (`available`, NSH's
/// `available_locales()`), as a machine translation named by its tag.
/// Grouped by [`Translation`]; inside a group, the table's order, then the
/// rest.
pub fn options(available: &[String]) -> Vec<Language> {
	let mut languages: Vec<Language> = LANGUAGES.iter().map(language_of_def).collect();
	for tag in available {
		if languages.iter().any(|language| language.tag == *tag) {
			continue;
		}
		languages.push(Language {
			tag: tag.clone(),
			native_name: tag.clone(),
			translation: Translation::Machine,
		});
	}
	// `sort_by_key` is stable, so the order above is kept inside a group.
	languages.sort_by_key(|language| language.translation);
	languages
}

/// The language subtag of a BCP 47 tag, lower case (`ja-JP` -> `ja`).
pub fn language_subtag(tag: &str) -> String {
	tag.split(['-', '_'])
		.next()
		.unwrap_or_default()
		.to_ascii_lowercase()
}

/// The available tag the app matches `tags` (the user's preferred
/// languages, most preferred first) against: the first tag that names an
/// available language, itself or a shorter tag of it, or an available
/// language of the same language. `None` when none matches.
pub fn match_tag<'a>(
	tags: impl IntoIterator<Item = &'a str>,
	available: &[String],
) -> Option<String> {
	for tag in tags {
		let tag = tag.replace('_', "-");
		// Walk `zh-Hans-CN` -> `zh-Hans` -> `zh`.
		let mut candidate = Some(tag.as_str());
		while let Some(current) = candidate {
			if let Some(found) = available
				.iter()
				.find(|available| available.eq_ignore_ascii_case(current))
			{
				return Some(found.clone());
			}
			candidate = current.rfind('-').map(|index| &current[..index]);
		}
		// An available language may be more specific than the tag
		// (`zh-Hans` for `zh`, `zh-Hans` for `zh-CN`): take the first of
		// the same language.
		let language = language_subtag(&tag);
		if let Some(found) = available
			.iter()
			.find(|available| language_subtag(available) == language)
		{
			return Some(found.clone());
		}
	}
	None
}

/// Whether `locale` is a language the selector can offer.
pub fn is_available(locale: &str, available: &[String]) -> bool {
	language(locale).is_some()
		|| available
			.iter()
			.any(|available| available.as_str() == locale)
}

/// The language used when no language is chosen and none of the user's
/// preferred languages is available: English.
pub const DEFAULT_LOCALE: &str = "en";

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn listed_languages_are_unique_and_have_names() {
		let mut tags: Vec<&str> = LANGUAGES.iter().map(|def| def.0).collect();
		tags.sort();
		tags.dedup();
		assert_eq!(tags.len(), LANGUAGES.len());
		for &(tag, name, _) in LANGUAGES {
			assert!(tag.len() >= 2, "{tag}");
			assert!(
				tag.bytes().next().is_some_and(|byte| byte.is_ascii_lowercase()),
				"{tag}"
			);
			assert!(!name.is_empty(), "{tag}");
		}
		// Human translations come first in selector order.
		let machine = LANGUAGES
			.iter()
			.position(|def| def.2 == Translation::Machine)
			.unwrap_or(LANGUAGES.len());
		assert!(
			LANGUAGES[..machine]
				.iter()
				.all(|def| def.2 == Translation::Human)
		);
		assert!(
			LANGUAGES[machine..]
				.iter()
				.all(|def| def.2 == Translation::Machine)
		);
	}

	#[test]
	fn japanese_and_english_are_human_translations() {
		assert_eq!(language("ja").unwrap().translation, Translation::Human);
		assert_eq!(language("en").unwrap().translation, Translation::Human);
		for &(tag, .., translation) in LANGUAGES {
			if tag != "ja" && tag != "en" {
				assert_eq!(translation, Translation::Machine, "{tag}");
			}
		}
		assert!(language("id").is_none());
		assert_eq!(language("ja").unwrap().display_name(), "日本語");
	}

	#[test]
	fn translation_catalog_keys_are_distinct() {
		assert_eq!(
			Translation::Human.group_key(),
			"settings.language.group_human"
		);
		assert_eq!(
			Translation::Machine.group_key(),
			"settings.language.group_machine"
		);
		assert_eq!(
			Translation::Human.quality_key(),
			"settings.language.quality_human"
		);
		assert_eq!(
			Translation::Machine.quality_key(),
			"settings.language.quality_machine"
		);
		assert_eq!(Translation::ALL.len(), 2);
	}

	#[test]
	fn match_tag_prefers_exact_then_shorter_then_same_language() {
		let available: Vec<String> = vec!["en".to_string(), "ja".to_string()];
		assert_eq!(
			match_tag(["ja-JP", "en-US"], &available).as_deref(),
			Some("ja")
		);
		assert_eq!(match_tag(["en-US"], &available).as_deref(), Some("en"));
		assert_eq!(match_tag(["JA_jp"], &available).as_deref(), Some("ja"));
		assert_eq!(match_tag(["fr-FR", "de"], &available), None);
		// Chinese tags pick the first available language of the same language.
		let chinese: Vec<String> = vec![
			"en".to_string(),
			"zh-Hans".to_string(),
			"zh-Hant".to_string(),
		];
		assert_eq!(match_tag(["zh-CN"], &chinese).as_deref(), Some("zh-Hans"));
		assert_eq!(match_tag(["zh-Hant-TW"], &chinese).as_deref(), Some("zh-Hant"));
		assert_eq!(match_tag(["zh"], &chinese).as_deref(), Some("zh-Hans"));
	}

	#[test]
	fn options_lists_every_listed_language_and_adds_unknown_locale_tags_as_machine() {
		let available: Vec<String> = vec!["en".to_string(), "ja".to_string(), "id".to_string()];
		let languages = options(&available);
		// Every listed language is offered even before its translations exist.
		for def in LANGUAGES {
			assert!(
				languages.iter().any(|language| language.tag == def.0),
				"{}",
				def.0
			);
		}
		assert!(languages.iter().any(|l| l.tag == "ja" && l.native_name == "日本語"));
		assert!(!languages.iter().any(|l| l.tag == "ja" && l.native_name == "ja"));
		// A tag only `locales/` lists is added as a machine translation named
		// by its tag.
		let indonesian = languages
			.iter()
			.find(|language| language.tag == "id")
			.expect("id is offered from its translations");
		assert_eq!(indonesian.translation, Translation::Machine);
		assert_eq!(indonesian.native_name, "id");
		assert!(is_available("ja", &available));
		assert!(is_available("id", &available));
		assert!(!is_available("sv", &available));
		// Human translations come before machine translations.
		let machine_at = languages
			.iter()
			.position(|language| language.translation == Translation::Machine)
			.unwrap();
		assert_eq!(machine_at, 2);
		assert!(languages[..machine_at]
			.iter()
			.all(|language| language.translation == Translation::Human));
	}
}
