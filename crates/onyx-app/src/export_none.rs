//! Export where there is none yet: an iPhone and an iPad, where the sheet
//! is not offered (`docs/platform.md`) and Typst, which sets the note, is
//! not built (`onyx-core`'s Cargo.toml). The window is written for the
//! sheet (`shell.rs`), and this stands in its place, so the window's code
//! is one on every system. Its menu entries are left out (`menu::NOT_HERE`).

use std::path::{Path, PathBuf};

use gpui::{actions, AnyElement, Context, Window};

use crate::shell::Shell;

actions!(onyx_export, [ExportNow, PagePrev, PageNext]);

/// The sheet, which is never open.
pub(crate) enum ExportSheet {}

impl ExportSheet {
    pub(crate) fn path(&self) -> &Path {
        match *self {}
    }
}

impl Shell {
    pub(crate) fn open_export(&mut self, _: PathBuf, _: &mut Window, _: &mut Context<Self>) {}

    pub(crate) fn print_note(&mut self, _: PathBuf, _: &mut Window, _: &mut Context<Self>) {}

    pub(crate) fn pick_export(&mut self, _: &'static str, _: &str, _: &mut Window, _: &mut Context<Self>) {}

    pub(crate) fn render_export(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<AnyElement> {
        None
    }

    pub(crate) fn probe_export(&mut self, _: &str, _: &mut Context<Self>) {}

    pub(crate) fn go_export_page(&mut self, _: usize, _: &mut Context<Self>) {}

    pub(crate) fn export_to(&mut self, _: &Path, _: &mut Window, _: &mut Context<Self>) {}
}
