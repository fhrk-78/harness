// E2E tests of the sidebar sessions: switching, deleting and clearing.
import { expect, open, test } from "nsh/test";
import { mkdir } from "fs/promises";
import { makeWorkspace, removeWorkspace, WINDOW_READY } from "./helpers";

test("deletes sessions with confirmation", async () => {
  const dir = makeWorkspace("delete-session");
  await mkdir(dir, { recursive: true });
  try {
    const app = await open("..", WINDOW_READY);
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
  const app = await open("..", WINDOW_READY);
  await app.type("id:message-input", "こんにちは");
  await app.press("id:send");
  await app.waitFor("text:エラー: 先にワークスペースを開いてください。");
});

test("lists sessions in the sidebar and switches folders and sessions", async () => {
  const dirA = makeWorkspace("sessions-a");
  const dirB = makeWorkspace("sessions-b");
  await mkdir(dirA, { recursive: true });
  await mkdir(dirB, { recursive: true });
  const folderA = dirA.split("/").pop()!;
  const folderB = dirB.split("/").pop()!;
  try {
    const app = await open("..", WINDOW_READY);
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

test("groups sessions under their workspace folder headers", async () => {
  const dirA = makeWorkspace("groups-a");
  const dirB = makeWorkspace("groups-b");
  await mkdir(dirA, { recursive: true });
  await mkdir(dirB, { recursive: true });
  const folderA = dirA.split("/").pop()!;
  const folderB = dirB.split("/").pop()!;
  try {
    const app = await open("..", WINDOW_READY);
    await app.type("id:workspace-input", dirA);
    await app.submit("id:workspace-input");
    await app.waitFor("id:session-0");
    await app.type("id:message-input", "dirA の1件目");
    await app.press("id:send");
    await app.waitFor("id:approve");
    await app.press("id:reject");
    await app.waitFor("text:変更は適用しませんでした。");
    await app.waitFor("id:send");
    await app.press("id:new-conversation");
    await app.waitFor("id:session-1");
    await app.clear("id:workspace-input");
    await app.type("id:workspace-input", dirB);
    await app.submit("id:workspace-input");
    await app.waitFor("id:session-group-0");
    await app.waitFor("id:session-group-1");
    await app.waitFor("id:session-group-header-0");
    await app.waitFor("id:session-group-header-1");
    await app.waitFor("id:session-2");

    // Two workspace groups: the newest folder (B) first, then folder A with
    // both of its sessions.
    expect(app.texts()).toContain(folderB);
    expect(app.texts()).toContain(folderA);
    const headerB = app.layout("id:session-group-header-0");
    const sessionB = app.layout("id:session-0");
    const headerA = app.layout("id:session-group-header-1");
    const sessionA1 = app.layout("id:session-1");
    const sessionA2 = app.layout("id:session-2");
    expect(headerB !== null && sessionB !== null && headerA !== null).toBe(true);
    expect(sessionA1 !== null && sessionA2 !== null).toBe(true);
    if (headerB && sessionB && headerA && sessionA1 && sessionA2) {
      expect(headerB.y).toBeLessThan(sessionB.y);
      expect(sessionB.y).toBeLessThan(headerA.y);
      expect(headerA.y).toBeLessThan(sessionA1.y);
      expect(sessionA1.y).toBeLessThan(sessionA2.y);
    }
  } finally {
    await removeWorkspace(dirA);
    await removeWorkspace(dirB);
  }
});

test("new conversation clears the thread and proposals", async () => {
  const dir = makeWorkspace("new");
  await mkdir(dir, { recursive: true });
  try {
    const app = await open("..", WINDOW_READY);
    await app.type("id:workspace-input", dir);
    await app.submit("id:workspace-input");
    await app.type("id:message-input", "hello.txt を作成して");
    await app.press("id:send");
    await app.waitFor("id:approve");

    await app.press("id:new-conversation");
    await app.waitFor("text:メッセージを入力して、エージェントに依頼してください。");
    expect(app.shows("id:approve")).toBe(false);
    expect(app.shows("id:chat-status")).toBe(false);
  } finally {
    await removeWorkspace(dir);
  }
});

