//! User-defined OpenAI-compatible model providers. Each provider has a stable
//! id, display name, base URL, optional API key and the model metadata last
//! fetched from `{base_url}/models` (maximum context and per-token pricing).
//!
//! Nothing here depends on NSH: settings persistence and the UI/controller
//! share these types. Built-in genai providers remain managed separately.

use std::sync::OnceLock;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Prefix for custom provider keys stored in sessions and helper-model
/// selections (`custom:<id>`), keeping them distinct from genai adapter keys.
pub const KEY_PREFIX: &str = "custom:";

/// Upper bound on a `/models` response body read into memory.
const MAX_MODELS_RESPONSE_BYTES: usize = 8 * 1024 * 1024;

/// The pricing fields kept for one model, in cost per token (as returned by
/// `/models`). Missing fields stay `None`.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ModelPricing {
	/// Input/prompt token cost (`pricing.prompt`, `input_cost_per_token`, ...).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub input: Option<f64>,
	/// Output/completion token cost (`pricing.completion`,
	/// `output_cost_per_token`, ...).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub output: Option<f64>,
	/// Cache-read token cost (`pricing.input_cache_read`, ...).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub cache_read: Option<f64>,
	/// Cache-write token cost (`pricing.input_cache_write`, ...).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub cache_write: Option<f64>,
}

impl ModelPricing {
	/// Whether no pricing field was available.
	pub fn is_empty(&self) -> bool {
		self.input.is_none()
			&& self.output.is_none()
			&& self.cache_read.is_none()
			&& self.cache_write.is_none()
	}
}

/// Grouping of the built-in custom provider templates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProviderTemplateCategory {
	/// Hosted model APIs (OpenAI, DeepSeek, ...).
	Cloud,
	/// Multi-provider gateways and inference routers.
	Gateway,
	/// Local inference servers.
	Local,
}

impl ProviderTemplateCategory {
	/// Categories in display order.
	pub const ALL: &'static [ProviderTemplateCategory] = &[
		ProviderTemplateCategory::Cloud,
		ProviderTemplateCategory::Gateway,
		ProviderTemplateCategory::Local,
	];

	/// Stable identifier used in test ids (`cloud`, `gateway`, `local`).
	pub fn key(self) -> &'static str {
		match self {
			ProviderTemplateCategory::Cloud => "cloud",
			ProviderTemplateCategory::Gateway => "gateway",
			ProviderTemplateCategory::Local => "local",
		}
	}

	/// Japanese heading shown above the category's templates.
	pub fn label(self) -> &'static str {
		match self {
			ProviderTemplateCategory::Cloud => "クラウド",
			ProviderTemplateCategory::Gateway => "ゲートウェイ",
			ProviderTemplateCategory::Local => "ローカル",
		}
	}
}

/// One preset for the custom provider add form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProviderTemplate {
	pub category: ProviderTemplateCategory,
	/// Stable slug used in test ids (e.g. `openai`, `opencode-go`).
	pub id: &'static str,
	pub name: &'static str,
	pub base_url: &'static str,
}

impl ProviderTemplate {
	/// The template button's test id (`custom-provider-template-{id}`).
	pub fn test_id(&self) -> String {
		format!("custom-provider-template-{}", self.id)
	}
}

/// Built-in custom provider templates, in the order shown in the UI.
pub const TEMPLATES: &[ProviderTemplate] = &[
	ProviderTemplate {
		category: ProviderTemplateCategory::Cloud,
		id: "openai",
		name: "OpenAI",
		base_url: "https://api.openai.com/v1",
	},
	ProviderTemplate {
		category: ProviderTemplateCategory::Cloud,
		id: "deepseek",
		name: "DeepSeek",
		base_url: "https://api.deepseek.com",
	},
	ProviderTemplate {
		category: ProviderTemplateCategory::Cloud,
		id: "xai",
		name: "xAI",
		base_url: "https://api.x.ai/v1",
	},
	ProviderTemplate {
		category: ProviderTemplateCategory::Cloud,
		id: "groq",
		name: "Groq",
		base_url: "https://api.groq.com/openai/v1",
	},
	ProviderTemplate {
		category: ProviderTemplateCategory::Cloud,
		id: "qwen",
		name: "Qwen",
		base_url: "https://dashscope-intl.aliyuncs.com/compatible-mode/v1",
	},
	ProviderTemplate {
		category: ProviderTemplateCategory::Gateway,
		id: "opencode",
		name: "OpenCode",
		base_url: "https://opencode.ai/inference/openai/v1",
	},
	ProviderTemplate {
		category: ProviderTemplateCategory::Gateway,
		id: "opencode-go",
		name: "OpenCode Go",
		base_url: "https://opencode.ai/inference/go/v1",
	},
	ProviderTemplate {
		category: ProviderTemplateCategory::Gateway,
		id: "openrouter",
		name: "OpenRouter",
		base_url: "https://openrouter.ai/api/v1",
	},
	ProviderTemplate {
		category: ProviderTemplateCategory::Gateway,
		id: "vercel-ai-gateway",
		name: "Vercel AI Gateway",
		base_url: "https://ai-gateway.vercel.sh/v1",
	},
	ProviderTemplate {
		category: ProviderTemplateCategory::Gateway,
		id: "inworld-ai",
		name: "Inworld AI",
		base_url: "https://api.inworld.ai/v1",
	},
	ProviderTemplate {
		category: ProviderTemplateCategory::Local,
		id: "ollama",
		name: "Ollama",
		base_url: "http://localhost:11434/v1",
	},
	ProviderTemplate {
		category: ProviderTemplateCategory::Local,
		id: "niko1221-strata",
		name: "Niko1221/Strata",
		base_url: "http://127.0.0.1:47831/v1",
	},
];

/// One model returned by a custom provider's `/models` endpoint.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ModelMetadata {
	/// The model id sent in chat requests.
	pub id: String,
	/// The maximum context length selected from the provider's metadata keys
	/// (`context_length`, `max_input_tokens`, `context_window`,
	/// `max_model_len`, `max_tokens`).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub max_context_tokens: Option<u64>,
	/// Pricing per token when provided.
	#[serde(default, skip_serializing_if = "ModelPricing::is_empty")]
	pub pricing: ModelPricing,
}

/// One user-registered OpenAI-compatible provider saved in `settings.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CustomProviderConfig {
	/// Stable internal id (`custom-1`, `custom-2`, ...), used in the key
	/// `custom:<id>` stored in sessions and helper-model selections.
	pub id: String,
	/// Unique display name (case-insensitive).
	pub name: String,
	/// Base URL of the OpenAI-compatible API (e.g. `https://host/v1`).
	pub base_url: String,
	/// Optional Bearer token; empty for local endpoints without auth.
	#[serde(default)]
	pub api_key: String,
	/// Whether this provider is enabled for selection and requests.
	#[serde(default = "default_enabled")]
	pub enabled: bool,
	/// Models and metadata cached from the last successful `/models` fetch.
	#[serde(default)]
	pub models: Vec<ModelMetadata>,
	/// When the models were last fetched successfully (milliseconds since
	/// the epoch).
	#[serde(default, skip_serializing_if = "Option::is_none")]
	pub models_fetched_at: Option<u64>,
}

fn default_enabled() -> bool {
	true
}

impl CustomProviderConfig {
	/// The provider key stored in sessions and helper-model choices.
	pub fn key(&self) -> String {
		provider_key(&self.id)
	}
}

/// Builds the key stored for the custom provider `id`.
pub fn provider_key(id: &str) -> String {
	format!("{KEY_PREFIX}{id}")
}

/// The custom provider id inside `key` (`None` for genai keys).
pub fn provider_id_from_key(key: &str) -> Option<&str> {
	let id = key.strip_prefix(KEY_PREFIX)?.trim();
	(!id.is_empty()).then_some(id)
}

/// Trims `raw` and removes trailing slashes from a base URL.
pub fn normalize_base_url(raw: &str) -> String {
	raw.trim().trim_end_matches('/').to_string()
}

/// Validates a base URL typed into the add-provider form.
pub fn validate_base_url(raw: &str) -> Result<String, String> {
	let base = normalize_base_url(raw);
	let invalid = || "ベース URL は http:// または https:// で始まる有効な URL を入力してください。".to_string();
	if base.is_empty() || base.chars().any(char::is_whitespace) {
		return Err(invalid());
	}
	let parsed = reqwest::Url::parse(&base).map_err(|_| invalid())?;
	if !matches!(parsed.scheme(), "http" | "https") || parsed.host_str().is_none() {
		return Err(invalid());
	}
	if parsed.query().is_some() || parsed.fragment().is_some() {
		return Err("ベース URL にクエリやフラグメントは含められません。".into());
	}
	if !parsed.username().is_empty() || parsed.password().is_some() {
		return Err("ベース URL にユーザー名やパスワードは含められません。".into());
	}
	Ok(normalize_base_url(parsed.as_str()))
}

/// The `/models` endpoint URL for a provider base URL.
pub fn models_url(base_url: &str) -> String {
	format!("{}/models", normalize_base_url(base_url))
}

/// The endpoint passed to genai's OpenAI adapter (it expects a trailing
/// slash and appends `chat/completions`).
pub fn genai_endpoint(base_url: &str) -> String {
	format!("{}/", normalize_base_url(base_url))
}

/// Normalizes saved custom providers: trims fields, drops empty ids/names/
/// base URLs, and keeps the first provider for duplicate ids or names
/// (case-insensitive).
pub fn normalize_providers(providers: &[CustomProviderConfig]) -> Vec<CustomProviderConfig> {
	let mut normalized: Vec<CustomProviderConfig> = Vec::new();
	for provider in providers {
		let id = provider.id.trim();
		if id.is_empty()
			|| normalized
				.iter()
				.any(|existing| existing.id.eq_ignore_ascii_case(id))
		{
			continue;
		}
		let name = provider.name.trim();
		if name.is_empty()
			|| normalized
				.iter()
				.any(|existing| existing.name.eq_ignore_ascii_case(name))
		{
			continue;
		}
		let base_url = normalize_base_url(&provider.base_url);
		if base_url.is_empty() {
			continue;
		}
		normalized.push(CustomProviderConfig {
			id: id.to_string(),
			name: name.to_string(),
			base_url,
			api_key: provider.api_key.trim().to_string(),
			enabled: provider.enabled,
			models: normalize_models(&provider.models),
			models_fetched_at: provider.models_fetched_at,
		});
	}
	normalized
}

/// Normalizes cached models: trims ids, drops empty/duplicate ids (keeping
/// the first) and replaces invalid pricing values with `None`.
pub fn normalize_models(models: &[ModelMetadata]) -> Vec<ModelMetadata> {
	let mut normalized: Vec<ModelMetadata> = Vec::new();
	for model in models {
		let id = model.id.trim();
		if id.is_empty() || normalized.iter().any(|existing| existing.id == id) {
			continue;
		}
		let pricing = ModelPricing {
			input: valid_price(model.pricing.input),
			output: valid_price(model.pricing.output),
			cache_read: valid_price(model.pricing.cache_read),
			cache_write: valid_price(model.pricing.cache_write),
		};
		normalized.push(ModelMetadata {
			id: id.to_string(),
			max_context_tokens: model.max_context_tokens.filter(|tokens| *tokens > 0),
			pricing,
		});
	}
	normalized
}

fn valid_price(price: Option<f64>) -> Option<f64> {
	price.filter(|value| value.is_finite() && *value >= 0.0)
}

fn runtime() -> &'static tokio::runtime::Runtime {
	static RUNTIME: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
	RUNTIME.get_or_init(|| {
		tokio::runtime::Builder::new_multi_thread()
			.worker_threads(1)
			.enable_all()
			.build()
			.expect("tokio runtime for custom provider model listing")
	})
}

/// Fetches `{base_url}/models` with an optional Bearer token and parses the
/// model ids, maximum context and pricing. The request times out after 30
/// seconds and the response body is capped; parsing failures and non-2xx
/// responses are returned as errors.
pub fn fetch_models(base_url: &str, api_key: &str) -> Result<Vec<ModelMetadata>, String> {
	let url = models_url(base_url);
	let token = api_key.trim().to_string();
	runtime().block_on(async move {
		let mut request = shared_client()
			.get(&url)
			.header("Accept", "application/json");
		if !token.is_empty() {
			request = request.bearer_auth(token);
		}
		let mut response = request
			.send()
			.await
			.map_err(|error| format!("モデル一覧を取得できません: {error}"))?;
		let status = response.status();
		if !status.is_success() {
			return Err(format!("モデル一覧を取得できません: HTTP {status}"));
		}
		let mut bytes = Vec::new();
		while let Some(chunk) = response
			.chunk()
			.await
			.map_err(|error| format!("モデル一覧を読み込めません: {error}"))?
		{
			if bytes.len().saturating_add(chunk.len()) > MAX_MODELS_RESPONSE_BYTES {
				return Err("モデル一覧のレスポンスが大きすぎます。".into());
			}
			bytes.extend_from_slice(&chunk);
		}
		let body: Value = serde_json::from_slice(&bytes)
			.map_err(|error| format!("モデル一覧の JSON を解析できません: {error}"))?;
		parse_models_response(&body)
	})
}

fn shared_client() -> &'static reqwest::Client {
	static CLIENT: OnceLock<reqwest::Client> = OnceLock::new();
	CLIENT.get_or_init(|| {
		reqwest::Client::builder()
			.timeout(Duration::from_secs(30))
			.build()
			.expect("HTTP client for custom provider model listing")
	})
}

/// Parses an OpenAI-style `/models` response (`{ "data": [...] }` or a bare
/// array). Each model keeps its id, maximum context and pricing.
pub fn parse_models_response(body: &Value) -> Result<Vec<ModelMetadata>, String> {
	let entries = match body {
		Value::Array(entries) => entries.as_slice(),
		Value::Object(map) => map
			.get("data")
			.and_then(Value::as_array)
			.map(Vec::as_slice)
			.ok_or_else(|| "モデル一覧の JSON に data 配列がありません".to_string())?,
		_ => return Err("モデル一覧の JSON 形式が不正です".into()),
	};
	let mut models: Vec<ModelMetadata> = Vec::new();
	for entry in entries {
		let Some(object) = entry.as_object() else {
			continue;
		};
		let Some(id) = string_field(object, &[&["id"], &["name"]]) else {
			continue;
		};
		if models.iter().any(|model| model.id == id) {
			continue;
		}
		let max_context_tokens = first_u64(
			object,
			&[
				&["context_length"],
				&["max_input_tokens"],
				&["context_window"],
				&["max_model_len"],
				&["max_tokens"],
				&["top_provider", "context_length"],
				&["limit", "context"],
			],
		);
		let pricing = ModelPricing {
			input: first_price(
				object,
				&[
					&["pricing", "prompt"],
					&["pricing", "input"],
					&["input_cost_per_token"],
					&["prompt_cost_per_token"],
					&["prompt_token_cost"],
					&["cost", "text", "input", "price"],
				],
			),
			output: first_price(
				object,
				&[
					&["pricing", "completion"],
					&["pricing", "output"],
					&["output_cost_per_token"],
					&["completion_cost_per_token"],
					&["completion_token_cost"],
					&["cost", "text", "output", "price"],
				],
			),
			cache_read: first_price(
				object,
				&[
					&["pricing", "input_cache_read"],
					&["pricing", "cache_read"],
					&["input_cache_read"],
					&["cache_read"],
					&["input_cache_read_cost_per_token"],
					&["cache_read_input_token_cost"],
					&["cache_read_cost_per_token"],
					&["cost", "text", "input", "cache", "read"],
				],
			),
			cache_write: first_price(
				object,
				&[
					&["pricing", "input_cache_write"],
					&["pricing", "cache_write"],
					&["input_cache_write"],
					&["cache_write"],
					&["input_cache_write_cost_per_token"],
					&["cache_creation_input_token_cost"],
					&["cache_write_cost_per_token"],
					&["cost", "text", "input", "cache", "write"],
				],
			),
		};
		models.push(ModelMetadata {
			id,
			max_context_tokens,
			pricing,
		});
	}
	Ok(models)
}

fn navigate<'a>(
	object: &'a serde_json::Map<String, Value>,
	path: &[&str],
) -> Option<&'a Value> {
	let mut current = object.get(path[0])?;
	for key in &path[1..] {
		current = current.as_object()?.get(*key)?;
	}
	Some(current)
}

fn lookup_value<'a>(
	object: &'a serde_json::Map<String, Value>,
	path: &[&str],
) -> Option<&'a Value> {
	navigate(object, path).or_else(|| object.get(&path.join(".")))
}

fn string_field(
	object: &serde_json::Map<String, Value>,
	paths: &[&[&str]],
) -> Option<String> {
	paths.iter().find_map(|path| {
		let text = lookup_value(object, path)?.as_str()?.trim();
		(!text.is_empty()).then(|| text.to_string())
	})
}

fn first_u64(
	object: &serde_json::Map<String, Value>,
	paths: &[&[&str]],
) -> Option<u64> {
	paths
		.iter()
		.find_map(|path| lookup_value(object, path).and_then(parse_u64))
}

fn parse_u64(value: &Value) -> Option<u64> {
	let number = match value {
		Value::Number(number) => number
			.as_u64()
			.or_else(|| number.as_f64().filter(|v| v.is_finite() && *v > 0.0).map(|v| v as u64)),
		Value::String(text) => text.trim().parse::<u64>().ok().or_else(|| {
			text.trim()
				.parse::<f64>()
				.ok()
				.filter(|v| v.is_finite() && *v > 0.0)
				.map(|v| v as u64)
		}),
		_ => None,
	}?;
	(number > 0).then_some(number)
}

fn first_price(
	object: &serde_json::Map<String, Value>,
	paths: &[&[&str]],
) -> Option<f64> {
	paths
		.iter()
		.find_map(|path| lookup_value(object, path).and_then(parse_price))
}

fn parse_price(value: &Value) -> Option<f64> {
	let price = match value {
		Value::Number(number) => number.as_f64()?,
		Value::String(text) => text.trim().parse::<f64>().ok()?,
		_ => return None,
	};
	(price.is_finite() && price >= 0.0).then_some(price)
}

/// Deterministic models used in headless tests (no network calls).
pub fn mock_models() -> Vec<ModelMetadata> {
	vec![
		ModelMetadata {
			id: "custom-model-a".into(),
			max_context_tokens: Some(128_000),
			pricing: ModelPricing {
				input: Some(0.000001),
				output: Some(0.000002),
				cache_read: Some(0.0000001),
				cache_write: Some(0.000000125),
			},
		},
		ModelMetadata {
			id: "custom-model-b".into(),
			max_context_tokens: Some(32_000),
			pricing: ModelPricing {
				input: Some(0.0000005),
				output: Some(0.0000015),
				cache_read: None,
				cache_write: None,
			},
		},
	]
}

/// Human-readable maximum context line for a model card.
pub fn format_context(model: &ModelMetadata) -> String {
	match model.max_context_tokens {
		Some(tokens) => format!(
			"最大コンテキスト: {} トークン",
			crate::context::format_tokens(tokens as usize)
		),
		None => "最大コンテキスト: 未取得".into(),
	}
}

/// Human-readable pricing line for a model card (cost per 1M tokens).
pub fn format_pricing(pricing: &ModelPricing) -> String {
	let mut parts = Vec::new();
	for (label, value) in [
		("入力", pricing.input),
		("出力", pricing.output),
		("キャッシュ読取", pricing.cache_read),
		("キャッシュ書込", pricing.cache_write),
	] {
		if let Some(value) = value {
			parts.push(format!("{label} {}", format_per_million(value)));
		}
	}
	if parts.is_empty() {
		"料金: 未取得".into()
	} else {
		format!("料金（1Mトークン）: {}", parts.join(" / "))
	}
}

fn format_per_million(cost_per_token: f64) -> String {
	let amount = cost_per_token * 1_000_000.0;
	if amount == 0.0 {
		return "$0".into();
	}
	let text = format!("{amount:.4}");
	let trimmed = text.trim_end_matches('0').trim_end_matches('.');
	format!("${trimmed}")
}

#[cfg(test)]
mod tests {
	use super::*;
	use std::io::{Read, Write};
	use std::net::TcpListener;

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
		assert_eq!(
			parse_models_response(&bare).unwrap()[0].id,
			"only"
		);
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
		assert!(validate_base_url("not-a-url").unwrap_err().contains("http:// または https://"));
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
				api_key: String::new(),
				enabled: false,
				models: Vec::new(),
				models_fetched_at: None,
			},
			CustomProviderConfig {
				id: "3".into(),
				name: "Beta".into(),
				base_url: "https://c.test/v1".into(),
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
				.map(|category| (category.key(), category.label()))
				.collect::<Vec<_>>(),
			vec![
				("cloud", "クラウド"),
				("gateway", "ゲートウェイ"),
				("local", "ローカル"),
			]
		);
		assert_eq!(TEMPLATES.len(), 12);
		let expected = [
			(ProviderTemplateCategory::Cloud, "OpenAI", "https://api.openai.com/v1"),
			(ProviderTemplateCategory::Cloud, "DeepSeek", "https://api.deepseek.com"),
			(ProviderTemplateCategory::Cloud, "xAI", "https://api.x.ai/v1"),
			(ProviderTemplateCategory::Cloud, "Groq", "https://api.groq.com/openai/v1"),
			(
				ProviderTemplateCategory::Cloud,
				"Qwen",
				"https://dashscope-intl.aliyuncs.com/compatible-mode/v1",
			),
			(
				ProviderTemplateCategory::Gateway,
				"OpenCode",
				"https://opencode.ai/inference/openai/v1",
			),
			(
				ProviderTemplateCategory::Gateway,
				"OpenCode Go",
				"https://opencode.ai/inference/go/v1",
			),
			(
				ProviderTemplateCategory::Gateway,
				"OpenRouter",
				"https://openrouter.ai/api/v1",
			),
			(
				ProviderTemplateCategory::Gateway,
				"Vercel AI Gateway",
				"https://ai-gateway.vercel.sh/v1",
			),
			(
				ProviderTemplateCategory::Gateway,
				"Inworld AI",
				"https://api.inworld.ai/v1",
			),
			(
				ProviderTemplateCategory::Local,
				"Ollama",
				"http://localhost:11434/v1",
			),
			(
				ProviderTemplateCategory::Local,
				"Niko1221/Strata",
				"http://127.0.0.1:47831/v1",
			),
		];
		for (template, (category, name, base_url)) in TEMPLATES.iter().zip(expected) {
			assert_eq!(template.category, category);
			assert_eq!(template.name, name);
			assert_eq!(template.base_url, base_url);
			assert!(validate_base_url(template.base_url).is_ok());
			assert!(template.test_id().starts_with("custom-provider-template-"));
		}
		assert_eq!(
			TEMPLATES
				.iter()
				.filter(|template| template.category == ProviderTemplateCategory::Cloud)
				.count(),
			5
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
		assert_eq!(format_context(&models[0]), "最大コンテキスト: 128k トークン");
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
		let models = fetch_models(&format!("http://{addr}/v1/"), "secret-token").unwrap();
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
		let error = fetch_models(&format!("http://{addr}/v1"), "").unwrap_err();
		let request = server.join().unwrap();
		assert!(!request.to_ascii_lowercase().contains("authorization:"));
		assert!(error.contains("HTTP 401"), "{error}");
	}
}
