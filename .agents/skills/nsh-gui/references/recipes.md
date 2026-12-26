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
    .test_id("cancel-delete-session")
    .px_4()
    .py_2()
    .rounded_md()
    .border_1()
    .border_color(move || theme().border)
    .bg(move || theme().card)
    .on_press(move || ctrl.cancel_delete_session())
    .child(icon_label(Tabler::X, "キャンセル", move || {
        theme().foreground
    }))
```

- レビューペインの「拒否」は `.bg(move || theme().secondary)` + `secondary_foreground`
- 背景 `card` のボタンは `card` 上に置く前提。密集した 1 行のアイコンボタンも同じ形

### 破壊的ボタン

```rust
button()
    .test_id("confirm-delete-session")
    .px_4()
    .py_2()
    .rounded_md()
    .bg(move || theme().destructive)
    .on_press(move || ctrl.confirm_delete_session())
    .child(icon_label(Tabler::Trash, "削除する", move || {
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

「選択中は primary 背景＋primary_foreground、非選択は card 背景＋border＋foreground」。`ctrl.signal.get()` を各クロージャで読むため、クロージャごとに `Controller` を clone する。genai プロバイダーの例は `src/ui/settings/providers/genai.rs` の `provider_card` を参照（`AdapterKind` をキーにし、`provider_enabled(kind)` と `selected_provider` で背景・文字色を切り替える）。プロバイダータブの内側タブは `provider_tab_item`（`provider_tab` の `Genai` / `Custom`）を参照。

タブボタン（`settings/mod.rs` の `tab_item`）は `nsh_base` の `tab()` を使い、`.selected(move || ctrl.settings_tab.get() == tab)` と `.on_press(move |_: &()| ctrl.settings_tab.set(tab))` で選択状態と切替を接続する。`tab` は `Copy` の enum（`SettingsTab`）。背景の primary と文字色の primary_foreground は `Tabs` の `indicator_style` と選択タブの `icon_label` の色クロージャで切り替える。

## 入力欄

- `searchable(true)` の `Select`・`Combobox` は検索欄の test_id を `search_test_id` で指定できる（例: `chat-model-search`、`title-model-search`）。検索は開くたびに空から始まり、アプリ側の `query` を渡さなければ自動でフィルタされる
- 自前の絞り込み入力を置くときは、絞り込み対象の一覧と**同じ `dynamic` の中に `input()` を置かない**こと（1文字入力するたびに `dynamic` が再構築されて入力欄が作り直され、フォーカスが外れて1文字しか入らない）。入力欄は外側に固定し、一覧だけを内側の `dynamic` にする

```rust
input()
	.test_id(&format!("provider-key-input-{key}"))
	.w_full()
	.placeholder(placeholder)
	.value({
		let ctrl = ctrl.clone();
		move || ctrl.provider_api_key(kind)
	})
	.on_change({
		let ctrl = ctrl.clone();
		move |value: &str| ctrl.set_provider_api_key(kind, value.to_string())
	})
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

### パネルの骨格（セッション削除確認ダイアログより）

```rust
when(
    { let ctrl = ctrl.clone(); move || ctrl.session_delete.get().is_some() },
    move || {
        let close_ctrl = ctrl.clone();
        let cancel_ctrl = ctrl.clone();
        let confirm_ctrl = ctrl.clone();
        modal_frame("セッションを削除", {
            view()
                .test_id("confirm-delete-session-dialog")
                .w(px(420.0))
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
                        .child(icon_label(Tabler::AlertTriangle, "セッションを削除", move || theme().foreground))
                        .child(/* close button */),
                )
                // 本文・フッターのボタン（キャンセル / 削除する）
        })
    },
)
```

- 設定フルページのパネルは `show_settings` 中のワークスペースと入れ替わる `view().test_id("settings-dialog").flex_1().min_h_0().w_full().flex_col()`。ヘッダー（`px_6().py_3().border_b_1()`、左に `icon_label(Tabler::Settings, "設定", ...)`、右に `close-settings-dialog` の `icon_label(Tabler::ArrowLeft, "戻る", ...)`）の下は `view().flex_1().min_h_0().w_full().flex_row()` にし、左に幅 220 の card 背景のナビゲーション列（`view().w(px(220.0)).h_full().flex_col().gap_2().p_3().border_r_1().bg(theme().card)`、`label(Tabler::ListDetails, "カテゴリ")` の下に `tabs().orientation(Axis::Vertical).flex_col().gap_1().w_full()`）、右に `view().flex_1().min_w_0().min_h_0().h_full().flex_col().role(AccessibilityRole::TabPanel)` と `scroll().test_id("settings-content").flex_1().min_h_0().w_full()` を置く。スクロール内容は `items_center().p_6()`、内側は `max_w(px(760.0)).flex_col().gap_4()`
- タブ項目は `tab().selected(|| ctrl.settings_tab.get() == tab).on_press(move |_: &()| ctrl.settings_tab.set(tab))`（テスト用に `.test_id("settings-tab-...")`）。選択インジケータは `tabs()` の `.indicator_style(|s| s.left(px(0.0)).right(px(0.0)).top(px(2.0)).bottom(px(2.0)).rounded_md().bg(theme().primary))`。タブの文字色は選択状態で `primary_foreground` / 通常 `foreground` を返す `icon_label` にする
- 設定フルページへの項目追加は タブごとのファイルのパネル関数へ: 全般タブは `src/ui/settings/general.rs` の `general_panel(ctrl)`、インターフェイスタブは `interface.rs` の `interface_panel(ctrl)`、プロバイダータブは `src/ui/settings/providers/mod.rs` の `providers_panel(ctrl)`（genai 側は `providers/genai.rs`、独自プロバイダー側は `providers/custom.rs`）、MCP タブは `src/ui/settings/mcp/mod.rs` の `mcp_panel(ctrl)`、システムプロンプトタブは `system_prompt.rs` の `system_prompt_panel(ctrl)`、スキルタブは `skills.rs` の `skills_panel(ctrl)`。各パネルは `impl IntoElement + use<>`（または `AnyElement`）にし、中は `view().flex_col().gap_2()` に設定行を並べる。タブの enum は `controller::SettingsTab`
- 設定フルページは `src/ui/mod.rs` の `shell()` 内の `dynamic` で `show_settings` を見て `settings::settings_page(&ctrl)` と `app_layout(&ctrl)` を `.into_element()` で切り替える。モーダルではないので `modal_frame` は使わない（`modal_frame` はセッション削除確認や `mcp_panel::edit_mcp_dialog` の編集モーダル、`chat::export_dialog` のエクスポートモーダルなど、`shell()` 直下の子として重ねるダイアログ用）
- 開閉状態は `Controller` の `Signal<bool>`（例: `show_settings`）と `Signal<Option<...>>`（削除確認対象 `session_delete` など）。開くメソッドで状態をセットし、閉じるメソッドで後始末する
- genai のプロバイダー一覧は独自登録ダイアログを持たない。`settings/providers/genai.rs` の `provider_card` は外側のカードを静的に組み、オン/オフ・取得状態・選択中モデル一覧だけを内側の `dynamic` にする（API キー入力欄を `dynamic` の外に置き、入力のたびにフォーカスが外れないようにする）

### モーダルの閉じるボタン

- 基本はヘッダー右上に×ボタンを1つ置く（既存の設定・セッション削除確認ダイアログと同じ）:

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
    Mcp,
    SystemPrompt,
    Skills,
    About,
}
```

- タブ列: 設定フルページ左の `view().w(px(220.0)).h_full().flex_col().gap_2().p_3().border_r_1().bg(theme().card)` に `label(Tabler::ListDetails, "カテゴリ")` と `tabs().orientation(Axis::Vertical).flex_col().gap_1().w_full()`（`nsh_base` の `Tabs` / `Tab`）を置く。タブは `tab().selected(...).on_press(...).test_id(...)`、インジケータは `indicator_style`
- 内容: 右の `view().flex_1().min_w_0().min_h_0().h_full().flex_col().role(AccessibilityRole::TabPanel).child(scroll().test_id("settings-content").flex_1().min_h_0().w_full().child(...))`
- `when` の条件は `let ctrl = ctrl.clone(); move || ctrl.settings_tab.get() == SettingsTab::Providers` のように毎回 clone する
- 開くたびに先頭タブへ戻したいなら `open_settings()` で `self.settings_tab.set(SettingsTab::General)` する
- `shell()` は `show_settings` が true の間 `settings::settings_page(&ctrl)` を `dynamic` でワークスペースと入れ替える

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

- チャット欄: `view().flex_1().h_full().flex_col().min_w_0()`。ヘッダーは `border_b_1`、スレッドは `scroll().flex_1().w_full().min_h_0()`。コンポーザーは `border_t_1` の2段構成で、上段は `候補パネル（composer_candidates） → 入力欄 → 送信/停止`、下段は `Action/Chat 切替（chat-mode-toggle） → 承認ポリシー選択（approval-policy-select） → モデル選択` を並べる（どちらも `flex_row`、上段は `w_full`）。`Controller::send` は送信前に trim した入力欄を判定し、`/exit` で `nsh_core::element::desktop::quit()`、`/compact` で `compact_context()` を実行して入力欄を空にし、会話には追加しない。入力が `/...` の途中なら、入力欄の上に `slash_command_candidates`（`slash-command-candidates`、`slash-candidate-compact` / `slash-candidate-exit`）を `dynamic` で表示し、押すと入力欄へ補完して `input_ref.focus()` する（入力欄は `dynamic` の外に置いてフォーカスを保つ）。`@` メンションは `src/core/mentions.rs`（NSH 非依存）が解析し、`composer_candidates` が `mention-candidates` パネル（候補ボタン `mention-candidate-{name}`）をスラッシュコマンド候補と排他で表示する。送信時に `Controller::resolve_mentions` が `@/path` を `Workspace::read`、`@skill-name` を `SkillCatalog::doc_body` で解決して `ProviderMessage::User::attachments` に添付し（解決できないものは `エラー:` に表示）、`agent::message_with_attachments` がプロバイダ送信用の本文に `[Attached context: ...]` 見出し付きで連結する
- 送信キーが `Enter+Ctrlで送信` のとき、`chat.rs` は `ctrl+enter` を `on_key_with(..., When::Always)` で束縛し、`composer_focused` のときだけ `Controller::send` を呼ぶ。ただし `Controller::effective_send_key` は TUI（`nsh_core::element::idiom() == Idiom::Terminal`）では常に `SendKey::Enter` を返すため、TUI では `submit_behavior` が `Submit` になり `ctrl+enter` 束縛も張られない（`src/core/settings.rs::SendKey::effective` / `available_in_terminal`）。TUI の設定画面では「Enter+Ctrlで送信（TUI では利用不可）」を disabled 表示し、注記を出す
- レビューペイン: `view().w(px(420.0)).h_full().flex_col().flex_shrink_0().bg(move || theme().card).border_l_1().border_color(move || theme().border)`。TUI では `review_pane_width(window().width.0, true)` で幅をウィンドウの 29%・184〜420 に可変し、サイドバーも `sidebar_width`（22%・168〜280）で狭い端末でもチャット欄が潰れないようにする。ヘッダーは `px_4().py_3().border_b_1()`、最下部のコンテキスト使用量フッター（`context-usage`）は `border_t_1()` で区切る。提案が無いときもフッターが最下部に来るよう、提案領域は `flex_1` で伸ばす。決定済み提案の履歴一覧は表示しない
- `DiffView` を入れる枠は `view().flex_1().min_h_0().rounded_md().border_1().border_color(...).overflow_hidden()` にして `.child(diff_view().old_value(...).new_value(...).layout(DiffLayout::Unified).flex_1())`
- ユーザーメッセージは `view().w_full().flex_col().items_end()` に `view().max_w(px(560.0)).rounded_lg().px_4().py_3().bg(move || theme().secondary)`、文字は `px(14.0)` + `secondary_foreground`。コピーボタン `copy-message-{index}` はメッセージの横に並べず、下に置く（横に並べると本文の折り返しが壊れる）。コピー後の通知 `copy-notice` は `shell()` の子として `overlay().left_0().right_0().top_0()` に中央寄せし、`pointer_events(PointerEvents::None)` を付けて数秒で消す（`set_timeout`）。ユーザーメッセージとエージェントのメッセージ（`ProviderMessage::Assistant` の Markdown 本文・コピーボタン）は折りたたまず常に表示する
- エージェントのツール呼び出し（`ProviderMessage::Assistant` の `tool_calls`）と結果（`ProviderMessage::Tool`）は、連続する複数ステップを一続きのツール実行としてまとめ、`nsh_base` の `Accordion`（`chat-thread-accordion`、`multiple(true)`）の1項目に格納して既定で折りたたむ（ユーザー発言・`tool_calls` の無いエージェント応答・要約が来たら区切る）。キーは `tool-group-{start_index}`、展開状態は `Controller::expanded_tool_groups: Signal<BTreeSet<String>>` が持つ。トリガーは `toggle-tool-calls-{start_index}`、パネルには各呼び出しの `ツール: name arguments` と各結果（成功/失敗アイコン・ラベル・4,000 文字上限の本文）を時系列順に並べる。`ProviderMessage::Summary` は「会話の要約」カードとして既定で表示する
- チャットのスレッドのコンテナは `view().selectable(true)` で、ユーザーメッセージと AI の `TextView` をまたいでテキスト選択できる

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








