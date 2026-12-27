//! A file a note embeds, in a frame of its own, as Obsidian frames a PDF:
//! a bar along its top and the file under it, scrolling in the frame
//! while the note stands still. A PDF shows every page, one under the
//! next, as wide as the frame, its words selectable and copied as words;
//! the frame is as tall as its first page there, so one page shows whole.
//! A note, a document, code, a table of values: read as the file's tab
//! reads it (`preview::read`), drawn by an editor of its own as it reads,
//! the frame as tall as the words up to `WORDS_MOST`.
//!
//! A PDF's frame has a sidebar, as pdf.js's has, shut until its button
//! on the bar opens it: the pages small, drawn a few at a time as they
//! come into sight, the one showing marked and kept in sight; or the
//! PDF's outline, read when the sidebar first opens, its lines folded
//! as the file has them. A press on either goes there. ⌘ and the wheel,
//! or a pinch, zoom about the pointer; a right click gives Copy.
//!
//! Every file a note embeds, a picture as a PDF, has one bar, which
//! comes over its top as the pointer comes onto it and goes as it
//! leaves, fading both ways, so at rest the file stands alone. The bar
//! holds the file's icon and name, which a click renames in place, what
//! its kind has and a menu with Delete last; a right click
//! on it opens that menu, and a press on its empty part selects the
//! whole in the note. A picture's view is its bar alone: the note paints
//! the picture under it.
//!
//! A PDF is sized as a picture is: by its line's width, its own width
//! (100%) when none is asked, a drag of its edge (`editor/picture.rs`)
//! and its place across the page, with the same buttons for them. A
//! press in it selects its words and the whole of it in the note.
//!
//! The note's editor makes a frame for each line that embeds such a file
//! and lays it out over the line's row (`editor/pages.rs`), so it moves
//! with the note. A press in a frame stays in it and never moves the
//! note's caret. `docs/editor.md`, Pictures.
//!
//! A picture or a PDF opened in a tab of its own stands in the same
//! frame (`for_tab`): its bar coming over its top on the pointer as in a
//! note, with the zoom where a line has its place and width, and a picture drawn here at its zoom as a
//! PDF's one page. `docs/window.md`, Assets.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use cursors::{Cursor, Pointer as _};
use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::scroll::ScrollableElement as _;
use gpui_component::tooltip::ManagedTooltipExt as _;
use gpui_component::{h_flex, ActiveTheme as _, Icon, Sizable as _};
use onyx_core::preview::{self, PdfMark, PdfText};

use crate::editor::{Editor, EditorEvent, FrameMenu, Look, MenuAt, Mode};
use crate::i18n::t;
use crate::layout::Pictures;
use crate::widgets::{ground, hover_layer, swallow_click, tip, FOLD_ANIM, Glide, Lights as _};

actions!(embed, [Leave, Still, LineUp, LineDown, PageUpIn, PageDownIn, ToStart, ToEnd]);

/// The key context of a frame the keyboard is in.
pub(crate) const EMBED_CONTEXT: &str = "Embed";

/// Whether a finger and not a pointer works the frame: an iPhone, an iPad.
const TOUCH: bool = cfg!(target_os = "ios");
/// The words on a file's bar, and a digit's width at that size.
const NAME_SIZE: f32 = if TOUCH { 14. } else { 12.5 };
const PAGE_DIGIT: f32 = NAME_SIZE * 0.64;
/// The bar along a frame's top, and a picture's: a finger's size where a
/// finger presses it.
pub(crate) const HEAD_H: f32 = if TOUCH { 44. } else { 36. };
/// A bar's icon.
const BAR_ICON: f32 = if TOUCH { 17. } else { 14. };
/// The narrowest a PDF's frame goes.
pub(crate) const CONTROL_LEAST: f32 = 160.;
/// The narrowest a table of data stands: its name line holds the file's
/// name beside its bar's tools, and a table of two short columns spans it.
pub(crate) const SHEET_LEAST: f32 = 300.;
/// The corners of every piece a note shows whole, a picture and a frame
/// alike: the bar over its top follows them, inside a frame's border by
/// its width, and the ring around it stands out from them by its own.
pub(crate) const CONTROL_ROUND: f32 = 10.;
/// How long the bar takes to come and to go.
const BAR_FADE: std::time::Duration = std::time::Duration::from_millis(150);
/// The tallest and the shortest a document's words stand in a frame.
pub(crate) const WORDS_MOST: f32 = 560.;
pub(crate) const WORDS_LEAST: f32 = 72.;
/// The room around a document's words.
const WORDS_PAD_X: f32 = 18.;
const WORDS_PAD_Y: f32 = 12.;
/// Less under the words: a note's last block has room under it already.
const WORDS_FOOT: f32 = 2.;
/// Between one page and the next.
const GAP: f32 = 8.;
/// How many pages stay drawn around those showing.
const KEEP: usize = 10;
/// And no more pixels than this, the pages nearest those showing kept
/// first: ten pages at 4× zoom held a gigabyte, and as much on the GPU.
const KEEP_BYTES: usize = 96 << 20;
/// The widest a page is drawn, in pixels.
const WIDEST: f32 = 4096.;
/// The zooms the buttons step through, as points to pixels.
const ZOOMS: [f32; 15] = [0.25, 0.33, 0.5, 0.67, 0.75, 0.9, 1., 1.1, 1.25, 1.5, 1.75, 2., 2.5, 3., 4.];
const BUTTON: f32 = if TOUCH { 34. } else { 24. };
/// The sidebar's width, as wide as a third of the frame at most, and a
/// small page's in it.
const SIDE_W: f32 = 168.;
const THUMB_W: f32 = 108.;
/// Above each small page, and its number under it.
const THUMB_GAP: f32 = 12.;
const THUMB_LABEL: f32 = 18.;
/// How many small pages are drawn in one reading of the file, and how
/// many stay drawn around those showing.
const THUMB_BATCH: usize = 6;
const THUMB_KEEP: usize = 30;
/// The bar over the sidebar that turns it from pages to the outline.
const SIDE_HEAD: f32 = 32.;
/// A line of the outline.
const MARK_H: f32 = 26.;

/// What the sidebar lists.
#[derive(Clone, Copy, PartialEq)]
enum List {
    Pages,
    Outline,
}

/// A place in a PDF's words: a page, and the place between two of its
/// glyphs (`PdfText::place_at`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Spot {
    page: usize,
    at: usize,
}

enum Body {
    /// A picture: the bar alone, the note paints the picture under it.
    Picture,
    /// A PDF: its pages come from the note's store (`Pictures::pdfs`).
    Pdf,
    /// Still being read off the window's thread.
    Reading,
    /// Read as markdown, in an editor of its own.
    Words(Entity<Editor>),
    /// Nothing to show, and why.
    Not(SharedString),
}

/// What a card's bar knows of its card (`card.rs`): which card it is, by
/// its link and which of that link's, whether it leads to the web, and a
/// large card's place across the page.
pub(crate) struct CardBar {
    pub key: (String, usize),
    pub web: bool,
    pub across: Option<onyx_core::html::Across>,
}

/// A page drawn: how wide, in pixels, and its pixels.
struct Leaf {
    width: u32,
    image: Arc<RenderImage>,
}

pub(crate) struct Embed {
    /// Where the bar's More button was last drawn, so its menu drops from under it.
    more_box: Rc<Cell<Bounds<Pixels>>>,
    path: PathBuf,
    /// Which of the note's frames of this file it is, the first being 0.
    nth: usize,
    note: WeakEntity<Editor>,
    store: Rc<RefCell<Pictures>>,
    body: Body,
    focus: FocusHandle,
    /// The frame's size, which the note's layout gives it.
    pub(crate) size: (f32, f32),
    /// A PDF's scroller; a document scrolls in its editor's own.
    scroll: ScrollHandle,
    /// Points to pixels; none while the pages fit the frame's width.
    zoom: Option<f32>,
    leaves: HashMap<usize, Leaf>,
    /// A tab's picture, decoded and kept by the tab, not by gpui
    /// (`pictures.rs`): it goes with the tab, and a GIF plays a frame at a
    /// time. Made the first time the picture is drawn.
    kept: Option<Entity<crate::pictures::Kept>>,
    /// The page being drawn and how wide; one at a time.
    drawing: Option<(usize, u32)>,
    /// The pages that showed at the last draw, kept when the frame is
    /// scrolled out of view (`out_of_sight`).
    seen: std::ops::Range<usize>,
    /// A selection of a PDF's words, from where it began to where it is,
    /// and whether a press is making it.
    sel: Option<(Spot, Spot)>,
    selecting: bool,
    page_field: Option<Entity<InputState>>,
    /// The page the field says, which follows the scroll.
    shown_page: usize,
    /// A place to bring into view once the frame has its size: a page,
    /// and how far down it, in points.
    want: Option<(usize, f32)>,
    /// The width a document's words were last laid out at.
    measured: Option<f32>,
    /// A table of data (`preview::is_table`): shown as its table, with no
    /// frame round it, as wide as the table asks (`natural`, measured at
    /// the words' room, `room`), under a line of its name.
    sheet: bool,
    pub(crate) room: f32,
    measured_room: f32,
    pub(crate) natural: Option<f32>,
    /// The scale the pages were last drawn at: a change the zoom did not
    /// make (the sidebar, the frame's width) keeps the same place in view.
    last_k: Option<f32>,
    /// The sidebar: whether it is open, what it lists, when it last
    /// opened or shut (for its slide), and its scroller.
    side_open: bool,
    side_list: List,
    side: Glide,
    side_scroll: ScrollHandle,
    /// The small pages, drawn a few at a time, one reading at a time.
    thumbs: HashMap<usize, Leaf>,
    thumbing: bool,
    /// The page the sidebar last brought into its view.
    followed: usize,
    /// The outline's lines opened or folded here, by their place in it.
    folds: HashMap<usize, bool>,
    /// The file's name as a field, while it is being renamed.
    renaming: Option<Entity<InputState>>,
    /// Whether the pointer is on the frame, and on the bar, which takes
    /// the pointer from the frame under it; whether the bar is wanted and
    /// since when, for its fade.
    hovered: bool,
    head_hovered: bool,
    /// How far down the frame its bar stands, its top being out of sight.
    head_down: f32,
    bar: Glide,
    /// The bar of a large card: no file under it, the card is.
    pub(crate) card: Option<CardBar>,
    /// The file in a tab of its own (`shell/library.rs`): a picture drawn
    /// here at its zoom, its size in pixels from its header.
    tab: Option<Option<(u32, u32)>>,
    _subs: Vec<Subscription>,
}

/// What a tab's frame asks of the window: the file's menu, as the
/// sidebar's assets card has it, at a point; the picture in the viewer,
/// grown from where it stands.
pub(crate) enum TabAsk {
    Menu(Point<Pixels>),
    View(Bounds<Pixels>),
}

impl EventEmitter<TabAsk> for Embed {}

/// The ground around a tab's pages or picture.
const TAB_INSET: f32 = 16.;
const FRAME_INSET: f32 = 10.;

impl Embed {
    pub(crate) fn new(path: PathBuf, nth: usize, note: WeakEntity<Editor>, store: Rc<RefCell<Pictures>>, look: Look, cx: &mut Context<Self>) -> Self {
        let body = if onyx_core::vault::is_pdf(&path) {
            Body::Pdf
        } else if crate::layout::is_framed(&path) {
            Body::Reading
        } else {
            Body::Picture
        };
        let mut me = Self { more_box: Rc::default(), path, nth, note, store, body, focus: cx.focus_handle(), size: (0., 0.), scroll: ScrollHandle::new(), zoom: None, leaves: HashMap::new(), kept: None, drawing: None, seen: 0..0, sel: None, selecting: false, page_field: None, shown_page: usize::MAX, want: None, measured: None, sheet: false, room: 0., measured_room: 0., natural: None, last_k: None, side_open: false, side_list: List::Pages, side: Glide::rest(0., FOLD_ANIM), side_scroll: ScrollHandle::new(), thumbs: HashMap::new(), thumbing: false, followed: usize::MAX, folds: HashMap::new(), renaming: None, hovered: false, head_hovered: false, head_down: 0., bar: Glide::rest(0., BAR_FADE).soft(), card: None, tab: None, _subs: Vec::new() };
        // Its pages leave the GPU with it, as `let_go` lets them go.
        cx.on_release(|me: &mut Self, cx| {
            let images: Vec<_> = me.leaves.drain().chain(me.thumbs.drain()).map(|(_, leaf)| leaf.image).collect();
            if !images.is_empty() {
                cx.defer(move |cx| images.into_iter().for_each(|image| cx.drop_image(image, None)));
            }
        })
        .detach();
        me.sheet = matches!(me.body, Body::Reading) && onyx_core::preview::is_table(&me.path);
        if matches!(me.body, Body::Reading) {
            me.read_words(look, cx);
        }
        me
    }

    /// A file in a tab of its own: a PDF, whose page sizes the store has,
    /// or a picture, with its size in pixels. Its words are read for a
    /// selection, as a note's PDFs are for the find.
    pub(crate) fn for_tab(path: PathBuf, picture: Option<(u32, u32)>, note: WeakEntity<Editor>, store: Rc<RefCell<Pictures>>, look: Look, cx: &mut Context<Self>) -> Self {
        let mut me = Self::new(path, 0, note, store, look, cx);
        me.tab = Some(picture);
        me
    }

    /// A PDF's text read off the window's thread, once, as the pointer
    /// first comes over its pages or the find first looks: a glyph and its
    /// place each, it held 500 MB for a manual of 4,000 pages, read for
    /// every PDF a note showed whether its words were looked at or not.
    fn read_text(&mut self, then: Option<fn(&mut Self, &mut Context<Self>)>, cx: &mut Context<Self>) {
        {
            let mut store = self.store.borrow_mut();
            let Some(f) = store.pdfs.get_mut(&self.path).filter(|f| !f.text_asked) else { return };
            f.text_asked = true;
        }
        let (path, store) = (self.path.clone(), self.store.clone());
        let job = cx.background_spawn({
            let path = path.clone();
            async move { preview::pdf_text(&path).ok() }
        });
        cx.spawn(async move |this, cx| {
            let text = job.await;
            if let (Some(text), Some(f)) = (text, store.borrow_mut().pdfs.get_mut(&path)) {
                f.text = Some(Arc::new(text));
                f.text_whole = true;
            }
            let _ = this.update(cx, |me, cx| {
                if let Some(then) = then {
                    then(me, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The text of the page at `page` and those beside it, read as the
    /// pointer comes over them, for a selection there: the rest of a long
    /// PDF stays unread until the find or Select All asks for it.
    fn read_text_near(&mut self, page: usize, cx: &mut Context<Self>) {
        let wanted: Vec<usize> = {
            let mut store = self.store.borrow_mut();
            let Some(f) = store.pdfs.get_mut(&self.path).filter(|f| !f.text_whole && !f.text_asked) else { return };
            let n = f.sizes.len();
            let wanted: Vec<usize> = (page.saturating_sub(1)..(page + 2).min(n)).filter(|p| !f.text_pages.contains(p)).collect();
            f.text_pages.extend(wanted.iter().copied());
            wanted
        };
        if wanted.is_empty() {
            return;
        }
        let (path, store) = (self.path.clone(), self.store.clone());
        let job = cx.background_spawn({
            let path = path.clone();
            async move { preview::pdf_text_pages(&path, &wanted).unwrap_or_default() }
        });
        cx.spawn(async move |this, cx| {
            let read = job.await;
            if let Some(f) = store.borrow_mut().pdfs.get_mut(&path).filter(|f| !f.text_whole) {
                let mut pages: Vec<preview::PdfText> = f.text.as_deref().cloned().unwrap_or_else(|| vec![preview::PdfText::default(); f.sizes.len()]);
                for (n, text) in read {
                    if let Some(at) = pages.get_mut(n) {
                        *at = text;
                    }
                }
                f.text = Some(Arc::new(pages));
            }
            let _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();
    }

    /// The page under a point of the window, by the pages' places alone.
    fn page_at(&self, at: Point<Pixels>) -> Option<usize> {
        let sizes = self.sizes();
        let k = self.scale(&sizes);
        let (places, _, _) = self.places(&sizes, k);
        let origin = self.scroll.bounds().origin + self.scroll.offset();
        let y = f32::from(at.y - origin.y);
        Some(places.partition_point(|p| p.1 + p.3 + GAP <= y).min(places.len().checked_sub(1)?))
    }

    /// The file it shows, which a rename moves.
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    /// A tab's picture's size in pixels, from its header.
    pub(crate) fn picture_size(&self) -> Option<(u32, u32)> {
        self.tab.flatten()
    }

    /// A tab's file renamed or moved: what the store holds of it follows.
    pub(crate) fn moved_to(&mut self, to: PathBuf, cx: &mut Context<Self>) {
        let mut store = self.store.borrow_mut();
        if let Some(f) = store.pdfs.remove(&self.path) {
            store.pdfs.insert(to.clone(), f);
        }
        drop(store);
        self.path = to;
        cx.notify();
    }

    /// ⌘+ and ⌘- in a tab, a step through the zooms; ⌘0, back to as
    /// much as the room holds, 100% at most.
    pub(crate) fn zoom_step(&mut self, step: Option<bool>, cx: &mut Context<Self>) {
        match step {
            Some(up) => self.step_zoom(up, cx),
            None => self.set_zoom(None, None, cx),
        }
    }

    /// The room around a tab's pages; none in a note's frame.
    fn inset(&self) -> f32 {
        // Under a finger a frame's pages keep clear of its scroll bar.
        if self.tab.is_some() { TAB_INSET } else if TOUCH && matches!(self.body, Body::Pdf) { FRAME_INSET } else { 0. }
    }

    /// The room over a tab's first page: the bar's height and the room
    /// around, so the bar comes over the ground and never the file.
    fn inset_top(&self) -> f32 {
        if self.tab.is_some() { HEAD_H + TAB_INSET } else { self.inset() }
    }

    /// The bar over a large card: a picture's bar, whose card is
    /// drawn under it.
    pub(crate) fn card_bar(path: PathBuf, card: CardBar, note: WeakEntity<Editor>, store: Rc<RefCell<Pictures>>, look: Look, cx: &mut Context<Self>) -> Self {
        let mut me = Self::new(PathBuf::new(), 0, note, store, look, cx);
        me.path = path;
        me.card = Some(card);
        me
    }

    /// A document read off the window's thread, then given to an editor
    /// that shows it as it reads, its links followed from where it is.
    fn read_words(&mut self, look: Look, cx: &mut Context<Self>) {
        let path = self.path.clone();
        let vault = self.store.borrow().vault.clone();
        let read = cx.background_spawn({
            let path = path.clone();
            async move { preview::read(&path) }
        });
        cx.spawn(async move |this, cx| {
            let read = read.await;
            let _ = this.update(cx, |me, cx| {
                me.body = match read {
                    preview::Preview::Markdown { text, cut } => {
                        let text = if cut { format!("{text}\n\n*{}*\n", t("Only the start of the file is shown.")) } else { text };
                        let editor = cx.new(Editor::new);
                        let sheet = me.sheet;
                        editor.update(cx, |e, cx| {
                            e.set_framed(cx);
                            if sheet {
                                e.set_sheet(cx);
                            }
                            e.set_look(look, cx);
                            e.set_mode(Mode::Reading, cx);
                            e.set_place(path.clone(), vault, cx);
                            e.set_text(&text, cx);
                        });
                        let from = path.clone();
                        me._subs.push(cx.subscribe(&editor, move |me, editor, ev: &EditorEvent, cx| me.pass_on(ev, &from, &editor, cx)));
                        Body::Words(editor)
                    }
                    preview::Preview::None(why) => Body::Not(t(&why).to_string().into()),
                    _ => Body::Not(t("Onyx cannot show this kind of file.").to_string().into()),
                };
                cx.notify();
            });
        })
        .detach();
    }

    /// What the document's editor asks of the window, asked by the note's
    /// editor: a link by its path from the document, not from the note;
    /// the words' own menu as a frame's, on the document's selection.
    fn pass_on(&mut self, ev: &EditorEvent, from: &Path, editor: &Entity<Editor>, cx: &mut Context<Self>) {
        let ev = match ev {
            EditorEvent::OpenLink(url) if !url.contains("://") && !url.starts_with("mailto:") => {
                let vault = self.store.borrow().vault.clone();
                match onyx_core::vault::find_file(vault.as_deref(), from, url) {
                    Some(found) => EditorEvent::OpenLink(found.to_string_lossy().to_string()),
                    None => return,
                }
            }
            EditorEvent::Menu(at, what) if what.link.is_none() && what.file.is_none() => {
                let e = editor.read(cx);
                EditorEvent::Menu(*at, MenuAt { frame: Some(FrameMenu { focus: e.focus_handle(cx), selection: e.has_selection() }), ..Default::default() })
            }
            EditorEvent::OpenLink(url) => EditorEvent::OpenLink(url.clone()),
            EditorEvent::OpenNote(name) => EditorEvent::OpenNote(name.clone()),
            EditorEvent::Menu(at, menu) => EditorEvent::Menu(*at, menu.clone()),
            _ => return,
        };
        if let Some(note) = self.note.upgrade() {
            cx.defer(move |cx| note.update(cx, |_, cx| cx.emit(ev)));
        }
    }

    pub(crate) fn set_look(&mut self, look: Look, cx: &mut Context<Self>) {
        if let Body::Words(editor) = &self.body {
            editor.update(cx, |e, cx| e.set_look(look, cx));
            self.measured = None;
        }
    }

    /// How tall a document's words stand at the frame's width, laid out
    /// again only when the width changed: what the frame's height goes by.
    /// None for a PDF, whose first page gives it, and while still read.
    pub(crate) fn measure(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<f32> {
        match &self.body {
            // A table of data is laid out at the room first, which says how
            // wide it asks to be, then at its own width where that is less
            // (a width asked for); at its natural width the two agree.
            Body::Words(editor) if self.sheet => {
                let (room, w) = (self.room.max(40.), self.size.0.max(40.));
                if self.measured != Some(w) || self.natural.is_none_or(|_| self.room != self.measured_room) {
                    editor.update(cx, |e, cx| e.relayout(room, window, cx));
                    let natural = editor.read(cx).widest_table().unwrap_or(room).min(room).ceil();
                    if (natural - w).abs() > 0.5 {
                        editor.update(cx, |e, cx| e.relayout(w, window, cx));
                    }
                    self.natural = Some(natural);
                    self.measured = Some(w);
                    self.measured_room = self.room;
                }
                Some(editor.read(cx).content_height() + HEAD_H)
            }
            Body::Words(editor) => {
                let w = (self.size.0 - 2. - WORDS_PAD_X * 2.).max(40.);
                if self.measured != Some(w) {
                    editor.update(cx, |e, cx| e.relayout(w, window, cx));
                    self.measured = Some(w);
                }
                Some(editor.read(cx).content_height() + WORDS_PAD_Y + WORDS_FOOT)
            }
            Body::Not(_) => Some(WORDS_LEAST),
            _ => None,
        }
    }

    /// The frame scrolled out of the note's view: it keeps the pages it
    /// showed, so it comes back as it went, and lets the rest go, and its
    /// sidebar's small pages. Kept whole, a long PDF scrolled past held a
    /// dozen pages until the note closed.
    pub(crate) fn out_of_sight(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let seen = self.seen.clone();
        let far: Vec<usize> = self.leaves.keys().copied().filter(|p| !seen.contains(p)).collect();
        for page in far {
            if let Some(leaf) = self.leaves.remove(&page) {
                cx.drop_image(leaf.image, Some(window));
            }
        }
        for (_, leaf) in self.thumbs.drain() {
            cx.drop_image(leaf.image, Some(window));
        }
    }

    /// The pages' pixels let go, as the frame goes.
    pub(crate) fn let_go(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for (_, leaf) in self.leaves.drain().chain(self.thumbs.drain()) {
            cx.drop_image(leaf.image, Some(window));
        }
        if let Body::Words(editor) = &self.body {
            editor.update(cx, |e, cx| e.let_pictures_go(window, cx));
        }
    }

    /// The bar wanted or not, the pointer near the piece or not (`near`,
    /// from the note, which hears the pointer on a picture), and how far
    /// it shows at this draw, 0 to 1.
    pub(crate) fn settle_bar(&mut self, near: bool, window: &mut Window) -> f32 {
        // Under a finger the bar goes by what is selected (`near`), and a
        // tab's file, which nothing selects, keeps its bar.
        let touch = cfg!(target_os = "ios");
        let on = near || self.renaming.is_some() || if touch { self.tab.is_some() } else { self.hovered || self.head_hovered };
        // Turned back midway it goes back from where it was.
        self.bar.head(if on { 1. } else { 0. });
        if !self.bar.done() {
            window.request_animation_frame();
        }
        self.bar.now()
    }

    /// How wide the frame stands: the row's width, which the line says.
    pub(crate) fn frame_w(&self) -> f32 {
        self.size.0
    }

    /// The room the pages or the words have: the frame's less its edge
    /// and the sidebar as far as it is out.
    fn body_size(&self) -> (f32, f32) {
        ((self.frame_w() - 2. - self.side_w()).max(10.), (self.size.1 - 2.).max(10.))
    }

    /// How wide the sidebar stands open: `SIDE_W`, or a third of a narrow frame.
    fn side_full(&self) -> f32 {
        SIDE_W.min((self.size.0 / 3.).round())
    }

    /// A small page's width in the sidebar, less in a narrow one.
    fn thumb_w(&self) -> f32 {
        THUMB_W.min(self.side_full() - 28.).max(24.)
    }

    /// How wide the sidebar stands at this draw, as it slides.
    fn side_w(&self) -> f32 {
        let full = self.side_full();
        (full * self.side.now()).round()
    }

    fn sliding(&self) -> bool {
        !self.side.done()
    }

    fn toggle_side(&mut self, cx: &mut Context<Self>) {
        self.side_open = !self.side_open;
        self.side.head(if self.side_open { 1. } else { 0. });
        self.followed = usize::MAX;
        if self.side_open {
            self.ask_outline(cx);
        }
        cx.notify();
    }

    /// The PDF's outline read once for the note, off the window's thread;
    /// for one with none, the contents its type gives (`pdf_contents`),
    /// from its text, read here when the find has not read it yet.
    fn ask_outline(&mut self, cx: &mut Context<Self>) {
        let text = {
            let mut store = self.store.borrow_mut();
            let Some(f) = store.pdfs.get_mut(&self.path).filter(|f| !f.outline_asked) else { return };
            f.outline_asked = true;
            f.text.clone().filter(|_| f.text_whole)
        };
        let (path, store) = (self.path.clone(), self.store.clone());
        let job = cx.background_spawn({
            let path = path.clone();
            async move {
                let marks = preview::pdf_outline(&path).unwrap_or_default();
                if !marks.is_empty() {
                    return (marks, None);
                }
                let read = if text.is_some() { None } else { preview::pdf_text(&path).ok().map(Arc::new) };
                let marks = text.as_ref().or(read.as_ref()).map(|pages| preview::pdf_contents(pages)).unwrap_or_default();
                (marks, read)
            }
        });
        cx.spawn(async move |this, cx| {
            let (marks, read) = job.await;
            if let Some(f) = store.borrow_mut().pdfs.get_mut(&path) {
                f.outline = Some(Arc::new(marks));
                if let Some(read) = read.filter(|_| !f.text_whole) {
                    f.text = Some(read);
                    f.text_asked = true;
                    f.text_whole = true;
                }
            }
            let _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();
    }

    fn outline(&self) -> Option<Arc<Vec<PdfMark>>> {
        self.store.borrow().pdfs.get(&self.path).and_then(|f| f.outline.clone())
    }

    /// A PDF's pages in points; a tab's picture is one page of its pixels.
    fn sizes(&self) -> Vec<(f32, f32)> {
        if let (Body::Picture, Some(picture)) = (&self.body, self.tab) {
            return picture.map(|(w, h)| vec![(w as f32, h as f32)]).unwrap_or_default();
        }
        self.store.borrow().pdfs.get(&self.path).map(|f| f.sizes.clone()).unwrap_or_default()
    }

    fn text(&self) -> Option<Arc<Vec<PdfText>>> {
        self.store.borrow().pdfs.get(&self.path).and_then(|f| f.text.clone())
    }

    /// Points to pixels, as the zoom is or as the widest page fits.
    fn scale(&self, sizes: &[(f32, f32)]) -> f32 {
        let widest = sizes.iter().map(|s| s.0).fold(1., f32::max);
        // In a tab, as a viewer shows a file: never past its own size.
        let fit = (self.body_size().0 - self.inset() * 2.) / widest;
        self.zoom.unwrap_or(if self.tab.is_some() { fit.min(1.) } else { fit }).max(0.05)
    }

    /// Where each page stands in what scrolls, at `k`: its left, top,
    /// width and height; and how wide and tall the whole is.
    fn places(&self, sizes: &[(f32, f32)], k: f32) -> (Vec<(f32, f32, f32, f32)>, f32, f32) {
        let (bw, _) = self.body_size();
        let pad = self.inset();
        let widest = sizes.iter().map(|s| s.0).fold(1., f32::max);
        let cw = (widest * k + pad * 2.).max(bw).round();
        let mut y = self.inset_top();
        let mut out = Vec::with_capacity(sizes.len());
        for (w, h) in sizes {
            let (pw, ph) = ((w * k).round(), (h * k).round());
            out.push((((cw - pw) / 2.).round(), y, pw, ph));
            y += ph + GAP;
        }
        (out, cw, (y - GAP + pad).max(0.))
    }

    /// The pages any of whose height shows, from the scroll.
    fn showing(&self, places: &[(f32, f32, f32, f32)]) -> std::ops::Range<usize> {
        let (_, bh) = self.body_size();
        let top = -f32::from(self.scroll.offset().y);
        let first = places.partition_point(|p| p.1 + p.3 < top);
        let last = places.partition_point(|p| p.1 < top + bh);
        first..last.max(first + 1).min(places.len())
    }

    /// The zoom set, the place under `at` (a point of the window), or at
    /// the middle of the frame, kept there.
    fn set_zoom(&mut self, zoom: Option<f32>, at: Option<Point<Pixels>>, cx: &mut Context<Self>) {
        let sizes = self.sizes();
        if sizes.is_empty() {
            return;
        }
        let was = self.scale(&sizes);
        self.zoom = zoom;
        let now = self.scale(&sizes);
        let (bw, bh) = self.body_size();
        let (ax, ay) = at.map_or((bw / 2., bh / 2.), |at| {
            let o = self.scroll.bounds().origin;
            (f32::from(at.x - o.x).clamp(0., bw), f32::from(at.y - o.y).clamp(0., bh))
        });
        let o = self.scroll.offset();
        let (cx0, cy0) = (-f32::from(o.x) + ax, -f32::from(o.y) + ay);
        let r = now / was;
        let (_, cw, ch) = self.places(&sizes, now);
        let x = (cx0 * r - ax).clamp(0., (cw - bw).max(0.));
        // The room over the first page does not grow with the zoom.
        let top = self.inset_top();
        let y = (top + (cy0 - top) * r - ay).clamp(0., (ch - bh).max(0.));
        self.scroll.set_offset(point(px(-x), px(-y)));
        self.last_k = Some(now);
        cx.notify();
    }

    /// The zoom times `by`, about a point of the window: ⌘ and the wheel,
    /// or a pinch.
    fn zoom_by(&mut self, by: f32, at: Point<Pixels>, cx: &mut Context<Self>) {
        let sizes = self.sizes();
        if sizes.is_empty() || !by.is_finite() {
            return;
        }
        let now = self.scale(&sizes);
        let to = (now * by).clamp(ZOOMS[0], ZOOMS[ZOOMS.len() - 1]);
        if (to - now).abs() > 1e-4 {
            self.set_zoom(Some(to), Some(at), cx);
        }
    }

    /// What ⌘ and the wheel over its pages does, for the window's router.
    fn zoomer(&self, cx: &Context<Self>) -> crate::scroll::Wheel {
        let this = cx.weak_entity();
        std::rc::Rc::new(move |ev: &ScrollEvent, _: &mut Window, cx: &mut App| {
            let dy = f32::from(ev.delta.pixel_delta(px(20.)).y);
            let _ = this.update(cx, |me, cx| me.zoom_by((dy * 0.005).exp(), ev.position, cx));
        })
    }

    fn pinch(&mut self, ev: &PinchEvent, _: &mut Window, cx: &mut Context<Self>) {
        cx.stop_propagation();
        self.zoom_by(1. + ev.delta, ev.position, cx);
    }

    fn step_zoom(&mut self, up: bool, cx: &mut Context<Self>) {
        let sizes = self.sizes();
        if sizes.is_empty() {
            return;
        }
        let now = self.scale(&sizes);
        let next = if up { ZOOMS.iter().find(|z| **z > now * 1.01) } else { ZOOMS.iter().rev().find(|z| **z < now * 0.99) };
        if let Some(z) = next {
            self.set_zoom(Some(*z), None, cx);
        }
    }

    /// The PDF scrolled to a place on a page, a little under the frame's
    /// top: the find's place.
    pub(crate) fn show(&mut self, page: usize, down: f32, cx: &mut Context<Self>) {
        self.want = Some((page, down));
        cx.notify();
    }

    /// The PDF scrolled to `down` points down a page; a place the find
    /// found stands a little under the frame's top.
    fn go_to(&mut self, page: usize, down: f32, found: bool) {
        let sizes = self.sizes();
        if sizes.is_empty() || self.size.1 <= 0. {
            return;
        }
        let k = self.scale(&sizes);
        let (places, _, ch) = self.places(&sizes, k);
        let Some(p) = places.get(page.min(places.len() - 1)) else { return };
        let (_, bh) = self.body_size();
        // A place found stands a little under the frame's top, which is
        // in sight even when the frame is taller than the window.
        let lead = if found && down > 0. { (bh / 4.).min(96.) } else { 0. };
        let y = (p.1 + down * k - lead - self.inset_top()).clamp(0., (ch - bh).max(0.));
        self.scroll.set_offset(point(self.scroll.offset().x, px(-y)));
    }

    /// Pages that show, or nearly, drawn at the window's pixels, one at a
    /// time, those showing first; pages far from them let go.
    fn draw_pages(&mut self, places: &[(f32, f32, f32, f32)], showing: std::ops::Range<usize>, scale: f32, window: &mut Window, cx: &mut Context<Self>) {
        let near = showing.start.saturating_sub(1)..(showing.end + 1).min(places.len());
        self.seen = showing.clone();
        let (lo, hi) = (showing.start.saturating_sub(KEEP / 2), showing.end + KEEP / 2);
        // The nearest first; past the count or the bytes they go, but
        // those showing and their neighbors.
        let from = |p: usize| if p < showing.start { showing.start - p } else { p.saturating_sub(showing.end.saturating_sub(1)) };
        let mut kept: Vec<usize> = self.leaves.keys().copied().collect();
        kept.sort_by_key(|&p| from(p));
        let mut bytes = 0;
        for page in kept {
            let leaf = &self.leaves[&page];
            if leaf.width != u32::MAX && leaf.image.frame_count() > 0 {
                let s = leaf.image.size(0);
                bytes += (s.width.0.max(0) as usize) * (s.height.0.max(0) as usize) * 4;
            }
            let needed = showing.contains(&page) || near.contains(&page);
            if !needed && (page < lo || page >= hi || bytes > KEEP_BYTES) {
                if let Some(leaf) = self.leaves.remove(&page) {
                    cx.drop_image(leaf.image, Some(window));
                }
            }
        }
        if self.drawing.is_some() {
            return;
        }
        let wanted = |page: usize| ((places[page].2 * scale).min(WIDEST).round()) as u32;
        let next = showing.clone().chain(near).find(|&p| self.leaves.get(&p).is_none_or(|l| (l.width as f32) < wanted(p) as f32 * 0.87));
        let Some(page) = next else { return };
        let width = wanted(page).max(16);
        self.drawing = Some((page, width));
        let path = self.path.clone();
        let job = cx.background_spawn(async move { preview::pdf_page(&path, page, width).ok().and_then(|(w, h, rgba)| crate::layout::bgra(w, h, rgba)) });
        cx.spawn_in(window, async move |this, cx| {
            let image = job.await;
            let _ = this.update_in(cx, |me, window, cx| {
                me.drawing = None;
                // A page that cannot be drawn is not asked for again.
                let leaf = match image {
                    Some(image) => Leaf { width, image },
                    None => Leaf { width: u32::MAX, image: Arc::new(RenderImage::new(Vec::new())) },
                };
                if let Some(old) = me.leaves.insert(page, leaf) {
                    cx.drop_image(old.image, Some(window));
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Where each small page stands in the sidebar: its left, top, width
    /// and height; and how tall the list is.
    fn thumb_places(&self, sizes: &[(f32, f32)]) -> (Vec<(f32, f32, f32, f32)>, f32) {
        let side = self.side_full();
        let widest = sizes.iter().map(|s| s.0).fold(1., f32::max);
        let k = self.thumb_w() / widest;
        let mut y = THUMB_GAP;
        let mut out = Vec::with_capacity(sizes.len());
        for (w, h) in sizes {
            let (pw, ph) = ((w * k).round().max(4.), (h * k).round().max(4.));
            out.push((((side - pw) / 2.).round(), y, pw, ph));
            y += ph + THUMB_LABEL + THUMB_GAP;
        }
        (out, y)
    }

    /// The small pages in the sidebar's view, drawn a batch at a time in
    /// one reading of the file; those far from the view let go.
    fn draw_thumbs(&mut self, showing: std::ops::Range<usize>, count: usize, window: &mut Window, cx: &mut Context<Self>) {
        let (lo, hi) = (showing.start.saturating_sub(THUMB_KEEP / 2), showing.end + THUMB_KEEP / 2);
        let far: Vec<usize> = self.thumbs.keys().copied().filter(|p| *p < lo || *p >= hi).collect();
        for page in far {
            if let Some(leaf) = self.thumbs.remove(&page) {
                cx.drop_image(leaf.image, Some(window));
            }
        }
        if self.thumbing {
            return;
        }
        let near = showing.end..(showing.end + 2).min(count);
        let batch: Vec<usize> = showing.chain(near).filter(|p| !self.thumbs.contains_key(p)).take(THUMB_BATCH).collect();
        if batch.is_empty() {
            return;
        }
        self.thumbing = true;
        let width = (self.thumb_w() * window.scale_factor()).round() as u32;
        let path = self.path.clone();
        let pages = batch.clone();
        let job = cx.background_spawn(async move { preview::pdf_pages(&path, &pages, width).into_iter().map(|d| d.and_then(|(w, h, rgba)| crate::layout::bgra(w, h, rgba))).collect::<Vec<_>>() });
        cx.spawn_in(window, async move |this, cx| {
            let drawn = job.await;
            let _ = this.update_in(cx, |me, window, cx| {
                me.thumbing = false;
                for (page, image) in batch.into_iter().zip(drawn) {
                    // A page that cannot be drawn is not asked for again.
                    let leaf = match image {
                        Some(image) => Leaf { width, image },
                        None => Leaf { width: u32::MAX, image: Arc::new(RenderImage::new(Vec::new())) },
                    };
                    if let Some(old) = me.thumbs.insert(page, leaf) {
                        cx.drop_image(old.image, Some(window));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The sidebar: its switch between pages and the outline when the
    /// PDF has one, and the list; `page` is the one the bar says.
    fn render_side(&mut self, sizes: &[(f32, f32)], page: usize, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let side = self.side_full();
        let outline = self.outline().filter(|o| !o.is_empty());
        if outline.is_none() {
            self.side_list = List::Pages;
        }
        let (_, bh) = self.body_size();
        // It stands under the bar, as pdf.js's stands under its tools: the
        // bar comes over the frame's top, and would cover the switch.
        let head = HEAD_H + self.head_down + if outline.is_some() { SIDE_HEAD } else { 0. };
        let view_h = (bh - head).max(10.);
        let top = -f32::from(self.side_scroll.offset().y);
        let scroll = self.side_scroll.clone();
        if let Some(router) = self.router(cx) {
            router.name(&scroll);
        }
        let list = match (self.side_list, &outline) {
            (List::Outline, Some(marks)) => self.render_outline(marks.clone(), top, view_h, cx),
            _ => {
                let (places, tall) = self.thumb_places(sizes);
                // The page the bar says kept in the list's view as it changes.
                if self.followed != page && !self.sliding() {
                    self.followed = page;
                    if let Some(p) = places.get(page) {
                        let (a, b) = (p.1 - THUMB_GAP, p.1 + p.3 + THUMB_LABEL + THUMB_GAP);
                        let to = if a < top { Some(a) } else if b > top + view_h { Some(b - view_h) } else { None };
                        if let Some(to) = to {
                            self.side_scroll.set_offset(point(px(0.), px(-to.clamp(0., (tall - view_h).max(0.)))));
                        }
                    }
                }
                let top = -f32::from(self.side_scroll.offset().y);
                let first = places.partition_point(|p| p.1 + p.3 + THUMB_LABEL < top);
                let last = places.partition_point(|p| p.1 < top + view_h).max(first + 1).min(places.len());
                self.draw_thumbs(first..last, places.len(), window, cx);
                let mut column = div().relative().w(px(side)).h(px(tall));
                for i in first.saturating_sub(1)..(last + 1).min(places.len()) {
                    let p = places[i];
                    let on = i == page;
                    let image = self.thumbs.get(&i).filter(|l| l.width != u32::MAX).map(|l| l.image.clone());
                    let ring = if on { theme.primary } else { theme.border };
                    column = column.child(
                        div()
                            .id(("embed-thumb", i))
                            .absolute()
                            .left(px(0.))
                            .top(px(p.1 - THUMB_GAP / 2.))
                            .w(px(side))
                            .h(px(p.3 + THUMB_LABEL + THUMB_GAP))
                            .cursor_pointer()
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(move |me, _, window, cx| {
                                swallow_click(window, cx);
                                window.focus(&me.focus, cx);
                                me.go_to(i, 0., false);
                                cx.notify();
                            }))
                            .child(
                                div()
                                    .absolute()
                                    .left(px(p.0 - 1.))
                                    .top(px(THUMB_GAP / 2. - 1.))
                                    .w(px(p.2 + 2.))
                                    .h(px(p.3 + 2.))
                                    .rounded(px(3.))
                                    .border(px(if on { 2. } else { 1. }))
                                    .border_color(ring)
                                    .bg(gpui::white())
                                    .overflow_hidden()
                                    .when_some(image, |d, image| d.child(img(image).size_full())),
                            )
                            .child(
                                div()
                                    .absolute()
                                    .left(px(0.))
                                    .top(px(THUMB_GAP / 2. + p.3 + 3.))
                                    .w(px(side))
                                    .flex()
                                    .justify_center()
                                    .text_size(px(11.))
                                    .text_color(if on { theme.foreground } else { theme.muted_foreground })
                                    .child((i + 1).to_string()),
                            ),
                    );
                }
                column.into_any_element()
            }
        };
        let switch = outline.as_ref().map(|_| {
            let chosen = self.side_list;
            let pick = |id: &'static str, icon: &'static str, label: &'static str, list: List, cx: &mut Context<Self>| {
                self.button(id, icon, label, cx, move |me, _, _, cx| {
                    if me.side_list != list {
                        me.side_list = list;
                        me.followed = usize::MAX;
                        me.side_scroll.set_offset(point(px(0.), px(0.)));
                        cx.notify();
                    }
                })
                .when(chosen == list, |d| d.bg(theme.muted))
            };
            h_flex()
                .h(px(SIDE_HEAD))
                .flex_shrink_0()
                .px(px(8.))
                .gap(px(2.))
                .items_center()
                .child(pick("embed-side-pages", "icons/layout-dashboard.svg", t("Thumbnails"), List::Pages, cx))
                .child(pick("embed-side-outline", "icons/list-bullets.svg", t("Outline"), List::Outline, cx))
        });
        div()
            .w(px(self.side_w()))
            .h_full()
            .flex_shrink_0()
            .overflow_hidden()
            .border_r_1()
            .border_color(theme.border)
            .bg(theme.background)
            .on_mouse_down(MouseButton::Left, cx.listener(|me, _, window, cx| window.focus(&me.focus, cx)))
            .child(
                div()
                    .w(px(side))
                    .h_full()
                    .pt(px(HEAD_H + self.head_down))
                    .flex()
                    .flex_col()
                    .children(switch)
                    .child(div().relative().flex_1().min_h_0().child(div().id("embed-side").size_full().overflow_y_scroll().track_scroll(&scroll).child(list)).vertical_scrollbar(&scroll)),
            )
            .into_any_element()
    }

    /// The outline's lines in view, a line folded hiding those under it.
    fn render_outline(&mut self, marks: Arc<Vec<PdfMark>>, top: f32, view_h: f32, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let side = self.side_full();
        // A line alone at the top (the document's title) stands open,
        // whatever the file says, or the outline would be one line.
        let lone = marks.iter().filter(|m| m.depth == 0).count() == 1;
        let open_of = |i: usize, m: &PdfMark| self.folds.get(&i).copied().unwrap_or(m.open || (lone && m.depth == 0));
        let mut shown: Vec<usize> = Vec::new();
        let mut hide_below: Option<usize> = None;
        for (i, m) in marks.iter().enumerate() {
            if hide_below.is_some_and(|d| m.depth > d) {
                continue;
            }
            hide_below = None;
            shown.push(i);
            if m.kids && !open_of(i, m) {
                hide_below = Some(m.depth);
            }
        }
        let first = ((top / MARK_H).floor().max(0.) as usize).saturating_sub(2);
        let last = (((top + view_h) / MARK_H).ceil() as usize + 2).min(shown.len());
        let mut column = div().relative().w(px(side)).h(px(shown.len() as f32 * MARK_H + 8.));
        for (row, &i) in shown.iter().enumerate().take(last).skip(first) {
            let m = &marks[i];
            let open = open_of(i, m);
            let to = m.page.map(|p| (p, m.down.unwrap_or(0.)));
            let hover = theme.muted;
            let chevron = div()
                .id(("embed-fold", i))
                .size(px(16.))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(4.))
                .when(m.kids, |d| {
                    d.cursor_pointer()
                        .lights(format!("embed-fold-{}-{i}", cx.entity_id()), hover)
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(move |me, _, window, cx| {
                            swallow_click(window, cx);
                            me.folds.insert(i, !open);
                            cx.notify();
                        }))
                        .child(Icon::default().path(if open { "icons/chevron-down.svg" } else { "icons/chevron-right.svg" }).with_size(px(12.)).text_color(theme.muted_foreground))
                });
            column = column.child(
                h_flex()
                    .id(("embed-mark", i))
                    .absolute()
                    .left(px(4.))
                    .top(px(4. + row as f32 * MARK_H))
                    .w(px(side - 8.))
                    .h(px(MARK_H))
                    .pl(px(2. + m.depth.min(4) as f32 * 10.))
                    .pr(px(6.))
                    .gap(px(2.))
                    .items_center()
                    .rounded(px(5.))
                    .text_size(px(12.))
                    .text_color(if to.is_some() { theme.foreground } else { theme.muted_foreground })
                    .when(to.is_some(), |d| d.cursor_pointer().lights(format!("embed-mark-{}-{i}", cx.entity_id()), hover))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |me, _, window, cx| {
                        swallow_click(window, cx);
                        window.focus(&me.focus, cx);
                        if let Some((page, down)) = to {
                            me.go_to(page, down, false);
                            cx.notify();
                        }
                    }))
                    .child(chevron)
                    .child(div().min_w_0().flex_1().truncate().child(m.title.clone()))
                    .when(m.title.chars().count() > 18, |d| {
                        let title: SharedString = m.title.clone().into();
                        d.managed_tooltip(move |window, cx| tip(title.clone(), window, cx))
                    }),
            );
        }
        column.into_any_element()
    }

    /// The place in the words under a point of the window.
    fn spot_at(&self, at: Point<Pixels>) -> Option<Spot> {
        let text = self.text()?;
        let sizes = self.sizes();
        let k = self.scale(&sizes);
        let (places, _, _) = self.places(&sizes, k);
        let origin = self.scroll.bounds().origin + self.scroll.offset();
        let (x, y) = (f32::from(at.x - origin.x), f32::from(at.y - origin.y));
        let page = places.partition_point(|p| p.1 + p.3 + GAP <= y).min(places.len().checked_sub(1)?);
        let p = places[page];
        let t = text.get(page)?;
        Some(Spot { page, at: t.place_at((x - p.0) / k, (y - p.1) / k) })
    }

    fn press(&mut self, ev: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        cx.stop_propagation();
        if let Some(page) = self.page_at(ev.position).filter(|_| matches!(self.body, Body::Pdf)) {
            self.read_text_near(page, cx);
        }
        let Some(spot) = self.spot_at(ev.position) else {
            self.sel = None;
            cx.notify();
            return;
        };
        self.sel = Some(match ev.click_count {
            1 if ev.modifiers.shift => (self.sel.map_or(spot, |s| s.0), spot),
            1 => (spot, spot),
            _ => {
                let text = self.text();
                let (from, to) = text.as_ref().and_then(|t| t.get(spot.page)).map_or((spot.at, spot.at), |t| t.word_around(spot.at));
                (Spot { page: spot.page, at: from }, Spot { page: spot.page, at: to })
            }
        });
        self.selecting = ev.click_count == 1;
        cx.notify();
    }

    /// A right click on the pages: the keyboard to the frame, and its
    /// menu, Copy while words are selected.
    fn right_press(&mut self, ev: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        cx.stop_propagation();
        let menu = MenuAt { frame: Some(FrameMenu { focus: self.focus.clone(), selection: self.selected().is_some() }), ..Default::default() };
        let at = ev.position;
        if let Some(note) = self.note.upgrade() {
            cx.defer(move |cx| note.update(cx, |_, cx| cx.emit(EditorEvent::Menu(at, menu))));
        }
    }

    fn drag(&mut self, ev: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        // The words under the pointer read as it comes, ready for a press.
        if let Some(page) = self.page_at(ev.position).filter(|_| matches!(self.body, Body::Pdf)) {
            self.read_text_near(page, cx);
        }
        if !self.selecting || ev.pressed_button != Some(MouseButton::Left) {
            self.selecting = false;
            return;
        }
        if let (Some(spot), Some(sel)) = (self.spot_at(ev.position), self.sel.as_mut()) {
            if sel.1 != spot {
                sel.1 = spot;
                cx.notify();
            }
        }
    }

    /// The selection's words, a page's after the page before's.
    fn selected(&self) -> Option<String> {
        let (a, b) = self.sel?;
        let (a, b) = (a.min(b), a.max(b));
        if a == b {
            return None;
        }
        let text = self.text()?;
        let mut out = Vec::new();
        for page in a.page..=b.page {
            let t = text.get(page)?;
            let from = if page == a.page { a.at } else { 0 };
            let to = if page == b.page { b.at } else { t.glyphs.len() };
            out.push(t.words(from, to));
        }
        Some(out.join("\n"))
    }

    fn copy(&mut self, _: &gpui_component::input::Copy, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(words) = self.selected() {
            crate::widgets::to_clipboard(words, cx);
        }
    }

    fn select_all(&mut self, _: &gpui_component::input::SelectAll, _: &mut Window, cx: &mut Context<Self>) {
        // Every page's words first, then all of them chosen.
        if !self.store.borrow().pdfs.get(&self.path).is_some_and(|f| f.text_whole) {
            self.read_text(Some(|me, cx| me.choose_all(cx)), cx);
            return;
        }
        self.choose_all(cx);
    }

    fn choose_all(&mut self, cx: &mut Context<Self>) {
        let Some(text) = self.text() else { return };
        let Some(last) = text.len().checked_sub(1) else { return };
        self.sel = Some((Spot { page: 0, at: 0 }, Spot { page: last, at: text[last].glyphs.len() }));
        cx.notify();
    }

    /// The PDF scrolled by the keys: a line, a frame, or to an end.
    fn scroll_by(&mut self, by: f32, cx: &mut Context<Self>) {
        let scroll = match &self.body {
            Body::Pdf => self.scroll.clone(),
            Body::Words(editor) => editor.read(cx).scroll.clone(),
            _ => return,
        };
        let o = scroll.offset();
        let y = (f32::from(o.y) - by).clamp(-f32::from(scroll.max_offset().y), 0.);
        scroll.set_offset(point(o.x, px(y)));
        cx.notify();
    }

    fn leave(&mut self, _: &Leave, window: &mut Window, cx: &mut Context<Self>) {
        self.sel = None;
        if let Some(note) = self.note.upgrade() {
            let focus = note.read(cx).focus_handle(cx);
            window.focus(&focus, cx);
        }
        cx.notify();
    }

    /// The field that says the page and takes one, made once.
    fn page_field(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<InputState> {
        if let Some(f) = &self.page_field {
            return f.clone();
        }
        let field = cx.new(|cx| {
            let mut f = InputState::new(window, cx);
            f.set_text_align(TextAlign::Center, cx);
            f
        });
        self._subs.push(cx.subscribe_in(&field, window, |me, field, ev: &InputEvent, window, cx| match ev {
            InputEvent::PressEnter { .. } => {
                let typed = field.read(cx).value().trim().parse::<usize>().ok();
                if let Some(n) = typed.filter(|n| *n >= 1) {
                    let n = (n - 1).min(me.sizes().len().saturating_sub(1));
                    me.go_to(n, 0., false);
                    me.shown_page = usize::MAX;
                }
                window.focus(&me.focus, cx);
                cx.notify();
            }
            // Another number takes its place at the first key.
            InputEvent::Focus => field.update(cx, |f, cx| f.select_all(window, cx)),
            InputEvent::Blur => {
                me.shown_page = usize::MAX;
                cx.notify();
            }
            _ => {}
        }));
        self.page_field = Some(field.clone());
        field
    }

    /// The line of the note this frame or bar stands on.
    fn line(&self, cx: &App) -> Option<usize> {
        let note = self.note.upgrade()?;
        match &self.card {
            Some(card) => note.read(cx).line_of_card(&card.key),
            None => note.read(cx).line_of_frame(&(self.path.clone(), self.nth)),
        }
    }

    /// The window's scrollers, for this frame to name its own to, while
    /// a scroll begun on it is its own. Under a pointer that is always.
    /// Under a finger it is while the frame is the piece selected (a tap
    /// in it), or a tab's: a frame as wide as the page stood in the way
    /// of every pull up the note, which went into the file's pages until
    /// they ran out.
    fn router(&self, cx: &App) -> Option<Rc<crate::scroll::Scrollers>> {
        let mine = !TOUCH || self.tab.is_some() || self.line(cx).zip(self.note.upgrade()).is_some_and(|(line, note)| note.read(cx).object_selected() == Some(line));
        if !mine {
            return None;
        }
        cx.try_global::<crate::scroll::Router>().map(|r| r.0.clone())
    }

    /// The bar's place down the frame, from the note as it lays it out.
    pub(crate) fn set_head_down(&mut self, down: f32, cx: &mut Context<Self>) {
        // A table's name line stands over it, never over the table.
        let down = if self.sheet { 0. } else { down };
        if (self.head_down - down).abs() > 0.01 {
            self.head_down = down;
            cx.notify();
        }
    }

    /// A press in the frame: the whole selected in the note, the keyboard
    /// left where it is.
    fn mark_whole(&mut self, cx: &mut Context<Self>) {
        let (Some(line), Some(note)) = (self.line(cx), self.note.upgrade()) else { return };
        cx.defer(move |cx| note.update(cx, |e, cx| e.mark_object(line, cx)));
    }

    /// A press on the bar's empty part: the whole selected in the note.
    fn select_whole(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(line), Some(note)) = (self.line(cx), self.note.upgrade()) else { return };
        note.update(cx, |e, cx| e.select_object(line, window, cx));
    }

    /// The bar's menu: a picture's place and size, the file's own
    /// choices, and Delete last, as a right click on the piece gives it.
    fn more(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        if self.tab.is_some() {
            cx.emit(TabAsk::Menu(at));
            return;
        }
        let line = self.line(cx);
        let Some(note) = self.note.upgrade() else { return };
        let menu = match line {
            Some(line) => note.read(cx).piece_menu(line, self.file()),
            None => MenuAt { file: self.file(), ..Default::default() },
        };
        cx.defer(move |cx| note.update(cx, |_, cx| cx.emit(EditorEvent::Menu(at, menu))));
    }

    /// The file under the bar: none for a card of a page of the web.
    fn file(&self) -> Option<PathBuf> {
        (!self.card.as_ref().is_some_and(|c| c.web)).then(|| self.path.clone())
    }

    /// A choice of a picture's bar, for the picture on its line; a card's
    /// place, for the card.
    fn picture_do(&mut self, what: &'static str, cx: &mut Context<Self>) {
        if self.tab.is_some() {
            if what == "view" {
                self.view_in_tab(cx);
            }
            return;
        }
        let (Some(line), Some(note)) = (self.line(cx), self.note.upgrade()) else { return };
        if self.card.is_some() {
            note.update(cx, |e, cx| e.layout_choice(line, 0, what, cx));
        } else {
            note.update(cx, |e, cx| e.picture_choice(line, what, cx));
        }
    }

    fn file_name(&self) -> String {
        self.path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()
    }

    /// The name as a field where it stands, its words selected, the keyboard in it.
    fn start_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // The whole name, as it stands there, its kind not chosen: typing leaves it.
        let name = self.file_name();
        let stem = self.path.file_stem().map_or(0, |n| n.to_string_lossy().len());
        let field = cx.new(|cx| InputState::new(window, cx));
        field.update(cx, |f, cx| {
            f.set_value(name, window, cx);
            // The caret at the start, so a long name is seen from there.
            f.set_selected_range_with_direction(0..stem, true, cx);
        });
        self._subs.push(cx.subscribe_in(&field, window, |me, _, ev: &InputEvent, window, cx| match ev {
            InputEvent::PressEnter { .. } | InputEvent::Blur => me.finish_rename(true, window, cx),
            // What it stands in is as wide as the name.
            _ => cx.notify(),
        }));
        self.renaming = Some(field.clone());
        // The field takes the keyboard once it is drawn: a focus given to
        // what is not drawn yet is lost at once, and the name kept.
        cx.on_next_frame(window, move |_, window, cx| window.focus(&field.read(cx).focus_handle(cx), cx));
        cx.notify();
    }

    /// The name taken, or let go: the file renamed by the window, which
    /// follows every link to it (`Shell::rename_entry`).
    fn finish_rename(&mut self, keep: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(field) = self.renaming.take() else { return };
        let name = field.read(cx).value().trim().to_string();
        if keep && !name.is_empty() && name != self.file_name() {
            let ev = EditorEvent::Rename(self.path.clone(), name);
            if let Some(note) = self.note.upgrade() {
                cx.defer(move |cx| note.update(cx, |_, cx| cx.emit(ev)));
            }
        }
        if field.read(cx).focus_handle(cx).is_focused(window) {
            if let Some(note) = self.note.upgrade() {
                let focus = note.read(cx).focus_handle(cx);
                window.focus(&focus, cx);
            }
        }
        cx.notify();
    }

    fn render_pdf(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let sizes = self.sizes();
        if sizes.is_empty() {
            return self.render_not(t("This PDF could not be read.").to_string().into(), cx);
        }
        let sliding = self.sliding();
        if sliding {
            window.request_animation_frame();
        }
        let k = self.scale(&sizes);
        let (places, cw, ch) = self.places(&sizes, k);
        // A scale the zoom did not set (the sidebar sliding, the frame
        // grown) keeps the same place at the top.
        if let Some(was) = self.last_k.filter(|was| (was - k).abs() > 1e-4) {
            let (bw, bh) = self.body_size();
            let o = self.scroll.offset();
            let r = k / was;
            let x = (-f32::from(o.x) * r).clamp(0., (cw - bw).max(0.));
            let y = (-f32::from(o.y) * r).clamp(0., (ch - bh).max(0.));
            self.scroll.set_offset(point(px(-x), px(-y)));
        }
        self.last_k = Some(k);
        if let Some((page, down)) = self.want.take() {
            self.go_to(page, down, true);
        }
        let showing = self.showing(&places);
        // While the sidebar slides the pages are only scaled; they are
        // drawn again at their size once it stops.
        if !sliding || self.leaves.is_empty() {
            self.draw_pages(&places, showing.clone(), k * window.scale_factor(), window, cx);
        }
        // The page the field says: the one a third of the way down.
        let (_, bh) = self.body_size();
        let mark = -f32::from(self.scroll.offset().y) + bh / 3.;
        let page = places.partition_point(|p| p.1 + p.3 + GAP <= mark).min(places.len() - 1);
        if page != self.shown_page {
            let field = self.page_field(window, cx);
            if !field.read(cx).focus_handle(cx).is_focused(window) {
                field.update(cx, |f, cx| f.set_value((page + 1).to_string(), window, cx));
                self.shown_page = page;
            }
        }
        // What the canvas paints: the pages near the view, the selection
        // and the find's places over them.
        let text = self.text();
        let near = showing.start.saturating_sub(1)..(showing.end + 1).min(places.len());
        let leaves: Vec<(usize, Option<Arc<RenderImage>>)> = near.clone().map(|p| (p, self.leaves.get(&p).filter(|l| l.width != u32::MAX).map(|l| l.image.clone()))).collect();
        let mut washes: Vec<(f32, f32, f32, f32, Hsla)> = Vec::new();
        let boxes = |page: usize, from: usize, to: usize, ink: Hsla, out: &mut Vec<(f32, f32, f32, f32, Hsla)>| {
            let (Some(t), Some(p)) = (text.as_ref().and_then(|t| t.get(page)), places.get(page)) else { return };
            if to <= from {
                return;
            }
            for b in t.boxes(from, to - 1) {
                out.push((p.0 + b.0 * k, p.1 + b.1 * k, b.2 * k, b.3 * k, ink));
            }
        };
        if let Some(note) = self.note.upgrade() {
            for (page, from, to, on) in note.read(cx).marks_of(&self.path, self.nth) {
                if near.contains(&page) {
                    boxes(page, from, to + 1, if on { theme.selection } else { theme.selection.opacity(0.45) }, &mut washes);
                }
            }
        }
        if let Some((a, b)) = self.sel {
            let (a, b) = (a.min(b), a.max(b));
            for page in a.page.max(near.start)..=b.page.min(near.end.saturating_sub(1)) {
                let len = text.as_ref().and_then(|t| t.get(page)).map_or(0, |t| t.glyphs.len());
                boxes(page, if page == a.page { a.at } else { 0 }, if page == b.page { b.at } else { len }, theme.selection, &mut washes);
            }
        }
        let paper = gpui::white();
        let edge = theme.border;
        let paint_places = places.clone();
        let canvas = canvas(
            |_, _, _| (),
            move |bounds, _, window, _| {
                let o = bounds.origin;
                for (page, image) in &leaves {
                    let p = paint_places[*page];
                    let b = Bounds::new(o + point(px(p.0), px(p.1)), size(px(p.2), px(p.3)));
                    window.paint_quad(quad(b, px(2.), paper, px(1.), edge, BorderStyle::default()));
                    if let Some(image) = image {
                        let _ = window.paint_image(b, b, Corners::all(px(2.)), image.clone(), 0, false);
                    }
                }
                for (x, y, w, h, ink) in &washes {
                    window.paint_quad(fill(Bounds::new(o + point(px(*x), px(*y)), size(px(*w), px(*h))), *ink));
                }
            },
        )
        .size_full();
        let scroll = self.scroll.clone();
        if let Some(router) = self.router(cx) {
            router.name_zoom(&scroll, self.zoomer(cx));
        }
        let side = (self.side_open || sliding).then(|| self.render_side(&sizes, page, window, cx));
        let worded = text.as_ref().is_some_and(|t| t.iter().any(|p| !p.glyphs.is_empty()));
        let pages = div()
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .bg(theme.muted)
            .child(
                div()
                    .id("embed-pages")
                    .size_full()
                    .overflow_scroll()
                    .track_scroll(&scroll)
                    .child(
                        div()
                            .w(px(cw))
                            .h(px(ch))
                            .when(worded, |d| d.pointer(Cursor::Text))
                            .on_mouse_down(MouseButton::Left, cx.listener(Self::press))
                            .on_mouse_down(MouseButton::Right, cx.listener(Self::right_press))
                            .on_mouse_move(cx.listener(Self::drag))
                            .on_pinch(cx.listener(Self::pinch))
                            .child(canvas),
                    ),
            )
            .vertical_scrollbar(&scroll);
        h_flex().size_full().children(side).child(pages).into_any_element()
    }

    /// A tab's picture at its zoom on the frame's ground, scrolled both
    /// ways when larger; ⌘ and the wheel, a pinch and the bar zoom it,
    /// and a double click opens the viewer.
    fn render_picture(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let sizes = self.sizes();
        if sizes.is_empty() || self.size.0 <= 0. {
            return div().size_full().bg(theme.muted).into_any_element();
        }
        let k = self.scale(&sizes);
        let (places, cw, ch) = self.places(&sizes, k);
        let p = places[0];
        let scroll = self.scroll.clone();
        if let Some(router) = self.router(cx) {
            router.name_zoom(&scroll, self.zoomer(cx));
        }
        let kept = self.kept.get_or_insert_with(|| crate::pictures::Kept::new(cx)).clone();
        let source = crate::pictures::through(&kept, ImageSource::Resource(Resource::Path(self.path.clone().into())), 0);
        div()
            .relative()
            .size_full()
            .bg(theme.muted)
            .child(
                div().id("embed-picture").size_full().overflow_scroll().track_scroll(&scroll).child(
                    div()
                        .id("embed-picture-sheet")
                        .relative()
                        .w(px(cw))
                        .h(px(ch))
                        .on_pinch(cx.listener(Self::pinch))
                        .on_click(cx.listener(|me, ev: &ClickEvent, _, cx| {
                            if ev.click_count() >= 2 {
                                me.view_in_tab(cx);
                            }
                        }))
                        .child(img(source).absolute().left(px(p.0)).top(px(p.1)).w(px(p.2)).h(px(p.3)).object_fit(ObjectFit::Fill)),
                ),
            )
            .vertical_scrollbar(&scroll)
            .into_any_element()
    }

    /// The viewer asked for a tab's picture, from where it stands.
    fn view_in_tab(&mut self, cx: &mut Context<Self>) {
        let sizes = self.sizes();
        if sizes.is_empty() {
            return;
        }
        let (places, _, _) = self.places(&sizes, self.scale(&sizes));
        let p = places[0];
        let (o, off) = (self.scroll.bounds().origin, self.scroll.offset());
        cx.emit(TabAsk::View(Bounds::new(point(o.x + off.x + px(p.0), o.y + off.y + px(p.1)), size(px(p.2), px(p.3)))));
    }

    /// A tab's frame measures itself, as a note's has its row's size: its
    /// room inside the border, and the border, after each layout, drawn
    /// again when it changed.
    fn sizer(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let me = cx.entity().downgrade();
        canvas(
            move |bounds, _, cx| {
                let size = (f32::from(bounds.size.width) + 2., f32::from(bounds.size.height) + 2.);
                if let Some(me) = me.upgrade() {
                    me.update(cx, |m, cx| {
                        if (m.size.0 - size.0).abs() > 0.5 || (m.size.1 - size.1).abs() > 0.5 {
                            m.size = size;
                            cx.notify();
                        }
                    });
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
    }

    fn render_words(&mut self, editor: Entity<Editor>, cx: &mut Context<Self>) -> AnyElement {
        let scroll = editor.read(cx).scroll.clone();
        if let Some(router) = self.router(cx) {
            router.name(&scroll);
        }
        // A table of data stands under its name line, edge to edge.
        let (x, top, foot) = if self.sheet { (0., HEAD_H, 0.) } else { (WORDS_PAD_X, WORDS_PAD_Y, WORDS_FOOT) };
        div()
            .relative()
            .size_full()
            .child(div().id("embed-words").size_full().overflow_y_scroll().track_scroll(&scroll).px(px(x)).pt(px(top)).pb(px(foot)).child(editor))
            .vertical_scrollbar(&scroll)
            .into_any_element()
    }

    fn render_not(&self, why: SharedString, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme();
        div().size_full().flex().items_center().justify_center().px(px(16.)).text_size(px(12.5)).text_color(theme.muted_foreground).child(why).into_any_element()
    }

    fn button(&self, id: &'static str, icon: &'static str, label: &'static str, cx: &mut Context<Self>, press: impl Fn(&mut Self, &ClickEvent, &mut Window, &mut Context<Self>) + 'static) -> Stateful<Div> {
        self.toggle(id, icon, label, false, true, cx, press)
    }

    /// A button of the bar that may be the one chosen, or not to be had.
    #[allow(clippy::too_many_arguments)]
    fn toggle(&self, id: &'static str, icon: &'static str, label: &'static str, on: bool, able: bool, cx: &mut Context<Self>, press: impl Fn(&mut Self, &ClickEvent, &mut Window, &mut Context<Self>) + 'static) -> Stateful<Div> {
        let theme = cx.theme();
        let hover = theme.muted;
        let ink = if on {
            theme.link
        } else if able {
            theme.muted_foreground
        } else {
            theme.muted_foreground.opacity(0.4)
        };
        let light = format!("{id}-{}", cx.entity_id());
        div()
            .id(id)
            .size(px(BUTTON))
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .rounded(px(6.))
            .bg(ground(&light, on, if able { hover } else { gpui::transparent_black() }, hover))
            .managed_tooltip(move |window, cx| tip(label, window, cx))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .when(able, |d| {
                d.cursor_pointer().child(hover_layer(light)).on_click(cx.listener(move |me, ev, window, cx| {
                    swallow_click(window, cx);
                    press(me, ev, window, cx);
                }))
            })
            .children(crate::widgets::press_light(6.))
            .child(Icon::default().path(icon).with_size(px(BAR_ICON)).text_color(ink))
    }

    /// A share on the bar, a PDF's zoom or a picture's size: a press sets
    /// it back as `back` says.
    fn share(&self, id: &'static str, words: String, accent: bool, label: &'static str, cx: &mut Context<Self>, back: impl Fn(&mut Self, &mut Context<Self>) + 'static) -> Stateful<Div> {
        let theme = cx.theme();
        let hover = theme.muted;
        div()
            .id(id)
            .min_w(px(42.))
            .h(px(BUTTON))
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .rounded(px(6.))
            .cursor_pointer()
            .lights(format!("{id}-{}", cx.entity_id()), hover)
            .text_size(px(if TOUCH { 13.5 } else { 12. }))
            .text_color(if accent { theme.link } else { theme.muted_foreground })
            .children(crate::widgets::press_light(6.))
            .managed_tooltip(move |window, cx| tip(label, window, cx))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |me, _, window, cx| {
                swallow_click(window, cx);
                back(me, cx);
            }))
            .child(words)
    }

    /// The bar every file has, a picture's as a frame's: the file's icon
    /// and name, which a click renames, then what its kind has and
    /// the menu. A bar is as wide as its file, so what it holds goes
    /// by its room: the menu always, then a PDF's page, View, the size,
    /// the place, the sidebar's button, the icon, and the name
    /// while a few letters of it fit.
    fn render_head(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        use onyx_core::html::Across;
        let theme = cx.theme().clone();
        let web = self.card.as_ref().is_some_and(|c| c.web);
        let name = if web { onyx_core::link_card::host(&self.path.to_string_lossy()) } else { self.file_name() };
        let icon: SharedString = if web { "icons/globe.svg".into() } else { icons::files::path(&name, theme.mode.is_dark()) };
        let changes = self.note.upgrade().is_some_and(|n| !n.read(cx).locked());
        // A card's bar stands over its card as a picture's over its picture,
        // but it views nothing and its name is a page's when it is the web's.
        let card_across = self.card.as_ref().and_then(|c| c.across);
        let picture = matches!(self.body, Body::Picture) && self.card.is_none();
        let pdf = matches!(self.body, Body::Pdf) && !self.sizes().is_empty();
        let facts = self.line(cx).and_then(|l| self.note.upgrade().and_then(|n| n.read(cx).picture_facts(l)));
        // A tab's file has no line to place, size or edit: its zoom
        // instead, and its name renamed as the assets card renames it.
        let tab = self.tab.is_some();
        let renames = (changes || tab) && !web;
        // The room left for the rest: the bar's less its edges and the menu.
        let mut room = self.size.0 - 2. - 20. - BUTTON;
        let mut take = |need: f32| {
            let fits = room >= need;
            if fits {
                room -= need;
            }
            fits
        };
        let page = pdf && take(if TOUCH { 96. } else { 84. });
        // On an iPhone and an iPad every file has View: the system's
        // viewer over the whole window (`sys::open`).
        let view = (picture || (cfg!(target_os = "ios") && self.card.is_none())) && take(BUTTON + 2.);
        let zoom = tab && !self.sizes().is_empty() && take(BUTTON * 2. + 50.);
        // On a phone what a note embeds is the page's width (`widgets::full_width`): no width or place to set.
        let full = crate::widgets::full_width();
        let size = !tab && changes && !full && facts.is_some() && take(if TOUCH { 56. } else { 48. });
        let place = changes && !full && (facts.is_some() || card_across.is_some()) && take(BUTTON * 3. + 17.);
        let side = pdf && take(BUTTON + 7.);
        let iconed = take(22.);
        let named = room >= 40.;
        let rule = || div().w(px(1.)).h(px(14.)).mx(px(4.)).bg(theme.border);
        let mut right = h_flex().gap(px(2.)).flex_shrink_0().items_center();
        if page {
            let field = self.page_field(window, cx);
            let count = self.sizes().len();
            // As wide as the last page's number, the number on its middle and the caret's room at either side of it, so nothing moves as it is written over.
            let digits = count.to_string().len() as f32 * PAGE_DIGIT;
            right = right
                .child(div().w(px(digits + 12.)).h(px(if TOUCH { 28. } else { 22. })).flex().items_center().rounded(px(if TOUCH { 7. } else { 5. })).bg(gpui_component::input::ground(&theme)).text_size(px(NAME_SIZE)).child(Input::new(&field).in_place().text_center()))
                .child(div().pl(px(5.)).pr(px(2.)).text_size(px(NAME_SIZE)).text_color(theme.muted_foreground).child(format!("/ {count}")));
            if place || size || zoom {
                right = right.child(rule());
            }
        }
        if zoom {
            let k = (self.scale(&self.sizes()) * 100.).round() as u32;
            right = right
                .child(self.button("embed-zoom-out", "icons/minus.svg", t("Zoom Out (⌘-)"), cx, |me, _, _, cx| me.step_zoom(false, cx)))
                .child(self.share("embed-zoom", format!("{k}%"), k == 100, t("Reset Zoom (⌘0)"), cx, |me, cx| me.set_zoom(None, None, cx)))
                .child(self.button("embed-zoom-in", "icons/plus.svg", t("Zoom In (⌘+)"), cx, |me, _, _, cx| me.step_zoom(true, cx)));
            if view {
                right = right.child(rule());
            }
        }
        if let Some(f) = facts {
            if place {
                let able = !f.full;
                right = right
                    .child(self.toggle("embed-left", "icons/align-left.svg", t("Align Left"), able && f.across == Across::Start, able, cx, |me, _, _, cx| me.picture_do("left", cx)))
                    .child(self.toggle("embed-center", "icons/align-center.svg", t("Align Center"), able && f.across == Across::Center, able, cx, |me, _, _, cx| me.picture_do("center", cx)))
                    .child(self.toggle("embed-right", "icons/align-right.svg", t("Align Right"), able && f.across == Across::End, able, cx, |me, _, _, cx| me.picture_do("right", cx)))
                    .child(rule());
            }
            if size {
                // A PDF zoomed in its frame says the zoom; else, as a
                // picture, its width against its own. A press: 100%.
                let share = match self.zoom.filter(|_| pdf) {
                    Some(_) => (self.scale(&self.sizes()) * 100.).round() as u32,
                    None => f.share,
                };
                right = right.child(self.share("embed-size", format!("{share}%"), share == 100, t("Original Size"), cx, |me, cx| {
                    if me.zoom.is_some() {
                        me.set_zoom(None, None, cx);
                    }
                    me.picture_do("auto", cx);
                }));
            }
        }
        if let (Some(across), true) = (card_across, place) {
            right = right
                .child(self.toggle("embed-left", "icons/align-left.svg", t("Align Left"), across == Across::Start, true, cx, |me, _, _, cx| me.picture_do("left", cx)))
                .child(self.toggle("embed-center", "icons/align-center.svg", t("Align Center"), across == Across::Center, true, cx, |me, _, _, cx| me.picture_do("center", cx)))
                .child(self.toggle("embed-right", "icons/align-right.svg", t("Align Right"), across == Across::End, true, cx, |me, _, _, cx| me.picture_do("right", cx)))
                .child(rule());
        }
        if view {
            right = right.child(self.button("embed-view", "icons/maximize.svg", t("View"), cx, move |me, _, _, cx| {
                if picture {
                    me.picture_do("view", cx)
                } else {
                    crate::sys::open(&me.path.to_string_lossy())
                }
            }));
        }
        let more_box = self.more_box.clone();
        right = right.child(
            self.button("embed-more", "icons/ellipsis.svg", t("More"), cx, |me, ev, _, cx| {
                let b = me.more_box.get();
                me.more(if b.size.width > px(0.) { point(b.origin.x, b.bottom() + px(4.)) } else { ev.position() }, cx)
            })
            .relative()
            .child(canvas(move |b, _, _| more_box.set(b), |_, _, _, _| ()).absolute().top_0().left_0().size_full()),
        );
        let side = side.then(|| self.button("embed-side", "icons/panel-left.svg", t("Toggle Sidebar"), cx, |me, _, _, cx| me.toggle_side(cx)).ml(px(-4.)).when(self.side_open, |d| d.bg(theme.muted)));
        // The name, or the field it is renamed in.
        let label = match self.renaming.clone() {
            Some(field) => {
                // The box the name has at rest, its letters where they were, and as wide as what is typed.
                let typed = Some(field.read(cx).value().to_string()).filter(|t| !t.is_empty()).unwrap_or(" ".into());
                h_flex()
                    .id("embed-rename")
                    .min_w_0()
                    .px(px(4.))
                    .mx(px(-4.))
                    .py(px(2.))
                    .rounded(px(5.))
                    .bg(theme.muted)
                    .text_size(px(NAME_SIZE))
                    .text_color(theme.muted_foreground)
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_action(cx.listener(|me, _: &Leave, window, cx| me.finish_rename(false, window, cx)))
                    .child(div().relative().min_w_0().child(div().invisible().whitespace_nowrap().overflow_hidden().child(typed)).child(div().absolute().top_0().left_0().right(px(-2.)).child(Input::new(&field).in_place())))
                    .into_any_element()
            }
            None if named => {
                let hover = theme.muted;
                div()
                    .id("embed-name")
                    .min_w_0()
                    .px(px(4.))
                    .mx(px(-4.))
                    .py(px(2.))
                    .rounded(px(5.))
                    .truncate()
                    .text_size(px(NAME_SIZE))
                    .text_color(theme.muted_foreground)
                    .when(renames, |d| {
                        d.pointer(Cursor::Text)
                            .lights(format!("embed-name-{}", cx.entity_id()), hover)
                            .managed_tooltip(|window, cx| tip(t("Rename"), window, cx))
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .on_click(cx.listener(|me, _, window, cx| {
                                swallow_click(window, cx);
                                me.start_rename(window, cx);
                            }))
                    })
                    .child(name)
                    .into_any_element()
            }
            None => div().into_any_element(),
        };
        // A frame's bar stands inside its border. A picture's draws the
        // picture's edge itself over its top, the edge the note paints
        // under: inside the edge, the soft round corner of the bar would
        // let the picture show between the two as a second line.
        let over = picture && !tab;
        let round = if over { CONTROL_ROUND } else { CONTROL_ROUND - 1. };
        // A table's name line is always there, on the page's ground; what
        // the bar does comes in at its right as a bar does.
        let sheet = self.sheet && !tab;
        let alpha = if sheet { self.bar.now() } else { 1. };
        let right = (alpha > 0.).then(|| right.opacity(alpha));
        h_flex()
            .id("embed-head")
            .occlude()
            .on_hover(cx.listener(|me, on: &bool, _, cx| {
                me.head_hovered = *on;
                cx.notify();
            }))
            .w_full()
            .h(px(HEAD_H))
            .flex_shrink_0()
            .px(px(10.))
            .gap(px(8.))
            .items_center()
            .rounded_t(px(round))
            .when(over, |d| d.border_1())
            .when(!over && !sheet, |d| d.border_b_1())
            .when(sheet, |d| d.px(px(2.)))
            .border_color(theme.border)
            .bg(if sheet { theme.background } else { theme.background.opacity(0.94) })
            // The bar's empty part: the whole, selected in the note; a right
            // click, its menu.
            .on_mouse_down(MouseButton::Left, cx.listener(|me, _, window, cx| {
                cx.stop_propagation();
                me.select_whole(window, cx);
            }))
            .on_mouse_down(MouseButton::Right, cx.listener(|me, ev: &MouseDownEvent, window, cx| {
                cx.stop_propagation();
                me.select_whole(window, cx);
                me.more(ev.position, cx);
            }))
            .child(h_flex().flex_1().min_w_0().gap(px(7.)).items_center().children(side).when(iconed, |d| d.child(Icon::default().path(icon).with_size(px(14.)).flex_shrink_0())).child(label))
            .children(right)
            .into_any_element()
    }
}

impl Focusable for Embed {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for Embed {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let tab = self.tab.is_some();
        // A note settles its frames' bars as it lays them out, with the
        // pointer near; a tab's frame has only its own hover.
        let alpha = if tab { self.settle_bar(false, window) } else { self.bar.now() };
        // A table's name line is always there; its bar's own part fades.
        let sheet = self.sheet && !tab;
        let alpha = if sheet { 1. } else { alpha };
        let head = (alpha > 0.).then(|| self.render_head(window, cx));
        let hover = cx.listener(|me: &mut Self, on: &bool, _, cx| {
            me.hovered = *on;
            cx.notify();
        });
        // A picture's view is its bar: the note paints the picture under.
        if matches!(self.body, Body::Picture) && !tab {
            return div().id("embed").key_context(EMBED_CONTEXT).track_focus(&self.focus).size_full().opacity(alpha).on_hover(hover).on_action(cx.listener(Self::leave)).children(head).into_any_element();
        }
        let body = match &self.body {
            Body::Picture => self.render_picture(cx),
            Body::Pdf => self.render_pdf(window, cx),
            Body::Words(editor) => {
                let editor = editor.clone();
                self.render_words(editor, cx)
            }
            Body::Reading => div().size_full().into_any_element(),
            Body::Not(why) => {
                let why = why.clone();
                self.render_not(why, cx)
            }
        };
        div()
            .id("embed")
            .key_context(EMBED_CONTEXT)
            .track_focus(&self.focus)
            .occlude()
            .on_hover(hover)
            .relative()
            .size_full()
            .overflow_hidden()
            // A table of data has its own edge: no frame round it.
            .when(!sheet, |d| d.rounded(px(CONTROL_ROUND)).border_1().border_color(theme.border).bg(theme.background))
            // A press anywhere in it selects the whole in the note too, the
            // keyboard staying here for its words.
            .capture_any_mouse_down(cx.listener(|me, _, _, cx| me.mark_whole(cx)))
            .on_action(cx.listener(Self::copy))
            .on_action(cx.listener(Self::select_all))
            .on_action(cx.listener(Self::leave))
            .on_action(cx.listener(|_, _: &Still, _, _| {}))
            .on_action(cx.listener(|me, _: &LineUp, _, cx| me.scroll_by(-48., cx)))
            .on_action(cx.listener(|me, _: &LineDown, _, cx| me.scroll_by(48., cx)))
            .on_action(cx.listener(|me, _: &PageUpIn, _, cx| me.scroll_by(-(me.body_size().1 - 40.), cx)))
            .on_action(cx.listener(|me, _: &PageDownIn, _, cx| me.scroll_by(me.body_size().1 - 40., cx)))
            .on_action(cx.listener(|me, _: &ToStart, _, cx| me.scroll_by(-1e7, cx)))
            .on_action(cx.listener(|me, _: &ToEnd, _, cx| me.scroll_by(1e7, cx)))
            .on_action(cx.listener(|me, _: &crate::shell::ZoomIn, _, cx| me.step_zoom(true, cx)))
            .on_action(cx.listener(|me, _: &crate::shell::ZoomOut, _, cx| me.step_zoom(false, cx)))
            .on_action(cx.listener(|me, _: &crate::shell::ZoomReset, _, cx| me.set_zoom(None, None, cx)))
            .when(tab, |d| d.child(self.sizer(cx)))
            .child(div().size_full().child(body))
            .children(head.map(|head| div().absolute().top(px(self.head_down)).left_0().w_full().opacity(alpha).child(head)))
            .when(!sheet, |d| d.child(crate::widgets::round_corners(theme.background, CONTROL_ROUND - 1.)))
            .into_any_element()
    }
}

/// The keys a frame takes while the keyboard is in it. A frame stands
/// in the note's editor, so a key the editor binds would reach the note
/// through it: every key that changes the note is taken here and does
/// nothing, and those that move scroll the frame.
pub(crate) fn key_bindings(cx: &App) -> Vec<KeyBinding> {
    let c = Some(EMBED_CONTEXT);
    let mut keys = vec![
        crate::sys::key("secondary-c", gpui_component::input::Copy, c, cx),
        crate::sys::key("secondary-a", gpui_component::input::SelectAll, c, cx),
        crate::sys::key("escape", Leave, c, cx),
        crate::sys::key("up", LineUp, c, cx),
        crate::sys::key("down", LineDown, c, cx),
        crate::sys::key("pageup", PageUpIn, c, cx),
        crate::sys::key("pagedown", PageDownIn, c, cx),
        crate::sys::key("space", PageDownIn, c, cx),
        crate::sys::key("shift-space", PageUpIn, c, cx),
        crate::sys::key("secondary-up", ToStart, c, cx),
        crate::sys::key("secondary-down", ToEnd, c, cx),
        crate::sys::key("home", ToStart, c, cx),
        crate::sys::key("end", ToEnd, c, cx),
    ];
    for key in [
        "enter", "shift-enter", "tab", "shift-tab", "backspace", "shift-backspace", "delete", "alt-backspace", "secondary-backspace", "left", "right", "shift-left", "shift-right", "shift-up", "shift-down", "alt-left", "alt-right", "alt-shift-left", "alt-shift-right", "secondary-left", "secondary-right", "secondary-shift-left", "secondary-shift-right", "shift-home", "shift-end", "secondary-shift-up", "secondary-shift-down", "secondary-b", "secondary-i", "secondary-u", "secondary-shift-x", "secondary-shift-c", "secondary-enter", "secondary-x", "secondary-v", "secondary-z", "secondary-shift-z",
    ] {
        keys.push(crate::sys::key(key, Still, c, cx));
    }
    keys
}
