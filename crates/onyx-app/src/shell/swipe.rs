//! A finger to the left on a row of a list brings out Delete at the row's right,
//! as the system's own lists have it: the row goes with the finger, a short way
//! leaves the button open and a long one deletes at once. Here is where each row
//! stands on its way, and what the lists draw of it; which finger is a row's is
//! told in `row_swipe`, before the page's own swipes.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{prelude::*, *};
use gpui_component::theme::Theme;
use gpui_component::{ActiveTheme as _, Icon, Sizable as _};

use super::Shell;
use crate::i18n::t;
use crate::widgets::spring;

/// Between the row and the red beside it.
const APART: f32 = 8.;
/// The least the button is wide, and the room at either side of its word.
const LEAST: f32 = 76.;
const ROOM: f32 = 14.;
/// The share of the row's width past which a finger let go deletes.
const FAR: f32 = 0.6;
/// How fast a finger let go opens a row, or shuts it, whatever it has come to,
/// in points a second.
const FLICK: f32 = 260.;
/// How far over the way down a finger goes sideways for it to be a swipe.
pub(super) const ASIDE: f32 = 1.2;
/// How far beside a row a finger is still on it: half the room between two cards.
const BESIDE: f32 = 5.;
/// The room of a row that is gone, closing.
const CLOSES: Duration = Duration::from_millis(260);

/// A row as it was drawn last.
struct Row {
    key: SharedString,
    path: PathBuf,
    at: Hitbox,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum To {
    Shut,
    Open,
    Gone,
}

/// A row on its way, or resting open.
struct Out {
    key: SharedString,
    path: PathBuf,
    /// How far to the left it stands, where a finger has it or it set off from.
    at: f32,
    wide: f32,
    /// How far out the button is whole.
    button: f32,
    run: Option<(Instant, f32, To)>,
}

impl Out {
    fn whole(&self, to: To) -> f32 {
        match to {
            To::Shut => 0.,
            To::Open => self.button,
            To::Gone => self.wide + APART,
        }
    }

    fn now(&self) -> (f32, bool) {
        match self.run {
            None => (self.at, true),
            Some((since, speed, to)) => spring(self.at, self.whole(to), speed, since.elapsed().as_secs_f32()),
        }
    }

    fn go(&mut self, to: To, speed: f32) {
        self.at = self.now().0;
        self.run = Some((Instant::now(), speed, to));
    }

    fn to(&self) -> Option<To> {
        self.run.map(|r| r.2)
    }

    /// Whether a finger let go here deletes.
    fn far(&self) -> bool {
        self.now().0 > (self.wide * FAR).max(self.button + 24.)
    }

    /// Where it goes on to for a finger let go, `speed` to the left.
    fn let_go(&self, speed: f32) -> To {
        let at = self.now().0;
        if self.far() && speed > -FLICK {
            To::Gone
        } else if speed.abs() > FLICK {
            if speed > 0. { To::Open } else { To::Shut }
        } else if at > self.button / 2. {
            To::Open
        } else {
            To::Shut
        }
    }
}

/// The room a row left, closing in its list.
struct Room {
    key: SharedString,
    /// Where the row stood, a place down the list or its number in it, and how
    /// long the list was with it.
    at: f32,
    long: f32,
    /// How tall the row was.
    tall: f32,
    /// Since when the list has been without it.
    since: Option<Instant>,
}

/// What is left of a row's room: from where on in its list, how much there was and
/// how much there is, in what the list is measured by, and how tall the row was.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct Left {
    pub at: f32,
    pub whole: f32,
    pub now: f32,
    pub tall: f32,
}

impl Left {
    /// How much further down than its own a place in the list is still drawn.
    pub fn of(left: &Option<Self>, y: f32) -> f32 {
        left.filter(|l| y + l.whole > l.at + 0.5).map_or(0., |l| l.now)
    }
}

/// The rows of a window under a finger, one open at a time.
#[derive(Default)]
pub(crate) struct Swiped {
    rows: RefCell<Vec<Row>>,
    out: RefCell<Vec<Out>>,
    room: RefCell<Option<Room>>,
    /// The finger down shut a row as it landed, and presses nothing.
    spent: Cell<bool>,
}

/// A row's own name among all the lists that show a file.
pub(super) fn key(list: &str, path: &Path) -> SharedString {
    format!("{list}\u{1}{}", path.display()).into()
}

impl Swiped {
    /// A frame begins: the rows are named anew as they are drawn, and one no longer
    /// drawn is not open when it is seen again.
    fn frame(&self) {
        let drawn = std::mem::take(&mut *self.rows.borrow_mut());
        self.out.borrow_mut().retain(|o| if o.to() == Some(To::Shut) { !o.now().1 } else { o.to() == Some(To::Gone) || drawn.iter().any(|r| r.key == o.key) });
    }

    fn moving(&self) -> bool {
        self.out.borrow().iter().any(|o| !o.now().1) || self.room.borrow().as_ref().is_some_and(|r| r.since.is_some())
    }

    /// The row under a finger, where nothing lies over it. The thin room between two
    /// is theirs.
    fn under(&self, at: Point<Pixels>, window: &Window) -> Option<(SharedString, PathBuf, f32)> {
        let rows = self.rows.borrow();
        let on = |by: f32| rows.iter().rev().find(|r| r.at.is_hovered_at(at + point(px(0.), px(by)), window));
        [0., -BESIDE, BESIDE].into_iter().find_map(on).map(|r| (r.key.clone(), r.path.clone(), f32::from(r.at.bounds.size.width)))
    }

    /// The row that is open, or on its way there.
    fn open(&self) -> Option<SharedString> {
        self.out.borrow().iter().find(|o| !matches!(o.to(), Some(To::Shut | To::Gone))).map(|o| o.key.clone())
    }

    fn shut(&self, still: bool) {
        self.out.borrow_mut().iter_mut().filter(|o| !matches!(o.to(), Some(To::Shut | To::Gone))).for_each(|o| {
            o.go(To::Shut, 0.);
            if still {
                o.at = 0.;
            }
        });
    }

    /// Whether a place is on the red of the row that is open.
    fn on_button(&self, at: Point<Pixels>) -> bool {
        let Some(key) = self.open() else { return false };
        let out = self.out.borrow().iter().find(|o| o.key == key).map_or(0., |o| o.now().0);
        self.rows.borrow().iter().any(|r| r.key == key && r.at.bounds.contains(&at) && at.x > r.at.bounds.right() - px(out - APART))
    }

    /// How far to the left a row stands, and whether a finger let go there deletes
    /// it; none for one at rest.
    fn stands(&self, key: &str) -> Option<(f32, bool, f32)> {
        self.out.borrow().iter().find(|o| o.key == key).map(|o| (o.now().0, o.far(), o.button))
    }

    pub(super) fn is_out(&self, list: &str, path: &Path) -> bool {
        !self.out.borrow().is_empty() && self.stands(&key(list, path)).is_some()
    }

    /// The path of one that has gone all the way, said once.
    fn gone(&self) -> Option<PathBuf> {
        let mut out = self.out.borrow_mut();
        let ix = out.iter().position(|o| o.to() == Some(To::Gone) && o.now().1)?;
        let o = out.remove(ix);
        Some(o.path)
    }

    /// Whether a row is one that has gone and whose list still names it.
    fn is_away(&self, key: &str) -> bool {
        self.room.borrow().as_ref().is_some_and(|r| r.key == key && r.since.is_none()) && self.stands(key).is_none()
    }

    /// The row whose room a list is to say something of.
    pub(super) fn asks(&self, list: &str) -> Option<PathBuf> {
        self.room.borrow().as_ref().and_then(|r| r.key.split_once('\u{1}')).filter(|(of, _)| *of == list).map(|(_, path)| path.into())
    }

    /// A list that is drawn with rows after one another, so long, says where one
    /// that goes stands in it; and once it is without it gets the room it has
    /// left until that has closed. `has` is asked where the row is, if it still is.
    pub(super) fn room(&self, list: &str, long: f32, has: impl Fn(&Path) -> Option<f32>) -> Option<Left> {
        let mut room = self.room.borrow_mut();
        let r = room.as_mut()?;
        let (of, path) = r.key.split_once('\u{1}')?;
        if of != list {
            return None;
        }
        if let Some(at) = has(Path::new(path)) {
            if r.since.is_some() {
                // Back again, by Undo.
                *room = None;
            } else {
                (r.at, r.long) = (at, long);
            }
            return None;
        }
        let since = *r.since.get_or_insert_with(Instant::now);
        let (t, goes) = crate::widgets::run(since, CLOSES);
        let left = r.long - long;
        if !goes || left <= 0. {
            *room = None;
            return None;
        }
        Some(Left { at: r.at, whole: left, now: left * (1. - t), tall: r.tall })
    }

    /// A row's place, for a finger to find it by.
    fn named(self: &Rc<Self>, key: SharedString, path: &Path) -> impl IntoElement {
        let (all, path) = (self.clone(), path.to_path_buf());
        canvas(move |b, window, _| {
            let at = window.insert_hitbox(b, HitboxBehavior::Normal);
            all.rows.borrow_mut().push(Row { key, path, at });
        }, |_, _, _, _| ())
        .absolute()
        .inset_0()
    }

    /// A row as its list draws it, in a box of its own size: where it is on its way
    /// it stands to the left, with the red in the room it left, as round as it is
    /// and as far in from the box's top and foot. `row` makes the row so far to the
    /// left in the box.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn row(self: &Rc<Self>, list: &str, path: &Path, held: bool, (round, breath): (f32, f32), cx: &App, frame: Div, row: impl FnOnce(f32) -> AnyElement) -> AnyElement {
        if !cfg!(target_os = "ios") {
            return frame.child(row(0.)).into_any_element();
        }
        let key = key(list, path);
        if self.is_away(&key) {
            let tall = self.room.borrow().as_ref().map_or(0., |r| r.tall);
            return frame.h(px(tall)).into_any_element();
        }
        let named = (!held).then(|| self.named(key.clone(), path));
        let Some((out, far, button)) = self.stands(&key) else { return frame.child(row(0.)).children(named).into_any_element() };
        frame.children(named).child(red(&key, out, far, button, round, breath, cx.theme())).child(row(-out)).into_any_element()
    }
}

/// The red at a row's right: `Delete` in the middle of it while it is a button,
/// and by its near end once a finger let go deletes, as the system's.
fn red(key: &str, out: f32, far: bool, button: f32, round: f32, breath: f32, theme: &Theme) -> AnyElement {
    let wide = out - APART;
    if wide <= 0.5 {
        return div().into_any_element();
    }
    let ink = white();
    let whole = button - APART;
    let far = crate::widgets::strength(&format!("swiped-{key}"), far as u8 as f32);
    let come = (wide / whole).clamp(0., 1.);
    // The word goes with the row's edge once the red is longer than the button.
    let from = ((wide - whole) / 2.).max(0.) * (1. - far);
    div()
        .absolute()
        .right_0()
        .top(px(breath))
        .bottom(px(breath))
        .w(px(wide))
        .rounded(px(round.min(wide / 2.)))
        .overflow_hidden()
        .bg(theme.danger.blend(black().opacity(if theme.mode.is_dark() { 0.12 } else { 0. })))
        .child(hover_frames(key))
        .child(
            div().absolute().top_0().bottom_0().left(px(if wide < whole { (wide - whole) / 2. } else { from })).w(px(whole)).opacity(come * come).child(
                div()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap(px(6.))
                    .text_color(ink)
                    .text_size(px(SIZE))
                    .font_weight(FontWeight::MEDIUM)
                    .child(Icon::default().path("icons/trash.svg").with_size(px(17.)).flex_shrink_0().text_color(ink))
                    .child(div().flex_shrink_0().whitespace_nowrap().child(t("Delete"))),
            ),
        )
        .into_any_element()
}

const SIZE: f32 = 14.;

fn hover_frames(key: &str) -> impl IntoElement {
    crate::widgets::hover_layer(format!("swiped-{key}"))
}

/// How far out the button is whole: its icon and its word, and the room between it
/// and the row.
fn button(cx: &App) -> f32 {
    let word = file_view::ribbon::measure(t("Delete"), SIZE, FontWeight::MEDIUM, cx);
    (word.ceil() + 17. + 6. + 2. * ROOM).max(LEAST) + APART
}

impl Shell {
    /// Asked as each frame is built: the rows are named anew, and one that has gone
    /// all the way is deleted.
    pub(super) fn rows_drawn(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(path) = self.swiped.gone() {
            cx.defer_in(window, move |this, window, cx| {
                this.trash(path.clone(), window, cx);
                if path.exists() {
                    // It could not be, as a notice has said: back in its place.
                    *this.swiped.room.borrow_mut() = None;
                }
                cx.notify();
            });
        }
        self.swiped.frame();
    }

    pub(super) fn rows_moving(&self) -> bool {
        self.swiped.moving()
    }

    /// Whether anything stands between a finger and the lists.
    fn rows_covered(&self) -> bool {
        self.menus.open.is_some() || self.settings_in || self.hand.sheet_open
    }

    /// A finger on a row: true for all of its way from where it is known to go
    /// sideways, which scrolls nothing and turns no page. To the left it takes the
    /// row with it. To the right it is the page's, but where a row is open: that is
    /// shut, and nothing else done.
    pub(super) fn row_swipe(&mut self, e: &ScrollEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if e.source != ScrollSource::Touch {
            return false;
        }
        let d = e.delta.pixel_delta(px(20.));
        let (dx, dy) = (f32::from(d.x), f32::from(d.y));
        if e.touch_phase == TouchPhase::Started {
            self.row_hand = None;
            if dx == 0. && dy == 0. {
                // Its way is not known yet (`turn_known`).
                return false;
            }
            let aside = dx.abs() > ASIDE * dy.abs();
            let (open, spent) = (self.swiped.open(), self.swiped.spent.take());
            let under = (!self.rows_covered()).then(|| self.swiped.under(e.position, window)).flatten();
            let on = under.filter(|_| aside && (dx < 0. || open.is_some())).filter(|(key, ..)| dx < 0. || open.as_ref() == Some(key));
            let Some((key, path, wide)) = on else {
                if open.is_none() {
                    // One that this finger shut as it landed has had its swipe to the right.
                    if !(spent && aside && dx > 0.) {
                        return false;
                    }
                }
                self.swiped.shut(cx.reduce_motion());
                cx.notify();
                if aside && dx > 0. {
                    self.row_hand = Some(Hand { key: None, last: Instant::now(), speed: 0. });
                    self.end_fling(e.position, window, cx);
                    return true;
                }
                return false;
            };
            if open.as_ref() != Some(&key) {
                self.swiped.shut(cx.reduce_motion());
            }
            let mut out = self.swiped.out.borrow_mut();
            match out.iter_mut().find(|o| o.key == key) {
                Some(o) if o.to() == Some(To::Gone) => return false,
                Some(o) => {
                    o.at = o.now().0;
                    o.run = None;
                }
                None => out.push(Out { key: key.clone(), path, at: 0., wide, button: button(cx), run: None }),
            }
            drop(out);
            *self.swiped.room.borrow_mut() = None;
            self.row_hand = Some(Hand { key: Some(key), last: Instant::now() - Duration::from_millis(16), speed: 0. });
            self.unstand();
            self.end_fling(e.position, window, cx);
            cx.notify();
            return true;
        }
        let Some(hand) = self.row_hand.as_mut() else { return false };
        let ends = matches!(e.touch_phase, TouchPhase::Ended | TouchPhase::Cancelled);
        let (key, waited) = (hand.key.clone(), hand.last.elapsed());
        if !ends && dx != 0. {
            hand.speed = hand.speed * 0.4 - dx / waited.as_secs_f32().max(0.004) * 0.6;
            hand.last = Instant::now();
        }
        let speed = if waited > Duration::from_millis(90) { 0. } else { hand.speed };
        if ends {
            self.row_hand = None;
        }
        if let Some(key) = key {
            let mut out = self.swiped.out.borrow_mut();
            if let Some(o) = out.iter_mut().find(|o| o.key == key) {
                if ends {
                    let to = if e.touch_phase == TouchPhase::Cancelled { To::Shut } else { o.let_go(speed) };
                    o.go(to, speed);
                    if to == To::Gone {
                        drop(out);
                        self.row_goes(&key, cx);
                    }
                } else {
                    // Past where it stood at rest a row goes no way at all.
                    o.at = (o.at - dx).clamp(0., o.wide + APART);
                }
            }
        }
        if ends {
            self.end_fling(e.position, window, cx);
        }
        cx.notify();
        true
    }

    /// A row on its way out for good. Its list says from here on where it stands
    /// (`Swiped::room`).
    fn row_goes(&mut self, key: &SharedString, cx: &mut Context<Self>) {
        let still = cx.reduce_motion();
        if let Some(o) = self.swiped.out.borrow_mut().iter_mut().find(|o| o.key == *key) {
            if o.to() != Some(To::Gone) {
                o.go(To::Gone, 0.);
            }
            if still {
                o.at = o.whole(To::Gone);
            }
        }
        let tall = self.swiped.rows.borrow().iter().find(|r| r.key == *key).map_or(0., |r| f32::from(r.at.bounds.size.height));
        *self.swiped.room.borrow_mut() = (!still).then(|| Room { key: key.clone(), at: 0., long: 0., tall, since: None });
        cx.notify();
    }

    /// A finger put down while a row is open: beside its button it shuts the row
    /// and is spent, but for what it goes on to scroll or swipe.
    pub(super) fn rows_touched(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        if self.fling_ending {
            return;
        }
        self.swiped.spent.set(false);
        let Some(open) = self.swiped.open() else { return };
        // On the open row itself it may be about to push it back, or on.
        if self.swiped.under(at, window).is_some_and(|(key, ..)| key == open) {
            return;
        }
        self.swiped.spent.set(true);
        self.swiped.shut(cx.reduce_motion());
        cx.notify();
    }

    /// A press while a row is open, or by the finger that shut one: true where it
    /// goes no further. On the red it deletes; on the row it shuts it.
    pub(super) fn rows_pressed(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) -> bool {
        if self.swiped.spent.take() {
            return true;
        }
        let Some(key) = self.swiped.open() else { return false };
        if self.swiped.on_button(at) {
            self.row_goes(&key, cx);
        } else {
            self.swiped.shut(cx.reduce_motion());
            cx.notify();
        }
        true
    }
}

/// The finger that has a row, or that shut one and has nothing.
pub(super) struct Hand {
    key: Option<SharedString>,
    last: Instant,
    speed: f32,
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;

    fn row(at: f32) -> Out {
        Out { key: key("recent", Path::new("/v/a.md")), path: "/v/a.md".into(), at, wide: 360., button: 90., run: None }
    }

    #[test]
    fn a_short_swipe_leaves_it_open_and_a_long_one_deletes() {
        assert_eq!(row(30.).let_go(0.), To::Shut);
        assert_eq!(row(60.).let_go(0.), To::Open);
        assert_eq!(row(200.).let_go(0.), To::Open);
        assert_eq!(row(230.).let_go(0.), To::Gone);
        // By its speed, but a quick one deletes nothing on its own.
        assert_eq!(row(20.).let_go(900.), To::Open);
        assert_eq!(row(200.).let_go(2000.), To::Open);
        assert_eq!(row(80.).let_go(-900.), To::Shut);
        // Thought better of.
        assert_eq!(row(260.).let_go(-900.), To::Shut);
    }

    #[test]
    fn one_is_open_at_a_time_and_one_not_drawn_is_shut() {
        let all = Swiped::default();
        let mut o = row(90.);
        o.go(To::Open, 0.);
        all.out.borrow_mut().push(o);
        assert_eq!(all.open(), Some(key("recent", Path::new("/v/a.md"))));
        all.shut(true);
        assert_eq!(all.open(), None);
        all.frame();
        assert!(all.out.borrow().is_empty());
        all.out.borrow_mut().push(row(90.));
        all.frame();
        assert!(all.out.borrow().is_empty());
    }

    #[test]
    fn the_room_of_a_row_closes_once_its_list_is_without_it() {
        let all = Swiped::default();
        *all.room.borrow_mut() = Some(Room { key: key("recent", Path::new("/v/a.md")), at: 0., long: 0., tall: 90., since: None });
        // Another list is not asked.
        assert_eq!(all.room("tree", 500., |_| None), None);
        assert!(all.is_away(&key("recent", Path::new("/v/a.md"))));
        assert_eq!(all.room("recent", 500., |_| Some(120.)), None);
        let left = all.room("recent", 400., |_| None);
        let l = left.unwrap();
        assert!(l.at == 120. && l.whole == 100. && l.now > 90. && l.now <= 100., "{l:?}");
        // What is over it stays, and what is under it comes up.
        assert_eq!((Left::of(&left, 20.), Left::of(&left, 120.), Left::of(&left, 100.)), (0., l.now, l.now));
        // Undone, it has its place at once.
        assert_eq!(all.room("recent", 500., |_| Some(120.)), None);
        assert!(all.room.borrow().is_none());
    }
}
