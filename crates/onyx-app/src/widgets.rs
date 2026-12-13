//! The window's shared drawing: one way to draw each thing, used by every
//! view and never drawn again by hand. A button is `choice_pill`; on or
//! off is `Motion::switch`; a choice among a few is `Motion::segmented`; a
//! key is drawn on caps by `key_text`; a hover's label is `tip`; a page's
//! content comes in by `page_in`; something over the window comes in by
//! `fade_in`; something small that is there or is not plays its change by
//! `Motion::presence`; a rounded box whose content reaches its corners
//! keeps them round by `round_corners`.
//!
//! The timings are the studio's (the standards' `docs/design.md`,
//! Motion, Timing), and every motion eases with `ease_out_quint`.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_component::{h_flex, ActiveTheme as _, Icon, Sizable as _};

/// A menu or a list coming in, and going out.
pub const MENU_IN: Duration = Duration::from_millis(140);
pub const MENU_OUT: Duration = Duration::from_millis(110);
/// A fold, a row that comes or goes, a switch, something small that is
/// there or is not.
pub const FOLD_ANIM: Duration = Duration::from_millis(200);
/// A choice's plate sliding, a sidebar, a tab.
pub const SLIDE: Duration = Duration::from_millis(220);
/// A page's content fading and rising in.
pub const PAGE_IN: Duration = Duration::from_millis(240);

/// What a button is, which is how its pill is drawn.
#[derive(Clone, Copy, PartialEq)]
pub enum Press {
    /// One of several, or the way out: an outline. The default.
    Quiet,
    /// The one thing a page waits on: filled with the accent.
    Primary,
    /// What cannot be taken back: the danger's ink and outline.
    Danger,
    /// One that is another app's, in that app's color: its ink, its outline
    /// and a wash of it.
    Of(Gem),
}

/// The color of something that is another app's: the ink of its words, the
/// wash they stand on, its outline, and the wash under the pointer.
#[derive(Clone, Copy, PartialEq)]
pub struct Gem {
    pub ink: Hsla,
    pub wash: Hsla,
    pub edge: Hsla,
    pub lit: Hsla,
}

/// The window's button: a pill with an icon before its word. Every
/// button is one; the toolkit's `Button` is only for a button that is an
/// icon alone. `off` is one that cannot be pressed now: paler, and the
/// caller gives it no click (`.when(!off, ..)`).
pub fn choice_pill(id: impl Into<ElementId>, icon: &'static str, label: impl Into<SharedString>, kind: Press, off: bool, theme: &gpui_component::Theme) -> Stateful<Div> {
    let ink = match kind {
        Press::Danger => theme.danger,
        Press::Primary => theme.primary_foreground,
        Press::Quiet => theme.foreground,
        Press::Of(gem) => gem.ink,
    };
    let (ground, edge, hover) = match kind {
        Press::Danger => (None, theme.danger.opacity(0.35), theme.danger.opacity(0.1)),
        Press::Primary => (Some(theme.primary), theme.primary, theme.primary.opacity(0.85)),
        // An edge of the ink, not the border's color: on a card the
        // border is the card's own shade and the pill had no outline.
        Press::Quiet => (None, theme.foreground.opacity(0.16), theme.foreground.opacity(0.06)),
        Press::Of(gem) => (Some(gem.wash), gem.edge, gem.lit),
    };
    h_flex()
        .id(id)
        .h(px(hand(28.)))
        .px(px(hand(12.)))
        .gap(px(hand(6.)))
        .flex_shrink_0()
        .items_center()
        .rounded_full()
        .text_size(px(hand(12.5)))
        .text_color(ink)
        .border_1()
        .border_color(edge)
        .when_some(ground, |d, bg| d.bg(bg))
        .children(press_light(999.).filter(|_| !off))
        .child(Icon::default().path(icon).with_size(px(hand(14.))).text_color(ink))
        .child(label.into())
        .map(|d| if off { d.opacity(0.4) } else { d.cursor_pointer().hover(move |s| s.bg(hover)) })
}

/// A button of an icon alone, `d` as its caller made it with no icon in
/// it. On an iPhone and an iPad it stands on the system's glass, as the
/// system's own single buttons do: round, its plate named `key` (one
/// button, one key), its icon in `ink` the system's to draw over it, and
/// while it is on (`on`) a wash of that color under the icon. Its glass
/// is dark or light as the ground it stands on (`dark`): the sidebar's
/// frame is dark in either appearance, and its icons, light, were lost
/// on light glass. Elsewhere the icon is gpui's, in the ink the caller's
/// hover gives it.
pub fn glass_button(d: Stateful<Div>, key: &'static str, icon: &'static str, size: f32, ink: Hsla, on: Option<Hsla>, dark: bool) -> Stateful<Div> {
    if crate::glass::on() {
        d.relative().rounded_full().children(crate::glass::plate_as(key, 999., Some(dark))).children(on.and_then(|c| crate::glass::wash(c, 999.))).child(crate::glass::icon(icon, size, ink))
    } else {
        d.child(Icon::default().path(icon).with_size(px(size)))
    }
}

/// `choice_pill` in the size a strip or a foot line takes.
pub fn small_pill(id: impl Into<ElementId>, icon: &'static str, label: impl Into<SharedString>, kind: Press, off: bool, theme: &gpui_component::Theme) -> Stateful<Div> {
    // In a compact window it is a finger's: 36 high, its words 15.
    if in_hand() {
        return choice_pill(id, icon, label, kind, off, theme).h(px(36.)).px(px(14.)).gap(px(6.)).text_size(px(15.));
    }
    choice_pill(id, icon, label, kind, off, theme).h(px(24.)).px(px(10.)).gap(px(5.)).text_size(px(12.))
}

/// A page's own button, after emaki's Open a Project: its icon on a disc
/// of the accent, its name, and its keys where there is a keyboard to
/// press them on. `h` is how tall it stands; not `ready`, it is pale and
/// answers nothing.
pub fn disc_pill(id: &'static str, icon: &'static str, label: &str, keys: Option<&str>, h: f32, ready: bool, theme: &gpui_component::Theme) -> Stateful<Div> {
    let wash = theme.foreground.opacity(0.06);
    let disc = (h * 2. / 3.).round();
    let inset = (h - disc) / 2. - 1.;
    h_flex()
        .id(id)
        .flex_shrink_0()
        .h(px(h))
        .pl(px(inset))
        .pr(px(h / 3. + 1.))
        .gap(px(h / 4.))
        .items_center()
        .rounded_full()
        .border_1()
        .border_color(theme.foreground.opacity(0.16))
        .when(!ready, |d| d.opacity(0.4))
        .when(ready, |d| d.cursor_pointer().hover(move |s| s.bg(wash)).children(press_light(h / 2.)))
        .child(div().size(px(disc)).flex_shrink_0().rounded_full().bg(theme.primary).flex().items_center().justify_center().child(Icon::default().path(icon).with_size(px((disc * 0.6).round())).text_color(theme.primary_foreground)))
        .child(div().text_size(px(if in_hand() { 15. } else { hand(13.) })).font_weight(FontWeight::MEDIUM).text_color(theme.foreground).child(label.to_string()))
        .children(keys.map(|k| kbd_hint(k, theme)))
}

/// The app's name, as a sidebar's wordmark or About's title has it: in
/// its own face, the regular drawn twice half a pixel apart for a weight
/// between regular and bold, which Optima does not have.
pub fn wordmark(name: &'static str, size: f32, color: Hsla, cx: &App) -> Div {
    let family = crate::fonts::wordmark_family(cx);
    let word = |dx: f32| div().absolute().left(px(dx)).top_0().child(name);
    div()
        .relative()
        .font_family(family)
        .text_size(px(size))
        .line_height(px(size * 1.25))
        .text_color(color)
        // The first copy takes the room; the second stands over it.
        .child(div().child(name))
        .child(word(0.5))
}

/// Asks for the next frame while it is drawn, and takes no room: what a
/// motion drawn off our own clock puts in what it moves while it runs,
/// where `with_animation` would have asked for the frames. It has no id,
/// so whether it is there changes the id of nothing near it.
pub fn next_frame() -> AnyElement {
    canvas(|_, window, _| window.request_animation_frame(), |_, _, _, _| ()).absolute().size_0().into_any_element()
}

/// The dot on the gear while a newer version waits, at its top right, so
/// it is seen with the settings shut: `moving` from `Motion::presence`.
pub fn waiting_dot(on: bool, moving: Option<(bool, u32)>, color: Hsla) -> Option<AnyElement> {
    (on || moving.is_some()).then(|| {
        let dot = div().absolute().top(px(3.)).right(px(3.)).size(px(7.)).rounded_full().bg(color);
        match moving {
            Some((coming, n)) => dot.with_animation(ElementId::NamedInteger("gear-dot".into(), n as u64), Animation::new(FOLD_ANIM).with_easing(ease_out_quint()), move |d, t| d.opacity(if coming { t } else { 1. - t })).into_any_element(),
            None => dot.into_any_element(),
        }
    })
}

/// The icon a key's sign is drawn with: none for a character that is not
/// one. Off a Mac ⌘ and ⌥ are the words Ctrl and Alt on their caps.
fn key_sign(c: char) -> Option<&'static str> {
    Some(match c {
        '⌘' if cfg!(any(target_os = "macos", target_os = "ios")) => "icons/key-command.svg",
        '⌥' if cfg!(any(target_os = "macos", target_os = "ios")) => "icons/key-option.svg",
        '⇧' => "icons/key-shift.svg",
        '⌃' => "icons/chevron-up.svg",
        '↩' => "icons/key-return.svg",
        '⇥' => "icons/key-tab.svg",
        '↑' => "icons/arrow-up.svg",
        '↓' => "icons/arrow-down.svg",
        _ => return None,
    })
}

/// The signs a key is written with.
const KEY_SIGNS: [char; 8] = ['⌘', '⌥', '⇧', '⌃', '↩', '⇥', '↑', '↓'];

/// A word a sign can stand before as one key: "⇧Tab".
const KEY_WORDS: [&str; 5] = ["Tab", "Esc", "Enter", "Space", "Return"];

/// A piece of a line that names keys: words, or one shortcut's keys.
enum KeyPiece {
    Words(String),
    Keys(Vec<String>),
}

/// A line cut into its words and its shortcuts. A shortcut is a run of
/// signs with the one key after them (a letter, a digit, a mark, or one
/// of `KEY_WORDS`). Brackets that hold only shortcuts are dropped: the
/// caps set them apart already.
fn key_pieces(text: &str) -> Vec<KeyPiece> {
    let chars: Vec<char> = text.chars().collect();
    let mut out: Vec<KeyPiece> = Vec::new();
    let mut words = String::new();
    let mut i = 0;
    while i < chars.len() {
        if !KEY_SIGNS.contains(&chars[i]) {
            words.push(chars[i]);
            i += 1;
            continue;
        }
        let mut keys: Vec<String> = Vec::new();
        while i < chars.len() && KEY_SIGNS.contains(&chars[i]) {
            keys.push(chars[i].to_string());
            i += 1;
        }
        let rest: String = chars[i..].iter().collect();
        if let Some(w) = KEY_WORDS.iter().find(|w| rest.starts_with(**w)) {
            keys.push(w.to_string());
            i += w.chars().count();
        } else if let Some(c) = chars.get(i).filter(|c| !c.is_whitespace() && !matches!(c, ')' | '(')) {
            let alone = chars.get(i + 1).is_none_or(|n| !n.is_alphanumeric());
            if alone && (c.is_alphanumeric() || matches!(c, ',' | '.' | '/' | '[' | ']' | '-' | '=')) {
                keys.push(c.to_uppercase().to_string());
                i += 1;
            }
        }
        if !words.is_empty() {
            out.push(KeyPiece::Words(std::mem::take(&mut words)));
        }
        out.push(KeyPiece::Keys(keys));
    }
    if !words.is_empty() {
        out.push(KeyPiece::Words(words));
    }
    // "(⌘K)": the brackets go.
    let mut at = 0;
    while at + 2 < out.len() + 1 {
        let opens = matches!(&out[at], KeyPiece::Words(w) if w.ends_with('('));
        if opens && matches!(out.get(at + 1), Some(KeyPiece::Keys(_))) && matches!(out.get(at + 2), Some(KeyPiece::Words(w)) if w.starts_with(')')) {
            if let KeyPiece::Words(w) = &mut out[at] {
                w.pop();
            }
            if let KeyPiece::Words(w) = &mut out[at + 2] {
                w.remove(0);
            }
        }
        at += 1;
    }
    out.retain(|p| !matches!(p, KeyPiece::Words(w) if w.trim().is_empty() && w.is_empty()));
    out
}

const KEY_CAP: f32 = 17.;

/// One key on its cap: a small plate, every one the same height and no
/// narrower than that, the key in its middle. A sign is an icon and a
/// letter a letter, both of one size; on equal plates they read as one
/// size, which side by side on a line of words they never did.
fn key_cap(key: &str) -> Div {
    let sign = key.chars().next().filter(|_| key.chars().count() == 1).and_then(key_sign);
    let word = match key {
        "⌘" => "Ctrl",
        "⌥" => "Alt",
        other => other,
    };
    div()
        .flex_shrink_0()
        .h(px(KEY_CAP))
        .min_w(px(KEY_CAP))
        .px(px(3.5))
        .rounded(px(4.5))
        .bg(hsla(0., 0., 0.5, 0.17))
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(10.5))
        .line_height(px(KEY_CAP))
        .font_weight(FontWeight::MEDIUM)
        .map(|d| match sign {
            Some(path) => d.child(Icon::default().path(path).with_size(px(10.5))),
            None => d.child(word.to_string()),
        })
}

/// Words that name keys, written as the Mac has them ("Search (⌘K)"),
/// with each shortcut drawn as its keys on caps. Every place the window
/// shows a key goes through this (or `kbd_hint`, or `tip`); a string with
/// a sign in it is never handed to the window as it is.
pub fn key_text(text: &str) -> Div {
    let mut row = h_flex().flex_shrink_0().items_center();
    for piece in key_pieces(text) {
        row = match piece {
            KeyPiece::Words(w) => row.child(div().flex_shrink_0().child(w.replace(' ', "\u{a0}"))),
            KeyPiece::Keys(keys) => row.child(h_flex().flex_shrink_0().gap(px(2.)).mx(px(1.)).children(keys.iter().map(|k| key_cap(k)))),
        };
    }
    row
}

/// A shortcut beside what it does, in the quiet ink.
pub fn kbd_hint(text: &str, theme: &gpui_component::Theme) -> Div {
    key_text(text).text_color(theme.muted_foreground)
}

/// One key on its cap by its name: `key_text` reads a name as a key only
/// after a sign.
#[cfg_attr(target_os = "ios", allow(dead_code))]
pub fn kbd_key(key: &str, theme: &gpui_component::Theme) -> Div {
    div().flex_shrink_0().text_color(theme.muted_foreground).child(key_cap(key))
}

thread_local! {
    /// Whether the main window is drawn for a finger, and whether it is
    /// compact (`Shell::compact`), said as each of its frames is built.
    static HAND: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static COMPACT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// The main window says whether it is compact. On an iPhone and an iPad
/// it is drawn for a finger whatever its width: an iPad's window as wide
/// as a Mac's is pressed with the same finger, and at a Mac's sizes its
/// words were small and its rows a pointer's.
pub fn set_in_hand(compact: bool) {
    HAND.with(|h| h.set(compact || cfg!(target_os = "ios")));
    COMPACT.with(|c| c.set(compact));
}

/// Whether what is drawn now is drawn for a finger (`set_in_hand`): its
/// measures, rows and words a hand's (`hand`). The menu bar note's and
/// the settings' own windows never are.
pub fn in_hand() -> bool {
    HAND.with(std::cell::Cell::get)
}

/// The menu bar note's measures against the main window's: what takes a
/// row's 13 points to 12. Its card is small, and what is in it was as
/// large as in the whole window.
pub const LESS: f32 = 12. / 13.;

thread_local! {
    static SMALL: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// While this is held, `hand` and `hand_exact` give the menu bar note's
/// measures: for as long as its frame is built, and wherever its row of
/// tabs is figured (`Tabs::small`).
pub struct Small(bool);

pub fn small() -> Small {
    Small(SMALL.with(|s| s.replace(true)))
}

/// Whether the menu bar note's frame is the one being built.
pub fn in_small() -> bool {
    SMALL.with(std::cell::Cell::get)
}

impl Drop for Small {
    fn drop(&mut self) {
        SMALL.with(|s| s.set(self.0));
    }
}

/// Whether the main window is compact (`docs/window.md`, A compact
/// window): its layout, not its sizes, which `in_hand` says.
pub fn compact() -> bool {
    COMPACT.with(std::cell::Cell::get)
}

/// Whether what a note embeds (a picture, a file's frame, a card) and its
/// tables stand the page's whole width, whatever width the note asks:
/// on an iPhone, and an iPad's compact window, where a width is not a
/// finger's to set and a narrower one only wastes the little room.
pub fn full_width() -> bool {
    cfg!(target_os = "ios") && compact()
}

/// A measure made for a pointer as a hand wants it: the same on a Mac,
/// a little smaller in its menu bar note (`small`), and in a compact window larger by what takes a row's 13 points to 16,
/// to the half point. The sidebar's and the menus' sizes, heights, icons
/// and gaps all go through it, so they keep their proportions.
pub fn hand(x: f32) -> f32 {
    if in_hand() || SMALL.with(std::cell::Cell::get) { (hand_exact(x) * 2.).round() / 2. } else { x }
}

thread_local! {
    /// How far a compact window's page runs past the room, over the
    /// status bar and under the home indicator (`Shell::render`).
    static REACH: std::cell::Cell<(Pixels, Pixels)> = const { std::cell::Cell::new((px(0.), px(0.))) };
}

/// The main window says how far its page runs past the room.
pub fn set_reach(top: Pixels, foot: Pixels) {
    REACH.with(|r| r.set((top, foot)));
}

thread_local! {
    /// What the system keeps of the main window at each edge: the status
    /// bar, the home indicator, the keyboard while it is out.
    static KEPT: std::cell::Cell<gpui::Edges<Pixels>> = const { std::cell::Cell::new(gpui::Edges { top: px(0.), right: px(0.), bottom: px(0.), left: px(0.) }) };
}

/// The main window says what the system keeps of it, as each frame is built.
pub fn set_kept(kept: gpui::Edges<Pixels>) {
    KEPT.with(|k| k.set(kept));
}

/// The room a thing that floats over the window keeps from each of its
/// edges: `gap`, past what the system keeps there. gpui holds a menu
/// inside the window, and on an iPhone the keyboard is part of the
/// window: held to the window alone, a menu opened low stood half under
/// the keys.
pub fn float_margin(gap: f32) -> gpui::Edges<Pixels> {
    let k = KEPT.with(std::cell::Cell::get);
    gpui::Edges { top: k.top + px(gap), right: k.right + px(gap), bottom: k.bottom + px(gap), left: k.left + px(gap) }
}

/// How far a compact window's page runs past the room, at its top and
/// at its foot: nothing in a window whose page stays in the frame.
pub fn reach() -> (Pixels, Pixels) {
    REACH.with(std::cell::Cell::get)
}

/// A ground carried past the room where the page runs past it: for
/// something that covers the room (a sheet's scrim, a page over the
/// window) and stands `absolute` over it, as two children of it, over
/// the status bar and under the home indicator. Without them the page
/// shows bare above and below what covers it.
pub fn reaches(ground: impl Into<Hsla>) -> [Div; 2] {
    let (top, foot) = reach();
    let ground = ground.into();
    [div().absolute().left_0().right_0().top(-top).h(top).bg(ground), div().absolute().left_0().right_0().bottom(-foot).h(foot).bg(ground)]
}

thread_local! {
    /// Whether a finger rests on the main window (`Shell::finger_down`).
    static RESTS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Whether a finger is down on the main window, from the moment it lands.
    static DOWN: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Where each thing a finger presses stood in the frame drawn last.
    static PRESSED: std::cell::RefCell<Vec<Bounds<Pixels>>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Whether a finger is down on the main window, from the moment it
/// landed: what answers at once, as the system's glass does, goes by this.
pub fn finger_down() -> bool {
    DOWN.with(std::cell::Cell::get)
}

/// The main window says whether a finger rests on it and whether one is
/// down at all, as each frame is built.
pub fn set_finger_rests(on: bool, down: bool) {
    RESTS.with(|r| r.set(on));
    DOWN.with(|d| d.set(down));
    PRESSED.with(|p| p.borrow_mut().clear());
}

/// Whether a thing a finger presses stood at `at` in the frame drawn
/// last: a touch that began there and rolled a little before it lifted
/// was a press, as a button of the system's takes it (`Shell::finger_pan`).
pub fn pressed_at(at: &gpui::Point<Pixels>) -> bool {
    PRESSED.with(|p| p.borrow().iter().any(|b| b.contains(at)))
}

/// The light under a finger: laid first in anything a finger presses (a
/// row, a button, a pill, a menu's choice), it fills it with a wash of the
/// ink, round at `radius`, while a finger rests there. gpui draws no
/// hover's style after a touch, and a press's only between the button's
/// going down and coming up, which a tap sends together: without this
/// nothing under a finger says it was felt until the finger has left. It
/// asks the window's own reading of what is under the finger, so nothing
/// lights under a sheet or a menu. Nothing off an iPhone and an iPad,
/// where a pointer has its hover.
pub fn press_light(radius: f32) -> Option<AnyElement> {
    if !cfg!(target_os = "ios") {
        return None;
    }
    Some(
        canvas(
            |bounds, window, _| {
                PRESSED.with(|p| p.borrow_mut().push(bounds));
                window.insert_hitbox(bounds, HitboxBehavior::Normal)
            },
            move |bounds, hitbox, window, cx| {
                if RESTS.with(std::cell::Cell::get) && hitbox.is_hovered(window) {
                    window.paint_quad(fill(bounds, cx.theme().foreground.opacity(0.1)).corner_radii(px(radius)));
                }
            },
        )
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .into_any_element(),
    )
}

/// `hand`, not rounded: for measures that are summed to place something
/// (the tabs' widths and where the plate stands under them), where a
/// rounded part and a rounded sum would part by a fraction.
pub fn hand_exact(x: f32) -> f32 {
    if in_hand() {
        x * 16. / 13.
    } else if SMALL.with(std::cell::Cell::get) {
        x * LESS
    } else {
        x
    }
}

/// A hover's label, with the keys it names on caps: what every
/// `managed_tooltip` in the window builds. The toolkit's managed tooltip
/// comes in, and slides to the next element on a row; gpui's plain
/// `.tooltip` jumps in and out, and a row with both read as two kinds.
pub fn tip(text: impl Into<SharedString>, window: &mut Window, cx: &mut App) -> AnyView {
    let text: SharedString = text.into();
    gpui_component::tooltip::Tooltip::element(move |_, _| key_text(&text)).build(window, cx)
}

/// A page's content, fading and rising into place when it arrives,
/// keyed on the page so it plays once each time the page is shown.
pub fn page_in(id: impl Into<SharedString>, el: Div) -> AnyElement {
    el.with_animation(ElementId::Name(id.into()), Animation::new(PAGE_IN).with_easing(ease_out_quint()), |d, t| d.opacity(t).pt(px(8. * (1. - t)))).into_any_element()
}

/// Something that lies over the whole window with no way out of its own
/// (a question, a lightbox), fading in once each time it appears. The id
/// is the element's own: forgotten once it is no longer drawn.
#[allow(dead_code)] // for a product's sheet; the sample has none
pub fn fade_in(id: &'static str, el: impl IntoElement) -> impl IntoElement {
    div().absolute().inset_0().child(el).with_animation(id, Animation::new(MENU_IN).with_easing(ease_out_quint()), |d, t| d.opacity(t))
}

/// The shadow under a floating card: a wide soft drop in the ink's own
/// hue and a hairline of contact, so the card lifts off the page rather
/// than sitting in a gray halo. Nothing casts a shadow at rest.
pub fn float_shadow(theme: &gpui_component::Theme) -> Vec<BoxShadow> {
    let dark = theme.mode.is_dark();
    let ink = if dark { black() } else { theme.foreground };
    vec![
        BoxShadow { color: ink.opacity(if dark { 0.45 } else { 0.08 }), offset: point(px(0.), px(12.)), blur_radius: px(32.), spread_radius: px(-8.), inset: false },
        BoxShadow { color: ink.opacity(if dark { 0.3 } else { 0.05 }), offset: point(px(0.), px(1.)), blur_radius: px(3.), spread_radius: px(0.), inset: false },
    ]
}

/// Text to the clipboard. A probe says it instead: the clipboard is the
/// person's, and a copy under a script stays in its window.
pub fn to_clipboard(text: impl Into<String>, cx: &mut App) {
    let text = text.into();
    if std::env::var_os("ONYX_GO").is_some() {
        eprintln!("copy {text:?}");
    } else {
        cx.write_to_clipboard(ClipboardItem::new_string(text));
    }
}

/// A click the window takes for itself. The toolkit's text selection
/// begins a drag at every left press and ends it at the release; a
/// handler that only stops the release leaves every later move extending
/// a selection nobody is making.
pub fn swallow_click(window: &mut Window, cx: &mut App) {
    gpui_base::TextSelection::end(window, cx);
    cx.stop_propagation();
}

/// What moves in a view: the presences it has drawn and its choices'
/// plates. A view keeps one and draws its switches, choices and small
/// things through it, so a change is played once and the first sight
/// plays nothing.
#[derive(Default)]
pub struct Motion {
    /// Each thing that is there or is not: whether it is, when that
    /// changed, and how many times it has.
    /// And when it was last asked: one not asked for `FORGET_AFTER` (a
    /// folder renamed, deleted, in another vault, or under one shut) is
    /// let go, as one never seen, every `PRUNE_EVERY` askings.
    presences: RefCell<HashMap<String, (bool, Instant, u32, Instant)>>,
    asked: std::cell::Cell<u32>,
    /// Each segmented control: the choice it came from, the one it is on,
    /// and when it changed.
    choices: RefCell<HashMap<&'static str, (&'static str, &'static str, Option<Instant>)>>,
    /// Where each segment sat at the last draw, relative to its track.
    segments: Rc<RefCell<HashMap<String, Bounds<Pixels>>>>,
}

impl Motion {
    /// How something that is there or is not stands at this draw, asked
    /// at every draw whether it is there or not, so a change is seen as
    /// one: whether it is coming, and the change's number, while it moves;
    /// nothing at rest. What was never drawn before is not played. One
    /// going is drawn until its time is up, and once more then as nothing.
    pub fn presence<V: 'static>(&self, id: &str, on: bool, cx: &mut Context<V>) -> Option<(bool, u32)> {
        const PRUNE_EVERY: u32 = 4096;
        const FORGET_AFTER: Duration = Duration::from_secs(30);
        let mut all = self.presences.borrow_mut();
        let now = Instant::now();
        let n = self.asked.get().wrapping_add(1);
        self.asked.set(n);
        if n % PRUNE_EVERY == 0 {
            all.retain(|_, p| p.3.elapsed() < FORGET_AFTER);
        }
        // Looked up before it is made: a key's words were made anew at
        // every asking, once a folder a frame.
        if !all.contains_key(id) {
            all.insert(id.to_string(), (on, now.checked_sub(FOLD_ANIM * 2).unwrap_or(now), 0, now));
        }
        let p = all.get_mut(id).expect("just made");
        p.3 = now;
        if p.0 != on {
            *p = (on, now, p.2 + 1, now);
            if !on {
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(FOLD_ANIM + Duration::from_millis(20)).await;
                    let _ = this.update(cx, |_, cx| cx.notify());
                })
                .detach();
            }
        }
        (p.2 > 0 && p.1.elapsed() < FOLD_ANIM).then_some((on, p.2))
    }

    /// How far a presence's change has run, eased as it is drawn, and 1
    /// once it is over or was never asked.
    pub fn progress(&self, id: &str) -> f32 {
        self.presences.borrow().get(id).map(|p| ease_out_quint()((p.1.elapsed().as_secs_f32() / FOLD_ANIM.as_secs_f32()).min(1.))).unwrap_or(1.)
    }

    /// How far in something that comes and goes stands while it moves,
    /// eased, from 0, away, to 1, there; nothing at rest (`presence`).
    /// Drawn on the thing itself or on a box with no id, with
    /// `next_frame` in it while it moves, never with `with_animation`
    /// around what has an id (`docs/design.md`, A motion keeps no id).
    pub fn amount<V: 'static>(&self, id: &str, on: bool, cx: &mut Context<V>) -> Option<f32> {
        let (coming, _) = self.presence(id, on, cx)?;
        let t = self.progress(id);
        Some(if coming { t } else { 1. - t })
    }

    /// A switch, for what is on or off: the track fills with the accent
    /// and the knob slides to its end, both over a moment. A press
    /// anywhere on it turns it.
    #[allow(clippy::type_complexity)]
    pub fn switch<V: 'static>(&self, id: &'static str, on: bool, turn: Rc<dyn Fn(&mut V, bool, &mut Window, &mut Context<V>)>, cx: &mut Context<V>) -> AnyElement {
        const W: f32 = 36.;
        const H: f32 = 20.;
        const KNOB: f32 = 16.;
        const INSET: f32 = 2.;
        let travel = W - KNOB - INSET * 2.;
        let theme = cx.theme().clone();
        let moving = self.presence(&format!("switch-{id}"), on, cx);
        let at = move |t: f32| px(INSET + travel * t);
        let fill = div().absolute().inset_0().rounded_full().bg(theme.primary);
        let knob = div().absolute().top(px(INSET)).size(px(KNOB)).rounded_full().bg(white()).shadow_sm();
        let (fill, knob) = match moving {
            Some((coming, n)) => (
                fill.with_animation(ElementId::Name(format!("switch-{id}-fill-{n}").into()), Animation::new(FOLD_ANIM).with_easing(ease_out_quint()), move |d, t| d.opacity(if coming { t } else { 1. - t })).into_any_element(),
                knob.with_animation(ElementId::Name(format!("switch-{id}-knob-{n}").into()), Animation::new(FOLD_ANIM).with_easing(ease_out_quint()), move |d, t| d.left(at(if coming { t } else { 1. - t }))).into_any_element(),
            ),
            None => (fill.opacity(if on { 1. } else { 0. }).into_any_element(), knob.left(at(if on { 1. } else { 0. })).into_any_element()),
        };
        div()
            .id(SharedString::from(format!("switch-{id}")))
            .relative()
            .flex_shrink_0()
            .w(px(W))
            .h(px(H))
            .rounded_full()
            .bg(theme.switch)
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, window, cx| turn(this, !on, window, cx)))
            .child(fill)
            .child(knob)
            .into_any_element()
    }

    /// A choice among a few: a muted track, the chosen one on a raised
    /// plate. The plate is one element under the row, placed from where
    /// each segment sat at the last draw, and slides from the old choice
    /// to the new over a moment, keyed on the new choice so a click plays
    /// it once. On the first draw, before any segment is measured, the
    /// chosen one paints its own plate, so nothing flashes. `fill` shares
    /// the width it is given among the choices.
    #[allow(clippy::type_complexity)]
    pub fn segmented<V: 'static>(&self, control: &'static str, options: Vec<(&'static str, &'static str, SharedString)>, current: &'static str, fill: bool, on: Rc<dyn Fn(&mut V, &'static str, &mut Window, &mut Context<V>)>, cx: &mut Context<V>) -> AnyElement {
        let (pad, seg_h, seg_px, seg_text, round) = (px(3.), px(hand(22.)), px(hand(11.)), px(hand(12.5)), px(hand(6.)));
        let theme = cx.theme().clone();
        let dark = theme.mode.is_dark();
        let track_bg = if dark { theme.tab_bar_segmented } else { theme.muted };
        let plate_bg = if dark { theme.secondary_active } else { theme.popover };
        let (from, to) = {
            let mut st = self.choices.borrow_mut();
            let e = st.entry(control).or_insert((current, current, None));
            if e.1 != current {
                e.0 = e.1;
                e.1 = current;
                e.2 = Some(Instant::now());
            }
            // The slide belongs to the change. A control drawn anew later
            // (its window opened again) is a new element, whose animation
            // would start over and slide the plate once more from a
            // choice made long before.
            let sliding = e.2.is_some_and(|at| at.elapsed() < SLIDE + Duration::from_millis(80));
            (if sliding { e.0 } else { e.1 }, e.1)
        };
        let (b_from, b_to) = {
            let b = self.segments.borrow();
            (b.get(&format!("{control}-{from}")).copied(), b.get(&format!("{control}-{to}")).copied())
        };
        let plate = match (b_from, b_to) {
            (Some(a), Some(b)) => Some(div().absolute().rounded(round).bg(plate_bg).shadow_sm().with_animation(ElementId::Name(format!("{control}-plate-{to}").into()), Animation::new(SLIDE).with_easing(ease_out_quint()), move |d, t| {
                let x = a.origin.x + (b.origin.x - a.origin.x) * t;
                let w = a.size.width + (b.size.width - a.size.width) * t;
                d.left(x).top(b.origin.y).w(w).h(b.size.height)
            })),
            _ => None,
        };
        let measured = plate.is_some();
        let ids: Vec<String> = options.iter().map(|(k, _, _)| format!("{control}-{k}")).collect();
        let segments = self.segments.clone();
        let entity = cx.entity().downgrade();
        let row = h_flex()
            .gap(px(2.))
            .when(fill, |d| d.flex_1().min_w_0())
            // Where each segment landed, relative to the track. A change
            // is noted, and the next draw places the plate from it.
            .on_children_prepainted(move |bounds, _, cx| {
                let Some(first) = bounds.first() else { return };
                let mut changed = false;
                let mut map = segments.borrow_mut();
                for (id, b) in ids.iter().zip(bounds.iter()) {
                    let rel = Bounds { origin: point(b.origin.x - first.origin.x + pad, pad), size: b.size };
                    if map.get(id) != Some(&rel) {
                        map.insert(id.clone(), rel);
                        changed = true;
                    }
                }
                drop(map);
                if changed {
                    let _ = entity.update(cx, |_, cx| cx.notify());
                }
            })
            .children(options.into_iter().map(|(key, icon, label)| {
                let active = key == current;
                let on = on.clone();
                let lit = theme.foreground;
                h_flex()
                    .id(SharedString::from(format!("{control}-{key}")))
                    .h(seg_h)
                    .px(seg_px)
                    .gap(px(5.))
                    .items_center()
                    .rounded(round)
                    .cursor_pointer()
                    .text_size(seg_text)
                    .when(fill, |d| d.flex_1().justify_center())
                    .when(active && !measured, |d| d.bg(plate_bg).shadow_sm())
                    // A hover that changes the text's color is set in every
                    // state, never under a `when`: gpui hears the pointer
                    // leave only while a hover style is set, and a segment
                    // came back to rest lit.
                    .text_color(if active { lit } else { theme.muted_foreground })
                    .hover(move |s| s.text_color(lit))
                    .when(active, |d| d.font_weight(FontWeight::MEDIUM))
                    .on_click(cx.listener(move |this, _, window, cx| on(this, key, window, cx)))
                    .when(!icon.is_empty(), |d| d.child(Icon::default().path(icon).with_size(seg_text + px(1.5))))
                    .child(label)
            }));
        h_flex()
            .id(SharedString::from(format!("{control}-track")))
            .relative()
            .p(pad)
            .rounded(round + px(2.))
            .bg(track_bg)
            .map(|d| if fill { d.w_full() } else { d.flex_shrink_0() })
            .children(plate)
            .child(row)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    // Not `super::*`: gpui's glob brings its own `test` attribute.
    use super::{key_pieces, KeyPiece};

    fn shown(text: &str) -> Vec<String> {
        key_pieces(text)
            .into_iter()
            .map(|p| match p {
                KeyPiece::Words(w) => w,
                KeyPiece::Keys(k) => format!("[{}]", k.join(" ")),
            })
            .collect()
    }

    #[test]
    fn a_shortcut_is_its_keys_and_its_brackets_go() {
        assert_eq!(shown("Search (⌘K)"), ["Search ", "[⌘ K]"]);
        assert_eq!(shown("⇧Tab"), ["[⇧ Tab]"]);
        assert_eq!(shown("Send ⌘↩"), ["Send ", "[⌘ ↩]"]);
        assert_eq!(shown("No keys here"), ["No keys here"]);
    }
}

/// A drawing's answer to the pointer, as emaki's handscroll has it: how
/// far it is drawn to one side and how high, each from -1 to 1 with rest
/// at 0, how near the pointer is, from 0 away to 1 over it, how fast
/// each is moving, and where the pointer asks them to be. All follow on
/// a spring (`step`), so the drawing runs a little past and settles.
#[derive(Default)]
pub struct Fig {
    wind: f32,
    wind_v: f32,
    lift: f32,
    lift_v: f32,
    near: f32,
    near_v: f32,
    to: (f32, f32, f32),
    at: Option<Instant>,
    /// Where the drawing was last laid out, for the pointer's place on it.
    pub bounds: Bounds<Pixels>,
}

impl Fig {
    /// The pointer's place across and down the drawing, or none when it
    /// has left: the drawing is asked there, or back to rest.
    pub fn ask(&mut self, at: Option<Point<Pixels>>) {
        self.to = match at {
            Some(at) if self.bounds.size.width > px(0.) => (((at.x - self.bounds.left()) / self.bounds.size.width * 2. - 1.).clamp(-1., 1.), ((at.y - self.bounds.top()) / self.bounds.size.height * 2. - 1.).clamp(-1., 1.), 1.),
            _ => (0., 0., 0.),
        };
    }

    /// A frame's worth of the spring. Whether it is still moving.
    pub fn step(&mut self) -> bool {
        let now = Instant::now();
        let dt = self.at.map(|at| now.duration_since(at).as_secs_f32()).unwrap_or(0.).min(1. / 30.);
        self.at = Some(now);
        // Stiff enough to keep up with the pointer, loose enough to run
        // a little past where it stops.
        let (stiff, damp) = (90., 13.);
        for _ in 0..2 {
            let h = dt / 2.;
            self.wind_v += (stiff * (self.to.0 - self.wind) - damp * self.wind_v) * h;
            self.wind += self.wind_v * h;
            self.lift_v += (stiff * (self.to.1 - self.lift) - damp * self.lift_v) * h;
            self.lift += self.lift_v * h;
            self.near_v += (stiff * (self.to.2 - self.near) - damp * self.near_v) * h;
            self.near += self.near_v * h;
        }
        let still = |at: f32, to: f32, v: f32| (at - to).abs() < 0.002 && v.abs() < 0.01;
        if still(self.wind, self.to.0, self.wind_v) && still(self.lift, self.to.1, self.lift_v) && still(self.near, self.to.2, self.near_v) {
            (self.wind, self.lift, self.near, self.wind_v, self.lift_v, self.near_v) = (self.to.0, self.to.1, self.to.2, 0., 0., 0.);
            self.at = None;
            return false;
        }
        true
    }

    /// Across and down, each from -1 to 1, and how near, from 0 to 1.
    pub fn at(&self) -> (f32, f32, f32) {
        (self.wind, self.lift, self.near)
    }
}

/// A rounded box's corners kept round over what is drawn in it. gpui
/// clips a box's content to its rectangle and never to its rounded corners
/// (`overflow_hidden` too), so whatever reaches a corner (a page scrolled
/// under it, a picture drawn past its room, a strip along an edge) is drawn
/// square over the curve: a sharp corner. Laid as the box's last child, it
/// paints the four corners' outsides in `ground`, the box's own ground,
/// opaque, inside its border and round as the border's inside is
/// (`round`, the box's radius less its border); the border is drawn after.
/// It paints only inside the box, so whatever stands behind the box (a
/// selection, another ground) shows past its corners as it should.
///
/// It is the border of a larger box with the same middle, whose inside is as
/// round, cut to the box. Drawn as four paths it cost a pass over the whole
/// window at each frame and a picture of the window's size kept for it, 16 MB
/// for a window of 1200 by 860, which is how gpui draws any path.
pub fn round_corners(ground: Hsla, round: f32) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |b, _, window, _| {
            let r = px(round);
            window.with_content_mask(Some(ContentMask { bounds: b }), |window| {
                // Its inside is the same ink, clear: the curve is mixed of the two.
                window.paint_quad(quad(b.dilate(r), r * 2., ground.alpha(0.), r, ground, BorderStyle::Solid));
            });
        },
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
}

/// Where each control that drops a menu was last drawn, by its id, so its
/// menu drops from under it, not from where the pointer pressed.
pub type Anchors = Rc<RefCell<HashMap<&'static str, Bounds<Pixels>>>>;

/// Laid in a control, keeps its bounds in `anchors` under `id` as it is drawn.
pub fn anchor(anchors: &Anchors, id: &'static str) -> AnyElement {
    let anchors = anchors.clone();
    canvas(move |b, _, _| { anchors.borrow_mut().insert(id, b); }, |_, _, _, _| ()).absolute().top_0().left_0().size_full().into_any_element()
}

/// The layer over the whole window under a sheet's, a menu's or a list's
/// card: a press anywhere off the card, either button, puts it away and
/// goes no further, so nothing under it is pressed. It takes no hover:
/// what stands beside the card answers the pointer as ever, and only the
/// card, which occludes, hides what is under it from the pointer. A layer
/// that occluded the window left everything beside a card dead to it
/// (`docs/design.md`, The pointer).
pub fn press_off<E: InteractiveElement>(el: E, off: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static) -> E {
    let off = Rc::new(off);
    let right = off.clone();
    el.on_mouse_down(MouseButton::Left, move |e, window, cx| {
        swallow_click(window, cx);
        off(e, window, cx)
    })
    .on_mouse_down(MouseButton::Right, move |e, window, cx| {
        swallow_click(window, cx);
        right(e, window, cx)
    })
}

/// A control that does not apply here, dimmed in its place and dead to the
/// pointer: a layer over it occludes, since an element's own `occlude`
/// hides only what was drawn before it, never its children.
pub fn dimmed(el: impl IntoElement, off: bool) -> AnyElement {
    if !off {
        return el.into_any_element();
    }
    div().relative().opacity(0.45).child(el).child(div().absolute().inset_0().occlude()).into_any_element()
}
