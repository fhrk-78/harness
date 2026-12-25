# プロバイダー管理・モデル切替・genai 仕様

## 方針

プロバイダー管理と実際の API 呼び出しは [genai](https://github.com/jeremychone/rust-genai) crate（`genai = "0.7"`）に委ねる。独自のチャット送信 HTTP 実装・Responses API のリクエスト組み立て・旧 `providers.json`・プリセット一覧は持たない。独自の OpenAI 互換プロバイダーは `settings.json` の `custom_providers` で管理し、送信は genai の OpenAI アダプターへエンドポイントとキーを差し替えて委ねる（`/models` のメタデータ取得のみ `reqwest` を使う）。

- 組み込みプロバイダーは `genai::adapter::AdapterKind` の一覧（`AdapterKind::all()`）をそのまま使う
- さらに設定「プロバイダー」タブで、独自の **OpenAI 互換プロバイダー** を複数登録・管理できる（`settings.json` の `custom_providers`）。独自プロバイダーは `{base_url}/models` からモデル一覧・最大コンテキスト・料金を取得し、モデルごとのメタデータとして `settings.json` に保持する
- モデルの送信・ストリーミング・ツール呼び出し・補助モデル（タイトル生成・承認判定・圧縮）は、組み込みも独自も genai の `Client` 経由（独自は OpenAI アダプターのエンドポイントを差し替え）。独自のチャット送信 HTTP 実装・プリセット一覧・旧 `providers.json` は持たない。`/models` のメタデータ取得だけ `reqwest` を使う
- アプリが持つ設定は「プロバイダーのオン/オフ」「API キーの上書き」「取得したモデル一覧とメタデータ」
- 実際の genai 連携は `src/agent/genai_provider.rs` に集約する（NSH 非依存）

## プロバイダー一覧と設定画面

- 設定フルページの「プロバイダー」タブ（`settings-tab-providers`）は、内側のタブ（`provider-source-tabs`、`nsh_base` の `Tabs` / `Tab` を横並び）で **genai**（`provider-tab-genai`、既定）と **独自プロバイダー**（`provider-tab-custom`）に分かれる。genai 側は `provider-genai-panel`、独自プロバイダー側は `provider-custom-panel` に表示し、設定フルページを開くたびに genai タブへ戻る
- genai タブには `AdapterKind::all()` のプロバイダーをカード（`provider-{key}`）で並べる。`key` は `AdapterKind::as_lower_str()`（例: `openai`, `openai_resp`, `anthropic`, `groq`, `xai`, `open_router`, `ollama`, `opencode_go`, `qwen_cloud`）
- genai カード一覧の上に検索欄 `provider-search-input`（placeholder「プロバイダーを検索…」）があり、入力した文字列でプロバイダーを絞り込む。プロバイダー表示名（`AdapterKind::as_str()`）・アダプターキー（`AdapterKind::as_lower_str()`）・既定の環境変数名のいずれかを大文字小文字を無視して部分一致で照合し、一致なしのときは「一致するプロバイダーがありません」を表示する。検索文字列は `Controller::provider_search` に保持し、設定フルページを開くたびに空へ戻す
- 各カードの内容:
  - プロバイダーボタン `provider-{key}`: アイコンとラベル（`AdapterKind::as_str()`）、環境変数名のヒント（例: `環境変数: OPENAI_API_KEY`、キー不要のアダプタは `APIキー不要（ローカル）`）。押すとそのプロバイダーを選択する
  - オン/オフボタン `toggle-provider-{key}`（`Check`/`X` と「オン」「オフ」）
  - API キー入力欄 `provider-key-input-{key}`（`masked` で既定は伏字。右の目アイコンボタン `toggle-provider-key-visible-{key}` で表示/非表示を切り替え、値は変化しない。placeholder は環境変数名の案内）。入力した値は API キーの上書きとして保存する
  - モデル取得状態の表示（読み込み中は「モデルを読み込み中…」、失敗時は「モデルを取得できません: ...」）
  - 選択中のプロバイダーのカードだけ、モデルドロップダウンを表示する:
    - 見出し `モデル（{AdapterKind::as_str()}）`
    - 検索付きドロップダウン `provider-model-select`（トリガー `provider-model-trigger`、検索欄 `provider-model-search`）。モデル名を大文字小文字を無視した部分一致で絞り込め、一致なしは「一致するモデルがありません」。選ぶと `Controller::select_model` で選択モデルを切り替える
    - トリガーには選択中のモデル名を表示する。モデルが選択されていないとき（プロバイダー選択直後でモデル未取得の場合など）は空文字を表示し、プレースホルダ文言は出さない
    - 取得済みモデルが無い場合は「モデルがありません」、読み込み中は「モデルを読み込み中…」を表示する
- 旧「プロバイダーを登録」「編集」「削除」ダイアログと `providers.json` は廃止した。旧 `providers.json` が残っていても読み込まない
- `settings.json` に保存されるプロバイダー設定:
  - `provider_api_keys`: `{ "<adapter key>": "<api key>" }`。空文字・空白のみは保存時に除去する
  - `provider_enabled`: `{ "<adapter key>": true | false }`。ユーザーがオン/オフを切り替えた明示的な上書きだけを保存する

### オン/オフの既定値

`provider_enabled` に明示的な値が無いプロバイダーは、次の規則で有効/無効が決まる:

1. `provider_api_keys` に空でない上書きキーがあれば有効
2. それ以外は `AdapterKind::default_key_env_name()` の環境変数が空でなく設定されていれば有効
3. どちらも無ければ無効

ヘッドレステスト（`data_dir()` が `None`）では環境変数を無視し、上書きキーが無ければ無効のままにする（テストを環境変数に依存させないため）。

- API キー入力欄に値を入れると、明示的にオフへ切り替えていない限り自動で有効になる
- オンにすると `Controller::refresh_provider_models` がモデル一覧の取得を開始する
- オフにすると、そのプロバイダーはチャットのモデル選択・設定のミニモデル選択・送信先・補助モデルから除外される
- 選択中のプロバイダーをオフにすると選択が解除される（`selected_provider = None`、`selected_model = ""`。ヘッドレステストでは Mock にフォールバック）。別のプロバイダーを選択中に非選択のプロバイダーをオフにしても選択は維持される
- API キー入力欄からフォーカスが外れたとき（`on_blur`）と Enter 送信時（`on_submit`）にも、有効なプロバイダーならモデル一覧を再取得する

### API キーの解決

- genai 標準の環境変数を既定として使う。主な環境変数は `OPENAI_API_KEY`（OpenAI / OpenAIResp）、`ANTHROPIC_API_KEY`、`GEMINI_API_KEY`、`GROQ_API_KEY`、`XAI_API_KEY`、`OPEN_ROUTER_API_KEY`、`QWEN_CLOUD_API_KEY`、`OPENCODE_GO_API_KEY`、`OLLAMA_API_KEY`（Ollama Cloud）など。一覧は `AdapterKind::default_key_env_name()` で確認できる
- アプリで API キーを入力した場合は、`src/agent/genai_provider.rs` の `build_client` が `Client::builder().with_auth_resolver_fn(...)` で上書きキーを返す `AuthResolver` を設定する。genai の解決順は「上書きキーがあれば `AuthData::from_single(key)`、無ければ `None` を返してアダプタ既定（環境変数）にフォールバック」
- API キーの上書きは `settings.json` に平文で保存される（ローカル PC 前提。OS の資格情報ストアは未使用）。セッションや会話には保存しない

## モデル一覧とモデル選択

### モデル一覧の取得

- `genai_provider::list_models(kind, api_keys)` が `Client::all_model_names(kind, ProviderConfig::default())` を呼ぶ。クライアントは `build_client` と同じ上書きキー付きで作る
- 取得結果は trim・空除去・ソート・重複除去して `Controller::provider_models`（`BTreeMap<String, ProviderModelState>`: `loading` / `models` / `error`）に保存する。プロバイダーごとの世代番号（`provider_fetch_seqs`）で最新の取得要求だけを反映し、古い応答や無効化後に返った応答は無視する
- 実アプリでは `refresh_enabled_provider_models` が起動時に有効なプロバイダーを順に取得する。ヘッドレステストではネットワークを使わず、プロバイダーごとの決定的なモデル一覧（`mock_provider_models`）を使う:
  - OpenAI: `gpt-4o-mini`, `gpt-4o`, `o3-mini`
  - OpenAIResp: `gpt-5-mini`, `gpt-5`
  - Anthropic: `claude-sonnet-4-5`, `claude-haiku-4-5`
  - Groq: `llama-3.3-70b-versatile`, `openai/gpt-oss-20b`
  - Ollama: `llama3.2`, `qwen2.5-coder`
  - その他: `{key}-model-a`, `{key}-model-b`
- プロバイダーを選択した時点でモデルが未取得・未選択なら、取得完了時に先頭モデルを自動選択する（`apply_provider_models`）
- 取得失敗時はエラー文字列を `ProviderModelState::error` に保存し、プロバイダーカードに表示する

### モデル選択 UI

- チャット入力欄の下のモデル選択 `chat-model-select`（トリガー `chat-model-trigger`）:
  - 有効かつモデルが取得できているプロバイダーのモデルを、プロバイダー名（`AdapterKind::as_str()`）のグループ見出しで表示する
  - 検索欄 `chat-model-search`（placeholder「モデルを検索」）でモデル名を部分一致絞り込みできる。一致なしは「一致するモデルがありません」。検索は開くたびに空から始まる
  - 選択値は `プロバイダーキー + \u{1f} + モデル名`。選ぶと `Controller::select_provider_model` がプロバイダーとモデルをまとめて保存する
  - トリガー表示は `Provider / model`（`Provider` は `AdapterKind::as_str()`、未選択時は「モデルを選択」）、幅は文字数に応じて 128〜280px で可変。ポップアップは最小幅 160〜320px
  - 有効でモデルを持つプロバイダーが無いときは非表示
- 設定「全般」タブのミニモデル選択 `title-model-select`（タイトル生成、検索欄 `title-model-search`）と `judge-model-select`（承認判定、検索欄 `judge-model-search`）:
  - 先頭に未設定の選択肢（「使用しない（先頭のメッセージから生成）」「未設定（手動承認へフォールバック）」）、続いて有効なプロバイダーのモデルをプロバイダー名でグループ化して並べる
  - 検索欄でモデル名を部分一致絞り込みできる（一致なしは「一致するモデルがありません」）
  - 選択結果は `ModelChoice { provider: "<adapter key>", model: "<model>" }` として `settings.json` の `title_model` / `judge_model` に保存する。`Controller::select_title_model` / `select_judge_model` は既知のプロバイダーキーかつ有効なプロバイダーのモデルだけを受け付ける
  - プロバイダーをオフにしている間は保存済みの選択を残したまま、選択肢から外して実質未設定として扱う（タイトルは先頭メッセージから生成、判定は手動承認へフォールバック）。オンに戻すと再び選択肢と設定に復帰する
  - 起動時・保存時にプロバイダーキーが未知の場合は `reconcile_model_settings` が未設定に戻す
- 選択中のプロバイダーとモデルはセッションの `selected_provider`（アダプターキー、旧形式の大文字や別名も `parse_adapter_key` で読み替え）と `selected_model` に保存し、セッション選択・起動時に復元する。プロバイダーが無効・未知なら未選択に戻す

## 独自プロバイダー（OpenAI 互換）

### 設定と管理

- `src/custom_provider.rs`（NSH 非依存）が型・正規化・`/models` 取得・解析を担当する
- `settings.json` の `custom_providers` は `CustomProviderConfig` の配列:
  - `id`: 安定した内部 ID（`custom-1`, `custom-2`, ...）。セッションやミニモデル選択では `custom:<id>` をプロバイダキーとして保存する
  - `name`: 一意の表示名（大文字小文字を無視して重複拒否）
  - `base_url`: OpenAI 互換 API のベース URL（末尾 `/` は正規化で除去。`http://` または `https://` で始まること）
  - `api_key`: 任意の Bearer トークン。空なら `/models` 取得時に Authorization ヘッダーを付けない（送信は genai の OpenAI アダプタ仕様上ダミーキー `local` を使う）
  - `enabled`: 既定 `true`。オフのプロバイダはモデル選択・送信・ミニモデル・起動時取得から除外する
  - `models`: `/models` から取得したキャッシュ。各モデルは `id`, `max_context_tokens?`, `pricing { input?, output?, cache_read?, cache_write? }`
  - `models_fetched_at?`: 最後に成功した取得時刻（Unix ミリ秒）
- 保存・読み込み時に `custom_provider::normalize_providers` が各フィールドを trim し、空の ID/名前/URL や大文字小文字を無視した重複 ID/名前を先勝ちで除去する。API キーは trim する。価格は負・非有限の値を `None` に落とす
- 追加フォームの検証は名前必須、`http://`/`https://` で始まる URL 必須（空白不可）、名前の大文字小文字を無視した重複拒否。成功時はフォームを空にして保存し、`enabled=true` のまま即座に `/models` を取得する
- 独自プロバイダータブの上部にテンプレート（`custom-provider-templates`）があり、3カテゴリ（`cloud`「クラウド」/ `gateway`「ゲートウェイ」/ `local`「ローカル」）のカード（`custom-template-category-{category}`）に `custom_provider::TEMPLATES` のボタン（`custom-provider-template-{id}`）を縦並びで表示する。押すと追加フォームの名前とベース URL を埋め（API キー欄は保持）、エラーを消す。選択中（フォームの名前・URL が一致）のボタンは primary 背景＋primary_foreground になる:
  - クラウド: OpenAI (`https://api.openai.com/v1`), DeepSeek (`https://api.deepseek.com`), xAI (`https://api.x.ai/v1`), Groq (`https://api.groq.com/openai/v1`), Qwen (`https://dashscope-intl.aliyuncs.com/compatible-mode/v1`)
  - ゲートウェイ: OpenCode (`https://opencode.ai/inference/openai/v1`), OpenCode Go (`https://opencode.ai/inference/go/v1`), OpenRouter (`https://openrouter.ai/api/v1`), Vercel AI Gateway (`https://ai-gateway.vercel.sh/v1`), Inworld AI (`https://api.inworld.ai/v1`)
  - ローカル: Ollama (`http://localhost:11434/v1`), Niko1221/Strata (`http://127.0.0.1:47831/v1`)
- 追加フォームの API キー `custom-provider-key-input`（伏字・右の目アイコン `toggle-custom-provider-key-visible-draft` で表示切替）と、登録済みカードの `custom-provider-key-input-{index}`（伏字・`toggle-custom-provider-key-visible-{index}`）は入力中は `Controller::custom_provider_key_drafts` に保持し、フォーカスアウト・Enter・再取得・オン/オフ時にプロバイダ設定へ反映して保存する（入力のたびにカード一覧を再構築してフォーカスを失わないため）。表示切替状態は `Controller::revealed_api_keys` に持ち、設定を開き直すと隠す
- オンにしたとき、API キーを変更したとき、再取得ボタン、起動時に有効なプロバイダは `/models` を取得する。同一プロバイダーの取得要求は世代番号（`custom_provider_fetch_seqs`）で管理し、古い応答が新しい成功結果やエラーを上書きしないようにする。失敗時は既存のキャッシュを消さず、一時エラー（`custom_provider_errors`）をカードと選択中モデル一覧に表示する。読み込み中でモデル未取得のときも「モデルがありません」ではなく「モデルを読み込み中…」を表示する
- 追加した独自プロバイダは genai プロバイダと同じく、チャットのモデル選択・設定「全般」のタイトル生成/承認判定ミニモデル・送信・補助モデルにプロバイダ名のグループで表示される

### `/models` の取得とメタデータ

- `custom_provider::fetch_models(base_url, api_key)` が共有 `reqwest::Client`（接続再利用・30 秒タイムアウト）で `GET {base_url}/models`（`Accept: application/json`、キーがあれば `Authorization: Bearer <key>`）を呼び、JSON を解析する。レスポンスは `{ "data": [ ... ] }` または配列を受け付ける。レスポンス本文は 8 MiB を上限とし、超えたらエラーにする。ベース URL は `reqwest::Url` で検証し、`http`/`https` とホストが必須、クエリ・フラグメント・URL 内のユーザー名/パスワードは拒否する
- 各モデルは `id`（無ければ `name`）を取り込み、空 ID と重複 ID（先勝ち）を除く
- 最大コンテキスト `max_context_tokens` は次の優先順で最初に見つかった正の整数（数値または数値文字列）を使う:
  1. `context_length`
  2. `max_input_tokens`
  3. `context_window`
  4. `max_model_len`
  5. `max_tokens`
  6. `top_provider.context_length`（OpenRouter 形式のフォールバック）
  7. `limit.context`（新形式）
- 料金はトークン単価（`f64`）として保持する。値は数値または数値文字列で、負・非有限・解析不能は未取得扱い:
  - 入力: `pricing.prompt` / `pricing.input` / `input_cost_per_token` / `prompt_cost_per_token` / `prompt_token_cost` / `cost.text.input.price`
  - 出力: `pricing.completion` / `pricing.output` / `output_cost_per_token` / `completion_cost_per_token` / `completion_token_cost` / `cost.text.output.price`
  - キャッシュ読取: `pricing.input_cache_read` / `pricing.cache_read` / `input_cache_read` / `cache_read` / `input_cache_read_cost_per_token` / `cache_read_input_token_cost` / `cache_read_cost_per_token` / `cost.text.input.cache.read`
  - キャッシュ書込: `pricing.input_cache_write` / `pricing.cache_write` / `input_cache_write` / `cache_write` / `input_cache_write_cost_per_token` / `cache_creation_input_token_cost` / `cache_write_cost_per_token` / `cost.text.input.cache.write`
  - `pricing.prompt` のようなドット付きフラットキー（`"pricing.prompt": "..."`）もフォールバックとして読む
- カードには最大コンテキストを `最大コンテキスト: 128k トークン` の形で、料金を 1M トークンあたりに換算して `料金（1Mトークン）: 入力 $1 / 出力 $2 / キャッシュ読取 $0.1 / キャッシュ書込 $0.125` の形で表示する（未取得の項目は表示しない）
- 選択中の独自プロバイダーモデルに `max_context_tokens` があれば、右レビューペインのコンテキスト使用量・自動圧縮しきい値の上限として使う。genai プロバイダーや未取得モデルでは無効

### 送信経路

- `Controller::build_provider` は独自プロバイダ選択時に `ProviderConfig { kind: AdapterKind::OpenAI, custom_endpoint: Some(CustomEndpoint { base_url, api_key }), .. }` を作る
- `genai_provider::build_custom_client` が `Client::builder().append_provider_config(AdapterKind::OpenAI, (Endpoint::from_owned("{base_url}/"), AuthData::from_single(key)))` でクライアントを作り、通常チャット・サブエージェント・補助モデル（`CompletionTarget::custom_endpoint`）が同じ OpenAI アダプタ経由で `{base_url}/chat/completions` を呼ぶ
- テスト用の `build_custom_client` 単体テストで、エンドポイント末尾スラッシュとトークン（空なら `local`）を確認する

## 認証・送信経路（genai）

### 通常ターン

- `Controller::active_provider` が `GenaiProvider`（`src/agent/genai_provider.rs`）を作り、`ProviderConfig { kind, model, api_keys, agents_md, skills_catalog, prompt_settings, mode, mcp_tools, tool_scope, custom_endpoint }` を渡す（独自プロバイダーでは `custom_endpoint` に `CustomEndpoint { base_url, api_key }` を入れ、`kind` は `AdapterKind::OpenAI`）。`Controller::build_provider(ToolScope)` が通常ターン（`ToolScope::All`）とサブエージェント（`ToolScope::ReadOnly`）を作り分ける
- `GenaiProvider::stream_turn` はワーカースレッドで genai の `Client` を作り、`Client::exec_chat_stream(ModelIden::new(kind, model), ChatRequest, ChatOptions)` を実行する
- `ChatRequest` は `ChatRequest::from_system(system_prompt(...))` に `ChatMessage` を追加して作る:
  - `ProviderMessage::User` → `ChatMessage::user`
  - `ProviderMessage::Assistant` → テキストと `ContentPart::ToolCall`（引数 JSON をパースし、失敗時は文字列のまま）
  - `ProviderMessage::Tool` → `ToolResponse::new(call_id, content)` の Tool メッセージ
  - `ProviderMessage::Summary` → `[Summary of the earlier conversation]\n...` を付けた user メッセージ
  - Action モードのみ `tools` に組み込み 9 ツール（`Tool::new(name).with_description(...).with_schema(...)`）に加えて接続済み MCP サーバーのツール（`ProviderConfig::mcp_tools`、`mcp__<server>__<tool>`）を設定する。Chat モードでは `tools` を付けず、システムプロンプトも Chat 用（スキルカタログ・ツール用デフォルトセグメント・MCP ツールなし）。`ProviderConfig::scope()` が `ToolScope::ReadOnly`（サブエージェント）のときは読み取り専用の組み込み 4 ツール（`list_files` / `search_files` / `read_file` / `read_skill`）だけを渡す
- ストリーミングは `ChatOptions::default().with_capture_tool_calls(true)`。`ChatStreamEvent::Chunk` を `ProviderEvent::TextDelta` として送り、`ChatStreamEvent::End` の `captured_tool_calls()` から `ToolCall { id, name, arguments }` を取り出して `ProviderEvent::ToolCalls` を送る。ツール呼び出しが無ければ `ProviderEvent::Done`
- 停止・キャンセルは、ストリーム開始前の接続待ちも含めて `cancel` フラグを 100ms ごとに確認し、立っていればリクエスト/ストリームを破棄して終了する。ストリーム中も 100ms ごとのタイマーと競合させ、応答イベントが 300 秒届かない場合は UI 側の待機をタイムアウトにする。エラーは `ProviderEvent::Error` として UI に渡す
- Chat モードでツール呼び出しが返った場合は従来どおり `Controller` が「Chat モードではツールを利用できません。」エラーでターンを止める

### 補助モデル（タイトル生成・承認判定・コンテキスト圧縮）

- `src/agent/complete.rs` の `complete_text` → `genai_provider::complete_text` が `CompletionTarget { provider_key, model, api_keys, custom_endpoint }` を受け取り、genai なら `Client::exec_chat(ModelIden::new(kind, model), ...)`、独自なら `build_custom_client` の OpenAI クライアントで `ChatRequest::from_user(prompt).with_system(chat用システムプロンプト)` を実行し、`into_first_text()` を返す（非ストリーミング、ツールなし）
- `title::generate_title` / `approval::judge_action` / `compact::summarize` は `CompletionTarget` を受け取る（`Controller::make_completion_target` が `custom:<id>` を独自エンドポイントへ、genai キーをアダプターと API キー上書きへ解決する）
- セッションタイトル: 最初のユーザーメッセージ送信時に、設定の `title_model`（有効なプロバイダーのみ）があればバックグラウンドで `generate_title` を呼ぶ。返答は `clean_title` で整形し、`apply_generated_title` がセッション ID で保存先を探して更新する。未設定・失敗時は先頭メッセージ由来のタイトルのまま
- 承認判定: `ApprovalPolicy::Auto` は `judge_model` があれば `judge_action` をバックグラウンド実行し、`low` のときだけ提案を自動承認する。`medium` / `high`・失敗・未設定時は手動確認に残す
- コンテキスト圧縮: `Controller::start_compaction` が現在のチャットプロバイダー・モデルで `compact::summarize` を呼ぶ。Mock（ヘッドレステストで未選択）時はネットワークを使わず `compact::MOCK_SUMMARY` を返す
- genai の `OpenCodeGo` アダプターは `OPENCODE_GO_API_KEY` を使い、genai 側のエンドポイント・プロトコル選択（OpenAI 互換 / MiniMax 系 Anthropic 互換）に任せる。ただし `genai 0.7.7` は OpenCode Go が必須とする `x-opencode-session` ヘッダー対応（上流 PR #421、`opencode_go` のチャットリクエストに `x-opencode-session` を付与。無いと HTTP 400 `MissingSessionID`）より前のリリースなので、`src/agent/genai_provider.rs` の `with_opencode_go_session` が `ChatOptions::with_extra_headers` で `x-opencode-session: ses_<process>_<nanos>`（プロセス内で安定したフォールバック ID）を付与する。通常のストリーミングチャット（`exec_chat_stream`）と補助モデルの `complete_text`（`exec_chat`）の両方に適用する。独自プロバイダーでもベース URL が OpenCode Go のエンドポイント（`https://opencode.ai/inference/go/v1`）なら同じヘッダーを付与し、`https://opencode.ai/inference/openai/v1` など他のエンドポイントには付けない。genai を PR #421 以降を含む版へ上げた場合はこの回避策を外す。以前のアプリ独自の `x-opencode-session` ヘッダー注入（genai に任せる方針で廃止したもの）とは別に、現在は 0.7.7 の欠落を補う目的でのみ持っている

## Action / Chat モード

- `AgentMode` はセッションごとの実行モードで、`Action`（既定）と `Chat` がある。`Controller::mode` に保持し、`SessionData::mode` として保存・復元する（旧セッションファイルは `Action` 扱い）
- **Action**: ツール定義（組み込み 9 ツール + 接続済み MCP ツール）をリクエストに含める。システムプロンプトは有効なデフォルトセグメント + ユーザー追加セグメント + `AGENTS.md` + スキルカタログ。ツール呼び出しは承認フローに従う（MCP ツールは全件承認必須、[mcp.md](mcp.md)）
- **Chat**: ツールを送らず、ツール用のデフォルトセグメントとスキルカタログも使わない。システムプロンプトは `CHAT_MODE_SEGMENT` + ユーザー追加セグメント + `AGENTS.md`
- 切替 UI: 入力欄・送信ボタンの下の段で承認ポリシー選択の左隣にある `chat-mode-action` / `chat-mode-chat` ボタン（`chat-mode-toggle`）。切替時に `select_mode` がセッションを保存する

## 承認ポリシーとリスク判定

- `ApprovalPolicy` は Action モードの変更系提案（ファイル変更・コマンド実行）の承認方法を決める。`Controller::approval_policy` に保持し、`SessionData::approval_policy` としてセッションごとに保存・復元する（旧セッションファイルは `Manual`）。Chat モードではツールを渡さないため実質的に作用しない
- **手動承認（`Manual`、既定）**: 提案は `Pending` のままレビューペインに表示され、ユーザーが承認・拒否する
- **自動判断（`Auto`）**: 提案作成時にバックグラウンドで `approval::judge_action` を実行する。判定モデルは設定の「全般」タブで指定した `judge_model`（`ModelChoice { provider, model }`）。プロンプトにはファイルパスと変更前後の内容（各 3,000 文字まで切詰め）またはコマンド全文を含め、`low` / `medium` / `high` の1語で答えさせる。返答は `parse_risk` で解析し、`Low` のみ `resolve_proposal(id, true)` で自動承認、`Medium` / `High` は `Pending` のまま手動確認に残す。判定モデル未設定・リクエスト失敗・解析不能・結果到着時に別セッションを表示中・提案が既に処理済みの場合は自動承認せず手動確認にフォールバックする
- **フルアクセス（`FullAccess`）**: 作成した全提案を `resolve_proposal(id, true)` で即時承認する。ファイルはその場で適用、コマンドは非同期で実行され、提案の状態はセッションに保存されるが、レビューペインに決定済み提案の履歴一覧は表示しない
- 切替 UI: コンポーザー下段の `approval-policy-select`（トリガー `approval-policy-trigger`）で `手動承認` / `自動判断` / `フルアクセス` を選ぶ。モード切替とモデル選択の間に配置し、切替時に `select_approval_policy` がセッションを保存する
- 判定モデルは設定の `judge-model-select` で選び、`AppSettings::judge_model` として `settings.json` に保存する。選択肢は「未設定（手動承認へフォールバック）」+ 有効なプロバイダーごとのモデル

## 設定ファイル

`settings.json`（`AppSettings`、`src/settings.rs`）の例:

```json
{
  "schema_version": 1,
  "title_model": { "provider": "openai", "model": "gpt-4o-mini" },
  "judge_model": { "provider": "openai_resp", "model": "gpt-5-mini" },
  "auto_compact": true,
  "notify_response": false,
  "send_key": "enter",
  "theme_mode": "system",
  "provider_api_keys": { "groq": "gsk_..." },
  "provider_enabled": { "groq": true, "ollama": false },
  "custom_providers": [
    {
      "id": "custom-1",
      "name": "My Gateway",
      "base_url": "https://gateway.example/v1",
      "api_key": "sk-...",
      "enabled": true,
      "models": [
        {
          "id": "model-a",
          "max_context_tokens": 128000,
          "pricing": {
            "input": 0.000001,
            "output": 0.000002,
            "cache_read": 0.0000001,
            "cache_write": 0.000000125
          }
        }
      ],
      "models_fetched_at": 1766400000000
    }
  ]
}
```

- `title_model` / `judge_model` は未設定なら `null`。プロバイダーキーは `AdapterKind::as_lower_str()`、モデルは名前空間なしのモデル名
- `notify_response` は設定「全般」タブのレスポンス通知のオン/オフ（既定 `false`、`settings.json` に保存）。オンのときだけエージェントの応答完了時に `nsh` の Notifications（`show_notification`、`nsh.json` の `capabilities.notifications: true`）で通知する。TUI では通知しない
- コンテキスト上限の手動設定は削除した。右レビューペインのコンテキスト使用量は、選択中の独自プロバイダーモデルの `max_context_tokens`（`/models` から取得）を上限にし、genai プロバイダー・プロバイダー未選択・最大コンテキスト未取得のモデルでは無効（「無効」表示）になる。自動圧縮のしきい値もこの上限が有効なときだけ使う。旧 `settings.json` の `context_limit_tokens` は読み込み時に無視される
- `provider_api_keys` / `provider_enabled` は空でも `{}` として保存される。旧ファイルにこれらが無い場合は空として読み込む
- `disabled_skills` は設定「スキル」タブのオフにしたスキル名、`mcp_servers` は設定「MCP」タブで登録した MCP サーバー（省略時は空配列、詳細は [mcp.md](mcp.md)）。検索テンプレートから追加したサーバーは内部タグ `"for": "search"` を持ち、一覧では「検索プロバイダー」と「MCP一覧」のカテゴリに分けて表示する
- `custom_providers` は設定「プロバイダー」タブの独自プロバイダー（省略時は空配列）。取得済みモデルの料金・最大コンテキストもここにキャッシュとして保存する
- 旧 `providers.json` は読み書きしない

## 環境変数（初期プロバイダー）

`providers.json` の環境変数シードは廃止した。genai の各アダプターが既定の環境変数を読むため、たとえば `OPENAI_API_KEY` を設定していれば OpenAI が既定で有効になり、起動時にモデル一覧を取得する。設定画面で API キーを上書きすることもできる。

```powershell
$env:OPENAI_API_KEY = "sk-..."
nsh run
```

## セキュリティ上の注意

- API キーの上書きを入力した場合は `settings.json` に平文で保存される。環境変数のみを使う場合はファイルに書き出さない
- トークンや API キーは履歴・セッションファイル（`sessions/*.json`）には書き出さない
- 実アプリではプロバイダー未選択・全プロバイダー無効の状態で送信するとエラーになる。ヘッドレステストのみ、未選択時は Mock が使われる

## ダイアログ UI の実装メモ

- 設定フルページ（`settings_dialog`）はモーダルではなく、`shell()` の `show_settings` による表示切替でワークスペースと入れ替える。ヘッダー右上の `close-settings-dialog`（`ArrowLeft`「戻る」）で閉じる。セッション削除確認モーダル（`sidebar::confirm_delete_session_dialog`）、MCP 編集モーダル（`mcp_panel::edit_mcp_dialog`）、会話エクスポートモーダル（`chat::export_dialog`）は共通の `modal_frame(label, panel)`（`src/ui/widgets.rs`）を使い、`shell()` ルートの子として並べる
- プロバイダー登録/編集/削除ダイアログ（`register_dialog.rs`）は genai 移行に伴い削除した
- プロバイダー一覧は `src/ui/providers_panel.rs`、MCP サーバー一覧・追加フォーム・編集モーダルは `src/ui/mcp_panel.rs` に分離している。各プロバイダーのカードは外側を静的なツリーで組み、オン/オフ・取得状態・選択中カードのモデルドロップダウンだけを内側の `dynamic` にする（API キー入力欄を `dynamic` の外に置くことで、1文字入力するたびに再構築されてフォーカスが外れるのを防ぐ）
- モデルのドロップダウンは `nsh_base::select()` を `searchable(true)`・`search_test_id("provider-model-search")` で使い、`value` は選択中プロバイダーが一致し `selected_model` が空でないときだけ `Some(...)`、それ以外は `None` を返す（トリガーも同じ条件でモデル名を表示し、未選択時は空にする）
- 独自プロバイダー一覧は `src/ui/providers_panel.rs` にあり、プロバイダータブ内の内側タブで genai と分ける。genai タブは `provider-genai-panel`（説明・`provider-search-input`・genai カード）、独自プロバイダータブは `provider-custom-panel` / `custom-providers-section`（説明・テンプレート・追加フォーム・カード一覧）を表示する。テンプレートは `custom-provider-templates` に3カテゴリ（`custom-template-category-cloud` / `gateway` / `local`、`Cloud` / `Network` / `DeviceDesktop` アイコン）でボタン `custom-provider-template-{id}` を並べ、押すと `Controller::apply_custom_provider_template` が名前と URL を埋める（API キーは保持）。追加フォームは `custom-provider-name-input` / `custom-provider-url-input` / `custom-provider-key-input` と `add-custom-provider` / `clear-custom-provider-draft`、エラーは `custom-provider-add-error`。カードは登録順の `custom-provider-{index}`・`toggle-custom-provider-{index}`・`custom-provider-key-input-{index}`・`refresh-custom-provider-{index}`・`remove-custom-provider-{index}`、選択中カードにはモデル一覧のアコーディオン `custom-provider-models`（トリガー `toggle-custom-provider-models-{index}`、既定で折りたたみ）と各モデル `custom-model-{index}`（最大コンテキスト・1M トークンあたり料金を表示し、押すとそのモデルを選択）を表示する。展開状態は `Controller::custom_provider_models_expanded`（プロバイダ ID ごと）に持ち、設定を開き直すとリセットされる
