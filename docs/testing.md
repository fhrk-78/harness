# テスト方針

## コマンド

```sh
nsh check          # cargo check + TS 型チェック
nsh test           # cargo test の後、App.test.tsx をヘッドレス実行
cargo test         # 純 Rust コアの単体テストのみ（高速）
nsh run            # ネイティブホストでアプリを起動（Rust 編集で再ビルド・再起動）
cargo run          # Win32 バックエンドで直接起動
```

- UI を変更したら `nsh check` と `nsh test` の両方を通す
- ビルドが重い場合、`nsh check` 初回は数分かかることがある
- `nsh test --filter <名前>` で特定のテストだけ実行できる

## 単体テスト（`cargo test`）

- `workspace.rs`: パス検証・適用・競合・拒否、`AGENTS.md` の読み込み、コマンド実行・終了コード・タイムアウト、`search` による正規表現検索（単一ファイル指定、フォルダ・ワークスペース全体の再帰検索、`include` フィルタ、除外フォルダ・バイナリ除外、無効な正規表現・存在しないパス・範囲外パスの拒否、200 件上限での打ち切り）
- `context.rs`: 文字数ベースのトークン概算（ASCII / 非 ASCII）、メッセージ・ツール呼び出し・要約メッセージのtoken計算、システムプロンプト + ツール定義の概算（Action / Chat モード別）、`system_tokens_with_tools` による追加 MCP ツール定義の加算（Action のみ・Chat では不変）、割合の切り上げ・クランプ、自動圧縮しきい値（80%）、コンテキスト上限の入力解析（`128000` / `256k` / `1m` などと不正値の拒否）、カスタム上限での割合・しきい値、トークン数の短縮表示
- `compact.rs`: 直近4メッセージを残す分割位置（ツール結果・ツール呼び出しの境界を避ける、会話が短いときは圧縮しない）、要約後の `Summary` + 直近メッセージ、トランスクリプトのロール表記と長文切り詰め（1メッセージ4,000文字・全体80,000文字）、genai 経由（テスト用クライアントでローカル OpenAI 互換サーバーに接続）で要約を取得するテスト
- `skills.rs`: `~/.agents/skills` とワークスペースの `.agents/skills` からの探索、frontmatter 解析、無効スキルのスキップ、ワークスペース優先の上書き、カタログ生成、`without` によるオフのスキル除外（カタログと `read_skill` の両方）、`read_skill` の読み込みとフォルダ外参照の拒否、`doc_body` による frontmatter を除いた本文の取得
- `mentions.rs`: `@` メンションの解析（`@/path` はワークスペースファイル・`@name` はスキル、順序保持と重複除去、空の `@` / `@/` は無視）、入力末尾の `@` トークンの検出（`trailing_mention` / `trailing_token`、空白で終わる場合は検出しない）、添付内容の 20,000 文字切り詰め
- `system_prompt.rs`: 有効なデフォルトセグメント + 有効なユーザーセグメント + `AGENTS.md` + スキルカタログの順序での連結、Chat モード（`CHAT_MODE_SEGMENT` + ユーザーセグメント + `AGENTS.md` のみでスキル・デフォルトセグメントなし）、`default_state` に基づくデフォルトセグメントの既定オン/オフ（全既存セグメントは `true`、`false` のセグメントは既定で無効）と `toggled_defaults` の保存・復元（旧 `disabled_defaults` キーの読み込みを含む）、旧形式（文字列配列）の移行、不正ファイルのフォールバック、空白や必須項目の正規化
- `agent/mcp.rs`: 接続済み・有効なサーバーのツールだけを `mcp__<server>__<tool>` に変換すること（無効・エラーは除外、名前のサニタイズ・衝突時の `_2` 接尾辞）、公開名の 64 文字切り詰め、MCP 結果の整形（複数テキスト・`is_error` の `Error: `・`structuredContent`・20,000 文字切り詰め）、モックモードでの接続状態イベント・`echo` ツール呼び出し・無効化時の `Disconnected` イベント、追加フォームの環境変数（`KEY=VALUE`）・HTTP ヘッダー（`Name: Value`）行の解析（空行スキップ・trim・複数行・値内の `=`/`:`・行番号付きの不正形式/空キー/不正ヘッダー名・値）、`typed_headers` の `HeaderName`/`HeaderValue` 変換、検索 MCP テンプレート4種の読み込み内容と必須認証の検証（Tavily / Perplexity は `Authorization: Bearer <空でないトークン>` 必須・Exa は不要・Brave Search API は `BRAVE_API_KEY` 必須）、登録済みテンプレート判定 `matches` / `is_registered`（名前の大文字小文字無視・Tavily/Exa/Perplexity の URL・Brave のコマンド/パッケージ・無効サーバーも対象）、`matches_transport` と `is_search_provider`（`for: "search"` は構成が変わっても検索扱い・旧設定はエンドポイント/パッケージ一致で検索扱い・`browseruse` や通常カスタムは MCP一覧）
- `agent/genai_provider.rs`: `AdapterKind` キー変換（大文字小文字・旧プリセット別名 `openrouter` / `opencode-go` / `qwen` / `openairesp`）、`build_client` の API キー上書き（`AuthResolver` が上書きキーを返し、未指定なら環境変数の既定 `AuthData` にフォールバック）、`build_chat_request` の genai メッセージ変換（`Summary`・ツール呼び出し・ツール結果・`AGENTS.md`・ユーザーセグメント・Action のみ7ツール + `ProviderConfig::mcp_tools` の MCP ツール・Chat モードでツール/スキル/MCP ツールなし）、OpenCode Go 向け `x-opencode-session` ヘッダーの付与（`with_opencode_go_session` がプロセス内で安定した `ses_...` を `ChatOptions::with_extra_headers` に設定し、ローカル HTTP サーバーで実際に `x-opencode-session: ses_` が送られることを確認）、ローカル互換サーバーからの `all_model_names` 取得（Authorization ヘッダー確認・ソート/重複除去）、SSE ストリーミングでのテキスト差分と `captured_tool_calls` 取得（`GenaiProvider::with_client` でローカルサーバーに向ける）
- `approval.rs`: 自動判断のリスク判定プロンプト（ファイルパス・変更前後・コマンド・MCP のサーバー/ツール/引数を含み長大な内容は切り詰め）、`low` / `medium` / `high` の解析（大文字・JSON・句読点付きを許容）、不明な出力の拒否
- `settings.rs`: `AppSettings` / `ModelChoice`（`title_model` / `judge_model` / `auto_compact` / `context_limit_tokens` / `send_key` / `theme_mode` / `provider_api_keys` / `provider_enabled` / `disabled_skills` / `mcp_servers`）の `settings.json` 保存・復元、旧ファイルでの `auto_compact` 既定オン・`context_limit_tokens` 既定 128000（0 は既定へフォールバック）・`send_key` 既定 `enter`・`theme_mode` 既定 `system`・プロバイダー設定・`disabled_skills`・`mcp_servers` の既定空、プロバイダーキー/API キーの小文字化と trim・空値除去、`disabled_skills` の trim・ソート・重複除去、MCP サーバーの trim・空名/空コマンド/空 URL 除外・大文字小文字を無視した重複名の先勝ち・`for`（`purpose`）の trim/小文字化/空を `None`・省略時 `None`・保存 JSON で `"for": "search"` として出力され `"purpose"` を出さないこと・引数の trim/空要素除去・環境変数/HTTP ヘッダーのキーと値の trim・空キー除去（省略時は空）、stdio（`env`）と HTTP（`headers`）のトランスポート保存、`SendKey` / `ThemeMode` のラベル・キー・旧設定互換、空白の正規化、不正ファイルのデフォルトフォールバック
- `title.rs`: ミニモデルへのタイトル生成プロンプト、返答の整形（`Title:` 接頭辞・囲み引用符の除去、最初の非空行、空白まとめ、28 文字切り詰め）、genai 経由（テスト用クライアントでローカル OpenAI 互換サーバーに接続、`/v1/chat/completions`・Chat モードでツールなし）からタイトルを取得するテスト
- `session.rs`: 複数セッションとフォルダ対応（`sessions/index.json`）の保存・復元、`mode`（Action/Chat）と `approval_policy`（Manual/Auto/FullAccess）と `Summary` メッセージの保存・復元、セッションファイルの削除（`delete_one`、存在しないファイルを無視、不正IDの拒否）、旧 `session.json` からの移行（旧ファイルは Action / Manual）、不正ID・破損ファイルの扱い、タイトル生成（`short_title` / `title_from_messages`）
- `storage.rs`: `home_dir()`（`USERPROFILE` → `HOME`）と `default_data_dir()` が `%USERPROFILE%` / `$HOME` 配下の `.fhrk78-harness` を返す（`nsh.json` の `dataDir` と同じパス）

## E2E テスト（`App.test.tsx`）

ヘッドレステストでは既定の Mock プロバイダのまま一時フォルダをワークスペースとして開き、以下を検証する:

- 送信 → ストリーミング表示 → 差分表示 → 承認でファイル反映 / 拒否で未反映。ユーザーメッセージとエージェントのメッセージ（ツール呼び出し前の本文を含む）は既定で表示され、ツール呼び出しと直後の結果は `toggle-tool-calls-1` の1つのアコーディオンにまとめて折りたたまれる（`ツール: write_file` や結果本文は押すまで非表示）
- コマンドの承認（出力表示）・拒否。ユーザーメッセージと途中のエージェント応答は既定で表示される。ツール呼び出しとツール結果は1つのアコーディオン `toggle-tool-calls-{index}` にまとめて格納され既定で折りたたみ、押すと引数（`ツール: run_command`）と結果出力（`Command finished` / `mock-command-ok` など）が同時に展開され、再度押すと両方畳まれる。決定済み提案の履歴（`— 適用済み` など）は表示されない
- 正規表現検索: Mock に「検索」を含むメッセージを送ると `search_files` が承認提案なし（`approve` 非表示）で自動実行され、`notes.txt` の一致行が `notes.txt:2: Search Target here` としてツール結果に返る。ツール呼び出しと結果は1つのアコーディオン（`toggle-tool-calls-1`）に格納され既定で折りたたまれ、押すと `ツール: search_files` と一致行が表示される
- 連続するツール呼び出しと結果のグループ化: Mock に「連続検索」を含むメッセージを送ると `search_files` を2ステップ連続実行し、間のエージェント応答（「順番に検索します」「1件目を確認しました」「続けて検索します」）は既定で表示される。2回のツール呼び出しと2件の結果は細切れにならず1つのアコーディオンにまとまり、ヘッダーは「ツール呼び出し・結果（4 件）」1つだけ（`app.texts()` で確認）、既定では引数・結果行とも非表示。`toggle-tool-calls-1` を押すと `ツール: search_files` が2件と `notes.txt:1: first match` / `notes.txt:2: second match` が時系列順に表示される
- 設定フルページ: サイドバー下部の設定ボタン（レイアウト位置）で開く。開くと `settings-dialog` がウィンドウ全体（x/y 0 付近、幅・高さがウィンドウ以上）を占め、`workspace-input` などワークスペース/サイドバーは非表示になる。「全般」タブ（タイトル生成・承認判定モデル）・「プロバイダー」タブ・「MCP」タブ・「システムプロンプト」タブ・「スキル」タブ・「情報」タブの切替と、`close-settings-dialog`（「戻る」）で閉じる。タブが左側に縦並び（同じ x、下のタブほど y が大きい）で、`settings-content` がタブ列の右側に配置されることを `app.layout` で確認する
- 情報タブ: アプリ名 `fhrk-78/harness`・バージョン（`Cargo.toml` の package version 形式）・作者 `春原はぴ`・`https://hapichan.dev`・`https://github.com/fhrk-78/harness` が表示され、ウェブサイトとリポジトリのリンクを押すと `app.openedUrls()` にそれぞれの URL が記録される（タブを切り替えて戻れることも確認）
- ミニモデル設定: 「全般」タブで有効な genai プロバイダーごとにグループ化されたタイトル生成モデルと承認判定モデルを選択し、設定フルページを閉じて開き直しても保持されること、それぞれ「使用しない（先頭のメッセージから生成）」「未設定（手動承認へフォールバック）」に戻せること
- スキルのオン/オフ: ワークスペースに `.agents/skills/<name>/SKILL.md` を置いて開くと、設定「スキル」タブ（`settings-tab-skills`）にスキル名・説明・スコープが表示され、`toggle-skill-{name}` でオン/オフできる。オフにすると「オフ」表示になり、設定フルページを閉じて開き直しても保持される。再度オンに戻せる
- 検索 MCP テンプレート: 設定「MCP」タブでは検索テンプレートのカード `mcp-search-templates` が通常の追加フォーム `mcp-add-server-form` の上に別カードとして配置される（`app.layout` で前者の下端が後者の上端以下）。テンプレートはアコーディオンで、初期状態は折りたたみのため `mcp-template-tavily` の `app.shows` は false・`app.layout` は null。`mcp-search-templates-toggle` を押すと展開して4ボタンが表示され、もう一度押すと `app.layout("id:mcp-template-tavily")` が null になる。再度展開してから操作を続け、設定を閉じて開き直すと折りたたみに戻ることも確認する。テンプレート4ボタンは展開時に縦並び（x がほぼ同じで y が Tavily < Exa < Brave Search API < Perplexity の順に増える）であることを `app.layout` で確認する。`mcp-template-tavily` を押すと名前 `Tavily`・URL `https://mcp.tavily.com/mcp/`・ヘッダー `Authorization: Bearer ` が入り（stdio 欄は非表示）、`add-mcp-server` を押すと `mcp-error` に「エラー: Tavily は Bearer トークン必須」が出て追加されない。`mcp-headers-input` にトークンを追記して追加すると「Streamable HTTP: https://mcp.tavily.com/mcp/」・「ヘッダー: Authorization」が表示され、エラーが消えて Stdio フォームへ戻る。登録後は `mcp-template-tavily` の表示が「登録済み」になり disabled（押そうとすると拒否され、フォームは空のまま）。`mcp-template-exa` は `Exa`・`https://mcp.exa.ai/mcp`・ヘッダー空で読み込まれ、認証なしでそのまま追加でき、登録後は `mcp-template-exa` も disabled になる。`mcp-template-brave` は `Brave Search API`・コマンド `npx`・引数 `-y @brave/brave-search-mcp-server --transport stdio`・環境変数 `BRAVE_API_KEY=` を読み込み、キー未入力で `mcp-error`「エラー: Brave Search API は環境変数 BRAVE_API_KEY が必須」、`mcp-env-input` にキーを追記して追加すると「stdio: npx -y @brave/brave-search-mcp-server --transport stdio」・「環境変数: BRAVE_API_KEY」が表示される。3件登録後は「登録済み」が3つになる。続いて `mcp-template-perplexity` を押すと `Perplexity`・URL `https://api.perplexity.ai/mcp`・ヘッダー `Authorization: Bearer ` が入り、未入力で `mcp-error`「エラー: Perplexity は Bearer トークン必須」、`mcp-headers-input` にトークンを追記して追加すると「Streamable HTTP: https://api.perplexity.ai/mcp」が表示される。4件登録後は「登録済み」が4つになり、どのテンプレートも押せない
- MCP 追加フォームのクリア: `clear-mcp-draft` が `add-mcp-server` の左にあること（`app.layout` の x 比較）を確認する。Tavily テンプレート読み込み後に `add-mcp-server` で必須エラーを出してから `clear-mcp-draft` を押すと、名前が空・Stdio フォームへ戻る（`mcp-url-input` / `mcp-headers-input` 非表示）・`mcp-error` 非表示・「登録済み」なし（未登録のまま）になる。Brave Search API テンプレート読み込み後にもクリアを押すと、名前・コマンド・引数・環境変数がすべて空になる
- MCP カテゴリ分け: 通常のカスタムサーバー（`filesystem-server`）を追加すると「検索プロバイダー」カテゴリ（`mcp-search-providers`）は空の「登録済みの検索プロバイダーはありません。」になり、カードは「MCP一覧」カテゴリ（`mcp-mcp-list`）に表示される。テンプレートから追加した Exa（`for: "search"`）は「検索プロバイダー」側に表示され、`app.layout` で検索プロバイダーのカテゴリが MCP一覧より上にあり、Exa のカードが検索プロバイダー領域内、通常サーバーのカードが MCP一覧領域内にあることを確認する。Exa を編集で `my-search`・別 URL に変えると Exa テンプレートの「登録済み」は消えるが、`for: "search"` が維持されるためカードは検索プロバイダー側に残る。削除すると検索プロバイダーだけが空に戻り、MCP一覧のカードは残る
- MCP 編集モーダル: サーバーカードの `edit-mcp-server-0` を押すと `edit-mcp-server-dialog` が開き、既存の名前・コマンド・引数・環境変数が入り（stdio では URL 欄非表示）、変更して `cancel-edit-mcp-server` を押すと破棄される。再度開いて名前・引数・環境変数を変更して `save-edit-mcp-server` を押すと、同じカードのまま名前・要約・`環境変数: NEW_KEY` が更新され再接続する。`mcp-edit-transport-http` に切り替えると URL・ヘッダー欄が出て、保存すると `Streamable HTTP: ...`・`ヘッダー: X-Test` になる。名前 `Tavily`・Tavily URL へ変更してヘッダー未入力で保存すると `mcp-edit-error` に「エラー: Tavily は Bearer トークン必須」が出てモーダルは閉じず、トークンを追記して保存すると「登録済み」が1つになる。別名・別 URL へ編集して保存すると「登録済み」が消え、テンプレートを再選択できる。別テストで空名・大文字小文字を無視した重複名（`BETA`）が `mcp-edit-error` になり閉じないこと、別名へ保存しても元のカード位置・「オフ」の状態・他サーバーの接続済み状態が維持されること、ヘッダーの `close-edit-mcp-server` でも変更が破棄されることを確認する
- MCP サーバー: 設定「MCP」タブ（`settings-tab-mcp`）で追加フォームが検索欄 `mcp-search-input` より上に配置されていること（`app.layout` の y 比較）を確認する。接続方式を Streamable HTTP に切り替えると `mcp-url-input` と `mcp-headers-input` に入力でき（`mcp-command-input`・`mcp-env-input` は非表示）、stdio に戻すとコマンド・引数・環境変数欄が出る（URL・ヘッダー欄は非表示）。stdio サーバー（名前 `mock`・コマンド `node`・引数 `server.js --stdio`・環境変数 `API_KEY=secret` と `LOG_LEVEL=debug` の2行）を追加すると、ヘッドレスモック接続で「接続済み（1 ツール）」・`stdio: node server.js --stdio`・`環境変数: API_KEY, LOG_LEVEL`（名前だけ表示）・モックツール `echo` と説明が表示され、全入力欄がクリアされる。`toggle-mcp-server-0` で「オフ」になり、再度オンで再接続する。HTTP サーバー（`remote`・URL・`Authorization: Bearer token` と `X-Test: yes` の2行）も追加でき、`Streamable HTTP: https://example.test/mcp`・`ヘッダー: Authorization, X-Test` が表示され、追加後は stdio フォームに戻ってドラフトが空になる。検索欄はサーバー名（`remote`）・環境変数名（`api_key`、大文字小文字無視）でカードを絞り込み（一致しない方の `remove-mcp-server-{index}` が非表示）、`zzz` では「一致する MCP サーバーがありません」、クリアで全件表示に戻る。設定フルページを閉じて開き直すと検索は空に戻り、両サーバーの設定と環境変数名/ヘッダー名の表示が残る。開いたワークスペースで Mock プロバイダに `MCP` を含むメッセージを送ると、`mcp__mock__echo` の呼び出しが `ProposalKind::McpCall` 提案（`MCP: mock/echo`・サーバー名/ツール名・整形済み引数 JSON・「承認して実行」）になり、承認後に `MCP echo from mock: hello mcp` がツール結果としてモデルへ返る。ツール呼び出しと結果は `toggle-tool-calls-1` のアコーディオンにまとめて格納され既定で折りたたまれるため、押すと引数と本文が表示される。決定済み提案の履歴表示（`MCP: mock/echo — 実行済み` など）は無い
- システムプロンプト: デフォルトセグメントの表示とオン/オフ、タイトル・内容両方必須の追加（空入力・片方だけの入力は無視）、追加セグメントのオン/オフ・削除、タブ切替と設定フルページ再オープン後の保持
- コンテキスト使用量: 右レビューペイン下部に「コンテキスト」・割合・「推定 X / 128k トークン」が表示され、ワークスペース変更後も最下部に固定される
- チャットのコピー: トップバーにコピーボタンは無い。1ターンの会話後、ユーザーメッセージと AI の提案メッセージ（ツール呼び出しを伴う途中応答を含む）は既定で表示されるため、アコーディオンを開かずに `copy-message-0` でユーザーメッセージ本文、`copy-message-1` で AI の提案メッセージ、`copy-message-3`（index 2 はツール結果）で最終メッセージがそれぞれクリップボードに入る。ツール呼び出しと結果は `toggle-tool-calls-1` の1つのアコーディオンに折りたたまれている。コピーボタンが各メッセージ（`chat-message-{index}`）の下に配置されていることを `app.layout` で確認する。`app.clipboard()` で内容を確認する
- コピー通知: コピー前は `copy-notice` が非表示。`copy-message-0` を押すと画面上部（y が 120 未満、左右が画面内）に `copy-notice` が表示され「コピーしました」を含み、数秒後に自動で消える（`app.waitUntil(() => !app.shows("id:copy-notice"))`）。もう一度コピーすると再び表示される
- 長文の折り返し: 長いユーザーメッセージを送ると、ユーザーメッセージは折りたたまれずに表示され、バブル（`chat-message-0`）の幅が最大 560px に収まり、高さが複数行分になる（折り返される）ことを `app.layout` で確認する
- TUI の狭い端末: TUI では `window().width` に応じてサイドバーとレビューペインの幅を縮め（`widgets::sidebar_width` / `review_pane_width`）、80〜120 桁でもユーザーメッセージが折り返されて途切れないようにする。`cargo test` の `ui::widgets::tests::terminal_pane_widths_leave_chat_room_on_narrow_windows` で 640〜1280pt の幅でチャット欄に 280pt 以上残ることを検証する
- コンテキスト圧縮: 2ターン分の会話で `compact-context` を押すと「会話の要約」カードと Mock の要約が表示され、古いメッセージが履歴から消えて直近のメッセージが残る（要約・ユーザーメッセージ・エージェント応答はいずれも折りたたまれず表示される）。会話が短いときに押すと「エラー: 圧縮できる会話がありません。」を表示する
- スラッシュコマンド: 会話が短い状態で入力欄に `/compact` を入力して送信すると「エラー: 圧縮できる会話がありません。」を表示して入力欄が空になる。2ターン分の会話後に `/` を入力すると `slash-command-candidates` パネルに `/compact` と `/exit` の候補（`slash-candidate-compact` / `slash-candidate-exit`）と「↑↓ 選択 / Enter・Tab 決定」が表示され、さらに文字を入力すると前方一致で絞り込まれ、候補を押すと入力欄にコマンドが入って候補が消える。`/` の状態で ↓ → Enter で `/exit`、Tab で先頭の `/compact`、↑ → Tab で末尾の `/exit` が補完され（候補が消え、まだ送信されない）、文字を足して絞り込むとハイライトが先頭に戻る。`/compact` を送信すると `compact-context` と同じ要約カードが表示され、`/compact` は会話に追加されず入力欄が空になる。入力欄に `/exit` を入力して送信するとアプリが終了する（`app.quit()` が true。デスクトップのウィンドウを持つ開き方 `{ ...WINDOW, platform: "windows" }` で検証する）
- `@` メンション: ワークスペースに `README.md` と `.agents/skills/alpha-skill/SKILL.md` を置いて開くと、入力欄に `@` を入力した時点で `mention-candidates` パネルが開き（`@/README.md` はまだ出ない）、`@/` に続けて `README` と入力すると `mention-candidate-README.md` だけが表示される（`@/` はファイルのみ、`@name` はスキルのみ）。候補を押すと入力欄が `@/README.md ` になりパネルが閉じ、送信はされない。続けて `@` を入力すると `mention-candidate-alpha-skill`（説明「Alpha skill for tests」付き）が表示され、Enter で `@/README.md @alpha-skill ` に補完される。送信するとユーザーメッセージのバブルに `@/README.md` と `@alpha-skill` の添付行（`message-attachment`）が表示される
- 自動圧縮設定: 設定の「全般」タブに `toggle-auto-compact`（既定オン）があり、オフに切り替えて設定を閉じ再度開いてもオフが保持され、オンに戻せる
- コンテキスト上限設定: 設定の「全般」タブの `context-limit-input` に初期値 `128000` と「現在の上限: 128k トークン」が表示され、`256k` を入力して Enter / フォーカスアウトすると `256000` に正規化されて保存される。設定を閉じると右レビューペイン下部の `context-usage` が「推定 X / 256k トークン」になり、`context-usage-summary` より下に配置された `context-limit-main-input` の値も `256000` になる。メイン画面側の `context-limit-main-input` で `512k` を入力して Enter / フォーカスアウトすると `512000` に正規化され、表示が「推定 X / 512k トークン」に更新される。設定を開き直しても `512000` が保持され、`0` など不正値は無効表示になり、確定すると保存済みの値へ戻る
- テーマ切替: `theme-select` で `システム` / `ライト` / `ダーク` を選ぶと設定フルページの背景色（`viewStyle`）が即時に変わり、閉じて開き直しても保持される。`システム` では OS の外観（`colorScheme` / `app.setColorScheme`）に追従する
- 送信キーと改行: 既定の「Enterで送信（デフォルト）」で `app.keyboard.press("shift+enter")` が入力欄に改行を挿入し、`app.keyboard.press("enter")` が送信する。設定を「Enter+Ctrlで送信」に切り替えると設定を閉じて開き直しても保持され、Enter は改行・`app.keyboard.press("ctrl+enter")` が送信になる。Enter に戻すと再び Enter で送信する。TUI（`Idiom::Terminal`）では `SendKey::effective(true)` が常に `Enter` を返し、「Enter+Ctrlで送信」は selected にならず disabled 表示になる（単体テスト `settings.rs` で `available_in_terminal` / `effective` を検証）
- 送信キー設定: `send-key-trigger` のドロップダウンに「Enterで送信（デフォルト）」と「Enter+Ctrlで送信」が並び、選択が `settings.json` の `send_key` に保存される
- プロバイダー（設定の「プロバイダー」タブ内）: genai のプロバイダー一覧（`provider-openai` など）と環境変数ヒントが表示され、旧登録ダイアログ・プリセットが無いこと。API キー入力欄に値を入力すると自動で有効になり、プロバイダーを押すとカード内に選択中のモデルを表示するモデルドロップダウンが出る（モデル未選択時はトリガーが空）。ドロップダウンを開いてモックのモデル一覧から選ぶとチャットの選択に反映されること。入力した API キーと有効状態が設定を開き直しても保持されること。2つ目のプロバイダー（OpenAIResp）を有効にしてチャットのモデル選択から切り替えられること
- プロバイダーの検索: 設定の「プロバイダー」タブの `provider-search-input` に文字を入力すると、プロバイダー表示名・アダプターキー・環境変数名で一覧が絞り込まれ（大文字小文字を無視した部分一致）、一致が無いときは「一致するプロバイダーがありません」を表示する。入力欄は全文を保持し、設定フルページを開き直すと空に戻る
- プロバイダーのオン/オフ: 各プロバイダーカードの `toggle-provider-{key}`（例: `toggle-provider-openai` / `toggle-provider-openai_resp`）でオン/オフを切り替える。選択中のプロバイダーをオフにすると選択が解除され、チャットのモデル選択・全般タブのミニモデル選択からそのプロバイダーが消える。非選択のプロバイダーをオフにしても現在の選択は維持され、オンに戻すと再び選択肢に現れる。全プロバイダーがオフになるとチャットのモデル選択は非表示になる
- モデル切替（入力欄の下）: 有効なプロバイダーのモデルをプロバイダーごとにグループ表示し（OpenAI / OpenAIResp）、ドロップダウンからプロバイダー・モデルを切り替えると設定の選択中プロバイダーのカードに反映される。選択中ラベルの文字数に応じて選択エリアの幅が変わる。有効なプロバイダーが無いときは非表示
- モデルの文字絞り込み: チャットのモデル選択（`chat-model-search`）、設定「全般」のタイトル生成モデル（`title-model-search`）・承認判定モデル（`judge-model-search`）、プロバイダーカード内のモデルドロップダウン（`provider-model-search`）に文字を入力すると、モデル名の部分一致で選択肢が絞り込まれ、一致が無いときは「一致するモデルがありません」を表示する。チャットの検索欄は開き直すと空に戻る
- Action/Chat モード切替: 入力欄・送信ボタンの下の段でモデル選択の左隣にあるトグルを使い、Chat に切り替えるとツールなしで応答し（提案なし）、Action に戻すと提案が再開される
- 承認ポリシー切替: `自動判断` で判定モデル未設定時は手動確認にフォールバックし、`フルアクセス` では提案が即時承認されてファイルが書き込まれる（承認待ち UI は出ない）
- 送信/停止ボタンの排他切替
- セッション一覧（サイドバー）: ワークスペースを開くとセッションが作られてフォルダ名が表示される、最初のメッセージがタイトルになる、「新しい会話」で同フォルダにセッションが増える、セッション選択で会話・提案・ワークスペースが復元される、別フォルダを開くと新セッション・同じフォルダを開き直すと既存セッションが選ばれる
- セッション削除: `delete-session-{index}` で確認ダイアログ（`confirm-delete-session-dialog`）が開き、キャンセルで残る。確定で非アクティブセッションを削除してもアクティブは維持され、アクティブセッションを削除すると残っているセッションへ切り替わって会話・ワークスペースが復元される。最後のセッションを削除すると「まだセッションがありません」・空スレッド・ワークスペース欄クリアになる
- サイドバーの整理: 「状態」「待機中」や「開いているフォルダ:」の行が表示されず、ワークスペース欄の入力値にパスが反映される
- 停止時の提案拒否、新しい会話、ワークスペース未選択エラー

プロバイダ系の操作は `open-settings-dialog` → `settings-tab-providers` の後に行う。テストを追加するときは、設定フルページが開いている間はワークスペース/サイドバーが描画されない前提に注意すること（設定操作は設定ページ内の test_id で行い、終わったら `close-settings-dialog` で戻る）。

### テスト環境の注意点

- ヘッドレスの既定ビューポートはスマホサイズ（390×844）なので、`open(".", { width: 1280, height: 800 })` でデスクトップサイズを指定する
- `nsh.json` の `capabilities`（`homeDir` と `${homeDir}` の fs read/write）は `App.test.tsx` が `fs/promises` で一時ワークスペースを作るためのもの。`windows: true` は `nsh run` のデスクトップ実行で `app_window()` のウィンドウを開くためのもの（ヘッドレスではデスクトップ判定にならないためゲートされない）。`application: true` は入力欄の `/exit` が呼ぶ `nsh_core::element::desktop::quit()` の許可に必要。`openUrl: { schemes: ["https"] }` は「情報」タブのリンクを開くためのもの、`clipboard: true` はチャットのコピー（`set_clipboard_text`）のためのもの。Rust 側のファイルアクセスは capability の対象外（ゲートされない）
- ヘッドレスの `open(".", { width, height })` は既定プラットフォームが iOS 扱いでデスクトップのウィンドウを持たないため、`app.quit()` を検証する `/exit` テストだけは `{ ...WINDOW, platform: "windows" }` で開く
- `data_dir()` はヘッドレスでは `None` なので、セッション/`settings.json`/`system_prompt.json` の永続化はテストに影響しない（設定はヘッドレスではインメモリのシグナルとして保持される）
- ヘッドレスの既定は Mock（`selected_provider = None` + `mock_available`）で、既定モードは Action、既定承認ポリシーは Manual。環境変数に `OPENAI_API_KEY` があっても Mock 前提の既存テストは影響を受けない（ヘッドレスでは環境変数によるプロバイダーの自動有効化を無視し、上書きキー入力時のみ有効にする）
- ヘッドレスではモデル一覧取得もネットワークを使わず、`mock_provider_models` の決定的な一覧（OpenAI: `gpt-4o-mini` / `gpt-4o` / `o3-mini`、OpenAIResp: `gpt-5-mini` / `gpt-5` など）を使う。実プロバイダーを選択した E2E はモデル選択・表示のみを確認し、送信は行わない
- ヘッドレスの Mock ではコンテキスト圧縮もネットワークなしで決定的に成功する（`auto_compact` の既定はオン。通常の E2E は使用率が 80% 未満なので自動圧縮は発火しない）
- 実プロバイダ送信時のみ `~/.agents/skills` とワークスペースの `.agents/skills` が読まれる（Mock はプロンプトやスキルを使わない）。スキル探索は `skills.rs` の単体テストで一時フォルダを使って検証する
- ヘッドレスでは MCP サーバーもモック接続になり、実プロセス起動・HTTP 接続は行わない。`data_dir()` が `None` のとき `McpManager` は有効な設定サーバーを即座に接続済みにしてモックツール `echo` を1件公開し、`call_tool("echo")` は `MCP echo from {server}: {text}` を返す。設定は `Controller::mcp_servers` のインメモリ状態として保持され、設定フルページを閉じて開き直しても残る

## Mock プロバイダ（決定論的・ヘッドレステスト専用）

`agent/mock.rs` の `MockProvider` は `data_dir() == None` のヘッドレス実行でだけ有効（`Controller::mock_available`）。実アプリでは使われず、プロバイダー未選択・モデル未選択のまま送信するとエラーになる。以下の応答を返す:

- ユーザー発言（「コマンド」を含まない）→ `hello.txt` の作成を提案（`write_file`）
- ユーザー発言（「コマンド」を含む）→ `echo mock-command-ok` の実行を提案（`run_command`）
- ユーザー発言（「検索」を含む）→ `search_files` を `{ "pattern": "Search Target" }` で呼び、ツール結果が返ると「検索しました。完了です。」を返す
- ユーザー発言（「MCP」を含む）→ `mcp__mock__echo` を `{ "text": "hello mcp" }` で呼ぶ提案（`MockProvider` は Action モード時のみ）
- コンテキスト圧縮（手動・自動）→ ネットワークを使わず「（Mock の要約）これまでの会話の要約です。」を返す
- Chat モードのユーザー発言 → ツール呼び出しをせず「了解しました。 Chat モードのためツールは使用しません。」を返して完了
- ツール結果 → 完了メッセージ
  - `Applied` で始まる → 「変更を適用しました。完了です。」
  - `Command finished` で始まる → 「コマンドを実行しました。完了です。」
  - `MCP tool finished` で始まる → 「MCP ツールを実行しました。完了です。」
  - `MCP tool failed` で始まる → 「MCP ツールの実行に失敗しました。」
  - `Rejected` / `Cancelled` で `MCP` を含む → 「MCP ツールは実行しませんでした。」
  - その他 → 「変更は適用しませんでした。」

## test_id 一覧（`id:` セレクタ）

- サイドバー: `workspace-input`（パスを直接編集し Enter = `on_submit` で適用。「開く」ボタンは無い）、`pick-folder`（フォルダ選択ダイアログ）、`session-{index}`（セッション一覧、0始まり・新しい順）、`delete-session-{index}`（セッション削除ボタン）、`open-settings-dialog`（サイドバー最下部に固定）
- 設定フルページ: `settings-dialog`（フルページのルート、互換のため旧名）, `settings-content`（右側のスクロール領域）, `close-settings-dialog`（「戻る」）, タブ `settings-tab-general` / `settings-tab-providers` / `settings-tab-mcp` / `settings-tab-system-prompt` / `settings-tab-skills` / `settings-tab-about`（`nsh_base` の `Tabs` / `Tab`）
- MCP（「MCP」タブ内）: 検索テンプレートカード（アコーディオン）`mcp-search-templates`, トグル `mcp-search-templates-toggle`, 通常追加フォーム `mcp-add-server-form`, 検索テンプレート `mcp-template-tavily`, `mcp-template-exa`, `mcp-template-brave`, `mcp-template-perplexity`, `mcp-name-input`, `mcp-transport-stdio`, `mcp-transport-http`, `mcp-command-input`, `mcp-args-input`, `mcp-env-input`, `mcp-url-input`, `mcp-headers-input`, `add-mcp-server`, クリアボタン `clear-mcp-draft`, エラー表示 `mcp-error`, 検索欄 `mcp-search-input`, カテゴリ `mcp-search-providers`（検索プロバイダー）/ `mcp-mcp-list`（MCP一覧）, `mcp-server-{index}`（登録順、0始まり）, `toggle-mcp-server-{index}`, `edit-mcp-server-{index}`, `remove-mcp-server-{index}`, 編集モーダル `edit-mcp-server-dialog`, `close-edit-mcp-server`, `mcp-edit-name-input`, `mcp-edit-transport-stdio`, `mcp-edit-transport-http`, `mcp-edit-command-input`, `mcp-edit-args-input`, `mcp-edit-env-input`, `mcp-edit-url-input`, `mcp-edit-headers-input`, `mcp-edit-error`, `cancel-edit-mcp-server`, `save-edit-mcp-server`
- スキル（「スキル」タブ内）: `toggle-skill-{name}`（認識しているスキルのオン/オフ、`name` はスキル名）
- 情報（「情報」タブ内）: `about-app-name`, `about-version`, `about-author`, `about-author-url`（`https://hapichan.dev`）, `about-repository-link`（`https://github.com/fhrk-78/harness`）
- セッションタイトル生成モデル（「全般」タブ内）: `title-model-select`, `title-model-trigger`, 検索欄 `title-model-search`、承認判定モデル: `judge-model-select`, `judge-model-trigger`, 検索欄 `judge-model-search`、テーマ: `theme-select`, `theme-trigger`、コンテキスト上限: `context-limit-input`、送信キー: `send-key-select`, `send-key-trigger`（選択肢の「使用しない（先頭のメッセージから生成）」「未設定（手動承認へフォールバック）」は `role:option[...]` で選べる）、自動圧縮: `toggle-auto-compact`
- システムプロンプト（「システムプロンプト」タブ内）: `toggle-default-segment-{id}`（デフォルトセグメントのオン/オフ。`id` は `role` / `edit-approval` / `read-before-edit` / `command-approval` / `nyan`）、`system-prompt-title-input`, `system-prompt-content-input`, `add-system-prompt-segment`, `toggle-system-prompt-segment-{index}`, `remove-system-prompt-segment-{index}`（追加済みセグメント、0始まり）
- プロバイダー（「プロバイダー」タブ内）: `provider-search-input`（プロバイダー表示名・アダプターキー・環境変数名で一覧を絞り込み）、`provider-{key}`（genai プロバイダーのカード/選択ボタン、`key` は `AdapterKind::as_lower_str()` 例: `provider-openai`, `provider-openai_resp`, `provider-anthropic`, `provider-groq`, `provider-xai`, `provider-open_router`, `provider-ollama`, `provider-opencode_go`）、`toggle-provider-{key}`（オン/オフ）、`provider-key-input-{key}`（API キー上書き）、選択中カード内のモデルドロップダウン `provider-model-select`（トリガー `provider-model-trigger`、検索欄 `provider-model-search`）
- 削除確認ダイアログ（セッション）: `confirm-delete-session-dialog`, キャンセル `cancel-delete-session`、確定 `confirm-delete-session`, 閉じる `close-confirm-delete-session`
- チャット・レビュー: `message-input`, `send`, `stop`, `new-conversation`, `approve`, `reject`、スラッシュコマンド候補パネル `slash-command-candidates` と候補ボタン `slash-candidate-compact` / `slash-candidate-exit`、`@` メンション候補パネル `mention-candidates` と候補ボタン `mention-candidate-{name}`（`name` は `@/` を除いたファイルパスまたはスキル名。例: `mention-candidate-README.md`, `mention-candidate-nsh-gui`）、送信済みメッセージの添付行 `message-attachment`、スレッドのアコーディオン `chat-thread-accordion`、メッセージ本文 `chat-message-{index}`、メッセージコピー `copy-message-{index}`（会話配列の index、ユーザー/AI 本文のあるメッセージのみ、各メッセージの下）、コピー通知 `copy-notice`（画面上部に数秒だけ表示）、ツール呼び出し・結果の折りたたみ `toggle-tool-calls-{index}`（一続きのツール実行の先頭メッセージの index をキーに、連続する複数ステップの呼び出しと結果をまとめて1つのアコーディオンに格納）、モデル選択 `chat-model-select`（トリガー `chat-model-trigger`、検索欄 `chat-model-search`、選択肢は `role:combobox` から開き、グループ見出しはプロバイダ名）、Action/Chat 切替 `chat-mode-toggle` / `chat-mode-action` / `chat-mode-chat`、承認ポリシー `approval-policy-select`（トリガー `approval-policy-trigger`）、コンテキスト使用量フッター `context-usage`、使用量サマリー `context-usage-summary`、メイン画面のコンテキスト上限入力 `context-limit-main-input`、手動圧縮ボタン `compact-context`
- レイアウト検証用: `open-settings-dialog`（E2E でウィンドウ下端付近にあることを検証）
