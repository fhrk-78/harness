# 26.beta-2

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
