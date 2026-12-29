//! What the window remembers between launches: its bounds, whether the
//! sidebar was open, the vault, the note that was open and how it was
//! shown, the vaults opened before. `<home>/state/ui.json`, written when
//! any of it changes (the bounds at most every two seconds), at quit,
//! and when the window's close button closes it: on Windows and Linux
//! closing the last window ends the app without a quit's save. An
//! unreadable file means defaults, never a refusal to start.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Mutex, OnceLock};

use serde::{Deserialize, Serialize};
use onyx_core::paths;

/// The window's bounds as `window.window_bounds()` gives them, never
/// `bounds()`: on Windows `bounds()` starts under the title bar while a
/// window is opened at a place with its frame above it, so a window
/// saved by `bounds()` opened half a title bar lower at each launch.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// A vault as it was left: the notes open in it as tabs, the one that
/// showed, none for the vault's page, and the folders open in its tree.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct VaultTabs {
    pub tabs: Vec<PathBuf>,
    pub note: Option<PathBuf>,
    pub unfolded: Vec<PathBuf>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct UiState {
    pub window: Option<Rect>,
    pub sidebar_open: Option<bool>,
    /// How wide the sidebar was dragged.
    pub sidebar_w: Option<f32>,
    /// The settings' section last shown, where they open again.
    pub settings_section: Option<String>,
    /// The vault open, the notes open in it as tabs, and the one showing.
    pub vault: Option<PathBuf>,
    pub tabs: Vec<PathBuf>,
    pub note: Option<PathBuf>,
    /// What was open in each vault not showing now, for when it is shown
    /// again (`Shell::park_tabs`).
    pub vaults: BTreeMap<PathBuf, VaultTabs>,
    /// The vaults shown before, the latest first, for the vaults' lists.
    pub recent_vaults: Vec<PathBuf>,
    /// The containers chosen on this computer, each until it is closed, for
    /// the list of the vaults (`shell/home.rs`).
    pub containers: Vec<PathBuf>,
    /// Vaults someone else shared, each chosen by its own folder, which may be
    /// anywhere in iCloud Drive.
    pub guests: Vec<PathBuf>,
    /// Vaults whose loose files go to their place unasked, those where they
    /// are left where they are, and those seen with none loose
    /// (`shell/intake.rs`, `may_tidy`).
    pub files_kept: Vec<PathBuf>,
    pub files_left: Vec<PathBuf>,
    pub files_seen: Vec<PathBuf>,
    /// The folders open in the sidebar's tree, by their path; the rest
    /// are shut. Only the vault shown last has any.
    pub unfolded: Vec<PathBuf>,
    /// Whether the note's source shows beside it, and the share of the
    /// page it takes, the app's own, not a note's.
    pub source_open: Option<bool>,
    pub source_share: Option<f32>,
    /// Emaki's panel's width; whether it shows is not kept.
    pub emaki_w: Option<f32>,
    /// The folder the last PDF went to, handed to the export sheet once
    /// (`files`).
    #[serde(skip_serializing)]
    pub export_folder: Option<PathBuf>,
    /// The file browser as it was left: its view, its columns, its places
    /// (`browser.rs`); and the folders it was last used in, the latest
    /// first.
    pub browser: Option<file_browser::Kept>,
    /// How the studio's panes were left: the export sheet's choices, a long
    /// line's wrap.
    pub files: file_view::Kept,
    pub panel_recent: Vec<PathBuf>,
    /// The panel's before that browser: the folders pinned in it and its
    /// columns, handed over once.
    #[serde(skip_serializing)]
    panel_pinned: Option<Vec<PathBuf>>,
    #[serde(skip_serializing)]
    panel_cols: Option<(Option<f32>, f32, f32)>,
    /// The menu bar note's tabs (`menubar.rs`) and the one showing, the
    /// vault its tree showed last, and whether the tree stands beside the
    /// note.
    pub menu_tabs: Vec<PathBuf>,
    pub menu_note: Option<PathBuf>,
    pub menu_vault: Option<PathBuf>,
    pub menu_tree: Option<bool>,
    /// Whether notes are read and not written on an iPhone and an iPad
    /// (`Shell::reading`): every note, until it is turned off.
    pub reading: bool,
    /// Which card the sidebar has open: `notes` or `assets`.
    #[serde(default)]
    pub side_view: Option<String>,
    /// Which of the three pages of a vault an iPhone shows: `recent`, `folders`
    /// or `assets`.
    #[serde(default)]
    pub front_tab: Option<String>,
    /// How each of them shows, `list` or `grid`, by its name.
    #[serde(default)]
    pub front_views: std::collections::HashMap<String, String>,
}

fn file() -> std::path::PathBuf {
    paths::state_dir().join("ui.json")
}

/// How many vaults are remembered.
const RECENT: usize = 12;

/// The writer: one thread, the saves in the order asked. `write_atomic`
/// flushes the file to the disk, some 5 ms on an SSD, and a frame is not
/// to wait on that for a tab moved or a folder folded. What was last
/// asked is kept here too and is what `load` gives, so a state read,
/// changed and written again never misses one still on its way.
struct Writer {
    tx: Sender<(UiState, Option<Sender<()>>)>,
    last: Mutex<Option<UiState>>,
}

fn writer() -> &'static Writer {
    static WRITER: OnceLock<Writer> = OnceLock::new();
    WRITER.get_or_init(|| {
        let (tx, rx) = channel::<(UiState, Option<Sender<()>>)>();
        std::thread::Builder::new()
            .name("ui-state".into())
            .spawn(move || {
                // A save behind which newer ones wait is passed over: only
                // the newest is written, and everyone waiting hears it.
                while let Ok(first) = rx.recv() {
                    let mut newest = first;
                    let mut waiting = Vec::new();
                    while let Ok(next) = rx.try_recv() {
                        waiting.extend(newest.1.take());
                        newest = next;
                    }
                    newest.0.write();
                    for done in waiting.into_iter().chain(newest.1) {
                        let _ = done.send(());
                    }
                }
            })
            .expect("the writer's thread");
        Writer { tx, last: Mutex::new(None) }
    })
}

impl UiState {
    /// What was last asked to be written, else the file.
    pub fn load() -> Self {
        if let Some(last) = writer().last.lock().ok().and_then(|l| l.clone()) {
            return last;
        }
        Self::read()
    }

    fn read() -> Self {
        let mut read: Self = paths::read_as(&file());
        read.rehome();
        read
    }

    /// The file browser as it was left, or as the panel before it was.
    #[cfg(not(target_os = "ios"))]
    pub fn browser(&self) -> file_browser::Kept {
        self.browser.clone().unwrap_or_else(|| {
            let pinned = self.panel_pinned.iter().map(|p| (String::new(), p.iter().map(|p| p.to_string_lossy().to_string()).collect())).collect();
            file_browser::Kept { view: None, columns: self.panel_cols, places: pinned }
        })
    }

    /// The paths kept, as they are in this launch: an iPhone moves the
    /// app's own folder under it (`sys::rehome`).
    fn rehome(&mut self) {
        if !cfg!(target_os = "ios") {
            return;
        }
        let one = |p: &mut Option<PathBuf>| *p = p.take().map(crate::sys::rehome);
        let many = |ps: &mut Vec<PathBuf>| *ps = std::mem::take(ps).into_iter().map(crate::sys::rehome).collect();
        one(&mut self.vault);
        one(&mut self.note);
        many(&mut self.tabs);
        many(&mut self.recent_vaults);
        many(&mut self.unfolded);
        many(&mut self.files_kept);
        many(&mut self.files_left);
        many(&mut self.files_seen);
        self.each_vault(crate::sys::rehome);
    }

    /// Every path kept of the vaults not showing, through `f`.
    fn each_vault(&mut self, f: impl Fn(PathBuf) -> PathBuf) {
        let all = |ps: Vec<PathBuf>| ps.into_iter().map(&f).collect();
        self.vaults = std::mem::take(&mut self.vaults).into_iter().map(|(root, v)| (f(root), VaultTabs { tabs: all(v.tabs), note: v.note.map(&f), unfolded: all(v.unfolded) })).collect();
    }

    /// Files and folders renamed or moved: the vaults remembered, the
    /// folders open and what is kept of the vaults not showing follow.
    pub fn follow(&mut self, moves: &[(PathBuf, PathBuf)]) {
        let to = |p: PathBuf| onyx_core::vault::moved_path(&p, moves);
        for p in self.recent_vaults.iter_mut().chain(&mut self.guests).chain(&mut self.unfolded).chain(&mut self.files_kept).chain(&mut self.files_left).chain(&mut self.files_seen) {
            *p = to(std::mem::take(p));
        }
        self.each_vault(to);
    }

    /// A container chosen, kept for the list of the vaults.
    pub fn remember_container(&mut self, dir: PathBuf) {
        if !self.containers.contains(&dir) {
            self.containers.push(dir);
        }
    }

    /// A container closed, and another that is there to go to, the last
    /// chosen first.
    pub fn forget_container(&mut self, dir: &Path) -> Option<PathBuf> {
        self.containers.retain(|p| p != dir);
        self.containers.iter().rev().find(|p| p.is_dir()).cloned()
    }

    /// A vault gone for good: nothing is kept of it.
    pub fn forget(&mut self, root: &Path) {
        self.recent_vaults.retain(|p| !p.starts_with(root));
        self.guests.retain(|p| p != root);
        for list in [&mut self.unfolded, &mut self.files_kept, &mut self.files_left, &mut self.files_seen] {
            list.retain(|p| !p.starts_with(root));
        }
        self.vaults.retain(|p, _| !p.starts_with(root));
    }

    fn write(&self) {
        if let Ok(v) = serde_json::to_value(self) {
            let _ = paths::write_json(&file(), &v);
        }
    }

    fn hand(&self, done: Option<Sender<()>>) {
        let w = writer();
        if let Ok(mut last) = w.last.lock() {
            *last = Some(self.clone());
        }
        let _ = w.tx.send((self.clone(), done));
    }

    /// Written in its turn, with nothing waited on.
    pub fn save_later(&self) {
        self.hand(None);
    }

    /// Written before this returns, after every save asked before it:
    /// for the window's close and the app's end, which must not get
    /// ahead of the last state.
    pub fn save(&self) {
        let (tx, rx) = channel();
        self.hand(Some(tx));
        let _ = rx.recv();
    }

    /// Every save asked so far is on the disk when this returns.
    pub fn flush() {
        if let Some(last) = writer().last.lock().ok().and_then(|l| l.clone()) {
            last.save();
        }
    }

    /// A vault shown: first among the recent ones.
    pub fn remember_vault(&mut self, vault: &std::path::Path) {
        crate::shell::library::forget_vaults();
        self.recent_vaults.retain(|v| v != vault);
        self.recent_vaults.insert(0, vault.to_path_buf());
        self.recent_vaults.truncate(RECENT);
        self.vaults.retain(|v, _| self.recent_vaults.contains(v));
        self.vault = Some(vault.to_path_buf());
    }
}

#[cfg(test)]
mod tests {
    use super::{UiState, VaultTabs};

    #[test]
    fn a_first_launch_chooses_nothing() {
        assert_eq!(UiState::default().source_open, None);
    }

    #[test]
    fn a_vault_renamed_keeps_what_was_open_in_it() {
        let path = std::path::PathBuf::from;
        let mut ui = UiState::default();
        ui.vaults.insert(path("/v/a"), VaultTabs { tabs: vec![path("/v/a/x/n.md")], note: Some(path("/v/a/x/n.md")), unfolded: vec![path("/v/a/x")] });
        ui.follow(&[(path("/v/a"), path("/v/b"))]);
        let kept = ui.vaults.get(&path("/v/b")).expect("the vault under its new name");
        assert_eq!(kept.tabs, [path("/v/b/x/n.md")]);
        assert_eq!(kept.note, Some(path("/v/b/x/n.md")));
        assert_eq!(kept.unfolded, [path("/v/b/x")]);
        ui.forget(&path("/v/b"));
        assert!(ui.vaults.is_empty());
    }

    #[test]
    fn a_file_from_before_the_source_pane_still_reads() {
        // The modes, the three widths and the full width the person chose
        // are gone, and so is the list of notes `wide` once was.
        let old = r#"{"tabs":["/v/a.md"],"note":"/v/a.md","mode":"reading","page_width":"wide","wide":["/v/a.md"],"full_width":true}"#;
        let ui: UiState = serde_json::from_str(old).expect("the file reads");
        assert_eq!(ui.tabs.len(), 1);
        assert_eq!(ui.source_open, None);
    }

    #[test]
    fn a_container_closed_gives_way_to_another_that_is_there() {
        let here = std::env::temp_dir();
        let gone = here.join("onyx-no-such-container");
        let mut ui = UiState::default();
        for dir in [&here, &gone, &here] {
            ui.remember_container(dir.clone());
        }
        assert_eq!(ui.containers, [here.clone(), gone.clone()]);
        ui.remember_container(here.join("..").join("onyx-other"));
        assert_eq!(ui.forget_container(&here.join("..").join("onyx-other")), Some(here.clone()), "one that is not there is passed by");
        assert_eq!(ui.forget_container(&here), None);
        assert_eq!(ui.containers, [gone]);
    }
}
