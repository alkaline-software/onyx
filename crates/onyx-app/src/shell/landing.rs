//! The vault's page while no note is open, after emaki's home page: the
//! garden (`garden.rs`), the greeting, the container's vaults as tabs, what
//! the one showing holds (`contents.rs`), and New Folder and New Note at its
//! lower right. One column, all of it as wide, in the page's middle, and
//! one size whatever the vault holds, so nothing on it moves as a folder
//! opens or another vault is shown.
//!
//! It is the window's one page with nothing open. With no container yet,
//! or no vault in it, the same page stands with its tabs and its frame
//! empty, the frame saying what to do first and holding the button for it.
//! With any vault in the container one is always shown (`ensure_vault`).
//! The container is at the page's lower left, where it is kept a press away from
//! choosing another or making one.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_component::input::Input;
use gpui_component::tooltip::ManagedTooltipExt as _;
use gpui_component::{h_flex, v_flex, ActiveTheme as _, Icon, Sizable as _};

use super::library::{vault_badge, Badge, vault_list, vault_name};
use super::{contents, garden, greeting, page_ground, titlebar_h, Escape, NameAt, NewFolder, NewNote, Shell, FRAME, HAND_TITLE_H, SHEET_CONTEXT};
use crate::i18n::t;
use crate::note::Look;
use crate::menu::Entry;
use crate::widgets::{choice_pill, chosen, disc_pill, hover_layer, lit, mix, swallow_click, tip, Glide, Lights as _, Press, SLIDE};
use onyx_core::vault;

/// The column's width, the garden's own.
const COLUMN: f32 = 640.;
/// Between an iPhone's two buttons and the container under them.
const UNDER: f32 = 4.;
/// The least the frame stands at before the garden gives up its room.
const FRAME_LEAST: f32 = 170.;
/// In a column narrower than this the buttons show no keys, which leaves
/// the container's name its room beside them.
const KEYS_LEAST: f32 = 560.;
/// A vault's tab is at most this wide, a long name cut short.
const TAB_MOST: f32 = 180.;
/// The room at a tab's two ends, and between its mark and its name.
const TAB_PAD: f32 = 13.;
const TAB_GAP: f32 = 8.;
/// A new vault's tab while its name is written.
const TAB_NEW: f32 = 176.;
/// The room left past a tab brought into view, out from under the fade.
const REVEAL: f32 = 34.;
/// The container's menu is at least as wide as the vaults' in a sidebar of
/// the width it comes with.
const MENU_W: f32 = 252.;

/// The vaults' tabs between draws: where each stands in the row, and the
/// line under the one showing, which slides from the one before.
#[derive(Default)]
pub(crate) struct Vaults {
    places: RefCell<HashMap<PathBuf, (f32, f32)>>,
    /// Each name's width as a tab has it, measured once, at the size it was
    /// measured at.
    wide: RefCell<(f32, HashMap<String, f32>)>,
    line: RefCell<Option<(PathBuf, (f32, f32), Glide)>>,
    scroll: ScrollHandle,
    /// The tab last brought into view, and whether the new one's was.
    seen: RefCell<Option<PathBuf>>,
    seen_new: Cell<bool>,
}

impl Vaults {
    /// Where each tab stands, by sum: a name's width is measured once, and a
    /// tab out of sight need not be made to know its place. `naming` is the
    /// tab whose name is being written, and what is written.
    fn place(&self, vaults: &[PathBuf], naming: Option<(&Path, &str)>, mark: f32, words: f32, window: &Window, cx: &App) -> Vec<(f32, f32)> {
        let mut wide = self.wide.borrow_mut();
        if wide.0 != words || wide.1.len() > vaults.len() * 2 + 32 {
            *wide = (words, HashMap::new());
        }
        let mut width = |name: String| {
            *wide.1.entry(name).or_insert_with_key(|name| {
                let font = Font { weight: FontWeight::MEDIUM, ..font(cx.theme().font_family.clone()) };
                let run = TextRun { len: name.len(), font, color: gpui::black(), background_color: None, underline: None, strikethrough: None };
                (f32::from(window.text_system().shape_line(name.clone().into(), px(words), &[run], None).width()) + 1. + 2. * TAB_PAD + mark + TAB_GAP).ceil().min(TAB_MOST)
            })
        };
        let mut x = 0.;
        let placed: Vec<(f32, f32)> = vaults
            .iter()
            .map(|p| {
                let w = match naming.filter(|(of, _)| of == p) {
                    // A finger's keeps the one width, a new vault's.
                    Some(_) if cfg!(target_os = "ios") => TAB_NEW,
                    Some((_, typed)) => width(typed.to_string()),
                    None => width(vault_name(p)),
                };
                x += w;
                (x - w, w)
            })
            .collect();
        *self.places.borrow_mut() = vaults.iter().cloned().zip(placed.iter().copied()).collect();
        placed
    }

    /// The tab showing brought into view once it has been laid out, and the
    /// new one's, at the row's end, as it comes. Whether the row moved.
    fn reveal(&self, showing: Option<&Path>, new: bool) -> bool {
        let view = f32::from(self.scroll.bounds().size.width);
        let most = f32::from(self.scroll.max_offset().x);
        let at = -f32::from(self.scroll.offset().x);
        let to = if new {
            if self.seen_new.get() || view <= 0. {
                return false;
            }
            self.seen_new.set(true);
            most
        } else {
            self.seen_new.set(false);
            let Some(path) = showing.filter(|p| self.seen.borrow().as_deref() != Some(*p)) else { return false };
            let Some((x, w)) = self.places.borrow().get(path).copied().filter(|_| view > 0.) else { return false };
            self.seen.replace(Some(path.to_path_buf()));
            at.min((x - REVEAL).max(0.)).max(x + w + REVEAL - view).clamp(0., most)
        };
        if (to - at).abs() < 0.5 {
            return false;
        }
        self.scroll.set_offset(point(px(-to), px(0.)));
        true
    }

    /// The line's place and width under the vault showing, and whether it
    /// is on its way there; none before the tabs have been laid out.
    fn line(&self, showing: &Path) -> Option<(f32, f32, bool)> {
        let places = self.places.borrow();
        let to = *places.get(showing)?;
        let mut line = self.line.borrow_mut();
        let seen = |from: (f32, f32), run: &Glide, to: (f32, f32)| {
            let t = run.now();
            (from.0 + (to.0 - from.0) * t, from.1 + (to.1 - from.1) * t)
        };
        if line.as_ref().is_none_or(|(path, ..)| path != showing) {
            // Another shown: from where the line is seen.
            let from = line.as_ref().and_then(|(path, from, run)| Some(seen(*from, run, *places.get(path)?)));
            *line = Some((showing.to_path_buf(), from.unwrap_or(to), if from.is_some() { Glide::going(0., 1., SLIDE) } else { Glide::rest(1., SLIDE) }));
        }
        let (_, from, run) = line.as_ref()?;
        let (x, w) = seen(*from, run, to);
        Some((x, w, !run.done()))
    }
}

/// What the page's parts take, for a pointer, an iPad's finger and an
/// iPhone's.
struct Sizes {
    side: f32,
    title: f32,
    /// Over the greeting, under it, under the tabs and over the buttons.
    gaps: [f32; 4],
    tabs: f32,
    words: f32,
    frame: f32,
    pill: f32,
}

impl Shell {
    pub(super) fn render_no_note(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let finger = crate::widgets::in_hand();
        let s = match (finger, self.compact) {
            (true, true) => Sizes { side: 16., title: 30., gaps: [14., 8., 10., 12.], tabs: 46., words: 15., frame: 326., pill: 46. },
            (true, false) => Sizes { side: 28., title: 36., gaps: [26., 20., 12., 14.], tabs: 46., words: 15., frame: 330., pill: 46. },
            (false, _) => Sizes { side: if self.compact { 16. } else { 32. }, title: 34., gaps: [24., 16., 12., 14.], tabs: 38., words: 13., frame: 292., pill: 36. },
        };
        // In steps, so what is on the page is not moved at every width it
        // passes as the sidebar slides.
        let width = (((self.page_w - 2. * s.side) / 8.).floor() * 8.).clamp(120., COLUMN);
        let ground = if self.compact { theme.background } else { page_ground(&theme) };
        let (top, foot) = if self.compact { (4., self.foot_room() + 8.) } else { (16., 24.) };
        let view = f32::from(self.room.height) - if self.compact { f32::from(HAND_TITLE_H) - f32::from(self.foot()) } else { f32::from(titlebar_h() + FRAME) };
        let title_h = (s.title * 1.25).round();
        // On an iPhone, whose two buttons take the whole width, the container
        // has a row of its own under them, left out over the keyboard.
        let phone = finger && self.compact;
        let under = if phone && view >= 560. { s.pill - 6. + UNDER } else { 0. };
        let rest = title_h + s.gaps[1] + s.tabs + s.gaps[2] + s.gaps[3] + s.pill + under;
        let art = garden::tall(width) + s.gaps[0];
        let free = view - top - foot - rest;
        // A low window's frame is less tall, and past that the garden goes.
        let art = (free - art >= FRAME_LEAST).then_some(art);
        let frame_h = (free - art.unwrap_or(0.)).floor().clamp(90., s.frame);

        let words = greeting(&self.user_name);
        let long = self.words_w(&words, s.title, window);
        let title = (s.title * (width / long.max(1.))).min(s.title).max(16.);
        let hello = h_flex().w(px(width)).h(px(title_h)).justify_center().child(div().min_w_0().truncate().text_size(px(title)).line_height(relative(1.25)).child(self.look.styled(words, theme.foreground)));

        let frame = match self.vault.as_ref() {
            Some(v) => {
                let this = cx.entity().downgrade();
                let (menu_of, thumbs_of) = (this.clone(), this.clone());
                let square = |path: &Path| self.square(path, &theme);
                let naming = self.rename.clone().and_then(|p| self.naming_at(&p, NameAt::Page, s.words, cx).map(|f| (p, f)));
                contents::render(
                    contents::Contents {
                        tree: &v.tree,
                        assets: Some((self.library.shelves(), self.library.count())),
                        square: Some(&square as &dyn Fn(&Path) -> AnyElement),
                        turned: Some({
                            let drawn: Rc<dyn Fn(&mut Window, &mut App)> = Rc::new(move |_, cx| {
                                let _ = thumbs_of.update(cx, |s, cx| s.draw_thumbs(cx));
                            });
                            drawn
                        }),
                        width,
                        height: frame_h,
                        ground,
                        page: &self.home,
                        open: Rc::new(move |path, window, cx| {
                            let _ = this.update(cx, |s, cx| s.open_note(path, window, cx));
                        }),
                        menu: Rc::new(move |path, at, window, cx| {
                            let _ = menu_of.update(cx, |s, cx| s.home_menu(path, at, window, cx));
                        }),
                        pressed: self.pressed.as_deref().filter(|_| self.menus.open.is_some()),
                        waiting: self.fetching.as_deref(),
                        naming,
                        empty: &|| nothing_yet(&self.look, t("Folders and notes go here…"), &theme).into_any_element(),
                        // Not before the files are read: a large vault takes a moment.
                        no_assets: &|| if self.library.listed { nothing_yet(&self.look, t("Pictures and files go here…"), &theme) } else { div() }.into_any_element(),
                    },
                    &self.scrollers,
                    cx,
                )
            }
            None => contents::blank(width, frame_h, ground, Some(self.first_step(cx)), &theme),
        };
        // The two are one pair: at the column's lower right, or the whole
        // width of an iPhone's between them.
        // Before a vault there is nothing to make them in: pale, and they
        // take no press.
        let ready = self.vault.is_some();
        let button = |id: &'static str, icon: &'static str, label: &str, keys: &str| disc_pill(id, icon, label, (!finger && width >= KEYS_LEAST).then_some(keys), s.pill, ready, &theme).when(phone, |d| d.flex_1().justify_center());
        let buttons = h_flex()
            .w(px(width))
            .gap(px(8.))
            .when(!phone, |d| d.child(h_flex().flex_1().min_w_0().children(self.home_container(&s, cx))))
            .child(button("home-new-folder", "icons/folder-plus.svg", t("New Folder"), "⌘⇧N").when(ready, |d| {
                d.on_click(cx.listener(|this, _, window, cx| {
                    swallow_click(window, cx);
                    this.new_folder(&NewFolder, window, cx)
                }))
            }))
            .child(button("home-new-note", "icons/file-plus.svg", t("New Note"), "⌘N").when(ready, |d| {
                d.on_click(cx.listener(|this, _, window, cx| {
                    swallow_click(window, cx);
                    this.new_note(&NewNote, window, cx)
                }))
            }));
        v_flex()
            .size_full()
            .items_center()
            .justify_center()
            .pt(px(top))
            .pb(px(foot))
            .when(art.is_some(), |d| d.child(garden::garden(&self.home_fig, width, ground, &theme, cx.entity_id())).child(div().h(px(s.gaps[0])).flex_shrink_0()))
            .child(hello.flex_shrink_0())
            .child(div().h(px(s.gaps[1])).flex_shrink_0())
            .child(self.home_vaults(width, ground, &s, window, cx))
            .child(div().h(px(s.gaps[2])).flex_shrink_0())
            .child(frame)
            .child(div().h(px(s.gaps[3])).flex_shrink_0())
            .child(buttons.flex_shrink_0())
            .when(under > 0., |d| d.child(h_flex().w(px(width)).pt(px(UNDER)).flex_shrink_0().children(self.home_container(&s, cx))))
            .into_any_element()
    }

    /// What the frame says before a vault, and the button that does it: a
    /// container chosen or made, then a vault made in it.
    fn first_step(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let finger = crate::widgets::in_hand();
        let size = move |pill: Stateful<Div>| if finger { pill.h(px(44.)).px(px(18.)).gap(px(9.)).text_size(px(15.)) } else { pill.h(px(34.)).px(px(14.)).gap(px(8.)).text_size(px(13.)) };
        let (title, body, buttons) = if self.container().is_none() {
            let choose = size(choice_pill("first-choose", "icons/folder-open.svg", t("Choose Container…").to_string(), Press::Primary, false, &theme)).on_click(cx.listener(|this, _, window, cx| {
                swallow_click(window, cx);
                this.choose_container(window, cx)
            }));
            let obsidian = size(choice_pill("first-obsidian", "icons/crystal.svg", t("From Obsidian…").to_string(), Press::Of(super::obsidian::amethyst(cx)), false, &theme)).on_click(cx.listener(|this, _, window, cx| {
                swallow_click(window, cx);
                this.open_from_obsidian(cx)
            }));
            (t("Choose a container to start."), t("A container is a folder that keeps all your vaults together."), h_flex().flex_wrap().justify_center().gap(px(8.)).child(choose).child(obsidian))
        } else {
            let new = size(choice_pill("first-vault", "icons/plus.svg", t("New Vault…").to_string(), Press::Primary, false, &theme)).on_click(cx.listener(|this, _, window, cx| {
                swallow_click(window, cx);
                this.start_new_vault(window, cx)
            }));
            (t("Create a vault to start."), t("A vault is a folder of notes. Each one has its own tab."), h_flex().child(new))
        };
        said(&self.look, title, Some(body), &theme).child(div().h(px(6.))).child(buttons).into_any_element()
    }

    /// The container at the page's lower left, the folder the tabs' vaults
    /// are in, by where it is kept (`sys::kept_in`): iCloud, or the folder
    /// it is in. A press lists its whole path and the ways to another.
    fn home_container(&self, s: &Sizes, cx: &mut Context<Self>) -> Option<AnyElement> {
        let dir = self.container()?;
        let (kept, _) = crate::sys::kept_in(&dir);
        let theme = cx.theme().clone();
        let mark = Badge::container(&dir, &theme);
        let listed = self.menus.open.as_ref().is_some_and(|m| m.what == "container");
        let wash = theme.foreground.opacity(0.05);
        let place = self.container_at.clone();
        Some(
            h_flex()
                .id("home-container")
                .relative()
                .min_w_0()
                .h(px(s.pill - 6.))
                .px(px(10.))
                .ml(px(-2.))
                .gap(px(7.))
                .rounded(px(8.))
                .cursor_pointer()
                .text_size(px(s.words))
                .text_color(theme.muted_foreground)
                .lights_or("home-container", listed, wash, wash)
                .children(crate::widgets::press_light(8.))
                .managed_tooltip(|window, cx| tip(t("Container"), window, cx))
                .on_click(cx.listener(|this, _, window, cx| {
                    swallow_click(window, cx);
                    this.show_container_menu(cx);
                }))
                .child(canvas(move |b, _, _| place.set(b), |_, _, _, _| ()).absolute().inset_0())
                .child(mark.draw(16.))
                .child(div().min_w_0().truncate().child(kept))
                .child(Icon::default().path("icons/chevrons-up-down.svg").with_size(px(12.)).flex_shrink_0())
                .into_any_element(),
        )
    }

    /// The container's menu, rising from its name, in the order and the
    /// width of the vaults' (`show_vaults_at`): the one there is, ticked, its
    /// mark a tile as a vault's is, and where it is kept; the ways to another;
    /// and what is done with it. An iPhone and an iPad list each place there is
    /// (`sys::containers`), and Files for any other.
    fn show_container_menu(&mut self, cx: &mut Context<Self>) {
        if self.menus.open.as_ref().is_some_and(|m| m.what == "container") {
            self.menus.close(cx);
            cx.notify();
            return;
        }
        let Some(dir) = self.container() else { return };
        let theme = cx.theme().clone();
        let place = |id: String, dir: &Path, chosen: bool| {
            let shown = crate::sys::short_path(dir);
            let (parents, name) = match shown.rfind('/') {
                Some(at) => (shown[..at].to_string(), shown[at + 1..].to_string()),
                None => (String::new(), shown),
            };
            let (parents, name) = Entry::fit(&parents, &name, 26);
            Entry::Mark { id: id.into(), mark: Badge::container(dir, &theme), label: name.into(), place: parents.into(), chosen }
        };
        let b = self.container_at.get();
        let choose = Entry::choice("container", "icons/folder-open.svg", t("Choose Container…"));
        let places = crate::sys::containers();
        let entries = if places.is_empty() {
            vec![
                place("here".into(), &dir, true),
                Entry::Rule,
                choose,
                Entry::Of { id: "obsidian".into(), icon: "icons/crystal.svg", label: t("From Obsidian…").into(), color: super::obsidian::amethyst(cx) },
                Entry::Rule,
                Entry::choice("reveal", "icons/app-window.svg", t(crate::sys::REVEAL_LABEL)),
                Entry::choice("close", "icons/close.svg", t("Close Container")),
            ]
        } else {
            places.iter().enumerate().map(|(i, p)| place(format!("at-{i}"), p, *p == dir)).chain([Entry::Rule, choose]).collect()
        };
        self.menus.show_above("container", point(b.origin.x, b.origin.y - px(6.)), None, entries);
        if let Some(m) = self.menus.open.as_mut() {
            m.least = Some(px(MENU_W));
        }
        cx.notify();
    }

    /// The container's vaults as tabs, each its mark and its name, with a
    /// line in the accent under the one showing, and New Vault… at the
    /// row's end. A press shows a vault's own page, its notes left as they
    /// were behind it. A new vault's name is written in a tab of its own
    /// after the last. Past the row's width the tabs scroll sideways and
    /// fade at the side where more lies, the one showing and a new one
    /// brought into view; the plus stays where it is.
    fn home_vaults(&self, width: f32, ground: Hsla, s: &Sizes, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let state = self.home_vaults.clone();
        let view = cx.entity_id();
        let mark = if crate::widgets::in_hand() { 20. } else { 17. };
        let showing = self.vault_root().map(Path::to_path_buf);
        let container = self.container();
        let mut vaults = vault_list(container.as_deref());
        if let Some(root) = showing.as_ref().filter(|r| !vaults.contains(r)) {
            vaults.insert(0, root.clone());
        }
        // A name being written is as wide as what is written so far.
        let named = self.rename.clone().filter(|_| self.rename_at == NameAt::Vault).map(|p| (p, self.rename_input.read(cx).value().to_string()));
        let placed = state.place(&vaults, named.as_ref().map(|(p, typed)| (p.as_path(), typed.as_str())), mark, s.words, window, cx);
        let line = showing.as_deref().and_then(|p| state.line(p));
        // The tabs in sight and a little past are made, the room of the rest
        // kept at either end: a container may hold any number.
        let (from, room) = (-f32::from(state.scroll.offset().x), f32::from(state.scroll.bounds().size.width));
        let (from, to) = (from - TAB_MOST, from + if room > 0. { room } else { width } + TAB_MOST);
        let sight = placed.iter().position(|(x, w)| x + w > from).unwrap_or(0)..placed.iter().rposition(|(x, _)| *x < to).map_or(0, |ix| ix + 1);
        let end = |at: Option<&(f32, f32)>| at.map_or(0., |(x, w)| x + w);
        let before = placed.get(sight.start).map_or(0., |p| p.0);
        let after = end(placed.last()) - end(sight.end.checked_sub(1).and_then(|ix| placed.get(ix)));
        let wash = theme.foreground.opacity(0.05);
        let none = vaults.is_empty() && !self.new_vault;
        let tabs: Vec<AnyElement> = vaults
            .into_iter()
            .zip(placed)
            .skip(sight.start)
            .take(sight.len())
            .map(|(p, (_, tab_w))| {
                let on = showing.as_ref() == Some(&p);
                let name = vault_name(&p);
                let field = self.naming_at(&p, NameAt::Vault, s.words, cx);
                let (menu_p, to) = (p.clone(), p.clone());
                let light = format!("home-vault-{}", p.display());
                let (there, by) = (chosen(&light, on), lit(&light));
                h_flex()
                    .id(ElementId::Name(format!("home-vault-{}", p.display()).into()))
                    .relative()
                    .flex_shrink_0()
                    .h_full()
                    .w(px(tab_w))
                    .px(px(TAB_PAD))
                    .gap(px(TAB_GAP))
                    .cursor_pointer()
                    .text_size(px(s.words))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(mix(theme.muted_foreground, theme.foreground, there.max(by)))
                    .child(hover_layer(light))
                    .child(div().absolute().left(px(3.)).right(px(3.)).top(px(4.)).bottom(px(5.)).rounded(px(8.)).bg(wash.opacity(wash.a * by * (1. - there))).children(crate::widgets::press_light(8.)))
                    .child(div().flex_shrink_0().opacity(0.75 + 0.25 * there).child(vault_badge(&p, &name, mark, &theme, cx)))
                    .child(crate::widgets::named(div().min_w_0().when(field.is_some(), |d| d.flex_1().when(cfg!(not(target_os = "ios")), |d| d.mr(px(-crate::widgets::NAME_END)))), name, field))
                    .on_mouse_down(MouseButton::Right, cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                        swallow_click(window, cx);
                        this.show_vault_menu(menu_p.clone(), NameAt::Vault, ev.position, cx);
                    }))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        swallow_click(window, cx);
                        this.home_to_vault(to.clone(), window, cx);
                    }))
                    .into_any_element()
            })
            .collect();
        // The new one's tab: an empty mark, and the field in the name's place.
        let new = self.new_vault.then(|| {
            h_flex()
                .id("home-vault-new")
                .flex_shrink_0()
                .h_full()
                .w(px(TAB_NEW))
                .px(px(13.))
                .gap(px(8.))
                .child(div().size(px(mark)).flex_shrink_0().rounded(px(mark * 0.3)).bg(theme.muted_foreground.opacity(0.25)))
                .child(self.field_in_place("vault-field", &self.vault_input, s.words, Self::cancel_new_vault, cx))
        });
        let (reveal, shown, making) = (state.clone(), showing.clone(), self.new_vault);
        let under = line.filter(|_| !self.new_vault).map(|(x, w, moving)| div().absolute().left(px(x)).bottom_0().w(px(w)).h(px(2.)).rounded_full().bg(theme.primary).when(moving, |d| d.child(crate::widgets::next_frame())));
        let plus = if crate::widgets::in_hand() { 40. } else { 28. };
        let ready = container.is_some();
        h_flex()
            .relative()
            .flex_shrink_0()
            .w(px(width))
            .h(px(s.tabs))
            .child(div().absolute().left_0().right_0().bottom_0().h(px(1.)).bg(theme.border))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .child(
                        // The tabs are the scroller's own children, which
                        // is how it knows that they run past it.
                        h_flex()
                            .id("home-vaults")
                            .size_full()
                            .overflow_x_scroll()
                            .track_scroll(&state.scroll)
                            .child(div().flex_shrink_0().w(px(before)))
                            .children(tabs)
                            .child(div().flex_shrink_0().w(px(after)))
                            .children(new)
                            .when(none, |d| d.child(div().px(px(4.)).text_size(px(s.words)).text_color(theme.muted_foreground.opacity(0.8)).child(t("Vaults go here…"))))
                            .children(under),
                    )
                    // Over the tabs and off the line under them, which runs whole.
                    .child(div().absolute().top_0().left_0().right_0().bottom(px(2.)).child(crate::tabs::side_fade(&state.scroll, ground, true)).child(crate::tabs::side_fade(&state.scroll, ground, false)))
                    // After them, with the row's length known.
                    .child(
                        canvas(
                            move |_, _, cx| {
                                if reveal.reveal(shown.as_deref(), making) {
                                    cx.notify(view);
                                }
                            },
                            |_, _, _, _| (),
                        )
                        .absolute()
                        .size_0(),
                    ),
            )
            .child(
                div()
                    .id("home-new-vault")
                    .flex_shrink_0()
                    .ml(px(4.))
                    .size(px(plus))
                    .rounded(px(8.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .when(!ready, |d| d.opacity(0.4))
                    .when(ready, |d| {
                        d.cursor_pointer()
                            .lights("home-new-vault", wash)
                            .children(crate::widgets::press_light(8.))
                            .managed_tooltip(|window, cx| tip(t("New Vault…"), window, cx))
                            // The press takes the keyboard from the field, which
                            // puts it away: the click is then its closing.
                            .capture_any_mouse_down(cx.listener(|this, _, _, _| this.vault_pressed = this.new_vault || (cfg!(not(target_os = "ios")) && this.rename.is_some() && this.rename_at == NameAt::Vault)))
                            .on_click(cx.listener(|this, _, window, cx| {
                                swallow_click(window, cx);
                                if std::mem::take(&mut this.vault_pressed) {
                                    // A vault made is kept, by the name written so far.
                                    this.finish_rename(true, window, cx);
                                    this.cancel_new_vault(window, cx);
                                } else {
                                    this.start_new_vault(window, cx);
                                }
                            }))
                    })
                    .child(Icon::default().path("icons/plus.svg").with_size(px(if plus > 30. { 18. } else { 15. })).text_color(theme.muted_foreground)),
            )
            .into_any_element()
    }

    /// With a vault in the container one is always shown: the one shown
    /// last of those there, else the first. Asked as each frame is built,
    /// so it holds however the last one went: deleted here or in Finder,
    /// another container chosen, or the vaults come from iCloud at last.
    pub(super) fn ensure_vault(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.vault.is_some() || self.new_vault {
            return;
        }
        let vaults = vault_list(self.container().as_deref());
        let Some(first) = vaults.first() else { return };
        let ui = crate::ui_state::UiState::load();
        let root = ui.recent_vaults.iter().find(|v| vaults.contains(v)).unwrap_or(first).clone();
        self.switch_vault(root, window, cx);
    }

    /// Another vault's own page from this one's: the vault is shown, its
    /// tabs as they were left, and its page in front of them.
    pub(super) fn home_to_vault(&mut self, root: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if self.vault_root() == Some(root.as_path()) {
            self.home.go_top();
            cx.notify();
            return;
        }
        self.switch_vault(root, window, cx);
        self.show_home(window, cx);
    }

    /// How wide words set in the note's faces are at a size.
    fn words_w(&self, words: &str, size: f32, window: &mut Window) -> f32 {
        let run = TextRun { len: words.len(), font: self.look.words(), color: gpui::black(), background_color: None, underline: None, strikethrough: None };
        let runs = crate::fonts::split_cjk(words, vec![run], &self.look.cjk_family, &self.look.cjk_fallbacks);
        f32::from(window.text_system().shape_line(SharedString::from(words.to_string()), px(size), &runs, None).width()) + 2.
    }

    /// A field where a name stands, the same wherever a name is written
    /// (`widgets::name_field`, which `widgets::named` puts in its place):
    /// Esc lets it go by `cancel`; ↩ and leaving it are its own
    /// subscription. A press in it is its own.
    pub(super) fn field_in_place(&self, id: impl Into<ElementId>, input: &Entity<gpui_component::input::InputState>, size: f32, cancel: fn(&mut Self, &mut Window, &mut Context<Self>), cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let focus = input.read(cx).focus_handle(cx);
        crate::widgets::name_field(Input::new(input).on_secondary_click(Self::input_menu(input, "edit", cx)), size, theme.primary, &theme)
            .id(id.into())
            .key_context(SHEET_CONTEXT)
            .on_action(cx.listener(move |this, _: &Escape, window, cx| cancel(this, window, cx)))
            // Return ends with it, and does not go on to the list under it.
            .on_action(|_: &gpui_component::input::Enter, _, _| {})
            .track_focus(&focus)
            .cursor_text()
            .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, cx| {
                this.press_taken = true;
                cx.stop_propagation();
            }))
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .on_click(|_, window, cx| swallow_click(window, cx))
            .into_any_element()
    }

    /// The menu of a note, a folder or a file on the vault's page, the one
    /// it has in the sidebar, its name written here when it is asked.
    fn home_menu(&mut self, path: PathBuf, at: Point<Pixels>, _: &mut Window, cx: &mut Context<Self>) {
        self.menu_at = NameAt::Page;
        // A category of the assets is a folder of Onyx's own.
        if self.vault_root().is_some_and(|r| path.parent() == Some(vault::assets(r).as_path())) && !path.is_file() {
            return self.show_shelf_menu(path, at, cx);
        }
        if path.is_dir() || vault::is_note(&path) {
            self.show_entry_menu(path, at, cx);
        } else {
            self.show_asset_menu(path, at, false, cx);
        }
    }
}

/// Words in the frame's middle: what to do, or what goes there, in the
/// note's face, and a line that says what it is.
pub(crate) fn said(look: &Look, title: &str, body: Option<&str>, theme: &gpui_component::Theme) -> Div {
    let finger = crate::widgets::in_hand();
    v_flex()
        .max_w_full()
        .px(px(24.))
        .items_center()
        .text_center()
        .gap(px(8.))
        .child(div().max_w_full().text_size(px(crate::widgets::hand(if finger { 18. } else { 20. }))).line_height(relative(1.3)).child(look.styled(title.to_string(), theme.foreground)))
        .children(body.map(|b| div().max_w_full().text_size(px(if finger { 15. } else { crate::widgets::hand(13.) })).text_color(theme.muted_foreground).child(b.to_string())))
}

/// What an empty part of the frame says: what goes there.
pub(crate) fn nothing_yet(look: &Look, words: &str, theme: &gpui_component::Theme) -> Div {
    let finger = crate::widgets::in_hand();
    div().max_w_full().px(px(20.)).text_center().line_height(relative(1.35)).text_size(px(crate::widgets::hand(if finger { 17. } else { 18. }))).child(look.styled(words.to_string(), theme.muted_foreground))
}
