# アーキテクチャ

## ディレクトリ構成

```
src/
  lib.rs                # NSH エントリのみ（App コンポーネントと native_module 登録）
  main.rs               # ネイティブバックエンドで直接起動するバイナリ
  ui/
    mod.rs              # shell（設定フルページ / ワークスペースレイアウトの切替、削除確認ダイアログ）と main_pane
    controller.rs       # Controller（シグナル状態、セッション/プロバイダ/ツール/承認フロー）
    controller/helpers.rs # Controller の純粋関数（スラッシュコマンド候補、メンション候補、通知プレビュー、コンテキスト上限解決、コマンド結果整形、MCP フォーム変換）
    sidebar.rs          # サイドバー（ワークスペース入力、セッション一覧、エラー表示、下部に固定した設定ボタン）
    settings_dialog.rs  # 設定フルページ（全般・プロバイダー・MCP・システムプロンプト・スキル・情報タブ、nsh_base の Tabs、スクロール内容）
    providers_panel.rs  # 設定「プロバイダー」タブ（genai と独自プロバイダーの内側タブ、genai 一覧、独自プロバイダーのテンプレート・追加フォーム・一覧・モデル一覧）
    mcp_panel.rs        # 設定「MCP」タブ（MCP サーバー一覧・接続状態・ツール一覧、追加フォーム）
    chat.rs             # チャット欄（スレッド、メッセージ描画、コンポーザーとモデル選択・Action/Chat 切替、送信/停止の切替）
    chat/composer.rs    # コンポーザー部品（メンション/スラッシュ候補パネル、ファイル添付、モード・承認ポリシー・モデル選択）
    chat/export.rs      # 会話エクスポートのボタンとモーダル
    review.rs           # レビューペイン（DiffView / コマンド / MCP 提案、承認・拒否、`ask_user` の質問パネル、コンテキスト使用量フッター）
    widgets.rs          # 共通ヘルパー（icon_label, label, field_caption, tool_icon, truncate, modal_frame 等。modal_frame はセッション削除確認用）
  agent/
    mod.rs              # プロバイダ非依存の型・AgentMode・ToolScope・ApprovalPolicy・AgentProvider trait・ProviderConfig・CompletionTarget/CustomEndpoint（NSH 非依存）
    genai_provider.rs   # genai crate 連携（AdapterKind キー変換、AuthResolver による API キー上書き、モデル一覧、GenaiProvider のチャットストリーミング、補助モデル用 complete_text、独自プロバイダー用の OpenAI エンドポイントクライアント。NSH 非依存）
    complete.rs         # 補助モデル用のワンショット Chat モード呼び出しラッパー（genai_provider::complete_text、NSH 非依存）
    tools.rs            # システムプロンプト連結とフラットなツール定義（組み込み9ツール + MCP ツール変換）、読み取り専用ツールの実行（`run_read_only_tool` / `is_read_only_tool`、NSH 非依存）
    mcp.rs              # rmcp client による MCP 接続管理（stdio / Streamable HTTP）、ツール一覧・名前空間付き公開名・呼び出し結果整形（NSH 非依存）
    mock.rs             # 決定論的 MockProvider（ヘッドレス E2E 専用。実アプリの UI には表示しない）
  storage.rs            # 半永続保存ディレクトリ `~/.fhrk78-harness` の解決（main.rs 用、NSH 非依存）
  settings.rs           # AppSettings / ModelChoice / SendKey / ThemeMode / auto_compact / provider_api_keys / provider_enabled / disabled_skills / mcp_servers（McpServerConfig・McpTransport）/ custom_providers（独自プロバイダーとモデルメタデータ）と settings.json の保存・復元（NSH 非依存）
  custom_provider.rs    # 独自 OpenAI 互換プロバイダーの設定・正規化、テンプレート定義（クラウド/ゲートウェイ/ローカル）、/models からの最大コンテキストと料金メタデータ取得・解析・表示整形（CustomProviderConfig / ModelMetadata / NSH 非依存）
  shell.rs              # Windows のシェル選択（pwsh.exe > powershell.exe > cmd.exe、spawn 失敗時のみフォールバック）と run_command / MCP stdio の起動コマンド組み立て（NSH 非依存）
  compact.rs            # コンテキスト圧縮（古い会話の要約、直近メッセージの保持、要約プロンプト、NSH 非依存）
  export.rs             # 会話の Markdown エクスポート（時系列のトランスクリプト、添付・ツール呼び出しのフェンス、タイトルからの安全なファイル名と既定保存先、NSH 非依存）
  title.rs              # セッションタイトル生成用ミニモデルの呼び出し（Chat モード・ツールなし）とタイトルの整形（NSH 非依存）
  approval.rs           # 自動判断用のリスク判定プロンプト・リスクレベル解析・判定モデル呼び出し（Chat モード・ツールなし、NSH 非依存）
  context.rs            # コンテキスト使用量の文字数ベース概算（トークン推定・モデルの最大コンテキスト基準の割合・自動圧縮しきい値、NSH 非依存）
  mentions.rs           # チャット入力欄の `@` メンション（`@/path` ワークスペースファイル・`@skill-name` スキルの解析、入力末尾の `@` トークン検出）とファイルピッカー添付の UTF-8 読み込み・ラベル付け・20,000 文字切り詰め（NSH 非依存）
  skills.rs             # ~/.agents/skills とワークスペースの .agents/skills の探索・frontmatter 解析・カタログ生成・read_skill 用の読み込み（NSH 非依存）
  subagent.rs           # `subagent` ツールの読み取り専用サブエージェント（バックグラウンド実行・状態/結果/キャンセル管理・SubagentManager、NSH 非依存）
  system_prompt.rs      # 基本セグメント（オン/オフ可）+ タイトル・内容付きユーザーセグメント + AGENTS.md + スキルカタログの連結、system_prompt.json の保存（NSH 非依存）
  workspace.rs          # パス検証、読み書き、正規表現検索（search_files の単一/複数ファイル検索）、ChangeProposal、適用・競合検出、コマンド実行（NSH 非依存）
  session.rs            # セッションの保存・復元（sessions/index.json + sessions/<id>.json、旧 session.json 移行、待機中の `ask_user` 質問 `PendingQuestion` の保存・復元、NSH 非依存）
tests/                  # ヘッドレス E2E テスト（nsh test、`*.test.tsx` と共有の `helpers.ts`）
docs/                   # このドキュメント群
AGENTS.md               # エージェント向けの入口（読むべき docs の案内）
```

## 依存の向きと可視性

- `agent/`・`approval.rs`・`compact.rs`・`context.rs`・`custom_provider.rs`・`export.rs`・`mentions.rs`・`settings.rs`・`shell.rs`・`title.rs`・`skills.rs`・`subagent.rs`・`system_prompt.rs`・`storage.rs`・`workspace.rs`・`session.rs` は NSH UI に依存させない（`cargo test` で検証するため）。`agent/genai_provider.rs` は genai crate に、`agent/mcp.rs` は rmcp crate に、`custom_provider.rs` は reqwest crate に依存するが NSH には依存しない
- `ui/controller.rs` は状態とアクションだけを持ち、NSH のウィジェット（`button` / `input` / `diff_view` など）は描画しない。各 view モジュールは `Controller` のシグナルを読み、`pub(super)` のアクションメソッドを呼ぶ。`ui/mod.rs` の `shell` は `show_settings` が true の間、ワークスペース（サイドバー + チャット + レビュー）の代わりに設定フルページ（`settings_dialog::settings_page`）を `dynamic` で表示し、閉じると元のワークスペース表示へ戻る。設定ページのタブは `nsh_base` の `Tabs` / `Tab`（`tabs()` / `tab()`）を使い、`Tab` の `selected` と `on_press` を `Controller::settings_tab` に接続する
- `Controller` のフィールドと UI から使うメソッドは `pub(super)`（`ui` サブツリー内で共有）、`Controller::new` と `ui::shell` は `pub(crate)`（`lib.rs` から利用）
- UI（`src/ui/`）は `Controller` 経由で状態を更新し、プロバイダ固有の実装（genai の型）をビューに持ち込まない（プロバイダー一覧のラベルや環境変数名は `agent::genai_provider` のヘルパー経由）
- 組み込みプロバイダーは genai の `AdapterKind` をそのまま使う。アプリ独自の `ProviderProfile` / プリセット / 旧 `providers.json` は廃止し、組み込み設定は `settings.json` の `provider_api_keys`（上書きキー）と `provider_enabled`（明示的なオン/オフ）を持つ。既定の有効判定は「上書きキーがある → 有効」「環境変数がある → 有効」「それ以外は無効（ヘッドレステストは環境変数を無視）」で、オフのプロバイダーは選択肢・補助モデル・送信から除外する。`Controller` の `toggle_provider` / `set_provider_api_key` / `refresh_provider_models` / `select_provider_model` が状態を更新し、genai による送信・モデル取得・補助モデル呼び出しは `agent/genai_provider.rs` に集約する。別のバックエンドを足す場合は `AgentProvider` trait を実装し、`Controller::active_provider` に追加する
- 独自プロバイダーは `settings.json` の `custom_providers` に `CustomProviderConfig { id, name, base_url, api_key, enabled, models, models_fetched_at }` として保存し、`custom:<id>` をセッション/ミニモデルのプロバイダキーに使う。`Controller` は `provider_tab: Signal<ProviderTab>`（`Genai` / `Custom`、プロバイダー画面の内側タブ）と `custom_providers` / `custom_provider_loading` / `custom_provider_errors` / `custom_provider_models_expanded`（展開中のモデル一覧アコーディオン、プロバイダ ID ごと） / `custom_provider_key_drafts` / `custom_provider_fetch_seqs`（プロバイダ ID ごとの最新取得世代）と追加フォームのシグナルを持ち、`apply_custom_provider_template` / `add_custom_provider` / `remove_custom_provider` / `toggle_custom_provider` / `select_custom_provider` / `refresh_custom_provider_models` が更新する。非同期の `/models` 応答は `apply_custom_provider_models` で世代を確認してから反映し、古い応答は無視する。UI の選択中モデル一覧はカード内のアコーディオン（既定は折りたたみ）に表示し、最新の `custom_providers` から ID で引き直し、読み込み中・エラー状態もモデル一覧内に表示する。モデル一覧は `custom_provider::fetch_models`（`/models` の `{base_url}/models`、Bearer トークン任意、30 秒タイムアウト）で取得し、`ModelMetadata` の最大コンテキストと料金をキャッシュとして保存する。有効な独自プロバイダーは `enabled_provider_models` を通じて genai と同じモデル選択・ミニモデル選択に並び、送信は `ProviderConfig::custom_endpoint`（`CustomEndpoint { base_url, api_key }`）を `genai_provider::build_custom_client` が genai の OpenAI アダプターへ渡す。補助モデルは `CompletionTarget`（genai プロバイダキーまたは `custom_endpoint`）で同じ経路を使う
- MCP サーバーは `settings.json` の `mcp_servers` に保存する。`Controller` は `mcp_servers` と接続状態 `mcp_status` のシグナル、および `McpManager` を持ち、`add_mcp_server` / `remove_mcp_server` / `toggle_mcp_server` と `sync_mcp_servers` が設定変更を接続へ反映する。`McpManager` は専用 tokio ランタイム上で rmcp クライアントを動かし、接続状態の変化を `McpEvent` チャネルで `Controller::start_mcp_events` のタスクへ送る。ツール公開は `collect_tool_specs` → `ProviderConfig::mcp_tools` → `genai_provider::build_chat_request`（Action モードのみ）で、MCP 呼び出しは `ProposalKind::McpCall` の承認フローを通す（[mcp.md](mcp.md)）

## ブランディング

アプリの正式名称は **fhrk-78/harness**（ウィンドウタイトルは `src/lib.rs` の `app_window().title("fhrk-78/harness")` と `src/main.rs` の `AppOptions.title`、サイドバー `src/ui/sidebar.rs`、`docs/overview.md` の見出し）。`/` を含められない技術名・パッケージ名には **fhrk78-harness** を使う:

- `Cargo.toml` の package name: `fhrk78-harness`（Rust のクレート識別子は `fhrk78_harness`、`src/main.rs` は `fhrk78_harness::App` を参照）
- `nsh.json` の `"name"`: `fhrk78-harness`（`/` を含めると NSH がパッケージ名として使えず無視する）。実際に表示するウィンドウは `App` が開く `app_window()` で、そのタイトルは `src/lib.rs` の `.title("fhrk-78/harness")` が決める（`main.rs` の `AppOptions.title` だけでは空タイトルになる）
- native module 名（`src/lib.rs`）: `fhrk78-harness/native`
- アイコン: `resources/icon.png`（128×128 の正方形 PNG）を `nsh.json` の `"icon"` に指定する。Windows の `nsh run` は `.nsh/rust/run/nsh/icon.ico` を生成し、ウィンドウ（タイトルバー・タスクバー）に使う。`nsh package --icon` は SVG または正方形 PNG（1024×1024 推奨）を受け付ける
- `nsh.json` の `"capabilities": { "windows": true }` は `nsh run` で `app_window()` のウィンドウを開くために必要（未許可だとウィンドウが開かない）。`"application": true` はチャット入力欄の `/exit`（`nsh_core::element::desktop::quit()`）でアプリを終了するために必要。`"openUrl": { "schemes": ["https"] }` は設定「情報」タブのウェブサイト・リポジトリリンクを既定のブラウザで開くために、`"clipboard": true` はチャットのコピー（`set_clipboard_text`）に、`"picker": true` はチャットのファイル添付（`nsh_core::element::pick_files`）に、`"notifications": true` はレスポンス通知（`show_notification`）に必要。`homeDir` と `${homeDir}` の `fs` read/write は E2E テスト（`tests/`）が一時ワークスペースを作るためにも使う

## プロバイダ非依存の設計

UI とコアは `AgentProvider` trait と共通イベント（`TextDelta` / `ToolCalls` / `Done` / `Error`）だけを扱います。新しいバックエンドはアダプタを追加するだけです。

- 会話は `ProviderMessage`（`User { content, attachments }` / `Assistant { content, tool_calls }` / `Tool { call_id, content }` / 圧縮後の `Summary { content }`）の列。genai の `ChatMessage` / `ChatRequest` への変換は `agent/genai_provider.rs` 内（`Summary` は要約であることを示す接頭辞付きの user メッセージとして送る）。`User::attachments` は `@` メンションで添付したファイル・スキルと、チャット入力欄の `attach-file` で選んだテキストファイル（`mentions::ContextAttachment`、添付が無ければ空で JSON にも出力しない）で、プロバイダへは `[Attached context: @/README.md]` / `[Attached context: notes.txt]` の見出し付きで user メッセージの本文に連結して送る（`agent::message_with_attachments`）
- プロバイダのターンは「テキスト差分 → `ToolCalls` か `Done` か `Error`」。ツール呼び出し後は承認/読み取り結果を `Tool` メッセージとして追加し、すべて決着したら次のターンを自動で開始する。MCP ツールも同じ承認パイプライン（`ProposalKind::McpCall`）を通す
- 各アダプタは `stream_turn(&self, messages, cancel, tx)` を実装し、専用スレッドで genai の `Client::exec_chat_stream`（現在は `GenaiProvider` のみ）を実行しながら `tokio::sync::mpsc::UnboundedSender<ProviderEvent>` にイベントを送る。genai は tokio ランタイム上で動くため、`genai_provider::block_on` が共有のマルチスレッドランタイムで非同期呼び出しを回す。`ToolCall` は `ChatStreamEvent::End` の `captured_tool_calls()` から作る
- システムプロンプトは `system_prompt::compose` がセグメント単位で組み立てる。有効なデフォルトセグメント（`DEFAULT_SEGMENTS` の `default_state` と `PromptSettings::toggled_defaults` による反転でオン/オフ）→ 有効なユーザーセグメント（`PromptSegment { title, content, enabled }`、`Controller::prompt_settings` で毎ターン渡す）→ ワークスペースの `AGENTS.md` → スキルカタログの順に空行で区切って連結し、genai の `ChatRequest::with_system`（`instructions` 相当）に渡す（[providers.md](providers.md) 参照）
- ワークスペース直下の `AGENTS.md` は `Controller::active_provider` が毎ターン読み込み（`Workspace::agents_md`、20,000 文字で切り詰め）、`ProviderConfig::agents_md` として渡す（[providers.md](providers.md) 参照）
- スキルも `Controller::active_provider` が毎ターン探索する（`SkillCatalog::discover`）。`~/.agents/skills/<name>/SKILL.md` とワークスペースの `.agents/skills/<name>/SKILL.md` を読み、設定「スキル」タブでオフにしたスキル名（`Controller::disabled_skills`、`settings.json` の `disabled_skills`、既定は空）を `SkillCatalog::without` で除外し、`# Skills` セクションを `ProviderConfig::skills_catalog` として追記する。本文の読み込みは `read_skill` ツールが `SkillCatalog::read` で行い、ここでもオフのスキルは除外される（[tools-and-safety.md](tools-and-safety.md) 参照）
- `@` メンションは `src/mentions.rs`（NSH 非依存）が解析する。`Controller::send` が送信前に `Controller::resolve_mentions` で `@/path` を `Workspace::read`、`@skill-name` を `SkillCatalog::doc_body`（frontmatter を除いた `SKILL.md` 本文、オフのスキルは除外）で解決し、`ProviderMessage::User::attachments` に添付する（20,000 文字上限）。解決できないメンションは無視して `エラー: ...` に表示する。添付は `agent::message_with_attachments` が user メッセージ本文に連結してプロバイダへ送り、`context::messages_tokens` の推定と `compact::transcript`（ラベルと文字数のみ）にも含まれる。入力中の候補は `Controller::mention_candidates` が返し、`@/...` は `Workspace::list` のファイル一覧、それ以外は `SkillCatalog` のスキル名を部分一致で絞り込む（最大 20 件）
- ファイルピッカー添付は `Controller::pick_attachments` が `nsh_core::element::pick_files`（`FilePickRequest`、複数選択・最大 20 件・1 MiB、NSH の `capabilities.picker` が必要）で選ばせ、結果の `PickedFile` を `mentions::attachment_from_bytes` に渡して UTF-8 テキストのみ `Controller::pending_attachments`（`Vec<ContextAttachment>`、ラベルはファイル名）に保持する。`PickedStatus::TooLarge` や非 UTF-8 は `エラー` にしてスキップする。`Controller::remove_pending_attachment` で個別削除でき、`send` は pending を `@` メンションの添付と合わせて `ProviderMessage::User::attachments` に渡し（本文空でも添付があれば送信可、pending があるときはスラッシュコマンドにしない）、セッション切替・最後のセッション削除で pending をクリアする。`chat.rs` の `attach-file` ボタンと `pending-attachments` パネルが表示を担当する
- コンテキスト使用量の推定は `src/context.rs` の文字数ベース概算（非 ASCII は1文字/トークン、ASCII の単語文字は連続4文字ごとに1トークン、句読点・改行・タブは1文字/トークン）。`Controller::system_prompt_tokens` が有効なセグメント・`AGENTS.md`・スキルカタログ（オフのスキルを除く）・ツール定義のトークン数を計算し、右レビューペイン下部の `context_footer` が会話履歴のトークン数を足して割合とプログレスバーを表示する。上限は `Controller::context_limit_tokens`（`context_limit_for`）が選択中の独自プロバイダーモデルの `max_context_tokens` から解決し、genai プロバイダー・プロバイダー未選択・未取得のモデルでは `None`（フッターは `context-usage-disabled` の「無効」表示のみで、割合・バー・サマリーを出さない）。手動の上限設定・`context_limit_tokens` 設定は持たない
- コンテキスト圧縮は `src/compact.rs` が会話の古い接頭辞を現在のチャットモデル（Chat モード・ツールなし）で要約し、`ProviderMessage::Summary` 1件 + 直近 `KEEP_RECENT_MESSAGES`（4）件のメッセージに置き換える。分割位置はツール結果やツール呼び出しの途中にならない安全な境界に調整する。`Controller::compact_context` が手動、`maybe_auto_compact` がターン終了時の自動圧縮（`AppSettings::auto_compact` がオンでコンテキスト上限が有効、かつ推定使用率が `AUTO_COMPACT_PERCENT`（80%）以上）を担当する（上限が無効なら自動圧縮しない、[providers.md](providers.md) 参照）
- `AgentMode` はセッションごとの実行モード。`Action` はツールカタログ付き（現在のエージェント動作）、`Chat` はツール定義・ツール用プロンプトセグメント・スキルカタログを送らない通常チャット。Chat モードのシステムプロンプトは `CHAT_MODE_SEGMENT` + ユーザー追加セグメント + `AGENTS.md` になる。モードは `Controller::mode` に保持し、`SessionData::mode` として保存・復元する（旧セッションファイルは `Action`）

## 非同期・スレッドモデルと NSH の作法（`src/ui/`）

- 状態は `signal(...)`。`Signal` / `ReadSignal` は `Copy`
- UI 更新はエンジンスレッド。ブロッキング処理（HTTP・スレッド・コマンド実行）は `std::thread` に逃がし、`tokio::sync::mpsc` / `oneshot` で結果を送る
- エンジンスレッド側では `spawn(async move { ... })` で受信ループを回し、シグナルを更新する
- **重要**: `spawn` は現在の owner に紐づく。`dynamic` 区域内のボタンから直接 `spawn` すると、再描画で owner が破棄されてタスクがキャンセルされる。Controller が App ルートの `Owner` を保持し、`owner.run(|| spawn(...))` で起動すること
- 動的な子要素は `dynamic(move || ...)`、条件分岐は `when(cond, || ...)`、リストは `each(items, key, row)`
- 外観: 設定の `theme_mode`（`ThemeMode`: `System` / `Light` / `Dark`）を `Controller::select_theme_mode` が `nsh_core::element::set_color_scheme` に渡して即時反映し、`settings.json` に保存する。`Controller::new` でも保存値を適用する。全画面は `nsh_base::theme()` の `AdaptiveColor` トークンで描画しているため、ライト/ダークの切替に追従する
- `Controller::start_mcp_events` は `owner.run(|| spawn(async { ... }))` で MCP 状態イベントの受信ループを回す（イベントは `tokio::sync::mpsc::unbounded_channel`）。`McpManager` の接続・呼び出しは UI スレッドではなく std スレッド／専用 tokio ランタイムで行い、結果は `oneshot` と `owner.run(|| spawn(...))` で信号へ反映する
- チャットの自動スクロールは `element_ref()` + `effect` で `scroll_to_end(false)` を呼ぶ

## セッションの永続化

### 半永続保存ディレクトリ

保存先は **`~/.fhrk78-harness`**（Windows では `%USERPROFILE%\.fhrk78-harness`）に固定する。

- `nsh.json` の `"dataDir": "${homeDir}/.fhrk78-harness"` が `nsh run` / パッケージ版の `data_dir()` を決める
- `cargo run`（`src/main.rs`）は同じパスを `storage::default_data_dir()`（`USERPROFILE` / `HOME` + `.fhrk78-harness`）で `AppOptions::data_dir` に渡す
- ヘッドレステストの `data_dir()` は `None` で、このディレクトリには触れない

レイアウト:

```
~/.fhrk78-harness/
  settings.json               # ミニモデル、テーマ、送信キー、自動圧縮、プロバイダーのオン/オフと API キー上書き、オフにしたスキル（disabled_skills）、MCP サーバー設定（mcp_servers）
  system_prompt.json          # デフォルトのオン/オフと、タイトル・内容付き追加セグメント（system_prompt.rs）
  sessions/
    index.json                # active なセッションIDと全セッションの対応表
    <session-id>.json         # 各セッションの会話・提案・選択プロバイダー/モデル・Action/Chat モード・承認ポリシー
  session.json                # 旧形式（初回起動時に自動移行。以後は使わない）
```

旧 `providers.json` は genai 移行に伴い読み書きしない（残っていても無視される）。

### セッションとフォルダの対応

- `sessions/index.json` は `{ active, sessions: [{ id, workspace, title, updated_at }] }`。`id` → ワークスペースフォルダの対応（と表示用タイトル）を保存する
- `sessions/<session-id>.json` は `SessionData`（`id`, `workspace`, `title`, `selected_provider`, `selected_model`, `mode`, `approval_policy`, `conversation`, `proposals`, `updated_at`）
- 旧 `session.json` が残っていて `sessions/index.json` が無い場合、`session::load_all` が1セッションとして新レイアウトに移行して書き出す
- セッション削除: サイドバーの `delete-session-{index}` → `Controller::ask_delete_session` が確認用の `session_delete` シグナル（`SessionMeta`）を立て、`confirm-delete-session` ダイアログの確定で `Controller::confirm_delete_session` がストアと `sessions/<id>.json`（`session::delete_one`）を削除する。アクティブなセッションを削除した場合は `cancel_active` の後に残っている最も近いセッションへ切り替え、残りが無ければアクティブ・ワークスペース・会話を空にする。保存先が `None` のヘッドレステストではファイル削除は行わない
- セッションIDは `s-<millis hex>-<sequence hex>`。ファイル名に使うため英数字・`-`・`_` のみ許可し、それ以外は拒否する。`ProviderMessage::User::attachments`（`@` メンションとファイル添付の添付）もセッションに保存される
- `Controller` は `sessions: Signal<Vec<SessionMeta>>`（サイドバー表示用、新しい順）、`active_session: Signal<Option<String>>`、全セッションの `store: Rc<RefCell<Vec<SessionData>>>` を持つ。サイドバーはこの一覧を `SessionMeta::workspace` のフォルダでグループ化し（初出順、Windows は大文字小文字を無視）、各グループを `session-group-{index}` / `session-group-header-{index}` の見出しと配下の `session-{index}`（一覧内の通し番号）で描画する
- アクティブなセッションのライブ状態は従来どおり信号（workspace / conversation / proposals / selected_provider / selected_model / mode / approval_policy）に置き、`save_session()` でストアへ同期して `sessions/<active>.json` と `sessions/index.json` を書き、`sessions` シグナルを更新する
- 起動時: 保存された `active` セッションのワークスペースが存在すれば復元する。承認待ち（または実行中）の提案が残っていれば `busy` を立てて復帰する
- ワークスペースを開く（`open_workspace`）: そのフォルダに紐づく既存セッションがあればそれを選択し、無ければ新しいセッションを作って先頭に追加する
- 「新しい会話」（`new_conversation`）: 現在のセッションを保存してから、同じワークスペースに紐づく空の新セッションを先頭に追加して選択する（現在のセッションが空なら何もしない）
- セッション選択（`select_session`）: ワークスペースが存在することを確認してアクティブを切り替え、そのセッションのワークスペース・選択プロバイダー/モデル・Action/Chat モード・会話・提案を復元する。`selected_provider` は genai のアダプターキー（`AdapterKind::as_lower_str()`）で保存し、旧形式の大文字・別名は `parse_adapter_key` で読み替える。プロバイダーが未知または無効なら未選択（ヘッドレステストでは Mock）にフォールバックする
- タイトルは最初のユーザーメッセージから生成する（空白をまとめ、28文字で切り詰めて `…`）。設定の「全般」タブでタイトル生成用ミニモデル（`AppSettings::title_model`）が指定されていれば、最初のユーザーメッセージ送信時にバックグラウンドでミニモデルを Chat モード（ツールなし）で呼び、返ったタイトル（引用符・`Title:` 接頭辞を除去し 28 文字に切り詰め）で置き換える。失敗時・未設定時は先頭メッセージ由来のタイトルのまま。結果はセッション ID で保存先を探して更新するため、別セッションへ切り替え後でも正しいセッションに反映される。まだ無ければ「新しい会話」のまま
- 承認ポリシー（`SessionData::approval_policy`、既定 `Manual`）は Action モードの変更系提案の扱いを決める。`Manual` は常に Pending のまま。`Auto` は `Controller::request_risk_judgement` が設定の判定モデル（`AppSettings::judge_model`）で `approval::judge_action` をバックグラウンド実行し、`Low` なら `resolve_proposal(id, true)` で自動承認、`Medium` / `High`・判定失敗・判定モデル未設定・別セッション表示中は Pending のまま手動確認に残す。`FullAccess` は作成した全提案を `resolve_proposal(id, true)` で即時承認する（コマンドは非同期実行、履歴・承認パイプラインは同じ）
- 保存タイミング: 送信、ターン完了/エラー/ツール呼び出し、承認・拒否、停止、新しい会話、ワークスペースを開く、セッション選択、プロバイダー選択・モデル選択、Action/Chat モード切替、承認ポリシー切替、システムプロンプトのセグメント追加・削除・オン/オフ、タイトル生成モデル・承認判定モデルの選択、タイトル生成結果の反映、MCP サーバーの追加・削除・オン/オフ
- 永続化: `settings.json`（`schema_version`）/ `system_prompt.json`（`schema_version`）/ `sessions/index.json`・`sessions/<id>.json`（`schema_version`）は `storage::write_atomic`（同一フォルダの一時ファイル + rename）で書き込み、セッション保存の失敗も `error` signal に表示する。読み込み時に JSON が壊れていれば `*.corrupt` に退避してからフォールバックする
- 設定画面（`show_settings`）はモーダルではなくフルページで、`open_settings()` で `settings_tab = General` に戻し、`close_settings()` で `show_settings = false` にする。表示中はワークスペースのサイドバーや入力欄は描画されない
- プロバイダー設定（API キー上書き・オン/オフ上書き）は `settings.json` に保存する。プロバイダーをオフにしたときは選択解除時にセッションも保存し、キー入力やトグルでは `save_settings` を呼ぶ（[providers.md](providers.md) 参照）
