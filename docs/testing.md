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

- `workspace.rs`: パス検証・適用・競合・拒否、コマンド実行・終了コード・タイムアウト
- `agent::openai`: SSE チャンク解析、ツール呼び出し断片の結合、リクエスト生成、ローカル互換サーバーとのストリーミング、`/models` の解析と取得
- `agent::responses`: リクエストの input 変換、SSE イベント蓄積、エラーイベント、ローカル互換サーバーとのストリーミング
- `providers.rs`: モデル文字列パース、フォーム検証、upsert/remove、`resolve_model`、保存/復元、旧形式（`api` なし）のデフォルト
- `session.rs`: 保存・復元、旧形式・破損ファイルの扱い

## E2E テスト（`App.test.tsx`）

Mock プロバイダを選び、一時フォルダをワークスペースとして開き、以下を検証する:

- 送信 → ストリーミング表示 → 差分表示 → 承認でファイル反映 / 拒否で未反映
- コマンドの承認（出力表示）・拒否
- プロバイダ登録（API 種類の選択）とモデル切替
- 編集（リネーム・API 切替・キャンセル）・削除確認（キャンセルで編集に戻る／確定で Mock へフォールバック）
- 送信/停止ボタンの排他切替
- 停止時の提案拒否、新しい会話、ワークスペース未選択エラー

### テスト環境の注意点

- ヘッドレスの既定ビューポートはスマホサイズ（390×844）なので、`open(".", { width: 1280, height: 800 })` でデスクトップサイズを指定する
- `nsh.json` の `capabilities`（`homeDir` と `${homeDir}` の fs read/write）は `App.test.tsx` が `fs/promises` で一時ワークスペースを作るためのもの。Rust 側のファイルアクセスは capability の対象外（ゲートされない）
- `data_dir()` はヘッドレスでは `None` なので、セッション/プロバイダの永続化はテストに影響しない
- 既定の選択は Mock（`selected_provider = None`）なので、環境変数に `OPENAI_API_KEY` があっても Mock 前提の既存テストは影響を受けない

## Mock プロバイダ（決定論的）

`agent/mock.rs` の `MockProvider` はテスト・デモ用で、以下の応答を返す:

- ユーザー発言（「コマンド」を含まない）→ `hello.txt` の作成を提案（`write_file`）
- ユーザー発言（「コマンド」を含む）→ `echo mock-command-ok` の実行を提案（`run_command`）
- ツール結果 → 完了メッセージ
  - `Applied` で始まる → 「変更を適用しました。完了です。」
  - `Command finished` で始まる → 「コマンドを実行しました。完了です。」
  - その他 → 「変更は適用しませんでした。」

## test_id 一覧（`id:` セレクタ）

- ワークスペース: `workspace-input`（パスを直接編集し Enter = `on_submit` で適用。「開く」ボタンは無い）、`pick-folder`（フォルダ選択ダイアログ）
- プロバイダ: `provider-mock`（組み込み Mock）、`provider-profile-{index}`（登録プロファイル、0始まり）、`edit-provider-{index}`、`model-{index}`（選択中プロファイルのモデル）
- 登録/編集ダイアログ: 開く `open-register-dialog`、閉じる `close-register-dialog` / `cancel-register-provider`、フィールド `provider-name-input`, `provider-base-url-input`, `provider-token-input`, `provider-models-input`、API 種類 `api-chat-completions` / `api-responses`、モデル取得 `fetch-models`、保存 `register-provider`、編集時のみ `delete-provider`
- 削除確認ダイアログ: `confirm-delete-dialog`, キャンセル `cancel-delete-provider`、確定 `confirm-delete-provider`, 閉じる `close-confirm-delete-dialog`（キャンセルすると編集ダイアログに戻りフォーム内容は保持される）
- チャット/レビュー: `message-input`, `send`, `stop`, `new-conversation`, `approve`, `reject`
- レイアウト検証用: `register-dialog`（E2E でビューポート中央 ±4px を検証）
