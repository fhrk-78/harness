# UI・アイコン・コンポーネント

UI を変更する際の作業手順・デザインの基準・コードレシピは、リポジトリ内スキル `.agents/skills/nsh-gui/SKILL.md` にまとめている。

## 画面構成

`src/ui/mod.rs` の `shell(ctrl)` が全体を組み立てる。

- **左サイドバー**（`sidebar.rs`）: 上部のスクロール領域にワークスペース入力・**セッション一覧**・エラー（あるときだけ）、**一番下に固定した「設定」ボタン**（`open-settings-dialog`）。「状態」セクションと「開いているフォルダ:」の補足行は置かない。プロバイダ系の設定も置かない
- **中央チャット欄**（`chat.rs`）: ヘッダー（承認待ち件数・「新しい会話」）、スレッド（自動スクロール、全体が `selectable` でドラッグ選択可能、ユーザー/AI メッセージの下にコピーボタン `copy-message-{index}`）、メッセージ描画、コンポーザー（上段: 入力欄・送信/停止ボタン、下段: Action/Chat 切替・承認ポリシー・モデル選択）
- **右レビューペイン**（`review.rs`）: 最初の `Pending` 提案（ファイル差分は `DiffView`、コマンドは `$ command`）、承認/拒否ボタン、決定済み提案の履歴、最下部に固定したコンテキスト使用量フッター（推定）
- **設定フルページ**（`settings_dialog.rs` / `providers_panel.rs` / `mcp_panel.rs`）: サイドバー下部の設定ボタンで開き、`show_settings` が true の間はワークスペース（サイドバー + チャット + レビュー）を置き換えて画面全体に表示する。ヘッダー（`Settings`、「設定」、右に `close-settings-dialog` の `ArrowLeft`「戻る」ボタン）と本文（左に `nsh_base` の `Tabs` / `Tab` を使った縦タブ、右に `TabPanel` ロールのスクロール領域）を持つ。タブは `tabs().orientation(Axis::Vertical)` で、`indicator_style` の primary のスライディングインジケータが選択タブの背後を覆い、選択タブの文字色は primary_foreground。上下キー・Home/End のフォーカス移動は `Tabs` 標準の挙動。タブは「全般」（`settings-tab-general`、テーマのドロップダウン `theme-select`、文字絞り込み付きのセッションタイトル生成用・承認判定用ミニモデル選択 `title-model-select` / `judge-model-select`、送信キーのドロップダウン `send-key-select`、自動圧縮のオン/オフ `toggle-auto-compact`）、「プロバイダー」（`settings-tab-providers`、genai のプロバイダー一覧とオン/オフ `toggle-provider-{key}`・API キー上書き `provider-key-input-{key}`・選択中プロバイダーのカード内の検索付きモデルドロップダウン `provider-model-select` / `provider-model-trigger` / `provider-model-search`）、「MCP」（`settings-tab-mcp`、外部 MCP サーバーの一覧・オン/オフ・削除、接続状態と検出ツール、stdio / Streamable HTTP の追加フォーム）、「システムプロンプト」（`settings-tab-system-prompt`、デフォルトセグメントのオン/オフ、タイトル・内容付き追加セグメントの追加・一覧・オン/オフ・削除）、「スキル」（`settings-tab-skills`、現在認識しているスキルの一覧とオン/オフ `toggle-skill-{name}`）、「情報」（`settings-tab-about`、アプリ名・バージョン・作者・外部リンク）を切り替える。ルートの test_id は既存テストとの互換のため `settings-dialog` のまま
- **モーダル**（`sidebar.rs`）: セッション削除確認ダイアログ（App ルートの子として `when` で表示）

### 各領域の挙動

- ワークスペース: `workspace-input` にパスを直接入力して **Enter**（`on_submit`）で適用する。「開く」ボタンは無い。右のフォルダアイコン（`pick-folder`）はシステムのフォルダ選択ダイアログを開く。開いたフォルダのパスは入力欄に反映されるだけで、下に補足行は出さない
- チャットの選択とコピー: スレッドの内容を `view().selectable(true)` で囲み、ユーザーメッセージ（`Text`）と AI の Markdown 返信（`TextView`）をまたいでドラッグ選択・Ctrl+C などでコピーできる（クリップボード書き込みには `nsh.json` の `capabilities.clipboard: true` が必要だが、選択コピーはプラットフォームのクリップボードを使う）。各ユーザーメッセージ（`chat-message-{index}`）と本文のある AI メッセージには、メッセージの**下**にアイコンボタン `copy-message-{index}`（`Tabler::Copy`、`index` は会話配列の 0 始まりの位置、accessibility label は「ユーザーメッセージをコピー」「AI のメッセージをコピー」）を置き、`Controller::copy_message` がそのメッセージ本文だけをクリップボードへコピーする（ユーザーは右寄せ、AI は左寄せ）。ツール結果・要約にはコピーボタンを付けない。ヘッダーにはコピーボタンを置かない。コピーボタンを横に並べるレイアウトはメッセージ本文の折り返しを壊すため、必ずメッセージの下に置くこと
- エラー: `error` シグナルに値があるときだけ、サイドバー本文の末尾に `エラー: ...` を destructive 色で表示する（「状態」の見出しや待機中表示は無い）
- セッション一覧: サイドバーの「セッション」セクションに `session-{index}`（0始まり、新しい順）の行を並べる。各行はタイトル（設定の「全般」タブでミニモデルを指定した場合は生成されたタイトル、未設定・失敗時は最初のユーザーメッセージ由来、無ければ「新しい会話」）とワークスペースのフォルダ名を表示し、選択中は primary 背景＋primary_foreground、非選択は card 背景＋border＋foreground。クリックで `select_session(id)` がそのセッションのワークスペース・会話・提案・プロバイダ/モデルを復元する。各 `session-{index}` の右隣に削除ボタン `delete-session-{index}`（`Tabler::Trash`、accessibility label「セッションを削除」）を置き、押すと `confirm-delete-session-dialog`（`cancel-delete-session` / `confirm-delete-session` / `close-confirm-delete-session`）を開く。確定するとセッションをストアと保存先から削除し、非アクティブならアクティブを維持、アクティブなら削除位置に最も近い残存セッションへ切替、残りが無ければセッションなし・ワークスペース未選択・空スレッドにする。セッションが無いときは「まだセッションがありません」
- セッションの作成・切替: ワークスペースを開くと、そのフォルダに紐づく既存セッションがあればそれを開き、無ければ新しいセッションを作る（`session-0` として先頭に追加）。チャットヘッダーの「新しい会話」（`new-conversation`）は同じフォルダに新しい空セッションを作る（現在のセッションが空なら何もしない）
- 設定: サイドバー下部の `open-settings-dialog` で設定フルページを開く。`open_settings()` は毎回「全般」タブから開き、`settings_tab` シグナルでタブを切り替える。`shell()` は `show_settings` に応じて `settings_page` とワークスペースレイアウト（`app_layout`）を `dynamic` で切り替える。ページは `test_id("settings-dialog")` で `flex_1().min_h_0().w_full().flex_col()`、ヘッダーの下は `flex_1().min_h_0().w_full().flex_row()`。左に幅 220 の card 背景のナビゲーション列（`border_r_1`、`ListDetails`「カテゴリ」見出し、`Tabs` の縦タブ）、右に `flex_1().min_w_0().min_h_0().h_full().flex_col().role(AccessibilityRole::TabPanel)` があり、中に `scroll().test_id("settings-content").flex_1().min_h_0().w_full()` を置く。スクロール内容は `items_center().p_6()` で中央寄せし、内側を `max_w(px(760.0)).flex_col().gap_4()` にして広いウィンドウでも行長が伸びすぎないようにする。設定ページ表示中はサイドバーやワークスペースの入力欄は表示されない（閉じると元のワークスペース表示に戻る）
- テーマ（「全般」タブ内）: `theme-select`（トリガーは `theme-trigger`、`Tabler::SunMoon` と現在のラベル表示）で `システム` / `ライト` / `ダーク` を選ぶ。`Controller::select_theme_mode` が `nsh_core::element::set_color_scheme` で即時反映し、`settings.json` の `theme_mode` に保存する。保存値は `Controller::new` でも適用する。`システム` は OS のライト/ダーク設定に従い、`ライト`/`ダーク` は固定。全画面は NSH テーマトークン（`theme()`）で描画しているため、`AdaptiveColor` の light/dark 値が切り替わる
- 送信キー（「全般」タブ内）: `send-key-select`（トリガーは `send-key-trigger`、`Tabler::Keyboard` と現在のラベル表示）で `Enterで送信（デフォルト）` と `Enter+Ctrlで送信` を切り替える。選択は `settings.json` の `send_key` に保存され、`Controller::select_send_key` が更新する。どちらの設定でも Shift+Enter は改行。`Enter+Ctrlで送信` ではメッセージ入力欄にフォーカスがある間だけ `Ctrl+Enter` のキーバインド（`on_key_with("ctrl+enter", When::Always)`）が送信を処理し、入力欄の `submit_behavior` は `Newline` になる。`Enterで送信（デフォルト）` では `submit_behavior` が `Submit` で Enter（および Ctrl+Enter）が送信、Shift+Enter が改行になる
- セッションタイトル（「全般」タブ内）: `title-model-select`（トリガーは `title-model-trigger`）でタイトル生成用のミニモデルを選ぶ。先頭に「使用しない（先頭のメッセージから生成）」、続いてオンの genai プロバイダーごとにグループ化したモデルを並べる。選択中は `プロバイダー表示名 / モデル`、未設定時は「使用しない（先頭のメッセージから生成）」を表示し、選択は `settings.json` に保存される。ドロップダウン上部の検索欄（`title-model-search`、placeholder「モデルを検索」）に入力するとモデル名で大文字小文字を無視して部分一致絞り込みでき、一致が無いときは「一致するモデルがありません」を表示する
- 承認判定モデル（「全般」タブ内）: `judge-model-select`（トリガーは `judge-model-trigger`）で「自動判断」の承認ポリシー用ミニモデルを選ぶ。先頭に「未設定（手動承認へフォールバック）」、続いてオンの genai プロバイダーごとのモデルを表示し、選択中は `プロバイダー表示名 / モデル` を表示する。選択は `settings.json` に保存される。検索欄（`judge-model-search`）で `title-model-select` と同様に文字絞り込みできる
- プロバイダー（「プロバイダー」タブ内）: genai の `AdapterKind::all()` を `provider-{key}` のカードとして並べる（`key` は `AdapterKind::as_lower_str()`、例: `openai`, `openai_resp`, `anthropic`, `groq`, `xai`, `open_router`, `ollama`, `opencode_go`）。一覧の上に検索欄 `provider-search-input`（placeholder「プロバイダーを検索…」）があり、プロバイダー表示名・アダプターキー・環境変数名で大文字小文字を無視して部分一致絞り込みする（一致なしは「一致するプロバイダーがありません」）。検索は設定フルページを開くたびに空へ戻る。各カードは左にプロバイダーボタン（`Tabler::Api`、ラベルと「環境変数: `...`」または「APIキー不要（ローカル）」のヒント）、右にオン/オフボタン `toggle-provider-{key}`（`Tabler::Check`/`X` と「オン」「オフ」）、下に API キー上書き入力 `provider-key-input-{key}`、その下に読み込み中/取得エラー表示を置く。オンのプロバイダーは card 背景、オフは muted 背景・muted_foreground になる。選択中のプロバイダー（`selected_provider` が一致）は primary 背景＋primary_foreground で、そのカード内だけモデルドロップダウン（`モデル（{表示名}）`・`provider-model-select` / `provider-model-trigger` / `provider-model-search`）を表示する。モデル未選択時はトリガーが空文字になる。ヘッドレステストでは全プロバイダーが既定オフで、モデル一覧はプロバイダーごとの決定的なモック一覧になる。API キーを入力すると自動で有効になり、フォーカスが外れたとき・Enter・カード選択時にモデル一覧を取得する。選択中のプロバイダーをオフにすると未選択になる
- 有効なプロバイダーは `settings.json` の `provider_api_keys` / `provider_enabled` と環境変数から決まり、オフのプロバイダーはモデル選択肢・ミニモデル選択・送信から除外される。組み込み Mock はヘッドレステストで未選択時の送信にだけ使われ、設定一覧には表示しない
- モデル（選択中プロバイダーのカード内）: `provider-model-select`（トリガーは `provider-model-trigger`）の検索付きドロップダウンでモデルを選び、選ぶと `select_model` が切り替える。ポップアップ上部の検索欄 `provider-model-search`（placeholder「モデルを検索」）に入力するとモデル名を大文字小文字を無視して部分一致絞り込みでき、一致が無ければ「一致するモデルがありません」を表示する。トリガーは選択中のモデル名だけを表示し、モデル未選択時は空文字（プレースホルダなし）にする。読み込み中は「モデルを読み込み中…」、空なら「モデルがありません」を表示する
- MCP（「MCP」タブ内、`src/ui/mcp_panel.rs`）: 「MCP サーバー」見出しと説明文の下に、登録済みサーバーを登録順のカード（`mcp-server-{index}`、index は 0 始まり）で並べる。サーバーが無いときは「MCP サーバーは登録されていません。」。各カードは `Tabler::PlugConnected` とサーバー名、接続方式の要約（`stdio: コマンド 引数...` / `Streamable HTTP: URL`）、状態（オフ / 未接続 / 接続中… / 接続済み（N ツール） / 接続エラー: ...）、オン/オフボタン `toggle-mcp-server-{index}`、削除ボタン `remove-mcp-server-{index}`（`Tabler::Trash`、accessibility label「削除」）を表示する。有効中は card 背景、オフは muted 背景・muted_foreground。有効かつ接続済みなら検出ツール名と説明を muted 背景の枠内に並べる。タブ下部の追加フォームは `mcp-name-input`、接続方式切替 `mcp-transport-stdio`（`Terminal`、「stdio」）/ `mcp-transport-http`（`World`、「Streamable HTTP」。選択中は primary 背景＋primary_foreground）、stdio 選択時は `mcp-command-input`（コマンド）と `mcp-args-input`（引数・空白区切り）、HTTP 選択時は `mcp-url-input`（URL）、追加ボタン `add-mcp-server`（`Plus`、「追加」）。追加成功でドラフトを空にして stdio に戻す。入力欄は `dynamic` の外（または接続方式の `when` 内）に置き、1文字ごとの再構築を避ける。サーバーの実体・承認フローは [mcp.md](mcp.md) を参照
- モデル（入力欄の下）: 有効でモデルを取得済みの genai プロバイダーのモデルを `chat-model-select`（トリガーは `chat-model-trigger`）のドロップダウンで選び、クリックでプロバイダーとモデルをまとめて切替（`select_provider_model`）。コンポーザーは2段構成で、上段が `入力欄 → 送信/停止`、下段が `Action/Chat 切替 → 承認ポリシー → モデル選択`。モデル選択は文字入力欄・送信ボタンの下の行で、承認ポリシーの右隣に並ぶ。先頭に有効かつモデル取得済みのプロバイダーが無い（全プロバイダーがオフ・モデル未取得等）場合は非表示。設定フルページ側のプロバイダー選択・モデル切替と同期し、選択はセッションに保存される。トリガーは `プロバイダー表示名 / モデル`（未選択時は「モデルを選択」）を表示し、幅は文字数に応じて可変（ASCII は半角寄りで計算し 128〜280px に収める）。選択肢はプロバイダー名（`AdapterKind::as_str()`）のグループ見出し（`render_group`）でグルーピングし、ポップアップは `theme().popover` 背景・`border` 枠の不透明なパネルで、選択肢の長さに応じた最小幅（160〜320px）を確保する。ドロップダウン上部の検索欄（`chat-model-search`、placeholder「モデルを検索」）に入力するとモデル名で部分一致絞り込みでき、一致が無いときは「一致するモデルがありません」を表示する
- Action / Chat モード（入力欄・送信ボタンの下の段・承認ポリシーの左隣）: `chat-mode-toggle` 内に `chat-mode-action` / `chat-mode-chat` ボタンを並べ、選択中は primary 背景＋primary_foreground、非選択は card 背景＋muted_foreground。Action（既定）はツールカタログ付き、Chat はツールを与えない通常チャットで、切替は `select_mode` がセッションに保存する。Chat モードでは `CHAT_MODE_SEGMENT` を使い、スキルカタログ・ツール用デフォルトセグメント・ツール定義を送らない（設定の「システムプロンプト」タブで追加したユーザーセグメントと `AGENTS.md` は引き続き含む）
- 承認ポリシー（入力欄・送信ボタンの下の段、Action/Chat 切替とモデル選択の間）: `approval-policy-select`（トリガーは `approval-policy-trigger`）のドロップダウンで `手動承認`（既定）・`自動判断`・`フルアクセス` を選ぶ。選択中は ShieldCheck アイコンと現在のラベルを表示し、幅はラベルの文字数に応じて 112〜160px で変わる。切替は `select_approval_policy` がセッションに保存する。`自動判断` は設定の承認判定モデルが提案を low / medium / high で判定し low のみ自動承認、中・高リスクや失敗・未設定時は手動確認に残る。`フルアクセス` は全提案を即時承認する。ポップアップは `theme().popover` 背景の不透明なパネル
- システムプロンプト（「システムプロンプト」タブ内）: デフォルトセグメント（基本の役割・ファイル変更の承認・編集前の確認・コマンド実行の承認）をタイトル・内容付きで並べ、`toggle-default-segment-{id}` でオン/オフを切り替える。追加セグメントは `system-prompt-title-input`（タイトル）と `system-prompt-content-input`（内容、複数行入力）の両方を入力して `add-system-prompt-segment` で追加する（空入力は無視）。追加済みはタイトル・内容と `toggle-system-prompt-segment-{index}`（オン/オフ）・`remove-system-prompt-segment-{index}`（削除）を表示し、有効時は `card`、無効時は `muted` 背景になる。デフォルトセグメントのオン/オフ状態と追加セグメントのタイトル・内容は `system_prompt.json` に保存され、有効なデフォルトセグメント → 有効な追加セグメントの順でプロンプトに連結される。追加が空のときは「追加されたセグメントはありません。「Reply in the user's language」や「Don't ask too much」などを追加できます。」を表示する
- コンテキスト使用量（右レビューペイン最下部）: `context-usage` フッターに「コンテキスト」ラベル・割合（例: `2%`）・プログレスバー・「推定 X / 128k トークン」を表示する。システムプロンプト分（有効なセグメント + `AGENTS.md` + スキルカタログ + ツール定義）はワークスペースやプロンプト設定が変わったときに、会話分はメッセージ更新ごとに再計算する。90% 以上は割合とバーの色を destructive にする。提案が無いときもフッターが最下部に来るよう、提案領域は `flex_1` で伸びる
- スキル（「スキル」タブ内）: 現在のワークスペースで認識しているスキル（`~/.agents/skills/<name>/SKILL.md` とワークスペースの `.agents/skills/<name>/SKILL.md`。ワークスペース側が同名のユーザースキルを上書き）を名前順に並べる。各行はスキル名・説明・`スコープ: ユーザー` / `スコープ: ワークスペース` とオン/オフボタン `toggle-skill-{name}`（`Tabler::Check`/`X` と「オン」「オフ」）を表示し、有効時は card 背景、無効時は muted 背景・muted_foreground になる。オフにしたスキル名は `settings.json` の `disabled_skills` に保存され、閉じて開き直しても保持される。オフのスキルは `# Skills` カタログから除外され、`read_skill` でも読めない（context 使用量の推定からも除外される）。スキルが無いときは「認識しているスキルはありません。~/.agents/skills やワークスペースの .agents/skills に <name>/SKILL.md を置くと表示されます。」を表示する
- 情報（「情報」タブ内）: アプリ情報カード（card 背景・border 枠・rounded_md）に、アプリ名 `fhrk-78/harness`（`about-app-name`）、バージョン（`about-version`、`env!("CARGO_PKG_VERSION")` で `Cargo.toml` の package version を表示）、作者 `春原はぴ`（`about-author`）、ウェブサイト `https://hapichan.dev`（`about-author-url`）、リポジトリ `https://github.com/fhrk-78/harness`（`about-repository-link`）を並べる。URL は `nsh_base` の `link` コンポーネントで、押すと `openUrl`（`nsh.json` の `capabilities.openUrl` で `https` を許可）により既定のブラウザで開く
- コンテキスト圧縮（右レビューペイン最下部）: 使用率の右に `compact-context` ボタン（`Tabler::Fold` + 「圧縮」、card 背景・border 枠・rounded_md・12pt）を置く。押すと `Controller::compact_context` が古い会話の要約を開始し、圧縮中はボタンが `Tabler::Fold` + 「圧縮中…」（muted_foreground）に変わる。チャット欄には圧縮結果が「会話の要約」カード（`Tabler::Fold` 見出し・border 枠・muted 背景・Markdown 本文）として表示され、古いメッセージはカードに置き換わる。圧縮できないときはエラーを表示する。設定の「全般」タブには `toggle-auto-compact`（`Tabler::Fold` 見出し・説明文・オン/オフボタン、既定オン）があり、オンなら使用率 80% 以上でターン終了後に自動圧縮する
- サイドバーは外側の `view()`（幅 280・高さ 100%）を `flex_col` にし、`scroll().flex_1().min_h_0()` の本文と、下部固定のフッター（`border_t_1` の区切り線付きの「設定」ボタン）を分けている
- コンポーザー: メッセージ入力欄は `multiline(true)` の複数行入力で、Shift+Enter で改行する。送信/停止は `busy` シグナルで排他切替する。`busy == false` のときだけ `send`（送信）、`busy == true`（応答待ち・承認待ち・コマンド実行中）のときだけ `stop`（停止）が描画される。Action/Chat 切替・承認ポリシーは下段に常に表示し、モデル選択は有効でモデル取得済みのプロバイダーがあるときだけ表示する
- モーダル: セッション削除確認は共通の `modal_frame` を使う。フェードイン（`ModalAnimation::Fade`）、半透明背景＋`backdrop_blur`、中央寄せ。設定はモーダルではなくフルページ（上記）にした。詳細は [providers.md](providers.md) の「ダイアログ UI の実装メモ」を参照

## アイコン（`nsh-icon-tabler` 0.2.5）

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

このリポジトリの `src/ui/widgets.rs` にあるヘルパー:

- `icon_label(glyph, label, color)` — アイコン＋ラベルを `gap_2` で並べ、両方に `text_color(color)` を適用する。ボタンの子にそのまま渡せる（例: `.child(icon_label(Tabler::Send, "送信", move || theme().primary_foreground))`）。色には `move || theme().xxx` のクロージャを渡す。
  - 戻り値は `impl IntoElement + use<T>`。シグネチャを変えるときは `use<T>` を外さないこと（`&format!(...)` のような一時文字列をラベルに渡すと借用エラーになるため）
- `label(glyph, text)` — サイドバー等の小見出し（14pt アイコン＋12pt semibold、muted 色）
- `tool_icon(name)` — ツール名 → アイコンの対応（`write_file` → `FilePlus`、`run_command` → `Terminal`、`read_skill` → `Book` など）。新しいツールを追加したらここにもアイコンを割り当てる

注意点:

- `icon()` は周囲の文字色を継承する。ボタン内でラベルだけに色を付けるとアイコンが別色になるため、`icon_label` か親の `.text_color(...)` でまとめて指定する
- アイコンはテキストノードを増やさないので、`App.test.tsx` の `text:` セレクタや `texts()` には影響しない
- 現在の使用箇所: サイドバー見出し（Robot / FolderOpen / Messages）と設定ボタン（Settings）、設定ページのヘッダー（Settings / ArrowLeft「戻る」）、タブ列の見出し（ListDetails）、設定タブ（Adjustments / Plug / PlugConnected / Message2 / Book / InfoCircle）、テーマ設定（SunMoon）、送信キー設定（Keyboard）、プロバイダー一覧の項目（Api）、MCP タブ（PlugConnected / Terminal / World / Plus / Trash）、モデル見出し・入力欄の下のモデル選択・タイトル生成モデル（Cpu / Sparkles / ChevronDown）、承認ポリシー・承認判定モデル（ShieldCheck）、コンテキスト圧縮のボタン・設定・要約カード（Fold）、システムプロンプトの追加・削除（Plus / Trash）、デフォルトセグメント見出し（ListDetails）、オン/オフ切替（Check / X）、フォルダ選択・送信・停止・新しい会話、チャット見出し（MessageDots）、レビュー見出し・コマンド・MCP 提案（FileDiff / Terminal / PlugConnected）、コンテキスト使用量（Gauge）、承認（Check）・拒否（X）、削除（Trash）、削除確認（AlertTriangle）、ツール呼び出しカード、履歴（History）
- テスト用の `test_id` 一覧は [testing.md](testing.md) を参照
