//! Emaki's panel beside the note: the person's own Emaki, whatever
//! version it is, drawing its conversation for this window
//! (`docs/emaki.md`). Nothing of Emaki is in Onyx: this finds it, starts
//! it, tells it the vault's folder, the look and the room there is, and
//! draws what there is to say while it is not there.
//!
//! The panel is a part of this window as any other is. Emaki has no window
//! of its own for it: each frame comes as a surface of graphics memory the
//! two apps share, painted here in its place among everything else, and
//! what the pointer and the keyboard do in that place is handed on.

use std::ops::Range;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use futures::StreamExt as _;
use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_component::{v_flex, ActiveTheme as _};
use serde_json::{json, Value};

use crate::i18n::t;
use crate::sys::EmakiApp;
use crate::widgets::{choice_pill, swallow_click, Press};

/// The panel's width as it first opens, and its least.
pub(crate) const EMAKI_W: f32 = 480.;
pub(crate) const EMAKI_LEAST: f32 = 400.;
/// The round of its sheet's corners.
pub(crate) const SHEET_R: f32 = 10.;
/// The keys that are the window's wherever the keyboard is: what has to do
/// with the window, the vault and the note. Every other is the panel's
/// while the keyboard is in it.
const WINDOWS: &[&str] = &[
    "cmd-shift-a", "cmd-shift-m", "cmd-shift-f", "cmd-shift-b", "cmd-shift-h", "cmd-shift-n", "cmd-shift-o", "cmd-shift-p", "cmd-shift-e", "cmd-shift-w", "cmd-n", "cmd-p", "cmd-k", "cmd-q", "cmd-h", "cmd-alt-h", "cmd-m", "ctrl-cmd-f", "cmd-,",
];
const SITE: &str = "https://emaki.lol";
/// How long Emaki is waited for before it is said that it did not open.
const START_MOST: Duration = Duration::from_secs(25);
/// How often it is looked for while it is not there.
const LOOK_EVERY: Duration = Duration::from_secs(2);
/// Up this long, it did not fall over by itself.
const STEADY: Duration = Duration::from_secs(10);

/// What the panel asks of the window it is in.
pub(crate) enum EmakiEvent {
    /// To be put away.
    Away,
    /// A note or a file of the vault's, followed there.
    Open(PathBuf),
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum State {
    /// Not asked for yet.
    Idle,
    Missing,
    /// One from before it could be a panel.
    Old,
    Starting,
    Up,
    Failed,
}

/// What Emaki said, as the thread that reads it hands it on.
enum Heard {
    Word(Value),
    Frame(crate::sys::Frame),
    Gone,
}

/// Where the caret is in the panel, and whether what has the keyboard
/// there takes words.
#[derive(Clone, Copy, Default, serde::Deserialize)]
#[serde(default)]
struct Caret {
    typing: bool,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

pub(crate) struct EmakiPanel {
    focus: FocusHandle,
    folder: PathBuf,
    look: &'static str,
    state: State,
    to: Option<std::sync::mpsc::Sender<String>>,
    /// Which start of Emaki this is: what an earlier one still says is
    /// passed over.
    run: u32,
    up_at: Option<Instant>,
    looking: Option<Task<()>>,
    open: bool,
    /// What was last drawn there, shown until there is another.
    frame: Option<crate::sys::Frame>,
    /// The room it was last told it has, whether it was told it is seen,
    /// and whether it was told it has the keyboard.
    room: Option<(f32, f32, f32)>,
    seen: bool,
    keys: bool,
    caret: Caret,
    cursor: CursorStyle,
    /// The pointer is over it, and the button held that was pressed there.
    inside: bool,
    held: Option<MouseButton>,
    files_over: bool,
    /// What an input method is composing, as long as it is, and what of it
    /// is chosen; and the key that is on its way to one.
    marked: Option<(usize, Range<usize>)>,
    typed: Option<Keystroke>,
    bounds: Rc<std::cell::Cell<Bounds<Pixels>>>,
    _subs: Vec<Subscription>,
}

impl EventEmitter<EmakiEvent> for EmakiPanel {}

impl Focusable for EmakiPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl EmakiPanel {
    pub(crate) fn new(folder: PathBuf, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let focus = cx.focus_handle();
        let me = cx.weak_entity();
        // Before any binding of the window's hears them.
        let keys = cx.intercept_keystrokes(move |e, window, cx| {
            if me.update(cx, |this, _| this.key(&e.keystroke, window)).unwrap_or(false) {
                cx.stop_propagation();
            }
        });
        let subs = vec![
            keys,
            cx.on_focus(&focus, window, |_, _, cx| cx.notify()),
            cx.on_blur(&focus, window, |_, _, cx| cx.notify()),
            cx.observe_window_activation(window, |_, _, cx| cx.notify()),
            cx.observe_window_visibility(window, |_, _, _, cx| cx.notify()),
        ];
        Self {
            focus,
            folder,
            look: "light",
            state: State::Idle,
            to: None,
            run: 0,
            up_at: None,
            looking: None,
            open: false,
            frame: None,
            room: None,
            seen: false,
            keys: false,
            caret: Caret::default(),
            cursor: CursorStyle::Arrow,
            inside: false,
            held: None,
            files_over: false,
            marked: None,
            typed: None,
            bounds: Default::default(),
            _subs: subs,
        }
    }

    fn tell(&self, word: Value) {
        if let Some(to) = &self.to {
            let _ = to.send(word.to_string());
        }
    }

    /// The vault's folder, when another is opened: its sessions are all
    /// the panel has.
    pub(crate) fn set_folder(&mut self, folder: PathBuf) {
        if self.folder != folder {
            self.tell(json!({ "folder": folder }));
            self.folder = folder;
        }
    }

    /// The place opened or put away. Emaki goes on running behind a place
    /// put away, its sessions with it, until Onyx quits.
    pub(crate) fn set_open(&mut self, open: bool, cx: &mut Context<Self>) {
        self.open = open;
        if open && self.to.is_none() {
            self.look_for(cx);
        }
        cx.notify();
    }

    // -- starting it ----------------------------------------------------------

    /// Emaki looked for and started, or what is missing said, and looked
    /// for again every little while until it is there.
    fn look_for(&mut self, cx: &mut Context<Self>) {
        match crate::sys::emaki_app() {
            EmakiApp::Here(app) => {
                self.looking = None;
                self.start(&app, cx);
                return;
            }
            EmakiApp::Old => self.state = State::Old,
            EmakiApp::Missing => self.state = State::Missing,
        }
        self.looking = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(LOOK_EVERY).await;
            let _ = this.update(cx, |this, cx| {
                if this.open && this.to.is_none() {
                    this.look_for(cx);
                }
            });
        }));
        cx.notify();
    }

    fn start(&mut self, app: &Path, cx: &mut Context<Self>) {
        self.run += 1;
        self.state = State::Starting;
        (self.room, self.seen, self.keys) = (None, false, false);
        let run = self.run;
        let (tx, mut rx) = futures::channel::mpsc::unbounded();
        let (to, words) = std::sync::mpsc::channel();
        let _ = to.send(json!({ "hello": { "app": "onyx", "folder": self.folder, "look": self.look, "opens": opens() } }).to_string());
        self.to = Some(to);
        if let Err(e) = link::start(app, words, tx) {
            eprintln!("onyx: emaki: {e}");
            self.gone(cx);
            return;
        }
        cx.spawn(async move |this, cx| {
            while let Some(heard) = rx.next().await {
                let known = this.update(cx, |this, cx| {
                    if this.run == run {
                        this.heard(heard, cx);
                    }
                    this.run == run
                });
                if !known.unwrap_or(false) {
                    break;
                }
            }
        })
        .detach();
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(START_MOST).await;
            let _ = this.update(cx, |this, cx| {
                if this.run == run && this.state == State::Starting {
                    this.gone(cx);
                }
            });
        })
        .detach();
        cx.notify();
    }

    /// Emaki ended, or never came. One that was up a while (it was
    /// replaced by a newer one, say) is started again at once, its last
    /// frame standing meanwhile; else it is said, and started when asked.
    fn gone(&mut self, cx: &mut Context<Self>) {
        let again = self.open && self.up_at.take().is_some_and(|at| at.elapsed() > STEADY);
        self.run += 1;
        self.to = None;
        self.caret = Caret::default();
        self.marked = None;
        if again {
            self.look_for(cx);
        } else {
            self.frame = None;
            self.state = if self.open { State::Failed } else { State::Idle };
        }
        cx.notify();
    }

    fn heard(&mut self, heard: Heard, cx: &mut Context<Self>) {
        let word = match heard {
            Heard::Gone => return self.gone(cx),
            Heard::Frame(frame) => {
                // Those before it is ready are of a page still being made.
                if self.state == State::Up {
                    self.frame = Some(frame);
                    cx.notify();
                }
                return;
            }
            Heard::Word(word) => word,
        };
        let Some((what, said)) = word.as_object().and_then(|o| o.iter().next()) else { return };
        match what.as_str() {
            "ready" => {
                self.state = State::Up;
                self.up_at = Some(Instant::now());
                cx.notify();
            }
            "caret" => {
                let was = self.caret.typing;
                self.caret = serde_json::from_value(said.clone()).unwrap_or_default();
                if was != self.caret.typing {
                    cx.notify();
                }
            }
            "cursor" => {
                self.cursor = cursor(said.as_str().unwrap_or_default());
                cx.notify();
            }
            "choose" => {
                let chosen = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: true, prompt: None });
                cx.spawn(async move |this, cx| {
                    let Some(paths) = chosen.await.ok().and_then(Result::ok).flatten() else { return };
                    let _ = this.update(cx, |this, _| this.tell(json!({ "chosen": paths })));
                })
                .detach();
            }
            "away" => cx.emit(EmakiEvent::Away),
            "open" => cx.emit(EmakiEvent::Open(said.as_str().map(PathBuf::from).unwrap_or_default())),
            // A newer Emaki's word that this Onyx does not know.
            _ => {}
        }
    }

    // -- what it is told ------------------------------------------------------

    /// What has changed since it was last told: the look, whether it is
    /// seen, whether it has the keyboard. At each draw.
    fn sync(&mut self, window: &Window, cx: &App) {
        let look = if cx.theme().mode.is_dark() { "dark" } else { "light" };
        if look != self.look {
            self.look = look;
            self.tell(json!({ "look": look }));
        }
        if self.to.is_none() {
            return;
        }
        let seen = self.open && window.visibility() == WindowVisibility::Visible;
        if seen != self.seen {
            self.seen = seen;
            self.tell(json!({ "show": seen }));
        }
        let keys = self.open && self.focus.is_focused(window) && window.is_window_active();
        if keys != self.keys {
            self.keys = keys;
            self.tell(json!({ "focus": keys }));
        }
    }

    /// The room it has, as it is laid out.
    fn placed(&mut self, b: Bounds<Pixels>, scale: f32) {
        self.bounds.set(b);
        let room = (f32::from(b.size.width).round(), f32::from(b.size.height).round(), scale);
        if self.to.is_some() && self.room != Some(room) && room.0 >= 1. && room.1 >= 1. {
            self.room = Some(room);
            self.tell(json!({ "room": { "w": room.0, "h": room.1, "scale": scale } }));
        }
    }

    /// A place in the window, as the panel counts it.
    fn at(&self, p: Point<Pixels>) -> (f32, f32) {
        let o = self.bounds.get().origin;
        (f32::from(p.x - o.x), f32::from(p.y - o.y))
    }

    fn mouse(&self, does: &str, p: Point<Pixels>, b: Option<MouseButton>, clicks: usize, held: &Modifiers) {
        let (x, y) = self.at(p);
        self.tell(json!({ "mouse": { "does": does, "x": x, "y": y, "button": b.and_then(button), "clicks": clicks, "mods": mods(held) } }));
    }

    fn wheel(&self, e: &ScrollEvent) {
        let (x, y) = self.at(e.position);
        let (dx, dy, lines) = match e.delta {
            ScrollDelta::Pixels(d) => (f32::from(d.x), f32::from(d.y), false),
            ScrollDelta::Lines(d) => (d.x, d.y, true),
        };
        let phase = match e.touch_phase {
            TouchPhase::Started => "began",
            TouchPhase::Moved => "moved",
            _ => "ended",
        };
        self.tell(json!({ "wheel": { "x": x, "y": y, "dx": dx, "dy": dy, "lines": lines, "phase": phase, "mods": mods(&e.modifiers) } }));
    }

    /// A key while the keyboard is in the panel, before the window's own
    /// bindings: whether it went to the panel. One that types a character
    /// goes by the system's way for it, so an input method has it first,
    /// and comes back as words.
    fn key(&mut self, stroke: &Keystroke, window: &Window) -> bool {
        self.typed = None;
        if self.to.is_none() || !self.focus.is_focused(window) || self.state != State::Up {
            return false;
        }
        let name = stroke.unparse(OperatingSystem::Mac);
        if WINDOWS.iter().any(|k| Keystroke::parse_with_os(k, OperatingSystem::Mac).is_ok_and(|k| k.key == stroke.key && k.modifiers == stroke.modifiers)) {
            return false;
        }
        if self.caret.typing && types(stroke) {
            self.typed = Some(stroke.clone());
            return false;
        }
        self.tell(json!({ "key": { "key": name, "types": stroke.key_char } }));
        true
    }

    fn mouse_down(&mut self, e: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.held = Some(e.button);
        if !self.focus.is_focused(window) {
            window.focus(&self.focus, cx);
            // Told before the press, so the press is a press in a panel
            // that has the keyboard.
            self.sync(window, cx);
        }
        self.mouse("down", e.position, Some(e.button), e.click_count, &e.modifiers);
    }

    // -- what there is to say while it is not there ----------------------------

    fn words(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if self.frame.is_some() {
            return None;
        }
        let theme = cx.theme().clone();
        let icon = |k: f32| img("icon/emaki.png").size(px(64.)).opacity(k);
        let (title, line, press) = match self.state {
            State::Idle => return None,
            State::Starting | State::Up => return Some(icon(0.35).into_any_element()),
            State::Missing => (t("Emaki isn't installed"), Some(t("Download it and move it to Applications. It opens here once it's there.")), ("icons/download.svg", t("Download Emaki"), Press::Primary)),
            State::Old => (t("Your Emaki needs an update"), Some(t("Update it in Emaki's settings, under About. It opens here once it's done.")), ("icons/external-link.svg", t("Open Emaki"), Press::Primary)),
            State::Failed => (t("Emaki didn't open"), None, ("icons/refresh.svg", t("Try Again"), Press::Quiet)),
        };
        let state = self.state;
        let pill = choice_pill("emaki-go", press.0, press.1, press.2, false, &theme).on_click(cx.listener(move |this, _, window, cx| {
            swallow_click(window, cx);
            match state {
                State::Missing => crate::sys::open(SITE),
                State::Old => crate::sys::open_emaki(),
                _ => this.look_for(cx),
            }
        }));
        Some(
            v_flex()
                .max_w(px(300.))
                .px(px(20.))
                .gap(px(8.))
                .items_center()
                .child(icon(1.))
                .child(div().mt(px(6.)).text_size(px(15.)).font_weight(FontWeight::MEDIUM).text_center().child(title))
                .children(line.map(|l| div().text_size(px(13.)).text_center().text_color(theme.muted_foreground).child(l)))
                .child(div().mt(px(8.)).child(pill))
                .into_any_element(),
        )
    }
}

impl Render for EmakiPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync(window, cx);
        let me = cx.entity();
        // The wheel in it is its own: the router keeps a gesture begun in
        // it with it (`scroll.rs`).
        if let Some(router) = cx.try_global::<crate::scroll::Router>().filter(|_| self.frame.is_some()) {
            let this = me.downgrade();
            router.0.name_own(self.bounds.clone(), Rc::new(move |e, _, cx| {
                let _ = this.update(cx, |this, _| this.wheel(e));
            }));
        }
        let up = self.state == State::Up && self.frame.is_some();
        div()
            .id("emaki")
            .size_full()
            .track_focus(&self.focus)
            .relative()
            .flex()
            .items_center()
            .justify_center()
            .children(self.words(cx))
            .on_key_up(cx.listener(|this, e: &KeyUpEvent, _, _| this.tell(json!({ "key_up": { "key": e.keystroke.unparse(OperatingSystem::Mac) } }))))
            .on_modifiers_changed(cx.listener(|this, e: &ModifiersChangedEvent, window, _| {
                if this.focus.is_focused(window) {
                    this.tell(json!({ "mods": mods(&e.modifiers) }));
                }
            }))
            .when(up, |d| {
                d.on_scroll(cx.listener(|this, e: &ScrollEvent, _, cx| {
                    this.wheel(e);
                    cx.stop_propagation();
                }))
                .on_drag_move::<ExternalPaths>(cx.listener(|this, e: &DragMoveEvent<ExternalPaths>, _, cx| {
                    let over = e.bounds.contains(&e.event.position);
                    if over || this.files_over {
                        let (x, y) = this.at(e.event.position);
                        let paths = e.drag(cx).paths().to_vec();
                        this.tell(json!({ "files": { "does": if over { "over" } else { "out" }, "x": x, "y": y, "paths": paths } }));
                        this.files_over = over;
                    }
                }))
                .on_drop(cx.listener(|this, paths: &ExternalPaths, window, _| {
                    let (x, y) = this.at(window.mouse_position());
                    this.files_over = false;
                    this.tell(json!({ "files": { "does": "drop", "x": x, "y": y, "paths": paths.paths() } }));
                }))
            })
            .child(
                canvas(
                    {
                        let me = me.clone();
                        move |bounds, window, cx| {
                            let scale = window.scale_factor();
                            me.update(cx, |this, _| this.placed(bounds, scale));
                            window.insert_hitbox(bounds, HitboxBehavior::Normal)
                        }
                    },
                    move |bounds, hitbox, window, cx| {
                        let (focus, frame, shape, typing) = {
                            let this = me.read(cx);
                            (this.focus.clone(), this.frame.clone(), this.cursor, this.caret.typing)
                        };
                        let Some(frame) = frame.filter(|_| up) else { return };
                        window.with_content_mask(Some(ContentMask { bounds }), |window| {
                            frame.paint(bounds.origin, window);
                            // A surface has square corners, and its sheet
                            // round ones: the page's ground over what is
                            // past the curve, as the sheet's edge runs.
                            let r = px(SHEET_R - 1.);
                            window.paint_quad(quad(bounds.dilate(r), r * 2., transparent_black(), r, crate::shell::page_ground(cx.theme()), BorderStyle::default()));
                        });
                        window.set_cursor_style(shape, &hitbox);
                        if typing {
                            window.handle_input(&focus, ElementInputHandler::new(bounds, me.clone()), cx);
                        }
                        listen(&me, hitbox, window);
                    },
                )
                .absolute()
                .inset_0(),
            )
    }
}

/// The pointer over the panel, and wherever it goes with a button held
/// that was pressed in it.
fn listen(me: &Entity<EmakiPanel>, hitbox: Hitbox, window: &mut Window) {
    let (this, at) = (me.clone(), hitbox.clone());
    window.on_mouse_event(move |e: &MouseDownEvent, phase, window, cx| {
        if phase == DispatchPhase::Bubble && at.is_hovered(window) {
            this.update(cx, |this, cx| this.mouse_down(e, window, cx));
            cx.stop_propagation();
        }
    });
    let this = me.clone();
    window.on_mouse_event(move |e: &MouseUpEvent, phase, _, cx| {
        if phase == DispatchPhase::Capture {
            this.update(cx, |this, _| {
                if this.held == Some(e.button) {
                    this.held = None;
                    this.mouse("up", e.position, Some(e.button), e.click_count, &e.modifiers);
                }
            });
        }
    });
    let (this, at) = (me.clone(), hitbox);
    window.on_mouse_event(move |e: &MouseMoveEvent, phase, window, cx| {
        if phase != DispatchPhase::Capture {
            return;
        }
        let over = at.is_hovered(window);
        this.update(cx, |this, _| {
            // Another thing's drag is nothing of the panel's.
            if this.held.is_some() && e.pressed_button.is_none() {
                this.held = None;
            }
            if this.held.is_some() || (over && e.pressed_button.is_none()) {
                this.inside = true;
                this.mouse("move", e.position, this.held, 1, &e.modifiers);
            } else if std::mem::take(&mut this.inside) {
                this.mouse("out", e.position, None, 1, &e.modifiers);
            }
        });
    });
}

/// Words on their way to the panel, from the keys or an input method. What
/// is written there is Emaki's and is not known here, so the system is
/// told of nothing but what is being composed, and where the caret is.
impl EntityInputHandler for EmakiPanel {
    fn text_for_range(&mut self, _: Range<usize>, _: &mut Option<Range<usize>>, _: &mut Window, _: &mut Context<Self>) -> Option<String> {
        None
    }

    fn selected_text_range(&mut self, _: bool, _: &mut Window, _: &mut Context<Self>) -> Option<UTF16Selection> {
        Some(UTF16Selection { range: self.marked.as_ref().map(|(_, chosen)| chosen.clone()).unwrap_or_default(), reversed: false })
    }

    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        self.marked.as_ref().map(|(n, _)| 0..*n)
    }

    fn unmark_text(&mut self, _: &mut Window, _: &mut Context<Self>) {
        if self.marked.take().is_some() {
            self.tell(json!({ "unmark": true }));
        }
    }

    fn replace_text_in_range(&mut self, _: Option<Range<usize>>, text: &str, _: &mut Window, _: &mut Context<Self>) {
        let composed = self.marked.take().is_some();
        // A letter just as its key types it is the key, which a list or a
        // question in the panel may want before it is a letter.
        match self.typed.take().filter(|k| !composed && k.key_char.as_deref() == Some(text)) {
            Some(k) => self.tell(json!({ "key": { "key": k.unparse(OperatingSystem::Mac), "types": text } })),
            None => self.tell(json!({ "text": text })),
        }
    }

    fn replace_and_mark_text_in_range(&mut self, _: Option<Range<usize>>, text: &str, chosen: Option<Range<usize>>, _: &mut Window, _: &mut Context<Self>) {
        let n = text.encode_utf16().count();
        let chosen = chosen.unwrap_or(n..n);
        self.tell(json!({ "mark": { "text": text, "from": chosen.start, "to": chosen.end } }));
        self.marked = (n > 0).then_some((n, chosen));
    }

    fn bounds_for_range(&mut self, _: Range<usize>, at: Bounds<Pixels>, _: &mut Window, _: &mut Context<Self>) -> Option<Bounds<Pixels>> {
        let c = self.caret;
        Some(Bounds::new(at.origin + point(px(c.x), px(c.y)), size(px(c.w), px(c.h))))
    }

    fn character_index_for_point(&mut self, _: Point<Pixels>, _: &mut Window, _: &mut Context<Self>) -> Option<usize> {
        None
    }
}

/// Whether a key types a character: one with a printed one, and no
/// modifier that makes it a command.
fn types(k: &Keystroke) -> bool {
    let m = &k.modifiers;
    !m.control && !m.platform && !m.function && k.key_char.as_ref().is_some_and(|c| !c.is_empty() && !c.chars().any(char::is_control))
}

fn mods(m: &Modifiers) -> String {
    [(m.control, "ctrl"), (m.alt, "alt"), (m.shift, "shift"), (m.platform, "cmd"), (m.function, "fn")].iter().filter(|(on, _)| *on).map(|(_, n)| *n).collect::<Vec<_>>().join("-")
}

fn button(b: MouseButton) -> Option<&'static str> {
    match b {
        MouseButton::Left => Some("left"),
        MouseButton::Right => Some("right"),
        MouseButton::Middle => Some("middle"),
        _ => None,
    }
}

/// The pointer's shape by CSS's name for it.
fn cursor(name: &str) -> CursorStyle {
    match name {
        "text" => CursorStyle::IBeam,
        "vertical-text" => CursorStyle::IBeamCursorForVerticalLayout,
        "crosshair" => CursorStyle::Crosshair,
        "grabbing" => CursorStyle::ClosedHand,
        "grab" => CursorStyle::OpenHand,
        "pointer" => CursorStyle::PointingHand,
        "ew-resize" => CursorStyle::ResizeLeftRight,
        "ns-resize" => CursorStyle::ResizeUpDown,
        "nwse-resize" => CursorStyle::ResizeUpLeftDownRight,
        "nesw-resize" => CursorStyle::ResizeUpRightDownLeft,
        "col-resize" => CursorStyle::ResizeColumn,
        "row-resize" => CursorStyle::ResizeRow,
        "not-allowed" => CursorStyle::OperationNotAllowed,
        "alias" => CursorStyle::DragLink,
        "copy" => CursorStyle::DragCopy,
        "context-menu" => CursorStyle::ContextualMenu,
        _ => CursorStyle::Arrow,
    }
}

/// The kinds of file a tab here shows, for Emaki to hand over.
fn opens() -> Vec<&'static str> {
    onyx_core::vault::NOTE_EXTS.iter().chain(onyx_core::vault::PICTURE_EXTS).copied().chain(["pdf"]).collect()
}

/// The socket Onyx listens at and the Emaki started for it.
#[cfg(unix)]
mod link {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::net::{UnixListener, UnixStream};

    type Words = std::sync::mpsc::Receiver<String>;
    type Ears = futures::channel::mpsc::UnboundedSender<Heard>;

    pub(super) fn start(app: &Path, words: Words, ears: Ears) -> std::io::Result<()> {
        // In the system's folder of this person's alone.
        let at = std::env::temp_dir().join(format!("onyx-{}-emaki.sock", std::process::id()));
        let _ = std::fs::remove_file(&at);
        let listener = UnixListener::bind(&at)?;
        crate::sys::start_emaki(app, &at)?;
        std::thread::spawn(move || {
            let Ok((there, _)) = listener.accept() else { return };
            let _ = std::fs::remove_file(&at);
            let Ok(back) = there.try_clone() else { return };
            std::thread::spawn(move || write(there, words));
            read(back, &ears);
            let _ = ears.unbounded_send(Heard::Gone);
        });
        Ok(())
    }

    fn write(mut to: UnixStream, words: Words) {
        while let Ok(word) = words.recv() {
            if to.write_all(format!("{word}\n").as_bytes()).is_err() {
                return;
            }
        }
        // Nobody left to speak for: Emaki is told by the end of it.
        let _ = to.shutdown(std::net::Shutdown::Both);
    }

    fn read(from: UnixStream, ears: &Ears) {
        for line in BufReader::new(from).lines().map_while(Result::ok) {
            let Ok(word) = serde_json::from_str::<Value>(&line) else { continue };
            // A frame is taken hold of as it is said: Emaki lets go of one
            // that nobody holds.
            let heard = match word.get("frame") {
                Some(f) => {
                    let of = |k: &str| f.get(k).and_then(Value::as_f64).unwrap_or(0.);
                    match crate::sys::Frame::new(of("surface") as u32, of("scale") as f32) {
                        Some(frame) => Heard::Frame(frame),
                        None => continue,
                    }
                }
                None => Heard::Word(word),
            };
            if ears.unbounded_send(heard).is_err() {
                return;
            }
        }
    }
}
#[cfg(not(unix))]
mod link {
    use super::*;
    pub(super) fn start(_: &Path, _: std::sync::mpsc::Receiver<String>, _: futures::channel::mpsc::UnboundedSender<Heard>) -> std::io::Result<()> {
        Err(std::io::ErrorKind::Unsupported.into())
    }
}

#[cfg(test)]
mod tests {
    use super::{cursor, mods, types, WINDOWS};
    use gpui::{CursorStyle, Keystroke, Modifiers, OperatingSystem};

    #[test]
    fn a_letter_is_typed_and_a_command_is_not() {
        let key = |k: &str, c: Option<&str>| {
            let mut k = Keystroke::parse_with_os(k, OperatingSystem::Mac).unwrap();
            k.key_char = c.map(str::to_string);
            k
        };
        assert!(types(&key("a", Some("a"))) && types(&key("alt-a", Some("å"))) && types(&key("space", Some(" "))));
        assert!(!types(&key("cmd-a", Some("a"))) && !types(&key("enter", Some("\n"))) && !types(&key("left", None)));
    }

    #[test]
    fn the_windows_keys_are_keys() {
        for k in WINDOWS {
            assert!(Keystroke::parse_with_os(k, OperatingSystem::Mac).is_ok(), "{k}");
        }
    }

    #[test]
    fn modifiers_and_the_pointer_go_by_name() {
        assert_eq!(mods(&Modifiers { platform: true, shift: true, ..Default::default() }), "shift-cmd");
        assert_eq!(mods(&Modifiers::default()), "");
        assert_eq!(cursor("text"), CursorStyle::IBeam);
        assert_eq!(cursor("a-newer-one"), CursorStyle::Arrow);
    }
}
