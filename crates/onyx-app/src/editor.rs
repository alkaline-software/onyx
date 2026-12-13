//! The live-preview editor: a note's markdown drawn as it reads, with the
//! marks of whatever the caret is in shown as written, as Obsidian's
//! editor does. One element draws every line itself (`EditorElement`):
//! the text shaped by gpui, the bullets, boxes, bars, plates and rules
//! as quads, and the caret and selection over them. The toolkit's input
//! was not used: it lays every line out in one face at one size, and a
//! heading is larger than the words under it.
//!
//! The text is `lines::Doc`; what each line is comes from
//! `markdown::analyze`, read again whole after every change. A line is
//! laid out when its text, its hidden marks or the width change
//! (`Cache`), so a keystroke lays out the lines it touched and not the
//! note. Typing arrives through gpui's input handler, so an input method
//! composes in place; keys that move or change arrive as actions.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::Range;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_component::{input, ActiveTheme as _};

use crate::layout::{Cache, Pictures, Reader, Rhythm, Row, Target, TextRow, Widget};
use crate::lines::{list_line, next_marker, quote_line, Doc, ListKind, Pos, Sel};
use crate::markdown::{self, Analysis, LineKind, SpanKind};

mod cards;
mod cells;
mod pages;
mod picture;
mod touch;
mod writing;

pub use cards::{Layout, LayoutAt};
pub use cells::{CellAt, Scope, TableFacts};
pub use picture::{Seen, Viewing};
pub use writing::{Aids, MenuIssue, Words};
pub(crate) use writing::Capitals;

actions!(
    editor,
    [Enter, NewLine, Tab, Outdent, Backspace, Delete, DeleteWordBack, DeleteLineBack, Left, Right, Up, Down, SelectLeft, SelectRight, SelectUp, SelectDown, WordLeft, WordRight, SelectWordLeft, SelectWordRight, LineStart, LineEnd, SelectLineStart, SelectLineEnd, DocStart, DocEnd, SelectDocStart, SelectDocEnd, PageUp, PageDown, Bold, Italic, ToggleTask, MakeHeading, MakeHeading1, MakeHeading2, MakeHeading3, MakeStrike, MakeCode, MakeUnderline, MakeLink, MakeBullets, MakeNumbers, MakeTasks, MakeQuote, MakeIndent, SelectWord, SelectEverything]
);

/// The key context of a note being written in.
pub const EDITOR_CONTEXT: &str = "Editor";

/// Each key as the Mac has it, bound as `secondary-<key>` where ⌘ is
/// meant (Ctrl off a Mac). Copy, Cut, Paste, Select All, Undo and Redo
/// are the toolkit's own actions, so the Edit menu serves a field and
/// the editor alike.
pub fn key_bindings(cx: &App) -> Vec<KeyBinding> {
    let c = Some(EDITOR_CONTEXT);
    vec![
        crate::sys::key("enter", Enter, c, cx),
        crate::sys::key("shift-enter", NewLine, c, cx),
        crate::sys::key("tab", Tab, c, cx),
        crate::sys::key("shift-tab", Outdent, c, cx),
        crate::sys::key("backspace", Backspace, c, cx),
        crate::sys::key("shift-backspace", Backspace, c, cx),
        crate::sys::key("delete", Delete, c, cx),
        crate::sys::key("alt-backspace", DeleteWordBack, c, cx),
        crate::sys::key("secondary-backspace", DeleteLineBack, c, cx),
        crate::sys::key("left", Left, c, cx),
        crate::sys::key("right", Right, c, cx),
        crate::sys::key("up", Up, c, cx),
        crate::sys::key("down", Down, c, cx),
        crate::sys::key("shift-left", SelectLeft, c, cx),
        crate::sys::key("shift-right", SelectRight, c, cx),
        crate::sys::key("shift-up", SelectUp, c, cx),
        crate::sys::key("shift-down", SelectDown, c, cx),
        crate::sys::key("alt-left", WordLeft, c, cx),
        crate::sys::key("alt-right", WordRight, c, cx),
        crate::sys::key("alt-shift-left", SelectWordLeft, c, cx),
        crate::sys::key("alt-shift-right", SelectWordRight, c, cx),
        crate::sys::key("secondary-left", LineStart, c, cx),
        crate::sys::key("secondary-right", LineEnd, c, cx),
        crate::sys::key("home", LineStart, c, cx),
        crate::sys::key("end", LineEnd, c, cx),
        crate::sys::key("secondary-shift-left", SelectLineStart, c, cx),
        crate::sys::key("secondary-shift-right", SelectLineEnd, c, cx),
        crate::sys::key("shift-home", SelectLineStart, c, cx),
        crate::sys::key("shift-end", SelectLineEnd, c, cx),
        crate::sys::key("secondary-up", DocStart, c, cx),
        crate::sys::key("secondary-down", DocEnd, c, cx),
        crate::sys::key("secondary-shift-up", SelectDocStart, c, cx),
        crate::sys::key("secondary-shift-down", SelectDocEnd, c, cx),
        crate::sys::key("pageup", PageUp, c, cx),
        crate::sys::key("pagedown", PageDown, c, cx),
        crate::sys::key("secondary-b", Bold, c, cx),
        crate::sys::key("secondary-i", Italic, c, cx),
        // As Emaki and Slack have them.
        crate::sys::key("secondary-u", MakeUnderline, c, cx),
        crate::sys::key("secondary-shift-x", MakeStrike, c, cx),
        crate::sys::key("secondary-shift-c", MakeCode, c, cx),
        crate::sys::key("secondary-enter", ToggleTask, c, cx),
        crate::sys::key("secondary-a", input::SelectAll, c, cx),
        crate::sys::key("secondary-c", input::Copy, c, cx),
        crate::sys::key("secondary-x", input::Cut, c, cx),
        crate::sys::key("secondary-v", input::Paste, c, cx),
        crate::sys::key("secondary-z", input::Undo, c, cx),
        crate::sys::key("secondary-shift-z", input::Redo, c, cx),
    ]
}

/// How a note is shown: written in, or read only, as an asset's tab and
/// a note in a frame are.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Mode {
    /// As it reads, with the marks of what the caret is in shown.
    #[default]
    Live,
    /// As it reads only, with nothing to type in.
    Reading,
}

/// A link a right click was on: what it goes to, its words, and the
/// whole of it as written.
#[derive(Clone, Debug)]
pub struct MenuLink {
    pub url: Option<String>,
    pub note: Option<String>,
    pub words: String,
    pub raw: String,
}

/// What a right click was on, as the window needs it to make the menu.
#[derive(Clone, Debug, Default)]
pub struct MenuAt {
    pub link: Option<MenuLink>,
    pub issue: Option<MenuIssue>,
    pub table: Option<(CellAt, Scope, TableFacts)>,
    /// A file of the vault other than a note: a picture drawn there, or
    /// what a link leads to.
    pub file: Option<PathBuf>,
    /// A picture drawn there: its line, where it stands, and the width it
    /// asks for, for the menu's place and size.
    pub picture: Option<(usize, onyx_core::html::Across, Option<onyx_core::html::Width>)>,
    /// In a file's frame (`embed.rs`): the menu acts on what the frame
    /// holds, not the note.
    pub frame: Option<FrameMenu>,
    /// A picture's or a frame's line, which Delete takes out of the note.
    pub remove: Option<usize>,
    /// A link that can show another way: among words, as a card, whole.
    pub layout: Option<cards::LayoutAt>,
}

/// A right click in a frame: where its keyboard goes, which takes the
/// menu's choice, and whether something is selected there.
#[derive(Clone, Debug)]
pub struct FrameMenu {
    pub focus: FocusHandle,
    pub selection: bool,
}

/// A file of the vault's assets on its way from the sidebar: dropped on
/// the page, the note links to it there.
#[derive(Clone)]
pub struct AssetDrag(pub PathBuf, pub SharedString);

impl Render for AssetDrag {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        div()
            .px(px(10.))
            .h(px(28.))
            .flex()
            .items_center()
            .rounded(px(8.))
            .bg(theme.popover)
            .border_1()
            .border_color(theme.border)
            .shadow_md()
            .text_size(px(12.5))
            .text_color(theme.foreground)
            .child(self.1.clone())
    }
}

/// A picture's corners on the canvas, as round as Craft's, and a frame's.
/// A line's own color with nothing of it showing, the fill under a line
/// drawn alone: gpui blends a border into its fill in plain color as it
/// nears the fill, so a fill of clear black darkens the soft inside of a
/// round corner into a second, darker line.
/// The one edit that turns `mine` into `theirs`: the stretch between what
/// the two share at the start and at the end, at characters' boundaries,
/// so a caret before or after it stays where it is. None when they are
/// the same.
pub(crate) fn one_edit(mine: &str, theirs: &str) -> Option<(std::ops::Range<usize>, String)> {
    if mine == theirs {
        return None;
    }
    let head = mine.bytes().zip(theirs.bytes()).take_while(|(a, b)| a == b).count();
    let head = (0..=head).rev().find(|&i| mine.is_char_boundary(i) && theirs.is_char_boundary(i)).unwrap_or(0);
    let tail = mine[head..].bytes().rev().zip(theirs[head..].bytes().rev()).take_while(|(a, b)| a == b).count();
    let tail = (0..=tail).rev().find(|&i| mine.is_char_boundary(mine.len() - i) && theirs.is_char_boundary(theirs.len() - i)).unwrap_or(0);
    Some((head..mine.len() - tail, theirs[head..theirs.len() - tail].to_string()))
}

pub(crate) fn clear_of(line: Hsla) -> Hsla {
    line.opacity(0.)
}

pub const PICTURE_ROUND: f32 = crate::embed::CONTROL_ROUND;

/// What the editor tells the view around it.
pub enum EditorEvent {
    /// The text changed.
    Changed,
    /// A link was clicked: an address, or a path relative to the note.
    OpenLink(String),
    /// A `[[note]]` link was clicked: the name it gives.
    OpenNote(String),
    /// A right click: where, and what it was on. The window makes the
    /// menu, as it does every menu.
    Menu(Point<Pixels>, MenuAt),
    /// A picture opened in the viewer, over the window.
    View(picture::Viewing),
    /// The find's places changed with nothing typed: a PDF's words read.
    Found,
    /// A file a bar renamed in place: the file, and its new name.
    Rename(PathBuf, String),
    /// A press in the words: the note is being worked in.
    Pressed,
    /// The link button: a link to be made or changed, asked of the window
    /// as a sheet of its words and its address (`LinkAsk`).
    AskLink(LinkAsk),
}

/// A link asked for: the part of a line it takes the place of (a link
/// already there, the selection, or the caret alone), with the words and
/// the address it begins with. `put_link` writes the answer.
#[derive(Clone, Debug, PartialEq)]
pub struct LinkAsk {
    pub from: Pos,
    pub to: Pos,
    /// What the line held there, so an answer to a line changed since
    /// is put at the caret instead.
    pub was: String,
    pub words: String,
    pub href: String,
    /// A link was there already.
    pub editing: bool,
}

/// A link's words as markdown writes them: a bracket that would end them
/// early is escaped.
fn link_words(words: &str) -> String {
    words.replace('[', "\\[").replace(']', "\\]")
}

/// A link's address as markdown writes it: one with a space or a bracket
/// that would end it early goes in `<` and `>`.
fn link_href(href: &str) -> String {
    let open = href.matches('(').count();
    let shut = href.matches(')').count();
    if href.contains(char::is_whitespace) || open != shut || href.contains('<') {
        format!("<{}>", href.replace('<', "%3C").replace('>', "%3E"))
    } else {
        href.to_string()
    }
}

/// The faces and size a note is set in, from the settings.
#[derive(Clone, PartialEq)]
pub struct Look {
    pub text_family: SharedString,
    pub mono_family: SharedString,
    /// Code's face among words, where it is not `mono_family`: a smaller,
    /// lighter cut of it (`fonts::cut_mono`), so code stands no larger or
    /// heavier than the words around it.
    pub inline_family: Option<SharedString>,
    pub text_px: f32,
    /// Code's size: a block, a span, a table, a note as written.
    pub mono_px: f32,
    /// The faces behind each, for the characters it lacks (`fonts::cjk_fallbacks`).
    pub text_fallbacks: Option<FontFallbacks>,
    pub mono_fallbacks: Option<FontFallbacks>,
    /// The face Chinese, Japanese and Korean are set in, wherever they
    /// stand, and the faces behind it (`fonts::split_cjk`).
    pub cjk_family: SharedString,
    pub cjk_fallbacks: Option<FontFallbacks>,
}

impl Default for Look {
    fn default() -> Self {
        Self { text_family: "Source Serif 4".into(), mono_family: "JetBrains Mono".into(), inline_family: None, text_px: 16., mono_px: 14., text_fallbacks: None, mono_fallbacks: None, cjk_family: "Noto Serif SC".into(), cjk_fallbacks: None }
    }
}

impl Look {
    /// The face a note's words are set in, with the faces behind it: for
    /// words outside a note that are set as its words are (a page's
    /// greeting), so their Chinese is in the note's CJK face and not the
    /// system's.
    pub fn words(&self) -> Font {
        Font { family: self.text_family.clone(), features: FontFeatures::default(), fallbacks: self.text_fallbacks.clone(), weight: FontWeight::NORMAL, style: FontStyle::Normal }
    }

    /// Words set as a note's are, in `ink`: the English face, and each
    /// stretch of Chinese, Japanese or Korean in the CJK face chosen
    /// (`fonts::split_cjk`), as the editor cuts a line. Named only as a
    /// fallback behind the English face, the CJK face was never found:
    /// the system looks a fallback up among its own faces, not the app's,
    /// so a page's greeting took the system's Chinese whatever was chosen,
    /// and on an iPad Hiragino's, with 仓库 from yet another face.
    pub fn styled(&self, text: impl Into<SharedString>, ink: Hsla) -> StyledText {
        self.styled_at(text, ink, FontWeight::NORMAL)
    }

    /// `styled` at a weight: a locked note's name, bold.
    pub fn styled_at(&self, text: impl Into<SharedString>, ink: Hsla, weight: FontWeight) -> StyledText {
        let text: SharedString = text.into();
        let run = TextRun { len: text.len(), font: Font { weight, ..self.words() }, color: ink, background_color: None, underline: None, strikethrough: None };
        let runs = crate::fonts::split_cjk(&text, vec![run], &self.cjk_family, &self.cjk_fallbacks);
        StyledText::new(text).with_runs(runs)
    }
}

/// A table's corners, as a code plate's.
const TABLE_R: f32 = 8.;
const BLINK: Duration = Duration::from_millis(530);
/// The caret is kept this far from the top and foot of what shows: out
/// of the page's edge fade, which counts as out of sight (`FADE_H` in
/// the shell). The two change together.
const SCROLL_MARGIN: f32 = 28.;

/// `ONYX_TRACE=1` prints what each layout and paint costs, for a probe.
pub(crate) fn tracing() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("ONYX_TRACE").is_some())
}

fn trace(what: &str, since: Instant) {
    if tracing() {
        eprintln!("trace {what} {:.2}ms", since.elapsed().as_secs_f64() * 1000.);
    }
}

/// A stamp on the app's own clock, for the gap between an event and the paint after it.
pub(crate) fn stamp(what: &str) {
    if tracing() {
        static EPOCH: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
        let t = EPOCH.get_or_init(Instant::now).elapsed().as_secs_f64() * 1000.;
        eprintln!("stamp {t:.1} {what}");
    }
}

/// What the system's keyboard asks of the editor between two frames, for
/// a probe: how many asks, and how long they took together. On an iPhone
/// the keyboard asks through gpui's text view, many times a key.
pub(crate) struct Asked(Option<Instant>);

static ASKS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static ASK_NS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub(crate) fn asked() -> Asked {
    Asked(tracing().then(Instant::now))
}

impl Drop for Asked {
    fn drop(&mut self) {
        if let Some(at) = self.0 {
            ASKS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            ASK_NS.fetch_add(at.elapsed().as_nanos() as u64, std::sync::atomic::Ordering::Relaxed);
        }
    }
}

/// The asks since the last telling, said once a frame while there are any.
pub(crate) fn tell_asks() {
    if tracing() {
        let (n, ns) = (ASKS.swap(0, std::sync::atomic::Ordering::Relaxed), ASK_NS.swap(0, std::sync::atomic::Ordering::Relaxed));
        if n > 0 {
            eprintln!("trace asks n={n} {:.2}ms", ns as f64 / 1e6);
        }
    }
}

pub struct Editor {
    doc: Doc,
    /// Whether the files not on this device yet are being looked for (`read_pictures`).
    looking: bool,
    /// What covers the view's foot (`set_covered`).
    covered: f32,
    /// The ground the note is drawn on, which a table's edges fade into.
    ground: Option<Hsla>,
    /// How far each table wider than its room is moved along, by its first
    /// line: kept as its grid is made again.
    table_shift: RefCell<HashMap<usize, f32>>,
    sel: Sel,
    analysis: Analysis,
    mode: Mode,
    look: Look,
    /// Counts the looks set, for the layout's key (`layout_inputs`).
    look_gen: u64,
    focus: FocusHandle,
    /// Counts the text's readings (`reanalyze`), for `version`.
    version: u64,
    /// The scroller the view around the editor puts it in.
    pub scroll: ScrollHandle,
    cache: Rc<RefCell<Cache>>,
    /// An input method's composition: what it has put in so far.
    marked: Option<(Pos, Pos)>,
    blink_at: Instant,
    blinking: bool,
    /// Whether the editor's window is the one in front, as its last layout
    /// found it: the caret blinks and shows only there, as the system's
    /// fields do, so a window behind another app's is not drawn twice a
    /// second for a caret nobody sees.
    active: bool,
    focused: bool,
    /// A drag under way: how the press began (a caret, a word, a line),
    /// and the range that press selected.
    drag: Option<(Grain, Pos, Pos)>,
    /// A link pressed as the note reads, followed at the release unless
    /// the press became a selection, so a selection can begin on a link.
    pressed_link: Option<Target>,
    want_scroll: bool,
    /// The scroll asked moves the note only when the caret is out of
    /// sight: the keyboard handed back from the source pane as it goes,
    /// whose first frames lay the note out still narrow, and a tall
    /// picture under the caret moved the note at each closing.
    scroll_if_hidden: bool,
    /// A file held over the note: where the pointer is in the window, while
    /// it is, for the line that shows where it would land.
    held_at: Option<Point<Pixels>>,
    /// The scroll asked for is to a place gone to (`show_place`).
    scroll_to_read: bool,
    /// The column ↑ and ↓ keep to, in pixels from the words' left.
    preferred_x: Option<f32>,
    /// Where the element was last painted, for an input method's windows.
    origin: Point<Pixels>,
    /// The room kept under the words where a page asks the editor to fill
    /// what is left of it (`fill_page`): the element then runs from its
    /// first line to the page's foot at the words' width, one rectangle
    /// that takes a press and shows the text pointer.
    foot: Option<f32>,
    /// The room at either side of the words that takes a press for them
    /// (`set_sides`).
    sides: f32,
    /// The pointer's shape over the page, and where it last was.
    pointer: CursorStyle,
    pointer_at: (f32, f32),
    read_only: bool,
    /// The phrase the find bar looks for, every place it is in the note,
    /// and which of them the bar stands on. The one stood on is the
    /// selection; the rest are washed.
    find_query: String,
    find: Rc<Vec<(Pos, Pos)>>,
    find_at: usize,
    /// The places on the note's PDFs (`pages.rs`), and every place of
    /// both in the note's order: a place in the text, or one on a page.
    find_pages: Rc<Vec<pages::PageHit>>,
    find_order: Vec<(bool, usize)>,
    /// A place on a line to bring into view in place of the caret: its
    /// line, and its top and height in the line's row.
    want_spot: Option<(usize, f32, f32)>,
    /// The pictures a note holds, and where the note is, to find them.
    pictures: Rc<RefCell<Pictures>>,
    writing: writing::Writing,
    /// Where the pointer is in a table, and a drag of its edges or handles.
    hover: Option<cells::Hover>,
    table_drag: Option<cells::TableDrag>,
    /// A row's or a column's move as it shows, the one just let go as it
    /// settles, and how far the card stood from its slot (`cells.rs`).
    move_show: Option<cells::MoveShow>,
    settle: Option<cells::Settle>,
    card_from: f32,
    /// A table's columns as a drag has them: its first line, and each width.
    hold: Option<(usize, Vec<f32>)>,
    /// The picture the pointer is over, a drag of its side, and its width
    /// as the drag has it (`picture.rs`).
    pic_hover: Option<picture::PicHover>,
    pic_drag: Option<picture::PicDrag>,
    pic_hold: Option<(usize, f32)>,
    /// A finger's hold on the words, an end of the selection or the caret
    /// under way, and the system's edit menu over the selection (`touch.rs`).
    grab: Option<touch::Grab>,
    menu_wanted: bool,
    menu_for: Option<Sel>,
    /// The frames of the files the note embeds, by file and which of its
    /// frames (`pages.rs`, `embed.rs`).
    embeds: HashMap<(PathBuf, usize), Entity<crate::embed::Embed>>,
    /// The note's cards (`card.rs`), by their link and which of its they are.
    cards: HashMap<(String, usize), Entity<crate::card::Card>>,
    /// A large card's bar, by its card.
    card_bars: HashMap<(String, usize), Entity<crate::embed::Embed>>,
}

/// What the words at the caret have (`Editor::here`): a heading's size,
/// the marks around them, their line's kind, whether there is a change to
/// take back or do again, and whether a piece is selected, which takes
/// none of it.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub(crate) struct Here {
    pub heading: usize,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub strike: bool,
    pub code: bool,
    pub link: bool,
    pub list: Option<ListKind>,
    pub quote: bool,
    pub undo: bool,
    pub redo: bool,
    pub piece: bool,
}

/// The kinds of list a line is made an item of (`Editor::toggle_list`).
#[derive(Clone, Copy, PartialEq)]
enum Making {
    Bullets,
    Numbers,
    Tasks,
}

/// Where a line's own words begin, past the quote it is in.
fn body_of(text: &str) -> usize {
    quote_line(text).map_or(0, |(_, body)| body)
}

/// The change that makes a line a heading of `size`, or with 0 plain: its
/// `#`s, in a quote too. A list's item made one leaves its list, whose
/// marker would stand among the heading's words.
fn heading_change(text: &str, size: usize) -> Option<(Range<usize>, String)> {
    let body = body_of(text);
    let rest = &text[body..];
    let marks = match heading_marks(rest) {
        0 => 0,
        n => (n + 1).min(rest.len()),
    };
    let item = if size > 0 { list_line(rest).map_or(0, |i| i.indent.len() + i.marker.len()) } else { 0 };
    let cut = marks.max(item);
    (!text.trim().is_empty() || cut > 0 || size > 0).then(|| (body..body + cut, if size == 0 { String::new() } else { format!("{} ", "#".repeat(size)) }))
}

/// The change that makes a line an item of a list, the `nth` of its kind,
/// or takes its marker off. Another kind's marker gives way to it, and so
/// do a heading's `#`s, which would stand among the item's words.
fn list_change(text: &str, nth: usize, kind: Making, off: bool) -> Option<(Range<usize>, String)> {
    let body = body_of(text);
    let item = list_line(&text[body..]);
    let indent = body + item.as_ref().map_or(text[body..].len() - text[body..].trim_start_matches([' ', '\t']).len(), |i| i.indent.len());
    let marker = match &item {
        Some(i) => i.marker.len(),
        None => match heading_marks(&text[indent..]) {
            0 => 0,
            n => (n + 1).min(text.len() - indent),
        },
    };
    let put = match kind {
        _ if off => String::new(),
        Making::Bullets => "- ".to_string(),
        Making::Numbers => format!("{}. ", nth + 1),
        Making::Tasks => "- [ ] ".to_string(),
    };
    (marker > 0 || !put.is_empty()).then_some((indent..indent + marker, put))
}

/// How many `#` make a line a heading, none when it is not one.
fn heading_marks(text: &str) -> usize {
    let n = text.bytes().take_while(|b| *b == b'#').count();
    if (1..=6).contains(&n) && (text.len() == n || text.as_bytes()[n] == b' ') { n } else { 0 }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Grain {
    Char,
    Word,
    Line,
}

impl Grain {
    /// What a press selects by the count the system gives it. A Mac's
    /// count can be 0 (Apple's own samples take `clickCount <= 1` as a
    /// single click), and 0 is a single press: taken for a third, it
    /// selected the whole paragraph under one click.
    fn of_clicks(clicks: usize) -> Grain {
        match clicks {
            0 | 1 => Grain::Char,
            2 => Grain::Word,
            _ => Grain::Line,
        }
    }
}

impl EventEmitter<EditorEvent> for Editor {}

impl Focusable for Editor {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

/// A caret's place on the page, from the element's top left.
#[derive(Clone, Copy)]
struct CaretAt {
    x: f32,
    /// The line it stands on: what ↑ and ↓ step from and the view keeps in sight.
    y: f32,
    h: f32,
    /// The caret itself, in the middle of that line.
    bar_y: f32,
    bar_h: f32,
}

impl CaretAt {
    fn new(x: f32, y: f32, h: f32, bar_h: f32) -> Self {
        Self { x, y, h, bar_y: y + ((h - bar_h) / 2.).floor(), bar_h }
    }
}

// -- the editor -------------------------------------------------------------

impl Editor {
    pub fn new(cx: &mut Context<Self>) -> Self {
        // Its pictures leave the GPU with it, however its tab went (closed,
        // the note gone from the disk, the vault shown or closed, the menu
        // bar note's): what `let_pictures_go` did not let go of already.
        cx.on_release(|e: &mut Self, cx| {
            let images: Vec<_> = e.pictures.borrow_mut().drawn.drain().map(|(_, image)| image).collect();
            if !images.is_empty() {
                cx.defer(move |cx| images.into_iter().for_each(|image| cx.drop_image(image, None)));
            }
        })
        .detach();
        Self {
            looking: false,
            covered: 0.,
            ground: None,
            table_shift: RefCell::default(),
            doc: Doc::default(),
            sel: Sel::default(),
            analysis: markdown::analyze(""),
            mode: Mode::Live,
            look: Look::default(),
            look_gen: 0,
            focus: cx.focus_handle(),
            version: 0,
            scroll: ScrollHandle::new(),
            cache: Rc::new(RefCell::new(Cache::default())),
            marked: None,
            blink_at: Instant::now(),
            blinking: false,
            active: true,
            focused: false,
            drag: None,
            pressed_link: None,
            want_scroll: false,
            scroll_if_hidden: false,
            held_at: None,
            scroll_to_read: false,
            preferred_x: None,
            origin: Point::default(),
            foot: None,
            sides: 0.,
            pointer: CursorStyle::IBeam,
            pointer_at: (0., 0.),
            read_only: false,
            find_query: String::new(),
            find: Rc::new(Vec::new()),
            find_pages: Rc::new(Vec::new()),
            find_order: Vec::new(),
            want_spot: None,
            find_at: 0,
            pictures: Rc::default(),
            writing: writing::Writing::default(),
            hover: None,
            table_drag: None,
            move_show: None,
            settle: None,
            card_from: 0.,
            hold: None,
            pic_hover: None,
            pic_drag: None,
            pic_hold: None,
            grab: None,
            menu_wanted: false,
            menu_for: None,
            embeds: HashMap::new(),
            cards: HashMap::new(),
            card_bars: HashMap::new(),
        }
    }

    /// Where the note is, which a picture's path goes by.
    /// What the note knows of the files it shows, shared with its frames;
    /// a tab's frame takes it too (`shell/library.rs`).
    pub(crate) fn store(&self) -> Rc<RefCell<Pictures>> {
        self.pictures.clone()
    }

    pub fn set_place(&mut self, note: PathBuf, vault: Option<PathBuf>, cx: &mut Context<Self>) {
        let mut pictures = self.pictures.borrow_mut();
        if pictures.note != note || pictures.vault != vault {
            pictures.note = note;
            pictures.vault = vault;
            pictures.found.clear();
            pictures.found_any.clear();
            pictures.files = None;
            cx.notify();
        }
    }

    /// What a layout goes by, as things stand.
    fn reader(&self) -> Reader<'_> {
        let revealing = self.revealing();
        Reader {
            doc: &self.doc,
            analysis: &self.analysis,
            look: &self.look,
            rhythm: Rhythm::of(&self.look),
            mode: self.mode,
            sel: revealing.then(|| self.sel.range()),
            issues: if self.locked() { &[] } else { self.writing.shown(&self.doc) },
            quiet: self.writing.quiet(&self.doc, self.sel),
            pictures: &self.pictures,
            hold: self.hold.as_ref(),
            across: Default::default(),
            nested: false,
            resize: self.pic_hold,
        }
    }

    /// Another note's text: the history, the selection and the scroll start over.
    pub fn set_text(&mut self, text: &str, cx: &mut Context<Self>) {
        self.doc = Doc::from_text(text);
        self.sel = Sel::default();
        self.marked = None;
        self.drag = None;
        self.preferred_x = None;
        self.scroll.set_offset(point(px(0.), px(0.)));
        self.reanalyze();
        self.check_afresh(cx);
        cx.notify();
    }

    /// The text as the disk has it, when nothing was typed: the caret and
    /// the history are kept where the text still has them.
    pub fn replace_text_quietly(&mut self, text: &str, cx: &mut Context<Self>) {
        if self.doc.text() == text {
            return;
        }
        let keep = self.sel;
        self.doc = Doc::from_text(text);
        self.sel = Sel { anchor: self.doc.clamp(keep.anchor), head: self.doc.clamp(keep.head) };
        self.marked = None;
        self.reanalyze();
        self.check_afresh(cx);
        cx.notify();
    }

    pub fn text(&self) -> String {
        self.doc.text()
    }


    /// A change of how the note is shown. The keyboard stays where it
    /// is: a caret placed stays placed, and a note left by a click in the
    /// margin keeps reading whole, whichever mode follows.
    pub fn set_mode(&mut self, mode: Mode, cx: &mut Context<Self>) {
        if self.mode != mode {
            let was_reading = self.mode == Mode::Reading;
            self.mode = mode;
            self.marked = None;
            self.hold_objects();
            self.want_scroll = true;
            if was_reading && self.focused {
                self.kick_blink(cx);
            }
            cx.notify();
        }
    }

    // -- find ---------------------------------------------------------------

    /// Every place the phrase is in the note, and the bar on the first
    /// at or after the caret, which becomes the selection. The count.
    pub fn set_find(&mut self, query: &str, cx: &mut Context<Self>) -> usize {
        self.find_query = query.trim().to_string();
        let was = self.sel.range().0;
        self.refind();
        self.find_at = (0..self.find_order.len()).position(|i| self.found_at(i) >= was).unwrap_or(0);
        if self.find_order.is_empty() {
            cx.notify();
        } else {
            self.find_go(cx);
        }
        self.find_order.len()
    }

    /// Where the find's `i`th place stands in the note: a place on a
    /// PDF's page after any in its line's words.
    fn found_at(&self, i: usize) -> Pos {
        match self.find_order.get(i) {
            Some(&(false, k)) => self.find[k].0,
            Some(&(true, k)) => Pos::new(self.find_pages[k].line, usize::MAX),
            None => Pos::new(usize::MAX, 0),
        }
    }

    pub fn clear_find(&mut self, cx: &mut Context<Self>) {
        self.find_query.clear();
        self.find = Rc::new(Vec::new());
        self.find_pages = Rc::new(Vec::new());
        self.find_order.clear();
        self.find_at = 0;
        cx.notify();
    }

    /// The matches found again, as the text is now.
    pub(super) fn refind(&mut self) {
        let found: Vec<(Pos, Pos)> = if self.find_query.is_empty() {
            Vec::new()
        } else {
            let text = self.doc.text();
            onyx_core::search::find_all(&text, &self.find_query).into_iter().map(|r| (self.doc.pos_of(r.start), self.doc.pos_of(r.end))).collect()
        };
        let pages = if self.find_query.is_empty() { Vec::new() } else { self.find_on_pages(&self.find_query) };
        // Both in the note's order: a page's places after its line's words.
        let mut order: Vec<(bool, usize)> = (0..found.len()).map(|k| (false, k)).chain((0..pages.len()).map(|k| (true, k))).collect();
        let key = |&(page, k): &(bool, usize)| if page { (pages[k].line, usize::MAX, pages[k].page, pages[k].from) } else { (found[k].0.line, found[k].0.col, 0, 0) };
        order.sort_by_key(key);
        self.find = Rc::new(found);
        self.find_pages = Rc::new(pages);
        self.find_order = order;
        if self.find_at >= self.find_order.len() {
            self.find_at = 0;
        }
    }

    pub(super) fn find_go(&mut self, cx: &mut Context<Self>) {
        let Some(&(page, k)) = self.find_order.get(self.find_at) else { return };
        if page {
            let hit = self.find_pages[k].clone();
            self.find_go_page(&hit, cx);
            return;
        }
        let (a, b) = self.find[k];
        self.sel = Sel { anchor: a, head: b };
        self.preferred_x = None;
        self.want_scroll = true;
        self.kick_blink(cx);
        cx.notify();
    }

    /// The next match, or the one before, round the ends.
    pub fn find_step(&mut self, delta: i64, cx: &mut Context<Self>) {
        let n = self.find_order.len() as i64;
        if n == 0 {
            return;
        }
        self.find_at = (self.find_at as i64 + delta).rem_euclid(n) as usize;
        self.find_go(cx);
    }

    pub fn find_count(&self) -> usize {
        self.find_order.len()
    }

    pub fn find_at(&self) -> usize {
        self.find_at
    }

    /// Whether the note takes no change: a note that is read only, or
    /// one shown as it reads. Nothing else about it is less: it selects,
    /// copies and finds as any note does, so the lock is on what changes
    /// the text, each change checking it, and never on the pointer or
    /// the keyboard. A task's box is the one thing ticked through it
    /// (`toggle_task_on`).
    /// The note is read, not written: a press on a card opens it.
    pub(crate) fn reads(&self) -> bool {
        self.mode == Mode::Reading
    }

    pub(crate) fn locked(&self) -> bool {
        self.read_only || self.mode == Mode::Reading
    }

    /// Whether the marks around the caret are shown: only while the
    /// keyboard is in the editor, and never as the note reads, which is
    /// Edit's own drawing with every mark away and nothing to type in.
    fn revealing(&self) -> bool {
        self.focused && self.mode != Mode::Reading
    }

    pub fn set_look(&mut self, look: Look, cx: &mut Context<Self>) {
        if self.look != look {
            for frame in self.embeds.values() {
                frame.update(cx, |m, cx| m.set_look(look.clone(), cx));
            }
            self.look = look;
            self.look_gen += 1;
            cx.notify();
        }
    }

    /// For a probe: words typed as the input method would type them.
    pub fn type_text(&mut self, text: &str, cx: &mut Context<Self>) {
        for ch in text.chars() {
            self.insert(&ch.to_string(), cx);
        }
    }

    /// For a probe: where each line stands.
    pub fn line_tops(&self) -> Vec<f32> {
        self.cache.borrow().tops.clone()
    }

    /// For a probe: the caret at the end, and the view with it.
    pub fn move_to_end(&mut self, cx: &mut Context<Self>) {
        let end = self.doc.end();
        self.move_to(end, false, cx);
    }

    /// The editor fills what is left of the page it is on, with `foot` of
    /// room kept under the last line: for a page that is a flex column.
    pub fn fill_page(&mut self, foot: f32) {
        self.foot = Some(foot);
    }

    /// The room at either side of the words that is their own too: a press
    /// there goes to the line it is beside.
    pub fn set_sides(&mut self, sides: f32) {
        self.sides = sides;
    }

    /// How much of the view's foot something over the page covers (the
    /// bar over an iPhone's keyboard): the caret is kept above it.
    /// The ground the note is drawn on.
    pub fn set_ground(&mut self, ground: Hsla) {
        self.ground = Some(ground);
    }

    /// A table wider than its room moved along by `dx`, a finger's or the
    /// wheel's. True when it moved.
    /// Whether `x`, from the element's left, is in what shows of the table
    /// `line` is a row of. True on any other line.
    fn table_shows(&self, line: usize, x: f32, cache: &crate::layout::Cache) -> bool {
        match cache.entries.get(line).map(|e| &*e.row) {
            Some(Row::Table(t)) => x >= t.inset - 1. && x <= t.inset + t.grid.shown() + 1.,
            _ => true,
        }
    }

    /// A table wider than its room is moved along so the caret's cell
    /// shows whole, or the caret itself in a cell wider than the room, as
    /// the page brings the caret's line into sight. Whether it moved.
    fn slide_to_caret(&self) -> bool {
        let head = self.sel.head;
        let cache = self.cache.borrow();
        let Some(Row::Table(t)) = cache.entries.get(head.line).map(|e| &*e.row) else { return false };
        if !t.grid.wide() {
            return false;
        }
        let c = t.column_of(head.col);
        let (Some(flow), Some(at), Some(w)) = (t.cells.get(c), t.grid.xs.get(c), t.grid.cols.get(c)) else { return false };
        let (now, room) = (t.grid.shift.get(), t.grid.shown());
        let (from, to) = if *w <= room {
            (*at, at + w)
        } else {
            let x = at + crate::layout::CELL_X + flow.caret(head.col).0;
            let air = crate::layout::CELL_X.min(room / 4.);
            (x - air, x + air)
        };
        let want = if from < now { from } else if to > now + room { to - room } else { now };
        let want = want.clamp(0., t.grid.reach());
        if (want - now).abs() < 0.01 {
            return false;
        }
        t.grid.shift.set(want);
        let first = cache.grids.iter().find(|(_, (_, g))| Rc::ptr_eq(g, &t.grid)).map(|(f, _)| *f);
        if let Some(first) = first {
            self.table_shift.borrow_mut().insert(first, want);
        }
        true
    }

    pub fn shift_table(&mut self, first: usize, dx: f32, cx: &mut Context<Self>) -> bool {
        let cache = self.cache.borrow();
        let Some((_, grid)) = cache.grids.get(&first) else { return false };
        let now = grid.shift.get();
        let to = (now - dx).clamp(0., grid.reach());
        if (to - now).abs() < 0.01 {
            return false;
        }
        grid.shift.set(to);
        self.table_shift.borrow_mut().insert(first, to);
        cx.notify();
        true
    }

    pub fn set_covered(&mut self, covered: f32) {
        if self.covered != covered {
            self.covered = covered;
            self.want_scroll |= self.focused;
        }
    }

    /// Whether `y`, from the element's top, is under the last line: in the
    /// room a filled page leaves there.
    fn under_words(&self, y: f32) -> bool {
        y >= self.cache.borrow().total
    }

    /// Whether a press at (`x`, `y`) is for the line after the last: under
    /// the words, or beside the foot of a picture the note ends in.
    fn below_all(&self, x: f32, y: f32) -> bool {
        self.under_words(y) || self.beside_last(x, y)
    }

    /// A press under the words: the caret at their end, as on a page of
    /// paper, the selection run there with ⇧, and a drag from it selects
    /// back up. Under a picture, a file, a card or a table the note ends
    /// in, a line of its own to write on is opened first.
    fn press_below(&mut self, shift: bool, window: &mut Window, cx: &mut Context<Self>) {
        stamp("press below");
        if !self.focus.is_focused(window) {
            window.focus(&self.focus, cx);
        }
        // The keyboard a finger put away comes out again, as at a press in
        // the words.
        if cfg!(target_os = "ios") && !self.locked() {
            window.request_virtual_keyboard();
        }
        self.pressed_link = None;
        self.preferred_x = None;
        if !shift {
            self.open_last_line(cx);
        }
        self.move_to(self.doc.end(), shift, cx);
        let end = self.sel.head;
        self.drag = Some((Grain::Char, end, end));
        self.kick_blink(cx);
    }

    pub fn has_selection(&self) -> bool {
        let (a, b) = self.sel.range();
        a != b
    }

    /// The link at a point of the page, as its menu needs it.
    fn link_at(&self, x: f32, y: f32) -> Option<MenuLink> {
        let Some(Hit::Link(target)) = self.hit(x, y) else { return None };
        let p = self.pos_at(x, y, &self.cache.borrow())?;
        let at = self.doc.offset_of(p);
        let (url, note) = match target {
            Target::Link(url) => (Some(url), None),
            Target::Note(name) => (None, Some(name)),
        };
        let span = self.analysis.line_spans[p.line].iter().map(|&ix| &self.analysis.spans[ix]).find(|s| matches!(s.kind, SpanKind::Link(_) | SpanKind::WikiLink(_) | SpanKind::Image(_)) && s.range.start <= at && at <= s.range.end);
        let slice = |a: usize, b: usize| self.doc.slice(self.doc.pos_of(a), self.doc.pos_of(b));
        let (words, raw) = span.map(|s| (slice(s.open.end, s.close.start), slice(s.range.start, s.range.end))).unwrap_or_default();
        Some(MenuLink { url, note, words, raw })
    }

    /// A right click off a link: a press inside the selection leaves it,
    /// one on a word selects the word, as a Mac's text does, and one on
    /// nothing puts the caret there, for a paste.
    fn select_for_menu(&mut self, x: f32, y: f32, cx: &mut Context<Self>) {
        let Some(p) = self.pos_at(x, y, &self.cache.borrow()) else { return };
        let (a, b) = self.sel.range();
        if a != b && a <= p && p <= b {
            return;
        }
        let (from, to) = self.grain_range(p, Grain::Word);
        self.sel = if from != to && !self.doc.slice(from, to).trim().is_empty() { Sel { anchor: from, head: to } } else { Sel::caret(p) };
        self.preferred_x = None;
        self.kick_blink(cx);
    }

    fn follow(&mut self, target: Target, cx: &mut Context<Self>) {
        match target {
            Target::Link(url) => cx.emit(EditorEvent::OpenLink(url)),
            Target::Note(name) => cx.emit(EditorEvent::OpenNote(name)),
        }
    }

    /// For a script: the caret to the start of a line, as a key moves it.
    pub fn move_to_line(&mut self, line: usize, cx: &mut Context<Self>) {
        self.move_to(Pos { line, col: 0 }, false, cx);
    }

    /// For a probe: the selection's anchor and head, line and byte.
    pub fn selection_ends(&self) -> ((usize, usize), (usize, usize)) {
        ((self.sel.anchor.line, self.sel.anchor.col), (self.sel.head.line, self.sel.head.col))
    }

    pub fn selection_text(&self) -> String {
        let (a, b) = self.sel.range();
        self.doc.slice(a, b)
    }

    /// What ⌘C takes: the file's own text, or as the note reads the words
    /// that show and nothing that does not.
    pub fn copied_text(&self) -> String {
        if self.mode == Mode::Reading {
            self.shown_text()
        } else {
            self.selection_text()
        }
    }

    /// The selection as it reads: each line by the rule that hides its
    /// marks in the drawing (`hidden_on`), with the lines drawn as no
    /// words (a fence, a rule, a heading's underline, a table's bar row)
    /// left out, and a table's rows as their cells, a tab between them,
    /// whole, since a table is selected a line at a time.
    fn shown_text(&self) -> String {
        let (a, b) = self.sel.range();
        if a == b {
            return String::new();
        }
        let mut lines = Vec::new();
        for line in a.line..=b.line {
            let text = self.doc.line(line);
            let from = if line == a.line { a.col } else { 0 };
            let to = if line == b.line { b.col } else { text.len() };
            match &self.analysis.lines[line].kind {
                LineKind::FenceOpen(_) | LineKind::FenceClose | LineKind::SetextUnderline | LineKind::Rule => {}
                LineKind::TableFirst(t) | LineKind::TableRow(t) if a.line != b.line || self.cell_of(a).is_none() => {
                    let table = &self.analysis.tables[*t];
                    if let Some(cells) = table.row_of(line).and_then(|r| table.rows.get(r)) {
                        lines.push(cells.join("\t"));
                    }
                }
                _ => lines.push(markdown::visible_part(text, from, to, &self.hidden_on(line))),
            }
        }
        lines.join("\n")
    }

    fn reanalyze(&mut self) {
        self.analysis = markdown::analyze(&self.doc.text());
        self.version += 1;
    }

    /// A count that moves whenever the text may have changed, by any way,
    /// for a view of the same text to follow it (`source.rs`).
    pub(crate) fn version(&self) -> u64 {
        self.version
    }

    /// The byte of the text the caret is at.
    pub(crate) fn caret_byte(&self) -> usize {
        self.doc.offset_of(self.sel.head)
    }

    /// The caret put at a byte of the text, the keyboard here and the view
    /// brought to it: from the source pane as it goes (`source.rs`).
    pub(crate) fn put_caret_at(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.sel = Sel::caret(self.doc.pos_of(at.min(self.doc.text().len())));
        self.hold_objects();
        self.want_scroll = true;
        self.scroll_if_hidden = true;
        window.focus(&self.focus, cx);
        cx.notify();
    }

    /// The spelling and grammar marks as the note shows them, in bytes of
    /// its text.
    pub(crate) fn shown_issues(&self) -> &[onyx_core::check::Issue] {
        if self.locked() { &[] } else { self.writing.shown(&self.doc) }
    }

    /// A count that moves whenever `shown_issues` may have changed.
    pub(crate) fn issues_gen(&self) -> u64 {
        self.writing.issues_gen * 2 + self.locked() as u64
    }

    /// After every change: the text read again, numbered lists put
    /// right, the caret shown, the view around told.
    fn after_edit(&mut self, cx: &mut Context<Self>) {
        stamp("after_edit");
        // A word an input method was composing is not where it was once the
        // text changed under it: kept, its place was read past a line's end
        // at the next key, and the app quit (Emaki).
        self.marked = None;
        let started = Instant::now();
        self.reanalyze();
        self.renumber();
        trace("after_edit(analyze+renumber)", started);
        if !self.find_query.is_empty() {
            self.refind();
        }
        let started = Instant::now();
        let old = self.text_changed(cx);
        self.give_capital(&old, cx);
        trace("after_edit(writing)", started);
        // A line a change made a picture's (one just typed) is one piece
        // from then on, selected whole: its words never show.
        self.hold_objects();
        self.want_scroll = true;
        self.preferred_x = None;
        self.kick_blink(cx);
        cx.emit(EditorEvent::Changed);
        cx.notify();
    }

    fn after_move(&mut self, cx: &mut Context<Self>) {
        self.hold_objects();
        self.want_scroll = true;
        self.kick_blink(cx);
        cx.notify();
    }

    /// Numbered lists count from their first item, as Obsidian keeps
    /// them, whatever was typed; one step of undo with the change before it.
    fn renumber(&mut self) {
        let mut changes = Vec::new();
        for list in self.analysis.lists.iter().filter(|l| l.ordered) {
            let mut expected: Option<u64> = None;
            for &line in &list.items {
                let Some(mark) = self.analysis.lines[line].list.as_ref() else { continue };
                let ListKind::Ordered(n) = mark.kind else { continue };
                let want = expected.unwrap_or(n);
                if n != want {
                    let text = self.doc.line(line);
                    let digits = text[mark.marker.start..].chars().take_while(|c| c.is_ascii_digit()).count();
                    changes.push((Pos::new(line, mark.marker.start), Pos::new(line, mark.marker.start + digits), want.to_string()));
                }
                expected = Some(want + 1);
            }
        }
        if changes.is_empty() {
            return;
        }
        // The caret stays with its line, moved by what its own number grew.
        let mut sel = self.sel;
        for (from, to, text) in &changes {
            for p in [&mut sel.anchor, &mut sel.head] {
                if p.line == from.line && p.col >= to.col {
                    p.col = p.col + text.len() - (to.col - from.col);
                }
            }
        }
        let before = self.sel;
        self.doc.replace_many(changes, before, sel);
        self.sel = sel;
        self.reanalyze();
    }

    fn kick_blink(&mut self, cx: &mut Context<Self>) {
        self.blink_at = Instant::now();
        if self.blinking {
            return;
        }
        self.blinking = true;
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(BLINK).await;
                let go_on = this
                    .update(cx, |e, cx| {
                        cx.notify();
                        e.focused && e.active && e.mode != Mode::Reading
                    })
                    .unwrap_or(false);
                if !go_on {
                    let _ = this.update(cx, |e, _| e.blinking = false);
                    break;
                }
            }
        })
        .detach();
    }

    fn caret_shown(&self) -> bool {
        self.revealing() && self.active && ((self.blink_at.elapsed().as_millis() / BLINK.as_millis()) % 2 == 0)
    }

    /// Its window went (the menu bar note's, which is made again at each
    /// opening): nothing draws it to say so, and its caret would blink on
    /// for no one.
    pub(crate) fn window_gone(&mut self) {
        self.active = false;
    }

    // -- edits --------------------------------------------------------------

    /// `text` in place of the selection.
    fn insert(&mut self, text: &str, cx: &mut Context<Self>) {
        if self.locked() {
            return;
        }
        if !text.is_empty() {
            self.open_under_object();
        }
        let (a, b) = self.sel.range();
        let text = self.cell_words(text);
        let end = self.doc.replace(a, b, &text, self.sel);
        self.sel = Sel::caret(end);
        self.after_edit(cx);
    }

    fn replace_range(&mut self, a: Pos, b: Pos, text: &str, cx: &mut Context<Self>) -> Pos {
        let end = self.doc.replace(a, b, text, self.sel);
        self.sel = Sel::caret(end);
        self.after_edit(cx);
        end
    }

    fn enter(&mut self, _: &Enter, _: &mut Window, cx: &mut Context<Self>) {
        if self.locked() {
            return;
        }
        if self.in_cell() {
            self.cell_down(cx);
            return;
        }
        if self.object_enter(cx) {
            return;
        }
        if !self.sel.is_caret() {
            self.insert("\n", cx);
            return;
        }
        let at = self.sel.head;
        let text = self.doc.line(at.line).to_string();
        // A line in a list item or a fenced block: the new line takes the
        // indent the block takes, which is not drawn, so it stays in the
        // block and its words start where the line's do.
        if let Some(lead) = self.analysis.lines.get(at.line).filter(|i| i.list.is_none() && i.kind != LineKind::Blank && !i.lead.is_empty() && at.col >= i.lead.end).map(|i| i.lead.end) {
            self.insert(&format!("\n{}", &text[..lead]), cx);
            self.doc.end_step();
            return;
        }
        let (quote_depth, body_start) = quote_line(&text).unwrap_or((0, 0));
        let quote_prefix = "> ".repeat(quote_depth);
        if let Some(item) = list_line(&text[body_start..]) {
            let marker_end = body_start + item.indent.len() + item.marker.len();
            if at.col >= marker_end {
                if item.body.trim().is_empty() && at.col == text.len() {
                    // An empty item ends the list: its marker goes.
                    self.replace_range(Pos::new(at.line, 0), Pos::new(at.line, text.len()), &quote_prefix, cx);
                } else {
                    let line = format!("\n{quote_prefix}{}{}", item.indent, next_marker(&item));
                    self.insert(&line, cx);
                }
                self.doc.end_step();
                return;
            }
        } else if quote_depth > 0 && at.col >= body_start {
            if text[body_start..].trim().is_empty() && at.col == text.len() {
                self.replace_range(Pos::new(at.line, 0), Pos::new(at.line, text.len()), "", cx);
            } else {
                self.insert(&format!("\n{quote_prefix}"), cx);
            }
            self.doc.end_step();
            return;
        }
        self.insert("\n", cx);
        self.doc.end_step();
    }

    fn new_line(&mut self, _: &NewLine, _: &mut Window, cx: &mut Context<Self>) {
        if !self.locked() && self.object_enter(cx) {
            return;
        }
        self.insert("\n", cx);
        self.doc.end_step();
    }

    /// The lines the selection touches.
    fn selected_lines(&self) -> Range<usize> {
        let (a, b) = self.sel.range();
        a.line..b.line + 1
    }

    fn tab(&mut self, _: &Tab, _: &mut Window, cx: &mut Context<Self>) {
        self.indent(true, cx);
    }

    /// A list's items a level in. Off a list the Tab key types a tab,
    /// and the bar's button over an iPhone's keyboard (`MakeIndent`)
    /// does nothing, a tab in the middle of a word being no indent.
    fn indent(&mut self, key: bool, cx: &mut Context<Self>) {
        if self.locked() {
            return;
        }
        if self.in_cell() {
            self.cell_next(cx);
            return;
        }
        let lines: Vec<usize> = self.selected_lines().filter(|l| list_line(self.doc.line(*l)).is_some()).collect();
        if lines.is_empty() {
            if key {
                self.insert("\t", cx);
            }
            return;
        }
        let before = self.sel;
        let mut sel = self.sel;
        for p in [&mut sel.anchor, &mut sel.head] {
            if lines.contains(&p.line) {
                p.col += 1;
            }
        }
        let changes = lines.iter().map(|&l| (Pos::new(l, 0), Pos::new(l, 0), "\t".to_string())).collect();
        self.doc.replace_many(changes, before, sel);
        self.sel = sel;
        self.after_edit(cx);
    }

    fn outdent(&mut self, _: &Outdent, _: &mut Window, cx: &mut Context<Self>) {
        if self.locked() {
            return;
        }
        if self.in_cell() {
            self.cell_prev(cx);
            return;
        }
        let mut changes = Vec::new();
        let mut sel = self.sel;
        for l in self.selected_lines() {
            let text = self.doc.line(l);
            if list_line(text).is_none() {
                continue;
            }
            let cut = if text.starts_with('\t') { 1 } else { text.len() - text.trim_start_matches(' ').len().max(text.len().saturating_sub(4)).min(text.len()) };
            let cut = if text.starts_with('\t') { cut } else { (text.len() - text.trim_start_matches(' ').len()).min(4) };
            if cut == 0 {
                continue;
            }
            changes.push((Pos::new(l, 0), Pos::new(l, cut), String::new()));
            for p in [&mut sel.anchor, &mut sel.head] {
                if p.line == l {
                    p.col = p.col.saturating_sub(cut);
                }
            }
        }
        if changes.is_empty() {
            return;
        }
        let before = self.sel;
        self.doc.replace_many(changes, before, sel);
        self.sel = sel;
        self.after_edit(cx);
    }

    fn backspace(&mut self, _: &Backspace, _: &mut Window, cx: &mut Context<Self>) {
        if self.locked() {
            return;
        }
        if self.object_back(cx) {
            return;
        }
        if !self.sel.is_caret() {
            self.insert("", cx);
            return;
        }
        let at = self.sel.head;
        if let Some(from) = self.back_stop(at) {
            if from != at {
                self.replace_range(from, at, "", cx);
            }
            return;
        }
        // Where a line's words begin past the indent its list item or its
        // fence takes, which is not drawn: the line joins the one before,
        // as a line with no indent does, and no space no one sees goes.
        if at.line > 0 && self.analysis.lines.get(at.line).is_some_and(|i| i.list.is_none() && !i.lead.is_empty() && i.lead.end == at.col) {
            let prev = Pos::new(at.line - 1, self.doc.line(at.line - 1).len());
            self.replace_range(prev, at, "", cx);
            return;
        }
        let text = self.doc.line(at.line);
        // Right after a list marker with nothing typed yet, or where an
        // item's words begin with the marker drawn in the margin: the
        // marker goes, and not a character of it no one sees.
        if let Some(item) = list_line(text) {
            let marker_end = item.indent.len() + item.marker.len();
            if at.col == marker_end && (item.body.is_empty() || self.floor(at.line) == marker_end) {
                self.replace_range(Pos::new(at.line, item.indent.len()), Pos::new(at.line, marker_end), "", cx);
                self.doc.end_step();
                return;
            }
        }
        let from = self.doc.prev_grapheme(at);
        if from != at {
            self.replace_range(from, at, "", cx);
        }
    }

    fn delete(&mut self, _: &Delete, _: &mut Window, cx: &mut Context<Self>) {
        if self.locked() {
            return;
        }
        if self.object_forward(cx) {
            return;
        }
        if !self.sel.is_caret() {
            self.insert("", cx);
            return;
        }
        let at = self.sel.head;
        let to = self.forward_stop(at).unwrap_or_else(|| self.doc.next_grapheme(at));
        if to != at {
            self.replace_range(at, to, "", cx);
        }
    }

    fn delete_word_back(&mut self, _: &DeleteWordBack, _: &mut Window, cx: &mut Context<Self>) {
        if self.locked() {
            return;
        }
        if !self.sel.is_caret() {
            self.insert("", cx);
            return;
        }
        let at = self.sel.head;
        let from = self.in_this_cell(at, self.doc.word_left(at));
        if from != at {
            self.replace_range(from, at, "", cx);
        }
        self.doc.end_step();
    }

    fn delete_line_back(&mut self, _: &DeleteLineBack, _: &mut Window, cx: &mut Context<Self>) {
        if self.locked() {
            return;
        }
        let at = self.sel.head;
        let from = if at.col > 0 { Pos::new(at.line, 0) } else { self.doc.prev_grapheme(at) };
        let from = self.in_this_cell(at, from);
        if from != at {
            self.replace_range(from, at, "", cx);
            self.doc.end_step();
        }
    }

    /// ⌘A takes a cell first, its words being a text of their own; again,
    /// the note.
    fn select_all(&mut self, _: &input::SelectAll, _: &mut Window, cx: &mut Context<Self>) {
        let cell = self.cell_of(self.sel.head).map(|at| self.cell_span(at));
        self.sel = match cell {
            Some((a, b)) if self.sel.range() != (a, b) => Sel { anchor: a, head: b },
            _ => Sel { anchor: Pos::default(), head: self.doc.end() },
        };
        cx.notify();
    }

    /// The edit menu's Select: the word at the caret, the menu over it.
    fn select_word(&mut self, _: &SelectWord, _: &mut Window, cx: &mut Context<Self>) {
        let (a, b) = self.grain_range(self.sel.head, Grain::Word);
        self.sel = Sel { anchor: a, head: b };
        self.menu_wanted = true;
        cx.notify();
    }

    /// The edit menu's Select All: the note, the menu over it.
    fn select_everything(&mut self, _: &SelectEverything, _: &mut Window, cx: &mut Context<Self>) {
        self.sel = Sel { anchor: Pos::default(), head: self.doc.end() };
        self.menu_wanted = true;
        cx.notify();
    }

    fn copy(&mut self, _: &input::Copy, _: &mut Window, cx: &mut Context<Self>) {
        let text = self.copied_text();
        if !text.is_empty() {
            self.to_clipboard(text, cx);
        }
    }

    /// What is copied, on the clipboard: a picture selected whole goes as
    /// its line, which a paste here takes as the same picture, and as the
    /// picture itself for any other app.
    fn to_clipboard(&self, text: String, cx: &mut Context<Self>) {
        let picture = self.object_selected().and_then(|line| self.picture_at_line(line));
        // A probe's copy leaves the clipboard alone and says it.
        if let Some(path) = picture.as_ref().filter(|_| std::env::var_os("ONYX_GO").is_some()) {
            eprintln!("copy {text:?} with {}", path.display());
            return;
        }
        if !picture.is_some_and(|path| crate::sys::copy_with_picture(&text, &path)) {
            crate::widgets::to_clipboard(text, cx);
        }
    }

    fn cut(&mut self, _: &input::Cut, _: &mut Window, cx: &mut Context<Self>) {
        let text = self.copied_text();
        if !text.is_empty() {
            self.to_clipboard(text, cx);
            if !self.locked() {
                self.insert("", cx);
                self.doc.end_step();
            }
        }
    }

    fn paste(&mut self, _: &input::Paste, _: &mut Window, cx: &mut Context<Self>) {
        if self.locked() {
            return;
        }
        let Some(item) = cx.read_from_clipboard() else { return };
        // Files copied in the Finder, or a picture copied alone, come in
        // as assets; anything else as its text.
        match item.entries().first() {
            Some(ClipboardEntry::ExternalPaths(paths)) => return self.attach(paths.paths().to_vec(), None, cx).detach(),
            Some(ClipboardEntry::Image(picture)) => return self.attach(Vec::new(), Some(picture.clone()), cx).detach(),
            _ => {}
        }
        if let Some(text) = item.text() {
            let text = text.replace("\r\n", "\n").replace('\r', "\n");
            self.insert(&text, cx);
            self.doc.end_step();
        }
    }

    /// Changes made from outside, at byte ranges of the text (a file's
    /// links following its rename, `vault::relink`): one step of undo,
    /// the caret kept where it was, the view not moved.
    pub fn apply_edits(&mut self, edits: Vec<(std::ops::Range<usize>, String)>, cx: &mut Context<Self>) {
        if edits.is_empty() {
            return;
        }
        let changes = edits.into_iter().map(|(r, t)| (self.doc.pos_of(r.start), self.doc.pos_of(r.end), t)).collect();
        let before = self.sel;
        self.doc.replace_many(changes, before, before);
        self.doc.end_step();
        self.forget_capital();
        self.sel = Sel { anchor: self.doc.clamp(before.anchor), head: self.doc.clamp(before.head) };
        self.reanalyze();
        self.text_changed(cx);
        cx.emit(EditorEvent::Changed);
        cx.notify();
    }

    /// The same note's text as another view of it has it (the main
    /// window's tab and the menu bar note, `menubar.rs`): the stretch that
    /// differs taken as one step of undo, the caret kept, and nothing
    /// said, since the change is the other view's, which writes it.
    pub fn follow_text(&mut self, text: &str, cx: &mut Context<Self>) {
        let mine = self.doc.text();
        let Some((range, with)) = one_edit(&mine, text) else { return };
        let before = self.sel;
        let change = (self.doc.pos_of(range.start), self.doc.pos_of(range.end), with);
        self.doc.replace_many(vec![change], before, before);
        self.doc.end_step();
        self.sel = Sel { anchor: self.doc.clamp(before.anchor), head: self.doc.clamp(before.head) };
        self.forget_capital();
        self.marked = None;
        self.reanalyze();
        self.text_changed(cx);
        cx.notify();
    }

    /// Insert's pictures and files, and a probe's: as a paste of them, but
    /// never over a selection, as a table comes (`block_place`). The task ends once they are in the vault and the note.
    pub fn attach_files(&mut self, files: Vec<PathBuf>, cx: &mut Context<Self>) -> Task<()> {
        if !self.locked() {
            let (from, to) = self.block_place();
            self.sel = Sel { anchor: from, head: to };
        }
        self.attach(files, None, cx)
    }

    /// A file of the vault's put at the caret, or at the note's end where
    /// no caret was ever placed, and the view brought to it.
    pub(crate) fn attach_at_caret(&mut self, file: PathBuf, cx: &mut Context<Self>) {
        if self.sel == Sel::default() {
            self.sel = Sel::caret(self.doc.end());
        }
        self.attach_files(vec![file], cx).detach();
    }

    /// A place in the text brought into view and selected, a picture or a
    /// frame there as the one piece it is: where a file is used
    /// (`shell/intake.rs`).
    pub(crate) fn show_place(&mut self, at: std::ops::Range<usize>, window: &mut Window, cx: &mut Context<Self>) {
        let most = self.doc.text().len();
        let (a, b) = (self.doc.pos_of(at.start.min(most)), self.doc.pos_of(at.end.min(most)));
        self.sel = Sel::caret(a);
        self.hold_objects();
        if self.sel.is_caret() {
            self.sel = Sel { anchor: a, head: b };
        }
        self.preferred_x = None;
        self.want_scroll = true;
        self.scroll_to_read = true;
        // On an iPhone and an iPad the keyboard would come out with it.
        if !cfg!(target_os = "ios") {
            window.focus(&self.focus, cx);
        }
        cx.notify();
    }

    /// Files dropped on the page: the caret goes where they fell, and they
    /// come in there as assets.
    fn dropped(&mut self, paths: &ExternalPaths, window: &mut Window, cx: &mut Context<Self>) {
        self.drop_files(paths.paths().to_vec(), window, cx);
    }

    /// An asset dragged from the sidebar: its link where it fell.
    fn dropped_asset(&mut self, asset: &AssetDrag, window: &mut Window, cx: &mut Context<Self>) {
        self.drop_files(vec![asset.0.clone()], window, cx);
    }

    /// A file held over the note, or gone from over it.
    fn file_held(&mut self, over: bool, at: Point<Pixels>, cx: &mut Context<Self>) {
        let at = (over && !self.locked()).then_some(at);
        if self.held_at != at {
            self.held_at = at;
            cx.notify();
        }
    }

    /// Where what is held would go, down the note: the line between two
    /// blocks it comes in at (`attach`), the middle of an empty one it
    /// takes. None over a table, whose cell takes it as words.
    fn lands_at(&self) -> Option<f32> {
        let at = self.held_at? - self.origin;
        let cache = self.cache.borrow();
        let p = self.pos_at(f32::from(at.x), f32::from(at.y), &cache)?;
        if self.analysis.table_at(p.line).is_some() {
            return None;
        }
        let (from, to) = self.block_place_of(Sel::caret(p));
        let (top, tall) = (*cache.tops.get(to.line)?, cache.entries.get(to.line)?.height);
        Some(if from != to || tall > 0. && self.doc.line(to.line).trim().is_empty() { top + tall / 2. } else { top + tall })
    }

    /// Held near the view's top or foot, the note goes by under it, faster
    /// the nearer the edge.
    fn scroll_held(&mut self) {
        const NEAR: f32 = 56.;
        let Some(at) = self.held_at else { return };
        let view = self.scroll.bounds();
        let (over, under) = (f32::from(at.y - view.top()), f32::from(view.bottom() - at.y) - self.covered);
        let pull = if over < NEAR { (NEAR - over).min(NEAR) } else if under < NEAR { -(NEAR - under).min(NEAR) } else { return };
        let (now, most) = (self.scroll.offset(), self.scroll.max_offset().y);
        let y = (now.y + px(pull * 0.22)).clamp(-most.max(px(0.)), px(0.));
        if y != now.y {
            self.scroll.set_offset(point(now.x, y));
        }
    }

    fn drop_files(&mut self, files: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        if self.locked() {
            return;
        }
        self.held_at = None;
        let at = window.mouse_position() - self.origin;
        if let Some(p) = self.pos_at(f32::from(at.x), f32::from(at.y), &self.cache.borrow()) {
            self.sel = Sel::caret(p);
        }
        window.focus(&self.focus, cx);
        self.attach(files, None, cx).detach();
    }

    /// Files and a picture brought into the note: each kept in the vault's
    /// assets folder, off the window's thread (a file is copied, one
    /// already in the vault stays where it is), then referred to in standard
    /// markdown, each on a line of its own: the caret's when it is empty,
    /// else the one under it (`block_place`, `put_block`). The caret goes on
    /// under them, on a line of its own where the note ended.
    fn attach(&mut self, files: Vec<PathBuf>, picture: Option<Image>, cx: &mut Context<Self>) -> Task<()> {
        if self.locked() {
            return Task::ready(());
        }
        let (note, vault) = {
            let p = self.pictures.borrow();
            (p.note.clone(), p.vault.clone())
        };
        let Some(root) = vault.or_else(|| note.parent().map(std::path::Path::to_path_buf)) else { return Task::ready(()) };
        let kept = cx.background_spawn(async move {
            let mut kept: Vec<PathBuf> = files.iter().filter(|f| f.is_file()).filter_map(|f| onyx_core::vault::copy_asset(&root, f).ok()).collect();
            if let Some(picture) = picture {
                let name = format!("Pasted image {}.{}", chrono::Local::now().format("%Y%m%d%H%M%S"), picture.format.extension());
                kept.extend(onyx_core::vault::add_asset(&root, &name, &picture.bytes).ok());
            }
            kept
        });
        cx.spawn(async move |this, cx| {
            let kept = kept.await;
            let _ = this.update(cx, |e, cx| {
                if kept.is_empty() || e.pictures.borrow().note != note || e.locked() {
                    return;
                }
                let text = kept.iter().map(|f| onyx_core::vault::reference(&note, f)).collect::<Vec<_>>().join("\n\n");
                if e.in_cell() {
                    e.insert(&text, cx);
                    e.doc.end_step();
                    return;
                }
                // One brought in over a piece selected stands under it, and
                // one pasted over words takes their place.
                let (a, b) = match e.object_selected() {
                    Some(line) => (e.foot_of(line), e.foot_of(line)),
                    None if e.sel.is_caret() => e.block_place(),
                    None => e.sel.range(),
                };
                e.put_block(a, b, &text, None, cx);
            });
        })
    }

    fn undo(&mut self, _: &input::Undo, _: &mut Window, cx: &mut Context<Self>) {
        if self.locked() {
            return;
        }
        if let Some(sel) = self.doc.undo() {
            self.sel = Sel { anchor: self.doc.clamp(sel.anchor), head: self.doc.clamp(sel.head) };
            self.reanalyze();
            self.sel = self.settled_sel();
            self.hold_objects();
            self.text_changed(cx);
            self.want_scroll = true;
            self.kick_blink(cx);
            cx.emit(EditorEvent::Changed);
            cx.notify();
        }
    }

    fn redo(&mut self, _: &input::Redo, _: &mut Window, cx: &mut Context<Self>) {
        if self.locked() {
            return;
        }
        if let Some(sel) = self.doc.redo() {
            self.sel = Sel { anchor: self.doc.clamp(sel.anchor), head: self.doc.clamp(sel.head) };
            self.reanalyze();
            self.sel = self.settled_sel();
            self.hold_objects();
            self.text_changed(cx);
            self.want_scroll = true;
            self.kick_blink(cx);
            cx.emit(EditorEvent::Changed);
            cx.notify();
        }
    }

    /// ⌘B, ⌘I, ⌘U, ⇧⌘X and ⇧⌘C: a span of the kind around or under the
    /// caret is unwrapped; a selection is wrapped; a caret on a word wraps
    /// the word; a caret on nothing opens an empty pair to type into, and
    /// in such a pair closes it again. `open` and `close` differ for a
    /// tag (`<u>`, `</u>`).
    fn toggle_wrap(&mut self, open: &str, close: &str, kind: SpanKind, cx: &mut Context<Self>) {
        if self.locked() || self.object_selected().is_some() {
            return;
        }
        let (a, b) = self.sel.range();
        let (ga, gb) = (self.doc.offset_of(a), self.doc.offset_of(b));
        let around = self.analysis.spans.iter().filter(|s| s.kind == kind && s.range.start <= ga && gb <= s.range.end).min_by_key(|s| s.range.len()).cloned();
        if let Some(s) = around {
            let (open, close) = (self.doc.pos_of(s.open.start), self.doc.pos_of(s.close.start));
            let (open_end, close_end) = (self.doc.pos_of(s.open.end), self.doc.pos_of(s.close.end));
            let before = self.sel;
            let shift = |p: Pos| -> Pos {
                let mut p = p;
                if p.line == close.line && p.col >= close_end.col {
                    p.col -= close_end.col - close.col;
                }
                if p.line == open.line && p.col >= open_end.col {
                    p.col -= open_end.col - open.col;
                } else if p.line == open.line && p.col > open.col {
                    p.col = open.col;
                }
                p
            };
            let after = Sel { anchor: shift(before.anchor), head: shift(before.head) };
            self.doc.replace_many(vec![(open, open_end, String::new()), (close, close_end, String::new())], before, after);
            self.sel = after;
            self.after_edit(cx);
            return;
        }
        if a != b {
            let text = self.doc.slice(a, b);
            let lead = text.len() - text.trim_start().len();
            let trail = text.len() - text.trim_end().len();
            let (ta, tb) = (self.doc.pos_of(ga + lead), self.doc.pos_of(gb - trail));
            if ta >= tb {
                return;
            }
            let before = self.sel;
            self.doc.replace_many(vec![(ta, ta, open.to_string()), (tb, tb, close.to_string())], before, before);
            let inner_a = Pos::new(ta.line, ta.col + open.len());
            let inner_b = if tb.line == ta.line { Pos::new(tb.line, tb.col + open.len()) } else { tb };
            self.sel = Sel { anchor: inner_a, head: inner_b };
            self.after_edit(cx);
            return;
        }
        let word = self.doc.word_at(a);
        if word.start < word.end {
            let (wa, wb) = (Pos::new(a.line, word.start), Pos::new(a.line, word.end));
            let before = self.sel;
            let caret = Pos::new(a.line, a.col + open.len());
            self.doc.replace_many(vec![(wa, wa, open.to_string()), (wb, wb, close.to_string())], before, Sel::caret(caret));
            self.sel = Sel::caret(caret);
            self.after_edit(cx);
            return;
        }
        let line = self.doc.line(a.line);
        if line[..a.col].ends_with(open) && line[a.col..].starts_with(close) {
            let from = Pos::new(a.line, a.col - open.len());
            let to = Pos::new(a.line, a.col + close.len());
            self.replace_range(from, to, "", cx);
            return;
        }
        let caret = Pos::new(a.line, a.col + open.len());
        self.doc.replace(a, a, &format!("{open}{close}"), self.sel);
        self.sel = Sel::caret(caret);
        self.after_edit(cx);
    }

    fn bold(&mut self, _: &Bold, _: &mut Window, cx: &mut Context<Self>) {
        self.toggle_wrap("**", "**", SpanKind::Strong, cx);
    }

    fn italic(&mut self, _: &Italic, _: &mut Window, cx: &mut Context<Self>) {
        self.toggle_wrap("*", "*", SpanKind::Em, cx);
    }

    /// What begins each line the selection touches is changed, as one
    /// step of undo: `lead` says, for a line and its place among them,
    /// the stretch at its start to take out and what goes in its place.
    /// The selection keeps its words.
    fn relead(&mut self, lead: impl Fn(usize, &str) -> Option<(Range<usize>, String)>, cx: &mut Context<Self>) {
        if self.locked() || self.in_cell() {
            return;
        }
        let before = self.sel;
        let mut after = before;
        let mut changes = Vec::new();
        for (nth, l) in self.selected_lines().enumerate() {
            let Some((cut, put)) = lead(nth, self.doc.line(l)) else { continue };
            for p in [&mut after.anchor, &mut after.head] {
                if p.line == l {
                    p.col = if p.col >= cut.end { p.col + put.len() - cut.len() } else if p.col > cut.start { cut.start + put.len() } else { p.col };
                }
            }
            changes.push((Pos::new(l, cut.start), Pos::new(l, cut.end), put));
        }
        if changes.is_empty() {
            return;
        }
        self.doc.replace_many(changes, before, after);
        self.sel = after;
        self.after_edit(cx);
    }

    /// The lines made a heading, a size smaller at each asking, and plain
    /// again after the third: none, `#`, `##`, `###`, none. Every line
    /// the selection touches takes what the first one becomes.
    fn cycle_heading(&mut self, cx: &mut Context<Self>) {
        let next = match self.first_heading() {
            0 => 1,
            n if n < 3 => n + 1,
            _ => 0,
        };
        self.put_heading(next, cx);
    }

    /// The lines made a heading of this size, or plain again when the
    /// first is one already.
    fn toggle_heading(&mut self, size: usize, cx: &mut Context<Self>) {
        self.put_heading(if self.first_heading() == size { 0 } else { size }, cx);
    }

    /// The heading the selection's first line is, 0 when it is none.
    fn first_heading(&self) -> usize {
        let text = self.doc.line(self.selected_lines().start);
        heading_marks(&text[body_of(text)..])
    }

    fn put_heading(&mut self, size: usize, cx: &mut Context<Self>) {
        if self.object_selected().is_some() {
            return;
        }
        self.relead(|_, text| heading_change(text, size), cx);
    }

    /// What the words at the caret have, for the Editing Tools: a span
    /// around the whole selection, as `toggle_wrap` would take off, and
    /// the first line's own kind.
    pub(crate) fn here(&self) -> Here {
        let (a, b) = self.sel.range();
        let (ga, gb) = (self.doc.offset_of(a), self.doc.offset_of(b));
        let mut here = Here { undo: self.doc.can_undo(), redo: self.doc.can_redo(), piece: self.object_selected().is_some(), ..Default::default() };
        // Nothing is lit for a caret that does not show.
        if here.piece || !self.focused {
            return here;
        }
        for s in self.analysis.line_spans.get(a.line).into_iter().flatten().map(|&ix| &self.analysis.spans[ix]).filter(|s| s.range.start <= ga && gb <= s.range.end) {
            match s.kind {
                SpanKind::Strong => here.bold = true,
                SpanKind::Em => here.italic = true,
                SpanKind::Underline => here.underline = true,
                SpanKind::Strike => here.strike = true,
                SpanKind::Code => here.code = true,
                SpanKind::Link(_) | SpanKind::WikiLink(_) => here.link = true,
                _ => {}
            }
        }
        if self.analysis.code_block_at(a.line).is_none() {
            let text = self.doc.line(a.line);
            let rest = &text[body_of(text)..];
            here.heading = heading_marks(rest);
            here.quote = quote_line(text).is_some();
            here.list = list_line(rest).map(|item| item.kind);
        }
        here
    }

    /// The lines made a list's items, or plain again when the first is
    /// one of that kind already: bullets, numbers from 1, or tasks. A
    /// list of another kind changes its marker and keeps its place, in a
    /// quote too, and a heading becomes plain words of the item.
    fn toggle_list(&mut self, kind: Making, cx: &mut Context<Self>) {
        if self.object_selected().is_some() {
            return;
        }
        let first = self.doc.line(self.selected_lines().start);
        let off = list_line(&first[body_of(first)..]).is_some_and(|item| match kind {
            Making::Bullets => item.kind == ListKind::Bullet,
            Making::Numbers => matches!(item.kind, ListKind::Ordered(_)),
            Making::Tasks => matches!(item.kind, ListKind::Task(_)),
        });
        self.relead(|nth, text| list_change(text, nth, kind, off), cx);
    }

    /// The lines made a quote, or taken a level out of one when the
    /// first is in one already.
    fn toggle_quote(&mut self, cx: &mut Context<Self>) {
        if self.object_selected().is_some() {
            return;
        }
        let off = quote_line(self.doc.line(self.selected_lines().start)).is_some();
        self.relead(
            |_, text| {
                if !off {
                    return Some((0..0, "> ".to_string()));
                }
                // The first mark and the space after it.
                let at = text.find('>')?;
                quote_line(text)?;
                Some((0..(at + 1 + usize::from(text.as_bytes().get(at + 1) == Some(&b' '))), String::new()))
            },
            cx,
        );
    }

    /// The link button: a link at the caret is asked for again with its
    /// words and address; else the selection on one line is the words
    /// of a new one; else the caret alone asks for both.
    fn make_link(&mut self, cx: &mut Context<Self>) {
        if self.locked() || self.in_cell() || self.object_selected().is_some() {
            return;
        }
        if let Some(ask) = self.link_ask() {
            cx.emit(EditorEvent::AskLink(ask));
        }
    }

    /// What the link button asks about, at the selection.
    pub fn link_ask(&self) -> Option<LinkAsk> {
        let (a, b) = self.sel.range();
        if a.line != b.line {
            return None;
        }
        if let Some(found) = self.link_on(a.line, a.col).filter(|f| f.now == Layout::Link && f.range.start <= a.col && b.col <= f.range.end) {
            let raw = &self.doc.line(a.line)[found.range.clone()];
            // A `[[note]]` link is the vault's own; it stays as it is.
            if !raw.starts_with("[[") {
                let (from, to) = (Pos::new(a.line, found.range.start), Pos::new(a.line, found.range.end));
                let words = found.words.replace("\\[", "[").replace("\\]", "]");
                return Some(LinkAsk { from, to, was: raw.to_string(), words, href: found.href, editing: true });
            }
        }
        let was = self.doc.slice(a, b);
        Some(LinkAsk { from: a, to: b, words: was.clone(), was, href: String::new(), editing: false })
    }

    /// A link asked for, answered: `[words](href)` in the place it was
    /// asked for, as one step of undo, the caret after it. With no
    /// address it is the words alone, plain; with no words, the address
    /// alone; with neither, nothing. A line changed since the ask has the
    /// answer put at the caret.
    pub fn put_link(&mut self, ask: &LinkAsk, words: &str, href: &str, cx: &mut Context<Self>) {
        if self.locked() {
            return;
        }
        let (words, href) = (words.trim(), href.trim());
        let text = match (words.is_empty(), href.is_empty()) {
            (false, false) => format!("[{}]({})", link_words(words), link_href(href)),
            (false, true) => words.to_string(),
            (true, false) => href.to_string(),
            (true, true) => String::new(),
        };
        let still = ask.from.line < self.doc.line_count() && ask.to.col <= self.doc.line(ask.to.line).len() && self.doc.slice(ask.from, ask.to) == ask.was;
        let (a, b) = if still { (ask.from, ask.to) } else { self.sel.range() };
        if a == b && text.is_empty() {
            return;
        }
        let before = self.sel;
        let caret = Pos::new(a.line, a.col + text.len());
        self.doc.replace_many(vec![(a, b, text)], before, Sel::caret(caret));
        self.sel = Sel::caret(caret);
        self.after_edit(cx);
    }

    /// The link button where no window asks: the selection, or the word
    /// under the caret, becomes a link's words with the caret where its
    /// address goes; with neither, an empty one with the caret where its
    /// words go (the menu bar's note).
    pub fn make_link_inline(&mut self, cx: &mut Context<Self>) {
        if self.locked() || self.in_cell() || self.object_selected().is_some() {
            return;
        }
        let (mut a, mut b) = self.sel.range();
        if a == b {
            let word = self.doc.word_at(a);
            (a, b) = (Pos::new(a.line, word.start), Pos::new(a.line, word.end));
        }
        if a.line != b.line {
            return;
        }
        let before = self.sel;
        let caret = if a == b { Pos::new(a.line, a.col + 1) } else { Pos::new(b.line, b.col + 3) };
        self.doc.replace_many(vec![(a, a, "[".to_string()), (b, b, "]()".to_string())], before, Sel::caret(caret));
        self.sel = Sel::caret(caret);
        self.after_edit(cx);
    }

    /// ⌘↩: a task's box ticked or cleared; a bullet made a task; a plain
    /// line made a task.
    fn toggle_task(&mut self, _: &ToggleTask, _: &mut Window, cx: &mut Context<Self>) {
        if self.locked() || self.object_selected().is_some() {
            return;
        }
        let line = self.sel.head.line;
        self.toggle_task_on(line, cx);
    }

    /// A task's box ticked. It is the one change Read mode lets in, by a
    /// press on the box alone, as a box on a page is there to be ticked;
    /// ⌘↩ is the keyboard's and is locked (`toggle_task`).
    fn toggle_task_on(&mut self, line: usize, cx: &mut Context<Self>) {
        if self.read_only {
            return;
        }
        let text = self.doc.line(line).to_string();
        let (_, body_start) = quote_line(&text).unwrap_or((0, 0));
        let before = self.sel;
        match list_line(&text[body_start..]) {
            Some(item) => {
                let start = body_start + item.indent.len();
                match item.kind {
                    ListKind::Task(done) => {
                        let bx = start + 2;
                        let new = if done { "[ ]" } else { "[x]" };
                        self.doc.replace_many(vec![(Pos::new(line, bx), Pos::new(line, bx + 3), new.to_string())], before, before);
                    }
                    ListKind::Bullet => {
                        let at = Pos::new(line, start + item.marker.len());
                        let mut after = before;
                        for p in [&mut after.anchor, &mut after.head] {
                            if p.line == line && p.col >= at.col {
                                p.col += 4;
                            }
                        }
                        self.doc.replace_many(vec![(at, at, "[ ] ".to_string())], before, after);
                        self.sel = after;
                    }
                    ListKind::Ordered(_) => return,
                }
            }
            None => {
                let at = Pos::new(line, body_start);
                let mut after = before;
                for p in [&mut after.anchor, &mut after.head] {
                    if p.line == line && p.col >= at.col {
                        p.col += 6;
                    }
                }
                self.doc.replace_many(vec![(at, at, "- [ ] ".to_string())], before, after);
                self.sel = after;
            }
        }
        self.after_edit(cx);
    }

    // -- moves ----------------------------------------------------------------

    fn move_to(&mut self, p: Pos, select: bool, cx: &mut Context<Self>) {
        let p = self.settled(self.doc.clamp(p), select);
        self.sel = if select { Sel { anchor: self.sel.anchor, head: p } } else { Sel::caret(p) };
        self.after_move(cx);
    }

    fn left(&mut self, select: bool, cx: &mut Context<Self>) {
        stamp("key left");
        let leave = if select { None } else { self.leave_object(true) };
        let p = if let Some(p) = leave { p } else if !select && !self.sel.is_caret() { self.sel.start() } else { self.step_back(self.sel.head) };
        self.preferred_x = None;
        self.move_to(p, select, cx);
    }

    fn right(&mut self, select: bool, cx: &mut Context<Self>) {
        let leave = if select { None } else { self.leave_object(false) };
        let p = if let Some(p) = leave { p } else if !select && !self.sel.is_caret() { self.sel.end() } else { self.step_on(self.sel.head) };
        self.preferred_x = None;
        self.move_to(p, select, cx);
    }

    fn word_left(&mut self, select: bool, cx: &mut Context<Self>) {
        // A list's marker is not a word, so from where an item's words
        // begin it is the line before.
        let p = self.leave_object(true).filter(|_| !select).unwrap_or_else(|| {
            let at = self.sel.head;
            let floor = self.floor(at.line);
            if at.col <= floor {
                self.doc.word_left(Pos::new(at.line, 0))
            } else {
                let q = self.doc.word_left(at);
                if q.line == at.line && q.col < floor { Pos::new(at.line, floor) } else { q }
            }
        });
        self.preferred_x = None;
        self.move_to(p, select, cx);
    }

    fn word_right(&mut self, select: bool, cx: &mut Context<Self>) {
        let p = self.leave_object(false).filter(|_| !select).unwrap_or_else(|| self.past_marker(self.doc.word_right(self.past_marker(self.sel.head))));
        self.preferred_x = None;
        self.move_to(p, select, cx);
    }

    /// Home: the start of the words, before the line's marks; pressed
    /// there, the line's very start, unless that is inside a list's
    /// marker, which never shows.
    fn line_start(&mut self, select: bool, cx: &mut Context<Self>) {
        let at = self.sel.head;
        let text = self.doc.line(at.line);
        let (_, qs) = quote_line(text).unwrap_or((0, 0));
        let content = list_line(&text[qs..]).map_or(qs, |i| qs + i.indent.len() + i.marker.len()).max(self.floor(at.line));
        let p = if at.col > content || self.floor(at.line) > 0 { content } else { 0 };
        if let Some(cell) = self.cell_of(at) {
            let (from, _) = self.cell_span(cell);
            self.preferred_x = None;
            self.move_to(from, select, cx);
            return;
        }
        self.preferred_x = None;
        self.move_to(Pos::new(at.line, p), select, cx);
    }

    fn line_end(&mut self, select: bool, cx: &mut Context<Self>) {
        let at = self.sel.head;
        if let Some(cell) = self.cell_of(at) {
            let (_, to) = self.cell_span(cell);
            self.preferred_x = None;
            self.move_to(to, select, cx);
            return;
        }
        self.preferred_x = None;
        self.move_to(Pos::new(at.line, self.doc.line(at.line).len()), select, cx);
    }

    /// ↑ and ↓: a wrapped row up or down in the same line, or the same
    /// cell, else the line before or after, at the column the first press
    /// began in.
    fn vertical(&mut self, down: bool, select: bool, cx: &mut Context<Self>) {
        let head = self.sel.head;
        let Some(at) = self.caret_at(head) else { return };
        let x = *self.preferred_x.get_or_insert(at.x);
        let cache = self.cache.borrow();
        let Some((top, bottom)) = self.flow_span(head, &cache) else { return };
        let target_y = if down { at.y + at.h + 1. } else { at.y - 1. };
        let target = if target_y >= top && target_y < bottom {
            self.pos_at(x, target_y, &cache)
        } else {
            // The next line that has height: a table's separator has none.
            let step = |l: usize| if down { Some(l + 1).filter(|n| *n < self.doc.line_count()) } else { l.checked_sub(1) };
            let mut next = step(head.line);
            while let Some(l) = next.filter(|l| cache.entries.get(*l).is_some_and(|e| e.height <= 0.)) {
                next = step(l);
            }
            match next {
                Some(line) => {
                    let y = if down { cache.tops[line] + 1. } else { cache.tops[line] + cache.entries[line].height - 1. };
                    self.pos_at(x, y.max(0.), &cache)
                }
                None if down => Some(self.doc.end()),
                None => Some(Pos::default()),
            }
        };
        drop(cache);
        if let Some(p) = target {
            self.move_to(p, select, cx);
        }
    }

    fn page(&mut self, down: bool, cx: &mut Context<Self>) {
        let head = self.sel.head;
        let Some(at) = self.caret_at(head) else { return };
        let view = f32::from(self.scroll.bounds().size.height).max(100.);
        let x = *self.preferred_x.get_or_insert(at.x);
        let y = if down { at.y + view } else { at.y - view };
        let target = { self.pos_at(x, y.max(0.), &self.cache.borrow()) };
        if let Some(p) = target {
            self.move_to(p, false, cx);
        }
    }

    // -- the layout ---------------------------------------------------------

    fn hidden_on(&self, line: usize) -> Vec<std::ops::Range<usize>> {
        self.reader().hidden_on(line)
    }

    /// The whole note laid out at `width`. gpui asks for the layout
    /// several times a frame, and the window is drawn at every blink of the
    /// caret: asked again with nothing it reads changed, the last stands,
    /// and the lines are not walked again.
    pub(crate) fn relayout(&mut self, width: f32, window: &mut Window, cx: &mut App) {
        let inputs = self.layout_inputs(width, cx.theme(), window);
        if self.cache.borrow().inputs == Some(inputs) {
            return;
        }
        let theme = cx.theme().clone();
        let mut cache = self.cache.borrow_mut();
        self.reader().lay_out_note(&mut cache, width, &theme, window);
        // A table made again stands where it was moved to, as far as it
        // can still go.
        let mut shifts = self.table_shift.borrow_mut();
        shifts.retain(|first, _| cache.grids.contains_key(first));
        for (first, (_, grid)) in &cache.grids {
            grid.shift.set(shifts.get(first).copied().unwrap_or(0.).clamp(0., grid.reach()));
        }
        drop(shifts);
        drop(cache);
        // The sources the layout did not meet go, and the pixels of
        // pictures the note no longer shows, from the GPU too.
        let gone = {
            let mut store = self.pictures.borrow_mut();
            let met = std::mem::take(&mut store.met);
            store.found.retain(|src, _| met.contains(src));
            let shown: std::collections::HashSet<PathBuf> = store.found.values().flatten().cloned().collect();
            let gone: Vec<PathBuf> = store.drawn.keys().filter(|p| !shown.contains(*p)).cloned().collect();
            let images: Vec<_> = gone.iter().filter_map(|p| store.drawn.remove(p)).collect();
            store.met = met;
            images
        };
        for image in gone {
            cx.drop_image(image, Some(window));
        }
        // Recomputed after the pruning, which the key reads.
        self.cache.borrow_mut().inputs = Some(self.layout_inputs(width, cx.theme(), window));
    }

    /// The key of everything a whole layout reads: the text and its
    /// reading (`version`, which moves at every reading), the look, the
    /// theme's inks it draws with, the width, the mode, the selection while
    /// its marks show, the marks of the check, the drags of a table's
    /// columns and a picture's width, the frame being edited, and what the
    /// note's pictures and frames are known to be.
    fn layout_inputs(&self, width: f32, theme: &gpui_component::Theme, window: &Window) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        self.doc.revision.hash(&mut h);
        self.version.hash(&mut h);
        self.look_gen.hash(&mut h);
        width.to_bits().hash(&mut h);
        window.scale_factor().to_bits().hash(&mut h);
        (self.mode as u8).hash(&mut h);
        theme.mode.is_dark().hash(&mut h);
        for c in [theme.foreground, theme.muted_foreground, theme.primary, theme.link, theme.info, theme.warning, theme.danger] {
            [c.h, c.s, c.l, c.a].map(f32::to_bits).hash(&mut h);
        }
        theme.font_family.hash(&mut h);
        let reader = self.reader();
        reader.sel.map(|(a, b)| (a.line, a.col, b.line, b.col)).hash(&mut h);
        reader.quiet.hash(&mut h);
        reader.issues.len().hash(&mut h);
        for i in reader.issues {
            i.range.hash(&mut h);
        }
        self.hold.as_ref().map(|(l, ws)| (*l, ws.iter().map(|w| w.to_bits()).collect::<Vec<_>>())).hash(&mut h);
        self.pic_hold.map(|(l, w)| (l, w.to_bits())).hash(&mut h);
        self.pictures.borrow().fingerprint(&mut h);
        h.finish()
    }

    // -- places on the page -------------------------------------------------

    /// Where the caret at `p` stands, from the element's top left.
    fn caret_at(&self, p: Pos) -> Option<CaretAt> {
        let cache = self.cache.borrow();
        let entry = cache.entries.get(p.line)?;
        let top = cache.tops[p.line];
        let on_text = |r: &TextRow, top: f32| {
            let (x, y) = r.flow.caret(p.col);
            CaretAt::new(r.inset + x, top + r.top_pad + y, r.flow.line_h, r.flow.caret_h)
        };
        Some(match &*entry.row {
            Row::Text(r) => on_text(r, top),
            Row::Table(t) => {
                let c = t.column_of(p.col);
                let (x, y) = t.cells.get(c)?.caret(p.col);
                CaretAt::new(t.left() + t.grid.xs[c] + crate::layout::CELL_X + x, top + t.cell_y + y, t.cells[c].line_h, t.cells[c].caret_h)
            }
            Row::Rule { inset, line_h } => CaretAt::new(*inset, top, *line_h, Rhythm::caret(self.look.text_px, *line_h)),
            Row::Pad { h, .. } => CaretAt::new(0., top, *h, Rhythm::caret(self.look.text_px, *h)),
            _ => {
                let line = entry.height.max(Rhythm::of(&self.look).line);
                CaretAt::new(0., top, line, Rhythm::caret(self.look.text_px, line))
            }
        })
    }

    /// The top and the foot of the words a place stands in, from the
    /// element's top: its row, or its cell.
    fn flow_span(&self, p: Pos, cache: &Cache) -> Option<(f32, f32)> {
        let entry = cache.entries.get(p.line)?;
        let top = cache.tops[p.line];
        Some(match &*entry.row {
            Row::Table(t) => {
                let flow = t.cells.get(t.column_of(p.col))?;
                (top + t.cell_y, top + t.cell_y + flow.height)
            }
            // The words alone, not the space a heading has above them or a
            // block below: ↑ from a heading's first row aimed into its own
            // space above and stayed on the line.
            Row::Text(r) => (top + r.top_pad, top + r.top_pad + r.flow.height),
            _ => (top, top + entry.height),
        })
    }

    /// The line under `y`: a line of no height is passed by for the one
    /// that has it.
    fn line_at(&self, y: f32, cache: &Cache) -> usize {
        let line = cache.tops.partition_point(|t| *t <= y).saturating_sub(1).min(cache.entries.len().saturating_sub(1));
        let mut line = line;
        while line > 0 && cache.entries[line].height <= 0. {
            line -= 1;
        }
        line
    }

    /// The place in the text at a point of the page, from the element's
    /// top left: the row under `y`, the character nearest `x` in it.
    fn pos_at(&self, x: f32, y: f32, cache: &Cache) -> Option<Pos> {
        if cache.entries.is_empty() || cache.tops.len() < cache.entries.len() {
            return None;
        }
        let line = self.line_at(y, cache);
        // The layout may be a text's that has since lost lines.
        if line >= self.doc.line_count() || line >= self.analysis.line_spans.len() {
            return Some(self.doc.end());
        }
        let entry = &cache.entries[line];
        let text_len = self.doc.line(line).len();
        let top = cache.tops[line];
        let on_text = |r: &TextRow| {
            let mut col = r.flow.col_at(x - r.inset, y - top - r.top_pad);
            // A click at a hidden span's right edge stands past the span.
            let start = self.analysis.line_starts[line];
            let hidden_col = r.flow.paras.iter().find(|p| p.from <= col && col <= p.to).is_some_and(|p| p.shown.is_hidden(col));
            for &six in &self.analysis.line_spans[line] {
                let s = &self.analysis.spans[six];
                if s.close.start >= start && s.close.start - start == col && s.close.end > s.close.start && hidden_col {
                    col = s.close.end - start;
                }
            }
            Pos::new(line, col.min(text_len))
        };
        Some(match &*entry.row {
            Row::Text(r) => on_text(r),
            Row::Picture(_) => Pos::new(line, text_len),
            Row::Table(t) => {
                // Beside the table, the column at that edge of what shows.
                let x = t.within(x);
                let c = t.column_at(x - t.left());
                let flow = t.cells.get(c)?;
                Pos::new(line, flow.col_at(x - t.left() - t.grid.xs[c] - crate::layout::CELL_X, y - top - t.cell_y).min(text_len))
            }
            _ => Pos::new(line, 0),
        })
    }

    /// Whether the caret or the selection is in the link at a point of the page: it is being written, so a press there puts the caret, and ⌘ and a press follow it.
    fn writing_link(&self, x: f32, y: f32) -> bool {
        let Some(p) = self.pos_at(x, y, &self.cache.borrow()) else { return false };
        let at = self.doc.offset_of(p);
        let (a, b) = self.sel.range();
        let (ga, gb) = (self.doc.offset_of(a), self.doc.offset_of(b));
        self.analysis.line_spans.get(p.line).is_some_and(|spans| spans.iter().map(|&ix| &self.analysis.spans[ix]).any(|s| matches!(s.kind, SpanKind::Link(_)) && s.range.start <= at && at <= s.range.end && ga <= s.range.end && gb >= s.range.start))
    }

    /// What a press lands on besides words: a task's box, a link.
    fn hit(&self, x: f32, y: f32) -> Option<Hit> {
        let cache = self.cache.borrow();
        if cache.entries.is_empty() {
            return None;
        }
        let line = self.line_at(y, &cache);
        let entry = cache.entries.get(line)?;
        let top = cache.tops[line];
        match &*entry.row {
            Row::Text(r) => {
                for w in &r.widgets {
                    if let Widget::Task { bounds, .. } = w {
                        let b = Bounds::new(point(bounds.origin.x - px(3.), bounds.origin.y + px(top) - px(3.)), bounds.size + size(px(6.), px(6.)));
                        if b.contains(&point(px(x), px(y))) {
                            return Some(Hit::Task(line));
                        }
                    }
                }
                r.flow.link_at(x - r.inset, y - top - r.top_pad).map(Hit::Link)
            }
            Row::Table(t) => {
                let x = t.within(x);
                let c = t.column_at(x - t.left());
                t.cells.get(c)?.link_at(x - t.left() - t.grid.xs[c] - crate::layout::CELL_X, y - top - t.cell_y).map(Hit::Link)
            }
            _ => None,
        }
    }

    /// Whether the scroller was moved.
    fn scroll_to_caret(&mut self, bounds: Bounds<Pixels>, window: &Window) -> bool {
        self.want_scroll = false;
        let if_hidden = std::mem::take(&mut self.scroll_if_hidden);
        let spot = self.want_spot.take().and_then(|(line, y, h)| self.cache.borrow().tops.get(line).map(|top| (top + y, h)));
        let Some((y, h)) = spot.or_else(|| self.caret_at(self.sel.head).map(|at| (at.y, at.h))) else { return false };
        let view = window.content_mask().bounds;
        let caret_top = f32::from(bounds.top()) + y;
        let caret_bottom = caret_top + h;
        let (vt, vb) = (f32::from(view.top()), f32::from(view.bottom()));
        if if_hidden && caret_bottom > vt && caret_top < vb - self.covered {
            return false;
        }
        // No more margin than leaves the caret's line room between the two:
        // in a short view with the keyboard up the margins met over it.
        let margin = SCROLL_MARGIN.min(((vb - self.covered - vt - h) / 2.).max(0.));
        let offset = self.scroll.offset();
        let mut dy = 0.;
        if std::mem::take(&mut self.scroll_to_read) {
            // A place gone to stands a third down the page, with what is
            // before it and after it in sight.
            dy = vt + ((vb - self.covered - vt - h) / 3.).max(margin) - caret_top;
        } else if caret_top < vt + margin {
            dy = vt + margin - caret_top;
        } else if caret_bottom > vb - margin - self.covered {
            dy = (vb - margin - self.covered) - caret_bottom;
        }
        if dy.abs() > 0.5 {
            let max = f32::from(self.scroll.max_offset().y);
            let y = (f32::from(offset.y) + dy).clamp(-max.max(0.), 0.);
            self.scroll.set_offset(point(offset.x, px(y)));
            return true;
        }
        false
    }
}

enum Hit {
    Task(usize),
    Link(Target),
}

// -- the input method -------------------------------------------------------

impl EntityInputHandler for Editor {
    /// False, so a key goes to the bindings before an input method. gpui
    /// on a Mac hands every printable key, ⌥ chords among them, to an
    /// active Chinese, Japanese or Korean input method first while the
    /// handler says it takes text, and the method swallowed the ⌃ and ⌥ chords of the modes and the widths.
    /// Nothing of typing changes: a key no binding takes still reaches the
    /// method and composes, and this is read nowhere else on a Mac. An
    /// iPhone and an iPad read it for another thing: their keyboard comes
    /// out only for a handler that says it takes text, so not for a note
    /// that reads only.
    fn accepts_text_input(&self, _: &mut Window, _: &mut Context<Self>) -> bool {
        // A note that takes no change brings no keyboard out, and puts
        // away the one that is: a press in it selects, and that is all.
        cfg!(target_os = "ios") && !self.locked()
    }

    /// What a touch keyboard does for the words: nothing of its own. A
    /// sentence's capital and the marks are the editor's, as on a Mac and
    /// in Emaki's composer (`editor/writing.rs`); the keyboard's own
    /// capitals came back after one was deleted, and its corrections
    /// changed words as they were typed.
    fn text_input_configuration(&mut self, _: &mut Window, _: &mut Context<Self>) -> TextInputConfiguration {
        TextInputConfiguration::default()
    }

    fn text_for_range(&mut self, range_utf16: Range<usize>, adjusted_range: &mut Option<Range<usize>>, _: &mut Window, _: &mut Context<Self>) -> Option<String> {
        let _asked = asked();
        let a = self.doc.pos_of_utf16(range_utf16.start);
        let b = self.doc.pos_of_utf16(range_utf16.end);
        *adjusted_range = Some(self.doc.utf16_of(a)..self.doc.utf16_of(b));
        Some(self.doc.slice(a, b))
    }

    fn selected_text_range(&mut self, _: bool, _: &mut Window, _: &mut Context<Self>) -> Option<UTF16Selection> {
        let _asked = asked();
        let (a, b) = self.sel.range();
        Some(UTF16Selection { range: self.doc.utf16_of(a)..self.doc.utf16_of(b), reversed: self.sel.head < self.sel.anchor })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        let _asked = asked();
        self.marked.map(|(a, b)| self.doc.utf16_of(a)..self.doc.utf16_of(b))
    }

    fn unmark_text(&mut self, _: &mut Window, _: &mut Context<Self>) {
        self.marked = None;
    }

    fn replace_text_in_range(&mut self, range_utf16: Option<Range<usize>>, text: &str, window: &mut Window, cx: &mut Context<Self>) {
        stamp("key typed");
        if self.locked() {
            return;
        }
        // A touch keyboard's Return comes as a line break typed: it is the
        // Enter key's, so a list goes on, a quote too, and a cell steps
        // down, as on a Mac.
        if text == "\n" && range_utf16.is_none() && self.marked.is_none() {
            self.enter(&Enter, window, cx);
            return;
        }
        let (a, b) = match range_utf16 {
            Some(r) => (self.doc.pos_of_utf16(r.start), self.doc.pos_of_utf16(r.end)),
            None => match self.marked {
                Some((a, b)) => (a, b),
                None => self.sel.range(),
            },
        };
        self.marked = None;
        let (a, b) = if !text.is_empty() && self.open_under_object() { self.sel.range() } else { (a, b) };
        let text = self.cell_words(text);
        let end = self.doc.replace(a, b, &text, self.sel);
        self.sel = Sel::caret(end);
        self.after_edit(cx);
    }

    fn replace_and_mark_text_in_range(&mut self, range_utf16: Option<Range<usize>>, new_text: &str, new_selected_range: Option<Range<usize>>, _: &mut Window, cx: &mut Context<Self>) {
        if self.locked() {
            return;
        }
        let (a, b) = match range_utf16 {
            Some(r) => (self.doc.pos_of_utf16(r.start), self.doc.pos_of_utf16(r.end)),
            None => match self.marked {
                Some((a, b)) => (a, b),
                None => self.sel.range(),
            },
        };
        let (a, b) = if !new_text.is_empty() && self.open_under_object() { self.sel.range() } else { (a, b) };
        let end = self.doc.replace(a, b, new_text, self.sel);
        let start_u = self.doc.utf16_of(a);
        self.marked = (a != end).then_some((a, end));
        self.sel = match new_selected_range {
            Some(r) => Sel { anchor: self.doc.pos_of_utf16(start_u + r.start), head: self.doc.pos_of_utf16(start_u + r.end) },
            None => Sel::caret(end),
        };
        self.reanalyze();
        self.text_changed(cx);
        self.want_scroll = true;
        self.kick_blink(cx);
        cx.emit(EditorEvent::Changed);
        cx.notify();
    }

    fn bounds_for_range(&mut self, range_utf16: Range<usize>, _: Bounds<Pixels>, _: &mut Window, _: &mut Context<Self>) -> Option<Bounds<Pixels>> {
        let _asked = asked();
        let at = self.caret_at(self.doc.pos_of_utf16(range_utf16.start))?;
        Some(Bounds::new(point(self.origin.x + px(at.x), self.origin.y + px(at.y)), size(px(2.), px(at.h))))
    }

    fn character_index_for_point(&mut self, point: Point<Pixels>, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        let _asked = asked();
        let local = (f32::from(point.x - self.origin.x), f32::from(point.y - self.origin.y));
        let p = self.pos_at(local.0, local.1, &self.cache.borrow())?;
        Some(self.doc.utf16_of(p))
    }

    fn text_length_utf16(&mut self, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        let _asked = asked();
        Some(self.doc.utf16_len())
    }
}

// -- the view ---------------------------------------------------------------

impl Render for Editor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.held_at.is_some() && !cx.has_active_drag() {
            self.held_at = None;
        }
        self.scroll_held();
        let lands = self.lands_at();
        let held = self.held_at.is_some();
        let ink = cx.theme().primary;
        div()
            .id("editor")
            .relative()
            .key_context(EDITOR_CONTEXT)
            .track_focus(&self.focus)
            .w_full()
            // On a page it fills, it takes what is left of the column.
            .when(self.foot.is_some(), |d| d.flex().flex_col().flex_grow(1.).flex_shrink_0())
            .on_action(cx.listener(Self::enter))
            .on_action(cx.listener(Self::new_line))
            .on_action(cx.listener(Self::tab))
            .on_action(cx.listener(Self::outdent))
            .on_action(cx.listener(Self::backspace))
            .on_action(cx.listener(Self::delete))
            .on_action(cx.listener(Self::delete_word_back))
            .on_action(cx.listener(Self::delete_line_back))
            .on_action(cx.listener(|this, _: &Left, _, cx| this.left(false, cx)))
            .on_action(cx.listener(|this, _: &Right, _, cx| this.right(false, cx)))
            .on_action(cx.listener(|this, _: &Up, _, cx| this.vertical(false, false, cx)))
            .on_action(cx.listener(|this, _: &Down, _, cx| this.vertical(true, false, cx)))
            .on_action(cx.listener(|this, _: &SelectLeft, _, cx| this.left(true, cx)))
            .on_action(cx.listener(|this, _: &SelectRight, _, cx| this.right(true, cx)))
            .on_action(cx.listener(|this, _: &SelectUp, _, cx| this.vertical(false, true, cx)))
            .on_action(cx.listener(|this, _: &SelectDown, _, cx| this.vertical(true, true, cx)))
            .on_action(cx.listener(|this, _: &WordLeft, _, cx| this.word_left(false, cx)))
            .on_action(cx.listener(|this, _: &WordRight, _, cx| this.word_right(false, cx)))
            .on_action(cx.listener(|this, _: &SelectWordLeft, _, cx| this.word_left(true, cx)))
            .on_action(cx.listener(|this, _: &SelectWordRight, _, cx| this.word_right(true, cx)))
            .on_action(cx.listener(|this, _: &LineStart, _, cx| this.line_start(false, cx)))
            .on_action(cx.listener(|this, _: &LineEnd, _, cx| this.line_end(false, cx)))
            .on_action(cx.listener(|this, _: &SelectLineStart, _, cx| this.line_start(true, cx)))
            .on_action(cx.listener(|this, _: &SelectLineEnd, _, cx| this.line_end(true, cx)))
            .on_action(cx.listener(|this, _: &DocStart, _, cx| this.move_to(Pos::default(), false, cx)))
            .on_action(cx.listener(|this, _: &DocEnd, _, cx| {
                let end = this.doc.end();
                this.move_to(end, false, cx)
            }))
            .on_action(cx.listener(|this, _: &SelectDocStart, _, cx| this.move_to(Pos::default(), true, cx)))
            .on_action(cx.listener(|this, _: &SelectDocEnd, _, cx| {
                let end = this.doc.end();
                this.move_to(end, true, cx)
            }))
            .on_action(cx.listener(|this, _: &PageUp, _, cx| this.page(false, cx)))
            .on_action(cx.listener(|this, _: &PageDown, _, cx| this.page(true, cx)))
            .on_action(cx.listener(Self::bold))
            .on_action(cx.listener(Self::italic))
            .on_action(cx.listener(Self::toggle_task))
            .on_action(cx.listener(|this, _: &MakeStrike, _, cx| this.toggle_wrap("~~", "~~", SpanKind::Strike, cx)))
            .on_action(cx.listener(|this, _: &MakeCode, _, cx| this.toggle_wrap("`", "`", SpanKind::Code, cx)))
            .on_action(cx.listener(|this, _: &MakeUnderline, _, cx| this.toggle_wrap("<u>", "</u>", SpanKind::Underline, cx)))
            .on_action(cx.listener(|this, _: &MakeHeading, _, cx| this.cycle_heading(cx)))
            .on_action(cx.listener(|this, _: &MakeHeading1, _, cx| this.toggle_heading(1, cx)))
            .on_action(cx.listener(|this, _: &MakeHeading2, _, cx| this.toggle_heading(2, cx)))
            .on_action(cx.listener(|this, _: &MakeHeading3, _, cx| this.toggle_heading(3, cx)))
            .on_action(cx.listener(|this, _: &MakeLink, _, cx| this.make_link(cx)))
            .on_action(cx.listener(|this, _: &MakeBullets, _, cx| this.toggle_list(Making::Bullets, cx)))
            .on_action(cx.listener(|this, _: &MakeNumbers, _, cx| this.toggle_list(Making::Numbers, cx)))
            .on_action(cx.listener(|this, _: &MakeTasks, _, cx| this.toggle_list(Making::Tasks, cx)))
            .on_action(cx.listener(|this, _: &MakeQuote, _, cx| this.toggle_quote(cx)))
            .on_action(cx.listener(|this, _: &MakeIndent, _, cx| this.indent(false, cx)))
            .on_action(cx.listener(Self::select_all))
            .on_action(cx.listener(Self::select_word))
            .on_action(cx.listener(Self::select_everything))
            .on_action(cx.listener(Self::copy))
            .on_action(cx.listener(Self::cut))
            .on_action(cx.listener(Self::paste))
            .on_drag_move::<AssetDrag>(cx.listener(|this, e: &DragMoveEvent<AssetDrag>, _, cx| this.file_held(e.bounds.contains(&e.event.position), e.event.position, cx)))
            .on_drag_move::<ExternalPaths>(cx.listener(|this, e: &DragMoveEvent<ExternalPaths>, _, cx| this.file_held(e.bounds.contains(&e.event.position), e.event.position, cx)))
            .on_drop(cx.listener(Self::dropped))
            .on_drop(cx.listener(Self::dropped_asset))
            .on_action(cx.listener(Self::undo))
            .on_action(cx.listener(Self::redo))
            .child(EditorElement { editor: cx.entity().clone() })
            // Where a file held over the note would land, a frame at a time
            // while it is held, since the note may be going by under it.
            .children(lands.map(|y| div().absolute().left_0().right_0().top(px(y - 1.)).h(px(2.)).rounded_full().bg(ink)))
            .when(held, |d| d.child(crate::widgets::next_frame()))
            .into_any_element()
    }
}

// -- the element ------------------------------------------------------------

/// The element that lays the note out and paints it, one child of the
/// scroller the view around it draws.
struct EditorElement {
    editor: Entity<Editor>,
}

struct Prepainted {
    hitbox: Hitbox,
    /// The hitbox with room each side for a table's handles, which stand
    /// out in the page's margin.
    wide: Hitbox,
    /// The same room, laid over the frames and blocking nothing: hovered
    /// while nothing that occludes stands over the note there (a sheet's
    /// card, a menu, the find bar), the frames being the note's own. The
    /// pointer's hover in the note goes by it.
    over: Hitbox,
    /// The frames of the files the note embeds that show, laid out over
    /// their rows (`embed.rs`).
    frames: Vec<AnyElement>,
}

/// How much of a table's handles to paint, and where.
struct Controls {
    table: cells::TableBox,
    row: (f32, f32),
    col: usize,
    /// Which handle or edge the pointer is on.
    on: Option<cells::Control>,
    opacity: f32,
}

/// What paint takes out of the editor before it draws, since drawing
/// needs the app the editor is read through.
struct PaintInfo {
    focus: FocusHandle,
    pointer: CursorStyle,
    cache: Rc<RefCell<Cache>>,
    /// Each code block's first and last line, and where its plate begins.
    blocks: Vec<(usize, usize, f32)>,
    /// Each table's first and last line.
    tables: Vec<(usize, usize)>,
    sel: Sel,
    marked: Option<(Pos, Pos)>,
    caret: Option<Bounds<Pixels>>,
    find: Rc<Vec<(Pos, Pos)>>,
    pictures: Rc<RefCell<Pictures>>,
    /// The cell the caret is in, from the element's top left.
    /// The cell the caret is in, from the element's top left, and what
    /// shows of its table, which it is drawn inside.
    cell: Option<(Bounds<Pixels>, Bounds<Pixels>)>,
    controls: Option<Controls>,
    /// The bar and the handles of the picture the pointer is over.
    picture: Option<picture::PicPaint>,
    /// A row's or a column's move under way or settling (`cells::move_paint`).
    table_move: Option<cells::MovePaint>,
}

/// Words, with what stands behind and over them: chips, what the find
/// bar found, the selection, and an input method's underline. `line` is
/// the text's line, or none for words that are no part of the text.
fn paint_flow(flow: &crate::layout::Flow, origin: Point<Pixels>, line: Option<usize>, past_end: bool, info: &PaintInfo, theme: &gpui_component::Theme, window: &mut Window, cx: &mut App) {
    let lh = flow.line_h;
    for (b, color) in flow.chips(origin) {
        let b = Bounds::new(point(b.origin.x - px(flow.pad), b.origin.y + px(lh * 0.08)), size(b.size.width + px(flow.pad * 2.), px(lh * 0.84)));
        window.paint_quad(quad(b, px(4.), color, px(0.), theme.transparent, BorderStyle::default()));
    }
    let mut marked_boxes = Vec::new();
    if let Some(line) = line {
        // The find bar's matches on this line, washed; the one the bar
        // stands on is the selection, painted after.
        if !info.find.is_empty() {
            let wash = Hsla { s: 0.1, ..theme.selection };
            for &(fa, fb) in info.find.iter().filter(|(a, b)| a.line <= line && line <= b.line) {
                let from = if fa.line == line { fa.col } else { 0 };
                let to = if fb.line == line { fb.col } else { usize::MAX };
                for b in flow.boxes(from, to, origin) {
                    window.paint_quad(quad(b, px(2.), wash, px(0.), theme.transparent, BorderStyle::default()));
                }
            }
        }
        // The selection, as far as it lies on this line.
        let (sa, sb) = info.sel.range();
        if sa != sb && sa.line <= line && line <= sb.line {
            let from = if sa.line == line { sa.col } else { 0 };
            let to = if sb.line == line { sb.col } else { usize::MAX };
            let mut boxes = flow.boxes(from, to, origin);
            if past_end && sb.line > line {
                // The line's end is selected too: a little past the last word.
                if let Some(last) = boxes.last_mut() {
                    last.size.width += px(6.);
                } else {
                    boxes.push(Bounds::new(origin, size(px(6.), px(lh))));
                }
            }
            for b in boxes {
                window.paint_quad(fill(b, theme.selection));
            }
        }
        if let Some((ma, mb)) = info.marked.filter(|(ma, _)| ma.line == line) {
            let to = if mb.line == line { mb.col } else { usize::MAX };
            marked_boxes = flow.boxes(ma.col, to, origin);
        }
    }
    flow.paint(origin, window, cx);
    // An input method's composition, underlined.
    for b in marked_boxes {
        window.paint_quad(fill(Bounds::new(point(b.origin.x, b.origin.y + px(lh) - px(2.)), size(b.size.width, px(1.))), theme.foreground));
    }
}

/// A code block's language mark: how far in from the plate's top and
/// right it sits, its icon's size, and its name's (`layout.rs` shapes the
/// name at `MARK_PX`).
const MARK_IN: f32 = 9.;
const MARK_ICON: f32 = 13.;
/// The room the icons leave inside their box, and a letter after its ink.
const MARK_ICON_PAD: f32 = 1.5;
const MARK_BEARING: f32 = 0.5;
pub(crate) const MARK_PX: f32 = 11.5;

/// The ground and the outline of a table, the head's tint inside it. The
/// lines between its cells are each row's.
/// `line`: the frame's line too, unless that is drawn over the rows (a
/// table wider than its room, whose rows move under its frame).
#[allow(clippy::too_many_arguments)]
fn paint_plate(left: f32, top: f32, width: f32, height: f32, head: f32, line: bool, theme: &gpui_component::Theme, window: &mut Window) {
    let r = px(TABLE_R);
    let corners = Corners { top_left: r, top_right: r, bottom_left: px(0.), bottom_right: px(0.) };
    window.paint_quad(quad(Bounds::new(point(px(left), px(top)), size(px(width), px(head))), corners, theme.muted.opacity(0.7), px(0.), theme.transparent, BorderStyle::default()));
    if line {
        window.paint_quad(quad(Bounds::new(point(px(left), px(top)), size(px(width), px(height))), r, clear_of(theme.border), px(1.), theme.border, BorderStyle::default()));
    }
}

/// A table's row with each column shifted along it by `shift`, the one a
/// move carries left out: a column's move as it shows.
#[allow(clippy::too_many_arguments)]
fn paint_table_shifted(t: &crate::layout::TableRow, ox: f32, oy: f32, shift: &[f32], carried: Option<usize>, line: Option<usize>, info: &PaintInfo, theme: &gpui_component::Theme, window: &mut Window, cx: &mut App) {
    let left = ox + t.left();
    if !t.head {
        window.paint_quad(fill(Bounds::new(point(px(left), px(oy)), size(px(t.grid.width), px(1.))), theme.border));
    }
    for (c, flow) in t.cells.iter().enumerate() {
        if carried == Some(c) {
            continue;
        }
        let x = left + t.grid.xs[c] + shift.get(c).copied().unwrap_or(0.);
        if x > left + 0.5 {
            window.paint_quad(fill(Bounds::new(point(px(x), px(oy)), size(px(1.), px(t.height))), theme.border));
        }
        paint_flow(flow, point(px(x + crate::layout::CELL_X), px(oy + t.cell_y)), line, false, info, theme, window, cx);
    }
}

/// The card a moved row or column rides under the pointer: lifted on a
/// soft shadow, a little see-through, edged in the accent, holding the
/// words it carries.
#[allow(clippy::too_many_arguments)]
fn paint_move_card(m: &cells::MovePaint, card: Bounds<Pixels>, carried: usize, cache: &crate::layout::Cache, ox: f32, oy: f32, info: &PaintInfo, theme: &gpui_component::Theme, window: &mut Window, cx: &mut App) {
    let b = Bounds::new(point(px(ox) + card.origin.x, px(oy) + card.origin.y), card.size);
    // A shadow gpui would draw for an element, drawn here as rings that
    // thin out.
    for (spread, alpha) in [(6., 0.025), (4., 0.04), (2., 0.06)] {
        let s = Bounds::new(point(b.origin.x - px(spread), b.origin.y - px(spread) + px(2.)), size(b.size.width + px(spread * 2.), b.size.height + px(spread * 2.)));
        window.paint_quad(quad(s, px(6. + spread), gpui::black().opacity(alpha), px(0.), theme.transparent, BorderStyle::default()));
    }
    window.paint_quad(quad(b, px(6.), theme.background.opacity(0.9), px(0.), theme.transparent, BorderStyle::default()));
    window.with_content_mask(Some(ContentMask { bounds: b }), |window| {
        for line in m.first..=m.last {
            let (Some(entry), Some(top)) = (cache.entries.get(line), cache.tops.get(line)) else { continue };
            let Row::Table(t) = &*entry.row else { continue };
            if m.column {
                let y = oy + top;
                if t.head {
                    window.paint_quad(fill(Bounds::new(point(b.origin.x, px(y)), size(b.size.width, px(t.height))), theme.muted.opacity(0.7)));
                } else {
                    window.paint_quad(fill(Bounds::new(point(b.origin.x, px(y)), size(b.size.width, px(1.))), theme.border));
                }
                if let Some(flow) = t.cells.get(carried) {
                    paint_flow(flow, point(b.origin.x + px(crate::layout::CELL_X), px(y + t.cell_y)), None, false, info, theme, window, cx);
                }
            } else if line == if carried == 0 { m.first } else { m.first + carried + 1 } {
                if t.head {
                    window.paint_quad(fill(b, theme.muted.opacity(0.7)));
                }
                paint_table_shifted(t, ox, f32::from(b.origin.y), &[], None, None, info, theme, window, cx);
            }
        }
    });
    window.paint_quad(quad(b, px(6.), clear_of(theme.primary), px(1.), theme.primary.opacity(0.8), BorderStyle::default()));
}

/// One row at a place on the page. `line` is the text's line, or none
/// inside a block of HTML.
#[allow(clippy::too_many_arguments)]
fn paint_row(row: &Row, ox: f32, oy: f32, height: f32, full_w: Pixels, line: Option<usize>, info: &PaintInfo, theme: &gpui_component::Theme, window: &mut Window, cx: &mut App) {
    match row {
        Row::Text(r) => paint_text(r, ox, oy, height, line, info, theme, window, cx),
        Row::Pad { lang, blank, .. } => {
            // A blank line in the selection, its end taken: a strip as wide
            // as the one past a line of words, its whole height.
            let (sa, sb) = info.sel.range();
            if let (true, Some(line)) = (*blank, line) {
                if sa != sb && sa.line <= line && line < sb.line {
                    window.paint_quad(fill(Bounds::new(point(px(ox), px(oy)), size(px(6.), px(height))), theme.selection));
                }
            }
            if let Some((l, icon, color)) = lang {
                // The mark sits in the plate's corner as far from its top as
                // from its right, measured to what shows: the icon's top and
                // the name's last letter. The name's capitals are centered on
                // the icon, and its descenders stay in the fence's row.
                let name_w = f32::from(l.width());
                let x = f32::from(full_w) - name_w - (MARK_IN - MARK_BEARING);
                let icon_top = oy + MARK_IN - MARK_ICON_PAD;
                let cap = 0.727 * MARK_PX;
                let baseline = icon_top + MARK_ICON / 2. + cap / 2.;
                let tall = l.ascent + l.descent;
                let _ = l.paint(point(px(ox + x), px(baseline) - l.ascent), tall, TextAlign::Left, None, window, cx);
                let ib = Bounds::new(point(px(ox + x - MARK_ICON - 5.), px(icon_top)), size(px(MARK_ICON), px(MARK_ICON)));
                let _ = window.paint_svg(ib, SharedString::from(*icon), None, TransformationMatrix::unit(), *color, cx);
            }
        }
        Row::Hidden => {}
        Row::Rule { inset, line_h } => {
            let b = Bounds::new(point(px(ox + inset), px(oy + line_h / 2. - 1.)), size(full_w - px(*inset), px(2.)));
            window.paint_quad(fill(b, theme.border));
        }
        Row::Table(t) => {
            let left = ox + t.left();
            let total = t.grid.width;
            // A table wider than its room shows what of it is in the room.
            let room = Bounds::new(point(px(ox + t.inset), px(oy)), size(px(t.grid.room), px(t.height)));
            window.with_content_mask(t.grid.wide().then_some(ContentMask { bounds: room }), |window| {
                if !t.head {
                    window.paint_quad(fill(Bounds::new(point(px(left), px(oy)), size(px(total), px(1.))), theme.border));
                }
                for (c, flow) in t.cells.iter().enumerate() {
                    let x = left + t.grid.xs[c];
                    // A column moved out of sight is not drawn: of a table
                    // of thirty, most are.
                    if t.grid.wide() && (x + t.grid.cols[c] < f32::from(room.left()) || x > f32::from(room.right())) {
                        continue;
                    }
                    if c > 0 {
                        window.paint_quad(fill(Bounds::new(point(px(x), px(oy)), size(px(1.), px(t.height))), theme.border));
                    }
                    paint_flow(flow, point(px(x + crate::layout::CELL_X), px(oy + t.cell_y)), line, false, info, theme, window, cx);
                }
            });
        }
        Row::Nested(n) => {
            // A selection over the block is a wash over the whole of it.
            if let Some(line) = line {
                let (sa, sb) = info.sel.range();
                if sa != sb && sa.line <= line && line <= sb.line {
                    window.paint_quad(fill(Bounds::new(point(px(ox), px(oy)), size(full_w, px(n.height))), theme.selection));
                }
            }
            for &(first, last, inset) in &n.plates.code {
                let (Some((top, _)), Some((last_top, last_row))) = (n.rows.get(first), n.rows.get(last)) else { continue };
                let b = Bounds::new(point(px(ox + inset), px(oy + top)), size(full_w - px(inset), px(last_top + last_row.height() - top)));
                window.paint_quad(quad(b, px(8.), theme.muted, px(1.), theme.border, BorderStyle::default()));
            }
            for &(first, last) in &n.plates.tables {
                let (Some((top, Row::Table(head))), Some((last_top, last_row))) = (n.rows.get(first), n.rows.get(last)) else { continue };
                paint_plate(ox + head.left(), oy + top, head.grid.width, last_top + last_row.height() - top, head.height, true, theme, window);
            }
            for (top, inner) in &n.rows {
                paint_row(inner, ox, oy + top, inner.height(), full_w, None, info, theme, window, cx);
            }
        }
        Row::Picture(p) => {
            let control = Bounds::new(point(px(ox + p.x), px(oy + p.pad)), size(px(p.w), px(p.h)));
            let round = PICTURE_ROUND;
            // A frame is a view of its own, laid over the row (`embed.rs`);
            // so is a picture's bar, which comes over it on the pointer.
            if !p.embed {
                // Edged as a frame is, its bar standing inside the line. The
                // picture's own rim stops in the middle of that line, so the
                // soft edge a round corner gives it falls under the line and
                // never shows past it.
                let inner = Bounds::new(control.origin + point(px(0.5), px(0.5)), size(control.size.width - px(1.), control.size.height - px(1.)));
                let drawn = info.pictures.borrow().drawn.get(&p.path).cloned();
                match drawn {
                    Some(image) => {
                        let _ = window.paint_image(inner, inner, Corners::all(px(round - 0.5)), image, 0, false);
                    }
                    None => window.paint_quad(quad(inner, px(round - 0.5), theme.muted, px(0.), theme.transparent, BorderStyle::default())),
                }
                window.paint_quad(quad(control, px(round), clear_of(theme.border), px(1.), theme.border, BorderStyle::default()));
            }
            // Selected, whole or with what is around it: ringed in the
            // accent, out from its edge, so a frame over it shows it too.
            if let Some(line) = line {
                if !p.embed && covers(&info.sel, line) {
                    window.with_content_mask(None, |window| picture::paint_ring(control, theme.primary, window));
                }
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_text(r: &TextRow, ox: f32, oy: f32, height: f32, line: Option<usize>, info: &PaintInfo, theme: &gpui_component::Theme, window: &mut Window, cx: &mut App) {
    let text_origin = point(px(ox + r.inset), px(oy + r.top_pad));
    paint_flow(&r.flow, text_origin, line, true, info, theme, window, cx);
    let lh = px(r.flow.line_h);
    for w in &r.widgets {
        match w {
            Widget::Bullet { x, y, w } => {
                // On the device's pixels: between two, a hairline blurs
                // into a gray band.
                let scale = window.scale_factor();
                let snap = |v: f32| (v * scale).round() / scale;
                window.paint_quad(fill(Bounds::new(point(px(snap(ox + x)), px(snap(oy + y))), size(px(snap(*w)), px(1.))), theme.muted_foreground));
            }
            Widget::Number { line: shaped, x, y } => {
                let _ = shaped.paint(point(px(ox + x), px(oy + y)), lh, TextAlign::Left, None, window, cx);
            }
            Widget::Task { bounds: b, done } => {
                let b = Bounds::new(point(px(ox) + b.origin.x, px(oy) + b.origin.y), b.size);
                if *done {
                    window.paint_quad(quad(b, px(4.), theme.primary, px(0.), theme.transparent, BorderStyle::default()));
                    let inner = Bounds::new(point(b.origin.x + b.size.width * 0.15, b.origin.y + b.size.height * 0.15), size(b.size.width * 0.7, b.size.height * 0.7));
                    let _ = window.paint_svg(inner, "icons/check.svg".into(), None, TransformationMatrix::unit(), theme.primary_foreground, cx);
                } else {
                    window.paint_quad(quad(b, px(4.), clear_of(theme.muted_foreground), px(1.5), theme.muted_foreground.opacity(0.7), BorderStyle::default()));
                }
            }
            Widget::Guide { x } => window.paint_quad(fill(Bounds::new(point(px(ox + x), px(oy)), size(px(1.), px(height))), theme.border)),
            Widget::Bar { x } => window.paint_quad(fill(Bounds::new(point(px(ox + x), px(oy)), size(px(2.), px(height))), theme.primary.opacity(0.7))),
        }
    }
}

/// A table's handles and the strips that add to it, over the page.
#[allow(clippy::too_many_arguments)]
fn paint_controls(c: &Controls, ox: f32, oy: f32, page: Hsla, theme: &gpui_component::Theme, window: &mut Window, cx: &mut App) {
    use cells::{Control, ADD, ADD_GAP, GRIP_LONG, GRIP_SHORT};
    let k = c.opacity;
    let b = &c.table;
    // A handle: its dots, two rows of three along its long side.
    let grip = |bounds: Bounds<Pixels>, upright: bool, on: bool, window: &mut Window| {
        // Idle, on the ground the note stands on.
        let ground = if on { theme.primary } else { page };
        let ink = if on { theme.primary_foreground } else { theme.muted_foreground };
        window.paint_quad(quad(bounds, px(4.), ground.opacity(k), px(1.), (if on { theme.primary } else { theme.border }).opacity(k), BorderStyle::default()));
        let (cx0, cy0) = (bounds.origin.x + bounds.size.width / 2., bounds.origin.y + bounds.size.height / 2.);
        for long in [-4.5, 0., 4.5] {
            for short in [-2., 2.] {
                let (dx, dy) = if upright { (short, long) } else { (long, short) };
                let dot = Bounds::new(point(cx0 + px(dx - 1.), cy0 + px(dy - 1.)), size(px(2.), px(2.)));
                window.paint_quad(quad(dot, px(1.), ink.opacity(k), px(0.), theme.transparent, BorderStyle::default()));
            }
        }
    };
    let strip = |bounds: Bounds<Pixels>, on: bool, window: &mut Window, cx: &mut App| {
        let ground = if on { theme.primary.opacity(0.14 * k) } else { theme.muted.opacity(0.6 * k) };
        window.paint_quad(quad(bounds, px(4.), ground, px(0.), theme.transparent, BorderStyle::default()));
        let side = px(12.);
        let at = point(bounds.origin.x + (bounds.size.width - side) / 2., bounds.origin.y + (bounds.size.height - side) / 2.);
        let ink = if on { theme.primary } else { theme.muted_foreground };
        let _ = window.paint_svg(Bounds::new(at, size(side, side)), "icons/plus.svg".into(), None, TransformationMatrix::unit(), ink.opacity(k), cx);
    };
    let (left, top, right, bottom) = (ox + b.left, oy + b.top, ox + b.right, oy + b.bottom);
    strip(Bounds::new(point(px(right + ADD_GAP), px(top)), size(px(ADD), px(bottom - top))), c.on == Some(Control::AddColumn), window, cx);
    strip(Bounds::new(point(px(left), px(bottom + ADD_GAP)), size(px(right - left), px(ADD))), c.on == Some(Control::AddRow), window, cx);
    let row_mid = oy + (c.row.0 + c.row.1) / 2.;
    grip(Bounds::new(point(px(left - GRIP_SHORT / 2.), px(row_mid - GRIP_LONG / 2.)), size(px(GRIP_SHORT), px(GRIP_LONG))), true, matches!(c.on, Some(Control::RowGrip(_))), window);
    if let Some(mid) = b.column_mid(c.col).map(|mid| ox + mid) {
        grip(Bounds::new(point(px(mid - GRIP_LONG / 2.), px(top - GRIP_SHORT / 2.)), size(px(GRIP_LONG), px(GRIP_SHORT))), false, matches!(c.on, Some(Control::ColumnGrip(_))), window);
    }
    if let Some(Control::Edge(col)) = c.on {
        if let Some(x) = b.edge(col) {
            window.paint_quad(fill(Bounds::new(point(px(ox + x - 1.), px(top)), size(px(2.), px(bottom - top))), theme.primary));
        }
    }
}

impl Element for EditorElement {
    type RequestLayoutState = ();
    type PrepaintState = Prepainted;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, window: &mut Window, cx: &mut App) -> (LayoutId, ()) {
        // Whether the keyboard is in the editor, known before the layout,
        // since the marks around the caret show only while it is; and the
        // caret begins to blink as the keyboard arrives.
        self.editor.update(cx, |e, cx| {
            let now = e.focus.is_focused(window);
            if now != e.focused {
                stamp(if now { "editor focus gained" } else { "editor focus lost" });
            }
            let active = window.is_window_active();
            // The caret begins again as the keyboard arrives or the window
            // comes to the front, from its lit half.
            if now && active && !(e.focused && e.active) {
                e.kick_blink(cx);
            }
            e.focused = now;
            e.active = active;
        });
        stamp("editor request_layout");
        let mut style = Style::default();
        style.size.width = relative(1.).into();
        let foot = self.editor.read(cx).foot;
        if foot.is_some() {
            style.flex_grow = 1.;
            style.flex_shrink = 0.;
        }
        let foot = foot.unwrap_or(0.);
        let editor = self.editor.clone();
        // The height is the note's at the width it is given.
        let id = window.request_measured_layout(style, move |known, available, window, cx| {
            let width = known.width.or(match available.width {
                AvailableSpace::Definite(w) => Some(w),
                _ => None,
            });
            // Asked with no width, gpui measures what the editor would take:
            // the last layout's width answers, never a layout at a stand-in
            // width that the next call throws away.
            let width = match width {
                Some(w) => f32::from(w).max(80.),
                None => Some(editor.read(cx).cache.borrow().width).filter(|w| *w > 0.).unwrap_or(600.),
            };
            let started = Instant::now();
            let total = editor.update(cx, |e, cx| {
                e.relayout(width, window, cx);
                e.cache.borrow().total
            });
            if tracing() {
                eprintln!("trace measure width={width} known={:?} avail={:?}", known.width, available.width);
            }
            trace("relayout", started);
            size(px(width), px(total.max(f32::from(window.line_height())) + foot))
        });
        (id, ())
    }

    fn prepaint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, bounds: Bounds<Pixels>, _: &mut (), window: &mut Window, cx: &mut App) -> Prepainted {
        stamp("editor prepaint");
        let sides = px(self.editor.read(cx).sides);
        let hitbox = window.insert_hitbox(Bounds::new(point(bounds.origin.x - sides, bounds.origin.y), size(bounds.size.width + sides * 2., bounds.size.height)), HitboxBehavior::Normal);
        let far = px(cells::ADD + cells::ADD_GAP + 4.).max(sides);
        let room = Bounds::new(point(bounds.origin.x - far, bounds.origin.y), size(bounds.size.width + far * 2., bounds.size.height + far));
        let wide = window.insert_hitbox(room, HitboxBehavior::Normal);
        self.editor.update(cx, |e, cx| {
            e.origin = bounds.origin;
            e.read_pictures(cx);
            e.read_pdfs(cx);
            // The scroller reads its offset before its child is laid out,
            // so a move made here shows at the next frame, which is asked for.
            // The table first: it moves the caret the page then goes to.
            let slid = e.want_scroll && e.slide_to_caret();
            if (e.want_scroll && e.scroll_to_caret(bounds, window)) || slid {
                cx.notify();
            }
        });
        // Each frame that shows, over its row: after the editor's own
        // hitboxes, so a press on a frame is the frame's.
        let shown = self.editor.update(cx, |e, cx| e.frames_in_view(bounds, window, cx));
        let cards = self.editor.update(cx, |e, cx| e.cards_in_view(bounds, window, cx));
        let mut frames = Vec::with_capacity(shown.len() + cards.len());
        let views = shown.into_iter().map(|(f, b)| (f.into_any_element(), b)).chain(cards.into_iter().map(|(c, b)| (c.into_any_element(), b)));
        for (mut el, b) in views {
            el.layout_as_root(b.size.map(AvailableSpace::Definite), window, cx);
            el.prepaint_at(b.origin, window, cx);
            frames.push(el);
        }
        let over = window.insert_hitbox(room, HitboxBehavior::Normal);
        Prepainted { hitbox, wide, over, frames }
    }

    fn paint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, bounds: Bounds<Pixels>, _: &mut (), prepaint: &mut Prepainted, window: &mut Window, cx: &mut App) {
        let theme = cx.theme().clone();
        let editor = self.editor.clone();
        stamp("paint begins");
        let paint_started = Instant::now();
        let (ox, oy) = (f32::from(bounds.origin.x), f32::from(bounds.origin.y));
        let info = editor.update(cx, |e, cx| {
            e.focused = e.focus.is_focused(window);
            e.paint_info(point(px(ox), px(oy)), window, cx)
        });
        window.handle_input(&info.focus, ElementInputHandler::new(bounds, editor.clone()), cx);
        window.set_cursor_style(info.pointer, if info.controls.is_some() || info.picture.is_some() { &prepaint.wide } else { &prepaint.hitbox });

        let cache = info.cache.borrow();
        let view = window.content_mask().bounds;
        let visible = |top: f32, h: f32| oy + top + h >= f32::from(view.top()) - 1. && oy + top <= f32::from(view.bottom()) + 1.;
        let first = cache.tops.partition_point(|t| *t <= f32::from(view.top()) - oy).saturating_sub(1);

        // The plates behind code blocks and tables, before anything on them.
        for &(first_line, last_line, inset) in &info.blocks {
            let (Some(top), Some(last)) = (cache.tops.get(first_line), cache.entries.get(last_line)) else { continue };
            let bottom = cache.tops[last_line] + last.height;
            if !visible(*top, bottom - top) {
                continue;
            }
            let b = Bounds::new(point(px(ox + inset), px(oy + top)), size(bounds.size.width - px(inset), px(bottom - top)));
            window.paint_quad(quad(b, px(8.), theme.muted, px(1.), theme.border, BorderStyle::default()));
        }
        // The tables wider than their room: where, and how far moved along.
        let mut wide: Vec<(Bounds<Pixels>, f32, f32)> = Vec::new();
        let router = cx.try_global::<crate::scroll::Router>().map(|r| r.0.clone());
        for &(first_line, last_line) in &info.tables {
            let (Some(top), Some(last), Some(head)) = (cache.tops.get(first_line), cache.entries.get(last_line), cache.entries.get(first_line)) else { continue };
            let bottom = cache.tops[last_line] + last.height;
            if let (Row::Table(t), true) = (&*head.row, visible(*top, bottom - top)) {
                let room = Bounds::new(point(px(ox + t.inset), px(oy + top)), size(px(t.grid.room), px(bottom - top)));
                if t.grid.wide() {
                    wide.push((room, t.grid.shift.get(), t.grid.reach()));
                    // A gesture across it moves it along, as the note's
                    // scroller would move the note (`scroll.rs`).
                    if let Some(router) = router.as_ref() {
                        let editor = editor.downgrade();
                        router.name_side(room, Rc::new(move |e: &ScrollEvent, _, cx: &mut App| {
                            let dx = f32::from(e.delta.pixel_delta(px(20.)).x);
                            let _ = editor.update(cx, |ed, cx| ed.shift_table(first_line, dx, cx));
                        }));
                    }
                }
                // At what shows of it, so its corners are round there; the
                // frame's line of a wide table is drawn over its rows, below.
                paint_plate(ox + t.inset, oy + top, t.grid.shown(), bottom - top, head.height, !t.grid.wide(), &theme, window);
            }
        }

        // The slot a carried row or column would land in, under the words.
        if let Some(b) = info.table_move.as_ref().and_then(|m| m.slot) {
            let b = Bounds::new(point(px(ox) + b.origin.x + px(2.), px(oy) + b.origin.y + px(2.)), size(b.size.width - px(4.), b.size.height - px(4.)));
            window.paint_quad(quad(b, px(4.), theme.primary.opacity(0.07), px(1.), theme.primary.opacity(0.35), BorderStyle::default()));
        }
        let mut rings: Vec<Bounds<Pixels>> = Vec::new();
        for line in first..cache.entries.len() {
            let entry = &cache.entries[line];
            let top = cache.tops[line];
            if oy + top > f32::from(view.bottom()) + 1. {
                break;
            }
            if entry.height <= 0. || !visible(top, entry.height) {
                continue;
            }
            match (&info.table_move, &*entry.row) {
                (Some(m), Row::Table(t)) if (m.first..=m.last).contains(&line) => {
                    let row = if line == m.first { 0 } else { line - m.first - 1 };
                    if m.column {
                        paint_table_shifted(t, ox, oy + top, &m.shift, m.carried, Some(line), &info, &theme, window, cx);
                    } else if m.carried != Some(row) {
                        let dy = m.shift.get(row).copied().unwrap_or(0.);
                        paint_row(&entry.row, ox, oy + top + dy, entry.height, bounds.size.width, Some(line), &info, &theme, window, cx);
                    }
                }
                _ => paint_row(&entry.row, ox, oy + top, entry.height, bounds.size.width, Some(line), &info, &theme, window, cx),
            }
            // A frame's ring goes on after the frame, which covers what
            // is past its round corners in the sheet's color.
            if let Row::Picture(p) = &*entry.row {
                if p.embed && covers(&info.sel, line) {
                    rings.push(Bounds::new(point(px(ox + p.x), px(oy + top + p.pad)), size(px(p.w), px(p.h))));
                }
            }
        }
        // What of a wide table is past its room fades out at that edge, as
        // the note does at the page's top and foot.
        let ground = editor.read(cx).ground.unwrap_or(theme.background);
        for (room, shift, reach) in wide {
            const FADE: f32 = 36.;
            let (left, right) = ((shift / FADE).min(1.), ((reach - shift) / FADE).min(1.));
            let edge = |x: Pixels, angle: f32, k: f32, window: &mut Window| {
                let b = Bounds::new(point(x, room.origin.y + px(1.)), size(px(FADE), room.size.height - px(2.)));
                window.paint_quad(fill(b, linear_gradient(angle, linear_color_stop(ground.opacity(k), 0.), linear_color_stop(ground.opacity(0.), 1.))));
            };
            if left > 0. {
                edge(room.origin.x, 90., left, window);
            }
            if right > 0. {
                edge(room.right() - px(FADE), 270., right, window);
            }
            // The fade is a box, as what moves under it is, and the frame's
            // corners are round: so its four corners are painted in the
            // ground outside the frame's curve (one quad's border, as wide
            // as the corner is round, kept to the frame), and the frame's
            // line is drawn over all of it.
            let r = px(TABLE_R);
            window.with_content_mask(Some(ContentMask { bounds: room }), |window| {
                window.paint_quad(quad(room.dilate(r), r * 2., clear_of(ground), r, ground, BorderStyle::default()));
            });
            window.paint_quad(quad(room, r, clear_of(theme.border), px(1.), theme.border, BorderStyle::default()));
        }
        if let Some(m) = &info.table_move {
            if let (Some(card), Some(carried)) = (m.card, m.carried) {
                paint_move_card(m, card, carried, &cache, ox, oy, &info, &theme, window, cx);
            }
            if m.moving {
                window.request_animation_frame();
            }
        }
        drop(cache);
        if let Some((b, frame)) = info.cell {
            let at = |b: Bounds<Pixels>| Bounds::new(point(px(ox) + b.origin.x, px(oy) + b.origin.y), b.size);
            let (b, frame) = (at(b), at(frame));
            // A cell reaches a point past its row, onto the line of the row
            // under it; the last row has none, and ends with the table.
            let foot = frame.bottom() - px(1.);
            let b = Bounds::from_corners(b.origin, point(b.right(), b.bottom().min(foot)));
            // A corner of the cell that is a corner of its table is as round
            // as the table's.
            let near = |a: Pixels, b: Pixels| (a - b).abs() < px(0.5);
            let (l, t, r, f) = (near(b.left(), frame.left()), near(b.top(), frame.top()), near(b.right(), frame.right()), near(b.bottom(), foot));
            let round = |is: bool| if is { px(TABLE_R) } else { px(3.) };
            let corners = Corners { top_left: round(l && t), top_right: round(r && t), bottom_left: round(l && f), bottom_right: round(r && f) };
            window.with_content_mask(Some(ContentMask { bounds: frame }), |window| {
                window.paint_quad(quad(b, corners, clear_of(theme.primary), px(1.5), theme.primary, BorderStyle::default()));
            });
        }
        if let Some(c) = &info.controls {
            window.with_content_mask(None, |window| paint_controls(c, ox, oy, ground, &theme, window, cx));
            if c.opacity < 1. {
                window.request_animation_frame();
            }
        }
        if let Some(b) = info.caret {
            window.paint_quad(fill(b, theme.caret));
        }
        // Under a finger: the selection's handles, and the system's edit menu over it.
        if cfg!(target_os = "ios") {
            if let Some(bars) = editor.read(cx).handle_bars() {
                touch::paint_handles(bars, theme.caret, window);
            }
            editor.update(cx, |e, cx| e.settle_menu(window, cx));
            touch::listen(editor.clone(), bounds, prepaint.hitbox.clone(), prepaint.wide.clone(), window);
        }
        trace("paint", paint_started);

        // The pointer: a press places the caret or takes a widget, a drag
        // selects, a press on a link follows it.
        let (hitbox, wide) = (prepaint.hitbox.clone(), prepaint.wide.clone());
        let ed = editor.clone();
        window.on_mouse_event(move |ev: &MouseDownEvent, phase, window, cx| {
            if phase != DispatchPhase::Bubble || ev.button != MouseButton::Left || !wide.is_hovered(window) {
                return;
            }
            let (x, y) = (f32::from(ev.position.x - bounds.origin.x), f32::from(ev.position.y - bounds.origin.y));
            let taken = ed.update(cx, |e, cx| e.press_control(x, y, ev.position, ev.click_count, cx) || e.press_picture(x, y, ev.click_count, ev.modifiers.shift, window, cx));
            if taken {
                cx.stop_propagation();
                crate::widgets::swallow_click(window, cx);
                return;
            }
            if !hitbox.is_hovered(window) {
                return;
            }
            // The press is the editor's: the scroller around it hears a
            // press in the margin only, which takes the keyboard back.
            cx.stop_propagation();
            stamp("mouse down");
            ed.update(cx, |e, cx| {
                cx.emit(EditorEvent::Pressed);
                let (before, was_focused) = (e.sel, e.focus.is_focused(window));
                // Under the last line, on a page the editor fills: the
                // caret at the words' end.
                if e.below_all(x, y) {
                    e.press_below(ev.modifiers.shift, window, cx);
                    return;
                }
                // As the note reads a press selects as anywhere else, for
                // ⌘C and the find to work on, and a link waits for the
                // release, so a selection can begin on one.
                let reading = e.mode == Mode::Reading;
                // A picture opens in the viewer at a double click, at a
                // click while it cannot change, or at a finger's tap.
                let views = e.picture_at(x, y).filter(|_| ev.click_count == 2 || (ev.click_count == 1 && (!e.pictures_change() || cfg!(target_os = "ios")))).map(|(_, line)| line);
                // Under a finger the words are not given the keyboard for
                // a tap that only looks: it would bring the keys up under
                // the viewer, and again as the viewer closed.
                if !e.focus.is_focused(window) && !(cfg!(target_os = "ios") && views.is_some()) {
                    window.focus(&e.focus, cx);
                }
                if let Some(line) = views {
                    e.view_picture(line, bounds.origin, cx);
                    return;
                }
                // On an iPhone the keyboard may have been put away by the
                // system (a finger drawn down into it) with the words
                // still its owner: a press in them asks for it again.
                if cfg!(target_os = "ios") && !e.locked() {
                    window.request_virtual_keyboard();
                }
                match e.hit(x, y) {
                    Some(Hit::Task(line)) if !e.read_only => {
                        e.toggle_task_on(line, cx);
                        e.doc.end_step();
                    }
                    Some(Hit::Link(target)) if !reading && (ev.modifiers.secondary(cx) || (ev.click_count <= 1 && !e.writing_link(x, y))) => e.follow(target, cx),
                    hit => {
                        e.pressed_link = match hit {
                            Some(Hit::Link(target)) if reading && (ev.modifiers.secondary(cx) || ev.click_count <= 1) => Some(target),
                            _ => None,
                        };
                        // Beside a picture is not on it: the line nearest.
                        let beside = e.beside_picture(x, y);
                        let p = match beside {
                            Some(Some(p)) => p,
                            Some(None) => return,
                            None => match e.pos_at(x, y, &e.cache.borrow()) {
                                Some(p) => p,
                                None => return,
                            },
                        };
                        let grain = Grain::of_clicks(ev.click_count);
                        let (a, b) = e.grain_range(p, grain);
                        if ev.modifiers.shift && grain == Grain::Char {
                            e.sel.head = e.held_to(e.sel.anchor, p);
                        } else {
                            e.sel = Sel { anchor: a, head: b };
                        }
                        e.drag = Some((grain, a, b));
                        e.preferred_x = None;
                        e.tapped(ev.click_count, before, was_focused);
                        e.kick_blink(cx);
                        cx.notify();
                    }
                }
            });
            crate::widgets::swallow_click(window, cx);
        });
        let (hitbox, wide, ed) = (prepaint.hitbox.clone(), prepaint.wide.clone(), editor.clone());
        window.on_mouse_event(move |ev: &MouseDownEvent, phase, window, cx| {
            if phase != DispatchPhase::Bubble || ev.button != MouseButton::Right || !wide.is_hovered(window) {
                return;
            }
            let (x, y) = (f32::from(ev.position.x - bounds.origin.x), f32::from(ev.position.y - bounds.origin.y));
            let on_control = ed.read(cx).control_at(x, y).is_some_and(|c| matches!(c, cells::Control::RowGrip(_) | cells::Control::ColumnGrip(_)));
            if !on_control && !hitbox.is_hovered(window) {
                return;
            }
            cx.stop_propagation();
            ed.update(cx, |e, cx| {
                let at = e.right_press(x, y, window, cx);
                cx.emit(EditorEvent::Menu(ev.position, at));
                cx.notify();
            });
        });
        let (ed, over) = (editor.clone(), prepaint.over.clone());
        window.on_mouse_event(move |ev: &MouseMoveEvent, phase, window, cx| {
            if phase != DispatchPhase::Bubble {
                return;
            }
            // Under a sheet's card, a menu or the find bar the note is not
            // under the pointer: nothing of it lights (`docs/design.md`, The
            // pointer). A drag begun in it goes on wherever the pointer goes.
            let (x, y) = if ev.pressed_button.is_none() && !over.is_hovered(window) {
                (-1e6, -1e6)
            } else {
                (f32::from(ev.position.x - bounds.origin.x), f32::from(ev.position.y - bounds.origin.y))
            };
            ed.update(cx, |e, cx| {
                if ev.pressed_button == Some(MouseButton::Left) && e.table_drag.is_some() {
                    // A move's card follows the pointer.
                    e.pointer_at = (x, y);
                }
                if ev.pressed_button == Some(MouseButton::Left) && (e.drag_control(x, y, ev.modifiers.alt, cx) || e.drag_picture(x, y, cx)) {
                    return;
                }
                if let (Some((grain, a, b)), Some(MouseButton::Left)) = (e.drag, ev.pressed_button) {
                    if let Some(p) = e.pos_at(x, y.max(0.), &e.cache.borrow()) {
                        let (pa, pb) = e.grain_range(p, grain);
                        let (anchor, head) = if pa < a { (b, pa) } else { (a, pb.max(b)) };
                        let head = e.held_to(anchor, head);
                        if e.sel != (Sel { anchor, head }) {
                            e.sel = Sel { anchor, head };
                            e.want_scroll = true;
                            if anchor != head {
                                e.pressed_link = None;
                            }
                            cx.notify();
                        }
                    }
                } else {
                    e.pointer_at = (x, y);
                    e.point_at_table(x, y, cx);
                    e.point_at_picture(x, y, cx);
                    let inside = window.mouse_position().x >= bounds.origin.x;
                    let pointer = match (e.control_at(x, y), e.picture_edge_at(x, y)) {
                        (Some(cells::Control::Edge(_)), _) => CursorStyle::ResizeColumn,
                        (_, Some(edge)) => edge.cursor(),
                        (Some(_), _) => CursorStyle::PointingHand,
                        (None, None) if e.pictures_change() && e.picture_at(x, y).is_some_and(|(_, l)| e.object_line(l)) => CursorStyle::Arrow,
                        (None, None) if e.under_words(y) => CursorStyle::IBeam,
                        (None, None) => match e.hit(x, y) {
                            Some(Hit::Link(_)) if inside && (e.mode == Mode::Reading || ev.modifiers.secondary(cx) || !e.writing_link(x, y)) => CursorStyle::PointingHand,
                            Some(Hit::Task(_)) if inside && !e.read_only => CursorStyle::PointingHand,
                            _ => CursorStyle::IBeam,
                        },
                    };
                    if pointer != e.pointer {
                        e.pointer = pointer;
                        cx.notify();
                    }
                }
            });
        });
        let ed = editor;
        window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
            if phase == DispatchPhase::Bubble {
                ed.update(cx, |e, cx| {
                    if e.drop_control(cx) || e.drop_picture(cx) {
                        return;
                    }
                    if let Some(target) = e.pressed_link.take() {
                        e.follow(target, cx);
                    }
                    // A line half in the page's edge fade takes a press on
                    // its half in sight. It is lifted clear here, not at
                    // the press, so the words do not move under a drag
                    // about to begin.
                    if e.drag.take().is_some() {
                        e.want_scroll = true;
                        cx.notify();
                    }
                });
            }
        });
        for frame in &mut prepaint.frames {
            frame.paint(window, cx);
        }
        // The rings around pieces, over the frames they stand around.
        window.with_content_mask(None, |window| {
            for b in rings {
                picture::paint_ring(b, theme.primary, window);
            }
            if let Some(c) = &info.picture {
                picture::paint_picture_edge(c, ox, oy, &theme, window);
            }
        });
        if info.picture.as_ref().is_some_and(|c| c.opacity < 1.) {
            window.request_animation_frame();
        }
    }
}

/// The selection takes something of `line` and is not a caret.
fn covers(sel: &Sel, line: usize) -> bool {
    let (a, b) = sel.range();
    a != b && a.line <= line && line <= b.line
}

impl Editor {
    /// What the drawing needs, read once.
    fn paint_info(&mut self, _: Point<Pixels>, _: &mut Window, _: &mut Context<Self>) -> PaintInfo {
        let (sa, _) = self.sel.range();
        let cache = self.cache.borrow();
        // A caret in a table's column that is moved out of sight is not drawn.
        let caret = (self.sel.is_caret() && self.caret_shown()).then(|| self.caret_at(sa)).flatten().filter(|c| self.table_shows(sa.line, c.x, &cache)).map(|c| Bounds::new(point(px(c.x), px(c.bar_y)), size(px(1.5), px(c.bar_h))));
        let cell = self.revealing().then(|| self.cell_of(self.sel.head)).flatten().and_then(|at| {
            let t = self.table(at.table)?;
            let b = cells::table_box(t, &cache)?;
            let line = t.line_of(at.row);
            let (x, w) = (*b.grid.xs.get(at.col)?, *b.grid.cols.get(at.col)?);
            // With what shows of the table, which it is drawn inside.
            let frame = Bounds::new(point(px(b.left), px(b.top)), size(px(b.right - b.left), px(b.bottom - b.top + 1.)));
            Some((Bounds::new(point(px(b.origin + x), px(cache.tops[line])), size(px(w), px(cache.entries.get(line)?.height + 1.))), frame))
        });
        let (mut control_on, mut hover_row) = (None, None);
        if let Some(h) = self.hover {
            if let Some(t) = self.table(h.first) {
                let line = t.line_of(h.row);
                hover_row = cache.entries.get(line).map(|e| (cache.tops[line], cache.tops[line] + e.height));
            }
            let p = self.pointer_at;
            drop(cache);
            control_on = self.control_at(p.0, p.1);
            // The edge being dragged stays lit, the pointer on it or not.
            if let Some(cells::TableDrag::Width { col, .. }) = &self.table_drag {
                control_on = Some(cells::Control::Edge(*col));
            }
            return self.finish_info(sa, caret, cell, control_on, hover_row);
        }
        drop(cache);
        self.finish_info(sa, caret, cell, control_on, hover_row)
    }

    fn finish_info(&mut self, _: Pos, caret: Option<Bounds<Pixels>>, cell: Option<(Bounds<Pixels>, Bounds<Pixels>)>, on: Option<cells::Control>, hover_row: Option<(f32, f32)>) -> PaintInfo {
        let origin = point(self.origin.x, self.origin.y);
        let shift = |b: Bounds<Pixels>| Bounds::new(point(origin.x + b.origin.x, origin.y + b.origin.y), b.size);
        let cache = self.cache.borrow();
        let controls = self.hover.and_then(|h| {
            let table = cells::table_box(self.table(h.first)?, &cache)?;
            let opacity = (h.since.elapsed().as_secs_f32() / 0.12).min(1.);
            Some(Controls { table, row: hover_row?, col: h.col, on, opacity })
        });
        drop(cache);
        let table_move = self.move_paint();
        PaintInfo {
            focus: self.focus.clone(),
            pointer: self.pointer,
            cache: self.cache.clone(),
            blocks: self.analysis.code_blocks.iter().map(|b| (b.first, b.last, self.reader().column_of(&self.analysis.lines[b.first]))).collect(),
            tables: self.analysis.tables.iter().map(|t| (t.first, t.last)).collect(),
            sel: self.sel,
            marked: self.marked,
            caret: caret.map(shift),
            find: self.find.clone(),
            pictures: self.pictures.clone(),
            cell,
            controls,
            picture: self.picture_paint(),
            table_move,
        }
    }

    /// A right click: what it was on, with the selection put as a Mac's
    /// text puts it.
    fn right_press(&mut self, x: f32, y: f32, window: &mut Window, cx: &mut Context<Self>) -> MenuAt {
        if let Some(control) = self.control_at(x, y) {
            let hover = self.hover;
            let scope = match control {
                cells::Control::RowGrip(_) => Some(Scope::Row),
                cells::Control::ColumnGrip(_) => Some(Scope::Column),
                _ => None,
            };
            if let (Some(scope), Some(h)) = (scope, hover) {
                let cell = CellAt { table: h.first, row: h.row, col: h.col };
                return MenuAt { table: self.table_facts(cell).map(|f| (cell, scope, f)), ..Default::default() };
            }
        }
        // Under the words is on nothing, and nothing moves.
        if self.under_words(y) {
            return MenuAt::default();
        }
        // On a link nothing moves: the keyboard taken here would wake the
        // marks on the caret's line.
        let link = self.link_at(x, y);
        if link.is_some() {
            let file = link.as_ref().and_then(|l| l.url.as_deref()).and_then(|url| self.file_of(url));
            let layout = self.pos_at(x, y, &self.cache.borrow()).and_then(|p| self.layout_at(p.line, p.col));
            return MenuAt { link, file, layout, ..Default::default() };
        }
        // On a picture the picture is selected whole, and the menu is its
        // own and its file's, as its bar's is.
        if let Some((file, line)) = self.picture_at(x, y) {
            if self.object_line(line) {
                self.select_object(line, window, cx);
            }
            return self.piece_menu(line, Some(file).filter(|_| !self.is_web_card(line)));
        }
        if !self.focus.is_focused(window) {
            window.focus(&self.focus, cx);
        }
        let place = self.pos_at(x, y, &self.cache.borrow());
        let issue = place.and_then(|p| self.issue_at(self.doc.offset_of(p)));
        if issue.is_some() {
            if let Some(p) = place {
                self.sel = Sel::caret(p);
                self.kick_blink(cx);
            }
        } else {
            self.select_for_menu(x, y, cx);
        }
        let table = place.and_then(|p| self.cell_of(p)).and_then(|c| Some((c, Scope::Cell, self.table_facts(c)?)));
        MenuAt { link: None, issue, table, ..Default::default() }
    }

    /// A card of a page of the web stands on `line`: it has no file.
    fn is_web_card(&self, line: usize) -> bool {
        matches!(self.cache.borrow().entries.get(line).map(|e| &*e.row), Some(Row::Picture(p)) if p.web)
    }

    /// The file a link leads to, when it is one of the vault's and not a note.
    fn file_of(&self, url: &str) -> Option<PathBuf> {
        let pictures = self.pictures.borrow();
        onyx_core::vault::find_file(pictures.vault.as_deref(), &pictures.note, url).filter(|p| !onyx_core::vault::is_note(p))
    }

    /// The picture drawn under a point, when one is, and its line.
    pub(super) fn picture_at(&self, x: f32, y: f32) -> Option<(PathBuf, usize)> {
        let cache = self.cache.borrow();
        if cache.entries.is_empty() {
            return None;
        }
        let line = self.line_at(y, &cache);
        let (entry, top) = (cache.entries.get(line)?, cache.tops[line]);
        let Row::Picture(p) = &*entry.row else { return None };
        let top = top + p.pad;
        (x >= p.x && x <= p.x + p.w && y >= top && y <= top + p.h).then(|| (p.path.clone(), line))
    }

    /// The pictures a layout met, read off the window's thread.
    fn read_pictures(&mut self, cx: &mut Context<Self>) {
        let wanted = std::mem::take(&mut self.pictures.borrow_mut().wanted);
        for path in wanted {
            if !self.pictures.borrow_mut().reading.insert(path.clone()) {
                continue;
            }
            cx.spawn(async move |this, cx| {
                let file = path.clone();
                let image = cx
                    .background_spawn(async move {
                        let _turn = crate::layout::DECODING.acquire().await;
                        crate::layout::read_picture(&file)
                    })
                    .await;
                let _ = this.update(cx, |e, cx| {
                    // One that could not be read stays asked for, so it is
                    // not read at every layout; one that was may be let go
                    // and wanted again.
                    if let Some(image) = image {
                        let mut store = e.pictures.borrow_mut();
                        store.reading.remove(&path);
                        store.drawn.insert(path, image);
                    }
                    cx.notify();
                });
            })
            .detach();
        }
        // Those iCloud has not brought yet are looked at twice a second,
        // off the frames, until each has come: then the note is laid out
        // with them.
        if !self.looking && !self.pictures.borrow().waiting.is_empty() {
            self.looking = true;
            cx.spawn(async move |this, cx| loop {
                cx.background_executor().timer(Duration::from_millis(500)).await;
                let left = this.update(cx, |e, cx| {
                    let mut store = e.pictures.borrow_mut();
                    let before = store.waiting.len();
                    store.waiting.retain(|p| !onyx_core::vault::at_hand(p));
                    let left = store.waiting.len();
                    drop(store);
                    if left != before {
                        cx.notify();
                    }
                    e.looking = left > 0;
                    left
                });
                if !left.is_ok_and(|left| left > 0) {
                    break;
                }
            })
            .detach();
        }
    }

    /// Lets the pictures go, as a note is closed or put by with its vault.
    /// Laid out again, it asks for them again.
    pub fn let_pictures_go(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut store = self.pictures.borrow_mut();
        for (_, image) in store.drawn.drain() {
            cx.drop_image(image, Some(window));
        }
        drop(store);
        self.cache.borrow_mut().inputs = None;
        for (_, frame) in self.embeds.drain() {
            frame.update(cx, |m, cx| m.let_go(window, cx));
        }
    }
}

impl Editor {
    /// A place, past the hidden marks it stands before.
    fn past_hidden(&self, p: Pos) -> Pos {
        let mut hidden = self.hidden_on(p.line);
        hidden.sort_by_key(|r| r.start);
        let col = hidden.iter().fold(p.col, |col, r| if r.start <= col && col < r.end { r.end } else { col });
        Pos { line: p.line, col }
    }

    /// What a press selects at `p`: the place, the word, the line.
    fn grain_range(&self, p: Pos, grain: Grain) -> (Pos, Pos) {
        // A press on a word's first letter maps to the end of what stands
        // before it, which may be a hidden mark. The word is what shows.
        let p = if grain == Grain::Word { self.past_hidden(p) } else { p };
        match grain {
            // Not inside a list's marker, which shows nothing to stand in.
            Grain::Char => {
                let p = self.past_marker(p);
                (p, p)
            }
            Grain::Word => {
                let w = self.doc.word_at(p);
                if w.start == w.end {
                    (p, self.doc.next_grapheme(p))
                } else {
                    (Pos::new(p.line, w.start), Pos::new(p.line, w.end))
                }
            }
            Grain::Line => match self.cell_of(p) {
                Some(cell) => self.cell_span(cell),
                None => (Pos::new(p.line, 0), if p.line + 1 < self.doc.line_count() { Pos::new(p.line + 1, 0) } else { self.doc.end() }),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{heading_change, link_href, link_words, list_change, one_edit, Making};
    use std::ops::Range;

    #[test]
    fn headings_and_lists_take_each_others_place() {
        let put = |text: &str, change: Option<(Range<usize>, String)>| match change {
            Some((cut, with)) => format!("{}{with}{}", &text[..cut.start], &text[cut.end..]),
            None => text.to_string(),
        };
        let heading = |text: &str, size| put(text, heading_change(text, size));
        let list = |text: &str, kind, off| put(text, list_change(text, 0, kind, off));
        assert_eq!(heading("Beds", 2), "## Beds");
        assert_eq!(heading("# Beds", 3), "### Beds");
        assert_eq!(heading("## Beds", 0), "Beds");
        assert_eq!(heading("- [x] Beds", 1), "# Beds");
        assert_eq!(heading("> Beds", 1), "> # Beds");
        assert_eq!(list("## Beds", Making::Tasks, false), "- [ ] Beds");
        assert_eq!(list("- [ ] Beds", Making::Tasks, true), "Beds");
        assert_eq!(list("  - Beds", Making::Numbers, false), "  1. Beds");
        assert_eq!(list("> 1. Beds", Making::Bullets, false), "> - Beds");
        assert_eq!(list("Beds", Making::Bullets, false), "- Beds");
    }

    #[test]
    fn a_link_is_written_so_markdown_reads_it_whole() {
        assert_eq!(link_href("https://example.com/a"), "https://example.com/a");
        assert_eq!(link_href("https://en.wikipedia.org/wiki/Rust_(language)"), "https://en.wikipedia.org/wiki/Rust_(language)");
        assert_eq!(link_href("notes/My Note.md"), "<notes/My Note.md>");
        assert_eq!(link_href("a)b"), "<a)b>");
        assert_eq!(link_words("see [1]"), "see \\[1\\]");
        let md = format!("[{}]({})", link_words("see [1]"), link_href("notes/My Note.md"));
        let a = crate::markdown::analyze(&md);
        assert!(a.spans.iter().any(|s| s.kind == crate::markdown::SpanKind::Link("notes/My Note.md".into()) && s.range == (0..md.len())), "{md}");
    }

    fn apply(mine: &str, theirs: &str) -> String {
        match one_edit(mine, theirs) {
            Some((range, with)) => format!("{}{}{}", &mine[..range.start], with, &mine[range.end..]),
            None => mine.to_string(),
        }
    }

    #[test]
    fn one_edit_turns_one_text_into_the_other() {
        for (a, b) in [("abc", "abc"), ("abc", "aXc"), ("", "new"), ("gone", ""), ("世界", "世间界"), ("é", "e\u{301}"), ("aaa", "aaaa"), ("line\nline\n", "line\n")] {
            assert_eq!(apply(a, b), b, "{a:?} to {b:?}");
        }
        assert_eq!(one_edit("same", "same"), None);
        // Only the stretch that differs, so a caret before or after it stays.
        assert_eq!(one_edit("hello world", "hello, world"), Some((5..5, ",".to_string())));
    }
}
