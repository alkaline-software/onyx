//! The links of a vault's notes kept going where they went, as files and
//! folders in it are renamed and moved: every wikilink, embed, markdown link,
//! picture, HTML address and link in a note's properties that led to one of
//! them, and every link of a note that moved itself.
//!
//! **The file goes first and the links after it** (`carry`): a name is changed
//! at once, and the notes are read and written in their turn, off the window's
//! thread (`finish`), since a vault may have thousands. So a link is looked up
//! in the vault as it was before the files moved, while the disk has them where
//! they are now: `Step` tells a path of then from one of now, both ways. The
//! same finds what a rename made by another app left behind (`follow`,
//! `names.rs`).
//!
//! **Renames may come faster than notes are written.** Each is a step, and each
//! note is brought from the step it is at to the last one, so a second rename,
//! or ⌘Z, waits for the note being written and no more, and a note that is
//! brought past a rename and its undoing is not written at all.
//!
//! **A link is written as it was**: a bare name stays one, a path stays a path.
//! A bare name that would lead to another note of that name is written with its
//! path, and so is one that led to another note until something took its name.

use std::cell::OnceCell;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use unicode_normalization::UnicodeNormalization as _;

use crate::vault::{self, at_hand, decoded, encoded, is_note, lexical, named, path_from, readdressed, stem, Address, Named, New};

/// Files and folders that went from the first of each to the second.
pub type Moves = [(PathBuf, PathBuf)];
/// A change to a note's text: its bytes, and what goes there.
pub type Edit = (Range<usize>, String);

/// A name as links are told apart by it, however its accents are written.
fn fold(name: &str) -> String {
    if name.is_ascii() { name.to_ascii_lowercase() } else { name.nfc().collect::<String>().to_lowercase() }
}

/// A path as the disk tells one from another: a Mac's and Windows's find
/// `Plan.md` by `plan.md`.
fn key(path: &Path) -> String {
    let path = path.to_string_lossy();
    // Windows takes either slash, and a path put together has both.
    let path = if cfg!(windows) { path.replace('/', "\\").into() } else { path };
    if cfg!(any(target_os = "macos", target_os = "ios", windows)) { fold(&path) } else { path.to_string() }
}

/// One rename or move: where each thing went, and where it came from.
struct Step {
    moves: Vec<(PathBuf, PathBuf)>,
    to: HashMap<String, PathBuf>,
    from: HashMap<String, PathBuf>,
}

impl Step {
    fn new(moves: &Moves) -> Self {
        let to = moves.iter().map(|(from, to)| (key(from), to.clone())).collect();
        let from = moves.iter().map(|(from, to)| (key(to), from.clone())).collect();
        Step { moves: moves.to_vec(), to, from }
    }

    /// `path`, or the nearest folder over it, in `map`, and the rest of it
    /// from there.
    fn over(map: &HashMap<String, PathBuf>, path: &Path) -> Option<PathBuf> {
        path.ancestors().find_map(|over| {
            let to = map.get(&key(over))?;
            let rest = path.strip_prefix(over).ok()?;
            Some(if rest.as_os_str().is_empty() { to.clone() } else { to.join(rest) })
        })
    }

    /// Where what was at `path` before is after: none where nothing was there.
    fn now(&self, path: &Path) -> Option<PathBuf> {
        Self::over(&self.to, path).or_else(|| Self::over(&self.from, path).is_none().then(|| path.to_path_buf()))
    }

    /// Where what is at `path` after was before: none where it was not.
    fn then(&self, path: &Path) -> Option<PathBuf> {
        Self::over(&self.from, path).or_else(|| Self::over(&self.to, path).is_none().then(|| path.to_path_buf()))
    }
}

/// The links of notes after files moved. What is read of the vault is read
/// once, and only when a link needs it.
pub struct Links {
    root: PathBuf,
    steps: Vec<Arc<Step>>,
    /// The names of everything that moved, before and after, with and without
    /// their extensions: only a link by one of them can lead elsewhere now.
    names: HashSet<String>,
    known: OnceCell<Vec<PathBuf>>,
    /// The files with one of `names`, and all of them for a note that moved,
    /// whose every link is looked up.
    few: OnceCell<Files>,
    all: OnceCell<Files>,
}

/// The vault's files as they are now, and as they were.
struct Files {
    now: Arc<Named>,
    then: Arc<Named>,
}

/// Where a link led before, where that is now, and whether the link as it is
/// written leads there still.
struct Led {
    was: PathBuf,
    new: PathBuf,
    still: bool,
}

impl Links {
    /// Of the vault `root`, whose files went as `moves` says and are where they
    /// went.
    pub fn after(root: &Path, moves: &Moves) -> Self {
        Self::of(root, vec![Arc::new(Step::new(moves))], None)
    }

    /// `after`, from whoever has the vault's notes at hand as they are now, so
    /// the disk is not gone through for them.
    pub fn knowing(root: &Path, moves: &Moves, notes: Vec<PathBuf>) -> Self {
        Self::of(root, vec![Arc::new(Step::new(moves))], Some(notes))
    }

    fn of(root: &Path, steps: Vec<Arc<Step>>, known: Option<Vec<PathBuf>>) -> Self {
        let mut names = HashSet::new();
        let mut name = |path: &Path| {
            names.insert(fold(&path.file_name().unwrap_or_default().to_string_lossy()));
            names.insert(fold(&stem(path)));
        };
        for (n, step) in steps.iter().enumerate() {
            for (from, to) in &step.moves {
                name(from);
                name(to);
                // A folder's files keep their names, and may be nearer to a link
                // than another of theirs, or farther.
                if let Some(known) = &known {
                    known.iter().filter(|f| f.starts_with(to)).for_each(|f| name(f));
                    continue;
                }
                let here = steps[n + 1..].iter().try_fold(to.clone(), |p, s| s.now(&p));
                let mut folders: Vec<PathBuf> = here.into_iter().filter(|p| p.is_dir()).collect();
                while let Some(folder) = folders.pop() {
                    for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
                        name(&entry.path());
                        if vault::is_dir(&entry) {
                            folders.push(entry.path());
                        }
                    }
                }
            }
        }
        let known = known.map_or_else(OnceCell::new, OnceCell::from);
        Links { root: root.to_path_buf(), steps, names, known, few: OnceCell::new(), all: OnceCell::new() }
    }

    fn now_of(&self, path: &Path) -> Option<PathBuf> {
        self.steps.iter().try_fold(path.to_path_buf(), |p, s| s.now(&p))
    }

    /// Where a file of now was: itself, where it did not move or is new.
    pub fn then(&self, path: &Path) -> PathBuf {
        self.then_of(path).unwrap_or_else(|| path.to_path_buf())
    }

    fn then_of(&self, path: &Path) -> Option<PathBuf> {
        self.steps.iter().rev().try_fold(path.to_path_buf(), |p, s| s.then(&p))
    }

    fn known(&self) -> &[PathBuf] {
        self.known.get_or_init(|| vault::all_files(&self.root))
    }

    fn files(&self, all: bool) -> &Files {
        if all { &self.all } else { &self.few }.get_or_init(|| {
            let called = |f: &&PathBuf| all || self.names.contains(&fold(&f.file_name().unwrap_or_default().to_string_lossy())) || self.names.contains(&fold(&stem(f)));
            let now: Vec<PathBuf> = self.known().iter().filter(called).cloned().collect();
            let then = now.iter().filter_map(|f| self.then_of(f)).collect();
            Files { now: Arc::new(Named::of(now)), then: Arc::new(Named::of(then)) }
        })
    }

    fn find_now(&self, note: &Path, link: &str, wiki: bool, all: bool) -> Option<PathBuf> {
        vault::find_named_in(&self.root, note, link, wiki, || self.files(all).now.clone(), &|p| p.is_file()).map(|p| lexical(&p))
    }

    fn find_then(&self, note: &Path, link: &str, wiki: bool, all: bool) -> Option<PathBuf> {
        vault::find_named_in(&self.root, note, link, wiki, || self.files(all).then.clone(), &|p| self.now_of(p).is_some_and(|p| p.is_file())).map(|p| lexical(&p))
    }

    /// Where a link of the note at `note` now, at `then` before, leads. None
    /// for one that leads nowhere, or that nothing which moved can bear on.
    fn led(&self, a: &Address, then: &Path, note: &Path) -> Option<Led> {
        let bare = named(a.dest, if a.wiki { &['#', '|'] } else { &['#', '?', '|'] });
        if bare.is_empty() || bare.contains("://") {
            return None;
        }
        let last = bare.rsplit('/').next().unwrap_or(bare);
        let all = then.parent() != note.parent();
        let may = all || self.names.contains(&fold(last)) || self.names.contains(&fold(&decoded(last)));
        let was = may.then(|| self.find_then(then, bare, a.wiki, all)).flatten()?;
        let new = self.now_of(&was)?;
        let still = self.find_now(note, bare, a.wiki, all).is_some_and(|p| key(&p) == key(&new));
        Some(Led { was, new, still })
    }

    /// The changes that keep a note's links going where they went, the note at
    /// `note` now and at `then` before.
    pub fn edits(&self, then: &Path, note: &Path, text: &str) -> Vec<Edit> {
        readdressed(text, &mut |a| {
            let led = self.led(&a, then, note)?;
            if led.still && led.was == led.new && then.parent() == note.parent() {
                return None;
            }
            Some(self.written(&a, &led, then, note))
        })
    }

    /// How a link that led to `led.was` is written now that it is `led.new`.
    fn written(&self, a: &Address, led: &Led, then: &Path, note: &Path) -> New {
        let (new, all) = (led.new.as_path(), then.parent() != note.parent());
        let file = |p: &Path| p.file_name().unwrap_or_default().to_string_lossy().to_string();
        let cut = a.written.find(if a.wiki { &['#'][..] } else { &['#', '?'][..] }).unwrap_or(a.written.len());
        let (path, tail) = (a.written[..cut].trim(), &a.written[cut..]);
        let leads = |to: &str| self.find_now(note, to, a.wiki, all).is_some_and(|p| key(&p) == key(new));
        let mut words = Vec::new();
        if file(&led.was) != file(new) {
            words = vec![(stem(&led.was), stem(new)), (file(&led.was), file(new))];
        }
        if !a.wiki {
            let part: fn(&str) -> String = if a.angled { |p| p.to_string() } else { encoded };
            let name = part(&file(new));
            let to = if !path.contains('/') && leads(&name) { name } else { path_from(note, new, part) };
            return New { to: (to != path).then(|| format!("{to}{tail}")), words, ..New::default() };
        }
        // A wikilink to a note may leave its extension out, and keeps it out.
        let short = is_note(new) && !is_note(Path::new(path));
        let name = if short { stem(new) } else { file(new) };
        let folder = new.strip_prefix(&self.root).unwrap_or(new).parent().map(|p| p.components().map(|c| c.as_os_str().to_string_lossy().to_string()).collect::<Vec<_>>()).unwrap_or_default();
        // From the vault's top, which a note there needs said.
        let full = if folder.is_empty() { format!("/{name}") } else { format!("{}/{name}", folder.join("/")) };
        let holds = |to: &str| !to.contains(['[', ']']) && leads(to);
        if !tail.is_empty() {
            words.extend(words.clone().into_iter().map(|(was, now)| (format!("{was}{tail}"), format!("{now}{tail}"))));
        }
        if (!path.contains('/') || folder.is_empty()) && holds(&name) {
            return New { to: (name != path).then(|| format!("{name}{tail}")), words, ..New::default() };
        }
        if holds(&full) {
            // The words a bare name showed stay a name.
            let own = if a.named && !path.contains('/') { format!("|{name}{tail}") } else { String::new() };
            return New { to: (full != path).then(|| format!("{full}{tail}{own}")), words, ..New::default() };
        }
        let heading = tail.strip_prefix('#').map(|t| format!("#{}", encoded(t))).unwrap_or_default();
        New { link: Some((format!("{}{heading}", path_from(note, new, encoded)), name)), ..New::default() }
    }

    /// A note's text with its links following: none where they do already.
    fn changed(&self, note: &Path, text: &str) -> Option<String> {
        if !crate::uses::may_link(text) {
            return None;
        }
        let then = self.then(note);
        let edits = self.edits(&then, note, text);
        (!edits.is_empty()).then(|| vault::apply_edits(text, &edits))
    }

    /// How many links of the vault's notes no longer lead where they led.
    /// `held` is the text of the notes open with changes. A note whose words are
    /// not on this device is not read.
    pub fn broken(&self, held: &HashMap<PathBuf, String>) -> usize {
        let mut n = 0;
        for note in self.known().iter().filter(|f| is_note(f) && at_hand(f)) {
            let Some(text) = held.get(note).cloned().or_else(|| vault::read(note).ok()).filter(|t| crate::uses::may_link(t)) else { continue };
            let then = self.then(note);
            readdressed(&text, &mut |a| {
                n += usize::from(self.led(&a, &then, note).is_some_and(|l| !l.still));
                None
            });
        }
        n
    }
}

// -- the notes brought along ---------------------------------------------------

/// A vault whose notes are being brought along: every rename since the first
/// one, and the notes that are past the first of them already.
struct Following {
    root: PathBuf,
    /// Which one it is, so a worker knows its own.
    id: usize,
    steps: Vec<Arc<Step>>,
    /// Each note where it is now, and how many of the steps its links know.
    done: HashMap<PathBuf, usize>,
}

static FOLLOWING: Mutex<Vec<Following>> = Mutex::new(Vec::new());
/// Whoever waits to rename or open a note, for which the workers stand back: a
/// lock let go and taken again at once may never reach another thread.
static WAITING: AtomicUsize = AtomicUsize::new(0);
static FAILED: Mutex<Vec<(PathBuf, String)>> = Mutex::new(Vec::new());

fn hold() -> MutexGuard<'static, Vec<Following>> {
    FOLLOWING.lock().unwrap_or_else(|e| e.into_inner())
}

fn hold_first() -> MutexGuard<'static, Vec<Following>> {
    WAITING.fetch_add(1, Ordering::SeqCst);
    let held = hold();
    WAITING.fetch_sub(1, Ordering::SeqCst);
    held
}

/// The vault's folders, for `carry`, from the disk: a window has them in its
/// tree.
pub fn folders(root: &Path) -> Vec<PathBuf> {
    vault::tree(root).folders()
}

/// Files and folders of the vault renamed or moved, each from the first path to
/// the second, all of them or none; the notes' links are then `finish`'s, but
/// for those in `open`, told by where they are after, which a window has in its
/// editors and changes there (`Links::knowing`). `folders` are the vault's: where a note that links to one
/// of these stands in a folder nothing can be written in, that is said and
/// nothing moves.
pub fn carry(root: &Path, moves: &Moves, folders: &[PathBuf], open: &[PathBuf]) -> io::Result<()> {
    let moves: Vec<_> = moves.iter().filter(|(from, to)| from != to).cloned().collect();
    if moves.is_empty() {
        return Ok(());
    }
    for folder in folders {
        let Err(why) = vault::writable(folder) else { continue };
        for note in fs::read_dir(folder).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| is_note(p) && at_hand(p)) {
            let links = |text: &String| crate::uses::may_link(text) && !vault::relink_as(root, &note, &vault::moved_path(&note, &moves), text, &moves, false).is_empty();
            if vault::read(&note).is_ok_and(|text| links(&text)) {
                return Err(why);
            }
        }
    }
    // No note is being written meanwhile, at a path that is about to be another's.
    let mut all = hold_first();
    for (n, (from, to)) in moves.iter().enumerate() {
        if let Err(why) = fs::rename(from, to) {
            for (from, to) in moves[..n].iter().rev() {
                let _ = fs::rename(to, from);
            }
            return Err(why);
        }
    }
    push(&mut all, root, &moves, open);
    Ok(())
}

/// The notes' links to files and folders that went by themselves, by another
/// app's hand, brought along as `carry`'s are: `finish` does it.
pub fn follow(root: &Path, moves: &Moves, open: &[PathBuf]) {
    push(&mut hold_first(), root, moves, open);
}

fn push(all: &mut Vec<Following>, root: &Path, moves: &Moves, open: &[PathBuf]) {
    static IDS: AtomicUsize = AtomicUsize::new(0);
    let step = Arc::new(Step::new(moves));
    let at = all.iter().position(|f| f.root == root).unwrap_or_else(|| {
        all.push(Following { root: root.to_path_buf(), id: IDS.fetch_add(1, Ordering::SeqCst), steps: Vec::new(), done: HashMap::new() });
        all.len() - 1
    });
    let of = &mut all[at];
    of.done = std::mem::take(&mut of.done).into_iter().filter_map(|(note, n)| Some((step.now(&note)?, n))).collect();
    of.steps.push(step);
    let n = of.steps.len();
    of.done.extend(open.iter().map(|note| (note.clone(), n)));
}

/// The links of one note brought along now, as it is about to be opened: what
/// is read of it is what it will be.
pub fn settle(note: &Path) {
    let mut all = hold_first();
    if let Some(of) = all.iter_mut().filter(|f| note.starts_with(&f.root)).max_by_key(|f| f.root.as_os_str().len()) {
        bring(of, note, &mut HashMap::new());
    }
}

/// A note's links brought to the last step, and the note written whole where
/// they changed, with the file to itself.
fn bring(of: &mut Following, note: &Path, kept: &mut HashMap<(usize, usize), Links>) {
    let (at, last) = (of.done.get(note).copied().unwrap_or(0), of.steps.len());
    if at == last {
        return;
    }
    let links = kept.entry((at, last)).or_insert_with(|| Links::of(&of.root, of.steps[at..].to_vec(), None));
    if let Err(why) = write(links, note) {
        FAILED.lock().unwrap_or_else(|e| e.into_inner()).push((note.to_path_buf(), why.to_string()));
    }
    of.done.insert(note.to_path_buf(), last);
}

fn write(links: &Links, note: &Path) -> io::Result<()> {
    let text = match vault::read(note) {
        Ok(text) => text,
        // Gone since it was listed, or no text: it has no links.
        Err(e) if matches!(e.kind(), io::ErrorKind::NotFound | io::ErrorKind::InvalidData) => return Ok(()),
        Err(e) => return Err(e),
    };
    if links.changed(note, &text).is_none() {
        return Ok(());
    }
    let mut done = Ok(());
    vault::alone(note, &mut || {
        // Read again: it is only now that nothing else writes it.
        done = vault::read(note).and_then(|text| links.changed(note, &text).map_or(Ok(()), |after| vault::write_over(note, &text, &after)));
    });
    done
}

/// Every note whose words are on this device brought along: before the notes
/// are read for what they link to, and before Onyx goes.
pub fn written() {
    let mut seen = HashSet::new();
    let next = |seen: &HashSet<usize>| hold().iter().find(|f| !seen.contains(&f.id)).map(|f| (f.root.clone(), f.id));
    while let Some((root, id)) = next(&seen) {
        seen.insert(id);
        pass(&root, id);
    }
    vault::settled();
}

/// `written`, and then the notes whose words are elsewhere, each waited for as
/// long as the network takes: on a thread of its own. Hands back the notes that
/// could not be written, and why.
pub fn finish() -> Vec<(PathBuf, String)> {
    written();
    let next = || hold().iter().find_map(|f| Some((f.id, away(f)?)));
    while let Some((id, away)) = next() {
        let came = vault::read(&away);
        let mut all = hold();
        if let Some(of) = all.iter_mut().find(|f| f.id == id) {
            // Renamed while it came, it is found again under its name.
            if away.exists() {
                if let Err(why) = came {
                    FAILED.lock().unwrap_or_else(|e| e.into_inner()).push((away.clone(), why.to_string()));
                    of.done.insert(away, of.steps.len());
                } else {
                    bring(of, &away, &mut HashMap::new());
                }
            }
        }
        drop(all);
        written();
    }
    std::mem::take(&mut *FAILED.lock().unwrap_or_else(|e| e.into_inner()))
}

/// A note not on this device that is not at the last step.
fn away(of: &Following) -> Option<PathBuf> {
    vault::notes(&of.root).into_iter().find(|n| of.done.get(n) != Some(&of.steps.len()) && !at_hand(n))
}

/// A vault's notes gone through until all here are at the last step, one at a
/// time, so a rename meanwhile waits for one.
fn pass(root: &Path, id: usize) {
    let mut kept = HashMap::new();
    loop {
        let steps = hold().iter().find(|f| f.id == id).map(|f| f.steps.len());
        let Some(seen) = steps else { return };
        let notes = vault::notes(root);
        let mut waits = false;
        for note in notes {
            while WAITING.load(Ordering::SeqCst) > 0 {
                std::thread::sleep(std::time::Duration::from_micros(200));
            }
            let mut all = hold();
            let Some(of) = all.iter_mut().find(|f| f.id == id) else { return };
            // Listed before a rename that came since, it is where that took it.
            let Some(note) = of.steps[seen.min(of.steps.len())..].iter().try_fold(note, |p, s| s.now(&p)) else { continue };
            if at_hand(&note) {
                bring(of, &note, &mut kept);
            } else {
                waits |= of.done.get(&note) != Some(&of.steps.len());
            }
        }
        let mut all = hold();
        let Some(at) = all.iter().position(|f| f.id == id) else { return };
        if all[at].steps.len() == seen {
            if !waits {
                all.remove(at);
            }
            return;
        }
    }
}
