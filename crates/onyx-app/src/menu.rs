//! A menu of the app's own: at a right click, or dropped down from a
//! pill. A small card at the pointer, kept inside the window, over a
//! clear sheet any click or Escape puts away. Each choice has an icon
//! before its words, from what it does, so the words stand in one column;
//! choices of one kind stand together with a line between the groups; and
//! the card is as wide as its longest choice and no wider. `docs/design.md`
//! has the order the groups go in.
//!
//! It fades in over `MENU_IN` and out over `MENU_OUT`, where it stands: what was closed
//! is kept for that moment and drawn once more, taking no click. Both are
//! drawn off the menu's own clock (`Menu::born`, `Menus::gone`), on the
//! card itself, so a row keeps its id from coming to going. The
//! toolkit's own popover has no way out but at once, which is why this
//! is the app's.
//!
//! A line may open a second menu of its own (`Entry::More`): beside the
//! card as the pointer comes to it or at a press, its first line level
//! with the one it is of; on a compact window, which has no room beside
//! the card, in the card's place, with a line at its head to go back by.
//!
//! While it is open the keyboard is its own (`by_key`): the arrows, Home and
//! End go from choice to choice, → into a second menu or along a row of
//! icons and ← back, a letter goes to the next choice that begins with it, ↩
//! takes the one lit and Escape puts it away, and no key reaches what is
//! under it. A shortcut with ⌘ puts it away and does what it does. A menu
//! with more than its room is cut at a whole line and scrolls.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_component::input::InputState;
use gpui_component::scroll::ScrollableElement as _;
use gpui_component::{h_flex, v_flex, ActiveTheme as _, Icon, Sizable as _};

use crate::i18n::t;
use crate::widgets::{float_shadow_at, ground, hover_layer, lift, swallow_click, Flyout, Lights as _, MENU_IN, MENU_OUT};

/// What a vault's line in a list answers a right press with, for its menu.
pub const ROW: &str = "vault-row";

/// One line of a menu.
#[derive(Clone)]
pub enum Entry {
    /// A choice: what it is answered by, its icon, its words, and whether
    /// its icon is a picture in its own colors (a flag) rather than an
    /// icon in the ink.
    Choice { id: SharedString, icon: &'static str, label: SharedString, picture: bool, chosen: bool },
    /// A choice that takes something away, last and in the danger's ink.
    Danger { id: SharedString, icon: &'static str, label: SharedString },
    /// A vault, with its mark in the icon's place (`library::Badge`).
    /// `place` is where it is kept, pale at the line's end.
    /// A right press on it is answered as `ROW` of its id.
    Mark { id: SharedString, mark: crate::shell::library::Badge, label: SharedString, place: SharedString, chosen: bool },
    /// A vault whose name is being written, on its own line. While there is
    /// one the keys are the field's, and Esc is answered as `ROW` of nothing.
    Naming { id: SharedString, mark: crate::shell::library::Badge, input: Entity<InputState>, refused: bool },
    /// Where what the menu is of stands, on its first line: an icon, the
    /// folders, and the name. Nothing to press.
    Place { icon: &'static str, parents: SharedString, name: SharedString },
    /// Something said where a choice would be, pale: nothing to press.
    Quiet { id: SharedString, icon: &'static str, label: SharedString },
    /// A line that opens a menu of its own.
    More { id: SharedString, icon: &'static str, label: SharedString, items: Vec<Entry> },
    /// A place in a note: the note, and where in it, said at the line's end.
    At { id: SharedString, label: SharedString, place: SharedString },
    /// The line between two groups.
    Rule,
}

impl Entry {
    fn id(&self) -> Option<&SharedString> {
        match self {
            Entry::Choice { id, .. } | Entry::Danger { id, .. } | Entry::Mark { id, .. } | Entry::Naming { id, .. } | Entry::Quiet { id, .. } | Entry::More { id, .. } | Entry::At { id, .. } => Some(id),
            Entry::Place { .. } | Entry::Rule => None,
        }
    }

    fn label(&self) -> Option<&SharedString> {
        match self {
            Entry::Choice { label, .. } | Entry::Danger { label, .. } | Entry::Mark { label, .. } | Entry::More { label, .. } | Entry::At { label, .. } => Some(label),
            Entry::Naming { .. } | Entry::Quiet { .. } | Entry::Place { .. } | Entry::Rule => None,
        }
    }

    /// What it is answered by, where a press on it is an answer.
    fn answer(&self) -> Option<SharedString> {
        match self {
            Entry::Naming { .. } | Entry::Quiet { .. } | Entry::More { .. } => None,
            _ => self.id().cloned(),
        }
    }

    pub fn choice(id: impl Into<SharedString>, icon: &'static str, label: impl Into<SharedString>) -> Self {
        Entry::Choice { id: id.into(), icon, label: label.into(), picture: false, chosen: false }
    }

    /// `Place`, its folders cut from their front to the last of them that
    /// fit the line a menu has for it.
    pub fn place(icon: &'static str, parents: &str, name: &str) -> Self {
        let (parents, name) = Self::fit(parents, name, 44);
        Entry::Place { icon, parents: parents.into(), name: name.into() }
    }

    /// A path's folders and its name, no longer than `most` letters.
    pub fn fit(parents: &str, name: &str, most: usize) -> (String, String) {
        let room = most.saturating_sub(name.chars().count());
        let mut left = parents;
        while left.chars().count() > room {
            match left.trim_end_matches('/').split_once('/') {
                Some((first, _)) => left = &left[first.len() + 1..],
                None => {
                    left = "";
                    break;
                }
            }
        }
        let parents = if left.len() < parents.len() { format!("…/{left}") } else { left.to_string() };
        let name = if name.chars().count() > most { name.chars().take(most - 1).chain(['…']).collect() } else { name.to_string() };
        (parents, name)
    }

    pub fn danger(id: impl Into<SharedString>, icon: &'static str, label: impl Into<SharedString>) -> Self {
        Entry::Danger { id: id.into(), icon, label: label.into() }
    }
}

/// A text's menu, in a note or a field: Cut and Copy with a selection,
/// and Paste with something to paste, over Select All. `Cut` and `Paste`
/// are left out by a text that takes no change.
pub fn edit_entries(selection: bool, clipboard: bool, locked: bool) -> Vec<Entry> {
    let mut items = Vec::new();
    if selection && !locked {
        items.push(Entry::choice("cut", "icons/scissors.svg", t("Cut")));
    }
    if selection {
        items.push(Entry::choice("copy", "icons/copy.svg", t("Copy")));
    }
    if clipboard && !locked {
        items.push(Entry::choice("paste", "icons/clipboard.svg", t("Paste")));
    }
    if !items.is_empty() {
        items.push(Entry::Rule);
    }
    items.push(Entry::choice("select-all", "icons/select-all.svg", t("Select All")));
    items
}

/// A choice from `edit_entries`, sent to the text it was opened on, which
/// takes the keyboard for it: what was selected has to show, and a paste
/// is typed on from.
pub fn do_edit(id: &str, focus: &FocusHandle, window: &mut Window, cx: &mut App) {
    use gpui_component::input::{Copy, Cut, Paste, SelectAll};
    window.focus(focus, cx);
    match id {
        "cut" => focus.dispatch_action(&Cut, window, cx),
        "copy" => focus.dispatch_action(&Copy, window, cx),
        "paste" => focus.dispatch_action(&Paste, window, cx),
        "select-all" => focus.dispatch_action(&SelectAll, window, cx),
        _ => {}
    }
}

#[derive(Clone)]
pub struct Menu {
    /// Which menu it is, for the view that answers its choices.
    pub what: &'static str,
    pub at: Point<Pixels>,
    /// What keeps it by the control it dropped from, wherever that goes.
    hung: Hung,
    /// The menu's corner that stands at `at`: its top left, or a bottom
    /// corner for a menu that rises from what opened it.
    pub corner: Anchor,
    /// Its width, where it is to be as wide as what opened it; else its rows'.
    pub width: Option<Pixels>,
    /// Its least width, where it drops from a control: as wide as the
    /// control, or its rows' where they are wider.
    pub least: Option<Pixels>,
    pub entries: Vec<Entry>,
    /// When it was first drawn: its coming is drawn off this, from the
    /// frame it first shows, as an animation's would be.
    pub born: std::cell::Cell<Option<Instant>>,
    second: Rc<RefCell<Second>>,
    /// The stop the keys are on, and in the second menu when they are there.
    lit: Rc<Cell<Option<usize>>>,
    deep: Rc<Cell<Option<usize>>>,
    /// What takes the keys, from its first draw until it is put away.
    keys: Rc<RefCell<Option<Subscription>>>,
    /// Where its lines are scrolled to, where it has more than its room.
    rows: ScrollHandle,
}

/// What a key does in a menu.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Struck {
    /// The keys are on this line now.
    To(usize),
    Take(usize),
    /// Into the menu this line opens.
    Into(usize),
    /// Back to the menu this one is of, or away.
    Back,
    Away,
    /// Nothing, and what is under the menu does not have it either.
    None,
    /// It is a shortcut of the app's: the menu goes, and the key does what it does.
    Past,
}

/// Whether the keys stop at a line.
fn stops(e: &Entry) -> bool {
    !matches!(e, Entry::Rule | Entry::Place { .. } | Entry::Quiet { .. } | Entry::Naming { .. })
}

/// What a key does among a menu's lines, `lit` being the one it is on.
fn by_key(entries: &[Entry], lit: Option<usize>, key: &Keystroke) -> Struck {
    let m = &key.modifiers;
    if m.platform || m.control || m.function {
        return Struck::Past;
    }
    let lines: Vec<usize> = (0..entries.len()).filter(|ix| stops(&entries[*ix])).collect();
    let (Some(first), Some(last)) = (lines.first().copied(), lines.last().copied()) else {
        return if key.key == "escape" { Struck::Away } else { Struck::None };
    };
    match key.key.as_str() {
        "escape" => Struck::Away,
        "down" => Struck::To(lines.iter().copied().find(|ix| lit.is_none_or(|at| *ix > at)).unwrap_or(first)),
        "up" => Struck::To(lines.iter().rev().copied().find(|ix| lit.is_none_or(|at| *ix < at)).unwrap_or(last)),
        "tab" => by_key(entries, lit, &Keystroke { key: if m.shift { "up" } else { "down" }.into(), modifiers: Modifiers::default(), key_char: None }),
        "home" | "pageup" => Struck::To(first),
        "end" | "pagedown" => Struck::To(last),
        "right" => lit.filter(|line| matches!(entries[*line], Entry::More { .. })).map_or(Struck::None, Struck::Into),
        "left" => Struck::Back,
        "enter" | "space" => match lit {
            Some(line) if matches!(entries[line], Entry::More { .. }) => Struck::Into(line),
            Some(line) => Struck::Take(line),
            None => Struck::None,
        },
        _ => {
            let typed = key.key_char.as_deref().unwrap_or(&key.key).to_lowercase();
            let begins = |ix: &usize| typed.chars().count() == 1 && entries[*ix].label().is_some_and(|l| l.to_lowercase().starts_with(&typed));
            let after = lines.iter().filter(|ix| lit.is_some_and(|at| **ix > at)).chain(lines.iter()).copied().find(|ix| begins(ix));
            after.map_or(Struck::None, Struck::To)
        }
    }
}

/// How tall a line of a menu stands, with the room round it.
fn line_tall(e: &Entry) -> f32 {
    let (in_hand, hand) = (crate::widgets::in_hand(), crate::widgets::hand);
    match e {
        Entry::Rule => hand(9.),
        Entry::Place { .. } => if in_hand { 40. } else { 28. },
        _ => if in_hand { 44. } else { 30. },
    }
}

/// How much of a menu's lines shows at once: all of them, or as many as are
/// whole in `most`, for a line cut in two at the foot reads as a fault.
fn whole_lines(entries: &[Entry], most: f32) -> f32 {
    let mut down = 0.;
    for e in entries {
        if down + line_tall(e) > most {
            return down;
        }
        down += line_tall(e);
    }
    down
}

/// A menu's second level, between draws: the line whose menu is open and
/// when the pointer left it for another, where each such line stands, and
/// how far the second menu is scrolled.
#[derive(Default)]
struct Second {
    open: Option<SharedString>,
    left: Option<Instant>,
    rows: HashMap<SharedString, Bounds<Pixels>>,
    scroll: ScrollHandle,
    /// The card it is drawn on, one for whichever line's menu it holds.
    card: Option<Flyout>,
}

/// How long the pointer may be over other lines on its way to the second
/// menu before that menu goes.
const SECOND_STAYS: Duration = Duration::from_millis(320);
/// The second menu's most: past it, it scrolls.
const SECOND_MOST: f32 = 340.;

/// A view's menu: the one open, and the one going out.
#[derive(Default)]
pub struct Menus {
    pub open: Option<Menu>,
    pub gone: Option<(Menu, Instant)>,
    /// The list the open menu is of a line of, which stays behind it with
    /// that line lit (`show_over`), and is the open one again after it.
    under: Option<Menu>,
    /// The menu going out was over the one open, and goes over it.
    gone_over: bool,
}

/// The choices an iPhone and an iPad have no way to answer, by what
/// answers them, in every menu: there is no file manager to show a file
/// in, no other app to hand one to but by sharing, no container to
/// choose, no printing panel but the share sheet's, and no Export, whose
/// PDF Share makes; and a file's path has nowhere there to be put. Share is
/// theirs alone.
const NOT_HERE: &[&str] = if cfg!(target_os = "ios") { &["reveal", "open-finder", "open-app", "export-pdf", "copy-path", "copy-rel", "copy-paths"] } else { &["share"] };

/// A menu's lines as this system has them: the choices of `NOT_HERE`
/// left out, and no line between groups left at an end or doubled.
fn here(entries: Vec<Entry>) -> Vec<Entry> {
    let mut out: Vec<Entry> = Vec::with_capacity(entries.len());
    for entry in entries {
        match &entry {
            Entry::Choice { id, .. } | Entry::Danger { id, .. } if NOT_HERE.contains(&id.as_ref()) => {}
            Entry::Rule if out.is_empty() || matches!(out.last(), Some(Entry::Rule)) => {}
            _ => out.push(entry),
        }
    }
    if matches!(out.last(), Some(Entry::Rule)) {
        out.pop();
    }
    out
}

impl Menus {
    pub fn show(&mut self, what: &'static str, at: Point<Pixels>, entries: Vec<Entry>) {
        let entries = here(entries);
        // Nothing to choose, no menu.
        if entries.is_empty() {
            return;
        }
        (self.under, self.gone_over) = (None, false);
        self.open = Some(Menu { what, at, hung: Hung::default(), corner: Anchor::TopLeft, width: None, least: None, entries, born: Default::default(), second: Default::default(), lit: Default::default(), deep: Default::default(), keys: Default::default(), rows: ScrollHandle::new() });
    }

    /// A line's own menu, over the list that is open: the list stays where it
    /// is, the line lit. Another line's menu takes this one's place.
    pub fn show_over(&mut self, line: &str, what: &'static str, at: Point<Pixels>, entries: Vec<Entry>) {
        let list = self.under.take().or_else(|| self.open.take());
        self.show(what, at, entries);
        if let Some(m) = &list {
            m.keys.take();
            m.lit.set(m.entries.iter().position(|e| e.id().is_some_and(|id| id.as_ref() == line)));
        }
        self.under = list;
    }

    /// Whether a list is there, a line's menu over it or not.
    pub fn lists(&self, what: &str) -> bool {
        self.open.iter().chain(self.under.iter()).any(|m| m.what == what)
    }

    /// The lines of the menu open changed, the menu staying as it is.
    pub fn say_again(&mut self, what: &str, entries: Vec<Entry>) -> bool {
        let Some(m) = self.open.as_mut().filter(|m| m.what == what) else { return false };
        m.entries = here(entries);
        m.lit.set(None);
        // Taken anew at the next draw, for these lines.
        m.keys.take();
        true
    }

    /// A line of the menu open said anew, when what it was to say is
    /// known: the menu stays as it is around it.
    pub fn retell(&mut self, what: &'static str, entry: Entry) {
        let Some(m) = self.open.as_mut().filter(|m| m.what == what) else { return };
        if let Some(line) = m.entries.iter_mut().find(|e| e.id().is_some() && e.id() == entry.id()) {
            *line = entry;
        }
    }

    /// The same, dropped from under a control that stands at `under`:
    /// its top left a little below the control's bottom left, as wide as
    /// the control at least.
    pub fn show_under(&mut self, what: &'static str, under: Bounds<Pixels>, entries: Vec<Entry>) {
        self.show(what, point(under.origin.x, under.bottom() + px(4.)), entries);
        if let Some(m) = self.open.as_mut() {
            m.least = Some(under.size.width);
        }
    }

    /// The same, the menu's bottom left at `at`, so it rises from there,
    /// `width` wide where it is given.
    pub fn show_above(&mut self, what: &'static str, at: Point<Pixels>, width: Option<Pixels>, entries: Vec<Entry>) {
        self.show(what, at, entries);
        if let Some(m) = self.open.as_mut() {
            m.corner = Anchor::BottomLeft;
            m.width = width;
        }
    }

    /// Put the open menu away, keeping it for its going. A list it was over is
    /// the open one again.
    pub fn close<V: 'static>(&mut self, cx: &mut Context<V>) {
        if let Some(m) = self.open.take() {
            m.keys.take();
            self.gone = Some((m, Instant::now()));
            self.open = self.under.take();
            self.gone_over = self.open.is_some();
            if let Some(list) = &self.open {
                list.lit.set(None);
            }
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(MENU_OUT + Duration::from_millis(20)).await;
                let _ = this.update(cx, |_, cx| cx.notify());
            })
            .detach();
        }
    }

    /// The menu `render` draws: the open one, else the one still going
    /// out. A view that shares its menus with another window asks this
    /// whose it is, never `open` and `gone` apart: a menu gone long ago is
    /// kept, and asked apart it made the window draw the other's menu.
    pub fn drawn(&self) -> Option<&Menu> {
        self.open.as_ref().or_else(|| self.gone.as_ref().filter(|(_, at)| at.elapsed() < MENU_OUT).map(|(m, _)| m))
    }

    /// What to draw over the view: the open menu, or the one going out.
    /// `pick` answers a choice with the menu's `what` and the choice's id.
    #[allow(clippy::type_complexity)]
    pub fn render<V: 'static>(&self, pick: std::rc::Rc<dyn Fn(&mut V, &'static str, SharedString, &mut Window, &mut Context<V>)>, close: std::rc::Rc<dyn Fn(&mut V, &mut Window, &mut Context<V>)>, window: &mut Window, cx: &mut Context<V>) -> Option<AnyElement> {
        if let Some(m) = &self.open {
            if m.keys.borrow().is_none() && !m.entries.iter().any(|e| matches!(e, Entry::Naming { .. })) {
                *m.keys.borrow_mut() = Some(take_keys(m, pick.clone(), close.clone(), window, cx));
            }
            let one = |m: &Menu, how, window: &mut Window, cx: &mut Context<V>| card(m, how, pick.clone(), close.clone(), window, cx);
            if let Some(list) = &self.under {
                // The press that puts the menu away is caught under both, so
                // the list's lines still answer a right one.
                let sheet = off(close.clone(), cx);
                let list = one(list, How::Behind, window, cx);
                return Some(div().absolute().inset_0().child(sheet).child(list).child(one(m, How::Over, window, cx)).into_any_element());
            }
            let list = one(m, How::Here, window, cx);
            let going = self.gone.as_ref().filter(|(_, at)| self.gone_over && at.elapsed() < MENU_OUT);
            return Some(match going {
                Some((over, at)) => div().absolute().inset_0().child(list).child(one(over, How::Going(at.elapsed()), window, cx)).into_any_element(),
                None => list,
            });
        }
        let (m, at) = self.gone.as_ref()?;
        (at.elapsed() < MENU_OUT).then(|| card(m, How::Going(at.elapsed()), pick, close, window, cx))
    }
}

/// How a menu is drawn: the one open; the one open over a list; that list,
/// whose lines answer a right press alone; or one on its way out.
#[derive(Clone, Copy, PartialEq)]
enum How {
    Here,
    Over,
    Behind,
    Going(Duration),
}

/// What is under a menu, all over the window: a press anywhere off the card
/// puts it away; the pointer's hover beside the card is not taken
/// (`widgets::press_off`).
fn off<V: 'static>(close: Rc<dyn Fn(&mut V, &mut Window, &mut Context<V>)>, cx: &mut Context<V>) -> AnyElement {
    crate::widgets::press_off(div().absolute().inset_0().id("menu-sheet"), cx.listener(move |this, _, window, cx| close(this, window, cx))).into_any_element()
}

/// What a choice is answered by.
type Pick<V> = Rc<dyn Fn(&mut V, &'static str, SharedString, &mut Window, &mut Context<V>)>;

/// A Mac window's three lights end this far down.
const LIGHTS: f32 = 44.;

/// A line brought into view, by sum: one out of sight is not made.
fn show_line(rows: &ScrollHandle, entries: &[Entry], ix: usize) {
    let top: f32 = entries[..ix].iter().map(line_tall).sum();
    let (foot, room, at) = (top + line_tall(&entries[ix]), f32::from(rows.bounds().size.height), -f32::from(rows.offset().y));
    if top < at {
        rows.set_offset(point(px(0.), px(-top)));
    } else if room > 0. && foot > at + room {
        rows.set_offset(point(px(0.), px(room - foot)));
    }
}

/// The keys, while the menu is open: before anything under it has them.
fn take_keys<V: 'static>(m: &Menu, pick: Pick<V>, close: Rc<dyn Fn(&mut V, &mut Window, &mut Context<V>)>, window: &Window, cx: &mut Context<V>) -> Subscription {
    let (what, entries, second, first, deep, rows, this) = (m.what, m.entries.clone(), m.second.clone(), m.lit.clone(), m.deep.clone(), m.rows.clone(), cx.weak_entity());
    let home = window.window_handle();
    cx.intercept_keystrokes(move |e, window, cx| {
        if home != window.window_handle() {
            return;
        }
        // The second menu's lines, while the keys are in it.
        let open = second.borrow().open.clone();
        let inner: Option<&Vec<Entry>> = deep.get().and_then(|_| entries.iter().find_map(|e| match e {
            Entry::More { id, items, .. } if Some(id) == open.as_ref() => Some(items),
            _ => None,
        }));
        let (lines, at) = match inner {
            Some(items) => (items, &deep),
            None => (&entries, &first),
        };
        let struck = by_key(lines, at.get(), &e.keystroke);
        if struck != Struck::Past {
            cx.stop_propagation();
        }
        let _ = this.update(cx, |this, cx| {
            match struck {
                Struck::To(line) => {
                    at.set(Some(line));
                    if inner.is_some() { show_line(&second.borrow().scroll, lines, line) } else { show_line(&rows, lines, line) }
                }
                Struck::Into(line) => {
                    if let Entry::More { id, items, .. } = &lines[line] {
                        let mut s = second.borrow_mut();
                        s.left = None;
                        s.open = Some(id.clone());
                        deep.set(items.iter().position(stops));
                    }
                }
                Struck::Back if inner.is_some() => {
                    deep.set(None);
                    second.borrow_mut().open = None;
                }
                Struck::Take(line) => {
                    if let Some(id) = lines[line].answer() {
                        pick(this, what, id, window, cx);
                    }
                }
                Struck::Away | Struck::Past => close(this, window, cx),
                Struck::Back | Struck::None => {}
            }
            cx.notify();
        });
    })
}

/// One line of a menu as drawn. `second` is the menu's own, for a line of
/// its first level; none for one of the second. `on` is
/// whether the keys are on it. `behind`: another menu is over this one, and
/// only a right press on it is answered.
fn line<V: 'static>(entry: &Entry, what: &'static str, on: bool, going: bool, behind: bool, second: Option<&Rc<RefCell<Second>>>, pick: &Pick<V>, cx: &mut Context<V>) -> AnyElement {
    let theme = cx.theme().clone();
    let wash = if theme.mode.is_dark() { theme.foreground.opacity(0.11) } else { theme.sidebar_accent };
    let key = |id: &SharedString| format!("menu-{what}-{id}");
    let compact = crate::widgets::compact();
    // The pointer over another line starts the second menu's going.
    let leave = second.cloned().filter(|_| !compact);
    let leaving = move |d: Stateful<Div>, cx: &mut Context<V>| match leave {
        None => d,
        Some(second) => d.on_hover(cx.listener(move |_, on: &bool, _, cx| {
            if !*on || second.borrow().open.is_none() || second.borrow().left.is_some() {
                return;
            }
            second.borrow_mut().left = Some(Instant::now());
            let second = second.clone();
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(SECOND_STAYS).await;
                let gone = second.borrow().left.is_some_and(|at| at.elapsed() >= SECOND_STAYS);
                if gone {
                    let mut s = second.borrow_mut();
                    s.open = None;
                    s.left = None;
                    drop(s);
                    let _ = this.update(cx, |_, cx| cx.notify());
                }
            })
            .detach();
        })),
    };
    // In a compact window a row is a finger's: 44 high, its words 16.
    let in_hand = crate::widgets::in_hand();
    let hand = crate::widgets::hand;
    match entry.clone() {
        Entry::Quiet { icon, label, .. } => h_flex()
            .h(px(if in_hand { 44. } else { 30. }))
            .pl(px(hand(8.)))
            .pr(px(hand(10.)))
            .gap(px(hand(9.)))
            .items_center()
            .text_size(px(hand(13.)))
            .whitespace_nowrap()
            .text_color(theme.muted_foreground.opacity(0.75))
            .child(Icon::default().path(icon).with_size(px(hand(15.))).text_color(theme.muted_foreground.opacity(0.6)))
            .child(label)
            .into_any_element(),
        Entry::More { id, icon, label, .. } => {
            let Some(second) = second.cloned() else { return div().into_any_element() };
            let open = second.borrow().open.as_ref() == Some(&id);
            let light = key(&id);
            let (over, place, pressed, key) = (second.clone(), second.clone(), second.clone(), id.clone());
            let (over_id, at_id) = (id.clone(), id.clone());
            h_flex()
                .id(ElementId::Name(format!("menu-{what}-{id}").into()))
                .relative()
                .h(px(if in_hand { 44. } else { 30. }))
                .pl(px(hand(8.)))
                .pr(px(hand(6.)))
                .gap(px(hand(9.)))
                .items_center()
                .rounded(px(if crate::glass::on() && in_hand { 13. } else { hand(6.) }))
                .text_size(px(hand(13.)))
                .whitespace_nowrap()
                .text_color(theme.popover_foreground)
                .cursor_pointer()
                .lights_or(light, open && !compact || on, wash, wash)
                .children(crate::widgets::press_light(hand(6.)))
                .child(canvas(move |b, _, _| { place.borrow_mut().rows.insert(at_id.clone(), b); }, |_, _, _, _| ()).absolute().inset_0())
                .child(Icon::default().path(icon).with_size(px(hand(15.))).text_color(theme.muted_foreground))
                .child(div().flex_1().child(label))
                .child(Icon::default().path("icons/chevron-right.svg").with_size(px(hand(13.))).text_color(theme.muted_foreground))
                .when(!going, |d| {
                    d.when(!compact, |d| {
                        d.on_hover(cx.listener(move |_, on: &bool, _, cx| {
                            let mut s = over.borrow_mut();
                            if *on {
                                s.left = None;
                                s.open = Some(over_id.clone());
                                cx.notify();
                            }
                        }))
                    })
                    .on_click(cx.listener(move |_, _, window, cx| {
                        swallow_click(window, cx);
                        let mut s = pressed.borrow_mut();
                        s.left = None;
                        s.open = Some(key.clone());
                        cx.notify();
                    }))
                })
                .into_any_element()
        }
        Entry::At { id, label, place } => {
            let (pick, id2) = (pick.clone(), id.clone());
            h_flex()
                .id(ElementId::Name(format!("menu-{what}-{id}").into()))
                .flex_shrink_0()
                .h(px(if in_hand { 44. } else { 30. }))
                .pl(px(hand(8.)))
                .pr(px(hand(10.)))
                .gap(px(hand(9.)))
                .items_center()
                .rounded(px(if crate::glass::on() && in_hand { 13. } else { hand(6.) }))
                .text_size(px(hand(13.)))
                .whitespace_nowrap()
                .text_color(theme.popover_foreground)
                .cursor_pointer()
                .lights_or(key(&id), on, wash, wash)
                .children(crate::widgets::press_light(hand(6.)))
                .child(Icon::default().path("icons/file-text.svg").with_size(px(hand(15.))).flex_shrink_0().text_color(theme.muted_foreground))
                .child(div().flex_1().min_w_0().max_w(px(hand(240.))).truncate().child(label))
                .child(div().flex_shrink_0().pl(px(hand(8.))).text_size(px(hand(11.5))).text_color(theme.muted_foreground).child(place))
                .when(!going, |d| {
                    d.on_click(cx.listener(move |this, _, window, cx| {
                        swallow_click(window, cx);
                        pick(this, what, id2.clone(), window, cx)
                    }))
                })
                .into_any_element()
        }
        Entry::Naming { id, mark, input, refused } => {
            let pick = pick.clone();
            let rim = if refused { theme.danger } else { theme.primary };
            h_flex()
                .id(ElementId::Name(format!("menu-{what}-{id}").into()))
                .h(px(if in_hand { 44. } else { 30. }))
                .pl(px(hand(8.)))
                .pr(px(hand(10.)))
                .gap(px(hand(9.)))
                .items_center()
                .text_size(px(hand(13.)))
                .text_color(theme.popover_foreground)
                .cursor_text()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(|_, window, cx| swallow_click(window, cx))
                // As any name written in place (`Shell::field_in_place`): Esc
                // gives the name back and goes no further, where the window
                // would put the list away and keep what was typed.
                .key_context(crate::shell::SHEET_CONTEXT)
                .on_action(cx.listener(move |this, _: &crate::shell::Escape, window, cx| pick(this, ROW, "".into(), window, cx)))
                .on_action(|_: &gpui_component::input::Enter, _, _| {})
                .child(div().w(px(hand(15.))).flex().justify_center().child(mark.draw(hand(16.))))
                .child(crate::widgets::name_field(gpui_component::input::Input::new(&input), hand(13.), rim, &theme))
                .into_any_element()
        }
        // The dark palette's border is a shade off the card and cannot be
        // seen on it: a line of the ink, as a hover is.
        Entry::Rule => div().h(px(hand(9.))).flex().items_center().child(div().h(px(1.)).w_full().mx(px(6.)).bg(if theme.mode.is_dark() { theme.foreground.opacity(0.14) } else { theme.border })).into_any_element(),
        Entry::Place { icon, parents, name } => h_flex()
            .h(px(if in_hand { 40. } else { 28. }))
            .pl(px(hand(8.)))
            .pr(px(hand(10.)))
            .gap(px(hand(9.)))
            .items_center()
            .font_family(theme.mono_font_family.clone())
            .text_size(px(hand(11.)))
            .whitespace_nowrap()
            .child(Icon::default().path(icon).with_size(px(hand(15.))).text_color(theme.muted_foreground))
            .child(h_flex().child(div().text_color(theme.muted_foreground).child(parents)).child(div().font_weight(FontWeight::MEDIUM).text_color(theme.popover_foreground).child(name)))
            .into_any_element(),
        entry => {
            // In the dark appearance the palette's hover is a shade off the
            // card and cannot be seen: a wash of the ink is.
            let wash = match &entry {
                _ => wash,
            };
            let place = match &entry {
                Entry::Mark { place, .. } => Some(place.clone()).filter(|p| !p.is_empty()),
                _ => None,
            };
            let (id, icon, label, picture, chosen, ink, mark) = match entry {
                Entry::Choice { id, icon, label, picture, chosen } => (id, icon, label, picture, chosen, None, None),
                Entry::Danger { id, icon, label } => (id, icon, label, false, false, Some(theme.danger), None),
                Entry::Mark { id, mark, label, chosen, .. } => (id, "", label, false, chosen, None, Some(mark)),
                Entry::Rule | Entry::Place { .. } | Entry::Naming { .. } | Entry::Quiet { .. } | Entry::More { .. } | Entry::At { .. } => unreachable!(),
            };
            let vault = mark.is_some();
            let (pick, asked) = (pick.clone(), pick.clone());
            let (id2, id3) = (id.clone(), id.clone());
            let row = h_flex()
                .id(ElementId::Name(format!("menu-{what}-{id}").into()));
            leaving(row, cx)
                .h(px(if in_hand { 44. } else { 30. }))
                // An icon's drawing stops short of its box by about two
                // points a side, so the row is that much tighter at the
                // left: set the same both sides, the icon stood further
                // in than the words' end did.
                .pl(px(hand(8.)))
                .pr(px(hand(10.)))
                .gap(px(hand(9.)))
                .items_center()
                .rounded(px(if crate::glass::on() && in_hand { 13. } else { hand(6.) }))
                .text_size(px(hand(13.)))
                .whitespace_nowrap()
                .text_color(ink.unwrap_or(theme.popover_foreground))
                .cursor_pointer()
                // On a menu going too, so the row pressed goes as it was.
                .bg(ground(&key(&id), on, wash, wash))
                .child(hover_layer(key(&id)))
                .children(crate::widgets::press_light(hand(6.)))
                .map(|d| if let Some(mark) = mark { d.child(div().w(px(hand(15.))).flex().justify_center().child(mark.draw(hand(16.)))) } else if picture { d.child(img(icon).w(px(hand(17.))).h(px(hand(12.))).flex_shrink_0()) } else { d.child(Icon::default().path(icon).with_size(px(hand(15.))).text_color(ink.unwrap_or(theme.muted_foreground))) })
                .child(div().flex_1().child(label))
                .children(place.map(|p| div().pl(px(hand(8.))).text_size(px(hand(11.5))).text_color(theme.muted_foreground).child(p)))
                .when(chosen, |d| d.child(Icon::default().path("icons/check.svg").with_size(px(hand(14.))).text_color(theme.link)))
                .when(!going, |d| {
                    d.on_click(cx.listener(move |this, _, window, cx| {
                        swallow_click(window, cx);
                        pick(this, what, id2.clone(), window, cx)
                    }))
                })
                .when(vault && (!going || behind), |d| {
                    d.on_mouse_down(MouseButton::Right, cx.listener(move |this, _, window, cx| {
                        swallow_click(window, cx);
                        asked(this, ROW, id3.clone(), window, cx)
                    }))
                })
                .into_any_element()
        }
    }
}

/// The second menu beside its card, `of` the line it is of, or going since
/// that was let go of; `solid` and `shadow` are the card's own.
fn second<V: 'static>(m: &Menu, of: Option<(usize, SharedString, SharedString, Vec<Entry>)>, solid: f32, shadow: f32, pick: &Pick<V>, window: &mut Window, cx: &mut Context<V>) -> Option<AnyElement> {
    let theme = cx.theme().clone();
    let hand = crate::widgets::hand;
    let most = SECOND_MOST.min(f32::from(window.viewport_size().height) - 40.);
    let tall = |items: &[Entry]| whole_lines(items, most) + 12.;
    let mut kept = m.second.borrow_mut();
    let row = of.as_ref().and_then(|(_, id, ..)| kept.rows.get(id).copied());
    let card = kept.card.get_or_insert_with(Flyout::away);
    card.head(of.as_ref().zip(row).map(|((ix, _, _, items), row)| (*ix, f32::from(row.top()) - 6., tall(items))));
    let (out, top, high) = card.seen();
    let (moving, inside) = (card.moving(), card.within.seen());
    if out <= 0. {
        // On its way from nothing: the frame that shows it is asked for.
        return moving.then(|| crate::widgets::next_frame().into_any_element());
    }
    // At the side of the lines, whichever of them it is of.
    let rows = kept.rows.values().next().copied()?;
    let scroll = kept.scroll.clone();
    drop(kept);
    cx.global::<crate::scroll::Router>().0.clone().name_over(&scroll);
    let room = px(hand(330.));
    let left = rows.right() + room > window.viewport_size().width && rows.left() > room;
    let (x, corner) = if left { (rows.left() - px(8.), Anchor::TopRight) } else { (rows.right() + px(8.), Anchor::TopLeft) };
    let showing = of.as_ref().map(|(ix, ..)| *ix).or(inside.last().map(|(ix, _)| *ix));
    let mut lists = div().relative();
    for (ix, by) in inside {
        let Some(Entry::More { items, .. }) = m.entries.get(ix) else { continue };
        let on = Some(ix) == showing;
        let lines: Vec<AnyElement> = items.iter().enumerate().map(|(i, e)| line(e, m.what, on && m.deep.get() == Some(i), !on || of.is_none(), false, None, pick, cx)).collect();
        let list = v_flex().id(("menu-second-lines", ix)).p(px(5.)).h(px(tall(items) - 2.)).when(on, |d| d.overflow_y_scroll().track_scroll(&scroll)).child(v_flex().flex_shrink_0().children(lines));
        lists = lists.child(if on { div().opacity(by).child(list) } else { div().absolute().top_0().left_0().right_0().opacity(by).child(list).child(div().absolute().inset_0().occlude()) });
    }
    let keep = m.second.clone();
    let (body, under) = lift(out);
    let more = div()
        .id("menu-second")
        .relative()
        .h(px(high))
        .overflow_hidden()
        .rounded(px(hand(10.)))
        .border_1()
        .border_color(theme.border)
        .bg(theme.popover)
        .shadow(float_shadow_at(&theme, under.min(shadow)))
        .occlude()
        .opacity(body.min(solid))
        .on_hover(move |on, _, _| {
            if *on {
                keep.borrow_mut().left = None;
            }
        })
        .when(moving, |d| d.child(crate::widgets::next_frame()))
        .child(lists)
        .child(crate::shell::edge_fade(&scroll, theme.popover, true, px(0.)))
        .child(crate::shell::edge_fade(&scroll, theme.popover, false, px(hand(9.))))
        .vertical_scrollbar(&scroll);
    Some(anchored().position(point(x, px(top))).anchor(corner).hangs_on(&m.hung, m.at).snap_to_window_with_margin(crate::widgets::float_margin(8.)).child(more).into_any_element())
}

fn card<V: 'static>(m: &Menu, how: How, pick: Pick<V>, close: Rc<dyn Fn(&mut V, &mut Window, &mut Context<V>)>, window: &mut Window, cx: &mut Context<V>) -> AnyElement {
    let theme = cx.theme().clone();
    let what = m.what;
    let going = if let How::Going(since) = how { Some(since) } else { None };
    // Behind another its lines are as on a menu going: a press on them is the
    // press that puts the other away.
    let idle = matches!(how, How::Going(_) | How::Behind);
    let in_hand = crate::widgets::in_hand();
    let hand = crate::widgets::hand;
    let compact = crate::widgets::compact();
    // The line whose menu is open, while it is one of these.
    let opened = m.second.borrow().open.clone().and_then(|id| {
        m.entries.iter().enumerate().find_map(|(ix, e)| match e {
            Entry::More { id: of, items, label, .. } if *of == id => Some((ix, id.clone(), label.clone(), items.clone())),
            _ => None,
        })
    });
    let stop = |on: &Cell<Option<usize>>, ix: usize| on.get() == Some(ix);
    let rows: Vec<AnyElement> = match opened.as_ref().filter(|_| compact) {
        // Those in sight: a container's vaults may be any number.
        None => {
            let (mut out, mut seen) = (Vec::new(), crate::scroll::Seen::of(&m.rows, 0., 60.));
            for (ix, e) in m.entries.iter().enumerate() {
                seen.row(line_tall(e), &mut out, || line(e, what, stop(&m.lit, ix), idle, how == How::Behind, Some(&m.second), &pick, cx));
            }
            seen.end(&mut out);
            out
        }
        // In the card's place, under a line that goes back.
        Some((_, _, label, items)) => {
            let back = m.second.clone();
            let head = h_flex()
                .id("menu-back")
                .h(px(44.))
                .flex_shrink_0()
                .pl(px(hand(8.)))
                .pr(px(hand(10.)))
                .gap(px(hand(9.)))
                .items_center()
                .rounded(px(hand(6.)))
                .text_size(px(hand(13.)))
                .whitespace_nowrap()
                .font_weight(FontWeight::MEDIUM)
                .text_color(theme.popover_foreground)
                .children(crate::widgets::press_light(hand(6.)))
                .child(Icon::default().path("icons/arrow-left.svg").with_size(px(hand(15.))).text_color(theme.link))
                .child(label.clone())
                .on_click(cx.listener(move |_, _, window, cx| {
                    swallow_click(window, cx);
                    back.borrow_mut().open = None;
                    cx.notify();
                }));
            let mut rows = vec![head.into_any_element(), line(&Entry::Rule, what, false, idle, false, None, &pick, cx)];
            rows.extend(items.iter().enumerate().map(|(ix, e)| line(e, what, stop(&m.deep, ix), idle, false, None, &pick, cx)));
            rows
        }
    };
    let router = cx.global::<crate::scroll::Router>().0.clone();
    // More lines than the window has room for are scrolled to, the card cut
    // at a whole one.
    let view = f32::from(window.viewport_size().height);
    // A Mac draws its three lights over all of a window: a menu as tall as
    // the window ends under them.
    let mut margin = crate::widgets::float_margin(8.);
    let mut most = (view - 24. - f32::from(margin.top + margin.bottom)).max(120.);
    if cfg!(target_os = "macos") && m.at.x < px(100.) && m.entries.iter().map(line_tall).sum::<f32>() > most - LIGHTS {
        margin.top = px(LIGHTS);
        most = (most - LIGHTS).max(120.);
    }
    let inside = if compact && opened.is_some() {
        let scroll = m.second.borrow().scroll.clone();
        router.name_over(&scroll);
        v_flex().id("menu-rows").max_h(px((view * 0.6).max(200.))).overflow_y_scroll().track_scroll(&scroll).child(v_flex().flex_shrink_0().children(rows)).into_any_element()
    } else {
        let tall: f32 = m.entries.iter().map(line_tall).sum();
        let shows = whole_lines(&m.entries, most);
        if shows < tall {
            router.name_over(&m.rows);
            // As wide as its longest line wherever it is scrolled to.
            let longest = m.entries.iter().max_by_key(|e| e.label().map_or(0, |l| l.chars().map(|c| if crate::fonts::is_cjk(c) { 2 } else { 1 }).sum::<usize>()));
            let wide = longest.map(|e| div().h(px(0.)).overflow_hidden().opacity(0.).child(line(e, "menu-width", false, true, false, None, &pick, cx)));
            v_flex()
                .relative()
                .children(wide)
                .child(v_flex().id("menu-rows").h(px(shows)).overflow_y_scroll().track_scroll(&m.rows).child(v_flex().flex_shrink_0().children(rows)))
                .vertical_scrollbar(&m.rows)
                .into_any_element()
        } else {
            v_flex().children(rows).into_any_element()
        }
    };
    // Its coming and its going, off the menu's own clock on the card, never
    // in an animation's box with an id, which would give every row a new id as
    // the menu came to rest or began to go (`docs/design.md`, A motion
    // keeps no id). The card is solid before its shadow comes, and the shadow
    // goes first (`widgets::lift`).
    let (t, moving) = match going {
        None => {
            let born = m.born.get().unwrap_or_else(|| {
                let now = Instant::now();
                m.born.set(Some(now));
                now
            });
            crate::widgets::run(born, MENU_IN)
        }
        Some(gone) => {
            let left = 1. - (gone.as_secs_f32() / MENU_OUT.as_secs_f32()).min(1.);
            (left, left > 0.)
        }
    };
    let (solid, shadow) = lift(t);
    let body = v_flex()
        .id("menu-card")
        .when_some(m.width, |d, w| d.w(w))
        .when_some(m.least, |d, w| d.min_w(w))
        .p(px(5.))
        .rounded(px(if crate::glass::on() && in_hand { 18. } else { hand(10.) }))
        .border_1()
        .border_color(theme.border)
        .bg(theme.popover)
        .shadow(float_shadow_at(&theme, shadow))
        .occlude()
        .when(how == How::Behind, |d| {
            let close = close.clone();
            d.on_mouse_down(MouseButton::Left, cx.listener(move |this, _, window, cx| {
                swallow_click(window, cx);
                close(this, window, cx)
            }))
        })
        .children(crate::glass::cover("menu"))
        .child(inside)
        .opacity(solid)
        .when(moving, |d| d.child(crate::widgets::next_frame()));
    // The second menu, beside the card: at the right of its line, or at its
    // left where the window ends. One card for whichever line's it is: it
    // slides to the next line's place as what is in it changes.
    let beside = (!compact).then(|| second(m, opened.filter(|_| going.is_none() || t > 0.), solid, shadow, &pick, window, cx)).flatten();
    let loose = close.clone();
    let sheet = (how == How::Here).then(|| off(close.clone(), cx));
    let at = m.hung.moved(m.at);
    let at = match m.corner {
        Anchor::TopLeft | Anchor::TopRight => file_view::touch::over_the_keys(at, whole_lines(&m.entries, most) + 12.),
        _ => at,
    };
    div()
        .absolute()
        .inset_0()
        .children(sheet)
        // Kept inside the window, so the room at its right is the room at its left.
        .child(anchored().position(at).anchor(m.corner).hangs(&m.hung, m.at, file_view::widgets::told(cx, move |this, window, cx| loose(this, window, cx))).snap_to_window_with_margin(margin).child(body))
        .children(beside)
        .into_any_element()
}

#[cfg(test)]
mod tests {
    // Named, not `super::*`: gpui's glob brings its own `test` attribute.
    use super::{by_key, whole_lines, Entry, Keystroke, Struck};

    #[test]
    fn the_keys_go_along_a_menu() {
        let list = [
            Entry::place("icons/folder.svg", "Notes/", "a"),
            Entry::choice("a", "icons/plus.svg", "Rename"),
            Entry::Rule,
            Entry::More { id: "used".into(), icon: "icons/link.svg", label: "Show in Note".into(), items: vec![Entry::choice("n", "icons/file-text.svg", "One")] },
            Entry::danger("t", "icons/trash.svg", "Move to Trash"),
        ];
        let of = |lit, k: &str| by_key(&list, lit, &Keystroke::parse(k).unwrap());
        assert_eq!((of(None, "down"), of(None, "up")), (Struck::To(1), Struck::To(4)));
        assert_eq!((of(Some(1), "down"), of(Some(4), "down"), of(Some(3), "up")), (Struck::To(3), Struck::To(1), Struck::To(1)));
        assert_eq!((of(Some(3), "right"), of(Some(3), "enter"), of(Some(1), "right")), (Struck::Into(3), Struck::Into(3), Struck::None));
        assert_eq!((of(None, "m"), of(None, "x")), (Struck::To(4), Struck::None));
        assert_eq!((of(Some(1), "enter"), of(None, "enter")), (Struck::Take(1), Struck::None));
        assert_eq!((of(None, "escape"), of(None, "cmd-c"), of(Some(4), "left")), (Struck::Away, Struck::Past, Struck::Back));
        assert_eq!(by_key(&[Entry::Rule], None, &Keystroke::parse("enter").unwrap()), Struck::None);
    }

    /// A menu too long for its window is cut between two lines.
    #[test]
    fn a_long_menu_ends_at_a_whole_line() {
        let list: Vec<Entry> = (0..40).map(|i| Entry::choice(i.to_string(), "icons/plus.svg", "One")).collect();
        assert_eq!(whole_lines(&list, 500.), 480.);
        assert_eq!(whole_lines(&list[..3], 500.), 90.);
    }
}
