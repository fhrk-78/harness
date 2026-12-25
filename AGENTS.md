# AGENTS.md — このリポジトリで作業する AI エージェント向けガイド

## このプロジェクトは何か

**fhrk-78/harness** は、AI コーディングエージェントと対話し、ファイル変更やコマンド実行を**提案 → 承認 → 適用**の流れで確認しながら進めるデスクトップ GUI アプリです。

- 技術構成: Rust + [NSH](https://nsh.dev) 0.10.1。UI は Rust 優先（`src/ui/`）。対応はまず **Windows のみ**（MVP）
- プロバイダー管理: [genai](https://github.com/jeremychone/rust-genai) crate（0.7）の `AdapterKind` を組み込みプロバイダーとしてそのまま使う。設定「プロバイダー」タブに genai のプロバイダー一覧を表示し、オン/オフと API キー上書きを `settings.json` の `provider_enabled` / `provider_api_keys` に保存する。API キーは既定で genai 標準の環境変数（`OPENAI_API_KEY` 等）を使い、上書きキーがあれば優先する。旧 `providers.json`・プリセット一覧・独自のチャット送信 HTTP 実装は持たない
- 独自プロバイダー: 設定「プロバイダー」タブは `provider-tab-genai` / `provider-tab-custom` の内側タブ（`provider-source-tabs`、開くたびに genai）に分かれ、独自プロバイダー側の `custom-providers-section` で OpenAI 互換プロバイダーを複数追加・削除・オン/オフできる（名前・ベース URL・任意の API キー、`settings.json` の `custom_providers`、プロバイダキーは `custom:<id>`）。`custom-provider-templates` に3カテゴリ（`custom-template-category-cloud`「クラウド」/ `gateway`「ゲートウェイ」/ `local`「ローカル」）のテンプレートボタン `custom-provider-template-{id}`（OpenAI / DeepSeek / xAI / Groq / Qwen / OpenCode / OpenCode Go / OpenRouter / Vercel AI Gateway / Inworld AI / Ollama / Niko1221/Strata）があり、押すと `Controller::apply_custom_provider_template` が追加フォームの名前とベース URL を埋める（API キーは保持）。`src/custom_provider.rs` が `GET {base_url}/models`（Bearer 任意、30 秒タイムアウト）を取得し、各モデルの最大コンテキスト（優先順 `context_length` > `max_input_tokens` > `context_window` > `max_model_len` > `max_tokens` > `top_provider.context_length` > `limit.context`）と料金（`pricing.prompt` / `pricing.completion` / `pricing.input_cache_read` / `pricing.input_cache_write`、`input_cost_per_token` / `output_cost_per_token`、新形式の `cost.text.input.price` / `cost.text.output.price` / `cost.text.input.cache.read` / `cost.text.input.cache.write` 等）を `ModelMetadata` / `ModelPricing` として `settings.json` に保持する。カード（`custom-provider-{index}`）の選択中に `custom-provider-models` のアコーディオン（トリガー `toggle-custom-provider-models-{index}`、既定は折りたたみ）を表示し、展開すると `custom-model-{index}`（最大コンテキスト・1M トークンあたり料金）が並び、押すとそのモデルを選択する（展開状態は `custom_provider_models_expanded`、設定を開き直すとリセット。モデル一覧は最新の `custom_providers` から ID で解決し、読み込み中は「モデルを読み込み中…」、取得エラー時はエラーを表示する）。`/models` の取得はプロバイダ ID ごとの世代番号で管理し、古い応答は無視する。追加フォームは `custom-provider-name-input` / `custom-provider-url-input` / `custom-provider-key-input` / `add-custom-provider` / `clear-custom-provider-draft` / `custom-provider-add-error`、カード操作は `toggle-custom-provider-{index}` / `custom-provider-key-input-{index}`（入力中は `custom_provider_key_drafts`、blur・Enter・再取得で反映）/ `refresh-custom-provider-{index}` / `remove-custom-provider-{index}`。有効な独自プロバイダーは genai と同じくチャットのモデル選択・ミニモデル選択・送信・補助モデルに使える
- genai 連携: `src/agent/genai_provider.rs` が `AdapterKind` キー変換、API キー上書き用の AuthResolver、モデル一覧（`all_model_names`）、`GenaiProvider` のストリーミングチャット/ツール呼び出し、補助モデル用の `complete_text` を担当する。独自プロバイダーの送信は `CompletionTarget` / `ProviderConfig::custom_endpoint`（`CustomEndpoint { base_url, api_key }`）を `genai_provider::build_custom_client` が genai の OpenAI アダプターへ渡して行う。オフのプロバイダーはモデル選択肢・補助モデル・送信から除外される
- シェル（Windows）: コマンド実行（`Workspace::run_command`）と MCP の stdio サーバー起動は、Windows では `src/shell.rs` が `pwsh.exe` → `powershell.exe` → `cmd.exe` の順に試し、起動（spawn）に失敗したときだけ次のシェルへフォールバックする（シェルが起動して非ゼロ終了した場合は別シェルで再実行しない。非 Windows の `run_command` は `sh -c`、MCP stdio は直接起動のまま）。PowerShell は `-NoLogo -NoProfile -NonInteractive -Command`、cmd は `/D /S /C` + `raw_arg` で起動し、MCP の設定コマンド・引数は PowerShell では `& 'program' 'arg'`、cmd では引用したコマンドラインとして渡す。Windows の子プロセスは `CREATE_NO_WINDOW` で起動し（MCP は process-wrap の `CreationFlags` ラッパーで JobObject と併用）、`npx` 経由の `cmd.exe` などのコンソールウィンドウを表示しない
- MCP: [rmcp](https://github.com/modelcontextprotocol/rust-sdk) crate（3.16）の `client` feature で外部 MCP サーバー（stdio 子プロセス / Streamable HTTP）へ接続し、ツール一覧を取得して Action モードで `mcp__<server>__<tool>` としてモデルに公開する。設定の「MCP」タブでサーバーの追加（stdio は環境変数、HTTP はカスタムヘッダーを追加時に設定可能）・検索（`mcp-search-input`）・編集（各カードの `edit-mcp-server-{index}` からモーダル `edit-mcp-server-dialog` を開き、名前・接続方式・コマンド/引数/環境変数・URL/ヘッダーを変更。順序とオン/オフは維持し、保存で再接続）・削除・オン/オフと接続状態・ツール一覧を表示し、`settings.json` の `mcp_servers` に保存する。検索 MCP テンプレート（Tavily / Perplexity / Exa / Brave Search API）とブラウザ操作 MCP テンプレート（Playwright / Chrome Devtools / Firefox MCP）は用途別の縦並びの別カードをそれぞれアコーディオン（検索側ヘッダー `mcp-search-templates-toggle`、ブラウザ側 `mcp-browser-templates-toggle`、初期状態は折りたたみ、`Controller::mcp_templates_expanded` の `BTreeSet<String>` で独立に開閉）にし、テンプレートから追加したサーバーは `for: "search"` / `for: "browseruse"` を保存して一覧の「検索プロバイダー」「ブラウザ操作」カテゴリ、通常追加は「MCP一覧」カテゴリに表示する。登録済みのテンプレートは選べない（Tavily と Perplexity は Bearer トークン、Brave Search API は `BRAVE_API_KEY` 必須、ブラウザ操作テンプレートは認証不要）。追加フォームの「クリア」（`clear-mcp-draft`）で入力を初期状態に戻せる。MCP ツール呼び出しは全ツール承認必須で `ChangeProposal`（`ProposalKind::McpCall`）を通す。詳細は `docs/mcp.md`
- モデルの絞り込み: チャットのモデル選択・設定のミニモデル選択・選択中プロバイダーカード内のモデル一覧を文字入力で部分一致絞り込みできる。プロバイダー一覧も「プロバイダー」タブの検索欄（`provider-search-input`）で表示名・アダプターキー・環境変数名から絞り込める
- スキル: `~/.agents/skills` とワークスペースの `.agents/skills` のカタログを毎ターン読み込み、`read_skill` で本文・同梱ファイルを読み込める。設定の「スキル」タブで現在認識しているスキルをオン/オフでき、オフのスキルはカタログと `read_skill` から除外される（`settings.json` の `disabled_skills` に保存）
- ファイル検索: 読み取り専用ツール `search_files`（`pattern`, `path?`, `include?`）が正規表現で単一ファイルまたはフォルダ配下・ワークスペース全体の複数ファイルを検索し、`path:line: text` 形式で最大 200 件返す。承認不要で自動実行し、`src/workspace.rs` の `Workspace::search` が検証・検索を担当する
- サブエージェント: `subagent` ツール（`action`: `run` / `status` / `wait` / `cancel` / `list`、`prompt?`, `name?`, `id?`）で読み取り専用のサブエージェントをバックグラウンド起動・管理できる。実体は `src/subagent.rs` の `SubagentManager`（NSH 非依存）で、サブエージェントは現在のモデル・プロンプト設定のまま `ToolScope::ReadOnly`（`list_files` / `search_files` / `read_file` / `read_skill` のみ。変更系・MCP ツールは渡さない）で動き、最大 12 ステップ・300 秒。`action=wait` は実行中なら `Controller::pending_subagent_waits` に登録してサブエージェント完了時に `Tool` メッセージで答え、`maybe_continue_turn` は待機中は次ターンを始めない。右レビューペインの `subagent-list`（`subagent-{id}`・`cancel-subagent-{id}`）に一覧を表示し、`stop` / セッション切替では実行中のサブエージェントを停止する
- 質問確認: `ask_user` ツール（`questions: string[]`、Action モードの通常ターンのみ公開）で、エージェントが依頼の不明瞭な点を最初のターンにユーザーへ確認できる。呼び出しは承認不要で `Controller::pending_question`（`PendingQuestion { call_id, questions }`、`SessionData::pending_question` に保存）に保持し、右レビューペインに質問パネル（`question-panel`、ヘッダーは `MessageQuestion`「確認」、質問一覧 `question-item-{index}`、回答欄 `question-answer-input`、エラー `question-error`、送信ボタン `answer-question`）を表示して回答を待つ。回答を送信すると `ProviderMessage::Tool`（`User answered:\n...`）を追加して `maybe_continue_turn` で再開し、空回答はエラー、`stop` は `Cancelled by the user. The question was not answered.` を Tool 結果に追加して中断する。`maybe_continue_turn` は `pending_question` がある間は次ターンを始めない。`notify_response` がオン（TUI を除く）なら質問時にも OS 通知（`maybe_notify_question`、id `question-{session_id}`、本文は質問を ` / ` で連結して先頭 120 文字、空なら「質問があります」）を出す
- システムプロンプト: 基本セグメント（各 `DefaultSegment` の `default_state` で既定オン/オフを決め、ユーザーが切替可。既定状態からの反転を `system_prompt.json` の `toggled_defaults` に保存）+ 設定の「システムプロンプト」タブで追加したタイトル・内容付きセグメント + `AGENTS.md` + スキルカタログを連結する。設定は `system_prompt.json` に保存
- スラッシュコマンド: チャット入力欄で `/exit` を送信するとアプリを終了し、`/compact` を送信すると手動のコンテキスト圧縮（右ペインの「圧縮」ボタンと同じ処理）を実行する。どちらも会話には送信されず、入力欄をクリアする（`/exit` は `nsh.json` の `capabilities.application: true` が必要）。入力欄に `/` を入力すると候補パネルが入力欄の上に表示され、前方一致で絞り込め、候補を押すか ↑↓ で選んで Enter / Tab でコマンドを入力欄に入れられる（Enter / Tab は補完のみで送信しない）
- `@` メンション: チャット入力欄の `@/path` はワークスペースのファイル、`@skill-name` はスキル（`SKILL.md` の本文）をコンテキストに追加する。入力欄に `@` を入力すると入力欄の上に候補パネル（`mention-candidates`、`@/...` は `Workspace::list` のファイル、それ以外は `SkillCatalog` のスキル名を部分一致・オフのスキルは除外、最大 20 件）が表示され、↑↓ で選んで Enter / Tab（または押す）で `@/README.md ` のように入力欄へ補完する。送信時に `Controller::resolve_mentions` が `@/path` を `Workspace::read`、`@skill-name` を `SkillCatalog::doc_body` で解決して `ProviderMessage::User::attachments` に添付し（20,000 文字上限、解決できないものは無視して `エラー:` に表示）、`agent::message_with_attachments` が user メッセージ本文に連結してプロバイダへ送る。送信済みメッセージのバブルには `message-attachment` の添付行を表示する
- ファイル添付: チャット入力欄の `attach-file`（`Tabler::Paperclip`、accessibility label「ファイルを添付」）で OS のファイルピッカー（`nsh_core::element::pick_files` / `FilePickRequest`、複数可、最大 20 件・1 MiB、`nsh.json` の `capabilities.picker: true`）を開き、選んだ UTF-8 テキストファイルを `Controller::pending_attachments`（`Vec<ContextAttachment>`）に `pending-attachment-{index}` として表示する（`pending-attachments`、削除 `remove-pending-attachment-{index}`）。`mentions::attachment_from_bytes` がファイル名をラベルに 20,000 文字上限で切り詰め、非 UTF-8・1 MiB 超は `エラー` 表示してスキップする。送信時は `@` メンションの添付と合わせて `ProviderMessage::User::attachments` に渡し pending をクリアする（添付のみ・本文空でも送信可、スラッシュコマンドは pending が空のときだけ）。送信済みバブルには `Paperclip` の `message-attachment` 行を表示し、エクスポート・圧縮・使用量推定にも反映する。セッション切替・最後のセッション削除で pending をクリアする
- レスポンス通知: 設定「全般」タブの `toggle-notify-response`（既定オフ、`settings.json` の `notify_response`）がオンのときだけ、エージェントの応答完了（`ProviderEvent::Done`）時に `nsh` の Notifications（`show_notification`、`nsh.json` の `capabilities.notifications`）で通知を出す。同じ設定で、`ask_user` による質問を表示したときにも通知を出す。本文はセッションタイトル+最新のエージェント応答（質問時は質問文を ` / ` で連結）の先頭120文字（空白まとめ、`notification_preview` / `collapse_preview`）、id は `response-{session_id}` / `question-{session_id}`、タイトルは `fhrk-78/harness`、権限は `notification_permission` / `request_notification_permission` で確認する。TUI（`Idiom::Terminal`）では通知せず、設定は保存される
- コンテキスト使用量: 右サイドパネル下部に推定トークン数（システムプロンプト + ツール定義 + 会話履歴）と、選択中の独自プロバイダーモデルの `max_context_tokens` を上限にした割合・プログレスバー・「推定 X / Y トークン」を表示する（`Controller::context_limit_tokens` / `context_limit_for`）。genai プロバイダー、プロバイダー未選択（Mock）、独自モデルでも最大コンテキスト未取得のときは無効（`context-usage-disabled`「無効」、割合・バー・サマリーなし）にし、手動のコンテキスト上限設定は持たない（旧 `context_limit_tokens` は無視）。「圧縮」ボタンは無効時も表示する
- コンテキスト圧縮: 右ペイン下部の「圧縮」ボタンで古い会話を現在のチャットモデル（Chat モード・ツールなし）で要約し、直近の数メッセージを残して `Summary` メッセージに置き換える。設定の「全般」タブの自動圧縮（既定オン、`settings.json` の `auto_compact`）は、コンテキスト上限が有効（独自プロバイダーモデルの最大コンテキスト取得済み）かつ推定使用率が 80% 以上のときターン終了後に自動実行する（上限が無効なら自動圧縮しない）
- Action / Chat モード: 入力欄・送信ボタンの下の段（承認ポリシーの左隣）で切替。Action はツールカタログ付き、Chat はツールなしの通常チャット（選択はセッションごとに保存）。入力欄は複数行で Shift+Enter 改行、設定の「全般」タブで Enter 送信（既定）と Enter+Ctrl 送信を切替（`settings.json` の `send_key`）。TUI（`Idiom::Terminal`）では Ctrl+Enter を区別できないため Enter+Ctrl 送信は無効化し、常に Enter 送信にする
- チャットの選択とコピー: スレッドの内容は `view().selectable(true)` でドラッグ範囲選択でき、選択したテキストは Ctrl+C などでコピーできる（ユーザーメッセージと AI の Markdown 返信をまたいで選択可能）。各ユーザー/AI メッセージの下に `copy-message-{index}` アイコンボタン（ユーザーは右寄せ、AI は左寄せ）を置き、そのメッセージ本文だけをコピーする。ヘッダーにはコピーボタンを置かない。`nsh_core::prelude::set_clipboard_text` を使い、`nsh.json` の `capabilities.clipboard: true` が必要。コピーすると画面上部に数秒だけの通知 `copy-notice`（「コピーしました」、`Controller::copy_notice` / `show_copy_notice`、`src/ui/mod.rs` の `copy_notice` が `overlay()` で表示し `set_timeout` で3秒後に消す）を表示する
- チャットのツール折りたたみ: ユーザーメッセージとエージェントのメッセージ（本文・コピーボタン）は既定で表示する。エージェントのツール呼び出しは、連続する別ステップの tool_calls と直後の Tool 結果も含めた一続きのツール実行（ユーザー発言・ツール呼び出しの無いエージェント応答・要約で区切られるまで）をまとめて `nsh_base` の `Accordion`（`chat-thread-accordion`、複数同時展開）の1項目 `toggle-tool-calls-{index}` に格納し既定で折りたたむ（パネルに `ツール: name arguments` と結果本文を表示）。展開状態は `Controller::expanded_tool_groups: Signal<BTreeSet<String>>`（キー `tool-group-{index}`）。パネルは ToolEntry（呼び出しと結果をそれぞれ1件）を10件ごとのページに分け、最新ページを上に、ページ内は時系列順で表示する。古いページは `show-more-tool-calls-{index}`（「もっと表示」）を押すたびに次の10件を表示し、残りが無くなったらボタンを消す（`Controller::tool_group_pages: Signal<BTreeMap<String, usize>>`、セッション切替・圧縮・最後のセッション削除でリセット）。チャット欄がツール呼び出し・結果で埋まるのを防ぐ。会話の要約は既定で表示するカード。レビューペインの決定済み提案履歴一覧は持たない
- 会話エクスポート: チャットヘッダーの `export-conversation` で `export-dialog` を開き、`export-path-input`（既定はワークスペースまたはホーム配下の安全化したセッションタイトル+`.md`、`pick-export-path` で OS の保存ダイアログ）と `confirm-export-dialog` で Markdown を書き出す（`src/export.rs`、NSH 非依存）。`src/export.rs` はユーザー発言・添付（`@` メンション・ファイル添付）・エージェント本文・ツール呼び出し（JSON フェンス）・ツール結果・要約を時系列で出力し、ファイル名は Windows 禁止文字を `_` に置換して 80 文字 + `.md`。成功時は `copy_notice` を共用して「エクスポートしました」を表示する。空会話ではボタン disabled、空パスはモーダル内 `export-error`、`cancel-export-dialog` / `close-export-dialog` は破棄
- セッションタイトル: 設定の「全般」タブでタイトル生成用のミニモデルを指定でき、最初のユーザーメッセージ送信時にバックグラウンド生成してサイドバーのタイトルを更新（未設定・失敗時は先頭メッセージから生成）
- 承認ポリシー: `手動承認`（既定）・`自動判断`・`フルアクセス` をセッションごとに切替。`自動判断` は設定の「全般」タブの承認判定モデルがリスクを判定し、低リスクのみ自動承認（中・高リスクや失敗・未設定時は手動確認）、`フルアクセス` は全提案を即時承認
- テーマ: 設定の「全般」タブで `システム` / `ライト` / `ダーク` を切替（既定はシステム、`settings.json` の `theme_mode`）。`nsh_core::element::set_color_scheme` を呼び NSH のライト/ダークテーマトークンを即時切替する
- 設定画面: モーダルではなく、`src/ui/mod.rs` の `shell` が `show_settings` でワークスペースと入れ替える**フルページ**（`src/ui/settings_dialog.rs` の `settings_page`）。左の縦タブは `nsh_base` の `Tabs` / `Tab`（`orientation(Axis::Vertical)` + `indicator_style`）、右は `TabPanel` ロールの `scroll()`（`settings-content`、内容は `max_w(px(760.0))` で中央寄せ）。`close-settings-dialog`（「戻る」）で閉じる
- 情報タブ: 設定の「情報」タブにアプリ名 `fhrk-78/harness`・バージョン（`env!("CARGO_PKG_VERSION")`）・作者「春原はぴ」・ウェブサイト `https://hapichan.dev`・リポジトリ `https://github.com/fhrk-78/harness` を表示し、URL は `link` コンポーネントと `nsh.json` の `openUrl` capability で外部ブラウザに開く
- セッション削除: サイドバーのセッション一覧はワークスペースのフォルダごとにグループ化（グループ `session-group-{index}` / 見出し `session-group-header-{index}`、配下の `session-{index}` は全体で新しい順の 0始まり）し、ゴミ箱ボタンから確認ダイアログを経て削除。アクティブ削除時は残っているセッションへ切替、最後なら空状態にする
- 正式名称は **fhrk-78/harness**。`/` を含められない技術名・パッケージ名は **fhrk78-harness**（`Cargo.toml` package name、`nsh.json` `"name"`、native module `fhrk78-harness/native`）
- バージョン形式は`(西暦-2000).(alpha|beta|)-(番号)`であり、互換性を求める場合は`(西暦-2000).(alphaなら0, betaなら1, releaseなら2).(番号-1)`を使う。

## 必ず読むドキュメント（作業前に該当するものを読むこと）

`README.md` は人間が管理。詳細は `docs/` に分散しています。**着手前に、作業内容に応じて以下のドキュメントを必ず読むこと。**

| 作業内容 | 読むドキュメント |
|---|---|
| 全体像・機能・使い方・制限・ロードマップ | `docs/overview.md` |
| モジュール配置・依存の向き・非同期と owner・ブランディング | `docs/architecture.md` |
| セッションの保存先・ファイル形式・復元・切替・削除 | `docs/sessions.md` |
| genai プロバイダー管理、オン/オフ、API キー上書き、モデル取得・切替、セッションタイトル生成モデル、承認ポリシー・判定モデル、システムプロンプトのセグメント、環境変数、ダイアログ実装 | `docs/providers.md` |
| 独自 OpenAI 互換プロバイダーの登録・テンプレート・`/models` メタデータ・送信経路 | `docs/custom-providers.md` |
| 編集ポリシー（提案→承認→適用）の詳細、ツール語彙、パス安全性、スキル（`.agents/skills`）、コマンド実行・停止時の挙動 | `docs/tools-and-safety.md` |
| MCP クライアント（rmcp）、サーバー設定（stdio / Streamable HTTP）、接続管理、MCP ツールの承認フロー、設定「MCP」タブ | `docs/mcp.md` |
| UI レイアウト、コンポーザー、モーダル、アイコン（`nsh-icon-tabler`） | `docs/ui.md` |
| テストの追加・変更、Mock プロバイダー、テスト環境の注意 | `docs/testing.md` |
| E2E テストで使う `id:` セレクタ（test_id）の一覧 | `docs/test-ids.md` |

- 複数領域にまたがる変更なら、関係する docs をすべて読むこと
- どの docs を見るか迷ったら `docs/overview.md` から読み、関連する docs へ進むこと
- docs とコードが食い違っていたらコードを確認し、変更に合わせて関係する docs も更新すること

## 最重要の不変条件（編集ポリシー）

- エージェントの変更系ツール（`write_file` / `replace_in_file` / `run_command`）は直接実行しない
- ハーネスが `ChangeProposal` を作って UI で承認を求め、**承認されたときだけ** `Workspace::apply` / `Workspace::run_command` を実行する
- MCP ツール呼び出しも例外にしない。全 MCP ツールを `ProposalKind::McpCall` の提案にし、承認されたときだけ `McpManager::call_tool` を実行する（`readOnlyHint` などで自動実行しない）
- 「拒否」された場合は何も書き込まず/実行せず、結果をモデルに返す
- `read_file` / `list_files` / `search_files` / `read_skill` の読み取り専用ツールは自動実行し、ファイル I/O で UI を止めないようバックグラウンドスレッドで実行する。`Workspace::read` は 1 MiB を超えるファイルを拒否し、`search_files` も従来どおり 1 MiB 超のファイルをスキップする
- `read_file` / `list_files` / `search_files` の読み取り専用ツールは自動実行してよい
- 詳細な遵守事項は必ず `docs/tools-and-safety.md` を読むこと

## コマンド

```sh
nsh check          # cargo check + TS 型チェック
nsh test           # cargo test の後、tests/*.test.tsx をヘッドレス実行
cargo test         # 純 Rust コアの単体テストのみ（高速）
nsh run            # ネイティブホストでアプリを起動（Rust 編集で再ビルド・再起動）
cargo run          # Win32 バックエンドで直接起動
```

- UI やコードを変更したら `nsh check` と `nsh test` の両方を通すこと
- ビルドが重い場合、`nsh check` 初回は数分かかることがある
- 特定のテストだけ実行するには `nsh test --filter <名前>`

## コミット（毎ターン必須）

- 1 ターンの作業が完了したら、そのターンの関連変更（コード・テスト・docs・スキル）を **必ず Conventional Commits 形式でコミット** する。ユーザーがコミットしないよう明示した場合や、コミットすべき変更がない場合を除く
- コミットに付随して、`CHANGELOG.md`のリストの先頭に変更内容を加筆する
- コミット前に `.agents/skills/git-commit/SKILL.md` を読み、手順・type / scope の選び方・禁止事項に従う
- scope は `windows` / `tui` / `mcp` などの既存例を参考に、変更の中心を表す語を臨機応変に選ぶ（固定リストはなく、省略可）
- `git push`・履歴の書き換え・`--amend` はユーザーの明示的な指示がない限り行わない

## 実装時の重要な注意（要約。詳細は必ず各 docs を参照）

- **UI を変更するときは、リポジトリ内のスキル `.agents/skills/nsh-gui/SKILL.md`（`nsh-gui`）を読み込んで従うこと**（変更の置き場所・デザインの基準・モーダル/アイコンのレシピ・テストと docs 更新の手順）
- MCP クライアントは `src/agent/mcp.rs`（NSH 非依存）に集約する。設定 UI は `src/ui/mcp_panel.rs`、承認・提案は `ProposalKind::McpCall`、ツール公開は `agent/mcp.rs` の `collect_tool_specs` / `agent/tools.rs` の `mcp_tool_specs` / `agent/genai_provider.rs` の `tool_definitions` を通す
- `src/ui/controller.rs` は状態とアクションのみを持ち、ビューは `src/ui/*.rs`、共通ヘルパーは `src/ui/widgets.rs` に置く
- `spawn` は現在の owner に紐づく。`dynamic` 区域内のボタン等から直接呼ばず、`owner.run(|| spawn(...))` で起動する（`docs/architecture.md`）
- モーダルは `dialog()` の**子**にフルサイズ view を置いて中央寄せする（`docs/providers.md` の「ダイアログ UI の実装メモ」）
- アイコンは `nsh-icon-tabler` の `Tabler` と `src/ui/widgets.rs` の `icon_label` / `label` / `tool_icon` を使う（`docs/ui.md`）
- テストを追加・変更するときは `docs/testing.md` の test_id 一覧と Mock プロバイダの仕様を確認する
