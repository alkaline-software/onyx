//! The links of a vault's notes as its files take new names and places
//! (`onyx_core::links`), as the windows have it:
//!
//! - **Renamed or moved in Onyx**, from either window, they follow by
//!   themselves and nothing is said: the file goes, a note open here is changed
//!   through its editor as one step of undo, from what it holds, and every other
//!   note is written behind it, off the window's thread (`bring_along`).
//! - **By another app or another device** (`onyx_core::names`) they are asked
//!   about, since the Onyx of that device may be writing the same links: the
//!   vault is left alone for a while (`PAUSE`), and only if links still say the
//!   old name does a notice say so, with a button that mends them. It goes as
//!   they are mended by whatever hand, and by itself after a while (`ASKED_FOR`).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gpui::*;

use onyx_core::links::{self, Links, Moves};
use onyx_core::names::Names;
use onyx_core::vault;

use super::{library, Ask, Notice, Shell};
use crate::i18n::{count, tf};

/// A name changed elsewhere has this long for its links to come by themselves.
const PAUSE: Duration = Duration::from_secs(10);
/// While the notice hangs, a burst of notes coming in is counted once.
const AGAIN: Duration = Duration::from_secs(1);
/// How long the notice waits to be answered with the window in front.
pub(super) const ASKED_FOR: Duration = Duration::from_secs(60);

/// What the vault shown is called, and what was renamed in it elsewhere.
#[derive(Default)]
pub(crate) struct Elsewhere {
    names: Arc<Mutex<Option<Names>>>,
    /// Which look at the links is the last asked for.
    asked: usize,
    /// The names the notice is about.
    moves: Vec<(PathBuf, PathBuf)>,
}

/// `with` the vault's names, read the first time they are asked for: off the
/// window's thread.
fn with_names<T>(names: &Mutex<Option<Names>>, root: &Path, with: impl FnOnce(&mut Names) -> T) -> T {
    with(names.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(|| Names::read(root)))
}

/// The names left on the disk for the next launch, where they were read at all.
fn keep(names: &Mutex<Option<Names>>) {
    if let Some(names) = names.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        names.keep();
    }
}

/// The notes' links brought along on a thread of their own, which waits as long
/// as a note in iCloud takes to come. A note that could not be written is said
/// in the main window.
pub(crate) fn bring_along(cx: &mut App) {
    let (tx, rx) = futures::channel::oneshot::channel();
    let begun = std::thread::Builder::new().name("links".into()).spawn(move || {
        crate::trace::stamp("links begin");
        let _ = tx.send(links::finish());
        crate::trace::stamp("links end");
    });
    if begun.is_err() {
        return links::written();
    }
    cx.spawn(async move |cx| {
        let Some((note, why)) = rx.await.ok().and_then(|failed| failed.into_iter().next()) else { return };
        cx.update(|cx| {
            if let Some(shell) = cx.try_global::<crate::MainShell>().and_then(|m| m.0.upgrade()) {
                shell.update(cx, |s, cx| s.say(tf("The note could not be written: {why}", &[("why", &format!("{}: {why}", vault::title(&note)))]), cx));
            }
        });
    })
    .detach();
}

/// The vault a file is in, that one among the lists' which holds it: none for a
/// file that is in no vault, whose folder is no business of Onyx's.
fn vault_with(path: &Path, shown: Option<&Path>) -> Option<PathBuf> {
    let holds = |v: &Path| path != v && path.starts_with(v);
    shown.filter(|v| holds(v)).map(Path::to_path_buf).or_else(|| library::vaults_here(library::container_now().as_deref()).into_iter().find(|v| holds(v)))
}

/// Files renamed or moved, and their links with them, by someone other than the
/// main window: the menu bar note, whose tree is of the vault `shown`. The main
/// window's open notes are changed in its editors, unless it is `busy`: asked
/// from inside its own update.
pub(crate) fn carry(moves: &Moves, shown: Option<&Path>, busy: bool, cx: &mut App) -> std::io::Result<()> {
    let main = cx.try_global::<crate::MainShell>().and_then(|m| m.0.upgrade()).filter(|_| !busy);
    let main_root = main.as_ref().and_then(|s| s.read(cx).vault_root().map(Path::to_path_buf));
    let Some(root) = moves.first().and_then(|(from, _)| vault_with(from, shown).or_else(|| vault_with(from, main_root.as_deref()))) else {
        return moves.iter().try_for_each(|(from, to)| std::fs::rename(from, to));
    };
    let main = main.filter(|_| main_root.as_ref() == Some(&root));
    let (open, folders) = main.as_ref().map(|s| s.read(cx).open_after(moves)).unwrap_or_else(|| (Vec::new(), links::folders(&root)));
    links::carry(&root, moves, &folders, &open)?;
    if main.is_some() {
        main_follows(&root, moves, cx);
    }
    bring_along(cx);
    Ok(())
}

/// The main window's open notes, and what it knows by its path, follow what was
/// renamed or moved outside it: with its window to hand, once whoever asks is
/// done.
fn main_follows(root: &Path, moves: &Moves, cx: &mut App) {
    let Some((shell, handle)) = cx.try_global::<crate::MainShell>().and_then(|m| Some((m.0.upgrade()?, m.1))) else { return };
    let (root, moves) = (root.to_path_buf(), moves.to_vec());
    cx.defer(move |cx| {
        let _ = handle.update(cx, |_, window, cx| {
            shell.update(cx, |s, cx| {
                s.names_moved(&moves, cx);
                s.follow_moves(&moves, window, cx);
                s.relink_open(&root, &moves, cx);
            })
        });
    });
}

/// A file or a folder renamed or moved already, in the file browser: its links
/// follow, where it is in a vault still.
#[cfg(not(target_os = "ios"))]
pub(crate) fn went(from: &Path, to: &Path, cx: &mut App) {
    let main = cx.try_global::<crate::MainShell>().and_then(|m| m.0.upgrade());
    let main_root = main.as_ref().and_then(|s| s.read(cx).vault_root().map(Path::to_path_buf));
    let Some(root) = vault_with(from, main_root.as_deref()).filter(|root| to.starts_with(root)) else { return };
    let moves = [(from.to_path_buf(), to.to_path_buf())];
    let main = main.filter(|_| main_root.as_ref() == Some(&root));
    let open = main.as_ref().map(|s| s.read(cx).open_after(&moves).0).unwrap_or_default();
    links::follow(&root, &moves, &open);
    if main.is_some() {
        main_follows(&root, &moves, cx);
    }
    bring_along(cx);
}

/// A name for a file: a note's or a folder's, an asset's with its extension.
fn called(path: &Path) -> String {
    if vault::is_note(path) { vault::title(path) } else { library::vault_name(path) }
}

/// What the notice says of names changed elsewhere, and of the links that did
/// not follow.
fn news(moves: &Moves, left: usize) -> String {
    let (what, links) = match moves {
        [(from, to)] if from.file_name() == to.file_name() => (tf("“{name}” was moved.", &[("name", &called(to))]), count(left, "{n} link still leads to its old place.", "{n} links still lead to its old place.")),
        [(from, to)] => (tf("“{old}” is now “{new}”.", &[("old", &called(from)), ("new", &called(to))]), count(left, "{n} link still says the old name.", "{n} links still say the old name.")),
        many => (tf("{n} names were changed outside Onyx.", &[("n", &many.len())]), count(left, "{n} link still says an old name.", "{n} links still say the old names.")),
    };
    // Two sentences, with no room between them where a language has none.
    let room = if what.ends_with('。') { "" } else { " " };
    format!("{what}{room}{links}")
}

impl Shell {
    // -- by this window -------------------------------------------------------

    /// The notes open here by where they are after `moves`, and the vault's
    /// folders: what `links::carry` asks of a window.
    fn open_after(&self, moves: &Moves) -> (Vec<PathBuf>, Vec<PathBuf>) {
        let open = self.tabs.iter().filter(|t| t.note.is_note()).map(|t| vault::moved_path(&t.path, moves)).collect();
        (open, self.vault.as_ref().map(|v| v.tree.folders()).unwrap_or_default())
    }

    /// Files and folders renamed or moved, all or none, and every link that led
    /// to them or out of them along: the open notes' here, the rest behind.
    /// What knows them by their paths follows after (`follow_moves`), and then
    /// the open notes' links are changed (`relink_open`).
    pub(super) fn carry(&mut self, moves: &Moves, window: &mut Window, cx: &mut Context<Self>) -> std::io::Result<()> {
        crate::trace::stamp("rename begins");
        let Some((from, _)) = moves.first() else { return Ok(()) };
        match vault_with(from, self.vault_root()) {
            Some(root) if self.vault_root() == Some(root.as_path()) => {
                let (open, folders) = self.open_after(moves);
                links::carry(&root, moves, &folders, &open)?;
                self.names_moved(moves, cx);
                self.follow_moves(moves, window, cx);
                self.relink_open(&root, moves, cx);
            }
            // In another vault, from the menu bar note's window.
            Some(root) => {
                links::carry(&root, moves, &links::folders(&root), &[])?;
                self.follow_moves(moves, window, cx);
            }
            None => {
                moves.iter().try_for_each(|(from, to)| std::fs::rename(from, to))?;
                self.follow_moves(moves, window, cx);
            }
        }
        crate::trace::stamp("rename ends");
        bring_along(cx);
        Ok(())
    }

    /// The links of the notes open here, after files went as `moves` says: from
    /// what each editor holds, one step of undo in each, written with the note.
    fn relink_open(&mut self, root: &Path, moves: &Moves, cx: &mut Context<Self>) {
        // The notes the tree and the list have, so nothing is read for a link.
        let known = || self.vault.iter().flat_map(|v| v.tree.notes()).chain(self.library.paths().cloned()).map(|p| vault::moved_path(&p, moves)).collect();
        let mut links: Option<Links> = None;
        let mut edits = Vec::new();
        for tab in self.tabs.iter().filter(|t| t.note.is_note() && t.path.starts_with(root)) {
            let text = tab.note.text(cx);
            if text.is_empty() {
                continue;
            }
            let links = links.get_or_insert_with(|| Links::knowing(root, moves, known()));
            let now = tab.path.clone();
            let changes = links.edits(&links.then(&now), &now, &text);
            if !changes.is_empty() {
                edits.push((tab.note.clone(), changes));
            }
        }
        for (note, changes) in edits {
            note.edit(changes, cx);
        }
    }

    // -- by another hand --------------------------------------------------------

    /// The vault shown is left: its names are kept for when it is shown again.
    pub(super) fn leave_names(&mut self, cx: &mut Context<Self>) {
        self.keep_names(cx);
        self.elsewhere = Elsewhere { asked: self.elsewhere.asked + 1, ..Elsewhere::default() };
        self.links_said(cx);
    }

    /// The vault's folder has another name.
    pub(super) fn names_stand_at(&mut self, root: &Path, cx: &mut Context<Self>) {
        let (names, root) = (self.elsewhere.names.clone(), root.to_path_buf());
        cx.background_spawn(async move { with_names(&names, &root, |n| n.stands_at(&root)) }).detach();
    }

    /// What Onyx itself renamed or moved.
    pub(super) fn names_moved(&mut self, moves: &Moves, cx: &mut Context<Self>) {
        let Some(root) = self.vault_root().map(Path::to_path_buf) else { return };
        let (names, moves) = (self.elsewhere.names.clone(), moves.to_vec());
        cx.background_spawn(async move { with_names(&names, &root, |n| n.moved(&moves)) }).detach();
    }

    /// The names as they are left on the disk for the next launch, as the window
    /// is left.
    pub(super) fn keep_names(&mut self, cx: &mut Context<Self>) {
        let names = self.elsewhere.names.clone();
        cx.background_spawn(async move { keep(&names) }).detach();
    }

    /// The same before this returns, as Onyx ends.
    pub(super) fn keep_names_now(&self) {
        keep(&self.elsewhere.names);
    }

    /// The watcher heard these change in the vault shown; none, as it comes to
    /// show: what was renamed since it was last left is looked at then.
    pub(super) fn names_heard(&mut self, root: &Path, changed: Vec<PathBuf>, cx: &mut Context<Self>) {
        if super::together::locked(root) {
            return;
        }
        let (names, here) = (self.elsewhere.names.clone(), root.to_path_buf());
        let heard = cx.background_spawn(async move {
            with_names(&names, &here, |n| {
                n.heard(&changed);
                (n.fresh(), n.waiting())
            })
        });
        let root = root.to_path_buf();
        cx.spawn(async move |this, cx| {
            let (fresh, waiting) = heard.await;
            let _ = this.update(cx, |s, cx| {
                if s.vault_root() != Some(root.as_path()) {
                    return;
                }
                if fresh {
                    s.look_at_links(PAUSE, cx);
                } else if !s.elsewhere.moves.is_empty() {
                    if waiting { s.look_at_links(AGAIN, cx) } else { s.links_said(cx) }
                }
            });
        })
        .detach();
    }

    /// The links to what was renamed elsewhere counted once nothing more was for
    /// `after`, and said where some lead nowhere.
    fn look_at_links(&mut self, after: Duration, cx: &mut Context<Self>) {
        self.elsewhere.asked += 1;
        let asked = self.elsewhere.asked;
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(after).await;
            let Ok(Some((root, names, held))) = this.update(cx, |s, cx| {
                let root = s.vault_root().map(Path::to_path_buf).filter(|_| s.elsewhere.asked == asked)?;
                let held: HashMap<PathBuf, String> = s.tabs.iter().filter(|t| t.note.is_note() && t.note.dirty(cx)).map(|t| (t.path.clone(), t.note.text(cx))).collect();
                Some((root, s.elsewhere.names.clone(), held))
            }) else {
                return;
            };
            let (moves, left) = cx
                .background_executor()
                .spawn(async move {
                    links::written();
                    let moves = with_names(&names, &root, |n| n.renamed());
                    let left = if moves.is_empty() { 0 } else { Links::after(&root, &moves).broken(&held) };
                    (moves, left)
                })
                .await;
            let _ = this.update(cx, |s, cx| {
                if s.elsewhere.asked != asked {
                    return;
                }
                if crate::trace::on() {
                    eprintln!("trace renamed elsewhere {moves:?}, {left} links left");
                }
                if left == 0 {
                    s.settle_names(moves, cx);
                    return s.links_said(cx);
                }
                let words = news(&moves, left);
                s.elsewhere.moves = moves;
                // One that hangs says the new count where it stands.
                match s.notice.as_mut().filter(|n| n.ask == Some(Ask::Links)) {
                    Some(n) => {
                        n.words = words;
                        s.last_notice = s.notice.clone();
                        cx.notify();
                    }
                    None => s.notice_of(Notice { ask: Some(Ask::Links), wait: !s.in_front, ..Notice::quiet(words, "icons/link.svg") }, cx),
                }
            });
        })
        .detach();
    }

    fn settle_names(&mut self, moves: Vec<(PathBuf, PathBuf)>, cx: &mut Context<Self>) {
        let Some(root) = self.vault_root().map(Path::to_path_buf) else { return };
        let names = self.elsewhere.names.clone();
        cx.background_spawn(async move { with_names(&names, &root, |n| n.settled(&moves)) }).detach();
    }

    /// Nothing is left to ask about the links: the notice goes.
    fn links_said(&mut self, cx: &mut Context<Self>) {
        self.elsewhere.moves.clear();
        self.asking.take_if(|n| n.ask == Some(Ask::Links));
        if self.notice.take_if(|n| n.ask == Some(Ask::Links)).is_some() {
            self.asked_again(cx);
            cx.notify();
        }
    }

    /// The notice went by itself: the links stay as they are, and are not asked
    /// about again.
    pub(super) fn links_let_be(&mut self, cx: &mut Context<Self>) {
        let moves = std::mem::take(&mut self.elsewhere.moves);
        self.settle_names(moves, cx);
    }

    /// Update Links.
    pub(super) fn update_links(&mut self, cx: &mut Context<Self>) {
        let moves = std::mem::take(&mut self.elsewhere.moves);
        self.links_said(cx);
        let Some(root) = self.vault_root().map(Path::to_path_buf).filter(|_| !moves.is_empty()) else { return };
        links::follow(&root, &moves, &self.open_after(&moves).0);
        self.relink_open(&root, &moves, cx);
        self.settle_names(moves, cx);
        bring_along(cx);
    }
}
