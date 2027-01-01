# v26.2.1

- Enhance: 独自プロバイダーの追加フォームに API 形式のドロップダウン（`custom-provider-api-select` / `custom-provider-api-trigger`）を追加。OpenAI 互換を既定として Gemini API・Claude API を選べるようにし、保存する `api` は常にドロップダウンの値にする（URL のホストからの自動判定 `api_from_base_url` は削除。テンプレートは従来どおり API 形式も埋める）
- Enhance: 独自プロバイダーが Claude API（Anthropic Messages API）に対応し、テンプレートに「Claude」（`https://api.anthropic.com/v1`）を追加。`CustomProviderApi::Claude` は `x-api-key` と `anthropic-version` で `/models` を取得（`has_more` / `last_id` のページング対応）し、genai の Anthropic アダプター経由で `{base_url}/messages` を呼ぶ。カードに「Claude API」を表示
- Enhance: 独自プロバイダーが Gemini API に対応し、テンプレートに「Gemini」（`https://generativelanguage.googleapis.com/v1beta`）を追加。`CustomProviderApi`（`openai` / `gemini`）を `settings.json` に保存し、Gemini は `x-goog-api-key` で `/models` を取得（`models/` 前置き除去・`inputTokenLimit`・`generateContent` 非対応モデルを除外）、genai の Gemini アダプター経由で `:streamGenerateContent` / `:generateContent` を呼ぶ。カードに API 形式を表示

# v26.2.0

- Enhance: インストールスクリプト `install/install.ps1` と `install/install.sh` を追加し、GitHub Release に `install.ps1` / `install.sh` として添付する。`releases/latest/download` から TUI の `.zip`（Windows）または `.tar.gz`（Linux）をダウンロードし、`%LOCALAPPDATA%\Programs\harness\bin`（Windows）または `~/.local/bin`（Linux、`~/.local/share/harness/f7h` へのシンボリックリンク）に `f7h` / `f7h.exe` を配置して PATH に登録する。README と `docs/overview.md` に使い方を追記
- Enhance: Windows / Linux の TUI パッケージの実行ファイル名を `f7h`（Windows は `f7h.exe`）に変更。`nsh package --target tui` は `nsh.json` の `"name"`（`fhrk78-harness`）から `fhrk78harness` を生成するため、リリースワークフロー（`.github/workflows/release.yml`）と README のビルド手順でリネームし、Linux は `.tar.gz` を再作成するようにした
- Enhance: リリースの GitHub Release 本文を `CHANGELOG.md` から取得するようにし、リリース処理を `scripts/release.mjs`（`check` / `body`）に集約。`softprops/action-gh-release` の `generate_release_notes: true` を `body_path: release-notes.md` に置き換え、バージョン一致の検証も `scripts/release.mjs check` を使うようにした。見出しが無いバージョンは Release へのリンクにフォールバックする
- Enhance: 全項目が `completed` になった TODO リストを、次のユーザーメッセージ送信時に harness 側で自動クリアするようにした（`todo::all_completed` / `Controller::clear_finished_todos`）。新しいメッセージを送るとき（`send_composer_message`）とキューから次を送るとき（`start_next_queued_message`）に会話へ積む前に判定し、`Controller::todos` を空にして保存する。未着手・進行中の項目が残るリストは残す。Mock に「TODO 完了」を追加し E2E テストを追加、`docs/` を更新
- Enhance: 初回起動時にオンボーディング画面（`onboarding` / `onboarding-card` / `onboarding-next` / `onboarding-back` / `onboarding-notify-response-toggle`）を追加。テーマ・送信キー・レスポンス通知を 3 ステップで選び、完了すると `nsh/storage` の `onboarding` に保存して次回起動では表示しない。選択は既存の `theme-select` / `send-key-select` / `toggle-notify-response` と同じ設定項目で、即時に反映される。`tests/helpers.ts` に `WINDOW_READY`（オンボーディング完了済みの storage）を追加し、既存の E2E テストはメイン画面から始まるようにした
- Enhance: チャット欄ヘッダーに「最新のメッセージを表示する」ボタン（`scroll-to-latest`、`Tabler::ArrowBarDown`、会話が空のとき disabled）を追加し、スレッドのスクロール領域（`chat-thread`）を末尾へ即時スクロールできるようにした。文言は `chat.scroll_to_latest` として `locales/` に追加
- Enhance: UI の文字列を `locales/ja.yml` に移行し、`t!` で読むようにした（ビュー・設定タブ・エラー/通知メッセージ・スラッシュコマンド説明・共通ラベル・`modal_frame` / `field_caption` / `label` / `icon_label` などのヘルパー）。表示言語の切り替えに追従するよう、ラベルはクロージャ（`move || t!("key")`）で渡す。ドメイン列挙（`ApprovalPolicy` / `SendKey` / `ThemeMode` / `TodoStatus` / `TemplateCategory` / `McpPurpose` / `AgentMode`）は `label_key()` でカタログキーを返すようにした。`locales/en.yml` は英語翻訳を手で書くまで日本語の写し（`en` フォールバック用）。単体テストが NSH ランタイムなしで呼ぶ純粋ヘルパーは `widgets::translate_or_key_args` を使い panic しない
- Enhance: NSH 標準の i18n（`locales/` の rust-i18n 形式ファイル + `nsh_core::t!` / `set_locale` / `available_locales`）でローカライズの仕組みを整備し、設定「インターフェイス」タブに表示言語のドロップダウン（`language-select` / `language-trigger` / `language-search`）を追加。一覧は「OS の設定に従う（既定）」の下に日本語 / English を並べ（他の言語は `LANGUAGES` でコメントアウト中、`locales/` にだけあるタグは追加）、選択は `settings.json` の `language` に保存して即時反映する。表示言語の一覧・OS の優先言語との突き合わせは `src/core/localization.rs` に置き、`locales/en.yml` / `locales/ja.yml` に language 設定のキーを追加（未翻訳キーは英語へフォールバック）。既存の UI 文字列の大部分は日本語の直値のままで、`t!` への移行は今後行う
- Enhance: バージョン方式を `<year>.<alpha|beta|release>-<n>` から一般的な `major.minor.patch`（semver）に変更し、リリースタグを `v26.2.0` のような `v*` 形式にした（タグから先頭の `v` を除いた文字列が `Cargo.toml` と `nsh.json` の `version` に一致するか検証し、`-` を含むタグは prerelease として作成する）
- Enhance: Linux GUI の配布を `.tar.gz` から AppImage（`fhrk78-harness-x86_64.AppImage`）と Flatpak（`fhrk78-harness.flatpak`）に変更し、リリースワークフローを `nsh package --target linux --format appimage` / `--format flatpak` でビルドするように（`appimagetool` 1.9.1 を SHA-256 検証付きで導入し、`flatpak` / `flatpak-builder` と Flathub の GNOME ランタイムを用意）
- Enhance: `nsh.json` に `store`（AppStream の summary / description / ライセンス / 開発者 / ホームページ / カテゴリ / キーワード）と `linux.flatpak.finishArgs`（既定の権限 + `--filesystem=home` + `--talk-name=org.freedesktop.Notifications`）を追加

# 26.beta-2

- Enhance: ワークスペース欄が空のときと初回起動など復元できるセッションが無いとき、`~/.fhrk78-harness/defaultworkspace` をデフォルトワークスペースとして自動作成して開くように（「新しい会話」や送信時も空なら同じ場所を使う）
- Enhance: エージェントがセッションの目標を設定する `set_goal` ツールと TODO リストを管理する `set_todo` ツール（`pending` / `in_progress` / `completed`）を追加。TODO は右レビューペイン上部に表示し、目標と TODO は Action モードのシステムプロンプトに載せてセッションごとに保存する（目標は UI に表示しない）
- Enhance: チャットヘッダーの「承認待ち: n 件」表示を削除し、作業中だけ表示するステータス（`応答中` / `ツール実行中`、空き時は非表示）を追加
- Refactor: `src/` のフォルダー構成を整理し、NSH 非依存のドメインを `src/core/`、補助モデル呼び出し（タイトル生成・承認判定・コンテキスト圧縮）を `src/agent/helper/`、設定ページをタブ別の `src/ui/settings/` に分類。`Controller` を機能別サブモジュール（`providers` / `custom_providers` / `sessions` / `app_settings` / `input` など）に分割し、大きいモジュールの単体テストを `tests.rs` に分離（挙動は変えていない）
- Enhance: 設定に「インターフェイス」タブを追加し、テーマ設定を「全般」タブから移動。UI とコード（Markdown のコード・差分ビュー）のフォントファミリー（フォールバック付き）と文字サイズ (pt) を設定できるように（未指定は従来通り、`settings.json` に保存）
- Docs: `AGENTS.md` を作業入口に絞り、機能仕様と実装詳細を各 `docs/` へ案内するよう整理
- Docs: `docs/sessions.md` / `docs/custom-providers.md` / `docs/test-ids.md` に詳細を分割し、`AGENTS.md` の作業別案内から各ファイルを参照できるように
- Enhance: 応答中の依頼をセッション保存される FIFO キューへ追加し、現在のターン完了後に送信できるように。即時送信は実行中ストリームを中断し次のユーザーメッセージを開始（未解決の承認・ツール・質問待ちでは無効）
- Fix: リリースワークフローの artifact アクションを `actions/upload-artifact@v7` / `actions/download-artifact@v8` に更新し、`check-version` の `Cargo.toml` 版抽出を `[package]` セクション限定の `awk` にして CRLF にも対応、nshm マニフェストが見つからないときのエラーに探索パスを含めるように
- Fix: 独自プロバイダーで OpenCode Go のベース URL（`https://opencode.ai/inference/go/v1`）を設定した場合にも `x-opencode-session` ヘッダーを付与するように（通常チャット・ストリーミング・補助モデル共通）
- Enhance: ツール呼び出し・結果のアコーディオンを ToolEntry 10件ごとのページに分け、最新ページを最初に表示して古いページは「もっと表示」ボタンで次の10件を表示するように
- Enhance: コンテキスト使用量のトークン概算を、ASCII の単語文字の連続だけでなく句読点・改行・タブも個別に数える保守的なヒューリスティックに改善
- Fix: リリースワークフローでタグと `Cargo.toml` / `nsh.json` のバージョン一致を検証し、固定的な `nshms` パスを探索するように。ドキュメントの NSH バージョンを実際の 0.10.1 に揃えた
- Enhance: `develop` / `main` への push と pull_request で `nsh check` と `nsh test` を実行する CI ワークフロー（`.github/workflows/ci.yml`）を追加
- Refactor: `Controller` の純粋ヘルパーを `src/ui/controller/helpers.rs` に、チャットのコンポーザー部品とエクスポートモーダルを `src/ui/chat/composer.rs` / `src/ui/chat/export.rs` に分割
- Fix: 独自プロバイダーのベース URL を URL パーサーで検証し、不正な URL・クエリ/フラグメント・埋め込み認証情報を拒否するように。`/models` 取得は共有 HTTP クライアントにしてレスポンス本文を 8 MiB 上限に制限
- Enhance: プロバイダー設定の API キー入力欄（genai・独自プロバイダー）を伏字表示にし、目アイコンボタンで表示/非表示を切り替えられるように（設定を開き直すと伏字に戻る）
- Fix: MCP ツール提案に作成時のサーバー設定 fingerprint を保存し、承認までに URL・コマンド・ヘッダーなどが編集された場合は別サーバーで実行せず失敗させるように
- Fix: genai の接続待ち中でも停止・キャンセルが効くようにし、応答イベントが 300 秒届かない場合のタイムアウトと、サブエージェントの応答待ち中のキャンセル・300 秒期限チェックを追加
- Fix: genai プロバイダーのモデル一覧取得に世代番号を導入し、再取得やオフ切替の直後に古い応答が新しい結果を上書きしないように
- Fix: 設定・システムプロンプト・セッションの JSON 保存を一時ファイル + rename のアトミック保存にし、保存失敗を画面へ通知して壊れた JSON を `*.corrupt` に退避するように（各ファイルに `schema_version` を追加）
- Fix: コマンド実行のタイムアウト・停止時にプロセスツリーごと終了するようにし、出力キャプチャを 64 KiB 上限にして孫プロセスがパイプを保持しても待ち続けないように
- Fix: 読み取り専用ツールのファイル検索・読み込みをバックグラウンド化し、1 MiB 超のファイル読み込みで UI が固まったりメモリを大量消費したりしないように（`Workspace::read` / スキル読み込みにサイズ上限を追加）
- Fix: `list_files` がシンボリックリンクやジャンクションを追跡してワークスペース外や循環フォルダへ辿る可能性がある問題を修正
- Enhance: `*.alpha-*` / `*.beta-*` / `*.release-*` タグの push で Windows / Linux の GUI・TUI をビルドして GitHub Release を作成する GitHub Actions ワークフローを追加
- Fix: Windows で MCP サーバーを `npx` 経由で起動したときに空の `cmd.exe` コンソールウィンドウが表示される問題を修正（MCP stdio の子プロセスを process-wrap の `CreationFlags(CREATE_NO_WINDOW)` 付きで起動）
- Enhance: Windows のコマンド実行と MCP stdio 起動を `pwsh.exe` → `powershell.exe` → `cmd.exe` の順に切り替え、シェルが起動できない場合だけ次へフォールバックするように（`npx` のような `.cmd` ラッパーも PowerShell / cmd 経由で起動可能に）
- Enhance: チャット入力欄の添付ボタンから OS のファイルダイアログでテキストファイルを選んで送信できるように（入力欄の上に添付候補を表示・削除でき、送信時は `@` メンションと同じ添付コンテキストとしてモデルに渡す）
- Enhance: 独自プロバイダーのモデル一覧を折りたたみ可能なアコーディオン（`toggle-custom-provider-models-{index}`）にし、選択中カードのモデル一覧を既定で折りたたむように
- Enhance: サイドバーのセッション一覧をワークスペースのフォルダごとにグループ化し、フォルダ見出し（`session-group-header-{index}`）の下に表示するように
- Fix: 独自プロバイダーを複数登録したとき、選択中のカードのモデル一覧が読み込み・更新のタイミングで表示されないことがある問題を修正（モデル一覧を最新状態から直接解決し、読み込み中/取得エラーを表示、古い `/models` 取得結果は無視）
- Enhance: 独自プロバイダーの `/models` 取得で新形式（最大コンテキスト `limit.context`、入出力金額 `cost.text.input.price` / `cost.text.output.price`、キャッシュ入力金額 `cost.text.input.cache.read`）に対応
- Enhance: コンテキスト表示を選択中の独自プロバイダーモデルの最大コンテキスト基準にし、genai プロバイダーや最大コンテキスト未取得時は無効化（手動のコンテキスト上限設定を削除）
- Enhance: プロバイダー設定を genai / 独自プロバイダーのタブに分け、独自プロバイダーにクラウド / ゲートウェイ / ローカルのテンプレートを追加
- Enhance: 独自の OpenAI 互換プロバイダーを複数管理できるようにし、`/models` から取得したモデル料金と最大コンテキストを保持（genai の組み込みプロバイダー管理は維持）
- Refactor: E2E テストを領域別の `tests/*.test.tsx`（承認・ツール・チャット・設定・プロバイダー・コンテキスト・スラッシュコマンド・セッション・MCP）に分割し、共通ヘルパーを `tests/helpers.ts` に切り出し
- Enhance: 不明瞭な点を最初のターンで確認できる `ask_user` ツールを追加し、右レビューペインの質問パネルから回答できるように（レスポンス通知がオンのときは質問時にも通知）
- Enhance: 設定でレスポンス通知をオンにしているとき、エージェントの応答完了時に nsh の Notifications で通知するように
- Enhance: 会話を Markdown ファイルとしてエクスポートできるように（保存先確認モーダル・OS の保存ダイアログ対応）

# 26.beta-1

- Enhance: サブエージェントを呼び出して管理する `subagent` ツール（読み取り専用・バックグラウンド実行）を追加
- Enhance: MCP 設定にブラウザ操作（Browser-Use）MCP テンプレート（Playwright / Chrome Devtools / Firefox MCP）を追加し、一覧に「ブラウザ操作」カテゴリを追加
- Enhance: チャット入力欄の `@` メンションでワークスペースのファイル（`@/README.md`）やスキル（`@skill-name`）をコンテキストに追加できるように
- Enhance: チャットのコピーボタンで画面上部に数秒だけの「コピーしました」通知を表示するように
- Docs: コミットハッシュ`a00755d8a13dcda280fd3852cedaf151b2a82472`からMITに変更
- Enhance: ユーザー/AI メッセージは折りたたまず表示し、エージェントのツール呼び出しと結果をまとめて折りたたむように
- Feat: 検索MCPのテンプレートを追加
- Feat: チャットコマンド
- Feat: `search_files`ツールを追加
- Enhance: MCP Clientを追加しました
- Enhance: 設定からスキルを管理できるようにしました
- Enhance: 高頻度でメンテされている`genai`crateを採用し、多数のプロバイダーに対応しました
- Feat: テーマ変更ができるようになりました
- Feat: 圧縮機能を追加
