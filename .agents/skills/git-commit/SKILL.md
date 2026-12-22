---
name: git-commit
description: >-
  fhrk-78/harness で毎ターンの作業を Conventional Commits 形式でコミットするための
  リポジトリ固有スキル。変更内容の確認、検証、ステージ、type と scope の選び方、
  コミットメッセージ作成、コミット後の確認までを扱う。Use when finishing any work
  turn in this repository, when the user asks to commit, or when writing a
  Conventional Commit message.
---

# Git Commit（Conventional Commits・毎ターン）

このリポジトリでは、1 ターンの作業が終わったら変更を Conventional Commits 1.0.0 形式でコミットする。ユーザーがコミットしないよう明示した場合と、コミットすべき変更がない場合を除く。

## いつ・何をコミットするか

- コード・テスト・docs・スキルなど、そのターンに関連する変更をすべて 1 つ以上のコミットに含める（コミット漏れを残さない）
- 独立した論理変更が複数ある場合は分割してよいが、1 ターンの終わりには作業ツリーをきれいにする
- 自分が触っていない既存の変更はコミットしない。`git diff` で内容を確認し、関係するファイルだけをステージする
- ユーザーに「コミットしないで」と言われたらコミットしない

## 手順

1. 変更と履歴を確認する

   ```sh
   git status --short
   git diff --stat
   git diff
   git log --oneline -10
   ```

   既存の履歴から scope や summary の書き方を合わせる。マージ・リベース・cherry-pick・revert の進行中や未解決コンフリクトがある場合は、勝手にステージ・コミットせずユーザーに確認する。

2. 必要な検証を通す

   - UI やコードを変更した場合: `nsh check` と `nsh test` の両方を通す
   - 純 Rust のコアだけなら `cargo test`、特定テストだけなら `nsh test --filter <名前>` でもよい
   - docs・スキルだけの変更ならビルドは必須ではないが、内容とリンクを確認する

3. 関係するファイルだけをステージする

   ```sh
   git add -- <path>
   ```

   グロブはクォートする。`.env`、`credentials.json`、秘密鍵などの秘密情報はステージしない。

4. メッセージを作ってコミットする

   ```sh
   git commit -m "<type>(<scope>): <summary>" -m "<body>" -m "<footer>"
   ```

   段落ごとに `-m` を分ける。長い本文は一時ファイルに書いて `git commit -F <file>` でもよい。

5. コミット後を確認する

   ```sh
   git log -1 --stat --first-parent
   git status --short
   ```

   作業ツリーにそのターンの変更が残っていないことを確認する。

## メッセージ規則

```text
<type>(<scope>): <summary>

<body（任意）>

<footer（任意）>
```

- type は必須、scope・body・footer は任意。scope なしなら `<type>: <summary>`
- 1 行目は 72 文字以内、末尾に句点を付けない
- summary は既存履歴に合わせて日本語で簡潔に書く（例: `feat(mcp): 検索MCPのテンプレートを追加`）。英語で書く場合も命令形にする
- body には「何を変えたか」「なぜ変えたか」を書く
- footer は `Token: value` または `Token #value`（例: `Refs: #123`、`Closes: #123`）

### type

| type | 用途 |
|---|---|
| `feat` | 新機能 |
| `fix` | バグ修正 |
| `docs` | ドキュメントのみの変更 |
| `style` | ロジックを変えない整形 |
| `refactor` | 機能追加でも修正でもないコード整理 |
| `perf` | パフォーマンス改善 |
| `test` | テストの追加・変更 |
| `build` | ビルドシステム・依存関係の変更 |
| `ci` | CI 設定の変更 |
| `chore` | その他のメンテナンス |
| `revert` | 以前のコミットの取り消し |

### scope

固定リストはない。変更の中心となる領域を、既存の慣例（`mcp`、`tui`、`windows` など）を参考に臨機応変に短い小文字の英語で選ぶ。迷う場合やリポジトリ全体にまたがる変更では省略してよい。

例: `mcp`, `tui`, `windows`, `ui`, `providers`, `settings`, `skills`, `agent`, `docs`, `session`, `context`

### Breaking Changes

互換性を壊す変更はコロンの前に `!` を付けるか、`BREAKING CHANGE:` footer を書く。

```text
feat(mcp)!: 設定形式を変更

BREAKING CHANGE: 旧形式の設定は読み込まれません。
```

## 安全性

- `git push` はユーザーの明示的な指示がない限りしない
- `--amend`、`rebase`、`reset --hard`、履歴の書き換え、強制プッシュはユーザーの明示的な指示がない限りしない
- `--no-verify` はユーザーが指示しない限り使わない。フックで失敗したら原因を直してから再コミットする
- Git の設定を変更しない。空コミットを作らない
