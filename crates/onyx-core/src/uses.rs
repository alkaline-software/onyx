//! Where a file of the vault is used: every place in its notes whose link,
//! embed, picture or card leads to it, found by the same rules a note
//! draws it by (`vault::find_file`). Nothing is kept of it: the notes are
//! read when it is asked, off the window's thread, and a note open with
//! words not written yet is read as its window holds it.

use std::collections::HashMap;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;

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

/// Every place in the vault's notes that leads to `file`. `held` is the
/// text of the notes open with changes, as their editors have it.
pub fn uses(root: &Path, file: &Path, held: &HashMap<PathBuf, String>) -> Uses {
    let mut found = Uses::default();
    let Some(name) = file.file_name().map(|n| n.to_string_lossy().to_lowercase()) else { return found };
    let stem = vault::title(file).to_lowercase();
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
        // Most notes name no file at all.
        if !(text.contains("](") || text.contains("[[") || text.contains("]:") || text.contains("src=") || text.contains("href=")) {
            continue;
        }
        for (dest, at, wiki) in links(text) {
            let bare = vault::named(&dest, &['#', '?', '|']);
            let last = vault::decoded(bare.rsplit('/').next().unwrap_or(bare)).to_lowercase();
            if last != name && !(wiki && last == stem) {
                continue;
            }
            let mut files = || kept.get_or_insert_with(|| Arc::new(vault::all_files(root))).clone();
            if vault::find_file_with(Some(root), &note, bare, &mut files).as_deref() != Some(file) {
                continue;
            }
            let line = text[..at.start].matches('\n').count() + 1;
            found.places.push(Use { note: note.clone(), at, line });
        }
    }
    found
}
