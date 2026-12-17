# アーキテクチャ

## ディレクトリ構成

```
src/
  lib.rs                # NSH エントリのみ（App コンポーネントと native_module 登録）
  main.rs               # ネイティブバックエンドで直接起動するバイナリ
  ui/
    mod.rs              # shell（サイドバー + チャット + レビュー + ダイアログ）と main_pane
    controller.rs       # Controller（シグナル状態、セッション/プロバイダ/ツール/承認フロー）
    sidebar.rs          # サイドバー（ワークスペース入力、状態、下部に固定した設定ボタン）
    settings_dialog.rs  # 設定モーダル（全般タブ・プロバイダータブ。プロバイダ一覧/モデル切替/登録ボタンはここ）
    chat.rs             # チャット欄（スレッド、メッセージ描画、コンポーザー、送信/停止の切替）
    review.rs           # レビューペイン（DiffView / コマンド提案、承認・拒否、履歴）
    register_dialog.rs  # プロバイダ登録/編集モーダルと削除確認モーダル（設定モーダルの上に重なる）
    widgets.rs          # 共通ヘルパー（icon_label, label, field_caption, tool_icon, truncate, status_text 等）
  agent/
    mod.rs              # プロバイダ非依存の型・AgentProvider trait・ProviderConfig（NSH 非依存）
    mock.rs             # 決定論的 MockProvider（テスト・デモ用）
    openai.rs           # OpenAI 互換 Chat Completions アダプタ（ureq + SSE パース、tool_specs、/models 取得）
    responses.rs        # OpenAI 互換 Responses API アダプタ（/responses、SSE イベントの蓄積）
  providers.rs          # ProviderProfile の登録・検証・providers.json 保存、環境変数シード（NSH 非依存）
  workspace.rs          # パス検証、読み書き、ChangeProposal、適用・競合検出、コマンド実行（NSH 非依存）
  session.rs            # セッションの保存・復元（data_dir/session.json、NSH 非依存）
App.test.tsx            # ヘッドレステスト（nsh test）
docs/                   # このドキュメント群
AGENTS.md               # エージェント向けの入口（読むべき docs の案内）
```

## 依存の向きと可視性

- `agent/`・`providers.rs`・`workspace.rs`・`session.rs` は NSH UI に依存させない（`cargo test` で検証するため）
- `ui/controller.rs` は状態とアクションだけを持ち、NSH のウィジェット（`button` / `input` / `diff_view` など）は描画しない。各 view モジュールは `Controller` のシグナルを読み、`pub(super)` のアクションメソッドを呼ぶ
- `Controller` のフィールドと UI から使うメソッドは `pub(super)`（`ui` サブツリー内で共有）、`Controller::new` と `ui::shell` は `pub(crate)`（`lib.rs` から利用）
- UI（`src/ui/`）は `Controller` 経由で状態を更新し、プロバイダ固有の型を持ち込まない
- OpenAI 互換のプロバイダは UI から登録する `ProviderProfile` で増やせる。別種のバックエンドを足す場合は `AgentProvider` trait を実装し、`Controller::active_provider` の分岐に追加する（`build_provider` / `ProviderKind` は廃止済み）

## ブランディング

アプリの正式名称は **fhrk-78/harness**（ウィンドウタイトル `src/main.rs`、サイドバー `src/ui/sidebar.rs`、`docs/overview.md` の見出し）。`/` を含められない技術名・パッケージ名には **fhrk78-harness** を使う:

- `Cargo.toml` の package name: `fhrk78-harness`（Rust のクレート識別子は `fhrk78_harness`、`src/main.rs` は `fhrk78_harness::App` を参照）
- `nsh.json` の `"name"`: `fhrk78-harness`（`/` を含めると NSH がパッケージ名として使えず無視する）
- native module 名（`src/lib.rs`）: `fhrk78-harness/native`

## プロバイダ非依存の設計

UI とコアは `AgentProvider` trait と共通イベント（`TextDelta` / `ToolCalls` / `Done` / `Error`）だけを扱います。新しいバックエンドはアダプタを追加するだけです。

- 会話は `ProviderMessage`（`User` / `Assistant { content, tool_calls }` / `Tool { call_id, content }`）の列。OpenAI 形式への変換はアダプタ内
- プロバイダのターンは「テキスト差分 → `ToolCalls` か `Done` か `Error`」。ツール呼び出し後は承認/読み取り結果を `Tool` メッセージとして追加し、すべて決着したら次のターンを自動で開始する
- 各アダプタは `stream_turn(&self, messages, cancel, tx)` を実装し、専用スレッドでブロッキング I/O を行いながら `tokio::sync::mpsc::UnboundedSender<ProviderEvent>` にイベントを送る

## 非同期・スレッドモデルと NSH の作法（`src/ui/`）

- 状態は `signal(...)`。`Signal` / `ReadSignal` は `Copy`
- UI 更新はエンジンスレッド。ブロッキング処理（HTTP・スレッド・コマンド実行）は `std::thread` に逃がし、`tokio::sync::mpsc` / `oneshot` で結果を送る
- エンジンスレッド側では `spawn(async move { ... })` で受信ループを回し、シグナルを更新する
- **重要**: `spawn` は現在の owner に紐づく。`dynamic` 区域内のボタンから直接 `spawn` すると、再描画で owner が破棄されてタスクがキャンセルされる。Controller が App ルートの `Owner` を保持し、`owner.run(|| spawn(...))` で起動すること
- 動的な子要素は `dynamic(move || ...)`、条件分岐は `when(cond, || ...)`、リストは `each(items, key, row)`
- チャットの自動スクロールは `element_ref()` + `effect` で `scroll_to_end(false)` を呼ぶ

## セッションの永続化

- `session.json`（`data_dir()` 配下）にワークスペース、選択プロバイダ、選択モデル、会話、提案と承認履歴を保存する
- 起動時にワークスペースが存在すれば復元する。承認待ちが残っていれば「承認待ち」状態で復帰する
- 保存タイミング: 送信、ターン完了/エラー/ツール呼び出し、承認・拒否、停止、新しい会話、ワークスペースを開く、プロバイダ選択・モデル選択
- ヘッドレスの `data_dir()` は `None` なのでテストには影響しない
- プロバイダ設定は別ファイル `providers.json`（[providers.md](providers.md) 参照）
