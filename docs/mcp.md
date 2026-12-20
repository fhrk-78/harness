# MCP クライアント

[MCP (Model Context Protocol)](https://modelcontextprotocol.io/) サーバーへ `rmcp` crate（3.16）の **client** feature で接続し、取得したツールをエージェント（Action モード）から使えるようにする。独自の JSON-RPC 実装は持たない。

## 依存と機能

`Cargo.toml`:

```toml
rmcp = { version = "3.16", default-features = false, features = [
  "client",
  "transport-child-process",
  "transport-streamable-http-client-reqwest",
  "reqwest",
] }
```

- **stdio**: `transport-child-process` の `TokioChildProcess` でローカルコマンドを子プロセスとして起動し、stdin/stdout で JSON-RPC を話す
- **Streamable HTTP**: `transport-streamable-http-client-reqwest` + `reqwest`（rustls）の `StreamableHttpClientTransport::from_uri` で HTTP エンドポイントへ接続する
- `server` / `macros` は使わない（クライアント専用）
- 接続は `rmcp::ServiceExt::serve`（クライアントハンドラは `()`）で初期化し、`Peer::list_all_tools` でツール一覧を取得、`Peer::call_tool` で実行する
- MCP の resources / prompts / sampling / elicitation / OAuth は未対応（ツールのみ）

## 設定（`settings.json` の `mcp_servers`）

`AppSettings::mcp_servers: Vec<McpServerConfig>`（`src/settings.rs`）として保存する。

```json
{
  "mcp_servers": [
    {
      "name": "filesystem",
      "enabled": true,
      "transport": {
        "type": "stdio",
        "command": "npx",
        "args": ["-y", "@modelcontextprotocol/server-filesystem", "C:\\work"],
        "env": {
          "LOG_LEVEL": "debug"
        }
      }
    },
    {
      "name": "remote",
      "enabled": false,
      "transport": {
        "type": "http",
        "url": "https://mcp.example.com/mcp",
        "headers": {
          "Authorization": "Bearer token"
        }
      }
    }
  ]
}
```

- `name`: 一意な表示名（ツール名のプレフィックスにも使う）
- `enabled`: 省略時は `true`。`false` のサーバーは接続せず、ツールも公開しない
- `transport`: 内部タグ `type` で `stdio`（`command`・`args`・`env`）または `http`（`url`・`headers`）を表す
  - `env` / `headers` は省略可（既定は空）。値は `settings.json` に平文で保存される
- 読み込み・保存時に正規化する:
  - `name` を trim し、空名は除外。大文字小文字を無視した重複名は先勝ちで2件目以降を除外
  - `command` / `url` を trim し、空ならそのサーバーを除外
  - `args` は各要素を trim し、空要素を除去
  - `env` / `headers` はキー・値を trim し、キーが空の項目を除去
  - 既存の `settings.json` に `mcp_servers` が無ければ空配列（`settings.rs` の `#[serde(default)]`）。`env` / `headers` も省略時は空
- 設定 UI の引数欄は空白区切りの簡易入力。空白を含む引数が必要な場合は `settings.json` の `args` に直接書く
- 設定 UI の環境変数・HTTP ヘッダー欄は1行に1項目（`KEY=VALUE` / `Name: Value`）。値に空白や `:` を含む場合は最初の区切り文字以降をそのまま値として扱う（前後の空白は trim）

## 設定 UI（「MCP」タブ）

設定フルページのタブ `settings-tab-mcp`（`src/ui/mcp_panel.rs`）:

- サーバー一覧（`dynamic`）: 登録順に `mcp-server-{index}` のカードを表示する（index は 0 始まり）
  - 名前、接続方式の要約（`stdio: command args...` / `Streamable HTTP: url`）、状態
    - オフ: 「オフ」
    - 接続中: 「接続中…」
    - 接続済み: 「接続済み（N ツール）」
    - 失敗: 「接続エラー: ...」（destructive 色）
    - 未接続: 「未接続」
  - オン/オフボタン `toggle-mcp-server-{index}`（`Check`/`X` と「オン」「オフ」）。オフで切断、オンで再接続
  - 削除ボタン `remove-mcp-server-{index}`（`Tabler::Trash`、accessibility label「削除」）。設定から削除して切断
  - 有効かつ接続済みなら検出ツール名と説明の一覧を表示する
  - サーバーが無いときは「MCP サーバーは登録されていません。」
- 追加フォーム（`dynamic` の外の静的ツリー）をタブの一番上に置き、その下に検索欄 `mcp-search-input`、さらに下にサーバー一覧を置く:
  - 名前 `mcp-name-input`
  - 接続方式の切替ボタン `mcp-transport-stdio`（`Terminal`、「stdio」）と `mcp-transport-http`（`World`、「Streamable HTTP」）。選択中は primary 背景＋primary_foreground
  - stdio 選択時: コマンド `mcp-command-input`、引数（空白区切り） `mcp-args-input`、環境変数 `mcp-env-input`（複数行、1行に1つ `KEY=VALUE`）
  - HTTP 選択時: URL `mcp-url-input`、HTTP ヘッダー `mcp-headers-input`（複数行、1行に1つ `Name: Value`）
  - 追加ボタン `add-mcp-server`（`Plus`、「追加」）。成功時はドラフトを空にして Stdio に戻し、設定を保存して接続を開始する
  - 空名・重複名・空コマンド/URL は `error` シグナルにエラーを設定して追加しない。環境変数・ヘッダーは `KEY=VALUE` / `Name: Value` 形式でない行・空のキー・不正なヘッダー名/値を `mcp::parse_env_lines` / `parse_header_lines` が行番号付きで拒否する
  - 設定フルページを開くたびにドラフトと検索欄は空へ戻る
- 検索欄 `mcp-search-input`（placeholder「MCP サーバーを検索…」）は、サーバー名・接続方式の要約（コマンド/引数/URL）・環境変数名・ヘッダー名・状態・ツール名/説明を大文字小文字を無視して部分一致絞り込みする。一致なしは「一致する MCP サーバーがありません」。カードの test_id（`mcp-server-{index}` など）の index は絞り込み後も元の登録位置を保つ
- カードには接続方式の要約に加え、設定がある場合は `環境変数: NAME, ...` / `ヘッダー: Name, ...` と**名前だけ**を表示する（値は表示しない）
- 既存サーバーの編集 UI は持たない（変更したい場合は削除して追加し直す）。エラー後の再試行はオフ→オン、または削除→追加で行う

## 接続管理（`src/agent/mcp.rs`）

NSH に依存しない。専用の tokio マルチスレッドランタイム（`OnceLock`）を持ち、`McpManager` が接続を管理する。

- `McpManager` は `Arc<Inner>` を共有するクローン可能なハンドル。`Inner` はサーバー名 → `Connection` のマップ（`Mutex`）と、UI へ状態変化を送る `tokio::sync::mpsc::UnboundedSender<McpEvent>` を持つ
- `Connection` は設定のフィンガープリント（`McpServerConfig` の JSON 文字列）、状態 `McpServerState { connection, tools }`、実行中の `RunningService` と `Peer` を保持する
- `sync_servers(&servers)` が現在の設定と接続を突き合わせる:
  - 無効・削除・設定変更（フィンガープリント不一致）の接続は取り除き、`cancellation_token().cancel()` して `waiting()` をランタイムに任せる。状態は `Disconnected` にしてイベント送信
  - 新たに有効になったサーバーは `Connecting` 状態をイベント送信し、ランタイムで接続を開始する
  - 接続処理: トランスポート作成 → `().serve(transport).await` → `peer().list_all_tools().await` → `Connected` とツール一覧を保存してイベント送信。失敗・起動エラー・30 秒タイムアウトは `Error(message)` を保存してイベント送信
  - stdio は `CommandWrap::with_new` のコマンドに `env` の各項目を `cmd.env(key, value)` で渡す（親プロセスの環境は継承）
  - HTTP は `StreamableHttpClientTransport::from_config` に `StreamableHttpClientTransportConfig::custom_headers` を渡し、`headers` をすべてのリクエストへ付与する。ヘッダー名/値は `http::HeaderName` / `HeaderValue` で検証し、不正なら接続エラーにする
  - 接続完了時に設定が変わっていたら（フィンガープリント不一致・削除済み）その接続を破棄する
- `call_tool(server, tool, arguments)` は同期 API（呼び出し側ワーカースレッドから使う）:
  - モックモードでなければ接続済みの `Peer` を複製して取り出す
  - 引数は JSON オブジェクト必須（`null` は `{}` 扱い）
  - `CallToolRequestParams::new(tool).with_arguments(map)` を作り、120 秒の `tokio::time::timeout` 付きで `peer.call_tool` を `block_on` する
- ツール結果の整形（`format_call_result`）:
  - `ContentBlock::Text` は本文
  - `Image` / `Audio` は `[画像: mime]` / `[音声: mime]` のプレースホルダ
  - `Resource` は text なら `[uri]\n本文`、blob は `[リソース: uri]`、`ResourceLink` は `[リソースリンク: uri]`
  - 内容が空なら `structured_content` の JSON、それも無ければ `(空の結果)`
  - `is_error == true` は先頭に `Error: ` を付け、全体を 20,000 文字で切り詰める（末尾 `\n…(省略)`）
- Controller は起動時にイベント受信タスクを `owner.run(|| spawn(async { ... }))` で開始し、`McpEvent::State` を受けて `mcp_status: Signal<BTreeMap<String, McpServerState>>` を更新する。起動時・設定変更時は `sync_mcp_servers()` を呼ぶ

### ヘッドレステストのモック

ヘッドレス（`data_dir() == None`）では `McpManager::new(..., mock = true)` になり、実プロセス起動・HTTP 接続を一切しない。

- 有効な設定サーバーは `sync_servers` で即座に `Connected` になり、決定論的なツール `echo`（引数 `{ "text": string }`、説明 `Echoes text back (headless mock MCP tool).`）を1件返す
- `call_tool("echo")` は `MCP echo from {server}: {text}` を返す
- `MockProvider` はユーザー発言に `MCP` が含まれると `mcp__mock__echo` を `{ "text": "hello mcp" }` で呼び出す。サーバー名は `mock` にする前提
- 無効化すると `Disconnected` イベントが送られる
- 実アプリ（`data_dir()` がある）は常に `mock = false` で、モック接続は行われない

## ツールとしての公開

`collect_tool_specs(servers, states)`（`src/agent/mcp.rs`）が、有効かつ `Connected` なサーバーのツールから `McpToolSpec` を組み立てる。

- 公開名: `mcp__<server>__<tool>`
  - 各要素は ASCII 英数字・`_`・`-` 以外を `_` に置換し、前後の `_` を除去。空になったら `server` / `tool` にフォールバック
  - 64 文字に切り詰める（プロバイダのツール名上限を想定）
  - 既に使われている名前なら末尾に `_2`, `_3`, ... を付け、64 文字以内に収める
  - サーバー設定順、ツール一覧の順で決定的に生成する
- 説明: 元の説明が空なら `MCP tool '<tool>' from server '<server>'.`、あれば `"<説明> (MCP server: <server>)"`
- パラメータ: MCP の `Tool::input_schema` をそのまま JSON Schema として使う
- `agent::tools::mcp_tool_specs` が組み込みツールと同じフラット配列（`name` / `description` / `parameters`）に変換し、`genai_provider::build_chat_request` が Action モードのときだけ組み込み 7 ツールの後ろに追加する。Chat モードでは MCP ツールも渡さない
- コンテキスト使用量の推定（`context::system_tokens_with_tools`）も Action モードでは MCP ツール定義を含める
- `Controller::active_provider` は `ProviderConfig::mcp_tools` に未追跡で取得したスペックを渡す（毎ターン、現在の接続状態から生成）

## 承認フロー（全ツール承認必須）

MCP ツールは外部サーバーが任意の副作用を持つ可能性があるため、**ToolAnnotations の `readOnlyHint` を含め、すべての MCP ツール呼び出しを `ChangeProposal` として承認フローに通す**。読み取り専用扱いで自動実行する MCP ツールは無い。

1. `Controller::handle_tool_calls` は `mcp__` で始まるツール呼び出しについて、現在の `mcp_tool_specs_untracked()` から一致するスペックを探す。見つからなければ（切断・オフ・削除済みなど）`Error: 利用できない MCP ツールです: <name>` をツール結果としてモデルに返す
2. 見つかった場合 `ChangeProposal { kind: ProposalKind::McpCall { server, tool, arguments }, status: Pending }` を作る
3. レビューペインは提案タイトル `MCP: <server>/<tool>`、注記「外部ツール実行の承認」、サーバー名・ツール名・整形済み引数 JSON（4,000 文字で切り詰め）を表示し、承認ボタンは「承認して実行」、拒否ボタンは「拒否」
4. 承認ポリシー（`Manual` / `Auto` / `FullAccess`）はファイル・コマンド提案と同じように適用される。`Auto` の判定プロンプト（`approval::judge_prompt`）には `Tool: MCP tool call`、サーバー名、ツール名、引数 JSON（3,000 文字で切り詰め）を含める
5. `resolve_proposal` の `McpCall` 分岐:
   - 拒否: 実行せず `ProposalStatus::Rejected`、ツール結果 `Rejected by the user. The MCP tool was not run.`
   - 承認: `ProposalStatus::Running` にして保存し、`std::thread` で `McpManager::call_tool` を実行、`oneshot` で結果を受ける
   - 成功: `ProposalStatus::Applied`、ツール結果 `MCP tool finished (<tool>):\n<結果>`
   - 失敗（接続エラー・プロトコルエラー・タイムアウト・ツール自身が返した `is_error`）: `ProposalStatus::Failed(error)`、ツール結果 `MCP tool failed: <error>`
   - 結果はアクティブなセッションなら `conversation` に `ProviderMessage::Tool` として追加して `maybe_continue_turn()`、別セッションへ切り替わっていたら `apply_stored_command_result` で保存先のセッションに反映する（コマンド実行と同じ扱い）
6. `停止` は `Pending` の MCP 提案を `Rejected` にし、未実行の結果 `Cancelled by the user before approval. The MCP tool was not run.` をモデルに返す。`Running` の MCP 呼び出しは完了を待つ（`busy` 維持）
7. 会話のツール結果カードは `MCP tool finished` で始まる結果を成功アイコン、それ以外を失敗アイコンに対応させ、既定では「ツール結果（成功）」/「ツール結果（失敗）」の折りたたみ行として表示する。展開すると `MCP tool finished (...): ...` などの結果本文（4,000 文字上限）を表示する。決定済み提案の履歴一覧はレビューペインに表示しない

## 制限

- MCP の resources / prompts / sampling / roots / elicitation / OAuth は未対応
- ツール一覧は接続時に1回だけ取得し、`tools/list_changed` 通知による再取得は未実装（再接続で更新）
- 接続エラー後の自動リトライは無い（オフ→オン、または削除→追加で再接続）
- 複数サーバー間で公開名が衝突した場合は `_2` などの接尾辞で回避するが、モデルに見える名前は接続状態・ツール順に依存する
- stdio サーバーの stderr は継承される（プロセス終了・キャンセル時の後始末は `TokioChildProcess` と `RunningService` のキャンセルに任せる）
