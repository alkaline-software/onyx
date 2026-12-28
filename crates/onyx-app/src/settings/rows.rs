//! The rows the settings' pages are made of. In the settings' own window
//! they are the studio's (`settings_panel`); on an iPhone and an iPad the
//! same rows at a finger's sizes (`hand`), and in a compact window a wide
//! control under its row's name. Every row is made here, never laid out by
//! hand.

use std::cell::Cell;

use gpui::*;
use gpui_component::{h_flex, v_flex, Theme};

use settings_panel::{CONTROL_H, CONTROL_W};

use crate::widgets::{hand, in_hand};

thread_local! {
    /// How wide a control is where the settings being drawn are a compact
    /// window's: it stands under its row's name there (`line`), as wide as
    /// the page lets it. Set as the page is built (`render_settings`), for
    /// the rows' makers, which know no window.
    static NARROW: Cell<Option<Pixels>> = const { Cell::new(None) };
    /// Whether the sheet is narrower than the settings' own size, as an
    /// iPad's upright is with a finger's measures: the faces' tiles stand
    /// two to a row there, as in a compact window, the Custom tiles under
    /// them, where five to a row cut their names.
    static TIGHT: Cell<bool> = const { Cell::new(false) };
}

/// What the rows made next are drawn in.
pub(super) fn drawn_in(narrow: Option<Pixels>, tight: bool) {
    NARROW.set(narrow);
    TIGHT.set(tight);
}

/// Whether the page is a compact window's.
pub(super) fn narrow() -> bool {
    NARROW.get().is_some()
}

/// Whether the faces' tiles stand two to a row.
pub(super) fn tight() -> bool {
    narrow() || TIGHT.get()
}

/// How wide the widest controls at a row's right are now: a little less in a
/// sheet with little room, for the names beside them (French's accent).
pub(super) fn control_w() -> Pixels {
    NARROW.get().unwrap_or(if TIGHT.get() { CONTROL_W - px(24.) } else { CONTROL_W })
}

/// A control's height as it is drawn, a finger's on an iPhone and an iPad.
pub(super) fn control_h() -> Pixels {
    if in_hand() { px(36.) } else { CONTROL_H }
}

/// A group: its name over it, what belongs to the whole of it at the name's
/// right, and its rows on one card.
pub(super) fn group(name: Option<SharedString>, aside: Option<AnyElement>, rows: Vec<AnyElement>, theme: &Theme) -> AnyElement {
    if !in_hand() {
        return settings_panel::group(name, aside, rows, theme);
    }
    let head = (name.is_some() || aside.is_some()).then(|| {
        h_flex()
            .min_h(px(hand(20.)))
            .px(px(14.))
            .gap(px(12.))
            .items_center()
            .justify_between()
            .child(div().text_size(px(hand(12.))).font_weight(FontWeight::SEMIBOLD).text_color(theme.muted_foreground).children(name))
            .children(aside)
    });
    v_flex().gap(px(6.)).children(head).child(settings_panel::card(rows, theme)).into_any_element()
}

/// A row: its name, under it a line only where the name does not say it all,
/// and its control at the right.
pub(super) fn line(name: impl Into<SharedString>, detail: Option<AnyElement>, control: AnyElement, theme: &Theme) -> AnyElement {
    if !in_hand() {
        return settings_panel::line(name, detail, control, theme);
    }
    laid(narrow(), named(name.into(), detail, theme), control)
}

/// A row whose control is a switch, which stands at the name's right in a
/// compact window too, as an iPhone's own do.
pub(super) fn line_switch(name: impl Into<SharedString>, switch: AnyElement, theme: &Theme) -> AnyElement {
    if !in_hand() {
        return settings_panel::line(name, None, switch, theme);
    }
    laid(false, named(name.into(), None, theme), switch)
}

/// A row whose name has a note beside it, on the name's own line, in room the
/// row has in every state (A press moves nothing).
pub(super) fn line_noted(name: impl Into<SharedString>, note: Option<AnyElement>, control: AnyElement, theme: &Theme) -> AnyElement {
    if !in_hand() {
        return settings_panel::line_noted(name, note, control, theme);
    }
    let name = h_flex()
        .flex_1()
        .min_w_0()
        .gap(px(10.))
        .items_baseline()
        .child(div().flex_shrink_0().text_size(px(hand(13.))).child(name.into()))
        .children(note.map(|n| div().min_w_0().flex().text_size(px(hand(11.5))).text_color(theme.muted_foreground).child(n)));
    laid(narrow(), name, control)
}

fn named(name: SharedString, detail: Option<AnyElement>, theme: &Theme) -> Div {
    let detail = detail.map(|d| div().text_size(px(hand(11.5))).line_height(px(hand(15.))).text_color(theme.muted_foreground).child(d));
    v_flex().flex_1().min_w_0().gap(px(1.)).child(div().text_size(px(hand(13.))).child(name)).children(detail)
}

/// A finger's row: the control at the name's right, or `under` it.
fn laid(under: bool, name: Div, control: AnyElement) -> AnyElement {
    if under {
        // Its height is its own words': shared with a column's, it was none.
        return v_flex().px(px(14.)).py(px(10.)).gap(px(8.)).child(h_flex().w_full().child(name)).child(control).into_any_element();
    }
    settings_panel::row().min_h(px(hand(46.))).child(name).child(div().flex_shrink_0().child(control)).into_any_element()
}
