// End-to-end tests of the Rust root (`nsh test`): the Mock provider proposes
// creating `hello.txt`, and the user approves or rejects the diff.
import { expect, open, test } from "nsh/test";
import { exists, mkdir, readFile, rmdir, unlink } from "fs/promises";
import { homedir } from "os";

// The desktop layout needs a desktop-sized viewport (the headless default is
// phone-sized); tests run against the Windows temp folder.
const WINDOW = { width: 1280, height: 800 };

function makeWorkspace(name: string): string {
  const home = homedir().replace(/\\/g, "/");
  return `${home}/AppData/Local/Temp/harness-e2e-${name}-${Date.now()}-${Math.floor(Math.random() * 1_000_000)}`;
}

async function removeWorkspace(dir: string): Promise<void> {
  try {
    if (await exists(`${dir}/hello.txt`)) {
      await unlink(`${dir}/hello.txt`);
    }
  } catch {
    // Nothing to clean up.
  }
  try {
    await rmdir(dir);
  } catch {
    // Nothing to clean up.
  }
}

test("approves a proposed change and writes the file", async () => {
  const dir = makeWorkspace("approve");
  await mkdir(dir, { recursive: true });
  try {
    const app = await open(".", WINDOW);
    await app.type("id:workspace-input", dir);
    await app.submit("id:workspace-input");
    expect(app.value("id:workspace-input")).toContain(dir.split("/").pop()!);
    expect(app.texts().some((t) => t.includes("開いているフォルダ"))).toBe(false);
    expect(app.texts()).not.toContain("状態");

    await app.type("id:message-input", "hello.txt を作成して");
    await app.press("id:send");

    // Streaming text and the proposed diff. While the turn is active the
    // composer shows Stop instead of Send.
    await app.waitFor("id:approve");
    expect(app.texts().some((t) => t.includes("hello.txt を作成する提案をします"))).toBe(true);
    expect(app.texts()).toContain("承認待ち: 1 件");
    expect(app.shows("id:send")).toBe(false);
    expect(app.shows("id:stop")).toBe(true);

    // Nothing is written before approval.
    expect(await exists(`${dir}/hello.txt`)).toBe(false);

    await app.press("id:approve");
    await app.waitFor("text:変更を適用しました。完了です。");
    expect(await readFile(`${dir}/hello.txt`, "utf8")).toBe("Hello from harness!\n");
    expect(app.texts().some((t) => t.includes("hello.txt — 適用済み"))).toBe(true);
    // Once the turn is over the composer shows Send again.
    await app.waitFor("id:send");
    expect(app.shows("id:stop")).toBe(false);
  } finally {
    await removeWorkspace(dir);
  }
});

test("rejects a proposed change and leaves the workspace untouched", async () => {
  const dir = makeWorkspace("reject");
  await mkdir(dir, { recursive: true });
  try {
    const app = await open(".", WINDOW);
    await app.type("id:workspace-input", dir);
    await app.submit("id:workspace-input");

    await app.type("id:message-input", "hello.txt を作成して");
    await app.press("id:send");
    await app.waitFor("id:reject");

    await app.press("id:reject");
    await app.waitFor("text:変更は適用しませんでした。");
    expect(await exists(`${dir}/hello.txt`)).toBe(false);
    expect(app.texts().some((t) => t.includes("hello.txt — 拒否"))).toBe(true);
  } finally {
    await removeWorkspace(dir);
  }
});

test("approves a proposed command and shows its output", async () => {
  const dir = makeWorkspace("command");
  await mkdir(dir, { recursive: true });
  try {
    const app = await open(".", WINDOW);
    await app.type("id:workspace-input", dir);
    await app.submit("id:workspace-input");
    await app.type("id:message-input", "コマンドを実行して");
    await app.press("id:send");
    await app.waitFor("id:approve");
    expect(app.texts().some((t) => t.includes("$ echo mock-command-ok"))).toBe(true);

    await app.press("id:approve");
    await app.waitFor("text:コマンドを実行しました。完了です。");
    expect(app.texts().some((t) => t.includes("Command finished"))).toBe(true);
    expect(app.texts().some((t) => t.includes("mock-command-ok"))).toBe(true);
    expect(app.texts().some((t) => t.includes("$ echo mock-command-ok — 実行済み"))).toBe(true);
  } finally {
    await removeWorkspace(dir);
  }
});

test("rejects a proposed command without running it", async () => {
  const dir = makeWorkspace("command-reject");
  await mkdir(dir, { recursive: true });
  try {
    const app = await open(".", WINDOW);
    await app.type("id:workspace-input", dir);
    await app.submit("id:workspace-input");
    await app.type("id:message-input", "コマンドを実行して");
    await app.press("id:send");
    await app.waitFor("id:approve");

    await app.press("id:reject");
    await app.waitFor("text:変更は適用しませんでした。");
    expect(app.texts().some((t) => t.includes("$ echo mock-command-ok — 拒否"))).toBe(true);
    expect(app.texts().some((t) => t.includes("Command finished"))).toBe(false);
  } finally {
    await removeWorkspace(dir);
  }
});

test("settings dialog opens from the bottom of the sidebar with tabs", async () => {
  const app = await open(".", WINDOW);
  // The settings button sits at the bottom of the sidebar.
  const settingsButton = app.layout("id:open-settings-dialog");
  expect(settingsButton !== null).toBe(true);
  if (settingsButton) {
    expect(settingsButton.y).toBeGreaterThan(WINDOW.height - 120);
  }
  // Provider settings are no longer in the sidebar itself, and the old
  // "状態" section is gone.
  expect(app.shows("id:provider-mock")).toBe(false);
  expect(app.texts()).not.toContain("状態");
  expect(app.texts()).not.toContain("待機中");

  await app.press("id:open-settings-dialog");
  await app.waitFor("id:settings-dialog");
  // The general tab is shown first and holds the title-model setting.
  await app.waitFor("id:title-model-select");
  expect(app.texts()).toContain("セッションタイトル");
  expect(app.shows("id:provider-mock")).toBe(false);

  await app.press("id:settings-tab-providers");
  await app.waitFor("id:provider-mock");
  expect(app.shows("id:open-register-dialog")).toBe(true);
  expect(app.shows("id:title-model-select")).toBe(false);

  await app.press("id:settings-tab-general");
  await app.waitFor("id:title-model-select");

  await app.press("id:close-settings-dialog");
  await app.waitUntil(() => !app.shows("id:settings-dialog"));
});

test("manages titled system prompt segments and default toggles", async () => {
  const app = await open(".", WINDOW);
  await app.press("id:open-settings-dialog");
  await app.waitFor("id:settings-dialog");
  await app.press("id:settings-tab-system-prompt");
  await app.waitFor("id:system-prompt-title-input");

  // Default segments have titles and contents and start enabled.
  expect(app.texts()).toContain("基本の役割");
  expect(app.texts()).toContain("編集前の確認");
  expect(app.texts().filter((t) => t === "オフ").length).toBe(0);

  await app.press("id:toggle-default-segment-read-before-edit");
  await app.waitUntil(() => app.texts().filter((t) => t === "オフ").length === 1);
  await app.press("id:toggle-default-segment-read-before-edit");
  await app.waitUntil(() => app.texts().filter((t) => t === "オフ").length === 0);

  // Both title and content are required; empty input is ignored.
  await app.press("id:add-system-prompt-segment");
  expect(app.shows("id:remove-system-prompt-segment-0")).toBe(false);
  await app.type("id:system-prompt-title-input", "応答言語");
  await app.press("id:add-system-prompt-segment");
  expect(app.shows("id:remove-system-prompt-segment-0")).toBe(false);

  await app.type("id:system-prompt-content-input", "Reply in the user's language");
  await app.press("id:add-system-prompt-segment");
  await app.waitFor("id:remove-system-prompt-segment-0");
  expect(app.value("id:system-prompt-title-input")).toBe("");
  expect(app.value("id:system-prompt-content-input")).toBe("");
  expect(app.texts()).toContain("応答言語");
  expect(app.texts()).toContain("Reply in the user's language");

  await app.type("id:system-prompt-title-input", "質問控えめ");
  await app.type("id:system-prompt-content-input", "Don't ask too much");
  await app.press("id:add-system-prompt-segment");
  await app.waitFor("id:remove-system-prompt-segment-1");
  expect(app.texts()).toContain("質問控えめ");
  expect(app.texts()).toContain("Don't ask too much");

  // User segments can be toggled on/off too.
  await app.press("id:toggle-system-prompt-segment-0");
  await app.waitUntil(() => app.texts().filter((t) => t === "オフ").length === 1);
  await app.press("id:toggle-system-prompt-segment-0");
  await app.waitUntil(() => app.texts().filter((t) => t === "オフ").length === 0);

  // Keep a default segment off, then switch tabs and reopen settings.
  await app.press("id:toggle-default-segment-read-before-edit");
  await app.waitUntil(() => app.texts().filter((t) => t === "オフ").length === 1);
  await app.press("id:settings-tab-providers");
  await app.waitFor("id:provider-mock");
  await app.press("id:settings-tab-system-prompt");
  await app.waitFor("id:remove-system-prompt-segment-1");

  await app.press("id:close-settings-dialog");
  await app.waitUntil(() => !app.shows("id:settings-dialog"));
  await app.press("id:open-settings-dialog");
  await app.waitFor("id:settings-dialog");
  expect(app.shows("id:title-model-select")).toBe(true);
  await app.press("id:settings-tab-system-prompt");
  await app.waitFor("id:remove-system-prompt-segment-1");
  expect(app.texts()).toContain("応答言語");
  expect(app.texts()).toContain("質問控えめ");
  expect(app.texts().filter((t) => t === "オフ").length).toBe(1);

  // Removing the first leaves the second as segment 0.
  await app.press("id:remove-system-prompt-segment-0");
  await app.waitUntil(() => !app.shows("id:remove-system-prompt-segment-1"));
  expect(app.shows("id:remove-system-prompt-segment-0")).toBe(true);
  expect(app.texts()).toContain("質問控えめ");
  expect(app.texts()).not.toContain("応答言語");
  expect(app.texts()).not.toContain("Reply in the user's language");

  await app.press("id:toggle-default-segment-read-before-edit");
  await app.waitUntil(() => app.texts().filter((t) => t === "オフ").length === 0);

  await app.press("id:remove-system-prompt-segment-0");
  await app.waitUntil(() => !app.shows("id:remove-system-prompt-segment-0"));
  expect(
    app.texts().some((t) => t.includes("追加されたセグメントはありません。")),
  ).toBe(true);
});

test("registers providers and switches models", async () => {
  const app = await open(".", WINDOW);
  expect(app.shows("id:provider-name-input")).toBe(false);

  // Provider settings live in the settings dialog's "プロバイダー" tab.
  await app.press("id:open-settings-dialog");
  await app.waitFor("id:settings-dialog");
  await app.press("id:settings-tab-providers");
  await app.waitFor("id:provider-mock");

  // The registration form lives in a dialog that can be cancelled.
  await app.press("id:open-register-dialog");
  await app.waitFor("id:provider-name-input");
  // The dialog panel is centered in the window.
  const dialogLayout = app.layout("id:register-dialog");
  expect(dialogLayout !== null).toBe(true);
  if (dialogLayout) {
    expect(Math.abs(dialogLayout.x + dialogLayout.width / 2 - WINDOW.width / 2)).toBeLessThan(4);
    expect(Math.abs(dialogLayout.y + dialogLayout.height / 2 - WINDOW.height / 2)).toBeLessThan(4);
  }
  // Fetching models requires a base URL first.
  expect(app.texts()).toContain("モデルを取得");
  await app.press("id:fetch-models");
  await app.waitFor("text:エラー: ベースURLを入力してください");
  await app.press("id:cancel-register-provider");
  await app.waitUntil(() => !app.shows("id:provider-name-input"));
  expect(app.texts().some((t) => t.includes("Local Test"))).toBe(false);

  // An incomplete form shows an error inside the dialog and keeps it open.
  await app.press("id:open-register-dialog");
  await app.waitFor("id:register-provider");
  await app.press("id:register-provider");
  await app.waitFor("text:エラー: プロバイダ名を入力してください");
  expect(app.shows("id:provider-name-input")).toBe(true);

  // Register the first provider with two models; the dialog closes.
  await app.type("id:provider-name-input", "Local Test");
  await app.type("id:provider-base-url-input", "http://127.0.0.1:11434/v1");
  await app.type("id:provider-token-input", "test-token");
  await app.type("id:provider-models-input", "model-a, model-b");
  await app.waitFor("id:provider-api-trigger");
  expect(app.texts()).toContain("OpenAI Compatible");
  await app.press("id:provider-api-trigger");
  await app.waitFor("role:option[OpenAI Compatible]");
  await app.press("role:option[OpenAI Compatible]");
  await app.press("id:register-provider");
  await app.waitFor("text:model-a");
  await app.waitUntil(() => !app.shows("id:provider-name-input"));
  expect(app.texts()).toContain("model-b");
  await app.waitUntil(() => app.texts().some((t) => t.includes("Local Test / model-a")));
  expect(app.texts().some((t) => t.includes("OpenAI Compatible"))).toBe(true);

  // Switch the model.
  await app.press("id:model-1");
  await app.waitUntil(() => app.texts().some((t) => t.includes("Local Test / model-b")));

  // Register a second provider: it becomes selected with its first model.
  await app.press("id:open-register-dialog");
  await app.waitFor("id:provider-name-input");
  await app.type("id:provider-name-input", "Other");
  await app.type("id:provider-base-url-input", "https://api.example.com/v1");
  await app.type("id:provider-models-input", "other-1, other-2");
  await app.press("id:register-provider");
  await app.waitFor("text:other-1");
  await app.waitUntil(() => app.texts().some((t) => t.includes("Other / other-1")));

  // Switching back keeps a model the profile offers if it still fits,
  // otherwise falls back to its first model.
  await app.press("id:provider-profile-0");
  await app.waitUntil(() => app.texts().some((t) => t.includes("Local Test / model-a")));
  await app.press("id:model-1");
  await app.waitUntil(() => app.texts().some((t) => t.includes("Local Test / model-b")));

  // Mock hides the model switcher; returning restores model-b.
  await app.press("id:provider-mock");
  await app.waitUntil(() => app.texts().some((t) => t.includes("テスト・デモ用の応答を返します")));
  expect(app.shows("id:model-0")).toBe(false);
  await app.press("id:provider-profile-0");
  await app.waitUntil(() => app.texts().some((t) => t.includes("Local Test / model-b")));

  // Editing the selected provider: the dialog is prefilled, can rename and
  // switch the API flavor while keeping the selected model. Cancel changes
  // nothing.
  await app.press("id:edit-provider-0");
  await app.waitFor("id:provider-name-input");
  expect(app.value("id:provider-name-input")).toBe("Local Test");
  expect(app.value("id:provider-base-url-input")).toBe("http://127.0.0.1:11434/v1");
  expect(app.value("id:provider-models-input")).toBe("model-a, model-b");
  expect(app.texts()).toContain("保存");
  await app.press("id:cancel-register-provider");
  await app.waitUntil(() => !app.shows("id:provider-name-input"));
  expect(app.texts().some((t) => t.includes("Local Test / model-b"))).toBe(true);

  await app.press("id:edit-provider-0");
  await app.waitFor("id:provider-name-input");
  await app.clear("id:provider-name-input");
  await app.type("id:provider-name-input", "Local Edited");
  await app.press("id:register-provider");
  await app.waitUntil(() => !app.shows("id:provider-name-input"));
  await app.waitUntil(() => app.texts().some((t) => t.includes("Local Edited / model-b")));
  expect(app.texts().some((t) => t.includes("OpenAI Compatible"))).toBe(true);

  // Deleting asks for confirmation; cancelling returns to the edit dialog
  // with its fields intact.
  await app.press("id:edit-provider-0");
  await app.waitFor("id:provider-name-input");
  await app.press("id:delete-provider");
  await app.waitFor("id:confirm-delete-dialog");
  expect(app.texts().some((t) => t.includes("「Local Edited」を削除しますか？"))).toBe(true);
  expect(app.shows("id:provider-name-input")).toBe(false);
  await app.press("id:cancel-delete-provider");
  await app.waitFor("id:provider-name-input");
  expect(app.value("id:provider-name-input")).toBe("Local Edited");

  // Confirming deletes the selected provider and falls back to Mock.
  await app.press("id:delete-provider");
  await app.waitFor("id:confirm-delete-dialog");
  await app.press("id:confirm-delete-provider");
  await app.waitUntil(() => !app.shows("id:confirm-delete-dialog"));
  await app.waitUntil(() => app.texts().some((t) => t.includes("テスト・デモ用の応答を返します")));
  expect(app.texts().some((t) => t.includes("Local Edited"))).toBe(false);
  expect(app.texts().some((t) => t.includes("Other"))).toBe(true);
  expect(app.shows("id:provider-name-input")).toBe(false);
});

test("offers provider presets that fill the name and base URL", async () => {
  const app = await open(".", WINDOW);
  await app.press("id:open-settings-dialog");
  await app.waitFor("id:settings-dialog");
  await app.press("id:settings-tab-providers");
  await app.waitFor("id:provider-mock");
  await app.press("id:open-register-dialog");
  await app.waitFor("id:provider-name-input");
  await app.waitFor("id:provider-preset-trigger");
  await app.waitFor("id:provider-api-trigger");

  // Starts as Custom with an empty name and base URL.
  expect(app.texts()).toContain("カスタム");
  expect(app.texts()).toContain("OpenAI Compatible");
  expect(app.value("id:provider-name-input")).toBe("");
  expect(app.value("id:provider-base-url-input")).toBe("");

  // The dropdown lists every preset.
  await app.press("id:provider-preset-trigger");
  for (const label of [
    "OpenAI",
    "OpenCode",
    "OpenCode Go",
    "Ollama",
    "xAI",
    "Groq",
    "Qwen",
    "OpenRouter",
    "Vercel AI Gateway",
    "カスタム",
  ]) {
    await app.waitFor(`role:option[${label}]`);
  }
  await app.press("role:option[OpenAI]");
  await app.waitUntil(() => app.value("id:provider-name-input") === "OpenAI");
  expect(app.value("id:provider-base-url-input")).toBe("https://api.openai.com/v1");

  await app.press("id:provider-preset-trigger");
  await app.waitFor("role:option[OpenCode]");
  await app.press("role:option[OpenCode]");
  await app.waitUntil(() => app.value("id:provider-name-input") === "OpenCode");
  expect(app.value("id:provider-base-url-input")).toBe(
    "http://opencode.ai/inference/openai/v1",
  );

  await app.press("id:provider-preset-trigger");
  await app.waitFor("role:option[OpenCode Go]");
  await app.press("role:option[OpenCode Go]");
  await app.waitUntil(() => app.value("id:provider-name-input") === "OpenCode Go");
  expect(app.value("id:provider-base-url-input")).toBe(
    "https://opencode.ai/inference/go/openai/v1",
  );

  await app.press("id:provider-preset-trigger");
  await app.waitFor("role:option[Ollama]");
  await app.press("role:option[Ollama]");
  await app.waitUntil(() => app.value("id:provider-name-input") === "Ollama");
  expect(app.value("id:provider-base-url-input")).toBe("http://localhost:11434/v1");

  for (const [label, baseUrl] of [
    ["xAI", "https://api.x.ai/v1"],
    ["Groq", "https://api.groq.com/openai/v1"],
    ["Qwen", "https://dashscope-intl.aliyuncs.com/compatible-mode/v1"],
    ["OpenRouter", "https://openrouter.ai/api/v1"],
    ["Vercel AI Gateway", "https://ai-gateway.vercel.sh/v1"],
  ]) {
    await app.press("id:provider-preset-trigger");
    await app.waitFor(`role:option[${label}]`);
    await app.press(`role:option[${label}]`);
    await app.waitUntil(() => app.value("id:provider-name-input") === label);
    expect(app.value("id:provider-base-url-input")).toBe(baseUrl);
  }

  await app.press("id:provider-preset-trigger");
  await app.waitFor("role:option[カスタム]");
  await app.press("role:option[カスタム]");
  await app.waitUntil(() => app.value("id:provider-name-input") === "");
  expect(app.value("id:provider-base-url-input")).toBe("");

  // The API dropdown currently offers only OpenAI Compatible.
  await app.press("id:provider-api-trigger");
  await app.waitFor("role:option[OpenAI Compatible]");
  await app.press("role:option[OpenAI Compatible]");
  expect(app.texts()).toContain("OpenAI Compatible");

  // Registering with a preset keeps it and shows the unified API label.
  await app.press("id:provider-preset-trigger");
  await app.waitFor("role:option[OpenCode Go]");
  await app.press("role:option[OpenCode Go]");
  await app.type("id:provider-models-input", "glm-5");
  await app.press("id:register-provider");
  await app.waitUntil(() => app.texts().some((t) => t.includes("OpenCode Go / glm-5")));
  expect(
    app.texts().some((t) => t.includes("https://opencode.ai/inference/go/openai/v1")),
  ).toBe(true);
  expect(app.texts().some((t) => t.includes("OpenAI Compatible"))).toBe(true);
});

test("changes the model below the message input with provider groups", async () => {
  const app = await open(".", WINDOW);
  // The Mock provider has no model selector.
  expect(app.shows("id:chat-model-select")).toBe(false);

  // Register a provider with a short and a long model name.
  await app.press("id:open-settings-dialog");
  await app.waitFor("id:settings-dialog");
  await app.press("id:settings-tab-providers");
  await app.waitFor("id:provider-mock");
  await app.press("id:open-register-dialog");
  await app.waitFor("id:provider-name-input");
  await app.type("id:provider-name-input", "Chat Model");
  await app.type("id:provider-base-url-input", "http://127.0.0.1:11434/v1");
  await app.type("id:provider-models-input", "model-a, model-b-with-a-long-name");
  await app.press("id:register-provider");
  await app.waitFor("text:model-a");
  await app.press("id:close-settings-dialog");
  await app.waitUntil(() => !app.shows("id:settings-dialog"));

  // The model selector sits next to the message input, before Send.
  await app.waitFor("id:chat-model-select");
  expect(app.texts()).toContain("Chat Model / model-a");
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

  // The dropdown groups models under their provider and its width grows with
  // the selected provider/model label.
  await app.press("id:chat-model-trigger");
  await app.waitFor("text:model-b-with-a-long-name");
  expect(app.texts()).toContain("Chat Model");
  await app.press("text:model-b-with-a-long-name");
  await app.waitUntil(() =>
    app.texts().some((t) => t === "Chat Model / model-b-with-a-long-name"),
  );
  await app.waitUntil(() => {
    const layout = app.layout("id:chat-model-select");
    return layout !== null && layout.width > initialWidth + 10;
  });

  // Register a second provider; both provider groups appear in the selector.
  await app.press("id:open-settings-dialog");
  await app.waitFor("id:settings-dialog");
  await app.press("id:settings-tab-providers");
  await app.waitUntil(() =>
    app.texts().some((t) => t.includes("Chat Model / model-b-with-a-long-name")),
  );
  await app.press("id:open-register-dialog");
  await app.waitFor("id:provider-name-input");
  await app.type("id:provider-name-input", "Other");
  await app.type("id:provider-base-url-input", "https://api.example.com/v1");
  await app.type("id:provider-models-input", "other-1, other-2");
  await app.press("id:register-provider");
  await app.waitFor("text:other-1");
  await app.press("id:close-settings-dialog");
  await app.waitUntil(() => !app.shows("id:settings-dialog"));

  await app.waitUntil(() => app.texts().some((t) => t === "Other / other-1"));
  await app.press("id:chat-model-trigger");
  await app.waitUntil(() => app.texts().includes("Chat Model") && app.texts().includes("Other"));
  await app.press("text:model-a");
  await app.waitUntil(() => app.texts().some((t) => t === "Chat Model / model-a"));

  // Switching provider + model from the chat selector updates settings too.
  await app.press("id:open-settings-dialog");
  await app.waitFor("id:settings-dialog");
  await app.press("id:settings-tab-providers");
  await app.waitUntil(() => app.texts().some((t) => t.includes("Chat Model / model-a")));
});

test("toggles registered providers on and off", async () => {
  const app = await open(".", WINDOW);
  await app.press("id:open-settings-dialog");
  await app.waitFor("id:settings-dialog");
  await app.press("id:settings-tab-providers");
  await app.waitFor("id:provider-mock");

  // Register two providers; the second one ends up selected.
  for (const [name, models] of [
    ["Alpha", "alpha-1, alpha-2"],
    ["Beta", "beta-1"],
  ]) {
    await app.press("id:open-register-dialog");
    await app.waitFor("id:provider-name-input");
    await app.type("id:provider-name-input", name);
    await app.type("id:provider-base-url-input", "https://api.example.com/v1");
    await app.type("id:provider-models-input", models);
    await app.press("id:register-provider");
    await app.waitUntil(() => !app.shows("id:provider-name-input"));
  }
  await app.waitFor("id:toggle-provider-0");
  await app.waitFor("id:toggle-provider-1");
  await app.waitUntil(() => app.texts().some((t) => t.includes("Beta / beta-1")));

  // Turning the selected provider off clears the selection (Mock in
  // headless tests) and removes it from the chat model selector.
  await app.press("id:toggle-provider-1");
  await app.waitUntil(() =>
    app.texts().some((t) => t.includes("テスト・デモ用の応答を返します")),
  );
  await app.press("id:close-settings-dialog");
  await app.waitUntil(() => !app.shows("id:settings-dialog"));
  await app.waitFor("id:chat-model-select");
  expect(app.texts()).toContain("モデルを選択");
  await app.press("id:chat-model-trigger");
  await app.waitFor("text:alpha-1");
  expect(app.shows("text:beta-1")).toBe(false);
  await app.press("text:alpha-1");
  await app.waitUntil(() => app.texts().some((t) => t === "Alpha / alpha-1"));

  // The disabled provider is also absent from the mini-model selectors.
  await app.press("id:open-settings-dialog");
  await app.waitFor("id:settings-dialog");
  await app.waitFor("id:title-model-trigger");
  await app.press("id:title-model-trigger");
  await app.waitFor("text:alpha-2");
  expect(app.shows("text:beta-1")).toBe(false);
  await app.press("text:alpha-2");
  await app.waitUntil(() => app.texts().some((t) => t.includes("Alpha / alpha-2")));

  // Re-enabling Beta makes it selectable again without changing the
  // current selection.
  await app.press("id:settings-tab-providers");
  await app.waitFor("id:toggle-provider-1");
  expect(app.texts().some((t) => t.includes("Alpha / alpha-1"))).toBe(true);
  await app.press("id:toggle-provider-1");
  await app.press("id:close-settings-dialog");
  await app.waitUntil(() => !app.shows("id:settings-dialog"));
  await app.press("id:chat-model-trigger");
  await app.waitFor("text:beta-1");
  await app.press("text:beta-1");
  await app.waitUntil(() => app.texts().some((t) => t === "Beta / beta-1"));

  // Turning off a non-selected provider keeps the current selection and
  // removes that provider's models from the selector.
  await app.press("id:open-settings-dialog");
  await app.waitFor("id:settings-dialog");
  await app.press("id:settings-tab-providers");
  await app.waitFor("id:toggle-provider-0");
  await app.press("id:toggle-provider-0");
  await app.waitUntil(() => app.texts().some((t) => t.includes("Beta / beta-1")));
  await app.press("id:close-settings-dialog");
  await app.waitUntil(() => !app.shows("id:settings-dialog"));
  await app.press("id:chat-model-trigger");
  await app.waitFor("text:beta-1");
  expect(app.shows("text:alpha-1")).toBe(false);
  await app.press("text:beta-1");
  await app.waitUntil(() => app.texts().some((t) => t === "Beta / beta-1"));

  // Disabling the selected provider when no enabled provider is left hides
  // the model selector again; re-enabling Alpha restores it.
  await app.press("id:open-settings-dialog");
  await app.waitFor("id:settings-dialog");
  await app.press("id:settings-tab-providers");
  await app.waitFor("id:toggle-provider-1");
  await app.press("id:toggle-provider-1");
  await app.waitUntil(() =>
    app.texts().some((t) => t.includes("テスト・デモ用の応答を返します")),
  );
  await app.press("id:close-settings-dialog");
  await app.waitUntil(() => !app.shows("id:settings-dialog"));
  expect(app.shows("id:chat-model-select")).toBe(false);
  await app.press("id:open-settings-dialog");
  await app.waitFor("id:settings-dialog");
  await app.press("id:settings-tab-providers");
  await app.waitFor("id:toggle-provider-0");
  await app.press("id:toggle-provider-0");
  await app.press("id:close-settings-dialog");
  await app.waitUntil(() => !app.shows("id:settings-dialog"));
  await app.waitFor("id:chat-model-select");
  await app.press("id:chat-model-trigger");
  await app.waitFor("text:alpha-1");
  expect(app.shows("text:beta-1")).toBe(false);
});

test("filters model choices by text in chat and settings", async () => {
  const app = await open(".", WINDOW);
  await app.press("id:open-settings-dialog");
  await app.waitFor("id:settings-dialog");
  await app.press("id:settings-tab-providers");
  await app.waitFor("id:provider-mock");

  for (const [name, models] of [
    ["Picker", "alpha-one, alpha-two, beta-one"],
    ["Other", "delta-one"],
  ]) {
    await app.press("id:open-register-dialog");
    await app.waitFor("id:provider-name-input");
    await app.type("id:provider-name-input", name);
    await app.type("id:provider-base-url-input", "https://api.example.com/v1");
    await app.type("id:provider-models-input", models);
    await app.press("id:register-provider");
    await app.waitUntil(() => !app.shows("id:provider-name-input"));
  }
  await app.press("id:close-settings-dialog");
  await app.waitUntil(() => !app.shows("id:settings-dialog"));

  // Chat model selector: typing filters the grouped model list.
  await app.waitFor("id:chat-model-select");
  await app.press("id:chat-model-trigger");
  await app.waitFor("id:chat-model-search");
  await app.waitFor("text:alpha-one");
  expect(app.texts()).toContain("Other");
  await app.type("id:chat-model-search", "beta");
  await app.waitUntil(() => !app.shows("text:alpha-one"));
  expect(app.shows("text:beta-one")).toBe(true);
  expect(app.shows("text:delta-one")).toBe(false);
  await app.press("text:beta-one");
  await app.waitUntil(() => app.texts().some((t) => t === "Picker / beta-one"));

  // The query resets on each opening; a non-matching query shows the empty
  // message and Escape closes the list.
  await app.press("id:chat-model-trigger");
  await app.waitFor("id:chat-model-search");
  await app.waitFor("text:alpha-one");
  await app.type("id:chat-model-search", "zzz");
  await app.waitFor("text:一致するモデルがありません");
  expect(app.shows("text:alpha-one")).toBe(false);
  await app.keyboard.press("escape");
  await app.waitUntil(() => !app.shows("id:chat-model-search"));

  // Settings general tab: the title and judge mini-model selectors also
  // filter by text.
  await app.press("id:open-settings-dialog");
  await app.waitFor("id:settings-dialog");
  await app.waitFor("id:title-model-trigger");
  await app.press("id:title-model-trigger");
  await app.waitFor("id:title-model-search");
  await app.waitFor("text:beta-one");
  await app.type("id:title-model-search", "alpha");
  await app.waitUntil(() => !app.shows("text:beta-one"));
  expect(app.shows("text:alpha-one")).toBe(true);
  expect(app.shows("text:alpha-two")).toBe(true);
  expect(app.shows("text:delta-one")).toBe(false);
  await app.press("text:alpha-two");
  await app.waitUntil(() => app.texts().some((t) => t.includes("Picker / alpha-two")));

  await app.press("id:judge-model-trigger");
  await app.waitFor("id:judge-model-search");
  await app.waitFor("text:delta-one");
  await app.type("id:judge-model-search", "delta");
  await app.waitUntil(() => !app.shows("text:alpha-one"));
  await app.press("text:delta-one");
  await app.waitUntil(() => app.texts().some((t) => t.includes("Other / delta-one")));

  // Providers tab: the model list filters by text while keeping each
  // model's original index for selection.
  await app.press("id:settings-tab-providers");
  await app.waitFor("id:provider-model-filter-input");
  await app.waitUntil(() => app.texts().some((t) => t.includes("Picker / beta-one")));
  await app.type("id:provider-model-filter-input", "alpha");
  expect(app.value("id:provider-model-filter-input")).toBe("alpha");
  await app.waitUntil(() => !app.shows("text:beta-one"));
  expect(app.shows("text:alpha-one")).toBe(true);
  expect(app.shows("text:alpha-two")).toBe(true);
  await app.press("id:model-0");
  await app.waitUntil(() => app.texts().some((t) => t.includes("Picker / alpha-one")));
  await app.clear("id:provider-model-filter-input");
  await app.waitFor("text:beta-one");
  await app.type("id:provider-model-filter-input", "zzz");
  await app.waitFor("text:一致するモデルがありません");
});

test("switches between Action and Chat modes next to the model selector", async () => {
  const dir = makeWorkspace("modes");
  await mkdir(dir, { recursive: true });
  try {
    const app = await open(".", WINDOW);
    await app.type("id:workspace-input", dir);
    await app.submit("id:workspace-input");
    await app.waitFor("id:chat-mode-action");
    await app.waitFor("id:chat-mode-chat");
    expect(app.texts()).toContain("Action");
    expect(app.texts()).toContain("Chat");

    // Chat mode sends without tools, so no proposal is made.
    await app.press("id:chat-mode-chat");
    await app.type("id:message-input", "hello.txt を作成して");
    await app.press("id:send");
    await app.waitUntil(() =>
      app.texts().some((t) => t.includes("Chat モードのためツールは使用しません。")),
    );
    await app.waitFor("id:send");
    expect(app.shows("id:approve")).toBe(false);
    expect(await exists(`${dir}/hello.txt`)).toBe(false);

    // Switching back to Action restores the tool catalog and proposals.
    await app.press("id:chat-mode-action");
    await app.type("id:message-input", "hello.txt を作成して");
    await app.press("id:send");
    await app.waitFor("id:approve");
  } finally {
    await removeWorkspace(dir);
  }
});

test("configures the mini models for session titles and approval judgement", async () => {
  const app = await open(".", WINDOW);
  await app.press("id:open-settings-dialog");
  await app.waitFor("id:settings-dialog");
  await app.waitFor("id:title-model-trigger");
  await app.waitFor("id:judge-model-trigger");
  expect(app.texts()).toContain("使用しない（先頭のメッセージから生成）");
  expect(app.texts()).toContain("未設定（手動承認へフォールバック）");

  // Register a provider with two models to choose helper models from.
  await app.press("id:settings-tab-providers");
  await app.waitFor("id:provider-mock");
  await app.press("id:open-register-dialog");
  await app.waitFor("id:provider-name-input");
  await app.type("id:provider-name-input", "Title Provider");
  await app.type("id:provider-base-url-input", "http://127.0.0.1:11434/v1");
  await app.type("id:provider-models-input", "mini-1, mini-2");
  await app.press("id:register-provider");
  await app.waitFor("text:mini-1");
  await app.press("id:settings-tab-general");
  await app.waitFor("id:title-model-trigger");

  // Select the title model from the provider-grouped dropdown.
  await app.press("id:title-model-trigger");
  await app.waitFor("text:mini-2");
  expect(app.texts()).toContain("Title Provider");
  await app.press("text:mini-2");
  await app.waitUntil(() =>
    app.texts().some((t) => t === "Title Provider / mini-2"),
  );

  // Select the approval judgement model too.
  await app.press("id:judge-model-trigger");
  await app.waitFor("text:mini-1");
  await app.press("text:mini-1");
  await app.waitUntil(() =>
    app.texts().some((t) => t === "Title Provider / mini-1"),
  );

  // Both settings survive closing and reopening the settings dialog.
  await app.press("id:close-settings-dialog");
  await app.waitUntil(() => !app.shows("id:settings-dialog"));
  await app.press("id:open-settings-dialog");
  await app.waitFor("id:settings-dialog");
  await app.waitFor("id:title-model-trigger");
  await app.waitFor("id:judge-model-trigger");
  expect(app.texts()).toContain("Title Provider / mini-2");
  expect(app.texts()).toContain("Title Provider / mini-1");

  // Selecting the unset options restores the fallback behavior.
  await app.press("id:title-model-trigger");
  await app.waitFor("role:option[使用しない（先頭のメッセージから生成）]");
  await app.press("role:option[使用しない（先頭のメッセージから生成）]");
  await app.waitUntil(() =>
    app.texts().some((t) => t === "使用しない（先頭のメッセージから生成）"),
  );
  await app.press("id:judge-model-trigger");
  await app.waitFor("role:option[未設定（手動承認へフォールバック）]");
  await app.press("role:option[未設定（手動承認へフォールバック）]");
  await app.waitUntil(() =>
    app.texts().some((t) => t === "未設定（手動承認へフォールバック）"),
  );
});

test("switches approval policy between manual, auto and full access", async () => {
  const dir = makeWorkspace("approval-policy");
  await mkdir(dir, { recursive: true });
  try {
    const app = await open(".", WINDOW);
    await app.type("id:workspace-input", dir);
    await app.submit("id:workspace-input");
    await app.waitFor("id:approval-policy-trigger");
    expect(app.texts()).toContain("手動承認");

    // Auto without a judgement model falls back to manual approval.
    await app.press("id:approval-policy-trigger");
    await app.waitFor("role:option[自動判断]");
    await app.press("role:option[自動判断]");
    await app.waitUntil(() => app.texts().filter((t) => t === "自動判断").length === 1);
    await app.type("id:message-input", "hello.txt を作成して");
    await app.press("id:send");
    await app.waitFor("id:approve");
    await app.press("id:reject");
    await app.waitFor("text:変更は適用しませんでした。");
    expect(await exists(`${dir}/hello.txt`)).toBe(false);

    // Full access approves proposals immediately without a pending UI.
    await app.press("id:approval-policy-trigger");
    await app.waitFor("role:option[フルアクセス]");
    await app.press("role:option[フルアクセス]");
    await app.waitUntil(() => app.texts().filter((t) => t === "フルアクセス").length === 1);
    await app.type("id:message-input", "hello.txt を作成して");
    await app.press("id:send");
    await app.waitFor("text:変更を適用しました。完了です。");
    expect(await readFile(`${dir}/hello.txt`, "utf8")).toBe("Hello from harness!\n");
    expect(app.shows("id:approve")).toBe(false);
    await app.waitFor("id:send");
  } finally {
    await removeWorkspace(dir);
  }
});

test("shows estimated context usage at the bottom of the review pane", async () => {
  const app = await open(".", WINDOW);
  await app.waitFor("id:context-usage");
  expect(app.texts()).toContain("コンテキスト");
  expect(app.texts().some((t) => /^\d+%$/.test(t))).toBe(true);
  expect(app.texts().some((t) => t.includes("推定") && t.includes("128k"))).toBe(true);

  const usage = app.layout("id:context-usage");
  expect(usage !== null).toBe(true);
  if (usage) {
    expect(usage.y + usage.height).toBeGreaterThan(WINDOW.height - 8);
  }

  // The footer stays pinned to the bottom when the workspace changes.
  const dir = makeWorkspace("context");
  await mkdir(dir, { recursive: true });
  try {
    await app.type("id:workspace-input", dir);
    await app.submit("id:workspace-input");
    await app.waitFor("id:context-usage");
    const after = app.layout("id:context-usage");
    expect(after !== null).toBe(true);
    if (after) {
      expect(after.y + after.height).toBeGreaterThan(WINDOW.height - 8);
    }
  } finally {
    await removeWorkspace(dir);
  }
});

test("compresses older messages into a summary and keeps recent ones", async () => {
  const dir = makeWorkspace("compact");
  await mkdir(dir, { recursive: true });
  try {
    const app = await open(".", WINDOW);
    await app.type("id:workspace-input", dir);
    await app.submit("id:workspace-input");

    // First turn: a file proposal (4 messages once completed).
    const first =
      "hello.txt を作成して、そのあと内容を確認して、さらに追加の作業もお願いしたい";
    await app.type("id:message-input", first);
    await app.press("id:send");
    await app.waitFor("id:approve");
    await app.press("id:approve");
    await app.waitFor("text:変更を適用しました。完了です。");
    await app.waitFor("id:send");

    // Second turn: provides enough messages to compress and a recent turn
    // that should be kept verbatim.
    await app.type("id:message-input", "コマンドを実行して");
    await app.press("id:send");
    await app.waitFor("id:approve");
    await app.press("id:reject");
    await app.waitFor("text:変更は適用しませんでした。");
    await app.waitFor("id:send");
    expect(app.texts().some((t) => t.includes("さらに追加の作業もお願いしたい"))).toBe(true);

    await app.press("id:compact-context");
    await app.waitFor("text:会話の要約");
    await app.waitFor("text:（Mock の要約）これまでの会話の要約です。");
    await app.waitFor("id:send");

    // Older messages were replaced by the summary; the recent messages
    // remain in the thread.
    expect(app.texts()).toContain("コマンドを実行して");
    expect(app.texts().some((t) => t.includes("さらに追加の作業もお願いしたい"))).toBe(false);
  } finally {
    await removeWorkspace(dir);
  }
});

test("configures automatic compression in the general settings tab", async () => {
  const app = await open(".", WINDOW);
  await app.press("id:open-settings-dialog");
  await app.waitFor("id:settings-dialog");
  await app.waitFor("id:toggle-auto-compact");
  expect(app.texts()).toContain("自動圧縮");
  expect(app.texts().filter((t) => t === "オン").length).toBe(1);
  await app.press("id:toggle-auto-compact");
  await app.waitUntil(() => app.texts().filter((t) => t === "オフ").length === 1);
  await app.press("id:close-settings-dialog");
  await app.waitUntil(() => !app.shows("id:settings-dialog"));

  await app.press("id:open-settings-dialog");
  await app.waitFor("id:settings-dialog");
  await app.waitFor("id:toggle-auto-compact");
  expect(app.texts().filter((t) => t === "オフ").length).toBe(1);
  await app.press("id:toggle-auto-compact");
  await app.waitUntil(() => app.texts().filter((t) => t === "オン").length === 1);
});

test("reports when there is nothing to compress", async () => {
  const app = await open(".", WINDOW);
  await app.press("id:compact-context");
  await app.waitFor("text:エラー: 圧縮できる会話がありません。");
});

test("inserts a newline with Shift+Enter and sends with Enter by default", async () => {
  const dir = makeWorkspace("send-key-default");
  await mkdir(dir, { recursive: true });
  try {
    const app = await open(".", WINDOW);
    await app.type("id:workspace-input", dir);
    await app.submit("id:workspace-input");
    await app.waitFor("id:message-input");

    // Shift+Enter inserts a line break into the composer.
    await app.type("id:message-input", "hello.txt を作成して");
    await app.keyboard.press("shift+enter");
    await app.type("id:message-input", "二行目も含める");
    await app.waitUntil(
      () => app.value("id:message-input") === "hello.txt を作成して\n二行目も含める",
    );
    expect(app.shows("id:approve")).toBe(false);

    // Plain Enter sends the multiline message.
    await app.keyboard.press("enter");
    await app.waitFor("id:approve");
    expect(app.value("id:message-input")).toBe("");
    expect(app.texts().some((t) => t.includes("二行目も含める"))).toBe(true);

    await app.press("id:reject");
    await app.waitFor("text:変更は適用しませんでした。");
  } finally {
    await removeWorkspace(dir);
  }
});

test("switches to Ctrl+Enter sending from the general settings tab", async () => {
  const dir = makeWorkspace("send-key-ctrl");
  await mkdir(dir, { recursive: true });
  try {
    const app = await open(".", WINDOW);
    await app.press("id:open-settings-dialog");
    await app.waitFor("id:settings-dialog");
    await app.waitFor("id:send-key-trigger");
    expect(app.texts()).toContain("Enterで送信（デフォルト）");

    await app.press("id:send-key-trigger");
    await app.waitFor("role:option[Enter+Ctrlで送信]");
    await app.press("role:option[Enter+Ctrlで送信]");
    await app.waitUntil(() => app.texts().includes("Enter+Ctrlで送信"));
    await app.press("id:close-settings-dialog");
    await app.waitUntil(() => !app.shows("id:settings-dialog"));

    // The setting survives closing and reopening the settings dialog.
    await app.press("id:open-settings-dialog");
    await app.waitFor("id:settings-dialog");
    await app.waitFor("id:send-key-trigger");
    expect(app.texts().some((t) => t === "Enter+Ctrlで送信")).toBe(true);
    await app.press("id:close-settings-dialog");
    await app.waitUntil(() => !app.shows("id:settings-dialog"));

    await app.type("id:workspace-input", dir);
    await app.submit("id:workspace-input");
    await app.waitFor("id:message-input");

    // Plain Enter inserts a newline instead of sending.
    await app.type("id:message-input", "hello.txt を作成して");
    await app.keyboard.press("enter");
    await app.waitUntil(() => app.value("id:message-input") === "hello.txt を作成して\n");
    expect(app.shows("id:approve")).toBe(false);
    await app.type("id:message-input", "二行目も含める");
    expect(app.value("id:message-input")).toBe("hello.txt を作成して\n二行目も含める");

    // Ctrl+Enter sends.
    await app.keyboard.press("ctrl+enter");
    await app.waitFor("id:approve");
    expect(app.value("id:message-input")).toBe("");
    await app.press("id:reject");
    await app.waitFor("text:変更は適用しませんでした。");

    // Switching back to Enter restores Enter-to-send.
    await app.press("id:open-settings-dialog");
    await app.waitFor("id:settings-dialog");
    await app.waitFor("id:send-key-trigger");
    await app.press("id:send-key-trigger");
    await app.waitFor("role:option[Enterで送信（デフォルト）]");
    await app.press("role:option[Enterで送信（デフォルト）]");
    await app.waitUntil(() => app.texts().includes("Enterで送信（デフォルト）"));
    await app.press("id:close-settings-dialog");
    await app.waitUntil(() => !app.shows("id:settings-dialog"));

    await app.type("id:message-input", "hello.txt を作成して");
    await app.keyboard.press("enter");
    await app.waitFor("id:approve");
    expect(app.value("id:message-input")).toBe("");
    await app.press("id:reject");
    await app.waitFor("text:変更は適用しませんでした。");
  } finally {
    await removeWorkspace(dir);
  }
});

test("switches the app theme between system, light and dark", async () => {
  const app = await open(".", { ...WINDOW, colorScheme: "dark" });
  await app.press("id:open-settings-dialog");
  await app.waitFor("id:settings-dialog");
  await app.waitFor("id:theme-trigger");

  // Default is System: the app follows the dark system appearance.
  expect(app.texts()).toContain("システム");
  const systemDark = app.viewStyle("id:settings-dialog")?.backgroundColor;
  expect(systemDark).toBeDefined();

  // Light changes the background to the light theme.
  await app.press("id:theme-trigger");
  await app.waitFor("role:option[ライト]");
  await app.press("role:option[ライト]");
  await app.waitUntil(
    () => app.viewStyle("id:settings-dialog")?.backgroundColor !== systemDark,
  );
  const light = app.viewStyle("id:settings-dialog")?.backgroundColor;
  expect(light).toBeDefined();

  // Dark uses the dark theme even when the system is light.
  await app.setColorScheme("light");
  await app.press("id:theme-trigger");
  await app.waitFor("role:option[ダーク]");
  await app.press("role:option[ダーク]");
  await app.waitUntil(
    () => app.viewStyle("id:settings-dialog")?.backgroundColor === systemDark,
  );

  // The setting survives closing and reopening the settings dialog.
  await app.press("id:close-settings-dialog");
  await app.waitUntil(() => !app.shows("id:settings-dialog"));
  await app.press("id:open-settings-dialog");
  await app.waitFor("id:settings-dialog");
  await app.waitFor("id:theme-trigger");
  expect(app.texts().some((t) => t === "ダーク")).toBe(true);
  expect(app.viewStyle("id:settings-dialog")?.backgroundColor).toBe(systemDark);

  // System follows the OS appearance again (currently light).
  await app.press("id:theme-trigger");
  await app.waitFor("role:option[システム]");
  await app.press("role:option[システム]");
  await app.waitUntil(
    () => app.viewStyle("id:settings-dialog")?.backgroundColor === light,
  );
  await app.setColorScheme("dark");
  await app.waitUntil(
    () => app.viewStyle("id:settings-dialog")?.backgroundColor === systemDark,
  );
  await app.setColorScheme("light");
  await app.waitUntil(
    () => app.viewStyle("id:settings-dialog")?.backgroundColor === light,
  );
});

test("deletes sessions with confirmation", async () => {
  const dir = makeWorkspace("delete-session");
  await mkdir(dir, { recursive: true });
  try {
    const app = await open(".", WINDOW);
    await app.type("id:workspace-input", dir);
    await app.submit("id:workspace-input");
    await app.waitFor("id:session-0");

    // Give the first session a title and some conversation history.
    await app.type("id:message-input", "hello.txt を作成して");
    await app.press("id:send");
    await app.waitFor("id:approve");
    await app.press("id:reject");
    await app.waitFor("text:変更は適用しませんでした。");
    await app.waitFor("id:send");

    // A new conversation creates a second session at index 0.
    await app.press("id:new-conversation");
    await app.waitFor("id:session-1");

    // Cancelling the confirmation keeps the session.
    await app.press("id:delete-session-1");
    await app.waitFor("id:confirm-delete-session-dialog");
    expect(
      app.texts().some((t) => t.includes("「hello.txt を作成して」を削除しますか？")),
    ).toBe(true);
    await app.press("id:cancel-delete-session");
    await app.waitUntil(() => !app.shows("id:confirm-delete-session-dialog"));
    expect(app.shows("id:session-1")).toBe(true);

    // Deleting a non-active session removes it and keeps the active one.
    await app.press("id:delete-session-1");
    await app.waitFor("id:confirm-delete-session-dialog");
    await app.press("id:confirm-delete-session");
    await app.waitUntil(() => !app.shows("id:confirm-delete-session-dialog"));
    await app.waitUntil(() => !app.shows("id:session-1"));
    expect(app.shows("id:session-0")).toBe(true);

    // Prepare two sessions again, then delete the active empty session:
    // the remaining session becomes active and its conversation shows.
    await app.type("id:message-input", "hello.txt を作成して");
    await app.press("id:send");
    await app.waitFor("id:approve");
    await app.press("id:reject");
    await app.waitFor("text:変更は適用しませんでした。");
    await app.waitFor("id:send");
    await app.press("id:new-conversation");
    await app.waitFor("id:session-1");
    await app.press("id:delete-session-0");
    await app.waitFor("id:confirm-delete-session-dialog");
    await app.press("id:confirm-delete-session");
    await app.waitUntil(() => !app.shows("id:confirm-delete-session-dialog"));
    await app.waitUntil(() => !app.shows("id:session-1"));
    expect(app.shows("id:session-0")).toBe(true);
    await app.waitUntil(() => app.texts().includes("変更は適用しませんでした。"));
    expect(app.value("id:workspace-input")).toContain(dir.split("/").pop()!);

    // Deleting the last session shows the empty-session state.
    await app.press("id:delete-session-0");
    await app.waitFor("id:confirm-delete-session-dialog");
    await app.press("id:confirm-delete-session");
    await app.waitUntil(() => !app.shows("id:confirm-delete-session-dialog"));
    await app.waitUntil(() => !app.shows("id:session-0"));
    await app.waitFor("text:まだセッションがありません");
    await app.waitFor("text:メッセージを入力して、エージェントに依頼してください。");
    expect(app.value("id:workspace-input")).toBe("");
  } finally {
    await removeWorkspace(dir);
  }
});

test("asks for a workspace before sending", async () => {
  const app = await open(".", WINDOW);
  await app.type("id:message-input", "こんにちは");
  await app.press("id:send");
  await app.waitFor("text:エラー: 先にワークスペースを開いてください。");
});

test("stopping while awaiting approval rejects the proposal", async () => {
  const dir = makeWorkspace("stop");
  await mkdir(dir, { recursive: true });
  try {
    const app = await open(".", WINDOW);
    await app.type("id:workspace-input", dir);
    await app.submit("id:workspace-input");
    await app.type("id:message-input", "hello.txt を作成して");
    await app.press("id:send");
    await app.waitFor("id:approve");

    await app.press("id:stop");
    await app.waitFor("text:承認待ちの変更はありません。");
    expect(app.texts().some((t) => t.includes("hello.txt — 拒否"))).toBe(true);
    expect(await exists(`${dir}/hello.txt`)).toBe(false);

    // The conversation stays valid: the next message still gets a proposal.
    await app.type("id:message-input", "もう一度");
    await app.press("id:send");
    await app.waitFor("id:approve");
  } finally {
    await removeWorkspace(dir);
  }
});

test("lists sessions in the sidebar and switches folders and sessions", async () => {
  const dirA = makeWorkspace("sessions-a");
  const dirB = makeWorkspace("sessions-b");
  await mkdir(dirA, { recursive: true });
  await mkdir(dirB, { recursive: true });
  const folderA = dirA.split("/").pop()!;
  const folderB = dirB.split("/").pop()!;
  try {
    const app = await open(".", WINDOW);
    expect(app.texts()).toContain("まだセッションがありません");

    // Opening a workspace creates a session linked to that folder.
    await app.type("id:workspace-input", dirA);
    await app.submit("id:workspace-input");
    await app.waitFor("id:session-0");
    expect(app.texts()).toContain("新しい会話");
    expect(app.texts()).toContain(folderA);

    // The first user message becomes the sidebar title.
    await app.type("id:message-input", "hello.txt を作成して");
    await app.press("id:send");
    await app.waitFor("id:approve");
    await app.waitUntil(() => app.texts().includes("hello.txt を作成して"));
    expect(app.texts()).toContain("承認して適用");

    // A new conversation creates a second session in the same folder.
    await app.press("id:new-conversation");
    await app.waitFor("text:メッセージを入力して、エージェントに依頼してください。");
    await app.waitFor("id:session-1");
    expect(app.texts()).toContain("承認待ちの変更はありません。");

    await app.type("id:message-input", "コマンドを実行して");
    await app.press("id:send");
    await app.waitFor("id:approve");
    await app.waitUntil(() => app.texts().includes("コマンドを実行して"));
    expect(app.texts()).toContain("承認して実行");

    // Selecting the older session restores its proposal and workspace.
    await app.press("id:session-1");
    await app.waitUntil(() => app.texts().includes("承認して適用"));
    expect(app.texts().some((t) => t.includes("承認して実行"))).toBe(false);

    // Opening another folder creates a session for it; reopening the first
    // folder reuses its existing session.
    await app.clear("id:workspace-input");
    await app.type("id:workspace-input", dirB);
    await app.submit("id:workspace-input");
    await app.waitFor("text:承認待ちの変更はありません。");
    expect(app.texts()).toContain(folderB);
    expect(app.texts()).toContain("新しい会話");

    await app.clear("id:workspace-input");
    await app.type("id:workspace-input", dirA);
    await app.submit("id:workspace-input");
    await app.waitFor("id:approve");
    await app.waitUntil(() => app.texts().includes("承認して実行"));
    expect(app.texts()).toContain(folderA);
  } finally {
    await removeWorkspace(dirA);
    await removeWorkspace(dirB);
  }
});

test("new conversation clears the thread and proposals", async () => {
  const dir = makeWorkspace("new");
  await mkdir(dir, { recursive: true });
  try {
    const app = await open(".", WINDOW);
    await app.type("id:workspace-input", dir);
    await app.submit("id:workspace-input");
    await app.type("id:message-input", "hello.txt を作成して");
    await app.press("id:send");
    await app.waitFor("id:approve");

    await app.press("id:new-conversation");
    await app.waitFor("text:メッセージを入力して、エージェントに依頼してください。");
    expect(app.shows("id:approve")).toBe(false);
    expect(app.texts()).toContain("まだありません");
    expect(app.texts()).toContain("承認待ち: 0 件");
  } finally {
    await removeWorkspace(dir);
  }
});




