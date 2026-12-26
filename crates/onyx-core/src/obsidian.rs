//! An Obsidian container made an Onyx one: every vault in it copied, its
//! attachments gone to the vault's assets, and every link still leading to
//! the file it led to. The folder it comes from is read and never written.
//!
//! Obsidian knows no container: a vault of its is any folder with its
//! settings in it (`.obsidian`), and a container is a folder of such
//! folders, or one vault picked by itself. What is Obsidian's here was read
//! from its 1.15 (`app.js`):
//!
//! - **Where attachments go** is the vault's own setting,
//!   `attachmentFolderPath` in `.obsidian/app.json`: `/` the vault's top
//!   (the default), `./` beside the note, `./name` a folder of that name
//!   beside the note, `name` one folder at the vault's top. That folder is
//!   Obsidian's bookkeeping and has no place in `.onyx/assets`, so its name
//!   is left out of the path a file has there (`Attachments::out_of`). A
//!   file kept anywhere else keeps its path, whatever the setting was when
//!   it came.
//! - **What a link names** is `Index::dest`, the whole of its
//!   `getLinkpathDest`: case never counts, a path may start in the middle
//!   of one, and of several files of a name the one nearest comes first.
//!
//! The two apps find a file by rules of their own, so no link is written
//! again by its looks: each is asked of Obsidian's rules where it was and
//! of Onyx's (`vault::find_file`, `resolve_link`) where it is now, and only
//! one that would lead elsewhere, or that has a path that is no longer so,
//! is written.
//!
//! **A link to a file that led nowhere in Obsidian** is mended (`Missing`):
//! the file is looked for where the link says, anywhere else in the vault,
//! in Obsidian's own trash there, and in the container's other vaults, and
//! where it is found it comes into the assets and the link leads to it.
//! Where it is gone the link is its words alone, or the file's name. Each is
//! told in the report. A link to a note there is none of is left: in both
//! apps a press on one makes the note.
//!
//! **A container that has vaults already** is met one of two ways (`Meet`).
//! Merged, a vault goes into the one of its name: a file there is none of
//! comes to its place, and of two at one path the one written last stays.
//! Replaced, the vaults there go and these come. What gives way is never
//! deleted: it is put in one folder (`Report::aside`) for the trash.
//!
//! A container is made whole or not at all: the vaults are put together in
//! a dotted folder there (`STAGE`, `prepare`), which takes the time, and go
//! to their places at the end (`Staged::settle`), which takes none to speak
//! of. One stopped, or that fails before that, leaves nothing.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use unicode_normalization::UnicodeNormalization as _;

use crate::intake::{is_text, left_whole, words};
use crate::paths;
use crate::preview::FileType;
use crate::vault::{self, apply_edits, assets, copy_file, decoded, encoded, free_name, is_note, lexical, path_from, readdressed, Address, New};

/// Where the vaults are put together, in the container, before they have
/// their names there.
pub const STAGE: &str = ".onyx-converting";

/// What a file costs beside its bytes, in bytes, so a thousand small notes
/// move the bar as they go.
const EACH: u64 = 32 * 1024;

/// Why a file was not copied, where no system error says: its words are in
/// iCloud alone.
pub const IN_ICLOUD: &str = "it is still in iCloud";

/// Two files written this near each other are as old as each other: a sync
/// and some disks keep a day to the second, or to two.
const AS_OLD: Duration = Duration::from_secs(2);

// -- a vault of Obsidian's --------------------------------------------------

/// Obsidian's settings folder in a vault: `.obsidian`, or the dotted folder
/// the person gave it instead (Override config folder).
fn settings_of(dir: &Path) -> Option<PathBuf> {
    let usual = dir.join(".obsidian");
    if usual.is_dir() {
        return Some(usual);
    }
    fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).find(|p| name_of(p).starts_with('.') && p.join("app.json").is_file() && ["workspace.json", "core-plugins.json", "appearance.json"].iter().any(|f| p.join(f).is_file()))
}

/// The vaults a folder holds: the folders in it that are Obsidian's, or the
/// folder itself where it is one. A container opened once as a vault has
/// settings of its own too; it is one vault only when something of the
/// person's is outside the vaults in it, which would else be lost.
pub fn vaults_of(dir: &Path) -> Vec<PathBuf> {
    let own = settings_of(dir).is_some();
    let inside: Vec<PathBuf> = vault::vaults_in(dir).into_iter().filter(|p| settings_of(p).is_some()).collect();
    if !own {
        return inside;
    }
    let more = || {
        fs::read_dir(dir).into_iter().flatten().flatten().any(|e| {
            let p = e.path();
            !theirs(&name_of(&p)) && !inside.contains(&p)
        })
    };
    if inside.is_empty() || more() { vec![dir.to_path_buf()] } else { inside }
}

/// The container Obsidian used last on this computer, from its own list of
/// the vaults it has opened: the folder the last one is in where another
/// of the list is beside it, else the vault itself. A copy with a home of
/// its own (a test, a probe) never looks: those are the person's vaults.
pub fn known() -> Option<PathBuf> {
    if paths::from_env("ONYX_HOME").is_some() {
        return None;
    }
    let list = fs::read_to_string(dirs::config_dir()?.join("obsidian").join("obsidian.json")).ok()?;
    last_used(&list).filter(|p| !vaults_of(p).is_empty())
}

fn last_used(list: &str) -> Option<PathBuf> {
    let list: serde_json::Value = serde_json::from_str(list).ok()?;
    let mut vaults: Vec<(u64, PathBuf)> = list.get("vaults")?.as_object()?.values().filter_map(|v| Some((v.get("ts").and_then(|t| t.as_u64()).unwrap_or(0), PathBuf::from(v.get("path")?.as_str()?)))).filter(|(_, p)| p.is_dir()).collect();
    vaults.sort_by_key(|(ts, _)| std::cmp::Reverse(*ts));
    let (_, last) = vaults.first()?;
    let around = last.parent()?;
    // Obsidian's own folder in iCloud holds its vaults and nothing else.
    let its_own = around.ends_with("iCloud~md~obsidian/Documents");
    let beside = vaults.iter().filter(|(_, p)| p.parent() == Some(around)).count();
    Some(if beside > 1 || its_own { around.to_path_buf() } else { last.clone() })
}

/// Where a vault's attachments go, as its settings have it.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Attachments {
    /// The vault's top, or beside the note: a folder with no name.
    Plain,
    /// One folder at the vault's top.
    Top(Vec<String>),
    /// A folder of this name beside each note.
    Beside(Vec<String>),
}

impl Attachments {
    fn of(root: &Path) -> Self {
        let set = settings_of(root).and_then(|s| fs::read_to_string(s.join("app.json")).ok()).and_then(|s| serde_json::from_str::<serde_json::Value>(&s).ok());
        Self::read(set.as_ref().and_then(|s| s.get("attachmentFolderPath")).and_then(|p| p.as_str()).unwrap_or("/"))
    }

    fn read(path: &str) -> Self {
        let parts = |p: &str| -> Vec<String> { p.split(['/', '\\']).filter(|s| !s.is_empty() && *s != ".").map(same).collect() };
        match path.strip_prefix("./") {
            Some(beside) if !parts(beside).is_empty() => Attachments::Beside(parts(beside)),
            None if !parts(path).is_empty() => Attachments::Top(parts(path)),
            _ => Attachments::Plain,
        }
    }

    /// The folders of a path, the attachments' own left out.
    fn out_of(&self, dir: &Path) -> PathBuf {
        let parts: Vec<String> = dir.components().map(|c| c.as_os_str().to_string_lossy().to_string()).collect();
        let told: Vec<String> = parts.iter().map(|p| same(p)).collect();
        match self {
            Attachments::Top(name) if told.starts_with(name) => parts[name.len()..].iter().collect(),
            Attachments::Beside(name) => {
                let mut out = PathBuf::new();
                let mut i = 0;
                while i < parts.len() {
                    if told[i..].starts_with(name) {
                        i += name.len();
                    } else {
                        out.push(&parts[i]);
                        i += 1;
                    }
                }
                out
            }
            _ => dir.to_path_buf(),
        }
    }

    /// Whether a folder is the attachments' own, or in it.
    fn holds(&self, dir: &Path) -> bool {
        self.out_of(dir) != dir
    }
}

// -- names -------------------------------------------------------------------

fn name_of(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()
}

/// A name as Obsidian tells two apart: case never counts, an accent
/// written in two characters is the one it makes, and a space that breaks
/// no line (a Mac writes one in a screenshot's name) is a space.
fn same(name: &str) -> String {
    composed(name).replace(['\u{a0}', '\u{202f}'], " ").to_lowercase()
}

/// An accent written in two characters as the one it makes, as a link
/// typed has it: Onyx compares names as they are written.
fn composed(name: &str) -> String {
    name.nfc().collect()
}

/// A path in the vault as Obsidian writes one, `/` between its folders.
fn slashed(rel: &Path) -> String {
    rel.components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/")
}

/// What is an app's or the system's own and no file of the person's: what
/// is dotted (the settings, `.trash`, a repository's history) and what the
/// Finder, Windows and Office leave.
fn theirs(name: &str) -> bool {
    name.starts_with('.') || name.starts_with("~$") || matches!(name, "Icon\r" | "desktop.ini" | "Thumbs.db")
}

/// `.name.icloud`: the file of that name, in iCloud alone, as a Mac before
/// macOS 14 has it.
fn awaited(name: &str) -> Option<&str> {
    name.strip_prefix('.')?.strip_suffix(".icloud").filter(|n| !n.is_empty())
}

// -- what there is -------------------------------------------------------------

/// One vault looked through: every path from its top.
#[derive(Debug, Clone, Default)]
struct Vault {
    root: PathBuf,
    notes: Vec<PathBuf>,
    texts: Vec<PathBuf>,
    files: Vec<PathBuf>,
    /// Folders copied as they are, dotted files and all: a package, a
    /// project with a history of its own (`intake::left_whole`).
    whole: Vec<PathBuf>,
    /// What stands in those, for the links that lead there.
    in_whole: Vec<PathBuf>,
    /// Folders with no file in them, at any depth.
    empty: Vec<PathBuf>,
    /// Files in iCloud alone.
    away: Vec<PathBuf>,
}

/// What a folder holds of Obsidian's, as the window says it before
/// anything is copied.
#[derive(Debug, Clone, Default)]
pub struct Found {
    /// The folder they are in, the one chosen or the one meant by it.
    pub folder: PathBuf,
    vaults: Vec<Vault>,
    /// Notes, plain text that will be one among them.
    pub notes: usize,
    /// Every other file.
    pub files: usize,
    units: u64,
}

impl Found {
    pub fn vaults(&self) -> impl Iterator<Item = &Path> {
        self.vaults.iter().map(|v| v.root.as_path())
    }

    /// How many notes each vault has, in their order.
    pub fn notes_of(&self) -> impl Iterator<Item = usize> + '_ {
        self.vaults.iter().map(|v| v.notes.len() + v.texts.len())
    }

    /// What each vault brings to the container `to`, in their order, met as
    /// `meet` says. The names and the days of the files are looked at, and
    /// nothing in them.
    pub fn coming(&self, to: &Path, meet: Meet) -> Vec<Coming> {
        let over = self.meets(to, meet);
        self.vaults
            .iter()
            .zip(over)
            .map(|(v, over)| {
                let Some(there) = over else {
                    let name = composed(&name_of(&v.root));
                    return Coming { name: if meet == Meet::Replace { name } else { name_of(&free_name(to, &name, None)) }, meets: false, new: 0, newer: 0 };
                };
                let mut c = Coming { name: name_of(&there), meets: true, new: 0, newer: 0 };
                let files = planned(v, &Attachments::of(&v.root), &mut Names::default(), false).into_iter().map(|f| (f.from, f.to));
                for (from, at) in files.chain(v.whole.iter().map(|rel| (rel.clone(), clean(rel)))) {
                    match written(&there.join(at)) {
                        None => c.new += 1,
                        Some(there) if written(&v.root.join(from)).is_some_and(|here| newer(here, there)) => c.newer += 1,
                        Some(_) => {}
                    }
                }
                c
            })
            .collect()
    }

    /// The vault of the container `to` each one goes into: of its name, as
    /// Obsidian tells two names apart.
    fn meets(&self, to: &Path, meet: Meet) -> Vec<Option<PathBuf>> {
        let mut there = if meet == Meet::Merge { vault::vaults_in(to) } else { Vec::new() };
        self.vaults
            .iter()
            .map(|v| {
                let name = same(&name_of(&v.root));
                there.iter().position(|p| same(&name_of(p)) == name).map(|i| there.remove(i))
            })
            .collect()
    }
}

/// How the vaults meet those the container has.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Meet {
    /// Each into the one of its name, the newer of two files at one path
    /// staying; one of no such name beside them.
    #[default]
    Merge,
    /// The ones there go, and these come in their place.
    Replace,
}

/// What a vault brings, as the window says it before anything is copied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Coming {
    /// The name it will have in the container.
    pub name: String,
    /// Whether it goes into a vault that is there.
    pub meets: bool,
    /// Files the vault there has none of, and files it has an older one of.
    pub new: usize,
    pub newer: usize,
}

/// When a file was written, or a folder that stays whole: the last of its
/// files. None where there is none.
fn written(path: &Path) -> Option<SystemTime> {
    let meta = fs::metadata(path).ok()?;
    if !meta.is_dir() {
        return meta.modified().ok();
    }
    vault::every_file(path).iter().filter_map(|p| fs::metadata(p).ok()?.modified().ok()).max().or_else(|| meta.modified().ok())
}

fn newer(a: SystemTime, b: SystemTime) -> bool {
    a.duration_since(b).is_ok_and(|by| by > AS_OLD)
}

/// The folder with the vaults when `chosen` is picked: itself, or, with
/// none in it, the one named Obsidian in it, which in iCloud Drive is
/// Obsidian's own folder, as the Finder shows it there.
fn meant(chosen: &Path) -> Option<PathBuf> {
    let has = |dir: &PathBuf| !vaults_of(dir).is_empty();
    let library = || paths::icloud_library(paths::OBSIDIAN_LIBRARY).filter(|_| paths::icloud_drive().as_deref() == Some(chosen));
    let named = || vault::vaults_in(chosen).into_iter().find(|p| name_of(p).eq_ignore_ascii_case("obsidian"));
    Some(chosen.to_path_buf()).filter(has).or_else(|| library().filter(has)).or_else(|| named().filter(has))
}

/// A folder looked through: its vaults and what is in them, or none where
/// it holds no vault of Obsidian's. Nothing is read of any note.
pub fn look(folder: &Path) -> Option<Found> {
    let folder = meant(folder)?;
    let roots = vaults_of(&folder);
    let mut found = Found { folder, ..Default::default() };
    for root in roots {
        let mut v = Vault { root: root.clone(), ..Default::default() };
        let mut seen = HashSet::new();
        walk(&mut v, &root, Path::new(""), &mut seen, &mut found.units);
        for list in [&mut v.notes, &mut v.texts, &mut v.files, &mut v.whole] {
            list.sort();
        }
        found.notes += v.notes.len() + v.texts.len();
        found.files += v.files.len() + v.whole.len();
        // The links of each note are a step of their own.
        found.units += v.notes.len() as u64 * EACH;
        found.vaults.push(v);
    }
    Some(found)
}

/// A folder of a vault and all in it; whether it holds a file at all. A
/// link to a file or a folder elsewhere is followed, as Obsidian follows
/// one, and a folder met twice by way of one is passed by.
fn walk(v: &mut Vault, root: &Path, rel: &Path, seen: &mut HashSet<PathBuf>, units: &mut u64) -> bool {
    let dir = root.join(rel);
    if !dir.canonicalize().is_ok_and(|real| seen.insert(real)) {
        return true;
    }
    let mut holds = false;
    for entry in fs::read_dir(&dir).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let at = rel.join(entry.file_name());
        if let Some(name) = awaited(&name) {
            v.away.push(rel.join(name));
            holds = true;
            continue;
        }
        let path = entry.path();
        // `metadata` goes on to what a link leads to.
        let Ok(meta) = fs::metadata(&path) else { continue };
        if theirs(&name) {
            continue;
        }
        if meta.is_dir() {
            if left_whole(&path) {
                every(&path, &at, &mut v.in_whole, units);
                v.whole.push(at);
                holds = true;
            } else if walk(v, root, &at, seen, units) {
                holds = true;
            } else {
                v.empty.push(at);
            }
            continue;
        }
        if !meta.is_file() {
            continue;
        }
        holds = true;
        *units += meta.len() + EACH;
        if is_note(&path) {
            v.notes.push(at);
        } else if is_text(&path) {
            v.texts.push(at);
        } else {
            v.files.push(at);
        }
    }
    holds
}

/// Every file of a folder copied as it is.
fn every(dir: &Path, rel: &Path, out: &mut Vec<PathBuf>, units: &mut u64) {
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let at = rel.join(entry.file_name());
        match entry.file_type() {
            Ok(kind) if kind.is_dir() => every(&entry.path(), &at, out, units),
            Ok(kind) if kind.is_file() => {
                *units += entry.metadata().map_or(0, |m| m.len()) + EACH;
                out.push(at);
            }
            _ => {}
        }
    }
}

// -- where it goes ---------------------------------------------------------------

/// The container the vaults go in, by the folder chosen for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Place {
    /// This folder, and how many vaults of Onyx's it has already.
    In(PathBuf, usize),
    /// The folder chosen is Obsidian's, the one copied from or a vault or
    /// a folder in one, and nothing is written to those.
    Obsidians,
}

/// Where the vaults go when `chosen` is picked: the container it means
/// (`vault::container_meant`), whose vaults they come beside, or an empty
/// folder itself; in any other a folder named `onyx` is made, or the first
/// name free after it.
pub fn place(chosen: &Path, from: &Path, current: Option<&Path>) -> Place {
    let real = |p: &Path| p.canonicalize().unwrap_or_else(|_| p.to_path_buf());
    let there = real(chosen);
    let in_vault = there.ancestors().any(|p| p.join(".obsidian").join("app.json").is_file());
    if in_vault || !from.as_os_str().is_empty() && there.starts_with(real(from)) {
        return Place::Obsidians;
    }
    let as_it_is = |dir: &Path| -> Option<usize> {
        if bare(dir) {
            return Some(0);
        }
        let vaults = vault::vaults_in(dir);
        let ours = current.is_some_and(|c| real(c) == real(dir)) || !vaults.is_empty() && vaults.iter().all(|v| vault::own(v).is_dir());
        ours.then_some(vaults.len())
    };
    // Nor where the vaults copied from stand among the container's own,
    // which would be merged into themselves, or thrown away.
    let apart = |dir: PathBuf, n: usize| if n > 0 && holds_any(&dir, &[from]) { Place::Obsidians } else { Place::In(dir, n) };
    if let Some(n) = as_it_is(chosen) {
        return apart(chosen.to_path_buf(), n);
    }
    let meant = vault::container_meant(chosen);
    if meant != chosen {
        let beside = vault::vaults_in(&meant).len();
        return apart(meant, beside);
    }
    // One there by another case is the same folder on most disks.
    if vault::vaults_in(chosen).iter().any(|p| vault::called_onyx(p)) {
        let free = (1..).map(|n| chosen.join(format!("{} {n}", vault::CONTAINER))).find(|p| !p.exists());
        return Place::In(free.unwrap_or_else(|| chosen.join(vault::CONTAINER)), 0);
    }
    Place::In(free_name(chosen, vault::CONTAINER, None), 0)
}

/// Whether one of `those` is a vault of the container `dir`, or in one, or
/// has one in it, by whatever link.
fn holds_any(dir: &Path, those: &[&Path]) -> bool {
    let real = |p: &Path| p.canonicalize().ok();
    let those: Vec<PathBuf> = those.iter().filter(|p| !p.as_os_str().is_empty()).filter_map(|p| real(p)).collect();
    vault::vaults_in(dir).iter().filter_map(|p| real(p)).any(|v| those.iter().any(|t| t.starts_with(&v) || v.starts_with(t)))
}

/// A folder with nothing of the person's in it, or not there yet.
fn bare(dir: &Path) -> bool {
    if !dir.exists() {
        return true;
    }
    fs::read_dir(dir).is_ok_and(|entries| entries.flatten().all(|e| matches!(e.file_name().to_string_lossy().as_ref(), ".DS_Store" | ".localized" | "Icon\r" | "desktop.ini" | STAGE)))
}

// -- how far it is ------------------------------------------------------------------

/// How far a conversion is, read while it runs, and the way to stop it.
#[derive(Debug, Default)]
pub struct Progress {
    all: AtomicU64,
    done: AtomicU64,
    /// The file being copied and its size: a large one is told by what is
    /// there of it.
    now: Mutex<Option<(PathBuf, u64)>>,
    stop: AtomicBool,
}

impl Progress {
    /// From 0 to 1.
    pub fn part(&self) -> f32 {
        let all = self.all.load(Ordering::Relaxed);
        if all == 0 {
            return 0.;
        }
        let here = self.now.lock().ok().and_then(|n| n.clone()).map_or(0, |(p, size)| fs::metadata(p).map_or(0, |m| m.len().min(size)));
        ((self.done.load(Ordering::Relaxed) + here) as f64 / all as f64).min(1.) as f32
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    pub fn stopped(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    fn begins(&self, file: &Path, size: u64) {
        if let Ok(mut now) = self.now.lock() {
            *now = Some((file.to_path_buf(), size));
        }
    }

    fn ends(&self, units: u64) {
        if let Ok(mut now) = self.now.lock() {
            *now = None;
        }
        self.done.fetch_add(units, Ordering::Relaxed);
    }
}

// -- the conversion -------------------------------------------------------------------

/// What came of it.
#[derive(Debug, Clone, Default)]
pub struct Report {
    pub container: PathBuf,
    /// Each vault where it is now, in the order they were.
    pub vaults: Vec<PathBuf>,
    pub notes: usize,
    pub files: usize,
    /// Links written anew.
    pub links: usize,
    /// Links that led nowhere, in the notes' order.
    pub mended: Vec<Mend>,
    /// What could not be copied, where it was, and why.
    pub failed: Vec<(PathBuf, String)>,
    /// How many vaults were there before, and how many files of theirs gave
    /// way to a newer one.
    pub met: usize,
    pub older: usize,
    /// The folder with what gave way, in the container: for the trash, which
    /// is the caller's to put it in.
    pub aside: Option<PathBuf>,
}

/// A link to a file that led nowhere in Obsidian, and what it is now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mend {
    /// The note it is in, where it is now, and its line from 1.
    pub note: PathBuf,
    pub line: usize,
    /// The file it names.
    pub name: String,
    pub how: How,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum How {
    /// The file was elsewhere than the link said.
    Moved,
    /// It was in Obsidian's trash.
    Trash,
    /// It was in this other vault.
    Vault(String),
    /// It is nowhere, and the link is words.
    Gone,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Halt {
    /// Stopped by the person.
    Stopped,
    Failed(String),
}

impl From<io::Error> for Halt {
    fn from(e: io::Error) -> Self {
        Halt::Failed(e.to_string())
    }
}

/// The vaults found copied into the container `to`, made if it is not
/// there, whole, and put in their places: `prepare` and `Staged::settle`.
pub fn convert(found: &Found, to: &Path, meet: Meet, aside: &str, progress: &Progress) -> Result<Report, Halt> {
    prepare(found, to, meet, progress)?.settle(aside)
}

/// The vaults put together in the container, at `STAGE`, and nothing of the
/// container's touched yet. Let go of, it leaves nothing.
pub struct Staged {
    report: Report,
    stage: PathBuf,
    /// The container was made for it.
    new: bool,
    settled: bool,
    meet: Meet,
    lands: Vec<Land>,
}

/// One vault put together: its name, the vault it goes into, and what of it.
struct Land {
    name: String,
    over: Option<PathBuf>,
    made: Made,
}

#[derive(Default)]
struct Made {
    items: Vec<Item>,
    /// Folders with nothing in them.
    empty: Vec<PathBuf>,
    /// Notes of the vault it goes into whose links would lead elsewhere once
    /// these files are there: the words they were read with, and the changes.
    edits: Vec<(PathBuf, String, Vec<(std::ops::Range<usize>, String)>)>,
}

/// A file put together, or a folder that stays whole.
struct Item {
    from: PathBuf,
    rel: PathBuf,
    note: bool,
}

/// The long part: every file copied, and every link made to lead where it
/// led. A file that cannot be copied is said in the report and the rest goes
/// on; a disk that is full ends it.
pub fn prepare(found: &Found, to: &Path, meet: Meet, progress: &Progress) -> Result<Staged, Halt> {
    progress.all.store(found.units.max(1), Ordering::Relaxed);
    if holds_any(to, &found.vaults().collect::<Vec<_>>()) {
        return Err(Halt::Failed("the vaults are in the container already".into()));
    }
    let stage = to.join(STAGE);
    let mut staged = Staged { report: Report { container: to.to_path_buf(), ..Default::default() }, stage: stage.clone(), new: !to.exists(), settled: false, meet, lands: Vec::new() };
    // One left by a copy of Onyx that ended in the middle.
    if stage.exists() {
        fs::remove_dir_all(&stage)?;
    }
    fs::create_dir_all(&stage)?;
    for (i, (v, over)) in found.vaults.iter().zip(found.meets(to, meet)).enumerate() {
        let root = stage.join(i.to_string());
        fs::create_dir(&root)?;
        let made = copy_vault(v, &found.vaults, &root, over.as_deref(), progress, &mut staged.report)?;
        staged.lands.push(Land { name: composed(&name_of(&v.root)), over, made });
    }
    Ok(staged)
}

impl Drop for Staged {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.stage);
        if self.new && !self.settled {
            // Only as empty as it was made.
            let _ = fs::remove_dir(&self.report.container);
        }
    }
}

impl Staged {
    /// The short part: each vault to its place, by renames alone. What gives
    /// way goes into a folder named `aside` in the container.
    pub fn settle(mut self, aside: &str) -> Result<Report, Halt> {
        let to = self.report.container.clone();
        let there = vault::vaults_in(&to);
        self.report.met = there.len();
        let aside = free_name(&to, aside, None);
        // Every rename made, to be taken back where one fails.
        let mut moved: Vec<(PathBuf, PathBuf)> = Vec::new();
        let mut go = |from: &Path, at: PathBuf| -> io::Result<PathBuf> {
            fs::rename(from, &at)?;
            moved.push((from.to_path_buf(), at.clone()));
            Ok(at)
        };
        let whole = (|| {
            if self.meet == Meet::Replace && !there.is_empty() {
                fs::create_dir(&aside)?;
                for old in &there {
                    go(old, aside.join(name_of(old)))?;
                }
            }
            let mut places = Vec::new();
            for (i, land) in self.lands.iter().enumerate() {
                places.push(match &land.over {
                    Some(over) => over.clone(),
                    None => go(&self.stage.join(i.to_string()), free_name(&to, &land.name, None))?,
                });
            }
            Ok::<_, io::Error>(places)
        })();
        let places = match whole {
            Ok(places) => places,
            Err(e) => {
                for (from, at) in moved.iter().rev() {
                    let _ = fs::rename(at, from);
                }
                let _ = fs::remove_dir(&aside);
                return Err(e.into());
            }
        };
        self.settled = true;
        for (i, (land, at)) in self.lands.iter().zip(&places).enumerate() {
            let root = self.stage.join(i.to_string());
            let stays = match &land.over {
                Some(_) => merged(&root, at, &aside.join(name_of(at)), &land.made, &mut self.report),
                None => HashSet::new(),
            };
            // A note that gave way to the one there has nothing to tell.
            self.report.mended.retain(|m| !m.note.strip_prefix(&root).is_ok_and(|rel| stays.contains(rel)));
            for m in &mut self.report.mended {
                if let Ok(rel) = m.note.strip_prefix(&root) {
                    m.note = at.join(rel);
                }
            }
        }
        self.report.vaults = places;
        self.report.aside = aside.is_dir().then_some(aside);
        Ok(std::mem::take(&mut self.report))
    }
}

/// A vault put together at `root` moved into the one of its name at `at`,
/// file by file: the ones that did not go are given back. The days are
/// asked again here, since a note may have been written while the rest was
/// copied.
fn merged(root: &Path, at: &Path, aside: &Path, made: &Made, report: &mut Report) -> HashSet<PathBuf> {
    let mut stays = HashSet::new();
    for item in &made.items {
        let (from, to) = (root.join(&item.rel), at.join(&item.rel));
        let went = (|| -> io::Result<bool> {
            let up = |p: &Path| p.parent().map_or(Ok(()), fs::create_dir_all);
            let Some(there) = written(&to) else {
                up(&to)?;
                return fs::rename(&from, &to).map(|()| true);
            };
            if from.is_dir() != to.is_dir() {
                return Err(io::Error::new(io::ErrorKind::AlreadyExists, "a folder and a file have one name"));
            }
            if !written(&from).is_some_and(|here| newer(here, there)) || alike(&from, &to) {
                return Ok(false);
            }
            let old = aside.join(&item.rel);
            up(&old)?;
            fs::rename(&to, &old)?;
            if let Err(e) = fs::rename(&from, &to) {
                let _ = fs::rename(&old, &to);
                return Err(e);
            }
            report.older += 1;
            Ok(true)
        })();
        match went {
            Ok(true) => continue,
            Ok(false) => {}
            Err(e) => report.failed.push((item.from.clone(), e.to_string())),
        }
        *if item.note { &mut report.notes } else { &mut report.files } -= 1;
        stays.insert(item.rel.clone());
    }
    for rel in &made.empty {
        let _ = fs::create_dir_all(at.join(rel));
    }
    for (rel, text, edits) in &made.edits {
        let note = at.join(rel);
        let Ok(day) = fs::metadata(&note).and_then(|m| m.modified()) else { continue };
        if vault::read(&note).is_ok_and(|now| now == *text) && vault::write(&note, &apply_edits(text, edits)).is_ok() {
            report.links += edits.len();
            let _ = fs::File::options().write(true).open(&note).and_then(|f| f.set_modified(day));
        }
    }
    stays
}

/// Whether two files hold the same, a piece at a time: one may be a film.
/// One in iCloud alone is not fetched to be told.
fn alike(a: &Path, b: &Path) -> bool {
    use io::Read as _;
    let size = |p: &Path| fs::metadata(p).ok().filter(|m| m.is_file()).map(|m| m.len());
    if size(a).is_none() || size(a) != size(b) || !vault::at_hand(a) || !vault::at_hand(b) {
        return false;
    }
    let (Ok(a), Ok(b)) = (fs::File::open(a), fs::File::open(b)) else { return false };
    let (mut a, mut b) = (io::BufReader::new(a).bytes(), io::BufReader::new(b).bytes());
    loop {
        match (a.next(), b.next()) {
            (None, None) => return true,
            (Some(Ok(x)), Some(Ok(y))) if x == y => {}
            _ => return false,
        }
    }
}

/// A path with every name in it composed.
fn clean(rel: &Path) -> PathBuf {
    rel.components().map(|c| composed(&c.as_os_str().to_string_lossy())).collect()
}

/// The names taken in the new vault, by the whole path.
#[derive(Default)]
struct Names(HashSet<String>);

impl Names {
    /// `stem` in the folder `dir`, or the first name free after it, which is
    /// taken then: the same files come to the same names every time, which
    /// is how one merged again finds its own.
    fn free(&mut self, dir: &Path, stem: &str, ext: Option<&str>) -> PathBuf {
        for n in 0.. {
            let base = if n == 0 { stem.to_string() } else { format!("{stem} {n}") };
            let at = dir.join(ext.map_or(base.clone(), |e| format!("{base}.{e}")));
            if self.0.insert(same(&slashed(&at))) {
                return at;
            }
        }
        unreachable!()
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Note,
    /// Plain text, a note in the new vault.
    Text,
    File,
}

/// A file and where it goes, from the vaults' tops.
struct Planned {
    from: PathBuf,
    to: PathBuf,
    kind: Kind,
}

fn parted(path: &Path) -> (String, Option<String>) {
    let p = clean(path);
    (p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(), p.extension().map(|e| e.to_string_lossy().to_string()))
}

/// Where every file of a vault goes: the notes where they were, then the
/// plain text among them, then every other file in the assets. A text whose
/// words cannot be read for certain stays a file, which is known by reading
/// it: `sure`, or else it is taken for a note.
fn planned(v: &Vault, kept: &Attachments, names: &mut Names, sure: bool) -> Vec<Planned> {
    let up = |rel: &Path| rel.parent().map(clean).unwrap_or_default();
    let in_assets = |rel: &Path| Path::new(vault::OWN).join(vault::ASSETS).join(kept.out_of(&up(rel)));
    let mut out = Vec::new();
    for rel in &v.notes {
        let (stem, ext) = parted(rel);
        out.push(Planned { from: rel.clone(), to: names.free(&up(rel), &stem, ext.as_deref()), kind: Kind::Note });
    }
    for rel in &v.texts {
        let (stem, ext) = parted(rel);
        let (to, kind) = if !sure || words(&v.root.join(rel)).is_some() { (names.free(&up(rel), &stem, Some(vault::NOTE_EXTS[0])), Kind::Text) } else { (names.free(&in_assets(rel), &stem, ext.as_deref()), Kind::File) };
        out.push(Planned { from: rel.clone(), to, kind });
    }
    for rel in &v.files {
        let (stem, ext) = parted(rel);
        out.push(Planned { from: rel.clone(), to: names.free(&in_assets(rel), &stem, ext.as_deref()), kind: Kind::File });
    }
    out
}

/// What came of a file on its way into the new vault.
#[derive(Clone, Copy, PartialEq)]
enum Came {
    Copied,
    /// The vault it goes into has one as new: an empty file stands for it
    /// here, for the links.
    Stays,
    Failed,
}

/// A vault being put together at `root`, over the one at `over` if it goes
/// into one.
struct Into<'a> {
    root: &'a Path,
    over: Option<&'a Path>,
    progress: &'a Progress,
    made: Made,
}

impl Into<'_> {
    fn file(&mut self, from: &Path, rel: &Path, kind: Kind, report: &mut Report) -> Result<Came, Halt> {
        let to = self.root.join(rel);
        if let Some(dir) = to.parent() {
            fs::create_dir_all(dir)?;
        }
        if self.stays(from, rel) {
            fs::File::create(&to)?;
            self.progress.ends(fs::metadata(from).map_or(0, |m| m.len()) + EACH);
            return Ok(Came::Stays);
        }
        let text = if kind == Kind::Text { words(from) } else { None };
        if !one(from, &to, text, self.progress, report)? {
            return Ok(Came::Failed);
        }
        let note = kind != Kind::File;
        *if note { &mut report.notes } else { &mut report.files } += 1;
        self.made.items.push(Item { from: from.to_path_buf(), rel: rel.to_path_buf(), note });
        Ok(Came::Copied)
    }

    /// Whether the vault it goes into has this, and as new.
    fn stays(&self, from: &Path, rel: &Path) -> bool {
        self.over.and_then(|over| written(&over.join(rel))).is_some_and(|there| !written(from).is_some_and(|here| newer(here, there)))
    }
}

/// One vault put together at `root`, an empty folder: every file where
/// `planned` has it, and the links last, when everything is where it will
/// be. Over a vault that is there, only what is new to it comes, and an
/// empty file stands for each of its own while the links are asked.
fn copy_vault(v: &Vault, all: &[Vault], root: &Path, over: Option<&Path>, progress: &Progress, report: &mut Report) -> Result<Made, Halt> {
    let kept = Attachments::of(&v.root);
    let mut names = Names::default();
    let mut into = Into { root, over, progress, made: Made::default() };
    // Where each file went, by its path in the old vault.
    let mut went: Vec<(String, PathBuf)> = Vec::new();
    let mut notes: Vec<(String, PathBuf)> = Vec::new();
    for Planned { from, to, kind } in planned(v, &kept, &mut names, true) {
        let came = into.file(&v.root.join(&from), &to, kind, report)?;
        if came != Came::Failed {
            went.push((slashed(&from), root.join(&to)));
        }
        if kind == Kind::Note {
            match came {
                Came::Copied => notes.push((slashed(&from), root.join(&to))),
                _ => progress.ends(EACH),
            }
        }
    }
    for rel in &v.whole {
        let (from, to) = (v.root.join(rel), root.join(clean(rel)));
        if let Some(dir) = to.parent() {
            fs::create_dir_all(dir)?;
        }
        if into.stays(&from, &clean(rel)) {
            for inner in v.in_whole.iter().filter(|p| p.starts_with(rel)) {
                let stands = root.join(clean(inner));
                if let Some(dir) = stands.parent() {
                    fs::create_dir_all(dir)?;
                }
                fs::File::create(&stands)?;
                progress.ends(fs::metadata(v.root.join(inner)).map_or(0, |m| m.len()) + EACH);
            }
            continue;
        }
        as_it_is(&from, &to, progress, report)?;
        report.files += 1;
        into.made.items.push(Item { from, rel: clean(rel), note: false });
    }
    for rel in &v.in_whole {
        let to = root.join(clean(rel));
        if to.is_file() && !rel.components().any(|c| c.as_os_str().to_string_lossy().starts_with('.')) {
            went.push((slashed(rel), to));
        }
    }
    // An empty folder is the person's, but for one that waits for
    // attachments.
    for rel in v.empty.iter().filter(|rel| !kept.holds(rel)) {
        fs::create_dir_all(root.join(clean(rel)))?;
        into.made.empty.push(clean(rel));
    }
    report.failed.extend(v.away.iter().map(|rel| (v.root.join(rel), IN_ICLOUD.to_string())));

    // The files links name and none is: found elsewhere, they come in as
    // assets by their names.
    let mut missing = Missing { v, left: report.failed.iter().filter(|(p, _)| p.starts_with(&v.root)).map(|(p, _)| same(&name_of(p))).collect(), came: HashMap::new() };
    let mut index = Index::of(went.iter().map(|(rel, _)| rel.as_str()));
    let mut sought: Vec<(String, Option<PathBuf>)> = Vec::new();
    for (rel, note) in &notes {
        let Ok(text) = vault::read(note) else { continue };
        readdressed(&text, &mut |a: Address| {
            let named = named(&a)?;
            if index.dest(&named, rel).is_none() && index.by_name(&named, rel).is_none() && missing.is(&a, &named, rel, &index) && !sought.iter().any(|(n, _)| same(last(n)) == same(last(&named))) {
                sought.push((last(&named).to_string(), missing.outside(&named, rel)));
            }
            None
        });
    }
    if !sought.is_empty() {
        let lost = Lost::of(v, all);
        for (name, there) in sought {
            let Some((from, how)) = there.map(|p| (p, How::Moved)).or_else(|| lost.find(&name)) else { continue };
            let (stem, ext) = parted(Path::new(&name_of(&from)));
            let to = names.free(&Path::new(vault::OWN).join(vault::ASSETS), &stem, ext.as_deref());
            if into.file(&from, &to, Kind::File, report)? != Came::Failed {
                missing.came.insert(went.len(), how);
                went.push((name, root.join(to)));
            }
        }
        index = Index::of(went.iter().map(|(rel, _)| rel.as_str()));
    }
    if let Some(over) = over {
        stand_in(root, over, &into.made.items)?;
    }
    let here = Here::of(root);
    if let Some(over) = over {
        into.made.edits = led_away(over, &here, &into.made.items);
    }
    for (rel, note) in &notes {
        if progress.stopped() {
            return Err(Halt::Stopped);
        }
        if let Ok(text) = vault::read(note) {
            let edits = relinked(&text, rel, note, &index, &went, &here, &missing, &mut report.mended);
            if !edits.is_empty() {
                report.links += edits.len();
                // In its place, so it keeps the day it was made; nothing
                // else reads it yet.
                let at = fs::metadata(note).and_then(|m| m.modified());
                fs::write(note, apply_edits(&text, &edits))?;
                if let Ok(at) = at {
                    let _ = fs::File::options().write(true).open(note).and_then(|f| f.set_modified(at));
                }
            }
        }
        progress.ends(EACH);
    }
    Ok(into.made)
}

/// An empty file at `root` for each the vault at `over` has and it has not,
/// so a link is asked of everything that will be there. What is in a folder
/// that gives way whole will not be.
fn stand_in(root: &Path, over: &Path, items: &[Item]) -> io::Result<()> {
    let coming: HashSet<&Path> = items.iter().map(|i| i.rel.as_path()).collect();
    for path in vault::all_files(over) {
        let Ok(rel) = path.strip_prefix(over) else { continue };
        let at = root.join(rel);
        if at.exists() || rel.ancestors().any(|up| coming.contains(up)) {
            continue;
        }
        if let Some(dir) = at.parent() {
            // A file has the name of a folder there: the one will not go in.
            if fs::create_dir_all(dir).is_err() {
                continue;
            }
        }
        fs::File::create(&at)?;
    }
    Ok(())
}

/// The links of the notes at `over` that a file coming in would take for
/// itself, its name being nearer to them than the one they lead to: written
/// as paths, so they lead where they led.
fn led_away(over: &Path, here: &Here, items: &[Item]) -> Vec<(PathBuf, String, Vec<(std::ops::Range<usize>, String)>)> {
    let was = Here::of(over);
    let called = |rel: &Path| [same(&name_of(rel)), same(&vault::title(rel))];
    let coming: HashSet<&Path> = items.iter().map(|i| i.rel.as_path()).collect();
    let mut twice: HashSet<String> = items.iter().filter(|i| written(&over.join(&i.rel)).is_none()).flat_map(|i| called(&i.rel)).collect();
    let there: HashSet<String> = was.files.values().flat_map(|v| v.iter()).flat_map(|p| called(p)).collect();
    twice.retain(|name| there.contains(name));
    if twice.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for note in was.notes.values().flat_map(|v| v.iter()) {
        let Ok(rel) = note.strip_prefix(over) else { continue };
        // One that gives way takes its links with it.
        if rel.ancestors().any(|up| coming.contains(up)) {
            continue;
        }
        let Ok(text) = vault::read(note) else { continue };
        let now = here.root.join(rel);
        let edits = readdressed(&text, &mut |a: Address| {
            let named = named(&a)?;
            if !twice.contains(&same(last(&named))) {
                return None;
            }
            let led = was.opens(note, &named, a.wiki)?;
            let to = here.root.join(led.strip_prefix(over).ok()?);
            (here.opens(&now, &named, a.wiki)? != to).then(|| address(&a, &named, &now, &to, here))?
        });
        if !edits.is_empty() {
            out.push((rel.to_path_buf(), text, edits));
        }
    }
    out
}

/// One file copied, or the words of one written: whether it was.
fn one(from: &Path, to: &Path, text: Option<String>, progress: &Progress, report: &mut Report) -> Result<bool, Halt> {
    if progress.stopped() {
        return Err(Halt::Stopped);
    }
    let size = fs::metadata(from).map_or(0, |m| m.len());
    progress.begins(to, size);
    let copied = bring(from).and_then(|()| copy_file(from, to)).and_then(|()| match text {
        // Text in anything but plain UTF-8 is written again as it.
        Some(text) if text.len() as u64 != size => {
            let at = fs::metadata(from)?.modified()?;
            fs::write(to, text)?;
            fs::File::options().write(true).open(to)?.set_modified(at)
        }
        _ => Ok(()),
    });
    progress.ends(size + EACH);
    match copied {
        Ok(()) => Ok(true),
        Err(e) => {
            let _ = fs::remove_file(to);
            if matches!(e.kind(), io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded | io::ErrorKind::ReadOnlyFilesystem) {
                return Err(e.into());
            }
            report.failed.push((from.to_path_buf(), e.to_string()));
            Ok(false)
        }
    }
}

/// A file in iCloud alone brought to this computer by reading it whole,
/// which waits for it: a copy made by its blocks is of what is here.
fn bring(file: &Path) -> io::Result<()> {
    if !vault::at_hand(file) {
        io::copy(&mut fs::File::open(file)?, &mut io::sink())?;
    }
    Ok(())
}

/// A folder copied as it is, every file of it and its links as links.
fn as_it_is(from: &Path, to: &Path, progress: &Progress, report: &mut Report) -> Result<(), Halt> {
    fs::create_dir_all(to)?;
    for entry in fs::read_dir(from)?.flatten() {
        let (path, at) = (entry.path(), to.join(entry.file_name()));
        match entry.file_type() {
            Ok(kind) if kind.is_dir() => as_it_is(&path, &at, progress, report)?,
            Ok(kind) if kind.is_file() => {
                one(&path, &at, None, progress, report)?;
            }
            #[cfg(unix)]
            Ok(kind) if kind.is_symlink() => {
                if let Ok(target) = fs::read_link(&path) {
                    let _ = std::os::unix::fs::symlink(target, &at);
                }
            }
            _ => {}
        }
    }
    Ok(())
}

// -- the links ---------------------------------------------------------------------------

/// The files of a vault by their names, as Obsidian looks one up.
struct Index {
    paths: Vec<String>,
    named: HashMap<String, Vec<usize>>,
}

fn last(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

fn above(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(dir, _)| dir)
}

impl Index {
    fn of<'a>(rels: impl Iterator<Item = &'a str>) -> Self {
        let paths: Vec<String> = rels.map(same).collect();
        let mut named: HashMap<String, Vec<usize>> = HashMap::new();
        for (i, p) in paths.iter().enumerate() {
            named.entry(last(p).to_string()).or_default().push(i);
        }
        Index { paths, named }
    }

    /// The file a link would lead to by its name alone, whatever path it
    /// has: a file moved, and the link not told.
    fn by_name(&self, link: &str, from: &str) -> Option<usize> {
        self.dest(last(link), from)
    }

    /// The file a link of the note `from` leads to, by Obsidian's
    /// `getLinkpathDest`: a name with an extension is a file of it, else a
    /// note; the one file of a name whatever folder the link says nothing
    /// of; a path from the note where it starts with a dot; a path from
    /// the vault's top; then any path that ends so, those under the note's
    /// own folder first, the shortest first.
    fn dest(&self, link: &str, from: &str) -> Option<usize> {
        let mut want = same(link);
        let rooted = want.starts_with('/');
        let mut of_name = last(&want).contains('.').then(|| self.named.get(last(&want))).flatten();
        if of_name.is_none() {
            want.push_str(".md");
            of_name = self.named.get(last(&want));
        }
        let of_name = of_name?;
        if !want.contains('/') && of_name.len() == 1 {
            return of_name.first().copied();
        }
        let from = same(from);
        let mut here = above(&from);
        let exact = |path: &str| of_name.iter().copied().find(|i| self.paths[*i] == path);
        if want.starts_with("./") || want.starts_with("../") {
            if want.starts_with("./../") {
                want = want[2..].to_string();
            }
            if let Some(rest) = want.strip_prefix("./") {
                want = if here.is_empty() { rest.to_string() } else { format!("{here}/{rest}") };
            } else {
                let mut rest = want.as_str();
                while let Some(r) = rest.strip_prefix("../") {
                    rest = r;
                    here = above(here);
                }
                want = if here.is_empty() { rest.to_string() } else { format!("{here}/{rest}") };
            }
            if let Some(i) = exact(&want) {
                return Some(i);
            }
        }
        let want = want.strip_prefix('/').unwrap_or(&want);
        if let Some(i) = exact(want) {
            return Some(i);
        }
        if rooted {
            return None;
        }
        of_name.iter().copied().filter(|i| self.paths[*i].ends_with(want)).min_by_key(|i| (!self.paths[*i].starts_with(here), self.paths[*i].chars().count()))
    }
}

/// The new vault, as Onyx looks a file up in it: Onyx's own rules, given
/// the files of the one name asked for, where the window gives them all. A
/// vault of ten thousand notes has as many links and more.
struct Here<'a> {
    root: &'a Path,
    files: HashMap<String, Arc<Vec<PathBuf>>>,
    /// By their titles, whose case Onyx does not mind in a wikilink.
    notes: HashMap<String, Arc<Vec<PathBuf>>>,
}

impl<'a> Here<'a> {
    fn of(root: &'a Path) -> Self {
        let (mut files, mut notes) = (HashMap::<String, Vec<PathBuf>>::new(), HashMap::<String, Vec<PathBuf>>::new());
        for p in vault::all_files(root) {
            if is_note(&p) {
                notes.entry(vault::title(&p).to_ascii_lowercase()).or_default().push(p.clone());
            }
            files.entry(name_of(&p)).or_default().push(p);
        }
        let shared = |all: HashMap<String, Vec<PathBuf>>| all.into_iter().map(|(k, v)| (k, Arc::new(v))).collect();
        Here { root, files: shared(files), notes: shared(notes) }
    }

    fn files(&self, name: &str) -> Arc<Vec<PathBuf>> {
        self.files.get(last(name)).cloned().unwrap_or_default()
    }

    fn notes(&self, name: &str) -> Arc<Vec<PathBuf>> {
        let name = last(name);
        let title = vault::NOTE_EXTS.iter().find_map(|e| name.strip_suffix(&format!(".{e}"))).unwrap_or(name);
        self.notes.get(&title.to_ascii_lowercase()).cloned().unwrap_or_default()
    }

    /// The file Onyx opens for a link: as `Shell::open_wikilink` and
    /// `open_link` go about it.
    fn opens(&self, note: &Path, dest: &str, wiki: bool) -> Option<PathBuf> {
        let file = || vault::find_file_with(Some(self.root), note, dest, &mut || self.files(dest));
        if !wiki {
            return file();
        }
        let named = Path::new(dest);
        let a_file = named.extension().is_some() && !is_note(named);
        a_file.then(file).flatten().or_else(|| vault::resolve_link_with(self.root, note, dest, &mut || self.notes(dest)))
    }

    /// Whether a name alone leads to `to`, whichever way the files are
    /// listed: it is beside the note, or at the top of the assets, or no
    /// other of the name is as near as it is.
    fn finds(&self, note: &Path, name: &str, to: &Path) -> bool {
        if self.opens(note, name, true).as_deref() != Some(to) {
            return false;
        }
        let kept = assets(self.root);
        let far = |p: &Path| (!p.starts_with(&kept), p.components().count());
        let of_name = if is_note(to) { self.notes(&vault::title(to)) } else { self.files(&name_of(to)) };
        to.parent() == note.parent() || to.parent() == Some(kept.as_path()) || !of_name.iter().any(|p| p != to && far(p) == far(to))
    }
}

/// Which links of a vault's notes name a file that is not there.
struct Missing<'a> {
    v: &'a Vault,
    /// The names of files that are there and could not be copied, whose
    /// links wait for them.
    left: HashSet<String>,
    /// What was found elsewhere and how, by its place among the files.
    came: HashMap<usize, How>,
}

impl Missing<'_> {
    /// Whether a link Obsidian finds nothing for names a file for certain:
    /// by an extension a file of the person's has. `[[Node.js]]` and its
    /// like may be a note to be made, and a template's blank is no name.
    fn is(&self, a: &Address, named: &str, rel: &str, index: &Index) -> bool {
        let path = Path::new(named);
        if is_note(path) || named.contains("{{") || self.left.contains(last(&same(named))) {
            return false;
        }
        let sure = match FileType::of(path) {
            FileType::Other => false,
            FileType::Code | FileType::Html | FileType::Text | FileType::Markdown => !a.wiki || a.shown,
            _ => true,
        };
        // Another file of the name is in the vault, and not this one.
        sure && !(self.outside(named, rel).is_some() && index.named.contains_key(last(&same(named))))
    }

    /// The file a path leads to out of the vault, in the folder next to it
    /// or by its whole path on this computer.
    fn outside(&self, named: &str, rel: &str) -> Option<PathBuf> {
        if !named.starts_with('/') && !named.starts_with("../") {
            return None;
        }
        let at = lexical(&self.v.root.join(above(rel)).join(named));
        (!at.starts_with(&self.v.root) && at.is_file()).then_some(at)
    }
}

/// Where else a vault's missing files may be: in Obsidian's trash in it, a
/// file deleted while a note still showed it, then in the other vaults.
struct Lost {
    trash: HashMap<String, PathBuf>,
    others: HashMap<String, Vec<(String, PathBuf)>>,
}

impl Lost {
    fn of(v: &Vault, all: &[Vault]) -> Self {
        let mut trash: HashMap<String, (std::time::SystemTime, PathBuf)> = HashMap::new();
        for path in vault::every_file(&v.root.join(".trash")) {
            let Ok(at) = fs::metadata(&path).and_then(|m| m.modified()) else { continue };
            // The one written last, of several of a name.
            let slot = trash.entry(same(&name_of(&path))).or_insert((at, path.clone()));
            if at > slot.0 {
                *slot = (at, path);
            }
        }
        let mut others: HashMap<String, Vec<(String, PathBuf)>> = HashMap::new();
        for other in all.iter().filter(|o| o.root != v.root) {
            for rel in other.files.iter().chain(&other.texts) {
                others.entry(same(&name_of(rel))).or_default().push((name_of(&other.root), other.root.join(rel)));
            }
        }
        Lost { trash: trash.into_iter().map(|(k, (_, p))| (k, p)).collect(), others }
    }

    /// The file of a name: of two in the other vaults that are not the
    /// same, which was meant cannot be told.
    fn find(&self, name: &str) -> Option<(PathBuf, How)> {
        let name = same(name);
        if let Some(p) = self.trash.get(&name) {
            return Some((p.clone(), How::Trash));
        }
        let all = self.others.get(&name)?;
        let (vault, p) = all.first()?;
        let alike = |q: &Path| fs::metadata(q).ok().map(|m| m.len()) == fs::metadata(p).ok().map(|m| m.len()) && fs::read(q).ok() == fs::read(p).ok();
        all[1..].iter().all(|(_, q)| alike(q)).then(|| (p.clone(), How::Vault(vault.clone())))
    }
}

/// What a link names by Obsidian's reading, what is before its `#`: none
/// for a place in the note itself and for an address no file answers.
fn named(a: &Address) -> Option<String> {
    // A page or a size in an address's `?` is Onyx's and the web's.
    let path = a.written.split(if a.wiki { &['#'][..] } else { &['#', '?'][..] }).next().unwrap_or("").trim();
    (!path.is_empty() && !elsewhere(path, a.wiki)).then(|| if a.wiki { path.to_string() } else { decoded(path) })
}

/// The changes to a copied note's links: `rel` its path in the old vault,
/// `note` where it is now, `went` each file's old path and new place in the
/// index's order. What was mended is told in `mended`.
#[allow(clippy::too_many_arguments)]
fn relinked(text: &str, rel: &str, note: &Path, index: &Index, went: &[(String, PathBuf)], here: &Here, missing: &Missing, mended: &mut Vec<Mend>) -> Vec<(std::ops::Range<usize>, String)> {
    readdressed(text, &mut |a: Address| {
        let named = named(&a)?;
        let mut mend = |how: How| mended.push(Mend { note: note.to_path_buf(), line: text[..a.at].matches('\n').count() + 1, name: last(&named).to_string(), how });
        let to = match index.dest(&named, rel) {
            Some(i) => {
                if let Some(how) = missing.came.get(&i) {
                    mend(how.clone());
                }
                i
            }
            None if !missing.is(&a, &named, rel, index) => return None,
            None => match index.by_name(&named, rel) {
                Some(i) => {
                    mend(missing.came.get(&i).cloned().unwrap_or(How::Moved));
                    i
                }
                // The vault it goes into has the file it names.
                None if here.opens(note, &named, a.wiki).is_some() => return None,
                None if a.stays => return None,
                None => {
                    mend(How::Gone);
                    return Some(New::gone(last(&named).to_string()));
                }
            },
        };
        let to = &went[to].1;
        let dir = note.parent().unwrap_or(here.root);
        let by_name = a.wiki && !named.contains('/');
        let leads = if by_name { here.finds(note, &named, to) } else { here.opens(note, &named, a.wiki).as_deref() == Some(to.as_path()) };
        let as_said = |base: &Path| {
            let p = lexical(&base.join(named.trim_start_matches('/')));
            p == *to || a.wiki && is_note(to) && to.with_extension("") == p
        };
        // A bare name in a wikilink is a name; any other is a path, and
        // has to be a true one to lead there in another app.
        if leads && (by_name || as_said(dir) || as_said(here.root)) {
            return None;
        }
        address(&a, &named, note, to, here)
    })
}

/// A link to `to` as the note `note` writes it: none where it is so already.
fn address(a: &Address, named: &str, note: &Path, to: &Path, here: &Here) -> Option<New> {
    let cut = a.written.find(if a.wiki { &['#'][..] } else { &['#', '?'][..] }).unwrap_or(a.written.len());
    let (path, tail) = a.written.split_at(cut);
    let path = path.trim();
    let written = if a.wiki {
        // A note's extension is left out where it was.
        let short = is_note(to) && !is_note(Path::new(named));
        let full = to.strip_prefix(here.root).unwrap_or(to);
        let full = if short { full.with_extension("") } else { full.to_path_buf() };
        let name = name_of(&full);
        if here.finds(note, &name, to) {
            name
        } else if !named.contains('/') && a.named {
            // The words it showed stay its words.
            return Some(New::to(format!("{}{tail}|{}", slashed(&full), a.written.trim())));
        } else {
            slashed(&full)
        }
    } else if a.angled {
        path_from(note, to, |p| p.to_string())
    } else {
        path_from(note, to, encoded)
    };
    (written != path).then(|| New::to(format!("{written}{tail}")))
}

/// An address of the web or of another app, which no file answers.
fn elsewhere(path: &str, wiki: bool) -> bool {
    if path.contains("://") {
        return true;
    }
    let scheme = path.split(':').next().filter(|s| s.len() > 1 && s.len() < path.len());
    !wiki && scheme.is_some_and(|s| s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.')))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attachments_go_where_the_vault_says() {
        use Attachments::*;
        assert_eq!(Attachments::read("/"), Plain);
        assert_eq!(Attachments::read("./"), Plain);
        assert_eq!(Attachments::read("."), Plain);
        let beside = Attachments::read("./附件");
        assert_eq!(beside.out_of(Path::new("旅行/附件")), Path::new("旅行"));
        assert_eq!(beside.out_of(Path::new("附件/maps")), Path::new("maps"));
        assert_eq!(beside.out_of(Path::new("旅行/maps")), Path::new("旅行/maps"));
        assert!(beside.holds(Path::new("a/附件")) && !beside.holds(Path::new("a")));
        let top = Attachments::read("Files/Attachments");
        assert_eq!(top, Top(vec!["files".into(), "attachments".into()]));
        assert_eq!(top.out_of(Path::new("files/Attachments/2024")), Path::new("2024"));
        assert_eq!(top.out_of(Path::new("notes/Attachments")), Path::new("notes/Attachments"));
    }

    #[test]
    fn a_link_leads_where_obsidian_takes_it() {
        let files = ["Home.md", "a/Plan.md", "a/b/Plan.md", "c/Plan.md", "a/pics/Map.PNG", "c/pics/map.png", "v1.2.md", "deep/er/Only.md", "Cafe\u{301}.md"];
        let index = Index::of(files.into_iter());
        let dest = |link: &str, from: &str| index.dest(link, from).map(|i| files[i]);
        assert_eq!(dest("home", "a/Plan.md"), Some("Home.md"));
        assert_eq!(dest("Plan", "c/x.md"), Some("c/Plan.md"), "the note's own folder first");
        assert_eq!(dest("Plan", "a/b/x.md"), Some("a/b/Plan.md"));
        assert_eq!(dest("Plan", "Home.md"), Some("a/Plan.md"), "then the shortest");
        assert_eq!(dest("b/Plan", "Home.md"), Some("a/b/Plan.md"), "a path from its middle");
        assert_eq!(dest("pics/map.png", "c/x.md"), Some("c/pics/map.png"));
        assert_eq!(dest("../c/Plan", "a/x.md"), Some("c/Plan.md"));
        assert_eq!(dest("./pics/map.png", "a/x.md"), Some("a/pics/Map.PNG"));
        assert_eq!(dest("/c/Plan", "a/x.md"), Some("c/Plan.md"));
        assert_eq!(dest("/b/Plan", "a/x.md"), None, "a path from the top is whole");
        assert_eq!(dest("v1.2", "Home.md"), Some("v1.2.md"), "a dot is not always an extension");
        assert_eq!(dest("wrong/Only", "Home.md"), None);
        assert_eq!(dest("CAFÉ", "Home.md"), Some("Cafe\u{301}.md"));
        assert_eq!(dest("gone.docx", "Home.md"), None);
    }

    #[test]
    fn the_container_obsidian_used_last() {
        let dir = tempfile::tempdir().unwrap();
        let at = |p: &str| {
            let p = dir.path().join(p);
            fs::create_dir_all(&p).unwrap();
            p
        };
        let (a, b, alone) = (at("two/A"), at("two/B"), at("docs/Alone"));
        let list = |entries: &[(&PathBuf, u64)]| serde_json::json!({ "vaults": entries.iter().enumerate().map(|(i, (p, ts))| (i.to_string(), serde_json::json!({ "path": p, "ts": ts }))).collect::<serde_json::Map<_, _>>() }).to_string();
        assert_eq!(last_used(&list(&[(&a, 3), (&b, 1), (&alone, 2)])), Some(dir.path().join("two")));
        assert_eq!(last_used(&list(&[(&a, 1), (&b, 1), (&alone, 2)])), Some(alone.clone()), "its folder holds no other of them");
        assert_eq!(last_used(&list(&[(&dir.path().join("gone"), 9), (&alone, 2)])), Some(alone));
        assert_eq!(last_used("{}"), None);
    }
}
