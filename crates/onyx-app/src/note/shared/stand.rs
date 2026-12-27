//! Where a window's notes are drawn: its viewer, which has the file showing
//! and what stands over the window for it (its menus, a picture, the export
//! sheet), and the wheel over all of that.

use super::*;

use file_view::{Viewer, ViewerEvent};
use gpui_component::ActiveTheme as _;

/// The room round the words of a file that is no note.
const FILE_SIDES: f32 = 24.;

struct Stand {
    window: AnyWindowHandle,
    viewer: Entity<Viewer>,
    scrollers: Rc<Scrollers>,
    /// The note showing, which says what the viewer tells.
    shown: RefCell<Option<WeakNote>>,
    /// A note was drawn in the draw at hand.
    drawn: std::cell::Cell<bool>,
    /// The gesture under way is the file's.
    owned: std::cell::Cell<bool>,
    last: std::cell::Cell<Option<std::time::Instant>>,
    _heard: Vec<Subscription>,
}

thread_local! {
    static STANDS: RefCell<Vec<(WindowId, Rc<Stand>)>> = const { RefCell::new(Vec::new()) };
}

fn here(window: &Window) -> Option<Rc<Stand>> {
    let id = window.window_handle().window_id();
    STANDS.with_borrow(|all| all.iter().find(|(w, _)| *w == id).map(|(_, s)| s.clone()))
}

/// The stand of a window, made as it first draws. Its scrollers are its view's
/// (`begin`), which a window made again hands over again: a note keeps them.
fn stand(of: &Rc<Scrollers>, window: &mut Window, cx: &mut App) -> Rc<Stand> {
    if let Some(stand) = here(window) {
        return stand;
    }
    let scrollers = of.clone();
    let viewer = cx.new(|cx| Viewer::new(scrollers.clone(), window, cx));
    let id = window.window_handle().window_id();
    let shown = move || STANDS.with_borrow(|all| all.iter().find(|(w, _)| *w == id).and_then(|(_, s)| s.shown.borrow().as_ref().and_then(WeakNote::upgrade)));
    let heard = vec![
        cx.observe(&viewer, move |_, cx| {
            if let Some(note) = shown() {
                note.say(Said::Drawn, cx);
            }
        }),
        cx.subscribe(&viewer, move |_, ev: &ViewerEvent, cx| {
            let Some(note) = shown() else { return };
            match ev {
                ViewerEvent::Bad(words) => note.say(Said::Bad(words.clone()), cx),
                ViewerEvent::Made { words, file } => note.say(Said::Done(words.clone(), Some(file.clone())), cx),
                ViewerEvent::Size { closer, .. } => note.set_larger(*closer, cx),
                // Asked at the foot of a text, which a note has none of.
                ViewerEvent::Writing { .. } | ViewerEvent::Navigation => {}
            }
        }),
    ];
    let stand = Rc::new(Stand { window: window.window_handle(), viewer, scrollers, shown: Default::default(), drawn: Default::default(), owned: Default::default(), last: Default::default(), _heard: heard });
    let open: Vec<WindowId> = cx.windows().iter().map(|w| w.window_id()).collect();
    STANDS.with_borrow_mut(|all| {
        all.retain(|(w, _)| open.contains(w));
        all.push((id, stand.clone()));
    });
    stand
}

/// The window a note was last drawn in.
pub(super) fn window_of(note: &Note) -> Option<AnyWindowHandle> {
    STANDS.with_borrow(|all| all.iter().find(|(_, s)| s.shown.borrow().as_ref().is_some_and(|n| n.bell.entity_id() == note.id())).map(|(_, s)| s.window))
}

/// The router of a window's files, for the pane that names its scrollers to it.
pub(super) fn scrollers(window: &Window) -> Rc<Scrollers> {
    here(window).map(|s| s.scrollers.clone()).unwrap_or_default()
}

/// At the start of a window's draw.
pub(crate) fn begin(of: &Rc<Scrollers>, window: &mut Window, cx: &mut App) {
    file_view::widgets::drawing(window, cx);
    let stand = stand(of, window, cx);
    stand.scrollers.begin();
    stand.drawn.set(false);
}

/// Whether a pane is the one its window shows, drawn already.
pub(super) fn shows(pane: &Entity<Pane>, window: &Window, cx: &App) -> bool {
    here(window).is_some_and(|s| s.viewer.read(cx).pane() == Some(pane))
}

/// A note leaves the window.
pub(super) fn away(note: &Note, window: &mut Window, cx: &mut App) {
    let (Some(stand), Some(pane)) = (here(window), note.pane()) else { return };
    if stand.viewer.read(cx).pane() == Some(&pane) {
        stand.viewer.update(cx, |v, cx| v.show(None, window, cx));
        stand.shown.replace(None);
    }
}

/// The note brought into the window, and all that waited for a draw of it.
fn bring(note: &Note, window: &mut Window, cx: &mut App) -> Option<Rc<Stand>> {
    let stand = here(window)?;
    stand.drawn.set(true);
    let pane = note.pane_in(window, cx);
    if stand.viewer.read(cx).pane() != Some(&pane) {
        stand.shown.replace(Some(note.downgrade()));
        stand.viewer.update(cx, |v, cx| v.show(Some(pane.clone()), window, cx));
        // A note comes up with no caret: the keyboard is the window's until a
        // press in the words asks for it.
        pane.update(cx, |p, _| p.focus_due = false);
    }
    // Once this draw is over: a pane has its editor by its first one.
    let later = std::mem::take(&mut note.kept.borrow_mut().later);
    if !later.is_empty() {
        window.defer(cx, move |window, cx| later.into_iter().for_each(|does| does(&pane, window, cx)));
    }
    Some(stand)
}

pub(super) fn page(note: &Note, page: Page, window: &mut Window, cx: &mut App) -> Stateful<Div> {
    let (w, h) = (f32::from(page.room.width), f32::from(page.room.height));
    let sides = f32::from(page.sides);
    host::set_page(file_view::Page {
        words: (w - 2. * sides).max(80.),
        sides,
        top: page.top.into(),
        foot: page.foot.into(),
        corners: Corners { top_left: page.head.top_left, top_right: page.head.top_right, bottom_left: page.round.bottom_left, bottom_right: page.round.bottom_right },
        ground: Some(page.ground),
        written: Some(crate::look::source_ground(cx.theme())),
        bar: page.bar.into(),
        ..Default::default()
    });
    note.kept.borrow_mut().over = Some(div().w_full().pb(page.gap).child(page.over).into_any_element());
    let words = bring(note, window, cx).map(|stand| {
        if let Some(pane) = note.pane() {
            pane.update(cx, |p, cx| p.set_covered(page.covered, cx));
        }
        stand.viewer.update(cx, |v, cx| v.draw(w, h, page.under, window, cx))
    });
    note.kept.borrow_mut().over = None;
    let held = note.downgrade();
    let (outside, carried, dropped) = (held.clone(), held.clone(), held.clone());
    div()
        .id(page.id)
        .relative()
        // Files dragged here from another app, and from the sidebar.
        .on_drag_move::<ExternalPaths>(move |ev, _, cx| hold(&outside, ev.bounds.contains(&ev.event.position).then_some(ev.event.position), cx))
        .on_drag_move::<AssetDrag>(move |ev, _, cx| hold(&carried, ev.bounds.contains(&ev.event.position).then_some(ev.event.position), cx))
        .on_drop(move |files: &ExternalPaths, window, cx| land(&dropped, files.paths(), window, cx))
        .on_drop(move |asset: &AssetDrag, window, cx| land(&held, std::slice::from_ref(&asset.0), window, cx))
        .children(words)
}

/// Files held over the page: a line stands where they would come in.
fn hold(note: &WeakNote, at: Option<Point<Pixels>>, cx: &mut App) {
    if let Some(pane) = note.upgrade().filter(|n| !n.locked(cx)).and_then(|n| n.pane()) {
        pane.update(cx, |p, cx| p.files_held(at, cx));
    }
}

fn land(note: &WeakNote, files: &[PathBuf], window: &mut Window, cx: &mut App) {
    let at = window.mouse_position();
    if let Some(pane) = note.upgrade().filter(|n| !n.locked(cx)).and_then(|n| n.pane()) {
        cx.stop_propagation();
        pane.update(cx, |p, cx| p.files_dropped(files, at, window, cx));
    }
}

/// A file that is no note, on a sheet with its corners `round`.
/// `foot` is the room kept under its last line where it scrolls under what floats
/// at the window's foot.
pub(super) fn file(note: &Note, room: Size<Pixels>, round: Pixels, foot: f32, under: bool, window: &mut Window, cx: &mut App) -> AnyElement {
    let theme = cx.theme();
    host::set_page(file_view::Page { sides: FILE_SIDES, top: FILE_SIDES, foot: FILE_SIDES + foot, corners: Corners::all(round), ground: Some(theme.background), written: Some(theme.background), bar: round.into(), ..Default::default() });
    let Some(stand) = bring(note, window, cx) else { return div().into_any_element() };
    stand.viewer.update(cx, |v, cx| v.draw(room.width.into(), room.height.into(), under, window, cx))
}

/// Whether the file showing has a row at its foot (its pages, its size), which
/// nothing of the window's may stand over.
pub(crate) fn footed(window: &Window, cx: &App) -> bool {
    here(window).is_some_and(|s| s.viewer.read(cx).has_foot(cx))
}

/// The find of a file that is no note: its own, over it.
pub(super) fn find(window: &mut Window, cx: &mut App) {
    if let Some(stand) = here(window) {
        stand.viewer.update(cx, |v, cx| v.find(false, window, cx));
    }
}

pub(super) fn zoom(step: Option<bool>, window: &Window, cx: &mut App) {
    if let Some(stand) = here(window) {
        stand.viewer.update(cx, |v, cx| v.zoom(step, cx));
    }
}

/// What stands over the window for the file showing, after all it is drawn in.
/// With none drawn, the one that showed is put away.
pub(crate) fn over(window: &mut Window, cx: &mut App) -> Vec<AnyElement> {
    let Some(stand) = here(window) else { return Vec::new() };
    if !stand.drawn.get() && stand.viewer.read(cx).pane().is_some() {
        stand.viewer.update(cx, |v, cx| v.show(None, window, cx));
        stand.shown.replace(None);
    }
    stand.viewer.update(cx, |v, cx| v.over(window, cx))
}

/// Whether something of a file's stands over the window: a menu, a picture,
/// the export sheet.
pub(crate) fn covers(window: &Window) -> bool {
    here(window).is_some_and(|s| s.scrollers.covers())
}

/// Escape, before anything of the window's hears it: what of a file's stands
/// over the window goes. Whether something did.
pub(crate) fn escape(window: &mut Window, cx: &mut App) -> bool {
    let Some(stand) = here(window).filter(|s| s.scrollers.covers()) else { return false };
    stand.viewer.update(cx, |v, cx| v.escape(window, cx));
    true
}

/// The commands of the file showing, heard on the window's root.
pub(crate) fn serve<E: InteractiveElement>(el: E, window: &Window) -> E {
    match here(window) {
        Some(stand) => Viewer::serve(&stand.viewer, el),
        None => el,
    }
}

/// A wheel's event this long after the one before begins another gesture.
const GAP: std::time::Duration = std::time::Duration::from_millis(150);

/// One wheel event of a window's, in the capture phase: whether it is the
/// file's, which has had it then. A gesture is whose it was begun over: `on`
/// a file or its source, or under what stands over the window for one.
pub(crate) fn wheel(e: &ScrollEvent, on: bool, on_card: bool, view: EntityId, window: &mut Window, cx: &mut App) -> bool {
    let Some(stand) = here(window) else { return false };
    let now = std::time::Instant::now();
    let fresh = stand.last.replace(Some(now)).is_none_or(|at| now.duration_since(at) > GAP);
    let begins = match e.touch_phase {
        TouchPhase::Started => true,
        TouchPhase::Moved => fresh,
        TouchPhase::Ended | TouchPhase::Cancelled => false,
    };
    let covered = stand.scrollers.covers();
    if begins || covered {
        stand.owned.set(on || covered);
    }
    if !stand.owned.get() {
        return false;
    }
    stand.scrollers.hear(e, on_card, view, window, cx);
    true
}

/// The router of a window whose scrollers are `of`, a note's among them: a
/// gesture begun `on` the note is the note's.
pub(crate) fn router(of: &Rc<crate::scroll::Scrollers>, on: impl Fn(&Point<Pixels>) -> bool + 'static, view: EntityId) -> impl IntoElement {
    let of = of.clone();
    canvas(
        |_, window, _| window.insert_hitbox(Bounds::new(Point::default(), window.viewport_size()), HitboxBehavior::Normal),
        move |_, all, window, _| {
            window.on_mouse_event(move |e: &ScrollEvent, phase, window, cx| {
                if phase == DispatchPhase::Capture {
                    let on_card = !all.should_handle_scroll(window);
                    if !wheel(e, !of.covers() && on(&e.position), on_card, view, window, cx) {
                        of.hear(e, on_card, view, window, cx);
                    }
                }
            });
        },
    )
    .absolute()
    .size_0()
}

/// The file showing made into another, on a sheet; and printed.
pub(crate) fn export(window: &mut Window, cx: &mut App) {
    if let Some(stand) = here(window) {
        stand.viewer.update(cx, |v, cx| v.export(window, cx));
    }
}

pub(crate) fn print(window: &mut Window, cx: &mut App) {
    if let Some(stand) = here(window) {
        stand.viewer.update(cx, |v, cx| v.print(window, cx));
    }
}

/// A script's step the viewer has.
pub(crate) fn step(what: &str, with: &str, window: &mut Window, cx: &mut App) -> bool {
    here(window).is_some_and(|s| s.viewer.update(cx, |v, cx| v.step(what, with, window, cx)))
}
