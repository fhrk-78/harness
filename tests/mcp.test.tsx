// E2E tests of the MCP settings tab and MCP tool call proposals.
import { expect, open, test } from "nsh/test";
import { mkdir } from "fs/promises";
import { makeWorkspace, removeWorkspace, WINDOW_READY } from "./helpers";

test("configures MCP servers and approves discovered MCP tool calls", async () => {
  const dir = makeWorkspace("mcp");
  await mkdir(dir, { recursive: true });
  try {
    const app = await open("..", WINDOW_READY);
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
  const app = await open("..", WINDOW_READY);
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
  const app = await open("..", WINDOW_READY);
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
  const app = await open("..", WINDOW_READY);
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
  const app = await open("..", WINDOW_READY);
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
  const app = await open("..", WINDOW_READY);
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
  const app = await open("..", WINDOW_READY);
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
