//! The vault's assets (`vault::assets`, the dotted folder at its top):
//! the sidebar's second card, under the notes, and a file of it shown
//! in a tab of its own beside the notes.
//!
//! The sidebar is the vault's card, after Emaki's computers
//! (`render_side_stack`): the tabs of Notes and Assets at its top, the
//! vault's band over the tree, as Emaki's computer's, and the vault's
//! switch at the foot, as Emaki's computers' (a compact window's drawer
//! has the switch and the tabs over the card and no band). The
//! assets' card lists every file of the folder
//! by its category (`shelves::Shelf`), the folder it stands in there, each a row that opens and shuts
//! over its files, all shut to begin with, a row each: a picture's with its small
//! square in the icon's place, on a taller row. After the types come the
//! files nothing uses. A press opens the file in a
//! tab (`open_asset`), drawn as a note is wherever it reads as markdown,
//! and as itself where it is a picture, a PDF, a video or a sound.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_component::scroll::ScrollableElement as _;
use gpui_component::tooltip::ManagedTooltipExt as _;
use gpui_component::{h_flex, v_flex, ActiveTheme as _, Icon, Sizable as _};

use onyx_core::preview::{self, FileType};
use onyx_core::shelves::Shelf;
use onyx_core::vault;

use super::{edge_fade, page_ground, tree_row_h, Shell, Tab, ROW_BREATH};
use crate::widgets::hand;
use crate::editor::{AssetDrag, Editor, Mode, Seen, Viewing};
use crate::embed::{Embed, TabAsk};
use crate::i18n::t;
use crate::menu::Entry;
use crate::widgets::{small_pill, swallow_click, Press, FOLD_ANIM};

/// A picture's row: taller than a file's, so its small square is large
/// enough to tell one picture from another.
pub(crate) const PICTURE_ROW_H: f32 = 47.;
const THUMB: f32 = 34.;
/// The pixels a square is drawn from: three times its size, for a Retina screen and a little more.
const THUMB_PX: u32 = 102;
/// How long the player waits to show: the page's fade, which the
/// system's view, drawn over the window, cannot take part in.
const PLAYER_WAIT: std::time::Duration = std::time::Duration::from_millis(200);
/// The room an asset keeps from the page's edges.
const ASSET_PAD: f32 = 24.;

/// Which card the sidebar has open.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub(crate) enum SideView {
    #[default]
    Notes,
    Assets,
}

impl SideView {
    pub(crate) fn key(self) -> &'static str {
        match self {
            SideView::Notes => "notes",
            SideView::Assets => "assets",
        }
    }

    pub(crate) fn from_key(key: &str) -> Self {
        if key == "assets" { SideView::Assets } else { SideView::Notes }
    }
}

/// The assets as the card lists them, read off the main thread whenever
/// the folder changes, and each picture's small square once it is drawn.
#[derive(Default)]
pub(crate) struct Library {
    /// The vault they are of.
    root: PathBuf,
    files: Vec<(PathBuf, FileType)>,
    /// The same in their categories, put there as they are read (`set`), not
    /// at each frame that lists them.
    shelves: Vec<(Shelf, Vec<(PathBuf, FileType)>)>,
    /// They have been read: none is none, and not none yet.
    pub listed: bool,
    /// The categories open in the card.
    pub folds: Folds,
    /// Files to be brought in sight once the list has them.
    pub want: Vec<PathBuf>,
    /// A picture's square: `None` while it is being drawn or could not be.
    pub thumbs: HashMap<PathBuf, Option<Arc<RenderImage>>>,
    pub scroll: ScrollHandle,
    /// An SVG's square, drawn by the card and let go of with the vault's
    /// assets, not kept by gpui (`pictures.rs`).
    pub kept: Option<Entity<crate::pictures::Kept>>,
    /// An older `.assets` being moved into `.onyx/assets` (`gather_assets`).
    pub gathering: bool,
}

/// A category's name in the list.
pub(crate) fn shelf_title(shelf: Shelf) -> &'static str {
    match shelf {
        Shelf::Of(of) => type_title(of),
        Shelf::Unused => t("Unused"),
    }
}

/// Its icon: a type's in color, the unused ones' in the muted ink.
pub(crate) fn shelf_icon(shelf: Shelf, dark: bool, size: f32, theme: &gpui_component::Theme) -> AnyElement {
    match shelf {
        Shelf::Of(of) => crate::file_icons::of_type(of, dark, size).size(px(size)).flex_shrink_0().into_any_element(),
        Shelf::Unused => Icon::default().path("icons/link-off.svg").with_size(px(size)).flex_shrink_0().text_color(theme.muted_foreground).into_any_element(),
    }
}

/// The categories there are and their files, in the order they are listed.
pub(crate) type Listed<'a> = &'a [(Shelf, Vec<(PathBuf, FileType)>)];

impl Library {
    /// Where a file is listed: the folder it stands in.
    pub fn shelf(&self, path: &Path) -> Shelf {
        Shelf::of(&self.root, path)
    }

    /// The categories there are, each with its files: by type where they are
    /// of several, and then by name.
    pub fn shelves(&self) -> Listed<'_> {
        &self.shelves
    }

    /// How many files there are.
    pub fn count(&self) -> usize {
        self.files.len()
    }

    /// The files there are now.
    fn set(&mut self, files: Vec<(PathBuf, FileType)>) {
        let mut found: HashMap<Shelf, Vec<(PathBuf, FileType)>> = HashMap::new();
        for (p, of) in &files {
            found.entry(self.shelf(p)).or_default().push((p.clone(), *of));
        }
        self.files = files;
        self.shelves = Shelf::all()
            .filter_map(|shelf| {
                let mut files = found.remove(&shelf)?;
                files.sort_by_key(|(_, of)| FileType::ALL.iter().position(|o| o == of));
                Some((shelf, files))
            })
            .collect();
    }
}

/// The categories of each vault's assets pressed in a list of them, whether
/// each is open, and since when. One never pressed is shut. The Assets card
/// and the vault's page have one each.
#[derive(Default)]
pub(crate) struct Folds(RefCell<HashMap<(PathBuf, Shelf), (bool, Instant)>>);

impl Folds {
    /// A category opened, or shut.
    pub fn turn(&self, vault: &Path, of: Shelf) {
        let mut all = self.0.borrow_mut();
        let at = all.entry((vault.to_path_buf(), of)).or_insert((false, Instant::now()));
        *at = (!at.0, Instant::now());
    }

    /// A category open at once, with no fold drawn.
    fn open(&self, vault: &Path, of: Shelf) {
        let then = Instant::now().checked_sub(FOLD_ANIM * 2).unwrap_or_else(Instant::now);
        self.0.borrow_mut().entry((vault.to_path_buf(), of)).and_modify(|at| at.0 = true).or_insert((true, then));
    }

    /// Whether a category is open, and how much of its files shows: 1 open, 0
    /// shut, between the two on its way.
    pub fn at(&self, vault: &Path, of: Shelf) -> (bool, f32) {
        let Some((open, since)) = self.0.borrow().get(&(vault.to_path_buf(), of)).copied() else { return (false, 0.) };
        let t = ease_out_quint()((since.elapsed().as_secs_f32() / FOLD_ANIM.as_secs_f32()).min(1.));
        (open, if open { t } else { 1. - t })
    }
}

/// What a tab of an asset holds besides its editor.
pub(crate) struct Asset {
    body: Body,
    /// When it was opened: the player waits for the page's fade.
    opened: Instant,
    /// What its frame asks of the window, heard.
    _sub: Option<Subscription>,
}

impl Asset {
    /// Whether the tab's editor draws it, as a note's page does.
    pub(crate) fn reads_as_words(&self) -> bool {
        matches!(self.body, Body::Words)
    }

    /// Its file renamed or moved: the frame follows.
    pub(crate) fn moved_to(&self, to: PathBuf, cx: &mut App) {
        if let Body::Frame(frame) = &self.body {
            frame.update(cx, |m, cx| m.moved_to(to, cx));
        }
    }
}

enum Body {
    /// Still being read off the main thread.
    Reading,
    /// Read as markdown, in the tab's editor.
    Words,
    /// A picture or a PDF, in the frame a note shows it in, with its bar
    /// over it (`embed.rs`, `Embed::for_tab`): the bar's zoom, View or the
    /// sidebar, and the file's menu.
    Frame(Entity<Embed>),
    /// A video or a sound in the system's player.
    Play(crate::media::Player),
    /// What is not drawn here, and why, in the window's words.
    Not(String),
}

/// Pixels in RGBA as the window paints them: gpui's images are BGRA.
fn render_image(width: u32, height: u32, mut rgba: Vec<u8>) -> Option<Arc<RenderImage>> {
    for px in rgba.chunks_exact_mut(4) {
        px.swap(0, 2);
    }
    let buffer = image::RgbaImage::from_raw(width, height, rgba)?;
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(buffer)])))
}

/// A picture's small square, cut from its middle, drawn off the window's
/// thread: read no larger than its shorter side needs to fill the square
/// (`sys::picture_at_most`), never whole.
fn thumb(path: &Path) -> Option<Arc<RenderImage>> {
    let most = crate::sys::picture_size(path).map_or(THUMB_PX * 4, |(w, h)| {
        let (long, short) = (w.max(h) as f32, w.min(h).max(1) as f32);
        ((THUMB_PX as f32 * long / short).ceil() as u32).clamp(THUMB_PX, THUMB_PX * 16)
    });
    let (w, h, rgba) = crate::sys::picture_at_most(path, most)?;
    let picture = image::DynamicImage::ImageRgba8(image::RgbaImage::from_raw(w, h, rgba)?);
    let side = picture.width().min(picture.height());
    let square = picture.crop_imm((picture.width() - side) / 2, (picture.height() - side) / 2, side, side);
    let small = square.thumbnail(THUMB_PX, THUMB_PX).into_rgba8();
    let (w, h) = small.dimensions();
    render_image(w, h, small.into_raw())
}

fn is_svg(path: &Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case("svg"))
}

fn name_of(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()
}

/// A type's name over its files. A format's own name is the same in every
/// language.
fn type_title(of: FileType) -> &'static str {
    match of {
        FileType::Picture => t("Pictures"),
        FileType::Pdf => "PDF",
        FileType::Word => "Word",
        FileType::PowerPoint => "PowerPoint",
        FileType::Table => t("Tables"),
        FileType::Markdown => "Markdown",
        FileType::Text => t("Plain Text"),
        FileType::Ebook => t("E-books"),
        FileType::Html => "HTML",
        FileType::Code => t("Code"),
        FileType::Audio => t("Audio"),
        FileType::Video => t("Video"),
        FileType::Archive => t("Archives"),
        FileType::Other => t("Other"),
    }
}

/// Something that fades in the first time it is drawn under this id: a
/// square or a page that has just been drawn.
fn fade_keyed(id: String, el: impl IntoElement) -> impl IntoElement {
    div().size_full().child(el).with_animation(ElementId::Name(id.into()), Animation::new(std::time::Duration::from_millis(220)).with_easing(ease_out_quint()), |d, t| d.opacity(t))
}

impl Shell {
    /// A tab's name: a note's without its extension, as the tree has it;
    /// any other file's whole, so a PDF and a picture of one name differ.
    pub(crate) fn tab_title(path: &Path) -> String {
        if vault::is_note(path) { vault::title(path) } else { name_of(path) }
    }

    /// Whether a path is a file of the vault's assets.
    pub(crate) fn is_asset(&self, path: &Path) -> bool {
        self.vault_root().is_some_and(|r| path.starts_with(vault::assets(r))) && !path.is_dir()
    }

    // -- the list -----------------------------------------------------------

    /// The assets read again, off the main thread; the squares of
    /// pictures still there are kept.
    pub(crate) fn reread_assets(&mut self, cx: &mut Context<Self>) {
        if self.library.kept.is_none() {
            self.library.kept = Some(crate::pictures::Kept::new(cx));
        }
        let Some(root) = self.vault_root().map(Path::to_path_buf) else {
            self.library.set(Vec::new());
            return;
        };
        self.library.root = root.clone();
        let task = cx.background_spawn(async move {
            vault::asset_files(&root)
                .into_iter()
                .map(|p| {
                    let of = FileType::of(&p);
                    (p, of)
                })
                .collect::<Vec<_>>()
        });
        cx.spawn(async move |this, cx| {
            let files = task.await;
            let _ = this.update(cx, |s, cx| {
                let here: HashSet<&Path> = files.iter().map(|(f, _)| f.as_path()).collect();
                s.library.thumbs.retain(|p, _| here.contains(p.as_path()));
                s.library.set(files);
                s.library.listed = true;
                s.taken_up(cx);
                s.assets_wanted(cx);
                s.draw_thumbs(cx);
                cx.notify();
            });
        })
        .detach();
    }

    /// A file put in a note from among the unused goes back to its type's
    /// folder as the link is written (`vault::copy_asset`), in the editor,
    /// which knows no tabs: its own tab, where it has one, follows it here.
    fn taken_up(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.vault_root() else { return };
        let moves: Vec<(PathBuf, PathBuf)> = self
            .tabs
            .iter()
            .filter(|t| t.asset.is_some() && t.path.parent() == Some(Shelf::Unused.dir(root).as_path()) && !t.path.exists())
            .filter_map(|t| Some((t.path.clone(), Shelf::of_type(&t.path).dir(root).join(t.path.file_name()?))))
            .filter(|(_, to)| to.is_file())
            .collect();
        if moves.is_empty() {
            return;
        }
        let Some(window) = cx.try_global::<crate::MainShell>().map(|m| m.1) else { return };
        cx.spawn(async move |this, cx| {
            let _ = window.update(cx, |_, window, cx| this.update(cx, |s, cx| s.follow_moves(&moves, window, cx)));
        })
        .detach();
    }

    /// Assets moved or renamed stay in the list at their new places until it
    /// is read again, with their squares; and where the file chosen went to
    /// another category while its own was open, that one opens.
    pub(crate) fn assets_moved(&mut self, moves: &[(PathBuf, PathBuf)]) {
        let root = self.library.root.clone();
        let gone: HashMap<&Path, &Path> = moves.iter().filter(|(from, _)| from.starts_with(vault::assets(&root))).map(|(from, to)| (from.as_path(), to.as_path())).collect();
        let mut files = std::mem::take(&mut self.library.files);
        for (from, _) in &mut files {
            let Some(to) = gone.get(from.as_path()).map(|to| to.to_path_buf()) else { continue };
            let from = std::mem::replace(from, to.clone());
            let (was, is) = (self.library.shelf(&from), self.library.shelf(&to));
            if let Some(square) = self.library.thumbs.remove(&from) {
                self.library.thumbs.insert(to.clone(), square);
            }
            if was != is && self.library.folds.at(&root, was).0 && self.choice.marked.iter().any(|m| *m == to) {
                self.library.folds.open(&root, is);
            }
        }
        self.library.set(files);
        for p in self.library.want.iter_mut().chain(self.notice.iter_mut().flat_map(|n| n.seen.iter_mut())) {
            *p = vault::moved_path(p, moves);
        }
    }

    /// The files asked for (`show_in_assets`) in sight: their types open,
    /// the first of them in view, and one alone chosen.
    fn assets_wanted(&mut self, cx: &mut Context<Self>) {
        let want: Vec<PathBuf> = std::mem::take(&mut self.library.want).into_iter().filter(|w| self.library.files.iter().any(|(p, _)| p == w)).collect();
        let Some(root) = self.vault_root().map(Path::to_path_buf).filter(|_| !want.is_empty()) else { return };
        for (p, _) in &self.library.files {
            if want.contains(p) {
                self.library.folds.open(&root, self.library.shelf(p));
            }
        }
        let mut y = super::LIST_TOP;
        let mut first = None;
        for (shelf, files) in self.library.shelves() {
            let shelf = *shelf;
            y += tree_row_h();
            if !self.library.folds.at(&root, shelf).0 {
                continue;
            }
            for (p, of) in files {
                if want.iter().any(|w| w == p) {
                    first.get_or_insert(y);
                }
                y += if *of == FileType::Picture { PICTURE_ROW_H } else { tree_row_h() };
            }
        }
        if let Some(at) = first {
            self.library.scroll.set_offset(point(px(0.), px(-(at - tree_row_h() * 2.).max(0.))));
        }
        match want.as_slice() {
            [one] => self.choose(one, cx),
            _ => self.choice.marked = want,
        }
    }

    /// Each picture's square not drawn yet, drawn off the main thread, two
    /// at a time (`layout::DECODING`), and only while the Assets card or the
    /// vault's page is open with its pictures: a vault opened on its notes
    /// reads none.
    pub(crate) fn draw_thumbs(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.vault_root() else { return };
        let out = |shelf: Shelf| (self.side_view == SideView::Assets && self.library.folds.at(root, shelf).0) || self.home.shows(root, shelf);
        let wanted: Vec<PathBuf> = self.library.files.iter().filter(|(p, k)| *k == FileType::Picture && !is_svg(p) && !self.library.thumbs.contains_key(p) && out(self.library.shelf(p))).map(|(p, _)| p.clone()).collect();
        for path in wanted {
            self.library.thumbs.insert(path.clone(), None);
            let task = cx.background_spawn({
                let path = path.clone();
                async move {
                    let _turn = crate::layout::DECODING.acquire().await;
                    thumb(&path)
                }
            });
            cx.spawn(async move |this, cx| {
                let drawn = task.await;
                let _ = this.update(cx, |s, cx| {
                    if s.library.thumbs.contains_key(&path) {
                        s.library.thumbs.insert(path, drawn);
                        cx.notify();
                    }
                });
            })
            .detach();
        }
    }

    /// A vault's `.assets` from before they went into `.onyx/assets`
    /// moved there, with every link to them, off the window's thread
    /// (`vault::gather_assets`): as the vault opens, and whenever something
    /// comes into `.assets` again from an older Onyx elsewhere. The notes
    /// it writes come back through the watcher as any change on the disk.
    pub(crate) fn gather_assets(&mut self, cx: &mut Context<Self>) {
        let Some(root) = self.vault_root().map(Path::to_path_buf) else { return };
        if self.library.gathering || !root.join(vault::OLD_ASSETS).is_dir() {
            return;
        }
        self.library.gathering = true;
        let task = cx.background_spawn({
            let root = root.clone();
            async move { vault::gather_assets(&root) }
        });
        cx.spawn(async move |this, cx| {
            let done = task.await;
            let _ = this.update(cx, |s, cx| {
                s.library.gathering = false;
                if let Err(e) = done {
                    s.say(crate::i18n::tf("The assets could not be moved into .onyx: {why}", &[("why", &e)]), cx);
                }
                s.reread_assets(cx);
            });
        })
        .detach();
    }

    /// Whether a change on the disk is one in the assets folder.
    pub(crate) fn assets_changed(root: &Path, paths: &[PathBuf]) -> bool {
        let assets = vault::assets(root);
        paths.iter().any(|p| p.starts_with(&assets) && p != &assets.join(".DS_Store"))
    }

    pub(crate) fn set_side_view(&mut self, view: SideView, window: &mut Window, cx: &mut Context<Self>) {
        if self.side_view != view {
            self.side_moved = Some((self.side_view, Instant::now()));
            self.side_view = view;
            if view == SideView::Assets {
                self.reread_assets(cx);
            }
            self.save_ui(window);
            cx.notify();
        }
    }

    // -- the stack ----------------------------------------------------------

    /// The vault's card, and under it the vault's switch, which lists the
    /// vaults (`render_vault_block`). The card's head is the vault's band
    /// (`render_vault_root`), and under it a row: Notes and Assets as
    /// words with their icons, a line in the accent under the one open
    /// that slides to the other at a press, and at the row's right New
    /// Note and New Folder at the vault's top (`band_tool`), in the
    /// columns a folder's own stand in under the pointer. Those two are
    /// the notes': over Assets they stand pale and take nothing, as
    /// Collapse All Folders does with no folder open. Each tab is as wide
    /// as its words in their open weight (`side_tab_w`), so a press moves
    /// nothing. The card's content fades in under the row. A compact
    /// window has no band: the tabs are on a track of their own over the
    /// card, its tools at the drawer's foot.
    ///
    /// Each motion is placed by the time since the press (`side_moved`)
    /// on a box with no id (`docs/design.md`, A motion keeps no id).
    pub(crate) fn render_side_stack(&self, content: Div, ground: Hsla, theme: &gpui_component::Theme, cx: &mut Context<Self>) -> AnyElement {
        let moved = self.side_moved.filter(|(_, at)| at.elapsed() < FOLD_ANIM);
        // How far the change has come, eased, while it runs.
        let run = moved.map(|(_, at)| ease_out_quint()(at.elapsed().as_secs_f32() / FOLD_ANIM.as_secs_f32()));
        let notes = self.side_view == SideView::Notes;
        // Where a view's value stands now: at the open one's, or on its
        // way there from the other's.
        let now = |of: &dyn Fn(SideView) -> f32| match (moved, run) {
            (Some((from, _)), Some(k)) => of(from) + (of(self.side_view) - of(from)) * k,
            _ => of(self.side_view),
        };
        // Beside New Note and New Folder the tabs have so much room, and where
        // their icons do not fit in it, as in a long language under a finger,
        // they are the words alone.
        const GAP: f32 = 14.;
        let finger = crate::widgets::in_hand();
        let ends = if finger { (12., 12.) } else { (SIDE_LEAD, SIDE_LEAD) };
        // On a Mac the icon is centered in the sidebar's column.
        let col = if finger { 15. } else { SIDE_COL };
        let tools_gap = if crate::glass::on() || !finger { SIDE_GAP } else { 2. };
        let (wn, wa) = self.side_tab_w.get();
        let room = f32::from(self.sidebar_w) - 18. - ends.0 - ends.1 - 2. * band_tool_w() - tools_gap - SIDE_GAP;
        let icons = 2. * (col + SIDE_GAP) + wn.ceil() + wa.ceil() + GAP <= room;
        let tab = |view: SideView, w: Option<f32>| {
            let (name, icon) = if view == SideView::Notes { (t("Notes"), "icons/file-text.svg") } else { (t("Assets"), "icons/image.svg") };
            let open = view == self.side_view;
            let ink = if open { theme.foreground } else { theme.muted_foreground };
            let hover = theme.foreground;
            h_flex()
                .id(ElementId::Name(format!("side-tab-{}", view.key()).into()))
                .map(|d| match w {
                    Some(w) => d.w(px(w)).flex_shrink_0(),
                    None => d.flex_1().min_w_0(),
                })
                .h_full()
                .when(w.is_none(), |d| d.justify_center())
                .items_center()
                .gap(px(if w.is_some() { SIDE_GAP } else { hand(5.) }))
                .text_size(px(hand(12.)))
                .font_weight(if open { FontWeight::SEMIBOLD } else { FontWeight::MEDIUM })
                .text_color(ink)
                .when(!open, |d| d.cursor_pointer().hover(move |s| s.text_color(hover)))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |this, _, window, cx| {
                    swallow_click(window, cx);
                    this.set_side_view(view, window, cx);
                }))
                .child(match w {
                    Some(_) if !icons => div().w(px(0.)).mr(px(-SIDE_GAP)).into_any_element(),
                    Some(_) => div().w(px(col)).flex_shrink_0().flex().justify_center().child(Icon::default().path(icon).with_size(px(13.))).into_any_element(),
                    None => Icon::default().path(icon).with_size(px(hand(13.))).into_any_element(),
                })
                .child(div().min_w_0().truncate().child(name))
        };
        // The content fades up from a little under itself as it comes.
        let content = content.flex_1().min_h_0().when_some(run, |d, k| d.opacity(0.35 + 0.65 * k));
        let compact = self.is_compact();
        let card = v_flex().relative().mx(px(8.)).mt(px(if compact { 0. } else { 8. })).mb(px(8.)).flex_1().min_h_0().rounded(px(10.)).border_1().border_color(theme.foreground.opacity(0.1)).bg(ground).overflow_hidden().when(run.is_some(), |d| d.child(crate::widgets::next_frame()));
        // In a compact window, held in a hand, the drawer reads from its
        // top as what is shown: the vault's block, which names the vault
        // and lists the others, the two tabs on a track of their own with
        // a plate under the one open, and the card, the tree alone; the
        // tools are under it, by the thumb.
        if compact {
            let track_bg = if theme.mode.is_dark() { theme.foreground.opacity(0.035) } else { theme.foreground.opacity(0.05) };
            let left = now(&|v| if v == SideView::Notes { 0. } else { 0.5 });
            let plate = div().absolute().top_0().bottom_0().left(relative(left)).w(relative(0.5)).rounded_full().bg(theme.foreground.opacity(0.1));
            let pills = div().relative().h(px(hand(24.))).child(plate).child(h_flex().size_full().child(tab(SideView::Notes, None)).child(tab(SideView::Assets, None)));
            let band = div().flex_shrink_0().mx(px(8.)).mb(px(8.)).p(px(4.)).rounded_full().bg(track_bg).border_1().border_color(theme.foreground.opacity(0.1)).child(pills);
            let block = self.render_vault_block(ground, theme, cx);
            return v_flex().flex_1().min_h_0().children(block).child(band).child(card.child(content).children(self.render_files_over(theme))).child(self.render_side_tools(theme, cx)).into_any_element();
        }
        // The tabs: each its icon in the sidebar's column and its word
        // after it, as a row has them; the line under the open one from
        // its icon's edge to its word's end.
        let step = if icons { col + SIDE_GAP } else { 0. };
        let (tn, ta) = (step + wn.ceil(), step + wa.ceil());
        let blank = if icons { (col - 13.) / 2. } else { 0. };
        let line_x = now(&|v| if v == SideView::Notes { blank } else { tn + GAP + blank });
        let line_w = now(&|v| if v == SideView::Notes { tn - blank } else { ta - blank });
        let tabs = h_flex()
            .relative()
            .flex_shrink_0()
            .h_full()
            .gap(px(GAP))
            .child(tab(SideView::Notes, Some(tn)))
            .child(tab(SideView::Assets, Some(ta)))
            .child(div().absolute().bottom_0().left(px(line_x)).w(px(line_w)).h(px(2.)).rounded(px(1.)).bg(theme.primary));
        // New Note and New Folder at the vault's top, the notes' own.
        let root = self.vault_root().map(Path::to_path_buf);
        let note = band_tool("side-new-note", "icons/file-plus.svg", t("New Note").into(), notes, theme);
        let folder = band_tool("side-new-folder", "icons/folder-plus.svg", t("New Folder").into(), notes, theme);
        let (note, folder) = match root.filter(|_| notes) {
            Some(root) => {
                let r = root.clone();
                (
                    note.on_click(cx.listener(move |this, _, window, cx| {
                        swallow_click(window, cx);
                        this.new_note_in(r.clone(), window, cx);
                    })),
                    folder.on_click(cx.listener(move |this, _, window, cx| {
                        swallow_click(window, cx);
                        this.new_folder_in(root.clone(), window, cx);
                    })),
                )
            }
            None => (note, folder),
        };
        let tools = h_flex().flex_shrink_0().gap(px(tools_gap)).child(note).child(folder);
        // The row, its hairline the card's edge, the open tab's line on it.
        let row = h_flex()
            .relative()
            .flex_shrink_0()
            .h(px(hand(36.)))
            // The Notes icon in the first column, the tools in the last two.
            .pl(px(ends.0 + if icons { 0. } else { (col - 13.) / 2. }))
            .pr(px(ends.1))
            .items_center()
            .child(div().absolute().left_0().right_0().bottom_0().h(px(1.)).bg(theme.foreground.opacity(0.1)))
            .child(tabs)
            .child(div().flex_1())
            .child(tools);
        let head = self.render_vault_root(theme, cx);
        let block = self.render_vault_block(ground, theme, cx);
        v_flex().flex_1().min_h_0().child(card.children(head).child(row).child(content).children(self.render_files_over(theme))).children(block).into_any_element()
    }

    /// The tools at the foot of a compact window's sidebar, where the
    /// Mac has them on the vault's row, which a compact window leaves
    /// out, and its title row: New Note and
    /// New Folder at the vault's top, Collapse All Folders, and Search.
    /// Each is a finger's size, spread across the drawer. The first three
    /// are the notes': over Assets they stand pale and take nothing, as the
    /// Mac's do on the tabs' row.
    fn render_side_tools(&self, theme: &gpui_component::Theme, cx: &mut Context<Self>) -> AnyElement {
        let root = self.vault_root().map(Path::to_path_buf);
        let (lit, wash, muted) = (theme.foreground, theme.foreground.opacity(0.1), theme.muted_foreground);
        // Each on the system's glass where there is glass; a tool that
        // acts on nothing now (`quiet`) stands pale and answers no press.
        let tool = |id: &'static str, icon: &'static str, quiet: bool| {
            let d = div()
                .id(id)
                .size(px(44.))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .text_color(muted)
                .when(!quiet, |d| d.cursor_pointer().hover(move |s| s.bg(wash).text_color(lit)).children(crate::widgets::press_light(999.)).active(move |s| s.bg(wash).text_color(lit)))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .when(quiet && !crate::glass::on(), |d| d.opacity(0.35));
            crate::widgets::glass_button(d, id, icon, 22., if quiet { muted.opacity(0.35) } else { muted }, None, theme.mode.is_dark())
        };
        let notes = self.side_view == SideView::Notes;
        let root = root.filter(|_| notes);
        h_flex()
            .flex_shrink_0()
            .mx(px(8.))
            .mb(px(6.))
            .justify_around()
            .items_center()
            .child(tool("side-tool-note", "icons/file-plus.svg", !notes).on_click(cx.listener({
                let root = root.clone();
                move |this, _, window, cx| {
                    swallow_click(window, cx);
                    if let Some(root) = root.clone() {
                        this.new_note_in(root, window, cx);
                    }
                }
            })))
            .child(tool("side-tool-folder", "icons/folder-plus.svg", !notes).on_click(cx.listener({
                let root = root.clone();
                move |this, _, window, cx| {
                    swallow_click(window, cx);
                    if let Some(root) = root.clone() {
                        this.new_folder_in(root, window, cx);
                    }
                }
            })))
            // The assets' list has no folders to fold.
            .child(tool("side-tool-collapse", "icons/fold.svg", !notes).on_click(cx.listener(move |this, _, window, cx| {
                swallow_click(window, cx);
                if notes {
                    this.collapse_all(window, cx);
                }
            })))
            .child(tool("side-tool-search", "icons/search.svg", false).on_click(cx.listener(|this, _, window, cx| {
                swallow_click(window, cx);
                this.open_search(window, cx)
            })))
            .into_any_element()
    }

    /// The vault under its card (`vault_switch`, as the menu bar note has
    /// it at its tree's foot), on the card's own `ground`: a press lists
    /// the vaults over it, as wide as it
    /// (`show_vaults_at`), and a press while they show puts them away; a
    /// compact window has it at the drawer's top, over the tabs, and its
    /// list drops from it; a
    /// right click gives the vault's menu (Rename, Icon and Color…, Reveal
    /// in Finder); a row let go on it goes to the vault's top.
    pub(crate) fn render_vault_block(&self, ground: Hsla, theme: &gpui_component::Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let root = self.vault_root()?.to_path_buf();
        let name = self.vault.as_ref().map(|v| v.tree.name.clone()).unwrap_or_default();
        let listed = self.menus.open.as_ref().is_some_and(|m| m.what == "vaults");
        let place = self.vaults_at.clone();
        let wash = theme.primary.opacity(0.22);
        let field = self.naming_at(&root, super::NameAt::Switch, hand(12.5), cx);
        let block = vault_switch("vault-block", &root, &name, field, ground, listed, theme, cx);
        let compact = self.is_compact();
        Some(
            block
                .mx(px(8.))
                .mb(px(8.))
                .when(compact, |d| d.mt(px(8.)))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(|this, _, window, cx| {
                    swallow_click(window, cx);
                    if this.menus.open.as_ref().is_some_and(|m| m.what == "vaults") {
                        this.menus.close(cx);
                        cx.notify();
                        return;
                    }
                    let b = this.vaults_at.get();
                    if this.is_compact() {
                        return this.show_vaults_at(point(b.origin.x, b.bottom() + px(6.)), Some(b.size.width), false, cx);
                    }
                    this.show_vaults_at(point(b.origin.x, b.origin.y - px(6.)), Some(b.size.width), true, cx);
                }))
                .on_mouse_down(MouseButton::Right, cx.listener(|this, ev: &MouseDownEvent, window, cx| {
                    swallow_click(window, cx);
                    if let Some(root) = this.vault_root().map(Path::to_path_buf) {
                        this.show_vault_menu(root, super::NameAt::Switch, ev.position, cx);
                    }
                }))
                .drag_over::<super::TreeDrag>(move |style, _, _, _| style.bg(wash))
                .on_drop(cx.listener(move |this, drag: &super::TreeDrag, window, cx| {
                    cx.stop_propagation();
                    this.tree_drop(drag, root.clone(), window, cx)
                }))
                // Where the list drops from: the block as it was last drawn.
                .child(canvas(move |b, _, _| place.set(b), |_, _, _, _| ()).absolute().top_0().left_0().size_full())
                .into_any_element(),
        )
    }

    /// The vault at the head of its card (`vault_root_row`), a band with
    /// its line under it (`band_line`), over the pills of Notes and
    /// Assets, with Collapse All Folders at its right (`collapse_tool`),
    /// pale while no folder is open. A right click gives the vault's menu;
    /// a row let go on it goes to the vault's top. A compact window has no
    /// such row: its drawer names the vault on the block at its top.
    pub(crate) fn render_vault_root(&self, theme: &gpui_component::Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let root = self.vault_root()?.to_path_buf();
        let name = self.vault.as_ref().map(|v| v.tree.name.clone()).unwrap_or_default();
        let wash = theme.primary.opacity(0.22);
        // Over Assets, whose list has no folders, there is none to fold.
        let any_open = self.side_view == SideView::Notes && self.vault.as_ref().is_some_and(|v| v.unfolded.iter().any(|p| *p != v.root && v.tree.holds(p)));
        let collapse = collapse_tool("side-collapse", any_open, theme).when(any_open, |d| {
            d.on_click(cx.listener(|this, _, window, cx| {
                swallow_click(window, cx);
                this.collapse_all(window, cx);
            }))
        });
        let line = band_line(&root, theme, cx);
        let field = self.naming_at(&root, super::NameAt::Band, hand(12.5), cx);
        let band = vault_root_row("side-vault-root", &root, &name, field, theme, cx)
                // The mark in the first column, the tool in the last
                // (`SIDE_LEAD`).
                .pl(px(if crate::widgets::in_hand() { 13. } else { SIDE_LEAD }))
                .pr(px(if crate::widgets::in_hand() { 12. } else { SIDE_LEAD }))
                // At the card's head: round at its corners, inside its edge.
                .rounded_t(px(9.))
                .on_mouse_down(MouseButton::Right, cx.listener(|this, ev: &MouseDownEvent, window, cx| {
                    swallow_click(window, cx);
                    if let Some(root) = this.vault_root().map(Path::to_path_buf) {
                        this.show_vault_menu(root, super::NameAt::Band, ev.position, cx);
                    }
                }))
                .drag_over::<super::TreeDrag>(move |style, _, _, _| style.bg(wash))
                .on_drop(cx.listener(move |this, drag: &super::TreeDrag, window, cx| {
                    cx.stop_propagation();
                    this.tree_drop(drag, root.clone(), window, cx)
                }))
                .child(collapse);
        Some(v_flex().flex_shrink_0().child(band).child(line).into_any_element())
    }

    /// The vaults' list (`vault_list`), each with its mark, the open one
    /// ticked; then New
    /// Vault…, made in the container, and Choose Container….
    pub(crate) fn show_vaults_at(&mut self, at: Point<Pixels>, width: Option<Pixels>, above: bool, cx: &mut Context<Self>) {
        let open = self.vault_root().map(Path::to_path_buf);
        let theme = cx.theme().clone();
        let mut entries: Vec<Entry> = vault_list(self.container().as_deref())
            .into_iter()
            .map(|p| {
                let chosen = open.as_ref() == Some(&p);
                Entry::Mark { id: p.to_string_lossy().to_string().into(), mark: Badge::of(&p, &vault_name(&p), &theme, cx), label: vault_name(&p).into(), place: "".into(), chosen }
            })
            .collect();
        if !entries.is_empty() {
            entries.push(Entry::Rule);
        }
        // A vault is made in the container: with none, the way to one.
        if self.container().is_some() {
            entries.push(Entry::choice("new", "icons/plus.svg", t("New Vault…")));
        }
        entries.push(Entry::choice("container", "icons/folder-open.svg", t("Choose Container…")));
        if above {
            self.menus.show_above("vaults", at, width, entries);
        } else {
            self.menus.show("vaults", at, entries);
            if let Some(m) = self.menus.open.as_mut() {
                m.width = width;
            }
        }
        cx.notify();
    }

    /// The container chosen (`AppConfig::container`), while it is there.
    pub(crate) fn container(&self) -> Option<PathBuf> {
        container_of(&self.cfg)
    }

    // -- the assets' card ---------------------------------------------------

    /// The assets' card: a row for each type of file there is
    /// (`type_row`), pictures first, its files under it while it is open.
    pub(crate) fn render_assets(&self, theme: &gpui_component::Theme, ground: Hsla, cx: &mut Context<Self>) -> AnyElement {
        self.scrollers.name(&self.library.scroll);
        // Only the rows in view, and a little past, are drawn, as the
        // tree's (`render_tree`): the rest stand as room of their height.
        let view = f32::from(self.library.scroll.bounds().size.height);
        let top = -f32::from(self.library.scroll.offset().y);
        let (from, to) = if view > 0. { (top - super::TREE_OVER, top + view + super::TREE_OVER) } else { (0., super::TREE_FIRST) };
        let root = self.vault_root().unwrap_or(Path::new(""));
        let mut y = 0.;
        let mut sections: Vec<AnyElement> = Vec::new();
        for (shelf, files) in self.library.shelves() {
            let shelf = *shelf;
            let (open, t) = self.library.folds.at(root, shelf);
            sections.push(self.type_row(shelf, open, files.len(), theme, cx));
            y += tree_row_h();
            if t == 0. {
                continue;
            }
            // The files in view of as much of them as the fold has let out.
            let row_h = |of: FileType| if of == FileType::Picture { PICTURE_ROW_H } else { tree_row_h() };
            let tall = (files.iter().map(|(_, of)| row_h(*of)).sum::<f32>() * t).round();
            let mut out = div().relative().w_full().h(px(tall)).flex_shrink_0().overflow_hidden();
            let mut at = 0.;
            for (p, of) in files {
                if at < tall && y + at + row_h(*of) > from && y + at < to {
                    out = out.child(div().absolute().left_0().w_full().top(px(at)).child(self.render_asset_row(p, *of == FileType::Picture, theme, cx)));
                }
                at += row_h(*of);
            }
            sections.push(out.when(t < 1., |d| d.child(crate::widgets::next_frame())).into_any_element());
            y += tall;
        }
        let empty = self.library.listed && self.library.files.is_empty();
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .children(empty.then(|| super::places::nothing_in(&self.look, t("Pictures and files go here…"), super::places::SIDE_ART, &self.side_fig, cx.entity_id(), theme)))
            .child(
                v_flex()
                    .id("assets-list")
                    .size_full()
                    .px(px(if crate::widgets::in_hand() { 8. } else { SIDE_INSET }))
                    .pt(px(super::LIST_TOP))
                    .pb(px(12.))
                    .relative()
                    .top(self.scrollers.stretch_of(&self.library.scroll))
                    .overflow_y_scroll()
                    .track_scroll(&self.library.scroll)
                    .children(sections),
            )
            .child(edge_fade(&self.library.scroll, ground, true, px(0.)))
            .child(edge_fade(&self.library.scroll, ground, false, px(9.)))
            .vertical_scrollbar(&self.library.scroll)
            .into_any_element()
    }

    /// A type's row, a folder's of the tree: the chevron, the type's icon
    /// in color, its name and how many files are under it. A press shows
    /// them and puts them away.
    fn type_row(&self, of: Shelf, open: bool, count: usize, theme: &gpui_component::Theme, cx: &mut Context<Self>) -> AnyElement {
        let cols = super::tree_cols();
        let hover_bg = theme.foreground.opacity(0.07);
        let dir = of.dir(&self.library.root);
        let held = self.pressed.as_ref() == Some(&dir);
        div()
            .id(ElementId::Name(format!("asset-type-{of:?}").into()))
            .group("asset-row")
            .h(px(tree_row_h()))
            .flex_shrink_0()
            .py(px(ROW_BREATH))
            .text_size(px(hand(13.)))
            .text_color(theme.foreground.opacity(0.88))
            .cursor_pointer()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |this, _, window, cx| {
                swallow_click(window, cx);
                if let Some(root) = this.vault_root().map(Path::to_path_buf) {
                    this.library.folds.turn(&root, of);
                    this.draw_thumbs(cx);
                    cx.notify();
                }
            }))
            .on_mouse_down(MouseButton::Right, cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                swallow_click(window, cx);
                this.show_shelf_menu(dir.clone(), ev.position, cx);
            }))
            .child(
                h_flex()
                    .size_full()
                    .pl(px(cols.lead))
                    .pr(px(cols.trail + 4.))
                    .gap(px(hand(6.)))
                    .items_center()
                    .rounded(px(hand(7.)))
                    .group_hover("asset-row", move |s| s.bg(hover_bg))
                    .when(held, |d| d.bg(theme.foreground.opacity(0.1)))
                    .children(crate::widgets::press_light(hand(7.)))
                    .child(div().w(px(cols.col)).flex_shrink_0().flex().justify_center().child(Icon::default().path(if open { "icons/chevron-down.svg" } else { "icons/chevron-right.svg" }).with_size(px(hand(12.))).text_color(theme.muted_foreground)))
                    .child(shelf_icon(of, true, hand(16.), theme))
                    .child(div().flex_1().min_w_0().truncate().child(shelf_title(of)))
                    .child(div().flex_shrink_0().text_size(px(hand(11.5))).text_color(theme.muted_foreground).child(count.to_string())),
            )
            .into_any_element()
    }

    /// A picture's small square, in the Assets card and on the vault's page.
    pub(crate) fn square(&self, path: &Path, theme: &gpui_component::Theme) -> AnyElement {
        let square: AnyElement = if let Some(kept) = self.library.kept.as_ref().filter(|_| is_svg(path)) {
            img(crate::pictures::through(kept, ImageSource::Resource(Resource::Path(path.to_path_buf().into())), THUMB_PX)).size_full().object_fit(ObjectFit::Contain).into_any_element()
        } else if is_svg(path) {
            div().into_any_element()
        } else {
            match self.library.thumbs.get(path).cloned().flatten() {
                Some(drawn) => fade_keyed(format!("thumb-{}", path.display()), img(drawn).size_full().object_fit(ObjectFit::Cover)).into_any_element(),
                // A HEIC photo, which only a Mac's system reads here.
                None if !cfg!(target_os = "macos") && preview::kind(path) != preview::Kind::Picture => div().size_full().flex().items_center().justify_center().child(crate::file_icons::of_type(FileType::Picture, true, 16.).size(px(16.))).into_any_element(),
                None => div().into_any_element(),
            }
        };
        div().size(px(THUMB)).flex_shrink_0().rounded(px(6.)).overflow_hidden().bg(theme.foreground.opacity(0.06)).border_1().border_color(theme.foreground.opacity(0.08)).child(square).into_any_element()
    }

    /// A file's row: its icon and its whole name, or for a picture its
    /// small square in the icon's place on a taller row.
    fn render_asset_row(&self, path: &Path, picture: bool, theme: &gpui_component::Theme, cx: &mut Context<Self>) -> AnyElement {
        let name = name_of(path);
        // The file chosen (`Shell::choose`): an asset is chosen alone, so
        // the rows chosen are not walked for each asset's row.
        let chosen = match self.choice.marked.as_slice() {
            [] => self.shown.as_deref() == Some(path),
            [one] => one == path,
            // Several just come in (`show_in_assets`).
            many => many.iter().any(|m| m == path),
        };
        let mark: AnyElement = if !picture {
            crate::file_icons::of_file(&name, true, hand(16.)).size(px(hand(16.))).flex_shrink_0().into_any_element()
        } else {
            self.square(path, theme)
        };
        let (open, menu) = (path.to_path_buf(), path.to_path_buf());
        // As the tree's rows: the row takes the press, its plate is lit a
        // little in from its top and foot.
        let hover_bg = theme.foreground.opacity(0.07);
        // A level under its type's row, as a folder's in the tree.
        let cols = super::tree_cols();
        let plate = h_flex()
            .size_full()
            .pl(px(cols.lead + cols.step + cols.col + hand(6.)))
            .pr(px(cols.trail))
            .gap(px(if picture { 8. } else { hand(6.) }))
            .items_center()
            .rounded(px(7.))
            .when(chosen, |d| d.bg(theme.foreground.opacity(0.13)))
            .when(!chosen, |d| d.group_hover("asset-row", move |s| s.bg(hover_bg)))
            .when(self.pressed.as_deref() == Some(path), |d| d.bg(theme.foreground.opacity(0.1)))
            .child(mark)
            .child(match self.naming_at(path, super::NameAt::Row, hand(13.), cx) {
                Some(field) => field,
                None => div().flex_1().min_w_0().truncate().child(name.clone()).into_any_element(),
            });
        div()
            .id(ElementId::Name(format!("asset-row-{}", path.display()).into()))
            .group("asset-row")
            .h(px(if picture { PICTURE_ROW_H } else { tree_row_h() }))
            .flex_shrink_0()
            .py(px(ROW_BREATH))
            .text_size(px(hand(13.)))
            .text_color(theme.foreground.opacity(if chosen { 1. } else { 0.88 }))
            .cursor_pointer()
            .on_drag(AssetDrag(path.to_path_buf(), name.into()), |drag, _, _, cx| cx.new(|_| drag.clone()))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |this, _, window, cx| {
                swallow_click(window, cx);
                this.open_asset(open.clone(), window, cx);
            }))
            .on_mouse_down(MouseButton::Right, cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                swallow_click(window, cx);
                this.menu_at = super::NameAt::Row;
                this.show_asset_menu(menu.clone(), ev.position, false, cx);
            }))
            .child(plate)
            .into_any_element()
    }

    /// A category's menu, the folder's it is.
    pub(crate) fn show_shelf_menu(&mut self, dir: PathBuf, at: Point<Pixels>, cx: &mut Context<Self>) {
        let unused = dir.file_name().is_some_and(|n| n == Shelf::Unused.folder());
        self.pressed = Some(dir);
        let mut items = vec![Entry::choice("copy-path", "icons/link.svg", t("Copy Path")), Entry::choice("reveal", "icons/folder-open.svg", t(crate::sys::REVEAL_LABEL))];
        if unused {
            items.extend([Entry::Rule, Entry::choice("trash", "icons/trash.svg", t("Move All to Trash"))]);
        }
        self.menus.show("shelf", at, items);
        cx.notify();
    }

    /// An asset's menu, in the order every menu here keeps: its name,
    /// what opens or shows it, what copies it, and the trash last. In the
    /// file's own tab (`in_tab`, its frame's bar) it is open already.
    pub(crate) fn show_asset_menu(&mut self, path: PathBuf, at: Point<Pixels>, in_tab: bool, cx: &mut Context<Self>) {
        let mut entries = vec![Entry::choice("rename", "icons/pencil-simple.svg", t("Rename")), Entry::Rule];
        self.pressed = Some(path.clone());
        entries.push(self.uses_entry(&path, cx));
        if !in_tab && self.shown_note_editor(cx).is_some() {
            entries.push(Entry::choice("insert", "icons/insert-file.svg", t("Insert in Note")));
        }
        entries.push(Entry::Rule);
        if !in_tab {
            entries.push(Entry::choice("open", "icons/eye.svg", t("Open")));
        }
        entries.extend([
            Entry::choice("open-app", "icons/external-link.svg", t("Open with Default App")),
            Entry::choice("reveal", "icons/folder-open.svg", t(crate::sys::REVEAL_LABEL)),
            Entry::choice("share", "icons/share.svg", t("Share…")),
            Entry::Rule,
            Entry::choice("copy-link", "icons/link.svg", t("Copy Link")),
            Entry::choice("copy-path", "icons/link.svg", t("Copy Path")),
            Entry::Rule,
            Entry::choice("trash", "icons/trash.svg", t("Move to Trash")),
        ]);
        self.pressed = Some(path);
        self.menus.show("asset", at, entries);
        cx.notify();
    }

    /// A choice on an asset's menu.
    pub(crate) fn asset_pick(&mut self, id: &str, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        match id {
            "rename" => self.start_rename(path, self.menu_at, window, cx),
            "open" => self.open_asset(path, window, cx),
            "insert" => self.insert_asset(path, window, cx),
            id if id.starts_with("use") => self.show_use(id, window, cx),
            "open-app" => self.open_outside(&path.to_string_lossy()),
            "reveal" => crate::sys::reveal(&path),
            #[cfg(target_os = "ios")]
            "share" => self.share(path, window, cx),
            // The link a note would write for it, from the note showing.
            "copy-link" => {
                let from = self.shown.clone().filter(|p| vault::is_note(p)).or_else(|| self.vault_root().map(|r| r.join("note.md"))).unwrap_or_default();
                crate::widgets::to_clipboard(vault::reference(&from, &path), cx);
            }
            "copy-path" => crate::widgets::to_clipboard(path.to_string_lossy().to_string(), cx),
            "trash" => {
                self.trash(path, window, cx);
                self.reread_assets(cx);
            }
            _ => {}
        }
    }

    // -- an asset's tab ------------------------------------------------------

    /// A file of the vault's assets in a tab of its own, read off the main
    /// thread and then drawn as its kind is; a tab already on it shows.
    pub(crate) fn open_asset(&mut self, path: PathBuf, window: &mut Window, cx: &mut Context<Self>) {
        if self.tabs.iter().any(|t| t.path == path) {
            self.show_tab(&path, window, cx);
            return;
        }
        // Its editor draws it when it reads as markdown: as it reads,
        // with nothing to type in, its links followed as a note's are.
        let editor = cx.new(Editor::new);
        let (look, root) = (self.look.clone(), self.vault_root().map(Path::to_path_buf));
        editor.update(cx, |e, cx| {
            e.set_look(look, cx);
            e.set_mode(Mode::Reading, cx);
            e.set_place(path.clone(), root, cx);
        });
        let sub = Self::listen(&editor, path.clone(), cx);
        let (title, title_sub) = self.make_title(&path, window, cx);
        if let Some(note) = self.shown.clone().filter(|s| vault::is_note(s)) {
            self.opened_from.insert(path.clone(), note);
        }
        let asset = Asset { body: Body::Reading, opened: Instant::now(), _sub: None };
        self.tabs.push(Tab { path: path.clone(), editor, title, dirty: false, saved: String::new(), save_due: None, _sub: sub, _title_sub: title_sub, asset: Some(asset), source: None });
        self.closed_tabs.retain(|c| *c != path);
        self.sort_tabs();
        self.show_tab(&path, window, cx);
        let read = cx.background_spawn({
            let path = path.clone();
            async move {
                let read = preview::read(&path);
                let size = matches!(read, preview::Preview::Picture).then(|| crate::sys::picture_size(&path)).flatten();
                let sizes = if matches!(read, preview::Preview::Pdf { .. }) { preview::pdf_sizes(&path).unwrap_or_default() } else { Vec::new() };
                (read, size, sizes)
            }
        });
        cx.spawn_in(window, async move |this, cx| {
            let (read, size, sizes) = read.await;
            let _ = this.update_in(cx, |s, window, cx| {
                let Some(ix) = s.tabs.iter().position(|t| t.path == path && t.asset.is_some()) else { return };
                let mut sub = None;
                let body = match read {
                    preview::Preview::Markdown { text, cut } => {
                        let text = if cut { format!("{text}\n\n*{}*\n", t("Only the start of the file is shown.")) } else { text };
                        s.tabs[ix].editor.update(cx, |e, cx| e.set_text(&text, cx));
                        Body::Words
                    }
                    preview::Preview::Picture => {
                        let (frame, heard) = s.asset_frame(ix, None, size, cx);
                        sub = Some(heard);
                        Body::Frame(frame)
                    }
                    preview::Preview::Pdf { .. } if !sizes.is_empty() => {
                        let (frame, heard) = s.asset_frame(ix, Some(sizes), None, cx);
                        sub = Some(heard);
                        Body::Frame(frame)
                    }
                    preview::Preview::Pdf { .. } => Body::Not(t(preview::REASONS[6]).to_string()),
                    preview::Preview::Media { video } => {
                        let ground = gpui::Rgba::from(page_ground(cx.theme()));
                        let hex = format!("{:02x}{:02x}{:02x}", (ground.r * 255.).round() as u8, (ground.g * 255.).round() as u8, (ground.b * 255.).round() as u8);
                        match crate::media::Player::open(window, &path, video, &hex) {
                            Some(player) => {
                                // Shown once the page has faded in.
                                cx.spawn(async move |this, cx| {
                                    cx.background_executor().timer(PLAYER_WAIT).await;
                                    let _ = this.update(cx, |_, cx| cx.notify());
                                })
                                .detach();
                                Body::Play(player)
                            }
                            None => Body::Not(t("Video and sound play in their own app.").to_string()),
                        }
                    }
                    preview::Preview::None(why) => Body::Not(t(&why).to_string()),
                };
                if let Some(a) = s.tabs[ix].asset.as_mut() {
                    a.body = body;
                    a._sub = sub;
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The frame a tab's picture or PDF stands in, made over the tab's
    /// editor and its store (a PDF's page sizes put there first, as a
    /// note's layout puts them), and what it asks heard: the file's menu
    /// as the assets card has it, and the viewer for a picture.
    fn asset_frame(&mut self, ix: usize, pdf: Option<Vec<(f32, f32)>>, picture: Option<(u32, u32)>, cx: &mut Context<Self>) -> (Entity<Embed>, Subscription) {
        let (path, editor) = (self.tabs[ix].path.clone(), self.tabs[ix].editor.clone());
        let store = editor.read(cx).store();
        if let Some(sizes) = pdf {
            store.borrow_mut().pdfs.insert(path.clone(), crate::layout::PdfFile { sizes, ..Default::default() });
        }
        let look = self.look.clone();
        let frame = cx.new(|cx| Embed::for_tab(path, picture, editor.downgrade(), store, look, cx));
        let heard = cx.subscribe(&frame, |this, frame, ev: &TabAsk, cx| {
            let path = frame.read(cx).path().to_path_buf();
            match ev {
                TabAsk::Menu(at) => {
                    this.menu_at = if crate::sys::one_file() { super::NameAt::Title } else { super::NameAt::Tab };
                    this.show_asset_menu(path, *at, true, cx)
                }
                TabAsk::View(from) => {
                    let size = frame.read(cx).picture_size().unwrap_or((1, 1));
                    this.open_viewer(&Viewing { pictures: vec![Seen { path, size, drawn: None }], at: 0, from: *from }, cx);
                }
            }
        });
        (frame, heard)
    }

    /// The shown tab's frame, while it shows a picture or a PDF.
    fn shown_frame(&self) -> Option<Entity<Embed>> {
        let shown = self.shown.as_deref()?;
        match self.tabs.iter().find(|t| t.path == shown).and_then(|t| t.asset.as_ref()).map(|a| &a.body) {
            Some(Body::Frame(frame)) => Some(frame.clone()),
            _ => None,
        }
    }

    /// ⌘+ and ⌘- step the shown picture or PDF through its frame's zooms;
    /// ⌘0 puts it back to 100% or the room's width.
    pub(crate) fn zoom_shown(&mut self, step: Option<bool>, cx: &mut Context<Self>) {
        if let Some(frame) = self.shown_frame() {
            frame.update(cx, |m, cx| m.zoom_step(step, cx));
        }
    }

    /// What a closed asset's tab held, let go: the pages' pixels, and the
    /// player, with the keyboard back to the window.
    pub(crate) fn let_asset_go(asset: Option<Asset>, window: &mut Window, cx: &mut Context<Self>) {
        match asset.map(|a| a.body) {
            Some(Body::Frame(frame)) => frame.update(cx, |m, cx| m.let_go(window, cx)),
            Some(Body::Play(player)) => {
                drop(player);
                crate::sys::keys_to_window(window);
            }
            _ => {}
        }
    }

    /// Each tab's player shown only while its tab shows with nothing of
    /// the window's over it, and once the page has faded in: the system's
    /// view is drawn over the window's drawing.
    pub(crate) fn sync_players(&mut self, window: &mut Window) {
        let over = self.menus.open.is_some() || self.search_open || self.export.is_some() || self.rail_fly.is_some();
        let shown = self.shown.clone();
        // The keyboard back to the window as a player goes from sight, not
        // at every frame one stays hidden: a call into the system a frame.
        let mut hid = false;
        for tab in &mut self.tabs {
            let Some(asset) = tab.asset.as_mut() else { continue };
            let waited = asset.opened.elapsed() >= PLAYER_WAIT;
            if let Body::Play(player) = &mut asset.body {
                let on = shown.as_deref() == Some(tab.path.as_path()) && !over && waited && player.is_placed();
                let first = player.first_sync();
                hid |= (player.show(on) || first) && !on;
            }
        }
        if hid {
            crate::sys::keys_to_window(window);
        }
    }

    /// An asset's own page, for what is not words: a picture or a PDF in
    /// its frame, a video or a sound in the system's player, or why
    /// nothing is shown.
    pub(crate) fn render_asset(&mut self, path: &Path, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let Some(asset) = self.tabs.iter().find(|t| t.path == path).and_then(|t| t.asset.as_ref()) else { return div().into_any_element() };
        let icon = crate::file_icons::of_file(&name_of(path), theme.mode.is_dark(), 48.);
        let body: AnyElement = match &asset.body {
            Body::Reading | Body::Words => div().into_any_element(),
            Body::Frame(frame) => div().size_full().p(px(ASSET_PAD)).child(frame.clone()).into_any_element(),
            // The system's view is put over this room as it is laid out,
            // so it moves in the frame the page does.
            Body::Play(player) => {
                let place = player.placer();
                div().size_full().p(px(ASSET_PAD)).child(canvas(move |bounds, _, _| place(bounds), |_, _, _, _| {}).size_full()).into_any_element()
            }
            Body::Not(why) => v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .gap(px(14.))
                .child(icon.size(px(48.)))
                .child(div().text_size(px(13.)).text_color(theme.muted_foreground).child(why.clone()))
                // Not on an iPhone or an iPad, where a file is no other app's to open.
                .when(cfg!(not(target_os = "ios")), |d| {
                    d.child(small_pill("asset-open-app", "icons/external-link.svg", t("Open with Default App"), Press::Primary, false, &theme).on_click(cx.listener({
                        let path = path.to_path_buf();
                        move |this, _, window, cx| {
                            swallow_click(window, cx);
                            this.open_outside(&path.to_string_lossy())
                        }
                    })))
                })
                .into_any_element(),
        };
        div().size_full().child(body).into_any_element()
    }

    /// An asset renamed, and the notes' links to it with it: an open
    /// note's through its editor, from what the editor holds, as one step
    /// of undo that is written with the note; every other note's file
    /// written whole (`vault::rename_asset`). What knows the asset by its
    /// path follows in `rename_entry`.
    pub(crate) fn rename_asset(&mut self, path: &Path, name: &str, cx: &mut Context<Self>) -> std::io::Result<PathBuf> {
        let root = self.vault_root().map(Path::to_path_buf).ok_or_else(|| std::io::Error::other("no vault"))?;
        let new = vault::asset_renamed(path, name)?;
        if new == path {
            return Ok(new);
        }
        let open: Vec<(usize, PathBuf)> = self.tabs.iter().enumerate().filter(|(_, t)| t.asset.is_none()).map(|(i, t)| (i, t.path.clone())).collect();
        let edits: Vec<(usize, Vec<(std::ops::Range<usize>, String)>)> = open
            .iter()
            .map(|(i, note)| {
                let text = self.tabs[*i].editor.read(cx).text();
                (*i, vault::relink(&root, note, &text, path, &new))
            })
            .filter(|(_, e)| !e.is_empty())
            .collect();
        let open_paths: Vec<PathBuf> = open.into_iter().map(|(_, p)| p).collect();
        vault::rename_asset(&root, path, &new, &open_paths)?;
        for (i, e) in edits {
            self.tabs[i].editor.update(cx, |ed, cx| ed.apply_edits(e, cx));
        }
        self.reread_assets(cx);
        Ok(new)
    }

    /// For a probe: what the shown asset's player has read.
    pub(crate) fn print_player(&self) {
        let shown = self.shown.as_deref();
        match self.tabs.iter().find(|t| Some(t.path.as_path()) == shown).and_then(|t| t.asset.as_ref()).map(|a| &a.body) {
            Some(Body::Play(player)) => player.print_state(),
            _ => eprintln!("media no player"),
        }
    }
}

/// The container a configuration names, while it is there
/// (`sys::container_at`): on an iPhone and an iPad there is always one.
pub(crate) fn container_of(cfg: &onyx_core::config::Config) -> Option<PathBuf> {
    crate::sys::container_at(&cfg.app.container)
}

/// The vaults to offer, for the sidebar's list, the landing page and the
/// menu bar note's: the container's, by name as Finder orders them
/// (`vault::vaults_in`), the one open among them where its name puts it,
/// so a list never reorders as vaults are opened. With no container there
/// is no vault: the ones opened before in a container since closed are
/// not offered, in either window.
pub(crate) fn vault_list(folder: Option<&Path>) -> Vec<PathBuf> {
    let Some(folder) = folder else { return Vec::new() };
    // Asked by the page, the card, the rail and the menu bar note, each at
    // every frame: answered from memory, the disk looked at again no more
    // often than `LOOK_AGAIN`, and at once after this app's own change
    // (`forget_vaults`).
    let key = folder.to_path_buf();
    let kept = VAULTS.with_borrow(|k| k.as_ref().filter(|(at, was, _)| at.elapsed() < LOOK_AGAIN && *was == key).map(|(_, _, v)| v.clone()));
    if let Some(v) = kept {
        return v;
    }
    let mut listed = vault::vaults_in(folder);
    LEAVING.with_borrow(|l| listed.retain(|p| Some(p) != l.as_ref()));
    VAULTS.set(Some((Instant::now(), key, listed.clone())));
    listed
}

/// How often the container's folder and the configuration are looked at
/// again on the disk while the window draws, for another process's change.
const LOOK_AGAIN: Duration = Duration::from_millis(500);

thread_local! {
    static VAULTS: std::cell::RefCell<Option<(Instant, PathBuf, Vec<PathBuf>)>> = const { std::cell::RefCell::new(None) };
    static CONTAINER: std::cell::RefCell<Option<(Instant, Option<PathBuf>)>> = const { std::cell::RefCell::new(None) };
    static LEAVING: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

/// A folder of the container's on its way to the trash, which is no vault
/// and shows in no list meanwhile.
pub(crate) fn leaving(folder: Option<PathBuf>) {
    LEAVING.set(folder);
    forget_vaults();
}

/// This app made, renamed or showed a vault, or chose or closed the
/// container: the lists are read again at their next asking.
pub(crate) fn forget_vaults() {
    VAULTS.set(None);
    CONTAINER.set(None);
}

/// The container chosen, for a window that holds no configuration of its
/// own (the menu bar note): the configuration read no more often than
/// `LOOK_AGAIN`.
pub(crate) fn container_now() -> Option<PathBuf> {
    if let Some(c) = CONTAINER.with_borrow(|c| c.as_ref().filter(|(at, _)| at.elapsed() < LOOK_AGAIN).map(|(_, c)| c.clone())) {
        return c;
    }
    let c = container_of(&onyx_core::config::Config::load());
    CONTAINER.set(Some((Instant::now(), c.clone())));
    c
}

/// A vault renamed outside the main window's own (`Shell::rename_vault`):
/// the lists read again, the vaults remembered followed, and the menu bar
/// note told.
pub(crate) fn vault_renamed(old: &Path, new: &Path, cx: &mut App) {
    forget_vaults();
    let moves = [(old.to_path_buf(), new.to_path_buf())];
    let mut ui = crate::ui_state::UiState::load();
    ui.follow(&moves);
    ui.save_later();
    crate::menubar::moved(&moves, cx);
}

/// A vault to the system's trash whole, once whatever showed it has let
/// it go, and forgotten by what remembered it. A probe's copy says what
/// would go (`trash …`) and leaves it, as `file_undo` does.
pub(crate) fn trash_vault(root: &Path) -> Result<(), String> {
    if std::env::var_os("ONYX_GO").is_some() {
        eprintln!("trash {}", root.display());
    } else {
        vault::trash(root)?;
    }
    forget_vault(root);
    Ok(())
}

/// What remembered a vault that has gone forgets it.
pub(crate) fn forget_vault(root: &Path) {
    forget_vaults();
    let mut ui = crate::ui_state::UiState::load();
    ui.forget(root);
    if ui.menu_vault.as_deref().is_some_and(|p| p.starts_with(root)) {
        ui.menu_vault = None;
    }
    ui.save_later();
}

pub(crate) fn vault_name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| path.display().to_string())
}

/// A vault's mark: its icon, or its first letter, in white on a rounded
/// tile filled with its ink, as a workspace is marked in Slack or Notion.
/// Folders and notes wear outline icons on nothing, so a filled tile reads
/// as a vault wherever one stands, and the vault's color stays in that
/// one small square. A bright ink takes a dark icon, by how bright it
/// looks and not its lightness: a full yellow has the lightness of a full
/// blue.
pub(crate) fn vault_badge(root: &Path, name: &str, size: f32, theme: &gpui_component::Theme, cx: &mut App) -> Div {
    Badge::of(root, name, theme, cx).draw(size)
}

/// A vault's mark as it is drawn, read once: for a menu, which draws it
/// with no window's context of its own (`Entry::Mark`).
#[derive(Clone)]
pub(crate) struct Badge {
    glyph: Option<SharedString>,
    letter: String,
    fill: Hsla,
    on: Hsla,
}

impl Badge {
    pub fn of(root: &Path, name: &str, theme: &gpui_component::Theme, cx: &mut App) -> Self {
        let look = crate::folder_look::vault_look(root, cx);
        let (fill, on) = Self::inks(vault_ink(root, theme, cx), theme);
        Self { glyph: look.icon.map(|g| crate::folder_look::glyph(&g)), letter: name.chars().next().map(|c| c.to_uppercase().collect()).unwrap_or_default(), fill, on }
    }

    /// The container's, the tile of a vault with no color: iCloud's cloud,
    /// or a folder.
    pub fn container(dir: &Path, theme: &gpui_component::Theme) -> Self {
        let (fill, on) = Self::inks(theme.muted_foreground, theme);
        Self { glyph: Some(if crate::sys::in_icloud(dir) { "icons/cloud.svg" } else { "icons/folder.svg" }.into()), letter: String::new(), fill, on }
    }

    fn inks(ink: Hsla, theme: &gpui_component::Theme) -> (Hsla, Hsla) {
        let fill = tile_ink(ink, theme.mode.is_dark());
        let rgb = fill.to_rgb();
        let bright = 0.2126 * rgb.r + 0.7152 * rgb.g + 0.0722 * rgb.b;
        (fill, if bright > 0.7 { gpui::black().opacity(0.78) } else { gpui::white() })
    }

    pub fn draw(&self, size: f32) -> Div {
        let tile = div().size(px(size)).flex_shrink_0().rounded(px(size * 0.3)).bg(self.fill).flex().items_center().justify_center();
        match &self.glyph {
            Some(glyph) => tile.child(Icon::default().path(glyph.clone()).with_size(px((size * 0.62).round())).text_color(self.on)),
            None => tile.text_size(px(size * 0.58)).font_weight(FontWeight::SEMIBOLD).text_color(self.on).child(self.letter.clone()),
        }
    }
}

/// A vault's ink as its tile's fill. A color chosen for a folder's thin
/// lines is loud as a filled square, so the fill is that hue made quiet:
/// less saturated, its lightness drawn toward the middle so no tile of
/// the palette stands out from the rest, and a little deeper on a dark
/// ground.
pub(crate) fn tile_ink(ink: Hsla, dark: bool) -> Hsla {
    let l = ink.l + (TILE_L - ink.l) * TILE_EVEN;
    Hsla { h: ink.h, s: ink.s * TILE_S, l: if dark { l * TILE_DARK } else { l }, a: ink.a }
}

/// How much of an ink's saturation its tile keeps, the lightness its
/// tiles are drawn toward and how far, and a dark ground's share of it.
const TILE_S: f32 = 0.62;
const TILE_L: f32 = 0.52;
const TILE_EVEN: f32 = 0.35;
const TILE_DARK: f32 = 0.94;

/// A vault's block's grounds on `under`, gray as the sidebar's other
/// plates: at rest, lit (under the pointer, or its list showing), and its
/// edge.
pub(crate) fn block_grounds(under: Hsla, theme: &gpui_component::Theme) -> (Hsla, Hsla, Hsla) {
    let dim = under.l < 0.5;
    let face = under.blend(theme.foreground.opacity(if dim { 0.05 } else { 0.035 }));
    (face, face.blend(theme.foreground.opacity(0.06)), theme.foreground.opacity(0.1))
}

/// A vault's ink: the color it was given, else none, the muted ink, as
/// the picker's empty swatch says; the accent is the app's, not a vault's.
pub(crate) fn vault_ink(root: &Path, theme: &gpui_component::Theme, cx: &mut App) -> Hsla {
    crate::folder_look::vault_look(root, cx).color.as_deref().and_then(crate::folder_look::parse_hex).unwrap_or(theme.muted_foreground)
}

/// A vault block's measures, in the menu bar note's list of vaults and
/// its new vault's name, which is asked in the vault switch's place at
/// the tree's foot and so stands as tall as it (`SWITCH_ROW_H` and the
/// card's edges).
#[derive(Clone, Copy)]
pub(crate) struct BlockSize {
    pub h: f32,
    pub mark: f32,
    pub text: f32,
}

impl BlockSize {
    pub fn menu() -> Self {
        Self { h: hand(SWITCH_ROW_H) + 2., mark: hand(17.), text: hand(13.) }
    }
}

/// The vault switch's row, inside its card's edge and padding: Emaki's
/// computers' row at its sidebar's foot.
const SWITCH_ROW_H: f32 = 35.;

/// The vault showing, at its tree's foot in the sidebar and the menu bar
/// note, and at the top of a compact window's drawer: Emaki's computer at
/// the foot of its sidebar. A slim card on `face` with an edge, and in it
/// one row: the vault's mark, its name in the muted ink and the sign of a
/// list, on a plate that lights under the pointer and while the list
/// shows (`listed`). The caller gives it its presses and margins.
///
/// `field` takes the name's place while the name is written there.
#[allow(clippy::too_many_arguments)]
pub(crate) fn vault_switch(id: impl Into<ElementId>, root: &Path, name: &str, field: Option<AnyElement>, face: Hsla, listed: bool, theme: &gpui_component::Theme, cx: &mut App) -> Stateful<Div> {
    let mark = vault_badge(root, name, hand(16.), theme, cx);
    let (lit, fg, muted) = (theme.sidebar_accent, theme.foreground, theme.muted_foreground);
    let row = h_flex()
        .relative()
        .h(px(hand(SWITCH_ROW_H)))
        .pl(px(5.))
        .pr(px(5.))
        .gap(px(6.))
        .items_center()
        .text_size(px(hand(12.5)))
        .child(
            div()
                .absolute()
                .left_0()
                .right_0()
                .top(px(ROW_BREATH))
                .bottom(px(ROW_BREATH))
                .rounded(px(7.))
                .id("vault-switch-plate")
                .map(|d| if listed { d.bg(lit) } else { d.group_hover("vault-switch", move |s| s.bg(lit.opacity(0.6))).group_active("vault-switch", move |s| s.bg(lit)) }),
        )
        .child(div().w(px(hand(22.))).flex_shrink_0().flex().justify_center().child(mark))
        .child(field.unwrap_or_else(|| div().flex_1().min_w_0().truncate().child(name.to_string()).into_any_element()))
        .child(div().w(px(hand(22.))).flex_shrink_0().flex().justify_center().child(Icon::default().path("icons/chevrons-up-down.svg").with_size(px(hand(13.)))));
    div()
        .id(id.into())
        .group("vault-switch")
        .relative()
        .flex_shrink_0()
        .px(px(2.))
        .rounded(px(10.))
        .border_1()
        .border_color(theme.foreground.opacity(0.1))
        .bg(face)
        .text_color(if listed { fg } else { muted })
        .hover(move |s| s.text_color(fg))
        .cursor_pointer()
        .children(crate::widgets::press_light(10.))
        .child(row)
}

/// The sidebar's columns on a Mac, Emaki's, counted from a card's inner
/// edge, the same in every card and row and in the menu bar note's tree:
/// the column a row's first drawing is centered in (the vault's mark, the
/// Notes tab's icon, a folder's chevron, a file's icon), `SIDE_LEAD` in
/// and `SIDE_COL` wide, its words `SIDE_GAP` after it; and at the right
/// the same column mirrored, `SIDE_LEAD` from the edge, a thing's plate
/// in each (Collapse All Folders, New Note and New Folder, a folder's
/// own), the one before it 28 further in. The band is 36 tall,
/// so its mark has as much air over and under it as before it. A row's
/// plate stands `SIDE_INSET` in from the card. An iPhone's and an iPad's
/// sidebar keeps its own, a finger's.
pub(crate) const SIDE_LEAD: f32 = 7.;
pub(crate) const SIDE_COL: f32 = 22.;
pub(crate) const SIDE_GAP: f32 = 6.;
pub(crate) const SIDE_INSET: f32 = 4.;

/// A vault's menu, one wherever a vault is shown, in either window: its
/// band and its switch, a tile, a block in a list, the rail. In the order
/// every menu here keeps: what changes its name and look, what copies it,
/// what shows it, and Delete last, a line of its own, in the danger's ink:
/// the vault and every note in it to the system's trash, once asked.
pub(crate) fn vault_menu() -> Vec<Entry> {
    vec![
        Entry::choice("rename", "icons/pencil-simple.svg", t("Rename")),
        Entry::choice("look", "tabler/palette.svg", t("Icon and Color…")),
        Entry::Rule,
        Entry::choice("copy-path", "icons/link.svg", t("Copy Path")),
        Entry::Rule,
        Entry::choice("reveal", "icons/folder-open.svg", t(crate::sys::REVEAL_LABEL)),
        Entry::Rule,
        Entry::danger("delete", "icons/trash.svg", t("Delete")),
    ]
}

/// Collapse All Folders at the right end of the vault's band, the same
/// in both trees: Emaki's at the end of its computer's band, its icon and
/// its plate. While no folder is open (`on` false) it stands pale and
/// takes no press and no hover; its tip says what it is either way. The
/// caller gives it its press.
pub(crate) fn collapse_tool(key: &'static str, on: bool, theme: &gpui_component::Theme) -> Stateful<Div> {
    band_tool(key, "icons/fold.svg", t("Collapse All Folders").into(), on, theme)
}

/// How wide a tool on the vault's band is.
fn band_tool_w() -> f32 {
    if crate::widgets::in_hand() { 32. } else { 22. }
}

/// A button of an icon alone on the sidebar's head, Emaki's band button:
/// a 22 plate that lights in the sidebar's accent under the pointer, and
/// while it can do nothing (`on` false) pale at 0.45, taking no press and
/// no hover, its tip there either way. The caller gives it its press.
pub(crate) fn band_tool(key: &'static str, icon: &'static str, words: SharedString, on: bool, theme: &gpui_component::Theme) -> Stateful<Div> {
    let (lit, fg, muted) = (theme.sidebar_accent, theme.foreground, theme.muted_foreground);
    let d = div()
        .id(key)
        .size(px(band_tool_w()))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(6.))
        .text_color(muted)
        .when(on, |d| d.cursor_pointer().hover(move |s| s.bg(lit).text_color(fg)).children(crate::widgets::press_light(6.)))
        .managed_tooltip(move |window, cx| crate::widgets::tip(words.clone(), window, cx))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation());
    // On glass the plate stays and its icon is pale; the plate, the
    // system's, would not take an element's opacity.
    if crate::glass::on() {
        return crate::widgets::glass_button(d, key, icon, hand(14.), if on { muted } else { muted.opacity(0.45) }, None, theme.mode.is_dark());
    }
    d.when(!on, |d| d.opacity(0.45)).child(Icon::default().path(icon).with_size(px(hand(14.))))
}

/// The vault at the top of its tree, the same in both trees: the band at
/// the head of Emaki's computer card, across the tree's width, on its
/// gray whatever the vault's color (the line under it wears that), with
/// its mark, its name in bold
/// and room at its right for Collapse All Folders (`collapse_tool`). The
/// caller gives it the padding that puts the mark in the chevrons' column
/// and the tool in the rows' own, its presses, and `band_line` under it.
///
/// `field` takes the name's place while the name is written there.
pub(crate) fn vault_root_row(id: &'static str, root: &Path, name: &str, field: Option<AnyElement>, theme: &gpui_component::Theme, cx: &mut App) -> Stateful<Div> {
    let mark = vault_badge(root, name, hand(16.), theme, cx);
    let gray = theme.foreground.opacity(if theme.mode.is_dark() { 0.035 } else { 0.05 });
    let in_hand = crate::widgets::in_hand();
    h_flex()
        .id(id)
        .relative()
        .flex_shrink_0()
        .h(px(hand(36.)))
        .gap(px(if in_hand { hand(9.) } else { SIDE_GAP }))
        .items_center()
        .bg(gray)
        .text_size(px(hand(12.5)))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme.foreground)
        // On a Mac the mark is centered in the sidebar's first column.
        .child(if in_hand { mark } else { div().w(px(hand(SIDE_COL))).flex_shrink_0().flex().justify_center().child(mark) })
        .child(field.unwrap_or_else(|| div().flex_1().min_w_0().truncate().child(name.to_string()).into_any_element()))
}

/// The line under the vault's band (`vault_root_row`): the card's edge,
/// with the vault's color over it when it has one, as Emaki's has its
/// link's.
pub(crate) fn band_line(root: &Path, theme: &gpui_component::Theme, cx: &mut App) -> Div {
    let tint = vault_tint(root, cx);
    div().h(px(1.)).w_full().flex_shrink_0().bg(theme.foreground.opacity(0.1)).when_some(tint, |d, c| d.child(div().size_full().bg(c.opacity(0.6))))
}

/// The color a vault was given, if any: its band's line's.
fn vault_tint(root: &Path, cx: &mut App) -> Option<Hsla> {
    crate::folder_look::vault_look(root, cx).color.as_deref().and_then(crate::folder_look::parse_hex)
}

/// A small square button on a row of the tree: an icon in the muted ink
/// that brightens to the foreground's under the pointer, its words with
/// it, and no plate of its own. The row under it lights already, and a
/// plate lit on a plate lit read as a hover inside a hover.
pub(crate) fn row_tool(id: impl Into<ElementId>, icon: &'static str, words: SharedString, theme: &gpui_component::Theme) -> Stateful<Div> {
    let (lit, muted) = (theme.foreground, theme.muted_foreground);
    div()
        .id(id.into())
        .size(px(if crate::widgets::in_hand() { 32. } else { 22. }))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .text_color(muted)
        .hover(move |s| s.text_color(lit))
        .active(move |s| s.text_color(lit).opacity(0.7))
        .managed_tooltip(move |window, cx| crate::widgets::tip(words.clone(), window, cx))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(Icon::default().path(icon).with_size(px(hand(14.))))
}

/// A `row_tool` that stays where it is, at a card's head: on an iPhone's
/// and an iPad's glass, its plate named `key` (`widgets::glass_button`).
/// A tool on a row that scrolls stays gpui's, which the system's glass,
/// unclipped by gpui's scroll, cannot follow.
pub(crate) fn head_tool(key: &'static str, icon: &'static str, words: SharedString, theme: &gpui_component::Theme) -> Stateful<Div> {
    crate::widgets::glass_button(tool_base(key, words, theme), key, icon, hand(14.), theme.muted_foreground, None, theme.mode.is_dark())
}

fn tool_base(id: impl Into<ElementId>, words: SharedString, theme: &gpui_component::Theme) -> Stateful<Div> {
    let (lit, wash, muted) = (theme.foreground, theme.foreground.opacity(0.1), theme.muted_foreground);
    // A little smaller than the icon buttons on a head, the icon theirs;
    // in a compact window as large as its row lets a finger have.
    div()
        .id(id.into())
        .size(px(if crate::widgets::in_hand() { 32. } else { 22. }))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(6.))
        .cursor_pointer()
        .text_color(muted)
        .hover(move |s| s.bg(wash).text_color(lit))
        .active(move |s| s.bg(lit.opacity(0.14)))
        .children(crate::widgets::press_light(6.))
        .managed_tooltip(move |window, cx| crate::widgets::tip(words.clone(), window, cx))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
}
