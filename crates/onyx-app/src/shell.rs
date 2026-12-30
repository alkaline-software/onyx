//! The main window: one view (`Shell`) that draws the frame, the sidebar
//! on it, and the content as a card with rounded corners. The sidebar is
//! the vault's tree: its folders and notes, as the disk has them. The
//! card is the note open in the editor (`note.rs`) under a strip with
//! its name and how it is shown, or, with no vault open, the landing
//! page. It also holds what the settings window draws (`settings.rs`),
//! so a change shows in both windows at once.
//!
//! Everything on the disk goes through `onyx_core::vault`: a note is
//! written whole when it is left (another note opens, the vault closes,
//! the window closes, the app quits) and at ⌘S, never while it is being
//! typed, and the vault's folder is watched so the tree and an untouched
//! note follow what another app does there.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use cursors::{Cursor, Pointer as _};
use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_component::scroll::ScrollableElement as _;
use gpui_component::tooltip::ManagedTooltipExt as _;
use gpui_component::{h_flex, v_flex, ActiveTheme as _, Icon, Sizable as _};

use onyx_core::config::Config;
use onyx_core::you::{self, You};
use onyx_core::{update, vault};

use crate::ambient::Ambient;
use crate::note::{self, Aids, LinkAsk, Look, Note, Said as Heard, Set, WeakNote};
use crate::emaki::{EmakiEvent, EmakiPanel};
use crate::i18n::{t, tf};
use crate::menu::{Entry, Menus};
use crate::scroll::Scrollers;
use settings_panel::Said;
use crate::tabs::{Item as TabItem, Tabs};
use crate::ui_state::{Rect, UiState, VaultTabs};
use crate::widgets::{chosen, float_shadow, hand, hover_layer, key_text, lit, mix, page_in, small_pill, swallow_click, tip, Fig, Glide, Lights as _, Motion, Press, SLIDE};

actions!(onyx, [MoveToFolder, ExportPdf, PrintNote, GoHome, ToggleSidebar, OpenSettings, Escape, NewNote, NewFolder, NewVault, ChooseContainer, FromObsidian, ToggleSource, ToggleEmaki, ToggleSearch, FindInNote, ReplaceInNote, FindNext, FindPrev, NextTab, PrevTab, CloseTab, ReopenTab, ZoomIn, ZoomOut, ZoomReset, Tab1, Tab2, Tab3, Tab4, Tab5, Tab6, Tab7, Tab8, Tab9]);

/// The key context of the main window.
pub const KEY_CONTEXT: &str = "Shell";
/// The key context of a sheet over the window.
pub(crate) const SHEET_CONTEXT: &str = "Sheet";

/// Where a name is written, as Emaki writes a session's: where it was
/// asked for. A row of the tree or of the assets, a tab, the vault's
/// band or its switch; or the note's own title over its words, where a
/// compact window has neither row nor tab in sight.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum NameAt {
    #[default]
    Row,
    Tab,
    Band,
    Switch,
    Title,
    /// On the vault's page, a row of it or a folder's own heading, and its
    /// title (`contents`).
    Page,
    Vault,
    /// In the list of the vaults its title opens (`home`).
    Sheet,
    /// In the list that rises from the vaults' switch, on the vault's line.
    List,
}

pub(crate) mod library;
pub(crate) mod making;
mod moving;
pub(crate) mod places;
pub(crate) mod contents;
pub(crate) mod garden;
pub(crate) mod home;
mod editing;
mod intake;
pub(crate) mod links;
mod obsidian;
pub(crate) mod together;
pub(crate) mod tree;
mod swipe;
pub(crate) use tree::{Choice, TreeDrag};

/// The tree's keys, for the window's key map.
pub fn tree_keys(cx: &App) -> Vec<KeyBinding> {
    tree::key_bindings(cx)
}
pub(crate) use library::{Library, SideView};
/// How many of the notes written last a search with no words lists.
const SEARCH_RECENT: usize = 12;
/// The most notes the search lists.
const SEARCH_MOST: usize = 40;
/// The key context of the search over the window.
pub const SEARCH_CONTEXT: &str = "SearchPalette";
pub const TITLE_CONTEXT: &str = "NoteTitle";
/// A text field's menu in the settings window.
pub const SETTINGS_EDIT: &str = "settings-edit";

/// How many lines a note's name wraps to before it scrolls in its field.
pub(crate) const TITLE_ROWS: usize = 6;
/// How tall a scroller's edge fade stands, and with it the zone that
/// counts as out of sight: the editor's `SCROLL_MARGIN`, which keeps the
/// caret out of it. The two change together.
pub(crate) const FADE_H: Pixels = px(28.);
/// How far from the end of a scroll its edge's fade is whole.
const FADE_ROOM: f32 = 56.;
/// The window's ground shows this far around the card.
pub const FRAME: Pixels = px(4.);
/// The card's corner: the window's less the frame's band, so the two
/// curves run side by side. Off a Mac the window's corner is small.
pub const CARD_R: Pixels = px(if cfg!(any(target_os = "macos", target_os = "ios")) { 12. } else { 4. });
/// The card's top strip, where the traffic lights and the strip's buttons
/// stand on one line; a finger's on an iPhone and an iPad, as the other
/// measures of the strip are (`widgets::hand`).
pub fn titlebar_h() -> Pixels {
    px(crate::widgets::hand(48.))
}
/// The room the traffic lights take at the window's left.
const TRAFFIC_W: Pixels = px(85.);
fn strip_btn() -> Pixels {
    px(crate::widgets::hand(26.))
}
pub const SIDEBAR_W: Pixels = px(268.);
/// The sidebar is dragged between these, emaki's. The least still has
/// room for the window's buttons and the name beside them.
const SIDEBAR_MIN: Pixels = px(264.);
const SIDEBAR_MAX: Pixels = px(440.);
/// The most a double click on the edge asks for; a drag may go on to
/// `SIDEBAR_MAX`.
const SIDEBAR_FIT_MAX: Pixels = px(320.);
/// Dragged left of this, the sidebar folds away.
const SIDEBAR_FOLD_AT: Pixels = px(170.);
/// How wide the strip at the sidebar's edge that takes the drag is.
const SIDEBAR_GRIP: Pixels = px(8.);
/// The rail: the sidebar folded to a column at the window's left, with
/// the traffic lights stacked at its head on a Mac, then the sidebar's
/// and the search's buttons, then its entries, each a square on one
/// pitch, and the app's icon and the person's picture at its foot.
pub fn rail_w() -> Pixels {
    px(crate::widgets::hand(56.))
}
fn rail_entry() -> Pixels {
    px(crate::widgets::hand(36.))
}
fn rail_gap() -> Pixels {
    px(crate::widgets::hand(4.))
}
thread_local! {
    /// What the system lays over the main window's top left corner
    /// (`sys::window_corner`), said as each frame is built.
    static CORNER: Cell<Size<Pixels>> = const { Cell::new(Size { width: px(0.), height: px(0.) }) };
}
/// The first rail button's top: under the lights' column on a Mac, and under
/// the buttons of an iPad's window; elsewhere, with none to clear, on the
/// tabs' row, its middle level with theirs.
fn rail_top() -> Pixels {
    if cfg!(target_os = "macos") {
        px(crate::widgets::hand(92.))
    } else {
        (px(1.) + FRAME / 2. + titlebar_h() / 2. - rail_entry() / 2.).max(CORNER.get().height + px(4.))
    }
}
/// Where the notes card flies out from the rail.
fn fly_top() -> Pixels {
    px(crate::widgets::hand(52.))
}
/// How many lines of a note the search shows under it.
const SEARCH_LINES: usize = 3;
/// Where what shows is (`Shell::place_shown`): its icon, the folders it is
/// in, its name, and its path.
pub(crate) struct PlaceShown {
    pub icon: &'static str,
    pub parents: String,
    pub name: String,
    pub path: PathBuf,
}
/// How far the tabs' row keeps its squares from the card's sides: what
/// they keep from its top and foot, so the room round them is even.
fn strip_end() -> Pixels {
    px(crate::widgets::hand((48. - 4. - 28.) / 2.))
}
/// A script's presses and keys land this many milliseconds apart.
const GO_STEP: u64 = 400;
/// A button at an end of the tabs' row, as Emaki's panel buttons are.
fn toggle_w() -> Pixels {
    px(crate::widgets::hand(28.))
}
/// The least the source pane and the note beside it are drawn.
const SOURCE_LEAST: f32 = 320.;
const NOTE_LEAST: f32 = 420.;
/// The note's least with a pane at each side of it: narrower than beside
/// one, so a laptop's window has room for the three.
const NOTE_BETWEEN: f32 = 340.;
/// How far past the width a pane was put away at the card is widened
/// before it comes back, so a hand that wavers there does not bring it in
/// and out.
const PANE_SLACK: f32 = 40.;

/// What can stand beside the note: its source at the left, Emaki at the
/// right.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Pane {
    Source,
    Emaki,
}

impl Pane {
    fn least(self) -> f32 {
        match self {
            Pane::Source => SOURCE_LEAST,
            Pane::Emaki => crate::emaki::EMAKI_LEAST,
        }
    }
}

/// Of the panes asked for, the one that gives its room up in a card this
/// wide: the last of the rank, where the two do not fit beside the note.
/// One alone always has its room.
fn pane_unfit(rank: [Pane; 2], wanted: impl Fn(Pane) -> bool, card_w: f32) -> Option<Pane> {
    let both = Pane::Source.least() + NOTE_BETWEEN + Pane::Emaki.least();
    (wanted(Pane::Source) && wanted(Pane::Emaki) && card_w < both).then_some(rank[1])
}

/// Whether a pane put away for the card's width fits again, with room to
/// spare.
fn pane_back(pane: Pane, wanted: impl Fn(Pane) -> bool, card_w: f32) -> bool {
    let other = if pane == Pane::Source { Pane::Emaki } else { Pane::Source };
    !wanted(other) || Pane::Source.least() + NOTE_BETWEEN + Pane::Emaki.least() + PANE_SLACK <= card_w
}

/// Between each end of the tabs' row and the row.
fn strip_end_gap() -> Pixels {
    px(crate::widgets::hand(6.))
}

/// The ends of the tabs' row.
/// A line under the strip: its words, when it came, the file it names
/// when it says something is done, and whether it is news rather than
/// something gone wrong.
#[derive(Clone)]
struct Notice {
    words: String,
    at: Instant,
    done: Option<PathBuf>,
    /// An icon before the words: the line is quiet, not in the danger's ink.
    icon: Option<&'static str>,
    /// Assets it is of: a press shows them in their card.
    seen: Vec<PathBuf>,
    /// What it asks, with its answers beside it.
    ask: Option<Ask>,
    /// Said while the window was behind another: its time starts as the
    /// window comes in front.
    wait: bool,
}

/// What a notice asks.
#[derive(Clone, PartialEq, Eq)]
enum Ask {
    /// Whether this vault's loose files go to its assets: it stays until
    /// answered (`intake`).
    Loose(PathBuf),
    /// Whether the links to what was renamed elsewhere are updated (`links`).
    Links,
    /// What was just done to the files, to be taken back: its moves, while it is
    /// the last thing done (`tree.rs`, `offer_undo`).
    Undo(Vec<(PathBuf, PathBuf)>),
}

/// A note that could not be written, and what was about to go with it.
struct Unwritten {
    path: PathBuf,
    why: String,
    then: Leaving,
}

/// What a note's words would go with.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Leaving {
    Tab,
    Window,
    App,
}

impl Notice {
    /// How long it stands: none for one that waits to be answered.
    fn stands(&self) -> Option<Duration> {
        match &self.ask {
            Some(Ask::Loose(_)) => None,
            Some(Ask::Links) => Some(links::ASKED_FOR),
            Some(Ask::Undo(_)) | None => Some(NOTICE_FOR),
        }
    }

    fn bad(words: String) -> Self {
        Notice { words: crate::sys::why(words), at: Instant::now(), done: None, icon: None, seen: Vec::new(), ask: None, wait: false }
    }

    fn quiet(words: String, icon: &'static str) -> Self {
        Notice { icon: Some(icon), ..Notice::bad(words) }
    }
}

/// The sheet's width alone on the page is halfway from `READ_W`, a
/// comfortable line of reading, to the page's edges, as far as
/// `SHEET_MOST`, past which a big monitor would stretch it. That is its
/// most with a pane beside it too: it gives way where the pane leaves it
/// less, and a pane coming or dragged narrow never widens it.
const READ_W: f32 = 700.;
const SHEET_MOST: f32 = 960.;
/// The tinted page shows this much round the sheet, and the words stand
/// `SHEET_GUTTER` in from its edge at every width.
const SHEET_MARGIN: Pixels = px(16.);
/// The room over the source's first line.
const SOURCE_HEAD: f32 = 8.;
/// A sheet's scrollbar keeps this far from the sheet's top and foot, off
/// its round corners.
const BAR_INSET: f32 = 4.;
/// The gap between the note's sheet and a pane beside it, the source's or
/// the terminal's: half the page's margin, so the three read as one row.
const PANE_GAP: f32 = 8.;
const SHEET_GUTTER: f32 = 32.;
/// The sheets' corners, the note's, the source's and Emaki's.
const SHEET_R: f32 = 10.;
/// The least the window is dragged to.
pub const MIN_W: Pixels = px(720.);
/// A burst of the vault's changes, read as one: those that come this long
/// after the first are read with it.
const WATCH_GATHER: Duration = Duration::from_millis(300);

/// The vault shown: its folder, its tree as last read, the folders open
/// in it (the rest are shut), and the watcher that says when to read it
/// again.
struct Vault {
    root: PathBuf,
    tree: vault::Entry,
    unfolded: HashSet<PathBuf>,
    _watcher: Option<vault::Watcher>,
    /// The folder held open, which knows where it is when it is renamed
    /// elsewhere (`together::vault_moved`).
    held: Option<std::fs::File>,
}

/// An open note, a tab: its file, its own editor (the text, the caret,
/// the scroll and the history stay with the tab while another shows),
/// whether the editor has what the disk has not, and the text as last
/// written or read, which a change on the disk is weighed against.
struct Tab {
    path: PathBuf,
    /// The file as it is open, a note or one of the vault's assets.
    note: Note,
    /// The file's name, in the field over the words: the tab's own, like
    /// its note, so a name half typed stays with it.
    title: Entity<TextareaState>,
    /// The name in that field the file cannot have: it stays there, in the
    /// danger's ink, until it is written over or let go.
    refused: Option<String>,
    /// In the row from the launch before, and not read yet (`keep_tab`).
    waits: bool,
    /// Made just now, and written in though notes only read, until it is left
    /// (`Shell::reading`).
    fresh: bool,
    _sub: Subscription,
    _title_sub: Subscription,
}

impl Tab {
    fn new(path: PathBuf, note: Note, (title, title_sub): (Entity<TextareaState>, Subscription), sub: Subscription) -> Self {
        Tab { path, note, title, refused: None, waits: false, fresh: false, _sub: sub, _title_sub: title_sub }
    }
}

pub struct Shell {
    pub(crate) cfg: Config,
    pub(crate) motion: Motion,
    pub(crate) scrollers: Rc<Scrollers>,
    pub(crate) menus: Menus,
    focus: FocusHandle,
    ambient: Entity<Ambient>,
    sidebar_open: bool,
    /// The sidebar's coming or going, once it has come or gone.
    side_anim: Option<Glide>,
    /// How wide the sidebar is, the person's own and kept, and while a
    /// double click on its edge moves it, its width on the way.
    sidebar_w: Pixels,
    side_w_anim: Option<Glide>,
    /// The sidebar's edge is held.
    side_drag: bool,
    /// What the system keeps of the window at this frame: the status bar
    /// and the home indicator on an iPhone and an iPad, the keyboard while
    /// it is out. Nothing elsewhere. `room` is the window less these, and
    /// everything is laid out in it.
    pub(crate) safe: Edges<Pixels>,
    room: Size<Pixels>,
    /// A window too narrow for the sidebar beside the note (`MIN_W`: an
    /// iPhone, an iPad's narrow window): the two are pages of the whole
    /// window, and the sidebar's coming and going slides one over to the
    /// other, with no rail.
    compact: bool,
    /// Whether the keyboard is out, which takes the window's foot.
    keys_out: bool,
    /// The swipe from the screen's edge that brings the sidebar back in a
    /// compact window: how far it has come, while a finger holds it.
    side_pull: Option<f32>,
    /// A finger drawing the drawer shut (`drawer_swipe`): when it last
    /// moved, and how fast, in points a second.
    side_swipe: Option<(Instant, f32)>,
    /// Counts the fingers put down and the things that end a press (a
    /// scroll begun, a finger lifted), so the light under a finger held
    /// comes only for the press it was asked for (`finger_down`).
    /// Whether the bar over the keyboard shows (`render_keys_bar`), said
    /// as each frame is built, and where it and the card over it stand for
    /// the scroll router.
    keys_bar: bool,
    keys_at: Rc<std::cell::Cell<Bounds<Pixels>>>,
    /// Whether notes are read and not written (`toggle_reading`): in a
    /// compact window on an iPhone and an iPad, where a touch in a note's
    /// words brings the keyboard out and the page is mostly scrolled and
    /// read. Every note, in every launch, until the person turns it off; a
    /// wide window of an iPad's writes meanwhile, with the switch as it was, and
    /// a note just made is written in until it is left (`Tab::fresh`).
    reading: bool,
    /// What the notes were last told of it (`reads`).
    reads_told: bool,
    /// The press that turned it, for its button's line on the strip.
    finger: u32,
    /// A fling is being ended by a touch of the window's own making
    /// (`end_fling`), which is no finger.
    fling_ending: bool,
    /// A finger's pan under way, for what it was once it ends (`finger_pan`).
    pan: Option<FingerPan>,
    /// Whether the note's words had the keyboard when the page last stood
    /// with nothing over it (`focus_editor_or_shell`).
    note_keys: bool,
    /// Where the edge swipe under way began, and the furthest it has got.
    side_pull_from: (Point<Pixels>, f32),
    /// Where a compact window's sidebar button was last drawn.
    strip_at: Rc<std::cell::Cell<Bounds<Pixels>>>,
    /// Where a compact window's close button was drawn, at the title
    /// row's right end, a fixed place for the scroll router.
    close_at: Rc<std::cell::Cell<Bounds<Pixels>>>,
    /// Whether a finger rests on the window now: what is under it is lit
    /// (`widgets::press_light`).
    finger_rests: bool,
    /// A finger is down, from its landing (`finger_down`).
    finger_on: bool,
    /// The note pressed whose words are not on this device yet
    /// (`await_note`): it opens when they come, unless another was asked
    /// for meanwhile.
    fetching: Option<PathBuf>,
    side_scroll: ScrollHandle,
    /// Which page of the vault shows, its own or a folder's (`contents.rs`).
    home: Rc<contents::Page>,
    vault: Option<Vault>,
    /// The open notes, in the row's order: a folder's together.
    tabs: Vec<Tab>,
    /// The notes open in the vaults not showing, each as it was left, its
    /// caret, scroll and history with it (`park_tabs`). What the next
    /// launch knows of them is their paths (`UiState::vaults`).
    parked: Vec<Tab>,
    /// Tabs are being brought back with their vault, not asked for.
    restoring: bool,
    /// The tab showing, and the one that showed before the vault's page
    /// took its place, for ⌘W on the page.
    shown: Option<PathBuf>,
    last_shown: Option<PathBuf>,
    /// The tabs closed, the last closed last, for ⌘⇧T, in any vault.
    closed_tabs: Vec<PathBuf>,
    /// The note each asset showing in a tab was opened from, which shows
    /// again when the asset closes, even where one file is open at a time.
    opened_from: HashMap<PathBuf, PathBuf>,
    /// The row's drawing and motion.
    pub(crate) tabs_row: Tabs,
    /// A press on the strip that a tab or a button took first, so the
    /// window is not moved by it; and the press that is the window's.
    pub(crate) press_taken: bool,
    /// A folder's icon and color being chosen (`folder_look.rs`).
    folder_look: Option<(Entity<crate::folder_look::Picker>, Subscription)>,
    win_move: bool,
    /// What every editor is set in, and how every note is shown.
    pub(crate) look: Look,
    /// When a script's last press has landed, for its picture.
    go_ends: u64,
    /// Which Share this is (`export_touch.rs`), so one asked for since has
    /// its turn and a line about one that is done is never said.
    #[cfg(target_os = "ios")]
    pub(crate) sharing: u32,
    /// The note's source in a pane at the page's left, for
    /// every note, kept: whether it shows; its coming or going; its share of
    /// the card; and whether its edge is held.
    source_on: bool,
    source_anim: Option<Glide>,
    /// The share of the card its edge was dragged to; none, and it is as
    /// wide as the note leaves it (`note_fills`).
    source_share: Option<f32>,
    source_drag: bool,
    /// Emaki's panel at the page's right (`emaki.rs`), made the first time
    /// it is asked for: whether it shows, not kept past a launch; its
    /// coming or going as the source's; its width, kept; and whether its
    /// edge is held.
    emaki: Option<Entity<EmakiPanel>>,
    emaki_on: bool,
    emaki_anim: Option<Glide>,
    /// The width its edge was dragged to; none, as the source's.
    emaki_w: Option<f32>,
    emaki_drag: bool,
    _emaki_sub: Option<Subscription>,
    /// The panes as they were last asked for, the last first, and the one
    /// put away because the card was too narrow for both (`fit_panes`).
    pane_rank: [Pane; 2],
    pane_away: Option<Pane>,
    /// The card's place and width, and the note's page beside the source,
    /// figured as each frame is built, so the sheet is never a frame
    /// behind a window being resized.
    card_x: Pixels,
    card_w: f32,
    page_w: f32,
    /// The page's room at the sheet's left and right at this draw: the
    /// margin, or the gap to a pane beside it, eased as the pane slides.
    page_pad: (f32, f32),
    /// Where the sheets' tops stand at this draw, from the page's.
    sheet_top: f32,
    /// The note's page, the sheet and the room beside it, as last laid
    /// out: a wheel anywhere on it is the note's.
    note_room: Rc<std::cell::Cell<Bounds<Pixels>>>,
    /// What scrolls in its notes.
    note_scrollers: Rc<note::Scrollers>,
    /// Where its source's sheet was last laid out, for the wheel.
    source_at: Rc<std::cell::Cell<Bounds<Pixels>>>,
    /// The color the window's own ground was last set to, so it is set
    /// once and not at every frame.
    ground: Cell<Option<Hsla>>,
    /// The drawing over the vault page's greeting, as it answers the pointer.
    home_fig: Rc<RefCell<Fig>>,
    /// The drawing's in a sidebar with nothing in it.
    side_fig: Rc<RefCell<Fig>>,
    /// Whom the vault's page greets: the account's first name.
    user_name: String,
    /// The notes card flown out from the rail: how far out it is, and
    /// whether it is asked for.
    rail_fly: Option<(Glide, bool)>,
    /// Where the rail's Notes and Assets were last drawn: with a card out,
    /// the layer that takes every press off it hears theirs.
    rail_tabs: Rc<Cell<[Bounds<Pixels>; 2]>>,
    /// The search over the vault: its field, what it found, and the
    /// search under way, which the next keystroke drops.
    search_open: bool,
    /// The note found that ↑ and ↓ are on, which ↩ opens.
    search_at: usize,
    search_input: Entity<InputState>,
    search_scroll: ScrollHandle,
    search_results: Option<onyx_core::search::Results>,
    /// The person as the studio's apps keep them (`read_you`).
    pub(crate) you: You,
    /// Their picture's files, each with the size it is made for, found
    /// once: two looks at the disk a draw, else.
    faces: Vec<(u32, PathBuf)>,
    search_task: Option<Task<()>>,
    /// A phone's find is out (`render_safari_bar`), and its words. Everywhere
    /// else the find is the pane's own card.
    find_open: bool,
    /// The system's fields of a phone's search and find (`glass::field`):
    /// the words put in each and the keyboard given or taken, each with
    /// the number it was asked at.
    search_set: (u64, SharedString),
    search_focus: (u64, bool),
    find_set: (u64, SharedString),
    find_focus: (u64, bool),
    field_asks: u64,
    find_input: Entity<InputState>,
    /// The name's field in the settings, made with their window.
    pub(crate) name_input: Option<Entity<InputState>>,
    /// The settings window's own router, and what it says at its top of a
    /// choice that could not be written.
    pub(crate) settings_scrollers: Rc<Scrollers>,
    pub(crate) settings_said: Option<SharedString>,
    pub(crate) settings_said_at: Cell<Said>,
    /// The row a right click was on.
    pressed: Option<PathBuf>,
    /// The tree's rows chosen, cut and dragged over (`shell/tree.rs`), its
    /// keyboard, and which lit rows join the row above and below.
    choice: Choice,
    tree_focus: FocusHandle,
    /// Since when the row of what shows is being brought in sight (`sight_again`).
    sight: Option<Instant>,
    lit_joins: RefCell<std::collections::HashMap<PathBuf, (bool, bool)>>,
    /// The rows chosen, as one list every chosen row's drag shares, made
    /// as the tree is drawn (`TreeDrag`).
    drag_marked: RefCell<Option<Rc<[PathBuf]>>>,
    /// The sidebar card's view, the vault's assets as it lists them, and
    /// an asset shown over the page.
    side_view: SideView,
    /// Where between the two it stands, 0 at Notes and 1 at Assets, and when
    /// it was last turned.
    side_at: Glide,
    side_moved: Option<Instant>,
    /// Where the vaults' list rises from: the button, as it was last drawn.
    vaults_at: Rc<std::cell::Cell<Bounds<Pixels>>>,
    /// Where a compact window's foot bar was last drawn, for More's menu to rise from.
    foot_at: Rc<std::cell::Cell<Bounds<Pixels>>>,
    /// The folder's row the pointer is on, which shows its New Note and New Folder.
    hover_row: Option<PathBuf>,
    library: Library,
    together: together::Together,
    /// The field a text field's menu was opened on, for what is chosen.
    pub(crate) menu_focus: Option<FocusHandle>,
    /// A file a bar renamed in place, renamed at the next draw, where
    /// the window is to hand (`Shell::rename_entry`).
    pending_rename: Option<(PathBuf, String)>,
    /// A file a note's link leads to, opened at the next draw.
    pending_open: Option<PathBuf>,
    /// One of `file_choices`, picked in a menu of the note's.
    pending_choice: Option<(&'static str, PathBuf)>,
    /// Entries renamed in the file browser, for everything here that knows
    /// them by their path to follow at the next frame (`moved_elsewhere`).
    pending_moves: Vec<(PathBuf, PathBuf)>,
    /// The tabs let go of as their files left the vault, whether each was
    /// the one showing, and its place in the row: open again there when
    /// ⌘Z brings the file back.
    gone_tabs: Vec<(PathBuf, bool, usize)>,
    /// The words the person has settled with the check.
    /// A rename under way: the entry, and the field for its name.
    rename: Option<PathBuf>,
    /// What is being made, its name still being written (`making.rs`), and
    /// whether a press in its words has asked for it.
    making: Option<making::Making>,
    /// The rows of the lists a finger swipes to the left, the finger that has one,
    /// and how far one has gone that landed on a page still gliding, whose way is
    /// not known until it goes (`turn_known`).
    swiped: Rc<swipe::Swiped>,
    row_hand: Option<swipe::Hand>,
    landed: Option<Point<Pixels>>,
    /// Where the field of a name being written stood in the frame drawn last.
    name_at: Rc<Cell<Bounds<Pixels>>>,
    made_pressed: bool,
    rename_input: Entity<InputState>,
    /// The name written in the vaults' list could not be used.
    rename_refused: bool,
    /// Where the rename under way is written, and where the last menu
    /// that can ask one was opened.
    rename_at: NameAt,
    pub(crate) menu_at: NameAt,
    /// Where the list of the vaults was last opened from (`show_vaults_at`).
    vaults_from: Option<(Point<Pixels>, Option<Pixels>, bool)>,
    /// What the vault's page keeps between frames (`home.rs`).
    hand: home::Home,
    /// A vault's Delete asked, while its sheet waits for the answer, and
    /// where the keyboard is meanwhile, so Esc reaches the sheet.
    delete_ask: Option<PathBuf>,
    /// A note its last write failed for, asked about before what holds it
    /// goes.
    unwritten: Option<Unwritten>,
    delete_focus: FocusHandle,
    /// Move to Folder…, while its list is up (`moving.rs`).
    moving: Option<moving::Moving>,
    /// From Obsidian…'s window while it is open.
    obsidian: Option<obsidian::FromObsidian>,
    /// How wide Notes' and Assets' words are on the sidebar's tabs, in
    /// their open weight and the window's language, figured as each frame
    /// is built (`Render::render`), so the tabs and the line under the one
    /// open are placed from this frame's words.
    pub(crate) side_tab_w: std::cell::Cell<(f32, f32)>,
    /// The link sheet while it is up: the editor that asked, and what.
    link_sheet: Option<(WeakNote, LinkAsk)>,
    /// A link asked for, its sheet shown at the next frame.
    link_asked: Option<(WeakNote, LinkAsk)>,
    link_words: Entity<InputState>,
    link_href: Entity<InputState>,
    /// Something to say under the strip, and when it was said.
    /// A line under the strip, gone after a few seconds, and the last one,
    /// kept while it goes.
    notice: Option<Notice>,
    last_notice: Option<Notice>,
    /// A question a notice took the place of, back after it.
    asking: Option<Notice>,
    /// Whether the window is in front of the others.
    in_front: bool,
    /// Files on their way to where they belong (`intake.rs`).
    pub(crate) intake: intake::Intake,
    elsewhere: links::Elsewhere,
    /// When the window's bounds were last written.
    bounds_saved: Option<Instant>,
    pub(crate) settings: Option<AnyWindowHandle>,
    /// The settings as a sheet of this window, where there is no second
    /// window (an iPhone, an iPad), and where the keyboard is while it is up.
    pub(crate) settings_in: bool,
    pub(crate) settings_own: FocusHandle,
    pub(crate) settings_section: &'static str,
    /// Settings, General: the shortcut being recorded, what the row says
    /// of the last keys pressed, and whether Onyx opens at login, read from
    /// the system as the section shows.
    pub(crate) recording: bool,
    pub(crate) record_said: Option<SharedString>,
    /// Why the system would not put Onyx in Login Items, at the last try:
    /// a mark before the switch, the reason in its tooltip, and where it
    /// is in the time it stands (`settings_panel::passing`).
    pub(crate) login_said: Option<SharedString>,
    pub(crate) login_said_at: Cell<Said>,
    pub(crate) at_login: bool,
    /// The list of the system's faces a Custom tile opens (Settings,
    /// Fonts): its search field, made with the settings window; which
    /// tile it is open for and the row ↑ and ↓ are on; the families once
    /// read, and whether they are being read; each Custom tile's place,
    /// for the list to hang from; the list's scroll and its box.
    pub(crate) font_query: Option<Entity<InputState>>,
    pub(crate) font_list: Option<(crate::fonts::Slot, usize)>,
    pub(crate) font_families: Option<Rc<crate::fonts::Families>>,
    pub(crate) font_families_reading: bool,
    /// The font list's rows for the last tile and search asked, kept: they
    /// were matched against every family of the system at every draw
    /// while the list is open.
    pub(crate) font_rows: RefCell<Option<(crate::fonts::Slot, String, usize, Rc<Vec<String>>)>>,
    pub(crate) font_tiles: Rc<RefCell<HashMap<crate::fonts::Slot, Bounds<Pixels>>>>,
    /// The faces being fetched, each with its bytes so far, and those
    /// whose last fetch failed (`settings::fetch_face`).
    pub(crate) font_fetching: HashMap<&'static str, std::sync::Arc<std::sync::atomic::AtomicU64>>,
    pub(crate) font_failed: HashSet<&'static str>,
    pub(crate) font_scroll: ScrollHandle,
    pub(crate) font_list_box: Rc<Cell<Bounds<Pixels>>>,
    /// Where each control that drops a menu was last drawn (`widgets::anchor`).
    pub(crate) anchors: crate::widgets::Anchors,
    /// The settings window's own focus, given back when its list closes.
    pub(crate) settings_focus: Option<FocusHandle>,
    pub(crate) settings_scroll: ScrollHandle,
    /// When the language was last changed: the settings fade into it.
    pub(crate) lang_at: Option<Instant>,
    pub(crate) update: UpdateRow,
}

/// What the Updates row says and does: the button's words, in its fixed
/// width, and a note beside the row's name, in room the row has in every
/// state, that stands a while and goes (`settings_panel::line_noted`).
#[derive(Default)]
pub(crate) struct UpdateRow {
    pub checking: bool,
    pub found: Option<String>,
    /// While an update is fetched and put in place.
    pub installing: Option<Installing>,
    /// How the last check the person asked for, or the last install,
    /// ended, until the next.
    pub outcome: Option<Outcome>,
    /// When it was last asked for in this run.
    pub asked: Option<Instant>,
    /// Where the note beside "Updates" is in the time it stands
    /// (`settings_panel::passing`); `New` again at each change.
    pub said: Cell<Said>,
}

impl UpdateRow {
    /// What the note says changed: it stands its time again from when it
    /// is drawn.
    fn changed(&self) {
        self.said.set(Said::New);
    }
}

/// How far an install is: the download, from 0 to 100 when its size is
/// known, then the new version put in place.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Installing {
    Downloading(Option<u32>),
    Placing,
}

/// How long a notice stands over the page before it goes: eight seconds,
/// as Emaki's (`NOTICE_SECS`). Six on an iPhone and an iPad, whose
/// version in review is left as it is.
pub(crate) const NOTICE_FOR: Duration = Duration::from_secs(if cfg!(target_os = "ios") { 6 } else { 8 });

/// How a check or an install ended, said beside the row's name: a
/// failure's reason in its tooltip.
#[derive(Clone)]
pub(crate) enum Outcome {
    UpToDate,
    CheckFailed(String),
    InstallFailed(String),
}

/// How much of a compact window its sidebar takes: the rest is the
/// note's page, darkened, a press on which puts the sidebar away.
const DRAWER: f32 = 0.84;
/// How dark the note's page is beside the sidebar's drawer.
const DRAWER_DIM: f32 = 0.38;
/// The bar at a compact window's foot: its height, and the room under
/// and over it.
/// How long a finger rests before what is under it lights (`finger_down`).
const FINGER_LIGHT: Duration = Duration::from_millis(90);
/// How long after that the light stays with no word of the finger (`finger_down`).
const FINGER_HELD: Duration = Duration::from_millis(520);
const FOOT_BAR_H: f32 = 52.;
/// The bar over the keyboard (`render_keys_bar`): its height, a tool's
/// width, and its room from the window's sides and the keyboard's top.
const KEYS_BAR_H: f32 = 44.;
const KEYS_TOOL_W: f32 = 40.;
const KEYS_BAR_GAP: f32 = 8.;
/// A phone's bar of search and find (`render_safari_bar`): its height,
/// and the room around it.
const SAFARI_H: f32 = 48.;
const SAFARI_GAP: f32 = 12.;
const FOOT_BAR_GAP: f32 = 10.;
/// A compact window's title row: taller than the Mac's, for a finger.
const HAND_TITLE_H: Pixels = px(54.);
/// How far a finger may roll on a button and still have pressed it.
const ROLL: f32 = 24.;
/// How far a touch that lands during a fling may go and still be a tap:
/// what gpui's backend gives a tap that lands on still ground.
const TAP_REACH: f32 = 10.;

/// A finger's pan as the window follows it (`Shell::finger_pan`).
struct FingerPan {
    /// Where it began, and how far it has gone.
    from: Point<Pixels>,
    gone: Point<Pixels>,
    /// It began over nothing that scrolls.
    free: bool,
    /// It landed during a fling, outside the scroller that was flinging.
    beside: bool,
}

/// Every row of the tree is this tall for a pointer (`tree_row_h`).
pub(crate) const TREE_ROW_H: f32 = 30.;

/// How tall every row of the sidebar's tree is: `TREE_ROW_H`, and 40 in
/// a compact window, where a finger presses it. Asked wherever a row's
/// place is figured, so the sums agree with what is drawn.
pub(crate) fn tree_row_h() -> f32 {
    if crate::widgets::in_hand() { 40. } else { TREE_ROW_H }
}
/// The tree's measures across, a row's padding and columns: on a Mac
/// Emaki's columns (`library::SIDE_LEAD`): the list `SIDE_INSET` in from
/// the card, a plate padded so its chevron's column is the sidebar's
/// first and its tools the last two, a level 16 deeper; an iPhone's and
/// an iPad's a finger's.
pub(crate) struct TreeCols {
    /// The list's room at either side, within the card.
    pub inset: f32,
    /// A plate's room before its chevron's column, and after its end.
    pub lead: f32,
    pub trail: f32,
    /// The chevron's column, and how much deeper a level stands.
    pub col: f32,
    pub step: f32,
}

pub(crate) fn tree_cols() -> TreeCols {
    if crate::widgets::in_hand() {
        TreeCols { inset: 8., lead: hand(8.), trail: hand(8.), col: hand(12.), step: hand(14.) }
    } else {
        let edge = library::SIDE_LEAD - library::SIDE_INSET;
        TreeCols { inset: library::SIDE_INSET, lead: edge, trail: edge, col: library::SIDE_COL, step: 16. }
    }
}
/// What a row's name keeps free at its end, so a long one is cut before the
/// scroll bar and never under it. A finger's columns leave the room already.
pub(crate) fn name_end() -> f32 {
    if crate::widgets::in_hand() { 0. } else { 6. }
}

/// The room over the tree's first row, under the card's band.
pub(crate) const LIST_TOP: f32 = 6.;
/// The room between a row's plate and its edge, at its top and foot.
pub(crate) const ROW_BREATH: f32 = 1.5;
/// Rows drawn beyond the list's box at either end, so a scroll of a few
/// rows shows no blank before the next frame.
pub(crate) const TREE_OVER: f32 = TREE_ROW_H * 6.;
/// Before the list's box has been painted, this much of the tree is
/// drawn from its top.
pub(crate) const TREE_FIRST: f32 = 4000.;

/// One piece of the tree as drawn (`Shell::render_tree`).
enum Piece<'a> {
    Row(&'a vault::Entry, usize),
    /// A folder's children on their way in or out, and how far in they
    /// stand, as a share of their height.
    Fold { inside: Vec<Piece<'a>>, at: f32 },
    /// The room of one swiped away, closing.
    Left(f32),
}

impl Piece<'_> {
    /// The rows in it, folds and all.
    fn rows(&self) -> usize {
        match self {
            Piece::Row(..) => 1,
            Piece::Left(_) => 0,
            Piece::Fold { inside, .. } => inside.iter().map(Piece::rows).sum(),
        }
    }

    /// What it stands for in the list now.
    fn height(&self) -> f32 {
        match self {
            Piece::Row(..) => tree_row_h(),
            Piece::Left(tall) => *tall,
            Piece::Fold { at, .. } => self.rows() as f32 * tree_row_h() * at,
        }
    }
}

/// The search's rows with the room of one swiped away still closing among them.
fn with_room(mut rows: Vec<AnyElement>, left: Option<swipe::Left>) -> Vec<AnyElement> {
    if let Some(l) = left {
        rows.insert((l.at as usize).min(rows.len()), div().flex_shrink_0().h(px(l.tall * l.now)).into_any_element());
    }
    rows
}

/// The key a folder's fold has with `Motion::presence`.
fn fold_key(path: &Path) -> String {
    format!("fold-{}", path.display())
}

impl Shell {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let ui = UiState::load();
        // Every note with changes is written as the window is left for
        // another app, which may read it next.
        // Drawn again either way: the caret blinks only in the window in
        // front (`live::Editor`), and stops or starts here.
        cx.observe_window_activation(window, |this, window, cx| {
            // A vault deleted or added in Finder meanwhile shows in the
            // lists at once, and the one shown, gone, is let go.
            library::forget_vaults();
            this.in_front = window.is_window_active();
            if this.in_front {
                this.read_you(cx);
                this.check_updates_daily(cx);
                // What was said behind another window has its time now.
                if let Some(n) = this.notice.as_mut().filter(|n| n.wait) {
                    n.wait = false;
                    n.at = Instant::now();
                    this.notice_goes(cx);
                }
                // Nothing watches an iPhone's vaults while it is away.
                if cfg!(target_os = "ios") {
                    this.look_all(cx);
                }
            }
            if cfg!(target_os = "ios") {
                this.keep_hearing(window.is_window_active());
            }
            if this.vault.as_ref().is_some_and(|v| !v.root.is_dir()) {
                if !this.vault_moved(Some(window), cx) {
                    this.vault_gone(Some(window), cx);
                }
            } else if !window.is_window_active() {
                this.save_all(cx);
                this.keep_names(cx);
                file_core::together::keep_all();
                // The system may stop an iPhone's app once it is away.
                if cfg!(target_os = "ios") {
                    onyx_core::links::written();
                }
            } else if let Some(vault) = this.vault.as_ref() {
                // Back in front: what another app wrote in place meanwhile
                // is found where the watcher cannot hear it (an iPhone, an
                // iPad; `onyx_core::watch`), and what came to iCloud from
                // another device is asked for.
                if let Some(watcher) = vault._watcher.as_ref() {
                    vault::look_again(watcher);
                }
                crate::sys::bring_vault(&vault.root);
            }
            cx.notify();
        })
        .detach();
        // The bounds are written as they change, at most every two seconds.
        cx.observe_window_bounds(window, |this, window, _| {
            if this.bounds_saved.is_none_or(|at| at.elapsed() > Duration::from_secs(2)) {
                this.bounds_saved = Some(Instant::now());
                this.save_ui(window);
            }
        })
        .detach();
        let rename_input = cx.new(|cx| InputState::new(window, cx));
        cx.subscribe_in(&rename_input, window, |this, _, ev: &InputEvent, window, cx| {
            match ev {
                InputEvent::PressEnter { .. } => {
                    this.finish_rename(true, window, cx);
                }
                // Left for somewhere else: a new name is kept, as Emaki
                // keeps one.
                InputEvent::Blur if this.rename.is_some() => {
                    // A new thing's too, but under a finger (`leave_made`).
                    this.finish_rename(false, window, cx);
                }
                // A vault's tab is as wide as the name written in it.
                InputEvent::Change if this.rename_at == NameAt::Vault => cx.notify(),
                _ => {}
            }
        })
        .detach();
        // The link sheet's two fields: ↩ in the words goes to the
        // address, ↩ in the address keeps the link.
        let link_words = cx.new(|cx| InputState::new(window, cx));
        cx.subscribe_in(&link_words, window, |this, _, ev: &InputEvent, window, cx| {
            if let InputEvent::PressEnter { .. } = ev {
                window.focus(&this.link_href.read(cx).focus_handle(cx), cx);
            }
        })
        .detach();
        let link_href = cx.new(|cx| InputState::new(window, cx).placeholder("https://").plain(true));
        cx.subscribe_in(&link_href, window, |this, _, ev: &InputEvent, window, cx| {
            if let InputEvent::PressEnter { .. } = ev {
                this.finish_link(window, cx);
            }
        })
        .detach();
        // The search's field: each keystroke searches, ↩ opens the first
        // note found.
        let search_input = cx.new(|cx| InputState::new(window, cx).placeholder(t("Search your notes")));
        cx.subscribe_in(&search_input, window, |this, _, ev: &InputEvent, window, cx| match ev {
            InputEvent::Change => this.run_search(cx),
            InputEvent::PressEnter { .. } => {
                this.open_found_at(this.search_at, window, cx);
            }
            _ => {}
        })
        .detach();
        let find_input = cx.new(|cx| InputState::new(window, cx).placeholder(t("Find in this note")));
        // What iCloud brought from another device, looked for in the vault.
        if cfg!(target_os = "ios") {
            let mut landed = crate::sys::icloud_landed();
            cx.spawn(async move |this, cx| {
                use futures::StreamExt as _;
                while let Some(what) = landed.next().await {
                    let gone = this.update(cx, |s, cx| {
                        if let crate::sys::Landed::Aside(file) = what {
                            together::settle(vec![file], cx);
                        } else if let Some(watcher) = s.vault.as_ref().and_then(|v| v._watcher.as_ref()) {
                            vault::look_again(watcher);
                        }
                    });
                    if gone.is_err() {
                        break;
                    }
                }
            })
            .detach();
        }
        // What the system's fields of a phone's search and find say.
        if crate::glass::on() {
            let mut heard = crate::glass::listen_fields();
            cx.spawn_in(window, async move |this, cx| {
                use futures::StreamExt as _;
                while let Some(ev) = heard.next().await {
                    if this.update_in(cx, |s, window, cx| s.field_heard(ev, window, cx)).is_err() {
                        break;
                    }
                }
            })
            .detach();
        }
        // A quit writes every note with changes first, and waits for
        // what the window remembers to be on the disk.
        cx.on_app_quit(|this, cx| {
            this.save_all(cx);
            onyx_core::links::written();
            this.keep_names_now();
            file_core::together::keep_all();
            UiState::flush();
            async {}
        })
        .detach();
        let mut cfg = Config::load();
        // The faces' keys before v0.5.0's Text page: each goes to the face
        // that took its place.
        match cfg.editor.text_face.as_str() {
            "system" => cfg.editor.text_face = "inter".into(),
            _ => {}
        }
        match cfg.editor.mono_face.as_str() {
            "jetbrains-mono" => cfg.editor.mono_face = "jetbrains".into(),
            "system-mono" => cfg.editor.mono_face = crate::fonts::MONOS[crate::fonts::SYSTEM_MONO].key.into(),
            _ => {}
        }
        let mut shell = Self {
            look: Self::look_of(&cfg.editor, cx),
            source_on: ui.source_open.unwrap_or(false),
            source_anim: None,
            // Half and the panel's first width were kept for one never dragged.
            source_share: ui.source_share.filter(|s| *s != 0.5).map(|s| s.clamp(0.1, 0.9)),
            source_drag: false,
            emaki: None,
            emaki_on: false,
            emaki_anim: None,
            emaki_w: ui.emaki_w.filter(|w| *w != crate::emaki::EMAKI_W).map(|w| w.max(crate::emaki::EMAKI_LEAST)),
            emaki_drag: false,
            _emaki_sub: None,
            pane_rank: [Pane::Source, Pane::Emaki],
            pane_away: None,
            go_ends: 0,
            card_x: px(0.),
            card_w: 0.,
            page_w: 0.,
            page_pad: (16., 16.),
            sheet_top: 0.,
            note_room: Default::default(),
            source_at: Default::default(),
            note_scrollers: Default::default(),
            cfg,
            motion: Motion::default(),
            scrollers: {
                let scrollers = Rc::new(Scrollers::default());
                cx.set_global(crate::scroll::Router(scrollers.clone()));
                scrollers
            },
            menus: Menus::default(),
            focus: cx.focus_handle(),
            ambient: cx.new(|_| Ambient::default()),
            sidebar_open: ui.sidebar_open.unwrap_or(true),
            side_view: SideView::from_key(ui.side_view.as_deref().unwrap_or("notes")),
            side_at: Glide::rest(0., crate::widgets::FOLD_ANIM),
            side_moved: None,
            vaults_at: Rc::default(),
            foot_at: Rc::default(),
            #[cfg(target_os = "ios")]
            sharing: 0,
            hover_row: None,
            choice: Choice::default(),
            tree_focus: cx.focus_handle(),
            sight: None,
            lit_joins: RefCell::new(std::collections::HashMap::new()),
            drag_marked: RefCell::new(None),
            library: Library::default(),
            together: Default::default(),
            intake: Default::default(),
            elsewhere: Default::default(),
            asking: None,
            in_front: true,
            side_anim: None,
            safe: Edges::default(),
            room: Size::default(),
            compact: false,
            keys_out: false,
            side_pull: None,
            side_swipe: None,
            fetching: None,
            keys_bar: false,
            keys_at: Rc::default(),
            reading: cfg!(target_os = "ios") && ui.reading,
            reads_told: cfg!(target_os = "ios") && ui.reading,
            finger: 0,
            fling_ending: false,
            pan: None,
            note_keys: false,
            side_pull_from: (Point::default(), 0.),
            strip_at: Rc::default(),
            close_at: Rc::default(),
            finger_rests: false,
            finger_on: false,
            sidebar_w: ui.sidebar_w.map(px).unwrap_or(SIDEBAR_W).clamp(SIDEBAR_MIN, SIDEBAR_MAX),
            side_w_anim: None,
            side_drag: false,
            side_scroll: ScrollHandle::new(),
            home: Rc::new(contents::Page::left_at(contents::Tab::of(ui.front_tab.as_deref().unwrap_or_default()), &ui.front_views)),
            vault: None,
            tabs: Vec::new(),
            shown: None,
            last_shown: None,
            parked: Vec::new(),
            restoring: false,
            closed_tabs: Vec::new(),
            opened_from: HashMap::new(),
            tabs_row: Tabs::default(),
            press_taken: false,
            folder_look: None,
            win_move: false,
            ground: Cell::new(None),
            home_fig: Rc::default(),
            side_fig: Rc::default(),
            user_name: String::new(),
            rail_fly: None,
            rail_tabs: Rc::default(),
            search_open: false,
            search_at: 0,
            search_input,
            search_scroll: ScrollHandle::new(),
            search_set: (0, SharedString::default()),
            search_focus: (0, false),
            find_set: (0, SharedString::default()),
            find_focus: (0, false),
            field_asks: 0,
            search_results: None,
            you: You::default(),
            faces: Vec::new(),
            search_task: None,
            find_open: false,
            find_input,
            name_input: None,
            settings_scrollers: Rc::default(),
            settings_said: None,
            settings_said_at: Cell::default(),
            pressed: None,
            menu_focus: None,
            pending_rename: None,
            pending_open: None,
            pending_choice: None,
            pending_moves: Vec::new(),
            gone_tabs: Vec::new(),
            rename: None,
            making: None,
            swiped: Default::default(),
            row_hand: None,
            landed: None,
            name_at: Default::default(),
            made_pressed: false,
            rename_input,
            rename_refused: false,
            rename_at: NameAt::Row,
            menu_at: NameAt::Row,
            vaults_from: None,
            hand: Default::default(),
            delete_ask: None,
            unwritten: None,
            delete_focus: cx.focus_handle(),
            moving: None,
            obsidian: None,
            side_tab_w: std::cell::Cell::new((0., 0.)),
            link_sheet: None,
            link_asked: None,
            link_words,
            link_href,
            notice: None,
            last_notice: None,
            bounds_saved: None,
            settings: None,
            settings_section: crate::settings::section_named("general"),
            recording: false,
            record_said: None,
            login_said: None,
            login_said_at: Cell::new(Said::New),
            at_login: false,
            font_query: None,
            font_list: None,
            font_families: None,
            font_families_reading: false,
            font_rows: RefCell::new(None),
            font_tiles: Rc::default(),
            font_fetching: HashMap::default(),
            font_failed: HashSet::default(),
            font_scroll: ScrollHandle::new(),
            font_list_box: Rc::default(),
            anchors: Rc::default(),
            settings_focus: None,
            settings_in: false,
            settings_own: cx.focus_handle(),
            settings_scroll: ScrollHandle::new(),
            lang_at: None,
            update: UpdateRow::default(),
        };
        shell.take_you(you::read(), cx);
        // A probe's vault stands over the remembered one.
        let probing = std::env::var_os("ONYX_VAULT").is_some();
        let vault = onyx_core::paths::from_env("ONYX_VAULT").or_else(|| ui.vault.clone()).filter(|p| p.is_dir());
        // Before there was a container, the vault open was anywhere:
        // the folder it is in becomes the container, so it opens as before.
        if shell.cfg.app.container.is_empty() && cfg!(not(target_os = "ios")) {
            if let Some(parent) = vault.as_ref().and_then(|v| v.parent()) {
                shell.set_container(parent.to_path_buf(), cx);
            }
        }
        // A vault remembered from another container stays shut; a probe's opens.
        let in_folder = |v: &PathBuf| probing || ui.guests.contains(v) || library::container_of(&shell.cfg).is_some_and(|f| v.parent() == Some(f.as_path()));
        if let Some(root) = vault.filter(in_folder) {
            shell.show_vault(root.clone(), window, cx);
            if let Some(v) = shell.vault.as_mut() {
                v.unfolded = ui.unfolded.iter().filter(|p| p.starts_with(&root)).cloned().collect();
            }
            shell.save_ui(window);
            // A probe names a note to open (`ONYX_NOTE`); otherwise the vault's
            // page shows, with the tabs that were open in the row, and one
            // press goes back to the note left (`show_back`).
            let probe_note = std::env::var_os("ONYX_NOTE").map(PathBuf::from).filter(|p| p.is_file());
            match probe_note {
                Some(note) => shell.open_note(note, window, cx),
                None if !probing => {
                    let left = ui.note.filter(|p| p.is_file());
                    let tabs: Vec<PathBuf> = if crate::sys::one_file() { left.iter().cloned().collect() } else { ui.tabs.into_iter().chain(left.clone()).filter(|p| p.is_file()).collect() };
                    for path in tabs {
                        shell.keep_tab(path, window, cx);
                    }
                    shell.sort_tabs();
                    shell.last_shown = left;
                    shell.save_ui(window);
                }
                None => {}
            }
        }
        making::clear();
        shell.check_updates_daily(cx);
        shell.read_at_login(cx);
        shell.fetch_chosen(cx);
        shell
    }

    pub fn focus_handle(&self) -> &FocusHandle {
        &self.focus
    }

    /// What the window remembers, as it is now.
    fn ui_state(&self, window: &Window) -> UiState {
        let mut ui = UiState::load();
        // `window_bounds()`, never `bounds()` (`ui_state.rs`).
        if let WindowBounds::Windowed(b) = window.window_bounds() {
            ui.window = Some(Rect { x: f32::from(b.origin.x), y: f32::from(b.origin.y), w: f32::from(b.size.width), h: f32::from(b.size.height) });
        }
        ui.sidebar_open = Some(self.sidebar_open);
        ui.side_view = Some(self.side_view.key().to_string());
        ui.front_tab = Some(self.home.tab().key().to_string());
        ui.front_views = contents::Tab::ALL.iter().map(|tab| (tab.key().to_string(), self.home.view_of(*tab).key().to_string())).collect();
        ui.sidebar_w = Some(f32::from(self.sidebar_w));
        ui.reading = self.reading;
        // Put away for the window's width, it is still asked for.
        ui.source_open = Some(self.source_on || self.pane_away == Some(Pane::Source));
        ui.source_share = self.source_share;
        ui.emaki_w = self.emaki_w;
        // A vault or a note only being named is none to come back to.
        if std::env::var_os("ONYX_VAULT").is_none() && !self.vault_root().is_some_and(making::is_aside) {
            ui.vault = self.vault.as_ref().map(|v| v.root.clone());
            // On the vault's page it is the one to go back to.
            ui.note = self.shown.clone().or_else(|| self.last_shown.clone().filter(|p| self.tabs.iter().any(|t| t.path == *p))).filter(|p| !self.is_made(p));
            ui.tabs = self.tabs.iter().map(|t| t.path.clone()).filter(|p| !self.is_made(p)).collect();
            ui.unfolded = self.vault.as_ref().map(|v| v.unfolded.iter().cloned().collect()).unwrap_or_default();
        }
        ui
    }

    /// What the window remembers, handed to its writer
    /// (`UiState::save_later`): a frame never waits on the disk for a
    /// tab moved or a folder folded.
    pub fn save_ui(&self, window: &Window) {
        self.ui_state(window).save_later();
    }

    /// Written before this returns, for the window's close, which on
    /// Windows and Linux ends the app.
    pub fn save_ui_now(&self, window: &Window) {
        self.ui_state(window).save();
    }

    /// The faces and size the editors are set in, from the settings.
    pub(crate) fn look_of(e: &onyx_core::config::EditorConfig, cx: &mut App) -> Look {
        let sizes = e.text_sizes();
        let (text_family, mono_family) = (crate::fonts::text_family(&e.text_face, &e.text_custom), crate::fonts::mono_family(&e.mono_face, &e.mono_custom));
        let (text_fallbacks, mono_fallbacks) = (Some(crate::fonts::cjk_fallbacks(&text_family, &e.cjk_face, &e.cjk_custom)), Some(crate::fonts::cjk_fallbacks(&mono_family, &e.cjk_face, &e.cjk_custom)));
        let cjk_family = crate::fonts::cjk_text_family(&e.cjk_face, &e.cjk_custom, &text_family);
        let cjk_fallbacks = Some(crate::fonts::cjk_behind(&text_family));
        crate::fonts::set_fields_cjk(cjk_family.clone(), cjk_fallbacks.clone());
        crate::fonts::cut_mono(&mono_family, cx);
        let inline_family = crate::fonts::inline_family(&mono_family);
        Look { text_family, mono_family, inline_family, text_px: sizes.note, mono_px: sizes.code, text_fallbacks, mono_fallbacks, cjk_family, cjk_fallbacks }
    }

    /// The settings changed: every editor takes the faces and size.
    pub(crate) fn push_look(&mut self, cx: &mut Context<Self>) {
        self.look = Self::look_of(&self.cfg.editor, cx);
        let look = self.look.clone();
        for tab in self.tabs.iter().chain(&self.parked) {
            tab.note.set_look(&look, cx);
        }
        crate::menubar::push_look(look, cx);
    }

    // -- the vault ------------------------------------------------------------

    pub(crate) fn vault_root(&self) -> Option<&Path> {
        self.vault.as_ref().map(|v| v.root.as_path())
    }

    /// The vault showing is left, for another or closed: its tabs are put
    /// by as they are, for when it is shown again (`switch_vault`). Each
    /// one's pictures and frames are let go of on the GPU, as a tab closed
    /// lets go of its own (`close_tab`): kept, they stayed in the window's
    /// atlas until the app quit. A file that is no note is opened again
    /// from its path. Where one file is open at a time there are no tabs
    /// to keep.
    fn park_tabs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.save_all(cx);
        let root = self.vault_root().map(Path::to_path_buf).filter(|r| !crate::sys::one_file() && !making::is_aside(r));
        if let Some(root) = root.clone().filter(|_| std::env::var_os("ONYX_VAULT").is_none()) {
            let mut ui = UiState::load();
            let unfolded = self.vault.as_ref().map(|v| v.unfolded.iter().cloned().collect()).unwrap_or_default();
            ui.vaults.insert(root, VaultTabs { tabs: self.tabs.iter().map(|t| t.path.clone()).collect(), note: self.shown.clone(), unfolded });
            ui.save_later();
        }
        // One whose file is gone since has no place to come back to.
        self.parked.retain(|t| t.note.dirty(cx) || t.path.is_file());
        for tab in std::mem::take(&mut self.tabs) {
            tab.note.let_go(window, cx);
            if tab.note.is_note() && root.is_some() {
                self.parked.push(tab);
            }
        }
        self.shown = None;
    }

    /// A vault chosen: shown, with the tabs it was left with, each note as
    /// it was, the one that showed showing, and its folders open as they
    /// were.
    pub(crate) fn switch_vault(&mut self, root: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        crate::trace::stamp("vault asked");
        self.show_vault(root.clone(), window, cx);
        let mut ui = UiState::load();
        let Some(kept) = ui.vaults.remove(&root).filter(|_| !crate::sys::one_file()) else { return };
        ui.save_later();
        if let Some(v) = self.vault.as_mut() {
            v.unfolded = kept.unfolded.into_iter().collect();
        }
        self.restoring = true;
        let mut back = Vec::new();
        for path in kept.tabs.into_iter().filter(|p| p.is_file()) {
            match self.parked.iter().position(|t| t.path == path) {
                Some(ix) => {
                    self.tabs.push(self.parked.remove(ix));
                    if self.tabs.last().is_some_and(|t| t.note.dirty(cx)) {
                        self.mark_changed(&path, cx);
                    }
                    back.push(path);
                }
                None => {
                    // Opened from no note (`opened_from`).
                    self.shown = None;
                    self.open_note(path, window, cx);
                }
            }
        }
        self.sort_tabs();
        self.shown = None;
        match kept.note.filter(|n| self.tabs.iter().any(|t| t.path == *n)) {
            Some(note) => self.show_tab(&note, window, cx),
            None => self.choice = Default::default(),
        }
        self.restoring = false;
        self.read_again(back, cx);
        self.save_ui(window);
        cx.notify();
    }

    /// Notes put by while another vault showed, which nothing watched:
    /// each takes what the disk has now.
    fn read_again(&mut self, paths: Vec<PathBuf>, cx: &mut Context<Self>) {
        let read = cx.background_executor().spawn(async move { paths.into_iter().filter(|p| vault::at_hand(p)).filter_map(|p| vault::read(&p).ok().map(|text| (p, text))).collect::<Vec<_>>() });
        cx.spawn(async move |this, cx| {
            let texts = read.await;
            let _ = this.update(cx, |s, cx| {
                for (path, text) in texts {
                    s.disk_text(&path, text, cx);
                }
            });
        })
        .detach();
    }

    fn show_vault(&mut self, root: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if !making::is_aside(&root) {
            self.leave_making(window, cx);
        }
        self.park_tabs(window, cx);
        // Nothing of the vault left is asked, found or being named here.
        (self.rename, self.last_shown) = (None, None);
        if self.search_open {
            self.close_search(window, cx);
        }
        self.forget_search();
        self.forget_files(cx);
        crate::trace::stamp("vault left");
        let (watcher, changes) = self.watch_vault(&root, cx);
        let tree = vault::tree(&root);
        crate::trace::stamp("vault read");
        library::forget_vaults();
        // What iCloud keeps of it elsewhere is asked for, to be here
        // before it is pressed.
        crate::sys::bring_vault(&root);
        crate::sys::follow_icloud();
        crate::folder_look::ensure(&root, cx);
        // Its folders come shut; `switch_vault`, and `Shell::new` at
        // launch, open again the ones left open.
        self.leave_names(cx);
        self.vault = Some(Vault { root: root.clone(), tree, unfolded: HashSet::new(), _watcher: watcher, held: std::fs::File::open(&root).ok() });
        self.names_heard(&root, Vec::new(), cx);
        self.hear_vault(&root, cx);
        if !making::is_aside(&root) {
            let mut ui = UiState::load();
            ui.remember_vault(&root);
            ui.save_later();
        }
        self.watch_changes(changes, cx);
        self.library = Library::default();
        self.home = Rc::new(self.home.another());
        self.hand.serial += 1;
        self.forget_question();
        self.reread_assets(cx);
        self.gather_assets(cx);
        self.look_loose(root.clone(), cx);
        self.arrange(root.clone(), cx);
        self.read_notes(None, cx);
        self.save_ui(window);
        window.focus(&self.focus, cx);
        crate::trace::stamp("vault shown");
        cx.notify();
    }

    /// A watcher on the vault's folder, and where it says what changed.
    fn watch_vault(&mut self, root: &Path, cx: &mut Context<Self>) -> (Option<vault::Watcher>, futures::channel::mpsc::UnboundedReceiver<Vec<PathBuf>>) {
        let (tx, rx) = futures::channel::mpsc::unbounded::<Vec<PathBuf>>();
        let watcher = match vault::watch(root, move |paths| {
            let _ = tx.unbounded_send(paths);
        }) {
            Ok(w) => Some(w),
            Err(e) => {
                self.say(tf("The vault is not being watched: {why}", &[("why", &e)]), cx);
                None
            }
        };
        (watcher, rx)
    }

    /// The vault's folder takes a new name. The open notes are written
    /// first; then the vault is the folder at its new place, watched
    /// there, and everything that knew a path in it follows, as for a
    /// folder renamed in it (`follow_moves`), the recent vaults too.
    /// False when the name could not be used, which is said.
    pub(crate) fn rename_vault(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(old) = self.vault_root().map(Path::to_path_buf) else { return true };
        self.save_all(cx);
        // Links on their way to notes that are about to be elsewhere.
        onyx_core::links::written();
        let new = match vault::rename(&old, name) {
            Ok(new) => new,
            Err(e) => {
                self.say(name_refused(&old, name, &e), cx);
                return false;
            }
        };
        if new != old {
            self.vault_is_at(&old, new, window, cx);
        }
        true
    }

    /// The vault shown is the folder `new` from now on, watched there, and
    /// everything that knew a path in it follows: renamed here, or elsewhere.
    fn vault_is_at(&mut self, old: &Path, new: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        library::forget_vaults();
        let (watcher, changes) = self.watch_vault(&new, cx);
        if let Some(v) = self.vault.as_mut() {
            v.root = new.clone();
            v.tree = vault::tree(&new);
            v._watcher = watcher;
            v.held = std::fs::File::open(&new).ok();
        }
        self.names_stand_at(&new, cx);
        self.watch_changes(changes, cx);
        self.hear_vault(&new, cx);
        self.follow_counts(old, &new);
        self.follow_moves(&[(old.to_path_buf(), new)], window, cx);
        self.read_notes(None, cx);
        self.reread_assets(cx);
    }

    /// A vault not shown takes a new name, from its tab on the vault's
    /// page: the folder renamed, and what remembers it
    /// follows (`library::vault_renamed`).
    fn rename_other_vault(&mut self, old: &Path, name: &str, cx: &mut Context<Self>) -> bool {
        match vault::rename(old, name) {
            Ok(new) => {
                if new != old {
                    library::vault_renamed(old, &new, cx);
                    self.follow_counts(old, &new);
                }
                true
            }
            Err(e) => {
                self.say(name_refused(old, name, &e), cx);
                false
            }
        }
    }

    /// A vault's Delete, from its menu: a sheet asks first, since the
    /// vault goes whole, every note in it.
    fn ask_delete_vault(&mut self, root: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.delete_ask = Some(root);
        window.focus(&self.delete_focus, cx);
        cx.notify();
    }

    fn cancel_delete_vault(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.delete_ask = None;
        self.focus_editor_or_shell(window, cx);
        cx.notify();
    }

    /// Delete answered: the vault, its notes written first if it is the
    /// one shown, goes to the system's trash whole, and whatever showed it
    /// lets it go, the menu bar note too; the window says where it went.
    /// A probe's copy says what would go (`trash …`) and leaves it.
    fn delete_vault(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(root) = self.delete_ask.take() else { return };
        if self.vault_root() == Some(root.as_path()) {
            self.close_vault(window, cx);
        }
        crate::menubar::vault_going(&root, true, cx);
        let gone = library::trash_vault(&root);
        let name = library::vault_name(&root);
        match gone {
            Ok(()) => {
                self.say_quietly(tf("{name} is in the Trash.", &[("name", &name)]), "icons/trash.svg", cx);
            }
            Err(why) => self.say(tf("It was not moved to the trash: {why}", &[("why", &why)]), cx),
        }
        self.focus_editor_or_shell(window, cx);
        cx.notify();
    }

    /// The vault shown is no longer where it was: deleted or moved by
    /// another app, Finder among them. Nothing is written, since a write
    /// would have nowhere to go (`vault::write`); every tab closes, the
    /// window shows another vault of the container, and says why. The menu
    /// bar note lets it go too.
    fn vault_gone(&mut self, window: Option<&mut Window>, cx: &mut Context<Self>) {
        let Some(root) = self.vault_root().map(Path::to_path_buf) else { return };
        for tab in &self.tabs {
            tab.note.no_changes(cx);
        }
        match window {
            Some(window) => self.close_vault(window, cx),
            None => {
                // Heard from the watcher, with no window to hand: the
                // window's own close, a moment on. The vault is let go
                // now, so the rest of the burst finds none to let go.
                self.vault = None;
                let this = cx.entity().downgrade();
                let Some(handle) = cx.try_global::<crate::MainShell>().map(|m| m.1) else { return };
                cx.defer(move |cx| {
                    let _ = handle.update(cx, |_, window, cx| {
                        let _ = this.update(cx, |s, cx| s.close_vault(window, cx));
                    });
                });
            }
        }
        crate::menubar::vault_going(&root, false, cx);
        let name = library::vault_name(&root);
        self.say_quietly(tf("{name} is no longer where it was.", &[("name", &name)]), "icons/folder-off.svg", cx);
    }

    /// The vault's changes, waited for: the first of a burst wakes the
    /// task, the rest of it within `WATCH_GATHER` come with it, and they
    /// are one reading. Nothing wakes while nothing changes, and the task
    /// ends with its watcher (the vault closed, renamed or another shown).
    fn watch_changes(&mut self, mut rx: futures::channel::mpsc::UnboundedReceiver<Vec<PathBuf>>, cx: &mut Context<Self>) {
        use futures::StreamExt as _;
        cx.spawn(async move |this, cx| {
            while let Some(first) = rx.next().await {
                cx.background_executor().timer(WATCH_GATHER).await;
                let mut paths = first;
                while let Ok(p) = rx.try_recv() {
                    paths.extend(p);
                }
                if this.update(cx, |s, cx| s.disk_changed(&paths, cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    /// Something in the vault changed: the tree is read again off the
    /// main thread, and an untouched open note takes what the disk has.
    fn disk_changed(&mut self, paths: &[PathBuf], cx: &mut Context<Self>) {
        let Some(root) = self.vault_root().map(Path::to_path_buf) else { return };
        if !root.is_dir() {
            if !self.vault_moved(None, cx) {
                self.vault_gone(None, cx);
            }
            return;
        }
        if Self::assets_changed(&root, paths) {
            self.reread_assets(cx);
        }
        self.stirred(&root, paths.to_vec(), cx);
        self.names_heard(&root, paths.to_vec(), cx);
        let old = root.join(vault::OLD_ASSETS);
        if paths.iter().any(|p| p.starts_with(&old) && p.file_name().is_some_and(|n| n != ".DS_Store")) {
            self.gather_assets(cx);
        }
        if Self::loose_came(&root, paths) {
            self.look_loose(root.clone(), cx);
        }
        if !paths.iter().any(|p| Self::change_matters(&root, p)) {
            return;
        }
        // What another device wrote may have put this one's words aside.
        together::settle(paths.iter().filter(|p| vault::is_note(p)).cloned().collect(), cx);
        // The open notes the change touched, read again with the tree. A
        // note's own words changed, its own save among them, change no
        // tree: then the tree is not walked again.
        let touched: Vec<PathBuf> = self.tabs.iter().map(|t| t.path.clone()).filter(|t| paths.iter().any(|p| p == t)).collect();
        let only_words = self.vault.as_ref().is_some_and(|v| paths.iter().filter(|p| Self::change_matters(&root, p)).all(|p| p.is_file() && v.tree.holds(p)));
        if only_words {
            self.read_notes(Some(paths.iter().filter(|p| Self::change_matters(&root, p)).cloned().collect()), cx);
        }
        if only_words && touched.is_empty() {
            return;
        }
        if !only_words {
            note::library_changed(cx);
        }
        let task = cx.background_executor().spawn(async move {
            let tree = (!only_words).then(|| vault::tree(&root));
            let texts: Vec<(PathBuf, Option<String>)> = touched.into_iter().map(|p| (p.clone(), vault::read(&p).ok())).collect();
            (tree, texts)
        });
        cx.spawn(async move |this, cx| {
            let (tree, texts) = task.await;
            let _ = this.update(cx, |s, cx| {
                if let Some(tree) = tree.map(|t| s.tree_with_made(t)) {
                    if let Some(v) = s.vault.as_mut() {
                        v.tree = tree;
                    }
                    s.read_notes(None, cx);
                }
                for (path, text) in texts {
                    match text {
                        Some(text) => s.disk_text(&path, text, cx),
                        None if !path.exists() => s.note_went(&path, cx),
                        None => {}
                    }
                }
                if s.search_open && s.search_results.is_some() {
                    s.run_search(cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// What the disk has for an open note, read after a change there: the
    /// note takes it (`Note::disk_has`), and one joined with what was typed
    /// is said.
    fn disk_text(&mut self, path: &Path, text: String, cx: &mut Context<Self>) {
        let Some(note) = self.note_at(path) else { return };
        match note.disk_has(text, cx) {
            note::Took::Nothing => return,
            note::Took::Joined => {}
        }
        self.say_joined(path, cx);
    }

    fn say_joined(&mut self, path: &Path, cx: &mut Context<Self>) {
        if !together::says_joined(path) {
            return;
        }
        // Of the note in front it needs no name, and is short enough for a phone.
        let words = match self.shown.as_deref() == Some(path) {
            true => t("Joined with what was written elsewhere.").to_string(),
            false => tf("{name} changed outside Onyx; the changes are joined with yours.", &[("name", &vault::title(path))]),
        };
        self.say_quietly(words, "icons/git-merge.svg", cx);
    }

    /// Whether a change on the disk can show in the window: a note, a
    /// folder, or something gone whose name does not say it was neither.
    /// A picture copied in, a sync's bookkeeping, Obsidian's own folder
    /// and a temp file cost nothing: no reading, no frame.
    fn change_matters(root: &Path, path: &Path) -> bool {
        let hidden = path.strip_prefix(root).ok().is_some_and(|rest| rest.components().any(|c| c.as_os_str().to_string_lossy().starts_with('.')));
        if hidden {
            return false;
        }
        vault::is_note(path) || path.is_dir() || (!path.exists() && path.extension().is_none())
    }

    /// A folder's icon and color, chosen on a sheet of their own.
    fn open_folder_look(&mut self, folder: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let Some(root) = self.vault_root().map(Path::to_path_buf) else { return };
        self.open_look(root, folder, window, cx);
    }

    /// The sheet for a folder of `root`, or for the vault itself when the
    /// two are one: its mark's icon and color.
    fn open_look(&mut self, root: PathBuf, folder: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let picker = cx.new(|cx| crate::folder_look::Picker::new(root, folder, 90., 0., 0., window, cx));
        let sub = cx.subscribe_in(&picker, window, |this, _, _: &crate::folder_look::Dismissed, window, cx| {
            this.folder_look = None;
            this.focus_editor_or_shell(window, cx);
            cx.notify();
        });
        self.folder_look = Some((picker, sub));
        cx.notify();
    }

    fn reread_tree(&mut self, cx: &mut Context<Self>) {
        // What the search lists is of the vault as it is.
        if self.search_open && self.search_results.is_some() {
            self.run_search(cx);
        }
        note::library_changed(cx);
        if let Some(root) = self.vault_root().map(Path::to_path_buf) {
            let tree = self.tree_with_made(vault::tree(&root));
            if let Some(v) = self.vault.as_mut() {
                v.tree = tree;
            }
            crate::folder_look::ensure(&root, cx);
            self.read_notes(None, cx);
        }
        cx.notify();
    }

    /// Ask for the container, in the file panel: a folder there already,
    /// its folders each a vault as they are, or a new one made with the
    /// panel's New Folder. On an iPhone and an iPad, in the system's picker of
    /// Files, the one way an app is let into a folder not its own.
    #[cfg(target_os = "ios")]
    pub(crate) fn choose_container(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.menus.close(cx);
        let rx = crate::sys::pick_container(self.container().as_deref());
        cx.spawn_in(window, async move |this, cx| {
            let Some(dir) = rx.await.ok().flatten() else { return };
            let _ = this.update_in(cx, |s, window, cx| s.take_container(dir, window, cx));
        })
        .detach();
    }
    #[cfg(not(target_os = "ios"))]
    pub(crate) fn choose_container(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.menus.close(cx);
        // Beside the one there is; before there is one, where one is
        // likely made.
        let rx = crate::browser::container(self.container(), cx);
        cx.spawn_in(window, async move |this, cx| {
            let Some(dir) = rx.await else { return };
            let _ = cx.update(|window, cx| {
                let _ = this.update(cx, |s, cx| s.take_container(dir, window, cx));
            });
        })
        .detach();
    }

    /// A folder chosen for the container: the container it means
    /// (`vault::container_meant`), and where that is another than the one
    /// chosen the window says which. A vault chosen for itself on an iPhone,
    /// which lets the app into no folder over it, is said to be one.
    fn take_container(&mut self, chosen: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let from = chosen.clone();
        let meant = cx.background_spawn(async move { (together::is_guest(&from), crate::sys::container_meant(&from)) });
        cx.spawn_in(window, async move |this, cx| {
            let (guest, meant) = meant.await;
            let _ = this.update_in(cx, |s, window, cx| {
                if guest {
                    return s.take_guest(chosen, window, cx);
                }
                let Some(dir) = meant else {
                    return s.say(t("That folder is a vault. Choose the folder it is in.").to_string(), cx);
                };
                s.use_container(dir.clone(), window, cx);
                if dir != chosen {
                    let icon = if crate::sys::in_icloud(&dir) { "icons/cloud.svg" } else { "icons/folder-open.svg" };
                    s.say_quietly(tf("The container is {place}.", &[("place", &crate::sys::short_path(&dir))]), icon, cx);
                }
            });
        })
        .detach();
    }

    /// The container kept in the settings.
    fn set_container(&mut self, dir: PathBuf, cx: &mut Context<Self>) {
        let path = crate::sys::keep_container(&dir);
        // The one before it stays in the list of the vaults, on a Mac, until
        // it is closed.
        if cfg!(not(target_os = "ios")) {
            let mut ui = UiState::load();
            self.container().into_iter().chain([dir]).for_each(|place| ui.remember_container(place));
            ui.save_later();
        }
        self.cfg.app.container = path.clone();
        self.keep(move |c| c.app.container = path, cx);
        library::forget_vaults();
    }

    /// A container taken from the file panel (the page, Settings,
    /// File): a vault shown from another closes.
    pub(crate) fn use_container(&mut self, dir: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.menus.close(cx);
        self.set_container(dir.clone(), cx);
        if self.vault_root().is_some_and(|v| v.parent() != Some(dir.as_path()) && !UiState::load().guests.iter().any(|g| g == v)) {
            self.close_vault(window, cx);
        }
        cx.notify();
    }

    /// A container let go, from its row in the list of the vaults. The one in
    /// use gives way to another in the list; with none, the vault shown closes
    /// and the window is as at its first launch, the page offering Choose
    /// Container…. The vaults stay where they are on the disk.
    pub(crate) fn close_container(&mut self, dir: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let here = self.container().as_deref() == Some(dir.as_path());
        let mut ui = UiState::load();
        let next = ui.forget_container(&dir);
        ui.save_later();
        self.close_vaults(cx);
        if !here {
            return cx.notify();
        }
        if self.vault.is_some() {
            self.close_vault(window, cx);
        }
        self.cfg.app.container.clear();
        self.keep(|c| c.app.container.clear(), cx);
        library::forget_vaults();
        if let Some(next) = next {
            self.use_container(next, window, cx);
        }
        cx.notify();
    }

    /// The vault shown let go, as another window deletes it: its notes
    /// written, and another shown.
    pub(crate) fn let_vault_go(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.close_vault(window, cx);
    }

    /// The vault shown let go: deleted, gone, or its container changed. The
    /// next frame shows another while the container has one (`ensure_vault`).
    fn close_vault(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.menus.close(cx);
        self.library = Library::default();
        self.forget_question();
        self.park_tabs(window, cx);
        self.forget_files(cx);
        self.leave_names(cx);
        self.vault = None;
        library::forget_vaults();
        let mut ui = UiState::load();
        ui.vault = None;
        ui.note = None;
        ui.tabs.clear();
        ui.save_later();
        self.save_ui(window);
        window.focus(&self.focus, cx);
        cx.notify();
    }

    // -- a new vault ------------------------------------------------------------

    /// A new vault, by the first free "Notes", on a page of its own, which comes
    /// forward for it, its name chosen in the title to be written over
    /// (`begin_vault`). With no container, the container is asked for first.
    pub(crate) fn start_new_vault(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(container) = self.container() else {
            return self.choose_container(window, cx);
        };
        self.menus.close(cx);
        // A name still being written elsewhere is kept first.
        if !self.finish_rename(false, window, cx) {
            return;
        }
        self.begin_vault(&container, NameAt::Vault, window, cx);
    }

    /// The link button's sheet: the link's words and its address, filled
    /// with what the editor found, the field still to fill holding the
    /// keyboard. It is shown once the frame can hand it the focus.
    fn ask_link(&mut self, note: WeakNote, ask: LinkAsk, cx: &mut Context<Self>) {
        self.menus.close(cx);
        self.link_asked = Some((note, ask));
        cx.notify();
    }

    /// The sheet asked for, filled and given the keyboard, in a frame,
    /// which has the window to focus in.
    fn show_link_sheet(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((note, ask)) = self.link_asked.take() else { return };
        let (words, href) = (ask.words.clone(), ask.href.clone());
        self.link_words.update(cx, |i, cx| i.set_value(words.clone(), window, cx));
        self.link_href.update(cx, |i, cx| i.set_value(href, window, cx));
        let field = if words.is_empty() || ask.editing { &self.link_words } else { &self.link_href };
        window.focus(&field.read(cx).focus_handle(cx), cx);
        self.link_sheet = Some((note, ask));
    }

    fn finish_link(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((note, ask)) = self.link_sheet.take() else { return };
        let words = self.link_words.read(cx).value().to_string();
        let href = self.link_href.read(cx).value().to_string();
        if let Some(note) = note.upgrade() {
            note.put_link(&ask, &words, &href, window, cx);
        }
        cx.notify();
    }

    fn cancel_link(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((note, _)) = self.link_sheet.take() else { return };
        match note.upgrade() {
            Some(note) => note.focus(window, cx),
            None => self.focus_editor_or_shell(window, cx),
        }
        cx.notify();
    }

    /// The link sheet: Text and Link, each with its name over it, then
    /// Cancel and Save.
    fn render_link_sheet(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (_, ask) = self.link_sheet.as_ref()?;
        let theme = cx.theme().clone();
        let name = |words: &str| div().text_size(px(hand(12.))).font_weight(FontWeight::MEDIUM).text_color(theme.muted_foreground).child(words.to_string()).into_any_element();
        let body = vec![
            name(t("Display Text")),
            Self::sheet_field("link-words", &self.link_words, &theme, cx),
            name(t("Link")),
            Self::sheet_field("link-href", &self.link_href, &theme, cx),
            h_flex()
                .pt(px(4.))
                .gap(px(8.))
                .justify_end()
                .child(small_pill("link-cancel", "icons/close.svg", t("Cancel"), Press::Quiet, false, &theme).on_click(cx.listener(|this, _, window, cx| this.cancel_link(window, cx))))
                .child(small_pill("link-ok", "icons/check.svg", t("Save"), Press::Primary, false, &theme).on_click(cx.listener(|this, _, window, cx| this.finish_link(window, cx))))
                .into_any_element(),
        ];
        let title = if ask.editing { t("Edit Link") } else { t("Add Link") };
        Some(self.render_sheet("link-sheet", title.into(), body, t("↩ to save, Esc to cancel").into(), Self::cancel_link, cx))
    }

    // -- the notes: the tabs ----------------------------------------------------

    /// The tab showing, and its editor.
    fn shown_tab(&self) -> Option<&Tab> {
        self.shown_index().map(|i| &self.tabs[i])
    }

    fn shown_index(&self) -> Option<usize> {
        let shown = self.shown.as_ref()?;
        self.tabs.iter().position(|t| t.path == *shown)
    }

    /// The file showing, a note or an asset.
    pub(crate) fn shown_file(&self) -> Option<Note> {
        self.shown_tab().map(|t| t.note.clone())
    }

    /// Whether a note is showing, and no other file.
    fn note_shown(&self) -> bool {
        self.shown_tab().is_some_and(|t| t.note.is_note())
    }

    /// The note at `path`, while a tab has it.
    fn note_at(&self, path: &Path) -> Option<Note> {
        self.tabs.iter().find(|t| t.path == path && t.note.is_note()).map(|t| t.note.clone())
    }

    /// What every file of the window is drawn and written with.
    fn set_of(&self) -> Set {
        Set { root: self.vault_root().map(Path::to_path_buf), look: self.look.clone(), aids: self.writing_aids(), reading: self.reads() || self.vault_root().is_some_and(together::locked) }
    }

    /// What a tab's file says, by where it is as it says it.
    fn listen(note: &Note, cx: &mut Context<Self>) -> Subscription {
        note.hear(cx, |this, note, said, cx| match said {
            Heard::Changed => this.note_changed(&note.path(), cx),
            Heard::Name(name) => this.open_wikilink(&name, cx),
            Heard::Open(path) => {
                this.pending_open = Some(path);
                cx.notify();
            }
            Heard::Choice(id, file) => {
                this.pending_choice = Some((id, file));
                cx.notify();
            }
            Heard::Bad(words) => this.say(words, cx),
            Heard::Done(words, file) => match file {
                Some(file) => this.say_done(words, file, cx),
                None => this.say_quietly(words, "icons/check.svg", cx),
            },
            Heard::Joined => this.say_joined(&note.path(), cx),
            // Out of the vault it is no file of the vault's: its tab says so.
            Heard::Went(to) if this.vault_root().is_some_and(|r| to.starts_with(r)) => this.follow_elsewhere(vec![(note.path(), to)], cx),
            Heard::Went(_) => cx.notify(),
            Heard::Drawn => cx.notify(),
            Heard::Rename(file, name) => {
                this.pending_rename = Some((file, name));
                cx.notify();
            }
            // A press in a note's words is work in it: it is the file chosen.
            Heard::Pressed if making::is_aside(&note.path()) => {
                this.made_pressed = true;
                cx.notify();
            }
            Heard::Pressed => this.choose(&note.path(), cx),
            Heard::AskLink(ask) => this.ask_link(note.downgrade(), ask, cx),
        })
    }

    /// A note's name as a field: it wraps as the name did and is kept
    /// when ↩ is pressed or the keyboard leaves. Focus events come after
    /// the frame that moved the keyboard, so the field is found by what
    /// it is, never by the note showing, which may be another by then.
    fn make_title(&self, path: &Path, window: &mut Window, cx: &mut Context<Self>) -> (Entity<TextareaState>, Subscription) {
        let name = vault::title(path);
        let title = cx.new(|cx| {
            let mut field = TextareaState::new(window, cx).auto_grow(1, TITLE_ROWS).soft_wrap(true).submit_on_enter(true).placeholder(t("Untitled").to_string());
            // Its Chinese, Japanese and Korean in the note's CJK face, as
            // the words under it.
            field.set_split_runs(Some(Rc::new(crate::fonts::split_for_fields)));
            field.set_value(name, window, cx);
            field
        });
        let sub = cx.subscribe_in(&title, window, |this, field, ev: &InputEvent, window, cx| match ev {
            // Of a note only being made it is what makes it, or lets it go.
            InputEvent::PressEnter { .. } if this.makes_titled(field) => drop(this.keep_made(true, window, cx)),
            // Where the keyboard went says which (`made_left`).
            InputEvent::Blur if this.makes_titled(field) => cx.notify(),
            InputEvent::PressEnter { .. } => {
                // One the file cannot have is mended where it is.
                if !this.keep_title(field, window, cx) {
                    this.focus_editor_or_shell(window, cx);
                }
                cx.notify();
            }
            InputEvent::Blur => {
                this.keep_title(field, window, cx);
            }
            InputEvent::Change => {
                if let Some(tab) = this.tabs.iter_mut().find(|t| t.title == *field && t.refused.is_some()) {
                    tab.refused = None;
                    cx.notify();
                }
            }
            _ => {}
        });
        (title, sub)
    }

    fn keep_title(&mut self, field: &Entity<TextareaState>, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.tabs.iter().position(|t| t.title == *field).is_some_and(|ix| self.keep_title_at(ix, window, cx))
    }

    /// The name in a tab's field goes to the file. One the file cannot have
    /// stays in the field as it was typed, and is said to be refused: true
    /// then. A line break, from ⇧↩ or a paste, is a space: a file's name has
    /// none.
    fn keep_title_at(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let path = self.tabs[ix].path.clone();
        if self.is_made(&path) {
            return false;
        }
        let field = self.tabs[ix].title.clone();
        let typed = field.read(cx).value().to_string();
        let name = one_line(&typed);
        let refused = !name.is_empty() && name != vault::title(&path) && !self.rename_entry(&path, &name, window, cx);
        // By its field: a rename puts the row in order again.
        let Some(tab) = self.tabs.iter_mut().find(|t| t.title == field) else { return false };
        tab.refused = refused.then_some(name);
        let shown = vault::title(&tab.path);
        if !refused && typed != shown {
            field.update(cx, |f, cx| f.set_value(shown, window, cx));
        }
        refused
    }

    /// Whether a tab has a name the file cannot have, heard of just now: what
    /// would take the tab away waits once, with the keyboard back in the name.
    fn title_holds(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(ix) = self.tabs.iter().position(|t| t.path == path) else { return false };
        let (field, known) = (self.tabs[ix].title.clone(), self.tabs[ix].refused.is_some());
        if known || !self.keep_title_at(ix, window, cx) {
            return false;
        }
        window.focus(&field.read(cx).focus_handle(cx), cx);
        cx.notify();
        true
    }

    /// Esc in a note's name: what was typed goes, and the keyboard with it.
    fn drop_title(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.making.as_ref().is_some_and(|m| m.titled) {
            return self.drop_made(true, window, cx);
        }
        if let Some(tab) = self.shown_tab() {
            let (field, name) = (tab.title.clone(), vault::title(&tab.path));
            field.update(cx, |f, cx| f.set_value(name, window, cx));
        }
        if let Some(ix) = self.shown_index() {
            self.tabs[ix].refused = None;
        }
        self.focus_editor_or_shell(window, cx);
        cx.notify();
    }

    /// A note opened: its tab shows, made if it was not open, at the end
    /// of its folder's pill.
    pub(crate) fn open_note(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        crate::trace::stamp("open note");
        if self.tabs.iter().any(|t| t.path == path) {
            self.show_tab(&path, window, cx);
            return;
        }
        // Any other file opens as an asset, read only.
        if !vault::is_note(&path) {
            self.open_asset(path, window, cx);
            return;
        }
        // A note kept in iCloud and not on this device yet is read off
        // the window's thread: the read waits for the network.
        if !vault::at_hand(&path) {
            self.await_note(path, window, cx);
            return;
        }
        self.fetching = None;
        // What a rename a moment ago changes in it is in it.
        onyx_core::links::settle(&path);
        match vault::read(&path) {
            Ok(text) => {
                crate::trace::stamp("note read");
                together::settle(vec![path.clone()], cx);
                let note = Note::open(&path, &text, text.clone(), self.set_of(), cx);
                let sub = Self::listen(&note, cx);
                crate::trace::stamp("editor made");
                let title = self.make_title(&path, window, cx);
                crate::trace::stamp("title made");
                self.tabs.push(Tab::new(path.clone(), note, title, sub));
                self.closed_tabs.retain(|c| *c != path);
                self.sort_tabs();
                self.show_tab(&path, window, cx);
                crate::trace::stamp("tab shown");
            }
            Err(e) => {
                self.say(tf("The note could not be read: {why}", &[("why", &e)]), cx);
                cx.notify();
            }
        }
    }

    /// A tab as the launch before left it, in the row and not read: its file is
    /// opened as it is shown (`show_tab`), so a launch waits for none of them,
    /// nor for one that is not on this device.
    fn keep_tab(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if self.tabs.iter().any(|t| t.path == path) {
            return;
        }
        let note = if vault::is_note(&path) { Note::open(&path, "", String::new(), self.set_of(), cx) } else { Note::open_file(&path, self.set_of(), page_ground(cx.theme()), window, cx) };
        let sub = Self::listen(&note, cx);
        let title = self.make_title(&path, window, cx);
        self.tabs.push(Tab { waits: true, ..Tab::new(path, note, title, sub) });
    }

    /// A note whose words are not on this device (`vault::at_hand`) is
    /// asked of iCloud and read on a thread of its own, which waits as
    /// long as the network takes; the window goes on, the note's row lit
    /// with a cloud on it, and the note opens when it has come. Read
    /// where it was pressed, the read held the whole window a second and
    /// more for each note not opened on that device before. A note
    /// pressed after it takes its place: the one asked for last opens.
    fn await_note(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if self.fetching.as_ref() == Some(&path) {
            return;
        }
        self.fetching = Some(path.clone());
        crate::sys::bring(&path);
        let (tx, rx) = futures::channel::oneshot::channel();
        let from = path.clone();
        let reading = std::thread::Builder::new().name("note".into()).spawn(move || {
            let _ = tx.send(vault::read(&from).map(|_| ()).map_err(|e| e.to_string()));
        });
        if reading.is_err() {
            self.fetching = None;
            return;
        }
        cx.spawn_in(window, async move |this, cx| {
            let came = rx.await.unwrap_or_else(|_| Err(String::new()));
            let _ = this.update_in(cx, |s, window, cx| {
                if s.fetching.as_ref() != Some(&path) {
                    return;
                }
                s.fetching = None;
                match came {
                    // Here now: opened as any note at hand is.
                    Ok(()) if vault::at_hand(&path) => s.open_note(path, window, cx),
                    Ok(()) => cx.notify(),
                    Err(e) => {
                        s.say(tf("The note could not be read: {why}", &[("why", &e)]), cx);
                        cx.notify();
                    }
                }
            });
        })
        .detach();
        cx.notify();
    }

    /// The row's order: a folder's tabs together (`Tabs::group`).
    fn sort_tabs(&mut self) {
        let order = Tabs::order(&Tabs::group(&self.tabs.iter().map(|t| t.path.clone()).collect::<Vec<_>>()));
        self.tabs.sort_by_key(|t| order.iter().position(|p| *p == t.path).unwrap_or(usize::MAX));
    }

    /// The order a drag gave the row (`Tabs::drag_tab_to`,
    /// `Tabs::drag_pill_to`), kept and remembered.
    pub(crate) fn reorder_tabs(&mut self, order: &[PathBuf], window: &mut Window, cx: &mut Context<Self>) {
        self.tabs.sort_by_key(|t| order.iter().position(|p| *p == t.path).unwrap_or(usize::MAX));
        self.save_ui(window);
        cx.notify();
    }

    /// The tab shows, its row in the sidebar in sight, and the keyboard is the
    /// window's.
    pub(crate) fn show_tab(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        self.rail_fly_close(cx);
        let Some(ix) = self.tabs.iter().position(|t| t.path == path) else { return };
        if self.search_open {
            self.search_open = false;
            self.forget_search();
        }
        let waited = self.tabs[ix].waits;
        if waited && vault::is_note(path) {
            if !vault::at_hand(path) {
                return self.await_note(path.to_path_buf(), window, cx);
            }
            onyx_core::links::settle(path);
            together::settle(vec![path.to_path_buf()], cx);
        }
        self.fetching = None;
        // The note left is written, as Obsidian writes one its editor leaves.
        if let Some(left) = self.shown.clone().filter(|s| s != path) {
            if crate::sys::one_file() && self.title_holds(&left, window, cx) {
                return;
            }
            self.find_over(window, cx);
            if let Some(ix) = self.tabs.iter().position(|t| t.path == left) {
                self.save_tab(ix, cx);
                self.tabs[ix].fresh = false;
            }
        }
        self.find_open = false;
        let again = self.shown.as_deref() != Some(path);
        self.shown = Some(path.to_path_buf());
        if crate::sys::one_file() {
            self.keep_one(path, window, cx);
        }
        let reads = self.reads();
        if let Some(tab) = self.tabs.iter_mut().find(|t| t.path == path) {
            tab.waits = false;
            // One made and left is read as the others are.
            if again && std::mem::take(&mut tab.fresh) {
                tab.note.set_reading(reads, cx);
            }
        }
        // The tab showing is the file chosen, however it came to show: its
        // row is lit, and the files' keys are for it.
        self.choose(path, cx);
        if !self.restoring {
            self.bring_in_sight(path, window, cx);
        }
        // The note comes up with no caret: the keyboard is the window's
        // until a press in the words asks for it.
        window.focus(&self.focus, cx);
        self.page_forward(window, cx);
        self.save_ui(window);
        cx.notify();
    }

    /// On an iPhone one file is open at a time: the one shown is the one
    /// kept, and every other is let go as a closed tab is, written first
    /// where it has changes, but not kept to be opened again: it was left,
    /// not closed.
    fn keep_one(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        for ix in (0..self.tabs.len()).rev() {
            if self.tabs[ix].path == path {
                continue;
            }
            self.keep_title_at(ix, window, cx);
            if self.tabs.get(ix).is_none_or(|t| t.path == path) {
                continue;
            }
            self.save_tab(ix, cx);
            self.tabs.remove(ix).note.let_go(window, cx);
        }
    }

    /// A tab closed: its note is written when it has changes, and the
    /// next tab shows in its place, or with none left the vault's page.
    /// One that could not be written stays, and is asked about.
    pub(crate) fn close_tab(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_made(path) {
            return self.drop_made(true, window, cx);
        }
        let Some(title) = self.tabs.iter().find(|t| t.path == path).map(|t| t.title.clone()) else { return };
        // A name being typed is kept first; the note's path may move with it.
        if self.title_holds(path, window, cx) {
            return;
        }
        let Some(ix) = self.tabs.iter().position(|t| t.title == title) else { return };
        let path = self.tabs[ix].path.clone();
        if let Err(why) = Self::write_tab(&self.tabs[ix], cx) {
            return self.ask_unwritten(path, why, Leaving::Tab, window, cx);
        }
        self.close_tab_as_it_is(&path, window, cx);
    }

    /// A tab closed with nothing more written.
    fn close_tab_as_it_is(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ix) = self.tabs.iter().position(|t| t.path == path) else { return };
        self.tabs.remove(ix).note.let_go(window, cx);
        self.closed_tabs.retain(|c| c != path);
        self.closed_tabs.push(path.to_path_buf());
        // Where tabs stay open, only a note still open; where one file is
        // open at a time, the note it let go.
        let from = self.opened_from.remove(path).filter(|n| n.exists() && (crate::sys::one_file() || self.tabs.iter().any(|t| t.path == *n)));
        if self.shown.as_deref() == Some(path) {
            self.shown = None;
            // An asset opened from a note gives way to that note, opened
            // again where it was let go (one file at a time).
            if let Some(note) = from {
                self.open_note(note, window, cx);
                self.save_ui(window);
                cx.notify();
                return;
            }
            match self.tabs.get(ix.min(self.tabs.len().saturating_sub(1))).map(|t| t.path.clone()) {
                Some(next) => self.show_tab(&next, window, cx),
                // The note stays the file chosen, its row lit, so the files'
                // keys still act on it. The source and Emaki are switches of
                // the person's: they stay as they were for the next note.
                None => {
                    self.choose(path, cx);
                    window.focus(&self.focus, cx);
                }
            }
        }
        self.save_ui(window);
        cx.notify();
    }

    /// A tab let go without a write: its file is gone, or on its way to
    /// the trash with what was written already.
    fn drop_tab(&mut self, path: &Path, cx: &mut Context<Self>) {
        let Some(ix) = self.tabs.iter().position(|t| t.path == path) else { return };
        self.tabs.remove(ix);
        if self.shown.as_deref() == Some(path) {
            self.shown = self.tabs.get(ix.min(self.tabs.len().saturating_sub(1))).map(|t| t.path.clone());
        }
        cx.notify();
    }

    /// ⌘W: the tab showing closes; on the vault's page with tabs still
    /// open, the page gives way to the tab shown last, or the row's last;
    /// on the page with none, the window closes.
    fn close_nearest(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.shown.clone() {
            Some(path) => self.close_tab(&path, window, cx),
            None if !self.tabs.is_empty() => self.show_back(window, cx),
            None => {
                self.save_all(cx);
                self.save_ui(window);
                window.remove_window();
            }
        }
    }

    /// ⌘⇧T: the tab closed last is open again and showing, and at each
    /// further press the one closed before it in this vault. One whose note is gone
    /// since, or that is open again, is passed over.
    pub(crate) fn reopen_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(root) = self.vault_root().map(Path::to_path_buf) else { return };
        while let Some(ix) = self.closed_tabs.iter().rposition(|p| p.starts_with(&root)) {
            let path = self.closed_tabs.remove(ix);
            if !self.tabs.iter().any(|t| t.path == path) && path.is_file() {
                self.open_note(path, window, cx);
                return;
            }
        }
    }

    /// ⌘1 to ⌘9: that tab in the row's order, or the last when there
    /// are fewer.
    fn go_tab(&mut self, n: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(tab) = self.tabs.get(n.saturating_sub(1).min(self.tabs.len().saturating_sub(1))) else { return };
        let path = tab.path.clone();
        self.show_tab(&path, window, cx);
    }

    /// ⌃⇥ and ⌘⇧], and with ⇧ or [ the other way: the tab beside the one
    /// showing in the row, round from its end to its start. From the vault's
    /// page it is the row's first, or its last.
    fn step_tab(&mut self, by: isize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(to) = beside(self.shown_index(), self.tabs.len(), by) {
            let path = self.tabs[to].path.clone();
            self.show_tab(&path, window, cx);
        }
    }

    /// A note's text changed: it has what the disk has not, and is written
    /// two seconds on (`Note::changed`).
    fn note_changed(&mut self, path: &Path, cx: &mut Context<Self>) {
        self.mark_changed(path, cx);
        cx.notify();
    }

    /// A tab's note has changes, to be written in its turn.
    fn mark_changed(&mut self, path: &Path, cx: &mut Context<Self>) {
        if let Some(note) = self.note_at(path) {
            // Found again by its note, which a rename meanwhile keeps.
            note.changed(cx, |s, note, cx| {
                if let Some(ix) = s.tabs.iter().position(|t| t.note == note) {
                    s.save_tab(ix, cx);
                }
            });
        }
    }

    /// One tab's note written now, when it has changes.
    fn save_tab(&mut self, ix: usize, cx: &mut Context<Self>) {
        if let Some(Err(why)) = self.tabs.get(ix).map(|tab| Self::write_tab(tab, cx)) {
            self.say(tf("The note could not be written: {why}", &[("why", &why)]), cx);
        }
    }

    fn write_tab(tab: &Tab, cx: &mut Context<Self>) -> Result<(), String> {
        tab.note.write(cx).map(|_| ())
    }

    /// Every note with changes written: as the window is left for another
    /// app, before the vault closes or changes, when the window closes, at
    /// quit.
    pub(crate) fn save_all(&mut self, cx: &mut Context<Self>) {
        for ix in 0..self.tabs.len() {
            self.save_tab(ix, cx);
        }
        // One put by has changes only where its write failed.
        for tab in &self.parked {
            let _ = Self::write_tab(tab, cx);
        }
    }

    /// Whether the window may go, or the app with it: every note is written,
    /// and one that could not be is asked about while its words are still
    /// here.
    pub(crate) fn may_go(&mut self, app: bool, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.save_ui_now(window);
        let mut failed = None;
        for tab in self.tabs.iter().chain(&self.parked) {
            if let Err(why) = Self::write_tab(tab, cx) {
                failed.get_or_insert((tab.path.clone(), why));
            }
        }
        let Some((path, why)) = failed.or_else(|| crate::menubar::unwritten(cx).filter(|_| app)) else { return true };
        self.ask_unwritten(path, why, if app { Leaving::App } else { Leaving::Window }, window, cx);
        false
    }

    fn ask_unwritten(&mut self, path: PathBuf, why: String, then: Leaving, window: &mut Window, cx: &mut Context<Self>) {
        if self.has_note(&path) {
            self.show_tab(&path, window, cx);
        }
        self.unwritten = Some(Unwritten { path, why, then });
        window.focus(&self.delete_focus, cx);
        cx.notify();
    }

    fn keep_unwritten(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.unwritten = None;
        self.focus_editor_or_shell(window, cx);
        cx.notify();
    }

    /// The words are let go of, and what was asked to close closes.
    fn leave_unwritten(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(asked) = self.unwritten.take() else { return };
        for tab in self.tabs.iter().chain(&self.parked).filter(|t| asked.then != Leaving::Tab || t.path == asked.path) {
            tab.note.no_changes(cx);
        }
        match asked.then {
            Leaving::Tab => {
                self.close_tab_as_it_is(&asked.path, window, cx);
                self.focus_editor_or_shell(window, cx);
            }
            Leaving::Window => window.remove_window(),
            Leaving::App => {
                crate::menubar::leave_unwritten(cx);
                cx.quit();
            }
        }
        cx.notify();
    }

    /// The question about a note that could not be written: which, why, and
    /// whether it goes all the same.
    fn render_unwritten(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let asked = self.unwritten.as_ref()?;
        let theme = cx.theme().clone();
        let title = tf("“{name}” could not be written.", &[("name", &vault::title(&asked.path))]);
        let go = if asked.then == Leaving::App { t("Quit Without Saving") } else { t("Close Without Saving") };
        let body = vec![
            div().track_focus(&self.delete_focus).text_size(px(hand(13.))).text_color(theme.muted_foreground).child(crate::sys::why(asked.why.clone())).into_any_element(),
            h_flex()
                .flex_wrap()
                .gap(px(8.))
                .justify_end()
                .child(small_pill("unwritten-cancel", "icons/close.svg", t("Cancel"), Press::Quiet, false, &theme).on_click(cx.listener(|this, _, window, cx| this.keep_unwritten(window, cx))))
                .child(small_pill("unwritten-go", "icons/trash.svg", go, Press::Danger, false, &theme).on_click(cx.listener(|this, _, window, cx| this.leave_unwritten(window, cx))))
                .into_any_element(),
        ];
        Some(self.render_sheet("unwritten-sheet", title.into(), body, t("Esc to cancel").into(), Self::keep_unwritten, cx))
    }

    // -- the menu bar note (`menubar.rs`) ---------------------------------------

    /// Whether a note is open here in a tab, which then writes it.
    pub(crate) fn has_note(&self, path: &Path) -> bool {
        self.note_at(path).is_some()
    }

    /// A file renamed from a bar in the menu bar note: as one here is, its
    /// links followed through the vault, at the next drawing.
    pub(crate) fn ask_rename(&mut self, file: PathBuf, name: String, cx: &mut Context<Self>) {
        self.pending_rename = Some((file, name));
        cx.notify();
    }

    /// A file renamed or moved in the file browser: its tab here, and all
    /// else that knows it by its path, follow at the next frame.
    #[cfg(not(target_os = "ios"))]
    pub(crate) fn moved_elsewhere(&mut self, moves: &[(PathBuf, PathBuf)], cx: &mut Context<Self>) {
        self.pending_moves.extend_from_slice(moves);
        cx.notify();
    }

    /// Open in Onyx, from the menu bar note: the note's vault open here
    /// (the one open when it holds the note), the note in a tab, and a link
    /// of it followed when one was pressed.
    pub(crate) fn show_from_menu(&mut self, path: PathBuf, link: Option<crate::menubar::Link>, window: &mut Window, cx: &mut Context<Self>) {
        let inside = self.vault_root().is_some_and(|r| path.starts_with(r));
        if !inside {
            if let Some(root) = crate::menubar::vault_of(&path) {
                self.switch_vault(root, window, cx);
            }
        }
        self.open_note(path, window, cx);
        match link {
            Some(crate::menubar::Link::Note(name)) => self.open_wikilink(&name, cx),
            Some(crate::menubar::Link::File(what, file)) => self.asset_pick(&what, file, window, cx),
            Some(crate::menubar::Link::Export) => {
                if let Some(p) = self.shown.clone() {
                    self.open_export(p, window, cx);
                }
            }
            Some(crate::menubar::Link::Print) => {
                if let Some(p) = self.shown.clone() {
                    self.print_note(p, window, cx);
                }
            }
            None => {}
        }
        window.activate_window();
        cx.notify();
    }

    /// A new note in `dir`, by the first free "Untitled", its name in its
    /// row to be written over (`start_making`).
    fn new_note_in(&mut self, dir: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let name = vault::free_stem(&dir, t("Untitled"), false);
        self.start_making(dir, false, name, window, cx);
    }

    fn new_folder_in(&mut self, dir: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let name = vault::free_stem(&dir, t("New folder"), true);
        self.start_making(dir, true, name, window, cx);
    }

    /// Begun under that name, a note open in its tab, and the name chosen in its
    /// row to be written over: its folder opened, the sidebar shown on the notes,
    /// and the row kept in sight. Nothing is on the disk until the name is kept
    /// (`making.rs`).
    fn start_making(&mut self, dir: PathBuf, folder: bool, name: String, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(root) = self.vault_root().filter(|r| together::locked(r)) {
            return self.say_quietly(tf("{name} is read only: its owner lets you read it.", &[("name", &library::vault_name(root))]), "icons/lock.svg", cx);
        }
        // Asked for beside the search's field: what is made is written in now.
        if self.search_open {
            self.search_open = false;
            self.forget_search();
        }
        // A name still being written is kept, and what it is of may be the
        // folder, by its new name; one let go is no folder to put it in.
        let mut dir = dir;
        let of = self.making.as_ref().map(|m| m.path.clone()).or_else(|| self.rename.clone());
        if let Some(of) = of {
            let inside = dir.strip_prefix(&of).map(Path::to_path_buf);
            let name = vault::as_name(&self.rename_input.read(cx).value()).unwrap_or_default();
            if !self.finish_rename(false, window, cx) {
                return;
            }
            if let (false, Ok(inside)) = (dir.is_dir(), inside) {
                dir = of.with_file_name(name).join(inside);
            }
            while !dir.is_dir() && dir.pop() {}
        }
        self.rename = None;
        // The one just kept may have taken the name.
        let name = vault::free_stem(&dir, &name, folder);
        let was = self.was(window, cx);
        // Asked for on the vault's page (`Home::here`), a folder is named in its
        // row there, and under a finger a note, which opens, in its title.
        let here = std::mem::take(&mut self.hand.here);
        if self.hand_home() && !(self.compact && self.sidebar_open) && if folder { here } else { cfg!(target_os = "ios") } {
            // In a folder whose page is not the one showing: its page first.
            let page = Some(dir.clone()).filter(|d| self.vault_root() != Some(d.as_path()));
            if folder && self.home.folder() != page {
                self.home.go(page);
            }
            if folder {
                self.home.turn_to(contents::Tab::Folders);
            }
            self.begin_making(&dir, &name, folder, if folder { NameAt::Page } else { NameAt::Title }, was, window, cx);
            cx.on_next_frame(window, |this, _, cx| {
                this.hand_keep_name();
                cx.notify();
            });
            return;
        }
        if let Some(v) = self.vault.as_mut() {
            let mut up = Some(dir.as_path());
            while let Some(d) = up.filter(|d| d.starts_with(&v.tree.path) && *d != v.tree.path.as_path()) {
                v.unfolded.insert(d.to_path_buf());
                up = d.parent();
            }
        }
        self.set_side_view(SideView::Notes, window, cx);
        if !self.sidebar_open {
            self.toggle_sidebar(window, cx);
        }
        self.begin_making(&dir, &name, folder, NameAt::Row, was, window, cx);
    }


    /// Where a new note goes: the open note's folder, else the vault; an
    /// asset's folder is the vault's own, not a place for notes.
    fn new_note_dir(&self) -> Option<PathBuf> {
        let root = self.vault_root()?;
        // From the vault's page, the folder its page shows.
        let page = self.home.folder().filter(|d| self.shown.is_none() && d.is_dir() && !d.starts_with(vault::own(root)));
        Some(self.shown.as_ref().filter(|n| vault::is_note(n)).and_then(|n| n.parent()).map(Path::to_path_buf).or(page).unwrap_or_else(|| root.to_path_buf()))
    }

    /// A link out of the app, to the system. A probe says it and opens
    /// nothing: a copy under a script stays in its window.
    fn open_outside(&mut self, target: &str, cx: &mut Context<Self>) {
        // An iPhone's and an iPad's viewer for a file is in the window.
        let here = cfg!(target_os = "ios") && !target.contains("://") && !target.starts_with("mailto:");
        if std::env::var_os("ONYX_GO").is_some() && !here {
            eprintln!("open {target}");
        } else if let Err(why) = crate::sys::open_or_say(target) {
            self.say(why, cx);
        }
    }


    /// A file a link leads to: a note, or a file of the vault in a tab of its
    /// own; any other in the app the system has for it.
    fn open_named(&mut self, file: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let ours = self.vault_root().is_some_and(|r| file.starts_with(r));
        if ours || vault::is_note(&file) {
            self.open_note(file, window, cx);
        } else {
            self.open_outside(&file.to_string_lossy(), cx);
        }
    }

    /// A choice of `page_entries` or `note_choices`, for the note showing.
    /// False for one that is a file's.
    fn page_pick(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(note) = self.shown_file().filter(Note::is_note) else { return false };
        match (id, crate::insert::kind(id)) {
            (_, Some(kind)) => crate::insert::bring(note, kind, window, cx),
            ("page-export", _) => note.export(cx),
            ("page-print", _) => note.print(cx),
            #[cfg(target_os = "ios")]
            ("insert", _) => self.insert_at_caret(cx),
            _ => return false,
        }
        true
    }

    /// Whether something a note opened stands over the window.
    fn note_over(&self, _window: &Window) -> bool {
        note::covers(_window)
    }

    /// A `[[note]]` link: the note it names, or a new note of that name
    /// in the vault's folder, as Obsidian makes one.
    fn open_wikilink(&mut self, name: &str, cx: &mut Context<Self>) {
        let Some(root) = self.vault_root().map(Path::to_path_buf) else { return };
        let from = self.shown.clone().unwrap_or_else(|| root.clone());
        // `[[plan.pdf]]`: a file that is not a note opens with the system's app.
        let stem = name.split(['#', '|']).next().unwrap_or(name).trim();
        if Path::new(stem).extension().is_some_and(|_| !vault::is_note(Path::new(stem))) {
            if let Some(file) = vault::find_file(Some(&root), &from, stem) {
                self.open_outside(&file.to_string_lossy(), cx);
                return;
            }
        }
        let found = vault::resolve_link(&root, &from, name);
        let made = found.is_none();
        let Some(path) = found.or_else(|| vault::new_linked(&root, stem).ok()) else { return };
        let weak = cx.entity().downgrade();
        cx.defer(move |cx| {
            let _ = cx.active_window().map(|w| {
                w.update(cx, |_, window, cx| {
                    let _ = weak.update(cx, |s, cx| {
                        s.reread_tree(cx);
                        s.open_note(path.clone(), window, cx);
                        // One made is to be written in, and shows where it was put.
                        if made {
                            s.write_in_made(&path, cx);
                            if !s.compact && !s.sidebar_open {
                                s.toggle_sidebar(window, cx);
                            }
                        }
                    });
                })
            });
        });
    }

    pub(crate) fn say(&mut self, words: String, cx: &mut Context<Self>) {
        self.notice_of(Notice::bad(words), cx);
    }

    /// News that is no failure, quiet, with its icon before it.
    pub(crate) fn say_quietly(&mut self, words: String, icon: &'static str, cx: &mut Context<Self>) {
        self.notice_of(Notice::quiet(words, icon), cx);
    }

    /// What was asked for is done: a quiet line, and a press on it shows
    /// the file.
    #[cfg_attr(target_os = "ios", allow(dead_code))]
    pub(crate) fn say_done(&mut self, words: String, file: PathBuf, cx: &mut Context<Self>) {
        self.notice_of(Notice { done: Some(file), ..Notice::bad(words) }, cx);
    }

    fn notice_of(&mut self, notice: Notice, cx: &mut Context<Self>) {
        // A question gives its place to news, and comes back after it, and so
        // does one to another question.
        if let Some(asked) = self.notice.take_if(|n| n.ask.is_some() && n.ask != notice.ask) {
            // An Undo is of the moment, and is not asked again.
            self.asking = Some(asked).filter(|n| !matches!(n.ask, Some(Ask::Undo(_))));
        } else if notice.ask.is_some() {
            self.asking.take_if(|n| n.ask == notice.ask);
        }
        self.last_notice = Some(notice.clone());
        self.notice = Some(notice);
        self.notice_goes(cx);
        cx.notify();
    }

    /// The notice showing goes once its time is up.
    fn notice_goes(&mut self, cx: &mut Context<Self>) {
        let Some(stands) = self.notice.as_ref().filter(|n| !n.wait).and_then(Notice::stands) else { return };
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(stands).await;
            let _ = this.update(cx, |s, cx| {
                if s.notice.as_ref().is_some_and(|n| !n.wait && n.stands().is_some_and(|stands| n.at.elapsed() >= stands)) {
                    if s.notice.take().is_some_and(|n| n.ask == Some(Ask::Links)) {
                        s.links_let_be(cx);
                    }
                    s.asked_again(cx);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// The question that gave its place comes back, its time begun anew.
    fn asked_again(&mut self, cx: &mut Context<Self>) {
        if let Some(asked) = self.asking.take() {
            self.notice_of(Notice { at: Instant::now(), ..asked }, cx);
        }
    }

    /// The line under the strip put away before its time.
    #[cfg(target_os = "ios")]
    pub(crate) fn hush(&mut self, cx: &mut Context<Self>) {
        self.notice = None;
        cx.notify();
    }

    /// Where an iPad's share sheet points: More's button, or where the
    /// finger chose Share on a row's or a tab's menu.
    #[cfg(target_os = "ios")]
    pub(crate) fn share_from(&self, window: &Window) -> Bounds<Pixels> {
        let more = self.menus.gone.as_ref().is_some_and(|(m, _)| m.what == "more");
        let at = self.anchors.borrow().get("strip-more").copied().filter(|_| more);
        at.unwrap_or_else(|| Bounds { origin: window.mouse_position(), size: size(px(1.), px(1.)) })
    }

    // -- renaming and the menus -------------------------------------------------

    /// A rename asked `at` a place: its name in a field there, selected
    /// whole. At the note's title it is the title's own field.
    fn start_rename(&mut self, path: PathBuf, at: NameAt, window: &mut Window, cx: &mut Context<Self>) {
        // One still being written is kept first, or stays to be mended.
        if (self.making.is_some() || self.rename.as_ref().is_some_and(|p| *p != path)) && !self.finish_rename(false, window, cx) {
            return;
        }
        self.write_name(path, at, window, cx);
    }

    /// The field over that name, all of it chosen, with the keyboard in it.
    fn write_name(&mut self, path: PathBuf, at: NameAt, window: &mut Window, cx: &mut Context<Self>) {
        if at == NameAt::Title {
            if let Some(field) = self.tabs.iter().find(|t| t.path == path).map(|t| t.title.clone()) {
                window.focus(&field.read(cx).focus_handle(cx), cx);
                field.update(cx, |f, cx| f.select_all(window, cx));
                cx.notify();
                return;
            }
        }
        // A file's name stands there with its extension, which stays there and
        // is not chosen.
        let stem = vault::title(&path);
        let folder = path.is_dir() || self.making.as_ref().is_some_and(|m| m.path == path && m.kind != making::Kind::Note);
        let name = if folder { library::vault_name(&path) } else { Self::tab_title(&path) };
        let chosen = if folder { name.len() } else { stem.len() };
        self.rename = Some(path);
        self.rename_refused = false;
        self.rename_at = if at == NameAt::Title { NameAt::Row } else { at };
        // A page's title is in the words' faces.
        let faced = match self.rename_at {
            NameAt::Vault => true,
            NameAt::Page => self.rename == self.home.folder() || self.names_on_piles(),
            _ => false,
        };
        self.rename_input.update(cx, |i, cx| {
            i.set_split_runs(faced.then(|| Rc::new(crate::fonts::split_for_fields) as Rc<_>));
            i.set_value(name.clone(), window, cx);
            if chosen < name.len() {
                // The caret at the start, so a long name is seen from there.
                i.set_selected_range_with_direction(0..chosen, true, cx);
            } else {
                i.select_all(window, cx);
            }
        });
        if at == NameAt::List {
            self.list_vaults_again(cx);
        }
        window.focus(&self.rename_input.read(cx).focus_handle(cx), cx);
        cx.notify();
    }

    /// The name in the field kept. `refocus`: ↩, and the keyboard goes
    /// back where it was. A name refused keeps the field with what was typed
    /// in it, whether by ↩ or by a press somewhere else: false then, and what
    /// asked waits. Esc lets it go.
    fn finish_rename(&mut self, refocus: bool, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.making.is_some() {
            return if refocus { self.keep_made(true, window, cx) } else { self.leave_made(window, cx) };
        }
        let Some(path) = self.rename.take() else { return true };
        let name = self.rename_input.read(cx).value().to_string();
        // Nothing typed is nothing lost: the name it had stays.
        let left = !refocus && (name.trim().is_empty() || !path.exists());
        let done = if left {
            true
        } else if self.vault_root() == Some(path.as_path()) {
            self.rename_vault(&name, window, cx)
        } else if self.rename_at == NameAt::Sheet || library::vaults_here(self.container().as_deref()).contains(&path) {
            self.rename_other_vault(&path, &name, cx)
        } else {
            self.rename_entry(&path, &name, window, cx)
        };
        if !done {
            self.rename = Some(path);
            if self.rename_at == NameAt::List {
                self.rename_refused = true;
                self.list_vaults_again(cx);
            }
        } else {
            // The list stays, with the name it has now; a press beside it has
            // put it away already.
            if self.rename_at == NameAt::List && self.menus.lists("vaults") {
                self.list_vaults_again(cx);
            }
            if refocus {
                self.focus_editor_or_shell(window, cx);
            }
        }
        cx.notify();
        done
    }

    /// An entry takes a new name, and everything that knows it by its
    /// path follows: an open note, one inside a renamed folder, and what
    /// is remembered of them. False when the name could not be used,
    /// which is said.
    fn rename_entry(&mut self, path: &Path, name: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        match self.rename_quietly(path, name, window, cx) {
            Ok(to) => {
                if to != path {
                    crate::file_undo::record(crate::file_undo::Kind::Renamed, vec![(path.to_path_buf(), to)], cx);
                }
                true
            }
            Err(e) => {
                self.say(name_refused(path, name, &e), cx);
                false
            }
        }
    }

    /// The rename itself, and every link that led there (`links`), with
    /// nothing written down of it: what ⌘Z and ⌘⇧Z run, and `rename_entry`.
    pub(crate) fn rename_quietly(&mut self, path: &Path, name: &str, window: &mut Window, cx: &mut Context<Self>) -> std::io::Result<PathBuf> {
        let asset = self.is_asset(path);
        let to = if asset { vault::asset_renamed(path, name) } else { vault::renamed(path, name) }?;
        if to != path {
            self.carry(&[(path.to_path_buf(), to.clone())], window, cx)?;
        }
        if asset {
            self.reread_assets(cx);
        }
        Ok(to)
    }

    /// Whether a name is being written somewhere: a new vault's, a new note's
    /// or folder's, or one changed where it stands.
    pub(crate) fn naming(&self) -> bool {
        self.rename.is_some() || self.making.is_some()
    }

    /// The name being written let go, whatever it is of, as Esc does: by the
    /// button a finger has for it.
    pub(crate) fn cancel_naming(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.cancel_rename(window, cx);
    }

    fn cancel_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.making.is_some() {
            return self.drop_made(true, window, cx);
        }
        self.rename = None;
        if self.rename_at == NameAt::List && self.menus.lists("vaults") {
            self.list_vaults_again(cx);
        }
        self.focus_editor_or_shell(window, cx);
        cx.notify();
    }

    pub(crate) fn focus_editor_or_shell(&self, window: &mut Window, cx: &mut Context<Self>) {
        // On an iPhone and an iPad the keyboard in a note's words brings
        // the keys up over the page: it goes back there only when it was
        // there before what is closing came (`note_keys`), and never
        // under a compact window's drawer.
        let away = cfg!(target_os = "ios") && (!self.note_keys || (self.compact && self.sidebar_open));
        match self.shown_file().filter(|_| !away) {
            Some(note) => note.focus(window, cx),
            None => window.focus(&self.focus, cx),
        }
    }

    /// From a menu: the files have the keyboard then, so ⌘Z is theirs.
    fn trash(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.remove(vec![path], window, cx);
        self.keys_to_files(window, cx);
    }

    /// A note's or a folder's menu, one menu wherever it is opened: its
    /// row, its tab. In the order every menu here keeps: what changes the
    /// thing's name, what copies it, what opens or shows it, what closes
    /// it, and what cannot be taken back last, a line of its own.
    fn entry_menu(&self, path: &Path, cx: &App) -> Vec<Entry> {
        let cover = crate::folder_look::cover_choice(self.vault_root(), path, cx);
        let copies = |into: &mut Vec<Entry>| {
            into.push(Entry::choice("copy-path", "icons/link.svg", t("Copy Path")));
            into.push(Entry::choice("copy-rel", "icons/link.svg", t("Copy Relative Path")));
        };
        let mut items = vec![Entry::choice("rename", "icons/pencil-simple.svg", t("Rename"))];
        if path.is_dir() || vault::is_note(path) {
            items.push(Entry::choice("move", "icons/arrow-bar-to-right.svg", t("Move to Folder…")));
        }
        items.push(Entry::Rule);
        if path.is_dir() {
            items.push(Entry::choice("new-note", "icons/file-plus.svg", t("New Note")));
            items.push(Entry::choice("new-folder", "icons/folder-plus.svg", t("New Folder")));
            items.push(Entry::choice("folder-look", "icons/palette.svg", t("Icon and Color…")));
            items.push(cover);
            items.push(Entry::Rule);
            copies(&mut items);
            items.push(Entry::Rule);
            items.push(Entry::choice("open-finder", "icons/folder-open.svg", t(crate::sys::OPEN_FOLDER_LABEL)));
        } else {
            copies(&mut items);
            items.push(Entry::Rule);
            if self.shown.as_deref() != Some(path) {
                items.push(Entry::choice("open", "icons/external-link.svg", t("Open")));
            }
            if !vault::is_note(path) {
                items.push(Entry::choice("open-app", "icons/external-link.svg", t("Open with Default App")));
            }
            items.push(Entry::choice("reveal", "icons/folder-open.svg", t(crate::sys::REVEAL_LABEL)));
            if vault::is_note(path) {
                items.push(Entry::choice("export-pdf", "icons/file-export.svg", t("Export…")));
            }
            items.push(cover);
            items.push(Entry::choice("share", "icons/share.svg", t("Share…")));
            if self.tabs.iter().any(|t| t.path == path) {
                items.push(Entry::Rule);
                // One file at a time on an iPhone, with no tabs to name.
                items.push(Entry::choice("close-tab", "icons/close.svg", t(if crate::sys::one_file() { crate::i18n::phrase("Close") } else { crate::i18n::phrase("Close Tab") })));
                if self.tabs.len() > 1 {
                    items.push(Entry::choice("close-others", "icons/circle-x.svg", t("Close Other Tabs")));
                }
            }
        }
        items.push(Entry::Rule);
        items.push(Entry::choice("trash", "icons/trash.svg", t("Move to Trash")));
        items
    }

    /// A vault's menu (`library::vault_menu`), the same wherever it is
    /// opened; `from` is where its name is written for Rename.
    pub(crate) fn show_vault_menu(&mut self, root: PathBuf, from: NameAt, at: Point<Pixels>, cx: &mut Context<Self>) {
        self.pressed = Some(root);
        self.menu_at = from;
        let mut entries = library::vault_menu(self.pressed.as_deref());
        // Files left loose here are moved when it is asked after all.
        if self.intake.loose > 0 && self.vault_root() == self.pressed.as_deref() {
            entries.splice(2..2, [Entry::Rule, Entry::choice("tidy", "icons/image.svg", t("Move Files to Assets"))]);
        }
        match self.pressed.as_deref().filter(|_| from == NameAt::List) {
            Some(root) => self.menus.show_over(&root.to_string_lossy(), "vault", at, entries),
            None => self.menus.show("vault", at, entries),
        }
        cx.notify();
    }

    /// The menu of a note or a folder, at the pointer.
    pub(crate) fn show_entry_menu(&mut self, path: PathBuf, at: Point<Pixels>, cx: &mut Context<Self>) {
        self.show_entry_menu_led(path, at, Vec::new(), cx);
    }

    /// The same, `lead` over its choices: an iPhone's More has Insert's
    /// there.
    fn show_entry_menu_led(&mut self, path: PathBuf, at: Point<Pixels>, lead: Vec<Entry>, cx: &mut Context<Self>) {
        // A right click on one of several chosen is their menu; on any
        // other row it chooses that row alone.
        if self.choice.marked.len() > 1 && self.choice.marked.contains(&path) {
            return self.show_marked_menu(at, cx);
        }
        if !self.choice.marked.is_empty() {
            self.choice.marked = vec![path.clone()];
            self.choice.anchor = Some(path.clone());
            self.choice.cursor = Some(path.clone());
        }
        let mut entries = lead;
        entries.extend(self.entry_menu(&path, cx));
        self.pressed = Some(path);
        self.menus.show("entry", at, entries);
        cx.notify();
    }

    /// The vault's own menu, in the tree's empty room.
    fn show_vault_room_menu(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(root) = self.vault_root().map(Path::to_path_buf) else { return };
        let entries = vec![
            Entry::choice("new-note", "icons/file-plus.svg", t("New Note")),
            Entry::choice("new-folder", "icons/folder-plus.svg", t("New Folder")),
            Entry::Rule,
            Entry::choice("copy-path", "icons/link.svg", t("Copy Path")),
            Entry::Rule,
            Entry::choice("open-finder", "icons/folder-open.svg", t(crate::sys::OPEN_FOLDER_LABEL)),
            Entry::Rule,
            Entry::choice("collapse", "icons/fold.svg", t("Collapse All Folders")),
        ];
        self.pressed = Some(root);
        self.menus.show("entry", at, entries);
        cx.notify();
    }

    /// A folder's handle on the tabs' row: where it is, and its tabs.
    pub(crate) fn show_pill_menu(&mut self, folder: PathBuf, at: Point<Pixels>, cx: &mut Context<Self>) {
        let entries = vec![
            Entry::choice("copy-path", "icons/link.svg", t("Copy Path")),
            Entry::choice("copy-rel", "icons/link.svg", t("Copy Relative Path")),
            Entry::Rule,
            Entry::choice("open-finder", "icons/folder-open.svg", t(crate::sys::OPEN_FOLDER_LABEL)),
            Entry::Rule,
            Entry::choice("close-folder", "icons/circle-x.svg", t("Close Tabs")),
        ];
        self.pressed = Some(folder);
        self.menus.show("entry", at, entries);
        cx.notify();
    }

    /// The path over the page.
    fn show_path_menu(&mut self, target: PathBuf, at: Point<Pixels>, cx: &mut Context<Self>) {
        let entries = self.path_menu(&target);
        self.pressed = Some(target);
        self.menus.show("entry", at, entries);
        cx.notify();
    }

    fn path_menu(&self, target: &Path) -> Vec<Entry> {
        let mut entries = vec![Entry::choice("copy-path", "icons/link.svg", t("Copy Path"))];
        if self.shown.is_some() && self.vault_root() != Some(target) {
            entries.push(Entry::choice("copy-rel", "icons/link.svg", t("Copy Relative Path")));
        }
        entries.push(Entry::Rule);
        entries.push(if target.is_dir() { Entry::choice("open-finder", "icons/folder-open.svg", t(crate::sys::OPEN_FOLDER_LABEL)) } else { Entry::choice("reveal", "icons/folder-open.svg", t(crate::sys::REVEAL_LABEL)) });
        entries
    }

    /// A note found in the search.
    fn show_found_menu(&mut self, path: PathBuf, at: Point<Pixels>, cx: &mut Context<Self>) {
        let entries = vec![
            Entry::choice("copy-path", "icons/link.svg", t("Copy Path")),
            Entry::choice("copy-rel", "icons/link.svg", t("Copy Relative Path")),
            Entry::Rule,
            Entry::choice("open", "icons/external-link.svg", t("Open")),
            Entry::choice("reveal", "icons/folder-open.svg", t(crate::sys::REVEAL_LABEL)),
        ];
        self.pressed = Some(path);
        self.menus.show("found", at, entries);
        cx.notify();
    }


    /// What the settings ask of a note's writing.
    pub(crate) fn writing_aids(&self) -> Aids {
        Aids::of(&self.cfg.editor)
    }

    /// The check's settings or the words settled changed: every note hears.
    pub(crate) fn push_writing(&mut self, cx: &mut Context<Self>) {
        let writing = self.writing_aids();
        // With no note open too.
        note::settle(&self.look, &writing, cx);
        for tab in self.tabs.iter().chain(&self.parked).filter(|t| t.note.is_note()) {
            tab.note.set_writing(&writing, cx);
        }
    }



    /// A text field's menu, handed to the field for its right click. The
    /// field calls this from inside its own update, where it cannot be
    /// read, so the menu is made a moment later.
    pub(crate) fn input_menu<M: gpui_base::input::InputModeKind>(input: &Entity<gpui_base::input::InputBaseState<M>>, what: &'static str, cx: &mut Context<Self>) -> impl Fn(Point<Pixels>, &mut Window, &mut App) + 'static {
        let (this, input) = (cx.entity().downgrade(), input.clone());
        move |at, window, cx| {
            let (this, input) = (this.clone(), input.clone());
            window.defer(cx, move |_, cx| {
                let (selection, focus) = {
                    let state = input.read(cx);
                    (!state.selected_range().is_empty(), gpui::Focusable::focus_handle(state, cx))
                };
                let clipboard = cx.clipboard_kinds().text;
                let _ = this.update(cx, |this, cx| {
                    this.menu_focus = Some(focus);
                    this.menus.show(what, at, crate::menu::edit_entries(selection, clipboard, false));
                    cx.notify();
                });
            });
        }
    }

    /// Every folder of the vault shut.
    fn expand_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(v) = self.vault.as_mut() {
            let mut all = Vec::new();
            library::folders_of(&v.tree, &mut all);
            v.unfolded.extend(all);
        }
        self.save_ui(window);
        cx.notify();
    }

    fn collapse_all(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(v) = self.vault.as_mut() {
            v.unfolded.clear();
        }
        self.save_ui(window);
        cx.notify();
    }

    fn copy_text(text: impl Into<String>, cx: &mut Context<Self>) {
        crate::widgets::to_clipboard(text, cx);
    }

    fn menu_pick(&mut self, what: &'static str, id: SharedString, window: &mut Window, cx: &mut Context<Self>) {
        // A right press on a vault in the list, or Esc in its name there: the
        // list stays.
        if what == crate::menu::ROW {
            return if id.is_empty() { self.cancel_rename(window, cx) } else { self.show_vault_menu(PathBuf::from(id.as_ref()), NameAt::List, window.mouse_position(), cx) };
        }
        let pressed = self.pressed.take();
        self.menus.close(cx);
        // What opens something of its own takes the list with it.
        if what == "vault" && !matches!(id.as_ref(), "rename" | "copy-path") && self.menus.lists("vaults") {
            self.menus.close(cx);
        }
        // More is the file's menu with its place over it.
        let what = if what == "more" { "entry" } else { what };
        match (what, id.as_ref()) {
            ("tools", id) => self.tool_pick(id, window, cx),
            ("entry", "open-app") => {
                if let Some(p) = pressed {
                    self.open_outside(&p.to_string_lossy(), cx);
                }
            }
            // Insert's menu, and its choices over an iPhone's More.
            ("insert" | "entry", id) if crate::insert::kind(id).is_some() => {
                if let (Some(kind), Some(note)) = (crate::insert::kind(id), self.shown_file()) {
                    crate::insert::bring(note, kind, window, cx);
                }
            }
            ("marked", id) => self.marked_pick(id, window, cx),
            ("asset", id) => {
                if let Some(p) = pressed {
                    self.asset_pick(id, p, window, cx);
                }
            }
            ("entry", "open") => {
                if let Some(p) = pressed {
                    self.open_note(p, window, cx);
                }
            }
            ("entry", "folder-look") => {
                if let Some(p) = pressed {
                    self.open_folder_look(p, window, cx);
                }
            }
            ("entry", "reveal") => {
                if let Some(p) = pressed {
                    crate::sys::reveal(&p);
                }
            }
            #[cfg(target_os = "ios")]
            ("entry", "share") => {
                if let Some(p) = pressed {
                    self.share(p, window, cx);
                }
            }
            ("entry", "export-pdf") => {
                if let Some(p) = pressed {
                    self.open_export(p, window, cx);
                }
            }
            ("entry" | "found" | "vault", "copy-path") => {
                if let Some(p) = pressed {
                    Self::copy_text(p.to_string_lossy(), cx);
                }
            }
            ("entry" | "found", "copy-rel") => {
                if let (Some(p), Some(root)) = (pressed, self.vault_root()) {
                    Self::copy_text(p.strip_prefix(root).unwrap_or(&p).to_string_lossy(), cx);
                }
            }
            ("entry", "open-finder") => {
                if let Some(p) = pressed {
                    self.open_outside(&p.to_string_lossy(), cx);
                }
            }
            ("entry", "cover" | "uncover") => {
                if let Some(p) = pressed {
                    self.cover(&p, id == "cover", cx);
                }
            }
            ("entry", "close-tab") => {
                if let Some(p) = pressed {
                    self.close_tab(&p, window, cx);
                }
            }
            ("entry", "close-others") => {
                if let Some(p) = pressed {
                    for other in self.tabs.iter().map(|t| t.path.clone()).filter(|o| *o != p).collect::<Vec<_>>() {
                        self.close_tab(&other, window, cx);
                    }
                }
            }
            ("entry", "close-folder") => {
                if let Some(p) = pressed {
                    for tab in self.tabs.iter().map(|t| t.path.clone()).filter(|o| vault::tab_folder(o) == p).collect::<Vec<_>>() {
                        self.close_tab(&tab, window, cx);
                    }
                }
            }
            ("entry", "collapse") => self.collapse_all(window, cx),
            ("vault" | "vaults", "new") => self.start_new_vault(window, cx),
            ("vaults", "container") => self.choose_container(window, cx),
            ("container", id) => {
                if let Some(dir) = pressed {
                    if id == "reveal" { crate::sys::reveal(&dir) } else { self.close_container(dir, window, cx) }
                }
            }
            ("shelf", "copy-path") => {
                if let Some(p) = pressed {
                    crate::widgets::to_clipboard(p.to_string_lossy().to_string(), cx);
                }
            }
            ("shelf", "trash") => self.trash_unused(window, cx),
            ("shelf", "reveal") => {
                if let Some(p) = pressed {
                    crate::sys::reveal(&p);
                }
            }
            ("vaults", path) => {
                if self.vault_root() != Some(Path::new(path)) {
                    self.switch_vault(PathBuf::from(path), window, cx);
                }
            }
            ("found", "open") => {
                if let Some(p) = pressed {
                    self.close_search(window, cx);
                    self.open_note(p, window, cx);
                }
            }
            ("found", "reveal") => {
                if let Some(p) = pressed {
                    crate::sys::reveal(&p);
                }
            }
            ("page", id) => {
                self.page_pick(id, window, cx);
            }
            ("edit", id) => {
                if let Some(focus) = self.menu_focus.take() {
                    crate::menu::do_edit(id, &focus, window, cx);
                }
            }
            ("entry", "rename") => {
                if let Some(p) = pressed {
                    self.start_rename(p, self.menu_at, window, cx);
                }
            }
            ("entry", "move") => {
                if let Some(p) = pressed {
                    self.ask_move(vec![p], window, cx);
                }
            }
            ("entry", "trash") => {
                if let Some(p) = pressed {
                    self.trash(p, window, cx);
                }
            }
            ("entry", "new-note") => {
                if let Some(p) = pressed {
                    self.new_note_in(p, window, cx);
                }
            }
            ("entry", "new-folder") => {
                if let Some(p) = pressed {
                    self.hand.here = self.menu_at == NameAt::Page;
                    self.new_folder_in(p, window, cx);
                }
            }
            ("vault", "rename") => {
                if let Some(p) = pressed {
                    // From the rail, the sidebar opens to its band.
                    if self.menu_at == NameAt::Band && !self.sidebar_open {
                        self.toggle_sidebar(window, cx);
                    }
                    self.start_rename(p, self.menu_at, window, cx);
                }
            }
            ("vault", "look") => {
                if let Some(p) = pressed {
                    self.open_look(p.clone(), p, window, cx);
                }
            }
            ("vault", "tidy") => {
                if let Some(root) = pressed {
                    self.loose_answered(&root, true, cx);
                }
            }
            ("vault", "reveal") => {
                if let Some(p) = pressed {
                    crate::sys::reveal(&p);
                }
            }
            ("vault", "share-vault") => {
                if let Some(p) = pressed {
                    crate::sys::share_folder(&p, window);
                }
            }
            ("vault", "leave") => {
                if let Some(p) = pressed {
                    self.let_guest_go(&p, window, cx);
                }
            }
            ("vault", "delete") => {
                if let Some(p) = pressed {
                    self.ask_delete_vault(p, window, cx);
                }
            }
            _ => {}
        }
        cx.notify();
    }

    // -- the sidebar ----------------------------------------------------------

    pub fn toggle_sidebar(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // From as far as the move before had got, so a second press while
        // it moves turns it back without a jump.
        let from = self.side_t();
        self.sidebar_open = !self.sidebar_open;
        self.side_anim = Some(Glide::going(from, if self.sidebar_open { 1. } else { 0. }, SLIDE));
        if self.sidebar_open {
            self.sight_again(cx);
        }
        self.save_ui(window);
        cx.notify();
    }

    /// In a compact window the note's page comes forward: a note opened
    /// from the sidebar's page is what was asked to be seen.
    fn page_forward(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.compact && self.sidebar_open && !self.restoring {
            self.toggle_sidebar(window, cx);
        }
    }

    /// The swipe from the screen's edge over the note's page of a compact
    /// window begins, and the sidebar is the finger's from here: the page
    /// under the finger claims it (`on_back_gesture`), which is how gpui's
    /// backend knows to let the system's swipe begin.
    fn side_pull_begins(&mut self, e: &BackGestureEvent, _: &mut Window, cx: &mut Context<Self>) {
        if e.phase == BackGesturePhase::Started && self.compact && self.hand_back().is_some() {
            self.home.pull(0.);
            self.side_pull_from = (e.start_position, 0.);
            cx.notify();
        } else if e.phase == BackGesturePhase::Started && self.compact && !self.sidebar_open {
            self.side_pull = Some(0.);
            self.side_pull_from = (e.start_position, 0.);
            cx.notify();
        }
    }

    /// The swipe's later steps, which bring the sidebar back as the finger
    /// pulls it: the pages follow the finger, and let go they go on to
    /// where the system says the swipe ended, from where they had got.
    /// gpui sends every step to where the swipe began, and the page that
    /// claimed it has moved from under there by then, so these are heard
    /// by the window (`Shell::render`'s listener), not by the page: heard
    /// by the page alone, the first step moved it and the rest were lost,
    /// the end among them, and the drawer stood a finger's width out over
    /// a page that took no press. True when the swipe was the sidebar's.
    fn side_pull_goes(&mut self, e: &BackGestureEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        // On a folder's page of the vault's it is the way back to the one over it.
        if self.home.pulled() {
            match e.phase {
                BackGesturePhase::Started => return false,
                BackGesturePhase::Progressed => {
                    self.home.pull(e.progress.clamp(0., 1.));
                    self.side_pull_from.1 = self.side_pull_from.1.max(e.progress);
                }
                BackGesturePhase::Committed | BackGesturePhase::Cancelled => {
                    // A press on the back button that rolled is a press.
                    let (from, most) = self.side_pull_from;
                    let pressed = most * f32::from(self.room.width) < ROLL && self.strip_at.get().contains(&from);
                    self.home.let_go(e.phase == BackGesturePhase::Committed || pressed);
                    self.finger_done(window, cx);
                }
            }
            cx.notify();
            return true;
        }
        let Some(at) = self.side_pull else { return false };
        match e.phase {
            BackGesturePhase::Started => return false,
            BackGesturePhase::Progressed => {
                self.side_pull = Some(e.progress.clamp(0., 1.));
                self.side_pull_from.1 = self.side_pull_from.1.max(e.progress);
            }
            BackGesturePhase::Committed | BackGesturePhase::Cancelled => {
                self.side_pull = None;
                // A press on the sidebar's button that rolled a little is
                // the system's swipe by then, the button standing at the
                // screen's edge, and it ends as one let go: it was a press.
                let (from, most) = self.side_pull_from;
                let pressed = most * f32::from(self.room.width) < ROLL && self.strip_at.get().contains(&from);
                let coming = e.phase == BackGesturePhase::Committed || pressed;
                // On from where the finger left the page.
                self.side_anim = Some(Glide::going(at, if coming { 1. } else { 0. }, SLIDE));
                if coming {
                    self.sidebar_open = true;
                    self.save_ui(window);
                }
                self.finger_done(window, cx);
            }
        }
        cx.notify();
        true
    }

    /// Notes read, or written again: every note open and every one opened
    /// after, kept across launches (`UiState::reading`). As it reads a
    /// note is the same page with nothing to type in and no keyboard, its
    /// name with it: a touch scrolls, selects, follows a link or ticks a
    /// box (`Mode::Reading`, `crates/file-view/docs/editor.md`). A file's tab reads either way.
    pub(crate) fn toggle_reading(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // Over a note just made, which is written in, it is that one that reads.
        self.reading = !self.reads_shown();
        self.tell_reading(window, cx);
        self.save_ui(window);
    }

    /// Whether notes read now: as the switch says, but in an iPad's wide window,
    /// which has the room and no button for it. A phone on its side has no
    /// button either, and is still held to read.
    fn reads(&self) -> bool {
        self.reading && self.reads_told
    }

    /// Whether the note showing reads, for the button.
    fn reads_shown(&self) -> bool {
        self.reading && !self.shown_tab().is_some_and(|t| t.fresh)
    }

    /// Every note told whether it reads.
    fn tell_reading(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let on = self.reading && (self.compact || crate::sys::one_file());
        self.reads_told = on;
        let locked = self.vault_root().is_some_and(together::locked);
        for tab in self.tabs.iter_mut().chain(&mut self.parked).filter(|t| t.note.is_note()) {
            tab.fresh = false;
            tab.note.set_reading(on || locked, cx);
        }
        if on {
            // The name's field may have the keyboard, and is words now.
            if let Some(tab) = self.shown_tab() {
                if tab.title.read(cx).focus_handle(cx).is_focused(window) {
                    self.focus_editor_or_shell(window, cx);
                }
            }
        }
        cx.notify();
    }

    /// A note just made is to be written in, though notes only read.
    fn write_in_made(&mut self, path: &Path, cx: &mut Context<Self>) {
        if !self.reads() || self.vault_root().is_some_and(together::locked) {
            return;
        }
        if let Some(tab) = self.tabs.iter_mut().find(|t| t.path == path) {
            tab.fresh = true;
            tab.note.set_reading(false, cx);
        }
    }

    /// A finger put down. gpui acts on a touch only once it knows what
    /// it is, a tap at the lift or a scroll at the first move, so a thing
    /// under a finger said nothing until the finger left it, and a press
    /// felt late. gpui has the pointer where the finger is from the
    /// moment it lands, so a frame drawn now lights what is under it as a
    /// pointer does: it is asked for a moment after the landing, as the
    /// system's own lists wait before they light a row, so a finger that
    /// lands to scroll flashes nothing.
    fn finger_down(&mut self, cx: &mut Context<Self>) {
        if self.fling_ending {
            return;
        }
        self.hold_tabs(cx);
        self.finger = self.finger.wrapping_add(1);
        let finger = self.finger;
        // The glass under it answers at once.
        self.finger_on = true;
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(FINGER_LIGHT).await;
            let _ = this.update(cx, |s, cx| {
                if s.finger == finger {
                    s.finger_rests = true;
                    cx.notify();
                }
            });
            // A touch the system takes back (its own swipe from an edge)
            // ends with no word to the window: the light is put out once
            // a held finger would have opened its menu.
            cx.background_executor().timer(FINGER_HELD).await;
            let _ = this.update(cx, |s, cx| {
                if s.finger == finger {
                    s.let_tabs_go(cx);
                    if std::mem::take(&mut s.finger_rests) | std::mem::take(&mut s.finger_on) {
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }

    /// A fling that has nothing left to move is ended. gpui carries a
    /// lifted finger's scroll on by its own count for as long as the
    /// speed lasts, a second and more after a hard flick, whether its
    /// scroller reached its end at once or not; and a touch while it
    /// counts is one that stops the fling, never a tap. So a list flicked
    /// to its end took no press for that long, and the first tap after
    /// it did nothing. Only a touch ends gpui's count: one is begun where
    /// the fling is and taken back at once, which gpui reads as a finger
    /// that stopped the scroll and left. While a real finger is down gpui
    /// passes it by, there being a touch already.
    fn end_fling(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.fling_ending, true) {
            return;
        }
        let this = cx.entity().downgrade();
        window.defer(cx, move |window, cx| {
            let touch = |phase: TouchPhase| PlatformInput::Touch(TouchEvent { id: TouchId(u64::MAX), phase, position: at, predicted_position: None, force: None });
            window.dispatch_event(touch(TouchPhase::Started), cx);
            window.dispatch_event(touch(TouchPhase::Cancelled), cx);
            // No finger is there, and nothing under it is lit.
            let _ = this.update(cx, |s, cx| {
                s.fling_ending = false;
                s.finger_done(window, cx);
            });
        });
    }

    /// A finger's pan begins, before it is routed: one that begins with
    /// no movement is a touch that landed while a fling still went, which
    /// gpui reads as stopping the fling wherever it lands.
    fn pan_begins(&mut self, e: &ScrollEvent) {
        if e.touch_phase == TouchPhase::Started {
            let d = e.delta.pixel_delta(px(20.));
            let caught = d.x == px(0.) && d.y == px(0.);
            self.pan = Some(FingerPan { from: e.position, gone: point(px(0.), px(0.)), free: false, beside: caught && !self.scrollers.owned_at(&e.position) && (self.scrollers.on_fixed(&e.position) || !self.note_scrollers.owned_at(&e.position)) });
        }
    }

    /// A finger that lands on what still glides is a pan at once, with no way of its
    /// own yet. Which way it goes is told once it has gone as far as any other
    /// before it is one: the event then stands for the pan's beginning.
    fn turn_known(&mut self, e: &ScrollEvent) -> Option<ScrollEvent> {
        let d = e.delta.pixel_delta(px(20.));
        match e.touch_phase {
            TouchPhase::Started => {
                self.landed = (e.source == ScrollSource::Touch && d == point(px(0.), px(0.))).then_some(d);
                None
            }
            TouchPhase::Moved => {
                let gone = self.landed? + d;
                let far = f32::from(gone.x).hypot(f32::from(gone.y)) >= TAP_REACH;
                self.landed = (!far).then_some(gone);
                far.then(|| ScrollEvent { touch_phase: TouchPhase::Started, delta: ScrollDelta::Pixels(gone), ..e.clone() })
            }
            _ => {
                self.landed = None;
                None
            }
        }
    }

    /// A finger's pan goes on, after it is routed, and at its end is a
    /// press after all when it was one. gpui reads a touch that moved ten
    /// points as a pan and one that lands during a fling as stopping it,
    /// whatever is under it, and neither is ever a tap; a button of the
    /// system's takes both as a press, since nothing there scrolls. So
    /// two pans are pressed where they began once the finger lifts: one
    /// begun on a thing a finger presses over nothing that scrolls, that
    /// went no further than a thumb rolls (`ROLL`); and a touch that
    /// landed during a fling outside the scroller that was flinging (a
    /// button on the bar while the note still coasts) and stayed within
    /// a tap's own reach. A pan over nothing that scrolls leaves no
    /// fling to count either.
    fn finger_pan(&mut self, e: &ScrollEvent, noted: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(pan) = self.pan.as_mut() else { return };
        pan.gone += e.delta.pixel_delta(px(20.));
        match e.touch_phase {
            // Whose the gesture is may be told only once it has gone a little.
            TouchPhase::Started | TouchPhase::Moved => pan.free |= if noted { self.note_scrollers.nowhere() } else { self.scrollers.nowhere() },
            TouchPhase::Cancelled => self.pan = None,
            TouchPhase::Ended => {
                let Some(pan) = self.pan.take() else { return };
                let far = f32::from(pan.gone.x).hypot(f32::from(pan.gone.y));
                if pan.free {
                    self.end_fling(pan.from, window, cx);
                }
                if (pan.free && far <= ROLL && crate::widgets::pressed_at(&pan.from)) || (pan.beside && far <= TAP_REACH) {
                    let at = pan.from;
                    window.defer(cx, move |window, cx| {
                        let modifiers = Modifiers::default();
                        window.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent { position: at, pressed_button: None, modifiers }), cx);
                        window.dispatch_event(PlatformInput::MouseDown(MouseDownEvent { button: MouseButton::Left, position: at, modifiers, click_count: 1, first_mouse: false }), cx);
                        window.dispatch_event(PlatformInput::MouseUp(MouseUpEvent { button: MouseButton::Left, position: at, modifiers, click_count: 1 }), cx);
                    });
                }
            }
        }
    }

    /// The finger's press is over, by a lift or by a scroll begun: no
    /// light comes for it, and the pointer gpui left where it touched goes
    /// off the window, or the row there stayed lit, and every row a
    /// scroll carried under that place lit as it passed.
    fn finger_done(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.finger = self.finger.wrapping_add(1);
        if std::mem::take(&mut self.finger_rests) | std::mem::take(&mut self.finger_on) {
            cx.notify();
        }
        window.defer(cx, |window, cx| {
            if window.mouse_position().x >= px(0.) {
                window.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent { position: point(px(-1.), px(-1.)), pressed_button: None, modifiers: Modifiers::default() }), cx);
            }
        });
    }

    /// A finger drawn sideways while a compact window's drawer is out
    /// takes the drawer with it, as the swipe from the edge brought it:
    /// the pages follow the finger, and let go they go on to where they
    /// were headed, shut for a flick to the left or a pull past half way,
    /// out again else. Up and down the finger scrolls the tree as ever.
    /// True when the event was the drawer's, and nothing else is to hear it.
    fn drawer_swipe(&mut self, e: &ScrollEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if !self.compact || e.source != ScrollSource::Touch {
            return false;
        }
        let d = e.delta.pixel_delta(px(20.));
        let (dx, dy) = (f32::from(d.x), f32::from(d.y));
        if e.touch_phase == TouchPhase::Started {
            self.side_swipe = None;
            if !self.sidebar_open || self.side_pull.is_some() || self.sidebar_moving() || self.scrollers.covers() || dx.abs() <= dy.abs() {
                return false;
            }
            // As if a frame had passed, for the first move's speed.
            self.side_swipe = Some((Instant::now() - Duration::from_millis(16), 0.));
            self.side_pull = Some(1.);
        }
        let Some((last, speed)) = self.side_swipe else { return false };
        let at = (self.side_pull.unwrap_or(1.) + dx / f32::from(self.sidebar_width()).max(1.)).clamp(0., 1.);
        if matches!(e.touch_phase, TouchPhase::Ended | TouchPhase::Cancelled) {
            self.side_swipe = None;
            self.side_pull = None;
            let coming = if speed.abs() > 300. { speed > 0. } else { at > 0.5 };
            // On from where the finger left the pages.
            self.side_anim = Some(Glide::going(at, if coming { 1. } else { 0. }, SLIDE));
            if !coming {
                self.sidebar_open = false;
                self.save_ui(window);
            }
            // What gpui would carry on by itself is the drawer's no longer.
            self.end_fling(e.position, window, cx);
        } else {
            self.side_pull = Some(at);
            self.side_swipe = Some((Instant::now(), speed * 0.5 + dx / last.elapsed().as_secs_f32().max(0.004) * 0.5));
        }
        cx.notify();
        true
    }

    /// Whether this is a compact window, and the room it has, for what is
    /// drawn in it from another file.
    pub(crate) fn is_compact(&self) -> bool {
        self.compact
    }

    pub(crate) fn room_size(&self) -> Size<Pixels> {
        self.room
    }

    /// The page's room round the sheet, and the sheet's round its words:
    /// less of both in a compact window, where every point is the words'.
    fn sheet_margin(&self) -> f32 {
        if self.compact { 0. } else { f32::from(SHEET_MARGIN) }
    }

    /// How far a compact window's page runs under the room, to the
    /// screen's foot: what the system keeps for the home indicator, and
    /// nothing while the keyboard is out, whose top the page ends at.
    /// How far a compact window's page runs past the room at its foot:
    /// under the home indicator, and under the keyboard while it is out,
    /// whose top corners are round and show what is behind them.
    fn foot(&self) -> Pixels {
        if self.compact { self.safe.bottom } else { px(0.) }
    }

    /// Whether the bar at a compact window's foot shows (`render_foot_bar`).
    fn foot_bar_on(&self) -> bool {
        self.compact && self.vault.is_some() && !self.keys_out && !(self.safari() && (self.search_open || (self.find_open && self.shown.is_some())))
    }

    /// The room a compact window's page keeps clear at its foot, for the
    /// home indicator and the bar over it.
    fn foot_room(&self) -> f32 {
        f32::from(self.foot())
            + if self.foot_bar_on() {
                FOOT_BAR_H + 2. * FOOT_BAR_GAP
            } else if self.find_open && self.safari() && !self.keys_bar {
                SAFARI_H + 2. * SAFARI_GAP
            } else {
                self.keys_room()
            }
    }

    /// What the bar over the keyboard covers of the page's foot.
    fn keys_room(&self) -> f32 {
        if !self.keys_bar {
            return 0.;
        }
        KEYS_BAR_H + 2. * KEYS_BAR_GAP
    }

    fn sheet_gutter(&self) -> f32 {
        if self.compact { 20. } else { SHEET_GUTTER }
    }

    /// How much of the sidebar is beside the content, from 0 to 1, on one
    /// eased clock that every term of the row's layout goes by.
    fn side_t(&self) -> f32 {
        if let Some(pulled) = self.side_pull {
            return pulled;
        }
        let to = if self.sidebar_open { 1. } else { 0. };
        self.side_anim.filter(|g| !g.done()).map_or(to, |g| g.now())
    }

    fn sidebar_moving(&self) -> bool {
        self.side_anim.iter().chain(&self.side_w_anim).any(|g| !g.done())
    }

    /// How wide the sidebar stands now, on its way there after a double
    /// click on its edge.
    fn sidebar_width(&self) -> Pixels {
        // A compact window's sidebar is a drawer: it leaves a strip of the
        // note's page in sight at its right, as Obsidian's does.
        if self.compact {
            return (self.room.width * DRAWER).round();
        }
        self.side_w_anim.filter(|g| !g.done()).map_or(self.sidebar_w, |g| px(g.now()))
    }

    /// The pointer moved with the sidebar's edge held: the sidebar is as
    /// wide as where the pointer is, between its least and most, and
    /// folds away once the pointer is well left of the least. Brought
    /// back out in the same drag, it is there again.
    fn side_drag_to(&mut self, e: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if e.pressed_button != Some(MouseButton::Left) {
            self.side_drag_end(window, cx);
            return;
        }
        let open = e.position.x >= SIDEBAR_FOLD_AT;
        if open != self.sidebar_open {
            self.toggle_sidebar(window, cx);
        }
        if open {
            self.sidebar_w = e.position.x.clamp(SIDEBAR_MIN, SIDEBAR_MAX);
            self.side_w_anim = None;
            cx.notify();
        }
    }

    fn side_drag_end(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.side_drag) {
            self.save_ui(window);
            cx.notify();
        }
    }

    /// The width at which the tree's rows in view of the folds are not
    /// cut short, long outliers held to `SIDEBAR_FIT_MAX`. A double click
    /// on the edge goes there.
    fn sidebar_fit(&self, window: &Window, cx: &App) -> Pixels {
        // Round a name: the card's margin and outline and the list's
        // padding on both sides, then a row's padding, chevron, icon and
        // gaps (`render_row`).
        const CHROME: f32 = 2. * (8. + 1. + 8.) + 8. + 12. + 6. + 16. + 6. + 8.;
        const DEPTH: f32 = 14.;
        fn widest(entries: &[vault::Entry], depth: usize, unfolded: &HashSet<PathBuf>, measure: &dyn Fn(&str) -> f32) -> f32 {
            entries.iter().fold(0., |most: f32, e| {
                let inside = if e.dir && unfolded.contains(&e.path) { widest(&e.children, depth + 1, unfolded, measure) } else { 0. };
                most.max(DEPTH * depth as f32 + measure(&e.name)).max(inside)
            })
        }
        let font = font(cx.theme().font_family.clone());
        let measure = |text: &str| {
            let run = TextRun { len: text.len(), font: font.clone(), color: gpui::black(), background_color: None, underline: None, strikethrough: None };
            f32::from(window.text_system().shape_line(SharedString::from(text.to_string()), px(13.), &[run], None).width())
        };
        let names = self.vault.as_ref().map_or(0., |v| widest(&v.tree.children, 0, &v.unfolded, &measure));
        px((CHROME + names).ceil()).clamp(SIDEBAR_MIN, SIDEBAR_FIT_MAX)
    }

    /// The strip over the card's left edge that takes the drag and the
    /// double click, after emaki's: the sidebar's edge, or the rail's
    /// while it is folded, from where the same drag brings it out. It
    /// lights a line on the edge under the pointer, and the pointer keeps
    /// its look wherever a drag takes it.
    fn render_side_grip(&self, edge: Pixels, cx: &mut Context<Self>) -> impl IntoElement {
        let line = cx.theme().primary.opacity(0.55);
        let held = self.side_drag;
        div()
            .id("side-grip")
            .absolute()
            .top(FRAME)
            .bottom(FRAME)
            .left(edge - SIDEBAR_GRIP / 2.)
            .w(SIDEBAR_GRIP)
            .occlude()
            .pointer(Cursor::ColumnWidth)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseDownEvent, window, cx| {
                    swallow_click(window, cx);
                    if ev.click_count == 2 {
                        this.side_drag = false;
                        let from = f32::from(this.sidebar_width());
                        this.sidebar_w = this.sidebar_fit(window, cx);
                        this.side_w_anim = this.sidebar_open.then(|| Glide::going(from, f32::from(this.sidebar_w), SLIDE));
                        if this.sidebar_open {
                            this.save_ui(window);
                        } else {
                            this.toggle_sidebar(window, cx);
                        }
                    } else {
                        this.side_drag = true;
                    }
                    cx.notify();
                }),
            )
            .child(div().absolute().top(CARD_R).bottom(CARD_R).left(SIDEBAR_GRIP / 2. - px(1.5)).w(px(2.)).bg(line.opacity(line.a * lit("side-grip").max(chosen("side-grip", held)))))
            .child(hover_layer("side-grip"))
            .when(held, |d| d.child(canvas(|_, _, _| (), |_, _, window, _| window.set_window_cursor_style(Cursor::ColumnWidth.style())).absolute().size_0()))
    }

    /// The frame's theme: the sidebar stands on the frame, which is a dark
    /// graphite in both appearances, so it draws with a dark theme's inks
    /// whatever the page is.
    fn frame_theme(&self, cx: &App) -> gpui_component::Theme {
        let mut theme = cx.theme().clone();
        if !theme.mode.is_dark() {
            theme.foreground = rgb(0xF3F1EA).into();
            theme.muted_foreground = rgb(0xA09D94).into();
            theme.mode = gpui_component::theme::ThemeMode::Dark;
            let (accent, on) = crate::look::on_frame(&self.cfg.app.accent);
            theme.primary = Rgba::try_from(accent).map(Hsla::from).unwrap_or(theme.primary);
            theme.primary_foreground = Rgba::try_from(on).map(Hsla::from).unwrap_or(theme.primary_foreground);
            theme.link = theme.primary;
        }
        // The frame's plates from its own ink, as Emaki's shell has them:
        // the light theme's accent is a pale gray, and under the frame's
        // light words it hid them.
        theme.sidebar_foreground = theme.foreground;
        theme.sidebar_accent = theme.foreground.opacity(0.1);
        theme.sidebar_border = theme.foreground.opacity(0.1);
        theme
    }

    /// The tree as drawn: a row for each entry in view, a folder's
    /// children under its row, and the rows out of view as one empty box
    /// above and one below, of their height, so the list keeps its length
    /// and the scroll its place. Every row is `TREE_ROW_H` tall, so where
    /// each stands is a sum and nothing is measured; a vault of a thousand
    /// notes costs the frame no more than the rows in view.
    fn render_tree(&self, theme: &gpui_component::Theme, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(v) = &self.vault else { return Vec::new() };
        {
            let rows = self.tree_rows();
            // The chosen looked up in a set made once, not by a walk of
            // them for every row: with all of a long tree chosen, that was
            // rows × rows a frame.
            let marked: HashSet<&Path> = self.choice.marked.iter().map(PathBuf::as_path).collect();
            let lit: Vec<bool> = rows.iter().map(|(p, _)| if marked.is_empty() { self.shown.as_ref().is_some_and(|s| s.as_os_str() == p.as_os_str()) } else { marked.contains(p) }).collect();
            *self.drag_marked.borrow_mut() = (!self.choice.marked.is_empty()).then(|| Rc::from(self.choice.marked.clone()));
            let mut joins = self.lit_joins.borrow_mut();
            joins.clear();
            for (i, (p, _)) in rows.iter().enumerate() {
                if lit[i] {
                    joins.insert(p.to_path_buf(), (i > 0 && lit[i - 1], lit.get(i + 1).copied().unwrap_or(false)));
                }
            }
        }
        let mut pieces = Vec::new();
        self.tree_pieces(&v.tree.children, 0, cx, &mut pieces);
        let left = {
            let rows = self.tree_rows();
            self.swiped.room("tree", rows.len() as f32, |p| rows.iter().position(|(r, _)| *r == p).map(|ix| ix as f32))
        };
        if let Some(left) = left {
            let mut over = 0;
            let ix = pieces.iter().position(|p| { let here = over; over += p.rows(); here as f32 >= left.at }).unwrap_or(pieces.len());
            pieces.insert(ix, Piece::Left(left.now * tree_row_h()));
        }
        let mut out = Vec::new();
        let mut seen = crate::scroll::Seen::of(&self.side_scroll, 0., TREE_OVER);
        self.lay_pieces(&pieces, &mut seen, theme, cx, &mut out);
        out
    }

    /// Pieces of the tree one after another, those in sight made.
    fn lay_pieces(&self, pieces: &[Piece], seen: &mut crate::scroll::Seen, theme: &gpui_component::Theme, cx: &mut Context<Self>, out: &mut Vec<AnyElement>) {
        for p in pieces {
            let inside = seen.within();
            seen.row(p.height(), out, || self.render_piece(p, inside, theme, cx));
        }
        seen.end(out);
    }

    /// The tree flattened: a row for each entry, an open folder's
    /// children after its row, and a folder's on their way in or out as
    /// one piece, so the fold is drawn as a box wherever it stands.
    fn tree_pieces<'a>(&self, entries: &'a [vault::Entry], depth: usize, cx: &mut Context<Self>, out: &mut Vec<Piece<'a>>) {
        let unfolded = self.vault.as_ref().map(|v| &v.unfolded);
        for e in entries {
            out.push(Piece::Row(e, depth));
            if !e.dir {
                continue;
            }
            let open = unfolded.is_some_and(|f| f.contains(&e.path));
            let key = fold_key(&e.path);
            match self.motion.amount(&key, open, cx) {
                Some(at) => {
                    let mut inside = Vec::new();
                    self.tree_pieces(&e.children, depth + 1, cx, &mut inside);
                    out.push(Piece::Fold { inside, at });
                }
                None if open => self.tree_pieces(&e.children, depth + 1, cx, out),
                None => {}
            }
        }
    }

    fn render_piece(&self, piece: &Piece, mut seen: crate::scroll::Seen, theme: &gpui_component::Theme, cx: &mut Context<Self>) -> AnyElement {
        match piece {
            Piece::Row(e, depth) => self.render_row(e, *depth, theme, cx),
            Piece::Left(tall) => div().flex_shrink_0().h(px(*tall)).into_any_element(),
            // A folder's children under its row, in a box that runs up to
            // their height and back, the content fading with it, on the
            // folder's presence, so each change plays once and the first
            // sight plays nothing (`Motion::amount`).
            Piece::Fold { inside, at } => {
                let full = inside.iter().map(Piece::rows).sum::<usize>() as f32 * tree_row_h();
                let mut children = Vec::new();
                self.lay_pieces(inside, &mut seen, theme, cx, &mut children);
                // No id on the box: the rows in it keep theirs when it goes.
                v_flex()
                    .flex_shrink_0()
                    .overflow_hidden()
                    .h(px(full * at))
                    .opacity(*at)
                    .child(v_flex().flex_shrink_0().children(children))
                    .child(crate::widgets::next_frame())
                    .into_any_element()
            }
        }
    }

    /// A row: the chevron (a folder), its icon, the name, on a
    /// plate while it is the open note. Every row and every fold is
    /// `flex_shrink_0`: a scroll box's children shrink to fit it
    /// otherwise, and a tree taller than the sidebar drew its folders
    /// empty and its rows squeezed.
    fn render_row(&self, e: &vault::Entry, depth: usize, theme: &gpui_component::Theme, cx: &mut Context<Self>) -> AnyElement {
        let dark = true;
        let cols = tree_cols();
        let unfolded = self.vault.as_ref().map(|v| &v.unfolded);
        let path = e.path.clone();
        let is_open_folder = e.dir && unfolded.is_some_and(|f| f.contains(&e.path));
        let chosen = self.row_lit(&e.path);
        // Rows lit one under another are one block, round at its two ends.
        let (joined_up, joined_down) = self.lit_joins.borrow().get(&e.path).copied().unwrap_or((false, false));
        let cut = self.choice.cut.iter().any(|c| c == &e.path);
        let into = if e.dir { e.path.clone() } else { e.path.parent().map(Path::to_path_buf).unwrap_or_default() };
        let wash = theme.primary.opacity(0.22);
        // A folder's icon; a note has none, every one being markdown, and
        // its name stands where a folder's icon would.
        let icon = e.dir.then(|| crate::folder_look::icon(&e.path, &e.name, is_open_folder, dark, theme, cx));
        let id = ElementId::Name(SharedString::from(format!("entry-{}", e.path.display())));
        let menu_path = path.clone();
            // The row keeps its height and takes the press and the drag;
            // its plate, which is lit, stands a little in from its top and
            // foot, so lit rows breathe apart, but where two chosen rows
            // join into one block.
            let light = format!("entry-{}", e.path.display());
            // Chosen, or under its own menu, or with something held over it.
            let held = self.pressed.as_ref() == Some(&e.path);
            let ground = crate::widgets::ground(&light, chosen || held, theme.foreground.opacity(0.07), theme.foreground.opacity(if held && !chosen { 0.1 } else { 0.13 }));
            let plate = h_flex()
                .size_full()
                .pl(px(cols.lead + cols.step * depth as f32))
                .pr(px(cols.trail))
                .gap(px(hand(6.)))
                .items_center()
                .rounded(px(hand(7.)))
                .when(chosen && joined_up, |d| d.rounded_t(px(0.)))
                .when(chosen && joined_down, |d| d.rounded_b(px(0.)))
                .bg(ground)
                .when(e.dir && self.drops_into(&e.path), |d| d.bg(theme.primary.opacity(0.3)))
                .children(crate::widgets::press_light(hand(7.)).filter(|_| !chosen))
                .child(div().w(px(cols.col)).flex_shrink_0().flex().justify_center().when(e.dir, |d| d.child(Icon::default().path(if is_open_folder { "icons/chevron-down.svg" } else { "icons/chevron-right.svg" }).with_size(px(hand(12.))).text_color(theme.muted_foreground))))
                .children(icon)
                .child(crate::widgets::named(div().flex_1().min_w_0().mr(px(name_end())), e.name.clone(), self.naming_at(&e.path, NameAt::Row, hand(13.), cx)))
                // A note on its way from iCloud (`await_note`): a cloud
                // that breathes on the window's clock until it is here.
                .when(self.fetching.as_ref() == Some(&e.path), |d| {
                    d.child(library::coming(hand(14.), theme.foreground))
                })
                // A folder's New Note and New Folder, there while the
                // pointer is on its row (`hover_row`): no room is kept for
                // them else, so a name is cut only while they show. A hover
                // style cannot do it, being applied as the row is painted,
                // after its layout.
                .when(e.dir && self.hover_row.as_ref() == Some(&e.path) && cfg!(not(target_os = "ios")), |d| {
                    let (note_in, folder_in) = (path.clone(), path.clone());
                    d.child(
                        h_flex()
                            .flex_shrink_0()
                            // In the last two columns.
                            .mr(px(if crate::widgets::in_hand() { -4. } else { 0. }))
                            .gap(px(if crate::widgets::in_hand() { 2. } else { library::SIDE_GAP }))
                            .child(library::row_tool(ElementId::Name(format!("row-note-{}", e.path.display()).into()), "icons/file-plus.svg", t("New Note").into(), theme).on_click(cx.listener(move |this, _, window, cx| {
                                swallow_click(window, cx);
                                this.new_note_in(note_in.clone(), window, cx);
                            })))
                            .child(library::row_tool(ElementId::Name(format!("row-folder-{}", e.path.display()).into()), "icons/folder-plus.svg", t("New Folder").into(), theme).on_click(cx.listener(move |this, _, window, cx| {
                                swallow_click(window, cx);
                                this.new_folder_in(folder_in.clone(), window, cx);
                            }))),
                    )
                });
            let row = div()
                .id(id)
                .child(hover_layer(light))
                .h(px(tree_row_h()))
                .flex_shrink_0()
                .when(!(chosen && joined_up), |d| d.pt(px(ROW_BREATH)))
                .when(!(chosen && joined_down), |d| d.pb(px(ROW_BREATH)))
                .text_size(px(hand(13.)))
                .text_color(theme.foreground.opacity(if chosen { 1. } else { 0.88 }))
                .when(cut, |d| d.opacity(0.45))
                .cursor_pointer()
                .child(plate)
                .when(e.dir, |d| {
                    let hovered = path.clone();
                    d.on_hover(cx.listener(move |this, on: &bool, _, cx| {
                        if *on {
                            this.hover_row = Some(hovered.clone());
                        } else if this.hover_row.as_ref() == Some(&hovered) {
                            this.hover_row = None;
                        }
                        cx.notify();
                    }))
                })
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener({
                    let path = path.clone();
                    let dir = e.dir;
                    move |this, ev: &ClickEvent, window, cx| {
                        swallow_click(window, cx);
                        this.tree_click(path.clone(), dir, ev.modifiers(), window, cx);
                    }
                }))
                // Dragged, it moves with the rows chosen with it; another
                // let go over it goes into its folder, which is lit.
                .on_drag(self.drag_of(&path), |drag: &TreeDrag, _, _, cx| cx.new(|_| drag.clone()))
                .drag_over::<TreeDrag>(move |style, _, _, _| style.bg(wash))
                .on_drop(cx.listener(move |this, drag: &TreeDrag, window, cx| {
                    cx.stop_propagation();
                    this.tree_drop(drag, into.clone(), window, cx)
                }))
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                        swallow_click(window, cx);
                        this.menu_at = NameAt::Row;
                        this.show_entry_menu(menu_path.clone(), ev.position, cx);
                    }),
                );
        let held = self.rename.as_ref() == Some(&path);
        self.swiped.row("tree", &path, held, (hand(7.), ROW_BREATH), cx, div().relative().flex_shrink_0(), |dx| row.relative().left(px(dx)).into_any_element())
    }

    /// The sidebar, after emaki's: the brand on the title row, the
    /// vault's card with the tree and the vaults' button under it
    /// (`render_side_stack`), and the foot with the person's picture,
    /// name and the settings.
    fn render_sidebar(&self, cx: &mut Context<Self>) -> AnyElement {
        let waiting = self.update.found.is_some();
        let gear_dot = self.motion.amount("gear-dot", waiting, cx);
        let theme = self.frame_theme(cx);
        let accent = theme.foreground.opacity(0.1);
        // The icon and the name are one button, Emaki's: to the vault's
        // page and back (`home_toggle`), on a plate under the pointer and
        // a deeper one pressed, which reaches past the pair while the pair
        // stays where it stood. The name does not say Home, so its hover
        // does, with its keys.
        let (plate, pressed) = (theme.sidebar_accent.opacity(0.6), theme.sidebar_accent);
        let brand = h_flex()
            .id("side-brand")
            .relative()
            .gap(px(5.))
            .items_center()
            .px(px(6.))
            .py(px(2.))
            .mr(px(-6.))
            .rounded(px(9.))
            .cursor_pointer()
            .lights("side-brand", plate)
            .active(move |s| s.bg(pressed))
            .children(crate::widgets::press_light(9.))
            .managed_tooltip_at(gpui_component::Placement::Bottom, |window, cx| tip(t("Home (⌘⇧H)"), window, cx))
            // The strip moves the window by its empty room: a press on the
            // button is the button's.
            .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, _| this.press_taken = true))
            .on_click(cx.listener(|this, _, window, cx| {
                swallow_click(window, cx);
                this.home_toggle(window, cx);
            }))
            .child(img("icon/icon-128.png").size(px(31.)).flex_shrink_0())
            .child(crate::widgets::wordmark("Onyx", 23.5, theme.link, cx));
        let header = Self::drag_region(h_flex().h(titlebar_h()).flex_shrink_0().pt(px(2.) + FRAME).pr(px(16.)).justify_end().items_center().child(brand), cx);
        let name = self.user_name.clone();
        let family = crate::fonts::wordmark_family(cx);
        let footer = h_flex()
            .flex_shrink_0()
            // The picture's middle on the middle of the cards' icons, as
            // emaki's foot has it.
            .pl(px(if crate::widgets::in_hand() { 14. } else { 8. + 1. + library::SIDE_LEAD + library::SIDE_COL / 2. - 14. }))
            .pr(px(14.))
            .py(px(10.))
            .gap(px(10.))
            .items_center()
            .border_t_1()
            .border_color(accent)
            .child(
                self.avatar(if self.compact { 34. } else { 28. }, &theme)
                    .id("side-avatar")
                    .cursor_pointer()
                    .opacity(1. - 0.15 * lit("side-avatar"))
                    .child(hover_layer("side-avatar"))
                    .managed_tooltip(|window, cx| tip(t("Your picture and name"), window, cx))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(|this, _, window, cx| {
                        swallow_click(window, cx);
                        this.open_settings(Some("general"), window, cx);
                    })),
            )
            .child(
                v_flex().flex_1().min_w_0().child(
                    div()
                        .relative()
                        .text_size(px(if crate::widgets::in_hand() { 19. } else { 16. }))
                        .text_color(theme.foreground)
                        .font_family(family)
                        .child(div().truncate().child(name.clone()))
                        .child(div().absolute().top_0().left(px(0.5)).right(px(-0.5)).truncate().child(name)),
                ),
            )
            .child(
                crate::widgets::glass_button(
                    div()
                        .id("settings-gear")
                        .relative()
                        .size(px(if crate::widgets::in_hand() { 36. } else { 26. }))
                        .flex_shrink_0()
                        .rounded(px(hand(6.)))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .text_color(theme.muted_foreground)
                        .lights("settings-gear", accent)
                        .children(crate::widgets::press_light(hand(6.)))
                        .managed_tooltip(|window, cx| tip(t("Settings (⌘,)"), window, cx))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_click(cx.listener(|this, _, window, cx| {
                            swallow_click(window, cx);
                            this.open_settings(None, window, cx);
                        })),
                    "settings-gear",
                    "icons/settings.svg",
                    hand(16.),
                    theme.muted_foreground,
                    None,
                    theme.mode.is_dark(),
                )
                // A newer version waiting: seen with the settings shut,
                // as About's dot in the rail is with them open.
                .children(crate::widgets::waiting_dot(waiting, gear_dot, theme.primary)),
            );
        v_flex()
            .w(self.sidebar_width())
            .h_full()
            .flex_shrink_0()
            .text_color(theme.foreground)
            .on_drag_move::<ExternalPaths>(cx.listener(|this, e: &DragMoveEvent<ExternalPaths>, _, cx| this.files_over(e, cx)))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, window, cx| this.files_dropped(paths, window, cx)))
            .child(header)
            .child(self.render_notes_card(&theme, cx))
            .child(footer)
            .into_any_element()
    }

    /// The notes card: the vault's name on its title strip, whose press
    /// opens the vault's list, and the tree under it. In the sidebar and
    /// flown out from the rail alike.
    fn render_notes_card(&self, theme: &gpui_component::Theme, cx: &mut Context<Self>) -> AnyElement {
        let frame = cx.theme().title_bar;
        let dark = cx.theme().mode.is_dark();
        let ground = frame.blend(if dark { cx.theme().background.opacity(0.55) } else { theme.foreground.opacity(0.045) });
        if self.vault.is_none() {
            return self.render_place_card(ground, theme, cx);
        }
        self.scrollers.name(&self.side_scroll);
        if self.side_view == SideView::Assets {
            let assets = self.render_assets(theme, ground, cx);
            return self.render_side_stack(div().flex().flex_col().child(assets), ground, theme, cx);
        }
        let rows = self.render_tree(theme, cx);
        // Still there behind the first one's name while it is written.
        let empty = self.vault.as_ref().is_some_and(|v| v.tree.children.is_empty());
        let list = div().flex().flex_col().child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .children(empty.then(|| places::nothing_in(&self.look, t("Folders and notes go here…"), places::SIDE_ART, &self.side_fig, cx.entity_id(), theme)))
                    .child(
                        self.register_tree_keys(v_flex().id("side-list"), cx)
                            .on_mouse_down(MouseButton::Right, cx.listener(|this, ev: &MouseDownEvent, window, cx| {
                                swallow_click(window, cx);
                                this.show_vault_room_menu(ev.position, cx);
                            }))
                            // A press in the room around the rows lets the
                            // chosen go and starts a rectangle that chooses
                            // the rows it reaches; a drag let go there goes
                            // to the vault's top.
                            .on_mouse_down(MouseButton::Left, cx.listener(|this, ev: &MouseDownEvent, window, cx| {
                                let y = this.list_y(ev.position);
                                this.band_start(y, ev.modifiers, window, cx);
                            }))
                            .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, _, cx| {
                                if ev.pressed_button == Some(MouseButton::Left) && this.choice.band.is_some() {
                                    let y = this.list_y(ev.position);
                                    this.band_to(y, cx);
                                }
                            }))
                            .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, cx| this.band_end(cx)))
                            .on_mouse_up_out(MouseButton::Left, cx.listener(|this, _, _, cx| this.band_end(cx)))
                            .on_drop(cx.listener(|this, drag: &TreeDrag, window, cx| {
                                if let Some(root) = this.vault_root().map(Path::to_path_buf) {
                                    this.tree_drop(drag, root, window, cx);
                                }
                            }))
                            .size_full()
                            .px(px(tree_cols().inset))
                            .pt(px(LIST_TOP))
                            .pb(px(12.))
                            .relative()
                            .top(self.scrollers.stretches.of(&self.side_scroll))
                            .overflow_y_scroll()
                            .track_scroll(&self.side_scroll)
                            .children(rows),
                    )
                    .children(self.render_band(theme))
                    // What is cut says so: the list fades into the
                    // card at an edge with more beyond it.
                    .child(edge_fade(&self.side_scroll, ground, true, px(0.)))
                    // The card's radius less its border.
                    .child(edge_fade(&self.side_scroll, ground, false, px(9.)))
                    .vertical_scrollbar(&self.side_scroll),
            );
        self.render_side_stack(list, ground, theme, cx)
    }

    /// The person's picture on a disc, or their initial on the accent.
    pub(crate) fn avatar(&self, size: f32, theme: &gpui_component::Theme) -> Div {
        let disc = div().size(px(size)).rounded_full().flex_shrink_0().overflow_hidden();
        if let Some(path) = self.faces.iter().find(|(at, _)| *at as f32 >= size).or(self.faces.last()).map(|(_, path)| path.clone()) {
            return disc.child(img(path).size(px(size)).rounded_full().object_fit(ObjectFit::Cover));
        }
        let initial = self.user_name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_else(|| "O".into());
        disc.bg(theme.primary).flex().items_center().justify_center().text_size(px(size * 0.46)).font_weight(FontWeight::SEMIBOLD).text_color(theme.primary_foreground).child(initial)
    }

    /// The name the window calls the person: the one they gave, in any of
    /// the studio's apps, or the account's first name.
    pub(crate) fn name_of(you: &You) -> String {
        if you.name.is_empty() { crate::sys::user_first_name() } else { you.name.clone() }
    }

    /// The person as the studio's apps keep them (`onyx_core::you`), read
    /// at the launch and whenever a window comes to the front, since
    /// another app may have changed them.
    pub(crate) fn read_you(&mut self, cx: &mut Context<Self>) {
        let you = you::read();
        if you != self.you {
            self.take_you(you, cx);
        }
    }

    fn take_you(&mut self, you: You, cx: &mut Context<Self>) {
        self.user_name = Self::name_of(&you);
        self.faces = you::SIZES.iter().filter_map(|size| Some((*size, you.picture_at(*size)?))).collect();
        self.you = you;
        crate::sys::share_name(self.user_name.clone());
        // The field is the settings window's; its words change only when
        // they differ from what it holds.
        if let Some((input, handle)) = self.name_input.clone().zip(self.settings) {
            let name = self.you.name.clone();
            cx.defer(move |cx| {
                let _ = handle.update(cx, |_, window, cx| {
                    input.update(cx, |s, cx| {
                        if s.value().trim() != name {
                            s.set_value(name, window, cx);
                        }
                    })
                });
            });
        }
        cx.notify();
    }

    /// Ask for a picture and keep a copy of it as the person's own. The
    /// copy has a name of its own each time, so the old picture is not
    /// what the image cache answers with.
    pub(crate) fn pick_avatar(&mut self, cx: &mut Context<Self>) {
        // An iPhone and an iPad have no panel of files: the system's picker
        // of the photos hands over the one picture chosen.
        #[cfg(target_os = "ios")]
        {
            let dir = onyx_core::paths::cache_dir();
            let _ = std::fs::create_dir_all(&dir);
            let rx = crate::sys::pick_picture(dir.join("chosen.png"));
            cx.spawn(async move |this, cx| {
                let Ok(Some(from)) = rx.await else { return };
                this.update(cx, |this, cx| this.set_avatar(Some(from), cx)).ok();
            })
            .detach();
        }
        #[cfg(not(target_os = "ios"))]
        {
            let rx = crate::browser::picture(cx);
            cx.spawn(async move |this, cx| {
                let Some(from) = rx.await else { return };
                this.update(cx, |this, cx| this.set_avatar(Some(from), cx)).ok();
            })
            .detach();
        }
    }

    /// That file kept as the person's picture, or none: cut off the
    /// window's thread, since a large photograph takes a moment.
    pub(crate) fn set_avatar(&mut self, from: Option<PathBuf>, cx: &mut Context<Self>) {
        let made = cx.background_executor().spawn(async move { you::set_picture(from.as_deref()) });
        cx.spawn(async move |this, cx| {
            let made = made.await;
            let _ = this.update(cx, |this, cx| match made {
                Ok(you) => this.take_you(you, cx),
                Err(e) => this.say(tf("The picture could not be used: {why}", &[("why", &e)]), cx),
            });
        })
        .detach();
    }

    /// The person's name as the settings' field has it, kept as it is typed.
    pub(crate) fn set_user_name(&mut self, name: String, cx: &mut Context<Self>) {
        let name = name.trim().to_string();
        if name == self.you.name {
            return;
        }
        if let Err(e) = you::set_name(&name) {
            self.say(tf("The settings could not be written: {why}", &[("why", &e)]), cx);
        }
        self.take_you(You { name, ..self.you.clone() }, cx);
    }

    // -- the rail ------------------------------------------------------------

    /// The sidebar folded: a column at the window's left with the New
    /// Note button and the notes card's button, and the app's icon and
    /// the person's picture at its foot. It fades as the sidebar comes.
    /// The sidebar folded to a rail, with what the sidebar has, each as
    /// an entry with its tip at the right. In a vault: New Note, then
    /// Notes and Assets, each flying the sidebar's card out beside the
    /// rail on its tab (`render_rail_fly`), and at the foot the vault's
    /// mark, a press on which lists the vaults as the vault's button does.
    /// Before a vault: the container's vaults by their marks, a press
    /// showing one and a right click giving its menu, then New Vault…; a
    /// list longer than the rail ends in an entry that lists them all.
    /// With no container, Choose Container…. The app's icon and the
    /// person's picture stand at the foot of either.
    fn render_rail(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let shown = (1. - self.side_t() * 1.6).max(0.);
        if shown <= 0. || self.compact {
            return None;
        }
        let theme = self.frame_theme(cx);
        let accent = theme.foreground.opacity(0.1);
        let mid = rail_w() / 2.;
        let top = rail_top() + (rail_entry() + rail_gap()) * 2. + px(12.);
        let at = move |i: f32| top + (rail_entry() + rail_gap()) * i;
        let entry = |id: ElementId, glyph: AnyElement, words: SharedString, active: bool| {
            let light = id.to_string();
            div()
                .id(id)
                .absolute()
                .left(mid - rail_entry() / 2.)
                .size(rail_entry())
                .rounded(px(9.))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .lights_or(light, active, accent.opacity(accent.a * 0.6), accent)
                .children(crate::widgets::press_light(9.))
                .managed_tooltip_at(gpui_component::Placement::Right, move |window, cx| tip(words.clone(), window, cx))
                // The press is the entry's, not the rail's to move the
                // window by.
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(glyph)
        };
        let glyph = |path: &'static str, lit: bool| Icon::default().path(path).with_size(px(18.)).text_color(if lit { theme.foreground } else { theme.muted_foreground }).into_any_element();
        let rule = |y: Pixels| div().absolute().left(mid - px(12.)).top(y).w(px(24.)).h(px(1.)).bg(accent);
        let mut rail = Self::drag_region(div(), cx).absolute().top_0().left_0().h_full().w(rail_w()).opacity(shown).child(rule(top - px(7.)));
        // The foot: the vault's mark in a vault, a rule, then the icon and
        // the picture. The mark is as large as the icon's art (26 of its
        // frame's 32), the rule halfway between the two.
        let foot = px(112.);
        if let Some(root) = self.vault_root().map(Path::to_path_buf) {
            // New Note on its disc, the disc no larger than the icons under
            // it, as Emaki's Open a Project: filled, a disc of an icon's own
            // size reads as larger than one.
            let plus = div().size(px(hand(20.))).rounded_full().bg(theme.primary).flex().items_center().justify_center().child(Icon::default().path("icons/plus.svg").with_size(px(hand(12.))).text_color(theme.primary_foreground)).into_any_element();
            let listed = self.menus.lists("vaults");
            let name = self.vault.as_ref().map(|v| v.tree.name.clone()).unwrap_or_default();
            let mark = library::vault_badge(&root, &name, 26., &theme, cx).into_any_element();
            // Notes and Assets as the sidebar's pair of tabs has them, one
            // over the other on a quiet track, as Emaki's rail pairs its
            // pages: the plate under the one the sidebar shows, sliding to
            // the other as it turns; a press brings its card out beside the
            // rail, and a press on the one whose card is out puts it away.
            let (seg, pad, gap) = (hand(30.), 2., 2.);
            let (pair_w, pair_h) = (seg + pad * 2., seg * 2. + gap + pad * 2.);
            let at_of = move |v: SideView| if v == SideView::Notes { 0. } else { seg + gap };
            let seg_at = at_of(SideView::Notes) + (at_of(SideView::Assets) - at_of(SideView::Notes)) * self.side_at.now();
            let plate = div().absolute().left_0().w(px(seg)).h(px(seg)).rounded(px(9.)).bg(accent);
            let plate = plate.top(px(seg_at)).when(!self.side_at.done(), |d| d.child(crate::widgets::next_frame()));
            let segment = |view: SideView, cx: &mut Context<Self>| {
                let (id, icon, words) = if view == SideView::Notes { ("rail-notes", "icons/file-text.svg", t("Notes")) } else { ("rail-assets", "icons/image.svg", t("Assets")) };
                let open = view == self.side_view;
                let (there, by) = (chosen(id, open), lit(id));
                div()
                    .id(id)
                    .relative()
                    .size(px(seg))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(9.))
                    .cursor_pointer()
                    .text_color(mix(theme.muted_foreground, theme.foreground, there.max(by)))
                    .bg(accent.opacity(accent.a * 0.6 * by * (1. - there)))
                    .child(hover_layer(id))
                    .children(crate::widgets::press_light(9.))
                    .managed_tooltip_at(gpui_component::Placement::Right, move |window, cx| tip(words, window, cx))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |this, _, window, cx| {
                        swallow_click(window, cx);
                        this.rail_fly_to(view, window, cx);
                    }))
                    .child(Icon::default().path(icon).with_size(px(hand(18.))))
                    .child({
                        let (at, ix) = (self.rail_tabs.clone(), usize::from(view != SideView::Notes));
                        canvas(
                            move |b, _, _| {
                                let mut both = at.get();
                                both[ix] = b;
                                at.set(both);
                            },
                            |_, _, _, _| (),
                        )
                        .absolute()
                        .inset_0()
                    })
            };
            let track_bg = if theme.mode.is_dark() { theme.foreground.opacity(0.035) } else { theme.foreground.opacity(0.05) };
            let pair = div()
                .absolute()
                .left(mid - px(pair_w) / 2.)
                .top(at(1.) + (rail_entry() * 2. + rail_gap() - px(pair_h)) / 2.)
                .rounded(px(11.))
                .bg(track_bg)
                .p(px(pad))
                .child(v_flex().relative().gap(px(gap)).child(plate).child(segment(SideView::Notes, cx)).child(segment(SideView::Assets, cx)));
            rail = rail
                .child(entry("rail-new".into(), plus, t("New Note (⌘N)").into(), false).top(at(0.)).on_click(cx.listener(|this, _, window, cx| {
                    swallow_click(window, cx);
                    this.new_note(&NewNote, window, cx);
                })))
                .child(pair)
                .child(div().absolute().left(mid - px(12.)).bottom(px(104.)).w(px(24.)).h(px(1.)).bg(accent))
                // The list rises beside the rail, its foot level with the mark's.
                .child(entry("rail-vault".into(), mark, name.into(), listed).bottom(foot).on_mouse_down(MouseButton::Right, cx.listener(|this, ev: &MouseDownEvent, window, cx| {
                    swallow_click(window, cx);
                    if let Some(root) = this.vault_root().map(Path::to_path_buf) {
                        this.show_vault_menu(root, NameAt::Band, ev.position, cx);
                    }
                })).on_click(cx.listener(move |this, _, window, cx| {
                    swallow_click(window, cx);
                    if this.menus.lists("vaults") {
                        this.menus.close(cx);
                        cx.notify();
                        return;
                    }
                    let y = this.safe.top + this.room.height - foot;
                    this.show_vaults_at(point(this.safe.left + rail_w() + px(6.), y), Some(px(240.)), true, cx);
                })));
        } else if self.container().is_some() {
            rail = rail.child(entry("rail-new-vault".into(), glyph("icons/plus.svg", false), t("New Vault…").into(), false).top(at(0.)).on_click(cx.listener(|this, _, window, cx| {
                swallow_click(window, cx);
                this.start_new_vault(window, cx);
            })));
        } else {
            rail = rail.child(entry("rail-container".into(), glyph("icons/folder-open.svg", false), t("Choose Container…").into(), false).top(at(0.)).on_click(cx.listener(|this, _, window, cx| {
                swallow_click(window, cx);
                this.choose_container(window, cx);
            })));
        }
        // The app's icon goes Home, as the sidebar's wordmark does.
        let (plate, pressed) = (theme.foreground.opacity(0.07), theme.foreground.opacity(0.12));
        let home = div()
            .id("rail-home")
            .absolute()
            .left(mid - px(20.))
            .bottom(px(56.))
            .size(px(40.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(9.))
            .cursor_pointer()
            .lights("rail-home", plate)
            .active(move |s| s.bg(pressed))
            .children(crate::widgets::press_light(9.))
            .managed_tooltip_at(gpui_component::Placement::Right, |window, cx| tip(t("Home (⌘⇧H)"), window, cx))
            .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, _| this.press_taken = true))
            .on_click(cx.listener(|this, _, window, cx| {
                swallow_click(window, cx);
                this.home_toggle(window, cx);
            }))
            .child(img("icon/icon-128.png").size(px(32.)));
        rail = rail.child(home).child(
            self.avatar(28., &theme)
                .id("rail-avatar")
                .absolute()
                .left(mid - px(14.))
                .bottom(px(18.))
                .cursor_pointer()
                .opacity(1. - 0.15 * lit("rail-avatar"))
                .child(hover_layer("rail-avatar"))
                .managed_tooltip_at(gpui_component::Placement::Right, |window, cx| tip(t("Your picture and name"), window, cx))
                .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, _| this.press_taken = true))
                .on_click(cx.listener(|this, _, window, cx| {
                    swallow_click(window, cx);
                    this.open_settings(Some("general"), window, cx);
                })),
        );
        // Files let go on it come into the vault, as on the sidebar.
        let rail = rail
            .on_drag_move::<ExternalPaths>(cx.listener(|this, e: &DragMoveEvent<ExternalPaths>, _, cx| this.files_over(e, cx)))
            .on_drop(cx.listener(|this, paths: &ExternalPaths, window, cx| this.files_dropped(paths, window, cx)))
            .when(self.files_held(), |d| d.child(div().absolute().left(px(4.)).right(px(4.)).bottom(px(4.)).top(rail_top() - px(4.)).rounded(px(9.)).border_2().border_color(theme.primary).bg(theme.primary.opacity(0.12))));
        Some(rail.into_any_element())
    }

    /// The card flown out on a tab: Notes or Assets. A press on the entry
    /// of the tab showing puts it away; on the other, it turns to that
    /// tab and stays.
    fn rail_fly_to(&mut self, view: SideView, window: &mut Window, cx: &mut Context<Self>) {
        let open = self.rail_fly.is_some_and(|(_, open)| open);
        if open && self.side_view == view {
            return self.rail_fly_close(cx);
        }
        self.set_side_view(view, window, cx);
        if !open {
            self.rail_fly_toggle(cx);
        }
    }

    fn rail_fly_toggle(&mut self, cx: &mut Context<Self>) {
        let open = !self.rail_fly.is_some_and(|(_, open)| open);
        let mut out = self.rail_fly.map_or(Glide::rest(0., SLIDE), |(out, _)| out);
        out.head(if open { 1. } else { 0. });
        self.rail_fly = Some((out, open));
        cx.notify();
    }

    fn rail_fly_close(&mut self, cx: &mut Context<Self>) {
        if self.rail_fly.is_some_and(|(_, open)| open) {
            self.rail_fly_toggle(cx);
        }
    }

    /// The notes card flown out beside the rail, over the page, for a
    /// note picked without the sidebar; a press beside it lets it go.
    fn render_rail_fly(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.compact {
            return None;
        }
        let (out, open) = self.rail_fly?;
        if !open && out.done() {
            return None;
        }
        if !out.done() {
            window.request_animation_frame();
        }
        let shown = out.now();
        let theme = self.frame_theme(cx);
        let frame = cx.theme().title_bar;
        let dark = cx.theme().mode.is_dark();
        let shadow = vec![BoxShadow { color: gpui::black().opacity(if dark { 0.5 } else { 0.18 }), offset: point(px(0.), px(8.)), blur_radius: px(28.), spread_radius: px(-6.), inset: false }];
        // The card is over the page: the page under it does not scroll,
        // the card's own list does.
        self.scrollers.lift(open);
        let card = self.render_notes_card(&theme, cx);
        self.scrollers.lift(false);
        let scrim = open.then(|| {
            crate::widgets::press_off(div().id("rail-fly-scrim"), cx.listener(|this, e: &MouseDownEvent, window, cx| {
                // On the rail's other tab, the card turns to it and stays.
                let other = if this.side_view == SideView::Notes { SideView::Assets } else { SideView::Notes };
                if this.rail_tabs.get()[usize::from(other != SideView::Notes)].contains(&e.position) {
                    this.rail_fly_to(other, window, cx);
                } else {
                    this.rail_fly_close(cx);
                }
            })).absolute().inset_0()
        });
        Some(
            div()
                .absolute()
                .inset_0()
                .children(scrim)
                .child(
                    div()
                        .id("rail-fly")
                        .children(crate::glass::cover("fly"))
                        .absolute()
                        .left(rail_w() + px(4.))
                        .top(fly_top())
                        .bottom(FRAME * 2.)
                        .w(self.sidebar_w)
                        .rounded(px(12.))
                        .overflow_hidden()
                        .bg(frame)
                        .border_1()
                        .border_color(theme.foreground.opacity(0.1))
                        .shadow(shadow)
                        .occlude()
                        .opacity(shown)
                        .text_color(theme.foreground)
                        .child(v_flex().size_full().child(card)),
                )
                .into_any_element(),
        )
    }

    // -- the search and the find bar ----------------------------------------

    pub(crate) fn toggle_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.search_open {
            self.close_search(window, cx)
        } else {
            self.open_search(window, cx)
        }
    }

    /// The search, with nothing in it yet and the notes written last under it.
    fn open_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.vault.is_none() {
            return;
        }
        // Open already, the words typed stay.
        if !std::mem::replace(&mut self.search_open, true) {
            self.search_input.update(cx, |s, cx| s.set_value("", window, cx));
            self.forget_search();
            // When they were written, as the disk has it now.
            self.read_notes(None, cx);
        }
        if self.safari() {
            // The drawer goes: the search is the whole screen.
            if self.sidebar_open {
                self.toggle_sidebar(window, cx);
            }
            window.focus(&self.focus, cx);
            self.field_asks += 2;
            self.search_set = (self.field_asks, self.search_input.read(cx).value());
            self.search_focus = (self.field_asks + 1, true);
            cx.notify();
            return;
        }
        self.search_input.update(cx, |s, cx| {
            s.focus(window, cx);
            s.select_all(window, cx);
        });
        cx.notify();
    }

    /// Whether search and find are a phone's: a bar at the foot over the
    /// keyboard, on glass, with the system's own field, as Safari's.
    fn safari(&self) -> bool {
        self.compact && crate::glass::on()
    }

    /// What a field of the system's said (`glass::FieldEvent`).
    fn field_heard(&mut self, ev: crate::glass::FieldEvent, window: &mut Window, cx: &mut Context<Self>) {
        use crate::glass::FieldEvent;
        match ev {
            FieldEvent::Changed("search", words) => {
                self.search_input.update(cx, |s, cx| s.set_value(words, window, cx));
                self.run_search(cx);
            }
            FieldEvent::Changed("find", words) => {
                self.find_input.update(cx, |s, cx| s.set_value(words, window, cx));
                self.run_find(cx);
            }
            FieldEvent::Return("search") => {
                self.open_found_at(self.search_at, window, cx);
            }
            FieldEvent::Return("find") => self.find_step(1, cx),
            // Their own: a press in the field, the keyboard's own key to hide it.
            FieldEvent::Focus(key, on) => {
                let asked = self.field_asks;
                match key {
                    "search" => self.search_focus = (self.search_focus.0.max(asked), on),
                    "find" => self.find_focus = (self.find_focus.0.max(asked), on),
                    _ => {}
                }
            }
            _ => {}
        }
        cx.notify();
    }

    pub(crate) fn close_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search_open = false;
        self.forget_search();
        self.focus_editor_or_shell(window, cx);
        cx.notify();
    }

    /// The words let go, the field kept: the notes written last are listed again.
    pub(crate) fn clear_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search_input.update(cx, |s, cx| {
            s.set_value("", window, cx);
            s.focus(window, cx);
        });
        self.forget_search();
        cx.notify();
    }

    /// What was found goes with the words it was found by.
    fn forget_search(&mut self) {
        (self.search_results, self.search_task, self.search_at) = (None, None, 0);
        self.search_scroll.set_offset(point(px(0.), px(0.)));
    }

    /// The notes written last, the latest first, for a search with no words
    /// yet: as the vault has them now, without the one showing, which is no
    /// place to go.
    fn search_recent(&self) -> Vec<(PathBuf, std::time::SystemTime)> {
        self.search_latest(SEARCH_RECENT)
    }

    fn search_latest(&self, most: usize) -> Vec<(PathBuf, std::time::SystemTime)> {
        let Some(v) = &self.vault else { return Vec::new() };
        let Some(read) = self.hand.reads_of(&v.root) else { return Vec::new() };
        read.latest().filter(|(p, _)| Some(*p) != self.shown.as_ref() && v.tree.holds(p)).take(most).map(|(p, at)| (p.clone(), at)).collect()
    }

    /// Whether the search has words to look for, and what it lists.
    pub(crate) fn searching(&self, cx: &App) -> bool {
        !self.search_input.read(cx).value().trim().is_empty()
    }

    /// The row of the search `at` this place, opened.
    fn open_found_at(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        if !self.searching(cx) {
            if let Some((path, _)) = self.search_recent().into_iter().nth(at) {
                self.close_search(window, cx);
                self.open_note(path, window, cx);
            }
            return;
        }
        let query = self.search_input.read(cx).value().to_string();
        // What was found by other words, the search of these still running, is
        // not what is asked for.
        if let Some(path) = self.search_results.as_ref().filter(|r| r.query == query).and_then(|r| r.notes.get(at)).map(|n| n.path.clone()) {
            self.open_found(path, &query, window, cx);
        }
    }

    /// The phrase typed looked for in every note, off the main thread;
    /// a search still running when the next is asked is dropped.
    fn run_search(&mut self, cx: &mut Context<Self>) {
        let q = self.search_input.read(cx).value().to_string();
        let Some(root) = self.vault_root().map(Path::to_path_buf) else { return };
        if q.trim().is_empty() {
            self.forget_search();
            cx.notify();
            return;
        }
        let task = cx.background_spawn(async move { onyx_core::search::search(&root, &q, SEARCH_LINES) });
        self.search_task = Some(cx.spawn(async move |this, cx| {
            let res = task.await;
            this.update(cx, |this, cx| {
                // Read again as the vault changed, the list stays where it is.
                if this.search_results.as_ref().is_none_or(|was| was.query != res.query) {
                    this.search_at = 0;
                    this.search_scroll.set_offset(point(px(0.), px(0.)));
                }
                this.search_at = this.search_at.min(res.notes.len().saturating_sub(1));
                this.search_results = Some(res);
                cx.notify();
            })
            .ok();
        }));
    }

    /// ↑ and ↓ along the notes found, from the last to the first and back.
    pub(crate) fn search_step(&mut self, down: bool, cx: &mut Context<Self>) {
        let count = if self.searching(cx) { self.search_results.as_ref().map_or(0, |r| r.notes.len().min(SEARCH_MOST)) } else { self.search_recent().len() };
        if count == 0 {
            return;
        }
        self.search_at = (self.search_at + if down { 1 } else { count - 1 }) % count;
        self.search_scroll.scroll_to_item(self.search_at);
        cx.notify();
    }

    /// A note the search found, opened with the phrase in its find bar.
    fn open_found(&mut self, path: PathBuf, query: &str, window: &mut Window, cx: &mut Context<Self>) {
        // Found by its name alone, it has nothing to find in it.
        let within = self.search_results.as_ref().is_none_or(|r| r.notes.iter().any(|n| n.path == path && n.hits > 0));
        self.close_search(window, cx);
        self.open_note(path.clone(), window, cx);
        let Some(note) = self.shown_file().filter(|n| within && n.is_note() && n.path() == path) else { return };
        if !self.phones_find() {
            return note.find_out_with(query.to_string(), window, cx);
        }
        let query = query.to_string();
        self.find_input.update(cx, |s, cx| s.set_value(query.clone(), window, cx));
        self.find_open = true;
        self.field_asks += 1;
        self.find_set = (self.field_asks, query.into());
        self.run_find(cx);
        cx.notify();
    }

    /// ⌘F, and with `replace` ⌥⌘F: the find of what shows, the pane's own card
    /// at the page's top right with what is selected in it, which a second
    /// press puts away. A phone's is a bar at its foot.
    pub(crate) fn find_in_note(&mut self, replace: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(file) = self.shown_file() else { return };
        if !self.phones_find() || replace {
            // The card, asked for by a keyboard joined to a phone, takes the
            // find over from its bar.
            self.find_open = false;
            cx.notify();
            return file.find_out(replace, window, cx);
        }
        if self.find_open && self.find_focus.1 {
            self.close_find(window, cx)
        } else {
            self.open_find(window, cx)
        }
    }

    /// Whether the find is a phone's bar: over a note on glass.
    fn phones_find(&self) -> bool {
        self.safari() && self.note_shown()
    }

    /// A phone's find out, with the words last looked for.
    fn open_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.find_open = true;
        window.focus(&self.focus, cx);
        let words = self.find_input.read(cx).value();
        self.field_asks += 2;
        self.find_set = (self.field_asks, words);
        self.find_focus = (self.field_asks + 1, true);
        self.run_find(cx);
        cx.notify();
    }

    pub(crate) fn close_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.find_over(window, cx);
        self.focus_editor_or_shell(window, cx);
        cx.notify();
    }

    /// The find is over, the keyboard left where it is: it was of the file that
    /// showed, and another has none until it is asked for there.
    fn find_over(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.find_open = false;
        if let Some(note) = self.shown_file() {
            note.find_ends(window, cx);
        }
    }

    fn run_find(&mut self, cx: &mut Context<Self>) {
        let q = self.find_input.read(cx).value().to_string();
        if let Some(note) = self.shown_file() {
            note.find(&q, cx);
        }
        cx.notify();
    }

    pub(crate) fn find_step(&mut self, delta: i64, cx: &mut Context<Self>) {
        if let Some(note) = self.shown_file() {
            note.find_step(delta, cx);
        }
        cx.notify();
    }

    /// The notes the search found, a row each: the name, where it is and
    /// how many times, and the lines the words are in.
    pub(crate) fn search_hits(&self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = cx.theme().clone();
        // Until the first words have been looked for the list stays as it was.
        if !self.searching(cx) || self.search_results.is_none() {
            let recent = self.search_recent();
            let left = self.found_room("written", |p| recent.iter().position(|(r, _)| r == p));
            let rows = recent.into_iter().enumerate().map(|(i, (path, at))| self.recent_row(i, path, at, &theme, cx)).collect();
            return with_room(rows, left);
        }
        let Some(res) = self.search_results.as_ref() else { return Vec::new() };
        let mut snippet_style = window.text_style();
        snippet_style.font_size = px(hand(11.5)).into();
        snippet_style.color = theme.muted_foreground;
        let mark = HighlightStyle { color: Some(theme.foreground), background_color: Some(theme.warning.opacity(0.35)), ..Default::default() };
        let typed = !self.safari();
        let left = self.found_room("found", |p| res.notes.iter().take(SEARCH_MOST).position(|n| n.path == p));
        let rows = res.notes.iter().take(SEARCH_MOST).enumerate().map(|(i, n)| {
                                let query = res.query.clone();
                                let path = n.path.clone();
                                let where_ = if n.folder.is_empty() { crate::i18n::count(n.hits, "{n} hit", "{n} hits") } else { format!("{} · {}", n.folder, crate::i18n::count(n.hits, "{n} hit", "{n} hits")) };
                                let style = snippet_style.clone();
                                v_flex()
                                    .id(("hit", i))
                                    .px(px(12.))
                                    .py(px(8.))
                                    .gap(px(3.))
                                    .rounded(px(10.))
                                    .cursor_pointer()
                                    .lights_or(format!("hit-{}", path.display()), typed && i == self.search_at, theme.foreground.opacity(0.05), theme.foreground.opacity(0.09))
                                    .children(crate::widgets::press_light(10.))
                                    .on_mouse_down(MouseButton::Right, cx.listener({
                                        let path = path.clone();
                                        move |this, ev: &MouseDownEvent, window, cx| {
                                            swallow_click(window, cx);
                                            this.show_found_menu(path.clone(), ev.position, cx);
                                        }
                                    }))
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        swallow_click(window, cx);
                                        this.open_found(path.clone(), &query, window, cx);
                                    }))
                                    .child(h_flex().gap(px(8.)).child(div().flex_1().min_w_0().truncate().text_size(px(hand(13.))).font_weight(FontWeight::MEDIUM).child(n.title.clone())).child(div().flex_shrink_0().text_size(px(hand(11.))).text_color(theme.muted_foreground).child(where_)))
                                    .children(n.snippets.iter().map(|sn| {
                                        let marks: Vec<(std::ops::Range<usize>, HighlightStyle)> = sn.marks.iter().map(|r| (r.clone(), mark)).collect();
                                        div().w_full().truncate().child(StyledText::new(sn.text.clone()).with_default_highlights(&style, marks))
                                    }))
        })
        .zip(&res.notes)
        .map(|(row, n)| self.swiped.row("found", &n.path, false, (10., 0.), cx, div().relative().flex_shrink_0(), |dx| row.relative().left(px(dx)).into_any_element()))
        .collect();
        with_room(rows, left)
    }

    /// The room a note swiped away has left in the search's list, by its number in it.
    fn found_room(&self, list: &str, at: impl Fn(&Path) -> Option<usize>) -> Option<swipe::Left> {
        let there = self.swiped.asks(list).is_some_and(|p| at(&p).is_some());
        self.swiped.room(list, there as u8 as f32, |p| at(p).map(|ix| ix as f32))
    }

    /// A note written lately in the search with no words yet: its name, where it
    /// is and when it was written, in one line.
    fn recent_row(&self, i: usize, path: PathBuf, at: std::time::SystemTime, theme: &gpui_component::Theme, cx: &mut Context<Self>) -> AnyElement {
        let folder = path.parent().and_then(|d| d.strip_prefix(self.vault_root()?).ok()).map(|d| d.to_string_lossy().to_string()).unwrap_or_default();
        let when = contents::day_and_time(at);
        let where_ = if folder.is_empty() { when } else { format!("{folder} · {when}") };
        let (asked, of, name) = (path.clone(), path.clone(), vault::title(&path));
        let row = h_flex()
            .id(("recent", i))
            .px(px(12.))
            .h(px(hand(36.)))
            .flex_shrink_0()
            .gap(px(8.))
            .rounded(px(10.))
            .cursor_pointer()
            .lights_or(format!("recent-{}", path.display()), !self.safari() && i == self.search_at, theme.foreground.opacity(0.05), theme.foreground.opacity(0.09))
            .children(crate::widgets::press_light(10.))
            .on_mouse_down(MouseButton::Right, cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                swallow_click(window, cx);
                this.show_found_menu(asked.clone(), ev.position, cx);
            }))
            .on_click(cx.listener(move |this, _, window, cx| {
                swallow_click(window, cx);
                this.close_search(window, cx);
                this.open_note(path.clone(), window, cx);
            }))
            .child(div().flex_1().min_w_0().truncate().text_size(px(hand(13.))).font_weight(FontWeight::MEDIUM).child(name))
            .child(div().flex_shrink_0().max_w(relative(0.55)).truncate().text_size(px(hand(11.))).text_color(theme.muted_foreground).child(where_));
        self.swiped.row("written", &of, false, (10., 0.), cx, div().relative().flex_shrink_0(), |dx| row.relative().left(px(dx)).into_any_element())
    }

    fn render_search(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.scrollers.name_over(&self.search_scroll);
        let theme = cx.theme().clone();
        let focus = self.search_input.read(cx).focus_handle(cx);
        if self.safari() {
            return self.render_safari_search(cx, window);
        }
        // Borrowed, not copied: every note found, each with its words,
        // copied at each draw (the field's caret draws twice a second) to
        // draw the first 40.
        let (results, searching) = (self.search_results.as_ref(), self.searching(cx));
        crate::widgets::press_off(div().id("search-overlay"), cx.listener(|this, _, window, cx| this.close_search(window, cx)))
            .absolute()
            .inset_0()
            .bg(theme.overlay)
            .children(crate::glass::cover("search"))
            .children(crate::widgets::reaches(theme.overlay))
            .flex()
            .flex_col()
            .items_center()
            .pt(px(80.))
            .child(
                v_flex()
                    .id("search-panel")
                    .occlude()
                    .key_context(SEARCH_CONTEXT)
                    .capture_key_down(cx.listener(|this, e: &KeyDownEvent, _, cx| {
                        let key = e.keystroke.key.as_str();
                        if !e.keystroke.modifiers.modified() && matches!(key, "up" | "down") {
                            cx.stop_propagation();
                            this.search_step(key == "down", cx);
                        }
                    }))
                    .on_action(cx.listener(|this, _: &Escape, window, cx| {
                        cx.stop_propagation();
                        this.close_search(window, cx)
                    }))
                    .on_click(|_, window, cx| swallow_click(window, cx))
                    .w(px(680.))
                    .max_w(relative(0.94))
                    .max_h(px(520.))
                    .rounded(px(18.))
                    .bg(theme.popover)
                    .border_1()
                    .border_color(theme.border)
                    .shadow(float_shadow(&theme))
                    .child(
                        h_flex()
                            .px(px(16.))
                            .h(px(50.))
                            .flex_shrink_0()
                            .gap(px(10.))
                            .items_center()
                            .border_b_1()
                            .border_color(theme.border)
                            .child(Icon::default().path("icons/search.svg").with_size(px(hand(16.))).text_color(theme.muted_foreground))
                            .child(div().id("search-field").track_focus(&focus).flex_1().min_w_0().text_size(px(hand(14.))).child(Input::new(&self.search_input).appearance(false).bordered(false).text_size(px(hand(14.))).on_secondary_click(Self::input_menu(&self.search_input, "edit", cx)))),
                    )
                    .child(
                        v_flex().relative().flex_1().min_h_0().pb(px(8.)).vertical_scrollbar(&self.search_scroll).child(v_flex().id("search-results").flex_1().min_h_0().overflow_y_scroll().track_scroll(&self.search_scroll).px(px(8.)).pt(px(8.)).map(|d| match results {
                            Some(res) if res.notes.is_empty() && searching => d.child(div().p(px(12.)).text_size(px(hand(12.5))).text_color(theme.muted_foreground).child(t("No matches."))),
                            _ => d.children(self.search_hits(window, cx)),
                        })),
                    ),
            )
            .into_any_element()
    }

    /// A phone's bar of search or find, as Safari's: at the foot, over
    /// the keyboard while it is out, on glass. A round button that closes
    /// it at the left; a pill with the system's own field in the middle;
    /// for find, how many and which at the field's right, and a pill of
    /// the previous and the next at the bar's right.
    fn render_safari_bar(&self, find: bool, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let ink = theme.foreground.opacity(0.86);
        let round = |id: &'static str, icon: &'static str, w: f32| {
            div()
                .id(id)
                .relative()
                .w(px(w))
                .h_full()
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .children(crate::widgets::press_light(999.))
                .child(crate::glass::icon(icon, 20., ink))
        };
        let close = div().relative().size(px(SAFARI_H)).flex_shrink_0().rounded_full().children(crate::glass::plate(if find { "find-x" } else { "search-x" }, 999.)).child(round("safari-close", "icons/close.svg", SAFARI_H).on_click(cx.listener(move |this, _, window, cx| {
            swallow_click(window, cx);
            if find {
                this.close_find(window, cx)
            } else {
                this.close_search(window, cx)
            }
        })));
        let (key, placeholder, set, focus) = if find { ("find", t("Find in this note"), self.find_set.clone(), self.find_focus) } else { ("search", t("Search your notes"), self.search_set.clone(), self.search_focus) };
        let count = find.then(|| {
            let (n, at) = self.shown_file().map_or((0, 0), |n| n.found(cx));
            let empty = self.find_input.read(cx).value().trim().is_empty();
            let words = if empty { String::new() } else { format!("{}/{}", if n == 0 { 0 } else { at + 1 }, n) };
            // Its room only once there are words to count: the field's
            // placeholder, which is gone by then, has the whole field.
            crate::glass::label(words, if empty { 0. } else { 56. }, if n == 0 && !empty { theme.danger } else { theme.muted_foreground })
        });
        let field = h_flex()
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .pl(px(16.))
            .pr(px(14.))
            .gap(px(8.))
            .items_center()
            .rounded_full()
            .children(crate::glass::plate(if find { "find-field" } else { "search-field" }, 999.))
            .child(crate::glass::icon("icons/search.svg", 18., theme.muted_foreground))
            .child(crate::glass::field(crate::glass::Field { key, placeholder: placeholder.into(), set, focus }, theme.foreground))
            .children(count);
        let steps = find.then(|| {
            h_flex()
                .relative()
                .h_full()
                .flex_shrink_0()
                .rounded_full()
                .children(crate::glass::plate("find-steps", 999.))
                .child(round("safari-prev", "icons/chevron-up.svg", 50.).on_click(cx.listener(|this, _, window, cx| {
                    swallow_click(window, cx);
                    this.find_step(-1, cx)
                })))
                .child(round("safari-next", "icons/chevron-down.svg", 50.).on_click(cx.listener(|this, _, window, cx| {
                    swallow_click(window, cx);
                    this.find_step(1, cx)
                })))
        });
        h_flex().id(if find { "find-bar" } else { "search-bar" }).occlude().h(px(SAFARI_H)).px(px(SAFARI_GAP)).gap(px(8.)).on_click(|_, window, cx| swallow_click(window, cx)).child(close).child(field).children(steps).into_any_element()
    }

    /// A phone's search: the bar at the foot (`render_safari_bar`), and from
    /// the top, on the page's ground, the notes written last until words are
    /// typed, then those found. A press anywhere but the
    /// bar and a note found puts it away, as its X does.
    fn render_safari_search(&self, cx: &mut Context<Self>, window: &mut Window) -> AnyElement {
        let theme = cx.theme().clone();
        // With no words yet the notes written last, and with neither what was
        // showing.
        let results = self.search_results.as_ref();
        let listed = results.is_some() || !self.search_latest(1).is_empty();
        let none = self.searching(cx) && results.is_some_and(|r| r.notes.is_empty());
        let list = v_flex()
            .id("search-results")
            .size_full()
            .relative()
            .top(self.scrollers.stretches.of(&self.search_scroll))
            .overflow_y_scroll()
            .track_scroll(&self.search_scroll)
            .px(px(8.))
            .pt(px(12.))
            .pb(px(SAFARI_H + SAFARI_GAP * 2. + 8.))
            .when(none, |d| d.child(div().p(px(12.)).text_size(px(hand(12.5))).text_color(theme.muted_foreground).child(t("No matches."))))
            .children(self.search_hits(window, cx));
        let found = listed.then(|| {
            crate::widgets::fade_in(
                "safari-search",
                div()
                    .absolute()
                    .inset_0()
                    .bg(theme.background)
                    .children(crate::glass::cover("search"))
                    .children(crate::widgets::reaches(theme.background))
                    .child(div().size_full().relative().vertical_scrollbar(&self.search_scroll).child(list).child(edge_fade(&self.search_scroll, theme.background, true, px(0.)))),
            )
        });
        div()
            .id("search-overlay")
            .absolute()
            .inset_0()
            .occlude()
            .key_context(SEARCH_CONTEXT)
            .on_action(cx.listener(|this, _: &Escape, window, cx| {
                cx.stop_propagation();
                this.close_search(window, cx)
            }))
            .on_click(cx.listener(|this, _, window, cx| {
                swallow_click(window, cx);
                this.close_search(window, cx)
            }))
            .children(found)
            .child(div().absolute().left_0().right_0().bottom(px(SAFARI_GAP)).child(self.render_safari_bar(false, cx)))
            .into_any_element()
    }

    // -- the strip --------------------------------------------------------------

    /// The sidebar's button and the search's, drawn once over the window:
    /// beside the traffic lights on the sidebar's title row while the
    /// sidebar is there, and at the rail's head, a size larger, while it
    /// is folded; between the two they slide on a line.
    fn render_strip(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let k = self.side_t();
        let compact = self.compact;
        // A compact window's button stands on the note's page, in its inks.
        let theme = if compact { cx.theme().clone() } else { self.frame_theme(cx) };
        // Beside the drawer the page is darkened and the button, the way
        // back, is not: it stands on a plate of the page's ground.
        // On glass on an iPhone and an iPad whatever the window's width, as
        // the system's own single buttons are.
        let glass = crate::glass::on();
        let plate = (compact && k > 0. && !glass).then(|| theme.background.opacity(k));
        let size = if compact { self.toggle_w() } else { strip_btn() + (rail_entry() - strip_btn()) * (1. - k) };
        let icon_size = if compact { px(20.) } else { px(crate::widgets::hand(16.) + crate::widgets::hand(2.) * (1. - k)) };
        let beside = k < 0.5 && !compact;
        // The vault's page has the person's picture where a note's page has
        // the close button.
        let person = (compact && self.hand_home() && !self.naming() && k < 1.).then(|| self.hand_person(cx).absolute().left(self.card_x + px(self.card_w) - strip_end() - size).top((HAND_TITLE_H - size) / 2.).opacity(1. - k));
        let button = |id: &'static str, icon: &'static str, label: SharedString| {
            let hover = theme.foreground.opacity(0.07);
            div()
                .id(id)
                .size(size)
                .rounded(px(6.) + px(2.) * (1. - k))
                .when_some(plate, |d, ground| d.rounded_full().bg(ground))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, _| this.press_taken = true))
                .when(!glass, |d| if plate.is_some() { d.child(hover_layer(id)).bg(theme.background.blend(hover.opacity(hover.a * lit(id)))) } else { d.lights(id, hover) })
                .when(glass, |d| d.rounded_full().children(crate::glass::plate_as(match id {
                    "strip-close" => "close",
                    "strip-search" => "strip-search",
                    _ => "menu",
                }, 999., Some(theme.mode.is_dark()))))
                .children(crate::widgets::press_light(999.))
                .map(|d| if beside { d.managed_tooltip_at(gpui_component::Placement::Right, move |window, cx| tip(label.clone(), window, cx)) } else { d.managed_tooltip(move |window, cx| tip(label.clone(), window, cx)) })
                .child(if glass { crate::glass::icon(icon, f32::from(icon_size), theme.foreground.opacity(0.86)) } else { Icon::default().path(icon).with_size(icon_size).text_color(theme.muted_foreground).into_any_element() })
        };
        let row_y = px(1.) + FRAME / 2. + (titlebar_h() - strip_btn()) / 2.;
        let rail_x = rail_w() / 2. - rail_entry() / 2.;
        let strip_left = if cfg!(target_os = "macos") { TRAFFIC_W + px(2.) } else { px(10.).max(CORNER.get().width + px(6.)) };
        // In a compact window the two go to the ends of the tabs' row as
        // the note's page comes: the sidebar's at its left, where the way
        // back is looked for, the search's at its right.
        // In a compact window the sidebar's button is the note's page's:
        // at its title row's left end, a finger's size, and it goes with
        // the page as the drawer comes, so it is in the strip of the page
        // left in sight, where a press puts the drawer away. There is no
        // search's button there: Search is in the bar at the page's foot
        // and among the tools at the drawer's (`render_foot_bar`,
        // `render_side_tools`).
        let hand_y = (HAND_TITLE_H - size) / 2.;
        let at = |i: f32| {
            if compact {
                return (self.card_x + self.lead() + size * i, hand_y);
            }
            // Round plates of glass stand apart, as the system's do.
            let pitch = strip_btn() + if glass { px(6.) } else { px(0.) };
            let (x, y) = (strip_left + pitch * i, row_y);
            let (rx, ry) = (rail_x, rail_top() + (rail_entry() + rail_gap()) * i);
            (rx + (x - rx) * k, ry + (y - ry) * k)
        };
        let ((sx, sy), (qx, qy)) = (at(0.), at(1.));
        let strip_at = self.strip_at.clone();
        if compact {
            self.scrollers.fixed(strip_at.clone());
        }
        // A compact window's file has a close button at the row's right
        // end, the menu button's twin: it closes what the foot bar's menu
        // closes, and goes under the drawer's dim as the drawer comes. While a
        // name is written on the vault's page it lets that go.
        let naming = compact && self.naming();
        let close = (compact && (self.shown.is_some() || naming)).then(|| {
            let close_at = self.close_at.clone();
            self.scrollers.fixed(close_at.clone());
            crate::glass::show("close", 1. - k);
            let x = self.card_x + px(self.card_w) - strip_end() - size;
            button("strip-close", "icons/close.svg", if naming { t("Cancel") } else { t("Close Tab") }.into())
                .absolute()
                .left(x)
                .top(hand_y)
                .when(!glass, |d| d.opacity(1. - k))
                .child(canvas(move |b, _, _| close_at.set(b), |_, _, _, _| ()).absolute().top_0().left_0().size_full())
                .on_click(cx.listener(move |this, e: &ClickEvent, window, cx| {
                    swallow_click(window, cx);
                    if e.click_count() > 1 {
                        return;
                    }
                    if naming {
                        this.cancel_naming(window, cx);
                    } else if let Some(path) = this.shown.clone() {
                        this.close_tab(&path, window, cx);
                    }
                }))
        });
        // A name written in the drawer is let go by the button beside it, the
        // one thing lit there.
        let lets_go = naming && self.sidebar_open;
        // On a folder's page of the vault's it is the way back.
        let back = compact && self.hand_back().is_some();
        let (side_icon, side_label) = if lets_go { ("icons/close.svg", t("Cancel")) } else if back { ("icons/chevron-left.svg", t("Back")) } else { ("icons/panel-left.svg", t("Sidebar (⌘⇧B)")) };
        div()
            .absolute()
            .top_0()
            .left_0()
            .child(button("strip-sidebar", side_icon, side_label.into()).absolute().left(sx).top(sy).child(canvas(move |b, _, _| strip_at.set(b), |_, _, _, _| ()).absolute().top_0().left_0().size_full()).on_click(cx.listener(move |this, e: &ClickEvent, window, cx| {
                swallow_click(window, cx);
                // A finger's second tap in a row is the first one again,
                // sent before the drawer was seen to move.
                if cfg!(target_os = "ios") && e.click_count() > 1 {
                    return;
                }
                // A tap is a finger lifted: no swipe is under way, and one
                // still held (its end lost to the system) held the drawer
                // where it was left, every press of this button drawing
                // nothing until the next swipe. It goes, the drawer taken
                // as it was seen.
                if lets_go {
                    return this.cancel_naming(window, cx);
                }
                if back {
                    return this.hand_go_back(cx);
                }
                if let Some(pulled) = this.side_pull.take() {
                    crate::trace::stamp(&format!("stale pull {pulled}"));
                    this.side_swipe = None;
                    this.side_anim = None;
                    this.sidebar_open = pulled > 0.5;
                }
                this.toggle_sidebar(window, cx)
            })))
            .children(close)
            .children(person)
            .when(!compact, |d| {
                d.child(button("strip-search", "icons/search.svg", t("Search (⌘K)").into()).absolute().left(qx).top(qy).on_click(cx.listener(|this, _, window, cx| {
                    swallow_click(window, cx);
                    this.toggle_search(window, cx)
                })))
            })
    }

    /// The window's top is the app's to drag by: a press on it moves the
    /// window once the pointer moves with the button down, unless a tab
    /// or a button on the strip took the press first (`press_taken`: a
    /// child's listener runs before its parent's, and a tab's press is
    /// the start of its own drag), and a double click is the title bar's.
    fn drag_region(el: Div, cx: &mut Context<Self>) -> Div {
        el.on_mouse_down(
            MouseButton::Left,
            cx.listener(|this, ev: &MouseDownEvent, window, _| {
                this.win_move = !std::mem::take(&mut this.press_taken);
                if this.win_move && ev.click_count == 2 {
                    this.win_move = false;
                    window.titlebar_double_click();
                }
            }),
        )
        .on_mouse_move(cx.listener(|this, ev: &MouseMoveEvent, window, _| {
            if !this.win_move {
                return;
            }
            this.win_move = false;
            if ev.pressed_button == Some(MouseButton::Left) {
                window.start_window_move();
            }
        }))
    }

    /// A notice: a pill hung under the strip, over the page, coming and
    /// going over a moment, in the danger's ink, or quiet when it is news
    /// (an icon before it) or says something is done (a press from the
    /// file). It takes no room: the page under it never moves, as a line
    /// opened under the strip moved the whole note down.
    fn render_notice(&self, theme: &gpui_component::Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        const NOTICE_H: f32 = 30.;
        let moving = self.motion.amount("notice", self.notice.is_some(), cx);
        let n = self.notice.clone().or_else(|| moving.and_then(|_| self.last_notice.clone()))?;
        let done = n.done.clone();
        let (seen, ask) = (n.seen.clone(), n.ask.clone());
        let quiet = done.is_some() || n.icon.is_some();
        // Beside its answers where the page has room for both.
        let beside = |words: &str| file_view::ribbon::measure(words, hand(12.5), FontWeight::NORMAL, cx);
        let answers = match &ask {
            Some(Ask::Links) => beside(t("Update Links")),
            Some(Ask::Undo(_)) => beside(t("Undo")),
            _ => beside(t("Move to Assets")) + beside(t("Leave Them")) + 50.,
        };
        let needs = beside(&n.words) + answers + 100.;
        // Undo is a word, and stands beside its line on a phone too.
        let undo = matches!(ask, Some(Ask::Undo(_)));
        // With less room than its line asks it is said in two, and not cut.
        let wraps = undo && needs > self.page_w * 0.9;
        let stacked = ask.is_some() && !undo && (crate::widgets::compact() || needs > self.page_w * 0.9);
        let pill = h_flex()
            .id("notice")
            .occlude()
            .h(px(hand(NOTICE_H)))
            .max_w(relative(0.9))
            .flex_shrink_0()
            .items_center()
            .gap(px(hand(7.)))
            .px(px(hand(14.)))
            .rounded_full()
            .when(stacked, |d| d.h_auto().flex_col().items_start().gap(px(12.)).p(px(14.)).rounded(px(22.)))
            .bg(theme.popover)
            .border_1()
            .border_color(theme.border)
            .shadow(crate::widgets::float_shadow(theme))
            .text_size(px(hand(12.5)))
            .text_color(if quiet { mix(theme.muted_foreground, theme.foreground, if done.is_some() || !seen.is_empty() { lit("notice") } else { 0. }) } else { theme.danger })
            .child(hover_layer("notice"))
            .when_some(n.icon.filter(|_| !stacked), |d, icon| d.child(Icon::default().path(icon).with_size(px(hand(14.))).text_color(theme.muted_foreground)))
            .when_some(done, |d, file| {
                d.cursor_pointer().on_click(move |_, window, cx| {
                    swallow_click(window, cx);
                    crate::sys::reveal(&file);
                })
            })
            .when(!seen.is_empty(), |d| {
                d.cursor_pointer().children(crate::widgets::press_light(999.)).on_click(cx.listener(move |this, _, window, cx| {
                    swallow_click(window, cx);
                    this.show_in_assets(seen.clone(), window, cx);
                }))
            })
            .child(div().min_w_0().map(|d| if stacked { d.w_full().px(px(4.)).line_height(relative(1.4)) } else if wraps { d.flex_1().line_height(relative(1.35)).line_clamp(2) } else { d.truncate() }).child(n.words))
            .when(undo, |d| {
                let go = small_pill("files-undo", "icons/arrow-back-up.svg", t("Undo"), Press::Quiet, false, theme).on_click(cx.listener(|this, _, window, cx| {
                    swallow_click(window, cx);
                    this.notice = None;
                    this.files_step(false, window, cx);
                }));
                let d = if wraps { d.h_auto().min_h(px(hand(NOTICE_H + 8.))).py(px(8.)).rounded(px(hand(20.))) } else { d.h(px(hand(NOTICE_H + 8.))) };
                d.pr(px(hand(6.))).child(go.ml(px(6.)).flex_shrink_0())
            })
            .when_some(ask.filter(|_| !undo), |d, ask| {
                let Ask::Loose(root) = ask else {
                    let go = small_pill("links-update", "icons/link.svg", t("Update Links"), Press::Primary, false, theme).on_click(cx.listener(move |this, _, window, cx| {
                        swallow_click(window, cx);
                        this.update_links(cx);
                    }));
                    return if stacked { d.child(h_flex().w_full().justify_end().child(go)) } else { d.h(px(hand(NOTICE_H + 8.))).pr(px(6.)).child(go.ml(px(6.))) };
                };
                let (yes, no) = (root.clone(), root);
                let yes = small_pill("loose-move", "icons/image.svg", t("Move to Assets"), Press::Primary, false, theme).on_click(cx.listener(move |this, _, window, cx| {
                    swallow_click(window, cx);
                    this.loose_answered(&yes, true, cx);
                }));
                let no = small_pill("loose-leave", "icons/close.svg", t("Leave Them"), Press::Quiet, false, theme).on_click(cx.listener(move |this, _, window, cx| {
                    swallow_click(window, cx);
                    this.loose_answered(&no, false, cx);
                }));
                // A narrow page does not hold the question beside its
                // answers: they stand under it.
                if stacked {
                    return d.child(h_flex().w_full().justify_end().flex_wrap().gap(px(8.)).child(no).child(yes));
                }
                d.h(px(hand(NOTICE_H + 8.))).pr(px(6.)).child(yes.ml(px(6.))).child(no)
            });
        let k = moving.unwrap_or(1.);
        Some(div().absolute().top(px(8.)).left_0().right_0().flex().justify_center().opacity(k).child(pill).children(moving.map(|_| crate::widgets::next_frame())).into_any_element())
    }

    /// A question about a vault no longer shown is not asked.
    fn forget_question(&mut self) {
        self.asking = None;
        self.notice.take_if(|n| n.ask.is_some());
        self.intake.loose = 0;
    }

    /// What the editor holds of a note open in a tab, changes and all.
    #[cfg(target_os = "ios")]
    pub(crate) fn text_of_tab(&self, path: &Path, cx: &App) -> Option<String> {
        self.tabs.iter().find(|t| t.path == path).map(|t| t.note.text(cx))
    }

    /// From the vault's page back to the tab shown last, or the row's
    /// last; with no tab open, the page stays.
    fn show_back(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let back = self.last_shown.clone().filter(|p| self.tabs.iter().any(|t| t.path == *p)).or_else(|| self.tabs.last().map(|t| t.path.clone()));
        if let Some(back) = back {
            self.show_tab(&back, window, cx);
        }
    }

    /// The wordmark's press and ⌘⇧H, as Emaki's: the vault's page from a
    /// tab, and from the vault's page back to the tab it was left from
    /// (`show_back`), so presses go to and fro. In a compact window the
    /// page comes forward from the drawer, as a note picked there does.
    fn home_toggle(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.vault.is_none() {
            return;
        }
        if self.shown.is_some() {
            self.show_home(window, cx);
        } else {
            self.show_back(window, cx);
        }
        self.page_forward(window, cx);
    }

    /// The vault's page, with every tab left open.
    pub(crate) fn show_home(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.shown.is_none() {
            return;
        }
        self.find_over(window, cx);
        if let Some(ix) = self.shown_index() {
            self.tabs[ix].waits = false;
        }
        self.last_shown = self.shown.take();
        window.focus(&self.focus, cx);
        self.save_ui(window);
        cx.notify();
    }

    /// The bar at a compact window's foot, over the note's page and above
    /// the home indicator, where a thumb reaches: Search, Reading and
    /// More, the menu of the file showing (`entry_menu`, the one its row
    /// in the sidebar opens), which rises from the bar. More keeps its
    /// place with no note showing, dimmed, so the bar is one width. It
    /// goes while the keyboard is out, which has the window's foot then,
    /// and there is none before a vault, with nothing to search or to
    /// make a note in.
    fn render_foot_bar(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.hand_home() {
            return self.hand_foot(cx);
        }
        if !self.compact {
            return None;
        }
        let on = self.foot_bar_on();
        let theme = cx.theme().clone();
        let wash = theme.foreground.opacity(0.08);
        // On glass the bar is the system's plate and its icons the plate's
        // marks (`glass.rs`); elsewhere a round bar of the popover's ground.
        let glass = crate::glass::on();
        let ink = theme.foreground.opacity(if glass { 0.86 } else { 0.8 });
        let (note, reads) = (self.shown.is_some(), self.reads_shown());
        let button = |id: &'static str, icon: &'static str, lit: bool, dim: bool| {
            div()
                .id(id)
                .relative()
                .size(px(FOOT_BAR_H - 8.))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .when(!glass, |d| d.lights_or(id, lit, wash, wash))
                .children(lit.then(|| crate::glass::wash(wash, 999.)).flatten())
                .children(crate::widgets::press_light(999.))
                .child(crate::glass::icon(icon, 22., if dim { ink.opacity(0.3) } else { ink }))
        };
        let listed = note && self.menus.open.as_ref().is_some_and(|m| m.what == "entry") && self.pressed.is_some() && self.pressed == self.shown;
        let place = self.foot_at.clone();
        let bar = h_flex()
            .id("foot-bar")
            .relative()
            .occlude()
            .h(px(FOOT_BAR_H))
            .px(px(4.))
            .gap(px(8.))
            .items_center()
            .rounded_full()
            .border_1()
            .border_color(gpui::transparent_black())
            .when(!glass, |d| d.bg(theme.popover).border_color(theme.border).shadow(float_shadow(&theme)))
            .children(crate::glass::plate("foot", 999.))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            // Over a note it finds in the note, as Safari's finds in its page;
            // on the vault's page it searches the notes, as the drawer's does.
            .child(button("foot-search", "icons/search.svg", false, false).on_click(cx.listener(|this, _, window, cx| {
                swallow_click(window, cx);
                if this.shown.is_some() {
                    this.find_in_note(false, window, cx)
                } else {
                    this.open_search(window, cx)
                }
            })))
            // Reading: an open book, in the accent on a wash while notes read.
            .child(
                div()
                    .id("foot-reading")
                    .size(px(FOOT_BAR_H - 8.))
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .relative()
                    .when(reads && !glass, |d| d.bg(theme.primary.opacity(0.16)))
                    .children(reads.then(|| crate::glass::wash(theme.primary.opacity(0.18), 999.)).flatten())
                    .children(crate::widgets::press_light(999.))
                    .child(crate::glass::icon("icons/book-open.svg", 22., if reads { theme.link } else { ink }))
                    .on_click(cx.listener(|this, _, window, cx| {
                        swallow_click(window, cx);
                        this.toggle_reading(window, cx)
                    })),
            )
            .child(button("foot-more", "icons/menu.svg", listed, !note).when(!note, |d| d.cursor_default()).on_click(cx.listener(|this, _, window, cx| {
                swallow_click(window, cx);
                let Some(path) = this.shown.clone() else { return };
                let note = vault::is_note(&path);
                if this.menus.open.as_ref().is_some_and(|m| m.what == "entry") {
                    this.menus.close(cx);
                    cx.notify();
                    return;
                }
                // The menu's bottom right over the bar's top right, under the button pressed.
                let b = this.foot_at.get();
                this.menu_at = NameAt::Title;
                let lead = if this.editable(cx) { crate::insert::entries().into_iter().chain([Entry::Rule]).collect() } else { Vec::new() };
                this.show_entry_menu_led(path, point(b.right(), b.top() - px(6.)), lead, cx);
                if let Some(m) = this.menus.open.as_mut() {
                    m.corner = Anchor::BottomRight;
                    // Only a note has its name on its page, to be written anew there.
                    if !note {
                        m.entries.drain(..m.entries.iter().position(|e| matches!(e, Entry::Rule)).map_or(0, |ix| ix + 1));
                    }
                }
            })))
            .child(canvas(move |b, _, _| place.set(b), |_, _, _, _| ()).absolute().top_0().left_0().size_full())
            .into_any_element();
        let bar = match self.motion.amount("foot-bar", on, cx) {
            Some(shown) => {
                crate::glass::show("foot", shown);
                div().opacity(shown).child(bar).child(crate::widgets::next_frame()).into_any_element()
            }
            None if on => bar,
            None => return None,
        };
        // A swipe begun on it is no scroller's, only while it is drawn: gone
        // with the keyboard out, its last place was the bar over the keys,
        // and a swipe along that moved nothing.
        self.scrollers.fixed(self.foot_at.clone());
        Some(div().absolute().left_0().right_0().bottom(self.foot() + px(FOOT_BAR_GAP)).flex().justify_center().child(bar).into_any_element())
    }

    /// The room a button at an end of the tabs' row has: `toggle_w()`, and
    /// in a compact window a finger's, where the sidebar's button and the
    /// search's stand there.
    fn toggle_w(&self) -> Pixels {
        if self.compact { px(44.) } else { toggle_w() }
    }

    /// Where the title row of the card begins, from the card's left: the
    /// room its ends keep, and in a compact window on a Mac past the
    /// traffic lights, as much of them as the drawer leaves over the card.
    fn lead(&self) -> Pixels {
        if cfg!(target_os = "macos") && self.compact {
            return (TRAFFIC_W + px(2.) - self.card_x).max(strip_end());
        }
        if self.compact && CORNER.get().width > px(0.) {
            return (CORNER.get().width + px(6.) - self.card_x).max(strip_end());
        }
        strip_end()
    }

    /// Where what shows is: the note or the asset, its folders from the
    /// vault's name; with none open the vault's own place, and before a
    /// vault the container's.
    pub(crate) fn place_shown(&self) -> Option<PlaceShown> {
        let root = self.vault_root().map(Path::to_path_buf).or_else(|| self.container())?;
        Some(match &self.shown {
            Some(path) => {
                let folder = path.parent().and_then(|d| d.strip_prefix(&root).ok()).map(|d| d.to_string_lossy().to_string()).unwrap_or_default();
                let vault = root.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                let parents = if folder.is_empty() { format!("{vault}/") } else { format!("{vault}/{folder}/") };
                PlaceShown { icon: if vault::is_note(path) { "icons/file-text.svg" } else { "icons/file.svg" }, parents, name: Self::tab_title(path), path: path.clone() }
            }
            None => {
                let shown = crate::sys::short_path(&root);
                let (parents, name) = match shown.rfind('/') {
                    Some(at) => (shown[..at + 1].to_string(), shown[at + 1..].to_string()),
                    None => (String::new(), shown),
                };
                PlaceShown { icon: "icons/folder.svg", parents, name, path: root }
            }
        })
    }

    /// The path in the middle of a compact window's title row, a press
    /// away from the file manager. A wide window has it on More's first
    /// line (`open_more`).
    fn render_path(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let PlaceShown { icon, parents, name, path: target } = self.place_shown()?;
        let gone = self.shown_file().is_some_and(|n| n.gone(cx));
        let theme = cx.theme().clone();
        let hover_bg = theme.muted;
        let chip = h_flex()
            .id("path-chip")
            .max_w_full()
            .min_w_0()
            .h(px(if crate::widgets::in_hand() { 32. } else { 22. }))
            .px(px(8.))
            .gap(px(6.))
            .items_center()
            .rounded(px(6.))
            .cursor_pointer()
            .lights("path-chip", hover_bg)
            .children(crate::widgets::press_light(6.))
            .font_family(self.look.mono_family.clone())
            // Eleven points is small print on an iPhone, where the path
            // is the title row's middle.
            .text_size(px(if crate::widgets::in_hand() { 14. } else { 11. }))
            .managed_tooltip(|window, cx| tip(t(crate::sys::REVEAL_LABEL), window, cx))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Right, cx.listener({
                let target = target.clone();
                move |this, ev: &MouseDownEvent, window, cx| {
                    swallow_click(window, cx);
                    this.show_path_menu(target.clone(), ev.position, cx);
                }
            }))
            .on_click(cx.listener(move |_, _, window, cx| {
                swallow_click(window, cx);
                crate::sys::reveal(&target);
            }))
            .child(Icon::default().path(icon).with_size(px(if crate::widgets::in_hand() { 14. } else { 12. })).text_color(theme.muted_foreground).flex_shrink_0())
            .child(h_flex().min_w_0().child(div().min_w_0().truncate().text_color(theme.muted_foreground).child(parents)).child(div().flex_shrink_0().max_w_full().truncate().font_weight(FontWeight::MEDIUM).text_color(theme.foreground).when(gone, |d| d.line_through()).child(name)));
        Some(h_flex().w_full().h(px(crate::widgets::hand(30.))).flex_shrink_0().px(px(6.)).justify_center().items_center().child(chip).into_any_element())
    }

    /// The note's source beside it, or put away: ⌘⇧M, the View menu and
    /// the strip's button, for every note, and kept. The keyboard goes
    /// with it: in the note as it opens, it goes to the same place in the
    /// source; in the source as it goes, back to the note.
    pub(crate) fn toggle_source(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // A press with no note to show has nothing to change: the switch stays
        // as it is, on or off, for the next one.
        if !self.note_shown() {
            return;
        }
        let was = self.panes_now();
        self.source_on = !self.source_on;
        self.pane_asked(Pane::Source, self.source_on, cx);
        self.panes_moved(was);
        if let Some(note) = self.shown_file().filter(Note::is_note) {
            if !self.source_shown() {
                note.back_from_source(window, cx);
                note.source_away(cx);
            } else if note.focused(window, cx) {
                note.go_to_source(&self.look, &Self::source_menu(cx), window, cx);
            }
        }
        self.save_ui(window);
        cx.notify();
    }

    /// How far the source pane is out, 0 to 1, eased on the window's clock.
    fn source_t(&self) -> f32 {
        let to = if self.source_shown() { 1. } else { 0. };
        self.source_anim.filter(|g| !g.done()).map_or(to, |g| g.now())
    }

    fn source_moving(&self) -> bool {
        self.source_anim.is_some_and(|g| !g.done())
    }

    /// The source pane's width when all the way out, in a card this wide:
    /// where its edge was dragged to, each side keeping its least; never
    /// dragged, half of the card, or as much as the note cannot take
    /// (`note_fills`), so on a wide screen the note stands as wide as it
    /// is alone. In a card too narrow for both, half of it. With Emaki at
    /// the other side it is its part of the two (`panes_beside`), as far
    /// as that is out, so neither jumps as the other comes or goes.
    fn source_full_w(&self, card_w: f32) -> f32 {
        let alone = self.source_alone(card_w);
        let beside = self.panes_beside(card_w).0;
        (alone + (beside - alone) * self.emaki_t()).round()
    }

    fn source_alone(&self, card_w: f32) -> f32 {
        if card_w < SOURCE_LEAST + NOTE_LEAST {
            return card_w / 2.;
        }
        let held = |w: f32| w.clamp(SOURCE_LEAST, card_w - NOTE_LEAST);
        match self.source_share {
            Some(share) => held(card_w * share),
            None => held(card_w / 2.).max(card_w - self.note_fills(card_w, 1)),
        }
    }

    /// The most the note and the gaps round it take of a card this wide
    /// before its sheet is wider than it is alone, with one pane beside it
    /// or two: the sheet, the gap to each pane and the margin at a side
    /// with none.
    fn note_fills(&self, card_w: f32, panes: usize) -> f32 {
        sheet_width(card_w - 2. * self.sheet_margin(), f32::MAX) + self.note_gaps(panes)
    }

    /// The room round the sheet, across: the gap to each pane beside it
    /// and the page's margin at a side with none.
    fn note_gaps(&self, panes: usize) -> f32 {
        match panes {
            0 => 2. * self.sheet_margin(),
            1 => PANE_GAP + self.sheet_margin(),
            _ => 2. * PANE_GAP,
        }
    }

    /// The source's width and Emaki's with both out: each as wide as it
    /// was dragged to be, as far as the other and the note leave it its
    /// least. One never dragged takes what the note cannot; with neither
    /// dragged the two share it.
    fn panes_beside(&self, card_w: f32) -> (f32, f32) {
        let emaki = self.emaki_w.unwrap_or(crate::emaki::EMAKI_W).min(card_w - SOURCE_LEAST - NOTE_BETWEEN).max(crate::emaki::EMAKI_LEAST);
        // Half of what Emaki leaves, the note the other half.
        let source = self.source_share.map_or((card_w - emaki) / 2., |share| card_w * share).min(card_w - emaki - NOTE_BETWEEN).max(SOURCE_LEAST);
        let room = card_w - self.note_fills(card_w, 2);
        let (source, emaki) = match (self.source_share, self.emaki_w) {
            (None, None) => shared_out(source, emaki, room),
            (Some(_), None) => (source, emaki.max(room - source)),
            (None, Some(_)) => (source.max(room - emaki), emaki),
            (Some(_), Some(_)) => (source, emaki),
        };
        (source.min(card_w / 2.), emaki)
    }

    /// An edge between the note and a pane taken hold of: with both panes
    /// out, the widths they stand at are the ones asked from here, so the
    /// other one stays as it is while this one is dragged.
    fn hold_panes(&mut self) {
        if self.source_shown() && self.emaki_on {
            let (source, emaki) = self.panes_beside(self.card_w);
            (self.source_share, self.emaki_w) = (Some(source / self.card_w), Some(emaki));
        }
    }


    /// The source's menu is its own.
    fn source_menu(_: &mut Context<Self>) -> note::SourceMenu {}

    /// The source pane at the page's left, `w` wide at this draw: a sheet
    /// as the note's is, its words at the width it has all the way out,
    /// so they do not wrap anew as it slides.
    ///
    /// The sheet stands whole at the note's top and foot, and the words
    /// scroll in it (`render_note`). The editor keeps its own offset, so
    /// the fades go by what is left to scroll (`scroll_room`). Its find
    /// bar is the toolkit's, drawn as the note's is.
    fn render_source(&mut self, w: f32, full_w: f32, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if w < 1. {
            return None;
        }
        let note = self.shown_file().filter(Note::is_note)?;
        let source = note.source(&self.look, &Self::source_menu(cx), window, cx);
        let theme = cx.theme().clone();
        let shown = self.source_t();
        // The sheet's own fades at its edges, by what is left to scroll
        // past each.
        let (room, over) = (source.room.clone(), source.room);
        let ground = crate::look::source_ground(&theme);
        let round = px(SHEET_R - 1.);
        let foot = Corners { bottom_left: round, bottom_right: round, ..Default::default() };
        Some(
            div()
                .w(px(w))
                .h_full()
                .flex_shrink_0()
                .overflow_hidden()
                // An iPad's sheet ends over the tools at the page's foot.
                .pb(px(self.tools_room(cx).max(self.sheet_margin())))
                .pt(px(self.sheet_top))
                .opacity(shown)
                .child(
                    div().w(px(full_w)).h_full().pl(SHEET_MARGIN).child(
                        div()
                            .size_full()
                            .relative()
                            .rounded(px(SHEET_R))
                            .border_1()
                            .border_color(theme.border)
                            .bg(ground)
                            .overflow_hidden()
                            // A press in it is its own, not the margin's.
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .pt(px(SOURCE_HEAD))
                            .pb(px(BAR_INSET))
                            .map(|d| {
                                let at = self.source_at.clone();
                                d.child(canvas(move |b, _, _| at.set(b), |_, _, _, _| ()).absolute().inset_0())
                            })
                            .child(source.words)
                            // Under an open find bar its words end at the
                            // bar, with no fade of the sheet's over it.
                            .when(!source.finds, |d| d.child(div().absolute().left_0().right_0().top(px(SOURCE_HEAD)).h(FADE_H).child(edge_fade_by(move |cx| over(cx), ground, true, Corners::default()))))
                            .child(edge_fade_by(move |cx| room(cx), ground, false, foot)),
                    ),
                )
                .into_any_element(),
        )
    }

    /// The edge between the source and the note, which takes a drag as
    /// the sidebar's does: the source as wide as where the pointer is,
    /// between its least and the note's; a double click shares the page
    /// half and half. A line of the accent lights on it under the pointer.
    fn render_source_grip(&self, x: f32, cx: &mut Context<Self>) -> impl IntoElement {
        let line = cx.theme().primary.opacity(0.55);
        let held = self.source_drag;
        div()
            .id("source-grip")
            .absolute()
            .top(SHEET_MARGIN)
            .bottom(SHEET_MARGIN)
            .left(px(x + self.page_pad.0 / 2.) - SIDEBAR_GRIP / 2.)
            .w(SIDEBAR_GRIP)
            .occlude()
            .pointer(Cursor::ColumnWidth)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseDownEvent, window, cx| {
                    swallow_click(window, cx);
                    if ev.click_count == 2 {
                        this.source_drag = false;
                        this.source_share = None;
                        this.save_ui(window);
                    } else {
                        this.hold_panes();
                        this.source_drag = true;
                    }
                    cx.notify();
                }),
            )
            .child(div().absolute().top(CARD_R).bottom(CARD_R).left(SIDEBAR_GRIP / 2. - px(1.)).w(px(2.)).rounded(px(1.)).bg(line.opacity(line.a * lit("source-grip").max(chosen("source-grip", held)))))
            .child(hover_layer("source-grip"))
            .when(held, |d| d.child(canvas(|_, _, _| (), |_, _, window, _| window.set_window_cursor_style(Cursor::ColumnWidth.style())).absolute().size_0()))
    }

    /// The pointer moved with the source's edge held.
    fn source_drag_to(&mut self, e: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if e.pressed_button != Some(MouseButton::Left) {
            self.source_drag_end(window, cx);
            return;
        }
        // With Emaki out it holds its width.
        let least = SOURCE_LEAST;
        let most = self.card_w - if self.emaki_on { self.panes_beside(self.card_w).1 + NOTE_BETWEEN } else { NOTE_LEAST };
        if most >= least {
            let x = f32::from(e.position.x - self.card_x) - self.page_pad.0 / 2.;
            self.source_share = Some(x.clamp(least, most) / self.card_w);
            cx.notify();
        }
    }

    fn source_drag_end(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.source_drag) {
            self.save_ui(window);
            cx.notify();
        }
    }

    /// The sheet's width, in the room between the page's margins or its
    /// gaps to the panes beside it, as the words' column goes by it: what
    /// it is alone in this window, and never over that room. A width over it, left to `max_w_full` to
    /// cut, was laid out first as it was asked and then again as the room
    /// cut it: beside the source pane the whole note was laid out twice
    /// at every frame, each layout taking the other's place in the
    /// editor's one kept layout (`docs/optimize.md`).
    fn sheet_w(&self) -> f32 {
        sheet_width(self.card_w - 2. * self.sheet_margin(), self.page_w - self.page_pad.0 - self.page_pad.1)
    }

    /// How wide the sheet itself is drawn. Alone it is its column. Beside a
    /// pane it fills the room between that and the page's edge, or between
    /// the two panes, so the gaps stay as they are however narrow a pane is
    /// dragged, and its column stands in its middle no wider than it is
    /// alone, as emaki's conversation stands between its panels. Figured
    /// from the widths with each pane all the way in and all the way out,
    /// so it goes straight from one to the other as a pane slides.
    fn sheet_full_w(&self) -> f32 {
        let column = self.sheet_w();
        if self.compact {
            return column;
        }
        let card = self.card_w;
        let (source, emaki) = (if self.note_shown() { self.source_t() } else { 0. }, if self.emaki.is_some() { self.emaki_t() } else { 0. });
        if source == 0. && emaki == 0. {
            return column;
        }
        let one = card - self.note_gaps(1);
        let both = self.panes_beside(card);
        let stands = [sheet_width(card - self.note_gaps(0), f32::MAX), one - self.source_alone(card), one - self.emaki_alone(card), card - self.note_gaps(2) - both.0 - both.1];
        between(stands, source, emaki).min(self.page_w - self.page_pad.0 - self.page_pad.1).max(column).round()
    }

    /// Emaki's panel at the page's right, or put away: ⌘⇧A, the View menu
    /// and the strip's button. The keyboard goes with it, and back to the
    /// note as it goes.
    pub(crate) fn toggle_emaki(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // With no vault there is no folder to open one in; one open still
        // goes away.
        let root = self.vault_root().map(Path::to_path_buf);
        if !cfg!(target_os = "macos") || (root.is_none() && !self.emaki_on) {
            return;
        }
        let was = self.panes_now();
        self.emaki_on = !self.emaki_on;
        self.pane_asked(Pane::Emaki, self.emaki_on, cx);
        self.panes_moved(was);
        match root.filter(|_| self.emaki_on) {
            Some(root) => {
                let panel = self.emaki_panel(root, window, cx);
                panel.update(cx, |e, cx| e.set_open(true, cx));
                window.focus(&panel.focus_handle(cx), cx);
            }
            None => {
                let had = self.emaki.as_ref().is_some_and(|e| e.focus_handle(cx).is_focused(window));
                self.emaki_gone(cx);
                if had {
                    self.keys_to_note(window, cx);
                }
            }
        }
        self.save_ui(window);
        cx.notify();
    }

    fn keys_to_note(&self, window: &mut Window, cx: &mut Context<Self>) {
        match self.shown_file() {
            Some(note) => note.focus(window, cx),
            None => window.focus(&self.focus, cx),
        }
    }

    /// A pane was asked for or put away by the person: asked for, it is
    /// the last to give its room up, and the other goes where the two do
    /// not fit, and is back once there is room, as one put away by the card's
    /// width is: each is on until its own button turns it off.
    fn pane_asked(&mut self, pane: Pane, on: bool, cx: &mut Context<Self>) {
        if self.pane_away == Some(pane) {
            self.pane_away = None;
        }
        if on {
            self.pane_rank = if pane == Pane::Source { [Pane::Source, Pane::Emaki] } else { [Pane::Emaki, Pane::Source] };
            if let Some(unfit) = pane_unfit(self.pane_rank, |p| self.pane_wanted(p), self.card_w) {
                self.pane_go(unfit, false, cx);
                self.pane_away = Some(unfit);
            }
        }
    }

    /// Whether a pane is asked for on what shows now.
    fn pane_wanted(&self, pane: Pane) -> bool {
        match pane {
            Pane::Source => self.source_shown(),
            Pane::Emaki => self.emaki_on,
        }
    }

    fn pane_go(&mut self, pane: Pane, on: bool, cx: &mut Context<Self>) {
        match pane {
            Pane::Source => self.source_on = on,
            Pane::Emaki => {
                self.emaki_on = on;
                if !on {
                    self.emaki_gone(cx);
                } else if let Some(e) = self.emaki.clone() {
                    e.update(cx, |e, cx| e.set_open(true, cx));
                }
            }
        }
    }

    /// The panes by the card's width, at each draw, as Emaki's side panels
    /// go by its window's: the one asked for first gives its room up where
    /// the two no longer fit beside the note, and comes back once they do,
    /// a little past it. What the keyboard was in gives it to the note.
    fn fit_panes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.compact || self.card_w <= 0. {
            return;
        }
        let was = self.panes_now();
        if let Some(unfit) = pane_unfit(self.pane_rank, |p| self.pane_wanted(p), self.card_w) {
            let had = match unfit {
                Pane::Emaki => self.emaki.as_ref().is_some_and(|e| e.focus_handle(cx).is_focused(window)),
                Pane::Source => self.shown_tab().is_some_and(|t| t.note.in_source(window, cx)),
            };
            self.pane_go(unfit, false, cx);
            self.pane_away = Some(unfit);
            if had {
                let this = cx.entity();
                window.defer(cx, move |window, cx| this.update(cx, |s, cx| s.keys_to_note(window, cx)));
            }
        } else if let Some(pane) = self.pane_away.filter(|p| pane_back(*p, |p| self.pane_wanted(p), self.card_w)) {
            self.pane_away = None;
            self.pane_go(pane, true, cx);
        } else {
            return;
        }
        self.panes_moved(was);
        window.request_animation_frame();
    }

    /// Emaki's panel, made the first time it is asked for, and what it
    /// asks of the window.
    fn emaki_panel(&mut self, root: PathBuf, window: &mut Window, cx: &mut Context<Self>) -> Entity<EmakiPanel> {
        if let Some(e) = &self.emaki {
            return e.clone();
        }
        let panel = cx.new(|cx| EmakiPanel::new(root, window, cx));
        self._emaki_sub = Some(cx.subscribe_in(&panel, window, |this: &mut Self, _, ev: &EmakiEvent, window, cx| match ev {
            EmakiEvent::Away => {
                if this.emaki_on {
                    this.toggle_emaki(window, cx);
                }
            }
            EmakiEvent::Open(path) => this.open_from_emaki(path.clone(), window, cx),
        }));
        self.emaki = Some(panel.clone());
        panel
    }

    /// A file of the vault's followed in Emaki's panel: in a tab here, the
    /// panel staying.
    fn open_from_emaki(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if !path.is_file() {
            return;
        }
        if vault::is_note(&path) {
            self.open_note(path, window, cx);
        } else {
            self.open_asset(path, window, cx);
        }
    }

    /// Emaki's panel told it is put away, its sessions kept. It is drawn
    /// while it goes: once more when it has.
    fn emaki_gone(&mut self, cx: &mut Context<Self>) {
        if let Some(emaki) = self.emaki.clone() {
            emaki.update(cx, |e, cx| e.set_open(false, cx));
        }
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SLIDE + Duration::from_millis(20)).await;
            let _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();
    }

    /// How far Emaki's panel is out, 0 to 1, eased on the window's clock.
    fn emaki_t(&self) -> f32 {
        let to = if self.emaki_on { 1. } else { 0. };
        self.emaki_anim.filter(|g| !g.done()).map_or(to, |g| g.now())
    }

    /// Whether the source pane shows: asked for, on a note.
    fn source_shown(&self) -> bool {
        self.source_on && self.note_shown()
    }

    /// What shows of the two, and how far out each is, before a change.
    fn panes_now(&self) -> ((bool, f32), (bool, f32)) {
        ((self.source_shown(), self.source_t()), (self.emaki_on, self.emaki_t()))
    }

    /// After a change, each pane whose showing changed comes or goes from
    /// where it stood.
    fn panes_moved(&mut self, ((source, s_at), (emaki, e_at)): ((bool, f32), (bool, f32))) {
        let to = |on: bool| if on { 1. } else { 0. };
        if self.source_shown() != source {
            self.source_anim = Some(Glide::going(s_at, to(self.source_shown()), SLIDE));
        }
        if self.emaki_on != emaki {
            self.emaki_anim = Some(Glide::going(e_at, to(self.emaki_on), SLIDE));
        }
    }

    fn emaki_moving(&self) -> bool {
        self.emaki_anim.is_some_and(|g| !g.done())
    }

    /// Emaki's width when all the way out, in a card this wide: its own,
    /// leaving the note its least, and never so narrow that the note
    /// would be wider than it is alone; in a card too narrow for both,
    /// half. With the source at the other side it is its part of the two,
    /// as far as that is out.
    fn emaki_full_w(&self, card_w: f32) -> f32 {
        let alone = self.emaki_alone(card_w);
        let beside = self.panes_beside(card_w).1.min(if card_w < crate::emaki::EMAKI_LEAST + NOTE_LEAST { alone } else { f32::MAX });
        (alone + (beside - alone) * self.source_t()).round()
    }

    fn emaki_alone(&self, card_w: f32) -> f32 {
        let least = crate::emaki::EMAKI_LEAST;
        if card_w < least + NOTE_LEAST {
            return card_w / 2.;
        }
        let held = |w: f32| w.clamp(least, card_w - NOTE_LEAST);
        match self.emaki_w {
            Some(w) => held(w),
            None => held(crate::emaki::EMAKI_W).max(card_w - self.note_fills(card_w, 1)),
        }
    }

    /// Emaki's panel at the page's right, `w` wide at this draw: a sheet
    /// as the source's is, full height, at the width it has all the way
    /// out, so nothing in it wraps anew as it slides.
    fn render_emaki(&mut self, w: f32, full_w: f32, cx: &mut Context<Self>) -> Option<AnyElement> {
        if w < 1. {
            return None;
        }
        let panel = self.emaki.clone()?;
        // Another vault opened: its folder is what the panel is for.
        if let Some(root) = self.vault_root().map(Path::to_path_buf) {
            panel.update(cx, |e, _| e.set_folder(root));
        }
        let theme = cx.theme().clone();
        Some(
            div()
                .w(px(w))
                .h_full()
                .flex_shrink_0()
                .overflow_hidden()
                .child(
                    div().w(px(full_w)).h_full().pr(SHEET_MARGIN).pt(px(self.sheet_top)).pb(SHEET_MARGIN).child(
                        div()
                            .size_full()
                            .rounded(px(crate::emaki::SHEET_R))
                            .border_1()
                            .border_color(theme.border)
                            .bg(theme.background)
                            .overflow_hidden()
                            // A press in it is its own, not the margin's.
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                            .child(panel),
                    ),
                )
                .into_any_element(),
        )
    }

    /// The edge between the note and Emaki's panel, as the source's: the
    /// panel as wide as from the pointer to the card's edge; a double
    /// click puts its width back.
    fn render_emaki_grip(&self, x: f32, cx: &mut Context<Self>) -> impl IntoElement {
        let line = cx.theme().primary.opacity(0.55);
        let held = self.emaki_drag;
        div()
            .id("emaki-grip")
            .absolute()
            .top(SHEET_MARGIN)
            .bottom(SHEET_MARGIN)
            .left(px(x - self.page_pad.1 / 2.) - SIDEBAR_GRIP / 2.)
            .w(SIDEBAR_GRIP)
            .occlude()
            .pointer(Cursor::ColumnWidth)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, ev: &MouseDownEvent, window, cx| {
                    swallow_click(window, cx);
                    if ev.click_count == 2 {
                        this.emaki_drag = false;
                        this.emaki_w = None;
                        this.save_ui(window);
                    } else {
                        this.hold_panes();
                        this.emaki_drag = true;
                    }
                    cx.notify();
                }),
            )
            .child(div().absolute().top(CARD_R).bottom(CARD_R).left(SIDEBAR_GRIP / 2. - px(1.)).w(px(2.)).rounded(px(1.)).bg(line.opacity(line.a * lit("emaki-grip").max(chosen("emaki-grip", held)))))
            .child(hover_layer("emaki-grip"))
            .when(held, |d| d.child(canvas(|_, _, _| (), |_, _, window, _| window.set_window_cursor_style(Cursor::ColumnWidth.style())).absolute().size_0()))
    }

    /// The pointer moved with the panel's edge held.
    fn emaki_drag_to(&mut self, e: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if e.pressed_button != Some(MouseButton::Left) {
            if std::mem::take(&mut self.emaki_drag) {
                self.save_ui(window);
                cx.notify();
            }
            return;
        }
        let w = f32::from(self.card_x) + self.card_w - f32::from(e.position.x) - self.page_pad.1 / 2.;
        let least = crate::emaki::EMAKI_LEAST;
        // As the source's edge: the source holds its width.
        let most = self.card_w - if self.source_shown() { self.panes_beside(self.card_w).0 + NOTE_BETWEEN } else { NOTE_LEAST };
        if most >= least {
            self.emaki_w = Some(w.clamp(least, most));
            cx.notify();
        }
    }

    // -- the page ---------------------------------------------------------------

    /// The note as a sheet on the page: a column of the card's ground
    /// with a hairline round it, on a tint of the muted shade with
    /// `SHEET_MARGIN` of it showing round the sheet, so the words' room
    /// and the margins read apart. It stands in the middle of the room the
    /// panes leave it, as wide as it is alone (`sheet_w`).
    ///
    /// The sheet stays whole and its words scroll in it, as in the panes
    /// beside it: each fades its words out at an edge with more beyond,
    /// has its scrollbar inside, and takes its find bar in at its top. A
    /// wheel over the page beside the sheet scrolls the note.
    fn render_note(&mut self, note: Note, field: Entity<TextareaState>, path: &Path, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let title: SharedString = Self::tab_title(path).into();
        let text_px = self.cfg.editor.text_sizes().note;
        let family = self.look.text_family.clone();
        let title_font = Font { family: family.clone(), features: FontFeatures::default(), fallbacks: self.look.text_fallbacks.clone(), weight: FontWeight::BOLD, style: FontStyle::Normal };
        let title_px = px(text_px * onyx_core::rhythm::TITLE * note.larger(cx));
        let line = (text_px * onyx_core::rhythm::LINE).round();
        // Where the words cannot change neither can the name; the two
        // draw alike, so a change of mode moves nothing.
        let refused = self.shown_tab().is_some_and(|t| t.refused.is_some());
        let title_el = if note.locked(cx) {
            div().text_size(title_px).line_height(relative(onyx_core::rhythm::TITLE_LINE)).child(self.look.styled_at(title, theme.foreground, FontWeight::BOLD)).into_any_element()
        } else {
            div()
                .id("note-title")
                .key_context(TITLE_CONTEXT)
                .on_action(cx.listener(|this, _: &Escape, window, cx| {
                    cx.stop_propagation();
                    this.drop_title(window, cx)
                }))
                // Not a press in the margin, which takes the keyboard back.
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
                .relative()
                .when(self.making.as_ref().is_some_and(|m| m.titled), |d| d.child(self.names_at()))
                .child(Textarea::new(&field).appearance(false).bordered(false).flush(true).on_secondary_click(Self::input_menu(&field, "edit", cx)).font(title_font).text_size(title_px).line_height(relative(onyx_core::rhythm::TITLE_LINE)).text_color(if refused { theme.danger } else { theme.foreground }).p_0())
                .into_any_element()
        };
        let sheet_w = self.sheet_full_w();
        let gutter = self.sheet_gutter();
        // The sheet wider than its column: as much more at either side of
        // the words, where a press is still theirs.
        let sides = ((sheet_w - self.sheet_w()) / 2.).max(0.);
        // A compact window's note is the page itself: no sheet's edge or
        // corners, and room at its foot for what stands over it there.
        let compact = self.compact;
        let ground = theme.background;
        // An iPad's tools float over the sheet's foot, and with the source
        // beside it both sheets end over them.
        let tools = self.tools_room(cx);
        let ends = if tools > 0. { (tools - self.sheet_margin()) * self.source_t() } else { 0. };
        let tools = (tools - self.sheet_margin()).max(0.) - ends;
        let foot_room = self.foot_room() + tools;
        // The page runs under the keyboard: what the caret keeps clear of
        // is the keyboard and the bar over it.
        let covered = self.keys_room() + tools + if self.keys_out { f32::from(self.foot()) } else { 0. };
        // The sheet's corners, where nothing over them rounds them.
        let round = if compact { px(0.) } else { px(SHEET_R - 1.) };
        let gap = px((line * 0.4).round());
        // The sheet inside its edge. The page's
        // height is the last draw's, or before the first the window's.
        let page_h = f32::from(self.note_room.get().size.height);
        let page_h = if page_h > 0. { page_h } else { f32::from(self.room.height) - 60. };
        let room = size(px(sheet_w - 2.), px((page_h - self.sheet_top - self.sheet_margin() - ends - 2.).max(80.)));
        let under = self.covered(window);
        let words = note.page(
            note::Page {
                id: "note-scroll",
                over: note::named(title_el, line, &theme),
                gap,
                sides: px(gutter + sides),
                top: px(if compact { (line * 0.5).round() } else { line }),
                foot: px(gutter + foot_room),
                covered,
                ground,
                head: Corners { top_left: round, top_right: round, ..Default::default() },
                round: Corners { bottom_left: round, bottom_right: round, ..Default::default() },
                bar: px(BAR_INSET),
                room,
                under,
            },
            window,
            cx,
        );
        let room = self.note_room.clone();
        div()
            .relative()
            .size_full()
            .child(canvas(move |b, _, _| room.set(b), |_, _, _, _| ()).absolute().top_0().left_0().size_full())
            .child(
                // A press in the margin, off the words, takes the keyboard
                // out of the editor: the note reads whole, with no caret.
                div()
                    .size_full()
                    .pt(px(self.sheet_top))
                    .pb(px(self.sheet_margin() + ends))
                    .pl(px(self.page_pad.0))
                    .pr(px(self.page_pad.1))
                    .on_mouse_down(MouseButton::Left, cx.listener(|this, _, window, cx| {
                        crate::trace::stamp("margin press");
                        window.focus(&this.focus, cx);
                        cx.notify();
                    }))
                    .map(|d| {
                        // Off the words the menu has what is Onyx's own.
                        d.on_mouse_down(MouseButton::Right, cx.listener(|this, ev: &MouseDownEvent, window, cx| {
                            swallow_click(window, cx);
                            this.menus.show("page", ev.position, page_entries());
                            cx.notify();
                        }))
                    })
                    .child(
                        v_flex()
                            .w(px(sheet_w))
                            .max_w_full()
                            .h_full()
                            .mx_auto()
                            .when(!compact, |d| d.rounded(px(SHEET_R)).border_1().border_color(theme.border).overflow_hidden())
                            .bg(theme.background)
                            .child(words.flex_1().min_h_0().w_full()),
                    ),
            )
            .into_any_element()
    }

    /// A wheel's event over the note, its source or a file, which they route
    /// themselves, unless something of the window's stands over them.
    fn note_wheel(&mut self, e: &ScrollEvent, on_card: bool, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let (page, source) = (self.note_room.get(), self.source_shown() && self.source_at.get().contains(&e.position));
        let on = !self.scrollers.covers() && !self.scrollers.on_fixed(&e.position) && self.shown.is_some() && (page.contains(&e.position) || source);
        // Over the page beside the sheet the note scrolls too.
        let mut e = e.clone();
        if !source && page.contains(&e.position) && self.note_shown() {
            let sheet = Bounds::new(point(page.center().x - px(self.sheet_full_w() / 2.), page.top() + px(self.sheet_top)), size(px(self.sheet_full_w()), px((f32::from(page.size.height) - self.sheet_top - self.sheet_margin()).max(8.)))).inset(px(4.));
            e.position = point(e.position.x.clamp(sheet.left(), sheet.right().max(sheet.left())), e.position.y.clamp(sheet.top(), sheet.bottom().max(sheet.top())));
        }
        note::wheel(&e, on, on_card, cx.entity_id(), window, cx)
    }

    /// Whether something of the window's stands over the page.
    fn covered(&self, window: &Window) -> bool {
        self.menus.open.is_some() || self.search_open || self.rail_fly.is_some() || self.settings_in || self.folder_look.is_some() || self.unwritten.is_some() || self.link_sheet.is_some() || self.moving.is_some() || self.note_over(window)
    }

    fn render_page(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some((note, field, path)) = self.shown_tab().map(|t| (t.note.clone(), t.title.clone(), t.path.clone())) else {
            // Another vault's page fades in where it stands.
            return page_in(format!("home-{}", self.hand_page_id()), div().size_full().child(self.render_home(window, cx)));
        };
        // A file that is not words has a page of its own.
        if !note.reads_as_words() {
            let key = format!("asset-{}", note.id());
            let page = {
                let room = self.note_room.clone();
                let whole = room.get().size;
                let whole = if whole.height > px(0.) { whole } else { size(px(self.card_w), px(f32::from(self.room.height) - 60.)) };
                let under = self.covered(window);
                // On a sheet as a note is, as wide as the card; in a compact
                // window the page itself. There what floats at its foot stands
                // over a file that scrolls under it, and under one with a row of
                // its own at its foot.
                let theme = cx.theme().clone();
                let compact = self.compact;
                let floats = if compact { self.foot_room() } else { 0. };
                let footed = floats > 0. && note::footed(window, cx);
                let margin = if footed { floats } else { self.sheet_margin() };
                let edge = if compact { 0. } else { 1. };
                let inside = size((whole.width - px(self.page_pad.0 + self.page_pad.1 + 2. * edge)).max(px(80.)), (whole.height - px(self.sheet_top + margin + 2. * edge)).max(px(80.)));
                let file = note.file_page(inside, px(if compact { 0. } else { SHEET_R - 1. }), if footed { 0. } else { floats }, under, window, cx);
                let sheet = div().size_full().relative().bg(theme.background).overflow_hidden().child(file);
                let sheet = if compact { sheet } else { sheet.rounded(px(SHEET_R)).border_1().border_color(theme.border).child(crate::widgets::round_corners(page_ground(&theme), SHEET_R - 1.)) };
                div().size_full().relative().child(canvas(move |b, _, _| room.set(b), |_, _, _, _| ()).absolute().inset_0()).child(div().size_full().pl(px(self.page_pad.0)).pr(px(self.page_pad.1)).pt(px(self.sheet_top)).pb(px(margin)).child(sheet))
            };
            return page_in(key, div().size_full().child(page));
        }
        // By the note and not its path: a rename is not a new page.
        let key = format!("note-{}", note.id());
        page_in(key, div().size_full().child(self.render_note(note, field, &path, window, cx)))
    }

    /// A sheet: a card over a scrim, with a title, what the sheet asks,
    /// and a line of keys under it. Esc or a press off the card lets it go
    /// (`widgets::press_off`), and only the card hides what is under it
    /// from the pointer.
    fn render_sheet(&self, id: &'static str, title: SharedString, body: Vec<AnyElement>, hint: SharedString, cancel: fn(&mut Self, &mut Window, &mut Context<Self>), cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        crate::widgets::fade_in(
            id,
            crate::widgets::press_off(div().id("sheet-scrim"), cx.listener(move |this, _, window, cx| cancel(this, window, cx)))
                .absolute()
                .inset_0()
                .bg(theme.overlay)
                .children(crate::glass::cover("sheet"))
                .children(crate::widgets::reaches(theme.overlay))
                .flex()
                .flex_col()
                .items_center()
                .pt(px(if self.compact { 96. } else { 140. }))
                .child(
                    v_flex()
                        .id("sheet-card")
                        .occlude()
                        .key_context(SHEET_CONTEXT)
                        .on_action(cx.listener(move |this, _: &Escape, window, cx| cancel(this, window, cx)))
                        .on_click(|_, window, cx| swallow_click(window, cx))
                        .w(px(420.))
                        .max_w(relative(0.9))
                        .p(px(hand(16.)))
                        .gap(px(hand(10.)))
                        .rounded(px(hand(18.)))
                        .bg(theme.popover)
                        .border_1()
                        .border_color(theme.border)
                        .shadow(float_shadow(&theme))
                        .child(div().text_size(px(hand(13.))).font_weight(FontWeight::SEMIBOLD).child(title))
                        .children(body)
                        // The line of keys is for a keyboard: a compact
                        // window, held in a hand, has the two buttons.
                        .when(!self.compact, |d| d.child(div().text_size(px(11.5)).text_color(theme.muted_foreground).child(key_text(&hint)))),
                ),
        )
        .into_any_element()
    }

    /// A field on a sheet: the toolkit's input on a plate, keyed to the
    /// window it was made in.
    fn sheet_field(id: &'static str, input: &Entity<InputState>, theme: &gpui_component::Theme, cx: &mut Context<Self>) -> AnyElement {
        let focus = input.read(cx).focus_handle(cx);
        div().id(id).track_focus(&focus).px(px(hand(10.))).h(px(hand(36.))).flex().items_center().rounded(px(hand(8.))).bg(theme.muted).text_size(px(hand(14.))).child(Input::new(input).appearance(false).bordered(false).px_0().text_size(px(hand(14.))).on_secondary_click(Self::input_menu(input, "edit", cx))).into_any_element()
    }

    /// A name written in place, Emaki's: the toolkit's field in an
    /// outline, its words on the pixels the name stood on
    /// (`widgets::name_field`). `size` is the words'
    /// size there. Esc gives the name back; ↩ and leaving the field are
    /// the field's own subscription. A press in it is the field's: not a
    /// row's, a tab's drag, nor the window's.
    pub(crate) fn place_field(&self, id: impl Into<ElementId>, size: f32, cx: &mut Context<Self>) -> AnyElement {
        self.field_in_place(id, &self.rename_input, size, Self::cancel_rename, cx)
    }

    /// The field over a name `at` a place while that name is renamed.
    pub(crate) fn naming_at(&self, path: &Path, at: NameAt, size: f32, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.rename.as_deref() != Some(path) || self.rename_at != at {
            return None;
        }
        let field = self.place_field(SharedString::from(format!("name-{at:?}")), size, cx);
        // The sidebar has inks of its own, a dark ground's: on the page's
        // ground the name is in the page's.
        let ink = cx.theme().foreground;
        Some(if matches!(at, NameAt::Row | NameAt::Band | NameAt::Switch) { div().flex().flex_1().min_w_0().text_color(ink).child(field).into_any_element() } else { field })
    }

    /// A vault's Delete asked: its name, where it goes, Cancel and Delete
    /// in the danger's ink. Esc, a press beside the sheet or Cancel keeps
    /// the vault.
    fn render_delete_vault(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let root = self.delete_ask.as_ref()?;
        let theme = cx.theme().clone();
        let name = library::vault_name(root);
        let body = vec![
            div().track_focus(&self.delete_focus).text_size(px(hand(13.))).text_color(theme.muted_foreground).child(t("The vault and every note in it go to the Trash.")).into_any_element(),
            h_flex()
                .gap(px(8.))
                .justify_end()
                .child(small_pill("vault-delete-cancel", "icons/close.svg", t("Cancel"), Press::Quiet, false, &theme).on_click(cx.listener(|this, _, window, cx| this.cancel_delete_vault(window, cx))))
                .child(small_pill("vault-delete-ok", "icons/trash.svg", t("Delete"), Press::Danger, false, &theme).on_click(cx.listener(|this, _, window, cx| this.delete_vault(window, cx))))
                .into_any_element(),
        ];
        Some(self.render_sheet("vault-delete-sheet", tf("Delete “{name}”?", &[("name", &name)]).into(), body, t("Esc to cancel").into(), Self::cancel_delete_vault, cx))
    }

    // -- the actions ------------------------------------------------------------

    pub(crate) fn new_note(&mut self, _: &NewNote, window: &mut Window, cx: &mut Context<Self>) {
        match self.new_note_dir() {
            Some(dir) => self.new_note_in(dir, window, cx),
            None => self.start_new_vault(window, cx),
        }
    }

    pub(crate) fn new_folder(&mut self, _: &NewFolder, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(dir) = self.new_note_dir() {
            self.hand.here = true;
            self.new_folder_in(dir, window, cx);
        }
    }

    // -- the settings and updates ------------------------------------------------

    pub fn open_settings(&mut self, section: Option<&'static str>, _window: &mut Window, cx: &mut Context<Self>) {
        // After this update: opening reads the view this call is inside.
        let weak = cx.entity().downgrade();
        cx.defer(move |cx| crate::settings::open(weak, section, cx));
        cx.notify();
    }

    /// The day's check for a newer version, at the launch and each time the
    /// window comes to the front: Onyx runs for weeks, and needs no clock
    /// for it.
    pub(crate) fn check_updates_daily(&mut self, cx: &mut Context<Self>) {
        if !self.cfg.app.check_updates || self.update.checking || self.update.installing.is_some() || self.update.asked.is_some_and(|at| at.elapsed() < Duration::from_secs(3600)) || update::from_store() {
            return;
        }
        let state = update::UpdateState::load();
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.);
        if now - state.last_check < 86_400. {
            // What the last check found still waits.
            if self.update.found.as_ref() != Some(&state.latest) && update::is_newer(&state.latest, update::current_version()) {
                self.update.found = Some(state.latest);
                self.update.changed();
                cx.notify();
            }
            return;
        }
        cx.spawn(async move |this, cx| {
            let _ = this.update(cx, |this, cx| this.check_updates(false, cx));
        })
        .detach();
    }

    /// Ask for the newest version, off the main thread. A check the
    /// person `asked` for says what it found, "Up to date." or a failure;
    /// the daily one says only a newer version, or a failure.
    pub(crate) fn check_updates(&mut self, asked: bool, cx: &mut Context<Self>) {
        if self.update.installing.is_some() {
            return;
        }
        self.update.checking = true;
        self.update.asked = Some(Instant::now());
        self.update.outcome = None;
        self.update.changed();
        cx.notify();
        let task = cx.background_executor().spawn(async { update::latest() });
        cx.spawn(async move |this, cx| {
            let found = task.await;
            let _ = this.update(cx, |this, cx| {
                this.update.checking = false;
                match found {
                    Ok(latest) => {
                        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.);
                        let _ = update::UpdateState { last_check: now, latest: latest.clone() }.save();
                        if update::is_newer(&latest, update::current_version()) {
                            this.update.found = Some(latest);
                        } else {
                            this.update.found = None;
                            this.update.outcome = asked.then_some(Outcome::UpToDate);
                        }
                    }
                    Err(e) => this.update.outcome = Some(Outcome::CheckFailed(tf("The check did not go through: {why}", &[("why", &e)]))),
                }
                this.update.changed();
                cx.notify();
            });
        })
        .detach();
    }

    /// Fetch the newest version and put it in place, then quit: the new
    /// app opens once this one has gone.
    pub(crate) fn install_update(&mut self, cx: &mut Context<Self>) {
        let Some(version) = self.update.found.clone() else { return };
        self.update.installing = Some(Installing::Downloading(None));
        self.update.outcome = None;
        self.update.changed();
        cx.notify();
        let (tx, rx) = std::sync::mpsc::channel::<Installing>();
        let task = cx.background_executor().spawn(async move {
            update::download(&version, &|done, total| {
                let _ = tx.send(Installing::Downloading(total.filter(|t| *t > 0).map(|total| (done * 100 / total) as u32)));
            })
            .and_then(|file| {
                let _ = tx.send(Installing::Placing);
                update::install(&file)
            })
        });
        cx.spawn(async move |this, cx| {
            let ticker = async {
                loop {
                    cx.background_executor().timer(Duration::from_millis(200)).await;
                    let p = rx.try_iter().last();
                    if this.update(cx, |this, cx| {
                        if p.is_some() && p != this.update.installing {
                            this.update.installing = p;
                            cx.notify();
                        }
                    }).is_err() {
                        break;
                    }
                }
            };
            let done = futures_lite_select(task, ticker).await;
            let _ = this.update(cx, |this, cx| {
                this.update.installing = None;
                match done {
                    Ok(()) => {
                        this.save_all(cx);
                        cx.quit()
                    }
                    Err(e) => this.update.outcome = Some(Outcome::InstallFailed(tf("The update did not go through: {e}", &[("e", &e)]))),
                }
                this.update.changed();
                cx.notify();
            });
        })
        .detach();
    }
}

/// The page's ground under the tabs' row: the card's color on a tint of
/// the muted shade, so a sheet's own ground reads as the words' room.
pub(crate) fn page_ground(theme: &gpui_component::Theme) -> Hsla {
    theme.background.blend(theme.muted.opacity(0.3))
}

/// Two panes' widths brought up to fill `room` between them where they
/// fall short of it: the narrower first, up to the wider, then both alike.
fn shared_out(a: f32, b: f32, room: f32) -> (f32, f32) {
    let over = room - a - b;
    if over <= 0. {
        return (a, b);
    }
    let even = over.min((a - b).abs());
    let each = (over - even) / 2.;
    if a < b { (a + even + each, b + each) } else { (a + each, b + even + each) }
}

/// What something is with neither of two things out, the first alone, the
/// second alone and both, at the place between them where the first is `a`
/// out and the second `b`.
fn between(at: [f32; 4], a: f32, b: f32) -> f32 {
    at[0] * (1. - a) * (1. - b) + at[1] * a * (1. - b) + at[2] * (1. - a) * b + at[3] * a * b
}

/// The sheet's width in this much room, on a page that leaves it `alone`
/// with no pane beside it.
fn sheet_width(alone: f32, room: f32) -> f32 {
    ((READ_W + alone.max(READ_W)) / 2.).min(SHEET_MOST).min(room.max(0.))
}

/// A name typed in a field that wraps, as a file's name: its lines joined
/// by a space, and no space at its ends.
pub(crate) fn beside(at: Option<usize>, tabs: usize, by: isize) -> Option<usize> {
    (tabs > 0).then(|| at.map_or(if by > 0 { 0 } else { tabs - 1 }, |at| (at as isize + by).rem_euclid(tabs as isize) as usize))
}

pub(crate) fn one_line(typed: &str) -> String {
    typed.split(['\n', '\r']).map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" ")
}

/// How strong an edge's fade stands with this much left to scroll past
/// it: none at the end, whole once `FADE_ROOM` is left, so it comes and
/// goes with the scroll instead of snapping on at the first pixel.
fn fade_strength(room: f32) -> f32 {
    let t = (room / FADE_ROOM).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// A scroller's edge fading into its ground while there is more beyond
/// it. What is under the fade counts as out of sight, as if a hard edge
/// stood there: the zone takes no press and no hover, only the wheel, so
/// a caret cannot be put in it (the editor keeps it out the other ways,
/// `SCROLL_MARGIN`). The zone is as tall as the fade is strong: what
/// reads whole is live.
///
/// Set after the scroller in its parent, and before the scrollbar, which
/// stays on top. It reads the handle as it is placed, since a scroller's
/// length is known only once it is laid out: read in `render` it would
/// be a frame late, and missing from the first frame of a long note.
///
/// `corner` is the radius of the rounded card its foot stands in, none
/// where its ends meet no corner: a square fade would paint the corner
/// out, since the card's clip is square.
pub(crate) fn edge_fade(handle: &ScrollHandle, ground: Hsla, top: bool, corner: Pixels) -> AnyElement {
    edge_fade_at(handle, ground, top, Corners { bottom_right: corner, bottom_left: corner, ..Default::default() })
}

/// An edge's fade with its own corners: where a scroller's foot is a
/// window's corner on one side only, the fade is rounded there alone, or
/// it paints the square the corner cuts away.
pub(crate) fn edge_fade_at(handle: &ScrollHandle, ground: Hsla, top: bool, corners: Corners<Pixels>) -> AnyElement {
    let handle = handle.clone();
    edge_fade_by(move |_| (-handle.offset().y, handle.max_offset().y), ground, top, corners)
}

/// An edge's fade over a scroller that keeps its own offset (the source
/// pane's editor): `room` says how far it is scrolled down and how far it
/// can go.
pub(crate) fn edge_fade_by(room: impl Fn(&App) -> (Pixels, Pixels) + 'static, ground: Hsla, top: bool, corners: Corners<Pixels>) -> AnyElement {
    canvas(
        move |bounds, window, cx| {
            let (at, most) = room(cx);
            let strength = fade_strength(f32::from(if top { at } else { most - at }));
            let tall = FADE_H * strength;
            let y = if top { bounds.top() } else { bounds.bottom() - tall };
            let dead = (strength > 0.).then(|| window.insert_hitbox(Bounds::new(point(bounds.origin.x, y), size(bounds.size.width, tall)), HitboxBehavior::BlockMouseExceptScroll));
            // As round as the box it is in, unasked.
            let own = window.round_within(bounds);
            let corners = Corners {
                top_left: corners.top_left.max(own.top_left),
                top_right: corners.top_right.max(own.top_right),
                bottom_right: corners.bottom_right.max(own.bottom_right),
                bottom_left: corners.bottom_left.max(own.bottom_left),
            };
            (strength, dead, corners)
        },
        move |bounds, (strength, dead, corners), window, _| {
            let Some(dead) = dead else { return };
            window.set_cursor_style(Cursor::Arrow.style(), &dead);
            let (from, to) = if top { (ground.opacity(strength), ground.opacity(0.)) } else { (ground.opacity(0.), ground.opacity(strength)) };
            window.paint_quad(fill(bounds, linear_gradient(180., linear_color_stop(from, 0.), linear_color_stop(to, 1.))).corner_radii(corners));
        },
    )
    .absolute()
    .left_0()
    .right_0()
    .h(FADE_H)
    .map(|d| if top { d.top_0() } else { d.bottom_0() })
    .into_any_element()
}

/// The first of a task and a loop that never ends: the task's answer.
async fn futures_lite_select<T: 'static>(task: Task<T>, ticker: impl std::future::Future<Output = ()>) -> T {
    use std::future::Future as _;
    use std::pin::pin;
    let mut task = pin!(task);
    let mut ticker = pin!(ticker);
    std::future::poll_fn(move |cx| {
        if let std::task::Poll::Ready(v) = task.as_mut().poll(cx) {
            return std::task::Poll::Ready(v);
        }
        let _ = ticker.as_mut().poll(cx);
        std::task::Poll::Pending
    })
    .await
}

/// The greeting over the vault's page, by the hour and the name, as emaki
/// says it.
impl crate::tabs::TabHost for Shell {
    fn tabs_row(&mut self) -> &mut crate::tabs::Tabs {
        &mut self.tabs_row
    }

    fn tab_press(&mut self) {
        self.press_taken = true;
    }

    fn tabs_reorder(&mut self, order: &[PathBuf], window: &mut Window, cx: &mut Context<Self>) {
        self.reorder_tabs(order, window, cx);
    }

    fn tab_show(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        self.show_tab(path, window, cx);
    }

    fn tab_close(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        self.close_tab(path, window, cx);
    }

    fn tab_rename(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.start_rename(path, NameAt::Tab, window, cx);
    }

    fn tab_menu(&mut self, path: PathBuf, at: Point<Pixels>, cx: &mut Context<Self>) {
        self.menu_at = NameAt::Tab;
        self.show_entry_menu(path, at, cx);
    }

    fn pill_menu(&mut self, folder: PathBuf, at: Point<Pixels>, cx: &mut Context<Self>) {
        self.show_pill_menu(folder, at, cx);
    }
}

/// What Onyx has in a note's menu beside the words' own: what is brought in,
/// and the note made into another file or printed.
fn page_entries() -> Vec<Entry> {
    let mut all = crate::insert::entries();
    // An iPhone and an iPad make, save and print a note's file from Share.
    if cfg!(not(target_os = "ios")) {
        all.push(Entry::Rule);
        all.push(Entry::choice("page-export", "icons/file-export.svg", t("Export…")));
        all.push(Entry::choice("page-print", "icons/printer.svg", t("Print…")));
    }
    all
}

/// The same for the menu the panes draw over the words.
pub(crate) fn note_choices() -> Vec<file_view::Choice> {
    let of = |id, icon, words: &str| file_view::Choice { id, icon, words: words.to_string() };
    let mut all = vec![of("insert-table", "icons/insert-table.svg", t("Insert Table"))];
    if cfg!(target_os = "ios") {
        all.extend([of("insert-image", "icons/insert-photo.svg", t("Insert Image…")), of("insert-file", "icons/insert-file.svg", t("Insert File…"))]);
    } else {
        all.extend([of("insert-file", "icons/insert-file.svg", t("Insert File…")), of("page-export", "icons/file-export.svg", t("Export…")), of("page-print", "icons/printer.svg", t("Print…"))]);
    }
    all
}

/// What Onyx adds to a file's menu in a note: its row in the sidebar shown,
/// or the file in the Trash, with its card's own words.
pub(crate) fn file_choices(file: &Path) -> Vec<file_view::Choice> {
    if vault::is_note(file) {
        return Vec::new();
    }
    let mut all = vec![file_view::Choice { id: "copy-link", icon: "icons/markdown.svg", words: t("Copy Markdown").to_string() }];
    // A finger has no ⌘C for a picture taken whole.
    if cfg!(target_os = "ios") && copies_whole(file) {
        all.insert(0, file_view::Choice { id: "copy-image", icon: "icons/photo.svg", words: t("Copy Image").to_string() });
    }
    all
}

/// Whether a file is a picture the clipboard takes as it is
/// (`file_view::pictures::for_clipboard`).
fn copies_whole(file: &Path) -> bool {
    file.extension().and_then(|e| e.to_str()).is_some_and(|e| ["png", "jpg", "jpeg", "webp", "gif", "svg", "bmp", "tif", "tiff"].contains(&e.to_ascii_lowercase().as_str()))
}

pub(crate) fn greeting(name: &str) -> String {
    use chrono::Timelike as _;
    let hour = chrono::Local::now().hour();
    let part = if hour < 5 { t("Still up") } else if hour < 12 { t("Good morning") } else if hour < 18 { t("Good afternoon") } else { t("Good evening") };
    if name.is_empty() { part.to_string() } else { tf("{part}, {name}", &[("part", &part), ("name", &name)]) }
}

impl Render for Shell {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::widgets::drawing(window, cx);
        let noted = self.note_over(window);
        note::begin(&self.note_scrollers, window, cx);
        self.show_link_sheet(window, cx);
        // The sidebar's tabs' words, measured as the frame is built.
        let measure = |words: &str, window: &mut Window, cx: &App| {
            let font = Font { weight: FontWeight::SEMIBOLD, ..font(cx.theme().font_family.clone()) };
            let run = TextRun { len: words.len(), font, color: gpui::black(), background_color: None, underline: None, strikethrough: None };
            f32::from(window.text_system().shape_line(SharedString::from(words.to_string()), px(crate::widgets::hand(12.)), &[run], None).width())
        };
        let tabs_w = (measure(t("Notes"), window, cx), measure(t("Assets"), window, cx));
        self.side_tab_w.set(tabs_w);
        // On an iPhone the name a Mac shared comes a moment after launch.
        if cfg!(target_os = "ios") && self.user_name.is_empty() {
            self.user_name = Self::name_of(&self.you);
        }
        if let Some(file) = self.pending_open.take() {
            self.open_named(file, window, cx);
        }
        if let Some((id, file)) = self.pending_choice.take() {
            if !self.page_pick(id, window, cx) {
                self.asset_pick(id, file, window, cx);
            }
        }
        if let Some((file, name)) = self.pending_rename.take() {
            self.rename_entry(&file, &name, window, cx);
        }
        // An Undo is offered while it is the last thing done.
        if self.notice.as_ref().is_some_and(|n| matches!(&n.ask, Some(Ask::Undo(moves)) if !crate::file_undo::is_last(moves, cx))) {
            self.notice = None;
        }
        self.ensure_vault(window, cx);
        if std::mem::take(&mut self.made_pressed) {
            self.keep_made(true, window, cx);
        }
        self.made_left(window, cx);
        self.rows_drawn(window, cx);
        self.keep_sight(window);
        self.watch_container(cx);
        self.files_let_go(cx);
        let moves = std::mem::take(&mut self.pending_moves);
        if !moves.is_empty() {
            self.follow_moves(&moves, window, cx);
        }
        crate::trace::stamp("shell render begins");
        if crate::trace::on() {
            // The window's thread is free again once this frame is drawn and handed on.
            cx.spawn(async move |_, _| crate::trace::stamp("turn ends")).detach();
        }
        self.scrollers.begin();
        // The router is the window's being drawn: the menu bar note's
        // window has scrollers of its own (`menubar.rs`), and a frame names
        // itself to whichever window draws it.
        cx.set_global(crate::scroll::Router(self.scrollers.clone()));
        let theme = cx.theme().clone();
        let frame = theme.title_bar;
        if self.ground.get() != Some(frame) {
            self.ground.set(Some(frame));
            crate::sys::set_window_ground(window, frame.to_rgb());
        }
        if self.sidebar_moving() || self.source_moving() || self.emaki_moving() || self.rows_moving() {
            window.request_animation_frame();
        }
        // The window less what the system keeps of it, and whether the
        // sidebar and the note are pages of it (`compact`).
        let insets = window.insets();
        let foot = self.safe.bottom;
        self.safe = Edges { bottom: insets.safe_area.bottom.max(insets.ime.bottom), ..insets.safe_area };
        // The keyboard that comes for a name in a list takes the list's foot:
        // the row is brought over it once the list has its new room.
        if self.safe.bottom != foot && self.rename.is_some() {
            cx.on_next_frame(window, |this, _, cx| {
                let Some(path) = this.rename.clone() else { return };
                match this.rename_at {
                    NameAt::Row => this.keep_path_in_sight(&path),
                    NameAt::Page => this.hand_keep_name(),
                    NameAt::Sheet => this.sheet_keep_name(),
                    _ => return,
                }
                cx.notify();
            });
        }
        self.keys_out = insets.ime.bottom > insets.safe_area.bottom;
        crate::widgets::set_kept(self.safe);
        CORNER.set(crate::sys::window_corner(window));
        let whole = window.viewport_size();
        self.room = size(whole.width - self.safe.left - self.safe.right, whole.height - self.safe.top - self.safe.bottom);
        let compact = self.room.width < MIN_W;
        // A compact window begins on its page, a note's or the vault's, with
        // the drawer shut, as `page_forward` leaves it.
        if compact && !self.compact && self.side_anim.is_none() {
            self.sidebar_open = false;
        }
        self.compact = compact;
        file_view::touch::set_window(whole.height, self.safe, compact);
        if self.reading && self.reads_told != (compact || crate::sys::one_file()) {
            self.tell_reading(window, cx);
        }
        // The bar over the keyboard is the note's, while its words have the keyboard.
        self.keys_bar = compact && self.keys_out && self.shown_tab().is_some_and(|t| {
            t.note.is_note() && !t.note.locked(cx) && t.note.focused(window, cx)
        });
        // Where the keyboard was while the page stood alone, for what
        // closes over it to give it back to; and a compact window's
        // drawer takes it from the note it comes over.
        let in_words = self.shown_tab().is_some_and(|t| t.note.focused(window, cx) || t.title.read(cx).focus_handle(cx).is_focused(window));
        let drawer = compact && (self.sidebar_open || self.side_pull.is_some());
        if drawer && in_words {
            window.focus(&self.focus, cx);
        }
        if !drawer && self.menus.open.is_none() && self.rename.is_none() && !self.search_open && !noted && !self.settings_in && self.folder_look.is_none() {
            self.note_keys = in_words;
        }
        crate::widgets::set_in_hand(compact);
        crate::widgets::set_finger_rests(self.finger_rests, self.finger_on);
        // A scroller pulled past its end comes back over frames of its own.
        if self.scrollers.stretches.moving() || self.note_scrollers.stretches.moving() {
            window.request_animation_frame();
        }
        // The frame's plates of glass, told to the system once it is drawn.
        if crate::glass::on() {
            crate::glass::begin(cx.theme().mode.is_dark());
            window.defer(cx, |window, cx| crate::glass::flush(window, cx));
        }
        // A compact window's page is the whole screen, on its own
        // ground under the status bar and the home indicator.
        let (reach_top, reach_foot) = if compact { (self.safe.top, self.foot()) } else { (px(0.), px(0.)) };
        crate::widgets::set_reach(reach_top, reach_foot);
        let t_side = self.side_t();
        // The status bar's ink: light on the frame, which the sidebar's
        // page and every wider window have under it, and on a dark page.
        crate::sys::status_bar(!compact || cx.theme().mode.is_dark() || (t_side > 0.5 && !self.settings_in));
        // The sidebar's room in the row, and the lights' place: in gpui's
        // row on the sidebar's title row, a column at the rail's head.
        let side_w = (self.sidebar_width() * t_side).round();
        // A compact window has no rail for a column of them: they stay in
        // their row, and the page's title row begins after them (`lead`).
        crate::sys::fold_lights(window, if compact { 1. } else { t_side }, f32::from(rail_w() / 2.));
        let side_shown = ((t_side - 0.375) / 0.625).clamp(0., 1.);
        // The tabs, their widths set for this draw; a frame more while
        // any of them moves.
        let items: Vec<TabItem> = self.tabs.iter().map(|t| TabItem { path: t.path.clone(), title: Self::tab_title(&t.path), gone: t.note.gone(cx) }).collect();
        let card_x = if compact { side_w } else { side_w.max(rail_w()) };
        self.card_x = card_x;
        // A compact window's card is the window's width whatever the
        // sidebar's page covers of it: it slides, and is never squeezed.
        self.card_w = f32::from(if compact { self.room.width } else { self.room.width - card_x - FRAME });
        // The source pane's room, as far out as it is, a note's only.
        // A compact window has no room for it: a pane left out there shows no button to put it away by.
        let note = self.note_shown() && !compact;
        self.fit_panes(window, cx);
        // Emaki's room at the right, as far out as it is.
        let emaki_full = self.emaki_full_w(self.card_w);
        let emaki_w = if self.emaki.is_some() { (emaki_full * self.emaki_t()).round() } else { 0. };
        let rest = self.card_w - emaki_w;
        let source_full = self.source_full_w(self.card_w);
        let source_w = if note { (source_full * self.source_t()).round() } else { 0. };
        self.page_w = rest - source_w;
        let margin = self.sheet_margin();
        let ease = |t: f32| margin - (margin - PANE_GAP.min(margin)) * t;
        self.page_pad = (if note { ease(self.source_t()) } else { margin }, if self.emaki.is_some() { ease(self.emaki_t()) } else { margin });
        let strip_inner = self.card_w - f32::from(strip_end() * 2. + crate::csd::room(window, cx).1 + (self.end_w() + strip_end_gap()) * 2.);
        self.tabs_row.sync(strip_inner - crate::tabs::STRIP_GAP * 2., &items, self.shown.as_deref(), window, cx);
        if self.tabs_row.moving() {
            window.request_animation_frame();
        }
        let root = self.vault_root().map(Path::to_path_buf);
        // A compact window has no tabs' row: one file shows at a time, and
        // where it is, the path, is the title row's middle.
        let center = if compact {
            div().flex_1().min_w_0().map(|d| if self.hand_home() { d.child(self.hand_title(window, cx)) } else { d.children(self.render_path(cx)) }).into_any_element()
        } else if items.is_empty() {
            div().flex_1().min_w_0().when(self.hand_home() && self.vault.is_some(), |d| d.child(self.hand_title(window, cx))).into_any_element()
        } else {
            let naming = self.rename.clone().filter(|_| self.rename_at == NameAt::Tab).map(|p| (p, self.place_field("name-tab", crate::tabs::tab_text(), cx)));
            self.tabs_row.render(&items, self.shown.as_deref(), root.as_deref(), naming, cx)
        };
        let (left, right) = self.render_strip_ends(cx);
        // Under the tabs on a Mac, over the page's foot on an iPad.
        let (edit_bar, edit_float) = match self.render_edit_bar(cx) {
            bar if cfg!(target_os = "ios") => (None, bar),
            bar => (bar, None),
        };
        // Over the list of the vaults while that is there (`render_vaults`).
        let notice = if self.vaults_listed() || self.moving.is_some() { None } else { self.render_notice(&theme, cx) };
        // With a phone's drawer or its search out, it is over them: what was
        // deleted there is taken back from there.
        let (notice, over_all) = if compact && (self.sidebar_open || self.search_open) { (None, notice) } else { (notice, None) };
        // The sheets' top: under the Editing Tools as much room as over
        // them, and the page's margin where there are none.
        self.sheet_top = self.sheet_margin() + (editing::BAR_TOP - self.sheet_margin()) * self.tools_t(cx);
        let page = self.render_page(window, cx);
        let source = self.render_source(source_w, source_full, window, cx);
        let source_grip = (source.is_some() && self.source_shown()).then(|| self.render_source_grip(source_w, cx));
        let emaki = self.render_emaki(emaki_w, emaki_full, cx);
        let emaki_grip = (emaki.is_some() && self.emaki_on).then(|| self.render_emaki_grip(rest, cx));
        // Under the tabs' row the card is the page's tint, one ground for
        // the Editing Tools, the find bar and the page, with no line between
        // them: the sheet's edge is the one line below the tabs. The card
        // is its two grounds and paints none of its own, each rounding its
        // two corners: `overflow_hidden` clips to a square, so nothing in
        // the card rounds a corner for it.
        // The vault's page has no sheet on it and is one ground with the tabs'
        // row, its garden standing under the same sky.
        let foot_ground = if self.hand_home() || compact && self.shown_tab().is_none_or(|t| t.note.reads_as_words()) { theme.background } else { page_ground(&theme) };
        let card = v_flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .text_color(theme.foreground)
            .overflow_hidden()
            .child(Self::drag_region(h_flex().h(if compact { HAND_TITLE_H + reach_top } else { titlebar_h() - FRAME }).pt(reach_top).flex_shrink_0().pl(self.lead()).pr(strip_end() + crate::csd::room(window, cx).1).items_center().gap(strip_end_gap()).when(!compact, |d| d.rounded_t(CARD_R)).bg(theme.background), cx).child(left).child(center).child(right))
            .child(
                v_flex()
                    .flex_1()
                    .min_h_0()
                    .when(!compact, |d| d.rounded_b(CARD_R))
                    // A compact window's note is its paper from the tabs
                    // to the screen's foot, with no sheet laid on a page.
                    .bg(foot_ground)
                    .children(edit_bar)
                    .child(
                        // The source at the left, the note beside it.
                        h_flex()
                            .relative()
                            .flex_1()
                            .min_h_0()
                            .items_stretch()
                            .children(source)
                            .child(div().relative().flex_1().min_w_0().h_full().child(page))
                            .children(emaki)
                            .children(source_grip)
                            .children(emaki_grip)
                            .children(edit_float)
                            .children(notice),
                    ),
            );
        let pick = Rc::new(|this: &mut Self, what: &'static str, id: SharedString, window: &mut Window, cx: &mut Context<Self>| this.menu_pick(what, id, window, cx));
        let close = Rc::new(|this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
            this.pressed = None;
            this.menus.close(cx);
            // A name being written in the list is kept, as one left for
            // somewhere else is, and one that cannot be brings the list back.
            if this.rename.is_some() && this.rename_at == NameAt::List && !this.menus.lists("vaults") {
                this.finish_rename(false, window, cx);
            }
            cx.notify();
        });
        // The settings window's are drawn there.
        let ours = |m: &crate::menu::Menu| !crate::settings::menu_is_ours(m.what);
        // Over the window nothing under it scrolls (`scroll.rs`).
        if self.menus.open.as_ref().is_some_and(ours) || self.search_open || noted || self.settings_in || self.vaults_listed() {
            self.scrollers.over();
        }
        if self.settings_in {
            self.scrollers.name_over(&self.settings_scroll);
        }
        if let Some((picker, _)) = &self.folder_look {
            self.scrollers.name_over(&picker.read(cx).scroll);
        }
        if let Some(m) = &self.moving {
            self.scrollers.over();
            self.scrollers.name_over(&m.scroll);
        }
        let menu = if self.menus.drawn().is_some_and(ours) { self.menus.render(pick, close, window, cx) } else { None };
        let sheet = self.render_move(window, cx).or_else(|| self.render_unwritten(cx)).or_else(|| self.render_link_sheet(cx)).or_else(|| self.render_delete_vault(cx));
        // On a page with the field it is typed there (`home_search`).
        let search = (self.search_open && !self.search_here()).then(|| self.render_search(window, cx));
        let search_off = self.search_off(cx);
        let vaults = self.render_vaults(cx);
        // After all the note is drawn in, which says what stands over it.
        // On an iPhone and an iPad it covers what the system keeps of the window too.
        let over = note::over(window, cx);
        let (within, whole) = if cfg!(target_os = "ios") { (Vec::new(), over) } else { (over, Vec::new()) };
        let settings = self.render_settings_sheet(window, cx);
        let rail = self.render_rail(cx);
        let fly = self.render_rail_fly(window, cx);
        let strip = self.render_strip(cx);
        let (this, scrollers, view) = (cx.entity().downgrade(), self.scrollers.clone(), cx.entity_id());
        let ambient = self.ambient.clone();
        // The sidebar's column: it grows from nothing to its width while
        // the sidebar itself stays put and fades in over the last part of
        // the way. In a compact window it is a page: it comes whole from
        // the left with its right edge on the note's page, which it pushes
        // off the window.
        let side = (t_side > 0.).then(|| {
            let sidebar = div().h_full().w(self.sidebar_width()).flex_shrink_0().when(!compact, |d| d.opacity(side_shown)).child(self.render_sidebar(cx));
            div().h_full().flex_shrink_0().w(side_w).overflow_hidden().when(compact, |d| d.flex().justify_end().pt(reach_top).pb(reach_foot)).child(sidebar)
        });
        let foot_bar = self.render_foot_bar(cx);
        let keys_bar = self.render_keys_bar(foot_ground, cx);
        // A phone's find, at the page's foot over the keyboard, or over
        // the home indicator (`foot`).
        // While the keyboard is the note's, its bar is there instead.
        let safari_find = (self.find_open && self.shown.is_some() && self.safari() && !self.keys_bar).then(|| div().absolute().left_0().right_0().bottom(self.foot() + px(SAFARI_GAP)).child(self.render_safari_bar(true, cx)).into_any_element());
        // A press on the page while it shows puts it away, as its X does;
        // the page still scrolls under it (the router goes by where a
        // gesture begins, `scroll.rs`), and a rolled press is no press.
        let find_off = safari_find.is_some().then(|| {
            div().id("find-off").absolute().inset_0().occlude().on_click(cx.listener(|this, _, window, cx| {
                swallow_click(window, cx);
                this.close_find(window, cx)
            }))
        });
        // Beside the drawer the page is darkened, and a press on what is
        // left of it puts the drawer away.
        let dim = (compact && t_side > 0.).then(|| {
            div().id("page-dim").absolute().inset_0().occlude().bg(gpui::black().opacity(DRAWER_DIM * t_side)).children(crate::glass::cover_by("drawer", t_side)).on_click(cx.listener(|this, _, window, cx| {
                swallow_click(window, cx);
                if this.sidebar_open {
                    this.toggle_sidebar(window, cx);
                }
            }))
        });
        let page = if compact {
            div().relative().w(self.room.width).flex_shrink_0().h_full().on_back_gesture(cx.listener(Self::side_pull_begins)).child(card).children(foot_bar).children(keys_bar).children(find_off).children(safari_find).children(dim)
        } else {
            div().flex_1().min_w_0().h_full().pt(FRAME).pb(FRAME).pr(FRAME).pl((rail_w() - side_w).max(px(0.))).child(div().relative().size_full().child(card).children(foot_bar))
        };
        let safe = self.safe;
        crate::trace::stamp("shell render ends");
        let shell = div()
            .id("shell")
            .key_context(KEY_CONTEXT)
            .track_focus(&self.focus)
            .size_full()
            .relative()
            .bg(frame)
            .on_modifiers_changed(cx.listener(|this, e: &ModifiersChangedEvent, _, cx| this.tabs_row.modifiers_changed(&e.modifiers, cx)))
            .on_key_down(cx.listener(Self::home_key))
            .on_action(cx.listener(|this, _: &ToggleSidebar, window, cx| this.toggle_sidebar(window, cx)))
            .on_action(cx.listener(|this, _: &GoHome, window, cx| this.home_toggle(window, cx)))
            .on_action(cx.listener(Self::new_note))
            .on_action(cx.listener(Self::new_folder))
            .on_action(cx.listener(|this, _: &NewVault, window, cx| this.start_new_vault(window, cx)))
            .on_action(cx.listener(|this, _: &ChooseContainer, window, cx| this.choose_container(window, cx)))
            .on_action(cx.listener(|this, _: &FromObsidian, _, cx| this.open_from_obsidian(cx)))
            // The file chosen, or the rows.
            .on_action(cx.listener(|this, _: &MoveToFolder, window, cx| this.ask_move(this.tree_targets(), window, cx)))
            .on_action(cx.listener(|this, _: &ExportPdf, window, cx| {
                if let Some(path) = this.shown.clone() {
                    this.open_export(path, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ZoomIn, window, cx| this.zoom_shown(Some(true), window, cx)))
            .on_action(cx.listener(|this, _: &ZoomOut, window, cx| this.zoom_shown(Some(false), window, cx)))
            .on_action(cx.listener(|this, _: &ZoomReset, window, cx| this.zoom_shown(None, window, cx)))
            .on_action(cx.listener(|this, _: &PrintNote, window, cx| {
                if let Some(path) = this.shown.clone() {
                    this.print_note(path, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &CloseTab, window, cx| this.close_nearest(window, cx)))
            .on_action(cx.listener(|this, _: &ReopenTab, window, cx| this.reopen_tab(window, cx)))
            // The files' keys, while the keyboard is in no words: ⌘⌫ puts
            // the file chosen in the trash, ⌘Z takes the last thing done
            // to the files back and ⌘⇧Z does it again. Anywhere else each
            // goes on to whatever has the keyboard.
            .on_action(cx.listener(|this, _: &tree::TreeTrash, window, cx| if this.files_keys(window) { this.trash_chosen(window, cx) } else { cx.propagate() }))
            .on_action(cx.listener(|this, _: &gpui_component::input::Undo, window, cx| if this.files_keys(window) { this.files_step(false, window, cx) } else { cx.propagate() }))
            .on_action(cx.listener(|this, _: &gpui_component::input::Redo, window, cx| if this.files_keys(window) { this.files_step(true, window, cx) } else { cx.propagate() }))
            .on_action(cx.listener(|this, _: &Tab1, window, cx| this.go_tab(1, window, cx)))
            .on_action(cx.listener(|this, _: &Tab2, window, cx| this.go_tab(2, window, cx)))
            .on_action(cx.listener(|this, _: &Tab3, window, cx| this.go_tab(3, window, cx)))
            .on_action(cx.listener(|this, _: &Tab4, window, cx| this.go_tab(4, window, cx)))
            .on_action(cx.listener(|this, _: &Tab5, window, cx| this.go_tab(5, window, cx)))
            .on_action(cx.listener(|this, _: &Tab6, window, cx| this.go_tab(6, window, cx)))
            .on_action(cx.listener(|this, _: &Tab7, window, cx| this.go_tab(7, window, cx)))
            .on_action(cx.listener(|this, _: &Tab8, window, cx| this.go_tab(8, window, cx)))
            .on_action(cx.listener(|this, _: &Tab9, window, cx| this.go_tab(9, window, cx)))
            .on_action(cx.listener(|this, _: &NextTab, window, cx| this.step_tab(1, window, cx)))
            .on_action(cx.listener(|this, _: &PrevTab, window, cx| this.step_tab(-1, window, cx)))
            .on_action(cx.listener(|this, _: &ToggleSource, window, cx| this.toggle_source(window, cx)))
            .on_action(cx.listener(|this, _: &ToggleEmaki, window, cx| this.toggle_emaki(window, cx)))
            .on_action(cx.listener(|this, _: &ToggleSearch, window, cx| this.toggle_search(window, cx)))
            .on_action(cx.listener(|this, _: &FindInNote, window, cx| this.find_in_note(false, window, cx)))
            .on_action(cx.listener(|this, _: &ReplaceInNote, window, cx| this.find_in_note(true, window, cx)))
            .on_action(cx.listener(|this, _: &FindNext, _, cx| this.find_step(1, cx)))
            .on_action(cx.listener(|this, _: &FindPrev, _, cx| this.find_step(-1, cx)))
            .on_action(cx.listener(|this, _: &Escape, window, cx| {
                if note::escape(window, cx) || this.home_escape(cx) {
                    return cx.notify();
                }
                // The find's card, with the keyboard off the note.
                if this.shown_file().is_some_and(|n| n.finding(cx)) && this.rename.is_none() && this.menus.open.is_none() && !this.search_open {
                    this.find_over(window, cx);
                    return cx.notify();
                }
                if this.rename.is_some() {
                    this.cancel_rename(window, cx);
                } else if this.shown_tab().is_some_and(|t| t.refused.is_some()) {
                    this.drop_title(window, cx);
                }
                if this.search_open {
                    this.close_search(window, cx);
                }
                this.rail_fly_close(cx);
                this.pressed = None;
                this.menus.close(cx);
                cx.notify();
            }))
            // The scroll router, a raw listener in the capture phase,
            // registered at paint, before any scroller hears the wheel; and
            // the clock's step, asked for at the end of the frame.
            .child(
                canvas(
                    // The whole window's, under everything in it: where something
                    // takes the pointer from this, it takes it from every scroller too.
                    |_, window, _| window.insert_hitbox(Bounds::new(point(px(0.), px(0.)), window.viewport_size()), HitboxBehavior::Normal),
                    move |_, all, window, cx| {
                        let router = this.clone();
                        // The sidebar's edge, once held, follows the
                        // pointer wherever it goes, and nothing under it
                        // hears the move.
                        let (mover, lifter) = (this.clone(), this.clone());
                        window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
                            if phase == DispatchPhase::Capture {
                                // Under the system's panel nothing follows the pointer.
                                if crate::sys::sheet_over(window) {
                                    cx.stop_propagation();
                                    return;
                                }
                                let held = mover.update(cx, |s, cx| {
                                    if s.side_drag {
                                        s.side_drag_to(e, window, cx);
                                    }
                                    if s.source_drag {
                                        s.source_drag_to(e, window, cx);
                                    }
                                    if s.emaki_drag {
                                        s.emaki_drag_to(e, window, cx);
                                    }
                                    s.side_drag || s.source_drag || s.emaki_drag
                                });
                                if held.unwrap_or(false) {
                                    cx.stop_propagation();
                                }
                            }
                        });
                        window.on_mouse_event(move |_: &MouseUpEvent, phase, window, cx| {
                            if phase == DispatchPhase::Capture {
                                let _ = lifter.update(cx, |s, cx| {
                                    s.side_drag_end(window, cx);
                                    s.source_drag_end(window, cx);
                                    // A finger's tap ends here; a pointer's click leaves the pointer where it is.
                                    if cfg!(target_os = "ios") {
                                        s.let_tabs_go(cx);
                                        s.finger_done(window, cx);
                                    }
                                });
                            }
                        });
                        // A press beside a name being written leaves it, on whatever it
                        // lands: most of a page takes no keyboard of its own.
                        let named = this.clone();
                        window.on_mouse_event(move |e: &MouseDownEvent, phase, window, cx| {
                            if phase != DispatchPhase::Capture {
                                return;
                            }
                            // One that opens or shuts a row's Delete is that alone.
                            if named.update(cx, |s, cx| s.rows_pressed(e.position, cx)).unwrap_or(false) {
                                window.prevent_default();
                                cx.stop_propagation();
                                return;
                            }
                            if e.button == MouseButton::Left {
                                let _ = named.update(cx, |s, cx| s.name_left(e.position, window, cx));
                            }
                        });
                        // A finger down, held and lifted (`finger_down`, `finger_done`).
                        let (finger, held) = (this.clone(), this.clone());
                        window.on_mouse_event(move |e: &TouchDragEvent, phase, window, cx| {
                            if phase == DispatchPhase::Capture && e.phase == TouchPhase::Started {
                                let _ = finger.update(cx, |s, cx| {
                                    s.rows_touched(e.position, window, cx);
                                    s.finger_down(cx);
                                });
                            }
                        });
                        window.on_mouse_event(move |e: &LongPressEvent, phase, window, cx| {
                            if phase == DispatchPhase::Capture && matches!(e.phase, TouchPhase::Ended | TouchPhase::Cancelled) {
                                let _ = held.update(cx, |s, cx| {
                                    s.let_tabs_go(cx);
                                    s.finger_done(window, cx);
                                });
                            }
                        });
                        window.on_mouse_event(move |e: &ScrollEvent, phase, window, cx| {
                            if phase == DispatchPhase::Capture {
                                let finger = e.source == ScrollSource::Touch;
                                if finger {
                                    let _ = router.update(cx, |s, cx| {
                                        s.finger_done(window, cx);
                                        s.pan_begins(e);
                                    });
                                }
                                let aside = router.update(cx, |s, cx| {
                                    let known = s.turn_known(e);
                                    let e = known.as_ref().unwrap_or(e);
                                    s.sheet_swipe(e, window, cx) || s.row_swipe(e, window, cx) || s.drawer_swipe(e, window, cx) || s.tab_swipe(e, window, cx)
                                });
                                if aside.unwrap_or(false) {
                                    let _ = router.update(cx, |s, _| s.pan = None);
                                    cx.stop_propagation();
                                    return;
                                }
                                let on_card = !all.should_handle_scroll(window);
                                let noted = router.update(cx, |s, cx| s.note_wheel(e, on_card, window, cx)).unwrap_or(false);
                                if !noted {
                                    scrollers.hear(e, on_card, view, window, cx);
                                }
                                if finger {
                                    let _ = router.update(cx, |s, cx| s.finger_pan(e, noted, window, cx));
                                }
                                if e.source == ScrollSource::Touch && e.touch_phase == TouchPhase::Moved {
                                    let _ = router.update(cx, |s, cx| {
                                        // A fling with nothing left to move ends here.
                                        if if noted { s.note_scrollers.stretches.spent() } else { s.scrollers.stretches.spent() } {
                                            s.end_fling(e.position, window, cx);
                                        }
                                    });
                                }
                            }
                        });
                        // The edge swipe's steps after its first, wherever
                        // the page that claimed it has got to.
                        let puller = this.clone();
                        window.on_mouse_event(move |e: &BackGestureEvent, phase, window, cx| {
                            if phase == DispatchPhase::Capture && puller.update(cx, |s, cx| s.side_pull_goes(e, window, cx)).unwrap_or(false) {
                                cx.stop_propagation();
                            }
                        });
                        // A finger held still is the right button: every
                        // menu a right click opens, a finger opens there. It
                        // is claimed as it begins, so lifting the finger is
                        // no tap, and the press is sent once this one is done.
                        window.on_mouse_event(move |e: &LongPressEvent, phase, window, cx| {
                            if phase == DispatchPhase::Bubble && e.phase == TouchPhase::Started && !window.default_prevented() {
                                window.prevent_default();
                                let (position, modifiers) = (e.start_position, Modifiers::default());
                                window.defer(cx, move |window, cx| {
                                    window.dispatch_event(PlatformInput::MouseDown(MouseDownEvent { button: MouseButton::Right, position, modifiers, click_count: 1, first_mouse: false }), cx);
                                    window.dispatch_event(PlatformInput::MouseUp(MouseUpEvent { button: MouseButton::Right, position, modifiers, click_count: 1 }), cx);
                                });
                            }
                        });
                        crate::ambient::after_frame(&ambient, window, cx);
                    },
                )
                .absolute()
                .size_0(),
            )
            // The card's left edge waits at the rail's until the sidebar's
            // column is past it.
            // A compact window's two pages are as tall as the screen, past
            // the room at its top and its foot.
            .child(h_flex().items_stretch().map(|d| if compact { d.absolute().left_0().right_0().top(-reach_top).bottom(-reach_foot).overflow_hidden() } else { d.size_full() }).children(side).child(page))
            .children(rail)
            .when(!compact, |d| d.child(self.render_side_grip(card_x, cx)))
            .children(fly)
            .child(strip)
            .children(vaults)
            .children(crate::csd::chrome(window, px(1.) + FRAME / 2. + titlebar_h() / 2. - px(12.), |window, _| window.remove_window(), cx))
            .children(sheet)
            .children(self.folder_look.as_ref().map(|(p, _)| p.clone()))
            .children(search_off)
            .children(search)
            .children(over_all.map(|n| div().absolute().top(HAND_TITLE_H).left_0().right_0().h_0().child(n)))
            .children(menu)
            .children(within)
            .map(|d| {
                note::serve(d, window)
            })
            .children(settings)
            .child(self.ambient.clone());
        // The frame's ground under what the system keeps of the window,
        // and the window's parts in the room that is left. While the
        // keyboard is out a compact window's page ends at its top, and
        // the page's ground goes on under it: the keyboard's corners are
        // round and what is behind it shows there.
        let under_keys = (compact && self.keys_out).then(|| div().absolute().bottom_0().left(safe.left + card_x).w(self.room.width).h(safe.bottom).bg(foot_ground));
        div().relative().size_full().bg(frame).pt(safe.top).pr(safe.right).pb(safe.bottom).pl(safe.left).children(under_keys).child(shell).children(whole)
    }
}

impl Shell {
    /// For a script: a picture of the window once it is drawn, then quit.
    /// The settings window when it is open, else the main one.
    pub fn shoot_later(&self, path: std::path::PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let wait = (self.go_ends + 600).max(1100);
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(wait)).await;
            Self::shoot(&this, &path, cx);
            let _ = cx.update(|_, cx| {
                cx.set_global(crate::Shot);
                cx.quit()
            });
        })
        .detach();
    }

    /// `ONYX_SHOT_OF=menunote`: the menu bar note's window; `panel`, the file
    /// browser's; `obsidian`, From Obsidian's; `main`, the main one while the
    /// settings are open.
    fn shoot(this: &WeakEntity<Self>, path: &Path, cx: &mut AsyncWindowContext) {
        let of = std::env::var("ONYX_SHOT_OF").unwrap_or_default();
        let other = this.update(cx, |s, cx| if of == "panel" { crate::browser::window(cx) } else if of == "obsidian" { s.obsidian_window() } else { s.settings.filter(|_| of != "main") }).ok().flatten();
        let _ = cx.update(|window, cx| {
            let shot = match other {
                _ if of == "menunote" => crate::menubar::shoot(path, cx),
                Some(h) => h.update(cx, |_, w, _| crate::sys::shoot_window(w, path)).unwrap_or_else(|e| Err(e.to_string())),
                None => crate::sys::shoot_window(window, path),
            };
            if let Err(e) = shot {
                eprintln!("onyx: a picture: {e}");
            }
        });
    }

    /// For a probe: `panel:ask=<what>`, as the button that asks does it;
    /// `panel:go=<folder>`; and the rest of `widgets::probe`'s.
    fn probe_panel(&mut self, step: &str, window: &mut Window, cx: &mut Context<Self>) {
        match step.split_once('=') {
            Some(("ask", "container")) => self.choose_container(window, cx),
            Some(("ask", "picture")) => self.pick_avatar(cx),
            #[cfg(not(target_os = "ios"))]
            #[cfg(not(target_os = "ios"))]
            Some(("ask", "insert")) => drop(crate::browser::insert(cx)),
            #[cfg(not(target_os = "ios"))]
            Some(("go", folder)) => crate::browser::go(folder, cx),
            _ => {
                let window = crate::browser::window(cx).or_else(|| self.obsidian_window());
                let step = step.to_string();
                cx.defer(move |cx| crate::widgets::probe(&step, window, cx));
            }
        }
    }

    /// For a script: steps by name (`ONYX_GO=note;sidebar;source`): the
    /// vault's first note opened, the sidebar folded, a mode, a row's menu,
    /// the tabs' numbers.
    pub fn go(&mut self, steps: &str, window: &mut Window, cx: &mut Context<Self>) {
        // Each press and key lands in its own time, on what the one before
        // it drew, and the picture waits for the last.
        let mut later = 500;
        for step in steps.split(';') {
            match step {
                "note" => {
                    if let Some(root) = self.vault_root().map(Path::to_path_buf) {
                        if let Some(first) = vault::notes(&root).into_iter().next() {
                            self.open_note(first, window, cx);
                        }
                    }
                }
                // `open=<part>`: the vault's first note with that in its
                // name, for a device, whose paths a script does not know.
                s if s.starts_with("open=") => {
                    let part = s["open=".len()..].to_string();
                    if let Some(root) = self.vault_root().map(Path::to_path_buf) {
                        if let Some(found) = vault::notes(&root).into_iter().find(|p| p.file_stem().is_some_and(|n| n.to_string_lossy().contains(&part))) {
                            self.open_note(found, window, cx);
                        } else {
                            eprintln!("open: no note");
                        }
                    } else {
                        eprintln!("open: no vault");
                    }
                }
                "sidebar" => self.toggle_sidebar(window, cx),
                "reading" => self.toggle_reading(window, cx),
                "home" => self.show_home(window, cx),
                s if s.starts_with("key=") => {
                    if let Ok(keystroke) = Keystroke::parse_with_os(&s["key=".len()..], cx.platform_info().os) {
                        // As `press=`: into this window alone.
                        let wait = later;
                        later += GO_STEP;
                        cx.spawn_in(window, async move |_, cx| {
                            cx.background_executor().timer(Duration::from_millis(wait)).await;
                            let _ = cx.update(|window, cx| {
                                window.dispatch_event(PlatformInput::KeyDown(KeyDownEvent { keystroke, is_held: false, prefer_character_input: false }), cx);
                            });
                        })
                        .detach();
                    }
                }
                s if s.starts_with("title=") => {
                    let name = s["title=".len()..].to_string();
                    let wait = later;
                    later += GO_STEP;
                    cx.spawn_in(window, async move |this, cx| {
                        cx.background_executor().timer(Duration::from_millis(wait)).await;
                        let _ = this.update_in(cx, |s, window, cx| {
                            let Some(field) = s.shown_tab().map(|t| t.title.clone()) else { return };
                            window.focus(&field.read(cx).focus_handle(cx), cx);
                            field.update(cx, |f, cx| f.set_value(name, window, cx));
                        });
                    })
                    .detach();
                }
                // What is on it, on stderr, in its turn.
                #[cfg(target_os = "ios")]
                "clipboard" => {
                    let wait = later;
                    later += GO_STEP;
                    cx.spawn(async move |_, cx| {
                        cx.background_executor().timer(Duration::from_millis(wait)).await;
                        crate::sys::say_clipboard();
                        cx.update(|cx| eprintln!("clipboard offers {:?}", cx.clipboard_kinds()));
                    })
                    .detach();
                }
                // A picture on an iPhone's clipboard, or a page's words with their
                // looks, in its turn.
                #[cfg(target_os = "ios")]
                s if s.starts_with("copied=") => {
                    let file = PathBuf::from(&s["copied=".len()..]);
                    let wait = later;
                    later += GO_STEP;
                    cx.spawn(async move |_, cx| {
                        cx.background_executor().timer(Duration::from_millis(wait)).await;
                        match file.extension().is_some_and(|e| e == "html" || e == "rtf") {
                            true => cx.update(|cx| file_view::looks::copied_elsewhere(&file, &std::fs::read_to_string(file.with_extension("txt")).unwrap_or_default(), cx)),
                            false => crate::sys::copy_picture(&file),
                        }
                    })
                    .detach();
                }
                // A choice of the menu open, by its id; and words in the search,
                // or in the find of the note showing. Each in its turn.
                s if s.starts_with("pick=") || s.starts_with("search=") || s.starts_with("find=") => {
                    let (what, with) = s.split_once('=').map(|(a, b)| (a.to_string(), b.to_string())).unwrap_or_default();
                    let wait = later;
                    later += GO_STEP;
                    cx.spawn_in(window, async move |this, cx| {
                        cx.background_executor().timer(Duration::from_millis(wait)).await;
                        let _ = this.update_in(cx, |s, window, cx| match what.as_str() {
                            "pick" => {
                                if let Some(m) = s.menus.open.as_ref().map(|m| m.what) {
                                    s.menu_pick(m, with.into(), window, cx);
                                }
                            }
                            "search" => {
                                s.open_search(window, cx);
                                s.search_input.update(cx, |i, cx| i.set_value(with, window, cx));
                                s.run_search(cx);
                            }
                            _ if s.phones_find() => {
                                s.open_find(window, cx);
                                s.find_input.update(cx, |i, cx| i.set_value(with, window, cx));
                                s.run_find(cx);
                            }
                            _ => {
                                if let Some(note) = s.shown_file() {
                                    note.find_out_with(with, window, cx);
                                }
                            }
                        });
                    })
                    .detach();
                }
                s if s.starts_with("size=") => {
                    // The window to that size with no pointer in it, as a
                    // tiling key does, in its turn among the presses.
                    let n: Vec<f32> = s["size=".len()..].split(',').filter_map(|n| n.parse().ok()).collect();
                    if n.len() == 2 {
                        let wait = later;
                        later += GO_STEP;
                        cx.spawn_in(window, async move |_, cx| {
                            cx.background_executor().timer(Duration::from_millis(wait)).await;
                            let _ = cx.update(|window, _| window.resize(size(px(n[0]), px(n[1]))));
                        })
                        .detach();
                    }
                }
                s if s.starts_with("setpress=") || s.starts_with("setpoint=") || s.starts_with("setsize=") => {
                    // A left press and release in the settings window, in
                    // its points, once it is open; the pointer alone; or
                    // that window at another size.
                    let (what, n) = s.split_once('=').unwrap_or_default();
                    let n: Vec<f32> = n.split(',').filter_map(|n| n.parse().ok()).collect();
                    let (press, sized) = (what == "setpress", what == "setsize");
                    if n.len() == 2 {
                        let position = point(px(n[0]), px(n[1]));
                        let wait = later;
                        later += GO_STEP;
                        cx.spawn_in(window, async move |this, cx| {
                            cx.background_executor().timer(Duration::from_millis(wait)).await;
                            let Ok(Some(handle)) = this.update(cx, |s, _| s.settings) else { return };
                            let _ = handle.update(cx, |_, window, cx| {
                                if sized {
                                    return window.resize(size(position.x, position.y));
                                }
                                let modifiers = Modifiers::default();
                                window.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent { position, pressed_button: None, modifiers }), cx);
                                if !press {
                                    return;
                                }
                                window.dispatch_event(PlatformInput::MouseDown(MouseDownEvent { button: MouseButton::Left, position, modifiers, click_count: 1, first_mouse: false }), cx);
                                window.dispatch_event(PlatformInput::MouseUp(MouseUpEvent { button: MouseButton::Left, position, modifiers, click_count: 1 }), cx);
                            });
                        })
                        .detach();
                    }
                }
                s if s.starts_with("press=") || s.starts_with("rpress=") || s.starts_with("drag=") || s.starts_with("altdrag=") || s.starts_with("hold=") => {
                    // `press=x,y` or `press=x,y,clicks`; `rpress=x,y`, the
                    // right button; `drag=x,y,to_x,to_y`; `altdrag=` the
                    // same with ⌥ held; `hold=` the same with the button
                    // still down, for a picture mid-drag.
                    // Once the frame it aims at is drawn, into this window
                    // alone: nothing reaches the screen.
                    let holding = s.starts_with("hold=");
                    let alt = s.starts_with("altdrag=");
                    let dragging = s.starts_with("drag=") || alt || holding;
                    let right = s.starts_with("rpress=");
                    let n: Vec<f32> = s.split_once('=').map(|(_, v)| v.split(',').filter_map(|n| n.parse().ok()).collect()).unwrap_or_default();
                    if n.len() >= 2 {
                        let position = point(px(n[0]), px(n[1]));
                        let to = if dragging && n.len() == 4 { point(px(n[2]), px(n[3])) } else { position };
                        let click_count = if !dragging && n.len() == 3 { n[2] as usize } else { 1 };
                        let wait = later;
                        later += GO_STEP;
                        cx.spawn_in(window, async move |_, cx| {
                            cx.background_executor().timer(Duration::from_millis(wait)).await;
                            let _ = cx.update(|window, cx| {
                                let (button, modifiers) = (if right { MouseButton::Right } else { MouseButton::Left }, Modifiers { alt, ..Modifiers::default() });
                                window.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent { position, pressed_button: None, modifiers }), cx);
                                window.dispatch_event(PlatformInput::MouseDown(MouseDownEvent { button, position, modifiers, click_count, first_mouse: false }), cx);
                                if dragging {
                                    window.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent { position: to, pressed_button: Some(button), modifiers }), cx);
                                }
                                if !holding {
                                    window.dispatch_event(PlatformInput::MouseUp(MouseUpEvent { button, position: to, modifiers, click_count }), cx);
                                }
                            });
                        })
                        .detach();
                    }
                }
                // A finger, as an iPhone's screen sends one: `tap=x,y` or
                // `tap=x,y,taps` (a touch begun and ended there), `pan=x,y,to
                // x,to y` (begun at the first place, moved to the second in
                // ten steps and lifted, so what it scrolls goes on by its own
                // momentum), `longtap=x,y` (held for 700 ms, then lifted) and
                // `back=<how far>` (the swipe from the screen's edge over the
                // middle of the window, 0 to 1, let go there: past a half it
                // goes back), `roll=x,y,dx,dy` (a tap that rolls by so much
                // before it lifts). Each goes through gpui's own reading of touches,
                // into this window alone.
                s if s.starts_with("tap=") || s.starts_with("pan=") || s.starts_with("panhold=") || s.starts_with("longtap=") || s.starts_with("back=") || s.starts_with("rest=") || s.starts_with("roll=") => {
                    let (what, n) = s.split_once('=').map(|(what, v)| (what.to_string(), v.split(',').filter_map(|n| n.parse::<f32>().ok()).collect::<Vec<_>>())).unwrap_or_default();
                    let wait = later;
                    later += if what == "tap" { GO_STEP } else { GO_STEP * 3 };
                    cx.spawn_in(window, async move |_, cx| {
                        cx.background_executor().timer(Duration::from_millis(wait)).await;
                        let touch = |phase: TouchPhase, id: u64, at: Point<Pixels>| PlatformInput::Touch(TouchEvent { id: TouchId(id), phase, position: at, predicted_position: None, force: None });
                        match (what.as_str(), &n[..]) {
                            ("tap", [x, y, ..]) => {
                                let at = point(px(*x), px(*y));
                                crate::trace::stamp("tap sent");
                                for i in 0..n.get(2).map_or(1, |taps| *taps as u64) {
                                    let _ = cx.update(|window, cx| {
                                        window.dispatch_event(touch(TouchPhase::Started, 100 + i, at), cx);
                                        window.dispatch_event(touch(TouchPhase::Ended, 100 + i, at), cx);
                                    });
                                    cx.background_executor().timer(Duration::from_millis(60)).await;
                                }
                            }
                            // `panhold=`: the same, the finger held at its end 1.5 s before it lifts.
                            (what @ ("pan" | "panhold"), [x, y, tx, ty]) => {
                                let hold = what == "panhold";
                                let (from, to) = (point(px(*x), px(*y)), point(px(*tx), px(*ty)));
                                let _ = cx.update(|window, cx| window.dispatch_event(touch(TouchPhase::Started, 200, from), cx));
                                for step in 1..=10 {
                                    cx.background_executor().timer(Duration::from_millis(16)).await;
                                    let at = from + (to - from) * (step as f32 / 10.);
                                    let _ = cx.update(|window, cx| window.dispatch_event(touch(TouchPhase::Moved, 200, at), cx));
                                }
                                if hold {
                                    eprintln!("holds");
                                    cx.background_executor().timer(Duration::from_millis(1500)).await;
                                }
                                let _ = cx.update(|window, cx| window.dispatch_event(touch(TouchPhase::Ended, 200, to), cx));
                            }
                            // A finger that rests 450 ms and is taken back
                            // by the system: no tap, no long press, and for
                            // that while what is under it is lit.
                            ("rest", [x, y]) => {
                                let at = point(px(*x), px(*y));
                                eprintln!("rests");
                                let _ = cx.update(|window, cx| window.dispatch_event(touch(TouchPhase::Started, 400, at), cx));
                                cx.background_executor().timer(Duration::from_millis(450)).await;
                                let _ = cx.update(|window, cx| window.dispatch_event(touch(TouchPhase::Cancelled, 400, at), cx));
                            }
                            // A thumb's tap that rolls: down, moved by
                            // so much in four steps, and lifted.
                            ("roll", [x, y, dx, dy]) => {
                                let (from, by) = (point(px(*x), px(*y)), point(px(*dx), px(*dy)));
                                let _ = cx.update(|window, cx| window.dispatch_event(touch(TouchPhase::Started, 500, from), cx));
                                for step in 1..=4 {
                                    cx.background_executor().timer(Duration::from_millis(20)).await;
                                    let _ = cx.update(|window, cx| window.dispatch_event(touch(TouchPhase::Moved, 500, from + by * (step as f32 / 4.)), cx));
                                }
                                cx.background_executor().timer(Duration::from_millis(20)).await;
                                let _ = cx.update(|window, cx| window.dispatch_event(touch(TouchPhase::Ended, 500, from + by), cx));
                            }
                            ("longtap", [x, y]) => {
                                let at = point(px(*x), px(*y));
                                let _ = cx.update(|window, cx| window.dispatch_event(touch(TouchPhase::Started, 300, at), cx));
                                cx.background_executor().timer(Duration::from_millis(700)).await;
                                let _ = cx.update(|window, cx| window.dispatch_event(touch(TouchPhase::Ended, 300, at), cx));
                            }
                            ("back", [far, ..]) => {
                                // As a finger does it: begun a little in
                                // from the edge, pulled in ten steps with a
                                // frame drawn between each, so every step
                                // after the first lands on a window whose
                                // pages have moved; `back=<far>,1` leaves
                                // the finger down there.
                                let far = far.clamp(0., 1.);
                                let hold = n.len() > 1;
                                let start_position = cx.update(|window, _| point(px(12.), window.viewport_size().height / 2.)).unwrap_or_default();
                                let step = move |phase: BackGesturePhase, progress: f32| PlatformInput::BackGesture(BackGestureEvent { phase, start_position, progress });
                                let _ = cx.update(|window, cx| window.dispatch_event(step(BackGesturePhase::Started, 0.), cx));
                                for i in 1..=10 {
                                    cx.background_executor().timer(Duration::from_millis(16)).await;
                                    let _ = cx.update(|window, cx| window.dispatch_event(step(BackGesturePhase::Progressed, far * i as f32 / 10.), cx));
                                }
                                if !hold {
                                    cx.background_executor().timer(Duration::from_millis(16)).await;
                                    let _ = cx.update(|window, cx| window.dispatch_event(step(if far > 0.5 { BackGesturePhase::Committed } else { BackGesturePhase::Cancelled }, far), cx));
                                }
                            }
                            _ => {}
                        }
                    })
                    .detach();
                }
                // `flick=x,y,to x,to y,dy`: a gesture begun at the first
                // place, its momentum carried to the second, as a finger
                // lifted and the pointer moved on.
                // A finger along its own way, `finger=x,y@ms x,y@ms …`: down at the
                // first place, lifted at the last, through gpui's own touches.
                s if s.starts_with("finger=") => {
                    let stops: Vec<[f32; 3]> = s["finger=".len()..].split(' ').filter_map(|s| { let v: Vec<f32> = s.split([',', '@']).filter_map(|n| n.parse().ok()).collect(); v.try_into().ok() }).collect();
                    let Some(ends) = stops.last().map(|s| s[2] as u64) else { continue };
                    let wait = later;
                    later += GO_STEP + ends;
                    cx.spawn_in(window, async move |_, cx| {
                        cx.background_executor().timer(Duration::from_millis(wait)).await;
                        let began = Instant::now();
                        let mut phase = TouchPhase::Started;
                        loop {
                            let ms = began.elapsed().as_secs_f32() * 1000.;
                            let at = stops.windows(2).find(|w| ms < w[1][2]).map(|w| (0..2).map(|i| w[0][i] + (w[1][i] - w[0][i]) * ((ms - w[0][2]) / (w[1][2] - w[0][2])).max(0.)).collect::<Vec<_>>());
                            let up = at.is_none();
                            let at = at.unwrap_or_else(|| stops[stops.len() - 1][..2].to_vec());
                            let now = if up { TouchPhase::Ended } else { phase };
                            let event = PlatformInput::Touch(TouchEvent { id: TouchId(7), phase: now, position: point(px(at[0]), px(at[1])), predicted_position: None, force: None });
                            let _ = cx.update(|window, cx| window.dispatch_event(event, cx));
                            if up {
                                break;
                            }
                            phase = TouchPhase::Moved;
                            cx.background_executor().timer(Duration::from_millis(8)).await;
                        }
                    })
                    .detach();
                }
                s if s.starts_with("flick=") => {
                    let n: Vec<f32> = s["flick=".len()..].split(',').filter_map(|n| n.parse().ok()).collect();
                    if let [x, y, tx, ty, dy] = n[..] {
                        let wait = later;
                        later += GO_STEP;
                        cx.spawn_in(window, async move |_, cx| {
                            cx.background_executor().timer(Duration::from_millis(wait)).await;
                            let delta = ScrollDelta::Pixels(point(px(0.), px(dy)));
                            let modifiers = Modifiers::default();
                            let _ = cx.update(|window, cx| {
                                let position = point(px(x), px(y));
                                window.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent { position, pressed_button: None, modifiers }), cx);
                                window.dispatch_event(PlatformInput::Scroll(ScrollEvent { position, delta, modifiers, touch_phase: TouchPhase::Started, source: ScrollSource::Pointer }), cx);
                            });
                            for _ in 0..10 {
                                cx.background_executor().timer(Duration::from_millis(16)).await;
                                let _ = cx.update(|window, cx| {
                                    let position = point(px(tx), px(ty));
                                    window.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent { position, pressed_button: None, modifiers }), cx);
                                    window.dispatch_event(PlatformInput::Scroll(ScrollEvent { position, delta, modifiers, touch_phase: TouchPhase::Moved, source: ScrollSource::Pointer }), cx);
                                });
                            }
                        })
                        .detach();
                    }
                }
                s if s.starts_with("point=") || s.starts_with("wheel=") || s.starts_with("cmdwheel=") || s.starts_with("pinch=") => {
                    // `point=x,y`: the pointer there, nothing pressed;
                    // `wheel=x,y,dy`: a wheel's turn there, a gesture of
                    // its own, `cmdwheel=` the same with ⌘ held; `pinch=x,y,d`
                    // a pinch there by `d` (0.1 is a tenth larger). Into this
                    // window alone.
                    let wheel = s.starts_with("wheel=") || s.starts_with("cmdwheel=");
                    let cmd = s.starts_with("cmdwheel=");
                    let pinch = s.starts_with("pinch=");
                    let n: Vec<f32> = s.split_once('=').map(|(_, v)| v.split(',').filter_map(|n| n.parse().ok()).collect()).unwrap_or_default();
                    if n.len() >= 2 {
                        let position = point(px(n[0]), px(n[1]));
                        let dy = n.get(2).copied().unwrap_or(0.);
                        let wait = later;
                        later += GO_STEP;
                        cx.spawn_in(window, async move |_, cx| {
                            cx.background_executor().timer(Duration::from_millis(wait)).await;
                            let _ = cx.update(|window, cx| {
                                let modifiers = Modifiers { platform: cmd, ..Default::default() };
                                window.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent { position, pressed_button: None, modifiers }), cx);
                                if wheel {
                                    let delta = ScrollDelta::Pixels(point(px(0.), px(dy)));
                                    window.dispatch_event(PlatformInput::Scroll(ScrollEvent { position, delta, modifiers, touch_phase: TouchPhase::Started, source: ScrollSource::Pointer }), cx);
                                }
                                if pinch {
                                    window.dispatch_event(PlatformInput::Pinch(PinchEvent { position, delta: dy, modifiers, phase: TouchPhase::Moved }), cx);
                                }
                            });
                        })
                        .detach();
                    }
                }
                s if s.starts_with("filesover=") || s.starts_with("filesdrop=") => {
                    // `filesover=x,y,path|path`: files dragged from another
                    // app held there; `filesdrop=` the same, let go.
                    let drop = s.starts_with("filesdrop=");
                    let n: Vec<String> = s.split_once('=').map(|(_, v)| v.splitn(3, ',').map(String::from).collect()).unwrap_or_default();
                    if let [x, y, paths] = n.as_slice() {
                        let position = point(px(x.parse().unwrap_or(0.)), px(y.parse().unwrap_or(0.)));
                        let paths = ExternalPaths(paths.split('|').map(PathBuf::from).collect());
                        let wait = later;
                        later += GO_STEP;
                        cx.spawn_in(window, async move |_, cx| {
                            cx.background_executor().timer(Duration::from_millis(wait)).await;
                            let _ = cx.update(|window, cx| window.dispatch_event(PlatformInput::FileDrop(FileDropEvent::Entered { position, paths }), cx));
                            cx.background_executor().timer(Duration::from_millis(60)).await;
                            let _ = cx.update(|window, cx| window.dispatch_event(PlatformInput::FileDrop(FileDropEvent::Pending { position }), cx));
                            if drop {
                                cx.background_executor().timer(Duration::from_millis(60)).await;
                                let _ = cx.update(|window, cx| window.dispatch_event(PlatformInput::FileDrop(FileDropEvent::Submit { position }), cx));
                            }
                        })
                        .detach();
                    }
                }
                s if s.starts_with("panel:") => {
                    // The file panel's window, or From Obsidian's where no
                    // panel is open (`widgets::probe`).
                    let step = s["panel:".len()..].to_string();
                    let wait = later;
                    later += GO_STEP;
                    cx.spawn_in(window, async move |this, cx| {
                        cx.background_executor().timer(Duration::from_millis(wait)).await;
                        let _ = this.update_in(cx, |s, window, cx| s.probe_panel(&step, window, cx));
                    })
                    .detach();
                }
                s if s.starts_with("container=") => {
                    // `container=<folder>`: chosen, as the panel would answer.
                    let dir = PathBuf::from(&s["container=".len()..]);
                    let wait = later;
                    later += GO_STEP;
                    cx.spawn_in(window, async move |this, cx| {
                        cx.background_executor().timer(Duration::from_millis(wait)).await;
                        let _ = this.update_in(cx, |s, window, cx| s.take_container(dir, window, cx));
                    })
                    .detach();
                }
                s if s == "obsidian" || s.starts_with("obsidian=") => {
                    let what = s.strip_prefix("obsidian=").unwrap_or("").to_string();
                    let wait = later;
                    later += GO_STEP;
                    cx.spawn_in(window, async move |this, cx| {
                        cx.background_executor().timer(Duration::from_millis(wait)).await;
                        let _ = this.update(cx, |s, cx| s.probe_obsidian(&what, cx));
                    })
                    .detach();
                }
                "files" => {
                    // The files as the window has them, in its turn among
                    // the presses and keys: the note showing, the tabs,
                    // the rows chosen, where the keyboard is, and the
                    // vault's notes on the disk.
                    let wait = later;
                    later += GO_STEP;
                    cx.spawn_in(window, async move |this, cx| {
                        cx.background_executor().timer(Duration::from_millis(wait)).await;
                        let _ = this.update_in(cx, |s, window, cx| {
                            let name = |p: &PathBuf| p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                            let keys = if s.tree_focus.is_focused(window) {
                                "tree"
                            } else if s.focus.is_focused(window) {
                                "window"
                            } else if s.shown_file().is_some_and(|n| n.focused(window, cx)) {
                                "words"
                            } else {
                                "elsewhere"
                            };
                            let on_disk: Vec<String> = s.vault_root().map(|r| vault::notes(r).iter().map(|p| p.strip_prefix(r).unwrap_or(p).to_string_lossy().to_string()).collect()).unwrap_or_default();
                            eprintln!(
                                "files shown {:?} tabs {:?} chosen {:?} lit {:?} keys {keys} disk {on_disk:?}",
                                s.shown.as_ref().map(name),
                                s.tabs.iter().map(|t| name(&t.path)).collect::<Vec<_>>(),
                                s.choice.marked.iter().map(name).collect::<Vec<_>>(),
                                s.visible_rows().iter().filter(|(p, _)| s.row_lit(p)).map(|(p, _)| name(p)).collect::<Vec<_>>(),
                            );
                        });
                    })
                    .detach();
                }
                s if s == "end" || s.starts_with("caret=") || s.starts_with("scroll=") => {
                    if let Some(note) = self.shown_file() {
                        note.probe(s, window, cx);
                    }
                }
                "assets" => self.set_side_view(SideView::Assets, window, cx),
                // `renamefile=<path>::<name>`: a file renamed as the sheet
                // renames it, in its turn, after a `preview=` before it.
                s if s.starts_with("renamefile=") => {
                    if let Some((path, name)) = s["renamefile=".len()..].split_once("::") {
                        let (path, name) = (PathBuf::from(path), name.to_string());
                        let wait = later;
                        later += GO_STEP;
                        cx.spawn_in(window, async move |this, cx| {
                            cx.background_executor().timer(Duration::from_millis(wait)).await;
                            let _ = this.update_in(cx, |s, window, cx| {
                                s.rename_entry(&path, &name, window, cx);
                                cx.notify();
                            });
                        })
                        .detach();
                    }
                }
                // What the preview's player has read of its file, on stderr.
                s if s.starts_with("showvault=") => {
                    // That vault chosen, as the vaults' list does.
                    let root = PathBuf::from(&s["showvault=".len()..]);
                    let wait = later;
                    later += GO_STEP;
                    cx.spawn_in(window, async move |this, cx| {
                        cx.background_executor().timer(Duration::from_millis(wait)).await;
                        let _ = this.update_in(cx, |s, window, cx| s.switch_vault(root, window, cx));
                    })
                    .detach();
                }
                s if s.starts_with("preview=") => {
                    let file = PathBuf::from(&s["preview=".len()..]);
                    let wait = later;
                    later += GO_STEP;
                    cx.spawn_in(window, async move |this, cx| {
                        cx.background_executor().timer(Duration::from_millis(wait)).await;
                        let _ = this.update_in(cx, |s, window, cx| s.open_asset(file, window, cx));
                    })
                    .detach();
                }
                s if s.starts_with("attach=") => {
                    if let Some(note) = self.shown_file() {
                        note.put_files(vec![PathBuf::from(&s["attach=".len()..])], cx).detach();
                    }
                }
                "search" => {
                    self.open_search(window, cx);
                    self.search_input.update(cx, |s, cx| s.set_value("note", window, cx));
                    self.run_search(cx);
                }
                "find" => {
                    if let Some(note) = self.shown_file() {
                        note.find_out_with("the".into(), window, cx);
                    }
                }
                "vault" => self.start_new_vault(window, cx),
                "export" => {
                    if let Some(path) = self.shown.clone() {
                        self.open_export(path, window, cx);
                    }
                }
                "print" => {
                    if let Some(path) = self.shown.clone() {
                        self.print_note(path, window, cx);
                    }
                }
                s if s.starts_with("insert=") => {
                    // `insert=table|image|file`: Insert's choice in the note
                    // showing, at its caret; a picture or a file through the
                    // system's picker, which stays on the screen.
                    if let Some(kind) = crate::insert::kind(&format!("insert-{}", &s["insert=".len()..])) {
                        let wait = later;
                        later += GO_STEP;
                        cx.spawn_in(window, async move |this, cx| {
                            cx.background_executor().timer(Duration::from_millis(wait)).await;
                            let _ = this.update_in(cx, |this, window, cx| {
                                if let Some(note) = this.shown_file() {
                                    crate::insert::bring(note, kind, window, cx);
                                }
                            });
                        })
                        .detach();
                    }
                }
                "focus" => {
                    // The keyboard in the note, as a press in its words puts it.
                    if let Some(note) = self.shown_file() {
                        note.focus(window, cx);
                    }
                }
                // `uikeys=<words>`: typed as an iPhone's keyboard types
                // them (`\n` its Return, a newline as it sends one),
                // through UIKit into whatever has the keyboard
                // (`sys::keyboard_types`), and whether anything took them
                // said on stderr; `uidelete`, its delete key once.
                s if s.starts_with("uikeys=") || s == "uidelete" => {
                    let words = s.strip_prefix("uikeys=").map(|w| w.replace("\\n", "\n"));
                    let wait = later;
                    later += GO_STEP;
                    cx.spawn_in(window, async move |_, cx| {
                        cx.background_executor().timer(Duration::from_millis(wait)).await;
                        let _ = cx.update(|window, _| eprintln!("uikeys {}", crate::sys::keyboard_types(window, words.as_deref())));
                    })
                    .detach();
                }
                // How long the window takes to be drawn, at rest, with the
                // sidebar's list scrolled, and with the vault's page, then the
                // note's own (`bench=40`).
                s if s.starts_with("bench=") => {
                    let step = s.to_string();
                    let times: usize = s["bench=".len()..].parse().unwrap_or(40).max(1);
                    let wait = later;
                    later += GO_STEP;
                    cx.spawn_in(window, async move |this, cx| {
                        cx.background_executor().timer(Duration::from_millis(wait)).await;
                        let _ = cx.update(|window, cx| {
                            let Some(shell) = this.upgrade() else { return };
                            let (list, page) = {
                                let s = shell.read(cx);
                                let list = if s.side_view == SideView::Assets { s.library.scroll.clone() } else { s.side_scroll.clone() };
                                (list, s.shown.is_none().then(|| s.home.scroll(&s.home.folder())))
                            };
                            let turns = [("the window", 0., Some(list.clone())), ("the list", 400., Some(list.clone())), ("the page", 200., page)];
                            for (what, by, list) in turns.into_iter().filter_map(|(what, by, list)| Some((what, by, list?))) {
                                let mut took: Vec<f64> = (0..times)
                                    .map(|n| {
                                        list.set_offset(point(px(0.), px(-by * n as f32).max(-list.max_offset().y)));
                                        shell.update(cx, |_, cx| cx.notify());
                                        let at = std::time::Instant::now();
                                        window.draw(cx).clear(cx);
                                        at.elapsed().as_secs_f64() * 1000.
                                    })
                                    .collect();
                                took.sort_by(f64::total_cmp);
                                eprintln!("bench {what}: {:.2} ms, {:.2} at most", took[times / 2], took[times - 1]);
                                list.set_offset(point(px(0.), px(0.)));
                            }
                            // An iPhone's three pages, two side by side under a finger.
                            let tabs = shell.read(cx).front_sizes().tabs && shell.read(cx).home.folder().is_none() && shell.read(cx).shown.is_none();
                            for from in contents::pages::Tab::ALL.into_iter().take(if tabs { 2 } else { 0 }) {
                                let home = shell.read(cx).home.clone();
                                home.turn_to(from);
                                home.slide_begins();
                                let mut took: Vec<f64> = (0..times)
                                    .map(|_| {
                                        home.slide_by(-0.9 / times as f32);
                                        shell.update(cx, |_, cx| cx.notify());
                                        let at = std::time::Instant::now();
                                        window.draw(cx).clear(cx);
                                        at.elapsed().as_secs_f64() * 1000.
                                    })
                                    .collect();
                                let first = took[0];
                                took.sort_by(f64::total_cmp);
                                eprintln!("bench from {}: {:.2} ms, {:.2} at most, the first {first:.2}", from.key(), took[times / 2], took[times - 1]);
                                home.turn_to(from);
                            }
                            if let Some(note) = shell.read(cx).shown_file() {
                                note.probe(&step, window, cx);
                            }
                        });
                    })
                    .detach();
                }
                // What the note does itself (`Note::probe`), in its turn.
                s if matches!(s, "where" | "sel" | "tops" | "text") || ["cell=", "hover=", "picture=", "pichover=", "layout=", "table=", "type=", "ime=", "imeput=", "exports="].iter().any(|step| s.starts_with(step)) => {
                    let step = s.to_string();
                    let wait = later;
                    later += GO_STEP;
                    cx.spawn_in(window, async move |this, cx| {
                        cx.background_executor().timer(Duration::from_millis(wait)).await;
                        let _ = this.update_in(cx, |s, window, cx| {
                            let Some(note) = s.shown_file() else { return };
                            note.probe(&step, window, cx);
                            if step == "where" {
                                eprintln!(" open {}", s.tabs.len());
                            }
                        });
                    })
                    .detach();
                }
                "notes" => {
                    // The vault's first three notes, as tabs.
                    if let Some(root) = self.vault_root().map(Path::to_path_buf) {
                        for note in vault::notes(&root).into_iter().take(3) {
                            self.open_note(note, window, cx);
                        }
                    }
                }
                "close" => self.close_nearest(window, cx),
                // Drawn every so often for as long as the copy runs, which a
                // covered window is not by itself.
                "draws" => {
                    cx.spawn_in(window, async move |_, cx| {
                        loop {
                            cx.background_executor().timer(Duration::from_millis(80)).await;
                            // Every window of the copy: the settings', the menu bar note's.
                            let drawn = cx.update(|_, cx| {
                                for handle in cx.windows() {
                                    cx.defer(move |cx| {
                                        let _ = handle.update(cx, |_, window, _| {
                                            window.refresh();
                                            crate::sys::draw_covered(window);
                                        });
                                    });
                                }
                            });
                            if drawn.is_err() {
                                break;
                            }
                        }
                    })
                    .detach();
                }
                // The CJK face changed as its tile changes it, a moment on,
                // the note open: `cjkface=<key>`.
                s if s.starts_with("cjkface=") => {
                    let key = s["cjkface=".len()..].to_string();
                    let wait = later + 300;
                    later += GO_STEP;
                    cx.spawn_in(window, async move |this, cx| {
                        cx.background_executor().timer(Duration::from_millis(wait)).await;
                        let _ = this.update(cx, |s, cx| s.probe_cjk_face(key, cx));
                    })
                    .detach();
                }
                // The list of the system's faces a Custom tile opens, in the
                // settings window: `fontlist=english`, `cjk` or `mono`, and
                // `fontlist=cjk:<words>` with words in its search.
                s if s.starts_with("fontlist=") => {
                    let rest = s["fontlist=".len()..].to_string();
                    let (which, words) = rest.split_once(':').map(|(a, b)| (a.to_string(), b.to_string())).unwrap_or((rest.clone(), String::new()));
                    let slot = match which.as_str() {
                        "cjk" => crate::fonts::Slot::Cjk,
                        "mono" => crate::fonts::Slot::Mono,
                        _ => crate::fonts::Slot::English,
                    };
                    let wait = later + 600;
                    later += GO_STEP;
                    cx.spawn_in(window, async move |this, cx| {
                        cx.background_executor().timer(Duration::from_millis(wait)).await;
                        let _ = cx.update(|_, cx| {
                            let Some(shell) = this.upgrade() else { return };
                            let Some(handle) = shell.read(cx).settings else { return };
                            let _ = cx.update_window(handle, |_, window, cx| {
                                shell.update(cx, |s, cx| {
                                    s.probe_font_list(slot, &words, window, cx);
                                })
                            });
                        });
                    })
                    .detach();
                }
                // A newer version waits, as a check finding one says: the
                // gear's and About's dots. Nothing is fetched.
                "updatefound" => self.update.found = Some("9.9.9".into()),
                // Each state the Updates button comes to, drawn with nothing
                // fetched; `check` is the button's own press, fetched.
                "check" => self.check_updates(true, cx),
                "checking" => self.update.checking = true,
                "uptodate" => self.update.outcome = Some(Outcome::UpToDate),
                "checkfailed" => self.update.outcome = Some(Outcome::CheckFailed(tf("The check did not go through: {why}", &[("why", &"GitHub answered 404")]))),
                "downloading" => {
                    self.update.found = Some("9.9.9".into());
                    self.update.installing = Some(Installing::Downloading(Some(100)));
                }
                "installing" => {
                    self.update.found = Some("9.9.9".into());
                    self.update.installing = Some(Installing::Placing);
                }
                "installfailed" => {
                    self.update.found = Some("9.9.9".into());
                    self.update.outcome = Some(Outcome::InstallFailed(tf("The update did not go through: {e}", &[("e", &"the disk image could not be opened")])));
                }
                // Open at login refused by the system, and a shortcut's
                // keys refused, as their presses leave them.
                "loginrefused" => {
                    self.login_said = Some("Operation not permitted".into());
                    self.login_said_at.set(Said::New);
                }
                // A notice, as a failure says one: over the page, moving nothing.
                "notice" => self.say(tf("The note could not be written: {why}", &[("why", &"Permission denied (os error 13)")]), cx),
                "shortcutwrong" => self.record_said = Some(t(onyx_core::shortcut::Invalid::NoModifier.said()).into()),
                "hints" => self.tabs_row.hints = true,
                "type" => {
                    if let Some(note) = self.shown_file() {
                        note.probe("type=Hello, probe. ", window, cx);
                    }
                }
                s if s.starts_with("srctype=") => {
                    // As keys typed in the source pane, in its turn: the
                    // keyboard there, the words a character at a time
                    // through its input handler.
                    let words = s["srctype=".len()..].to_string();
                    let wait = later;
                    later += GO_STEP;
                    cx.spawn_in(window, async move |this, cx| {
                        cx.background_executor().timer(Duration::from_millis(wait)).await;
                        // Each key in an update of its own: in one, the
                        // pane hears them as one change, a paste.
                        for c in words.chars() {
                            let _ = this.update_in(cx, |this, window, cx| {
                                if let Some(note) = this.shown_file().filter(|n| this.source_on && n.is_note()) {
                                    note.probe_source(&c.to_string(), &this.look, &Self::source_menu(cx), window, cx);
                                }
                            });
                            cx.background_executor().timer(Duration::from_millis(10)).await;
                        }
                    })
                    .detach();
                }
                // In its turn, so a probe can put it away after keys.
                "source" => {
                    let wait = later;
                    later += GO_STEP;
                    cx.spawn_in(window, async move |this, cx| {
                        cx.background_executor().timer(Duration::from_millis(wait)).await;
                        let _ = this.update_in(cx, |s, window, cx| s.toggle_source(window, cx));
                    })
                    .detach();
                }
                // A right click in the source pane at a point of the
                // window, as the mouse makes one.
                s if s.starts_with("srcmenu=") => {
                    let n: Vec<f32> = s["srcmenu=".len()..].split(',').filter_map(|v| v.parse().ok()).collect();
                    if let [x, y] = n[..] {
                        let wait = later;
                        later += GO_STEP;
                        cx.spawn_in(window, async move |this, cx| {
                            cx.background_executor().timer(Duration::from_millis(wait)).await;
                            let _ = this.update_in(cx, |this, window, cx| {
                                if let Some(note) = this.shown_file() {
                                    note.probe_source_press(point(px(x), px(y)), window, cx);
                                }
                            });
                        })
                        .detach();
                    }
                }
                "emaki" => self.toggle_emaki(window, cx),
                // Words in Emaki's panel as an input method hands them over:
                // `compose=<words>` still being composed, `commit=<words>`
                // put in.
                s if s.starts_with("compose=") || s.starts_with("commit=") => {
                    let (wait, step) = (later, s.to_string());
                    later += GO_STEP;
                    cx.spawn_in(window, async move |this, cx| {
                        cx.background_executor().timer(Duration::from_millis(wait)).await;
                        let _ = this.update_in(cx, |this, window, cx| {
                            let Some(panel) = this.emaki.clone() else { return };
                            panel.update(cx, |e, cx| match step.split_once('=') {
                                Some(("compose", words)) => e.replace_and_mark_text_in_range(None, words, None, window, cx),
                                Some((_, words)) => e.replace_text_in_range(None, words, window, cx),
                                None => {}
                            });
                        });
                    })
                    .detach();
                }
                // The menu bar note, in its turn (`menubar::probe`).
                s if s.starts_with("menunote") => {
                    let step = s.to_string();
                    let wait = later;
                    later += GO_STEP;
                    cx.spawn_in(window, async move |_, cx| {
                        cx.background_executor().timer(Duration::from_millis(wait)).await;
                        let _ = cx.update(|_, cx| crate::menubar::probe(&step, cx));
                    })
                    .detach();
                }
                // The pause before what comes next, in milliseconds.
                // A file the system hands over, as Open With does.
                #[cfg(not(target_os = "ios"))]
                s if s.starts_with("handed=") => {
                    let path = PathBuf::from(&s["handed=".len()..]);
                    let wait = later;
                    later += GO_STEP;
                    cx.spawn(async move |_, cx| {
                        cx.background_executor().timer(Duration::from_millis(wait)).await;
                        cx.update(|cx| crate::handed(vec![path], cx));
                    })
                    .detach();
                }
                // ⌘Q, as the menu's Quit.
                "quit" => {
                    let wait = later;
                    later += GO_STEP;
                    cx.spawn_in(window, async move |_, cx| {
                        cx.background_executor().timer(Duration::from_millis(wait)).await;
                        let _ = cx.update(|_, cx| crate::quit(cx));
                    })
                    .detach();
                }
                // A picture there and then, the window left open: a motion
                // looked at part way.
                s if s.starts_with("shot=") => {
                    let path = PathBuf::from(&s["shot=".len()..]);
                    let wait = later;
                    cx.spawn_in(window, async move |this, cx| {
                        cx.background_executor().timer(Duration::from_millis(wait)).await;
                        Self::shoot(&this, &path, cx);
                    })
                    .detach();
                }
                // Eight pictures 45 ms apart from the step before it on:
                // `<path>1.png` and so on.
                s if s.starts_with("film=") => {
                    let path = s["film=".len()..].to_string();
                    let wait = later.saturating_sub(GO_STEP);
                    cx.spawn_in(window, async move |this, cx| {
                        cx.background_executor().timer(Duration::from_millis(wait)).await;
                        for i in 1..=8 {
                            cx.background_executor().timer(Duration::from_millis(45)).await;
                            Self::shoot(&this, Path::new(&format!("{path}{i}.png")), cx);
                        }
                    })
                    .detach();
                }
                s if s.starts_with("wait=") => later += s["wait=".len()..].parse::<u64>().unwrap_or(0),
                // `mark`: a line printed at its turn, for a script that
                // takes a picture of the screen at each (a simulator's).
                "mark" => {
                    let wait = later;
                    later += GO_STEP * 2;
                    cx.spawn(async move |_, cx| {
                        cx.background_executor().timer(Duration::from_millis(wait)).await;
                        eprintln!("mark");
                    })
                    .detach();
                }
                "menu" => {
                    let first = self.vault.as_ref().and_then(|v| v.tree.children.iter().find(|e| !e.dir).map(|e| e.path.clone()));
                    if let Some(p) = first {
                        self.pressed = Some(p.clone());
                        let entries = self.entry_menu(&p, cx);
                        self.menus.show("entry", point(px(120.), px(200.)), entries);
                    }
                }
                // A name written over where it stands, in its turn: `row`, the
                // first entry's row (`folder`, the first folder's), `tab`,
                // the tab showing, `page`, the first note on the vault's
                // page (`card`, the first folder there), `band`, `switch`
                // and `vault`, the vault's in each of its places.
                s if s.starts_with("rename=") => {
                    let at = s["rename=".len()..].to_string();
                    let wait = later;
                    later += GO_STEP;
                    cx.spawn_in(window, async move |this, cx| {
                        cx.background_executor().timer(Duration::from_millis(wait)).await;
                        let _ = this.update_in(cx, |s, window, cx| {
                            let entry = |dir: bool| s.vault.as_ref().and_then(|v| v.tree.children.iter().find(|e| e.dir == dir).map(|e| e.path.clone()));
                            let root = s.vault_root().map(Path::to_path_buf);
                            let (of, at) = match at.as_str() {
                                "folder" => (entry(true), NameAt::Row),
                                "tab" => (s.shown.clone(), NameAt::Tab),
                                "page" => (entry(false), NameAt::Page),
                                "card" => (entry(true), NameAt::Page),
                                "band" => (root, NameAt::Band),
                                "switch" => (root, NameAt::Switch),
                                "vault" => (root, NameAt::Vault),
                                _ => (entry(false), NameAt::Row),
                            };
                            if let Some(of) = of {
                                s.start_rename(of, at, window, cx);
                            }
                        });
                    })
                    .detach();
                }
                // Typed over what is chosen in the name being written, as keys
                // do, in its turn.
                s if s.starts_with("name=") => {
                    let words = s["name=".len()..].to_string();
                    let wait = later;
                    later += GO_STEP;
                    cx.spawn_in(window, async move |this, cx| {
                        cx.background_executor().timer(Duration::from_millis(wait)).await;
                        let _ = this.update_in(cx, |s, window, cx| {
                            let field = s.moving.as_ref().and_then(|m| m.name_field()).unwrap_or_else(|| s.rename_input.clone());
                            field.update(cx, |i, cx| i.replace(words, window, cx));
                        });
                    })
                    .detach();
                }
                "rename" => {
                    let first = self.vault.as_ref().and_then(|v| v.tree.children.iter().find(|e| !e.dir).map(|e| e.path.clone()));
                    if let Some(p) = first {
                        self.start_rename(p, NameAt::Row, window, cx);
                    }
                }
                _ => {}
            }
        }
        cx.notify();
        self.go_ends = later;
    }
}

impl Focusable for Shell {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

#[cfg(test)]
mod tests {
    // By name: a glob here would bring in gpui's own `test`.
    use super::{FADE_ROOM, PANE_SLACK, Pane, READ_W, SHEET_MOST, beside, fade_strength, one_line, pane_back, pane_unfit, shared_out, sheet_width, between};

    #[test]
    fn the_pane_asked_for_last_keeps_its_room() {
        let both = |_| true;
        let room = 320. + 340. + 400.;
        assert_eq!(pane_unfit([Pane::Emaki, Pane::Source], both, room - 1.), Some(Pane::Source));
        assert_eq!(pane_unfit([Pane::Source, Pane::Emaki], both, room - 1.), Some(Pane::Emaki));
        assert_eq!(pane_unfit([Pane::Emaki, Pane::Source], both, room), None);
        // One alone has its room in any card.
        assert_eq!(pane_unfit([Pane::Emaki, Pane::Source], |p| p == Pane::Emaki, 300.), None);
        // It comes back past the width it went at, or when the other goes.
        let emaki = |p| p == Pane::Emaki;
        assert!(!pane_back(Pane::Source, emaki, room + PANE_SLACK - 1.));
        assert!(pane_back(Pane::Source, emaki, room + PANE_SLACK));
        assert!(pane_back(Pane::Source, |_| false, 300.));
    }

    #[test]
    fn a_pane_never_widens_the_note() {
        // A window with room to spare, a laptop's whole screen, a big
        // monitor's: whatever a pane leaves the sheet.
        for page in [900., 1456., 3000.] {
            let own = sheet_width(page, page);
            assert!(own > READ_W && own < page, "{page}: {own}");
            let widths: Vec<f32> = (0..=20).map(|i| sheet_width(page, page * (1. - i as f32 / 20.))).collect();
            assert!(widths.iter().all(|w| *w <= own) && widths.windows(2).all(|w| w[1] <= w[0]), "{page}: {widths:?}");
        }
        // Its own width while there is room, then the room.
        assert_eq!(sheet_width(3000., 1200.), SHEET_MOST);
        assert_eq!(sheet_width(3000., 500.), 500.);
    }

    #[test]
    fn two_panes_take_what_the_note_cannot() {
        assert_eq!(shared_out(400., 300., 600.), (400., 300.));
        assert_eq!(shared_out(400., 300., 750.), (400., 350.));
        assert_eq!(shared_out(400., 300., 1000.), (500., 500.));
        assert_eq!(shared_out(300., 400., 1000.), (500., 500.));
    }

    #[test]
    fn a_pane_sliding_takes_the_sheet_straight_there() {
        let stands = [960., 1200., 1100., 700.];
        assert_eq!([(0., 0.), (1., 0.), (0., 1.), (1., 1.)].map(|(a, b)| between(stands, a, b)), stands);
        assert_eq!(between(stands, 0.5, 0.), 1080.);
        assert_eq!(between(stands, 1., 0.5), 950.);
    }

    #[test]
    fn with_little_room_the_sheet_is_the_room() {
        for page in [0., 500., 699.] {
            assert_eq!(sheet_width(page, page), page);
        }
    }

    #[test]
    fn a_typed_name_is_one_line() {
        assert_eq!(one_line("  March trip "), "March trip");
        assert_eq!(one_line("March\ntrip"), "March trip");
        assert_eq!(one_line("March\r\n\n  trip\n"), "March trip");
        assert_eq!(one_line(" \n "), "");
    }

    #[test]
    fn an_edge_fade_grows_with_the_room_left() {
        assert_eq!(fade_strength(0.), 0.);
        assert_eq!(fade_strength(-40.), 0.);
        assert_eq!(fade_strength(FADE_ROOM), 1.);
        assert_eq!(fade_strength(FADE_ROOM * 4.), 1.);
        let steps: Vec<f32> = (0..=56).map(|r| fade_strength(r as f32 * FADE_ROOM / 56.)).collect();
        assert!(steps.windows(2).all(|w| w[1] > w[0]), "it rises at every step");
        assert!(steps.windows(2).all(|w| w[1] - w[0] < 0.05), "no step is a jump");
    }

    /// ⌃⇥ from tab to tab, round the row's ends; from the vault's page to its
    /// first, and the other way to its last.
    #[test]
    fn the_tab_beside_is_round_the_ends() {
        assert_eq!([beside(Some(0), 3, 1), beside(Some(2), 3, 1), beside(Some(0), 3, -1)], [Some(1), Some(0), Some(2)]);
        assert_eq!([beside(None, 3, 1), beside(None, 3, -1), beside(None, 0, 1)], [Some(0), Some(2), None]);
    }
}

/// Why a name was refused, in the window's words: a name taken says whose
/// it is, as a new note's or folder's row says it, not the system's
/// sentence, which is English in every language.
pub(crate) fn name_refused(path: &Path, name: &str, e: &std::io::Error) -> String {
    let named = one_line(name).trim().to_string();
    match e.kind() {
        std::io::ErrorKind::AlreadyExists if path.is_dir() => tf("There is already a folder named {name}.", &[("name", &named)]),
        std::io::ErrorKind::AlreadyExists if vault::is_note(path) => tf("There is already a note named {name}.", &[("name", &named)]),
        std::io::ErrorKind::InvalidInput => t("A name can't be empty.").to_string(),
        _ if vault::too_long(e) => t("The name is too long.").to_string(),
        _ => tf("The name was not changed: {why}", &[("why", &e)]),
    }
}
