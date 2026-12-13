//! The sidebar's card before a vault: with no container the row a vault has,
//! Notes and Assets, pale, and with one that has no vault in it yet, Vaults
//! and New Vault…; under either a drawing and what goes there. With
//! any vault in the container one is always shown (`ensure_vault`), so
//! there is never a list of them here.

use std::cell::RefCell;
use std::rc::Rc;

use gpui::*;
use gpui_component::{h_flex, v_flex, Icon, Sizable as _};

use super::Shell;
use crate::i18n::t;
use crate::widgets::{hand, swallow_click, Fig};

/// The drawing's size in the sidebar, and in the menu bar note's tree.
pub(crate) const SIDE_ART: f32 = 0.72;
pub(crate) const MENU_ART: f32 = 0.5;

/// What stands behind a sidebar's list while there is nothing in it, the same
/// wherever it is empty: the garden's two stones and what goes there, in the
/// middle of the list's room, a little above it as the eye has the middle. It
/// is the ground the list is on, and takes no press; the pointer anywhere on
/// it moves the drawing, by the spring in `fig`, and `view` is drawn again as
/// it does.
pub(crate) fn nothing_in(look: &super::Look, words: &str, art: f32, fig: &Rc<RefCell<Fig>>, view: EntityId, theme: &gpui_component::Theme) -> Stateful<Div> {
    let k = art / SIDE_ART;
    let words = div().max_w_full().px(px(16. * k)).text_center().line_height(relative(1.35)).text_size(px(if k < 1. { 11.5 } else { 14.5 })).child(look.styled(words.to_string(), theme.muted_foreground));
    let moving = fig.borrow_mut().step();
    let (laid, moved, left) = (fig.clone(), fig.clone(), fig.clone());
    // Where the ground is, for the pointer's place on it; and the next frame,
    // while the spring has not settled.
    let place = canvas(move |bounds, _, _| laid.borrow_mut().bounds = bounds, move |_, _, window, _| {
        if moving {
            window.request_animation_frame();
        }
    });
    let ground = v_flex().id("side-ground").on_mouse_move(move |e: &MouseMoveEvent, _, cx| {
        moved.borrow_mut().ask(Some(e.position));
        cx.notify(view);
    });
    let ground = ground.on_hover(move |over: &bool, _, cx| {
        if !*over {
            left.borrow_mut().ask(None);
            cx.notify(view);
        }
    });
    ground.child(place.absolute().inset_0()).absolute().inset_0().items_center().justify_center().overflow_hidden().gap(px(14. * k)).pb(px(48. * k)).child(super::garden::corner(fig, art, theme)).child(words)
}

impl Shell {
    /// The card, framed as the vault's: Vaults at its top with New Vault…
    /// at its right, or with no container the vault's own row, not to be
    /// pressed yet, as the page has its tabs and its buttons.
    pub(crate) fn render_place_card(&self, ground: Hsla, theme: &gpui_component::Theme, cx: &mut Context<Self>) -> AnyElement {
        let (lit, muted) = (theme.foreground, theme.muted_foreground);
        let tool = crate::shell::library::head_tool("place-tool-vault", "icons/plus.svg", t("New Vault…").into(), theme).on_click(cx.listener(|this, _, window, cx| {
            swallow_click(window, cx);
            this.start_new_vault(window, cx)
        }));
        // As a tree's head, the vaults' title and the one tool: on a Mac
        // the icon in the sidebar's first column, the tool in its last
        // (`library::SIDE_LEAD`).
        let mac = !crate::widgets::in_hand();
        let head = h_flex()
            .flex_shrink_0()
            .mx(px(if mac { super::library::SIDE_INSET } else { 8. }))
            .mt(px(6.))
            .h(px(super::tree_row_h()))
            .pl(px(if mac { super::library::SIDE_LEAD - super::library::SIDE_INSET } else { hand(8.) }))
            .pr(px(if mac { super::library::SIDE_LEAD - super::library::SIDE_INSET } else { 4. }))
            .gap(px(hand(6.)))
            .items_center()
            .text_size(px(hand(13.)))
            .child(div().w(px(if mac { super::library::SIDE_COL } else { hand(12.) })).flex_shrink_0().flex().justify_center().child(Icon::default().path("icons/books.svg").with_size(px(hand(15.))).text_color(muted)))
            .child(div().flex_1().min_w_0().truncate().font_weight(FontWeight::SEMIBOLD).text_color(lit).child(t("Vaults")))
            .child(tool);
        let head = if self.container().is_none() { Self::vault_row_to_come(theme) } else { head };
        v_flex()
            .flex_1()
            .min_h_0()
            .child(
                v_flex()
                    .mx(px(8.))
                    .mt(px(10.))
                    .mb(px(8.))
                    .flex_1()
                    .min_h_0()
                    .rounded(px(10.))
                    .border_1()
                    .border_color(lit.opacity(0.1))
                    .bg(ground)
                    .overflow_hidden()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .child(head)
                    .child(div().relative().flex_1().min_h_0().child(nothing_in(&self.look, t("Folders and notes go here…"), SIDE_ART, &self.side_fig, cx.entity_id(), theme))),
            )
            .into_any_element()
    }

    /// The row under a vault's name, where each of its parts will stand
    /// (`render_side_stack`), pale and with nothing to press.
    fn vault_row_to_come(theme: &gpui_component::Theme) -> Div {
        use super::library::{SIDE_COL, SIDE_GAP, SIDE_LEAD};
        let icon = |path: &'static str, size: f32| Icon::default().path(path).with_size(px(size)).text_color(theme.muted_foreground);
        let tab = |path: &'static str, words: &'static str| {
            h_flex().items_center().gap(px(SIDE_GAP)).child(div().w(px(SIDE_COL)).flex_shrink_0().flex().justify_center().child(icon(path, 13.))).child(div().child(words))
        };
        let tool = |path: &'static str| div().size(px(22.)).flex_shrink_0().flex().items_center().justify_center().child(icon(path, 14.));
        let pale = h_flex()
            .size_full()
            .px(px(SIDE_LEAD))
            .items_center()
            .text_size(px(12.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(theme.muted_foreground)
            .opacity(0.55)
            .child(h_flex().flex_1().min_w_0().gap(px(14.)).child(tab("icons/file-text.svg", t("Notes"))).child(tab("icons/image.svg", t("Assets"))))
            .child(h_flex().flex_shrink_0().gap(px(SIDE_GAP)).child(tool("icons/file-plus.svg")).child(tool("icons/folder-plus.svg")));
        div().relative().flex_shrink_0().h(px(36.)).child(pale).child(div().absolute().left_0().right_0().bottom_0().h(px(1.)).bg(theme.foreground.opacity(0.1)))
    }
}
