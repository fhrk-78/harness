//! The workspace a coding agent works in: path validation, reads and writes,
//! and the change proposals that wait for the user's approval.

use std::io::Read;
use std::path::{Component, Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

use regex::Regex;
use serde::{Deserialize, Serialize};

/// At most this many matching lines are returned by [`Workspace::search`].
const SEARCH_MATCH_LIMIT: usize = 200;
/// Files larger than this many bytes are skipped by [`Workspace::search`].
const SEARCH_FILE_BYTES_LIMIT: u64 = 1_048_576;
/// At most this many files are visited by [`Workspace::search`].
const SEARCH_FILE_LIMIT: usize = 2_000;
/// At most this many bytes of command stdout/stderr are kept in memory.
const MAX_COMMAND_OUTPUT_BYTES: usize = 64 * 1024;

/// One matching line returned by [`Workspace::search`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchMatch {
	/// Workspace-relative path with `/` separators.
	pub path: String,
	/// 1-based line number.
	pub line: usize,
	/// The matching line's text.
	pub text: String,
}

/// The result of [`Workspace::search`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchResult {
	/// Matching lines in file path and line order, up to
	/// [`SEARCH_MATCH_LIMIT`].
	pub matches: Vec<SearchMatch>,
	/// Whether searching stopped early at a match or file limit.
	pub truncated: bool,
}

/// A change an agent proposed, waiting for the user's decision: a file edit
/// or a shell command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChangeProposal {
	/// The proposal's id in the UI.
	pub id: u64,
	/// The tool call that asked for it, to answer once it is decided.
	pub call_id: String,
	/// What the proposal would do.
	pub kind: ProposalKind,
	/// Where the proposal is in its life.
	pub status: ProposalStatus,
}

/// The action a [`ChangeProposal`] asks the user to approve.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProposalKind {
	/// Create or replace a file.
	File {
		/// The path relative to the workspace root.
		path: String,
		/// The file's content before the change (`None`: the file does not exist).
		before: Option<String>,
		/// The content after the change.
		after: String,
	},
	/// Run a shell command in the workspace root (PowerShell on Windows,
	/// preferring `pwsh.exe` then `powershell.exe` with `cmd.exe` fallback;
	/// `sh -c` elsewhere).
	Command {
		/// The command line as the agent wrote it.
		command: String,
	},
	/// Call a tool exposed by a connected MCP server.
	McpCall {
		/// Configured MCP server name.
		server: String,
		/// Tool name on the MCP server.
		tool: String,
		/// JSON arguments passed to the tool.
		arguments: serde_json::Value,
		/// Hash of the MCP server configuration when the proposal was made;
		/// approval is refused if the server has changed since.
		#[serde(default)]
		server_fingerprint: String,
	},
}

/// The state of a [`ChangeProposal`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ProposalStatus {
	/// Waiting for the user's approve or reject.
	Pending,
	/// The user approved a command and it is running.
	Running,
	/// The user approved it and it was written (or the command succeeded).
	Applied,
	/// The user rejected it; nothing was written or run.
	Rejected,
	/// The user approved it but applying or running failed.
	Failed(String),
}

/// The result of a command run with [`Workspace::run_command`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommandOutput {
	/// The exit code (`None` when a signal ended it or it timed out).
	pub exit_code: Option<i32>,
	/// Whether it exited successfully.
	pub success: bool,
	/// Whether it was killed after the timeout.
	pub timed_out: bool,
	/// Whether it was stopped because the user cancelled it.
	pub cancelled: bool,
	/// What it wrote to standard output.
	pub stdout: String,
	/// What it wrote to standard error.
	pub stderr: String,
}

/// A folder the agent may read and change.
#[derive(Debug, Clone)]
pub struct Workspace {
	root: PathBuf,
}

impl Workspace {
	/// Opens the folder at `path`: it must exist and be a directory.
	pub fn open(path: impl AsRef<Path>) -> Result<Self, String> {
		let path = path.as_ref();
		let root = std::fs::canonicalize(path)
			.map_err(|error| format!("ワークスペースを開けません ({}): {error}", path.display()))?;
		if !root.is_dir() {
			return Err(format!(
				"ワークスペースはフォルダではありません: {}",
				root.display()
			));
		}
		Ok(Self { root })
	}

	/// The canonical root path.
	pub fn root(&self) -> &Path {
		&self.root
	}

	/// Resolves `relative` inside the workspace, refusing absolute paths,
	/// parent traversal and anything that resolves outside the root through a
	/// symlink or junction.
	pub fn resolve(&self, relative: &str) -> Result<PathBuf, String> {
		let relative = relative.trim();
		if relative.is_empty() {
			return Err("パスが空です".into());
		}
		let path = Path::new(relative);
		let mut clean = PathBuf::new();
		for component in path.components() {
			match component {
				Component::Normal(part) => clean.push(part),
				Component::CurDir => {}
				Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
					return Err(format!("ワークスペースの外は参照できません: {relative}"));
				}
			}
		}
		if clean.as_os_str().is_empty() {
			return Err(format!("パスが不正です: {relative}"));
		}
		let target = self.root.join(&clean);
		if target.exists() {
			let canonical = std::fs::canonicalize(&target)
				.map_err(|error| format!("パスを確認できません ({relative}): {error}"))?;
			if !canonical.starts_with(&self.root) {
				return Err(format!("ワークスペースの外は参照できません: {relative}"));
			}
			return Ok(canonical);
		}
		// A new file: its nearest existing ancestor must be inside the root.
		let parent = target
			.parent()
			.ok_or_else(|| format!("パスが不正です: {relative}"))?;
		let mut existing = parent;
		while !existing.exists() {
			existing = existing
				.parent()
				.ok_or_else(|| format!("パスが不正です: {relative}"))?;
		}
		let canonical = std::fs::canonicalize(existing)
			.map_err(|error| format!("パスを確認できません ({relative}): {error}"))?;
		if !canonical.starts_with(&self.root) {
			return Err(format!("ワークスペースの外は参照できません: {relative}"));
		}
		Ok(target)
	}

	/// Reads a file of the workspace: `Ok(None)` when it does not exist.
	pub fn read(&self, relative: &str) -> Result<Option<String>, String> {
		let path = self.resolve(relative)?;
		if !path.exists() {
			return Ok(None);
		}
		let bytes = crate::storage::read_bytes_limited(
			&path,
			crate::storage::MAX_READ_BYTES,
		)
		.map_err(|error| format!("ファイルを読めません ({relative}): {error}"))?;
		Ok(Some(String::from_utf8_lossy(&bytes).into_owned()))
	}

	/// The workspace's `AGENTS.md` instructions, when the file exists. Read
	/// before each turn so edits to it apply to the next message.
	pub fn agents_md(&self) -> Option<String> {
		self.read("AGENTS.md").ok().flatten()
	}

	/// Writes `content` to a file of the workspace, creating parent folders.
	pub fn write(&self, relative: &str, content: &str) -> Result<(), String> {
		let path = self.resolve(relative)?;
		if let Some(parent) = path.parent() {
			std::fs::create_dir_all(parent)
				.map_err(|error| format!("フォルダを作れません ({relative}): {error}"))?;
		}
		std::fs::write(&path, content)
			.map_err(|error| format!("ファイルを書けません ({relative}): {error}"))
	}

	/// Applies an approved change: the file must still hold `expected_before`
	/// (a concurrent edit is a conflict and nothing is written).
	pub fn apply(
		&self,
		relative: &str,
		expected_before: Option<&str>,
		after: &str,
	) -> Result<(), String> {
		let current = self.read(relative)?;
		if current.as_deref() != expected_before {
			return Err(format!(
				"競合: 提案の作成後にファイルが変更されています: {relative}"
			));
		}
		self.write(relative, after)
	}

	/// Runs `command` in the workspace root, killing it after `timeout`.
	#[allow(dead_code)]
	pub fn run_command(&self, command: &str, timeout: Duration) -> Result<CommandOutput, String> {
		self.run_command_with_cancel(command, timeout, None)
	}

	/// Like [`run_command`], also stopping the command's process tree when
	/// `cancel` becomes true.
	pub fn run_command_with_cancel(
		&self,
		command: &str,
		timeout: Duration,
		cancel: Option<&AtomicBool>,
	) -> Result<CommandOutput, String> {
		let command = command.trim();
		if command.is_empty() {
			return Err("コマンドが空です".into());
		}
		#[cfg(target_os = "windows")]
		let mut child = crate::shell::spawn_command_line(command, &self.root)?;
		#[cfg(not(target_os = "windows"))]
		let mut child = {
			let mut cmd = std::process::Command::new("sh");
			cmd.arg("-c")
				.arg(command)
				.current_dir(&self.root)
				.stdin(Stdio::null())
				.stdout(Stdio::piped())
				.stderr(Stdio::piped());
			#[cfg(unix)]
			{
				use std::os::unix::process::CommandExt;
				cmd.process_group(0);
			}
			cmd.spawn()
				.map_err(|error| format!("コマンドを開始できません: {error}"))?
		};

		let stdout_pipe = child.stdout.take();
		let stderr_pipe = child.stderr.take();
		let (stdout_buffer, stdout_done) = spawn_output_reader(stdout_pipe);
		let (stderr_buffer, stderr_done) = spawn_output_reader(stderr_pipe);

		let start = Instant::now();
		let mut timed_out = false;
		let mut cancelled = false;
		let status = loop {
			match child.try_wait() {
				Ok(Some(status)) => break Some(status),
				Ok(None) => {
					if cancel.is_some_and(|flag| flag.load(Ordering::SeqCst)) {
						kill_process_tree(&mut child);
						cancelled = true;
						break None;
					}
					if start.elapsed() >= timeout {
						kill_process_tree(&mut child);
						timed_out = true;
						break None;
					}
					std::thread::sleep(Duration::from_millis(20));
				}
				Err(error) => return Err(format!("コマンドの完了を待てません: {error}")),
			}
		};
		let stdout = collect_output(&stdout_buffer, stdout_done);
		let stderr = collect_output(&stderr_buffer, stderr_done);
		Ok(CommandOutput {
			exit_code: status.and_then(|status| status.code()),
			success: status.is_some_and(|status| status.success()),
			timed_out,
			cancelled,
			stdout,
			stderr,
		})
	}

	/// Lists files under `relative` (the root when `None`), up to 200 entries,
	/// skipping build and VCS folders.
	pub fn list(&self, relative: Option<&str>) -> Result<Vec<String>, String> {
		let start = match relative.map(str::trim).filter(|p| !p.is_empty()) {
			Some(path) => self.resolve(path)?,
			None => self.root.clone(),
		};
		let mut files = Vec::new();
		let mut stack = vec![start];
		while let Some(dir) = stack.pop() {
			if files.len() >= 200 {
				break;
			}
			let entries = match std::fs::read_dir(&dir) {
				Ok(entries) => entries,
				Err(_) => continue,
			};
			let mut names: Vec<PathBuf> = entries
				.filter_map(|entry| entry.ok().map(|e| e.path()))
				.collect();
			names.sort();
			for path in names.into_iter().rev() {
				let Ok(metadata) = path.symlink_metadata() else {
					continue;
				};
				let file_type = metadata.file_type();
				// Never follow symlinks or junctions: they could point outside
				// the workspace or form a directory loop.
				if file_type.is_symlink() {
					continue;
				}
				let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
					continue;
				};
				if file_type.is_dir() {
					if matches!(name, ".git" | "target" | ".nsh" | "node_modules") {
						continue;
					}
					let Ok(canonical) = std::fs::canonicalize(&path) else {
						continue;
					};
					if !canonical.starts_with(&self.root) {
						continue;
					}
					stack.push(canonical);
				} else if file_type.is_file() {
					let relative = path
						.strip_prefix(&self.root)
						.unwrap_or(&path)
						.to_string_lossy()
						.replace('\\', "/");
					files.push(relative);
					if files.len() >= 200 {
						break;
					}
				}
			}
		}
		files.sort();
		Ok(files)
	}

	/// Searches file contents with the regular expression `pattern`.
	///
	/// `path` may name a single file (search just that file) or a folder
	/// (search recursively); when omitted, the whole workspace is searched.
	/// `include`, when given, is a regular expression matched against
	/// workspace-relative paths (with `/` separators) while walking a folder.
	/// Matching lines are returned in path and line order, up to 200 matches.
	pub fn search(
		&self,
		pattern: &str,
		path: Option<&str>,
		include: Option<&str>,
	) -> Result<SearchResult, String> {
		let pattern = pattern.trim();
		if pattern.is_empty() {
			return Err("pattern が空です".into());
		}
		let regex = Regex::new(pattern).map_err(|error| format!("無効な正規表現: {error}"))?;
		let include = match include.map(str::trim).filter(|source| !source.is_empty()) {
			Some(source) => Some(
				Regex::new(source).map_err(|error| format!("無効な include 正規表現: {error}"))?,
			),
			None => None,
		};
		let start = match path.map(str::trim).filter(|path| !path.is_empty()) {
			Some(path) => {
				let resolved = self.resolve(path)?;
				if !resolved.exists() {
					return Err(format!("パスが見つかりません: {path}"));
				}
				resolved
			}
			None => self.root.clone(),
		};
		let mut result = SearchResult {
			matches: Vec::new(),
			truncated: false,
		};
		if start.is_file() {
			let relative = self.relative_string(&start);
			self.search_file(&start, &relative, &regex, &mut result)?;
			return Ok(result);
		}
		if !start.is_dir() {
			return Err(format!("ファイルでもフォルダでもありません: {}", start.display()));
		}
		let mut files_seen = 0usize;
		self.search_dir(&start, &regex, include.as_ref(), &mut files_seen, &mut result);
		Ok(result)
	}

	fn search_dir(
		&self,
		dir: &Path,
		regex: &Regex,
		include: Option<&Regex>,
		files_seen: &mut usize,
		result: &mut SearchResult,
	) {
		if result.truncated {
			return;
		}
		let entries = match std::fs::read_dir(dir) {
			Ok(entries) => entries,
			Err(_) => return,
		};
		let mut paths: Vec<PathBuf> = entries
			.filter_map(|entry| entry.ok().map(|entry| entry.path()))
			.collect();
		paths.sort();
		for path in paths {
			if result.truncated {
				return;
			}
			let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
				continue;
			};
			let Ok(file_type) = path.symlink_metadata().map(|metadata| metadata.file_type()) else {
				continue;
			};
			// Never follow symlinks: they could point outside the workspace.
			if file_type.is_symlink() {
				continue;
			}
			if file_type.is_dir() {
				if matches!(name, ".git" | "target" | ".nsh" | "node_modules") {
					continue;
				}
				self.search_dir(&path, regex, include, files_seen, result);
			} else if file_type.is_file() {
				if *files_seen >= SEARCH_FILE_LIMIT {
					result.truncated = true;
					return;
				}
				*files_seen += 1;
				let relative = self.relative_string(&path);
				if include.is_some_and(|include| !include.is_match(&relative)) {
					continue;
				}
				let _ = self.search_file(&path, &relative, regex, result);
			}
		}
	}

	fn search_file(
		&self,
		path: &Path,
		relative: &str,
		regex: &Regex,
		result: &mut SearchResult,
	) -> Result<(), String> {
		let metadata = std::fs::metadata(path)
			.map_err(|error| format!("ファイルを確認できません ({relative}): {error}"))?;
		if metadata.len() > SEARCH_FILE_BYTES_LIMIT {
			return Ok(());
		}
		let bytes = match crate::storage::read_bytes_limited(path, SEARCH_FILE_BYTES_LIMIT) {
			Ok(bytes) => bytes,
			Err(_) => return Ok(()),
		};
		// Skip binary files (NUL bytes).
		if bytes.contains(&0) {
			return Ok(());
		}
		let content = String::from_utf8_lossy(&bytes);
		for (index, line) in content.lines().enumerate() {
			if !regex.is_match(line) {
				continue;
			}
			if result.matches.len() >= SEARCH_MATCH_LIMIT {
				result.truncated = true;
				return Ok(());
			}
			result.matches.push(SearchMatch {
				path: relative.to_string(),
				line: index + 1,
				text: line.to_string(),
			});
		}
		Ok(())
	}

	fn relative_string(&self, path: &Path) -> String {
		path.strip_prefix(&self.root)
			.unwrap_or(path)
			.to_string_lossy()
			.replace('\\', "/")
	}
}

/// Spawns a thread that drains `pipe`, keeping at most
/// [`MAX_COMMAND_OUTPUT_BYTES`] in a shared buffer and signalling `done` at
/// EOF. Keeping the buffer shared means a process tree that left the pipe
/// open cannot block the command worker after a timeout.
fn spawn_output_reader<R: Read + Send + 'static>(
	pipe: Option<R>,
) -> (Arc<Mutex<Vec<u8>>>, mpsc::Receiver<()>) {
	let buffer = Arc::new(Mutex::new(Vec::new()));
	let (tx, rx) = mpsc::channel();
	if let Some(mut pipe) = pipe {
		let target = Arc::clone(&buffer);
		std::thread::spawn(move || {
			let mut chunk = [0u8; 8192];
			loop {
				match pipe.read(&mut chunk) {
					Ok(0) | Err(_) => break,
					Ok(n) => {
						let mut bytes = target.lock().unwrap_or_else(|e| e.into_inner());
						let room = MAX_COMMAND_OUTPUT_BYTES.saturating_sub(bytes.len());
						if room > 0 {
							bytes.extend_from_slice(&chunk[..n.min(room)]);
						}
					}
				}
			}
			let _ = tx.send(());
		});
	} else {
		let _ = tx.send(());
	}
	(buffer, rx)
}

fn collect_output(buffer: &Arc<Mutex<Vec<u8>>>, done: mpsc::Receiver<()>) -> String {
	let _ = done.recv_timeout(Duration::from_millis(500));
	let bytes = buffer.lock().unwrap_or_else(|e| e.into_inner()).clone();
	String::from_utf8_lossy(&bytes).into_owned()
}

/// Kills the command and any descendants it started.
fn kill_process_tree(child: &mut std::process::Child) {
	let pid = child.id();
	#[cfg(target_os = "windows")]
	{
		let _ = std::process::Command::new("taskkill")
			.args(["/PID", &pid.to_string(), "/T", "/F"])
			.stdin(Stdio::null())
			.stdout(Stdio::null())
			.stderr(Stdio::null())
			.status();
		let _ = child.kill();
		let _ = child.wait();
	}
	#[cfg(unix)]
	{
		let _ = std::process::Command::new("kill")
			.args(["-KILL", &format!("-{pid}")])
			.stdin(Stdio::null())
			.stdout(Stdio::null())
			.stderr(Stdio::null())
			.status();
		let _ = child.kill();
		let _ = child.wait();
	}
	#[cfg(not(any(target_os = "windows", unix)))]
	{
		let _ = child.kill();
		let _ = child.wait();
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	fn temp_workspace(name: &str) -> (Workspace, PathBuf) {
		let base = std::env::temp_dir().join(format!(
			"harness-test-{name}-{}-{}",
			std::process::id(),
			std::time::SystemTime::now()
				.duration_since(std::time::UNIX_EPOCH)
				.unwrap()
				.as_nanos()
		));
		std::fs::create_dir_all(&base).unwrap();
		let workspace = Workspace::open(&base).unwrap();
		(workspace, base)
	}

	#[test]
	fn resolve_rejects_escapes() {
		let (workspace, _base) = temp_workspace("resolve");
		assert!(workspace.resolve("../outside.txt").is_err());
		assert!(workspace.resolve("/etc/passwd").is_err());
		assert!(workspace.resolve("C:\\Windows\\win.ini").is_err());
		assert!(workspace.resolve("").is_err());
		assert!(workspace.resolve("src/main.rs").is_ok());
	}

	#[test]
	fn list_skips_symlinked_directories() {
		let (workspace, base) = temp_workspace("list-symlink");
		let outside = base.with_extension("outside");
		std::fs::create_dir_all(&outside).unwrap();
		std::fs::write(outside.join("secret.txt"), "secret").unwrap();
		workspace.write("inside.txt", "inside").unwrap();
		let link = base.join("link");
		#[cfg(unix)]
		let linked = std::os::unix::fs::symlink(&outside, &link).is_ok();
		#[cfg(windows)]
		let linked = std::os::windows::fs::symlink_dir(&outside, &link).is_ok();
		#[cfg(not(any(unix, windows)))]
		let linked = false;
		let files = workspace.list(None).unwrap();
		assert!(files.contains(&"inside.txt".to_string()));
		if linked {
			assert!(!files.iter().any(|path| path.starts_with("link/")), "{files:?}");
		}
		let _ = std::fs::remove_file(&link);
		let _ = std::fs::remove_dir_all(&outside);
		let _ = std::fs::remove_dir_all(&base);
	}

	#[test]
	fn reads_agents_md_when_present() {
		let (workspace, _base) = temp_workspace("agents");
		assert_eq!(workspace.agents_md(), None);
		workspace
			.write("AGENTS.md", "Use the project style.\n")
			.unwrap();
		assert_eq!(
			workspace.agents_md().as_deref(),
			Some("Use the project style.\n")
		);
	}

	#[test]
	fn apply_checks_conflicts_and_writes() {
		let (workspace, base) = temp_workspace("apply");
		assert_eq!(workspace.read("hello.txt").unwrap(), None);
		workspace
			.apply("hello.txt", None, "Hello from harness!\n")
			.unwrap();
		assert_eq!(
			std::fs::read_to_string(base.join("hello.txt")).unwrap(),
			"Hello from harness!\n"
		);

		// The same proposal applied twice is a conflict.
		let error = workspace.apply("hello.txt", None, "other").unwrap_err();
		assert!(error.contains("競合"), "{error}");
		assert_eq!(
			std::fs::read_to_string(base.join("hello.txt")).unwrap(),
			"Hello from harness!\n"
		);

		// Updating with the current content as base succeeds.
		workspace
			.apply("hello.txt", Some("Hello from harness!\n"), "updated")
			.unwrap();
		assert_eq!(
			std::fs::read_to_string(base.join("hello.txt")).unwrap(),
			"updated"
		);
	}

	#[test]
	fn run_command_reports_output_and_exit_code() {
		let (workspace, _base) = temp_workspace("command");
		#[cfg(target_os = "windows")]
		let command = "echo hello-from-command";
		#[cfg(not(target_os = "windows"))]
		let command = "echo hello-from-command";
		let output = workspace
			.run_command(command, std::time::Duration::from_secs(10))
			.unwrap();
		assert!(output.success, "{output:?}");
		assert_eq!(output.exit_code, Some(0));
		assert!(!output.timed_out);
		assert!(output.stdout.contains("hello-from-command"), "{output:?}");

		let failed = workspace
			.run_command("exit 3", std::time::Duration::from_secs(10))
			.unwrap();
		assert!(!failed.success);
		assert_eq!(failed.exit_code, Some(3));
	}

	#[cfg(target_os = "windows")]
	#[test]
	fn run_command_uses_powershell_syntax() {
		let (workspace, _base) = temp_workspace("powershell-command");
		let output = workspace
			.run_command("Write-Output ('ps-' + (2 * 3))", std::time::Duration::from_secs(10))
			.unwrap();
		assert!(output.success, "{output:?}");
		assert!(output.stdout.contains("ps-6"), "{output:?}");
	}

	#[cfg(target_os = "windows")]
	#[test]
	fn run_command_times_out() {
		let (workspace, _base) = temp_workspace("command-timeout");
		let output = workspace
			.run_command(
				"ping -n 10 127.0.0.1",
				std::time::Duration::from_millis(200),
			)
			.unwrap();
		assert!(output.timed_out, "{output:?}");
		assert!(!output.success);
	}

	#[test]
	fn command_output_reader_caps_captured_bytes() {
		let input = vec![b'a'; MAX_COMMAND_OUTPUT_BYTES + 4096];
		let (buffer, done) = spawn_output_reader(Some(std::io::Cursor::new(input)));
		let output = collect_output(&buffer, done);
		assert_eq!(output.len(), MAX_COMMAND_OUTPUT_BYTES);
	}

	#[test]
	fn run_command_can_be_cancelled() {
		let (workspace, _base) = temp_workspace("command-cancel");
		#[cfg(target_os = "windows")]
		let command = "ping -n 10 127.0.0.1";
		#[cfg(not(target_os = "windows"))]
		let command = "sleep 10";
		let cancel = AtomicBool::new(false);
		let output = std::thread::scope(|scope| {
			let handle = scope.spawn(|| {
				workspace.run_command_with_cancel(
					command,
					Duration::from_secs(10),
					Some(&cancel),
				)
			});
			std::thread::sleep(Duration::from_millis(100));
			cancel.store(true, Ordering::SeqCst);
			handle.join().unwrap()
		})
		.unwrap();
		assert!(output.cancelled, "{output:?}");
		assert!(!output.success);
	}

	#[test]
	fn write_creates_parent_folders_and_list_skips_target() {
		let (workspace, base) = temp_workspace("list");
		workspace.write("src/new/file.txt", "x").unwrap();
		workspace.write("target/skip.txt", "x").unwrap();
		workspace.write(".git/config", "x").unwrap();
		let files = workspace.list(None).unwrap();
		assert_eq!(files, vec!["src/new/file.txt".to_string()]);
		assert!(base.join("src/new/file.txt").exists());
	}

	#[test]
	fn search_finds_regex_matches_in_single_or_multiple_files() {
		let (workspace, _base) = temp_workspace("search");
		workspace
			.write(
				"src/main.rs",
				"fn main() {\n    let value = 42;\n    println!(\"value {value}\");\n}\n",
			)
			.unwrap();
		workspace
			.write("src/other.rs", "// nothing here\nfn helper() {}\n")
			.unwrap();
		workspace
			.write("notes.txt", "value is 42\nanother value\n")
			.unwrap();
		workspace.write("target/generated.rs", "value 42\n").unwrap();
		workspace.write("binary.dat", "value 42\0").unwrap();

		// A single file path searches just that file.
		let single = workspace
			.search(r"value\s*=\s*\d+", Some("src/main.rs"), None)
			.unwrap();
		assert!(!single.truncated);
		assert_eq!(
			single.matches,
			vec![SearchMatch {
				path: "src/main.rs".into(),
				line: 2,
				text: "    let value = 42;".into(),
			}]
		);

		// Omitting the path searches the whole workspace recursively, skipping
		// excluded folders and binary files.
		let all = workspace.search("value", None, None).unwrap();
		let locations: Vec<(String, usize)> = all
			.matches
			.iter()
			.map(|item| (item.path.clone(), item.line))
			.collect();
		assert_eq!(
			locations,
			vec![
				("notes.txt".to_string(), 1),
				("notes.txt".to_string(), 2),
				("src/main.rs".to_string(), 2),
				("src/main.rs".to_string(), 3),
			]
		);

		// A folder path searches multiple files under it; include filters by
		// workspace-relative path.
		let folder = workspace
			.search("value", Some("src"), Some(r"\.rs$"))
			.unwrap();
		assert_eq!(folder.matches.len(), 2);
		assert!(folder.matches.iter().all(|item| item.path == "src/main.rs"));
		let filtered = workspace
			.search("nothing", Some("src"), Some(r"other\.rs$"))
			.unwrap();
		assert_eq!(filtered.matches.len(), 1);
		assert_eq!(filtered.matches[0].path, "src/other.rs");

		// Invalid patterns, missing paths and escapes are errors.
		assert!(
			workspace
				.search("(unclosed", None, None)
				.unwrap_err()
				.contains("無効な正規表現")
		);
		assert!(
			workspace
				.search("value", Some("missing.txt"), None)
				.unwrap_err()
				.contains("パスが見つかりません")
		);
		assert!(workspace.search("value", Some("../outside"), None).is_err());
	}

	#[test]
	fn search_truncates_at_the_match_limit() {
		let (workspace, _base) = temp_workspace("search-limit");
		let content = "hit\n".repeat(SEARCH_MATCH_LIMIT + 5);
		workspace.write("many.txt", &content).unwrap();
		let result = workspace.search("hit", None, None).unwrap();
		assert_eq!(result.matches.len(), SEARCH_MATCH_LIMIT);
		assert!(result.truncated);
	}
}
