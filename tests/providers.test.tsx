// E2E tests of the provider settings tab: genai adapter list, API key
// overrides, search and model selection.
import { expect, open, test } from "nsh/test";
import { WINDOW_READY } from "./helpers";

test("manages genai providers and switches models", async () => {
  const app = await open("..", WINDOW_READY);
  await app.press("id:open-settings-dialog");
  await app.waitFor("id:settings-dialog");
  await app.press("id:settings-tab-providers");
  await app.waitFor("id:provider-openai");
  await app.waitFor("id:provider-key-input-openai");
  await app.waitFor("id:toggle-provider-openai");
  expect(app.shows("id:toggle-provider-key-visible-openai")).toBe(true);

  // All providers start off in headless tests; no model dropdown is shown yet.
  expect(app.shows("id:provider-model-select")).toBe(false);
  expect(app.shows("id:provider-model-trigger")).toBe(false);

  // API key overrides accept the full value (the field is not remounted) and
  // the visibility toggle does not change or clear the value.
  await app.type("id:provider-key-input-openai", "sk-test");
  expect(app.value("id:provider-key-input-openai")).toBe("sk-test");
  await app.press("id:toggle-provider-key-visible-openai");
  expect(app.value("id:provider-key-input-openai")).toBe("sk-test");
  await app.press("id:toggle-provider-key-visible-openai");
  expect(app.value("id:provider-key-input-openai")).toBe("sk-test");

  // An API key override auto-enables the provider; selecting it shows the
  // model dropdown with an empty value until a model is picked.
  await app.press("id:provider-openai");
  await app.waitFor("id:provider-model-trigger");
  expect(app.texts()).not.toContain("gpt-4o-mini");
  await app.press("id:provider-model-trigger");
  await app.waitFor("id:provider-model-search");
  expect(app.texts()).toContain("gpt-4o");
  expect(app.texts()).toContain("gpt-4o-mini");
  expect(app.texts()).toContain("o3-mini");
  await app.press("text:gpt-4o");
  await app.press("id:close-settings-dialog");
  await app.waitUntil(() => !app.shows("id:settings-dialog"));
  await app.waitFor("id:chat-model-select");
  expect(app.texts()).toContain("OpenAI / gpt-4o");

  // The key override, enabled state and selection survive reopening.
  await app.press("id:open-settings-dialog");
  await app.waitFor("id:settings-dialog");
  await app.press("id:settings-tab-providers");
  await app.waitFor("id:provider-openai");
  expect(app.value("id:provider-key-input-openai")).toBe("sk-test");
  await app.waitFor("id:provider-model-trigger");
  expect(app.texts()).toContain("gpt-4o");

  // Enable a second provider and switch from the chat model selector.
  await app.press("id:toggle-provider-openai_resp");
  await app.press("id:close-settings-dialog");
  await app.waitUntil(() => !app.shows("id:settings-dialog"));
  await app.press("id:chat-model-trigger");
  await app.waitFor("text:gpt-5-mini");
  await app.press("text:gpt-5-mini");
  await app.waitUntil(() => app.texts().some((t) => t === "OpenAIResp / gpt-5-mini"));
});

test("manages custom providers and retains model pricing and context", async () => {
  const app = await open("..", WINDOW_READY);
  await app.press("id:open-settings-dialog");
  await app.waitFor("id:settings-dialog");
  await app.press("id:settings-tab-providers");
  await app.waitFor("id:provider-tab-genai");
  expect(app.shows("id:provider-openai")).toBe(true);
  expect(app.shows("id:custom-provider-name-input")).toBe(false);
  await app.press("id:provider-tab-custom");
  await app.waitFor("id:custom-provider-name-input");
  expect(app.shows("id:provider-openai")).toBe(false);
  expect(app.shows("id:toggle-custom-provider-key-visible-draft")).toBe(true);

  // Validation errors appear in the add form and clear on edit.
  await app.press("id:add-custom-provider");
  await app.waitFor("id:custom-provider-add-error");
  expect(
    app.texts().some((t) => t.includes("エラー: 独自プロバイダーの名前を入力してください。")),
  ).toBe(true);
  await app.type("id:custom-provider-name-input", "My Gateway");
  await app.waitUntil(() => !app.shows("id:custom-provider-add-error"));
  await app.type("id:custom-provider-url-input", "not-a-url");
  await app.press("id:add-custom-provider");
  await app.waitFor("id:custom-provider-add-error");
  expect(app.texts().some((t) => t.includes("http:// または https://"))).toBe(true);

  // Add a first provider (with key) and a second provider (without key).
  await app.clear("id:custom-provider-url-input");
  await app.type("id:custom-provider-url-input", "http://localhost:8000/v1");
  await app.type("id:custom-provider-key-input", "sk-custom");
  await app.press("id:add-custom-provider");
  await app.waitFor("id:custom-provider-0");
  expect(app.shows("id:toggle-custom-provider-key-visible-0")).toBe(true);
  expect(app.value("id:custom-provider-name-input")).toBe("");
  expect(app.value("id:custom-provider-url-input")).toBe("");
  expect(app.value("id:custom-provider-key-input")).toBe("");
  await app.type("id:custom-provider-name-input", "Local Llama");
  await app.type("id:custom-provider-url-input", "http://localhost:11434/v1");
  await app.press("id:add-custom-provider");
  await app.waitFor("id:custom-provider-1");

  // Names are unique case-insensitively; clear resets the draft.
  await app.type("id:custom-provider-name-input", "my gateway");
  await app.type("id:custom-provider-url-input", "http://localhost:9000/v1");
  await app.press("id:add-custom-provider");
  await app.waitFor("id:custom-provider-add-error");
  expect(
    app.texts().some((t) => t.includes("同じ名前の独自プロバイダーがすでにあります。")),
  ).toBe(true);
  await app.press("id:clear-custom-provider-draft");
  await app.waitUntil(() => !app.shows("id:custom-provider-add-error"));
  expect(app.value("id:custom-provider-name-input")).toBe("");
  expect(app.value("id:custom-provider-url-input")).toBe("");

  // Selecting the first provider shows the cached models fetched from
  // /models inside a collapsed accordion; expanding it reveals their maximum
  // context and pricing.
  await app.press("id:custom-provider-0");
  await app.waitFor("id:custom-provider-models");
  await app.waitFor("id:toggle-custom-provider-models-0");
  expect(app.shows("id:custom-model-0")).toBe(false);
  await app.press("id:toggle-custom-provider-models-0");
  await app.waitFor("id:custom-model-0");
  expect(app.texts()).toContain("モデル（My Gateway）");
  expect(app.texts().some((t) => t === "custom-model-a")).toBe(true);
  expect(app.texts().some((t) => t === "最大コンテキスト: 128k トークン")).toBe(true);
  expect(
    app
      .texts()
      .some(
        (t) =>
          t === "料金（1Mトークン）: 入力 $1 / 出力 $2 / キャッシュ読取 $0.1 / キャッシュ書込 $0.125",
      ),
  ).toBe(true);
  expect(app.shows("id:custom-model-1")).toBe(true);

  // Selecting a model makes it the active chat model; both custom providers
  // appear as groups in the chat model selector.
  await app.press("id:custom-model-1");
  await app.press("id:close-settings-dialog");
  await app.waitUntil(() => !app.shows("id:settings-dialog"));
  await app.waitFor("id:chat-model-select");
  expect(app.texts()).toContain("My Gateway / custom-model-b");
  await app.press("id:chat-model-trigger");
  await app.waitFor("id:chat-model-search");
  expect(app.shows("text:custom-model-a")).toBe(true);
  expect(app.shows("text:custom-model-b")).toBe(true);
  expect(app.texts()).toContain("Local Llama");
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:chat-model-search"));

  // Reopening settings keeps both providers, their models and the API key;
  // the provider inner tab starts on genai again.
  await app.press("id:open-settings-dialog");
  await app.waitFor("id:settings-dialog");
  await app.press("id:settings-tab-providers");
  await app.waitFor("id:provider-tab-genai");
  expect(app.shows("id:custom-provider-name-input")).toBe(false);
  await app.press("id:provider-tab-custom");
  await app.waitFor("id:custom-provider-card-0");
  await app.waitFor("id:custom-provider-card-1");
  expect(app.value("id:custom-provider-key-input-0")).toBe("sk-custom");
  expect(app.texts().some((t) => t.includes("モデル・料金・最大コンテキストを保持しています"))).toBe(true);

  // Editing the API key keeps the value in the field and the cached models.
  await app.clear("id:custom-provider-key-input-0");
  await app.type("id:custom-provider-key-input-0", "sk-updated");
  expect(app.value("id:custom-provider-key-input-0")).toBe("sk-updated");
  await app.press("id:refresh-custom-provider-0");
  await app.waitFor("id:toggle-custom-provider-models-0");
  expect(app.shows("id:custom-model-0")).toBe(false);
  await app.press("id:toggle-custom-provider-models-0");
  await app.waitFor("id:custom-model-0");

  // Turning the selected provider off clears the chat selection; the other
  // enabled custom provider remains in the model selector.
  await app.press("id:toggle-custom-provider-0");
  await app.press("id:close-settings-dialog");
  await app.waitUntil(() => !app.shows("id:settings-dialog"));
  await app.waitFor("id:chat-model-select");
  expect(app.texts()).toContain("モデルを選択");

  // Removing a provider updates the list; removing all shows the empty text.
  await app.press("id:open-settings-dialog");
  await app.waitFor("id:settings-dialog");
  await app.press("id:settings-tab-providers");
  await app.press("id:provider-tab-custom");
  await app.waitFor("id:custom-provider-card-1");
  await app.press("id:remove-custom-provider-1");
  await app.waitUntil(() => !app.shows("id:custom-provider-card-1"));
  expect(app.shows("id:custom-provider-card-0")).toBe(true);
  await app.press("id:remove-custom-provider-0");
  await app.waitUntil(() => !app.shows("id:custom-provider-card-0"));
  await app.waitFor("text:独自プロバイダーは登録されていません。");
});

test("shows model lists for two custom providers when each is selected", async () => {
  const app = await open("..", WINDOW_READY);
  await app.press("id:open-settings-dialog");
  await app.waitFor("id:settings-dialog");
  await app.press("id:settings-tab-providers");
  await app.waitFor("id:provider-tab-custom");
  await app.press("id:provider-tab-custom");
  await app.waitFor("id:custom-provider-template-openai");
  await app.press("id:custom-provider-template-openai");
  await app.press("id:add-custom-provider");
  await app.waitFor("id:custom-provider-card-0");
  await app.press("id:custom-provider-template-deepseek");
  await app.press("id:add-custom-provider");
  await app.waitFor("id:custom-provider-card-1");
  await app.press("id:custom-provider-0");
  await app.waitFor("id:custom-provider-models");
  expect(app.shows("id:custom-model-1")).toBe(false);
  await app.press("id:toggle-custom-provider-models-0");
  await app.waitFor("id:custom-model-1");
  expect(app.texts()).toContain("モデル（OpenAI）");
  expect(app.shows("id:custom-model-1")).toBe(true);
  await app.press("id:custom-provider-1");
  await app.waitUntil(() => app.texts().includes("モデル（DeepSeek）"));
  expect(app.texts()).not.toContain("モデル（OpenAI）");
  expect(app.shows("id:custom-provider-models")).toBe(true);
  expect(app.shows("id:toggle-custom-provider-models-1")).toBe(true);
  expect(app.shows("id:custom-model-1")).toBe(false);
  await app.press("id:toggle-custom-provider-models-1");
  await app.waitFor("id:custom-model-1");
  await app.press("id:custom-provider-0");
  await app.waitUntil(() => app.texts().includes("モデル（OpenAI）"));
  await app.waitFor("id:custom-model-1");
});

test("fills custom provider templates grouped by category", async () => {
  const app = await open("..", WINDOW_READY);
  await app.press("id:open-settings-dialog");
  await app.waitFor("id:settings-dialog");
  await app.press("id:settings-tab-providers");
  await app.waitFor("id:provider-tab-custom");
  await app.press("id:provider-tab-custom");
  await app.waitFor("id:custom-provider-templates");

  // Three category groups and every provided template button are shown.
  expect(app.shows("id:custom-template-category-cloud")).toBe(true);
  expect(app.shows("id:custom-template-category-gateway")).toBe(true);
  expect(app.shows("id:custom-template-category-local")).toBe(true);
  expect(app.texts()).toContain("クラウド");
  expect(app.texts()).toContain("ゲートウェイ");
  expect(app.texts()).toContain("ローカル");
  for (const id of [
    "openai",
    "gemini",
    "claude",
    "deepseek",
    "xai",
    "groq",
    "qwen",
    "opencode",
    "opencode-go",
    "openrouter",
    "vercel-ai-gateway",
    "inworld-ai",
    "ollama",
    "niko1221-strata",
  ]) {
    expect(app.shows(`id:custom-provider-template-${id}`)).toBe(true);
  }

  // The API-shape dropdown defaults to OpenAI-compatible and offers the
  // Gemini and Claude APIs; a template sets it, and it can be changed back.
  await app.waitFor("id:custom-provider-api-select");
  expect(app.shows("id:custom-provider-api-trigger")).toBe(true);
  expect(app.texts()).toContain("OpenAI 互換");
  await app.press("id:custom-provider-api-trigger");
  await app.waitFor("role:option[Gemini API]");
  expect(app.shows("role:option[Claude API]")).toBe(true);
  await app.press("role:option[Gemini API]");
  await app.waitUntil(() => app.texts().some((t) => t === "Gemini API"));

  // The Gemini template fills the native Gemini API base URL and selects
  // the Gemini API; adding it creates a provider card labelled as Gemini API.
  await app.press("id:custom-provider-template-gemini");
  expect(app.value("id:custom-provider-name-input")).toBe("Gemini");
  expect(app.value("id:custom-provider-url-input")).toBe(
    "https://generativelanguage.googleapis.com/v1beta",
  );
  await app.type("id:custom-provider-key-input", "gem-key");
  await app.press("id:add-custom-provider");
  await app.waitFor("id:custom-provider-0");
  expect(
    app.texts().some((t) => t.includes("Gemini API / https://generativelanguage.googleapis.com/v1beta")),
  ).toBe(true);
  await app.press("id:remove-custom-provider-0");
  await app.waitUntil(() => !app.shows("id:custom-provider-0"));
  await app.clear("id:custom-provider-key-input");

  // The Claude template fills the Anthropic API base URL and selects the
  // Claude API; adding it creates a provider card labelled as Claude API.
  await app.press("id:custom-provider-template-claude");
  expect(app.value("id:custom-provider-name-input")).toBe("Claude");
  expect(app.value("id:custom-provider-url-input")).toBe("https://api.anthropic.com/v1");
  expect(app.texts()).toContain("Claude API");
  await app.type("id:custom-provider-key-input", "sk-ant");
  await app.press("id:add-custom-provider");
  await app.waitFor("id:custom-provider-0");
  expect(app.texts().some((t) => t.includes("Claude API / https://api.anthropic.com/v1"))).toBe(true);
  await app.press("id:remove-custom-provider-0");
  await app.waitUntil(() => !app.shows("id:custom-provider-0"));
  await app.clear("id:custom-provider-key-input");

  // After adding, the dropdown returns to the OpenAI-compatible default, and
  // the API shape follows the dropdown rather than the URL host.
  await app.waitFor("id:custom-provider-api-trigger");
  expect(app.texts()).toContain("OpenAI 互換");
  await app.type("id:custom-provider-name-input", "Manual Gemini");
  await app.type("id:custom-provider-url-input", "https://generativelanguage.googleapis.com/v1beta");
  await app.press("id:custom-provider-api-trigger");
  await app.waitFor("role:option[Gemini API]");
  await app.press("role:option[Gemini API]");
  await app.press("id:add-custom-provider");
  await app.waitFor("id:custom-provider-0");
  expect(
    app.texts().some((t) => t.includes("Gemini API / https://generativelanguage.googleapis.com/v1beta")),
  ).toBe(true);
  await app.press("id:remove-custom-provider-0");
  await app.waitUntil(() => !app.shows("id:custom-provider-0"));
  // The Gemini URL typed by hand with the default dropdown stays OpenAI-compatible.
  await app.type("id:custom-provider-name-input", "Manual URL");
  await app.type("id:custom-provider-url-input", "https://generativelanguage.googleapis.com/v1beta");
  await app.press("id:add-custom-provider");
  await app.waitFor("id:custom-provider-0");
  expect(
    app.texts().some((t) => t.includes("OpenAI 互換 / https://generativelanguage.googleapis.com/v1beta")),
  ).toBe(true);
  await app.press("id:remove-custom-provider-0");
  await app.waitUntil(() => !app.shows("id:custom-provider-0"));
  await app.press("id:clear-custom-provider-draft");
  await app.waitUntil(() => app.value("id:custom-provider-name-input") === "");

  // Pressing a template fills the name and base URL in the add form.
  await app.press("id:custom-provider-template-deepseek");
  expect(app.value("id:custom-provider-name-input")).toBe("DeepSeek");
  expect(app.value("id:custom-provider-url-input")).toBe("https://api.deepseek.com");
  await app.press("id:custom-provider-template-opencode-go");
  expect(app.value("id:custom-provider-name-input")).toBe("OpenCode Go");
  expect(app.value("id:custom-provider-url-input")).toBe(
    "https://opencode.ai/inference/go/v1",
  );
  await app.press("id:custom-provider-template-niko1221-strata");
  expect(app.value("id:custom-provider-name-input")).toBe("Niko1221/Strata");
  expect(app.value("id:custom-provider-url-input")).toBe("http://127.0.0.1:47831/v1");

  // The template values can be added as a provider directly; the API key
  // field is left untouched by template selection.
  await app.type("id:custom-provider-key-input", "sk-local");
  await app.press("id:custom-provider-template-ollama");
  expect(app.value("id:custom-provider-name-input")).toBe("Ollama");
  expect(app.value("id:custom-provider-url-input")).toBe("http://localhost:11434/v1");
  expect(app.value("id:custom-provider-key-input")).toBe("sk-local");
  await app.press("id:add-custom-provider");
  await app.waitFor("id:custom-provider-0");
  expect(app.texts()).toContain("Ollama");

  // Switching back to genai hides the custom providers tab content.
  await app.press("id:provider-tab-genai");
  await app.waitFor("id:provider-openai");
  expect(app.shows("id:custom-provider-templates")).toBe(false);
});

test("lists genai providers with environment hints", async () => {
  const app = await open("..", WINDOW_READY);
  await app.press("id:open-settings-dialog");
  await app.waitFor("id:settings-dialog");
  await app.press("id:settings-tab-providers");
  await app.waitFor("id:provider-openai");
  expect(app.shows("id:provider-openai_resp")).toBe(true);
  expect(app.texts().some((t) => t === "環境変数: OPENAI_API_KEY")).toBe(true);
  expect(app.texts().some((t) => t === "環境変数: GROQ_API_KEY")).toBe(true);
  expect(app.texts().some((t) => t === "APIキー不要（ローカル）")).toBe(true);
  // Custom registration and presets are gone.
  expect(app.shows("id:open-register-dialog")).toBe(false);
  expect(app.shows("id:provider-preset-trigger")).toBe(false);
});

test("filters the provider list by text", async () => {
  const app = await open("..", WINDOW_READY);
  await app.press("id:open-settings-dialog");
  await app.waitFor("id:settings-dialog");
  await app.press("id:settings-tab-providers");
  await app.waitFor("id:provider-openai");
  await app.waitFor("id:provider-search-input");

  // Filter by provider name (case-insensitive); the search field keeps the
  // whole query.
  await app.type("id:provider-search-input", "groq");
  expect(app.value("id:provider-search-input")).toBe("groq");
  await app.waitFor("id:provider-groq");
  await app.waitUntil(() => !app.shows("id:provider-openai"));
  expect(app.shows("id:provider-groq")).toBe(true);
  expect(app.shows("id:provider-gemini")).toBe(false);

  // Also matches the adapter key and environment variable name.
  await app.clear("id:provider-search-input");
  await app.type("id:provider-search-input", "OPENCODE");
  await app.waitFor("id:provider-opencode_go");
  await app.waitUntil(() => !app.shows("id:provider-groq"));
  await app.clear("id:provider-search-input");
  await app.type("id:provider-search-input", "openai_api_key");
  await app.waitFor("id:provider-openai");
  expect(app.shows("id:provider-openai_resp")).toBe(true);
  await app.waitUntil(() => !app.shows("id:provider-groq"));

  // No match shows an empty message; clearing restores the full list.
  await app.clear("id:provider-search-input");
  await app.type("id:provider-search-input", "zzz");
  await app.waitFor("text:一致するプロバイダーがありません");
  expect(app.shows("id:provider-openai")).toBe(false);
  await app.clear("id:provider-search-input");
  await app.waitFor("id:provider-openai");
  await app.waitFor("id:provider-groq");

  // The search is cleared when the settings dialog is reopened.
  await app.type("id:provider-search-input", "groq");
  await app.waitUntil(() => !app.shows("id:provider-openai"));
  await app.press("id:close-settings-dialog");
  await app.waitUntil(() => !app.shows("id:settings-dialog"));
  await app.press("id:open-settings-dialog");
  await app.waitFor("id:settings-dialog");
  await app.press("id:settings-tab-providers");
  await app.waitFor("id:provider-openai");
  expect(app.value("id:provider-search-input")).toBe("");
});

test("changes the model below the message input with provider groups", async () => {
  const app = await open("..", WINDOW_READY);
  // No enabled provider has models yet, so the selector is hidden.
  expect(app.shows("id:chat-model-select")).toBe(false);

  await app.press("id:open-settings-dialog");
  await app.waitFor("id:settings-dialog");
  await app.press("id:settings-tab-providers");
  await app.waitFor("id:provider-openai");
  await app.press("id:toggle-provider-openai");
  await app.press("id:toggle-provider-openai_resp");
  await app.press("id:provider-openai");
  await app.waitFor("id:provider-model-trigger");
  await app.press("id:close-settings-dialog");
  await app.waitUntil(() => !app.shows("id:settings-dialog"));

  // The model selector sits next to the message input, before Send.
  await app.waitFor("id:chat-model-select");
  expect(app.texts()).toContain("OpenAI / gpt-4o-mini");
  const inputLayout = app.layout("id:message-input");
  const modeLayout = app.layout("id:chat-mode-toggle");
  const approvalLayout = app.layout("id:approval-policy-trigger");
  const selectorLayout = app.layout("id:chat-model-select");
  const sendLayout = app.layout("id:send");
  expect(
    inputLayout !== null &&
      modeLayout !== null &&
      approvalLayout !== null &&
      selectorLayout !== null &&
      sendLayout !== null,
  ).toBe(true);
  let initialWidth = 0;
  if (inputLayout && modeLayout && approvalLayout && selectorLayout && sendLayout) {
    // The input and Send/Stop button are on the upper row.
    expect(sendLayout.x).toBeGreaterThan(inputLayout.x + inputLayout.width);
    expect(
      Math.abs(sendLayout.y + sendLayout.height / 2 - (inputLayout.y + inputLayout.height / 2)),
    ).toBeLessThan(8);
    // Mode, approval policy and model selector are on the lower row, below the input.
    expect(modeLayout.y).toBeGreaterThan(inputLayout.y + inputLayout.height - 1);
    expect(approvalLayout.y).toBeGreaterThan(inputLayout.y + inputLayout.height - 1);
    expect(selectorLayout.y).toBeGreaterThan(inputLayout.y + inputLayout.height - 1);
    expect(approvalLayout.x).toBeGreaterThan(modeLayout.x + modeLayout.width - 1);
    expect(approvalLayout.x - (modeLayout.x + modeLayout.width)).toBeLessThan(20);
    expect(selectorLayout.x).toBeGreaterThan(approvalLayout.x + approvalLayout.width - 1);
    expect(selectorLayout.x - (approvalLayout.x + approvalLayout.width)).toBeLessThan(20);
    expect(
      Math.abs(
        approvalLayout.y + approvalLayout.height / 2 - (modeLayout.y + modeLayout.height / 2),
      ),
    ).toBeLessThan(8);
    expect(
      Math.abs(
        selectorLayout.y + selectorLayout.height / 2 - (modeLayout.y + modeLayout.height / 2),
      ),
    ).toBeLessThan(8);
    initialWidth = selectorLayout.width;
  }

  // The dropdown groups models under their provider headers and its width
  // grows with the selected provider/model label.
  await app.press("id:chat-model-trigger");
  await app.waitFor("text:gpt-5-mini");
  expect(app.texts()).toContain("OpenAIResp");
  await app.press("text:gpt-5-mini");
  await app.waitUntil(() =>
    app.texts().some((t) => t === "OpenAIResp / gpt-5-mini"),
  );
  await app.waitUntil(() => {
    const layout = app.layout("id:chat-model-select");
    return layout !== null && layout.width > initialWidth + 10;
  });

  // Switching provider + model from the chat selector selects that provider
  // in settings too (its card's model dropdown shows the selected model).
  await app.press("id:open-settings-dialog");
  await app.waitFor("id:settings-dialog");
  await app.press("id:settings-tab-providers");
  await app.waitFor("text:モデル（OpenAIResp）");
  await app.waitFor("id:provider-model-trigger");
  expect(app.texts()).toContain("gpt-5-mini");
  await app.press("id:provider-model-trigger");
  await app.waitFor("text:gpt-5");
  expect(app.texts()).toContain("gpt-5");
});

test("toggles genai providers on and off", async () => {
  const app = await open("..", WINDOW_READY);
  await app.press("id:open-settings-dialog");
  await app.waitFor("id:settings-dialog");
  await app.press("id:settings-tab-providers");
  await app.waitFor("id:provider-openai");

  // Enable and select OpenAI; enable OpenAIResp as a second provider.
  await app.press("id:toggle-provider-openai");
  await app.press("id:provider-openai");
  await app.waitFor("id:provider-model-trigger");
  await app.press("id:toggle-provider-openai_resp");
  await app.press("id:close-settings-dialog");
  await app.waitUntil(() => !app.shows("id:settings-dialog"));
  await app.waitUntil(() => app.texts().some((t) => t === "OpenAI / gpt-4o-mini"));

  // Turning the selected provider off clears the selection; the other
  // enabled provider remains selectable. The disabled provider is also
  // absent from the mini-model selectors.
  await app.press("id:open-settings-dialog");
  await app.waitFor("id:settings-dialog");
  await app.press("id:settings-tab-providers");
  await app.waitFor("id:toggle-provider-openai");
  await app.press("id:toggle-provider-openai");
  await app.press("id:settings-tab-general");
  await app.waitFor("id:title-model-trigger");
  await app.press("id:title-model-trigger");
  await app.waitFor("text:gpt-5-mini");
  expect(app.shows("text:gpt-4o-mini")).toBe(false);
  await app.press("text:gpt-5-mini");
  await app.waitUntil(() =>
    app.texts().some((t) => t.includes("OpenAIResp / gpt-5-mini")),
  );
  await app.press("id:settings-tab-providers");
  await app.press("id:close-settings-dialog");
  await app.waitUntil(() => !app.shows("id:settings-dialog"));
  await app.waitFor("id:chat-model-select");
  expect(app.texts()).toContain("モデルを選択");
  await app.press("id:chat-model-trigger");
  await app.waitFor("text:gpt-5-mini");
  expect(app.shows("text:gpt-4o-mini")).toBe(false);
  await app.press("text:gpt-5-mini");
  await app.waitUntil(() => app.texts().some((t) => t === "OpenAIResp / gpt-5-mini"));

  // Re-enabling OpenAI makes it selectable again.
  await app.press("id:open-settings-dialog");
  await app.waitFor("id:settings-dialog");
  await app.press("id:settings-tab-providers");
  await app.waitFor("id:toggle-provider-openai");
  await app.press("id:toggle-provider-openai");
  await app.press("id:close-settings-dialog");
  await app.waitUntil(() => !app.shows("id:settings-dialog"));
  await app.press("id:chat-model-trigger");
  await app.waitFor("text:gpt-4o-mini");
  await app.press("text:gpt-4o-mini");
  await app.waitUntil(() => app.texts().some((t) => t === "OpenAI / gpt-4o-mini"));

  // Turning off a non-selected provider keeps the current selection and
  // removes that provider's models from the selectors.
  await app.press("id:open-settings-dialog");
  await app.waitFor("id:settings-dialog");
  await app.press("id:settings-tab-providers");
  await app.waitFor("id:toggle-provider-openai_resp");
  await app.press("id:toggle-provider-openai_resp");
  await app.press("id:settings-tab-general");
  await app.press("id:title-model-trigger");
  await app.waitFor("text:gpt-4o-mini");
  expect(app.shows("text:gpt-5-mini")).toBe(false);
  await app.press("text:gpt-4o-mini");
  await app.press("id:settings-tab-providers");
  await app.press("id:close-settings-dialog");
  await app.waitUntil(() => !app.shows("id:settings-dialog"));
  expect(app.texts()).toContain("OpenAI / gpt-4o-mini");
  await app.press("id:chat-model-trigger");
  await app.waitFor("text:gpt-4o-mini");
  expect(app.shows("text:gpt-5-mini")).toBe(false);
  await app.press("text:gpt-4o-mini");
  await app.waitUntil(() => app.texts().some((t) => t === "OpenAI / gpt-4o-mini"));

  // Disabling the selected provider when no enabled provider is left hides
  // the chat model selector.
  await app.press("id:open-settings-dialog");
  await app.waitFor("id:settings-dialog");
  await app.press("id:settings-tab-providers");
  await app.waitFor("id:toggle-provider-openai");
  await app.press("id:toggle-provider-openai");
  await app.press("id:close-settings-dialog");
  await app.waitUntil(() => !app.shows("id:settings-dialog"));
  expect(app.shows("id:chat-model-select")).toBe(false);
});

test("filters model choices by text in chat and settings", async () => {
  const app = await open("..", WINDOW_READY);
  await app.press("id:open-settings-dialog");
  await app.waitFor("id:settings-dialog");
  await app.press("id:settings-tab-providers");
  await app.waitFor("id:provider-openai");
  await app.press("id:toggle-provider-openai");
  await app.press("id:toggle-provider-openai_resp");
  await app.press("id:provider-openai");
  await app.waitFor("id:provider-model-trigger");
  await app.press("id:close-settings-dialog");
  await app.waitUntil(() => !app.shows("id:settings-dialog"));

  // Chat model selector: typing filters the grouped model list.
  await app.waitFor("id:chat-model-select");
  await app.press("id:chat-model-trigger");
  await app.waitFor("id:chat-model-search");
  await app.waitFor("text:gpt-4o-mini");
  expect(app.texts()).toContain("OpenAIResp");
  await app.type("id:chat-model-search", "gpt-5");
  await app.waitUntil(() => !app.shows("text:gpt-4o-mini"));
  expect(app.shows("text:gpt-5-mini")).toBe(true);
  expect(app.shows("text:gpt-5")).toBe(true);
  expect(app.shows("text:gpt-4o")).toBe(false);
  await app.press("text:gpt-5-mini");
  await app.waitUntil(() => app.texts().some((t) => t === "OpenAIResp / gpt-5-mini"));

  // The query resets on each opening; a non-matching query shows the empty
  // message and Escape closes the list.
  await app.press("id:chat-model-trigger");
  await app.waitFor("id:chat-model-search");
  await app.waitFor("text:gpt-4o-mini");
  await app.type("id:chat-model-search", "zzz");
  await app.waitFor("text:一致するモデルがありません");
  expect(app.shows("text:gpt-4o-mini")).toBe(false);
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:chat-model-search"));

  // Settings general tab: the title and judge mini-model selectors also
  // filter by text.
  await app.press("id:open-settings-dialog");
  await app.waitFor("id:settings-dialog");
  await app.waitFor("id:title-model-trigger");
  await app.press("id:title-model-trigger");
  await app.waitFor("id:title-model-search");
  await app.waitFor("text:o3-mini");
  await app.type("id:title-model-search", "gpt-4");
  await app.waitUntil(() => !app.shows("text:gpt-5-mini"));
  expect(app.shows("text:gpt-4o-mini")).toBe(true);
  expect(app.shows("text:gpt-4o")).toBe(true);
  expect(app.shows("text:o3-mini")).toBe(false);
  await app.press("text:gpt-4o");
  await app.waitUntil(() => app.texts().some((t) => t.includes("OpenAI / gpt-4o")));

  await app.press("id:judge-model-trigger");
  await app.waitFor("id:judge-model-search");
  await app.waitFor("text:o3-mini");
  await app.type("id:judge-model-search", "o3");
  await app.waitUntil(() => !app.shows("text:gpt-4o-mini"));
  await app.press("text:o3-mini");
  await app.waitUntil(() => app.texts().some((t) => t.includes("OpenAI / o3-mini")));

  // Providers tab: the selected provider's model picker is a searchable
  // dropdown instead of an inline list.
  // The chat selection is OpenAIResp / gpt-5-mini, so its card is expanded.
  await app.press("id:settings-tab-providers");
  await app.waitFor("id:provider-model-trigger");
  await app.waitFor("text:gpt-5-mini");
  await app.press("id:provider-model-trigger");
  await app.waitFor("id:provider-model-search");
  await app.waitFor("text:gpt-5");
  await app.type("id:provider-model-search", "gpt-5");
  expect(app.value("id:provider-model-search")).toBe("gpt-5");
  expect(app.shows("text:gpt-5")).toBe(true);
  expect(app.shows("text:gpt-5-mini")).toBe(true);
  await app.press("text:gpt-5");
  await app.waitUntil(() => !app.shows("id:provider-model-search"));
  await app.waitUntil(() => app.texts().some((t) => t === "gpt-5"));
  await app.press("id:provider-model-trigger");
  await app.waitFor("id:provider-model-search");
  await app.type("id:provider-model-search", "zzz");
  await app.waitFor("text:一致するモデルがありません");
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:provider-model-search"));
  await app.press("id:close-settings-dialog");
  await app.waitUntil(() => !app.shows("id:settings-dialog"));
  await app.waitUntil(() => app.texts().some((t) => t === "OpenAIResp / gpt-5"));
});
