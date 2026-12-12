//! Insert: a table, pictures or files brought into a note at its caret,
//! from the Editing Tools (`shell/editing.rs`) or from one short menu
//! (`entries`): the note's right click, an iPhone's More at the page's
//! foot, and the system's edit menu at a finger's caret. A picture or a
//! file comes in as a paste of it does (`Editor::attach_files`): kept
//! in the vault's assets and referred to at the caret in standard
//! markdown. A table is the editor's own (`Editor::insert_table`).
//!
//! What is chosen comes from the system's own pickers: on a Mac the open
//! panel, shown only pictures for Insert Image… (`sys::choose_pictures`);
//! on an iPhone and an iPad the picker of the photos and the picker of
//! Files (`sys::pick_photos`, `sys::pick_files`), whose answers are copies
//! of the app's own, let go once they are in the vault.

use std::path::PathBuf;

use futures::future::LocalBoxFuture;
use futures::FutureExt as _;
use gpui::*;

use crate::editor::Editor;
use crate::i18n::t;
use crate::menu::Entry;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Kind {
    Table,
    Image,
    File,
}

/// Insert's menu, the same wherever it opens.
pub(crate) fn entries() -> Vec<Entry> {
    vec![
        Entry::choice("insert-table", "icons/table.svg", t("Insert Table")),
        Entry::choice("insert-image", "icons/photo.svg", t("Insert Image…")),
        Entry::choice("insert-file", "icons/file.svg", t("Insert File…")),
    ]
}

/// The kind a choice of `entries` names.
pub(crate) fn kind(id: &str) -> Option<Kind> {
    match id {
        "insert-table" => Some(Kind::Table),
        "insert-image" => Some(Kind::Image),
        "insert-file" => Some(Kind::File),
        _ => None,
    }
}

/// That kind brought into the note at its caret: a table at once, a
/// picture or a file once it is chosen. The keyboard is the note's again
/// first, so the caret shows where what comes will stand; on an iPhone
/// and an iPad only for a table, to be typed in: there the keyboard
/// coming out while a picker was shown kept the picker from showing, and
/// a picture or a file needs no keyboard.
pub(crate) fn bring(editor: Entity<Editor>, kind: Kind, window: &mut Window, cx: &mut App) {
    if editor.read(cx).locked() {
        return;
    }
    if kind == Kind::Table || cfg!(not(target_os = "ios")) {
        let focus = editor.read(cx).focus_handle(cx);
        window.focus(&focus, cx);
    }
    if kind == Kind::Table {
        editor.update(cx, |e, cx| e.insert_table(cx));
        return;
    }
    let chosen = choose(kind, cx);
    let editor = editor.downgrade();
    cx.spawn(async move |cx| {
        let files = chosen.await;
        if files.is_empty() {
            return;
        }
        let Ok(kept) = editor.update(cx, |e, cx| e.attach_files(files.clone(), cx)) else { return };
        kept.await;
        // A picker's answers are the app's own copies, made for this.
        if cfg!(target_os = "ios") {
            for file in &files {
                let _ = std::fs::remove_file(file);
            }
        }
    })
    .detach();
}

/// Where a picker of the photos writes what it hands over: emptied of
/// what an earlier one left.
#[cfg(target_os = "ios")]
fn photos_dir() -> PathBuf {
    let dir = std::env::temp_dir().join("onyx-insert");
    let _ = std::fs::remove_dir_all(&dir);
    dir
}

#[cfg(target_os = "ios")]
fn choose(kind: Kind, _: &mut App) -> LocalBoxFuture<'static, Vec<PathBuf>> {
    let rx = if kind == Kind::Image { crate::sys::pick_photos(photos_dir()) } else { crate::sys::pick_files() };
    async move { rx.await.unwrap_or_default() }.boxed_local()
}

#[cfg(target_os = "macos")]
fn choose(kind: Kind, cx: &mut App) -> LocalBoxFuture<'static, Vec<PathBuf>> {
    if kind == Kind::Image {
        let rx = crate::sys::choose_pictures();
        return async move { rx.await.unwrap_or_default() }.boxed_local();
    }
    panel(cx)
}

#[cfg(not(any(target_os = "macos", target_os = "ios")))]
fn choose(_: Kind, cx: &mut App) -> LocalBoxFuture<'static, Vec<PathBuf>> {
    panel(cx)
}

/// gpui's own panel of files, any kind, several at once.
#[cfg(not(target_os = "ios"))]
fn panel(cx: &mut App) -> LocalBoxFuture<'static, Vec<PathBuf>> {
    let rx = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: true, prompt: Some(t("Insert").into()) });
    async move { rx.await.ok().and_then(Result::ok).flatten().unwrap_or_default() }.boxed_local()
}
