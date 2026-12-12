//! A menu of the app's own: at a right click, or dropped down from a
//! pill. A small card at the pointer, kept inside the window, over a
//! clear sheet any click or Escape puts away. Each choice has an icon
//! before its words, from what it does, so the words stand in one column;
//! choices of one kind stand together with a line between the groups; and
//! the card is as wide as its longest choice and no wider. `docs/design.md`
//! has the order the groups go in.
//!
//! It comes in over `MENU_IN`, rising a few pixels into place as it fades
//! in, and goes out over `MENU_OUT`, fading where it was: what was closed
//! is kept for that moment and drawn once more, taking no click. Both are
//! drawn off the menu's own clock (`Menu::born`, `Menus::gone`), on the
//! card itself, so a row keeps its id from coming to going. The
//! toolkit's own popover has no way out but at once, which is why this
//! is the app's.

use std::time::{Duration, Instant};

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_component::tooltip::ManagedTooltipExt as _;
use gpui_component::{h_flex, v_flex, ActiveTheme as _, Icon, Sizable as _};

use crate::i18n::t;
use crate::widgets::{float_shadow, swallow_click, MENU_IN, MENU_OUT};

/// One line of a menu.
#[derive(Clone)]
pub enum Entry {
    /// A choice: what it is answered by, its icon, its words, and whether
    /// its icon is a picture in its own colors (a flag) rather than an
    /// icon in the ink.
    Choice { id: SharedString, icon: &'static str, label: SharedString, picture: bool, chosen: bool },
    /// A choice that takes something away, last and in the danger's ink.
    Danger { id: SharedString, icon: &'static str, label: SharedString },
    /// Choices of one kind in one row, as icons after the kind's name:
    /// how a link shows, a size, a place. Each icon's words come with
    /// the pointer, and the one chosen stands lit.
    Icons { label: SharedString, items: Vec<Tool> },
    /// A vault, with its mark in the icon's place (`library::Badge`).
    Mark { id: SharedString, mark: crate::shell::library::Badge, label: SharedString, chosen: bool },
    /// Where what the menu is of stands, on its first line: an icon, the
    /// folders, and the name. Nothing to press.
    Place { icon: &'static str, parents: SharedString, name: SharedString },
    /// The line between two groups.
    Rule,
}

/// One icon of a row of `Entry::Icons`.
#[derive(Clone)]
pub struct Tool {
    pub id: SharedString,
    pub icon: &'static str,
    pub label: SharedString,
    pub chosen: bool,
}

impl Tool {
    pub fn new(id: impl Into<SharedString>, icon: &'static str, label: impl Into<SharedString>, chosen: bool) -> Self {
        Tool { id: id.into(), icon, label: label.into(), chosen }
    }
}

impl Entry {
    pub fn choice(id: impl Into<SharedString>, icon: &'static str, label: impl Into<SharedString>) -> Self {
        Entry::Choice { id: id.into(), icon, label: label.into(), picture: false, chosen: false }
    }

    /// `Place`, its folders cut from their front to the last of them that
    /// fit the line a menu has for it.
    pub fn place(icon: &'static str, parents: &str, name: &str) -> Self {
        const MOST: usize = 44;
        let room = MOST.saturating_sub(name.chars().count());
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
        let name = if name.chars().count() > MOST { name.chars().take(MOST - 1).chain(['…']).collect() } else { name.to_string() };
        Entry::Place { icon, parents: parents.into(), name: name.into() }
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
}

/// A view's menu: the one open, and the one going out.
#[derive(Default)]
pub struct Menus {
    pub open: Option<Menu>,
    pub gone: Option<(Menu, Instant)>,
}

/// The choices an iPhone and an iPad have no way to answer, by what
/// answers them, in every menu: there is no file manager to show a file
/// in, no other app to hand one to but by sharing, no container to
/// choose, no printing panel, and Export is not made for them yet.
const NOT_HERE: &[&str] = if cfg!(target_os = "ios") { &["reveal", "open-finder", "file-reveal", "open-app", "file-open-app", "container", "canvas-print", "export-pdf", "canvas-export"] } else { &[] };

/// A menu's lines as this system has them: the choices of `NOT_HERE`
/// left out, and no line between groups left at an end or doubled.
fn here(entries: Vec<Entry>) -> Vec<Entry> {
    if NOT_HERE.is_empty() {
        return entries;
    }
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
        self.open = Some(Menu { what, at, corner: Anchor::TopLeft, width: None, least: None, entries: here(entries), born: Default::default() });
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

    /// Put the open menu away, keeping it for its going.
    pub fn close<V: 'static>(&mut self, cx: &mut Context<V>) {
        if let Some(m) = self.open.take() {
            self.gone = Some((m, Instant::now()));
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
    pub fn render<V: 'static>(&self, pick: std::rc::Rc<dyn Fn(&mut V, &'static str, SharedString, &mut Window, &mut Context<V>)>, close: std::rc::Rc<dyn Fn(&mut V, &mut Context<V>)>, cx: &mut Context<V>) -> Option<AnyElement> {
        if let Some(m) = &self.open {
            return Some(card(m, None, pick, close, cx));
        }
        let (m, at) = self.gone.as_ref()?;
        (at.elapsed() < MENU_OUT).then(|| card(m, Some(at.elapsed()), pick, close, cx))
    }
}

#[allow(clippy::type_complexity)]
fn card<V: 'static>(m: &Menu, going: Option<Duration>, pick: std::rc::Rc<dyn Fn(&mut V, &'static str, SharedString, &mut Window, &mut Context<V>)>, close: std::rc::Rc<dyn Fn(&mut V, &mut Context<V>)>, cx: &mut Context<V>) -> AnyElement {
    let theme = cx.theme().clone();
    let dark = theme.mode.is_dark();
    let what = m.what;
    // In a compact window a row is a finger's: 44 high, its words 16.
    let in_hand = crate::widgets::in_hand();
    let hand = crate::widgets::hand;
    let rows = m.entries.iter().map(|e| match e.clone() {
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
        Entry::Icons { label, items } => {
            let hover = if dark { theme.foreground.opacity(0.11) } else { theme.sidebar_accent };
            let lit = theme.primary.opacity(if dark { 0.24 } else { 0.14 });
            let tools = items.into_iter().map(|tool| {
                let pick = pick.clone();
                let id = tool.id.clone();
                let words = tool.label.clone();
                div()
                    .id(ElementId::Name(format!("menu-{what}-{}", tool.id).into()))
                    .size(px(if in_hand { 36. } else { 26. }))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(if crate::glass::on() && in_hand { 13. } else { hand(6.) }))
                    .cursor_pointer()
                    .when(tool.chosen, |d| d.bg(lit))
                    .when(!tool.chosen, |d| d.hover(|s| s.bg(hover)).children(crate::widgets::press_light(hand(6.))))
                    .child(Icon::default().path(tool.icon).with_size(px(hand(15.))).text_color(if tool.chosen { theme.primary } else { theme.muted_foreground }))
                    .managed_tooltip(move |window, cx| crate::widgets::tip(words.clone(), window, cx))
                    .when(going.is_none(), |d| {
                        d.on_click(cx.listener(move |this, _, window, cx| {
                            swallow_click(window, cx);
                            pick(this, what, id.clone(), window, cx)
                        }))
                    })
            });
            h_flex()
                .h(px(if in_hand { 44. } else { 32. }))
                .pl(px(hand(10.)))
                .pr(px(3.))
                .gap(px(16.))
                .items_center()
                .text_size(px(hand(13.)))
                .whitespace_nowrap()
                .text_color(theme.popover_foreground)
                .child(div().flex_1().child(label))
                .child(h_flex().gap(px(2.)).children(tools))
                .into_any_element()
        }
        entry => {
            let (id, icon, label, picture, chosen, danger, mark) = match entry {
                Entry::Choice { id, icon, label, picture, chosen } => (id, icon, label, picture, chosen, false, None),
                Entry::Danger { id, icon, label } => (id, icon, label, false, false, true, None),
                Entry::Mark { id, mark, label, chosen } => (id, "", label, false, chosen, false, Some(mark)),
                Entry::Rule | Entry::Icons { .. } | Entry::Place { .. } => unreachable!(),
            };
            let pick = pick.clone();
            let id2 = id.clone();
            h_flex()
                .id(ElementId::Name(format!("menu-{what}-{id}").into()))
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
                .text_color(if danger { theme.danger } else { theme.popover_foreground })
                .cursor_pointer()
                // In the dark appearance the palette's hover is a shade off
                // the card and cannot be seen: a wash of the ink is.
                .hover(|s| s.bg(if dark { theme.foreground.opacity(0.11) } else { theme.sidebar_accent }))
                .children(crate::widgets::press_light(hand(6.)))
                .map(|d| if let Some(mark) = mark { d.child(div().w(px(hand(15.))).flex().justify_center().child(mark.draw(hand(16.)))) } else if picture { d.child(img(icon).w(px(hand(17.))).h(px(hand(12.))).flex_shrink_0()) } else { d.child(Icon::default().path(icon).with_size(px(hand(15.))).text_color(if danger { theme.danger } else { theme.muted_foreground })) })
                .child(div().flex_1().child(label))
                .when(chosen, |d| d.child(Icon::default().path("icons/check.svg").with_size(px(hand(14.))).text_color(theme.primary)))
                .when(going.is_none(), |d| {
                    d.on_click(cx.listener(move |this, _, window, cx| {
                        swallow_click(window, cx);
                        pick(this, what, id2.clone(), window, cx)
                    }))
                })
                .into_any_element()
        }
    });
    let body = v_flex()
        .when_some(m.width, |d, w| d.w(w))
        .when_some(m.least, |d, w| d.min_w(w))
        .p(px(5.))
        .rounded(px(if crate::glass::on() && in_hand { 18. } else { hand(10.) }))
        .border_1()
        .border_color(theme.border)
        .bg(theme.popover)
        .shadow(float_shadow(&theme))
        .occlude()
        .children(crate::glass::cover("menu"))
        .children(rows);
    // Both ways drawn off the menu's own clock on the card, never in an
    // animation's box with an id, which would give every row a new id as
    // the menu came to rest or began to go (`docs/design.md`, A motion
    // keeps no id).
    let body = match going {
        // It comes in from the side it opens toward: down, or up when it rises.
        None => {
            let from = if matches!(m.corner, Anchor::BottomLeft | Anchor::BottomRight) { 4. } else { -4. };
            let born = m.born.get().unwrap_or_else(|| {
                let now = Instant::now();
                m.born.set(Some(now));
                now
            });
            let run = born.elapsed().as_secs_f32() / MENU_IN.as_secs_f32();
            let t = ease_out_quint()(run.min(1.));
            body.opacity(t).mt(px(from * (1. - t))).when(run < 1., |d| d.child(crate::widgets::next_frame())).into_any_element()
        }
        Some(gone) => {
            let left = 1. - (gone.as_secs_f32() / MENU_OUT.as_secs_f32()).min(1.);
            body.opacity(ease_out_quint()(left)).when(left > 0., |d| d.child(crate::widgets::next_frame())).into_any_element()
        }
    };
    let sheet = div().absolute().inset_0();
    let sheet = match going {
        // A press anywhere off the card puts it away; the pointer's hover
        // beside the card is not taken (`widgets::press_off`).
        None => crate::widgets::press_off(sheet.id("menu-sheet"), cx.listener({
            let close = close.clone();
            move |this, _, _, cx| close(this, cx)
        }))
        .into_any_element(),
        Some(_) => sheet.into_any_element(),
    };
    div()
        .absolute()
        .inset_0()
        .child(sheet)
        // Kept inside the window, so the room at its right is the room at its left.
        .child(anchored().position(m.at).anchor(m.corner).snap_to_window_with_margin(crate::widgets::float_margin(8.)).child(body))
        .into_any_element()
}
