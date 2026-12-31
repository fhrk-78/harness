//! NSH-independent domain modules: persistence (`storage`, `settings`,
//! `session`), the workspace and its tools (`workspace`, `shell`, `skills`),
//! prompt assembly (`system_prompt`, `context`), and the conversation
//! features around them (`mentions`, `export`, `subagent`,
//! `custom_provider`). Nothing here depends on NSH.

pub mod context;
pub mod custom_provider;
pub mod export;
pub mod localization;
pub mod mentions;
pub mod session;
pub mod settings;
#[cfg(target_os = "windows")]
pub mod shell;
pub mod skills;
pub mod storage;
pub mod subagent;
pub mod system_prompt;
pub mod todo;
pub mod workspace;
