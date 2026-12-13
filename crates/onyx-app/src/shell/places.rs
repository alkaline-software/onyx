//! The sidebar's card before a vault: empty with no container, and with
//! one that has no vault in it yet, Vaults and New Vault…. With
//! any vault in the container one is always shown (`ensure_vault`), so
//! there is never a list of them here.

use gpui::*;
use gpui_component::{h_flex, v_flex, Icon, Sizable as _};

use super::Shell;
use crate::i18n::t;
use crate::widgets::{hand, swallow_click};

impl Shell {
    /// The card, framed as the vault's: Vaults at its top with New Vault…
    /// at its right.
    pub(crate) fn render_place_card(&self, ground: Hsla, theme: &gpui_component::Theme, cx: &mut Context<Self>) -> AnyElement {
        // With no container the card is empty: the page has the one thing
        // to do.
        if self.container().is_none() {
            return v_flex()
                .flex_1()
                .min_h_0()
                .child(div().mx(px(8.)).mt(px(10.)).mb(px(8.)).flex_1().min_h_0().rounded(px(10.)).border_1().border_color(theme.foreground.opacity(0.1)).bg(ground))
                .into_any_element();
        }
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
                    .child(head),
            )
            .into_any_element()
    }
}
