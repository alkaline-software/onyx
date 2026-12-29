//! A note in the studio's panes (`file_view`), as every product shows files
//! and lets them be written in: a pane a note, a viewer a window. What the
//! pane does by itself (reading, writing down every two seconds, joining what
//! another program wrote, one text in two windows, its menus) is asked of it
//! and not done again here; what is here is Onyx's: which vault a note is in,
//! its page, and what its window hears (`host.rs` answers what a pane asks of
//! the product).
//!
//! A note has no pane until it is drawn. Text of it that the disk has not is
//! held meanwhile.

mod host;
mod stand;

use std::cell::RefCell;
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::rc::{Rc, Weak};

use file_view::live;
use file_view::pane::{OnDisk, Pane, PaneEvent, Side};
use gpui::*;
use onyx_core::vault;

use super::{Aids, AssetDrag, Here, List, Look, Make, Page, Said, Set, Took, Written};

pub(crate) use file_view::live::LinkAsk;
pub(crate) use file_view::scroll::Scrollers;
pub(crate) use host::{install, keep_mono, library_changed, settle};
#[cfg(target_os = "ios")]
pub(crate) use host::links;
pub(crate) use stand::{begin, covers, escape, export, footed, over, print, router, serve, wheel};

/// The key context of a note being written in.
pub(crate) const EDITOR_CONTEXT: &str = live::LIVE_CONTEXT;

/// What the keys and the menus send to the note that has the keyboard.
pub(crate) mod act {
    pub(crate) use file_view::live::{Bold, Code, Italic, Strike, ToggleTask, Underline};
}

/// The source has a menu of its own (the pane's).
pub(crate) type SourceMenu = ();

/// The keys of a note and of what opens over the window from one.
pub(crate) fn key_bindings(cx: &App) -> Vec<KeyBinding> {
    let mut keys = file_view::shortcuts::bindings(cx);
    keys.extend(file_view::key_bindings());
    keys
}

/// An open file. Copies of it are the same one.
#[derive(Clone)]
pub(crate) struct Note {
    bell: Entity<Bell>,
    kept: Rc<RefCell<Kept>>,
}

/// One that does not keep it open.
#[derive(Clone)]
pub(crate) struct WeakNote {
    bell: WeakEntity<Bell>,
    kept: Weak<RefCell<Kept>>,
}

/// What says a note's news, whether it has a pane or not.
pub(crate) struct Bell;

impl EventEmitter<Rung> for Bell {}

/// A note's news once it is told: `Said` is handed over whole.
pub(crate) struct Rung(RefCell<Option<Said>>);

type Later = Box<dyn FnOnce(&Entity<Pane>, &mut Window, &mut App)>;

struct Kept {
    path: PathBuf,
    root: Option<PathBuf>,
    note: bool,
    look: Look,
    reading: bool,
    pane: Option<Entity<Pane>>,
    /// Text the disk has not, while there is no pane to hold it.
    typed: Option<String>,
    /// What is to be done to the pane at the next draw, which has the window.
    later: Vec<Later>,
    /// Its source shows beside it.
    beside: bool,
    /// The name over the words, for the draw at hand.
    over: Option<AnyElement>,
    _heard: Vec<Subscription>,
}

thread_local! {
    /// Every note there is, for what a pane asks of the product.
    static NOTES: RefCell<Vec<WeakNote>> = const { RefCell::new(Vec::new()) };
}

/// Every note that is open, in whatever window.
fn all() -> Vec<Note> {
    NOTES.with_borrow_mut(|n| {
        n.retain(|n| n.kept.strong_count() > 0);
        n.iter().filter_map(WeakNote::upgrade).collect()
    })
}

/// The note a pane is of.
fn of_pane(pane: &Entity<Pane>) -> Option<Note> {
    all().into_iter().find(|n| n.kept.borrow().pane.as_ref() == Some(pane))
}

impl PartialEq for Note {
    fn eq(&self, other: &Self) -> bool {
        self.bell == other.bell
    }
}

impl WeakNote {
    pub fn upgrade(&self) -> Option<Note> {
        Some(Note { bell: self.bell.upgrade()?, kept: self.kept.upgrade()? })
    }
}

impl Note {
    /// A note holding `text`, which the disk may have as `saved` or not: the
    /// text of a window that has it with changes.
    pub fn open(path: &Path, text: &str, saved: String, set: Set, cx: &mut App) -> Self {
        let note = Self::made(path, true, set, cx);
        note.kept.borrow_mut().typed = (text != saved).then(|| text.to_string());
        note
    }

    /// Any other file of the vault, to be looked at.
    pub fn open_file(path: &Path, set: Set, _: Hsla, _: &mut Window, cx: &mut App) -> Self {
        Self::made(path, false, set, cx)
    }

    fn made(path: &Path, note: bool, set: Set, cx: &mut App) -> Self {
        settle(&set.look, &set.aids, cx);
        host::root_opened(set.root.as_deref());
        let kept = Kept { path: path.to_path_buf(), root: set.root, note, look: set.look, reading: set.reading, pane: None, typed: None, later: Vec::new(), beside: false, over: None, _heard: Vec::new() };
        let note = Self { bell: cx.new(|_| Bell), kept: Rc::new(RefCell::new(kept)) };
        NOTES.with_borrow_mut(|n| n.push(note.downgrade()));
        note
    }

    pub fn downgrade(&self) -> WeakNote {
        WeakNote { bell: self.bell.downgrade(), kept: Rc::downgrade(&self.kept) }
    }

    /// The same through a rename.
    pub fn id(&self) -> EntityId {
        self.bell.entity_id()
    }

    pub fn path(&self) -> PathBuf {
        self.kept.borrow().path.clone()
    }

    /// Whether it is a note, and no other file.
    pub fn is_note(&self) -> bool {
        self.kept.borrow().note
    }

    /// Whether what shows is words on a note's page.
    pub fn reads_as_words(&self) -> bool {
        self.is_note()
    }

    /// What it says from now on, heard for as long as what this gives is kept.
    pub fn hear<T: 'static>(&self, cx: &mut Context<T>, hear: impl Fn(&mut T, Note, Said, &mut Context<T>) + 'static) -> Subscription {
        let note = self.downgrade();
        cx.subscribe(&self.bell, move |this, _, rung: &Rung, cx| {
            if let (Some(note), Some(said)) = (note.upgrade(), rung.0.take()) {
                hear(this, note, said, cx);
            }
        })
    }

    fn say(&self, said: Said, cx: &mut App) {
        self.bell.update(cx, |_, cx| cx.emit(Rung(RefCell::new(Some(said)))));
    }

    // -- its pane ---------------------------------------------------------------

    fn pane(&self) -> Option<Entity<Pane>> {
        self.kept.borrow().pane.clone()
    }

    /// Its pane, made for the window it is drawn in.
    fn pane_in(&self, window: &mut Window, cx: &mut App) -> Entity<Pane> {
        if let Some(pane) = self.pane() {
            return pane;
        }
        let path = self.path();
        // The same note with changes in another window: written, so this one
        // reads them.
        for other in all().iter().filter(|n| *n != self && n.path() == path) {
            let _ = other.write(cx);
        }
        let scrollers = stand::scrollers(window);
        let looked_at = !self.is_note();
        let pane = cx.new(|cx| if looked_at { Pane::look_at(&path, scrollers, window, cx) } else { Pane::open(&path, scrollers, host::draft_of(&path), window, cx) });
        let (me, told) = (self.downgrade(), self.downgrade());
        let heard = vec![
            cx.observe(&pane, move |_, cx| {
                if let Some(note) = me.upgrade() {
                    note.say(Said::Drawn, cx);
                }
            }),
            cx.subscribe(&pane, move |pane, ev: &PaneEvent, cx| {
                if let Some(note) = told.upgrade() {
                    note.pane_said(&pane, ev, cx);
                }
            }),
        ];
        let (typed, look, reading, beside) = {
            let mut kept = self.kept.borrow_mut();
            kept.pane = Some(pane.clone());
            kept._heard = heard;
            (kept.typed.take(), kept.look.clone(), kept.reading, kept.beside)
        };
        pane.update(cx, |p, cx| {
            // The keyboard is given to a note by who asks for it.
            p.focus_due = false;
            p.set_size(Some((look.text_px, look.mono_px)), cx);
            p.set_reading(reading, cx);
            p.set_beside(beside, cx);
        });
        if let Some(text) = typed {
            self.put_text(&text, cx);
        }
        pane
    }

    fn pane_said(&self, pane: &Entity<Pane>, ev: &PaneEvent, cx: &mut App) {
        let said = match ev {
            PaneEvent::Bad(words) => Said::Bad(words.clone()),
            PaneEvent::Done(words) => Said::Done(words.clone(), None),
            PaneEvent::Open(path) => Said::Open(path.clone()),
            // A note is followed as the vault is looked at (`went_to`).
            PaneEvent::Moved { to } if !self.is_note() && *to != self.path() => Said::Went(to.clone()),
            PaneEvent::Changed if pane.read(cx).dirty(cx) => Said::Changed,
            _ => return,
        };
        self.say(said, cx);
    }

    /// Something done to its pane with its window, once what is being done is
    /// over; where it does not show yet, as it is next drawn.
    fn soon(&self, cx: &mut App, does: impl FnOnce(&Entity<Pane>, &mut Window, &mut App) + 'static) {
        if let (Some(pane), Some(window)) = (self.pane(), stand::window_of(self)) {
            return cx.defer(move |cx| {
                let _ = window.update(cx, |_, window, cx| does(&pane, window, cx));
            });
        }
        self.kept.borrow_mut().later.push(Box::new(does));
        self.say(Said::Drawn, cx);
    }

    /// The same at once where it shows: a window that is covered draws nothing.
    fn now_or_soon(&self, window: &mut Window, cx: &mut App, does: impl FnOnce(&Entity<Pane>, &mut Window, &mut App) + 'static) {
        match self.pane().filter(|p| stand::shows(p, window, cx)) {
            Some(pane) => does(&pane, window, cx),
            None => self.soon(cx, does),
        }
    }

    // -- the file ---------------------------------------------------------------

    /// The text as it is here, typed and not yet written with the rest.
    pub fn text(&self, cx: &App) -> String {
        let kept = self.kept.borrow();
        let held = kept.pane.as_ref().and_then(|p| p.read(cx).text(cx)).or_else(|| kept.typed.clone());
        held.unwrap_or_else(|| read(&kept.path).unwrap_or_default())
    }

    /// Another text for this one, one step of undo: the stretch that differs.
    fn put_text(&self, text: &str, cx: &mut App) {
        if let Some(edit) = one_edit(&self.text(cx), text) {
            self.edit(vec![edit], cx);
        }
    }

    /// Whether it has changes the disk has not.
    pub fn dirty(&self, cx: &App) -> bool {
        let kept = self.kept.borrow();
        kept.typed.is_some() || kept.pane.as_ref().is_some_and(|p| p.read(cx).dirty(cx))
    }

    /// It has changes: the pane writes them down itself.
    pub fn changed<T: 'static>(&self, _: &mut Context<T>, _: impl FnOnce(&mut T, Note, &mut Context<T>) + 'static) {}

    /// Written now where it has changes: the text written, none where the
    /// disk has it already, or why it could not be.
    pub fn write(&self, cx: &mut App) -> Result<Option<String>, String> {
        if !self.is_note() || !self.dirty(cx) {
            return Ok(None);
        }
        if let Some(pane) = self.pane() {
            pane.update(cx, |p, cx| p.write(cx))?;
            return Ok(Some(self.text(cx)));
        }
        let (path, typed) = (self.path(), self.kept.borrow().typed.clone());
        let Some(text) = typed else { return Ok(None) };
        write(&path, &text)?;
        self.kept.borrow_mut().typed = None;
        Ok(Some(text))
    }

    /// Its changes are let go of.
    pub fn no_changes(&self, cx: &mut App) {
        self.kept.borrow_mut().typed = None;
        if let Some(pane) = self.pane() {
            pane.update(cx, |p, cx| p.let_changes_go(cx));
        }
    }

    /// The disk has another text: the pane reads it, and joins it with what
    /// was typed here (`Said::Joined`).
    pub fn disk_has(&self, _: String, cx: &mut App) -> Took {
        if let Some(pane) = self.pane() {
            pane.update(cx, |p, cx| p.tick(cx));
        }
        Took::Nothing
    }

    /// Where its file went, another program or device having moved it.
    pub fn went_to(&self, cx: &App) -> Option<PathBuf> {
        self.pane()?.read(cx).went_to(&self.path())
    }

    /// Whether another program took it off the disk or out of the vault; what was
    /// in it still shows.
    pub fn gone(&self, cx: &App) -> bool {
        self.pane().is_some_and(|p| p.read(cx).on_disk(cx) == OnDisk::Gone || p.read(cx).path != self.path())
    }

    /// Renamed or moved: its pictures and links are looked for from there.
    pub fn moved(&self, to: PathBuf, root: Option<PathBuf>, cx: &mut App) {
        {
            let mut kept = self.kept.borrow_mut();
            (kept.path, kept.root) = (to.clone(), root);
            host::root_opened(kept.root.as_deref());
        }
        if let Some(pane) = self.pane() {
            pane.update(cx, |p, cx| p.moved(to, cx));
        }
    }

    /// Out of the window: what it has there is let go of.
    pub fn let_go(&self, window: &mut Window, cx: &mut App) {
        stand::away(self, window, cx);
        if let Some(pane) = self.pane() {
            pane.update(cx, |p, cx| p.let_go(window, cx));
        }
    }

    /// The window it was drawn in is gone, and it may be drawn in another,
    /// with its caret and its undo.
    pub fn window_gone(&self, cx: &mut App) {
        if let Some(pane) = self.pane() {
            pane.update(cx, |p, cx| p.window_gone(cx));
        }
    }

    // -- its words ----------------------------------------------------------------

    /// Stretches of the text put in the place of others, one step of undo: a
    /// file's new name in the links to it. With no pane to make them in, they
    /// are made in the file.
    pub fn edit(&self, edits: Vec<(Range<usize>, String)>, cx: &mut App) {
        if let Some(pane) = self.pane() {
            if pane.update(cx, |p, cx| p.edit(edits.clone(), cx)) {
                return;
            }
        }
        let path = self.path();
        let mut kept = self.kept.borrow_mut();
        let Some(text) = kept.typed.clone().or_else(|| read(&path)) else { return };
        let after = put_in(&text, edits);
        kept.typed = write_over(&path, &text, &after).is_err().then_some(after);
    }

    pub fn set_look(&self, look: &Look, cx: &mut App) {
        self.kept.borrow_mut().look = look.clone();
        host::set_look(look, cx);
        if let Some(pane) = self.pane() {
            pane.update(cx, |p, cx| p.set_size(Some((look.text_px, look.mono_px)), cx));
        }
    }

    /// How large its words are, of the size the settings have: 1 until they are
    /// zoomed, for the name over them.
    pub fn larger(&self, cx: &App) -> f32 {
        self.pane().map_or(1., |p| p.read(cx).larger())
    }

    pub fn set_writing(&self, aids: &Aids, cx: &mut App) {
        host::set_aids(aids, cx);
    }

    /// As it reads, with nothing to type in, or to be written in.
    pub fn set_reading(&self, on: bool, cx: &mut App) {
        self.kept.borrow_mut().reading = on;
        if let Some(pane) = self.pane() {
            pane.update(cx, |p, cx| p.set_reading(on, cx));
        }
    }

    /// Whether its words take no change.
    pub fn locked(&self, _: &App) -> bool {
        let kept = self.kept.borrow();
        !kept.note || kept.reading
    }

    /// The caret into the words.
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        self.now_or_soon(window, cx, |pane, window, cx| pane.update(cx, |p, cx| p.focus_words(window, cx)));
    }

    /// Whether the keyboard is in its words, as they read.
    pub fn focused(&self, window: &Window, cx: &App) -> bool {
        self.pane().is_some_and(|p| p.read(cx).keyboard(window, cx) == Some(Side::Words))
    }

    /// What the caret stands in, for the tools to show.
    pub fn here(&self, cx: &mut App) -> Here {
        let Some(pane) = self.pane().filter(|_| self.is_note()) else { return Here::default() };
        let live::Here { heading, bold, italic, underline, strike, code, link, list, quote, undo, redo, table, .. } = pane.update(cx, |p, cx| p.here(cx));
        let list = list.map(|l| match l {
            live::Listed::Bullets => List::Bullets,
            live::Listed::Numbers => List::Numbers,
            live::Listed::Tasks => List::Tasks,
        });
        Here { heading, bold, italic, underline, strike, code, link, list, quote, undo, redo, piece: table }
    }

    /// Where a menu at the caret drops from, under a finger's.
    #[cfg(target_os = "ios")]
    pub fn caret_box(&self, cx: &App) -> Option<Bounds<Pixels>> {
        self.pane().and_then(|p| p.read(cx).caret_box(cx))
    }

    /// The note made into another file, on the export sheet; or printed.
    pub fn export(&self, cx: &mut App) {
        self.soon(cx, |_, window, cx| export(window, cx));
    }

    pub fn print(&self, cx: &mut App) {
        self.soon(cx, |_, window, cx| print(window, cx));
    }

    /// A stretch of the text brought into view and selected.
    pub fn show_place(&self, at: Range<usize>, window: &mut Window, cx: &mut App) {
        // Found in the file as the disk has it, whose line ends may be longer.
        let raw = (!self.dirty(cx)).then(|| vault::read(&self.path()).ok()).flatten().filter(|t| t.contains('\r'));
        let at = raw.map_or(at.clone(), |t| file_core::coding::plain_place(&t, at.start)..file_core::coding::plain_place(&t, at.end));
        self.show_here(at, window, cx);
    }

    /// The same of the text as it is here.
    fn show_here(&self, at: Range<usize>, window: &mut Window, cx: &mut App) {
        let pane = self.pane_in(window, cx);
        pane.update(cx, |p, cx| p.show_place(at, cx));
    }

    /// The link asked for (`Said::AskLink`), as the sheet has it.
    pub fn put_link(&self, ask: &LinkAsk, words: &str, href: &str, window: &mut Window, cx: &mut App) {
        if let Some(pane) = self.pane() {
            pane.update(cx, |p, cx| p.put_link(ask, words, href, window, cx));
        }
    }

    /// One of the Editing Tools, on the words, or where the caret is in the
    /// source.
    pub fn make(&self, make: Make, window: &mut Window, cx: &mut App) {
        let Some(pane) = self.pane().filter(|_| !self.locked(cx)) else { return };
        if make == Make::Link {
            // The window has a sheet for one.
            if let Some(ask) = pane.update(cx, |p, cx| p.link_ask(cx)) {
                self.say(Said::AskLink(ask), cx);
            }
            return;
        }
        let list = |l| match l {
            List::Bullets => live::Listed::Bullets,
            List::Numbers => live::Listed::Numbers,
            List::Tasks => live::Listed::Tasks,
        };
        let make = match make {
            Make::Undo => live::Make::Undo,
            Make::Redo => live::Make::Redo,
            Make::Heading(n) => live::Make::Heading(n),
            Make::Bold => live::Make::Bold,
            Make::Italic => live::Make::Italic,
            Make::Underline => live::Make::Underline,
            Make::Strike => live::Make::Strike,
            Make::Code => live::Make::Code,
            Make::Link => live::Make::Link,
            Make::List(l) => live::Make::List(list(l)),
            Make::Quote => live::Make::Quote,
            Make::Outdent => live::Make::Outdent,
            Make::Indent => live::Make::Indent,
            Make::Table => live::Make::Table,
        };
        pane.update(cx, |p, cx| p.make(make, window, cx));
    }

    /// A link begun in the words, in a window with no sheet to ask for one.
    pub fn begin_link(&self, cx: &mut App) {
        self.soon(cx, |pane, window, cx| pane.update(cx, |p, cx| p.make(live::Make::Link, window, cx)));
    }

    /// Files brought into the vault and put in at the caret.
    pub fn put_files(&self, files: Vec<PathBuf>, cx: &mut App) -> Task<()> {
        self.soon(cx, move |pane, window, cx| pane.update(cx, |p, cx| p.put_files(&files, window, cx)));
        Task::ready(())
    }

    /// A file of the vault's put in at the caret, or at the end of a note no
    /// caret was ever in, and in view.
    pub fn put_asset(&self, file: PathBuf, cx: &mut App) {
        self.put_files(vec![file], cx).detach();
    }

    // -- its find --------------------------------------------------------------------

    pub fn find(&self, words: &str, cx: &mut App) {
        match self.pane() {
            Some(pane) => pane.update(cx, |p, cx| p.find_words(words, cx)),
            None => {
                let words = words.to_string();
                self.soon(cx, move |pane, _, cx| pane.update(cx, |p, cx| p.find_words(&words, cx)));
            }
        }
    }

    pub fn find_step(&self, by: i64, cx: &mut App) {
        if let Some(pane) = self.pane() {
            pane.update(cx, |p, cx| p.find_step(by > 0, cx));
        }
    }

    /// The find over, its card or a bar of the window's, with the keyboard left
    /// where it is.
    pub fn find_ends(&self, window: &mut Window, cx: &mut App) {
        if let Some(pane) = self.pane() {
            pane.update(cx, |p, cx| {
                p.find_ends(cx);
                p.find_card_close(window, cx);
            });
        }
    }

    /// How many places there are, and which it is at, from none.
    pub fn found(&self, cx: &App) -> (usize, usize) {
        self.pane().map(|p| p.read(cx).found(cx)).map(|(n, at)| (n, at.saturating_sub(1))).unwrap_or_default()
    }

    /// The find of what shows, the pane's own card, with what is selected in it
    /// and with `replace` its second row: out, or away where the keyboard is in
    /// it already.
    pub fn find_out(&self, replace: bool, window: &mut Window, cx: &mut App) {
        if let Some(pane) = self.pane() {
            pane.update(cx, |p, cx| p.find_card(replace, window, cx));
        }
    }

    /// The same with these words in it and the page at the first of them: the
    /// way a search's result comes up. The keyboard stays where it is.
    pub fn find_out_with(&self, words: String, window: &mut Window, cx: &mut App) {
        self.now_or_soon(window, cx, move |pane, window, cx| pane.update(cx, |p, cx| p.find_card_for(&words, window, cx)));
    }

    /// Whether its card is out.
    pub fn finding(&self, cx: &App) -> bool {
        self.pane().is_some_and(|p| p.read(cx).find_card_out(cx))
    }

    // -- its page --------------------------------------------------------------------

    /// Its words on their page, scrolled in it and fading at an edge with
    /// more beyond.
    pub fn page(&self, page: Page, window: &mut Window, cx: &mut App) -> Stateful<Div> {
        stand::page(self, page, window, cx)
    }

    /// The page of a file that is no note.
    pub fn file_page(&self, room: Size<Pixels>, round: Pixels, foot: f32, under: bool, window: &mut Window, cx: &mut App) -> AnyElement {
        stand::file(self, room, round, foot, under, window, cx)
    }

    /// A step larger or smaller, or as it opened: a note's words, a picture, a
    /// PDF.
    pub fn zoom(&self, step: Option<bool>, window: &Window, cx: &mut App) {
        stand::zoom(step, window, cx);
    }

    // -- its source beside it ------------------------------------------------------------

    fn set_beside(&self, on: bool, cx: &mut App) {
        if std::mem::replace(&mut self.kept.borrow_mut().beside, on) != on {
            if let Some(pane) = self.pane() {
                pane.update(cx, |p, cx| p.set_beside(on, cx));
            }
        }
    }

    /// The source as it is drawn beside the note, in a card of the window's.
    pub fn source(&self, _: &Look, _: &SourceMenu, window: &mut Window, cx: &mut App) -> Written {
        self.set_beside(true, cx);
        let pane = self.pane_in(window, cx);
        let words = pane.update(cx, |p, cx| p.draw_written(cx)).unwrap_or_else(|| div().into_any_element());
        // Its fades and its find are its own.
        Written { words, room: Rc::new(|_| (px(0.), px(0.))), finds: true }
    }

    /// The keyboard to the source, at the place it is at in the words.
    pub fn go_to_source(&self, _: &Look, _: &SourceMenu, window: &mut Window, cx: &mut App) {
        self.set_beside(true, cx);
        self.now_or_soon(window, cx, |pane, window, cx| pane.update(cx, |p, cx| p.turn_hand(Side::Written, window, cx)));
    }

    pub fn in_source(&self, window: &Window, cx: &App) -> bool {
        self.pane().is_some_and(|p| p.read(cx).keyboard(window, cx) == Some(Side::Written))
    }

    /// From the source back to the same place in the words, where the
    /// keyboard is in it.
    pub fn back_from_source(&self, window: &mut Window, cx: &mut App) {
        if self.in_source(window, cx) {
            if let Some(pane) = self.pane() {
                pane.update(cx, |p, cx| p.turn_hand(Side::Words, window, cx));
            }
        }
    }

    /// The source is put away.
    pub fn source_away(&self, cx: &mut App) {
        self.set_beside(false, cx);
    }

    // -- for a probe ---------------------------------------------------------------------

    /// A step of a script's (`docs/probing.md`) that the note itself does.
    pub fn probe(&self, step: &str, window: &mut Window, cx: &mut App) {
        let (what, rest) = step.split_once('=').unwrap_or((step, ""));
        if what == "text" {
            return eprintln!("text<<<{}>>>", self.text(cx));
        }
        match what {
            // Keys as a person types them, one after another.
            "type" => {
                let words = rest.to_string();
                if !self.focused(window, cx) && !self.in_source(window, cx) {
                    self.focus(window, cx);
                }
                window.defer(cx, move |window, cx| {
                    for c in words.chars() {
                        let key = if c == ' ' { "space".to_string() } else { c.to_lowercase().to_string() };
                        let stroke = Keystroke { modifiers: Modifiers { shift: c.is_uppercase(), ..Default::default() }, key, key_char: Some(c.to_string()) };
                        window.dispatch_keystroke(stroke, cx);
                    }
                });
            }
            // The caret at the note's end.
            "end" => {
                let at = self.text(cx).len();
                self.show_here(at..at, window, cx);
            }
            // Any other is the pane's, once the note is drawn; a cell and a
            // table's choice are the note's first table's.
            _ => {
                let text = self.text(cx);
                let table = text.lines().zip(text.lines().skip(1)).position(|(_, under)| under.contains("--") && under.contains('|')).unwrap_or(0);
                let (what, rest) = match (what, rest.split_once(',')) {
                    ("cell", _) => (what.to_string(), format!("{table},{rest}")),
                    ("table", Some((choice, at))) => (what.to_string(), format!("{choice},{table},{at}")),
                    ("exports", _) => ("export".to_string(), rest.to_string()),
                    ("picture", _) => ("thing".to_string(), rest.to_string()),
                    _ => (what.to_string(), rest.to_string()),
                };
                self.now_or_soon(window, cx, move |pane, window, cx| {
                    if !pane.update(cx, |p, cx| p.step(&what, &rest, window, cx)) && !stand::step(&what, &rest, window, cx) {
                        eprintln!("onyx: no such step of a note's: {what}");
                    }
                });
            }
        }
    }

    /// Keys typed in the source, the keyboard there: each in an update of its
    /// own is the caller's.
    pub fn probe_source(&self, key: &str, look: &Look, press: &SourceMenu, window: &mut Window, cx: &mut App) {
        if !self.in_source(window, cx) {
            self.go_to_source(look, press, window, cx);
        }
        stand::step("type", key, window, cx);
    }

    /// A right click in the source, where it has shown.
    pub fn probe_source_press(&self, at: Point<Pixels>, window: &mut Window, cx: &mut App) {
        // Heard by the window, which is asking.
        window.defer(cx, move |window, cx| file_view::press("right", &[at.x.into(), at.y.into()], window, cx));
    }
}

/// A note's text as a pane has it: its line breaks plain, whatever the file
/// has.
fn read(path: &Path) -> Option<String> {
    let (coding, text) = file_core::coding::read(std::fs::read(path).ok()?)?;
    Some(coding.plain_text(&text))
}

/// The file written as it was, its line breaks and its encoding, with nothing
/// else at it. `was` is the text this one was made of: what another device
/// wrote since is joined with it.
fn write_over(path: &Path, was: &str, text: &str) -> Result<String, String> {
    let mut done = Err(String::new());
    vault::alone(path, &mut || {
        let when = std::fs::metadata(path).ok().and_then(|m| m.modified().ok());
        let now = read(path);
        let text = match &now {
            Some(now) if now != was => file_core::merge::merge(was, text, now).0,
            _ => text.to_string(),
        };
        done = write(path, &text).map(|_| text.clone());
        if let (Ok(text), true) = (&done, crate::sys::cloud::keeps_versions(path)) {
            file_core::together::wrote(path, now.as_deref().unwrap_or(was), when, text);
        }
    });
    done
}

/// The file written as it was: its line breaks and its encoding.
fn write(path: &Path, text: &str) -> Result<(), String> {
    let coding = std::fs::read(path).ok().and_then(file_core::coding::read).map(|(coding, _)| coding).unwrap_or_default();
    if path.parent().is_some_and(|dir| !dir.is_dir()) {
        return Err("its folder is no longer there".into());
    }
    let (bytes, _) = coding.write(text);
    onyx_core::paths::write_atomic(path, &bytes).map_err(|e| e.to_string())
}

/// Stretches of a text put in the place of others, all at once.
fn put_in(text: &str, mut edits: Vec<(Range<usize>, String)>) -> String {
    edits.sort_by_key(|(r, _)| std::cmp::Reverse(r.start));
    let mut out = text.to_string();
    for (r, with) in edits {
        if out.get(r.clone()).is_some() {
            out.replace_range(r, &with);
        }
    }
    out
}

/// The one edit that turns `mine` into `theirs`: the stretch between what
/// the two share at the start and at the end. None when they are the same.
fn one_edit(mine: &str, theirs: &str) -> Option<(Range<usize>, String)> {
    if mine == theirs {
        return None;
    }
    let head = mine.bytes().zip(theirs.bytes()).take_while(|(a, b)| a == b).count();
    let head = (0..=head).rev().find(|&i| mine.is_char_boundary(i) && theirs.is_char_boundary(i)).unwrap_or(0);
    let tail = mine[head..].bytes().rev().zip(theirs[head..].bytes().rev()).take_while(|(a, b)| a == b).count();
    let tail = (0..=tail).rev().find(|&i| mine.is_char_boundary(mine.len() - i) && theirs.is_char_boundary(theirs.len() - i)).unwrap_or(0);
    Some((head..mine.len() - tail, theirs[head..theirs.len() - tail].to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;

    /// A note with no pane is changed on the disk, its line ends as they were.
    #[test]
    fn a_note_not_drawn_is_written_as_it_was() {
        let dir = std::env::temp_dir().join(format!("onyx-note-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("a.md");
        std::fs::write(&path, "See [[Old]].\r\n\r\n![[Old]] é\r\n").unwrap();
        let text = read(&path).unwrap();
        assert_eq!(text, "See [[Old]].\n\n![[Old]] é\n");
        let new = put_in(&text, vec![(6..9, "New name".into()), (17..20, "New name".into())]);
        write(&path, &new).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), "See [[New name]].\r\n\r\n![[New name]] é\r\n".as_bytes());
        // Its folder gone, it is not made again.
        assert!(write(&dir.join("gone/a.md"), "x").is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_stretch_that_differs_is_one_edit() {
        assert_eq!(one_edit("same", "same"), None);
        assert_eq!(one_edit("a é b", "a è b"), Some((2..4, "è".into())));
        assert_eq!(one_edit("aa", "aaa"), Some((2..2, "a".into())));
    }
}
