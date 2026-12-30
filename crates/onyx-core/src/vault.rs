//! A vault: a folder of markdown notes, as Obsidian has it. Nothing is
//! kept anywhere else: a note is a file, a folder is a folder, and the
//! tree is read off the disk whenever the disk changes (`watch`). A note
//! deleted goes to the system's trash, never straight off the disk.

use std::cmp::Ordering;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::paths;

/// The extensions a note may have. New notes take the first.
pub const NOTE_EXTS: &[&str] = &["md", "markdown"];

/// Folders a vault keeps for itself, not shown in the tree.
const HIDDEN: &[&str] = &[".obsidian", ".onyx", ".trash", ".git"];

/// A folder or a note in the tree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Entry {
    /// The name as it reads (`as_typed`): a note's without its extension.
    pub name: String,
    pub path: PathBuf,
    pub dir: bool,
    /// A folder's entries, folders first; empty for a note.
    pub children: Vec<Entry>,
}

impl Entry {
    /// Whether the tree has an entry at `path`, found down the folders
    /// that lead to it.
    pub fn holds(&self, path: &Path) -> bool {
        if self.path == path {
            return true;
        }
        // A note is compared letter by letter, and a path in its parts only with a
        // folder: a folder of thousands of notes is asked about at every key of the
        // search.
        self.children.iter().any(|c| if c.dir { path.starts_with(&c.path) && c.holds(path) } else { c.path.as_os_str() == path.as_os_str() })
    }

    /// How many rows down the entry at `path` is, with the folders of `open`
    /// open: none where it has no row.
    pub fn row(&self, open: &std::collections::HashSet<PathBuf>, path: &Path) -> Option<usize> {
        fn walk(entries: &[Entry], open: &std::collections::HashSet<PathBuf>, path: &Path, row: &mut usize) -> bool {
            entries.iter().any(|e| {
                if e.path.as_os_str() == path.as_os_str() {
                    return true;
                }
                *row += 1;
                e.dir && open.contains(&e.path) && walk(&e.children, open, path, row)
            })
        }
        let mut row = 0;
        walk(&self.children, open, path, &mut row).then_some(row)
    }

    /// The notes under it, in the tree's order.
    pub fn notes(&self) -> Vec<PathBuf> {
        self.all(false)
    }

    /// The folders under it, and itself.
    pub fn folders(&self) -> Vec<PathBuf> {
        let mut out = vec![self.path.clone()];
        out.extend(self.all(true));
        out
    }

    fn all(&self, dirs: bool) -> Vec<PathBuf> {
        fn walk(e: &Entry, dirs: bool, out: &mut Vec<PathBuf>) {
            for c in &e.children {
                if c.dir == dirs {
                    out.push(c.path.clone());
                }
                walk(c, dirs, out);
            }
        }
        let mut out = Vec::new();
        walk(self, dirs, &mut out);
        out
    }
}

pub fn is_note(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| NOTE_EXTS.iter().any(|n| n.eq_ignore_ascii_case(e)))
}

/// A note's name as it reads: the file's stem, with the characters it was typed
/// with (`as_name`).
pub fn title(path: &Path) -> String {
    as_typed(&stem(path))
}

/// The file's stem as the disk has it: what a link to it is written with, and
/// is matched by.
pub fn stem(path: &Path) -> String {
    path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()
}

/// A folder's or a file's whole name, as it reads.
pub fn shown_name(path: &Path) -> Option<String> {
    path.file_name().map(|n| as_typed(&n.to_string_lossy()))
}

/// What a file's name may not have, and the character that looks the same and
/// that it may: a slash parts folders, the Finder shows a colon as a slash (and
/// Windows, where a vault may be read too, takes neither it nor a backslash).
const ALIKE: [(char, char); 3] = [('/', '\u{29f8}'), (':', '\u{a789}'), ('\\', '\u{29f5}')];

/// A dot at a name's start hides the file, from the tree as from the Finder.
const DOT: (char, char) = ('.', '\u{2024}');

fn no_name() -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, "a name is one or more characters")
}

/// A name as a file has it, from the one typed: "9/12" stays "9/12" to read,
/// its slash another character. Every way of naming a note, a folder, a vault
/// and an asset goes through here. Refused when nothing is left of it.
pub fn as_name(typed: &str) -> io::Result<String> {
    let name: String = typed.trim().chars().filter(|c| !c.is_control()).enumerate().map(|(i, c)| if i == 0 && c == DOT.0 { DOT.1 } else { ALIKE.iter().find(|(from, _)| *from == c).map_or(c, |(_, to)| *to) }).collect();
    if name.is_empty() { Err(no_name()) } else { Ok(name) }
}

/// A name as it is typed: what `as_name` put in it back as the plain
/// characters, for a search and for a link written by hand.
pub fn as_typed(name: &str) -> String {
    name.chars().enumerate().map(|(i, c)| if i == 0 && c == DOT.1 { DOT.0 } else { ALIKE.iter().find(|(_, to)| *to == c).map_or(c, |(from, _)| *from) }).collect()
}

/// Whether a name was refused for its length, by the disk.
pub fn too_long(e: &io::Error) -> bool {
    e.raw_os_error() == Some(if cfg!(windows) { 206 } else if cfg!(target_vendor = "apple") { 63 } else { 36 })
}

/// The vault's tree: folders first, then notes, each in the order the
/// file manager uses (case folded, a number by its value, so "Note 2"
/// stands before "Note 10"). Hidden entries and the vault's own folders
/// are left out. A folder that cannot be read is empty.
pub fn tree(root: &Path) -> Entry {
    Entry { name: title_of_dir(root), path: root.to_path_buf(), dir: true, children: children(root) }
}

fn title_of_dir(dir: &Path) -> String {
    dir.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| dir.display().to_string())
}

fn children(dir: &Path) -> Vec<Entry> {
    let Ok(read) = fs::read_dir(dir) else { return Vec::new() };
    let mut out: Vec<Entry> = Vec::new();
    for entry in read.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') || HIDDEN.contains(&name.as_str()) {
            continue;
        }
        let is_dir = entry.file_type().map(|t| t.is_dir()).unwrap_or(false);
        if is_dir {
            out.push(Entry { name: as_typed(&name), path: path.clone(), dir: true, children: children(&path) });
        } else if is_note(&path) {
            out.push(Entry { name: title(&path), path, dir: false, children: Vec::new() });
        }
    }
    out.sort_by(|a, b| b.dir.cmp(&a.dir).then_with(|| natural_cmp(&a.name, &b.name)));
    out
}

/// The file manager's order: case folded, a run of digits by its value.
pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let (a, b) = (a.to_lowercase(), b.to_lowercase());
    let (mut ai, mut bi) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (ai.peek().copied(), bi.peek().copied()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(x), Some(y)) if x.is_ascii_digit() && y.is_ascii_digit() => {
                let mut xn = String::new();
                while let Some(c) = ai.peek().copied().filter(|c| c.is_ascii_digit()) {
                    xn.push(c);
                    ai.next();
                }
                let mut yn = String::new();
                while let Some(c) = bi.peek().copied().filter(|c| c.is_ascii_digit()) {
                    yn.push(c);
                    bi.next();
                }
                let (xv, yv) = (xn.trim_start_matches('0'), yn.trim_start_matches('0'));
                let by_value = xv.len().cmp(&yv.len()).then_with(|| xv.cmp(yv));
                if by_value != Ordering::Equal {
                    return by_value;
                }
            }
            (Some(x), Some(y)) => {
                if x != y {
                    return x.cmp(&y);
                }
                ai.next();
                bi.next();
            }
        }
    }
}

/// Every note in the vault, in the tree's order, for a search or a link.
pub fn notes(root: &Path) -> Vec<PathBuf> {
    tree(root).notes()
}

pub fn read(path: &Path) -> io::Result<String> {
    fs::read_to_string(path)
}

/// Whether a file's contents are on this device. A file kept in iCloud
/// (or by another provider of files) may be here by its name, size and
/// dates alone, its contents fetched when it is first read: such a read
/// waits for the network, a second and more on an iPhone for a note of a
/// few lines, so nothing on the window's thread reads a file that is not
/// at hand. Asking is one `lstat`, which fetches nothing. Always true
/// where no such file exists.
pub fn at_hand(path: &Path) -> bool {
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    {
        use std::os::unix::ffi::OsStrExt;
        // `SF_DATALESS`, the system's mark on a file with no contents here.
        const DATALESS: u32 = 0x4000_0000;
        let Ok(name) = std::ffi::CString::new(path.as_os_str().as_bytes()) else { return true };
        let mut st: libc::stat = unsafe { std::mem::zeroed() };
        // SAFETY: `name` is a C string and `st` is the struct `lstat` fills.
        if unsafe { libc::lstat(name.as_ptr(), &mut st) } != 0 {
            return true;
        }
        st.st_flags & DATALESS == 0
    }
    #[cfg(not(any(target_os = "macos", target_os = "ios")))]
    {
        let _ = path;
        true
    }
}

/// Every file of a vault, the dotted ones too (`.onyx` and its assets), for
/// what is done to all of them (`sys::bring_vault`).
pub fn every_file(root: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut folders = vec![root.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
            match entry.file_type() {
                Ok(kind) if kind.is_dir() => folders.push(entry.path()),
                Ok(kind) if kind.is_file() => found.push(entry.path()),
                _ => {}
            }
        }
    }
    found
}

/// A note written whole: a temp file beside it and a rename, so a reader
/// (another app, a sync) sees the old note or the new one and never half.
/// Its folder must be there: a folder another app deleted or moved, the
/// vault itself among them, is never made again to hold a note that had
/// changes as it went.
pub fn write(path: &Path, text: &str) -> io::Result<()> {
    homed(path)?;
    paths::write_atomic(path, text.as_bytes())
}

fn homed(path: &Path) -> io::Result<()> {
    match path.parent() {
        Some(dir) if !dir.is_dir() => Err(io::Error::new(io::ErrorKind::NotFound, "its folder is no longer there")),
        _ => Ok(()),
    }
}

/// How the product has a file to itself and remembers what it wrote in it, for
/// the notes written here and not in a window: the system's coordination and
/// `file_core::together`. The core has neither.
#[derive(Clone, Copy)]
pub struct Turns {
    pub alone: fn(&Path, &mut dyn FnMut()),
    /// A note, what it had and since when, and what it has now.
    pub wrote: fn(&Path, &str, Option<std::time::SystemTime>, &str),
}

static TURNS: std::sync::OnceLock<Turns> = std::sync::OnceLock::new();

/// Said once, before a vault is opened.
pub fn take_turns(turns: Turns) {
    let _ = TURNS.set(turns);
}

/// `does`, which reads and writes a note, with nothing else at it.
pub fn alone(note: &Path, does: &mut dyn FnMut()) {
    match TURNS.get() {
        Some(turns) => (turns.alone)(note, does),
        None => does(),
    }
}

/// `write` over what was read, within `alone`: one of many, which `settled`
/// has on the disk for good.
pub(crate) fn write_over(note: &Path, before: &str, after: &str) -> io::Result<()> {
    let when = fs::metadata(note).ok().and_then(|m| m.modified().ok());
    homed(note)?;
    paths::write_in_order(note, after.as_bytes())?;
    *LAST.lock().unwrap_or_else(|e| e.into_inner()) = Some(note.to_path_buf());
    if let Some(turns) = TURNS.get() {
        (turns.wrote)(note, before, when, after);
    }
    Ok(())
}

/// The last note `write_over` wrote since they were all down.
static LAST: std::sync::Mutex<Option<PathBuf>> = std::sync::Mutex::new(None);

/// Every note `write_over` wrote is on the disk for good: asked once, after the
/// last of them. The disk takes down all it was given by then.
pub(crate) fn settled() {
    let last = LAST.lock().unwrap_or_else(|e| e.into_inner()).take();
    if let Some(file) = last.and_then(|note| fs::File::open(note).ok()) {
        file.sync_all().ok();
    }
}

/// A vault's folders' looks (`folders.json`) as two devices wrote them at once,
/// put together: every folder either gave a look has one, and where both gave
/// one folder a look, the one kept is the same on either device. None where
/// one of the two cannot be read.
pub fn both_looks(a: &[u8], b: &[u8]) -> Option<Vec<u8>> {
    let read = |bytes: &[u8]| serde_json::from_slice::<std::collections::BTreeMap<String, serde_json::Value>>(bytes).ok();
    let (mut all, more) = (read(a)?, read(b)?);
    for (folder, look) in more {
        match all.get(&folder) {
            Some(had) if had.to_string() >= look.to_string() => {}
            _ => {
                all.insert(folder, look);
            }
        }
    }
    let mut text = serde_json::to_string_pretty(&all).ok()?;
    text.push('\n');
    Some(text.into_bytes())
}

/// A name no entry of `dir` has yet: `stem`, then `stem 1`, `stem 2`…
pub(crate) fn free_name(dir: &Path, stem: &str, ext: Option<&str>) -> PathBuf {
    let with = |n: usize| {
        let base = if n == 0 { stem.to_string() } else { format!("{stem} {n}") };
        match ext {
            Some(e) => dir.join(format!("{base}.{e}")),
            None => dir.join(base),
        }
    };
    (0..).map(with).find(|p| !p.exists()).unwrap_or_else(|| with(0))
}

/// A new, empty note in `dir`, named `stem` or the first free name after it.
pub fn new_note(dir: &Path, stem: &str) -> io::Result<PathBuf> {
    fs::create_dir_all(dir)?;
    let path = free_name(dir, &as_name(stem)?, Some(NOTE_EXTS[0]));
    write(&path, "")?;
    Ok(path)
}

/// The note a wikilink to none of them names, made: in the folder the link
/// gives where the vault has it, else at the vault's top, by all of the link.
pub fn new_linked(root: &Path, name: &str) -> io::Result<PathBuf> {
    match name.rsplit_once('/') {
        Some((dir, stem)) if !dir.is_empty() && !stem.trim().is_empty() && root.join(dir).is_dir() => new_note(&root.join(dir), stem),
        _ => new_note(root, name),
    }
}

/// The first name free in `dir` for a new note (`stem`, `stem 1`…) or
/// folder, without making anything: what the window offers to be typed over.
pub fn free_stem(dir: &Path, stem: &str, folder: bool) -> String {
    let path = free_name(dir, stem, (!folder).then_some(NOTE_EXTS[0]));
    if folder { path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default() } else { title(&path) }
}

/// A note or a folder made in `dir` under the name typed for it: a note
/// takes `.md` unless the name has a note's extension. Refused when the
/// name is empty or taken, so nothing is written over.
pub fn create(dir: &Path, name: &str, folder: bool) -> io::Result<PathBuf> {
    let name = &as_name(name)?;
    let path = if folder || is_note(Path::new(name)) { dir.join(name) } else { dir.join(format!("{name}.{}", NOTE_EXTS[0])) };
    if path.exists() {
        return Err(io::Error::new(io::ErrorKind::AlreadyExists, "an entry of that name is there already"));
    }
    if folder {
        fs::create_dir_all(&path)?;
    } else {
        fs::create_dir_all(dir)?;
        write(&path, "")?;
    }
    Ok(path)
}

/// A new folder in `dir`, named `name` or the first free name after it.
pub fn new_folder(dir: &Path, name: &str) -> io::Result<PathBuf> {
    let path = free_name(dir, name, None);
    fs::create_dir_all(&path)?;
    Ok(path)
}

/// The vaults in the container: each folder at its top but dotted
/// ones, by name as the file manager orders them. Nothing in them is read
/// or made.
pub fn vaults_in(folder: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir() && !p.file_name().is_some_and(|n| n.to_string_lossy().starts_with('.'))).collect();
    out.sort_by(|a, b| natural_cmp(&a.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(), &b.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()));
    out
}

/// Whether a folder has a note at its top.
pub fn has_notes(folder: &Path) -> bool {
    fs::read_dir(folder).into_iter().flatten().flatten().any(|e| is_note(&e.path()))
}

/// Whether something can be written in a folder, by its own rights.
pub fn takes_changes(folder: &Path) -> bool {
    writable(folder).is_ok()
}

/// The name of Onyx's folder wherever one is made for it, in any case.
pub const CONTAINER: &str = "onyx";

/// The container meant by a folder chosen for one:
///
/// - iCloud Drive is Onyx's own folder there, which the Finder shows among
///   the others.
/// - A vault is the container it is in, where that is one for certain.
/// - A folder that is a container is itself: named Onyx, or with a vault of
///   Onyx's in it.
/// - Any other with a container named Onyx in it is that one, the folder
///   chosen being the place it is in. A folder of the name that is another
///   thing, a project of that name, is passed by.
/// - Else it is the folder chosen, each folder in it a vault as it is.
pub fn container_meant(chosen: &Path) -> PathBuf {
    meant(chosen, paths::icloud_drive().zip(paths::icloud_library(paths::ONYX_LIBRARY)))
}

fn meant(chosen: &Path, icloud: Option<(PathBuf, PathBuf)>) -> PathBuf {
    let ours = |dir: &Path| own(dir).is_dir();
    let vaults = vaults_in(chosen);
    if let Some((_, library)) = icloud.as_ref().filter(|(drive, _)| drive == chosen) {
        // One whose every folder is Onyx's was made a container in earnest.
        if vaults.is_empty() || !vaults.iter().all(|v| ours(v)) {
            return library.clone();
        }
    }
    if ours(chosen) {
        let around = chosen.parent().filter(|p| called_onyx(p) || icloud.as_ref().is_some_and(|(_, library)| library == p) || vaults_in(p).iter().any(|v| v != chosen && ours(v)));
        return around.unwrap_or(chosen).to_path_buf();
    }
    if called_onyx(chosen) || vaults.iter().any(|v| ours(v)) {
        return chosen.to_path_buf();
    }
    vaults.into_iter().find(|v| called_onyx(v) && holds_vaults(v)).unwrap_or_else(|| chosen.to_path_buf())
}

pub(crate) fn called_onyx(dir: &Path) -> bool {
    dir.file_name().is_some_and(|n| n.eq_ignore_ascii_case(CONTAINER))
}

/// Whether a folder named Onyx is a container: an empty one, one with a
/// vault of Onyx's, or folders alone with notes in one of them or nothing.
fn holds_vaults(dir: &Path) -> bool {
    let vaults = vaults_in(dir);
    if vaults.iter().any(|v| own(v).is_dir()) {
        return true;
    }
    let files = fs::read_dir(dir).into_iter().flatten().flatten().any(|e| !e.file_name().to_string_lossy().starts_with('.') && e.path().is_file());
    if files || dir.join(".git").exists() {
        return false;
    }
    let notes_or_none = |v: &PathBuf| {
        let inside: Vec<PathBuf> = fs::read_dir(v).into_iter().flatten().flatten().filter(|e| !e.file_name().to_string_lossy().starts_with('.')).map(|e| e.path()).collect();
        inside.is_empty() || inside.iter().any(|p| is_note(p) || p.is_dir() && fs::read_dir(p).into_iter().flatten().flatten().any(|e| is_note(&e.path())))
    };
    vaults.is_empty() || vaults.iter().any(notes_or_none)
}

/// A new vault: a folder named `name` in `parent`, made along with the
/// folders above it. The name is refused when empty; a folder of that name that is there already becomes the
/// vault as it is, so a folder synced from elsewhere is not refused, but
/// a file of that name is.
pub fn new_vault(parent: &Path, name: &str) -> io::Result<PathBuf> {
    let name = &as_name(name)?;
    let path = parent.join(name);
    if path.is_file() {
        return Err(io::Error::new(io::ErrorKind::AlreadyExists, "a file of that name is there already"));
    }
    fs::create_dir_all(&path)?;
    Ok(path)
}

/// Where a note or a folder goes by a new name, in place: a note keeps its
/// extension; the name is refused when empty, or when an entry of that name is
/// there already. The links to it follow as it
/// goes (`links::carry`).
pub fn renamed(path: &Path, name: &str) -> io::Result<PathBuf> {
    let name = &as_name(name)?;
    let parent = path.parent().ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "no parent"))?;
    let target = if path.is_dir() {
        parent.join(name)
    } else {
        match path.extension().and_then(|e| e.to_str()) {
            Some(ext) if !name.to_lowercase().ends_with(&format!(".{}", ext.to_lowercase())) => parent.join(format!("{name}.{ext}")),
            _ => parent.join(name),
        }
    };
    if target != path && target.exists() && !same_file_other_case(path, &target) {
        return Err(io::Error::new(io::ErrorKind::AlreadyExists, "an entry of that name is there already"));
    }
    Ok(target)
}

/// A folder no note's link names renamed: a vault itself.
pub fn rename(path: &Path, name: &str) -> io::Result<PathBuf> {
    let target = renamed(path, name)?;
    if target != path {
        fs::rename(path, &target)?;
    }
    Ok(target)
}

/// On a file system that folds case, "note" and "Note" are one file: a
/// rename between the two is allowed.
fn same_file_other_case(a: &Path, b: &Path) -> bool {
    a.parent() == b.parent() && a.file_name().map(|n| n.to_string_lossy().to_lowercase()) == b.file_name().map(|n| n.to_string_lossy().to_lowercase())
}

/// Put a note or a folder in the system's trash, at once and without a
/// sound.
pub fn trash(path: &Path) -> Result<(), String> {
    trashed(path).map(|_| ())
}

/// Put a whole vault in the system's trash. On a Mac the Finder does it, so
/// its Put Back takes the vault to its container again: nothing else can,
/// where a note has ⌘Z. The Finder sounds as it does, and is waited for.
pub fn trash_whole(path: &Path) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    return trash::delete(path).map_err(|e| e.to_string());
    #[cfg(not(target_os = "macos"))]
    trash(path)
}

/// `trash`, and where in the system's trash the thing is, where the system
/// says. On a Mac the file manager's own call and not the Finder's, which
/// was asked through a script for each file, sounded for each, and held the
/// window until it had answered.
#[cfg(target_os = "macos")]
pub(crate) fn trashed(path: &Path) -> Result<Option<PathBuf>, String> {
    system_trash(path)
}

#[cfg(not(any(target_os = "macos", target_os = "ios")))]
pub(crate) fn trashed(path: &Path) -> Result<Option<PathBuf>, String> {
    trash::delete(path).map(|()| None).map_err(|e| e.to_string())
}

#[cfg(any(target_os = "macos", target_os = "ios"))]
fn system_trash(path: &Path) -> Result<Option<PathBuf>, String> {
    use objc2_foundation::{NSFileManager, NSString, NSURL};
    objc2::rc::autoreleasepool(|_| {
        let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
        let mut at = None;
        NSFileManager::defaultManager().trashItemAtURL_resultingItemURL_error(&url, Some(&mut at)).map_err(|e| e.localizedDescription().to_string())?;
        Ok(at.and_then(|u| u.path()).map(|p| PathBuf::from(p.to_string())))
    })
}

/// Put a note or a folder in the system's trash: on an iPhone and an iPad,
/// Recently Deleted in Files. The system has a trash there only for what
/// is in the app's Documents or in iCloud, and says of anything else that
/// its volume has none: what Onyx holds out of a vault (`file_undo`) is
/// under the app's own support folder. Such a thing is moved into
/// Documents first, into a dotted folder of its own, and trashed from
/// there, so it too is in Recently Deleted and never simply gone.
#[cfg(target_os = "ios")]
pub(crate) fn trashed(path: &Path) -> Result<Option<PathBuf>, String> {
    let to_trash = system_trash;
    let refused = match to_trash(path) {
        Ok(at) => return Ok(at),
        Err(why) => why,
    };
    let Some(name) = path.file_name() else { return Err(refused) };
    let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let stage = crate::paths::documents().join(".onyx-leaving").join(format!("{}-{stamp}", std::process::id()));
    fs::create_dir_all(&stage).map_err(|e| e.to_string())?;
    let staged = stage.join(name);
    let done = fs::rename(path, &staged).map_err(|e| e.to_string()).and_then(|()| {
        // Refused again, it goes back where it was: held, not lost.
        to_trash(&staged).inspect_err(|_| {
            let _ = fs::rename(&staged, path);
        })
    });
    let _ = fs::remove_dir(&stage);
    if let Some(parent) = stage.parent() {
        let _ = fs::remove_dir(parent);
    }
    done
}

/// The note a wikilink names, as Obsidian resolves one: `[[Name]]`,
/// `[[folder/Name]]`, with or without the extension, a heading or an
/// alias after `#` or `|` dropped. A bare name is looked for in the
/// link's own folder first, then anywhere in the vault, the shortest
/// path first.
pub fn resolve_link(root: &Path, from: &Path, link: &str) -> Option<PathBuf> {
    resolve_link_with(root, from, link, &mut || std::sync::Arc::new(notes(root)))
}

/// `resolve_link`, the vault's notes from `notes_of`, asked for only when
/// the note is not beside the one linking to it.
pub fn resolve_link_with(root: &Path, from: &Path, link: &str, notes_of: &mut dyn FnMut() -> std::sync::Arc<Vec<PathBuf>>) -> Option<PathBuf> {
    resolve_link_in(root, from, link, notes_of, &|p| p.is_file())
}

fn resolve_link_in(root: &Path, from: &Path, link: &str, notes_of: &mut dyn FnMut() -> std::sync::Arc<Vec<PathBuf>>, there: &dyn Fn(&Path) -> bool) -> Option<PathBuf> {
    let target = named(link, &['#', '|']);
    if target.is_empty() {
        return None;
    }
    let (dir_part, stem) = (target.rsplit_once('/').map(|(d, _)| d), stem_of(link));
    let matches = |p: &Path| self::stem(p).eq_ignore_ascii_case(stem);
    if let Some(dir) = dir_part {
        let base = root.join(dir);
        return NOTE_EXTS.iter().map(|e| base.join(format!("{stem}.{e}"))).find(|p| there(p)).or_else(|| linked_as_typed(root, target, notes_of, there));
    }
    let here = from.parent().unwrap_or(root);
    for ext in NOTE_EXTS {
        let p = here.join(format!("{stem}.{ext}"));
        if there(&p) {
            return Some(p);
        }
    }
    let found = notes_of();
    nearest(found.iter().filter(|p| matches(p))).or_else(|| linked_as_typed(root, target, notes_of, there))
}

/// Of notes of one name the one the shortest path leads to.
fn nearest<'a>(notes: impl Iterator<Item = &'a PathBuf>) -> Option<PathBuf> {
    notes.min_by(|a, b| a.components().count().cmp(&b.components().count()).then_with(|| tree_cmp(a, b))).cloned()
}

/// The note a link names by what a person types, `[[9/12 meeting]]`, where the
/// file has another character in the slash's place (`as_name`): in the folder
/// the front of the link gives, or by the whole of it anywhere in the vault.
fn linked_as_typed(root: &Path, target: &str, notes_of: &mut dyn FnMut() -> std::sync::Arc<Vec<PathBuf>>, there: &dyn Fn(&Path) -> bool) -> Option<PathBuf> {
    if !target.starts_with(DOT.0) && !target.contains(ALIKE.map(|(from, _)| from)) {
        return None;
    }
    let file = |dir: &Path, name: &str| {
        let name = as_name(name).ok()?;
        NOTE_EXTS.iter().map(|e| dir.join(format!("{name}.{e}"))).find(|p| there(p))
    };
    let target = bare(target);
    let parted = target.rmatch_indices('/').filter(|(at, _)| *at > 0).find_map(|(at, _)| file(&root.join(&target[..at]), &target[at + 1..]));
    parted.or_else(|| {
        let name = as_name(target).ok()?;
        nearest(notes_of().iter().filter(|p| stem(p).eq_ignore_ascii_case(&name)))
    })
}

/// Which of two paths the tree has first, so of two notes of one name as deep
/// as each other every list gives the same one.
pub fn tree_cmp(a: &Path, b: &Path) -> Ordering {
    let (a, b): (Vec<_>, Vec<_>) = (a.components().collect(), b.components().collect());
    let same = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let (Some(x), Some(y)) = (a.get(same), b.get(same)) else { return a.len().cmp(&b.len()) };
    // A folder stands before a note.
    let ends = |all: &[std::path::Component]| all.len() == same + 1;
    let (x, y) = (x.as_os_str().to_string_lossy(), y.as_os_str().to_string_lossy());
    ends(&a).cmp(&ends(&b)).then_with(|| natural_cmp(&x, &y)).then_with(|| x.cmp(&y))
}

/// Onyx's own folder at a vault's top: everything Onyx keeps in a vault
/// is in it, and nothing else of Onyx's is anywhere in the vault. Dotted,
/// so it is never a folder of the person's and the tree passes it by as it
/// does `.obsidian`; what is in it is not dotted again.
pub const OWN: &str = ".onyx";

/// The vault's assets folder, in Onyx's own: every note's pictures and
/// files in one place.
pub const ASSETS: &str = "assets";

/// Where the assets were kept before they went into Onyx's own folder,
/// at the vault's top (`gather_assets`).
pub const OLD_ASSETS: &str = ".assets";

pub fn own(root: &Path) -> PathBuf {
    root.join(OWN)
}

pub fn assets(root: &Path) -> PathBuf {
    own(root).join(ASSETS)
}

/// A vault's `.assets` at its top, from before the assets went into
/// `.onyx/assets`, moved there, and every link to what was in it with
/// it: the folder whole where there is no `.onyx/assets` yet, else each
/// file into it under its name or the first free one after it (an older
/// Onyx elsewhere may still put a file in `.assets`). Each note that names
/// one of them is written whole (`relink_as`), but one not on this
/// device yet (`at_hand`), whose links still find the files by their names
/// in the assets folder (`find_file`); then `.assets` goes, once empty.
/// Hands back how many notes were written. Runs off the window's thread.
pub fn gather_assets(root: &Path) -> io::Result<usize> {
    let old = root.join(OLD_ASSETS);
    if !old.is_dir() {
        return Ok(0);
    }
    let new = assets(root);
    let mut moves: Vec<(PathBuf, PathBuf)> = Vec::new();
    if !new.exists() {
        moves.push((old.clone(), new.clone()));
    } else {
        let mut stack = vec![old.clone()];
        while let Some(dir) = stack.pop() {
            for entry in fs::read_dir(&dir)?.flatten() {
                let path = entry.path();
                let name = entry.file_name().to_string_lossy().to_string();
                if path.is_dir() {
                    stack.push(path);
                } else if name != ".DS_Store" && !name.ends_with(".icloud") {
                    let rest = path.strip_prefix(&old).unwrap_or(&path);
                    let dir = new.join(rest.parent().unwrap_or(Path::new("")));
                    moves.push((path.clone(), claim(&dir, &name)?));
                }
            }
        }
    }
    let mut found = Vec::new();
    for note in notes(root).into_iter().filter(|n| at_hand(n)) {
        let Ok(text) = read(&note) else { continue };
        if !text.contains(OLD_ASSETS) {
            continue;
        }
        let edits = relink_as(root, &note, &note, &text, &moves, false);
        if !edits.is_empty() {
            let after = apply_edits(&text, &edits);
            found.push((note, text, after));
        }
    }
    fs::create_dir_all(own(root))?;
    for (from, to) in &moves {
        fs::rename(from, to)?;
    }
    crate::intake::write_relinked(&found);
    // What is left of `.assets` (empty folders, the Finder's own file) goes.
    if old.is_dir() {
        let left = fs::read_dir(&old).into_iter().flatten().flatten().any(|e| {
            let p = e.path();
            p.is_file() && e.file_name() != ".DS_Store" || p.is_dir() && fs::read_dir(&p).into_iter().flatten().flatten().any(|_| true)
        });
        if !left {
            let _ = fs::remove_dir_all(&old);
        }
    }
    Ok(found.len())
}

/// Whether an entry is a folder, or a link to one: known as the folder is
/// read, the disk asked again only for a link.
pub(crate) fn is_dir(entry: &fs::DirEntry) -> bool {
    entry.file_type().is_ok_and(|t| t.is_dir() || t.is_symlink() && entry.path().is_dir())
}

/// Every file in the assets folder, at any depth, but dotted ones, by name in the file manager's order.
pub fn asset_files(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut folders = vec![assets(root)];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
            if entry.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            let path = entry.path();
            if is_dir(&entry) {
                folders.push(path);
            } else {
                out.push(path);
            }
        }
    }
    let name = |p: &PathBuf| p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    out.sort_by(|a, b| natural_cmp(&name(a), &name(b)));
    out
}

/// The file a link or an embed names, a note's or any other: the path as
/// written from the note's folder, then from the vault's top, then a
/// file of that name in the assets folder, at its top, then in the folder of
/// its type and in any other of it, then anywhere in the vault outside a dotted folder, the shortest
/// path first. A heading, a size or an alias after
/// `#`, `?` or `|` is dropped, and `%20` and its like are read. The path
/// comes back with its `..` folded away, so it can be told by where it
/// is: `../.assets/a.png` from a folder is in the assets folder.
pub fn find_file(root: Option<&Path>, from: &Path, link: &str) -> Option<PathBuf> {
    find_file_with(root, from, link, &mut || std::sync::Arc::new(root.map(all_files).unwrap_or_default()))
}

/// Every file of the vault but dotted ones and those in dotted folders,
/// the assets' but for those, as `find_file` looks through them.
pub fn all_files(root: &Path) -> Vec<PathBuf> {
    let mut found = asset_files(root);
    let mut folders = vec![root.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
            if entry.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            let path = entry.path();
            if is_dir(&entry) {
                folders.push(path);
            } else {
                found.push(path);
            }
        }
    }
    found
}

/// `find_file`, the vault's files from `files` (`all_files`), asked for
/// only when the link is not where it says: a caller that asks many times
/// (a note's layout, at every key of a link being typed) keeps the list
/// for a moment rather than walk the vault each time.
pub fn find_file_with(root: Option<&Path>, from: &Path, link: &str, files: &mut dyn FnMut() -> std::sync::Arc<Vec<PathBuf>>) -> Option<PathBuf> {
    find_file_in(root, from, link, files, &|p| p.is_file())
}

fn find_file_in(root: Option<&Path>, from: &Path, link: &str, files: &mut dyn FnMut() -> std::sync::Arc<Vec<PathBuf>>, there: &dyn Fn(&Path) -> bool) -> Option<PathBuf> {
    if link.contains("://") {
        return None;
    }
    let name = decoded(named(link, &['#', '?', '|']));
    if name.is_empty() {
        return None;
    }
    let here = from.parent().map(|p| lexical(&p.join(&name)));
    let top = root.map(|v| lexical(&v.join(&name)));
    if let Some(found) = here.into_iter().chain(top).find(|p| there(p)) {
        return Some(found);
    }
    let root = root?;
    let bare = Path::new(&name).file_name()?.to_os_string();
    let kept = assets(root).join(&bare);
    if there(&kept) {
        return Some(kept);
    }
    // The folder its type has there, and the one of what no note used.
    for shelf in [crate::shelves::Shelf::of_type(Path::new(&bare)), crate::shelves::Shelf::Unused] {
        let kept = shelf.dir(root).join(&bare);
        if there(&kept) {
            return Some(kept);
        }
    }
    let in_assets = assets(root);
    let how = |p: &PathBuf| (!p.starts_with(&in_assets), p.components().count());
    let found = files();
    found.iter().filter(|p| p.file_name() == Some(bare.as_os_str())).min_by(|a, b| how(a).cmp(&how(b)).then_with(|| tree_cmp(a, b))).cloned()
}

/// The vault's files by their names, for a caller that looks up the links of
/// many notes: one that is not where it says is found by its name at once,
/// where `find_file_with` would go through every file for each.
#[derive(Default)]
pub(crate) struct ByName(std::collections::HashMap<std::ffi::OsString, std::sync::Arc<Vec<PathBuf>>>);

impl ByName {
    pub(crate) fn new(root: &Path) -> Self {
        Self::of_files(all_files(root))
    }

    fn of_files(files: impl IntoIterator<Item = PathBuf>) -> Self {
        let mut found: std::collections::HashMap<std::ffi::OsString, Vec<PathBuf>> = Default::default();
        for path in files {
            found.entry(path.file_name().unwrap_or_default().to_os_string()).or_default().push(path);
        }
        Self(found.into_iter().map(|(name, files)| (name, files.into())).collect())
    }

    /// Those of the name a link has, for `find_file_with`.
    pub(crate) fn of(&self, link: &str) -> std::sync::Arc<Vec<PathBuf>> {
        let name = decoded(named(link, &['#', '?', '|']));
        Path::new(&name).file_name().and_then(|n| self.0.get(n)).cloned().unwrap_or_default()
    }
}

/// A vault's files with what tells one by a name, for whoever is asked where
/// many links lead: a file by its name, a note by its title.
#[derive(Default)]
pub struct Named {
    pub files: Vec<PathBuf>,
    names: ByName,
    titles: std::collections::HashMap<String, std::sync::Arc<Vec<PathBuf>>>,
}

impl Named {
    pub fn new(root: &Path) -> Self {
        Self::of(all_files(root))
    }

    pub(crate) fn of(files: Vec<PathBuf>) -> Self {
        let mut titles: std::collections::HashMap<String, Vec<PathBuf>> = Default::default();
        for note in files.iter().filter(|f| is_note(f)) {
            titles.entry(stem(note).to_ascii_lowercase()).or_default().push(note.clone());
        }
        Self { names: ByName::of_files(files.iter().cloned()), titles: titles.into_iter().map(|(t, notes)| (t, notes.into())).collect(), files }
    }
}

/// What a link in `from` leads to: a file, or else a note by its name. The
/// vault's are asked for only when it is not where it says.
pub fn find_named(root: &Path, from: &Path, link: &str, vault: impl Fn() -> std::sync::Arc<Named>) -> Option<PathBuf> {
    find_named_in(root, from, link, true, vault, &|p| p.is_file())
}

/// `find_named`, `there` saying which files there are, and a note looked for by
/// its name only where the link is a wikilink.
pub(crate) fn find_named_in(root: &Path, from: &Path, link: &str, wiki: bool, vault: impl Fn() -> std::sync::Arc<Named>, there: &dyn Fn(&Path) -> bool) -> Option<PathBuf> {
    find_file_in(Some(root), from, link, &mut || vault().names.of(link), there)
        .or_else(|| wiki.then(|| {
            let titled = |name: &str| vault().titles.get(&name.to_ascii_lowercase()).cloned();
            // Or by all of the link, where its slash is in the name.
            resolve_link_in(root, from, link, &mut || titled(stem_of(link)).or_else(|| titled(&as_name(bare(named(link, &['#', '|']))).ok()?)).unwrap_or_default(), there)
        }).flatten())
}

/// The note's name a link has, less its folders and its extension.
fn stem_of(link: &str) -> &str {
    let target = named(link, &['#', '|']);
    bare(target.rsplit_once('/').map_or(target, |(_, s)| s))
}

/// A note's name less its extension.
fn bare(name: &str) -> &str {
    name.strip_suffix(".md").or_else(|| name.strip_suffix(".markdown")).unwrap_or(name)
}

/// What a link names, less what comes after the first of `ends`: a
/// heading, a page, an alias. In a table the bar before an alias is written
/// `\|`, and its backslash is no part of the name.
pub(crate) fn named<'a>(link: &'a str, ends: &[char]) -> &'a str {
    link.split(ends).next().unwrap_or(link).trim().trim_end_matches('\\')
}

/// `%20` and its like, in a link's address.
pub fn decoded(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = (bytes[i] == b'%').then(|| s.get(i + 1..i + 3)).flatten().and_then(|h| u8::from_str_radix(h, 16).ok());
        if let Some(b) = hex {
            out.push(b);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).unwrap_or_else(|_| s.to_string())
}

/// A name in `dir` claimed for `name`: itself, then `stem 1.ext`,
/// `stem 2.ext`…, each tried by making it empty only where nothing is,
/// so two assets coming in at once never take the same name. The folder is
/// made again if it went meanwhile (`shelves::prune`).
pub(crate) fn claim(dir: &Path, name: &str) -> io::Result<PathBuf> {
    fs::create_dir_all(dir)?;
    let p = Path::new(name);
    let stem = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| name.to_string());
    let ext = p.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    for n in 0.. {
        let path = dir.join(if n == 0 { format!("{stem}{ext}") } else { format!("{stem} {n}{ext}") });
        let open = || fs::OpenOptions::new().write(true).create_new(true).open(&path);
        let made = open().or_else(|e| if e.kind() == io::ErrorKind::NotFound { fs::create_dir_all(dir).and_then(|_| open()) } else { Err(e) });
        match made {
            Ok(_) => return Ok(path),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    unreachable!()
}

/// What `write` does into a name `claim` holds: the bytes, or the copy,
/// go to a temp file of its own and are renamed over it; on a failure
/// the claim is let go.
pub(crate) fn fill(path: &Path, write: impl FnOnce(&Path) -> io::Result<()>) -> io::Result<PathBuf> {
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let tmp = path.with_file_name(format!(".{name}.tmp{}", std::process::id()));
    let result = write(&tmp).and_then(|_| fs::rename(&tmp, path));
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
        let _ = fs::remove_file(path);
    }
    result.map(|_| path.to_path_buf())
}

/// Bytes kept as an asset of the vault, a picture pasted, in the folder of
/// its type (`shelves`) under
/// `name` or the first free name after it, written whole. Hands back
/// where it is.
pub fn add_asset(root: &Path, name: &str, bytes: &[u8]) -> io::Result<PathBuf> {
    let path = claim(&crate::shelves::Shelf::of_type(Path::new(name)).dir(root), name)?;
    fill(&path, |tmp| fs::write(tmp, bytes))
}

/// A file brought into the vault as an asset, to be used in a note: one in
/// the vault already is used where it is, but for one no note used, which
/// goes back among its type first so the link is written to where it stays;
/// one from elsewhere is copied into the folder of its type, under its name or the first free name after it,
/// through a temp file and a rename. Hands back where it is.
pub fn copy_asset(root: &Path, from: &Path) -> io::Result<PathBuf> {
    let shelf = crate::shelves::Shelf::of_type(from);
    if from.starts_with(root) {
        // One alone in the folder, with nothing that has to stay beside it.
        if from.parent() != Some(crate::shelves::Shelf::Unused.dir(root).as_path()) {
            return Ok(from.to_path_buf());
        }
        let name = from.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let to = claim(&shelf.dir(root), &name)?;
        return match fs::rename(from, &to) {
            Ok(()) => Ok(to),
            Err(_) => {
                let _ = fs::remove_file(&to);
                Ok(from.to_path_buf())
            }
        };
    }
    let name = from.file_name().ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "no file name"))?.to_string_lossy().to_string();
    let path = claim(&shelf.dir(root), &name)?;
    fill(&path, |tmp| copy_file(from, tmp))
}

/// A file copied, its dates and marks with it but for its lock: a copy of
/// a locked or a read-only file is the vault's own, to be moved, renamed
/// and written as any other (a locked one refuses even the rename that
/// puts it in its place).
pub(crate) fn copy_file(from: &Path, to: &Path) -> io::Result<()> {
    fs::copy(from, to)?;
    #[cfg(any(target_os = "macos", target_os = "ios"))]
    {
        use std::os::unix::ffi::OsStrExt as _;
        let name = std::ffi::CString::new(to.as_os_str().as_bytes())?;
        let mut st: libc::stat = unsafe { std::mem::zeroed() };
        let locked = libc::UF_IMMUTABLE | libc::UF_APPEND;
        // SAFETY: `name` is a C string naming the file just made, and `st`
        // is the struct `lstat` fills.
        if unsafe { libc::lstat(name.as_ptr(), &mut st) != 0 || st.st_flags & locked != 0 && libc::chflags(name.as_ptr(), st.st_flags & !locked) != 0 } {
            return Err(io::Error::last_os_error());
        }
    }
    let mut may = fs::metadata(to)?.permissions();
    if may.readonly() {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            may.set_mode(may.mode() | 0o200);
        }
        #[cfg(not(unix))]
        #[allow(clippy::permissions_set_readonly_false)]
        may.set_readonly(false);
        fs::set_permissions(to, may)?;
    }
    // A Mac and Windows copy a file's day with it; Linux writes today's.
    #[cfg(not(any(target_os = "macos", target_os = "ios", windows)))]
    fs::File::options().write(true).open(to)?.set_modified(fs::metadata(from)?.modified()?)?;
    Ok(())
}

/// The pictures a note draws; any other file is linked to.
pub const PICTURE_EXTS: &[&str] = &["png", "jpg", "jpeg", "gif", "webp", "svg"];

pub fn is_picture(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| PICTURE_EXTS.iter().any(|p| p.eq_ignore_ascii_case(e)))
}

/// Whether a file is a PDF, by its extension.
pub fn is_pdf(path: &Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf"))
}

/// How a note refers to a file of the vault, in standard markdown so any
/// other app reads it: `![name](path)` for a picture or a PDF, which the
/// note shows (a PDF by its first page), `[name](path)` for any other
/// file, the path from the note's folder with each part's spaces and
/// brackets written as `%20` and their like.
pub fn reference(from: &Path, file: &Path) -> String {
    let name = file.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    let name = name.replace('[', "(").replace(']', ")");
    let bang = if is_picture(file) || is_pdf(file) { "!" } else { "" };
    format!("{bang}[{name}]({})", path_from(from, file, encoded))
}

/// The path to `file` from the folder `from` is in, each part written by `part`.
pub(crate) fn path_from(from: &Path, file: &Path, part: fn(&str) -> String) -> String {
    let dir = from.parent().unwrap_or(from);
    let (a, b): (Vec<_>, Vec<_>) = (dir.components().collect(), file.components().collect());
    let same = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let mut parts: Vec<String> = std::iter::repeat_n("..".to_string(), a.len() - same).collect();
    parts.extend(b[same..].iter().map(|c| part(&c.as_os_str().to_string_lossy())));
    parts.join("/")
}

/// Where a path goes under `moves` (each a file or a folder, from and
/// to): itself, or its new place when it is one of them or under one.
pub fn moved_path(path: &Path, moves: &[(PathBuf, PathBuf)]) -> PathBuf {
    for (from, to) in moves {
        if path == from {
            return to.clone();
        }
        if let Ok(rest) = path.strip_prefix(from) {
            return to.join(rest);
        }
    }
    path.to_path_buf()
}

/// The changes, as byte ranges of `text` and what goes there, that keep
/// a note's links going where they went as files Onyx puts in their place move
/// (`moves`), and the note itself from `note` to `moved_note`: a
/// markdown link's or picture's address (in angle brackets or not), a
/// wikilink's or an embed's target (its alias and size kept), an HTML
/// `src` or `href`. Each is written as it was: a bare name stays a bare
/// name, a path stays a path from the note's folder (a wikilink's from
/// the vault's top), what came after `#` or `?` kept, a wikilink to a
/// note without its extension kept so. A link's words that were the old
/// file's name become the new one's. A link is a file's when it finds
/// that file (`find_file`, `resolve_link` for a wikilink to a note), so
/// this runs while the files are still where they were; what a person renames
/// or moves is followed after it has gone (`links`). Only a link that
/// could be one of them is looked up: one whose name is the name of
/// something moved, or any path while the note itself moves. With `paths` a
/// markdown link by the bare name of a file beside the note, which is its path
/// in any other app, is written as a path once the two are in folders of their
/// own (`intake`).
pub(crate) fn relink_as(root: &Path, note: &Path, moved_note: &Path, text: &str, moves: &[(PathBuf, PathBuf)], paths: bool) -> Vec<(std::ops::Range<usize>, String)> {
    Relink::new(root, moves).edits(note, moved_note, text, paths)
}

/// `relink_as` for many notes and the same moves: what is read of what moves
/// and of the vault is read once.
pub(crate) struct Relink<'a> {
    root: &'a Path,
    moves: &'a [(PathBuf, PathBuf)],
    /// The names of everything moved, files under a folder moved too, with
    /// and without their extensions, to know a link that could be one.
    names: std::collections::HashSet<String>,
    /// The files moved by what they are, however a link writes their names
    /// (`uses::same`).
    files: std::collections::HashMap<crate::uses::Id, &'a Path>,
    /// Where each thing moved goes.
    to: std::collections::HashMap<&'a Path, &'a Path>,
    all: std::cell::OnceCell<ByName>,
}

impl<'a> Relink<'a> {
    pub(crate) fn new(root: &'a Path, moves: &'a [(PathBuf, PathBuf)]) -> Self {
        let mut names = std::collections::HashSet::new();
        for (from, _) in moves {
            let mut stack = vec![from.clone()];
            while let Some(p) = stack.pop() {
                if let Some(n) = p.file_name().map(|n| n.to_string_lossy().to_string()) {
                    names.insert(n.to_lowercase());
                    names.insert(stem(&p).to_lowercase());
                }
                if p.is_dir() {
                    stack.extend(fs::read_dir(&p).into_iter().flatten().flatten().map(|e| e.path()));
                }
            }
        }
        let files = moves.iter().filter(|(from, _)| from.is_file()).filter_map(|(from, _)| crate::uses::same(from).map(|id| (id, from.as_path()))).collect();
        let to = moves.iter().map(|(from, to)| (from.as_path(), to.as_path())).collect();
        Relink { root, moves, names, files, to, all: Default::default() }
    }

    pub(crate) fn edits(&self, note: &Path, moved_note: &Path, text: &str, paths: bool) -> Vec<(std::ops::Range<usize>, String)> {
    let (root, moves, names) = (self.root, self.moves, &self.names);
    let note_moves = note != moved_note;
    let stem = |p: &Path| p.file_stem().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
    // What a link goes to, while it may be one of the moved.
    let target = |dest: &str, wiki: bool| -> Option<PathBuf> {
        let bare = named(dest, &['#', '?', '|']);
        if bare.is_empty() || bare.contains("://") || bare.starts_with("mailto:") {
            return None;
        }
        let last = decoded(bare.rsplit('/').next().unwrap_or(bare)).to_lowercase();
        // A name with letters that can be written two ways is looked up.
        if !names.contains(&last) && !(note_moves && bare.contains('/')) && (last.is_ascii() || !last.contains('.')) {
            return None;
        }
        let mut all = || self.all.get_or_init(|| ByName::new(root)).of(bare);
        let found = find_file_with(Some(root), note, bare, &mut all).or_else(|| if wiki { resolve_link(root, note, bare) } else { None })?;
        let found = lexical(&found);
        Some(crate::uses::same(&found).and_then(|id| self.files.get(&id)).map_or(found, |p| p.to_path_buf()))
    };
    // The address that takes the old one's place, its tail kept.
    let readdress = |dest: &str, old: &Path, new: &Path, raw: bool, wiki: bool| -> Option<String> {
        let cut = dest.find(['#', '?']).unwrap_or(dest.len());
        let (path, tail) = dest.split_at(cut);
        let path = path.trim();
        let part: fn(&str) -> String = if raw || wiki { |p| p.to_string() } else { encoded };
        // A wikilink to a note may leave its extension out, and keeps it out.
        let bare_note = wiki && is_note(new) && Path::new(path).extension().is_none();
        let name_of = |p: &Path| if bare_note { stem(p) } else { p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default() };
        let parted = paths && !wiki && old.parent() == note.parent() && new.parent() != moved_note.parent();
        let written = if !path.contains('/') && !parted {
            if old.file_name() == new.file_name() {
                return None;
            }
            part(&name_of(new))
        } else if wiki {
            let rel = new.strip_prefix(root).unwrap_or(new);
            let mut parts: Vec<String> = rel.components().map(|c| part(&c.as_os_str().to_string_lossy())).collect();
            if let Some(last) = parts.last_mut() {
                *last = part(&name_of(new));
            }
            parts.join("/")
        } else {
            path_from(moved_note, new, part)
        };
        (written != path).then(|| format!("{written}{tail}"))
    };
    readdressed(text, &mut |a| {
        let old = target(a.dest, a.wiki)?;
        let new = self.to.get(old.as_path()).map_or_else(|| moved_path(&old, moves), |to| to.to_path_buf());
        if new == old && !note_moves {
            return None;
        }
        let (old_stem, new_stem) = (stem(&old), stem(&new));
        Some(New { to: readdress(a.written, &old, &new, a.angled, a.wiki), words: if old_stem == new_stem { Vec::new() } else { vec![(old_stem, new_stem)] }, ..New::default() })
    })
    }
}

/// A link of a note as `readdressed` finds it.
pub(crate) struct Address<'a> {
    /// What it names, as markdown reads it.
    pub dest: &'a str,
    /// The same as the note has it, its escapes and its `%20` kept.
    pub written: &'a str,
    /// In angle brackets, where a space needs no `%20`.
    pub angled: bool,
    /// `[[a wikilink]]` or an embed.
    pub wiki: bool,
    /// A wikilink that shows its target as its words, and has room to be
    /// given words of its own: no embed, and no row of a table, whose bars
    /// are its cells'.
    pub named: bool,
    /// A picture or an embed, shown in its place.
    pub shown: bool,
    /// It cannot be made words alone (`New::gone`): a reference's address,
    /// and a tag that is no picture.
    pub stays: bool,
    /// Where it stands in the note.
    pub at: usize,
}

/// What takes a link's place.
#[derive(Default)]
pub(crate) struct New {
    /// Its address, or none where it stays as it is written.
    pub to: Option<String>,
    /// Its words, where they were the first of one of these, become the second.
    pub words: Vec<(String, String)>,
    /// A wikilink written as a markdown link to this address, in this name: a
    /// name with a `#` or a bracket in it, which no wikilink can hold.
    pub link: Option<(String, String)>,
    /// It leads nowhere and is a link no more: the words it shows stay, or
    /// with none of its own this name.
    pub gone: Option<String>,
}

impl New {
    pub fn to(address: String) -> Self {
        New { to: Some(address), ..New::default() }
    }

    pub fn gone(name: String) -> Self {
        New { gone: Some(name), ..New::default() }
    }
}

/// A file's name as a note's words, which no mark of it is read as.
fn as_words(name: &str) -> String {
    let mut out = String::new();
    crate::html::escaped(name, &mut out);
    // What opens a list or a heading at a line's start.
    let digits = out.len() - out.trim_start_matches(|c: char| c.is_ascii_digit()).len();
    if digits > 0 && out[digits..].starts_with(['.', ')']) {
        out.insert(digits, '\\');
    } else if out.starts_with(['#', '-', '+']) {
        out.insert(0, '\\');
    }
    out
}

/// Every link, picture, embed and reference of a note that could name a
/// file, and every HTML `src` and `href`, asked of `by`: the changes that
/// put what it hands back in their place, as byte ranges of `text`.
pub(crate) fn readdressed(text: &str, by: &mut dyn FnMut(Address) -> Option<New>) -> Vec<(std::ops::Range<usize>, String)> {
    use pulldown_cmark::Options;
    let options = Options::ENABLE_TABLES | Options::ENABLE_WIKILINKS | Options::ENABLE_FOOTNOTES | Options::ENABLE_YAML_STYLE_METADATA_BLOCKS | Options::ENABLE_MATH;
    let mut edits = Vec::new();
    for part in crate::html::parts(text, options) {
        let start = part.start;
        let mut by = |a: Address| by(Address { at: a.at + start, ..a });
        edits.extend(readdressed_in(&text[part], options, &mut by).into_iter().map(|(r, with)| (r.start + start..r.end + start, with)));
    }
    edits.sort_by_key(|(r, _)| r.start);
    edits.dedup_by(|a, b| a.0 == b.0);
    edits
}

/// `readdressed` for one part of a note (`html::parts`).
fn readdressed_in(text: &str, options: pulldown_cmark::Options, by: &mut dyn FnMut(Address) -> Option<New>) -> Vec<(std::ops::Range<usize>, String)> {
    use pulldown_cmark::{Event, LinkType, Parser, Tag};
    let mut edits = Vec::new();
    // `dest "title"` or `<dest>` at `after`: where the address itself is.
    let address = |after: usize, rest: &str| -> (usize, usize, bool) {
        if let Some(inner) = rest.strip_prefix('<') {
            (after + 1, after + 1 + inner.find('>').unwrap_or(inner.len()), true)
        } else {
            (after, after + rest.find([' ', '\t', '\n', '\r']).unwrap_or(rest.len()), false)
        }
    };
    let parser = Parser::new_ext(text, options);
    // `[name]: dest`, which every `[words][name]` goes by.
    for (_, def) in parser.reference_definitions().iter() {
        let src = &text[def.span.clone()];
        let Some(colon) = src.find("]:") else { continue };
        let after = def.span.start + colon + 2;
        let after = after + text[after..def.span.end].len() - text[after..def.span.end].trim_start().len();
        let (from, to, angled) = address(after, &text[after..def.span.end]);
        if let Some(written) = by(Address { dest: &def.dest, written: &text[from..to], angled, wiki: false, named: false, shown: false, stays: true, at: def.span.start }).and_then(|n| n.to) {
            edits.push((from..to, written));
        }
    }
    for (event, range) in parser.into_offset_iter() {
        match event {
            Event::Start(Tag::Link { link_type, ref dest_url, .. } | Tag::Image { link_type, ref dest_url, .. }) => {
                let src = &text[range.clone()];
                if matches!(link_type, LinkType::WikiLink { .. }) {
                    // `[[target|alias]]`: the target is what follows the brackets' opening.
                    let Some(open) = src.find("[[") else { continue };
                    let from = range.start + open + 2;
                    let to = from + text[from..range.end].find(['|', ']']).unwrap_or(0);
                    // In a table the bar before the alias is written `\|`.
                    let to = if text[from..to].ends_with('\\') { to - 1 } else { to };
                    let dest = dest_url.strip_suffix('\\').unwrap_or(dest_url);
                    let line = text[..from].rfind('\n').map_or(0, |i| i + 1)..text[from..].find('\n').map_or(text.len(), |i| from + i);
                    let named = !src.starts_with('!') && !text[line].contains('|');
                    let shown = src.starts_with('!');
                    let Some(new) = by(Address { dest, written: &text[from..to], angled: true, wiki: true, named, shown, stays: false, at: range.start }) else { continue };
                    let alias = text[to..range.end].find('|').map(|bar| to + bar + 1).filter(|from| *from + 2 < range.end);
                    if let Some((address, name)) = new.link {
                        let words = alias.map(|from| &text[from..range.end - 2]);
                        // A picture's size stays beside its name.
                        let sized = words.is_some_and(|w| w.starts_with(|c: char| c.is_ascii_digit()) && w.chars().all(|c| c.is_ascii_digit() || c == 'x'));
                        let words = match words {
                            Some(size) if shown && sized => format!("{}|{size}", as_words(&name)),
                            Some(words) => words.to_string(),
                            None => as_words(&name),
                        };
                        edits.push((range.clone(), format!("{}[{words}]({address})", if shown { "!" } else { "" })));
                        continue;
                    }
                    if let Some(name) = new.gone {
                        match alias.filter(|_| !shown) {
                            Some(words) => edits.extend([(range.start..words, String::new()), (range.end - 2..range.end, String::new())]),
                            None => edits.push((range.clone(), as_words(&name))),
                        }
                    } else {
                        if let Some(written) = new.to {
                            edits.push((from..to, written));
                        }
                        // Words of its own that were the old name are the new one.
                        if let Some(words) = alias.filter(|_| !shown).map(|from| from..range.end - 2) {
                            if let Some((_, now)) = new.words.iter().find(|(was, _)| text[words.clone()] == **was) {
                                edits.push((words, now.clone()));
                            }
                        }
                    }
                    continue;
                }
                if !matches!(link_type, LinkType::Inline) {
                    continue;
                }
                // `[words](dest "title")`: the address after the last `](`.
                let Some(close) = src.rfind("](") else { continue };
                let after = range.start + close + 2;
                let (from, to, angled) = address(after, &text[after..range.end.saturating_sub(1)]);
                let shown = src.starts_with('!');
                let Some(new) = by(Address { dest: dest_url, written: &text[from..to], angled, wiki: false, named: false, shown, stays: false, at: range.start }) else { continue };
                let words_from = range.start + src.find('[').map_or(0, |i| i + 1);
                let words_to = range.start + close;
                if let Some(name) = new.gone {
                    // A picture's words less its size, `alt|300`.
                    let words = text.get(words_from..words_to).unwrap_or("");
                    let words = if shown { words.split('|').next().unwrap_or(words) } else { words };
                    if words.trim().is_empty() {
                        edits.push((range.clone(), as_words(&name)));
                    } else {
                        edits.extend([(range.start..words_from, String::new()), (words_from + words.len()..range.end, String::new())]);
                    }
                    continue;
                }
                if let Some(written) = new.to {
                    edits.push((from..to, written));
                }
                // Words that named the file name the new one.
                if let Some((_, now)) = new.words.iter().find(|(was, _)| words_from <= words_to && text[words_from..words_to] == **was) {
                    edits.push((words_from..words_to, now.replace('[', "(").replace(']', ")")));
                }
            }
            Event::Start(Tag::MetadataBlock(_)) => edits.extend(readdressed_in_properties(text, range, by)),
            Event::Html(ref html) | Event::InlineHtml(ref html) => {
                for attr in ["src=", "href="] {
                    let mut at = 0;
                    while let Some(i) = html[at..].find(attr) {
                        let q = at + i + attr.len();
                        at = q;
                        let Some(quote) = html[q..].chars().next().filter(|c| *c == '"' || *c == '\'') else { continue };
                        let Some(end) = html[q + 1..].find(quote) else { continue };
                        let dest = &html[q + 1..q + 1 + end];
                        // The tag it is in, the whole of it. The event's text
                        // is the source's, at its range.
                        let tag = html[..q].rfind('<').unwrap_or(q)..html[q + 1 + end..].find('>').map_or(html.len(), |e| q + 1 + end + e + 1);
                        let shown = html[tag.clone()].to_ascii_lowercase().starts_with("<img");
                        match by(Address { dest: &crate::html::entities(dest), written: dest, angled: false, wiki: false, named: false, shown, stays: !shown, at: range.start + tag.start }) {
                            Some(New { gone: Some(name), .. }) => edits.push((range.start + tag.start..range.start + tag.end, as_words(&name))),
                            Some(New { to: Some(written), .. }) => {
                                let from = range.start + q + 1;
                                edits.push((from..from + end, written.replace(quote, if quote == '"' { "%22" } else { "%27" })));
                            }
                            _ => {}
                        }
                        at = q + 1 + end;
                    }
                }
            }
            _ => {}
        }
    }
    edits
}

/// `readdressed` for a note's properties, the YAML at its top, whose links are
/// wikilinks in a value: `related: "[[Note]]"`. The quotes round one say how
/// its name is written.
fn readdressed_in_properties(text: &str, block: std::ops::Range<usize>, by: &mut dyn FnMut(Address) -> Option<New>) -> Vec<(std::ops::Range<usize>, String)> {
    let mut edits = Vec::new();
    let mut start = block.start;
    for line in text[block].split_inclusive('\n') {
        let line_at = start;
        start += line.len();
        if line.trim_start().starts_with('#') {
            continue;
        }
        let mut at = 0;
        while let Some(open) = line[at..].find("[[").map(|i| at + i) {
            let Some(end) = line[open + 2..].find("]]").map(|i| open + 2 + i) else { break };
            at = end + 2;
            // In whose quotes it stands, those before it in the line read through.
            let (mut quote, mut last) = (None, ':');
            let mut before = line[..open].chars();
            while let Some(c) = before.next() {
                match (quote, c) {
                    (Some('"'), '\\') => drop(before.next()),
                    (Some(q), c) if q == c => quote = None,
                    // A quote opens a value; an apostrophe in one opens nothing.
                    (None, '"' | '\'') if ":-,[{".contains(last) => quote = Some(c),
                    _ => {}
                }
                if !c.is_whitespace() {
                    last = c;
                }
            }
            let plain = |s: &str| match quote {
                Some('"') => s.replace("\\\"", "\"").replace("\\\\", "\\"),
                Some(_) => s.replace("''", "'"),
                None => s.to_string(),
            };
            let quoted = |s: &str| match quote {
                Some('"') => s.replace('\\', "\\\\").replace('"', "\\\""),
                Some(_) => s.replace('\'', "''"),
                None => s.to_string(),
            };
            let bar = line[open + 2..end].find('|').map(|i| open + 2 + i);
            let to = bar.unwrap_or(end);
            let name = plain(&line[open + 2..to]);
            let Some(new) = by(Address { dest: &name, written: &name, angled: true, wiki: true, named: bar.is_none(), shown: false, stays: true, at: line_at + open }) else { continue };
            if let Some(written) = new.to {
                edits.push((line_at + open + 2..line_at + to, quoted(&written)));
            }
            if let Some((bar, (_, now))) = bar.and_then(|bar| Some((bar, new.words.iter().find(|(was, _)| plain(&line[bar + 1..end]) == *was)?))) {
                edits.push((line_at + bar + 1..line_at + end, quoted(now)));
            }
        }
    }
    edits
}

/// The moves that take files and folders into `into`, each keeping its name:
/// but those already there, a folder into itself, and an item inside another
/// moved with it; a name taken there refuses them all. `links::carry` makes
/// them.
pub fn planned_moves(items: &[PathBuf], into: &Path) -> io::Result<Vec<(PathBuf, PathBuf)>> {
    let mut moves = Vec::new();
    for item in items {
        if item.parent() == Some(into) || into.starts_with(item) || items.iter().any(|other| other != item && item.starts_with(other)) {
            continue;
        }
        let Some(name) = item.file_name() else { continue };
        let to = into.join(name);
        if to.exists() {
            return Err(io::Error::new(io::ErrorKind::AlreadyExists, format!("{} is there already", name.to_string_lossy())));
        }
        moves.push((item.clone(), to));
    }
    Ok(moves)
}

/// `edits` made to `text`, each a byte range of it.
pub fn apply_edits(text: &str, edits: &[(std::ops::Range<usize>, String)]) -> String {
    let mut out = text.to_string();
    for (range, with) in edits.iter().rev() {
        out.replace_range(range.clone(), with);
    }
    out
}

/// A path with its `.` and `..` worked out by its words alone, as a
/// link's path from a note's folder is read, so it can be compared with
/// a path that never went up and down.
pub(crate) fn lexical(path: &Path) -> PathBuf {
    use std::path::Component;
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// Where an asset goes by a new name: beside itself, keeping its
/// extension, refused when empty, an extension alone, or taken.
pub fn asset_renamed(path: &Path, name: &str) -> io::Result<PathBuf> {
    let parent = path.parent().ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "no parent"))?;
    if path.extension().is_some_and(|e| name.trim().strip_prefix('.').is_some_and(|n| n.eq_ignore_ascii_case(&e.to_string_lossy()))) {
        return Err(no_name());
    }
    let name = &as_name(name)?;
    let new = match path.extension().and_then(|e| e.to_str()) {
        Some(ext) if !name.to_lowercase().ends_with(&format!(".{}", ext.to_lowercase())) => parent.join(format!("{name}.{ext}")),
        _ => parent.join(name),
    };
    if new != path && new.exists() && !same_file_other_case(path, &new) {
        return Err(io::Error::new(io::ErrorKind::AlreadyExists, "an entry of that name is there already"));
    }
    Ok(new)
}

#[cfg(unix)]
pub(crate) fn writable(folder: &Path) -> io::Result<()> {
    use std::os::unix::ffi::OsStrExt as _;
    let name = std::ffi::CString::new(folder.as_os_str().as_bytes())?;
    // SAFETY: a string that ends, and asked only while it lives.
    if unsafe { libc::access(name.as_ptr(), libc::W_OK) } == 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
}

#[cfg(not(unix))]
pub(crate) fn writable(_: &Path) -> io::Result<()> {
    Ok(())
}

/// A part of a link's path with what markdown would misread written as
/// `%20` and its like; every other character stays as it is.
pub(crate) fn encoded(part: &str) -> String {
    let mut out = String::with_capacity(part.len());
    for c in part.chars() {
        match c {
            ' ' | '(' | ')' | '<' | '>' | '[' | ']' | '%' | '#' | '?' | '|' | '\\' | '`' => out.push_str(&format!("%{:02X}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

/// The watcher `watch` hands back; it watches for as long as it is kept.
#[cfg(not(target_os = "ios"))]
pub type Watcher = notify::RecommendedWatcher;
/// On an iPhone and an iPad, Onyx's own (`watch.rs`).
#[cfg(target_os = "ios")]
pub type Watcher = crate::watch::Watcher;

/// Every folder watched looked at again, for a change the watcher cannot
/// hear: a note another app wrote in place while Onyx was not in front
/// (`watch.rs`). Nothing where the system's watcher hears every write.
pub fn look_again(watcher: &Watcher) {
    #[cfg(target_os = "ios")]
    watcher.look();
    #[cfg(not(target_os = "ios"))]
    let _ = watcher;
}

/// The vault watched: `on_change` is called, on the watcher's own
/// thread, with the paths that changed. The watcher is handed back and
/// watches for as long as it is kept.
/// A change that changes no file's words and no folder's entries: a read,
/// or a file's times, rights or extended attributes, which iCloud and
/// Spotlight touch all day. A change of the words is a change of data too.
#[cfg(not(target_os = "ios"))]
fn quiet(kind: &notify::EventKind) -> bool {
    matches!(kind, notify::EventKind::Access(_) | notify::EventKind::Modify(notify::event::ModifyKind::Metadata(_)))
}

#[cfg(target_os = "ios")]
pub fn watch(root: &Path, on_change: impl Fn(Vec<PathBuf>) + Send + 'static) -> Result<Watcher, String> {
    crate::watch::watch(root, true, on_change)
}

#[cfg(not(target_os = "ios"))]
pub fn watch(root: &Path, on_change: impl Fn(Vec<PathBuf>) + Send + 'static) -> Result<Watcher, String> {
    use notify::Watcher as _;
    let mut watcher = notify::recommended_watcher(move |res: Result<notify::Event, notify::Error>| {
        if let Ok(ev) = res {
            if quiet(&ev.kind) {
                return;
            }
            on_change(ev.paths);
        }
    })
    .map_err(|e| e.to_string())?;
    watcher.watch(root, notify::RecursiveMode::Recursive).map_err(|e| e.to_string())?;
    Ok(watcher)
}

/// One folder watched, not what is inside its folders: where a note
/// outside any vault lives (the menu bar note's), which may be a folder
/// as big as the home folder. A note is written by a rename (`write`),
/// which the system reports as a change of the folder, so the note's own
/// file is not enough to watch.
#[cfg(target_os = "ios")]
pub fn watch_folder(dir: &Path, on_change: impl Fn(Vec<PathBuf>) + Send + 'static) -> Result<Watcher, String> {
    crate::watch::watch(dir, false, on_change)
}

#[cfg(not(target_os = "ios"))]
pub fn watch_folder(dir: &Path, on_change: impl Fn(Vec<PathBuf>) + Send + 'static) -> Result<Watcher, String> {
    use notify::Watcher as _;
    let mut watcher = notify::recommended_watcher(move |res: Result<notify::Event, notify::Error>| {
        if let Ok(ev) = res {
            if quiet(&ev.kind) {
                return;
            }
            on_change(ev.paths);
        }
    })
    .map_err(|e| e.to_string())?;
    watcher.watch(dir, notify::RecursiveMode::NonRecursive).map_err(|e| e.to_string())?;
    Ok(watcher)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_container_meant_by_the_folder_chosen() {
        let dir = tempfile::tempdir().unwrap();
        let at = |p: &str| dir.path().join(p);
        let make = |files: &[&str]| {
            for f in files {
                fs::create_dir_all(at(f).parent().unwrap()).unwrap();
                fs::write(at(f), "").unwrap();
            }
        };
        make(&[
            // iCloud Drive as it is on the disk, Onyx's folder beside it.
            "drive/Photos/a.png",
            "drive/Work/Plan.md",
            "library/Notes/.onyx/folders.json",
            "docs/Onyx/Notes/.onyx/folders.json",
            "docs/taxes/2024.pdf",
            // Vaults Onyx has kept nothing in yet, and an empty one.
            "plain/onyx/Notes/Trips/Rome.md",
            // Projects of the name.
            "code/onyx/Cargo.toml",
            "code/onyx/docs/window.md",
            "src/onyx/src/main.rs",
            // A container by its vaults, with a folder of the name in it.
            "mine/Notes/.onyx/folders.json",
            "mine/onyx/Old/a.md",
            "alone/Notes/.onyx/folders.json",
            "bare/Notes/a.md",
        ]);
        fs::create_dir_all(at("new/Onyx")).unwrap();
        fs::create_dir_all(at("fresh/onyx/Notes")).unwrap();
        let icloud = Some((at("drive"), at("library")));
        let go = |p: &str| meant(&at(p), icloud.clone()).strip_prefix(dir.path()).unwrap().to_string_lossy().replace('\\', "/");
        assert_eq!(go("drive"), "library", "the Onyx shown in iCloud Drive");
        assert_eq!(go("drive/Work"), "drive/Work");
        assert_eq!(go("library"), "library");
        assert_eq!(go("library/Notes"), "library", "a vault is the container it is in");
        assert_eq!(go("docs"), "docs/Onyx");
        assert_eq!(go("docs/Onyx"), "docs/Onyx");
        assert_eq!(go("docs/Onyx/Notes"), "docs/Onyx");
        assert_eq!(go("plain"), "plain/onyx");
        assert_eq!(go("new"), "new/Onyx");
        assert_eq!(go("fresh"), "fresh/onyx");
        assert_eq!(go("code"), "code", "a project is no container");
        assert_eq!(go("src"), "src");
        assert_eq!(go("mine"), "mine", "it is a container itself");
        assert_eq!(go("alone/Notes"), "alone/Notes", "nothing says its folder is a container");
        assert_eq!(go("bare"), "bare", "a folder of vaults of any app's");
        assert_eq!(meant(&at("drive"), None), at("drive"), "where Onyx has no folder in iCloud");
    }
}
/// The folder a file's tab stands under: a note's own, and for an asset the
/// assets' folder, whichever of its folders it is in.
pub fn tab_folder(path: &Path) -> PathBuf {
    let assets = Path::new(OWN).join(ASSETS);
    path.ancestors().skip(1).find(|a| a.ends_with(&assets)).or(path.parent()).map(Path::to_path_buf).unwrap_or_default()
}
