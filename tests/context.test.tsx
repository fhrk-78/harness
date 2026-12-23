// E2E tests of context usage, compaction and the configurable context limit.
import { expect, open, test } from "nsh/test";
import { mkdir } from "fs/promises";
import { makeWorkspace, removeWorkspace, WINDOW } from "./helpers";

test("shows estimated context usage at the bottom of the review pane", async () => {
  const app = await open("..", WINDOW);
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
    const app = await open("..", WINDOW);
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

test("configures the context limit from settings and the review pane footer", async () => {
  const app = await open("..", WINDOW);
  await app.press("id:open-settings-dialog");
  await app.waitFor("id:settings-dialog");
  await app.waitFor("id:context-limit-input");
  expect(app.texts()).toContain("コンテキスト上限");
  expect(app.value("id:context-limit-input")).toBe("128000");
  expect(app.texts()).toContain("現在の上限: 128k トークン");

  // Accepts a k suffix and normalizes to token digits on submit.
  await app.clear("id:context-limit-input");
  await app.type("id:context-limit-input", "256k");
  await app.submit("id:context-limit-input");
  expect(app.value("id:context-limit-input")).toBe("256000");
  expect(app.texts()).toContain("現在の上限: 256k トークン");

  // The footer shows the configured limit.
  await app.press("id:close-settings-dialog");
  await app.waitUntil(() => !app.shows("id:settings-dialog"));
  await app.waitFor("id:context-usage");
  expect(app.texts().some((t) => t.includes("推定") && t.includes("256k"))).toBe(true);

  // The review pane also has the numeric setting below the usage summary.
  await app.waitFor("id:context-limit-main-input");
  expect(app.value("id:context-limit-main-input")).toBe("256000");
  const summary = app.layout("id:context-usage-summary");
  const inputBox = app.layout("id:context-limit-main-input");
  expect(summary !== null && inputBox !== null).toBe(true);
  if (summary && inputBox) {
    expect(inputBox.y).toBeGreaterThanOrEqual(summary.y + summary.height);
  }
  await app.clear("id:context-limit-main-input");
  await app.type("id:context-limit-main-input", "512k");
  await app.submit("id:context-limit-main-input");
  expect(app.value("id:context-limit-main-input")).toBe("512000");
  await app.waitUntil(() =>
    app.texts().some((t) => t.includes("推定") && t.includes("512k")),
  );

  // The setting survives reopening; invalid input reverts to the saved value.
  await app.press("id:open-settings-dialog");
  await app.waitFor("id:settings-dialog");
  await app.waitFor("id:context-limit-input");
  expect(app.value("id:context-limit-input")).toBe("512000");
  await app.clear("id:context-limit-input");
  await app.type("id:context-limit-input", "0");
  await app.submit("id:context-limit-input");
  expect(app.value("id:context-limit-input")).toBe("512000");
  expect(app.texts()).toContain("現在の上限: 512k トークン");
});

test("reports when there is nothing to compress", async () => {
  const app = await open("..", WINDOW);
  await app.press("id:compact-context");
  await app.waitFor("text:エラー: 圧縮できる会話がありません。");
});
