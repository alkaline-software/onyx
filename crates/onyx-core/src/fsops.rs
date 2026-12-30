//! What was done to a vault's files, kept so it can be taken back and
//! done again: a removal, a move, a rename. Emaki's, for its files panel.
//!
//! Every one of them is a list of moves, a path before and a path after.
//! A removal's path after is in the holding folder: a file removed is
//! moved there and not thrown away, so taking the removal back is the
//! same move the other way. Nothing here deletes anything. What is in
//! the holding folder and can no longer be reached by either key is
//! handed back to the caller, who has it let go (`let_go`).
//!
//! What is removed is in the system's trash from that moment, as anyone
//! who deletes a file expects: a second copy of it (`to_trash`), which
//! takes no room, since on Apple's disks a copy shares what it was made
//! of. The held one is what comes back, and the Trash's then goes
//! (`from_trash`). Where a copy cannot be made so, the held one goes to
//! the Trash itself once it is let go.
//!
//! The journal keeps the steps and runs none of them: a move or a rename
//! taken back has links to write again, which is the window's to do. It
//! hands a step out (`take`) and is told how it went (`took`, `gave_up`).

use std::path::{Path, PathBuf};

/// What was done.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Removed,
    Moved,
    Renamed,
}

/// One thing done: its kind and its moves, each from where a path was
/// before to where it was after.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Op {
    pub kind: Kind,
    pub moves: Vec<(PathBuf, PathBuf)>,
}

impl Op {
    /// The moves as a step runs them: as they were made when the thing is
    /// done again, the other way and last first when it is taken back.
    pub fn run_as(&self, again: bool) -> Vec<(PathBuf, PathBuf)> {
        if again { self.moves.clone() } else { self.moves.iter().rev().map(|(before, after)| (after.clone(), before.clone())).collect() }
    }
}

/// The things done and the things taken back, newest last, and the
/// folder what is out of the vault is held in.
#[derive(Debug)]
pub struct Journal {
    hold: PathBuf,
    done: Vec<Op>,
    undone: Vec<Op>,
    next: u64,
}

/// How many things done are kept to take back.
const MOST: usize = 100;

/// Move a file or a folder to a path nothing is at. Its folder is made
/// when it is not there. Across two volumes it is not moved: a rename is
/// all this does, so nothing is ever half copied.
pub fn move_path(from: &Path, to: &Path) -> Result<(), String> {
    if std::fs::symlink_metadata(from).is_err() {
        return Err(format!("{} is no longer there", name(from)));
    }
    if std::fs::symlink_metadata(to).is_ok() {
        return Err(format!("{} is already there", name(to)));
    }
    if let Some(dir) = to.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    std::fs::rename(from, to).map_err(|e| e.to_string())
}

/// Moves run in their order. One that fails puts back those already run,
/// so a thing is taken back whole or not at all.
pub fn run(moves: &[(PathBuf, PathBuf)]) -> Result<(), String> {
    for (ix, (from, to)) in moves.iter().enumerate() {
        if let Err(why) = move_path(from, to) {
            for (from, to) in moves[..ix].iter().rev() {
                let _ = move_path(to, from);
            }
            return Err(why);
        }
    }
    Ok(())
}

/// Beside a slot of the holding folder: the copy of what is in it on its way
/// to the Trash, and the note of where in the Trash that is.
const COPY: &str = "copy";
const NOTE: &str = "trashed";

/// The one file in the Trash that a note is of: what the system calls the
/// file itself, which no other file has while it is there, and its path.
#[cfg(unix)]
fn mark_of(path: &Path) -> Option<String> {
    use std::os::unix::fs::MetadataExt as _;
    std::fs::symlink_metadata(path).ok().map(|m| format!("{}:{}", m.dev(), m.ino()))
}

#[cfg(not(unix))]
fn mark_of(_: &Path) -> Option<String> {
    None
}

/// A copy of a file or a folder that shares its bytes with it, made in a
/// moment whatever its size. Where the disk makes none, none is made.
#[cfg(any(target_os = "macos", target_os = "ios"))]
fn twin(from: &Path, to: &Path) -> bool {
    use std::os::unix::ffi::OsStrExt as _;
    let c = |p: &Path| std::ffi::CString::new(p.as_os_str().as_bytes()).ok();
    // SAFETY: both are paths ended by a zero, kept through the call.
    c(from).zip(c(to)).is_some_and(|(from, to)| unsafe { libc::clonefile(from.as_ptr(), to.as_ptr(), 0) } == 0)
}

#[cfg(not(any(target_os = "macos", target_os = "ios")))]
fn twin(_: &Path, _: &Path) -> bool {
    false
}

/// What is held at `slot` put in the system's trash too. Off the main
/// thread, as `from_trash` and `let_go`, and the three one after another.
pub fn to_trash(slot: &Path) {
    let (Some(dir), Some(name)) = (slot.parent(), slot.file_name()) else { return };
    if std::fs::symlink_metadata(slot).is_err() || dir.with_extension(NOTE).exists() {
        return;
    }
    let aside = dir.with_extension(COPY);
    let copy = aside.join(name);
    if std::fs::create_dir_all(&aside).is_ok() && twin(slot, &copy) {
        if let Ok(at) = crate::vault::trashed(&copy) {
            let said = at.and_then(|at| mark_of(&at).map(|mark| format!("{mark}\n{}", at.display()))).unwrap_or_default();
            let _ = std::fs::write(dir.with_extension(NOTE), said);
        }
    }
    let _ = std::fs::remove_dir_all(&aside);
}

/// What was held at `slot` is back in its vault: its copy leaves the
/// Trash, where it is there still and is that copy.
pub fn from_trash(slot: &Path) {
    let Some(note) = slot.parent().map(|d| d.with_extension(NOTE)) else { return };
    let Ok(said) = std::fs::read_to_string(&note) else { return };
    if let Some((mark, at)) = said.split_once('\n') {
        let at = Path::new(at);
        if mark_of(at).as_deref() == Some(mark) {
            let _ = if at.is_dir() && !at.is_symlink() { std::fs::remove_dir_all(at) } else { std::fs::remove_file(at) };
        }
    }
    let _ = std::fs::remove_file(note);
}

/// What is held at `slot` can no longer come back by a key. In the Trash
/// already, the held one goes; else it is put there itself.
pub fn let_go(slot: &Path) -> Result<(), String> {
    let Some(dir) = slot.parent() else { return Ok(()) };
    let note = dir.with_extension(NOTE);
    if std::fs::symlink_metadata(slot).is_ok() {
        if note.exists() {
            let gone = if slot.is_dir() && !slot.is_symlink() { std::fs::remove_dir_all(slot) } else { std::fs::remove_file(slot) };
            gone.map_err(|e| e.to_string())?;
        } else {
            crate::vault::trash(slot)?;
        }
    }
    let _ = std::fs::remove_dir(dir);
    let _ = std::fs::remove_file(note);
    Ok(())
}

fn name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| path.to_string_lossy().to_string())
}

impl Journal {
    pub fn new(hold: PathBuf) -> Self {
        Journal { hold, done: Vec::new(), undone: Vec::new(), next: 0 }
    }

    /// A free place in the holding folder for something of this name.
    /// Nothing is made there until something is moved to it.
    pub fn slot(&mut self, of: &Path) -> PathBuf {
        loop {
            self.next += 1;
            let at = self.hold.join(format!("{}-{}", std::process::id(), self.next));
            if !at.exists() {
                return at.join(of.file_name().unwrap_or_default());
            }
        }
    }

    /// Whether a path is in the holding folder.
    pub fn holds(&self, path: &Path) -> bool {
        path.starts_with(&self.hold)
    }

    /// What of an op is in the holding folder now.
    fn held_by(&self, op: &Op) -> Vec<PathBuf> {
        op.moves.iter().flat_map(|(a, b)| [a, b]).filter(|p| self.holds(p) && std::fs::symlink_metadata(p).is_ok()).cloned().collect()
    }

    /// A thing has been done. What was taken back before it cannot be
    /// done again, and the oldest thing done falls off a full list: what
    /// either holds is returned, for the trash.
    pub fn record(&mut self, op: Op) -> Vec<PathBuf> {
        let mut out: Vec<PathBuf> = std::mem::take(&mut self.undone).iter().flat_map(|old| self.held_by(old)).collect();
        self.done.push(op);
        while self.done.len() > MOST {
            let old = self.done.remove(0);
            out.extend(self.held_by(&old));
        }
        out
    }

    /// The step a key would take, left where it is: the last thing done,
    /// or with `again` the last taken back.
    pub fn peek(&self, again: bool) -> Option<&Op> {
        if again { self.undone.last() } else { self.done.last() }
    }

    /// The step handed out to be run.
    pub fn take(&mut self, again: bool) -> Option<Op> {
        if again { self.undone.pop() } else { self.done.pop() }
    }

    /// The step ran: it can now be run the other way.
    pub fn took(&mut self, op: Op, again: bool) {
        if again { self.done.push(op) } else { self.undone.push(op) }
    }

    /// The step could not be run (a name since taken, a file since gone):
    /// it is forgotten, and what it holds returned for the trash.
    pub fn gave_up(&self, op: &Op) -> Vec<PathBuf> {
        self.held_by(op)
    }

    /// Everything in a holding folder, with nothing kept of what it was:
    /// what a launch finds left by the one before, and what a quit
    /// leaves. For the trash.
    pub fn leftovers(hold: &Path) -> Vec<PathBuf> {
        let Ok(slots) = std::fs::read_dir(hold) else { return Vec::new() };
        // A copy on its way to the Trash (`to_trash`) is no thing of its own.
        slots.flatten().filter(|slot| slot.path().extension().is_none()).flat_map(|slot| std::fs::read_dir(slot.path()).into_iter().flatten().flatten().map(|e| e.path()).collect::<Vec<_>>()).collect()
    }

    /// Forget everything, as at a quit: what is held is returned.
    pub fn close(&mut self) -> Vec<PathBuf> {
        self.done.clear();
        self.undone.clear();
        Self::leftovers(&self.hold)
    }

    /// The holding folder's empty places removed, once what they held
    /// has gone to the trash.
    pub fn tidy(hold: &Path) {
        let Ok(slots) = std::fs::read_dir(hold) else { return };
        for slot in slots.flatten() {
            let at = slot.path();
            match at.extension().and_then(|e| e.to_str()) {
                // Cut off on its way: the thing it is a copy of is there still.
                Some(COPY) => drop(std::fs::remove_dir_all(&at)),
                Some(NOTE) if !at.with_extension("").exists() => drop(std::fs::remove_file(&at)),
                Some(_) => {}
                None => {
                    if std::fs::remove_dir(&at).is_ok() {
                        let _ = std::fs::remove_file(at.with_extension(NOTE));
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a crash or a quit left in the holding folder: a copy cut off on
    /// its way to the Trash is thrown away and never taken for a thing of its
    /// own, a note whose thing is gone goes, and what is held is handed back.
    #[test]
    fn a_copy_on_its_way_to_the_trash_is_no_thing_of_its_own() {
        let dir = tempfile::tempdir().unwrap();
        let hold = dir.path();
        for at in ["1-1", "1-1.copy", "1-3"] {
            std::fs::create_dir_all(hold.join(at)).unwrap();
        }
        std::fs::write(hold.join("1-1/a.md"), "a").unwrap();
        std::fs::write(hold.join("1-1.copy/a.md"), "a").unwrap();
        std::fs::write(hold.join("1-1.trashed"), "").unwrap();
        std::fs::write(hold.join("1-2.trashed"), "").unwrap();
        assert_eq!(Journal::leftovers(hold), vec![hold.join("1-1/a.md")]);
        Journal::tidy(hold);
        let left = |at: &str| hold.join(at).exists();
        assert!(left("1-1/a.md") && left("1-1.trashed"));
        assert!(!left("1-1.copy") && !left("1-2.trashed") && !left("1-3"));
        // In the Trash already, the held one goes and leaves nothing.
        let_go(&hold.join("1-1/a.md")).unwrap();
        assert_eq!(std::fs::read_dir(hold).unwrap().count(), 0);
    }

    /// Into the Trash as it is removed, out of it as it comes back, and a
    /// file that has since taken the place there is left alone. It uses the
    /// person's Trash and leaves it as it was.
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore = "puts a file in the Trash and takes it out again"]
    fn a_thing_removed_is_in_the_trash_until_it_comes_back() {
        let dir = tempfile::tempdir().unwrap();
        let slot = dir.path().join("1-1/onyx test note.md");
        std::fs::create_dir_all(slot.parent().unwrap()).unwrap();
        std::fs::write(&slot, "a").unwrap();
        let there = || std::fs::read_to_string(dir.path().join("1-1.trashed")).ok().and_then(|n| n.split_once('\n').map(|(_, at)| PathBuf::from(at)));
        to_trash(&slot);
        let at = there().unwrap();
        assert!(at.is_file() && slot.is_file() && !dir.path().join("1-1.copy").exists());
        from_trash(&slot);
        assert!(!at.exists() && slot.is_file() && there().is_none());
        to_trash(&slot);
        let at = there().unwrap();
        std::fs::remove_file(&at).unwrap();
        std::fs::write(&at, "another").unwrap();
        from_trash(&slot);
        let kept = std::fs::read_to_string(&at);
        let _ = std::fs::remove_file(&at);
        assert_eq!(kept.unwrap(), "another");
    }
}
