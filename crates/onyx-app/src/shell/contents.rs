//! A vault's page, while no note is open: one design, in the main window at
//! every width, under a pointer and under a finger, and in the menu bar note
//! (`docs/window.md`, The vault's page). One page that scrolls: the garden
//! from edge to edge at its top, the vault's name as its title, with where it
//! is kept over it, the notes written last as cards, the folders, the notes in
//! no folder, and last the assets, which are no notes. A press on a folder
//! brings its page over this one from the right.
//!
//! The window says what is in it, what it is drawn by (`Sizes`, `Col`) and
//! hears what is asked of it (`Ask`); nothing here knows which window it is.
//! Where everything stands is worked out first, by sums (`lay`), so only what
//! is near the view is made, however large the vault is, and the keys walk the
//! same places (`stops`). When each note was written, and the first words of
//! the last few, are read off the window's thread and kept for each vault
//! (`Reads`): nothing is asked of the disk as a frame is built.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_component::scroll::ScrollableElement as _;
use gpui_component::tooltip::ManagedTooltipExt as _;
use gpui_component::{h_flex, v_flex, ActiveTheme as _, Icon, Sizable as _, StyledExt as _, Theme};

use onyx_core::preview::FileType;
use onyx_core::shelves::Shelf;
use onyx_core::vault::{self, Entry};

mod pages;
mod piles;

pub(crate) use pages::Tab;
pub(super) use piles::MIDDLE;
pub(in crate::shell) use piles::upright;
pub(crate) use piles::{read_faces, Faces, Pile, LITTLE, WIDE};

use super::library::{shelf_icon, shelf_title, vault_badge, vault_name, Folds, Listed};
use super::{edge_fade, garden, TreeDrag};
use crate::i18n::t;
use crate::note::Look;
use crate::scroll::Scrollers;
use crate::widgets::{hover_layer, lit, mix, press_light, swallow_click, tip, Fig, Lights as _};

/// The most notes there are on cards.
const LAST: usize = 6;
/// Drawn past the view at either end.
const OVER: f32 = 300.;

/// A line of words: its size and the height it stands in.
#[derive(Clone, Copy)]
pub(crate) struct Line(pub f32, pub f32);

/// What the page is drawn by.
#[derive(Clone, Copy)]
pub(crate) struct Sizes {
    /// The words' room from the page's sides, how far a lit shape goes past
    /// the words it is round, and how round it is.
    side: f32,
    out: f32,
    round: f32,
    /// The widest the words' column is, and the least it holds two rows
    /// side by side at.
    widest: f32,
    two: f32,
    /// Whether the page is a low one, whose garden stands less tall; the room
    /// under it, and the greeting where that has a line.
    low: bool,
    /// What the folders are measured by where they are piles of paper
    /// (`piles.rs`): on a Mac, in both its windows, and on an iPhone.
    pub piles: Option<Pile>,
    /// Whether the vault's own page is three under one head (`pages.rs`): on
    /// an iPhone.
    pub tabs: bool,
    under: f32,
    greet: Line,
    /// The title: the room over its two lines, between them and under them,
    /// the line that says where it is kept and its icon, and the name with
    /// its mark and its arrow.
    title: [f32; 3],
    kept: Line,
    kept_icon: f32,
    name: Line,
    mark: f32,
    arrow: f32,
    title_round: f32,
    /// A card: its width on an iPhone, or the least where cards fill the
    /// column, and its height; the room round the row and between two, its corners, its own room at the sides, over and under,
    /// and its name, its words and its day.
    card: (f32, f32),
    cards: [f32; 2],
    card_gap: f32,
    card_round: f32,
    card_pad: [f32; 3],
    card_name: Line,
    card_words: Line,
    card_day: Line,
    /// A row and its words, what stands at its end, its icon and the room
    /// after it; a heading's line and its words; a line between two lists.
    row: f32,
    text: f32,
    small: f32,
    icon: f32,
    gap: f32,
    heading: Line,
    line: f32,
    /// A button that is an icon alone, and its icon.
    pub tool: (f32, f32),
    /// A folder's own heading: its icon, its name, and the room over it and
    /// under it.
    head_icon: f32,
    head: Line,
    head_room: [f32; 2],
    /// A file on the assets' page: the least it is wide, on an iPhone and
    /// elsewhere, and its room round its mat; and its name.
    tile: ((f32, f32), f32),
    tile_name: Line,
    /// What an empty page says.
    say: f32,
}

/// A finger's: an iPhone's, and an iPad's at every width.
pub(crate) const FINGER: Sizes = Sizes {
    side: 20.,
    out: 12.,
    round: 12.,
    widest: 1000.,
    two: 560.,
    low: false,
    piles: None,
    tabs: false,
    under: 8.,
    greet: Line(24., 42.),
    title: [9., 7., 11.],
    kept: Line(15., 20.),
    kept_icon: 17.,
    name: Line(33., 42.),
    mark: 38.,
    arrow: 19.,
    title_round: 18.,
    card: (158., 164.),
    cards: [12., 10.],
    card_gap: 10.,
    card_round: 16.,
    card_pad: [14., 13., 7.],
    card_name: Line(16.5, 22.),
    card_words: Line(13.5, 21.),
    card_day: Line(13., 20.),
    row: 52.,
    text: 17.,
    small: 15.,
    icon: 23.,
    gap: 14.,
    heading: Line(14., 44.),
    line: 17.,
    tool: (44., 20.),
    head_icon: 30.,
    head: Line(29., 42.),
    head_room: [14., 12.],
    tile: ((108., 158.), 5.),
    tile_name: Line(13., 18.),
    say: 17.,
};

/// An iPhone's.
pub(crate) const PHONE: Sizes = Sizes { piles: Some(piles::HAND), tabs: true, small: 14., heading: Line(15., 34.), ..FINGER };

/// A pointer's.
pub(crate) const POINTER: Sizes = Sizes {
    side: 20.,
    out: 10.,
    round: 8.,
    widest: 920.,
    two: 520.,
    low: false,
    piles: None,
    tabs: false,
    under: 6.,
    greet: Line(20., 34.),
    title: [7., 5., 8.],
    kept: Line(12.5, 17.),
    kept_icon: 14.,
    name: Line(26., 34.),
    mark: 30.,
    arrow: 15.,
    title_round: 12.,
    card: (150., 138.),
    cards: [10., 8.],
    card_gap: 12.,
    card_round: 12.,
    card_pad: [13., 11., 7.],
    card_name: Line(14., 19.),
    card_words: Line(12., 18.),
    card_day: Line(11.5, 17.),
    row: 34.,
    text: 13.,
    small: 12.,
    icon: 17.,
    gap: 10.,
    heading: Line(12., 34.),
    line: 13.,
    tool: (26., 16.),
    head_icon: 24.,
    head: Line(22., 34.),
    head_room: [18., 10.],
    tile: ((148., 172.), 8.),
    tile_name: Line(12., 17.),
    say: 16.,
};

/// A pointer's, in the main window.
/// A folder's heading, and the assets', stands on the line of the title's name.
pub(crate) const PILES: Sizes = Sizes { widest: 1320., piles: Some(WIDE), head_room: [MIDDLE - POINTER.head.1 / 2., 16.], ..POINTER };

/// The menu bar note's, whose card is small.
pub(crate) const SMALL: Sizes = Sizes {
    side: 12.,
    out: 8.,
    round: 7.,
    low: true,
    piles: Some(LITTLE),
    under: 4.,
    greet: Line(17., 28.),
    title: [5., 3., 6.],
    kept: Line(11., 15.),
    kept_icon: 12.,
    name: Line(20., 28.),
    mark: 24.,
    arrow: 13.,
    title_round: 10.,
    card: (112., 104.),
    cards: [6., 6.],
    card_gap: 8.,
    card_round: 10.,
    card_pad: [10., 9., 5.],
    card_name: Line(12.5, 16.),
    card_words: Line(11., 16.),
    card_day: Line(10.5, 15.),
    row: 28.,
    text: 12.,
    small: 10.5,
    icon: 15.,
    gap: 8.,
    heading: Line(11., 28.),
    line: 11.,
    tool: (22., 14.),
    head_icon: 19.,
    head: Line(17., 26.),
    head_room: [10., 6.],
    say: 14.,
    ..POINTER
};

impl Sizes {
    /// The sizes a name is written in: the vault's, a folder's over its own
    /// page, and a row's.
    pub fn name_px(&self) -> f32 {
        self.name.0
    }

    pub fn head_px(&self) -> f32 {
        self.head.0
    }

    pub fn text_px(&self) -> f32 {
        self.text
    }

    /// A file's under its mat.
    pub fn tile_px(&self) -> f32 {
        self.tile_name.0
    }

    fn title_h(&self) -> f32 {
        self.title.iter().sum::<f32>() + self.kept.1 + self.name.1
    }
}

/// Where the page's words stand: the page's width, the words' left edge and
/// room, how far a lit shape goes past them and how round it is, and whether
/// the page is an iPhone's, whose rows are the screen's whole width and whose
/// title row has the greeting and the way back.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Col {
    pub page: f32,
    pub left: f32,
    pub wide: f32,
    out: f32,
    round: f32,
    compact: bool,
}

/// The widest an iPhone's column is.
const COMPACT: f32 = 640.;

impl Col {
    pub fn of(page: f32, compact: bool, s: &Sizes) -> Self {
        let (room, most) = if compact { (page - 2. * s.side, COMPACT - 2. * s.side) } else { (page - 2. * (s.side + s.out), s.widest) };
        let wide = room.min(most).max(80.);
        let left = ((page - wide) / 2.).round();
        if compact { Self { page, left, wide, out: left, round: 0., compact } } else { Self { page, left, wide, out: s.out, round: s.round, compact } }
    }

    /// The same column in the middle of a page of another width.
    pub fn on(self, page: f32) -> Self {
        Self { page, left: ((page - self.wide) / 2.).round(), ..self }
    }

    /// How many rows stand side by side, the room between two, and how wide
    /// each is.
    fn rows(&self, s: &Sizes) -> (usize, f32, f32) {
        let gap = 2. * s.out + 8.;
        if self.compact || self.wide < s.two { (1, 0., self.wide) } else { (2, gap, ((self.wide - gap) / 2.).floor()) }
    }

    /// How many cards there is room for, how wide each is and how far apart: a row that
    /// goes sideways on an iPhone, elsewhere as many as fill the column.
    fn cards(&self, s: &Sizes) -> (usize, f32, f32) {
        if self.compact {
            return (LAST, s.card.0, s.card_gap);
        }
        // A little wider than an iPhone's, which are cut by the screen's edge.
        let least = s.card.0 * 1.045;
        let n = (((self.wide + s.card_gap) / (least + s.card_gap)) as usize).clamp(2, LAST);
        let each = ((self.wide - (n - 1) as f32 * s.card_gap) / n as f32).floor();
        // What whole points leave over is in the gaps, so the last ends where
        // the column does.
        (n, each, (self.wide - n as f32 * each) / (n - 1) as f32)
    }

    /// How tall the garden stands.
    pub fn garden(&self, s: &Sizes) -> f32 {
        garden::tall(garden::across(self.page), s.low)
    }
}

// -- what the disk says of the notes ------------------------------------------

/// A note on a card, and when it was written.
#[derive(Clone, PartialEq, Debug)]
struct Last {
    path: PathBuf,
    at: SystemTime,
}

/// What the disk says of a vault's notes: when each was last written, and the
/// last few with their words.
#[derive(Clone, Default, PartialEq)]
pub(crate) struct Read {
    times: HashMap<PathBuf, SystemTime>,
    /// All of them, those written last first.
    last: Vec<Last>,
    /// The note written last in each folder, at any depth.
    newest: HashMap<PathBuf, PathBuf>,
}

impl Read {
    /// Read anew: all of `notes`, or those of `only` on what was read before.
    fn of(notes: &[PathBuf], was: Option<&Read>, only: Option<&[PathBuf]>) -> Self {
        let written = |p: &PathBuf| std::fs::metadata(p).and_then(|m| m.modified()).ok();
        let times: HashMap<PathBuf, SystemTime> = match (was, only) {
            (Some(was), Some(only)) => {
                let mut times = was.times.clone();
                for path in only {
                    match written(path) {
                        Some(at) => times.insert(path.clone(), at),
                        None => times.remove(path),
                    };
                }
                times
            }
            _ => notes.iter().filter_map(|p| Some((p.clone(), written(p)?))).collect(),
        };
        let mut newest: Vec<(&PathBuf, SystemTime)> = times.iter().map(|(p, at)| (p, *at)).collect();
        // The newest first; of one time, by name, so none change places.
        let order = |a: &(&PathBuf, SystemTime), b: &(&PathBuf, SystemTime)| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0));
        newest.sort_unstable_by(order);
        let last = newest
            .into_iter()
            .map(|(path, at)| {
                Last { path: path.clone(), at }
            })
            .collect();
        let mut top: HashMap<&Path, (&PathBuf, SystemTime)> = HashMap::new();
        for (path, at) in &times {
            for folder in path.ancestors().skip(1) {
                top.entry(folder).and_modify(|had| if order(&(path, *at), had).is_lt() { *had = (path, *at) }).or_insert((path, *at));
            }
        }
        let newest = top.into_iter().map(|(folder, (note, _))| (folder.to_path_buf(), note.clone())).collect();
        Self { last, newest, times }
    }
}

/// Every note of a tree.
fn notes_of(entry: &Entry, out: &mut Vec<PathBuf>) {
    for c in &entry.children {
        if c.dir { notes_of(c, out) } else { out.push(c.path.clone()) }
    }
}

/// What was read of each vault shown, so going back to one shows it at once,
/// and the reading under way.
#[derive(Default)]
pub(crate) struct Reads {
    kept: HashMap<PathBuf, Arc<Read>>,
    /// Whether the reading under way is of the whole vault: a part asked for
    /// meanwhile is read with it.
    under_way: Option<Task<()>>,
    whole: bool,
}

impl Reads {
    pub fn of(&self, root: &Path) -> Option<Arc<Read>> {
        self.kept.get(root).cloned()
    }

    /// When a vault's notes were written and the last few's words, read off
    /// the window's thread: all of them, or only those just written. `mine`
    /// is where the view keeps this.
    pub fn read<V: 'static>(&mut self, tree: &Entry, only: Option<Vec<PathBuf>>, mine: fn(&mut V) -> &mut Reads, cx: &mut Context<V>) {
        let root = tree.path.clone();
        let was = self.kept.get(&root).cloned();
        let only = only.filter(|_| was.is_some() && !(self.whole && self.under_way.is_some()));
        let mut notes = Vec::new();
        if only.is_none() {
            notes_of(tree, &mut notes);
        }
        self.whole = only.is_none();
        let from = was.clone();
        let work = cx.background_spawn(async move { Read::of(&notes, from.as_deref(), only.as_deref()) });
        self.under_way = Some(cx.spawn(async move |this, cx| {
            let read = work.await;
            let _ = this.update(cx, |v, cx| {
                let reads = mine(v);
                reads.whole = false;
                if was.as_deref() != Some(&read) {
                    reads.kept.insert(root, Arc::new(read));
                    cx.notify();
                }
            });
        }));
    }
}

/// How long one page takes to slide over another.
pub(super) const TURN: Duration = Duration::from_millis(340);

/// Which page of a vault shows in a window, and where each was left, between
/// draws.
#[derive(Default)]
pub(crate) struct Page {
    /// The folder shown, none the vault's own page; the one it was turned
    /// from, and when.
    at: RefCell<Option<PathBuf>>,
    was: RefCell<Option<PathBuf>>,
    over: RefCell<Option<PathBuf>>,
    turned: Cell<Option<Instant>>,
    /// How much of the way a finger had already taken it, and how far one has
    /// it now on the way back (`home.rs`).
    from: Cell<f32>,
    pull: Cell<Option<f32>>,
    /// The categories of the assets open.
    folds: Folds,
    /// Where each page stands, so the way back is to where it was left.
    scrolls: RefCell<HashMap<Option<PathBuf>, ScrollHandle>>,
    /// Whether what is dragged is over a folder's row in the frame being drawn.
    on_row: Rc<Cell<bool>>,
    /// The cards' row, where it goes sideways.
    cards: ScrollHandle,
    /// Which of an iPhone's three shows, whether the page has them, where
    /// each was left, where the title and the names stood when last drawn,
    /// and the assets as last laid (`pages.rs`).
    tab: Cell<Tab>,
    tabbed: Cell<bool>,
    tabs: [ScrollHandle; 3],
    title_y: Cell<f32>,
    /// Where the greeting's line stands on a Mac's page (`piles.rs`).
    row_y: Cell<f32>,
    head_tall: Cell<f32>,
    gallery: RefCell<pages::Laid>,
    /// How many notes each folder drawn holds at any depth, counted once a
    /// tree (`tree_changed`).
    counts: RefCell<HashMap<PathBuf, usize>>,
    /// Each page's folders and notes, those written last first, for what was
    /// read of the vault then.
    orders: RefCell<HashMap<Option<PathBuf>, (usize, Order)>>,
}

/// The folders of a page and its notes, by their places in the tree.
type Order = Rc<(Vec<usize>, Vec<usize>)>;

impl Page {
    /// As it was left: which of an iPhone's three pages showed.
    pub fn left_at(tab: Tab) -> Self {
        Self { tab: Cell::new(tab), ..Self::default() }
    }

    /// A folder's page, or the vault's own.
    pub fn go(&self, to: Option<PathBuf>) {
        // One gone into stands at its top.
        if to.is_some() && !self.at.borrow().as_ref().is_some_and(|a| to.as_ref().is_some_and(|t| a.starts_with(t))) {
            self.scrolls.borrow_mut().remove(&to);
        }
        let was = self.at.replace(to);
        self.was.replace(was);
        self.from.set(0.);
        self.turned.set(Some(Instant::now()));
    }

    /// The page being left while one turns to another, and how far the turn
    /// has come: by its own clock, or by the finger that pulls it back.
    pub(super) fn turn(&self) -> Option<(Option<PathBuf>, f32)> {
        if let Some(pulled) = self.pull.get() {
            // As the page over this one was gone into, not all the way.
            return Some((self.up(), 1. - pulled));
        }
        let (t, moving) = crate::widgets::run(self.turned.get()?, TURN);
        if !moving {
            self.turned.set(None);
            return None;
        }
        Some((self.was.borrow().clone(), self.from.get() + (1. - self.from.get()) * t))
    }

    /// The page the folder shown is in; none for the vault's own.
    pub(crate) fn up(&self) -> Option<PathBuf> {
        self.over.borrow().clone()
    }

    /// The page over the one shown, told as each frame is built.
    pub(super) fn set_up(&self, up: Option<PathBuf>) {
        self.over.replace(up);
    }

    /// A finger has the page shown so far on its way back, 0 to 1.
    pub(super) fn pull(&self, to: f32) {
        self.pull.set(Some(to));
    }

    /// Where the greeting's line stands on a Mac's page, as it was last drawn.
    pub fn row_y(&self) -> f32 {
        self.row_y.get()
    }

    pub(super) fn pulled(&self) -> bool {
        self.pull.get().is_some()
    }

    /// The finger lets it go: on to the page over it, or back in its place,
    /// from where the finger had got.
    pub(super) fn let_go(&self, back: bool) {
        let Some(pulled) = self.pull.take() else { return };
        let up = self.up();
        if back {
            self.go(up);
            self.from.set(pulled);
        } else {
            self.was.replace(up);
            self.from.set(1. - pulled);
            self.turned.set(Some(Instant::now()));
        }
    }

    /// A category of the assets opened or shut, and how far its files are out.
    pub(super) fn fold(&self, vault: &Path, of: Shelf) -> (bool, f32) {
        self.folds.at(vault, of)
    }

    pub(super) fn open_fold(&self, vault: &Path, of: Shelf) {
        self.folds.open(vault, of);
    }

    pub(super) fn turn_fold(&self, vault: &Path, of: Shelf) {
        self.folds.turn(vault, of);
    }

    /// Back to the vault's own page, where it is not the one shown.
    pub fn go_top(&self) {
        if self.at.borrow().is_some() {
            self.go(None);
        }
    }

    /// The folder shown, where a note made from the page goes.
    pub fn folder(&self) -> Option<PathBuf> {
        self.at.borrow().clone()
    }

    /// Files and folders renamed or moved.
    pub fn follow(&self, moves: &[(PathBuf, PathBuf)]) {
        let to = self.at.borrow().as_ref().map(|p| vault::moved_path(p, moves));
        self.at.replace(to);
        self.was.replace(None);
        self.turned.set(None);
        self.tree_changed();
    }

    /// Whether the vault's own page is an iPhone's three.
    pub fn has_tabs(&self, has: bool) {
        self.tabbed.set(has);
    }

    pub(super) fn scroll(&self, of: &Option<PathBuf>) -> ScrollHandle {
        if of.is_none() && self.tabbed.get() {
            return self.tabs[self.tab.get() as usize].clone();
        }
        self.scrolls.borrow_mut().entry(of.clone()).or_default().clone()
    }

    /// The tree read anew: what was counted of it is counted again.
    pub(crate) fn tree_changed(&self) {
        self.counts.borrow_mut().clear();
        self.orders.borrow_mut().clear();
    }

    fn order(&self, at: &Option<PathBuf>, read: Option<&Arc<Read>>, folds: &[Entry], files: &[Entry]) -> Order {
        let of = read.map_or(0, |r| Arc::as_ptr(r) as usize);
        if let Some((was, order)) = self.orders.borrow().get(at) {
            if *was == of && (order.0.len(), order.1.len()) == (folds.len(), files.len()) {
                return order.clone();
            }
        }
        let by = |all: &[Entry], at: &dyn Fn(&Entry) -> Option<SystemTime>| {
            let when: Vec<Option<SystemTime>> = all.iter().map(at).collect();
            let mut order: Vec<usize> = (0..all.len()).collect();
            // Of one time, or none, as the tree has them.
            order.sort_by(|a, b| when[*b].cmp(&when[*a]));
            order
        };
        let written = |path: &Path| read.and_then(|r| r.times.get(path)).copied();
        let order = Rc::new((by(folds, &|e| read.and_then(|r| r.newest.get(&e.path)).and_then(|n| written(n))), by(files, &|e| written(&e.path))));
        self.orders.borrow_mut().insert(at.clone(), (of, order.clone()));
        order
    }

    /// How many notes a folder holds, at any depth.
    fn holds(&self, of: &Entry) -> usize {
        *self.counts.borrow_mut().entry(of.path.clone()).or_insert_with(|| notes_in(of))
    }
}

/// The entry at `path`, found down the folders that lead to it.
pub(super) fn entry_at<'a>(tree: &'a Entry, path: &Path) -> Option<&'a Entry> {
    if tree.path == path {
        return Some(tree);
    }
    tree.children.iter().filter(|c| c.dir && path.starts_with(&c.path)).find_map(|c| entry_at(c, path))
}

/// The page to show for the one asked: itself while its folder is there,
/// else the nearest one over it that is, else the vault's own.
pub(super) fn standing(tree: &Entry, at: Option<PathBuf>) -> Option<PathBuf> {
    let mut at = at?;
    while at != tree.path {
        if entry_at(tree, &at).is_some() {
            return Some(at);
        }
        if !at.pop() {
            break;
        }
    }
    None
}

/// How many notes there are in a folder, at any depth.
pub(super) fn notes_in(entry: &Entry) -> usize {
    entry.children.iter().map(|c| if c.dir { notes_in(c) } else { 1 }).sum()
}

// -- where everything stands --------------------------------------------------

/// A piece of the page that is one line of it.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Piece {
    Garden,
    Greeting,
    Title,
    /// The cards' row, the room round it with it.
    Cards,
    /// A folder's own heading.
    Head,
    Folders,
    Notes,
    /// Between two lists, where the second has no heading.
    Rule,
    /// What an empty vault says.
    Nothing,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Card,
    Folder,
    Note,
    /// The assets' own row, the last of the vault's page.
    Assets,
}

/// Rows of one height, or cards: where the first stands, how wide each is, how
/// many are side by side and how far apart.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Run {
    of: Kind,
    x: f32,
    y: f32,
    each: f32,
    tall: f32,
    across: usize,
    apart: f32,
    count: usize,
}

impl Run {
    fn place(&self, ix: usize) -> (f32, f32) {
        (self.x + ((ix % self.across) as f32 * (self.each + self.apart)).round(), self.y + (ix / self.across) as f32 * self.tall)
    }

    fn end(&self) -> f32 {
        self.y + self.count.div_ceil(self.across) as f32 * self.tall
    }

    /// Those that reach between two heights of the page.
    fn seen(&self, from: f32, to: f32) -> Range<usize> {
        let line = |y: f32| ((y - self.y) / self.tall).max(0.);
        let first = (line(from).floor() as usize * self.across).min(self.count);
        first..(line(to).ceil() as usize * self.across).clamp(first, self.count)
    }
}

/// A page as it stands: its pieces, each with its top and its height, its
/// rows, and how tall it is.
#[derive(Default)]
struct Laid {
    pieces: Vec<(Piece, f32, f32)>,
    runs: Vec<Run>,
    tall: f32,
}

/// What a page holds, for `lay`.
#[derive(Clone, Copy)]
struct Holds {
    /// The vault's own page, which ends with the assets.
    top: bool,
    assets: bool,
    folders: usize,
    notes: usize,
    /// How many notes are on cards: none before they have been read, when
    /// their room is kept.
    cards: Option<usize>,
    /// Whether the greeting has a line of its own.
    greets: bool,
}

/// Whether the folders stand beside the notes. Two lists of about one length
/// do, or two short ones; where one is far longer, the other's side of the
/// page would be bare for as long as the page scrolls, and each has the whole
/// width, one under the other.
fn beside(folders: usize, notes: usize) -> bool {
    let (less, more) = (folders.min(notes), folders.max(notes));
    less > 0 && (more <= 12 || more <= 2 * less)
}

fn lay(h: Holds, col: &Col, s: &Sizes) -> Laid {
    let mut out = Laid::default();
    let mut y = 0.;
    let put = |out: &mut Laid, piece: Piece, y: &mut f32, tall: f32| {
        out.pieces.push((piece, *y, tall));
        *y += tall;
    };
    if h.top {
        put(&mut out, Piece::Garden, &mut y, col.garden(s));
        y += s.under;
        if h.greets {
            put(&mut out, Piece::Greeting, &mut y, s.greet.1);
        }
        put(&mut out, Piece::Title, &mut y, s.title_h());
        if h.cards == Some(0) {
            y += 6.;
        } else {
            let (n, each, apart) = col.cards(s);
            out.runs.push(Run { of: Kind::Card, x: col.left, y: y + s.cards[0], each, tall: s.card.1, across: LAST, apart, count: h.cards.unwrap_or(0).min(n) });
            put(&mut out, Piece::Cards, &mut y, s.cards[0] + s.card.1 + s.cards[1]);
        }
    } else {
        y += s.head_room[0];
        put(&mut out, Piece::Head, &mut y, s.head.1);
        y += s.head_room[1];
    }
    let folders = h.folders;
    let (across, apart, each) = col.rows(s);
    let run = |of: Kind, x: f32, y: f32, across: usize, count: usize| Run { of, x, y, each, tall: s.row, across, apart, count };
    // One alone has the whole line, what stands at its end with the rest's.
    let spread = |of: Kind, y: f32, count: usize| if count == 1 { Run { each: col.wide, ..run(of, col.left, y, 1, 1) } } else { run(of, col.left, y, across, count) };
    if across == 2 && beside(h.folders, h.notes) {
        if h.top {
            out.pieces.push((Piece::Notes, y, s.heading.1));
            put(&mut out, Piece::Folders, &mut y, s.heading.1);
        }
        let (left, right) = (run(Kind::Folder, col.left, y, 1, folders), run(Kind::Note, col.left + each + apart, y, 1, h.notes));
        y = left.end().max(right.end());
        out.runs.extend([left, right]);
    } else {
        if h.top {
            put(&mut out, Piece::Folders, &mut y, s.heading.1);
        }
        let first = spread(Kind::Folder, y, folders);
        y = first.end();
        if folders > 0 && h.notes > 0 {
            put(&mut out, Piece::Rule, &mut y, s.line);
        }
        let rest = spread(Kind::Note, y, h.notes);
        y = rest.end();
        out.runs.extend([first, rest]);
    }
    if h.top && h.assets {
        if h.folders + h.notes > 0 {
            put(&mut out, Piece::Rule, &mut y, s.line);
        }
        let last = spread(Kind::Assets, y, 1);
        y = last.end();
        out.runs.push(last);
    }
    if h.top && h.folders + h.notes == 0 {
        y += s.row * 0.77;
        put(&mut out, Piece::Nothing, &mut y, s.row * 0.77);
    }
    out.tall = y;
    out
}

// -- drawing it ---------------------------------------------------------------

/// What the page asks of the window it is in.
#[derive(Clone)]
pub(crate) enum Ask {
    /// A note or a file opened.
    Open(PathBuf),
    /// A folder's page, or the vault's own.
    Go(Option<PathBuf>),
    /// The page over the one showing.
    Back,
    /// A category of the assets opened or shut.
    Fold(Shelf),
    /// The list of the vaults, or it put away.
    Vaults,
    VaultMenu(Point<Pixels>),
    /// The menu of a note, a folder or a file.
    Menu(PathBuf, Point<Pixels>),
    NewFolder,
    /// Rows let go on a folder, and files from another app.
    Moved(TreeDrag, PathBuf),
    Brought(Vec<PathBuf>, PathBuf),
}

pub(crate) type Asked = Rc<dyn Fn(Ask, &mut Window, &mut App)>;

/// What a vault's page is drawn from.
pub(crate) struct Front<'a> {
    /// Which window it is in: a light under the pointer is one window's.
    pub key: &'static str,
    /// The vault, none before there is one.
    pub tree: Option<&'a Entry>,
    /// Where the vault is kept, its icon and its name.
    pub kept: Option<(SharedString, SharedString)>,
    pub read: Option<Arc<Read>>,
    /// The vault's assets in their categories, how many there are and whether
    /// they have been listed yet; none where the notes are shown alone.
    pub assets: Option<(Listed<'a>, usize, bool)>,
    /// How tall each picture among them is by its width, where that is known,
    /// and which reading of them this is.
    pub shapes: (&'a HashMap<PathBuf, f32>, usize),
    /// The names of an iPhone's three, drawn by the window whose they are.
    pub tabs: RefCell<Option<AnyElement>>,
    /// A picture that is a drawing (SVG), whole in a box of this width and height.
    pub drawing: Option<&'a dyn Fn(&Path, f32, f32) -> AnyElement>,
    /// Whom the page greets, where no title row does.
    pub greeting: Option<String>,
    pub page: &'a Rc<Page>,
    pub look: &'a Look,
    pub fig: &'a Rc<RefCell<Fig>>,
    pub s: Sizes,
    pub col: Col,
    /// How tall the window is.
    pub tall: f32,
    pub ground: Hsla,
    /// The page's own corners.
    pub round: Corners<Pixels>,
    /// What floats over the page's foot takes this much of it, and how tall
    /// the page's fade behind that is.
    pub foot: f32,
    pub fade: f32,
    /// What of the vault shows nothing of its contents here.
    pub covers: crate::folder_look::Covers,
    /// What a menu is open on, where the keys stand (a card, or a row), and
    /// the note on its way from iCloud.
    pub pressed: Option<PathBuf>,
    pub stands: Option<(bool, PathBuf)>,
    pub coming: Option<PathBuf>,
    /// A name being written where it stands.
    pub naming: RefCell<Option<(PathBuf, AnyElement)>>,
    /// What was read for the sheets and drawn of the assets, where there are
    /// any, and how wide what stands at the other end of the title's line is.
    pub faces: Option<&'a RefCell<Faces>>,
    pub tools: f32,
    /// What a row dragged carries, where rows are dragged.
    pub drags: Option<&'a dyn Fn(&Path) -> TreeDrag>,
    /// Where the title was last drawn, for the list that drops from it, and
    /// where the row being named begins in its page and how tall it is.
    pub title_at: Rc<Cell<Bounds<Pixels>>>,
    pub named: &'a Cell<Option<(f32, f32)>>,
    pub scrollers: &'a Scrollers,
    pub view: EntityId,
    pub on: Asked,
}

impl Front<'_> {
    fn root(&self) -> Option<&Path> {
        self.tree.map(|t| t.path.as_path())
    }

    fn assets_dir(&self) -> Option<PathBuf> {
        self.assets.as_ref().and(self.root()).map(vault::assets)
    }

    /// The page the window has turned to, and the one it is leaving while it
    /// turns.
    pub fn render(&self, window: &mut Window, cx: &mut App) -> AnyElement {
        let theme = cx.theme().clone();
        let held = div().size_full().relative().overflow_hidden().corner_radii(self.round).bg(self.ground);
        let Some(tree) = self.tree else { return held.into_any_element() };
        let assets = self.assets_dir();
        let stands = |of: Option<PathBuf>| if of.is_some() && of == assets { of } else { standing(tree, of) };
        let at = stands(self.page.folder());
        self.page.set_up(at.as_ref().filter(|a| Some(*a) != assets.as_ref()).and_then(|a| a.parent()).filter(|p| *p != tree.path).map(Path::to_path_buf));
        self.named.set(None);
        let turn = self.page.turn().map(|(was, t)| (stands(was), t)).filter(|(was, _)| *was != at);
        let Some((was, t)) = turn else {
            let into = at.as_ref().filter(|a| Some(*a) != assets.as_ref()).unwrap_or(&tree.path).clone();
            return self.takes(held, into).child(self.page(&at, true, window, cx)).children(self.edge(&theme)).into_any_element();
        };
        // The deeper of the two is over the other, and the one under it goes
        // a little of the way: both whole, since what moves does not fade.
        let into = at.as_ref().is_some_and(|a| was.as_ref().is_none_or(|w| a.starts_with(w)));
        let (over, under, out) = if into { (&at, &was, 1. - t) } else { (&was, &at, t) };
        let under = self.page(under, !into, window, cx);
        let over = self.page(over, into, window, cx);
        let w = self.col.page;
        held.child(div().absolute().top_0().left(px((-0.3 * w * (1. - out)).round())).w(px(w)).h_full().child(under))
            .child(div().absolute().top_0().left(px((w * out).round())).w(px(w)).h_full().corner_radii(self.round).bg(self.ground).child(over).child(div().absolute().top_0().bottom(self.round.bottom_left).left(px(-1.)).w(px(1.)).bg(theme.border)))
            .when(!self.page.pulled(), |d| d.child(crate::widgets::next_frame()))
            .into_any_element()
    }

    /// Files from another app let go on the page, and rows from the sidebar, go
    /// in the folder showing. A folder's row under them has them first.
    fn takes(&self, page: Div, into: PathBuf) -> Div {
        if self.drags.is_none() {
            return page;
        }
        self.page.on_row.set(false);
        let (brought, moved, to) = (self.on.clone(), self.on.clone(), into.clone());
        page.on_drop(move |paths: &ExternalPaths, window, cx| brought(Ask::Brought(paths.paths().to_vec(), to.clone()), window, cx)).on_drop(move |drag: &TreeDrag, window, cx| moved(Ask::Moved(drag.clone(), into.clone()), window, cx))
    }

    /// The page's edge in the accent while files from another app are over it,
    /// and on no folder's row, which is lit itself.
    fn edge(&self, theme: &Theme) -> Option<AnyElement> {
        self.drags?;
        let (edge, on_row) = (theme.primary, self.page.on_row.clone());
        Some(div().absolute().inset(px(6.)).rounded(px(8.)).border_2().border_color(gpui::transparent_black()).drag_over::<ExternalPaths>(move |d, _, _, _| if on_row.get() { d } else { d.border_color(edge) }).into_any_element())
    }

    fn page(&self, at: &Option<PathBuf>, shows: bool, window: &mut Window, cx: &mut App) -> AnyElement {
        if at.is_some() && *at == self.assets_dir() { self.assets_page(shows, cx) } else { self.notes_page(at, shows, window, cx) }
    }

    /// The vault's own page, or a folder's.
    fn notes_page(&self, at: &Option<PathBuf>, shows: bool, window: &mut Window, cx: &mut App) -> AnyElement {
        let Some(tree) = self.tree else { return div().into_any_element() };
        if self.s.tabs && at.is_none() {
            return self.tabs_page(shows, window, cx);
        }
        if self.s.piles.is_some() {
            return self.piles_page(at, shows, window, cx);
        }
        let theme = cx.theme().clone();
        let (s, col) = (&self.s, &self.col);
        let scroll = self.page.scroll(at);
        if shows {
            self.scrollers.name(&scroll);
        }
        let entry = at.as_ref().and_then(|p| entry_at(tree, p)).unwrap_or(tree);
        let (folds, files) = parted(entry);
        let laid = lay(self.holds(at.is_none(), folds.len(), files.len()), col, s);
        if shows {
            self.keep_named(&laid, folds, files);
        }
        let sight = Sight::of(&scroll);
        let mut out: Vec<AnyElement> = Vec::new();
        for (piece, y, tall) in laid.pieces.iter().copied().filter(|(_, y, tall)| sight.sees(*y, *tall)) {
            let drawn = match piece {
                Piece::Garden => self.garden(&theme),
                Piece::Greeting => self.greeting_line(&theme),
                Piece::Title => self.title(shows, window, cx),
                Piece::Cards => self.cards(&laid, shows, cx),
                Piece::Head => {
                    let p = at.as_deref().unwrap_or(&tree.path);
                    self.head(p, folder_icon(p, s.head_icon, &theme, cx), vault_name(p), true, shows, &theme)
                }
                Piece::Folders => self.heading(col.left, if laid.pieces.iter().any(|p| p.0 == Piece::Notes) { col.rows(s).2 } else { col.wide }, t("Folders"), true, &theme),
                Piece::Notes => laid.runs.iter().find(|r| r.of == Kind::Note).map_or_else(|| div().into_any_element(), |r| self.heading(r.x, r.each, t("Notes"), false, &theme)),
                Piece::Rule => div().absolute().left(px(col.left)).w(px(col.wide)).top(px(((tall - 1.) / 2.).floor())).h(px(1.)).bg(rule(&theme)).into_any_element(),
                Piece::Nothing => div().absolute().left_0().w_full().flex().justify_center().child(self.says(t("Folders and notes go here…"), &theme)).into_any_element(),
            };
            out.push(div().absolute().left_0().w_full().top(px(y)).h(px(tall)).child(drawn).into_any_element());
        }
        for run in laid.runs.iter().filter(|r| r.of != Kind::Card) {
            for ix in run.seen(sight.from, sight.to) {
                let (x, y) = run.place(ix);
                let end = |words: String| (!words.is_empty()).then(|| words.into());
                let row = match (run.of, folds.get(ix)) {
                    (Kind::Folder, Some(f)) => Row { path: &f.path, icon: Some(folder_icon(&f.path, s.icon, &theme, cx)), name: f.name.clone().into(), end: end(self.page.holds(f).to_string()), press: Ask::Go(Some(f.path.clone())), into: Some(&f.path), carried: true },
                    (Kind::Assets, _) => {
                        let Some(dir) = self.assets_dir() else { continue };
                        let icon = Icon::default().path("icons/image.svg").with_size(px(s.icon)).flex_shrink_0().text_color(theme.muted_foreground).into_any_element();
                        let holds = self.assets.as_ref().map_or(0, |a| a.1);
                        out.push(self.row(Row { path: &dir, icon: Some(icon), name: t("Assets").into(), end: end(holds.to_string()), press: Ask::Go(Some(dir.clone())), into: None, carried: false }, (x, y, run.each), run.tall, false, shows, &theme));
                        continue;
                    }
                    _ => {
                        let f = &files[ix];
                        let day = self.read.as_ref().and_then(|r| r.times.get(&f.path)).map(|at| crate::i18n::day(*at)).unwrap_or_default();
                        Row { path: &f.path, icon: None, name: vault::title(&f.path).into(), end: end(day), press: Ask::Open(f.path.clone()), into: None, carried: true }
                    }
                };
                out.push(self.row(row, (x, y, run.each), run.tall, true, shows, &theme));
            }
        }
        self.stand(at.as_deref().unwrap_or(&tree.path), out, laid.tall, &scroll, at.is_some())
    }

    fn holds(&self, top: bool, folders: usize, notes: usize) -> Holds {
        let cards = match &self.read {
            Some(read) => Some(read.last.len()),
            None => (!self.tree.is_some_and(any_note)).then_some(0),
        };
        Holds { top, assets: self.assets.is_some(), folders, notes, cards, greets: self.greeting.is_some() && self.col.rows(&self.s).0 == 1 }
    }

    /// Where the row being named stands in its page, for the page to keep it
    /// in sight, in the page's own height.
    fn keep_named(&self, laid: &Laid, folds: &[Entry], files: &[Entry]) {
        let naming = self.naming.borrow();
        let Some((path, _)) = naming.as_ref() else { return };
        for (of, all) in [(Kind::Folder, folds), (Kind::Note, files)] {
            if let (Some(ix), Some(run)) = (all.iter().position(|e| e.path == *path), laid.runs.iter().find(|r| r.of == of)) {
                self.named.set(Some((run.place(ix).1, run.tall)));
            }
        }
    }

    /// The assets' page: every file there is, as it looks, under the name of its
    /// category, which puts its files away and brings them back.
    fn assets_page(&self, shows: bool, cx: &mut App) -> AnyElement {
        let (Some(tree), Some((shelves, _, listed)), Some(dir)) = (self.tree, self.assets, self.assets_dir()) else { return div().into_any_element() };
        let theme = cx.theme().clone();
        let s = &self.s;
        let scroll = self.page.scroll(&Some(dir.clone()));
        if shows {
            self.scrollers.name(&scroll);
        }
        let sight = Sight::of(&scroll);
        let mut out: Vec<AnyElement> = Vec::new();
        let icon = Icon::default().path("icons/image.svg").with_size(px(s.head_icon)).flex_shrink_0().text_color(theme.muted_foreground).into_any_element();
        out.push(div().absolute().left_0().w_full().top(px(s.head_room[0])).h(px(s.head.1)).child(self.head(&dir, icon, t("Assets").into(), false, shows, &theme)).into_any_element());
        let mut moving = false;
        let shelf_runs = shelf_runs(&tree.path, shelves, self.page, &self.col, s);
        // The one being named, wherever on the page it stands, for it to be brought in sight.
        if let Some((path, _)) = self.naming.borrow().as_ref().filter(|_| shows) {
            let at = shelves.iter().zip(&shelf_runs).find_map(|((_, files), (_, run, ..))| files.iter().position(|(p, _)| p == path).map(|ix| (run.place(ix).1, run.tall)));
            self.named.set(at);
        }
        for ((shelf, files), (y, run, open, t)) in shelves.iter().zip(&shelf_runs) {
            if sight.sees(*y, s.row) {
                out.push(div().absolute().left_0().w_full().top(px(*y)).h(px(s.row)).child(self.shelf(&tree.path, *shelf, *open, files.len(), &theme)).into_any_element());
            }
            if *t == 0. {
                continue;
            }
            moving |= *t < 1.;
            // As much of its files as the fold has let out.
            let tall = ((run.end() - run.y) * t).round();
            let mut inside = div().absolute().left_0().w_full().top(px(run.y)).h(px(tall)).overflow_hidden();
            for ix in run.seen(sight.from, sight.to.min(run.y + tall)) {
                let (path, of) = &files[ix];
                let (x, y) = run.place(ix);
                inside = inside.child(self.tile(path, *of, (x, y - run.y), (run.each, run.tall), shows, &theme));
            }
            out.push(inside.into_any_element());
        }
        let mut tall = shelf_runs.last().map_or(s.head_room[0] + s.head.1 + s.head_room[1], |(_, run, _, t)| run.y + (run.end() - run.y) * t);
        if listed && shelves.is_empty() {
            tall += s.row * 0.77;
            out.push(div().absolute().left_0().w_full().top(px(tall)).h(px(s.row * 0.77)).flex().justify_center().child(self.says(t("Pictures and files go here…"), &theme)).into_any_element());
            tall += s.row * 0.77;
        }
        let page = self.stand(&dir, out, tall, &scroll, true);
        if moving { div().size_full().child(page).child(crate::widgets::next_frame()).into_any_element() } else { page }
    }

    /// A page as it stands: its scroller, the fades at its top and its foot,
    /// and its bar, but on an iPhone's own page of a vault, whose cards run to
    /// the screen's edge, where the bar would lie on them.
    fn stand(&self, of: &Path, out: Vec<AnyElement>, tall: f32, scroll: &ScrollHandle, folder: bool) -> AnyElement {
        self.stand_under(of, out, tall, scroll, folder, 0.)
    }

    /// The same under something that stays at its top, so tall.
    fn stand_under(&self, of: &Path, out: Vec<AnyElement>, tall: f32, scroll: &ScrollHandle, folder: bool, top: f32) -> AnyElement {
        let name: SharedString = format!("{}-page-{}", self.key, of.display()).into();
        div()
            .size_full()
            .relative()
            .child(div().id(ElementId::Name(name)).size_full().relative().top(self.scrollers.stretches.of(scroll)).overflow_y_scroll().track_scroll(scroll).child(div().relative().w_full().h(px(tall + self.foot + self.s.row / 2.)).children(out)))
            .child(div().absolute().left_0().right_0().top(px(top)).h(px(0.)).child(edge_fade(scroll, self.ground, true, px(0.))))
            .child(self.fades())
            // With nothing over the foot (the keyboard out) what is cut there fades
            // as at any edge; an iPhone's page goes on under its keyboard.
            .when(self.fade == 0. && !self.col.compact, |d| d.child(edge_fade(scroll, self.ground, false, px(0.))))
            .when(folder || !self.col.compact, |d| d.child(div().absolute().left_0().right_0().top(px(8.)).bottom(px(self.foot + 8.)).vertical_scrollbar(scroll)))
            .into_any_element()
    }

    /// The page gone under what floats over its foot, so no row is read
    /// through or beside it, and none answers the pointer there.
    fn fades(&self) -> impl IntoElement {
        let ground = self.ground;
        let corners = Corners { top_left: px(0.), top_right: px(0.), ..self.round };
        div().absolute().left_0().right_0().bottom_0().h(px(self.fade)).child(div().absolute().left_0().right_0().bottom_0().h(relative(0.58)).corner_radii(corners).bg(ground).block_mouse_except_scroll()).child(div().absolute().left_0().right_0().top_0().h(relative(0.42)).bg(linear_gradient(180., linear_color_stop(ground.opacity(0.), 0.), linear_color_stop(ground, 1.))))
    }

    fn garden(&self, theme: &Theme) -> AnyElement {
        garden::garden(self.fig, self.col.page, self.s.low, self.ground, theme, self.view).into_any_element()
    }

    fn greeting_line(&self, theme: &Theme) -> AnyElement {
        let Line(size, line) = self.s.greet;
        let words = self.greeting.clone().unwrap_or_default();
        div().absolute().left(px(self.col.left)).w(px(self.col.wide)).text_size(px(size)).line_height(px(line)).truncate().child(self.look.styled(words, theme.foreground)).into_any_element()
    }

    /// Where the vault is kept over its name, one button: the list of the
    /// vaults. A right click, or a finger held, is the vault's menu, whose
    /// Rename writes the name where it stands. Whom the page greets stands at
    /// the other end of a wide page's line.
    fn title(&self, shows: bool, window: &mut Window, cx: &mut App) -> AnyElement {
        let theme = cx.theme().clone();
        let (s, col, muted) = (&self.s, &self.col, theme.muted_foreground);
        let root = self.root();
        let name: SharedString = root.map_or_else(|| "Onyx".into(), |r| vault_name(r).into());
        let mark = root.map(|r| vault_badge(r, &name, s.mark, &theme, cx));
        let field = root.filter(|_| shows).and_then(|r| self.field(r));
        let writing = field.is_some();
        let place = self.title_at.clone();
        let light = format!("{}-title", self.key);
        let full = col.compact || writing;
        let greets = self.greeting.clone().filter(|_| s.piles.is_none() && col.rows(s).0 == 2).map(|words| {
            let room = col.wide * 0.45;
            let long = words_w(self.look, &words, s.greet.0, window);
            let size = (s.greet.0 * (room / long).min(1.)).max(13.);
            (long.min(room), div().absolute().right(px(col.page - col.left - col.wide)).bottom(px(s.title[2])).h(px(s.name.1)).max_w(px(room)).text_size(px(size)).line_height(px(s.name.1)).truncate().child(self.look.styled(words, theme.foreground)))
        });
        let most = col.wide + 2. * s.out - greets.as_ref().map_or(0., |(w, _)| w + 24.);
        let (press, menu) = (self.on.clone(), self.on.clone());
        let button = v_flex()
            .id(ElementId::Name(light.clone().into()))
            .relative()
            .map(|d| if full { d.w_full() } else { d.min_w_0().max_w_full() })
            .h_full()
            .px(px(s.out))
            .pt(px(s.title[0]))
            .rounded(px(s.title_round))
            .cursor_pointer()
            .when(!writing, |d| {
                d.lights(light, theme.foreground.opacity(0.05)).children(press_light(s.title_round)).on_click(move |_, window, cx| {
                    swallow_click(window, cx);
                    press(Ask::Vaults, window, cx);
                })
            })
            .when(root.is_some(), |d| {
                d.on_mouse_down(MouseButton::Right, move |ev: &MouseDownEvent, window, cx| {
                    swallow_click(window, cx);
                    menu(Ask::VaultMenu(ev.position), window, cx);
                })
            })
            .child(canvas(move |b, _, _| place.set(b), |_, _, _, _| ()).absolute().inset_0())
            .child(h_flex().h(px(s.kept.1)).gap(px(6.)).text_size(px(s.kept.0)).font_weight(FontWeight::MEDIUM).text_color(muted).children(self.kept.clone().map(|(icon, _)| Icon::default().path(icon).with_size(px(s.kept_icon)).flex_shrink_0())).child(div().min_w_0().truncate().child(self.kept.clone().map(|k| k.1).unwrap_or_default())))
            .child(
                h_flex()
                    .mt(px(s.title[1]))
                    .h(px(s.name.1))
                    .gap(px((s.mark * 0.32).round()))
                    .children(mark)
                    .child(self.words(self.look.styled_at(name, theme.foreground, FontWeight::BOLD), field, s.name))
                    .when(!writing, |d| d.child(Icon::default().path("icons/chevron-down.svg").with_size(px(s.arrow)).flex_shrink_0().text_color(muted))),
            );
        div().size_full().relative().child(div().absolute().left(px(col.left - s.out)).w(px(most)).h_full().flex().child(button)).children(greets.map(|(_, el)| el)).into_any_element()
    }

    /// A name in the words' face, or the field it is written in, on the same
    /// pixels.
    fn words(&self, words: StyledText, field: Option<AnyElement>, Line(size, line): Line) -> Div {
        // A hair up, on the middle of the mark beside them.
        let place = div().relative().top(px(-(size / 22.).round())).min_w_0().text_size(px(size)).line_height(px(line)).font(Font { weight: FontWeight::BOLD, ..self.look.words() });
        match field {
            Some(field) => place.flex_1().flex().child(field),
            None => place.truncate().child(words),
        }
    }

    fn field(&self, path: &Path) -> Option<AnyElement> {
        self.naming.borrow_mut().take_if(|(p, _)| p == path).map(|(_, field)| field)
    }

    /// The notes written last, a card each: a row that goes sideways on an
    /// iPhone, and elsewhere as many as fill the column.
    fn cards(&self, laid: &Laid, shows: bool, cx: &mut App) -> AnyElement {
        let (Some(read), Some(tree), Some(run)) = (self.read.as_ref(), self.tree, laid.runs.iter().find(|r| r.of == Kind::Card)) else { return div().into_any_element() };
        let theme = cx.theme().clone();
        let (s, col) = (&self.s, &self.col);
        let cards = read.last.iter().take(run.count).map(|l| self.card(l, run.each, shows, &theme, cx)).collect::<Vec<_>>();
        let row = div().absolute().top(px(s.cards[0])).h(px(run.tall));
        let row = if col.compact {
            let scroll = self.page.cards.clone();
            let side = scroll.clone();
            row.left_0()
                .w(px(col.page))
                .child(h_flex().id("front-cards").size_full().overflow_x_scroll().track_scroll(&scroll).child(h_flex().flex_shrink_0().px(px(col.left)).gap(px(s.card_gap)).children(cards)))
                // It goes sideways inside the page, and says so (`scroll.rs`).
                .child(canvas(|b, window, _| window.insert_hitbox(b, HitboxBehavior::Normal), move |_, hitbox, window, cx| gpui_component::scroll::name_side_handle(&hitbox, &side, window, cx)).absolute().inset_0())
        } else {
            row.left_0().w(px(col.page)).children(cards.into_iter().enumerate().map(|(ix, card)| div().absolute().left(px(run.place(ix).0)).top_0().child(card)))
        };
        // They fade in where they stand the first time a vault's are read.
        crate::widgets::page_in(format!("{}-cards-{}", self.key, tree.path.display()), row)
    }

    fn card(&self, l: &Last, w: f32, shows: bool, theme: &Theme, cx: &mut App) -> AnyElement {
        let s = &self.s;
        let light = format!("{}-card-{}", self.key, l.path.display());
        let held = self.pressed.as_ref() == Some(&l.path) || self.stands_on(true, &l.path) && shows;
        // A finger that pulls the page over this one passes over it.
        let under = if self.page.pulled() { 0. } else { lit(&light) };
        let by = under.max(crate::widgets::chosen(&light, held));
        let ground = card_ground(theme);
        let ground = mix(ground, ground.blend(theme.primary.opacity(if theme.mode.is_dark() { 0.1 } else { 0.05 })), by);
        let fade = linear_gradient(180., linear_color_stop(ground.opacity(0.), 0.), linear_color_stop(ground, 0.88));
        let (open, menu, to, asked) = (self.on.clone(), self.on.clone(), l.path.clone(), l.path.clone());
        let coming = self.coming.as_ref() == Some(&l.path);
        let hidden = self.covers.hides(&l.path);
        let top = self.read.clone().and_then(|read| self.top_of(&l.path, &read, (s.card_words.0 * 0.86).round(), s.card.1, ground, theme, cx));
        let small = |d: Div| d.text_size(px(s.card_day.0)).text_color(theme.muted_foreground);
        v_flex()
            .id(ElementId::Name(light.clone().into()))
            .relative()
            .flex_shrink_0()
            .w(px(w))
            .h(px(s.card.1))
            .px(px(s.card_pad[0]))
            .pt(px(s.card_pad[1]))
            .pb(px(s.card_pad[2]))
            .rounded(px(s.card_round))
            .border_1()
            .border_color(mix(theme.border, theme.primary.opacity(if theme.mode.is_dark() { 0.7 } else { 0.55 }), by))
            .bg(ground)
            .cursor_pointer()
            .child(hover_layer(light))
            .on_click(move |_, window, cx| {
                swallow_click(window, cx);
                open(Ask::Open(to.clone()), window, cx);
            })
            .on_mouse_down(MouseButton::Right, move |ev: &MouseDownEvent, window, cx| {
                swallow_click(window, cx);
                menu(Ask::Menu(asked.clone(), ev.position), window, cx);
            })
            .when_some(self.drags, |d, drag| d.on_drag(drag(&l.path), |drag: &TreeDrag, _, _, cx| cx.new(|_| drag.clone())))
            .child(div().flex_shrink_0().text_size(px(s.card_name.0)).line_height(px(s.card_name.1)).font(Font { weight: FontWeight::BOLD, ..self.look.words() }).overflow_hidden().text_ellipsis().line_clamp(2).child(self.look.styled_at(vault::title(&l.path), theme.foreground, FontWeight::BOLD)))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .children(top)
                    .when(hidden, |d| d.child(div().size_full().flex().items_center().justify_center().child(self.hidden(s.card_name.0 * 1.3, theme))))
                    .child(div().absolute().left_0().right_0().bottom_0().h(relative(0.3)).bg(fade)),
            )
            .child(small(h_flex()).flex_shrink_0().h(px(s.card_day.1)).mt(px(4.)).child(div().min_w_0().truncate().child(day_and_time(l.at))).when(coming, |d| d.child(div().flex_1()).child(super::library::coming(s.card_day.0 + 2., theme.foreground))))
            .children(press_light(s.card_round - 1.))
            .into_any_element()
    }

    fn stands_on(&self, card: bool, path: &Path) -> bool {
        self.stands.as_ref().is_some_and(|(c, p)| *c == card && p == path)
    }

    /// The name of a list, and New Folder at its end where folders are listed.
    fn heading(&self, x: f32, wide: f32, words: &str, folders: bool, theme: &Theme) -> AnyElement {
        h_flex()
            .absolute()
            .left(px(x))
            .w(px(wide))
            .h_full()
            .child(div().flex_1().min_w_0().truncate().text_size(px(self.s.heading.0)).font_weight(FontWeight::SEMIBOLD).text_color(theme.muted_foreground).child(words.to_string()))
            .when(folders, |d| d.child(self.new_folder(theme)))
            .into_any_element()
    }

    /// New Folder, in the folder showing.
    fn new_folder(&self, theme: &Theme) -> AnyElement {
        let on = self.on.clone();
        // Its icon ends where the counts do.
        self.tool("new-folder", "icons/folder-plus.svg", theme.muted_foreground, theme).mr(px(-(self.s.tool.0 - self.s.tool.1) / 2. + 1.)).managed_tooltip(|window, cx| tip(t("New Folder (⌘⇧N)"), window, cx)).on_click(move |_, window, cx| {
            swallow_click(window, cx);
            on(Ask::NewFolder, window, cx);
        }).into_any_element()
    }

    /// A button that is an icon alone.
    fn tool(&self, id: &str, icon: &'static str, ink: Hsla, theme: &Theme) -> Stateful<Div> {
        let (size, icon_px) = self.s.tool;
        let light = format!("{}-{id}", self.key);
        let round = if size > 40. { size / 2. } else { 7. };
        div()
            .id(ElementId::Name(light.clone().into()))
            .relative()
            .size(px(size))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(round))
            .cursor_pointer()
            .lights(light, theme.foreground.opacity(0.07))
            .children(press_light(round))
            .child(Icon::default().path(icon).with_size(px(icon_px)).text_color(ink))
    }

    /// The head of a folder's page: its icon, its name in the words' face,
    /// and New Folder where one can be made in it. A page with no title row
    /// of its own has the way back before it.
    fn head(&self, path: &Path, icon: AnyElement, name: String, folder: bool, shows: bool, theme: &Theme) -> AnyElement {
        let (s, col) = (&self.s, &self.col);
        let field = if shows && folder { self.field(path) } else { None };
        let back = (!col.compact).then(|| {
            let on = self.on.clone();
            // Its arrow stands where the page's words begin.
            self.tool("back", "icons/chevron-left.svg", theme.foreground, theme).ml(px(-(s.tool.0 - s.tool.1) / 2. - 3.)).mr(px(-(s.tool.0 - s.tool.1) / 2. + 2.)).managed_tooltip(|window, cx| tip(t("Back"), window, cx)).on_click(move |_, window, cx| {
                swallow_click(window, cx);
                on(Ask::Back, window, cx);
            })
        });
        let (menu, asked) = (self.on.clone(), path.to_path_buf());
        h_flex()
            .absolute()
            .left(px(col.left))
            .w(px(col.wide - self.tools))
            .h_full()
            .gap(px((s.head_icon * 0.43).round()))
            .when(folder, |d| {
                d.on_mouse_down(MouseButton::Right, move |ev: &MouseDownEvent, window, cx| {
                    swallow_click(window, cx);
                    menu(Ask::Menu(asked.clone(), ev.position), window, cx);
                })
            })
            .children(back)
            .child(icon)
            .child(div().flex_1().min_w_0().flex().child(self.words(self.look.styled_at(name, theme.foreground, FontWeight::BOLD), field, s.head)))
            .when(folder && (s.piles.is_none() || s.tabs), |d| d.child(self.new_folder(theme)))
            .into_any_element()
    }

    /// A row: what it wears, its name and what stands at its end. All of its
    /// line is pressed, a right click or a finger held is its menu, and what
    /// is let go on a folder's goes in it.
    fn row(&self, r: Row, (x, y, wide): (f32, f32, f32), tall: f32, menus: bool, shows: bool, theme: &Theme) -> AnyElement {
        let (s, col) = (&self.s, &self.col);
        // A row set in from the column's edge is lit to the screen's all the same.
        let out = if col.compact { x } else { col.out };
        let light = format!("{}-row-{}", self.key, r.path.display());
        let held = self.pressed.as_deref() == Some(r.path) || self.stands_on(false, r.path) && shows;
        let field = if shows { self.field(r.path) } else { None };
        let (open, menu, asked) = (self.on.clone(), self.on.clone(), r.path.to_path_buf());
        let coming = self.coming.as_deref() == Some(r.path);
        let press = r.press;
        let ink = theme.foreground;
        let into = r.into.map(Path::to_path_buf);
        let row = h_flex()
            .id(ElementId::Name(light.clone().into()))
            .absolute()
            .left(px(x - out))
            .top(px(y))
            .w(px(wide + out + if col.compact { col.page - x - wide } else { out }))
            .h(px(tall))
            .pl(px(out))
            .pr(px(if col.compact { col.page - x - wide } else { out }))
            .gap(px(s.gap))
            .rounded(px(col.round))
            .cursor_pointer()
            .lights_or(light, held, ink.opacity(if self.page.pulled() { 0. } else { 0.05 }), ink.opacity(0.07))
            .children(press_light(col.round))
            .on_click(move |_, window, cx| {
                swallow_click(window, cx);
                open(press.clone(), window, cx);
            })
            .on_mouse_down(MouseButton::Right, move |ev: &MouseDownEvent, window, cx| {
                swallow_click(window, cx);
                if menus {
                    menu(Ask::Menu(asked.clone(), ev.position), window, cx);
                }
            })
            .when_some(self.drags.filter(|_| r.carried), |d, drag| d.on_drag(drag(r.path), |drag: &TreeDrag, _, _, cx| cx.new(|_| drag.clone())))
            .children(r.icon)
            .child(crate::widgets::named(div().flex_1().min_w_0().text_size(px(s.text)).text_color(ink), r.name, field))
            .when(coming, |d| d.child(super::library::coming(s.text, ink)))
            .children(r.end.filter(|_| !coming).map(|end| div().flex_shrink_0().text_size(px(s.small)).text_color(theme.muted_foreground).child(end)));
        self.lands(row, into, theme).into_any_element()
    }

    /// What is let go on a folder goes in it: rows, and files from another app.
    fn lands(&self, el: Stateful<Div>, into: Option<PathBuf>, theme: &Theme) -> Stateful<Div> {
        let Some(into) = into.filter(|_| self.drags.is_some()) else { return el };
        let wash = theme.primary.opacity(0.16);
        let (moved, brought, to, on_row) = (self.on.clone(), self.on.clone(), into.clone(), self.page.on_row.clone());
        el.drag_over::<TreeDrag>(move |d, _, _, _| d.bg(wash))
            .drag_over::<ExternalPaths>(move |d, _, _, _| {
                on_row.set(true);
                d.bg(wash)
            })
            .on_drop(move |drag: &TreeDrag, window, cx| {
                cx.stop_propagation();
                moved(Ask::Moved(drag.clone(), into.clone()), window, cx);
            })
            .on_drop(move |paths: &ExternalPaths, window, cx| {
                cx.stop_propagation();
                brought(Ask::Brought(paths.paths().to_vec(), to.clone()), window, cx);
            })
    }

    /// A category of the assets: pressed, its files are put away, or come out
    /// under it again.
    fn shelf(&self, root: &Path, of: Shelf, open: bool, holds: usize, theme: &Theme) -> AnyElement {
        let (s, col) = (&self.s, &self.col);
        let light = format!("{}-shelf-{of:?}", self.key);
        let dir = of.dir(root);
        let held = self.pressed.as_ref() == Some(&dir) || self.stands_on(false, &dir);
        let (press, menu) = (self.on.clone(), self.on.clone());
        h_flex()
            .id(ElementId::Name(light.clone().into()))
            .absolute()
            .left(px(col.left - col.out))
            .w(px(col.wide + 2. * col.out))
            .h_full()
            .px(px(col.out))
            .gap(px(s.gap))
            .rounded(px(col.round))
            .cursor_pointer()
            .lights_or(light, held, theme.foreground.opacity(0.05), theme.foreground.opacity(0.07))
            .children(press_light(col.round))
            .on_click(move |_, window, cx| {
                swallow_click(window, cx);
                press(Ask::Fold(of), window, cx);
            })
            .on_mouse_down(MouseButton::Right, move |ev: &MouseDownEvent, window, cx| {
                swallow_click(window, cx);
                menu(Ask::Menu(dir.clone(), ev.position), window, cx);
            })
            .child(shelf_icon(of, theme.mode.is_dark(), s.icon, theme))
            .child(div().min_w_0().truncate().text_size(px(s.text)).font_weight(FontWeight::SEMIBOLD).text_color(theme.foreground).child(shelf_title(of)))
            .child(div().flex_1().text_size(px(s.small)).text_color(theme.muted_foreground).child(holds.to_string()))
            .child(Icon::default().path(if open { "icons/chevron-down.svg" } else { "icons/chevron-right.svg" }).with_size(px((s.icon * 0.65).round())).flex_shrink_0().text_color(theme.muted_foreground))
            .into_any_element()
    }

    /// The page before there is a vault: what to do first and what does it,
    /// under a title that is still the way to another container.
    pub fn before(&self, words: &str, does: impl IntoElement, window: &mut Window, cx: &mut App) -> AnyElement {
        let theme = cx.theme().clone();
        let (s, col) = (&self.s, &self.col);
        let greets = self.greeting.is_some() && (col.rows(s).0 == 1 || self.kept.is_none());
        let line = |tall: f32, el: AnyElement| div().relative().w_full().h(px(tall)).flex_shrink_0().child(el);
        v_flex()
            .size_full()
            .overflow_hidden()
            .corner_radii(self.round)
            .bg(self.ground)
            .child(line(col.garden(s), self.garden(&theme)))
            .child(div().h(px(s.under)).flex_shrink_0())
            // With no title the greeting stands over what to do, in the middle.
            .when(greets, |d| d.child(if self.kept.is_some() { line(s.greet.1, self.greeting_line(&theme)) } else { div().pt(px(s.row * 0.5)).flex_shrink_0().child(div().w_full().px(px(s.side)).text_center().text_size(px(s.name.0)).line_height(px(s.name.1)).truncate().child(self.look.styled(self.greeting.clone().unwrap_or_default(), theme.foreground))) }))
            .when(self.kept.is_some(), |d| d.child(line(s.title_h(), self.title(true, window, cx))))
            .child(
                v_flex()
                    .pt(px(s.row * 0.6))
                    .w_full()
                    .px(px(s.side))
                    .items_center()
                    .gap(px((s.row * 0.4).round()))
                    .child(div().max_w_full().text_size(px((s.say * 1.24).round())).line_height(relative(1.35)).text_center().child(self.look.styled(words.to_string(), theme.foreground)))
                    .child(does),
            )
            .into_any_element()
    }

    /// What an empty part of the page says: what goes there.
    fn says(&self, words: &str, theme: &Theme) -> Div {
        div().max_w_full().px(px(20.)).text_center().line_height(relative(1.35)).text_size(px(self.s.say)).child(self.look.styled(words.to_string(), theme.muted_foreground))
    }
}

/// What a row is made of. `into` is the folder it stands for, where what is
/// let go on it goes, and `carried` whether it can be dragged.
struct Row<'a> {
    path: &'a Path,
    icon: Option<AnyElement>,
    name: SharedString,
    end: Option<SharedString>,
    press: Ask,
    into: Option<&'a Path>,
    carried: bool,
}

/// What of a page is near its scroller's view.
struct Sight {
    from: f32,
    to: f32,
}

impl Sight {
    fn of(scroll: &ScrollHandle) -> Self {
        let y = -f32::from(scroll.offset().y);
        let view = f32::from(scroll.bounds().size.height);
        Self { from: y - OVER, to: y + if view > 0. { view } else { 1600. } + OVER }
    }

    fn sees(&self, y: f32, tall: f32) -> bool {
        y + tall > self.from && y < self.to
    }
}

/// A folder's own folders and its notes: a tree has the folders first.
fn parted(entry: &Entry) -> (&[Entry], &[Entry]) {
    entry.children.split_at(entry.children.partition_point(|e| e.dir))
}

/// The assets' categories as they stand on their page: each one's top, its
/// files' tiles under it, whether it is open and how far its files are out.
fn shelf_runs(root: &Path, shelves: Listed, page: &Page, col: &Col, s: &Sizes) -> Vec<(f32, Run, bool, f32)> {
    let mut y = s.head_room[0] + s.head.1 + s.head_room[1];
    let ((close, apart), pad) = s.tile;
    // A tile's plate goes past the words by its room, so its mat stands under them.
    let (x, wide) = (col.left - pad, col.wide + 2. * pad);
    let across = ((wide / if col.compact { close } else { apart }) as usize).max(2);
    let each = (wide / across as f32).floor();
    let over = (wide - across as f32 * each) / (across - 1) as f32;
    let tall = ((each - 2. * pad) * 0.76).round() + 2. * pad + piles::TILE_UNDER + s.tile_name.1;
    shelves
        .iter()
        .map(|(shelf, files)| {
            let (open, out) = page.fold(root, *shelf);
            let top = y;
            let run = Run { of: Kind::Note, x, y: top + s.row, each, tall, across, apart: over, count: files.len() };
            y = run.y + ((run.end() - run.y + s.row * 0.4) * out).round();
            (top, run, open, out)
        })
        .collect()
}

/// Somewhere the keys can stand: what it is, whether it is a card, and where
/// it is in its page.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct Stop {
    pub path: PathBuf,
    pub card: bool,
    at: [f32; 4],
}

impl Front<'_> {
    /// Everywhere the keys can stand on the page showing.
    pub fn stops(&self, cx: &App) -> Vec<Stop> {
        let Some(tree) = self.tree else { return Vec::new() };
        let asked = self.page.folder();
        let (s, col) = (&self.s, &self.col);
        let mut out = Vec::new();
        let place = |run: &Run, ix: usize| { let (x, y) = run.place(ix); [x, y, run.each, run.tall] };
        if let (Some((shelves, ..)), true) = (self.assets, asked.is_some() && asked == self.assets_dir()) {
            for ((shelf, files), (y, run, open, _)) in shelves.iter().zip(shelf_runs(&tree.path, shelves, self.page, col, s)) {
                out.push(Stop { path: shelf.dir(&tree.path), card: false, at: [col.left, y, col.wide, s.row] });
                if open {
                    out.extend(files.iter().enumerate().map(|(ix, (path, _))| Stop { path: path.clone(), card: false, at: place(&run, ix) }));
                }
            }
            return out;
        }
        let at = standing(tree, asked);
        if s.tabs && at.is_none() {
            return self.tab_stops(cx);
        }
        if s.piles.is_some() {
            return self.pile_stops(&at, cx);
        }
        let (folds, files) = parted(at.as_ref().and_then(|p| entry_at(tree, p)).unwrap_or(tree));
        for run in lay(self.holds(at.is_none(), folds.len(), files.len()), col, s).runs {
            for ix in 0..run.count {
                let path = match run.of {
                    Kind::Card => self.read.as_ref().and_then(|r| r.last.get(ix)).map(|l| l.path.clone()),
                    Kind::Folder => folds.get(ix).map(|f| f.path.clone()),
                    Kind::Assets => self.assets_dir(),
                    Kind::Note => files.get(ix).map(|f| f.path.clone()),
                };
                out.extend(path.map(|path| Stop { path, card: run.of == Kind::Card, at: place(&run, ix) }));
            }
        }
        out
    }

    /// The page moved as little as has the keys' place in sight.
    pub fn show(&self, stop: &Stop) {
        // The assets' shelf stands still at the window's foot.
        if self.s.piles.is_some() && !self.s.tabs && self.assets_dir().as_ref() == Some(&stop.path) {
            return;
        }
        let at = if self.page.folder().is_some() && self.page.folder() == self.assets_dir() { self.assets_dir() } else { self.tree.and_then(|t| standing(t, self.page.folder())) };
        let scroll = self.page.scroll(&at);
        keep(&scroll, stop.at[1], stop.at[3], self.foot);
    }
}

/// A row brought clear of its page's top and of what floats over its foot.
pub(crate) fn keep(scroll: &ScrollHandle, top: f32, tall: f32, foot: f32) {
    let view = f32::from(scroll.bounds().size.height) - foot;
    let y = -f32::from(scroll.offset().y);
    let to = if top < y + 24. { top - 24. } else if top + tall + 12. > y + view { top + tall + 12. - view } else { return };
    scroll.set_offset(point(px(0.), px(-to.max(0.))));
}

/// A way the keys go.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Way {
    Up,
    Down,
    Left,
    Right,
}

/// The place next to the one the keys stand on, as the eye finds it: of those
/// that way, the nearest line of them, and in it the one most nearly in the
/// same column. The first of all where they stand on none yet, and none past
/// the last.
pub(crate) fn step(stops: &[Stop], from: Option<usize>, way: Way) -> Option<usize> {
    let Some(from) = from else { return (!stops.is_empty()).then_some(0) };
    let [x, y, w, h] = stops[from].at;
    let (mx, my) = (x + w / 2., y + h / 2.);
    let far = |ix: &usize| {
        let [a, b, c, d] = stops[*ix].at;
        // Up and down count the way first; left and right stay in the line.
        let across = (a - mx).max(mx - a - c).max(0.);
        let along = (b + d / 2. - my).abs();
        if matches!(way, Way::Up | Way::Down) { (along * 1000. + across * 4000. + (a + c / 2. - mx).abs()) as i64 } else { (a + c / 2. - mx).abs() as i64 }
    };
    (0..stops.len())
        .filter(|ix| {
            let [a, b, c, d] = stops[*ix].at;
            match way {
                Way::Up => b + d <= y + 0.5,
                Way::Down => b >= y + h - 0.5,
                Way::Left => a + c <= x + 0.5 && b < my && b + d > my,
                Way::Right => a >= x + w - 0.5 && b < my && b + d > my,
            }
        })
        .min_by_key(far)
}

/// Whether there is a note anywhere in a folder.
fn any_note(entry: &Entry) -> bool {
    entry.children.iter().any(|c| if c.dir { any_note(c) } else { true })
}

/// The day something was written, and for today the time after it.
fn day_and_time(at: SystemTime) -> String {
    let when: chrono::DateTime<chrono::Local> = at.into();
    let day = crate::i18n::day(at);
    if when.date_naive() == chrono::Local::now().date_naive() { format!("{day} {}", when.format("%-H:%M")) } else { day }
}

/// How wide words set in the note's faces are at a size.
pub(crate) fn words_w(look: &Look, words: &str, size: f32, window: &mut Window) -> f32 {
    let run = TextRun { len: words.len(), font: look.words(), color: gpui::black(), background_color: None, underline: None, strikethrough: None };
    let runs = crate::fonts::split_cjk(words, vec![run], &look.cjk_family, &look.cjk_fallbacks);
    f32::from(window.text_system().shape_line(SharedString::from(words.to_string()), px(size), &runs, None).width()) + 2.
}

/// A card's ground: a step off a dark page.
pub(crate) fn card_ground(theme: &Theme) -> Hsla {
    if theme.mode.is_dark() { theme.background.blend(theme.foreground.opacity(0.05)) } else { theme.popover }
}

/// A line between two lists. The dark border is a shade off the page and
/// cannot be seen on it: a line of the ink, as a menu's is.
pub(crate) fn rule(theme: &Theme) -> Hsla {
    if theme.mode.is_dark() { theme.foreground.opacity(0.11) } else { theme.border }
}

fn folder_icon(path: &Path, size: f32, theme: &Theme, cx: &App) -> AnyElement {
    crate::folder_look::icon_at(path, &vault_name(path), size, theme.mode.is_dark(), theme, cx)
}

#[cfg(test)]
mod tests {
    use super::{entry_at, lay, notes_in, parted, standing, step, Col, Entry, Holds, Kind, Piece, Read, Run, Stop, Way, FINGER, POINTER, SMALL};
    use onyx_core::vault;
    use std::path::{Path, PathBuf};
    use std::time::{Duration, SystemTime};

    fn entry(path: &str, dir: bool, children: Vec<Entry>) -> Entry {
        let path = PathBuf::from(path);
        Entry { name: path.file_stem().unwrap().to_string_lossy().to_string(), path, dir, children }
    }

    #[test]
    fn a_page_gone_gives_way_to_the_nearest_over_it() {
        let deep = entry("/v/a/b", true, vec![entry("/v/a/b/n.md", false, vec![])]);
        let tree = entry("/v", true, vec![entry("/v/a", true, vec![deep]), entry("/v/top.md", false, vec![])]);
        let at = |path: &str| standing(&tree, Some(PathBuf::from(path)));
        assert_eq!(at("/v/a/b"), Some(PathBuf::from("/v/a/b")));
        assert_eq!(at("/v/a/gone/deep"), Some(PathBuf::from("/v/a")));
        assert_eq!(at("/v/gone"), None);
        assert_eq!(at("/v"), None);
        assert_eq!(at("/elsewhere"), None);
        assert_eq!(notes_in(&tree), 2);
        assert!(entry_at(&tree, Path::new("/v/a/b")).is_some());
        assert_eq!((parted(&tree).0.len(), parted(&tree).1.len()), (1, 1));
    }

    fn note(dir: &Path, name: &str, text: &str, ago: u64) -> PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, text).unwrap();
        let at = SystemTime::now() - Duration::from_secs(ago);
        std::fs::File::options().write(true).open(&path).unwrap().set_modified(at).unwrap();
        path
    }

    #[test]
    fn the_last_notes_are_the_newest_of_the_vault_with_their_words() {
        let dir = std::env::temp_dir().join(format!("onyx-front-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let notes: Vec<PathBuf> = (0..9).map(|i| note(&dir, &format!("n{i}.md"), &format!("# n{i}\n\nwords {i}"), 1000 - i * 100)).collect();
        let read = Read::of(&notes, None, None);
        let names = |r: &Read| r.last.iter().take(6).map(|l| vault::title(&l.path)).collect::<Vec<_>>();
        assert_eq!(names(&read), ["n8", "n7", "n6", "n5", "n4", "n3"]);
        assert_eq!((read.times.len(), read.last.len()), (9, 9));
        // One written since, by itself: it comes first, the rest as they were.
        note(&dir, "n0.md", "new words", 0);
        let gone = dir.join("n8.md");
        std::fs::remove_file(&gone).unwrap();
        let again = Read::of(&[], Some(&read), Some(&[notes[0].clone(), gone]));
        assert_eq!(names(&again), ["n0", "n7", "n6", "n5", "n4", "n3"]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    const TOP: Holds = Holds { top: true, assets: true, folders: 5, notes: 4, cards: Some(6), greets: false };

    #[test]
    fn an_iphones_page_is_one_column_as_wide_as_the_screen() {
        let col = Col::of(402., true, &FINGER);
        assert_eq!((col.left, col.wide, col.left - col.out), (20., 362., 0.));
        let laid = lay(TOP, &col, &FINGER);
        assert_eq!(laid.pieces.iter().map(|p| p.0).collect::<Vec<_>>(), [Piece::Garden, Piece::Title, Piece::Cards, Piece::Folders, Piece::Rule, Piece::Rule]);
        let (folders, notes) = (laid.runs[1], laid.runs[2]);
        assert_eq!((folders.count, folders.across, notes.across), (5, 1, 1));
        assert_eq!(notes.y, folders.y + 5. * 52. + 17.);
        // The assets are no notes, and come after them.
        assert_eq!((laid.runs[3].of, laid.runs[3].y), (Kind::Assets, notes.end() + 17.));
        assert_eq!(laid.tall, laid.runs[3].end());
    }

    #[test]
    fn a_wide_page_has_its_notes_beside_its_folders() {
        let col = Col::of(804., false, &POINTER);
        let laid = lay(TOP, &col, &POINTER);
        let (cards, folders, notes) = (laid.runs[0], laid.runs[1], laid.runs[2]);
        assert_eq!(folders.y, notes.y);
        assert!(notes.x > folders.x + folders.each);
        // The cards and the two lists end on the column's edge.
        assert!((notes.x + notes.each - col.left - col.wide).abs() < 1.5);
        let (x, _) = cards.place(cards.count - 1);
        assert!((x + cards.each - col.left - col.wide).abs() < 1.);
        assert_eq!(laid.runs[3].y, folders.end() + POINTER.line);
        assert_eq!(laid.tall, laid.runs[3].end());
        // One list far longer than the other has the whole width, two to a line.
        let laid = lay(Holds { notes: 300, ..TOP }, &col, &POINTER);
        assert_eq!((laid.runs[2].across, laid.runs[2].y > laid.runs[1].y), (2, true));
        assert!(laid.pieces.iter().all(|p| p.0 != Piece::Notes));
    }

    #[test]
    fn a_page_narrowed_loses_nothing() {
        for s in [&FINGER, &POINTER, &SMALL] {
            for page in (300..2400).step_by(37) {
                let col = Col::of(page as f32, false, s);
                let laid = lay(TOP, &col, s);
                assert_eq!((laid.runs[1].count, laid.runs[2].count, laid.runs[3].count), (5, 4, 1));
                for run in &laid.runs {
                    for ix in 0..run.count {
                        let (x, y) = run.place(ix);
                        assert!(x >= col.left && x + run.each <= col.left + col.wide + 0.5, "{page}: {run:?}");
                        assert!(y + run.tall <= laid.tall);
                    }
                }
            }
        }
    }

    #[test]
    fn the_assets_page_has_every_file_out_at_every_width() {
        use super::{shelf_runs, FileType, Page, Shelf};
        let files = |n: usize| (0..n).map(|i| (PathBuf::from(format!("{i}")), FileType::Pdf)).collect::<Vec<_>>();
        let shelves = [(Shelf::Of(FileType::Picture), files(8)), (Shelf::Of(FileType::Pdf), files(1)), (Shelf::Unused, files(4))];
        for (s, compact) in [(&FINGER, true), (&FINGER, false), (&super::PILES, false)] {
            for width in (320..2400).step_by(41) {
                let col = Col::of(width as f32, compact, s);
                let mut y = 0.;
                for (top, run, open, out) in shelf_runs(Path::new("/v"), &shelves, &Page::default(), &col, s) {
                    assert!(open && out == 1. && top >= y, "{width}");
                    for ix in 0..run.count {
                        let (x, _) = run.place(ix);
                        assert!(x >= col.left - s.tile.1 - 0.5 && x + run.each <= col.left + col.wide + s.tile.1 + 0.5, "{width}: {run:?}");
                    }
                    y = run.end();
                }
            }
        }
    }

    #[test]
    fn only_what_is_near_the_view_is_made() {
        let run = Run { of: Kind::Note, x: 0., y: 100., each: 10., tall: 50., across: 2, apart: 0., count: 4001 };
        assert_eq!(run.seen(0., 90.), 0..0);
        assert_eq!(run.seen(0., 210.), 0..6);
        assert_eq!(run.seen(1100., 1200.), 40..44);
        assert_eq!(run.seen(1e6, 2e6), 4001..4001);
    }

    #[test]
    fn the_keys_go_where_the_eye_does() {
        let col = Col::of(804., false, &POINTER);
        let stops: Vec<Stop> = lay(TOP, &col, &POINTER).runs.iter().flat_map(|r| (0..r.count).map(|ix| { let (x, y) = r.place(ix); Stop { path: PathBuf::from(format!("{:?}{ix}", r.of)), card: r.of == Kind::Card, at: [x, y, r.each, r.tall] } })).collect();
        let name = |ix: Option<usize>| ix.map(|ix| stops[ix].path.to_string_lossy().to_string()).unwrap_or_default();
        let find = |n: &str| stops.iter().position(|s| s.path == Path::new(n));
        assert_eq!(name(step(&stops, None, Way::Down)), "Card0");
        assert_eq!(name(step(&stops, find("Card0"), Way::Right)), "Card1");
        assert_eq!(name(step(&stops, find("Card0"), Way::Down)), "Folder0");
        assert_eq!(name(step(&stops, find("Card3"), Way::Down)), "Note0");
        assert_eq!(name(step(&stops, find("Folder1"), Way::Right)), "Note1");
        assert_eq!(name(step(&stops, find("Note1"), Way::Left)), "Folder1");
        assert_eq!(name(step(&stops, find("Folder0"), Way::Up)), "Card0");
        assert_eq!(name(step(&stops, find("Folder4"), Way::Down)), "Assets0");
        assert_eq!(step(&stops, find("Assets0"), Way::Down), None);
        assert_eq!(step(&stops, find("Card0"), Way::Left), None);
    }
}
