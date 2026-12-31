# 概要・使い方

**fhrk-78/harness** は、AI コーディングエージェントとチャットし、ファイル変更やコマンド実行を**差分・内容で確認して承認してから適用**できるデスクトップアプリです。Rust + [NSH](https://nsh.dev) で書かれており、UI は Rust（`src/lib.rs` の `App` と `src/ui/`）です。

現在は **Windows / Linux 向け MVP** として、以下を実装しています。

- [genai](https://github.com/jeremychone/rust-genai) crate（0.7）によるマルチプロバイダ対応。OpenAI / OpenAI Responses / Anthropic / Gemini / xAI / Groq / Qwen Cloud / OpenRouter / Ollama / OpenCode Go など `AdapterKind` の各プロバイダーを利用でき、ストリーミング表示・ツール呼び出し・補助モデル呼び出しに対応
- プロバイダー: 設定の「プロバイダー」タブに genai のプロバイダー一覧を表示し、一覧上部の検索欄でプロバイダーを絞り込める。各プロバイダーのオン/オフと API キー上書きを設定できる。API キーは既定で genai 標準の環境変数（`OPENAI_API_KEY` / `GROQ_API_KEY` / `XAI_API_KEY` / `OPEN_ROUTER_API_KEY` など）を使い、入力した上書きキーがあれば優先する。オフのプロバイダーはモデル選択肢・補助モデル・送信から除外される
- 独自プロバイダー: 設定の「プロバイダー」タブは genai と独自プロバイダーの内側タブに分かれ、独自プロバイダー側で OpenAI 互換・Gemini API・Claude API のプロバイダーを複数追加・削除・オン/オフできる（名前・ベース URL・任意の API キー。`settings.json` の `custom_providers` に保存。ベース URL が `generativelanguage.googleapis.com` なら Gemini API、`api.anthropic.com` なら Claude API として扱う）。追加フォームには3カテゴリ（クラウド / ゲートウェイ / ローカル）のテンプレート（OpenAI / Gemini / Claude / DeepSeek / xAI / Groq / Qwen / OpenCode / OpenCode Go / OpenRouter / Vercel AI Gateway / Inworld AI / Ollama / Niko1221/Strata）があり、押すと名前・ベース URL・API 形式が入る（API キーは保持）。`{base_url}/models` から取得したモデル一覧と、モデルごとの最大コンテキスト（`context_length` / `max_input_tokens` / `context_window` / `max_model_len` / `max_tokens` / `limit.context`）・料金（`pricing.prompt` / `pricing.completion` / `pricing.input_cache_read` / `pricing.input_cache_write`、`input_cost_per_token` / `output_cost_per_token`、`cost.text.input.price` / `cost.text.output.price` / `cost.text.input.cache.read` など）を保持し、選択中プロバイダーのカードにモデル・最大コンテキスト・料金（1M トークンあたり）を表示する。登録したプロバイダは genai と同様にチャットのモデル選択・ミニモデル選択・送信に使える
- MCP: [rmcp](https://github.com/modelcontextprotocol/rust-sdk) crate（3.16）の `client` feature で外部 MCP サーバー（ローカルの stdio コマンド / Streamable HTTP の URL）へ接続し、`tools/list` で取得したツールを Action モードで `mcp__<server>__<tool>` としてモデルに公開する。設定の「MCP」タブでサーバーの追加（stdio の環境変数・Streamable HTTP のカスタムヘッダーを含む）・検索・編集・削除・オン/オフと接続状態・検出ツールを確認できる（`settings.json` の `mcp_servers` に保存）。各カードの編集ボタンから編集モーダルを開き、名前・接続方式・引数・環境変数・URL・ヘッダーを変更できる（順序とオン/オフ状態は維持）。テンプレートは用途別の2つのアコーディオンカード（初期状態は折りたたみ）に分かれ、検索用（Tavily / Perplexity / Exa / Brave Search API）とブラウザ操作用（Playwright / Chrome Devtools / Firefox MCP）を縦並びで追加できる。テンプレートから追加したサーバーには内部タグ `for: "search"` / `for: "browseruse"` を保存し、一覧の「検索プロバイダー」「ブラウザ操作」カテゴリに表示する。通常追加のサーバーは「MCP一覧」カテゴリに表示する。登録済みのテンプレートは選択できない。追加フォームには入力を空に戻す「クリア」ボタンがある。Tavily と Perplexity は Bearer トークン、Brave Search API は環境変数 `BRAVE_API_KEY` が必須（ブラウザ操作テンプレートは認証不要）。MCP ツールの実行は全ツール承認必須で、レビューペインに提案（サーバー名・ツール名・引数 JSON）を表示し、承認後にのみ実行する
- ファイル検索: 読み取り専用ツール `search_files` で正規表現（Rust regex）による内容検索ができる。`path` がファイルなら単一ファイル、フォルダなら複数ファイルを再帰検索、省略時はワークスペース全体を検索し、`include` でワークスペース相対パスを正規表現フィルタできる。`path:line: text` 形式の一致行を最大 200 件返し、承認は不要
- サブエージェント: `subagent` ツールで読み取り専用のサブエージェントをバックグラウンド起動・管理できる（`action` は `run` / `status` / `wait` / `cancel` / `list`）。サブエージェントは現在のモデル・プロンプト設定で動き、読み取り専用ツール（`list_files` / `search_files` / `read_file` / `read_skill`）だけを使える（ファイル変更・コマンド実行・MCP ツールは渡されない）。結果は `wait` / `status` で回収でき、実行中のサブエージェントは右レビューペインの一覧から停止できる
- 質問確認: `ask_user` ツールで、エージェントが依頼の不明瞭な点を最初のターンに確認できる（Action モードのみ）。呼び出されると右レビューペインに質問パネルが表示され、質問文を確認して回答欄に入力し「回答する」で送信するとターンが再開する。空の回答はエラーになり、回答待ちの間は「停止」でキャンセルできる（セッション切替・再起動後も待機中の質問を復元する）
- 目標と TODO: `set_goal` ツールでセッションの目標を、`set_todo` ツールで TODO リスト（`pending` / `in_progress` / `completed`）を設定できる（どちらも Action モードの自動実行ツールで承認不要）。目標はエージェントのための状態で画面には表示せず、TODO リストは右レビューペイン上部に表示される。どちらも Action モードのシステムプロンプトに `# Goal` / `# Todo` として載り、`sessions/<id>.json` の `goal` / `todos` にセッションごとに保存される。全項目が完了（`completed`）になった TODO リストは次のユーザーメッセージを送るときに自動でクリアされる
- モデル切替: 各プロバイダーのモデル一覧は genai の `all_model_names` から取得し（ヘッドレステストでは決定的なモック一覧）、チャット入力欄の下・設定の「全般」タブのミニモデル選択・プロバイダーカード内のモデル一覧から切り替えられる。いずれも文字入力でモデル名を絞り込める
- ストリーミング表示（Markdown として描画）と自動スクロール
- 応答中は入力した依頼をキュー（現在のタスク完了後に順番に送信）へ追加できる。即時送信は通常の応答ストリームを中断して入力内容をすぐ次のユーザーメッセージとして送る。承認・ツール実行・ユーザー確認の待機中は即時送信できず、キューを使う
- コマンド実行と MCP stdio のシェル: Windows では `src/core/shell.rs` が `pwsh.exe` → `powershell.exe` → `cmd.exe` の順に使えるシェルを選び、spawn に失敗した候補だけスキップする。PowerShell は `-NoLogo -NoProfile -NonInteractive -Command`、cmd は `/D /S /C` + `raw_arg` で起動する。いずれも `CREATE_NO_WINDOW` で起動し、コンソールウィンドウを表示しない。非 Windows の `run_command` は `sh -c`、MCP stdio はコマンドを直接起動する
- チャットの選択とコピー: チャットのスレッドは `view().selectable(true)` でテキストをドラッグ選択でき、ユーザーメッセージと AI の返信をまたいでコピーできる。各ユーザー/AI メッセージの下にコピーボタン（ユーザーは右寄せ、AI は左寄せ）があり、そのメッセージ本文だけをクリップボードへコピーできる（ツール結果・要約は対象外）。コピーすると画面上部に「コピーしました」という数秒だけの通知が表示される
- 会話エクスポート: チャットヘッダーの「エクスポート」ボタンで保存先を確認し、会話を Markdown ファイルとして書き出せる。出力にはタイトル・ワークスペース・ユーザーメッセージと添付（`@` メンション・ファイル添付）・エージェント本文・ツール呼び出し（JSON コードブロック）・ツール結果・会話の要約が時系列で含まれる。既定の保存先はワークスペース内のセッションタイトル + `.md`（開いていなければホーム）。モーダルの「参照」で OS の保存ダイアログも使える。成功時は「エクスポートしました」を表示する
- チャットのツール折りたたみ: ユーザーのメッセージとエージェントのメッセージは常に表示し、エージェントのツール呼び出しと結果は、途中のツール呼び出しステップも含めた一続きのツール実行をまとめて1つのアコーディオン（`toggle-tool-calls-{start_index}`、ヘッダー「ツール呼び出し・結果（N 件）」）に格納し既定で折りたたむ。押すとツール引数と結果本文を展開し、再度押すと畳む（`Controller::expanded_tool_groups`）。ToolEntry は10件ごとに区切り、展開直後は最新の10件（ページ内は時系列順）だけを表示し、古い10件は「もっと表示」（`show-more-tool-calls-{start_index}`）を押すたびに表示する。ツールのログでチャット欄が埋まるのを防ぐ
- 初回起動のオンボーディング: 初めて起動したときは、ワークスペースの代わりにオンボーディング画面を表示し、テーマ（システム / ライト / ダーク）・送信キー（Enter / Enter+Ctrl）・レスポンス通知（オン / オフ）を 3 ステップで順に選べる（各ステップは「次へ」「戻る」で移動し、最後のステップは「はじめる」）。選択は即時に反映され、完了すると ~/.fhrk78-harness のキーバリューストレージ（storage.json の onboarding）に記録して次回起動からはオンボーディングを表示しない。選んだ値は設定の「インターフェイス」「全般」タブと同じ項目なので後から変更できる
- ワークスペース（フォルダ）の選択とオープン。初回起動などセッションが無い・復元できないときは、`~/.fhrk78-harness/defaultworkspace` をデフォルトワークスペースとして自動作成して開き、そのまま使えるようにする。サイドバーのワークスペース欄を空のまま Enter したときも同じデフォルトワークスペースを開く
- エージェントのファイル変更提案を `DiffView` で表示し、承認して適用 / 拒否
- エージェントのコマンド実行提案（Windows は `pwsh.exe` → `powershell.exe` → `cmd.exe` の順に利用可能なシェル、非 Windows は `sh -c`、タイムアウト 120 秒）を承認して実行 / 拒否し、出力を会話に反映
- 複数セッション管理: セッションとワークスペースフォルダの対応を保存し、左サイドバーのセッション一覧をワークスペースのフォルダごとにグループ化して切替・削除（削除は確認ダイアログ付き）
- セッション（ワークスペース、会話、提案の履歴、選択中プロバイダ・モデル）の保存と次回起動時の復元
- 半永続保存ディレクトリ `~/.fhrk78-harness`（Windows は `%USERPROFILE%\.fhrk78-harness`）
- ワークスペースの `AGENTS.md` を毎ターン読み込み、システムプロンプトに含めてモデルに渡す
- システムプロンプトはセグメント単位で組み立て、設定の「システムプロンプト」タブでデフォルトセグメントのオン/オフと、タイトル・内容を持つ独自セグメントの追加・削除・オン/オフができる。設定は `~/.fhrk78-harness/system_prompt.json` に保存される
- 設定の「全般」タブからセッションタイトル生成用と承認判定用のミニモデル（有効なプロバイダー・モデル単位）、送信キー（`Enterで送信（デフォルト）` / `Enter+Ctrlで送信`）、自動圧縮のオン/オフ、「インターフェイス」タブからテーマ（`システム` / `ライト` / `ダーク`）と UI / コードのフォント（ファミリーとフォールバック、文字サイズ pt）を設定できる。「スキル」タブでは認識しているスキルをオン/オフできる
- テーマは `settings.json` の `theme_mode` に保存され、`システム` は OS のライト/ダーク設定に従い、`ライト` / `ダーク` は固定の外観になる（NSH のテーマトークンで全画面を描画）
- フォントは `settings.json` の `ui_font_family` / `ui_font_size` / `code_font_family` / `code_font_size` に保存され、UI 用とコード用（Markdown のコード・差分ビュー）を別々に指定できる。未設定・空欄なら従来のフォントとサイズ（UI は OS の文字サイズ、コードは 13pt）のまま
- 表示言語: 設定の「インターフェイス」タブで表示言語を選べる。一覧は「OS の設定に従う（既定）」の下に日本語 / English を並べ（他の言語は `LANGUAGES` でコメントアウト中）、`locales/` にだけ存在する言語も追加される。選択は `settings.json` の `language` に保存され、NSH 標準の i18n（`locales/` の rust-i18n 形式ファイルを `t!` / `set_locale` で読む）で即時に反映される。未翻訳のキーは英語（`en`）へフォールバックする。UI の文字列は `locales/ja.yml` のキーを `t!` で読む形に移行済み
- 設定画面: ワークスペース表示と入れ替わる**フルページ**として表示し、「戻る」で元のワークスペースに戻る。左に `nsh/base` の `Tabs` / `Tab` による縦タブ（全般 / インターフェイス / プロバイダー / MCP / システムプロンプト / スキル / 情報、上下キーと Home/End で移動、選択インジケータ付き）、右に最大幅 760 で中央寄せしたスクロール可能な設定内容を置く。「インターフェイス」タブにテーマとフォント設定がある。「プロバイダー」タブは genai と独自プロバイダーの内側タブに分かれ、独自プロバイダー側にテンプレート（クラウド / ゲートウェイ / ローカル）・追加フォーム・一覧（オン/オフ・API キー編集・再取得・削除・料金と最大コンテキスト付きモデル一覧）がある
- 設定の「情報」タブにアプリ名（`fhrk-78/harness`）とバージョン（`Cargo.toml` の package version）、作者（春原はぴ / `https://hapichan.dev`）、ソースリポジトリ（`https://github.com/fhrk-78/harness`）への外部リンクを表示する
- チャット入力欄: 複数行入力に対応し、Shift+Enter で改行できる。既定は Enter で送信し、設定の「全般」タブで「Enter+Ctrlで送信」を選ぶと Enter は改行・Ctrl+Enter で送信になる。TUI では端末が Ctrl+Enter を区別できないため「Enter+Ctrlで送信」は無効化され、常に Enter で送信する
- TUI レイアウト: 端末幅に応じてサイドバーとレビューペインの幅を縮め、80〜120 桁の狭い端末でもチャット欄が潰れずユーザーメッセージが折り返される
- スラッシュコマンド: チャット入力欄に `/exit` と入力して送信するとアプリを終了し、`/compact` と入力して送信すると右ペインの「圧縮」ボタンと同じ手動コンテキスト圧縮を実行する。どちらも会話には送信されず、入力欄をクリアする（`/compact` で圧縮できない場合は「圧縮できる会話がありません。」などのエラーを表示する）。入力欄に `/` を入力すると候補パネルが入力欄の上に表示され、前方一致で絞り込め、候補を押すか ↑↓ で選んで Enter / Tab で入力欄にコマンドを入れられる（Enter / Tab は補完のみで送信しない）
- `@` メンション: チャット入力欄で `@/README.md` のように `@/` で始まるパスを書くと、そのワークスペースのファイルをコンテキストに追加して送信できる。`@skill-name` でスキル（`SKILL.md` の本文）も添付できる。入力欄に `@` を入力すると候補パネルが入力欄の上に表示され、`@/...` はワークスペースのファイルを、それ以外はスキルを名前の部分一致で絞り込める。候補を押すか ↑↓ で選んで Enter / Tab で `@/README.md ` のように入力欄へ補完し、送信すると添付内容がモデルに渡される（添付はユーザーメッセージのバブルにも表示され、コンテキスト使用量の推定に含まれる）。存在しないファイル・スキルは無視してエラーを表示する
- ファイル添付: チャット入力欄の左にある紙クリップボタン（`attach-file`）から OS のファイル選択ダイアログでテキストファイルを複数選べる。選んだファイルは入力欄の上に `pending-attachment-{index}` として並び、×ボタン（`remove-pending-attachment-{index}`）で外せる。送信すると入力中の `@` メンションと一緒に添付内容がモデルへ渡され、送信済みメッセージのバブルにもファイル名が表示される。添付のみで本文なしでも送信でき、非 UTF-8 や 1 MiB を超えるファイルはエラーを表示してスキップする
- 承認ポリシーを「手動承認」「自動判断」「フルアクセス」からセッションごとに選べる（チャット入力欄の下、モード・モデル選択の隣）。「自動判断」は設定の「全般」タブで指定した承認判定モデルが提案のリスクを low / medium / high で判定し、low のみ自動承認、medium / high や判定失敗時は手動確認に残す。「フルアクセス」は全提案を即時承認する
- `.agents/skills` のスキルカタログ（`~/.agents/skills` とワークスペースの `.agents/skills`）を毎ターン読み込み、システムプロンプトに含める。エージェントは読み取り専用ツール `read_skill` でスキル本文や同梱ファイルを読み込める。設定の「スキル」タブに現在認識しているスキルが並び、スキルごとにオン/オフを切り替えられる（オフのスキルはカタログと `read_skill` から除外され、`settings.json` の `disabled_skills` に保存）
- 右サイドパネル下部にコンテキスト使用率（推定）を表示: 有効なシステムプロンプトセグメント・`AGENTS.md`・スキルカタログ・ツール定義・会話履歴の文字数からトークン数を概算し、選択中の独自プロバイダーモデルの最大コンテキスト（`/models` から取得した `max_context_tokens`）基準の割合とプログレスバーを表示する。genai プロバイダー使用時・プロバイダー未選択時・モデルの最大コンテキスト未取得時は無効（「無効」表示）になり、手動のコンテキスト上限設定は持たない
- レスポンス通知: 設定の「全般」タブの「レスポンス通知」をオンにすると、エージェントの応答が完了したとき、および `ask_user` でユーザーに質問したときに OS の通知（`nsh` の Notifications）でセッションタイトルと応答の抜粋（質問時は質問文）を知らせる。既定はオフ。TUI では通知されない
- コンテキスト圧縮: 右レビューペイン下部の「圧縮」ボタンで、古い会話を現在のチャットモデル（Chat モード・ツールなし）で要約し、直近の数メッセージ（4 件目安、ツール呼び出しと結果の境界は壊さない）を残して履歴を置き換える。設定の「全般」タブの「自動圧縮」がオン（既定）なら、コンテキスト上限が有効（独自プロバイダーモデルの最大コンテキスト取得済み）かつ推定使用率が 80% 以上のときターン終了後に自動実行する（上限が無効なときは自動圧縮しない）。要約は「会話の要約」カードとしてチャットに表示され、セッションに保存される
- Action / Chat モード: 入力欄・送信ボタンの下の段（承認ポリシー・モデル選択の左隣）のトグルで切替。Action はツールカタログ付きのエージェント、Chat はツールを与えない通常チャット（選択はセッションごとに保存）
- テスト専用の Mock プロバイダ（ヘッドレス E2E のみ。実アプリの画面には表示しない）

## 必要なもの

- Windows または Linux（Linux の GUI は GTK 4 / WebKitGTK が必要。AppImage はシステムのものを使い、Flatpak は GNOME ランタイムに含まれる）
- [nsh](https://nsh.dev) 0.10.1（`nsh --version` で確認）
- Rust ツールチェーン（`nsh` / `cargo` がビルドに使う）
- 利用するプロバイダーの API キー（環境変数、または設定の「プロバイダー」タブでの上書き）

## 起動

```sh
nsh run       # このマシンのネイティブバックエンド（Windows: Win32）で起動。Rust 編集で再ビルド・再起動
cargo run     # Win32 バックエンドで直接起動
```

## 使い方

1. 左サイドバーの「ワークスペース」にフォルダのパスを入力して **Enter** で適用します（右のフォルダアイコンからダイアログで選択することもできます）。そのフォルダに紐づくセッションがあれば開き、無ければ新しいセッションが作られて左サイドバーの「セッション」一覧に追加されます
2. サイドバー下部の「設定」ボタンから設定フルページを開き（ワークスペース表示と入れ替わり、「戻る」で戻ります）、「プロバイダー」タブで使うプロバイダーをオンにします。うまくいかない場合は API キーが環境変数（例: `OPENAI_API_KEY` / `GROQ_API_KEY` / `XAI_API_KEY` / `OPEN_ROUTER_API_KEY`）にあるか確認するか、各プロバイダーの入力欄に上書きキーを入力します。キーを入力すると自動で有効になり、オンにするとモデル一覧を取得します。プロバイダー名を押すとカード内にモデル一覧が展開され、絞り込み入力でモデルを探して選べます。モデル選択（チャット入力欄の下・設定のミニモデル選択・プロバイダーカード内のモデル一覧）は検索欄に文字を入力してモデル名で絞り込めます。プロバイダーが未選択のまま送信するとエラーになります。プロバイダー選択後はチャット入力欄の下の段にあるモデル選択ドロップダウンからもプロバイダー・モデルを切り替えられます（モデルはプロバイダーごとにグループ表示され、選択中のプロバイダー名とモデル名に応じて選択エリアの幅が変わります）。その左隣の Action / Chat トグルで、ツールを使う Action モードとツールを与えない Chat モードを切り替えられます。さらに隣の承認ポリシー（`手動承認` / `自動判断` / `フルアクセス`）で提案の承認方法を切り替えられます。「全般」タブではテーマ（システム/ライト/ダーク）、セッションタイトル生成用と承認判定用のミニモデル、送信キー（`Enterで送信（デフォルト）` / `Enter+Ctrlで送信`）、自動圧縮のオン/オフを設定できます。「MCP」タブでは、MCP サーバーを追加（stdio はコマンドと空白区切りの引数、または Streamable HTTP の URL）・削除・オン/オフでき、接続状態（接続中… / 接続済み（N ツール） / 接続エラー: ... / オフ）と検出ツールを確認できます。「システムプロンプト」タブでは、デフォルトセグメントをオン/オフでき、タイトルと内容を入力して独自セグメントを追加できます（例: タイトル「応答言語」・内容「Reply in the user's language」、内容「Don't ask too much」）。追加したセグメントもオン/オフ・削除ができます
3. 下の入力欄に依頼を書いて「送信」（または Enter。設定の送信キーを `Enter+Ctrlで送信` にしている場合は Ctrl+Enter。TUI では Ctrl+Enter は利用できないため Enter 送信になる）。入力欄の左の紙クリップボタン（`attach-file`）からテキストファイルを選んで添付することもでき、添付は入力欄の上に表示されて × で外せます。入力欄は複数行対応で、Shift+Enter で改行できます。応答中・承認待ち・コマンド実行中はボタンが「停止」に切り替わり、完了すると「送信」に戻ります。入力欄に `/compact` と入力して送信すると手動でコンテキストを圧縮でき、`/exit` と入力して送信するとアプリを終了できます（どちらも会話には送信されません）
4. 応答がストリーミング表示されます。ファイル変更の提案があると右ペインに差分が、コマンド実行の提案があると実行するコマンドが表示されます。ワークスペース直下の `AGENTS.md` がある場合、その内容がシステムプロンプトに含まれてエージェントへの指示として使われます（毎ターン読み直します）。また `~/.agents/skills` とワークスペースの `.agents/skills` にあるスキル（`<name>/SKILL.md`）のカタログが同じく毎ターン読み込まれ、関連するタスクではエージェントが `read_skill` で `SKILL.md` や同梱ファイルを読みます
5. 提案を確認して「承認して適用」（コマンド・MCP ツールは「承認して実行」）または「拒否」を選びます
   - ファイルの承認: ディスクに書き込み、結果をエージェントに返して会話を続行します（書き込み前にファイルが変更されていた場合は競合として失敗します）
   - コマンドの承認: ワークスペースのフォルダでコマンドを実行し、終了コード・標準出力・標準エラーをエージェントに返して会話を続行します（120 秒でタイムアウト）
   - MCP ツールの承認: 接続済み MCP サーバーのツールを実行し、結果（テキスト・エラー・リソースのプレースホルダなど、20,000 文字上限）をエージェントに返して会話を続行します（120 秒でタイムアウト）。MCP ツールは読み取り専用の申告があっても自動実行せず、必ず承認を求めます
   - 拒否: 何も書き込まず/実行せず、拒否したことをエージェントに返します

- 会話の途中で「停止」を押すと、実行中のエージェントの応答を打ち切れます。承認待ちの提案は拒否扱いになり、実行中のコマンドは完了を待ちます
- 右レビューペイン下部のコンテキスト使用率の右にある「圧縮」を押すと、古い会話を要約して「会話の要約」カードに置き換え、直近のメッセージを残します（圧縮中はボタンが「圧縮中…」になります。応答中・圧縮できるだけの履歴がない・プロバイダ未選択のときはエラーになります）。自動圧縮をオンにしている場合は、コンテキスト上限が有効（独自プロバイダーモデルの最大コンテキスト取得済み）かつ使用率が 80% 以上になったターンの終了後に同じ圧縮が自動で行われます
- 「新しい会話」で、開いているワークスペースのまま新しいセッションを開始できます（左サイドバーのセッション一覧に追加されます）
- 左サイドバーのセッション一覧から過去のセッションを選ぶと、そのワークスペース・会話・提案の履歴・プロバイダ/モデルに切り替わります
- セッション一覧の各行にあるゴミ箱ボタンからセッションを削除できます（確認ダイアログで「削除する」を押すと確定）。削除中のセッションがアクティブだった場合は残っている最も近いセッションへ切り替わり、最後のセッションを削除するとセッションなし・ワークスペース未選択の空状態になります。セッションのファイルも保存先から削除されます
- 会話・提案・ワークスペース・選択中プロバイダ/モデルは `~/.fhrk78-harness`（Windows は `%USERPROFILE%\.fhrk78-harness`）に保存され、次回起動時にアクティブなセッション（ワークスペースが存在する場合）が復元されます

### 保存先（半永続保存ディレクトリ）

```
~/.fhrk78-harness/
  settings.json               # ミニモデル、表示言語（language）、テーマ、UI/コードのフォント（ファミリー・文字サイズ）、送信キー、自動圧縮、プロバイダーのオン/オフと API キー上書き、独自プロバイダーとモデル料金/最大コンテキスト（custom_providers）、オフにしたスキル（disabled_skills）、MCP サーバー設定（mcp_servers）
  system_prompt.json          # デフォルトセグメントのオン/オフと、タイトル・内容付き追加セグメント
  sessions/
    index.json                # アクティブなセッションIDと、セッション→フォルダの対応表
    <session-id>.json         # 各セッションの会話・提案・選択プロバイダー/モデル・Action/Chat モード
  defaultworkspace/             # デフォルトワークスペース（初回起動・空パスで使う。ワークスペース欄を空で Enter したときも開く）
  storage.json                  # NSH のキーバリューストレージ（オンボーディング完了の記録 onboarding）
```

- 旧バージョンの `session.json` が残っている場合は、初回起動時に `sessions/` 配下の新形式へ自動移行されます
- 旧 `providers.json` は genai 移行に伴い使わなくなった（残っていても読み込まない）
- 会話内容、API キーの上書き、アプリ設定は平文 JSON で保存されます（ローカル PC 前提）
- `settings.json` / `system_prompt.json` / セッション JSON は一時ファイルに書いてからリネームするアトミック保存で、各ファイルに `schema_version` を持ちます。保存に失敗した場合はサイドバーにエラーを表示し、既存の壊れた JSON を読み込んだ場合は元ファイルを `<name>.corrupt` に退避してからデフォルト値へフォールバックします

genai ベースのプロバイダー管理・モデル切替・独自プロバイダーの `/models` メタデータ（最大コンテキスト・料金）の詳細は [providers.md](providers.md) を、MCP クライアント・設定・承認フローの詳細は [mcp.md](mcp.md) を参照してください。

## 現時点の制限

- 対応 OS は Windows と Linux（MVP）。Linux GUI の配布は AppImage（システムの GTK 4 / WebKitGTK を使う）と Flatpak（GNOME ランタイム同梱）の2形式。Windows での利用が中心で、Linux は動作検証中
- Flatpak 版のサンドボックスでは `--filesystem=home` が見えているだけで、ホストのツール（`git` / `node` / `cargo` など）はランタイムに入っていない。`run_command` と MCP stdio はランタイム内の `sh` で動くため、ホストのツールを使うタスクは AppImage 版で実行する
- プロバイダーは genai 0.7 の組み込みアダプター（`AdapterKind`）に加え、設定「プロバイダー」タブの「独自プロバイダー」内タブで OpenAI 互換エンドポイントを登録できる（旧 `providers.json`・プリセット一覧は持たない。genai のカスタムアダプターや ServiceTargetResolver は未使用）
- ハンク単位の採否、実行中コマンドのキャンセル、履歴からのロールバックは未実装
- セッションのリネーム・検索は未実装
- ローカライズは NSH 標準の i18n（`locales/` + `t!` + 表示言語の設定）で、UI の文字列は `locales/ja.yml` のキーを `t!` で読む形に移行済み。カタログは日本語（`locales/ja.yml`）と英語（`locales/en.yml`）のみ。日本語・英語以外の言語のファイルはまだ無く、選ぶと `en` にフォールバックする
- コンテキスト使用率は文字数ベースの概算（非 ASCII は約1文字/トークン、ASCII は単語文字の連続を約4文字/トークンとして区切り、句読点や改行は1トークンとして数える）で、選択中の独自プロバイダーモデルの最大コンテキスト（`/models` のメタデータ）を基準にした目安。genai プロバイダーや最大コンテキスト未取得のモデルでは表示を無効にし、実際のトークン数・上限はプロバイダやモデルにより異なる
- コンテキスト圧縮はこの推定使用率で 80% 以上を判定し、要約には現在選択中のチャットモデルを Chat モード（ツールなし）で使う。圧縮後の元の履歴の復元や、圧縮をまたいだ過去の詳細の検索は未実装。要約プロンプトでは 1 メッセージあたり 4,000 文字・全体で 80,000 文字に切り詰める
- MCP はツールのみ対応（resources / prompts / sampling / elicitation / OAuth は未対応）。接続は起動時と設定変更時のみで、`tools/list_changed` の自動反映・エラー後の自動リトライはない。設定 UI の stdio 引数は空白区切りのみ（空白を含む引数は `settings.json` に直接記述）。stdio の環境変数と HTTP のカスタムヘッダーはサーバー追加時・編集モーダルの両方で設定できる
- 組み込みの Mock プロバイダはヘッドレス E2E テスト専用（実アプリのプロバイダー一覧には表示しない）
- API キーの上書き、アプリ設定、システムプロンプトのセグメント設定、会話内容はローカルファイル（`settings.json` / `system_prompt.json` / `sessions/*.json`）に平文保存（OS の資格情報ストアは未使用）
- CLI 系エージェント（OpenCode / Claude Code 等）のアダプタ、レビューコメント注釈は今後の対応

## ロードマップ

- M0（完了）: モジュール骨格、プロバイダ抽象、Mock/OpenAI アダプタ、ワークスペース、差分レビュー、承認/拒否、テスト
- M1（一部完了）: セッション永続化・復元、複数セッション管理とサイドバー一覧、フォルダとセッションの対応保存、自動スクロール、新しい会話、停止時の整合性、コマンド実行（承認制）、genai ベースのプロバイダー管理（オン/オフ・API キー上書き・モデル取得/切替・文字絞り込み）、独自 OpenAI 互換プロバイダー管理（`/models` の料金・最大コンテキスト保持）、MCP クライアント（rmcp・stdio / Streamable HTTP・MCP ツールの承認フロー）、セッション削除、セッションタイトル・承認判定のミニモデルは完了。ハンク単位の採否、実行中コマンドのキャンセル、セッションのリネームは未実装
- M2: CLI 系エージェント（OpenCode / Claude Code 等）アダプタ、テスト実行結果の構造化表示、レビューコメント注釈
- M3: 履歴からのロールバック、Windows 以外の検証

現時点のスコープ外: マルチエージェント並列、モバイル/Web パッケージ、クラウド同期。

## リリース

`v26.2.0` のような **semver の `v*` タグ**（`v<major>.<minor>.<patch>`、任意で `-<prerelease>` を付けた `v26.3.0-beta.1` など）を push すると、`.github/workflows/release.yml` が windows-latest と ubuntu-latest でパッケージをビルドし、GitHub Release を作成して以下の 7 ファイルを添付する。`-` を含むタグは prerelease として作成される。

最初にタグのバージョン（先頭の `v` を除いた文字列）が `Cargo.toml` と `nsh.json` の `version` に一致するか検証する（例: `v26.2.0` は `26.2.0` が必須）。一致しない場合はビルドせず失敗する。
最初にタグのバージョン（先頭の `v` を除いた文字列）が `Cargo.toml` と `nsh.json` の `version` に一致するか検証する（例: `v26.2.0` は `26.2.0` が必須）。一致しない場合はビルドせず失敗する。この検証と Release 本文の生成は `scripts/release.mjs` が行う（`node scripts/release.mjs check <tag>` / `node scripts/release.mjs body <tag>`）。Release 本文は `CHANGELOG.md` の該当バージョンの見出し（`# v<version>` または `# <version>`、旧 `26.beta-2` 形式は `# 26.beta-2`）から次の `# ` 見出しまでの内容を取得し、`softprops/action-gh-release` に `body_path: release-notes.md` として渡す（`generate_release_notes: true` は使わない）。`CHANGELOG.md` に該当する見出しが無ければ Release へのリンクにフォールバックする

- Windows GUI: `fhrk78-harness-setup.exe`
- Windows TUI: `fhrk78-harness-tui-windows.zip`（展開した中の実行ファイルは `f7h.exe`）
- Linux GUI: `fhrk78-harness-x86_64.AppImage`（`nsh package --target linux --format appimage`）
- Linux GUI: `fhrk78-harness.flatpak`（`nsh package --target linux --format flatpak`。マニフェストは `out/linux-flatpak/flatpak/dev.hapichan.harness.yml` に書かれるがリリースには添付しない）
- Linux TUI: `fhrk78-harness-tui-linux.tar.gz`（展開した中の実行ファイルは `f7h`）
- インストールスクリプト: `install.ps1`（Windows TUI）/ `install.sh`（Linux TUI）。`releases/latest/download` から `.zip` / `.tar.gz` を取得し、`%LOCALAPPDATA%\Programs\harness\bin` / `~/.local/bin` に `f7h`（Windows は `f7h.exe`）を配置して PATH に登録する（Linux は `~/.local/share/harness/f7h` へのシンボリックリンク、Windows はユーザー PATH に追加）

Linux GUI の `.tar.gz`（`out/linux/fhrk78-harness.tar.gz`）はリリースに含めない。

- `--format appimage` は `appimagetool` を必要とする（`PATH` か `NSH_APPIMAGETOOL`）。ワークフローは `AppImage/appimagetool` 1.9.1（x86_64、SHA-256 検証付き）を入れてから実行する
- `--format flatpak` は `flatpak-builder` と `flatpak` があり Flathub の GNOME ランタイム（`nsh` 0.10.1 の既定はバージョン 49）を取得できる場合に `.flatpak` バンドルまで作る。無ければマニフェストだけ書いて警告する。ワークフローは `apt-get` で `flatpak` / `flatpak-builder` を入れ、`flatpak remote-add --user flathub ...` と `sysctl kernel.apparmor_restrict_unprivileged_userns=0`（Ubuntu 24.04 の AppArmor が bubblewrap の user namespace を止めないように）を設定してから `--format appimage` と `--format flatpak` を別々に実行する
- Flatpak のサンドボックス権限は `nsh.json` の `linux.flatpak.finishArgs` で、既定の 5 つ（`--share=ipc` / `--socket=wayland` / `--socket=fallback-x11` / `--device=dri` / `--share=network`）に `--filesystem=home`（`~/.fhrk78-harness`・ワークスペース・スキル・`AGENTS.md` の読み書き）と `--talk-name=org.freedesktop.Notifications`（レスポンス通知）を足している。ホストのツール（`git` / `node` / `cargo` など）は Flatpak ランタイムに入っていないため、`run_command` と MCP stdio はランタイム内の `sh` で動く。ホストのツールを使いたいときは AppImage を使う
- Flatpak / AppStream の掲載情報（summary・description・ライセンス・開発者・カテゴリ・キーワード）は `nsh.json` の `store` セクションに置く。`nsh publish doctor linux` で検証できる（スクリーンショットは Flathub 向けのため未設定）

`nsh` は `native-shell/setup-nsh@v1` で `v0.10.1` に固定し、Windows は Inno Setup を使ってセットアップ exe を作る（未導入なら winget でインストール）。`nsh package --target tui` の前に、バンドルされる `nsh-icon` / `nsh-icon-tabler` の `nsh-core >= 0.7` 依存が新しい `nsh-core` を解決しないよう `=0.10.1` に固定する（`nshms` 配下の各バージョンフォルダを探索して置換する）。

`develop` / `main` への push と pull_request では `.github/workflows/ci.yml` が `windows-latest` で `nsh check` と `nsh test` を実行する。

## NSH の参考情報

このアプリは NSH の Rust アプリテンプレートから初期化されています。NSH の一般的なコマンド:

```sh
nsh check                    # cargo check of the crate, then type checks the tests
nsh test                     # cargo test, then the headless E2E tests under tests/
nsh test nsh.json --trace    # headless: what the root mounts, and the time of each commit
nsh package --target web     # or ios, android, macos, linux, windows
```

UI の部品は `nsh-base` の `TextView`（Markdown ストリーミング）、`DiffView`、`Input` などを利用しています。NSH の詳細は <https://nsh.dev> を参照してください。

## README.md について

人間向けの `README.md` は現在置いていません（後日、人間が管理する予定）。エージェント向けの情報は `AGENTS.md` と `docs/` に集約しています。

