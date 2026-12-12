//! The ends of the tabs' row and the Editing Tools.
//!
//! The row's two ends are groups on one track each, as the tabs' folders
//! are: at the left the note's own (Editing Tools, its Markdown source),
//! at the right Emaki's panel and More. Each button keeps its place
//! whatever shows, pale while it has nothing to act on.
//!
//! The Editing Tools are one set (`GROUPS`) wherever they are drawn: in a
//! wide window a row under the tabs, over the whole card, which moves
//! down for it (`render_edit_bar`); in a compact window a card over the
//! keyboard's bar (`render_keys_bar`). Whether they show is the app's and
//! not a note's (`Shell::editing_on`, kept in `UiState::editing_open`).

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
const INSERTS: &[Tool] = &[Insert(Kind::Table), Insert(Kind::Image), Insert(Kind::File)];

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
            Insert(Kind::Table) => "icons/table.svg",
            Insert(Kind::Image) => "icons/photo.svg",
            Insert(Kind::File) => "icons/file.svg",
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
const BAR_TOP: f32 = 10.;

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

/// A button of a group at an end of the tabs' row: a tab's height on the
/// track, and as wide as a finger asks on an iPad.
fn end_cell() -> f32 {
    if cfg!(target_os = "ios") { 36. } else { 28. }
}

/// The card of tools over the keyboard's bar: a row's height, the card's
/// padding and its corners.
const PANEL_ROW: f32 = 40.;
const PANEL_PAD: f32 = 5.;
const PANEL_ROUND: f32 = 22.;

/// How high that card is, its two rows and its edge.
pub(super) const PANEL_H: f32 = PANEL_ROW * 2. + PANEL_PAD * 2.;

impl Shell {
    /// Whether the note showing is one the tools can change: a note, in
    /// words that take a change.
    pub(super) fn editable(&self, cx: &App) -> bool {
        self.shown_tab().is_some_and(|t| t.asset.is_none() && !t.editor.read(cx).locked())
    }

    /// Editing Tools shown or put away, for every note and kept: ⌘⇧F, the
    /// View menu and the button. Over a page with nothing to edit the
    /// press has nothing to show and changes nothing.
    pub(crate) fn toggle_editing(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.editable(cx) {
            return;
        }
        self.editing_on = !self.editing_on;
        self.save_ui(window);
        cx.notify();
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

    /// The room each end of the tabs' row has, two buttons', so the tabs
    /// keep one center line; in a compact window a
    /// button's, where the sidebar's and the close button stand.
    pub(super) fn end_w(&self) -> Pixels {
        if self.compact { self.toggle_w() } else { px(end_cell() * 2. + crate::tabs::TAB_GAP + crate::tabs::PILL_PAD * 2.) }
    }

    /// The two ends (the module's doc): each a group on a track, its place
    /// kept whatever shows.
    pub(super) fn render_strip_ends(&self, cx: &mut Context<Self>) -> (AnyElement, AnyElement) {
        let end = || h_flex().w(self.end_w()).flex_shrink_0().items_center();
        if self.compact {
            return (end().into_any_element(), end().into_any_element());
        }
        let editable = self.editable(cx);
        let editing = editable && self.editing_on;
        let note = self.shown_tab().is_some_and(|t| t.asset.is_none());
        let menu = self.menus.open.as_ref().is_some_and(|m| m.what == "more");
        let left = vec![
            self.end_button("strip-editing", "icons/a-large-small.svg", format!("{} (⌘⇧F)", t("Editing Tools")).into(), editing, editable, |this, window, cx| this.toggle_editing(window, cx), cx),
            self.end_button("strip-source", "icons/file-code.svg", t("Markdown Source (⌘⇧M)").into(), self.source_shown(), note, |this, window, cx| this.toggle_source(window, cx), cx),
        ];
        let left = self.end_group("strip-left", left, &[("strip-editing-on", editing), ("strip-source-on", self.source_shown())], cx);
        // Emaki's panel is a Mac's so far.
        let pane = cfg!(target_os = "macos").then(|| self.end_button("strip-emaki", "icons/emaki.svg", "Emaki (⌘⇧A)".into(), self.emaki_on, self.vault.is_some() || self.emaki_on, |this, window, cx| this.toggle_emaki(window, cx), cx));
        let plates: &[(&'static str, bool)] = if pane.is_some() { &[("strip-emaki-on", self.emaki_on), ("", false)] } else { &[("", false)] };
        let more = self.end_button("strip-more", "icons/ellipsis.svg", if menu { SharedString::default() } else { t("More").into() }, menu, self.place_shown().is_some(), Self::open_more, cx);
        let right = self.end_group("strip-right", pane.into_iter().chain([more]).collect(), plates, cx);
        (end().child(left).into_any_element(), end().justify_end().child(right).into_any_element())
    }

    /// The buttons on their track, a raised plate under each that is on,
    /// which fades in and out where it stands.
    fn end_group(&self, key: &'static str, buttons: Vec<AnyElement>, plates: &[(&'static str, bool)], cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let dark = theme.mode.is_dark();
        let (track, plate) = if dark { (theme.tab_bar_segmented, theme.secondary_active) } else { (theme.muted, theme.popover) };
        let mut moving = false;
        let shown: Vec<f32> = plates
            .iter()
            .map(|(id, on)| {
                if id.is_empty() {
                    return 0.;
                }
                let moved = self.motion.amount(id, *on, cx);
                moving |= moved.is_some();
                moved.unwrap_or(if *on { 1. } else { 0. })
            })
            .collect();
        let glass = crate::glass::on();
        let pad = crate::tabs::PILL_PAD;
        h_flex()
            .relative()
            .flex_shrink_0()
            .p(px(pad))
            .gap(px(crate::tabs::TAB_GAP))
            .rounded(px(if glass { 999. } else { crate::tabs::PILL_RADIUS }))
            .when(!glass, |d| d.bg(track))
            .children(crate::glass::plate_as(key, 999., Some(dark)))
            .children(shown.into_iter().enumerate().filter(|(_, k)| *k > 0.01 && !glass).map(|(ix, k)| div().absolute().top(px(pad)).left(px(pad + ix as f32 * (end_cell() + crate::tabs::TAB_GAP))).w(px(end_cell())).h(px(crate::tabs::TAB_H)).rounded(px(7.)).bg(plate).shadow_sm().opacity(k)))
            .children(buttons)
            .when(moving, |d| d.child(crate::widgets::next_frame()))
            .into_any_element()
    }

    /// A button on an end's track: in the ink while it is on, pale and
    /// dead where it has nothing to act on.
    #[allow(clippy::too_many_arguments)]
    fn end_button(&self, id: &'static str, icon: &'static str, words: SharedString, on: bool, takes: bool, press: fn(&mut Self, &mut Window, &mut Context<Self>), cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let glass = crate::glass::on();
        let lit = theme.foreground;
        let ink = match (takes, on) {
            (false, _) => theme.muted_foreground.opacity(0.4),
            (_, true) => lit,
            _ => theme.muted_foreground,
        };
        let hover = if theme.mode.is_dark() { theme.secondary_active } else { theme.popover }.opacity(0.5);
        div()
            .id(id)
            .relative()
            .child(crate::widgets::anchor(&self.anchors, id))
            .w(px(end_cell()))
            .h(px(crate::tabs::TAB_H))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(if glass { 999. } else { 7. }))
            .text_color(ink)
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .when(takes, |d| {
                d.cursor_pointer()
                    .when(!on && !glass, |d| d.hover(move |s| s.bg(hover).text_color(lit)))
                    .children(on.then(|| crate::glass::wash(theme.primary.opacity(0.22), 999.)).flatten())
                    .children(crate::widgets::press_light(if glass { 999. } else { 7. }))
                    .when(!words.is_empty(), |d| d.managed_tooltip(move |window, cx| tip(words.clone(), window, cx)))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        swallow_click(window, cx);
                        press(this, window, cx);
                    }))
            })
            .child(if glass { crate::glass::icon(icon, 17., ink) } else { Icon::default().path(icon).with_size(px(15.)).into_any_element() })
            .into_any_element()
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
            // An asset: the system's app for it.
            if !vault::is_note(&place.path) {
                let before = entries.iter().position(|e| matches!(e, Entry::Choice { id, .. } if id.as_ref() == "reveal")).unwrap_or(entries.len());
                entries.insert(before, Entry::choice("open-app", "icons/external-link.svg", t("Open with Default App")));
            }
        } else {
            entries.extend(self.path_menu(&place.path));
        }
        self.pressed = Some(place.path);
        self.menus.show("more", point(at.origin.x - px(crate::tabs::PILL_PAD), at.bottom() + px(crate::tabs::PILL_PAD + 4.)), entries);
        cx.notify();
    }

    // -- the row under the tabs ---------------------------------------------

    /// Editing Tools in a wide window: one row in the card's middle, over
    /// the note and the pane beside it, which move down as it comes and up
    /// as it goes. Groups with a hairline between them, in the order they
    /// are reached for; in a narrow card the groups give way one at a
    /// time, each to a button that drops it as a menu.
    pub(super) fn render_edit_bar(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let on = !self.compact && self.editing_on && self.editable(cx);
        let moving = self.motion.amount("edit-bar", on, cx);
        let t = match moving {
            Some(t) => t,
            None if on => 1.,
            None => return None,
        };
        let here = self.shown_editor().map(|e| e.read(cx).here()).unwrap_or_default();
        let theme = cx.theme().clone();
        let gives = giving(self.card_w - 2. * f32::from(SHEET_MARGIN));
        let mut row = h_flex().relative().items_center();
        for (ix, group) in GROUPS.iter().enumerate() {
            if ix > 0 {
                row = row.child(div().w(px(GROUP_GAP)).flex().justify_center().child(div().w(px(1.)).h(px(16.)).bg(if theme.mode.is_dark() { theme.foreground.opacity(0.16) } else { theme.border })));
            }
            let tools: Vec<AnyElement> = if group.gives > 0 && group.gives <= gives {
                vec![self.group_button(group, &here, cx)]
            } else {
                group.tools.iter().map(|tool| self.tool_button(*tool, &here, px(tool_w()).into(), cx)).collect()
            };
            row = row.child(h_flex().gap(px(TOOL_GAP)).children(tools));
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
    /// them as a menu.
    fn group_button(&self, group: &'static Group, here: &Here, cx: &mut Context<Self>) -> AnyElement {
        let lit = group.tools.iter().any(|t| t.lit(here));
        let takes = group.tools.iter().any(|t| t.takes(here));
        let (id, here) = (group.id, *here);
        self.tool_cell(id, group.icon, group.name().into(), lit, takes, px(tool_w()).into(), cx)
            .child(crate::widgets::anchor(&self.anchors, id))
            .when(takes, |d| {
                d.on_click(cx.listener(move |this, ev: &ClickEvent, window, cx| {
                    swallow_click(window, cx);
                    let entries = group.tools.iter().map(|t| Entry::Choice { id: t.id().into(), icon: t.icon(), label: t.name().into(), picture: false, chosen: t.lit(&here) }).collect();
                    let at = this.anchors.borrow().get(id).map_or(ev.position(), |b| point(b.origin.x, b.bottom() + px(4.)));
                    this.menus.show("tools", at, entries);
                    cx.notify();
                }))
            })
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn tool_cell(&self, id: &'static str, icon: &'static str, words: SharedString, lit: bool, takes: bool, w: Length, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = cx.theme().clone();
        let (ink, wash) = (theme.foreground, theme.muted);
        // Over the keyboard the tools are on glass; the row under the tabs
        // stands on the page, as the words do.
        let glass = self.compact && crate::glass::on();
        let on = theme.primary.opacity(if theme.mode.is_dark() { 0.24 } else { 0.14 });
        let color = match (takes, lit) {
            (false, _) => theme.muted_foreground.opacity(0.4),
            (_, true) => theme.primary,
            _ if self.compact => ink.opacity(0.86),
            _ => theme.muted_foreground,
        };
        let (h, round, size) = if self.compact { (PANEL_ROW, 14., 20.) } else { (tool_w(), 7., if tool_w() > 30. { 18. } else { 15.5 }) };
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
    /// have it: Editing Tools' switch, as the tabs' row has it in a wide
    /// window, with Undo and Redo, and at the other end a round button
    /// that puts the keyboard away. With the tools on, a card of them
    /// stands over the bar, all of them in two rows that fill its width,
    /// so nothing is a swipe away and the keyboard stays to type with; the
    /// page keeps its words clear of both. It fades in and out with the
    /// keyboard.
    pub(super) fn render_keys_bar(&self, ground: Hsla, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.compact {
            return None;
        }
        let on = self.keys_bar;
        let theme = cx.theme().clone();
        let glass = crate::glass::on();
        let ink = theme.foreground.opacity(if glass { 0.86 } else { 0.8 });
        let here = self.shown_editor().map(|e| e.read(cx).here()).unwrap_or_default();
        let material = |d: Div, key: &'static str, round: f32| d.relative().occlude().rounded(px(round)).border_1().border_color(gpui::transparent_black()).when(!glass, |d| d.bg(theme.popover).border_color(theme.border).shadow(float_shadow(&theme))).children(crate::glass::plate(key, round)).on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
        let button = |id: &'static str, icon: &'static str, w: f32, lit: bool, takes: bool| {
            let color = if lit { theme.primary } else if takes { ink } else { ink.opacity(0.3) };
            div()
                .id(id)
                .relative()
                .w(px(w))
                .h(px(KEYS_BAR_H - 8.))
                .flex_shrink_0()
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .when(takes, |d| d.cursor_pointer().children(crate::widgets::press_light(999.)))
                .when(lit && !glass, |d| d.bg(theme.primary.opacity(0.16)))
                .children((lit && glass).then(|| crate::glass::wash(theme.primary.opacity(0.18), 999.)).flatten())
                .child(crate::glass::icon(icon, 20., color))
        };
        let step = |tool: Tool| button(tool.id(), tool.icon(), KEYS_TOOL_W + 4., false, tool.takes(&here)).when(tool.takes(&here), |d| {
            d.on_click(cx.listener(move |this, _, window, cx| {
                swallow_click(window, cx);
                this.run_tool(tool, window, cx);
            }))
        });
        let (undo, redo) = (step(Undo), step(Redo));
        let place = self.keys_at.clone();
        let tools = material(h_flex(), "keys", 999.)
            .h(px(KEYS_BAR_H))
            .px(px(4.))
            .gap(px(4.))
            .items_center()
            .child(button("keys-editing", "icons/a-large-small.svg", KEYS_TOOL_W + 12., self.editing_on, true).on_click(cx.listener(|this, _, window, cx| {
                swallow_click(window, cx);
                this.toggle_editing(window, cx);
            })))
            .child(undo)
            .child(redo);
        let away = material(div(), "keys-away", 999.).size(px(KEYS_BAR_H)).flex_shrink_0().flex().items_center().justify_center().child(button("keys-away", "icons/keyboard-hide.svg", KEYS_BAR_H - 8., false, true).on_click(cx.listener(|this, _, window, cx| {
            swallow_click(window, cx);
            window.focus(&this.focus, cx);
            cx.notify();
        })));
        let bar = h_flex().w_full().justify_between().child(tools).child(away);
        // The card: every cell of a row as wide as the others, so the two
        // rows stand in one grid, nine and nine.
        let panel = self.motion.amount("keys-panel", self.editing_on, cx);
        let open = panel.unwrap_or(if self.editing_on { 1. } else { 0. });
        let card = (open > 0.).then(|| {
            let cells = |tools: [&[Tool]; 2], cx: &mut Context<Self>| {
                let row = tools.into_iter().flatten().map(|tool| div().flex_1().min_w_0().child(self.tool_button(*tool, &here, relative(1.).into(), cx))).collect::<Vec<_>>();
                h_flex().w_full().h(px(PANEL_ROW)).children(row)
            };
            let rows = v_flex().w_full().child(cells([HEADINGS, MARKS], cx)).child(cells([LISTS, INSERTS], cx));
            material(v_flex(), "keys-panel", PANEL_ROUND).w_full().h(px(PANEL_H)).p(px(PANEL_PAD - 1.)).mb(px(KEYS_BAR_GAP)).opacity(open).child(rows)
        });
        let fading = self.motion.amount("keys-bar", on, cx);
        let shown = match fading {
            Some(t) => t,
            None if on => 1.,
            None => return None,
        };
        if fading.is_some() || panel.is_some() {
            crate::glass::show("keys", shown);
            crate::glass::show("keys-away", shown);
            crate::glass::show("keys-panel", shown * open);
        }
        let bar = v_flex().relative().w_full().opacity(shown).children(card).child(bar).child(canvas(move |b, _, _| place.set(b), |_, _, _, _| ()).absolute().top_0().left_0().size_full()).when(fading.is_some() || panel.is_some(), |d| d.child(crate::widgets::next_frame()));
        // A swipe begun on it is no scroller's, only while it is drawn.
        if on {
            self.scrollers.fixed(self.keys_at.clone());
        }
        // The note fades out behind the bar, as it does at a page's foot,
        // and none of its words show in the strip between the bar and the
        // keyboard. Glass needs no such ground: what is under it shows
        // through it.
        let tall = KEYS_BAR_H + 2. * KEYS_BAR_GAP + (PANEL_H + KEYS_BAR_GAP) * open;
        let fade = div().absolute().left_0().right_0().bottom_0().h(px(tall + 16.)).opacity(shown).when(!glass, |d| d.bg(linear_gradient(180., linear_color_stop(ground.opacity(0.), 0.), linear_color_stop(ground, 0.4))));
        // The page runs under the keyboard (`foot`): the bar stands on its top.
        Some(div().absolute().left_0().right_0().bottom(self.foot()).h(px(tall + 16.)).child(fade).child(div().absolute().left(px(KEYS_BAR_GAP + 2.)).right(px(KEYS_BAR_GAP + 2.)).bottom(px(KEYS_BAR_GAP)).child(bar)).into_any_element())
    }
}

#[cfg(test)]
mod tests {
    use super::{bar_w, giving, Tool, GROUPS, HEADINGS, INSERTS, LISTS, MARKS};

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
        // Over a keyboard the two rows are one grid.
        assert_eq!(HEADINGS.len() + MARKS.len(), LISTS.len() + INSERTS.len());
    }
}
