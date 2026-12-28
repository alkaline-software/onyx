//! The assets' own folders, each a category of the assets' list by its
//! lowercase name: `pictures`, `pdf`, `tables`, and `unused` for the files
//! of any type that nothing uses. The notes' folders are the person's, made
//! and named as they like; these are Onyx's, made and kept by it, so what the
//! list shows and what the file manager shows are the same, file for file.
//!
//! `plan` finds what is not in its place, and the moves are made as a loose
//! file's are (`intake`): every link in every note follows, nothing is
//! written over, and a name taken gives the first free one after it.
//!
//! - **There are no other folders.** A file stands at the top of its own, what
//!   is in a folder someone made there is put where it belongs, and that
//!   folder goes once it is empty (`prune`).
//! - **But a page and what it draws stay together.** A web page finds its
//!   pictures, and a paper its figures, by their paths from itself: they go
//!   as one, with the folders between them, where the page goes.
//! - **Unused is said with care**, since people delete by it. A file is used
//!   when a note leads to it by the rules of Show in Note (`uses`), or when
//!   another of the assets names it. While any note's words are not on this
//!   device nothing is moved at all: a link in it could not follow.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use crate::intake::{files_under, left_whole, passed_by, Done};
use crate::preview::FileType;
use crate::uses::{led_to, same, stands, Linked};
use crate::vault::{self, assets, claim, lexical};

/// A category of the assets: a type of file, or the files nothing uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Shelf {
    Of(FileType),
    Unused,
}

impl Shelf {
    /// Every one, in the list's order.
    pub fn all() -> impl Iterator<Item = Shelf> {
        FileType::ALL.into_iter().map(Shelf::Of).chain([Shelf::Unused])
    }

    /// A file's by its type.
    pub fn of_type(path: &Path) -> Shelf {
        Shelf::Of(FileType::of(path))
    }

    /// The category a file stands in: the folder it is in, or, until it has
    /// been put in one, its type's.
    pub fn of(root: &Path, path: &Path) -> Shelf {
        standing(&assets(root), path).unwrap_or_else(|| Shelf::of_type(path))
    }

    /// Its folder's name, the same in every language.
    pub fn folder(self) -> &'static str {
        match self {
            Shelf::Of(of) => match of {
                FileType::Picture => "pictures",
                FileType::Pdf => "pdf",
                FileType::Word => "word",
                FileType::PowerPoint => "powerpoint",
                FileType::Table => "tables",
                FileType::Markdown => "markdown",
                FileType::Text => "text",
                FileType::Ebook => "ebooks",
                FileType::Html => "html",
                FileType::Code => "code",
                FileType::Audio => "audio",
                FileType::Video => "video",
                FileType::Archive => "archives",
                FileType::Other => "other",
            },
            Shelf::Unused => "unused",
        }
    }

    pub fn dir(self, root: &Path) -> PathBuf {
        assets(root).join(self.folder())
    }
}

/// The category whose folder a file is in, at any depth of it.
fn standing(assets: &Path, path: &Path) -> Option<Shelf> {
    let mut parts = path.strip_prefix(assets).ok()?.components();
    let first = parts.next()?.as_os_str().to_str()?;
    parts.next()?;
    Shelf::all().find(|s| s.folder() == first)
}

/// A file changed this lately may still be being written or brought in.
pub const STILL: Duration = Duration::from_secs(2);
/// How long a file that came to a vault other devices write too is given for
/// the note that uses it to come after it, before it is one nothing uses.
pub const PATIENT: Duration = Duration::from_secs(120);
/// The most of a page that is read for the names in it.
const PAGE_MOST: u64 = 1 << 20;

fn ext_of(path: &Path) -> String {
    path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

/// Whether a file finds others by their paths from itself, so that moved
/// without them it would lose them.
fn is_page(path: &Path) -> bool {
    matches!(FileType::of(path), FileType::Markdown | FileType::Html) || matches!(ext_of(path).as_str(), "tex" | "typ" | "css")
}

/// Which of some files that go as one is the page: a web page before a
/// paper, and either before its stylesheet and its pictures.
fn rank(path: &Path) -> usize {
    match FileType::of(path) {
        FileType::Html => 0,
        FileType::Markdown => 1,
        _ if !is_page(path) => 4,
        _ if ext_of(path) == "css" => 3,
        _ => 2,
    }
}

/// Whether a file can name others at all: a page, a script its data, a
/// canvas what is on it.
fn names_others(path: &Path) -> bool {
    is_page(path) || FileType::of(path) == FileType::Code || matches!(ext_of(path).as_str(), "canvas" | "svg")
}

/// Every name or path in a text that could be a file's, as it is written:
/// what stands in quotes or brackets, and each word. `bare` keeps those with
/// no extension, which LaTeX leaves out.
fn names_in(text: &str, bare: bool) -> Vec<String> {
    let mut out: HashSet<String> = HashSet::new();
    let mut take = |name: &str| {
        let name = name.split(['#', '?']).next().unwrap_or(name).trim().trim_end_matches(['.', ',', ':', '!', '\\']);
        if name.is_empty() || name.len() > 300 || name.contains("://") || !(bare || name.contains('.')) {
            return;
        }
        for name in [name.to_string(), vault::decoded(name), crate::html::entities(name)] {
            out.insert(name);
        }
    };
    for piece in text.split(['"', '\'', '`', '(', ')', '<', '>', '[', ']', '{', '}', '=', ';', '|', ',', '\n', '\r', '\t']) {
        take(piece);
        piece.split(' ').for_each(&mut take);
    }
    out.into_iter().collect()
}

/// Files that go as one, found by joining them two at a time.
struct Joined(Vec<usize>);

impl Joined {
    fn top(&mut self, i: usize) -> usize {
        let mut top = i;
        while self.0[top] != top {
            self.0[top] = self.0[self.0[top]];
            top = self.0[top];
        }
        top
    }

    fn join(&mut self, a: usize, b: usize) {
        let (a, b) = (self.top(a), self.top(b));
        self.0[a.max(b)] = a.min(b);
    }
}

/// Files of the assets that go as one, and where they belong.
struct Group {
    files: Vec<PathBuf>,
    /// The page among them, by which the rest go.
    lead: PathBuf,
    want: Shelf,
    placed: bool,
}

/// Every asset, with what goes with it and where it belongs. None where a
/// note's words are not on this device.
fn sorted(root: &Path, held: &HashMap<PathBuf, String>, linked: &mut Linked) -> Option<Vec<Group>> {
    let top = assets(root);
    let mut files = Vec::new();
    files_under(&top, &mut files);
    files.sort();
    if files.is_empty() {
        return Some(Vec::new());
    }
    let led = led_to(root, held, linked)?;

    let at: HashMap<&Path, usize> = files.iter().enumerate().map(|(i, p)| (p.as_path(), i)).collect();
    let mut called: HashMap<String, Vec<usize>> = HashMap::new();
    let mut unsaid: HashMap<PathBuf, Vec<usize>> = HashMap::new();
    for (i, p) in files.iter().enumerate() {
        called.entry(p.file_name().unwrap_or_default().to_string_lossy().to_lowercase()).or_default().push(i);
        unsaid.entry(p.with_extension("")).or_default().push(i);
    }
    let stands_in: Vec<Option<Shelf>> = files.iter().map(|p| standing(&top, p)).collect();

    // What each page names: what it needs beside it is joined to it, and
    // anything else it names is in use.
    let mut joined = Joined((0..files.len()).collect());
    let mut named: Vec<(usize, usize)> = Vec::new();
    let before = std::mem::take(&mut linked.pages);
    for (i, page) in files.iter().enumerate().filter(|(_, p)| names_others(p)) {
        let (when, size) = stands(page);
        if size > PAGE_MOST || !vault::at_hand(page) {
            continue;
        }
        let paper = ext_of(page) == "tex";
        let names = match before.get(page).filter(|k| when.is_some() && k.0 == when && k.1 == size) {
            Some(k) => k.2.clone(),
            None => match fs::read(page) {
                Ok(bytes) => names_in(&String::from_utf8_lossy(&bytes), paper),
                Err(_) => continue,
            },
        };
        let dir = page.parent().unwrap_or(&top);
        for name in &names {
            let there = lexical(&dir.join(name));
            let by_path = at.get(there.as_path()).copied().into_iter().chain(unsaid.get(&there).filter(|_| paper).into_iter().flatten().copied());
            for j in by_path.filter(|j| *j != i) {
                if is_page(page) && stands_in[i] == stands_in[j] {
                    joined.join(i, j);
                } else {
                    named.push((i, j));
                }
            }
            let last = name.rsplit(['/', '\\']).next().unwrap_or(name).to_lowercase();
            named.extend(called.get(&last).into_iter().flatten().filter(|j| **j != i).map(|j| (i, *j)));
        }
        linked.pages.insert(page.clone(), (when, size, names));
    }

    let mut groups: HashMap<usize, Vec<usize>> = HashMap::new();
    for i in 0..files.len() {
        groups.entry(joined.top(i)).or_default().push(i);
    }
    let mut used: HashSet<usize> = (0..files.len()).filter(|i| same(&files[*i]).is_some_and(|id| led.contains(&id))).map(|i| joined.top(i)).collect();
    for (by, of) in named {
        let (by, of) = (joined.top(by), joined.top(of));
        if by != of {
            used.insert(of);
        }
    }

    let mut order: Vec<(usize, Vec<usize>)> = groups.into_iter().collect();
    order.sort();
    let sorted = order.into_iter().map(|(key, group)| {
        // A page goes by its own type, and so does what goes with it.
        let lead = group.iter().copied().min_by_key(|i| rank(&files[*i])).unwrap_or(key);
        let want = if used.contains(&key) { Shelf::of_type(&files[lead]) } else { Shelf::Unused };
        let placed = if group.len() == 1 { files[key].parent() == Some(want.dir(root).as_path()) } else { stands_in[key] == Some(want) };
        Group { files: group.iter().map(|i| files[*i].clone()).collect(), lead: files[lead].clone(), want, placed }
    });
    Some(sorted.collect())
}

/// What `plan` found.
#[derive(Debug, Default)]
pub struct Plan {
    /// Each file out of its place and the place claimed for it
    /// (`intake::tidy` makes the moves).
    pub done: Done,
    /// A file passed by because it changed a moment ago: to be looked at
    /// again.
    pub soon: bool,
}

/// Every asset that is not where it belongs, and where that is. `held` is
/// the text of the notes open with changes; `skip` files that could not be
/// moved before; `still` how long one has to have stood unchanged (`STILL`).
/// None where a note's words are not on this device.
pub fn plan(root: &Path, held: &HashMap<PathBuf, String>, linked: &mut Linked, skip: &HashSet<PathBuf>, still: Duration) -> Option<Plan> {
    let top = assets(root);
    let mut plan = Plan::default();
    linked.placed.clear();
    linked.passed = false;
    if !top.is_dir() {
        return Some(plan);
    }
    lowercase(&top);
    for Group { files, lead, want, placed } in sorted(root, held, linked)? {
        if placed {
            linked.placed.extend(files);
            continue;
        }
        if files.iter().any(|f| skip.contains(f)) {
            continue;
        }
        if files.iter().any(|f| changing(f, still)) {
            plan.soon = true;
            continue;
        }
        // Another device's note may be on its way: moved here and back, it
        // would go to and fro on both.
        if want == Shelf::Unused && linked.shared && files.iter().any(|f| just(f, PATIENT)) {
            linked.passed = true;
            continue;
        }
        let dir = want.dir(root);
        let claimed = match files.as_slice() {
            [one] => claim(&dir, &one.file_name().unwrap_or_default().to_string_lossy()).map(|to| vec![to]),
            many => together(&top, &dir, &lead, many.iter().map(PathBuf::as_path).collect()),
        };
        match claimed {
            Ok(to) => plan.done.moves.extend(files.into_iter().zip(to)),
            Err(e) => plan.done.failed.push((lead, e.to_string())),
        }
    }
    Some(plan)
}

/// What stands in `unused` and nothing uses as it is asked, each a file or a
/// folder there: what Move All to Trash takes. A link written a moment ago, or
/// in a note another device wrote, keeps its file though it has not gone back
/// to its type's folder yet. None where a note's words are not on this device.
pub fn unused(root: &Path, held: &HashMap<PathBuf, String>, linked: &mut Linked) -> Option<Vec<PathBuf>> {
    let dir = Shelf::Unused.dir(root);
    let mut kept: HashSet<PathBuf> = HashSet::new();
    let mut out: BTreeSet<PathBuf> = BTreeSet::new();
    for group in sorted(root, held, linked)? {
        for file in group.files {
            let Some(first) = file.strip_prefix(&dir).ok().and_then(|r| r.components().next()) else { continue };
            let one = dir.join(first);
            if group.want != Shelf::Unused {
                kept.insert(one);
            } else {
                out.insert(one);
            }
        }
    }
    Some(out.into_iter().filter(|p| !kept.contains(p)).collect())
}

/// Whether what changed on the disk can put an asset out of its place, so
/// that the assets are to be looked over: one that came or went, a page that
/// may draw others than it did, a folder, or a note that links to something
/// else. A picture drawn over, a table written again and a save of words
/// alone are none of these.
pub fn stirred(root: &Path, changed: &[PathBuf], linked: &mut Linked) -> bool {
    let mut notes = Vec::new();
    for path in changed {
        if path.starts_with(assets(root)) {
            if touches(root, path) && (names_others(path) || !linked.placed.contains(path) || !path.is_file()) {
                return true;
            }
            continue;
        }
        let Ok(rest) = path.strip_prefix(root) else { continue };
        if rest.components().any(|c| c.as_os_str().to_string_lossy().starts_with('.')) {
            continue;
        }
        if vault::is_note(path) {
            notes.push(path.clone());
        } else if path.is_dir() || (!path.exists() && path.extension().is_none()) {
            // A folder that came or went may hold any of them.
            return true;
        }
    }
    !notes.is_empty() && linked.changed(&notes)
}

/// Places claimed in `dir` for files that stay as they stand to one
/// another: by the paths they have, less the folder of the category they
/// leave, or under a folder by the page's name where one of those is taken.
fn together(top: &Path, dir: &Path, page: &Path, files: Vec<&Path>) -> std::io::Result<Vec<PathBuf>> {
    let from = standing(top, page).map_or_else(|| top.to_path_buf(), |s| top.join(s.folder()));
    let rels: Vec<&Path> = files.iter().map(|f| f.strip_prefix(&from).unwrap_or(f)).collect();
    let mut base = dir.to_path_buf();
    let mut n = 0;
    while rels.iter().any(|r| base.join(r).symlink_metadata().is_ok()) {
        let stem = vault::title(page);
        base = dir.join(if n == 0 { stem } else { format!("{stem} {n}") });
        n += 1;
    }
    let mut to: Vec<PathBuf> = Vec::new();
    for rel in rels {
        let path = base.join(rel);
        let made = path.parent().map_or(Ok(()), fs::create_dir_all).and_then(|_| fs::OpenOptions::new().write(true).create_new(true).open(&path));
        if let Err(e) = made {
            for p in to {
                let _ = fs::remove_file(p);
            }
            return Err(e);
        }
        to.push(path);
    }
    Ok(to)
}

/// Whether a file or a folder changed within `still`, or was put where it is.
fn just(path: &Path, still: Duration) -> bool {
    let Ok(meta) = fs::metadata(path) else { return true };
    let mut last = meta.modified().ok();
    #[cfg(unix)]
    {
        // When it was put there, whatever day it says it was written.
        use std::os::unix::fs::MetadataExt as _;
        last = last.max(u64::try_from(meta.ctime()).ok().map(|s| SystemTime::UNIX_EPOCH + Duration::from_secs(s)));
    }
    last.is_some_and(|at| SystemTime::now().duration_since(at).is_ok_and(|d| d < still))
}

/// Whether a file may still be on its way: changed a moment ago, or an
/// empty place claimed for one being copied (`vault::fill`).
fn changing(path: &Path, still: Duration) -> bool {
    if just(path, still) {
        return true;
    }
    let name = format!(".{}.tmp", path.file_name().unwrap_or_default().to_string_lossy());
    fs::metadata(path).is_ok_and(|m| m.len() == 0) && path.parent().and_then(|d| fs::read_dir(d).ok()).is_some_and(|d| d.flatten().any(|e| e.file_name().to_string_lossy().starts_with(&name)))
}

/// A folder with a category's name in other capitals is that folder on a
/// disk that does not tell them apart, and takes its name as it is written
/// here. On one that does, its files are moved as any others.
fn lowercase(top: &Path) {
    for entry in fs::read_dir(top).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let Some(shelf) = Shelf::all().find(|s| s.folder() != name && s.folder().eq_ignore_ascii_case(&name)) else { continue };
        let (is, to) = (entry.path(), top.join(shelf.folder()));
        if is.is_dir() && same(&is).is_some() && same(&is) == same(&to) {
            let _ = fs::rename(&is, &to);
        }
    }
}

/// The folders among the assets with nothing in them, gone: one a person
/// made, and one of a category the list does not show. One whose files
/// `moves` took goes at once; any other made or emptied within `still` is
/// left for now, since a person may be naming it or about to put something in
/// it. Whether there was such a one.
pub fn prune(root: &Path, moves: &[(PathBuf, PathBuf)], still: Duration) -> bool {
    fn empty(dir: &Path, moves: &[(PathBuf, PathBuf)], still: Duration, soon: &mut bool) -> bool {
        if left_whole(dir) {
            return false;
        }
        let mut holds = false;
        for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
            let is_dir = entry.file_type().is_ok_and(|t| t.is_dir());
            if is_dir && empty(&entry.path(), moves, still, soon) {
                continue;
            }
            // The Finder's own notes of a folder are nothing in it.
            holds |= is_dir || entry.file_name() != ".DS_Store";
        }
        if holds {
            return false;
        }
        if just(dir, still) && !moves.iter().any(|(from, _)| from.starts_with(dir)) {
            *soon = true;
            return false;
        }
        let _ = fs::remove_file(dir.join(".DS_Store"));
        // Refused where something came into it meanwhile.
        fs::remove_dir(dir).is_ok()
    }
    let mut soon = false;
    for entry in fs::read_dir(assets(root)).into_iter().flatten().flatten() {
        if entry.file_type().is_ok_and(|t| t.is_dir()) {
            empty(&entry.path(), moves, still, &mut soon);
        }
    }
    soon
}

/// How long an empty folder is left (`prune`).
pub const EMPTY_STILL: Duration = Duration::from_secs(10);

/// All of it for a vault no window has open. Whether to look again soon, or
/// none where it could not be looked through.
pub fn arrange_closed(root: &Path, linked: &mut Linked, skip: &HashSet<PathBuf>, still: Duration) -> Option<(Done, bool)> {
    let plan = plan(root, &HashMap::new(), linked, skip, still)?;
    let notes = crate::intake::relinked(root, &plan.done.moves, &[]);
    let done = crate::intake::tidy(plan.done);
    crate::intake::write_relinked(&notes);
    let empty = prune(root, &done.moves, if still.is_zero() { still } else { EMPTY_STILL });
    Some((done, plan.soon || empty))
}

/// Whether a change on the disk is one among a vault's assets, less what
/// is never listed.
fn touches(root: &Path, path: &Path) -> bool {
    let top = assets(root);
    path.starts_with(&top) && path != top && !passed_by(path)
}
