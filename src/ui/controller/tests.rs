//! Unit tests for the `Controller` (pure helper functions).

use super::*;

#[test]
fn notification_preview_collapses_and_truncates_latest_assistant_text() {
	assert_eq!(notification_preview(&[]), "");
	let messages = vec![
		ProviderMessage::Assistant {
			content: "first response".into(),
			tool_calls: Vec::new(),
		},
		ProviderMessage::Tool {
			call_id: "call-1".into(),
			content: "tool output".into(),
		},
		ProviderMessage::Assistant {
			content: "  latest\n  response  ".into(),
			tool_calls: Vec::new(),
		},
	];
	assert_eq!(notification_preview(&messages), "latest response");

	let long = "あ".repeat(130);
	let preview = notification_preview(&[ProviderMessage::Assistant {
		content: long,
		tool_calls: Vec::new(),
	}]);
	assert_eq!(preview.chars().count(), 121);
	assert!(preview.ends_with('…'));
}

#[test]
fn resolves_context_limit_only_for_enabled_custom_models_with_metadata() {
	let provider = CustomProviderConfig {
		id: "custom-1".into(),
		name: "Custom".into(),
		base_url: "https://custom.test/v1".into(),
		api: custom_provider::CustomProviderApi::OpenAi,
		api_key: String::new(),
		enabled: true,
		models: vec![
			custom_provider::ModelMetadata {
				id: "with-context".into(),
				max_context_tokens: Some(128_000),
				pricing: Default::default(),
			},
			custom_provider::ModelMetadata {
				id: "without-context".into(),
				max_context_tokens: None,
				pricing: Default::default(),
			},
		],
		models_fetched_at: None,
	};
	let providers = vec![provider.clone()];
	assert_eq!(
		context_limit_for(&providers, Some("custom:custom-1"), "with-context"),
		Some(128_000)
	);
	assert_eq!(
		context_limit_for(&providers, Some("custom:custom-1"), "without-context"),
		None
	);
	assert_eq!(
		context_limit_for(&providers, Some("custom:custom-1"), "missing"),
		None
	);
	assert_eq!(
		context_limit_for(&providers, Some("custom:custom-1"), ""),
		None
	);
	assert_eq!(
		context_limit_for(&providers, Some("openai"), "gpt-4o"),
		None
	);
	assert_eq!(context_limit_for(&providers, None, "with-context"), None);
	let disabled = vec![CustomProviderConfig {
		enabled: false,
		..provider
	}];
	assert_eq!(
		context_limit_for(&disabled, Some("custom:custom-1"), "with-context"),
		None
	);
}

#[test]
fn parses_ask_user_questions_and_builds_notification_bodies() {
	let arguments = serde_json::json!({ "questions": ["  どのファイル？ ", "", "期限は？"] });
	assert_eq!(
		parse_questions(&arguments),
		vec!["どのファイル？", "期限は？"]
	);
	let singular = serde_json::json!({ "question": "  目的は？ " });
	assert_eq!(parse_questions(&singular), vec!["目的は？"]);
	assert!(parse_questions(&serde_json::json!({ "questions": [] })).is_empty());

	assert_eq!(
		notification_body("会話", "確認".into(), "fallback"),
		"会話: 確認"
	);
	assert_eq!(
		notification_body(session::DEFAULT_TITLE, "確認".into(), "fallback"),
		"確認"
	);
	assert_eq!(
		notification_body(session::DEFAULT_TITLE, String::new(), "質問があります"),
		"質問があります"
	);
	assert_eq!(collapse_preview(" a\n b ", 120), "a b");
}
