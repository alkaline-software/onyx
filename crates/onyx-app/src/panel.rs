//! The file panel: Onyx's own, wherever a folder or files are asked for
//! (the container, From Obsidian's two folders, the person's picture, a
//! file for a note, a file for Emaki's message) and wherever something is
//! named and placed (an export). It is Emaki's opening
//! panel, so the studio's products ask in one way, the same on every
//! system; never the system's dialog. An iPhone and an iPad keep theirs,
//! where an app reaches no folder but through it.
//!
//! Laid out as a Mac's open panel is: a window of its own with the close
//! button alone among the traffic lights; at its left the computer, the
//! folders pinned and those used last; at its top back and forward, the
//! folder showing as a button that lists the folders it is in, and the
//! search; then the folder's list, its columns named over it, a folder
//! opened in place by its arrow, the rows on alternate grounds; at its
//! foot New Folder, the name where one is given, Cancel and what the panel
//! is for.
//!
//! `ask` opens it and hands back what will be chosen; nothing when it is
//! let go. One is open at a time: asked for something else, the one open
//! is let go first.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant, SystemTime};

use futures::channel::oneshot;
use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::scroll::ScrollableElement as _;
use gpui_component::tooltip::ManagedTooltipExt as _;
use gpui_component::{h_flex, v_flex, ActiveTheme as _, Icon, Sizable as _};

use onyx_core::browse::{self, Entry, Listing};
use onyx_core::fsops::{self, Journal, Kind, Op};
use onyx_core::{paths, vault};

use crate::i18n::{count, phrase, t, tf};
use crate::shell::{edge_fade, CloseTab};
use crate::sys::cloud;
use crate::ui_state::UiState;
use crate::widgets::{choice_pill, float_shadow, next_frame, swallow_click, tip, Motion, Press, FOLD_ANIM};

const PANEL_CONTEXT: &str = "FilePanel";

const PANEL_W: Pixels = px(820.);
const PANEL_H: Pixels = px(520.);
const PANEL_MIN: Size<Pixels> = Size { width: px(640.), height: px(400.) };
const SIDE_W: Pixels = px(190.);
const BAR_H: f32 = 52.;
const HEAD_H: f32 = 26.;
const ROW_H: f32 = 24.;
const FOOT_H: f32 = 56.;
/// The list's columns, one set for its head and every row: the room
/// at the list's sides; inside a row, before its first column and after
/// its last; a level's indent; the arrow's column; the icon and the room
/// after it; the fixed columns at the right, each after a gap.
const LIST_X: f32 = 8.;
const CELL_X: f32 = 8.;
const STEP: f32 = 16.;
const TWIST_W: f32 = 18.;
const ICON_W: f32 = 16.;
const ICON_GAP: f32 = 6.;
const SIZE_W: f32 = 72.;
const DATE_W: f32 = 136.;
const COL_GAP: f32 = 16.;
/// Name's column: as wide as the longest name showing needs, from its
/// default to its most; dragged, as wide as it was left, and never under
/// its least. The others' least and most when dragged.
const NAME_W: f32 = 280.;
const NAME_MAX: f32 = 560.;
const NAME_MIN: f32 = 140.;
const NAME_MOST: f32 = 900.;
const SIZE_MIN: f32 = 52.;
const DATE_MIN: f32 = 84.;
const COL_MOST: f32 = 420.;
/// The computer's card at the sidebar's head, and a place's row.
const SWITCH_H: f32 = 34.;
const PLACE_H: f32 = 26.;
/// A group's head in the sidebar: Pinned's, set by its pin button under
/// the padding, and Recent's, made as tall.
const RECENT_HEAD_H: f32 = 33.;
const RECENT_MOST: usize = 6;
/// The list of folders the folder showing is in, under its button.
const CRUMBS_W: f32 = 260.;
/// The room between a row's plate and its edge, at its top and foot.
const ROW_BREATH: f32 = 1.5;
/// How many of the longest names `name_fit` shapes.
const FIT_SHAPED: usize = 64;
/// How long typed letters add up to one name to go to.
const TYPED_FOR: Duration = Duration::from_millis(900);
/// How long what was done is said.
const SAID_FOR: Duration = Duration::from_secs(4);
/// A home's own folders, named in the person's language as the system's
/// file manager names them.
const OWN_FOLDERS: [&str; 9] = [phrase("Desktop"), phrase("Documents"), phrase("Downloads"), phrase("Movies"), phrase("Music"), phrase("Pictures"), phrase("Public"), phrase("Applications"), phrase("Library")];

/// What the panel is asked for.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum For {
    /// The container: a folder there already, or one made with New Folder.
    Container,
    /// The Obsidian container copied from, and the folder copied to.
    Obsidian,
    Convert,
    /// The person's own picture.
    Picture,
    /// Files for the note, at its caret.
    Insert,
    /// Files for the message in Emaki's panel.
    Attach,
    /// A note's export, named and placed.
    Export,
}

impl For {
    /// A folder is asked for: the one chosen, else the one showing.
    fn folder(self) -> bool {
        matches!(self, For::Container | For::Obsidian | For::Convert)
    }

    /// Something new is named, in the folder chosen, else the one showing.
    fn names(self) -> bool {
        matches!(self, For::Export)
    }

    /// The window's title.
    fn title(self) -> &'static str {
        match self {
            For::Container => phrase("Choose Container…"),
            For::Obsidian | For::Convert => phrase("From Obsidian"),
            For::Picture => phrase("Avatar"),
            For::Insert => phrase("Insert"),
            For::Attach => phrase("Attach"),
            For::Export => phrase("Export"),
        }
    }

    /// The button that does what the panel is for.
    fn action(self) -> (&'static str, &'static str) {
        match self {
            For::Container | For::Obsidian | For::Convert => ("icons/folder-open.svg", phrase("Choose")),
            For::Picture => ("icons/image.svg", phrase("Choose")),
            For::Insert => ("icons/plus.svg", phrase("Insert")),
            For::Attach => ("icons/plus.svg", phrase("Attach")),
            For::Export => ("icons/file-export.svg", phrase("Export")),
        }
    }

    /// Whether a file of this name can be chosen; a folder always can, and
    /// is gone into where a file is asked for.
    fn takes_file(self, name: &str) -> bool {
        match self {
            For::Insert | For::Attach => true,
            For::Picture => vault::is_picture(Path::new(name)),
            _ => false,
        }
    }
}

/// What is asked: what for, the folder it opens in the first time, what
/// is chosen there, and the name it offers.
pub(crate) struct Ask {
    pub what: For,
    pub at: Option<PathBuf>,
    pub choose: Option<PathBuf>,
    pub name: Option<String>,
}

impl Ask {
    pub fn new(what: For) -> Self {
        Ask { what, at: None, choose: None, name: None }
    }

    /// Open on this folder's own row, in the folder it is in.
    pub fn beside(mut self, dir: Option<PathBuf>) -> Self {
        if let Some((dir, up)) = dir.and_then(|d| parent_of(&text(&d)).map(|up| (d, up))) {
            self.at = Some(up.into());
            self.choose = Some(dir);
        }
        self
    }
}

/// What outlasts a panel: what was done to the files with it, to be taken
/// back, and the folder each asking was last left in.
#[derive(Default)]
struct Kept {
    journal: Option<Journal>,
    last: HashMap<For, String>,
    open: Option<(AnyWindowHandle, WeakEntity<Panel>)>,
}

impl Global for Kept {}

/// The panel opened for `ask`, and what will be chosen in it: nothing when
/// it is let go.
pub(crate) fn ask(ask: Ask, cx: &mut App) -> oneshot::Receiver<Vec<PathBuf>> {
    let (tx, rx) = oneshot::channel();
    cx.defer(move |cx| {
        if let Some((window, panel)) = cx.default_global::<Kept>().open.take() {
            let same = panel.upgrade().is_some_and(|p| p.read(cx).what == ask.what);
            let gone = window.update(cx, |_, window, _| if same { window.activate_window() } else { window.remove_window() }).is_err();
            if same && !gone {
                cx.default_global::<Kept>().open = Some((window, panel));
                return;
            }
        }
        open(ask, tx, cx);
    });
    rx
}

fn hold() -> PathBuf {
    paths::state_dir().join("held-panel")
}

/// What is held and can no longer be reached goes to the system's trash. A
/// probe's copy says what would, and leaves it.
fn flush(held: Vec<PathBuf>) {
    for path in &held {
        if std::env::var_os("ONYX_GO").is_some() {
            eprintln!("trash {}", path.display());
        } else if let Err(e) = vault::trash(path) {
            eprintln!("onyx: {} stays held: {e}", path.display());
        }
    }
    if !held.is_empty() {
        Journal::tidy(&hold());
    }
}

/// What a panel of the launch before left held goes to the trash, and at
/// quit what this one's hold.
pub(crate) fn start(cx: &mut App) {
    flush(Journal::leftovers(&hold()));
    cx.on_app_quit(|cx| {
        if let Some(journal) = cx.default_global::<Kept>().journal.as_mut() {
            flush(journal.close());
        }
        async {}
    })
    .detach();
}

fn journal(cx: &mut App) -> &mut Journal {
    cx.default_global::<Kept>().journal.get_or_insert_with(|| Journal::new(hold()))
}

fn text(path: &Path) -> String {
    path.to_string_lossy().to_string()
}

/// The panel's window, centered on the screen.
fn open(ask: Ask, tx: oneshot::Sender<Vec<PathBuf>>, cx: &mut App) {
    let title: SharedString = t(ask.what.title()).trim_end_matches('…').to_string().into();
    let bounds = Bounds::centered(None, size(PANEL_W, PANEL_H), cx);
    let titlebar = if cfg!(target_os = "macos") {
        TitlebarOptions { title: Some(title), appears_transparent: true, traffic_light_position: Some(point(px(17.), px(19.))) }
    } else {
        TitlebarOptions { title: Some(title), appears_transparent: false, traffic_light_position: None }
    };
    let mut made = None;
    let opened = cx.open_window(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(titlebar),
            window_min_size: Some(PANEL_MIN),
            is_minimizable: false,
            app_id: Some("Onyx".into()),
            app_owns_titlebar_drag: true,
            ..Default::default()
        },
        |window, cx| {
            let panel = cx.new(|cx| Panel::new(ask, tx, window, cx));
            made = Some(panel.downgrade());
            cx.new(|cx| gpui_component::Root::new(panel, window, cx))
        },
    );
    match opened {
        Ok(handle) => {
            cx.activate(true);
            cx.default_global::<Kept>().open = made.map(|p| (handle.into(), p));
            let _ = handle.update(cx, |_, window, _| {
                crate::sys::close_only(window);
                if std::env::var_os("ONYX_GO").is_some() {
                    crate::sys::keep_on_top(window);
                }
                window.activate_window();
            });
        }
        Err(e) => eprintln!("onyx: could not open the file panel: {e}"),
    }
}

/// The panel's window, while one is open.
pub(crate) fn window(cx: &App) -> Option<AnyWindowHandle> {
    let (window, panel) = cx.try_global::<Kept>()?.open.as_ref()?;
    panel.upgrade().map(|_| *window)
}

/// For a probe, steps into `window`, in its points: `go=<folder>` and
/// `type=<words>` (the name's) in the panel; `key=<keystroke>`,
/// `press=<x>,<y>[,<clicks>]`, `rpress=<x>,<y>`, `point=<x>,<y>`,
/// `drag=<x>,<y>,<to x>,<to y>` and `size=<w>,<h>` as the keyboard and the
/// pointer reach it.
pub(crate) fn probe(step: &str, window: Option<AnyWindowHandle>, cx: &mut App) {
    let Some(window) = window else { return eprintln!("panel: no window for {step}") };
    let (what, rest) = step.split_once('=').unwrap_or((step, ""));
    let panel = cx.try_global::<Kept>().and_then(|k| k.open.as_ref()?.1.upgrade());
    let n: Vec<f32> = rest.split(',').filter_map(|v| v.parse().ok()).collect();
    let _ = window.update(cx, |_, window, cx| {
        let modifiers = Modifiers::default();
        let os = cx.platform_info().os;
        let mut event = |e: PlatformInput, window: &mut Window| drop(window.dispatch_event(e, cx));
        match (what, &n[..]) {
            ("key", _) => {
                if let Ok(keystroke) = Keystroke::parse_with_os(rest, os) {
                    event(PlatformInput::KeyDown(KeyDownEvent { keystroke, is_held: false, prefer_character_input: false }), window);
                }
            }
            ("go", _) => {
                if let Some(p) = panel {
                    p.update(cx, |p, cx| p.go(rest.to_string(), true, cx));
                }
            }
            ("type", _) => {
                if let Some(name) = panel.and_then(|p| p.read(cx).name.clone()) {
                    name.update(cx, |s, cx| s.set_value(rest.to_string(), window, cx));
                }
            }
            ("size", [w, h]) => window.resize(size(px(*w), px(*h))),
            ("press" | "rpress" | "point", [x, y, clicks @ ..]) => {
                let position = point(px(*x), px(*y));
                event(PlatformInput::MouseMove(MouseMoveEvent { position, pressed_button: None, modifiers }), window);
                if what == "point" {
                    return;
                }
                let button = if what == "rpress" { MouseButton::Right } else { MouseButton::Left };
                for click_count in 1..=clicks.first().map_or(1, |c| *c as usize) {
                    event(PlatformInput::MouseDown(MouseDownEvent { button, position, modifiers, click_count, first_mouse: false }), window);
                    event(PlatformInput::MouseUp(MouseUpEvent { button, position, modifiers, click_count }), window);
                }
            }
            ("drag", [x, y, tx, ty]) => {
                let (from, to, button) = (point(px(*x), px(*y)), point(px(*tx), px(*ty)), MouseButton::Left);
                event(PlatformInput::MouseMove(MouseMoveEvent { position: from, pressed_button: None, modifiers }), window);
                event(PlatformInput::MouseDown(MouseDownEvent { button, position: from, modifiers, click_count: 1, first_mouse: false }), window);
                for i in 1..=10 {
                    event(PlatformInput::MouseMove(MouseMoveEvent { position: from + (to - from) * (i as f32 / 10.), pressed_button: Some(button), modifiers }), window);
                }
                event(PlatformInput::MouseUp(MouseUpEvent { button, position: to, modifiers, click_count: 1 }), window);
            }
            _ => eprintln!("panel: {step}?"),
        }
    });
}

/// A folder being read, read, or not readable.
#[derive(Default)]
enum Read {
    #[default]
    Asking,
    Ready(Rc<Listing>),
    Failed(String),
}

/// A row of the list: the thing, where it is and how deep.
#[derive(Clone)]
struct Row {
    path: String,
    entry: Entry,
    depth: usize,
}

/// The list's columns as the person left them: Name's width when dragged
/// (none fits it to the names), Size's and Date Modified's.
#[derive(Clone, Copy, PartialEq)]
struct Cols {
    name: Option<f32>,
    size: f32,
    date: f32,
}

impl Default for Cols {
    fn default() -> Self {
        Cols { name: None, size: SIZE_W, date: DATE_W }
    }
}

/// A pinned folder dragged to another place among them.
#[derive(Clone)]
struct DragPlace(String);

/// Rows dragged from the list: onto a folder, into it (⌥ copies), onto
/// Pinned, the folders there.
#[derive(Clone)]
struct DragItems(Vec<String>);

/// What follows the pointer while a place or rows are dragged.
struct Ghost(SharedString);

impl Render for Ghost {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        div().h(px(30.)).max_w(px(240.)).px(px(10.)).flex().items_center().rounded(px(8.)).bg(theme.muted).border_1().border_color(theme.border).text_size(px(12.5)).text_color(theme.foreground).truncate().opacity(0.9).child(self.0.clone())
    }
}

/// A choice of the panel's menu.
#[derive(Clone)]
enum Do {
    Go(String),
    Take(Vec<String>),
    Pin(Vec<String>),
    Unpin(Vec<String>),
    CopyPath(Vec<String>),
    Reveal(String),
    NewFolder,
    Rename(String),
    Duplicate(Vec<String>),
    Trash(Vec<String>),
}

/// A line of it: its icon, its words, what it does, and whether it is in
/// the danger's ink. None is the line between two groups.
type Line = Option<(&'static str, SharedString, Do, bool)>;

pub(crate) struct Panel {
    what: For,
    /// Told what is chosen, once.
    tx: Option<oneshot::Sender<Vec<PathBuf>>>,
    path: String,
    back: Vec<String>,
    ahead: Vec<String>,
    read: Read,
    serial: u64,
    /// The folders opened in place by their arrows, and what they hold.
    open: HashSet<String>,
    kids: HashMap<String, Read>,
    /// A folder opening or shutting in place: which way, since when.
    folds: HashMap<String, (bool, Instant)>,
    fold_serial: u64,
    /// What is chosen, by path, and the row a ⇧ press reaches from.
    chosen: Vec<String>,
    anchor: Option<String>,
    /// Chosen once the folder is read again (one just made, or the one
    /// come up from).
    choose_after: Option<String>,
    /// The home, and the folders in it, for what is pinned to begin with.
    home: Option<(String, Vec<String>)>,
    search: Entity<InputState>,
    /// The folder the search was cleared for.
    searched_in: String,
    /// The name of what is made, where one is (`For::names`), and the path
    /// the person was told is taken, which the button then replaces.
    name: Option<Entity<InputState>>,
    taken: Option<PathBuf>,
    /// The extension of what is exported.
    ext: Option<String>,
    /// A new folder being named, and why it was not made.
    naming: Option<Entity<InputState>>,
    naming_failed: Option<String>,
    focus: FocusHandle,
    scroll: ScrollHandle,
    typed: (String, Option<Instant>),
    /// The list of the folders the one showing is in.
    crumbs: bool,
    /// What is hidden is left out (⌘⇧.).
    hide: bool,
    /// The columns as dragged; the one held (which, where the press was,
    /// its width then); Name's width fitting the names showing, and what
    /// it was counted for; Name's width at this draw.
    cols: Cols,
    col_drag: Option<(usize, f32, f32)>,
    name_fit: Option<((u64, u64, bool, String, usize), f32)>,
    name_now: f32,
    /// A row took this press, so the list's own lets the chosen be.
    row_pressed: bool,
    /// iCloud Drive, where this computer has it.
    cloud: Option<String>,
    /// Pinned as the person made it, none while it is as it began; those
    /// coming, going (path, where it stood) and moving to another place
    /// (by how many rows).
    places: Option<Vec<String>>,
    places_coming: HashMap<String, Instant>,
    places_gone: Vec<(String, usize, Instant)>,
    places_slide: HashMap<String, (f32, Instant)>,
    recent: Vec<String>,
    /// The menu a right press opens: where, and the rows it is for.
    menu: Option<(Point<Pixels>, Vec<String>)>,
    /// A row's name being written, in a field where it stands.
    renaming: Option<(String, Entity<InputState>)>,
    /// What was just done, or why it was not, at the foot for a moment.
    note: Option<(SharedString, bool, Instant)>,
    /// The folders read again after a change, and the rows that came
    /// (growing in) and went (folder, place among its rows, the row,
    /// shrinking away where it stood).
    reload_serial: u64,
    rows_coming: HashMap<String, Instant>,
    rows_gone: Vec<(String, usize, Row, Instant)>,
    motion: Motion,
}

/// A folder in another, as the computer writes it. One that is whole as it
/// is, an app's in iCloud Drive (`read_folder`), is itself.
fn join(path: &str, name: &str) -> String {
    if cloud::is_app(name) {
        name.to_string()
    } else if path.ends_with('/') || path.ends_with('\\') {
        format!("{path}{name}")
    } else {
        format!("{path}{}{name}", std::path::MAIN_SEPARATOR)
    }
}

/// The folder a folder is in. What an app has in iCloud Drive is in iCloud
/// Drive, which is in nothing, as the Finder has them.
fn parent_of(path: &str) -> Option<String> {
    if cloud::is_drive(path) {
        return None;
    }
    if cloud::is_app(path) {
        return cloud::drive();
    }
    browse::parent(path)
}

/// A folder read, iCloud Drive with what the apps have in it beside the
/// person's own: each an entry named by its whole path, in its name's
/// place among the folders.
fn read_folder(path: &str) -> Result<Listing, String> {
    let mut l = browse::list(path)?;
    if cloud::is_drive(&l.path) {
        let modified = |at: &str| std::fs::metadata(at).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok()).map(|d| d.as_secs() as i64);
        l.entries.extend(cloud::apps().into_iter().map(|at| Entry { modified: modified(&at), name: at, dir: true, size: None }));
        l.entries.sort_by_cached_key(|e| (!e.dir, browse::natural_key(&step_name(&e.name))));
    }
    Ok(l)
}

/// What the list shows: hidden things too, unless they are asked to go.
fn shown(e: &Entry, hide: bool) -> bool {
    !browse::left_out(&e.name) && !(hide && e.name.starts_with('.'))
}

/// A folder whose name starts with a dot: a tool's or the system's
/// (`.cargo`, `.config`), where nobody keeps notes, so it is pale as a file
/// is where a folder is asked for, and cannot be chosen.
fn dot_folder(what: For, e: &Entry) -> bool {
    what.folder() && e.dir && e.name.starts_with('.')
}

/// A folder's list: folders first, those whose names start with a dot after
/// the others, then files.
fn in_order(mut l: Listing) -> Listing {
    l.entries.sort_by_key(|e| (!e.dir, e.dir && e.name.starts_with('.')));
    l
}

/// These less what is an app's own folder in iCloud Drive, which is not
/// the person's to move, copy or throw away: all the app keeps is in it.
fn not_an_apps(paths: Vec<String>) -> Vec<String> {
    paths.into_iter().filter(|p| !cloud::is_app(p)).collect()
}

/// The last step of a path, the path itself at the top; iCloud Drive by
/// its name, and an app's folder in it by the app's.
fn step_name(path: &str) -> String {
    if cloud::is_drive(path) {
        return t("iCloud Drive").to_string();
    }
    if let Some(app) = cloud::app_title(path) {
        return app;
    }
    Path::new(path).file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| path.to_string())
}

fn name_of(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()
}

/// What a folder is called in the window: one of a home's own folders in
/// the person's language, any other by its name.
fn folder_title(path: &str, home: Option<&str>) -> String {
    let name = step_name(path);
    if home.is_some_and(|h| parent_of(path).as_deref() == Some(h)) {
        if let Some(own) = OWN_FOLDERS.iter().find(|k| **k == name) {
            return t(own).to_string();
        }
    }
    name
}

/// A place's icon: the home's, a home's own folders', a folder's.
fn place_icon(path: &str, home: Option<&str>) -> &'static str {
    if home == Some(path) {
        return "icons/house.svg";
    }
    if cloud::is_drive(path) {
        return "icons/cloud.svg";
    }
    match (home.is_some_and(|h| parent_of(path).as_deref() == Some(h)), step_name(path).as_str()) {
        (true, "Desktop") => "icons/device-desktop.svg",
        (true, "Documents") => "icons/file-text.svg",
        (true, "Downloads") => "icons/download.svg",
        _ => "icons/folder.svg",
    }
}

/// When a thing was last changed: the time today, the day on another.
fn when(secs: i64) -> String {
    let at = SystemTime::UNIX_EPOCH + Duration::from_secs(secs.max(0) as u64);
    let local: chrono::DateTime<chrono::Local> = at.into();
    if local.date_naive() == chrono::Local::now().date_naive() { local.format("%H:%M").to_string() } else { crate::i18n::date(at) }
}

fn human_size(bytes: u64) -> String {
    match bytes {
        0..=999 => format!("{bytes} B"),
        1_000..=999_999 => format!("{} KB", (bytes as f64 / 1e3).round()),
        1_000_000..=999_999_999 => format!("{:.1} MB", bytes as f64 / 1e6),
        _ => format!("{:.1} GB", bytes as f64 / 1e9),
    }
}

/// What lights a row: its first child, a little in from its top and foot,
/// so two lit rows stand apart. Where two chosen rows join into one block,
/// `joined` takes the room and the rounding away at that side.
fn row_plate(radius: f32, joined: (bool, bool)) -> Div {
    div()
        .absolute()
        .left_0()
        .right_0()
        .top(px(if joined.0 { 0. } else { ROW_BREATH }))
        .bottom(px(if joined.1 { 0. } else { ROW_BREATH }))
        .rounded(px(radius))
        .when(joined.0, |d| d.rounded_t(px(0.)))
        .when(joined.1, |d| d.rounded_b(px(0.)))
}

/// The panel's top and its sidebar's empty room drag the window.
pub(crate) fn drag_region(el: Div) -> Div {
    el.on_mouse_down(MouseButton::Left, |ev, window, _| {
        if ev.click_count == 2 {
            window.titlebar_double_click();
        }
    })
    .on_mouse_move(|ev, window, cx| {
        if ev.pressed_button == Some(MouseButton::Left) && !cx.has_active_drag() {
            window.start_window_move();
        }
    })
}

/// How far a motion that began at `at` has come, eased: for one with a
/// clock of its own, drawn with no id (`docs/design.md`, A motion keeps no
/// id).
fn ran(at: Instant) -> f32 {
    ease_out_quint()((at.elapsed().as_secs_f32() / FOLD_ANIM.as_secs_f32()).min(1.))
}

fn moving(at: &Instant) -> bool {
    at.elapsed() < FOLD_ANIM
}

impl Panel {
    fn new(ask: Ask, tx: oneshot::Sender<Vec<PathBuf>>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        let search = cx.new(|cx| InputState::new(window, cx).placeholder(t("Search")));
        cx.subscribe_in(&search, window, |this, _, ev: &InputEvent, window, cx| match ev {
            InputEvent::Change => {
                this.chosen.clear();
                cx.notify();
            }
            // ↩ in the search goes into the first folder it leaves.
            InputEvent::PressEnter { .. } => {
                if let Some(first) = this.rows(cx).into_iter().find(|r| r.entry.dir) {
                    this.go(first.path, true, cx);
                    window.focus(&this.focus.clone(), cx);
                }
            }
            _ => {}
        })
        .detach();
        let ext = ask.name.as_deref().filter(|_| ask.what == For::Export).and_then(|n| Path::new(n).extension()).map(|e| e.to_string_lossy().to_string());
        let name = ask.what.names().then(|| {
            let given = ask.name.clone().unwrap_or_default();
            let stem = if ask.what == For::Export { given.rfind('.').filter(|i| *i > 0).unwrap_or(given.len()) } else { given.len() };
            let input = cx.new(|cx| {
                let mut s = InputState::new(window, cx);
                s.set_value(given, window, cx);
                s
            });
            input.update(cx, |s, cx| {
                s.focus(window, cx);
                s.set_selected_range(0..stem, cx);
            });
            cx.subscribe_in(&input, window, |this, _, ev: &InputEvent, window, cx| match ev {
                InputEvent::Change => {
                    this.taken = None;
                    cx.notify();
                }
                // Never over a file that is there: that is the button's, which
                // says Replace, since a key held is the key pressed again.
                InputEvent::PressEnter { .. } if this.taken.is_none() => this.choose(window, cx),
                _ => {}
            })
            .detach();
            input
        });
        let ui = UiState::load();
        let cols = ui.panel_cols.map(|(name, size, date)| Cols { name: name.map(|n| n.clamp(NAME_MIN, NAME_MOST)), size: size.clamp(SIZE_MIN, COL_MOST), date: date.clamp(DATE_MIN, COL_MOST) }).unwrap_or_default();
        let mut recent: Vec<String> = Vec::new();
        for dir in ui.panel_recent.iter().chain(&ui.recent_vaults).filter(|d| d.is_dir()).map(|d| text(d)) {
            if recent.len() < RECENT_MOST && !recent.contains(&dir) {
                recent.push(dir);
            }
        }
        let home = text(&paths::home());
        let names = OWN_FOLDERS.iter().filter(|n| Path::new(&home).join(n).is_dir()).map(|n| n.to_string()).collect();
        let last = cx.default_global::<Kept>().last.get(&ask.what).cloned().filter(|d| Path::new(d).is_dir());
        // What is asked for by its own row is gone to, wherever the panel
        // was left; a name's place is where the last one went.
        let start = if ask.choose.is_some() { ask.at.map(|p| text(&p)).or(last) } else { last.or(ask.at.map(|p| text(&p))) }.unwrap_or_default();
        let mut panel = Panel {
            what: ask.what,
            tx: Some(tx),
            path: String::new(),
            back: Vec::new(),
            ahead: Vec::new(),
            read: Read::Asking,
            serial: 0,
            open: HashSet::new(),
            kids: HashMap::new(),
            folds: HashMap::new(),
            fold_serial: 0,
            chosen: Vec::new(),
            anchor: None,
            choose_after: ask.choose.map(|p| text(&p)),
            home: Some((home, names)),
            search,
            searched_in: String::new(),
            name,
            taken: None,
            ext,
            naming: None,
            naming_failed: None,
            focus,
            scroll: ScrollHandle::new(),
            typed: (String::new(), None),
            crumbs: false,
            hide: false,
            cols,
            col_drag: None,
            name_fit: None,
            name_now: NAME_W,
            row_pressed: false,
            cloud: cloud::drive(),
            places: ui.panel_pinned.map(|l| l.iter().map(|p| text(p)).collect()),
            places_coming: HashMap::new(),
            places_gone: Vec::new(),
            places_slide: HashMap::new(),
            recent,
            menu: None,
            renaming: None,
            note: None,
            reload_serial: 0,
            rows_coming: HashMap::new(),
            rows_gone: Vec::new(),
            motion: Motion::default(),
        };
        panel.go(start, false, cx);
        panel
    }

    /// Go to a folder (the home for an empty path), read off the window's
    /// thread. `record` keeps where it was for Back.
    fn go(&mut self, path: String, record: bool, cx: &mut Context<Self>) {
        if record && matches!(self.read, Read::Ready(_)) {
            self.back.push(self.path.clone());
            self.ahead.clear();
        }
        self.path = path.clone();
        self.chosen.clear();
        self.anchor = None;
        self.open.clear();
        self.kids.clear();
        self.folds.clear();
        self.naming = None;
        self.naming_failed = None;
        self.taken = None;
        self.crumbs = false;
        self.read = Read::Asking;
        self.serial += 1;
        let serial = self.serial;
        let task = cx.background_spawn(async move { read_folder(&path) });
        cx.spawn(async move |this, cx| {
            let got = task.await;
            let _ = this.update(cx, |this, cx| {
                if this.serial != serial {
                    return;
                }
                match got {
                    Ok(listing) => {
                        this.path = listing.path.clone();
                        cx.default_global::<Kept>().last.insert(this.what, listing.path.clone());
                        let after = this.choose_after.take().filter(|c| listing.entries.iter().any(|e| join(&listing.path, &e.name) == *c));
                        this.read = Read::Ready(Rc::new(in_order(listing)));
                        this.scroll.set_offset(point(px(0.), px(0.)));
                        if let Some(path) = after {
                            this.chosen = vec![path.clone()];
                            this.anchor = Some(path.clone());
                            this.reveal(&path, cx);
                        }
                    }
                    Err(e) => this.read = Read::Failed(e),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Every row the list shows, in order: the folder's, and under a folder
    /// opened in place what it holds. With a search, the folder's own that
    /// match it, none opened.
    fn rows(&self, cx: &App) -> Vec<Row> {
        let Read::Ready(listing) = &self.read else { return Vec::new() };
        let q = self.search.read(cx).value().trim().to_lowercase();
        let mut out = Vec::new();
        if !q.is_empty() {
            out.extend(listing.entries.iter().filter(|e| shown(e, self.hide) && step_name(&e.name).to_lowercase().contains(&q)).map(|e| Row { path: join(&listing.path, &e.name), entry: e.clone(), depth: 0 }));
            return out;
        }
        self.rows_into(&listing.path, &listing.entries, 0, &mut out);
        out
    }

    fn rows_into(&self, dir: &str, entries: &[Entry], depth: usize, out: &mut Vec<Row>) {
        for e in entries.iter().filter(|e| shown(e, self.hide)) {
            let path = join(dir, &e.name);
            out.push(Row { path: path.clone(), entry: e.clone(), depth });
            if e.dir && self.open.contains(&path) {
                if let Some(Read::Ready(l)) = self.kids.get(&path) {
                    self.rows_into(&path, &l.entries, depth + 1, out);
                }
            }
        }
    }

    /// How many rows a folder shows: its own, and those of the folders in
    /// it opened in place.
    fn count_rows(&self, dir: &str, entries: &[Entry]) -> usize {
        let mut n = 0;
        for e in entries.iter().filter(|e| shown(e, self.hide)) {
            n += 1;
            let path = join(dir, &e.name);
            if e.dir && self.open.contains(&path) {
                if let Some(Read::Ready(l)) = self.kids.get(&path) {
                    n += self.count_rows(&path, &l.entries);
                }
            }
        }
        n
    }

    /// Whether a row can be chosen: a folder, but for a dot folder where a
    /// folder is asked for, and a file when it is what is asked for.
    fn takes(&self, row: &Row) -> bool {
        (row.entry.dir && !dot_folder(self.what, &row.entry)) || self.what.takes_file(&row.entry.name)
    }

    /// A folder opened in place by its arrow, or shut, in motion: what it
    /// holds is read first where it was not.
    fn twist(&mut self, path: &str, cx: &mut Context<Self>) {
        if self.open.remove(path) {
            // What is chosen inside goes with it.
            let at = Path::new(path);
            self.chosen.retain(|c| c == path || !Path::new(c).starts_with(at));
            self.fold(path, false, cx);
            return;
        }
        self.open.insert(path.to_string());
        if matches!(self.kids.get(path), Some(Read::Ready(_))) {
            self.fold(path, true, cx);
            return;
        }
        self.kids.insert(path.to_string(), Read::Asking);
        let (serial, at) = (self.serial, path.to_string());
        let task = cx.background_spawn({
            let at = at.clone();
            async move { read_folder(&at) }
        });
        cx.spawn(async move |this, cx| {
            let got = task.await;
            let _ = this.update(cx, |this, cx| {
                if this.serial != serial {
                    return;
                }
                match got {
                    Ok(l) => {
                        this.kids.insert(at.clone(), Read::Ready(Rc::new(in_order(l))));
                        if this.open.contains(&at) {
                            this.fold(&at, true, cx);
                        }
                    }
                    Err(e) => {
                        this.kids.insert(at.clone(), Read::Failed(e));
                        this.open.remove(&at);
                    }
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// Drawn once more when a motion begun now is over, and `over` run.
    fn after_motion(&self, over: fn(&mut Self), cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(FOLD_ANIM + Duration::from_millis(20)).await;
            let _ = this.update(cx, |this, cx| {
                over(this);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn fold(&mut self, path: &str, opening: bool, cx: &mut Context<Self>) {
        self.fold_serial += 1;
        self.folds.insert(path.to_string(), (opening, Instant::now()));
        self.after_motion(|p| p.folds.retain(|_, (_, at)| moving(at)), cx);
    }

    fn up(&mut self, cx: &mut Context<Self>) {
        if let Some(up) = parent_of(&self.path) {
            self.choose_after = Some(self.path.clone());
            self.go(up, true, cx);
        }
    }

    fn step(&mut self, forward: bool, cx: &mut Context<Self>) {
        let Some(to) = (if forward { self.ahead.pop() } else { self.back.pop() }) else { return };
        let here = self.path.clone();
        if forward { self.back.push(here) } else { self.ahead.push(here) }
        self.go(to, false, cx);
    }

    /// Scroll the list so a row is in sight.
    fn reveal(&mut self, path: &str, cx: &App) {
        let Some(ix) = self.rows(cx).iter().position(|r| r.path == path) else { return };
        let room = f32::from(self.scroll.bounds().size.height);
        let room = if room > 0. { room } else { f32::from(PANEL_H) - BAR_H - HEAD_H - FOOT_H };
        let top = ix as f32 * ROW_H;
        let at = -f32::from(self.scroll.offset().y);
        let to = if top < at { top } else if top + ROW_H > at + room { top + 2. * ROW_H - room } else { return };
        self.scroll.set_offset(point(px(0.), px(-to.max(0.))));
    }

    /// A press on a row: it alone is chosen, or with ⌘ added or taken away,
    /// or with ⇧ every row from the last pressed. Two presses go into a
    /// folder, and take a file. Where something is named, a file there
    /// gives it its name.
    fn press(&mut self, path: &str, keys: Modifiers, clicks: usize, window: &mut Window, cx: &mut Context<Self>) {
        let rows = self.rows(cx);
        let Some(row) = rows.iter().find(|r| r.path == path).cloned() else { return };
        if !self.takes(&row) {
            // A dot folder cannot be chosen, but two presses still go in.
            if clicks >= 2 && row.entry.dir {
                self.go(row.path, true, cx);
            } else if let Some(name) = self.name.clone().filter(|_| !row.entry.dir) {
                let given = row.entry.name.clone();
                name.update(cx, |s, cx| s.set_value(given, window, cx));
                self.chosen.clear();
                self.taken = None;
                cx.notify();
            }
            return;
        }
        if clicks >= 2 {
            if row.entry.dir {
                self.go(row.path, true, cx);
            } else {
                self.chosen = vec![row.path];
                self.choose(window, cx);
            }
            return;
        }
        self.taken = None;
        // A press on a row among several chosen lets them be, so they can
        // be dragged together; its release, with no drag, chooses it alone.
        if !keys.secondary(cx) && !keys.shift && self.chosen.len() > 1 && self.chosen.contains(&row.path) {
            self.anchor = Some(row.path);
            return;
        }
        if keys.secondary(cx) {
            if let Some(ix) = self.chosen.iter().position(|c| *c == row.path) {
                self.chosen.remove(ix);
            } else {
                self.chosen.push(row.path.clone());
            }
            self.anchor = Some(row.path);
        } else if keys.shift && self.anchor.is_some() {
            let from = self.anchor.as_ref().and_then(|a| rows.iter().position(|r| r.path == *a)).unwrap_or(0);
            let to = rows.iter().position(|r| r.path == row.path).unwrap_or(0);
            let (a, b) = (from.min(to), from.max(to));
            self.chosen = rows[a..=b].iter().filter(|r| self.takes(r)).map(|r| r.path.clone()).collect();
        } else {
            self.chosen = vec![row.path.clone()];
            self.anchor = Some(row.path);
        }
        cx.notify();
    }

    /// The name given to what is made, when it can be one.
    fn given(&self, cx: &App) -> Option<String> {
        let name = self.name.as_ref()?.read(cx).value().trim().to_string();
        (!name.is_empty() && !name.starts_with('.') && !name.contains('/') && !(cfg!(windows) && name.contains('\\'))).then_some(name)
    }

    /// Whether the action would take something now: the folder asked for
    /// (the one chosen, else the one showing); a name, for what is made;
    /// the files chosen, or the one folder chosen, to go into.
    fn can_choose(&self, cx: &App) -> bool {
        if !matches!(self.read, Read::Ready(_)) || self.what.names() && self.given(cx).is_none() {
            return false;
        }
        // Nothing chosen: no rows to look through, as at most draws.
        if self.chosen.is_empty() {
            return self.what.folder() || self.what.names();
        }
        let rows = self.rows(cx);
        let chosen: Vec<&Row> = rows.iter().filter(|r| self.chosen.contains(&r.path)).collect();
        match self.what {
            For::Insert | For::Attach => chosen.iter().any(|r| !r.entry.dir) || chosen.len() == 1,
            _ => chosen.len() <= 1,
        }
    }

    /// Do what the panel is for, and close it.
    fn choose(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_choose(cx) {
            return;
        }
        // A folder still being named is the one meant: made, then taken.
        if let Some(name) = self.naming.as_ref().filter(|_| self.what.folder()).map(|n| n.read(cx).value().trim().to_string()) {
            return self.make(name, true, window, cx);
        }
        let chosen: Vec<Row> = self.rows(cx).into_iter().filter(|r| self.chosen.contains(&r.path)).collect();
        let dir = chosen.first().filter(|r| r.entry.dir).map(|r| r.path.clone()).unwrap_or_else(|| self.path.clone());
        if self.what.folder() {
            let up = if chosen.is_empty() { None } else { parent_of(&dir) };
            return self.answer(vec![dir.clone().into()], up.unwrap_or(dir), window, cx);
        }
        if let Some(name) = self.given(cx) {
            // The file as it will be named, its extension the format's,
            // which is what may be there already.
            let named = |ext: &String| Path::new(&name).extension().is_some_and(|e| e.eq_ignore_ascii_case(ext));
            let name = match &self.ext {
                Some(ext) if !named(ext) => format!("{name}.{ext}"),
                _ => name,
            };
            let to = PathBuf::from(&dir).join(name);
            if to.exists() && self.taken.as_ref() != Some(&to) {
                self.say(tf("{name} is already there", &[("name", &name_of(&to))]), true, cx);
                // A folder is never written over.
                if !to.is_dir() && self.what == For::Export {
                    self.taken = Some(to);
                }
                return;
            }
            return self.answer(vec![to], dir, window, cx);
        }
        let files: Vec<PathBuf> = chosen.iter().filter(|r| !r.entry.dir).map(|r| PathBuf::from(&r.path)).collect();
        if files.is_empty() {
            return self.go(dir, true, cx);
        }
        let from = files[0].parent().map(text).unwrap_or_default();
        self.answer(files, from, window, cx);
    }

    /// Told what is chosen, and gone: the folder it was in is one of those
    /// used last, and where the next asking for the same opens.
    fn answer(&mut self, paths: Vec<PathBuf>, dir: String, window: &mut Window, cx: &mut Context<Self>) {
        cx.default_global::<Kept>().last.insert(self.what, dir.clone());
        let used = PathBuf::from(if self.what.folder() { text(&paths[0]) } else { dir });
        let mut ui = UiState::load();
        ui.panel_recent.retain(|p| *p != used);
        ui.panel_recent.insert(0, used);
        ui.panel_recent.truncate(RECENT_MOST);
        ui.save_later();
        if let Some(tx) = self.tx.take() {
            let _ = tx.send(paths);
        }
        window.remove_window();
    }

    /// New Folder: a row at the head of the list to name it in. One made
    /// for the container is offered Onyx's name, while that is free.
    fn new_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Read::Ready(listing) = &self.read else { return };
        let ours = self.what == For::Container && !listing.entries.iter().any(|e| e.name.eq_ignore_ascii_case(vault::CONTAINER));
        let offered = if ours { "Onyx" } else { t("Untitled Folder") };
        let input = cx.new(|cx| {
            let mut s = InputState::new(window, cx);
            s.set_value(offered, window, cx);
            s
        });
        cx.subscribe_in(&input, window, |this, input, ev: &InputEvent, window, cx| {
            if let InputEvent::PressEnter { .. } = ev {
                let name = input.read(cx).value().trim().to_string();
                this.make(name, false, window, cx);
            }
        })
        .detach();
        input.update(cx, |s, cx| {
            s.focus(window, cx);
            s.select_all(window, cx);
        });
        self.naming = Some(input);
        self.naming_failed = None;
        self.scroll.set_offset(point(px(0.), px(0.)));
        cx.notify();
    }

    /// The folder named is made where the panel is, and chosen there; with
    /// `take` it is what the panel answers.
    fn make(&mut self, name: String, take: bool, window: &mut Window, cx: &mut Context<Self>) {
        if name.is_empty() {
            return;
        }
        let (path, serial) = (self.path.clone(), self.serial);
        let task = cx.background_spawn({
            let path = path.clone();
            async move { browse::make_folder(&path, &name) }
        });
        window.focus(&self.focus, cx);
        cx.spawn_in(window, async move |this, cx| {
            let got = task.await;
            let _ = this.update_in(cx, |this, window, cx| {
                if this.serial != serial {
                    return;
                }
                match got {
                    Ok(made) if take => this.answer(vec![made.into()], path, window, cx),
                    Ok(made) => {
                        this.choose_after = Some(made);
                        this.go(path, false, cx);
                    }
                    Err(e) => {
                        this.naming_failed = Some(e);
                        cx.notify();
                    }
                }
            });
        })
        .detach();
    }

    // -- what the panel does to the disk ---------------------------------------

    /// What was done, or why not, at the panel's foot for a moment.
    fn say(&mut self, words: impl Into<SharedString>, error: bool, cx: &mut Context<Self>) {
        self.note = Some((words.into(), error, Instant::now()));
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SAID_FOR).await;
            let _ = this.update(cx, |this, cx| {
                if this.note.as_ref().is_some_and(|(_, _, at)| at.elapsed() >= SAID_FOR) {
                    this.note = None;
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    /// A thing done is written down, to be taken back by ⌘Z here, and the
    /// main window told of what moved, so a note open there goes with it.
    fn done(&mut self, kind: Kind, moves: Vec<(PathBuf, PathBuf)>, cx: &mut Context<Self>) {
        if moves.is_empty() {
            return;
        }
        Self::told(&moves, cx);
        let out = journal(cx).record(Op { kind, moves });
        flush(out);
    }

    fn told(moves: &[(PathBuf, PathBuf)], cx: &mut Context<Self>) {
        let held = hold();
        let moves: Vec<(PathBuf, PathBuf)> = moves.iter().filter(|(a, b)| !a.starts_with(&held) && !b.starts_with(&held)).cloned().collect();
        if let Some(main) = cx.try_global::<crate::MainShell>().and_then(|m| m.0.upgrade()).filter(|_| !moves.is_empty()) {
            main.update(cx, |s, cx| s.moved_elsewhere(&moves, cx));
        }
    }

    /// The folder showing and those opened in place read again, what is
    /// chosen kept, each row that came growing in and each that went
    /// shrinking away where it stood.
    fn reload(&mut self, cx: &mut Context<Self>) {
        let before = self.rows(cx);
        self.reload_serial += 1;
        let (serial, again) = (self.serial, self.reload_serial);
        let dirs: Vec<String> = std::iter::once(self.path.clone()).chain(self.open.iter().cloned()).collect();
        let task = cx.background_spawn(async move { dirs.into_iter().map(|d| (read_folder(&d), d)).collect::<Vec<_>>() });
        cx.spawn(async move |this, cx| {
            let got = task.await;
            let _ = this.update(cx, |this, cx| {
                if this.serial != serial || this.reload_serial != again {
                    return;
                }
                for (read, dir) in got {
                    match read {
                        Ok(l) if dir == this.path => this.read = Read::Ready(Rc::new(in_order(l))),
                        Ok(l) => {
                            this.kids.insert(dir, Read::Ready(Rc::new(in_order(l))));
                        }
                        Err(_) if dir != this.path => {
                            this.kids.remove(&dir);
                            this.open.remove(&dir);
                        }
                        Err(e) => this.read = Read::Failed(e),
                    }
                }
                let after = this.rows(cx);
                let now = Instant::now();
                for r in after.iter().filter(|r| !before.iter().any(|b| b.path == r.path)) {
                    this.rows_coming.insert(r.path.clone(), now);
                }
                for (ix, r) in before.iter().enumerate().filter(|(_, r)| !after.iter().any(|a| a.path == r.path)) {
                    let dir = parent_of(&r.path).unwrap_or_default();
                    // Its place among its own folder's rows.
                    let at = before[..ix].iter().filter(|b| b.depth == r.depth && parent_of(&b.path).as_deref() == Some(dir.as_str())).count();
                    this.rows_gone.push((dir, at, r.clone(), now));
                }
                this.chosen.retain(|c| after.iter().any(|a| a.path == *c));
                this.after_motion(
                    |p| {
                        p.rows_coming.retain(|_, at| moving(at));
                        p.rows_gone.retain(|(_, _, _, at)| moving(at));
                    },
                    cx,
                );
            });
        })
        .detach();
    }

    /// ⌘⌫: the rows are held, so ⌘Z brings them back exactly, and reach the
    /// system's trash once it no longer can. One that cannot be held goes
    /// to the trash at once.
    fn trash(&mut self, paths: Vec<String>, cx: &mut Context<Self>) {
        let paths = not_an_apps(paths);
        if paths.is_empty() {
            return;
        }
        let tops = browse::tops_of(&paths.iter().map(PathBuf::from).collect::<Vec<_>>());
        let (mut moves, mut straight, mut failed) = (Vec::new(), 0, None);
        for path in &tops {
            let slot = journal(cx).slot(path);
            match fsops::move_path(path, &slot) {
                Ok(()) => moves.push((path.clone(), slot)),
                Err(_) if std::env::var_os("ONYX_GO").is_some() => eprintln!("trash {}", path.display()),
                Err(_) => match vault::trash(path) {
                    Ok(()) => straight += 1,
                    Err(e) => failed = Some(e),
                },
            }
        }
        let held = moves.len();
        self.done(Kind::Removed, moves, cx);
        let what = match tops.as_slice() {
            [one] => name_of(one),
            many => count(many.len(), "{n} item", "{n} items"),
        };
        let key = if cfg!(target_os = "macos") { "⌘Z" } else { "Ctrl+Z" };
        match failed {
            Some(e) => self.say(tf("It was not moved to the trash: {why}", &[("why", &e)]), true, cx),
            None if held == 0 && straight > 0 => self.say(tf("{name} is in the Trash.", &[("name", &what)]), false, cx),
            None => self.say(tf("{what} removed. {key} puts it back", &[("what", &what), ("key", &key)]), false, cx),
        }
        self.chosen.clear();
        self.reload(cx);
    }

    /// Rows let go on a folder: moved into it, or with ⌥ copied there.
    fn move_to(&mut self, paths: Vec<String>, dir: String, copy: bool, cx: &mut Context<Self>) {
        let to_dir = PathBuf::from(&dir);
        let paths = not_an_apps(paths);
        if !to_dir.is_dir() || paths.is_empty() {
            return;
        }
        let (mut moves, mut made, mut refused) = (Vec::new(), Vec::new(), None);
        for from in browse::tops_of(&paths.iter().map(PathBuf::from).collect::<Vec<_>>()) {
            if to_dir.starts_with(&from) {
                refused = Some(tf("{name} cannot be moved into itself", &[("name", &name_of(&from))]));
            } else if copy {
                match browse::copy_into(&from, &to_dir) {
                    Ok(to) => made.push(to),
                    Err(why) => refused = Some(tf("{name} was not copied: {why}", &[("name", &name_of(&from)), ("why", &why)])),
                }
            } else if from.parent() != Some(to_dir.as_path()) {
                let to = to_dir.join(from.file_name().unwrap_or_default());
                match fsops::move_path(&from, &to) {
                    Ok(()) => moves.push((from, to)),
                    Err(why) => refused = Some(why),
                }
            }
        }
        let landed: Vec<PathBuf> = moves.iter().map(|(_, to)| to.clone()).chain(made.iter().cloned()).collect();
        self.done(Kind::Moved, moves, cx);
        self.copied(&made, cx);
        match (refused, landed.as_slice()) {
            (Some(why), _) => self.say(why, true, cx),
            (None, []) => {}
            (None, [one]) if copy => self.say(tf("copied as {name}", &[("name", &name_of(one))]), false, cx),
            (None, [one]) => self.say(tf("{name} moved", &[("name", &name_of(one))]), false, cx),
            (None, many) => self.say(count(many.len(), "{n} item moved", "{n} items moved"), false, cx),
        }
        self.chosen = landed.iter().map(|p| text(p)).collect();
        self.reload(cx);
    }

    /// Copies made, so ⌘Z takes them away again: each has a place held for
    /// it to go back to.
    fn copied(&mut self, made: &[PathBuf], cx: &mut Context<Self>) {
        let back = made.iter().map(|to| (journal(cx).slot(to), to.clone())).collect();
        self.done(Kind::Moved, back, cx);
    }

    /// Files dropped from the system's file manager: copied into the folder
    /// they are let go on.
    fn copy_in(&mut self, files: &[PathBuf], dir: String, cx: &mut Context<Self>) {
        self.copies(files.iter().map(|f| (f.clone(), PathBuf::from(&dir))).collect(), cx);
    }

    /// ⌘D: a copy of each beside it, under a free name.
    fn duplicate(&mut self, paths: Vec<String>, cx: &mut Context<Self>) {
        let tops = browse::tops_of(&not_an_apps(paths).iter().map(PathBuf::from).collect::<Vec<_>>());
        self.copies(tops.into_iter().filter_map(|p| p.parent().map(Path::to_path_buf).map(|dir| (p, dir))).collect(), cx);
    }

    fn copies(&mut self, what: Vec<(PathBuf, PathBuf)>, cx: &mut Context<Self>) {
        let mut made = Vec::new();
        for (from, dir) in what {
            match browse::copy_into(&from, &dir) {
                Ok(to) => made.push(to),
                Err(why) => {
                    self.say(tf("{name} was not copied: {why}", &[("name", &name_of(&from)), ("why", &why)]), true, cx);
                    break;
                }
            }
        }
        if let [one] = made.as_slice() {
            self.say(tf("copied as {name}", &[("name", &name_of(one))]), false, cx);
        }
        if !made.is_empty() {
            self.chosen = made.iter().map(|p| text(p)).collect();
            self.copied(&made, cx);
        }
        self.reload(cx);
    }

    /// Rename: the row's name in a field where it stands, all but its
    /// extension chosen; ↩ keeps it, Escape lets it be.
    fn rename(&mut self, path: String, window: &mut Window, cx: &mut Context<Self>) {
        if cloud::is_app(&path) {
            return;
        }
        let name = step_name(&path);
        let input = cx.new(|cx| {
            let mut s = InputState::new(window, cx);
            s.set_value(name.clone(), window, cx);
            s
        });
        let at = path.clone();
        cx.subscribe_in(&input, window, move |this, input, ev: &InputEvent, window, cx| {
            if let InputEvent::PressEnter { .. } = ev {
                let name = input.read(cx).value().trim().to_string();
                this.renamed(&at, name, window, cx);
            }
        })
        .detach();
        let stem = if Path::new(&path).is_dir() { name.len() } else { name.rfind('.').filter(|i| *i > 0).unwrap_or(name.len()) };
        input.update(cx, |s, cx| {
            s.focus(window, cx);
            s.set_selected_range(0..stem, cx);
        });
        self.chosen = vec![path.clone()];
        self.renaming = Some((path, input));
        cx.notify();
    }

    fn renamed(&mut self, from: &str, name: String, window: &mut Window, cx: &mut Context<Self>) {
        self.renaming = None;
        window.focus(&self.focus, cx);
        let from = PathBuf::from(from);
        if name.is_empty() || name.contains('/') || (cfg!(windows) && name.contains('\\')) || name == name_of(&from) {
            return cx.notify();
        }
        let to = from.with_file_name(&name);
        match fsops::move_path(&from, &to) {
            Ok(()) => {
                self.done(Kind::Renamed, vec![(from, to.clone())], cx);
                self.chosen = vec![text(&to)];
            }
            Err(why) => self.say(why, true, cx),
        }
        self.reload(cx);
    }

    /// ⌘Z and ⌘⇧Z: the last thing the panel did taken back or done again,
    /// and what came back chosen where it shows.
    fn undo(&mut self, again: bool, cx: &mut Context<Self>) {
        let Some(op) = journal(cx).take(again) else {
            return self.say(if again { t("nothing to do again").to_string() } else { t("nothing to take back").to_string() }, false, cx);
        };
        let moves = op.run_as(again);
        match fsops::run(&moves) {
            Ok(()) => {
                let held = hold();
                self.chosen = moves.iter().filter(|(_, to)| !to.starts_with(&held)).map(|(_, to)| text(to)).collect();
                journal(cx).took(op, again);
                Self::told(&moves, cx);
            }
            Err(why) => {
                let held = journal(cx).gave_up(&op);
                flush(held);
                self.say(if again { tf("not done again: {why}", &[("why", &why)]) } else { tf("not taken back: {why}", &[("why", &why)]) }, true, cx);
            }
        }
        self.reload(cx);
    }

    // -- the menu and the keys ---------------------------------------------------

    /// What a menu's choice does.
    fn act(&mut self, what: Do, window: &mut Window, cx: &mut Context<Self>) {
        self.menu = None;
        match what {
            Do::Go(path) => self.go(path, true, cx),
            Do::Take(paths) => {
                self.chosen = paths;
                self.choose(window, cx);
            }
            Do::Pin(paths) => {
                for path in paths {
                    self.place_put(path, None, cx);
                }
            }
            Do::Unpin(paths) => {
                let list = self.pinned().into_iter().filter(|x| !paths.contains(x)).collect();
                self.places_set(list, cx);
            }
            Do::CopyPath(paths) => crate::widgets::to_clipboard(paths.join("\n"), cx),
            Do::Reveal(path) => crate::sys::reveal(Path::new(&path)),
            Do::NewFolder => self.new_folder(window, cx),
            Do::Rename(path) => self.rename(path, window, cx),
            Do::Duplicate(paths) => self.duplicate(paths, cx),
            Do::Trash(paths) => self.trash(paths, cx),
        }
        cx.notify();
    }

    /// The menu's choices for what a right press was on: rows (the chosen,
    /// with the one pressed among them), or the folder showing. Grouped as
    /// the window's menus are: what opens or takes it, what copies it or
    /// shows it elsewhere, what changes it, and the Trash last.
    fn menu_items(&self, targets: &[String], cx: &App) -> Vec<Line> {
        let rows = self.rows(cx);
        let picked: Vec<&Row> = rows.iter().filter(|r| targets.contains(&r.path)).collect();
        let dirs: Vec<String> = picked.iter().filter(|r| r.entry.dir).map(|r| r.path.clone()).collect();
        let (icon, word) = self.what.action();
        let line = |icon: &'static str, words: &str, what: Do| -> Line { Some((icon, words.to_string().into(), what, false)) };
        let mut out: Vec<Line> = Vec::new();
        if picked.is_empty() {
            let here = self.path.clone();
            if self.what.folder() {
                out.extend([line(icon, t(word), Do::Take(Vec::new())), None]);
            }
            out.push(if self.pinned().contains(&here) { line("icons/pinned-off.svg", t("Unpin"), Do::Unpin(vec![here.clone()])) } else { line("icons/pin.svg", t("Pin"), Do::Pin(vec![here.clone()])) });
            out.push(line("icons/link.svg", t("Copy Path"), Do::CopyPath(vec![here.clone()])));
            out.push(line("icons/app-window.svg", t(crate::sys::REVEAL_LABEL), Do::Reveal(here)));
            out.extend([None, line("icons/folder-plus.svg", t("New Folder"), Do::NewFolder)]);
            return out;
        }
        if let [one] = picked.as_slice() {
            if one.entry.dir {
                out.push(line("icons/folder-open.svg", t("Open"), Do::Go(one.path.clone())));
            }
        }
        let takes = match self.what {
            For::Insert | For::Attach => picked.iter().any(|r| !r.entry.dir),
            For::Picture => picked.len() == 1 && !picked[0].entry.dir,
            what => what.folder() && picked.len() == 1 && picked[0].entry.dir,
        };
        if takes {
            out.push(line(icon, t(word), Do::Take(targets.to_vec())));
        }
        let places = self.pinned();
        // Pin while any chosen folder is not pinned; Unpin once all are.
        let new_places: Vec<String> = dirs.iter().filter(|d| !places.contains(d)).cloned().collect();
        if !new_places.is_empty() {
            out.push(line("icons/pin.svg", t("Pin"), Do::Pin(new_places)));
        } else if !dirs.is_empty() {
            out.push(line("icons/pinned-off.svg", t("Unpin"), Do::Unpin(dirs)));
        }
        out.extend([None, line("icons/link.svg", t("Copy Path"), Do::CopyPath(targets.to_vec()))]);
        if let [one] = picked.as_slice() {
            out.push(line("icons/app-window.svg", t(crate::sys::REVEAL_LABEL), Do::Reveal(one.path.clone())));
        }
        if targets.iter().any(|p| cloud::is_app(p)) {
            return out;
        }
        out.push(None);
        if let [one] = picked.as_slice() {
            out.push(line("icons/pencil-simple.svg", t("Rename"), Do::Rename(one.path.clone())));
        }
        out.push(line("icons/copy-plus.svg", t("Duplicate"), Do::Duplicate(targets.to_vec())));
        out.extend([None, Some(("icons/trash.svg", t("Move to Trash").to_string().into(), Do::Trash(targets.to_vec()), true))]);
        out
    }

    /// The keys of the list, as a Mac's list has them: ↑ and ↓ choose among
    /// the rows (⇧ adds to them), → opens a folder in place and ← shuts it,
    /// ⌘↓ goes into the folder chosen and ⌘↑ up, ⌘[ and ⌘] back and
    /// forward, ↩ does what the panel is for, ⌘A chooses every row, ⌘⌫,
    /// ⌘D, ⌘Z and ⌘⇧Z change the files, ⌘⇧N makes a folder, ⌘⇧. hides what
    /// is hidden, and letters typed go to the row their name starts with. A
    /// field with the keyboard keeps its keys.
    fn key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let k = &e.keystroke;
        let (cmd, shift) = (k.modifiers.secondary(cx), k.modifiers.shift);
        if (self.crumbs || self.menu.is_some()) && k.key == "escape" {
            self.crumbs = false;
            self.menu = None;
            cx.stop_propagation();
            cx.notify();
            return;
        }
        let has = |i: &Entity<InputState>, cx: &App| i.read(cx).focus_handle(cx).is_focused(window);
        let named = self.name.as_ref().is_some_and(|i| has(i, cx));
        if named || [Some(&self.search), self.naming.as_ref(), self.renaming.as_ref().map(|(_, i)| i)].into_iter().flatten().any(|i| has(i, cx)) {
            if k.key == "escape" {
                if named {
                    window.remove_window();
                } else if self.naming.take().is_some() || self.renaming.take().is_some() {
                    self.naming_failed = None;
                } else {
                    self.search.clone().update(cx, |s, cx| s.set_value("", window, cx));
                }
                window.focus(&self.focus, cx);
                cx.stop_propagation();
                cx.notify();
            }
            return;
        }
        let rows: Vec<Row> = self.rows(cx).into_iter().filter(|r| self.takes(r)).collect();
        let last = self.anchor.clone().filter(|a| self.chosen.contains(a)).or_else(|| self.chosen.last().cloned());
        let at = last.as_ref().and_then(|c| rows.iter().position(|r| r.path == *c));
        let one = |p: &mut Self, r: &Row| {
            p.chosen = vec![r.path.clone()];
            p.anchor = Some(r.path.clone());
        };
        let mut done = true;
        match k.key.as_str() {
            "down" if cmd => {
                if let Some(r) = at.map(|i| rows[i].clone()).filter(|r| r.entry.dir) {
                    self.go(r.path, true, cx);
                }
            }
            "up" if cmd => self.up(cx),
            "down" | "up" if !rows.is_empty() => {
                let next = match (at, k.key == "down") {
                    (None, true) => 0,
                    (None, false) => rows.len() - 1,
                    (Some(i), true) => (i + 1).min(rows.len() - 1),
                    (Some(i), false) => i.saturating_sub(1),
                };
                let r = rows[next].clone();
                if shift && at.is_some() {
                    if !self.chosen.contains(&r.path) {
                        self.chosen.push(r.path.clone());
                    }
                    self.anchor = Some(r.path.clone());
                } else {
                    one(self, &r);
                }
                self.reveal(&r.path, cx);
            }
            "right" | "left" => {
                if let Some(r) = at.map(|i| rows[i].clone()) {
                    let open = self.open.contains(&r.path);
                    if r.entry.dir && (open != (k.key == "right")) {
                        self.twist(&r.path, cx);
                    } else if k.key == "left" && r.depth > 0 {
                        // To the folder it is in.
                        if let Some(up) = parent_of(&r.path).and_then(|u| rows.iter().find(|x| x.path == u).cloned()) {
                            one(self, &up);
                            self.reveal(&up.path, cx);
                        }
                    }
                }
            }
            "[" if cmd => self.step(false, cx),
            "]" if cmd => self.step(true, cx),
            "a" if cmd => self.chosen = rows.iter().map(|r| r.path.clone()).collect(),
            "backspace" | "delete" if cmd => self.trash(self.chosen.clone(), cx),
            "z" if cmd => self.undo(shift, cx),
            "d" if cmd => self.duplicate(self.chosen.clone(), cx),
            "enter" if self.taken.is_none() => self.choose(window, cx),
            "escape" if !self.chosen.is_empty() => self.chosen.clear(),
            "escape" => window.remove_window(),
            "n" if cmd && shift => self.new_folder(window, cx),
            "." if cmd && shift => self.hide = !self.hide,
            _ => match k.key_char.as_deref().filter(|c| !cmd && !k.modifiers.control && !c.trim().is_empty()) {
                Some(c) => {
                    if self.typed.1.is_none_or(|at| at.elapsed() > TYPED_FOR) {
                        self.typed.0.clear();
                    }
                    self.typed.0.push_str(&c.to_lowercase());
                    self.typed.1 = Some(Instant::now());
                    let typed = self.typed.0.clone();
                    if let Some(r) = rows.iter().find(|r| step_name(&r.entry.name).to_lowercase().starts_with(&typed)).cloned() {
                        one(self, &r);
                        self.reveal(&r.path, cx);
                    }
                }
                None => done = false,
            },
        }
        if done {
            cx.stop_propagation();
            cx.notify();
        }
    }

    // -- the columns ---------------------------------------------------------------

    /// How wide Name's column must be for the longest name showing, counted
    /// again only when what shows changes.
    fn fitted(&mut self, window: &Window, cx: &App) -> f32 {
        let q = self.search.read(cx).value().to_string();
        let n = match &self.read {
            Read::Ready(l) if q.trim().is_empty() => self.count_rows(&l.path, &l.entries),
            Read::Ready(l) => l.entries.len(),
            _ => 0,
        };
        let key = (self.serial, self.fold_serial, self.hide, q, n);
        if let Some((_, w)) = self.name_fit.as_ref().filter(|(k, _)| *k == key) {
            return *w;
        }
        let font = font(cx.theme().font_family.clone());
        let home = self.home.as_ref().map(|(h, _)| h.clone());
        let mut most = 0f32;
        // The widest name is among the longest: those are shaped, not all
        // of a folder of thousands.
        let mut rows = self.rows(cx);
        if rows.len() > FIT_SHAPED {
            rows.sort_by_cached_key(|r| std::cmp::Reverse(r.depth * 4 + step_name(&r.path).chars().count()));
            rows.truncate(FIT_SHAPED);
        }
        for r in &rows {
            let words = folder_title(&r.path, home.as_deref());
            let run = TextRun { len: words.len(), font: font.clone(), color: gpui::black(), background_color: None, underline: None, strikethrough: None };
            let w = f32::from(window.text_system().shape_line(words.into(), px(13.), &[run], None).width());
            most = most.max(STEP * r.depth as f32 + TWIST_W + ICON_W + ICON_GAP + w + 10.);
        }
        self.name_fit = Some((key, most));
        most
    }

    fn keep_cols(&self) {
        let mut ui = UiState::load();
        ui.panel_cols = (self.cols != Cols::default()).then_some((self.cols.name, self.cols.size, self.cols.date));
        ui.save_later();
    }

    /// A column's edge held and moved: the column as wide as the pointer
    /// makes it, between its least and its most.
    fn col_move(&mut self, e: &MouseMoveEvent, cx: &mut Context<Self>) {
        let Some((ix, x0, w0)) = self.col_drag else { return };
        if e.pressed_button != Some(MouseButton::Left) {
            return self.col_let_go(cx);
        }
        let w = w0 + f32::from(e.position.x) - x0;
        match ix {
            0 => self.cols.name = Some(w.clamp(NAME_MIN, NAME_MOST)),
            1 => self.cols.size = w.clamp(SIZE_MIN, COL_MOST),
            _ => self.cols.date = w.clamp(DATE_MIN, COL_MOST),
        }
        cx.notify();
    }

    fn col_let_go(&mut self, cx: &mut Context<Self>) {
        if self.col_drag.take().is_some() {
            self.keep_cols();
            cx.notify();
        }
    }

    /// A column back as it was: Name fitting the names, the others at their
    /// default.
    fn col_reset(&mut self, ix: usize, cx: &mut Context<Self>) {
        match ix {
            0 => self.cols.name = None,
            1 => self.cols.size = SIZE_W,
            _ => self.cols.date = DATE_W,
        }
        self.col_drag = None;
        self.keep_cols();
        cx.notify();
    }

    // -- what is pinned --------------------------------------------------------------

    /// The folders pinned: as the person made them, else the home, the
    /// Documents in it, and on a Mac iCloud Drive, which is nowhere a
    /// person would look for it on the disk.
    fn pinned(&self) -> Vec<String> {
        self.places.clone().unwrap_or_else(|| self.pinned_own())
    }

    fn pinned_own(&self) -> Vec<String> {
        let Some((home, names)) = &self.home else { return Vec::new() };
        let documents = names.iter().any(|n| n == "Documents").then(|| join(home, "Documents"));
        std::iter::once(home.clone()).chain(documents).chain(self.cloud.clone()).collect()
    }

    /// Pinned as it is to be, kept, each change in motion: one that comes
    /// grows in, one that goes shrinks away where it stood, and one moved
    /// slides from where it was.
    fn places_set(&mut self, list: Vec<String>, cx: &mut Context<Self>) {
        let old = self.pinned();
        if old == list {
            return;
        }
        // Back as it began, it is no longer the person's.
        self.places = (list != self.pinned_own()).then(|| list.clone());
        let now = Instant::now();
        for path in list.iter().filter(|x| !old.contains(x)) {
            self.places_coming.insert(path.clone(), now);
        }
        for (ix, path) in old.iter().enumerate().filter(|(_, x)| !list.contains(x)) {
            self.places_gone.push((path.clone(), ix, now));
        }
        if old.len() == list.len() && old.iter().all(|o| list.contains(o)) {
            for (to, path) in list.iter().enumerate() {
                if let Some(from) = old.iter().position(|o| o == path).filter(|from| *from != to) {
                    self.places_slide.insert(path.clone(), (from as f32 - to as f32, now));
                }
            }
        }
        let mut ui = UiState::load();
        ui.panel_pinned = self.places.as_ref().map(|l| l.iter().map(PathBuf::from).collect());
        ui.save_later();
        self.after_motion(
            |p| {
                p.places_coming.retain(|_, at| moving(at));
                p.places_gone.retain(|(_, _, at)| moving(at));
                p.places_slide.retain(|_, (_, at)| moving(at));
            },
            cx,
        );
    }

    /// A folder pinned before `before` (at the end with none), or one
    /// pinned moved there.
    fn place_put(&mut self, path: String, before: Option<String>, cx: &mut Context<Self>) {
        let mut list = self.pinned();
        list.retain(|x| *x != path);
        let at = before.and_then(|b| list.iter().position(|x| *x == b)).unwrap_or(list.len());
        list.insert(at, path);
        self.places_set(list, cx);
    }

    /// Which of these rows are folders.
    fn folders_of(&self, paths: &[String], cx: &App) -> Vec<String> {
        self.rows(cx).into_iter().filter(|r| r.entry.dir && paths.contains(&r.path)).map(|r| r.path).collect()
    }

    // -- how it is drawn -----------------------------------------------------------------

    /// The sidebar: the computer, then what is pinned, then the folders
    /// used last.
    fn render_side(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let dark = theme.mode.is_dark();
        let here = self.path.clone();
        let home = self.home.as_ref().map(|(h, _)| h.clone());
        let pinned = self.pinned();
        // Recent leaves out what is pinned: a folder is shown once. One
        // just pinned shrinks away here as it grows in there, and one just
        // let go grows back in.
        let mut recent: Vec<(String, Option<f32>)> = Vec::new();
        for path in self.recent.iter() {
            if pinned.contains(path) {
                if let Some(at) = self.places_coming.get(path).filter(|at| moving(at)) {
                    recent.push((path.clone(), Some(1. - ran(*at))));
                }
            } else {
                let back = self.places_gone.iter().find(|(x, _, at)| x == path && moving(at)).map(|(_, _, at)| ran(*at));
                recent.push((path.clone(), back));
            }
        }
        let card = if dark { theme.background.opacity(0.55) } else { theme.background };
        let computer = h_flex()
            .h(px(SWITCH_H))
            .px(px(8.))
            .gap(px(8.))
            .items_center()
            .rounded(px(9.))
            .border_1()
            .border_color(theme.border)
            .bg(card)
            .text_size(px(13.))
            .child(div().w(px(16.)).flex().flex_shrink_0().justify_center().child(Icon::default().path("icons/device-desktop.svg").with_size(px(15.)).text_color(theme.primary)))
            .child(div().flex_1().min_w_0().truncate().font_weight(FontWeight::MEDIUM).child(t("This computer")));
        let any = recent.iter().any(|(_, m)| m.is_none());
        let head_moving = self.motion.amount("recent-head", any, cx);
        let mut side = v_flex().pb(px(12.)).child(computer).child(self.render_pinned(&here, home.as_deref(), cx));
        if any || head_moving.is_some() {
            let k = head_moving.unwrap_or(1.);
            let head = h_flex().h(px(RECENT_HEAD_H)).px(px(8.)).pt(px(14.)).pb(px(3.)).items_center().text_size(px(11.)).font_weight(FontWeight::SEMIBOLD).text_color(theme.muted_foreground).child(t("Recent"));
            side = side.child(div().overflow_hidden().flex_shrink_0().h(px(RECENT_HEAD_H * k)).opacity(k).child(head).children(head_moving.map(|_| next_frame())));
        }
        for (path, motion) in recent {
            let on = motion.is_none() && path == here;
            let group = SharedString::from(format!("panel-recent-g-{path}"));
            let pin = self.render_pin(SharedString::from(format!("panel-recent-pin-{path}")), path.clone(), false, group.clone(), cx);
            let to = path.clone();
            let row = self.place_row(format!("panel-recent-{path}").into(), "icons/folder.svg", folder_title(&path, home.as_deref()), on, group, &theme).cursor_pointer().child(pin).on_click(cx.listener(move |this, _, _, cx| this.go(to.clone(), true, cx)));
            let k = motion.unwrap_or(1.);
            side = side.child(div().overflow_hidden().flex_shrink_0().h(px(PLACE_H * k)).opacity(k).child(row).children(motion.map(|_| next_frame())));
        }
        let top = if cfg!(target_os = "macos") { BAR_H - 8. } else { 8. };
        drag_region(v_flex().w(SIDE_W).h_full().flex_shrink_0().pt(px(top)).bg(if dark { theme.sidebar } else { theme.muted.opacity(0.5) }).border_r_1().border_color(theme.border))
            // A folder let go anywhere under the computer is pinned last;
            // on a pinned one, before it.
            .child(
                div()
                    .id("panel-side")
                    .flex_1()
                    .min_h_0()
                    .px(px(10.))
                    .overflow_y_scroll()
                    .on_drop(cx.listener(|this, d: &DragPlace, _, cx| this.place_put(d.0.clone(), None, cx)))
                    .on_drop(cx.listener(|this, d: &DragItems, _, cx| {
                        for dir in this.folders_of(&d.0, cx) {
                            this.place_put(dir, None, cx);
                        }
                    }))
                    .child(side),
            )
            .into_any_element()
    }

    fn place_row(&self, id: SharedString, icon: &'static str, name: String, on: bool, group: SharedString, theme: &gpui_component::Theme) -> Stateful<Div> {
        let accent = theme.sidebar_accent;
        h_flex()
            .id(id)
            .h(px(PLACE_H))
            .px(px(8.))
            .gap(px(8.))
            .items_center()
            .relative()
            .group(group.clone())
            .child(row_plate(6., (false, false)).map(|d| if on { d.bg(accent) } else { d.group_hover(group, move |s| s.bg(accent.opacity(0.5))) }))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(div().w(px(16.)).flex().flex_shrink_0().justify_center().child(Icon::default().path(icon).with_size(px(15.)).text_color(theme.primary)))
            .child(div().flex_1().min_w_0().truncate().text_size(px(13.)).text_color(if on { theme.foreground } else { theme.sidebar_foreground }).child(name))
    }

    /// Pinned: each a row that goes there. A folder dragged from the list
    /// onto them is pinned where it is let go; one dragged onto another
    /// moves there; the pin at the head pins the folder showing.
    fn render_pinned(&self, here: &str, home: Option<&str>, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let accent = theme.primary;
        let list = self.pinned();
        let can_add = matches!(self.read, Read::Ready(_)) && !here.is_empty() && !list.iter().any(|x| x == here);
        let head = h_flex()
            .id("panel-pinned-head")
            .px(px(8.))
            .pt(px(14.))
            .pb(px(3.))
            .items_center()
            .group("panel-pinned-head")
            .child(div().flex_1().h(px(16.)).text_size(px(11.)).font_weight(FontWeight::SEMIBOLD).text_color(theme.muted_foreground).child(t("Pinned")))
            .when(can_add, |d| {
                let path = here.to_string();
                d.child(
                    div()
                        .id("panel-pin-here")
                        .size(px(16.))
                        .rounded(px(4.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor_pointer()
                        .text_color(theme.muted_foreground)
                        .opacity(0.)
                        .group_hover("panel-pinned-head", |s| s.opacity(1.))
                        .hover(|s| s.bg(theme.sidebar_accent).text_color(theme.foreground))
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .managed_tooltip(|window, cx| tip(t("Pin"), window, cx))
                        .on_click(cx.listener(move |this, _, _, cx| this.place_put(path.clone(), None, cx)))
                        .child(Icon::default().path("icons/pin.svg").with_size(px(12.))),
                )
            });
        // The rows, with those going drawn where they stood.
        let mut rows: Vec<(String, Option<f32>)> = list.iter().map(|x| (x.clone(), None)).collect();
        for (path, ix, at) in self.places_gone.iter().filter(|(p, _, at)| moving(at) && !list.contains(p)) {
            rows.insert((*ix).min(rows.len()), (path.clone(), Some(1. - ran(*at))));
        }
        let mut block = v_flex().child(head);
        for (path, going) in rows {
            let name = folder_title(&path, home);
            let on = going.is_none() && path == here;
            let group = SharedString::from(format!("panel-place-{path}"));
            let mut row = self.place_row(SharedString::from(format!("panel-place-row-{path}")), place_icon(&path, home), name.clone(), on, group.clone(), &theme);
            if going.is_none() {
                let (go, onto, onto_items) = (path.clone(), path.clone(), path.clone());
                row = row
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| this.go(go.clone(), true, cx)))
                    .on_drag(DragPlace(path.clone()), move |_, _, _, cx| cx.new(|_| Ghost(name.clone().into())))
                    .drag_over::<DragPlace>(move |s, _, _, _| s.border_t_2().border_color(accent))
                    .drag_over::<DragItems>(move |s, _, _, _| s.border_t_2().border_color(accent))
                    .on_drop(cx.listener(move |this, d: &DragPlace, _, cx| {
                        cx.stop_propagation();
                        if d.0 != onto {
                            this.place_put(d.0.clone(), Some(onto.clone()), cx);
                        }
                    }))
                    .on_drop(cx.listener(move |this, d: &DragItems, _, cx| {
                        cx.stop_propagation();
                        for dir in this.folders_of(&d.0, cx) {
                            this.place_put(dir, Some(onto_items.clone()), cx);
                        }
                    }))
                    .child(self.render_pin(SharedString::from(format!("panel-place-pin-{path}")), path.clone(), true, group, cx));
            }
            let coming = self.places_coming.get(&path).filter(|at| going.is_none() && moving(at)).map(|at| ran(*at));
            let slide = self.places_slide.get(&path).filter(|(_, at)| going.is_none() && moving(at)).map(|(rows, at)| rows * PLACE_H * (1. - ran(*at)));
            let k = going.or(coming);
            block = block.child(div().overflow_hidden().flex_shrink_0().when_some(k, |d, k| d.h(px(PLACE_H * k)).opacity(k)).when_some(slide, |d, y| d.relative().top(px(y))).child(row).children((k.is_some() || slide.is_some()).then(next_frame)));
        }
        let tint = accent.opacity(0.08);
        div().id("panel-pinned").rounded(px(8.)).pb(px(4.)).drag_over::<DragPlace>(move |s, _, _, _| s.bg(tint)).drag_over::<DragItems>(move |s, _, _, _| s.bg(tint)).child(block).into_any_element()
    }

    /// A folder's pin: a pinned one wears it filled at all times, another
    /// shows it under the pointer on its row; a press pins or lets go.
    fn render_pin(&self, id: SharedString, path: String, pinned: bool, group: SharedString, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let lit = if theme.mode.is_dark() { theme.border } else { theme.foreground.opacity(0.14) };
        let ink = theme.foreground;
        div()
            .id(id)
            .size(px(18.))
            .flex_shrink_0()
            .rounded(px(5.))
            .flex()
            .items_center()
            .justify_center()
            .when(!pinned, |d| d.opacity(0.).group_hover(group, |s| s.opacity(1.)))
            .text_color(theme.muted_foreground)
            .hover(move |s| s.bg(lit).text_color(ink))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .managed_tooltip(move |window, cx| tip(if pinned { t("Unpin") } else { t("Pin") }, window, cx))
            .on_click(cx.listener(move |this, _, window, cx| {
                swallow_click(window, cx);
                if pinned {
                    let list = this.pinned().into_iter().filter(|x| *x != path).collect();
                    this.places_set(list, cx);
                } else {
                    this.place_put(path.clone(), None, cx);
                }
            }))
            .child(Icon::default().path(if pinned { "icons/pin-filled.svg" } else { "icons/pin.svg" }).with_size(px(13.)))
            .into_any_element()
    }

    /// The top: back and forward as one control, the folder showing as a
    /// button that lists the folders it is in, and the search.
    fn render_top(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let dark = theme.mode.is_dark();
        let ground = theme.foreground.opacity(if dark { 0.07 } else { 0.055 });
        let lit = theme.foreground.opacity(if dark { 0.12 } else { 0.1 });
        // Each half rounds its own outer corners: the control's clip is
        // square, so a hover fill would show square in its round ends.
        let arrow = |id: &'static str, icon: &'static str, on: bool, left: bool| {
            div()
                .id(id)
                .w(px(30.))
                .h_full()
                .when(left, |d| d.rounded_l(px(7.)))
                .when(!left, |d| d.rounded_r(px(7.)))
                .flex()
                .items_center()
                .justify_center()
                .text_color(theme.foreground)
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .when(!on, |d| d.opacity(0.3))
                .when(on, |d| d.cursor_pointer().hover(move |s| s.bg(lit)))
                .child(Icon::default().path(icon).with_size(px(15.)))
        };
        let nav = h_flex()
            .h(px(28.))
            .flex_shrink_0()
            .rounded(px(7.))
            .overflow_hidden()
            .bg(ground)
            .items_center()
            .child(arrow("panel-back", "icons/chevron-left.svg", !self.back.is_empty(), true).on_click(cx.listener(|this, _, _, cx| this.step(false, cx))))
            .child(div().w(px(1.)).h(px(14.)).bg(theme.foreground.opacity(0.14)))
            .child(arrow("panel-ahead", "icons/chevron-right.svg", !self.ahead.is_empty(), false).on_click(cx.listener(|this, _, _, cx| this.step(true, cx))));
        let home = self.home.as_ref().map(|(h, _)| h.as_str());
        let (key, name) = if self.path.is_empty() { Default::default() } else { (step_name(&self.path), folder_title(&self.path, home)) };
        let folder = div()
            .id("panel-folder")
            .h(px(28.))
            .max_w(px(CRUMBS_W))
            .min_w_0()
            .px(px(10.))
            .gap(px(7.))
            .flex()
            .items_center()
            .rounded(px(7.))
            .cursor_pointer()
            .when(self.crumbs, |d| d.bg(lit))
            .hover(move |s| s.bg(ground))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(|this, _, _, cx| {
                this.crumbs = !this.crumbs && !this.path.is_empty();
                cx.notify();
            }))
            .child(crate::file_icons::picture(&key, true, false, dark, 16.).size(px(16.)).flex_shrink_0())
            .child(div().min_w_0().truncate().font_weight(FontWeight::MEDIUM).child(name))
            .child(Icon::default().path("icons/chevrons-up-down.svg").with_size(px(12.)).flex_shrink_0().text_color(theme.muted_foreground));
        let search = h_flex()
            .id("panel-search")
            .track_focus(&self.search.read(cx).focus_handle(cx))
            .w(px(180.))
            .flex_shrink_0()
            .h(px(28.))
            .px(px(8.))
            .gap(px(5.))
            .items_center()
            .rounded(px(7.))
            .bg(ground)
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(Icon::default().path("icons/search.svg").with_size(px(13.)).text_color(theme.muted_foreground))
            .child(div().flex_1().min_w_0().child(Input::new(&self.search).appearance(false).bordered(false).px_0()));
        drag_region(h_flex().h(px(BAR_H)).flex_shrink_0().px(px(14.)).gap(px(10.)).items_center()).child(nav).child(div().flex_1().min_w_0().flex().justify_center().child(folder)).child(search).into_any_element()
    }

    /// Something over the panel that takes every press while it is open, so
    /// one off it only shuts it, its own button's too.
    fn over(&self, id: &'static str, open: bool, what: impl IntoElement, cx: &mut Context<Self>) -> AnyElement {
        div()
            .id(id)
            .absolute()
            .inset_0()
            .when(open, |d| {
                let shut = |this: &mut Self, _: &MouseDownEvent, _: &mut Window, cx: &mut Context<Self>| {
                    this.crumbs = false;
                    this.menu = None;
                    cx.notify();
                };
                d.occlude().on_mouse_down(MouseButton::Left, cx.listener(shut)).on_mouse_down(MouseButton::Right, cx.listener(shut))
            })
            .child(what)
            .into_any_element()
    }

    /// The folders the one showing is in, from it up to the top, then the
    /// computer, which goes to its home.
    fn render_crumbs(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let theme = cx.theme().clone();
        let amount = self.motion.amount("crumbs", self.crumbs, cx);
        if !self.crumbs && amount.is_none() {
            return None;
        }
        let dark = theme.mode.is_dark();
        let home = self.home.as_ref().map(|(h, _)| h.clone());
        let mut steps: Vec<String> = Vec::new();
        let mut at = Some(self.path.clone()).filter(|s| !s.is_empty());
        while let Some(path) = at {
            at = parent_of(&path);
            steps.push(path);
        }
        let item = |id: SharedString, icon: AnyElement, name: String, on: bool| {
            h_flex()
                .id(id)
                .h(px(26.))
                .px(px(8.))
                .gap(px(7.))
                .items_center()
                .rounded(px(6.))
                .cursor_pointer()
                .hover(|s| s.bg(theme.primary).text_color(theme.primary_foreground))
                .child(div().w(px(12.)).flex().flex_shrink_0().justify_center().when(on, |d| d.child(Icon::default().path("icons/check.svg").with_size(px(12.)))))
                .child(div().w(px(16.)).flex().flex_shrink_0().justify_center().child(icon))
                .child(div().flex_1().min_w_0().truncate().child(name))
        };
        let mut menu = v_flex().w(px(CRUMBS_W)).p(px(5.)).rounded(px(10.)).bg(theme.popover).border_1().border_color(theme.border).shadow(float_shadow(&theme)).on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        for (ix, path) in steps.into_iter().enumerate() {
            let icon = crate::file_icons::picture(&step_name(&path), true, false, dark, 16.).size(px(16.)).into_any_element();
            menu = menu.child(item(format!("panel-crumb-{ix}").into(), icon, folder_title(&path, home.as_deref()), ix == 0).on_click(cx.listener(move |this, _, _, cx| {
                if this.path != path {
                    this.go(path.clone(), true, cx);
                } else {
                    this.crumbs = false;
                    cx.notify();
                }
            })));
        }
        let computer = Icon::default().path("icons/device-desktop.svg").with_size(px(15.)).into_any_element();
        menu = menu.child(div().h(px(1.)).mx(px(6.)).my(px(4.)).bg(theme.border)).child(item("panel-crumb-computer".into(), computer, t("This computer").to_string(), false).on_click(cx.listener(|this, _, _, cx| this.go(String::new(), true, cx))));
        let k = amount.unwrap_or(1.);
        let menu = div().flex().justify_center().pt(px(BAR_H - 6.)).child(menu).opacity(k).mt(px(-4. * (1. - k))).children(amount.map(|_| next_frame()));
        Some(self.over("panel-crumbs", self.crumbs, menu, cx))
    }

    /// The menu a right press opens, where it was pressed and kept in the
    /// window.
    fn render_menu(&self, window: &Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let theme = cx.theme().clone();
        let amount = self.motion.amount("menu", self.menu.is_some(), cx);
        let (at, targets) = self.menu.clone()?;
        let mut menu = v_flex().w(px(220.)).p(px(5.)).rounded(px(10.)).bg(theme.popover).border_1().border_color(theme.border).shadow(float_shadow(&theme)).on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        let (mut rows, mut lines) = (0usize, 0usize);
        for (ix, item) in self.menu_items(&targets, cx).into_iter().enumerate() {
            let Some((icon, word, what, danger)) = item else {
                lines += 1;
                menu = menu.child(div().h(px(1.)).mx(px(6.)).my(px(4.)).bg(if theme.mode.is_dark() { theme.foreground.opacity(0.12) } else { theme.border }));
                continue;
            };
            rows += 1;
            let ink = if danger { theme.danger } else { theme.foreground };
            let (lit, lit_ink) = if danger { (theme.danger, theme.danger_foreground) } else { (theme.primary, theme.primary_foreground) };
            menu = menu.child(
                h_flex()
                    .id(("panel-menu-item", ix))
                    .h(px(28.))
                    .px(px(8.))
                    .gap(px(8.))
                    .items_center()
                    .rounded(px(6.))
                    .cursor_pointer()
                    .text_color(ink)
                    .hover(move |s| s.bg(lit).text_color(lit_ink))
                    .child(Icon::default().path(icon).with_size(px(14.)))
                    .child(div().flex_1().min_w_0().truncate().child(word))
                    .on_click(cx.listener(move |this, _, window, cx| this.act(what.clone(), window, cx))),
            );
        }
        // Kept inside the window, its height known from its rows.
        let tall = 10. + rows as f32 * 28. + lines as f32 * 9.;
        let room = window.viewport_size();
        let x = f32::from(at.x).min(f32::from(room.width) - 228.).max(8.);
        let y = if f32::from(at.y) + tall > f32::from(room.height) - 8. { (f32::from(at.y) - tall).max(8.) } else { f32::from(at.y) };
        let k = amount.unwrap_or(1.);
        let menu = div().absolute().left(px(x)).top(px(y)).child(menu).opacity(k).mt(px(-3. * (1. - k))).children(amount.map(|_| next_frame()));
        Some(self.over("panel-menu", true, menu, cx))
    }

    /// The list: its columns named, then its rows, on alternate grounds
    /// down to its foot, as a Mac's list has them.
    fn render_list(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let dark = theme.mode.is_dark();
        // A column's edge: the line between two names, which a drag moves
        // and a double press puts back.
        let held = self.col_drag.map(|(ix, _, _)| ix);
        let (line, lit) = (theme.border, theme.primary.opacity(0.6));
        let widths = [self.name_now, self.cols.size, self.cols.date];
        let grip = |ix: usize| {
            div()
                .id(("panel-grip", ix))
                .w(px(COL_GAP))
                .h(px(HEAD_H))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .cursor(CursorStyle::ResizeLeftRight)
                .group("panel-grip")
                .child(div().w(px(1.)).h(px(14.)).bg(if held == Some(ix) { lit } else { line }).group_hover("panel-grip", move |s| s.bg(lit)))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        if ev.click_count >= 2 {
                            this.col_reset(ix, cx);
                        } else {
                            this.col_drag = Some((ix, f32::from(ev.position.x), widths[ix]));
                            cx.notify();
                        }
                    }),
                )
        };
        // A column's name: a double press on it puts it back too.
        let cell = |ix: usize, el: Div| {
            el.id(("panel-col", ix)).on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                    if ev.click_count >= 2 {
                        this.col_reset(ix, cx);
                    }
                }),
            )
        };
        let head = h_flex()
            .h(px(HEAD_H))
            .flex_shrink_0()
            .mx(px(LIST_X))
            .px(px(CELL_X))
            .items_center()
            .overflow_hidden()
            .text_size(px(11.5))
            .font_weight(FontWeight::MEDIUM)
            .text_color(theme.muted_foreground)
            .child(cell(0, div().w(px(self.name_now)).flex_shrink_0().min_w_0().pl(px(TWIST_W)).truncate().child(t("Name"))))
            .child(grip(0))
            .child(cell(1, div().w(px(self.cols.size)).flex_shrink_0().flex().justify_end().overflow_hidden().child(t("Size"))))
            .child(grip(1))
            .child(cell(2, div().w(px(self.cols.date)).flex_shrink_0().truncate().child(t("Date Modified"))))
            .child(grip(2))
            .child(div().flex_1());
        let body: AnyElement = match &self.read {
            Read::Asking => div().flex_1().into_any_element(),
            Read::Failed(e) => v_flex()
                .flex_1()
                .items_center()
                .justify_center()
                .gap(px(6.))
                .px(px(40.))
                .child(Icon::default().path("icons/folder-off.svg").with_size(px(26.)).text_color(theme.muted_foreground.opacity(0.7)))
                .child(div().text_size(px(13.)).font_weight(FontWeight::MEDIUM).child(t("The folder could not be read")))
                .child(div().text_size(px(12.)).text_color(theme.muted_foreground).text_center().child(e.clone()))
                .into_any_element(),
            Read::Ready(listing) => {
                let listing = listing.clone();
                let searching = !self.search.read(cx).value().trim().is_empty();
                let flat = self.rows(cx);
                let mut rows = v_flex();
                if let Some(input) = self.naming.clone() {
                    rows = rows.child(self.render_naming(&input, cx));
                }
                rows = if searching { rows.children(flat.iter().map(|r| self.render_row(r, &flat, cx)).collect::<Vec<_>>()) } else { rows.children(self.level(&listing.path, &listing.entries, 0, &flat, cx)) };
                let stripe = theme.foreground.opacity(if dark { 0.03 } else { 0.035 });
                let stripes = canvas(
                    |_, _, _| {},
                    move |bounds, _, window, _| {
                        let mut y = bounds.top() + px(ROW_H);
                        while y < bounds.bottom() {
                            window.paint_quad(fill(Bounds::new(point(bounds.left(), y), size(bounds.size.width, px(ROW_H))), stripe).corner_radii(px(6.)));
                            y += px(ROW_H * 2.);
                        }
                    },
                )
                .absolute()
                .inset_0();
                // A press off the rows lets the chosen go, a right press
                // there is the folder's menu, and what is let go there goes
                // into the folder showing. A row's own press comes first,
                // and these let it be.
                let content = v_flex()
                    .id(SharedString::from(format!("panel-content-{}", self.serial)))
                    .relative()
                    .min_h_full()
                    .mx(px(LIST_X))
                    .child(stripes)
                    .child(rows)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, window, cx| {
                            if std::mem::take(&mut this.row_pressed) {
                                return;
                            }
                            window.focus(&this.focus, cx);
                            if !this.chosen.is_empty() {
                                this.chosen.clear();
                                cx.notify();
                            }
                        }),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(|this, ev: &MouseDownEvent, _, cx| {
                            if std::mem::take(&mut this.row_pressed) {
                                return;
                            }
                            this.chosen.clear();
                            this.crumbs = false;
                            this.menu = Some((ev.position, Vec::new()));
                            cx.notify();
                        }),
                    )
                    .on_drop(cx.listener(|this, d: &DragItems, window, cx| this.move_to(d.0.clone(), this.path.clone(), window.modifiers().alt, cx)))
                    .on_drop(cx.listener(|this, d: &ExternalPaths, _, cx| this.copy_in(d.paths(), this.path.clone(), cx)))
                    .with_animation(ElementId::Name(format!("panel-fade-{}", self.serial).into()), Animation::new(Duration::from_millis(180)).with_easing(ease_out_quint()), |d, t| d.opacity(t));
                let ground = theme.background;
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(div().id("panel-scroll").size_full().overflow_y_scroll().track_scroll(&self.scroll).child(content))
                    .child(edge_fade(&self.scroll, ground, true, px(0.)))
                    .child(edge_fade(&self.scroll, ground, false, px(0.)))
                    .vertical_scrollbar(&self.scroll)
                    .into_any_element()
            }
        };
        v_flex().flex_1().min_h_0().child(head).child(div().h(px(1.)).flex_shrink_0().bg(theme.border.opacity(0.7))).child(body).into_any_element()
    }

    /// The rows of one folder at one depth, a folder opened in place
    /// followed by its own in a box that opens to their height and shuts
    /// from it; a row just come grows in, and one just gone shrinks away
    /// where it stood.
    fn level(&self, dir: &str, entries: &[Entry], depth: usize, flat: &[Row], cx: &mut Context<Self>) -> Vec<AnyElement> {
        let boxed = |row: AnyElement, k: f32, tall: f32| div().overflow_hidden().flex_shrink_0().h(px(tall * k)).opacity(k).child(row).child(next_frame()).into_any_element();
        let mut out = Vec::new();
        let len = entries.iter().filter(|e| shown(e, self.hide)).count();
        // Those gone stand where they stood, past the rows left at most.
        let gone: Vec<(usize, Row, Instant)> = self.rows_gone.iter().filter(|(d, _, r, at)| d == dir && r.depth == depth && moving(at)).map(|(_, ix, r, at)| ((*ix).min(len), r.clone(), *at)).collect();
        let ghosts = |out: &mut Vec<AnyElement>, at: usize, cx: &mut Context<Self>| {
            for (_, r, since) in gone.iter().filter(|(ix, _, _)| *ix == at) {
                let row = self.render_row(r, &[], cx);
                out.push(boxed(row, 1. - ran(*since), ROW_H));
            }
        };
        for (at, e) in entries.iter().filter(|e| shown(e, self.hide)).enumerate() {
            ghosts(&mut out, at, cx);
            let path = join(dir, &e.name);
            let row = self.render_row(&Row { path: path.clone(), entry: e.clone(), depth }, flat, cx);
            out.push(match self.rows_coming.get(&path).filter(|at| moving(at)) {
                Some(since) => boxed(row, ran(*since), ROW_H),
                None => row,
            });
            let fold = self.folds.get(&path).filter(|(_, at)| moving(at));
            if !e.dir || (!self.open.contains(&path) && fold.is_none()) {
                continue;
            }
            let Some(Read::Ready(l)) = self.kids.get(&path) else { continue };
            let l = l.clone();
            let body = v_flex().children(self.level(&path, &l.entries, depth + 1, flat, cx)).into_any_element();
            out.push(match fold {
                Some((opening, since)) => boxed(body, if *opening { ran(*since) } else { 1. - ran(*since) }, self.count_rows(&path, &l.entries) as f32 * ROW_H),
                None => body,
            });
        }
        ghosts(&mut out, len, cx);
        out
    }

    /// One row: the arrow of a folder, its icon and name (or the field its
    /// name is written in), then its size and the day it was changed, in the
    /// head's columns. A press chooses it, two go into a folder or take a
    /// file, a right press opens the menu; it is dragged onto a folder to go
    /// into it (⌥ copies) and onto Pinned, and a folder takes what is let go
    /// on it.
    fn render_row(&self, r: &Row, flat: &[Row], cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let dark = theme.mode.is_dark();
        let takes = self.takes(r);
        let live = !flat.is_empty();
        let on = live && self.chosen.contains(&r.path);
        // Where it stands among the rows, for whether those beside it are
        // chosen too: asked only of a chosen row, since asked of every one
        // a folder of thousands was millions of comparisons a frame.
        let ix = if on { flat.iter().position(|x| x.path == r.path) } else { None };
        let near = |d: isize| ix.and_then(|i| i.checked_add_signed(d)).and_then(|i| flat.get(i)).is_some_and(|x| self.chosen.contains(&x.path));
        let joined = (on && near(-1), on && near(1));
        let open = r.entry.dir && self.open.contains(&r.path);
        // Chosen, on the accent: filled in the light appearance, its words
        // in the accent's ink; in the dark, a deep wash of it under the
        // page's ink, which the light accent's own ink cannot be read on.
        let (sel, ink, quiet) = match (on, dark) {
            (true, false) => (theme.primary, theme.primary_foreground, theme.primary_foreground.opacity(0.8)),
            (true, true) => (theme.primary.opacity(0.42), theme.foreground, theme.foreground.opacity(0.75)),
            _ => (theme.primary, theme.foreground, theme.muted_foreground),
        };
        let size: SharedString = if r.entry.dir { "--".into() } else { r.entry.size.map(human_size).unwrap_or_default().into() };
        let day: SharedString = r.entry.modified.map(when).unwrap_or_default().into();
        let hover = theme.foreground.opacity(if dark { 0.06 } else { 0.05 });
        let group = SharedString::from(format!("panel-row-{}", r.path));
        let title = folder_title(&r.path, self.home.as_ref().map(|(h, _)| h.as_str()));
        let twist_path = r.path.clone();
        let twist = div()
            .id(SharedString::from(format!("panel-twist-{}", r.path)))
            .w(px(TWIST_W))
            .h_full()
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .when(r.entry.dir, |d| {
                d.child(Icon::default().path(if open { "icons/chevron-down.svg" } else { "icons/chevron-right.svg" }).with_size(px(10.)).text_color(quiet)).when(live, |d| {
                    d.on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            this.row_pressed = true;
                            window.focus(&this.focus, cx);
                            this.twist(&twist_path, cx);
                        }),
                    )
                })
            });
        let naming = self.renaming.as_ref().filter(|(p, _)| *p == r.path).map(|(_, i)| i.clone());
        let name: AnyElement = match naming {
            Some(input) => field(&input, &theme).flex_1().min_w_0().into_any_element(),
            None => div().flex_1().min_w_0().truncate().text_color(ink).child(title.clone()).into_any_element(),
        };
        let mut row = h_flex()
            .id(SharedString::from(format!("panel-row-{}", r.path)))
            .h(px(ROW_H))
            .flex_shrink_0()
            .px(px(CELL_X))
            .items_center()
            .relative()
            .rounded(px(6.))
            .overflow_hidden()
            .group(group.clone())
            .child(row_plate(6., joined).map(|d| if on { d.bg(sel) } else if takes && live { d.group_hover(group.clone(), move |s| s.bg(hover)) } else { d }))
            .when(!takes, |d| d.opacity(0.4))
            .child(
                h_flex()
                    .w(px(self.name_now))
                    .flex_shrink_0()
                    .min_w_0()
                    .h_full()
                    .items_center()
                    .pl(px(STEP * r.depth as f32))
                    .child(twist)
                    .child(crate::file_icons::picture(&step_name(&r.entry.name), r.entry.dir, open, dark, ICON_W).size(px(ICON_W)).flex_shrink_0())
                    .child(div().w(px(ICON_GAP)).flex_shrink_0())
                    .child(name),
            )
            .child(div().w(px(COL_GAP)).flex_shrink_0())
            .child(div().w(px(self.cols.size)).flex_shrink_0().flex().justify_end().overflow_hidden().text_size(px(12.)).text_color(quiet).child(size))
            .child(div().w(px(COL_GAP)).flex_shrink_0())
            .child(div().w(px(self.cols.date)).flex_shrink_0().truncate().text_size(px(12.)).text_color(quiet).child(day))
            .child(div().flex_1());
        if !live {
            return row.into_any_element();
        }
        let path = r.path.clone();
        if takes {
            let (press, release, right) = (path.clone(), path.clone(), path.clone());
            let paths = if on { self.chosen.clone() } else { vec![path.clone()] };
            let ghost: SharedString = match paths.as_slice() {
                [_] => title.into(),
                many => count(many.len(), "{n} item", "{n} items").into(),
            };
            row = row
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                        this.row_pressed = true;
                        window.focus(&this.focus, cx);
                        this.press(&press, ev.modifiers, ev.click_count, window, cx);
                    }),
                )
                .on_click(cx.listener(move |this, ev: &ClickEvent, _, cx| {
                    let keys = ev.modifiers();
                    if ev.click_count() == 1 && !keys.secondary(cx) && !keys.shift && this.chosen.len() > 1 && this.chosen.contains(&release) {
                        this.chosen = vec![release.clone()];
                        cx.notify();
                    }
                }))
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                        this.row_pressed = true;
                        window.focus(&this.focus, cx);
                        if !this.chosen.contains(&right) {
                            this.chosen = vec![right.clone()];
                            this.anchor = Some(right.clone());
                        }
                        this.crumbs = false;
                        this.menu = Some((ev.position, this.chosen.clone()));
                        cx.notify();
                    }),
                )
                .on_drag(DragItems(paths), move |_, _, _, cx| cx.new(|_| Ghost(ghost.clone())));
        } else if r.entry.dir || self.name.is_some() {
            // A dot folder: pale and never chosen, but two presses go into
            // it; and a file where something is named gives it its name.
            let into = path.clone();
            row = row.on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                    this.row_pressed = true;
                    this.press(&into, ev.modifiers, ev.click_count, window, cx);
                }),
            );
        }
        if r.entry.dir {
            let tint = theme.primary.opacity(if dark { 0.3 } else { 0.18 });
            let (into, into_files) = (path.clone(), path);
            row = row
                .drag_over::<DragItems>(move |s, _, _, _| s.bg(tint))
                .drag_over::<ExternalPaths>(move |s, _, _, _| s.bg(tint))
                .on_drop(cx.listener(move |this, d: &DragItems, window, cx| {
                    cx.stop_propagation();
                    if !d.0.contains(&into) {
                        this.move_to(d.0.clone(), into.clone(), window.modifiers().alt, cx);
                    }
                }))
                .on_drop(cx.listener(move |this, d: &ExternalPaths, _, cx| {
                    cx.stop_propagation();
                    this.copy_in(d.paths(), into_files.clone(), cx);
                }));
        }
        row.into_any_element()
    }

    /// The row a new folder is named in, at the list's head, in the rows'
    /// columns; what went wrong in making it stands in its date's place.
    fn render_naming(&self, input: &Entity<InputState>, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        h_flex()
            .id("panel-naming")
            .h(px(ROW_H))
            .flex_shrink_0()
            .px(px(CELL_X))
            .items_center()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(div().w(px(TWIST_W)).flex_shrink_0())
            .child(crate::file_icons::picture("", true, false, theme.mode.is_dark(), ICON_W).size(px(ICON_W)).flex_shrink_0())
            .child(div().w(px(ICON_GAP)).flex_shrink_0())
            .child(field(input, &theme).w(px((self.name_now - TWIST_W - ICON_W - ICON_GAP).max(40.))).flex_shrink_0())
            .child(div().w(px(COL_GAP)).flex_shrink_0())
            .child(div().w(px(self.cols.size + COL_GAP + self.cols.date)).flex_shrink_0().truncate().text_size(px(12.)).text_color(theme.danger).children(self.naming_failed.clone()))
            .into_any_element()
    }

    /// The foot: New Folder, the name where one is given, then Cancel and
    /// what the panel is for. What was done is said between them, or over
    /// the list's foot where the name has that room.
    fn render_foot(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let ready = matches!(self.read, Read::Ready(_));
        let go = self.can_choose(cx);
        let (icon, word) = self.what.action();
        // A folder chosen where files are asked for is gone into.
        let into = !self.what.folder() && !self.what.names() && matches!(self.chosen.as_slice(), [one] if Path::new(one).is_dir());
        let (icon, word) = if into { ("icons/folder-open.svg", phrase("Open")) } else { (icon, word) };
        // A name that is taken: the press that writes over it says so.
        let (icon, word, kind) = if self.taken.is_some() { ("icons/replace.svg", phrase("Replace"), Press::Danger) } else { (icon, word, Press::Primary) };
        let said = self.note.clone().map(|(words, error, at)| {
            div()
                .truncate()
                .text_size(px(12.))
                .text_color(if error { theme.danger } else { theme.muted_foreground })
                .child(words)
                .with_animation(ElementId::Name(format!("panel-note-{at:?}").into()), Animation::new(FOLD_ANIM).with_easing(ease_out_quint()), |d, t| d.opacity(t))
        });
        let middle = match &self.name {
            Some(name) => {
                let focus = name.read(cx).focus_handle(cx);
                let edge = theme.foreground.opacity(if theme.mode.is_dark() { 0.16 } else { 0.14 });
                let dark = theme.mode.is_dark();
                let typed = name.read(cx).value().to_string();
                h_flex()
                    .id("panel-name")
                    .track_focus(&focus)
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .h(px(28.))
                    .mx(px(8.))
                    .px(px(8.))
                    .gap(px(6.))
                    .rounded(px(7.))
                    .border_1()
                    .border_color(edge)
                    .focus(|s| s.border_color(theme.primary))
                    .child(crate::file_icons::picture(&typed, false, false, dark, ICON_W).size(px(ICON_W)).flex_shrink_0())
                    .child(div().flex_1().min_w_0().child(Input::new(name).appearance(false).bordered(false).px_0().text_size(px(13.))))
                    .children(said.map(|s| div().absolute().left_0().bottom(px(FOOT_H - 8.)).max_w_full().px(px(10.)).py(px(5.)).rounded(px(7.)).bg(theme.popover).border_1().border_color(theme.border).shadow(float_shadow(&theme)).child(s)))
            }
            None => h_flex().id("panel-said").flex_1().min_w_0().px(px(4.)).children(said),
        };
        h_flex()
            .h(px(FOOT_H))
            .flex_shrink_0()
            .px(px(16.))
            .gap(px(8.))
            .items_center()
            .border_t_1()
            .border_color(theme.border)
            .child(choice_pill("panel-new", "icons/folder-plus.svg", t("New Folder"), Press::Quiet, !ready, &theme).when(ready, |b| b.on_click(cx.listener(|this, _, window, cx| this.new_folder(window, cx)))))
            .child(middle)
            .child(choice_pill("panel-cancel", "icons/close.svg", t("Cancel"), Press::Quiet, false, &theme).on_click(cx.listener(|_, _, window, _| window.remove_window())))
            .child(choice_pill("panel-go", icon, t(word), kind, !go, &theme).when(go, |b| b.on_click(cx.listener(|this, _, window, cx| this.choose(window, cx)))))
            .into_any_element()
    }
}

/// A field a name is written in, where it stands in a row.
fn field(input: &Entity<InputState>, theme: &gpui_component::Theme) -> Div {
    div()
        .h(px(20.))
        .px(px(4.))
        .rounded(px(4.))
        .bg(theme.background)
        .border_1()
        .border_color(theme.primary)
        .flex()
        .items_center()
        .text_color(theme.foreground)
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(Input::new(input).appearance(false).bordered(false).px_0().text_size(px(13.)))
}

impl Render for Panel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        // A new folder starts with no search.
        if self.searched_in != self.path {
            self.searched_in = self.path.clone();
            if !self.search.read(cx).value().is_empty() {
                self.search.clone().update(cx, |s, cx| s.set_value("", window, cx));
            }
        }
        // Name's width at this draw: as dragged, else as the longest name
        // showing needs, between its default and its most; never more than
        // the pane leaves it, never under its least.
        let pane = f32::from(window.viewport_size().width) - f32::from(SIDE_W);
        let room = pane - 2. * LIST_X - 2. * CELL_X - 2. * COL_GAP - self.cols.size - self.cols.date;
        let want = match self.cols.name {
            Some(w) => w,
            None => self.fitted(window, cx).clamp(NAME_W, NAME_MAX),
        };
        self.name_now = want.min(room).max(NAME_MIN);
        let pane = v_flex().flex_1().min_w_0().min_h_0().relative().child(self.render_top(cx)).child(self.render_list(cx)).child(self.render_foot(cx)).children(self.render_crumbs(cx));
        div()
            .id("panel-window")
            .key_context(PANEL_CONTEXT)
            .track_focus(&self.focus)
            .size_full()
            .relative()
            .bg(theme.background)
            .text_color(theme.foreground)
            .text_size(px(13.))
            .when(self.col_drag.is_some(), |d| d.cursor(CursorStyle::ResizeLeftRight))
            .on_action(cx.listener(|_, _: &CloseTab, window, _| window.remove_window()))
            .on_action(cx.listener(|_, _: &crate::CloseWindow, window, _| window.remove_window()))
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, window, cx| this.key(e, window, cx)))
            .on_mouse_move(cx.listener(|this, e: &MouseMoveEvent, _, cx| this.col_move(e, cx)))
            .on_mouse_up(MouseButton::Left, cx.listener(|this, _, _, cx| this.col_let_go(cx)))
            .on_mouse_up_out(MouseButton::Left, cx.listener(|this, _, _, cx| this.col_let_go(cx)))
            .child(h_flex().size_full().items_stretch().child(self.render_side(cx)).child(pane))
            .children(self.render_menu(window, cx))
    }
}
