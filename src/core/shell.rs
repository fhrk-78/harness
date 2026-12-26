//! Windows shell selection: prefer PowerShell 7 (`pwsh.exe`), then Windows
//! PowerShell (`powershell.exe`), and fall back to `cmd.exe` when a shell
//! cannot be started. Only spawn failures fall back; a shell that starts and
//! returns a non-zero exit status is not retried in another shell.

use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};

pub(crate) const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// A Windows shell in preference order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WindowsShell {
	/// PowerShell 7 (`pwsh.exe`).
	Pwsh,
	/// Windows PowerShell (`powershell.exe`).
	PowerShell,
	/// The command prompt (`cmd.exe`).
	Cmd,
}

impl WindowsShell {
	/// Every supported shell, in the order they are tried.
	pub(crate) const ALL: [WindowsShell; 3] = [
		WindowsShell::Pwsh,
		WindowsShell::PowerShell,
		WindowsShell::Cmd,
	];

	/// The executable name searched for on `PATH`.
	pub(crate) fn executable(self) -> &'static str {
		match self {
			WindowsShell::Pwsh => "pwsh.exe",
			WindowsShell::PowerShell => "powershell.exe",
			WindowsShell::Cmd => "cmd.exe",
		}
	}

	/// Invocation of a raw shell command line in this shell.
	pub(crate) fn command_line(self, command: &str) -> ShellInvocation {
		match self {
			WindowsShell::Pwsh | WindowsShell::PowerShell => ShellInvocation {
				shell: self,
				program: self.executable(),
				args: vec![
					"-NoLogo".to_string(),
					"-NoProfile".to_string(),
					"-NonInteractive".to_string(),
					"-Command".to_string(),
					command.to_string(),
				],
				raw_args: None,
			},
			WindowsShell::Cmd => ShellInvocation {
				shell: self,
				program: self.executable(),
				args: vec!["/D".to_string(), "/S".to_string(), "/C".to_string()],
				raw_args: Some(format!("\"{command}\"")),
			},
		}
	}

	/// Invocation of `program` with separate `args` (for example an MCP
	/// stdio server) through this shell.
	pub(crate) fn program(self, program: &str, args: &[String]) -> ShellInvocation {
		let program = program.trim();
		match self {
			WindowsShell::Pwsh | WindowsShell::PowerShell => {
				let mut script = String::from("& ");
				script.push_str(&powershell_quote(program));
				for arg in args {
					script.push(' ');
					script.push_str(&powershell_quote(arg));
				}
				ShellInvocation {
					shell: self,
					program: self.executable(),
					args: vec![
						"-NoLogo".to_string(),
						"-NoProfile".to_string(),
						"-NonInteractive".to_string(),
						"-Command".to_string(),
						script,
					],
					raw_args: None,
				}
			}
			WindowsShell::Cmd => {
				let mut line = cmd_quote(program);
				for arg in args {
					line.push(' ');
					line.push_str(&cmd_quote(arg));
				}
				ShellInvocation {
					shell: self,
					program: self.executable(),
					args: vec!["/D".to_string(), "/S".to_string(), "/C".to_string()],
					raw_args: Some(format!("\"{line}\"")),
				}
			}
		}
	}
}

/// One command line to start a shell candidate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ShellInvocation {
	pub(crate) shell: WindowsShell,
	pub(crate) program: &'static str,
	pub(crate) args: Vec<String>,
	/// Raw text appended after `args` (used by `cmd.exe /C`, which does not
	/// follow the usual Windows argument escaping rules).
	pub(crate) raw_args: Option<String>,
}

impl ShellInvocation {
	/// Builds a synchronous `std::process::Command` for this invocation.
	pub(crate) fn std_command(&self) -> Command {
		let mut command = Command::new(self.program);
		command.args(&self.args);
		if let Some(raw) = &self.raw_args {
			command.raw_arg(raw);
		}
		command
	}

	/// Builds a `tokio::process::Command` for this invocation.
	pub(crate) fn tokio_command(&self) -> tokio::process::Command {
		let mut command = tokio::process::Command::new(self.program);
		command.args(&self.args);
		if let Some(raw) = &self.raw_args {
			command.raw_arg(raw);
		}
		command
	}
}

/// All shell invocations for a raw command line, in preference order.
pub(crate) fn command_line_invocations(command: &str) -> Vec<ShellInvocation> {
	WindowsShell::ALL
		.into_iter()
		.map(|shell| shell.command_line(command))
		.collect()
}

/// All shell invocations for `program` and `args`, in preference order.
pub(crate) fn program_invocations(program: &str, args: &[String]) -> Vec<ShellInvocation> {
	WindowsShell::ALL
		.into_iter()
		.map(|shell| shell.program(program, args))
		.collect()
}

/// Starts the first available shell with `command`, in the order
/// `pwsh.exe`, `powershell.exe`, `cmd.exe`. Only spawn failures fall back.
pub(crate) fn spawn_command_line(command: &str, current_dir: &Path) -> Result<Child, String> {
	spawn_first_available(command_line_invocations(command), current_dir)
}

fn spawn_first_available(
	invocations: impl IntoIterator<Item = ShellInvocation>,
	current_dir: &Path,
) -> Result<Child, String> {
	let mut errors = Vec::new();
	for invocation in invocations {
		let mut command = invocation.std_command();
		command
			.current_dir(current_dir)
			.stdin(Stdio::null())
			.stdout(Stdio::piped())
			.stderr(Stdio::piped())
			.creation_flags(CREATE_NO_WINDOW);
		match command.spawn() {
			Ok(child) => return Ok(child),
			Err(error) => errors.push(format!("{}: {error}", invocation.shell.executable())),
		}
	}
	Err(format!("コマンドを開始できません: {}", errors.join(" / ")))
}

/// A single-quoted PowerShell literal (embedded `'` doubled).
fn powershell_quote(value: &str) -> String {
	let mut out = String::with_capacity(value.len() + 2);
	out.push('\'');
	for ch in value.chars() {
		if ch == '\'' {
			out.push('\'');
			out.push('\'');
		} else {
			out.push(ch);
		}
	}
	out.push('\'');
	out
}

/// An argument quoted for `cmd.exe /C`. Simple arguments are left bare;
/// whitespace and cmd metacharacters are wrapped in double quotes.
fn cmd_quote(value: &str) -> String {
	let needs_quotes = value.is_empty()
		|| value.chars().any(|ch| {
			ch.is_whitespace()
				|| matches!(
					ch,
					'"' | '&' | '|' | '<' | '>' | '^' | '(' | ')' | '%' | '!'
				)
		});
	if !needs_quotes {
		return value.to_string();
	}
	let escaped = value.replace('"', "\\\"");
	format!("\"{escaped}\"")
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn prefers_pwsh_then_powershell_then_cmd() {
		let executables: Vec<&str> = WindowsShell::ALL
			.iter()
			.map(|shell| shell.executable())
			.collect();
		assert_eq!(executables, vec!["pwsh.exe", "powershell.exe", "cmd.exe"]);
		let invocations = command_line_invocations("echo hi");
		assert_eq!(
			invocations
				.iter()
				.map(|invocation| invocation.shell)
				.collect::<Vec<_>>(),
			vec![
				WindowsShell::Pwsh,
				WindowsShell::PowerShell,
				WindowsShell::Cmd
			]
		);
	}

	#[test]
	fn builds_powershell_and_cmd_command_lines() {
		let pwsh = WindowsShell::Pwsh.command_line("Write-Output 'ok'");
		assert_eq!(pwsh.program, "pwsh.exe");
		assert_eq!(
			pwsh.args,
			vec![
				"-NoLogo",
				"-NoProfile",
				"-NonInteractive",
				"-Command",
				"Write-Output 'ok'"
			]
		);
		assert_eq!(pwsh.raw_args, None);

		let cmd = WindowsShell::Cmd.command_line("echo hi");
		assert_eq!(cmd.program, "cmd.exe");
		assert_eq!(cmd.args, vec!["/D", "/S", "/C"]);
		assert_eq!(cmd.raw_args.as_deref(), Some("\"echo hi\""));
	}

	#[test]
	fn quotes_program_arguments_for_powershell_and_cmd() {
		let args = vec![
			"@playwright/mcp@latest".to_string(),
			"--headless".to_string(),
			"arg with space".to_string(),
			"it's".to_string(),
		];
		let ps = WindowsShell::PowerShell.program("npx", &args);
		assert_eq!(ps.program, "powershell.exe");
		assert_eq!(
			ps.args.last().map(String::as_str),
			Some("& 'npx' '@playwright/mcp@latest' '--headless' 'arg with space' 'it''s'")
		);

		let cmd = WindowsShell::Cmd.program(r"C:\Program Files\nodejs\npx.cmd", &args);
		assert_eq!(
			cmd.raw_args.as_deref(),
			Some(
				"\"\"C:\\Program Files\\nodejs\\npx.cmd\" @playwright/mcp@latest --headless \"arg with space\" it's\""
			)
		);
	}

	#[test]
	fn cmd_invocation_runs_with_raw_command_line() {
		let temp = std::env::temp_dir();
		let invocation = WindowsShell::Cmd.command_line("echo cmd-raw-ok");
		let output = invocation
			.std_command()
			.current_dir(&temp)
			.output()
			.expect("spawn cmd");
		assert!(output.status.success(), "{output:?}");
		let stdout = String::from_utf8_lossy(&output.stdout);
		assert!(stdout.contains("cmd-raw-ok"), "{stdout:?}");
	}

	#[test]
	fn falls_back_when_first_shell_cannot_spawn() {
		let temp = std::env::temp_dir();
		let invocations = vec![
			ShellInvocation {
				shell: WindowsShell::Pwsh,
				program: "definitely-not-a-real-shell-xyz.exe",
				args: vec!["-Command".into(), "echo missing".into()],
				raw_args: None,
			},
			WindowsShell::Cmd.command_line("echo fallback-ok"),
		];
		let mut child = spawn_first_available(invocations, &temp).expect("fallback child");
		let status = child.wait().expect("wait child");
		assert!(status.success(), "{status:?}");
		let mut stdout = String::new();
		use std::io::Read;
		child
			.stdout
			.take()
			.expect("stdout")
			.read_to_string(&mut stdout)
			.expect("read stdout");
		assert!(stdout.contains("fallback-ok"), "{stdout:?}");
	}
}
