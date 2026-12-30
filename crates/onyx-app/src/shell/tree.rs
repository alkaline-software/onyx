//! The notes' tree as a list to work in, after Emaki's files panel
//! (`emaki/docs/panels.md`, Choosing rows, Moving, and the tree's keys):
//! rows chosen by a click, ⌘ and a click, ⇧ and a click, or a rectangle
//! dragged over them from the room around them; dragged onto a folder,
//! or cut and pasted, to move them; and keys to go from row to row.
//!
//! A move keeps every link going where it went (`links`): the notes moved
//! keep their own links, the others' links to them follow, and an open note is
//! changed through its editor, from what it holds, as one step of undo.

use std::path::{Path, PathBuf};

use gpui::*;
use gpui_component::ActiveTheme as _;

use onyx_core::vault;

use super::{tree_row_h, Shell};
use crate::file_undo::{self, Kind};
use crate::i18n::{t, tf};
use crate::menu::Entry;

actions!(onyx_tree, [TreeUp, TreeDown, TreeExtendUp, TreeExtendDown, TreeLeft, TreeRight, TreeOpen, TreeTrash, TreeSelectAll, TreeCut, TreePaste, TreeLetGo]);

/// The keys' context, the tree's while the keyboard is in it.
pub const TREE_CONTEXT: &str = "SideTree";

/// The tree's keys, Finder's and Emaki's. The files' three (⌘⌫, ⌘Z,
/// ⌘⇧Z) are the window's, bound where its own keyboard is and so in the
/// tree under it: a tab shown, or the last one closed, leaves the
/// keyboard on the window with the file chosen, and they act on it
/// there as in the tree (`Shell::files_keys`). A place with words binds
/// its own under them, and takes them.
pub fn key_bindings(cx: &App) -> Vec<KeyBinding> {
    let c = Some(TREE_CONTEXT);
    let w = Some(super::KEY_CONTEXT);
    vec![
        crate::sys::key("secondary-backspace", TreeTrash, w, cx),
        crate::sys::key("secondary-z", gpui_component::input::Undo, w, cx),
        crate::sys::key("secondary-shift-z", gpui_component::input::Redo, w, cx),
        crate::sys::key("up", TreeUp, c, cx),
        crate::sys::key("down", TreeDown, c, cx),
        crate::sys::key("shift-up", TreeExtendUp, c, cx),
        crate::sys::key("shift-down", TreeExtendDown, c, cx),
        crate::sys::key("left", TreeLeft, c, cx),
        crate::sys::key("right", TreeRight, c, cx),
        crate::sys::key("enter", TreeOpen, c, cx),
        crate::sys::key("secondary-a", TreeSelectAll, c, cx),
        crate::sys::key("secondary-x", TreeCut, c, cx),
        crate::sys::key("secondary-v", TreePaste, c, cx),
        crate::sys::key("escape", TreeLetGo, c, cx),
    ]
}

/// Rows on their way to a folder: what moves, and how it is named while
/// it moves.
#[derive(Clone)]
pub struct TreeDrag(pub std::rc::Rc<[PathBuf]>, pub SharedString);

impl Render for TreeDrag {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        div()
            .px(px(10.))
            .h(px(26.))
            .flex()
            .items_center()
            .rounded(px(7.))
            .bg(theme.popover)
            .border_1()
            .border_color(theme.border)
            .shadow_md()
            .text_size(px(12.5))
            .text_color(theme.foreground)
            .child(self.1.clone())
    }
}

/// Where a list `view` tall and scrolled to `top` goes to for a row at `y`, `h`
/// tall, to be read whole, clear of the fades at its ends: nowhere where it is.
pub(crate) fn scrolled_to(y: f32, h: f32, top: f32, view: f32) -> Option<f32> {
    let edge = f32::from(super::FADE_H).min(((view - h) / 2.).max(0.));
    let to = if y - edge < top { y - edge } else if y + h + edge > top + view { y + h + edge - view } else { return None };
    let to = to.max(0.);
    (to != top).then_some(to)
}

/// A rectangle being dragged over the rows: where it began and where the
/// pointer is, in the list's own height from its top, and whether the
/// press has moved far enough to be a drag and not a click.
#[derive(Clone, Copy)]
pub(crate) struct Band {
    pub from: f32,
    pub to: f32,
    pub moved: bool,
}

/// What the tree has chosen and is doing.
#[derive(Default)]
pub(crate) struct Choice {
    /// The rows chosen together.
    pub marked: Vec<PathBuf>,
    /// The row a ⇧ reaches from, and the row the keys stand on.
    pub anchor: Option<PathBuf>,
    pub cursor: Option<PathBuf>,
    /// The rows cut, drawn faint until a paste moves them.
    pub cut: Vec<PathBuf>,
    pub band: Option<Band>,
}

impl Shell {
    /// The rows the tree shows, top to bottom, an open folder before what
    /// it holds and a shut one without it.
    pub(crate) fn visible_rows(&self) -> Vec<(PathBuf, bool)> {
        self.tree_rows().into_iter().map(|(p, dir)| (p.to_path_buf(), dir)).collect()
    }

    /// The same as the tree has them, for a frame: every row of an open folder is
    /// in it, thousands of them in one that is large.
    pub(crate) fn tree_rows(&self) -> Vec<(&Path, bool)> {
        fn walk<'a>(entries: &'a [vault::Entry], unfolded: &std::collections::HashSet<PathBuf>, out: &mut Vec<(&'a Path, bool)>) {
            for e in entries {
                out.push((&e.path, e.dir));
                if e.dir && unfolded.contains(&e.path) {
                    walk(&e.children, unfolded, out);
                }
            }
        }
        let mut out = Vec::new();
        if let Some(v) = &self.vault {
            walk(&v.tree.children, &v.unfolded, &mut out);
        }
        out
    }

    /// Whether a row is lit: chosen, or with none chosen the note showing.
    pub(crate) fn row_lit(&self, path: &Path) -> bool {
        if self.choice.marked.is_empty() { self.shown.as_deref() == Some(path) } else { self.choice.marked.iter().any(|m| m == path) }
    }

    /// A press on a row: alone, it chooses the row and opens it (a note)
    /// or folds it (a folder); with ⌘ it adds the row to those chosen or
    /// takes it out; with ⇧ it chooses from the row last clicked to this.
    /// The keyboard stays in the tree.
    pub(crate) fn tree_click(&mut self, path: PathBuf, dir: bool, modifiers: Modifiers, window: &mut Window, cx: &mut Context<Self>) {
        let rows = self.visible_rows();
        if modifiers.shift {
            let from = self.choice.anchor.as_ref().and_then(|a| rows.iter().position(|(p, _)| p == a)).unwrap_or(0);
            if let Some(to) = rows.iter().position(|(p, _)| *p == path) {
                self.choice.marked = rows[from.min(to)..=from.max(to)].iter().map(|(p, _)| p.clone()).collect();
            }
            self.choice.cursor = Some(path);
        } else if modifiers.secondary(cx) {
            match self.choice.marked.iter().position(|p| *p == path) {
                Some(ix) => {
                    self.choice.marked.remove(ix);
                }
                None => {
                    // A note showing that was lit alone counts as chosen.
                    if self.choice.marked.is_empty() {
                        if let Some(shown) = self.shown.clone().filter(|s| rows.iter().any(|(p, _)| p == s) && *s != path) {
                            self.choice.marked.push(shown);
                        }
                    }
                    self.choice.marked.push(path.clone());
                }
            }
            self.choice.anchor = Some(path.clone());
            self.choice.cursor = Some(path);
        } else {
            self.choice.marked = vec![path.clone()];
            self.choice.anchor = Some(path.clone());
            self.choice.cursor = Some(path.clone());
            if dir {
                self.toggle_fold(&path, window);
            } else {
                self.open_note(path, window, cx);
            }
        }
        window.focus(&self.tree_focus, cx);
        cx.notify();
    }

    fn toggle_fold(&mut self, path: &Path, window: &mut Window) {
        if let Some(v) = self.vault.as_mut() {
            if !v.unfolded.remove(path) {
                v.unfolded.insert(path.to_path_buf());
            }
        }
        self.save_ui(window);
    }

    // -- the rectangle ------------------------------------------------------

    /// A press in the room around the rows: the start of a rectangle, and
    /// with no ⌘ or ⇧ the rows chosen let go.
    pub(crate) fn band_start(&mut self, y: f32, modifiers: Modifiers, window: &mut Window, cx: &mut Context<Self>) {
        if !modifiers.secondary(cx) && !modifiers.shift {
            self.choice.marked.clear();
        }
        self.choice.band = Some(Band { from: y, to: y, moved: false });
        window.focus(&self.tree_focus, cx);
        cx.notify();
    }

    /// The rectangle drawn on: every row it reaches is chosen. Every row is
    /// one height and the list begins at the scroller's top, so the rows
    /// under it are found by number.
    pub(crate) fn band_to(&mut self, y: f32, cx: &mut Context<Self>) {
        let Some(band) = self.choice.band.as_mut() else { return };
        band.to = y;
        band.moved |= (band.to - band.from).abs() > 3.;
        if !band.moved {
            return;
        }
        let (top, bottom) = (band.from.min(band.to).max(0.), band.from.max(band.to).max(0.));
        let rows = self.visible_rows();
        let (first, last) = ((top / tree_row_h()).floor() as usize, (bottom / tree_row_h()).floor() as usize);
        self.choice.marked = rows.iter().skip(first).take(last.saturating_sub(first) + 1).map(|(p, _)| p.clone()).collect();
        self.choice.anchor = self.choice.marked.first().cloned();
        self.choice.cursor = self.choice.marked.last().cloned();
        cx.notify();
    }

    /// A point of the window as a height in the list, from its top.
    pub(crate) fn list_y(&self, at: Point<Pixels>) -> f32 {
        f32::from(at.y - self.side_scroll.bounds().origin.y - self.side_scroll.offset().y) - super::LIST_TOP
    }

    /// The rectangle while it is drawn, over the list where the list
    /// scrolls it.
    pub(crate) fn render_band(&self, theme: &gpui_component::Theme) -> Option<AnyElement> {
        let band = self.choice.band.filter(|b| b.moved)?;
        let shift = f32::from(self.side_scroll.offset().y) + super::LIST_TOP;
        let (top, bottom) = (band.from.min(band.to) + shift, band.from.max(band.to) + shift);
        Some(div().absolute().left(px(6.)).right(px(6.)).top(px(top)).h(px((bottom - top).max(1.))).rounded(px(4.)).bg(theme.primary.opacity(0.12)).border_1().border_color(theme.primary.opacity(0.5)).into_any_element())
    }

    pub(crate) fn band_end(&mut self, cx: &mut Context<Self>) {
        if self.choice.band.take().is_some() {
            cx.notify();
        }
    }

    // -- the keys -----------------------------------------------------------

    /// ↑ and ↓: the row above or below, chosen alone; with ⇧ the choice
    /// reaches to it from where it began.
    fn tree_step(&mut self, down: bool, extend: bool, cx: &mut Context<Self>) {
        let rows = self.visible_rows();
        if rows.is_empty() {
            return;
        }
        let at = self.choice.cursor.as_ref().or(self.shown.as_ref()).and_then(|c| rows.iter().position(|(p, _)| p == c));
        let next = match at {
            Some(i) if down => (i + 1).min(rows.len() - 1),
            Some(i) => i.saturating_sub(1),
            None => 0,
        };
        let path = rows[next].0.clone();
        if extend {
            let from = self.choice.anchor.as_ref().and_then(|a| rows.iter().position(|(p, _)| p == a)).unwrap_or(next);
            self.choice.marked = rows[from.min(next)..=from.max(next)].iter().map(|(p, _)| p.clone()).collect();
        } else {
            self.choice.marked = vec![path.clone()];
            self.choice.anchor = Some(path.clone());
        }
        self.choice.cursor = Some(path);
        self.scroll_to_cursor(next);
        cx.notify();
    }

    /// A file's row kept in sight, by its path.
    pub(crate) fn keep_path_in_sight(&self, path: &Path) {
        if let Some(ix) = self.vault.as_ref().and_then(|v| v.tree.row(&v.unfolded, path)) {
            self.scroll_to_cursor(ix);
        }
    }

    /// Where what shows is, shown in the sidebar, however it came forward (a
    /// link, the search, a tab, a card on the page, a note just made): the card
    /// it is in turned to, the folders it is in open, its row in view. A sidebar
    /// folded away stays so, and has it as it is opened (`sight_again`).
    pub(super) fn bring_in_sight(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        let Some(root) = self.vault_root().filter(|r| path.starts_with(r)).map(Path::to_path_buf) else { return };
        if !vault::is_note(path) {
            if path.starts_with(vault::own(&root)) {
                self.set_side_view(super::SideView::Assets, window, cx);
                self.want_asset(path, cx);
            }
            return;
        }
        self.set_side_view(super::SideView::Notes, window, cx);
        self.unfold_to(path);
        self.keep_path_in_sight(path);
        self.sight_again(cx);
    }

    /// The folders over an entry open, so its row is there.
    pub(super) fn unfold_to(&mut self, path: &Path) {
        let Some(v) = self.vault.as_mut() else { return };
        for dir in path.ancestors().skip(1).take_while(|d| *d != v.root && d.starts_with(&v.root)) {
            v.unfolded.insert(dir.to_path_buf());
        }
    }

    /// The same for as long as the sidebar takes to be as it will: opened, or
    /// turned to its other card, or with the folders over the row still opening,
    /// it has no room yet to scroll as far as the row (`keep_sight`).
    pub(super) fn sight_again(&mut self, cx: &mut Context<Self>) {
        self.sight = Some(std::time::Instant::now());
        cx.notify();
    }

    /// Asked as each frame is built.
    pub(super) fn keep_sight(&mut self, window: &mut Window) {
        let Some(at) = self.sight else { return };
        if let Some(shown) = self.shown.clone() {
            self.keep_path_in_sight(&shown);
        }
        if at.elapsed() > crate::widgets::SLIDE + std::time::Duration::from_millis(80) {
            self.sight = None;
        } else {
            window.request_animation_frame();
        }
    }

    /// The row the keys stand on kept in sight.
    fn scroll_to_cursor(&self, ix: usize) {
        let view = f32::from(self.side_scroll.bounds().size.height);
        if view <= 0. {
            return;
        }
        let top = -f32::from(self.side_scroll.offset().y);
        let (y, h) = (ix as f32 * tree_row_h() + super::LIST_TOP, tree_row_h());
        let Some(to) = scrolled_to(y, h, top, view) else { return };
        self.side_scroll.set_offset(point(px(0.), px(-to.max(0.))));
    }

    /// → opens a folder, or goes into one open; ← closes it, or goes up to
    /// the folder the row is in.
    fn tree_side(&mut self, right: bool, window: &mut Window, cx: &mut Context<Self>) {
        let rows = self.visible_rows();
        let Some(ix) = self.choice.cursor.as_ref().and_then(|c| rows.iter().position(|(p, _)| p == c)) else { return };
        let (path, dir) = rows[ix].clone();
        let open = dir && self.vault.as_ref().is_some_and(|v| v.unfolded.contains(&path));
        let go = |s: &mut Self, to: PathBuf| {
            s.choice.marked = vec![to.clone()];
            s.choice.anchor = Some(to.clone());
            s.choice.cursor = Some(to);
        };
        match (right, dir, open) {
            (true, true, false) | (false, true, true) => self.toggle_fold(&path, window),
            (true, true, true) => {
                if let Some((next, _)) = rows.get(ix + 1).filter(|(p, _)| p.parent() == Some(path.as_path())) {
                    go(self, next.clone());
                }
            }
            (false, _, _) => {
                if let Some(up) = path.parent().filter(|p| rows.iter().any(|(r, _)| r == p)) {
                    go(self, up.to_path_buf());
                }
            }
            _ => {}
        }
        cx.notify();
    }

    /// ↩: the note the keys stand on opens; a folder folds or opens.
    fn tree_open(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(path) = self.choice.cursor.clone().or_else(|| self.choice.marked.first().cloned()) else { return };
        if path.is_dir() {
            self.toggle_fold(&path, window);
        } else {
            self.open_note(path, window, cx);
            window.focus(&self.tree_focus, cx);
        }
        cx.notify();
    }

    /// What the tree's keys and menus act on: the rows chosen, or the note
    /// showing.
    pub(super) fn tree_targets(&self) -> Vec<PathBuf> {
        if self.choice.marked.is_empty() { self.shown.iter().filter(|s| vault::is_note(s)).cloned().collect() } else { self.choice.marked.clone() }
    }

    /// The file chosen, alone: the one a click on its row, on its tab, a
    /// tab shown in another's place, the last tab closed or a press in a
    /// note's words chose. Its row is lit, and the files' keys act on it.
    pub(crate) fn choose(&mut self, path: &Path, cx: &mut Context<Self>) {
        if self.choice.marked.len() == 1 && self.choice.marked[0] == path {
            return;
        }
        let path = path.to_path_buf();
        self.choice.marked = vec![path.clone()];
        self.choice.anchor = Some(path.clone());
        self.choice.cursor = Some(path);
        cx.notify();
    }

    /// Whether the files' keys are for the files now: the keyboard is in
    /// the tree, or the window's own, in no words.
    pub(crate) fn files_keys(&self, window: &Window) -> bool {
        self.focus.is_focused(window) || self.tree_focus.is_focused(window)
    }

    /// The rows chosen to the trash; a folder chosen with what it holds is
    /// one.
    pub(crate) fn trash_chosen(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let all = self.tree_targets();
        let tops: Vec<PathBuf> = all.iter().filter(|p| !all.iter().any(|o| o != *p && p.starts_with(o))).cloned().collect();
        self.remove(tops, window, cx);
        self.keys_to_files(window, cx);
        self.choice.cut.clear();
        cx.notify();
    }

    // -- out of the vault, and back -------------------------------------------

    /// Files and folders out of the vault. Whatever has one open writes
    /// it and lets go of it first; then each is held out of the vault
    /// (`file_undo::remove`), so ⌘Z puts it back as it was, and reaches
    /// the system's trash once that key can no longer.
    pub(crate) fn remove(&mut self, paths: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(moves) = self.take_out(paths, window, cx) {
            self.offer_undo(crate::file_undo::gone_words(&moves), "icons/trash.svg", moves, cx);
        }
    }

    /// What was just done to the files said for a moment, with Undo beside it,
    /// under a finger as under a pointer.
    pub(super) fn offer_undo(&mut self, words: String, icon: &'static str, moves: Vec<(PathBuf, PathBuf)>, cx: &mut Context<Self>) {
        let notice = super::Notice::quiet(words, icon);
        self.notice_of(super::Notice { ask: Some(super::Ask::Undo(moves)), ..notice }, cx);
    }

    /// The keyboard to the files: to the tree where it shows, or the window's
    /// own. ⌘Z is the files' there, and in a note's words the words'.
    pub(super) fn keys_to_files(&self, window: &mut Window, cx: &mut Context<Self>) {
        let tree = self.sidebar_open && !self.compact && !self.hand_home() && self.side_view == super::SideView::Notes;
        window.focus(if tree { &self.tree_focus } else { &self.focus }, cx);
    }

    /// The removal itself, saying only what went wrong: the moves it was, where
    /// all of it can be put back.
    pub(crate) fn take_out(&mut self, paths: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) -> Option<Vec<(PathBuf, PathBuf)>> {
        let root = self.vault_root().map(Path::to_path_buf);
        let paths: Vec<PathBuf> = paths.into_iter().filter(|p| root.as_deref() != Some(p.as_path())).collect();
        if paths.is_empty() {
            return None;
        }
        self.let_go(&paths, window, cx);
        let (straight, failed) = file_undo::remove(&paths, cx);
        let whole = straight == 0 && failed.is_none();
        if let Some(e) = failed {
            self.say(tf("It was not moved to the trash: {why}", &[("why", &e)]), cx);
        } else if straight > 0 {
            self.say(t("It went straight to the Trash, and cannot be taken back from here.").to_string(), cx);
        }
        self.forget_gone(&paths);
        self.reread_tree(cx);
        self.reread_assets(cx);
        crate::menubar::files_changed(cx);
        self.save_ui(window);
        cx.notify();
        file_undo::next(false, cx).filter(|_| whole).map(|(_, moves)| file_undo::back(&moves))
    }

    /// The tabs of what is on its way out, written and closed, here and in
    /// the menu bar note, and kept in mind to open again with it.
    fn let_go(&mut self, paths: &[PathBuf], window: &mut Window, cx: &mut Context<Self>) {
        let was = self.shown.clone();
        let going: Vec<(usize, PathBuf)> = self.tabs.iter().map(|t| t.path.clone()).enumerate().filter(|(_, p)| paths.iter().any(|g| p.starts_with(g))).collect();
        for (ix, p) in going {
            self.gone_tabs.retain(|(g, _, _)| *g != p);
            self.gone_tabs.push((p.clone(), was.as_ref() == Some(&p), ix));
            if let Some(ix) = self.tabs.iter().position(|t| t.path == p) {
                self.save_tab(ix, cx);
            }
            self.close_tab_as_it_is(&p, window, cx);
        }
        // No more than the journal's own length is worth keeping.
        let extra = self.gone_tabs.len().saturating_sub(100);
        self.gone_tabs.drain(..extra);
        crate::menubar::let_go(paths, cx);
    }

    /// What is gone is no longer chosen, cut or stood on.
    fn forget_gone(&mut self, paths: &[PathBuf]) {
        let gone = |p: &PathBuf| paths.iter().any(|g| p.starts_with(g));
        self.choice.marked.retain(|p| !gone(p));
        self.choice.cut.retain(|p| !gone(p));
        if self.choice.anchor.as_ref().is_some_and(gone) {
            self.choice.anchor = None;
        }
        if self.choice.cursor.as_ref().is_some_and(gone) {
            self.choice.cursor = None;
        }
    }

    /// The main window's vault changes or closes: what was done to the
    /// files is forgotten, and what was held goes to the trash.
    pub(crate) fn forget_files(&mut self, cx: &mut Context<Self>) {
        self.gone_tabs.clear();
        self.choice = Choice::default();
        file_undo::forget(cx);
    }

    /// ⌘Z and ⌘⇧Z with the keyboard on the files: the last thing done to
    /// them is taken back, or the last taken back is done again, whole or
    /// not at all, and the window follows. A removal is the file moved out
    /// of the holding folder or into it; a move and a rename are made the
    /// way they were first, links and all (`move_quietly`,
    /// `rename_quietly`).
    pub(crate) fn files_step(&mut self, again: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some((kind, moves)) = file_undo::next(again, cx) else { return };
        // What is on its way out is written and let go of first.
        let leaving: Vec<PathBuf> = moves.iter().filter(|(_, to)| file_undo::held(to, cx)).map(|(from, _)| from.clone()).collect();
        if !leaving.is_empty() {
            self.let_go(&leaving, window, cx);
        }
        let Some(op) = file_undo::take(again, cx) else { return };
        let ran = match kind {
            Kind::Removed => file_undo::run_removal(&moves, cx),
            Kind::Renamed => moves.iter().try_for_each(|(from, to)| {
                let name = to.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                self.rename_quietly(from, &name, window, cx).map(|_| ()).map_err(|e| e.to_string())
            }),
            Kind::Moved => self.move_back(&moves, window, cx),
        };
        file_undo::settle(op, again, ran.is_ok(), cx);
        match ran {
            Ok(()) => {
                let here: Vec<PathBuf> = moves.iter().filter(|(_, to)| !file_undo::held(to, cx)).map(|(_, to)| to.clone()).collect();
                self.forget_gone(&leaving);
                self.reread_tree(cx);
                self.arrived(&here, kind == Kind::Removed, window, cx);
                if kind == Kind::Removed {
                    crate::menubar::came_back(&here, cx);
                }
            }
            Err(why) if again => self.say(tf("It was not done again: {why}", &[("why", &why)]), cx),
            Err(why) => self.say(tf("It was not taken back: {why}", &[("why", &why)]), cx),
        }
        self.reread_tree(cx);
        self.reread_assets(cx);
        crate::menubar::files_changed(cx);
        self.save_ui(window);
        cx.notify();
    }

    /// What came back or moved is in sight and chosen, and a note that
    /// was open as it left the vault is open again, the one that showing.
    pub(super) fn arrived(&mut self, here: &[PathBuf], back: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(first) = here.first().cloned() else { return };
        for path in here {
            self.unfold_to(path);
        }
        if back {
            let (mut open, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut self.gone_tabs).into_iter().partition(|(p, _, _)| here.iter().any(|h| p.starts_with(h)));
            self.gone_tabs = rest;
            let was = self.shown.clone();
            let shown = open.iter().find(|(_, shown, _)| *shown).map(|(p, _, _)| p.clone()).or(was);
            // Each back in its place in the row, the leftmost first.
            open.sort_by_key(|(_, _, ix)| *ix);
            for (p, _, ix) in open {
                if !p.is_file() {
                    continue;
                }
                self.open_note(p.clone(), window, cx);
                if let Some(at) = self.tabs.iter().position(|t| t.path == p) {
                    let tab = self.tabs.remove(at);
                    self.tabs.insert(ix.min(self.tabs.len()), tab);
                    self.sort_tabs();
                }
            }
            if let Some(p) = shown.filter(|p| self.shown.as_ref() != Some(p)) {
                self.show_tab(&p, window, cx);
            }
        }
        self.choice.marked = here.to_vec();
        self.choice.anchor = Some(first.clone());
        self.choice.cursor = Some(first.clone());
        self.keep_path_in_sight(&first);
    }

    /// A move's step: each thing back into the folder it goes to, the
    /// things that share a folder together.
    fn move_back(&mut self, moves: &[(PathBuf, PathBuf)], window: &mut Window, cx: &mut Context<Self>) -> Result<(), String> {
        let mut folders: Vec<PathBuf> = Vec::new();
        for dir in moves.iter().filter_map(|(_, to)| to.parent()) {
            if !folders.iter().any(|f| f == dir) {
                folders.push(dir.to_path_buf());
            }
        }
        for into in folders {
            let items: Vec<PathBuf> = moves.iter().filter(|(_, to)| to.parent() == Some(into.as_path())).map(|(from, _)| from.clone()).collect();
            self.move_quietly(items, into, window, cx)?;
        }
        Ok(())
    }

    /// ⌘V: what was cut moved into the folder the keys stand on, or the
    /// folder of the row they stand on, or the vault's top.
    fn tree_paste(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // With nothing cut here, files copied in the Finder.
        let files = match cx.read_from_clipboard().as_ref().and_then(|c| c.entries().first().cloned()) {
            Some(ClipboardEntry::ExternalPaths(paths)) if self.choice.cut.is_empty() => paths.paths().to_vec(),
            _ => Vec::new(),
        };
        if self.choice.cut.is_empty() && files.is_empty() {
            return;
        }
        let Some(root) = self.vault_root().map(Path::to_path_buf) else { return };
        let into = match self.choice.cursor.clone() {
            Some(p) if p.is_dir() => p,
            Some(p) => p.parent().map(Path::to_path_buf).unwrap_or(root),
            None => root,
        };
        if !files.is_empty() {
            return self.bring_files(files, into, window, cx);
        }
        let items = std::mem::take(&mut self.choice.cut);
        self.move_items(items, into, window, cx);
    }

    pub(crate) fn register_tree_keys(&self, el: Stateful<Div>, cx: &mut Context<Self>) -> Stateful<Div> {
        el.key_context(TREE_CONTEXT)
            .track_focus(&self.tree_focus)
            .on_action(cx.listener(|this, _: &TreeUp, _, cx| this.tree_step(false, false, cx)))
            .on_action(cx.listener(|this, _: &TreeDown, _, cx| this.tree_step(true, false, cx)))
            .on_action(cx.listener(|this, _: &TreeExtendUp, _, cx| this.tree_step(false, true, cx)))
            .on_action(cx.listener(|this, _: &TreeExtendDown, _, cx| this.tree_step(true, true, cx)))
            .on_action(cx.listener(|this, _: &TreeLeft, window, cx| this.tree_side(false, window, cx)))
            .on_action(cx.listener(|this, _: &TreeRight, window, cx| this.tree_side(true, window, cx)))
            .on_action(cx.listener(|this, _: &TreeOpen, window, cx| this.tree_open(window, cx)))
            .on_action(cx.listener(|this, _: &TreeSelectAll, _, cx| {
                this.choice.marked = this.visible_rows().into_iter().map(|(p, _)| p).collect();
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &TreeCut, _, cx| {
                this.choice.cut = this.tree_targets();
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &TreePaste, window, cx| this.tree_paste(window, cx)))
            .on_action(cx.listener(|this, _: &TreeLetGo, _, cx| {
                this.choice.marked.clear();
                this.choice.cut.clear();
                cx.notify();
            }))
    }

    // -- moving -------------------------------------------------------------

    /// What a drag of a row carries: the rows chosen, when it is one of
    /// them, else the row alone.
    pub(crate) fn drag_of(&self, path: &Path) -> TreeDrag {
        // The rows chosen, shared by every chosen row's drag as the tree is
        // drawn (`render_tree`), not copied for each.
        let marked = self.drag_marked.borrow().clone();
        let items: std::rc::Rc<[PathBuf]> = match marked.filter(|m| m.iter().any(|p| p == path)) {
            Some(marked) => marked,
            None => std::rc::Rc::from(vec![path.to_path_buf()]),
        };
        let name: SharedString = if items.len() == 1 { path.file_name().map(|n| vault::title(Path::new(n))).unwrap_or_default().into() } else { crate::i18n::count(items.len(), "{n} item", "{n} items").into() };
        TreeDrag(items, name)
    }

    /// Rows moved into a folder, and every link with them, written down
    /// so ⌘Z takes the move back.
    pub(crate) fn move_items(&mut self, items: Vec<PathBuf>, into: PathBuf, window: &mut Window, cx: &mut Context<Self>) -> Vec<(PathBuf, PathBuf)> {
        let moved = match self.move_quietly(items, into, window, cx) {
            Ok(moves) => {
                file_undo::record(Kind::Moved, moves.clone(), cx);
                moves
            }
            Err(e) => {
                self.say(tf("Nothing was moved: {why}", &[("why", &e)]), cx);
                Vec::new()
            }
        };
        cx.notify();
        moved
    }

    /// The move itself, and every link with it (`links`), with nothing
    /// written down of it. Hands back the moves made.
    fn move_quietly(&mut self, items: Vec<PathBuf>, into: PathBuf, window: &mut Window, cx: &mut Context<Self>) -> Result<Vec<(PathBuf, PathBuf)>, String> {
        if self.vault.is_none() {
            return Ok(Vec::new());
        }
        let planned = vault::planned_moves(&items, &into).map_err(|e| e.to_string())?;
        if planned.is_empty() {
            return Ok(planned);
        }
        self.carry(&planned, window, cx).map_err(|e| e.to_string())?;
        // The folder moved into opens, so what moved is in sight.
        if let Some(v) = self.vault.as_mut() {
            if into != v.root {
                v.unfolded.insert(into.clone());
            }
        }
        self.choice.marked = planned.iter().map(|(_, to)| to.clone()).collect();
        self.save_ui(window);
        Ok(planned)
    }

    /// Everything that knows an entry by its path follows it to where it
    /// went, a rename or a move: an open note's tab (its pictures looked
    /// for from there), the
    /// note shown, the tabs closed, the folders folded, the rows chosen.
    pub(crate) fn follow_moves(&mut self, moves: &[(PathBuf, PathBuf)], window: &mut Window, cx: &mut Context<Self>) {
        file_core::together::moved(moves);
        crate::folder_look::moved(moves, cx);
        crate::menubar::moved(moves, cx);
        let moved = |p: &Path| {
            let to = vault::moved_path(p, moves);
            (to != p).then_some(to)
        };
        let root = self.vault_root().map(Path::to_path_buf);
        for ix in 0..self.tabs.len() {
            let Some(to) = moved(&self.tabs[ix].path) else { continue };
            if self.shown.as_ref() == Some(&self.tabs[ix].path) {
                self.shown = Some(to.clone());
            }
            let name = Self::tab_title(&to);
            self.tabs[ix].title.update(cx, |f, cx| {
                if f.value() != name {
                    f.set_value(name, window, cx);
                }
            });
            self.tabs[ix].note.moved(to.clone(), root.clone(), cx);
            self.tabs[ix].path = to;
        }
        if let Some(to) = self.last_shown.as_deref().and_then(moved) {
            self.last_shown = Some(to);
        }
        for p in self.closed_tabs.iter_mut().chain(&mut self.came) {
            if let Some(to) = moved(p) {
                *p = to;
            }
        }
        for p in self.choice.marked.iter_mut().chain(self.choice.anchor.iter_mut()).chain(self.choice.cursor.iter_mut()) {
            if let Some(to) = moved(p) {
                *p = to;
            }
        }
        self.home.follow(moves);
        self.assets_moved(moves);
        if let Some(v) = self.vault.as_mut() {
            v.unfolded = v.unfolded.iter().map(|f| vault::moved_path(f, moves)).collect();
        }
        let mut ui = crate::ui_state::UiState::load();
        ui.follow(moves);
        ui.save_later();
        self.sort_tabs();
        self.reread_tree(cx);
        self.save_ui(window);
    }

    /// The menu of several rows chosen together: what can be asked of
    /// them all.
    pub(crate) fn show_marked_menu(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let n = self.choice.marked.len();
        let entries = vec![
            Entry::choice("move", "icons/arrow-bar-to-right.svg", t("Move to Folder…")),
            Entry::choice("cut", "icons/scissors.svg", t("Cut")),
            Entry::choice("copy-paths", "icons/link.svg", t("Copy Paths")),
            Entry::Rule,
            Entry::choice("trash", "icons/trash.svg", crate::i18n::count(n, "Move {n} Item to Trash", "Move {n} Items to Trash")),
        ];
        self.menus.show("marked", at, entries);
        cx.notify();
    }

    pub(crate) fn marked_pick(&mut self, id: &str, window: &mut Window, cx: &mut Context<Self>) {
        match id {
            "move" => self.ask_move(self.choice.marked.clone(), window, cx),
            "cut" => self.choice.cut = self.choice.marked.clone(),
            "copy-paths" => crate::widgets::to_clipboard(self.choice.marked.iter().map(|p| p.to_string_lossy().to_string()).collect::<Vec<_>>().join("\n"), cx),
            "trash" => self.trash_chosen(window, cx),
            _ => {}
        }
        cx.notify();
    }

    /// A drag let go over a folder (or a note, which means its folder, or
    /// the room around the rows, which means the vault's top).
    pub(crate) fn tree_drop(&mut self, drag: &TreeDrag, into: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        self.move_items(drag.0.to_vec(), into, window, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::scrolled_to;
    use core::prelude::v1::test;

    #[test]
    fn a_row_is_brought_clear_of_the_fades_and_one_in_view_moves_nothing() {
        let edge = f32::from(super::super::FADE_H);
        assert_eq!(scrolled_to(300., 30., 200., 400.), None);
        assert_eq!(scrolled_to(200., 30., 200., 400.), Some(200. - edge));
        assert_eq!(scrolled_to(580., 30., 200., 400.), Some(580. + 30. + edge - 400.));
        // At the list's head there is nothing above to be clear of.
        assert_eq!(scrolled_to(0., 30., 0., 400.), None);
        assert_eq!(scrolled_to(0., 30., 90., 400.), Some(0.));
    }
}
