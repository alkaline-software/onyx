//! The note in the menu bar: one markdown file, any on the disk, in a
//! small window under Onyx's item in the menu bar (`sys/status_item.rs`),
//! as MiniNotes was before Onyx took its place. Its look is MiniNotes':
//! a card hung from the item by an arrow. Its arrangement is the main
//! window's: a row over everything (the sidebar's button, the tabs, the
//! pin), a vault's tree at the left, which slides shut and open and is as
//! wide as its edge is dragged, as the main window's sidebar, and the note
//! at the right under its name, drawn as it reads. A note is held from the tree or named in place
//! in it; nothing in the window is a panel of the system's.
//! Everything under it is Onyx's: the note is the window's own `Editor`,
//! written as a tab's note is, and joined with what the disk has as a
//! tab's is.
//!
//! The window is a panel that does not make Onyx the app in front, so the
//! main window stays where it was under the other apps, and it floats at
//! the level an input method's candidates show over
//! (`sys::float_note_window`). It goes when another window or app takes
//! the keyboard, or a press lands in another app (the menu bar among
//! them, `pressed_away`), unless it is pinned; the item, the shortcut (`main.rs`)
//! and its ✕ also close it. The editor outlives the window: the caret, the
//! scroll and the history are where they were when it opens again.
//!
//! **One writer per note.** While the main window has the same note in a
//! tab, the two editors hold one text: what is typed in either is taken by
//! the other as it is typed, and the tab alone
//! writes the file, on its own clock. With no such tab, this note writes
//! itself: two seconds after its first change, and as it closes.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use futures::StreamExt as _;
use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_component::scroll::ScrollableElement as _;
use gpui_component::tooltip::ManagedTooltipExt as _;
use gpui_component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_component::{h_flex, v_flex, ActiveTheme as _, Icon, Root, Sizable as _};

actions!(onyx_menu_note, [TogglePin, OpenInOnyx, TrashNote]);

/// The note's own keys, bound only while its window has the keyboard
/// (`key_bindings` in `main.rs`): ⌘⇧P pins it, ⌘⇧O opens it in Onyx, and
/// ⌘⇧B, the main window's, shows its tree.
pub(crate) const CONTEXT: &str = "MenuNote";
use onyx_core::config::Config;
use onyx_core::vault;

use crate::note::{self, Aids, Look, Note, Said, Set};
use crate::i18n::{t, tf};
use crate::menu::{Entry, Menus};
use crate::scroll::Scrollers;
use crate::shell::making::{self, Kind};
use crate::shell::{contents, Shell, ROW_BREATH};
use crate::ui_state::UiState;
use crate::widgets::{choice_pill, small_pill, hand, hover_layer, make_half, make_plate, swallow_click, tip, Fig, Glide, Lights as _, Motion, Press, SLIDE};

/// MiniNotes' size, the card's.
pub(crate) const NOTE_W: f32 = 620.;
pub(crate) const NOTE_H: f32 = 500.;
/// The arrow under the item, from its tip to the card, and its width
/// where its sides run into the card's top, as a popover's: a round tip
/// and sides that bend out into the edge.
const ARROW_H: f32 = 10.;
const ARROW_W: f32 = 34.;
/// Room kept between the card and the screen's sides, and under the bar.
const SIDE: f32 = 8.;
const BELOW: f32 = 2.;
const RADIUS: f32 = 12.;
/// Room round the card, at its sides and under it, for the shadow it
/// casts, which it draws itself: the system's shadow for a window with
/// the keyboard is a deep one, and MiniNotes' popover cast a light one.
const SHADE: f32 = 32.;
/// The room the head's buttons, the tree's rows and the vault's switch
/// keep from the card's sides and the tree's, one column's edges for all.
const INSET: f32 = 6.;
/// The head's buttons, each as tall as a pill of tabs (`tabs::TRACK_H`)
/// and as round, with `INSET` over and under them and the line under the
/// head.
const HEAD_BUTTON: f32 = crate::tabs::TRACK_H * crate::widgets::LESS;
const HEAD_H: f32 = HEAD_BUTTON + 2. * INSET + 1.;
/// The gap between the row's parts.
const HEAD_GAP: f32 = 6.;
/// The room each side of the words, a little under the main window's
/// (`SHEET_GUTTER`): the tree takes a third of the card.
const GUTTER: f32 = 24.;
/// The tree's width beside the note, fixed, under a third of the card, so
/// the note keeps the most of it, and the vault's row keeps room for a
/// name beside its three tools. A name cut short says itself whole
/// under the pointer (`tree_row`).
const TREE_W: f32 = 178.;
/// A row of the tree, a little under the main window's (`widgets::small`).
const ROW_H: f32 = 28.;
/// The words against the main window's, at any size they are set to.
const WORDS: f32 = 0.9;
/// A pill of one tab with a short name ends where the tree ends, on the
/// line at its right: from after the tree's button to the tree's width.
/// A second pill starts the pills' gap past it, and a longer name makes
/// its tab wider.
const FIRST_PILL: f32 = TREE_W - (INSET + HEAD_BUTTON + HEAD_GAP);
/// The sidebar's columns in the tree (`library::SIDE_LEAD`): the first
/// column's start and the last's end, in from the tree's edges, where the
/// vault's switch at its foot has them (its card `INSET` in, an edge, and
/// the sidebar's `SIDE_LEAD` inside that); a level `ROW_STEP` deeper.
const COL_AT: f32 = INSET + 1. + crate::shell::library::SIDE_LEAD;
const ROW_STEP: f32 = 15.;
use crate::tabs::{Item, TabHost, Tabs};
/// In and out, as a menu comes and goes (`docs/design.md`, Timing).
const COME: Duration = Duration::from_millis(150);
const GO: Duration = Duration::from_millis(110);

/// The words' and the code's sizes as the card has them, to the half point.
fn smaller(look: Look) -> Look {
    let less = |x: f32| (x * WORDS * 2.).round() / 2.;
    Look { text_px: less(look.text_px), mono_px: less(look.mono_px), ..look }
}

/// The window fading in or out as a whole: from how much showed, to
/// how much will, over how long, from its first frame since the change.
#[derive(Clone, Copy)]
struct Fade {
    from: f32,
    to: f32,
    since: Option<Instant>,
    over: Duration,
}

impl Fade {
    fn now(&self) -> f32 {
        let Some(at) = self.since else { return self.from };
        self.from + (self.to - self.from) * crate::widgets::ease_out_cubic(crate::widgets::passed(at, self.over))
    }

    fn done(&self) -> bool {
        self.since.is_some_and(|at| at.elapsed() >= self.over)
    }
}

/// The note in the menu bar, for the app and the main window to reach.
pub(crate) struct MenuBarNote(pub Entity<MenuNote>);

impl Global for MenuBarNote {}

/// A tab: its file and its note, as the main window's tab
/// has them (`shell.rs`, `Tab`).
struct Held {
    path: PathBuf,
    note: Note,
    _sub: Subscription,
    /// The note's name as a field over its words, as the main window's
    /// (`Shell::make_title`): made the first time the tab is drawn, which
    /// a field needs the window for.
    title: Option<(Entity<TextareaState>, Subscription)>,
    /// The name in that field is one the file cannot have, as in the main
    /// window (`Tab::refused`).
    refused: bool,
}

/// The notes page: a vault's folders and notes, for a note to be held
/// from or made in.
#[derive(Default)]
struct Browse {
    /// The vault shown, and its tree once read.
    vault: Option<PathBuf>,
    tree: Option<Rc<vault::Entry>>,
    /// The folders open; the rest are shut.
    open: HashSet<PathBuf>,
    naming: Option<Naming>,
    scroll: ScrollHandle,
    /// The folder the pointer is on, whose New Note and New Folder show.
    hover_row: Option<PathBuf>,
    /// The pointer is on the vault's band, whose New Note and New Folder
    /// show.
    hover_band: bool,
}

/// A line over the note: its words, when it came, and with what was put in the
/// trash its moves, for Undo beside them: quiet then, and else in the danger's
/// ink.
#[derive(Clone)]
struct Notice {
    words: SharedString,
    at: Instant,
    undo: Option<Vec<(PathBuf, PathBuf)>>,
}

/// Where a name is being written: a note's or a folder's in its row of the
/// tree, the vault's in the tree's band or in the switch at its foot.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum NamedAt {
    Row,
    /// On the vault's line of the list of them.
    List,
    Band,
    #[default]
    Foot,
}

/// A name being written where it stands, of a note or a folder made just
/// now or of the vault shown.
/// What is being made while its name is written: nothing of it is on the disk
/// until that is kept, as in the main window (`shell/making.rs`).
struct Making {
    kind: Kind,
    /// Where it will be, by the name offered.
    path: PathBuf,
    /// The vault shown before a new one, the folders that were open, and
    /// whether the tree came out for it.
    vault: Option<PathBuf>,
    open: HashSet<PathBuf>,
    tree: bool,
}

struct Naming {
    of: PathBuf,
    at: NamedAt,
    input: Entity<InputState>,
    /// Why the name given was refused.
    why: Option<SharedString>,
    _sub: Subscription,
}

pub(crate) struct MenuNote {
    /// The main window is mid-update and asks this note something (its
    /// tabs of files it is removing let go): it is not to be read now, and
    /// has written its own copies already.
    main_busy: bool,
    /// What was asked and could not be done (a name taken), hung over the
    /// note a few seconds as the main window's notice is, and the last one
    /// for its going.
    notice: Option<Notice>,
    last_notice: Option<Notice>,
    /// The notes open, a tab each in the row's order, the one showing, and
    /// the ones closed, the latest last, for Reopen Closed Tab.
    tabs: Vec<Held>,
    shown: Option<usize>,
    closed: Vec<PathBuf>,
    /// The note of the last tab closed: still the file chosen, lit in the
    /// tree, until another shows or it goes (`chosen`).
    left: Option<PathBuf>,
    /// Whether the keyboard is in the note's words. A note chosen (its
    /// row, its tab, the tab shown in a closed one's place) is chosen with
    /// no caret, as in the main window, so the files' keys act on it; a
    /// press in the words, the window opened and a note made put it there.
    caret: bool,
    /// The tabs let go of as their files left the vault, whether each was
    /// the one showing, and its place in the row: open again there when
    /// ⌘Z brings the file back.
    gone: Vec<(PathBuf, bool, usize)>,
    /// Since when the showing note's row is being brought in sight.
    sight: Option<Instant>,
    /// The tabs' drawing and motion, the main window's (`tabs.rs`).
    tabs_row: Tabs,
    /// A folder's icon and color being chosen (`folder_look.rs`).
    folder_look: Option<(Entity<crate::folder_look::Picker>, Subscription)>,
    /// The landing page's drawing and the person's name for its greeting.
    home_fig: Rc<RefCell<Fig>>,
    /// The drawing's in the tree with nothing in it.
    side_fig: Rc<RefCell<Fig>>,
    user_name: String,
    /// The vault's tree beside the note, and its slide in or out: which
    /// way and since when.
    tree_open: bool,
    tree_anim: Option<Glide>,
    /// Where the vault's block at the tree's foot stood when last drawn,
    /// which its list rises from.
    vault_at: Rc<std::cell::Cell<Bounds<Pixels>>>,
    /// The vault's page as it stands, what was read of its notes, and where
    /// its title was last drawn, for the list that drops from it.
    landing: Rc<contents::Page>,
    reads: contents::Reads,
    /// What the sheets of the vault's page show.
    faces: std::cell::RefCell<contents::Faces>,
    title_at: Rc<std::cell::Cell<Bounds<Pixels>>>,
    /// The tabs' folders watched, one watcher a folder (`rewatch`).
    watched: HashMap<PathBuf, (vault::Watcher, Task<()>)>,
    /// The window's alpha as last set on the system's window.
    alpha_set: std::cell::Cell<Option<f32>>,
    browse: Browse,
    making: Option<Making>,
    /// The tree has come out for what is being asked for.
    tree_for: bool,
    /// Where the vault's menu was opened, for its Rename.
    vault_named_at: NamedAt,
    /// Where the list of the vaults was last opened from, and its width where it rises.
    vaults_from: Option<(Point<Pixels>, Option<Pixels>)>,
    motion: Motion,
    pinned: bool,
    window: Option<WindowHandle<Root>>,
    /// When the window came in, and when it began to go.
    came: Instant,
    going: Option<Instant>,
    fade: Fade,
    /// When it last went for another window, for the item's click that
    /// took the keyboard (`sys::by_this_press`).
    shut: Option<Instant>,
    /// Where the arrow's tip stands from the card's left.
    arrow_x: f32,
    menus: Menus,
    /// What scrolls in its notes.
    note_scrollers: Rc<note::Scrollers>,
    /// Where the page was last laid out, for the wheel.
    page_at: Rc<std::cell::Cell<Bounds<Pixels>>>,
    /// What a menu was opened on.
    pressed: Option<PathBuf>,
    /// A vault's Delete asked, while its card waits for the answer.
    delete_ask: Option<PathBuf>,
    /// Why the last write that failed did.
    unwritten: Option<String>,
    scrollers: Rc<Scrollers>,
    focus: FocusHandle,
    look: Look,
}

impl MenuNote {
    pub(crate) fn new(cx: &mut Context<Self>) -> Self {
        let cfg = Config::load();
        let mut this = Self {
            main_busy: false,
            notice: None,
            last_notice: None,
            tabs: Vec::new(),
            shown: None,
            closed: Vec::new(),
            sight: None,
            tabs_row: Tabs::from_start(FIRST_PILL),
            folder_look: None,
            delete_ask: None,
            unwritten: None,
            home_fig: Rc::default(),
            side_fig: Rc::default(),
            user_name: Shell::name_of(&onyx_core::you::read()),
            tree_open: UiState::load().menu_tree.unwrap_or(true),
            tree_anim: None,
            vault_at: Rc::default(),
            landing: Default::default(),
            reads: Default::default(),
            faces: Default::default(),
            title_at: Rc::default(),
            watched: HashMap::new(),
            alpha_set: std::cell::Cell::new(None),
            browse: Browse::default(),
            making: None,
            tree_for: false,
            vault_named_at: NamedAt::Foot,
            vaults_from: None,
            motion: Motion::default(),
            pinned: false,
            window: None,
            came: Instant::now(),
            going: None,
            fade: Fade { from: 0., to: 0., since: None, over: COME },
            shut: None,
            arrow_x: NOTE_W / 2.,
            menus: Menus::default(),
            page_at: Default::default(),
            note_scrollers: Default::default(),
            pressed: None,
            scrollers: Rc::new(Scrollers::default()),
            focus: cx.focus_handle(),
            look: smaller(Shell::look_of(&cfg.editor, cx)),
            left: None,
            caret: true,
            gone: Vec::new(),
        };
        // The tabs as they were left, the one showing showing.
        let ui = UiState::load();
        let mut open: Vec<PathBuf> = ui.menu_tabs.into_iter().filter(|p| p.is_file()).collect();
        if open.is_empty() {
            open.extend(ui.menu_note.clone().filter(|p| p.is_file()));
        }
        for path in Tabs::order(&Tabs::group(&open)) {
            if let Some(h) = this.make_tab(path, cx) {
                this.tabs.push(h);
            }
        }
        this.shown = (!this.tabs.is_empty()).then(|| ui.menu_note.as_ref().and_then(|n| this.tab_of(n)).unwrap_or(0));
        this.remember();
        this.rewatch(cx);
        // A quit writes the notes first, as the main window's.
        cx.on_app_quit(|this, cx| {
            this.save(cx);
            async {}
        })
        .detach();
        this
    }

    pub(crate) fn is_open(&self) -> bool {
        self.window.is_some() && self.going.is_none()
    }

    /// The tab showing.
    fn held(&self) -> Option<&Held> {
        self.shown.and_then(|i| self.tabs.get(i))
    }

    pub(crate) fn path(&self) -> Option<&Path> {
        self.held().map(|h| h.path.as_path())
    }

    fn tab_of(&self, path: &Path) -> Option<usize> {
        self.tabs.iter().position(|h| h.path == path)
    }

    // -- the window ---------------------------------------------------------

    /// The item's click or the shortcut: the note opens, or goes.
    pub(crate) fn toggle(&mut self, from_item: bool, cx: &mut Context<Self>) {
        if self.is_open() {
            self.close(cx);
        } else if from_item && self.shut.is_some_and(|at| crate::sys::by_this_press(at.elapsed())) {
            // The click that took the keyboard from it, which shut it.
        } else {
            self.open(cx);
        }
    }

    /// The window under the item, coming in; with the item hidden or out of
    /// sight, at the top of the screen in front, in the middle. Made a
    /// moment on: gpui draws a window as it opens, and this note is busy
    /// until this returns.
    pub(crate) fn open(&mut self, cx: &mut Context<Self>) {
        // The window opens to be written in.
        self.caret = true;
        if self.window.is_some() {
            if self.going.take().is_some() {
                self.came = Instant::now();
                // Back from as far as it had gone.
                self.fade = Fade { from: self.fade.now(), to: 1., since: Some(Instant::now()), over: COME };
                crate::sys::set_menu_bar_open(true);
            }
            self.with_window(|this, window, cx| {
                if !crate::sys::behind() {
                    window.activate_window();
                }
                this.focus_in(window, cx);
            }, cx);
            cx.notify();
            return;
        }
        crate::sys::heal_menu_bar();
        let Some((display, bounds, arrow_x)) = Self::place(cx) else { return };
        self.arrow_x = arrow_x;
        self.came = Instant::now();
        self.going = None;
        // From its first frame, so none of the fade is spent before it.
        self.fade = Fade { from: 0., to: 1., since: None, over: COME };
        self.refresh_tree(cx);
        self.user_name = Shell::name_of(&onyx_core::you::read());
        crate::sys::set_menu_bar_open(true);
        let me = cx.entity();
        cx.spawn(async move |this, cx| {
            let view = me.clone();
            let opened = cx.update(|cx| {
                cx.open_window_sync(
                    WindowOptions {
                        window_bounds: Some(WindowBounds::Windowed(bounds)),
                        titlebar: None,
                        focus: !crate::sys::behind(),
                        show: true,
                        kind: WindowKind::PopUp,
                        is_movable: false,
                        is_resizable: false,
                        is_minimizable: false,
                        display_id: Some(display),
                        window_background: WindowBackgroundAppearance::Transparent,
                        app_id: Some("Onyx".into()),
                        ..Default::default()
                    },
                    move |window, cx| {
                        crate::look::apply(&Config::load().app.appearance, Some(window), cx);
                        window
                            .observe_window_appearance(|window, cx| {
                                crate::look::apply(&Config::load().app.appearance, Some(window), cx);
                            })
                            .detach();
                        crate::sys::float_note_window(window);
                        // The toolkit's root lays the theme's ground under the
                        // whole window; here the card and its arrow are the
                        // window's shape, and round them is nothing.
                        cx.new(|cx| Root::new(view, window, cx).bg(transparent_black()))
                    },
                )
            });
            let handle = match opened {
                Ok(handle) => handle,
                Err(e) => {
                    eprintln!("onyx: the menu bar note could not open: {e}");
                    let _ = this.update(cx, |_, _| crate::sys::set_menu_bar_open(false));
                    return;
                }
            };
            let _ = this.update(cx, |this, _| {
                this.window = Some(handle);
                this.alpha_set.set(None);
            });
            let weak = this.clone();
            let _ = handle.update(cx, |_, window, cx| {
                // Another window or app took the keyboard: the note goes,
                // unless it is pinned. A script's copy never has the
                // keyboard, and shuts it with a step of its own.
                let scripted = std::env::var_os("ONYX_GO").is_some();
                cx.observe_window_activation(window, move |_, window, cx| {
                    let active = window.is_window_active();
                    let _ = weak.update(cx, |this, cx| {
                        if !active {
                            this.save(cx);
                            if !this.pinned && !scripted && this.going.is_none() {
                                this.shut = Some(Instant::now());
                                this.close(cx);
                            }
                        }
                        // Pinned behind another app, its caret stops; in
                        // front again, it starts.
                        cx.notify();
                    });
                })
                .detach();
                let _ = this.update(cx, |this, cx| this.focus_in(window, cx));
            });
        })
        .detach();
        cx.notify();
    }

    /// Something done with the window a moment on, outside this note's
    /// update, which the window's own work may need.
    fn with_window(&self, f: impl FnOnce(&mut Self, &mut Window, &mut Context<Self>) + 'static, cx: &mut Context<Self>) {
        let Some(handle) = self.window else { return };
        cx.spawn(async move |this, cx| {
            let _ = handle.update(cx, |_, window, cx| {
                let _ = this.update(cx, |this, cx| f(this, window, cx));
            });
        })
        .detach();
    }

    /// Where the window goes: the display, its bounds there, and the
    /// arrow's place from the card's left. Under the item, centered on it
    /// and kept `SIDE` in from the screen's sides; without the item, under
    /// the top of the first screen's middle.
    fn place(cx: &App) -> Option<(DisplayId, Bounds<Pixels>, f32)> {
        let displays = cx.displays();
        let w = NOTE_W;
        let h = NOTE_H + ARROW_H;
        let (cx_at, below, display) = match crate::sys::menu_bar_frame() {
            Some((x, y, iw, ih)) => {
                let center = point(px(x + iw / 2.), px(y + ih / 2.));
                let d = displays.iter().find(|d| d.bounds().contains(&center)).or(displays.first())?.clone();
                (x + iw / 2., y + ih + BELOW, d)
            }
            None => {
                let d = cx.primary_display().or_else(|| displays.first().cloned())?;
                let b = d.bounds();
                let top = f32::from(d.visible_bounds().top());
                (f32::from(b.left()) + f32::from(b.size.width) / 2., top + BELOW, d)
            }
        };
        let b = display.bounds();
        let (left, right) = (f32::from(b.left()) + SIDE, f32::from(b.right()) - SIDE - w);
        let x = (cx_at - w / 2.).clamp(left, right.max(left));
        let arrow_x = (cx_at - x).clamp(RADIUS + ARROW_W / 2., w - RADIUS - ARROW_W / 2.);
        // The window's place on its display, from the display's top left.
        // Grown by the shadow's room, at the sides and under the card.
        let origin = point(px(x - SHADE) - b.left(), px(below) - b.top());
        Some((display.id(), Bounds::new(origin, size(px(w + 2. * SHADE), px(h + SHADE))), arrow_x))
    }

    /// The window goes, after its motion out. Its note is written first.
    /// Another app took the keyboard, or a press landed in another app
    /// (`sys::ItemPick::Away`): the note is written and goes, unless it
    /// is pinned.
    pub(crate) fn pressed_away(&mut self, cx: &mut Context<Self>) {
        if !self.is_open() || self.going.is_some() {
            return;
        }
        self.save(cx);
        if !self.pinned {
            self.shut = Some(Instant::now());
            self.close(cx);
        }
    }

    pub(crate) fn close(&mut self, cx: &mut Context<Self>) {
        if self.window.is_none() || self.going.is_some() {
            return;
        }
        self.save(cx);
        self.menus.close(cx);
        // The name's field is the window's: what is written so far is kept.
        self.finish_naming(false, cx);
        self.going = Some(Instant::now());
        self.fade = Fade { from: self.fade.now(), to: 0., since: Some(Instant::now()), over: GO };
        crate::sys::set_menu_bar_open(false);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(GO).await;
            let gone = this
                .update(cx, |this, cx| {
                    if this.going.take().is_some() {
                        // No iPhone has this window.
                        for h in &this.tabs {
                            h.note.window_gone(cx);
                        }
                        this.window.take()
                    } else {
                        None
                    }
                })
                .ok()
                .flatten();
            if let Some(handle) = gone {
                let _ = handle.update(cx, |_, window, _| window.remove_window());
            }
        })
        .detach();
        cx.notify();
    }

    /// The keyboard to a name being given, else the note, else the card.
    fn focus_in(&self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(n) = &self.browse.naming {
            window.focus(&n.input.read(cx).focus_handle(cx), cx);
            return;
        }
        match self.held() {
            Some(h) if self.caret => h.note.focus(window, cx),
            _ => window.focus(&self.focus, cx),
        }
    }

    /// The file chosen: the note showing, or with no tab the note of the
    /// last one closed. The tree lights it and the files' keys act on it.
    fn chosen(&self) -> Option<&Path> {
        self.path().or(self.left.as_deref())
    }

    fn toggle_pin(&mut self, cx: &mut Context<Self>) {
        self.pinned = !self.pinned;
        cx.notify();
    }

    // -- the tabs -------------------------------------------------------------

    /// A note in a tab: shown when it is open already, else read into a
    /// new tab at the end of its folder's pill, or of the row when its
    /// folder has none, as the main window's (`Shell::sort_tabs`).
    fn open_tab(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.finish_naming(false, cx);
        if let Some(i) = self.tab_of(&path) {
            self.show_tab(i, cx);
            return;
        }
        let Some(h) = self.make_tab(path.clone(), cx) else { return };
        let folder = path.parent();
        let at = self.tabs.iter().rposition(|t| t.path.parent() == folder).map_or(self.tabs.len(), |i| i + 1);
        self.tabs.insert(at, h);
        self.closed.retain(|p| *p != path);
        self.rewatch(cx);
        self.show_tab(at, cx);
    }

    /// A tab for a note, set from the settings. A note the main window has
    /// open too is one text in both (`note.rs`).
    fn make_tab(&mut self, path: PathBuf, cx: &mut Context<Self>) -> Option<Held> {
        // What a rename a moment ago changes in it is in it.
        onyx_core::links::settle(&path);
        let read = match vault::read(&path) {
            Ok(text) => text,
            Err(e) => {
                self.say(tf("The note could not be read: {why}", &[("why", &e.to_string())]), cx);
                return None;
            }
        };
        let root = vault_of(&path);
        let reading = root.as_deref().is_some_and(crate::shell::together::locked);
        crate::shell::together::settle(vec![path.clone()], cx);
        let set = Set { root, look: self.look.clone(), aids: writing_aids(), reading };
        let note = Note::open(&path, &read, read.clone(), set, cx);
        let sub = note.hear(cx, Self::heard);
        Some(Held { path, note, _sub: sub, title: None, refused: false })
    }

    fn show_tab(&mut self, i: usize, cx: &mut Context<Self>) {
        if i >= self.tabs.len() {
            return;
        }
        if let Some(left) = self.held().filter(|_| self.shown != Some(i)) {
            let left = left.note.clone();
            self.with_window(move |_, window, cx| left.find_ends(window, cx), cx);
        }
        self.shown = Some(i);
        self.left = None;
        self.remember();
        self.bring_in_sight(cx);
        self.read_notes(cx);
        self.with_window(|this, window, cx| this.focus_in(window, cx), cx);
        cx.notify();
    }

    /// The note showing in sight in the tree, its folders open, as in the main
    /// window's sidebar (`Shell::bring_in_sight`). One of another vault is in
    /// no row of this one's.
    fn bring_in_sight(&mut self, cx: &mut Context<Self>) {
        let (Some(root), Some(path)) = (self.browse.vault.clone(), self.path().map(Path::to_path_buf)) else { return };
        if !path.starts_with(&root) {
            return;
        }
        self.browse.open.extend(path.ancestors().skip(1).take_while(|d| *d != root).map(Path::to_path_buf));
        self.sight = Some(Instant::now());
        cx.notify();
    }

    /// Asked as each frame is built, while the folders over the row open.
    fn keep_sight(&mut self, window: &mut Window) {
        let Some(at) = self.sight else { return };
        self.row_in_sight();
        if at.elapsed() > SLIDE + Duration::from_millis(80) {
            self.sight = None;
        } else {
            window.request_animation_frame();
        }
    }

    fn row_in_sight(&self) {
        let (Some(tree), Some(path)) = (self.browse.tree.as_ref(), self.path()) else { return };
        let (at, view) = (-f32::from(self.browse.scroll.offset().y), f32::from(self.browse.scroll.bounds().size.height));
        let Some(ix) = tree.row(&self.browse.open, path).filter(|_| view > 0.) else { return };
        let y = ix as f32 * ROW_H;
        let Some(to) = crate::shell::tree::scrolled_to(y, ROW_H, at, view) else { return };
        self.browse.scroll.set_offset(point(px(0.), px(-to)));
    }

    /// ⌃⇥ and ⌘⇧], and back: the tab beside the one showing, as the main
    /// window's (`Shell::step_tab`).
    fn step_tab(&mut self, by: isize, cx: &mut Context<Self>) {
        if let Some(to) = crate::shell::beside(self.shown, self.tabs.len(), by) {
            self.caret = false;
            self.show_tab(to, cx);
        }
    }

    /// ⌘F, and with `replace` ⌥⌘F: the find of the note, the pane's card.
    fn find(&mut self, replace: bool, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(note) = self.held().map(|h| h.note.clone()) {
            note.find_out(replace, window, cx);
        }
    }

    fn find_step(&mut self, by: i64, cx: &mut Context<Self>) {
        if let Some(note) = self.held().map(|h| h.note.clone()) {
            note.find_step(by, cx);
        }
    }

    /// ⌘+, ⌘- and ⌘0: the note's words, and its name with them.
    fn zoom(&mut self, step: Option<bool>, window: &Window, cx: &mut Context<Self>) {
        if let Some(note) = self.held().map(|h| h.note.clone()) {
            note.zoom(step, window, cx);
        }
    }

    /// ⌘ and a number: that tab, 9 the last, as the main window's.
    fn go_tab(&mut self, n: usize, cx: &mut Context<Self>) {
        if !self.tabs.is_empty() {
            self.caret = false;
            self.show_tab((n.saturating_sub(1)).min(self.tabs.len() - 1), cx);
        }
    }

    /// A tab closed, its note written first; the one after it shows, else
    /// the one before, else the landing page.
    fn close_tab(&mut self, i: usize, cx: &mut Context<Self>) {
        if i >= self.tabs.len() {
            return;
        }
        // A name being typed is kept first; the note's path may move with it.
        // One refused just now is said, and the tab stays once to have it mended.
        let known = self.tabs[i].refused;
        if !known {
            self.keep_name(i, cx);
            if self.tabs[i].refused {
                return;
            }
        }
        self.save_tab(i, cx);
        // One that could not be written stays with its words, the reason
        // said over it.
        if self.tabs[i].note.dirty(cx) {
            return;
        }
        let h = self.tabs.remove(i);
        // Its pictures let go of on the window's GPU, as a tab closed in
        // the main window lets go of its own.
        let note = h.note.clone();
        self.with_window(move |_, window, cx| note.let_go(window, cx), cx);
        self.closed.retain(|p| *p != h.path);
        self.closed.push(h.path);
        // Reopen Closed Tab goes back this far.
        if self.closed.len() > 32 {
            self.closed.remove(0);
        }
        self.rewatch(cx);
        // The tab shown in its place is chosen as a click on it chooses
        // it; with none left the note stays the file chosen.
        self.caret = false;
        self.left = self.tabs.is_empty().then(|| self.closed.last().cloned()).flatten();
        self.shown = match self.shown {
            _ if self.tabs.is_empty() => None,
            Some(s) if s > i => Some(s - 1),
            Some(s) if s == i => Some(i.min(self.tabs.len() - 1)),
            other => other,
        };
        self.remember();
        self.with_window(|this, window, cx| this.focus_in(window, cx), cx);
        cx.notify();
    }

    /// ⌘W: the tab showing, and with none, the window.
    fn close_shown(&mut self, cx: &mut Context<Self>) {
        match self.shown {
            Some(i) => self.close_tab(i, cx),
            None => self.close(cx),
        }
    }

    /// ⌘⇧T: the last tab closed whose note is still there.
    fn reopen_tab(&mut self, cx: &mut Context<Self>) {
        self.caret = false;
        while let Some(path) = self.closed.pop() {
            if path.is_file() {
                self.open_tab(path, cx);
                return;
            }
        }
    }

    /// The tabs kept for the next launch.
    fn remember(&self) {
        let paths: Vec<PathBuf> = self.tabs.iter().map(|h| h.path.clone()).collect();
        let mut ui = UiState::load();
        ui.menu_tabs = paths;
        ui.menu_note = self.path().map(Path::to_path_buf);
        ui.save_later();
    }

    /// The tabs' folders watched, one watcher a folder however many tabs
    /// hold notes in it (each one a stream of the system's and a thread),
    /// those no tab needs let go: as the tabs change.
    fn rewatch(&mut self, cx: &mut Context<Self>) {
        let needed: HashSet<PathBuf> = self.tabs.iter().filter_map(|h| h.path.parent().map(Path::to_path_buf)).collect();
        self.watched.retain(|dir, _| needed.contains(dir));
        for dir in needed {
            if !self.watched.contains_key(&dir) {
                if let Some(w) = self.watch(&dir, cx) {
                    self.watched.insert(dir, w);
                }
            }
        }
    }

    /// A folder watched: a change to a tab's note in it on the disk is
    /// taken as a tab's is (`take_disk`).
    fn watch(&self, dir: &Path, cx: &mut Context<Self>) -> Option<(vault::Watcher, Task<()>)> {
        let (tx, mut rx) = futures::channel::mpsc::unbounded::<Vec<PathBuf>>();
        let watcher = match vault::watch_folder(dir, move |paths| {
            let _ = tx.unbounded_send(paths);
        }) {
            Ok(w) => w,
            Err(e) => {
                eprintln!("onyx: the menu bar note is not being watched: {e}");
                return None;
            }
        };
        let task = cx.spawn(async move |this, cx| {
            while let Some(paths) = rx.next().await {
                let Ok(held) = this.read_with(cx, |this, _| this.tabs.iter().map(|h| h.path.clone()).filter(|t| paths.contains(t)).collect::<Vec<_>>()) else { break };
                if held.is_empty() {
                    continue;
                }
                // A write is a temp file and a rename: what the disk has
                // settles a moment on.
                cx.background_executor().timer(Duration::from_millis(80)).await;
                let _ = this.update(cx, |_, cx| crate::shell::together::settle(held.clone(), cx));
                for path in held {
                    let read = path.clone();
                    let text = cx.background_executor().spawn(async move { vault::read(&read).ok() }).await;
                    let alive = this.update(cx, |this, cx| {
                        if let Some(text) = text {
                            this.take_disk(&path, text, cx);
                        } else if let Some(to) = this.tab_of(&path).filter(|_| !path.exists()).and_then(|i| this.tabs[i].note.went_to(cx)).filter(|to| vault::is_note(to)) {
                            // Renamed or moved elsewhere: its tab goes with it.
                            this.follow_moves(&[(path.clone(), to)], cx);
                        }
                    });
                    if alive.is_err() {
                        return;
                    }
                }
            }
        });
        Some((watcher, task))
    }

    /// What the disk has for the note, as a tab of the main window takes it.
    fn take_disk(&mut self, path: &Path, text: String, cx: &mut Context<Self>) {
        let Some(i) = self.tab_of(path) else { return };
        if self.tabs[i].note.disk_has(text, cx) == note::Took::Joined {
            self.say_joined(i, cx);
        }
    }

    fn say_joined(&mut self, i: usize, cx: &mut Context<Self>) {
        if !crate::shell::together::says_joined(&self.tabs[i].path) {
            return;
        }
        let name = vault::title(&self.tabs[i].path);
        self.say(tf("{name} changed outside Onyx; the changes are joined with yours.", &[("name", &name)]), cx);
    }

    fn heard(&mut self, note: Note, said: Said, cx: &mut Context<Self>) {
        match said {
            Said::Changed => {
                note.changed(cx, |this, note, cx| {
                    if let Some(i) = this.tabs.iter().position(|h| h.note == note) {
                        this.save_tab(i, cx);
                    }
                });
                cx.notify();
            }
            Said::Name(name) => self.open_note_link(name, cx),
            Said::Open(file) => match vault::is_note(&file) {
                true => self.open_tab(file, cx),
                false => self.open_link_in_onyx(Link::File("open".into(), file), cx),
            },
            Said::Choice("page-export", _) => self.open_link_in_onyx(Link::Export, cx),
            Said::Choice("page-print", _) => self.open_link_in_onyx(Link::Print, cx),
            Said::Choice(id, file) => match crate::insert::kind(id) {
                Some(kind) => self.with_window(move |_, window, cx| crate::insert::bring(note.clone(), kind, window, cx), cx),
                None => self.open_link_in_onyx(Link::File(id.into(), file), cx),
            },
            Said::Bad(words) | Said::Done(words, _) => self.say(words, cx),
            Said::Joined => {
                if let Some(i) = self.tabs.iter().position(|h| h.note == note) {
                    self.say_joined(i, cx);
                }
            }
            // The menu bar's note has no sheet: the link is begun in place.
            Said::AskLink(_) => note.begin_link(cx),
            Said::Drawn | Said::Went(_) => cx.notify(),
            Said::Pressed => self.caret = true,
            // A file renamed from its bar: by the main window when it is
            // open, which says what it refuses; else here, its links with it.
            Said::Rename(file, name) => match main_shell(cx) {
                Some(shell) => shell.update(cx, |s, cx| s.ask_rename(file, name, cx)),
                None => {
                    if let Err(e) = self.rename_entry(&file, &name, cx) {
                        self.say(crate::shell::name_refused(&file, &name, &e), cx);
                    }
                }
            },
        }
    }

    /// Every tab's note written now, those with changes.
    pub(crate) fn save(&mut self, cx: &mut Context<Self>) {
        for i in 0..self.tabs.len() {
            self.save_tab(i, cx);
        }
    }

    /// A tab's note written now, when it has changes.
    fn save_tab(&mut self, i: usize, cx: &mut Context<Self>) {
        let Some(note) = self.tabs.get(i).map(|h| h.note.clone()) else { return };
        if let Err(why) = note.write(cx) {
            self.say(tf("The note could not be written: {why}", &[("why", &why)]), cx);
            self.unwritten = Some(why);
        }
    }

    // -- the note's name ---------------------------------------------------------

    /// The shown tab's name field, made the first time it is drawn, as the
    /// main window's (`Shell::make_title`): it wraps as the name does and
    /// is kept when ↩ is pressed or the keyboard leaves.
    fn title_field(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<Entity<TextareaState>> {
        let i = self.shown?;
        let h = self.tabs.get(i)?;
        if let Some((field, _)) = &h.title {
            return Some(field.clone());
        }
        let name = vault::title(&h.path);
        let field = cx.new(|cx| {
            let mut field = TextareaState::new(window, cx).auto_grow(1, crate::shell::TITLE_ROWS).soft_wrap(true).submit_on_enter(true).placeholder(t("Untitled").to_string());
            field.set_split_runs(Some(Rc::new(crate::fonts::split_for_fields)));
            field.set_value(name, window, cx);
            field
        });
        let sub = cx.subscribe_in(&field, window, |this, field, ev: &InputEvent, window, cx| match ev {
            InputEvent::PressEnter { .. } => {
                this.keep_title(field, window, cx);
                if this.held().is_some_and(|h| !h.refused) {
                    this.caret = true;
                    this.focus_in(window, cx);
                }
                cx.notify();
            }
            InputEvent::Blur => this.keep_title(field, window, cx),
            InputEvent::Change => {
                if let Some(h) = this.tabs.iter_mut().find(|h| h.refused && h.title.as_ref().is_some_and(|(f, _)| f == field)) {
                    h.refused = false;
                    cx.notify();
                }
            }
            _ => {}
        });
        self.tabs[i].title = Some((field.clone(), sub));
        Some(field)
    }

    /// The name in a tab's field goes to the file, as the main window's
    /// (`Shell::keep_title_at`): the note written first, then renamed, and
    /// everything that knows it by its path follows, here and in the main
    /// window. A line break is a space; a name the file cannot have leaves the
    /// file as it was, and stays in the field to be mended.
    fn keep_name(&mut self, i: usize, cx: &mut Context<Self>) {
        let Some(h) = self.tabs.get(i) else { return };
        let Some(field) = h.title.as_ref().map(|(f, _)| f.clone()) else { return };
        let name = crate::shell::one_line(&field.read(cx).value());
        let path = h.path.clone();
        if name.is_empty() || name == vault::title(&path) {
            return;
        }
        let done = self.rename_entry(&path, &name, cx);
        // By its field: its path is another by now.
        if let Some(h) = self.tabs.iter_mut().find(|h| h.title.as_ref().is_some_and(|(f, _)| *f == field)) {
            h.refused = done.is_err();
        }
        if let Err(e) = done {
            self.say(crate::shell::name_refused(&path, &name, &e), cx);
        }
    }

    /// A note, a folder or a file takes a new name, and every link to it with
    /// it (`shell::links`), what is open here written first, since any note may
    /// have one; and whatever knows it by its path follows.
    fn rename_entry(&mut self, path: &Path, name: &str, cx: &mut Context<Self>) -> std::io::Result<()> {
        self.save(cx);
        let asset = !path.is_dir() && !vault::is_note(path);
        let to = if asset { vault::asset_renamed(path, name) } else { vault::renamed(path, name) }?;
        if to != path {
            let moves = [(path.to_path_buf(), to)];
            crate::shell::links::carry(&moves, self.browse.vault.as_deref(), self.main_busy, cx)?;
            crate::file_undo::record(crate::file_undo::Kind::Renamed, moves.to_vec(), cx);
            self.follow_moves(&moves, cx);
        }
        Ok(())
    }

    /// A failure said over the note for a few seconds, as the main window says it.
    fn say(&mut self, words: String, cx: &mut Context<Self>) {
        self.notice_of(crate::sys::why(words), None, cx);
    }

    /// What was put in the trash, with Undo beside it.
    fn say_gone(&mut self, moves: Vec<(PathBuf, PathBuf)>, cx: &mut Context<Self>) {
        self.notice_of(crate::file_undo::gone_words(&moves), Some(moves), cx);
    }

    fn notice_of(&mut self, words: String, undo: Option<Vec<(PathBuf, PathBuf)>>, cx: &mut Context<Self>) {
        let notice = Notice { words: words.into(), at: Instant::now(), undo };
        self.last_notice = Some(notice.clone());
        self.notice = Some(notice);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(crate::shell::NOTICE_FOR).await;
            let _ = this.update(cx, |n, cx| {
                if n.notice.as_ref().is_some_and(|n| n.at.elapsed() >= crate::shell::NOTICE_FOR) {
                    n.notice = None;
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    /// The notice hung over the note's top, in and out as the main window's.
    fn render_notice(&self, theme: &gpui_component::Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let moving = self.motion.amount("notice", self.notice.is_some(), cx);
        let Notice { words, undo, .. } = self.notice.clone().or_else(|| moving.and_then(|_| self.last_notice.clone()))?;
        let pill = h_flex()
            .id("menu-note-notice")
            .occlude()
            .h(px(30.))
            .max_w(relative(0.9))
            .flex_shrink_0()
            .items_center()
            .px(px(14.))
            .rounded_full()
            .bg(theme.popover)
            .border_1()
            .border_color(theme.border)
            .shadow(crate::widgets::float_shadow(theme))
            .text_size(px(hand(12.5)))
            .text_color(if undo.is_some() { theme.muted_foreground } else { theme.danger })
            .when(undo.is_some(), |d| d.gap(px(7.)).child(Icon::default().path("icons/trash.svg").with_size(px(hand(14.))).flex_shrink_0().text_color(theme.muted_foreground)))
            .child(div().min_w_0().truncate().child(words))
            .when(undo.is_some(), |d| {
                d.h(px(36.)).pr(px(6.)).child(small_pill("menu-note-undo", "icons/arrow-back-up.svg", t("Undo"), Press::Quiet, false, theme).ml(px(5.)).on_click(cx.listener(|this, _, window, cx| {
                    swallow_click(window, cx);
                    this.notice = None;
                    this.files_step(false, cx);
                })))
            });
        let k = moving.unwrap_or(1.);
        Some(div().absolute().top(px(8.)).left_0().right_0().flex().justify_center().opacity(k).child(pill).children(moving.map(|_| crate::widgets::next_frame())).into_any_element())
    }

    /// The field found by what it is, never by the tab showing, which may
    /// be another by the time the keyboard has left it; then it shows the
    /// file's name, the new one or the one kept.
    fn keep_title(&mut self, field: &Entity<TextareaState>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(i) = self.tabs.iter().position(|h| h.title.as_ref().is_some_and(|(f, _)| f == field)) else { return };
        self.keep_name(i, cx);
        let Some(h) = self.tabs.iter().find(|h| h.title.as_ref().is_some_and(|(f, _)| f == field)).filter(|h| !h.refused) else { return };
        let name = vault::title(&h.path);
        if field.read(cx).value() != name {
            field.update(cx, |f, cx| f.set_value(name, window, cx));
        }
    }

    /// Esc in the name: what was typed goes, and the keyboard with it.
    fn drop_title(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((field, path)) = self.held().and_then(|h| h.title.as_ref().map(|(f, _)| (f.clone(), h.path.clone()))) {
            field.update(cx, |f, cx| f.set_value(vault::title(&path), window, cx));
        }
        if let Some(i) = self.shown {
            self.tabs[i].refused = false;
        }
        self.focus_in(window, cx);
        cx.notify();
    }

    /// Notes renamed or moved, here or in the main window: a tab's editor
    /// told where its note is now and its folder watched there, its name
    /// drawn anew, the tabs closed and the tree followed.
    fn follow_moves(&mut self, moves: &[(PathBuf, PathBuf)], cx: &mut Context<Self>) {
        let mut any = false;
        for i in 0..self.tabs.len() {
            let to = vault::moved_path(&self.tabs[i].path, moves);
            if to == self.tabs[i].path {
                continue;
            }
            any = true;
            let root = vault_of(&to);
            self.tabs[i].note.moved(to.clone(), root, cx);
            let h = &mut self.tabs[i];
            h.path = to;
            h.title = None;
        }
        for p in self.closed.iter_mut().chain(self.left.iter_mut()).chain(self.gone.iter_mut().map(|(p, _, _)| p)) {
            *p = vault::moved_path(p, moves);
        }
        self.browse.open = self.browse.open.iter().map(|f| vault::moved_path(f, moves)).collect();
        if let Some(n) = self.browse.naming.as_mut() {
            n.of = vault::moved_path(&n.of, moves);
        }
        self.landing.follow(moves);
        // The vault shown, renamed, is shown where it went.
        if let Some(v) = self.browse.vault.clone() {
            let to = vault::moved_path(&v, moves);
            if to != v {
                self.browse.vault = Some(to.clone());
                self.browse.tree = None;
                let mut ui = UiState::load();
                ui.menu_vault = Some(to);
                ui.save_later();
            }
        }
        if any {
            self.remember();
            self.rewatch(cx);
        }
        self.read_tree(cx);
        cx.notify();
    }

    pub(crate) fn set_look(&mut self, look: Look, cx: &mut Context<Self>) {
        let look = smaller(look);
        self.look = look.clone();
        for h in &self.tabs {
            h.note.set_look(&look, cx);
        }
    }

    // -- the tree --------------------------------------------------------------

    /// The tree as the window opens: the vault that holds the note, else
    /// the one shown last, else the main window's; read again, and the
    /// note's folders open.
    fn refresh_tree(&mut self, cx: &mut Context<Self>) {
        // A vault deleted or made in Finder meanwhile is in the lists now,
        // and the one shown, gone, is let go.
        crate::shell::library::forget_vaults();
        if let Some(root) = self.browse.vault.clone().filter(|v| !v.is_dir()) {
            self.vault_going(&root, false, cx);
        }
        let vaults = known_vaults();
        let held = self.path().and_then(|p| vaults.iter().filter(|v| p.starts_with(v)).max_by_key(|v| v.components().count()).cloned());
        let shown = self.browse.vault.clone().filter(|v| vaults.contains(v));
        let ui = UiState::load();
        let last = ui.menu_vault.clone().filter(|v| vaults.contains(v));
        // The main window's, as it remembers it: the first in the list was
        // a stranger's choice, and the vault shown first is the person's.
        let main = ui.vault.clone().filter(|v| vaults.contains(v));
        let vault = held.or(shown).or(last).or(main).or_else(|| vaults.first().cloned());
        if let (Some(root), Some(path)) = (vault.as_ref(), self.path().map(Path::to_path_buf)) {
            let mut up = path.parent();
            while let Some(d) = up.filter(|d| d.starts_with(root) && *d != root.as_path()) {
                self.browse.open.insert(d.to_path_buf());
                up = d.parent();
            }
        }
        self.set_vault(vault, cx);
        self.with_window(|this, window, cx| this.focus_in(window, cx), cx);
    }

    /// Another vault on the notes page, kept for the next time.
    fn set_vault(&mut self, vault: Option<PathBuf>, cx: &mut Context<Self>) {
        self.finish_naming(false, cx);
        if self.browse.vault != vault {
            self.browse.tree = None;
            self.browse.scroll.set_offset(point(px(0.), px(0.)));
            self.landing = Default::default();
        }
        self.browse.vault = vault.clone();
        if let Some(v) = vault.filter(|v| !making::is_aside(v)) {
            let mut ui = UiState::load();
            ui.menu_vault = Some(v);
            ui.save_later();
        }
        self.read_tree(cx);
        cx.notify();
    }

    /// The vault's tree, read off the window's thread.
    fn read_tree(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.browse.vault.clone() else { return };
        crate::folder_look::ensure(&root, cx);
        let read = cx.background_spawn(async move { vault::tree(&root) });
        cx.spawn(async move |this, cx| {
            let tree = read.await;
            let _ = this.update(cx, |this, cx| {
                if this.browse.vault.as_deref() == Some(tree.path.as_path()) {
                    let made = this.making.as_ref().filter(|m| m.kind != Kind::Vault);
                    this.browse.tree = Some(Rc::new(match made {
                        Some(m) => making::with_made(tree, &m.path, m.kind == Kind::Folder),
                        None => tree,
                    }));
                    this.landing.tree_changed();
                    this.read_notes(cx);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// A note chosen in the tree: its tab shown, made if it has none.
    fn pick_note(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.caret = false;
        self.open_tab(path, cx);
    }

    // -- the files' keys ------------------------------------------------------

    /// ⌘⌫ with the keyboard in no words: the file chosen goes to the
    /// trash, held so ⌘Z puts it back (`file_undo`). The main window does
    /// it while it is open, its own tab of the note written and closed.
    fn trash_chosen(&mut self, cx: &mut Context<Self>) {
        let Some(path) = self.chosen().map(Path::to_path_buf) else { return };
        let me = cx.entity().downgrade();
        let does = move |s: &mut Shell, window: &mut Window, cx: &mut Context<Shell>| {
            // Said here, where it was asked.
            if let Some(moves) = s.take_out(vec![path.clone()], window, cx) {
                cx.defer(move |cx| drop(me.update(cx, |n, cx| n.say_gone(moves, cx))));
            }
        };
        if main_window(does, cx) {
            return;
        }
        let Some(path) = self.chosen().map(Path::to_path_buf) else { return };
        let paths = [path];
        self.let_go(&paths, cx);
        let (straight, failed) = crate::file_undo::remove(&paths, cx);
        if let Some(why) = failed {
            self.say(tf("It was not moved to the trash: {why}", &[("why", &why.to_string())]), cx);
        } else if straight > 0 {
            self.say(t("It went straight to the Trash, and cannot be taken back from here.").to_string(), cx);
        } else if let Some((_, moves)) = crate::file_undo::next(false, cx) {
            self.say_gone(crate::file_undo::back(&moves), cx);
        }
        self.read_tree(cx);
        cx.notify();
    }

    /// ⌘Z and ⌘⇧Z with the keyboard in no words: the last thing done to
    /// the files is taken back, or the last taken back done again
    /// (`Shell::files_step`). The main window does it while it is open,
    /// since a move's links are written through its editors; shut, the
    /// step is run on the disk.
    fn files_step(&mut self, again: bool, cx: &mut Context<Self>) {
        use crate::file_undo::{self, Kind};
        if main_window(move |s, window, cx| s.files_step(again, window, cx), cx) {
            return;
        }
        let Some((kind, moves)) = file_undo::next(again, cx) else { return };
        let leaving: Vec<PathBuf> = moves.iter().filter(|(_, to)| file_undo::held(to, cx)).map(|(from, _)| from.clone()).collect();
        self.let_go(&leaving, cx);
        let Some(op) = file_undo::take(again, cx) else { return };
        let ran = match kind {
            Kind::Removed => file_undo::run_removal(&moves, cx),
            _ => file_undo::run_on_disk(&moves, self.browse.vault.as_deref(), cx),
        };
        file_undo::settle(op, again, ran.is_ok(), cx);
        match ran {
            Ok(()) if kind == Kind::Removed => {
                let here: Vec<PathBuf> = moves.iter().filter(|(_, to)| !file_undo::held(to, cx)).map(|(_, to)| to.clone()).collect();
                self.came_back(&here, cx);
            }
            Ok(()) => self.follow_moves(&moves, cx),
            Err(e) => self.say(e.to_string(), cx),
        }
        self.read_tree(cx);
        cx.notify();
    }

    /// The tabs of what is on its way out of the vault, written and
    /// closed, and kept in mind to open again with it.
    fn let_go(&mut self, paths: &[PathBuf], cx: &mut Context<Self>) {
        let under = |p: &Path| paths.iter().any(|g| p.starts_with(g));
        let was = self.path().map(Path::to_path_buf);
        let going: Vec<(usize, PathBuf)> = self.tabs.iter().map(|h| h.path.clone()).enumerate().filter(|(_, p)| under(p)).collect();
        for (ix, p) in going {
            self.gone.retain(|(g, _, _)| *g != p);
            self.gone.push((p.clone(), was.as_ref() == Some(&p), ix));
            if let Some(i) = self.tab_of(&p) {
                self.close_tab(i, cx);
            }
        }
        let extra = self.gone.len().saturating_sub(100);
        self.gone.drain(..extra);
        if self.left.as_deref().is_some_and(under) {
            self.left = None;
        }
        self.closed.retain(|p| !under(p));
    }

    /// What ⌘Z brought back: a note that was open as it left is open
    /// again, the one that showing; with no tab, the note that came back
    /// is the file chosen.
    fn came_back(&mut self, here: &[PathBuf], cx: &mut Context<Self>) {
        let (mut open, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut self.gone).into_iter().partition(|(p, _, _)| here.iter().any(|h| p.starts_with(h)));
        self.gone = rest;
        let shown = open.iter().find(|(_, shown, _)| *shown).map(|(p, _, _)| p.clone()).or_else(|| self.path().map(Path::to_path_buf));
        self.caret = false;
        // Each back in its place in the row, the leftmost first.
        open.sort_by_key(|(_, _, ix)| *ix);
        let mut last = None;
        for (p, _, ix) in open {
            if !p.is_file() {
                continue;
            }
            self.open_tab(p.clone(), cx);
            if let Some(at) = self.tab_of(&p) {
                let tab = self.tabs.remove(at);
                self.tabs.insert(ix.min(self.tabs.len()), tab);
            }
            last = Some(p);
        }
        // The tabs have changed places: the one showing is found by its
        // note again.
        if let Some(i) = shown.or(last).and_then(|p| self.tab_of(&p)) {
            self.show_tab(i, cx);
        }
        if self.shown.is_none() {
            self.left = here.iter().find(|p| vault::is_note(p) && p.is_file()).cloned();
        }
        self.read_tree(cx);
        cx.notify();
    }

    /// ⌘N, and the landing page's New Note: a note in the folder of the note
    /// showing, else at the vault's top, named in the tree.
    fn new_note(&mut self, cx: &mut Context<Self>) {
        let Some(dir) = self.new_dir() else { return };
        self.tree_for = !self.tree_open;
        if self.tree_for {
            self.toggle_tree(cx);
        }
        self.start_note(dir, cx);
    }

    /// ⌘⇧N, and the landing page's New Folder: in the same place, named in the
    /// tree.
    fn new_folder(&mut self, cx: &mut Context<Self>) {
        let Some(dir) = self.new_dir() else { return };
        self.tree_for = !self.tree_open;
        if self.tree_for {
            self.toggle_tree(cx);
        }
        self.start_folder(dir, cx);
    }

    /// The folder a new note or folder goes in: the note showing's, the one
    /// the landing page shows, else the vault.
    fn new_dir(&self) -> Option<PathBuf> {
        let root = self.browse.vault.clone()?;
        let page = self.landing.folder().filter(|d| self.path().is_none() && d.is_dir());
        Some(self.path().and_then(Path::parent).map(Path::to_path_buf).or(page).filter(|d| d.starts_with(&root)).unwrap_or(root))
    }

    /// The tree shut or opened beside the note, from as far as a slide
    /// still running had got, so a second press turns it back without a
    /// jump (`Shell::toggle_sidebar`). Kept for the next time.
    fn toggle_tree(&mut self, cx: &mut Context<Self>) {
        let from = self.tree_t();
        self.tree_open = !self.tree_open;
        self.tree_anim = Some(Glide::going(from, if self.tree_open { 1. } else { 0. }, SLIDE));
        if !self.tree_open && self.browse.naming.is_some() {
            self.finish_naming(false, cx);
            self.with_window(|this, window, cx| this.focus_in(window, cx), cx);
        }
        let mut ui = UiState::load();
        ui.menu_tree = Some(self.tree_open);
        ui.save_later();
        cx.notify();
    }

    /// How much of the tree is beside the note, 0 to 1, eased.
    fn tree_t(&self) -> f32 {
        let to = if self.tree_open { 1. } else { 0. };
        self.tree_anim.filter(|g| !g.done()).map_or(to, |g| g.now())
    }

    fn toggle_folder(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        self.finish_naming(false, cx);
        if !self.browse.open.remove(&path) {
            self.browse.open.insert(path);
        }
        self.with_window(|this, window, cx| this.focus_in(window, cx), cx);
        cx.notify();
    }

    /// A new note in `dir`, made at once under the first free "Untitled" and
    /// held, its name chosen in its row to be written over.
    fn start_note(&mut self, dir: PathBuf, cx: &mut Context<Self>) {
        self.make_named(dir, false, cx);
    }

    /// A new folder made and named in the tree, as a note is.
    fn start_folder(&mut self, dir: PathBuf, cx: &mut Context<Self>) {
        self.make_named(dir, true, cx);
    }

    /// Every folder of the tree opened.
    fn expand_all(&mut self, cx: &mut Context<Self>) {
        let mut all = Vec::new();
        if let Some(tree) = &self.browse.tree {
            crate::shell::library::folders_of(tree, &mut all);
        }
        self.browse.open.extend(all);
        cx.notify();
    }

    /// The tree's folders all shut, as the sidebar's Collapse All Folders.
    fn collapse_all(&mut self, cx: &mut Context<Self>) {
        self.browse.open.clear();
        cx.notify();
    }

    /// A note or a folder begun in `dir`, its row in sight and its name being
    /// written there. The note opens once it has it.
    fn make_named(&mut self, mut dir: PathBuf, folder: bool, cx: &mut Context<Self>) {
        // A name still being written is kept, and it may be the folder's.
        let was = self.browse.naming.as_ref().and_then(|n| Some((n.of.clone(), dir.strip_prefix(&n.of).ok()?.to_path_buf(), n.input.read(cx).value().trim().to_string())));
        self.finish_naming(false, cx);
        if let Some((of, inside, name)) = was.filter(|_| !dir.is_dir()) {
            dir = of.with_file_name(vault::as_name(&name).unwrap_or(name)).join(inside);
        }
        let name = vault::free_stem(&dir, t(if folder { "New folder" } else { "Untitled" }), folder);
        let path = dir.join(if folder { name } else { format!("{name}.md") });
        let (open, tree) = (self.browse.open.clone(), std::mem::take(&mut self.tree_for));
        if let Some(root) = self.browse.vault.clone() {
            let mut up = Some(dir.as_path());
            while let Some(d) = up.filter(|d| d.starts_with(&root) && *d != root.as_path()) {
                self.browse.open.insert(d.to_path_buf());
                up = d.parent();
            }
            // Read here, since the name's row takes the keyboard at once.
            self.browse.tree = Some(Rc::new(making::with_made(vault::tree(&root), &path, folder)));
        }
        let kind = if folder { Kind::Folder } else { Kind::Note };
        self.name(path.clone(), NamedAt::Row, cx);
        self.making = Some(Making { kind, path, vault: None, open, tree });
    }

    /// A vault's Rename, from its menu: its name written where the menu was
    /// opened, in the tree's band or in the switch at its foot, the tree
    /// opened for it.
    fn rename_vault(&mut self, root: PathBuf, cx: &mut Context<Self>) {
        if !self.tree_open && self.vault_named_at != NamedAt::List {
            self.toggle_tree(cx);
        }
        self.name(root, self.vault_named_at, cx);
    }

    /// New Vault…: shown by the first free "Notes" with nothing in it, its name
    /// chosen in the switch to be written over. It is made in the container once
    /// it has it.
    fn start_vault(&mut self, cx: &mut Context<Self>) {
        let Some(container) = crate::shell::library::container_now() else { return };
        self.menus.close(cx);
        self.finish_naming(false, cx);
        crate::shell::library::forget_vaults();
        let path = container.join(vault::free_stem(&container, t("Notes"), true));
        let root = making::aside().join("menu").join(path.file_name().unwrap_or_default());
        if let Err(e) = std::fs::create_dir_all(&root) {
            return self.say(tf("The vault was not made: {why}", &[("why", &e)]), cx);
        }
        let (was, open, tree) = (self.browse.vault.clone(), self.browse.open.clone(), !self.tree_open);
        self.set_vault(Some(root.clone()), cx);
        if tree {
            self.toggle_tree(cx);
        }
        self.name(root, NamedAt::Foot, cx);
        self.making = Some(Making { kind: Kind::Vault, path, vault: was, open, tree });
    }

    /// The name of a thing in sight becomes a field there, all of it chosen.
    fn name(&mut self, of: PathBuf, at: NamedAt, cx: &mut Context<Self>) {
        self.making = None;
        let folder = of.is_dir() || self.browse.tree.as_ref().is_some_and(|t| t.folders().contains(&of));
        let name = if at == NamedAt::Row && !folder { vault::title(&of) } else { vault_name(&of) };
        self.with_window(move |this, window, cx| {
            let input = cx.new(|cx| InputState::new(window, cx));
            input.update(cx, |i, cx| {
                i.set_value(name, window, cx);
                i.select_all(window, cx);
            });
            let sub = cx.subscribe_in(&input, window, |this, _, ev: &InputEvent, _, cx| match ev {
                InputEvent::PressEnter { .. } => this.finish_naming(true, cx),
                // Left for somewhere else, it is kept, as in the main window.
                InputEvent::Blur => this.finish_naming(false, cx),
                InputEvent::Change => {
                    if let Some(n) = this.browse.naming.as_mut().filter(|n| n.why.is_some()) {
                        n.why = None;
                        cx.notify();
                    }
                }
                _ => {}
            });
            this.browse.naming = Some(Naming { of, at, input, why: None, _sub: sub });
            if at == NamedAt::List {
                this.list_vaults_again(cx);
            }
            this.focus_in(window, cx);
            cx.notify();
        }, cx);
    }

    /// The name in the field kept. `refocus`: ↩, and the keyboard goes back
    /// where it was; a name refused then keeps the field, saying why. Left
    /// for somewhere else, the field goes whatever came of it.
    fn finish_naming(&mut self, refocus: bool, cx: &mut Context<Self>) {
        let Some(mut n) = self.browse.naming.take() else { return };
        let name = n.input.read(cx).value().to_string();
        if let Some(m) = self.making.take() {
            return self.finish_making(m, n, name, refocus, cx);
        }
        let at = n.at;
        let done = if n.at == NamedAt::Row { self.rename_entry(&n.of, &name, cx) } else { self.name_vault(&n.of, &name, cx) };
        if let Err(e) = done {
            let why = crate::shell::name_refused(&n.of, &name, &e);
            if refocus {
                let listed = n.at == NamedAt::List;
                n.why = Some(why.into());
                self.browse.naming = Some(n);
                if listed {
                    self.list_vaults_again(cx);
                }
            } else {
                self.say(why, cx);
            }
        }
        if self.browse.naming.is_none() && at == NamedAt::List && self.menus.lists("vaults") {
            self.list_vaults_again(cx);
        }
        if refocus {
            self.leave_name(cx);
        }
        cx.notify();
    }

    /// What was being made has its name: it is made, and a note opened to be
    /// written in, with ↩. Left for somewhere else it is made by the name in the
    /// field, and one it cannot have is said.
    fn finish_making(&mut self, m: Making, mut n: Naming, name: String, refocus: bool, cx: &mut Context<Self>) {
        let name = crate::shell::one_line(&name);
        let offered = if m.kind == Kind::Note { vault::title(&m.path) } else { vault_name(&m.path) };
        let name = if name.is_empty() && !refocus { offered } else { name };
        let dir = m.path.parent().map(Path::to_path_buf).unwrap_or_default();
        let made = match m.kind {
            Kind::Vault => vault::as_name(&name).and_then(|n| if dir.join(n).exists() { Err(std::io::ErrorKind::AlreadyExists.into()) } else { vault::new_vault(&dir, &name) }),
            _ => vault::create(&dir, &name, m.kind == Kind::Folder),
        };
        match made {
            Ok(made) => {
                if m.kind == Kind::Vault {
                    crate::shell::library::forget_vaults();
                    let _ = std::fs::remove_dir_all(making::aside().join("menu"));
                    self.set_vault(Some(made.clone()), cx);
                } else {
                    if m.kind == Kind::Folder {
                        self.browse.open.insert(made.clone());
                    }
                    self.read_tree_now();
                }
                if refocus && m.kind == Kind::Note {
                    self.caret = true;
                    self.open_tab(made, cx);
                }
            }
            Err(e) => {
                let why = crate::shell::name_refused(if m.kind == Kind::Note { &m.path } else { &dir }, &name, &e);
                if refocus {
                    n.why = Some(why.into());
                    self.browse.naming = Some(n);
                    self.making = Some(m);
                } else {
                    self.say(why, cx);
                    self.drop_making(m, cx);
                }
            }
        }
        if refocus {
            self.leave_name(cx);
        }
        cx.notify();
    }

    /// Nothing was made: the tree is as it was.
    fn drop_making(&mut self, m: Making, cx: &mut Context<Self>) {
        if m.kind == Kind::Vault {
            self.set_vault(m.vault, cx);
            let _ = std::fs::remove_dir_all(making::aside().join("menu"));
        } else {
            self.read_tree_now();
        }
        self.browse.open = m.open;
        if m.tree && self.tree_open {
            self.toggle_tree(cx);
        }
    }

    /// The tree as the disk has it, before the next frame.
    fn read_tree_now(&mut self) {
        if let Some(root) = &self.browse.vault {
            self.browse.tree = Some(Rc::new(vault::tree(root)));
            self.landing.tree_changed();
        }
    }

    /// The keyboard from a name to where it was, or into the words of a note
    /// just made, which is to be written in.
    fn leave_name(&mut self, cx: &mut Context<Self>) {
        self.with_window(|this, window, cx| this.focus_in(window, cx), cx);
    }

    /// A vault's new name given. The vault the main window shows is
    /// renamed there, which re-watches it, tells this note and says what
    /// it refuses; another is renamed here, and what remembers it follows
    /// (`library::vault_renamed`).
    fn name_vault(&mut self, old: &Path, name: &str, cx: &mut Context<Self>) -> std::io::Result<()> {
        if main_shell(cx).is_some_and(|s| s.read(cx).vault_root() == Some(old)) {
            let name = name.to_string();
            main_window(move |s, window, cx| { s.rename_vault(&name, window, cx); }, cx);
            return Ok(());
        }
        let new = vault::rename(old, name)?;
        if new != old {
            crate::shell::library::vault_renamed(old, &new, cx);
        }
        Ok(())
    }

    /// A folder's menu: what is made in it, and its icon and color.
    fn show_folder_menu(&mut self, folder: PathBuf, at: Point<Pixels>, cx: &mut Context<Self>) {
        let cover = crate::folder_look::cover_choice(self.browse.vault.as_deref(), &folder, cx);
        self.pressed = Some(folder);
        let items = vec![Entry::choice("new-note", "icons/file-plus.svg", t("New Note")), Entry::choice("new-folder", "icons/folder-plus.svg", t("New Folder")), Entry::choice("folder-look", "icons/palette.svg", t("Icon and Color…")), cover];
        self.menus.show("folder", at, items);
        cx.notify();
    }

    /// A vault's menu (`library::vault_menu`), the main window's, at the
    /// pointer: from the band or the switch, where its Rename is written.
    fn show_vault_menu(&mut self, root: PathBuf, named: NamedAt, at: Point<Pixels>, cx: &mut Context<Self>) {
        self.vault_named_at = named;
        self.pressed = Some(root);
        let entries = crate::shell::library::vault_menu(self.pressed.as_deref());
        match self.pressed.as_deref().filter(|_| named == NamedAt::List) {
            Some(root) => self.menus.show_over(&root.to_string_lossy(), "vault", at, entries),
            None => self.menus.show("vault", at, entries),
        }
        cx.notify();
    }

    /// Delete answered: the vault's tabs here written and closed, the main
    /// window's let go of it, then the vault to the system's trash whole
    /// (`library::trash_vault`), and where it went said over the note.
    fn delete_vault(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.delete_ask.take() else { return };
        self.vault_going(&root, true, cx);
        let main = main_shell(cx).filter(|s| s.read(cx).vault_root() == Some(root.as_path()));
        let handle = cx.try_global::<crate::MainShell>().map(|m| m.1);
        cx.spawn(async move |this, cx| {
            // Outside any update, so the main window can be asked.
            if let (Some(shell), Some(handle)) = (main, handle) {
                let _ = cx.update_window(handle, |_, window, cx| shell.update(cx, |s, cx| s.let_vault_go(window, cx)));
            }
            let gone = crate::shell::library::trash_vault(&root);
            // The main window's lists, read again at its next frame.
            let _ = cx.update(|cx| {
                if let Some(shell) = main_shell(cx) {
                    shell.update(cx, |_, cx| cx.notify());
                }
            });
            let _ = this.update(cx, |n, cx| {
                let name = vault_name(&root);
                match gone {
                    Ok(()) => n.say(tf("{name} is in the Trash.", &[("name", &name)]), cx),
                    Err(why) => n.say(tf("It was not moved to the trash: {why}", &[("why", &why)]), cx),
                }
            });
        })
        .detach();
        self.with_window(|this, window, cx| this.focus_in(window, cx), cx);
        cx.notify();
    }

    /// A vault on its way out, deleted here or in the main window
    /// (`write`: its notes written first), or found gone from the disk
    /// (nothing written, since a write has nowhere to go): its tabs close,
    /// it is forgotten, and the tree shows the vaults' list while it was
    /// the one shown.
    fn vault_going(&mut self, root: &Path, write: bool, cx: &mut Context<Self>) {
        for i in (0..self.tabs.len()).rev() {
            if self.tabs[i].path.starts_with(root) {
                if !write {
                    self.tabs[i].note.no_changes(cx);
                }
                self.close_tab(i, cx);
            }
        }
        self.closed.retain(|p| !p.starts_with(root));
        self.gone.retain(|(p, _, _)| !p.starts_with(root));
        if self.left.as_deref().is_some_and(|p| p.starts_with(root)) {
            self.left = None;
        }
        if self.browse.naming.as_ref().is_some_and(|n| n.of.starts_with(root)) {
            self.browse.naming = None;
        }
        crate::shell::library::forget_vaults();
        if self.browse.vault.as_deref() == Some(root) {
            // Another in its place while the container has one, as the main
            // window's.
            let next = known_vaults().into_iter().find(|v| v != root);
            if next.is_none() {
                let mut ui = UiState::load();
                ui.menu_vault = None;
                ui.save_later();
            }
            self.set_vault(next, cx);
        }
        cx.notify();
    }

    fn cancel_naming(&mut self, cx: &mut Context<Self>) {
        if let Some(n) = self.browse.naming.take() {
            if n.at == NamedAt::List && self.menus.lists("vaults") {
                self.list_vaults_again(cx);
            }
            if let Some(m) = self.making.take() {
                self.drop_making(m, cx);
            }
            self.leave_name(cx);
            cx.notify();
        }
    }

    /// The vault's block at the tree's foot: the vaults Onyx knows, rising
    /// from the block, as wide as it, then New Vault…, as
    /// the sidebar's list has it. Onyx's window is the head's own button
    /// at the right.
    fn vault_menu(&mut self, cx: &mut Context<Self>) {
        let b = self.vault_at.get();
        let at = point(b.origin.x, b.origin.y - px(6.));
        self.list_vaults(at, Some(b.size.width), cx);
    }

    /// The list of the vaults, rising from `at` as wide as the switch, or
    /// dropping from it under the page's title.
    fn list_vaults(&mut self, at: Point<Pixels>, above: Option<Pixels>, cx: &mut Context<Self>) {
        self.vaults_from = Some((at, above));
        let entries = self.vault_entries(cx);
        match above {
            Some(wide) => self.menus.show_above("vaults", at, Some(wide), entries),
            None => self.menus.show("vaults", at, entries),
        }
        cx.notify();
    }

    /// The list where it was last, a vault's line now the field its name is
    /// written in.
    fn list_vaults_again(&mut self, cx: &mut Context<Self>) {
        let entries = self.vault_entries(cx);
        if self.menus.say_again("vaults", entries) {
            return cx.notify();
        }
        if let Some((at, above)) = self.vaults_from {
            self.list_vaults(at, above, cx);
        }
    }

    fn vault_entries(&self, cx: &mut Context<Self>) -> Vec<Entry> {
        let shown = self.browse.vault.clone();
        let theme = cx.theme().clone();
        let mut entries: Vec<Entry> = known_vaults()
            .into_iter()
            .map(|v| if let Some(n) = self.browse.naming.as_ref().filter(|n| n.at == NamedAt::List && n.of == v) {
                Entry::Naming { id: v.to_string_lossy().to_string().into(), mark: crate::shell::library::Badge::of(&v, &vault_name(&v), &theme, cx), input: n.input.clone(), refused: n.why.is_some() }
            } else { Entry::Mark { id: v.to_string_lossy().to_string().into(), mark: crate::shell::library::Badge::of(&v, &vault_name(&v), &theme, cx), label: vault_name(&v).into(), place: "".into(), chosen: shown.as_ref() == Some(&v) } })
            .collect();
        if !entries.is_empty() {
            entries.push(Entry::Rule);
        }
        // A vault is made in the container, which is the main window's to choose.
        if crate::shell::library::container_now().is_some() {
            entries.push(Entry::choice("new", "icons/plus.svg", t("New Vault…")));
        }
        entries
    }

    /// A folder's icon and color, chosen on a sheet over the card.
    fn open_folder_look(&mut self, folder: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let Some(root) = self.browse.vault.clone() else { return };
        self.open_look(root, folder, window, cx);
    }

    /// The sheet for a folder of `root`, or for the vault itself when the
    /// two are one: its mark's icon and color.
    fn open_look(&mut self, root: PathBuf, folder: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        // The window is the card and the room for its shadow under it,
        // which the sheet is not to count as its own.
        let picker = cx.new(|cx| crate::folder_look::Picker::new(root, folder, 14., ARROW_H + SHADE, RADIUS - 1., window, cx));
        let sub = cx.subscribe(&picker, |this, _, _: &crate::folder_look::Dismissed, cx| {
            this.folder_look = None;
            this.with_window(|this, window, cx| this.focus_in(window, cx), cx);
            cx.notify();
        });
        self.folder_look = Some((picker, sub));
        cx.notify();
    }

    /// Onyx's main window, for a vault to be opened or made there.
    fn show_onyx(&mut self, cx: &mut Context<Self>) {
        self.close(cx);
        cx.defer(|cx| crate::show_in_main(None, None, cx));
    }

    // -- Onyx's main window -----------------------------------------------------

    /// Open in Onyx: the note in a tab of the main window, made if it is
    /// shut, in the vault that holds it (a vault Onyx has opened, else the
    /// note's own folder). The note is written first, and this window goes.
    /// The note showing in the main window, or with none the main window
    /// itself, and the note in the menu bar put away.
    fn open_in_onyx(&mut self, cx: &mut Context<Self>) {
        let path = self.path().map(Path::to_path_buf);
        if path.is_some() {
            self.save(cx);
        }
        self.close(cx);
        cx.defer(move |cx| crate::show_in_main(path, None, cx));
    }

    /// A wikilink: the note it finds, in a tab here; one it does not find
    /// is the main window's to make or say.
    fn open_note_link(&mut self, name: String, cx: &mut Context<Self>) {
        let Some(from) = self.path().map(Path::to_path_buf) else { return };
        let root = vault_of(&from).unwrap_or_else(|| from.parent().map(Path::to_path_buf).unwrap_or_default());
        match vault::resolve_link(&root, &from, &name).filter(|p| p.is_file() && vault::is_note(p)) {
            Some(path) => self.open_tab(path, cx),
            None => self.open_link_in_onyx(Link::Note(name), cx),
        }
    }

    /// A link to a note or a file of the vault: Onyx's main window opens on
    /// the note's vault and follows it there.
    fn open_link_in_onyx(&mut self, link: Link, cx: &mut Context<Self>) {
        let Some(path) = self.path().map(Path::to_path_buf) else { return };
        self.save(cx);
        self.close(cx);
        cx.defer(move |cx| crate::show_in_main(Some(path), Some(link), cx));
    }

    // -- its menus ----------------------------------------------------------------

    fn menu_pick(&mut self, what: &'static str, id: SharedString, window: &mut Window, cx: &mut Context<Self>) {
        // As in the main window (`Shell::menu_pick`): the list stays for what
        // is done on its own lines.
        if what == crate::menu::ROW {
            return if id.is_empty() { self.cancel_naming(cx) } else { self.show_vault_menu(PathBuf::from(id.as_ref()), NamedAt::List, window.mouse_position(), cx) };
        }
        self.menus.close(cx);
        if what == "vault" && !matches!(id.as_ref(), "rename" | "copy-path") && self.menus.lists("vaults") {
            self.menus.close(cx);
        }
        if what == "folder" {
            if let Some(folder) = self.pressed.take() {
                match id.as_ref() {
                    "new-note" => self.start_note(folder, cx),
                    "new-folder" => self.start_folder(folder, cx),
                    "folder-look" => self.open_folder_look(folder, window, cx),
                    "cover" | "uncover" => {
                        if let Some(root) = self.browse.vault.clone() {
                            crate::folder_look::cover(&root, &folder, id == "cover", cx);
                        }
                    }
                    _ => {}
                }
            }
            return;
        }
        if what == "vault" {
            if let Some(root) = self.pressed.take() {
                match id.as_ref() {
                    "rename" => self.rename_vault(root, cx),
                    "look" => self.open_look(root.clone(), root, window, cx),
                    "copy-path" => cx.write_to_clipboard(ClipboardItem::new_string(root.to_string_lossy().to_string())),
                    "reveal" => crate::sys::reveal(&root),
                    "share-vault" => crate::sys::share_folder(&root, window),
                    "leave" => {
                        self.vault_going(&root, true, cx);
                        crate::shell::library::forget_vault(&root);
                        if let Some(shell) = main_shell(cx).filter(|s| s.read(cx).vault_root() == Some(root.as_path())) {
                            let handle = cx.try_global::<crate::MainShell>().map(|m| m.1);
                            cx.defer(move |cx| {
                                if let Some(handle) = handle {
                                    let _ = handle.update(cx, |_, window, cx| shell.update(cx, |s, cx| s.let_vault_go(window, cx)));
                                }
                            });
                        }
                    }
                    "delete" => {
                        self.delete_ask = Some(root);
                        cx.notify();
                    }
                    _ => {}
                }
            }
            return;
        }
        if what == "vaults" {
            match id.as_ref() {
                "new" => self.start_vault(cx),
                path => self.set_vault(Some(PathBuf::from(path)), cx),
            }
            return;
        }
        self.pressed = None;
        cx.notify();
    }

    // -- drawing --------------------------------------------------------------

    /// The row over the card: the tree's button, the tabs, Open in Onyx,
    /// and the pin at the right edge.
    fn render_head(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let accent = theme.link;
        let hover = theme.muted;
        let pinned = self.pinned;
        let tree = self.tree_open;
        let icon_button = |id: &'static str, icon: &'static str, ink: Hsla, label: SharedString| {
            div()
                .id(id)
                .size(px(HEAD_BUTTON))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(hand(crate::tabs::PILL_RADIUS)))
                .cursor_pointer()
                .lights(id, hover)
                .managed_tooltip(move |window, cx| tip(label.clone(), window, cx))
                .child(Icon::default().path(icon).with_size(px(hand(14.))).text_color(ink))
        };
        let tabs = self.render_tabs(window, cx);
        h_flex()
            .h(px(HEAD_H))
            .flex_shrink_0()
            .px(px(INSET))
            .gap(px(HEAD_GAP))
            .items_center()
            .border_b_1()
            .border_color(theme.border)
            // On while the tree shows, as the pin is while it holds.
            .child(icon_button("menu-note-tree", "icons/panel-left.svg", if tree { accent } else { theme.muted_foreground }, t("Sidebar (⌘⇧B)").into()).when(tree, |d| d.bg(accent.opacity(0.12))).on_click(cx.listener(|this, _, window, cx| {
                swallow_click(window, cx);
                this.toggle_tree(cx);
            })))
            .child(tabs)
            // The note in the main window, or with none the window itself.
            .child(icon_button("menu-note-onyx", "icons/app-window.svg", theme.muted_foreground, t("Open in Onyx (⌘⇧O)").into()).on_click(cx.listener(|this, _, window, cx| {
                swallow_click(window, cx);
                this.open_in_onyx(cx);
            })))
            .child(
                icon_button("menu-note-pin", if pinned { "icons/pin-filled.svg" } else { "icons/pin.svg" }, if pinned { accent } else { theme.muted_foreground }, if pinned { t("Auto-Hide Window (⌘⇧P)").into() } else { t("Pin the Window (⌘⇧P)").into() })
                    .when(pinned, |d| d.bg(accent.opacity(0.12)))
                    .on_click(cx.listener(|this, _, window, cx| {
                        swallow_click(window, cx);
                        this.toggle_pin(cx);
                    })),
            )
            .into_any_element()
    }

    /// The tabs, the main window's row (`tabs.rs`): a pill for each
    /// folder. Its width is figured from the row's
    /// own, as the main window's is, never measured off a frame.
    fn render_tabs(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        // No tab, no row: the landing page's New Note and the tree's plus
        // make a note, and a third did not help.
        if self.tabs.is_empty() {
            return div().flex_1().min_w_0().into_any_element();
        }
        let items: Vec<Item> = self.tabs.iter().map(|h| Item { path: h.path.clone(), title: vault::title(&h.path), gone: false }).collect();
        // The card less its rim and the row's ends, less the three buttons,
        // the tree's, Open in Onyx and the pin, with the gaps between.
        let row = NOTE_W - 2. - 2. * INSET - 3. * (HEAD_BUTTON + HEAD_GAP);
        let shown = self.path().map(Path::to_path_buf);
        let root = self.browse.vault.clone();
        // From the left the row has no margins: the head's gap is all.
        self.tabs_row.sync(row, &items, shown.as_deref(), window, cx);
        if self.tabs_row.moving() {
            window.request_animation_frame();
        }
        self.tabs_row.render(&items, shown.as_deref(), root.as_deref(), None, cx)
    }

    /// When the vault's notes were written, for its page: read while that shows.
    fn read_notes(&mut self, cx: &mut Context<Self>) {
        if let Some(tree) = self.browse.tree.clone().filter(|_| self.tabs.is_empty()) {
            self.faces.get_mut().again();
            self.reads.read(&tree, None, |s| &mut s.reads, cx);
        }
    }

    /// No tab open: the vault's page, the main window's own in the measures of
    /// this card (`shell/contents.rs`), with its notes alone and New Note and
    /// New Folder over its foot. Its title lists the vaults, as the tree's foot does. Its
    /// column is as wide as it is beside the tree whether the tree shows or
    /// not, so nothing on it changes as the tree slides.
    fn render_landing(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        use crate::shell::contents::{Ask, Col, Front, SMALL};
        if let Some(root) = &self.browse.vault {
            crate::folder_look::ensure(root, cx);
        }
        let theme = cx.theme().clone();
        const PILL: f32 = 28.;
        const FOOT: f32 = 12.;
        let page = NOTE_W - 2. - TREE_W * self.tree_t();
        let col = Col::of(NOTE_W - 2. - TREE_W, false, &SMALL).on(page);
        let none = Default::default();
        let this = cx.entity().downgrade();
        let tree = self.browse.tree.clone().filter(|_| self.browse.vault.is_some());
        let container = crate::shell::library::container_now();
        let named = std::cell::Cell::new(None);
        let front = Front {
            key: "note-front",
            tree: tree.as_deref(),
            kept: crate::shell::home::kept_place(self.browse.vault.as_deref(), container.as_deref()),
            read: self.browse.vault.as_deref().and_then(|r| self.reads.of(r)),
            assets: None,
            drawing: None,
            greeting: Some(crate::shell::greeting(&self.user_name)),
            page: &self.landing,
            look: &self.look,
            fig: &self.home_fig,
            s: SMALL,
            shapes: (&none, 0),
            tabs: Default::default(),
            col,
            tall: 0.,
            ground: theme.background,
            round: Corners { bottom_right: px(RADIUS - 1.), bottom_left: px(if TREE_W * self.tree_t() > RADIUS { 0. } else { RADIUS - 1. }), ..Default::default() },
            foot: FOOT + PILL,
            fade: FOOT + PILL + 20.,
            pressed: self.pressed.clone().filter(|_| self.menus.open.is_some()),
            stands: None,
            coming: None,
            naming: Default::default(),
            faces: Some(&self.faces),
            covers: self.browse.vault.as_deref().map(|r| crate::folder_look::Covers::of(r, cx)).unwrap_or_default(),
            tools: 0.,
            gives: 1.,
            drags: None,
            title_at: self.title_at.clone(),
            named: &named,
            scrollers: &self.scrollers,
            swiped: &Default::default(),
            list: std::cell::Cell::new("in"),
            view: cx.entity_id(),
            on: Rc::new(move |ask, _, cx| {
                let _ = this.update(cx, |s, cx| {
                    match ask {
                        Ask::Open(path) => s.pick_note(path, cx),
                        Ask::Go(to) => s.landing.go(to),
                        Ask::Back => s.landing.go(s.landing.up()),
                        Ask::Vaults => s.title_menu(cx),
                        Ask::VaultMenu(at) => {
                            if let Some(root) = s.browse.vault.clone() {
                                s.show_vault_menu(root, NamedAt::Foot, at, cx);
                            }
                        }
                        // As in the tree, only a folder has a menu here.
                        Ask::Menu(path, at) if path.is_dir() => s.show_folder_menu(path, at, cx),
                        Ask::Menu(..) | Ask::Fold(_) | Ask::View | Ask::Moved(..) | Ask::Brought(..) => {}
                    }
                    cx.notify();
                });
            }),
        };
        // Before a vault, what to do first: the container is the main
        // window's to choose, and a vault is made here.
        if self.browse.vault.is_none() {
            let contained = container.is_some();
            let (words, icon, label) = if contained { (t("Create a vault to start."), "icons/plus.svg", t("New Vault…")) } else { (t("Choose a container to start."), "icons/app-window.svg", t("Open Onyx")) };
            let go = choice_pill("menu-home-first", icon, label.to_string(), Press::Primary, false, &theme).h(px(hand(32.))).px(px(14.)).gap(px(8.)).text_size(px(hand(13.))).on_click(cx.listener(move |this, _, window, cx| {
                swallow_click(window, cx);
                if !contained {
                    return this.show_onyx(cx);
                }
                if !this.tree_open {
                    this.toggle_tree(cx);
                }
                this.start_vault(cx);
            }));
            return front.before(words, go, cx);
        }
        let page = front.render(window, cx);
        contents::read_faces(&self.faces, self.browse.vault.as_deref(), || None, |s: &mut Self| s.faces.get_mut(), cx);
        // The main window's plate, smaller.
        let new = make_plate(PILL, &theme)
            .occlude()
            .child(make_half("menu-home-note", "icons/file-plus.svg", true, (36., PILL), 15., &theme).managed_tooltip(|window, cx| tip(t("New Note (⌘N)"), window, cx)).on_click(cx.listener(|this, _, window, cx| {
                swallow_click(window, cx);
                this.new_note(cx);
            })))
            .child(make_half("menu-home-folder", "icons/folder-plus.svg", false, (36., PILL), 15., &theme).managed_tooltip(|window, cx| tip(t("New Folder (⌘⇧N)"), window, cx)).on_click(cx.listener(|this, _, window, cx| {
                swallow_click(window, cx);
                this.new_folder(cx);
            })));
        div().flex_1().min_w_0().h_full().relative().child(page).child(div().absolute().bottom(px(FOOT)).right(px(col.page - col.left - col.wide)).child(new)).into_any_element()
    }

    /// The vaults' list, from the page's title: under it, and put away by a
    /// second press.
    fn title_menu(&mut self, cx: &mut Context<Self>) {
        if self.menus.lists("vaults") {
            self.menus.close(cx);
            return cx.notify();
        }
        let b = self.title_at.get();
        self.list_vaults(point(b.left(), b.bottom() + px(4.)), None, cx);
    }

    /// The vault's switch (`library::vault_switch`) at the tree's foot, as
    /// the sidebar has it under its card: its press lists the vaults Onyx
    /// knows over it, as wide as it, and a press while they show puts them
    /// away. With no vault, nothing.
    fn render_tree_foot(&self, ground: Hsla, cx: &mut Context<Self>) -> Option<AnyElement> {
        use crate::shell::library::{block_grounds, vault_switch};
        let theme = cx.theme().clone();
        let root = self.browse.vault.clone()?;
        let name = vault_name(&root);
        let field = self.naming_field(&root, NamedAt::Foot, hand(12.5), &theme);
        let listed = self.menus.lists("vaults");
        let place = self.vault_at.clone();
        Some(
            vault_switch("menu-note-vault", &root, &name, field, block_grounds(ground, &theme).0, listed, &theme, cx)
                .mx(px(INSET))
                .mt(px(4.))
                .mb(px(6.))
                .on_mouse_down(MouseButton::Right, cx.listener({
                    let root = root.clone();
                    move |this, ev: &MouseDownEvent, window, cx| {
                        swallow_click(window, cx);
                        this.show_vault_menu(root.clone(), NamedAt::Foot, ev.position, cx);
                    }
                }))
                .on_click(cx.listener(|this, _, window, cx| {
                    swallow_click(window, cx);
                    if this.menus.lists("vaults") {
                        this.menus.close(cx);
                        cx.notify();
                    } else {
                        this.vault_menu(cx);
                    }
                }))
                .child(canvas(move |b, _, _| place.set(b), |_, _, _, _| ()).absolute().top_0().left_0().size_full())
                .into_any_element(),
        )
    }

    /// The field over a name `at` a place while it is written there, the
    /// main window's (`Shell::field_in_place`): its outline is the danger's
    /// while a name is refused. Esc is the card's own.
    fn naming_field(&self, of: &Path, at: NamedAt, size: f32, theme: &gpui_component::Theme) -> Option<AnyElement> {
        let n = self.browse.naming.as_ref().filter(|n| n.at == at && n.of == of)?;
        let rim = if n.why.is_some() { theme.danger } else { theme.primary };
        Some(
            crate::widgets::name_field(Input::new(&n.input), size, rim, theme)
                .id("menu-note-name")
                .cursor_text()
                .on_action(|_: &gpui_component::input::Enter, _, _| {})
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
                .on_click(|_, window, cx| swallow_click(window, cx))
                .into_any_element(),
        )
    }

    /// A container with no vault in it yet, as the sidebar's card has it
    /// (`Shell::render_place_card`): the vaults' title with New Vault….
    fn render_vault_list(&self, cx: &mut Context<Self>) -> AnyElement {
        use crate::shell::library::band_tool;
        let theme = cx.theme().clone();
        let tool = band_tool("menu-note-new-vault", "icons/plus.svg", t("New Vault…").into(), true, &theme).on_click(cx.listener(|this, _, window, cx| {
            swallow_click(window, cx);
            this.start_vault(cx);
        }));
        let head = h_flex()
            .flex_shrink_0()
            .mx(px(6.))
            .mt(px(4.))
            .h(px(32.))
            .pl(px(COL_AT - INSET))
            .pr(px(COL_AT - INSET))
            .gap(px(6.))
            .items_center()
            .text_size(px(hand(13.)))
            .child(div().w(px(hand(crate::shell::library::SIDE_COL))).flex_shrink_0().flex().justify_center().child(Icon::default().path("icons/books.svg").with_size(px(hand(15.))).text_color(theme.muted_foreground)))
            .child(div().flex_1().min_w_0().truncate().font_weight(FontWeight::SEMIBOLD).text_color(theme.foreground).child(t("Vaults")))
            .child(tool);
        v_flex()
            .flex_1()
            .min_h_0()
            .child(head)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .relative()
                    .child(crate::shell::places::nothing_in(&self.look, t("Folders and notes go here…"), crate::shell::places::MENU_ART, &self.side_fig, cx.entity_id(), &theme)),
            )
            .into_any_element()
    }

    /// Why a name was refused, over the tree's foot.
    fn render_why(&self, foot: bool, theme: &gpui_component::Theme) -> Option<AnyElement> {
        let why = self.browse.naming.as_ref().and_then(|n| n.why.clone())?;
        Some(
            div()
                .absolute()
                .bottom(px(if foot { 38. + 4. + 6. + 8. } else { 10. }))
                .left(px(8.))
                .right(px(8.))
                .px(px(10.))
                .py(px(8.))
                .rounded(px(8.))
                .bg(theme.popover)
                .border_1()
                .border_color(theme.danger.opacity(0.4))
                .shadow_md()
                .text_size(px(hand(12.5)))
                .text_color(theme.danger)
                .child(why)
                .with_animation("menu-note-why", Animation::new(COME).with_easing(ease_out_quint()), |d, k| d.opacity(k))
                .into_any_element(),
        )
    }

    /// The vault at the top of its tree, the sidebar's own band
    /// (`library::vault_root_row`), Expand All and Collapse All at its
    /// right as there (`library::fold_tools`); while the pointer is on
    /// it, New Note and New Folder at the vault's top in the two end
    /// columns before it, as a folder's row shows its own, with plates of
    /// their own since the band does not light (`library::band_tool`). A
    /// right click gives the vault's menu.
    fn render_tree_head(&self, cx: &mut Context<Self>) -> AnyElement {
        use crate::shell::library::{band_line, band_tool, fold_tools, folds_of, vault_root_row, SIDE_GAP};
        let theme = cx.theme().clone();
        let Some(root) = self.browse.vault.clone() else { return div().h(px(8.)).into_any_element() };
        let name = vault_name(&root);
        let field = self.naming_field(&root, NamedAt::Band, hand(12.5), &theme);
        let state = self.browse.tree.as_ref().map_or((false, false), |tree| folds_of(tree, &|p| self.browse.open.contains(p)));
        let me = cx.entity().downgrade();
        let folds = fold_tools(["menu-note-expand", "menu-note-collapse"], true, state, move |open, _, cx| drop(me.update(cx, |this, cx| if open { this.expand_all(cx) } else { this.collapse_all(cx) })), &theme);
        let tools = h_flex()
            .flex_shrink_0()
            .gap(px(SIDE_GAP))
            .when(self.browse.hover_band, |d| {
                let (note_in, folder_in) = (root.clone(), root.clone());
                d.child(band_tool("menu-note-new-note", "icons/file-plus.svg", t("New Note").into(), true, &theme).on_click(cx.listener(move |this, _, window, cx| {
                    swallow_click(window, cx);
                    this.start_note(note_in.clone(), cx);
                })))
                .child(band_tool("menu-note-new-folder", "icons/folder-plus.svg", t("New Folder").into(), true, &theme).on_click(cx.listener(move |this, _, window, cx| {
                    swallow_click(window, cx);
                    this.start_folder(folder_in.clone(), cx);
                })))
            })
            .child(folds);
        let line = band_line(&root, &theme, cx);
        // The mark in the sidebar's first column, the tool in its last
        // (`COL_AT`).
        let band = vault_root_row("menu-note-vault-root", &root, &name, field, &theme, cx)
            .pl(px(COL_AT))
            .pr(px(COL_AT))
            .on_mouse_down(MouseButton::Right, cx.listener({
                let root = root.clone();
                move |this, ev: &MouseDownEvent, window, cx| {
                    swallow_click(window, cx);
                    this.show_vault_menu(root.clone(), NamedAt::Band, ev.position, cx);
                }
            }))
            // A hover style cannot add the tools, being applied as the band
            // is painted, after its layout.
            .on_hover(cx.listener(|this, on: &bool, _, cx| {
                this.browse.hover_band = *on;
                cx.notify();
            }))
            .child(tools);
        v_flex().flex_shrink_0().child(band).child(line).into_any_element()
    }

    /// A vault's Delete asked: a card over the note, as the main window's
    /// sheet, with its name, where it goes, Cancel and Delete in the
    /// danger's ink. Esc, a press beside the card or Cancel keeps it.
    fn render_delete_ask(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let root = self.delete_ask.as_ref()?;
        let theme = cx.theme().clone();
        let name = vault_name(root);
        let card = v_flex()
            .id("menu-note-delete-card")
            .occlude()
            .on_click(|_, window, cx| swallow_click(window, cx))
            .w(px(300.))
            .max_w(relative(0.9))
            .p(px(16.))
            .gap(px(10.))
            .rounded(px(16.))
            .bg(theme.popover)
            .border_1()
            .border_color(theme.border)
            .shadow(crate::widgets::float_shadow(&theme))
            .child(div().text_size(px(hand(13.))).font_weight(FontWeight::SEMIBOLD).child(tf("Delete “{name}”?", &[("name", &name)])))
            .child(div().text_size(px(hand(13.))).text_color(theme.muted_foreground).child(t("The vault and every note in it go to the Trash.")))
            .child(
                h_flex()
                    .gap(px(8.))
                    .justify_end()
                    .child(crate::widgets::small_pill("menu-note-delete-cancel", "icons/close.svg", t("Cancel"), crate::widgets::Press::Quiet, false, &theme).on_click(cx.listener(|this, _, _, cx| {
                        this.delete_ask = None;
                        cx.notify();
                    })))
                    .child(crate::widgets::small_pill("menu-note-delete-ok", "icons/trash.svg", t("Delete"), crate::widgets::Press::Danger, false, &theme).on_click(cx.listener(|this, _, _, cx| this.delete_vault(cx)))),
            );
        Some(
            crate::widgets::fade_in(
                "menu-note-delete",
                crate::widgets::press_off(div().id("menu-note-delete-scrim"), cx.listener(|this, _, _, cx| {
                    this.delete_ask = None;
                    cx.notify();
                }))
                .absolute()
                .inset_0()
                .rounded(px(RADIUS - 1.))
                .bg(theme.overlay)
                .flex()
                .items_center()
                .justify_center()
                .child(card),
            )
            .into_any_element(),
        )
    }

    /// The tree: the vault's folders and notes, as the main window's
    /// sidebar has them, on `ground`; empty before there is a
    /// container, the page having the way to one.
    fn render_tree(&mut self, ground: Hsla, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        if self.browse.vault.is_none() && crate::shell::library::container_now().is_some() {
            return self.render_vault_list(cx);
        }
        let nothing = || crate::shell::places::nothing_in(&self.look, t("Folders and notes go here…"), crate::shell::places::MENU_ART, &self.side_fig, cx.entity_id(), &theme);
        let Some(root) = self.browse.vault.clone() else {
            return div().relative().flex_1().min_h_0().child(nothing()).into_any_element();
        };
        let Some(tree) = self.browse.tree.clone() else { return div().flex_1().into_any_element() };
        let nothing = tree.children.is_empty().then(nothing);
        let mut rows = Vec::new();
        let scroll = self.browse.scroll.clone();
        // The rows in sight alone are made, as the sidebar's.
        let mut seen = crate::scroll::Seen::of(&scroll, 4., crate::shell::TREE_OVER);
        self.tree_rows(&tree.children, 0, &mut seen, &theme, window, cx, &mut rows);
        seen.end(&mut rows);
        self.scrollers.name(&scroll);
        div()
            .flex_1()
            .min_h_0()
            .relative()
            .children(nothing)
            .child(
                div()
                    .id("menu-note-tree")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&scroll)
                    // The tree's empty room: a new note or folder at the
                    // vault's top, as the sidebar's room offers.
                    .on_mouse_down(MouseButton::Right, cx.listener({
                        let root = root.clone();
                        move |this, ev: &MouseDownEvent, window, cx| {
                            swallow_click(window, cx);
                            this.pressed = Some(root.clone());
                            let items = vec![Entry::choice("new-note", "icons/file-plus.svg", t("New Note")), Entry::choice("new-folder", "icons/folder-plus.svg", t("New Folder"))];
                            this.menus.show("folder", ev.position, items);
                            cx.notify();
                        }
                    }))
                    .child(v_flex().px(px(INSET)).pt(px(4.)).pb(px(10.)).children(rows)),
            )
            .child(crate::shell::edge_fade(&scroll, ground, true, px(0.)))
            // Its foot is over the vault's block, not at the card's corner.
            .child(crate::shell::edge_fade(&scroll, ground, false, px(0.)))
            .vertical_scrollbar(&scroll)
            .into_any_element()
    }

    /// The rows of a folder's entries, an open folder's after its row; a
    /// folder opening or shutting runs its rows' box up to their height or
    /// down, as the sidebar's do.
    #[allow(clippy::too_many_arguments)]
    fn tree_rows(&self, entries: &[vault::Entry], depth: usize, seen: &mut crate::scroll::Seen, theme: &gpui_component::Theme, window: &Window, cx: &mut Context<Self>, out: &mut Vec<AnyElement>) {
        for e in entries {
            seen.row(ROW_H, out, || self.tree_row(e, depth, theme, window, cx));
            if !e.dir {
                continue;
            }
            let open = self.browse.open.contains(&e.path);
            let key = format!("menu-fold-{}", e.path.display());
            let moving = self.motion.amount(&key, open, cx);
            if !open && moving.is_none() {
                continue;
            }
            match moving {
                // No id on the box: the rows in it keep theirs when it goes.
                Some(at) => {
                    let full = self.rows_in(e) as f32 * ROW_H;
                    let (mut inside, mut within) = (Vec::new(), seen.within());
                    self.tree_rows(&e.children, depth + 1, &mut within, theme, window, cx, &mut inside);
                    within.end(&mut inside);
                    seen.row(full * at, out, || v_flex().flex_shrink_0().overflow_hidden().h(px(full * at)).opacity(at).child(v_flex().flex_shrink_0().children(inside)).child(crate::widgets::next_frame()).into_any_element());
                }
                None => self.tree_rows(&e.children, depth + 1, seen, theme, window, cx, out),
            }
        }
    }

    /// How many rows stand under a folder: its entries and an open folder's
    /// own.
    fn rows_in(&self, folder: &vault::Entry) -> usize {
        folder.children.iter().map(|c| 1 + if c.dir && self.browse.open.contains(&c.path) { self.rows_in(c) } else { 0 }).sum::<usize>()
    }

    /// A row of the tree: the chevron (a folder), its icon, the
    /// name, lit while it is the note held; a folder offers a new note in
    /// it under the pointer.
    fn tree_row(&self, e: &vault::Entry, depth: usize, theme: &gpui_component::Theme, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let open = e.dir && self.browse.open.contains(&e.path);
        let lit = !e.dir && self.chosen() == Some(e.path.as_path());
        let file = e.path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| e.name.clone());
        // A folder's icon; a note has none, as in the main window's tree.
        let icon = e.dir.then(|| crate::folder_look::icon(&e.path, &file, open, theme.mode.is_dark(), theme, cx));
        let light = format!("menu-row-{}", e.path.display());
        let path = e.path.clone();
        let dir = e.dir;
        // A name the tree's width cuts short says itself whole under the
        // pointer: the room the row leaves it (the list's padding, the
        // row's, the chevron, a folder's icon and plus, and their gaps)
        // against its words' width.
        let room = TREE_W - (2. * COL_AT + ROW_STEP * depth as f32 + hand(crate::shell::library::SIDE_COL) + 6.) - if e.dir { 16. + 6. } else { 0. };
        let run = TextRun { len: e.name.len(), font: font(theme.font_family.clone()), color: gpui::black(), background_color: None, underline: None, strikethrough: None };
        let wide = f32::from(window.text_system().shape_line(SharedString::from(e.name.clone()), px(hand(13.)), &[run], None).width());
        let whole: Option<SharedString> = (wide > room + 0.5).then(|| e.name.clone().into());
        // The pointer on a folder's plate shows its tools; the row's own
        // hover is its whole name's tip.
        let plate = h_flex()
            .id(ElementId::Name(format!("menu-plate-{}", e.path.display()).into()))
            .size_full()
            .pl(px(COL_AT - INSET + ROW_STEP * depth as f32))
            .pr(px(COL_AT - INSET))
            .gap(px(6.))
            .items_center()
            .rounded(px(7.))
            .bg(crate::widgets::ground(&light, lit, theme.foreground.opacity(0.07), theme.foreground.opacity(0.13)))
            .child(div().w(px(hand(crate::shell::library::SIDE_COL))).flex_shrink_0().flex().justify_center().when(e.dir, |d| d.child(Icon::default().path(if open { "icons/chevron-down.svg" } else { "icons/chevron-right.svg" }).with_size(px(hand(12.))).text_color(theme.muted_foreground))))
            .children(icon)
            .child(crate::widgets::named(div().flex_1().min_w_0(), e.name.clone(), self.naming_field(&e.path, NamedAt::Row, hand(13.), theme)))
            // A folder's New Note and New Folder while the pointer is on
            // it, as the sidebar's (`Shell::hover_row`): no room is kept
            // for them else.
            .when(e.dir && self.browse.hover_row.as_ref() == Some(&e.path), |d| {
                let (note_in, folder_in) = (path.clone(), path.clone());
                d.child(
                    h_flex()
                        .flex_shrink_0()
                        // The plates' edge at the last column.
                        .mr(px(0.))
                        .gap(px(crate::shell::library::SIDE_GAP))
                        .child(crate::shell::library::row_tool(ElementId::Name(format!("menu-row-note-{}", e.path.display()).into()), "icons/file-plus.svg", t("New Note").into(), theme).on_click(cx.listener(move |this, _, window, cx| {
                            swallow_click(window, cx);
                            cx.stop_propagation();
                            this.start_note(note_in.clone(), cx);
                        })))
                        .child(crate::shell::library::row_tool(ElementId::Name(format!("menu-row-folder-{}", e.path.display()).into()), "icons/folder-plus.svg", t("New Folder").into(), theme).on_click(cx.listener(move |this, _, window, cx| {
                            swallow_click(window, cx);
                            cx.stop_propagation();
                            this.start_folder(folder_in.clone(), cx);
                        }))),
                )
            })
            .when(dir, |d| {
                let hovered = path.clone();
                d.on_hover(cx.listener(move |this, on: &bool, _, cx| {
                    if *on {
                        this.browse.hover_row = Some(hovered.clone());
                    } else if this.browse.hover_row.as_ref() == Some(&hovered) {
                        this.browse.hover_row = None;
                    }
                    cx.notify();
                }))
            });
        div()
            .id(ElementId::Name(format!("menu-entry-{}", e.path.display()).into()))
            .child(hover_layer(light))
            .h(px(ROW_H))
            .flex_shrink_0()
            .py(px(ROW_BREATH))
            .text_size(px(hand(13.)))
            .text_color(theme.foreground.opacity(if lit { 1. } else { 0.88 }))
            .cursor_pointer()
            // Beside the row, over the note: centered over it, a long name's
            // tip ran past the card's edge into the window's room for its
            // shadow, and covered the row above.
            .when_some(whole, |d, whole| d.managed_tooltip_at(gpui_component::Placement::Right, move |window, cx| tip(whole.clone(), window, cx)))
            .child(plate)
            .on_click(cx.listener({
                let path = path.clone();
                move |this, _, window, cx| {
                    swallow_click(window, cx);
                    if dir {
                        this.toggle_folder(path.clone(), cx);
                    } else {
                        this.pick_note(path.clone(), cx);
                    }
                }
            }))
            // A note's right click opens nothing here, and not the room's.
            .when(!dir, |d| d.on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation()))
            // A folder's menu: a new note in it, and its icon and color.
            .when(dir, |d| {
                d.on_mouse_down(MouseButton::Right, cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                    swallow_click(window, cx);
                    this.show_folder_menu(path.clone(), ev.position, cx);
                }))
            })
            .into_any_element()
    }
}

impl TabHost for MenuNote {
    fn tabs_row(&mut self) -> &mut Tabs {
        &mut self.tabs_row
    }

    /// The tabs in the order a drag gave them, the same one showing.
    fn tabs_reorder(&mut self, order: &[PathBuf], _: &mut Window, cx: &mut Context<Self>) {
        let showing = self.path().map(Path::to_path_buf);
        let mut tabs = std::mem::take(&mut self.tabs);
        for path in order {
            if let Some(i) = tabs.iter().position(|h| h.path == *path) {
                self.tabs.push(tabs.remove(i));
            }
        }
        self.tabs.append(&mut tabs);
        self.shown = showing.and_then(|p| self.tab_of(&p));
        self.remember();
        cx.notify();
    }

    fn tab_show(&mut self, path: &Path, _: &mut Window, cx: &mut Context<Self>) {
        self.caret = false;
        if let Some(i) = self.tab_of(path) {
            self.show_tab(i, cx);
        }
    }

    fn tab_close(&mut self, path: &Path, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(i) = self.tab_of(path) {
            self.close_tab(i, cx);
        }
    }
}

impl Focusable for MenuNote {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

/// The arrow's outline from its tip to `foot`, the card's edge: each side
/// bends out into the edge, and the tip is round. Filled, it closes under
/// the edge so the ground covers the card's edge there; drawn, it is the
/// two sides alone.
fn arrow_path(tip: Point<Pixels>, foot: Pixels, mut p: PathBuilder, filled: bool) -> Option<gpui::Path> {
    let at = |dx: f32, y: Pixels| point(tip.x + px(dx), y);
    let up = |dy: f32| tip.y + px(dy);
    let half = ARROW_W / 2.;
    p.move_to(at(-half, foot));
    p.cubic_bezier_to(at(-3., up(1.8)), at(-half * 0.56, foot), at(-5.2, up(3.6)));
    p.curve_to(at(3., up(1.8)), at(0., up(-0.4)));
    p.cubic_bezier_to(at(half, foot), at(5.2, up(3.6)), at(half * 0.56, foot));
    if filled {
        p.line_to(at(half, foot + px(1.5)));
        p.line_to(at(-half, foot + px(1.5)));
        p.close();
    }
    p.build().ok()
}

impl Render for MenuNote {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // The router is this window's while it draws (`scroll.rs`).
        // Everything built here is in the card's own, smaller measures.
        let _small = crate::widgets::small();
        crate::widgets::set_in_hand(false);
        crate::widgets::drawing(window, cx);
        self.scrollers.begin();
        note::begin(&self.note_scrollers, window, cx);
        cx.set_global(crate::scroll::Router(self.scrollers.clone()));
        // Under the folder's sheet nothing scrolls but its grid.
        if let Some((picker, _)) = &self.folder_look {
            self.scrollers.name_over(&picker.read(cx).scroll);
        }
        let theme = cx.theme().clone();
        let (ground, rim) = (theme.background, theme.border);
        // The card's edge, a hairline: the system's shadow darkens the
        // outside of it already, and the theme's border beside that read
        // as a double line.
        let edge = theme.foreground.opacity(if theme.mode.is_dark() { 0.13 } else { 0.07 });
        // The tree's ground, a shade toward the main window's frame, which
        // its sidebar stands on, nowhere near the frame itself: in a light
        // appearance a breath off the note's white, the light theme's own
        // sidebar gray, as a sixth of the frame there read as a gray panel.
        let side = ground.blend(theme.title_bar.opacity(if theme.mode.is_dark() { 0.16 } else { 0.07 }));
        let arrow_x = self.arrow_x;
        // The tree beside the note, run open or shut on the slide's clock.
        let shown = self.tree_t();
        let tree_w = TREE_W;
        if self.tree_anim.is_some_and(|g| !g.done()) {
            window.request_animation_frame();
        }
        // The card's foot is rounded; a fade over it rounds the corners
        // that are the card's: the note's left one only with no tree.
        let corner = px(RADIUS - 1.);
        self.keep_sight(window);
        let title = self.title_field(window, cx);
        let refused = self.held().is_some_and(|h| h.refused);
        // An Undo is offered while it is the last thing done.
        if self.notice.as_ref().and_then(|n| n.undo.as_ref()).is_some_and(|moves| !crate::file_undo::is_last(moves, cx)) {
            self.notice = None;
        }
        let page_h = px(NOTE_H - 2. - HEAD_H);
        let page = match self.held().map(|h| (h.note.clone(), h.path.clone())) {
            Some((note, path)) => {
                let line = (self.look.text_px * onyx_core::rhythm::LINE).round();
                // The note's name over its words, as the main window draws
                // it (`Shell::render_note`): in the words' face, bold, a
                // soft line under it that says it is the name.
                let title_font = Font { family: self.look.text_family.clone(), features: FontFeatures::default(), fallbacks: self.look.text_fallbacks.clone(), weight: FontWeight::BOLD, style: FontStyle::Normal };
                let title_px = px(self.look.text_px * onyx_core::rhythm::TITLE * note.larger(cx));
                let title_el = match title.filter(|_| !note.locked(cx)) {
                    Some(field) => div()
                        .id("menu-note-title")
                        .key_context(crate::shell::TITLE_CONTEXT)
                        .on_action(cx.listener(|this, _: &crate::shell::Escape, window, cx| {
                            cx.stop_propagation();
                            this.drop_title(window, cx)
                        }))
                        // Not a press beside the words.
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(Textarea::new(&field).appearance(false).bordered(false).flush(true).font(title_font).text_size(title_px).line_height(relative(onyx_core::rhythm::TITLE_LINE)).text_color(if refused { theme.danger } else { theme.foreground }).p_0())
                        .into_any_element(),
                    None => div().font(title_font).text_size(title_px).line_height(relative(onyx_core::rhythm::TITLE_LINE)).text_color(theme.foreground).child(vault::title(&path)).into_any_element(),
                };
                note.page(
                    note::Page {
                        id: "menu-note-scroll",
                        over: note::named(title_el, line, &theme),
                        gap: px((line * 0.4).round()),
                        sides: px(GUTTER),
                        top: px((line * 0.6).round()),
                        foot: px(GUTTER),
                        covered: 0.,
                        ground,
                        head: Corners::default(),
                        round: Corners { bottom_right: corner, bottom_left: if shown > 0. { px(0.) } else { corner }, ..Default::default() },
                        bar: px(0.),
                        room: size(px(NOTE_W - if shown > 0. { tree_w * shown } else { 0. } - 2.), page_h),
                        under: self.menus.open.is_some() || self.delete_ask.is_some() || self.folder_look.is_some(),
                    },
                    window,
                    cx,
                )
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .children(self.render_notice(&theme, cx))
                    .into_any_element()
            }
            None => self.render_landing(window, cx),
        };
        // The tree drawn at its full width in a box that grows, so its
        // rows keep their place as it comes. Its foot rounded as the
        // card's is: a clip in gpui is a rectangle, and the tree's ground
        // stood past the card's corner.
        let tree = (shown > 0.).then(|| {
            let head = self.render_tree_head(cx);
            let rows = self.render_tree(side, window, cx);
            let foot = self.render_tree_foot(side, cx);
            let why = self.render_why(foot.is_some(), &cx.theme().clone());
            div()
                .h_full()
                .flex_shrink_0()
                .w(px(tree_w * shown))
                .overflow_hidden()
                .rounded_bl(corner)
                .border_r_1()
                .border_color(rim.opacity(shown))
                .child(v_flex().w(px(tree_w)).h_full().bg(side).rounded_bl(corner).opacity(shown).relative().child(head).child(rows).children(foot).children(why))
        });
        let page = {
            let at = self.page_at.clone();
            div().relative().flex_1().min_w_0().h_full().flex().child(canvas(move |b, _, _| at.set(b), |_, _, _, _| ()).absolute().inset_0()).child(page)
        };
        let body = h_flex().flex_1().min_h_0().children(tree).child(page);
        let pick: Rc<dyn Fn(&mut Self, &'static str, SharedString, &mut Window, &mut Context<Self>)> = Rc::new(|this, what, id, window, cx| this.menu_pick(what, id, window, cx));
        let close: Rc<dyn Fn(&mut Self, &mut Window, &mut Context<Self>)> = Rc::new(|this, _, cx| {
            this.menus.close(cx);
            // A name being written in the list is kept, as in the main window.
            if this.browse.naming.as_ref().is_some_and(|n| n.at == NamedAt::List) && !this.menus.lists("vaults") {
                this.finish_naming(false, cx);
            }
            cx.notify();
        });
        let menu = self.menus.render(pick, close, window, cx);
        let over = note::over(window, cx);
        let head = self.render_head(window, cx);
        // The card's own shadow, a popover's: a soft wide one a little
        // under it and a close one that holds its edge, both light; deeper
        // in the dark, where a light one is lost.
        let dark = theme.mode.is_dark();
        let shade = |a: f32, y: f32, blur: f32| BoxShadow { color: gpui::black().opacity(a), offset: point(px(0.), px(y)), blur_radius: px(blur), spread_radius: px(0.), inset: false };
        let shadow = vec![shade(if dark { 0.34 } else { 0.10 }, 8., 22.), shade(if dark { 0.24 } else { 0.05 }, 1., 3.)];
        let card = v_flex()
            .absolute()
            .top(px(ARROW_H))
            .left(px(SHADE))
            .w(px(NOTE_W))
            .h(px(NOTE_H))
            .rounded(px(RADIUS))
            .shadow(shadow)
            .bg(ground)
            .border_1()
            .border_color(edge)
            .overflow_hidden()
            .key_context(crate::shell::SHEET_CONTEXT)
            .track_focus(&self.focus)
            .on_modifiers_changed(cx.listener(|this, e: &ModifiersChangedEvent, _, cx| this.tabs_row.modifiers_changed(&e.modifiers, cx)))
            .on_action(cx.listener(|this, _: &crate::shell::CloseTab, _, cx| this.close_shown(cx)))
            .on_action(cx.listener(|this, _: &crate::shell::ReopenTab, _, cx| this.reopen_tab(cx)))
            .on_action(cx.listener(|this, _: &crate::shell::NewNote, _, cx| this.new_note(cx)))
            .on_action(cx.listener(|this, _: &crate::shell::NewFolder, _, cx| this.new_folder(cx)))
            .on_action(cx.listener(|this, _: &crate::shell::Tab1, _, cx| this.go_tab(1, cx)))
            .on_action(cx.listener(|this, _: &crate::shell::Tab2, _, cx| this.go_tab(2, cx)))
            .on_action(cx.listener(|this, _: &crate::shell::Tab3, _, cx| this.go_tab(3, cx)))
            .on_action(cx.listener(|this, _: &crate::shell::Tab4, _, cx| this.go_tab(4, cx)))
            .on_action(cx.listener(|this, _: &crate::shell::Tab5, _, cx| this.go_tab(5, cx)))
            .on_action(cx.listener(|this, _: &crate::shell::Tab6, _, cx| this.go_tab(6, cx)))
            .on_action(cx.listener(|this, _: &crate::shell::Tab7, _, cx| this.go_tab(7, cx)))
            .on_action(cx.listener(|this, _: &crate::shell::Tab8, _, cx| this.go_tab(8, cx)))
            .on_action(cx.listener(|this, _: &crate::shell::Tab9, _, cx| this.go_tab(9, cx)))
            .on_action(cx.listener(|this, _: &crate::shell::NextTab, _, cx| this.step_tab(1, cx)))
            .on_action(cx.listener(|this, _: &crate::shell::PrevTab, _, cx| this.step_tab(-1, cx)))
            .on_action(cx.listener(|this, _: &crate::shell::FindInNote, window, cx| this.find(false, window, cx)))
            .on_action(cx.listener(|this, _: &crate::shell::ReplaceInNote, window, cx| this.find(true, window, cx)))
            .on_action(cx.listener(|this, _: &crate::shell::FindNext, _, cx| this.find_step(1, cx)))
            .on_action(cx.listener(|this, _: &crate::shell::FindPrev, _, cx| this.find_step(-1, cx)))
            .on_action(cx.listener(|this, _: &crate::shell::ZoomIn, window, cx| this.zoom(Some(true), window, cx)))
            .on_action(cx.listener(|this, _: &crate::shell::ZoomOut, window, cx| this.zoom(Some(false), window, cx)))
            .on_action(cx.listener(|this, _: &crate::shell::ZoomReset, window, cx| this.zoom(None, window, cx)))
            .on_action(cx.listener(|this, _: &crate::shell::ToggleSidebar, _, cx| this.toggle_tree(cx)))
            // The files' keys, the main window's, while the keyboard is
            // the window's own, in no words.
            .on_action(cx.listener(|this, _: &TrashNote, window, cx| if this.focus.is_focused(window) { this.trash_chosen(cx) } else { cx.propagate() }))
            .on_action(cx.listener(|this, _: &gpui_component::input::Undo, window, cx| if this.focus.is_focused(window) { this.files_step(false, cx) } else { cx.propagate() }))
            .on_action(cx.listener(|this, _: &gpui_component::input::Redo, window, cx| if this.focus.is_focused(window) { this.files_step(true, cx) } else { cx.propagate() }))
            // Escape: what is open goes first (a menu, a question, a name being
            // given, the find), and with nothing left the panel, as a popover
            // does, but one that is pinned.
            .on_action(cx.listener(|this, _: &crate::shell::Escape, window, cx| {
                if note::escape(window, cx) {
                    return cx.notify();
                }
                if this.menus.open.is_some() {
                    this.menus.close(cx);
                } else if this.delete_ask.take().is_some() {
                    cx.notify();
                } else if this.browse.naming.is_some() {
                    this.cancel_naming(cx);
                } else if this.folder_look.is_some() {
                    cx.propagate();
                } else if let Some(note) = this.held().map(|h| h.note.clone()).filter(|n| n.finding(cx)) {
                    note.find_ends(window, cx);
                    cx.notify();
                } else if this.held().is_some_and(|h| h.refused) {
                    // A name that could not be the file's, left in its field.
                    this.drop_title(window, cx);
                } else if !this.pinned {
                    this.close(cx);
                } else {
                    cx.propagate();
                }
            }))
            .child(head)
            .child(body)
            .children(self.folder_look.as_ref().map(|(p, _)| p.clone()))
            .children(self.render_delete_ask(cx));
        // The arrow, as a popover's: the ground filled over the card's
        // edge where the two meet, then its sides drawn in the edge's color,
        // running on into the card's own.
        let arrow = canvas(
            |_, _, _| (),
            move |b, _, window, _| {
                let tip = point(b.origin.x + px(arrow_x), b.origin.y);
                // The card's edge is a point wide from its top.
                let foot = b.origin.y + px(ARROW_H + 0.5);
                if let Some(p) = arrow_path(tip, foot, PathBuilder::fill(), true) {
                    window.paint_path(p, ground);
                }
                if let Some(p) = arrow_path(tip, foot, PathBuilder::stroke(px(1.)), false) {
                    window.paint_path(p, edge);
                }
            },
        )
        .absolute()
        .top_0()
        .left(px(SHADE))
        .w(px(NOTE_W))
        .h(px(ARROW_H + 3.));
        // The window fades as a whole, as the system composes it, its
        // shadow with it: drawn once at full ink, nothing is drawn again
        // for the fade. Faded by its words' opacity, every frame cast the
        // shadow anew from what was half drawn, and the window blinked.
        if self.fade.since.is_none() {
            self.fade.since = Some(Instant::now());
        }
        // The system's window told only of a change: at every draw it was a
        // call into the system at every blink and key.
        let alpha = self.fade.now();
        if self.alpha_set.replace(Some(alpha)) != Some(alpha) {
            crate::sys::set_window_alpha(window, alpha);
        }
        if !self.fade.done() {
            window.request_animation_frame();
        }
        div()
            .size_full()
            .relative()
            .key_context(CONTEXT)
            .on_action(cx.listener(|this, _: &TogglePin, _, cx| this.toggle_pin(cx)))
            .on_action(cx.listener(|this, _: &OpenInOnyx, _, cx| this.open_in_onyx(cx)))
            .font_family(theme.font_family.clone())
            .text_color(theme.foreground)
            .child(
                div()
                    .size_full()
                    .relative()
                    .child(card)
                    .child(arrow)
                    .children(menu),
            )
            .map(|d| {
                {
                    let at = self.page_at.clone();
                    note::serve(d, window).children(over).child(note::router(&self.scrollers, move |p| at.get().contains(p), cx.entity_id()))
                }
            })
    }
}

/// What the menu bar note asks of the main window, once the note is in a
/// tab there: a name followed, a file's choice (`rename`, `open`), Export
/// or Print.
#[cfg_attr(target_os = "ios", allow(dead_code))]
pub(crate) enum Link {
    Note(String),
    File(String, PathBuf),
    Export,
    Print,
}

/// The main window's view, while it is open.
fn main_shell(cx: &App) -> Option<Entity<Shell>> {
    cx.try_global::<crate::MainShell>().and_then(|m| m.0.upgrade())
}

/// Something asked of the main window, with its window to hand, a moment
/// on, outside whatever update asks. False when it is shut.
fn main_window(f: impl FnOnce(&mut Shell, &mut Window, &mut Context<Shell>) + 'static, cx: &mut App) -> bool {
    let Some((shell, handle)) = cx.try_global::<crate::MainShell>().and_then(|m| Some((m.0.upgrade()?, m.1))).filter(|(_, h)| cx.windows().contains(h)) else { return false };
    cx.defer(move |cx| {
        let _ = cx.update_window(handle, |_, window, cx| shell.update(cx, |s, cx| f(s, window, cx)));
    });
    true
}

/// The vault a note is in: the folder at the top of the container
/// that holds it; else the open one or one opened before that holds it,
/// the deepest, else the note's own folder.
pub(crate) fn vault_of(path: &Path) -> Option<PathBuf> {
    if let Some(folder) = crate::shell::library::container_now() {
        if let Ok(rest) = path.strip_prefix(&folder) {
            if let Some(top) = rest.components().next().filter(|_| rest.components().count() > 1) {
                return Some(folder.join(top));
            }
        }
    }
    let ui = UiState::load();
    if let Some(guest) = ui.guests.iter().find(|g| path.starts_with(g)) {
        return Some(guest.clone());
    }
    ui.vault.iter().chain(ui.recent_vaults.iter()).filter(|v| path.starts_with(v)).max_by_key(|v| v.components().count()).cloned().or_else(|| path.parent().map(Path::to_path_buf))
}

/// What the settings ask of a note's writing.
fn writing_aids() -> Aids {
    Aids::of(&Config::load().editor)
}

/// The vaults Onyx knows, as the main window's list has them: the main
/// window's, then the container's, the last opened first
/// (`library::vaults_here`).
fn known_vaults() -> Vec<PathBuf> {
    crate::shell::library::vaults_here(crate::shell::library::container_now().as_deref())
}

fn vault_name(path: &Path) -> String {
    vault::shown_name(path).unwrap_or_else(|| path.display().to_string())
}

// -- reached from the main window ------------------------------------------------

/// Notes renamed or moved in the main window: the menu bar note's tabs
/// follow, a moment on, outside whatever update moved them.
pub(crate) fn moved(moves: &[(PathBuf, PathBuf)], cx: &mut App) {
    let Some(note) = cx.try_global::<MenuBarNote>().map(|g| g.0.clone()) else { return };
    let moves = moves.to_vec();
    cx.defer(move |cx| note.update(cx, |n, cx| n.follow_moves(&moves, cx)));
}

/// Files on their way out of the vault: the menu bar note's tabs of them
/// are written and closed now, before they go.
pub(crate) fn let_go(paths: &[PathBuf], cx: &mut App) {
    let Some(note) = cx.try_global::<MenuBarNote>().map(|g| g.0.clone()) else { return };
    // Asked from inside the main window's update, which has written its
    // own tabs of these files and closed them: this note writes its own
    // copies without asking the main window, which cannot be read now.
    note.update(cx, |n, cx| {
        n.main_busy = true;
        n.let_go(paths, cx);
        n.main_busy = false;
    });
}

/// Files ⌘Z brought back in the main window: the menu bar note's tabs of
/// them open again.
pub(crate) fn came_back(here: &[PathBuf], cx: &mut App) {
    let Some(note) = cx.try_global::<MenuBarNote>().map(|g| g.0.clone()) else { return };
    let here = here.to_vec();
    cx.defer(move |cx| note.update(cx, |n, cx| n.came_back(&here, cx)));
}

/// The vault's files changed in the main window: the tree is read again.
pub(crate) fn files_changed(cx: &mut App) {
    let Some(note) = cx.try_global::<MenuBarNote>().map(|g| g.0.clone()) else { return };
    cx.defer(move |cx| {
        note.update(cx, |n, cx| {
            n.read_tree(cx);
            cx.notify();
        })
    });
}

/// A vault on its way out of the main window, deleted there (`write`) or
/// found gone from the disk: the menu bar note lets it go too
/// (`MenuNote::vault_going`). Asked from inside the main window's update,
/// as `let_go` is: this note does not read the main window meanwhile.
pub(crate) fn vault_going(root: &Path, write: bool, cx: &mut App) {
    let Some(note) = cx.try_global::<MenuBarNote>().map(|g| g.0.clone()) else { return };
    note.update(cx, |n, cx| {
        n.main_busy = true;
        n.vault_going(root, write, cx);
        n.main_busy = false;
    });
}

/// Every note with changes here written, as the files are about to be
/// written by something else. Asked from inside the main window's update, as
/// `vault_going` is.
pub(crate) fn write_all(cx: &mut App) {
    let Some(note) = cx.try_global::<MenuBarNote>().map(|g| g.0.clone()) else { return };
    note.update(cx, |n, cx| {
        n.main_busy = true;
        n.save(cx);
        n.main_busy = false;
    });
}

/// A note with changes only the menu bar note has, which could not be
/// written, and why: asked as the app is about to end.
pub(crate) fn unwritten(cx: &mut App) -> Option<(PathBuf, String)> {
    let note = cx.try_global::<MenuBarNote>()?.0.clone();
    note.update(cx, |n, cx| {
        n.main_busy = true;
        n.unwritten = None;
        n.save(cx);
        n.main_busy = false;
        let path = n.tabs.iter().find(|h| h.note.dirty(cx))?.path.clone();
        Some((path, n.unwritten.clone()?))
    })
}

/// The app ends without them.
pub(crate) fn leave_unwritten(cx: &mut App) {
    let Some(note) = cx.try_global::<MenuBarNote>().map(|g| g.0.clone()) else { return };
    note.update(cx, |n, cx| n.tabs.iter().for_each(|h| h.note.no_changes(cx)));
}

pub(crate) fn push_look(look: Look, cx: &mut App) {
    let Some(note) = cx.try_global::<MenuBarNote>().map(|n| n.0.clone()) else { return };
    cx.defer(move |cx| note.update(cx, |n, cx| n.set_look(look, cx)));
}

/// A drawing of the window for a probe (`ONYX_GO=menunote`), written as
/// the main window's shot is.
pub(crate) fn shoot(path: &Path, cx: &mut App) -> Result<(), String> {
    let note = cx.try_global::<MenuBarNote>().map(|n| n.0.clone()).ok_or("no menu bar note")?;
    let handle = note.read(cx).window.ok_or("the menu bar note is shut")?;
    handle.update(cx, |_, window, _| crate::sys::shoot_window(window, path)).map_err(|e| e.to_string())?
}

/// For a probe (`ONYX_GO`): `menunote` opens or closes it as the item
/// does; `menunote:hold=<file>` holds that note; `menunote:type=<words>`
/// types in it through the editor, as keys do; `menunote:pin`,
/// `menunote:drag=<x>,<y>,<to x>,<to y>` (a left drag in its window),
/// `menunote:look=<folder>` (its icon and color's sheet),
/// `menunote:looksearch=<words>`, `menunote:lookcolor` (a new color's panel),
/// `menunote:tree` (the tree shut or opened), `menunote:vaults` (the
/// vault's menu),
/// `menunote:vault=<folder>`, `menunote:fold=<folder>` (open or shut),
/// `menunote:pick=<file>`, `menunote:new=<folder>` (a note made there, its
/// name being written), `menunote:newfolder=<folder>`, `menunote:newvault`,
/// `menunote:rename=<foot|band>` (the vault's name written there),
/// `menunote:name=<words>` (typed over it and given),
/// `menunote:onyx` (Open in Onyx), `menunote:shut` (another app taking the
/// keyboard, which closes it unless pinned); `menunote:say` prints its
/// state on stderr.
pub(crate) fn probe(step: &str, cx: &mut App) {
    let Some(note) = cx.try_global::<MenuBarNote>().map(|n| n.0.clone()) else { return };
    let rest = step.strip_prefix("menunote").unwrap_or("");
    match rest {
        "" => note.update(cx, |n, cx| n.toggle(false, cx)),
        ":say" => probe_say(cx),
        // The files as the note's window has them: its tabs, the file
        // chosen, where the keyboard is, and the vault's notes on the disk.
        ":files" => {
            let handle = note.read(cx).window;
            let keys = handle.and_then(|h| {
                let (own, held) = (note.read(cx).focus.clone(), note.read(cx).held().map(|h| h.note.clone()));
                h.update(cx, |_, w, cx| if own.is_focused(w) { "window" } else if held.is_some_and(|n| n.focused(w, cx)) { "words" } else { "elsewhere" }).ok()
            });
            let n = note.read(cx);
            let name = |p: &Path| p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            let disk: Vec<String> = n.browse.vault.as_ref().map(|r| vault::notes(r).iter().map(|p| p.strip_prefix(r).unwrap_or(p).to_string_lossy().to_string()).collect()).unwrap_or_default();
            eprintln!("menufiles shown {:?} tabs {:?} chosen {:?} keys {keys:?} disk {disk:?}", n.path().map(name), n.tabs.iter().map(|h| name(&h.path)).collect::<Vec<_>>(), n.chosen().map(name));
        }
        // What the main window shows: its vault and its note.
        ":main" => {
            let shown = main_shell(cx).map(|s| {
                let s = s.read(cx);
                (s.vault_root().map(Path::to_path_buf), s.shown_file().map(|n| n.text(cx)))
            });
            eprintln!("main {shown:?}");
        }
        ":pin" => note.update(cx, |n, cx| n.toggle_pin(cx)),
        ":tree" => note.update(cx, |n, cx| n.toggle_tree(cx)),
        // The folder's sheet of icon and color, opened in the window.
        r if r.starts_with(":look=") => {
            let folder = PathBuf::from(&r[":look=".len()..]);
            let Some(handle) = note.read(cx).window else { return };
            let _ = cx.update_window(handle.into(), |_, window, cx| note.update(cx, |n, cx| n.open_folder_look(folder, window, cx)));
        }
        // That sheet's search, and a new color's panel.
        r if r.starts_with(":looksearch=") => {
            let words = r[":looksearch=".len()..].to_string();
            let (Some(handle), Some(picker)) = (note.read(cx).window, note.read(cx).folder_look.as_ref().map(|(p, _)| p.clone())) else { return };
            let _ = cx.update_window(handle.into(), |_, window, cx| picker.update(cx, |p, cx| p.probe_search(&words, window, cx)));
        }
        ":lookcolor" => {
            let (Some(handle), Some(picker)) = (note.read(cx).window, note.read(cx).folder_look.as_ref().map(|(p, _)| p.clone())) else { return };
            let _ = cx.update_window(handle.into(), |_, window, cx| picker.update(cx, |p, cx| p.probe_making(window, cx)));
        }
        // A left drag in the note's window, in its points, as the main
        // window's `drag=`: into this window alone, moved in ten steps so
        // a drag starts and follows.
        r if r.starts_with(":drag=") => {
            let n: Vec<f32> = r[":drag=".len()..].split(',').filter_map(|v| v.parse().ok()).collect();
            let Some(handle) = note.read(cx).window else { return };
            if let [x, y, tx, ty] = n[..] {
                // Through the window, not its root view, which the drag's
                // drawing reads while the events are handled.
                let _ = cx.update_window(handle.into(), |_, window, cx| {
                    let (button, modifiers) = (MouseButton::Left, Modifiers::default());
                    let at = |k: f32| point(px(x + (tx - x) * k), px(y + (ty - y) * k));
                    window.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent { position: at(0.), pressed_button: None, modifiers }), cx);
                    window.dispatch_event(PlatformInput::MouseDown(MouseDownEvent { button, position: at(0.), modifiers, click_count: 1, first_mouse: false }), cx);
                    for i in 1..=10 {
                        window.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent { position: at(i as f32 / 10.), pressed_button: Some(button), modifiers }), cx);
                    }
                    window.dispatch_event(PlatformInput::MouseUp(MouseUpEvent { button, position: at(1.), modifiers, click_count: 1 }), cx);
                });
            }
        }
        // A left press and release in the note's window, in its points,
        // and how many clicks it counts as: two for a double click;
        // `:rpress=` the right button's.
        r if r.starts_with(":press=") || r.starts_with(":rpress=") => {
            let right = r.starts_with(":rpress=");
            let n: Vec<f32> = r[r.find('=').map_or(0, |i| i + 1)..].split(',').filter_map(|v| v.parse().ok()).collect();
            let Some(handle) = note.read(cx).window else { return };
            if let [x, y, ref rest @ ..] = n[..] {
                let clicks = rest.first().map_or(1, |c| *c as usize);
                let _ = cx.update_window(handle.into(), |_, window, cx| {
                    let (button, modifiers, position) = (if right { MouseButton::Right } else { MouseButton::Left }, Modifiers::default(), point(px(x), px(y)));
                    window.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent { position, pressed_button: None, modifiers }), cx);
                    window.dispatch_event(PlatformInput::MouseDown(MouseDownEvent { button, position, modifiers, click_count: clicks, first_mouse: false }), cx);
                    window.dispatch_event(PlatformInput::MouseUp(MouseUpEvent { button, position, modifiers, click_count: clicks }), cx);
                });
            }
        }
        // The note's name typed in its field and kept, as ↩ does.
        r if r.starts_with(":title=") => {
            let name = r[":title=".len()..].to_string();
            let Some(handle) = note.read(cx).window else { return };
            let _ = cx.update_window(handle.into(), |_, window, cx| {
                note.update(cx, |n, cx| {
                    if let Some(field) = n.title_field(window, cx) {
                        field.update(cx, |f, cx| f.set_value(name, window, cx));
                        n.keep_title(&field, window, cx);
                    }
                })
            });
        }
        // The pointer moved there in the note's window, nothing pressed.
        r if r.starts_with(":point=") => {
            let n: Vec<f32> = r[":point=".len()..].split(',').filter_map(|v| v.parse().ok()).collect();
            let Some(handle) = note.read(cx).window else { return };
            if let [x, y] = n[..] {
                let _ = cx.update_window(handle.into(), |_, window, cx| {
                    window.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent { position: point(px(x), px(y)), pressed_button: None, modifiers: Modifiers::default() }), cx);
                });
            }
        }
        // A key pressed in the note's window, as the main window's `key=`.
        r if r.starts_with(":key=") => {
            let Some(handle) = note.read(cx).window else { return };
            if let Ok(keystroke) = Keystroke::parse_with_os(&r[":key=".len()..], cx.platform_info().os) {
                let _ = cx.update_window(handle.into(), |_, window, cx| {
                    window.dispatch_event(PlatformInput::KeyDown(KeyDownEvent { keystroke, is_held: false, prefer_character_input: false }), cx);
                });
            }
        }
        ":vaults" => note.update(cx, |n, cx| n.vault_menu(cx)),
        r if r.starts_with(":vault=") => note.update(cx, |n, cx| n.set_vault(Some(PathBuf::from(&r[":vault=".len()..])), cx)),
        r if r.starts_with(":fold=") => note.update(cx, |n, cx| n.toggle_folder(PathBuf::from(&r[":fold=".len()..]), cx)),
        r if r.starts_with(":pick=") => note.update(cx, |n, cx| n.pick_note(PathBuf::from(&r[":pick=".len()..]), cx)),
        r if r.starts_with(":new=") => note.update(cx, |n, cx| n.start_note(PathBuf::from(&r[":new=".len()..]), cx)),
        r if r.starts_with(":newfolder=") => note.update(cx, |n, cx| n.start_folder(PathBuf::from(&r[":newfolder=".len()..]), cx)),
        ":newvault" => note.update(cx, |n, cx| n.start_vault(cx)),
        r if r.starts_with(":rename=") => note.update(cx, |n, cx| {
            n.vault_named_at = if r.ends_with("band") { NamedAt::Band } else { NamedAt::Foot };
            if let Some(root) = n.browse.vault.clone() {
                n.rename_vault(root, cx);
            }
        }),
        r if r.starts_with(":name=") => {
            let words = r[":name=".len()..].to_string();
            let handle = note.read(cx).window;
            if let (Some(handle), Some(input)) = (handle, note.read(cx).browse.naming.as_ref().map(|n| n.input.clone())) {
                let _ = handle.update(cx, |_, window, cx| input.update(cx, |i, cx| i.set_value(words, window, cx)));
            }
            note.update(cx, |n, cx| n.finish_naming(true, cx));
        }
        ":onyx" => note.update(cx, |n, cx| n.open_in_onyx(cx)),
        ":shut" => note.update(cx, |n, cx| n.pressed_away(cx)),
        r if r.starts_with(":hold=") => note.update(cx, |n, cx| n.open_tab(PathBuf::from(&r[":hold=".len()..]), cx)),
        ":close" => note.update(cx, |n, cx| n.close_shown(cx)),
        ":reopen" => note.update(cx, |n, cx| n.reopen_tab(cx)),
        r if r.starts_with(":tab=") => note.update(cx, |n, cx| n.go_tab(r[":tab=".len()..].parse().unwrap_or(1), cx)),
        r if r.starts_with(":type=") => {
            let step = r[1..].to_string();
            note.update(cx, |n, cx| n.with_window(move |n, window, cx| {
                if let Some(held) = n.held().map(|h| h.note.clone()) {
                    held.probe(&step, window, cx);
                }
            }, cx));
        }
        _ => eprintln!("onyx: no such step: {step}"),
    }
}

/// For a probe: the window's state on stderr.
fn probe_say(cx: &mut App) {
    let Some(note) = cx.try_global::<MenuBarNote>().map(|n| n.0.clone()) else { return };
    let handle = note.read(cx).window;
    let bounds = handle.and_then(|h| h.update(cx, |_, w, _| w.bounds()).ok());
    // Whether the window has the keyboard, and whether the note's editor does.
    let key = handle.and_then(|h| h.update(cx, |_, w, _| w.is_window_active()).ok());
    let focused = handle.and_then(|h| {
        let held = note.read(cx).held().map(|h| h.note.clone());
        h.update(cx, |_, w, cx| held.is_some_and(|n| n.focused(w, cx))).ok()
    });
    let n = note.read(cx);
    let text = n.held().map(|h| h.note.text(cx)).unwrap_or_default();
    let disk = n.path().and_then(|p| vault::read(p).ok()).unwrap_or_default();
    let naming = n.browse.naming.as_ref().map(|m| (m.of.clone(), m.at, m.input.read(cx).value().to_string(), m.why.clone()));
    eprintln!("menunote tabs={:?} shown={:?} key={key:?} editor_focused={focused:?} open={} pinned={} note={:?} dirty={} text={:?} disk={:?} bounds={:?} arrow={} tree={} vault={:?} open={:?} naming={naming:?}", n.tabs.iter().map(|h| vault::title(&h.path)).collect::<Vec<_>>(), n.shown, n.is_open(), n.pinned, n.path(), n.held().is_some_and(|h| h.note.dirty(cx)), text, disk, bounds, n.arrow_x, n.tree_open, n.browse.vault, n.browse.open);
}
