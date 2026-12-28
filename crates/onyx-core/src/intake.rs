//! Files on their way into a vault. A note is a note wherever it is put;
//! plain text becomes one (`notes.txt` is `notes.md`); every other file is
//! an asset and belongs in `.onyx/assets`. Two ways in:
//!
//! - **Dropped on the sidebar or pasted there** (`bring_in`): copied, the
//!   ones outside left as they were.
//! - **Put in the vault's folder by something else** (`loose`, `tidy_plan`,
//!   `tidy`): Finder, a download, a sync. Such a file is loose: no list of
//!   Onyx's shows it. It is moved, and every note's links follow it.
//!
//! A file keeps its path as it comes: what stood in `Trip/maps` stands in
//! `.onyx/assets/Trip/maps`, so files that name one another (a page and
//! its pictures, a paper and its figures) can be told before each goes to
//! the folder of its type (`shelves`).

use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::vault::{self, apply_edits, assets, at_hand, claim, fill, is_note, notes, relink_as, Relink};

/// The most files one drop brings in.
const MOST: usize = 10_000;

/// Folders that are one file to the person: never looked into, never taken apart.
const PACKAGES: &[&str] = &["app", "band", "bundle", "download", "fcpbundle", "framework", "graffle", "key", "logicx", "numbers", "pages", "photoslibrary", "rtfd", "scriv", "textbundle", "xcodeproj", "xcworkspace"];

/// What ends a file's name while something is still writing it.
const PARTS: &[&str] = &["crdownload", "download", "icloud", "part", "partial", "swp", "temp", "tmp"];

fn ext_of(path: &Path) -> String {
    path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase()
}

fn name_of(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()
}

/// A file that is not the person's: dotted, a system's own, an Office
/// file's lock, or one still being written.
pub(crate) fn passed_by(path: &Path) -> bool {
    let name = name_of(path);
    name.starts_with('.') || name.starts_with("~$") || matches!(name.as_str(), "Icon\r" | "desktop.ini" | "Thumbs.db") || PARTS.contains(&ext_of(path).as_str())
}

/// A folder left whole: dotted, a package, a project with a history of its
/// own, or its libraries.
pub(crate) fn left_whole(dir: &Path) -> bool {
    let name = name_of(dir);
    name.starts_with('.') || name == "node_modules" || PACKAGES.contains(&ext_of(dir).as_str()) || dir.join(".git").exists()
}

/// Every file under `dir` that is not passed by, in folders that are not
/// left whole. A link to a file elsewhere is not followed.
pub(crate) fn files_under(dir: &Path, out: &mut Vec<PathBuf>) {
    let mut folders = vec![dir.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
            let path = entry.path();
            match entry.file_type() {
                Ok(kind) if kind.is_dir() && !left_whole(&path) => folders.push(path),
                Ok(kind) if kind.is_file() && !passed_by(&path) => out.push(path),
                _ => {}
            }
        }
    }
}

/// Plain text, by its name.
pub fn is_text(path: &Path) -> bool {
    ext_of(path) == "txt"
}

/// A text file's words, where they can be read for certain: UTF-8, or
/// UTF-16 that says it is. Any other is left a file, its words not guessed
/// at.
pub(crate) fn words(path: &Path) -> Option<String> {
    let bytes = fs::read(path).ok()?;
    let wide = |of: fn([u8; 2]) -> u16| String::from_utf16(&bytes[2..].chunks_exact(2).map(|c| of([c[0], c[1]])).collect::<Vec<_>>()).ok();
    let text = match bytes.as_slice() {
        [0xFF, 0xFE, ..] => wide(u16::from_le_bytes)?,
        [0xFE, 0xFF, ..] => wide(u16::from_be_bytes)?,
        [0xEF, 0xBB, 0xBF, rest @ ..] => std::str::from_utf8(rest).ok()?.to_string(),
        _ => std::str::from_utf8(&bytes).ok()?.to_string(),
    };
    (!text.contains('\0')).then_some(text)
}

// -- what is loose ------------------------------------------------------------

/// The files in a vault's folders that are neither notes nor assets, in no
/// order: text to become notes, and files that belong with the assets.
pub fn loose(root: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    files_under(root, &mut found);
    found.retain(|p| !is_note(p));
    found
}

/// A file as it stands now, to tell one still being written: its size and
/// when it last changed, and how long ago that was.
pub fn stamp(path: &Path) -> Option<(u64, SystemTime)> {
    let meta = fs::metadata(path).ok()?;
    Some((meta.len(), meta.modified().ok()?))
}

/// How long a file has been where it is on this device, whatever day it was
/// written.
pub fn here_since(path: &Path) -> std::time::Duration {
    let Ok(meta) = fs::metadata(path) else { return std::time::Duration::ZERO };
    #[cfg(unix)]
    let at = {
        use std::os::unix::fs::MetadataExt as _;
        u64::try_from(meta.ctime()).ok().map(|s| SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(s))
    };
    #[cfg(not(unix))]
    let at = meta.modified().ok();
    at.and_then(|at| SystemTime::now().duration_since(at).ok()).unwrap_or_default()
}

/// What became of files that came in or were put in their place.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Done {
    /// Each file from where it was to where it is.
    pub moves: Vec<(PathBuf, PathBuf)>,
    /// What stayed where it was, and why.
    pub failed: Vec<(PathBuf, String)>,
}

impl Done {
    pub fn notes(&self) -> impl Iterator<Item = &PathBuf> {
        self.moves.iter().map(|(_, to)| to).filter(|to| is_note(to))
    }

    pub fn files(&self) -> impl Iterator<Item = &PathBuf> {
        self.moves.iter().map(|(_, to)| to).filter(|to| !is_note(to))
    }
}

/// Where a file goes: plain text beside itself as a note, any other to the
/// assets by the path it has from `base`. The name is claimed, itself or
/// the first free one after it, by an empty file there (`vault::claim`).
fn place(root: &Path, from: &Path, rel: &Path, notes_in: &Path) -> io::Result<PathBuf> {
    let under = |top: &Path| rel.parent().map_or_else(|| top.to_path_buf(), |p| top.join(p));
    if is_note(from) {
        return claim(&under(notes_in), &name_of(from));
    }
    if is_text(from) && words(from).is_some() {
        let stem = from.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        return claim(&under(notes_in), &format!("{stem}.md"));
    }
    claim(&under(&assets(root)), &name_of(from))
}

/// The moves that put loose files in their place, each place claimed.
/// `tidy` runs them, or `let_go` gives the places up.
pub fn tidy_plan(root: &Path, files: &[PathBuf]) -> Done {
    let mut plan = Done::default();
    for from in files {
        let Ok(rel) = from.strip_prefix(root) else { continue };
        match place(root, from, rel, root) {
            Ok(to) => plan.moves.push((from.clone(), to)),
            Err(e) => plan.failed.push((from.clone(), e.to_string())),
        }
    }
    plan
}

/// Every note but those in `open` whose links name something that moves:
/// the note, its words now, and its words with the links following. Read
/// while the files are still where they were.
pub fn relinked(root: &Path, moves: &[(PathBuf, PathBuf)], open: &[PathBuf]) -> Vec<(PathBuf, String, String)> {
    let mut out = Vec::new();
    if moves.is_empty() {
        return out;
    }
    crate::links::written();
    let relink = Relink::new(root, moves);
    let claimed: HashSet<&Path> = moves.iter().map(|(_, to)| to.as_path()).filter(|to| is_note(to)).collect();
    for note in notes(root) {
        // A place claimed for a note is an empty file until it is filled.
        if open.contains(&note) || !at_hand(&note) || claimed.contains(note.as_path()) {
            continue;
        }
        let Ok(text) = vault::read(&note) else { continue };
        if !crate::uses::may_link(&text) {
            continue;
        }
        let edits = relink.edits(&note, &note, &text, true);
        if !edits.is_empty() {
            let after = apply_edits(&text, &edits);
            out.push((note, text, after));
        }
    }
    out
}

/// The same changes for one note open in a window, from what it holds.
pub fn relink_open(root: &Path, note: &Path, text: &str, moves: &[(PathBuf, PathBuf)]) -> Vec<(std::ops::Range<usize>, String)> {
    relink_as(root, note, note, text, moves, true)
}

/// The files moved to the places claimed for them. One that cannot be is
/// left where it is and its place given up.
pub fn tidy(plan: Done) -> Done {
    let mut done = Done { moves: Vec::new(), failed: plan.failed };
    for (from, to) in plan.moves {
        // Text kept in anything but plain UTF-8 is written again as it.
        let again = (is_note(&to) && !is_note(&from)).then(|| words(&from)).flatten().filter(|w| fs::metadata(&from).is_ok_and(|m| m.len() != w.len() as u64));
        match fs::rename(&from, &to) {
            Ok(()) => {
                if let Some(text) = again {
                    let _ = vault::write(&to, &text);
                }
                done.moves.push((from, to));
            }
            Err(e) => {
                let _ = fs::remove_file(&to);
                done.failed.push((from, e.to_string()));
            }
        }
    }
    done
}

/// The notes `relinked` read, written with their links following; one that
/// changed since is left, and its links find the files by their names.
pub fn write_relinked(notes: &[(PathBuf, String, String)]) {
    for (note, before, after) in notes {
        vault::alone(note, &mut || {
            if vault::read(note).is_ok_and(|now| now == *before) {
                let _ = vault::write_over(note, before, after);
            }
        });
    }
    vault::settled();
}

/// All of it for a vault no window has open.
pub fn tidy_closed(root: &Path, files: &[PathBuf]) -> Done {
    let plan = tidy_plan(root, files);
    let notes = relinked(root, &plan.moves, &[]);
    let done = tidy(plan);
    write_relinked(&notes);
    done
}

// -- brought in ----------------------------------------------------------------

/// Files and folders from outside the vault brought into it as copies: a
/// note and plain text into the folder `into`, every other file to the
/// assets, what is in a folder under a folder of its name in both. The
/// links among them follow. One already in the vault is passed by.
pub fn bring_in(root: &Path, items: &[PathBuf], into: &Path) -> Result<Done, String> {
    let mut found: Vec<(PathBuf, PathBuf)> = Vec::new();
    for item in items.iter().filter(|i| !i.starts_with(root) && !root.starts_with(i)) {
        let Some(base) = item.parent() else { continue };
        let mut files = Vec::new();
        if item.is_dir() {
            if !PACKAGES.contains(&ext_of(item).as_str()) {
                files_under(item, &mut files);
            }
        } else if item.is_file() && !passed_by(item) {
            files.push(item.clone());
        }
        files.sort();
        found.extend(files.into_iter().filter_map(|f| f.strip_prefix(base).ok().map(Path::to_path_buf).map(|rel| (f, rel))));
        if found.len() > MOST {
            return Err(format!("there are more than {MOST} files"));
        }
    }
    let mut plan = Done::default();
    for (from, rel) in found {
        match place(root, &from, &rel, into) {
            Ok(to) => plan.moves.push((from, to)),
            Err(e) => plan.failed.push((from, e.to_string())),
        }
    }
    let mut done = Done { moves: Vec::new(), failed: plan.failed.clone() };
    for (from, to) in &plan.moves {
        let copied = match is_note(to).then(|| words(from)).flatten() {
            Some(text) => {
                let edits = relink_as(root, from, to, &text, &plan.moves, true);
                let text = apply_edits(&text, &edits);
                fill(to, |tmp| fs::write(tmp, &text))
            }
            None => fill(to, |tmp| vault::copy_file(from, tmp)),
        };
        match copied {
            Ok(_) => {
                // The day it was last written stays its own.
                if let Some((_, at)) = stamp(from) {
                    let _ = fs::File::options().write(true).open(to).and_then(|f| f.set_modified(at));
                }
                done.moves.push((from.clone(), to.clone()));
            }
            Err(e) => done.failed.push((from.clone(), e.to_string())),
        }
    }
    Ok(done)
}
