//! Move to Folder…: a list of the vault's folders over the window, the vault
//! itself first and each folder under the one it is in, for a note, a folder or
//! several rows of the tree. A press on one moves them there, every link with
//! them (`Shell::move_items`), and says so with Undo beside it. A folder's
//! button makes one in it, named in its place in the list, and what is moved
//! goes into it as ↩ is pressed: until then nothing is made. It is how a finger
//! moves a thing, since it drags no row, and it is on a Mac for a folder that is
//! out of sight.

use super::*;
use crate::widgets::in_hand;

/// The list as it stands.
pub(super) struct Moving {
    items: Vec<PathBuf>,
    /// The row the keys stand on.
    on: Option<PathBuf>,
    /// The folder a new one is being named in.
    making: Option<PathBuf>,
    name: Entity<InputState>,
    pub scroll: ScrollHandle,
    focus: FocusHandle,
    _heard: Subscription,
}

impl Moving {
    /// The field a new folder's name is being written in.
    pub fn name_field(&self) -> Option<Entity<InputState>> {
        self.making.as_ref().map(|_| self.name.clone())
    }
}

/// The measures of the list, a pointer's and a finger's.
struct Sizes {
    wide: f32,
    row: f32,
    side: f32,
    step: f32,
    icon: f32,
    text: f32,
    head: f32,
}

const POINTED: Sizes = Sizes { wide: 380., row: 32., side: 14., step: 18., icon: 15., text: 13., head: 48. };
const IN_HAND: Sizes = Sizes { wide: 420., row: 50., side: 18., step: 22., icon: 20., text: 17., head: 64. };

fn sizes() -> &'static Sizes {
    if in_hand() { &IN_HAND } else { &POINTED }
}

/// Where a thing may go: the vault and every folder in it with how deep it is,
/// but the folders that are moved and what is in them.
fn places<'a>(tree: &'a vault::Entry, items: &[PathBuf]) -> Vec<(&'a Path, usize)> {
    fn walk<'a>(of: &'a vault::Entry, deep: usize, items: &[PathBuf], out: &mut Vec<(&'a Path, usize)>) {
        out.push((&of.path, deep));
        for c in of.children.iter().filter(|c| c.dir && !items.contains(&c.path)) {
            walk(c, deep + 1, items, out);
        }
    }
    let mut out = Vec::new();
    walk(tree, 0, items, &mut out);
    out
}

/// Whether all of them are in this folder already.
fn is_there(items: &[PathBuf], folder: &Path) -> bool {
    items.iter().all(|i| i.parent() == Some(folder))
}

/// The place `by` rows on from the one the keys stand on, passing by the one
/// they are in, round from the end to the start.
fn next_place(places: &[(&Path, usize)], items: &[PathBuf], on: Option<&Path>, by: isize) -> Option<PathBuf> {
    let open: Vec<&Path> = places.iter().map(|(p, _)| *p).filter(|p| !is_there(items, p)).collect();
    beside(on.and_then(|on| open.iter().position(|p| *p == on)), open.len(), by).map(|ix| open[ix].to_path_buf())
}

impl Shell {
    /// Move to Folder… chosen for these.
    pub(super) fn ask_move(&mut self, items: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(root) = self.vault_root().map(Path::to_path_buf) else { return };
        if together::locked(&root) {
            return self.say_quietly(tf("{name} is read only: its owner lets you read it.", &[("name", &library::vault_name(&root))]), "icons/lock.svg", cx);
        }
        // Notes and folders alone: the assets' folders are Onyx's. One in a folder
        // moved with it goes along.
        let own = vault::own(&root);
        let items: Vec<PathBuf> = items.iter().filter(|i| **i != root && !i.starts_with(&own) && !items.iter().any(|o| o != *i && i.starts_with(o))).cloned().collect();
        if items.is_empty() || !self.finish_rename(false, window, cx) {
            return;
        }
        let name = cx.new(|cx| InputState::new(window, cx));
        let heard = cx.subscribe_in(&name, window, |this, _, ev: &InputEvent, window, cx| {
            if let InputEvent::PressEnter { .. } = ev {
                this.make_and_move(window, cx);
            }
        });
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        self.notice = None;
        self.moving = Some(Moving { items, on: None, making: None, name, scroll: ScrollHandle::new(), focus, _heard: heard });
        cx.notify();
    }

    /// Esc, the cross and a press beside the list: a name being written is let
    /// go first, nothing having been made, and then the list.
    fn cancel_move(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(m) = self.moving.as_mut().filter(|m| m.making.is_some()) {
            m.making = None;
            window.focus(&m.focus.clone(), cx);
            return cx.notify();
        }
        self.moving = None;
        self.focus_editor_or_shell(window, cx);
        cx.notify();
    }

    fn move_into(&mut self, into: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let Some(m) = self.moving.take() else { return };
        let moves = self.move_items(m.items, into.clone(), window, cx);
        if self.shown.as_ref().is_some_and(|s| moves.iter().any(|(_, to)| s.starts_with(to))) {
            if let Some(shown) = self.shown.clone() {
                self.bring_in_sight(&shown, window, cx);
            }
        } else if let Some((_, to)) = moves.first() {
            self.unfold_to(to);
            self.keep_path_in_sight(to);
        }
        self.keys_to_files(window, cx);
        if let [(from, to), ..] = moves.as_slice() {
            let place = library::vault_name(&into);
            let words = if moves.len() == 1 { tf("{name} is in {place} now.", &[("name", &crate::file_undo::named(from, to)), ("place", &place)]) } else { crate::i18n::count(moves.len(), "{n} item is in {place} now.", "{n} items are in {place} now.").replace("{place}", &place) };
            self.offer_undo(words, "icons/folder.svg", moves, cx);
        }
    }

    /// A folder asked for in one of the list's: its name written there.
    fn make_in(&mut self, folder: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        let Some(m) = self.moving.as_mut() else { return };
        let name = vault::free_stem(&folder, t("New folder"), true);
        m.making = Some(folder);
        m.on = None;
        m.name.update(cx, |i, cx| {
            i.set_value(name, window, cx);
            i.select_all(window, cx);
        });
        window.focus(&m.name.read(cx).focus_handle(cx), cx);
        // Once the row is there, and again as a phone's keyboard has come.
        cx.on_next_frame(window, |this, window, cx| {
            this.name_in_sight(cx);
            cx.on_next_frame(window, |this, _, cx| this.name_in_sight(cx));
        });
        cx.notify();
    }

    /// ↩ in that name: the folder made, and what is moved goes into it. A name
    /// it cannot have stays in the field, and why is said.
    fn make_and_move(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((folder, name)) = self.moving.as_ref().and_then(|m| Some((m.making.clone()?, m.name.read(cx).value().to_string()))) else { return };
        match vault::create(&folder, &name, true) {
            Ok(made) => {
                self.reread_tree(cx);
                self.move_into(made, window, cx);
            }
            Err(e) => self.say(name_refused(&folder, &name, &e), cx),
        }
    }

    pub(super) fn name_in_sight(&mut self, cx: &mut Context<Self>) {
        let Some(m) = self.moving.as_ref() else { return };
        let (Some(folder), Some(v)) = (m.making.as_ref(), self.vault.as_ref()) else { return };
        let Some(ix) = places(&v.tree, &m.items).iter().position(|(p, _)| *p == folder) else { return };
        self.move_row_in_sight(ix + 1, cx);
    }

    fn move_row_in_sight(&self, ix: usize, cx: &mut Context<Self>) {
        let Some(m) = self.moving.as_ref() else { return };
        let (row, at, view) = (sizes().row, -f32::from(m.scroll.offset().y), f32::from(m.scroll.bounds().size.height));
        let y = ix as f32 * row;
        let to = at.min(y).max(y + row + 6. - view);
        if view > 0. && to != at {
            m.scroll.set_offset(point(px(0.), px(-to.max(0.))));
            cx.notify();
        }
    }

    fn move_key(&mut self, key: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let (Some(m), Some(v)) = (self.moving.as_mut().filter(|m| m.making.is_none()), self.vault.as_ref()) else { return false };
        match key {
            "up" | "down" => {
                let all = places(&v.tree, &m.items);
                m.on = next_place(&all, &m.items, m.on.as_deref(), if key == "down" { 1 } else { -1 });
                let at = m.on.as_ref().and_then(|on| all.iter().position(|(p, _)| *p == on));
                if let Some(ix) = at {
                    self.move_row_in_sight(ix, cx);
                }
                cx.notify();
            }
            "enter" => {
                if let Some(on) = m.on.clone() {
                    self.move_into(on, window, cx);
                }
            }
            _ => return false,
        }
        true
    }

    /// The list, over a scrim.
    pub(super) fn render_move(&self, _: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (m, v) = (self.moving.as_ref()?, self.vault.as_ref()?);
        let theme = cx.theme().clone();
        let s = sizes();
        let title = match m.items.as_slice() {
            [one] => tf("Move “{name}”", &[("name", &crate::file_undo::named(one, one))]),
            many => crate::i18n::count(many.len(), "Move {n} Item", "Move {n} Items"),
        };
        // The rows in sight alone, and the field wherever it is, since it has the
        // keyboard: thousands of folders are a vault's own to have.
        let all = places(&v.tree, &m.items);
        let mut rows = Vec::new();
        let mut seen = crate::scroll::Seen::of(&m.scroll, 0., s.row);
        for (path, deep) in &all {
            seen.row(s.row, &mut rows, || self.move_row(path, *deep, m, &theme, cx));
            if m.making.as_deref() == Some(*path) {
                seen.always(s.row, &mut rows, self.move_name(deep + 1, m, &theme, cx));
            }
        }
        seen.end(&mut rows);
        let tall = (all.len() + m.making.is_some() as usize) as f32 * s.row + 8.;
        let top = if self.compact { if self.keys_out { 12. } else { 72. } } else { (f32::from(self.room.height) * 0.14).clamp(24., 120.) };
        let most = (f32::from(self.room.height) - top - s.head - 24.).max(s.row * 2.);
        let round = hand(18.);
        let close = crate::widgets::glass_button(
            div()
                .id("move-close")
                .relative()
                .size(px(if in_hand() { 40. } else { 26. }))
                .flex_shrink_0()
                .rounded(px(if in_hand() { 20. } else { 6. }))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .text_color(theme.muted_foreground)
                .lights("move-close", theme.foreground.opacity(0.07))
                .children(crate::widgets::press_light(20.))
                .managed_tooltip(|window, cx| tip(t("Close (Esc)"), window, cx))
                .on_click(cx.listener(|this, _, window, cx| {
                    swallow_click(window, cx);
                    if let Some(m) = this.moving.as_mut() {
                        m.making = None;
                    }
                    this.cancel_move(window, cx)
                })),
            "move-close",
            "icons/close.svg",
            hand(14.),
            theme.muted_foreground,
            None,
            theme.mode.is_dark(),
        );
        let list = div()
            .relative()
            .w_full()
            .h(px(tall.min(most)))
            .child(div().size_full().overflow_hidden().child(div().id("move-list").size_full().relative().top(self.scrollers.stretches.of(&m.scroll)).overflow_y_scroll().track_scroll(&m.scroll).child(v_flex().children(rows).child(div().h(px(8.)).flex_shrink_0()))))
            .child(edge_fade(&m.scroll, theme.popover, true, px(0.)))
            .child(edge_fade(&m.scroll, theme.popover, false, px(round - 1.)))
            .child(div().absolute().top_0().bottom(px(round * 0.6)).left_0().right_0().vertical_scrollbar(&m.scroll));
        let card = v_flex()
            .id("move-card")
            .occlude()
            .track_focus(&m.focus)
            .key_context(SHEET_CONTEXT)
            .capture_key_down(cx.listener(|this, e: &KeyDownEvent, window, cx| {
                if !e.keystroke.modifiers.modified() && this.move_key(e.keystroke.key.as_str(), window, cx) {
                    cx.stop_propagation();
                }
            }))
            .on_action(cx.listener(|this, _: &Escape, window, cx| {
                cx.stop_propagation();
                this.cancel_move(window, cx)
            }))
            .on_click(|_, window, cx| swallow_click(window, cx))
            .w(px(s.wide))
            .max_w(relative(0.92))
            .rounded(px(round))
            .bg(theme.popover)
            .border_1()
            .border_color(theme.border)
            .shadow(float_shadow(&theme))
            .child(h_flex().h(px(s.head)).flex_shrink_0().pl(px(s.side + 2.)).pr(px((s.head - if in_hand() { 40. } else { 26. }) / 2.)).gap(px(8.)).child(div().flex_1().min_w_0().truncate().text_size(px(s.text)).font_weight(FontWeight::SEMIBOLD).child(title)).child(close))
            .child(list);
        let scrim = crate::widgets::press_off(div().id("move-scrim"), cx.listener(|this, _, window, cx| {
            if let Some(m) = this.moving.as_mut() {
                m.making = None;
            }
            this.cancel_move(window, cx)
        }))
        .absolute()
        .inset_0()
        .bg(theme.overlay)
        .children(crate::glass::cover("sheet"))
        .children(crate::widgets::reaches(theme.overlay))
        .flex()
        .flex_col()
        .items_center()
        .pt(px(top))
        .child(card)
        // What is said meanwhile (a name refused) is over it.
        .children(self.render_notice(&theme, cx));
        Some(crate::widgets::fade_in("move-sheet", scrim).into_any_element())
    }

    fn move_row(&self, path: &Path, deep: usize, m: &Moving, theme: &gpui_component::Theme, cx: &mut Context<Self>) -> AnyElement {
        let s = sizes();
        let (root, name) = (deep == 0, library::vault_name(path));
        let here = is_there(&m.items, path);
        let key = format!("move-{}", path.display());
        let stands = m.on.as_deref() == Some(path);
        let icon = if root { library::vault_badge(path, &name, s.icon + 5., theme, cx).into_any_element() } else { crate::folder_look::icon_at(path, &name, s.icon, theme.mode.is_dark(), theme, cx) };
        // A new folder is made in any of them: under a pointer the button shows
        // on the row it or the keys are on, and always on the vault's.
        let show = if in_hand() || root || stands { 1. } else { lit(&key) };
        let into = path.to_path_buf();
        let new = library::row_tool(ElementId::Name(format!("move-new-{}", path.display()).into()), "icons/folder-plus.svg", t("New Folder").into(), theme).opacity(show).on_click(cx.listener(move |this, _, window, cx| {
            swallow_click(window, cx);
            this.make_in(into.clone(), window, cx);
        }));
        let to = path.to_path_buf();
        let ink = theme.foreground;
        h_flex()
            .id(ElementId::Name(key.clone().into()))
            .relative()
            .w_full()
            .flex_shrink_0()
            .h(px(s.row))
            .pl(px(s.side + deep as f32 * s.step))
            .pr(px(s.side - 4.))
            .gap(px(s.side * 0.7))
            .items_center()
            // Where it is already is said, and is nowhere to go.
            .map(|d| {
                if here {
                    return d.child(hover_layer(key));
                }
                d.cursor_pointer().lights_or(key, stands, ink.opacity(0.05), ink.opacity(0.07)).children(crate::widgets::press_light(0.)).on_click(cx.listener(move |this, _, window, cx| {
                    swallow_click(window, cx);
                    this.move_into(to.clone(), window, cx);
                }))
            })
            .child(div().w(px(s.icon + 5.)).flex_shrink_0().flex().justify_center().child(icon))
            .child(div().flex_1().min_w_0().truncate().text_size(px(s.text)).text_color(if here { theme.muted_foreground } else { ink }).when(root, |d| d.font_weight(FontWeight::MEDIUM)).child(name))
            .when(here, |d| d.child(Icon::default().path("icons/check.svg").with_size(px(s.icon)).flex_shrink_0().text_color(theme.link)))
            .child(new)
            .into_any_element()
    }

    /// The folder being named, in its place.
    fn move_name(&self, deep: usize, m: &Moving, theme: &gpui_component::Theme, cx: &mut Context<Self>) -> AnyElement {
        let s = sizes();
        let field = self.field_in_place("move-name", &m.name, s.text, Self::cancel_move, cx);
        h_flex()
            .w_full()
            .flex_shrink_0()
            .h(px(s.row))
            .pl(px(s.side + deep as f32 * s.step))
            .pr(px(s.side))
            .gap(px(s.side * 0.7))
            .items_center()
            .child(div().w(px(s.icon + 5.)).flex_shrink_0().flex().justify_center().child(Icon::default().path("icons/folder.svg").with_size(px(s.icon)).text_color(theme.muted_foreground)))
            .child(div().flex_1().min_w_0().flex().text_size(px(s.text)).text_color(theme.foreground).child(field))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;

    fn folder(path: &str, children: Vec<vault::Entry>) -> vault::Entry {
        vault::Entry { name: String::new(), path: path.into(), dir: true, children }
    }

    #[test]
    fn a_folder_goes_anywhere_but_into_itself() {
        let tree = folder("/v", vec![folder("/v/A", vec![folder("/v/A/In", vec![])]), folder("/v/B", vec![]), vault::Entry { name: String::new(), path: "/v/n.md".into(), dir: false, children: vec![] }]);
        let to = |items: &[&str]| places(&tree, &items.iter().map(PathBuf::from).collect::<Vec<_>>()).into_iter().map(|(p, deep)| (p.to_string_lossy().to_string(), deep)).collect::<Vec<_>>();
        assert_eq!(to(&["/v/n.md"]), [("/v".into(), 0), ("/v/A".into(), 1), ("/v/A/In".into(), 2), ("/v/B".into(), 1)]);
        assert_eq!(to(&["/v/A"]), [("/v".into(), 0), ("/v/B".into(), 1)]);
    }

    #[test]
    fn the_keys_pass_by_where_it_is() {
        let tree = folder("/v", vec![folder("/v/A", vec![]), folder("/v/B", vec![])]);
        let items = vec![PathBuf::from("/v/A/n.md")];
        let all = places(&tree, &items);
        let next = |on: Option<&str>, by| next_place(&all, &items, on.map(Path::new), by).unwrap();
        assert_eq!(next(None, 1), Path::new("/v"));
        assert_eq!(next(Some("/v"), 1), Path::new("/v/B"));
        assert_eq!(next(Some("/v/B"), 1), Path::new("/v"));
        assert_eq!(next(None, -1), Path::new("/v/B"));
    }
}
