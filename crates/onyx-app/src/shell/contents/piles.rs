//! The page as a Mac's main window has it: each folder a pile of paper with
//! the note written last on top, as wide as the window has room for, and a
//! note by itself one sheet (`docs/window.md`, The vault's page). The assets
//! are no paper: they lie in a tray sunk in the page. The sidebar beside it has
//! the names; here is how they look.
//!
//! A sheet shows the note's title, its first words and its first picture.
//! Those are read, and the pictures drawn small, off the window's thread, for
//! the sheets near the view alone (`Faces`): a frame asks for what it has not,
//! and is drawn again once that is there.

use std::collections::HashSet;

use super::*;

/// The title's top; the middle of its name, on which what stands at the other
/// end of its line is set (`home.rs`); and the room under it.
const TOP: f32 = 10.;
pub(in crate::shell) const MIDDLE: f32 = TOP + 7. + 17. + 5. + 17.;
const UNDER_TITLE: f32 = 22.;
/// The least a pile is wide, the most, the room between two, and how tall a
/// sheet stands by its width.
const LEAST: f32 = 164.;
const MOST: f32 = 236.;
const APART: f32 = 30.;
const TALL: f32 = 1.24;
/// From a sheet to its folder's name, that name's line, and the room between
/// two rows.
const DOWN: f32 = 15.;
pub(crate) const NAME: Line = Line(14., 20.);
const ROWS: f32 = 26.;
const ROUND: f32 = 7.;
const PAD: f32 = 13.;
const TITLE: Line = Line(14., 19.);
const WORDS: Line = Line(12., 19.);
/// The most pixels along a sheet's picture.
const PICTURE: u32 = 560;
/// The pictures kept: past the most, those seen longest ago go.
const KEPT: (usize, usize) = (60, 40);

// -- what a sheet shows -------------------------------------------------------

/// A note's first words and its first picture, as it was when written `at`.
#[derive(Clone)]
struct Face {
    at: SystemTime,
    words: SharedString,
    picture: Option<PathBuf>,
}

/// What a frame has not and asks for.
pub(in crate::shell) enum Want {
    Note(PathBuf, SystemTime),
    Picture(PathBuf),
}

/// What was read for the sheets.
#[derive(Default)]
pub(crate) struct Faces {
    notes: HashMap<PathBuf, Face>,
    pictures: HashMap<PathBuf, (u64, Option<Arc<RenderImage>>)>,
    asked: HashSet<(PathBuf, Option<SystemTime>)>,
    wants: Vec<Want>,
    frame: u64,
}

impl Faces {
    fn ask(&mut self, path: &Path, at: Option<SystemTime>) {
        if self.asked.insert((path.to_path_buf(), at)) {
            self.wants.push(at.map_or_else(|| Want::Picture(path.to_path_buf()), |at| Want::Note(path.to_path_buf(), at)));
        }
    }

    /// A note's, as it was if it has been written since.
    fn note(&mut self, path: &Path, at: SystemTime) -> Option<Face> {
        let face = self.notes.get(path).cloned();
        if face.as_ref().is_none_or(|f| f.at != at) {
            self.ask(path, Some(at));
        }
        face
    }

    fn picture(&mut self, path: &Path) -> Option<Arc<RenderImage>> {
        match self.pictures.get_mut(path) {
            Some((seen, drawn)) => {
                *seen = self.frame;
                drawn.clone()
            }
            None => {
                self.ask(path, None);
                None
            }
        }
    }

    /// The frame is built: what it asked for.
    pub(in crate::shell) fn wanted(&mut self) -> Vec<Want> {
        self.frame += 1;
        std::mem::take(&mut self.wants)
    }

    /// Something in the vault changed: what could not be read before, a note on
    /// its way from iCloud, is asked for again.
    pub(in crate::shell) fn again(&mut self) {
        let Self { asked, notes, pictures, .. } = self;
        asked.retain(|(path, at)| match at {
            Some(at) => notes.get(path).is_some_and(|f| f.at == *at),
            None => pictures.contains_key(path),
        });
    }

    pub(in crate::shell) fn read(&mut self, path: PathBuf, at: SystemTime, words: String, picture: Option<PathBuf>) {
        self.notes.insert(path, Face { at, words: words.into(), picture });
    }

    /// A picture drawn, and those let go of for it.
    pub(in crate::shell) fn drew(&mut self, path: PathBuf, drawn: Option<Arc<RenderImage>>) -> Vec<Arc<RenderImage>> {
        self.pictures.insert(path, (self.frame, drawn));
        if self.pictures.len() <= KEPT.0 {
            return Vec::new();
        }
        let mut old: Vec<(u64, PathBuf)> = self.pictures.iter().filter(|(_, (seen, _))| seen + 2 < self.frame).map(|(p, (seen, _))| (*seen, p.clone())).collect();
        old.sort();
        old.truncate(self.pictures.len() - KEPT.1);
        old.into_iter()
            .filter_map(|(_, path)| {
                self.asked.remove(&(path.clone(), None));
                self.pictures.remove(&path)?.1
            })
            .collect()
    }
}

/// A picture small enough for a sheet.
pub(in crate::shell) fn small(path: &Path) -> Option<Arc<RenderImage>> {
    let (w, h, rgba) = crate::sys::picture_at_most(path, PICTURE)?;
    super::super::library::render_image(w, h, rgba)
}

// -- where they stand ---------------------------------------------------------

/// What stands in a place of the page.
#[derive(Clone, Copy)]
enum Thing<'a> {
    Folder(&'a Entry),
    Note(&'a Entry),
}

/// Piles or sheets side by side, as many as the column holds.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Grid {
    y: f32,
    x: f32,
    each: f32,
    apart: f32,
    across: usize,
    sheet: f32,
    tall: f32,
    count: usize,
}

impl Grid {
    fn of(col: &Col, y: f32, named: bool, count: usize) -> Self {
        let across = (((col.wide + APART) / (LEAST + APART)) as usize).max(1);
        let each = ((col.wide - (across - 1) as f32 * APART) / across as f32).floor().min(MOST);
        // What whole points leave over is between them, so the last ends where the column does.
        let apart = if across > 1 { (col.wide - across as f32 * each) / (across - 1) as f32 } else { 0. };
        let sheet = (each * TALL).round();
        Self { y, x: col.left, each, apart, across, sheet, tall: sheet + ROWS + if named { DOWN + NAME.1 } else { 0. }, count }
    }

    fn place(&self, ix: usize) -> (f32, f32) {
        (self.x + ((ix % self.across) as f32 * (self.each + self.apart)).round(), self.y + (ix / self.across) as f32 * self.tall)
    }

    fn end(&self) -> f32 {
        self.y + self.count.div_ceil(self.across) as f32 * self.tall
    }

    fn seen(&self, sight: &Sight) -> Range<usize> {
        let line = |y: f32| ((y - self.y) / self.tall).max(0.);
        let first = (line(sight.from).floor() as usize * self.across).min(self.count);
        first..(line(sight.to).ceil() as usize * self.across).clamp(first, self.count)
    }
}

/// How tall the assets' tray is, the room it has over it besides that under a sheet, its own room round what
/// lies in it, a tile's size and the room between two, and the least its name has.
const TRAY: f32 = 92.;
const TRAY_OVER: f32 = 6.;
const TRAY_IN: f32 = 12.;
const TILE: (f32, f32) = (92., 68.);
const TILE_GAP: f32 = 8.;
const TRAY_NAME: f32 = 128.;

/// Where a page's parts stand: its piles, its notes, each by itself, and last
/// the assets' tray, where it has one.
fn parts(col: &Col, from: f32, piles: usize, tray: bool, notes: usize) -> (Grid, Grid, Option<f32>) {
    let heaps = Grid::of(col, from, true, piles);
    let sheets = Grid::of(col, heaps.end(), false, notes);
    (heaps, sheets, tray.then(|| sheets.end() + if notes > 0 { TRAY_OVER } else { 0. }))
}

/// How the sheets under the top one lie: turned so far, in degrees, and moved.
const LIE: [[(f32, f32, f32); 2]; 4] = [[(-3.4, -3., 4.), (2.2, 4., 2.)], [(2.9, 3., 4.), (-1.9, -3., 2.)], [(-2.6, -4., 3.), (1.3, 3., 5.)], [(3.3, 4., 3.), (-1.2, -4., 4.)]];

/// The size the sheets under the top one are drawn at, and brought to theirs
/// as they are painted, so a window pulled wider makes no picture for each of
/// its widths. Drawn as paths they cost a pass over the whole window a frame.
const DRAWN: (f32, f32) = (200., 248.);

/// A sheet as it lies under another: its paper, and its edge.
fn lying(g: &Grid, (turn, x, y): (f32, f32, f32), paper: Hsla, edge: Hsla) -> [Svg; 2] {
    let k = g.each / DRAWN.0;
    let to = Transformation::rotate(radians(turn.to_radians())).with_scaling(size(k, k)).with_translation(point(px(x), px(y)));
    [("icons/home/sheet.svg", paper), ("icons/home/sheet-edge.svg", edge)].map(|(path, ink)| svg().path(path).absolute().left(px((g.each - DRAWN.0) / 2.)).top(px((g.sheet - DRAWN.1) / 2.)).w(px(DRAWN.0)).h(px(DRAWN.1)).text_color(ink).with_transformation(to))
}

// -- drawing them -------------------------------------------------------------

impl Front<'_> {
    /// What a page has: its piles, and its notes by themselves, those written
    /// last first. Set in order once for what was read of the vault.
    fn things(&self, at: &Option<PathBuf>) -> (Vec<Thing<'_>>, Vec<Thing<'_>>) {
        let Some(tree) = self.tree else { return Default::default() };
        let entry = at.as_ref().and_then(|p| entry_at(tree, p)).unwrap_or(tree);
        let (folds, files) = parted(entry);
        let order = self.page.order(at, self.read.as_ref(), folds, files);
        (order.0.iter().map(|ix| Thing::Folder(&folds[*ix])).collect(), order.1.iter().map(|ix| Thing::Note(&files[*ix])).collect())
    }

    /// Where a page's piles and sheets begin.
    fn below_title(&self) -> f32 {
        TOP + self.s.title_h() + UNDER_TITLE
    }

    fn laid(&self, at: &Option<PathBuf>, piles: usize, notes: usize) -> (Grid, Grid, Option<f32>) {
        // None is there before there is one: the sidebar has where they go.
        let tray = at.is_none() && self.assets.as_ref().is_some_and(|a| a.1 > 0);
        parts(&self.col, self.below_title(), piles, tray, notes)
    }

    pub(super) fn piles_page(&self, at: &Option<PathBuf>, shows: bool, window: &mut Window, cx: &mut App) -> AnyElement {
        let Some(tree) = self.tree else { return div().into_any_element() };
        let theme = cx.theme().clone();
        let scroll = self.page.scroll(at);
        if shows {
            self.scrollers.name(&scroll);
        }
        let (piles, notes) = self.things(at);
        let (heaps, sheets, tray) = self.laid(at, piles.len(), notes.len());
        if shows {
            self.keep_pile_named(&piles, &notes, &heaps, &sheets);
        }
        let sight = Sight::of(&scroll);
        let mut out: Vec<AnyElement> = Vec::new();
        if sight.sees(0., self.below_title()) {
            let head = match at {
                None => div().absolute().left_0().w_full().top(px(TOP)).h(px(self.s.title_h())).child(self.title(shows, window, cx)),
                Some(path) => {
                    let (icon, name) = (folder_icon(path, self.s.head_icon, &theme, cx), vault_name(path));
                    let tall = self.s.head.1;
                    div().absolute().left_0().w_full().top(px(MIDDLE - tall / 2.)).h(px(tall)).child(self.head(path, icon, name, true, shows, &theme))
                }
            };
            out.push(head.into_any_element());
        }
        // Until the disk has said when each was written there is no order to
        // stand them in.
        if let Some(read) = &self.read {
            let mut standing = div().absolute().inset_0();
            for (grid, all) in [(&heaps, &piles), (&sheets, &notes)] {
                for ix in grid.seen(&sight) {
                    standing = standing.child(self.pile(all[ix], ix, grid, read, shows, &theme, cx));
                }
            }
            if let Some(y) = tray.filter(|y| sight.sees(*y, TRAY)) {
                standing = standing.children(self.tray(y, shows, &theme));
            }
            out.push(crate::widgets::page_in(format!("{}-piles-{}", self.key, tree.path.display()), standing));
        }
        let mut tall = tray.map_or(sheets.end(), |y| y + TRAY + 8.);
        if piles.is_empty() && notes.is_empty() {
            let from = tray.map_or(self.below_title() + 90., |y| y + TRAY + 40.);
            tall = from + 60.;
            out.push(div().absolute().left_0().w_full().top(px(from)).flex().justify_center().child(self.says(t("Folders and notes go here…"), &theme)).into_any_element());
        }
        self.stand(at.as_deref().unwrap_or(Path::new("vault")), out, tall, &scroll, at.is_some())
    }

    /// Where the one being named stands, for the page to keep it in sight.
    fn keep_pile_named(&self, piles: &[Thing], notes: &[Thing], heaps: &Grid, sheets: &Grid) {
        let naming = self.naming.borrow();
        let Some((path, _)) = naming.as_ref() else { return };
        for (all, grid) in [(piles, heaps), (notes, sheets)] {
            if let Some(ix) = all.iter().position(|(Thing::Folder(e) | Thing::Note(e))| e.path == *path) {
                self.named.set(Some((grid.place(ix).1, grid.tall)));
            }
        }
    }

    /// A pile with its folder's name under it, or a note's sheet by itself.
    #[allow(clippy::too_many_arguments)]
    fn pile(&self, thing: Thing, ix: usize, g: &Grid, read: &Read, shows: bool, theme: &Theme, cx: &mut App) -> AnyElement {
        let (x, y) = g.place(ix);
        let muted = theme.muted_foreground;
        // What it is, the note on top, what its name wears, and how many it holds.
        let (path, top, icon, name, count) = match thing {
            Thing::Folder(e) => (e.path.as_path(), read.newest.get(&e.path).map(PathBuf::as_path), Some(folder_icon(&e.path, 16., theme, cx)), e.name.clone(), self.page.holds(e)),
            Thing::Note(e) => (e.path.as_path(), Some(e.path.as_path()), None, String::new(), 1),
        };
        let alone = matches!(thing, Thing::Note(_));
        let light = format!("{}-pile-{}", self.key, path.display());
        let held = self.pressed.as_deref() == Some(path) || self.stands_on(alone, path) && shows;
        let by = lit(&light).max(crate::widgets::chosen(&light, held));
        let ground = card_ground(theme);
        let dark = theme.mode.is_dark();
        let ground = mix(ground, ground.blend(theme.primary.opacity(if dark { 0.08 } else { 0.04 })), by);
        let edge = mix(theme.border, theme.primary.opacity(if dark { 0.7 } else { 0.75 }), by);
        let under = if alone { 0 } else { count.saturating_sub(1).min(2) };
        let lie = LIE[ix % LIE.len()];
        let (paper, line) = (card_ground(theme), theme.border);
        let press = if alone { Ask::Open(path.to_path_buf()) } else { Ask::Go(Some(path.to_path_buf())) };
        let into = (!alone).then(|| path.to_path_buf());
        let field = if shows { self.field(path) } else { None };
        let (field, title) = if alone { (None, field) } else { (field, None) };
        let (open, menu, asked) = (self.on.clone(), self.on.clone(), path.to_path_buf());
        let ink = if dark { black() } else { theme.foreground };
        let shadow = |down: f32, blur: f32, spread: f32, a: f32| BoxShadow { color: ink.opacity(a), offset: point(px(0.), px(down)), blur_radius: px(blur), spread_radius: px(spread), inset: false };
        let sheet = div()
            .absolute()
            .top_0()
            .left_0()
            .w(px(g.each))
            .h(px(g.sheet))
            .rounded(px(ROUND))
            .border_1()
            .border_color(edge)
            // A folder with nothing in it is a place for paper, and no paper.
            .when(alone || count > 0, |d| d.bg(ground).shadow(vec![shadow(9., 22., -9., if dark { 0.5 } else { 0.13 }), shadow(1., 2., 0., if dark { 0.25 } else { 0.05 })]))
            .children(top.map(|note| self.sheet(note, read, title, ground, theme)));
        let el = div()
            .id(ElementId::Name(light.clone().into()))
            .absolute()
            .left(px(x))
            .top(px(y))
            .w(px(g.each))
            .h(px(g.tall - ROWS))
            .cursor_pointer()
            .child(hover_layer(light))
            .on_click(move |_, window, cx| {
                swallow_click(window, cx);
                open(press.clone(), window, cx);
            })
            .on_mouse_down(MouseButton::Right, move |ev: &MouseDownEvent, window, cx| {
                swallow_click(window, cx);
                menu(Ask::Menu(asked.clone(), ev.position), window, cx);
            })
            .when_some(self.drags, |d, drag| d.on_drag(drag(path), |drag: &TreeDrag, _, _, cx| cx.new(|_| drag.clone())))
            // They come out a little as the pointer is on them.
            .children(lie[2 - under..].iter().flat_map(|(turn, x, y)| lying(g, (turn * (1. + 0.6 * by), x * (1. + 0.9 * by), *y), paper, line)))
            .child(sheet)
            .when(!alone, |d| {
                d.child(
                    h_flex()
                        .absolute()
                        .left(px(3.))
                        .right(px(3.))
                        .bottom_0()
                        .h(px(NAME.1))
                        .gap(px(7.))
                        .children(icon)
                        .child(self.written(name, field, NAME, theme))
                        .child(div().flex_shrink_0().text_size(px(self.s.small)).text_color(muted).child(count.to_string())),
                )
            });
        self.lands(el, into, theme).into_any_element()
    }

    /// A name in the words' face, on one line, or the field it is written in.
    fn written(&self, name: String, field: Option<AnyElement>, Line(size, line): Line, theme: &Theme) -> Div {
        let place = div().flex_1().min_w_0().text_size(px(size)).line_height(px(line)).font(Font { weight: FontWeight::BOLD, ..self.look.words() });
        match field {
            Some(field) => place.flex().child(field),
            None => place.truncate().child(self.look.styled_at(name, theme.foreground, FontWeight::BOLD)),
        }
    }

    /// What of a note its sheet shows.
    fn sheet(&self, note: &Path, read: &Read, title: Option<AnyElement>, ground: Hsla, theme: &Theme) -> AnyElement {
        let at = read.times.get(note).copied();
        let face = self.faces.zip(at).and_then(|(faces, at)| faces.borrow_mut().note(note, at));
        let picture = face.as_ref().and_then(|f| f.picture.as_deref()).map(|p| (p.to_path_buf(), self.faces.and_then(|faces| faces.borrow_mut().picture(p))));
        let coming = self.coming.as_deref() == Some(note);
        let words = face.map(|f| f.words).filter(|w| !w.is_empty());
        let bare = words.is_none();
        let fade = linear_gradient(180., linear_color_stop(ground.opacity(0.), 0.), linear_color_stop(ground, 0.9));
        v_flex()
            .size_full()
            .px(px(PAD))
            .pt(px(11.))
            .child(match title {
                Some(field) => self.written(String::new(), Some(field), TITLE, theme).flex_none().w_full(),
                None => div().flex_shrink_0().text_size(px(TITLE.0)).line_height(px(TITLE.1)).font(Font { weight: FontWeight::BOLD, ..self.look.words() }).overflow_hidden().text_ellipsis().line_clamp(2).child(self.look.styled_at(vault::title(note), theme.foreground, FontWeight::BOLD)),
            })
            .when_some(words, |d, words| {
                let words = div().relative().mt(px(5.)).overflow_hidden().text_size(px(WORDS.0)).line_height(px(WORDS.1)).child(self.look.styled(words, theme.muted_foreground));
                // Three lines over a picture; else all there is room for, the last of it going.
                d.child(if picture.is_some() { words.flex_shrink_0().max_h(px(3. * WORDS.1)).text_ellipsis().line_clamp(3) } else { words.flex_1().min_h_0().child(div().absolute().left_0().right_0().bottom_0().h(px(2. * WORDS.1)).bg(fade)) })
            })
            .map(|d| match picture {
                Some((path, drawn)) => d.child(div().flex_1().min_h_0().mt(px(8.)).rounded(px(4.)).bg(theme.foreground.opacity(0.05)).children(drawn.map(|drawn| super::super::library::fade_keyed(format!("sheet-{}", path.display()), img(drawn).size_full().rounded(px(4.)).object_fit(ObjectFit::Cover))))),
                None if bare => d.child(div().flex_1()),
                None => d,
            })
            .child(h_flex().flex_shrink_0().h(px(31.)).text_size(px(11.)).text_color(theme.muted_foreground).child(div().flex_1().min_w_0().truncate().children(at.map(day_and_time))).when(coming, |d| d.child(super::super::library::coming(13., theme.foreground))))
            .into_any_element()
    }

    /// The assets: a tray sunk in the page, their name at its left and as many
    /// of them beside it as it holds whole, a picture as itself and any other
    /// file as its icon. All of it is one press, to their page.
    fn tray(&self, y: f32, shows: bool, theme: &Theme) -> Option<AnyElement> {
        let (dir, (shelves, count, _)) = (self.assets_dir()?, self.assets?);
        let col = &self.col;
        let light = format!("{}-tray", self.key);
        let held = self.stands_on(false, &dir) && shows;
        let by = lit(&light).max(crate::widgets::chosen(&light, held));
        let ink = theme.foreground;
        let dark = theme.mode.is_dark();
        let ground = ink.opacity(if dark { 0.045 } else { 0.035 } + 0.03 * by);
        let fits = (((col.wide - 2. * TRAY_IN - TRAY_NAME + TILE_GAP) / (TILE.0 + TILE_GAP)) as usize).min(12);
        let tile = |(path, of): &(PathBuf, FileType)| {
            let picture = *of == FileType::Picture && !path.extension().is_some_and(|e| e.eq_ignore_ascii_case("svg"));
            let drawn = if picture { self.faces.and_then(|faces| faces.borrow_mut().picture(path)) } else { None };
            div()
                .w(px(TILE.0))
                .h(px(TILE.1))
                .flex_shrink_0()
                .rounded(px(6.))
                .bg(ink.opacity(0.05))
                .flex()
                .items_center()
                .justify_center()
                .children((!picture).then(|| crate::file_icons::of_file(&vault_name(path), dark, 26.)))
                .children(drawn.map(|drawn| super::super::library::fade_keyed(format!("tray-{}", path.display()), img(drawn).size_full().rounded(px(6.)).object_fit(ObjectFit::Cover))))
        };
        // The pictures first, which say the most.
        let files = shelves.iter().flat_map(|(_, files)| files);
        let (pictures, rest): (Vec<_>, Vec<_>) = files.partition(|(_, of)| *of == FileType::Picture);
        let open = self.on.clone();
        Some(
            h_flex()
                .id(ElementId::Name(light.clone().into()))
                .absolute()
                .left(px(col.left))
                .top(px(y))
                .w(px(col.wide))
                .h(px(TRAY))
                .px(px(TRAY_IN))
                .rounded(px(12.))
                .bg(ground)
                .cursor_pointer()
                .child(hover_layer(light))
                .on_mouse_down(MouseButton::Right, |_, window, cx| swallow_click(window, cx))
                .on_click(move |_, window, cx| {
                    swallow_click(window, cx);
                    open(Ask::Go(Some(dir.clone())), window, cx);
                })
                .child(
                    v_flex().flex_1().min_w(px(TRAY_NAME - TRAY_IN)).pl(px(4.)).gap(px(3.)).child(h_flex().gap(px(8.)).child(Icon::default().path("icons/image.svg").with_size(px(17.)).flex_shrink_0().text_color(theme.muted_foreground)).child(div().min_w_0().truncate().text_size(px(14.)).font_weight(FontWeight::SEMIBOLD).text_color(ink).child(t("Assets")))).child(div().pl(px(25.)).text_size(px(self.s.small)).text_color(theme.muted_foreground).child(count.to_string())),
                )
                .child(h_flex().flex_shrink_0().gap(px(TILE_GAP)).children(pictures.into_iter().chain(rest).take(fits).map(tile)))
                .into_any_element(),
        )
    }

    /// Everywhere the keys can stand on a page of piles.
    pub(super) fn pile_stops(&self, at: &Option<PathBuf>) -> Vec<Stop> {
        let (piles, notes) = self.things(at);
        let (heaps, sheets, tray) = self.laid(at, piles.len(), notes.len());
        let mut out: Vec<Stop> = Vec::new();
        for (grid, all) in [(heaps, piles), (sheets, notes)] {
            out.extend(all.iter().enumerate().map(|(ix, thing)| {
                let (Thing::Folder(e) | Thing::Note(e)) = thing;
                let (x, y) = grid.place(ix);
                Stop { path: e.path.clone(), card: matches!(thing, Thing::Note(_)), at: [x, y, grid.each, grid.tall] }
            }));
        }
        out.extend(tray.zip(self.assets_dir()).map(|(y, path)| Stop { path, card: false, at: [self.col.left, y, self.col.wide, TRAY] }));
        out.sort_by(|a, b| a.at[1].total_cmp(&b.at[1]).then(a.at[0].total_cmp(&b.at[0])));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::{parts, Faces, KEPT};
    use crate::shell::contents::{Col, PILES};
    use std::path::Path;
    use std::time::{Duration, SystemTime};

    #[test]
    fn piles_fill_the_column_at_every_width() {
        for page in (360..2600).step_by(23) {
            let col = Col::of(page as f32, false, &PILES);
            let (heaps, sheets, tray) = parts(&col, 90., 7, true, 5);
            assert!(sheets.y >= heaps.end() && tray.is_some_and(|y| y >= sheets.end()) && heaps.each >= 120., "{page}: {heaps:?}");
            for grid in [heaps, sheets] {
                for ix in 0..grid.count {
                    let (x, y) = grid.place(ix);
                    assert!(x >= col.left && x + grid.each <= col.left + col.wide + 0.5 && y + grid.tall <= grid.end() + 0.5, "{page}: {grid:?}");
                }
                // The last of a full row ends on the column's edge.
                if grid.across > 1 {
                    assert!((grid.place(grid.across - 1).0 + grid.each - col.left - col.wide).abs() < 1.);
                }
            }
        }
    }

    #[test]
    fn a_note_written_since_is_read_again_and_shown_as_it_was_till_then() {
        let mut faces = Faces::default();
        let (note, at) = (Path::new("/v/n.md"), SystemTime::UNIX_EPOCH);
        assert!(faces.note(note, at).is_none() && faces.note(note, at).is_none());
        assert_eq!(faces.wanted().len(), 1, "asked for once");
        faces.read(note.into(), at, "words".into(), None);
        let later = at + Duration::from_secs(1);
        assert_eq!(faces.note(note, later).unwrap().words.as_ref(), "words");
        assert_eq!(faces.wanted().len(), 1);
        // Not read, being on its way: asked for again once the vault changes.
        faces.again();
        faces.note(note, later);
        assert_eq!(faces.wanted().len(), 1);
    }

    #[test]
    fn pictures_seen_long_ago_are_let_go_of() {
        let mut faces = Faces::default();
        for i in 0..KEPT.0 + 1 {
            faces.wanted();
            faces.drew(format!("/v/{i}.png").into(), None);
        }
        assert_eq!(faces.pictures.len(), KEPT.1);
        assert!(faces.pictures.contains_key(Path::new(&format!("/v/{}.png", KEPT.0))) && !faces.pictures.contains_key(Path::new("/v/0.png")));
    }
}
