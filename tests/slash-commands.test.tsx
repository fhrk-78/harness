// E2E tests of the composer's slash commands (/compact and /exit).
import { expect, open, test } from "nsh/test";
import { mkdir } from "fs/promises";
import { makeWorkspace, removeWorkspace, WINDOW, WINDOW_READY } from "./helpers";

test("/compact reports when there is nothing to compress and clears the input", async () => {
  const app = await open("..", WINDOW_READY);
  await app.type("id:message-input", "/compact");
  await app.press("id:send");
  await app.waitFor("text:エラー: 圧縮できる会話がありません。");
  expect(app.value("id:message-input")).toBe("");
});

test("shows slash command candidates in the composer", async () => {
  const app = await open("..", WINDOW_READY);
  expect(app.shows("id:slash-command-candidates")).toBe(false);

  // Typing `/` lists both commands; typing more filters them.
  await app.type("id:message-input", "/");
  await app.waitFor("id:slash-command-candidates");
  expect(app.texts()).toContain("スラッシュコマンド");
  expect(app.texts()).toContain("↑↓ 選択 / Enter・Tab 決定");
  expect(app.texts()).toContain("/compact");
  expect(app.texts()).toContain("古い会話を要約してコンテキストを圧縮");
  expect(app.texts()).toContain("/exit");
  expect(app.texts()).toContain("アプリを終了");
  expect(app.shows("id:slash-candidate-compact")).toBe(true);
  expect(app.shows("id:slash-candidate-exit")).toBe(true);

  await app.type("id:message-input", "c");
  await app.waitUntil(
    () => app.shows("id:slash-candidate-compact") && !app.shows("id:slash-candidate-exit"),
  );
  await app.press("id:slash-candidate-compact");
  expect(app.value("id:message-input")).toBe("/compact");
  expect(app.shows("id:slash-command-candidates")).toBe(false);

  await app.clear("id:message-input");
  await app.type("id:message-input", "/e");
  await app.waitFor("id:slash-candidate-exit");
  expect(app.shows("id:slash-candidate-compact")).toBe(false);
  await app.press("id:slash-candidate-exit");
  expect(app.value("id:message-input")).toBe("/exit");
  expect(app.shows("id:slash-command-candidates")).toBe(false);

  // Normal text and unknown commands show no candidates.
  await app.clear("id:message-input");
  await app.type("id:message-input", "hello");
  expect(app.shows("id:slash-command-candidates")).toBe(false);
  await app.clear("id:message-input");
  await app.type("id:message-input", "/unknown");
  expect(app.shows("id:slash-command-candidates")).toBe(false);
});

test("selects slash command candidates with arrow keys and Enter or Tab", async () => {
  const app = await open("..", WINDOW_READY);

  // Down highlights /exit, then Enter completes the composer without sending.
  await app.type("id:message-input", "/");
  await app.waitFor("id:slash-command-candidates");
  await app.keyboard.press("down");
  await app.keyboard.press("enter");
  expect(app.value("id:message-input")).toBe("/exit");
  expect(app.shows("id:slash-command-candidates")).toBe(false);
  expect(app.texts().some((t) => t.includes("先にワークスペースを開いてください"))).toBe(false);

  // Tab accepts the highlighted candidate (/compact is first).
  await app.clear("id:message-input");
  await app.type("id:message-input", "/");
  await app.waitFor("id:slash-command-candidates");
  await app.keyboard.press("tab");
  expect(app.value("id:message-input")).toBe("/compact");
  expect(app.shows("id:slash-command-candidates")).toBe(false);

  // Up wraps from the first candidate to the last (/exit).
  await app.clear("id:message-input");
  await app.type("id:message-input", "/");
  await app.waitFor("id:slash-command-candidates");
  await app.keyboard.press("up");
  await app.keyboard.press("tab");
  expect(app.value("id:message-input")).toBe("/exit");

  // Narrowing the candidates resets the highlight to the first match.
  await app.clear("id:message-input");
  await app.type("id:message-input", "/");
  await app.waitFor("id:slash-command-candidates");
  await app.keyboard.press("down");
  await app.type("id:message-input", "c");
  await app.waitFor("id:slash-candidate-compact");
  await app.keyboard.press("enter");
  expect(app.value("id:message-input")).toBe("/compact");
  expect(app.shows("id:slash-command-candidates")).toBe(false);
});

test("compresses context with the /compact slash command", async () => {
  const dir = makeWorkspace("compact-slash");
  await mkdir(dir, { recursive: true });
  try {
    const app = await open("..", WINDOW_READY);
    await app.type("id:workspace-input", dir);
    await app.submit("id:workspace-input");

    // Two turns so older messages can be summarized.
    await app.type(
      "id:message-input",
      "hello.txt を作成して、さらに追加の作業もお願いしたい",
    );
    await app.press("id:send");
    await app.waitFor("id:approve");
    await app.press("id:approve");
    await app.waitFor("text:変更を適用しました。完了です。");
    await app.waitFor("id:send");

    await app.type("id:message-input", "コマンドを実行して");
    await app.press("id:send");
    await app.waitFor("id:approve");
    await app.press("id:reject");
    await app.waitFor("text:変更は適用しませんでした。");
    await app.waitFor("id:send");

    await app.type("id:message-input", "/");
    await app.waitFor("id:slash-candidate-compact");
    await app.press("id:slash-candidate-compact");
    expect(app.value("id:message-input")).toBe("/compact");
    await app.press("id:send");
    await app.waitFor("text:会話の要約");
    await app.waitFor("text:（Mock の要約）これまでの会話の要約です。");
    await app.waitFor("id:send");

    // The command is consumed locally, not sent as a user message.
    expect(app.value("id:message-input")).toBe("");
    expect(app.texts().some((t) => t.includes("/compact"))).toBe(false);
    expect(app.texts().some((t) => t.includes("さらに追加の作業もお願いしたい"))).toBe(false);
    expect(app.texts()).toContain("コマンドを実行して");
  } finally {
    await removeWorkspace(dir);
  }
});

test("exits the app with the /exit slash command", async () => {
  const app = await open("..", { ...WINDOW_READY, platform: "windows" });
  expect(app.quit()).toBe(false);
  await app.type("id:message-input", "/exit");
  expect(app.value("id:message-input")).toBe("/exit");
  await app.press("id:send");
  expect(app.value("id:message-input")).toBe("");
  await app.waitUntil(() => app.quit());
  expect(app.quit()).toBe(true);
});
