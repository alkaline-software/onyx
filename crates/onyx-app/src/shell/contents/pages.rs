//! The vault's own page on an iPhone (`docs/window.md`, The vault's page):
//! three pages under one head, the notes written last, the folders and the
//! assets. The head is the title with the garden beside it, which takes no
//! room of its own but over a name too long to leave it any, and the three's
//! names, which stay at the page's top once the head has gone up. Folders are
//! piles and notes slips, as on a Mac (`piles.rs`), and the assets a gallery
//! of two columns, each picture in its own shape.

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

    /// The one beside it, `by` places on.
    pub fn beside(self, by: i32) -> Option<Self> {
        Self::ALL.get(usize::try_from(self as i32 + by).ok()?).copied()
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

    /// Where the names stand with the page so far up.
    fn tabs_at(&self, y: f32) -> f32 {
        self.tabs.max(y + PINNED)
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

impl Page {
    pub fn tab(&self) -> Tab {
        self.tab.get()
    }

    /// Another of the three. Its page stands where it was left, under a head
    /// that has not moved.
    pub fn turn_to(&self, tab: Tab) {
        if tab == self.tab.get() {
            return;
        }
        let y = -f32::from(self.tabs[self.tab.get() as usize].offset().y);
        self.tab.set(tab);
        let pinned = self.head_tall.get();
        let own = -f32::from(self.tabs[tab as usize].offset().y);
        let y = if y < pinned { y } else { own.max(pinned) };
        self.tabs[tab as usize].set_offset(point(px(0.), px(-y)));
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
        let at = self.at.borrow().clone();
        let scroll = self.scroll(&at);
        let y = -f32::from(scroll.offset().y);
        let pinned = if at.is_some() { 0. } else { self.head_tall.get() };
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
        self.page.head_tall.set(head.tabs - PINNED);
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

    /// The vault's own page, with the one of the three that shows.
    pub(super) fn tabs_page(&self, shows: bool, cx: &mut App) -> AnyElement {
        let Some(tree) = self.tree else { return div().into_any_element() };
        let theme = cx.theme().clone();
        let scroll = self.page.scroll(&None);
        if shows {
            self.scrollers.name(&scroll);
        }
        let head = self.head_of(cx);
        let sight = Sight::of(&scroll);
        let tab = self.page.tab();
        let mut under = div().absolute().inset_0();
        let (mut tall, mut moving) = (head.body, false);
        match tab {
            Tab::Assets => {
                let (els, end, turns) = self.gallery_page(&tree.path, head.body, &sight, shows, &theme);
                (tall, moving) = (end, turns);
                under = under.children(els);
            }
            _ => {
                // Until the disk has said when each was written there is no
                // order to stand them in.
                if let Some(read) = &self.read {
                    let (els, end) = if tab == Tab::Recent { self.recent(read, head.body, &sight, shows, &theme, cx) } else { self.folders(read, head.body, &sight, shows, &theme, cx) };
                    tall = end;
                    under = under.children(els);
                }
            }
        }
        // As the last of the three gives way to this one, and as a vault comes.
        let mut out = vec![crate::widgets::page_in(format!("{}-{}-{}-{}", self.key, tab.key(), self.page.view().key(), tree.path.display()), under)];
        if sight.sees(0., head.tabs) {
            if head.over {
                out.push(div().absolute().left_0().top_0().w_full().child(garden::garden(self.fig, self.col.page, true, self.ground, &theme, self.view)).into_any_element());
            }
            let writes = self.root().is_some_and(|r| self.naming.borrow().as_ref().is_some_and(|(p, _)| p == r));
            let beside = (!head.over && !writes).then(|| self.garden_beside(cx, &theme));
            out.push(div().absolute().left_0().w_full().top(px(head.title)).h(px(self.s.title_h())).children(beside).child(self.title(shows, cx)).into_any_element());
        }
        let y = -f32::from(scroll.offset().y);
        let pinned = y > head.tabs - PINNED;
        let at = head.tabs_at(y);
        // What goes up under the names goes out of sight there.
        out.extend(pinned.then(|| div().absolute().left_0().w_full().top(px(y)).h(px(PINNED + TABS + 6.)).bg(self.ground).block_mouse_except_scroll().into_any_element()));
        out.extend(self.tabs.borrow_mut().take().map(|tabs| div().absolute().left(px(self.col.left)).w(px(self.col.wide)).top(px(at)).h(px(TABS)).flex().items_center().gap(px(2.)).child(div().flex_1().min_w_0().child(tabs)).child(div().flex_shrink_0().mr(px(-(self.s.tool.0 - self.s.tool.1) / 2.)).child(self.view_button(&theme))).into_any_element()));
        // A page with less in it than the last keeps the head where it was.
        let view = f32::from(scroll.bounds().size.height);
        let room = self.foot + self.s.row / 2.;
        let tall = tall.max(y.min(head.tabs) + view - room);
        let page = self.stand_under(Path::new("vault"), out, tall, &scroll, false, if pinned { PINNED + TABS + 6. } else { 0. });
        if moving { div().size_full().child(page).child(crate::widgets::next_frame()).into_any_element() } else { page }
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
        let view = self.page.view();
        let (days, end) = days(&read.last, self.pile_of(), &self.col, from, view);
        let mut out = Vec::new();
        for (day, first, grid) in days {
            if sight.sees(grid.y - DAY, DAY) {
                out.push(self.day_heading(grid.y - DAY, day.title(), theme));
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
                out.push(self.slip(&last.path, grid.place(ix), grid.each, read, Some(under), shows, theme));
            }
        }
        (out, end)
    }

    /// The folders as piles or as rows, New Folder after the last, and the notes in none.
    fn folders(&self, read: &Read, from: f32, sight: &Sight, shows: bool, theme: &Theme, cx: &mut App) -> (Vec<AnyElement>, f32) {
        let (piles, notes) = self.things(&None);
        let (heaps, slips, end) = self.parts(from, piles.len() + 1, notes.len());
        if shows {
            self.keep_pile_named(&piles, &notes, &heaps, &slips);
        }
        let mut out = Vec::new();
        for ix in heaps.seen(sight) {
            out.push(match piles.get(ix) {
                Some(Thing::Folder(e)) if self.rows() => self.folder_row(e, &heaps, ix, read, shows, theme, cx),
                Some(thing) => self.pile(*thing, ix, &heaps, read, shows, theme, cx),
                None if self.rows() => self.new_row(ix, &heaps, theme),
                None => self.new_pile(ix, &heaps, theme),
            });
        }
        for ix in slips.seen(sight) {
            out.push(self.slip(notes[ix].path(), slips.place(ix), slips.each, read, None, shows, theme));
        }
        (out, end)
    }

    /// The place of a pile that is not there yet: New Folder.
    fn new_pile(&self, ix: usize, g: &Grid, theme: &Theme) -> AnyElement {
        let m = self.pile_of();
        let (x, y) = g.place(ix);
        let light = format!("{}-new-pile", self.key);
        let by = lit(&light);
        let on = self.on.clone();
        let ink = mix(theme.muted_foreground, theme.foreground, by);
        div()
            .id(ElementId::Name(light.clone().into()))
            .absolute()
            .left(px(x))
            .top(px(y))
            .w(px(g.each))
            .h(px(g.sheet + m.down + m.name.1))
            .cursor_pointer()
            .child(hover_layer(light))
            .on_click(move |_, window, cx| {
                swallow_click(window, cx);
                on(Ask::NewFolder, window, cx);
            })
            .child(
                div()
                    .relative()
                    .w_full()
                    .h(px(g.sheet))
                    .rounded(px(m.round))
                    .border_1()
                    .border_dashed()
                    .border_color(theme.foreground.opacity(0.2 + 0.2 * by))
                    .flex()
                    .items_center()
                    .justify_center()
                    .children(press_light(m.round))
                    .child(Icon::default().path("icons/folder-plus.svg").with_size(px(26.)).text_color(ink)),
            )
            .child(div().absolute().left(px(3.)).right(px(3.)).bottom_0().h(px(m.name.1)).truncate().text_size(px(m.name.0)).line_height(px(m.name.1)).text_color(ink).child(t("New Folder")))
            .into_any_element()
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
    fn gallery_page(&self, root: &Path, from: f32, sight: &Sight, shows: bool, theme: &Theme) -> (Vec<AnyElement>, f32, bool) {
        let Some((shelves, _, listed)) = self.assets else { return (Vec::new(), from, false) };
        let (s, col) = (&self.s, &self.col);
        let (mut out, mut end, mut moving) = (Vec::new(), from, false);
        for ((shelf, files), at) in shelves.iter().zip(self.sections(root, from)) {
            let top = at.y + s.row;
            let tall = ((at.tall + 8.) * at.out).round();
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
            let els: Vec<AnyElement> = seen.map(|((path, of), place)| if self.page.view_of(Tab::Assets) == View::List { self.file_row(path, *of, *place, shows, theme) } else { self.exhibit(path, *of, *place, shows, theme) }).collect();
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
        let on = self.on.clone();
        self.tool("view", self.page.view().other().icon(), theme.muted_foreground, theme).on_click(move |_, window, cx| {
            swallow_click(window, cx);
            on(Ask::View, window, cx);
        }).into_any_element()
    }

    /// A row on its own card: what is pressed, and what it lights as.
    fn bar(&self, id: String, path: &Path, by: f32, [x, y, w, h]: [f32; 4], press: Ask, theme: &Theme) -> Stateful<Div> {
        let dark = theme.mode.is_dark();
        let ground = card_ground(theme);
        let ground = mix(ground, ground.blend(theme.primary.opacity(if dark { 0.08 } else { 0.05 })), by);
        let (open, menu, asked) = (self.on.clone(), self.on.clone(), path.to_path_buf());
        h_flex()
            .id(ElementId::Name(id.clone().into()))
            .absolute()
            .left(px(x))
            .top(px(y))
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
    pub(super) fn folder_row(&self, e: &Entry, g: &Grid, ix: usize, read: &Read, shows: bool, theme: &Theme, cx: &App) -> AnyElement {
        let m = self.pile_of();
        let ((x, y), muted) = (g.place(ix), theme.muted_foreground);
        let light = format!("{}-folder-{}", self.key, e.path.display());
        let held = self.pressed.as_ref() == Some(&e.path) || self.stands_on(false, &e.path) && shows;
        let by = lit(&light).max(crate::widgets::chosen(&light, held));
        let field = if shows { self.field(&e.path) } else { None };
        let last = read.newest.get(&e.path).filter(|note| !self.covers.hides(note));
        let under = last.map(|note| {
            let when = read.times.get(note).copied().map(day_and_time);
            when.map_or_else(|| vault::title(note), |when| format!("{when} · {}", vault::title(note)))
        });
        self.bar(light, &e.path, by, [x, y, g.each, g.sheet], Ask::Go(Some(e.path.clone())), theme)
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
            .child(Icon::default().path("icons/chevron-right.svg").with_size(px(14.)).flex_shrink_0().text_color(muted).ml(px(-6.)))
            .into_any_element()
    }

    /// The place of a folder that is not there yet, after the others' rows.
    fn new_row(&self, ix: usize, g: &Grid, theme: &Theme) -> AnyElement {
        let ((x, y), m) = (g.place(ix), self.pile_of());
        let light = format!("{}-new-row", self.key);
        let by = lit(&light);
        let on = self.on.clone();
        let ink = mix(theme.muted_foreground, theme.foreground, by);
        h_flex()
            .id(ElementId::Name(light.clone().into()))
            .absolute()
            .left(px(x))
            .top(px(y))
            .w(px(g.each))
            .h(px(g.sheet))
            .px(px(m.slip_in.0 - 1.))
            .gap(px(13.))
            .rounded(px(12.))
            .border_1()
            .border_dashed()
            .border_color(theme.foreground.opacity(0.2 + 0.2 * by))
            .cursor_pointer()
            .child(hover_layer(light))
            .children(press_light(12.))
            .on_click(move |_, window, cx| {
                swallow_click(window, cx);
                on(Ask::NewFolder, window, cx);
            })
            .child(Icon::default().path("icons/folder-plus.svg").with_size(px(24.)).flex_shrink_0().text_color(ink))
            .child(div().min_w_0().truncate().text_size(px(m.name.0)).line_height(px(m.name.1)).text_color(ink).child(t("New Folder")))
            .into_any_element()
    }

    /// A file in a list: small as it looks, and its name.
    fn file_row(&self, path: &Path, of: FileType, [x, y, w, h]: [f32; 4], shows: bool, theme: &Theme) -> AnyElement {
        let light = format!("{}-file-{}", self.key, path.display());
        let held = self.pressed.as_deref() == Some(path) || self.stands_on(false, path) && shows;
        let by = lit(&light).max(crate::widgets::chosen(&light, held));
        let field = if shows { self.field(path) } else { None };
        let coming = self.coming.as_deref() == Some(path);
        self.bar(light, path, by, [x, y, w, h], Ask::Open(path.to_path_buf()), theme)
            .pl(px((h - FILE.2) / 2. - 1.))
            .pr(px(13.))
            .gap(px(12.))
            .child(self.cover(path, of, (FILE.2, FILE.2), Cut::Square, 7., theme.mode.is_dark(), theme).flex_shrink_0())
            .child(crate::widgets::named(div().flex_1().min_w_0().text_size(px(self.s.tile_px().max(14.))).text_color(theme.foreground), vault_name(path), field))
            .when(coming, |d| d.child(super::super::library::coming(NAME.0, theme.foreground)))
            .into_any_element()
    }

    /// Everywhere the keys can stand on the one of the three that shows.
    pub(super) fn tab_stops(&self, cx: &App) -> Vec<Stop> {
        let (Some(tree), from) = (self.tree, self.head_of(cx).body) else { return Vec::new() };
        let note = |path: &Path, grid: &Grid, ix: usize| { let (x, y) = grid.place(ix); Stop { path: path.to_path_buf(), card: true, at: [x, y, grid.each, grid.tall] } };
        match (self.page.tab(), &self.read) {
            (Tab::Recent, Some(read)) => days(&read.last, self.pile_of(), &self.col, from, self.page.view()).0.into_iter().flat_map(|(_, first, grid)| (0..grid.count).map(move |ix| note(&read.last[first + ix].path, &grid, ix))).collect(),
            (Tab::Folders, _) => self.stops_of(&None, from, 1).0,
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
        assert_eq!((short.tabs_at(0.), short.tabs_at(900.)), (short.tabs, 900. + PINNED));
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
        page.head_tall.set(100.);
        page.scroll(&None).set_offset(point(px(0.), px(-700.)));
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
    fn a_tab_turned_to_leaves_the_head_where_it_was() {
        let page = Page::default();
        page.head_tall.set(100.);
        let y = |page: &Page| -f32::from(page.scroll(&None).offset().y);
        page.tabbed.set(true);
        page.scroll(&None).set_offset(point(px(0.), px(-40.)));
        page.turn_to(Tab::Folders);
        assert_eq!(y(&page), 40.);
        // The names at the page's top stay there, and the way back is to where it was left.
        page.scroll(&None).set_offset(point(px(0.), px(-700.)));
        page.turn_to(Tab::Assets);
        assert_eq!(y(&page), 100.);
        page.turn_to(Tab::Folders);
        assert_eq!(y(&page), 700.);
        assert_eq!((Tab::Recent.beside(-1), Tab::Recent.beside(1), Tab::Assets.beside(1)), (None, Some(Tab::Folders), None));
        assert!(Tab::ALL.into_iter().all(|t| Tab::of(t.key()) == t));
        page.go(Some("/v/.onyx/assets".into()));
        page.assets_are_a_tab(Path::new("/v/.onyx/assets"));
        assert_eq!((page.folder(), page.tab()), (None, Tab::Assets));
    }
}
