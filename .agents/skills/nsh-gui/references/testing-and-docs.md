# テストとドキュメント更新

## コマンド

```sh
nsh check                              # Rust の cargo check + TS 型チェック（最速）
nsh test --filter "settings dialog"    # 名前の一部で絞って E2E だけ実行
nsh test                               # cargo test → ヘッドレス E2E（tests/*.test.tsx）
cargo test                             # 純 Rust の単体テストのみ
nsh run                                # ネイティブホストで実アプリ起動（目視確認）
```

- `nsh test` は最初に `cargo test` を回すので、Rust の単体テストが落ちていると E2E に進まない
- 初回はヘッドレスランナーのビルドで数十秒〜数分かかることがある。2回目以降は速い
- 仕上げに必ず `nsh check` と `nsh test`（全体）の両方を通す

## E2E テストの基本形

`tests/*.test.tsx` は `nsh/test` の `open` / `expect` / `test` を使う。共通の `WINDOW`・`makeWorkspace`・`removeWorkspace` は `tests/helpers.ts` から読み込み、テストファイルは `tests/` にあるのでアプリは `open("..", WINDOW)` で開く。

```tsx
import { expect, open, test } from "nsh/test";
import { WINDOW } from "./helpers";

test("settings dialog opens from the bottom of the sidebar with tabs", async () => {
  const app = await open("..", WINDOW);

  // ボタンの位置を確認（サイドバー下端に固定されているか）
  const settingsButton = app.layout("id:open-settings-dialog");
  expect(settingsButton !== null).toBe(true);
  if (settingsButton) {
    expect(settingsButton.y).toBeGreaterThan(WINDOW.height - 120);
  }

  await app.press("id:open-settings-dialog");
  await app.waitFor("id:settings-dialog");
  await app.waitFor("id:title-model-select");

  await app.press("id:settings-tab-providers");
  await app.waitFor("id:provider-openai");
  expect(app.shows("id:title-model-select")).toBe(false);

  await app.press("id:settings-tab-general");
  await app.waitFor("id:title-model-select");

  await app.press("id:close-settings-dialog");
  await app.waitUntil(() => !app.shows("id:settings-dialog"));
});
```

### 使う API

| API | 用途 |
|---|---|
| `app.press("id:...")` | ボタンを押す |
| `app.type("id:...", "text")` | 入力欄に文字を入力（末尾に追記） |
| `app.clear("id:...")` | 入力欄を空にする |
| `app.submit("id:...")` | 入力欄で Enter |
| `app.keyboard.press("shift+enter")` / `app.keyboard.press("ctrl+enter")` | 修飾キー付きのキーを押す（`app.keyboard.down("ctrl")` / `up("ctrl")` もある）。TUI（`Idiom::Terminal`）では Ctrl+Enter は無効で Enter 送信になる |
| `app.viewStyle("id:...")` | ビューの背景色・枠線などのスタイル（例: テーマ切替後の `backgroundColor` 確認） |
| `app.setColorScheme("dark")` / `"light"` | OS の外観を切り替える（`システム` テーマの追従確認） |
| `app.openedUrls()` | 外部に開こうとした URL の一覧（例: `link` / `openUrl` を押した後の確認） |
| `app.clipboard()` | 現在のクリップボードの文字列（`string \| null`、例: `copy-message-{index}` の確認） |
| `app.onPick(handler)` / `app.picks()` | ヘッドレスでファイルピッカー（`pick_files` / `Picker.pickFiles`）の結果を返す（`handler` は `{ name, type?, data: Uint8Array }[]` またはキャンセル `null`）／要求された pick の一覧 |
| `app.value("id:...")` | 入力欄の現在値 |
| `app.shows("id:...")` / `app.count(...)` | 表示されているか / 個数 |
| `app.texts()` | 画面のテキスト一覧（`some(t => t.includes(...))` で確認） |
| `app.waitFor("id:...")` | 表示されるまで待つ（既定 5 秒、タイムアウトで失敗） |
| `app.waitUntil(() => condition)` | 任意の条件が真になるまで待つ（非表示待ちは `!app.shows("id:...")`） |
| `app.layout("id:...")` | `{ x, y, width, height }`（ビューポート座標、pt）。`null` もあり得る |

- `text:` セレクタは画面のテキストに一致（例: `app.waitFor("text:変更を適用しました。完了です。")`）
- 待ちは `waitFor` / `waitUntil`。固定 sleep は使わない
- モーダル表示中は背面の要素操作がブロックされる。モーダル内の test_id を操作するか、先に閉じる
- プロバイダー UI は設定フルページの「プロバイダー」タブにある。テストではまず
  `open-settings-dialog` → `waitFor("id:settings-dialog")` → `settings-tab-providers` → `waitFor("id:provider-openai")` の順で開く
- ヘッドレスの既定プロバイダーは全てオフで、送信は Mock（`selected_provider = None` + `mock_available`）が担当する。プロバイダー UI を試すときは `toggle-provider-openai` などを押すか `provider-key-input-openai` に API キーを入力する（入力で自動有効）。ヘッドレスではモデル一覧も `mock_provider_models` の決定的なモック（OpenAI: `gpt-4o-mini` / `gpt-4o` / `o3-mini`、OpenAIResp: `gpt-5-mini` / `gpt-5` など）になる
- プロバイダーカードは選択中だけモデルドロップダウンを表示する。API キー入力・オン/オフ・選択ボタン（`provider-{key}`）・オン/オフ（`toggle-provider-{key}`）は `key = AdapterKind::as_lower_str()`（例: `openai`, `openai_resp`）。モデルドロップダウンは `provider-model-select` / `provider-model-trigger` / `provider-model-search` で、未選択時のトリガーは空文字
- 一時ワークスペースを使うテストは `try { ... } finally { await removeWorkspace(dir); }` で後片付けする
- `app.type` は入力欄の末尾に**追記**する。アプリが値を入れた入力欄（ワークスペース入力は開いたパスで埋まる）を別の値に変えるときは、先に `app.clear("id:...")` してから `app.type` する
- セッション一覧は `session-{index}`（新しい順、0始まり）をワークスペースフォルダごとの `session-group-{index}`（見出し `session-group-header-{index}`）にグループ化して表示し、`session-{index}` / `delete-session-{index}` の index はグループをまたいだ一覧全体の通し番号。ワークスペースを開くとセッションが作られ、同じフォルダを開き直すと既存セッションが選ばれる。E2E では `session-0` / `session-1` の切替で会話・提案・ワークスペースが戻ることを確認し、複数フォルダのグループ化も `session-group-0` / `session-group-1` の見出し位置で確認している
- テストは `open("..", WINDOW)` ごとに独立したヘッドレスエンジン
- 既存 UI の文言・空状態・既定値を変える場合は、それを検証している既存テストのアサーションも同じ変更で更新する（例:「全般の設定はまだありません。」→ 新しい設定 UI の test_id/文言）。新しいテストを追加するだけでなく、壊れた既存テストを放置しない
- 追加した状態がタブ切替やダイアログ再オープンで保持されることを確かめたいときは、`close-settings-dialog` → `open-settings-dialog` の往復をテストに含める

### レイアウトの検証

実際に使っている検証:

```tsx
// モーダルがウィンドウ中央（±4pt）にあるか
const dialogLayout = app.layout("id:register-dialog");
expect(dialogLayout !== null).toBe(true);
if (dialogLayout) {
  expect(Math.abs(dialogLayout.x + dialogLayout.width / 2 - WINDOW.width / 2)).toBeLessThan(4);
  expect(Math.abs(dialogLayout.y + dialogLayout.height / 2 - WINDOW.height / 2)).toBeLessThan(4);
}

// サイドバー下部に固定された設定ボタンか
const settingsButton = app.layout("id:open-settings-dialog");
if (settingsButton) {
  expect(settingsButton.y).toBeGreaterThan(WINDOW.height - 120);
}
```

- 新しいレイアウトの要件（中央寄せ・下端固定・幅など）は `app.layout` で数値検証できるならテストに書く
- `layout` は表示されていないと `null`。`when` で隠した要素は `shows` が false になる

## 現在の test_id 一覧

新しい要素には kebab-case で `test_id` を付け、重複しない名前を選び、`docs/testing.md` の一覧にも追記する。

- ワークスペース: `workspace-input`（パス直接入力、Enter = `on_submit` で適用）、`pick-folder`
- サイドバー: `workspace-input`, `pick-folder`, `session-group-{index}`, `session-group-header-{index}`（ワークスペースフォルダごとの見出し）, `session-{index}`, `delete-session-{index}`, `open-settings-dialog`
- 設定フルページ: `settings-dialog`, `settings-content`, `close-settings-dialog`（「戻る」）, `settings-tab-general`, `settings-tab-providers`, `settings-tab-mcp`, `settings-tab-system-prompt`, `settings-tab-skills`, `settings-tab-about`
- MCP（「MCP」タブ内）: 検索テンプレートカード（アコーディオン）`mcp-search-templates`, トグル `mcp-search-templates-toggle`, ブラウザ操作テンプレートカード（アコーディオン）`mcp-browser-templates`, トグル `mcp-browser-templates-toggle`, 通常追加フォーム `mcp-add-server-form`, 検索テンプレート `mcp-template-tavily`, `mcp-template-exa`, `mcp-template-brave`, `mcp-template-perplexity`, ブラウザ操作テンプレート `mcp-template-playwright`, `mcp-template-chrome-devtools`, `mcp-template-firefox`, `mcp-name-input`, `mcp-transport-stdio`, `mcp-transport-http`, `mcp-command-input`, `mcp-args-input`, `mcp-env-input`, `mcp-url-input`, `mcp-headers-input`, `add-mcp-server`, `clear-mcp-draft`, `mcp-error`, `mcp-search-input`, カテゴリ `mcp-search-providers`（検索プロバイダー）/ `mcp-browser-providers`（ブラウザ操作）/ `mcp-mcp-list`（MCP一覧）, `mcp-server-{index}`, `toggle-mcp-server-{index}`, `edit-mcp-server-{index}`, `remove-mcp-server-{index}`, 編集モーダル `edit-mcp-server-dialog`, `close-edit-mcp-server`, `mcp-edit-name-input`, `mcp-edit-transport-stdio`, `mcp-edit-transport-http`, `mcp-edit-command-input`, `mcp-edit-args-input`, `mcp-edit-env-input`, `mcp-edit-url-input`, `mcp-edit-headers-input`, `mcp-edit-error`, `cancel-edit-mcp-server`, `save-edit-mcp-server`（`mcp-server-{index}` などの index は絞り込み後も元の登録位置。検索テンプレートは別カードで、登録済みテンプレートは disabled・「登録済み」表示）
- スキル（「スキル」タブ内）: `toggle-skill-{name}`（認識しているスキルのオン/オフ）
- 情報（「情報」タブ内）: `about-app-name`, `about-version`, `about-author`, `about-author-url`, `about-repository-link`
- セッションタイトル生成モデル（「全般」タブ内）: `title-model-select`, `title-model-trigger`, `title-model-search`、承認判定モデル: `judge-model-select`, `judge-model-trigger`, `judge-model-search`、テーマ: `theme-select`, `theme-trigger`、使用量サマリー `context-usage-summary`、無効表示 `context-usage-disabled`、送信キー: `send-key-select`, `send-key-trigger`、自動圧縮: `toggle-auto-compact`、レスポンス通知: `toggle-notify-response`
- システムプロンプト（「システムプロンプト」タブ内）: `toggle-default-segment-{id}`（`role` / `edit-approval` / `read-before-edit` / `command-approval`）, `system-prompt-title-input`, `system-prompt-content-input`, `add-system-prompt-segment`, `toggle-system-prompt-segment-{index}`, `remove-system-prompt-segment-{index}`（追加済みセグメント、0始まり）
- プロバイダー（「プロバイダー」タブ内）: 内側タブ `provider-source-tabs`, `provider-tab-genai`, `provider-tab-custom`, パネル `provider-genai-panel`, `provider-custom-panel`, genai: `provider-search-input`（genai 一覧の絞り込み）, `provider-{key}`（genai `AdapterKind::as_lower_str()` のキー。例: `provider-openai`, `provider-openai_resp`）, `toggle-provider-{key}`（オン/オフ）, `provider-key-input-{key}`（API キー上書き・伏字入力）と `toggle-provider-key-visible-{key}`（表示切替）, 選択中カード内のモデルドロップダウン `provider-model-select`（トリガー `provider-model-trigger`、検索欄 `provider-model-search`）, 独自プロバイダー: `custom-providers-section`, `custom-provider-templates`, `custom-template-category-{cloud|gateway|local}`, `custom-provider-template-{id}`, `add-custom-provider-form`, `custom-provider-name-input`, `custom-provider-url-input`, `custom-provider-key-input`, `toggle-custom-provider-key-visible-draft`, `add-custom-provider`, `clear-custom-provider-draft`, `custom-provider-add-error`, `custom-provider-card-{index}`, `custom-provider-{index}`, `toggle-custom-provider-{index}`, `custom-provider-key-input-{index}`, `toggle-custom-provider-key-visible-{index}`, `refresh-custom-provider-{index}`, `remove-custom-provider-{index}`, `custom-provider-models`（モデル一覧のアコーディオン、既定で折りたたみ）, `toggle-custom-provider-models-{index}`, `custom-model-{index}`
- 削除確認ダイアログ（セッション）: `confirm-delete-session-dialog`, `close-confirm-delete-session`, `cancel-delete-session`, `confirm-delete-session`
- チャット/レビュー: `message-input`, `attach-file`（添付するファイルを OS のファイルダイアログで選ぶ）, `pending-attachments`・`pending-attachment-{index}`（送信前の添付一覧）・`remove-pending-attachment-{index}`, `send`, `stop`, `new-conversation`, `export-conversation`, `export-dialog`, `export-path-input`, `pick-export-path`, `export-error`, `cancel-export-dialog`, `confirm-export-dialog`, `close-export-dialog`, `approve`, `reject`、スラッシュコマンド候補パネル `slash-command-candidates` と候補ボタン `slash-candidate-compact` / `slash-candidate-exit`、`@` メンション候補パネル `mention-candidates` と候補ボタン `mention-candidate-{name}`（`@/` を除いたファイルパスまたはスキル名）、送信済みメッセージの添付行 `message-attachment`、`ask_user` の質問パネル `question-panel`・質問 `question-item-{index}`・回答欄 `question-answer-input`・エラー `question-error`・送信ボタン `answer-question`、サブエージェント一覧 `subagent-list`・各行 `subagent-{id}`（`id` は `sub-1`, `sub-2`, ...）・停止ボタン `cancel-subagent-{id}`、スレッドのアコーディオン `chat-thread-accordion`、メッセージ本文 `chat-message-{index}`、メッセージコピー `copy-message-{index}`（ユーザー/AI 本文のあるメッセージのみ、メッセージの下）、コピー/エクスポート通知 `copy-notice`（画面上部に数秒だけ表示）、ツール呼び出し・結果の折りたたみ `toggle-tool-calls-{index}`（一続きのツール実行の先頭メッセージの index をキーに、連続する複数ステップの呼び出しと結果をまとめて1つのアコーディオンに格納）、`show-more-tool-calls-{index}`（最新10件より古い ToolEntry を10件ずつ表示する「もっと表示」ボタン）、モデル選択 `chat-model-select`（トリガー `chat-model-trigger`、検索欄 `chat-model-search`）、Action/Chat 切替 `chat-mode-toggle` / `chat-mode-action` / `chat-mode-chat`、承認ポリシー `approval-policy-select`（トリガー `approval-policy-trigger`）、コンテキスト使用量フッター `context-usage`、無効表示 `context-usage-disabled`、使用量サマリー `context-usage-summary`、`compact-context`
- レイアウト検証用: `open-settings-dialog`（下端付近）

## Mock プロバイダの決定的応答（ヘッドレステスト専用）

- ユーザー発言（「コマンド」を含まない）→ `hello.txt` の作成を提案（`write_file`）
- ユーザー発言（「コマンド」を含む）→ `echo mock-command-ok` の実行を提案（`run_command`）
- ユーザー発言（「検索」を含む）→ 読み取り専用ツール `search_files` を `{ "pattern": "Search Target" }` で呼び、ツール結果が返ると「検索しました。完了です。」を返す（提案なし）
- ユーザー発言（「大量検索」を含む）→ `search_files` を6回まとめて呼び、ツール履歴のページング確認用に12件の ToolEntry を作る
- ユーザー発言（「MCP」を含む）→ `mcp__mock__echo` を `{ "text": "hello mcp" }` で呼ぶ提案（Action モードのみ。ヘッドレスでは MCP サーバー `mock` がモック接続され `echo` ツールを公開する）
- ユーザー発言（「質問して」を含む）→ 途中本文の後に `ask_user`（2件の質問）を呼び、`mock-question-1` のツール結果が返ると「回答ありがとうございます。完了です。」を返す
- Chat モードのユーザー発言 → ツールを呼ばず「了解しました。 Chat モードのためツールは使用しません。」を返して完了
- ツール結果 → 完了メッセージ
  - `Applied` で始まる → 「変更を適用しました。完了です。」
  - `Command finished` で始まる → 「コマンドを実行しました。完了です。」
  - `MCP tool finished` で始まる → 「MCP ツールを実行しました。完了です。」
  - `MCP tool failed` で始まる → 「MCP ツールの実行に失敗しました。」
  - `Rejected` / `Cancelled` で `MCP` を含む → 「MCP ツールは実行しませんでした。」
  - その他 → 「変更は適用しませんでした。」
- Mock 選択中のサマリーは「テスト・デモ用の応答を返します」

## テスト環境の前提

- ヘッドレスエンジンでは `data_dir()` が `None`。セッション/`settings.json` の保存はテスト間で共有されない
- `nsh.json` の `capabilities`（`homeDir` と `${homeDir}` の fs read/write）は、テストが `fs/promises` で一時ワークスペースを作るためのもの。`clipboard: true` はチャットのコピー（`set_clipboard_text`）に、`picker: true` はチャットのファイル添付（`pick_files`）に、`notifications: true` はレスポンス通知（応答完了・`ask_user` の質問、`show_notification`）に必要。Rust 側のファイルアクセスは capability の対象外
- 実アプリの保存先は `~/.fhrk78-harness`（`nsh.json` の `dataDir`、`src/core/storage.rs`）。ヘッドレスでは `data_dir()` が `None` だが、セッションの一覧・切替と設定（`settings.json` 等）はインメモリで動く
- スキル（`~/.agents/skills` / ワークスペースの `.agents/skills`）の探索は `src/core/skills.rs` の `SkillCatalog`。単体テストは一時フォルダを渡して検証し、実ユーザーのホームには依存しない。E2E の Mock はプロンプトを使わないため、テスト環境の実スキルの有無で結果が変わらない
- システムプロンプトの設定は `src/core/system_prompt.rs`。`data_dir() == None` のヘッドレスでは `system_prompt.json` に保存されず、`Controller::prompt_settings` のインメモリ状態だけが残る（設定フルページ再オープンでは保持、アプリ再起動では消える）
- ヘッドレステストではプロバイダーの選択状態は既定で未選択（Mock）。環境変数 `OPENAI_API_KEY` があってもヘッドレスでは自動有効化せず、Mock 前提のテストには影響しない。実アプリでは環境変数/上書きキーがあるプロバイダーが既定で有効になる
- ヘッドレスでは独自プロバイダーの `/models` 取得もネットワークを使わず、`custom_provider::mock_models()`（`custom-model-a` / `custom-model-b` と料金・最大コンテキスト）を返す。実 HTTP 取得とメタデータ解析は `custom_provider.rs` の単体テスト（ローカル TCP サーバー）で確認する
- ヘッドレスでは MCP サーバーもモック接続（実プロセス・HTTP なし）。有効な設定サーバーは即座に接続済みになりモックツール `echo` を公開する。設定はインメモリで、ダイアログ再オープンでは保持される
- ビルドがデバッグだと、チャットの自動スクロール effect により
  `a signal was written in an effect...` の警告がテストログに出ることがある（テスト結果には影響しない）
- テスト環境では実際の OpenAPI などネットワークに繋がない。genai の待ち受けは単体テスト（`agent::genai_provider` / `title` / `compact` のローカル TCP サーバー）で確認する
- スキル探索・カタログ注入・`read_skill` は `src/core/skills.rs` と `agent::genai_provider` の単体テストで確認する。E2E は Mock のためスキル本文を消費しない
- 正規表現検索 `search_files` は `src/core/workspace.rs` の単体テスト（単一ファイル・フォルダ再帰・`include`・除外・上限・エラー）と、Mock に「検索」を含む発言を送る E2E（承認なしの自動実行と折りたたみ/展開の確認）で検証する
- スラッシュコマンドは E2E で検証する: 入力欄に `/` を入力すると `slash-command-candidates` に `/compact` と `/exit` の候補と「↑↓ 選択 / Enter・Tab 決定」が表示され、文字入力で前方一致絞り込み、候補押下で入力欄にコマンドが入る（候補は消える）。`/` の状態で ↓ → Enter は `/exit`、Tab は `/compact`、↑ → Tab は `/exit` を補完し、送信はしない。文字を足すとハイライトが先頭へ戻る。`/compact` は会話が短いときエラー、2ターン分の会話では要約カード、入力欄クリア、会話に追加されないこと。`/exit` は `nsh.json` の `application: true` が必要で、`app.quit()` を確認するため `open("..", { ...WINDOW, platform: "windows" })` とデスクトップウィンドウ付きで開く（既定の `open("..", WINDOW)` は iOS 扱いで `app.quit()` が常に false）

## 典型的なテスト失敗と対処

| 症状 | 原因と対処 |
|---|---|
| `no input matches id:...; on screen: [...]` | viewport がスマホサイズのまま／モーダルを開いていない／タブを切り替えていない。`open("..", WINDOW)` と前提操作（settings → providers）を確認 |
| `showing never happened` | `when` の条件が真になっていない。Controller のシグナルやアクションの呼び出しを確認 |
| `expected ... to be less than 4` | レイアウトがずれている。モーダルなら `modal_frame` を使っているか、`dialog()` の子として中央寄せしているか確認 |
| 背景の操作が効かない | モーダルが開いていると背面はブロックされる。モーダル内の test_id を操作するか先に閉じる |
| `nsh test` が cargo test で止まる | Rust の単体テストやコンパイルエラーを先に直す（`cargo test` 単体で確認） |

## docs の更新

| 変更内容 | 更新するファイル |
|---|---|
| 画面構成・領域ごとの挙動・新しい test_id の利用箇所・アイコン使用箇所 | `docs/ui.md` |
| 追加/変更した E2E、`test_id` 一覧、テスト環境の注意、Mock の仕様 | `docs/testing.md` |
| 新しいモジュール（`src/ui/<name>.rs` など）、依存の向き、非同期の注意 | `docs/architecture.md` |
| genai プロバイダー管理、オン/オフ、API キー上書き、モデル取得・切替、補助モデル、ダイアログ実装メモ | `docs/providers.md` |
| ツール語彙・スキル（`.agents/skills`, `read_skill`）・パス安全性・承認フロー | `docs/tools-and-safety.md` |
| ユーザーに見える機能・使い方・制限・ロードマップ | `docs/overview.md` |
| エージェント向けの作業ルール・必読ドキュメント表 | `AGENTS.md` |

- ドキュメントは日本語で、既存の見出し・表・箇条書きのトーンに合わせる
- コードと docs が食い違ったらコードを確認して docs を更新する
- コミットメッセージは既存に倣い `feat:`, `enhance:`, `docs:` など英語の短い要約（履歴参照）

