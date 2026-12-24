//! The app's Rust UI: a coding-agent harness.
//!
//! This crate root keeps the NSH entry points (`App` and the native
//! module). The UI lives in [`ui`]: `controller` holds all state and
//! actions, and `sidebar` / `chat` / `review` / `settings_dialog` draw each
//! region. The agent layer (`agent`, backed by the genai crate), session
//! storage (`session`), skills (`skills`), the system prompt
//! (`system_prompt`) and workspace (`workspace`) do not depend on NSH.

mod agent;
mod approval;
mod compact;
mod context;
mod custom_provider;
mod export;
mod mentions;
mod session;
mod settings;
#[cfg(target_os = "windows")]
mod shell;
mod skills;
pub mod storage;
mod subagent;
mod system_prompt;
mod title;
mod ui;
mod workspace;

pub use storage::default_data_dir;

use nsh_core::element::desktop::window as app_window;
use nsh_core::prelude::*;

/// The app's UI set (`nsh.json` `"rust"`): what a TSX entry may import from
/// `fhrk78-harness/native`.
#[native_module("fhrk78-harness/native")]
fn native(registry: &mut Registry) {
	registry.register::<App>();
}

/// The application's root component: the first window's content on the
/// desktops, the app's screen off them.
#[component]
pub fn App() -> impl IntoElement {
	let ctrl = ui::Controller::new();
	let content = move || ui::shell(&ctrl);
	app_window()
		.id("main")
		.title("fhrk-78/harness")
		.content(content)
}
