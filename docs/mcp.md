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

- **stdio**: `transport-child-process` の `TokioChildProcess` でローカルコマンドを子プロセスとして起動し、stdin/stdout で JSON-RPC を話す。Windows では `src/core/shell.rs` 経由で `pwsh.exe` → `powershell.exe` → `cmd.exe` の順にシェルを試し（spawn 失敗時のみ次へフォールバック）、`npx` などの `.cmd` ラッパーも解決できる。シェルは process-wrap の `CreationFlags(CREATE_NO_WINDOW)` ラッパー付きで起動し、`npx` が内部で使う `cmd.exe` などのコンソールウィンドウは表示しない。非 Windows はコマンドを直接起動する
- **Streamable HTTP**: `transport-streamable-http-client-reqwest` + `reqwest`（rustls）の `StreamableHttpClientTransport::from_uri` で HTTP エンドポイントへ接続する
- `server` / `macros` は使わない（クライアント専用）
- 接続は `rmcp::ServiceExt::serve`（クライアントハンドラは `()`）で初期化し、`Peer::list_all_tools` でツール一覧を取得、`Peer::call_tool` で実行する
- MCP の resources / prompts / sampling / elicitation / OAuth は未対応（ツールのみ）

## 設定（`settings.json` の `mcp_servers`）

`AppSettings::mcp_servers: Vec<McpServerConfig>`（`src/core/settings.rs`）として保存する。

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
- `for`（任意）: 内部的な用途タグ（Rust 側は `McpServerConfig::purpose`、JSON は `#[serde(rename = "for")]`）。テンプレートから追加したサーバーは用途に応じて `"for": "search"`（検索 MCP テンプレート）または `"for": "browseruse"`（ブラウザ操作 MCP テンプレート）を保存する。通常のカスタム追加では省略。編集モーダルで設定を変更しても元の `for` は維持される
- `transport`: 内部タグ `type` で `stdio`（`command`・`args`・`env`）または `http`（`url`・`headers`）を表す
  - `env` / `headers` は省略可（既定は空）。値は `settings.json` に平文で保存される
- 読み込み・保存時に正規化する:
  - `name` を trim し、空名は除外。大文字小文字を無視した重複名は先勝ちで2件目以降を除外
  - `for` は trim して小文字化し、空なら `None`（JSON では省略）
  - `command` / `url` を trim し、空ならそのサーバーを除外
  - `args` は各要素を trim し、空要素を除去
  - `env` / `headers` はキー・値を trim し、キーが空の項目を除去
  - 既存の `settings.json` に `mcp_servers` が無ければ空配列（`settings.rs` の `#[serde(default)]`）。`env` / `headers` も省略時は空、`for` は省略時 `None`
- 設定 UI の引数欄は空白区切りの簡易入力。空白を含む引数が必要な場合は `settings.json` の `args` に直接書く
- 設定 UI の環境変数・HTTP ヘッダー欄は1行に1項目（`KEY=VALUE` / `Name: Value`）。値に空白や `:` を含む場合は最初の区切り文字以降をそのまま値として扱う（前後の空白は trim）

## 設定 UI（「MCP」タブ）

設定フルページのタブ `settings-tab-mcp`（`src/ui/settings/mcp/mod.rs`）:

- サーバー表示（`mcp_server_list`、`dynamic`）は3つのカテゴリに分けて表示する:
  - 一番上に **検索プロバイダー** カテゴリ `mcp-search-providers`（`Search` 見出し「検索プロバイダー」）
    - `for: "search"` を持つサーバー（検索 MCP テンプレートから追加したもの）と、`for` が無い旧設定で検索テンプレートのエンドポイント/コマンド構成（`McpTemplate::matches_transport`）に一致するサーバーを `mcp::purpose_of` が `McpPurpose::Search` と判定する
    - 1件も無ければ「登録済みの検索プロバイダーはありません。」を表示
  - その下に **ブラウザ操作** カテゴリ `mcp-browser-providers`（`Browser` 見出し「ブラウザ操作」）
    - `for: "browseruse"` を持つサーバー（ブラウザ操作 MCP テンプレートから追加したもの）と、`for` が無い旧設定でブラウザテンプレートのコマンド構成に一致するサーバーを `mcp::purpose_of` が `McpPurpose::BrowserUse` と判定する
    - 1件も無ければ「登録済みのブラウザ操作プロバイダーはありません。」を表示
  - その下に **MCP一覧** カテゴリ `mcp-mcp-list`（`PlugConnected` 見出し「MCP一覧」）
    - どちらの用途タグにも当てはまらないサーバー（通常のカスタム追加や未知の `for` タグ）を表示
    - 1件も無ければ「登録済みの MCP サーバーはありません。」を表示
  - どのカテゴリも `mcp-server-{index}` の index は登録順の元の位置（0 始まり）を保ち、検索欄の絞り込みも適用する。一致が0件なら全体に「一致する MCP サーバーがありません」を表示
  - 全サーバーが無いときは従来どおり「MCP サーバーは登録されていません。」だけを表示
  - 各カードの内容:
    - 名前、接続方式の要約（`stdio: command args...` / `Streamable HTTP: url`）、状態
      - オフ: 「オフ」
      - 接続中: 「接続中…」
      - 接続済み: 「接続済み（N ツール）」
      - 失敗: 「接続エラー: ...」（destructive 色）
      - 未接続: 「未接続」
  - オン/オフボタン `toggle-mcp-server-{index}`（`Check`/`X` と「オン」「オフ」）。オフで切断、オンで再接続
  - 編集ボタン `edit-mcp-server-{index}`（`Pencil`、accessibility label「編集」）→ 編集モーダル
  - 削除ボタン `remove-mcp-server-{index}`（`Tabler::Trash`、accessibility label「削除」）。設定から削除して切断
  - 有効かつ接続済みなら検出ツール名と説明の一覧を表示する
- テンプレートのカードは用途ごとに2つある（どちらも `dynamic` の外の静的ツリー）: **検索 MCP を追加** `mcp-search-templates` と **ブラウザ操作 MCP を追加** `mcp-browser-templates` を縦に並べ、その下に通常の追加フォーム `mcp-add-server-form`（「サーバーを追加」）を**別のカード**として置く。さらに下に検索欄 `mcp-search-input`、一番下にサーバー一覧を置く:
  - 各テンプレート部分は `nsh_base` の `Accordion` / `AccordionItem` / `AccordionHeader` / `AccordionTrigger` / `AccordionPanel` を使った**アコーディオン**。ヘッダーボタンは検索側 `mcp-search-templates-toggle`（`Search` アイコン・「検索 MCP を追加」）、ブラウザ側 `mcp-browser-templates-toggle`（`Browser` アイコン・「ブラウザ操作 MCP を追加」）で、状態に応じた `ChevronDown` / `ChevronUp`（`dynamic`）を置く。開閉状態は `Controller::mcp_templates_expanded: Signal<BTreeSet<String>>`（キーは用途タグ `"search"` / `"browseruse"`）を `value` と `on_change` で制御し、2つは独立して同時に開ける。初期状態は折りたたみ（設定フルページを開くたびに `open_settings` で空に戻る）。展開時だけ説明文とテンプレートボタン（検索: `mcp-template-tavily` / `mcp-template-exa` / `mcp-template-brave` / `mcp-template-perplexity`、ブラウザ: `mcp-template-playwright` / `mcp-template-chrome-devtools` / `mcp-template-firefox`）を `AccordionPanel` 内に**縦並び**（幅いっぱい）で表示する（後述）。
  - `mcp-add-server-form` の内容は通常のカスタム追加と同じ:
  - 名前 `mcp-name-input`
  - 接続方式の切替ボタン `mcp-transport-stdio`（`Terminal`、「stdio」）と `mcp-transport-http`（`World`、「Streamable HTTP」）。選択中は primary 背景＋primary_foreground。手動で押すとテンプレート選択は解除される
  - stdio 選択時: コマンド `mcp-command-input`、引数（空白区切り） `mcp-args-input`、環境変数 `mcp-env-input`（複数行、1行に1つ `KEY=VALUE`）
  - HTTP 選択時: URL `mcp-url-input`、HTTP ヘッダー `mcp-headers-input`（複数行、1行に1つ `Name: Value`）
  - ボタン行は右寄せで、左に「クリア」ボタン `clear-mcp-draft`（`Eraser`）、右に追加ボタン `add-mcp-server`（`Plus`、「追加」）。クリアは `Controller::clear_mcp_draft` を呼び、名前・接続方式（Stdio に戻す）・コマンド・引数・環境変数・URL・HTTP ヘッダー・テンプレート選択・エラーをすべて空にする（検索欄や登録済みサーバーには触れない）
  - 追加ボタンは成功時はドラフト・テンプレート選択・エラーを空にして Stdio に戻し、設定を保存して接続を開始する。テンプレートを読み込んで追加した場合は `purpose = Some("search")`（JSON の `"for": "search"`）または `purpose = Some("browseruse")`（JSON の `"for": "browseruse"`）を付け、通常のカスタム追加では `purpose = None`
  - 空名・重複名・空コマンド/URL は `error` シグナルにエラーを設定して追加しない。環境変数・ヘッダーは `KEY=VALUE` / `Name: Value` 形式でない行・空のキー・不正なヘッダー名/値を `mcp::parse_env_lines` / `parse_header_lines` が行番号付きで拒否する
  - エラーは追加ボタンの上に `mcp-error`（「エラー: ...」、destructive 色）として表示する
  - 設定フルページを開くたびにドラフト・テンプレート選択・検索欄は空へ戻る
- 検索欄 `mcp-search-input`（placeholder「MCP サーバーを検索…」）は、サーバー名・接続方式の要約（コマンド/引数/URL）・環境変数名・ヘッダー名・状態・ツール名/説明を大文字小文字を無視して部分一致絞り込みする。一致なしは「一致する MCP サーバーがありません」。カードの test_id（`mcp-server-{index}` など）の index は絞り込み後も元の登録位置を保つ
- カードには接続方式の要約に加え、設定がある場合は `環境変数: NAME, ...` / `ヘッダー: Name, ...` と**名前だけ**を表示する（値は表示しない）
- 各カードの編集ボタン `edit-mcp-server-{index}`（`Tabler::Pencil`、accessibility label「編集」）で編集モーダル `edit-mcp-server-dialog` を開く（後述）。エラー後の再試行はオフ→オン、または編集・削除→追加で行う

### 編集モーダル

追加フォームとは別のモーダルとして、各サーバーカードの `edit-mcp-server-{index}` から `src/ui/settings/mcp/mod.rs` の `edit_mcp_dialog` を開く（`shell()` 直下の子、`modal_frame("MCP サーバーを編集", ...)`）。

- 開くと `edit_mcp_target` に元のサーバー名を保存し、各ドラフトシグナル（`edit_mcp_name` / `edit_mcp_transport` / `edit_mcp_command` / `edit_mcp_args` / `edit_mcp_env` / `edit_mcp_url` / `edit_mcp_headers`）へ既存値を読み込む。編集モーダルの test_id は:
  - ルート `edit-mcp-server-dialog`、ヘッダーの閉じる `close-edit-mcp-server`（`X`）
  - 名前 `mcp-edit-name-input`
  - 接続方式 `mcp-edit-transport-stdio`（`Terminal`、「stdio」）/ `mcp-edit-transport-http`（`World`、「Streamable HTTP」）
  - stdio: コマンド `mcp-edit-command-input`、引数 `mcp-edit-args-input`、環境変数 `mcp-edit-env-input`（複数行、`KEY=VALUE`）
  - HTTP: URL `mcp-edit-url-input`、ヘッダー `mcp-edit-headers-input`（複数行、`Name: Value`）
  - エラー `mcp-edit-error`（「エラー: ...」、destructive 色）
  - フッター: キャンセル `cancel-edit-mcp-server`（`X`）、更新 `save-edit-mcp-server`（`Check`、primary 背景）
- `cancel-edit-mcp-server` / `close-edit-mcp-server` は `Controller::close_edit_mcp_server` で `edit_mcp_target` とエラーを空にして閉じるだけ（変更は破棄）
- `save-edit-mcp-server` は `Controller::save_edit_mcp_server` を呼ぶ:
  - 名前を trim し、空なら「MCP サーバー名を入力してください。」、自分自身を除く既存サーバーと大文字小文字を無視して重複すれば「同じ名前の MCP サーバーが既にあります: {name}」を `mcp-edit-error` に表示して閉じない
  - 接続方式に応じて `build_mcp_transport` でコマンド/引数/環境変数または URL/ヘッダーを解析・検証し、`mcp::validate_search_template_requirements` も適用する（Tavily / Perplexity の Bearer トークン、Brave Search API の `BRAVE_API_KEY` 必須）
  - `mcp_servers` の該当インデックスをその場で更新し、元の `enabled`・`purpose`（`for`）・登録順を維持する。名前変更・内容変更は `sync_mcp_servers` のフィンガープリント不一致で再接続される
  - 成功時はモーダルを閉じて `settings.json` を保存し、`sync_mcp_servers` を呼ぶ
- 編集でテンプレート対応の名前/URL/コマンド構成へ変えると登録済み判定が再計算されて該当テンプレートが無効になり、外すと再び選択可能になる。テンプレートから追加したサーバーは編集で構成を外しても `for: "search"` が残るため「検索プロバイダー」カテゴリに残る
- モーダル表示中は `open_settings` / `close_settings` でも編集状態とエラーをクリアする

### MCP テンプレート（検索 / ブラウザ操作）

用途別の MCP サーバーは、通常の追加フォームとは別のカードのテンプレートボタンから設定を読み込める（`src/agent/mcp/templates.rs` の `McpPurpose` と `McpTemplate`）。検索側は `mcp-search-templates`、ブラウザ操作側は `mcp-browser-templates` に分かれ、それぞれ `McpPurpose::templates()` の順にボタンが並ぶ。ボタンは名前と必須認証の目安（または「登録済み」）を表示し、選択中は primary 背景＋primary_foreground になる。押すと下の `mcp-add-server-form` に名前・接続方式・URL/コマンド・引数・認証欄の雛形を入れ、不要な側のドラフトはクリアする。テンプレート選択中に追加成功すると、検索テンプレートは `for: "search"`、ブラウザテンプレートは `for: "browseruse"` が付く（接続方式ボタンを手動で押す・クリア・追加成功・設定ページ再オープンでテンプレート選択は解除される）。

- **登録済みテンプレートは選択不可**: `McpTemplate::matches` が名前（大文字小文字無視でテンプレート名と一致）または同じエンドポイント/コマンドパッケージ（Tavily / Exa / Perplexity は URL、Brave はコマンド `npx` かつ引数に `@brave/brave-search-mcp-server`、Playwright は `@playwright/mcp`、Chrome Devtools は `chrome-devtools-mcp`、Firefox は `@mozilla/firefox-mcp`。バージョン付きの `@latest` なども一致する）を持つサーバーを登録済みとみなす（`is_registered`、`enabled` が false でも対象）。1件でも一致すればボタンを `disabled` にし、2行目の表示を「登録済み」、背景を muted にする。`Controller::apply_mcp_template` も登録済みなら無視する。登録済みサーバーを削除すると再び選択できるようになる

| テンプレート | ボタン test_id | 接続方式 | 読み込む内容 | 必須認証 |
|---|---|---|---|---|
| Tavily | `mcp-template-tavily` | HTTP | 名前 `Tavily`、URL `https://mcp.tavily.com/mcp/`、ヘッダー `Authorization: Bearer ` | Bearer トークン |
| Exa | `mcp-template-exa` | HTTP | 名前 `Exa`、URL `https://mcp.exa.ai/mcp`、ヘッダーなし | 不要 |
| Brave Search API | `mcp-template-brave` | stdio | 名前 `Brave Search API`、コマンド `npx`、引数 `-y @brave/brave-search-mcp-server --transport stdio`、環境変数 `BRAVE_API_KEY=` | 環境変数 `BRAVE_API_KEY` |
| Perplexity | `mcp-template-perplexity` | HTTP | 名前 `Perplexity`、URL `https://api.perplexity.ai/mcp`、ヘッダー `Authorization: Bearer ` | Bearer トークン |
| Playwright | `mcp-template-playwright` | stdio | 名前 `Playwright`、コマンド `npx`、引数 `@playwright/mcp@latest --headless`、環境変数なし | 不要 |
| Chrome Devtools | `mcp-template-chrome-devtools` | stdio | 名前 `Chrome Devtools`、コマンド `npx`、引数 `-y chrome-devtools-mcp@latest --no-usage-statistics`、環境変数なし | 不要 |
| Firefox MCP | `mcp-template-firefox` | stdio | 名前 `Firefox MCP`、コマンド `npx`、引数 `-y @mozilla/firefox-mcp@latest --headless --viewport 1280x720`、環境変数なし | 不要 |

- 必須認証は `mcp::validate_search_template_requirements` が追加時に検証する（テンプレートから読み込んだ場合に限らず、同じエンドポイント/パッケージの手動設定にも適用）:
  - Tavily / Perplexity（URL が末尾 `/` の有無を除いて `https://mcp.tavily.com/mcp/` / `https://api.perplexity.ai/mcp` と一致。エラー文には各プロバイダー名が入る）: `Authorization` ヘッダー（名前は大文字小文字不問）の値が `Bearer <空でないトークン>`（スキームは大文字小文字不問）であること。無ければエラー
  - Exa: 認証不要（検証なし）
  - Brave Search API（コマンド `npx` かつ引数に `@brave/brave-search-mcp-server`）: 環境変数 `BRAVE_API_KEY` が空でないこと。無ければエラー
  - ブラウザ操作テンプレート（Playwright / Chrome Devtools / Firefox MCP）: 認証不要（検証なし）
- トークン/キーはテンプレート読み込み後に `mcp-headers-input` の `Bearer ` の後ろ、または `mcp-env-input` の `=` の後ろへ追加入力する。不足したまま `add-mcp-server` を押すと `mcp-error` に行番号なしの日本語エラーを表示し、サーバーは追加しない。`clear-mcp-draft` を押すと入力途中の HTTP / stdio のフィールド・エラー・テンプレート選択がすべて初期状態に戻り、未登録のテンプレートを再選択できる
- テンプレートは検索 MCP 用の4種類とブラウザ操作用の3種類のみで、それ以外の MCP は通常の `mcp-add-server-form` から手動で追加する

## 接続管理（`src/agent/mcp/mod.rs`）

NSH に依存しない。専用の tokio マルチスレッドランタイム（`OnceLock`）を持ち、`McpManager` が接続を管理する。

- `McpManager` は `Arc<Inner>` を共有するクローン可能なハンドル。`Inner` はサーバー名 → `Connection` のマップ（`Mutex`）と、UI へ状態変化を送る `tokio::sync::mpsc::UnboundedSender<McpEvent>` を持つ
- `Connection` は設定のフィンガープリント（`McpServerConfig` の JSON 文字列）、状態 `McpServerState { connection, tools }`、実行中の `RunningService` と `Peer` を保持する
- `sync_servers(&servers)` が現在の設定と接続を突き合わせる:
  - 無効・削除・設定変更（フィンガープリント不一致）の接続は取り除き、`cancellation_token().cancel()` して `waiting()` をランタイムに任せる。状態は `Disconnected` にしてイベント送信
  - 新たに有効になったサーバーは `Connecting` 状態をイベント送信し、ランタイムで接続を開始する
  - 接続処理: トランスポート作成 → `().serve(transport).await` → `peer().list_all_tools().await` → `Connected` とツール一覧を保存してイベント送信。失敗・起動エラー・30 秒タイムアウトは `Error(message)` を保存してイベント送信
  - stdio は非 Windows では `CommandWrap::with_new` のコマンドに `env` の各項目を `cmd.env(key, value)` で渡す（親プロセスの環境は継承）。Windows では `src/core/shell.rs` の `program_invocations` が `pwsh.exe` → `powershell.exe` → `cmd.exe` の順に起動コマンドを組み立て（PowerShell は `& 'program' 'arg' ...`、cmd は `/D /S /C` + 引用済みコマンドライン）、`TokioChildProcess::new` の spawn に失敗した候補だけスキップして次のシェルを試す。トランスポートは `CommandWrap::from(tokio_command)` に `CreationFlags(CREATE_NO_WINDOW)` を `wrap` してから渡す（JobObject と併用しても `npx` 内部の `cmd.exe` のコンソールウィンドウを表示しない）。`env` は各シェルプロセスに設定され子へ継承される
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

`collect_tool_specs(servers, states)`（`src/agent/mcp/mod.rs`）が、有効かつ `Connected` なサーバーのツールから `McpToolSpec` を組み立てる。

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

1. `Controller::handle_tool_calls` は `mcp__` で始まるツール呼び出しについて、現在の `mcp_tool_specs_untracked()` から一致するスペックを探す。見つからなければ（切断・オフ・削除済みなど）`Error: 利用できない MCP ツールです: <name>` をツール結果としてモデルに返す。提案には作成時のサーバー設定の fingerprint を保存し、承認時にサーバー設定が変わっていたら別サーバーへ送らず失敗させる
2. 見つかった場合 `ChangeProposal { kind: ProposalKind::McpCall { server, tool, arguments, server_fingerprint }, status: Pending }` を作る。`server_fingerprint` は提案作成時点の MCP サーバー設定（URL・コマンド・引数・環境変数・ヘッダーを含む）の FNV-1a ハッシュ（16 桁の hex）で、秘密情報そのものは保存しない
3. レビューペインは提案タイトル `MCP: <server>/<tool>`、注記「外部ツール実行の承認」、サーバー名・ツール名・整形済み引数 JSON（4,000 文字で切り詰め）を表示し、承認ボタンは「承認して実行」、拒否ボタンは「拒否」
4. 承認ポリシー（`Manual` / `Auto` / `FullAccess`）はファイル・コマンド提案と同じように適用される。`Auto` の判定プロンプト（`approval::judge_prompt`）には `Tool: MCP tool call`、サーバー名、ツール名、引数 JSON（3,000 文字で切り詰め）を含める
5. `resolve_proposal` の `McpCall` 分岐:
   - 拒否: 実行せず `ProposalStatus::Rejected`、ツール結果 `Rejected by the user. The MCP tool was not run.`
   - 承認: 現在の MCP サーバー設定の fingerprint を再計算し、提案作成時の `server_fingerprint` と一致しなければ実行せず `ProposalStatus::Failed("MCP サーバーの設定が提案の作成後に変更されました。再度依頼してください。")` と `MCP tool failed: ...` を返す。一致すれば `ProposalStatus::Running` にして保存し、`std::thread` で `McpManager::call_tool` を実行、`oneshot` で結果を受ける
   - 成功: `ProposalStatus::Applied`、ツール結果 `MCP tool finished (<tool>):\n<結果>`
   - 失敗（接続エラー・プロトコルエラー・タイムアウト・ツール自身が返した `is_error`）: `ProposalStatus::Failed(error)`、ツール結果 `MCP tool failed: <error>`
   - 結果はアクティブなセッションなら `conversation` に `ProviderMessage::Tool` として追加して `maybe_continue_turn()`、別セッションへ切り替わっていたら `apply_stored_command_result` で保存先のセッションに反映する（コマンド実行と同じ扱い）
6. `停止` は `Pending` の MCP 提案を `Rejected` にし、未実行の結果 `Cancelled by the user before approval. The MCP tool was not run.` をモデルに返す。`Running` の MCP 呼び出しは完了を待つ（`busy` 維持）
7. 会話のツール結果は、直前のツール呼び出しとまとめて1つの折りたたみアコーディオン（`toggle-tool-calls-{index}`）に格納する。`MCP tool finished` で始まる結果を成功アイコン、それ以外を失敗アイコンに対応させ、展開すると呼び出し引数と `MCP tool finished (...): ...` などの結果本文（4,000 文字上限）を表示する。決定済み提案の履歴一覧はレビューペインに表示しない

## 制限

- MCP の resources / prompts / sampling / roots / elicitation / OAuth は未対応
- MCP テンプレートは検索用4種類（Tavily / Exa / Brave Search API / Perplexity）とブラウザ操作用3種類（Playwright / Chrome Devtools / Firefox MCP）の固定で、カスタムテンプレートの保存は無い。必須認証の検証は追加・編集時のみで、`settings.json` を直接編集した場合は適用されない。登録済み判定は `mcp_servers` から再計算されるため、編集でテンプレート名/エンドポイント/コマンドパッケージを外すかサーバーを削除すると再び選べる
- ツール一覧は接続時に1回だけ取得し、`tools/list_changed` 通知による再取得は未実装（再接続で更新）
- 接続エラー後の自動リトライは無い（オフ→オン、または削除→追加で再接続）
- 複数サーバー間で公開名が衝突した場合は `_2` などの接尾辞で回避するが、モデルに見える名前は接続状態・ツール順に依存する
- stdio サーバーの stderr は継承される（プロセス終了・キャンセル時の後始末は `TokioChildProcess` と `RunningService` のキャンセルに任せる）



