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

- `workspace.rs`: パス検証・適用・競合・拒否、`AGENTS.md` の読み込み、コマンド実行・終了コード・タイムアウト
- `context.rs`: 文字数ベースのトークン概算（ASCII / 非 ASCII）、メッセージ・ツール呼び出し・要約メッセージのtoken計算、システムプロンプト + ツール定義の概算（Action / Chat モード別）、割合の切り上げ・クランプ、自動圧縮しきい値（80%）、トークン数の短縮表示
- `compact.rs`: 直近4メッセージを残す分割位置（ツール結果・ツール呼び出しの境界を避ける、会話が短いときは圧縮しない）、要約後の `Summary` + 直近メッセージ、トランスクリプトのロール表記と長文切り詰め（1メッセージ4,000文字・全体80,000文字）、Chat モード（ツールなし）でローカル互換サーバーの Responses API から要約を取得するテスト
- `skills.rs`: `~/.agents/skills` とワークスペースの `.agents/skills` からの探索、frontmatter 解析、無効スキルのスキップ、ワークスペース優先の上書き、カタログ生成、`read_skill` の読み込みとフォルダ外参照の拒否
- `system_prompt.rs`: 有効なデフォルトセグメント + 有効なユーザーセグメント + `AGENTS.md` + スキルカタログの順序での連結、Chat モード（`CHAT_MODE_SEGMENT` + ユーザーセグメント + `AGENTS.md` のみでスキル・デフォルトセグメントなし）、タイトル・内容・`enabled` と `disabled_defaults` の保存・復元、旧形式（文字列配列）の移行、不正ファイルのフォールバック、空白や必須項目の正規化
- `agent::openai`: 共通ヘルパー（ツール定義）、`/models` の解析、追加ヘッダー（`x-opencode-session`）付きのモデル一覧取得（ローカル互換サーバー）
- `agent::responses`: OpenAI Compatible（Responses API）のリクエスト input 変換（`Summary` を含む）、ユーザー追加セグメント・`AGENTS.md`・スキルカタログの instructions への反映と Action のみ `tools` を含めること、Chat モードの instructions、追加ヘッダー（`x-opencode-session`）の付与、SSE イベント蓄積、エラーイベント、ローカル互換サーバーとのストリーミング
- `providers.rs`: モデル文字列パース、フォーム検証、プリセットの名前・ベース URL（OpenAI / OpenCode / OpenCode Go / Ollama / xAI / Groq / Qwen / OpenRouter / Vercel AI Gateway / カスタム）・`x-opencode-session` の要否、OpenCode セッション ID の安定生成（`ses_` + 32 hex、セッションごとに異なる）、`ProviderApi` の OpenAI Compatible 統一と旧 `api` 値（`chat-completions` / `responses` / なし）の読み替え、upsert/remove、`resolve_model`、`enabled` の保存・復元（旧 `providers.json` はオンとして読み込み）、保存/復元
- `approval.rs`: 自動判断のリスク判定プロンプト（ファイルパス・変更前後・コマンドを含み長大な内容は切り詰め）、`low` / `medium` / `high` の解析（大文字・JSON・句読点付きを許容）、不明な出力の拒否
- `settings.rs`: `AppSettings` / `ModelChoice`（`title_model` / `judge_model` / `auto_compact` / `send_key` / `theme_mode`）の `settings.json` 保存・復元、旧ファイルでの `auto_compact` 既定オン・`send_key` 既定 `enter`・`theme_mode` 既定 `system`、`SendKey` / `ThemeMode` のラベル・キー・旧設定互換、空白の正規化、不正ファイルのデフォルトフォールバック
- `title.rs`: ミニモデルへのタイトル生成プロンプト、返答の整形（`Title:` 接頭辞・囲み引用符の除去、最初の非空行、空白まとめ、28 文字切り詰め）、Chat モード（ツールなし）でローカル互換サーバーの Responses API からタイトルを取得するテスト
- `session.rs`: 複数セッションとフォルダ対応（`sessions/index.json`）の保存・復元、`mode`（Action/Chat）と `approval_policy`（Manual/Auto/FullAccess）と `Summary` メッセージの保存・復元、セッションファイルの削除（`delete_one`、存在しないファイルを無視、不正IDの拒否）、旧 `session.json` からの移行（旧ファイルは Action / Manual）、不正ID・破損ファイルの扱い、タイトル生成（`short_title` / `title_from_messages`）
- `storage.rs`: `home_dir()`（`USERPROFILE` → `HOME`）と `default_data_dir()` が `%USERPROFILE%` / `$HOME` 配下の `.fhrk78-harness` を返す（`nsh.json` の `dataDir` と同じパス）

## E2E テスト（`App.test.tsx`）

ヘッドレステストでは既定の Mock プロバイダのまま一時フォルダをワークスペースとして開き、以下を検証する:

- 送信 → ストリーミング表示 → 差分表示 → 承認でファイル反映 / 拒否で未反映
- コマンドの承認（出力表示）・拒否
- 設定ダイアログ: サイドバー下部の設定ボタン（レイアウト位置）、「全般」タブ（タイトル生成・承認判定モデル）・「プロバイダー」タブ・「システムプロンプト」タブの切替、閉じる
- ミニモデル設定: 「全般」タブでプロバイダごとにグループ化されたタイトル生成モデルと承認判定モデルを選択し、設定ダイアログを閉じて開き直しても保持されること、それぞれ「使用しない（先頭のメッセージから生成）」「未設定（手動承認へフォールバック）」に戻せること
- システムプロンプト: デフォルトセグメントの表示とオン/オフ、タイトル・内容両方必須の追加（空入力・片方だけの入力は無視）、追加セグメントのオン/オフ・削除、タブ切替と設定ダイアログ再オープン後の保持
- コンテキスト使用量: 右レビューペイン下部に「コンテキスト」・割合・「推定 X / 128k トークン」が表示され、ワークスペース変更後も最下部に固定される
- コンテキスト圧縮: 2ターン分の会話で `compact-context` を押すと「会話の要約」カードと Mock の要約が表示され、古いメッセージが履歴から消えて直近のメッセージが残る。会話が短いときに押すと「エラー: 圧縮できる会話がありません。」を表示する
- 自動圧縮設定: 設定の「全般」タブに `toggle-auto-compact`（既定オン）があり、オフに切り替えて設定を閉じ再度開いてもオフが保持され、オンに戻せる
- テーマ切替: `theme-select` で `システム` / `ライト` / `ダーク` を選ぶと設定ダイアログの背景色（`viewStyle`）が即時に変わり、閉じて開き直しても保持される。`システム` では OS の外観（`colorScheme` / `app.setColorScheme`）に追従する
- 送信キーと改行: 既定の「Enterで送信（デフォルト）」で `app.keyboard.press("shift+enter")` が入力欄に改行を挿入し、`app.keyboard.press("enter")` が送信する。設定を「Enter+Ctrlで送信」に切り替えると設定を閉じて開き直しても保持され、Enter は改行・`app.keyboard.press("ctrl+enter")` が送信になる。Enter に戻すと再び Enter で送信する
- 送信キー設定: `send-key-trigger` のドロップダウンに「Enterで送信（デフォルト）」と「Enter+Ctrlで送信」が並び、選択が `settings.json` の `send_key` に保存される
- プロバイダ（設定の「プロバイダー」タブ内）: 登録（API の種類のドロップダウンで OpenAI Compatible を選ぶ）とモデル切替、編集（リネーム・キャンセル）、削除確認（キャンセルで編集に戻る／確定で未選択、ヘッドレステストでは Mock へフォールバック）
- プロバイダのオン/オフ: 各プロバイダ行の `toggle-provider-{index}` でオン/オフを切り替える。選択中のプロバイダをオフにすると選択が解除されて Mock へフォールバックし、チャットのモデル選択・全般タブのミニモデル選択からそのプロバイダが消える。非選択のプロバイダをオフにしても現在の選択は維持され、オンに戻すと再び選択肢に現れる。全プロバイダがオフになるとチャットのモデル選択は非表示になり、オンに戻すと再表示される
- プロバイダのプリセット: 登録ダイアログの「プロバイダ」ドロップダウンに OpenAI / OpenCode / OpenCode Go / Ollama / xAI / Groq / Qwen / OpenRouter / Vercel AI Gateway / カスタム が並び、選ぶと名前とベース URL が各プリセットの値で自動入力される（カスタムは空欄）。OpenCode Go で登録するとプリセットが保存され、サマリーにベース URL と OpenAI Compatible が表示される。API の種類は OpenAI Compatible のみのドロップダウン
- モデル切替（入力欄の下）: 全プロバイダのモデルをプロバイダごとにグループ表示し、ドロップダウンからプロバイダ・モデルを切り替えて設定ダイアログのプロバイダーサマリーに反映される。選択中ラベルの文字数に応じて選択エリアの幅が変わる。プロバイダが無い Mock 時は非表示
- モデルの文字絞り込み: チャットのモデル選択（`chat-model-search`）、設定「全般」のタイトル生成モデル（`title-model-search`）・承認判定モデル（`judge-model-search`）、プロバイダー一覧のモデル一覧（`provider-model-filter-input`）に文字を入力すると、モデル名の部分一致で選択肢が絞り込まれ、一致が無いときは「一致するモデルがありません」を表示する。チャットの検索欄は開き直すと空に戻る。プロバイダー一覧では絞り込み中も `model-{index}` の index が元の並び順を保つ
- Action/Chat モード切替: 入力欄・送信ボタンの下の段でモデル選択の左隣にあるトグルを使い、Chat に切り替えるとツールなしで応答し（提案なし）、Action に戻すと提案が再開される
- 承認ポリシー切替: `自動判断` で判定モデル未設定時は手動確認にフォールバックし、`フルアクセス` では提案が即時承認されてファイルが書き込まれる（承認待ち UI は出ない）
- 送信/停止ボタンの排他切替
- セッション一覧（サイドバー）: ワークスペースを開くとセッションが作られてフォルダ名が表示される、最初のメッセージがタイトルになる、「新しい会話」で同フォルダにセッションが増える、セッション選択で会話・提案・ワークスペースが復元される、別フォルダを開くと新セッション・同じフォルダを開き直すと既存セッションが選ばれる
- セッション削除: `delete-session-{index}` で確認ダイアログ（`confirm-delete-session-dialog`）が開き、キャンセルで残る。確定で非アクティブセッションを削除してもアクティブは維持され、アクティブセッションを削除すると残っているセッションへ切り替わって会話・ワークスペースが復元される。最後のセッションを削除すると「まだセッションがありません」・空スレッド・ワークスペース欄クリアになる
- サイドバーの整理: 「状態」「待機中」や「開いているフォルダ:」の行が表示されず、ワークスペース欄の入力値にパスが反映される
- 停止時の提案拒否、新しい会話、ワークスペース未選択エラー

プロバイダ系の操作は `open-settings-dialog` → `settings-tab-providers` の後に行う。テストを追加するときは、設定モーダルが開いている前提に注意すること（モーダル越しに背面のワークスペース入力などは操作しない）。

### テスト環境の注意点

- ヘッドレスの既定ビューポートはスマホサイズ（390×844）なので、`open(".", { width: 1280, height: 800 })` でデスクトップサイズを指定する
- `nsh.json` の `capabilities`（`homeDir` と `${homeDir}` の fs read/write）は `App.test.tsx` が `fs/promises` で一時ワークスペースを作るためのもの。`windows: true` は `nsh run` のデスクトップ実行で `app_window()` のウィンドウを開くためのもの（ヘッドレスではデスクトップ判定にならないためゲートされない）。Rust 側のファイルアクセスは capability の対象外（ゲートされない）
- `data_dir()` はヘッドレスでは `None` なので、セッション/プロバイダ/`settings.json`/`system_prompt.json` の永続化はテストに影響しない（設定はヘッドレスではインメモリのシグナルとして保持される）
- ヘッドレスの既定は Mock（`selected_provider = None` + `mock_available`）で、既定モードは Action、既定承認ポリシーは Manual。環境変数に `OPENAI_API_KEY` があっても Mock 前提の既存テストは影響を受けない
- ヘッドレスの Mock ではコンテキスト圧縮もネットワークなしで決定的に成功する（`auto_compact` の既定はオン。通常の E2E は使用率が 80% 未満なので自動圧縮は発火しない）
- 実プロバイダ送信時のみ `~/.agents/skills` とワークスペースの `.agents/skills` が読まれる（Mock はプロンプトやスキルを使わない）。スキル探索は `skills.rs` の単体テストで一時フォルダを使って検証する

## Mock プロバイダ（決定論的・ヘッドレステスト専用）

`agent/mock.rs` の `MockProvider` は `data_dir() == None` のヘッドレス実行でだけ有効（`Controller::mock_available`）。実アプリでは設定一覧に表示されず、プロバイダ未選択のまま送信するとエラーになる。以下の応答を返す:

- ユーザー発言（「コマンド」を含まない）→ `hello.txt` の作成を提案（`write_file`）
- ユーザー発言（「コマンド」を含む）→ `echo mock-command-ok` の実行を提案（`run_command`）
- コンテキスト圧縮（手動・自動）→ ネットワークを使わず「（Mock の要約）これまでの会話の要約です。」を返す
- Chat モードのユーザー発言 → ツール呼び出しをせず「了解しました。 Chat モードのためツールは使用しません。」を返して完了
- ツール結果 → 完了メッセージ
  - `Applied` で始まる → 「変更を適用しました。完了です。」
  - `Command finished` で始まる → 「コマンドを実行しました。完了です。」
  - その他 → 「変更は適用しませんでした。」

## test_id 一覧（`id:` セレクタ）

- サイドバー: `workspace-input`（パスを直接編集し Enter = `on_submit` で適用。「開く」ボタンは無い）、`pick-folder`（フォルダ選択ダイアログ）、`session-{index}`（セッション一覧、0始まり・新しい順）、`delete-session-{index}`（セッション削除ボタン）、`open-settings-dialog`（サイドバー最下部に固定）
- 設定ダイアログ: `settings-dialog`, `close-settings-dialog`, タブ `settings-tab-general` / `settings-tab-providers` / `settings-tab-system-prompt`
- セッションタイトル生成モデル（「全般」タブ内）: `title-model-select`, `title-model-trigger`, 検索欄 `title-model-search`、承認判定モデル: `judge-model-select`, `judge-model-trigger`, 検索欄 `judge-model-search`、テーマ: `theme-select`, `theme-trigger`、送信キー: `send-key-select`, `send-key-trigger`（選択肢の「使用しない（先頭のメッセージから生成）」「未設定（手動承認へフォールバック）」は `role:option[...]` で選べる）、自動圧縮: `toggle-auto-compact`
- システムプロンプト（「システムプロンプト」タブ内）: `toggle-default-segment-{id}`（デフォルトセグメントのオン/オフ。`id` は `role` / `edit-approval` / `read-before-edit` / `command-approval`）、`system-prompt-title-input`, `system-prompt-content-input`, `add-system-prompt-segment`, `toggle-system-prompt-segment-{index}`, `remove-system-prompt-segment-{index}`（追加済みセグメント、0始まり）
- プロバイダ（「プロバイダー」タブ内）: `provider-mock`（組み込み Mock。ヘッドレステストのみ表示）、`provider-profile-{index}`（登録プロファイル、0始まり）、`toggle-provider-{index}`（オン/オフ）、`edit-provider-{index}`、`model-{index}`（選択中プロファイルのモデル）、`provider-model-filter-input`（モデル一覧の絞り込み）
- 登録/編集ダイアログ: 開く `open-register-dialog`、閉じる `close-register-dialog` / `cancel-register-provider`、フィールド `provider-name-input`, `provider-base-url-input`, `provider-token-input`, `provider-models-input`、プリセット `provider-preset-select`（トリガー `provider-preset-trigger`、選択肢 `role:option[...]` は OpenAI / OpenCode / OpenCode Go / Ollama / xAI / Groq / Qwen / OpenRouter / Vercel AI Gateway / カスタム）、API 種類 `provider-api-select`（トリガー `provider-api-trigger`、選択肢は OpenAI Compatible のみ）、モデル取得 `fetch-models`、保存 `register-provider`、編集時のみ `delete-provider`
- 削除確認ダイアログ（プロバイダ）: `confirm-delete-dialog`, キャンセル `cancel-delete-provider`、確定 `confirm-delete-provider`, 閉じる `close-confirm-delete-dialog`（キャンセルすると編集ダイアログに戻りフォーム内容は保持される）
- 削除確認ダイアログ（セッション）: `confirm-delete-session-dialog`, キャンセル `cancel-delete-session`、確定 `confirm-delete-session`, 閉じる `close-confirm-delete-session`
- チャット/レビュー: `message-input`, `send`, `stop`, `new-conversation`, `approve`, `reject`、モデル選択 `chat-model-select`（トリガー `chat-model-trigger`、検索欄 `chat-model-search`、選択肢は `role:combobox` から開き、グループ見出しはプロバイダ名）、Action/Chat 切替 `chat-mode-toggle` / `chat-mode-action` / `chat-mode-chat`、承認ポリシー `approval-policy-select`（トリガー `approval-policy-trigger`）、コンテキスト使用量フッター `context-usage`、手動圧縮ボタン `compact-context`
- レイアウト検証用: `register-dialog`（E2E でビューポート中央 ±4px を検証）、`open-settings-dialog`（E2E でウィンドウ下端付近にあることを検証）
