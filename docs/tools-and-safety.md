# ツール・承認フロー・安全性

## 編集ポリシー（最重要の不変条件）

エージェントによるファイル変更・コマンド実行は必ず **提案 → 承認 → 適用** の順を踏む。

1. エージェントの変更系ツール（`write_file` / `replace_in_file` / `run_command`）と MCP ツール（`mcp__<server>__<tool>`）は直接実行しない
2. ハーネスが `ChangeProposal { id, call_id, kind, status }` を作り、UI のレビューペインに表示する
   - `ProposalKind::File { path, before, after }` は差分（`DiffView`）で表示
   - `ProposalKind::Command { command }` は実行するコマンド行を表示
   - `ProposalKind::McpCall { server, tool, arguments }` は MCP サーバー名・ツール名・整形した引数 JSON を表示（全 MCP ツールが対象で、`readOnlyHint` などを根拠に自動実行しない）
3. ユーザーが「承認して適用」（コマンド・MCP は「承認して実行」）を押したときだけ実行する
   - ファイル: `Workspace::apply` が書き込む（`before` とディスク内容の一致を確認し、競合なら `Failed`）
   - コマンド: `Workspace::run_command` がバックグラウンドスレッドで実行する（Windows は `src/core/shell.rs` が `pwsh.exe` → `powershell.exe` → `cmd.exe` の順に起動を試し、spawn に失敗した候補だけスキップ。非 Windows は `sh -c`。タイムアウト 120 秒、出力は 64 KiB のメモリ上限でキャプチャしつつモデルに返すときは 8,000 文字に切り詰める。タイムアウト・停止時は `taskkill /T /F`（非 Windows はプロセスグループへの `kill -KILL`）でプロセスツリーごと終了し、パイプを握る孫プロセスで待ち続けない）。実行中は `ProposalStatus::Running`
   - MCP: `McpManager::call_tool` が接続済み rmcp クライアントの `call_tool` を実行する（タイムアウト 120 秒、結果は 20,000 文字上限）。実行中は `ProposalStatus::Running`、成功で `Applied`、失敗で `Failed`（[mcp.md](mcp.md)）
4. 「拒否」した場合は何も書き込まず/実行せず、その結果をツール結果としてモデルに返す
5. `read_file` / `list_files` / `search_files` / `read_skill` のような読み取り専用ツールは自動実行してよい（UI を止めないようバックグラウンドスレッドで実行し、1 MiB を超えるファイルの読み込みは拒否する）
6. すべての提案が決着し、実行中のコマンドがなくなったら次のターンを自動で開始する。`停止` は保留中の提案を拒否扱いにしてツール結果を返し、実行中のコマンドにはキャンセルを要求する（プロセスツリーごと終了し、`Cancelled by the user. The command was stopped.` を返してターンを止める）

この不変条件を崩す変更をしないこと。新しい変更系ツールを追加する場合も同じパイプラインを通す。

設定の「システムプロンプト」タブでユーザーが追加・オン/オフするセグメントはモデルへの指示文を増減するだけで、承認フロー自体はこのハーネスのコードが強制する（セグメントの設定によって承認を省略できるようにはならない）。

**Action / Chat モード**: Action モードではツールカタログ（`list_files` / `search_files` / `read_file` / `read_skill` / `ask_user` / `subagent` / `write_file` / `replace_in_file` / `run_command` + 接続済み MCP サーバーの `mcp__<server>__<tool>`）がモデルに渡され、変更系ツールと MCP ツールは上記の承認フローに従う。Chat モードではツール定義・`tools` / `tool_choice`・スキルカタログ・MCP ツールを送らず、ツール用のデフォルトプロンプトセグメントも使わない。万一 Chat モードでプロバイダがツール呼び出しを返しても、ハーネスは実行せず「Chat モードではツールを利用できません。」エラーでターンを止める。Chat モードでも承認フローのコード上の強制は維持される。サブエージェントは Action モードのモデルから `subagent` ツールで起動し、常に読み取り専用ツール（`ToolScope::ReadOnly`）だけが渡される。

**承認ポリシー（Action モード）**: `SessionData::approval_policy` で `Manual`（手動承認、既定）・`Auto`（自動判断）・`FullAccess`（フルアクセス）を切り替える。どのポリシーでも変更系ツール・MCP ツールは必ず `ChangeProposal` を作り、`resolve_proposal` のパイプラインを通して適用・実行する（直接実行はしない）。`Manual` は常にユーザー操作を待つ。`Auto` は設定の承認判定モデル（`settings.json` の `judge_model`）を Chat モード（ツールなし）で呼び、リスクを `low` / `medium` / `high` で分類する（MCP はサーバー名・ツール名・引数 JSON を含める）。`low` のみ `resolve_proposal(id, true)` で自動承認し、`medium` / `high`・判定モデル未設定・API エラー・解析不能・結果到着時に別セッション表示中・提案が既に処理済みの場合は自動承認せず `Pending` のまま手動確認に残す。`FullAccess` は全提案を `resolve_proposal(id, true)` で即時承認する（ファイルは即時適用、コマンドと MCP は非同期実行される。提案の状態はセッションに保存するが、レビューペインに決定済み提案の履歴一覧は表示しない）。Chat モードではツール自体を渡さないため承認ポリシーは作用しない。

`ProposalStatus` は `Pending` / `Running` / `Applied` / `Rejected` / `Failed(String)`。

## ツール語彙（プロバイダ非依存）

| ツール | 引数 | 扱い |
|---|---|---|
| `list_files` | `path?` | 自動実行。`.git` / `target` / `.nsh` / `node_modules` は除外、シンボリックリンク・ジャンクションは追跡せず、最大 200 件 |
| `search_files` | `pattern`, `path?`, `include?` | 自動実行。`pattern` は行に対する正規表現（Rust regex）。`path` がファイルならその1ファイル、フォルダなら再帰的に複数ファイル、省略時はワークスペース全体を検索する。`.git` / `target` / `.nsh` / `node_modules`・シンボリックリンク・バイナリ（NUL を含む）・1MiB 超のファイルは除外し、`include` はワークスペース相対パス（`/` 区切り）への正規表現フィルタ。結果は `path:line: text` 形式（1行 300 文字上限）で最大 200 件、打ち切り時は末尾に注記、一致なしは `(一致する行はありません)`、パスは `Workspace::resolve` で検証 |
| `read_file` | `path` | 自動実行（バックグラウンドの読み取り。20,000 文字で切り詰め、1 MiB 超のファイルは拒否） |
| `read_skill` | `name`, `path?` | 自動実行。スキルカタログの `name` の `SKILL.md`（既定）または同梱ファイル（`path` はスキルフォルダ相対）を読む。フォルダ外への `..`・絶対パス・シンボリックリンク逸脱は拒否、20,000 文字で切り詰め |
| `ask_user` | `questions`（文字列配列。互換のため単数 `question` も可） | 自動実行（質問待ち）。依頼の不明瞭な点を確認する質問を右レビューペインの質問パネルに表示し、ユーザーの回答を待つ。空の質問は除外し、空配列・重複待ちはエラー文字列を返す。回答すると `ProviderMessage::Tool`（`User answered:\n<回答>`）としてモデルへ返し、ターンを再開する。`stop` / キャンセル時は `Cancelled by the user. The question was not answered.` を返す。Action モードの通常ターンのみ公開（読み取り専用サブエージェントには渡さない）。`notify_response` がオンなら質問表示時に OS 通知も出す（「質問確認（`ask_user` ツール）」参照） |
| `subagent` | `action` (`run` / `status` / `wait` / `cancel` / `list`), `prompt?`, `name?`, `id?` | 自動実行（読み取り専用のサブエージェント管理）。`run` は現在のモデル・API キー・プロンプト設定でバックグラウンドのサブエージェントを開始し、`sub-1`, `sub-2`, ... の id を返す。サブエージェントは**読み取り専用ツール（`list_files` / `search_files` / `read_file` / `read_skill`）だけ**を使える（`ToolScope::ReadOnly`、変更系ツール・MCP ツールは渡さない）。`status` は id 指定で詳細、省略で一覧、`wait` は実行中なら完了を待って結果を返し（`pending_subagent_waits` に登録してサブエージェント完了時に `Tool` メッセージで答え、ターンを続ける）、`cancel` は停止要求、`list` は一覧。1サブエージェントは最大 12 ステップ・300 秒（応答待ちの間も 10ms ごとに期限とキャンセルを確認）・結果 20,000 文字上限で、結果は `Sub-agent <id> completed:\n...` / `failed: ...` / `was cancelled.` の形式で返る |
| `set_goal` | `goal` | 自動実行。セッションの目標を設定する（trim・2,000 文字上限、空文字で解除）。エージェント自身のための状態で UI には表示せず、Action モードのシステムプロンプトに `# Goal` セクションとして載る。`SessionData::goal` に保存する |
| `set_todo` | `todos`（`{ content, status }` の配列） | 自動実行。TODO リストを丸ごと置き換える（空 content の項目はスキップ、未知の status は `pending`、最大 20 件・各 200 文字）。status は `pending` / `in_progress` / `completed`。右レビューペイン上部の `todo-list` に表示し、Action モードのシステムプロンプトに `# Todo` セクションとして載る。`SessionData::todos` に保存する |
| `write_file` | `path`, `content` | 提案を作成（要承認） |
| `replace_in_file` | `path`, `old_text`, `new_text` | 提案を作成（要承認）。`old_text` は一意に一致すること |
| `run_command` | `command` | 提案を作成（要承認）。ワークスペースルートで Windows は `pwsh.exe` → `powershell.exe` → `cmd.exe` の順に利用可能なシェル（spawn 失敗時のみフォールバック、シェル起動後の非ゼロ終了では再実行しない）、非 Windows は `sh -c`。120 秒タイムアウト、stdout/stderr は各 8,000 文字で切り詰め。タイムアウト・停止時はプロセスツリーごと終了する |
| `mcp__<server>__<tool>` | MCP ツールの `inputSchema` に従う引数 | 提案を作成（要承認）。承認後に接続中の rmcp クライアントで `call_tool`、120 秒タイムアウト、結果は 20,000 文字上限。接続済み・有効なサーバーのツールだけ Action モードで公開する |

ツール定義は `agent::tools::tool_specs()`（組み込み11ツール）と `agent::tools::mcp_tool_specs()`（接続済み MCP ツール）に集約している。新しいツールを追加したら `tool_specs()` / `mcp_tool_specs()`、`Controller::handle_tool_calls`、`src/ui/widgets.rs` の `tool_icon` を更新する。読み取り専用の組み込みツール（`list_files` / `search_files` / `read_file` / `read_skill`）は `agent::tools::is_read_only_tool` / `run_read_only_tool` に集約し、メインの `handle_tool_calls` とサブエージェントの両方が同じ実装を使う。MCP ツールの公開名・接続管理・結果整形は `src/agent/mcp/mod.rs`（[mcp.md](mcp.md) 参照）。

### 質問確認（`ask_user` ツール）

- `agent::tools::tool_specs()` の `ask_user` は `questions`（文字列配列）を受け付け、説明文で「依頼が不明瞭なときはファイル変更やコマンド実行の前に最初のターンで使い、ユーザーの回答を待つ」ことをモデルに指示する。Action モードの通常ターン（`ToolScope::All`）にだけ公開し、`ToolScope::ReadOnly`（サブエージェント）と Chat モードには公開しない
- `Controller::handle_tool_calls` が `questions`（互換で単数 `question` も可）を trim・空要素除外して `PendingQuestion { call_id, questions }` を作り、`Controller::pending_question` と `SessionData::pending_question` に保存する。空なら `Error: questions が必要です`、既に別の質問を待っているなら `Error: すでに別の質問を待っています` を Tool 結果として返す
- 質問待ちの間は `Controller::busy` を true のままにし、`maybe_continue_turn` は `pending_question` がある間は次ターンを開始しない。右レビューペインは `pending_question` がある間、ヘッダーを `MessageQuestion`「確認」に切り替え、提案領域の代わりに質問パネル（`question-panel`）を表示する
- `Controller::answer_question` は trim した回答が空なら `question-error` 用の「回答を入力してください。」を立て、空でなければ `ProviderMessage::Tool { call_id, content: "User answered:\n<回答>" }` を会話に追加し、`pending_question` を消して `maybe_continue_turn` でターンを再開する。入力変更（`set_question_answer`）でエラーを消す
- `Controller::stop` / `cancel_active` は待機中の質問に `Cancelled by the user. The question was not answered.` の Tool 結果を追加して `pending_question` を消す（会話のツール呼び出しと結果の対応を保つ）。セッションを切り替えて戻った場合は `SessionData::pending_question` から質問パネルを復元する
- `notify_response` がオン（`TUI` を除く）なら、質問を表示したときに `maybe_notify_question` が `nsh` の Notifications で通知する。id は `question-{session_id}`、本文はセッションタイトル + 質問文を ` / ` で連結して空白をまとめ先頭 120 文字に切り詰めたもの（空なら「質問があります」）

### サブエージェント（`subagent` ツール）

- 実体は `src/core/subagent.rs` の `SubagentManager`（NSH 非依存）。`Controller` が `subagent_manager: SubagentManager` と `subagents: Signal<Vec<SubagentInfo>>`（レビューペインの `subagent-list` に表示）、`pending_subagent_waits: Rc<RefCell<Vec<SubagentWait>>>`（`action=wait` の待機）を持つ
- `Controller::build_provider(ToolScope)` が `ToolScope::All`（通常ターン）と `ToolScope::ReadOnly`（サブエージェント）を作り分ける。`ProviderConfig::scope()` は Chat モードでは常に `ToolScope::None` を返し、`agent::genai_provider::tool_definitions(scope, mcp_tools)` が `ToolScope::ReadOnly` では読み取り専用ツール4つだけを公開する（MCP ツールは `ToolScope::All` のみ）
- サブエージェントの実行は `SubagentManager::start` が別スレッドで行い、`run_subagent` が最大 `MAX_STEPS`（12）ターンまで `AgentProvider::stream_turn` を回す。読み取り専用ツールは `agent::run_read_only_tool` で実行し、それ以外のツール呼び出しにはエラー文字列を返す（実行しない）
- 完了すると `SubagentEvent::Finished` を送り、`Controller::start_subagent_events` の受信タスクが `refresh_subagents()` と `answer_finished_subagent_waits()` を呼ぶ。`answer_finished_subagent_waits` は待機中の `subagent` 呼び出しに `Tool` メッセージを追加して `maybe_continue_turn()` する（`maybe_continue_turn` は `has_pending_subagent_waits()` が真の間は次ターンを開始しない）
- `Controller::stop` / `cancel_active`（セッション切替・ワークスペースを開く・新しい会話など）は `subagent_manager.cancel_all()` で実行中のサブエージェントを止め、`pending_subagent_waits` の呼び出しにはキャンセル結果を `Tool` メッセージとして追加する（会話の整合性を保つため）
- レビューペインの `subagent_section` はサブエージェントがあるときだけ `subagent-list` を表示し、各行 `subagent-{id}` に名前・id・状態（`running` / `completed` / `failed` / `cancelled`）・結果またはプロンプトの抜粋と、実行中の `cancel-subagent-{id}` ボタン（`Controller::cancel_subagent`）を置く

### 目標と TODO（`set_goal` / `set_todo` ツール）

- 実体は `src/core/todo.rs`（NSH 非依存）。`TodoStatus`（`Pending` / `InProgress` / `Completed`）、`TodoItem { content, status }`、`parse_goal` / `parse_todos` / `all_completed` / `goal_section` / `todo_section` / `summarize` を置く
- どちらも読み取り専用扱いの自動実行ツール（承認不要）。`Controller::handle_tool_calls` の `"set_goal"` / `"set_todo"` 分岐が `todo::parse_goal` / `todo::parse_todos` の結果を `Controller::goal` / `Controller::todos` に反映し、`save_session` で `SessionData::goal` / `SessionData::todos` に保存する
- `set_goal` は `{ goal }` を受け取る（`goal` が無ければ `Error: goal が必要です`）。trim し 2,000 文字で切り詰め、空文字なら解除。目標はエージェント自身のための状態で UI には表示しない（`# Goal` セクションとして Action モードのシステムプロンプトにだけ載る）
- `set_todo` は `{ todos: [{ content, status }] }` を受け取り、リストを丸ごと置き換える。空 content の項目はスキップ、未知の status は `pending` にフォールバック、最大 20 件・各 200 文字。空配列でクリア。コンテキストには成功時に `Todo list updated: 3 件 (完了 1 / 進行中 1 / 未着手 1)` のような結果を返す
- システムプロンプトは `system_prompt::compose_with_state(..., PromptState { goal, todos })` が組み立て、Action モードのときだけ `# Goal` / `# Todo` セクションを追記する（Chat モードでは載せない）。`Controller::system_prompt_tokens` / `context::system_tokens_with_state` も同じ状態を含めて推定する
- 右レビューペイン上部の `todo_section`（`todo-list`）が `Controller::todos` を表示する。見出しに `ToDo` と完了数（`1/3`）、各行 `todo-item-{index}` に状態アイコン（`CircleCheck` / `Loader2` / `Circle`）・内容・状態ラベル（`完了` / `進行中` / `未着手`）を並べる。TODO が空のときは何も表示しない
- セッションごとに保存し、セッション切替・新しい会話で復元・クリアされる
- 完了済みリストの自動クリア: 全項目が `completed` の TODO リスト（空でない）は直前の依頼のやり残しではなく完了した作業なので、次のユーザーメッセージ送信時に harness 側（`Controller::clear_finished_todos`）が自動でクリアして空にする（`todo::all_completed`）。新しいユーザーメッセージを送るとき（`send_composer_message`）と、キューから次のメッセージを送るとき（`start_next_queued_message`）に、会話へメッセージを積む前に判定して `Controller::todos` を空にし、`save_session` で保存する（右レビューペインの `todo-list` は次のターン開始時点で消え、システムプロンプトの `# Todo` も載らなくなる）。未着手・進行中の項目が残るリストはクリアしない

## スキル（`.agents/skills`）

- 探索場所はユーザーフォルダの `~/.agents/skills/<name>/SKILL.md` とワークスペースの `.agents/skills/<name>/SKILL.md`（`src/core/skills.rs`）。`Controller::active_provider` が毎ターン探索し、Action モードでは `# Skills` カタログとしてモデルに渡す（Chat モードでは渡さない）
- 有効なスキルは frontmatter の `name`（小文字英数字とハイフン、64 文字以内、フォルダ名と一致）と `description` を持つものだけ。同名はワークスペース側を優先する
- エージェントは読み取り専用ツール `read_skill` で `SKILL.md` や同梱ファイルを読む。`path` はスキルフォルダ内に正規化後も収まることを確認する（ワークスペース外のユーザースキルも読めるが、スキルフォルダ外へは出られない）
- `read_skill` は読み取り専用なので承認なしで自動実行してよい
- ユーザーはチャット入力欄の `@skill-name` メンションでスキルをコンテキストに直接添付できる。`Controller::resolve_mentions` が `SkillCatalog::doc_body`（frontmatter を除いた `SKILL.md` 本文、20,000 文字上限）を読み、オフのスキルは添付しない（`@/path` メンションはワークスペースのファイルを `Workspace::read` で読み、パス検証は通常のファイル読み込みと同じ）
- チャット入力欄の `attach-file` はシステムのファイルピッカー（`nsh_core::element::pick_files`）で選ばせたファイルのバイト列だけを渡す（ワークスペース外のパスを直接解決しない）。UTF-8 のテキストとして読めるファイルだけを `Controller::pending_attachments` に 20,000 文字上限で添付し、非 UTF-8 や 1 MiB 超はエラーにしてスキップする。送信時は `@` メンションと同じ `ProviderMessage::User::attachments` に入るが、ファイルピッカー由来の添付は「読み取り専用ツール」や承認フローの対象にはならず、ユーザーが明示的に選んだ入力データとしてモデルへ渡される
- MCP ツールは読み取り専用と申告されていても自動実行しない（すべて `ProposalKind::McpCall` の承認フローを通す）

## パス安全性

`Workspace::resolve` は絶対パス・`..`・ルート逸脱を拒否し、存在するファイルは canonicalize 後にルート配下であることを確認する。新規ファイルは親ディレクトリを canonicalize して確認する。この検証をバイパスする変更を入れないこと。

## 承認後の流れ（Controller）

- `resolve_proposal(id, approve)` が `Pending` の提案を処理する
  - File: 承認なら `Workspace::open(root).apply(path, before, after)`、失敗は `Failed(error)`。拒否は `Rejected`
  - Command: 拒否なら即 `Rejected`。承認なら `Running` にして別スレッドで実行し、`oneshot` で結果を受けて `Applied`（成功）または `Failed`、出力をツール結果文字列にしてモデルへ返す
  - McpCall: 拒否なら即 `Rejected`（`Rejected by the user. The MCP tool was not run.`）。承認なら `Running` にして別スレッドで `McpManager::call_tool(server, tool, arguments)` を実行し、結果を受けて `Applied`（`MCP tool finished (tool):\n...`）または `Failed`（`MCP tool failed: ...`）にし、結果をツール結果文字列としてモデルへ返す
- `finish_decision(id, call_id, status, content)` が提案ステータス更新 + Tool メッセージ追加 + `maybe_continue_turn()` + セッション保存を行う（コマンド/MCP の非同期完了は `apply_stored_command_result` で別セッションの保存データにも反映する）
- `maybe_continue_turn()` は `busy` かつ `Pending` / `Running` の提案が無いときだけ次のプロバイダターンを開始する
- `停止`（`stop()`）は実行中ワーカーをキャンセルし、`Pending` の提案を `Rejected` にしてキャンセル結果を Tool メッセージとして追加する（会話の整合性を保つため。MCP は `Cancelled by the user before approval. The MCP tool was not run.`）。`Running` のコマンド・MCP 呼び出しがあれば `busy` は true のまま完了を待つ
- コマンド結果の整形は `command_result`（終了コード / タイムアウト / stdout / stderr の切り詰め）、MCP 結果の整形は `agent/mcp/mod.rs` の `format_call_result`（ContentBlock のテキスト化・画像/音声/リソースのプレースホルダ・`is_error` の `Error: ` 付与・20,000 文字切り詰め）



