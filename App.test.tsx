// End-to-end tests of the Rust root (`nsh test`): the Mock provider proposes
// creating `hello.txt`, and the user approves or rejects the diff.
import { expect, open, test } from "nsh/test";
import { exists, mkdir, readFile, rmdir, unlink } from "fs/promises";
import { homedir } from "os";

// The desktop layout needs a desktop-sized viewport (the headless default is
// phone-sized); tests run against the Windows temp folder.
const WINDOW = { width: 1280, height: 800 };

function makeWorkspace(name: string): string {
  const home = homedir().replace(/\\/g, "/");
  return `${home}/AppData/Local/Temp/harness-e2e-${name}-${Date.now()}-${Math.floor(Math.random() * 1_000_000)}`;
}

async function removeWorkspace(dir: string): Promise<void> {
  try {
    if (await exists(`${dir}/hello.txt`)) {
      await unlink(`${dir}/hello.txt`);
    }
  } catch {
    // Nothing to clean up.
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
    await app.press("id:provider-mock");
    await app.type("id:workspace-input", dir);
    await app.press("id:open-workspace");
    expect(app.texts().some((t) => t.includes("開いているフォルダ"))).toBe(true);

    await app.type("id:message-input", "hello.txt を作成して");
    await app.press("id:send");

    // Streaming text and the proposed diff.
    await app.waitFor("id:approve");
    expect(app.texts().some((t) => t.includes("hello.txt を作成する提案をします"))).toBe(true);
    expect(app.texts()).toContain("承認待ち: 1 件");

    // Nothing is written before approval.
    expect(await exists(`${dir}/hello.txt`)).toBe(false);

    await app.press("id:approve");
    await app.waitFor("text:変更を適用しました。完了です。");
    expect(await readFile(`${dir}/hello.txt`, "utf8")).toBe("Hello from harness!\n");
    expect(app.texts().some((t) => t.includes("hello.txt — 適用済み"))).toBe(true);
  } finally {
    await removeWorkspace(dir);
  }
});

test("rejects a proposed change and leaves the workspace untouched", async () => {
  const dir = makeWorkspace("reject");
  await mkdir(dir, { recursive: true });
  try {
    const app = await open(".", WINDOW);
    await app.press("id:provider-mock");
    await app.type("id:workspace-input", dir);
    await app.press("id:open-workspace");

    await app.type("id:message-input", "hello.txt を作成して");
    await app.press("id:send");
    await app.waitFor("id:reject");

    await app.press("id:reject");
    await app.waitFor("text:変更は適用しませんでした。");
    expect(await exists(`${dir}/hello.txt`)).toBe(false);
    expect(app.texts().some((t) => t.includes("hello.txt — 拒否"))).toBe(true);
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
    await app.press("id:open-workspace");
    await app.type("id:message-input", "コマンドを実行して");
    await app.press("id:send");
    await app.waitFor("id:approve");
    expect(app.texts().some((t) => t.includes("$ echo mock-command-ok"))).toBe(true);

    await app.press("id:approve");
    await app.waitFor("text:コマンドを実行しました。完了です。");
    expect(app.texts().some((t) => t.includes("Command finished"))).toBe(true);
    expect(app.texts().some((t) => t.includes("mock-command-ok"))).toBe(true);
    expect(app.texts().some((t) => t.includes("$ echo mock-command-ok — 実行済み"))).toBe(true);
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
    await app.press("id:open-workspace");
    await app.type("id:message-input", "コマンドを実行して");
    await app.press("id:send");
    await app.waitFor("id:approve");

    await app.press("id:reject");
    await app.waitFor("text:変更は適用しませんでした。");
    expect(app.texts().some((t) => t.includes("$ echo mock-command-ok — 拒否"))).toBe(true);
    expect(app.texts().some((t) => t.includes("Command finished"))).toBe(false);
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
    await app.press("id:open-workspace");
    await app.type("id:message-input", "hello.txt を作成して");
    await app.press("id:send");
    await app.waitFor("id:approve");

    await app.press("id:stop");
    await app.waitFor("text:承認待ちの変更はありません。");
    expect(app.texts().some((t) => t.includes("hello.txt — 拒否"))).toBe(true);
    expect(await exists(`${dir}/hello.txt`)).toBe(false);

    // The conversation stays valid: the next message still gets a proposal.
    await app.type("id:message-input", "もう一度");
    await app.press("id:send");
    await app.waitFor("id:approve");
  } finally {
    await removeWorkspace(dir);
  }
});

test("new conversation clears the thread and proposals", async () => {
  const dir = makeWorkspace("new");
  await mkdir(dir, { recursive: true });
  try {
    const app = await open(".", WINDOW);
    await app.type("id:workspace-input", dir);
    await app.press("id:open-workspace");
    await app.type("id:message-input", "hello.txt を作成して");
    await app.press("id:send");
    await app.waitFor("id:approve");

    await app.press("id:new-conversation");
    await app.waitFor("text:メッセージを入力して、エージェントに依頼してください。");
    expect(app.shows("id:approve")).toBe(false);
    expect(app.texts()).toContain("まだありません");
    expect(app.texts()).toContain("承認待ち: 0 件");
  } finally {
    await removeWorkspace(dir);
  }
});
