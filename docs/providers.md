# プロバイダ登録・モデル切替・API 仕様

## モデル

プロバイダは「名前 / ベース URL / トークン / モデル名の配列 / API の種類（`ProviderApi`）/ プリセット（`ProviderPreset`）/ オン・オフ（`enabled`）」を1セットとする `ProviderProfile`（`src/providers.rs`）として複数登録できる。

```rust
pub enum ProviderApi { OpenAICompatible } // 現状は OpenAI Compatible のみ

pub enum ProviderPreset {
    OpenAI, OpenCode, OpenCodeGo, Ollama,
    Xai, Groq, Qwen, OpenRouter, VercelAiGateway, Custom,
}

pub struct ProviderProfile {
    pub name: String,
    pub base_url: String,
    pub token: String,
    pub models: Vec<String>,
    pub api: ProviderApi,
    pub preset: ProviderPreset,
    pub enabled: bool,
}
```

- API は **OpenAI Compatible** に統一し、内部の推論リクエストは **Responses API**（`POST {base_url}/responses`）を使う。旧 `providers.json` の `api`（`chat-completions` / `responses`、または項目なし）は読み込み時に `openai-compatible`（OpenAI Compatible）として扱う
- プリセットは登録フォーム先頭のドロップダウンで選ぶ。選ぶと名前とベース URL が自動入力される（名前・URL は編集可、カスタムは空欄から入力）:

| プリセット | 名前 | ベース URL | 追加ヘッダー |
|---|---|---|---|
| OpenAI | `OpenAI` | `https://api.openai.com/v1` | なし |
| OpenCode | `OpenCode` | `http://opencode.ai/inference/openai/v1` | なし |
| OpenCode Go | `OpenCode Go` | `https://opencode.ai/inference/go/openai/v1` | `x-opencode-session` |
| Ollama | `Ollama` | `http://localhost:11434/v1` | なし |
| xAI | `xAI` | `https://api.x.ai/v1` | なし |
| Groq | `Groq` | `https://api.groq.com/openai/v1` | なし |
| Qwen | `Qwen` | `https://dashscope-intl.aliyuncs.com/compatible-mode/v1` | なし |
| OpenRouter | `OpenRouter` | `https://openrouter.ai/api/v1` | なし |
| Vercel AI Gateway | `Vercel AI Gateway` | `https://ai-gateway.vercel.sh/v1` | なし |
| カスタム | 空 | 空 | なし |

- `preset` のない旧プロファイルは `Custom` として読み込む。`enabled` のない旧プロファイルは `true`（オン）として読み込む。プロファイルはデータディレクトリ `~/.fhrk78-harness`（Windows は `%USERPROFILE%\.fhrk78-harness`）直下の `providers.json` に保存される（`providers::load` / `providers::save`）。`data_dir()` が `None` のヘッドレステストでは保存されない。データディレクトリの詳細は [architecture.md](architecture.md) の「セッションの永続化」を参照

### OpenCode Go のセッションヘッダー

- プリセットが `OpenCodeGo` のプロファイルだけ、すべてのリクエスト（チャット送信、タイトル生成・承認判定・コンテキスト圧縮の補助モデル、`GET /models`）に `x-opencode-session` ヘッダーを付ける
- 値は `providers::opencode_session_id` が会話（アクティブセッションの ID）から安定生成する `ses_` + 32 桁 hex。同じセッションの全リクエストで同じ値、別セッションでは別の値になる。セッション未作成の `/models` 取得などでは `default` から生成した固定値を使う
- ヘッダーは `Controller::active_provider` / 補助モデル呼び出し / `fetch_models` が `providers::request_headers` / `preset_headers` で作り、`ProviderConfig::extra_headers` または `fetch_models` の引数として渡す。`ResponsesProvider` と `agent::openai::fetch_models` が Authorization と合わせて付与する

## 登録・編集・削除

- 画面: プロバイダ系の設定はサイドバー下部の「設定」→「プロバイダー」タブ（`settings-tab-providers`）にまとまっている。一覧・選択中プロバイダのサマリー・モデル切替・「プロバイダを登録」ボタンがここに並ぶ。設定モーダルの詳細は [ui.md](ui.md) を参照
- 登録: 「プロバイダー」タブの「プロバイダを登録」（`open-register-dialog`）→ モーダルのフォーム（`profile_from_form`）→ `providers::upsert`（名前は大文字小文字を無視して同一視）。`Mock` は予約名（実アプリでは組み込み Mock を表示しない）
- プリセット: フォーム先頭の「プロバイダ」ドロップダウン（`provider-preset-select` / トリガー `provider-preset-trigger`）で選ぶと `Controller::select_provider_preset` が `new_preset` を更新し、名前とベース URL をプリセットの値で置き換える（`カスタム` は両方空にする）。編集中は保存済みプロファイルの `preset` を表示する
- 検証: 名前必須 / ベース URL は `http://` か `https://` / モデルはカンマ・改行区切りで重複除去し1件以上 / トークンは空可（空なら `Authorization` ヘッダを付けない）
- 編集: 一覧の鉛筆ボタン（`edit-provider-{index}`）→ `Controller::open_edit(name)` がフォームにプロファイルを読み込み、`editing_provider` に元の名前を入れてダイアログを開く。保存時は同じ位置で置換（リネームしても並び順を保つ）。別の既存名へのリネームは拒否。選択中プロバイダを編集した場合は名前とモデル選択を追従させる（`resolve_model`）。編集時のボタンは「保存」
- 削除: 編集ダイアログの「削除」（`delete-provider`）→ `confirm_delete` に名前を入れて確認ダイアログへ。`cancel_delete_provider` で編集ダイアログに戻り、`confirm_delete_provider` で `providers::remove`。選択中のプロバイダを削除すると未選択になる（ヘッドレステストでは Mock に戻る）
- オン/オフ: 一覧の各プロバイダ行の右（編集ボタンの左）にあるオン/オフボタン（`toggle-provider-{index}`、`Check`/`X` と「オン」「オフ」）→ `Controller::toggle_provider` が `enabled` を反転し `providers.json` へ保存する。オフのプロバイダは一覧に muted 背景・muted_foreground で残るが、選択ボタンでは選べず、チャットのモデル選択・全般タブのミニモデル選択から除外され、送信・補助モデル呼び出しにも使わない。選択中のプロバイダをオフにすると選択が解除され（ヘッドレステストでは Mock に戻る）、モデル一覧も閉じる。別のプロバイダを選んだまま非選択のプロバイダをオフにしても選択は維持される。オンのプロバイダを再度オンに戻すと選択肢に復帰する。編集して保存してもオン/オフ状態は保たれる（新規登録はオン）

### フォーム項目（表示用）

| 項目 | 説明 |
|---|---|
| プロバイダ | プリセットのドロップダウン（`OpenAI` / `OpenCode` / `OpenCode Go` / `Ollama` / `xAI` / `Groq` / `Qwen` / `OpenRouter` / `Vercel AI Gateway` / `カスタム`）。選ぶと下の名前とベース URL を自動入力する |
| 名前 | 一覧に表示する一意の名前（`Mock` は予約名） |
| ベース URL | `http://` または `https://` で始まる URL |
| トークン | `Authorization: Bearer <token>` に使うトークン。ローカルサーバーなど不要なら空で可 |
| モデル名 | カンマまたは改行区切りのモデル名（例: `gpt-4o-mini, gpt-4o`）。重複は除去。右の「モデルを取得」で `GET {ベースURL}/models` から自動入力できる |
| API の種類 | **OpenAI Compatible** のみのドロップダウン（`provider-api-select` / トリガー `provider-api-trigger`）。内部的には Responses API（`/responses`）に統一。将来の API 追加用に `ProviderApi::ALL` で選択肢を増やせる |

## モデルの自動取得

- 登録ダイアログの「モデルを取得」（`fetch-models`）→ `Controller::fetch_models` がバックグラウンドスレッドで `agent::openai::fetch_models(base_url, token, extra_headers)` を呼ぶ（OpenCode Go プリセットなら `x-opencode-session` 付き）
- `GET {base_url}/models` の `data[].id`（`models[].id` / `name` も可）をソート・重複除去してモデル名欄へカンマ区切りで反映
- 取得中は `fetching_models` シグナルで「取得中…」表示、エラーはダイアログ内に表示
- `/models` に対応していないサーバーでは手入力する

## 選択状態とモデル解決

- `Controller` は `profiles: Signal<Vec<ProviderProfile>>`、`selected_provider: Signal<Option<String>>`（`None` = 未選択。ヘッドレステストのみ Mock）、`selected_model: Signal<String>`、`provider_model_filter: Signal<String>`（プロバイダー一覧のモデル絞り込み文字列）、`mode: Signal<AgentMode>`（`Action` = 既定、`Chat` = ツールなし）、`approval_policy: Signal<ApprovalPolicy>`（`Manual` = 既定、`Auto`、`FullAccess`）、`title_model: Signal<Option<ModelChoice>>`（タイトル生成用ミニモデル、`None` = 先頭メッセージから生成）、`judge_model: Signal<Option<ModelChoice>>`（承認判定用ミニモデル、`None` = 手動承認へフォールバック）、`mock_available: bool`（`data_dir()` が `None` のヘッドレステストだけ true）、`editing_provider: Signal<Option<String>>`、`confirm_delete: Signal<Option<String>>`、`new_api: Signal<ProviderApi>`、`new_preset: Signal<ProviderPreset>` を持つ
- `ProviderProfile::resolve_model(preferred)` は、そのプロバイダが `preferred` を持つならそれを、なければ先頭のモデルを返す。プロバイダ切替時に直前のモデルが使えなければ先頭にフォールバックする
- モデル選択の絞り込み: チャット入力欄の下のモデル選択（`chat-model-select`、検索欄 `chat-model-search`）、設定「全般」タブのタイトル生成モデル（`title-model-search`）・承認判定モデル（`judge-model-search`）は NSH `Select` の `searchable` を有効にし、タイトル（モデル名）の大文字小文字を無視した部分一致で選択肢を絞り込む。検索は開くたびに空から始まり、一致が無いときは「一致するモデルがありません」を表示する。プロバイダー一覧のモデル一覧は `provider-model-filter-input` の入力で大文字小文字を無視して部分一致絞り込みし、絞り込み中も各モデルの `model-{index}` は元の並び順の index を保つ（一致が無いときは「一致するモデルがありません」）。いずれの選択肢もオフのプロバイダのモデルは含めない
- 選択中のプロバイダとモデルは設定ダイアログの「プロバイダー」タブに `名前 / モデル` として表示し、チャット入力欄の下の段のモデル選択ドロップダウンからもプロバイダ・モデルを切り替えられる（選択肢はオンかつ登録済みのプロバイダごとにグループ化され、設定側のモデルボタンと同期。`Controller::select_provider_model` で両方まとめて更新）。未選択（実プロバイダが無い／オフのみ／Mock のみ）では設定側に「プロバイダが選択されていません。「プロバイダを登録」から追加してください。」を表示し、入力欄の下のモデル選択は非表示、送信時はエラーになる
- ミニモデル設定の参照先プロバイダがオフの間は、保存された設定は残したまま実質未設定として扱う（タイトル生成は先頭メッセージから、承認判定は手動承認へフォールバック）。オフ中は `title-model-select` / `judge-model-select` の選択肢にも表示されず、オンに戻すと再び選択肢と設定に復帰する。プロバイダ編集・削除で参照が消えた場合は `reconcile_model_settings` が未設定に戻す
- 送信時: `Controller::active_provider` が選択プロファイル + `selected_model` + `mode` から `ProviderConfig { base_url, api_key, model, agents_md, skills_catalog, prompt_settings, mode, extra_headers }` を作り、`profile.api`（現状 `OpenAICompatible` のみ）に応じて `agent::responses::ResponsesProvider`（OpenAI Compatible = Responses API）を返す。`extra_headers` は `providers::request_headers(profile, active_session)` が作る（OpenCode Go なら `x-opencode-session`）。未選択かつ `mock_available` のときだけ `MockProvider::new(mode)` を返す。オフのプロバイダが選択されている状態は防御的にエラー（「プロバイダはオフになっています: ...」）とし、リクエストを送らない
- システムプロンプト: `system_prompt::compose` が `DEFAULT_SEGMENTS`（`id` / タイトル / 内容を持つ4つの基本セグメント。`PromptSettings::disabled_defaults` でオン/オフ）→ ユーザーが「システムプロンプト」タブで追加した `PromptSegment { title, content, enabled }` → `AGENTS.md` → `skills_catalog` の順に空行区切りで連結する。設定は `Controller::prompt_settings` に保持し、追加・削除・オン/オフのたびに `system_prompt.json`（`{ "segments": [{ "title", "content", "enabled" }], "disabled_defaults": ["..."] }`）へ保存する。追加はタイトル・内容とも必須で前後空白をトリムし、空入力は無視する。旧形式の文字列配列は内容からタイトルを補った有効セグメントとして読み込む
- `AGENTS.md`: `active_provider` がワークスペース直下の `AGENTS.md` を毎ターン読み（`Workspace::agents_md`）、20,000 文字で切り詰めて `ProviderConfig::agents_md` に渡す。Responses API の `instructions` の末尾（スキルカタログの前）に `# AGENTS.md` セクションとして追記される（無ければ有効なセグメントのみ）
- スキルカタログ: `active_provider` が毎ターン `SkillCatalog::discover(home, workspace)` を実行し、`~/.agents/skills` と `<workspace>/.agents/skills` の直下にある `<name>/SKILL.md` を探す。frontmatter の `name`（小文字英数字とハイフン、64 文字以内、フォルダ名と一致）と `description` が有効なものだけを採用し（description は空白をまとめて 1024 文字まで）、同名はワークスペース側を優先、名前順に並べて `<available_skills>` を含む `# Skills` セクションを `ProviderConfig::skills_catalog` として `AGENTS.md` の後に追記する（Action モードのみ）。エージェントは読み取り専用ツール `read_skill(name, path?)` で `SKILL.md`（既定）や同梱ファイルを読む（`path` はスキルフォルダ外に出られず、20,000 文字で切り詰め）

## Action / Chat モード

- `AgentMode` はセッションごとの実行モードで、`Action`（既定）と `Chat` がある。`Controller::mode` に保持し、`SessionData::mode` として保存・復元する（旧セッションファイルは `Action` 扱い）
- **Action**: ツール定義（6ツール）と `tool_choice: "auto"` をリクエストに含める。システムプロンプトは有効なデフォルトセグメント + ユーザー追加セグメント + `AGENTS.md` + スキルカタログ。ツール呼び出しは承認フローに従う
- **Chat**: `tools` / `tool_choice` を送らず、ツール用のデフォルトセグメントとスキルカタログも使わない。システムプロンプトは `CHAT_MODE_SEGMENT` + ユーザー追加セグメント + `AGENTS.md`。万一プロバイダがツール呼び出しを返しても実行せず、「Chat モードではツールを利用できません。」エラーでターンを止める。Mock は Chat モードでツールを使わない定型応答を返す
- 切替 UI: 入力欄・送信ボタンの下の段で承認ポリシー選択の左隣にある `chat-mode-action` / `chat-mode-chat` ボタン（`chat-mode-toggle`）。切替時に `select_mode` がセッションを保存する
- 選択中プロバイダ・モデルは各セッションの `sessions/<id>.json` に保存し、セッション選択・起動時に復元する。プロファイルが存在しなければ未選択（ヘッドレステストでは Mock）にフォールバックし、モデルも `resolve_model` で補正する

## 承認ポリシーとリスク判定

- `ApprovalPolicy` は Action モードの変更系提案（ファイル変更・コマンド実行）の承認方法を決める。`Controller::approval_policy` に保持し、`SessionData::approval_policy` としてセッションごとに保存・復元する（旧セッションファイルは `Manual`）。Chat モードではツールを渡さないため実質的に作用しない
- **手動承認（`Manual`、既定）**: 現在の動作。提案は `Pending` のままレビューペインに表示され、ユーザーが承認・拒否する
- **自動判断（`Auto`）**: 提案作成時にバックグラウンドで `approval::judge_action` を実行する。判定モデルは設定の「全般」タブで指定した `judge_model`（`ModelChoice { provider, model }`）を使い、プロバイダの OpenAI Compatible（Responses API）・トークン・追加ヘッダーで **Chat モード（ツールなし）** に `approval::judge_prompt` を送る。プロンプトにはファイルパスと変更前後の内容（各 3,000 文字まで切詰め）またはコマンド全文を含め、`low` / `medium` / `high` の1語で答えさせる。返答は `parse_risk` で解析し、`Low` のみ `resolve_proposal(id, true)` で自動承認、`Medium` / `High` は `Pending` のまま手動確認に残す。判定モデル未設定・リクエスト失敗・解析不能・結果到着時に別セッションを表示中・提案が既に処理済みの場合は自動承認せず手動確認にフォールバックする
- **フルアクセス（`FullAccess`）**: 作成した全提案を `resolve_proposal(id, true)` で即時承認する。ファイルはその場で適用、コマンドは非同期で実行され、提案履歴・承認パイプラインは通常と同じく通る
- 切替 UI: コンポーザー下段の `approval-policy-select`（トリガー `approval-policy-trigger`）で `手動承認` / `自動判断` / `フルアクセス` を選ぶ。モード切替とモデル選択の間に配置し、切替時に `select_approval_policy` がセッションを保存する
- 判定モデルは設定の `judge-model-select` で選び、`AppSettings::judge_model` として `settings.json` に保存する。選択肢は「未設定（手動承認へフォールバック）」+ オンの登録済みプロバイダごとのモデル。プロバイダ編集・削除で参照が消えた場合は `reconcile_model_settings` が未設定に戻す

## API 仕様

すべてのプロバイダを **OpenAI Compatible** として扱い、推論リクエストは **Responses API** に統一する。`AgentProvider` trait の実装は `agent/responses.rs` の `ResponsesProvider` のみで、`agent/openai.rs` は共通の system プロンプト組み立て・フラットなツール定義（`tool_specs`、`read_skill` を含む 6 ツール）・`GET {ベースURL}/models` の取得を提供する。

### OpenAI Compatible（Responses API、`agent/responses.rs`）

- `POST {ベースURL}/responses`
- リクエストヘッダ: `Content-Type: application/json` / `Accept: text/event-stream` / トークンが空でなければ `Authorization: Bearer <token>` / `ProviderConfig::extra_headers`（OpenCode Go の `x-opencode-session` など）
- `instructions`（Action: 有効なデフォルトセグメント + 有効なユーザー追加セグメント + ワークスペースの `AGENTS.md` + スキルカタログ / Chat: `CHAT_MODE_SEGMENT` + ユーザー追加セグメント + `AGENTS.md`）+ `input` 配列:
  - `ProviderMessage::User` → `{ "role": "user", "content": ... }`
  - `ProviderMessage::Assistant` → 内容があれば `{ "role": "assistant", "content": ... }`、各ツール呼び出しは `{ "type": "function_call", "call_id", "name", "arguments" }`
  - `ProviderMessage::Tool` → `{ "type": "function_call_output", "call_id", "output" }`
  - `ProviderMessage::Summary` → `{ "role": "user", "content": "[Summary of the earlier conversation]\n..." }`
- `tools` は Action モードのみで、フラット形式（`type: "function"`, `name`, `description`, `parameters`）。Chat モードでは `tools` を含めない
- SSE イベント:
  - `response.output_text.delta` → テキスト差分
  - `response.output_item.added` / `done` の `item.type == "function_call"` → `call_id` / `name` / `arguments` を記録
  - `response.function_call_arguments.delta` / `done` → `item_id` ごとに引数を結合・確定
  - `response.completed` / `response.incomplete` → 完了。`response.failed` / `error` → エラー
- 補助モデル（タイトル生成・承認判定・コンテキスト圧縮）も `complete_text` から同じ `ResponsesProvider` を使い、Chat モード（ツールなし）で `instructions` と `input` の user 1件を送る。プロバイダの追加ヘッダーもそのまま付与される

## セッションタイトルの生成モデル

- 設定の「全般」タブ（`settings-tab-general`）の `title-model-select` で、オンの登録済みプロバイダ・モデルの中からセッションタイトル生成用のミニモデルを選ぶ（先頭に「使用しない（先頭のメッセージから生成）」。プロバイダごとのグループ表示、`title-model-search` で文字絞り込み可）
- 設定は `Controller::title_model` に保持し、`AppSettings { title_model: Some(ModelChoice { provider, model }), judge_model, auto_compact, send_key, theme_mode }` として `settings.json`（`{ "title_model": { "provider": "...", "model": "..." }, "judge_model": { ... }, "auto_compact": true, "send_key": "enter", "theme_mode": "system" }`、未設定はタイトル・判定とも `null`）に保存する。`Controller::select_title_model` / `select_judge_model` は存在するプロバイダ・モデルだけを受け付け、プロバイダ編集・削除で参照先が消えた場合は `reconcile_model_settings` が未設定に戻す。起動時も存在しない参照は `None` として読み込む
- セッションの最初のユーザーメッセージ送信時に、`Controller::request_session_title` がバックグラウンドスレッドで `title::generate_title` を呼ぶ。選択プロバイダの `ProviderApi` / `base_url` / `token` と追加ヘッダー（OpenCode Go なら `x-opencode-session`）、指定モデルを使い、`AgentMode::Chat`（ツールなし、スキルカタログなし、デフォルトのチャット用システムプロンプト）で「28文字以内・引用符や末尾の句読点なし・依頼と同じ言語」のタイトルを依頼する
- 返答は `clean_title` で最初の非空行を取り、`Title:` / `タイトル:` 接頭辞・囲み引用符を除き、空白をまとめて 28 文字に切り詰める。結果は `apply_generated_title` がセッション ID で保存先を探してタイトルを更新し、サイドバー（`sessions` シグナル）とセッションファイルを更新する（別セッション表示中でも正しいセッションに反映）
- 未設定・プロバイダ削除・API エラー・空応答の場合は、従来どおり最初のユーザーメッセージから生成したタイトル（28 文字で切り詰め）を使う。設定変更は新規セッションの最初のメッセージから適用される

## コンテキスト使用量の推定

右レビューペイン下部（`context-usage`）に、次の合計から概算したトークン数と 128k トークン基準の使用率を表示する（プログレスバー付き、90% 以上は destructive 色）。

- 有効なシステムプロンプトセグメント + ワークスペースの `AGENTS.md` + スキルカタログ（`system_prompt::compose` の結果）
- ツール定義（`agent::openai::tool_specs()`）
- 会話履歴（`ProviderMessage` の内容・ツール呼び出しの名前と引数・メッセージごとのオーバーヘッド）

トークン数は `src/context.rs` の文字数ベースの概算（ASCII は約4文字で1トークン、非 ASCII は約1文字で1トークン）。Chat モードではスキルカタログとツール定義を含めず、Chat 用システムプロンプトで計算する。正確なトークン数やコンテキスト上限はプロバイダやモデルに依存し、API から一律には取得できないため、表示は「推定」として扱う。割合は切り上げ（0 より大きければ最低 1%）、100% で上限。

## コンテキスト圧縮

古い会話メッセージを要約してトークン数を減らす。`src/compact.rs` が要約ロジックと分割位置を持ち、`Controller::compact_context` が手動実行、`maybe_auto_compact` がターン終了後の自動実行を担当する。

- **履歴の置き換え**: `ProviderMessage::Summary { content }` を先頭に1件置き、直近 `KEEP_RECENT_MESSAGES`（4）件のメッセージをそのまま残す。分割位置は `split_point` が決め、ツール結果（`Tool`）やツール呼び出しを含む `Assistant` の途中には置かず、ツール呼び出しと結果の対応を壊さない境界（`User` / `Summary` / ツール呼び出しなしの `Assistant`）に調整する。会話が 4 件以下など分割できないときは圧縮しない
- **要約モデル**: 現在選択中のプロバイダ・モデル（`Controller::active_helper_endpoint` が解決）を `AgentMode::Chat`（ツールなし、スキルカタログなし、デフォルトのチャット用システムプロンプト）で呼び、`compact::summarize` が古い接頭辞のトランスクリプト（ユーザー・アシスタント・ツール呼び出し・ツール結果・既存の要約）を渡して要約だけを返させる。プロンプトはユーザーの目的・決定・ファイルパス・コマンドと結果・未解決事項を保持するよう指示し、1 メッセージ 4,000 文字・全体 80,000 文字に切り詰める
- **送信時の変換**: `ProviderMessage::Summary` は Responses API アダプタで user メッセージ（`[Summary of the earlier conversation]\n...` の接頭辞付き）として送る。チャット欄では「会話の要約」カード（`Tabler::Fold`）として別表示する
- **手動圧縮**: `context-usage` フッター右の `compact-context` ボタン（「圧縮」）を押すと実行する。圧縮中は `Controller::compacting` が立ち、ボタンが「圧縮中…」になる（`busy` も立つため送信ボタンは停止に切り替わる）。応答中（`busy`）・圧縮できる履歴がない・プロバイダ未選択のときはエラーを表示して何もしない。圧縮結果が返る前にセッション切替・ワークスペース変更・停止などで世代が変わった場合は結果を破棄する
- **自動圧縮**: 設定の「全般」タブの `toggle-auto-compact`（`Controller::auto_compact`、既定オン）を `settings.json` の `"auto_compact"` に保存する。オンのとき、ターン終了時（応答完了またはストリーム終了）に推定使用率が `AUTO_COMPACT_PERCENT`（80%）以上かつ圧縮可能な履歴があれば `maybe_auto_compact` が圧縮を開始する。圧縮完了後は再度自動圧縮を連鎖させない
- **失敗時**: 要約リクエストのエラー・空応答・結果受け取り失敗時は「コンテキストの圧縮に失敗しました: ...」をエラー表示し、会話は変更しない。ヘッドレステストの Mock（`selected_provider = None` かつ `mock_available`）ではネットワークを使わず `compact::MOCK_SUMMARY`（「（Mock の要約）これまでの会話の要約です。」）で成功する

## 環境変数（初期プロバイダ）

`providers.json` が無い（読み込み結果が空の）ときだけ、`providers::seed_from_env()` が「OpenAI (env)」プロバイダを1件作る。`OPENAI_API_KEY` が無ければ空。

| 変数 | 既定値 | 用途 |
|---|---|---|
| `OPENAI_API_KEY` | なし | 設定されていれば `token` としてシード |
| `OPENAI_BASE_URL` | `https://api.openai.com/v1` | ベース URL |
| `OPENAI_MODEL` | `gpt-4o-mini` | モデル名（1要素の配列） |

```powershell
$env:OPENAI_API_KEY = "sk-..."
$env:OPENAI_MODEL = "gpt-4o-mini"
nsh run
```

`ProviderConfig::openai_from_env()` は廃止済み。環境変数の読み取りは `providers.rs` に集約する。

## セキュリティ上の注意

- 登録内容（トークンとオン/オフを含む）は `providers.json` に、アプリ設定（タイトル生成モデル・承認判定モデル・テーマ・送信キー・自動圧縮）は `settings.json` に、システムプロンプトのセグメント設定（タイトル・内容・オン/オフ）は `system_prompt.json` に**平文**で保存される（ローカル PC 前提。OS の資格情報ストアは未使用）
- トークンはログ・会話・セッションファイル（`sessions/*.json`）には書き出さない
- 実アプリではプロバイダ未選択が既定（送信時にエラー）。ヘッドレステストのみ Mock が既定（`selected_provider = None` + `mock_available`）なので、環境変数に `OPENAI_API_KEY` があっても Mock 前提の既存テストは影響を受けない

## ダイアログ UI の実装メモ

- 設定モーダル（`settings_dialog`）、プロバイダ登録/編集モーダル（`register_dialog`）、削除確認モーダル（`confirm_delete_dialog`）は共通の `modal_frame(label, panel)`（`src/ui/widgets.rs`）を使う。登録/編集・削除確認は設定モーダルの上に重なって表示される
- `dialog().label(label).animation(ModalAnimation::Fade)`（既定のスライドではなくフェードイン）の子に `w(window().width)` / `h(window().height)` のフルサイズ view（半透明背景 `rgba(0x00000073)` + `.backdrop_blur(px(12.0))`、`flex_col + items_center + justify_center`、`on_press(|| {})` で背面のクリックを遮る）を置き、その中央にパネル（登録/編集 `test_id("register-dialog")` 幅 460、削除確認 `test_id("confirm-delete-dialog")` 幅 420）を入れる
- 登録/編集ダイアログは `editing_provider` の有無でタイトル・アイコン・保存ラベル・削除ボタンの表示を切り替える
- 注意: `overlay()` や `absolute().inset_0()` を `when` の内側や `dialog()` の外側に置くと、モーダルルート／リージョンの都合で左上 (0,0) に寄る。中央寄せは必ず `dialog()` の子として行い、E2E で `app.layout("id:register-dialog")` がビューポート中央（±4px）にあることを検証している
- 登録成功で閉じ、検証エラー時は開いたままダイアログ内にエラーを表示する。ダイアログ内の入力はサイドバーから削除済みなので、同じ `test_id` が重複しない
