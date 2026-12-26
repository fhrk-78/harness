//! The app's Rust UI: a coding-agent harness.
//!
//! This crate root keeps the NSH entry points (`App` and the native
//! module). The NSH-independent domain modules live in [`core`], the provider
//! layer in [`agent`] (backed by the genai crate, with one-shot helper-model
//! tasks in `agent::helper`) and the UI in [`ui`]: `controller` holds all
//! state and actions, and `sidebar` / `chat` / `review` / `settings` draw
//! each region.

mod agent;
mod core;
mod ui;

pub use core::storage::default_data_dir;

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
