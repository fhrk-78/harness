//! User-defined model providers. Each provider has a stable id, display name,
//! base URL, optional API key, the API shape it speaks (OpenAI-compatible,
//! Gemini or Claude) and the model metadata last fetched from `/models`
//! (maximum context and per-token pricing).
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

/// Which API shape a custom provider speaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CustomProviderApi {
	/// OpenAI-compatible API (`{base_url}/models`, `{base_url}/chat/completions`).
	#[default]
	OpenAi,
	/// Native Google Gemini API (`{base_url}/models`, `:generateContent`).
	Gemini,
	/// Anthropic Claude Messages API (`{base_url}/models`,
	/// `{base_url}/messages`).
	Claude,
}

impl CustomProviderApi {
	/// Every API shape, in the order offered in the add-form dropdown.
	pub const ALL: &'static [CustomProviderApi] = &[
		CustomProviderApi::OpenAi,
		CustomProviderApi::Gemini,
		CustomProviderApi::Claude,
	];

	/// Stable identifier stored in `settings.json` and used as the
	/// dropdown value (`openai`, `gemini`, `claude`).
	pub fn key(self) -> &'static str {
		match self {
			CustomProviderApi::OpenAi => "openai",
			CustomProviderApi::Gemini => "gemini",
			CustomProviderApi::Claude => "claude",
		}
	}

	/// Parses a dropdown value back into an API shape.
	pub fn from_key(key: &str) -> Option<Self> {
		match key.trim() {
			"openai" => Some(CustomProviderApi::OpenAi),
			"gemini" => Some(CustomProviderApi::Gemini),
			"claude" => Some(CustomProviderApi::Claude),
			_ => None,
		}
	}

	/// Display label key (`locales/`) for provider cards and the add-form
	/// dropdown.
	pub fn label_key(self) -> &'static str {
		match self {
			CustomProviderApi::OpenAi => "custom_providers.api_openai",
			CustomProviderApi::Gemini => "custom_providers.api_gemini",
			CustomProviderApi::Claude => "custom_providers.api_claude",
		}
	}
}

/// Upper bound on a `/models` response body read into memory.
const MAX_MODELS_RESPONSE_BYTES: usize = 8 * 1024 * 1024;

/// The `anthropic-version` header value the Claude Messages API requires
/// (matches genai's Anthropic adapter).
const ANTHROPIC_VERSION: &str = "2023-06-01";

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

	/// The catalog key (`locales/`) of the heading shown above the
	/// category's templates.
	pub fn label_key(self) -> &'static str {
		match self {
			ProviderTemplateCategory::Cloud => "enum.template_category_cloud",
			ProviderTemplateCategory::Gateway => "enum.template_category_gateway",
			ProviderTemplateCategory::Local => "enum.template_category_local",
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
	/// API shape the provider speaks (`OpenAi` for OpenAI-compatible
	/// gateways, `Gemini` for the native Gemini API, `Claude` for the
	/// Anthropic Messages API).
	pub api: CustomProviderApi,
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
		api: CustomProviderApi::OpenAi,
	},
	ProviderTemplate {
		category: ProviderTemplateCategory::Cloud,
		id: "gemini",
		name: "Gemini",
		base_url: "https://generativelanguage.googleapis.com/v1beta",
		api: CustomProviderApi::Gemini,
	},
	ProviderTemplate {
		category: ProviderTemplateCategory::Cloud,
		id: "claude",
		name: "Claude",
		base_url: "https://api.anthropic.com/v1",
		api: CustomProviderApi::Claude,
	},
	ProviderTemplate {
		category: ProviderTemplateCategory::Cloud,
		id: "deepseek",
		name: "DeepSeek",
		base_url: "https://api.deepseek.com",
		api: CustomProviderApi::OpenAi,
	},
	ProviderTemplate {
		category: ProviderTemplateCategory::Cloud,
		id: "xai",
		name: "xAI",
		base_url: "https://api.x.ai/v1",
		api: CustomProviderApi::OpenAi,
	},
	ProviderTemplate {
		category: ProviderTemplateCategory::Cloud,
		id: "groq",
		name: "Groq",
		base_url: "https://api.groq.com/openai/v1",
		api: CustomProviderApi::OpenAi,
	},
	ProviderTemplate {
		category: ProviderTemplateCategory::Cloud,
		id: "qwen",
		name: "Qwen",
		base_url: "https://dashscope-intl.aliyuncs.com/compatible-mode/v1",
		api: CustomProviderApi::OpenAi,
	},
	ProviderTemplate {
		category: ProviderTemplateCategory::Gateway,
		id: "opencode",
		name: "OpenCode",
		base_url: "https://opencode.ai/inference/openai/v1",
		api: CustomProviderApi::OpenAi,
	},
	ProviderTemplate {
		category: ProviderTemplateCategory::Gateway,
		id: "opencode-go",
		name: "OpenCode Go",
		base_url: "https://opencode.ai/inference/go/v1",
		api: CustomProviderApi::OpenAi,
	},
	ProviderTemplate {
		category: ProviderTemplateCategory::Gateway,
		id: "openrouter",
		name: "OpenRouter",
		base_url: "https://openrouter.ai/api/v1",
		api: CustomProviderApi::OpenAi,
	},
	ProviderTemplate {
		category: ProviderTemplateCategory::Gateway,
		id: "vercel-ai-gateway",
		name: "Vercel AI Gateway",
		base_url: "https://ai-gateway.vercel.sh/v1",
		api: CustomProviderApi::OpenAi,
	},
	ProviderTemplate {
		category: ProviderTemplateCategory::Gateway,
		id: "inworld-ai",
		name: "Inworld AI",
		base_url: "https://api.inworld.ai/v1",
		api: CustomProviderApi::OpenAi,
	},
	ProviderTemplate {
		category: ProviderTemplateCategory::Local,
		id: "ollama",
		name: "Ollama",
		base_url: "http://localhost:11434/v1",
		api: CustomProviderApi::OpenAi,
	},
	ProviderTemplate {
		category: ProviderTemplateCategory::Local,
		id: "niko1221-strata",
		name: "Niko1221/Strata",
		base_url: "http://127.0.0.1:47831/v1",
		api: CustomProviderApi::OpenAi,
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

/// One user-registered model provider saved in `settings.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CustomProviderConfig {
	/// Stable internal id (`custom-1`, `custom-2`, ...), used in the key
	/// `custom:<id>` stored in sessions and helper-model selections.
	pub id: String,
	/// Unique display name (case-insensitive).
	pub name: String,
	/// Base URL of the provider API (e.g. `https://host/v1`).
	pub base_url: String,
	/// API shape the provider speaks. Missing in old settings files, which
	/// were all OpenAI-compatible.
	#[serde(default)]
	pub api: CustomProviderApi,
	/// Optional Bearer token (OpenAI) or `x-goog-api-key` (Gemini); empty for
	/// local endpoints without auth.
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
	let invalid = || {
		"ベース URL は http:// または https:// で始まる有効な URL を入力してください。".to_string()
	};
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

/// The base endpoint genai's Gemini adapter expects (trailing slash; it
/// appends `models/{model}:generateContent`).
pub fn gemini_endpoint(base_url: &str) -> String {
	format!("{}/", normalize_base_url(base_url))
}

/// The base endpoint genai's Anthropic (Claude) adapter expects (trailing
/// slash; it appends `messages`).
pub fn claude_endpoint(base_url: &str) -> String {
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
			api: provider.api,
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

/// Fetches `{base_url}/models` with an optional credential and parses the
/// model ids, maximum context and pricing. OpenAI-compatible providers send
/// the key as `Authorization: Bearer`, Gemini as `x-goog-api-key`, and Claude
/// as `x-api-key` with the `anthropic-version` header. Claude's paginated
/// `/models` response is followed through `has_more` / `last_id` (at most
/// [`MAX_MODEL_PAGES`] pages). The request times out after 30 seconds and the
/// response body is capped; parsing failures and non-2xx responses are
/// returned as errors.
pub fn fetch_models(
	api: CustomProviderApi,
	base_url: &str,
	api_key: &str,
) -> Result<Vec<ModelMetadata>, String> {
	let url = models_url(base_url);
	let token = api_key.trim().to_string();
	runtime().block_on(async move {
		let mut models: Vec<ModelMetadata> = Vec::new();
		let mut after_id: Option<String> = None;
		for _ in 0..MAX_MODEL_PAGES {
			let page_url = match &after_id {
				Some(id) => {
					let mut parsed = reqwest::Url::parse(&url)
						.map_err(|error| format!("モデル一覧の URL が不正です: {error}"))?;
					parsed.query_pairs_mut().append_pair("after_id", id);
					parsed.to_string()
				}
				None => url.clone(),
			};
			let body = fetch_page(api, &page_url, &token).await?;
			let (page_models, next) = match api {
				CustomProviderApi::OpenAi | CustomProviderApi::Claude => {
					let page_models = parse_models_response(&body)?;
					(page_models, claude_next_page(api, &body, &after_id))
				}
				CustomProviderApi::Gemini => (parse_gemini_models_response(&body)?, None),
			};
			models.extend(page_models);
			match next {
				Some(next) if Some(&next) != after_id.as_ref() => after_id = Some(next),
				_ => break,
			}
		}
		Ok(normalize_models(&models))
	})
}

/// Upper bound on the pages followed on a paginated `/models` endpoint.
const MAX_MODEL_PAGES: usize = 20;

/// The next page cursor for a Claude `/models` response, when `has_more` is
/// true and a `last_id` is present.
fn claude_next_page(
	api: CustomProviderApi,
	body: &Value,
	after_id: &Option<String>,
) -> Option<String> {
	if api != CustomProviderApi::Claude {
		return None;
	}
	let object = body.as_object()?;
	if object.get("has_more").and_then(Value::as_bool) != Some(true) {
		return None;
	}
	let last_id = object
		.get("last_id")
		.and_then(Value::as_str)
		.map(|id| id.trim().to_string())
		.filter(|id| !id.is_empty())?;
	// Guard against a server that repeats the same cursor forever.
	if after_id.as_deref() == Some(last_id.as_str()) {
		return None;
	}
	Some(last_id)
}

/// Sends one `/models` request with the API's auth headers and returns the
/// parsed JSON body.
async fn fetch_page(api: CustomProviderApi, url: &str, token: &str) -> Result<Value, String> {
	let mut request = shared_client()
		.get(url)
		.header("Accept", "application/json");
	if !token.is_empty() {
		request = match api {
			CustomProviderApi::OpenAi => request.bearer_auth(token.to_string()),
			CustomProviderApi::Gemini => request.header("x-goog-api-key", token),
			CustomProviderApi::Claude => request
				.header("x-api-key", token)
				.header("anthropic-version", ANTHROPIC_VERSION),
		};
	} else if api == CustomProviderApi::Claude {
		request = request.header("anthropic-version", ANTHROPIC_VERSION);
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
	serde_json::from_slice(&bytes)
		.map_err(|error| format!("モデル一覧の JSON を解析できません: {error}"))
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
				&["context_length"],   // OpenRouter, xAI, Groq, Inworld AI, and many more
				&["max_input_tokens"], // Anthropic
				&["context_window"],   // DeepSeek, Vercel AI Gateway
				&["max_model_len"],    // vLLM
				&["max_tokens"],       // Anthropic
				&["top_provider", "context_length"], // OpenRouter?
				&["limit", "context"], // OpenCode
				&["model_info", "context_window"], // Alibaba Cloud
				&["max_context_length"], // Mistral AI
			],
		);
		let pricing = ModelPricing {
			input: first_price(
				object,
				&[
					&["pricing", "prompt"], // OpenRouter, Groq, Inworld AI
					&["pricing", "input"],  // Vercel AI Gateway
					&["input_cost_per_token"],
					&["prompt_cost_per_token"],
					&["prompt_token_cost"],
					&["cost", "text", "input", "price"], // OpenCode
					&["prompt_text_token_price"],        // xAI
				],
			),
			output: first_price(
				object,
				&[
					&["pricing", "completion"], // OpenRouter, Groq, Inworld AI
					&["pricing", "output"],     // Vercel AI Gateway
					&["output_cost_per_token"],
					&["completion_cost_per_token"],
					&["completion_token_cost"],
					&["cost", "text", "output", "price"], // OpenCode
					&["completion_text_token_price"],     // xAI
				],
			),
			cache_read: first_price(
				object,
				&[
					&["pricing", "input_cache_read"], // Vercel AI Gateway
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
					&["pricing", "input_cache_write"], // Vercel AI Gateway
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

/// Parses a Gemini `/v1beta/models` response (`{ "models": [ ... ] }`). Each
/// model keeps its id (with the `models/` prefix removed), maximum context
/// and pricing. Gemini reports model names as `models/<id>`.
pub fn parse_gemini_models_response(body: &Value) -> Result<Vec<ModelMetadata>, String> {
	let entries = body
		.as_object()
		.and_then(|map| map.get("models"))
		.and_then(Value::as_array)
		.map(Vec::as_slice)
		.ok_or_else(|| "モデル一覧の JSON に models 配列がありません".to_string())?;
	let mut models: Vec<ModelMetadata> = Vec::new();
	for entry in entries {
		let Some(object) = entry.as_object() else {
			continue;
		};
		// Embedding and other non-chat models cannot be used for chat; skip
		// them when Gemini reports the supported methods.
		if let Some(methods) = object
			.get("supportedGenerationMethods")
			.and_then(Value::as_array)
			&& !methods
				.iter()
				.filter_map(Value::as_str)
				.any(|method| method == "generateContent")
		{
			continue;
		}
		let raw_name = string_field(object, &[&["name"], &["id"]]).unwrap_or_default();
		let id = raw_name
			.trim()
			.strip_prefix("models/")
			.unwrap_or_else(|| raw_name.trim())
			.trim()
			.to_string();
		if id.is_empty() || models.iter().any(|model| model.id == id) {
			continue;
		}
		let max_context_tokens = first_u64(
			object,
			&[
				&["inputTokenLimit"],
				&["outputTokenLimit"],
				&["context_length"],
			],
		);
		let pricing = ModelPricing {
			input: first_price(
				object,
				&[
					&["pricing", "prompt"],
					&["pricing", "input"],
					&["input_cost_per_token"],
					&["cost", "text", "input", "price"],
				],
			),
			output: first_price(
				object,
				&[
					&["pricing", "completion"],
					&["pricing", "output"],
					&["output_cost_per_token"],
					&["cost", "text", "output", "price"],
				],
			),
			cache_read: first_price(
				object,
				&[
					&["pricing", "input_cache_read"],
					&["pricing", "cache_read"],
					&["cache_read_input_token_cost"],
				],
			),
			cache_write: first_price(
				object,
				&[
					&["pricing", "input_cache_write"],
					&["pricing", "cache_write"],
					&["cache_creation_input_token_cost"],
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

fn navigate<'a>(object: &'a serde_json::Map<String, Value>, path: &[&str]) -> Option<&'a Value> {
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

fn string_field(object: &serde_json::Map<String, Value>, paths: &[&[&str]]) -> Option<String> {
	paths.iter().find_map(|path| {
		let text = lookup_value(object, path)?.as_str()?.trim();
		(!text.is_empty()).then(|| text.to_string())
	})
}

fn first_u64(object: &serde_json::Map<String, Value>, paths: &[&[&str]]) -> Option<u64> {
	paths
		.iter()
		.find_map(|path| lookup_value(object, path).and_then(parse_u64))
}

fn parse_u64(value: &Value) -> Option<u64> {
	let number = match value {
		Value::Number(number) => number.as_u64().or_else(|| {
			number
				.as_f64()
				.filter(|v| v.is_finite() && *v > 0.0)
				.map(|v| v as u64)
		}),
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

fn first_price(object: &serde_json::Map<String, Value>, paths: &[&[&str]]) -> Option<f64> {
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
			crate::core::context::format_tokens(tokens as usize)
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
mod tests;
