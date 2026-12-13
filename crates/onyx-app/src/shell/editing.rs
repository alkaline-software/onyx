//! The ends of the tabs' row and the Editing Tools.
//!
//! The row has one button at each end. At the left it is the note's
//! Markdown source. At the right it is Emaki's panel on a Mac, drawn as
//! Emaki draws its own panels' buttons (`panel_button`), and More on an
//! iPad, both round and on glass there (`round_button`). Each keeps its
//! place whatever shows, pale while it has nothing to act on.
//!
//! The Editing Tools are one set (`GROUPS`) and stand over every note
//! that takes a change: on a Mac a row under the tabs, on an iPad the
//! same row on a plate of glass at the page's foot (`render_edit_bar`),
//! and on a phone, over the keyboard, Undo, Redo and the groups as a
//! button each (`render_keys_bar`).

use super::*;
use crate::editor::{self, Here};
use crate::insert::Kind;
use crate::lines::ListKind;

/// One of the Editing Tools.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) enum Tool {
    Undo,
    Redo,
    Heading(usize),
    Bold,
    Italic,
    Underline,
    Strike,
    Code,
    Link,
    Bullets,
    Numbers,
    Task,
    Quote,
    Outdent,
    Indent,
    Insert(Kind),
}

use Tool::*;

const HISTORY: &[Tool] = &[Undo, Redo];
const HEADINGS: &[Tool] = &[Heading(1), Heading(2), Heading(3)];
const MARKS: &[Tool] = &[Bold, Italic, Underline, Strike, Code, Link];
const LISTS: &[Tool] = &[Bullets, Numbers, Task, Quote, Outdent, Indent];
const INSERTS: &[Tool] = &[
    Insert(Kind::Table),
    #[cfg(target_os = "ios")]
    Insert(Kind::Image),
    Insert(Kind::File),
];

impl Tool {
    fn id(self) -> &'static str {
        match self {
            Undo => "edit-undo",
            Redo => "edit-redo",
            Heading(1) => "edit-h1",
            Heading(2) => "edit-h2",
            Heading(_) => "edit-h3",
            Bold => "edit-bold",
            Italic => "edit-italic",
            Underline => "edit-underline",
            Strike => "edit-strike",
            Code => "edit-code",
            Link => "edit-link",
            Bullets => "edit-bullets",
            Numbers => "edit-numbers",
            Task => "edit-task",
            Quote => "edit-quote",
            Outdent => "edit-outdent",
            Indent => "edit-indent",
            Insert(Kind::Table) => "edit-table",
            #[cfg(target_os = "ios")]
            Insert(Kind::Image) => "edit-image",
            Insert(Kind::File) => "edit-file",
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Undo => "icons/arrow-back-up.svg",
            Redo => "icons/arrow-forward-up.svg",
            Heading(1) => "icons/h-1.svg",
            Heading(2) => "icons/h-2.svg",
            Heading(_) => "icons/h-3.svg",
            Bold => "icons/bold.svg",
            Italic => "icons/italic.svg",
            Underline => "icons/underline.svg",
            Strike => "icons/strikethrough.svg",
            Code => "icons/code.svg",
            Link => "icons/link.svg",
            Bullets => "icons/list-bullets.svg",
            Numbers => "icons/list-numbers.svg",
            Task => "icons/checkbox.svg",
            Quote => "icons/blockquote.svg",
            Outdent => "icons/indent-decrease.svg",
            Indent => "icons/indent-increase.svg",
            Insert(Kind::Table) => "icons/insert-table.svg",
            #[cfg(target_os = "ios")]
            Insert(Kind::Image) => "icons/insert-photo.svg",
            Insert(Kind::File) => "icons/insert-file.svg",
        }
    }

    fn name(self) -> &'static str {
        match self {
            Undo => t("Undo"),
            Redo => t("Redo"),
            Heading(1) => t("Heading 1"),
            Heading(2) => t("Heading 2"),
            Heading(_) => t("Heading 3"),
            Bold => t("Bold"),
            Italic => t("Italic"),
            Underline => t("Underline"),
            Strike => t("Strikethrough"),
            Code => t("Code"),
            Link => t("Link"),
            Bullets => t("Bulleted List"),
            Numbers => t("Numbered List"),
            Task => t("Task List"),
            Quote => t("Quote"),
            Outdent => t("Outdent"),
            Indent => t("Indent"),
            Insert(Kind::Table) => t("Insert Table"),
            #[cfg(target_os = "ios")]
            Insert(Kind::Image) => t("Insert Image…"),
            Insert(Kind::File) => t("Insert File…"),
        }
    }

    /// The tool's key, where it has one.
    fn key(self) -> &'static str {
        match self {
            Undo => " (⌘Z)",
            Redo => " (⌘⇧Z)",
            Bold => " (⌘B)",
            Italic => " (⌘I)",
            Underline => " (⌘U)",
            Strike => " (⌘⇧X)",
            Code => " (⌘⇧C)",
            _ => "",
        }
    }

    /// The editor's own action; none for what Insert brings.
    fn act(self) -> Option<Box<dyn Action>> {
        Some(match self {
            Undo => Box::new(gpui_component::input::Undo),
            Redo => Box::new(gpui_component::input::Redo),
            Heading(1) => Box::new(editor::MakeHeading1),
            Heading(2) => Box::new(editor::MakeHeading2),
            Heading(_) => Box::new(editor::MakeHeading3),
            Bold => Box::new(editor::Bold),
            Italic => Box::new(editor::Italic),
            Underline => Box::new(editor::MakeUnderline),
            Strike => Box::new(editor::MakeStrike),
            Code => Box::new(editor::MakeCode),
            Link => Box::new(editor::MakeLink),
            Bullets => Box::new(editor::MakeBullets),
            Numbers => Box::new(editor::MakeNumbers),
            Task => Box::new(editor::MakeTasks),
            Quote => Box::new(editor::MakeQuote),
            Outdent => Box::new(editor::Outdent),
            Indent => Box::new(editor::MakeIndent),
            Insert(_) => return None,
        })
    }

    /// Whether the words at the caret have what the tool gives.
    fn lit(self, here: &Here) -> bool {
        match self {
            Heading(n) => here.heading == n,
            Bold => here.bold,
            Italic => here.italic,
            Underline => here.underline,
            Strike => here.strike,
            Code => here.code,
            Link => here.link,
            Bullets => here.list == Some(ListKind::Bullet),
            Numbers => matches!(here.list, Some(ListKind::Ordered(_))),
            Task => matches!(here.list, Some(ListKind::Task(_))),
            Quote => here.quote,
            _ => false,
        }
    }

    /// Whether the tool has something to act on.
    fn takes(self, here: &Here) -> bool {
        match self {
            Undo => here.undo,
            Redo => here.redo,
            Insert(_) => true,
            _ => !here.piece,
        }
    }

    fn of(id: &str) -> Option<Tool> {
        [HISTORY, HEADINGS, MARKS, LISTS, INSERTS].into_iter().flatten().copied().find(|t| t.id() == id)
    }
}

/// A group of the row: its tools side by side, or, in a card with no room
/// for them all, one button that drops them as a menu.
struct Group {
    id: &'static str,
    icon: &'static str,
    tools: &'static [Tool],
    /// In what order the groups give way, the first at 1; 0 never does.
    gives: usize,
}

const GROUPS: [Group; 5] = [
    Group { id: "edit-history", icon: "", tools: HISTORY, gives: 0 },
    Group { id: "edit-headings", icon: "icons/heading.svg", tools: HEADINGS, gives: 2 },
    Group { id: "edit-marks", icon: "icons/bold.svg", tools: MARKS, gives: 4 },
    Group { id: "edit-lists", icon: "icons/list-bullets.svg", tools: LISTS, gives: 3 },
    Group { id: "edit-inserts", icon: "icons/insert.svg", tools: INSERTS, gives: 1 },
];

impl Group {
    fn name(&self) -> &'static str {
        match self.id {
            "edit-headings" => t("Headings"),
            "edit-marks" => t("Format"),
            "edit-lists" => t("Lists"),
            _ => t("Insert"),
        }
    }
}

/// A tool of the row under the tabs: a pointer's square, a finger's on an
/// iPad.
const fn tool_w() -> f32 {
    if cfg!(target_os = "ios") { 36. } else { 28. }
}
const TOOL_GAP: f32 = 2.;
/// Between two groups of the row, the hairline in its middle.
const GROUP_GAP: f32 = 17.;
/// The room over the row: what the sheet's margin leaves under it, less
/// the little the eye takes the tabs' row's foot for.
pub(super) const BAR_TOP: f32 = 10.;

/// How wide the row is with the groups up to `gives` each one button.
fn bar_w(gives: usize) -> f32 {
    let groups = GROUPS.iter().map(|g| {
        let n = if g.gives > 0 && g.gives <= gives { 1 } else { g.tools.len() } as f32;
        n * tool_w() + (n - 1.) * TOOL_GAP
    });
    groups.sum::<f32>() + (GROUPS.len() as f32 - 1.) * GROUP_GAP
}

/// How many groups give way in this much room.
fn giving(room: f32) -> usize {
    (0..=4).find(|g| bar_w(*g) <= room).unwrap_or(4)
}

/// The line of the accent under a button whose panel shows.
const MARK_W: f32 = 14.;

/// An iPad's row of tools at the page's foot: the room round the tools on
/// their plate, and round the plate.
const FLOAT_PAD: f32 = 5.;
const FLOAT_GAP: f32 = 12.;

/// Emaki's own icon, the scroll of its app's without the tile, in its own
/// colors while the panel shows and under the pointer, on a light ground
/// and on a dark one, and else in one gray ink.
const EMAKI: [&str; 2] = ["icons/emaki.svg", "icons/emaki-dark.svg"];
const EMAKI_OFF: &str = "icons/emaki-off.svg";

/// The line between two groups of the tools, the system's to draw where
/// they stand on glass.
fn hairline(theme: &gpui_component::Theme) -> Div {
    let ink = if theme.mode.is_dark() { theme.foreground.opacity(0.16) } else { theme.border };
    match crate::glass::wash(ink, 0.) {
        Some(wash) => div().relative().w(px(1.)).h(px(18.)).child(wash),
        None => div().w(px(1.)).h(px(16.)).bg(ink),
    }
}

impl Shell {
    /// Whether the note showing is one the tools can change: a note, in
    /// words that take a change.
    pub(super) fn editable(&self, cx: &App) -> bool {
        self.shown_tab().is_some_and(|t| t.asset.is_none() && !t.editor.read(cx).locked())
    }

    /// Insert's menu from the system's edit menu at a finger's caret,
    /// dropped from under the caret, as wide as its rows.
    pub(super) fn insert_at_caret(&mut self, cx: &mut Context<Self>) {
        let Some(at) = self.shown_editor().and_then(|e| e.read(cx).menu_rect()) else { return };
        self.menus.show("insert", point(at.origin.x, at.bottom() + px(6.)), crate::insert::entries());
        cx.notify();
    }

    /// A tool pressed: the editor's own action, sent to the words, which
    /// take the keyboard first. Pressed from the source, it acts where the
    /// caret is there.
    fn run_tool(&mut self, tool: Tool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(ix) = self.shown_index().filter(|_| self.editable(cx)) else { return };
        let editor = self.tabs[ix].editor.clone();
        if let Some(pane) = self.tabs[ix].source.clone().filter(|p| p.focus_handle(cx).contains_focused(window, cx)) {
            let at = pane.read(cx).caret(cx);
            editor.update(cx, |e, cx| e.put_caret_at(at, window, cx));
        }
        match (tool, tool.act()) {
            (Insert(kind), _) => crate::insert::bring(editor, kind, window, cx),
            (_, Some(act)) => {
                let focus = editor.read(cx).focus_handle(cx);
                if !focus.is_focused(window) {
                    window.focus(&focus, cx);
                }
                window.dispatch_action(act, cx);
            }
            _ => {}
        }
        cx.notify();
    }

    /// A choice of a group's menu (`Group`).
    pub(super) fn tool_pick(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(tool) = Tool::of(id) {
            self.run_tool(tool, window, cx);
        }
    }

    // -- the ends of the tabs' row ------------------------------------------

    /// The room each end of the tabs' row has, a button's, so the tabs
    /// keep one center line.
    pub(super) fn end_w(&self) -> Pixels {
        self.toggle_w()
    }

    /// The two ends (the module's doc), each button's place kept whatever
    /// shows; in a compact window nothing, where the sidebar's button and
    /// the close button stand.
    pub(super) fn render_strip_ends(&self, cx: &mut Context<Self>) -> (AnyElement, AnyElement) {
        let end = || h_flex().w(self.end_w()).flex_shrink_0().items_center();
        if self.compact {
            return (end().into_any_element(), end().into_any_element());
        }
        let note = self.shown_tab().is_some_and(|t| t.asset.is_none());
        let source = "icons/file-code.svg";
        if cfg!(target_os = "ios") {
            let listed = self.menus.open.as_ref().is_some_and(|m| m.what == "more");
            let left = self.round_button("strip-source", source, self.source_shown(), note, |this, window, cx| this.toggle_source(window, cx), cx);
            // While a name is written the one thing to press there lets it go,
            // where a finger has no Esc.
            let right = if self.naming() {
                self.round_button("strip-cancel", "icons/close.svg", false, true, Self::cancel_naming, cx)
            } else {
                self.round_button("strip-more", "icons/ellipsis.svg", listed, self.place_shown().is_some(), Self::open_more, cx)
            };
            return (end().child(left).into_any_element(), end().child(right).into_any_element());
        }
        let icon = Icon::default().path(source).with_size(px(15.)).into_any_element();
        let left = self.panel_button("strip-source", icon, t("Markdown Source (⌘⇧M)").into(), self.source_shown(), note, |this, window, cx| this.toggle_source(window, cx), cx);
        // Emaki's panel is a Mac's so far.
        let right = cfg!(target_os = "macos").then(|| {
            let on = self.emaki_on;
            let takes = on || self.vault.is_some();
            let color = img(EMAKI[cx.theme().mode.is_dark() as usize]).size(px(18.));
            // In its colors under the pointer too.
            let icon = if on {
                color.into_any_element()
            } else {
                let off = div().child(Icon::default().path(EMAKI_OFF).with_size(px(18.)));
                let off = off.when(takes, |d| d.group_hover("strip-emaki", |s| s.invisible()));
                div().relative().child(off).when(takes, |d| d.child(div().absolute().inset_0().invisible().group_hover("strip-emaki", |s| s.visible()).child(color))).into_any_element()
            };
            self.panel_button("strip-emaki", icon, "Emaki (⌘⇧A)".into(), on, takes, |this, window, cx| this.toggle_emaki(window, cx), cx)
        });
        (end().child(left).into_any_element(), end().children(right).into_any_element())
    }

    /// A button that shows a panel and puts it away, as Emaki's are: its
    /// icon alone, gray and washed under the pointer, in the ink while its
    /// panel shows, with a short line of the accent under it, which grows
    /// out from its middle and shrinks back. Pale and dead where it has
    /// nothing to act on.
    #[allow(clippy::too_many_arguments)]
    fn panel_button(&self, id: &'static str, icon: AnyElement, words: SharedString, on: bool, takes: bool, press: fn(&mut Self, &mut Window, &mut Context<Self>), cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let lit = theme.foreground;
        let wash = lit.opacity(if theme.mode.is_dark() { 0.08 } else { 0.07 });
        let moving = self.motion.amount(id, on, cx);
        let line = MARK_W * moving.unwrap_or(if on { 1. } else { 0. });
        h_flex()
            .id(id)
            .group(id)
            .relative()
            .size(self.toggle_w())
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .rounded(px(7.))
            .text_color(match (takes, on) {
                (false, _) => theme.muted_foreground.opacity(0.4),
                (_, true) => lit,
                _ => theme.muted_foreground,
            })
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .when(takes, |d| {
                // On the lit one too, where it changes nothing: gpui hears
                // the pointer leave only while a hover style is set.
                d.cursor_pointer().hover(move |s| s.bg(wash).text_color(lit)).managed_tooltip(move |window, cx| tip(words.clone(), window, cx)).on_click(cx.listener(move |this, _, window, cx| {
                    swallow_click(window, cx);
                    press(this, window, cx);
                }))
            })
            .child(icon)
            .when(line > 0., |d| d.child(div().absolute().bottom(px(1.)).left(self.toggle_w() / 2. - px(line / 2.)).w(px(line)).h(px(2.)).rounded(px(1.)).bg(theme.primary)))
            .when(moving.is_some(), |d| d.child(crate::widgets::next_frame()))
            .into_any_element()
    }

    /// An iPad's button at an end of the tabs' row: round, on the system's
    /// glass, as the sidebar's button is, a wash of the accent under it
    /// while it is on.
    fn round_button(&self, id: &'static str, icon: &'static str, on: bool, takes: bool, press: fn(&mut Self, &mut Window, &mut Context<Self>), cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let ink = theme.foreground.opacity(if takes { 0.86 } else { 0.3 });
        let d = div().id(id).relative().child(crate::widgets::anchor(&self.anchors, id)).size(self.toggle_w()).flex_shrink_0().flex().items_center().justify_center().on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()).when(takes, |d| {
            d.cursor_pointer().children(crate::widgets::press_light(999.)).on_click(cx.listener(move |this, _, window, cx| {
                swallow_click(window, cx);
                press(this, window, cx);
            }))
        });
        crate::widgets::glass_button(d, id, icon, 18., ink, on.then(|| theme.primary.opacity(0.22)), theme.mode.is_dark()).into_any_element()
    }

    /// More, dropped from under its button: where what shows is, on a line
    /// of its own, over the file's own menu (`entry_menu`), or over the
    /// vault's place with no file open. A second press puts it away.
    fn open_more(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        if self.menus.open.as_ref().is_some_and(|m| m.what == "more") {
            self.menus.close(cx);
            cx.notify();
            return;
        }
        let Some(place) = self.place_shown() else { return };
        let Some(at) = self.anchors.borrow().get("strip-more").copied() else { return };
        self.menu_at = if crate::sys::one_file() { NameAt::Title } else { NameAt::Tab };
        let mut entries = vec![Entry::place(place.icon, &place.parents, &place.name), Entry::Rule];
        if self.shown.is_some() {
            entries.extend(self.entry_menu(&place.path));
        } else {
            entries.extend(self.path_menu(&place.path));
        }
        self.pressed = Some(place.path);
        self.menus.show("more", point(at.origin.x, at.bottom() + px(8.)), entries);
        cx.notify();
    }

    // -- the row under the tabs ---------------------------------------------

    /// Editing Tools in a wide window: one row in the card's middle, over
    /// the note and the pane beside it. On a Mac it stands under the tabs,
    /// and the page under it moves down as it comes and up as it goes; on
    /// an iPad it floats at the page's foot on a plate of the system's
    /// glass, over the keyboard when that is out, and the page keeps its
    /// last lines clear of it (`tools_room`). Groups with a hairline
    /// between them, in the order they are reached for; in a narrow card
    /// the groups give way one at a time, each to a button that drops it
    /// as a menu.
    pub(super) fn render_edit_bar(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let float = cfg!(target_os = "ios");
        let on = !self.compact && self.editable(cx);
        let moving = self.motion.amount("edit-bar", on, cx);
        let t = match moving {
            Some(t) => t,
            None if on => 1.,
            None => return None,
        };
        let here = self.shown_editor().map(|e| e.read(cx).here()).unwrap_or_default();
        let theme = cx.theme().clone();
        let gives = giving(self.card_w - 2. * f32::from(SHEET_MARGIN) - if float { 2. * FLOAT_PAD } else { 0. });
        let mut row = h_flex().relative().items_center();
        for (ix, group) in GROUPS.iter().enumerate() {
            if ix > 0 {
                row = row.child(div().w(px(GROUP_GAP)).flex().justify_center().child(hairline(&theme)));
            }
            let tools: Vec<AnyElement> = if group.gives > 0 && group.gives <= gives {
                vec![self.group_button(group, &here, cx)]
            } else {
                group.tools.iter().map(|tool| self.tool_button(*tool, &here, px(tool_w()).into(), cx)).collect()
            };
            row = row.child(h_flex().gap(px(TOOL_GAP)).children(tools));
        }
        if float {
            crate::glass::show("edit-bar", t);
            let place = self.keys_at.clone();
            if on {
                self.scrollers.fixed(self.keys_at.clone());
            }
            let plate = div()
                .relative()
                .occlude()
                .p(px(FLOAT_PAD))
                .rounded_full()
                .children(crate::glass::plate("edit-bar", 999.))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(row)
                .child(canvas(move |b, _, _| place.set(b), |_, _, _, _| ()).absolute().top_0().left_0().size_full());
            return Some(div().absolute().left_0().right_0().bottom(px(FLOAT_GAP)).flex().justify_center().opacity(t).child(plate).when(moving.is_some(), |d| d.child(crate::widgets::next_frame())).into_any_element());
        }
        let h = BAR_TOP + tool_w();
        Some(
            div()
                .w_full()
                .flex_shrink_0()
                .relative()
                .overflow_hidden()
                .h(px(h * t))
                // Off the tools it is the page's margin: a press there
                // leaves the keyboard where it is.
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(div().absolute().left_0().right_0().bottom_0().h(px(tool_w())).flex().justify_center().opacity(t).child(row))
                .when(moving.is_some(), |d| d.child(crate::widgets::next_frame()))
                .into_any_element(),
        )
    }

    /// How far the row under the tabs is out on a Mac, from 0 to 1.
    pub(super) fn tools_t(&self, cx: &mut Context<Self>) -> f32 {
        let on = !cfg!(target_os = "ios") && !self.compact && self.editable(cx);
        if cfg!(target_os = "ios") {
            return 0.;
        }
        self.motion.amount("edit-bar", on, cx).unwrap_or(if on { 1. } else { 0. })
    }

    /// What an iPad's tools cover of the page's foot.
    pub(super) fn tools_room(&self, cx: &App) -> f32 {
        if cfg!(target_os = "ios") && !self.compact && self.editable(cx) { tool_w() + 2. * FLOAT_PAD + 2. * FLOAT_GAP } else { 0. }
    }

    /// One tool: lit on a wash of the accent where the words at the caret
    /// have what it gives, pale where it has nothing to act on.
    fn tool_button(&self, tool: Tool, here: &Here, w: Length, cx: &mut Context<Self>) -> AnyElement {
        let (lit, takes) = (tool.lit(here), tool.takes(here));
        self.tool_cell(tool.id(), tool.icon(), format!("{}{}", tool.name(), tool.key()).into(), lit, takes, w, cx).when(takes, |d| {
            d.on_click(cx.listener(move |this, _, window, cx| {
                swallow_click(window, cx);
                this.run_tool(tool, window, cx);
            }))
        })
        .into_any_element()
    }

    /// A group as one button, lit while any of its tools is, which drops
    /// them as a menu, or raises them from a bar at the window's foot.
    fn group_button(&self, group: &'static Group, here: &Here, cx: &mut Context<Self>) -> AnyElement {
        let lit = group.tools.iter().any(|t| t.lit(here));
        let takes = group.tools.iter().any(|t| t.takes(here));
        let (id, here) = (group.id, *here);
        let w = if self.compact { KEYS_TOOL_W } else { tool_w() };
        self.tool_cell(id, group.icon, group.name().into(), lit, takes, px(w).into(), cx)
            .child(crate::widgets::anchor(&self.anchors, id))
            .when(takes, |d| {
                d.on_click(cx.listener(move |this, ev: &ClickEvent, window, cx| {
                    swallow_click(window, cx);
                    let entries = group.tools.iter().map(|t| Entry::Choice { id: t.id().into(), icon: t.icon(), label: t.name().into(), picture: false, chosen: t.lit(&here) }).collect();
                    let b = this.anchors.borrow().get(id).copied();
                    if cfg!(target_os = "ios") {
                        // From over the bar, not from over the button in it.
                        let top = this.keys_at.get().top() - px(8.);
                        this.menus.show_above("tools", point(b.map_or(ev.position().x, |b| b.origin.x), top), None, entries);
                    } else {
                        this.menus.show("tools", b.map_or(ev.position(), |b| point(b.origin.x, b.bottom() + px(4.))), entries);
                    }
                    cx.notify();
                }))
            })
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn tool_cell(&self, id: &'static str, icon: &'static str, words: SharedString, lit: bool, takes: bool, w: Length, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = cx.theme().clone();
        let (ink, wash) = (theme.foreground, theme.muted);
        // On an iPhone and an iPad the tools are on glass; the row under
        // the tabs stands on the page, as the words do.
        let glass = crate::glass::on();
        let on = theme.primary.opacity(if theme.mode.is_dark() { 0.24 } else { 0.14 });
        let color = match (takes, lit) {
            (false, _) => theme.muted_foreground.opacity(0.4),
            (_, true) => theme.primary,
            _ if glass => ink.opacity(0.86),
            _ => theme.muted_foreground,
        };
        let (h, round, size) = if self.compact { (KEYS_BAR_H - 8., 999., 20.) } else if glass { (tool_w(), 999., 18.) } else { (tool_w(), 7., 15.5) };
        div()
            .id(id)
            .relative()
            .w(w)
            .h(px(h))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(round))
            .text_color(color)
            // The keyboard stays with the words: the press is not the
            // window's, which would take it.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .when(lit && !glass, |d| d.bg(on))
            .children((lit && glass).then(|| crate::glass::wash(theme.primary.opacity(0.18), round)).flatten())
            .when(takes, |d| {
                d.cursor_pointer()
                    .when(!lit && !self.compact, |d| d.hover(move |s| s.bg(wash).text_color(ink)))
                    .children(crate::widgets::press_light(round))
            })
            .when(!self.compact, |d| d.managed_tooltip(move |window, cx| tip(words.clone(), window, cx)))
            .child(if glass { crate::glass::icon(icon, size, color) } else { Icon::default().path(icon).with_size(px(size)).into_any_element() })
    }

    // -- over a phone's keyboard --------------------------------------------

    /// The bar over the keyboard in a compact window, while a note's words
    /// have it: Undo and Redo, then the headings, the marks, the lists and
    /// what is brought in, a button each, which raises its tools as a menu
    /// with the keyboard still there to type with; and at the other end a
    /// round button that puts the keyboard away. It fades in and out with
    /// the keyboard, and the page keeps its words clear of it.
    pub(super) fn render_keys_bar(&self, ground: Hsla, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.compact {
            return None;
        }
        let on = self.keys_bar;
        let theme = cx.theme().clone();
        let glass = crate::glass::on();
        let ink = theme.foreground.opacity(if glass { 0.86 } else { 0.8 });
        let here = self.shown_editor().map(|e| e.read(cx).here()).unwrap_or_default();
        let material = |d: Div, key: &'static str| d.relative().occlude().rounded_full().h(px(KEYS_BAR_H)).border_1().border_color(gpui::transparent_black()).when(!glass, |d| d.bg(theme.popover).border_color(theme.border).shadow(float_shadow(&theme))).children(crate::glass::plate(key, 999.)).on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        let mut tools: Vec<AnyElement> = Vec::new();
        for group in GROUPS.iter() {
            if group.gives > 0 {
                tools.push(self.group_button(group, &here, cx));
            } else {
                tools.extend(group.tools.iter().map(|tool| self.tool_button(*tool, &here, px(KEYS_TOOL_W).into(), cx)));
                tools.push(hairline(&theme).into_any_element());
            }
        }
        let tools = material(h_flex(), "keys").flex_1().px(px(6.)).items_center().justify_between().children(tools);
        let away = material(div(), "keys-away").w(px(KEYS_BAR_H)).flex_shrink_0().flex().items_center().justify_center().child(
            div().id("keys-away").relative().size(px(KEYS_BAR_H - 8.)).rounded_full().flex().items_center().justify_center().cursor_pointer().children(crate::widgets::press_light(999.)).child(crate::glass::icon("icons/keyboard-hide.svg", 20., ink)).on_click(cx.listener(|this, _, window, cx| {
                swallow_click(window, cx);
                window.focus(&this.focus, cx);
                cx.notify();
            })),
        );
        let place = self.keys_at.clone();
        let bar = h_flex().w_full().gap(px(KEYS_BAR_GAP)).child(tools).child(away);
        let fading = self.motion.amount("keys-bar", on, cx);
        let shown = match fading {
            Some(t) => t,
            None if on => 1.,
            None => return None,
        };
        if fading.is_some() {
            crate::glass::show("keys", shown);
            crate::glass::show("keys-away", shown);
        }
        let bar = div().relative().w_full().opacity(shown).child(bar).child(canvas(move |b, _, _| place.set(b), |_, _, _, _| ()).absolute().top_0().left_0().size_full()).when(fading.is_some(), |d| d.child(crate::widgets::next_frame()));
        // A swipe begun on it is no scroller's, only while it is drawn.
        if on {
            self.scrollers.fixed(self.keys_at.clone());
        }
        // The note fades out behind the bar, as it does at a page's foot,
        // and none of its words show in the strip between the bar and the
        // keyboard. Glass needs no such ground: what is under it shows
        // through it.
        let tall = KEYS_BAR_H + 2. * KEYS_BAR_GAP;
        let fade = div().absolute().left_0().right_0().bottom_0().h(px(tall + 16.)).opacity(shown).when(!glass, |d| d.bg(linear_gradient(180., linear_color_stop(ground.opacity(0.), 0.), linear_color_stop(ground, 0.4))));
        // The page runs under the keyboard (`foot`): the bar stands on its top.
        Some(div().absolute().left_0().right_0().bottom(self.foot()).h(px(tall + 16.)).child(fade).child(div().absolute().left(px(KEYS_BAR_GAP + 2.)).right(px(KEYS_BAR_GAP + 2.)).bottom(px(KEYS_BAR_GAP)).child(bar)).into_any_element())
    }
}

#[cfg(test)]
mod tests {
    use super::{bar_w, giving, Tool, GROUPS};

    #[test]
    fn the_groups_give_way_one_at_a_time_and_every_tool_is_found() {
        assert!((1..=4).all(|g| bar_w(g) < bar_w(g - 1)));
        assert_eq!(giving(bar_w(0)), 0);
        assert_eq!(giving(bar_w(0) - 1.), 1);
        assert_eq!(giving(0.), 4);
        // A card with the sidebar as wide as it goes still has the marks.
        assert!(giving(400.) < 4 || cfg!(target_os = "ios"));
        for tool in GROUPS.iter().flat_map(|g| g.tools) {
            assert_eq!(Tool::of(tool.id()), Some(*tool));
        }
    }
}
