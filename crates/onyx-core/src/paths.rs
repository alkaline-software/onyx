//! Where Onyx keeps its files: one folder, `~/.alkaline/onyx`, in the
//! folder each of the studio's apps keeps its own in, which `ONYX_HOME`
//! overrides (the tests and a probe copy use it, so neither touches the
//! person's own). A folder from before the move, `~/.onyx`, is moved
//! there whole at the first launch (`settle`). On an iPhone and an iPad it is
//! `Library/Application Support/Onyx` in the app's own container, the one
//! place there an app may make a folder that is backed up and that Files
//! does not show.
//!
//! Every write is a temp file and a rename, so a reader sees the old file
//! or the new one and never half of one.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde_json::Value;

pub fn home() -> PathBuf {
    dirs::home_dir().unwrap_or_else(|| PathBuf::from("/"))
}

/// iCloud Drive's folder on this machine, when iCloud Drive is set up:
/// a vault made in it is synced by the system, with no account of
/// Onyx's own. On a Mac it is `~/Library/Mobile Documents/com~apple~CloudDocs`,
/// on Windows the folder iCloud for Windows keeps; Linux has none.
pub fn icloud_drive() -> Option<PathBuf> {
    let dir = if cfg!(target_os = "macos") {
        home().join("Library/Mobile Documents/com~apple~CloudDocs")
    } else if cfg!(target_os = "windows") {
        home().join("iCloudDrive")
    } else {
        return None;
    };
    dir.is_dir().then_some(dir)
}

/// An app's own folder in iCloud by the name of its iCloud container,
/// where the app has one on this Mac. The Finder shows it in iCloud Drive
/// under the app's name, beside the folders that are there, though on the
/// disk it is beside iCloud Drive and not in it.
pub fn icloud_library(container: &str) -> Option<PathBuf> {
    if !cfg!(target_os = "macos") {
        return None;
    }
    let dir = home().join("Library/Mobile Documents").join(container).join("Documents");
    dir.is_dir().then_some(dir)
}

/// Onyx's and Obsidian's, for `icloud_library`.
pub const ONYX_LIBRARY: &str = "iCloud~com~alkalinesoftware~onyx";
pub const OBSIDIAN_LIBRARY: &str = "iCloud~md~obsidian";

/// The person's documents folder, where a vault goes when no other
/// place is chosen; the home folder when the system names none.
pub fn documents() -> PathBuf {
    dirs::document_dir().unwrap_or_else(home)
}

/// A path a probe hands in a variable (`ONYX_HOME`, `ONYX_VAULT`), with
/// `~/` at its start the home folder: on an iPhone and an iPad the app's
/// own container, whose path a script on the Mac does not know.
pub fn from_env(name: &str) -> Option<PathBuf> {
    let v = std::env::var_os(name).filter(|v| !v.is_empty())?;
    Some(match v.to_str().and_then(|s| s.strip_prefix("~/")) {
        Some(rest) => home().join(rest),
        None => PathBuf::from(v),
    })
}

/// The studio's folder in the home folder, where each of its apps keeps
/// a folder of its own.
pub fn studio() -> PathBuf {
    home().join(".alkaline")
}

/// The data folder. `ONYX_HOME` overrides (tests and probes use it).
/// It is `~/.alkaline/onyx`; a folder from before the move, `~/.onyx`,
/// is moved there whole at the first launch with no other copy running
/// (`settle`, `other_copy_running`). The move is
/// looked for once a run, not at every call: every path the app names
/// starts here. On an iPhone and an iPad it is the app's own folder, and
/// nothing moves.
pub fn root() -> PathBuf {
    if let Some(p) = from_env("ONYX_HOME") {
        return p;
    }
    if cfg!(target_os = "ios") {
        return home().join("Library/Application Support/Onyx");
    }
    static ROOT: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    ROOT.get_or_init(|| {
        let (new, old) = (studio().join("onyx"), legacy_roots());
        // Another copy is asked of only when there is a folder to move:
        // `pgrep` is a process of its own, 27 ms at a fresh install's launch.
        if !new.exists() {
            if let Some(from) = old.iter().find(|p| p.is_dir()) {
                if other_copy_running() {
                    return from.clone();
                }
            }
        }
        settle(&new, &old)
    })
    .clone()
}

/// Whether a copy of Onyx other than this process runs now: the
/// installed app beside a dev build. It works in the folder from before
/// and opens its files there by name, so the move waits for a launch with
/// none, and this run uses the folder from before too: moved under it,
/// that copy would make an empty folder at the old place and write there.
/// A Mac's `pgrep` leaves out its own ancestors unless asked (`-a`, which
/// on Linux means something else). Off Unix none is known.
fn other_copy_running() -> bool {
    if !cfg!(unix) {
        return false;
    }
    let args: &[&str] = if cfg!(target_os = "macos") { &["-a", "-i", "-x", "Onyx"] } else { &["-i", "-x", "Onyx"] };
    let Ok(out) = crate::process::command("pgrep").args(args).output() else { return false };
    let own = std::process::id();
    String::from_utf8_lossy(&out.stdout).lines().filter_map(|l| l.split_whitespace().next()?.parse::<u32>().ok()).any(|pid| pid != own)
}

/// Where the data is: `new`, moved there from the first of `old` that is
/// a folder when `new` is not there yet. The move is a rename, whole, so
/// the data is never half in each; nothing is copied. A move that fails
/// leaves the data where it was and that folder is used, so nothing goes
/// missing; another copy of the app that moved it first is no failure.
pub fn settle(new: &Path, old: &[PathBuf]) -> PathBuf {
    if new.exists() {
        return new.to_path_buf();
    }
    let Some(from) = old.iter().find(|p| p.is_dir()) else {
        return new.to_path_buf();
    };
    if let Some(parent) = new.parent() {
        let _ = fs::create_dir_all(parent);
    }
    match fs::rename(from, new) {
        Ok(()) => new.to_path_buf(),
        Err(_) if new.exists() => new.to_path_buf(),
        Err(_) => from.clone(),
    }
}

/// Where the data lived before the move: `~/.onyx`. Only for the move
/// and for paths written then (`relocate_legacy`), never for reading or
/// writing. None on an iPhone and an iPad, whose folder never moved.
pub fn legacy_roots() -> Vec<PathBuf> {
    if cfg!(target_os = "ios") {
        return Vec::new();
    }
    vec![home().join(".onyx")]
}

/// A path recorded under the data folder from before the move (the
/// person's picture in the settings), pointed at where the file is now.
/// Anything else comes back unchanged.
pub fn relocate_legacy(path: &str) -> String {
    for old in legacy_roots() {
        if let Ok(rest) = Path::new(path).strip_prefix(&old) {
            let moved = root().join(rest);
            if !Path::new(path).exists() && moved.exists() {
                return moved.to_string_lossy().to_string();
            }
        }
    }
    path.to_string()
}

pub fn config_file() -> PathBuf {
    root().join("config.json")
}

/// What the window and the core remember between launches.
pub fn state_dir() -> PathBuf {
    root().join("state")
}

/// What can be thrown away and fetched again: downloads.
pub fn cache_dir() -> PathBuf {
    root().join("cache")
}

pub fn ensure_dirs() -> std::io::Result<()> {
    for dir in [root(), state_dir(), cache_dir()] {
        fs::create_dir_all(dir)?;
    }
    Ok(())
}

pub fn read_json(path: &Path) -> Option<Value> {
    serde_json::from_str(&fs::read_to_string(path).ok()?).ok()
}

/// What a file of settings or of state holds, written by this version or
/// another. A value this one cannot take is left at its default by itself:
/// with the whole file dropped for one, an update that changes the shape of
/// a value would put back everything else a person has chosen.
pub fn read_as<T: serde::Serialize + serde::de::DeserializeOwned + Default>(path: &Path) -> T {
    read_json(path).map(taken).unwrap_or_default()
}

fn taken<T: serde::Serialize + serde::de::DeserializeOwned + Default>(v: Value) -> T {
    if let Ok(whole) = serde_json::from_value(v.clone()) {
        return whole;
    }
    // Each value of `from` put into `all` at `at`, whole where it can be
    // read, else what is in it one by one.
    fn lay(all: &mut Value, at: &str, from: &Value, reads: &dyn Fn(&Value) -> bool) {
        let Value::Object(from) = from else { return };
        for (key, value) in from {
            let Some(Value::Object(here)) = all.pointer_mut(at) else { return };
            let was = here.insert(key.clone(), value.clone());
            if reads(all) {
                continue;
            }
            let Some(Value::Object(here)) = all.pointer_mut(at) else { return };
            match was {
                Some(was) => here.insert(key.clone(), was),
                None => here.remove(key),
            };
            lay(all, &format!("{at}/{}", key.replace('~', "~0").replace('/', "~1")), value, reads);
        }
    }
    let Ok(mut all) = serde_json::to_value(T::default()) else { return T::default() };
    lay(&mut all, "", &v, &|v| serde_json::from_value::<T>(v.clone()).is_ok());
    serde_json::from_value(all).unwrap_or_default()
}

pub fn write_json(path: &Path, data: &Value) -> std::io::Result<()> {
    let mut text = serde_json::to_string_pretty(data)?;
    text.push('\n');
    write_atomic(path, text.as_bytes())
}

/// Write through a sibling temp file and a rename.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    replace(path, bytes, |fh| {
        fh.sync_all().ok();
    })
}

/// The same for one of many files written in a row: the disk is told to keep
/// the words before the name that leads to them, and is not waited for until it
/// has. A cut of the power leaves the old file or the new one whole, as ever; it
/// is `sync_all` of the last one, once, that has them all down for good.
pub fn write_in_order(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    replace(path, bytes, |fh| {
        #[cfg(any(target_os = "macos", target_os = "ios"))]
        {
            use std::os::fd::AsRawFd as _;
            // SAFETY: the file is open for as long as the call. A disk that
            // knows no such order says so.
            if unsafe { libc::fcntl(fh.as_raw_fd(), libc::F_BARRIERFSYNC) } == 0 {
                return;
            }
        }
        fh.sync_all().ok();
    })
}

fn replace(path: &Path, bytes: &[u8], down: impl FnOnce(&fs::File)) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let name = path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "file".into());
    let tmp = path.with_file_name(format!("{name}.tmp{}", std::process::id()));
    let result = (|| {
        let mut fh = fs::File::create(&tmp)?;
        fh.write_all(bytes)?;
        down(&fh);
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("onyx-settle-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn settle_moves_the_old_folder_whole() {
        let dir = scratch("move");
        let (new, old) = (dir.join("studio/onyx"), dir.join(".onyx"));
        fs::create_dir_all(old.join("state")).unwrap();
        fs::write(old.join("state/ui.json"), "{}").unwrap();
        assert_eq!(settle(&new, &[old.clone()]), new);
        assert_eq!(fs::read_to_string(new.join("state/ui.json")).unwrap(), "{}");
        assert!(!old.exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn settle_keeps_a_new_folder_and_leaves_the_old() {
        let dir = scratch("keep");
        let (new, old) = (dir.join("studio/onyx"), dir.join(".onyx"));
        fs::create_dir_all(&new).unwrap();
        fs::create_dir_all(&old).unwrap();
        fs::write(old.join("config.json"), "{}").unwrap();
        assert_eq!(settle(&new, &[old.clone()]), new);
        assert!(old.join("config.json").exists());
        assert!(!new.join("config.json").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn settle_with_nothing_to_move_is_the_new_folder() {
        let dir = scratch("none");
        let new = dir.join("studio/onyx");
        assert_eq!(settle(&new, &[dir.join(".onyx")]), new);
        assert!(!new.exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn settle_uses_the_old_folder_when_the_move_fails() {
        let dir = scratch("fail");
        // The studio's folder is a file, so nothing can be made in it.
        fs::write(dir.join("studio"), "").unwrap();
        let (new, old) = (dir.join("studio/onyx"), dir.join(".onyx"));
        fs::create_dir_all(&old).unwrap();
        fs::write(old.join("config.json"), "{}").unwrap();
        assert_eq!(settle(&new, &[old.clone()]), old);
        assert!(old.join("config.json").exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
