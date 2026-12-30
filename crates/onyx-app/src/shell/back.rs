//! The swipe from the screen's left edge in a compact window goes back: from a
//! folder's page to the one over it (`Page::pull`), and from a file to the note it
//! was opened from, else to the vault's page. The page goes with the finger, the one
//! it goes back to under it. The vault's own page has nothing over it and claims no
//! swipe, so one from its edge is one from anywhere on it. The drawer is brought by
//! its button.

use std::path::{Path, PathBuf};

use gpui::{prelude::*, *};
use gpui_component::ActiveTheme as _;
use onyx_core::vault;

use super::{Shell, Tab, ROLL};
use crate::note::Note;
use crate::widgets::{Glide, SLIDE};

/// How many files back the way goes.
const KEPT: usize = 50;

/// A file's page on its way off, by a finger or let go.
pub(super) struct Leaving {
    /// The file under it; none for the vault's page.
    to: Option<PathBuf>,
    /// How far it has come, 0 to 1, while a finger holds it.
    at: f32,
    /// Let go: the rest of its way.
    rest: Option<Glide>,
    /// It ends off the window, and not where it stood.
    goes: bool,
}

impl Leaving {
    fn now(&self) -> f32 {
        self.rest.map_or(self.at, |g| g.now()).clamp(0., 1.)
    }
}

impl Shell {
    /// A file comes to show where another did, or where the vault's page was: the
    /// way back from it.
    pub(super) fn came_from(&mut self, left: Option<&Path>) {
        match left {
            _ if self.going_back => {}
            Some(left) => {
                self.came.push(left.to_path_buf());
                if self.came.len() > KEPT {
                    self.came.remove(0);
                }
            }
            None => self.came.clear(),
        }
    }

    /// The file the one showing was opened from, still there to be gone back to.
    fn file_before(&mut self) -> Option<PathBuf> {
        while let Some(last) = self.came.last() {
            if self.shown.as_ref() != Some(last) && last.exists() && vault::at_hand(last) {
                return Some(last.clone());
            }
            self.came.pop();
        }
        None
    }

    /// Whether the swipe from the edge has somewhere to go.
    pub(super) fn goes_back(&self) -> bool {
        self.compact && !self.sidebar_open && self.vault.is_some() && (self.shown.is_some() || self.hand_back().is_some())
    }

    pub(super) fn back_begins(&mut self, e: &BackGestureEvent, window: &mut Window, cx: &mut Context<Self>) {
        if e.phase != BackGesturePhase::Started || !self.goes_back() {
            return;
        }
        self.back_from = (e.start_position, 0.);
        if self.shown.is_none() {
            self.home.pull(0.);
        } else {
            // One let go a moment ago is where it was going first.
            self.back_ends(window, cx);
            if self.shown.is_none() {
                return;
            }
            let to = self.file_before();
            if let Some(to) = &to {
                self.ready(to, window, cx);
            }
            self.still = true;
            self.leaving = Some(Leaving { to, at: 0., rest: None, goes: false });
        }
        cx.notify();
    }

    /// A file read into a tab that does not show yet, for its page to be drawn.
    fn ready(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(ix) = self.tabs.iter().position(|t| t.path == path) {
            if !self.tabs[ix].waits {
                return;
            }
            self.tabs.remove(ix);
        }
        let note = if vault::is_note(path) {
            onyx_core::links::settle(path);
            let Ok(text) = vault::read(path) else { return };
            Note::open(path, &text, text.clone(), self.set_of(), cx)
        } else {
            Note::open_file(path, self.set_of(), super::page_ground(cx.theme()), window, cx)
        };
        let sub = Self::listen(&note, cx);
        let title = self.make_title(path, window, cx);
        self.tabs.push(Tab::new(path.to_path_buf(), note, title, sub));
        self.sort_tabs();
    }

    /// The swipe's later steps. gpui sends every one to where the swipe began, and
    /// the page that claimed it has moved from under there by then, so these are
    /// heard by the window (`Shell::render`'s listener). True when it was ours.
    pub(super) fn back_goes(&mut self, e: &BackGestureEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let held = self.leaving.as_ref().is_some_and(|l| l.rest.is_none());
        if !held && !self.home.pulled() {
            return false;
        }
        match e.phase {
            BackGesturePhase::Started => return false,
            BackGesturePhase::Progressed => {
                let at = e.progress.clamp(0., 1.);
                self.back_from.1 = self.back_from.1.max(at);
                match &mut self.leaving {
                    Some(l) => l.at = at,
                    None => self.home.pull(at),
                }
            }
            BackGesturePhase::Committed | BackGesturePhase::Cancelled => {
                // A press on the button at the edge that rolled a little is the
                // system's swipe by then, and it ends as one let go: it was a press.
                let (from, most) = self.back_from;
                let pressed = most * f32::from(self.room.width) < ROLL && self.strip_at.get().contains(&from);
                let goes = e.phase == BackGesturePhase::Committed;
                match &mut self.leaving {
                    Some(l) => {
                        l.goes = goes && !pressed;
                        l.rest = Some(Glide::going(l.at, if l.goes { 1. } else { 0. }, SLIDE));
                        if pressed {
                            // The button over a file is the drawer's.
                            self.back_ends(window, cx);
                            self.toggle_sidebar(window, cx);
                        }
                    }
                    None => self.home.let_go(goes || pressed),
                }
                self.finger_done(window, cx);
            }
        }
        cx.notify();
        true
    }

    /// The page has come to where it was going.
    fn back_ends(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(l) = self.leaving.take() else { return };
        let Some(shown) = self.shown.clone() else { return };
        if !l.goes {
            if crate::sys::one_file() {
                self.keep_one(&shown, window, cx);
            }
        } else if self.is_made(&shown) {
            // Left before it was named, a new note is none.
            self.drop_made(true, window, cx);
        } else if let Some(to) = l.to.filter(|to| self.tabs.iter().any(|t| t.path == *to)) {
            self.going_back = true;
            self.show_tab(&to, window, cx);
            self.going_back = false;
            if self.shown.as_ref() == Some(&to) {
                self.came.pop();
            }
        } else {
            self.show_home(window, cx);
        }
        // What shows now stood there already: it does not come in again.
        self.still = true;
        cx.notify();
    }

    /// How much shows of what stands over a file (its path, its cross, its bar)
    /// and of what stands there over the vault's page, as that comes from under
    /// the file: the one is gone by half way and the other comes from there, so
    /// the two are never on each other.
    pub(super) fn home_comes(&self) -> (f32, f32) {
        let t = self.leaving.as_ref().filter(|l| l.to.is_none()).map_or(0., |l| l.now());
        ((1. - 2. * t).max(0.), (2. * t - 1.).max(0.))
    }

    /// The page, and while it is left the one under it.
    pub(super) fn render_pages(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some((to, t, rests)) = self.leaving.as_ref().map(|l| (l.to.clone(), l.now(), l.rest.is_some_and(|g| g.done()))) else {
            return self.render_page(window, cx);
        };
        if rests {
            let this = cx.entity().downgrade();
            window.on_next_frame(move |window, cx| {
                let _ = this.update(cx, |s, cx| {
                    if s.leaving.as_ref().is_some_and(|l| l.rest.is_some_and(|g| g.done())) {
                        s.back_ends(window, cx);
                    }
                });
            });
        }
        let moves = self.leaving.as_ref().is_some_and(|l| l.rest.is_some());
        let shown = std::mem::replace(&mut self.shown, to);
        let under = self.render_page(window, cx);
        self.shown = shown;
        let over = self.render_page(window, cx);
        let theme = cx.theme().clone();
        let w = self.card_w;
        // Nothing of the page under it answers the finger on its way, which stays
        // where it was put down as far as a row's light knows. It takes the swipe
        // begun again there, one whose end the system never sent.
        let cover = div().absolute().inset_0().occlude().on_back_gesture(cx.listener(Self::back_begins));
        // As one folder's page goes from over another (`Front::render`).
        div()
            .size_full()
            .relative()
            .overflow_hidden()
            .bg(theme.background)
            .child(div().id("page-under").absolute().top_0().left(px((-0.3 * w * (1. - t)).round())).w(px(w)).h_full().child(under).child(cover))
            .child(div().absolute().top_0().left(px((w * t).round())).w(px(w)).h_full().bg(theme.background).child(over).child(div().absolute().top_0().h_full().left(px(-1.)).w(px(1.)).bg(theme.border)))
            .when(moves, |d| d.child(crate::widgets::next_frame()))
            .into_any_element()
    }
}
