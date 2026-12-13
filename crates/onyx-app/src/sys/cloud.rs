//! iCloud Drive as the Finder shows it, for the file panel: the person's
//! own files in it, which on the disk is a folder of an odd name, and
//! beside them what an app keeps there, which on the disk is apart, under
//! a name of the app's making (`iCloud~md~obsidian/Documents`). Which apps'
//! are shown and what each is called is the system's to say. Emaki's.

use onyx_core::paths;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    paths::home().join("Library/Mobile Documents")
}

/// Where the person's own files in it are, on a Mac that has it.
pub fn drive() -> Option<String> {
    if !cfg!(target_os = "macos") {
        return None;
    }
    paths::icloud_drive().map(|d| d.to_string_lossy().to_string())
}

/// Whether this folder is iCloud Drive itself.
pub fn is_drive(path: &str) -> bool {
    cfg!(target_os = "macos") && Path::new(path) == root().join("com~apple~CloudDocs")
}

/// The folder iCloud keeps for an app, when `path` is what an app has in
/// iCloud Drive.
fn app_of(path: &str) -> Option<PathBuf> {
    let path = Path::new(path);
    let app = path.parent().filter(|_| cfg!(target_os = "macos") && path.file_name().is_some_and(|n| n == "Documents"))?;
    (app.parent() == Some(root().as_path())).then(|| app.to_path_buf())
}

pub fn is_app(path: &str) -> bool {
    app_of(path).is_some()
}

/// The app's name for what it has there. Kept, since the panel asks for
/// every row at every frame.
pub fn app_title(path: &str) -> Option<String> {
    static TITLES: std::sync::Mutex<std::collections::BTreeMap<String, Option<String>>> = std::sync::Mutex::new(std::collections::BTreeMap::new());
    let app = app_of(path)?;
    TITLES.lock().unwrap_or_else(|e| e.into_inner()).entry(path.to_string()).or_insert_with(|| seen(&app).map(|(name, _)| name)).clone()
}

/// What the apps have there that the Finder shows. Asks the disk.
pub fn apps() -> Vec<String> {
    let Some(all) = drive().and_then(|_| std::fs::read_dir(root()).ok()) else { return Vec::new() };
    all.flatten()
        .map(|e| e.path().join("Documents"))
        .filter(|at| at.is_dir() && at.parent().and_then(seen).is_some_and(|(_, hidden)| !hidden))
        .map(|at| at.to_string_lossy().to_string())
        .collect()
}

/// What the system calls an app's folder, and whether it hides it.
#[cfg(target_os = "macos")]
fn seen(app: &Path) -> Option<(String, bool)> {
    use objc2_foundation::{NSArray, NSNumber, NSString, NSURLIsHiddenKey, NSURLLocalizedNameKey, NSURL};
    let url = NSURL::fileURLWithPath(&NSString::from_str(&app.to_string_lossy()));
    // SAFETY: two of Foundation's own constants.
    let (name, hidden) = unsafe { (NSURLLocalizedNameKey, NSURLIsHiddenKey) };
    let said = url.resourceValuesForKeys_error(&NSArray::from_slice(&[name, hidden])).ok()?;
    let title = said.objectForKey(name)?.downcast::<NSString>().ok()?.to_string();
    Some((title, said.objectForKey(hidden).and_then(|v| v.downcast::<NSNumber>().ok()).is_none_or(|n| n.as_bool())))
}
#[cfg(not(target_os = "macos"))]
fn seen(_: &Path) -> Option<(String, bool)> {
    None
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    #[test]
    fn an_apps_folder_is_told_by_where_it_is() {
        let at = |p: &str| super::root().join(p).to_string_lossy().to_string();
        assert!(super::is_app(&at("iCloud~com~x~y/Documents")));
        assert!(!super::is_app(&at("iCloud~com~x~y/Documents/Notes")));
        assert!(!super::is_app(&at("com~apple~CloudDocs")));
        assert!(super::is_drive(&at("com~apple~CloudDocs")));
        assert!(!super::is_app("/Users/me/Documents"));
    }
}
