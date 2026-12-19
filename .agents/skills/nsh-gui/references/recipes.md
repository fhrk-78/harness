# GUI レシピ集（コード片）

`src/ui/` の既存コードから抜き出した、このリポジトリで使う部品の書き方。新しい UI はまずここに近いものを探して真似する。

## インポートの基本

```rust
// ビュー: src/ui/<region>.rs
use nsh_base::{button, input, theme};                 // 使うものだけ
use nsh_core::prelude::*;                              // view, text, scroll, signal, dynamic, when, px など
use nsh_icon_tabler::{Icon, Tabler, icon, labeled_icon};

use super::controller::Controller;
use super::widgets::{field_caption, icon_label, label, modal_frame};
```

- `#[component]` は `src/lib.rs` の `App` だけ。領域は通常の関数 `pub(super) fn sidebar(ctrl: &Controller) -> impl IntoElement`
- `widgets.rs` のヘルパーは `pub(super)`

## テーマトークン（`nsh_base::theme()`）

| 用途 | フィールド |
|---|---|
| アプリ背景 / 基本文字 | `background`, `foreground` |
| カード / カード上の文字 | `card`, `card_foreground` |
| ポップオーバー | `popover`, `popover_foreground` |
| 主アクション | `primary`, `primary_foreground` |
| 副アクション・ユーザー吹き出し | `secondary`, `secondary_foreground` |
| 補助面 / 補助文字 | `muted`, `muted_foreground` |
| 強調・ホバー | `accent`, `accent_foreground` |
| 破壊的操作・エラー | `destructive` |
| 枠線・入力枠・フォーカス | `border`, `input`, `ring` |
| サイドバー | `sidebar`, `sidebar_foreground`, `sidebar_primary`, `sidebar_primary_foreground`, `sidebar_accent`, `sidebar_accent_foreground`, `sidebar_border`, `sidebar_ring` |
| 角丸 | `radius: Points`（`Length::from(theme().radius)`） |
| フォント | `font_sans`, `font_mono` |

- 色は必ず `move || theme().xxx` のクロージャで渡す（`bg`, `text_color`, `border_color` は `IntoReactive` を受ける）
- 例外の直値: モーダル背景 `rgba(0x00000073)`、破壊的ボタン上の白 `AdaptiveColor::rgb(0xffffff, 0xffffff)`
- カスタム色が必要なら `AdaptiveColor::rgb(light, dark)`（両方に `0xRRGGBB`）

## ボタン

### 主ボタン（プライマリ）

```rust
button()
    .test_id("register-provider")
    .px_4()
    .py_2()
    .rounded_md()
    .bg(move || theme().primary)
    .on_press(move || ctrl.action())
    .child(icon_label(Tabler::Check, "登録", move || {
        theme().primary_foreground
    }))
```

### 副ボタン（カード）

```rust
button()
    .test_id("cancel-register-provider")
    .px_4()
    .py_2()
    .rounded_md()
    .border_1()
    .border_color(move || theme().border)
    .bg(move || theme().card)
    .on_press(move || ctrl.cancel())
    .child(icon_label(Tabler::X, "キャンセル", move || {
        theme().foreground
    }))
```

- レビューペインの「拒否」は `.bg(move || theme().secondary)` + `secondary_foreground`
- 背景 `card` のボタンは `card` 上に置く前提。密集した 1 行のアイコンボタンも同じ形

### 破壊的ボタン

```rust
button()
    .test_id("delete-provider")
    .px_4()
    .py_2()
    .rounded_md()
    .bg(move || theme().destructive)
    .on_press(move || ctrl.ask_delete_provider())
    .child(icon_label(Tabler::Trash, "削除", move || {
        AdaptiveColor::rgb(0xffffff, 0xffffff)
    }))
```

### アイコンだけのボタン

意味をスクリーンリーダーに伝えるため `labeled_icon` を使う。必ず `test_id` を付ける。

```rust
button()
    .test_id("close-settings-dialog")
    .px_2()
    .py_2()
    .rounded_md()
    .on_press(move || close_ctrl.close_settings())
    .child(
        labeled_icon(Tabler::X, "閉じる")
            .size(px(16.0))
            .text_color(move || theme().muted_foreground),
    )
```

### 選択状態を持つボタン（プロバイダ選択・モデル選択・タブ）

「選択中は primary 背景＋primary_foreground、非選択は card 背景＋border＋foreground」。`ctrl.signal.get()` を各クロージャで読むため、クロージャごとに `Controller` を clone する。

```rust
fn provider_button(ctrl: &Controller, name: Option<String>, label: &str, test_id: &str) -> impl IntoElement {
    let ctrl = ctrl.clone();
    let selection_for_bg = name.clone();
    let selection_for_color = name.clone();
    let glyph = if name.is_some() { Tabler::Api } else { Tabler::Flask };
    button()
        .test_id(test_id)
        .w_full()
        .px_3()
        .py_2()
        .rounded_md()
        .border_1()
        .border_color(move || theme().border)
        .bg(move || {
            if ctrl.selected_provider.get() == selection_for_bg {
                theme().primary
            } else {
                theme().card
            }
        })
        .on_press({
            let ctrl = ctrl.clone();
            move || ctrl.select_provider(name.clone())
        })
        .child(icon_label(glyph, label, move || {
            if ctrl.selected_provider.get() == selection_for_color {
                theme().primary_foreground
            } else {
                theme().foreground
            }
        }))
}
```

タブボタン（`settings_dialog.rs` の `tab_button`）も同じ考え方で、`ctrl.settings_tab.get() == tab` で背景と文字色を切り替える。`tab` は `Copy` の enum（`SettingsTab`）。

## 入力欄

- `searchable(true)` の `Select`・`Combobox` は検索欄の test_id を `search_test_id` で指定できる（例: `chat-model-search`、`title-model-search`）。検索は開くたびに空から始まり、アプリ側の `query` を渡さなければ自動でフィルタされる
- 自前の絞り込み入力を置くときは、絞り込み対象の一覧と**同じ `dynamic` の中に `input()` を置かない**こと（1文字入力するたびに `dynamic` が再構築されて入力欄が作り直され、フォーカスが外れて1文字しか入らない）。入力欄は外側に固定し、一覧だけを内側の `dynamic` にする

```rust
view()
    .flex_col()
    .gap_1()
    .child(field_caption("名前"))
    .child(
        input()
            .test_id("provider-name-input")
            .w_full()
            .value({
                let ctrl = ctrl.clone();
                move || ctrl.new_name.get()
            })
            .placeholder("例: Local")
            .on_change({
                let ctrl = ctrl.clone();
                move |value: &str| ctrl.new_name.set(value.to_string())
            }),
    )
```

- Enter で確定する入力（ワークスペースのパス）は `.on_submit({ let ctrl = ctrl.clone(); move |_: &str| ctrl.open_workspace() })` を足す
- 1 行に「入力＋ボタン」を並べるときは `view().flex_row().items_center().gap_2()` に `input().flex_1().min_w_0()` とボタンを置く
- ラベルは `field_caption("...")`（12px muted）、セクション見出しは `label(Tabler::FolderOpen, "ワークスペース")` を使い分ける

## モーダル

### 共通フレーム

`src/ui/widgets.rs` の `modal_frame(label, panel)` が次をまとめて行う。これを使わずに自前で `dialog()` を書かない。

- `dialog().label(label).animation(ModalAnimation::Fade)`（スライドではなくフェードイン）
- 窓サイズ `w(window().width)` × `h(window().height)` の子ビューを中央寄せ（`flex_col + items_center + justify_center`）
- 背景 `rgba(0x00000073)` + `.backdrop_blur(px(12.0))`
- `.on_press(|| {})` で背面へのクリックを通さない

**注意**: `overlay().inset_0()` や `view().absolute().inset_0()` を `dialog()` の外や `when` の内側に置くと、左上 (0, 0) に寄る。中央寄せは必ず `dialog()` の子として行う（`modal_frame` はそうなっている）。

### パネルの骨格（登録/編集ダイアログより）

```rust
when(
    move || ctrl.show_register.get(),
    move || {
        let close_ctrl = ctrl.clone();
        let cancel_ctrl = ctrl.clone();
        let submit_ctrl = ctrl.clone();
        modal_frame("プロバイダを登録", {
            view()
                .test_id("register-dialog")
                .w(px(460.0))
                .flex_col()
                .gap_3()
                .rounded_lg()
                .border_1()
                .border_color(move || theme().border)
                .bg(move || theme().background)
                .text_color(move || theme().foreground)
                .p_4()
                // ヘッダー
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .justify_between()
                        .child(icon_label(Tabler::Plus, "プロバイダを登録", move || theme().foreground))
                        .child(/* close button */),
                )
                // フィールド群 ...
                // エラー表示（ダイアログ内）
                .child(when(
                    { let ctrl = ctrl.clone(); move || ctrl.error.get().is_some() },
                    {
                        let ctrl = ctrl.clone();
                        move || {
                            text(move || format!("エラー: {}", ctrl.error.get().unwrap_or_default()))
                                .text_size(px(12.0))
                                .text_color(move || theme().destructive)
                        }
                    },
                ))
                // フッター
                .child(/* buttons */)
        })
    },
)
```

- 設定モーダルのパネルは `w(px(560.0)).h(px(520.0)).overflow_hidden().flex_col()` で、コンテンツを `view().flex_1().min_h_0().child(scroll().flex_1().child(view().flex_col().gap_3().p_4()...))` にする
- 設定モーダルへの項目追加は `src/ui/settings_dialog.rs` のパネル関数へ: 全般タブは `general_panel(ctrl)`（タイトル生成モデル・承認判定モデル選択）、プロバイダータブは `providers_panel(ctrl)`、システムプロンプトタブは `system_prompt_panel(ctrl)`。各パネルは `impl IntoElement + use<>` を付け、中は `view().flex_col().gap_2()` に設定行を並べる。タブの enum は `controller::SettingsTab`
- モーダルは `src/ui/mod.rs` の `shell()` に子として追加する。現在の順序は `settings_dialog` → `register_dialog` → `confirm_delete_dialog` で、後ろほど上に重なる
- 開閉状態は `Controller` の `Signal<bool>`（例: `show_settings`, `show_register`, `show_help`）と `Signal<Option<String>>`（編集対象、削除確認対象）。開くメソッドでフォームやエラーをリセットし、閉じるメソッドで後始末する

### モーダルの閉じるボタン

- 基本はヘッダー右上に×ボタンを1つ置く（既存の設定・登録ダイアログと同じ）:

```rust
button()
    .test_id("close-xxx-dialog")
    .px_2()
    .py_2()
    .rounded_md()
    .on_press(move || close_ctrl.close_xxx())
    .child(
        labeled_icon(Tabler::X, "閉じる")
            .size(px(16.0))
            .text_color(move || theme().muted_foreground),
    )
```

- フッターに主操作（登録・保存・削除する・OK など）がある場合も、閉じるボタンをヘッダーとフッターに重複させない
- 情報表示だけのモーダル（ヘルプ等）でフッターに「閉じる」ボタンを置くなら、ヘッダーの×は省略してよい。その場合のボタンは副ボタン（`card` 背景＋枠線）で、アイコンは `Tabler::X`、文言は「閉じる」、test_id は `close-xxx-dialog` にする
- 閉じる用途に `Tabler::Check` や主ボタン（primary）を使わない。OK/実行系の主操作があるときだけ primary を使う

### タブ付きダイアログ（設定）

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) enum SettingsTab {
    #[default]
    General,
    Providers,
    SystemPrompt,
}
```

- タブ行: `view().flex_row().items_center().gap_2().px_4().pt_3()` にタブボタン
- 内容: `view().flex_1().min_h_0().w_full().child(scroll().flex_1().w_full().child(view().flex_col().gap_3().p_4().child(when(...General...)).child(when(...Providers...))))`
- `when` の条件は `let ctrl = ctrl.clone(); move || ctrl.settings_tab.get() == SettingsTab::Providers` のように毎回 clone する
- 開くたびに先頭タブへ戻したいなら `open_settings()` で `self.settings_tab.set(SettingsTab::General)` する

## アコーディオンや折りたたみではなく「条件表示」

```rust
when(
    { let ctrl = ctrl.clone(); move || ctrl.some_flag.get() },
    { let ctrl = ctrl.clone(); move || view()... },
)
```

- `when` は真の間だけ子を作り、偽になると破棄する。保持したい状態は `Controller` のシグナルに置く
- 同じ位置で型を切り替える（送信ボタン⇔停止ボタン）ときは `dynamic(move || { if ctrl.busy.get() { button_stop() } else { button_send() } })` で両方の戻り値を `impl IntoElement` に揃える。型が揃わないときは `.into_element()` で `AnyElement` にする

## サイドバー（固定フッター）

```rust
view()
    .w(px(280.0))
    .h_full()
    .flex_shrink_0()
    .flex_col()
    .bg(move || theme().sidebar)
    .border_r_1()
    .border_color(move || theme().sidebar_border)
    .child(
        scroll()
            .flex_1()
            .min_h_0()
            .w_full()
            .child(
                view()
                    .w_full()
                    .flex_col()
                    .gap_3()
                    .p_3()
                    .text_color(move || theme().sidebar_foreground)
                    // ヘッダー・ワークスペース・セッション一覧・エラー ...
            ),
    )
    // 最下部に固定するフッター
    .child(
        view()
            .w_full()
            .p_3()
            .border_t_1()
            .border_color(move || theme().sidebar_border)
            .child(/* 設定ボタン */),
    )
```

## チャット欄・レビューペインのレイアウト

- チャット欄: `view().flex_1().h_full().flex_col().min_w_0()`。ヘッダーは `border_b_1`、スレッドは `scroll().flex_1().w_full().min_h_0()`。コンポーザーは `border_t_1` の2段構成で、上段は `入力欄 → 送信/停止`、下段は `Action/Chat 切替（chat-mode-toggle） → 承認ポリシー選択（approval-policy-select） → モデル選択` を並べる（どちらも `flex_row`、上段は `w_full`）
- レビューペイン: `view().w(px(420.0)).h_full().flex_col().flex_shrink_0().bg(move || theme().card).border_l_1().border_color(move || theme().border)`。ヘッダーは `px_4().py_3().border_b_1()`、履歴と最下部のコンテキスト使用量フッター（`context-usage`）は `border_t_1()` で区切る。提案が無いときも履歴とフッターが最下部に来るよう、提案領域は `flex_1` で伸ばす
- `DiffView` を入れる枠は `view().flex_1().min_h_0().rounded_md().border_1().border_color(...).overflow_hidden()` にして `.child(diff_view().old_value(...).new_value(...).layout(DiffLayout::Unified).flex_1())`
- ユーザーメッセージは `view().w_full().flex_col().items_end()` に `view().max_w(px(560.0)).rounded_lg().px_4().py_3().bg(move || theme().secondary)`、文字は `px(14.0)` + `secondary_foreground`
- ツール呼び出しカードは `rounded_md().p_3().bg(move || theme().muted)` + `text_size(px(12.0))` + `muted_foreground`

## widgets.rs のヘルパー

| ヘルパー | シグネチャ / 用途 |
|---|---|
| `icon_label(glyph, label, color)` | アイコン（16pt）＋ラベルを `gap_2` で横並び。色を両方に適用。戻り値は `impl IntoElement + use<T>`。`color` には `move || theme().xxx` を渡す |
| `label(glyph, text)` | セクション見出し。14pt アイコン＋12pt semibold＋muted 色。`label(Tabler::Plug, "プロバイダ")` |
| `field_caption(text)` | 入力欄上の 12pt muted キャプション |
| `tool_icon(name)` | ツール名 → `Tabler` アイコン。新しいツールを足したらここにも追加 |
| `modal_frame(label, panel)` | モーダルの共通フレーム（フェード・背景ブラー・中央寄せ・背面遮断） |
| `truncate(text, max_chars)` / `display_path(path)` / `proposal_title(kind)` / `decided_status_text(kind, status)` | 表示用の文字列整形 |

新しい共通部品は `widgets.rs` に追加し、特定の画面だけで使う部品はそのビューモジュール内の `fn` にする。

## アイコン

```rust
use nsh_icon_tabler::{Icon, Tabler, icon, labeled_icon};

icon(Tabler::FolderOpen).size(px(16.0))          // 装飾。周囲の text_color を継承
labeled_icon(Tabler::FolderSearch, "フォルダを選択") // アイコンだけの操作。読み上げラベル付き
```

- アイコン名は Tabler の名前を PascalCase にしたもの（`folder-open` → `Tabler::FolderOpen`、`file-diff` → `Tabler::FileDiff`、`player-stop` → `Tabler::PlayerStop`）
- 実在するか迷ったら `~/.cargo/registry/src/*/nsh-icon-tabler-0.2.5/src/icons.rs` を検索する。無い名前はコンパイルエラーになる
- アイコンの色だけ変えたいときは `icon(...).text_color(move || theme().muted_foreground)`、ラベルと同じ色なら `icon_label` を使う（親の `.text_color` を継承するため、ラベルだけに色を付けるとアイコンと別色になる）
- アイコンはテキストノードを増やさないので `app.texts()` による E2E には影響しない
