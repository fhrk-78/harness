// E2E tests: read-only tools run without approval, and tool calls and their
// results are folded into one accordion per run.
import { expect, open, test } from "nsh/test";
import { mkdir, writeFile } from "fs/promises";
import { makeWorkspace, removeWorkspace, WINDOW_READY } from "./helpers";

test("searches workspace files with a regex without approval", async () => {
  const dir = makeWorkspace("search");
  await mkdir(dir, { recursive: true });
  await writeFile(`${dir}/notes.txt`, "first line\nSearch Target here\nlast line\n");
  await writeFile(`${dir}/other.txt`, "no match\n");
  try {
    const app = await open("..", WINDOW_READY);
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
    const app = await open("..", WINDOW_READY);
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

test("shows the newest 10 tool entries first and reveals older entries with もっと表示", async () => {
  const dir = makeWorkspace("tool-pages");
  await mkdir(dir, { recursive: true });
  await writeFile(
    `${dir}/notes.txt`,
    "Search Target 1\nSearch Target 2\nSearch Target 3\nSearch Target 4\nSearch Target 5\nSearch Target 6\n",
  );
  try {
    const app = await open("..", WINDOW_READY);
    await app.type("id:workspace-input", dir);
    await app.submit("id:workspace-input");
    await app.type("id:message-input", "大量検索して");
    await app.press("id:send");
    await app.waitFor("text:大量検索が完了しました。");

    const showsCall = (number: number) =>
      app
        .texts()
        .some(
          (t) => t.includes("ツール: search_files") && t.includes(`Search Target ${number}`),
        );

    expect(app.texts()).toContain("ツール呼び出し・結果（12 件）");
    await app.press("id:toggle-tool-calls-1");
    await app.waitUntil(() => showsCall(6));
    // The newest page holds ToolEntry 3–12 (calls 3–6 and all six results).
    expect(showsCall(3)).toBe(true);
    expect(showsCall(1)).toBe(false);
    expect(showsCall(2)).toBe(false);
    expect(app.shows("id:show-more-tool-calls-1")).toBe(true);

    await app.press("id:show-more-tool-calls-1");
    await app.waitUntil(() => showsCall(1));
    expect(showsCall(2)).toBe(true);
    expect(showsCall(6)).toBe(true);
    await app.waitUntil(() => !app.shows("id:show-more-tool-calls-1"));
  } finally {
    await removeWorkspace(dir);
  }
});

test("asks clarifying questions with the ask_user tool", async () => {
  const dir = makeWorkspace("ask-user");
  await mkdir(dir, { recursive: true });
  try {
    const app = await open("..", WINDOW_READY);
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

test("runs read-only sub-agents through the subagent tool", async () => {
  const dir = makeWorkspace("subagent");
  await mkdir(dir, { recursive: true });
  await writeFile(`${dir}/notes.txt`, "Search Target line\n");
  try {
    const app = await open("..", WINDOW_READY);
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

test("sets the session goal and todo list with the set_goal and set_todo tools", async () => {
  const dir = makeWorkspace("todo");
  await mkdir(dir, { recursive: true });
  try {
    const app = await open("..", WINDOW_READY);
    await app.type("id:workspace-input", dir);
    await app.submit("id:workspace-input");
    // No todo list is shown before the agent sets one.
    expect(app.shows("id:todo-list")).toBe(false);

    await app.type("id:message-input", "TODO を設定して");
    await app.press("id:send");
    await app.waitFor("text:目標と TODO を設定しました。 完了です。");
    await app.waitFor("id:send");

    // The review pane lists the todo items with their statuses.
    await app.waitFor("id:todo-list");
    expect(app.texts()).toContain("ToDo");
    expect(app.texts()).toContain("1/3");
    await app.waitFor("id:todo-item-0");
    expect(app.texts()).toContain("調査");
    expect(app.texts()).toContain("完了");
    await app.waitFor("id:todo-item-1");
    expect(app.texts()).toContain("実装");
    expect(app.texts()).toContain("進行中");
    await app.waitFor("id:todo-item-2");
    expect(app.texts()).toContain("テスト");
    expect(app.texts()).toContain("未着手");

    // Both tools ran without the approval flow and are grouped in the
    // collapsed tool accordion.
    expect(app.shows("id:approve")).toBe(false);
    await app.press("id:toggle-tool-calls-1");
    await app.waitUntil(() => app.texts().some((t) => t.includes("ツール: set_goal")));
    await app.waitUntil(() => app.texts().some((t) => t.includes("ツール: set_todo")));
    await app.waitUntil(() => app.texts().some((t) => t.includes("Todo list updated: 3 件 (完了 1 / 進行中 1 / 未着手 1)")));

    // The todo list is kept per session and restored when switching back.
    await app.type("id:message-input", "hello.txt を作成して");
    await app.press("id:send");
    await app.waitFor("id:approve");
    expect(app.shows("id:todo-list")).toBe(true);
    await app.press("id:approve");
    await app.waitFor("text:変更を適用しました。完了です。");
    await app.waitFor("id:send");
    expect(app.shows("id:todo-list")).toBe(true);
    expect(app.texts()).toContain("1/3");

    // A new conversation starts without the todo list; switching back to the
    // session that set it restores the list from the saved session.
    await app.press("id:new-conversation");
    await app.waitFor("text:メッセージを入力して、エージェントに依頼してください。");
    await app.waitFor("id:session-1");
    expect(app.shows("id:todo-list")).toBe(false);
    await app.press("id:session-1");
    await app.waitFor("id:todo-list");
    expect(app.texts()).toContain("1/3");
  } finally {
    await removeWorkspace(dir);
  }
});


test("clears the todo list on the next message once every item is completed", async () => {
  const dir = makeWorkspace("todo-clear");
  await mkdir(dir, { recursive: true });
  try {
    const app = await open("..", WINDOW_READY);
    await app.type("id:workspace-input", dir);
    await app.submit("id:workspace-input");

    // The agent sets a list whose every item is completed.
    await app.type("id:message-input", "TODO 完了にして");
    await app.press("id:send");
    await app.waitFor("text:TODO をすべて完了にしました。 完了です。");
    await app.waitFor("id:send");
    await app.waitFor("id:todo-list");
    expect(app.texts()).toContain("2/2");
    await app.press("id:toggle-tool-calls-1");
    await app.waitUntil(() => app.texts().some((t) => t.includes("Todo list updated: 2 件 (完了 2 / 進行中 0 / 未着手 0)")));

    // The completed list stays visible until the next user message arrives.
    await app.type("id:message-input", "hello.txt を作成して");
    await app.press("id:send");
    // The new message clears the finished list immediately: the review pane
    // no longer shows it while the next turn runs.
    await app.waitUntil(() => !app.shows("id:todo-list"));
    await app.waitFor("id:approve");
    expect(app.shows("id:todo-list")).toBe(false);
    await app.press("id:approve");
    await app.waitFor("text:変更を適用しました。完了です。");
    await app.waitFor("id:send");
    expect(app.shows("id:todo-list")).toBe(false);
  } finally {
    await removeWorkspace(dir);
  }
});

test("keeps a todo list with unfinished items when the next message is sent", async () => {
  const dir = makeWorkspace("todo-keep");
  await mkdir(dir, { recursive: true });
  try {
    const app = await open("..", WINDOW_READY);
    await app.type("id:workspace-input", dir);
    await app.submit("id:workspace-input");

    // 1 of 3 completed: the list is not finished work, so it stays.
    await app.type("id:message-input", "TODO を設定して");
    await app.press("id:send");
    await app.waitFor("text:目標と TODO を設定しました。 完了です。");
    await app.waitFor("id:send");
    await app.waitFor("id:todo-list");
    expect(app.texts()).toContain("1/3");

    await app.type("id:message-input", "hello.txt を作成して");
    await app.press("id:send");
    await app.waitFor("id:approve");
    expect(app.shows("id:todo-list")).toBe(true);
    expect(app.texts()).toContain("1/3");
    await app.press("id:approve");
    await app.waitFor("text:変更を適用しました。完了です。");
    await app.waitFor("id:send");
    expect(app.shows("id:todo-list")).toBe(true);
  } finally {
    await removeWorkspace(dir);
  }
});