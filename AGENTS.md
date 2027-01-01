# AGENTS.md — このリポジトリで作業する AI エージェント向けガイド

## このプロジェクトは何か

**fhrk-78/harness** は Rust と NSH で作られた Windows 向けデスクトップアプリです。AI エージェントのファイル変更・コマンド実行は、提案をユーザーが確認して承認した後に適用します。機能と使い方は [docs/overview.md](docs/overview.md) を参照してください。

## 必ず読むドキュメント

`README.md` は人間が管理します。作業前に、内容に該当する詳細ドキュメントを読みます。

| 作業内容 | 読むドキュメント |
|---|---|
| ビルド方法 | `CONTRIBUTING.md` |
| 全体像・機能・使い方・制限・ロードマップ | `docs/overview.md` |
| モジュール配置・依存の向き・非同期と owner・ブランディング | `docs/architecture.md` |
| セッションの保存先・ファイル形式・復元・切替・削除 | `docs/sessions.md` |
| genai プロバイダー管理、モデル、承認ポリシー、システムプロンプト、環境変数 | `docs/providers.md` |
| 独自 OpenAI 互換プロバイダー | `docs/custom-providers.md` |
| 編集ポリシー、ツール、パス安全性、スキル、コマンド実行・停止 | `docs/tools-and-safety.md` |
| MCP クライアント・設定・接続・承認 | `docs/mcp.md` |
| UI レイアウト・コンポーザー・モーダル・アイコン | `docs/ui.md` |
| テスト方針・Mock プロバイダー・テスト環境 | `docs/testing.md` |
| E2E の `id:` セレクタ一覧 | `docs/test-ids.md` |

複数領域にまたがる変更では、関係するドキュメントをすべて読みます。ドキュメントとコードが食い違う場合はコードを確認し、必要なドキュメントも更新します。

## 編集・実行の不変条件

- ファイル変更・コマンド実行・MCP 呼び出しは承認前に実行しない。提案として表示し、承認された場合だけ適用・実行する
- 拒否された提案では何も書き込まず、実行もしない
- 読み取り専用ツールは自動実行してよい
- 詳細な遵守事項と停止時の扱いは [docs/tools-and-safety.md](docs/tools-and-safety.md) を読む

## コマンド

```sh
nsh check          # cargo check + TS 型チェック
nsh test           # cargo test の後、tests/*.test.tsx をヘッドレス実行
cargo test         # 純 Rust コアの単体テストのみ（高速）
nsh run            # ネイティブホストでアプリを起動
cargo run          # Win32 バックエンドで直接起動
```

コードまたは UI を変更したら `nsh check` と `nsh test` を実行します。特定のテストは `nsh test --filter <名前>` で実行できます。

## コミット

- コミット前に`git branch --show-current`を実行し、もしdevelopに居るならば、`feat/*`を作成する
- ユーザーがコミットしないよう明示した場合と、コミットすべき変更がない場合を除き、機能追加毎にConventional Commits 形式に従いコミットをする
- コミットに付随して `CHANGELOG.md` のリスト先頭に変更内容を加筆する(要約して短文で)
- コミット前に `.agents/skills/git-commit/SKILL.md` を読み、手順・type / scope の選び方・禁止事項に従う
- `git push`・履歴の書き換え・`--amend` はユーザーの明示的な指示がない限り行わない

## 実装時の注意

- UI を変更するときは `.agents/skills/nsh-gui/SKILL.md` を読み、その手順に従う
- テストを追加・変更するときは [docs/testing.md](docs/testing.md) と [docs/test-ids.md](docs/test-ids.md) を確認する
- 実装配置・非同期タスク・NSH owner の詳細は [docs/architecture.md](docs/architecture.md)、UI レシピは [docs/ui.md](docs/ui.md) を参照する
