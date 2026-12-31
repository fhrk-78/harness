# セッションの保存・復元

## セッションの永続化

### 半永続保存ディレクトリ

保存先は **`~/.fhrk78-harness`**（Windows では `%USERPROFILE%\.fhrk78-harness`）に固定する。

- `nsh.json` の `"dataDir": "${homeDir}/.fhrk78-harness"` が `nsh run` / パッケージ版の `data_dir()` を決める
- `cargo run`（`src/main.rs`）は同じパスを `storage::default_data_dir()`（`USERPROFILE` / `HOME` + `.fhrk78-harness`）で `AppOptions::data_dir` に渡す
- ヘッドレステストの `data_dir()` は `None` で、このディレクトリには触れない

レイアウト:

```
~/.fhrk78-harness/
  settings.json               # ミニモデル、テーマ、UI/コードのフォント（ファミリー・文字サイズ）、送信キー、自動圧縮、プロバイダーのオン/オフと API キー上書き、オフにしたスキル（disabled_skills）、MCP サーバー設定（mcp_servers）
  system_prompt.json          # デフォルトのオン/オフと、タイトル・内容付き追加セグメント（`src/core/system_prompt.rs`）
  sessions/
    index.json                # active なセッションIDと全セッションの対応表
    <session-id>.json         # 各セッションの会話・提案・選択プロバイダー/モデル・Action/Chat モード・承認ポリシー
  session.json                # 旧形式（初回起動時に自動移行。以後は使わない）
  storage.json                # NSH のキーバリューストレージ（オンボーディング完了の記録 `onboarding`）
```

旧 `providers.json` は genai 移行に伴い読み書きしない（残っていても無視される）。

### セッションとフォルダの対応

- `sessions/index.json` は `{ active, sessions: [{ id, workspace, title, updated_at }] }`。`id` → ワークスペースフォルダの対応（と表示用タイトル）を保存する
- `sessions/<session-id>.json` は `SessionData`（`id`, `workspace`, `title`, `selected_provider`, `selected_model`, `mode`, `approval_policy`, `conversation`, `proposals`, `pending_question`, `queued_messages`, `goal`, `todos`, `updated_at`）
- 旧 `session.json` が残っていて `sessions/index.json` が無い場合、`session::load_all` が1セッションとして新レイアウトに移行して書き出す
- セッション削除: サイドバーの `delete-session-{index}` → `Controller::ask_delete_session` が確認用の `session_delete` シグナル（`SessionMeta`）を立て、`confirm-delete-session` ダイアログの確定で `Controller::confirm_delete_session` がストアと `sessions/<id>.json`（`session::delete_one`）を削除する。アクティブなセッションを削除した場合は `cancel_active` の後に残っている最も近いセッションへ切り替え、残りが無ければアクティブ・ワークスペース・会話を空にする。保存先が `None` のヘッドレステストではファイル削除は行わない
- セッションIDは `s-<millis hex>-<sequence hex>`。ファイル名に使うため英数字・`-`・`_` のみ許可し、それ以外は拒否する。`ProviderMessage::User::attachments`（`@` メンションとファイル添付の添付）もセッションに保存される
- `Controller` は `sessions: Signal<Vec<SessionMeta>>`（サイドバー表示用、新しい順）、`active_session: Signal<Option<String>>`、全セッションの `store: Rc<RefCell<Vec<SessionData>>>` を持つ。サイドバーはこの一覧を `SessionMeta::workspace` のフォルダでグループ化し（初出順、Windows は大文字小文字を無視）、各グループを `session-group-{index}` / `session-group-header-{index}` の見出しと配下の `session-{index}`（一覧内の通し番号）で描画する
- アクティブなセッションのライブ状態は従来どおり信号（workspace / conversation / proposals / selected_provider / selected_model / mode / approval_policy）に置き、`save_session()` でストアへ同期して `sessions/<active>.json` と `sessions/index.json` を書き、`sessions` シグナルを更新する
- 起動時: `nsh/storage` の `onboarding` エントリが無ければ、ワークスペースや保存済みセッションより先に初回起動のオンボーディング画面（テーマ・送信キー・レスポンス通知の 3 ステップ）を表示する。オンボーディングを完了すると `onboarding`（`theme_mode` / `send_key` / `notify_response` の JSON）を保存し、同じ `settings.json` へも書き出す。以降の起動ではオンボーディングを表示せず、保存されたテーマ・送信キー・通知の値を反映してメイン画面から始まる
- 起動時: 保存された `active` セッションのワークスペースが存在すれば復元する。承認待ち（または実行中）の提案が残っていれば `busy` を立てて復帰する。復元できないとき（初回起動やワークスペースが消えたとき）は**デフォルトワークスペース**を開き、それに紐づくセッションがあれば再利用し、無ければ新しく作る（`Controller::open_default_workspace`）
- デフォルトワークスペース: `<data_dir>/defaultworkspace`（Windows は `%USERPROFILE%\.fhrk78-harness\defaultworkspace`、他 OS は `~/.fhrk78-harness/defaultworkspace`）。存在しなければ起動時に作成する（`storage::ensure_default_workspace`）
- ワークスペースを開く（`open_workspace`）: そのフォルダに紐づく既存セッションがあればそれを選択し、無ければ新しいセッションを作って先頭に追加する。**入力が空のときはデフォルトワークスペースを開く**
- 「新しい会話」（`new_conversation`）: 現在のセッションを保存してから、同じワークスペースに紐づく空の新セッションを先頭に追加して選択する（現在のセッションが空なら何もしない）。ワークスペースが未選択なら先にデフォルトワークスペースを開く
- セッション選択（`select_session`）: ワークスペースが存在することを確認してアクティブを切り替え、そのセッションのワークスペース・選択プロバイダー/モデル・Action/Chat モード・会話・提案を復元する。`selected_provider` は genai のアダプターキー（`AdapterKind::as_lower_str()`）で保存し、旧形式の大文字・別名は `parse_adapter_key` で読み替える。プロバイダーが未知または無効なら未選択（ヘッドレステストでは Mock）にフォールバックする
- タイトルは最初のユーザーメッセージから生成する（空白をまとめ、28文字で切り詰めて `…`）。設定の「全般」タブでタイトル生成用ミニモデル（`AppSettings::title_model`）が指定されていれば、最初のユーザーメッセージ送信時にバックグラウンドでミニモデルを Chat モード（ツールなし）で呼び、返ったタイトル（引用符・`Title:` 接頭辞を除去し 28 文字に切り詰め）で置き換える。失敗時・未設定時は先頭メッセージ由来のタイトルのまま。結果はセッション ID で保存先を探して更新するため、別セッションへ切り替え後でも正しいセッションに反映される。まだ無ければ「新しい会話」のまま
- 承認ポリシー（`SessionData::approval_policy`、既定 `Manual`）は Action モードの変更系提案の扱いを決める。`Manual` は常に Pending のまま。`Auto` は `Controller::request_risk_judgement` が設定の判定モデル（`AppSettings::judge_model`）で `approval::judge_action` をバックグラウンド実行し、`Low` なら `resolve_proposal(id, true)` で自動承認、`Medium` / `High`・判定失敗・判定モデル未設定・別セッション表示中は Pending のまま手動確認に残す。`FullAccess` は作成した全提案を `resolve_proposal(id, true)` で即時承認する（コマンドは非同期実行、履歴・承認パイプラインは同じ）
- 保存タイミング: 送信、ターン完了/エラー/ツール呼び出し、承認・拒否、停止、新しい会話、ワークスペースを開く、セッション選択、プロバイダー選択・モデル選択、Action/Chat モード切替、承認ポリシー切替、システムプロンプトのセグメント追加・削除・オン/オフ、タイトル生成モデル・承認判定モデルの選択、タイトル生成結果の反映、MCP サーバーの追加・削除・オン/オフ
- 永続化: `settings.json`（`schema_version`）/ `system_prompt.json`（`schema_version`）/ `sessions/index.json`・`sessions/<id>.json`（`schema_version`）は `storage::write_atomic`（同一フォルダの一時ファイル + rename）で書き込み、セッション保存の失敗も `error` signal に表示する。読み込み時に JSON が壊れていれば `*.corrupt` に退避してからフォールバックする
- 設定画面（`show_settings`）はモーダルではなくフルページで、`open_settings()` で `settings_tab = General` に戻し、`close_settings()` で `show_settings = false` にする。表示中はワークスペースのサイドバーや入力欄は描画されない
- プロバイダー設定（API キー上書き・オン/オフ上書き）は `settings.json` に保存する。プロバイダーをオフにしたときは選択解除時にセッションも保存し、キー入力やトグルでは `save_settings` を呼ぶ（[providers.md](providers.md) 参照）

