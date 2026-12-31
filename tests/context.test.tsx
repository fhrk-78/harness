// E2E tests of context usage, compaction and the configurable context limit.
import { expect, open, test } from "nsh/test";
import { mkdir } from "fs/promises";
import { makeWorkspace, removeWorkspace, WINDOW, WINDOW_READY } from "./helpers";

test("disables context usage without a custom model context", async () => {
  const app = await open("..", WINDOW_READY);
  await app.waitFor("id:context-usage");
  await app.waitFor("id:context-usage-disabled");
  expect(app.texts()).toContain("コンテキスト");
  expect(app.texts()).toContain("無効");
  expect(app.shows("id:context-usage-summary")).toBe(false);
  expect(app.texts().some((t) => t.includes("推定"))).toBe(false);
  expect(app.shows("id:compact-context")).toBe(true);

  // The manual context limit setting is gone from settings and the footer.
  await app.press("id:open-settings-dialog");
  await app.waitFor("id:settings-dialog");
  expect(app.shows("id:context-limit-input")).toBe(false);
  expect(app.texts()).not.toContain("コンテキスト上限");

  // Selecting a genai provider keeps the context display disabled.
  await app.press("id:settings-tab-providers");
  await app.waitFor("id:toggle-provider-openai");
  await app.press("id:toggle-provider-openai");
  await app.press("id:provider-openai");
  await app.waitFor("id:provider-model-trigger");
  await app.press("id:close-settings-dialog");
  await app.waitUntil(() => !app.shows("id:settings-dialog"));
  await app.waitUntil(() => app.texts().some((t) => t.includes("OpenAI / gpt-4o-mini")));
  await app.waitFor("id:context-usage-disabled");
  expect(app.shows("id:context-usage-summary")).toBe(false);
  expect(app.shows("id:context-limit-main-input")).toBe(false);
});

test("uses the selected custom model context in the review pane footer", async () => {
  const app = await open("..", WINDOW_READY);
  await app.press("id:open-settings-dialog");
  await app.waitFor("id:settings-dialog");
  await app.press("id:settings-tab-providers");
  await app.waitFor("id:provider-tab-custom");
  await app.press("id:provider-tab-custom");
  await app.waitFor("id:custom-provider-template-openai");
  await app.press("id:custom-provider-template-openai");
  await app.press("id:add-custom-provider");
  await app.waitFor("id:custom-provider-0");
  await app.press("id:custom-provider-0");
  await app.waitFor("id:custom-provider-models");
  await app.press("id:close-settings-dialog");
  await app.waitUntil(() => !app.shows("id:settings-dialog"));

  // Model a has a 128k context length in the headless /models metadata.
  await app.waitFor("id:context-usage-summary");
  expect(app.shows("id:context-usage-disabled")).toBe(false);
  expect(app.texts().some((t) => t.includes("推定") && t.includes("128k"))).toBe(true);
  expect(app.texts().some((t) => /^\d+%$/.test(t))).toBe(true);
  expect(app.shows("id:context-limit-main-input")).toBe(false);
  const usage = app.layout("id:context-usage");
  expect(usage !== null).toBe(true);
  if (usage) {
    expect(usage.y + usage.height).toBeGreaterThan(WINDOW.height - 8);
  }

  // Switching to model b updates the limit to its 32k context length.
  await app.press("id:open-settings-dialog");
  await app.waitFor("id:settings-dialog");
  await app.press("id:settings-tab-providers");
  await app.waitFor("id:provider-tab-custom");
  await app.press("id:provider-tab-custom");
  await app.waitFor("id:toggle-custom-provider-models-0");
  await app.press("id:toggle-custom-provider-models-0");
  await app.waitFor("id:custom-model-1");
  await app.press("id:custom-model-1");
  await app.press("id:close-settings-dialog");
  await app.waitUntil(() => !app.shows("id:settings-dialog"));
  await app.waitUntil(() =>
    app.texts().some((t) => t.includes("推定") && t.includes("32k")),
  );
  expect(app.shows("id:context-usage-disabled")).toBe(false);
  expect(app.texts().some((t) => t.includes("128k"))).toBe(false);
});

test("compresses older messages into a summary and keeps recent ones", async () => {
  const dir = makeWorkspace("compact");
  await mkdir(dir, { recursive: true });
  try {
    const app = await open("..", WINDOW_READY);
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
    // remain in the thread and messages are not collapsed.
    expect(app.texts()).toContain("コマンドを実行して");
    expect(app.texts().some((t) => t.includes("さらに追加の作業もお願いしたい"))).toBe(false);
  } finally {
    await removeWorkspace(dir);
  }
});

test("reports when there is nothing to compress", async () => {
  const app = await open("..", WINDOW_READY);
  await app.press("id:compact-context");
  await app.waitFor("text:エラー: 圧縮できる会話がありません。");
});
