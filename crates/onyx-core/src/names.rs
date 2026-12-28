//! What each note, folder and asset of a vault is called, kept beside what the
//! disk says it is (its number there, `uses::Id`'s, which a rename leaves as it
//! is), so one renamed or moved by another app or another device is known: while
//! Onyx runs, from what the watcher says, and at the next launch, from the list
//! the last run left (`Names::read`). The list is Onyx's own and stands in its
//! own folder, never in the vault. Only whether the links followed is looked at
//! then (`links::Links::broken`); nothing is written here but the list.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use crate::{paths, vault};

/// The number a disk knows a file or a folder by. A vault is on one disk.
type Number = u64;

#[cfg(unix)]
fn number_of(entry: &fs::DirEntry) -> Option<Number> {
    use std::os::unix::fs::DirEntryExt as _;
    // Read with the folder: nothing is asked of the file.
    Some(entry.ino())
}
#[cfg(unix)]
fn number(path: &Path) -> Option<Number> {
    use std::os::unix::fs::MetadataExt as _;
    fs::symlink_metadata(path).ok().map(|m| m.ino())
}
#[cfg(not(unix))]
fn number_of(_: &fs::DirEntry) -> Option<Number> {
    None
}
#[cfg(not(unix))]
fn number(_: &Path) -> Option<Number> {
    None
}

/// Fewer changes than this are looked for one at a time among the numbers.
const FEW: usize = 8;

/// Paths are kept from the vault's top, so a vault renamed is the same one.
pub struct Names {
    root: PathBuf,
    at: HashMap<PathBuf, Number>,
    /// What went by another's hand, by the name it had before, until its links
    /// are looked at (`settled`).
    was: HashMap<Number, PathBuf>,
    /// What is not in the vault now, by its last name: a sync may take a file
    /// away and bring it a moment later.
    gone: HashMap<Number, PathBuf>,
    /// Something came to `was` that nobody was told of (`fresh`).
    fresh: bool,
}

/// Whether a file or a folder there is one the lists show: a folder and a note,
/// and any file of the assets.
fn listed(rel: &Path, folder: bool) -> bool {
    let assets = Path::new(vault::OWN).join(vault::ASSETS);
    let (shown, asset) = rel.strip_prefix(assets).map_or((rel, false), |rest| (rest, true));
    let dotted = shown.components().any(|c| c.as_os_str().to_string_lossy().starts_with('.'));
    !shown.as_os_str().is_empty() && !dotted && (asset || folder || vault::is_note(rel))
}

impl Names {
    /// The vault as the last run left it, and what has another name since; for
    /// a vault never seen, as it is now.
    pub fn read(root: &Path) -> Self {
        let kept = kept_at(root);
        let at = fs::read_to_string(&kept).ok().and_then(|text| {
            let mut lines = text.lines();
            (Path::new(lines.next()?) == root).then(|| lines.filter_map(|l| l.split_once('\t')).filter_map(|(n, p)| Some((PathBuf::from(p), n.parse().ok()?))).collect())
        });
        let known = at.is_some();
        let mut names = Names { root: root.to_path_buf(), at: at.unwrap_or_default(), was: HashMap::new(), gone: HashMap::new(), fresh: false };
        if known {
            names.look();
        } else {
            names.at = names.walk();
        }
        names
    }

    /// The vault's folder has another name.
    pub fn stands_at(&mut self, root: &Path) {
        forget(&self.root);
        self.root = root.to_path_buf();
    }

    /// Everything the lists show: the notes' folders and what is in them, and
    /// the assets.
    fn walk(&self) -> HashMap<PathBuf, Number> {
        let mut out = HashMap::new();
        let mut folders = vec![self.root.clone(), vault::assets(&self.root)];
        while let Some(folder) = folders.pop() {
            for entry in fs::read_dir(folder).into_iter().flatten().flatten() {
                let path = entry.path();
                let folder = entry.file_type().is_ok_and(|t| t.is_dir());
                let Some(rel) = path.strip_prefix(&self.root).ok().filter(|rel| listed(rel, folder)) else { continue };
                if let Some(n) = number_of(&entry) {
                    out.insert(rel.to_path_buf(), n);
                }
                if folder {
                    folders.push(path);
                }
            }
        }
        out
    }

    /// The watcher heard these change.
    pub fn heard(&mut self, paths: &[PathBuf]) {
        let mut look = false;
        // Which numbers there are: for one path looked for, and for many gathered once.
        let mut held: Option<HashSet<Number>> = None;
        for path in paths {
            let Ok(rel) = path.strip_prefix(&self.root) else { continue };
            if !listed(rel, path.is_dir()) && !self.at.contains_key(rel) {
                continue;
            }
            // A note written whole is another file by the same name.
            match (self.at.get(rel).copied(), number(path)) {
                (Some(was), Some(now)) if was == now => {}
                (Some(was), Some(now)) => {
                    let known = match &mut held {
                        Some(held) => !held.insert(now),
                        None if paths.len() < FEW => self.at.values().any(|n| *n == now),
                        None => !held.insert(self.at.values().copied().collect()).insert(now),
                    };
                    if known {
                        look = true;
                    } else {
                        self.renumber(rel, was, now);
                    }
                }
                (None, None) => {}
                _ => look = true,
            }
        }
        if look {
            self.look();
        }
    }

    /// Whether something has a name of another's giving that nobody was told of
    /// yet: said once.
    pub fn fresh(&mut self) -> bool {
        std::mem::take(&mut self.fresh)
    }

    fn renumber(&mut self, rel: &Path, was: Number, now: Number) {
        self.at.insert(rel.to_path_buf(), now);
        if let Some(name) = self.was.remove(&was) {
            self.was.insert(now, name);
        }
    }

    /// The whole vault looked at, which reads its folders and no file.
    fn look(&mut self) {
        let now = self.walk();
        let by: HashMap<Number, &PathBuf> = now.iter().map(|(p, n)| (*n, p)).collect();
        let before = std::mem::take(&mut self.at);
        let mut left: Vec<(PathBuf, Number)> = std::mem::take(&mut self.gone).into_iter().map(|(n, p)| (p, n)).collect();
        for (path, n) in before {
            match now.get(&path) {
                Some(same) if *same == n => {}
                // Another file has its name: it was written anew, or its app
                // keeps the old one beside it.
                Some(other) => {
                    if let Some(name) = self.was.remove(&n) {
                        self.was.insert(*other, name);
                    }
                }
                None => left.push((path, n)),
            }
        }
        for (path, n) in left {
            if now.contains_key(&path) {
                continue;
            }
            if by.contains_key(&n) {
                self.fresh |= !self.was.contains_key(&n);
                self.was.entry(n).or_insert(path);
            } else {
                self.gone.insert(n, path);
            }
        }
        self.was.retain(|n, name| by.get(n).is_some_and(|p| *p != name) && !now.contains_key(name));
        self.at = now;
    }

    /// Onyx renamed or moved these itself, links and all.
    pub fn moved(&mut self, moves: &[(PathBuf, PathBuf)]) {
        let rel = |p: &Path| p.strip_prefix(&self.root).map(Path::to_path_buf).ok();
        let moves: Vec<(PathBuf, PathBuf)> = moves.iter().filter_map(|(from, to)| Some((rel(from)?, rel(to)?))).collect();
        if !moves.is_empty() {
            self.at = std::mem::take(&mut self.at).into_iter().map(|(p, n)| (vault::moved_path(&p, &moves), n)).collect();
        }
    }

    /// What has another name by another's hand, from the one it had, those in a
    /// folder that has another name by the folder's alone.
    pub fn renamed(&self) -> Vec<(PathBuf, PathBuf)> {
        let mut all: Vec<(&PathBuf, &PathBuf)> = self.at.iter().filter_map(|(now, n)| Some((self.was.get(n)?, now))).collect();
        // A folder before what is in it.
        all.sort();
        let mut out: HashMap<&Path, &Path> = HashMap::new();
        for (from, to) in all {
            let with = from.ancestors().skip(1).find_map(|over| Some(out.get(over)?.join(from.strip_prefix(over).ok()?)));
            if with.as_ref() != Some(to) {
                out.insert(from, to);
            }
        }
        let mut out: Vec<_> = out.into_iter().map(|(from, to)| (self.root.join(from), self.root.join(to))).collect();
        out.sort();
        out
    }

    /// Whether something has a name of another's giving and is not settled.
    pub fn waiting(&self) -> bool {
        !self.was.is_empty()
    }

    /// These of `renamed`: the links to them lead where they did, or the person
    /// was asked about them.
    pub fn settled(&mut self, moves: &[(PathBuf, PathBuf)]) {
        let root = &self.root;
        self.was.retain(|_, name| !moves.iter().any(|(from, _)| root.join(&*name).starts_with(from)));
    }

    /// The vault looked at once more, for the notes just written, and the list
    /// left for the next launch. What was not asked about yet is in it by the
    /// name it had, to be found again.
    pub fn keep(&mut self) {
        self.look();
        if self.at.is_empty() {
            return;
        }
        let mut lines: Vec<String> = self.at.iter().map(|(p, n)| (self.was.get(n).unwrap_or(p), n)).map(|(p, n)| (p.to_string_lossy(), n)).filter(|(p, _)| !p.contains(['\n', '\r'])).map(|(p, n)| format!("{n}\t{p}")).collect();
        lines.sort();
        let text = format!("{}\n{}\n", self.root.to_string_lossy(), lines.join("\n"));
        let kept = kept_at(&self.root);
        // Mostly what it says already: the window is left many times a day.
        if fs::read(&kept).is_ok_and(|was| was == text.as_bytes()) {
            return;
        }
        if let Some(folder) = kept.parent() {
            let _ = fs::create_dir_all(folder);
        }
        if let Err(e) = paths::write_atomic(&kept, text.as_bytes()) {
            eprintln!("onyx: the names in the vault are not kept: {e}");
        }
    }
}

fn kept_at(root: &Path) -> PathBuf {
    use sha2::Digest as _;
    let sum = sha2::Sha256::digest(root.to_string_lossy().as_bytes());
    let name: String = sum.iter().take(8).map(|b| format!("{b:02x}")).collect();
    paths::state_dir().join("names").join(name)
}

/// A vault gone for good: its list goes with it.
pub fn forget(root: &Path) {
    let _ = fs::remove_file(kept_at(root));
}
