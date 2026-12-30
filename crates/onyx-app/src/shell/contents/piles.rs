//! The page as a Mac and an iPad have it: each folder a pile of paper with
//! the note written last on top, as wide as the window has room for; the notes
//! in no folder slips lying on the page, read at a glance; and at the window's
//! foot, whatever the page has been scrolled to, the shelf of the assets, which
//! are no notes (`docs/window.md`, The vault's page). The sidebar beside it has
//! the names; here is how they look.
//!
//! A sheet shows the note's title, its first lines and its first picture.
//! Those are read, and the pictures cut to the box they are drawn in, off the
//! window's thread, for what is near the view alone (`Faces`): a frame asks for
//! what it has not, and is drawn again once that is there. A picture is never
//! left to fill a box by itself: gpui draws one whose shape is not the box's
//! past the box's edges.

use std::collections::HashSet;

use crate::note::still::{self, Picture, Sheet, Top};
use file_core::notes::Width;

use crate::shell::swipe::Left;
use super::*;

/// What a page of piles is measured by.
#[derive(Clone, Copy)]
pub(crate) struct Pile {
    /// A folder's own heading's top, and the room under it.
    pub(super) top: f32,
    under_title: f32,
    /// The garden beside the vault's name, how tall; and the greeting's line under
    /// them: the room over it, how tall it is and the room under it.
    band: f32,
    greets: [f32; 3],
    /// The least a pile is wide, the most, the room between two, and between
    /// two rows.
    least: f32,
    most: f32,
    apart: f32,
    rows: f32,
    /// From a sheet to its folder's name, that name's line, and its icon.
    pub(super) down: f32,
    pub(super) name: Line,
    icon: f32,
    /// A sheet: its corners, its own room at the sides and over its title, the
    /// size its note's words are set at, and its day's line at its foot.
    pub(super) round: f32,
    pad: f32,
    over: f32,
    text: f32,
    pub(super) day: (f32, f32),
    /// A slip: its title and its words, how tall, the least it is wide, the room
    /// between two, its own room at the sides and over its title, and its
    /// picture.
    title: Line,
    words: Line,
    lines: usize,
    slip: (f32, f32),
    slip_gap: f32,
    pub(super) slip_in: (f32, f32),
    slip_picture: f32,
    /// On the assets' shelf: the least room their name has, its size and its
    /// icon's.
    shelf: (f32, f32, f32),
}

impl Pile {
    /// The size a folder's name is written in under its pile.
    pub fn name_px(&self) -> f32 {
        self.name.0
    }

    /// A note's on its sheet, and on a slip.
    pub fn title_px(&self, slip: bool) -> f32 {
        if slip { self.title.0 } else { self.text * onyx_core::rhythm::TITLE }
    }
}

/// The main window's.
pub(crate) const WIDE: Pile = Pile {
    top: 10.,
    under_title: 22.,
    band: 108.,
    greets: [12., 34., 26.],
    least: 164.,
    most: 244.,
    apart: 30.,
    rows: 26.,
    down: 15.,
    name: Line(14., 20.),
    icon: 16.,
    round: 7.,
    pad: 13.,
    over: 11.,
    text: 10.,
    day: (11., 31.),
    title: Line(14., 19.),
    words: Line(12., 19.),
    lines: 2,
    slip: (104., 296.),
    slip_gap: 16.,
    slip_in: (16., 13.),
    slip_picture: 76.,
    shelf: (150., 14., 17.),
};

/// The menu bar note's, whose page is small.
pub(crate) const LITTLE: Pile = Pile {
    top: 6.,
    under_title: 12.,
    band: 74.,
    greets: [6., 24., 12.],
    least: 112.,
    most: 170.,
    apart: 18.,
    rows: 16.,
    down: 9.,
    name: Line(12., 17.),
    icon: 14.,
    round: 6.,
    pad: 10.,
    over: 8.,
    text: 8.,
    day: (9.5, 23.),
    title: Line(12., 16.),
    words: Line(10., 15.),
    lines: 2,
    slip: (78., 260.),
    slip_gap: 10.,
    slip_in: (12., 9.),
    slip_picture: 58.,
    shelf: (150., 14., 17.),
};

/// An iPhone's, two side by side.
pub(crate) const HAND: Pile = Pile {
    top: 4.,
    under_title: 16.,
    band: 0.,
    greets: [0.; 3],
    least: 128.,
    most: 236.,
    apart: 18.,
    rows: 24.,
    down: 12.,
    name: Line(16., 22.),
    icon: 19.,
    round: 8.,
    pad: 13.,
    over: 11.,
    text: 10.5,
    day: (12.5, 32.),
    title: Line(17., 23.),
    words: Line(14., 21.),
    lines: 1,
    slip: (90., 280.),
    slip_gap: 10.,
    slip_in: (15., 11.),
    slip_picture: 64.,
    shelf: (150., 14., 17.),
};

/// An iPad's: the main window's, for a finger.
pub(crate) const PAD: Pile = Pile {
    top: 10.,
    under_title: 24.,
    band: 112.,
    greets: [10., 44., 24.],
    least: 144.,
    most: 244.,
    apart: 26.,
    rows: 28.,
    down: 14.,
    name: Line(16., 22.),
    icon: 19.,
    round: 8.,
    pad: 13.,
    over: 11.,
    text: 10.5,
    day: (12.5, 32.),
    title: Line(16.5, 22.),
    words: Line(13.5, 20.),
    lines: 2,
    slip: (112., 270.),
    slip_gap: 14.,
    slip_in: (16., 13.),
    slip_picture: 84.,
    shelf: (0., 16., 19.),
};

/// How tall a sheet stands by its width.
const TALL: f32 = 1.24;
/// The covers kept: past the most, those seen longest ago go.
const KEPT: (usize, usize) = (90, 60);
/// A phone has less room for them, and shows fewer.
const KEPT_IN_HAND: (usize, usize) = (48, 32);
/// The sheets kept laid out, some 200 KB each: past the most, those seen longest
/// ago go, and are laid out again where the page comes back to them.
const SHEETS: (usize, usize) = (96, 64);

/// The shape a picture is cut to, for where it is drawn: as it is on a sheet,
/// but of a tall one no more than a sheet's length; a square; or all of it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) enum Cut {
    Sheet,
    Square,
    Whole,
    /// As wide as a column of the gallery (`pages.rs`), in its own shape.
    Column,
}

/// How tall a picture is on a sheet by its width, at the most.
const TALLEST: f32 = 1.4;

impl Cut {
    /// Its box in pixels for a picture of a size, at twice the most it is drawn at.
    fn px(self, (w, h): (u32, u32)) -> (u32, u32) {
        match self {
            Cut::Sheet => (456, (456. * (h as f32 / w.max(1) as f32).min(TALLEST)).ceil().max(1.) as u32),
            Cut::Square => (168, 168),
            Cut::Whole => (420, 420),
            Cut::Column => (480, (480. * upright(w, h)).round() as u32),
        }
    }
}

/// How tall a picture stands in the gallery by its width: its own shape, but
/// for one so wide or so tall that it would be a strip.
pub(in crate::shell) fn upright(w: u32, h: u32) -> f32 {
    (h as f32 / w.max(1) as f32).clamp(0.5, 1.5)
}

/// The same of any file: a page upright, a film and a slide on their sides, and
/// what has nothing to be seen of it low. A picture whose size is not known
/// has the usual one's.
pub(super) fn shape(of: FileType, known: Option<f32>) -> f32 {
    match of {
        FileType::Picture => known.unwrap_or(0.75),
        FileType::Video | FileType::PowerPoint => 0.5625,
        _ if has_cover(of) => 1.3,
        _ => 0.5,
    }
}

// -- what a sheet shows -------------------------------------------------------

/// A picture on a sheet: its file, its own size in points, and the width asked
/// for it in the note.
#[derive(Clone)]
struct Shown {
    path: PathBuf,
    size: (f32, f32),
    asked: Option<Width>,
}

impl Shown {
    /// How wide and how tall it stands in a column of a sheet whose words are
    /// `k` of their size in the note.
    fn at(&self, column: f32, k: f32) -> (f32, f32) {
        let w = match self.asked {
            Some(Width::Px(w)) => w as f32 * k,
            Some(Width::Share(of)) => column * of as f32 / 100.,
            None => self.size.0 * k,
        };
        let w = w.clamp(8., column.max(8.)).round();
        (w, (w * (self.size.1 / self.size.0.max(1.)).min(TALLEST)).round().max(2.))
    }
}

/// A note's first words on one line, the top of it, and its first picture, as it
/// was when written `at`.
#[derive(Clone)]
struct Face {
    at: SystemTime,
    words: SharedString,
    /// The top of it, and the line in that of the picture drawn there.
    top: Rc<(Top, Option<usize>)>,
    /// The picture that stands on its sheet, and the one a slip has.
    picture: Option<Shown>,
    first: Option<PathBuf>,
}

/// What was read of a note, off the window's thread.
pub(crate) struct Leaf {
    path: PathBuf,
    at: SystemTime,
    words: String,
    top: Top,
    picture: Option<(usize, Shown)>,
    first: Option<PathBuf>,
}

impl Leaf {
    fn read(root: &Path, path: PathBuf, at: SystemTime, files: &Arc<Vec<PathBuf>>) -> Option<Self> {
        let text = vault::at_hand(&path).then(|| vault::read(&path).ok()).flatten()?;
        let name = vault::title(&path);
        let top = still::top(&text, &name);
        let picture = top.pictures.iter().find_map(|(line, link, asked)| {
            let path = onyx_core::first::picture_at(root, &path, link, files)?;
            let size = size_of(&path)?;
            Some((*line, Shown { path, size, asked: *asked }))
        });
        let first = picture.as_ref().map(|(_, p)| p.path.clone()).or_else(|| onyx_core::first::picture(root, &path, &text, files).filter(|p| size_of(p).is_some()));
        Some(Self { words: onyx_core::first::words(&text, &name), path, at, top, picture, first })
    }
}

/// What a frame has not and asks for.
enum Want {
    Note(PathBuf, SystemTime),
    Picture(PathBuf, Cut),
}

/// A picture as it was drawn small: when it was last seen, when its file was
/// written, and itself, none where it could not be.
struct Cover {
    seen: u64,
    at: Option<SystemTime>,
    drawn: Option<Arc<RenderImage>>,
}

/// What was read for the page.
#[derive(Default)]
pub(crate) struct Faces {
    notes: HashMap<PathBuf, Face>,
    /// The notes' tops as sheets show them, and when each was last seen.
    sheets: HashMap<PathBuf, (u64, Rc<Sheet>)>,
    covers: HashMap<(PathBuf, Cut), Cover>,
    notes_asked: HashSet<(PathBuf, SystemTime)>,
    covers_asked: HashSet<(PathBuf, Cut)>,
    wants: Vec<Want>,
    frame: u64,
}

impl Faces {
    /// A note's, as it was if it has been written since.
    fn note(&mut self, path: &Path, at: SystemTime) -> Option<Face> {
        let face = self.notes.get(path).cloned();
        if face.as_ref().is_none_or(|f| f.at != at) {
            if self.notes_asked.insert((path.to_path_buf(), at)) {
                self.wants.push(Want::Note(path.to_path_buf(), at));
            }
        }
        face
    }

    /// A file's cover, cut to a shape; none until it is drawn, and none ever
    /// for what cannot be.
    fn cover(&mut self, path: &Path, cut: Cut) -> Option<Arc<RenderImage>> {
        let key = (path.to_path_buf(), cut);
        if let Some(cover) = self.covers.get_mut(&key) {
            cover.seen = self.frame;
            return cover.drawn.clone();
        }
        if self.covers_asked.insert(key) {
            self.wants.push(Want::Picture(path.to_path_buf(), cut));
        }
        None
    }

    /// Whether there is no cover to wait for: it was tried and there is none.
    fn bare(&self, path: &Path, cut: Cut) -> bool {
        self.covers.get(&(path.to_path_buf(), cut)).is_some_and(|c| c.drawn.is_none())
    }

    /// The frame is built: what it asked for.
    fn wanted(&mut self) -> Vec<Want> {
        self.frame += 1;
        std::mem::take(&mut self.wants)
    }

    /// Something in the vault changed: what could not be read before, a note on
    /// its way from iCloud, is asked for again.
    pub(crate) fn again(&mut self) {
        let Self { notes, notes_asked, covers, covers_asked, .. } = self;
        notes_asked.retain(|(path, at)| notes.get(path).is_some_and(|f| f.at == *at));
        covers.retain(|_, c| c.drawn.is_some());
        covers_asked.retain(|key| covers.contains_key(key));
    }

    /// The files whose covers are kept, and when each was written as it was drawn.
    pub(in crate::shell) fn held(&self) -> Vec<(PathBuf, Option<SystemTime>)> {
        self.covers.iter().map(|((path, _), c)| (path.clone(), c.at)).collect()
    }

    /// Files written since, or gone: their covers let go of, to be drawn anew.
    pub(in crate::shell) fn stale(&mut self, paths: &[PathBuf]) -> Vec<Arc<RenderImage>> {
        self.covers_asked.retain(|(p, _)| !paths.contains(p));
        self.covers.extract_if(|(p, _), _| paths.contains(p)).filter_map(|(_, c)| c.drawn).collect()
    }

    fn read(&mut self, leaf: Leaf) {
        self.sheets.remove(&leaf.path);
        let top = Rc::new((leaf.top, leaf.picture.as_ref().map(|p| p.0)));
        self.notes.insert(leaf.path, Face { at: leaf.at, words: leaf.words.into(), top, picture: leaf.picture.map(|p| p.1), first: leaf.first });
    }

    /// The top of a note laid out as the note is drawn, as a sheet of it shows:
    /// a slip has its words alone. Past the most, those seen longest ago go.
    fn sheet(&mut self, note: &Path, top: &(Top, Option<usize>)) -> Rc<Sheet> {
        if let Some((seen, sheet)) = self.sheets.get_mut(note) {
            *seen = self.frame;
            return sheet.clone();
        }
        let sheet = Rc::new(Sheet::new(&top.0, top.1));
        self.sheets.insert(note.to_path_buf(), (self.frame, sheet.clone()));
        if self.sheets.len() > SHEETS.0 {
            let mut old: Vec<(u64, PathBuf)> = self.sheets.iter().filter(|(_, (seen, _))| seen + 2 < self.frame).map(|(p, (seen, _))| (*seen, p.clone())).collect();
            old.sort_unstable();
            old.iter().take(self.sheets.len() - SHEETS.1).for_each(|(_, p)| drop(self.sheets.remove(p)));
        }
        sheet
    }

    /// A cover drawn, and those let go of for it.
    fn drew(&mut self, key: (PathBuf, Cut), at: Option<SystemTime>, drawn: Option<Arc<RenderImage>>) -> Vec<Arc<RenderImage>> {
        self.covers.insert(key, Cover { seen: self.frame, at, drawn });
        let kept = if crate::widgets::in_hand() { KEPT_IN_HAND } else { KEPT };
        if self.covers.len() <= kept.0 {
            return Vec::new();
        }
        let mut old: Vec<(u64, (PathBuf, Cut))> = self.covers.iter().filter(|(_, c)| c.seen + 2 < self.frame).map(|(k, c)| (c.seen, k.clone())).collect();
        old.sort_by_key(|(seen, _)| *seen);
        old.truncate(self.covers.len() - kept.1);
        old.into_iter()
            .filter_map(|(_, key)| {
                self.covers_asked.remove(&key);
                self.covers.remove(&key)?.drawn
            })
            .collect()
    }
}

/// A picture too small, across or down, to stand for a note.
const SPECK: u32 = 48;

/// A picture's size where it can stand for its note: it can be read and is no
/// speck. One on its way from iCloud, and a photo only the system reads, whose
/// size is not known here, are taken for one of the usual shape.
fn size_of(path: &Path) -> Option<(f32, f32)> {
    let usual = (1200., 900.);
    if !vault::at_hand(path) {
        return Some(usual);
    }
    match crate::sys::picture_size(path) {
        Some((w, h)) => (w.min(h) >= SPECK).then_some((w as f32, h as f32)),
        None => path.extension().is_some_and(|e| e.eq_ignore_ascii_case("heic") || e.eq_ignore_ascii_case("heif")).then_some(usual),
    }
}

/// A file's cover small enough for where it is drawn, and cut to its shape: a
/// picture itself, and of any other file its first page.
fn small(path: &Path, cut: Cut) -> Option<Arc<RenderImage>> {
    let picture = FileType::of(path) == FileType::Picture;
    let own = if picture { crate::sys::picture_size(path) } else { None };
    // The shape the gallery keeps room for, of a file whose size is not known.
    let usual = if cut == Cut::Column { (1000, (1000. * shape(FileType::of(path), None)) as u32) } else { (4, 3) };
    let (bw, bh) = cut.px(own.unwrap_or(usual));
    let most = if cut == Cut::Whole { bw } else {
        // Large enough that the box is filled by what is cut out of it.
        let fills = |(w, h): (u32, u32)| (w.max(h) as f32 * (bw as f32 / w.max(1) as f32).max(bh as f32 / h.max(1) as f32)).ceil() as u32;
        if picture { own.map_or(4 * bw, fills).clamp(bw.min(bh), 4096) } else { 2 * bw }
    };
    let (w, h, rgba) = if picture {
        // One the image reader has no eyes for, a photo of an iPhone's, the system draws.
        crate::sys::picture_at_most(path, most).or_else(|| crate::sys::file_cover(path, most))
    } else { crate::sys::file_cover(path, most) }?;
    let whole = image::RgbaImage::from_raw(w, h, rgba)?;
    let out = if cut == Cut::Whole {
        whole
    } else if cut == Cut::Column && !picture && w as f32 / h as f32 > 1.15 * bw as f32 / bh as f32 {
        // A page on its side stands whole in the middle of its room: cut to
        // it, it lost the ends of its title.
        let page = image::DynamicImage::ImageRgba8(whole).thumbnail(bw, bh).into_rgba8();
        let mut room = image::RgbaImage::new(bw, bh);
        image::imageops::overlay(&mut room, &page, ((bw - page.width().min(bw)) / 2) as i64, ((bh - page.height().min(bh)) / 2) as i64);
        room
    } else {
        let (x, y, cw, ch) = cut_of((w, h), (bw, bh), picture);
        let part = image::DynamicImage::ImageRgba8(whole).crop_imm(x, y, cw, ch);
        if cw > bw { part.thumbnail_exact(bw, bh) } else { part }.into_rgba8()
    };
    let (w, h) = out.dimensions();
    super::super::library::render_image(w, h, out.into_raw())
}

/// The part of a picture of one size that a box of another shape shows: its
/// middle, from side to side; and of a tall one its upper part, where a face,
/// a heading and a page's first words are.
fn cut_of((w, h): (u32, u32), (bw, bh): (u32, u32), picture: bool) -> (u32, u32, u32, u32) {
    let k = (w as f32 / bw as f32).min(h as f32 / bh as f32);
    let (cw, ch) = (((bw as f32 * k).round() as u32).clamp(1, w), ((bh as f32 * k).round() as u32).clamp(1, h));
    ((w - cw) / 2, if picture { (h - ch) / 4 } else { 0 }, cw, ch)
}

/// What the frame just built asked for: notes' tops and pictures drawn small,
/// off the window's thread, each shown as it comes. `mine` is where the view
/// keeps them, `files` the vault's own where the view has them listed.
pub(crate) fn read_faces<V: 'static>(faces: &RefCell<Faces>, root: Option<&Path>, files: impl FnOnce() -> Option<Vec<PathBuf>>, mine: fn(&mut V) -> &mut Faces, cx: &mut Context<V>) {
    let wants = faces.borrow_mut().wanted();
    let Some(root) = root.filter(|_| !wants.is_empty()).map(Path::to_path_buf) else { return };
    let mut notes = Vec::new();
    for want in wants {
        match want {
            Want::Note(path, at) => notes.push((path, at)),
            Want::Picture(path, cut) => {
                let task = cx.background_spawn({
                    let path = path.clone();
                    async move {
                        let _turn = crate::pictures::DECODING.acquire().await;
                        let at = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
                        (at, vault::at_hand(&path).then(|| small(&path, cut)).flatten())
                    }
                });
                cx.spawn(async move |this, cx| {
                    let (at, drawn) = task.await;
                    let _ = this.update(cx, |v, cx| {
                        let old = mine(v).drew((path, cut), at, drawn);
                        old.into_iter().for_each(|image| cx.drop_image(image, None));
                        cx.notify();
                    });
                })
                .detach();
            }
        }
    }
    if notes.is_empty() {
        return;
    }
    let files = files();
    let task = cx.background_spawn(async move {
        let files = Arc::new(files.unwrap_or_else(|| vault::asset_files(&root)));
        notes.into_iter().filter_map(|(path, at)| Leaf::read(&root, path, at, &files)).collect::<Vec<_>>()
    });
    cx.spawn(async move |this, cx| {
        let read = task.await;
        let _ = this.update(cx, |v, cx| {
            read.into_iter().for_each(|leaf| mine(v).read(leaf));
            cx.notify();
        });
    })
    .detach();
}

// -- where they stand ---------------------------------------------------------

/// What stands in a place of the page.
#[derive(Clone, Copy)]
pub(super) enum Thing<'a> {
    Folder(&'a Entry),
    Note(&'a Path),
    /// A note under a heading that says its day, or that it is of several: its foot says what that does not.
    Dated(&'a Path, bool),
}

impl<'a> Thing<'a> {
    pub(super) fn path(&self) -> &'a Path {
        match self {
            Thing::Folder(e) => &e.path,
            Thing::Note(path) | Thing::Dated(path, _) => path,
        }
    }
}

/// Piles, sheets or slips side by side, as many as the column holds.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(super) struct Grid {
    pub y: f32,
    x: f32,
    pub each: f32,
    apart: f32,
    across: usize,
    pub sheet: f32,
    pub tall: f32,
    pub count: usize,
}

impl Grid {
    /// Piles with their names under them, or a folder's notes, a sheet each.
    fn of(m: &Pile, col: &Col, y: f32, named: bool, count: usize) -> Self {
        let holds = (((col.wide + m.apart) / (m.least + m.apart)) as usize).max(1);
        let each = |across: usize| ((col.wide - (across - 1) as f32 * m.apart) / across as f32).floor();
        // A few that would leave a line short are wider, where they fill it so.
        let across = if count > 0 && count < holds && each(count) <= m.most { count } else { holds };
        let each = each(across).min(m.most);
        // What whole points leave over is between them, so the last ends where the column does.
        let apart = if across > 1 { (col.wide - across as f32 * each) / (across - 1) as f32 } else { 0. };
        let sheet = (each * TALL).round();
        Self { y, x: col.left, each, apart, across, sheet, tall: sheet + m.rows + if named { m.down + m.name.1 } else { 0. }, count }
    }

    /// Notes by the day they were written on, a sheet each, every day's as wide as the others'.
    pub fn sheets(m: &Pile, col: &Col, y: f32, count: usize) -> Self {
        let holds = (((col.wide + m.apart) / (m.least + m.apart)) as usize).max(1);
        Self { count, ..Self::of(m, col, y, false, count.max(holds)) }
    }

    /// Folders in a list, a row each.
    pub fn rows(m: &Pile, col: &Col, y: f32, count: usize) -> Self {
        let tall = 2. * (m.slip_in.1 + 1.) + m.name.1 + 18.;
        Self { y, x: col.left, each: col.wide, apart: 0., across: 1, sheet: tall, tall: tall + m.slip_gap, count }
    }

    /// Notes beside folders, a slip each.
    pub fn slips(m: &Pile, col: &Col, y: f32, count: usize) -> Self {
        let across = (((col.wide + m.slip_gap) / (m.slip.1 + m.slip_gap)) as usize).max(1);
        let each = ((col.wide - (across - 1) as f32 * m.slip_gap) / across as f32).floor();
        let apart = if across > 1 { (col.wide - across as f32 * each) / (across - 1) as f32 } else { 0. };
        Self { y, x: col.left, each, apart, across, sheet: m.slip.0, tall: m.slip.0 + m.slip_gap, count }
    }

    pub fn across(&self) -> usize {
        self.across
    }

    pub fn place(&self, ix: usize) -> (f32, f32) {
        (self.x + ((ix % self.across) as f32 * (self.each + self.apart)).round(), self.y + (ix / self.across) as f32 * self.tall)
    }

    pub fn end(&self) -> f32 {
        self.y + self.count.div_ceil(self.across) as f32 * self.tall
    }

    pub fn seen(&self, sight: &Sight) -> Range<usize> {
        let line = |y: f32| ((y - self.y) / self.tall).max(0.);
        let first = (line(sight.from).floor() as usize * self.across).min(self.count);
        first..(line(sight.to).ceil() as usize * self.across).clamp(first, self.count)
    }
}

/// The assets' shelf at the window's foot: how tall it is and a file on it, on
/// a page tall enough and on a low one; and the room between two.
const SHELF: (f32, f32) = (92., 60.);
const SHELF_LOW: (f32, f32) = (52., 32.);
const LOW: f32 = 560.;
const SHELF_GAP: f32 = 10.;

/// How tall the shelf is in a window so tall.
pub(crate) fn tray(tall: f32) -> f32 {
    if tall < LOW { SHELF_LOW.0 } else { SHELF.0 }
}

/// Where a page's parts stand: its piles, and its notes after them, slips where
/// there are folders to tell them from and sheets where there are none. And how
/// far down it goes.
pub(super) fn parts(m: &Pile, col: &Col, from: f32, piles: usize, notes: usize) -> (Grid, Grid, f32) {
    let heaps = Grid::of(m, col, from, true, piles);
    if piles == 0 {
        let sheets = Grid::of(m, col, from, false, notes);
        return (heaps, sheets, sheets.end());
    }
    let slips = Grid::slips(m, col, heaps.end() + if notes > 0 { 10. } else { 0. }, notes);
    (heaps, slips, slips.end())
}

/// Where the head of a vault's own page stands on a Mac: the garden, the name
/// beside it or under it, the greeting's line, and what is under them.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Crown {
    over: bool,
    title: f32,
    greets: f32,
    body: f32,
}

/// The least room beside the name the garden is drawn in.
const BESIDE: f32 = 150.;

impl Crown {
    fn of(m: &Pile, room: f32, title_h: f32) -> Self {
        let over = room < BESIDE;
        let title = if over { m.band + 2. } else { ((m.band - title_h) / 2.).round().max(0.) };
        let greets = (title + title_h).max(m.band) + m.greets[0];
        Self { over, title, greets, body: greets + m.greets[1] + m.greets[2] }
    }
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

/// Between a tile's mat and its name.
pub(super) const TILE_UNDER: f32 = 6.;

/// Lines and shapes, drawn at whatever size is asked.
fn is_drawing(path: &Path) -> bool {
    path.extension().is_some_and(|e| e.eq_ignore_ascii_case("svg"))
}

/// The kinds of file with something to be seen of them.
fn has_cover(of: FileType) -> bool {
    !matches!(of, FileType::Archive | FileType::Audio | FileType::Other)
}

// -- drawing them -------------------------------------------------------------

impl Front<'_> {
    /// The measures of a page of piles.
    pub(super) fn pile_of(&self) -> &Pile {
        &self.s.piles
    }

    /// What a page has: its piles, and its notes by themselves, those written
    /// last first. Set in order once for what was read of the vault.
    pub(super) fn things(&self, at: &Option<PathBuf>) -> (Vec<Thing<'_>>, Vec<Thing<'_>>) {
        let Some(tree) = self.tree else { return Default::default() };
        let entry = at.as_ref().and_then(|p| entry_at(tree, p)).unwrap_or(tree);
        let (folds, files) = parted(entry);
        let order = self.page.order(at, self.read.as_ref(), folds, files);
        (order.0.iter().map(|ix| Thing::Folder(&folds[*ix])).collect(), order.1.iter().map(|ix| Thing::Note(&files[*ix].path)).collect())
    }

    /// Where the head of the vault's own page stands.
    fn crown(&self, cx: &App) -> Crown {
        let m = self.pile_of();
        let crown = Crown::of(m, self.col.left + self.col.wide - self.name_end(cx), self.s.title_h());
        self.page.title_y.set(crown.title);
        self.page.row_y.set(crown.greets);
        crown
    }

    /// The vault's name with the garden at its right, gone into the page before
    /// the words, or over it where the name leaves it no room.
    fn crowned(&self, crown: &Crown, shows: bool, theme: &Theme, window: &mut Window, cx: &mut App) -> AnyElement {
        let (m, page) = (self.pile_of(), self.col.page);
        let end = self.col.left + self.col.wide + self.s.out;
        // While the vault's name is written the field has the whole line.
        let writes = self.root().is_some_and(|r| self.naming.borrow().as_ref().is_some_and(|(p, _)| p == r));
        let garden = (crown.over || !writes).then(|| garden::band(self.fig, page, end, m.band, self.ground, theme, self.view));
        let from = self.name_end(cx) + 10.;
        let fades = (m.band * 1.5).round();
        let into = (!crown.over && !writes).then(|| {
            [
                div().absolute().top_0().left_0().h(px(m.band)).w(px(from)).bg(self.ground),
                div().absolute().top_0().left(px(from)).h(px(m.band)).w(px(fades)).bg(linear_gradient(90., linear_color_stop(self.ground, 0.), linear_color_stop(self.ground.opacity(0.), 1.))),
            ]
        });
        let greeting = self.greeting.clone().map(|words| {
            let room = self.col.wide - self.tools;
            let size = (self.s.greet.0 * room / words_w(self.look, &words, self.s.greet.0, window).max(1.)).clamp(self.s.greet.0 * 0.75, self.s.greet.0);
            let tall = m.greets[1];
            div().absolute().left(px(self.col.left)).top(px(crown.greets)).w(px(room)).h(px(tall)).text_size(px(size)).line_height(px(tall)).truncate().opacity(self.gives).child(self.look.styled(words, theme.foreground))
        });
        div()
            .absolute()
            .left_0()
            .top_0()
            .w_full()
            .h(px(crown.body))
            .children(garden.map(|garden| div().absolute().left_0().top_0().w_full().child(garden)))
            .children(into.into_iter().flatten())
            .children(greeting)
            .child(div().absolute().left_0().w_full().top(px(crown.title)).h(px(self.s.title_h())).child(self.title(shows, cx)))
            .into_any_element()
    }

    /// Where a page's piles and sheets begin.
    fn below_title(&self, at: &Option<PathBuf>, cx: &App) -> f32 {
        if at.is_none() {
            return self.crown(cx).body;
        }
        // An iPhone's page of a folder has its heading alone, under the title row.
        if self.s.tabs {
            return self.s.head_room[0] + self.s.head.1 + self.pile_of().under_title;
        }
        self.pile_of().top + self.s.title_h() + self.pile_of().under_title
    }

    /// The assets' shelf on this page: the vault's own, where it has any. None is
    /// there before there is one: the sidebar has where they go.
    fn shelf_h(&self, at: &Option<PathBuf>) -> Option<(f32, f32)> {
        let has = at.is_none() && !self.s.tabs && self.assets.as_ref().is_some_and(|a| a.1 > 0);
        has.then_some(if self.tall < LOW { SHELF_LOW } else { SHELF })
    }

    pub(super) fn piles_page(&self, at: &Option<PathBuf>, shows: bool, window: &mut Window, cx: &mut App) -> AnyElement {
        let Some(tree) = self.tree else { return div().into_any_element() };
        let theme = cx.theme().clone();
        let scroll = self.page.scroll(at);
        if shows {
            self.scrollers.name(&scroll);
        }
        let (piles, notes) = self.things(at);
        let body = self.below_title(at, cx);
        let (heaps, sheets, end) = self.parts(body, piles.len(), notes.len());
        if shows {
            self.keep_pile_named(&piles, &notes, &heaps, &sheets);
        }
        let sight = Sight::of(&scroll);
        let mut out: Vec<AnyElement> = Vec::new();
        if sight.sees(0., body) {
            let head = match at {
                None => self.crowned(&self.crown(cx), shows, &theme, window, cx),
                Some(path) => {
                    let (icon, name) = (folder_icon(path, self.s.head_icon, &theme, cx), vault_name(path));
                    let tall = self.s.head.1;
                    // On the line the title's name has.
                    let middle = if self.s.tabs { self.s.head_room[0] + tall / 2. } else { self.s.head_middle() };
                    div().absolute().left_0().w_full().top(px(middle - tall / 2.)).h(px(tall)).child(self.head(path, icon, name, true, shows, &theme)).into_any_element()
                }
            };
            out.push(head);
        }
        // Until the disk has said when each was written there is no order to
        // stand them in.
        if let Some(read) = &self.read {
            let mut standing = div().absolute().inset_0();
            let left = self.room_of(&piles, &notes, &heaps, &sheets, end);
            let down = |grid: &Grid, ix: usize| {
                let (x, y) = grid.place(ix);
                (x, y + Left::of(&left, y))
            };
            for (grid, all) in [(&heaps, &piles), (&sheets, &notes)] {
                for ix in grid.seen(&sight) {
                    standing = standing.child(match all[ix] {
                        Thing::Note(path) if !piles.is_empty() || self.rows() => self.slip(path, down(grid, ix), grid.each, read, None, shows, &theme, cx),
                        Thing::Folder(e) if self.rows() => self.folder_row(e, down(grid, ix), grid, read, shows, &theme, cx),
                        thing => self.pile(thing, ix, grid, read, shows, &theme, cx),
                    });
                }
            }
            out.push(crate::widgets::page_in(format!("{}-piles-{}-{}", self.key, self.rows(), tree.path.display()), standing));
        }
        let mut tall = end;
        if piles.is_empty() && notes.is_empty() {
            let from = body + 90.;
            tall = from + 60.;
            out.push(div().absolute().left_0().w_full().top(px(from)).flex().justify_center().child(self.says(t("Folders and notes go here…"), &theme)).into_any_element());
        }
        let page = self.stand(at.as_deref().unwrap_or(Path::new("vault")), out, tall, &scroll, at.is_some());
        let Some(shelf) = self.shelf_h(at).and_then(|size| self.shelf_of_assets(size, shows, &theme, cx)) else { return page };
        // The page scrolls over it, never under it.
        v_flex().size_full().child(div().relative().flex_1().min_h_0().w_full().child(page)).child(shelf).into_any_element()
    }

    /// Where the one being named stands, for the page to keep it in sight.
    pub(super) fn keep_pile_named(&self, piles: &[Thing], notes: &[Thing], heaps: &Grid, sheets: &Grid) {
        let naming = self.naming.borrow();
        let Some((path, _)) = naming.as_ref() else { return };
        for (all, grid) in [(piles, heaps), (notes, sheets)] {
            if let Some(ix) = all.iter().position(|thing| thing.path() == path) {
                self.named.set(Some((grid.place(ix).1, grid.tall)));
            }
        }
    }

    /// A pile with its folder's name under it, or a note's sheet by itself.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn pile(&self, thing: Thing, ix: usize, g: &Grid, read: &Read, shows: bool, theme: &Theme, cx: &mut App) -> AnyElement {
        let m = *self.pile_of();
        let (x, y) = g.place(ix);
        let muted = theme.muted_foreground;
        // What it is, the note on top, what its name wears, and how many it holds.
        let (path, top, icon, name, count) = match thing {
            Thing::Folder(e) => (e.path.as_path(), read.newest.get(&e.path).map(PathBuf::as_path), Some(folder_icon(&e.path, self.pile_of().icon, theme, cx)), e.name.clone(), self.page.holds(e)),
            Thing::Note(path) | Thing::Dated(path, _) => (path, Some(path), None, String::new(), 1),
        };
        let alone = !matches!(thing, Thing::Folder(_));
        let foot = if let Thing::Dated(path, several) = thing { read.times.get(path).map(|at| self.when_and_where(path, *at, several)) } else { None };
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
            .rounded(px(m.round))
            .border_1()
            .border_color(edge)
            // A folder with nothing in it is a place for paper, and no paper.
            .when(alone || count > 0, |d| d.bg(ground).shadow(vec![shadow(9., 22., -9., if dark { 0.5 } else { 0.13 }), shadow(1., 2., 0., if dark { 0.25 } else { 0.05 })]))
            .children(top.map(|note| self.sheet(note, read, title, foot, g, ground, theme, cx)));
        let el = div()
            .id(ElementId::Name(light.clone().into()))
            .absolute()
            .left(px(x))
            .top(px(y))
            .w(px(g.each))
            .h(px(g.tall - m.rows))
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
                        .h(px(m.name.1))
                        .gap(px(7.))
                        .children(icon)
                        .child(self.written(name, field, m.name, theme))
                        .child(div().flex_shrink_0().text_size(px(self.s.small)).text_color(muted).child(count.to_string())),
                )
            });
        self.lands(el, into, theme).into_any_element()
    }

    /// A name in the words' face, on one line, or the field it is written in.
    pub(super) fn written(&self, name: String, field: Option<AnyElement>, Line(size, line): Line, theme: &Theme) -> Div {
        let place = div().flex_1().min_w_0().text_size(px(size)).line_height(px(line)).font(Font { weight: FontWeight::BOLD, ..self.look.words() });
        match field {
            Some(field) => place.flex().child(field),
            None => place.truncate().child(self.look.styled_at(name, theme.foreground, FontWeight::BOLD)),
        }
    }

    /// When a note was written, and what of it was read for its sheet, once it is
    /// here: of one whose contents are hidden nothing but the day.
    fn face(&self, note: &Path, read: &Read) -> (Option<SystemTime>, Option<Face>) {
        let at = read.times.get(note).copied();
        if self.covers.hides(note) {
            return (at, None);
        }
        (at, self.faces.zip(at).and_then(|(faces, at)| faces.borrow_mut().note(note, at)))
    }

    /// A picture's cover, once it is there; none at all of one that is hidden or
    /// cannot be drawn, which leaves no empty box.
    fn covered(&self, path: &Path, cut: Cut) -> Option<Option<Arc<RenderImage>>> {
        let faces = self.faces.filter(|_| !self.covers.hides(path))?;
        let drawn = faces.borrow_mut().cover(path, cut);
        (drawn.is_some() || !faces.borrow().bare(path, cut)).then_some(drawn)
    }

    /// The top of a note as the note is drawn, its words at a size, `most` tall
    /// at the most.
    pub(super) fn top_of(&self, note: &Path, read: &Read, size: f32, most: f32, ground: Hsla, theme: &Theme, cx: &mut App) -> Option<AnyElement> {
        let face = self.face(note, read).1?;
        let picture = face.picture.as_ref().and_then(|p| Some((p.clone(), self.covered(&p.path, Cut::Sheet)?))).map(|(shown, drawn)| {
            let k = size / 16.;
            let ink = theme.foreground.opacity(0.05);
            // The column it stands in, told as it is measured, before it is drawn.
            let column = Rc::new(Cell::new(0.));
            let (told, at) = (column.clone(), shown.clone());
            Picture {
                tall: Rc::new(move |wide| {
                    told.set(wide);
                    at.at(wide, k).1
                }),
                draw: Rc::new(move |_, _| {
                    let (w, h) = shown.at(column.get(), k);
                    let drawn = drawn.clone().map(|drawn| super::super::library::fade_drawn(&drawn.clone(), img(drawn).w(px(w)).h(px(h)).aspect_ratio(w / h).rounded(px(4.)).object_fit(ObjectFit::Fill)));
                    div().w(px(w)).h(px(h)).overflow_hidden().rounded(px(4.)).bg(ink).children(drawn).into_any_element()
                }),
            }
        });
        let sheet = self.faces?.borrow_mut().sheet(note, &face.top);
        Some(sheet.draw(size, ground, most, picture, cx).into_any_element())
    }

    /// What stands for contents that are hidden.
    pub(super) fn hidden(&self, size: f32, theme: &Theme) -> Icon {
        Icon::default().path("icons/eye-off.svg").with_size(px(size)).flex_shrink_0().text_color(theme.muted_foreground.opacity(0.65))
    }

    /// A note's sheet: its title over a line and the top of it, all as the note
    /// itself is drawn, small.
    #[allow(clippy::too_many_arguments)]
    fn sheet(&self, note: &Path, read: &Read, title: Option<AnyElement>, foot: Option<String>, g: &Grid, ground: Hsla, theme: &Theme, cx: &mut App) -> AnyElement {
        let m = *self.pile_of();
        let at = read.times.get(note).copied();
        let coming = self.coming.as_deref() == Some(note);
        // Every part has its room by the sheet's own size, so nothing in it
        // can push another out of it.
        let wide = g.each - 2. - 2. * m.pad;
        let room = g.sheet - 2. - m.day.1;
        let line = m.text * onyx_core::rhythm::LINE;
        let name = m.text * onyx_core::rhythm::TITLE;
        let name = Line(name, (name * onyx_core::rhythm::TITLE_LINE).round());
        let fade = linear_gradient(180., linear_color_stop(ground.opacity(0.), 0.), linear_color_stop(ground, 0.85));
        div()
            .size_full()
            .relative()
            .child(
                v_flex()
                    .absolute()
                    .top_0()
                    // A little wider than its words at each side, where the
                    // outline of a name being written stands (`name_field`).
                    .left(px(m.pad - 4.))
                    .w(px(wide + 8.))
                    .px(px(4.))
                    .h(px(room))
                    .pt(px(m.over))
                    .overflow_hidden()
                    .child(match title {
                        Some(field) => self.written(String::new(), Some(field), name, theme).flex_none().w_full(),
                        None => div().flex_shrink_0().text_size(px(name.0)).line_height(px(name.1)).font(Font { weight: FontWeight::BOLD, ..self.look.words() }).overflow_hidden().text_ellipsis().line_clamp(2).child(self.look.styled_at(vault::title(note), theme.foreground, FontWeight::BOLD)),
                    })
                    .child(div().flex_shrink_0().w_full().h(px(1.)).mt(px((line * 0.4).round())).mb(px((line * 0.6).round())).bg(rule(theme)))
                    .children(self.top_of(note, read, m.text, room, ground, theme, cx))
                    // What goes on past the foot goes out there.
                    .child(div().absolute().left_0().right_0().bottom_0().h(px((1.5 * line).round())).bg(fade)),
            )
            .when(self.covers.hides(note), |d| d.child(div().absolute().inset_0().flex().items_center().justify_center().child(self.hidden(m.title.0 * 1.4, theme))))
            .child(h_flex().absolute().left(px(m.pad)).w(px(wide)).bottom_0().h(px(m.day.1)).text_size(px(m.day.0)).text_color(theme.muted_foreground).child(div().flex_1().min_w_0().truncate().children(foot.or_else(|| at.map(day_and_time)))).when(coming, |d| d.child(super::super::library::coming(13., theme.foreground))))
            .into_any_element()
    }

    /// A picture cut to the box it fills, and the box before it is there. Its
    /// shape is given with its size: gpui takes one from its pixels else, and
    /// makes it as tall as that says.
    fn cut(&self, drawn: Option<Arc<RenderImage>>, (w, h): (f32, f32), round: f32, theme: &Theme) -> Div {
        div()
            .w(px(w))
            .h(px(h))
            .flex_shrink_0()
            .overflow_hidden()
            .rounded(px(round))
            .bg(theme.foreground.opacity(0.05))
            .children(drawn.map(|drawn| super::super::library::fade_drawn(&drawn.clone(), img(drawn).w(px(w)).h(px(h)).aspect_ratio(w / h).rounded(px(round)).object_fit(ObjectFit::Fill))))
    }

    /// A note in no folder: a slip lying on the page, its title, its first words
    /// on two lines, its day, and its first picture at its right.
    /// `under` is what is said of it under its words, where that is not its day.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn slip(&self, path: &Path, (x, y): (f32, f32), wide: f32, read: &Read, under: Option<String>, shows: bool, theme: &Theme, cx: &App) -> AnyElement {
        let m = *self.pile_of();
        let (at, face) = self.face(path, read);
        let picture = face.as_ref().and_then(|f| f.first.as_deref()).and_then(|p| self.covered(p, Cut::Square));
        let coming = self.coming.as_deref() == Some(path);
        let light = format!("{}-slip-{}", self.key, path.display());
        let held = self.pressed.as_deref() == Some(path) || self.stands_on(true, path) && shows;
        let by = lit(&light).max(crate::widgets::chosen(&light, held));
        let dark = theme.mode.is_dark();
        let ground = card_ground(theme);
        let ground = mix(ground, ground.blend(theme.primary.opacity(if dark { 0.08 } else { 0.05 })), by);
        let field = if shows { self.field(path) } else { None };
        let named = field.is_some();
        let words = face.map(|f| f.words).filter(|w| !w.is_empty());
        let under = under.or_else(|| at.map(day_and_time));
        let (open, menu, to, asked) = (self.on.clone(), self.on.clone(), path.to_path_buf(), path.to_path_buf());
        let card = h_flex()
            .id(ElementId::Name(light.clone().into()))
            .absolute()
            .top_0()
            .w(px(wide))
            .h(px(m.slip.0))
            .pl(px(m.slip_in.0 - 1.))
            .pr(px((m.slip.0 - m.slip_picture) / 2. - 1.))
            .gap(px(14.))
            .rounded(px(12.))
            .border_1()
            .border_color(mix(theme.border, theme.primary.opacity(if dark { 0.7 } else { 0.75 }), by))
            .bg(ground)
            .cursor_pointer()
            .child(hover_layer(light))
            .on_click(move |_, window, cx| {
                swallow_click(window, cx);
                open(Ask::Open(to.clone()), window, cx);
            })
            .on_mouse_down(MouseButton::Right, move |ev: &MouseDownEvent, window, cx| {
                swallow_click(window, cx);
                menu(Ask::Menu(asked.clone(), ev.position), window, cx);
            })
            .when_some(self.drags, |d, drag| d.on_drag(drag(path), |drag: &TreeDrag, _, _, cx| cx.new(|_| drag.clone())))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .pt(px(m.slip_in.1 - 1.))
                    .child(self.written(vault::title(path), field, m.title, theme).flex_none().w_full())
                    .child(div().mt(px(3.)).h(px(m.lines as f32 * m.words.1)).overflow_hidden().text_size(px(m.words.0)).line_height(px(m.words.1)).map(|d| if m.lines == 1 { d.truncate() } else { d.text_ellipsis().line_clamp(m.lines) }).children(words.map(|words| self.look.styled(words, theme.muted_foreground))).when(self.covers.hides(path), |d| d.child(h_flex().h(px(m.words.1)).child(self.hidden(m.words.0 * 1.2, theme)))))
                    .child(h_flex().mt(px((m.words.1 / 4.).round())).h(px(m.day.0 + 5.)).gap(px(6.)).text_size(px(m.day.0)).text_color(theme.muted_foreground).child(div().min_w_0().truncate().children(under)).when(coming, |d| d.child(super::super::library::coming(13., theme.foreground)))),
            )
            .children(picture.map(|drawn| self.cut(drawn, (m.slip_picture, m.slip_picture), 7., theme)));
        self.swept(path, [x, y, wide, m.slip.0], named, cx, card)
    }

    /// The assets' shelf: a band across the window's foot, a step off the page,
    /// with their name at its left, how many there are, and as many of them
    /// beside it as it holds, each its own press. The rest of the band, and the
    /// count of those it has no room for, go to their page.
    fn shelf_of_assets(&self, (tall, tile): (f32, f32), shows: bool, theme: &Theme, cx: &App) -> Option<AnyElement> {
        let (dir, (shelves, count, _)) = (self.assets_dir()?, self.assets?);
        let col = &self.col;
        let light = format!("{}-shelf", self.key);
        let held = self.stands_on(false, &dir) && shows;
        let by = lit(&light).max(crate::widgets::chosen(&light, held));
        let ink = theme.foreground;
        let dark = theme.mode.is_dark();
        let low = tall < SHELF.0;
        let round = if low { 6. } else { 8. };
        let (least, name, icon) = self.pile_of().shelf;
        let words = |words: &str, size: f32, weight: FontWeight| file_view::ribbon::measure(words, size, weight, cx);
        let name_w = least.max((icon + 9. + words(t("Assets"), name, FontWeight::SEMIBOLD) + 9. + words(&count.to_string(), self.s.small, FontWeight::NORMAL) + 26.).ceil());
        let room = col.wide - name_w;
        let fits = ((room + SHELF_GAP) / (tile + SHELF_GAP)).max(0.) as usize;
        // The pictures first, which say the most, and what nothing uses last.
        let mut files: Vec<&(PathBuf, FileType)> = shelves.iter().filter(|(s, _)| *s != Shelf::Unused).flat_map(|(_, f)| f).collect();
        files.extend(shelves.iter().filter(|(s, _)| *s == Shelf::Unused).flat_map(|(_, f)| f));
        let more = count.saturating_sub(fits.saturating_sub(1)).max(1);
        let shown = if count <= fits { count } else { fits.saturating_sub(1) };
        let open = self.on.clone();
        let press = move |window: &mut Window, cx: &mut App| {
            swallow_click(window, cx);
            open(Ask::Go(Some(dir.clone())), window, cx);
        };
        let corners = Corners { top_left: px(0.), top_right: px(0.), ..self.round };
        let tiles = files.into_iter().take(shown).map(|(path, of)| {
            let light = format!("{}-on-shelf-{}", self.key, path.display());
            let by = lit(&light).max(crate::widgets::chosen(&light, self.pressed.as_deref() == Some(path.as_path())));
            let (open, menu, to, asked) = (self.on.clone(), self.on.clone(), path.clone(), path.clone());
            let name: SharedString = vault_name(path).into();
            div()
                .id(ElementId::Name(light.clone().into()))
                .relative()
                .size(px(tile))
                .flex_shrink_0()
                .rounded(px(round))
                .cursor_pointer()
                .occlude()
                .child(hover_layer(light))
                .managed_tooltip(move |window, cx| tip(name.clone(), window, cx))
                .on_click(move |_, window, cx| {
                    swallow_click(window, cx);
                    open(Ask::Open(to.clone()), window, cx);
                })
                .on_mouse_down(MouseButton::Right, move |ev: &MouseDownEvent, window, cx| {
                    swallow_click(window, cx);
                    menu(Ask::Menu(asked.clone(), ev.position), window, cx);
                })
                .child(self.cover(path, *of, (tile, tile), Cut::Square, round, dark, theme))
                .child(div().absolute().inset_0().rounded(px(round)).border_1().border_color(mix(ink.opacity(0.1), theme.primary, by)))
        });
        Some(
            div()
                .id(ElementId::Name(light.clone().into()))
                .relative()
                .w_full()
                .h(px(tall))
                .flex_shrink_0()
                .corner_radii(corners)
                .bg(ink.opacity(if dark { 0.05 } else { 0.04 } + 0.03 * by))
                .cursor_pointer()
                .child(hover_layer(light))
                .on_mouse_down(MouseButton::Right, |_, window, cx| swallow_click(window, cx))
                .on_click(move |_, window, cx| press(window, cx))
                .child(
                    h_flex()
                        .absolute()
                        .left(px(col.left))
                        .w(px(col.wide))
                        .h_full()
                        .child(
                            h_flex()
                                .w(px(name_w))
                                .flex_shrink_0()
                                .gap(px(9.))
                                .child(Icon::default().path("icons/image.svg").with_size(px(icon)).flex_shrink_0().text_color(theme.muted_foreground))
                                .child(div().min_w_0().truncate().text_size(px(name)).font_weight(FontWeight::SEMIBOLD).text_color(ink).child(t("Assets")))
                                .child(div().flex_shrink_0().text_size(px(self.s.small)).text_color(theme.muted_foreground).child(count.to_string())),
                        )
                        .child(
                            h_flex()
                                // More than there is room for end where the column does.
                                .when(count > fits && least == 0., |d| d.flex_1().justify_end())
                                .gap(px(SHELF_GAP))
                                .children(tiles)
                                .when(count > shown && fits > 0, |d| d.child(div().size(px(tile)).flex_shrink_0().flex().items_center().justify_center().rounded(px(round)).bg(ink.opacity(0.06)).text_size(px(if low { 11. } else { 13. })).font_weight(FontWeight::MEDIUM).text_color(theme.muted_foreground).child(format!("+{more}")))),
                        ),
                )
                .into_any_element(),
        )
    }

    /// A file's look in a box: its cover cut to it, or its icon where it has
    /// none, and until it is there.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn cover(&self, path: &Path, of: FileType, (w, h): (f32, f32), cut: Cut, round: f32, dark: bool, theme: &Theme) -> Div {
        let icon = || div().w(px(w)).h(px(h)).rounded(px(round)).bg(theme.foreground.opacity(0.05)).flex().items_center().justify_center().child(crate::file_icons::of_file(&vault_name(path), dark, (h * 0.4).clamp(16., 40.)));
        if let Some(drawing) = self.drawing.filter(|_| of == FileType::Picture && is_drawing(path) && !self.covers.hides(path)) {
            return div().w(px(w)).h(px(h)).overflow_hidden().rounded(px(round)).bg(theme.foreground.opacity(0.05)).p(px(6.)).child(drawing(path, w - 12., h - 12.));
        }
        let Some(faces) = self.faces.filter(|_| has_cover(of) && !self.covers.hides(path)) else { return icon() };
        let drawn = faces.borrow_mut().cover(path, cut);
        match drawn {
            Some(drawn) => self.cut(Some(drawn), (w, h), round, theme),
            None if of == FileType::Picture && !faces.borrow().bare(path, cut) => self.cut(None, (w, h), round, theme),
            None => icon(),
        }
    }

    /// A file on the assets' page: all of it to be seen on a mat, whatever its
    /// shape, and its name under it.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn tile(&self, path: &Path, of: FileType, (x, y): (f32, f32), (w, h): (f32, f32), shows: bool, theme: &Theme) -> AnyElement {
        let s = &self.s;
        let light = format!("{}-tile-{}", self.key, path.display());
        let held = self.pressed.as_deref() == Some(path) || self.stands_on(false, path) && shows;
        let field = if shows { self.field(path) } else { None };
        let coming = self.coming.as_deref() == Some(path);
        let (open, menu, to, asked) = (self.on.clone(), self.on.clone(), path.to_path_buf(), path.to_path_buf());
        let ink = theme.foreground;
        let dark = theme.mode.is_dark();
        let pad = s.tile.1;
        let (mw, mh) = (w - 2. * pad, h - 2. * pad - s.tile_name.1 - TILE_UNDER);
        // The room round it on the mat.
        let inset = (mh * 0.09).round();
        let most = (mw - 2. * inset, mh - 2. * inset);
        let icon = || crate::file_icons::of_file(&vault_name(path), dark, (mh * 0.36).clamp(22., 44.)).into_any_element();
        let shown: AnyElement = if let Some(drawing) = self.drawing.filter(|_| of == FileType::Picture && is_drawing(path) && !self.covers.hides(path)) {
            drawing(path, most.0, most.1)
        } else {
            let faces = self.faces.filter(|_| has_cover(of) && !self.covers.hides(path));
            let drawn = faces.and_then(|f| f.borrow_mut().cover(path, Cut::Whole));
            match (drawn, faces) {
                (Some(drawn), _) => {
                    let size = drawn.size(0);
                    let (pw, ph) = (size.width.0.max(1) as f32, size.height.0.max(1) as f32);
                    // Never larger than it is: half its pixels, on a screen of two to a point.
                    let k = (most.0 / pw).min(most.1 / ph).min(1.);
                    let (iw, ih) = ((pw * k).round().max(2.), (ph * k).round().max(2.));
                    let shade = BoxShadow { color: black().opacity(if dark { 0.4 } else { 0.14 }), offset: point(px(0.), px(1.)), blur_radius: px(4.), spread_radius: px(0.), inset: false };
                    let round = px(3f32.min(ih / 2.).min(iw / 2.));
                    div().w(px(iw)).h(px(ih)).rounded(round).shadow(vec![shade]).child(super::super::library::fade_drawn(&drawn.clone(), img(drawn).w(px(iw)).h(px(ih)).aspect_ratio(iw / ih).rounded(round).object_fit(ObjectFit::Fill))).into_any_element()
                }
                (None, Some(f)) if of == FileType::Picture && !f.borrow().bare(path, Cut::Whole) => div().into_any_element(),
                _ => icon(),
            }
        };
        v_flex()
            .id(ElementId::Name(light.clone().into()))
            .absolute()
            .left(px(x))
            .top(px(y))
            .w(px(w))
            .h(px(h))
            .p(px(pad))
            .gap(px(TILE_UNDER))
            .rounded(px(10. + pad / 2.))
            .cursor_pointer()
            .lights_or(light, held, ink.opacity(if self.page.pulled() { 0. } else { 0.05 }), ink.opacity(0.08))
            .children(press_light(10. + pad / 2.))
            .on_click(move |_, window, cx| {
                swallow_click(window, cx);
                open(Ask::Open(to.clone()), window, cx);
            })
            .on_mouse_down(MouseButton::Right, move |ev: &MouseDownEvent, window, cx| {
                swallow_click(window, cx);
                menu(Ask::Menu(asked.clone(), ev.position), window, cx);
            })
            .child(div().w(px(mw)).h(px(mh)).flex_shrink_0().flex().items_center().justify_center().rounded(px(10.)).bg(ink.opacity(if dark { 0.05 } else { 0.035 })).child(shown))
            .child(h_flex().h(px(s.tile_name.1)).w_full().gap(px(4.)).child(crate::widgets::named(div().flex_1().min_w_0().text_size(px(s.tile_name.0)).text_color(ink), vault_name(path), field)).when(coming, |d| d.child(super::super::library::coming(s.tile_name.0, ink))))
            .into_any_element()
    }

    /// Everywhere the keys can stand on a page of piles.
    pub(super) fn pile_stops(&self, at: &Option<PathBuf>, cx: &App) -> Vec<Stop> {
        let (mut out, end) = self.stops_of(at, self.below_title(at, cx));
        // The shelf is under all of the page, and always in sight.
        out.extend(self.shelf_h(at).zip(self.assets_dir()).map(|((tall, _), path)| Stop { path, card: false, at: [self.col.left, end, self.col.wide, tall] }));
        out
    }

    /// The piles and the notes of a page from so far down, and where they end.
    pub(super) fn stops_of(&self, at: &Option<PathBuf>, from: f32) -> (Vec<Stop>, f32) {
        let (piles, notes) = self.things(at);
        let (heaps, sheets, end) = self.parts(from, piles.len(), notes.len());
        let mut out: Vec<Stop> = Vec::new();
        for (grid, all) in [(heaps, piles), (sheets, notes)] {
            out.extend(all.iter().enumerate().map(|(ix, thing)| {
                let (x, y) = grid.place(ix);
                Stop { path: thing.path().to_path_buf(), card: !matches!(thing, Thing::Folder(_)), at: [x, y, grid.each, grid.tall] }
            }));
        }
        out.sort_by(|a, b| a.at[1].total_cmp(&b.at[1]).then(a.at[0].total_cmp(&b.at[0])));
        (out, end)
    }
}

#[cfg(test)]
mod tests {
    use super::{cut_of, parts, still, Crown, Cut, Faces, Leaf, KEPT, LITTLE, PAD, SHEETS, WIDE};
    use crate::shell::contents::{Col, PILES, SMALL, TABLET};
    use std::path::Path;
    use std::time::{Duration, SystemTime};

    #[test]
    fn piles_and_slips_fill_the_column_at_every_width() {
        for (page, m, s) in (360..2600).step_by(23).map(|w| (w, &WIDE, &PILES)).chain((440..1400).step_by(17).map(|w| (w, &PAD, &TABLET))).chain((300..640).step_by(11).map(|w| (w, &LITTLE, &SMALL))) {
            let col = Col::of(page as f32, false, s);
            for (piles, notes) in [(7, 5), (5, 1), (1, 9), (0, 4), (3, 0)] {
                let (heaps, sheets, end) = parts(m, &col, 90., piles, notes);
                assert!(sheets.y >= heaps.end() && end >= sheets.end() && heaps.each >= 110., "{page}: {heaps:?}");
                // Told from a folder at a glance: lower, and wider than it is tall.
                assert!(piles == 0 || sheets.sheet < heaps.sheet * 0.75 && (sheets.each > 2. * sheets.sheet || col.wide < 260.), "{page}: {sheets:?}");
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
    }

    #[test]
    fn the_garden_stands_beside_a_name_or_over_a_long_one() {
        for (m, title_h) in [(&WIDE, PILES.title_h()), (&PAD, TABLET.title_h()), (&LITTLE, SMALL.title_h())] {
            let beside = Crown::of(m, 400., title_h);
            assert!(!beside.over && beside.title >= 0. && beside.greets >= m.band.max(beside.title + title_h));
            let over = Crown::of(m, 40., title_h);
            assert!(over.over && over.title >= m.band && over.greets >= over.title + title_h);
            assert!(over.body > beside.body && beside.body >= beside.greets + m.greets[1]);
        }
    }

    #[test]
    fn a_picture_of_any_shape_is_cut_to_the_box_it_is_in() {
        for size in [(120, 2400), (3000, 160), (900, 1600), (9, 9), (1, 4000), (1200, 900)] {
            for cut in [Cut::Sheet, Cut::Square] {
                let (bw, bh) = cut.px(size);
                let (x, y, w, h) = cut_of(size, (bw, bh), true);
                assert!(w >= 1 && h >= 1 && x + w <= size.0 && y + h <= size.1, "{size:?}");
                let (is, asked) = (w as f32 / h as f32, bw as f32 / bh as f32);
                assert!((is / asked - 1.).abs() < 0.02 || w.min(h) < 40, "{size:?} {is} {asked}");
            }
        }
        // A page is seen from its top.
        assert_eq!(cut_of((100, 1000), (10, 10), false), (0, 0, 100, 100));
    }

    #[test]
    fn a_note_written_since_is_read_again_and_shown_as_it_was_till_then() {
        let mut faces = Faces::default();
        let (note, at) = (Path::new("/v/n.md"), SystemTime::UNIX_EPOCH);
        assert!(faces.note(note, at).is_none() && faces.note(note, at).is_none());
        assert_eq!(faces.wanted().len(), 1, "asked for once");
        faces.read(Leaf { path: note.into(), at, words: "words".into(), top: still::top("words", "n"), picture: None, first: None });
        let later = at + Duration::from_secs(1);
        assert_eq!(faces.note(note, later).unwrap().words.as_ref(), "words");
        assert_eq!(faces.wanted().len(), 1);
        // Not read, being on its way: asked for again once the vault changes.
        faces.again();
        faces.note(note, later);
        assert_eq!(faces.wanted().len(), 1);
    }

    #[test]
    fn sheets_seen_long_ago_are_let_go_of_and_come_again() {
        let mut faces = Faces::default();
        let at = SystemTime::UNIX_EPOCH;
        let note = |i: usize| std::path::PathBuf::from(format!("/v/{i}.md"));
        let read = |faces: &mut Faces, i: usize, words: &str| faces.read(Leaf { path: note(i), at, words: words.into(), top: still::top(words, "n"), picture: None, first: None });
        let sheet = |faces: &mut Faces, i: usize| {
            let top = faces.notes[&note(i)].top.clone();
            faces.sheet(&note(i), &top)
        };
        for i in 0..SHEETS.0 + 1 {
            read(&mut faces, i, "words");
            faces.wanted();
            sheet(&mut faces, i);
        }
        assert_eq!((faces.sheets.len(), faces.notes.len()), (SHEETS.1, SHEETS.0 + 1));
        assert!(!faces.sheets.contains_key(&note(0)) && faces.sheets.contains_key(&note(SHEETS.0)));
        let last = sheet(&mut faces, SHEETS.0);
        assert!(std::rc::Rc::ptr_eq(&last, &sheet(&mut faces, SHEETS.0)));
        sheet(&mut faces, 0);
        assert!(faces.sheets.contains_key(&note(0)));
        // Written since, it is laid out anew.
        read(&mut faces, SHEETS.0, "other words");
        assert!(!std::rc::Rc::ptr_eq(&last, &sheet(&mut faces, SHEETS.0)));
    }

    #[test]
    fn pictures_seen_long_ago_are_let_go_of() {
        let mut faces = Faces::default();
        let key = |i: usize| (format!("/v/{i}.png").into(), Cut::Sheet);
        for i in 0..KEPT.0 + 1 {
            faces.wanted();
            faces.drew(key(i), None, None);
        }
        assert_eq!(faces.covers.len(), KEPT.1);
        assert!(faces.covers.contains_key(&key(KEPT.0)) && !faces.covers.contains_key(&key(0)));
        // One written since is drawn anew.
        assert!(faces.cover(&key(KEPT.0).0, Cut::Sheet).is_none() && faces.wanted().is_empty());
        faces.stale(&[key(KEPT.0).0]);
        faces.cover(&key(KEPT.0).0, Cut::Sheet);
        assert_eq!(faces.wanted().len(), 1);
    }
}
