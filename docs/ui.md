# UI・アイコン・コンポーネント

UI を変更する際の作業手順・デザインの基準・コードレシピは、リポジトリ内スキル `.agents/skills/nsh-gui/SKILL.md` にまとめている。

## 画面構成

`src/ui/mod.rs` の `shell(ctrl)` が全体を組み立てる。

- **左サイドバー**（`sidebar.rs`）: 上部のスクロール領域にワークスペース入力・**セッション一覧**・エラー（あるときだけ）、**一番下に固定した「設定」ボタン**（`open-settings-dialog`）。「状態」セクションと「開いているフォルダ:」の補足行は置かない。プロバイダ系の設定も置かない
- **中央チャット欄**（`chat.rs`）: ヘッダー（承認待ち件数・「新しい会話」）、スレッド（自動スクロール）、メッセージ描画、コンポーザー（上段: 入力欄・送信/停止ボタン、下段: Action/Chat 切替・承認ポリシー・モデル選択）
- **右レビューペイン**（`review.rs`）: 最初の `Pending` 提案（ファイル差分は `DiffView`、コマンドは `$ command`）、承認/拒否ボタン、決定済み提案の履歴、最下部に固定したコンテキスト使用量フッター（推定）
- **設定モーダル**（`settings_dialog.rs`）: サイドバー下部の設定ボタンで開く。「全般」タブ（`settings-tab-general`、テーマのドロップダウン `theme-select`、文字絞り込み付きのセッションタイトル生成用・承認判定用ミニモデル選択 `title-model-select` / `judge-model-select`、送信キーのドロップダウン `send-key-select`、自動圧縮のオン/オフ `toggle-auto-compact`）、「プロバイダー」タブ（`settings-tab-providers`、プロバイダ一覧とオン/オフ `toggle-provider-{index}`・選択中プロバイダのサマリー・文字絞り込み付きモデル一覧 `provider-model-filter-input` / `model-{index}`・「プロバイダを登録」ボタン）、「システムプロンプト」タブ（`settings-tab-system-prompt`、デフォルトセグメントのオン/オフ、タイトル・内容付き追加セグメントの追加・一覧・オン/オフ・削除）を切り替える。閉じるは `close-settings-dialog`
- **モーダル**（`register_dialog.rs` / `sidebar.rs`）: プロバイダ登録/編集ダイアログ・プロバイダ削除確認ダイアログと、セッション削除確認ダイアログ（App ルートの子として `when` で表示。設定モーダルの上に重なる）

### 各領域の挙動

- ワークスペース: `workspace-input` にパスを直接入力して **Enter**（`on_submit`）で適用する。「開く」ボタンは無い。右のフォルダアイコン（`pick-folder`）はシステムのフォルダ選択ダイアログを開く。開いたフォルダのパスは入力欄に反映されるだけで、下に補足行は出さない
- エラー: `error` シグナルに値があるときだけ、サイドバー本文の末尾に `エラー: ...` を destructive 色で表示する（「状態」の見出しや待機中表示は無い）
- セッション一覧: サイドバーの「セッション」セクションに `session-{index}`（0始まり、新しい順）の行を並べる。各行はタイトル（設定の「全般」タブでミニモデルを指定した場合は生成されたタイトル、未設定・失敗時は最初のユーザーメッセージ由来、無ければ「新しい会話」）とワークスペースのフォルダ名を表示し、選択中は primary 背景＋primary_foreground、非選択は card 背景＋border＋foreground。クリックで `select_session(id)` がそのセッションのワークスペース・会話・提案・プロバイダ/モデルを復元する。各 `session-{index}` の右隣に削除ボタン `delete-session-{index}`（`Tabler::Trash`、accessibility label「セッションを削除」）を置き、押すと `confirm-delete-session-dialog`（`cancel-delete-session` / `confirm-delete-session` / `close-confirm-delete-session`）を開く。確定するとセッションをストアと保存先から削除し、非アクティブならアクティブを維持、アクティブなら削除位置に最も近い残存セッションへ切替、残りが無ければセッションなし・ワークスペース未選択・空スレッドにする。セッションが無いときは「まだセッションがありません」
- セッションの作成・切替: ワークスペースを開くと、そのフォルダに紐づく既存セッションがあればそれを開き、無ければ新しいセッションを作る（`session-0` として先頭に追加）。チャットヘッダーの「新しい会話」（`new-conversation`）は同じフォルダに新しい空セッションを作る（現在のセッションが空なら何もしない）
- 設定: サイドバー下部の `open-settings-dialog` で設定モーダルを開く。`open_settings()` は毎回「全般」タブから開き、`settings_tab` シグナルでタブを切り替える。モーダルは他と同じく `modal_frame` を使い、フェードイン・背景ブラー・中央寄せ。パネルは `test_id("settings-dialog")`、幅 560・高さ 520 で、コンテンツ領域はスクロール可能
- テーマ（「全般」タブ内）: `theme-select`（トリガーは `theme-trigger`、`Tabler::SunMoon` と現在のラベル表示）で `システム` / `ライト` / `ダーク` を選ぶ。`Controller::select_theme_mode` が `nsh_core::element::set_color_scheme` で即時反映し、`settings.json` の `theme_mode` に保存する。保存値は `Controller::new` でも適用する。`システム` は OS のライト/ダーク設定に従い、`ライト`/`ダーク` は固定。全画面は NSH テーマトークン（`theme()`）で描画しているため、`AdaptiveColor` の light/dark 値が切り替わる
- 送信キー（「全般」タブ内）: `send-key-select`（トリガーは `send-key-trigger`、`Tabler::Keyboard` と現在のラベル表示）で `Enterで送信（デフォルト）` と `Enter+Ctrlで送信` を切り替える。選択は `settings.json` の `send_key` に保存され、`Controller::select_send_key` が更新する。どちらの設定でも Shift+Enter は改行。`Enter+Ctrlで送信` ではメッセージ入力欄にフォーカスがある間だけ `Ctrl+Enter` のキーバインド（`on_key_with("ctrl+enter", When::Always)`）が送信を処理し、入力欄の `submit_behavior` は `Newline` になる。`Enterで送信（デフォルト）` では `submit_behavior` が `Submit` で Enter（および Ctrl+Enter）が送信、Shift+Enter が改行になる
- セッションタイトル（「全般」タブ内）: `title-model-select`（トリガーは `title-model-trigger`）でタイトル生成用のミニモデルを選ぶ。先頭に「使用しない（先頭のメッセージから生成）」、続いてオンの登録済みプロバイダごとにグループ化したモデルを並べる。選択中は `プロバイダ / モデル`、未設定時は「使用しない（先頭のメッセージから生成）」を表示し、選択は `settings.json` に保存される。ドロップダウン上部の検索欄（`title-model-search`、placeholder「モデルを検索」）に入力するとモデル名で大文字小文字を無視して部分一致絞り込みでき、一致が無いときは「一致するモデルがありません」を表示する
- 承認判定モデル（「全般」タブ内）: `judge-model-select`（トリガーは `judge-model-trigger`）で「自動判断」の承認ポリシー用ミニモデルを選ぶ。先頭に「未設定（手動承認へフォールバック）」、続いてオンのプロバイダごとのモデルを表示し、選択中は `プロバイダ / モデル` を表示する。選択は `settings.json` に保存される。検索欄（`judge-model-search`）で `title-model-select` と同様に文字絞り込みできる
- プロバイダ（「プロバイダー」タブ内）: 登録プロファイル（`provider-profile-{index}`）を並べる。各行の右隣にオン/オフボタン（`toggle-provider-{index}`、`Tabler::Check`/`X` と「オン」「オフ」）と鉛筆ボタン（`edit-provider-{index}`、編集モーダルを開く）を置く。オフのプロバイダは muted 背景・muted_foreground になり、`provider-profile-{index}` から選択できず、チャットのモデル選択・全般タブのミニモデル選択・リクエストから除外される。選択中のプロバイダをオフにすると未選択になり（ヘッドレステストでは Mock に戻る）、ヘッドレステストでは Mock が `provider-mock` として一覧の先頭に出る。組み込み Mock は `mock_available`（`data_dir() == None`）のときだけ表示し、オン/オフボタンは無い。未選択なら「プロバイダが選択されていません。「プロバイダを登録」から追加してください。」を表示する
- プロバイダ登録/編集フォーム: 先頭の「プロバイダ」ドロップダウン（`provider-preset-select`、トリガー `provider-preset-trigger`）で `OpenAI` / `OpenCode` / `OpenCode Go` / `Ollama` / `xAI` / `Groq` / `Qwen` / `OpenRouter` / `Vercel AI Gateway` / `カスタム` を選ぶ。選ぶと `Controller::select_provider_preset` が名前とベース URL を自動入力する（カスタムは両方空、名前・URL は編集可）。`enabled` は編集保存しても保たれる（新規登録はオン）。「API の種類」はドロップダウン（`provider-api-select`、トリガー `provider-api-trigger`）で、選択肢は現状 `OpenAI Compatible` のみ（内部的には Responses API）。どちらもポップアップは `theme().popover` 背景・`border` 枠の不透明なパネル
- モデル（「プロバイダー」タブ内）: 選択中プロファイルの `models` を `model-{index}` ボタンで並べ、クリックで切替。未選択/Mock 時は非表示。一覧の上に検索入力 `provider-model-filter-input`（placeholder「モデル名で絞り込み…」）があり、入力した文字列でモデル名を大文字小文字を無視して部分一致絞り込みする（一致が無ければ「一致するモデルがありません」）。絞り込み中も `model-{index}` の index は元の `models` の並び順のまま。プロバイダを切り替えると検索欄はクリアされる。選択中は `名前 / モデル` とベース URL・API 種別を表示
- モデル（入力欄の下）: オンの登録済みプロバイダの `models` を `chat-model-select`（トリガーは `chat-model-trigger`）のドロップダウンで選び、クリックでプロバイダとモデルをまとめて切替（`select_provider_model`）。コンポーザーは2段構成で、上段が `入力欄 → 送信/停止`、下段が `Action/Chat 切替 → 承認ポリシー → モデル選択`。モデル選択は文字入力欄・送信ボタンの下の行で、承認ポリシーの右隣に並ぶ。先頭にオンの登録済みプロバイダが無い（Mock のみ・全プロバイダがオフ等）場合は非表示。設定ダイアログ側のプロバイダ選択・モデル切替・選択中モデル表示と同期し、選択はセッションに保存される。トリガーは `プロバイダ / モデル`（未選択時は「モデルを選択」）を表示し、幅は文字数に応じて可変（ASCII は半角寄りで計算し 128〜280px に収める）。選択肢はプロバイダ名のグループ見出し（`render_group`）でグルーピングし、ポップアップは `theme().popover` 背景・`border` 枠の不透明なパネルで、選択肢の長さに応じた最小幅（160〜320px）を確保する。ドロップダウン上部の検索欄（`chat-model-search`、placeholder「モデルを検索」）に入力するとモデル名で部分一致絞り込みでき、一致が無いときは「一致するモデルがありません」を表示する
- Action / Chat モード（入力欄・送信ボタンの下の段・承認ポリシーの左隣）: `chat-mode-toggle` 内に `chat-mode-action` / `chat-mode-chat` ボタンを並べ、選択中は primary 背景＋primary_foreground、非選択は card 背景＋muted_foreground。Action（既定）はツールカタログ付き、Chat はツールを与えない通常チャットで、切替は `select_mode` がセッションに保存する。Chat モードでは `CHAT_MODE_SEGMENT` を使い、スキルカタログ・ツール用デフォルトセグメント・ツール定義を送らない（設定の「システムプロンプト」タブで追加したユーザーセグメントと `AGENTS.md` は引き続き含む）
- 承認ポリシー（入力欄・送信ボタンの下の段、Action/Chat 切替とモデル選択の間）: `approval-policy-select`（トリガーは `approval-policy-trigger`）のドロップダウンで `手動承認`（既定）・`自動判断`・`フルアクセス` を選ぶ。選択中は ShieldCheck アイコンと現在のラベルを表示し、幅はラベルの文字数に応じて 112〜160px で変わる。切替は `select_approval_policy` がセッションに保存する。`自動判断` は設定の承認判定モデルが提案を low / medium / high で判定し low のみ自動承認、中・高リスクや失敗・未設定時は手動確認に残る。`フルアクセス` は全提案を即時承認する。ポップアップは `theme().popover` 背景の不透明なパネル
- システムプロンプト（「システムプロンプト」タブ内）: デフォルトセグメント（基本の役割・ファイル変更の承認・編集前の確認・コマンド実行の承認）をタイトル・内容付きで並べ、`toggle-default-segment-{id}` でオン/オフを切り替える。追加セグメントは `system-prompt-title-input`（タイトル）と `system-prompt-content-input`（内容、複数行入力）の両方を入力して `add-system-prompt-segment` で追加する（空入力は無視）。追加済みはタイトル・内容と `toggle-system-prompt-segment-{index}`（オン/オフ）・`remove-system-prompt-segment-{index}`（削除）を表示し、有効時は `card`、無効時は `muted` 背景になる。デフォルトセグメントのオン/オフ状態と追加セグメントのタイトル・内容は `system_prompt.json` に保存され、有効なデフォルトセグメント → 有効な追加セグメントの順でプロンプトに連結される。追加が空のときは「追加されたセグメントはありません。「Reply in the user's language」や「Don't ask too much」などを追加できます。」を表示する
- コンテキスト使用量（右レビューペイン最下部）: `context-usage` フッターに「コンテキスト」ラベル・割合（例: `2%`）・プログレスバー・「推定 X / 128k トークン」を表示する。システムプロンプト分（有効なセグメント + `AGENTS.md` + スキルカタログ + ツール定義）はワークスペースやプロンプト設定が変わったときに、会話分はメッセージ更新ごとに再計算する。90% 以上は割合とバーの色を destructive にする。提案が無いときもフッターが最下部に来るよう、提案領域は `flex_1` で伸びる
- コンテキスト圧縮（右レビューペイン最下部）: 使用率の右に `compact-context` ボタン（`Tabler::Fold` + 「圧縮」、card 背景・border 枠・rounded_md・12pt）を置く。押すと `Controller::compact_context` が古い会話の要約を開始し、圧縮中はボタンが `Tabler::Fold` + 「圧縮中…」（muted_foreground）に変わる。チャット欄には圧縮結果が「会話の要約」カード（`Tabler::Fold` 見出し・border 枠・muted 背景・Markdown 本文）として表示され、古いメッセージはカードに置き換わる。圧縮できないときはエラーを表示する。設定の「全般」タブには `toggle-auto-compact`（`Tabler::Fold` 見出し・説明文・オン/オフボタン、既定オン）があり、オンなら使用率 80% 以上でターン終了後に自動圧縮する
- サイドバーは外側の `view()`（幅 280・高さ 100%）を `flex_col` にし、`scroll().flex_1().min_h_0()` の本文と、下部固定のフッター（`border_t_1` の区切り線付きの「設定」ボタン）を分けている
- コンポーザー: メッセージ入力欄は `multiline(true)` の複数行入力で、Shift+Enter で改行する。送信/停止は `busy` シグナルで排他切替する。`busy == false` のときだけ `send`（送信）、`busy == true`（応答待ち・承認待ち・コマンド実行中）のときだけ `stop`（停止）が描画される。Action/Chat 切替・承認ポリシー・モデル選択は下段に常に表示する（モデル選択はプロバイダ未登録時のみ非表示）
- モーダル: プロバイダ登録/編集・プロバイダ削除確認・セッション削除確認は共通の `modal_frame` を使う。フェードイン（`ModalAnimation::Fade`）、半透明背景＋`backdrop_blur`、中央寄せ。詳細は [providers.md](providers.md) の「ダイアログ UI の実装メモ」を参照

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
- 現在の使用箇所: サイドバー見出し（Robot / FolderOpen / Messages）と設定ボタン（Settings）、設定ダイアログのタブ（Adjustments / Plug / Message2）と見出し・閉じる（Settings / X）、テーマ設定（SunMoon）、送信キー設定（Keyboard）、プロバイダボタン（Flask / Api）、プロバイダ登録フォームのプリセット・API 種類（Plug / Api）、モデル見出し・入力欄の下のモデル選択・タイトル生成モデル（Cpu / Sparkles / ChevronDown）、承認ポリシー・承認判定モデル（ShieldCheck）、コンテキスト圧縮のボタン・設定・要約カード（Fold）、プロバイダ一覧の編集・システムプロンプトの追加（Pencil / Plus）、デフォルトセグメント見出し（ListDetails）、オン/オフ切替（Check / X）、フォルダ選択・送信・停止・新しい会話、チャット見出し（MessageDots）、レビュー見出し（FileDiff）、コンテキスト使用量（Gauge）、承認（Check）・拒否（X）、API 種類（Messages / Sparkles）、モデル取得（Refresh / Loader2）、削除（Trash）、削除確認（AlertTriangle）、ツール呼び出しカード、履歴（History）
- テスト用の `test_id` 一覧は [testing.md](testing.md) を参照
