//! The file browser's place on an iPhone and an iPad, whose own pickers ask
//! for a picture and a file (`insert.rs`, `shell.rs`). What asks for any
//! other is a Mac's alone and is answered with nothing.

use gpui::{AnyWindowHandle, App};
use std::future::{ready, Future};
use std::path::PathBuf;

pub(crate) fn attach(_: &mut App) -> impl Future<Output = Vec<PathBuf>> + use<> {
    ready(Vec::new())
}

pub(crate) fn obsidian(_: &'static str, _: Option<PathBuf>, _: &mut App) -> impl Future<Output = Option<PathBuf>> + use<> {
    ready(None)
}

pub(crate) fn window(_: &App) -> Option<AnyWindowHandle> {
    None
}
