# AGENTS.md — このリポジトリで作業する AI エージェント向けガイド

## このプロジェクトは何か

**fhrk-78/harness** は、AI コーディングエージェントと対話し、ファイル変更を差分で確認・承認してから適用するためのデスクトップ GUI アプリです。

- 技術構成: Rust + [NSH](https://nsh.dev) 0.10.0（ネイティブ UI フレームワーク）
- UI は **Rust 優先**（`src/lib.rs` の `App` コンポーネント）。TSX はテストと必要時のみ
- 対応プラットフォーム: **まず Windows のみ**（MVP）。NSH 自体は他 OS にも対応するが検証対象外
- エージェントバックエンド: **プロバイダ非依存**。MVP では OpenAI 互換 API（Chat Completions + SSE ストリーミング + tools）と、テスト用の Mock プロバイダを実装

## 編集ポリシー（最重要の不変条件）

エージェントによるファイル変更は必ず **提案 → 承認 → 適用** の順を踏む。

1. エージェントの変更系ツール（`write_file` / `replace_in_file` / `run_command`）は直接実行しない
2. ハーネスが `ChangeProposal { kind, call_id, status }` を作り、UI のレビューペインに表示する
   - `ProposalKind::File { path, before, after }` は差分（`DiffView`）で表示
   - `ProposalKind::Command { command }` は実行するコマンド行を表示
3. ユーザーが「承認して適用」（コマンドは「承認して実行」）を押したときだけ実行する
   - ファイル: `Workspace::apply` が書き込む（`before` とディスク内容の一致を確認し、競合なら `Failed`）
   - コマンド: `Workspace::run_command` がバックグラウンドスレッドで実行する（`cmd /C`、タイムアウト 120 秒、出力は上限付きでモデルに返す）。実行中は `ProposalStatus::Running`
4. 「拒否」した場合は何も書き込まず/実行せず、その結果をツール結果としてモデルに返す
5. `read_file` / `list_files` のような読み取り専用ツールは自動実行してよい
6. すべての提案が決着し、実行中のコマンドがなくなったら次のターンを自動で開始する。`停止` は保留中の提案を拒否扱いにしてツール結果を返す（実行中のコマンドは完了を待つ）

この不変条件を崩す変更をしないこと。新しい変更系ツールを追加する場合も同じパイプラインを通す。

## コマンド

```sh
nsh check          # cargo check + TS 型チェック
nsh test           # cargo test の後、App.test.tsx をヘッドレス実行
cargo test         # 純 Rust コアの単体テストのみ（高速）
nsh run            # ネイティブホストでアプリを起動（Rust 編集で再ビルド・再起動）
cargo run          # Win32 バックエンドで直接起動
```

- テストは `App.test.tsx` が Mock プロバイダ + 一時ワークスペースで E2E を検証する
- UI を変更したら `nsh check` と `nsh test` の両方を通す
- ビルドが重い場合、`nsh check` 初回は数分かかることがある

## ブランディング

アプリの正式名称は **fhrk-78/harness**（ウィンドウタイトル `src/main.rs`、サイドバー `src/ui/sidebar.rs`、README / AGENTS の見出し）。`/` を含められない技術名・パッケージ名には **fhrk78-harness** を使う:

- `Cargo.toml` の package name: `fhrk78-harness`（Rust のクレート識別子は `fhrk78_harness`、`src/main.rs` は `fhrk78_harness::App` を参照）
- `nsh.json` の `"name"`: `fhrk78-harness`（`/` を含めると NSH がパッケージ名として使えず無視する）
- native module 名（`src/lib.rs`）: `fhrk78-harness/native`

## プロバイダ登録とモデル切替

プロバイダは「名前 / ベース URL / トークン / モデル名の配列 / API の種類（`ApiFlavor`: `ChatCompletions` または `Responses`）」を1セットとする `ProviderProfile`（`src/providers.rs`）として複数登録できる。`providers.json` の旧形式（`api` なし）は `serde(default)` で `ChatCompletions` になる。

- 保存先: `data_dir()/providers.json`（`providers::load` / `providers::save`）。`data_dir()` が `None` のヘッドレステストでは保存されない
- 登録・上書き: 登録ダイアログのフォーム（`profile_from_form`）→ `providers::upsert`（名前は大文字小文字を無視して同一視）。`Mock` は予約名
- 編集: 一覧の鉛筆ボタン → `Controller::open_edit(name)` がフォームにプロファイルを読み込み `editing_provider` に元の名前を入れてダイアログを開く。保存時は同じ位置で置換（リネームしても並び順を保つ）。別の既存名へのリネームは拒否。選択中プロバイダを編集した場合、名前とモデル選択を追従させる（`resolve_model`）
- 削除: 編集ダイアログの「削除」（`delete-provider`）→ `confirm_delete` に名前を入れて確認ダイアログへ。`cancel_delete_provider` で編集ダイアログに戻り、`confirm_delete_provider` で `providers::remove`。選択中のプロバイダを削除すると Mock に戻る
- 検証: 名前必須 / ベース URL は `http://` か `https://` / モデルはカンマ・改行区切りで重複除去し1件以上 / トークンは空可（空なら `Authorization` ヘッダを付けない）
- 状態: `Controller` は `profiles: Signal<Vec<ProviderProfile>>`、`selected_provider: Signal<Option<String>>`（`None` = 組み込み Mock）、`selected_model: Signal<String>`、`editing_provider: Signal<Option<String>>`、`confirm_delete: Signal<Option<String>>`、`new_api: Signal<ApiFlavor>` を持つ
- モデル解決: `ProviderProfile::resolve_model(preferred)` は、そのプロバイダが `preferred` を持つならそれを、なければ先頭のモデルを返す。プロバイダ切替時に直前のモデルが使えなければ先頭にフォールバックする
- 送信時: `Controller::active_provider` が選択プロファイル + `selected_model` から `ProviderConfig { base_url, api_key, model }` を作り、`profile.api` に応じて `agent::openai::OpenAiProvider`（Chat Completions）か `agent::responses::ResponsesProvider`（Responses API）を返す。Mock 選択時は `MockProvider`
- モデル自動取得: 登録ダイアログの「モデルを取得」（`fetch-models`）→ `Controller::fetch_models` がバックグラウンドスレッドで `agent::openai::fetch_models(base_url, token)` を呼ぶ。`GET {base_url}/models` の `data[].id`（`models[].id` / `name` も可）をソート・重複除去してモデル名欄へカンマ区切りで反映。取得中は `fetching_models` シグナルで「取得中…」表示、エラーはダイアログ内に表示
- **API 仕様**: Chat Completions は `agent/openai.rs`（`POST /chat/completions`、`tools[].function` 形式、`data:` の delta を `choices[0].delta` から読む）、Responses API は `agent/responses.rs`（`POST /responses`、`instructions` + `input` 配列、フラットな `tools`、`function_call` / `function_call_output` アイテム、SSE の `response.output_text.delta` / `response.output_item.*` / `response.function_call_arguments.*` / `response.completed` を読む）。ツール定義は `agent::openai::tool_specs()` を共有し、各 API が自分の形に包む
- 永続化: `session.json` に `selected_provider` と `selected_model` を保存。起動時にプロファイルが存在しなければ Mock にフォールバックし、モデルも `resolve_model` で補正する
- トークンは `providers.json` に平文で保存される（ローカル PC 前提）。ログ・会話・`session.json` には書き出さない

### 環境変数（初期プロバイダ）

`providers.json` が無い（読み込み結果が空の）ときだけ、`providers::seed_from_env()` が「OpenAI (env)」プロバイダを1件作る。`OPENAI_API_KEY` が無ければ空。

| 変数 | 既定値 | 用途 |
|---|---|---|
| `OPENAI_API_KEY` | なし | 設定されていれば `token` としてシード |
| `OPENAI_BASE_URL` | `https://api.openai.com/v1` | ベース URL |
| `OPENAI_MODEL` | `gpt-4o-mini` | モデル名（1要素の配列） |

`ProviderConfig::openai_from_env()` は廃止済み。環境変数の読み取りは `providers.rs` に集約する。

## アーキテクチャ

```
src/
  lib.rs              # NSH エントリのみ（App コンポーネントと native_module 登録）
  ui/
    mod.rs            # shell（サイドバー + チャット + レビュー + ダイアログ）と main_pane
    controller.rs     # Controller（シグナル状態、セッション/プロバイダ/ツール/承認フロー）
    sidebar.rs        # サイドバー（ワークスペース入力、プロバイダ一覧、モデル切替、登録ボタン、状態）
    chat.rs           # チャット欄（スレッド、メッセージ描画、コンポーザー、送信/停止の切替）
    review.rs         # レビューペイン（DiffView / コマンド提案、承認・拒否、履歴）
    register_dialog.rs # プロバイダ登録モーダル
    widgets.rs        # 共通ヘルパー（icon_label, label, field_caption, tool_icon, truncate, status_text 等）
  agent/
    mod.rs            # プロバイダ非依存の型・trait・設定（NSH 非依存）
    mock.rs           # 決定論的 MockProvider（テスト・デモ用）
    openai.rs         # OpenAI 互換 Chat Completions アダプタ（ureq + SSE パース、tool_specs、/models 取得）
    responses.rs      # OpenAI 互換 Responses API アダプタ（/responses、SSE イベントの蓄積）
  providers.rs        # ProviderProfile の登録・検証・providers.json 保存、環境変数シード（NSH 非依存）
  workspace.rs        # パス検証、読み書き、ChangeProposal、適用・競合検出、コマンド実行（NSH 非依存）
  session.rs          # セッションの保存・復元（data_dir/session.json、NSH 非依存）
App.test.tsx          # ヘッドレステスト（nsh test）
```

### 依存の向き

- `agent/`・`providers.rs`・`workspace.rs`・`session.rs` は NSH UI に依存させない（`cargo test` で検証するため）
- `ui/controller.rs` は状態とアクションだけを持ち、NSH のウィジェット（`button` / `input` / `diff_view` など）は描画しない。各 view モジュールは `Controller` のシグナルを読み、`pub(super)` のアクションメソッドを呼ぶ
- `Controller` のフィールドと UI から使うメソッドは `pub(super)`（`ui` サブツリー内で共有）、`Controller::new` と `ui::shell` は `pub(crate)`（`lib.rs` から利用）
- UI（`src/ui/`）は `Controller` 経由で状態を更新し、プロバイダ固有の型を持ち込まない
- OpenAI 互換のプロバイダは UI から登録する `ProviderProfile` で増やせる。別種のバックエンドを足す場合は `AgentProvider` trait を実装し、`Controller::active_provider` の分岐に追加する（`build_provider` / `ProviderKind` は廃止済み）

### NSH の作法（`src/ui/`）

- 状態は `signal(...)`。`Signal` / `ReadSignal` は `Copy`
- 動的な子要素は `dynamic(move || ...)`、条件分岐は `when(cond, || ...)`、リストは `each(items, key, row)`
- UI 更新はエンジンスレッド。ブロッキング処理（HTTP・スレッド・コマンド実行）は `std::thread` に逃がし、`tokio::sync::mpsc` / `oneshot` で結果を送る
- エンジンスレッド側では `spawn(async move { ... })` で受信ループを回し、シグナルを更新する
- **重要**: `spawn` は現在の owner に紐づく。`dynamic` 区域内のボタンから直接 `spawn` すると、再描画で owner が破棄されてタスクがキャンセルされる。Controller が App ルートの `Owner` を保持し、`owner.run(|| spawn(...))` で起動すること
- 会話は `ProviderMessage`（User / Assistant / Tool）の列。OpenAI 形式への変換はアダプタ内
- プロバイダのターンは「テキスト差分 → ToolCalls か Done か Error」。ツール呼び出し後は承認/読み取り結果を Tool メッセージとして追加し、次のターンを自動で開始する
- セッションは `data_dir()/session.json` に保存し、起動時にワークスペースが存在すれば復元する（ヘッドレスの `data_dir()` は `None` なのでテストには影響しない）
- チャットの自動スクロールは `element_ref()` + `effect` で `scroll_to_end(false)` を呼ぶ

### アイコン（`nsh-icon-tabler` 0.2.5）

UI のアイコンは `Tabler`（[Tabler Icons](https://tabler.io/icons)）から描く。`nsh-icon-tabler` は `Cargo.toml` に導入済みで、コードが名前を挙げた定数だけがバイナリに入る（`all` feature は使わない）。名前は Tabler のアイコン名を PascalCase にしたもの（`folder-open` → `Tabler::FolderOpen`、`file-diff` → `Tabler::FileDiff`、`player-stop` → `Tabler::PlayerStop`）。塗りつぶし版は `...Filled` 接尾辞。定数一覧は `~/.cargo/registry/src/*/nsh-icon-tabler-0.2.5/src/icons.rs` で確認できる。

```rust
use nsh_icon_tabler::{Icon, Tabler, icon, labeled_icon}; // Icon は nsh_icon::Icon の再エクスポート

// 装飾アイコン: 既定 16pt、周囲の text_color を継承、スクリーンリーダーには隠される
view()
    .flex_row()
    .items_center()
    .gap_2()
    .text_color(move || theme().muted_foreground)
    .child(icon(Tabler::FolderOpen).size(px(16.0))) // size で変更可、色は .text_color(...) を直接付けてもよい
    .child(text("ワークスペース"))

// アイコンだけの操作（意味を持つ場合）: ラベルを付ける
labeled_icon(Tabler::X, "閉じる").size(px(16.0))
```

このリポジトリの `src/lib.rs` にあるヘルパー:

- `icon_label(glyph, label, color)` — アイコン＋ラベルを `gap_2` で並べ、両方に `text_color(color)` を適用する。ボタンの子にそのまま渡せる（例: `.child(icon_label(Tabler::Send, "送信", move || theme().primary_foreground))`）。色には `move || theme().xxx` のクロージャを渡す。
  - 戻り値は `impl IntoElement + use<T>`。シグネチャを変えるときは `use<T>` を外さないこと（`&format!(...)` のような一時文字列をラベルに渡すと借用エラーになるため）
- `label(glyph, text)` — サイドバー等の小見出し（14pt アイコン＋12pt semibold、muted 色）
- `tool_icon(name)` — ツール名 → アイコンの対応（`write_file` → `FilePlus`、`run_command` → `Terminal` など）。新しいツールを追加したらここにもアイコンを割り当てる

注意点:

- `icon()` は周囲の文字色を継承する。ボタン内でラベルだけに色を付けるとアイコンが別色になるため、`icon_label` か親の `.text_color(...)` でまとめて指定する
- アイコンはテキストノードを増やさないので、`App.test.tsx` の `text:` セレクタや `texts()` には影響しない
- 現在の使用箇所: サイドバー見出し（Robot / FolderOpen / Plug / Activity）、プロバイダボタン（Flask / Api）、フォルダ選択・送信・停止・新しい会話、チャット見出し、レビュー見出し、承認（Check）・拒否（X）、ツール呼び出しカード、履歴

### ツール語彙（プロバイダ非依存）

| ツール | 引数 | 扱い |
|---|---|---|
| `list_files` | `path?` | 自動実行。`.git` / `target` / `.nsh` / `node_modules` は除外、最大 200 件 |
| `read_file` | `path` | 自動実行（20,000 文字で切り詰め） |
| `write_file` | `path`, `content` | 提案を作成（要承認） |
| `replace_in_file` | `path`, `old_text`, `new_text` | 提案を作成（要承認）。`old_text` は一意に一致すること |
| `run_command` | `command` | 提案を作成（要承認）。ワークスペースルートで `cmd /C`（非 Windows は `sh -c`）、120 秒タイムアウト、stdout/stderr は各 8,000 文字で切り詰め |

### パス安全性

`Workspace::resolve` は絶対パス・`..`・ルート逸脱を拒否し、存在するファイルは canonicalize 後にルート配下であることを確認する。新規ファイルは親ディレクトリを canonicalize して確認する。この検証をバイパスする変更を入れないこと。

## テスト方針

- `cargo test`: `workspace.rs`（パス検証・適用・競合・拒否、コマンド実行・タイムアウト）、`agent::openai`（SSE チャンク解析・ツール呼び出し断片の結合・ローカル互換サーバーとのストリーミング・`/models` の解析と取得）、`agent::responses`（リクエストの input 変換・SSE イベント蓄積・エラーイベント・ローカル互換サーバーとのストリーミング）、`providers.rs`（モデル文字列パース・フォーム検証・upsert/remove・resolve_model・保存/復元・旧形式の `api` デフォルト）、`session.rs`（保存・復元・旧形式/破損ファイル）
- `App.test.tsx`: Mock プロバイダを選び、一時フォルダをワークスペースとして開き、送信 → ストリーミング表示 → 差分表示 → 承認でファイル反映 / 拒否で未反映、コマンドの承認・拒否、プロバイダ登録（API 種類の選択）とモデル切替、編集（リネーム・API 切替）・削除確認（キャンセルで編集に戻る／確定で Mock へフォールバック）、停止、新しい会話、を検証
- UI 要素には `test_id` を付け、テストは `id:` セレクタで操作する
  - ワークスペース: `workspace-input`（パスを直接編集し Enter = `on_submit` で適用。「開く」ボタンは無い）、`pick-folder`（フォルダ選択ダイアログ）
  - プロバイダ: `provider-mock`（組み込み Mock）、`provider-profile-{index}`（登録プロファイル、0始まり）、`edit-provider-{index}`、`model-{index}`（選択中プロファイルのモデル）
  - 登録/編集ダイアログ: 開く `open-register-dialog`、閉じる `close-register-dialog` / `cancel-register-provider`、フィールド `provider-name-input`, `provider-base-url-input`, `provider-token-input`, `provider-models-input`、API 種類 `api-chat-completions` / `api-responses`、モデル取得 `fetch-models`、保存 `register-provider`、編集時のみ `delete-provider`
  - 削除確認ダイアログ: `confirm-delete-dialog`, キャンセル `cancel-delete-provider`、確定 `confirm-delete-provider`、閉じる `close-confirm-delete-dialog`（キャンセルすると編集ダイアログに戻りフォーム内容は保持される）
  - チャット/レビュー: `message-input`, `send`, `stop`, `new-conversation`, `approve`, `reject`
- コンポーザーの送信/停止は `busy` シグナルで排他切替: `busy == false` のときだけ `send`、`busy == true`（応答待ち・承認待ち・コマンド実行中）のときだけ `stop` が描画される。テストで両方が同時に出ていないことを確認している
- プロバイダ登録/編集モーダル（`register_dialog`）と削除確認モーダル（`confirm_delete_dialog`）は共通の `modal_frame(label, panel)` を使う。`dialog().label(label).animation(ModalAnimation::Fade)`（既定のスライドではなくフェードイン）の子に `w(window().width)` / `h(window().height)` のフルサイズ view（半透明背景 `rgba(0x00000073)` + `.backdrop_blur(px(12.0))`、`flex_col + items_center + justify_center`、`on_press(|| {})` で背面のクリックを遮る）を置き、その中央にパネル（登録/編集 `test_id("register-dialog")` 幅 460、削除確認 `test_id("confirm-delete-dialog")` 幅 420）を入れる。登録/編集ダイアログは `editing_provider` の有無でタイトル・アイコン・保存ラベル・削除ボタンの表示を切り替える
  - 注意: `overlay()` や `absolute().inset_0()` を `when` の内側や `dialog()` の外側に置くと、モーダルルート／リージョンの都合で左上 (0,0) に寄る。中央寄せは必ず `dialog()` の子として行い、E2E で `app.layout("id:register-dialog")` がビューポート中央（±4px）にあることを検証している
  - 登録成功で閉じ、検証エラー時は開いたままダイアログ内にエラーを表示する。ダイアログ内の入力はサイドバーから削除済みなので、同じ `test_id` が重複しない
- Mock プロバイダは決定論的:
  - ユーザー発言（「コマンド」を含まない）→ `hello.txt` の作成を提案
  - ユーザー発言（「コマンド」を含む）→ `echo mock-command-ok` の実行を提案
  - ツール結果 → 完了メッセージ（`Applied` →「変更を適用しました。完了です。」、`Command finished` →「コマンドを実行しました。完了です。」、その他 →「変更は適用しませんでした。」）
- ヘッドレスの既定ビューポートはスマホサイズ（390×844）なので、`open(".", { width: 1280, height: 800 })` でデスクトップサイズを指定する
- `nsh.json` の `capabilities`（`homeDir` と `${homeDir}` の fs read/write）は `App.test.tsx` が `fs/promises` で一時ワークスペースを作るためのもの。Rust 側のファイルアクセスは capability の対象外（ゲートされない）
- 既定の選択は Mock（`selected_provider = None`）なので、環境変数に `OPENAI_API_KEY` があっても Mock 前提の既存テストは影響を受けない

## ロードマップ

- M0（完了）: モジュール骨格、プロバイダ抽象、Mock/OpenAI アダプタ、ワークスペース、差分レビュー、承認/拒否、テスト
- M1（一部完了）: セッション永続化・復元、自動スクロール、新しい会話、停止時の整合性、コマンド実行（承認制）は完了。ハンク単位の採否、実行中コマンドのキャンセル、複数セッション管理は未実装
- M2: CLI 系エージェント（OpenCode / Claude Code 等）アダプタ、テスト実行結果の構造化表示、レビューコメント注釈
- M3: 履歴からのロールバック、プロバイダ設定 UI、Windows 以外の検証

現時点のスコープ外: マルチエージェント並列、モバイル/Web パッケージ、クラウド同期。
