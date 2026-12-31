//! Unit tests for the `custom_provider` module.

use super::*;
use std::io::{Read, Write};
use std::net::TcpListener;

#[test]
fn parses_gemini_models_response_with_prefix_and_token_limits() {
	let body = serde_json::json!({
		"models": [
			{
				"name": "models/gemini-2.5-flash",
				"displayName": "Gemini 2.5 Flash",
				"inputTokenLimit": 1048576,
				"outputTokenLimit": 65536
			},
			{
				"name": "models/gemini-2.0-flash",
				"inputTokenLimit": "1000000"
			},
			{
				"name": "models/text-embedding-004",
				"supportedGenerationMethods": ["embedContent"]
			},
			{ "name": "  " },
			{ "name": "models/gemini-2.5-flash", "inputTokenLimit": 1 }
		]
	});
	let models = parse_gemini_models_response(&body).unwrap();
	assert_eq!(models.len(), 2);
	assert_eq!(models[0].id, "gemini-2.5-flash");
	assert_eq!(models[0].max_context_tokens, Some(1_048_576));
	assert!(models[0].pricing.is_empty());
	assert_eq!(models[1].id, "gemini-2.0-flash");
	assert_eq!(models[1].max_context_tokens, Some(1_000_000));
	assert!(parse_gemini_models_response(&serde_json::json!({})).is_err());
}

#[test]
fn defaults_missing_api_to_openai_and_serializes_gemini() {
	let openai: CustomProviderConfig = serde_json::from_value(serde_json::json!({
		"id": "custom-1",
		"name": "Old",
		"base_url": "https://old.test/v1"
	}))
	.unwrap();
	assert_eq!(openai.api, CustomProviderApi::OpenAi);

	let gemini: CustomProviderConfig = serde_json::from_value(serde_json::json!({
		"id": "custom-2",
		"name": "Gemini",
		"base_url": "https://generativelanguage.googleapis.com/v1beta",
		"api": "gemini"
	}))
	.unwrap();
	assert_eq!(gemini.api, CustomProviderApi::Gemini);
	let raw = serde_json::to_value(&gemini).unwrap();
	assert_eq!(raw["api"], serde_json::json!("gemini"));
	let openai_raw = serde_json::to_value(&openai).unwrap();
	assert_eq!(openai_raw["api"], serde_json::json!("openai"));

	let claude: CustomProviderConfig = serde_json::from_value(serde_json::json!({
		"id": "custom-3",
		"name": "Claude",
		"base_url": "https://api.anthropic.com/v1",
		"api": "claude"
	}))
	.unwrap();
	assert_eq!(claude.api, CustomProviderApi::Claude);
	let claude_raw = serde_json::to_value(&claude).unwrap();
	assert_eq!(claude_raw["api"], serde_json::json!("claude"));
}

#[test]
fn detects_the_gemini_api_from_its_host() {
	assert_eq!(
		api_from_base_url("https://generativelanguage.googleapis.com/v1beta"),
		Some(CustomProviderApi::Gemini)
	);
	assert_eq!(
		api_from_base_url("https://GENERATIVELANGUAGE.googleapis.com/v1/"),
		Some(CustomProviderApi::Gemini)
	);
	assert_eq!(
		api_from_base_url("https://api.anthropic.com/v1"),
		Some(CustomProviderApi::Claude)
	);
	assert_eq!(
		api_from_base_url("https://API.ANTHROPIC.COM/v1/"),
		Some(CustomProviderApi::Claude)
	);
	assert_eq!(api_from_base_url("https://api.openai.com/v1"), None);
	assert_eq!(api_from_base_url("not a url"), None);
	assert_eq!(
		gemini_endpoint("https://generativelanguage.googleapis.com/v1beta/"),
		"https://generativelanguage.googleapis.com/v1beta/"
	);
	assert_eq!(
		claude_endpoint("https://api.anthropic.com/v1/"),
		"https://api.anthropic.com/v1/"
	);
}

#[test]
fn fetches_claude_models_with_api_key_and_version_headers() {
	let listener = TcpListener::bind("127.0.0.1:0").unwrap();
	let addr = listener.local_addr().unwrap();
	let server = std::thread::spawn(move || {
		let (mut stream, _) = listener.accept().unwrap();
		let mut request = Vec::new();
		let mut buffer = [0u8; 4096];
		loop {
			let n = stream.read(&mut buffer).unwrap();
			if n == 0 {
				break;
			}
			request.extend_from_slice(&buffer[..n]);
			if String::from_utf8_lossy(&request).contains("\r\n\r\n") {
				break;
			}
		}
		let text = String::from_utf8_lossy(&request).to_string();
		let body = serde_json::json!({
			"data": [
				{
					"id": "claude-sonnet-4-5",
					"display_name": "Claude Sonnet 4.5",
					"max_input_tokens": 200000,
					"max_tokens": 64000
				},
				{
					"id": "claude-haiku-4-5",
					"max_input_tokens": 200000
				}
			],
			"has_more": false,
			"last_id": "claude-haiku-4-5"
		})
		.to_string();
		let response = format!(
			"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
			body.len(),
			body
		);
		stream.write_all(response.as_bytes()).unwrap();
		text
	});
	let models = fetch_models(
		CustomProviderApi::Claude,
		&format!("http://{addr}/v1/"),
		"claude-key",
	)
	.unwrap();
	let request = server.join().unwrap();
	assert!(request.starts_with("GET /v1/models HTTP/1.1"), "{request}");
	let lower = request.to_ascii_lowercase();
	assert!(lower.contains("x-api-key: claude-key"), "{request}");
	assert!(lower.contains("anthropic-version: 2023-06-01"), "{request}");
	assert!(!lower.contains("authorization:"), "{request}");
	assert_eq!(models.len(), 2);
	assert_eq!(models[0].id, "claude-sonnet-4-5");
	assert_eq!(models[0].max_context_tokens, Some(200_000));
	assert_eq!(models[1].id, "claude-haiku-4-5");
	assert_eq!(models[1].max_context_tokens, Some(200_000));
}

#[test]
fn follows_claude_models_pagination() {
	let listener = TcpListener::bind("127.0.0.1:0").unwrap();
	let addr = listener.local_addr().unwrap();
	let server = std::thread::spawn(move || {
		let mut requests = Vec::new();
		for page in 0..2 {
			let (mut stream, _) = listener.accept().unwrap();
			let mut request = Vec::new();
			let mut buffer = [0u8; 4096];
			loop {
				let n = stream.read(&mut buffer).unwrap();
				if n == 0 {
					break;
				}
				request.extend_from_slice(&buffer[..n]);
				if String::from_utf8_lossy(&request).contains("\r\n\r\n") {
					break;
				}
			}
			requests.push(String::from_utf8_lossy(&request).to_string());
			let (body, has_more, last_id) = if page == 0 {
				(
					serde_json::json!({
						"data": [{ "id": "claude-opus-4-5", "max_input_tokens": 200000 }],
						"has_more": true,
						"last_id": "claude-opus-4-5"
					}),
					true,
					"claude-opus-4-5",
				)
			} else {
				(
					serde_json::json!({
						"data": [{ "id": "claude-sonnet-4-5", "max_input_tokens": 200000 }],
						"has_more": false,
						"last_id": "claude-sonnet-4-5"
					}),
					false,
					"claude-sonnet-4-5",
				)
			};
			let _ = (has_more, last_id);
			let body = body.to_string();
			let response = format!(
				"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
				body.len(),
				body
			);
			stream.write_all(response.as_bytes()).unwrap();
		}
		requests
	});
	let models = fetch_models(
		CustomProviderApi::Claude,
		&format!("http://{addr}/v1/"),
		"claude-key",
	)
	.unwrap();
	let requests = server.join().unwrap();
	assert!(
		requests[0].starts_with("GET /v1/models HTTP/1.1"),
		"{}",
		requests[0]
	);
	assert!(
		requests[1].starts_with("GET /v1/models?after_id=claude-opus-4-5 HTTP/1.1"),
		"{}",
		requests[1]
	);
	assert_eq!(models.len(), 2);
	assert_eq!(models[0].id, "claude-opus-4-5");
	assert_eq!(models[1].id, "claude-sonnet-4-5");
}

#[test]
fn fetches_gemini_models_with_the_goog_api_key_header() {
	let listener = TcpListener::bind("127.0.0.1:0").unwrap();
	let addr = listener.local_addr().unwrap();
	let server = std::thread::spawn(move || {
		let (mut stream, _) = listener.accept().unwrap();
		let mut request = Vec::new();
		let mut buffer = [0u8; 4096];
		loop {
			let n = stream.read(&mut buffer).unwrap();
			if n == 0 {
				break;
			}
			request.extend_from_slice(&buffer[..n]);
			if String::from_utf8_lossy(&request).contains("\r\n\r\n") {
				break;
			}
		}
		let text = String::from_utf8_lossy(&request).to_string();
		let body = serde_json::json!({
			"models": [{ "name": "models/gemini-2.5-pro", "inputTokenLimit": 1048576 }]
		})
		.to_string();
		let response = format!(
			"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
			body.len(),
			body
		);
		stream.write_all(response.as_bytes()).unwrap();
		text
	});
	let models = fetch_models(
		CustomProviderApi::Gemini,
		&format!("http://{addr}/v1beta/"),
		"gem-key",
	)
	.unwrap();
	let request = server.join().unwrap();
	assert!(
		request.starts_with("GET /v1beta/models HTTP/1.1"),
		"{request}"
	);
	let lower = request.to_ascii_lowercase();
	assert!(lower.contains("x-goog-api-key: gem-key"), "{request}");
	assert!(!lower.contains("authorization:"), "{request}");
	assert_eq!(models.len(), 1);
	assert_eq!(models[0].id, "gemini-2.5-pro");
	assert_eq!(models[0].max_context_tokens, Some(1_048_576));
}

#[test]
fn parses_context_and_pricing_variants_from_models() {
	let body = serde_json::json!({
		"data": [
			{
				"id": "model-a",
				"context_length": 128000,
				"pricing": {
					"prompt": "0.000003",
					"completion": 0.000015,
					"input_cache_read": "0.0000003",
					"input_cache_write": "0.000000375"
				}
			},
			{
				"id": "model-b",
				"max_input_tokens": "64000",
				"input_cost_per_token": 0.000001,
				"output_cost_per_token": "0.000004",
				"input_cache_read": 0.0000001,
				"input_cache_write": 0.000000125
			},
			{
				"id": "model-c",
				"context_window": 32000.0,
				"max_model_len": 16000,
				"pricing.prompt": "0",
				"pricing.completion": "1"
			},
			{
				"id": "model-d",
				"max_tokens": 8000,
				"pricing": { "prompt": "-1", "completion": "not-a-number" }
			},
			{
				"name": "model-e",
				"top_provider": { "context_length": 200000 }
			},
			{
				"id": "model-f",
				"limit": { "context": "256000" },
				"cost": {
					"text": {
						"input": {
							"price": "0.0000005",
							"cache": { "read": "0.0000001", "write": 0.000000125 }
						},
						"output": { "price": 0.0000015 }
					}
				}
			},
			{ "id": "  " },
			{ "id": "model-a", "context_length": 999999 }
		]
	});
	let models = parse_models_response(&body).unwrap();
	assert_eq!(models.len(), 6);
	assert_eq!(models[0].id, "model-a");
	assert_eq!(models[0].max_context_tokens, Some(128_000));
	assert_eq!(models[0].pricing.input, Some(0.000003));
	assert_eq!(models[0].pricing.output, Some(0.000015));
	assert_eq!(models[0].pricing.cache_read, Some(0.0000003));
	assert_eq!(models[0].pricing.cache_write, Some(0.000000375));

	assert_eq!(models[1].id, "model-b");
	assert_eq!(models[1].max_context_tokens, Some(64_000));
	assert_eq!(models[1].pricing.input, Some(0.000001));
	assert_eq!(models[1].pricing.output, Some(0.000004));
	assert_eq!(models[1].pricing.cache_read, Some(0.0000001));
	assert_eq!(models[1].pricing.cache_write, Some(0.000000125));

	assert_eq!(models[2].id, "model-c");
	assert_eq!(models[2].max_context_tokens, Some(32_000));
	assert_eq!(models[2].pricing.input, Some(0.0));
	assert_eq!(models[2].pricing.output, Some(1.0));

	assert_eq!(models[3].id, "model-d");
	assert_eq!(models[3].max_context_tokens, Some(8_000));
	assert!(models[3].pricing.is_empty());

	assert_eq!(models[4].id, "model-e");
	assert_eq!(models[4].max_context_tokens, Some(200_000));
	assert!(models[4].pricing.is_empty());

	assert_eq!(models[5].id, "model-f");
	assert_eq!(models[5].max_context_tokens, Some(256_000));
	assert_eq!(models[5].pricing.input, Some(0.0000005));
	assert_eq!(models[5].pricing.output, Some(0.0000015));
	assert_eq!(models[5].pricing.cache_read, Some(0.0000001));
	assert_eq!(models[5].pricing.cache_write, Some(0.000000125));

	// Bare arrays are accepted too.
	let bare = serde_json::json!([{ "id": "only" }]);
	assert_eq!(parse_models_response(&bare).unwrap()[0].id, "only");
	assert!(parse_models_response(&serde_json::json!({})).is_err());
}

#[test]
fn builds_urls_and_normalizes_providers_and_pricing() {
	assert_eq!(
		normalize_base_url(" https://example.test/v1/ "),
		"https://example.test/v1"
	);
	assert_eq!(
		models_url("https://example.test/v1/"),
		"https://example.test/v1/models"
	);
	assert_eq!(
		genai_endpoint("https://example.test/v1"),
		"https://example.test/v1/"
	);
	assert!(validate_base_url(" ").is_err());
	assert!(validate_base_url("ftp://example.test").is_err());
	assert!(validate_base_url("https://exa mple.test").is_err());
	assert!(validate_base_url("http://").is_err());
	assert!(
		validate_base_url("not-a-url")
			.unwrap_err()
			.contains("http:// または https://")
	);
	assert!(validate_base_url("https://example.test/v1?key=1").is_err());
	assert!(validate_base_url("https://example.test/v1#frag").is_err());
	assert!(validate_base_url("https://user:pass@example.test/v1").is_err());
	assert_eq!(
		validate_base_url(" https://example.test ").unwrap(),
		"https://example.test"
	);
	assert_eq!(
		validate_base_url(" http://localhost:11434/v1/ ").unwrap(),
		"http://localhost:11434/v1"
	);
	assert_eq!(provider_key("custom-1"), "custom:custom-1");
	assert_eq!(provider_id_from_key("custom:custom-1"), Some("custom-1"));
	assert_eq!(provider_id_from_key("custom:"), None);
	assert_eq!(provider_id_from_key("openai"), None);

	let providers = normalize_providers(&[
		CustomProviderConfig {
			id: " 1 ".into(),
			name: " Alpha ".into(),
			base_url: " https://a.test/v1/ ".into(),
			api: CustomProviderApi::Gemini,
			api_key: " key ".into(),
			enabled: true,
			models: vec![
				ModelMetadata {
					id: " m1 ".into(),
					max_context_tokens: Some(0),
					pricing: ModelPricing {
						input: Some(-1.0),
						output: Some(0.5),
						cache_read: Some(f64::NAN),
						cache_write: None,
					},
				},
				ModelMetadata {
					id: "m1".into(),
					max_context_tokens: Some(100),
					pricing: ModelPricing::default(),
				},
				ModelMetadata {
					id: " ".into(),
					max_context_tokens: None,
					pricing: ModelPricing::default(),
				},
			],
			models_fetched_at: Some(42),
		},
		CustomProviderConfig {
			id: "2".into(),
			name: "ALPHA".into(),
			base_url: "https://b.test".into(),
			api: CustomProviderApi::OpenAi,
			api_key: String::new(),
			enabled: false,
			models: Vec::new(),
			models_fetched_at: None,
		},
		CustomProviderConfig {
			id: "3".into(),
			name: "Beta".into(),
			base_url: "https://c.test/v1".into(),
			api: CustomProviderApi::OpenAi,
			api_key: String::new(),
			enabled: false,
			models: Vec::new(),
			models_fetched_at: None,
		},
	]);
	assert_eq!(providers.len(), 2);
	assert_eq!(providers[0].id, "1");
	assert_eq!(providers[0].name, "Alpha");
	assert_eq!(providers[0].base_url, "https://a.test/v1");
	assert_eq!(providers[0].api_key, "key");
	assert_eq!(providers[0].models.len(), 1);
	assert_eq!(providers[0].models[0].id, "m1");
	assert_eq!(providers[0].models[0].max_context_tokens, None);
	assert_eq!(providers[0].models[0].pricing.input, None);
	assert_eq!(providers[0].models[0].pricing.output, Some(0.5));
	assert_eq!(providers[0].models[0].pricing.cache_read, None);
	assert_eq!(providers[1].id, "3");
	assert_eq!(providers[1].name, "Beta");
}

#[test]
fn templates_match_the_supported_catalog() {
	assert_eq!(
		ProviderTemplateCategory::ALL
			.iter()
			.map(|category| (category.key(), category.label_key()))
			.collect::<Vec<_>>(),
		vec![
			("cloud", "enum.template_category_cloud"),
			("gateway", "enum.template_category_gateway"),
			("local", "enum.template_category_local"),
		]
	);
	assert_eq!(TEMPLATES.len(), 14);
	let expected = [
		(
			ProviderTemplateCategory::Cloud,
			"OpenAI",
			"https://api.openai.com/v1",
			CustomProviderApi::OpenAi,
		),
		(
			ProviderTemplateCategory::Cloud,
			"Gemini",
			"https://generativelanguage.googleapis.com/v1beta",
			CustomProviderApi::Gemini,
		),
		(
			ProviderTemplateCategory::Cloud,
			"Claude",
			"https://api.anthropic.com/v1",
			CustomProviderApi::Claude,
		),
		(
			ProviderTemplateCategory::Cloud,
			"DeepSeek",
			"https://api.deepseek.com",
			CustomProviderApi::OpenAi,
		),
		(
			ProviderTemplateCategory::Cloud,
			"xAI",
			"https://api.x.ai/v1",
			CustomProviderApi::OpenAi,
		),
		(
			ProviderTemplateCategory::Cloud,
			"Groq",
			"https://api.groq.com/openai/v1",
			CustomProviderApi::OpenAi,
		),
		(
			ProviderTemplateCategory::Cloud,
			"Qwen",
			"https://dashscope-intl.aliyuncs.com/compatible-mode/v1",
			CustomProviderApi::OpenAi,
		),
		(
			ProviderTemplateCategory::Gateway,
			"OpenCode",
			"https://opencode.ai/inference/openai/v1",
			CustomProviderApi::OpenAi,
		),
		(
			ProviderTemplateCategory::Gateway,
			"OpenCode Go",
			"https://opencode.ai/inference/go/v1",
			CustomProviderApi::OpenAi,
		),
		(
			ProviderTemplateCategory::Gateway,
			"OpenRouter",
			"https://openrouter.ai/api/v1",
			CustomProviderApi::OpenAi,
		),
		(
			ProviderTemplateCategory::Gateway,
			"Vercel AI Gateway",
			"https://ai-gateway.vercel.sh/v1",
			CustomProviderApi::OpenAi,
		),
		(
			ProviderTemplateCategory::Gateway,
			"Inworld AI",
			"https://api.inworld.ai/v1",
			CustomProviderApi::OpenAi,
		),
		(
			ProviderTemplateCategory::Local,
			"Ollama",
			"http://localhost:11434/v1",
			CustomProviderApi::OpenAi,
		),
		(
			ProviderTemplateCategory::Local,
			"Niko1221/Strata",
			"http://127.0.0.1:47831/v1",
			CustomProviderApi::OpenAi,
		),
	];
	for (template, (category, name, base_url, api)) in TEMPLATES.iter().zip(expected) {
		assert_eq!(template.category, category);
		assert_eq!(template.name, name);
		assert_eq!(template.base_url, base_url);
		assert_eq!(template.api, api);
		assert!(validate_base_url(template.base_url).is_ok());
		assert!(template.test_id().starts_with("custom-provider-template-"));
	}
	assert_eq!(
		TEMPLATES
			.iter()
			.filter(|template| template.category == ProviderTemplateCategory::Cloud)
			.count(),
		7
	);
	assert_eq!(
		TEMPLATES
			.iter()
			.filter(|template| template.category == ProviderTemplateCategory::Gateway)
			.count(),
		5
	);
	assert_eq!(
		TEMPLATES
			.iter()
			.filter(|template| template.category == ProviderTemplateCategory::Local)
			.count(),
		2
	);
}

#[test]
fn formats_model_metadata_for_cards() {
	let models = mock_models();
	assert_eq!(
		format_context(&models[0]),
		"最大コンテキスト: 128k トークン"
	);
	assert_eq!(format_context(&models[1]), "最大コンテキスト: 32k トークン");
	assert_eq!(
		format_pricing(&models[0].pricing),
		"料金（1Mトークン）: 入力 $1 / 出力 $2 / キャッシュ読取 $0.1 / キャッシュ書込 $0.125"
	);
	assert_eq!(
		format_pricing(&models[1].pricing),
		"料金（1Mトークン）: 入力 $0.5 / 出力 $1.5"
	);
	assert_eq!(format_pricing(&ModelPricing::default()), "料金: 未取得");
	assert_eq!(
		format_context(&ModelMetadata {
			id: "x".into(),
			max_context_tokens: None,
			pricing: ModelPricing::default(),
		}),
		"最大コンテキスト: 未取得"
	);
}

#[test]
fn fetches_models_with_bearer_token_from_a_local_server() {
	let listener = TcpListener::bind("127.0.0.1:0").unwrap();
	let addr = listener.local_addr().unwrap();
	let server = std::thread::spawn(move || {
		let (mut stream, _) = listener.accept().unwrap();
		let mut request = Vec::new();
		let mut buffer = [0u8; 4096];
		loop {
			let n = stream.read(&mut buffer).unwrap();
			if n == 0 {
				break;
			}
			request.extend_from_slice(&buffer[..n]);
			let text = String::from_utf8_lossy(&request);
			if text.contains("\r\n\r\n") {
				break;
			}
		}
		let text = String::from_utf8_lossy(&request).to_string();
		let body = serde_json::json!({
			"data": [{
				"id": "served-model",
				"context_length": 64000,
				"pricing": { "prompt": "0.000002", "completion": "0.000008" }
			}]
		})
		.to_string();
		let response = format!(
			"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
			body.len(),
			body
		);
		stream.write_all(response.as_bytes()).unwrap();
		text
	});
	let models = fetch_models(
		CustomProviderApi::OpenAi,
		&format!("http://{addr}/v1/"),
		"secret-token",
	)
	.unwrap();
	let request = server.join().unwrap();
	assert!(request.starts_with("GET /v1/models HTTP/1.1"), "{request}");
	assert!(
		request
			.to_ascii_lowercase()
			.contains("authorization: bearer secret-token"),
		"{request}"
	);
	assert_eq!(models.len(), 1);
	assert_eq!(models[0].id, "served-model");
	assert_eq!(models[0].max_context_tokens, Some(64_000));
	assert_eq!(models[0].pricing.input, Some(0.000002));
	assert_eq!(models[0].pricing.output, Some(0.000008));

	// Without a token no Authorization header is sent; non-2xx is an error.
	let listener = TcpListener::bind("127.0.0.1:0").unwrap();
	let addr = listener.local_addr().unwrap();
	let server = std::thread::spawn(move || {
		let (mut stream, _) = listener.accept().unwrap();
		let mut request = Vec::new();
		let mut buffer = [0u8; 4096];
		loop {
			let n = stream.read(&mut buffer).unwrap();
			if n == 0 {
				break;
			}
			request.extend_from_slice(&buffer[..n]);
			if String::from_utf8_lossy(&request).contains("\r\n\r\n") {
				break;
			}
		}
		let body = "unauthorized";
		let response = format!(
			"HTTP/1.1 401 Unauthorized\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
			body.len(),
			body
		);
		stream.write_all(response.as_bytes()).unwrap();
		String::from_utf8_lossy(&request).to_string()
	});
	let error =
		fetch_models(CustomProviderApi::OpenAi, &format!("http://{addr}/v1"), "").unwrap_err();
	let request = server.join().unwrap();
	assert!(!request.to_ascii_lowercase().contains("authorization:"));
	assert!(error.contains("HTTP 401"), "{error}");
}
