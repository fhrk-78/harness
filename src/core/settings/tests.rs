//! Unit tests for the `settings` module.

use super::*;

fn temp_dir(name: &str) -> PathBuf {
	std::env::temp_dir().join(format!(
		"harness-settings-{name}-{}-{}",
		std::process::id(),
		std::time::SystemTime::now()
			.duration_since(std::time::UNIX_EPOCH)
			.unwrap()
			.as_nanos()
	))
}

#[test]
fn round_trips_helper_models_and_falls_back_on_invalid_files() {
	let dir = temp_dir("roundtrip");
	assert_eq!(load(&dir), AppSettings::default());

	let mut api_keys = BTreeMap::new();
	api_keys.insert(" OpenAI ".into(), " sk-test ".into());
	api_keys.insert("empty".into(), "   ".into());
	let mut provider_enabled = BTreeMap::new();
	provider_enabled.insert("Groq".into(), false);
	let settings = AppSettings {
		schema_version: SCHEMA_VERSION,
		title_model: Some(ModelChoice {
			provider: " Local ".into(),
			model: " mini-title ".into(),
		}),
		judge_model: Some(ModelChoice {
			provider: " Judge ".into(),
			model: " mini-judge ".into(),
		}),
		auto_compact: false,
		notify_response: true,
		send_key: SendKey::CtrlEnter,
		theme_mode: ThemeMode::Dark,
		ui_font_family: Some(" Inter, 'Noto Sans JP', sans-serif ".into()),
		ui_font_size: Some(15.0),
		code_font_family: Some(" 'JetBrains Mono', monospace ".into()),
		code_font_size: Some(12.5),
		language: Some(" ja ".into()),
		provider_api_keys: api_keys,
		provider_enabled,
		disabled_skills: vec![
			" hide-skill ".into(),
			"alpha".into(),
			"alpha".into(),
			"".into(),
		],
		mcp_servers: vec![
			McpServerConfig {
				name: " files ".into(),
				enabled: true,
				purpose: Some(" Search ".into()),
				transport: McpTransport::Stdio {
					command: " npx ".into(),
					args: vec![" -y ".into(), "".into()],
					env: BTreeMap::from([
						(" API_KEY ".into(), " secret ".into()),
						("   ".into(), "ignored".into()),
					]),
				},
			},
			McpServerConfig {
				name: "remote".into(),
				enabled: true,
				purpose: Some("   ".into()),
				transport: McpTransport::Http {
					url: " https://example.test/mcp ".into(),
					headers: BTreeMap::from([(" Authorization ".into(), " Bearer token ".into())]),
				},
			},
			McpServerConfig {
				name: "FILES".into(),
				enabled: false,
				purpose: Some("search".into()),
				transport: McpTransport::Http {
					url: "https://duplicate.test".into(),
					headers: BTreeMap::new(),
				},
			},
			McpServerConfig::stdio("", "npx", Vec::new()),
			McpServerConfig::stdio("empty-command", "   ", Vec::new()),
		],
		custom_providers: vec![
			CustomProviderConfig {
				id: " custom-1 ".into(),
				name: " My Gateway ".into(),
				base_url: " https://gateway.test/v1/ ".into(),
				api: custom_provider::CustomProviderApi::Gemini,
				api_key: " sk-custom ".into(),
				enabled: true,
				models: vec![custom_provider::ModelMetadata {
					id: " model-a ".into(),
					max_context_tokens: Some(128_000),
					pricing: custom_provider::ModelPricing {
						input: Some(0.000001),
						output: Some(0.000002),
						cache_read: Some(0.0000001),
						cache_write: Some(0.0000002),
					},
				}],
				models_fetched_at: Some(99),
			},
			CustomProviderConfig {
				id: "custom-2".into(),
				name: "MY GATEWAY".into(),
				base_url: "https://duplicate.test/v1".into(),
				api: custom_provider::CustomProviderApi::OpenAi,
				api_key: String::new(),
				enabled: true,
				models: Vec::new(),
				models_fetched_at: None,
			},
		],
	};
	save(&dir, &settings).unwrap();
	assert!(path(&dir).ends_with("settings.json"));
	let raw = std::fs::read_to_string(path(&dir)).unwrap();
	assert!(raw.contains("\"for\": \"search\""), "{raw}");
	assert!(!raw.contains("\"purpose\""), "{raw}");
	assert!(raw.contains("\"custom_providers\""), "{raw}");
	assert!(raw.contains("\"api\": \"gemini\""), "{raw}");
	assert!(raw.contains("\"max_context_tokens\": 128000"), "{raw}");
	assert!(raw.contains("\"input\": 1e-6"), "{raw}");
	let mut expected_api_keys = BTreeMap::new();
	expected_api_keys.insert("openai".to_string(), "sk-test".to_string());
	let mut expected_provider_enabled = BTreeMap::new();
	expected_provider_enabled.insert("groq".to_string(), false);
	assert_eq!(
		load(&dir),
		AppSettings {
			schema_version: SCHEMA_VERSION,
			title_model: Some(ModelChoice {
				provider: "Local".into(),
				model: "mini-title".into(),
			}),
			judge_model: Some(ModelChoice {
				provider: "Judge".into(),
				model: "mini-judge".into(),
			}),
			auto_compact: false,
			notify_response: true,
			send_key: SendKey::CtrlEnter,
			theme_mode: ThemeMode::Dark,
			ui_font_family: Some("Inter, 'Noto Sans JP', sans-serif".into()),
			ui_font_size: Some(15.0),
			code_font_family: Some("'JetBrains Mono', monospace".into()),
			code_font_size: Some(12.5),
			language: Some("ja".into()),
			provider_api_keys: expected_api_keys,
			provider_enabled: expected_provider_enabled,
			disabled_skills: vec!["alpha".into(), "hide-skill".into()],
			mcp_servers: vec![
				McpServerConfig {
					name: "files".into(),
					enabled: true,
					purpose: Some("search".into()),
					transport: McpTransport::Stdio {
						command: "npx".into(),
						args: vec!["-y".into()],
						env: BTreeMap::from([("API_KEY".into(), "secret".into())]),
					},
				},
				McpServerConfig {
					name: "remote".into(),
					enabled: true,
					purpose: None,
					transport: McpTransport::Http {
						url: "https://example.test/mcp".into(),
						headers: BTreeMap::from([("Authorization".into(), "Bearer token".into(),)]),
					},
				},
			],
			custom_providers: vec![CustomProviderConfig {
				id: "custom-1".into(),
				name: "My Gateway".into(),
				base_url: "https://gateway.test/v1".into(),
				api: custom_provider::CustomProviderApi::Gemini,
				api_key: "sk-custom".into(),
				enabled: true,
				models: vec![custom_provider::ModelMetadata {
					id: "model-a".into(),
					max_context_tokens: Some(128_000),
					pricing: custom_provider::ModelPricing {
						input: Some(0.000001),
						output: Some(0.000002),
						cache_read: Some(0.0000001),
						cache_write: Some(0.0000002),
					},
				}],
				models_fetched_at: Some(99),
			}],
		}
	);

	// Older files without `auto_compact`/`send_key`/`theme_mode`/provider
	// maps default to on, Enter-to-send, system appearance and empty maps.
	std::fs::write(
		path(&dir),
		r#"{"title_model":{"provider":"p","model":"m"}}"#,
	)
	.unwrap();
	let loaded = load(&dir);
	assert_eq!(
		loaded.title_model,
		Some(ModelChoice {
			provider: "p".into(),
			model: "m".into(),
		})
	);
	assert!(loaded.auto_compact);
	assert!(!loaded.notify_response);
	assert_eq!(loaded.send_key, SendKey::Enter);
	assert_eq!(loaded.theme_mode, ThemeMode::System);
	assert_eq!(loaded.ui_font_family, None);
	assert_eq!(loaded.ui_font_size, None);
	assert_eq!(loaded.code_font_family, None);
	assert_eq!(loaded.code_font_size, None);
	assert_eq!(loaded.language, None);
	assert!(loaded.provider_api_keys.is_empty());
	assert!(loaded.provider_enabled.is_empty());
	assert!(loaded.disabled_skills.is_empty());
	assert!(loaded.mcp_servers.is_empty());
	assert!(loaded.custom_providers.is_empty());

	assert_eq!(ThemeMode::default(), ThemeMode::System);
	assert_eq!(ThemeMode::ALL.len(), 3);
	for mode in ThemeMode::ALL {
		assert_eq!(ThemeMode::from_key(mode.key()), Some(*mode));
	}
	assert_eq!(ThemeMode::from_key("unknown"), None);
	assert_eq!(
		serde_json::to_string(&ThemeMode::Light).unwrap(),
		"\"light\""
	);
	assert_eq!(
		serde_json::from_str::<ThemeMode>("\"dark\"").unwrap(),
		ThemeMode::Dark
	);

	assert_eq!(SendKey::default(), SendKey::Enter);
	assert_eq!(SendKey::ALL.len(), 2);
	for key in SendKey::ALL {
		assert_eq!(SendKey::from_key(key.key()), Some(*key));
	}
	assert_eq!(SendKey::from_key("unknown"), None);
	assert_eq!(
		serde_json::from_str::<SendKey>("\"ctrl-enter\"").unwrap(),
		SendKey::CtrlEnter
	);
	assert_eq!(
		serde_json::to_string(&SendKey::CtrlEnter).unwrap(),
		"\"ctrl-enter\""
	);

	// The TUI cannot reliably distinguish Ctrl+Enter, so it always sends
	// with Enter and disables the Ctrl+Enter option.
	assert!(SendKey::Enter.available_in_terminal());
	assert!(!SendKey::CtrlEnter.available_in_terminal());
	assert_eq!(SendKey::CtrlEnter.effective(true), SendKey::Enter);
	assert_eq!(SendKey::CtrlEnter.effective(false), SendKey::CtrlEnter);
	assert_eq!(SendKey::Enter.effective(false), SendKey::Enter);

	std::fs::write(path(&dir), "not json").unwrap();
	assert_eq!(load(&dir), AppSettings::default());
	assert!(dir.join("settings.json.corrupt").is_file());
	std::fs::write(
		path(&dir),
		r#"{"title_model":{"provider":" ","model":"m"},"judge_model":{"provider":"p","model":""}}"#,
	)
	.unwrap();
	assert_eq!(load(&dir), AppSettings::default());
	// Old files with a manual context limit are ignored gracefully.
	std::fs::write(path(&dir), r#"{"context_limit_tokens":0}"#).unwrap();
	assert_eq!(load(&dir), AppSettings::default());
	let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn normalizes_font_settings() {
	let dir = temp_dir("fonts");
	std::fs::create_dir_all(&dir).unwrap();
	std::fs::write(
		path(&dir),
		r#"{
			"ui_font_family": "   ",
			"ui_font_size": 2.0,
			"code_font_family": "  'JetBrains Mono', monospace  ",
			"code_font_size": 99.0
		}"#,
	)
	.unwrap();
	let loaded = load(&dir);
	assert_eq!(loaded.ui_font_family, None);
	assert_eq!(loaded.ui_font_size, None);
	assert_eq!(
		loaded.code_font_family.as_deref(),
		Some("'JetBrains Mono', monospace")
	);
	assert_eq!(loaded.code_font_size, None);

	// The settings UI and `settings.json` share the accepted range.
	assert_eq!(
		normalize_font_size(Some(MIN_FONT_SIZE_PT)),
		Some(MIN_FONT_SIZE_PT)
	);
	assert_eq!(
		normalize_font_size(Some(MAX_FONT_SIZE_PT)),
		Some(MAX_FONT_SIZE_PT)
	);
	assert_eq!(normalize_font_size(Some(f32::NAN)), None);
	assert_eq!(normalize_font_size(Some(f32::INFINITY)), None);
	let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn normalizes_language_setting() {
	assert_eq!(normalize_language(None), None);
	assert_eq!(normalize_language(Some("   ")), None);
	assert_eq!(normalize_language(Some(" ja ")), Some("ja".into()));
	let dir = temp_dir("language");
	std::fs::create_dir_all(&dir).unwrap();
	std::fs::write(path(&dir), r#"{"language":"  ja-JP  "}"#).unwrap();
	assert_eq!(load(&dir).language.as_deref(), Some("ja-JP"));
	// Older files without `language` follow the user's languages.
	std::fs::write(path(&dir), r#"{"title_model":null}"#).unwrap();
	assert_eq!(load(&dir).language, None);
	let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn legacy_mcp_transports_default_to_empty_env_and_headers() {
	let dir = temp_dir("mcp-legacy");
	std::fs::create_dir_all(&dir).unwrap();
	std::fs::write(
		path(&dir),
		r#"{
			"mcp_servers": [
				{"name": "s", "transport": {"type": "stdio", "command": "npx", "args": ["-y"]}},
				{"name": "h", "transport": {"type": "http", "url": "https://example.test/mcp"}}
			]
		}"#,
	)
	.unwrap();
	let loaded = load(&dir);
	assert_eq!(loaded.mcp_servers.len(), 2);
	assert_eq!(
		loaded.mcp_servers[0].transport,
		McpTransport::Stdio {
			command: "npx".into(),
			args: vec!["-y".into()],
			env: BTreeMap::new(),
		}
	);
	assert_eq!(loaded.mcp_servers[0].purpose, None);
	assert_eq!(loaded.mcp_servers[1].purpose, None);
	assert!(
		matches!(&loaded.mcp_servers[1].transport, McpTransport::Http { url, headers } if url == "https://example.test/mcp" && headers.is_empty())
	);
	assert_eq!(
		McpServerConfig::http("h", " https://example.test/mcp ").transport,
		loaded.mcp_servers[1].transport
	);
	let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn round_trips_and_rejects_onboarding_entries() {
	// Missing or unreadable entries mean: show the onboarding screen.
	assert!(parse_onboarding(None).is_none());
	assert!(parse_onboarding(Some("not json")).is_none());
	assert!(parse_onboarding(Some("{}")).is_none());

	let choices = OnboardingSettings {
		schema_version: SCHEMA_VERSION,
		theme_mode: ThemeMode::Dark,
		send_key: SendKey::CtrlEnter,
		notify_response: true,
	};
	let raw = onboarding_to_json(&choices);
	let parsed = parse_onboarding(Some(&raw)).unwrap();
	assert_eq!(parsed.theme_mode, ThemeMode::Dark);
	assert_eq!(parsed.send_key, SendKey::CtrlEnter);
	assert!(parsed.notify_response);

	// The stored choices put theme, send key and notifications into settings.
	let settings = AppSettings::default().with_onboarding(&parsed);
	assert_eq!(settings.theme_mode, ThemeMode::Dark);
	assert_eq!(settings.send_key, SendKey::CtrlEnter);
	assert!(settings.notify_response);

	// Defaults round-trip too (system theme, Enter to send, notifications off).
	let defaults = parse_onboarding(Some(&onboarding_to_json(&OnboardingSettings::default()))).unwrap();
	assert_eq!(defaults.theme_mode, ThemeMode::System);
	assert_eq!(defaults.send_key, SendKey::Enter);
	assert!(!defaults.notify_response);
}
