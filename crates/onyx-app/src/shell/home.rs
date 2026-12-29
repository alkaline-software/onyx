//! The vault's page in the main window (`contents.rs` draws it): what it is
//! drawn from and what is done with what it asks, on a Mac, an iPad and an
//! iPhone; what floats over its foot, Search and New Note; the middle of an
//! iPhone's title row; and the list of the vaults, which its title opens
//! (`docs/window.md`, The vault's page). A vault chosen there is shown,
//! whichever container it is in.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant, SystemTime};

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_component::input::Input;
use gpui_component::scroll::ScrollableElement as _;
use gpui_component::tooltip::ManagedTooltipExt as _;
use gpui_component::{h_flex, v_flex, ActiveTheme as _, Icon, Sizable as _};

use onyx_core::vault;

use super::contents::{card_ground, entry_at, keep, notes_in, read_faces, rule, step, tray, words_w, Ask, Col, Faces, Front, Reads, Sizes, Stop, Tab, View, Way, PHONE, PILES, TABLET};
use super::library::{guests, vault_badge, vault_list, vault_name, vaults_here};
use super::{edge_fade, greeting, Escape, NameAt, NewFolder, NewNote, Shell, CARD_R, HAND_TITLE_H, SHEET_CONTEXT};
use crate::i18n::t;
use crate::menu::Entry;
use crate::widgets::{choice_pill, in_hand, kbd_hint, lit, make_half, make_plate, mix, press_light, swallow_click, tip, Glide, Lights as _, Press, SLIDE};

/// How tall what floats over the page's foot is under a finger, and the room
/// under it: the least on an iPhone, and on an iPad.
const FOOT: f32 = 52.;
const FOOT_IN: [f32; 2] = [12., 20.];
/// How wide each half of the foot's plate is that makes a folder or a note.
const MAKE: f32 = 54.;
/// On a wide page Search, New Note and New Folder stand on the greeting's line, or a folder's name's.
struct Tools {
    tall: f32,
    /// The search: how wide, the room before its icon, and its words' size.
    search: (f32, f32),
    text: f32,
    icon: f32,
    /// How wide each half of the plate is that makes a note or a folder.
    half: f32,
}

const TOOLS: Tools = Tools { tall: 34., search: (210., 13.), text: 13., icon: 16., half: 42. };
/// An iPad's.
const TOOLS_IN_HAND: Tools = Tools { tall: 44., search: (220., 15.), text: 15., icon: 20., half: 52. };
/// Between two of them.
const TOOL_GAP: f32 = 8.;

fn tools() -> &'static Tools {
    if in_hand() { &TOOLS_IN_HAND } else { &TOOLS }
}
/// How far under the page's top the search stands where its line has gone up.
const PINNED: f32 = 10.;

/// Where the search's list stands in a page whose column begins at `left` and is
/// `wide`, with `after` of it behind the field: its left and its
/// width. Under a field at rest it ends where the field does, as wide as `most`
/// and never less than the field; under one that has come out over its row it is
/// as wide as the row.
fn search_spot(left: f32, wide: f32, after: f32, field: Option<f32>, most: f32) -> (f32, f32) {
    const EDGE: f32 = 12.;
    let end = left + wide - after;
    match field {
        Some(field) => {
            let w = most.min(end - EDGE).max(field);
            (end - w, w)
        }
        None => (left, wide),
    }
}

/// The room under a Mac's page.
const UNDER: f32 = 18.;

/// The list of the vaults: the room over its rows, a container's row and a
/// vault's, its words, their icons and the column those stand in.
struct Listing {
    head: f32,
    group: f32,
    vault: f32,
    wide: f32,
    side: f32,
    mark: f32,
    column: f32,
    apart: f32,
    text: f32,
    small: f32,
    icon: f32,
    tool: (f32, f32),
    tick: (f32, f32),
    round: f32,
}

const SHEET: Listing = Listing { head: 22., group: 48., vault: 56., wide: 340., side: 20., mark: 34., column: 34., apart: 14., text: 17., small: 15., icon: 20., tool: (44., 19.), tick: (22., 20.), round: 34. };
/// A finger's list as a card under a wide page's title.
const CARD: Listing = Listing { head: 8., round: 18., ..SHEET };
const POINTED: Listing = Listing { head: 6., group: 32., vault: 36., wide: 300., side: 12., mark: 22., column: 22., apart: 10., text: 13., small: 12., icon: 15., tool: (24., 14.), tick: (16., 14.), round: 12. };

/// Between two containers in the list, and round the line over its last rows.
const APART: f32 = 6.;
const LINE: f32 = 17.;

/// What this page keeps between frames.
#[derive(Default)]
pub(crate) struct Home {
    /// Which vault shown this is, counted.
    pub(super) serial: usize,
    /// The list of the vaults: on its way or there, whether it is coming, how
    /// far down a finger has it, and the finger's last move and speed.
    sheet: Option<Glide>,
    pub(super) sheet_open: bool,
    sheet_pull: f32,
    sheet_swipe: Option<(Instant, f32)>,
    sheet_scroll: ScrollHandle,
    sheet_at: Rc<Cell<Bounds<Pixels>>>,
    /// What it drops from on a wide page, kept from when it was opened.
    sheet_from: Bounds<Pixels>,
    /// The containers in it, and the vault the keys stand on.
    places: Vec<PathBuf>,
    sheet_on: Option<PathBuf>,
    /// How many notes each vault holds, as the list last had them read.
    counts: HashMap<PathBuf, usize>,
    counting: Option<Task<()>>,
    /// A folder is asked for on this page, to be named in its row here.
    pub(super) here: bool,
    reads: Reads,
    /// What the sheets of a Mac's page show (`contents/piles.rs`).
    faces: RefCell<Faces>,
    /// Where the keys stand on the page: on a card or on a row.
    stands: Option<(bool, PathBuf)>,
    /// Where each container's own button stands in the list.
    more_at: RefCell<HashMap<PathBuf, Rc<Cell<Bounds<Pixels>>>>>,
    /// A finger is on its way sideways over the three pages (`tab_swipe`): when
    /// it last went, and how fast it goes, points a second.
    tab_swipe: Option<(Instant, f32)>,
    title_at: Rc<Cell<Bounds<Pixels>>>,
    /// The title's name in the strip, once the page has gone up under it.
    small_at: Rc<Cell<Bounds<Pixels>>>,
    foot_at: [Rc<Cell<Bounds<Pixels>>>; 2],
    /// Where the row being named begins in its page, and how tall it is.
    named: Cell<Option<(f32, f32)>>,
}

impl Home {
    /// What was last read of a vault's notes.
    pub(super) fn reads_of(&self, root: &Path) -> Option<std::sync::Arc<super::contents::Read>> {
        self.reads.of(root)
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

/// How near the screen's left edge a finger is the system's own swipe from there.
const EDGE: Pixels = px(16.);

impl Shell {
    /// Whether what shows is this page.
    pub(super) fn hand_home(&self) -> bool {
        self.shown.is_none()
    }

    /// The folder's page showing, by the page over it: what the back button
    /// and the swipe from the edge go to.
    pub(super) fn hand_back(&self) -> Option<Option<PathBuf>> {
        if !self.hand_home() || (self.compact && self.sidebar_open) {
            return None;
        }
        let root = self.vault_root()?;
        let at = self.home.folder()?;
        Some(at.parent().filter(|p| *p != root && at != vault::assets(root)).map(Path::to_path_buf))
    }

    /// When the vault's notes were written and the last few's words, read off
    /// the window's thread: all of them, or only those just written.
    pub(super) fn read_notes(&mut self, only: Option<Vec<PathBuf>>, cx: &mut Context<Self>) {
        let Some(v) = &self.vault else { return };
        self.hand.faces.get_mut().again();
        if only.is_none() {
            self.home.tree_changed();
        }
        self.hand.reads.read(&v.tree, only, |s| &mut s.hand.reads, cx);
    }

    // -- the page -----------------------------------------------------------

    pub(super) fn front_sizes(&self) -> &'static Sizes {
        match (in_hand(), self.compact) {
            (true, true) => &PHONE,
            (true, false) => &TABLET,
            _ => &PILES,
        }
    }

    /// Whether a folder of the vault has folders in it.
    fn has_folders(&self, dir: &Path) -> bool {
        self.vault.as_ref().and_then(|v| entry_at(&v.tree, dir)).is_some_and(|e| e.children.iter().any(|c| c.dir))
    }

    /// Whether the page showing is the assets'.
    fn on_assets(&self) -> bool {
        if self.front_sizes().tabs && self.home.folder().is_none() && self.home.tab() == Tab::Assets {
            return true;
        }
        self.home.folder().is_some_and(|f| self.vault_root().is_some_and(|r| f == vault::assets(r)))
    }

    /// A file on the shelf at the page's foot has no name there to be written
    /// over: the assets' page, where it has one.
    pub(super) fn to_its_tile(&mut self, path: &Path) {
        if self.menu_at != NameAt::Page || self.on_assets() {
            return;
        }
        let Some(root) = self.vault_root().map(Path::to_path_buf) else { return };
        self.home.open_fold(&root, self.library.shelf(path));
        self.home.go(Some(vault::assets(&root)));
    }

    /// Whether the names on the page showing are those of piles and sheets,
    /// which are in the words' face; the assets' are not.
    pub(super) fn names_on_piles(&self) -> bool {
        !self.on_assets()
    }

    /// The files whose covers the page keeps, and those of them written since.
    pub(super) fn hand_covers(&self) -> Vec<(PathBuf, Option<SystemTime>)> {
        self.hand.faces.borrow().held()
    }

    pub(super) fn hand_covers_stale(&mut self, paths: &[PathBuf], cx: &mut Context<Self>) {
        let old = self.hand.faces.get_mut().stale(paths);
        old.into_iter().for_each(|image| cx.drop_image(image, None));
        self.hand.faces.get_mut().again();
    }

    fn front_col(&self) -> Col {
        Col::of(if self.compact { f32::from(self.room.width) } else { self.page_w }, self.compact, self.front_sizes())
    }

    /// The page as it is drawn now, for `f`.
    fn front<R>(&self, cx: &mut Context<Self>, f: impl FnOnce(&Front, &mut Context<Self>) -> R) -> R {
        let theme = cx.theme().clone();
        let s = self.front_sizes();
        self.home.has_tabs(s.tabs);
        if let Some(root) = self.vault_root().filter(|_| s.tabs) {
            self.home.assets_are_a_tab(&vault::assets(root));
        }
        let pile = s.piles;
        let size = match self.rename_at {
            NameAt::Vault => s.name_px(),
            _ if self.rename == self.home.folder() => s.head_px(),
            // A folder's under its pile, and a note's on its sheet.
            _ if self.names_on_piles() => match self.rename.as_deref().filter(|p| vault::is_note(p)) {
                // On its slip where the page has folders, and else on its sheet.
                Some(_) if s.tabs && self.home.folder().is_none() => pile.title_px(self.home.tab() != Tab::Recent || self.home.view() == View::List),
                Some(note) => pile.title_px(s.tabs && self.home.view() == View::List || note.parent().is_some_and(|up| self.has_folders(up))),
                None => pile.name_px(),
            },
            _ if self.on_assets() => s.tile_px(),
            _ => s.text_px(),
        };
        let naming = self.rename.clone().filter(|_| matches!(self.rename_at, NameAt::Page | NameAt::Vault)).and_then(|p| self.naming_at(&p, self.rename_at, size, cx).map(|field| (p, field)));
        let this = cx.entity().downgrade();
        let drawing = |path: &Path, w: f32, h: f32| self.drawing(path, w, h);
        let drag = |path: &Path| self.drag_of(path);
        let container = self.container();
        let front = Front {
            key: "front",
            tree: self.vault.as_ref().map(|v| &v.tree),
            kept: kept_place(self.vault_root(), container.as_deref()),
            read: self.vault_root().and_then(|r| self.hand.reads.of(r)),
            assets: Some((self.library.shelves(), self.library.count(), self.library.listed)),
            shapes: (self.library.shapes(), self.library.reading),
            tabs: Default::default(),
            drawing: Some(&drawing),
            // An iPhone's title row greets.
            greeting: (!self.compact).then(|| greeting(&self.user_name)),
            page: &self.home,
            look: &self.look,
            fig: &self.home_fig,
            s: *s,
            col: self.front_col(),
            tall: f32::from(self.room.height),
            ground: theme.background,
            round: if self.compact { Corners::default() } else { Corners { bottom_left: CARD_R, bottom_right: CARD_R, ..Default::default() } },
            foot: self.hand_foot_room(),
            fade: if self.keys_out || !self.compact { 0. } else { self.hand_foot_in() + FOOT + if f32::from(self.safe.bottom) > 0. { 52. } else { 40. } },
            covers: self.vault_root().map(|r| crate::folder_look::Covers::of(r, cx)).unwrap_or_default(),
            pressed: self.pressed.clone().filter(|_| self.menus.open.is_some()),
            stands: self.hand.stands.clone(),
            coming: self.fetching.clone(),
            naming: RefCell::new(naming),
            faces: Some(&self.hand.faces),
            tools: if s.tabs { 0. } else { self.tools_w() + 24. },
            gives: if s.tabs { 1. } else { 1. - self.search_out(cx) },
            drags: (!in_hand()).then_some(&drag),
            title_at: self.hand.title_at.clone(),
            named: &self.hand.named,
            scrollers: &self.scrollers,
            swiped: &self.swiped,
            list: Cell::new("in"),
            view: cx.entity_id(),
            on: Rc::new(move |ask, window, cx| {
                let _ = this.update(cx, |s, cx| s.front_asked(ask, window, cx));
            }),
        };
        f(&front, cx)
    }

    pub(super) fn render_home(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if self.vault.is_some() {
            let tabs = self.front_sizes().tabs.then(|| self.front_tabs(cx));
            let page = self.front(cx, |front, cx| {
                *front.tabs.borrow_mut() = tabs;
                front.render(window, cx)
            });
            self.read_faces(cx);
            return if self.front_sizes().tabs { page } else { div().size_full().relative().child(page).children(self.home_tools(window, cx)).into_any_element() };
        }
        // What to do first: a container chosen or made, then a vault in it.
        let theme = cx.theme().clone();
        let size = |pill: Stateful<Div>| if in_hand() { pill.h(px(48.)).px(px(22.)).gap(px(9.)).text_size(px(17.)) } else { pill.h(px(34.)).px(px(16.)).gap(px(8.)).text_size(px(13.)) };
        let (words, does) = if self.container().is_some() {
            let new = size(choice_pill("first-vault", "icons/plus.svg", t("New Vault…").to_string(), Press::Primary, false, &theme)).on_click(cx.listener(|this, _, window, cx| {
                swallow_click(window, cx);
                this.start_new_vault(window, cx)
            }));
            (t("Create a vault to start."), h_flex().child(new))
        } else {
            let choose = size(choice_pill("first-choose", "icons/folder-open.svg", t("Choose Container…").to_string(), Press::Primary, false, &theme)).on_click(cx.listener(|this, _, window, cx| {
                swallow_click(window, cx);
                this.choose_container(window, cx)
            }));
            let obsidian = size(choice_pill("first-obsidian", "icons/crystal.svg", t("From Obsidian…").to_string(), Press::Of(super::obsidian::amethyst(cx)), false, &theme)).on_click(cx.listener(|this, _, window, cx| {
                swallow_click(window, cx);
                this.open_from_obsidian(cx)
            }));
            (t("Choose a container to start."), h_flex().flex_wrap().justify_center().gap(px(8.)).child(choose).child(obsidian))
        };
        self.front(cx, |front, cx| front.before(words, does, cx))
    }

    /// The names of an iPhone's three pages, the one showing on a plate.
    fn front_tabs(&self, cx: &mut Context<Self>) -> AnyElement {
        let options = Tab::ALL.map(|tab| (tab.key(), tab.icon(), tab.title().into())).to_vec();
        let between = self.home.sliding().map(|(a, b, share)| (a.key(), b.key(), share));
        self.motion.segmented_between("front-tabs", options, self.home.tab().key(), between, true, Rc::new(|this: &mut Self, key, window, cx| {
            swallow_click(window, cx);
            this.turn_front(Tab::of(key), window, cx);
        }), cx)
    }

    fn turn_front(&mut self, tab: Tab, window: &mut Window, cx: &mut Context<Self>) {
        if tab == self.home.tab() && !self.home.slides() || !self.finish_rename(false, window, cx) {
            return;
        }
        self.unstand();
        self.home.slide_to(tab);
        self.save_ui(window);
        cx.notify();
    }

    /// A finger drawn sideways over the three takes the page with it, and let go
    /// it turns or goes back (`contents/slide.rs`). Which way a finger goes is told
    /// once, as it is known to go at all, and holds until it is lifted. True for
    /// all of its way, which scrolls nothing.
    pub(super) fn tab_swipe(&mut self, e: &ScrollEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.front_sizes().tabs || e.source != ScrollSource::Touch {
            return false;
        }
        let d = e.delta.pixel_delta(px(20.));
        let (dx, dy) = (f32::from(d.x), f32::from(d.y));
        if e.touch_phase == TouchPhase::Started {
            if dx == 0. && dy == 0. {
                // Its way is not known yet (`turn_known`).
                return false;
            }
            let covered = self.sidebar_open || self.hand.sheet_open || self.menus.open.is_some() || self.search_open || self.settings_in || self.naming() || self.scrollers.covers();
            // From the screen's left edge a finger brings the drawer (`side_pull_begins`).
            let edge = dx > 0. && e.position.x < EDGE;
            let own = !covered && !edge && self.hand_home() && self.vault.is_some() && self.home.folder().is_none() && self.home.turn().is_none() && dx.abs() > 1.2 * dy.abs();
            self.hand.tab_swipe = own.then(|| (Instant::now() - Duration::from_millis(16), 0.));
            if own {
                self.unstand();
                // What the finger went before it was known to go is not made up for,
                // or the page would jump under it.
                self.home.slide_begins();
                self.end_fling(e.position, window, cx);
                cx.notify();
            } else if self.home.slides() {
                // Caught on its way by a finger that goes up or down.
                self.home.slide_ends(0., 1.);
            }
            return own;
        }
        let Some((last, speed)) = self.hand.tab_swipe else { return false };
        let width = f32::from(self.room.width).max(1.);
        if matches!(e.touch_phase, TouchPhase::Ended | TouchPhase::Cancelled) {
            self.hand.tab_swipe = None;
            // One that stood still before it was lifted has no pace left.
            let speed = if last.elapsed() > Duration::from_millis(90) || e.touch_phase == TouchPhase::Cancelled { 0. } else { speed };
            self.home.slide_ends(speed, width);
            self.save_ui(window);
            self.end_fling(e.position, window, cx);
        } else if dx != 0. {
            self.home.slide_by(dx / width);
            let pace = dx / last.elapsed().as_secs_f32().max(0.004);
            self.hand.tab_swipe = Some((Instant::now(), speed * 0.4 + pace * 0.6));
        }
        cx.notify();
        true
    }

    /// A finger put down on the three while they settle holds them there, and
    /// lifted with nothing more they go on.
    pub(super) fn hold_tabs(&mut self, cx: &mut Context<Self>) {
        if self.hand.tab_swipe.is_none() && self.home.slides_free() {
            self.home.slide_begins();
            cx.notify();
        }
    }

    pub(super) fn let_tabs_go(&mut self, cx: &mut Context<Self>) {
        if self.hand.tab_swipe.is_none() && self.home.slides() && !self.home.slides_free() {
            self.home.slide_ends(0., 1.);
            cx.notify();
        }
    }

    /// What the frame just built asked for its sheets, read (`contents::read_faces`).
    fn read_faces(&self, cx: &mut Context<Self>) {
        let files = || Some(self.library.shelves().iter().flat_map(|(_, files)| files).map(|(p, _)| p.clone()).collect());
        read_faces(&self.hand.faces, self.vault_root(), files, |s: &mut Self| s.hand.faces.get_mut(), cx);
    }

    /// The keys stand nowhere on the page, and the file they had chosen is let
    /// go of with them: ⌘⌫ acts on nothing that is not seen lit.
    pub(super) fn unstand(&mut self) -> bool {
        let Some((_, path)) = self.hand.stands.take() else { return false };
        if self.choice.marked == [path] {
            self.choice.marked.clear();
        }
        true
    }

    fn front_asked(&mut self, ask: Ask, window: &mut Window, cx: &mut Context<Self>) {
        self.unstand();
        match ask {
            Ask::Open(path) => self.open_note(path, window, cx),
            Ask::Go(to) => self.home.go(to),
            Ask::Back => self.hand_go_back(cx),
            Ask::Fold(of) => {
                if let Some(root) = self.vault_root().map(Path::to_path_buf) {
                    self.home.turn_fold(&root, of);
                }
            }
            Ask::Vaults => self.toggle_vaults(window, cx),
            Ask::VaultMenu(at) => {
                if let Some(root) = self.vault_root().map(Path::to_path_buf) {
                    self.show_vault_menu(root, NameAt::Vault, at, cx);
                }
            }
            Ask::Menu(path, at) => self.home_menu(path, at, window, cx),
            Ask::View => {
                        self.unstand();
                self.home.turn_view();
                self.save_ui(window);
                cx.notify();
            }
            Ask::Moved(drag, into) => self.tree_drop(&drag, into, window, cx),
            Ask::Brought(paths, into) => self.bring_files(paths, into, window, cx),
        }
        cx.notify();
    }

    // -- the keys -----------------------------------------------------------

    /// A key while the keyboard is in no words: the list of the vaults has it
    /// while it is there, and else the page, whose cards and rows the arrows
    /// walk, ↩ opens and ⌘↑ goes up from.
    pub(super) fn home_key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !self.hand_home() || self.rename.is_some() || self.menus.open.is_some() || self.search_open || self.settings_in || (self.compact && self.sidebar_open) || !self.focus.is_focused(window) {
            return;
        }
        let key = e.keystroke.key.as_str();
        let held = &e.keystroke.modifiers;
        let way = match key {
            "up" => Some(Way::Up),
            "down" => Some(Way::Down),
            "left" => Some(Way::Left),
            "right" => Some(Way::Right),
            _ => None,
        };
        if held.secondary(cx) && way == Some(Way::Up) && !self.hand.sheet_open {
            cx.stop_propagation();
            return self.hand_go_back(cx);
        }
        if held.modified() {
            return;
        }
        if self.hand.sheet_open {
            if self.list_key(key, way, window, cx) {
                cx.stop_propagation();
            }
            return;
        }
        let stops = self.front(cx, |front, cx| front.stops(cx));
        let at = self.hand.stands.as_ref().and_then(|(card, path)| stops.iter().position(|s| s.card == *card && s.path == *path));
        if let Some(way) = way {
            cx.stop_propagation();
            let Some(to) = step(&stops, at, way).map(|ix| stops[ix].clone()) else { return };
            self.front(cx, |front, _| front.show(&to));
            // The file the keys stand on is the one chosen, as in the tree.
            if to.path.is_dir() && self.vault_root().is_some_and(|r| to.path.starts_with(vault::own(r))) {
                self.choice.marked.clear();
            } else {
                self.choose(&to.path, cx);
            }
            self.hand.stands = Some((to.card, to.path));
            cx.notify();
        } else if key == "enter" {
            let Some(Stop { path, .. }) = at.map(|ix| stops[ix].clone()) else { return };
            cx.stop_propagation();
            let ask = match self.vault_root() {
                Some(root) if path.parent() == Some(vault::assets(root).as_path()) && path.is_dir() => onyx_core::shelves::Shelf::all().find(|s| s.dir(root) == path).map(Ask::Fold),
                _ if path.is_dir() => Some(Ask::Go(Some(path.clone()))),
                _ => Some(Ask::Open(path.clone())),
            };
            let Some(ask) = ask else { return };
            let folds = matches!(ask, Ask::Fold(_));
            self.front_asked(ask, window, cx);
            // A category opened keeps the keys, and a page gone into gives them
            // its first row.
            self.hand.stands = folds.then_some((false, path));
        }
    }

    /// The keys in the list of the vaults: from one to the next, ↩ to the one
    /// they stand on.
    fn list_key(&mut self, key: &str, way: Option<Way>, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let all: Vec<PathBuf> = self.sheet_groups().into_iter().flat_map(|(_, v)| v).collect();
        let on = self.hand.sheet_on.clone().or_else(|| self.vault_root().map(Path::to_path_buf));
        let at = on.as_ref().and_then(|on| all.iter().position(|v| v == on));
        let to = match (key, way) {
            ("enter", _) => {
                if let Some(root) = on.filter(|r| all.contains(r)) {
                    self.go_to_vault(root, window, cx);
                }
                return true;
            }
            ("home", _) => 0,
            ("end", _) => all.len().saturating_sub(1),
            (_, Some(Way::Down)) => at.map_or(0, |ix| (ix + 1) % all.len()),
            (_, Some(Way::Up)) => at.map_or(all.len().saturating_sub(1), |ix| (ix + all.len() - 1) % all.len()),
            _ => return false,
        };
        self.hand.sheet_on = all.get(to).cloned();
        if let Some(top) = self.hand.sheet_on.as_ref().and_then(|v| self.sheet_row(v)) {
            keep(&self.hand.sheet_scroll, top, self.listing().vault, 0.);
        }
        cx.notify();
        true
    }

    /// Escape over the page: the list put away, a name let go of the keys, a
    /// folder's page gone back from. True where it did something.
    pub(super) fn home_escape(&mut self, cx: &mut Context<Self>) -> bool {
        if self.hand.sheet_open {
            self.close_vaults(cx);
            return true;
        }
        if !self.hand_home() || self.rename.is_some() || self.menus.open.is_some() || self.search_open || self.rail_fly.is_some() {
            return false;
        }
        if self.unstand() {
            cx.notify();
            return true;
        }
        let back = self.hand_back().is_some();
        self.hand_go_back(cx);
        back
    }

    // -- the foot's room ----------------------------------------------------

    /// What the foot's buttons take of the page, from the screen's edge, or
    /// the keyboard while a name is written.
    fn hand_foot_room(&self) -> f32 {
        if self.keys_out {
            return f32::from(self.foot()) + 8.;
        }
        if in_hand() { self.hand_foot_in() + FOOT } else { UNDER }
    }

    /// The room under the foot's buttons.
    fn hand_foot_in(&self) -> f32 {
        if self.compact { f32::from(self.safe.bottom).max(FOOT_IN[0]) } else { FOOT_IN[1] }
    }

    /// The row being named brought clear of the keyboard and the page's top.
    pub(super) fn hand_keep_name(&self) {
        let Some((top, tall)) = self.hand.named.get().filter(|_| self.hand_home() && self.rename.is_some()) else { return };
        keep(&self.home.scroll(&self.home.folder()), top, tall, self.hand_foot_room());
    }

    // -- the title row ------------------------------------------------------

    /// How far the page's title has gone under the title row.
    fn title_gone(&self) -> f32 {
        let y = if self.front_sizes().tabs { self.home.gone() } else { -f32::from(self.home.scroll(&None).offset().y) };
        passed_title(y, self.home.title_y() + if self.front_sizes().tabs { -8. } else { 2. })
    }

    /// The middle of the title row: an iPhone's greeting, and once the page's
    /// title has gone under the row its name, the same button as the title.
    /// Neither moves: each fades where it stands, by the scroll. A wide page's
    /// row has the name alone, while no tab stands there.
    pub(super) fn hand_title(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let y = |of: &Option<PathBuf>| -f32::from(self.home.scroll(of).offset().y);
        let home = if self.vault.is_some() { self.title_gone() } else { 0. };
        // How far each page is in front, while one turns to the other.
        let at = self.home.folder().filter(|_| self.vault.is_some());
        let turn = self.home.turn();
        let part = |of: &Option<PathBuf>| match &turn {
            Some((was, t)) => if *of == at { *t } else if of == was { 1. - *t } else { 0. },
            None => (*of == at) as u8 as f32,
        };
        let (tall, text, arrow) = if in_hand() { (44., 17., 14.) } else { (28., 13., 12.) };
        let line = |show: f32| h_flex().absolute().inset_0().justify_center().opacity(show);
        let own = part(&None);
        let mut row = div().relative().w_full().h(px(tall));
        if self.compact && own * (1. - home) > 0.004 {
            let room = f32::from(self.room.width) - 128.;
            let words = greeting(&self.user_name);
            let size = (18. * room / words_w(&self.look, &words, 18., window).max(1.)).clamp(15., 18.);
            row = row.child(line(own * (1. - home)).child(div().min_w_0().truncate().text_size(px(size)).line_height(px(24.)).child(self.look.styled(words, theme.foreground))));
        }
        if let Some(root) = self.vault_root().filter(|_| own * home > 0.004) {
            let place = self.hand.small_at.clone();
            row = row.child(
                line(own * home).child(
                    h_flex()
                        .id("hand-title-small")
                        .relative()
                        .h(px(tall))
                        .max_w_full()
                        .px(px(tall * 0.32))
                        .gap(px(tall * 0.16))
                        .rounded(px(if in_hand() { 22. } else { 8. }))
                        .when(home > 0.5, |d| {
                            d.cursor_pointer().lights("hand-title-small", theme.foreground.opacity(0.06)).children(press_light(22.)).on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()).on_click(cx.listener(|this, _, window, cx| {
                                swallow_click(window, cx);
                                this.toggle_vaults(window, cx);
                            }))
                        })
                        .child(canvas(move |b, _, _| place.set(b), |_, _, _, _| ()).absolute().inset_0())
                        .child(div().min_w_0().truncate().text_size(px(text)).font_weight(FontWeight::SEMIBOLD).text_color(theme.foreground).child(vault_name(root)))
                        .child(Icon::default().path("icons/chevron-down.svg").with_size(px(arrow)).flex_shrink_0().text_color(theme.muted_foreground)),
                ),
            );
        }
        let folders = [at.clone(), turn.as_ref().and_then(|(was, _)| was.clone())];
        for (ix, folder) in folders.iter().enumerate() {
            let Some(path) = folder.as_ref().filter(|p| ix == 0 || Some(*p) != at.as_ref()) else { continue };
            let assets = self.vault_root().is_some_and(|r| vault::assets(r) == *path);
            let show = part(folder) * if self.front_sizes().tabs { passed_head(y(folder)) } else { passed_title(y(folder), 12.) };
            if show > 0.004 {
                let name = if assets { t("Assets").to_string() } else { vault_name(path) };
                row = row.child(line(show).child(div().min_w_0().truncate().text_size(px(text)).font_weight(FontWeight::SEMIBOLD).text_color(theme.foreground).child(name)));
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

    /// Search, New Folder and New Note, over the page's foot, and nothing else: what
    /// reads and changes a note is on a note's own bar. An iPhone's are as
    /// wide as the screen, under the thumb. A wide page has them on a line of
    /// its own (`home_tools`), and once that has gone up an iPad's has New Folder and
    /// New Note here, at the right end of its column, over the shelf, where the
    /// hand that holds it has its thumb.
    pub(super) fn hand_foot(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !in_hand() {
            return None;
        }
        // The search's own bar has the glass this one stood on, in the same place.
        let on = self.vault.is_some() && !self.keys_out && !(self.compact && self.hand.sheet_open) && !(self.safari() && self.search_open) && (self.compact || self.tools_top() + tools().tall <= 0.);
        let moving = self.motion.amount("hand-foot", on, cx);
        let shown = moving.unwrap_or(if on { 1. } else { 0. });
        if shown <= 0. || self.vault.is_none() {
            return None;
        }
        let theme = cx.theme().clone();
        let glass = crate::glass::on();
        let col = self.front_col();
        let [search_at, new_at] = self.hand.foot_at.clone();
        if on {
            if self.compact {
                self.scrollers.fixed(search_at.clone());
            }
            self.scrollers.fixed(new_at.clone());
        }
        let ground = card_ground(&theme);
        let search = (self.compact && !(self.safari() && self.search_open)).then(|| {
            crate::glass::show("search-field", shown);
            let by = if glass { 0. } else { lit("hand-search") };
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
                .when(!glass, |d| d.child(crate::widgets::hover_layer("hand-search")).bg(mix(ground, ground.blend(theme.foreground.opacity(0.05)), by)).border_1().border_color(theme.foreground.opacity(0.16)))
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
        // What makes a thing, the same on the vault's page and on a folder's:
        // New Note at the end a thumb has nearest on an iPhone, and on an iPad
        // where its line over the page has it.
        let new = make_plate(FOOT, &theme).occlude().shadow(super::float_shadow(&theme)).child(canvas(move |b, _, _| new_at.set(b), |_, _, _, _| ()).absolute().inset_0()).children(self.makes(["hand-new-note", "hand-new-folder"], !self.compact, (MAKE, FOOT), 23., &theme, cx));
        let pair = h_flex().gap(px(10.)).opacity(shown).children(search).when(!(self.safari() && self.search_open), |d| d.child(new)).when(moving.is_some(), |d| d.child(crate::widgets::next_frame()));
        let at = div().absolute().left_0().right_0().bottom(px(self.hand_foot_in() + self.tray_under()));
        Some(
            if self.compact {
                // Where the bar of the system's field stands in from the sides.
                at.px(px(16.)).child(pair)
            } else {
                at.flex().justify_end().pr(px(col.page - col.left - col.wide)).child(pair)
            }
            .into_any_element(),
        )
    }

    /// Whether a wide page has the room for the search as a field: in a
    /// narrower one it is its icon.
    fn tools_field(&self) -> bool {
        self.front_col().wide >= 560.
    }

    /// How wide they are, for the title to end before them.
    fn tools_w(&self) -> f32 {
        let l = tools();
        (if self.tools_field() { l.search.0 } else { l.tall }) + 2. * l.half + TOOL_GAP
    }

    /// Where their line's top is in the page's view: on the greeting's line on
    /// the vault's own page, and on its name's on a folder's, going from one to
    /// the other as the pages turn.
    fn tools_top(&self) -> f32 {
        let sizes = self.front_sizes();
        let middle = |of: &Option<PathBuf>| {
            let scroll = self.home.scroll(of);
            f32::from(scroll.offset().y + self.scrollers.stretches.of(&scroll)) + if of.is_none() { self.home.row_y() + tools().tall / 2. } else { sizes.head_middle() }
        };
        let at = self.home.folder();
        let middle = match self.home.turn() {
            Some((was, t)) => middle(&at) * t + middle(&was) * (1. - t),
            None => middle(&at),
        };
        middle - tools().tall / 2.
    }

    /// How tall the assets' shelf under the page is, as the pages turn.
    fn tray_under(&self) -> f32 {
        if self.compact || self.library.count() == 0 {
            return 0.;
        }
        let part = |of: &Option<PathBuf>| of.is_none() as u8 as f32;
        let at = self.home.folder();
        tray(self.room.height.into()) * match self.home.turn() {
            Some((was, t)) => part(&at) * t + part(&was) * (1. - t),
            None => part(&at),
        }
    }

    /// Search, New Note and New Folder at the right end of the title's line,
    /// the same on each page of the vault: they go up with the page, and stand
    /// still as one page turns to another.
    fn home_tools(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.vault.as_ref()?;
        let theme = cx.theme().clone();
        let col = self.front_col();
        let (l, open) = (tools(), self.search_open);
        // Asked for from a page gone up, it stands at the page's top.
        let top = if open { self.tools_top().max(PINNED) } else { self.tools_top() };
        if top + l.tall <= 0. {
            return None;
        }
        let new = make_plate(l.tall, &theme).children(self.makes(["home-new-note", "home-new-folder"], true, (l.half, l.tall), l.icon + 1., &theme, cx));
        let past = col.page - col.left - col.wide;
        let pair = h_flex().absolute().top(px(top)).right(px(past)).gap(px(TOOL_GAP)).child(self.home_search(&theme, cx)).child(new);
        let list = open.then(|| {
            let (left, wide) = search_spot(col.left, col.wide, 2. * l.half + TOOL_GAP, self.tools_field().then_some(l.search.0), if in_hand() { 520. } else { 460. });
            let under = top + l.tall + 6.;
            // The page's own height is the window's less its title row.
            let most = (f32::from(self.room.height - super::titlebar_h() - super::FRAME) - under - 12.).clamp(80., 460.);
            div().absolute().top(px(under)).left(px(left)).w(px(wide)).children(self.search_list(most, window, cx))
        });
        // A press beside them on the page; `search_off` has the rest of the window.
        let off = open.then(|| self.search_beside("home-search-off", cx).inset_0());
        Some(div().absolute().inset_0().overflow_hidden().children(off).children(list).child(pair).into_any_element())
    }

    /// Whether the search is typed on the page showing, where its field stands.
    pub(super) fn search_here(&self) -> bool {
        self.hand_home() && !self.compact && self.vault.is_some()
    }

    /// What closes the search typed on the page at a press off it, laid under its
    /// field and its list, so the press goes on to nothing.
    fn search_beside(&self, id: &'static str, cx: &mut Context<Self>) -> Stateful<Div> {
        crate::widgets::press_off(div().id(id), cx.listener(|this, _, window, cx| this.close_search(window, cx))).absolute()
    }

    /// The same over all of the window round that page, whose field and list
    /// stand in it: the sidebar, the title row and Emaki's panel.
    pub(super) fn search_off(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        if !self.search_open || !self.search_here() {
            return Vec::new();
        }
        let ends = self.card_x + px(self.page_w);
        vec![
            self.search_beside("search-off-side", cx).left_0().top_0().bottom_0().w(self.card_x).into_any_element(),
            self.search_beside("search-off-top", cx).left(self.card_x).right_0().top_0().h(super::titlebar_h()).into_any_element(),
            self.search_beside("search-off-end", cx).left(ends).right_0().top(super::titlebar_h()).bottom_0().into_any_element(),
        ]
    }

    /// How far the search's field has come out of its icon, on a page too narrow
    /// to have the field at rest.
    fn search_out(&self, cx: &mut Context<Self>) -> f32 {
        let on = self.search_open && !self.tools_field();
        self.motion.amount("home-search-out", on, cx).unwrap_or(if on { 1. } else { 0. })
    }

    /// Search your notes: a field where it stands, written in with nothing
    /// moved. On a narrow page it is an icon, which widens over its row as it is
    /// pressed, the words there going (`Front::gives`), and is an icon again once
    /// the search is over.
    fn home_search(&self, theme: &gpui_component::Theme, cx: &mut Context<Self>) -> AnyElement {
        let (l, field, open) = (tools(), self.tools_field(), self.search_open);
        let out = if field { 1. } else { self.search_out(cx) };
        let between = |a: f32, b: f32| a + (b - a) * out;
        let wide = if field { l.search.0 } else { between(l.tall, self.front_col().wide - 2. * l.half - TOOL_GAP) };
        let ground = card_ground(theme);
        let by = if open { 0. } else { lit("home-search") };
        let (rim, words) = (theme.foreground.opacity(0.16), self.searching(cx));
        let focus = self.search_input.read(cx).focus_handle(cx);
        let icon = l.icon - 1.;
        let line = div().flex_1().min_w_0().overflow_hidden().text_size(px(l.text)).opacity(out);
        h_flex()
            .id("home-search")
            .relative()
            .w(px(wide))
            .h(px(l.tall))
            .flex_shrink_0()
            .overflow_hidden()
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .pl(px(between((l.tall - icon) / 2. - 1., l.search.1)))
            .pr(px(between(0., 10.)))
            .gap(px(8.))
            .rounded_full()
            .border_1()
            .border_color(if open { theme.primary } else { rim })
            .bg(mix(ground, ground.blend(theme.foreground.opacity(0.05)), by))
            .map(|d| if field || open { d.cursor_text() } else { d.cursor_pointer() })
            .child(crate::widgets::hover_layer("home-search"))
            .child(Icon::default().path("icons/search.svg").with_size(px(icon)).flex_shrink_0().text_color(theme.foreground.opacity(0.7)))
            .when(out > 0., |d| {
                d.child(if open {
                    line.track_focus(&focus).text_color(theme.foreground).child(Input::new(&self.search_input).in_place().on_secondary_click(Self::input_menu(&self.search_input, "edit", cx)))
                } else {
                    line.truncate().text_color(theme.muted_foreground).child(t("Search your notes"))
                })
            })
            .when(out > 0. && !words && !in_hand(), |d| d.child(kbd_hint("⌘K", theme).opacity(out)))
            .when(words, |d| {
                let d_px = l.tall - 12.;
                d.child(
                    div()
                        .id("home-search-clear")
                        .relative()
                        .size(px(d_px))
                        .mr(px(-5.))
                        .flex_shrink_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .cursor_pointer()
                        .lights("home-search-clear", theme.foreground.opacity(0.08))
                        .children(press_light(999.))
                        .child(Icon::default().path("icons/close.svg").with_size(px(l.icon - 3.)).text_color(theme.muted_foreground))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(|this, _, window, cx| {
                            swallow_click(window, cx);
                            this.clear_search(window, cx);
                        })),
                )
            })
            .when(!open, |d| d.children(press_light(999.)))
            .when(!field && !open, |d| d.managed_tooltip(|window, cx| tip(t("Search (⌘K)"), window, cx)))
            .when(open, |d| {
                d.key_context(super::SEARCH_CONTEXT)
                    .capture_key_down(cx.listener(|this, e: &KeyDownEvent, _, cx| {
                        let key = e.keystroke.key.as_str();
                        if !e.keystroke.modifiers.modified() && matches!(key, "up" | "down") {
                            cx.stop_propagation();
                            this.search_step(key == "down", cx);
                        }
                    }))
                    // The words first, and then the search.
                    .on_action(cx.listener(|this, _: &Escape, window, cx| {
                        cx.stop_propagation();
                        if this.searching(cx) { this.clear_search(window, cx) } else { this.close_search(window, cx) }
                    }))
            })
            .on_click(cx.listener(|this, _, window, cx| {
                swallow_click(window, cx);
                if !this.search_open {
                    this.open_search(window, cx);
                }
            }))
            .into_any_element()
    }

    /// What hangs from that field: the notes written last, and then those found.
    /// With none of either, nothing.
    fn search_list(&self, most: f32, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let rows = self.search_hits(window, cx);
        let none = rows.is_empty() && self.searching(cx) && self.search_results.is_some();
        if rows.is_empty() && !none {
            return None;
        }
        let theme = cx.theme().clone();
        self.scrollers.name_over(&self.search_scroll);
        const ROUND: f32 = 16.;
        let list = v_flex()
            .id("home-found")
            .relative()
            .occlude()
            .w_full()
            .rounded(px(ROUND))
            .bg(theme.popover)
            .border_1()
            .border_color(theme.border)
            .shadow(super::float_shadow(&theme))
            .on_click(|_, window, cx| swallow_click(window, cx))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(v_flex().id("home-found-rows").w_full().max_h(px(most)).p(px(6.)).overflow_y_scroll().track_scroll(&self.search_scroll).children(rows).when(none, |d| d.child(div().px(px(12.)).py(px(8.)).text_size(px(crate::widgets::hand(12.5))).text_color(theme.muted_foreground).child(t("No matches.")))))
            .child(edge_fade(&self.search_scroll, theme.popover, true, px(0.)))
            .child(edge_fade(&self.search_scroll, theme.popover, false, px(ROUND - 1.)))
            .child(div().absolute().top(px(ROUND * 0.6)).bottom(px(ROUND * 0.6)).left_0().right_0().vertical_scrollbar(&self.search_scroll));
        Some(crate::widgets::fade_in("home-found-in", list).into_any_element())
    }

    /// The two halves of what makes a thing, New Note before New Folder, or
    /// after it, each named with its keys under a pointer.
    fn makes(&self, ids: [&'static str; 2], note_first: bool, size: (f32, f32), icon: f32, theme: &gpui_component::Theme, cx: &mut Context<Self>) -> [Stateful<Div>; 2] {
        let note = make_half(ids[0], "icons/file-plus.svg", note_first, size, icon, theme).managed_tooltip(|window, cx| tip(t("New Note (⌘N)"), window, cx)).on_click(cx.listener(|this, _, window, cx| {
            swallow_click(window, cx);
            this.new_note(&NewNote, window, cx)
        }));
        let folder = make_half(ids[1], "icons/folder-plus.svg", !note_first, size, icon, theme).managed_tooltip(|window, cx| tip(t("New Folder (⌘⇧N)"), window, cx)).on_click(cx.listener(|this, _, window, cx| {
            swallow_click(window, cx);
            this.new_folder(&NewFolder, window, cx)
        }));
        if note_first { [note, folder] } else { [folder, note] }
    }

    // -- the list of the vaults ---------------------------------------------

    /// The title pressed: the list comes, or goes when it is there.
    pub(super) fn toggle_vaults(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.hand.sheet_open {
            return self.close_vaults(cx);
        }
        if !self.finish_rename(false, window, cx) {
            return;
        }
        self.menus.close(cx);
        self.hand.sheet_open = true;
        self.hand.sheet_pull = 0.;
        let from = self.hand.sheet.map_or(0., |g| g.now());
        self.hand.sheet = Some(Glide::going(from, 1., SLIDE));
        self.hand.sheet_on = None;
        self.unstand();
        super::library::forget_vaults();
        self.hand.places = self.places();
        // From the title, or from its name in the strip once that has it.
        let (title, small) = (self.hand.title_at.get(), self.hand.small_at.get());
        self.hand.sheet_from = if self.title_gone() > 0.5 && !self.compact { small } else { title };
        // From its top, or where that leaves the one showing out of sight, with
        // that a row past the middle at most.
        let (tall, at) = self.sheet_places();
        let room = self.sheet_most().0 - self.listing().head;
        let at = at.filter(|at| at + 2. * self.listing().vault > room).map_or(0., |at| at - room * 0.4);
        self.hand.sheet_scroll.set_offset(point(px(0.), px(-at.clamp(0., (tall - room).max(0.)))));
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

    /// The list's measures.
    fn listing(&self) -> &'static Listing {
        match (in_hand(), self.compact) {
            (true, true) => &SHEET,
            (true, false) => &CARD,
            _ => &POINTED,
        }
    }

    /// The containers to choose among: an iPhone's and an iPad's own and the
    /// folder chosen in Files, and on a Mac the ones chosen here before, each
    /// until it is closed (`UiState::containers`).
    fn places(&self) -> Vec<PathBuf> {
        let mut places = crate::sys::containers();
        if cfg!(not(target_os = "ios")) {
            places = crate::ui_state::UiState::load().containers.into_iter().filter(|p| p.is_dir()).collect();
        }
        if let Some(c) = self.container().filter(|c| !places.contains(c)) {
            places.push(c);
        }
        if cfg!(not(target_os = "ios")) {
            places.sort_by(|a, b| vault::natural_cmp(&crate::sys::short_path(a), &crate::sys::short_path(b)));
        }
        places
    }

    /// The containers there are, each with its vaults; and last, under no
    /// container, the vaults other people shared that stand in none of them.
    fn sheet_groups(&self) -> Vec<(Option<PathBuf>, Vec<PathBuf>)> {
        let mut groups: Vec<(Option<PathBuf>, Vec<PathBuf>)> = self.hand.places.iter().map(|c| (Some(c.clone()), vault_list(Some(c)).into_iter().chain(self.made_vault_in(c)).collect())).collect();
        let theirs: Vec<PathBuf> = guests().into_iter().filter(|g| !groups.iter().any(|(_, v)| v.contains(g))).collect();
        if !theirs.is_empty() {
            groups.push((None, theirs));
        }
        groups
    }

    /// How many rows the list ends with: the ways to another container.
    fn sheet_ends() -> usize {
        if cfg!(target_os = "ios") { 1 } else { 2 }
    }

    /// Where a vault's row stands in the list.
    fn sheet_row(&self, of: &Path) -> Option<f32> {
        let l = self.listing();
        let mut y = 0.;
        for (ix, (_, vaults)) in self.sheet_groups().iter().enumerate() {
            y += if ix > 0 { APART } else { 0. } + l.group;
            if let Some(i) = vaults.iter().position(|v| v == of) {
                return Some(y + i as f32 * l.vault);
            }
            y += vaults.len() as f32 * l.vault;
        }
        None
    }

    /// How tall all the list holds is, and where the vault showing stands.
    fn sheet_places(&self) -> (f32, Option<f32>) {
        let l = self.listing();
        let groups = self.sheet_groups();
        let rows = groups.iter().map(|(_, v)| l.group + v.len() as f32 * l.vault).sum::<f32>() + groups.len().saturating_sub(1) as f32 * APART;
        (rows + self.sheet_line() + Self::sheet_ends() as f32 * l.vault, self.vault_root().and_then(|v| self.sheet_row(v)))
    }

    fn sheet_line(&self) -> f32 {
        if in_hand() { LINE } else { 11. }
    }

    /// The most the list stands, and whether over what it drops from: under an
    /// iPhone's title row; on a wide page clear of the title, a second press of
    /// which puts it away, so in a low window it stands over it where there is
    /// more room.
    fn sheet_most(&self) -> (f32, bool) {
        if self.compact {
            return (f32::from(self.room.height + self.foot()) - f32::from(HAND_TITLE_H) - 16., false);
        }
        let from = self.hand.sheet_from;
        let over = f32::from(from.top() - self.safe.top) - 16.;
        let under = f32::from(self.room.height + self.safe.top - from.bottom()) - 16.;
        if under < 240. && over > under { (over, true) } else { (under.max(120.), false) }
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
    pub(super) fn go_to_vault(&mut self, root: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.close_vaults(cx);
        // One shared by someone else is in no container of this person's.
        let own = !guests().contains(&root) || self.hand.places.iter().any(|c| root.parent() == Some(c.as_path()));
        if let Some(dir) = root.parent().filter(|d| own && self.container().as_deref() != Some(*d)).map(Path::to_path_buf) {
            self.use_container(dir, window, cx);
        }
        self.home_to_vault(root, window, cx);
    }

    /// A vault begun in a container of the list, by the first free name, which is
    /// written over in its row; it is made and gone to once it is (`making.rs`).
    fn make_vault_in(&mut self, dir: &Path, window: &mut Window, cx: &mut Context<Self>) {
        if !self.finish_rename(false, window, cx) {
            return;
        }
        self.begin_vault(dir, NameAt::Sheet, window, cx);
    }

    pub(super) fn follow_counts(&mut self, old: &Path, new: &Path) {
        if let Some(n) = self.hand.counts.remove(old) {
            self.hand.counts.insert(new.to_path_buf(), n);
        }
    }

    /// The row being named in the list kept over the keyboard.
    pub(super) fn sheet_keep_name(&self) {
        let Some(path) = self.rename.as_ref().filter(|_| self.rename_at == NameAt::Sheet) else { return };
        let Some(y) = self.sheet_row(path) else { return };
        let scroll = &self.hand.sheet_scroll;
        let (view, at) = (f32::from(scroll.bounds().size.height), -f32::from(scroll.offset().y));
        let to = at.min(y).max(y + self.listing().vault + 12. - view);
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
            let head = e.position.y < sheet.top() + px(SHEET.head + 12.);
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
        // On a wide page a card of the menus' ground, as any list is.
        let ground = if !in_hand() { theme.popover } else if theme.mode.is_dark() { card_ground(&theme) } else { theme.background };
        let l = self.listing();
        if self.hand.sheet_open {
            self.scrollers.name_over(&self.hand.sheet_scroll);
        }
        let (tall, _) = self.sheet_places();
        let foot = if self.compact { f32::from(self.foot()) } else { 0. };
        // On the keyboard while a name is written.
        let under = if self.compact { foot.max(12.) } else { l.head };
        let head = l.head;
        let (most, above) = self.sheet_most();
        let height = (head + tall + under).min(most);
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
            .child(edge_fade(scroll, ground, false, px(if self.compact { 0. } else { l.round - 1. })))
            .when(!self.compact, |d| d.child(div().absolute().top(px(l.round - head)).bottom(px(l.round)).left_0().right_0().vertical_scrollbar(scroll)));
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
                    this.finish_rename(this.making.is_none(), window, cx);
                    return;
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
                .child(card.absolute().left_0().right_0().bottom(px(-foot - height * (1. - out))).rounded_t(px(l.round)).child(div().absolute().top(px(7.)).left_0().right_0().flex().justify_center().child(div().w(px(38.)).h(px(5.)).rounded_full().bg(theme.foreground.opacity(0.2)))))
        } else {
            let from = self.hand.sheet_from;
            let (body, shade) = crate::widgets::lift(out);
            // As wide as what it drops from where that is wider, and kept whole
            // in the window.
            let wide = f32::from(from.size.width).clamp(l.wide, l.wide * 1.3).min(f32::from(self.room.width) - 24.);
            let left = f32::from(from.left() - self.safe.left).min(f32::from(self.room.width) - wide - 12.);
            let top = if above { f32::from(from.top() - self.safe.top) - 4. - height } else { f32::from(from.bottom() - self.safe.top) + 4. };
            all.child(off).child(
                card.absolute()
                    .left(px(left))
                    .top(px(top))
                    .w(px(wide))
                    .rounded(px(l.round))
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
    /// under it, and the ways to another container at the end. On a Mac a
    /// container's row has its own menu, which shows it in Finder and closes
    /// it.
    fn sheet_rows(&self, theme: &gpui_component::Theme, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let l = self.listing();
        let (muted, ink) = (theme.muted_foreground, theme.foreground);
        let line = |h: f32| h_flex().relative().w_full().flex_shrink_0().h(px(h)).pl(px(l.side));
        // What stands before a name, in the middle of the marks' column.
        let sign = |icon: SharedString, size: f32, ink: Hsla| div().w(px(l.column)).mr(px(l.apart)).flex_shrink_0().flex().justify_center().child(Icon::default().path(icon).with_size(px(size)).text_color(ink));
        let tool = |id: SharedString, icon: &'static str, on: bool| {
            let round = if in_hand() { l.tool.0 / 2. } else { 6. };
            div()
                .id(ElementId::Name(id.clone()))
                .relative()
                .size(px(l.tool.0))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(round))
                .cursor_pointer()
                .lights_or(id, on, ink.opacity(0.07), ink.opacity(0.1))
                .children(press_light(round))
                .child(Icon::default().path(icon).with_size(px(l.tool.1)).text_color(muted))
        };
        let mut rows = Vec::new();
        for (ix, (dir, vaults)) in self.sheet_groups().into_iter().enumerate() {
            let Some(dir) = dir else {
                rows.push(
                    line(l.group)
                        .when(ix > 0, |d| d.mt(px(APART)))
                        .pr(px(l.side))
                        .child(sign("icons/users.svg".into(), l.icon, muted))
                        .child(div().flex_1().min_w_0().truncate().text_size(px(l.small)).font_weight(FontWeight::SEMIBOLD).text_color(muted).child(t("Shared with You")))
                        .into_any_element(),
                );
                self.vault_rows(vaults, &mut rows, theme, cx);
                continue;
            };
            let to = dir.clone();
            // An iPhone's by the name Files gives it; on a Mac a folder by its
            // own name, and pale after it where that is.
            let (name, place) = if cfg!(target_os = "ios") {
                (crate::sys::container_name(&dir), String::new())
            } else {
                let path = crate::sys::short_path(&dir);
                path.rsplit_once(std::path::MAIN_SEPARATOR).map(|(up, name)| (name.to_string(), up.to_string())).unwrap_or((path, String::new()))
            };
            let more = cfg!(not(target_os = "ios"));
            let (menu, held) = (dir.clone(), self.menus.open.as_ref().is_some_and(|m| m.what == "container") && self.pressed.as_ref() == Some(&dir));
            let anchor = self.hand.more_at.borrow_mut().entry(dir.clone()).or_default().clone();
            let place_of = anchor.clone();
            rows.push(
                line(l.group)
                    .when(ix > 0, |d| d.mt(px(APART)))
                    .pr(px(if in_hand() { 9. } else { l.side - 5. }))
                    .when(more, |d| {
                        let dir = dir.clone();
                        d.on_mouse_down(MouseButton::Right, cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                            swallow_click(window, cx);
                            this.show_container_menu(dir.clone(), ev.position, cx);
                        }))
                    })
                    .child(sign(container_icon(&dir), l.icon, muted))
                    .child(h_flex().flex_1().min_w_0().gap(px(7.)).text_color(muted).child(div().flex_shrink_0().max_w_full().truncate().text_size(px(l.small)).font_weight(FontWeight::SEMIBOLD).child(name)).when(!place.is_empty(), |d| d.child(div().min_w_0().truncate().text_size(px(l.small - 0.5)).text_color(muted.opacity(0.75)).child(place))))
                    .when(more, |d| {
                        d.child(
                            tool(format!("hand-container-{ix}").into(), "icons/ellipsis.svg", held).child(canvas(move |b, _, _| place_of.set(b), |_, _, _, _| ()).absolute().inset_0()).on_click(cx.listener(move |this, _, window, cx| {
                                swallow_click(window, cx);
                                let b = anchor.get();
                                this.show_container_menu(menu.clone(), point(b.left(), b.bottom() + px(4.)), cx);
                            })),
                        )
                    })
                    .child(tool(format!("hand-new-vault-{ix}").into(), "icons/plus.svg", false).managed_tooltip(|window, cx| tip(t("New Vault…"), window, cx)).on_click(cx.listener(move |this, _, window, cx| {
                        swallow_click(window, cx);
                        this.make_vault_in(&to, window, cx);
                    })))
                    .into_any_element(),
            );
            self.vault_rows(vaults, &mut rows, theme, cx);
        }
        let over = self.sheet_line();
        rows.push(div().flex_shrink_0().h(px(over)).px(px(l.side)).pt(px(((over - 1.) / 2.).floor())).child(div().h(px(1.)).bg(rule(theme))).into_any_element());
        let end = |id: &'static str, icon: &'static str, words: &str, icon_ink: Hsla| line(l.vault).id(id).pr(px(l.side)).cursor_pointer().lights(id, ink.opacity(0.05)).children(press_light(0.)).child(sign(icon.into(), l.icon + 1., icon_ink)).child(div().min_w_0().truncate().text_size(px(l.text)).text_color(ink).child(words.to_string()));
        rows.push(
            end("hand-choose", "icons/folder-open.svg", t("Choose Container…"), ink)
                .on_click(cx.listener(|this, _, window, cx| {
                    swallow_click(window, cx);
                    this.close_vaults(cx);
                    this.choose_container(window, cx);
                }))
                .into_any_element(),
        );
        if Self::sheet_ends() > 1 {
            rows.push(
                end("hand-obsidian", "icons/crystal.svg", t("From Obsidian…"), super::obsidian::amethyst(cx).ink)
                    .on_click(cx.listener(|this, _, window, cx| {
                        swallow_click(window, cx);
                        this.close_vaults(cx);
                        this.open_from_obsidian(cx);
                    }))
                    .into_any_element(),
            );
        }
        rows
    }

    /// The rows of some vaults in the list, under their container's or their own
    /// head.
    fn vault_rows(&self, vaults: Vec<PathBuf>, rows: &mut Vec<AnyElement>, theme: &gpui_component::Theme, cx: &mut Context<Self>) {
        let l = self.listing();
        let (muted, ink) = (theme.muted_foreground, theme.foreground);
        let shown = self.vault_root().map(Path::to_path_buf);
        let line = |h: f32| h_flex().relative().w_full().flex_shrink_0().h(px(h)).pl(px(l.side));
        for root in vaults {
            let on = shown.as_ref() == Some(&root);
            let name = vault_name(&root);
            let field = self.naming_at(&root, NameAt::Sheet, l.text, cx);
            let writing = field.is_some();
            let count = if on { self.vault.as_ref().map(|v| notes_in(&v.tree)) } else { self.hand.counts.get(&root).copied() };
            let held = self.menus.open.is_some() && self.pressed.as_ref() == Some(&root) || self.hand.sheet_on.as_ref() == Some(&root);
            let mark = vault_badge(&root, &name, l.mark, theme, cx).mr(px(l.apart));
            let (to, asked) = (root.clone(), root.clone());
            let light = format!("hand-vault-{}", root.display());
            rows.push(
                line(l.vault)
                    .id(ElementId::Name(light.clone().into()))
                    .pr(px(l.side))
                    .cursor_pointer()
                    .lights_or(light, held, ink.opacity(0.05), ink.opacity(0.07))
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
                    .child(crate::widgets::named(div().flex_1().min_w_0().text_size(px(l.text)).text_color(ink).when(on, |d| d.font_weight(FontWeight::SEMIBOLD)), name, field))
                    .child(div().flex_shrink_0().ml(px(l.apart - 2.)).text_size(px(l.small)).text_color(muted).child(count.map(|n| n.to_string()).unwrap_or_default()))
                    .child(div().w(px(l.tick.0)).ml(px(l.apart)).flex_shrink_0().flex().justify_center().when(on, |d| d.child(Icon::default().path("icons/check.svg").with_size(px(l.tick.1)).text_color(theme.link))))
                    .into_any_element(),
            );
        }
    }

    /// A container's menu, at its row in the list: what shows it, and what
    /// closes it. A second press of its button puts it away.
    fn show_container_menu(&mut self, dir: PathBuf, at: Point<Pixels>, cx: &mut Context<Self>) {
        if self.menus.open.as_ref().is_some_and(|m| m.what == "container") && self.pressed.as_ref() == Some(&dir) {
            self.menus.close(cx);
            return cx.notify();
        }
        self.pressed = Some(dir);
        self.menus.show("container", at, vec![Entry::choice("reveal", "icons/app-window.svg", t(crate::sys::REVEAL_LABEL)), Entry::choice("close", "icons/close.svg", t("Close Container"))]);
        cx.notify();
    }

    // -- a vault, a name and a menu -----------------------------------------

    /// With a vault in the container one is always shown: the one shown
    /// last of those there, else the first. Asked as each frame is built,
    /// so it holds however the last one went: deleted here or in Finder,
    /// another container chosen, or the vaults come from iCloud at last.
    pub(super) fn ensure_vault(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.vault.is_some() {
            return;
        }
        let vaults = vaults_here(self.container().as_deref());
        let Some(first) = vaults.first() else { return };
        let ui = crate::ui_state::UiState::load();
        let root = ui.recent_vaults.iter().find(|v| vaults.contains(v)).unwrap_or(first).clone();
        self.switch_vault(root, window, cx);
    }

    /// Another vault's own page from this one's: the vault is shown, its
    /// tabs as they were left, and its page in front of them.
    pub(super) fn home_to_vault(&mut self, root: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if self.vault_root() == Some(root.as_path()) {
            self.home.go_top();
            cx.notify();
            return;
        }
        self.switch_vault(root, window, cx);
        self.show_home(window, cx);
    }

    /// A field where a name stands, the same wherever a name is written
    /// (`widgets::name_field`, which `widgets::named` puts in its place):
    /// Esc lets it go by `cancel`; ↩ and leaving it are its own
    /// subscription. A press in it is its own.
    pub(super) fn field_in_place(&self, id: impl Into<ElementId>, input: &Entity<gpui_component::input::InputState>, size: f32, cancel: fn(&mut Self, &mut Window, &mut Context<Self>), cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let focus = input.read(cx).focus_handle(cx);
        crate::widgets::name_field(Input::new(input).on_secondary_click(Self::input_menu(input, "edit", cx)), size, theme.primary, &theme)
            .id(id.into())
            .key_context(SHEET_CONTEXT)
            .on_action(cx.listener(move |this, _: &Escape, window, cx| cancel(this, window, cx)))
            // Return ends with it, and does not go on to the list under it.
            .on_action(|_: &gpui_component::input::Enter, _, _| {})
            .track_focus(&focus)
            .child(self.names_at())
            .cursor_text()
            .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                this.press_taken = true;
                cx.stop_propagation();
            }))
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .on_click(|_, window, cx| swallow_click(window, cx))
            .into_any_element()
    }

    /// The menu of a note, a folder or a file on the vault's page, the one
    /// it has in the sidebar, its name written here when it is asked.
    pub(super) fn home_menu(&mut self, path: PathBuf, at: Point<Pixels>, _: &mut Window, cx: &mut Context<Self>) {
        self.menu_at = NameAt::Page;
        // A category of the assets is a folder of Onyx's own.
        if self.vault_root().is_some_and(|r| path.parent() == Some(vault::assets(r).as_path())) && !path.is_file() {
            return self.show_shelf_menu(path, at, cx);
        }
        if path.is_dir() || vault::is_note(&path) {
            self.show_entry_menu(path, at, cx);
        } else {
            self.show_asset_menu(path, at, false, cx);
        }
    }
}

/// Where a vault is, over its name: the container it is in, or that someone
/// else shared it.
pub(crate) fn kept_place(vault: Option<&Path>, container: Option<&Path>) -> Option<(SharedString, SharedString)> {
    if vault.is_some_and(|v| v.parent() != container && guests().iter().any(|g| g == v)) {
        return Some(("icons/users.svg".into(), t("Shared with You").into()));
    }
    container.map(|c| (container_icon(c), crate::sys::container_name(c).into()))
}

/// Where a container is kept, as an icon.
pub(crate) fn container_icon(dir: &Path) -> SharedString {
    if crate::sys::in_icloud(dir) {
        "icons/cloud.svg".into()
    } else if cfg!(target_os = "ios") && crate::sys::container_name(dir) == crate::sys::kept_in(dir).0 {
        crate::folder_look::glyph(if crate::sys::is_pad() { "tablet" } else { "smartphone" })
    } else {
        "icons/folder.svg".into()
    }
}

#[cfg(test)]
mod tests {
    use super::passed_title;

    #[test]
    fn the_title_goes_into_the_title_row_as_it_leaves_the_page() {
        assert_eq!((passed_title(0., 150.), passed_title(178., 150.), passed_title(198., 150.), passed_title(400., 150.)), (0., 0., 0.5, 1.));
    }

    /// The search's list has an edge in line with its field, holds it, and stays
    /// in the page, at every width.
    #[test]
    fn the_searchs_list_hangs_from_its_field() {
        for page in (440..1800).step_by(20).map(|p| p as f32) {
            let (left, wide) = (30., page - 60.);
            let end = left + wide - 92.;
            for field in [Some(210.), None] {
                let (at, w) = super::search_spot(left, wide, 92., field, 460.);
                let begins = field.map_or(left, |f| end - f);
                assert!(at >= 0. && at + w <= page, "{page} {field:?}: {at} {w}");
                assert!(at <= begins && at + w >= end, "{page} {field:?}: under all of the field");
                assert!(at + w == end || (at, w) == (left, wide), "in line with the field, or with the whole row");
            }
        }
    }
}
