//! The tabs in the strip: one per open note, as emaki has one per open
//! session. A folder's tabs stand together on one pill, the segmented
//! control's track, with the folder's mark at its left end and the note
//! showing on a raised plate. Every width here is ours, so the plate is
//! placed by sum and never measured, and a change in how many tabs there
//! are is a move, not a jump: a new tab grows in from nothing while the
//! others give way, and a closed one's room is taken up the same way.
//!
//! A tab is as wide as its name needs, no wider; when the row has no
//! room for all of them, the widest give way first. Whatever changes the
//! row's room, each width and the row's place head for their new values
//! from where they stand, so the tabs glide however far or often it
//! changes. A tab is dragged to
//! another place on its pill and a pill along the row, by its handle,
//! and ⌘ held shows the number that goes to each tab.
//!
//! The tabs themselves (which notes are open, which shows) are the
//! window's: the main window's (`Shell::tabs`) and the menu bar note's
//! (`MenuNote::tabs`), each a `TabHost`; this is their drawing and their
//! motion, the same in both.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use cursors::{Cursor, Pointer as _};
use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_component::tooltip::ManagedTooltipExt as _;
use gpui_component::{h_flex, ActiveTheme as _, Icon, IconName, Sizable as _};

use crate::i18n::t;
use crate::widgets::{chosen, hover_layer, lit, mix, swallow_click, tip, weighted, Glide, Lights as _};

/// A window with a row of tabs: what the row asks of it. Its tabs are
/// kept in the row's order (`Tabs::order`), each folder's together.
pub trait TabHost: Sized + 'static {
    fn tabs_row(&mut self) -> &mut Tabs;
    /// A press on the row is the row's, not the start of a drag of the
    /// window by its top.
    fn tab_press(&mut self) {}
    /// A drag gave the tabs this order.
    fn tabs_reorder(&mut self, order: &[PathBuf], window: &mut Window, cx: &mut Context<Self>);
    fn tab_show(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>);
    fn tab_close(&mut self, path: &Path, window: &mut Window, cx: &mut Context<Self>);
    /// A right click on a tab, and on a pill's folder mark.
    fn tab_menu(&mut self, _path: PathBuf, _at: Point<Pixels>, _cx: &mut Context<Self>) {}
    fn pill_menu(&mut self, _folder: PathBuf, _at: Point<Pixels>, _cx: &mut Context<Self>) {}
    /// A second click on a tab: its name written on it, as Emaki's.
    fn tab_rename(&mut self, _path: PathBuf, _window: &mut Window, _cx: &mut Context<Self>) {}
}

/// A tab's width is its name's and no more: the title in the tab's type
/// plus `TAB_ROOM`, the edges and the close button, never under
/// `TAB_LEAST`, a comfortable tab for a short name, nor over `TAB_MAX`.
/// Once the row has no room for every tab at its own width, the widest
/// give way first, down to `TAB_MIN` each; past that the row scrolls.
pub const TAB_MAX: f32 = 200.;
pub const TAB_MIN: f32 = 88.;
pub const TAB_LEAST: f32 = 140.;
/// The tab's edges, the gap, the close button, the outline's two sides
/// and a little over, since a name wider than its room by a hair is cut
/// to an ellipsis.
const TAB_ROOM: f32 = 10. + 6. + 18. + 5. + 2. + 2.;
const TAB_TEXT: f32 = 12.5;

/// The size of a tab's name, for a field written over it.
pub fn tab_text() -> f32 {
    sz(TAB_TEXT)
}
pub const TAB_GAP: f32 = 2.;
pub const TAB_ANIM: Duration = Duration::from_millis(220);
/// The room kept clear between the tabs and whatever stands at either
/// end of the strip.
pub const STRIP_GAP: f32 = 14.;
/// A pill holds one folder's tabs: a tab's height on it, the track's
/// padding around them, the folder's mark at its left end, and the gap
/// between two pills.
pub const TAB_H: f32 = 24.;
pub const PILL_PAD: f32 = 3.;
/// A pill's corners.
pub const PILL_RADIUS: f32 = 9.;
const PILL_HANDLE: f32 = 20.;
const PILL_GAP: f32 = 6.;
/// Where a pill's first tab starts.
const PILL_LEAD: f32 = PILL_PAD + PILL_HANDLE + TAB_GAP;
/// How high a track is: a tab's height with the track's padding.
pub const TRACK_H: f32 = TAB_H + 2. * PILL_PAD;
/// A measure of the row as it is drawn: itself, and larger in a compact
/// window, where the tabs are a hand's size (`widgets::hand_exact`, not
/// rounded, so a sum of these is the sum drawn and the plate stands
/// exactly under its tab).
fn sz(x: f32) -> f32 {
    crate::widgets::hand_exact(x)
}

/// How long ⌘ (Ctrl elsewhere) is held, alone, before every tab shows
/// the number that goes to it.
const HINT_HOLD: Duration = Duration::from_millis(500);

/// What a pill is wide besides its tabs.
fn pill_chrome(tabs: usize) -> f32 {
    sz(PILL_LEAD) + sz(PILL_PAD) + sz(TAB_GAP) * (tabs.max(1) as f32 - 1.)
}

/// A length of the row on its way from one value to another: a tab's
/// width, how far in the pills start, how far the row is scrolled. Asked
/// again at every frame of a window being dragged wider, it follows with no
/// jump and catches up when the drag stops.
fn at_rest(value: f32) -> Glide {
    Glide::rest(value, TAB_ANIM)
}

/// A tab or a pill on its way to the place a drag gave it: how far from
/// that place it is drawn.
fn shifting(from: f32) -> Glide {
    Glide::going(from, 0., TAB_ANIM)
}

/// The plate on a pill: the tab it is under, where it was seen (its left
/// and its width) when it set off for that one, how far it has come, and
/// how much of it there is. From one tab of the pill to another it slides;
/// between two pills it goes from the one as it comes to the other, for a
/// plate does not leave its track.
struct Plate {
    on: PathBuf,
    from: Option<(f32, f32)>,
    run: Glide,
    there: Glide,
}

impl Plate {
    /// Where it is now, on its way to a tab that stands `to`.
    fn seen(&self, to: Option<(f32, f32)>) -> Option<(f32, f32)> {
        let Some((x, w)) = to else { return self.from };
        let t = self.run.now();
        let (x0, w0) = self.from.unwrap_or((x, w));
        Some((x0 + (x - x0) * t, w0 + (w - w0) * t))
    }

    fn moving(&self) -> bool {
        !self.run.done() || !self.there.done()
    }
}

/// A tab being dragged along its pill, by its path.
#[derive(Clone)]
struct DragTab(PathBuf);

/// A pill being dragged along the row, by its folder.
#[derive(Clone)]
struct DragPill(PathBuf);

/// What follows the pointer while a tab or a pill is dragged: its name
/// on a plate.
struct Ghost(SharedString);

impl Render for Ghost {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        div().h(px(30.)).max_w(px(sz(TAB_MAX))).px(px(10.)).flex().items_center().rounded(px(8.)).bg(theme.muted).border_1().border_color(theme.border).text_size(px(sz(TAB_TEXT))).text_color(theme.foreground).truncate().opacity(0.9).child(self.0.clone())
    }
}

/// What the row is told of each tab.
pub struct Item {
    pub path: PathBuf,
    pub title: String,
    /// Another program took the file off the disk.
    pub gone: bool,
}

#[derive(Default)]
pub struct Tabs {
    widths: HashMap<PathBuf, Glide>,
    /// The tabs growing in from nothing, which fade in as they do.
    fresh: HashSet<PathBuf>,
    /// Each title's width in the tab's type, measured once.
    fit: HashMap<String, f32>,
    /// The tab showing, and each pill's plate, by its folder.
    showing: Option<PathBuf>,
    plates: HashMap<PathBuf, Plate>,
    /// How far each folder's pill is let out.
    born: HashMap<PathBuf, Glide>,
    /// The row's width, given at each draw.
    row_w: f32,
    row_seen: f32,
    /// How far in from the row's left the pills start: half of what they
    /// leave over, so they stand in the middle, none once they fill it.
    lead: Option<Glide>,
    /// The pills from the row's left whatever room they leave, and no
    /// plus after them, as the menu bar note's small row has them: a note
    /// is made there from its tree or its landing page.
    start: bool,
    /// The least a tab is wide in place of `TAB_LEAST`: the menu bar note's, set
    /// so its first pill ends on the tree's column.
    least: Option<f32>,
    /// The row is the menu bar note's, a little smaller (`widgets::small`).
    small: bool,
    /// The row's scroll on its way to the showing tab.
    glide: Option<Glide>,
    /// How many tabs the widths were last set for.
    n: usize,
    /// The showing tab is brought into the row at the next sync.
    reveal: bool,
    pub scroll: ScrollHandle,
    groups: Vec<(PathBuf, Vec<PathBuf>)>,
    /// The tab or the pill under the pointer in a drag, drawn faint.
    drag_tab: Option<PathBuf>,
    drag_pill: Option<PathBuf>,
    /// A tab or a pill a drag moved, on its way to its new place.
    shift: HashMap<PathBuf, Glide>,
    pill_shift: HashMap<PathBuf, Glide>,
    /// The pill being moved, painted over the ones it passes.
    pill_top: Option<PathBuf>,
    /// The numbers ⌘ and a digit go to the tabs with are up.
    pub hints: bool,
    /// The press of ⌘ alone being waited out, and how many there were.
    hint_press: Option<u32>,
    hint_presses: u32,
}

impl Tabs {
    /// A row whose pills stand from its left, not in its middle, with no
    /// plus, and a pill of one tab with a short name `pill` wide, in the
    /// menu bar note's measures.
    pub fn from_start(pill: f32) -> Self {
        let _small = crate::widgets::small();
        Self { start: true, small: true, least: Some(pill - pill_chrome(1)), ..Self::default() }
    }

    /// The pills: one folder's tabs together, the assets' all in one, the
    /// pills in the order
    /// their first tabs had and each pill's tabs in theirs.
    pub fn group(tabs: &[PathBuf]) -> Vec<(PathBuf, Vec<PathBuf>)> {
        let mut groups: Vec<(PathBuf, Vec<PathBuf>)> = Vec::new();
        for path in tabs {
            let folder = onyx_core::vault::tab_folder(path);
            match groups.iter_mut().find(|(f, _)| *f == folder) {
                Some((_, keys)) => keys.push(path.clone()),
                None => groups.push((folder, vec![path.clone()])),
            }
        }
        groups
    }

    /// The order the row has: each pill's tabs, pill by pill.
    pub fn order(groups: &[(PathBuf, Vec<PathBuf>)]) -> Vec<PathBuf> {
        groups.iter().flat_map(|(_, keys)| keys.iter().cloned()).collect()
    }

    /// The width a title asks for: measured in the tab's type at its
    /// heavier weight, the showing tab's, so the name fits in either.
    fn fit(&mut self, title: &str, window: &Window, cx: &App) -> f32 {
        if let Some(w) = self.fit.get(title) {
            return *w;
        }
        let font = Font { family: cx.theme().font_family.clone(), weight: FontWeight::MEDIUM, ..Default::default() };
        let run = TextRun { len: title.len(), font, color: gpui::black(), background_color: None, underline: None, strikethrough: None };
        let text = f32::from(window.text_system().shape_line(SharedString::from(title.to_string()), px(sz(TAB_TEXT)), &[run], None).width());
        let w = (text + sz(TAB_ROOM)).ceil().clamp(self.least.unwrap_or(sz(TAB_LEAST)), sz(TAB_MAX));
        self.fit.insert(title.to_string(), w);
        w
    }

    /// Each tab's width given the room: its own while they all fit, else
    /// the widest cut to one cap, the cap set so the row is filled, and
    /// no tab under `TAB_MIN`. The narrow keep their width throughout.
    fn share(wanted: &[f32], room: f32) -> Vec<f32> {
        if wanted.iter().sum::<f32>() <= room {
            return wanted.to_vec();
        }
        let mut sorted = wanted.to_vec();
        sorted.sort_by(|a, b| a.total_cmp(b));
        let (mut left, mut count) = (room, sorted.len());
        let mut cap = sz(TAB_MIN);
        for w in sorted {
            if w * count as f32 <= left {
                left -= w;
                count -= 1;
            } else {
                cap = (left / count as f32).max(sz(TAB_MIN));
                break;
            }
        }
        wanted.iter().map(|w| w.min(cap)).collect()
    }

    /// Give every tab its width and the plate its tab, at every draw.
    /// `row_w` is figured by the caller as the frame is built and never
    /// measured off the last one: a measure taken while a frame is drawn
    /// can ask for no other frame (`docs/window.md`).
    pub fn sync(&mut self, row_w: f32, items: &[Item], shown: Option<&Path>, window: &Window, cx: &App) {
        self.row_w = row_w;
        if !cx.has_active_drag() {
            self.drag_tab = None;
            self.drag_pill = None;
        }
        self.shift.retain(|_, s| !s.done());
        self.pill_shift.retain(|_, s| !s.done());
        // The widths of titles no tab has now (a tab closed, a note
        // renamed) go once they outnumber the tabs.
        if self.fit.len() > items.len() * 2 + 16 {
            self.fit.retain(|title, _| items.iter().any(|i| i.title == *title));
        }
        if self.pill_shift.is_empty() {
            self.pill_top = None;
        }
        // The key let go while the window was not looking (⌘Tab to
        // another app sends no release here) takes the numbers with it.
        if self.hint_press.is_some() && !(window.is_window_active() && window.modifiers().secondary(cx)) {
            self.hint_press = None;
            self.hints = false;
        }
        let tabs: Vec<PathBuf> = items.iter().map(|i| i.path.clone()).collect();
        // Where each plate is seen, before the row it stands in changes.
        let stood: HashMap<PathBuf, (f32, f32)> = self.plates.iter().filter_map(|(folder, p)| Some((folder.clone(), p.seen(self.place(folder, &p.on))?))).collect();
        self.groups = Self::group(&tabs);
        let keys = Self::order(&self.groups);
        let first = self.widths.is_empty();
        self.widths.retain(|k, _| keys.contains(k));
        let widths = &self.widths;
        self.fresh.retain(|k| widths.get(k).is_some_and(|w| !w.done()));
        let groups = &self.groups;
        self.born.retain(|f, _| groups.iter().any(|(g, _)| g == f));
        let showing = shown.filter(|s| keys.iter().any(|k| k == *s)).map(Path::to_path_buf);
        if self.showing != showing {
            self.reveal = true;
            self.showing = showing;
        }
        let pill = self.showing.as_ref().and_then(|on| self.groups.iter().find(|(_, keys)| keys.contains(on))).map(|(folder, _)| folder.clone());
        for (_, plate) in self.plates.iter_mut().filter(|(folder, _)| Some(*folder) != pill.as_ref()) {
            plate.there.head(0.);
        }
        if let Some((folder, on)) = pill.zip(self.showing.clone()) {
            let plate = self.plates.entry(folder.clone()).or_insert_with(|| Plate { on: on.clone(), from: None, run: Glide::rest(1., TAB_ANIM).soft(), there: if first { Glide::rest(1., TAB_ANIM).soft() } else { Glide::rest(0., TAB_ANIM).soft() } });
            if plate.on != on {
                *plate = Plate { on, from: stood.get(&folder).copied(), run: Glide::going(0., 1., TAB_ANIM).soft(), there: plate.there };
            }
            plate.there.head(1.);
        }
        self.plates.retain(|folder, p| groups.iter().any(|(g, _)| g == folder) && (p.there.to() > 0. || !p.there.done()));
        if keys.is_empty() {
            self.n = 0;
            self.lead = None;
            self.glide = None;
            return;
        }
        for (folder, _) in &self.groups {
            if !self.born.contains_key(folder) {
                // One there from the start is out already.
                self.born.insert(folder.clone(), if first { at_rest(1.) } else { Glide::going(0., 1., TAB_ANIM) });
            }
        }
        let row = row_w.max(0.);
        let n = keys.len();
        let chrome: f32 = self.groups.iter().map(|(_, keys)| pill_chrome(keys.len())).sum::<f32>() + sz(PILL_GAP) * (self.groups.len() as f32 - 1.).max(0.);
        let wanted: Vec<f32> = keys.iter().map(|k| items.iter().find(|i| i.path == *k).map(|i| self.fit(&i.title, window, cx)).unwrap_or(sz(TAB_MIN))).collect();
        let targets = if row <= 0. { wanted.clone() } else { Self::share(&wanted, row - chrome) };
        let lead = if self.start { 0. } else { ((row - chrome - targets.iter().sum::<f32>()) / 2.).max(0.) };
        match &mut self.lead {
            Some(l) => l.head(lead),
            None => self.lead = Some(at_rest(lead)),
        }
        // The tab shown is brought into the row when the tabs are wider
        // than it and the tab stands outside: by sum, as every place here is.
        let reveal = (self.reveal || (row - self.row_seen).abs() > 0.5) && row > 0.;
        if reveal {
            self.reveal = false;
            self.row_seen = row;
        }
        if reveal && chrome + targets.iter().sum::<f32>() > row {
            let mut x = 0.;
            let mut span = None;
            let mut at = 0;
            for (_, keys) in &self.groups {
                let mut tab_x = x + sz(PILL_LEAD);
                for (i, k) in keys.iter().enumerate() {
                    if Some(k) == self.showing.as_ref() {
                        // The tab with its pill's mark where both fit, else
                        // the tab alone: a pill wider than the row, brought
                        // in from its mark, left a tab at its end outside.
                        let right = tab_x + targets[at + i] + sz(PILL_PAD);
                        let left = if right - x <= row { x } else { tab_x - sz(PILL_PAD) };
                        span = Some((left, right));
                    }
                    tab_x += targets[at + i] + sz(TAB_GAP);
                }
                x += pill_chrome(keys.len()) + targets[at..at + keys.len()].iter().sum::<f32>() + sz(PILL_GAP);
                at += keys.len();
            }
            if let Some((left, right)) = span {
                let at = self.scroll.offset();
                let seen = -f32::from(at.x);
                // A little past the tab, so the edge's fade is not over it.
                let (left, right) = ((left - REVEAL_ROOM).max(0.), right + REVEAL_ROOM);
                // Never past the row's end, which room past a last tab would
                // have left empty.
                let end = (x - sz(PILL_GAP) - row).max(0.);
                let to = (if left < seen { left } else if right > seen + row { right - row } else { seen }).clamp(0., end);
                if (to - seen).abs() > 0.5 {
                    self.glide.get_or_insert(at_rest(seen)).head(to);
                }
            }
        }
        if let Some(g) = self.glide {
            self.scroll.set_offset(point(px(-g.now()), self.scroll.offset().y));
            if g.done() {
                self.glide = None;
            }
        }
        let moved = n != self.n && !first;
        self.n = n;
        for (key, target) in keys.iter().zip(targets) {
            match self.widths.get_mut(key) {
                None => {
                    if moved {
                        self.fresh.insert(key.clone());
                    }
                    self.widths.insert(key.clone(), Glide::going(if moved { 0. } else { target }, target, TAB_ANIM));
                }
                Some(w) => w.head(target),
            }
        }
    }

    /// Whether anything in the row is on its way somewhere.
    pub fn moving(&self) -> bool {
        self.widths.values().chain(&self.lead).chain(&self.glide).chain(self.born.values()).chain(self.shift.values()).chain(self.pill_shift.values()).any(|w| !w.done()) || self.plates.values().any(Plate::moving)
    }

    /// Where a tab stands on its pill now, by sum: its left and its width.
    /// A tab a drag has just moved is drawn off its place by what is left
    /// of the way, and the plate under it goes with it.
    fn place(&self, folder: &Path, key: &Path) -> Option<(f32, f32)> {
        let keys = &self.groups.iter().find(|(f, _)| f == folder)?.1;
        let at = keys.iter().position(|k| k == key)?;
        let width = |k: &PathBuf| self.widths.get(k).map_or(sz(TAB_MIN), Glide::now);
        let left = sz(PILL_LEAD) + keys[..at].iter().map(|k| width(k) + sz(TAB_GAP)).sum::<f32>();
        Some((left + self.shift.get(key).map_or(0., Glide::now), width(&keys[at])))
    }

    /// A tab's settled width.
    fn width_of(&self, key: &Path) -> f32 {
        self.widths.get(key).map(|w| w.to()).unwrap_or(sz(TAB_MIN))
    }

    /// Where each pill stands in the row once every width has settled:
    /// its left edge and its width, in the window's coordinates.
    fn pill_spans(&self, row: Bounds<Pixels>) -> Vec<(f32, f32)> {
        let widths: Vec<f32> = self.groups.iter().map(|(_, keys)| pill_chrome(keys.len()) + keys.iter().map(|k| self.width_of(k)).sum::<f32>()).collect();
        // From the row's left, as far in as they settle, moved by how far
        // the row is scrolled.
        let mut x = f32::from(row.left()) + self.lead.map_or(0., |l| l.to()) + f32::from(self.scroll.offset().x);
        widths
            .into_iter()
            .map(|w| {
                let at = x;
                x += w + sz(PILL_GAP);
                (at, w)
            })
            .collect()
    }

    /// Where each tab of a pill starts, from the pill's left edge.
    fn tab_lefts(&self, keys: &[PathBuf]) -> Vec<f32> {
        let mut x = sz(PILL_LEAD);
        keys.iter()
            .map(|k| {
                let at = x;
                x += self.width_of(k) + sz(TAB_GAP);
                at
            })
            .collect()
    }

    /// A tab dragged along its pill stands after every other tab of the
    /// pill whose middle the pointer has passed, and goes no further than
    /// the pill's ends; the one tab of a pill takes the pill with it.
    /// Going by the middle keeps two tabs of different widths from
    /// changing places back and forth under a pointer that is still.
    /// Returns the row's new order when the drag changed it.
    fn drag_tab_to(&mut self, key: &Path, x: Pixels, row: Bounds<Pixels>) -> Option<Vec<PathBuf>> {
        let _small = self.small.then(crate::widgets::small);
        let g = self.groups.iter().position(|(_, keys)| keys.iter().any(|k| k == key))?;
        let (folder, keys) = self.groups[g].clone();
        if keys.len() == 1 {
            return self.drag_pill_to(&folder, x, row);
        }
        let (left, _) = *self.pill_spans(row).get(g)?;
        let from = keys.iter().position(|k| k == key)?;
        let lefts = self.tab_lefts(&keys);
        let x = f32::from(x) - left;
        let to = keys.iter().enumerate().filter(|(i, k)| *i != from && lefts[*i] + self.width_of(k) / 2. < x).count();
        let changed = self.drag_tab.as_deref() != Some(key);
        self.drag_tab = Some(key.to_path_buf());
        if to == from {
            return changed.then(|| Self::order(&self.groups));
        }
        let mut moved = keys.clone();
        let tab = moved.remove(from);
        moved.insert(to, tab);
        // Each tab that changed places slides to its new one from where
        // it is now, which is not its old place if it was still on its
        // way there.
        let after = self.tab_lefts(&moved);
        for (i, k) in keys.iter().enumerate() {
            let new = moved.iter().position(|t| t == k).unwrap_or(i);
            if (lefts[i] - after[new]).abs() > 0.5 {
                let rest = self.shift.get(k).map(|s| s.now()).unwrap_or(0.);
                self.shift.insert(k.clone(), shifting(lefts[i] - after[new] + rest));
            }
        }
        self.groups[g].1 = moved;
        Some(Self::order(&self.groups))
    }

    /// A pill dragged along the row stands after every pill whose middle
    /// the pointer has passed. Returns the row's new order when the drag
    /// changed it.
    fn drag_pill_to(&mut self, folder: &Path, x: Pixels, row: Bounds<Pixels>) -> Option<Vec<PathBuf>> {
        let _small = self.small.then(crate::widgets::small);
        let from = self.groups.iter().position(|(f, _)| f == folder)?;
        let spans = self.pill_spans(row);
        let to = spans.iter().enumerate().filter(|(i, (left, w))| *i != from && left + w / 2. < f32::from(x)).count();
        let changed = self.drag_pill.as_deref() != Some(folder);
        self.drag_pill = Some(folder.to_path_buf());
        if to == from {
            return changed.then(|| Self::order(&self.groups));
        }
        self.pill_top = Some(folder.to_path_buf());
        let before: HashMap<PathBuf, f32> = self.groups.iter().zip(spans.iter()).map(|((f, _), (left, _))| (f.clone(), *left)).collect();
        let pill = self.groups.remove(from);
        self.groups.insert(to, pill);
        // Every pill that moved slides to where it now stands.
        for ((f, _), (left, _)) in self.groups.iter().zip(self.pill_spans(row)) {
            let was = before.get(f).copied().unwrap_or(left);
            if (was - left).abs() > 0.5 {
                let rest = self.pill_shift.get(f).map(|s| s.now()).unwrap_or(0.);
                self.pill_shift.insert(f.clone(), shifting(was - left + rest));
            }
        }
        Some(Self::order(&self.groups))
    }

    /// ⌘ (Ctrl elsewhere) held by itself for `HINT_HOLD` shows each tab's
    /// number, the one ⌘ and a digit goes to, and they go when the key is
    /// let go or another modifier joins it. A quick ⌘C never sees them.
    /// The wait is a timer from the press, answered only if that press is
    /// still the one held.
    pub fn modifiers_changed<H: TabHost>(&mut self, m: &Modifiers, cx: &mut Context<H>) {
        let alone = m.secondary(cx) && m.number_of_modifiers() == 1;
        if alone == self.hint_press.is_some() {
            return;
        }
        if !alone {
            self.hint_press = None;
            if std::mem::take(&mut self.hints) {
                cx.notify();
            }
            return;
        }
        self.hint_presses += 1;
        let press = self.hint_presses;
        self.hint_press = Some(press);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(HINT_HOLD).await;
            let _ = this.update(cx, |this, cx| {
                let row = this.tabs_row();
                if row.hint_press == Some(press) && !row.groups.is_empty() {
                    row.hints = true;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// The row: the pills at their widths, `lead` in from its left, in
    /// the middle while they fit and from the left with the row scrolling
    /// once they do not. `naming` is a tab whose name is being written,
    /// and the field that stands in its title's place.
    pub fn render<H: TabHost>(&self, items: &[Item], shown: Option<&Path>, root: Option<&Path>, naming: Option<(PathBuf, AnyElement)>, cx: &mut Context<H>) -> AnyElement {
        let mut naming = naming;
        let theme = cx.theme().clone();
        let dark = theme.mode.is_dark();
        let track_bg = if dark { theme.tab_bar_segmented } else { theme.muted };
        let plate_bg = if dark { theme.secondary_active } else { theme.popover };
        let settled = at_rest(sz(TAB_MIN));
        let hints = self.hints;
        // The tabs scroll as they need.
        let mut row = h_flex()
            .id("tabs")
            .flex_shrink(1.)
            .min_w_0()
            .h_full()
            .pl(px(self.lead.map_or(0., |l| l.now())))
            .items_center()
            .gap(px(sz(PILL_GAP)))
            .overflow_x_scroll()
            .track_scroll(&self.scroll)
            .on_drag_move::<DragTab>(cx.listener(|this, e: &DragMoveEvent<DragTab>, window, cx| {
                let key = e.drag(cx).0.clone();
                if let Some(order) = this.tabs_row().drag_tab_to(&key, e.event.position.x, e.bounds) {
                    this.tabs_reorder(&order, window, cx);
                }
            }))
            .on_drag_move::<DragPill>(cx.listener(|this, e: &DragMoveEvent<DragPill>, window, cx| {
                let folder = e.drag(cx).0.clone();
                if let Some(order) = this.tabs_row().drag_pill_to(&folder, e.event.position.x, e.bounds) {
                    this.tabs_reorder(&order, window, cx);
                }
            }));
        let mut ix: usize = 0;
        for (folder, keys) in &self.groups {
            let widths: Vec<Glide> = keys.iter().map(|k| self.widths.get(k).copied().unwrap_or(settled)).collect();
            let shifts: Vec<Option<Glide>> = keys.iter().map(|k| self.shift.get(k).copied()).collect();
            let plate = self.plates.get(folder).and_then(|p| {
                let (x, w) = p.seen(self.place(folder, &p.on))?;
                Some(div().absolute().top(px(sz(PILL_PAD))).left(px(x)).w(px(w)).h(px(sz(TAB_H))).rounded(px(7.)).bg(plate_bg).shadow_sm().opacity(p.there.now()))
            });
            // The folder's mark says whose the pill is and moves the pill;
            // its hover names the folder from the vault's root, or the
            // vault itself.
            let name: SharedString = match root {
                Some(root) if folder == root => root.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default().into(),
                Some(root) if *folder == onyx_core::vault::assets(root) => crate::i18n::t("Assets").into(),
                Some(root) => folder.strip_prefix(root).unwrap_or(folder).to_string_lossy().to_string().into(),
                None => folder.to_string_lossy().to_string().into(),
            };
            let ghost = name.clone();
            let light = format!("pill-{}", folder.display());
            let handle = div()
                .id(ElementId::Name(light.clone().into()))
                .w(px(sz(PILL_HANDLE)))
                .h(px(sz(TAB_H)))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .pointer(Cursor::Grab)
                .text_color(mix(theme.muted_foreground, theme.foreground, lit(&light)))
                .child(hover_layer(light))
                .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, _| this.tab_press()))
                .on_mouse_down(MouseButton::Right, cx.listener({
                    let folder = folder.clone();
                    move |this, ev: &MouseDownEvent, window, cx| {
                        swallow_click(window, cx);
                        this.pill_menu(folder.clone(), ev.position, cx);
                    }
                }))
                .on_drag(DragPill(folder.clone()), move |_, _, _, cx| cx.new(|_| Ghost(ghost.clone())))
                .managed_tooltip(move |window, cx| tip(name.clone(), window, cx))
                .child(crate::folder_look::mark(folder, cx));
            // How far a new pill's track is let out, eased, on the row's
            // clock; nothing once it is.
            let born = self.born.get(folder).filter(|b| !b.done()).map(Glide::now);
            let mut pill = h_flex()
                .relative()
                .flex_shrink_0()
                .p(px(sz(PILL_PAD)))
                .gap(px(sz(TAB_GAP)))
                .rounded(px(sz(PILL_RADIUS)))
                .bg(track_bg)
                .when(self.drag_pill.as_deref() == Some(folder.as_path()), |d| d.opacity(0.45))
                .when_some(self.pill_shift.get(folder), |d, s| d.left(px(s.now())))
                .children(plate)
                .child(handle);
            for ((key, width), shift) in keys.iter().zip(widths.iter().copied()).zip(shifts.iter().copied()) {
                let item = items.iter().find(|i| i.path == *key);
                let title: SharedString = item.map(|i| i.title.clone()).unwrap_or_default().into();
                let gone = item.is_some_and(|i| i.gone);
                let active = shown == Some(key.as_path());
                let dragged = self.drag_tab.as_deref() == Some(key.as_path());
                let (open_key, close_key) = (key.clone(), key.clone());
                let light = format!("tab-{}", key.display());
                // The wash under the pointer goes as the plate comes.
                let there = chosen(&light, active);
                let wash = plate_bg.opacity(0.5 * lit(&light) * (1. - there));
                let ghost = title.clone();
                let coming = self.fresh.contains(key).then(|| (width.now() / width.to().max(1.)).min(1.));
                let tab = h_flex()
                    .id(ElementId::Name(light.clone().into()))
                    .size_full()
                    .pl(px(sz(10.)))
                    .pr(px(sz(5.)))
                    .gap(px(sz(6.)))
                    .items_center()
                    .rounded(px(sz(7.)))
                    // Always there, so nothing moves when it shows: the
                    // outline every tab wears while the numbers are up.
                    .border_1()
                    .border_color(if hints { theme.border } else { gpui::transparent_black() })
                    .cursor_pointer()
                    .overflow_hidden()
                    .bg(wash)
                    .child(hover_layer(light))
                    .when(dragged, |d| d.opacity(0.45))
                    .when(gone, |d| d.managed_tooltip(|window, cx| tip(t("No longer on disk"), window, cx)))
                    .on_mouse_down(MouseButton::Left, cx.listener(|this, _, _, _| this.tab_press()))
                    .on_mouse_down(MouseButton::Right, cx.listener({
                        let key = key.clone();
                        move |this, ev: &MouseDownEvent, window, cx| {
                            swallow_click(window, cx);
                            this.tab_menu(key.clone(), ev.position, cx);
                        }
                    }))
                    .on_drag(DragTab(key.clone()), move |_, _, _, cx| cx.new(|_| Ghost(ghost.clone())))
                    .on_click(cx.listener(move |this, ev: &ClickEvent, window, cx| {
                        swallow_click(window, cx);
                        if ev.click_count() >= 2 {
                            this.tab_rename(open_key.clone(), window, cx);
                        } else {
                            this.tab_show(&open_key, window, cx)
                        }
                    }))
                    .child(match naming.take_if(|(p, _)| p == key) {
                        // In the weight and the ink the name is in there.
                        Some((_, field)) => {
                            let place = div().flex_1().min_w_0().text_size(px(sz(TAB_TEXT))).font_weight(if there < 0.5 { FontWeight::NORMAL } else { FontWeight::MEDIUM }).text_color(mix(theme.muted_foreground, theme.foreground, there));
                            crate::widgets::named(place, title, Some(field)).into_any_element()
                        }
                        None => weighted(title, there, theme.foreground, theme.muted_foreground).flex_1().text_size(px(sz(TAB_TEXT))).when(gone, |d| d.line_through()).into_any_element(),
                    })
                    // The close button. A note is written on its own
                    // (`Shell::note_changed`), so no dot says it is not.
                    .child(
                        div()
                            .id(ElementId::Name(format!("tab-close-{}", key.display()).into()))
                            .size(px(sz(18.)))
                            .flex_shrink_0()
                            .flex()
                            .items_center()
                            .justify_center()
                            .cursor_pointer()
                            // The tab lights already, or stands on its plate.
                            .inks(format!("tab-close-{}", key.display()), theme.muted_foreground, theme.foreground)
                            .managed_tooltip(|window, cx| tip(t("Close Tab (⌘W)"), window, cx))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                swallow_click(window, cx);
                                this.tab_close(&close_key, window, cx);
                            }))
                            .child(Icon::new(IconName::Close).xsmall()),
                    );
                // The number ⌘ goes to this tab with (`go_tab`): the first
                // nine, in the row's order. The tab clips what it holds,
                // so the plate is beside it in a box of the tab's size.
                let plate = (ix < 9).then_some(ix + 1).filter(|_| hints).map(|n| hint_plate(n, &theme));
                ix += 1;
                // The width is read off the clocks the plate reads, so the
                // two never part by a frame (the window asks for the frames, `moving`).
                let slot = div().relative().h(px(sz(TAB_H))).flex_shrink_0().w(px(width.now())).left(px(shift.map_or(0., |s| s.now()))).when_some(coming, |d, t| d.opacity(t)).child(tab).children(plate);
                pill = pill.child(slot);
            }
            // A new pill's track is let out with its tab, in a wrapper
            // that clips it, drawn off the row's clock (`moving` asks for
            // the frames). The wrapper has no id: one that went as the
            // motion ended took its id out of everything in the pill, and
            // the plate's fade, its state lost, played again in a blink
            // (`docs/design.md`, A motion keeps no id). The pill being moved
            // passes over the ones it changes places with, not under
            // them: painted after the row.
            let pill_w = pill_chrome(keys.len()) + widths.iter().map(|w| w.now()).sum::<f32>();
            let wrap = div().flex_shrink_0().when_some(born, |d, t| d.overflow_hidden().w(px(pill_w * t)).opacity(t)).child(pill);
            row = row.child(if self.pill_top.as_deref() == Some(folder.as_path()) { deferred(wrap).into_any_element() } else { wrap.into_any_element() });
        }
        // The tabs as wide as they are, as far as the room goes; once they
        // fill the row they scroll under the fades at its sides.
        let ground = theme.background;
        let tabs = div().relative().flex().flex_shrink(1.).min_w_0().h_full().child(row).child(side_fade(&self.scroll, ground, true)).child(side_fade(&self.scroll, ground, false));
        h_flex()
            .flex_1()
            .min_w_0()
            .h_full()
            // From the left, the row runs from what stands before it and
            // up to what stands after, its window's own gap between.
            .when(!self.start, |d| d.mx(px(STRIP_GAP)))
            .items_center()
            .child(tabs)
            .into_any_element()
    }
}

/// The room left past a tab brought into view, out from under the fade.
const REVEAL_ROOM: f32 = 12.;

/// How wide a scrolled edge's fade is, and how far from the end of the
/// scroll it is whole.
const FADE_W: f32 = 28.;
const FADE_ROOM: f32 = 40.;

/// An edge of the tabs fading into the bar's ground while tabs stand
/// past it, coming in as they do: a pill cut by the row's edge read as a
/// hard line.
pub(crate) fn side_fade(handle: &ScrollHandle, ground: Hsla, left: bool) -> AnyElement {
    let handle = handle.clone();
    canvas(
        move |_, _, _| {
            let (at, most) = (-f32::from(handle.offset().x), f32::from(handle.max_offset().x));
            let t = ((if left { at } else { most - at }) / FADE_ROOM).clamp(0., 1.);
            t * t * (3. - 2. * t)
        },
        move |bounds, strength, window, _| {
            if strength <= 0. {
                return;
            }
            let (from, to) = if left { (ground.opacity(strength), ground.opacity(0.)) } else { (ground.opacity(0.), ground.opacity(strength)) };
            window.paint_quad(fill(bounds, linear_gradient(90., linear_color_stop(from, 0.), linear_color_stop(to, 1.))));
        },
    )
    .absolute()
    .top_0()
    .bottom_0()
    .w(px(FADE_W))
    .map(|d| if left { d.left_0() } else { d.right_0() })
    .into_any_element()
}

/// The number ⌘ and a digit goes to a tab with (`go_tab`), on a small
/// plate set half over the tab's lower edge while ⌘ is held.
fn hint_plate(n: usize, theme: &gpui_component::Theme) -> Div {
    div().absolute().left_0().right_0().bottom(px(-8.)).flex().justify_center().child(
        div()
            .h(px(16.))
            .min_w(px(18.))
            .px(px(5.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(5.))
            .bg(theme.background)
            .border_1()
            .border_color(theme.border)
            .shadow_sm()
            .text_size(px(10.5))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(theme.foreground)
            .child(n.to_string())
            .with_animation("tab-hint", Animation::new(Duration::from_millis(140)).with_easing(ease_out_quint()), |d, t| d.opacity(t)),
    )
}

#[cfg(test)]
mod tests {
    // Named, not `super::*`: gpui's glob carries a `test` macro of its own.
    use super::{sz, Plate, Tabs, TAB_ANIM, TAB_MIN};
    use crate::widgets::Glide;

    /// The plate goes on from where it is seen, turned back part way too.
    #[test]
    fn the_plate_turns_back_from_where_it_stands() {
        let (one, two) = ((26., 80.), (108., 120.));
        let out = Plate { on: "two".into(), from: Some(one), run: Glide::rest(0.5, TAB_ANIM), there: Glide::rest(1., TAB_ANIM) };
        let seen = out.seen(Some(two)).unwrap();
        assert_eq!(seen, (67., 100.));
        let back = Plate { on: "one".into(), from: Some(seen), run: Glide::rest(0., TAB_ANIM), there: out.there };
        assert_eq!(back.seen(Some(one)), Some(seen));
        // Its tab closed as it goes: it stays where it was.
        assert_eq!(back.seen(None), Some(seen));
    }

    /// The widest tabs give way first, the narrow keep their width, and
    /// none goes under `TAB_MIN`.
    #[test]
    fn tabs_share_the_row_widest_first() {
        assert_eq!(Tabs::share(&[60., 120., 200.], 400.), vec![60., 120., 200.]);
        let cut = Tabs::share(&[60., 120., 200.], 300.);
        assert_eq!(cut[0], 60.);
        assert_eq!(cut[1], 120.);
        assert!((cut[2] - 120.).abs() < 0.01);
        let floor = Tabs::share(&[60., 200., 200.], 100.);
        assert_eq!(floor, vec![60., sz(TAB_MIN), sz(TAB_MIN)]);
    }
}
