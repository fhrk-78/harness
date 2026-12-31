// E2E tests of the full-page settings view: tabs, skills, about, system
// prompt, mini models, auto compaction, notifications, send keys and themes.
import { expect, open, test } from "nsh/test";
import { mkdir, rmdir, unlink, writeFile } from "fs/promises";
import { makeWorkspace, removeWorkspace, WINDOW } from "./helpers";

test("settings dialog opens from the bottom of the sidebar with tabs", async () => {
  const app = await open("..", WINDOW);
  // The settings button sits at the bottom of the sidebar.
  const settingsButton = app.layout("id:open-settings-dialog");
  expect(settingsButton !== null).toBe(true);
  if (settingsButton) {
    expect(settingsButton.y).toBeGreaterThan(WINDOW.height - 120);
  }
  // Provider settings are not in the sidebar itself, and the old "状態"
  // section is gone.
  expect(app.shows("id:provider-openai")).toBe(false);
  expect(app.texts()).not.toContain("状態");
  expect(app.texts()).not.toContain("待機中");

  await app.press("id:open-settings-dialog");
  await app.waitFor("id:settings-dialog");
  // Settings is a full-page view rather than a cramped fixed modal, and the
  // workspace/sidebar is replaced while it is open.
  const settingsPage = app.layout("id:settings-dialog");
  expect(settingsPage !== null).toBe(true);
  if (settingsPage) {
    expect(settingsPage.x).toBeLessThanOrEqual(1);
    expect(settingsPage.y).toBeLessThanOrEqual(1);
    expect(settingsPage.width).toBeGreaterThanOrEqual(WINDOW.width - 1);
    expect(settingsPage.height).toBeGreaterThanOrEqual(WINDOW.height - 1);
  }
  expect(app.shows("id:workspace-input")).toBe(false);
  // The general tab is shown first and holds the title-model setting.
  await app.waitFor("id:title-model-select");
  expect(app.texts()).toContain("セッションタイトル");
  expect(app.shows("id:provider-openai")).toBe(false);

  // Settings tabs are stacked vertically on the left, with the scrollable
  // content pane to their right.
  const generalTab = app.layout("id:settings-tab-general");
  const providersTab = app.layout("id:settings-tab-providers");
  const skillsTab = app.layout("id:settings-tab-skills");
  const aboutTab = app.layout("id:settings-tab-about");
  const contentPane = app.layout("id:settings-content");
  expect(
    generalTab !== null &&
      providersTab !== null &&
      skillsTab !== null &&
      aboutTab !== null &&
      contentPane !== null,
  ).toBe(true);
  if (generalTab && providersTab && skillsTab && aboutTab && contentPane) {
    expect(providersTab.y).toBeGreaterThan(generalTab.y + generalTab.height - 1);
    expect(skillsTab.y).toBeGreaterThan(providersTab.y + providersTab.height - 1);
    expect(aboutTab.y).toBeGreaterThan(skillsTab.y + skillsTab.height - 1);
    expect(Math.abs(providersTab.x - generalTab.x)).toBeLessThan(4);
    expect(Math.abs(skillsTab.x - generalTab.x)).toBeLessThan(4);
    expect(contentPane.x).toBeGreaterThan(generalTab.x + generalTab.width - 1);
    expect(contentPane.y).toBeLessThanOrEqual(generalTab.y + 1);
  }

  await app.press("id:settings-tab-providers");
  await app.waitFor("id:provider-openai");
  await app.waitFor("id:provider-key-input-openai");
  await app.waitFor("id:toggle-provider-openai");
  expect(app.shows("id:title-model-select")).toBe(false);

  await app.press("id:settings-tab-general");
  await app.waitFor("id:title-model-select");

  await app.press("id:close-settings-dialog");
  await app.waitUntil(() => !app.shows("id:settings-dialog"));
});

test("toggles recognized skills in the skills settings tab", async () => {
  const dir = makeWorkspace("skills");
  const alphaDir = `${dir}/.agents/skills/alpha-skill`;
  const betaDir = `${dir}/.agents/skills/beta-skill`;
  await mkdir(alphaDir, { recursive: true });
  await mkdir(betaDir, { recursive: true });
  await writeFile(
    `${alphaDir}/SKILL.md`,
    "---\nname: alpha-skill\ndescription: Alpha skill for tests\n---\n\n# Alpha\n",
  );
  await writeFile(
    `${betaDir}/SKILL.md`,
    "---\nname: beta-skill\ndescription: Beta skill for tests\n---\n\n# Beta\n",
  );
  try {
    const app = await open("..", WINDOW);
    // A workspace skill is discovered once its workspace is open.
    await app.type("id:workspace-input", dir);
    await app.submit("id:workspace-input");
    await app.waitFor("id:session-0");

    await app.press("id:open-settings-dialog");
    await app.waitFor("id:settings-dialog");
    await app.press("id:settings-tab-skills");
    await app.waitFor("id:toggle-skill-alpha-skill");
    await app.waitFor("id:toggle-skill-beta-skill");
    expect(app.texts()).toContain("alpha-skill");
    expect(app.texts()).toContain("Alpha skill for tests");
    expect(app.texts()).toContain("beta-skill");
    expect(app.texts()).toContain("スコープ: ワークスペース");
    expect(app.texts().filter((t) => t === "オフ").length).toBe(0);

    // Turning a skill off flips its button to オフ.
    await app.press("id:toggle-skill-alpha-skill");
    await app.waitUntil(() => app.texts().filter((t) => t === "オフ").length === 1);
    expect(app.texts()).toContain("alpha-skill");

    // The off state survives closing and reopening the settings dialog;
    // turning it back on restores オン.
    await app.press("id:close-settings-dialog");
    await app.waitUntil(() => !app.shows("id:settings-dialog"));
    await app.press("id:open-settings-dialog");
    await app.waitFor("id:settings-dialog");
    await app.press("id:settings-tab-skills");
    await app.waitFor("id:toggle-skill-alpha-skill");
    expect(app.texts().filter((t) => t === "オフ").length).toBe(1);
    await app.press("id:toggle-skill-alpha-skill");
    await app.waitUntil(() => app.texts().filter((t) => t === "オフ").length === 0);
    expect(app.shows("id:toggle-skill-beta-skill")).toBe(true);
  } finally {
    await unlink(`${alphaDir}/SKILL.md`).catch(() => {});
    await unlink(`${betaDir}/SKILL.md`).catch(() => {});
    await rmdir(alphaDir).catch(() => {});
    await rmdir(betaDir).catch(() => {});
    await rmdir(`${dir}/.agents/skills`).catch(() => {});
    await rmdir(`${dir}/.agents`).catch(() => {});
    await removeWorkspace(dir);
  }
});

test("shows app info and opens author and repository links", async () => {
  const app = await open("..", WINDOW);
  await app.press("id:open-settings-dialog");
  await app.waitFor("id:settings-dialog");
  await app.press("id:settings-tab-about");
  await app.waitFor("id:about-version");
  expect(app.texts()).toContain("アプリ情報");
  expect(app.texts()).toContain("fhrk-78/harness");
  // The version is the Cargo package version.
  expect(app.texts().some((t) => /^\d+\.\d+\.\d+$/.test(t))).toBe(true);
  expect(app.texts()).toContain("春原はぴ");
  expect(app.texts()).toContain("https://hapichan.dev");
  expect(app.texts()).toContain("https://github.com/fhrk-78/harness");
  expect(app.shows("id:title-model-select")).toBe(false);

  await app.press("id:about-author-url");
  await app.press("id:about-repository-link");
  const opened = app.openedUrls();
  expect(opened).toContain("https://hapichan.dev");
  expect(opened).toContain("https://github.com/fhrk-78/harness");

  // The about tab can be left and reopened.
  await app.press("id:settings-tab-general");
  await app.waitFor("id:title-model-select");
  await app.press("id:settings-tab-about");
  await app.waitFor("id:about-version");
});

test("manages titled system prompt segments and default toggles", async () => {
  const app = await open("..", WINDOW);
  await app.press("id:open-settings-dialog");
  await app.waitFor("id:settings-dialog");
  await app.press("id:settings-tab-system-prompt");
  await app.waitFor("id:system-prompt-title-input");

  // Default segments have titles and contents; segments with default_state
  // true start enabled, while ご主人様にゃん starts disabled.
  expect(app.texts()).toContain("基本の役割");
  expect(app.texts()).toContain("編集前の確認");
  expect(app.texts()).toContain("ご主人様にゃん");
  expect(app.texts().filter((t) => t === "オフ").length).toBe(1);

  // The default-off segment starts disabled and can be toggled on and off.
  await app.press("id:toggle-default-segment-nyan");
  await app.waitUntil(() => app.texts().filter((t) => t === "オフ").length === 0);
  await app.press("id:toggle-default-segment-nyan");
  await app.waitUntil(() => app.texts().filter((t) => t === "オフ").length === 1);

  await app.press("id:toggle-default-segment-read-before-edit");
  await app.waitUntil(() => app.texts().filter((t) => t === "オフ").length === 2);
  await app.press("id:toggle-default-segment-read-before-edit");
  await app.waitUntil(() => app.texts().filter((t) => t === "オフ").length === 1);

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

  // User segments can be toggled on/off too (1 オフ: ご主人様にゃん).
  await app.press("id:toggle-system-prompt-segment-0");
  await app.waitUntil(() => app.texts().filter((t) => t === "オフ").length === 2);
  await app.press("id:toggle-system-prompt-segment-0");
  await app.waitUntil(() => app.texts().filter((t) => t === "オフ").length === 1);

  // Keep a default segment off, then switch tabs and reopen settings.
  await app.press("id:toggle-default-segment-read-before-edit");
  await app.waitUntil(() => app.texts().filter((t) => t === "オフ").length === 2);
  await app.press("id:settings-tab-providers");
  await app.waitFor("id:provider-openai");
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
  expect(app.texts().filter((t) => t === "オフ").length).toBe(2);

  // Removing the first leaves the second as segment 0.
  await app.press("id:remove-system-prompt-segment-0");
  await app.waitUntil(() => !app.shows("id:remove-system-prompt-segment-1"));
  expect(app.shows("id:remove-system-prompt-segment-0")).toBe(true);
  expect(app.texts()).toContain("質問控えめ");
  expect(app.texts()).not.toContain("応答言語");
  expect(app.texts()).not.toContain("Reply in the user's language");

  await app.press("id:toggle-default-segment-read-before-edit");
  await app.waitUntil(() => app.texts().filter((t) => t === "オフ").length === 1);

  await app.press("id:remove-system-prompt-segment-0");
  await app.waitUntil(() => !app.shows("id:remove-system-prompt-segment-0"));
  expect(
    app.texts().some((t) => t.includes("追加されたセグメントはありません。")),
  ).toBe(true);
});

test("configures the mini models for session titles and approval judgement", async () => {
  const app = await open("..", WINDOW);
  await app.press("id:open-settings-dialog");
  await app.waitFor("id:settings-dialog");
  await app.waitFor("id:title-model-trigger");
  await app.waitFor("id:judge-model-trigger");
  expect(app.texts()).toContain("使用しない（先頭のメッセージから生成）");
  expect(app.texts()).toContain("未設定（手動承認へフォールバック）");

  // Enable OpenAI and OpenAIResp so their models can be chosen.
  await app.press("id:settings-tab-providers");
  await app.waitFor("id:provider-openai");
  await app.press("id:toggle-provider-openai");
  await app.press("id:toggle-provider-openai_resp");
  await app.press("id:settings-tab-general");
  await app.waitFor("id:title-model-trigger");

  // Select the title model from the provider-grouped dropdown.
  await app.press("id:title-model-trigger");
  await app.waitFor("text:o3-mini");
  expect(app.texts()).toContain("OpenAI");
  expect(app.texts()).toContain("OpenAIResp");
  await app.press("text:o3-mini");
  await app.waitUntil(() => app.texts().some((t) => t === "OpenAI / o3-mini"));

  // Select the approval judgement model too.
  await app.press("id:judge-model-trigger");
  await app.waitFor("text:gpt-5-mini");
  await app.press("text:gpt-5-mini");
  await app.waitUntil(() =>
    app.texts().some((t) => t === "OpenAIResp / gpt-5-mini"),
  );

  // Both settings survive closing and reopening the settings dialog.
  await app.press("id:close-settings-dialog");
  await app.waitUntil(() => !app.shows("id:settings-dialog"));
  await app.press("id:open-settings-dialog");
  await app.waitFor("id:settings-dialog");
  await app.waitFor("id:title-model-trigger");
  await app.waitFor("id:judge-model-trigger");
  expect(app.texts()).toContain("OpenAI / o3-mini");
  expect(app.texts()).toContain("OpenAIResp / gpt-5-mini");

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

test("configures automatic compression in the general settings tab", async () => {
  const app = await open("..", WINDOW);
  await app.press("id:open-settings-dialog");
  await app.waitFor("id:settings-dialog");
  await app.waitFor("id:toggle-auto-compact");
  expect(app.texts()).toContain("自動圧縮");
  expect(app.texts().filter((t) => t === "オン").length).toBe(1);
  expect(app.texts().filter((t) => t === "オフ").length).toBe(1);
  await app.press("id:toggle-auto-compact");
  await app.waitUntil(() => app.texts().filter((t) => t === "オフ").length === 2);
  await app.press("id:close-settings-dialog");
  await app.waitUntil(() => !app.shows("id:settings-dialog"));

  await app.press("id:open-settings-dialog");
  await app.waitFor("id:settings-dialog");
  await app.waitFor("id:toggle-auto-compact");
  expect(app.texts().filter((t) => t === "オフ").length).toBe(2);
  await app.press("id:toggle-auto-compact");
  await app.waitUntil(() => app.texts().filter((t) => t === "オン").length === 1);
});

test("configures response notifications in the general settings tab", async () => {
  const dir = makeWorkspace("notify");
  await mkdir(dir, { recursive: true });
  try {
    const app = await open("..", WINDOW);
    await app.press("id:open-settings-dialog");
    await app.waitFor("id:settings-dialog");
    await app.waitFor("id:toggle-notify-response");
    expect(app.texts()).toContain("レスポンス通知");
    expect(app.texts().some((t) => t.includes("TUI では通知されません"))).toBe(true);
    // Notifications default to off (auto compaction is on).
    expect(app.texts().filter((t) => t === "オフ").length).toBe(1);

    await app.press("id:toggle-notify-response");
    await app.waitUntil(() => app.texts().filter((t) => t === "オン").length === 2);
    await app.press("id:close-settings-dialog");
    await app.waitUntil(() => !app.shows("id:settings-dialog"));

    // The setting is kept when the settings page is reopened.
    await app.press("id:open-settings-dialog");
    await app.waitFor("id:settings-dialog");
    await app.waitFor("id:toggle-notify-response");
    expect(app.texts().filter((t) => t === "オン").length).toBe(2);

    // Showing a notification is unavailable in headless tests, but the
    // response path still completes normally with notifications enabled.
    await app.press("id:close-settings-dialog");
    await app.waitUntil(() => !app.shows("id:settings-dialog"));
    await app.type("id:workspace-input", dir);
    await app.submit("id:workspace-input");
    await app.type("id:message-input", "hello.txt を作成して");
    await app.press("id:send");
    await app.waitFor("id:approve");
    await app.press("id:approve");
    await app.waitFor("text:変更を適用しました。完了です。");
    await app.waitFor("id:send");

    await app.press("id:open-settings-dialog");
    await app.waitFor("id:settings-dialog");
    await app.waitFor("id:toggle-notify-response");
    await app.press("id:toggle-notify-response");
    await app.waitUntil(() => app.texts().filter((t) => t === "オフ").length === 1);
  } finally {
    await removeWorkspace(dir);
  }
});

test("inserts a newline with Shift+Enter and sends with Enter by default", async () => {
  const dir = makeWorkspace("send-key-default");
  await mkdir(dir, { recursive: true });
  try {
    const app = await open("..", WINDOW);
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
    const app = await open("..", WINDOW);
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
    await app.waitFor("id:send");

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
  const app = await open("..", { ...WINDOW, colorScheme: "dark" });
  await app.press("id:open-settings-dialog");
  await app.waitFor("id:settings-dialog");
  // The theme moved from 全般 to the インターフェイス tab.
  expect(app.shows("id:theme-trigger")).toBe(false);
  await app.press("id:settings-tab-interface");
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
  await app.press("id:settings-tab-interface");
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

test("sets custom UI and code fonts in the interface settings tab", async () => {
  const dir = makeWorkspace("fonts");
  await mkdir(dir, { recursive: true });
  try {
    const app = await open("..", WINDOW);
    await app.press("id:open-settings-dialog");
    await app.waitFor("id:settings-dialog");
    // The interface tab holds the theme and the font settings.
    expect(app.shows("id:theme-trigger")).toBe(false);
    await app.press("id:settings-tab-interface");
    await app.waitFor("id:ui-font-family-input");
    await app.waitFor("id:ui-font-size-input");
    await app.waitFor("id:code-font-family-input");
    await app.waitFor("id:code-font-size-input");
    expect(app.texts()).toContain("UI フォント");
    expect(app.texts()).toContain("コードフォント");
    // Default: the system font carries no family and the base UI text is 12pt.
    expect(app.spanStyle("text:UI フォント").fontFamily ?? null).toBeNull();
    expect(app.spanStyle("text:UI フォント").fontSize).toBe(12);

    // A custom UI font family (with fallbacks) applies when committed.
    const stack = "Inter, 'Noto Sans JP', sans-serif";
    await app.type("id:ui-font-family-input", stack);
    // Typing only edits the draft: the font applies on Enter / blur.
    expect(app.spanStyle("text:UI フォント").fontFamily ?? null).toBeNull();
    await app.submit("id:ui-font-family-input");
    await app.waitUntil(
      () => app.spanStyle("text:UI フォント").fontFamily === stack,
    );
    // A custom UI size (21pt against the 14pt default: 1.5x) scales UI text.
    await app.type("id:ui-font-size-input", "21");
    await app.submit("id:ui-font-size-input");
    await app.waitUntil(() =>
      Math.abs(app.spanStyle("text:UI フォント").fontSize - 18) < 0.01,
    );
    expect(
      Math.abs(app.spanStyle("text:インターフェイス").fontSize - 21) < 0.01,
    ).toBe(true);

    // Invalid text shows an error as typed and keeps the applied size.
    await app.clear("id:ui-font-size-input");
    await app.type("id:ui-font-size-input", "99");
    await app.waitFor("id:ui-font-size-error");
    expect(app.texts().some((t) => t.includes("6〜48"))).toBe(true);
    expect(
      Math.abs(app.spanStyle("text:UI フォント").fontSize - 18) < 0.01,
    ).toBe(true);

    // Blank committed restores the default size and clears the error.
    await app.clear("id:ui-font-size-input");
    await app.submit("id:ui-font-size-input");
    await app.waitUntil(
      () =>
        !app.shows("id:ui-font-size-error") &&
        app.spanStyle("text:UI フォント").fontSize === 12,
    );

    // The code font family and size are their own settings.
    const codeStack = "'JetBrains Mono', Consolas, monospace";
    await app.type("id:code-font-family-input", codeStack);
    await app.submit("id:code-font-family-input");
    await app.type("id:code-font-size-input", "18");
    await app.submit("id:code-font-size-input");

    // Reopen: the settings keep the entered values (including code fonts).
    await app.press("id:close-settings-dialog");
    await app.waitUntil(() => !app.shows("id:settings-dialog"));
    await app.press("id:open-settings-dialog");
    await app.waitFor("id:settings-dialog");
    await app.press("id:settings-tab-interface");
    await app.waitFor("id:ui-font-family-input");
    expect(app.value("id:ui-font-family-input")).toBe(stack);
    expect(app.value("id:ui-font-size-input")).toBe("");
    expect(app.value("id:code-font-family-input")).toBe(codeStack);
    expect(app.value("id:code-font-size-input")).toBe("18");
    expect(app.spanStyle("text:UI フォント").fontFamily).toBe(stack);

    // Send a message so the mock replies with inline code: the inline code
    // gets the code font family and size, and the UI keeps the custom font.
    await app.press("id:close-settings-dialog");
    await app.waitUntil(() => !app.shows("id:settings-dialog"));
    await app.type("id:workspace-input", dir);
    await app.submit("id:workspace-input");
    await app.waitFor("id:message-input");
    await app.type("id:message-input", "hello.txt を作成して");
    await app.press("id:send");
    await app.waitFor("id:approve");
    await app.waitUntil(
      () =>
        app.spanStyle("id:chat-message-1 >> text:hello.txt").fontFamily ===
        codeStack,
    );
    const code = app.spanStyle("id:chat-message-1 >> text:hello.txt");
    expect(code.fontSize).toBe(18);
    expect(app.spanStyle("text:送信").fontFamily).toBe(stack);
  } finally {
    await removeWorkspace(dir);
  }
});

test("selects the interface language with human and machine translations apart", async () => {
  // The system asks for English: the app follows it until a language is chosen.
  const app = await open("..", { ...WINDOW, locale: "en-US" });
  await app.press("id:open-settings-dialog");
  await app.waitFor("id:settings-dialog");
  await app.press("id:settings-tab-interface");
  await app.waitFor("id:language-trigger");
  // The app follows the test's locale (en-US), so the migrated label shows
  // in English and the trigger says English is a human translation.
  expect(app.texts()).toContain("Language");
  expect(app.texts()).toContain("English (human translation)");

  // The dropdown puts the "follow system" entry first, then the human
  // translations under their own section caption, then the machine ones.
  await app.press("id:language-trigger");
  await app.waitFor("id:language-select");
  expect(app.texts()).toContain("Follow system (default)");
  expect(app.texts()).toContain("Human translation");
  expect(app.texts()).toContain("日本語");
  expect(app.texts()).toContain("English");
  const followSystem = app.layout("text:Follow system (default)");
  const humanHeader = app.layout("text:Human translation");
  const japaneseItem = app.layout("text:日本語");
  const englishItem = app.layout("text:English");
  expect(
    followSystem !== null &&
      humanHeader !== null &&
      japaneseItem !== null &&
      englishItem !== null,
  ).toBe(true);
  if (followSystem && humanHeader && japaneseItem && englishItem) {
    expect(humanHeader.y).toBeGreaterThan(followSystem.y);
    expect(japaneseItem.y).toBeGreaterThan(humanHeader.y);
    expect(englishItem.y).toBeGreaterThan(japaneseItem.y);
  }

  // The search field filters the list, and filtering by a machine
  // translation shows it under its own section caption, below the human
  // ones.
  await app.type("id:language-search", "de");
  await app.waitUntil(() => app.shows("text:Deutsch"));
  const machineHeader = app.layout("text:Machine translation");
  const germanItem = app.layout("text:Deutsch");
  expect(machineHeader !== null && germanItem !== null).toBe(true);
  if (machineHeader && germanItem) {
    expect(germanItem.y).toBeGreaterThan(machineHeader.y);
  }
  expect(app.shows("text:Human translation")).toBe(false);

  // Picking a machine translation switches the selector to it. German has
  // no translations yet, so the catalog falls back to English.
  await app.press("text:Deutsch");
  await app.waitUntil(() =>
    app.texts().includes("Deutsch (machine translation)"),
  );
  expect(app.texts()).toContain("Language");

  // The setting survives closing and reopening the settings page.
  await app.press("id:close-settings-dialog");
  await app.waitUntil(() => !app.shows("id:settings-dialog"));
  await app.press("id:open-settings-dialog");
  await app.waitFor("id:settings-dialog");
  await app.press("id:settings-tab-interface");
  await app.waitFor("id:language-trigger");
  expect(app.texts()).toContain("Deutsch (machine translation)");

  // Picking a human translation shows its own name and quality, and the
  // migrated labels follow the shown language (Japanese).
  await app.press("id:language-trigger");
  await app.waitFor("id:language-select");
  await app.waitFor("text:日本語");
  await app.press("text:日本語");
  await app.waitUntil(() => app.texts().includes("日本語（人間が翻訳）"));
  expect(app.texts()).toContain("表示言語");
  expect(app.texts().some((s) => s.includes("アプリの表示に使う言語を選択します。"))).toBe(true);

  // The sections are captioned in the language now shown.
  await app.press("id:language-trigger");
  await app.waitFor("id:language-select");
  await app.type("id:language-search", "de");
  await app.waitFor("text:Deutsch");
  expect(app.texts()).toContain("機械翻訳");
  expect(app.texts()).toContain("Deutsch");

  // Following the system again returns to the test's locale (en-US, English).
  await app.clear("id:language-search");
  await app.waitFor("text:OS の設定に従う（既定）");
  await app.press("text:OS の設定に従う（既定）");
  await app.waitUntil(() =>
    app.texts().includes("English (human translation)"),
  );
  expect(app.texts()).toContain("Language");
});
