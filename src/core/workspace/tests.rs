//! Unit tests for the `workspace` module.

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
		assert!(
			!files.iter().any(|path| path.starts_with("link/")),
			"{files:?}"
		);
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
		.run_command(
			"Write-Output ('ps-' + (2 * 3))",
			std::time::Duration::from_secs(10),
		)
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
			workspace.run_command_with_cancel(command, Duration::from_secs(10), Some(&cancel))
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
	workspace
		.write("target/generated.rs", "value 42\n")
		.unwrap();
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
