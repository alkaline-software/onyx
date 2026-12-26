//! A note in the editor of Onyx's own (`editor.rs`), which an iPhone and an
//! iPad write in: its text, when it is written, what is done with a change on
//! the disk, its find, its source beside it, the page its words scroll in.
//! On a computer the studio's panes are behind a note (`shared.rs`); there
//! this is built for its tests alone.

mod file;

use std::cell::RefCell;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_component::scroll::ScrollableElement as _;
use gpui_component::v_flex;
use onyx_core::vault;

use super::{Aids, Here, List, Look, Make, Page, Said, Set, Took, Written, SAVE_AFTER};
use crate::editor::{Editor, EditorEvent, Mode, Words};
use crate::source::SourcePane;

pub(crate) use crate::editor::{tell_asks, LinkAsk, MenuAt, MenuIssue, Viewing, EDITOR_CONTEXT};
pub(crate) use crate::viewer::Viewer;

/// What the keys, the menus and the Editing Tools send to the note that has
/// the keyboard.
pub(crate) mod act {
    pub(crate) use crate::editor::{MakeCode as Code, MakeStrike as Strike, MakeUnderline as Underline};
    pub(crate) use crate::editor::{Bold, Italic, MakeBullets, MakeCode, MakeHeading1, MakeHeading2, MakeHeading3, MakeIndent, MakeLink, MakeNumbers, MakeQuote, MakeStrike, MakeTasks, MakeUnderline, Outdent, SelectEverything, SelectWord, ToggleTask};
}

/// A right click in a note's source.
pub(crate) struct SourcePress {
    pub at: Point<Pixels>,
    pub focus: FocusHandle,
    pub issue: Option<MenuIssue>,
    pub selection: bool,
    pub clipboard: bool,
}

/// What the window does with one.
pub(crate) type SourceMenu = Rc<dyn Fn(Note, SourcePress, &mut App)>;

thread_local! {
    /// The words the person has settled, the same for every note.
    static WORDS: RefCell<Option<Rc<Words>>> = const { RefCell::new(None) };
}

fn words() -> Rc<Words> {
    WORDS.with_borrow_mut(|w| w.get_or_insert_with(|| Rc::new(Words::load())).clone())
}

/// A marked word settled, learned or let be: every note is to be told
/// (`Note::set_writing`).
pub(crate) fn settle(issue: &MenuIssue, learn: bool) {
    let mut words = (*words()).clone();
    let kept = if learn {
        let kept = onyx_core::check::learn(&issue.words);
        words.learned = onyx_core::check::learned();
        kept
    } else if issue.spelling {
        words.passed.insert(issue.words.to_lowercase());
        Ok(())
    } else {
        let kept = onyx_core::check::ignore(&issue.rule, &issue.words);
        words.ignored = onyx_core::check::ignored();
        kept
    };
    if let Err(e) = kept {
        eprintln!("onyx: the word was not kept: {e}");
    }
    WORDS.set(Some(Rc::new(words)));
}

/// The keys of a note and of what opens over the window from one.
pub(crate) fn key_bindings(cx: &App) -> Vec<KeyBinding> {
    use crate::viewer::{ViewerClose, ViewerNext, ViewerPrev, VIEWER_CONTEXT};
    let over = Some(VIEWER_CONTEXT);
    let mut keys = vec![
        crate::sys::key("escape", ViewerClose, over, cx),
        crate::sys::key("space", ViewerClose, over, cx),
        crate::sys::key("left", ViewerPrev, over, cx),
        crate::sys::key("right", ViewerNext, over, cx),
    ];
    keys.extend(crate::editor::key_bindings(cx));
    keys.extend(crate::sublime::bindings(cx));
    keys.extend(crate::embed::key_bindings(cx));
    keys
}

/// An open file. Copies of it are the same one.
#[derive(Clone)]
pub(crate) struct Note {
    editor: Entity<Editor>,
    kept: Rc<RefCell<Kept>>,
}

/// One that does not keep it open.
#[derive(Clone)]
pub(crate) struct WeakNote {
    editor: WeakEntity<Editor>,
    kept: Weak<RefCell<Kept>>,
}

/// What is known of the file beside its words.
struct Kept {
    path: PathBuf,
    /// The text as last written or read, which a change on the disk is
    /// weighed against.
    saved: String,
    dirty: bool,
    /// The write asked for by the first change since the last one.
    due: Option<Task<()>>,
    /// Its source, once that has shown: its own, with its caret, its scroll
    /// and its history.
    beside: Option<Entity<SourcePane>>,
    /// A file that is no note, shown and never written.
    file: Option<file::File>,
}

impl PartialEq for Note {
    fn eq(&self, other: &Self) -> bool {
        self.editor == other.editor
    }
}

impl WeakNote {
    pub fn upgrade(&self) -> Option<Note> {
        Some(Note { editor: self.editor.upgrade()?, kept: self.kept.upgrade()? })
    }
}

impl Note {
    /// A note holding `text`, which the disk may have as `saved` or not: the
    /// text of a window that has it with changes.
    pub fn open(path: &Path, text: &str, saved: String, set: Set, cx: &mut App) -> Self {
        let note = Self::made(path, set, cx);
        note.kept.borrow_mut().saved = saved;
        note.editor.update(cx, |e, cx| e.set_text(text, cx));
        note
    }

    fn made(path: &Path, set: Set, cx: &mut App) -> Self {
        let editor = cx.new(Editor::new);
        editor.update(cx, |e, cx| {
            e.set_look(set.look, cx);
            e.set_place(path.to_path_buf(), set.root, cx);
            e.set_writing(&set.aids, words(), cx);
            if set.reading {
                e.set_mode(Mode::Reading, cx);
            }
        });
        let kept = Kept { path: path.to_path_buf(), saved: String::new(), dirty: false, due: None, beside: None, file: None };
        Self { editor, kept: Rc::new(RefCell::new(kept)) }
    }

    pub fn downgrade(&self) -> WeakNote {
        WeakNote { editor: self.editor.downgrade(), kept: Rc::downgrade(&self.kept) }
    }

    /// The same through a rename.
    pub fn id(&self) -> EntityId {
        self.editor.entity_id()
    }

    pub fn path(&self) -> PathBuf {
        self.kept.borrow().path.clone()
    }

    /// Whether it is a note, and no other file.
    pub fn is_note(&self) -> bool {
        self.kept.borrow().file.is_none()
    }

    /// The editor, for what is behind this module with it.
    pub(crate) fn editor(&self) -> &Entity<Editor> {
        &self.editor
    }

    /// What it says from now on, heard for as long as what this gives is kept.
    pub fn hear<T: 'static>(&self, cx: &mut Context<T>, hear: impl Fn(&mut T, Note, Said, &mut Context<T>) + 'static) -> Subscription {
        let note = self.downgrade();
        cx.subscribe(&self.editor, move |this, _, ev: &EditorEvent, cx| {
            let Some(note) = note.upgrade() else { return };
            let said = match ev {
                EditorEvent::Changed => Said::Changed,
                EditorEvent::Found => Said::Drawn,
                EditorEvent::Pressed => Said::Pressed,
                EditorEvent::OpenLink(url) => Said::Link(url.clone()),
                EditorEvent::OpenNote(name) => Said::Name(name.clone()),
                EditorEvent::Menu(at, what) => Said::Menu(*at, what.clone()),
                EditorEvent::FileMenu(at) => Said::FileMenu(*at),
                EditorEvent::View(viewing) => Said::View(viewing.clone()),
                EditorEvent::Rename(file, name) => Said::Rename(file.clone(), name.clone()),
                EditorEvent::AskLink(ask) => Said::AskLink(ask.clone()),
            };
            hear(this, note, said, cx);
        })
    }

    // -- the file ---------------------------------------------------------------

    pub fn text(&self, cx: &App) -> String {
        self.editor.read(cx).text()
    }

    /// Whether it has changes the disk has not.
    pub fn dirty(&self, _: &App) -> bool {
        self.kept.borrow().dirty
    }

    /// It has changes: `write` is called `SAVE_AFTER` from the first of
    /// them. A later one does not put that off, so typing without a pause is
    /// a write every two seconds, never one a letter, and never more than two
    /// seconds of words that only the window holds.
    pub fn changed<T: 'static>(&self, cx: &mut Context<T>, write: impl FnOnce(&mut T, Note, &mut Context<T>) + 'static) {
        let mut kept = self.kept.borrow_mut();
        if kept.file.is_some() {
            return;
        }
        kept.dirty = true;
        if kept.due.is_none() {
            let note = self.downgrade();
            kept.due = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(SAVE_AFTER).await;
                let _ = this.update(cx, |this, cx| {
                    if let Some(note) = note.upgrade() {
                        write(this, note, cx);
                    }
                });
            }));
        }
    }

    /// Written now where it has changes: the text written, none where the
    /// disk has it already, or why it could not be.
    pub fn write(&self, cx: &App) -> Result<Option<String>, String> {
        // A write due is this one.
        self.kept.borrow_mut().due = None;
        if !self.dirty(cx) {
            return Ok(None);
        }
        let text = self.text(cx);
        let mut kept = self.kept.borrow_mut();
        // Typed and taken back is no change.
        let same = text == kept.saved;
        if !same {
            vault::write(&kept.path, &text).map_err(|e| e.to_string())?;
            kept.saved = text.clone();
        }
        kept.dirty = false;
        Ok((!same).then_some(text))
    }

    /// Its changes are another's to write, or let go of.
    pub fn no_changes(&self, _: &mut App) {
        let mut kept = self.kept.borrow_mut();
        kept.dirty = false;
        kept.due = None;
    }

    /// What the disk has now. Its own write, come back, is nothing. With no
    /// changes here it is taken whole; with changes the two are joined
    /// (`merge::merge`, as Obsidian does), one step of undo, written at the
    /// next write: what was typed is never replaced.
    pub fn disk_has(&self, text: String, cx: &mut App) -> Took {
        let (base, dirty) = {
            let mut kept = self.kept.borrow_mut();
            if kept.saved == text {
                return Took::Nothing;
            }
            (std::mem::replace(&mut kept.saved, text.clone()), kept.dirty)
        };
        if !dirty {
            self.editor.update(cx, |e, cx| e.replace_text_quietly(&text, cx));
            return Took::Whole;
        }
        let mine = self.text(cx);
        let (merged, _) = onyx_core::merge::merge(&base, &mine, &text);
        // One edit, so the caret and the undo stay.
        if let Some(edit) = crate::editor::one_edit(&mine, &merged) {
            self.edit(vec![edit], cx);
        }
        Took::Joined
    }

    /// Renamed or moved: its pictures and links are looked for from there.
    pub fn moved(&self, to: PathBuf, root: Option<PathBuf>, cx: &mut App) {
        if let Some(file) = &self.kept.borrow().file {
            file.moved(to.clone(), cx);
        }
        self.editor.update(cx, |e, cx| e.set_place(to.clone(), root, cx));
        self.kept.borrow_mut().path = to;
    }

    /// Out of the window: what it has on the GPU is let go of, and a player
    /// with the keyboard gives it back.
    pub fn let_go(&self, window: &mut Window, cx: &mut App) {
        self.editor.update(cx, |e, cx| e.let_pictures_go(window, cx));
        let file = self.kept.borrow().file.as_ref().map(file::File::body);
        if let Some(body) = file {
            body.let_go(window, cx);
        }
    }

    // -- its words ----------------------------------------------------------------

    /// Stretches of the text put in the place of others, one step of undo: a
    /// file's new name in the links to it.
    pub fn edit(&self, edits: Vec<(Range<usize>, String)>, cx: &mut App) {
        self.editor.update(cx, |e, cx| e.apply_edits(edits, cx));
    }

    pub fn set_look(&self, look: &Look, cx: &mut App) {
        self.editor.update(cx, |e, cx| e.set_look(look.clone(), cx));
        if let Some(pane) = &self.kept.borrow().beside {
            pane.update(cx, |p, cx| p.set_look(look.clone(), cx));
        }
    }

    pub fn set_writing(&self, aids: &Aids, cx: &mut App) {
        self.editor.update(cx, |e, cx| e.set_writing(aids, words(), cx));
    }

    /// As it reads, with nothing to type in, or to be written in.
    pub fn set_reading(&self, on: bool, cx: &mut App) {
        self.editor.update(cx, |e, cx| e.set_mode(if on { Mode::Reading } else { Mode::Live }, cx));
    }

    /// Whether its words take no change.
    pub fn locked(&self, cx: &App) -> bool {
        self.editor.read(cx).locked()
    }

    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        let focus = self.editor.read(cx).focus_handle(cx);
        window.focus(&focus, cx);
    }

    pub fn focused(&self, window: &Window, cx: &App) -> bool {
        self.editor.read(cx).focus_handle(cx).is_focused(window)
    }

    /// What the caret stands in, for the tools to show.
    pub fn here(&self, cx: &App) -> Here {
        self.editor.read(cx).here()
    }

    /// Where a menu at the caret drops from, under a finger's.
    pub fn caret_box(&self, cx: &App) -> Option<Bounds<Pixels>> {
        self.editor.read(cx).menu_rect()
    }

    /// A stretch of the text brought into view and selected.
    pub fn show_place(&self, at: Range<usize>, window: &mut Window, cx: &mut App) {
        self.editor.update(cx, |e, cx| e.show_place(at, window, cx));
    }

    /// The marked word the caret is in.
    pub fn issue_at_caret(&self, cx: &App) -> Option<MenuIssue> {
        self.editor.read(cx).issue_at_caret()
    }

    pub fn fix(&self, issue: &MenuIssue, with: &str, cx: &mut App) {
        self.editor.update(cx, |e, cx| e.fix_issue(issue.range.clone(), with, cx));
    }

    /// The link asked for (`Said::AskLink`), as the sheet has it.
    pub fn put_link(&self, ask: &LinkAsk, words: &str, href: &str, window: &mut Window, cx: &mut App) {
        self.editor.update(cx, |e, cx| e.put_link(ask, words, href, cx));
        self.focus(window, cx);
    }

    /// One of the Editing Tools, on the words, which take the keyboard first.
    pub fn make(&self, make: Make, window: &mut Window, cx: &mut App) {
        let act: Box<dyn Action> = match make {
            Make::Undo => Box::new(gpui_component::input::Undo),
            Make::Redo => Box::new(gpui_component::input::Redo),
            Make::Heading(1) => Box::new(act::MakeHeading1),
            Make::Heading(2) => Box::new(act::MakeHeading2),
            Make::Heading(_) => Box::new(act::MakeHeading3),
            Make::Bold => Box::new(act::Bold),
            Make::Italic => Box::new(act::Italic),
            Make::Underline => Box::new(act::MakeUnderline),
            Make::Strike => Box::new(act::MakeStrike),
            Make::Code => Box::new(act::MakeCode),
            Make::Link => Box::new(act::MakeLink),
            Make::List(List::Bullets) => Box::new(act::MakeBullets),
            Make::List(List::Numbers) => Box::new(act::MakeNumbers),
            Make::List(List::Tasks) => Box::new(act::MakeTasks),
            Make::Quote => Box::new(act::MakeQuote),
            Make::Outdent => Box::new(act::Outdent),
            Make::Indent => Box::new(act::MakeIndent),
            Make::Table => return self.editor.update(cx, |e, cx| e.insert_table(cx)),
        };
        if !self.focused(window, cx) {
            self.focus(window, cx);
        }
        window.dispatch_action(act, cx);
    }

    /// Files brought into the vault and put in at the caret, which has not
    /// ended until they are there.
    pub fn put_files(&self, files: Vec<PathBuf>, cx: &mut App) -> Task<()> {
        self.editor.update(cx, |e, cx| e.attach_files(files, cx))
    }

    /// A file of the vault's put in at the caret, or at the end of a note no
    /// caret was ever in, and in view.
    pub fn put_asset(&self, file: PathBuf, cx: &mut App) {
        self.editor.update(cx, |e, cx| e.attach_at_caret(file, cx));
    }

    // -- its find --------------------------------------------------------------------

    pub fn find(&self, words: &str, cx: &mut App) {
        self.editor.update(cx, |e, cx| e.set_find(words, cx));
    }

    pub fn find_step(&self, by: i64, cx: &mut App) {
        self.editor.update(cx, |e, cx| e.find_step(by, cx));
    }

    pub fn find_ends(&self, cx: &mut App) {
        self.editor.update(cx, |e, cx| e.clear_find(cx));
    }

    /// How many places there are, and which it is at, from none.
    pub fn found(&self, cx: &App) -> (usize, usize) {
        let e = self.editor.read(cx);
        (e.find_count(), e.find_at())
    }

    // -- its page --------------------------------------------------------------------

    /// What its words scroll in, for the window's router.
    pub fn scroll(&self, cx: &App) -> ScrollHandle {
        self.editor.read(cx).scroll.clone()
    }

    /// Its words on their page, scrolled in it and fading at an edge with
    /// more beyond. The editor fills the page from its first line down, so
    /// what takes a press is one rectangle, the room round it.
    pub fn page(&self, page: Page, _: &mut Window, cx: &mut App) -> Div {
        let scroll = self.scroll(cx);
        let ground = page.ground;
        self.editor.update(cx, |e, _| {
            e.fill_page(page.fill);
            e.set_ground(ground);
            e.set_sides(page.beside);
            e.set_covered(page.covered);
        });
        div()
            .relative()
            .child(
                div()
                    .id(page.id)
                    .size_full()
                    .relative()
                    .top(page.pulled)
                    .overflow_y_scroll()
                    .track_scroll(&scroll)
                    .when_some(page.press, |d, press| d.on_mouse_down(MouseButton::Left, press))
                    .child(v_flex().min_h_full().w_full().px(page.sides).pt(page.top).pb(page.foot).gap(page.gap).child(page.over).child(self.editor.clone())),
            )
            .child(crate::shell::edge_fade_at(&scroll, ground, true, page.head))
            .child(crate::shell::edge_fade_at(&scroll, ground, false, page.round))
            .child(div().absolute().left_0().right_0().top(page.bar).bottom(page.bar).vertical_scrollbar(&scroll))
    }

    // -- its source beside it ------------------------------------------------------------

    /// The pane its source is in, made the first time it shows; `press` is a
    /// right click in it.
    fn beside(&self, look: &Look, press: &SourceMenu, window: &mut Window, cx: &mut App) -> Entity<SourcePane> {
        if let Some(pane) = &self.kept.borrow().beside {
            return pane.clone();
        }
        let (note, press, look) = (self.downgrade(), press.clone(), look.clone());
        let pane = cx.new(|cx| SourcePane::new(&self.editor, look, move |input| Self::source_menu(note.clone(), input, press.clone()), window, cx));
        self.kept.borrow_mut().beside = Some(pane.clone());
        pane
    }

    /// A right click in the source: what it was on, told once the pane's own
    /// update is done.
    fn source_menu(note: WeakNote, input: &Entity<gpui_component::input::EditorState>, press: SourceMenu) -> crate::source::MenuAt {
        let input = input.downgrade();
        Rc::new(move |at, window, cx| {
            let (note, input, press) = (note.clone(), input.clone(), press.clone());
            window.defer(cx, move |_, cx| {
                let (Some(note), Some(input)) = (note.upgrade(), input.upgrade()) else { return };
                // With nothing selected the word under the pointer is by
                // now: the editor's own right click.
                let (focus, offset, text, selection) = {
                    let s = input.read(cx);
                    (Focusable::focus_handle(s, cx), s.offset_at(at), s.value().to_string(), !s.selected_range().is_empty())
                };
                let issue = (note.text(cx) == text).then(|| note.editor.read(cx).issue_at(offset)).flatten();
                let clipboard = cx.read_from_clipboard().is_some();
                press(note, SourcePress { at, focus, issue, selection, clipboard }, cx);
            });
        })
    }

    /// The source as it is drawn beside the note.
    pub fn source(&self, look: &Look, press: &SourceMenu, window: &mut Window, cx: &mut App) -> Written {
        let pane = self.beside(look, press, window, cx);
        let state = pane.read(cx).state.clone();
        let finds = state.read(cx).search_session().open;
        let state = state.downgrade();
        let room = Rc::new(move |cx: &App| state.upgrade().map_or((px(0.), px(0.)), |s| s.read(cx).scroll_room()));
        Written { words: pane.into_any_element(), room, finds }
    }

    /// The keyboard to the source, at the place it is at in the words.
    pub fn go_to_source(&self, look: &Look, press: &SourceMenu, window: &mut Window, cx: &mut App) {
        let pane = self.beside(look, press, window, cx);
        let at = self.editor.read(cx).caret_byte();
        pane.update(cx, |p, cx| p.put_caret(at, cx));
        window.focus(&pane.focus_handle(cx), cx);
    }

    pub fn in_source(&self, window: &Window, cx: &App) -> bool {
        self.kept.borrow().beside.as_ref().is_some_and(|p| p.focus_handle(cx).contains_focused(window, cx))
    }

    /// From the source back to the same place in the words, where the
    /// keyboard is in it.
    pub fn back_from_source(&self, window: &mut Window, cx: &mut App) {
        if self.in_source(window, cx) {
            let at = self.kept.borrow().beside.as_ref().map(|p| p.read(cx).caret(cx));
            if let Some(at) = at {
                self.editor.update(cx, |e, cx| e.put_caret_at(at, window, cx));
            }
        }
    }

    // -- for a probe ---------------------------------------------------------------------

    /// A step of a script's (`docs/probing.md`) that the note itself does.
    pub fn probe(&self, step: &str, window: &mut Window, cx: &mut App) {
        let (what, rest) = step.split_once('=').unwrap_or((step, ""));
        let number = |n: usize| rest.split(',').nth(n).and_then(|n| n.trim().parse::<usize>().ok());
        let word = |n: usize| rest.split(',').nth(n).unwrap_or("");
        let editor = &self.editor;
        match (what, number(0), number(1)) {
            // Where the caret and the selection's other end stand, line and
            // byte, and the note's scroll.
            ("where", ..) => {
                let e = editor.read(cx);
                let ((al, ac), (hl, hc)) = e.selection_ends();
                eprint!("where {al}:{ac} {hl}:{hc} scroll {}", f32::from(e.scroll.offset().y));
            }
            // What ⌘C would copy, with no clipboard touched.
            ("sel", ..) => eprintln!("sel {:?}", editor.read(cx).copied_text()),
            ("tops", ..) => eprintln!("tops {:?}", editor.read(cx).line_tops()),
            ("text", ..) => eprintln!("text<<<{}>>>", self.text(cx)),
            ("end", ..) => editor.update(cx, |e, cx| e.move_to_end(cx)),
            ("type", ..) => editor.update(cx, |e, cx| e.type_text(rest, cx)),
            ("caret", Some(line), _) => editor.update(cx, |e, cx| e.move_to_line(line, cx)),
            ("scroll", ..) => {
                if let Ok(y) = rest.parse::<f32>() {
                    self.scroll(cx).set_offset(point(px(0.), px(-y)));
                }
            }
            ("cell", Some(row), Some(col)) => editor.update(cx, |e, cx| e.go_cell_probe(row, col, window, cx)),
            ("hover", Some(row), Some(col)) => editor.update(cx, |e, cx| e.hover_probe(row, col, cx)),
            ("pichover", Some(line), _) => editor.update(cx, |e, cx| e.picture_hover_probe(line, cx)),
            ("picture", Some(line), _) => editor.update(cx, |e, cx| e.picture_choice(line, word(1), cx)),
            ("layout", Some(line), Some(at)) => editor.update(cx, |e, cx| e.layout_choice(line, at, word(2), cx)),
            ("table", ..) => {
                if let (Some(row), Some(col)) = (number(1), number(2)) {
                    editor.update(cx, |e, cx| e.table_probe(word(0), row, col, cx));
                }
            }
            _ => eprintln!("onyx: no such step of a note's: {step}"),
        }
    }

    /// Keys typed in the source, the keyboard there: each in an update of its
    /// own is the caller's.
    pub fn probe_source(&self, key: &str, look: &Look, press: &SourceMenu, window: &mut Window, cx: &mut App) {
        let pane = self.beside(look, press, window, cx);
        window.focus(&pane.focus_handle(cx), cx);
        let state = pane.read(cx).state.clone();
        state.update(cx, |s, cx| EntityInputHandler::replace_text_in_range(s, None, key, window, cx));
    }

    /// A right click in the source, where it has shown.
    pub fn probe_source_press(&self, at: Point<Pixels>, window: &mut Window, cx: &mut App) {
        let Some(pane) = self.kept.borrow().beside.clone() else { return };
        let state = pane.read(cx).state.clone();
        state.update(cx, |s, cx| s.secondary_click_at(at, window, cx));
    }
}
