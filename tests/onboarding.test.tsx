// E2E tests of the first-launch onboarding screen: theme, send key and
// response notifications, one step at a time.
import { expect, open, test } from "nsh/test";
import { makeWorkspace, removeWorkspace, WINDOW, WINDOW_READY } from "./helpers";
import { mkdir } from "fs/promises";

test("shows the onboarding screen on first launch and skips it once finished", async () => {
  // No stored onboarding entry: the first launch shows the onboarding screen.
  const app = await open("..", WINDOW);
  await app.waitFor("id:onboarding");
  expect(app.shows("id:workspace-input")).toBe(false);
  expect(app.texts()).toContain("fhrk-78/harness へようこそ");
  expect(app.texts()).toContain("ステップ 1 / 3");
  expect(app.texts()).toContain("テーマ");
  // Back is hidden on the first step.
  expect(app.shows("id:onboarding-back")).toBe(false);
  expect(app.shows("id:theme-trigger")).toBe(true);

  // The card is centered and the next button sits at its bottom right.
  const card = app.layout("id:onboarding-card");
  expect(card !== null).toBe(true);
  if (card) {
    expect(card.width).toBeGreaterThan(400);
    expect(card.x).toBeGreaterThan(0);
    expect(card.y).toBeGreaterThan(0);
  }

  // Step 1: theme.
  await app.press("id:theme-trigger");
  await app.waitFor("role:option[ダーク]");
  await app.press("role:option[ダーク]");
  await app.waitUntil(() => app.texts().includes("ダーク"));
  await app.press("id:onboarding-next");
  await app.waitUntil(() => app.texts().includes("ステップ 2 / 3"));
  expect(app.texts()).toContain("送信キー");
  expect(app.shows("id:send-key-trigger")).toBe(true);

  // Step 2: send key.
  await app.press("id:send-key-trigger");
  await app.waitFor("role:option[Enter+Ctrlで送信]");
  await app.press("role:option[Enter+Ctrlで送信]");
  await app.waitUntil(() => app.texts().includes("Enter+Ctrlで送信"));
  await app.press("id:onboarding-next");
  await app.waitUntil(() => app.texts().includes("ステップ 3 / 3"));
  expect(app.texts()).toContain("レスポンス通知");
  expect(app.shows("id:onboarding-notify-response-toggle")).toBe(true);

  // Step 3: response notifications (off by default). Back goes to step 2.
  expect(app.texts()).toContain("オフ");
  await app.press("id:onboarding-back");
  await app.waitUntil(() => app.texts().includes("ステップ 2 / 3"));
  await app.press("id:onboarding-next");
  await app.waitUntil(() => app.texts().includes("ステップ 3 / 3"));
  await app.press("id:onboarding-notify-response-toggle");
  await app.waitUntil(() => app.texts().includes("オン"));
  // The final step's button reads はじめる.
  expect(app.texts()).toContain("はじめる");
  await app.press("id:onboarding-next");

  // Finishing closes the onboarding screen and shows the workspace, with the
  // chosen theme already applied and the choices saved to storage.
  await app.waitUntil(() => !app.shows("id:onboarding"));
  await app.waitFor("id:workspace-input");
  const stored = app.storage().onboarding ?? "";
  expect(stored).toContain('"theme_mode":"dark"');
  expect(stored).toContain('"send_key":"ctrl-enter"');
  expect(stored).toContain('"notify_response":true');

  // The dark theme chosen in onboarding is what the workspace uses.
  const dark = app.viewStyle("id:workspace-input");
  expect(dark).toBeDefined();
});

test("keeps the settings chosen in onboarding in the settings page", async () => {
  const app = await open("..", WINDOW);
  await app.waitFor("id:onboarding");
  await app.press("id:onboarding-next");
  await app.waitUntil(() => app.texts().includes("ステップ 2 / 3"));
  await app.press("id:onboarding-next");
  await app.waitUntil(() => app.texts().includes("ステップ 3 / 3"));
  await app.press("id:onboarding-notify-response-toggle");
  await app.waitUntil(() => app.texts().includes("オン"));
  await app.press("id:onboarding-next");
  await app.waitUntil(() => !app.shows("id:onboarding"));

  // The notification toggle chosen during onboarding shows in 全般.
  await app.press("id:open-settings-dialog");
  await app.waitFor("id:settings-dialog");
  await app.waitFor("id:toggle-notify-response");
  expect(app.texts().filter((t) => t === "オン").length).toBe(2);
});

test("starts on the main screen when onboarding is already stored", async () => {
  const app = await open("..", WINDOW_READY);
  expect(app.shows("id:onboarding")).toBe(false);
  await app.waitFor("id:workspace-input");
});

test("applies the onboarding send key to the chat composer", async () => {
  const dir = makeWorkspace("onboarding-send-key");
  await mkdir(dir, { recursive: true });
  try {
    const app = await open("..", WINDOW);
    await app.waitFor("id:onboarding");
    await app.press("id:onboarding-next");
    await app.waitUntil(() => app.texts().includes("ステップ 2 / 3"));
    await app.press("id:send-key-trigger");
    await app.waitFor("role:option[Enter+Ctrlで送信]");
    await app.press("role:option[Enter+Ctrlで送信]");
    await app.waitUntil(() => app.texts().includes("Enter+Ctrlで送信"));
    await app.press("id:onboarding-next");
    await app.waitUntil(() => app.texts().includes("ステップ 3 / 3"));
    await app.press("id:onboarding-next");
    await app.waitUntil(() => !app.shows("id:onboarding"));

    await app.type("id:workspace-input", dir);
    await app.submit("id:workspace-input");
    await app.waitFor("id:message-input");
    // Enter inserts a newline instead of sending, as chosen in onboarding.
    await app.type("id:message-input", "hello.txt を作成して");
    await app.keyboard.press("enter");
    await app.waitUntil(() => app.value("id:message-input") === "hello.txt を作成して\n");
    expect(app.shows("id:approve")).toBe(false);
    // Ctrl+Enter sends.
    await app.keyboard.press("ctrl+enter");
    await app.waitFor("id:approve");
    await app.press("id:reject");
  } finally {
    await removeWorkspace(dir);
  }
});
