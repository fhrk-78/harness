---
name: nsh-gui
description: >-
  fhrk-78/harness の NSH + Rust GUI を設計・変更するためのリポジトリ固有スキル。
  サイドバー、チャット欄、レビューペイン、モーダル、設定タブ、ボタン、入力欄、
  アイコン、レイアウト、見た目、test_id、tests/*.test.tsx の E2E、docs 更新までを
  一貫して行うときに使う。Use when adding or changing UI in this repository
  (screens, panels, settings tabs, dialogs/modals, buttons, inputs, icons,
  layout, styling, or headless UI tests).
---

# NSH Rust GUI の作成・変更手順（fhrk-78/harness）

このリポジトリの UI は `src/ui/` の Rust + NSH コンポーネントで書く。見た目は `nsh_base::theme()` のトークンと既存のレシピに合わせ、状態は `Controller` のシグナル、検証は `tests/*.test.tsx` と `nsh check` / `nsh test` で行う。詳細なコード片と落とし穴は必要に応じて references を読む。

## 最初に読む

1. `AGENTS.md` と `docs/ui.md`（必須）
2. 変更対象に応じて `docs/architecture.md` / `docs/providers.md` / `docs/testing.md`
3. `src/ui/mod.rs` と触るビュー（`sidebar.rs` / `chat.rs` / `review.rs` / `settings/<tab>.rs` / `widgets.rs`）
4. 似た UI が既にあるなら、その実装をそのまま踏襲する（新しい見た目を発明しない）

## 変更は4層に分ける

1. **状態とアクション** — `src/ui/controller.rs`
   - 画面の状態は `pub(super) field: Signal<T>` を `Controller` に追加し、`Controller::new()` で初期化する
   - 操作は `pub(super) fn action(&self)` を追加。UI から呼ぶメソッドは `pub(super)`、`new` と `ui::shell` は `pub(crate)`
   - 複数シグナルを変えるなら `batch(|| { ... })`。永続化対象なら最後に `save_session()` / `save_profiles()`
   - 画面から読むだけのシグナルは `pub(super)` フィールドで公開（`ctrl.show_settings.get()` など）
2. **ビュー** — `src/ui/<region>.rs`
   - 既存の領域関数に追記するか、新しいモジュールを作って `src/ui/mod.rs` に `mod` を追加
   - 共通ヘルパーは `src/ui/widgets.rs` に置く（`icon_label`, `label`, `field_caption`, `modal_frame` など）
   - モーダルは `src/ui/mod.rs` の `shell()` に子として追加する。後ろに書くほど上に重なる（現在: settings → register → confirm delete）
3. **見た目** — 色は `theme()` のセマンティックトークンだけを使う
   - `move || theme().primary` のようにクロージャで渡す（ライト/ダーク切替に追従させる）
   - 直値はモーダル背景 `rgba(0x00000073)` と破壊的ボタン上の白 `AdaptiveColor::rgb(0xffffff, 0xffffff)` のみ
4. **テストと docs** — `tests/*.test.tsx` と `docs/` を必ず同じ変更で更新する

## デザインの基準（既存 UI に合わせる）

| 要素 | ルール |
|---|---|
| 余白 | Tailwind 4pt 刻み。`.p_3`=12, `.px_4`=16, `.py_2`=8, `.gap_2`=8, `.gap_3`=12 |
| 角丸 | ボタン・入力・小カードは `.rounded_md`、モーダルパネルとチャット吹き出しは `.rounded_lg` |
| 枠線 | `.border_1().border_color(move \|\| theme().border)`。サイドバーは `sidebar_border`。区切りは `border_t_1` / `border_b_1` / `border_l_1` |
| 文字 | caption・メタ・履歴は 12pt、空状態や説明は 13pt、本文 14pt、アプリ名 20pt。見出しは `font_weight(FontWeight::SEMIBOLD)` |
| アイコン | 14pt（小見出し・インライン）、16pt（ボタン・カード）、22pt（ロゴ） |
| 幅・高さ | サイドバー 280、レビューペイン 420、設定モーダル 560×520、登録/編集モーダル 460、削除確認 420 |
| 背景の役割 | アプリ `background`、サイドバー `sidebar`、レビューペイン/カード `card`、ツールカード `muted`、ユーザー吹き出し `secondary`、破壊的 `destructive` |
| 文字色の役割 | 基本 `foreground`、カード上 `card_foreground`、補助 `muted_foreground`、サイドバー `sidebar_foreground`、primary 上 `primary_foreground`、secondary 上 `secondary_foreground` |

ボタンとヘルパーの具体的な書き方は [references/recipes.md](references/recipes.md) を参照。

## コアの UI レシピ（要約）

- セクション見出しは `label(Tabler::FolderOpen, "ワークスペース")` のように `widgets::label(アイコン, ラベル)` を使う
- アイコン付きボタンは `icon_label(Tabler::Send, "送信", move || theme().primary_foreground)` を `.child(...)` に渡す
- アイコンだけのボタンは `labeled_icon(Tabler::X, "閉じる").size(px(16.0))` でアクセシビリティラベルを付ける
- 入力は `input().test_id(...).value(|| ctrl.field.get()).on_change({ let ctrl = ctrl.clone(); move |v: &str| ctrl.field.set(v.to_string()) })`。Enter 実行は `.on_submit(...)`
- 条件分岐は `when(|| cond.get(), || view()...)`、動的ツリーは `dynamic(move || ...)`。`if` の分岐で型が変わるなら `.into_element()` で `AnyElement` にする
- 送信/停止のような排他切替は、同じ子の位置で `dynamic(move || if ctrl.busy.get() { stop_button() } else { send_button() })` にし、両方を同時に描画しない
- 固定フッターは外側を `view().flex_col().h_full()` にし、本文を `scroll().flex_1().min_h_0()`、フッターを区切り線付きで最後の子にする（サイドバー参照）
- チャットの自動スクロールは `element_ref()` + `effect(move || { signal.get(); ref.scroll_to_end(false); })`
- モーダルは必ず `widgets::modal_frame("タイトル", panel)` を使う（フェードイン・背景ブラー・中央寄せ・背面クリック遮断を内包）。`dialog()` の外に `overlay()` や `absolute()` を置くと左上 (0,0) に寄るのでやらない
- モーダルのパネルは `test_id("...-dialog")` を付け、閉じる操作は1箇所にまとめる。基本はヘッダー右上に×ボタン（`close-...-dialog`、`labeled_icon(Tabler::X, "閉じる")`）。フッターに主操作がある場合も閉じるボタンを重複させない。対象が情報表示だけのモーダルならフッターに副ボタンの「閉じる」だけでもよい。閉じる用途に `Tabler::Check` や primary ボタンを使わない
- 設定ダイアログに設定項目を足すときは `src/ui/settings/` のタブ別ファイル（`general.rs` の `general_panel`（全般タブ）、`interface.rs` の `interface_panel`（インターフェイスタブ）、`providers.rs` の `providers_panel`（プロバイダータブ）、`mcp.rs` の `mcp_panel`（MCP タブ）、`system_prompt.rs` の `system_prompt_panel`（システムプロンプトタブ）、`skills.rs` の `skills_panel`（スキルタブ））へ追加し、状態は `Controller` に置く。タブは `SettingsTab` enum（`src/ui/controller.rs`）
- 既定値が指定されていない新設定は、既存の挙動から自然な既定（例: 自動保存なら ON）を選び、docs とテストで明記する

## リアクティビティの落とし穴（重要）

- `move` クロージャごとに `Controller` を clone してからキャプチャする。外側の関数先頭でも `let ctrl = ctrl.clone();` しておく
- アクション内の読み取りは `get_untracked()`、バインディング内は `get()` を使い分ける（`Signal` は `Copy`）
- **`spawn` は現在の owner に紐づく**。`dynamic` 区域内のボタン等から直接 `spawn` せず、`Controller` が持つ App ルートの `owner` を使って `self.owner.run(|| spawn(async move { ... }))` とする（終了時にキャンセルされないように）
- ヘルパーが色クロージャを受け取る汎用関数を返すときは `-> impl IntoElement + use<T>` を付ける（`icon_label` 参照）。不要な場合は `-> impl IntoElement + use<>`（`providers.rs` の `providers_panel` 参照）
- 詳細と実際のコードは [references/state-and-pitfalls.md](references/state-and-pitfalls.md)

## 検証とドキュメント

```sh
nsh check                              # cargo check + TS 型チェック（速い）
nsh test --filter "<新しいテスト名>"   # 追加・変更した E2E だけ先に回す
nsh test                               # 仕上げに全体（cargo test + E2E）
cargo test                             # UI 以外の純 Rust の単体テストのみ
```

- `tests/*.test.tsx` はヘッドレス既定の 390×844 では狭いので `open("..", WINDOW)`（`tests/helpers.ts` の `{ width: 1280, height: 800 }`）で開く
- 操作は `id:` セレクタ（`app.press("id:...")`, `app.type`, `app.submit`, `app.clear`, `app.value`）。表示待ちは `waitFor("id:...")`、非表示待ちは `waitUntil(() => !app.shows("id:..."))`
- 位置の確認は `app.layout("id:...")`（`{ x, y, width, height }`）。モーダルは中央 ±4px、下部固定ボタンは下端付近にあることを確認している
- プロバイダ系 UI は設定モーダル内:「設定を開く（`open-settings-dialog`）→`settings-tab-providers`」してから操作する。モーダル表示中に背面の要素は操作しない
- ヘッドレステストでは `data_dir()` が `None` のときだけ組み込み Mock が使える（`mock_available`、`provider-mock` はテスト画面のみ表示）。実アプリでは Mock を表示せず、プロバイダ未選択なら送信エラーになる
- `data_dir()` はヘッドレスでは `None` で、セッションや `providers.json` の保存はテストに影響しない
- 新しい対話要素には `test_id` を付け、`docs/testing.md` の一覧を更新する

### docs の更新先

| 変更 | 更新する docs |
|---|---|
| 画面構成・各領域の挙動・アイコン使用箇所 | `docs/ui.md` |
| 追加/変更したテスト、test_id 一覧、テスト環境の注意 | `docs/testing.md` |
| 新しいモジュールファイル、依存の向き、非同期の注意 | `docs/architecture.md` |
| プロバイダ UI・API・登録/編集/削除の挙動 | `docs/providers.md` |
| ユーザーに見える機能・使い方・制限 | `docs/overview.md` |
| エージェント向けの作業ルール自体 | `AGENTS.md` |
| ツール語彙・`read_skill`・スキル探索・パス安全性 | `docs/tools-and-safety.md` |

## 仕上げのチェックリスト

- [ ] 新しい対話要素すべてに `test_id` を付け、既存の名前と重複していない
- [ ] 見た目は `theme()` トークンと既存のボタン・カード・見出しのレシピに揃っている
- [ ] モーダルは `modal_frame` を使い、`shell()` の順序に登録した
- [ ] 状態は `Controller` に置き、ビューにロジックを持ち込んでいない
- [ ] `tests/*.test.tsx` に操作フローのテストを追加し、既存のアサーション（空状態の文言など）が変わったら更新した
- [ ] `nsh check` と `nsh test` の両方が成功した
- [ ] 関係する `docs/` を更新した
- [ ] `.agents/skills/git-commit/SKILL.md` に従って Conventional Commits 形式でコミットした

## リファレンス

- [references/recipes.md](references/recipes.md) — ボタン・入力・モーダル・タブ・一覧選択・サイドバー固定フッター・ヘルパーのコードレシピ
- [references/state-and-pitfalls.md](references/state-and-pitfalls.md) — Controller の書き方、シグナル操作、spawn/owner、ライフタイム、非同期処理
- [references/testing-and-docs.md](references/testing-and-docs.md) — E2E の書き方、レイアウト検証、test_id 一覧、docs 更新の詳細



