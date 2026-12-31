// E2E tests of the chat pane: Action/Chat modes, approval policy, copying and
// exporting messages, @ mentions and message wrapping.
import { expect, open, test } from "nsh/test";
import { exists, mkdir, readFile, rmdir, unlink, writeFile } from "fs/promises";
import { makeWorkspace, removeWorkspace, WINDOW, WINDOW_READY } from "./helpers";

test("switches between Action and Chat modes next to the model selector", async () => {
  const dir = makeWorkspace("modes");
  await mkdir(dir, { recursive: true });
  try {
    const app = await open("..", WINDOW_READY);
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

test("switches approval policy between manual, auto and full access", async () => {
  const dir = makeWorkspace("approval-policy");
  await mkdir(dir, { recursive: true });
  try {
    const app = await open("..", WINDOW_READY);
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

test("shows a status while the agent is working and nothing when idle", async () => {
  const dir = makeWorkspace("status");
  await mkdir(dir, { recursive: true });
  try {
    const app = await open("..", WINDOW_READY);
    await app.type("id:workspace-input", dir);
    await app.submit("id:workspace-input");
    // With nothing to do there is no status in the chat header.
    expect(app.shows("id:chat-status")).toBe(false);
    expect(app.texts()).not.toContain("応答中");

    // 「ゆっくり」keeps the mock streaming long enough to observe 応答中.
    await app.type("id:message-input", "ゆっくり hello.txt を作成して");
    await app.press("id:send");
    await app.waitFor("id:chat-status");
    await app.waitUntil(() => app.texts().includes("応答中"));

    // Waiting for the approval is not an in-progress status.
    await app.waitFor("id:approve");
    await app.waitUntil(() => !app.shows("id:chat-status"));
    expect(app.texts()).not.toContain("応答中");
    expect(app.texts()).not.toContain("ツール実行中");

    await app.press("id:approve");
    await app.waitFor("text:変更を適用しました。完了です。");
    await app.waitFor("id:send");
    expect(app.shows("id:chat-status")).toBe(false);
  } finally {
    await removeWorkspace(dir);
  }
});

test("shows ツール実行中 while a sub-agent tool call is running", async () => {
  const dir = makeWorkspace("status-tools");
  await mkdir(dir, { recursive: true });
  try {
    const app = await open("..", WINDOW_READY);
    await app.type("id:workspace-input", dir);
    await app.submit("id:workspace-input");
    await app.type("id:message-input", "サブエージェントに待機して調査させて");
    await app.press("id:send");
    await app.waitUntil(() => app.texts().includes("ツール実行中"));
    await app.waitFor("text:サブエージェントの結果を受け取りました。完了です。");
    await app.waitFor("id:send");
    expect(app.shows("id:chat-status")).toBe(false);
  } finally {
    await removeWorkspace(dir);
  }
});

test("queues a message while a proposal is pending and sends it after the turn", async () => {
  const dir = makeWorkspace("message-queue");
  await mkdir(dir, { recursive: true });
  try {
    const app = await open("..", WINDOW_READY);
    await app.type("id:workspace-input", dir);
    await app.submit("id:workspace-input");
    await app.type("id:message-input", "hello.txt を作成して");
    await app.press("id:send");
    await app.waitFor("id:approve");

    await app.type("id:message-input", "次は検索をキューから送る");
    await app.press("id:queue-message");
    expect(app.value("id:message-input")).toBe("");
    expect(app.shows("id:queue-message")).toBe(true);

    await app.press("id:approve");
    await app.waitFor("text:変更を適用しました。完了です。");
    await app.waitFor("text:次は検索をキューから送る");
    await app.waitFor("id:send");
  } finally {
    await removeWorkspace(dir);
  }
});

test("copies individual messages from below each message", async () => {
  const dir = makeWorkspace("copy");
  await mkdir(dir, { recursive: true });
  try {
    const app = await open("..", WINDOW_READY);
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
    const app = await open("..", WINDOW_READY);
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
    const app = await open("..", WINDOW_READY);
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
    const app = await open("..", WINDOW_READY);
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

test("attaches files picked with the attach button", async () => {
  const dir = makeWorkspace("attachments");
  await mkdir(dir, { recursive: true });
  try {
    const app = await open("..", WINDOW_READY);
    await app.type("id:workspace-input", dir);
    await app.submit("id:workspace-input");
    await app.waitFor("id:session-0");

    expect(app.shows("id:pending-attachments")).toBe(false);

    // Cancelling the system picker leaves the composer unchanged.
    app.onPick(() => null);
    await app.press("id:attach-file");
    await app.waitUntil(() => app.picks().length === 1);
    expect(app.picks()[0].kind).toBe("files");
    expect(app.picks()[0].multiple).toBe(true);
    expect(app.shows("id:pending-attachments")).toBe(false);

    // Picking text files shows removable pending attachment rows.
    app.onPick(() => [
      {
        name: "notes.txt",
        type: "text/plain",
        data: new TextEncoder().encode("Picked notes content\n"),
      },
      {
        name: "readme.md",
        type: "text/markdown",
        data: new TextEncoder().encode("# Picked readme\n"),
      },
    ]);
    await app.press("id:attach-file");
    await app.waitFor("id:pending-attachments");
    await app.waitFor("id:pending-attachment-0");
    await app.waitFor("id:pending-attachment-1");
    expect(app.texts()).toContain("notes.txt");
    expect(app.texts()).toContain("readme.md");
    expect(app.shows("id:message-attachment")).toBe(false);

    // Removing one row keeps the other pending attachment.
    await app.press("id:remove-pending-attachment-1");
    await app.waitUntil(() => !app.shows("id:pending-attachment-1"));
    expect(app.shows("id:pending-attachment-0")).toBe(true);
    expect(app.texts()).not.toContain("readme.md");

    // Non-UTF-8 files are rejected with an error and keep the current draft.
    app.onPick(() => [
      {
        name: "bad.bin",
        type: "application/octet-stream",
        data: new Uint8Array([0xff, 0xfe]),
      },
    ]);
    await app.press("id:attach-file");
    await app.waitUntil(() =>
      app
        .texts()
        .some((t) => t.includes("bad.bin: テキストファイルとして読み込めません")),
    );
    expect(app.shows("id:pending-attachment-0")).toBe(true);
    expect(app.shows("id:pending-attachment-1")).toBe(false);

    // Sending includes the pending file and clears the draft; the sent bubble
    // shows the attachment with a paperclip row.
    await app.type("id:message-input", "添付を確認して");
    await app.press("id:send");
    await app.waitFor("id:chat-message-0");
    await app.waitFor("id:message-attachment");
    expect(app.texts()).toContain("notes.txt");
    expect(app.shows("id:pending-attachments")).toBe(false);
    await app.waitFor("id:approve");
    await app.press("id:reject");
    await app.waitFor("text:変更は適用しませんでした。");
    await app.waitFor("id:send");

    // Exporting the conversation includes the picked attachment content.
    await app.press("id:export-conversation");
    await app.waitFor("id:export-dialog");
    const exportPath = `${dir}/export.md`;
    await app.clear("id:export-path-input");
    await app.type("id:export-path-input", exportPath);
    await app.press("id:confirm-export-dialog");
    await app.waitUntil(() => !app.shows("id:export-dialog"));
    const exported = await readFile(exportPath, "utf8");
    expect(exported).toContain("### 添付: notes.txt");
    expect(exported).toContain("Picked notes content");

    // A file can also be sent without any message text.
    app.onPick(() => [
      {
        name: "solo.txt",
        type: "text/plain",
        data: new TextEncoder().encode("Solo attachment body"),
      },
    ]);
    await app.press("id:attach-file");
    await app.waitFor("id:pending-attachment-0");
    await app.press("id:send");
    await app.waitFor("id:approve");
    expect(app.shows("id:pending-attachments")).toBe(false);
    expect(
      app.count("id:message-attachment") >= 2,
    ).toBe(true);
    await app.press("id:reject");
  } finally {
    await removeWorkspace(dir);
  }
});

test("scrolls the thread to the latest message from the chat header", async () => {
  const dir = makeWorkspace("scroll-latest");
  await mkdir(dir, { recursive: true });
  try {
    const app = await open("..", WINDOW_READY);
    // The header button exists and is disabled while the conversation is empty.
    expect(app.shows("id:scroll-to-latest")).toBe(true);
    expect(app.texts()).toContain("最新のメッセージを表示する");
    const scrollButton = app.layout("id:scroll-to-latest");
    const exportButton = app.layout("id:export-conversation");
    expect(scrollButton !== null && exportButton !== null).toBe(true);
    if (scrollButton && exportButton) {
      // The header keeps the three buttons side by side without overflowing.
      expect(scrollButton.x).toBeGreaterThan(280);
      expect(scrollButton.x + scrollButton.width).toBeLessThanOrEqual(exportButton.x);
      expect(exportButton.x + exportButton.width).toBeLessThanOrEqual(WINDOW.width - 420);
    }
    let blocked = false;
    try {
      await app.press("id:scroll-to-latest");
    } catch {
      blocked = true;
    }
    expect(blocked).toBe(true);

    await app.type("id:workspace-input", dir);
    await app.submit("id:workspace-input");
    // Three long turns make the thread taller than the viewport. Each turn
    // adds 4 messages: user, assistant proposal, tool result, final answer.
    for (let turn = 0; turn < 3; turn++) {
      await app.type(
        "id:message-input",
        `長い会話 ${turn} ` + "折り返しを確認するためのメッセージです。".repeat(16),
      );
      await app.press("id:send");
      await app.waitFor("id:approve");
      await app.press("id:reject");
      await app.waitUntil(() => !app.shows("id:approve"));
      await app.waitFor("id:send");
    }
    expect(app.shows("id:chat-message-11")).toBe(true);
    const latestAtBottom = app.layout("id:chat-message-11");
    expect(latestAtBottom !== null).toBe(true);

    // Scrolling up in the thread moves the latest message out of view.
    await app.scroll("id:chat-thread", -100000);
    await app.waitUntil(() => app.layout("id:chat-message-11")?.clipped === true);
    const scrolledAway = app.layout("id:chat-message-11");
    expect(scrolledAway?.clipped).toBe(true);

    // The header button brings the latest message back into view at the bottom.
    await app.press("id:scroll-to-latest");
    await app.waitUntil(() => app.layout("id:chat-message-11")?.clipped === false);
    const latest = app.layout("id:chat-message-11");
    expect(latest !== null).toBe(true);
    if (latest && latestAtBottom) {
      expect(latest.clipped).toBe(false);
      expect(Math.abs(latest.y - latestAtBottom.y)).toBeLessThan(2);
    }
  } finally {
    await removeWorkspace(dir);
  }
});

test("wraps long user messages inside the chat column", async () => {
  const dir = makeWorkspace("wrap");
  await mkdir(dir, { recursive: true });
  try {
    const app = await open("..", WINDOW_READY);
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
