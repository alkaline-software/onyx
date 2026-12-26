//! Export and Print: the sheet the studio's panes have (`file_view::export`),
//! over the window of the note showing. A note asked for from its row in the
//! sidebar or from the menu bar note shows first.

use std::path::PathBuf;

use gpui::{Context, Window};

use crate::shell::Shell;

impl Shell {
    pub(crate) fn open_export(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.open_note(path, window, cx);
        if let Some(note) = self.shown_file() {
            note.export(cx);
        }
    }

    pub(crate) fn print_note(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.open_note(path, window, cx);
        if let Some(note) = self.shown_file() {
            note.print(cx);
        }
    }
}
