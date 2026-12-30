//! What the windows do to a vault's files, kept so ⌘Z takes it back and
//! ⌘⇧Z does it again (`onyx_core::fsops`, Emaki's): a removal, a move, a
//! rename. One journal for the app, so either window's key takes back
//! the last thing done, whichever window did it.
//!
//! A file removed is held in `~/.alkaline/onyx/state/held`, out of the vault, for
//! ⌘Z, and a copy of it that takes no room is in the system's trash from
//! that moment (`fsops::to_trash`). The held one goes once neither key can
//! bring it back: when something new is done after a ⌘Z, when it is the
//! hundred-and-first thing done, when the vault changes, at quit, and at the
//! next launch for what a crash left. All of it is done on a thread of its
//! own (`later`), one thing after another: a vault changed once waited for
//! the Finder to take what was held, a file at a time and a sound for each.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use gpui::{App, Global};
use onyx_core::fsops::Journal;
pub(crate) use onyx_core::fsops::{Kind, Op};
use onyx_core::{fsops, paths, vault};

use crate::folder_look;

/// The journal, and the looks of the folders it holds, by the place
/// each is held in, to give back with the folder.
struct Files {
    journal: Journal,
    looks: HashMap<PathBuf, folder_look::Taken>,
}

impl Global for Files {}

fn files(cx: &mut App) -> Option<&mut Files> {
    if cx.has_global::<Files>() { Some(cx.global_mut::<Files>()) } else { None }
}

fn hold() -> PathBuf {
    paths::state_dir().join("held")
}

/// A probe's copy says what would go to the trash and leaves it held:
/// the Trash is the person's. With `ONYX_TRASH` it does put it there, for a
/// look at that alone, and whoever looks takes it out again.
fn probing() -> bool {
    std::env::var_os("ONYX_GO").is_some() && std::env::var_os("ONYX_TRASH").is_none()
}

/// What is held and can no longer be reached goes to the system's trash,
/// and the places it stood in are removed.
fn flush(held: Vec<PathBuf>, cx: &mut App) {
    if held.is_empty() {
        return;
    }
    if let Some(files) = files(cx) {
        files.looks.retain(|at, _| !held.contains(at));
    }
    later(held, Then::LetGo);
}

/// What is to be done with things held, in the order it is asked.
#[derive(Clone, Copy, PartialEq)]
enum Then {
    ToTrash,
    FromTrash,
    LetGo,
}

fn later(slots: Vec<PathBuf>, then: Then) {
    if probing() {
        // Said once, as it leaves the vault.
        for slot in slots.iter().filter(|_| then == Then::ToTrash) {
            eprintln!("trash {}", slot.display());
        }
        return;
    }
    static WORK: std::sync::OnceLock<std::sync::mpsc::Sender<(Vec<PathBuf>, Then)>> = std::sync::OnceLock::new();
    let work = WORK.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel::<(Vec<PathBuf>, Then)>();
        let _ = std::thread::Builder::new().name("onyx-trash".into()).spawn(move || {
            for (slots, then) in rx {
                for slot in &slots {
                    match then {
                        Then::ToTrash => fsops::to_trash(slot),
                        Then::FromTrash => fsops::from_trash(slot),
                        Then::LetGo => {
                            if let Err(e) = fsops::let_go(slot) {
                                eprintln!("onyx: {} stays held: {e}", slot.display());
                            }
                        }
                    }
                }
            }
        });
        tx
    });
    let _ = work.send((slots, then));
}

/// The journal the app starts with. What the launch before left held, a
/// quit or a crash ago, goes to the trash first: nothing knows any more
/// where it came from.
pub(crate) fn start(cx: &mut App) {
    let hold = hold();
    cx.set_global(Files { journal: Journal::new(hold.clone()), looks: HashMap::new() });
    Journal::tidy(&hold);
    flush(Journal::leftovers(&hold), cx);
    cx.on_app_quit(|cx| {
        forget(cx);
        async {}
    })
    .detach();
}

/// Everything done is forgotten, and what is held is let go: at quit, where
/// what there is no time for is left to the next launch, and when the main
/// window's vault changes.
pub(crate) fn forget(cx: &mut App) {
    let Some(files) = files(cx) else { return };
    let held = files.journal.close();
    flush(held, cx);
}

/// A thing done to the files is written down.
pub(crate) fn record(kind: Kind, moves: Vec<(PathBuf, PathBuf)>, cx: &mut App) {
    if moves.is_empty() {
        return;
    }
    let Some(files) = files(cx) else { return };
    let out = files.journal.record(Op { kind, moves });
    flush(out, cx);
}

/// Files and folders out of their vault, held so ⌘Z puts them back
/// exactly, a folder's icon and color with it. One the holding folder
/// cannot take (another volume) goes to the trash at once. Whatever has
/// them open lets go of them first. Hands back how many went straight to
/// the trash, and why one stayed where it was.
pub(crate) fn remove(paths: &[PathBuf], cx: &mut App) -> (usize, Option<String>) {
    let (mut moves, mut straight, mut failed) = (Vec::new(), 0, None);
    for path in paths {
        let Some(slot) = files(cx).map(|f| f.journal.slot(path)) else { continue };
        let looks = folder_look::take(path, cx);
        match fsops::move_path(path, &slot) {
            Ok(()) => {
                if let Some(files) = files(cx) {
                    files.looks.insert(slot.clone(), looks);
                }
                moves.push((path.clone(), slot));
            }
            Err(_) if probing() => eprintln!("trash {}", path.display()),
            Err(_) => match vault::trash(path) {
                Ok(()) => straight += 1,
                Err(e) => {
                    folder_look::put_back(looks, cx);
                    failed = Some(e);
                }
            },
        }
    }
    let slots = moves.iter().map(|(_, slot)| slot.clone()).collect();
    record(Kind::Removed, moves, cx);
    later(slots, Then::ToTrash);
    (straight, failed)
}

/// The step ⌘Z would take, or with `again` ⌘⇧Z, as the moves it would
/// run: looked at before it is taken, for what must be let go of first.
pub(crate) fn next(again: bool, cx: &App) -> Option<(Kind, Vec<(PathBuf, PathBuf)>)> {
    let op = cx.try_global::<Files>()?.journal.peek(again)?;
    Some((op.kind, op.run_as(again)))
}

/// A step's moves the way they were made, from the way ⌘Z would run them.
pub(crate) fn back(moves: &[(PathBuf, PathBuf)]) -> Vec<(PathBuf, PathBuf)> {
    moves.iter().rev().map(|(from, to)| (to.clone(), from.clone())).collect()
}

/// Whether the step ⌘Z would take back is these moves: asked at each frame while
/// an Undo is offered, of as many files as were chosen.
pub(crate) fn is_last(done: &[(PathBuf, PathBuf)], cx: &App) -> bool {
    cx.try_global::<Files>().and_then(|f| f.journal.peek(false)).is_some_and(|op| same(done, &op.moves))
}

fn same(done: &[(PathBuf, PathBuf)], op: &[(PathBuf, PathBuf)]) -> bool {
    let alike = |((a, b), (c, d)): (&(PathBuf, PathBuf), &(PathBuf, PathBuf))| a.as_os_str() == c.as_os_str() && b.as_os_str() == d.as_os_str();
    done.len() == op.len() && (done.iter().zip(op).all(alike) || done.iter().collect::<std::collections::HashSet<_>>() == op.iter().collect::<std::collections::HashSet<_>>())
}

/// What a notice says of files put in the trash: the one's name, or how many.
pub(crate) fn gone_words(moves: &[(PathBuf, PathBuf)]) -> String {
    match moves {
        [(one, held)] => {
            let name = named(one, held);
            match std::fs::read_dir(held).is_ok_and(|mut d| d.next().is_some()) {
                true => crate::i18n::tf("{name} is in the Trash with everything in it.", &[("name", &name)]),
                false => crate::i18n::tf("{name} is in the Trash.", &[("name", &name)]),
            }
        }
        many => crate::i18n::count(many.len(), "{n} item is in the Trash.", "{n} items are in the Trash."),
    }
}

/// A file's name as its row has it: a note's and a folder's, and another's with
/// its extension. The folder is where the move took it by now.
pub(crate) fn named(from: &Path, to: &Path) -> String {
    if vault::is_note(from) && !to.is_dir() { vault::title(from) } else { vault::shown_name(from).unwrap_or_default() }
}

/// Whether a path is held, out of every vault.
pub(crate) fn held(path: &Path, cx: &App) -> bool {
    cx.try_global::<Files>().is_some_and(|f| f.journal.holds(path))
}

/// The step taken out of the journal, for a window to run.
pub(crate) fn take(again: bool, cx: &mut App) -> Option<Op> {
    files(cx)?.journal.take(again)
}

/// How a step taken went: run, it can be run the other way; not run, it
/// is forgotten and what it holds goes to the trash.
pub(crate) fn settle(op: Op, again: bool, ran: bool, cx: &mut App) {
    let Some(files) = files(cx) else { return };
    if ran {
        files.journal.took(op, again);
    } else {
        let held = files.journal.gave_up(&op);
        flush(held, cx);
    }
}

/// A removal's moves run, one way or the other, whole or not at all: a
/// folder's icon and color leave with it and come back with it.
pub(crate) fn run_removal(moves: &[(PathBuf, PathBuf)], cx: &mut App) -> Result<(), String> {
    let mut leaving: Vec<(PathBuf, folder_look::Taken)> = Vec::new();
    for (from, to) in moves {
        if held(to, cx) {
            leaving.push((to.clone(), folder_look::take(from, cx)));
        }
    }
    if let Err(why) = fsops::run(moves) {
        for (_, looks) in leaving {
            folder_look::put_back(looks, cx);
        }
        return Err(why);
    }
    // Into the holding folder is into the Trash, and out of it out.
    let (gone, came): (Vec<_>, Vec<_>) = moves.iter().partition(|(_, to)| held(to, cx));
    later(gone.into_iter().map(|(_, slot)| slot.clone()).collect(), Then::ToTrash);
    later(came.into_iter().map(|(slot, _)| slot.clone()).collect(), Then::FromTrash);
    let back: Vec<folder_look::Taken> = match files(cx) {
        Some(files) => {
            files.looks.extend(leaving);
            moves.iter().filter_map(|(from, _)| files.looks.remove(from)).collect()
        }
        None => Vec::new(),
    };
    for looks in back {
        folder_look::put_back(looks, cx);
    }
    Ok(())
}

/// A move's or a rename's step run with no window's editors: every note that
/// links to what moved is written whole (`shell::links`). For the menu bar note
/// while the main window is shut.
pub(crate) fn run_on_disk(moves: &[(PathBuf, PathBuf)], root: Option<&Path>, cx: &mut App) -> Result<(), String> {
    crate::shell::links::carry(moves, root, true, cx).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::{back, same};
    use core::prelude::v1::test;
    use std::path::PathBuf;

    /// A notice's Undo is of the last thing done, in whatever order its moves
    /// are written, and of no other.
    #[test]
    fn an_undo_is_of_what_was_done_last() {
        let step = |pairs: &[(&str, &str)]| pairs.iter().map(|(a, b)| (PathBuf::from(a), PathBuf::from(b))).collect::<Vec<_>>();
        let done = step(&[("/v/a.md", "/held/1/a.md"), ("/v/b.md", "/held/2/b.md")]);
        let last = back(&done);
        assert_eq!(last, step(&[("/held/2/b.md", "/v/b.md"), ("/held/1/a.md", "/v/a.md")]));
        assert_eq!(back(&last), done);
        assert!(same(&done, &done) && same(&done, &back(&last)));
        assert!(same(&step(&[("/v/b.md", "/held/2/b.md"), ("/v/a.md", "/held/1/a.md")]), &done));
        assert!(!same(&done, &done[..1]) && !same(&done, &last));
        assert!(!same(&done, &step(&[("/v/a.md", "/v/c.md"), ("/v/b.md", "/v/d.md")])));
    }
}
