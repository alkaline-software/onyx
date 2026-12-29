//! The vault's own page on an iPhone (`docs/window.md`, The vault's page):
//! three pages under one head, the notes written last, the folders and the
//! assets. The head is the title with the garden beside it, which takes no
//! room of its own but over a name too long to leave it any, and the three's
//! names, which stay at the page's top once the head has gone up. Folders are
//! piles and notes slips, as on a Mac (`piles.rs`), and the assets a gallery
//! of two columns, each picture in its own shape.

use crate::shell::swipe::Left;
use super::piles::{Cut, Grid, Thing};
use super::*;

/// One of the three.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub(crate) enum Tab {
    #[default]
    Recent,
    Folders,
    Assets,
}

impl Tab {
    pub const ALL: [Tab; 3] = [Tab::Recent, Tab::Folders, Tab::Assets];

    /// Its name between two launches (`ui_state.rs`).
    pub fn key(self) -> &'static str {
        match self {
            Tab::Recent => "recent",
            Tab::Folders => "folders",
            Tab::Assets => "assets",
        }
    }

    pub fn of(key: &str) -> Self {
        Self::ALL.into_iter().find(|t| t.key() == key).unwrap_or_default()
    }

    pub fn icon(self) -> &'static str {
        match self {
            Tab::Recent => "icons/history.svg",
            Tab::Folders => "icons/folder-closed.svg",
            Tab::Assets => "icons/photo.svg",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Tab::Recent => t("Recent"),
            Tab::Folders => t("Folders"),
            Tab::Assets => t("Assets"),
        }
    }

}

/// How one of the three shows what is in it.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub(crate) enum View {
    /// A row a thing: a note's slip, a folder with the note written in it last, a file with its picture small.
    List,
    /// Side by side: sheets, piles, pictures.
    #[default]
    Grid,
}

impl View {
    /// Its name between two launches (`ui_state.rs`).
    pub fn key(self) -> &'static str {
        match self {
            View::List => "list",
            View::Grid => "grid",
        }
    }

    /// The other one, which is what its button leads to.
    pub fn other(self) -> Self {
        match self {
            View::List => View::Grid,
            View::Grid => View::List,
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            View::List => "icons/view-list.svg",
            View::Grid => "icons/view-icons.svg",
        }
    }
}

impl Tab {
    /// How it shows before anyone has said.
    pub fn view(self) -> View {
        if self == Tab::Recent { View::List } else { View::Grid }
    }
}

/// The garden beside the title: how wide it is drawn, how much of its near end
/// fades into the page, and the least of it worth drawing.
const BESIDE: f32 = 252.;
const FADES: f32 = 84.;
const LEAST: f32 = 128.;
/// The room over the title, from it to the three's names, and from those to
/// what is under them; and over the names where they stay at the page's top.
const OVER_TITLE: f32 = 4.;
const OVER_TABS: f32 = 8.;
const UNDER_TABS: f32 = 16.;
const PINNED: f32 = 4.;
/// The three's names, as `Motion::segmented` draws them in the hand.
const TABS: f32 = 33.;
/// A day's heading over its notes.
const DAY: f32 = 34.;
/// Between two of the gallery, its corners, and a file's name under it.
const APART: f32 = 12.;
const ROUND: f32 = 12.;
const NAME: Line = Line(13., 18.);
/// A file in a list: how tall its row is, the room between two, and its picture.
const FILE: (f32, f32, f32) = (56., 8., 40.);
const TO_NAME: f32 = 6.;

/// Where the head's parts stand.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct Head {
    /// The garden over the title, where it has no room beside it.
    over: bool,
    title: f32,
    tabs: f32,
    body: f32,
}

impl Head {
    /// `name` is where the title's words end on a page this wide.
    fn of(page: f32, name: f32, title_h: f32) -> Self {
        let over = page - name < LEAST;
        let title = OVER_TITLE + if over { garden::tall(garden::across(page), true) } else { 0. };
        let tabs = title + title_h + OVER_TABS;
        Self { over, title, tabs, body: tabs + TABS + UNDER_TABS }
    }
}

/// Files in their own shapes in two columns or more, each put where the page
/// is shortest: where each stands from the gallery's top, and how tall it is.
fn gallery(shapes: impl Iterator<Item = f32>, col: &Col) -> (Vec<[f32; 4]>, f32) {
    let across = (((col.wide + APART) / (150. + APART)) as usize).max(2);
    let each = ((col.wide - (across - 1) as f32 * APART) / across as f32).floor();
    let mut ends = vec![0f32; across];
    let out = shapes
        .map(|shape| {
            let at = (0..across).min_by(|a, b| ends[*a].total_cmp(&ends[*b])).unwrap_or(0);
            let tall = (each * shape).round() + TO_NAME + NAME.1;
            let y = ends[at];
            ends[at] += tall + APART;
            [(at as f32 * (each + APART)).round(), y, each, tall]
        })
        .collect();
    (out, ends.into_iter().fold(0., f32::max))
}

/// The same as rows, one under another.
fn listed(count: usize, col: &Col) -> (Vec<[f32; 4]>, f32) {
    let step = FILE.0 + FILE.1;
    ((0..count).map(|ix| [0., ix as f32 * step, col.wide, FILE.0]).collect(), count as f32 * step)
}

/// A category of the assets on their page: its row's top, whether it is open,
/// how far its files are out, where they stand from under the row, and how
/// tall they are together.
pub(super) struct Section {
    y: f32,
    open: bool,
    out: f32,
    at: Rc<Vec<[f32; 4]>>,
    tall: f32,
}

/// The galleries as last laid, for a list of files and a width.
pub(super) type Laid = Option<((usize, u32, View), Vec<(Rc<Vec<[f32; 4]>>, f32)>)>;

/// Which of the three, how far the head has gone up, how far down each is, and
/// how far the page itself is scrolled.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Place {
    tab: Tab,
    gone: f32,
    under: [f32; 3],
    y: Point<Pixels>,
}

impl Page {
    pub fn tab(&self) -> Tab {
        self.tab.get()
    }

    /// Another of the three, at once. Its page stands where it was left, under a
    /// head that has not moved.
    pub fn turn_to(&self, tab: Tab) {
        self.slide.set(None);
        if tab != self.tab.get() {
            self.settle(tab);
        }
    }

    fn settle(&self, tab: Tab) {
        self.tab.set(tab);
        self.bring(tab);
        self.stood.set(-f32::from(self.tabs[tab as usize].offset().y));
    }

    /// A page's scroller put where its own place is with the head as it is: the
    /// head never moves for a turn, and what was under the names is still there.
    fn bring(&self, tab: Tab) {
        self.tabs[tab as usize].set_offset(point(px(0.), px(-(self.under[tab as usize].get() + self.gone.get()))));
    }

    /// How far the head has gone up, `most` when its names alone are left: it goes
    /// before anything under it does, and comes back after, as a head that folds
    /// away does. Asked once a frame, of the page showing.
    fn head_gone(&self, most: f32) -> f32 {
        let tab = self.tab.get() as usize;
        let y = (-f32::from(self.tabs[tab].offset().y)).max(0.);
        let on = (y - self.stood.replace(y)).max(0.);
        let gone = (self.gone.get() + on).min(most).min(y);
        self.gone.set(gone);
        self.under[tab].set(y - gone);
        gone
    }

    /// Where the page stands, for it to be brought back there.
    pub fn place(&self) -> Place {
        let of = self.at.borrow().clone();
        Place { tab: self.tab.get(), gone: self.gone.get(), under: self.under.each_ref().map(Cell::get), y: self.scroll(&of).offset() }
    }

    /// Back at a place on the same page (`go`) it was taken of.
    pub fn stand_at(&self, place: &Place) {
        self.slide.set(None);
        if self.tabbed.get() {
            self.gone.set(place.gone);
            for (under, was) in self.under.iter().zip(place.under) {
                under.set(was);
            }
            self.settle(place.tab);
        }
        let of = self.at.borrow().clone();
        self.scroll(&of).set_offset(place.y);
    }

    /// How far the head over the three has gone up.
    pub fn gone(&self) -> f32 {
        self.gone.get()
    }

    // -- a finger on the three ----------------------------------------------

    /// A finger has them: from rest, or from where they were on their way.
    pub fn slide_begins(&self) {
        let mut slide = self.slide.get().unwrap_or_else(|| slide::Slide::held(self.tab.get()));
        slide.catch();
        self.slide.set(Some(slide));
    }

    pub fn slides(&self) -> bool {
        self.slide.get().is_some()
    }

    /// Whether they are on their way with no finger on them.
    pub fn slides_free(&self) -> bool {
        self.slide.get().is_some_and(|s| !s.is_held())
    }

    pub fn slide_by(&self, share: f32) {
        if let Some(mut slide) = self.slide.get() {
            slide.drag(share);
            self.slide.set(Some(slide));
        }
    }

    /// The finger lets them go: the page they come to rest on is the one showing
    /// from here on.
    pub fn slide_ends(&self, speed: f32, width: f32) {
        let Some(mut slide) = self.slide.get() else { return };
        let to = slide.let_go(speed, width);
        self.slide.set(Some(slide));
        if to != self.tab.get() {
            self.settle(to);
        }
    }

    /// A name pressed: the same way there, from wherever they are.
    pub fn slide_to(&self, tab: Tab) {
        let slide = match self.slide.get() {
            Some(mut slide) => {
                slide.go(tab, 0.);
                slide
            }
            None => slide::Slide::pressed(self.tab.get(), tab),
        };
        self.slide.set(Some(slide));
        if tab != self.tab.get() {
            self.settle(tab);
        }
    }

    /// The two in sight while they move, and how far the second has come; none at
    /// rest.
    pub fn sliding(&self) -> Option<slide::Pair> {
        let slide = self.slide.get()?;
        if !slide.is_held() && !slide.moving() {
            self.slide.set(None);
            return None;
        }
        Some(slide.pair())
    }

    /// How a page of the vault shows: one of the three by its own, and a folder's as the folders do.
    pub fn view(&self) -> View {
        self.views[self.viewed() as usize].get()
    }

    pub fn view_of(&self, tab: Tab) -> View {
        self.views[tab as usize].get()
    }

    fn viewed(&self) -> Tab {
        if self.at.borrow().is_some() { Tab::Folders } else { self.tab.get() }
    }

    /// The other way, from its top where the head had gone up.
    pub fn turn_view(&self) {
        let tab = self.viewed();
        self.views[tab as usize].set(self.view().other());
        self.came.set(Some(Instant::now()));
        let at = self.at.borrow().clone();
        let scroll = self.scroll(&at);
        let y = -f32::from(scroll.offset().y);
        let pinned = if at.is_some() { 0. } else { self.gone.get() };
        scroll.set_offset(point(px(0.), px(-y.min(pinned))));
    }

    /// A page with the three has the assets for one of them, and no page of
    /// theirs over it.
    pub fn assets_are_a_tab(&self, assets: &Path) {
        if self.at.borrow().as_deref() == Some(assets) {
            self.at.replace(None);
            self.was.replace(None);
            self.turned.set(None);
            self.turn_to(Tab::Assets);
        }
    }

    /// Where the title stands on the page, as it was last drawn.
    pub fn title_y(&self) -> f32 {
        self.title_y.get()
    }
}

impl Front<'_> {
    fn head_of(&self, cx: &App) -> Head {
        let head = Head::of(self.col.page, self.name_end(cx), self.s.title_h());
        self.page.title_y.set(head.title);
        head
    }

    /// Where the title's two lines end, with the mark and the arrow.
    pub(super) fn name_end(&self, cx: &App) -> f32 {
        let s = &self.s;
        let name = self.root().map_or_else(|| "Onyx".to_string(), vault_name);
        let kept = self.kept.as_ref().map_or(0., |k| s.kept_icon + 6. + file_view::ribbon::measure(&k.1, s.kept.0, FontWeight::MEDIUM, cx));
        let words = file_view::ribbon::measure_in(self.look.text_family.clone(), &name, s.name.0, FontWeight::BOLD, cx);
        self.col.left + kept.max(s.mark + words + s.arrow + 2. * (s.mark * 0.32).round())
    }

    /// The vault's own page: the head, which is one for the three, and under it the
    /// one of them that shows, or two side by side while a finger turns them. What
    /// a page scrolls under is laid over it, so nothing of the head goes aside.
    pub(super) fn tabs_page(&self, shows: bool, cx: &mut App) -> AnyElement {
        let Some(tree) = self.tree else { return div().into_any_element() };
        let theme = cx.theme().clone();
        let head = self.head_of(cx);
        let page = self.page;
        let gone = page.head_gone(head.tabs - PINNED);
        let tab = page.tab();
        self.scrollers.name(&page.tabs[tab as usize]);
        let w = self.col.page;
        // With less motion asked for, one gives way to the other where it stands.
        let still = cx.reduce_motion();
        let slide = page.sliding();
        let mut out = div().size_full().relative();
        match slide {
            None => {
                out = out.child(self.tab_body(tab, tree, &head, gone, shows, &theme, cx));
                out = self.ready_others(out, tab, tree, &head, gone, &theme, cx);
            }
            Some((a, b, share)) => {
                for (tab, at, there) in [(a, -share, 1. - share), (b, 1. - share, share)] {
                    if there <= 0. {
                        continue;
                    }
                    page.bring(tab);
                    let body = self.tab_body(tab, tree, &head, gone, false, &theme, cx);
                    let x = if still { 0. } else { at * w };
                    out = out.child(div().absolute().top_0().left(px(x)).w(px(w)).h_full().when(still, |d| d.opacity(there.min(1.))).child(body));
                }
                // Two pages half there have half a foot each.
                out = out.when(still, |d| d.child(self.fades()));
                // A thing on its way is not pressed.
                out = out.child(div().absolute().inset_0().occlude());
            }
        }
        let head = self.head_over(&head, gone, tree, shows, slide, &theme, cx);
        out.child(head).when(page.slides_free(), |d| d.child(crate::widgets::next_frame())).into_any_element()
    }

    /// The other two drawn once out of sight when the vault was read, so what they
    /// show is there as a finger brings them in.
    #[allow(clippy::too_many_arguments)]
    fn ready_others(&self, mut out: Div, tab: Tab, tree: &Entry, head: &Head, gone: f32, theme: &Theme, cx: &mut App) -> Div {
        let read = (self.read.as_ref().map_or(0, |r| Arc::as_ptr(r) as usize), self.shapes.1);
        if self.page.readied.replace(read) != read {
            self.page.ahead.set(3);
        }
        let left = self.page.ahead.get();
        if left == 0 {
            return out;
        }
        self.page.ahead.set(left - 1);
        for other in Tab::ALL.into_iter().filter(|t| *t != tab) {
            self.page.bring(other);
            let body = self.tab_body(other, tree, head, gone, false, theme, cx);
            out = out.child(div().absolute().top_0().left(px(1.5 * self.col.page)).w(px(self.col.page)).h_full().child(body));
        }
        out.child(crate::widgets::next_frame())
    }

    /// One of the three under the head, on its own scroller.
    #[allow(clippy::too_many_arguments)]
    fn tab_body(&self, tab: Tab, tree: &Entry, head: &Head, gone: f32, shows: bool, theme: &Theme, cx: &mut App) -> AnyElement {
        self.list.set(tab.key());
        let scroll = self.page.tabs[tab as usize].clone();
        let sight = Sight::of(&scroll);
        let mut under = div().absolute().inset_0();
        let (mut tall, mut moving) = (head.body, false);
        match tab {
            Tab::Assets => {
                let (els, end, turns) = self.gallery_page(&tree.path, head.body, &sight, shows, theme, cx);
                (tall, moving) = (end, turns);
                under = under.children(els);
            }
            _ => {
                // Until the disk has said when each was written there is no
                // order to stand them in.
                if let Some(read) = &self.read {
                    let (els, end) = if tab == Tab::Recent { self.recent(read, head.body, &sight, shows, theme, cx) } else { self.folders(read, head.body, &sight, shows, theme, cx) };
                    tall = end;
                    under = under.children(els);
                }
            }
        }
        // As its rows give way to cards, and as a vault comes.
        let (came, coming) = self.page.came.get().filter(|_| shows).map_or((1., false), |at| crate::widgets::run(at, crate::widgets::PAGE_IN));
        moving |= coming;
        let out = vec![under.opacity(came).into_any_element()];
        // A page with less in it than another keeps the head where it is.
        let view = f32::from(scroll.bounds().size.height);
        let room = self.foot + self.s.row / 2.;
        let tall = tall.max(gone + view - room);
        let page = self.stand_under(Path::new(tab.key()), out, tall, &scroll, false, (head.tabs - gone + TABS + 6., gone));
        if moving { div().size_full().child(page).child(crate::widgets::next_frame()).into_any_element() } else { page }
    }

    /// The garden, the title and the three's names, so far up, on the page's ground.
    #[allow(clippy::too_many_arguments)]
    fn head_over(&self, head: &Head, gone: f32, tree: &Entry, shows: bool, slide: Option<slide::Pair>, theme: &Theme, cx: &mut App) -> AnyElement {
        let mut out = Vec::new();
        if gone < head.tabs - PINNED {
            if head.over {
                out.push(div().absolute().left_0().top_0().w_full().child(garden::garden(self.fig, self.col.page, true, self.ground, theme, self.view)).into_any_element());
            }
            let writes = self.naming.borrow().as_ref().is_some_and(|(p, _)| *p == tree.path);
            let beside = (!head.over && !writes).then(|| self.garden_beside(cx, theme));
            out.push(div().absolute().left_0().w_full().top(px(head.title)).h(px(self.s.title_h())).children(beside).child(self.title(shows, cx)).into_any_element());
        }
        out.extend(self.tabs.borrow_mut().take().map(|tabs| div().absolute().left(px(self.col.left)).w(px(self.col.wide)).top(px(head.tabs)).h(px(TABS)).flex().items_center().gap(px(2.)).child(div().flex_1().min_w_0().child(tabs)).child(div().flex_shrink_0().mr(px(-(self.s.tool.0 - self.s.tool.1) / 2.)).child(self.view_button_of(slide, theme))).into_any_element()));
        // With the page pulled down past its top, the head goes with it.
        let pulled = self.scrollers.stretches.of(&self.page.tabs[self.page.tab() as usize]).max(px(0.));
        div()
            .absolute()
            .left_0()
            .w_full()
            .top(pulled - px(gone))
            .h(px(head.tabs + TABS + 6.))
            .bg(self.ground)
            .block_mouse_except_scroll()
            .children(out)
            .into_any_element()
    }

    /// The garden at the title's right, gone into the page before the words.
    fn garden_beside(&self, cx: &App, theme: &Theme) -> AnyElement {
        let left = self.col.page - BESIDE;
        let from = (self.name_end(cx) + 6. - left).max(0.);
        let tall = garden::tall(garden::across(BESIDE), false);
        div()
            .absolute()
            .right_0()
            .top(px(((self.s.title_h() - tall) / 2.).round()))
            .w(px(BESIDE))
            .h(px(tall))
            .child(garden::garden(self.fig, BESIDE, false, self.ground, theme, self.view))
            .child(div().absolute().top_0().left_0().h_full().w(px(from)).bg(self.ground))
            .child(div().absolute().top_0().left(px(from)).h_full().w(px(FADES)).bg(linear_gradient(90., linear_color_stop(self.ground, 0.), linear_color_stop(self.ground.opacity(0.), 1.))))
            .into_any_element()
    }

    fn day_heading(&self, y: f32, words: &str, theme: &Theme) -> AnyElement {
        div().absolute().left_0().w_full().top(px(y)).h(px(DAY)).child(self.heading(words, theme)).into_any_element()
    }

    /// What a page with nothing in it says, and where it ends.
    fn nothing(&self, y: f32, words: &str, theme: &Theme) -> (AnyElement, f32) {
        let y = y + 72.;
        (div().absolute().left_0().w_full().top(px(y)).flex().justify_center().child(self.says(words, theme)).into_any_element(), y + 48.)
    }

    /// The vault's notes, those written last first, under the days they were
    /// written on.
    fn recent(&self, read: &Read, from: f32, sight: &Sight, shows: bool, theme: &Theme, cx: &mut App) -> (Vec<AnyElement>, f32) {
        if read.last.is_empty() {
            let (el, end) = self.nothing(from, t("Folders and notes go here…"), theme);
            return (vec![el], end);
        }
        let view = self.page.view_of(Tab::Recent);
        let (days, end) = days(&read.last, self.pile_of(), &self.col, from, view);
        let mut out = Vec::new();
        let left = self.swiped.room(self.list.get(), end, |p| {
            let at = read.last.iter().position(|l| l.path == p)?;
            days.iter().rev().find(|(_, first, _)| *first <= at).map(|(_, first, grid)| grid.place(at - first).1)
        });
        for (day, first, grid) in days {
            if sight.sees(grid.y - DAY, DAY) {
                let y = grid.y - DAY;
                out.push(self.day_heading(y + Left::of(&left, y), day.title(), theme));
            }
            for ix in grid.seen(sight) {
                let last = &read.last[first + ix];
                if shows && self.naming.borrow().as_ref().is_some_and(|(p, _)| *p == last.path) {
                    self.named.set(Some((grid.place(ix).1, grid.tall)));
                }
                if view == View::Grid {
                    out.push(self.pile(Thing::Dated(&last.path, day.several()), ix, &grid, read, shows, theme, cx));
                    continue;
                }
                let under = self.when_and_where(&last.path, last.at, day.several());
                let (x, y) = grid.place(ix);
                out.push(self.slip(&last.path, (x, y + Left::of(&left, y)), grid.each, read, Some(under), shows, theme, cx));
            }
        }
        (out, end)
    }

    /// The folders as piles or as rows, and the notes in none.
    fn folders(&self, read: &Read, from: f32, sight: &Sight, shows: bool, theme: &Theme, cx: &mut App) -> (Vec<AnyElement>, f32) {
        let (piles, notes) = self.things(&None);
        if piles.is_empty() && notes.is_empty() {
            let (el, end) = self.nothing(from, t("Folders and notes go here…"), theme);
            return (vec![el], end);
        }
        let (heaps, slips, end) = self.parts(from, piles.len(), notes.len());
        if shows {
            self.keep_pile_named(&piles, &notes, &heaps, &slips);
        }
        let mut out = Vec::new();
        let left = self.room_of(&piles, &notes, &heaps, &slips, end);
        let down = |grid: &Grid, ix: usize| {
            let (x, y) = grid.place(ix);
            (x, y + Left::of(&left, y))
        };
        for ix in heaps.seen(sight) {
            out.push(match piles[ix] {
                Thing::Folder(e) if self.rows() => self.folder_row(e, down(&heaps, ix), &heaps, read, shows, theme, cx),
                thing => self.pile(thing, ix, &heaps, read, shows, theme, cx),
            });
        }
        for ix in slips.seen(sight) {
            out.push(self.slip(notes[ix].path(), down(&slips, ix), slips.each, read, None, shows, theme, cx));
        }
        (out, end)
    }

    /// The room a row swiped away has left on a page of folders and notes.
    pub(super) fn room_of(&self, piles: &[Thing], notes: &[Thing], heaps: &Grid, slips: &Grid, end: f32) -> Option<Left> {
        // In one column alone a row's room is a line's.
        let left = self.swiped.room(self.list.get(), end, |p| {
            let in_one = |all: &[Thing], grid: &Grid| all.iter().position(|t| t.path() == p).map(|ix| grid.place(ix).1);
            in_one(piles, heaps).or_else(|| in_one(notes, slips))
        });
        left.filter(|_| slips.across() == 1)
    }

    /// Where the assets stand on their page.
    fn sections(&self, root: &Path, from: f32) -> Vec<Section> {
        let Some((shelves, ..)) = self.assets else { return Vec::new() };
        let view = self.page.view_of(Tab::Assets);
        let key = (self.shapes.1, self.col.wide.to_bits(), view);
        let mut kept = self.page.gallery.borrow_mut();
        if kept.as_ref().is_none_or(|(of, _)| *of != key) {
            let laid = shelves
                .iter()
                .map(|(_, files)| {
                    let (at, tall) = match view {
                        View::List => listed(files.len(), &self.col),
                        View::Grid => gallery(files.iter().map(|(p, of)| piles::shape(*of, self.shapes.0.get(p).copied())), &self.col),
                    };
                    (Rc::new(at), tall)
                })
                .collect();
            *kept = Some((key, laid));
        }
        let mut y = from - 10.;
        let laid = kept.as_ref().map(|k| k.1.as_slice()).unwrap_or_default();
        shelves
            .iter()
            .zip(laid)
            .map(|((shelf, _), (at, tall))| {
                let (open, out) = self.page.fold(root, *shelf);
                let section = Section { y, open, out, at: at.clone(), tall: *tall };
                y += self.s.row + ((tall + 8.) * out).round();
                section
            })
            .collect()
    }

    /// The assets: a category's row, which puts its files away and brings them
    /// back, and its files under it. What is drawn, where it ends, and whether
    /// a category is on its way.
    fn gallery_page(&self, root: &Path, from: f32, sight: &Sight, shows: bool, theme: &Theme, cx: &App) -> (Vec<AnyElement>, f32, bool) {
        let Some((shelves, _, listed)) = self.assets else { return (Vec::new(), from, false) };
        let (s, col) = (&self.s, &self.col);
        let (mut out, mut end, mut moving) = (Vec::new(), from, false);
        let rows = self.page.view_of(Tab::Assets) == View::List;
        let sections = self.sections(root, from);
        let long = sections.last().map_or(0., |at| at.y + s.row + ((at.tall + 8.) * at.out).round());
        let left = self.swiped.room(self.list.get(), long, |p| {
            let mut all = shelves.iter().zip(&sections);
            all.find_map(|((_, files), at)| files.iter().position(|(path, _)| path == p).map(|ix| at.y + s.row + at.at[ix][1]))
        });
        for ((shelf, files), mut at) in shelves.iter().zip(sections) {
            let own = at.y;
            at.y += Left::of(&left, own);
            let top = at.y + s.row;
            let tall = ((at.tall + 8.) * at.out).round();
            // Its own files under the one gone come up to it, and what is under them all.
            let in_it = |y: f32| Left::of(&left, own + s.row + y) - Left::of(&left, own);
            let tall = tall + in_it(at.tall + 8.);
            end = top + tall;
            if sight.sees(at.y, s.row) {
                out.push(div().absolute().left_0().w_full().top(px(at.y)).h(px(s.row)).child(self.shelf(root, *shelf, at.open, files.len(), theme)).into_any_element());
            }
            // The one being named, wherever on the page it stands, for it to be brought in sight.
            if let Some((path, _)) = self.naming.borrow().as_ref().filter(|_| shows) {
                if let Some(ix) = files.iter().position(|(p, _)| p == path) {
                    self.named.set(Some((top + at.at[ix][1], at.at[ix][3])));
                }
            }
            moving |= at.out > 0. && at.out < 1.;
            if tall == 0. || !sight.sees(top, tall) {
                continue;
            }
            let seen = files.iter().zip(at.at.iter()).filter(|(_, [_, y, _, h])| *y < tall && sight.sees(top + y, *h));
            let els: Vec<AnyElement> = seen.map(|((path, of), place @ [x, y, w, h])| if rows { self.file_row(path, *of, [*x, y + in_it(*y), *w, *h], shows, theme, cx) } else { self.exhibit(path, *of, *place, shows, theme) }).collect();
            out.push(div().absolute().left(px(col.left)).w(px(col.wide)).top(px(top)).h(px(tall)).when(at.out < 1., |d| d.overflow_hidden()).children(els).into_any_element());
        }
        if listed && shelves.is_empty() {
            let (el, to) = self.nothing(from, t("Pictures and files go here…"), theme);
            out.push(el);
            end = to;
        }
        (out, end, moving)
    }

    /// A file in the gallery: as it looks, in its own shape, and its name.
    fn exhibit(&self, path: &Path, of: FileType, [x, y, w, h]: [f32; 4], shows: bool, theme: &Theme) -> AnyElement {
        let light = format!("{}-piece-{}", self.key, path.display());
        let held = self.pressed.as_deref() == Some(path) || self.stands_on(false, path) && shows;
        let by = lit(&light).max(crate::widgets::chosen(&light, held));
        let field = if shows { self.field(path) } else { None };
        let coming = self.coming.as_deref() == Some(path);
        let (open, menu, to, asked) = (self.on.clone(), self.on.clone(), path.to_path_buf(), path.to_path_buf());
        let ink = theme.foreground;
        let tall = h - TO_NAME - NAME.1;
        div()
            .id(ElementId::Name(light.clone().into()))
            .absolute()
            .left(px(x))
            .top(px(y))
            .w(px(w))
            .h(px(h))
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
            .child(
                div()
                    .relative()
                    .w_full()
                    .h(px(tall))
                    .child(self.cover(path, of, (w, tall), Cut::Column, ROUND, theme.mode.is_dark(), theme))
                    .child(div().absolute().inset_0().rounded(px(ROUND)).border_1().border_color(mix(ink.opacity(0.1), theme.primary, by)))
                    .children(press_light(ROUND)),
            )
            .child(
                h_flex()
                    .absolute()
                    .left(px(2.))
                    .right(px(2.))
                    .bottom_0()
                    .h(px(NAME.1))
                    .gap(px(4.))
                    .child(crate::widgets::named(div().flex_1().min_w_0().text_size(px(NAME.0)).text_color(theme.muted_foreground), vault_name(path), field))
                    .when(coming, |d| d.child(super::super::library::coming(NAME.0, ink))),
            )
            .into_any_element()
    }

    /// A note's under a heading that says its day: the time, or the day where the heading holds several, and the folder it is in.
    pub(super) fn when_and_where(&self, path: &Path, at: SystemTime, several: bool) -> String {
        let when: chrono::DateTime<chrono::Local> = at.into();
        let when = if several { crate::i18n::day(at) } else { when.format("%-H:%M").to_string() };
        let within = path.parent().filter(|p| Some(*p) != self.root()).map(vault_name);
        within.map_or(when.clone(), |folder| format!("{when} · {folder}"))
    }

    /// Whether folders and notes stand in rows: on an iPhone, where that was chosen.
    pub(super) fn rows(&self) -> bool {
        self.s.tabs && self.page.view_of(Tab::Folders) == View::List
    }

    /// Where the piles and the notes of a page stand, or their rows, and where they end.
    pub(super) fn parts(&self, from: f32, piles: usize, notes: usize) -> (Grid, Grid, f32) {
        let m = self.pile_of();
        if !self.rows() {
            return piles::parts(m, &self.col, from, piles, notes);
        }
        let heaps = Grid::rows(m, &self.col, from, piles);
        let slips = Grid::slips(m, &self.col, heaps.end() + if piles > 0 && notes > 0 { 8. } else { 0. }, notes);
        (heaps, slips, slips.end())
    }

    /// The button at the end of the three's names, and of a folder's: its icon is of the view it leads to.
    pub(super) fn view_button(&self, theme: &Theme) -> AnyElement {
        self.view_button_of(None, theme)
    }

    /// The same between two of the three, one's giving way to the other's.
    fn view_button_of(&self, slide: Option<slide::Pair>, theme: &Theme) -> AnyElement {
        let on = self.on.clone();
        let icon = |tab: Tab| self.page.view_of(tab).other().icon();
        let turns = slide.map(|(a, b, share)| (icon(a), icon(b), share.clamp(0., 1.))).filter(|(a, b, _)| a != b);
        let button = match turns {
            None => self.tool("view", self.page.view().other().icon(), theme.muted_foreground, theme),
            Some((a, b, share)) => {
                let over = div().absolute().inset_0().flex().items_center().justify_center().child(Icon::default().path(b).with_size(px(self.s.tool.1)).text_color(theme.muted_foreground.opacity(share)));
                self.tool("view", a, theme.muted_foreground.opacity(1. - share), theme).child(over)
            }
        };
        button.on_click(move |_, window, cx| {
            swallow_click(window, cx);
            on(Ask::View, window, cx);
        }).into_any_element()
    }

    /// A row on its own card: what is pressed, and what it lights as.
    fn bar(&self, id: String, path: &Path, by: f32, (w, h): (f32, f32), press: Ask, theme: &Theme) -> Stateful<Div> {
        let dark = theme.mode.is_dark();
        let ground = card_ground(theme);
        let ground = mix(ground, ground.blend(theme.primary.opacity(if dark { 0.08 } else { 0.05 })), by);
        let (open, menu, asked) = (self.on.clone(), self.on.clone(), path.to_path_buf());
        h_flex()
            .id(ElementId::Name(id.clone().into()))
            .absolute()
            .top_0()
            .w(px(w))
            .h(px(h))
            .rounded(px(12.))
            .border_1()
            .border_color(mix(theme.border, theme.primary.opacity(if dark { 0.7 } else { 0.75 }), by))
            .bg(ground)
            .cursor_pointer()
            .child(hover_layer(id))
            .on_click(move |_, window, cx| {
                swallow_click(window, cx);
                open(press.clone(), window, cx);
            })
            .on_mouse_down(MouseButton::Right, move |ev: &MouseDownEvent, window, cx| {
                swallow_click(window, cx);
                menu(Ask::Menu(asked.clone(), ev.position), window, cx);
            })
    }

    /// A folder in a list: its icon and its name, the note written in it last and when, and how many it holds.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn folder_row(&self, e: &Entry, (x, y): (f32, f32), g: &Grid, read: &Read, shows: bool, theme: &Theme, cx: &App) -> AnyElement {
        let m = self.pile_of();
        let muted = theme.muted_foreground;
        let light = format!("{}-folder-{}", self.key, e.path.display());
        let held = self.pressed.as_ref() == Some(&e.path) || self.stands_on(false, &e.path) && shows;
        let by = lit(&light).max(crate::widgets::chosen(&light, held));
        let field = if shows { self.field(&e.path) } else { None };
        let last = read.newest.get(&e.path).filter(|note| !self.covers.hides(note));
        let under = last.map(|note| {
            let when = read.times.get(note).copied().map(day_and_time);
            when.map_or_else(|| vault::title(note), |when| format!("{when} · {}", vault::title(note)))
        });
        let named = field.is_some();
        let card = self
            .bar(light, &e.path, by, (g.each, g.sheet), Ask::Go(Some(e.path.clone())), theme)
            .px(px(m.slip_in.0 - 1.))
            .gap(px(13.))
            .child(folder_icon(&e.path, 24., theme, cx))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(self.written(e.name.clone(), field, m.name, theme).flex_none().w_full())
                    .children(under.map(|under| div().h(px(18.)).truncate().text_size(px(m.day.0)).line_height(px(18.)).text_color(muted).child(under))),
            )
            .child(div().flex_shrink_0().text_size(px(self.s.small)).text_color(muted).child(self.page.holds(e).to_string()))
            .child(Icon::default().path("icons/chevron-right.svg").with_size(px(14.)).flex_shrink_0().text_color(muted).ml(px(-6.)));
        self.swept(&e.path, [x, y, g.each, g.sheet], named, cx, card)
    }

    /// A file in a list: small as it looks, and its name.
    fn file_row(&self, path: &Path, of: FileType, at: [f32; 4], shows: bool, theme: &Theme, cx: &App) -> AnyElement {
        let [_, _, w, h] = at;
        let light = format!("{}-file-{}", self.key, path.display());
        let held = self.pressed.as_deref() == Some(path) || self.stands_on(false, path) && shows;
        let by = lit(&light).max(crate::widgets::chosen(&light, held));
        let field = if shows { self.field(path) } else { None };
        let coming = self.coming.as_deref() == Some(path);
        let named = field.is_some();
        let card = self
            .bar(light, path, by, (w, h), Ask::Open(path.to_path_buf()), theme)
            .pl(px((h - FILE.2) / 2. - 1.))
            .pr(px(13.))
            .gap(px(12.))
            .child(self.cover(path, of, (FILE.2, FILE.2), Cut::Square, 7., theme.mode.is_dark(), theme).flex_shrink_0())
            .child(crate::widgets::named(div().flex_1().min_w_0().text_size(px(self.s.tile_px().max(14.))).text_color(theme.foreground), vault_name(path), field))
            .when(coming, |d| d.child(super::super::library::coming(NAME.0, theme.foreground)));
        self.swept(path, at, named, cx, card)
    }

    /// Everywhere the keys can stand on the one of the three that shows.
    pub(super) fn tab_stops(&self, cx: &App) -> Vec<Stop> {
        let (Some(tree), from) = (self.tree, self.head_of(cx).body) else { return Vec::new() };
        let note = |path: &Path, grid: &Grid, ix: usize| { let (x, y) = grid.place(ix); Stop { path: path.to_path_buf(), card: true, at: [x, y, grid.each, grid.tall] } };
        match (self.page.tab(), &self.read) {
            (Tab::Recent, Some(read)) => days(&read.last, self.pile_of(), &self.col, from, self.page.view()).0.into_iter().flat_map(|(_, first, grid)| (0..grid.count).map(move |ix| note(&read.last[first + ix].path, &grid, ix))).collect(),
            (Tab::Folders, _) => self.stops_of(&None, from).0,
            (Tab::Assets, _) => {
                let shelves = self.assets.map_or(&[][..], |a| a.0);
                let mut out = Vec::new();
                for ((shelf, files), at) in shelves.iter().zip(self.sections(&tree.path, from)) {
                    out.push(Stop { path: shelf.dir(&tree.path), card: false, at: [self.col.left, at.y, self.col.wide, self.s.row] });
                    if at.open {
                        out.extend(files.iter().zip(at.at.iter()).map(|((path, _), [x, y, w, h])| Stop { path: path.clone(), card: false, at: [self.col.left + x, at.y + self.s.row + y, *w, *h] }));
                    }
                }
                out
            }
            _ => Vec::new(),
        }
    }
}

/// The days notes stand under.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Day {
    Today,
    Yesterday,
    Week,
    Earlier,
}

impl Day {
    fn of(ago: i64) -> Self {
        match ago {
            ..=0 => Day::Today,
            1 => Day::Yesterday,
            2..=7 => Day::Week,
            _ => Day::Earlier,
        }
    }

    /// Whether it is more than a day.
    fn several(self) -> bool {
        matches!(self, Day::Week | Day::Earlier)
    }

    fn title(self) -> &'static str {
        match self {
            Day::Today => t("Today"),
            Day::Yesterday => t("Yesterday"),
            Day::Week => t("Previous 7 Days"),
            Day::Earlier => t("Earlier"),
        }
    }
}

/// Notes under their days, those written last first: each day there is one of,
/// the place of its first among them all, and where its slips stand under its
/// heading. And how far down they go.
fn days(notes: &[Last], m: &Pile, col: &Col, from: f32, view: View) -> (Vec<(Day, usize, Grid)>, f32) {
    let today = chrono::Local::now().date_naive();
    let day = |at: SystemTime| Day::of((today - chrono::DateTime::<chrono::Local>::from(at).date_naive()).num_days());
    let (mut out, mut first, mut y) = (Vec::new(), 0, from - 8.);
    while let Some(last) = notes.get(first) {
        let of = day(last.at);
        let count = notes[first..].partition_point(|n| day(n.at) == of);
        let grid = match view {
            View::List => Grid::slips(m, col, y + DAY, count),
            View::Grid => Grid::sheets(m, col, y + DAY, count),
        };
        y = grid.end() + if view == View::List { 4. } else { -4. };
        out.push((of, first, grid));
        first += count;
    }
    (out, y)
}

#[cfg(test)]
mod tests {
    use super::{days, gallery, Day, Head, Tab, DAY, OVER_TITLE, PINNED};
    use crate::shell::contents::{Col, Last, Page, PHONE};
    use gpui::{point, px};
    use std::path::Path;
    use super::{listed, View};
    use std::collections::HashMap;
    use std::time::{Duration, SystemTime};

    #[test]
    fn the_head_has_the_garden_beside_a_name_or_over_one_too_long() {
        let short = Head::of(402., 180., 89.);
        assert_eq!((short.over, short.title), (false, OVER_TITLE));
        let long = Head::of(402., 370., 89.);
        assert!(long.over && long.title > 80. && long.title < 110.);
        // Gone up, the names stay at the page's top.
    }

    #[test]
    fn a_gallery_fills_its_columns_and_nothing_lies_on_another() {
        for page in (300..640).step_by(17) {
            let col = Col::of(page as f32, true, &PHONE);
            let (at, tall) = gallery((0..41).map(|i| [0.5, 1.5, 0.75, 1.33][i % 4]), &col);
            for (i, [x, y, w, h]) in at.iter().enumerate() {
                assert!(*x >= 0. && x + w <= col.wide + 0.5 && y + h <= tall, "{page}");
                assert!(at[..i].iter().all(|[a, b, c, d]| a + c <= *x + 0.5 || x + w <= *a + 0.5 || b + d <= *y || y + h <= *b), "{page}: {i}");
            }
        }
    }

    #[test]
    fn notes_stand_under_the_days_they_were_written_on() {
        let day = Duration::from_secs(86_400);
        let notes: Vec<Last> = [0, 0, 1, 3, 5, 40, 400].iter().enumerate().map(|(i, ago)| Last { path: format!("/v/{i}.md").into(), at: SystemTime::now() - day * *ago }).collect();
        let col = Col::of(402., true, &PHONE);
        for view in [View::List, View::Grid] {
            let (days, end) = days(&notes, &PHONE.piles, &col, 100., view);
            assert_eq!(days.iter().map(|(d, first, g)| (*d, *first, g.count)).collect::<Vec<_>>(), [(Day::Today, 0, 2), (Day::Yesterday, 2, 1), (Day::Week, 3, 2), (Day::Earlier, 5, 2)]);
            // Under a sheet is room of its own, which the next heading may take some of.
            assert!(days.windows(2).all(|w| w[1].2.y - DAY >= w[0].2.end() - 8.) && end >= days[3].2.end() - 8.);
            // A day with one note has it as wide as the others.
            assert!(days.iter().all(|(_, _, g)| g.each == days[0].2.each));
        }
    }

    #[test]
    fn each_of_the_three_shows_its_own_way() {
        let page = Page::left_at(Tab::Recent, &HashMap::new());
        page.tabbed.set(true);
        assert_eq!(Tab::ALL.map(|t| page.view_of(t)), [View::List, View::Grid, View::Grid]);
        page.scroll(&None).set_offset(point(px(0.), px(-700.)));
        page.head_gone(100.);
        page.turn_view();
        assert_eq!((page.view(), -f32::from(page.scroll(&None).offset().y)), (View::Grid, 100.));
        assert_eq!(page.view_of(Tab::Folders), View::Grid);
        // In a folder it is the folders' that turns.
        page.go(Some("/v/a".into()));
        page.turn_view();
        assert_eq!(Tab::ALL.map(|t| page.view_of(t)), [View::Grid, View::List, View::Grid]);
        // As it was left.
        let kept = [("recent", "grid"), ("assets", "list")].map(|(a, b)| (a.to_string(), b.to_string())).into();
        assert_eq!(Tab::ALL.map(|t| Page::left_at(Tab::Recent, &kept).view_of(t)), [View::Grid, View::Grid, View::List]);
        // Another vault opened is seen the same way.
        page.turn_to(Tab::Assets);
        let other = page.another();
        assert_eq!((other.tab(), Tab::ALL.map(|t| other.view_of(t))), (page.tab(), Tab::ALL.map(|t| page.view_of(t))));
        let col = Col::of(402., true, &PHONE);
        let (at, tall) = listed(5, &col);
        assert!(at.windows(2).all(|w| w[0][1] + w[0][3] < w[1][1]) && at[4][1] + at[4][3] <= tall);
    }

    #[test]
    fn the_head_is_one_for_the_three_and_each_keeps_its_place() {
        let page = Page::default();
        page.tabbed.set(true);
        // A frame drawn with the page showing scrolled so far; the head's own way is 100.
        let to = |y: f32| {
            page.scroll(&None).set_offset(point(px(0.), px(-y)));
            page.head_gone(100.)
        };
        let y = || -f32::from(page.scroll(&None).offset().y);
        assert_eq!(to(40.), 40.);
        page.turn_to(Tab::Folders);
        // The head has not moved, and the page under it is at its top.
        assert_eq!((y(), page.head_gone(100.)), (40., 40.));
        assert_eq!(to(700.), 100.);
        page.turn_to(Tab::Assets);
        assert_eq!((y(), page.head_gone(100.)), (100., 100.));
        page.turn_to(Tab::Folders);
        assert_eq!((y(), page.head_gone(100.)), (700., 100.));
        // Back down, what is under the head comes first and the head after it.
        assert_eq!(to(120.), 100.);
        assert_eq!(to(30.), 30.);
        page.turn_to(Tab::Recent);
        assert_eq!((y(), page.head_gone(100.)), (30., 30.));
        // One far down under a head that has come back out is as far down still.
        page.turn_to(Tab::Folders);
        to(700.);
        page.turn_to(Tab::Recent);
        to(0.);
        page.turn_to(Tab::Folders);
        assert_eq!((y(), page.gone()), (600., 0.));
        // And the head goes up again with it.
        assert_eq!((to(650.), y()), (50., 650.));
        assert!(Tab::ALL.into_iter().all(|t| Tab::of(t.key()) == t));
        // Back to where it was, after a page scrolled for a name now given up.
        let place = page.place();
        page.turn_to(Tab::Recent);
        to(400.);
        page.stand_at(&place);
        assert_eq!((page.tab(), y(), page.gone(), page.place()), (Tab::Folders, 650., 50., place));
        page.go(Some("/v/.onyx/assets".into()));
        page.assets_are_a_tab(Path::new("/v/.onyx/assets"));
        assert_eq!((page.folder(), page.tab()), (None, Tab::Assets));
    }
}
