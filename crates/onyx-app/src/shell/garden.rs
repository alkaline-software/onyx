//! The drawing over the vault's page: three onyx stones, the icon's own
//! pebble, in raked sand before a wall. Lines, after emaki's handscroll,
//! with one bright mark, the sun, in amber; the stones have a flat tint, a
//! second where they turn from the sun, and a pencil's strokes over it.
//! Nothing on them is bright: a light along their edge read as wet.
//!
//! It runs off both sides of its page, whatever the page's width: a page as
//! about as wide as the drawing or wider has the hills, the wall and the sand going on
//! past the stones to either edge, and a narrower one has the drawing at a
//! width a little over its own.
//!
//! `scripts/garden.R` writes it, a layer a color, in two widths. Every
//! layer is a picture made once; as the pointer crosses, the sun rises and
//! sinks, the pine's crown sways and the rings in the sand breathe, all on
//! a spring (`widgets::Fig`) and all by moving or stretching a picture, so
//! none is made again a frame at a time.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::*;

use crate::widgets::Fig;

/// The drawing's height, at either width's own size.
const H: f32 = 150.;
/// The sand, under the wall.
const SAND: f32 = 69.;

/// One of the two drawings and where its moving parts are in it, as
/// `scripts/garden.R` prints them.
struct Plate {
    w: f32,
    sun: f32,
    crown: f32,
    /// Each stone's rings: their middle, and half their picture's width.
    rings: [(f32, f32, f32); 2],
    /// The stones' picture, its left edge and its width.
    stones: (f32, f32),
    crown_art: [&'static str; 2],
    back: &'static str,
    /// The layer behind, where the page is wider than the drawing: its left
    /// edge in the drawing and its width.
    broad: Option<(&'static str, f32, f32)>,
    ring_art: [[&'static str; 3]; 2],
    stone_art: [&'static str; 4],
}

macro_rules! art {
    ($name:literal, $layer:literal) => {
        concat!("icons/home/garden-", $name, "-", $layer, ".svg")
    };
}

macro_rules! plate {
    ($name:literal, $w:expr, $sun:expr, $crown:expr, $rings:expr, $stones:expr, $broad:expr) => {
        Plate {
            w: $w,
            sun: $sun,
            crown: $crown,
            rings: $rings,
            stones: $stones,
            crown_art: [art!($name, "crown-fill"), art!($name, "crown")],
            back: art!($name, "back"),
            broad: $broad,
            ring_art: [[art!($name, "ring-left-0"), art!($name, "ring-left-1"), art!($name, "ring-left-2")], [art!($name, "ring-big-0"), art!($name, "ring-big-1"), art!($name, "ring-big-2")]],
            stone_art: [art!($name, "stone-shade"), art!($name, "stone"), art!($name, "stone-pencil"), art!($name, "stone-edge")],
        }
    };
}

static WIDE: Plate = plate!("wide", 640., 292., 498., [(150., 117., 96.), (396., 114., 147.)], (106., 410.), Some((art!("wide", "broad"), -480., 1600.)));
static NARROW: Plate = plate!("narrow", 420., 190., 286., [(96., 115., 80.), (280., 113., 119.)], (58., 326.), None);

/// The drawing made for a page with `w` for it. A `low` page (the menu bar
/// note's, whose card is) has the wide one at any width, which stands less tall.
fn plate(w: f32, low: bool) -> &'static Plate {
    if w < 480. && !low { &NARROW } else { &WIDE }
}

/// How wide the drawing is on a page: a little over the page's width, so its
/// ends are off both its sides, and never larger than it is drawn.
pub(crate) fn across(page: f32) -> f32 {
    (page + 18.).min(WIDE.w)
}

/// How tall the drawing stands at a width.
pub(crate) fn tall(w: f32, low: bool) -> f32 {
    (H * w / plate(w, low).w).round()
}

/// The drawing across a page `page` wide, on `ground`, its own spring in `fig`
/// and `view` drawn again as the pointer moves it.
pub(crate) fn garden(fig: &Rc<RefCell<Fig>>, page: f32, low: bool, ground: Hsla, theme: &gpui_component::Theme, view: EntityId) -> impl IntoElement {
    let w = across(page);
    let p = plate(w, low);
    // On a narrow page all of what is over goes at the left, which leaves the
    // pine whole at the right.
    let broad = p.broad.is_some() && page + 18. > WIDE.w;
    let from = if broad { ((page - w) / 2.).round() } else { (page - w) * 0.7 };
    drawing(fig, p, page, (from, w), broad, ground, theme, view)
}

/// The drawing so tall across a page, its stones ending at `end`: its hills, its
/// wall and its sand go on to both the page's sides, or fade out where they do.
pub(crate) fn band(fig: &Rc<RefCell<Fig>>, page: f32, end: f32, tall: f32, ground: Hsla, theme: &gpui_component::Theme, view: EntityId) -> impl IntoElement {
    let w = WIDE.w * tall / H;
    drawing(fig, &WIDE, page, (end - w, w), true, ground, theme, view)
}

/// A plate so wide from so far on a page.
#[allow(clippy::too_many_arguments)]
fn drawing(fig: &Rc<RefCell<Fig>>, p: &'static Plate, page: f32, (from, w): (f32, f32), broad: bool, ground: Hsla, theme: &gpui_component::Theme, view: EntityId) -> Stateful<Div> {
    let broad = p.broad.filter(|_| broad);
    let k = w / p.w;
    let (wind, lift, moving) = {
        let mut fig = fig.borrow_mut();
        let moving = fig.step();
        let (wind, lift, _) = fig.at();
        (wind, lift, moving)
    };
    let dark = theme.mode.is_dark();
    let c = |light: u32, night: u32| -> Hsla { rgb(if dark { night } else { light }).into() };
    let ink = theme.foreground;
    // Each is laid at the drawing's own size and brought to the page's as it
    // is painted: gpui makes a picture for every size one is laid at and keeps
    // it, 6 MB of them a width, and a window pulled narrower passes many.
    let layer_at = |path: &'static str, x: f32, y: f32, w: f32, h: f32, color: Hsla, out: f32, down: f32| {
        let (x, y) = ((x + w / 2.) * k - w / 2., (y + h / 2.) * k - h / 2.);
        let to = Transformation::scale(size(k * out, k * out)).with_translation(point(px(0.), px(down)));
        svg().path(path).absolute().left(px(x)).top(px(y)).w(px(w)).h(px(h)).text_color(color).with_transformation(to)
    };
    let layer = |path: &'static str, x: f32, y: f32, w: f32, h: f32, color: Hsla| layer_at(path, x, y, w, h, color, 1., 0.);
    let crown = |path: &'static str, color: Hsla| layer(path, p.crown + 3. * wind, 0., 112., 40., color);
    // A set of rings out or in a little about its stone, each its own way.
    // Stretched from the picture's middle, which is not the stone's, so it
    // is moved back by as much.
    let ring = |path: &'static str, (x, y, half): (f32, f32, f32), set: usize| {
        let out = 1. + 0.028 * ((set as f32 * 2.2 + 2.4 * wind).sin() - (set as f32 * 2.2).sin());
        let back = (y - 110.) * (1. - out) * k;
        layer_at(path, x - half, 64. - SAND, 2. * half, 92., ink, out, back)
    };
    let rings = p.rings.iter().zip(&p.ring_art).flat_map(|(at, art)| art.iter().enumerate().map(move |(set, path)| (*path, *at, set))).map(|(path, at, set)| ring(path, at, set));
    let stone = |path: &'static str, color: Hsla| layer(path, p.stones.0, 64., p.stones.1, 80., color);
    let sun = 12. * k;
    let (laid, moved, left) = (fig.clone(), fig.clone(), fig.clone());
    let drawn = div()
        .absolute()
        .top_0()
        .left(px(from))
        .w(px(w))
        .h_full()
        .child(div().absolute().left(px((p.sun - 4. * wind) * k - sun)).top(px((30. - 6. * lift) * k - sun)).size(px(2. * sun)).rounded_full().border(px(1.5)).border_color(c(0xD99A1F, 0xFFB83E)))
        .child(match broad {
            Some((path, x, across)) => layer(path, x, 0., across, H, ink),
            None => layer(p.back, 0., 0., p.w, H, ink),
        })
        .child(crown(p.crown_art[0], ground))
        .child(crown(p.crown_art[1], ink))
        .child(div().absolute().left_0().top(px(SAND * k)).w_full().h(px((H - SAND) * k)).overflow_hidden().children(rings))
        .child(stone(p.stone_art[0], c(0xD6D5D8, 0x333238)))
        .child(stone(p.stone_art[1], c(0xEBEAEB, 0x47464D)))
        .child(stone(p.stone_art[2], c(0x1F1E1D, 0x000000)))
        .child(stone(p.stone_art[3], ink));
    // Past the ends of the hills and the wall the page has none of them: they
    // fade out before it.
    let left_end = broad.map(|(_, x, _)| from + x * k).filter(|end| *end > 0.);
    let right_end = broad.map(|(_, x, across)| page - from - (x + across) * k).filter(|end| *end > 0.);
    let end = move |left: bool, at: f32| {
        let (from, to) = if left { (ground, ground.opacity(0.)) } else { (ground.opacity(0.), ground) };
        let fade = div().absolute().top_0().h_full().w(px(at + 160.)).child(div().absolute().top_0().h_full().w(px(161.)).map(|d| if left { d.right_0() } else { d.left_0() }).bg(linear_gradient(90., linear_color_stop(from, 0.), linear_color_stop(to, 1.))));
        if left { fade.left_0() } else { fade.right_0() }
    };
    div()
        .id("garden")
        .relative()
        .w(px(page))
        .h(px((H * k).round()))
        .flex_shrink_0()
        .overflow_hidden()
        .on_mouse_move(move |e: &MouseMoveEvent, _, cx| {
            moved.borrow_mut().ask(Some(e.position));
            cx.notify(view);
        })
        .on_hover(move |over: &bool, _, cx| {
            if !*over {
                left.borrow_mut().ask(None);
                cx.notify(view);
            }
        })
        // Where it is, for the pointer's place on it; and the next frame,
        // while the spring has not settled.
        .child(
            canvas(move |bounds, _, _| laid.borrow_mut().bounds = bounds, move |_, _, window, _| {
                if moving {
                    window.request_animation_frame();
                }
            })
            .absolute()
            .inset_0(),
        )
        .child(drawn)
        .children(left_end.map(|at| end(true, at)))
        .children(right_end.map(|at| end(false, at)))
}

/// Its right side by itself, the big stone and the small one in their rings,
/// for a sidebar with nothing in it (`places::nothing_in`), at `at` of its
/// size. The rings breathe as the page's do, by the spring in `fig`, which
/// follows the pointer over the whole of the sidebar's empty ground.
pub(crate) fn corner(fig: &Rc<RefCell<Fig>>, at: f32, theme: &gpui_component::Theme) -> Div {
    let (wind, lift, _) = fig.borrow().at();
    let dark = theme.mode.is_dark();
    let c = |light: u32, night: u32| -> Hsla { rgb(if dark { night } else { light }).into() };
    let layer = |path: &'static str, color: Hsla| svg().path(path).absolute().inset_0().size_full().text_color(color);
    let ring = |(set, path): (usize, &'static str)| {
        let from = set as f32 * 2.2;
        let out = 1. + 0.03 * ((from + 2.4 * wind + 1.4 * lift).sin() - from.sin());
        layer(path, theme.foreground).with_transformation(Transformation::scale(size(out, out)))
    };
    div()
        .relative()
        .w(px(290. * at))
        .h(px(130. * at))
        .flex_shrink_0()
        .children(["icons/home/corner-ring-0.svg", "icons/home/corner-ring-1.svg", "icons/home/corner-ring-2.svg"].into_iter().enumerate().map(ring))
        .child(layer("icons/home/corner-stone-shade.svg", c(0xD6D5D8, 0x333238)))
        .child(layer("icons/home/corner-stone.svg", c(0xEBEAEB, 0x47464D)))
        .child(layer("icons/home/corner-stone-pencil.svg", c(0x1F1E1D, 0x000000)))
        .child(layer("icons/home/corner-stone-edge.svg", theme.foreground))
}
