# harness

AI コーディングエージェントとチャットし、ファイル変更を**差分で確認・承認してから適用**できるデスクトップアプリです。Rust + [NSH](https://nsh.dev) で書かれており、UI は Rust（`src/lib.rs` の `App`）です。

現在は **Windows 向け MVP** として、以下を実装しています。

- OpenAI 互換 API（Chat Completions / SSE ストリーミング / ツール呼び出し）によるチャット
- ストリーミング表示（Markdown として描画）と自動スクロール
- ワークスペース（フォルダ）の選択とオープン
- エージェントのファイル変更提案を `DiffView` で表示し、承認して適用 / 拒否
- エージェントのコマンド実行提案（`cmd /C`、タイムアウト 120 秒）を承認して実行 / 拒否し、出力を会話に反映
- セッション（ワークスペース、会話、提案の履歴）の保存と次回起動時の復元
- テスト・デモ用の Mock プロバイダ

## 必要なもの

- Windows
- [nsh](https://nsh.dev) 0.10.0（`nsh --version` で確認）
- Rust ツールチェーン（`nsh` / `cargo` がビルドに使う）
- OpenAI 互換 API を使う場合: API キー（環境変数）

## 起動

```sh
nsh run       # このマシンのネイティブバックエンド（Windows: Win32）で起動。Rust 編集で再ビルド・再起動
cargo run     # Win32 バックエンドで直接起動
```

## 設定（環境変数）

OpenAI 互換プロバイダは以下の環境変数を読みます。

| 変数 | 既定値 | 説明 |
|---|---|---|
| `OPENAI_API_KEY` | なし | API キー。未設定の場合、OpenAI 互換プロバイダで送信するとエラーになります |
| `OPENAI_BASE_URL` | `https://api.openai.com/v1` | ベース URL。`{base}/chat/completions` に POST します |
| `OPENAI_MODEL` | `gpt-4o-mini` | モデル名 |

API キーは画面・会話・ログには保存しません。

PowerShell での例:

```powershell
$env:OPENAI_API_KEY = "sk-..."
$env:OPENAI_MODEL = "gpt-4o-mini"
nsh run
```

## 使い方

1. 左サイドバーの「ワークスペース」にフォルダのパスを入力して「開く」、または「参照...」でフォルダを選択します
2. 「プロバイダ」で **OpenAI互換** または **Mock** を選びます
   - Mock は API キー不要で、`hello.txt` を作成する提案を返すデモ・テスト用プロバイダです
3. 下の入力欄に依頼を書いて「送信」（または Enter）
4. 応答がストリーミング表示されます。ファイル変更の提案があると右ペインに差分が、コマンド実行の提案があると実行するコマンドが表示されます
5. 提案を確認して「承認して適用」（コマンドは「承認して実行」）または「拒否」を選びます
   - ファイルの承認: ディスクに書き込み、結果をエージェントに返して会話を続行します（書き込み前にファイルが変更されていた場合は競合として失敗します）
   - コマンドの承認: ワークスペースのフォルダでコマンドを実行し、終了コード・標準出力・標準エラーをエージェントに返して会話を続行します（120 秒でタイムアウト）
   - 拒否: 何も書き込まず/実行せず、拒否したことをエージェントに返します

- 会話の途中で「停止」を押すと、実行中のエージェントの応答を打ち切れます。承認待ちの提案は拒否扱いになり、実行中のコマンドは完了を待ちます
- 「新しい会話」で、開いているワークスペースを保ったまま会話と提案の履歴を消去できます
- 会話・提案・ワークスペースはアプリのデータフォルダに保存され、次回起動時に（ワークスペースが存在すれば）復元されます

## 仕組み

```
src/
  lib.rs            # UI（Rust / NSH）と Controller。シグナルによる状態管理、承認フロー
  agent/mod.rs      # プロバイダ非依存の型・AgentProvider trait・設定
  agent/mock.rs     # MockProvider
  agent/openai.rs   # OpenAI 互換 API アダプタ（SSE ストリーミング、tools）
  workspace.rs      # パス検証、読み書き、ChangeProposal、適用・競合検出、コマンド実行
  session.rs        # セッションの保存・復元（data_dir/session.json）
App.test.tsx        # ヘッドレス E2E テスト（nsh test）
```

- **プロバイダ非依存**: UI とコアは `AgentProvider` trait と共通イベント（`TextDelta` / `ToolCalls` / `Done` / `Error`）だけを扱います。新しいバックエンドはアダプタを追加するだけです
- **提案 → 承認 → 適用**: エージェントのファイル変更・コマンド実行は提案として保留され、承認されるまで実行されません。ファイルのパスはワークスペース内に正規化され、`..` や絶対パスは拒否されます
- **ツール**: `list_files` / `read_file` は自動実行、`write_file` / `replace_in_file` / `run_command` は承認待ちの提案になります
- **非同期**: HTTP と SSE の読み取り、コマンド実行は専用スレッドで行い、イベントをチャネル経由で UI スレッド（NSH エンジン）に渡してシグナルを更新します

## 開発

```sh
nsh check          # Rust の cargo check + TS 型チェック
nsh test           # cargo test の後、App.test.tsx をヘッドレス実行
cargo test         # workspace / SSE パーサなど純 Rust コアの単体テスト
```

テストは API キー不要です。Mock プロバイダと一時ワークスペースで、送信・ストリーミング表示・差分表示・承認によるファイル反映・拒否時の未反映・コマンドの承認/拒否・停止・新しい会話を検証します。

AI エージェントがこのリポジトリで作業する際の詳細なガイドは [AGENTS.md](AGENTS.md) を参照してください。

## 現時点の制限・今後の予定

- 対応 OS は Windows のみ（MVP）
- ハンク単位の採否、実行中コマンドのキャンセル、履歴からのロールバックは未実装
- 保存されるセッションは 1 つ（最後に開いていたもの）のみ
- CLI 系エージェント（OpenCode / Claude Code 等）のアダプタ、レビューコメント注釈は今後の対応

## NSH の参考情報

このアプリは NSH の Rust アプリテンプレートから初期化されています。NSH の一般的なコマンド:

```sh
nsh check                    # cargo check of the crate, then type checks App.test.tsx
nsh test                     # cargo test, then App.test.tsx
nsh test nsh.json --trace    # headless: what the root mounts, and the time of each commit
nsh package --target web     # or ios, android, macos, linux, windows
```

UI の部品は `nsh-base` の `TextView`（Markdown ストリーミング）、`DiffView`、`Input` などを利用しています。NSH の詳細は <https://nsh.dev> を参照してください。
