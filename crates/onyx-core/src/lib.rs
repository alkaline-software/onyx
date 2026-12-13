//! Onyx's core: everything without a window. The app crate draws it;
//! the CLI (`onyx-core`) runs each part from a terminal.

pub mod attach;
pub mod browse;
pub mod check;
pub mod config;
#[cfg(not(target_os = "ios"))]
pub mod docx;
pub mod faces;
pub mod fsops;
pub mod html;
pub mod intake;
pub mod link_card;
pub mod marks;
pub mod merge;
pub mod obsidian;
mod packs;
pub mod paths;
pub mod pdf;
pub mod preview;
pub mod process;
// Word and the web page alone use most of it.
#[cfg_attr(target_os = "ios", allow(dead_code))]
mod reading;
pub mod rhythm;
pub mod search;
pub mod shelves;
pub mod shortcut;
pub mod update;
pub mod uses;
pub mod vault;
// The folders' watcher where the system has none for a tree; built for
// a Mac's tests too, which is where it is checked.
#[cfg(any(target_os = "ios", all(test, target_os = "macos")))]
mod watch;
#[cfg(not(target_os = "ios"))]
pub mod web;
