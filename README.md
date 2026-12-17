# fhrk-78/harness

AI コーディングエージェントとチャットし、ファイル変更を**差分で確認・承認してから適用**できるデスクトップアプリです。Rust + [NSH](https://nsh.dev) で書かれており、UI は Rust（`src/lib.rs` の `App`）です。

現在は **Windows 向け MVP** として、以下を実装しています。

- OpenAI 互換 API（**Chat Completions** と **Responses API** をプロバイダごとに選択可能、SSE ストリーミング / ツール呼び出し）によるチャット
- プロバイダの複数登録（名前 / ベース URL / トークン / モデル名の配列 / API の種類）と、プロバイダ・モデルの実行時切替
- プロバイダの編集・削除（削除は確認ダイアログ付き）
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

## プロバイダの登録とモデル切替

サイドバーの「プロバイダを登録」ボタンを押すと登録ダイアログが開きます。以下の4つを入力して「登録」を押すと、1つのプロバイダとして登録されます（「キャンセル」や右上の×で閉じられます）。

| 項目 | 説明 |
|---|---|
| 名前 | 一覧に表示する一意の名前（`Mock` は組み込み用に予約） |
| ベース URL | `http://` または `https://` で始まる URL。`{base}/chat/completions` に POST します |
| トークン | `Authorization: Bearer <token>` に使うトークン。ローカルサーバーなど不要なら空で可 |
| モデル名 | カンマまたは改行区切りのモデル名（例: `gpt-4o-mini, gpt-4o`）。重複は除去されます。右の「モデルを取得」で `GET {ベースURL}/models` から自動入力できます |
| API の種類 | **Chat Completions**（`/chat/completions`）または **Responses API**（`/responses`） |

- 「モデルを取得」はベース URL とトークンを使って OpenAI 互換の `/models` エンドポイントに問い合わせ、返ってきたモデル ID を並べ替えてモデル名欄に反映します（対応していないサーバーでは手入力してください）
- 同じ名前で再登録すると上書き。各プロバイダ右の鉛筆ボタンで編集ダイアログを開き、内容の変更や削除ができます
- 編集ダイアログの「削除」を押すと確認ダイアログが開き、「削除する」を選んだ場合だけ削除されます。削除したプロバイダが選択中だった場合は Mock に戻ります
- 登録したプロバイダはサイドバーに並び、クリックで切り替えられます
- プロバイダを選ぶと「モデル」欄にそのプロバイダのモデルが並び、クリックで送信に使うモデルを切り替えられます
- 選択中のプロバイダとモデルは `名前 / モデル` として表示されます。別プロバイダへ切り替えたとき、直前のモデルが切り替え先にも存在すれば維持し、なければ先頭のモデルになります
- 登録内容（トークンを含む）はアプリのデータフォルダの `providers.json` に**平文**で保存されます。共有 PC では扱いに注意してください
- 選択中のプロバイダ・モデルはセッションと一緒に保存され、次回起動時に復元されます（プロバイダが削除されていれば Mock に戻ります）
- 組み込みの **Mock** プロバイダは API 不要で、テスト・デモ用の応答を返します

### 環境変数（初期プロバイダ）

`providers.json` が存在しない（登録がない）場合に限り、以下の環境変数から「OpenAI (env)」プロバイダを1件シードします。未設定なら登録一覧は空です。

| 変数 | 既定値 | 説明 |
|---|---|---|
| `OPENAI_API_KEY` | なし | 設定されていると「OpenAI (env)」プロバイダが作られます |
| `OPENAI_BASE_URL` | `https://api.openai.com/v1` | ベース URL |
| `OPENAI_MODEL` | `gpt-4o-mini` | モデル名（1件の配列として登録） |

PowerShell での例:

```powershell
$env:OPENAI_API_KEY = "sk-..."
$env:OPENAI_MODEL = "gpt-4o-mini"
nsh run
```

## 使い方

1. 左サイドバーの「ワークスペース」にフォルダのパスを入力して **Enter** で適用します（右のフォルダアイコンからダイアログで選択することもできます）
2. 「プロバイダ」で **Mock** または登録したプロバイダを選び、必要なら「モデル」を切り替えます
   - Mock は API キー不要で、`hello.txt` の作成や `echo` コマンドの実行を提案するデモ・テスト用プロバイダです
3. 下の入力欄に依頼を書いて「送信」（または Enter）。応答中・承認待ち・コマンド実行中はボタンが「停止」に切り替わり、完了すると「送信」に戻ります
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
  lib.rs                # NSH エントリ（App コンポーネント、native_module 登録）
  ui/mod.rs             # 画面全体のレイアウト（shell）
  ui/controller.rs      # Controller: シグナル状態、プロバイダ・セッション・承認フロー
  ui/sidebar.rs         # サイドバー（ワークスペース、プロバイダ、モデル、登録ボタン、状態）
  ui/chat.rs            # チャット欄（スレッド、メッセージ描画、送信/停止）
  ui/review.rs          # レビューペイン（差分・コマンド提案、承認/拒否、履歴）
  ui/register_dialog.rs # プロバイダ登録ダイアログ
  ui/widgets.rs         # 共通ヘルパー（アイコン付きラベル、ステータス表示など）
  agent/mod.rs          # プロバイダ非依存の型・AgentProvider trait・設定
  agent/mock.rs         # MockProvider
  agent/openai.rs       # OpenAI 互換 Chat Completions アダプタ（SSE ストリーミング、tools、/models 取得）
  agent/responses.rs    # OpenAI 互換 Responses API アダプタ（/responses、SSE ストリーミング、function tools）
  providers.rs          # プロバイダ登録（名前 / ベースURL / トークン / モデル配列）と providers.json
  workspace.rs          # パス検証、読み書き、ChangeProposal、適用・競合検出、コマンド実行
  session.rs            # セッションの保存・復元（data_dir/session.json）
App.test.tsx            # ヘッドレス E2E テスト（nsh test）
```

- **プロバイダ非依存**: UI とコアは `AgentProvider` trait と共通イベント（`TextDelta` / `ToolCalls` / `Done` / `Error`）だけを扱います。新しいバックエンドはアダプタを追加するだけです
- **提案 → 承認 → 適用**: エージェントのファイル変更・コマンド実行は提案として保留され、承認されるまで実行されません。ファイルのパスはワークスペース内に正規化され、`..` や絶対パスは拒否されます
- **API 仕様**: プロバイダごとに **Chat Completions API**（`POST {ベースURL}/chat/completions`）か **Responses API**（`POST {ベースURL}/responses`）を選べます。どちらも `stream: true` の SSE と function tools を使い、モデル一覧は共通で `GET {ベースURL}/models` を使います
- **ツール**: `list_files` / `read_file` は自動実行、`write_file` / `replace_in_file` / `run_command` は承認待ちの提案になります
- **非同期**: HTTP と SSE の読み取り、コマンド実行は専用スレッドで行い、イベントをチャネル経由で UI スレッド（NSH エンジン）に渡してシグナルを更新します

## 開発

```sh
nsh check          # Rust の cargo check + TS 型チェック
nsh test           # cargo test の後、App.test.tsx をヘッドレス実行
cargo test         # workspace / SSE パーサなど純 Rust コアの単体テスト
```

テストは API キー不要です。Mock プロバイダと一時ワークスペースで、送信・ストリーミング表示・差分表示・承認によるファイル反映・拒否時の未反映・コマンドの承認/拒否・停止・新しい会話・プロバイダ登録とモデル切替を検証します。

AI エージェントがこのリポジトリで作業する際の詳細なガイドは [AGENTS.md](AGENTS.md) を参照してください。

## 現時点の制限・今後の予定

- 対応 OS は Windows のみ（MVP）
- ハンク単位の採否、実行中コマンドのキャンセル、履歴からのロールバックは未実装
- 保存されるセッションは 1 つ（最後に開いていたもの）のみ
- プロバイダ設定のトークンはローカルファイルに平文保存（OS の資格情報ストアは未使用）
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
