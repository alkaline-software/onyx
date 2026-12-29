//! A vault that several devices write, the person's own or other people's:
//! what is done as the system says a file was written, moved or put aside
//! elsewhere (`sys/cloud.rs`), and what is so of a vault shared by someone
//! else. How two texts are joined is `file_core::together`'s.
//!
//! - **A version iCloud put aside is joined into its file**, open or not: as
//!   it is heard, as a note is opened, and as a vault is, for what came while
//!   Onyx was not running. Another device's is left to that device for a
//!   moment, which knows best what it wrote.
//! - **A file renamed or moved elsewhere keeps its tab**, and so does a vault.
//! - **A vault shared by someone else** may be anywhere in iCloud Drive: it is
//!   chosen once and stands with the container's (`UiState::guests`). One that
//!   may only be read has its notes locked, and nothing of Onyx's own is
//!   written in it.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use futures::StreamExt as _;
use gpui::*;

use file_core::together::{self, Settled};
use onyx_core::vault;

use super::library::{self, vault_name};
use super::Shell;
use crate::i18n::{t, tf};
use crate::sys::cloud::{self, Heard, Hearing};
use crate::ui_state::UiState;

/// A version still on its way to this device, or a file in use: looked at
/// again after so long, and so often at most.
const AGAIN: Duration = Duration::from_secs(5);
const TRIES: usize = 6;

/// The vault shown, listened to, and what hears it.
#[derive(Default)]
pub(crate) struct Together {
    hearing: Option<(Hearing, Task<()>)>,
}

thread_local! {
    /// The files being joined, or waiting for another device to.
    static AT: RefCell<HashSet<PathBuf>> = RefCell::default();
    /// When each note was last joined.
    static SAID: RefCell<HashMap<PathBuf, std::time::Instant>> = RefCell::default();
    /// Whether each vault asked about may only be read.
    static LOCKED: RefCell<HashMap<PathBuf, bool>> = RefCell::default();
}

/// What iCloud put aside of these files joined into them, off the window's
/// thread, and said where a file was written for it.
pub(crate) fn settle(files: Vec<PathBuf>, cx: &mut App) {
    for file in files {
        if !AT.with_borrow_mut(|at| at.insert(file.clone())) {
            continue;
        }
        cx.spawn(async move |cx| {
            let (mut waited, mut tries) = (false, 0);
            let done = loop {
                let at = file.clone();
                let done = cx.background_executor().spawn(async move { together::settle(&at, &*cloud::here(), waited) }).await;
                match done {
                    Settled::Wait => {
                        cx.background_executor().timer(together::PATIENCE).await;
                        waited = true;
                    }
                    Settled::Later if tries < TRIES => {
                        tries += 1;
                        let at = file.clone();
                        cx.background_executor().spawn(async move { cloud::bring_aside(&at) }).await;
                        cx.background_executor().timer(AGAIN).await;
                    }
                    done => break done,
                }
            };
            AT.with_borrow_mut(|at| at.remove(&file));
            if crate::trace::on() && done != Settled::Nothing {
                eprintln!("trace settled {} {done:?}", file.display());
            }
            let name = if vault::is_note(&file) { vault::title(&file) } else { vault_name(&file) };
            let words = match &done {
                Settled::Joined { wrote: true } if vault::is_note(&file) => tf("{name} was written on two devices at once; both are in it.", &[("name", &name)]),
                Settled::Beside(others) => {
                    let other = others.first().map(|o| vault_name(o)).unwrap_or_default();
                    tf("{name} was changed on two devices at once; the other is beside it as {other}.", &[("name", &name), ("other", &other)])
                }
                _ => return,
            };
            if matches!(done, Settled::Joined { .. }) && !says_joined(&file) {
                return;
            }
            cx.update(|cx| {
                if let Some(shell) = cx.try_global::<crate::MainShell>().and_then(|m| m.0.upgrade()) {
                    shell.update(cx, |s, cx| {
                        let here = matches!(done, Settled::Joined { .. }) && s.shown.as_ref() == Some(&file);
                        s.say_quietly(if here { t("Written on two devices; both are here.").to_string() } else { words }, "icons/git-merge.svg", cx)
                    });
                }
            });
        })
        .detach();
    }
}

/// Whether to say that a note was joined with what came from elsewhere: once,
/// and again when none has come to it for a while. Two people writing in one
/// note join it every few seconds.
pub(crate) fn says_joined(note: &Path) -> bool {
    const QUIET: Duration = Duration::from_secs(600);
    let now = std::time::Instant::now();
    SAID.with_borrow_mut(|s| s.insert(note.to_path_buf(), now)).is_none_or(|at| now.duration_since(at) > QUIET)
}

/// Whether a vault may only be read: its folder takes nothing new, or whoever
/// shared it lets this person look at it alone. Asked of the system once, and
/// again when it says the sharing is another (`forget`).
pub(crate) fn locked(root: &Path) -> bool {
    if let Some(is) = LOCKED.with_borrow(|l| l.get(root).copied()) {
        return is;
    }
    let is = root.is_dir() && (!vault::takes_changes(root) || cloud::shared(root).is_some_and(|s| s.read_only));
    LOCKED.with_borrow_mut(|l| l.insert(root.to_path_buf(), is));
    is
}

/// What is known of the vaults' sharing asked anew.
pub(crate) fn forget() {
    LOCKED.with_borrow_mut(HashMap::clear);
}

/// Whether a folder chosen is a vault someone else shared, which stands by
/// itself wherever it is: with Onyx's own folder in it, or notes at its top
/// and no vault of Onyx's among its folders.
pub(crate) fn is_guest(chosen: &Path) -> bool {
    cloud::shared(chosen).is_some_and(|s| !s.mine) && (vault::own(chosen).is_dir() || !vault::vaults_in(chosen).iter().any(|v| vault::own(v).is_dir()) && vault::has_notes(chosen))
}

impl Shell {
    /// The vault shown listened to, and looked through once for what was put
    /// aside while nobody was.
    pub(super) fn hear_vault(&mut self, root: &Path, cx: &mut Context<Self>) {
        let (tx, mut rx) = futures::channel::mpsc::unbounded::<Heard>();
        let hearing = Hearing::of(root, move |h| {
            let _ = tx.unbounded_send(h);
        });
        let task = cx.spawn(async move |this, cx| {
            while let Some(first) = rx.next().await {
                // A folder moved says so of each file in it.
                cx.background_executor().timer(super::WATCH_GATHER).await;
                let mut heard = vec![first];
                while let Ok(h) = rx.try_recv() {
                    if !heard.contains(&h) {
                        heard.push(h);
                    }
                }
                if this.update(cx, |s, cx| s.heard(heard, cx)).is_err() {
                    break;
                }
            }
        });
        self.together.hearing = Some((hearing, task));
        let at = root.to_path_buf();
        let found = cx.background_executor().spawn(async move { cloud::all_aside(&at) });
        cx.spawn(async move |_, cx| {
            let found = found.await;
            cx.update(|cx| settle(found, cx));
        })
        .detach();
        if locked(root) {
            self.say_quietly(tf("{name} is read only: its owner lets you read it.", &[("name", &vault_name(root))]), "icons/lock.svg", cx);
        }
    }

    /// Nobody listens while an iPhone's app is away (`Hearing::listen`).
    pub(super) fn keep_hearing(&mut self, on: bool) {
        if let Some((hearing, _)) = &self.together.hearing {
            hearing.listen(on);
        }
    }

    fn heard(&mut self, heard: Vec<Heard>, cx: &mut Context<Self>) {
        if crate::trace::on() {
            eprintln!("trace heard {heard:?}");
        }
        let (mut changed, mut aside, mut moves, mut sharing) = (Vec::new(), Vec::new(), Vec::new(), false);
        for h in heard {
            match h {
                Heard::Changed(path) => changed.push(path),
                Heard::Aside(path) => aside.push(path),
                Heard::Moved(from, to) => {
                    // Its own moves come back too: what is where it says is followed already.
                    if to.exists() && !from.exists() {
                        moves.push((from.clone(), to.clone()));
                    }
                    changed.extend([from, to]);
                }
                Heard::Went(_) => changed.extend(self.vault_root().map(Path::to_path_buf)),
                Heard::Sharing => sharing = true,
            }
        }
        settle(aside, cx);
        if sharing {
            self.sharing_changed(cx);
        }
        let open = self.tabs.iter().any(|t| moves.iter().any(|(from, _)| t.path.starts_with(from)));
        if open {
            self.follow_elsewhere(moves, cx);
        }
        // A Mac's own watcher hears every write; an iPhone's hears those that
        // change a folder.
        if cfg!(target_os = "ios") && !changed.is_empty() {
            self.disk_changed(&changed, cx);
        }
    }

    fn sharing_changed(&mut self, cx: &mut Context<Self>) {
        let was = self.vault_root().is_some_and(locked);
        forget();
        let Some(root) = self.vault_root().map(Path::to_path_buf) else { return };
        if locked(&root) != was {
            let reading = self.reads() || !was;
            for tab in &self.tabs {
                tab.note.set_reading(reading, cx);
            }
            if !was {
                self.say_quietly(tf("{name} is read only: its owner lets you read it.", &[("name", &vault_name(&root))]), "icons/lock.svg", cx);
            }
            cx.notify();
        }
    }

    /// Files renamed or moved by another device or program: what knows them by
    /// their paths follows, as after a move made here.
    pub(super) fn follow_elsewhere(&mut self, moves: Vec<(PathBuf, PathBuf)>, cx: &mut Context<Self>) {
        let this = cx.entity().downgrade();
        let Some(handle) = cx.try_global::<crate::MainShell>().map(|m| m.1) else { return };
        cx.defer(move |cx| {
            let _ = handle.update(cx, |_, window, cx| {
                let _ = this.update(cx, |s, cx| s.follow_moves(&moves, window, cx));
            });
        });
    }

    /// A note open here is not where it was. One moved in the vault keeps its
    /// tab there; one deleted elsewhere is closed, but with words in it that
    /// are not written it stays, and is made anew with them.
    pub(super) fn note_went(&mut self, path: &Path, cx: &mut Context<Self>) {
        let Some(note) = self.note_at(path) else { return };
        let root = self.vault_root().map(Path::to_path_buf);
        if let Some(to) = note.went_to(cx).zip(root.as_ref()).map(|(to, r)| cloud::as_told(r, to)).filter(|to| vault::is_note(to) && root.as_ref().is_some_and(|r| to.starts_with(r))) {
            return self.follow_elsewhere(vec![(path.to_path_buf(), to)], cx);
        }
        if note.dirty(cx) && note.write(cx).is_ok() && path.is_file() {
            self.reread_tree(cx);
            return;
        }
        self.drop_tab(path, cx);
    }

    /// The vault shown is not where it was, but its folder is still known: at
    /// its new place, where that is one a vault may have. False where it is gone.
    pub(super) fn vault_moved(&mut self, window: Option<&mut Window>, cx: &mut Context<Self>) -> bool {
        let Some((old, held)) = self.vault.as_ref().and_then(|v| Some((v.root.clone(), v.held.as_ref()?))) else { return false };
        let ui = UiState::load();
        let guest = ui.guests.contains(&old);
        let Some(new) = file_core::follow::where_now(held).map(|to| cloud::as_told(&old, to)).filter(|to| to.is_dir() && (guest || to.parent() == old.parent())).filter(|to| !to.components().any(|c| c.as_os_str().to_string_lossy().starts_with(".Trash"))) else { return false };
        if new == old {
            return false;
        }
        match window {
            Some(window) => self.vault_is_at(&old, new, window, cx),
            None => {
                let this = cx.entity().downgrade();
                let Some(handle) = cx.try_global::<crate::MainShell>().map(|m| m.1) else { return false };
                cx.defer(move |cx| {
                    let _ = handle.update(cx, |_, window, cx| {
                        let _ = this.update(cx, |s, cx| {
                            if s.vault_root() == Some(old.as_path()) {
                                s.vault_is_at(&old, new, window, cx);
                            }
                        });
                    });
                });
            }
        }
        true
    }

    /// A vault someone shared, chosen by its own folder: with the container's
    /// vaults from now on, and shown.
    pub(super) fn take_guest(&mut self, root: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        crate::sys::keep_guest(&root);
        let mut ui = UiState::load();
        if !ui.guests.contains(&root) {
            ui.guests.push(root.clone());
            ui.save_later();
        }
        library::forget_vaults();
        self.menus.close(cx);
        self.switch_vault(root, window, cx);
    }

    /// It is with them no more; its folder is as it was.
    pub(super) fn let_guest_go(&mut self, root: &Path, window: &mut Window, cx: &mut Context<Self>) {
        if self.vault_root() == Some(root) {
            self.close_vault(window, cx);
        }
        crate::menubar::vault_going(root, true, cx);
        library::forget_vault(root);
        cx.notify();
    }
}

/// Between a pane and the system: a note's reading and writing
/// (`note/shared/host.rs`).
pub(crate) fn here() -> Arc<dyn together::Cloud + Send + Sync> {
    cloud::here()
}
