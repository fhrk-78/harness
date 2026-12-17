# AGENTS.md — このリポジトリで作業する AI エージェント向けガイド

## このプロジェクトは何か

**harness** は、AI コーディングエージェントと対話し、ファイル変更を差分で確認・承認してから適用するためのデスクトップ GUI アプリです。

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

## 環境変数（OpenAI 互換プロバイダ）

| 変数 | 既定値 | 用途 |
|---|---|---|
| `OPENAI_API_KEY` | なし（未設定ならエラー表示） | Bearer トークン |
| `OPENAI_BASE_URL` | `https://api.openai.com/v1` | `/chat/completions` をぶら下げるベース URL |
| `OPENAI_MODEL` | `gpt-4o-mini` | モデル名 |

API キーはログ・会話・保存物に書き出さない。設定は送信時に `ProviderConfig::openai_from_env()` で読む。

## アーキテクチャ

```
src/
  lib.rs            # App ルート、Controller（シグナル + アクション）、UI 描画
  agent/
    mod.rs          # プロバイダ非依存の型・trait・設定（NSH 非依存）
    mock.rs         # 決定論的 MockProvider（テスト・デモ用）
    openai.rs       # OpenAI 互換 API アダプタ（ureq + SSE パース）
  workspace.rs      # パス検証、読み書き、ChangeProposal、適用・競合検出、コマンド実行（NSH 非依存）
  session.rs        # セッションの保存・復元（data_dir/session.json、NSH 非依存）
App.test.tsx        # ヘッドレステスト（nsh test）
```

### 依存の向き

- `agent/`・`workspace.rs`・`session.rs` は NSH UI に依存させない（`cargo test` で検証するため）
- UI（`src/lib.rs`）は `Controller` 経由で状態を更新し、プロバイダ固有の型を持ち込まない
- 新しいプロバイダは `AgentProvider` trait を実装し、`agent::build_provider` と `ProviderKind` に追加する

### NSH の作法（`src/lib.rs`）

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
- 現在の使用箇所: サイドバー見出し（Robot / FolderOpen / Plug / Activity）、プロバイダボタン（Flask / Api）、開く・参照・送信・停止・新しい会話、チャット見出し、レビュー見出し、承認（Check）・拒否（X）、ツール呼び出しカード、履歴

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

- `cargo test`: `workspace.rs`（パス検証・適用・競合・拒否、コマンド実行・タイムアウト）、`agent::openai`（SSE チャンク解析・ツール呼び出し断片の結合・ローカル互換サーバーとのストリーミング）、`session.rs`（保存・復元・破損ファイル）
- `App.test.tsx`: Mock プロバイダを選び、一時フォルダをワークスペースとして開き、送信 → ストリーミング表示 → 差分表示 → 承認でファイル反映 / 拒否で未反映、コマンドの承認・拒否、停止、新しい会話、を検証
- UI 要素には `test_id` を付け、テストは `id:` セレクタで操作する
  - `workspace-input`, `open-workspace`, `pick-folder`, `provider-mock`, `provider-openai`, `message-input`, `send`, `stop`, `new-conversation`, `approve`, `reject`
- Mock プロバイダは決定論的:
  - ユーザー発言（「コマンド」を含まない）→ `hello.txt` の作成を提案
  - ユーザー発言（「コマンド」を含む）→ `echo mock-command-ok` の実行を提案
  - ツール結果 → 完了メッセージ（`Applied` →「変更を適用しました。完了です。」、`Command finished` →「コマンドを実行しました。完了です。」、その他 →「変更は適用しませんでした。」）
- ヘッドレスの既定ビューポートはスマホサイズ（390×844）なので、`open(".", { width: 1280, height: 800 })` でデスクトップサイズを指定する
- `nsh.json` の `capabilities`（`homeDir` と `${homeDir}` の fs read/write）は `App.test.tsx` が `fs/promises` で一時ワークスペースを作るためのもの。Rust 側のファイルアクセスは capability の対象外（ゲートされない）

## ロードマップ

- M0（完了）: モジュール骨格、プロバイダ抽象、Mock/OpenAI アダプタ、ワークスペース、差分レビュー、承認/拒否、テスト
- M1（一部完了）: セッション永続化・復元、自動スクロール、新しい会話、停止時の整合性、コマンド実行（承認制）は完了。ハンク単位の採否、実行中コマンドのキャンセル、複数セッション管理は未実装
- M2: CLI 系エージェント（OpenCode / Claude Code 等）アダプタ、テスト実行結果の構造化表示、レビューコメント注釈
- M3: 履歴からのロールバック、プロバイダ設定 UI、Windows 以外の検証

現時点のスコープ外: マルチエージェント並列、モバイル/Web パッケージ、クラウド同期。
