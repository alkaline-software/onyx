//! An open note, as a window holds one: the way between the windows (the
//! main one, `shell.rs`, and the menu bar note's, `menubar.rs`) and what a
//! note is shown and written in with. A window has notes, says what is asked
//! of them and hears what they say; the editor, its source, a file's frame
//! and its player are behind this module, and no window names them (a test
//! below reads the sources for it). `docs/editor.md`, Behind the note.
//!
//! What is here is what every file has that is open: where it is, what the
//! disk has of it, whether it has changes, when they are written, what is
//! done with a change on the disk, its find, its source beside it, the page
//! its words scroll in. What stays a window's: which notes are open and how
//! they are chosen, the note's name over its words, the sheet round them,
//! the menus, what is said when a write fails.

#[cfg(target_os = "ios")]
mod own;
#[cfg(not(target_os = "ios"))]
mod shared;
mod words;

use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use gpui::*;
use gpui_component::v_flex;

#[cfg(target_os = "ios")]
pub(crate) use own::*;
#[cfg(not(target_os = "ios"))]
pub(crate) use shared::*;
pub(crate) use words::{Aids, AssetDrag, Look};

/// How long after a note's first unsaved change it is written.
const SAVE_AFTER: Duration = Duration::from_secs(2);

/// What every note of a window is drawn and written with.
pub(crate) struct Set {
    /// The vault it is in.
    pub root: Option<PathBuf>,
    pub look: Look,
    pub aids: Aids,
    /// With nothing to type in.
    pub reading: bool,
}

/// What a note says to the window it is in.
pub(crate) enum Said {
    /// Its text changed.
    Changed,
    /// Something of it is to be drawn that no change of its own drew.
    Drawn,
    /// A press in it: it is the file being worked in.
    Pressed,
    /// A link followed: an address, or a path from the note.
    #[cfg(target_os = "ios")]
    Link(String),
    /// A `[[note]]` link followed: the name it gives.
    Name(String),
    /// A right click in its words, and what it was on.
    #[cfg(target_os = "ios")]
    Menu(Point<Pixels>, MenuAt),
    /// The menu of the file itself, from its bar.
    #[cfg(target_os = "ios")]
    FileMenu(Point<Pixels>),
    /// A picture over the window.
    #[cfg(target_os = "ios")]
    View(Viewing),
    /// A file a link or a menu's Open leads to.
    #[cfg(not(target_os = "ios"))]
    Open(PathBuf),
    /// One of the window's own choices for a file, from a menu of the note's.
    #[cfg(not(target_os = "ios"))]
    Choice(&'static str, PathBuf),
    /// Something did not go, or did, in the window's language; what was made
    /// is a file to be shown at a press on the words.
    #[cfg(not(target_os = "ios"))]
    Bad(String),
    #[cfg(not(target_os = "ios"))]
    Done(String, Option<PathBuf>),
    /// What another program wrote was joined with what was typed here.
    #[cfg(not(target_os = "ios"))]
    Joined,
    /// A file it shows named anew in place.
    Rename(PathBuf, String),
    /// A link to be made or changed, asked for in a sheet.
    AskLink(LinkAsk),
}

/// What became of the text the disk has.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Took {
    /// It is the text already held.
    Nothing,
    /// The note had no changes and holds it now.
    #[cfg_attr(not(target_os = "ios"), allow(dead_code))]
    Whole,
    /// It is joined with what was typed here.
    Joined,
}

/// What the words at the caret have, which lights the Editing Tools, and
/// whether there is a change to take back or do again.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub(crate) struct Here {
    pub heading: usize,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub code: bool,
    pub link: bool,
    pub list: Option<List>,
    pub quote: bool,
    pub undo: bool,
    pub redo: bool,
    /// The caret is in something drawn whole (a table's cell, a block of
    /// code, a file's frame), whose words these are not for.
    pub piece: bool,
}

/// A kind of list.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum List {
    Bullets,
    Numbers,
    Tasks,
}

/// Something to make of the words at the caret.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Make {
    Undo,
    Redo,
    Heading(usize),
    Bold,
    Italic,
    Underline,
    Strike,
    Code,
    Link,
    List(List),
    Quote,
    Outdent,
    Indent,
    Table,
}

/// The page a note's words scroll in, as the window that holds it lays it
/// out: the room round them, and what stands over them.
#[cfg_attr(not(target_os = "ios"), allow(dead_code))]
pub(crate) struct Page {
    pub id: &'static str,
    /// The name over the words, `gap` over them.
    pub over: AnyElement,
    pub gap: Pixels,
    /// The room at the words' left and right, over the name, and under the
    /// last line.
    pub sides: Pixels,
    pub top: Pixels,
    pub foot: Pixels,
    /// How far under the last line a press is still the note's.
    pub fill: f32,
    /// What of the foot something over the page covers, and how far beside
    /// the words a press is theirs.
    pub covered: f32,
    pub beside: f32,
    /// The ground under the words, which the edges fade into.
    pub ground: Hsla,
    /// The corners the fades take, at the head and at the foot.
    pub head: Corners<Pixels>,
    pub round: Corners<Pixels>,
    /// How far the scrollbar keeps from the page's ends.
    pub bar: Pixels,
    /// How far a finger has pulled it past its end.
    pub pulled: Pixels,
    /// The room the page has, name, words and all, and whether something of
    /// the window's stands over it.
    #[cfg_attr(target_os = "ios", allow(dead_code))]
    pub room: Size<Pixels>,
    #[cfg_attr(target_os = "ios", allow(dead_code))]
    pub under: bool,
    /// A press on the page beside the words.
    #[allow(clippy::type_complexity)]
    pub press: Option<Box<dyn Fn(&MouseDownEvent, &mut Window, &mut App)>>,
}

/// A note's source as it is drawn beside it: the words, how far they can
/// scroll each way, and whether a find is open over them.
pub(crate) struct Written {
    pub words: AnyElement,
    #[allow(clippy::type_complexity)]
    pub room: Rc<dyn Fn(&App) -> (Pixels, Pixels)>,
    pub finds: bool,
}

/// A note's name over its words, with the soft line under it that says it is
/// the name; `line` is a line of the words.
pub(crate) fn named(name: AnyElement, line: f32, theme: &gpui_component::Theme) -> AnyElement {
    v_flex().w_full().gap(px((line * 0.4).round())).child(name).child(div().w_full().h(px(1.)).flex_shrink_0().mb(px((line * 0.25).round())).bg(theme.border.opacity(0.7))).into_any_element()
}

#[cfg(test)]
mod tests {
    /// No window names what is behind a note: it is asked of the note. What
    /// may, is what is behind it.
    #[test]
    fn a_window_knows_a_note_and_not_its_editor() {
        const BEHIND: &[&str] = &["note", "note_menu", "editor", "embed", "viewer", "source", "sublime", "layout", "lines", "markdown", "tables", "card", "pictures", "media", "langs"];
        const NAMES: &[&str] = &["editor", "embed", "viewer", "source", "sublime", "layout", "lines", "markdown", "tables", "media"];
        fn read(dir: &std::path::Path, out: &mut Vec<(String, String)>) {
            for e in std::fs::read_dir(dir).unwrap().flatten() {
                let path = e.path();
                if path.is_dir() {
                    read(&path, out);
                } else if path.extension().is_some_and(|e| e == "rs") {
                    out.push((path.strip_prefix(concat!(env!("CARGO_MANIFEST_DIR"), "/src")).unwrap().to_string_lossy().replace('\\', "/"), std::fs::read_to_string(&path).unwrap()));
                }
            }
        }
        let mut sources = Vec::new();
        read(std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/src")), &mut sources);
        let mut wrong = Vec::new();
        for (name, text) in &sources {
            let top = name.split(['/', '.']).next().unwrap_or_default();
            if BEHIND.contains(&top) {
                continue;
            }
            for (n, line) in text.lines().enumerate() {
                let code = line.split("//").next().unwrap_or_default();
                if NAMES.iter().any(|m| code.contains(&format!("crate::{m}::")) || top == "main" && code.split(&format!("{m}::")).collect::<Vec<_>>().split_last().is_some_and(|(_, before)| before.iter().any(|b| !b.ends_with(|c: char| c.is_alphanumeric() || c == '_' || c == ':')))) || code.contains(".editor()") {
                    wrong.push(format!("{name}:{}: {}", n + 1, line.trim()));
                }
            }
        }
        assert!(wrong.is_empty(), "ask it of the note (note.rs):\n{}", wrong.join("\n"));
    }
}
