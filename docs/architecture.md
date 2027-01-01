# アーキテクチャ

## ディレクトリ構成

```
src/
  lib.rs                # NSH エントリのみ（App コンポーネントと native_module 登録）
  main.rs               # ネイティブバックエンドで直接起動するバイナリ
  core/                 # NSH 非依存のドメインモジュール（cargo test で検証）
    mod.rs
    storage.rs          # 半永続保存ディレクトリ `~/.fhrk78-harness` の解決（main.rs 用）
    settings.rs         # AppSettings / ModelChoice / SendKey / ThemeMode / フォント設定 / language（表示言語の保存値）/ provider_api_keys / provider_enabled / disabled_skills / mcp_servers（McpServerConfig・McpTransport）/ custom_providers と settings.json の保存・復元、OnboardingSettings（オンボーディングの選択の JSON 化・解析、onboarding ストレージキー）
    settings/tests.rs   # settings の単体テスト
    session.rs          # セッションの保存・復元（sessions/index.json + sessions/<id>.json、旧 session.json 移行、待機中の `ask_user` 質問 PendingQuestion の保存・復元）
    workspace.rs        # パス検証、読み書き、正規表現検索（search_files の単一/複数ファイル検索）、ChangeProposal、適用・競合検出、コマンド実行
    workspace/tests.rs  # workspace の単体テスト
    shell.rs            # Windows のシェル選択（pwsh.exe > powershell.exe > cmd.exe、spawn 失敗時のみフォールバック）と run_command / MCP stdio の起動コマンド組み立て
    skills.rs           # ~/.agents/skills とワークスペースの .agents/skills の探索・frontmatter 解析・カタログ生成・read_skill 用の読み込み
    skills/tests.rs     # skills の単体テスト
    system_prompt.rs    # 基本セグメント（オン/オフ可）+ タイトル・内容付きユーザーセグメント + AGENTS.md + スキルカタログの連結、system_prompt.json の保存
    context.rs          # コンテキスト使用量の文字数ベース概算（トークン推定・モデルの最大コンテキスト基準の割合・自動圧縮しきい値）
    mentions.rs         # チャット入力欄の `@` メンション（`@/path` ワークスペースファイル・`@skill-name` スキルの解析、入力末尾の `@` トークン検出）とファイルピッカー添付の UTF-8 読み込み・ラベル付け・20,000 文字切り詰め
    export.rs           # 会話の Markdown エクスポート（時系列のトランスクリプト、添付・ツール呼び出しのフェンス、タイトルからの安全なファイル名と既定保存先）
    subagent.rs         # `subagent` ツールの読み取り専用サブエージェント（バックグラウンド実行・状態/結果/キャンセル管理・SubagentManager）
    todo.rs             # エージェントが `set_goal` / `set_todo` で維持する目標と TODO（TodoStatus・TodoItem・正規化・プロンプトセクション・要約）
    custom_provider.rs  # 独自プロバイダー（OpenAI 互換 / Gemini API / Claude API）の設定・正規化、テンプレート定義（クラウド/ゲートウェイ/ローカル）、/models からの最大コンテキストと料金メタデータ取得・解析・表示整形（CustomProviderConfig / CustomProviderApi / ModelMetadata）
    localization.rs     # 表示言語の一覧（LANGUAGES）、Language（タグ・自称）、locales/ だけにあるタグの追加、OS の優先言語の突き合わせ（match_tag）と既定言語（DEFAULT_LOCALE = en）
    custom_provider/tests.rs # custom_provider の単体テスト
  agent/
    mod.rs              # プロバイダ非依存の型・AgentMode・ToolScope・ApprovalPolicy・AgentProvider trait・ProviderConfig・CompletionTarget/CustomEndpoint
    genai_provider.rs   # genai crate 連携（AdapterKind キー変換、AuthResolver による API キー上書き、モデル一覧、GenaiProvider のチャットストリーミング、補助モデル用 complete_text、独自プロバイダー用の OpenAI エンドポイントクライアント）
    genai_provider/tests.rs # genai_provider の単体テスト
    tools.rs            # システムプロンプト連結とフラットなツール定義（組み込み11ツール + MCP ツール変換）、読み取り専用ツールの実行（`run_read_only_tool` / `is_read_only_tool`）
    mcp/                # rmcp client による MCP 接続管理（stdio / Streamable HTTP）とツール定義
      mod.rs            # 接続管理・ツール一覧と名前空間付き公開名・結果整形・フォーム解析
      templates.rs      # 検索/ブラウザテンプレート（McpPurpose / McpTemplate）とサーバー分類
      tests.rs          # mcp の単体テスト
    mock.rs             # 決定論的 MockProvider（ヘッドレス E2E 専用。実アプリの UI には表示しない）
    helper/
      mod.rs            # 補助モデル用のワンショット Chat モード呼び出しラッパー（complete_text）
      title.rs          # セッションタイトル生成用ミニモデルの呼び出し（Chat モード・ツールなし）とタイトルの整形
      approval.rs       # 自動判断用のリスク判定プロンプト・リスクレベル解析・判定モデル呼び出し（Chat モード・ツールなし）
      compact.rs        # コンテキスト圧縮（古い会話の要約、直近メッセージの保持、要約プロンプト）
      compact/tests.rs  # compact の単体テスト
  ui/
    mod.rs              # shell（オンボーディング / 設定フルページ / ワークスペースレイアウトの切替、削除確認・MCP 編集・エクスポートの各モーダル）と main_pane
    onboarding.rs       # 初回起動のオンボーディング画面（テーマ・送信キー・レスポンス通知の 3 ステップ）
    controller.rs       # Controller（シグナル状態と new()）
    controller/
      helpers.rs        # Controller の純粋関数（スラッシュコマンド候補、メンション候補、通知プレビュー、コンテキスト上限解決、コマンド結果整形、MCP フォーム変換）
      providers.rs      # genai プロバイダーの有効判定・モデル一覧・選択・API キー上書き
      custom_providers.rs # 独自プロバイダーの追加・削除・オン/オフ・モデル取得
      sessions.rs       # セッションとワークスペースの切替・保存・削除
      app_settings.rs   # 設定（モード・承認ポリシー・テーマ・フォント・表示言語 language_options / shown_language / select_language / apply_language・スキル・ミニモデル・プロンプトセグメント）
      input.rs          # コンポーザー（入力・候補・添付・エクスポート・質問・ツールグループ）
      mcp_servers.rs    # MCP サーバーの追加・編集・削除・接続状態イベント
      subagents.rs      # サブエージェントのイベント・状態・`subagent` ツール呼び出し
      turns.rs          # プロバイダ生成・コンテキスト使用量・圧縮・通知・キャンセル
      sending.rs        # 送信・キュー・ストリーミング・セッションタイトル・停止
      proposals.rs      # 提案の承認・拒否・リスク判定・ターン継続
      tests.rs          # controller の純粋関数の単体テスト
    sidebar.rs          # サイドバー（ワークスペース入力、セッション一覧、エラー表示、下部に固定した設定ボタン）
    chat.rs             # チャット欄（スレッド、メッセージ描画、コンポーザーとモデル選択・Action/Chat 切替、送信/停止の切替）
    chat/composer.rs    # コンポーザー部品（メンション/スラッシュ候補パネル、ファイル添付、モード・承認ポリシー・モデル選択）
    chat/export.rs      # 会話エクスポートのボタンとモーダル
    review.rs           # レビューペイン（DiffView / コマンド / MCP 提案、承認・拒否、`ask_user` の質問パネル、コンテキスト使用量フッター）
    settings/
      mod.rs            # 設定フルページの骨組み（全般〜情報タブの縦タブ、ヘッダー、スクロール内容、タブ切替、segment_toggle_button）
      general.rs        # 「全般」タブ（ミニモデル、送信キー、自動圧縮、レスポンス通知）
      interface.rs      # 「インターフェイス」タブ（表示言語の language-select、テーマ、UI / コードのフォントと文字サイズ）
      providers/        # 「プロバイダー」タブ（内側タブで genai と独自プロバイダーを切替）
        mod.rs          # 内側タブ（genai / 独自プロバイダー）
        genai.rs        # genai プロバイダー一覧（検索・カード・API キー・モデル一覧）
        custom.rs       # 独自プロバイダー（テンプレート・追加フォーム・カード・モデル一覧）
      mcp/              # 「MCP」タブ
        mod.rs          # サーバー一覧・接続状態・ツール一覧・編集モーダル
        templates.rs    # 検索/ブラウザ MCP テンプレートのカードと追加フォーム
      system_prompt.rs  # 「システムプロンプト」タブ（デフォルトセグメントの切替、追加セグメント）
      skills.rs         # 「スキル」タブ（認識しているスキルのオン/オフ）
      about.rs          # 「情報」タブ（アプリ名、バージョン、作者、リンク）
    widgets.rs          # 共通ヘルパー（icon_label, label, field_caption, tool_icon, truncate, modal_frame 等。modal_frame はセッション削除確認用）
tests/                  # ヘッドレス E2E テスト（nsh test、`*.test.tsx` と共有の `helpers.ts`）
docs/                   # このドキュメント群
AGENTS.md               # エージェント向けの入口（読むべき docs の案内）
```

## 依存の向きと可視性

- `core/`・`agent/`（`agent/helper/` を含む）は NSH UI に依存させない（`cargo test` で検証するため）。`agent/genai_provider.rs` は genai crate に、`agent/mcp/mod.rs` は rmcp crate に、`core/custom_provider.rs` は reqwest crate に依存するが NSH には依存しない
- `core/` は設定・セッション・ワークスペース・スキル・プロンプトなど NSH 非依存のドメインを、`agent/` はプロバイダ抽象とその実装・MCP・補助モデル（`agent/helper/`）を置く。`agent/helper/` の各モジュールは `complete_text` を通じて Chat モードのワンショット呼び出しだけを行う
- オンボーディング: `Controller::onboarding: Signal<Option<OnboardingStep>>`（`Theme` / `SendKey` / `NotifyResponse`）が `Some` の間、`ui/mod.rs` の `shell` は `onboarding::onboarding_page` をワークスペースと設定ページの代わりに表示する。`Controller::new` は `nsh_core::storage::Storage::get_item(ONBOARDING_STORAGE_KEY)` を `settings::parse_onboarding` で読み、無ければ最初のステップから表示し、あればテーマ・送信キー・通知の保存値を `AppSettings::with_onboarding` で反映して起動する（ヘッドレステストは `open` の `storage` オプションがこのストレージを初期化する）。`Controller::onboarding_next` / `onboarding_back` がステップを進め・戻し、最後の `onboarding_next`（`finish_onboarding`）が選択を `Storage::set_item` で保存して `onboarding` を閉じる
- `ui/controller.rs` は状態（シグナル）と `Controller::new` を持ち、アクションは `ui/controller/` のトピック別サブモジュール（`providers` / `custom_providers` / `sessions` / `app_settings` / `input` / `mcp_servers` / `subagents` / `turns` / `sending` / `proposals`）へ `impl Controller` で分けて実装する。NSH のウィジェット（`button` / `input` / `diff_view` など）は描画しない。各 view モジュールは `Controller` のシグナルを読み、`pub(super)` のアクションメソッドを呼ぶ。`ui/mod.rs` の `shell` は `show_settings` が true の間、ワークスペース（サイドバー + チャット + レビュー）の代わりに設定フルページ（`settings::settings_page`）を `dynamic` で表示し、閉じると元のワークスペース表示へ戻る。設定ページのタブは `nsh_base` の `Tabs` / `Tab`（`tabs()` / `tab()`）を使い、`Tab` の `selected` と `on_press` を `Controller::settings_tab` に接続する。設定ページの各タブは `ui/settings/` の 1 ファイル 1 タブ（`general` / `interface` / `providers` / `mcp` / `system_prompt` / `skills` / `about`）に分かれ、`mod.rs` はタブの縦並びとパネルの切替だけを持つ
- `Controller` のフィールドと UI から使うメソッドは `pub(super)`（`ui` サブツリー内で共有）、`Controller::new` と `ui::shell` は `pub(crate)`（`lib.rs` から利用）
- UI（`src/ui/`）は `Controller` 経由で状態を更新し、プロバイダ固有の実装（genai の型）をビューに持ち込まない（プロバイダー一覧のラベルや環境変数名は `agent::genai_provider` のヘルパー経由）
- 組み込みプロバイダーは genai の `AdapterKind` をそのまま使う。アプリ独自の `ProviderProfile` / プリセット / 旧 `providers.json` は廃止し、組み込み設定は `settings.json` の `provider_api_keys`（上書きキー）と `provider_enabled`（明示的なオン/オフ）を持つ。既定の有効判定は「上書きキーがある → 有効」「環境変数がある → 有効」「それ以外は無効（ヘッドレステストは環境変数を無視）」で、オフのプロバイダーは選択肢・補助モデル・送信から除外する。`Controller` の `toggle_provider` / `set_provider_api_key` / `refresh_provider_models` / `select_provider_model` が状態を更新し、genai による送信・モデル取得・補助モデル呼び出しは `agent/genai_provider.rs` に集約する。別のバックエンドを足す場合は `AgentProvider` trait を実装し、`Controller::active_provider` に追加する
- 独自プロバイダーは `settings.json` の `custom_providers` に `CustomProviderConfig { id, name, base_url, api, api_key, enabled, models, models_fetched_at }` として保存し、`custom:<id>` をセッション/ミニモデルのプロバイダキーに使う。`Controller` は `provider_tab: Signal<ProviderTab>`（`Genai` / `Custom`、プロバイダー画面の内側タブ）と `custom_providers` / `custom_provider_loading` / `custom_provider_errors` / `custom_provider_models_expanded`（展開中のモデル一覧アコーディオン、プロバイダ ID ごと） / `custom_provider_key_drafts` / `custom_provider_fetch_seqs`（プロバイダ ID ごとの最新取得世代）と追加フォームのシグナルを持ち、`apply_custom_provider_template` / `add_custom_provider` / `remove_custom_provider` / `toggle_custom_provider` / `select_custom_provider` / `refresh_custom_provider_models` が更新する。非同期の `/models` 応答は `apply_custom_provider_models` で世代を確認してから反映し、古い応答は無視する。UI の選択中モデル一覧はカード内のアコーディオン（既定は折りたたみ）に表示し、最新の `custom_providers` から ID で引き直し、読み込み中・エラー状態もモデル一覧内に表示する。モデル一覧は `custom_provider::fetch_models`（`/models` の `{base_url}/models`、Bearer トークン任意、30 秒タイムアウト）で取得し、`ModelMetadata` の最大コンテキストと料金をキャッシュとして保存する。有効な独自プロバイダーは `enabled_provider_models` を通じて genai と同じモデル選択・ミニモデル選択に並び、送信は `ProviderConfig::custom_endpoint`（`CustomEndpoint { base_url, api_key }`）を `genai_provider::build_custom_client` が genai の OpenAI アダプターへ渡す。補助モデルは `CompletionTarget`（genai プロバイダキーまたは `custom_endpoint`）で同じ経路を使う
- MCP サーバーは `settings.json` の `mcp_servers` に保存する。`Controller` は `mcp_servers` と接続状態 `mcp_status` のシグナル、および `McpManager` を持ち、`add_mcp_server` / `remove_mcp_server` / `toggle_mcp_server` と `sync_mcp_servers` が設定変更を接続へ反映する。`McpManager` は専用 tokio ランタイム上で rmcp クライアントを動かし、接続状態の変化を `McpEvent` チャネルで `Controller::start_mcp_events` のタスクへ送る。ツール公開は `collect_tool_specs` → `ProviderConfig::mcp_tools` → `genai_provider::build_chat_request`（Action モードのみ）で、MCP 呼び出しは `ProposalKind::McpCall` の承認フローを通す（[mcp.md](mcp.md)）

## ブランディング

アプリの正式名称は **fhrk-78/harness**（ウィンドウタイトルは `src/lib.rs` の `app_window().title("fhrk-78/harness")` と `src/main.rs` の `AppOptions.title`、サイドバー `src/ui/sidebar.rs`、`docs/overview.md` の見出し）。`/` を含められない技術名・パッケージ名には **fhrk78-harness** を使う:

- `Cargo.toml` の package name: `fhrk78-harness`（Rust のクレート識別子は `fhrk78_harness`、`src/main.rs` は `fhrk78_harness::App` を参照）
- `nsh.json` の `"name"`: `fhrk78-harness`（`/` を含めると NSH がパッケージ名として使えず無視する）。実際に表示するウィンドウは `App` が開く `app_window()` で、そのタイトルは `src/lib.rs` の `.title("fhrk-78/harness")` が決める（`main.rs` の `AppOptions.title` だけでは空タイトルになる）
- native module 名（`src/lib.rs`）: `fhrk78-harness/native`
- TUI パッケージの実行ファイル名: `f7h`（Windows は `f7h.exe`）。`nsh package --target tui` が出力する実行ファイル名は `nsh.json` の `"name"` から `executable_name`（ASCII 英数字のみ、小文字）で決まり `fhrk78harness` になるため、リリースワークフロー（`.github/workflows/release.yml`）と README のビルド手順で `fhrk78-harness/fhrk78harness(.exe)` を `f7h(.exe)` にリネームし、Linux は `.tar.gz` を作り直す。TUI ホストは実行ファイルの隣の `nsh/app.json` を探すので、名前を変えても同じフォルダ構成なら動作する
- アイコン: `resources/icon.png`（128×128 の正方形 PNG）を `nsh.json` の `"icon"` に指定する。Windows の `nsh run` は `.nsh/rust/run/nsh/icon.ico` を生成し、ウィンドウ（タイトルバー・タスクバー）に使う。`nsh package --icon` は SVG または正方形 PNG（1024×1024 推奨）を受け付ける。Linux のパッケージは 256×256 に拡大して `<id>.png` に入れる（`nsh publish doctor linux` は 128×128 を警告する）
- Linux の AppImage / Flatpak 用メタデータ: `nsh.json` の `store.locales`（AppStream の summary / description / keywords）と `store.linux`（license / developer / homepage / categories）、Flatpak のサンドボックス権限は `linux.flatpak.finishArgs` に置く。`finishArgs` を書くと NSH の既定 5 つ（`--share=ipc` / `--socket=wayland` / `--socket=fallback-x11` / `--device=dri` / `--share=network`）が置き換わるため、自前で全部書く（このアプリは既定に `--filesystem=home` と `--talk-name=org.freedesktop.Notifications` を足している）
- `nsh.json` の `"capabilities": { "windows": true }` は `nsh run` で `app_window()` のウィンドウを開くために必要（未許可だとウィンドウが開かない）。`"application": true` はチャット入力欄の `/exit`（`nsh_core::element::desktop::quit()`）でアプリを終了するために必要。`"openUrl": { "schemes": ["https"] }` は設定「情報」タブのウェブサイト・リポジトリリンクを既定のブラウザで開くために、`"clipboard": true` はチャットのコピー（`set_clipboard_text`）に、`"picker": true` はチャットのファイル添付（`nsh_core::element::pick_files`）に、`"notifications": true` はレスポンス通知（`show_notification`）に必要。`homeDir` と `${homeDir}` の `fs` read/write は E2E テスト（`tests/`）が一時ワークスペースを作るためにも使う

## プロバイダ非依存の設計

UI とコアは `AgentProvider` trait と共通イベント（`TextDelta` / `ToolCalls` / `Done` / `Error`）だけを扱います。新しいバックエンドはアダプタを追加するだけです。

- 会話は `ProviderMessage`（`User { content, attachments }` / `Assistant { content, tool_calls }` / `Tool { call_id, content }` / 圧縮後の `Summary { content }`）の列。genai の `ChatMessage` / `ChatRequest` への変換は `agent/genai_provider.rs` 内（`Summary` は要約であることを示す接頭辞付きの user メッセージとして送る）。`User::attachments` は `@` メンションで添付したファイル・スキルと、チャット入力欄の `attach-file` で選んだテキストファイル（`mentions::ContextAttachment`、添付が無ければ空で JSON にも出力しない）で、プロバイダへは `[Attached context: @/README.md]` / `[Attached context: notes.txt]` の見出し付きで user メッセージの本文に連結して送る（`agent::message_with_attachments`）
- プロバイダのターンは「テキスト差分 → `ToolCalls` か `Done` か `Error`」。ツール呼び出し後は承認/読み取り結果を `Tool` メッセージとして追加し、すべて決着したら次のターンを自動で開始する。MCP ツールも同じ承認パイプライン（`ProposalKind::McpCall`）を通す
- 各アダプタは `stream_turn(&self, messages, cancel, tx)` を実装し、専用スレッドで genai の `Client::exec_chat_stream`（現在は `GenaiProvider` のみ）を実行しながら `tokio::sync::mpsc::UnboundedSender<ProviderEvent>` にイベントを送る。genai は tokio ランタイム上で動くため、`genai_provider::block_on` が共有のマルチスレッドランタイムで非同期呼び出しを回す。`ToolCall` は `ChatStreamEvent::End` の `captured_tool_calls()` から作る
- システムプロンプトは `system_prompt::compose` がセグメント単位で組み立てる。有効なデフォルトセグメント（`DEFAULT_SEGMENTS` の `default_state` と `PromptSettings::toggled_defaults` による反転でオン/オフ）→ 有効なユーザーセグメント（`PromptSegment { title, content, enabled }`、`Controller::prompt_settings` で毎ターン渡す）→ ワークスペースの `AGENTS.md` → スキルカタログの順に空行で区切って連結し、genai の `ChatRequest::with_system`（`instructions` 相当）に渡す（[providers.md](providers.md) 参照）
- ワークスペース直下の `AGENTS.md` は `Controller::active_provider` が毎ターン読み込み（`Workspace::agents_md`、20,000 文字で切り詰め）、`ProviderConfig::agents_md` として渡す（[providers.md](providers.md) 参照）
- スキルも `Controller::active_provider` が毎ターン探索する（`SkillCatalog::discover`）。`~/.agents/skills/<name>/SKILL.md` とワークスペースの `.agents/skills/<name>/SKILL.md` を読み、設定「スキル」タブでオフにしたスキル名（`Controller::disabled_skills`、`settings.json` の `disabled_skills`、既定は空）を `SkillCatalog::without` で除外し、`# Skills` セクションを `ProviderConfig::skills_catalog` として追記する。本文の読み込みは `read_skill` ツールが `SkillCatalog::read` で行い、ここでもオフのスキルは除外される（[tools-and-safety.md](tools-and-safety.md) 参照）
- `@` メンションは `src/core/mentions.rs`（NSH 非依存）が解析する。`Controller::send` が送信前に `Controller::resolve_mentions` で `@/path` を `Workspace::read`、`@skill-name` を `SkillCatalog::doc_body`（frontmatter を除いた `SKILL.md` 本文、オフのスキルは除外）で解決し、`ProviderMessage::User::attachments` に添付する（20,000 文字上限）。解決できないメンションは無視して `エラー: ...` に表示する。添付は `agent::message_with_attachments` が user メッセージ本文に連結してプロバイダへ送り、`context::messages_tokens` の推定と `compact::transcript`（ラベルと文字数のみ）にも含まれる。入力中の候補は `Controller::mention_candidates` が返し、`@/...` は `Workspace::list` のファイル一覧、それ以外は `SkillCatalog` のスキル名を部分一致で絞り込む（最大 20 件）
- ファイルピッカー添付は `Controller::pick_attachments` が `nsh_core::element::pick_files`（`FilePickRequest`、複数選択・最大 20 件・1 MiB、NSH の `capabilities.picker` が必要）で選ばせ、結果の `PickedFile` を `mentions::attachment_from_bytes` に渡して UTF-8 テキストのみ `Controller::pending_attachments`（`Vec<ContextAttachment>`、ラベルはファイル名）に保持する。`PickedStatus::TooLarge` や非 UTF-8 は `エラー` にしてスキップする。`Controller::remove_pending_attachment` で個別削除でき、`send` は pending を `@` メンションの添付と合わせて `ProviderMessage::User::attachments` に渡し（本文空でも添付があれば送信可、pending があるときはスラッシュコマンドにしない）、セッション切替・最後のセッション削除で pending をクリアする。`chat.rs` の `attach-file` ボタンと `pending-attachments` パネルが表示を担当する
- コンテキスト使用量の推定は `src/core/context.rs` の文字数ベース概算（非 ASCII は1文字/トークン、ASCII の単語文字は連続4文字ごとに1トークン、句読点・改行・タブは1文字/トークン）。`Controller::system_prompt_tokens` が有効なセグメント・`AGENTS.md`・スキルカタログ（オフのスキルを除く）・ツール定義のトークン数を計算し、右レビューペイン下部の `context_footer` が会話履歴のトークン数を足して割合とプログレスバーを表示する。上限は `Controller::context_limit_tokens`（`context_limit_for`）が選択中の独自プロバイダーモデルの `max_context_tokens` から解決し、genai プロバイダー・プロバイダー未選択・未取得のモデルでは `None`（フッターは `context-usage-disabled` の「無効」表示のみで、割合・バー・サマリーを出さない）。手動の上限設定・`context_limit_tokens` 設定は持たない
- コンテキスト圧縮は `src/agent/helper/compact.rs` が会話の古い接頭辞を現在のチャットモデル（Chat モード・ツールなし）で要約し、`ProviderMessage::Summary` 1件 + 直近 `KEEP_RECENT_MESSAGES`（4）件のメッセージに置き換える。分割位置はツール結果やツール呼び出しの途中にならない安全な境界に調整する。`Controller::compact_context` が手動、`maybe_auto_compact` がターン終了時の自動圧縮（`AppSettings::auto_compact` がオンでコンテキスト上限が有効、かつ推定使用率が `AUTO_COMPACT_PERCENT`（80%）以上）を担当する（上限が無効なら自動圧縮しない、[providers.md](providers.md) 参照）
- `AgentMode` はセッションごとの実行モード。`Action` はツールカタログ付き（現在のエージェント動作）、`Chat` はツール定義・ツール用プロンプトセグメント・スキルカタログを送らない通常チャット。Chat モードのシステムプロンプトは `CHAT_MODE_SEGMENT` + ユーザー追加セグメント + `AGENTS.md` になる。モードは `Controller::mode` に保持し、`SessionData::mode` として保存・復元する（旧セッションファイルは `Action`）

## ローカライズ（表示言語）

- 文字列カタログは NSH 標準の i18n: リポジトリ直下の `locales/`（rust-i18n の形式、`en.yml` / `ja.yml` など 1 言語 1 ファイル）を NSH のビルドが読み込み、`nsh_core::t!`（Rust）/ `nsh/i18n` の `t`（TSX）で引く。`nsh check` は `locales/` から `.nsh/types/nsh/translations.d.ts` を生成してキーを型検査する。キーが無い言語は英語（`en`）へフォールバックし、`%{name}` が引数になる
- 言語の切り替えは `nsh_core::i18n::set_locale`（`Controller::apply_language` が呼ぶ）。`t!` を読むビューは言語の変更に追従して再描画される。`Controller::new` で保存値（`settings.json` の `language`、`None` は OS の優先言語に従う）を適用する
- 表示言語の一覧は `src/core/localization.rs` の `LANGUAGES`（タグ・自称）。設定「インターフェイス」タブの `language-select` は「OS の設定に従う（既定）」の下に一覧の言語をそのまま並べ、`locales/` にだけ存在するタグ（`available_locales()`）はタグ名で追加する
- 自分の言語を選んでいないとき（`language: None`）は、OS の優先言語（`nsh_core::element::locale_settings().languages`）を `localization::match_tag` で利用可能な言語へ突き合わせ、一致しなければ英語にする（`Controller::shown_language`）
- UI の文字列は `locales/ja.yml` のキーを `t!` で読む（ビュー・設定タブ・コントローラーのエラーメッセージ・スラッシュコマンド説明・`widgets` の共通ラベル）。`t!` を含む純粋ヘルパー（`controller/helpers.rs` のフォントサイズ検証・コマンド結果整形・添付エラーなど、単体テストが NSH ランタイムなしで呼ぶもの）は `widgets::translate_or_key_args` を使い、ランタイムが無いときはキーをそのまま返して panic しない
- 表示言語に追従させるラベルはクロージャで渡す（`text(move || t!("key"))`、`label(glyph, move || t!("key"))`、`icon_label(glyph, move || t!("key"), color)`、`labeled_icon_reactive(icon, move || t!("key"))`、`modal_frame(t!("key"), panel)`、`field_caption(move || t!("key"))`）。文字列を直接渡すと最初の描画で確定し、言語を切り替えても再描画されない
- ドメイン列挙のラベルはコア/エージェント側にカタログキーを返す `label_key()`（`ApprovalPolicy` / `SendKey` / `ThemeMode` / `TodoStatus` / `TemplateCategory` / `McpPurpose` / `AgentMode`）を置き、UI が `t!(x.label_key())` で翻訳する
- カタログの言語: `locales/ja.yml` が日本語、`locales/en.yml` が英語。英語以外の言語用のファイルはまだ無く、選ぶと `en` にフォールバックする。`LANGUAGES` でコメントアウト中の言語（简体中文 / 繁體中文 / 한국어 / Deutsch / Français / Español / Português / Русский）は翻訳ファイルを追加してコメントを外すと選べるようになる
- エージェントへ返すツール結果・LLM 向けプロンプト・システムプロンプトのデフォルトセグメントは英語/日本語の直値のまま（UI ではないため）
## 非同期・スレッドモデルと NSH の作法（`src/ui/`）

- 状態は `signal(...)`。`Signal` / `ReadSignal` は `Copy`
- UI 更新はエンジンスレッド。ブロッキング処理（HTTP・スレッド・コマンド実行）は `std::thread` に逃がし、`tokio::sync::mpsc` / `oneshot` で結果を送る
- エンジンスレッド側では `spawn(async move { ... })` で受信ループを回し、シグナルを更新する
- **重要**: `spawn` は現在の owner に紐づく。`dynamic` 区域内のボタンから直接 `spawn` すると、再描画で owner が破棄されてタスクがキャンセルされる。Controller が App ルートの `Owner` を保持し、`owner.run(|| spawn(...))` で起動すること
- 動的な子要素は `dynamic(move || ...)`、条件分岐は `when(cond, || ...)`、リストは `each(items, key, row)`
- 外観: 設定の `theme_mode`（`ThemeMode`: `System` / `Light` / `Dark`）を `Controller::select_theme_mode` が `nsh_core::element::set_color_scheme` に渡して即時反映し、`settings.json` に保存する。`Controller::new` でも保存値を適用する。全画面は `nsh_base::theme()` の `AdaptiveColor` トークンで描画しているため、ライト/ダークの切替に追従する
- フォント: `Controller` は起動時に元のデザイントークン（`nsh_core::element::tokens()`）を `base_tokens` に取り、`apply_font_settings` が `base_tokens` のコピーへ `ui_font_family` を `FONT_SANS`、`code_font_family` を `FONT_MONO` として入れ、`nsh_core::element::set_tokens` で即時反映する（未設定なら元のトークンのまま戻る）。コアは `font-sans` を既定フォント（`default_font`）に、`nsh_base` の `TextView` / `DiffView` は `font-mono` をコードのフォントに読む。UI の文字サイズは `nsh_core::element::set_font_scale`（`ui_font_size / UI_DEFAULT_FONT_SIZE_PT`、未設定は `None` で OS の文字サイズに従う）でアプリ全体を拡縮し、コードの文字サイズはコアが全文字へ掛けるスケールを `widgets::text_scale` で割った値を `TextViewParts`（`Code` / `Keyboard` / `CodeBlock` / `CodeBlockCode`）と `DiffView` の `font_size` / `line_height` に渡して独立させる。いずれも `settings.json` に保存し、設定「インターフェイス」タブ（`settings-tab-interface`）で編集する（[ui.md](ui.md) 参照）
- `Controller::start_mcp_events` は `owner.run(|| spawn(async { ... }))` で MCP 状態イベントの受信ループを回す（イベントは `tokio::sync::mpsc::unbounded_channel`）。`McpManager` の接続・呼び出しは UI スレッドではなく std スレッド／専用 tokio ランタイムで行い、結果は `oneshot` と `owner.run(|| spawn(...))` で信号へ反映する
- チャットの自動スクロールは `element_ref()` + `effect` で `scroll_to_end(false)` を呼ぶ

## セッション永続化の詳細

保存先、ファイル形式、復元・切替・削除の手順は [sessions.md](sessions.md) を参照。



