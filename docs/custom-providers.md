# 独自プロバイダー（OpenAI 互換 / Gemini API / Claude API）

## 設定と管理

- `src/core/custom_provider.rs`（NSH 非依存）が型・正規化・`/models` 取得・解析を担当する
- 独自プロバイダーは 2 種類の API 形式に対応する（`CustomProviderApi`）:
  - `openai`: OpenAI 互換 API（`{base_url}/models`、`{base_url}/chat/completions`、`Authorization: Bearer`）— 既定
  - `gemini`: Google Gemini API（`{base_url}/models`、`{base_url}/models/{model}:generateContent`、`x-goog-api-key`）
  - `claude`: Anthropic Claude Messages API（`{base_url}/models`、`{base_url}/messages`、`x-api-key` と `anthropic-version`）
- `settings.json` の `custom_providers` は `CustomProviderConfig` の配列:
  - `id`: 安定した内部 ID（`custom-1`, `custom-2`, ...）。セッションやミニモデル選択では `custom:<id>` をプロバイダキーとして保存する
  - `name`: 一意の表示名（大文字小文字を無視して重複拒否）
  - `base_url`: API のベース URL（末尾 `/` は正規化で除去。`http://` または `https://` で始まること）
  - `api`: `openai` / `gemini` / `claude`。古い `settings.json` に無い場合は `openai`（当時の独自プロバイダーはすべて OpenAI 互換だった）
  - `api_key`: 任意の資格情報。OpenAI 互換は Bearer トークン、Gemini は `x-goog-api-key`、Claude は `x-api-key`。空なら `/models` 取得時に認証ヘッダーを付けない（Claude は `anthropic-version` だけ送る。送信は genai アダプタ仕様上ダミーキー `local` を使う）
  - `enabled`: 既定 `true`。オフのプロバイダはモデル選択・送信・ミニモデル・起動時取得から除外する
  - `models`: `/models` から取得したキャッシュ。各モデルは `id`, `max_context_tokens?`, `pricing { input?, output?, cache_read?, cache_write? }`
  - `models_fetched_at?`: 最後に成功した取得時刻（Unix ミリ秒）
- 保存・読み込み時に `custom_provider::normalize_providers` が各フィールドを trim し、空の ID/名前/URL や大文字小文字を無視した重複 ID/名前を先勝ちで除去する。API キーは trim する。価格は負・非有限の値を `None` に落とす
- 追加フォームの検証は名前必須、`http://`/`https://` で始まる URL 必須（空白不可）、名前の大文字小文字を無視した重複拒否。成功時はフォームを空にして保存し、`enabled=true` のまま即座に `/models` を取得する
- 追加フォームには API 形式のドロップダウン `custom-provider-api-select`（トリガー `custom-provider-api-trigger`、`Controller::set_custom_provider_api`）があり、`custom_provider::CustomProviderApi::ALL`（OpenAI 互換 `openai` / Gemini API `gemini` / Claude API `claude`）をこの順で並べる。初期値は OpenAI 互換（`CustomProviderApi::default()`）で、追加フォームをクリア・追加すると OpenAI 互換に戻る。テンプレートを押すとそのテンプレートの `api` も選択される。URL からの自動判定はせず、保存する `api` は常にドロップダウンの値になる
- 独自プロバイダータブの上部にテンプレート（`custom-provider-templates`）があり、3カテゴリ（`cloud`「クラウド」/ `gateway`「ゲートウェイ」/ `local`「ローカル」）のカード（`custom-template-category-{category}`）に `custom_provider::TEMPLATES` のボタン（`custom-provider-template-{id}`）を縦並びで表示する。押すと追加フォームの名前・ベース URL・API 形式を埋め（API キー欄は保持、API 形式はドロップダウンに反映）、エラーを消す。選択中（フォームの名前・URL が一致）のボタンは primary 背景＋primary_foreground になる:
  - クラウド: OpenAI (`https://api.openai.com/v1`), Gemini (`https://generativelanguage.googleapis.com/v1beta`, `gemini`), Claude (`https://api.anthropic.com/v1`, `claude`), DeepSeek (`https://api.deepseek.com`), xAI (`https://api.x.ai/v1`), Groq (`https://api.groq.com/openai/v1`), Qwen (`https://dashscope-intl.aliyuncs.com/compatible-mode/v1`)
  - ゲートウェイ: OpenCode (`https://opencode.ai/inference/openai/v1`), OpenCode Go (`https://opencode.ai/inference/go/v1`), OpenRouter (`https://openrouter.ai/api/v1`), Vercel AI Gateway (`https://ai-gateway.vercel.sh/v1`), Inworld AI (`https://api.inworld.ai/v1`)
  - ローカル: Ollama (`http://localhost:11434/v1`), Niko1221/Strata (`http://127.0.0.1:47831/v1`)
- 登録済みカードの見出しには API 形式（`custom_providers.api_openai`「OpenAI 互換」/ `custom_providers.api_gemini`「Gemini API」/ `custom_providers.api_claude`「Claude API」）を `{api} / {url} / モデル {count} 件` の形で表示する
- 追加フォームの API キー `custom-provider-key-input`（伏字・右の目アイコン `toggle-custom-provider-key-visible-draft` で表示切替）と、登録済みカードの `custom-provider-key-input-{index}`（伏字・`toggle-custom-provider-key-visible-{index}`）は入力中は `Controller::custom_provider_key_drafts` に保持し、フォーカスアウト・Enter・再取得・オン/オフ時にプロバイダ設定へ反映して保存する（入力のたびにカード一覧を再構築してフォーカスを失わないため）。表示切替状態は `Controller::revealed_api_keys` に持ち、設定を開き直すと隠す
- オンにしたとき、API キーを変更したとき、再取得ボタン、起動時に有効なプロバイダは `/models` を取得する。同一プロバイダーの取得要求は世代番号（`custom_provider_fetch_seqs`）で管理し、古い応答が新しい成功結果やエラーを上書きしないようにする。失敗時は既存のキャッシュを消さず、一時エラー（`custom_provider_errors`）をカードと選択中モデル一覧に表示する。読み込み中でモデル未取得のときも「モデルがありません」ではなく「モデルを読み込み中…」を表示する
- 追加した独自プロバイダは genai プロバイダと同じく、チャットのモデル選択・設定「全般」のタイトル生成/承認判定ミニモデル・送信・補助モデルにプロバイダ名のグループで表示される

### `/models` の取得とメタデータ

- `custom_provider::fetch_models(api, base_url, api_key)` が共有 `reqwest::Client`（接続再利用・30 秒タイムアウト）で `GET {base_url}/models`（`Accept: application/json`、キーがあれば `openai` は `Authorization: Bearer <key>`、`gemini` は `x-goog-api-key: <key>`、`claude` は `x-api-key: <key>` と `anthropic-version: 2023-06-01`）を呼び、JSON を解析する。レスポンスは `{ "data": [ ... ] }` または配列（OpenAI 互換）、`{ "models": [ ... ] }`（Gemini）を受け付ける。レスポンス本文は 8 MiB を上限とし、超えたらエラーにする。ベース URL は `reqwest::Url` で検証し、`http`/`https` とホストが必須、クエリ・フラグメント・URL 内のユーザー名/パスワードは拒否する
- Claude の `/models` は `data` 配列（`id` / `max_input_tokens` / `max_tokens`）で OpenAI 互換と同じ解析を使い、`has_more` が true なら `last_id` を `after_id` クエリに付けて最大 20 ページまで続きを取得する（同じカーソルが繰り返されたら停止）。
- 各モデルは `id`（無ければ `name`）を取り込み、空 ID と重複 ID（先勝ち）を除く。Gemini のモデル名は `models/` 前置きを外して `id` にする。Gemini で `supportedGenerationMethods` があり `generateContent` を含まないモデル（埋め込みなど）は除外する
- 最大コンテキスト `max_context_tokens` は次の優先順で最初に見つかった正の整数（数値または数値文字列）を使う:
  1. `context_length`
  2. `max_input_tokens`
  3. `context_window`
  4. `max_model_len`
  5. `max_tokens`
  6. `top_provider.context_length`（OpenRouter 形式のフォールバック）
  7. `limit.context`（新形式）
  - Gemini レスポンスは `inputTokenLimit` → `outputTokenLimit` の順で読む
- 料金はトークン単価（`f64`）として保持する。値は数値または数値文字列で、負・非有限・解析不能は未取得扱い:
  - 入力: `pricing.prompt` / `pricing.input` / `input_cost_per_token` / `prompt_cost_per_token` / `prompt_token_cost` / `cost.text.input.price`
  - 出力: `pricing.completion` / `pricing.output` / `output_cost_per_token` / `completion_cost_per_token` / `completion_token_cost` / `cost.text.output.price`
  - キャッシュ読取: `pricing.input_cache_read` / `pricing.cache_read` / `input_cache_read` / `cache_read` / `input_cache_read_cost_per_token` / `cache_read_input_token_cost` / `cache_read_cost_per_token` / `cost.text.input.cache.read`
  - キャッシュ書込: `pricing.input_cache_write` / `pricing.cache_write` / `input_cache_write` / `cache_write` / `input_cache_write_cost_per_token` / `cache_creation_input_token_cost` / `cache_write_cost_per_token` / `cost.text.input.cache.write`
  - `pricing.prompt` のようなドット付きフラットキー（`"pricing.prompt": "..."`）もフォールバックとして読む
- カードには最大コンテキストを `最大コンテキスト: 128k トークン` の形で、料金を 1M トークンあたりに換算して `料金（1Mトークン）: 入力 $1 / 出力 $2 / キャッシュ読取 $0.1 / キャッシュ書込 $0.125` の形で表示する（未取得の項目は表示しない）
- 選択中の独自プロバイダーモデルに `max_context_tokens` があれば、右レビューペインのコンテキスト使用量・自動圧縮しきい値の上限として使う。genai プロバイダーや未取得モデルでは無効

### 送信経路

- `Controller::build_provider` は独自プロバイダ選択時に `ProviderConfig { kind: genai_provider::custom_adapter_kind(api), custom_endpoint: Some(CustomEndpoint { base_url, api_key, api }), .. }` を作る（`openai` なら `AdapterKind::OpenAI`、`gemini` なら `AdapterKind::Gemini`）
- `genai_provider::build_custom_client(api, base_url, api_key)` が `Client::builder().append_provider_config(kind, (Endpoint::from_owned("{base_url}/"), AuthData::from_single(key)))` でクライアントを作り、通常チャット・サブエージェント・補助モデル（`CompletionTarget::custom_endpoint`）が対応するアダプタ経由でリクエストする:
  - `openai`: `{base_url}/chat/completions`（OpenAI 互換）
  - `gemini`: `{base_url}/models/{model}:streamGenerateContent?alt=sse`（ストリーミング）または `:generateContent`（補助モデル）。ベース URL は例として `https://generativelanguage.googleapis.com/v1beta`
  - `claude`: `{base_url}/messages`（`x-api-key` と `anthropic-version: 2023-06-01`、`stream: true` で SSE）。ベース URL は例として `https://api.anthropic.com/v1`
- テスト用の `build_custom_client` 単体テストで、エンドポイント末尾スラッシュとトークン（空なら `local`）、Gemini のアダプター種別とエンドポイント、Claude の `AdapterKind::Anthropic` とエンドポイントを確認する
