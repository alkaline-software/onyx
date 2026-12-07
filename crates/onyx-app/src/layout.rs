//! A note laid out: what each line of it is on the page. `Reader` holds
//! what a layout goes by and nothing that can change under it, so a note
//! and a block of HTML drawn inside one go through the same code. The
//! editor keeps the result (`Cache`) and paints it.
//!
//! All the note's vertical measures come from `Rhythm`, and from
//! `onyx_core::rhythm` behind it. A row's height goes by its kind and how
//! its words wrap, never by what its neighbors are, so a word typed on a
//! blank line moves nothing, and a line stands at the same height in all
//! three modes.

use std::cell::RefCell;
use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use gpui::*;
use onyx_core::check::{Issue, Kind};
use onyx_core::html::CardSize;
use onyx_core::html::{self, Across, Rgb};
use onyx_core::rhythm;

use crate::editor::{Look, Mode};
use crate::lines::{Doc, ListKind, Pos};
use crate::markdown::{self, Align, Analysis, HtmlBlock, LineKind, Shown, SpanKind, Table};

/// Each level of a list, and each level of a quote, stands this far in.
pub(crate) const LIST_INDENT: f32 = 26.;
pub(crate) const QUOTE_INDENT: f32 = 18.;
/// A bullet as Emaki's conversation draws it, in the note's text size from the item's words: its hairline begins this far before them, is this long at the first level and below it, and stands at this share of the first line's height.
const BULLET_IN: f32 = 0.95;
const BULLET_LONG: (f32, f32) = (0.55, 0.35);
const BULLET_Y: f32 = 0.54;
/// How far code stands in from its plate's edge.
pub(crate) const PLATE_X: f32 = 12.;
pub(crate) const CELL_X: f32 = 10.;
/// A column is never narrower.
const LEAST_COLUMN: f32 = 48.;
/// The least a column of words is pressed to, in the text's size: some
/// eight letters of it.
const READ_COLUMN_EMS: f32 = 7.;
/// The most a column of many words keeps of a wide room before the table
/// is let past it, in the text's size.
const KEPT_COLUMN_EMS: f32 = 22.;
/// A picture is never taller than this share of its width's room.
const MOST_PICTURE: f32 = 0.9;

/// Every vertical measure of a note at its sizes, in whole pixels, so
/// the words' baselines stand on the pixel grid.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Rhythm {
    pub line: f32,
    pub code_line: f32,
    pub cell_px: f32,
    pub cell_line: f32,
    pub cell_y: f32,
}

impl Rhythm {
    pub fn of(look: &Look) -> Rhythm {
        let cell_px = look.text_px * rhythm::CELL;
        let cell_line = (cell_px * rhythm::CELL_LINE).round();
        Rhythm { line: (look.text_px * rhythm::LINE).round(), code_line: (look.mono_px * rhythm::CODE_LINE).round(), cell_px, cell_line, cell_y: (cell_line * 0.3).round() }
    }

    /// The caret's height in words of a size, on a line of a height.
    pub fn caret(font_px: f32, line_h: f32) -> f32 {
        (font_px * rhythm::CARET).round().min(line_h)
    }

    /// A heading's size, its line and the room over it.
    fn heading(&self, look: &Look, level: u8) -> (f32, f32, f32) {
        let h = rhythm::HEADINGS[(level as usize).clamp(1, 6) - 1];
        let size = look.text_px * h.scale;
        (size, (size * h.line).round(), (self.line * h.above).round())
    }
}

#[derive(Clone)]
pub(crate) enum Target {
    Link(String),
    Note(String),
}

/// Words from one `<br>` to the next, laid out in a box.
pub(crate) struct Para {
    /// The bytes of the line it holds.
    pub from: usize,
    pub to: usize,
    pub shown: Shown,
    pub line: WrappedLine,
    /// Where it begins, from the flow's top.
    pub top: f32,
    /// Where each wrapped row begins, past the box's left, when the box
    /// is not set from the left; empty when it is.
    pub rows_x: Vec<f32>,
    /// Which words are links, by their shown range, and where each leads.
    pub links: Vec<(Range<usize>, Target)>,
    /// Shown ranges with a plate behind them (code), or a wash (a highlight).
    pub chips: Vec<(Range<usize>, Hsla)>,
}

impl Para {
    fn x_of(&self, row: usize) -> f32 {
        self.rows_x.get(row).copied().unwrap_or(0.)
    }

    fn rows(&self) -> usize {
        self.line.wrap_boundaries().len() + 1
    }
}

/// The words of a line, or of a cell: one or more paragraphs in a box.
pub(crate) struct Flow {
    pub paras: Vec<Para>,
    pub line_h: f32,
    /// How far a plate reaches past its words at each end.
    pub pad: f32,
    /// The caret's height here, standing in the middle of a line.
    pub caret_h: f32,
    pub height: f32,
    pub width: f32,
    pub align: TextAlign,
}

impl Flow {
    fn para_of(&self, col: usize) -> Option<&Para> {
        self.paras.iter().find(|p| col <= p.to).or(self.paras.last())
    }

    /// Where a byte of the line stands, from the box's top left.
    pub fn caret(&self, col: usize) -> (f32, f32) {
        let Some(p) = self.para_of(col) else { return (0., 0.) };
        let lh = px(self.line_h);
        let at = p.line.position_for_index(p.shown.to_shown(col), lh).unwrap_or_default();
        let row = (f32::from(at.y) / self.line_h) as usize;
        (f32::from(at.x) + p.x_of(row), p.top + f32::from(at.y))
    }

    fn para_at(&self, y: f32) -> Option<&Para> {
        self.paras.iter().rev().find(|p| p.top <= y).or(self.paras.first())
    }

    /// The byte of the line nearest a point of the box.
    pub fn col_at(&self, x: f32, y: f32) -> usize {
        let Some(p) = self.para_at(y) else { return 0 };
        let local_y = (y - p.top).max(0.);
        let row = ((local_y / self.line_h) as usize).min(p.rows() - 1);
        // Asked at the middle of the row it is in, never below the last:
        // gpui takes a point under a paragraph's last row for its first
        // byte, so a press under the words, with the least move before its
        // release, selected the last paragraph whole.
        let local = point(px(x - p.x_of(row)), px((row as f32 + 0.5) * self.line_h));
        let ix = match p.line.closest_index_for_position(local, px(self.line_h)) {
            Ok(i) | Err(i) => i,
        };
        p.shown.to_source(ix.min(p.shown.text.len()), p.to).clamp(p.from, p.to)
    }

    /// The link under a point of the box.
    pub fn link_at(&self, x: f32, y: f32) -> Option<Target> {
        let p = self.para_at(y)?;
        let local_y = (y - p.top).max(0.);
        let row = ((local_y / self.line_h) as usize).min(p.rows() - 1);
        let ix = p.line.index_for_position(point(px(x - p.x_of(row)), px(local_y)), px(self.line_h)).ok()?;
        p.links.iter().find(|(r, _)| r.contains(&ix)).map(|(_, t)| t.clone())
    }

    /// The boxes a run of the line's bytes takes, one a wrapped row.
    pub fn boxes(&self, from: usize, to: usize, origin: Point<Pixels>) -> Vec<Bounds<Pixels>> {
        let mut out = Vec::new();
        for p in &self.paras {
            let (a, b) = (from.max(p.from), to.min(p.to));
            if a > b {
                continue;
            }
            self.para_boxes(p, p.shown.to_shown(a)..p.shown.to_shown(b), origin, &mut out);
        }
        out
    }

    fn para_boxes(&self, p: &Para, range: Range<usize>, origin: Point<Pixels>, out: &mut Vec<Bounds<Pixels>>) {
        let top = origin.y + px(p.top);
        for mut b in text_boxes(&p.line, range, self.line_h, point(origin.x, top)) {
            let row = (f32::from(b.origin.y - top) / self.line_h).round() as usize;
            b.origin.x += px(p.x_of(row));
            out.push(b);
        }
    }

    /// Each paragraph's chips, as boxes.
    pub fn chips(&self, origin: Point<Pixels>) -> Vec<(Bounds<Pixels>, Hsla)> {
        let mut out = Vec::new();
        for p in &self.paras {
            for (range, color) in &p.chips {
                let mut boxes = Vec::new();
                self.para_boxes(p, range.clone(), origin, &mut boxes);
                out.extend(boxes.into_iter().map(|b| (b, *color)));
            }
        }
        out
    }

    pub fn paint(&self, origin: Point<Pixels>, window: &mut Window, cx: &mut App) {
        for p in &self.paras {
            let at = point(origin.x, origin.y + px(p.top));
            let bounds = (self.align != TextAlign::Left).then(|| Bounds::new(at, size(px(self.width), px(self.height))));
            let _ = p.line.paint(at, px(self.line_h), self.align, bounds, window, cx);
        }
    }
}

/// The boxes a range of a wrapped line's text takes, one a wrapped row.
pub(crate) fn text_boxes(line: &WrappedLine, range: Range<usize>, line_h: f32, origin: Point<Pixels>) -> Vec<Bounds<Pixels>> {
    let mut out = Vec::new();
    if range.start > range.end {
        return out;
    }
    let lh = px(line_h);
    // The rows' starts, by the glyph each wrap begins at.
    let mut starts: Vec<usize> = vec![0];
    for wb in line.wrap_boundaries() {
        let run = &line.runs()[wb.run_ix];
        starts.push(run.glyphs[wb.glyph_ix].index);
    }
    let len = line.len();
    for (ri, &row_start) in starts.iter().enumerate() {
        let row_end = starts.get(ri + 1).copied().unwrap_or(len);
        let a = range.start.max(row_start);
        let b = range.end.min(row_end);
        if a > b || (a == b && !(range.start == range.end && a == row_start)) {
            continue;
        }
        // A row's first byte is also the row before's end, and gpui answers
        // for that one.
        let xa = if a == row_start { px(0.) } else { line.position_for_index(a, lh).map(|p| p.x).unwrap_or_default() };
        let xb = if b == row_end && ri + 1 < starts.len() {
            // To the row's end: the x of its last glyph plus its width.
            line.position_for_index(b, lh).map(|p| if (p.y / lh) as usize > ri { px(f32::from(line.width())) } else { p.x }).unwrap_or(line.width())
        } else {
            line.position_for_index(b, lh).map(|p| p.x).unwrap_or(line.width())
        };
        let w = (xb - xa).max(px(0.));
        out.push(Bounds::new(point(origin.x + xa, origin.y + lh * ri as f32), size(w, lh)));
    }
    out
}

/// A line laid out at a width: its words and the widgets beside them.
pub(crate) struct TextRow {
    pub flow: Flow,
    /// Where the words begin, from the element's left.
    pub inset: f32,
    pub top_pad: f32,
    pub widgets: Vec<Widget>,
}

pub(crate) enum Widget {
    /// A bullet's hairline: a short thin line from `x` at `y`, `w` long.
    Bullet { x: f32, y: f32, w: f32 },
    /// A number before its item.
    Number { line: ShapedLine, x: f32, y: f32 },
    /// A task's box.
    Task { bounds: Bounds<Pixels>, done: bool },
    /// An indent guide: a hairline at `x` down the whole row.
    Guide { x: f32 },
    /// A quote's bar at `x`.
    Bar { x: f32 },
}

/// How a table's columns stand: each column's width and left edge, from
/// the table's left, and how its words stand in it.
pub(crate) struct Grid {
    pub cols: Vec<f32>,
    pub xs: Vec<f32>,
    pub width: f32,
    /// Each column as wide as its words ask, as far as the room goes: the
    /// widths with none set, which a drag snaps to and a fit gives back.
    pub fit: Vec<f32>,
    /// The room the table stands in, which a width set is a share of.
    pub room: f32,
    /// How wide its words ask it to be, every column as wide as its
    /// longest line, whatever the room (a table of data's frame is as
    /// wide as this, `Embed::natural`).
    pub asks: f32,
    /// How far a table wider than its room is moved along, to the left:
    /// 0 to `width - room` (`Editor::shift_table`).
    pub shift: std::cell::Cell<f32>,
    /// Which grid this is, of all made: a row laid out on it is kept for as
    /// long as its table keeps this one (`make_grids`).
    pub serial: u64,
}

/// How many grids have been made, which numbers the next.
static GRID_SERIAL: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// What each cell of a table's row asks with no caret near, by the key of
/// what the row is made from (`Reader::row_asks`): its longest line and
/// its longest run that cannot break.
pub(crate) type Asks = HashMap<u64, Rc<Vec<(f32, f32)>>>;

impl Grid {
    /// Whether it is wider than its room, and moves along it.
    pub fn wide(&self) -> bool {
        self.width > self.room + 0.5
    }

    /// How far it can move along.
    pub fn reach(&self) -> f32 {
        (self.width - self.room).max(0.)
    }

    /// How wide it shows: its width, or its room when it is wider.
    pub fn shown(&self) -> f32 {
        self.width.min(self.room)
    }
}

/// One row of a table on a line of its own.
pub(crate) struct TableRow {
    pub grid: Rc<Grid>,
    /// Whether this is the table's head.
    pub head: bool,
    /// Each cell's words, and where they stand in the line. Shared with the
    /// row as it was on another grid, where its column is as wide.
    pub cells: Vec<Rc<Flow>>,
    pub spots: Vec<Range<usize>>,
    pub height: f32,
    pub inset: f32,
    pub cell_y: f32,
    /// The key of what the row is made from but its grid: a row with this
    /// one's is this row at other widths (`Reader::table_row`).
    pub made_of: u64,
}

impl TableRow {
    /// The column a place in the line stands in.
    pub fn column_of(&self, col: usize) -> usize {
        self.spots.iter().position(|s| col <= s.end).unwrap_or(self.spots.len().saturating_sub(1))
    }

    /// Where its columns begin, as it is moved along its room.
    pub fn left(&self) -> f32 {
        self.inset - self.grid.shift.get()
    }

    /// `x` in the line held to what shows of the table, so a point beside
    /// it is the column at that edge and not one out of sight.
    pub fn within(&self, x: f32) -> f32 {
        x.clamp(self.inset, self.inset + (self.grid.shown() - 1.).max(0.))
    }

    /// The column under `x`, from the table's left.
    pub fn column_at(&self, x: f32) -> usize {
        self.grid.xs.iter().rposition(|at| *at <= x).unwrap_or(0).min(self.cells.len().saturating_sub(1))
    }
}

/// A picture on a line of its own, or a file shown in a frame of its
/// own (`embed.rs`): a PDF, a note, a document, code.
pub(crate) struct PictureRow {
    pub path: PathBuf,
    /// The control: its left, its width and its height.
    pub x: f32,
    pub w: f32,
    pub h: f32,
    /// A bar comes over its top while the pointer is on it, a view of its
    /// own (`embed.rs`): every picture's and frame's, but a picture's in a
    /// note shown in a frame.
    pub bar: bool,
    /// Its line as written, under it, centered, small, as a caption,
    /// while the caret is in the line (in Live, put there by the bar's
    /// pencil); `top_pad` stands it under the control.
    pub source: Option<TextRow>,
    /// Where it stands across the page, which its bar shows.
    pub across: Across,
    /// The room it can grow to: the words' width less the line's inset.
    pub room: f32,
    /// Its own width and height, in pixels: 100%.
    pub natural: (f32, f32),
    /// A file in a frame rather than a picture: the frame is a view of
    /// its own, drawn over the row (`embed.rs`), and none of a picture's
    /// controls are on it. A card is one too.
    pub embed: bool,
    /// A link shown as a card (`card.rs`), and how large; `path` is the
    /// file it leads to, or for a page of the web its address.
    pub card: Option<CardSize>,
    pub web: bool,
    /// A card's link as its line writes it.
    pub href: String,
    /// The room over the control and under it (`PIECE_PAD`).
    pub pad: f32,
}

/// What a line holding one picture says of it.
pub(crate) struct PictureOn {
    pub src: String,
    pub asked: Option<html::Width>,
    /// Where it stands, when the line says so (`<p align>`).
    pub across: Option<Across>,
    /// Its words, in the line's bytes: a width written after them
    /// (`![words|300](src)`) is not among them.
    pub words: Range<usize>,
    /// Written as HTML (`html::picture_line`), not `![words](src)`.
    pub html: bool,
    /// A link written as a card (`html::card_line`), not a picture.
    pub card: Option<CardSize>,
}

/// The room over a picture, a frame or a card and under it, so one needs
/// no blank line around it to stand apart from the words: the same for
/// every piece, as a row's height goes by its kind.
pub(crate) const PIECE_PAD: f32 = 10.;

/// Between a picture and the caption under it, and under the caption.
const CAPTION_GAP: f32 = 8.;
const CAPTION_FOOT: f32 = 6.;

/// A block of HTML as it reads: its rows, each from the block's top.
pub(crate) struct NestedRow {
    pub rows: Vec<(f32, Row)>,
    pub height: f32,
    pub plates: Plates,
}

/// The plates under a run of rows: each code block's and table's first
/// and last row, by their index in the run.
#[derive(Default)]
pub(crate) struct Plates {
    pub code: Vec<(usize, usize, f32)>,
    pub tables: Vec<(usize, usize)>,
}

pub(crate) enum Row {
    Text(TextRow),
    /// Room with nothing to draw, a line's or a fence's, which holds its
    /// height whether what stands there shows or not. On a hidden opening
    /// fence, the language's mark: its name shaped, its icon and color.
    /// `blank`: a blank line, which a selection across it marks.
    Pad { lang: Option<(ShapedLine, &'static str, Hsla)>, h: f32, blank: bool },
    /// A line drawn as part of another, of no height.
    Hidden,
    Rule { inset: f32, line_h: f32 },
    Table(TableRow),
    Nested(NestedRow),
    Picture(PictureRow),
}

impl Row {
    pub fn height(&self) -> f32 {
        match self {
            Row::Text(r) => r.top_pad + r.flow.height,
            Row::Pad { h, .. } => *h,
            Row::Hidden => 0.,
            Row::Rule { line_h, .. } => *line_h,
            Row::Table(t) => t.height,
            Row::Nested(n) => n.height,
            Row::Picture(p) => p.source.as_ref().map_or(p.h + p.pad * 2., |s| s.top_pad + s.flow.height + CAPTION_FOOT + p.pad),
        }
    }
}

pub(crate) struct Entry {
    pub key: u64,
    pub height: f32,
    pub row: Rc<Row>,
}

#[derive(Default)]
pub(crate) struct Cache {
    /// The key of everything the last whole layout read
    /// (`Editor::layout_inputs`): asked again with the same, it stands.
    pub inputs: Option<u64>,
    pub width: f32,
    pub look_key: u64,
    pub entries: Vec<Entry>,
    pub tops: Vec<f32>,
    pub total: f32,
    /// Each code block's colors, by its first line: the key of the text
    /// they were read from, and a list a line of (bytes, ink).
    pub code_colors: HashMap<usize, (u64, Vec<Vec<(Range<usize>, Hsla)>>)>,
    /// A highlighter a language, kept: making one reads its grammar.
    pub highlighters: HashMap<String, gpui_component::highlighter::SyntaxHighlighter>,
    /// Each table's grid, by its first line, with the key it was made for.
    pub grids: HashMap<usize, (u64, Rc<Grid>)>,
    /// What each cell of a table's rows asks, by the row's key.
    pub asks: Asks,
}

/// The note's pictures: where each is, its size, and its pixels once read.
#[derive(Default)]
pub(crate) struct Pictures {
    pub note: PathBuf,
    pub vault: Option<PathBuf>,
    pub found: HashMap<String, Option<PathBuf>>,
    /// What a card's link names, any file of the vault.
    pub found_any: HashMap<String, Option<PathBuf>>,
    pub sizes: HashMap<PathBuf, Option<(u32, u32)>>,
    pub drawn: HashMap<PathBuf, Arc<RenderImage>>,
    /// Those a layout met and nothing has read yet, and those being read.
    pub wanted: Vec<PathBuf>,
    pub reading: std::collections::HashSet<PathBuf>,
    pub pdfs: HashMap<PathBuf, PdfFile>,
    /// How tall each framed document's words stand at the frame's width,
    /// once its frame has laid them out (`embed.rs`).
    pub embed_heights: HashMap<PathBuf, f32>,
    /// How wide a table of data asks to stand, as its frame measured it
    /// at the words' width (`Embed::natural`).
    pub embed_widths: HashMap<PathBuf, f32>,
    /// The note is a table of data's, in its frame: its tables span the
    /// frame (`Reader::spans`).
    pub span: bool,
    /// The note is itself in a frame: a file it embeds stays its words,
    /// so frames never stand inside frames.
    pub framed: bool,
    /// The vault's files, when a source was not where it said, and when
    /// they were listed: kept a moment (`FILES_FOR`), so a link typed a
    /// letter at a time does not walk the vault at each letter.
    pub files: Option<(std::time::Instant, Arc<Vec<PathBuf>>)>,
    /// The sources the last whole layout met: those it did not (a link
    /// typed a letter at a time, a picture taken out) are let go after it
    /// (`Editor::relayout`), their pixels with them.
    pub met: std::collections::HashSet<String>,
    /// The files a layout met that iCloud has not brought to this device
    /// yet (`size_of`): asked for, and looked at again until they have
    /// come (`Editor::read_pictures`).
    pub waiting: std::collections::HashSet<PathBuf>,
}

/// How long the vault's list of files answers a picture's source.
const FILES_FOR: std::time::Duration = std::time::Duration::from_secs(2);

/// RGBA pixels as the window draws them, blue first.
pub(crate) fn bgra(w: u32, h: u32, rgba: Vec<u8>) -> Option<Arc<RenderImage>> {
    let mut buffer = image::RgbaImage::from_raw(w, h, rgba)?;
    for pixel in buffer.pixels_mut() {
        pixel.0.swap(0, 2);
    }
    Some(Arc::new(RenderImage::new(vec![image::Frame::new(buffer)])))
}

/// A picture's pixels, no larger than a page can use, read at that size
/// (`sys::picture_at_most`). Taken a turn of `DECODING` by the caller.
pub(crate) fn read_picture(path: &Path) -> Option<Arc<RenderImage>> {
    const MOST: u32 = 2400;
    let (w, h, rgba) = crate::sys::picture_at_most(path, MOST)?;
    bgra(w, h, rgba)
}

/// Two pictures decoded at a time, wherever they are read: a vault's
/// assets or a note of photos, each read at once, left a peak of hundreds
/// of megabytes the allocator gave back only over minutes.
pub(crate) static DECODING: async_lock::Semaphore = async_lock::Semaphore::new(2);

impl Pictures {
    /// What a layout reads of the pictures, for its key: which sources
    /// were found where, which sizes, pixels, PDF pages and framed heights
    /// are known. Small: one entry a picture or frame of the note.
    pub fn fingerprint(&self, h: &mut impl Hasher) {
        self.note.hash(h);
        self.vault.hash(h);
        self.framed.hash(h);
        let mut sum = |n: u64| n.hash(h);
        sum(self.found.len() as u64);
        sum(self.found.values().filter(|v| v.is_some()).count() as u64);
        sum(self.found_any.len() as u64);
        sum(self.found_any.values().filter(|v| v.is_some()).count() as u64);
        sum(self.sizes.len() as u64);
        sum(self.sizes.values().fold(0u64, |a, s| a.wrapping_add(s.map_or(1, |(w, h)| ((w as u64) << 32) | h as u64))));
        sum(self.drawn.len() as u64);
        sum(self.drawn.values().fold(0u64, |a, d| a.wrapping_add(Arc::as_ptr(d) as u64)));
        sum(self.pdfs.len() as u64);
        sum(self.pdfs.values().fold(0u64, |a, f| a.wrapping_add(f.sizes.len() as u64)));
        sum(self.waiting.len() as u64);
        sum(self.embed_heights.len() as u64);
        sum(self.embed_heights.values().fold(0u64, |a, x| a.wrapping_add(x.to_bits() as u64)));
        sum(self.embed_widths.values().fold(0u64, |a, x| a.wrapping_add(x.to_bits() as u64)));
    }

    /// The file a picture's source names, a framed file among them.
    pub fn find_path(&mut self, src: &str) -> Option<PathBuf> {
        self.find(src)
    }

    /// The file an embed names, when the note can show it: a picture
    /// (not SVG), or a file a frame shows (`embeddable`). A bare note's
    /// name is found as a wikilink's is. A note never frames itself, and
    /// a note in a frame frames nothing.
    fn find(&mut self, src: &str) -> Option<PathBuf> {
        if !self.met.contains(src) {
            self.met.insert(src.to_string());
        }
        if let Some(found) = self.found.get(src) {
            return found.clone();
        }
        let vault = self.vault.clone();
        let found = self
            .lookup(src)
            .or_else(|| vault.as_deref().and_then(|v| self.resolve(v, src)))
            .filter(|p| match is_framed(p) {
                true => !self.framed && *p != self.note,
                false => onyx_core::vault::is_picture(p) && p.extension().is_none_or(|e| !e.eq_ignore_ascii_case("svg")),
            });
        self.found.insert(src.to_string(), found.clone());
        found
    }

    /// Any file of the vault a link names, as a card shows it.
    pub fn find_any(&mut self, src: &str) -> Option<PathBuf> {
        if let Some(found) = self.found_any.get(src) {
            return found.clone();
        }
        let vault = self.vault.clone();
        let found = self.lookup(src).or_else(|| vault.as_deref().and_then(|v| self.resolve(v, src))).filter(|p| p.is_file());
        self.found_any.insert(src.to_string(), found.clone());
        found
    }

    /// The vault's files, listed again when the list is older than `FILES_FOR`.
    fn vault_files(&mut self) -> Arc<Vec<PathBuf>> {
        if let Some((at, files)) = &self.files {
            if at.elapsed() < FILES_FOR {
                return files.clone();
            }
        }
        let files = Arc::new(self.vault.as_deref().map(onyx_core::vault::all_files).unwrap_or_default());
        self.files = Some((std::time::Instant::now(), files.clone()));
        files
    }

    /// The file a source names (`vault::find_file`), the vault's files from
    /// the kept list.
    fn lookup(&mut self, src: &str) -> Option<PathBuf> {
        let (vault, note) = (self.vault.clone(), self.note.clone());
        onyx_core::vault::find_file_with(vault.as_deref(), &note, src, &mut || self.vault_files())
    }

    /// The note a bare name names (`vault::resolve_link`), the vault's
    /// notes from the kept list.
    fn resolve(&mut self, root: &Path, src: &str) -> Option<PathBuf> {
        let note = self.note.clone();
        onyx_core::vault::resolve_link_with(root, &note, src, &mut || Arc::new(self.vault_files().iter().filter(|p| onyx_core::vault::is_note(p)).cloned().collect()))
    }

    /// A picture's size in pixels, from the top of its file. A file
    /// iCloud has not brought to this device yet has none: it is asked
    /// for, and waited for off the layout (`waiting`, `Editor`'s look at
    /// them), since reading even its first bytes here would hold the
    /// window until the whole file had come over the network.
    pub(crate) fn size_of(&mut self, path: &Path) -> Option<(u32, u32)> {
        if let Some(s) = self.sizes.get(path) {
            return *s;
        }
        if !onyx_core::vault::at_hand(path) {
            if self.waiting.insert(path.to_path_buf()) {
                crate::sys::bring(path);
            }
            return None;
        }
        self.waiting.remove(path);
        // A PDF's first page, by its size in points; the box every page
        // of it is shown in.
        let size = if onyx_core::vault::is_pdf(path) {
            let sizes = onyx_core::preview::pdf_sizes(path).unwrap_or_default();
            let first = sizes.first().copied().map(|(w, h)| (w.round().max(1.) as u32, h.round().max(1.) as u32));
            if first.is_some() {
                self.pdfs.entry(path.to_path_buf()).or_default().sizes = sizes;
            }
            first
        } else {
            image::image_dimensions(path).ok()
        };
        self.sizes.insert(path.to_path_buf(), size);
        size
    }
}

/// Whether a file stands in a frame of its own when a line embeds it,
/// rather than as a picture: a PDF, a note, and what reads as a document
/// (`preview::Kind::Document`: text, code, a table of values, Office).
pub(crate) fn is_framed(path: &Path) -> bool {
    onyx_core::vault::is_pdf(path) || onyx_core::vault::is_note(path) || onyx_core::preview::kind(path) == onyx_core::preview::Kind::Document
}

/// What the window holds of a PDF of the note: each page's size in
/// points, its text once read, for the find and for a selection, and
/// its outline once a frame's sidebar has asked for it.
#[derive(Default)]
pub(crate) struct PdfFile {
    pub sizes: Vec<(f32, f32)>,
    /// A page each, those not read yet empty.
    pub text: Option<Arc<Vec<onyx_core::preview::PdfText>>>,
    /// The whole text asked for (the find, Select All, contents made from
    /// it), and every page read.
    pub text_asked: bool,
    pub text_whole: bool,
    /// The pages read or being read on their own, as a frame's pointer
    /// came over them (`Embed::read_text_near`).
    pub text_pages: std::collections::HashSet<usize>,
    pub outline: Option<Arc<Vec<onyx_core::preview::PdfMark>>>,
    pub outline_asked: bool,
}

/// A width no line reaches: a cell set at it is on one line.
const UNWRAPPED: f32 = 1.0e6;

/// The narrow no-break space set around code among words: gpui's line wrapper keeps it with its word.
const CODE_PAD: char = '\u{202F}';
/// A hidden backtick's room: the plate's padding and its margin.
const PADS: &str = "\u{202F}\u{202F}";
/// A hidden backtick's room at the edge of its paragraph: the padding.
const PAD: &str = "\u{202F}";

/// Whether every byte of `range` is in one of `out`.
fn covered(out: &[Range<usize>], range: Range<usize>) -> bool {
    let mut at = range.start;
    while at < range.end {
        match out.iter().filter(|h| h.start <= at && at < h.end).map(|h| h.end).max() {
            Some(end) => at = end,
            None => return false,
        }
    }
    true
}

/// A style a byte of the source.
#[derive(Clone, Copy, PartialEq)]
struct St {
    weight: FontWeight,
    italic: bool,
    strike: bool,
    mono: bool,
    /// Code among words, set in the look's smaller cut of the mono face.
    inline: bool,
    color: Hsla,
    chip: Option<Hsla>,
    underline: Option<Hsla>,
    wavy: Option<Hsla>,
    /// Up (above 0) or down, by the face's own figures.
    raise: i8,
}

fn ink_of(c: Rgb) -> Hsla {
    Rgba { r: c.0 as f32 / 255., g: c.1 as f32 / 255., b: c.2 as f32 / 255., a: 1. }.into()
}

/// What a layout goes by, and nothing that can change under it.
#[derive(Clone, Copy)]
pub(crate) struct Reader<'a> {
    pub doc: &'a Doc,
    pub analysis: &'a Analysis,
    pub look: &'a Look,
    pub rhythm: Rhythm,
    pub mode: Mode,
    /// The selection, while the marks around it show.
    pub sel: Option<(Pos, Pos)>,
    /// What the check marked, in order, and the offset of a word still
    /// being typed, which waits for its mark.
    pub issues: &'a [Issue],
    pub quiet: Option<usize>,
    pub pictures: &'a RefCell<Pictures>,
    /// A table's columns as a drag has them: its first line, and each width.
    pub hold: Option<&'a (usize, Vec<f32>)>,
    pub across: Across,
    /// Inside a block of HTML, which holds no other.
    pub nested: bool,
    /// A picture's width as a drag of its handle has it: its line, and the width.
    pub resize: Option<(usize, f32)>,
    /// The line of a picture or a frame whose words the bar's pencil
    /// opened: its line shows under it, the caret in it.
    pub editing: Option<usize>,
}

impl<'a> Reader<'a> {
    /// Whether the selection touches a line.
    pub fn on_line(&self, line: usize) -> bool {
        self.sel.is_some_and(|(a, b)| a.line <= line && line <= b.line)
    }

    fn touches(&self, r: &Range<usize>, inclusive: bool) -> bool {
        let Some((a, b)) = self.sel else { return false };
        // From the reading's line starts: `Doc::offset_of` sums every line
        // above, and this is asked for every span of every line.
        let offset = |p: Pos| self.analysis.line_starts.get(p.line).map_or_else(|| self.doc.offset_of(p), |s| s + p.col);
        let (ga, gb) = (offset(a), offset(b));
        if inclusive { ga <= r.end && gb >= r.start } else { ga < r.end && gb > r.start }
    }

    /// Whether a blank line is the room between two blocks, the short
    /// height Emaki's view sets them apart by (`rhythm::BLANK`). Of a run
    /// of blank lines one is, and the others are lines of their own, as
    /// tall as a line of words: a line made with ↩ is one at once, and a
    /// word typed on it moves nothing. The room is the run's last, or its
    /// first while the caret stands on the last, so the caret's line is a
    /// whole one and the run as tall as before.
    pub fn blank_room(&self, line: usize) -> bool {
        blank_room(self.analysis, line, self.sel.filter(|(a, b)| a == b).map(|(a, _)| a.line))
    }

    /// The marks hidden on a line, in the line's bytes, by the mode and
    /// where the caret is.
    pub fn hidden_on(&self, line: usize) -> Vec<Range<usize>> {
        let info = &self.analysis.lines[line];
        let in_table = matches!(info.kind, LineKind::TableFirst(_) | LineKind::TableRow(_));
        // A cell is a line of its own: the row's bars never show.
        let on_line = self.on_line(line) && !in_table;
        let start = self.analysis.line_starts[line];
        let mut hidden = Vec::new();
        if !on_line {
            hidden.extend(info.marks.iter().cloned());
        }
        // The indent the blocks around the line take is never drawn.
        if !info.lead.is_empty() {
            hidden.push(info.lead.clone());
        }
        if let Some(m) = &info.list {
            hidden.push(0..m.marker.end);
        } else if info.quote_depth > 0 && !on_line {
            // The quote's marks are in `marks`; the room before them goes too.
            if let Some(first) = info.marks.first() {
                hidden.push(0..first.start);
            }
        }
        for &ix in &self.analysis.line_spans[line] {
            let s = &self.analysis.spans[ix];
            let inclusive = !matches!(s.kind, SpanKind::Link(_) | SpanKind::WikiLink(_) | SpanKind::Image(_) | SpanKind::Break);
            if self.touches(&s.range, inclusive) {
                continue;
            }
            for r in [&s.open, &s.close] {
                let (a, b) = (r.start.max(start), r.end.min(start + self.doc.line(line).len()));
                if a < b {
                    hidden.push(a - start..b - start);
                }
            }
        }
        hidden
    }

    fn block_revealed(&self, first: usize, last: usize) -> bool {
        self.sel.is_some_and(|(a, b)| a.line <= last && b.line >= first)
    }

    /// Whether a line shows as it is written: a block's lines go together.
    fn revealed(&self, line: usize) -> bool {
        match &self.analysis.lines[line].kind {
            LineKind::FenceOpen(_) | LineKind::FenceClose | LineKind::Code => self.analysis.code_block_at(line).is_none_or(|b| self.block_revealed(b.first, b.last)),
            LineKind::TableFirst(_) | LineKind::TableRow(_) => false,
            _ if self.block_of_html(line).is_some() => self.block_of_html(line).is_some_and(|b| self.block_revealed(b.first, b.last)),
            _ => self.on_line(line),
        }
    }

    fn block_of_html(&self, line: usize) -> Option<&'a HtmlBlock> {
        if self.nested {
            return None;
        }
        self.analysis.html_block_at(line)
    }

    fn issues_on(&self, line: usize) -> &'a [Issue] {
        let from = self.analysis.line_starts[line];
        let to = from + self.doc.line(line).len();
        let a = self.issues.partition_point(|i| i.range.end <= from);
        let b = self.issues.partition_point(|i| i.range.start < to.max(from + 1));
        self.issues.get(a..b.max(a)).unwrap_or(&[])
    }

    pub fn look_key(&self, dark: bool) -> u64 {
        let mut h = DefaultHasher::new();
        self.look.text_family.hash(&mut h);
        self.look.mono_family.hash(&mut h);
        self.look.inline_family.hash(&mut h);
        // The CJK face too: a change of it alone left every row as it was
        // laid out until the note's tab was made again.
        self.look.cjk_family.hash(&mut h);
        self.look.text_px.to_bits().hash(&mut h);
        self.look.mono_px.to_bits().hash(&mut h);
        dark.hash(&mut h);
        (self.mode as u8).hash(&mut h);
        h.finish()
    }

    /// The whole note laid out at `width`, line by line, each only when
    /// its key changed. The tops and the total follow.
    pub fn lay_out_note(&self, cache: &mut Cache, width: f32, theme: &gpui_component::Theme, window: &mut Window) {
        let look_key = self.look_key(theme.mode.is_dark());
        let n = self.doc.line_count();
        self.pictures.borrow_mut().met.clear();
        // What a cell asks goes by the faces and sizes, not by the width.
        if cache.look_key != look_key {
            cache.asks.clear();
        }
        if cache.width != width || cache.look_key != look_key {
            cache.entries.clear();
            cache.width = width;
            cache.look_key = look_key;
        }
        // Lines came or went: each row is found by its key, wherever it
        // stood. Kept by its index alone, every row under an Enter was
        // laid out again.
        let mut spare: HashMap<u64, Entry> = HashMap::new();
        if cache.entries.len() != n {
            spare = std::mem::take(&mut cache.entries).into_iter().map(|e| (e.key, e)).collect();
        }
        let probe = crate::editor::tracing().then(std::time::Instant::now);
        self.color_code(cache, theme);
        if let Some(at) = probe {
            eprintln!("trace code colors {:.2}ms", at.elapsed().as_secs_f64() * 1000.);
        }
        let probe = crate::editor::tracing().then(std::time::Instant::now);
        self.make_grids(&mut cache.grids, &mut cache.asks, width, theme, window);
        if let Some(at) = probe {
            eprintln!("trace grids {:.2}ms", at.elapsed().as_secs_f64() * 1000.);
        }
        let mut tops = Vec::with_capacity(n);
        let mut y = 0.;
        for line in 0..n {
            let hidden = self.hidden_on(line);
            let colors: Vec<(Range<usize>, Hsla)> = code_colors_of(self.analysis, cache, line).to_vec();
            let revealed = self.revealed(line);
            let text = self.doc.line(line);
            let info = &self.analysis.lines[line];
            let mut h = DefaultHasher::new();
            text.hash(&mut h);
            for (r, c) in &colors {
                r.hash(&mut h);
                c.h.to_bits().hash(&mut h);
                c.s.to_bits().hash(&mut h);
                c.l.to_bits().hash(&mut h);
            }
            hidden.hash(&mut h);
            info.kind.hash_key(&mut h);
            info.task_done.hash(&mut h);
            info.list_depth.hash(&mut h);
            info.lead.hash(&mut h);
            info.quote_depth.hash(&mut h);
            revealed.hash(&mut h);
            (line == 0).hash(&mut h);
            (line > 0 && matches!(self.analysis.lines[line - 1].kind, LineKind::Heading(_))).hash(&mut h);
            (matches!(info.kind, LineKind::Blank) && self.blank_room(line)).hash(&mut h);
            // Ranges from the line's own start, as its row reads them: by
            // the whole text's, a letter typed made every line under it new.
            let start = self.analysis.line_starts[line] as i64;
            let local = |r: &Range<usize>| (r.start as i64 - start, r.end as i64 - start);
            for i in self.issues_on(line) {
                local(&i.range).hash(&mut h);
                (i.kind == Kind::Spelling).hash(&mut h);
                (self.quiet == Some(i.range.end)).hash(&mut h);
            }
            for &ix in &self.analysis.line_spans[line] {
                local(&self.analysis.spans[ix].range).hash(&mut h);
            }
            // A table's row, apart from its grid: the grid it is laid out on
            // goes in after, by its serial, not the key of the table's
            // words, by which a letter typed in one cell laid out every row
            // of its table again, their columns as before.
            let mut made_of = 0;
            if let LineKind::TableFirst(t) | LineKind::TableRow(t) = info.kind {
                let table = &self.analysis.tables[t];
                table.aligns.iter().for_each(|a| std::mem::discriminant(a).hash(&mut h));
                made_of = h.clone().finish();
                cache.grids.get(&table.first).map(|(_, g)| g.serial).hash(&mut h);
            }
            if let Some(b) = self.block_of_html(line).filter(|_| !revealed) {
                (b.first..=b.last).for_each(|l| self.doc.line(l).hash(&mut h));
            }
            if let Some(on) = self.picture_on(line) {
                self.resize.filter(|(l, _)| *l == line).map(|(_, w)| w.to_bits()).hash(&mut h);
                let mut pictures = self.pictures.borrow_mut();
                let path = pictures.find(&on.src);
                path.as_ref().is_some_and(|p| pictures.drawn.contains_key(p)).hash(&mut h);
                path.as_ref().and_then(|p| pictures.embed_heights.get(p)).map(|x| x.to_bits()).hash(&mut h);
                path.as_ref().and_then(|p| pictures.embed_widths.get(p)).map(|x| x.to_bits()).hash(&mut h);
                (self.editing == Some(line)).hash(&mut h);
            }
            let key = h.finish();
            let fresh = cache.entries.get(line).is_none_or(|e| e.key != key);
            if fresh {
                let entry = match spare.remove(&key) {
                    Some(kept) => kept,
                    None => {
                        let probe = crate::editor::tracing().then(std::time::Instant::now);
                        // The row that stood here, for a table's row on a new
                        // grid to keep its cells from.
                        let was = cache.entries.get(line).map(|e| e.row.clone());
                        let row = self.lay_out(line, &hidden, &colors, revealed, width, &cache.grids, (made_of, was.as_deref()), theme, window);
                        if let Some(at) = probe.filter(|at| at.elapsed().as_micros() > 2000) {
                            // What the line is made of, never its words.
                            let (han, other) = (text.chars().filter(|c| ('\u{4e00}'..='\u{9fff}').contains(c)).count(), text.chars().filter(|c| !c.is_ascii() && !('\u{2e80}'..='\u{ffef}').contains(c)).count());
                            eprintln!("trace slow line {line} {:.2}ms kind {:?} chars {} han {han} other {other}", at.elapsed().as_secs_f64() * 1000., std::mem::discriminant(&info.kind), text.chars().count());
                        }
                        let height = row.height();
                        Entry { key, height, row: Rc::new(row) }
                    }
                };
                if line < cache.entries.len() {
                    cache.entries[line] = entry;
                } else {
                    cache.entries.push(entry);
                }
            }
            tops.push(y);
            y += cache.entries[line].height;
        }
        cache.tops = tops;
        cache.total = y;
    }

    fn font(&self, family: &SharedString, weight: FontWeight, italic: bool) -> Font {
        let fallbacks = if *family == self.look.mono_family || self.look.inline_family.as_ref() == Some(family) { self.look.mono_fallbacks.clone() } else { self.look.text_fallbacks.clone() };
        Font { family: family.clone(), features: FontFeatures::default(), fallbacks, weight, style: if italic { FontStyle::Italic } else { FontStyle::Normal } }
    }

    /// Each code block's colors read again where its text changed: the
    /// toolkit's tree-sitter highlighter for the fence's language, the
    /// inks the theme's `highlight` table names, the same the note gets
    /// as it reads. A block with no language, or one the toolkit has no
    /// grammar for, keeps the plain ink.
    fn color_code(&self, cache: &mut Cache, theme: &gpui_component::Theme) {
        use gpui_component::highlighter::SyntaxHighlighter;
        // A block's colors are found by the key of its text where lines
        // came or went above it: kept by its first line alone, every block
        // under a line added was read by its grammar again.
        let mut old = std::mem::take(&mut cache.code_colors);
        for b in &self.analysis.code_blocks {
            if b.lang.is_empty() {
                continue;
            }
            let last = if b.closed { b.last.saturating_sub(1) } else { b.last };
            let lines: Vec<&str> = (b.first + 1..=last).filter(|&l| l < self.doc.line_count()).map(|l| self.doc.line(l)).collect();
            let code = lines.join("\n");
            let mut h = DefaultHasher::new();
            b.lang.hash(&mut h);
            code.hash(&mut h);
            theme.mode.is_dark().hash(&mut h);
            let key = h.finish();
            let here = old.get(&b.first).is_some_and(|(k, _)| *k == key);
            let kept = if here { old.remove(&b.first) } else { old.iter().find(|(_, (k, _))| *k == key).map(|(f, _)| *f).and_then(|f| old.remove(&f)) };
            if let Some(kept) = kept {
                cache.code_colors.insert(b.first, kept);
                continue;
            }
            // The highlighter is a third party's: a block it panics on is
            // left in one ink, and what the panic left of it is made again.
            let highlighters = &mut cache.highlighters;
            let syntax = theme.highlight_theme.clone();
            let read = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let hl = highlighters.entry(b.lang.clone()).or_insert_with(|| SyntaxHighlighter::new(&b.lang));
                let rope = ropey::Rope::from_str(&code);
                hl.update(None, &rope, None);
                hl.styles(&(0..code.len()), syntax.as_ref())
            }));
            let Ok(styled) = read else {
                cache.highlighters.remove(&b.lang);
                cache.code_colors.insert(b.first, (key, vec![Vec::new(); lines.len()]));
                continue;
            };
            // The block's bytes to each line's own.
            let mut per_line: Vec<Vec<(Range<usize>, Hsla)>> = vec![Vec::new(); lines.len()];
            let mut starts = Vec::with_capacity(lines.len());
            let mut at = 0;
            for l in &lines {
                starts.push(at);
                at += l.len() + 1;
            }
            for (range, style) in styled {
                let Some(color) = style.color else { continue };
                // From the line the range begins on, to the one it ends on:
                // not every line of the block for every range.
                let first = starts.partition_point(|&s| s <= range.start).saturating_sub(1);
                for (ix, l) in lines.iter().enumerate().skip(first) {
                    let (ls, le) = (starts[ix], starts[ix] + l.len());
                    if ls >= range.end {
                        break;
                    }
                    let (a, bb) = (range.start.max(ls), range.end.min(le));
                    if a < bb {
                        per_line[ix].push((a - ls..bb - ls, color));
                    }
                }
            }
            cache.code_colors.insert(b.first, (key, per_line));
        }
    }

    /// Each byte's style on a line, and where its links lead.
    fn styled(&self, line: usize, base_weight: FontWeight, mono_line: bool, muted_line: bool, colors: &[(Range<usize>, Hsla)], theme: &gpui_component::Theme) -> (Vec<St>, Vec<(Range<usize>, Target)>) {
        let info = &self.analysis.lines[line];
        let text = self.doc.line(line);
        let dark = theme.mode.is_dark();
        let muted = theme.muted_foreground;
        let ink = theme.foreground;
        let link = theme.link;
        let base = St { weight: base_weight, italic: false, strike: info.task_done, mono: mono_line, inline: false, color: if muted_line || info.task_done { muted } else { ink }, chip: None, underline: None, wavy: None, raise: 0 };
        let mut styles = vec![base; text.len()];
        let paint = |styles: &mut Vec<St>, r: Range<usize>, f: &dyn Fn(&mut St)| {
            for s in styles.iter_mut().take(r.end.min(text.len())).skip(r.start.min(text.len())) {
                f(s);
            }
        };
        // Code's own colors, from its language's grammar.
        for (r, c) in colors {
            paint(&mut styles, r.clone(), &|s| s.color = *c);
        }
        // Marks shown are quiet.
        for m in &info.marks {
            paint(&mut styles, m.clone(), &|s| {
                s.color = muted;
                s.weight = FontWeight::NORMAL;
            });
        }
        if let Some(m) = &info.list {
            paint(&mut styles, 0..m.marker.end, &|s| {
                s.color = muted;
                s.strike = false;
            });
        }
        let start = self.analysis.line_starts[line];
        let local = |r: &Range<usize>| r.start.saturating_sub(start).min(text.len())..r.end.saturating_sub(start).min(text.len());
        let chip_bg = theme.primary.opacity(if dark { 0.16 } else { 0.10 });
        let highlight_bg = theme.warning.opacity(if dark { 0.35 } else { 0.4 });
        let mut links: Vec<(Range<usize>, Target)> = Vec::new();
        let mut spans: Vec<&markdown::Span> = self.analysis.line_spans[line].iter().map(|&ix| &self.analysis.spans[ix]).collect();
        // The outer first, so an inner span paints over it.
        spans.sort_by_key(|s| std::cmp::Reverse(s.range.len()));
        for s in spans {
            let inner = local(&s.inner());
            let (open, close) = (local(&s.open), local(&s.close));
            let marks_muted = |st: &mut St| {
                st.color = muted;
                st.weight = base_weight;
                st.italic = false;
            };
            match &s.kind {
                // Semibold, as Emaki's view sets strong words.
                SpanKind::Strong => paint(&mut styles, inner.clone(), &|st| st.weight = FontWeight::SEMIBOLD),
                SpanKind::Em => paint(&mut styles, inner.clone(), &|st| st.italic = true),
                SpanKind::Strike => paint(&mut styles, inner.clone(), &|st| {
                    st.strike = true;
                    st.color = muted;
                }),
                SpanKind::Code => paint(&mut styles, inner.clone(), &|st| {
                    st.mono = true;
                    st.color = link;
                    st.chip = Some(chip_bg);
                }),
                SpanKind::Math => paint(&mut styles, inner.clone(), &|st| {
                    st.mono = true;
                    st.color = link;
                }),
                SpanKind::Highlight => paint(&mut styles, inner.clone(), &|st| st.chip = Some(highlight_bg)),
                SpanKind::Link(url) => {
                    paint(&mut styles, inner.clone(), &|st| {
                        st.color = link;
                        st.underline = Some(link.opacity(0.5));
                    });
                    links.push((inner.clone(), Target::Link(url.clone())));
                }
                SpanKind::WikiLink(name) => {
                    paint(&mut styles, inner.clone(), &|st| st.color = link);
                    links.push((inner.clone(), Target::Note(name.clone())));
                }
                SpanKind::Image(src) => {
                    paint(&mut styles, inner.clone(), &|st| {
                        st.color = link;
                        st.italic = true;
                    });
                    links.push((inner.clone(), Target::Link(src.clone())));
                }
                SpanKind::Footnote => paint(&mut styles, local(&s.range), &|st| st.color = link),
                SpanKind::Underline => paint(&mut styles, inner.clone(), &|st| st.underline = Some(st.color)),
                SpanKind::Sub => paint(&mut styles, inner.clone(), &|st| st.raise = -1),
                SpanKind::Sup => paint(&mut styles, inner.clone(), &|st| st.raise = 1),
                SpanKind::Small => paint(&mut styles, inner.clone(), &|st| st.color = muted),
                SpanKind::Color(color, wash) => paint(&mut styles, inner.clone(), &|st| {
                    if let Some(c) = color {
                        st.color = ink_of(*c);
                    }
                    if let Some(w) = wash {
                        st.chip = Some(ink_of(*w).opacity(0.5));
                    }
                }),
                SpanKind::Break | SpanKind::Quiet => paint(&mut styles, local(&s.range), &|st| {
                    st.mono = true;
                    st.color = muted;
                }),
            }
            paint(&mut styles, open, &marks_muted);
            paint(&mut styles, close, &marks_muted);
        }
        for issue in self.issues_on(line) {
            if issue.kind == Kind::Spelling && self.quiet == Some(issue.range.end) {
                continue;
            }
            let color = if issue.kind == Kind::Spelling { theme.danger } else { theme.info };
            paint(&mut styles, local(&issue.range), &|st| st.wavy = Some(color));
        }
        // Code among words, in a line that is not code, is in the cut.
        if !mono_line {
            for st in styles.iter_mut().filter(|st| st.mono) {
                st.inline = true;
            }
        }
        (styles, links)
    }

    /// Where a run of a line breaks at each `<br>` that does not show.
    fn para_ranges(&self, line: usize, range: Range<usize>, hidden: &[Range<usize>]) -> Vec<Range<usize>> {
        let start = self.analysis.line_starts[line];
        let mut out = Vec::new();
        let mut at = range.start;
        for &ix in &self.analysis.line_spans[line] {
            let s = &self.analysis.spans[ix];
            if s.kind != SpanKind::Break || s.range.start < start + range.start || s.range.end > start + range.end {
                continue;
            }
            let (a, b) = (s.range.start - start, s.range.end - start);
            if hidden.iter().any(|h| h.start <= a && b <= h.end) {
                out.push(at..a);
                at = b;
            }
        }
        out.push(at..range.end);
        out
    }

    /// The words of a run of a line in a box of `wrap` wide.
    #[allow(clippy::too_many_arguments)]
    fn flow(&self, line: usize, range: Range<usize>, styles: &[St], links: &[(Range<usize>, Target)], hidden: &[Range<usize>], font_px: f32, line_h: f32, wrap: f32, align: TextAlign, ink: Hsla, window: &mut Window) -> Flow {
        let text = self.doc.line(line);
        let mut paras = Vec::new();
        let mut top = 0.;
        let pads = self.code_pads(line, hidden);
        for r in self.para_ranges(line, range, hidden) {
            let mut out: Vec<Range<usize>> = hidden.to_vec();
            out.push(0..r.start);
            out.push(r.end..text.len());
            // A hidden backtick stands as the room around code's plate,
            // and is no longer hidden.
            let pads: Vec<&usize> = pads.iter().filter(|at| r.contains(at)).collect();
            for at in &pads {
                out = out.into_iter().flat_map(|h| if h.contains(at) { vec![h.start..**at, **at + 1..h.end] } else { vec![h] }).filter(|h| h.start < h.end).collect();
            }
            let mut swaps = raised_chars(text, r.clone(), styles, &out);
            // Code that begins or ends the paragraph stands at its edge, as
            // a letter would: its backtick there is the plate's padding
            // alone, with no margin outside it. A line a wrap begins is
            // gpui's line wrapper's, which leaves the margin at the end of
            // the line before.
            let edge = |at: usize| covered(&out, 0..at) || covered(&out, at + 1..text.len());
            swaps.extend(pads.iter().map(|&&at| (at..at + 1, if edge(at) { PAD.to_string() } else { PADS.to_string() })));
            swaps.sort_by_key(|(r, _)| r.start);
            swaps.dedup_by(|b, a| b.0.start < a.0.end);
            let shown = Shown::with(text, &out, &swaps);
            let mut runs: Vec<TextRun> = Vec::new();
            let mut chips: Vec<(Range<usize>, Hsla)> = Vec::new();
            for &(d, s, len, out_len) in &shown.pieces {
                let mut at = s;
                while at < s + len {
                    let st = styles[at];
                    let mut end = at + 1;
                    // A run ends only where a character does: a style carried
                    // over an edit may change inside one.
                    while end < s + len && (styles.get(end) == Some(&st) || !text.is_char_boundary(end)) {
                        end += 1;
                    }
                    let family = match (st.inline, &self.look.inline_family) {
                        (true, Some(cut)) => cut,
                        _ if st.mono => &self.look.mono_family,
                        _ => &self.look.text_family,
                    };
                    let underline = match (st.wavy, st.underline) {
                        (Some(c), _) => Some(UnderlineStyle { thickness: px(1.), color: Some(c), wavy: true }),
                        (None, Some(c)) => Some(UnderlineStyle { thickness: px(1.), color: Some(c), wavy: false }),
                        _ => None,
                    };
                    let swapped = len != out_len;
                    if swapped {
                        end = s + len;
                    }
                    runs.push(TextRun { len: if swapped { out_len } else { end - at }, font: self.font(family, st.weight, st.italic), color: st.color, background_color: None, underline, strikethrough: st.strike.then(|| StrikethroughStyle { thickness: px(1.), color: Some(st.color) }) });
                    if let Some(c) = st.chip {
                        let dr = if swapped { d..d + out_len } else { d + (at - s)..d + (end - s) };
                        match chips.last_mut() {
                            Some((r, col)) if r.end == dr.start && *col == c => r.end = dr.end,
                            _ => chips.push((dr, c)),
                        }
                    }
                    at = end;
                }
            }
            let shown_links: Vec<(Range<usize>, Target)> = links
                .iter()
                .filter_map(|(l, t)| {
                    let (a, b) = (shown.to_shown(l.start.max(r.start)), shown.to_shown(l.end.min(r.end)));
                    (a < b).then(|| (a..b, t.clone()))
                })
                .collect();
            let runs = crate::fonts::split_cjk(&shown.text, runs, &self.look.cjk_family, &self.look.cjk_fallbacks);
            let mut lines = window.text_system().shape_text(SharedString::from(shown.text.clone()), px(font_px), &runs, Some(px(wrap)), None).unwrap_or_default();
            let wrapped = lines.pop().unwrap_or_else(|| {
                let run = TextRun { len: 1, font: self.font(&self.look.text_family, FontWeight::NORMAL, false), color: ink, background_color: None, underline: None, strikethrough: None };
                window.text_system().shape_text(" ".into(), px(font_px), &[run], None, None).ok().and_then(|mut v| v.pop()).unwrap_or_default()
            });
            let mut para = Para { from: r.start, to: r.end, shown, line: wrapped, top, rows_x: Vec::new(), links: shown_links, chips };
            if align != TextAlign::Left {
                let len = para.line.len();
                para.rows_x = text_boxes(&para.line, 0..len, line_h, point(px(0.), px(0.)))
                    .iter()
                    .map(|b| match align {
                        TextAlign::Center => (wrap - f32::from(b.size.width)) / 2.,
                        _ => wrap - f32::from(b.size.width),
                    })
                    .collect();
            }
            top += para.rows() as f32 * line_h;
            paras.push(para);
        }
        // A plate reaches past its code by one narrow space, the inner of
        // the two each end has (`code_pads`).
        let font = self.font(&self.look.text_family, FontWeight::NORMAL, false);
        let pad = window.text_system().advance(window.text_system().resolve_font(&font), px(font_px), CODE_PAD).map_or(2., |s| f32::from(s.width));
        Flow { paras, line_h, pad, caret_h: Rhythm::caret(font_px, line_h), height: top, width: wrap, align }
    }

    /// Where on a line code among words has room around its plate, as Emaki's conversation gives it: by the line's bytes, each backtick of a code span that is hidden, drawn as two narrow no-break spaces in its place, the plate's padding and its margin. A table's cells have it too, and are measured with it (`row_asks`).
    fn code_pads(&self, line: usize, hidden: &[Range<usize>]) -> Vec<usize> {
        let text = self.doc.line(line);
        let start = self.analysis.line_starts[line];
        let local = |r: &Range<usize>| r.start.saturating_sub(start).min(text.len())..r.end.saturating_sub(start).min(text.len());
        let hid = |r: &Range<usize>| !r.is_empty() && hidden.iter().any(|h| h.start <= r.start && r.end <= h.end);
        let mut pads = Vec::new();
        for &ix in &self.analysis.line_spans[line] {
            let s = &self.analysis.spans[ix];
            if s.kind != SpanKind::Code {
                continue;
            }
            for mark in [local(&s.open), local(&s.close)] {
                if hid(&mark) {
                    pads.push(mark.start);
                }
            }
        }
        pads.sort();
        pads.dedup();
        pads
    }

    /// One line laid out: its words with the hidden marks taken out, in
    /// runs of the faces and inks its spans ask for, and its widgets.
    #[allow(clippy::too_many_arguments)]
    fn lay_out(&self, line: usize, hidden: &[Range<usize>], colors: &[(Range<usize>, Hsla)], revealed: bool, width: f32, grids: &HashMap<usize, (u64, Rc<Grid>)>, was: (u64, Option<&Row>), theme: &gpui_component::Theme, window: &mut Window) -> Row {
        let info = &self.analysis.lines[line];
        let rhythm = self.rhythm;
        let px_text = self.look.text_px;
        let muted = theme.muted_foreground;

        // What stands in place of the line, when the caret is away.
        if let LineKind::TableFirst(t) | LineKind::TableRow(t) = &info.kind {
            let table = &self.analysis.tables[*t];
            let (Some(row), Some((_, grid))) = (table.row_of(line), grids.get(&table.first)) else { return Row::Hidden };
            return self.table_row(table, row, grid.clone(), hidden, was, theme, window);
        }
        // A blank line as Emaki's view sets blocks apart, one height
        // whether the selection is on it or not, so a drag over it moves
        // nothing. The others of a run of them are lines of their own, as
        // tall as a line of words (`blank_room`).
        if info.kind == LineKind::Blank {
            if !self.blank_room(line) {
                return Row::Pad { lang: None, h: rhythm.line, blank: true };
            }
            let after_heading = line > 0 && matches!(self.analysis.lines[line - 1].kind, LineKind::Heading(_));
            let (heading, other) = rhythm::BLANK;
            return Row::Pad { lang: None, h: (px_text * if after_heading { heading } else { other }).round(), blank: true };
        }
        // A picture on a line of its own, in markdown or in HTML, stands as
        // a picture whether the caret is on its line or not.
        if let Some(row) = self.picture_row(line, revealed, width, theme, window) {
            return row;
        }
        if !revealed {
            if let Some(b) = self.block_of_html(line) {
                return if line == b.first { self.nested(b, width, theme, window) } else { Row::Hidden };
            }
            match &info.kind {
                LineKind::FenceOpen(lang) => {
                    // The language's mark at the plate's top right: its icon
                    // in its color and its name, the same the note reads with.
                    let lang = (!lang.is_empty()).then(|| {
                        let mark = crate::langs::of(lang);
                        let font = Font { family: theme.font_family.clone(), features: FontFeatures::default(), fallbacks: None, weight: FontWeight::NORMAL, style: FontStyle::Normal };
                        let run = TextRun { len: mark.name.len(), font, color: muted, background_color: None, underline: None, strikethrough: None };
                        let line = window.text_system().shape_line(SharedString::from(mark.name.clone()), px(crate::editor::MARK_PX), &[run], None);
                        (line, mark.icon, gpui::rgb(mark.rgb).into())
                    });
                    return Row::Pad { lang, h: rhythm.code_line, blank: false };
                }
                LineKind::FenceClose => return Row::Pad { lang: None, h: rhythm.code_line, blank: false },
                LineKind::SetextUnderline => return Row::Pad { lang: None, h: rhythm.line, blank: false },
                LineKind::Rule => return Row::Rule { inset: self.inset_of(info), line_h: rhythm.line },
                _ => {}
            }
        }
        // The size, weight and line of the words.
        let (font_px, base_weight, line_h, top_pad) = match &info.kind {
            LineKind::Heading(level) => {
                let (size, line_h, above) = rhythm.heading(self.look, *level);
                let weight = if *level == 1 { FontWeight::BOLD } else { FontWeight::SEMIBOLD };
                (size, weight, line_h, if line == 0 { 0. } else { above })
            }
            LineKind::Code | LineKind::FrontMatter | LineKind::FrontMatterEdge | LineKind::Html | LineKind::FenceOpen(_) | LineKind::FenceClose | LineKind::TableFirst(_) | LineKind::TableRow(_) => (self.look.mono_px, FontWeight::NORMAL, rhythm.code_line, 0.),
            _ => (px_text, FontWeight::NORMAL, rhythm.line, 0.),
        };
        let revealed_html = self.block_of_html(line).is_some();
        let mono_line = revealed_html || matches!(info.kind, LineKind::Code | LineKind::FrontMatter | LineKind::FrontMatterEdge | LineKind::Html | LineKind::FenceOpen(_) | LineKind::FenceClose | LineKind::TableFirst(_) | LineKind::TableRow(_));
        let muted_line = revealed_html || matches!(info.kind, LineKind::FrontMatter | LineKind::FrontMatterEdge | LineKind::Html | LineKind::FenceOpen(_) | LineKind::FenceClose | LineKind::SetextUnderline);
        let (styles, links) = self.styled(line, base_weight, mono_line, muted_line, colors, theme);

        let inset = self.inset_of(info);
        let on_plate = matches!(info.kind, LineKind::Code | LineKind::FenceOpen(_) | LineKind::FenceClose);
        let wrap = (width - inset - if on_plate { PLATE_X } else { 0. }).max(40.);
        let align = match self.across {
            Across::Center => TextAlign::Center,
            Across::End => TextAlign::Right,
            Across::Start => TextAlign::Left,
        };
        let len = self.doc.line(line).len();
        let flow = self.flow(line, 0..len, &styles, &links, hidden, font_px, line_h, wrap, align, theme.foreground, window);
        let widgets = self.widgets(line, top_pad, line_h, theme, window);
        Row::Text(TextRow { flow, inset, top_pad, widgets })
    }

    /// The widgets beside a line's words.
    fn widgets(&self, line: usize, top_pad: f32, line_h: f32, theme: &gpui_component::Theme, window: &mut Window) -> Vec<Widget> {
        let info = &self.analysis.lines[line];
        let text = self.doc.line(line);
        let px_text = self.look.text_px;
        let muted = theme.muted_foreground;
        let mut widgets = Vec::new();
        if let Some(m) = &info.list {
            let depth = m.depth as f32;
            // By the item's words, not by code a fence on its line sets in.
            let inset = self.column_of(info);
            let x_mark = inset - LIST_INDENT * 0.5;
            match m.kind {
                // A hairline in the quiet ink, shorter below the first level.
                ListKind::Bullet => {
                    let long = if m.depth == 0 { BULLET_LONG.0 } else { BULLET_LONG.1 };
                    widgets.push(Widget::Bullet { x: inset - BULLET_IN * px_text, y: top_pad + line_h * BULLET_Y, w: long * px_text });
                }
                ListKind::Ordered(_) => {
                    let number = text[m.marker.start..m.marker.end].trim_end().to_string();
                    let run = TextRun { len: number.len(), font: self.font(&self.look.text_family, FontWeight::NORMAL, false), color: muted, background_color: None, underline: None, strikethrough: None };
                    let shaped = window.text_system().shape_line(number.into(), px(px_text), &[run], None);
                    let x = inset - 6. - f32::from(shaped.width());
                    widgets.push(Widget::Number { line: shaped, x, y: top_pad });
                }
                ListKind::Task(done) => {
                    let side = (px_text * 0.95).round();
                    let bounds = Bounds::new(point(px(x_mark - side / 2.), px(top_pad + (line_h - side) / 2.)), size(px(side), px(side)));
                    widgets.push(Widget::Task { bounds, done });
                }
            }
            for d in 0..depth as usize {
                widgets.push(Widget::Guide { x: self.base_inset(info) + LIST_INDENT * d as f32 + LIST_INDENT * 0.5 });
            }
        } else if info.list_depth > 0 && info.kind != LineKind::Blank {
            for d in 0..info.list_depth {
                widgets.push(Widget::Guide { x: self.base_inset(info) + LIST_INDENT * d as f32 + LIST_INDENT * 0.5 });
            }
        }
        for d in 0..info.quote_depth {
            widgets.push(Widget::Bar { x: QUOTE_INDENT * d as f32 + 2. });
        }
        widgets
    }

    /// Where a line's words begin: in by its quotes and its list levels.
    pub fn base_inset(&self, info: &markdown::LineInfo) -> f32 {
        QUOTE_INDENT * info.quote_depth as f32
    }

    /// Where the words of a line's block begin: in by its quotes and its list levels. A code block's plate starts here, so one in a list item stands under the item's words.
    pub fn column_of(&self, info: &markdown::LineInfo) -> f32 {
        let base = self.base_inset(info);
        match &info.list {
            Some(m) => base + LIST_INDENT * (m.depth as f32 + 1.),
            None => base + LIST_INDENT * info.list_depth as f32,
        }
    }

    /// Code and its fences stand in from the plate's edge.
    fn inset_of(&self, info: &markdown::LineInfo) -> f32 {
        let on_plate = matches!(info.kind, LineKind::Code | LineKind::FenceOpen(_) | LineKind::FenceClose);
        self.column_of(info) + if on_plate { PLATE_X } else { 0. }
    }

    // -- tables -------------------------------------------------------------

    /// Each table's columns made again where its words changed, as they
    /// stand with no caret near, so a cell's marks showing never moves
    /// the grid. As far as the room goes each column is as wide as its
    /// longest line asks; past that each keeps its longest word and the
    /// room left is shared by what the rest ask, as a browser sets a
    /// table, so a word is broken only where the room gives out.
    fn make_grids(&self, grids: &mut HashMap<usize, (u64, Rc<Grid>)>, asks: &mut Asks, width: f32, theme: &gpui_component::Theme, window: &mut Window) {
        grids.retain(|first, _| self.analysis.tables.iter().any(|t| t.first == *first));
        for t in &self.analysis.tables {
            let mut h = DefaultHasher::new();
            width.to_bits().hash(&mut h);
            // Its room: a table moved into a quote or a list is narrower.
            self.inset_of(&self.analysis.lines[t.first]).to_bits().hash(&mut h);
            self.look.text_family.hash(&mut h);
            self.look.text_px.to_bits().hash(&mut h);
            t.rows.hash(&mut h);
            t.shares.iter().flatten().for_each(|s| s.to_bits().hash(&mut h));
            self.spans().hash(&mut h);
            let held = self.hold.filter(|(first, _)| *first == t.first);
            held.iter().flat_map(|(_, c)| c).for_each(|c| c.to_bits().hash(&mut h));
            let key = h.finish();
            if grids.get(&t.first).is_some_and(|(k, _)| *k == key) {
                continue;
            }
            let room = (width - self.inset_of(&self.analysis.lines[t.first])).max(80.);
            let (set, fit, wants) = self.columns_of(t, room, asks, theme, window);
            let cols = match held {
                Some((_, c)) if c.len() == t.columns() => c.clone(),
                _ => set,
            };
            // The same columns in the same room, as after most letters typed
            // in a cell: the grid stands, and with it every row laid out on
            // it but the one typed in.
            if let Some(old) = grids.get(&t.first).map(|(_, g)| g.clone()).filter(|g| g.cols == cols && g.room == room && g.fit == fit && g.asks == wants) {
                grids.insert(t.first, (key, old));
                continue;
            }
            let mut xs = Vec::with_capacity(cols.len());
            let mut x = 0.;
            for c in &cols {
                xs.push(x);
                x += c;
            }
            let serial = GRID_SERIAL.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
            grids.insert(t.first, (key, Rc::new(Grid { cols, xs, width: x, fit, room, asks: wants, shift: std::cell::Cell::new(0.), serial })));
        }
        // What is kept of rows that are gone (each letter typed in a row
        // leaves the row as it was) is let go once it outgrows the rows
        // there are.
        let rows: usize = self.analysis.tables.iter().map(|t| t.cells.len()).sum();
        if asks.len() > rows * 2 + 256 {
            let at_rest = Reader { sel: None, ..*self };
            let live: std::collections::HashSet<u64> = self.analysis.tables.iter().flat_map(|t| (0..t.cells.len()).map(|ri| at_rest.asks_key(t, ri, &at_rest.hidden_on(t.line_of(ri))))).collect();
            asks.retain(|key, _| live.contains(key));
        }
    }

    /// The key of what a table's row asks at rest (`row_asks`): its line and
    /// what is read of it, in the line's own bytes, as a row's key is.
    fn asks_key(&self, t: &Table, ri: usize, hidden: &[Range<usize>]) -> u64 {
        let line = t.line_of(ri);
        let text = self.doc.line(line);
        let start = self.analysis.line_starts[line];
        let local = |r: &Range<usize>| r.start.saturating_sub(start).min(text.len())..r.end.saturating_sub(start).min(text.len());
        let mut h = DefaultHasher::new();
        text.hash(&mut h);
        (ri == 0, t.columns(), self.rhythm.cell_px.to_bits()).hash(&mut h);
        t.cells.get(ri).hash(&mut h);
        hidden.hash(&mut h);
        for &ix in &self.analysis.line_spans[line] {
            let s = &self.analysis.spans[ix];
            for r in [&s.range, &s.open, &s.close] {
                local(r).hash(&mut h);
            }
        }
        h.finish()
    }

    /// What each cell of a table's row asks, set as it is drawn on one line
    /// however long: code in its own face with its plate's room, a run of
    /// Chinese in its own. Measured in the words' face, a column of file
    /// names came out narrower than its names, and each broke before its
    /// end. Kept by the row's key, so a letter typed in a table measures its
    /// own row and a new width measures none.
    fn row_asks(&self, t: &Table, ri: usize, asks: &mut Asks, theme: &gpui_component::Theme, window: &mut Window) -> Rc<Vec<(f32, f32)>> {
        let line = t.line_of(ri);
        let hidden = self.hidden_on(line);
        let key = self.asks_key(t, ri, &hidden);
        if let Some(kept) = asks.get(&key) {
            return kept.clone();
        }
        // The head's words are set as the others are, as Emaki's view sets
        // them; its shade tells it.
        let weight = FontWeight::NORMAL;
        let (styles, links) = self.styled(line, weight, false, false, &[], theme);
        let n = t.columns();
        let mut row = vec![(0f32, 0f32); n];
        for (ci, spot) in t.cells[ri].iter().enumerate().take(n) {
            let flow = self.flow(line, spot.clone(), &styles, &links, &hidden, self.rhythm.cell_px, self.rhythm.cell_line, UNWRAPPED, TextAlign::Left, theme.foreground, window);
            for para in &flow.paras {
                if para.shown.text.is_empty() {
                    continue;
                }
                let laid = &para.line.unwrapped_layout;
                row[ci].0 = row[ci].0.max(f32::from(laid.width));
                for word in unbroken(&para.shown.text) {
                    row[ci].1 = row[ci].1.max(f32::from(laid.x_for_index(word.end) - laid.x_for_index(word.start)));
                }
            }
        }
        let row = Rc::new(row);
        asks.insert(key, row.clone());
        row
    }

    /// The columns' widths, and each column as wide as its words ask (the
    /// two the same where the person set none). A width set is its share
    /// of the room, so a table set narrower stays so.
    fn columns_of(&self, t: &Table, room: f32, asks: &mut Asks, theme: &gpui_component::Theme, window: &mut Window) -> (Vec<f32>, Vec<f32>, f32) {
        let n = t.columns();
        let at_rest = Reader { sel: None, ..*self };
        let (mut most, mut least) = (vec![0f32; n], vec![0f32; n]);
        for ri in 0..t.cells.len() {
            for (ci, (line, word)) in at_rest.row_asks(t, ri, asks, theme, window).iter().enumerate().take(n) {
                most[ci] = most[ci].max(*line);
                least[ci] = least[ci].max(*word);
            }
        }
        let pad = CELL_X * 2. + 1.;
        let most: Vec<f32> = most.iter().map(|w| (w + pad).max(LEAST_COLUMN)).collect();
        // A column is not pressed narrower than a few words' width (or its
        // own, when narrower): past that its words broke at every space and
        // the table read a word a line. Such a table is wider than its room
        // and moves along it under a finger or the wheel.
        // A column of many words keeps some half of a narrow room, and at
        // most some twenty-two letters' width of a wide one, and a short
        // one some seven letters' (its longest word's, when longer),
        // before the table is let past its room.
        let readable = (self.look.text_px * READ_COLUMN_EMS).round();
        let keeps = (room * 0.55).clamp(readable, (self.look.text_px * KEPT_COLUMN_EMS).round());
        let least: Vec<f32> = least.iter().zip(&most).map(|(w, m)| if *m > keeps { keeps } else { (w + pad).max(LEAST_COLUMN).max(readable).min(*m) }).collect();
        let full = self.spans();
        let fit = if most.iter().sum::<f32>() <= room {
            // Its words' widths, and on a phone the room's whole width,
            // the rest shared as each column is wide.
            let sum: f32 = most.iter().sum();
            if full { most.iter().map(|m| (m + (room - sum) * m / sum.max(1.)).floor()).collect() } else { most.clone() }
        } else {
            shared(&most, &least, room.max(least.iter().sum()))
        };
        let set = match t.shares.as_ref().filter(|s| s.len() == n && !full) {
            Some(shares) => shares.iter().zip(&least).map(|(s, l)| (s / 100. * room).round().max(LEAST_COLUMN).max(*l)).collect(),
            None => fit.clone(),
        };
        (set, fit, most.iter().sum())
    }

    /// Whether a table spans its room, the room its words leave shared as
    /// each column is wide, the file's widths not read: on a phone
    /// (`widgets::full_width`), and in a table of data's frame, which is
    /// itself as wide as the table asks or as the line sets it
    /// (`Pictures::span`).
    fn spans(&self) -> bool {
        crate::widgets::full_width() || self.pictures.borrow().span
    }

    #[allow(clippy::too_many_arguments)]
    /// A table's row on its grid. `was` is the key of what the row is made
    /// from but its grid, and the row that stood on its line: where that is
    /// this row on another grid (a column widened by a letter typed, or
    /// dragged), a cell whose column is as wide as it was is kept as it is,
    /// and only the others are set again.
    fn table_row(&self, t: &Table, row: usize, grid: Rc<Grid>, hidden: &[Range<usize>], was: (u64, Option<&Row>), theme: &gpui_component::Theme, window: &mut Window) -> Row {
        let line = t.line_of(row);
        let rhythm = self.rhythm;
        let weight = FontWeight::NORMAL;
        let (made_of, was) = was;
        let was = match was {
            Some(Row::Table(r)) if r.made_of == made_of && made_of != 0 => Some(r),
            _ => None,
        };
        let mut styled = None;
        let spots: Vec<Range<usize>> = t.cells.get(row).cloned().unwrap_or_default();
        let mut cells = Vec::with_capacity(grid.cols.len());
        let mut tallest = rhythm.cell_line;
        for (ci, col) in grid.cols.iter().enumerate() {
            if let Some(kept) = was.filter(|r| r.grid.cols.get(ci) == Some(col)).and_then(|r| r.cells.get(ci)) {
                tallest = tallest.max(kept.height);
                cells.push(kept.clone());
                continue;
            }
            let (styles, links) = styled.get_or_insert_with(|| self.styled(line, weight, false, false, &[], theme));
            let range = spots.get(ci).cloned().unwrap_or_else(|| {
                let end = self.doc.line(line).len();
                end..end
            });
            let align = match t.aligns.get(ci) {
                Some(Align::Center) => TextAlign::Center,
                Some(Align::Right) => TextAlign::Right,
                _ => TextAlign::Left,
            };
            let wrap = (col - CELL_X * 2.).max(10.);
            let flow = self.flow(line, range, styles, links, hidden, rhythm.cell_px, rhythm.cell_line, wrap, align, theme.foreground, window);
            tallest = tallest.max(flow.height);
            cells.push(Rc::new(flow));
        }
        let inset = self.inset_of(&self.analysis.lines[line]);
        Row::Table(TableRow { grid, head: row == 0, cells, spots, height: tallest + rhythm.cell_y * 2., inset, cell_y: rhythm.cell_y, made_of })
    }

    // -- a block of HTML and a picture ---------------------------------------

    /// A block of HTML as it reads: the markdown that says the same
    /// (`html::to_markdown`), laid out as any note is.
    fn nested(&self, block: &HtmlBlock, width: f32, theme: &gpui_component::Theme, window: &mut Window) -> Row {
        let source: Vec<&str> = (block.first..=block.last).map(|l| self.doc.line(l)).collect();
        let reads = html::to_markdown(&source.join("\n"));
        if reads.markdown.is_empty() {
            return Row::Pad { lang: None, h: self.rhythm.line, blank: false };
        }
        let doc = Doc::from_text(&reads.markdown);
        let analysis = markdown::analyze(&reads.markdown);
        let inner = Reader { doc: &doc, analysis: &analysis, sel: None, mode: Mode::Reading, issues: &[], quiet: None, hold: None, across: reads.across, nested: true, ..*self };
        let (mut grids, mut asks) = (HashMap::new(), Asks::new());
        inner.make_grids(&mut grids, &mut asks, width, theme, window);
        let mut rows = Vec::with_capacity(doc.line_count());
        let mut y = 0.;
        for line in 0..doc.line_count() {
            let hidden = inner.hidden_on(line);
            let row = inner.lay_out(line, &hidden, &[], false, width, &grids, (0, None), theme, window);
            let h = row.height();
            rows.push((y, row));
            y += h;
        }
        let code = analysis.code_blocks.iter().map(|b| (b.first, b.last, 0.)).collect();
        let tables = analysis.tables.iter().map(|t| (t.first, t.last)).collect();
        Row::Nested(NestedRow { rows, height: y, plates: Plates { code, tables } })
    }

    /// The picture a line holds and nothing else: `![words](src)`, or an
    /// `<img>` or an `<embed>` alone or in a block that places it.
    pub(crate) fn picture_on(&self, line: usize) -> Option<PictureOn> {
        let kind = &self.analysis.lines[line].kind;
        let text = self.doc.line(line);
        if *kind == LineKind::Html || (*kind == LineKind::Text && text.trim_start().starts_with('<')) {
            if let Some(c) = html::card_line(text) {
                return Some(PictureOn { src: c.href, asked: None, across: c.across, words: c.words, html: true, card: Some(c.size) });
            }
            let p = html::picture_line(text)?;
            return Some(PictureOn { src: p.src, asked: p.width, across: p.across, words: p.alt, html: true, card: None });
        }
        if *kind != LineKind::Text {
            return None;
        }
        let start = self.analysis.line_starts[line];
        let lead = text.len() - text.trim_start().len();
        let words = text.trim();
        if words.is_empty() {
            return None;
        }
        self.analysis.line_spans[line].iter().map(|&ix| &self.analysis.spans[ix]).find_map(|s| {
            let SpanKind::Image(src) = &s.kind else { return None };
            if s.range.start != start + lead || s.range.len() != words.len() {
                return None;
            }
            let inner = s.inner();
            let asked = picture_width(words, self.analysis, s, text, start);
            let mut words = inner.start - start..inner.end - start;
            if asked.is_some() {
                if let Some(bar) = text.get(words.clone()).and_then(|w| w.rfind('|')) {
                    words.end = words.start + bar;
                }
            }
            Some(PictureOn { src: src.clone(), asked, across: None, words, html: false, card: None })
        })
    }

    fn picture_row(&self, line: usize, revealed: bool, width: f32, theme: &gpui_component::Theme, window: &mut Window) -> Option<Row> {
        let on = self.picture_on(line)?;
        let info = &self.analysis.lines[line];
        let inset = self.inset_of(info);
        let room = (width - inset).max(40.);
        if let Some(size) = on.card {
            return self.card_row(line, &on, size, inset, room);
        }
        let mut pictures = self.pictures.borrow_mut();
        let path = pictures.find(&on.src)?;
        let embed = is_framed(&path);
        // A PDF's frame is sized as a picture is, by its first page: its
        // own width in points (100%) or the width the line asks, never past
        // the words, and as tall as that page there, so one page shows
        // whole. A document's is as wide as the words and as tall as its
        // words up to a height (`embed.rs`).
        let full = crate::widgets::full_width();
        let held = if full { Some(room) } else { self.resize.filter(|(l, _)| *l == line).map(|(_, w)| w) };
        let (natural, tall, pw, ph) = if embed && onyx_core::vault::is_pdf(&path) {
            let (w, h) = pictures.size_of(&path).unwrap_or((612, 792));
            let (natural, tall) = (w as f32, h as f32);
            let wide = held.unwrap_or(on.asked.map_or(natural, |a| a.in_room(room))).min(room).max(crate::embed::CONTROL_LEAST.min(room)).round();
            (natural, tall, wide, ((wide - 2.) * tall / natural.max(1.)).round() + 2.)
        } else if embed && onyx_core::preview::is_table(&path) {
            // A table of data is as wide as its table asks (`Embed::natural`)
            // or the width the line asks, placed as a picture is.
            let least = crate::embed::SHEET_LEAST.min(room);
            let natural = pictures.embed_widths.get(&path).copied().unwrap_or(room).clamp(least, room);
            let body = pictures.embed_heights.get(&path).map_or(crate::embed::WORDS_MOST, |h| h.clamp(crate::embed::WORDS_LEAST, crate::embed::WORDS_MOST)).round();
            let wide = held.unwrap_or(on.asked.map_or(natural, |a| a.in_room(room))).min(room).max(least).round();
            (natural, body, wide, body)
        } else if embed {
            let body = pictures.embed_heights.get(&path).map_or(crate::embed::WORDS_MOST, |h| h.clamp(crate::embed::WORDS_LEAST, crate::embed::WORDS_MOST)).round();
            (room, body + 2., room, body + 2.)
        } else {
            let (w, h) = pictures.size_of(&path)?;
            if !pictures.drawn.contains_key(&path) && !pictures.wanted.contains(&path) {
                pictures.wanted.push(path.clone());
            }
            let (natural, tall) = (w as f32, h as f32);
            let wide = held.unwrap_or(on.asked.map_or(natural, |a| a.in_room(room)));
            // A width asked for is kept, up to the room; one not asked for
            // keeps the picture within the view's height too.
            let k = if held.is_some() || on.asked.is_some() { wide.min(room) / natural } else { own_width((natural, tall), room) / natural }.max(0.01);
            (natural, tall, (natural * k).round(), (tall * k).round())
        };
        let bar = embed || !pictures.framed;
        drop(pictures);
        let cw = pw;
        // A document's frame runs the words' width: placing it moves nothing.
        let across = on.across.unwrap_or(self.across);
        let x = inset
            + match across {
                Across::Center => (room - cw) / 2.,
                Across::End => room - cw,
                Across::Start => 0.,
            };
        // The caption: small and quiet, centered under the control, no
        // narrower than a short line of words: the line whole, as written,
        // once the bar's pencil put the caret there (`editor/picture.rs`).
        let source = (revealed && self.editing == Some(line)).then(|| {
            let len = self.doc.line(line).len();
            let (styles, links) = self.styled(line, FontWeight::NORMAL, false, false, &[], theme);
            let styles: Vec<St> = styles.into_iter().map(|st| St { color: theme.muted_foreground, ..st }).collect();
            let wide = cw.max(room.min(360.)).min(room);
            let left = (x + cw / 2. - wide / 2.).clamp(inset, inset + room - wide);
            let small = (self.look.text_px * 0.8).round();
            let flow = self.flow(line, 0..len, &styles, &links, &[], small, (small * 1.5).round(), wide, TextAlign::Center, theme.muted_foreground, window);
            TextRow { flow, inset: left, top_pad: PIECE_PAD + ph + CAPTION_GAP, widgets: Vec::new() }
        });
        Some(Row::Picture(PictureRow { path, x, w: cw, h: ph, bar, source, across, room, natural: (natural, tall), embed, card: None, web: false, href: String::new(), pad: PIECE_PAD }))
    }

    /// A link shown as a card: a file it leads to, or a page of the web.
    /// Its height goes by its size alone, and a large one's by its width,
    /// so nothing moves as what it shows arrives (`card.rs`). One that
    /// leads nowhere stands as the words it is, and so does one with the
    /// caret in its line.
    fn card_row(&self, line: usize, on: &PictureOn, size: CardSize, inset: f32, room: f32) -> Option<Row> {
        // While the caret is in its line, it is its words.
        if self.editing == Some(line) {
            return None;
        }
        let web = onyx_core::link_card::is_web(&on.src);
        let path = if web { PathBuf::from(&on.src) } else { self.pictures.borrow_mut().find_any(&on.src)? };
        let (w, h) = crate::card::card_size(size, room);
        // On a phone a large card is as wide as the words too.
        let (w, h) = if crate::widgets::full_width() && size == CardSize::Large { (room, h - (w * 0.5).round() + (room * 0.5).round()) } else { (w, h) };
        // Only a large card is narrower than the words, and so placed.
        let across = on.across.filter(|_| size == CardSize::Large).unwrap_or(Across::Start);
        let x = inset
            + match across {
                Across::Center => ((room - w) / 2.).round(),
                Across::End => room - w,
                Across::Start => 0.,
            };
        Some(Row::Picture(PictureRow { path, x, w, h, bar: false, source: None, across, room, natural: (w, h), embed: true, card: Some(size), web, href: on.src.clone(), pad: PIECE_PAD }))
    }
}

/// What of a run stands raised or lowered and has a character of its own
/// for it: text has one size to a line, so `<sup>2</sup>` is drawn as `²`.
/// Hidden bytes are passed by, and a word with no such character stands
/// as it is.
fn raised_chars(text: &str, range: Range<usize>, styles: &[St], hidden: &[Range<usize>]) -> Vec<(Range<usize>, String)> {
    let Some(words) = text.get(range.clone()) else { return Vec::new() };
    let mut swaps = Vec::new();
    for (i, c) in words.char_indices() {
        let at = range.start + i;
        let raise = styles.get(at).map_or(0, |s| s.raise);
        if raise == 0 || hidden.iter().any(|h| h.contains(&at)) {
            continue;
        }
        if let Some(to) = raised(c, raise > 0) {
            swaps.push((at..at + c.len_utf8(), to.to_string()));
        }
    }
    swaps
}

/// A character's raised or lowered form, where Unicode has one.
fn raised(c: char, up: bool) -> Option<char> {
    const UP: &[(char, char)] = &[('0', '⁰'), ('1', '¹'), ('2', '²'), ('3', '³'), ('4', '⁴'), ('5', '⁵'), ('6', '⁶'), ('7', '⁷'), ('8', '⁸'), ('9', '⁹'), ('+', '⁺'), ('-', '⁻'), ('=', '⁼'), ('(', '⁽'), (')', '⁾'), ('a', 'ᵃ'), ('b', 'ᵇ'), ('c', 'ᶜ'), ('d', 'ᵈ'), ('e', 'ᵉ'), ('f', 'ᶠ'), ('g', 'ᵍ'), ('h', 'ʰ'), ('i', 'ⁱ'), ('j', 'ʲ'), ('k', 'ᵏ'), ('l', 'ˡ'), ('m', 'ᵐ'), ('n', 'ⁿ'), ('o', 'ᵒ'), ('p', 'ᵖ'), ('r', 'ʳ'), ('s', 'ˢ'), ('t', 'ᵗ'), ('u', 'ᵘ'), ('v', 'ᵛ'), ('w', 'ʷ'), ('x', 'ˣ'), ('y', 'ʸ'), ('z', 'ᶻ')];
    const DOWN: &[(char, char)] = &[('0', '₀'), ('1', '₁'), ('2', '₂'), ('3', '₃'), ('4', '₄'), ('5', '₅'), ('6', '₆'), ('7', '₇'), ('8', '₈'), ('9', '₉'), ('+', '₊'), ('-', '₋'), ('=', '₌'), ('(', '₍'), (')', '₎'), ('a', 'ₐ'), ('e', 'ₑ'), ('h', 'ₕ'), ('i', 'ᵢ'), ('j', 'ⱼ'), ('k', 'ₖ'), ('l', 'ₗ'), ('m', 'ₘ'), ('n', 'ₙ'), ('o', 'ₒ'), ('p', 'ₚ'), ('r', 'ᵣ'), ('s', 'ₛ'), ('t', 'ₜ'), ('u', 'ᵤ'), ('v', 'ᵥ'), ('x', 'ₓ')];
    (if up { UP } else { DOWN }).iter().find(|(from, _)| *from == c).map(|(_, to)| *to)
}

/// The width a picture's span asks for: `<img width>`, or Obsidian's
/// `![alt|300](src)` and `![[a.png|300]]`.
fn picture_width(written: &str, analysis: &Analysis, span: &markdown::Span, text: &str, start: usize) -> Option<html::Width> {
    let _ = analysis;
    if written.starts_with('<') {
        return match html::read_tag(written) {
            html::Tag::Image { width, .. } => width,
            _ => None,
        };
    }
    let inner = span.inner();
    let words = text.get(inner.start.checked_sub(start)?..inner.end.checked_sub(start)?)?;
    onyx_core::marks::asked(words)
}

/// How wide a picture of `natural` size stands when no width is asked:
/// its own, as far as the room goes, and no taller than most of it.
pub(crate) fn own_width(natural: (f32, f32), room: f32) -> f32 {
    let (w, h) = (natural.0.max(1.), natural.1.max(1.));
    w * (room / w).min(room * MOST_PICTURE / h).min(1.)
}

/// The widths of columns that want `most` and hold at `least`, in `room`.
pub(crate) fn shared(most: &[f32], least: &[f32], room: f32) -> Vec<f32> {
    let (top, bottom): (f32, f32) = (most.iter().sum(), least.iter().sum());
    if top <= room {
        return most.to_vec();
    }
    if bottom >= room {
        let k = room / bottom.max(1.);
        return least.iter().map(|w| (w * k).floor()).collect();
    }
    let k = (room - bottom) / (top - bottom).max(1.);
    least.iter().zip(most).map(|(l, m)| (l + (m - l) * k).floor()).collect()
}

/// Whether blank line `line` is its run's room (`Reader::blank_room`),
/// with the caret on line `caret`.
fn blank_room(analysis: &Analysis, line: usize, caret: Option<usize>) -> bool {
    let blank = |l: usize| analysis.lines.get(l).is_some_and(|i| matches!(i.kind, LineKind::Blank));
    let (mut first, mut last) = (line, line);
    while first > 0 && blank(first - 1) {
        first -= 1;
    }
    while blank(last + 1) {
        last += 1;
    }
    // A blank line alone is the room while the caret is off it, and a
    // whole line while the caret stands on it: there is no other line to
    // take the room, and the caret's line short, its caret stood into the
    // line over it and the line grew at the first word typed.
    if first == last {
        return caret != Some(line);
    }
    line == if caret == Some(last) { first } else { last }
}

/// The runs that cannot break, by their bytes: a word, with the no-break
/// spaces beside it (the room around code's plate, `CODE_PAD`); a wide
/// character breaks anywhere, so it is its own.
pub(crate) fn unbroken(text: &str) -> Vec<Range<usize>> {
    let wide = |c: char| (c as u32) >= 0x2E80;
    let space = |c: char| c.is_whitespace() && !matches!(c, '\u{A0}' | '\u{2007}' | '\u{202F}');
    let mut runs = Vec::new();
    let mut start = None;
    for (i, c) in text.char_indices() {
        if space(c) || wide(c) {
            if let Some(s) = start.take() {
                runs.push(s..i);
            }
            if wide(c) {
                runs.push(i..i + c.len_utf8());
            }
        } else if start.is_none() {
            start = Some(i);
        }
    }
    if let Some(s) = start {
        runs.push(s..text.len());
    }
    runs
}

/// The colors of a code line, from its block's reading.
fn code_colors_of<'c>(analysis: &Analysis, cache: &'c Cache, line: usize) -> &'c [(Range<usize>, Hsla)] {
    let Some(b) = analysis.code_block_at(line) else { return &[] };
    let Some((_, per_line)) = cache.code_colors.get(&b.first) else { return &[] };
    line.checked_sub(b.first + 1).and_then(|ix| per_line.get(ix)).map(|v| v.as_slice()).unwrap_or(&[])
}

trait HashKey {
    fn hash_key(&self, h: &mut DefaultHasher);
}

impl HashKey for LineKind {
    fn hash_key(&self, h: &mut DefaultHasher) {
        match self {
            LineKind::Text => 0u8.hash(h),
            LineKind::Blank => 1u8.hash(h),
            LineKind::Heading(l) => (2u8, l).hash(h),
            LineKind::SetextUnderline => 3u8.hash(h),
            LineKind::FenceOpen(l) => (4u8, l).hash(h),
            LineKind::FenceClose => 5u8.hash(h),
            LineKind::Code => 6u8.hash(h),
            LineKind::FrontMatterEdge => 7u8.hash(h),
            LineKind::FrontMatter => 8u8.hash(h),
            LineKind::Rule => 9u8.hash(h),
            LineKind::TableFirst(t) => (10u8, t).hash(h),
            LineKind::TableRow(t) => (11u8, t).hash(h),
            LineKind::Html => 12u8.hash(h),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{blank_room, shared, unbroken, Rhythm};
    use crate::editor::Look;

    #[test]
    fn columns_share_the_room_as_a_browser_shares_it() {
        // All fits: each as wide as it asks.
        assert_eq!(shared(&[100., 200.], &[50., 50.], 400.), vec![100., 200.]);
        // No room for all: each keeps its word, the rest shared by what it asks.
        assert_eq!(shared(&[100., 300.], &[100., 100.], 300.), vec![100., 200.]);
        // Not even for the words: down together, and never past the room.
        let w = shared(&[100., 300.], &[200., 200.], 300.);
        assert!(w.iter().sum::<f32>() <= 300.);
    }

    #[test]
    fn one_blank_line_of_a_run_is_the_room() {
        // Lines 1 to 3 are one run, 5 a run of one.
        let analysis = crate::markdown::analyze("a\n\n\n\nb\n\nc");
        let room = |caret: Option<usize>| -> Vec<usize> { (0..analysis.lines.len()).filter(|&l| analysis.lines[l].kind == crate::markdown::LineKind::Blank && blank_room(&analysis, l, caret)).collect() };
        assert_eq!(room(None), vec![3, 5]);
        assert_eq!(room(Some(2)), vec![3, 5]);
        // The caret on the run's last: the room is its first.
        assert_eq!(room(Some(3)), vec![1, 5]);
        // The caret on a blank line alone: it is a whole line.
        assert_eq!(room(Some(5)), vec![3]);
    }

    #[test]
    fn a_word_is_what_cannot_break() {
        let words = |text: &'static str| unbroken(text).into_iter().map(|r| &text[r]).collect::<Vec<_>>();
        assert_eq!(words("Pharmacy Medicines"), vec!["Pharmacy", "Medicines"]);
        assert_eq!(words("酮康唑"), vec!["酮", "康", "唑"]);
        assert_eq!(words("OTC 口腔"), vec!["OTC", "口", "腔"]);
        assert!(words("   ").is_empty());
        // Code's room is part of its word: the two break together or not at all.
        assert_eq!(words("see \u{202F}\u{202F}a.pdf\u{202F}\u{202F} now"), vec!["see", "\u{202F}\u{202F}a.pdf\u{202F}\u{202F}", "now"]);
    }

    #[test]
    fn the_caret_is_the_words_height_and_never_past_its_line() {
        assert_eq!(Rhythm::caret(16., 26.), 19.);
        assert_eq!(Rhythm::caret(26., 32.), 31.);
        assert_eq!(Rhythm::caret(40., 32.), 32.);
    }

    #[test]
    fn a_rhythm_is_in_whole_pixels() {
        for text_px in [14., 16., 17., 18., 23.] {
            let r = Rhythm::of(&Look { text_px, mono_px: text_px - 2., ..Look::default() });
            for v in [r.line, r.code_line, r.cell_line, r.cell_y] {
                assert_eq!(v, v.round());
            }
            for level in 1..=6 {
                let (_, line, above) = r.heading(&Look { text_px, ..Look::default() }, level);
                assert_eq!((line, above), (line.round(), above.round()));
            }
        }
    }
}
