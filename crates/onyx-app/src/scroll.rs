//! A scroll gesture belongs to the scroller it began in, its momentum
//! included, wherever the pointer is carried, and stops at that
//! scroller's edge.
//!
//! macOS goes on sending wheel events after the finger lifts, addressed
//! to wherever the pointer is by then, and gpui hands each to the
//! scroller under it. A momentum event is only `Moved`, so a flick in one
//! list followed by a move onto another scrolled the second. The router
//! runs in the capture phase, before any scroller: the scroller under the
//! pointer when a gesture begins (its `Started` phase, or the first event
//! after a short gap, since a mouse wheel sends no phases) owns it, and
//! every event of the gesture is applied to the owner, held to its ends,
//! and stopped.
//!
//! Every scroller that goes up and down names itself as it is drawn
//! (`name`). One that does not leaks: a flick in it scrolls whatever the
//! pointer reaches next. A strip that goes sideways on its own (the tabs)
//! is not named.
//!
//! What goes sideways inside a scroller that goes up and down (a table
//! wider than its page) says so as it is painted (the toolkit's
//! `scroll::name_side`), or it never hears the wheel: the page owns every
//! gesture over it, and moves up and down alone. It owns a gesture that
//! begins more across than down, and one that begins down it is the page's.
//!
//! A place that scrolls by a count of its own and not by a handle (a
//! terminal's rows back, a code editor that keeps its own offset) names
//! itself too, by where it is and what moves it (`name_own`), and owns a
//! gesture begun over it the same way: while the pointer stays on it the
//! wheel is its own listener's; carried off it, each event is handed to
//! what moves it (`Route::Give`) and nothing else hears it.
//!
//! ⌘ and the wheel zooms what names itself with a zoom (`name_zoom`), or
//! scrolls by its own count and hears ⌘ itself. The router says which, since
//! it hears the wheel first: a page's own listener never heard it, and ⌘ and
//! the wheel scrolled a Word document. A gesture is a zoom or a scroll from
//! its first event to its last, whatever becomes of the key.
//!
//! Whose a gesture is over such a place is told from its first few points
//! together (`SURE`), held back until then and given to its owner whole: a
//! hand going down begins with an event that leans across often enough, and
//! told from that one alone the page did not move at all.
//!
//! While something stands over the window (a menu, a card, a list a tool
//! drops), nothing under it scrolls, up and down or sideways: it says so as
//! it is drawn (`over`) and names its own scrollers with `name_over`, and the
//! wheel goes to those, or to what else is on the card, or nowhere.
//!
//! A gesture begun over nothing that scrolls (a toolbar, a margin) moves
//! no named scroller it is carried onto. What is not named (a sideways
//! strip) still has the events over it.
//!
//! All of that is the studio's (the template's `scroll.rs`). Onyx's own:
//!
//! A scroller inside another (a frame in a note, `embed.rs`) owns a
//! gesture begun over it only while it can move the gesture's way: one
//! already at its end hands a new gesture to the scroller around it, as
//! a page in a browser takes the wheel from a frame scrolled to its end.
//! A gesture under way stays where it began. A scroller that moves both
//! ways is moved both ways.
//!
//! What floats over the page and is no part of what scrolls under it (the
//! bar at a compact window's foot, the buttons at its top) says where it
//! is (`fixed`): a gesture begun on it moves nothing, as one begun on a
//! bar of the system's does not scroll the list behind it.
//!
//! On an iPhone and an iPad a scroller is pulled past its end as a list
//! of the system's is, and springs back (`stretch`): a finger that goes
//! on past the end draws the scroller after it, less the further it goes;
//! let go, it springs back; a fling that reaches the end carries on past
//! it by its speed and comes back. gpui holds a scroller's offset to its
//! ends at each frame, so the scroller itself is moved, by `stretch_of`,
//! where it is laid out.

use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{canvas, div, point, px, AnyElement, App, Bounds, DispatchPhase, Div, EntityId, Global, HitboxBehavior, IntoElement, ParentElement as _, Pixels, Point, ScrollDelta, ScrollHandle, ScrollEvent, Styled as _, TouchPhase, Window};

/// A wheel event this long after the previous one begins a new gesture.
const GAP: Duration = Duration::from_millis(150);

/// How far a gesture goes before it is told whose it is, where it may be a
/// page's or a sideways place's inside it.
const SURE: Pixels = px(4.);

/// What moves a place that scrolls by itself, given a wheel's event.
pub type Wheel = Rc<dyn Fn(&ScrollEvent, &mut Window, &mut App)>;

/// A scroller as the router knows it: a handle it moves itself, a place
/// that scrolls by its own count, where it was last laid out. A handle that
/// zooms may be wider than its room, and goes both ways.
#[derive(Clone)]
enum Scroller {
    /// With the room around it that is its own too, where it has one (the
    /// page beside a note's sheet).
    Handle(ScrollHandle, Option<Wheel>, Option<Rc<Cell<Bounds<Pixels>>>>),
    Own(Rc<Cell<Bounds<Pixels>>>, Wheel, bool),
}

impl Scroller {
    fn contains(&self, at: &gpui::Point<Pixels>) -> bool {
        match self {
            Scroller::Handle(h, _, room) => h.bounds().contains(at) || room.as_ref().is_some_and(|r| r.get().contains(at)),
            Scroller::Own(b, ..) => b.get().contains(at),
        }
    }

    /// Whether it has anything to scroll: a place of its own always may.
    fn scrolls(&self) -> bool {
        match self {
            Scroller::Handle(h, zoom, _) => h.max_offset().y > px(0.) || zoom.is_some() && h.max_offset().x > px(0.),
            Scroller::Own(..) => true,
        }
    }

    /// Whether it has room to go `dy` further: up (above 0) while it is not
    /// at its top, down while it is not at its foot.
    fn can_go(&self, dy: Pixels) -> bool {
        match self {
            Scroller::Handle(h, ..) if dy > px(0.) => h.offset().y < px(0.),
            Scroller::Handle(h, ..) if dy < px(0.) => h.offset().y > -h.max_offset().y,
            _ => true,
        }
    }

    /// Whether ⌘ and the wheel zooms it.
    fn zooms(&self) -> bool {
        matches!(self, Scroller::Own(_, _, true) | Scroller::Handle(_, Some(_), _))
    }
}

/// Who a gesture belongs to: nobody yet, nothing that scrolls, a scroller,
/// or what goes sideways alone inside one.
#[derive(Clone, Default)]
enum Owner {
    #[default]
    None,
    Nowhere,
    Some(Scroller),
    Side(Wheel),
}

/// What the router did with an event: let it go on to what is under the
/// pointer, stopped it, or gives it to what moves a place that scrolls by
/// itself, or zooms one, with ⌘ taken off it where the gesture began without.
pub enum Route {
    Pass,
    Stop,
    Give(Wheel, bool),
}

/// The router of the window being drawn, for a view the window does not draw
/// itself (a frame in a note) to name its own scrollers.
pub(crate) struct Router(pub Rc<Scrollers>);

impl Global for Router {}

#[derive(Default)]
pub struct Scrollers {
    /// The scrollers drawn in the last frame, in the order drawn: the last
    /// is on top.
    live: RefCell<Vec<Scroller>>,
    /// Those of what stands over the window, and whether anything does.
    over: RefCell<Vec<Scroller>>,
    covered: Cell<bool>,
    /// Who the gesture under way belongs to, and whether that stands over
    /// the window.
    owner: RefCell<Owner>,
    owner_over: Cell<bool>,
    /// The gesture under way began with ⌘ held, over what it zooms.
    zoom: Cell<bool>,
    /// Whose it is is not told yet: a touch may begin with events that
    /// carry no travel, or too little to say.
    still: Cell<bool>,
    /// How far it has gone while that was not told, and what of it its owner
    /// is still to be given.
    gone: Cell<Point<Pixels>>,
    owed: Cell<Point<Pixels>>,
    last: Cell<Option<Instant>>,
    /// What floats over the page's scrollers, where each was last laid out.
    fixed: RefCell<Vec<Rc<Cell<Bounds<Pixels>>>>>,
    /// While set, what is named stands over the window (`lift`).
    lifted: Cell<bool>,
    /// Whether the last event routed moved nothing, its owner being at
    /// its end that way (`spent`).
    spent: Cell<bool>,
    /// The scroller pulled past its end, and how (`stretch`).
    stretch: RefCell<Option<Stretch>>,
    /// Whether the finger of the gesture under way has lifted: what comes
    /// after is its fling.
    flung: Cell<bool>,
}

/// A scroller pulled past an end: which (its width, its height and its
/// left, which a pull does not change), how far the finger has gone past
/// the end (down at the top above 0, up at the foot below), and, once it
/// is let go or a fling struck the end, how it comes back.
struct Stretch {
    key: (Pixels, Pixels, Pixels),
    pull: f32,
    span: f32,
    back: Option<Back>,
}

#[derive(Clone, Copy)]
enum Back {
    /// Let go at `from` points out: it comes back as a spring does.
    Spring { since: Instant, from: f32 },
    /// A fling struck the end: out to `reach` and back.
    Bounce { since: Instant, reach: f32 },
}

/// How long a spring takes, in seconds, to come most of the way.
const SPRING: f32 = 0.11;

fn key_of(h: &ScrollHandle) -> (Pixels, Pixels, Pixels) {
    let b = h.bounds();
    (b.size.width, b.size.height, b.origin.x)
}

/// How far a scroller shows past its end for a finger `pull` past it:
/// UIKit's curve, less and less the further it goes, never more than
/// the scroller's height.
fn rubber(pull: f32, span: f32) -> f32 {
    let d = span.max(1.);
    let x = pull.abs();
    (1. - 1. / (x * 0.55 / d + 1.)) * d * pull.signum()
}


impl Scrollers {
    /// At the start of a view's draw: the scrollers it names are this
    /// draw's.
    pub fn begin(&self) {
        self.live.borrow_mut().clear();
        self.over.borrow_mut().clear();
        self.fixed.borrow_mut().clear();
        self.covered.set(false);
        self.lifted.set(false);
    }

    fn push(&self, s: Scroller) {
        let list = if self.lifted.get() { &self.over } else { &self.live };
        list.borrow_mut().push(s);
    }

    /// A scroller drawn now.
    pub fn name(&self, handle: &ScrollHandle) {
        self.push(Scroller::Handle(handle.clone(), None, None));
    }

    /// A scroller drawn now that a gesture begun in the room around it
    /// moves too. What stands in that room with a scroller of its own is
    /// named after it.
    #[cfg(target_os = "ios")]
    pub fn name_in(&self, handle: &ScrollHandle, room: Rc<Cell<Bounds<Pixels>>>) {
        self.push(Scroller::Handle(handle.clone(), None, Some(room)));
    }

    /// A scroller drawn now that ⌘ and the wheel zooms, by `zoom`.
    #[allow(dead_code)] // the studio's, for one that zooms
    pub fn name_zoom(&self, handle: &ScrollHandle, zoom: Wheel) {
        self.push(Scroller::Handle(handle.clone(), Some(zoom), None));
    }

    /// A place drawn now that scrolls by a count of its own: where it is
    /// (set as it is laid out) and what moves it.
    pub fn name_own(&self, bounds: Rc<Cell<Bounds<Pixels>>>, wheel: Wheel) {
        self.push(Scroller::Own(bounds, wheel, false));
    }

    /// The same, whose own listener zooms it at ⌘ and the wheel.
    #[allow(dead_code)] // the studio's; nothing of Onyx's own zooms so
    pub fn name_own_zoom(&self, bounds: Rc<Cell<Bounds<Pixels>>>, wheel: Wheel) {
        self.push(Scroller::Own(bounds, wheel, true));
    }

    /// Something stands over the window in this draw: what is under it does
    /// not scroll.
    pub fn over(&self) {
        self.covered.set(true);
    }

    /// A scroller of what stands over the window.
    pub fn name_over(&self, handle: &ScrollHandle) {
        self.covered.set(true);
        self.over.borrow_mut().push(Scroller::Handle(handle.clone(), None, None));
    }

    /// A thing drawn now over the page's scrollers that is no part of
    /// them: a gesture begun on it belongs to nothing that scrolls.
    pub fn fixed(&self, bounds: Rc<Cell<Bounds<Pixels>>>) {
        self.fixed.borrow_mut().push(bounds);
    }

    /// Whether a place is on such a thing, with nothing over the window.
    fn on_fixed(&self, at: &gpui::Point<Pixels>) -> bool {
        !self.covered.get() && self.fixed.borrow().iter().any(|b| b.get().contains(at))
    }

    /// Whether a touch at `at` is in the scroller the gesture routed last
    /// belongs to: a touch that lands while a fling still goes stops the
    /// fling when it is, and is a press of its own when it is not.
    pub fn owned_at(&self, at: &gpui::Point<Pixels>) -> bool {
        !self.on_fixed(at) && matches!(&*self.owner.borrow(), Owner::Some(s) if s.contains(at))
    }

    /// Whether the gesture routed last began over nothing that scrolls.
    pub fn nowhere(&self) -> bool {
        matches!(&*self.owner.borrow(), Owner::Nowhere)
    }

    /// From here until `lift(false)`, what is drawn stands over the
    /// window, and the scrollers it names are its own: a fly-out drawing
    /// a part of the window that scrolls.
    pub fn lift(&self, on: bool) {
        if on {
            self.covered.set(true);
        }
        self.lifted.set(on);
    }

    /// Whether the last event routed asked its owner to move and could
    /// not, the owner standing at its end that way. A finger's fling goes
    /// on by gpui's own count for as long as its speed lasts, whether
    /// anything still moves or not, and a touch in that time is read as
    /// one that stops the fling, never a tap: the window ends a fling
    /// that is spent (`Shell::end_fling`).
    pub fn spent(&self) -> bool {
        self.spent.get()
    }

    /// How far the scroller of `handle` is drawn past its end now: down at
    /// its top above 0, up at its foot below. Nothing off an iPhone and an
    /// iPad, or for any other scroller.
    pub fn stretch_of(&self, handle: &ScrollHandle) -> Pixels {
        let mut stretch = self.stretch.borrow_mut();
        let Some(st) = stretch.as_mut() else { return px(0.) };
        if st.key != key_of(handle) {
            return px(0.);
        }
        let shown = match st.back {
            None => rubber(st.pull, st.span),
            Some(Back::Spring { since, from }) => {
                let t = waits(since, 1.);
                from * (1. + t) * (-t).exp()
            }
            Some(Back::Bounce { since, reach }) => {
                let t = waits(since, 0.9);
                reach * t * (1. - t).exp()
            }
        };
        if st.back.is_some() && shown.abs() < 0.3 && match st.back {
            Some(Back::Spring { since, .. } | Back::Bounce { since, .. }) => since.elapsed().as_secs_f32() > SPRING * 2.,
            None => false,
        } {
            *stretch = None;
            return px(0.);
        }
        px(shown)
    }

    /// Whether a scroller is past its end, coming back: the window draws
    /// another frame while it is.
    pub fn stretching(&self) -> bool {
        self.stretch.borrow().as_ref().is_some_and(|s| s.back.is_some())
    }

    /// A gesture's step on a scroller at an end: what of `dy` the end did
    /// not take goes into the stretch, and what a stretch gives back first
    /// comes out of it. Returns what is left to scroll the content by.
    fn pull(&self, h: &ScrollHandle, was: Pixels, dy: Pixels, begins: bool) -> Pixels {
        if !cfg!(target_os = "ios") {
            return dy;
        }
        let key = key_of(h);
        let span = f32::from(h.bounds().size.height);
        let max = h.max_offset().y;
        let mut stretch = self.stretch.borrow_mut();
        // A new gesture takes hold of a stretch coming back where it is.
        if let Some(st) = stretch.as_mut().filter(|st| st.key == key && st.back.is_some() && begins) {
            let now = drop_back(st);
            st.pull = unrubber(now, span);
            st.back = None;
        }
        let mut dy = f32::from(dy);
        if self.flung.get() {
            // The fling's own steps: one that reaches past the end bounces
            // there, by how fast it came, and the fling is spent.
            let y = f32::from(was) + dy;
            let past = if y > 0. { y } else if y < -f32::from(max) { y + f32::from(max) } else { 0. };
            if past != 0. && stretch.as_ref().is_none_or(|st| st.back.is_none()) {
                let reach = (dy.abs() * 5.).clamp(10., span * 0.12) * past.signum();
                *stretch = Some(Stretch { key, pull: 0., span, back: Some(Back::Bounce { since: Instant::now(), reach }) });
            }
            return px(dy);
        }
        if let Some(st) = stretch.as_mut().filter(|st| st.key == key && st.back.is_none()) {
            // A pull past an end gives way first to a step back toward it.
            if (st.pull > 0. && dy < 0.) || (st.pull < 0. && dy > 0.) {
                let after = st.pull + dy;
                if after.signum() == st.pull.signum() {
                    st.pull = after;
                    dy = 0.;
                } else {
                    dy = after;
                    st.pull = 0.;
                }
            } else {
                st.pull += dy;
                dy = 0.;
            }
            return px(dy);
        }
        let y = f32::from(was) + dy;
        let past = if y > 0. { y } else if y < -f32::from(max) { y + f32::from(max) } else { 0. };
        if past != 0. {
            *stretch = Some(Stretch { key, pull: past, span, back: None });
            return px(dy - past);
        }
        px(dy)
    }

    /// The finger lifted: a stretch it held springs back.
    fn let_go(&self) {
        if let Some(st) = self.stretch.borrow_mut().as_mut().filter(|st| st.back.is_none()) {
            st.back = Some(Back::Spring { since: Instant::now(), from: rubber(st.pull, st.span) });
            st.pull = 0.;
        }
    }

    /// While a panel of the system's stands over the window nothing scrolls,
    /// and a gesture under way ends.
    pub fn stop(&self) -> Route {
        self.spent.set(false);
        self.zoom.set(false);
        *self.owner.borrow_mut() = Owner::None;
        Route::Stop
    }

    /// What of a gesture was held back until its owner was known, to be
    /// added to the event its owner is given now.
    fn owed(&self) -> Point<Pixels> {
        self.owed.take()
    }

    /// One wheel event, in the capture phase: what to do with it. `side` is
    /// what goes sideways alone under the pointer, and `on_card` whether the
    /// pointer is on something that takes it from all that is under it.
    pub fn route(&self, e: &ScrollEvent, side: Option<Wheel>, on_card: bool) -> Route {
        self.spent.set(false);
        let now = Instant::now();
        let since = self.last.get().map(|at| now.duration_since(at));
        let fresh = since.is_none_or(|since| since > GAP);
        self.last.set(Some(now));
        self.owed.set(Point::default());
        let begins = match e.touch_phase {
            TouchPhase::Started => true,
            TouchPhase::Moved => fresh,
            TouchPhase::Ended | TouchPhase::Cancelled => false,
        };
        if e.source == gpui::ScrollSource::Touch {
            match e.touch_phase {
                TouchPhase::Started => self.flung.set(false),
                TouchPhase::Ended | TouchPhase::Cancelled if !self.flung.get() => {
                    self.flung.set(true);
                    self.let_go();
                }
                _ => {}
            }
        }
        let covered = self.covered.get();
        let side = side.filter(|_| !covered);
        let list = if covered { self.over.borrow().clone() } else { self.live.borrow().clone() };
        let delta = e.delta.pixel_delta(px(20.));
        if begins {
            // A slow hand's first points are a gesture's all the same, though
            // each comes a while after the last.
            let slow = self.still.get() && e.touch_phase == TouchPhase::Moved && since.is_some_and(|since| since < Duration::from_secs(1));
            if !slow {
                self.gone.set(Point::default());
            }
            self.still.set(true);
            self.zoom.set(false);
            *self.owner.borrow_mut() = Owner::None;
        }
        let gone = self.gone.get() + delta;
        let mut told = false;
        if self.still.get() && gone != Point::default() {
            let held = command(&e.modifiers);
            let ends = matches!(e.touch_phase, TouchPhase::Ended | TouchPhase::Cancelled);
            if side.is_some() && !held && !ends && e.delta.precise() && gone.x.abs().max(gone.y.abs()) < SURE {
                self.gone.set(gone);
                return Route::Stop;
            }
            self.still.set(false);
            told = true;
            self.gone.set(Point::default());
            self.owed.set(gone - delta);
            let across = gone.x.abs() > gone.y.abs();
            // The top scroller under the pointer with something to scroll,
            // or to zoom: a page that fits its room scrolls nowhere. Of
            // those one in another, the top one that can go the gesture's
            // way, where any can.
            let there: Vec<&Scroller> = list.iter().rev().filter(|s| s.contains(&e.position) && (s.scrolls() || held && s.zooms())).collect();
            let under = there.iter().find(|s| held && s.zooms() || s.can_go(gone.y)).or(there.first()).map(|s| (*s).clone()).filter(|_| !self.on_fixed(&e.position));
            self.zoom.set(held && under.as_ref().is_some_and(Scroller::zooms));
            self.owner_over.set(covered);
            *self.owner.borrow_mut() = match side.filter(|_| across && !self.zoom.get()) {
                Some(wheel) => Owner::Side(wheel),
                None => under.map_or(Owner::Nowhere, Owner::Some),
            };
        }
        // A gesture begun under what now stands over the window ends there.
        if covered && !self.owner_over.get() {
            self.zoom.set(false);
            *self.owner.borrow_mut() = Owner::None;
        }
        let owner = self.owner.borrow().clone();
        // What a gesture is stays what it began as: ⌘ let go while a zoom's
        // momentum runs does not send the page off, and ⌘ pressed for
        // something else while a page still runs does not zoom it.
        if self.zoom.get() {
            return match owner {
                _ if !command(&e.modifiers) => Route::Stop,
                Owner::Some(Scroller::Handle(_, Some(zoom), _)) => Route::Give(zoom, true),
                Owner::Some(Scroller::Own(bounds, wheel, _)) if !bounds.get().contains(&e.position) => Route::Give(wheel, true),
                _ => Route::Pass,
            };
        }
        match owner {
            Owner::None if covered && !on_card => Route::Stop,
            Owner::None => Route::Pass,
            // Begun over nothing that scrolls: it moves no scroller it is
            // carried onto, and what is not named has it.
            Owner::Nowhere => {
                if covered && !on_card || list.iter().any(|s| s.contains(&e.position)) {
                    Route::Stop
                } else {
                    Route::Pass
                }
            }
            Owner::Some(Scroller::Own(bounds, wheel, _)) => {
                if bounds.get().contains(&e.position) && !command(&e.modifiers) {
                    Route::Pass
                } else {
                    Route::Give(wheel, false)
                }
            }
            // Wherever the pointer is by now: it is what the gesture began on.
            Owner::Side(wheel) => Route::Give(wheel, false),
            Owner::Some(Scroller::Handle(owner, ..)) => {
                let delta = delta + self.owed();
                let (was, most) = (owner.offset(), owner.max_offset());
                // A scroll down the page that leans a little stays down it.
                let dx = if delta.x.abs() < delta.y.abs() * 0.35 { px(0.) } else { delta.x };
                let dy = if e.source == gpui::ScrollSource::Touch { self.pull(&owner, was.y, delta.y, told) } else { delta.y };
                let x = if dx == px(0.) { was.x } else { (was.x + dx).clamp(-most.x, px(0.)) };
                let y = (was.y + dy).clamp(-most.y, px(0.));
                owner.set_offset(point(x, y));
                // A finger drawing the scroller past its end has not spent its gesture.
                let held = !self.flung.get() && self.stretch.borrow().as_ref().is_some_and(|s| s.back.is_none());
                self.spent.set(!held && (delta.x != px(0.) || delta.y != px(0.)) && x == was.x && y == was.y);
                Route::Stop
            }
        }
    }

    /// Whether something named here stands over the window.
    pub fn covers(&self) -> bool {
        self.covered.get()
    }

    /// One wheel event heard in the capture phase and done with (`route`):
    /// what `router` does with each, for a window that has a router of its
    /// own and gives this one the events over a part of it.
    pub fn hear(&self, e: &ScrollEvent, on_card: bool, view: EntityId, window: &mut Window, cx: &mut App) {
        let routed = if crate::sys::sheet_over(window) { self.stop() } else { self.route(e, gpui_component::scroll::side_under(window, cx), on_card) };
        match routed {
            Route::Stop => {
                cx.stop_propagation();
                cx.notify(view);
            }
            Route::Give(wheel, zooms) => {
                cx.stop_propagation();
                let mut e = e.clone();
                let owed = self.owed();
                if owed != Point::default() {
                    e.delta = ScrollDelta::Pixels(e.delta.pixel_delta(px(20.)) + owed);
                }
                if !zooms {
                    // A scroll, whatever is held now.
                    e.modifiers = gpui::Modifiers::default();
                }
                wheel(&e, window, cx);
            }
            Route::Pass => {}
        }
    }
}

/// The router of a window, a child of its root: a raw listener in the
/// capture phase, registered at paint, before any scroller hears the wheel.
/// `view` is drawn again as what it holds is scrolled. The view calls
/// `Scrollers::begin` as it begins to draw.
pub fn router(scrollers: &Rc<Scrollers>, view: EntityId) -> impl IntoElement {
    let scrollers = scrollers.clone();
    canvas(
        // The whole window's, under everything in it: where something takes
        // the pointer from this, it takes it from every scroller too.
        |_, window, _| window.insert_hitbox(Bounds::new(Point::default(), window.viewport_size()), HitboxBehavior::Normal),
        move |_, all, window, _| {
            window.on_mouse_event(move |e: &ScrollEvent, phase, window, cx| {
                if phase != DispatchPhase::Capture {
                    return;
                }
                scrollers.hear(e, !all.should_handle_scroll(window), view, window, cx);
            });
        },
    )
    .absolute()
    .size_0()
}

/// Which of a list's `len` rows, each `each` high from one to the next, are
/// in sight or a row past it, `lead` down in what `handle` scrolls: only
/// these are built, with room for the rest above and below (`rows_in_sight`).
/// A row built is its closures, its strings and its words shaped, at every
/// draw: a commit of 4,920 files took 190 ms a draw for the thirty rows
/// anyone saw. The scroller holds a wheel turned past the end only as it is
/// laid out, so the place is held to the list here, or a frame came up empty.
#[allow(dead_code)] // the studio's, for a list that grows with use
pub fn sight(handle: &ScrollHandle, lead: f32, each: f32, len: usize) -> Range<usize> {
    let room = f32::from(handle.bounds().size.height);
    // Before the first layout nothing is known of the room.
    sight_of(-f32::from(handle.offset().y), if room > 0. { room } else { 1600. }, lead, each, len)
}

fn sight_of(at: f32, room: f32, lead: f32, each: f32, len: usize) -> Range<usize> {
    let at = (at.min(lead + len as f32 * each - room) - lead).max(0.);
    let first = ((at / each) as usize).saturating_sub(1).min(len);
    first..(((at + room) / each).ceil() as usize + 1).clamp(first, len)
}

/// A list's rows as `sight` has them: those in sight made by `row`, in a
/// column as tall as all `len` of them, `gap` between two.
#[allow(dead_code)] // the studio's, for a list that grows with use
pub fn rows_in_sight(handle: &ScrollHandle, lead: f32, each: f32, gap: f32, len: usize, mut row: impl FnMut(usize) -> AnyElement) -> Div {
    let seen = sight(handle, lead, each, len);
    let tall = (len as f32 * each - gap).max(0.);
    let mut col = div().relative().flex_shrink_0().w_full().h(px(tall)).flex().flex_col().gap(px(gap)).pt(px(seen.start as f32 * each));
    for ix in seen {
        col = col.child(row(ix));
    }
    col
}

/// Scroll `handle` as little as brings the row `ix` of such a list into
/// view: a row out of sight is not built, so the scroller has no child to
/// be told of.
#[allow(dead_code)] // the studio's, for a list that grows with use
pub fn show_row(handle: &ScrollHandle, lead: f32, each: f32, ix: usize) {
    let (room, off) = (f32::from(handle.bounds().size.height), -f32::from(handle.offset().y));
    let (top, foot) = (lead + ix as f32 * each, lead + (ix + 1) as f32 * each);
    if top < off {
        handle.set_offset(point(handle.offset().x, px(-(top - lead).max(0.))));
    } else if room > 0. && foot > off + room {
        handle.set_offset(point(handle.offset().x, px(room - foot)));
    }
}

/// Where a stretch coming back is now.
fn drop_back(st: &Stretch) -> f32 {
    match st.back {
        Some(Back::Spring { since, from }) => {
            let t = waits(since, 1.);
            from * (1. + t) * (-t).exp()
        }
        Some(Back::Bounce { since, reach }) => {
            let t = waits(since, 0.9);
            reach * t * (1. - t).exp()
        }
        None => rubber(st.pull, st.span),
    }
}

/// How many of its times (`SPRING`, `by` as long) a spring has come: no share
/// of a way, so no `Glide`.
fn waits(since: Instant, by: f32) -> f32 {
    since.elapsed().as_secs_f32().max(0.) / SPRING / by
}

/// The finger's pull that `rubber` shows as `shown`.
fn unrubber(shown: f32, span: f32) -> f32 {
    let d = span.max(1.);
    let x = (shown.abs() / d).min(0.99);
    (x / (1. - x)) * d / 0.55 * shown.signum()
}

/// The part of a list in sight, for one whose rows are laid one after another
/// as they are made (a tree): a row out of it is made of nothing, and the room
/// of those passed over is one empty box.
pub struct Seen {
    from: f32,
    to: f32,
    y: f32,
    gap: f32,
}

impl Seen {
    /// What `handle` shows with a row past it at either end, the list
    /// beginning `lead` down; before the first layout, more than any window.
    pub fn of(handle: &ScrollHandle, lead: f32, over: f32) -> Self {
        let room = f32::from(handle.bounds().size.height);
        let at = -f32::from(handle.offset().y) - lead;
        Self { from: at - over, to: at + if room > 0. { room } else { 1600. } + over, y: 0., gap: 0. }
    }

    /// The part of it that lies in a box begun here, the first row of the box
    /// at nothing.
    pub fn within(&self) -> Self {
        Self { from: self.from - self.y, to: self.to - self.y, y: 0., gap: 0. }
    }

    /// The next row, `tall`: made where it is in sight.
    pub fn row(&mut self, tall: f32, out: &mut Vec<AnyElement>, make: impl FnOnce() -> AnyElement) {
        if self.y + tall > self.from && self.y < self.to {
            self.end(out);
            out.push(make());
        } else {
            self.gap += tall;
        }
        self.y += tall;
    }

    /// The room of what was passed over, after the last row.
    pub fn end(&mut self, out: &mut Vec<AnyElement>) {
        let gap = std::mem::take(&mut self.gap);
        if gap > 0. {
            out.push(div().h(px(gap)).flex_shrink_0().into_any_element());
        }
    }
}

/// Whether ⌘ is held, which is Ctrl off a Mac.
pub fn command(held: &gpui::Modifiers) -> bool {
    if cfg!(target_os = "macos") { held.platform } else { held.control }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{size, Modifiers, ScrollDelta};

    fn event(cmd: bool, phase: TouchPhase) -> ScrollEvent {
        let modifiers = if cmd { Modifiers { platform: cfg!(target_os = "macos"), control: !cfg!(target_os = "macos"), ..Default::default() } } else { Modifiers::default() };
        ScrollEvent { position: point(px(50.), px(50.)), delta: ScrollDelta::Pixels(point(px(0.), px(-10.))), modifiers, touch_phase: phase, ..Default::default() }
    }

    fn over(zooms: bool) -> Scrollers {
        let all = Scrollers::default();
        let at = Rc::new(Cell::new(Bounds::new(point(px(0.), px(0.)), size(px(100.), px(100.)))));
        let nothing: Wheel = Rc::new(|_, _, _| {});
        if zooms { all.name_own_zoom(at, nothing) } else { all.name_own(at, nothing) }
        all
    }

    /// A gesture is a zoom or a scroll to its last event, whatever becomes
    /// of ⌘ on the way.
    #[test]
    fn a_gesture_stays_what_it_began_as() {
        let pages = over(true);
        assert!(matches!(pages.route(&event(true, TouchPhase::Started), None, false), Route::Pass));
        assert!(matches!(pages.route(&event(false, TouchPhase::Moved), None, false), Route::Stop));
        assert!(matches!(pages.route(&event(false, TouchPhase::Started), None, false), Route::Pass));
        assert!(matches!(pages.route(&event(true, TouchPhase::Moved), None, false), Route::Give(_, false)));
        // What does not zoom scrolls with ⌘ held.
        let code = over(false);
        assert!(matches!(code.route(&event(true, TouchPhase::Started), None, false), Route::Give(_, false)));
    }

    fn stroke(x: f32, y: f32, phase: TouchPhase) -> ScrollEvent {
        ScrollEvent { position: point(px(50.), px(50.)), delta: ScrollDelta::Pixels(point(px(x), px(y))), modifiers: Modifiers::default(), touch_phase: phase, ..Default::default() }
    }

    /// With something over the window nothing under it hears the wheel, up
    /// and down or sideways, and a gesture begun before ends there. What
    /// stands over it scrolls: a menu open, the page went from under it.
    #[test]
    fn nothing_scrolls_under_what_stands_over_the_window() {
        let page = over(false);
        let table: Wheel = Rc::new(|_, _, _| {});
        assert!(matches!(page.route(&event(false, TouchPhase::Started), None, false), Route::Pass));
        page.over();
        assert!(matches!(page.route(&event(false, TouchPhase::Moved), None, false), Route::Stop));
        assert!(matches!(page.route(&stroke(0., -9., TouchPhase::Started), None, false), Route::Stop));
        assert!(matches!(page.route(&stroke(-9., 0., TouchPhase::Started), Some(table), false), Route::Stop));
        // On the card itself it goes on to what the card holds.
        assert!(matches!(page.route(&stroke(0., -9., TouchPhase::Started), None, true), Route::Pass));
        page.begin();
        assert!(!page.covered.get());
    }

    /// Whose a stroke is is told from its first points together, and none
    /// of them is lost: a flick down that began a hair across did nothing.
    #[test]
    fn a_stroke_is_told_from_its_first_points_together() {
        let page = over(false);
        let table: Wheel = Rc::new(|_, _, _| {});
        let on = || Some(table.clone());
        assert!(matches!(page.route(&stroke(-2., -1., TouchPhase::Started), on(), false), Route::Stop));
        assert!(matches!(page.route(&stroke(0., -40., TouchPhase::Moved), on(), false), Route::Pass));
        assert_eq!(page.owed(), point(px(-2.), px(-1.)));
        assert!(matches!(page.route(&stroke(0., -40., TouchPhase::Moved), on(), false), Route::Pass));
        assert_eq!(page.owed(), Point::default());
        // And one that leans down as it begins is the table's.
        assert!(matches!(page.route(&stroke(-1., -2., TouchPhase::Started), on(), false), Route::Stop));
        assert!(matches!(page.route(&stroke(-9., 0., TouchPhase::Moved), on(), false), Route::Give(..)));
        assert_eq!(page.owed(), point(px(-1.), px(-2.)));
        // A touch let go before it is told is given all the same.
        assert!(matches!(page.route(&stroke(-3., 0., TouchPhase::Started), on(), false), Route::Stop));
        assert!(matches!(page.route(&stroke(0., 0., TouchPhase::Ended), on(), false), Route::Give(..)));
        assert_eq!(page.owed(), point(px(-3.), px(0.)));
    }

    /// A stroke across a wide table is the table's to its last event, and
    /// one down it is the page's. The page took both and moved up and down
    /// alone, so what a table hid at its right could not be reached.
    #[test]
    fn a_stroke_across_a_wide_table_is_the_tables() {
        let page = over(false);
        let table: Wheel = Rc::new(|_, _, _| {});
        let on = || Some(table.clone());
        let of_table = |r: Route| matches!(r, Route::Give(w, false) if Rc::ptr_eq(&w, &table));
        assert!(of_table(page.route(&stroke(-9., 2., TouchPhase::Started), on(), false)));
        assert!(of_table(page.route(&stroke(-1., 8., TouchPhase::Moved), on(), false)));
        // Carried off it, it is the table's still.
        assert!(of_table(page.route(&stroke(-9., 0., TouchPhase::Moved), None, false)));
        assert!(matches!(page.route(&stroke(2., -9., TouchPhase::Started), on(), false), Route::Pass));
        assert!(matches!(page.route(&stroke(-9., 0., TouchPhase::Moved), on(), false), Route::Pass));
        // A touch that begins without moving is whose its first travel says.
        assert!(matches!(page.route(&stroke(0., 0., TouchPhase::Started), on(), false), Route::Pass));
        assert!(of_table(page.route(&stroke(-9., 1., TouchPhase::Moved), on(), false)));
        // A page that zooms is zoomed with ⌘ held, whatever is under it.
        let mut held = stroke(-9., 0., TouchPhase::Started);
        held.modifiers = Modifiers { platform: cfg!(target_os = "macos"), control: !cfg!(target_os = "macos"), ..Default::default() };
        assert!(matches!(over(true).route(&held, on(), false), Route::Pass));
    }

    /// Of a tree the rows in sight alone are made, and it stays as tall.
    #[test]
    fn a_tree_makes_the_rows_in_sight() {
        let mut seen = Seen { from: 260., to: 560., y: 0., gap: 0. };
        let (mut out, mut made) = (Vec::new(), Vec::new());
        for i in 0..5000 {
            seen.row(26., &mut out, || {
                made.push(i);
                div().into_any_element()
            });
        }
        seen.end(&mut out);
        // Those, and a box for what is above and for what is below.
        assert_eq!((made.first(), made.last(), out.len()), (Some(&10), Some(&21), 14));
    }

    /// What floats over the page takes no gesture for what is under it.
    #[test]
    fn a_gesture_begun_on_a_floating_bar_moves_nothing() {
        let page = over(false);
        page.fixed(Rc::new(Cell::new(Bounds::new(point(px(40.), px(40.)), size(px(20.), px(20.))))));
        assert!(matches!(page.route(&stroke(0., -9., TouchPhase::Started), None, false), Route::Stop));
        assert!(page.nowhere());
    }

    #[test]
    fn only_the_rows_in_sight_are_built() {
        // The top, somewhere down, the end, and a wheel turned past it.
        assert_eq!(sight_of(0., 260., 0., 26., 4920), 0..11);
        assert_eq!(sight_of(2600., 260., 0., 26., 4920), 99..111);
        let end = 4920. * 26. - 260.;
        assert_eq!(sight_of(end, 260., 0., 26., 4920), 4909..4920);
        assert_eq!(sight_of(end + 900., 260., 0., 26., 4920), 4909..4920);
        // Whatever the place, what shows is in it, and little else is.
        for at in (0..3000).map(|i| i as f32 * 1.7) {
            let seen = sight_of(at, 300., 6., 47., 200);
            let at = at.min(6. + 200. * 47. - 300.);
            assert!(seen.start as f32 * 47. + 6. <= at.max(6.) && (seen.end == 200 || seen.end as f32 * 47. + 6. >= at + 300.), "{at}: {seen:?}");
            assert!(seen.len() <= 10);
        }
        // A list shorter than its room, and none at all.
        assert_eq!(sight_of(0., 600., 0., 26., 3), 0..3);
        assert_eq!(sight_of(40., 600., 0., 26., 0), 0..0);
    }
}
