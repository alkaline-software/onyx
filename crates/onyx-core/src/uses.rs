//! Where a file of the vault is used: every place in its notes whose link,
//! embed, picture or card leads to it, found by the same rules a note
//! draws it by (`vault::find_file`). Nothing of it is written anywhere: the
//! notes are read when it is asked, off the window's thread, and a note open
//! with words not written yet is read as its window holds it. And the other
//! way round, every file the notes lead to (`led_to`), by which the assets no
//! note uses are told (`shelves`).

use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

use pulldown_cmark::{Event, LinkType, Parser, Tag};

use crate::{html, vault};

/// One place a file is used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Use {
    pub note: PathBuf,
    /// The link or the embed whole, in the note's bytes.
    pub at: Range<usize>,
    /// Its line, from 1.
    pub line: usize,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Uses {
    /// In the notes' order in the vault, and down each note.
    pub places: Vec<Use>,
    /// Notes not looked in: their words are not on this device yet.
    pub unread: usize,
}

/// Every link, embed, picture and card of a note that could lead to a
/// file: what it names, where it stands, and whether it is a wikilink.
pub fn links(text: &str) -> Vec<(String, Range<usize>, bool)> {
    let options = crate::reading::options();
    let mut out: Vec<(String, Range<usize>, bool)> = Vec::new();
    for part in html::parts(text, options) {
        let start = part.start;
        for (event, range) in Parser::new_ext(&text[part], options).into_offset_iter() {
            let range = range.start + start..range.end + start;
            match event {
                Event::Start(Tag::Link { link_type, dest_url, .. } | Tag::Image { link_type, dest_url, .. }) if !matches!(link_type, LinkType::Email) => {
                    out.push((dest_url.to_string(), range, matches!(link_type, LinkType::WikiLink { .. })));
                }
                Event::Html(_) | Event::InlineHtml(_) => {
                    let src = &text[range.clone()];
                    for attr in ["src=", "href="] {
                        let mut at = 0;
                        while let Some(i) = src[at..].find(attr) {
                            let q = at + i + attr.len();
                            at = q;
                            let Some(quote) = src[q..].chars().next().filter(|c| *c == '"' || *c == '\'') else { continue };
                            let Some(end) = src[q + 1..].find(quote) else { continue };
                            // The tag it is in, the whole of it.
                            let from = src[..q].rfind('<').unwrap_or(q);
                            let to = src[q..].find('>').map_or(src.len(), |e| q + e + 1);
                            out.push((html::entities(&src[q + 1..q + 1 + end]), range.start + from..range.start + to, false));
                            at = q + 1 + end;
                        }
                    }
                }
                _ => {}
            }
        }
    }
    out.sort_by_key(|(_, r, _)| r.start);
    out
}

/// Whether a note's text can hold a link at all: most name no file.
pub(crate) fn may_link(text: &str) -> bool {
    text.contains("](") || text.contains("[[") || text.contains("]:") || text.contains("src=") || text.contains("href=")
}

/// What tells one file from another, however its name is written: a Mac's
/// disk finds `Map.PNG` by `map.png`, and an accent written in one letter
/// by the same in two, and so does a note that draws it.
#[cfg(unix)]
pub(crate) type Id = (u64, u64);
#[cfg(not(unix))]
pub(crate) type Id = PathBuf;
#[cfg(unix)]
pub(crate) fn same(path: &Path) -> Option<Id> {
    use std::os::unix::fs::MetadataExt as _;
    std::fs::metadata(path).ok().map(|m| (m.dev(), m.ino()))
}
#[cfg(not(unix))]
pub(crate) fn same(path: &Path) -> Option<Id> {
    std::fs::canonicalize(path).ok()
}

/// Every place in the vault's notes that leads to `file`. `held` is the
/// text of the notes open with changes, as their editors have it.
pub fn uses(root: &Path, file: &Path, held: &HashMap<PathBuf, String>) -> Uses {
    let mut found = Uses::default();
    let Some(name) = file.file_name().map(|n| n.to_string_lossy().to_lowercase()) else { return found };
    let stem = vault::title(file).to_lowercase();
    let this = same(file);
    crate::links::written();
    let mut kept: Option<Arc<Vec<PathBuf>>> = None;
    for note in vault::notes(root) {
        let read;
        let text: &str = match held.get(&note) {
            Some(text) => text,
            None if !vault::at_hand(&note) => {
                found.unread += 1;
                continue;
            }
            None => match vault::read(&note) {
                Ok(text) => {
                    read = text;
                    &read
                }
                Err(_) => continue,
            },
        };
        if !may_link(text) {
            continue;
        }
        for (dest, at, wiki) in links(text) {
            let bare = vault::named(&dest, &['#', '?', '|']);
            let last = vault::decoded(bare.rsplit('/').next().unwrap_or(bare)).to_lowercase();
            // One with letters that can be written two ways is looked for.
            if last != name && !(wiki && last == stem) && (last.is_ascii() || !last.contains('.')) {
                continue;
            }
            let mut files = || kept.get_or_insert_with(|| Arc::new(vault::all_files(root))).clone();
            if !vault::find_file_with(Some(root), &note, bare, &mut files).is_some_and(|p| p == file || (this.is_some() && same(&p) == this)) {
                continue;
            }
            let line = text[..at.start].matches('\n').count() + 1;
            found.places.push(Use { note: note.clone(), at, line });
        }
    }
    found
}

/// What each note links to, kept in memory while the window lives and read
/// again only for a note that was written since, so a save in a large vault
/// does not read every note of it.
#[derive(Default)]
pub struct Linked {
    /// The vault is on other devices too, where a file may come before the
    /// note that uses it (`shelves::plan`), and whether one was passed by for it.
    pub shared: bool,
    pub passed: bool,
    notes: HashMap<PathBuf, Read>,
    /// And what each page among the assets names (`shelves`).
    pub(crate) pages: HashMap<PathBuf, Read>,
    /// The assets that stood where they belong at the last look
    /// (`shelves::stirred`).
    pub(crate) placed: HashSet<PathBuf>,
    /// A note's words were not here at the last look, so any that came since
    /// may be what it waited for.
    waiting: bool,
}

/// When a file was written and how long it was as it was read, and what was
/// in it.
pub(crate) type Read = (Option<SystemTime>, u64, Vec<String>);

/// A file as it stands, to tell whether it was written since.
pub(crate) fn stands(path: &Path) -> (Option<SystemTime>, u64) {
    let meta = std::fs::metadata(path).ok();
    (meta.as_ref().and_then(|m| m.modified().ok()), meta.map_or(0, |m| m.len()))
}

impl Linked {
    /// Whether one of these notes links to something else than it did when it
    /// was last read: a save of words alone changes no file's place.
    pub fn changed(&mut self, notes: &[PathBuf]) -> bool {
        let mut any = false;
        for note in notes {
            let (when, size) = stands(note);
            let was = self.notes.get(note);
            if was.is_some_and(|w| when.is_some() && w.0 == when && w.1 == size) {
                continue;
            }
            // Its words are elsewhere, and no file moves until they are here.
            if when.is_some() && !vault::at_hand(note) {
                self.waiting = true;
                continue;
            }
            let Some(now) = std::fs::read(note).ok().filter(|_| when.is_some()).map(|b| targets(&String::from_utf8_lossy(&b))) else {
                any |= was.map_or(self.waiting, |w| !w.2.is_empty());
                self.notes.remove(note);
                continue;
            };
            any |= was.map_or(self.waiting || !now.is_empty(), |w| w.2 != now);
            self.notes.insert(note.clone(), (when, size, now));
        }
        any
    }
}

/// What a text links to that could be a file here, each as it is written.
fn targets(text: &str) -> Vec<String> {
    if !may_link(text) {
        return Vec::new();
    }
    links(text).into_iter().map(|(dest, _, _)| vault::named(&dest, &['#', '?', '|']).to_string()).filter(|d| !d.is_empty() && !d.contains("://")).collect()
}

/// Every file the vault's notes lead to, by the rules of `uses`. None where
/// that cannot be said, because a note's words are not on this device.
pub(crate) fn led_to(root: &Path, held: &HashMap<PathBuf, String>, linked: &mut Linked) -> Option<HashSet<Id>> {
    crate::links::written();
    let before = std::mem::take(&mut linked.notes);
    let mut all: Option<vault::ByName> = None;
    let mut seen: HashSet<(PathBuf, String)> = HashSet::new();
    let mut found = HashSet::new();
    let mut whole = true;
    for note in vault::notes(root) {
        let holds;
        let to: &[String] = match held.get(&note) {
            Some(text) => {
                holds = targets(text);
                &holds
            }
            None => {
                let (when, size) = stands(&note);
                let kept = match before.get(&note).filter(|k| when.is_some() && k.0 == when && k.1 == size) {
                    Some(k) => k.2.clone(),
                    None if !vault::at_hand(&note) => {
                        whole = false;
                        continue;
                    }
                    None => match std::fs::read(&note) {
                        Ok(bytes) => targets(&String::from_utf8_lossy(&bytes)),
                        // Gone since the vault was listed.
                        Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
                        Err(_) => {
                            whole = false;
                            continue;
                        }
                    },
                };
                &linked.notes.entry(note.clone()).or_insert((when, size, kept)).2
            }
        };
        let folder = note.parent().unwrap_or(root).to_path_buf();
        for dest in to {
            // The same link from the same folder leads to the same file.
            if !seen.insert((folder.clone(), dest.clone())) {
                continue;
            }
            let mut files = || all.get_or_insert_with(|| vault::ByName::new(root)).of(dest);
            found.extend(vault::find_file_with(Some(root), &note, dest, &mut files).and_then(|p| same(&p)));
        }
    }
    linked.waiting = !whole;
    whole.then_some(found)
}
