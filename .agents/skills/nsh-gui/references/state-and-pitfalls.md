# 状態管理と落とし穴

## Controller の構造

`src/ui/controller.rs` の `Controller` が1インスタンスの全状態（シグナル）とアクションを持つ。ビューは**読むだけ**で、変更は `pub(super)` のアクションメソッドを通す。

```rust
#[derive(Clone)]
pub(crate) struct Controller {
    pub(super) show_settings: Signal<bool>,
    pub(super) settings_tab: Signal<SettingsTab>,
    // ...pub(super) の Signal<T>
    generation: Rc<Cell<u64>>,                    // プライベートでよい
    cancel: Rc<RefCell<Option<Arc<AtomicBool>>>>, // プライベートでよい
    owner: Owner,
    data_dir: Option<PathBuf>,
}

impl Controller {
    pub(crate) fn new() -> Self { /* signal(...) で初期化、保存データ復元 */ }
    pub(super) fn open_settings(&self) {
        batch(|| {
            self.settings_tab.set(SettingsTab::General);
            self.show_settings.set(true);
            self.error.set(None);
        });
    }
}
```

- `Controller` は `#[derive(Clone)]`。クローンはシグナルハンドル（`Copy`）のコピーなので安い
- UI から呼ぶアクションと読むフィールドは `pub(super)`、`lib.rs` から使う `Controller::new` と `ui::shell` だけ `pub(crate)`
- 画面状態をビューのローカルに持たず、必ず `Controller` に置く（テストと復元のため）
- 追加したフィールドは `Controller::new()` の構造体リテラルで必ず初期化する。永続化するなら復元処理も追加

## シグナルの読み書き

| 場所 | 使うメソッド |
|---|---|
| アクション内（イベントハンドラから呼ばれたとき） | `get_untracked()`。（同じアクション内で直前の変更を読みたいので追跡しない） |
| バインディング / `dynamic` / `when` のコールバック内 | `get()`（依存を登録する） |
| 書き込み | `.set(value)` / `.update(|v| ...)` |
| 複数シグナルをまとめて更新 | `batch(|| { a.set(..); b.set(..); })` |

```rust
// ビュー側: クロージャごとに ctrl を clone
.child(dynamic({
    let ctrl = ctrl.clone();
    move || match ctrl.agent_status() {
        Some(status) => view().child(icon_label(Tabler::Loader2, status.label(), move || theme().muted_foreground)).into_element(),
        None => view().into_element(),
    }
}))
```

- `Signal<T>` は `Copy` なので、`ctrl` を clone した上で `let c = ctrl.clone()` を各 `move` クロージャに渡す
- 同じ `move ||` 内でシグナルを複数回読んでもよい。依存を登録する
- 「アクション内の `get_untracked`」で十分。アクションは UI スレッドで同期的に呼ばれる
- `dynamic` / `when` の条件に `ctrl.some_signal.get()` を直接使うときも、`let ctrl = ctrl.clone(); move || ...` が必要

## 条件付き描画と動的ツリー

```rust
when(
    { let ctrl = ctrl.clone(); move || ctrl.show_settings.get() },
    move || modal_frame("セッションを削除", confirm_panel(&ctrl)),
)
```

- `when(cond, then)` は cond が真の間だけ `then` をマウントする。偽→真で作り直し、真→偽で破棄。フォームの下書きを保持したいならフォーム値を `Controller` のシグナルに置く
- `dynamic(move || ...)` は中のシグナルが変わるたびに中身を作り直す。`if` の分岐で戻り値の型が変わる場合は両方 `view()` などの同じ型にするか、`.into_element()` で `AnyElement` にする
- `dynamic` のクロージャは `Fn` なので、内部で `let mut column = view()` を作って参照を返すのは問題ないが、クロージャ外の一時値の参照を返さない
- 子要素を列挙するときは `for item in items { column = column.child(...); }` で十分（件数が少ない画面）。`each()` はリストのキー付き差分が必要なときだけ使う

## 重要: `spawn` と owner

NSH の `spawn` は**現在のリアクティブな owner** に紐づく。`dynamic` / `when` の区域が再描画されると、その区域の owner が破棄され、そこで起動したタスクはキャンセルされる。

- ビューの中（特に `dynamic` 内のボタンの `on_press`）から直接 `spawn(async move { ... })` を**呼ばない**
- `Controller` が `App` ルートの `Owner::current()` を `owner` フィールドに保持しているので、非同期タスクは必ず `owner.run(|| spawn(async move { ... }))` で起動する

```rust
// 非同期処理のパターン: ブロッキングは std::thread、結果は oneshot → owner.run で spawn
let (tx, rx) = tokio::sync::oneshot::channel();
std::thread::spawn(move || {
    let result = fetch_something(); // ブロッキング I/O
    let _ = tx.send(result);
});
let ctrl = self.clone();
let owner = self.owner;
owner.run(move || {
    spawn(async move {
        let result = rx.await.unwrap_or_else(|_| Err("結果を受け取れませんでした".into()));
        // シグナルに反映
        ctrl.fetching.set(false);
        match result {
            Ok(value) => ctrl.value.set(value),
            Err(error) => ctrl.error.set(Some(error)),
        }
    });
});
```

- ダイアログの開閉・`allow` などの単純なメニュー操作なら、`Controller` 側のアクション内で `self.owner.run(|| spawn(...))` を使う
- UI スレッドの外（`std::thread`）から直接シグナルを触らない。必ずチャネル経由で UI スレッドに戻す
- 既存例: `Controller::refresh_provider_models`（`src/ui/controller/providers.rs`）。`std::thread` + `oneshot` + `owner.run(spawn(...))`、キャンセル不要の単発取得
- プロバイダのストリーミングは `tokio::sync::mpsc::unbounded_channel` でイベントを送り、`owner.run(spawn(...))` 内の受信ループでシグナルに反映する

## ダイアログの状態遷移

複数モーダルが重なる場合の状態は `Controller` のシグナルで管理する。

- 設定フルページ: `show_settings: bool`, `settings_tab: SettingsTab`（`General` / `Interface` / `Providers` / `Mcp` / `SystemPrompt` / `Skills` / `About`）、以下同様にシステムプロンプトの `prompt_settings: Signal<PromptSettings>`、追加フォームの `new_prompt_segment_title: Signal<String>` と `new_prompt_segment_content: Signal<String>`、タイトル生成モデルの `title_model: Signal<Option<ModelChoice>>` と承認判定モデルの `judge_model: Signal<Option<ModelChoice>>`、プロバイダー設定の `provider_api_keys: Signal<BTreeMap<String, String>>`・`provider_enabled: Signal<BTreeMap<String, bool>>`・`provider_models: Signal<BTreeMap<String, ProviderModelState>>`（モデルドロップダウンの検索文字列は `select()` 内部が持つ）、MCP 設定の `mcp_servers: Signal<Vec<McpServerConfig>>`・`mcp_status: Signal<BTreeMap<String, McpServerState>>`・検索文字列 `mcp_search`・テンプレートアコーディオンの展開状態 `mcp_templates_expanded: Signal<BTreeSet<String>>`（用途タグ `"search"` / `"browseruse"` の集合。初期は空、`open_settings` で空、`mcp_panel.rs` の `nsh_base` `accordion` の `value`/`on_change` と `mcp-search-templates-toggle` / `mcp-browser-templates-toggle` で独立に切替）・選択中テンプレート `mcp_template: Signal<Option<McpTemplate>>`（検索: `Tavily` / `Exa` / `BraveSearch` / `Perplexity`、ブラウザ操作: `Playwright` / `ChromeDevtools` / `FirefoxMcp`。登録済みテンプレートは `McpTemplate::is_registered` で判定し、`apply_mcp_template` も無視する）と追加フォームの `new_mcp_name` / `new_mcp_transport`（`McpDraftTransport`）/ `new_mcp_command` / `new_mcp_args` / `new_mcp_env` / `new_mcp_url` / `new_mcp_headers`、編集モーダルの `edit_mcp_target: Signal<Option<String>>` / `edit_mcp_name` / `edit_mcp_transport` / `edit_mcp_command` / `edit_mcp_args` / `edit_mcp_env` / `edit_mcp_url` / `edit_mcp_headers` / `edit_mcp_error`（`open_edit_mcp_server` / `select_edit_mcp_transport` / `close_edit_mcp_server` / `save_edit_mcp_server`、モーダルは `shell()` 直下の `mcp_panel::edit_mcp_dialog`）。サーバーの用途タグは `McpServerConfig::purpose`（JSON の `"for"`、テンプレート追加時は `McpPurpose::key()` の `"search"` / `"browseruse"`、通常追加は `None`、編集では維持）で、`mcp::purpose_of` が既知の `purpose` または旧設定向けにテンプレートの接続先/コマンドパッケージ一致で「検索プロバイダー」(`mcp-search-providers`)・「ブラウザ操作」(`mcp-browser-providers`)・「MCP一覧」(`mcp-mcp-list`) に振り分ける。genai のプロバイダーは `AdapterKind` をキー（`as_lower_str()`）として扱い、`Controller::toggle_provider` / `set_provider_api_key` / `refresh_provider_models` / `select_provider_model` が更新する。MCP は `add_mcp_server` / `remove_mcp_server` / `toggle_mcp_server` / `sync_mcp_servers` が `McpManager`（`agent/mcp/mod.rs`）へ反映し、`McpEvent::State` を `start_mcp_events` のタスクが受けて `mcp_status` を更新する。独自のプロバイダープロファイル登録/編集/削除ダイアログや `providers.json` はない
- セッション削除確認: `session_delete: Option<SessionMeta>`
- エラーは `error: Signal<Option<String>>` に置き、モーダル内に `when(ctrl.error.get().is_some(), ...)` で表示。ダイアログを開くときに `error` をクリアする
- 会話エクスポートは `src/core/export.rs`（NSH 非依存）の `markdown` / `suggested_file_name` / `default_path` と `Controller::export_open`（`bool`）・`export_path`・`export_error` が担当する。`export-conversation` で `open_export_dialog` が既定パス（ワークスペース、無ければホーム配下、タイトルを安全化した `.md`）を入れて `export-dialog` を開き、`set_export_path` は入力変更と同時にエラーを消す。`pick_export_path` は `pick_save_path(SaveDialog ...)` を `owner.run(|| spawn(async ...))` で開き、選択結果か「保存先を選択できません」を反映する。`confirm_export` は空パス・空会話を拒否し、`std::fs::write` 成功でモーダルを閉じて `show_copy_notice("エクスポートしました")`、失敗は `export_error` に入れる（UI が `エラー: ...` を表示）。`cancel_export_dialog` / `close_export_dialog` は下書きとエラーを破棄する
- レスポンス通知は `Controller::notify_response: Signal<bool>`（`settings.json` の `notify_response`、既定 false）と `select_notify_response` で切り替え、設定「全般」タブの `toggle-notify-response` から操作する。`ProviderEvent::Done`（応答完了）で `maybe_notify_response` が `Notification`（id `response-{session_id}`、タイトル `fhrk-78/harness`、本文はセッションタイトル+最新エージェント応答の先頭120文字）を作り、`owner.run(|| spawn(async ...))` で `notification_permission` / `request_notification_permission` を確認してから `show_notification` を呼ぶ。TUI（`Idiom::Terminal`）とオフ時は何もしない。`nsh.json` の `capabilities.notifications: true` が必要
- モーダルの表示順は `src/ui/mod.rs` の `shell()` の子の順序。後ろほど上に重なり、前面のモーダルが背面の操作をブロックする。テストではモーダル表示中に背面の UI を操作しない

## ライフタイムの落とし穴（`impl IntoElement + use`）

Rust 2024 の `-> impl IntoElement` は引数のライフタイムを暗黙にキャプチャする。ヘルパー関数が参照やジェネリックを受け取る場合、コンパイルエラーになったら `use` を付ける。

```rust
// 色クロージャ（T）を受け取るヘルパー: T をキャプチャ、それ以外のライフタイムはキャプチャしない
pub(super) fn icon_label<T: IntoReactive<AdaptiveColor> + 'static>(
    glyph: Icon,
    label: &str,
    color: T,
) -> impl IntoElement + use<T> { ... }

// Controller の参照だけ受け取るが、戻り値に借用を残さないヘルパー
fn providers_panel(ctrl: &Controller) -> impl IntoElement + use<> { ... }
```

症状: `lifetime may not live long enough` / `returns a value referencing data owned by the current function`（`&format!(...)` を渡したときなど）。`icon_label` の `use<T>` を消さない。ビュー関数を別モジュールの関数に切り出したら、`+ use<>` が必要か試す。

## 永続化

- 半永続保存ディレクトリは `~/.fhrk78-harness`（Windows は `%USERPROFILE%\.fhrk78-harness`）。`nsh.json` の `"dataDir": "${homeDir}/.fhrk78-harness"` と `src/core/storage.rs` の `default_data_dir()` で統一
- セッションは `session.rs` 経由で `sessions/index.json`（`active` と `{id, workspace, title, updated_at}` の対応表）と `sessions/<id>.json`（会話・提案・選択プロバイダ/モデル・Action/Chat モード）に保存。`Controller` は `sessions: Signal<Vec<SessionMeta>>`、`active_session: Signal<Option<String>>`、`store: Rc<RefCell<Vec<SessionData>>>` を持ち、`save_session()` がアクティブ信号をストアへ同期してファイル更新と一覧シグナル更新を行う
- システムプロンプトは `src/core/system_prompt.rs` で、デフォルトセグメント（`DEFAULT_SEGMENTS`、各要素の `default_state` が既定のオン/オフ、`PromptSettings::toggled_defaults` が既定状態からの反転。`role` / `edit-approval` / `read-before-edit` / `command-approval` は `default_state: true`、`nyan`「ご主人様にゃん」は `default_state: false` で既定オフ）とタイトル・内容・`enabled` を持つユーザーセグメント（`Controller::prompt_settings`、設定タブで追加・削除・オン/オフ、`data_dir/system_prompt.json` に保存）を有効な順に連結し、その後ろに `AGENTS.md` とスキルカタログを付ける。`Controller::active_provider` が毎ターン `ProviderConfig` に載せる。スキルは `Controller::disabled_skills`（設定「スキル」タブ、`settings.json` の `disabled_skills`）でオフにしたものを `SkillCatalog::without` で除外し、`read_skill` でも除外する
- 送信キーは `SendKey::Enter` / `SendKey::CtrlEnter` を `settings.json` の `send_key` に保存する。デスクトップでは `Enter+Ctrlで送信` のとき `chat.rs` が `on_key_with("ctrl+enter", When::Always)` を束縛し、`composer_focused` かつ設定画面でないときだけ `Controller::send` を呼ぶ。TUI（`nsh_core::element::idiom() == Idiom::Terminal`）では端末が Ctrl+Enter を確実に区別できないため、`SendKey::effective(true)` が常に `Enter` を返し、`Controller::effective_send_key` も `Enter` になる。設定画面の `send-key-select` は `Enter+Ctrlで送信（TUI では利用不可）` を disabled にし、注記を表示する。`Controller::select_send_key` も TUI では `CtrlEnter` を無視する
- `Controller::send` は送信前に trim した入力欄を判定し、`/exit` なら `nsh_core::element::desktop::quit()`（`nsh.json` の `capabilities.application: true` が必要）、`/compact` なら `compact_context()` を呼んで入力欄をクリアし、どちらも会話にはユーザーメッセージを追加しない。`busy` チェックより前に判定するため、応答中でも `/exit` は終了し `/compact` は「応答中はコンテキストを圧縮できません。」エラーになる
- スラッシュコマンド候補は `Controller::SLASH_COMMANDS` と `matching_slash_commands`（trim 後の1行 `/...` で完全一致ではない部分入力に前方一致）を `src/ui/chat.rs` の `slash_command_candidates` が描画する。候補パネル `slash-command-candidates`（`slash-candidate-compact` / `slash-candidate-exit`）は入力欄の上に置き、`slash_candidate_index` の行を primary 背景＋primary_foreground でハイライト、押すと `select_slash_command` が入力欄を置き換え、`input_ref.focus()` で入力欄へ戻す。入力欄自体は候補の `dynamic` の外に置き、再構築でフォーカスが外れないようにする
- スラッシュコマンド候補のキーボード操作は `chat_pane` の `effect` が候補あり・入力欄フォーカス中だけ `on_key_with`（`When::Always`・`for_focus: true`）で `up` / `down`（repeat）と `enter` / `tab` を束縛する。`move_slash_candidate` は候補数を法に折り返し、`accept_slash_candidate` はハイライト中のコマンドを入力欄へ入れるだけで送信しない。`set_input_text` が文字変更時に `slash_candidate_index` を 0 に戻す
- `@` メンションは `src/core/mentions.rs`（NSH 非依存）が解析する。`Controller::mention_candidates` は入力末尾の `@` トークン（`mentions::trailing_mention`）から、`@/...` は `Workspace::list` のファイル、それ以外は `SkillCatalog` のスキル名（オフのスキルは除外）を部分一致で絞り込み（最大 20 件）、`src/ui/chat.rs` の `mention_candidates` が `mention-candidates` パネル（`mention-candidate-{name}`）として描画する。`accept_mention` は入力中の `@` トークンを候補ラベル + 空白に置き換える。`Controller::send` は送信時に `resolve_mentions` で `@/path` を `Workspace::read`、`@skill-name` を `SkillCatalog::doc_body`（frontmatter を除いた `SKILL.md` 本文）で解決して `ProviderMessage::User::attachments` に添付し（20,000 文字上限、解決できないメンションは無視して `エラー:` に表示）、`agent::message_with_attachments` がプロバイダ送信用の本文に `[Attached context: ...]` 見出し付きで連結する。`context::messages_tokens` と `compact::transcript`（ラベルと文字数のみ）にも添付が含まれる。`chat_pane` のキー束縛は `mention_candidates` が空でないとき `@` メンション候補を優先する
- ヘッドレステストの `app.quit()` はデスクトップウィンドウ（`platform: "windows"` 等）で開いたときだけ true になる。`open("..", WINDOW)` の既定プラットフォームは iOS 扱いで `app.quit()` は常に false
- 右レビューペイン下部のコンテキスト使用量は `src/core/context.rs` の文字数ベース概算。`Controller::system_prompt_tokens` はワークスペース・プロンプト設定・Action/Chat モードが変わったときだけ外側の `dynamic` で再計算し、会話分は内側の `dynamic` で `Ctrl.conversation` を追って足す（毎チャンクのファイル再読を避ける）。上限は `Ctrl.context_limit_tokens()`（`context_limit_for` が選択中の独自プロバイダーモデルの `max_context_tokens` から解決）で、genai プロバイダー・未選択・未取得モデルでは `None` になり `context-usage-disabled` の「無効」だけを表示する（手動の上限設定・`context-limit-input` / `context-limit-main-input` は削除済み）。無効時も `compact-context` ボタンは表示する。提案が無いときもフッターが最下部に来るよう、提案領域は `flex_1` で伸ばす（決定済み提案の履歴一覧は表示しない）
- TUI の狭い端末でチャット欄が潰れてユーザーメッセージが折り返されない問題への対策として、`src/ui/widgets.rs` の `sidebar_width(window_width, terminal)`（TUI は 22% を 168〜280 にクランプ、デスクトップ 280）と `review_pane_width`（TUI は 29% を 184〜420、デスクトップ 420）を `sidebar.rs` / `review.rs` の `.w(move || px(...))` で使う。TUI ではサイドバーのワークスペース入力とフォルダ選択ボタンを縦積みにする。これで 80 桁（640pt）でもチャット欄に 280pt 以上残り、ユーザーメッセージが `max_w(560)` のバブル内で折り返される
- `AgentMode`（`Action` / `Chat`）は `Controller::mode` に保持し、`SessionData::mode` としてセッションごとに保存する（旧ファイルは `Action`）。Action は `tools` / `tool_choice`・スキルカタログ・デフォルトセグメントを送り、Chat はそれらを送らず `CHAT_MODE_SEGMENT` + ユーザーセグメント + `AGENTS.md` だけを使う。Chat モードで `ProviderEvent::ToolCalls` が来ても実行せずエラーで止める。UI はコンポーザー下段の `chat-mode-toggle`（上段の入力欄・送信ボタンの下、モデル選択の左隣）
- セッションタイトル生成モデルは `src/core/settings.rs` の `AppSettings::title_model` / `ModelChoice` として、承認判定モデルは `AppSettings::judge_model` として `data_dir/settings.json` に保存し、`Controller::title_model` / `judge_model` に保持する。`ModelChoice.provider` は genai の `AdapterKind` キー。`Controller::send` の最初のユーザーメッセージで `request_session_title` が `src/agent/helper/title.rs::generate_title` をバックグラウンド実行（genai の `exec_chat`、Chat モード・ツールなし）し、結果を `apply_generated_title` がセッション ID で保存先を探してサイドバーとセッションファイルへ反映する。未設定・失敗時は `session::title_from_messages` のフォールバックのまま。プロバイダーキーが未知なら `reconcile_model_settings` が両方の未設定に戻す。プロバイダーがオフの間は保存値を残したまま `effective_model_choice` が `None` を返す
- 承認ポリシーは `ApprovalPolicy`（`Manual` / `Auto` / `FullAccess`）として `Controller::approval_policy` と `SessionData::approval_policy` に保持する。変更系提案はどのポリシーでも `ChangeProposal` を作り `resolve_proposal` を通す。`FullAccess` は作成直後に全提案を `resolve_proposal(id, true)` で即時承認する。`Auto` は `src/agent/helper/approval.rs::judge_action`（`judge_model` を Chat モード・ツールなしで呼ぶ）でリスクを判定し、`Low` のときだけ結果到着時にアクティブセッション・提案が Pending であることを確認して自動承認する。`Medium` / `High`・失敗・未設定・別セッション表示中は Pending のまま手動確認に残す。UI はコンポーザー下段の `approval-policy-select`（`chat-mode-toggle` と `chat-model-select` の間）
- ワークスペース直下の `AGENTS.md` は `Controller::active_provider` が毎ターン読み（`Workspace::agents_md`、20,000 文字で切り詰め）、`ProviderConfig::agents_md` として genai の `ChatRequest::with_system` に `# AGENTS.md` セクションとして追記する
- スキルは `src/core/skills.rs` の `SkillCatalog::discover(home, workspace)` が `~/.agents/skills` とワークスペースの `.agents/skills` を毎ターン探索する（`storage::home_dir()` は `USERPROFILE` → `HOME`）。frontmatter の `name` / `description` が有効なものだけを名前順で採用し、同名はワークスペース側を優先する。`# Skills` セクションは `ProviderConfig::skills_catalog` として `AGENTS.md` の後に追記し、本文は読み取り専用ツール `read_skill(name, path?)` が `SkillCatalog::read` で読む（`path` はスキルフォルダ外に出られず、20,000 文字上限）
- 読み取り専用ツール `list_files` / `search_files` / `read_file` は承認なしで自動実行する。`search_files(pattern, path?, include?)` は `src/core/workspace.rs::Workspace::search` が Rust `regex` で行を検索し、`path` がファイルなら単一ファイル、フォルダなら再帰、省略時はワークスペース全体を対象にする。`.git` / `target` / `.nsh` / `node_modules`・シンボリックリンク・バイナリ・1MiB 超ファイルは除外し、`include` は相対パスの正規表現フィルタ。結果は `path:line: text`（1行300文字）最大200件。`handle_tool_calls` のツール分岐と `src/ui/widgets.rs` の `tool_icon`（`FileSearch`）も更新済み
- 画面の一時状態（開いているタブ、モーダルの開閉、フォーム下書き、取得中フラグ、エラー）は保存しない
- `data_dir()` はヘッドレステストでは `None`。`save_session()` / `save_settings()` は何もしないのでテスト環境に漏れない（ヘッドレスでもセッションのインメモリ切替は動く）。ヘッドレスでは環境変数によるプロバイダー自動有効化を無視し、API キー上書き入力時のみ有効にする。モデル一覧もモック（`mock_provider_models`）を使う
- セッションを切り替えるときは必ず `cancel_active()` と現在セッションの `save_session()` を先に行い、`show_session` 後に再度 `save_session()` する。実行中コマンドの完了はアクティブセッションかどうかを確認し、別セッションなら `apply_stored_command_result` でストアだけ更新する
- サブエージェント（`subagent` ツール）は `src/core/subagent.rs` の `SubagentManager`（`Controller::subagent_manager`）が管理し、`subagents: Signal<Vec<SubagentInfo>>` を `SubagentEvent::Finished` ごとに `refresh_subagents()` で更新する。`Controller::build_provider(ToolScope)` が `ToolScope::All`（通常）と `ToolScope::ReadOnly`（サブエージェント。`agent::genai_provider::tool_definitions` が読み取り専用4ツールだけを返す）を作り分ける。`action=wait` は実行中のサブエージェントがあれば `pending_subagent_waits` に積んで `None` を返し、完了イベントで `answer_finished_subagent_waits()` が `Tool` メッセージを追加して `maybe_continue_turn()` する（`has_pending_subagent_waits()` が真の間は次ターンを始めない）。`stop` / `cancel_active` は `cancel_all()` で実行中のサブエージェントを止め、待機中の呼び出しにキャンセル結果を返す
- 目標と TODO は `src/core/todo.rs` の `TodoStatus` / `TodoItem` と `parse_goal` / `parse_todos` / `goal_section` / `todo_section` / `summarize` で扱う。`set_goal` / `set_todo` は `Controller::handle_tool_calls` で承認なしに反映して `Controller::goal` / `Controller::todos` を更新し、`save_session` が `SessionData::goal` / `todos` に保存する。Action モードのシステムプロンプトには `system_prompt::compose_with_state`（`PromptState { goal, todos }`）が `# Goal` / `# Todo` を追記し、`context::system_tokens_with_state` も同じ状態を含める。TODO は右レビューペイン上部の `todo_section`（`todo-list`、行は `todo-item-{index}`）で表示し、空なら何も描かない（目標は UI に出さない）

## 禁止・非推奨

- ビュー（`sidebar.rs` など）にビジネスロジックや I/O を書かない。`Controller` のアクションを呼ぶだけにする
- `Controller` に NSH のウィジェット（`button()`, `input()`, `diff_view()`, `view()` など）を持ち込まない。状態とアクションだけにする
- `overlay().inset_0()` / `absolute().inset_0()` でモーダルを自作しない。`widgets::modal_frame` を使う
- `spawn` を `dynamic` 区域内のリスナーから直接呼ばない。`owner.run(|| spawn(...))` を使う
- 色の直書き（`rgb(0x...)` など）を増やさない。テーマトークンを使う（例外は `rgba(0x00000073)` と破壊的ボタン上の白のみ）




