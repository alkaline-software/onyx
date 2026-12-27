//! What a vault holds, in one frame on its own page while no note is open,
//! split as the sidebar splits it: the notes at the left, the assets at the
//! right, each under its name, the assets in groups by their type that a
//! press opens and shuts, all shut to begin with. What holds others weighs
//! more than what is held: a folder is a card, its name semibold, and a note
//! a bare row in a softer ink, with the day it was written. One light line
//! stands between the two. The assets are listed as the sidebar lists them.
//! Every icon stands in one column and every name in another, the heads'
//! too, whatever the page. Under a finger the rows are ruled apart. A press
//! on a folder slides its page in over the notes, with a row at its head to
//! go back by, and a folder in it slides in over that; the assets stay where
//! they are. In a frame too narrow for the two (an iPhone's, a narrow
//! window's) they are two tabs at its head, the notes' and the assets'. The
//! menu bar note shows the notes alone. Each window has its own state
//! (`Page`).
//!
//! The frame is one size whatever is in it, so nothing on the page moves as
//! a folder opens: what does not fit scrolls, fades at an edge with more
//! beyond it, and shows its bar for as long as there is more.
//!
//! Only the rows near the view are drawn, so a vault of thousands costs
//! what a frame of it does: every height here is known.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_component::scroll::{Scrollbar, ScrollbarMode, ScrollbarThumbStyle};
use gpui_component::{h_flex, ActiveTheme as _, Icon, Sizable as _};

use onyx_core::preview::FileType;
use onyx_core::shelves::Shelf;
use onyx_core::vault::{self, Entry};

use super::library::{shelf_icon, shelf_title, vault_name, Folds, Listed, PICTURE_ROW_H};
use super::{ROW_BREATH, TREE_ROW_H};
use crate::i18n::t;
use crate::scroll::Scrollers;
use crate::widgets::{hand, hover_layer, in_hand, mix, swallow_click, FOLD_ANIM, Glide, Lights as _};

/// The frame's corners.
const ROUND: f32 = 18.;
/// A card has these corners.
const CARD_ROUND: f32 = 10.;
/// And a row these, under the pointer.
const ROW_ROUND: f32 = 7.;
/// A level of the assets, the sidebar's.
const LEVEL: f32 = 16.;
/// A card is at least this wide, and a row has at most so many.
const CARD_LEAST: f32 = 132.;
const CARDS_MOST: usize = 3;
/// Under this width the frame has no room for the notes and the assets side
/// by side.
const SPLIT_LEAST: f32 = 560.;
/// The assets' part of a frame that has both.
const ASSETS_SHARE: f32 = 0.4;
/// Drawn past the view at either end.
const OVER: f32 = 240.;
/// The scrollbar's ends stand this far in from the frame's, clear of its
/// corners' curve.
const BAR_END: f32 = 12.;
const BAR_W: f32 = 4.;
const BAR_IN: f32 = 2.;
/// How long one page takes to slide over another.
pub(super) const TURN: Duration = Duration::from_millis(340);
/// How long a file's day is taken to stand before it is read again.
const DAY_STANDS: Duration = Duration::from_secs(5);

/// The frame's state between draws.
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
    /// Whether the assets' tab is the one open, where the two are tabs, and
    /// when it was changed.
    assets: Cell<bool>,
    sided: Cell<Option<Glide>>,
    /// The categories of the assets open.
    folds: Folds,
    /// Where each page stands, so the way back is to where it was left.
    scrolls: RefCell<HashMap<Option<PathBuf>, ScrollHandle>>,
    /// The day each file drawn was last written, and when that was read.
    days: RefCell<HashMap<PathBuf, (Instant, SharedString)>>,
}

impl Page {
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
    pub(super) fn up(&self) -> Option<PathBuf> {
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

    pub(super) fn turn_fold(&self, vault: &Path, of: Shelf) {
        self.folds.turn(vault, of);
    }

    /// Back to the vault's own page, where it is not the one shown.
    pub fn go_top(&self) {
        self.side(false);
        if self.at.borrow().is_some() {
            self.go(None);
        }
    }

    /// The notes' tab or the assets'.
    fn side(&self, assets: bool) {
        if self.assets.replace(assets) != assets {
            let mut at = self.sided.get().unwrap_or(Glide::rest(if assets { 0. } else { 1. }, FOLD_ANIM));
            at.head(if assets { 1. } else { 0. });
            self.sided.set(Some(at));
        }
    }

    /// The folder shown, where a note made from the page goes.
    pub fn folder(&self) -> Option<PathBuf> {
        self.at.borrow().clone()
    }

    /// Whether the files of a category of the assets are out.
    pub fn shows(&self, vault: &Path, of: Shelf) -> bool {
        self.folds.at(vault, of).0
    }

    /// Files and folders renamed or moved.
    pub fn follow(&self, moves: &[(PathBuf, PathBuf)]) {
        let to = self.at.borrow().as_ref().map(|p| vault::moved_path(p, moves));
        self.at.replace(to);
        self.was.replace(None);
        self.turned.set(None);
        self.days.borrow_mut().clear();
    }

    pub(super) fn scroll(&self, of: &Option<PathBuf>) -> ScrollHandle {
        self.scrolls.borrow_mut().entry(of.clone()).or_default().clone()
    }

    fn day(&self, path: &Path) -> SharedString {
        let mut days = self.days.borrow_mut();
        if let Some((_, day)) = days.get(path).filter(|d| d.0.elapsed() < DAY_STANDS) {
            return day.clone();
        }
        let day: SharedString = std::fs::metadata(path).and_then(|m| m.modified()).map(crate::i18n::day).unwrap_or_default().into();
        days.insert(path.to_path_buf(), (Instant::now(), day.clone()));
        day
    }
}

/// A note or a file pressed, and the menu of one or of a folder asked for.
pub(crate) type Open = Rc<dyn Fn(PathBuf, &mut Window, &mut App)>;
pub(crate) type Menu = Rc<dyn Fn(PathBuf, Point<Pixels>, &mut Window, &mut App)>;

/// Words for an empty part of the frame, made where they are drawn.
pub(crate) type Said<'a> = &'a dyn Fn() -> AnyElement;

pub(crate) struct Contents<'a> {
    pub tree: &'a Entry,
    /// The vault's assets in their categories, and how many there are; none
    /// where the notes are shown alone.
    pub assets: Option<(Listed<'a>, usize)>,
    /// A picture's small square, as the sidebar draws it, and what is done
    /// once a type is opened or shut.
    pub square: Option<&'a dyn Fn(&Path) -> AnyElement>,
    pub turned: Option<Rc<dyn Fn(&mut Window, &mut App)>>,
    /// The frame's size, and the ground it stands on.
    pub width: f32,
    pub height: f32,
    pub ground: Hsla,
    pub page: &'a Rc<Page>,
    pub open: Open,
    pub menu: Menu,
    /// The file or folder whose menu is open, and the note on its way
    /// from iCloud.
    pub pressed: Option<&'a Path>,
    pub waiting: Option<&'a Path>,
    /// A name being written where it stands.
    pub naming: Option<(PathBuf, AnyElement)>,
    /// What is said where the notes go while there are none, and where
    /// the assets do.
    pub empty: Said<'a>,
    pub no_assets: Said<'a>,
}

/// A folder's card.
struct Fold<'a> {
    path: &'a Path,
    name: String,
    holds: usize,
}

/// The sizes of what is in the frame: a pointer's, a finger's, and the
/// menu bar note's (`hand`).
struct Sizes {
    card: f32,
    row: f32,
    head: f32,
    gap: f32,
    text: f32,
    small: f32,
    icon: f32,
    /// Between the frame's edge and what is in it.
    pad: f32,
    /// From a card's edge, a row's and a head's to the icons' column, and
    /// from that column to the names'.
    lead: f32,
    name: f32,
    /// Over the line between the folders and the notes, and under it: a row
    /// has air of its own over its words, so the two look alike.
    rule: (f32, f32),
}

impl Sizes {
    fn now() -> Self {
        if in_hand() {
            let phone = crate::widgets::compact();
            return Self { card: if phone { 50. } else { 60. }, row: 44., head: 48., gap: if phone { 8. } else { 10. }, text: 15., small: 13., icon: 18., pad: 8., lead: hand(14.), name: hand(11.), rule: (if phone { 12. } else { 14. }, 5.) };
        }
        if crate::widgets::in_small() {
            return Self { card: 34., row: 26., head: 32., gap: 6., text: 12., small: 10.5, icon: 14., pad: 7., lead: 14., name: 8., rule: (9., 4.) };
        }
        Self { card: 48., row: 32., head: 40., gap: 8., text: 13., small: 11.5, icon: 17., pad: 8., lead: 16., name: 11., rule: (12., 5.) }
    }
}

/// How many cards a row has in so much room.
fn across(width: f32, gap: f32) -> usize {
    (((width + gap) / (hand(CARD_LEAST).min(CARD_LEAST) + gap)) as usize).clamp(1, CARDS_MOST)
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

fn frame_ground(under: Hsla, theme: &gpui_component::Theme) -> Hsla {
    under.blend(theme.foreground.opacity(if theme.mode.is_dark() { 0.03 } else { 0.035 }))
}

fn frame(width: f32, height: f32, ground: Hsla, theme: &gpui_component::Theme) -> Div {
    div().relative().w(px(width)).h(px(height)).flex_shrink_0().rounded(px(ROUND)).border_1().border_color(theme.border).bg(ground).overflow_hidden()
}

/// The frame with nothing to list: the same size, what is said in it in
/// its middle. For an empty vault, and before there is one.
pub(crate) fn blank(width: f32, height: f32, ground: Hsla, said: Option<AnyElement>, theme: &gpui_component::Theme) -> AnyElement {
    frame(width, height, frame_ground(ground, theme), theme).flex().items_center().justify_center().children(said).into_any_element()
}

/// The frame with what is in it. The scrollers showing name themselves to
/// `scrollers`.
pub(crate) fn render<V: 'static>(mut c: Contents, scrollers: &Scrollers, cx: &mut Context<V>) -> AnyElement {
    let theme = cx.theme().clone();
    let ground = frame_ground(c.ground, &theme);
    let alone = c.assets.is_none();
    if alone && c.tree.children.is_empty() {
        return blank(c.width, c.height, c.ground, Some((c.empty)()), &theme);
    }
    let at = standing(c.tree, c.page.folder());
    let turn = c.page.turned.get().map(|at| crate::widgets::run(at, TURN)).and_then(|(t, moving)| moving.then_some(t));
    if turn.is_none() {
        c.page.turned.set(None);
    }
    let was = turn.and_then(|t| {
        let was = standing(c.tree, c.page.was.borrow().clone());
        (was != at).then_some((was, t))
    });
    let naming = c.naming.take();
    let assets_folder = vault::assets(&c.tree.path);
    let (mut asset_named, naming): (Naming, Naming) = match naming {
        Some(n) if n.0.starts_with(&assets_folder) => (Some(n), None),
        n => (None, n),
    };
    let inner = c.width - 2.;
    let split = !alone && c.width >= SPLIT_LEAST;
    // A folder or a note named as it is made is named among the notes.
    if naming.is_some() && !split {
        c.page.side(false);
    }
    let head = match (alone, split) {
        (true, _) => Head::Bare,
        (_, true) => Head::Name,
        _ => Head::Tabs,
    };
    let right = if split { (inner * ASSETS_SHARE).round() } else { 0. };
    let left = inner - right - if split { 1. } else { 0. };
    let dark = theme.mode.is_dark();
    let card = if dark { ground.blend(theme.foreground.opacity(0.05)) } else { theme.popover };
    let draw = Draw { c: &c, s: Sizes::now(), theme: &theme, ground, card, head, scrollers };
    let mut notes = div().relative().w(px(left)).h_full().flex_shrink_0().overflow_hidden();
    match was {
        None if at.is_none() && head == Head::Tabs && c.page.assets.get() => notes = notes.child(draw.assets(left, asset_named.take(), cx)),
        None => notes = notes.child(draw.page(&at, left, true, naming, cx)),
        // The deeper of the two is over the other: it comes in from the
        // right as a folder is gone into, and goes out there on the way
        // back, the one under it moving a little as it is covered.
        Some((was, t)) => {
            let into = at.as_ref().is_some_and(|a| was.as_ref().is_none_or(|w| a.starts_with(w)));
            let (over, under, out) = if into { (&at, &was, 1. - t) } else { (&was, &at, t) };
            let under = draw.page(under, left, !into, None, cx);
            let over = draw.page(over, left, into, None, cx);
            notes = notes
                .child(div().absolute().top_0().left(px(-0.3 * left * (1. - out))).w(px(left)).h_full().opacity(out.max(0.001)).child(under))
                .child(div().absolute().top_0().left(px(left * out)).w(px(left)).h_full().bg(ground).border_l_1().border_color(theme.border).child(over))
                .child(crate::widgets::next_frame());
        }
    }
    let mut body = h_flex().size_full().child(notes);
    if split {
        let assets = draw.assets(right, asset_named, cx);
        body = body.child(div().w(px(1.)).h_full().flex_shrink_0().bg(theme.border)).child(div().relative().w(px(right)).h_full().flex_shrink_0().child(assets));
    }
    frame(c.width, c.height, ground, &theme).child(body).child(div().absolute().inset_0().child(crate::widgets::round_corners(c.ground, ROUND - 1.).into_any_element())).into_any_element()
}

/// A name being written, and whose it is.
type Naming = Option<(PathBuf, AnyElement)>;

/// What stands at the head of the vault's own page.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Head {
    /// Nothing: the notes alone.
    Bare,
    /// Its name, the assets beside it under theirs.
    Name,
    /// The notes' tab and the assets'.
    Tabs,
}

/// What every part of the frame is drawn with.
struct Draw<'a, 'b> {
    c: &'b Contents<'a>,
    s: Sizes,
    theme: &'b gpui_component::Theme,
    ground: Hsla,
    card: Hsla,
    head: Head,
    scrollers: &'b Scrollers,
}

impl Draw<'_, '_> {
    /// One page of the notes: the vault's own, or a folder's.
    fn page<V: 'static>(&self, at: &Option<PathBuf>, width: f32, shows: bool, mut naming: Naming, cx: &mut Context<V>) -> AnyElement {
        let (c, s) = (self.c, &self.s);
        let inner = width - 2. * s.pad;
        let entry = match at {
            Some(p) => entry_at(c.tree, p),
            None => Some(c.tree),
        };
        let children = entry.map(|e| e.children.as_slice()).unwrap_or_default();
        let folds: Vec<Fold> = children.iter().filter(|e| e.dir).map(|e| Fold { path: &e.path, name: e.name.clone(), holds: e.children.len() }).collect();
        let files: Vec<&Path> = children.iter().filter(|e| !e.dir).map(|e| e.path.as_path()).collect();
        let mut field_of = |path: &Path| naming.take_if(|(p, _)| p == path).map(|(_, field)| field);

        let head = match at {
            Some(p) => Some(self.back(p, children.len(), field_of(p), cx)),
            None => self.top(false, cx),
        };
        let head_h = if head.is_some() { self.head_h() } else { 0. };
        let view = c.height - 2. - head_h;
        let scroll = c.page.scroll(at);
        if shows {
            self.scrollers.name(&scroll);
        }
        let from = -f32::from(scroll.offset().y) - OVER;
        let to = from + view + 2. * OVER;

        let mut body = div().relative().w(px(inner)).ml(px(s.pad)).flex_shrink_0();
        let mut y = if head.is_some() { 0. } else { s.pad };
        if !folds.is_empty() {
            let per = across(inner, s.gap);
            let wide = (inner - (per - 1) as f32 * s.gap) / per as f32;
            for (i, f) in folds.iter().enumerate() {
                let (left, top) = ((i % per) as f32 * (wide + s.gap), y + (i / per) as f32 * (s.card + s.gap));
                if top + s.card < from || top > to {
                    continue;
                }
                body = body.child(div().absolute().left(px(left)).top(px(top)).w(px(wide)).h(px(s.card)).child(self.fold(f, field_of(f.path), cx)));
            }
            y += folds.len().div_ceil(per) as f32 * (s.card + s.gap) - s.gap;
        }
        if !files.is_empty() {
            if !folds.is_empty() {
                let (over, under) = s.rule;
                // The dark border is a shade off the frame and cannot be
                // seen on it: a line of the ink, as a menu's is.
                let line = if self.theme.mode.is_dark() { self.theme.foreground.opacity(0.11) } else { self.theme.border };
                body = body.child(div().absolute().left_0().w_full().top(px(y + over)).h(px(1.)).bg(line));
                y += over + 1. + under;
            }
            for (i, path) in files.iter().enumerate() {
                let top = y + i as f32 * s.row;
                if top + s.row < from || top > to {
                    continue;
                }
                body = body.child(div().absolute().left_0().w_full().top(px(top)).h(px(s.row)).child(self.row(path, None, field_of(path))));
            }
            y += files.len() as f32 * s.row;
        }
        let nothing = at.is_none() && children.is_empty();
        self.stand(at.as_deref().unwrap_or(&c.tree.path), head, &scroll, body, y, view, nothing.then(|| (c.empty)()))
    }

    /// The assets, a row a type and a row a file, under their name or
    /// their tab.
    fn assets<V: 'static>(&self, width: f32, mut naming: Naming, cx: &mut Context<V>) -> AnyElement {
        let (c, s) = (self.c, &self.s);
        let shelves = c.assets.as_ref().map(|a| a.0).unwrap_or_default();
        let folder = vault::assets(&c.tree.path);
        let head_h = self.head_h();
        let view = c.height - 2. - head_h;
        let scroll = c.page.scroll(&Some(folder.clone()));
        self.scrollers.name(&scroll);
        let from = -f32::from(scroll.offset().y) - OVER;
        let to = from + view + 2. * OVER;
        let mut body = div().relative().w(px(width - 2. * s.pad)).ml(px(s.pad)).flex_shrink_0();
        let lined = in_hand();
        let type_h = if lined { s.row } else { TREE_ROW_H };
        let mut y = 0.;
        for (shelf, files) in shelves {
            let shelf = *shelf;
            let (open, t) = c.page.folds.at(&c.tree.path, shelf);
            let place = div().absolute().left_0().w_full().top(px(y)).h(px(type_h)).py(px(ROW_BREATH));
            body = body.child(place.child(self.type_row(shelf, open, files.len(), cx)));
            y += type_h;
            if t > 0. {
                // A picture's row is taller, for its square.
                let square = |of: FileType| of == FileType::Picture && c.square.is_some();
                let file_h = |of: FileType| if square(of) { PICTURE_ROW_H.max(type_h) } else { type_h };
                // The files, as much of them as the fold has let out.
                let tall = (files.iter().map(|(_, of)| file_h(*of)).sum::<f32>() * t).round();
                let mut out = div().absolute().left_0().w_full().top(px(y)).h(px(tall)).overflow_hidden();
                let mut next = 0.;
                for (path, of) in files {
                    let (top, h) = (next, file_h(*of));
                    next += h;
                    if y + top + h < from || y + top > to || top > tall {
                        continue;
                    }
                    let field = naming.take_if(|(p, _)| p == path).map(|(_, field)| field);
                    out = out.child(div().absolute().left_0().w_full().top(px(top)).h(px(h)).py(px(ROW_BREATH)).child(self.row(path, Some(square(*of)), field)));
                }
                body = body.child(out);
                y += tall;
            }
            if t > 0. && t < 1. {
                body = body.child(crate::widgets::next_frame());
            }
        }
        self.stand(&folder, self.top(true, cx), &scroll, body, y, view, shelves.is_empty().then(|| (c.no_assets)()))
    }

    /// A type's row, as the sidebar's: a chevron in the column of the head's
    /// icon, the type's icon in color where the names begin, its name and how
    /// many files are under it, which a press shows and puts away.
    fn type_row<V: 'static>(&self, of: Shelf, open: bool, holds: usize, cx: &mut Context<V>) -> AnyElement {
        let (c, s, theme) = (self.c, &self.s, self.theme);
        let (page, vault, turned) = (c.page.clone(), c.tree.path.clone(), c.turned.clone());
        let lined = in_hand();
        let wash = self.wash();
        let (dir, menu) = (of.dir(&c.tree.path), c.menu.clone());
        let held = c.pressed == Some(dir.as_path());
        let (col, side) = if lined { (s.icon - 2., s.icon) } else { (s.icon, 16.) };
        let chevron = Icon::default().path(if open { "icons/chevron-down.svg" } else { "icons/chevron-right.svg" }).with_size(px(if lined { hand(13.) } else { 12. })).flex_shrink_0().text_color(theme.muted_foreground);
        let name = div().flex_1().min_w_0().truncate().text_size(px(s.text)).text_color(theme.foreground.opacity(0.88)).child(shelf_title(of));
        h_flex()
            .id(ElementId::Name(format!("home-type-{of:?}").into()))
            .size_full()
            .px(px(s.lead))
            .gap(px(if lined { hand(8.) } else { 6. }))
            .rounded(px(ROW_ROUND))
            .cursor_pointer()
            .lights(format!("home-type-{of:?}"), wash)
            .children(crate::widgets::press_light(ROW_ROUND))
            .on_click(cx.listener(move |_, _, window, cx| {
                swallow_click(window, cx);
                page.folds.turn(&vault, of);
                if let Some(turned) = turned.clone() {
                    window.defer(cx, move |window, cx| turned(window, cx));
                }
                cx.notify();
            }))
            .when(held, |d| d.bg(wash))
            .on_mouse_down(MouseButton::Right, move |ev: &MouseDownEvent, window, cx| {
                swallow_click(window, cx);
                menu(dir.clone(), ev.position, window, cx);
            })
            .child(div().w(px(col)).when(!lined, |d| d.mr(px(s.name - 6.))).flex_shrink_0().flex().justify_center().child(chevron))
            .child(shelf_icon(of, theme.mode.is_dark(), side, theme))
            .child(name)
            .child(self.end(holds.to_string()))
            .into_any_element()
    }

    /// What a row takes under the pointer.
    fn wash(&self) -> Hsla {
        self.theme.foreground.opacity(0.05)
    }

    /// What a card takes: its ground and its edge, in the accent.
    fn lit(&self) -> (Hsla, Hsla) {
        let (theme, dark) = (self.theme, self.theme.mode.is_dark());
        (self.card.blend(theme.primary.opacity(if dark { 0.14 } else { 0.07 })), theme.primary.opacity(if dark { 0.7 } else { 0.55 }))
    }

    /// What a head takes of the frame, the air around it with it.
    fn head_h(&self) -> f32 {
        let (over, under) = self.head_air();
        self.s.head + over + under
    }

    /// The air over a head and under it: under a pointer as much as between
    /// two cards, for the plate a folder's head has under it.
    fn head_air(&self) -> (f32, f32) {
        if in_hand() { (6., 4.) } else { (6., self.s.gap) }
    }

    /// A page as it stands: its head, its scroller with `y` of it filled,
    /// and what is said in it while it is empty.
    fn stand(&self, of: &Path, head: Option<AnyElement>, scroll: &ScrollHandle, body: Div, y: f32, view: f32, said: Option<AnyElement>) -> AnyElement {
        let bare = head.is_none();
        let name: SharedString = format!("home-page-{}", of.display()).into();
        let bar = Scrollbar::vertical(scroll).id(ElementId::Name(format!("{name}-bar").into())).mode(ScrollbarMode::Always).viewport_from_layout().styles(|s| {
            // Thin enough to stand between the cards and the frame's edge.
            let thin = |t: ScrollbarThumbStyle| t.width(px(BAR_W)).inset(px(BAR_IN)).radius(px(BAR_W / 2.));
            s.thumb(thin).thumb_hover(thin).thumb_active(thin)
        });
        div()
            .absolute()
            .inset_0()
            .flex()
            .flex_col()
            .children(head)
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(div().id(ElementId::Name(name)).size_full().relative().top(self.scrollers.stretches.of(scroll)).overflow_y_scroll().track_scroll(scroll).child(body.h(px(y + self.s.pad))))
                    .child(super::edge_fade(scroll, self.ground, true, px(0.)))
                    // Square: the frame's own corners are drawn over it.
                    .child(super::edge_fade(scroll, self.ground, false, px(0.)))
                    .when(y + self.s.pad > view + 0.5, |d| d.child(div().absolute().left_0().right_0().top(px(if bare { BAR_END } else { 2. })).bottom(px(BAR_END)).child(bar)))
                    // In the middle of the part, its head's room over it evened
                    // out under it.
                    .children(said.map(|said| div().absolute().inset_0().pb(px(self.head_h() * 0.6)).flex().items_center().justify_center().child(said))),
            )
            .into_any_element()
    }

    /// A folder's card: its icon, its name and how many it holds. Under the
    /// pointer it takes the accent, its edge and a tint of its ground. An
    /// empty one is pale and takes no press.
    fn fold<V: 'static>(&self, f: &Fold, field: Option<AnyElement>, cx: &mut Context<V>) -> AnyElement {
        let (c, s, theme) = (self.c, &self.s, self.theme);
        let empty = f.holds == 0;
        let icon = self.icon(f.path, &f.name, cx);
        let (lit, edge) = self.lit();
        let (menu, asked, page, to) = (c.menu.clone(), f.path.to_path_buf(), c.page.clone(), f.path.to_path_buf());
        let light = format!("home-card-{}", f.path.display());
        let by = if empty { 0. } else { crate::widgets::lit(&light) }.max(crate::widgets::chosen(&light, c.pressed == Some(f.path)));
        h_flex()
            .id(ElementId::Name(format!("home-card-{}", f.path.display()).into()))
            .size_full()
            .px(px(s.lead - 1.))
            .gap(px(s.name))
            .rounded(px(CARD_ROUND))
            .border_1()
            .border_color(mix(theme.border, edge, by))
            .bg(mix(self.card, lit, by))
            .when(!empty, |d| {
                d.cursor_pointer().child(hover_layer(light)).children(crate::widgets::press_light(CARD_ROUND - 1.)).on_click(cx.listener(move |_, _, window, cx| {
                    swallow_click(window, cx);
                    page.go(Some(to.clone()));
                    cx.notify();
                }))
            })
            .on_mouse_down(MouseButton::Right, move |ev: &MouseDownEvent, window, cx| {
                swallow_click(window, cx);
                menu(asked.clone(), ev.position, window, cx);
            })
            .child(div().flex_shrink_0().when(empty, |d| d.opacity(0.5)).child(icon))
            .child(crate::widgets::named(div().flex_1().min_w_0().text_size(px(s.text)).font_weight(FontWeight::SEMIBOLD).text_color(theme.foreground.opacity(if empty { 0.5 } else { 1. })), f.name.clone(), field))
            .when(!empty, |d| d.child(self.end(f.holds.to_string())))
            .into_any_element()
    }

    /// The head of the vault's own page: the part's name with how many it
    /// holds, or the two parts as tabs with the accent's line under the one
    /// open, as the sidebar has them.
    fn top<V: 'static>(&self, assets: bool, cx: &mut Context<V>) -> Option<AnyElement> {
        let (c, s, theme) = (self.c, &self.s, self.theme);
        let part = |assets: bool, ink: Hsla| {
            let (icon, name, holds) = if assets { ("icons/image.svg", t("Assets"), c.assets.as_ref().map_or(0, |a| a.1)) } else { ("icons/file-text.svg", t("Notes"), notes_in(c.tree)) };
            let icon = Icon::default().path(icon).with_size(px(s.icon - 2.)).flex_shrink_0().text_color(theme.muted_foreground);
            (icon, div().min_w_0().truncate().text_size(px(s.text)).font_weight(FontWeight::SEMIBOLD).text_color(ink).child(name), (holds > 0).then(|| self.end(holds.to_string())))
        };
        match self.head {
            Head::Bare => None,
            Head::Name => {
                let (icon, name, holds) = part(assets, theme.foreground);
                Some(h_flex().flex_shrink_0().mx(px(s.pad)).mt(px(self.head_air().0)).mb(px(self.head_air().1)).h(px(s.head)).px(px(s.lead)).gap(px(if in_hand() { hand(12.) } else { s.name })).child(div().when(!in_hand(), |d| d.w(px(s.icon))).flex_shrink_0().flex().justify_center().child(icon)).child(name.flex_1()).children(holds).into_any_element())
            }
            Head::Tabs => {
                let line = 0.5 * c.page.sided.get().map_or(if assets { 1. } else { 0. }, |at| at.now());
                let tab = |of: bool, cx: &mut Context<V>| {
                    let on = of == assets;
                    let (icon, name, holds) = part(of, if on { theme.foreground } else { theme.muted_foreground });
                    let page = c.page.clone();
                    h_flex()
                        .id(if of { "home-assets" } else { "home-notes" })
                        .relative()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .justify_center()
                        .gap(px(hand(7.)))
                        .cursor_pointer()
                        .children(crate::widgets::press_light(CARD_ROUND))
                        .on_click(cx.listener(move |_, _, window, cx| {
                            swallow_click(window, cx);
                            page.side(of);
                            cx.notify();
                        }))
                        .child(icon)
                        .child(name)
                        .children(holds)
                };
                Some(
                    h_flex()
                        .relative()
                        .flex_shrink_0()
                        .mx(px(s.pad + 4.))
                        .mb(px(self.head_h() - s.head - 3.))
                        .h(px(s.head + 3.))
                        .child(div().absolute().left_0().right_0().bottom_0().h(px(1.)).bg(theme.border))
                        .child(tab(false, cx))
                        .child(tab(true, cx))
                        .child(div().absolute().bottom_0().left(relative(line)).w(relative(0.5)).h(px(2.)).rounded(px(1.)).bg(theme.primary))
                        .when(c.page.sided.get().is_some_and(|at| !at.done()), |d| d.child(crate::widgets::next_frame()))
                        .into_any_element(),
                )
            }
        }
    }

    /// The row at a folder's head, which goes back to the page it is in.
    fn back<V: 'static>(&self, path: &Path, holds: usize, field: Option<AnyElement>, cx: &mut Context<V>) -> AnyElement {
        let (c, s, theme) = (self.c, &self.s, self.theme);
        let name = vault_name(path);
        let (page, menu, asked) = (c.page.clone(), c.menu.clone(), path.to_path_buf());
        let up = path.parent().filter(|p| *p != c.tree.path).map(Path::to_path_buf);
        let wash = theme.foreground.opacity(0.06);
        h_flex()
            .id(ElementId::Name(format!("home-back-{}", path.display()).into()))
            .flex_shrink_0()
            .relative()
            .mx(px(s.pad))
            .mt(px(self.head_air().0))
            .mb(px(self.head_air().1))
            .h(px(s.head))
            .px(px(s.lead))
            .gap(px(s.name))
            .rounded(px(CARD_ROUND))
            .cursor_pointer()
            .lights(format!("home-back-{}", path.display()), wash)
            .children(crate::widgets::press_light(CARD_ROUND))
            .on_click(cx.listener(move |_, _, window, cx| {
                swallow_click(window, cx);
                page.go(up.clone());
                cx.notify();
            }))
            .on_mouse_down(MouseButton::Right, move |ev: &MouseDownEvent, window, cx| {
                swallow_click(window, cx);
                menu(asked.clone(), ev.position, window, cx);
            })
            .map(|d| {
                if in_hand() {
                    return d.child(Icon::default().path("icons/arrow-left.svg").with_size(px(s.icon)).flex_shrink_0().text_color(theme.link));
                }
                // In the margin before the icons' column, so the folder's
                // icon and its name stand in the columns of what is in it.
                d.child(div().absolute().left_0().w(px(s.lead - 3.)).h_full().flex().items_center().justify_center().child(Icon::default().path("icons/chevron-left.svg").with_size(px(s.icon - 2.)).flex_shrink_0().text_color(theme.link)))
            })
            .child(self.icon(path, &name, cx))
            .child(crate::widgets::named(div().flex_1().min_w_0().text_size(px(s.text)).font_weight(FontWeight::SEMIBOLD).text_color(theme.foreground), name, field))
            .child(self.end(holds.to_string()))
            .into_any_element()
    }

    /// A row: a note by its name and its day, a file of the assets by its
    /// icon and its whole name, as the sidebar has it. It stands on the frame with no ground of
    /// its own, so one note alone is not taken for a wide card.
    fn row(&self, path: &Path, asset: Option<bool>, field: Option<AnyElement>) -> AnyElement {
        let (c, s, theme) = (self.c, &self.s, self.theme);
        let lined = in_hand();
        let picture = asset == Some(true);
        let asset = asset.is_some();
        let (name, icon) = if let Some(square) = c.square.filter(|_| picture) {
            (vault_name(path), div().flex_shrink_0().child(square(path)))
        } else if asset {
            let name = vault_name(path);
            let size = if lined { s.icon } else { 16. };
            let icon = crate::file_icons::of_file(&name, theme.mode.is_dark(), size).flex_shrink_0();
            (name, div().flex_shrink_0().child(icon))
        } else {
            let icon = Icon::default().path("icons/file-text.svg").with_size(px(s.icon - 2.)).flex_shrink_0().text_color(theme.muted_foreground.opacity(0.8));
            (vault::title(path), div().when(!lined, |d| d.w(px(s.icon))).flex_shrink_0().flex().justify_center().child(icon))
        };
        let lit = c.pressed == Some(path);
        let wash = self.wash();
        let (open, menu, pressed, asked) = (c.open.clone(), c.menu.clone(), path.to_path_buf(), path.to_path_buf());
        h_flex()
            .id(ElementId::Name(format!("home-row-{}", path.display()).into()))
            .size_full()
            .px(px(s.lead))
            // A file a level under its type's row, as far in as the sidebar's.
            .when(asset, |d| d.pl(px(if lined { hand(22. + 14.) + s.icon - 2. } else { s.lead + s.icon + s.name + LEVEL })))
            .gap(px(if asset && !lined && !picture { 6. } else if asset { hand(8.) } else if lined { hand(12.) } else { s.name }))
            .rounded(px(ROW_ROUND))
            .cursor_pointer()
            .lights_or(format!("home-row-{}", path.display()), lit, wash, wash)
            .children(crate::widgets::press_light(ROW_ROUND))
            .on_click(move |_, window, cx| {
                swallow_click(window, cx);
                // The page is drawn by the view the press belongs to.
                let (open, path) = (open.clone(), pressed.clone());
                window.defer(cx, move |window, cx| open(path, window, cx));
            })
            .on_mouse_down(MouseButton::Right, move |ev: &MouseDownEvent, window, cx| {
                swallow_click(window, cx);
                menu(asked.clone(), ev.position, window, cx);
            })
            .child(icon)
            .child(crate::widgets::named(div().flex_1().min_w_0().text_size(px(s.text)).text_color(theme.foreground.opacity(if asset { 0.88 } else { 0.82 })), name, field))
            // On its way from iCloud, as the tree's row says it.
            .when(c.waiting == Some(path), |d| {
                d.child(super::library::coming(hand(14.), theme.foreground))
            })
            .when(!asset, |d| d.child(self.end(c.page.day(path))))
            .into_any_element()
    }

    /// A folder's own icon in its color.
    fn icon<V: 'static>(&self, path: &Path, name: &str, cx: &mut Context<V>) -> AnyElement {
        crate::folder_look::icon_at(path, name, self.s.icon, self.theme.mode.is_dark(), self.theme, cx)
    }

    /// What stands at a row's or a card's end.
    fn end(&self, words: impl Into<SharedString>) -> Div {
        div().flex_shrink_0().text_size(px(self.s.small)).text_color(self.theme.muted_foreground).child(words.into())
    }
}

#[cfg(test)]
mod tests {
    use super::{across, entry_at, standing};
    use onyx_core::vault::Entry;
    use std::path::{Path, PathBuf};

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
        assert_eq!(super::notes_in(&tree), 2);
        assert!(entry_at(&tree, Path::new("/v/a/b")).is_some());
    }

    #[test]
    fn the_cards_follow_the_room() {
        assert_eq!([622., 498., 343., 374., 120.].map(|w| across(w, 10.)), [3, 3, 2, 2, 1]);
    }
}
