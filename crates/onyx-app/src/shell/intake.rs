//! Files and where they belong (`onyx_core::intake`, `uses`), as the
//! window has it:
//!
//! - **Where an asset is used**: Show in Note in its menu goes to the one
//!   place, or lists them in a menu of its own, or says there is none.
//! - **Files dropped or pasted on the sidebar** come into the vault: notes
//!   and plain text among the notes, in the folder they are let go on, any
//!   other file with the assets. The sidebar says which goes where while
//!   they are over it.
//! - **Files put in a vault's folder by something else** go to the same
//!   places by themselves, in the vault open and in every other of the
//!   container's: as they come, and as Onyx starts for what came while it
//!   was not running. One still being written is waited for.
//!
//! - **The assets stand in the folders of their categories**
//!   (`onyx_core::shelves`), as the list shows them, in every vault: looked
//!   over as Onyx starts and as files or the notes' links change (`arrange`).
//!
//! A folder Onyx has kept nothing in is the person's as it is, and its
//! files are asked about once before any is moved (`may_tidy`): a container
//! may be a Documents folder, each folder in it a vault by name alone.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use futures::StreamExt as _;
use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_component::{h_flex, v_flex, Icon, Sizable as _};

use onyx_core::intake::{self, Done};
use onyx_core::shelves;
use onyx_core::uses::{uses, Linked, Use, Uses};
use onyx_core::vault;

use super::library::{vault_name, vaults_here, SideView};
use super::{tree_row_h, Notice, Shell, TreeDrag, WATCH_GATHER};
use crate::i18n::{count, t, tf};
use crate::menu::Entry;
use crate::ui_state::UiState;

/// A file has to stand unchanged this long before it is moved.
const SETTLE: Duration = Duration::from_millis(1200);
/// With Emaki's panel beside the notes, a file written this lately may be
/// its agent's, still at work on it.
const AT_WORK: Duration = Duration::from_secs(60);
/// A file that came from another device is left for that long to it, or to a
/// computer before an iPhone: two that move one file at once may put it in two
/// places.
const THEIRS: Duration = Duration::from_secs(if cfg!(target_os = "ios") { 120 } else { 60 });
/// What was moved is said once this long has passed with nothing more.
const NEWS_GATHER: Duration = Duration::from_millis(700);
/// How often a file still changing is looked at again before the next
/// change of the folder is waited for.
const TRIES: u64 = 12;
/// The assets are looked over once nothing changed for this long: a link cut
/// from one note and pasted in another is in neither for a moment.
const ARRANGE_AFTER: Duration = Duration::from_millis(2500);

/// A vault whose assets are kept in their folders.
#[derive(Default)]
struct Arranged {
    /// What its notes link to, for whoever looks next.
    linked: Arc<Mutex<Linked>>,
    /// How many times a change asked for a look, and whether one is on.
    asked: u64,
    on: bool,
}

#[derive(Default)]
pub(crate) struct Intake {
    /// The vaults being looked through, and those changed meanwhile.
    looking: HashSet<PathBuf>,
    again: HashSet<PathBuf>,
    /// Files that could not be moved, said once and left alone.
    failed: HashSet<PathBuf>,
    /// The vaults' assets, kept in their folders (`arrange`).
    arranged: HashMap<PathBuf, Arranged>,
    /// What was moved and not said yet.
    news: News,
    /// The container watched for its vaults not open.
    container: Option<(PathBuf, Option<vault::Watcher>)>,
    /// Files loose in the vault open, where they are not moved unasked.
    pub loose: usize,
    /// Files held over the sidebar.
    over: Option<Over>,
    /// The places Show in Note lists, as its menu has them.
    places: Vec<Use>,
}

/// Each with the vault it is in.
#[derive(Default)]
struct News {
    files: Vec<(PathBuf, PathBuf)>,
    notes: Vec<(PathBuf, PathBuf)>,
    at: Option<Instant>,
}

/// What is held over the sidebar: how many of each, and the folder the
/// notes would go in.
#[derive(Clone, PartialEq)]
struct Over {
    notes: usize,
    folders: usize,
    files: usize,
    into: PathBuf,
}

fn file_name(path: &Path) -> String {
    vault::shown_name(path).unwrap_or_default()
}

/// Whether a path that changed could be a loose file or a folder of them.
fn may_be_loose(root: &Path, path: &Path) -> bool {
    let Ok(rest) = path.strip_prefix(root) else { return false };
    !rest.as_os_str().is_empty() && !rest.components().any(|c| c.as_os_str().to_string_lossy().starts_with('.')) && !vault::is_note(path) && path.exists()
}

/// Whether a vault's loose files are moved unasked: yes where the person
/// said so, or Onyx keeps something there already, or it was seen with
/// none loose; no where they said to leave them; and not known, so to be
/// asked, for any other, and for a vault of Obsidian's too, which finds no
/// file in a dotted folder.
fn may_tidy(root: &Path, ui: &UiState) -> Option<bool> {
    let has = |list: &[PathBuf]| list.iter().any(|p| p == root);
    if has(&ui.files_left) {
        return Some(false);
    }
    if has(&ui.files_kept) {
        return Some(true);
    }
    if root.join(".obsidian").is_dir() {
        return None;
    }
    (vault::own(root).is_dir() || has(&ui.files_seen)).then_some(true)
}

impl Shell {
    // -- where an asset is used -----------------------------------------------

    /// The line of an asset's menu that says where it is used, before that
    /// is known: the notes are read off the window's thread, and the line
    /// is said anew when they have been (`Menus::retell`), most often while
    /// the menu is still coming.
    pub(super) fn uses_entry(&mut self, file: &Path, cx: &mut Context<Self>) -> Entry {
        let pending = Entry::Quiet { id: "uses".into(), icon: "icons/file-text.svg", label: t("Show in Note").into() };
        self.intake.places.clear();
        let Some(root) = self.vault_root().map(Path::to_path_buf) else { return pending };
        // What is typed and not written yet is the note too.
        let held: HashMap<PathBuf, String> = self.tabs.iter().filter(|t| t.note.is_note() && t.note.dirty(cx)).map(|t| (t.path.clone(), t.note.text(cx))).collect();
        let file = file.to_path_buf();
        let looked = cx.background_spawn({
            let (root, file) = (root.clone(), file.clone());
            async move { uses(&root, &file, &held) }
        });
        cx.spawn(async move |this, cx| {
            let found = looked.await;
            let _ = this.update(cx, |s, cx| {
                if s.pressed.as_ref() == Some(&file) && s.vault_root() == Some(root.as_path()) {
                    let entry = Self::uses_said(&root, &found);
                    s.intake.places = found.places;
                    s.menus.retell("asset", entry);
                    cx.notify();
                }
            });
        })
        .detach();
        pending
    }

    fn uses_said(root: &Path, found: &Uses) -> Entry {
        let icon = "icons/file-text.svg";
        match found.places.as_slice() {
            [] => Entry::Quiet { id: "uses".into(), icon, label: if found.unread > 0 { t("Not found in the notes on this device").into() } else { t("Not used in any note").into() } },
            [_] => Entry::choice("uses", icon, t("Show in Note")),
            places => {
                // Two notes of one name are told apart by their folders.
                let notes: HashSet<&Path> = places.iter().map(|u| u.note.as_path()).collect();
                let items = places
                    .iter()
                    .enumerate()
                    .map(|(i, u)| {
                        let title = vault::title(&u.note);
                        let twin = notes.iter().any(|n| *n != u.note && vault::title(n) == title);
                        let folder = u.note.parent().filter(|p| twin && *p != root).map(vault_name);
                        Entry::At { id: format!("use-{i}").into(), label: folder.map_or(title.clone(), |f| format!("{f}/{title}")).into(), place: tf("Line {n}", &[("n", &u.line)]).into() }
                    })
                    .collect();
                Entry::More { id: "uses".into(), icon, label: t("Show in Note").into(), items }
            }
        }
    }

    /// A choice of Show in Note: its note opened, scrolled to the place and
    /// the place selected.
    pub(super) fn show_use(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        let ix = id.strip_prefix("use-").and_then(|n| n.parse::<usize>().ok()).unwrap_or(0);
        let Some(to) = self.intake.places.get(ix).cloned() else { return };
        self.open_note(to.note.clone(), window, cx);
        self.page_forward(window, cx);
        if let Some(note) = self.note_at(&to.note) {
            note.show_place(to.at, window, cx);
        }
    }

    /// An asset put in the note showing, at its caret, as a drop puts it
    /// where it falls: the way where there is no drag, on an iPhone.
    pub(super) fn insert_asset(&mut self, file: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let Some(note) = self.shown_to_write(cx) else { return };
        self.page_forward(window, cx);
        note.put_asset(file, cx);
    }

    /// The note showing, while it takes changes.
    pub(super) fn shown_to_write(&self, cx: &App) -> Option<crate::note::Note> {
        self.shown_file().filter(|n| n.is_note() && !n.locked(cx))
    }

    // -- files loose in a vault -------------------------------------------------

    /// Every vault of the container looked through, as Onyx starts and as
    /// another container is chosen, and on an iPhone and an iPad each time
    /// it comes back in front: what was put there while nothing watched.
    pub(crate) fn look_all(&mut self, cx: &mut Context<Self>) {
        for root in vaults_here(self.container().as_deref()) {
            self.look_loose(root.clone(), cx);
            self.arrange(root, cx);
        }
    }

    /// The container watched for its vaults that are not open, which their
    /// own window does not watch. Asked as each frame is built; it does
    /// something only when the container is another.
    pub(super) fn watch_container(&mut self, cx: &mut Context<Self>) {
        let now = self.container();
        if self.intake.container.as_ref().map(|c| &c.0) == now.as_ref() {
            return;
        }
        self.intake.container = None;
        let Some(dir) = now else { return };
        self.look_all(cx);
        // An iPhone's watcher holds every folder open to hear it, and its
        // vaults are looked through as Onyx comes in front instead.
        if cfg!(target_os = "ios") {
            self.intake.container = Some((dir, None));
            return;
        }
        // Each vault, what changed in it, and whether that may be loose.
        let (tx, mut rx) = futures::channel::mpsc::unbounded::<(PathBuf, PathBuf, bool)>();
        let top = dir.clone();
        let watcher = vault::watch(&dir, move |paths| {
            for path in paths {
                let Some(name) = path.strip_prefix(&top).ok().and_then(|r| r.components().next()) else { continue };
                // A container being put together (`onyx_core::obsidian`).
                if name.as_os_str().to_string_lossy().starts_with('.') {
                    continue;
                }
                let root = top.join(name);
                let loose = may_be_loose(&root, &path);
                let _ = tx.unbounded_send((root, path, loose));
            }
        })
        .ok();
        self.intake.container = Some((dir, watcher));
        cx.spawn(async move |this, cx| {
            while let Some(first) = rx.next().await {
                cx.background_executor().timer(WATCH_GATHER).await;
                let mut roots = HashMap::from([(first.0, (vec![first.1], first.2))]);
                while let Ok((root, path, loose)) = rx.try_recv() {
                    let of = roots.entry(root).or_default();
                    of.0.push(path);
                    of.1 |= loose;
                }
                let gone = this.update(cx, |s, cx| {
                    for (root, (paths, loose)) in roots {
                        // The one open says so itself (`disk_changed`).
                        if s.vault_root() == Some(root.as_path()) {
                            continue;
                        }
                        s.stirred(&root, paths, cx);
                        if loose {
                            s.look_loose(root, cx);
                        }
                    }
                });
                if gone.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    /// Whether a change on the disk may have put a loose file in the vault.
    pub(super) fn loose_came(root: &Path, paths: &[PathBuf]) -> bool {
        paths.iter().any(|p| may_be_loose(root, p))
    }

    /// A vault looked through for loose files, and each put in its place
    /// once it has stood unchanged a moment.
    pub(crate) fn look_loose(&mut self, root: PathBuf, cx: &mut Context<Self>) {
        // Nothing is put in its place where nothing may be written.
        if super::together::locked(&root) {
            if self.vault_root() == Some(root.as_path()) {
                self.intake.loose = 0;
            }
            return;
        }
        if !self.intake.looking.insert(root.clone()) {
            self.intake.again.insert(root);
            return;
        }
        cx.spawn(async move |this, cx| {
            let mut tries = 0;
            // The ones that came from another device, which may be about to put
            // them in their place itself: seen first with nothing left to send.
            let mut theirs: HashMap<PathBuf, bool> = HashMap::new();
            loop {
                let here = root.clone();
                let found = cx.background_executor().spawn(async move { intake::loose(&here) }).await;
                let Ok(Some(found)) = this.update(cx, |s, cx| s.loose_found(&root, found, cx)) else { break };
                let mut seen = theirs;
                let (stamps, seen) = cx
                    .background_executor()
                    .spawn(async move {
                        for p in &found {
                            if !seen.contains_key(p) {
                                seen.insert(p.clone(), crate::sys::cloud::sent(p));
                            }
                        }
                        (found.into_iter().map(|p| (intake::stamp(&p), p)).collect::<Vec<_>>(), seen)
                    })
                    .await;
                theirs = seen;
                let left: HashSet<PathBuf> = theirs.iter().filter(|(_, sent)| **sent).map(|(p, _)| p.clone()).collect();
                cx.background_executor().timer(SETTLE).await;
                let Ok(at_work) = this.update(cx, |s, _| s.emaki_on && s.vault_root() == Some(root.as_path())) else { return };
                let (ready, rest): (Vec<PathBuf>, Vec<PathBuf>) = cx
                    .background_executor()
                    .spawn(async move {
                        let (a, b): (Vec<_>, Vec<_>) = stamps.into_iter().partition(|(before, p)| {
                            let now = intake::stamp(p);
                            let fresh = now.is_some_and(|(_, at)| SystemTime::now().duration_since(at).is_ok_and(|d| d < AT_WORK));
                            // A text's words have to be here to be read.
                            let here = !intake::is_text(p) || vault::at_hand(p);
                            if !here {
                                crate::sys::bring(p);
                            }
                            now.is_some() && now == *before && here && !(at_work && fresh) && !(left.contains(p) && intake::here_since(p) < THEIRS)
                        });
                        (a.into_iter().map(|x| x.1).collect(), b.into_iter().map(|x| x.1).filter(|p| p.exists()).collect())
                    })
                    .await;
                if !ready.is_empty() && !Self::put_in_place(&this, &root, ready, cx).await {
                    return;
                }
                let Ok(again) = this.update(cx, |s, _| s.intake.again.remove(&root)) else { return };
                if rest.is_empty() && !again {
                    break;
                }
                if !rest.is_empty() {
                    tries += 1;
                    if tries > TRIES {
                        break;
                    }
                    cx.background_executor().timer(Duration::from_secs(2 * tries)).await;
                }
            }
            let _ = this.update(cx, |s, cx| {
                s.intake.looking.remove(&root);
                if s.intake.again.remove(&root) {
                    s.look_loose(root, cx);
                }
            });
        })
        .detach();
    }

    /// What was found loose, less what could not be moved before: to be
    /// moved, or none where there is nothing to move or it is not to be
    /// moved unasked, which the vault open asks.
    fn loose_found(&mut self, root: &Path, found: Vec<PathBuf>, cx: &mut Context<Self>) -> Option<Vec<PathBuf>> {
        let found: Vec<PathBuf> = found.into_iter().filter(|p| !self.intake.failed.contains(p)).collect();
        let open = self.vault_root() == Some(root);
        let mut ui = UiState::load();
        let may = may_tidy(root, &ui);
        if open {
            self.intake.loose = if may == Some(true) { 0 } else { found.len() };
        }
        if found.is_empty() {
            // Seen with nothing loose: what comes from now on is new.
            if may.is_none() && open && !root.join(".obsidian").is_dir() {
                ui.files_seen.push(root.to_path_buf());
                ui.save_later();
            }
            return None;
        }
        match may {
            Some(true) => Some(found),
            Some(false) => None,
            None => {
                if open {
                    self.ask_loose(root, found.len(), cx);
                }
                None
            }
        }
    }

    /// Loose files moved, and the links to them in every note: in the vault
    /// open through its editors, what they hold among it. False when the
    /// window is gone.
    async fn put_in_place(this: &WeakEntity<Self>, root: &Path, files: Vec<PathBuf>, cx: &mut AsyncApp) -> bool {
        let Ok(open) = this.update(cx, |s, _| (s.vault_root() == Some(root)).then(|| s.tabs.iter().filter(|t| t.note.is_note()).map(|t| t.path.clone()).collect::<Vec<_>>())) else { return false };
        let here = root.to_path_buf();
        let done = match open {
            None => cx.background_executor().spawn(async move { intake::tidy_closed(&here, &files) }).await,
            Some(open) => {
                let (plan, notes) = cx
                    .background_executor()
                    .spawn(async move {
                        let plan = intake::tidy_plan(&here, &files);
                        let notes = intake::relinked(&here, &plan.moves, &open);
                        (plan, notes)
                    })
                    .await;
                let window = cx.update(|cx| cx.try_global::<crate::MainShell>().map(|m| m.1));
                let moved = window.and_then(|w| {
                    let plan = plan.clone();
                    w.update(cx, |_, window, cx| this.update(cx, |s, cx| s.tidy_open(root, plan, window, cx)).ok().flatten()).ok().flatten()
                });
                cx.background_executor()
                    .spawn(async move {
                        // Another vault shown meanwhile: the files alone.
                        let done = moved.unwrap_or_else(|| intake::tidy(plan));
                        intake::write_relinked(&notes);
                        done
                    })
                    .await
            }
        };
        this.update(cx, |s, cx| s.took(root, done, cx)).is_ok()
    }

    /// The moves planned made in the vault open: each open note's links
    /// changed through its editor, from what it holds, and everything that
    /// knew a file by its path following. None where another vault shows.
    fn tidy_open(&mut self, root: &Path, plan: Done, window: &mut Window, cx: &mut Context<Self>) -> Option<Done> {
        if self.vault_root() != Some(root) {
            return None;
        }
        let edits: Vec<(usize, Vec<(std::ops::Range<usize>, String)>)> = self
            .tabs
            .iter()
            .enumerate()
            .filter(|(_, t)| t.note.is_note())
            .map(|(i, t)| (i, intake::relink_open(root, &t.path, &t.note.text(cx), &plan.moves)))
            .filter(|(_, e)| !e.is_empty())
            .collect();
        let done = intake::tidy(plan);
        for (i, e) in edits {
            self.tabs[i].note.edit(e, cx);
        }
        self.names_moved(&done.moves, cx);
        self.follow_moves(&done.moves, window, cx);
        self.reread_assets(cx);
        Some(done)
    }

    // -- the assets in their folders --------------------------------------------

    /// A vault's assets looked over, and each that is not in the folder of its
    /// category moved there, its links with it (`onyx_core::shelves`): the
    /// folders are Onyx's, made and named by it, so the list and the file
    /// manager show one thing. Once nothing has changed for a moment. An
    /// iPhone and an iPad leave it to the computers the vault is on.
    pub(crate) fn arrange(&mut self, root: PathBuf, cx: &mut Context<Self>) {
        if cfg!(target_os = "ios") || super::together::locked(&root) {
            return;
        }
        let of = self.intake.arranged.entry(root.clone()).or_default();
        of.linked.lock().unwrap_or_else(|e| e.into_inner()).shared = crate::sys::cloud::keeps_versions(&root);
        of.asked += 1;
        if std::mem::replace(&mut of.on, true) {
            return;
        }
        let linked = of.linked.clone();
        cx.spawn(async move |this, cx| {
            let mut tries = 0;
            loop {
                // Until it has been still.
                let asked = |cx: &mut AsyncApp| this.update(cx, |s, _| s.intake.arranged.get(&root).map_or(0, |a| a.asked));
                let Ok(mut seen) = asked(cx) else { return };
                loop {
                    cx.background_executor().timer(ARRANGE_AFTER).await;
                    let Ok(now) = asked(cx) else { return };
                    if std::mem::replace(&mut seen, now) == now {
                        break;
                    }
                    tries = 0;
                }
                crate::trace::stamp("assets looked over");
                let Some(soon) = Self::put_on_shelves(&this, &root, linked.clone(), cx).await else { return };
                crate::trace::stamp("assets in their places");
                let Ok(now) = asked(cx) else { return };
                if now == seen {
                    tries += 1;
                    if !soon || tries > TRIES {
                        break;
                    }
                }
            }
            let waiting = linked.lock().unwrap_or_else(|e| e.into_inner()).passed;
            let _ = this.update(cx, |s, cx| {
                if let Some(of) = s.intake.arranged.get_mut(&root) {
                    of.on = false;
                }
                // One that nothing uses so far, on a vault other devices write too.
                if waiting {
                    cx.spawn(async move |this, cx| {
                        cx.background_executor().timer(shelves::PATIENT).await;
                        let _ = this.update(cx, |s, cx| s.arrange(root, cx));
                    })
                    .detach();
                }
            });
        })
        .detach();
    }

    /// What changed on the disk in a vault, by Onyx or by another app: the
    /// assets are looked over where it can put one out of its place, and
    /// nothing else is done for it (`shelves::stirred`).
    pub(super) fn stirred(&mut self, root: &Path, changed: Vec<PathBuf>, cx: &mut Context<Self>) {
        if cfg!(target_os = "ios") {
            return;
        }
        let root = root.to_path_buf();
        let linked = self.intake.arranged.entry(root.clone()).or_default().linked.clone();
        let here = root.clone();
        let looked = cx.background_spawn(async move { shelves::stirred(&here, &changed, &mut linked.lock().unwrap_or_else(|e| e.into_inner())) });
        cx.spawn(async move |this, cx| {
            if looked.await {
                let _ = this.update(cx, |s, cx| s.arrange(root, cx));
            }
        })
        .detach();
    }

    /// Move All to Trash, from Unused's menu in the vault open: what stands
    /// there and nothing uses as it is asked (`shelves::unused`), out of the
    /// vault as one thing done, so one ⌘Z puts all of it back.
    pub(super) fn trash_unused(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(root) = self.vault_root().map(Path::to_path_buf) else { return };
        crate::menubar::write_all(cx);
        let held: HashMap<PathBuf, String> = self.tabs.iter().filter(|t| t.note.is_note() && t.note.dirty(cx)).map(|t| (t.path.clone(), t.note.text(cx))).collect();
        let linked = self.intake.arranged.entry(root.clone()).or_default().linked.clone();
        let here = root.clone();
        let found = cx.background_spawn(async move { shelves::unused(&here, &held, &mut linked.lock().unwrap_or_else(|e| e.into_inner())) });
        cx.spawn_in(window, async move |this, cx| {
            let found = found.await;
            let _ = this.update_in(cx, |s, window, cx| {
                if s.vault_root() != Some(root.as_path()) {
                    return;
                }
                match found {
                    Some(files) => s.remove(files, window, cx),
                    None => s.say(t("Some notes are still in iCloud, so Onyx cannot tell which files are unused.").to_string(), cx),
                }
            });
        })
        .detach();
    }

    /// The moves found and made, in the vault open through its editors
    /// (`tidy_open`). Whether to look again soon; none once the window is gone.
    async fn put_on_shelves(this: &WeakEntity<Self>, root: &Path, linked: Arc<Mutex<Linked>>, cx: &mut AsyncApp) -> Option<bool> {
        let here = root.to_path_buf();
        let (open, skip) = this
            .update(cx, |s, cx| {
                let open = (s.vault_root() == Some(root)).then(|| {
                    // What the menu bar note holds unwritten is written first.
                    crate::menubar::write_all(cx);
                    let notes = || s.tabs.iter().filter(|t| t.note.is_note());
                    let held: HashMap<PathBuf, String> = notes().filter(|t| t.note.dirty(cx)).map(|t| (t.path.clone(), t.note.text(cx))).collect();
                    (notes().map(|t| t.path.clone()).collect::<Vec<_>>(), held)
                });
                (open, s.intake.failed.clone())
            })
            .ok()?;
        let Some((open, held)) = open else {
            let found = cx.background_executor().spawn(async move { shelves::arrange_closed(&here, &mut linked.lock().unwrap_or_else(|e| e.into_inner()), &skip, shelves::STILL) }).await;
            let (done, soon) = found.unwrap_or_default();
            return this.update(cx, |s, cx| s.shelved(root, done, cx)).ok().map(|_| soon);
        };
        let found = cx
            .background_executor()
            .spawn(async move {
                let plan = shelves::plan(&here, &held, &mut linked.lock().unwrap_or_else(|e| e.into_inner()), &skip, shelves::STILL)?;
                let notes = intake::relinked(&here, &plan.done.moves, &open);
                Some((plan, notes))
            })
            .await;
        let Some((plan, notes)) = found else { return Some(false) };
        let mut moved = None;
        if !plan.done.moves.is_empty() {
            let window = cx.update(|cx| cx.try_global::<crate::MainShell>().map(|m| m.1));
            moved = window.and_then(|w| {
                let done = plan.done.clone();
                w.update(cx, |_, window, cx| this.update(cx, |s, cx| s.tidy_open(root, done, window, cx)).ok().flatten()).ok().flatten()
            });
        }
        let here = root.to_path_buf();
        let (done, empty) = cx
            .background_executor()
            .spawn(async move {
                // Another vault shown meanwhile: the files alone.
                let done = moved.unwrap_or_else(|| intake::tidy(plan.done));
                intake::write_relinked(&notes);
                let empty = shelves::prune(&here, &done.moves, shelves::EMPTY_STILL);
                (done, empty)
            })
            .await;
        this.update(cx, |s, cx| s.shelved(root, done, cx)).ok().map(|_| plan.soon || empty)
    }

    /// What was moved among the assets is not said: they are where the list
    /// has them. What could not be is, once.
    fn shelved(&mut self, root: &Path, done: Done, cx: &mut Context<Self>) {
        for (from, why) in &done.failed {
            if self.intake.failed.insert(from.clone()) {
                self.say(tf("{name} could not be moved: {why}", &[("name", &file_name(from)), ("why", why)]), cx);
            }
        }
        if done.moves.is_empty() {
            return;
        }
        crate::menubar::files_changed(cx);
        // The tabs kept of a vault that is not open follow too.
        if self.vault_root() != Some(root) {
            let mut ui = UiState::load();
            ui.follow(&done.moves);
            ui.save_later();
        }
    }

    /// What was moved, gathered to be said once (`say_news`).
    fn took(&mut self, root: &Path, done: Done, cx: &mut Context<Self>) {
        for (_, to) in &done.moves {
            let list = if vault::is_note(to) { &mut self.intake.news.notes } else { &mut self.intake.news.files };
            list.push((root.to_path_buf(), to.clone()));
        }
        for (from, why) in &done.failed {
            if self.intake.failed.insert(from.clone()) {
                self.say(tf("{name} could not be moved: {why}", &[("name", &file_name(from)), ("why", why)]), cx);
            }
        }
        crate::menubar::files_changed(cx);
        if done.moves.is_empty() {
            return;
        }
        self.intake.news.at = Some(Instant::now());
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(NEWS_GATHER).await;
            let _ = this.update(cx, |s, cx| {
                if s.intake.news.at.is_some_and(|at| at.elapsed() >= NEWS_GATHER) {
                    s.say_news(cx);
                }
            });
        })
        .detach();
    }

    fn say_news(&mut self, cx: &mut Context<Self>) {
        let news = std::mem::take(&mut self.intake.news);
        let mut words = Vec::new();
        match news.files.as_slice() {
            [] => {}
            [(_, one)] => words.push(tf("{name} is moved to Assets.", &[("name", &file_name(one))])),
            many => words.push(count(many.len(), "{n} file is moved to Assets.", "{n} files are moved to Assets.")),
        }
        match news.notes.as_slice() {
            [] => {}
            [(_, one)] => words.push(tf("{name} is a note now.", &[("name", &vault::title(one))])),
            many => words.push(count(many.len(), "{n} text file is a note now.", "{n} text files are notes now.")),
        }
        if words.is_empty() {
            return;
        }
        // Where it was, when it was not all in the vault open.
        let mut vaults: Vec<&PathBuf> = news.files.iter().chain(&news.notes).map(|(root, _)| root).collect();
        vaults.sort();
        vaults.dedup();
        let open = self.vault_root().map(Path::to_path_buf);
        let mut words = words.join(" ");
        if vaults.iter().any(|v| Some(*v) != open.as_ref()) {
            words = format!("{words} ({})", vaults.iter().map(|v| vault_name(v)).collect::<Vec<_>>().join(", "));
        }
        let seen: Vec<PathBuf> = news.files.iter().filter(|(root, _)| Some(root) == open.as_ref()).map(|(_, to)| to.clone()).collect();
        self.notice_of(Notice { seen, wait: !self.in_front, ..Notice::quiet(words, if news.files.is_empty() { "icons/file-text.svg" } else { "icons/image.svg" }) }, cx);
    }

    /// The vault open has files Onyx did not see come, in a folder it has
    /// kept nothing in: moved only if the person says so.
    fn ask_loose(&mut self, root: &Path, n: usize, cx: &mut Context<Self>) {
        let words = count(n, "{n} file in this vault is not in its assets.", "{n} files in this vault are not in its assets.");
        self.notice_of(Notice { ask: Some(super::Ask::Loose(root.to_path_buf())), ..Notice::quiet(words, "icons/image.svg") }, cx);
    }

    /// The answer: moved now and from now on, or left, now and from now on.
    /// The vault's menu has Move Files to Assets for a change of mind.
    pub(super) fn loose_answered(&mut self, root: &Path, yes: bool, cx: &mut Context<Self>) {
        self.notice = None;
        self.asked_again(cx);
        let mut ui = UiState::load();
        ui.files_kept.retain(|p| p != root);
        ui.files_left.retain(|p| p != root);
        if yes { &mut ui.files_kept } else { &mut ui.files_left }.push(root.to_path_buf());
        ui.save_later();
        if yes {
            self.look_loose(root.to_path_buf(), cx);
        }
        cx.notify();
    }

    // -- files from outside --------------------------------------------------------

    /// Files over the sidebar, or gone from over it: what they are, read
    /// once as they come, and the folder notes among them would go in.
    pub(super) fn files_over(&mut self, e: &DragMoveEvent<ExternalPaths>, cx: &mut Context<Self>) {
        let was = self.intake.over.clone();
        if !e.bounds.contains(&e.event.position) {
            if was.is_some() {
                self.intake.over = None;
                cx.notify();
            }
            return;
        }
        let Some(root) = self.vault_root().map(Path::to_path_buf) else { return };
        let mut now = was.clone().unwrap_or_else(|| {
            let mut o = Over { notes: 0, folders: 0, files: 0, into: root.clone() };
            for p in e.drag(cx).paths() {
                if p.is_dir() {
                    o.folders += 1;
                } else if vault::is_note(p) || intake::is_text(p) {
                    o.notes += 1;
                } else {
                    o.files += 1;
                }
            }
            o
        });
        now.into = if now.notes + now.folders > 0 { self.folder_at(e.event.position).unwrap_or(root) } else { root };
        if Some(&now) != was.as_ref() {
            self.intake.over = Some(now);
            cx.notify();
        }
    }

    /// The folder a place in the tree stands for: a folder's row itself, a
    /// note's the folder it is in, the room around the rows the vault's top.
    fn folder_at(&self, at: Point<Pixels>) -> Option<PathBuf> {
        if self.side_view != SideView::Notes || !self.side_scroll.bounds().contains(&at) {
            return None;
        }
        let y = self.list_y(at);
        let (path, dir) = self.visible_rows().into_iter().nth(((y / tree_row_h()).floor() as usize).min(usize::MAX)).filter(|_| y >= 0.)?;
        if dir { Some(path) } else { path.parent().map(Path::to_path_buf) }
    }

    /// No files are held over the window any more.
    pub(super) fn files_let_go(&mut self, cx: &App) {
        if self.intake.over.is_some() && !cx.has_active_drag() {
            self.intake.over = None;
        }
    }

    pub(super) fn files_held(&self) -> bool {
        self.intake.over.is_some()
    }

    /// Whether a folder's row is where the files held would go.
    pub(super) fn drops_into(&self, folder: &Path) -> bool {
        self.intake.over.as_ref().is_some_and(|o| o.notes + o.folders > 0 && o.into == folder)
    }

    /// Files let go on the sidebar.
    pub(super) fn files_dropped(&mut self, paths: &ExternalPaths, window: &mut Window, cx: &mut Context<Self>) {
        let over = self.intake.over.take();
        let Some(root) = self.vault_root().map(Path::to_path_buf) else {
            return self.say(t("Files go into a vault. Open or make one first.").to_string(), cx);
        };
        let into = over.map(|o| o.into).or_else(|| self.folder_at(window.mouse_position())).unwrap_or(root);
        self.bring_files(paths.paths().to_vec(), into, window, cx);
    }

    /// Files and folders brought into the vault, the notes among them into
    /// the folder `into`. One in the vault already is moved there, as a
    /// drag of its row would be.
    pub(super) fn bring_files(&mut self, items: Vec<PathBuf>, into: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let Some(root) = self.vault_root().map(Path::to_path_buf) else { return };
        let (inside, outside): (Vec<PathBuf>, Vec<PathBuf>) = items.into_iter().partition(|p| p.starts_with(&root));
        let inside: Vec<PathBuf> = inside.into_iter().filter(|p| *p != root && !p.starts_with(vault::own(&root)) && (p.is_dir() || vault::is_note(p))).collect();
        if !inside.is_empty() {
            self.tree_drop(&TreeDrag(inside.into(), SharedString::default()), into.clone(), window, cx);
        }
        if outside.is_empty() {
            return;
        }
        let here = root.clone();
        let task = cx.background_spawn(async move { intake::bring_in(&here, &outside, &into) });
        // A large copy says it is under way.
        let slow = cx.spawn(async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(600)).await;
            let _ = this.update(cx, |s, cx| s.say_quietly(t("Adding files…").to_string(), "icons/file-plus.svg", cx));
        });
        cx.spawn_in(window, async move |this, cx| {
            let done = task.await;
            drop(slow);
            let _ = this.update_in(cx, |s, window, cx| s.brought(&root, done, window, cx));
        })
        .detach();
    }

    /// What came in is in sight: the notes chosen in the tree, or with none
    /// among them the files in the Assets card.
    fn brought(&mut self, root: &Path, done: Result<Done, String>, window: &mut Window, cx: &mut Context<Self>) {
        self.notice = None;
        let done = match done {
            Ok(done) => done,
            Err(why) => return self.say(tf("Nothing was added: {why}", &[("why", &why)]), cx),
        };
        if self.vault_root() != Some(root) {
            return;
        }
        let notes: Vec<PathBuf> = done.notes().cloned().collect();
        let files: Vec<PathBuf> = done.files().cloned().collect();
        self.reread_tree(cx);
        crate::menubar::files_changed(cx);
        if !notes.is_empty() {
            self.set_side_view(SideView::Notes, window, cx);
            self.arrived(&notes, false, window, cx);
            self.reread_assets(cx);
        } else if !files.is_empty() {
            self.show_in_assets(files.clone(), window, cx);
        }
        if let Some((from, why)) = done.failed.first() {
            self.say(tf("{name} could not be added: {why}", &[("name", &file_name(from)), ("why", why)]), cx);
        } else if !files.is_empty() {
            let words = match files.as_slice() {
                [one] => tf("{name} is added to Assets.", &[("name", &file_name(one))]),
                many => count(many.len(), "{n} file is added to Assets.", "{n} files are added to Assets."),
            };
            self.notice_of(Notice { seen: files, ..Notice::quiet(words, "icons/image.svg") }, cx);
        }
        self.save_ui(window);
        cx.notify();
    }

    /// The Assets card shown with these files in sight, their types open.
    pub(super) fn show_in_assets(&mut self, files: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        if !self.sidebar_open {
            self.toggle_sidebar(window, cx);
        }
        self.set_side_view(SideView::Assets, window, cx);
        self.library.want = files;
        self.reread_assets(cx);
    }

    // -- what the sidebar shows of it ------------------------------------------------

    /// Over the sidebar's card while files are held over the sidebar: an
    /// edge in the accent, and at its foot what would go where.
    pub(super) fn render_files_over(&self, theme: &gpui_component::Theme) -> Option<AnyElement> {
        let o = self.intake.over.as_ref()?;
        let root = self.vault_root()?;
        let place = if o.into == root { vault_name(root) } else { file_name(&o.into) };
        let line = |icon: &'static str, words: String| h_flex().gap(px(8.)).child(Icon::default().path(icon).with_size(px(14.)).flex_shrink_0().text_color(theme.link)).child(div().min_w_0().truncate().child(words));
        let to = |words: String| words.replace("{place}", &place);
        Some(
            div()
                .absolute()
                .inset_0()
                .child(div().absolute().inset_0().rounded(px(9.)).border_2().border_color(theme.primary).when(o.into == root, |d| d.bg(theme.primary.opacity(0.08))))
                .child(
                    v_flex()
                        .absolute()
                        .left(px(8.))
                        .right(px(8.))
                        .bottom(px(8.))
                        .px(px(12.))
                        .py(px(10.))
                        .gap(px(6.))
                        .rounded(px(8.))
                        .bg(theme.title_bar.blend(theme.foreground.opacity(0.14)))
                        .border_1()
                        .border_color(theme.foreground.opacity(0.14))
                        .text_size(px(crate::widgets::hand(12.5)))
                        .text_color(theme.foreground)
                        .when(o.notes > 0, |d| d.child(line("icons/file-text.svg", to(count(o.notes, "{n} note to {place}", "{n} notes to {place}")))))
                        .when(o.folders > 0, |d| d.child(line("icons/folder.svg", to(count(o.folders, "{n} folder to {place}", "{n} folders to {place}")))))
                        .when(o.files > 0, |d| d.child(line("icons/image.svg", count(o.files, "{n} file to Assets", "{n} files to Assets")))),
                )
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{may_be_loose, may_tidy};
    use crate::ui_state::UiState;

    #[test]
    fn a_folder_onyx_never_kept_anything_in_is_asked_about() {
        let dir = std::env::temp_dir().join(format!("onyx-intake-{}", std::process::id()));
        let (theirs, ours, both) = (dir.join("theirs"), dir.join("ours"), dir.join("both"));
        for p in [theirs.clone(), ours.join(".onyx"), both.join(".onyx"), both.join(".obsidian")] {
            std::fs::create_dir_all(p).unwrap();
        }
        let mut ui = UiState::default();
        assert_eq!(may_tidy(&theirs, &ui), None);
        assert_eq!(may_tidy(&ours, &ui), Some(true));
        assert_eq!(may_tidy(&both, &ui), None, "Obsidian finds no file in a dotted folder");
        ui.files_seen.push(theirs.clone());
        assert_eq!(may_tidy(&theirs, &ui), Some(true));
        ui.files_kept.push(both.clone());
        ui.files_left.push(ours.clone());
        assert_eq!((may_tidy(&both, &ui), may_tidy(&ours, &ui)), (Some(true), Some(false)));
        std::fs::write(theirs.join("a.png"), "").unwrap();
        assert!(may_be_loose(&theirs, &theirs.join("a.png")));
        assert!(!may_be_loose(&theirs, &theirs.join("gone.png")));
        assert!(!may_be_loose(&ours, &ours.join(".onyx")));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
