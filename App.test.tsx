// End-to-end tests of the Rust root (`nsh test`): the Mock provider proposes
// creating `hello.txt`, and the user approves or rejects the diff.
import { expect, open, test } from "nsh/test";
import { exists, mkdir, readFile, rmdir, unlink, writeFile } from "fs/promises";
import { homedir } from "os";

// The desktop layout needs a desktop-sized viewport (the headless default is
// phone-sized); tests run against the Windows temp folder.
const WINDOW = { width: 1280, height: 800 };

function makeWorkspace(name: string): string {
  const home = homedir().replace(/\\/g, "/");
  return `${home}/AppData/Local/Temp/harness-e2e-${name}-${Date.now()}-${Math.floor(Math.random() * 1_000_000)}`;
}

async function removeWorkspace(dir: string): Promise<void> {
  for (const name of ["hello.txt", "notes.txt", "other.txt", "export.md"]) {
    try {
      if (await exists(`${dir}/${name}`)) {
        await unlink(`${dir}/${name}`);
      }
    } catch {
      // Nothing to clean up.
    }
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

    // Streaming text and the proposed diff. User and agent messages stay
    // visible; tool calls/results are grouped in a collapsed accordion.
    await app.waitFor("id:approve");
    expect(app.texts()).toContain("hello.txt を作成して");
    expect(app.texts().some((t) => t.includes("hello.txt を作成する提案をします"))).toBe(true);
    expect(app.shows("id:toggle-tool-calls-1")).toBe(true);
    expect(app.texts().some((t) => t.includes("ツール: write_file"))).toBe(false);
    expect(app.texts()).toContain("承認待ち: 1 件");
    expect(app.shows("id:send")).toBe(false);
    expect(app.shows("id:stop")).toBe(true);

    // Nothing is written before approval.
    expect(await exists(`${dir}/hello.txt`)).toBe(false);

    await app.press("id:approve");
    await app.waitFor("text:変更を適用しました。完了です。");
    expect(await readFile(`${dir}/hello.txt`, "utf8")).toBe("Hello from harness!\n");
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

    expect(app.texts()).toContain("コマンドを実行して");
    expect(app.texts().some((t) => t.includes("コマンドの実行を提案します"))).toBe(true);

    // Tool calls and results are grouped in one collapsed accordion.
    await app.press("id:approve");
    await app.waitFor("text:コマンドを実行しました。完了です。");
    expect(app.texts().some((t) => t.includes("Command finished"))).toBe(false);
    expect(app.texts().some((t) => t.includes("ツール: run_command"))).toBe(false);
    await app.press("id:toggle-tool-calls-1");
    await app.waitUntil(() => app.texts().some((t) => t.includes("Command finished")));
    expect(app.texts().some((t) => t.includes("mock-command-ok"))).toBe(true);
    expect(app.texts().some((t) => t.includes("ツール: run_command"))).toBe(true);
    // Pressing again folds calls and result together.
    await app.press("id:toggle-tool-calls-1");
    await app.waitUntil(() => !app.texts().some((t) => t.includes("Command finished")));
    expect(app.texts().some((t) => t.includes("ツール: run_command"))).toBe(false);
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
    expect(app.texts().some((t) => t.includes("Command finished"))).toBe(false);
    await app.waitFor("id:toggle-tool-calls-1");
  } finally {
    await removeWorkspace(dir);
  }
});

test("searches workspace files with a regex without approval", async () => {
  const dir = makeWorkspace("search");
  await mkdir(dir, { recursive: true });
  await writeFile(`${dir}/notes.txt`, "first line\nSearch Target here\nlast line\n");
  await writeFile(`${dir}/other.txt`, "no match\n");
  try {
    const app = await open(".", WINDOW);
    await app.type("id:workspace-input", dir);
    await app.submit("id:workspace-input");
    await app.type("id:message-input", "ファイルを検索して");
    await app.press("id:send");
    await app.waitFor("text:検索しました。完了です。");

    // search_files is read-only, so it runs without an approval proposal.
    expect(app.shows("id:approve")).toBe(false);

    // Tool calls and results are grouped and collapsed until the header is
    // pressed.
    expect(app.texts().some((t) => t.includes("ツール: search_files"))).toBe(false);
    expect(app.texts().some((t) => t.includes("notes.txt:2: Search Target here"))).toBe(false);
    await app.press("id:toggle-tool-calls-1");
    await app.waitUntil(() => app.texts().some((t) => t.includes("ツール: search_files")));
    await app.waitUntil(() =>
      app.texts().some((t) => t.includes("notes.txt:2: Search Target here")),
    );
  } finally {
    await removeWorkspace(dir);
  }
});

test("groups consecutive tool calls and results into one accordion", async () => {
  const dir = makeWorkspace("tool-group");
  await mkdir(dir, { recursive: true });
  await writeFile(`${dir}/notes.txt`, "first match\nsecond match\n");
  try {
    const app = await open(".", WINDOW);
    await app.type("id:workspace-input", dir);
    await app.submit("id:workspace-input");
    await app.type("id:message-input", "連続検索して");
    await app.press("id:send");
    await app.waitFor("text:連続検索が完了しました。");

    // User and agent messages stay visible across both tool steps.
    expect(app.texts()).toContain("連続検索して");
    expect(app.texts().some((t) => t.includes("順番に検索します"))).toBe(true);
    expect(app.texts().some((t) => t.includes("1件目を確認しました"))).toBe(true);
    expect(app.texts().some((t) => t.includes("続けて検索します"))).toBe(true);

    // Both calls and both results are folded into a single accordion.
    expect(
      app.texts().filter((t) => t.startsWith("ツール呼び出し・結果（")),
    ).toEqual(["ツール呼び出し・結果（4 件）"]);
    expect(app.texts().some((t) => t.includes("ツール: search_files"))).toBe(false);
    expect(app.texts().some((t) => t.includes("first match"))).toBe(false);
    expect(app.texts().some((t) => t.includes("second match"))).toBe(false);
    await app.press("id:toggle-tool-calls-1");
    await app.waitUntil(
      () => app.texts().filter((t) => t.includes("ツール: search_files")).length === 2,
    );
    expect(app.texts().some((t) => t.includes("notes.txt:1: first match"))).toBe(true);
    expect(app.texts().some((t) => t.includes("notes.txt:2: second match"))).toBe(true);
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
    const app = await open(".", WINDOW);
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
  const app = await open(".", WINDOW);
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
  const app = await open(".", WINDOW);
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

test("manages genai providers and switches models", async () => {
  const app = await open(".", WINDOW);
  await app.press("id:open-settings-dialog");
  await app.waitFor("id:settings-dialog");
  await app.press("id:settings-tab-providers");
  await app.waitFor("id:provider-openai");
  await app.waitFor("id:provider-key-input-openai");
  await app.waitFor("id:toggle-provider-openai");

  // All providers start off in headless tests; no model dropdown is shown yet.
  expect(app.shows("id:provider-model-select")).toBe(false);
  expect(app.shows("id:provider-model-trigger")).toBe(false);

  // API key overrides accept the full value (the field is not remounted).
  await app.type("id:provider-key-input-openai", "sk-test");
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

test("lists genai providers with environment hints", async () => {
  const app = await open(".", WINDOW);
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
  const app = await open(".", WINDOW);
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
  const app = await open(".", WINDOW);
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
  const app = await open(".", WINDOW);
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
  const app = await open(".", WINDOW);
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
    // remain in the thread and messages are not collapsed.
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
    const app = await open(".", WINDOW);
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

test("asks clarifying questions with the ask_user tool", async () => {
  const dir = makeWorkspace("ask-user");
  await mkdir(dir, { recursive: true });
  try {
    const app = await open(".", WINDOW);
    // Enable notifications so the question notification path is exercised too.
    await app.press("id:open-settings-dialog");
    await app.waitFor("id:settings-dialog");
    await app.waitFor("id:toggle-notify-response");
    await app.press("id:toggle-notify-response");
    await app.waitUntil(() => app.texts().filter((t) => t === "オン").length === 2);
    await app.press("id:close-settings-dialog");
    await app.waitUntil(() => !app.shows("id:settings-dialog"));

    await app.type("id:workspace-input", dir);
    await app.submit("id:workspace-input");
    await app.type("id:message-input", "質問して");
    await app.press("id:send");
    await app.waitFor("id:question-panel");
    expect(app.texts()).toContain("エージェントからの質問");
    expect(app.texts().some((t) => t.includes("どのファイルを編集しますか？"))).toBe(true);
    expect(app.texts().some((t) => t.includes("変更の期限や条件はありますか？"))).toBe(true);
    // Waiting for the answer keeps the turn active (Send shows Stop).
    expect(app.shows("id:stop")).toBe(true);
    expect(app.shows("id:send")).toBe(false);

    // Empty answers are rejected inside the question panel.
    await app.press("id:answer-question");
    await app.waitFor("id:question-error");
    expect(app.texts().some((t) => t.includes("エラー: 回答を入力してください。"))).toBe(true);

    // Typing clears the error; answering resumes the turn.
    await app.type("id:question-answer-input", "README.md を編集して、今日中にお願いします");
    expect(app.shows("id:question-error")).toBe(false);
    await app.press("id:answer-question");
    await app.waitUntil(() => !app.shows("id:question-panel"));
    await app.waitFor("text:回答ありがとうございます。完了です。");
    await app.waitFor("id:send");

    // The grouped tool log contains ask_user and the answer sent back.
    expect(app.shows("id:toggle-tool-calls-1")).toBe(true);
    await app.press("id:toggle-tool-calls-1");
    await app.waitUntil(() => app.texts().some((t) => t.includes("User answered:")));
    expect(
      app.texts().some((t) => t.includes("README.md を編集して、今日中にお願いします")),
    ).toBe(true);
  } finally {
    await removeWorkspace(dir);
  }
});

test("configures the context limit from settings and the review pane footer", async () => {
  const app = await open(".", WINDOW);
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
  const app = await open(".", WINDOW);
  await app.press("id:compact-context");
  await app.waitFor("text:エラー: 圧縮できる会話がありません。");
});

test("/compact reports when there is nothing to compress and clears the input", async () => {
  const app = await open(".", WINDOW);
  await app.type("id:message-input", "/compact");
  await app.press("id:send");
  await app.waitFor("text:エラー: 圧縮できる会話がありません。");
  expect(app.value("id:message-input")).toBe("");
});

test("shows slash command candidates in the composer", async () => {
  const app = await open(".", WINDOW);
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
  const app = await open(".", WINDOW);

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
    const app = await open(".", WINDOW);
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
  const app = await open(".", { ...WINDOW, platform: "windows" });
  expect(app.quit()).toBe(false);
  await app.type("id:message-input", "/exit");
  expect(app.value("id:message-input")).toBe("/exit");
  await app.press("id:send");
  expect(app.value("id:message-input")).toBe("");
  await app.waitUntil(() => app.quit());
  expect(app.quit()).toBe(true);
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
    expect(app.texts()).toContain("承認待ち: 0 件");
  } finally {
    await removeWorkspace(dir);
  }
});

test("configures MCP servers and approves discovered MCP tool calls", async () => {
  const dir = makeWorkspace("mcp");
  await mkdir(dir, { recursive: true });
  try {
    const app = await open(".", WINDOW);
    await app.press("id:open-settings-dialog");
    await app.waitFor("id:settings-dialog");
    await app.press("id:settings-tab-mcp");
    await app.waitFor("id:mcp-name-input");
    await app.waitFor("id:mcp-search-input");
    expect(app.texts()).toContain("MCP サーバーは登録されていません。");

    // The add form comes before the search field and the server list.
    const addLayout = app.layout("id:mcp-name-input");
    const searchLayout = app.layout("id:mcp-search-input");
    expect(addLayout !== null && searchLayout !== null).toBe(true);
    if (addLayout && searchLayout) {
      expect(addLayout.y).toBeLessThan(searchLayout.y);
    }

    // Switching the transport shows the matching form fields.
    await app.press("id:mcp-transport-http");
    await app.waitFor("id:mcp-url-input");
    await app.waitFor("id:mcp-headers-input");
    expect(app.shows("id:mcp-command-input")).toBe(false);
    expect(app.shows("id:mcp-env-input")).toBe(false);
    await app.type("id:mcp-url-input", "https://example.test/mcp");
    expect(app.value("id:mcp-url-input")).toBe("https://example.test/mcp");
    await app.press("id:mcp-transport-stdio");
    await app.waitFor("id:mcp-command-input");
    await app.waitFor("id:mcp-env-input");
    expect(app.shows("id:mcp-url-input")).toBe(false);
    expect(app.shows("id:mcp-headers-input")).toBe(false);

    // Add a stdio server with environment variables; headless runs a
    // deterministic mock connection.
    await app.type("id:mcp-name-input", "mock");
    await app.type("id:mcp-command-input", "node");
    await app.type("id:mcp-args-input", "server.js --stdio");
    await app.type("id:mcp-env-input", "API_KEY=secret\nLOG_LEVEL=debug");
    expect(app.value("id:mcp-name-input")).toBe("mock");
    await app.press("id:add-mcp-server");
    await app.waitFor("id:remove-mcp-server-0");
    await app.waitFor("text:接続済み（1 ツール）");
    expect(app.texts()).toContain("stdio: node server.js --stdio");
    expect(app.texts()).toContain("環境変数: API_KEY, LOG_LEVEL");
    expect(app.texts()).toContain("echo");
    expect(app.texts()).toContain("Echoes text back (headless mock MCP tool).");
    expect(app.value("id:mcp-name-input")).toBe("");
    expect(app.value("id:mcp-command-input")).toBe("");
    expect(app.value("id:mcp-env-input")).toBe("");

    // Disabling disconnects; re-enabling reconnects.
    await app.press("id:toggle-mcp-server-0");
    await app.waitUntil(() => app.texts().includes("オフ"));
    expect(app.shows("text:接続済み（1 ツール）")).toBe(false);
    await app.press("id:toggle-mcp-server-0");
    await app.waitFor("text:接続済み（1 ツール）");

    // Add a Streamable HTTP server with custom headers too.
    await app.press("id:mcp-transport-http");
    await app.waitFor("id:mcp-url-input");
    await app.waitFor("id:mcp-headers-input");
    await app.type("id:mcp-name-input", "remote");
    await app.type("id:mcp-url-input", "https://example.test/mcp");
    await app.type("id:mcp-headers-input", "Authorization: Bearer token\nX-Test: yes");
    await app.press("id:add-mcp-server");
    await app.waitFor("id:remove-mcp-server-1");
    expect(
      app.texts().some((t) => t === "Streamable HTTP: https://example.test/mcp"),
    ).toBe(true);
    expect(app.texts()).toContain("ヘッダー: Authorization, X-Test");
    // The form resets to stdio and clears the draft fields.
    await app.waitFor("id:mcp-command-input");
    expect(app.shows("id:mcp-headers-input")).toBe(false);
    expect(app.value("id:mcp-command-input")).toBe("");
    await app.press("id:mcp-transport-http");
    await app.waitFor("id:mcp-headers-input");
    expect(app.value("id:mcp-headers-input")).toBe("");
    expect(app.value("id:mcp-url-input")).toBe("");

    // Search filters the server cards by name, transport, env/header names
    // and tools; no match shows an empty message.
    await app.type("id:mcp-search-input", "remote");
    await app.waitFor("id:remove-mcp-server-1");
    await app.waitUntil(() => !app.shows("id:remove-mcp-server-0"));
    expect(app.shows("id:remove-mcp-server-1")).toBe(true);
    await app.clear("id:mcp-search-input");
    await app.type("id:mcp-search-input", "api_key");
    await app.waitFor("id:remove-mcp-server-0");
    await app.waitUntil(() => !app.shows("id:remove-mcp-server-1"));
    expect(app.shows("id:remove-mcp-server-0")).toBe(true);
    await app.clear("id:mcp-search-input");
    await app.type("id:mcp-search-input", "zzz");
    await app.waitFor("text:一致する MCP サーバーがありません");
    expect(app.shows("id:mcp-server-0")).toBe(false);
    expect(app.shows("id:mcp-server-1")).toBe(false);
    await app.clear("id:mcp-search-input");
    await app.waitFor("id:remove-mcp-server-0");
    await app.waitFor("id:remove-mcp-server-1");

    // Configuration survives closing and reopening settings; the search is
    // reset when the settings page is reopened.
    await app.type("id:mcp-search-input", "remote");
    await app.waitUntil(() => !app.shows("id:remove-mcp-server-0"));
    await app.press("id:close-settings-dialog");
    await app.waitUntil(() => !app.shows("id:settings-dialog"));
    await app.press("id:open-settings-dialog");
    await app.waitFor("id:settings-dialog");
    await app.press("id:settings-tab-mcp");
    await app.waitFor("id:remove-mcp-server-0");
    await app.waitFor("id:remove-mcp-server-1");
    expect(app.value("id:mcp-search-input")).toBe("");
    expect(app.texts()).toContain("stdio: node server.js --stdio");
    expect(app.texts()).toContain("環境変数: API_KEY, LOG_LEVEL");
    expect(app.texts()).toContain("ヘッダー: Authorization, X-Test");
    await app.press("id:close-settings-dialog");
    await app.waitUntil(() => !app.shows("id:settings-dialog"));

    // The Mock provider asks for the connected server's echo tool.
    await app.type("id:workspace-input", dir);
    await app.submit("id:workspace-input");
    await app.type("id:message-input", "MCP ツールを実行して");
    await app.press("id:send");
    await app.waitFor("id:approve");
    expect(app.texts().some((t) => t.includes("MCP: mock/echo"))).toBe(true);
    expect(
      app.texts().some((t) => t.includes("MCP サーバー: mock") && t.includes("ツール: echo")),
    ).toBe(true);
    expect(app.texts().some((t) => t.includes('"text": "hello mcp"'))).toBe(true);
    expect(app.texts()).toContain("承認して実行");

    // Nothing runs before approval; approving calls the tool and returns its
    // result to the model.
    await app.press("id:approve");
    await app.waitFor("text:MCP ツールを実行しました。完了です。");
    // Tool calls and results are grouped in one collapsed accordion.
    expect(app.texts().some((t) => t.includes("ツール: mcp__mock__echo"))).toBe(false);
    expect(app.texts().some((t) => t.includes("MCP echo from mock: hello mcp"))).toBe(false);
    await app.press("id:toggle-tool-calls-1");
    await app.waitUntil(() =>
      app.texts().some((t) => t.includes("MCP echo from mock: hello mcp")),
    );
    expect(app.texts().some((t) => t.includes("ツール: mcp__mock__echo"))).toBe(true);
    await app.waitFor("id:send");
  } finally {
    await removeWorkspace(dir);
  }
});

test("uses search MCP templates with required credentials", async () => {
  const app = await open(".", WINDOW);
  await app.press("id:open-settings-dialog");
  await app.waitFor("id:settings-dialog");
  await app.press("id:settings-tab-mcp");
  await app.waitFor("id:mcp-search-templates-toggle");
  // The accordion starts collapsed; its template buttons are hidden.
  expect(app.shows("id:mcp-template-tavily")).toBe(false);
  expect(app.layout("id:mcp-template-tavily")).toBe(null);
  await app.press("id:mcp-search-templates-toggle");
  await app.waitFor("id:mcp-template-tavily");
  await app.waitFor("id:mcp-template-exa");
  await app.waitFor("id:mcp-template-brave");
  await app.waitFor("id:mcp-template-perplexity");

  // Template buttons are stacked vertically inside their card.
  const tavilyLayout = app.layout("id:mcp-template-tavily");
  const exaLayout = app.layout("id:mcp-template-exa");
  const braveLayout = app.layout("id:mcp-template-brave");
  const perplexityLayout = app.layout("id:mcp-template-perplexity");
  expect(
    tavilyLayout !== null &&
      exaLayout !== null &&
      braveLayout !== null &&
      perplexityLayout !== null,
  ).toBe(true);
  if (tavilyLayout && exaLayout && braveLayout && perplexityLayout) {
    expect(Math.abs(tavilyLayout.x - exaLayout.x)).toBeLessThanOrEqual(1);
    expect(Math.abs(exaLayout.x - braveLayout.x)).toBeLessThanOrEqual(1);
    expect(Math.abs(braveLayout.x - perplexityLayout.x)).toBeLessThanOrEqual(1);
    expect(tavilyLayout.y).toBeLessThan(exaLayout.y);
    expect(exaLayout.y).toBeLessThan(braveLayout.y);
    expect(braveLayout.y).toBeLessThan(perplexityLayout.y);
  }

  // Search templates live in their own card, separate from and above the
  // normal add-server form. None is registered yet.
  const templatesCard = app.layout("id:mcp-search-templates");
  const addFormCard = app.layout("id:mcp-add-server-form");
  expect(templatesCard !== null && addFormCard !== null).toBe(true);
  if (templatesCard && addFormCard) {
    expect(templatesCard.y + templatesCard.height).toBeLessThanOrEqual(addFormCard.y);
  }
  expect(app.texts()).toContain("検索 MCP を追加");
  expect(app.texts()).not.toContain("登録済み");
  // Collapsing hides the templates again; reopening restores them.
  await app.press("id:mcp-search-templates-toggle");
  await app.waitUntil(() => app.layout("id:mcp-template-tavily") === null);
  await app.press("id:mcp-search-templates-toggle");
  await app.waitFor("id:mcp-template-tavily");

  // Tavily loads the HTTP endpoint and an Authorization header; adding
  // without a Bearer token shows an error and adds nothing.
  await app.press("id:mcp-template-tavily");
  await app.waitFor("id:mcp-url-input");
  await app.waitFor("id:mcp-headers-input");
  expect(app.value("id:mcp-name-input")).toBe("Tavily");
  expect(app.value("id:mcp-url-input")).toBe("https://mcp.tavily.com/mcp/");
  expect(app.value("id:mcp-headers-input")).toBe("Authorization: Bearer ");
  expect(app.shows("id:mcp-command-input")).toBe(false);
  await app.press("id:add-mcp-server");
  await app.waitFor("id:mcp-error");
  expect(
    app.texts().some((t) => t.includes("エラー: Tavily は Bearer トークン必須")),
  ).toBe(true);
  expect(app.shows("id:mcp-server-0")).toBe(false);
  await app.type("id:mcp-headers-input", "tvly-secret");
  expect(app.value("id:mcp-headers-input")).toBe("Authorization: Bearer tvly-secret");
  await app.press("id:add-mcp-server");
  await app.waitFor("id:remove-mcp-server-0");
  expect(app.texts()).toContain("Streamable HTTP: https://mcp.tavily.com/mcp/");
  expect(app.texts()).toContain("ヘッダー: Authorization");
  expect(app.shows("id:mcp-error")).toBe(false);
  expect(app.value("id:mcp-name-input")).toBe("");
  await app.waitFor("id:mcp-command-input");

  // Tavily is now registered: its template shows 登録済み and cannot be
  // selected again, so the form stays empty after pressing it.
  await app.waitUntil(
    () => app.texts().filter((t) => t === "登録済み").length === 1,
  );
  let blocked = false;
  try {
    await app.press("id:mcp-template-tavily");
  } catch {
    blocked = true;
  }
  expect(blocked).toBe(true);
  expect(app.value("id:mcp-name-input")).toBe("");
  expect(app.shows("id:mcp-headers-input")).toBe(false);

  // Exa needs no credentials and is added directly.
  await app.press("id:mcp-template-exa");
  await app.waitUntil(() => app.value("id:mcp-name-input") === "Exa");
  expect(app.value("id:mcp-url-input")).toBe("https://mcp.exa.ai/mcp");
  expect(app.value("id:mcp-headers-input")).toBe("");
  await app.press("id:add-mcp-server");
  await app.waitFor("id:remove-mcp-server-1");
  expect(app.texts().some((t) => t === "Streamable HTTP: https://mcp.exa.ai/mcp")).toBe(
    true,
  );
  await app.waitUntil(
    () => app.texts().filter((t) => t === "登録済み").length === 2,
  );
  blocked = false;
  try {
    await app.press("id:mcp-template-exa");
  } catch {
    blocked = true;
  }
  expect(blocked).toBe(true);
  expect(app.value("id:mcp-name-input")).toBe("");

  // Brave Search API loads the stdio command and requires BRAVE_API_KEY.
  await app.press("id:mcp-template-brave");
  await app.waitUntil(() => app.value("id:mcp-name-input") === "Brave Search API");
  await app.waitFor("id:mcp-command-input");
  expect(app.value("id:mcp-command-input")).toBe("npx");
  expect(app.value("id:mcp-args-input")).toBe(
    "-y @brave/brave-search-mcp-server --transport stdio",
  );
  expect(app.value("id:mcp-env-input")).toBe("BRAVE_API_KEY=");
  expect(app.shows("id:mcp-url-input")).toBe(false);
  await app.press("id:add-mcp-server");
  await app.waitFor("id:mcp-error");
  expect(
    app
      .texts()
      .some((t) => t.includes("エラー: Brave Search API は環境変数 BRAVE_API_KEY が必須")),
  ).toBe(true);
  expect(app.shows("id:mcp-server-2")).toBe(false);
  await app.type("id:mcp-env-input", "bsa-secret");
  await app.press("id:add-mcp-server");
  await app.waitFor("id:remove-mcp-server-2");
  expect(app.texts()).toContain(
    "stdio: npx -y @brave/brave-search-mcp-server --transport stdio",
  );
  expect(app.texts()).toContain("環境変数: BRAVE_API_KEY");
  expect(app.shows("id:mcp-error")).toBe(false);
  await app.waitUntil(
    () => app.texts().filter((t) => t === "登録済み").length === 3,
  );
  blocked = false;
  try {
    await app.press("id:mcp-template-brave");
  } catch {
    blocked = true;
  }
  expect(blocked).toBe(true);
  expect(app.value("id:mcp-name-input")).toBe("");

  // Perplexity is also an HTTP template requiring a Bearer token.
  await app.press("id:mcp-template-perplexity");
  await app.waitUntil(() => app.value("id:mcp-name-input") === "Perplexity");
  expect(app.value("id:mcp-url-input")).toBe("https://api.perplexity.ai/mcp");
  expect(app.value("id:mcp-headers-input")).toBe("Authorization: Bearer ");
  await app.press("id:add-mcp-server");
  await app.waitFor("id:mcp-error");
  expect(
    app.texts().some((t) => t.includes("エラー: Perplexity は Bearer トークン必須")),
  ).toBe(true);
  expect(app.shows("id:mcp-server-3")).toBe(false);
  await app.type("id:mcp-headers-input", "pplx-secret");
  expect(app.value("id:mcp-headers-input")).toBe("Authorization: Bearer pplx-secret");
  await app.press("id:add-mcp-server");
  await app.waitFor("id:remove-mcp-server-3");
  expect(app.texts()).toContain("Streamable HTTP: https://api.perplexity.ai/mcp");
  expect(app.texts()).toContain("ヘッダー: Authorization");
  expect(app.shows("id:mcp-error")).toBe(false);
  await app.waitUntil(
    () => app.texts().filter((t) => t === "登録済み").length === 4,
  );
  blocked = false;
  try {
    await app.press("id:mcp-template-perplexity");
  } catch {
    blocked = true;
  }
  expect(blocked).toBe(true);
  expect(app.value("id:mcp-name-input")).toBe("");

  await app.press("id:close-settings-dialog");
  await app.waitUntil(() => !app.shows("id:settings-dialog"));
  // Reopening settings resets the accordion to collapsed.
  await app.press("id:open-settings-dialog");
  await app.waitFor("id:settings-dialog");
  await app.press("id:settings-tab-mcp");
  await app.waitFor("id:mcp-search-templates-toggle");
  expect(app.layout("id:mcp-template-tavily")).toBe(null);
  expect(app.layout("id:mcp-template-playwright")).toBe(null);
  await app.press("id:close-settings-dialog");
  await app.waitUntil(() => !app.shows("id:settings-dialog"));
});

test("adds browser automation MCP templates and lists them under ブラウザ操作", async () => {
  const app = await open(".", WINDOW);
  await app.press("id:open-settings-dialog");
  await app.waitFor("id:settings-dialog");
  await app.press("id:settings-tab-mcp");
  await app.waitFor("id:mcp-browser-templates-toggle");

  // The browser templates live in their own collapsed accordion, below the
  // search templates and above the add-server form.
  expect(app.shows("id:mcp-browser-templates")).toBe(true);
  expect(app.layout("id:mcp-template-playwright")).toBe(null);
  const searchCard = app.layout("id:mcp-search-templates");
  const browserCard = app.layout("id:mcp-browser-templates");
  const addForm = app.layout("id:mcp-add-server-form");
  expect(searchCard !== null && browserCard !== null && addForm !== null).toBe(true);
  if (searchCard && browserCard && addForm) {
    expect(searchCard.y).toBeLessThan(browserCard.y);
    expect(browserCard.y + browserCard.height).toBeLessThanOrEqual(addForm.y);
  }
  expect(app.texts()).toContain("ブラウザ操作 MCP を追加");
  // Search templates are still collapsed by the browser toggle.
  expect(app.layout("id:mcp-template-tavily")).toBe(null);

  await app.press("id:mcp-browser-templates-toggle");
  await app.waitFor("id:mcp-template-playwright");
  await app.waitFor("id:mcp-template-chrome-devtools");
  await app.waitFor("id:mcp-template-firefox");
  expect(app.layout("id:mcp-template-tavily")).toBe(null);

  // Template buttons are stacked vertically.
  const playwrightLayout = app.layout("id:mcp-template-playwright");
  const chromeLayout = app.layout("id:mcp-template-chrome-devtools");
  const firefoxLayout = app.layout("id:mcp-template-firefox");
  expect(
    playwrightLayout !== null && chromeLayout !== null && firefoxLayout !== null,
  ).toBe(true);
  if (playwrightLayout && chromeLayout && firefoxLayout) {
    expect(Math.abs(playwrightLayout.x - chromeLayout.x)).toBeLessThanOrEqual(1);
    expect(Math.abs(chromeLayout.x - firefoxLayout.x)).toBeLessThanOrEqual(1);
    expect(playwrightLayout.y).toBeLessThan(chromeLayout.y);
    expect(chromeLayout.y).toBeLessThan(firefoxLayout.y);
  }
  expect(app.texts()).toContain("認証不要");

  // Both accordions can be open at the same time.
  await app.press("id:mcp-search-templates-toggle");
  await app.waitFor("id:mcp-template-tavily");
  expect(app.layout("id:mcp-template-playwright")).not.toBe(null);

  // Playwright loads the npx command; adding it needs no credentials.
  await app.press("id:mcp-template-playwright");
  await app.waitUntil(() => app.value("id:mcp-name-input") === "Playwright");
  await app.waitFor("id:mcp-command-input");
  expect(app.value("id:mcp-command-input")).toBe("npx");
  expect(app.value("id:mcp-args-input")).toBe("@playwright/mcp@latest --headless");
  expect(app.value("id:mcp-env-input")).toBe("");
  expect(app.shows("id:mcp-url-input")).toBe(false);
  await app.press("id:add-mcp-server");
  await app.waitFor("id:remove-mcp-server-0");
  expect(app.texts()).toContain("stdio: npx @playwright/mcp@latest --headless");
  expect(app.shows("id:mcp-error")).toBe(false);
  await app.waitUntil(() => app.texts().filter((t) => t === "登録済み").length === 1);

  // Chrome Devtools.
  await app.press("id:mcp-template-chrome-devtools");
  await app.waitUntil(() => app.value("id:mcp-name-input") === "Chrome Devtools");
  expect(app.value("id:mcp-command-input")).toBe("npx");
  expect(app.value("id:mcp-args-input")).toBe(
    "-y chrome-devtools-mcp@latest --no-usage-statistics",
  );
  await app.press("id:add-mcp-server");
  await app.waitFor("id:remove-mcp-server-1");
  expect(app.texts()).toContain(
    "stdio: npx -y chrome-devtools-mcp@latest --no-usage-statistics",
  );
  await app.waitUntil(() => app.texts().filter((t) => t === "登録済み").length === 2);

  // Firefox MCP.
  await app.press("id:mcp-template-firefox");
  await app.waitUntil(() => app.value("id:mcp-name-input") === "Firefox MCP");
  expect(app.value("id:mcp-command-input")).toBe("npx");
  expect(app.value("id:mcp-args-input")).toBe(
    "-y @mozilla/firefox-mcp@latest --headless --viewport 1280x720",
  );
  await app.press("id:add-mcp-server");
  await app.waitFor("id:remove-mcp-server-2");
  expect(app.texts()).toContain(
    "stdio: npx -y @mozilla/firefox-mcp@latest --headless --viewport 1280x720",
  );
  await app.waitUntil(() => app.texts().filter((t) => t === "登録済み").length === 3);

  // Every browser template is now registered and cannot be selected again.
  for (const id of [
    "mcp-template-playwright",
    "mcp-template-chrome-devtools",
    "mcp-template-firefox",
  ]) {
    let blocked = false;
    try {
      await app.press(`id:${id}`);
    } catch {
      blocked = true;
    }
    expect(blocked).toBe(true);
  }
  expect(app.value("id:mcp-name-input")).toBe("");

  // Browser servers are listed under the ブラウザ操作 category, above MCP一覧.
  expect(app.texts()).toContain("ブラウザ操作");
  expect(app.texts()).not.toContain("登録済みのブラウザ操作プロバイダーはありません。");
  const browserSection = app.layout("id:mcp-browser-providers");
  const listSection = app.layout("id:mcp-mcp-list");
  const searchSection = app.layout("id:mcp-search-providers");
  expect(
    browserSection !== null && listSection !== null && searchSection !== null,
  ).toBe(true);
  if (browserSection && listSection && searchSection) {
    expect(searchSection.y).toBeLessThan(browserSection.y);
    expect(browserSection.y).toBeLessThan(listSection.y);
    expect(browserSection.y + browserSection.height).toBeLessThanOrEqual(listSection.y);
  }
  for (const index of [0, 1, 2]) {
    const card = app.layout(`id:mcp-server-${index}`);
    expect(card).not.toBe(null);
    if (card && browserSection) {
      expect(card.y).toBeGreaterThanOrEqual(browserSection.y);
      expect(card.y + card.height).toBeLessThanOrEqual(
        browserSection.y + browserSection.height,
      );
    }
  }
  expect(app.texts()).toContain("登録済みの検索プロバイダーはありません。");

  // The category is kept by the `for: "browseruse"` tag even after editing the
  // server away from the template command.
  await app.press("id:edit-mcp-server-0");
  await app.waitFor("id:edit-mcp-server-dialog");
  await app.clear("id:mcp-edit-name-input");
  await app.type("id:mcp-edit-name-input", "my-browser");
  await app.clear("id:mcp-edit-args-input");
  await app.type("id:mcp-edit-args-input", "server.js");
  await app.press("id:save-edit-mcp-server");
  await app.waitUntil(() => !app.shows("id:edit-mcp-server-dialog"));
  expect(app.texts()).toContain("stdio: npx server.js");
  expect(app.texts().filter((t) => t === "登録済み").length).toBe(2);
  const editedCard = app.layout("id:mcp-server-0");
  const browserAfterEdit = app.layout("id:mcp-browser-providers");
  expect(editedCard !== null && browserAfterEdit !== null).toBe(true);
  if (editedCard && browserAfterEdit) {
    expect(editedCard.y).toBeGreaterThanOrEqual(browserAfterEdit.y);
    expect(editedCard.y + editedCard.height).toBeLessThanOrEqual(
      browserAfterEdit.y + browserAfterEdit.height,
    );
  }

  await app.press("id:close-settings-dialog");
  await app.waitUntil(() => !app.shows("id:settings-dialog"));
});

test("clears MCP add-server fields with the clear button", async () => {
  const app = await open(".", WINDOW);
  await app.press("id:open-settings-dialog");
  await app.waitFor("id:settings-dialog");
  await app.press("id:settings-tab-mcp");
  await app.waitFor("id:mcp-search-templates-toggle");
  await app.press("id:mcp-search-templates-toggle");
  await app.waitFor("id:mcp-template-tavily");

  // The クリア button sits to the left of 追加.
  const clearLayout = app.layout("id:clear-mcp-draft");
  const addLayout = app.layout("id:add-mcp-server");
  expect(clearLayout !== null && addLayout !== null).toBe(true);
  if (clearLayout && addLayout) {
    expect(clearLayout.x).toBeLessThan(addLayout.x);
  }

  // Clear the HTTP draft (including its error).
  await app.press("id:mcp-template-tavily");
  await app.waitFor("id:mcp-url-input");
  expect(app.value("id:mcp-name-input")).toBe("Tavily");
  await app.press("id:add-mcp-server");
  await app.waitFor("id:mcp-error");
  await app.press("id:clear-mcp-draft");
  expect(app.value("id:mcp-name-input")).toBe("");
  await app.waitFor("id:mcp-command-input");
  expect(app.shows("id:mcp-url-input")).toBe(false);
  expect(app.shows("id:mcp-headers-input")).toBe(false);
  expect(app.shows("id:mcp-error")).toBe(false);
  // No server was added, so the template is still selectable.
  expect(
    app.texts().filter((t) => t === "登録済み").length,
  ).toBe(0);

  // Clear the stdio draft too.
  await app.press("id:mcp-template-brave");
  await app.waitUntil(() => app.value("id:mcp-name-input") === "Brave Search API");
  expect(app.value("id:mcp-command-input")).toBe("npx");
  expect(app.value("id:mcp-args-input")).toBe(
    "-y @brave/brave-search-mcp-server --transport stdio",
  );
  expect(app.value("id:mcp-env-input")).toBe("BRAVE_API_KEY=");
  await app.press("id:clear-mcp-draft");
  expect(app.value("id:mcp-name-input")).toBe("");
  expect(app.value("id:mcp-command-input")).toBe("");
  expect(app.value("id:mcp-args-input")).toBe("");
  expect(app.value("id:mcp-env-input")).toBe("");

  await app.press("id:close-settings-dialog");
  await app.waitUntil(() => !app.shows("id:settings-dialog"));
});

test("edits an MCP server in a modal and updates template registration", async () => {
  const app = await open(".", WINDOW);
  await app.press("id:open-settings-dialog");
  await app.waitFor("id:settings-dialog");
  await app.press("id:settings-tab-mcp");
  await app.waitFor("id:mcp-name-input");
  await app.waitFor("id:mcp-search-templates-toggle");
  await app.press("id:mcp-search-templates-toggle");
  await app.waitFor("id:mcp-template-tavily");

  await app.type("id:mcp-name-input", "editable");
  await app.type("id:mcp-command-input", "node");
  await app.type("id:mcp-args-input", "old.js --flag");
  await app.type("id:mcp-env-input", "OLD_KEY=old");
  await app.press("id:add-mcp-server");
  await app.waitFor("id:edit-mcp-server-0");
  await app.waitFor("text:接続済み（1 ツール）");

  // The modal is prefilled with the server values; cancel discards changes.
  await app.press("id:edit-mcp-server-0");
  await app.waitFor("id:edit-mcp-server-dialog");
  expect(app.value("id:mcp-edit-name-input")).toBe("editable");
  expect(app.value("id:mcp-edit-command-input")).toBe("node");
  expect(app.value("id:mcp-edit-args-input")).toBe("old.js --flag");
  expect(app.value("id:mcp-edit-env-input")).toBe("OLD_KEY=old");
  expect(app.shows("id:mcp-edit-url-input")).toBe(false);
  await app.type("id:mcp-edit-name-input", "-changed");
  await app.press("id:cancel-edit-mcp-server");
  await app.waitUntil(() => !app.shows("id:edit-mcp-server-dialog"));
  expect(app.texts()).toContain("stdio: node old.js --flag");
  expect(app.texts()).toContain("環境変数: OLD_KEY");

  // Edit the stdio fields and name; updating reconnects in the same card.
  await app.press("id:edit-mcp-server-0");
  await app.waitFor("id:edit-mcp-server-dialog");
  await app.clear("id:mcp-edit-name-input");
  await app.type("id:mcp-edit-name-input", "edited");
  await app.clear("id:mcp-edit-args-input");
  await app.type("id:mcp-edit-args-input", "new.js");
  await app.clear("id:mcp-edit-env-input");
  await app.type("id:mcp-edit-env-input", "NEW_KEY=new");
  await app.press("id:save-edit-mcp-server");
  await app.waitUntil(() => !app.shows("id:edit-mcp-server-dialog"));
  await app.waitFor("id:edit-mcp-server-0");
  expect(app.texts()).toContain("edited");
  expect(app.texts()).toContain("stdio: node new.js");
  expect(app.texts()).toContain("環境変数: NEW_KEY");
  expect(app.texts()).not.toContain("環境変数: OLD_KEY");
  await app.waitFor("text:接続済み（1 ツール）");

  // Switch the same entry from stdio to Streamable HTTP.
  await app.press("id:edit-mcp-server-0");
  await app.waitFor("id:edit-mcp-server-dialog");
  await app.press("id:mcp-edit-transport-http");
  await app.waitFor("id:mcp-edit-url-input");
  expect(app.shows("id:mcp-edit-command-input")).toBe(false);
  await app.type("id:mcp-edit-url-input", "https://example.test/mcp");
  await app.type("id:mcp-edit-headers-input", "X-Test: yes");
  await app.press("id:save-edit-mcp-server");
  await app.waitUntil(() => !app.shows("id:edit-mcp-server-dialog"));
  expect(app.texts()).toContain("Streamable HTTP: https://example.test/mcp");
  expect(app.texts()).toContain("ヘッダー: X-Test");

  // Editing into a search template requires its credentials, and the
  // template button becomes registered afterwards.
  await app.press("id:edit-mcp-server-0");
  await app.waitFor("id:edit-mcp-server-dialog");
  await app.clear("id:mcp-edit-name-input");
  await app.type("id:mcp-edit-name-input", "Tavily");
  await app.clear("id:mcp-edit-url-input");
  await app.type("id:mcp-edit-url-input", "https://mcp.tavily.com/mcp/");
  await app.clear("id:mcp-edit-headers-input");
  await app.press("id:save-edit-mcp-server");
  await app.waitFor("id:mcp-edit-error");
  expect(
    app.texts().some((t) => t.includes("エラー: Tavily は Bearer トークン必須")),
  ).toBe(true);
  expect(app.shows("id:edit-mcp-server-dialog")).toBe(true);
  await app.type("id:mcp-edit-headers-input", "Authorization: Bearer tvly-secret");
  await app.press("id:save-edit-mcp-server");
  await app.waitUntil(() => !app.shows("id:edit-mcp-server-dialog"));
  expect(app.texts()).toContain("Streamable HTTP: https://mcp.tavily.com/mcp/");
  expect(app.texts()).toContain("ヘッダー: Authorization");
  await app.waitUntil(
    () => app.texts().filter((t) => t === "登録済み").length === 1,
  );

  // Editing it away from the Tavily name/endpoint releases the template.
  await app.press("id:edit-mcp-server-0");
  await app.waitFor("id:edit-mcp-server-dialog");
  await app.clear("id:mcp-edit-name-input");
  await app.type("id:mcp-edit-name-input", "custom");
  await app.clear("id:mcp-edit-url-input");
  await app.type("id:mcp-edit-url-input", "https://custom.example/mcp");
  await app.clear("id:mcp-edit-headers-input");
  await app.press("id:save-edit-mcp-server");
  await app.waitUntil(() => !app.shows("id:edit-mcp-server-dialog"));
  expect(app.texts()).toContain("Streamable HTTP: https://custom.example/mcp");
  expect(app.texts().filter((t) => t === "登録済み").length).toBe(0);
  expect(app.texts()).toContain("Bearer トークン必須");

  await app.press("id:close-settings-dialog");
  await app.waitUntil(() => !app.shows("id:settings-dialog"));
});

test("validates MCP edits and preserves the disabled state", async () => {
  const app = await open(".", WINDOW);
  await app.press("id:open-settings-dialog");
  await app.waitFor("id:settings-dialog");
  await app.press("id:settings-tab-mcp");

  await app.type("id:mcp-name-input", "alpha");
  await app.type("id:mcp-command-input", "node");
  await app.type("id:mcp-args-input", "a.js");
  await app.press("id:add-mcp-server");
  await app.waitFor("id:edit-mcp-server-0");
  await app.type("id:mcp-name-input", "beta");
  await app.type("id:mcp-command-input", "node");
  await app.type("id:mcp-args-input", "b.js");
  await app.press("id:add-mcp-server");
  await app.waitFor("id:edit-mcp-server-1");

  await app.press("id:toggle-mcp-server-0");
  // The disabled card shows オフ both as its status and its toggle label.
  await app.waitUntil(() => app.texts().filter((t) => t === "オフ").length === 2);

  // Empty and duplicate names stay in the modal with an error.
  await app.press("id:edit-mcp-server-0");
  await app.waitFor("id:edit-mcp-server-dialog");
  await app.clear("id:mcp-edit-name-input");
  await app.press("id:save-edit-mcp-server");
  await app.waitFor("id:mcp-edit-error");
  expect(
    app.texts().some((t) => t.includes("エラー: MCP サーバー名を入力してください。")),
  ).toBe(true);
  await app.type("id:mcp-edit-name-input", "BETA");
  await app.press("id:save-edit-mcp-server");
  await app.waitUntil(() =>
    app
      .texts()
      .some((t) => t.includes("エラー: 同じ名前の MCP サーバーが既にあります: BETA")),
  );
  expect(app.shows("id:edit-mcp-server-dialog")).toBe(true);

  await app.clear("id:mcp-edit-name-input");
  await app.type("id:mcp-edit-name-input", "gamma");
  await app.press("id:save-edit-mcp-server");
  await app.waitUntil(() => !app.shows("id:edit-mcp-server-dialog"));
  expect(app.texts()).toContain("gamma");
  expect(app.texts()).toContain("beta");
  expect(app.shows("id:mcp-server-1")).toBe(true);
  expect(app.shows("id:mcp-server-2")).toBe(false);
  // gamma stays off and beta stays the only connected server.
  expect(app.texts().filter((t) => t === "オフ").length).toBe(2);
  expect(
    app.texts().filter((t) => t === "接続済み（1 ツール）").length,
  ).toBe(1);

  // The header close button also discards edits.
  await app.press("id:edit-mcp-server-0");
  await app.waitFor("id:edit-mcp-server-dialog");
  await app.type("id:mcp-edit-name-input", "-temp");
  await app.press("id:close-edit-mcp-server");
  await app.waitUntil(() => !app.shows("id:edit-mcp-server-dialog"));
  expect(app.texts()).toContain("gamma");
  expect(app.texts()).not.toContain("gamma-temp");

  await app.press("id:close-settings-dialog");
  await app.waitUntil(() => !app.shows("id:settings-dialog"));
});

test("separates search providers from the general MCP server list", async () => {
  const app = await open(".", WINDOW);
  await app.press("id:open-settings-dialog");
  await app.waitFor("id:settings-dialog");
  await app.press("id:settings-tab-mcp");
  await app.waitFor("id:mcp-name-input");

  // A normal custom server belongs to MCP一覧; the search category is empty.
  await app.type("id:mcp-name-input", "filesystem-server");
  await app.type("id:mcp-command-input", "node");
  await app.type("id:mcp-args-input", "fs.js");
  await app.press("id:add-mcp-server");
  await app.waitFor("id:mcp-server-0");
  expect(app.texts()).toContain("検索プロバイダー");
  expect(app.texts()).toContain("MCP一覧");
  expect(app.texts()).toContain("登録済みの検索プロバイダーはありません。");

  // A server added from a search template (Exa) has for: "search" and is
  // listed under 検索プロバイダー.
  await app.waitFor("id:mcp-search-templates-toggle");
  await app.press("id:mcp-search-templates-toggle");
  await app.waitFor("id:mcp-template-exa");
  await app.press("id:mcp-template-exa");
  await app.waitUntil(() => app.value("id:mcp-name-input") === "Exa");
  await app.press("id:add-mcp-server");
  await app.waitFor("id:mcp-server-1");
  expect(app.texts()).not.toContain("登録済みの検索プロバイダーはありません。");
  expect(app.texts().filter((t) => t === "登録済み").length).toBe(1);

  const searchSection = app.layout("id:mcp-search-providers");
  const listSection = app.layout("id:mcp-mcp-list");
  const exaCard = app.layout("id:mcp-server-1");
  const filesystemCard = app.layout("id:mcp-server-0");
  expect(
    searchSection !== null &&
      listSection !== null &&
      exaCard !== null &&
      filesystemCard !== null,
  ).toBe(true);
  if (searchSection && listSection && exaCard && filesystemCard) {
    expect(searchSection.y).toBeLessThan(listSection.y);
    expect(exaCard.x).toBeGreaterThanOrEqual(searchSection.x);
    expect(exaCard.y).toBeGreaterThanOrEqual(searchSection.y);
    expect(exaCard.y + exaCard.height).toBeLessThanOrEqual(
      searchSection.y + searchSection.height,
    );
    expect(filesystemCard.y).toBeGreaterThanOrEqual(listSection.y);
    expect(exaCard.y).toBeLessThan(filesystemCard.y);
  }

  // Editing the template-added server away from the Exa endpoint keeps the
  // internal for: "search" tag, so it stays under 検索プロバイダー while the
  // Exa template becomes selectable again.
  await app.press("id:edit-mcp-server-1");
  await app.waitFor("id:edit-mcp-server-dialog");
  await app.clear("id:mcp-edit-name-input");
  await app.type("id:mcp-edit-name-input", "my-search");
  await app.clear("id:mcp-edit-url-input");
  await app.type("id:mcp-edit-url-input", "https://custom.example/search");
  await app.press("id:save-edit-mcp-server");
  await app.waitUntil(() => !app.shows("id:edit-mcp-server-dialog"));
  expect(app.texts()).toContain("Streamable HTTP: https://custom.example/search");
  expect(app.texts().filter((t) => t === "登録済み").length).toBe(0);
  const editedSearchCard = app.layout("id:mcp-server-1");
  const searchAfterEdit = app.layout("id:mcp-search-providers");
  const filesystemAfterEdit = app.layout("id:mcp-server-0");
  expect(
    editedSearchCard !== null &&
      searchAfterEdit !== null &&
      filesystemAfterEdit !== null,
  ).toBe(true);
  if (editedSearchCard && searchAfterEdit && filesystemAfterEdit) {
    expect(editedSearchCard.y).toBeGreaterThanOrEqual(searchAfterEdit.y);
    expect(editedSearchCard.y + editedSearchCard.height).toBeLessThanOrEqual(
      searchAfterEdit.y + searchAfterEdit.height,
    );
    expect(editedSearchCard.y).toBeLessThan(filesystemAfterEdit.y);
  }

  // Removing it empties only the search category again.
  await app.press("id:remove-mcp-server-1");
  await app.waitUntil(() => app.texts().includes("登録済みの検索プロバイダーはありません。"));
  expect(app.shows("id:mcp-server-1")).toBe(false);
  expect(app.shows("id:mcp-server-0")).toBe(true);

  await app.press("id:close-settings-dialog");
  await app.waitUntil(() => !app.shows("id:settings-dialog"));
});

test("copies individual messages from below each message", async () => {
  const dir = makeWorkspace("copy");
  await mkdir(dir, { recursive: true });
  try {
    const app = await open(".", WINDOW);
    // There is no copy button in the top bar before a conversation starts.
    expect(app.shows("id:copy-chat")).toBe(false);

    await app.type("id:workspace-input", dir);
    await app.submit("id:workspace-input");
    await app.type("id:message-input", "hello.txt を作成して");
    await app.press("id:send");
    await app.waitFor("id:approve");
    await app.press("id:approve");
    await app.waitFor("text:変更を適用しました。完了です。");
    await app.waitFor("id:send");

    // User and assistant messages stay visible; tool calls/results are
    // grouped in a collapsed accordion.
    expect(app.shows("id:chat-message-0")).toBe(true);
    expect(app.shows("id:copy-message-0")).toBe(true);
    expect(app.shows("id:chat-message-1")).toBe(true);
    expect(app.shows("id:copy-message-1")).toBe(true);
    expect(app.shows("id:toggle-tool-calls-1")).toBe(true);
    expect(app.texts().some((t) => t.includes("ツール: write_file"))).toBe(false);

    // Copy buttons sit below their message, not in the top bar.
    expect(app.shows("id:copy-chat")).toBe(false);
    const userMessage = app.layout("id:chat-message-0");
    const userCopy = app.layout("id:copy-message-0");
    const aiMessage = app.layout("id:chat-message-1");
    const aiCopy = app.layout("id:copy-message-1");
    expect(
      userMessage !== null &&
        userCopy !== null &&
        aiMessage !== null &&
        aiCopy !== null,
    ).toBe(true);
    if (userMessage && userCopy && aiMessage && aiCopy) {
      expect(userCopy.y).toBeGreaterThan(userMessage.y + userMessage.height - 1);
      expect(aiCopy.y).toBeGreaterThan(aiMessage.y + aiMessage.height - 1);
    }

    // Copy a single user message.
    await app.press("id:copy-message-0");
    expect(app.clipboard()).toBe("hello.txt を作成して");

    // Copy the assistant's proposal message (index 2 is the tool result).
    await app.press("id:copy-message-1");
    const proposal = app.clipboard() ?? "";
    expect(proposal).toContain("了解しました。");
    expect(proposal).toContain("hello.txt");

    // Copy the assistant's final message.
    await app.press("id:copy-message-3");
    expect(app.clipboard()).toBe("変更を適用しました。完了です。");
  } finally {
    await removeWorkspace(dir);
  }
});

test("shows a short-lived notice at the top after copying a message", async () => {
  const dir = makeWorkspace("copy-notice");
  await mkdir(dir, { recursive: true });
  try {
    const app = await open(".", WINDOW);
    await app.type("id:workspace-input", dir);
    await app.submit("id:workspace-input");
    await app.type("id:message-input", "hello.txt を作成して");
    await app.press("id:send");
    await app.waitFor("id:approve");
    await app.press("id:approve");
    await app.waitFor("text:変更を適用しました。完了です。");
    await app.waitFor("id:send");

    // No notice before copying.
    expect(app.shows("id:copy-notice")).toBe(false);

    // Copying shows the notice at the top of the screen.
    await app.press("id:copy-message-0");
    await app.waitFor("id:copy-notice");
    expect(app.texts()).toContain("コピーしました");
    const notice = app.layout("id:copy-notice");
    expect(notice !== null).toBe(true);
    if (notice) {
      expect(notice.y).toBeLessThan(120);
      expect(notice.x).toBeGreaterThanOrEqual(0);
      expect(notice.x + notice.width).toBeLessThanOrEqual(WINDOW.width);
    }

    // The notice hides itself after a few seconds.
    await app.waitUntil(() => !app.shows("id:copy-notice"));
    expect(app.shows("id:copy-notice")).toBe(false);

    // Copying again shows it again.
    await app.press("id:copy-message-1");
    await app.waitFor("id:copy-notice");
    expect(app.clipboard() ?? "").toContain("了解しました。");
  } finally {
    await removeWorkspace(dir);
  }
});

test("exports the conversation to a Markdown file", async () => {
  const dir = makeWorkspace("export");
  await mkdir(dir, { recursive: true });
  try {
    const app = await open(".", WINDOW);
    // The export button is disabled while the conversation is empty.
    expect(app.shows("id:export-conversation")).toBe(true);
    let blocked = false;
    try {
      await app.press("id:export-conversation");
    } catch {
      blocked = true;
    }
    expect(blocked).toBe(true);
    expect(app.shows("id:export-dialog")).toBe(false);

    await app.type("id:workspace-input", dir);
    await app.submit("id:workspace-input");
    await app.type("id:message-input", "hello.txt を作成して");
    await app.press("id:send");
    await app.waitFor("id:approve");
    await app.press("id:approve");
    await app.waitFor("text:変更を適用しました。完了です。");
    await app.waitFor("id:send");

    await app.press("id:export-conversation");
    await app.waitFor("id:export-dialog");
    // The suggested path is the workspace folder plus a safe file name.
    const suggested = app.value("id:export-path-input") ?? "";
    expect(suggested).toContain("harness-e2e-export-");
    expect(suggested).toContain("hello.txt を作成して.md");

    // The system save dialog is optional; when unavailable the modal reports
    // it and the path can still be typed by hand.
    await app.press("id:pick-export-path");
    await app.waitUntil(() =>
      app.texts().some((t) => t.includes("エラー: 保存先を選択できません")),
    );
    expect(app.shows("id:export-dialog")).toBe(true);

    // Empty paths are rejected inside the modal.
    await app.clear("id:export-path-input");
    await app.press("id:confirm-export-dialog");
    await app.waitFor("id:export-error");
    expect(app.texts().some((t) => t.includes("エラー: 保存先を入力してください。"))).toBe(true);
    expect(app.shows("id:export-dialog")).toBe(true);

    // Editing clears the error; confirming writes the Markdown transcript.
    const exportPath = `${dir}/export.md`;
    await app.type("id:export-path-input", exportPath);
    expect(app.shows("id:export-error")).toBe(false);
    await app.press("id:confirm-export-dialog");
    await app.waitUntil(() => !app.shows("id:export-dialog"));
    await app.waitFor("id:copy-notice");
    expect(app.texts()).toContain("エクスポートしました");

    const content = await readFile(exportPath, "utf8");
    expect(content).toContain("# hello.txt を作成して");
    expect(content).toContain("- ワークスペース: ");
    expect(content).toContain("## ユーザー\n\nhello.txt を作成して");
    expect(content).toContain("## エージェント\n\n了解しました。 `hello.txt` を作成する提案をします。");
    expect(content).toContain("### ツール呼び出し");
    expect(content).toContain("#### write_file");
    expect(content).toContain("## ツール結果");
    expect(content).toContain("## エージェント\n\n変更を適用しました。完了です。");

    // Cancelling closes the modal without writing another file.
    await app.press("id:export-conversation");
    await app.waitFor("id:export-dialog");
    await app.press("id:cancel-export-dialog");
    await app.waitUntil(() => !app.shows("id:export-dialog"));
  } finally {
    await removeWorkspace(dir);
  }
});

test("attaches workspace files and skills with @ mentions", async () => {
  const dir = makeWorkspace("mentions");
  const skillDir = `${dir}/.agents/skills/alpha-skill`;
  await mkdir(skillDir, { recursive: true });
  await writeFile(`${dir}/README.md`, "# Readme\n\nMention target text.\n");
  await writeFile(
    `${skillDir}/SKILL.md`,
    "---\nname: alpha-skill\ndescription: Alpha skill for tests\n---\n\n# Alpha body\n",
  );
  try {
    const app = await open(".", WINDOW);
    await app.type("id:workspace-input", dir);
    await app.submit("id:workspace-input");
    await app.waitFor("id:session-0");

    // Typing `@` opens the mention panel with the workspace files; `@/` only
    // lists files.
    expect(app.shows("id:mention-candidates")).toBe(false);
    await app.type("id:message-input", "@");
    await app.waitFor("id:mention-candidates");
    expect(app.shows("id:mention-candidate-README.md")).toBe(false);
    await app.clear("id:message-input");
    await app.type("id:message-input", "@/");
    await app.waitFor("id:mention-candidates");
    expect(app.shows("id:mention-candidate-README.md")).toBe(true);
    expect(app.shows("id:mention-candidate-alpha-skill")).toBe(false);
    await app.type("id:message-input", "README");
    await app.waitUntil(
      () => app.shows("id:mention-candidate-README.md") &&
        !app.shows("id:mention-candidate-.agents/skills/alpha-skill/SKILL.md"),
    );
    expect(app.texts()).toContain("ファイル・スキルを追加");

    // Pressing a candidate fills the composer with `@/README.md ` and closes
    // the panel without sending.
    await app.press("id:mention-candidate-README.md");
    expect(app.value("id:message-input")).toBe("@/README.md ");
    expect(app.shows("id:mention-candidates")).toBe(false);
    expect(app.shows("id:approve")).toBe(false);

    // `@name` lists recognized skills (disabled skills are left out).
    await app.type("id:message-input", "@");
    await app.waitFor("id:mention-candidate-alpha-skill");
    expect(app.texts()).toContain("スキル");
    expect(app.texts()).toContain("Alpha skill for tests");
    await app.keyboard.press("enter");
    expect(app.value("id:message-input")).toBe("@/README.md @alpha-skill ");
    expect(app.shows("id:mention-candidates")).toBe(false);

    // Sending attaches both mentions to the user message; the bubble shows
    // the attachment labels.
    await app.type("id:message-input", "を見て");
    await app.press("id:send");
    await app.waitFor("id:chat-message-0");
    expect(app.texts()).toContain("@/README.md");
    expect(app.texts()).toContain("@alpha-skill");
    await app.waitFor("id:approve");
    await app.press("id:reject");
  } finally {
    await unlink(`${skillDir}/SKILL.md`).catch(() => {});
    await rmdir(skillDir).catch(() => {});
    await rmdir(`${dir}/.agents/skills`).catch(() => {});
    await rmdir(`${dir}/.agents`).catch(() => {});
    await removeWorkspace(dir);
  }
});

test("runs read-only sub-agents through the subagent tool", async () => {
  const dir = makeWorkspace("subagent");
  await mkdir(dir, { recursive: true });
  await writeFile(`${dir}/notes.txt`, "Search Target line\n");
  try {
    const app = await open(".", WINDOW);
    await app.type("id:workspace-input", dir);
    await app.submit("id:workspace-input");
    await app.type("id:message-input", "サブエージェントに調査させて");
    await app.press("id:send");
    await app.waitFor("text:サブエージェントの結果を受け取りました。完了です。");
    await app.waitFor("id:send");

    // The sub-agent ran with the read-only tool set (search_files) and its
    // result was handed back to the main model.
    expect(app.texts().some((t) => t.includes("サブエージェントを呼び出します"))).toBe(true);
    expect(app.texts().some((t) => t.includes("ツール: subagent"))).toBe(false);
    await app.press("id:toggle-tool-calls-1");
    await app.waitUntil(() => app.texts().some((t) => t.includes("ツール: subagent")));
    expect(app.texts().some((t) => t.includes("Started sub-agent sub-1"))).toBe(true);
    expect(app.texts().some((t) => t.includes("Sub-agent sub-1 completed"))).toBe(true);

    // The sub-agent is listed in the review pane with its status.
    await app.waitFor("id:subagent-list");
    await app.waitFor("id:subagent-sub-1");
    expect(app.texts()).toContain("サブエージェント");
    expect(app.texts().some((t) => t.includes("調査 (sub-1)"))).toBe(true);
    expect(app.texts()).toContain("completed");
  } finally {
    await removeWorkspace(dir);
  }
});

test("wraps long user messages inside the chat column", async () => {
  const dir = makeWorkspace("wrap");
  await mkdir(dir, { recursive: true });
  try {
    const app = await open(".", WINDOW);
    await app.type("id:workspace-input", dir);
    await app.submit("id:workspace-input");
    await app.type(
      "id:message-input",
      "これは長いメッセージの折り返しを確認するためのテストです。".repeat(8),
    );
    await app.press("id:send");
    await app.waitFor("id:chat-message-0");
    const message = app.layout("id:chat-message-0");
    expect(message !== null).toBe(true);
    if (message) {
      expect(message.width).toBeLessThanOrEqual(561);
      expect(message.height).toBeGreaterThan(50);
    }
    await app.waitFor("id:approve");
    await app.press("id:reject");
  } finally {
    await removeWorkspace(dir);
  }
});




