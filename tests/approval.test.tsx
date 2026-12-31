// E2E tests: file and command proposals ask for approval before anything is
// written or run, and stopping while a proposal is pending rejects it.
import { expect, open, test } from "nsh/test";
import { exists, mkdir, readFile } from "fs/promises";
import { makeWorkspace, removeWorkspace, WINDOW_READY } from "./helpers";

test("approves a proposed change and writes the file", async () => {
  const dir = makeWorkspace("approve");
  await mkdir(dir, { recursive: true });
  try {
    const app = await open("..", WINDOW_READY);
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
    // No pending-count label any more; waiting for approval shows no
    // in-progress status.
    expect(app.texts().some((t) => t.includes("承認待ち"))).toBe(false);
    expect(app.shows("id:chat-status")).toBe(false);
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
    const app = await open("..", WINDOW_READY);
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
    const app = await open("..", WINDOW_READY);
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
    const app = await open("..", WINDOW_READY);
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

test("stopping while awaiting approval rejects the proposal", async () => {
  const dir = makeWorkspace("stop");
  await mkdir(dir, { recursive: true });
  try {
    const app = await open("..", WINDOW_READY);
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

