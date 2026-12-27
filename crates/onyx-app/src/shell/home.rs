//! The vault's page under a finger, on an iPhone and an iPad (`docs/window.md`,
//! The vault's page under a finger): one column that scrolls, the garden over
//! it. The vault's name is its title, the container's name stands over that,
//! and the two are one button, which opens the list of every container's
//! vaults: a vault chosen there is shown, whichever container it is in. Under
//! the title are the notes written last, as cards that go sideways, then the
//! folders, the assets as the last of them, and the notes in no folder. Search
//! and New Note stand at the foot. A folder's page comes in over it from the
//! right.
//!
//! When each note was written, and the first words of the last few, are read
//! off the window's thread (`Read`) and kept for each vault, so nothing is
//! asked of the disk as a frame is built.

use std::cell::Cell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_component::scroll::ScrollableElement as _;
use gpui_component::{h_flex, v_flex, ActiveTheme as _, Icon, Sizable as _};

use onyx_core::preview::FileType;
use onyx_core::shelves::Shelf;
use onyx_core::vault::{self, Entry as Leaf};

use super::contents::{entry_at, notes_in, standing};
use super::library::{shelf_icon, shelf_title, vault_badge, vault_list, vault_name};
use super::{edge_fade, garden, greeting, landing::nothing_yet, NameAt, NewFolder, NewNote, Shell, CARD_R, HAND_TITLE_H};
use crate::i18n::t;
use crate::widgets::{choice_pill, press_light, swallow_click, Glide, Press, SLIDE};

/// Whether the vault's page is this one.
pub(super) const HERE: bool = cfg!(target_os = "ios");

/// The widest the page's column is, the garden's own.
const COLUMN: f32 = 640.;
/// The words' room from the screen's sides, and a lit shape's round the words
/// of a wide page, which has no side to go to.
const GUTTER: f32 = 20.;
const OUT: f32 = 12.;
/// A row, a heading's line, and the room round the line between the folders
/// and the notes.
const ROW: f32 = 52.;
const HEADING: f32 = 44.;
const LINE: f32 = 17.;
/// The title: its two lines and the room round them.
const TITLE: f32 = 89.;
/// The cards: a compact window's and a wide one's, and the room round the row.
const CARD: (f32, f32) = (158., 164.);
const CARD_WIDE: (f32, f32) = (146., 150.);
const CARDS_OVER: f32 = 12.;
const CARDS_UNDER: f32 = 10.;
/// The foot's buttons, and the room under them.
const FOOT: f32 = 52.;
const FOOT_LEAST: f32 = 12.;
/// How many notes are on cards.
const LAST: usize = 6;
/// The list of the vaults: its corners, its rows' heights, and how wide it is
/// where it drops from a wide page's title.
const SHEET_ROUND: f32 = 34.;
const SHEET_HEAD: f32 = 22.;
const SHEET_GROUP: f32 = 48.;
const SHEET_VAULT: f32 = 56.;
const SHEET_LIST_W: f32 = 340.;
/// Drawn past the view at either end.
const OVER: f32 = 300.;

/// A note on a card: when it was written, and its first words, once they are
/// on the device.
#[derive(Clone, PartialEq, Debug)]
struct Last {
    path: PathBuf,
    at: SystemTime,
    words: Option<SharedString>,
}

/// What the disk says of a vault's notes: when each was last written, and the
/// last few with their words.
#[derive(Clone, Default, PartialEq)]
struct Read {
    times: HashMap<PathBuf, SystemTime>,
    last: Vec<Last>,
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
        if newest.len() > LAST {
            newest.select_nth_unstable_by(LAST - 1, order);
            newest.truncate(LAST);
        }
        newest.sort_by(order);
        let last = newest
            .into_iter()
            .map(|(path, at)| {
                let kept = was.and_then(|w| w.last.iter().find(|l| l.path == *path && l.at == at)).and_then(|l| l.words.clone());
                let words = kept.or_else(|| vault::at_hand(path).then(|| vault::read(path).ok()).flatten().map(|text| onyx_core::first::words(&text, &vault::title(path)).into()));
                Last { path: path.clone(), at, words }
            })
            .collect();
        Self { times, last }
    }
}

/// Every note of a tree.
fn notes_of(entry: &Leaf, out: &mut Vec<PathBuf>) {
    for c in &entry.children {
        if c.dir { notes_of(c, out) } else { out.push(c.path.clone()) }
    }
}

/// What this page keeps between frames.
#[derive(Default)]
pub(crate) struct Home {
    /// Which vault shown this is, counted.
    pub(super) serial: usize,
    /// The list of the vaults: on its way or there, whether it is coming, how
    /// far down a finger has it, and the finger's last move and speed.
    sheet: Option<Glide>,
    sheet_open: bool,
    sheet_pull: f32,
    sheet_swipe: Option<(Instant, f32)>,
    sheet_scroll: ScrollHandle,
    sheet_at: Rc<Cell<Bounds<Pixels>>>,
    /// How many notes each vault holds, as the list last had them read.
    counts: HashMap<PathBuf, usize>,
    counting: Option<Task<()>>,
    /// A vault made in the list and being named there, shown once it is.
    pub(super) fresh: Option<PathBuf>,
    read: HashMap<PathBuf, Arc<Read>>,
    /// The reading under way, and whether it is of the whole vault: a part
    /// asked for meanwhile is read with it.
    reading: Option<Task<()>>,
    whole: bool,
    /// The cards' row, a vault each.
    cards: std::cell::RefCell<HashMap<PathBuf, ScrollHandle>>,
    title_at: Rc<Cell<Bounds<Pixels>>>,
    foot_at: [Rc<Cell<Bounds<Pixels>>>; 2],
    /// Where the row being named begins in its page, and how tall it is.
    named: Cell<Option<(f32, f32)>>,
}

/// Where the page's words stand: the page's width, the words' left edge and
/// room, how far a lit shape goes past them and how round it is.
#[derive(Clone, Copy)]
struct Col {
    page: f32,
    left: f32,
    wide: f32,
    out: f32,
    round: f32,
}

impl Col {
    fn of(page: f32, compact: bool) -> Self {
        if compact {
            let wide = (page - 2. * GUTTER).min(COLUMN - 2. * GUTTER);
            let left = ((page - wide) / 2.).round();
            Self { page, left, wide, out: left, round: 0. }
        } else {
            let wide = (page - 2. * (GUTTER + OUT)).min(COLUMN);
            Self { page, left: ((page - wide) / 2.).round(), wide, out: OUT, round: 12. }
        }
    }
}

/// How far the page has gone from the title's name being under the title row
/// to being in it.
fn passed_title(y: f32, garden: f32) -> f32 {
    ((y - (garden + 28.)) / 40.).clamp(0., 1.)
}

/// A folder's name the same way.
fn passed_head(y: f32) -> f32 {
    ((y - 26.) / 30.).clamp(0., 1.)
}

/// The day something was written, and for today the time after it.
fn day_and_time(at: SystemTime) -> String {
    let when: chrono::DateTime<chrono::Local> = at.into();
    let day = crate::i18n::day(at);
    if when.date_naive() == chrono::Local::now().date_naive() { format!("{day} {}", when.format("%-H:%M")) } else { day }
}

impl Shell {
    /// Whether what shows is this page.
    pub(super) fn hand_home(&self) -> bool {
        HERE && self.shown.is_none()
    }

    /// The folder's page showing, by the page over it: what the back button
    /// and the swipe from the edge go to.
    pub(super) fn hand_back(&self) -> Option<Option<PathBuf>> {
        if !self.hand_home() || self.sidebar_open {
            return None;
        }
        let root = self.vault_root()?;
        let at = self.home.folder()?;
        Some(at.parent().filter(|p| *p != root && at != vault::assets(root)).map(Path::to_path_buf))
    }

    // -- what the disk says of the notes ------------------------------------

    /// When the vault's notes were written and the last few's words, read off
    /// the window's thread: all of them, or only those just written.
    pub(super) fn read_notes(&mut self, only: Option<Vec<PathBuf>>, cx: &mut Context<Self>) {
        if !HERE {
            return;
        }
        let Some(v) = &self.vault else { return };
        let root = v.root.clone();
        let was = self.hand.read.get(&root).cloned();
        let only = only.filter(|_| was.is_some() && !(self.hand.whole && self.hand.reading.is_some()));
        let mut notes = Vec::new();
        if only.is_none() {
            notes_of(&v.tree, &mut notes);
        }
        self.hand.whole = only.is_none();
        let from = was.clone();
        let work = cx.background_spawn(async move { Read::of(&notes, from.as_deref(), only.as_deref()) });
        self.hand.reading = Some(cx.spawn(async move |this, cx| {
            let read = work.await;
            let _ = this.update(cx, |s, cx| {
                s.hand.whole = false;
                if was.as_deref() != Some(&read) {
                    s.hand.read.insert(root, Arc::new(read));
                    cx.notify();
                }
            });
        }));
    }

    // -- the page -----------------------------------------------------------

    pub(super) fn render_hand_home(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let ground = self.hand_page_ground(&theme);
        // A wide page's foot is its card's, and as round.
        let round = if self.compact { px(0.) } else { CARD_R };
        let col = Col::of(if self.compact { f32::from(self.room.width) } else { self.page_w }, self.compact);
        let Some(v) = &self.vault else {
            return div().size_full().relative().overflow_hidden().rounded_b(round).bg(ground).child(self.hand_no_vault(&col, window, cx)).into_any_element();
        };
        let assets = vault::assets(&v.root);
        let asked = self.home.folder();
        let at = if asked.as_ref() == Some(&assets) { asked } else { standing(&v.tree, asked) };
        self.home.set_up(at.as_ref().filter(|a| **a != assets).and_then(|a| a.parent()).filter(|p| *p != v.root).map(Path::to_path_buf));
        self.hand.named.set(None);
        let turn = self.home.turn().map(|(was, t)| (if was.as_ref() == Some(&assets) { was } else { standing(&v.tree, was) }, t)).filter(|(was, _)| *was != at);
        let page = |shell: &Self, of: &Option<PathBuf>, shows: bool, window: &mut Window, cx: &mut Context<Self>| match of {
            Some(p) if *p == assets => shell.hand_assets(&assets, &col, shows, cx),
            of => shell.hand_page(of, &col, shows, window, cx),
        };
        let held = div().size_full().relative().overflow_hidden().rounded_b(round).bg(ground);
        let Some((was, t)) = turn else { return held.child(page(self, &at, true, window, cx)).into_any_element() };
        // The deeper of the two is over the other, and the one under it goes
        // a little of the way: both whole, since what moves does not fade.
        let into = at.as_ref().is_some_and(|a| was.as_ref().is_none_or(|w| a.starts_with(w)));
        let (over, under, out) = if into { (&at, &was, 1. - t) } else { (&was, &at, t) };
        let under = page(self, under, !into, window, cx);
        let over = page(self, over, into, window, cx);
        let w = col.page;
        held.child(div().absolute().top_0().left(px((-0.3 * w * (1. - out)).round())).w(px(w)).h_full().child(under))
            .child(div().absolute().top_0().left(px((w * out).round())).w(px(w)).h_full().rounded_b(round).bg(ground).child(over).child(div().absolute().top_0().bottom(round).left(px(-1.)).w(px(1.)).bg(theme.border)))
            .when(!self.home.pulled(), |d| d.child(crate::widgets::next_frame()))
            .into_any_element()
    }

    /// The page's ground: a wide one stands on its card's, as a note's page does.
    fn hand_page_ground(&self, theme: &gpui_component::Theme) -> Hsla {
        if self.compact { theme.background } else { super::page_ground(theme) }
    }

    /// How wide the garden is drawn and how tall: past both sides of an
    /// iPhone's screen, its own column's width on a wide page.
    fn hand_garden(&self, col: &Col) -> (f32, f32) {
        let w = if self.compact { col.page.min(COLUMN) + 18. } else { col.wide };
        (w, garden::tall(w))
    }

    /// The vault's own page, or a folder's.
    fn hand_page(&self, at: &Option<PathBuf>, col: &Col, shows: bool, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(v) = &self.vault else { return div().into_any_element() };
        let theme = cx.theme().clone();
        let dark = theme.mode.is_dark();
        let scroll = self.home.scroll(at);
        if shows {
            self.scrollers.name(&scroll);
        }
        let read = self.hand.read.get(&v.root).cloned();
        let entry = at.as_ref().and_then(|p| entry_at(&v.tree, p)).unwrap_or(&v.tree);
        let children = entry.children.as_slice();
        let mut b = Body::new(&scroll);

        match at {
            None => {
                let (w, tall) = self.hand_garden(col);
                let left = if self.compact { (col.page.min(COLUMN) - col.page) / -2. - 12.5 * w / 420. } else { col.left };
                b.put(tall, || div().absolute().left(px(left)).child(garden::garden(&self.home_fig, w, self.hand_page_ground(&theme), &theme, cx.entity_id())).into_any_element());
                b.y += 8.;
                if !self.compact {
                    b.put(48., || self.hand_greeting(col, window, cx));
                    b.y += 6.;
                }
                b.put(TITLE, || self.hand_name(Some(&v.root), col, cx));
                self.hand_cards(&mut b, read.as_deref(), notes_in(&v.tree) > 0, col, cx);
                b.put(HEADING, || {
                    h_flex()
                        .absolute()
                        .left(px(col.left))
                        .w(px(col.wide))
                        .h_full()
                        .child(div().flex_1().text_size(px(14.)).font_weight(FontWeight::SEMIBOLD).text_color(theme.muted_foreground).child(t("Folders")))
                        .child(self.hand_new_folder(cx))
                        .into_any_element()
                });
            }
            Some(p) => {
                b.y += 14.;
                b.put(42., || self.hand_head(p, folder_icon(p, 30., &theme, cx), NameAt::Page, col, true, cx));
                b.y += 12.;
            }
        }

        // The folders, two to a line on a wide page, and Assets the last of
        // the vault's own.
        let folds: Vec<&Leaf> = children.iter().filter(|e| e.dir).collect();
        let files: Vec<&Leaf> = children.iter().filter(|e| !e.dir).collect();
        let count = folds.len() + at.is_none() as usize;
        let per = if self.compact { 1 } else { 2 };
        let gap = 2. * OUT + 8.;
        let each = if per == 1 { col.wide } else { ((col.wide - gap) / 2.).floor() };
        for line in 0..count.div_ceil(per) {
            let top = b.y;
            let shown = b.put(ROW, || {
                let mut row = div().absolute().inset_0();
                for ix in line * per..((line + 1) * per).min(count) {
                    let place = Col { left: col.left + (ix % per) as f32 * (each + gap), wide: each, ..*col };
                    let cell = match folds.get(ix) {
                        Some(f) => {
                            let to = f.path.clone();
                            self.hand_row(&f.path, Some(folder_icon(&f.path, 23., &theme, cx)), f.name.clone().into(), notes_in(f).to_string().into(), &place, cx, move |this, _, cx| {
                                this.home.go(Some(to.clone()));
                                cx.notify();
                            })
                        }
                        None => {
                            let to = vault::assets(&v.root);
                            let icon = Icon::default().path("icons/image.svg").with_size(px(23.)).flex_shrink_0().text_color(theme.muted_foreground).into_any_element();
                            self.hand_row(&to.clone(), Some(icon), t("Assets").into(), self.library.count().to_string().into(), &place, cx, move |this, _, cx| {
                                this.home.go(Some(to.clone()));
                                cx.notify();
                            })
                        }
                    };
                    row = row.child(cell);
                }
                row.into_any_element()
            });
            let _ = shown;
            for f in folds.iter().skip(line * per).take(per) {
                self.hand_named(&f.path, top);
            }
        }
        if count > 0 && !files.is_empty() {
            b.put(LINE, || div().absolute().left(px(col.left)).w(px(col.wide)).top(px(8.)).h(px(1.)).bg(if dark { theme.foreground.opacity(0.11) } else { theme.border }).into_any_element());
        }
        for f in &files {
            self.hand_named(&f.path, b.y);
            b.put(ROW, || {
                let to = f.path.clone();
                let day: SharedString = read.as_ref().and_then(|r| r.times.get(&f.path)).map(|at| crate::i18n::day(*at)).unwrap_or_default().into();
                self.hand_row(&f.path, None, vault::title(&f.path).into(), day, col, cx, move |this, window, cx| this.open_note(to.clone(), window, cx))
            });
        }
        if at.is_none() && children.is_empty() {
            b.y += 40.;
            b.put(40., || div().absolute().left_0().w_full().flex().justify_center().child(nothing_yet(&self.look, t("Folders and notes go here…"), &theme)).into_any_element());
        }
        self.hand_stand(format!("hand-page-{}", at.as_deref().unwrap_or(&v.root).display()), b, &scroll, at.is_some(), &theme)
    }

    /// The assets' page: a row for each category, its files under it once it
    /// is pressed.
    fn hand_assets(&self, dir: &Path, col: &Col, shows: bool, cx: &mut Context<Self>) -> AnyElement {
        let Some(v) = &self.vault else { return div().into_any_element() };
        let theme = cx.theme().clone();
        let scroll = self.home.scroll(&Some(dir.to_path_buf()));
        if shows {
            self.scrollers.name(&scroll);
        }
        let mut b = Body::new(&scroll);
        b.y += 14.;
        let icon = Icon::default().path("icons/image.svg").with_size(px(30.)).flex_shrink_0().text_color(theme.muted_foreground).into_any_element();
        b.put(42., || self.hand_head(dir, icon, NameAt::Page, col, false, cx));
        b.y += 12.;
        let mut moving = false;
        for (shelf, files) in self.library.shelves() {
            let shelf = *shelf;
            let (open, out) = self.home.fold(&v.root, shelf);
            b.put(ROW, || self.hand_shelf(&v.root, shelf, open, files.len(), col, cx));
            if out == 0. {
                continue;
            }
            moving |= out < 1.;
            // As much of its files as the fold has let out.
            let tall = (files.len() as f32 * ROW * out).round();
            let from = b.y;
            let mut inside = div().absolute().left_0().w_full().h(px(tall)).overflow_hidden();
            for (ix, (path, of)) in files.iter().enumerate() {
                let y = ix as f32 * ROW;
                self.hand_named(path, from + y);
                if y < tall && b.sees(from + y, ROW) {
                    let icon = if *of == FileType::Picture { self.square(path, &theme) } else { crate::file_icons::of_file(&vault_name(path), theme.mode.is_dark(), 23.).flex_shrink_0().into_any_element() };
                    let (to, name) = (path.clone(), vault_name(path));
                    let place = Col { left: col.left + 37., wide: col.wide - 37., out: if self.compact { col.left + 37. } else { col.out }, ..*col };
                    let row = self.hand_row(path, Some(div().w(px(32.)).flex_shrink_0().flex().justify_center().child(icon).into_any_element()), name.into(), SharedString::default(), &place, cx, move |this, window, cx| this.open_note(to.clone(), window, cx));
                    inside = inside.child(div().absolute().left_0().w_full().top(px(y)).h(px(ROW)).child(row));
                }
            }
            b.put(tall, || inside.into_any_element());
        }
        if self.library.listed && self.library.shelves().is_empty() {
            b.y += 40.;
            b.put(40., || div().absolute().left_0().w_full().flex().justify_center().child(nothing_yet(&self.look, t("Pictures and files go here…"), &theme)).into_any_element());
        }
        let page = self.hand_stand(format!("hand-page-{}", dir.display()), b, &scroll, true, &theme);
        if moving { div().size_full().child(page).child(crate::widgets::next_frame()).into_any_element() } else { page }
    }

    /// A page as it stands: its scroller, the fades at its top and its foot,
    /// and on a folder's page the bar, between the two. The vault's own has
    /// none: its cards run to the screen's edge, where the bar would lie on them.
    fn hand_stand(&self, name: String, b: Body, scroll: &ScrollHandle, bar: bool, theme: &gpui_component::Theme) -> AnyElement {
        let name: SharedString = name.into();
        let foot = self.hand_foot_room();
        div()
            .size_full()
            .relative()
            .child(div().id(ElementId::Name(name)).size_full().relative().top(self.scrollers.stretches.of(scroll)).overflow_y_scroll().track_scroll(scroll).child(div().relative().w_full().h(px(b.y + foot + 26.)).children(b.out)))
            .child(edge_fade(scroll, self.hand_page_ground(theme), true, px(0.)))
            .child(self.hand_fade(theme))
            .when(bar, |d| d.child(div().absolute().left_0().right_0().top(px(8.)).bottom(px(foot + 8.)).vertical_scrollbar(scroll)))
            .into_any_element()
    }

    /// What the foot's buttons take of the page, from the screen's edge, or
    /// the keyboard while a name is written.
    fn hand_foot_room(&self) -> f32 {
        if self.keys_out {
            return f32::from(self.foot()) + 8.;
        }
        self.hand_foot_in() + FOOT
    }

    /// The room under the foot's buttons.
    fn hand_foot_in(&self) -> f32 {
        if self.compact { f32::from(self.safe.bottom).max(FOOT_LEAST) } else { 24. }
    }

    /// The page gone under the foot's two buttons, so no row is read through
    /// or beside them.
    fn hand_fade(&self, theme: &gpui_component::Theme) -> impl IntoElement {
        let tall = if self.keys_out { 0. } else { self.hand_foot_in() + FOOT + if f32::from(self.safe.bottom) > 0. { 52. } else { 40. } };
        let ground = self.hand_page_ground(theme);
        div().absolute().left_0().right_0().bottom_0().h(px(tall)).child(div().absolute().left_0().right_0().bottom_0().h(relative(0.58)).rounded_b(if self.compact { px(0.) } else { CARD_R }).bg(ground)).child(div().absolute().left_0().right_0().top_0().h(relative(0.42)).bg(linear_gradient(180., linear_color_stop(ground.opacity(0.), 0.), linear_color_stop(ground, 1.))))
    }

    /// Where a row being named begins in its page, for the keyboard to leave
    /// it in sight (`hand_keep_name`).
    fn hand_named(&self, path: &Path, top: f32) {
        if self.rename_at == NameAt::Page && self.rename.as_deref() == Some(path) {
            self.hand.named.set(Some((top, ROW)));
        }
    }

    /// The row being named brought clear of the keyboard and the page's top.
    pub(super) fn hand_keep_name(&self) {
        let Some((top, tall)) = self.hand.named.get().filter(|_| self.hand_home() && self.rename.is_some()) else { return };
        let scroll = self.home.scroll(&self.home.folder());
        let view = f32::from(scroll.bounds().size.height) - self.hand_foot_room();
        let y = -f32::from(scroll.offset().y);
        let to = if top < y + 24. { top - 24. } else if top + tall + 12. > y + view { top + tall + 12. - view } else { return };
        scroll.set_offset(point(px(0.), px(-to.max(0.))));
    }

    /// A row: what it wears, its name and what stands at its end; the whole
    /// of its line is pressed, and held is its menu.
    #[allow(clippy::too_many_arguments)]
    fn hand_row(&self, path: &Path, icon: Option<AnyElement>, name: SharedString, end: SharedString, col: &Col, cx: &mut Context<Self>, press: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static) -> AnyElement {
        let theme = cx.theme().clone();
        let held = self.menus.open.is_some() && self.pressed.as_deref() == Some(path);
        let field = self.naming_at(path, NameAt::Page, 17., cx);
        let asked = path.to_path_buf();
        let coming = self.fetching.as_deref() == Some(path);
        h_flex()
            .id(ElementId::Name(format!("hand-row-{}", path.display()).into()))
            .absolute()
            .left(px(col.left - col.out))
            .w(px(col.wide + 2. * col.out))
            .h_full()
            .px(px(col.out))
            .gap(px(14.))
            .rounded(px(col.round))
            .when(held, |d| d.bg(theme.foreground.opacity(0.06)))
            .cursor_pointer()
            .children(press_light(col.round))
            .on_click(cx.listener(move |this, _, window, cx| {
                swallow_click(window, cx);
                press(this, window, cx);
            }))
            .on_mouse_down(MouseButton::Right, cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                swallow_click(window, cx);
                if this.vault_root().is_none_or(|r| asked != vault::assets(r)) {
                    this.home_menu(asked.clone(), ev.position, window, cx);
                }
            }))
            .children(icon)
            .child(crate::widgets::named(div().flex_1().min_w_0().text_size(px(17.)).text_color(theme.foreground), name, field))
            .when(coming, |d| d.child(super::library::coming(17., theme.foreground)))
            .when(!coming && !end.is_empty(), |d| d.child(div().flex_shrink_0().text_size(px(15.)).text_color(theme.muted_foreground).child(end)))
            .into_any_element()
    }

    /// A category of the assets: pressed, its files come out under it.
    fn hand_shelf(&self, root: &Path, of: Shelf, open: bool, holds: usize, col: &Col, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let (vault, dir) = (root.to_path_buf(), of.dir(root));
        h_flex()
            .id(ElementId::Name(format!("hand-shelf-{of:?}").into()))
            .absolute()
            .left(px(col.left - col.out))
            .w(px(col.wide + 2. * col.out))
            .h_full()
            .px(px(col.out))
            .gap(px(14.))
            .rounded(px(col.round))
            .cursor_pointer()
            .children(press_light(col.round))
            .on_click(cx.listener(move |this, _, window, cx| {
                swallow_click(window, cx);
                this.home.turn_fold(&vault, of);
                let view = cx.entity().downgrade();
                window.defer(cx, move |_, cx| {
                    let _ = view.update(cx, |s, cx| s.draw_thumbs(cx));
                });
                cx.notify();
            }))
            .on_mouse_down(MouseButton::Right, cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                swallow_click(window, cx);
                this.home_menu(dir.clone(), ev.position, window, cx);
            }))
            .child(shelf_icon(of, theme.mode.is_dark(), 23., &theme))
            .child(div().flex_1().min_w_0().truncate().text_size(px(17.)).text_color(theme.foreground).child(shelf_title(of)))
            .child(div().flex_shrink_0().text_size(px(15.)).text_color(theme.muted_foreground).child(holds.to_string()))
            .child(Icon::default().path(if open { "icons/chevron-down.svg" } else { "icons/chevron-right.svg" }).with_size(px(14.)).flex_shrink_0().text_color(theme.muted_foreground))
            .into_any_element()
    }

    /// The head of a folder's page: its icon, its name in the words' face,
    /// and New Folder where one can be made in it. A wide page, which has no
    /// title row of its own, has the way back before it.
    fn hand_head(&self, path: &Path, icon: AnyElement, at: NameAt, col: &Col, folds: bool, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let own = self.vault_root().is_some_and(|r| vault::assets(r) == path);
        let name: SharedString = if own { t("Assets").into() } else { vault_name(path).into() };
        let field = self.hand_field(path, at, 29., cx).filter(|_| !own);
        let back = (!self.compact).then(|| {
            div()
                .id("hand-back")
                .size(px(44.))
                .ml(px(-12.))
                .mr(px(-8.))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .relative()
                .rounded_full()
                .children(press_light(999.))
                .child(Icon::default().path("icons/chevron-left.svg").with_size(px(22.)).text_color(theme.foreground))
                .on_click(cx.listener(|this, _, window, cx| {
                    swallow_click(window, cx);
                    this.hand_go_back(cx);
                }))
        });
        let words = self.look.styled_at(name, theme.foreground, FontWeight::BOLD);
        h_flex()
            .absolute()
            .left(px(col.left))
            .w(px(col.wide))
            .h_full()
            .gap(px(13.))
            .children(back)
            .child(icon)
            .child(div().flex_1().min_w_0().flex().child(self.hand_words(words, field, 29., 42.)))
            .when(folds, |d| d.child(self.hand_new_folder(cx)))
            .into_any_element()
    }

    /// A name in the words' face, or the field it is written in, on the same
    /// pixels.
    fn hand_words(&self, words: StyledText, field: Option<AnyElement>, size: f32, line: f32) -> Div {
        // A hair up, on the middle of the mark beside them.
        let place = div().relative().top(px(-1.5)).min_w_0().text_size(px(size)).line_height(px(line)).font(Font { weight: FontWeight::BOLD, ..self.look.words() });
        match field {
            Some(field) => place.flex_1().flex().child(field),
            None => place.truncate().child(words),
        }
    }

    fn hand_field(&self, path: &Path, at: NameAt, size: f32, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.naming_at(path, at, size, cx)
    }

    /// New Folder, in the folder showing.
    fn hand_new_folder(&self, cx: &mut Context<Self>) -> AnyElement {
        let ink = cx.theme().muted_foreground;
        div()
            .id("hand-new-folder")
            .relative()
            .size(px(44.))
            // Its icon ends where the counts do.
            .mr(px(-11.))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .cursor_pointer()
            .children(press_light(999.))
            .child(Icon::default().path("icons/folder-plus.svg").with_size(px(20.)).text_color(ink))
            .on_click(cx.listener(|this, _, window, cx| {
                swallow_click(window, cx);
                this.new_folder(&NewFolder, window, cx)
            }))
            .into_any_element()
    }

    /// The container's name over the vault's, one button: the list of the
    /// vaults. Held, it is the vault's menu, whose Rename writes the name
    /// where it stands.
    fn hand_name(&self, root: Option<&Path>, col: &Col, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let muted = theme.muted_foreground;
        let container = self.container();
        let (icon, kept) = container.as_deref().map(|c| (container_icon(c), crate::sys::container_name(c))).unwrap_or(("icons/folder.svg".into(), String::new()));
        let name: SharedString = root.map_or_else(|| "Onyx".into(), |r| vault_name(r).into());
        let mark = root.map(|r| vault_badge(r, &name, 38., &theme, cx));
        let field = root.and_then(|r| self.hand_field(r, NameAt::Vault, 33., cx));
        let writing = field.is_some();
        let (asked, place) = (root.map(Path::to_path_buf), self.hand.title_at.clone());
        // The page's words begin where the button's do.
        let (left, pad) = (col.left - OUT, OUT);
        v_flex()
            .id("hand-title")
            .absolute()
            .left(px(left))
            .w(px(col.wide + 2. * OUT))
            .h_full()
            .px(px(pad))
            .pt(px(9.))
            .rounded(px(18.))
            .cursor_pointer()
            .when(!writing, |d| {
                d.children(press_light(18.)).on_click(cx.listener(|this, _, window, cx| {
                    swallow_click(window, cx);
                    this.toggle_vaults(window, cx);
                }))
            })
            .when_some(asked, |d, root| {
                d.on_mouse_down(MouseButton::Right, cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                    swallow_click(window, cx);
                    this.show_vault_menu(root.clone(), NameAt::Vault, ev.position, cx);
                }))
            })
            .child(canvas(move |b, _, _| place.set(b), |_, _, _, _| ()).absolute().inset_0())
            .child(h_flex().h(px(20.)).gap(px(6.)).text_size(px(15.)).font_weight(FontWeight::MEDIUM).text_color(muted).child(Icon::default().path(icon).with_size(px(17.)).flex_shrink_0()).child(div().min_w_0().truncate().child(kept)))
            .child(
                h_flex()
                    .mt(px(7.))
                    .h(px(42.))
                    .gap(px(12.))
                    .children(mark)
                    .child(self.hand_words(self.look.styled_at(name, theme.foreground, FontWeight::BOLD), field, 33., 42.))
                    .when(!writing, |d| d.child(Icon::default().path("icons/chevron-down.svg").with_size(px(19.)).flex_shrink_0().text_color(muted))),
            )
            .into_any_element()
    }

    /// The notes written last, a card each, in a row that goes sideways.
    fn hand_cards(&self, b: &mut Body, read: Option<&Read>, some: bool, col: &Col, cx: &mut Context<Self>) {
        if !some || read.is_some_and(|r| r.last.is_empty()) {
            b.y += 6.;
            return;
        }
        let (w, h) = if self.compact { CARD } else { CARD_WIDE };
        // Their room is there before they are read.
        b.put(CARDS_OVER + h + CARDS_UNDER, || {
            let Some(read) = read else { return div().into_any_element() };
            let theme = cx.theme().clone();
            let root = self.vault_root().unwrap_or(Path::new("")).to_path_buf();
            let scroll = self.hand.cards.borrow_mut().entry(root.clone()).or_default().clone();
            let cards = read.last.iter().map(|l| self.hand_card(l, w, h, &theme, cx)).collect::<Vec<_>>();
            let (left, wide, lead) = if self.compact { (0., col.page, col.left) } else { (col.left, col.wide, 0.) };
            let side = scroll.clone();
            let row = div()
                .absolute()
                .top(px(CARDS_OVER))
                .left(px(left))
                .w(px(wide))
                .h(px(h))
                .child(h_flex().id("hand-cards").size_full().overflow_x_scroll().track_scroll(&scroll).child(h_flex().flex_shrink_0().px(px(lead)).gap(px(10.)).children(cards)))
                // It goes sideways inside the page, and says so (`scroll.rs`).
                .child(canvas(|b, window, _| window.insert_hitbox(b, HitboxBehavior::Normal), move |_, hitbox, window, cx| gpui_component::scroll::name_side_handle(&hitbox, &side, window, cx)).absolute().inset_0())
                .when(!self.compact, |d| d.child(crate::tabs::side_fade(&scroll, self.hand_page_ground(&theme), true)).child(crate::tabs::side_fade(&scroll, self.hand_page_ground(&theme), false)));
            // They fade in where they stand the first time a vault's are read.
            crate::widgets::page_in(format!("hand-cards-{}", root.display()), row)
        });
    }

    fn hand_card(&self, l: &Last, w: f32, h: f32, theme: &gpui_component::Theme, cx: &mut Context<Self>) -> AnyElement {
        let ground = hand_ground(theme);
        let (to, asked) = (l.path.clone(), l.path.clone());
        let held = self.menus.open.is_some() && self.pressed.as_ref() == Some(&l.path);
        let coming = self.fetching.as_ref() == Some(&l.path);
        let fade = linear_gradient(180., linear_color_stop(ground.opacity(0.), 0.), linear_color_stop(ground, 1.));
        v_flex()
            .id(ElementId::Name(format!("hand-card-{}", l.path.display()).into()))
            .relative()
            .flex_shrink_0()
            .w(px(w))
            .h(px(h))
            .px(px(14.))
            .pt(px(13.))
            .pb(px(7.))
            .rounded(px(16.))
            .border_1()
            .border_color(theme.border)
            .bg(if held { ground.blend(theme.foreground.opacity(0.05)) } else { ground })
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, window, cx| {
                swallow_click(window, cx);
                this.open_note(to.clone(), window, cx);
            }))
            .on_mouse_down(MouseButton::Right, cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                swallow_click(window, cx);
                this.home_menu(asked.clone(), ev.position, window, cx);
            }))
            .child(div().flex_shrink_0().text_size(px(16.5)).line_height(px(22.)).overflow_hidden().text_ellipsis().line_clamp(2).child(self.look.styled_at(vault::title(&l.path), theme.foreground, FontWeight::BOLD)))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .mt(px(7.))
                    .overflow_hidden()
                    .text_size(px(13.5))
                    .line_height(px(21.))
                    .children(l.words.clone().map(|words| self.look.styled(words, theme.muted_foreground)))
                    .child(div().absolute().left_0().right_0().bottom_0().h(relative(0.4)).bg(fade)),
            )
            .child(h_flex().flex_shrink_0().h(px(20.)).mt(px(4.)).text_size(px(13.)).text_color(theme.muted_foreground).child(div().min_w_0().truncate().child(day_and_time(l.at))).when(coming, |d| d.child(div().flex_1()).child(super::library::coming(15., theme.foreground))))
            .children(press_light(15.))
            .into_any_element()
    }

    fn hand_greeting(&self, col: &Col, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let words = greeting(&self.user_name);
        let size = (36. * col.wide / self.words_w(&words, 36., window).max(1.)).clamp(16., 36.);
        div().absolute().left(px(col.left)).w(px(col.wide)).flex().justify_center().text_size(px(size)).line_height(px(45.)).child(div().min_w_0().truncate().child(self.look.styled(words, cx.theme().foreground))).into_any_element()
    }

    /// Before the container has a vault: what to do first, the title still the
    /// way to another container.
    fn hand_no_vault(&self, col: &Col, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let (w, tall) = self.hand_garden(col);
        let left = if self.compact { (col.page.min(COLUMN) - col.page) / -2. - 12.5 * w / 420. } else { col.left };
        let greeting = (!self.compact).then(|| div().relative().h(px(54.)).child(self.hand_greeting(col, window, cx)));
        let first = v_flex()
            .pt(px(30.))
            .items_center()
            .gap(px(20.))
            .child(div().text_size(px(21.)).line_height(relative(1.35)).text_center().child(self.look.styled(t("Create a vault to start."), theme.foreground)))
            .child(choice_pill("first-vault", "icons/plus.svg", t("New Vault…").to_string(), Press::Primary, false, &theme).h(px(48.)).px(px(22.)).gap(px(9.)).text_size(px(17.)).on_click(cx.listener(|this, _, window, cx| {
                swallow_click(window, cx);
                this.start_new_vault(window, cx)
            })));
        v_flex()
            .size_full()
            .child(div().relative().h(px(tall)).flex_shrink_0().child(div().absolute().left(px(left)).child(garden::garden(&self.home_fig, w, self.hand_page_ground(&theme), &theme, cx.entity_id()))))
            .child(div().h(px(8.)).flex_shrink_0())
            .children(greeting)
            .when(self.container().is_some(), |d| d.child(div().relative().h(px(TITLE)).flex_shrink_0().child(self.hand_name(None, col, cx))))
            .child(first)
            .into_any_element()
    }

    // -- the title row ------------------------------------------------------

    /// The middle of a compact window's title row: the greeting, and once the
    /// page's title has gone under the row its name, the same button as the
    /// title. Neither moves: each fades where it stands, by the scroll.
    pub(super) fn hand_title(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let room = f32::from(self.room.width) - 128.;
        let words = greeting(&self.user_name);
        let size = (18. * room / self.words_w(&words, 18., window).max(1.)).clamp(15., 18.);
        let y = |of: &Option<PathBuf>| -f32::from(self.home.scroll(of).offset().y);
        let col = Col::of(f32::from(self.room.width), true);
        let home = if self.vault.is_some() { passed_title(y(&None), self.hand_garden(&col).1) } else { 0. };
        // How far each page is in front, while one turns to the other.
        let at = self.home.folder().filter(|_| self.vault.is_some());
        let turn = self.home.turn();
        let part = |of: &Option<PathBuf>| match &turn {
            Some((was, t)) => if *of == at { *t } else if of == was { 1. - *t } else { 0. },
            None => (*of == at) as u8 as f32,
        };
        let line = |show: f32| h_flex().absolute().inset_0().justify_center().opacity(show);
        let own = part(&None);
        let mut row = div().relative().w_full().h(px(44.));
        if own * (1. - home) > 0.004 {
            row = row.child(line(own * (1. - home)).child(div().min_w_0().truncate().text_size(px(size)).line_height(px(24.)).child(self.look.styled(words, theme.foreground))));
        }
        if let Some(root) = self.vault_root().filter(|_| own * home > 0.004) {
            row = row.child(
                line(own * home).child(
                    h_flex()
                        .id("hand-title-small")
                        .relative()
                        .h(px(44.))
                        .max_w_full()
                        .px(px(14.))
                        .gap(px(7.))
                        .rounded(px(22.))
                        .when(home > 0.5, |d| {
                            d.cursor_pointer().children(press_light(22.)).on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()).on_click(cx.listener(|this, _, window, cx| {
                                swallow_click(window, cx);
                                this.toggle_vaults(window, cx);
                            }))
                        })
                        .child(div().min_w_0().truncate().text_size(px(17.)).font_weight(FontWeight::SEMIBOLD).text_color(theme.foreground).child(vault_name(root)))
                        .child(Icon::default().path("icons/chevron-down.svg").with_size(px(14.)).flex_shrink_0().text_color(theme.muted_foreground)),
                ),
            );
        }
        let folders = [at.clone(), turn.as_ref().and_then(|(was, _)| was.clone())];
        for (ix, folder) in folders.iter().enumerate() {
            let Some(path) = folder.as_ref().filter(|p| ix == 0 || Some(*p) != at.as_ref()) else { continue };
            let show = part(folder) * passed_head(y(folder));
            if show > 0.004 {
                let name = if self.vault_root().is_some_and(|r| vault::assets(r) == *path) { t("Assets").to_string() } else { vault_name(path) };
                row = row.child(line(show).child(div().min_w_0().truncate().text_size(px(17.)).font_weight(FontWeight::SEMIBOLD).text_color(theme.foreground).child(name)));
            }
        }
        row.into_any_element()
    }

    /// The person's picture at the right end of the title row, which opens the
    /// settings.
    pub(super) fn hand_person(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = cx.theme().clone();
        div()
            .id("hand-person")
            .relative()
            .size(px(44.))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .cursor_pointer()
            .child(self.avatar(34., &theme))
            .children(press_light(999.))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(|this, _, window, cx| {
                swallow_click(window, cx);
                this.open_settings(None, window, cx);
            }))
    }

    /// The vault's page by its turn, which a new name of the vault's leaves.
    pub(super) fn hand_page_id(&self) -> usize {
        self.hand.serial
    }

    /// The page over the folder's shown.
    pub(super) fn hand_go_back(&mut self, cx: &mut Context<Self>) {
        if let Some(up) = self.hand_back() {
            self.home.go(up);
            cx.notify();
        }
    }

    // -- the foot -----------------------------------------------------------

    /// Search and New Note, over the page's foot, and nothing else: what
    /// reads and changes a note is on a note's own bar.
    pub(super) fn hand_foot(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        // The search's own bar has the glass this one stood on, in the same place.
        let on = self.vault.is_some() && !self.keys_out && !(self.compact && self.hand.sheet_open) && !(self.safari() && self.search_open);
        let moving = self.motion.amount("hand-foot", on, cx);
        let shown = moving.unwrap_or(if on { 1. } else { 0. });
        if shown <= 0. || self.vault.is_none() {
            return None;
        }
        let theme = cx.theme().clone();
        let glass = crate::glass::on();
        let [search_at, new_at] = self.hand.foot_at.clone();
        if on {
            self.scrollers.fixed(search_at.clone());
            self.scrollers.fixed(new_at.clone());
        }
        let search = (!(self.safari() && self.search_open)).then(|| {
            crate::glass::show("search-field", shown);
            h_flex()
                .id("hand-search")
                .relative()
                .occlude()
                .flex_1()
                .min_w_0()
                .h(px(FOOT))
                .pl(px(18.))
                .pr(px(16.))
                .gap(px(11.))
                .rounded_full()
                .cursor_pointer()
                .when(!glass, |d| d.bg(theme.popover).border_1().border_color(theme.border))
                .children(crate::glass::plate("search-field", 999.))
                .children(press_light(999.))
                .child(crate::glass::icon("icons/search.svg", 20., theme.foreground.opacity(0.86)))
                .child(crate::glass::words(t("Search your notes"), 17., theme.muted_foreground))
                .child(canvas(move |b, _, _| search_at.set(b), |_, _, _, _| ()).absolute().inset_0())
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(|this, _, window, cx| {
                    swallow_click(window, cx);
                    this.open_search(window, cx);
                }))
        });
        let new = div()
            .id("hand-new-note")
            .relative()
            .occlude()
            .flex_shrink_0()
            .size(px(FOOT))
            .rounded_full()
            .bg(theme.primary)
            .shadow(super::float_shadow(&theme))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .child(Icon::default().path("icons/file-plus.svg").with_size(px(23.)).text_color(theme.primary_foreground))
            .children(press_light(999.))
            .child(canvas(move |b, _, _| new_at.set(b), |_, _, _, _| ()).absolute().inset_0())
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(|this, _, window, cx| {
                swallow_click(window, cx);
                this.new_note(&NewNote, window, cx)
            }));
        let pair = h_flex().gap(px(10.)).opacity(shown).children(search).when(!(self.safari() && self.search_open), |d| d.child(new)).when(moving.is_some(), |d| d.child(crate::widgets::next_frame()));
        let at = div().absolute().left_0().right_0();
        Some(
            if self.compact {
                // Where the bar of the system's field stands in from the sides.
                at.bottom(px(self.hand_foot_in())).px(px(16.)).child(pair)
            } else {
                at.bottom(px(24.)).flex().justify_center().child(pair.w(px(400.)).max_w(relative(0.9)))
            }
            .into_any_element(),
        )
    }

    // -- the list of the vaults ---------------------------------------------

    /// The title pressed: the list comes, or goes when it is there.
    pub(super) fn toggle_vaults(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.hand.sheet_open {
            return self.close_vaults(cx);
        }
        self.finish_rename(false, window, cx);
        self.menus.close(cx);
        self.hand.sheet_open = true;
        self.hand.sheet_pull = 0.;
        let from = self.hand.sheet.map_or(0., |g| g.now());
        self.hand.sheet = Some(Glide::going(from, 1., SLIDE));
        super::library::forget_vaults();
        // The one showing in sight, a row past the list's middle at most.
        let (tall, at) = self.sheet_places();
        let room = self.sheet_most() - SHEET_HEAD;
        self.hand.sheet_scroll.set_offset(point(px(0.), px(-(at.unwrap_or(0.) - room * 0.4).clamp(0., (tall - room).max(0.)))));
        self.count_notes(cx);
        cx.notify();
    }

    pub(super) fn close_vaults(&mut self, cx: &mut Context<Self>) {
        if !self.hand.sheet_open {
            return;
        }
        self.hand.sheet_open = false;
        let from = self.sheet_out();
        self.hand.sheet_pull = 0.;
        self.hand.sheet = Some(Glide::going(from, 0., SLIDE));
        cx.notify();
    }

    /// Whether the list stands over the window, nothing under it scrolling.
    pub(super) fn vaults_listed(&self) -> bool {
        self.hand.sheet_open
    }

    /// How far out the list is seen, 0 to 1, the finger's pull with it.
    fn sheet_out(&self) -> f32 {
        let t = self.hand.sheet.map_or(0., |g| g.now());
        let tall = f32::from(self.hand.sheet_at.get().size.height).max(1.);
        (t - self.hand.sheet_pull / tall).clamp(0., 1.)
    }

    /// The containers there are, each with its vaults.
    fn sheet_groups(&self) -> Vec<(PathBuf, Vec<PathBuf>)> {
        let mut places = crate::sys::containers();
        if let Some(c) = self.container().filter(|c| !places.contains(c)) {
            places.push(c);
        }
        places.into_iter().map(|c| (c.clone(), vault_list(Some(&c)))).collect()
    }

    /// How tall all the list holds is, and where the vault showing stands.
    fn sheet_places(&self) -> (f32, Option<f32>) {
        let (mut y, mut at) = (0., None);
        let shown = self.vault_root();
        for (ix, (_, vaults)) in self.sheet_groups().iter().enumerate() {
            y += if ix > 0 { 6. } else { 0. } + SHEET_GROUP;
            for v in vaults {
                if shown == Some(v.as_path()) {
                    at = Some(y);
                }
                y += SHEET_VAULT;
            }
        }
        (y + LINE + SHEET_VAULT, at)
    }

    /// The most the list stands: under the title row, or what a wide page has
    /// under its title.
    fn sheet_most(&self) -> f32 {
        if self.compact { f32::from(self.room.height + self.foot()) - f32::from(HAND_TITLE_H) - 16. } else { (f32::from(self.room.height) - f32::from(self.hand.title_at.get().bottom()) - 24.).max(260.) }
    }

    /// How many notes each vault of the list holds, read off the window's
    /// thread as it opens.
    fn count_notes(&mut self, cx: &mut Context<Self>) {
        let vaults: Vec<PathBuf> = self.sheet_groups().into_iter().flat_map(|(_, v)| v).collect();
        let work = cx.background_spawn(async move { vaults.into_iter().map(|v| (notes_in(&vault::tree(&v)), v)).map(|(n, v)| (v, n)).collect::<HashMap<_, _>>() });
        self.hand.counting = Some(cx.spawn(async move |this, cx| {
            let counts = work.await;
            let _ = this.update(cx, |s, cx| {
                s.hand.counts = counts;
                cx.notify();
            });
        }));
    }

    /// A vault of the list chosen: its page, and where it is in another
    /// container that one is in use from here, in the one turn, so no frame
    /// is drawn with the vault let go and another not there yet.
    fn go_to_vault(&mut self, root: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.close_vaults(cx);
        if let Some(dir) = root.parent().filter(|d| self.container().as_deref() != Some(*d)).map(Path::to_path_buf) {
            self.use_container(dir, window, cx);
        }
        self.home_to_vault(root, window, cx);
    }

    /// A vault made in a container of the list, under the first free name,
    /// which is written over in its row; the window goes to it once it is.
    fn make_vault_in(&mut self, dir: &Path, window: &mut Window, cx: &mut Context<Self>) {
        self.finish_rename(false, window, cx);
        let name = vault::free_stem(dir, t("Notes"), true);
        super::library::forget_vaults();
        match vault::new_vault(dir, &name) {
            Ok(root) => {
                self.start_rename(root.clone(), NameAt::Sheet, window, cx);
                self.hand.fresh = Some(root);
                self.count_notes(cx);
            }
            Err(e) => self.say(crate::i18n::tf("The vault was not made: {why}", &[("why", &e)]), cx),
        }
    }

    /// The vault made in the list has its name: `root` is it now.
    pub(super) fn fresh_vault(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(root) = self.hand.fresh.take().filter(|r| r.is_dir()) {
            self.go_to_vault(root, window, cx);
        }
    }

    pub(super) fn follow_fresh(&mut self, old: &Path, new: &Path) {
        if self.hand.fresh.as_deref() == Some(old) {
            self.hand.fresh = Some(new.to_path_buf());
        }
        if let Some(n) = self.hand.counts.remove(old) {
            self.hand.counts.insert(new.to_path_buf(), n);
        }
    }

    /// The row being named in the list kept over the keyboard.
    pub(super) fn sheet_keep_name(&self) {
        let Some(path) = self.rename.as_ref().filter(|_| self.rename_at == NameAt::Sheet) else { return };
        let mut y = 0.;
        for (ix, (_, vaults)) in self.sheet_groups().iter().enumerate() {
            y += if ix > 0 { 6. } else { 0. } + SHEET_GROUP;
            match vaults.iter().position(|v| v == path) {
                Some(i) => {
                    y += i as f32 * SHEET_VAULT;
                    break;
                }
                None => y += vaults.len() as f32 * SHEET_VAULT,
            }
        }
        let scroll = &self.hand.sheet_scroll;
        let (view, at) = (f32::from(scroll.bounds().size.height), -f32::from(scroll.offset().y));
        let to = at.min(y).max(y + SHEET_VAULT + 12. - view);
        scroll.set_offset(point(px(0.), px(-to.max(0.))));
    }

    /// A finger drawing the list down takes it along, from its top or from its
    /// rows while they are at theirs, and let go past a third of the way, or
    /// with a flick, it goes. True when the event was the list's.
    pub(super) fn sheet_swipe(&mut self, e: &ScrollEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.compact || e.source != ScrollSource::Touch || !self.hand.sheet_open {
            return false;
        }
        let d = e.delta.pixel_delta(px(20.));
        let (dx, dy) = (f32::from(d.x), f32::from(d.y));
        let sheet = self.hand.sheet_at.get();
        if e.touch_phase == TouchPhase::Started {
            self.hand.sheet_swipe = None;
            let head = e.position.y < sheet.top() + px(SHEET_HEAD + 12.);
            let top = self.hand.sheet_scroll.offset().y >= px(-0.5);
            if self.menus.open.is_some() || self.rename.is_some() || !sheet.contains(&e.position) || !(head || top) || dy <= 0. || dy <= dx.abs() {
                return false;
            }
            self.hand.sheet_swipe = Some((Instant::now() - Duration::from_millis(16), 0.));
        }
        let Some((last, speed)) = self.hand.sheet_swipe else { return false };
        if matches!(e.touch_phase, TouchPhase::Ended | TouchPhase::Cancelled) {
            self.hand.sheet_swipe = None;
            if speed > 500. || self.hand.sheet_pull > f32::from(sheet.size.height) * 0.33 && speed > -200. {
                self.close_vaults(cx);
            } else {
                let from = self.sheet_out();
                self.hand.sheet_pull = 0.;
                self.hand.sheet = Some(Glide::going(from, 1., SLIDE));
            }
            self.end_fling(e.position, window, cx);
        } else {
            self.hand.sheet_pull = (self.hand.sheet_pull + dy).max(0.);
            self.hand.sheet_swipe = Some((Instant::now(), speed * 0.5 + dy / last.elapsed().as_secs_f32().max(0.004) * 0.5));
        }
        cx.notify();
        true
    }

    /// Every container's vaults: a sheet from the foot of an iPhone, a card
    /// under the title of a wide page.
    pub(super) fn render_vaults(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let glide = self.hand.sheet?;
        if !self.hand.sheet_open && glide.done() {
            return None;
        }
        let theme = cx.theme().clone();
        let out = self.sheet_out();
        let ground = if theme.mode.is_dark() { hand_ground(&theme) } else { theme.background };
        if self.hand.sheet_open {
            self.scrollers.name_over(&self.hand.sheet_scroll);
        }
        let (tall, _) = self.sheet_places();
        let foot = if self.compact { f32::from(self.foot()) } else { 0. };
        // On the keyboard while a name is written.
        let under = if self.compact { foot.max(12.) } else { 8. };
        let height = (SHEET_HEAD.min(if self.compact { SHEET_HEAD } else { 8. }) + tall + under).min(self.sheet_most());
        let head = if self.compact { SHEET_HEAD } else { 8. };
        let rows = self.sheet_rows(&theme, cx);
        let place = self.hand.sheet_at.clone();
        let scroll = &self.hand.sheet_scroll;
        let list = div()
            .absolute()
            .left_0()
            .right_0()
            .top(px(head))
            .bottom(px(if self.compact && self.keys_out { foot } else { 0. }))
            // Cut at its own top, pulled past its end or not.
            .child(div().size_full().overflow_hidden().child(div().id("hand-vaults").size_full().relative().top(self.scrollers.stretches.of(scroll)).overflow_y_scroll().track_scroll(scroll).child(v_flex().children(rows).child(div().h(px(if self.keys_out { 12. } else { under })).flex_shrink_0()))))
            // In from the card's sides: its corners are rounder than the fade is tall.
            .child(div().absolute().top_0().bottom_0().left(px(12.)).right(px(12.)).child(edge_fade(scroll, ground, true, px(0.))))
            .child(edge_fade(scroll, ground, false, px(if self.compact { 0. } else { 17. })));
        let card = div()
            .id("hand-vaults-card")
            .occlude()
            .key_context(super::SHEET_CONTEXT)
            .on_action(cx.listener(|this, _: &super::Escape, _, cx| this.close_vaults(cx)))
            .on_click(|_, window, cx| swallow_click(window, cx))
            .bg(ground)
            .h(px(height))
            .child(canvas(move |b, _, _| place.set(b), |_, _, _, _| ()).absolute().inset_0())
            .child(list);
        let off = div()
            .id("hand-vaults-off")
            .absolute()
            .inset_0()
            .occlude()
            .on_click(cx.listener(|this, _, window, cx| {
                swallow_click(window, cx);
                if this.rename.is_some() {
                    return this.finish_rename(true, window, cx);
                }
                this.close_vaults(cx);
            }))
            .on_mouse_down(MouseButton::Right, |_, window, cx| swallow_click(window, cx));
        let moving = !glide.done();
        let all = div().absolute().inset_0();
        let all = if self.compact {
            let scrim = theme.overlay.opacity(out);
            // It moves whole, and the scrim fades where it stands.
            all.child(off.bg(scrim).children(crate::glass::cover_by("vaults", out)).children(crate::widgets::reaches(scrim)))
                .child(card.absolute().left_0().right_0().bottom(px(-foot - height * (1. - out))).rounded_t(px(SHEET_ROUND)).child(div().absolute().top(px(7.)).left_0().right_0().flex().justify_center().child(div().w(px(38.)).h(px(5.)).rounded_full().bg(theme.foreground.opacity(0.2)))))
        } else {
            let title = self.hand.title_at.get();
            let (body, shade) = crate::widgets::lift(out);
            all.child(off).child(
                card.absolute()
                    .left(title.left() - self.safe.left)
                    .top(title.top() - self.safe.top + px(TITLE + 4.))
                    .w(px(SHEET_LIST_W))
                    .rounded(px(18.))
                    .border_1()
                    .border_color(theme.border)
                    .shadow(crate::widgets::float_shadow_at(&theme, shade))
                    .opacity(body)
                    .children(crate::glass::cover("vaults")),
            )
        };
        // What is said meanwhile (a name refused) is over it.
        let notice = self.hand.sheet_open.then(|| self.render_notice(&theme, cx)).flatten();
        Some(all.children(notice).when(moving, |d| d.child(crate::widgets::next_frame())).into_any_element())
    }

    /// The list's rows: a container's name with its New Vault, its vaults
    /// under it, and Choose Container… at the end.
    fn sheet_rows(&self, theme: &gpui_component::Theme, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let (muted, ink) = (theme.muted_foreground, theme.foreground);
        let shown = self.vault_root().map(Path::to_path_buf);
        let line = |h: f32| h_flex().relative().w_full().flex_shrink_0().h(px(h)).pl(px(GUTTER));
        // What stands before a name, in the middle of the marks' column.
        let sign = |icon: SharedString, size: f32, ink: Hsla| div().w(px(34.)).mr(px(14.)).flex_shrink_0().flex().justify_center().child(Icon::default().path(icon).with_size(px(size)).text_color(ink));
        let mut rows = Vec::new();
        for (ix, (dir, vaults)) in self.sheet_groups().into_iter().enumerate() {
            let to = dir.clone();
            rows.push(
                line(SHEET_GROUP)
                    .when(ix > 0, |d| d.mt(px(6.)))
                    .child(sign(container_icon(&dir), 20., muted))
                    .child(div().flex_1().min_w_0().truncate().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).text_color(muted).child(crate::sys::container_name(&dir)))
                    .child(
                        div()
                            .id(ElementId::Name(format!("hand-new-vault-{ix}").into()))
                            .relative()
                            .size(px(44.))
                            .mr(px(9.))
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .cursor_pointer()
                            .children(press_light(999.))
                            .child(Icon::default().path("icons/plus.svg").with_size(px(19.)).text_color(muted))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                swallow_click(window, cx);
                                this.make_vault_in(&to, window, cx);
                            })),
                    )
                    .into_any_element(),
            );
            for root in vaults {
                let on = shown.as_ref() == Some(&root);
                let name = vault_name(&root);
                let field = self.naming_at(&root, NameAt::Sheet, 17., cx);
                let writing = field.is_some();
                let count = if on { self.vault.as_ref().map(|v| notes_in(&v.tree)) } else { self.hand.counts.get(&root).copied() };
                let held = self.menus.open.is_some() && self.pressed.as_ref() == Some(&root);
                let mark = vault_badge(&root, &name, 34., theme, cx).mr(px(14.));
                let (to, asked) = (root.clone(), root.clone());
                rows.push(
                    line(SHEET_VAULT)
                        .id(ElementId::Name(format!("hand-vault-{}", root.display()).into()))
                        .pr(px(GUTTER))
                        .cursor_pointer()
                        .when(held, |d| d.bg(ink.opacity(0.06)))
                        .when(!writing, |d| {
                            d.children(press_light(0.)).on_click(cx.listener(move |this, _, window, cx| {
                                swallow_click(window, cx);
                                this.go_to_vault(to.clone(), window, cx);
                            }))
                        })
                        .on_mouse_down(MouseButton::Right, cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                            swallow_click(window, cx);
                            this.show_vault_menu(asked.clone(), NameAt::Sheet, ev.position, cx);
                        }))
                        .child(mark)
                        .child(crate::widgets::named(div().flex_1().min_w_0().text_size(px(17.)).text_color(ink).when(on, |d| d.font_weight(FontWeight::SEMIBOLD)), name, field))
                        .child(div().flex_shrink_0().ml(px(12.)).text_size(px(15.)).text_color(muted).child(count.map(|n| n.to_string()).unwrap_or_default()))
                        .child(div().w(px(22.)).ml(px(14.)).flex_shrink_0().flex().justify_center().when(on, |d| d.child(Icon::default().path("icons/check.svg").with_size(px(20.)).text_color(theme.primary))))
                        .into_any_element(),
                );
            }
        }
        rows.push(div().flex_shrink_0().h(px(LINE)).px(px(GUTTER)).pt(px(8.)).child(div().h(px(1.)).bg(if theme.mode.is_dark() { ink.opacity(0.11) } else { theme.border })).into_any_element());
        rows.push(
            line(SHEET_VAULT)
                .id("hand-choose")
                .pr(px(GUTTER))
                .cursor_pointer()
                .children(press_light(0.))
                .child(sign("icons/folder-open.svg".into(), 21., ink))
                .child(div().min_w_0().truncate().text_size(px(17.)).text_color(ink).child(t("Choose Container…")))
                .on_click(cx.listener(|this, _, window, cx| {
                    swallow_click(window, cx);
                    this.close_vaults(cx);
                    this.choose_container(window, cx);
                }))
                .into_any_element(),
        );
        rows
    }
}

/// A card's ground, and the list's on a dark page: a step off it.
fn hand_ground(theme: &gpui_component::Theme) -> Hsla {
    if theme.mode.is_dark() { theme.background.blend(theme.foreground.opacity(0.05)) } else { theme.popover }
}

/// Where a container is kept, as an icon.
fn container_icon(dir: &Path) -> SharedString {
    if crate::sys::in_icloud(dir) {
        "icons/cloud.svg".into()
    } else if crate::sys::container_name(dir) == crate::sys::kept_in(dir).0 {
        crate::folder_look::glyph(if crate::sys::is_pad() { "tablet" } else { "smartphone" })
    } else {
        "icons/folder.svg".into()
    }
}

fn folder_icon(path: &Path, size: f32, theme: &gpui_component::Theme, cx: &App) -> AnyElement {
    crate::folder_look::icon_at(path, &vault_name(path), size, theme.mode.is_dark(), theme, cx)
}

/// A page's rows one under another: each is made only near the view, every
/// height being known.
struct Body {
    from: f32,
    to: f32,
    y: f32,
    out: Vec<AnyElement>,
}

impl Body {
    fn new(scroll: &ScrollHandle) -> Self {
        let y = -f32::from(scroll.offset().y);
        let view = f32::from(scroll.bounds().size.height);
        Self { from: y - OVER, to: y + if view > 0. { view } else { 1600. } + OVER, y: 0., out: Vec::new() }
    }

    fn sees(&self, y: f32, tall: f32) -> bool {
        y + tall > self.from && y < self.to
    }

    /// The next piece, `tall`, filling the page's width. Whether it is made.
    fn put(&mut self, tall: f32, make: impl FnOnce() -> AnyElement) -> bool {
        let seen = self.sees(self.y, tall);
        if seen {
            self.out.push(div().absolute().left_0().w_full().top(px(self.y)).h(px(tall)).child(make()).into_any_element());
        }
        self.y += tall;
        seen
    }
}

#[cfg(test)]
mod tests {
    use super::{passed_title, vault, Body, Col, Read};
    use gpui::{div, IntoElement as _};
    use std::path::{Path, PathBuf};
    use std::time::{Duration, SystemTime};

    fn note(dir: &Path, name: &str, text: &str, ago: u64) -> PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, text).unwrap();
        let at = SystemTime::now() - Duration::from_secs(ago);
        std::fs::File::options().write(true).open(&path).unwrap().set_modified(at).unwrap();
        path
    }

    #[test]
    fn the_last_notes_are_the_newest_of_the_vault_with_their_words() {
        let dir = std::env::temp_dir().join(format!("onyx-home-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let notes: Vec<PathBuf> = (0..9).map(|i| note(&dir, &format!("n{i}.md"), &format!("# n{i}\n\nwords {i}"), 1000 - i * 100)).collect();
        let read = Read::of(&notes, None, None);
        let names = |r: &Read| r.last.iter().map(|l| vault::title(&l.path)).collect::<Vec<_>>();
        assert_eq!(names(&read), ["n8", "n7", "n6", "n5", "n4", "n3"]);
        assert_eq!(read.last[0].words.as_deref(), Some("words 8"));
        assert_eq!(read.times.len(), 9);
        // One written since, by itself: it comes first, the rest as they were.
        note(&dir, "n0.md", "new words", 0);
        let gone = dir.join("n8.md");
        std::fs::remove_file(&gone).unwrap();
        let again = Read::of(&[], Some(&read), Some(&[notes[0].clone(), gone]));
        assert_eq!(names(&again), ["n0", "n7", "n6", "n5", "n4", "n3"]);
        assert_eq!(again.last[0].words.as_deref(), Some("new words"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_title_goes_into_the_title_row_as_it_leaves_the_page() {
        assert_eq!((passed_title(0., 150.), passed_title(178., 150.), passed_title(198., 150.), passed_title(400., 150.)), (0., 0., 0.5, 1.));
    }

    #[test]
    fn a_page_makes_only_what_is_near_the_view() {
        let mut b = Body { from: 100., to: 300., y: 0., out: Vec::new() };
        let made = (0..20).filter(|_| b.put(52., || div().into_any_element())).count();
        assert_eq!((made, b.y), (5, 1040.));
    }

    #[test]
    fn the_columns_words_and_lights_fit_the_page() {
        let phone = Col::of(402., true);
        assert_eq!((phone.left, phone.wide, phone.left - phone.out), (20., 362., 0.));
        let pad = Col::of(880., false);
        assert_eq!((pad.left, pad.wide), (120., 640.));
    }
}
