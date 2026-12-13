//! A folder as the file panel shows it (`panel.rs` in the window): what is
//! in it, folders and files, each with its size and when it was last
//! changed, and what the panel does there: a folder made, a thing copied
//! in. Emaki's, without its remote computers.

use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

/// One thing in a folder.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub name: String,
    pub dir: bool,
    /// When it was last changed, in seconds since 1970; none unknown.
    pub modified: Option<i64>,
    /// How many bytes a file holds; none for a folder, or unknown.
    pub size: Option<u64>,
}

/// A folder read: where it is, the home, and what it holds, by name.
#[derive(Clone, Debug, Default)]
pub struct Listing {
    pub path: String,
    pub home: String,
    pub entries: Vec<Entry>,
}

/// The most of a folder read: past it a folder is not where anything is
/// looked for by eye, and the list stays quick.
pub const MOST: usize = 3000;

/// A folder of this computer, its home for an empty path.
pub fn list(path: &str) -> Result<Listing, String> {
    let home = crate::paths::home().to_string_lossy().to_string();
    let at = if path.is_empty() || path == "~" { home.clone() } else { path.to_string() };
    let read = std::fs::read_dir(&at).map_err(|e| e.to_string())?;
    let mut entries = Vec::new();
    for e in read.flatten().filter(|e| !marked_hidden(e)).take(MOST) {
        let name = e.file_name().to_string_lossy().to_string();
        // A link is what it points at; one pointing at nothing is a file.
        let meta = std::fs::metadata(e.path()).or_else(|_| e.metadata());
        let (dir, modified, size) = match &meta {
            Ok(m) => (m.is_dir(), m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_secs() as i64), (!m.is_dir()).then(|| m.len())),
            Err(_) => (false, None, None),
        };
        entries.push(Entry { name, dir, modified, size });
    }
    sort(&mut entries);
    Ok(Listing { path: at, home, entries })
}

/// Make a folder named `name` in `path`: its path, as `list` names it.
pub fn make_folder(path: &str, name: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() || name == "." || name == ".." || name.contains('/') || (cfg!(windows) && name.contains('\\')) {
        return Err(format!("{name:?} cannot be a folder's name"));
    }
    let to = Path::new(path).join(name);
    std::fs::create_dir(&to).map_err(|e| e.to_string())?;
    Ok(to.to_string_lossy().to_string())
}

/// The parent of a folder as `list` names it; none at the top.
pub fn parent(path: &str) -> Option<String> {
    let p = Path::new(path);
    p.parent().map(|q| q.to_string_lossy().to_string()).filter(|q| !q.is_empty() && q != path)
}

/// A name in `dir` for a copy of `from` that takes no other's place: its
/// own name when that is free, else "name copy.ext", then "name copy
/// 2.ext", as the Finder names them.
pub fn copy_name(from: &Path, dir: &Path) -> PathBuf {
    let name = from.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| "copy".into());
    if !dir.join(&name).exists() {
        return dir.join(name);
    }
    // A folder's name is not cut at a dot; a file's last dot starts its kind.
    let (stem, ext) = match name.rfind('.').filter(|at| *at > 0 && !from.is_dir()) {
        Some(at) => (name[..at].to_string(), name[at..].to_string()),
        None => (name.clone(), String::new()),
    };
    (1..).map(|n| dir.join(if n == 1 { format!("{stem} copy{ext}") } else { format!("{stem} copy {n}{ext}") })).find(|p| !p.exists()).unwrap_or_else(|| dir.join(name))
}

/// Copy a file, or a folder with all it holds, into `dir` under a name
/// that is free there (`copy_name`), and say where it went. A folder is
/// not copied into itself, and nothing already there is written over.
pub fn copy_into(from: &Path, dir: &Path) -> Result<PathBuf, String> {
    fn tree(from: &Path, to: &Path) -> std::io::Result<()> {
        let kind = std::fs::symlink_metadata(from)?.file_type();
        if kind.is_dir() {
            std::fs::create_dir(to)?;
            for entry in std::fs::read_dir(from)? {
                let entry = entry?;
                tree(&entry.path(), &to.join(entry.file_name()))?;
            }
            Ok(())
        } else if kind.is_symlink() {
            // A link is copied as what it points at, when that is a file.
            std::fs::copy(from, to).map(|_| ()).or(Ok(()))
        } else {
            std::fs::copy(from, to).map(|_| ())
        }
    }
    if !from.exists() {
        return Err("it is no longer there".to_string());
    }
    if from.is_dir() && dir.starts_with(from) {
        return Err("a folder cannot be copied into itself".to_string());
    }
    let to = copy_name(from, dir);
    if to.exists() {
        return Err("there is no free name for it".to_string());
    }
    tree(from, &to).map_err(|e| e.to_string())?;
    Ok(to)
}

/// The paths that are under none of the others: a folder chosen takes
/// what is in it along.
pub fn tops_of(paths: &[PathBuf]) -> Vec<PathBuf> {
    paths.iter().filter(|p| !paths.iter().any(|other| other != *p && p.starts_with(other))).cloned().collect()
}

/// What no list of a folder's files shows, the opening panel's or the
/// files panel's, whatever ⌘⇧. says: `.git`, and what a system writes in
/// folders for itself. A Mac's: Finder's notes and localized names, a
/// folder's custom icon, a non-Mac disk's `._` twins, a drive's index,
/// change log, trash, versions, icon and Time Machine mark, the home's
/// Trash and text encoding. Windows' (any case): a folder's look, the
/// thumbnail caches, the recycle bin, a drive's restore points, the
/// memory files, the user's settings. Linux's: a disk check's finds, a
/// drive's trash, KDE's folder look.
pub fn left_out(name: &str) -> bool {
    const NAMES: &[&str] = &[
        ".git",
        ".DS_Store",
        ".localized",
        "Icon\r",
        ".Spotlight-V100",
        ".fseventsd",
        ".Trashes",
        ".TemporaryItems",
        ".DocumentRevisions-V100",
        ".VolumeIcon.icns",
        ".apdisk",
        ".com.apple.timemachine.donotpresent",
        ".Trash",
        ".CFUserTextEncoding",
        "lost+found",
        ".directory",
    ];
    const WINDOWS: &[&str] = &["desktop.ini", "thumbs.db", "ehthumbs.db", "$recycle.bin", "system volume information", "pagefile.sys", "hiberfil.sys", "swapfile.sys"];
    if NAMES.contains(&name) || name.starts_with("._") {
        return true;
    }
    let low = name.to_ascii_lowercase();
    WINDOWS.contains(&low.as_str()) || low.starts_with("ntuser.dat") || name.strip_prefix(".Trash-").is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// The system marks it hidden: Finder's flag (`chflags hidden`, which what
/// was copied from Windows with its hidden mark carries), Windows' hidden
/// attribute. A folder's list never has it, as Finder and Explorer leave
/// it out.
fn marked_hidden(e: &std::fs::DirEntry) -> bool {
    #[cfg(target_os = "macos")]
    {
        use std::os::macos::fs::MetadataExt;
        const UF_HIDDEN: u32 = 0x8000;
        e.metadata().is_ok_and(|m| m.st_flags() & UF_HIDDEN != 0)
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_HIDDEN: u32 = 0x2;
        e.metadata().is_ok_and(|m| m.file_attributes() & FILE_ATTRIBUTE_HIDDEN != 0)
    }
    #[cfg(not(any(target_os = "macos", windows)))]
    {
        let _ = e;
        false
    }
}

/// In the files panel's order: the folders first, then the files, each
/// by name as a person reads it (`natural_key`).
fn sort(entries: &mut [Entry]) {
    entries.sort_by_cached_key(|e| (!e.dir, natural_key(&e.name), e.name.clone()));
}

/// A name in pieces that order as a person reads it, the case aside: a
/// run of digits by its number, so "file-2" is before "file-10", and a
/// number before letters, as a Mac's Finder orders them. 
pub fn natural_key(name: &str) -> Vec<(bool, u64, String)> {
    let mut out: Vec<(bool, u64, String)> = Vec::new();
    for c in name.chars() {
        let digit = c.is_ascii_digit();
        match out.last_mut() {
            Some(last) if last.0 != digit => {}
            Some(last) => {
                if digit {
                    last.1 = last.1.saturating_mul(10).saturating_add(c.to_digit(10).unwrap_or(0) as u64);
                } else {
                    last.2.extend(c.to_lowercase());
                }
                continue;
            }
            None => {}
        }
        out.push(if digit { (false, c.to_digit(10).unwrap_or(0) as u64, String::new()) } else { (true, 0, c.to_lowercase().collect()) });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_system_writes_for_itself_is_left_out() {
        for n in [".git", ".DS_Store", ".localized", "Icon\r", "._photo.jpg", ".Trash", "Desktop.ini", "Thumbs.db", "$RECYCLE.BIN", "NTUSER.DAT", ".Trash-1000", "lost+found"] {
            assert!(left_out(n), "{n:?}");
        }
        for n in ["Icon", ".gitignore", ".config", ".Trash-me", "desktop.ini.md", "notes.md"] {
            assert!(!left_out(n), "{n:?}");
        }
    }

    #[test]
    fn names_order_as_a_person_reads_them() {
        let mut names = vec!["file-10.txt", "File-2.txt", "file-1.txt", "2024", "alpha", "file-02b"];
        names.sort_by_cached_key(|n| (natural_key(n), n.to_string()));
        assert_eq!(names, vec!["2024", "alpha", "file-1.txt", "File-2.txt", "file-02b", "file-10.txt"]);
    }

    #[test]
    fn a_folder_is_read_made_and_copied_into() {
        let dir = tempfile::tempdir().unwrap();
        let at = dir.path().to_string_lossy().to_string();
        std::fs::create_dir_all(dir.path().join("Beta/in")).unwrap();
        std::fs::write(dir.path().join("alpha.txt"), "x").unwrap();
        // What Finder hides is not listed.
        #[cfg(target_os = "macos")]
        {
            std::fs::write(dir.path().join("desktop.ini"), "x").unwrap();
            assert!(crate::process::command("chflags").arg("hidden").arg(dir.path().join("desktop.ini")).status().unwrap().success());
        }
        let made = make_folder(&at, "gamma").unwrap();
        assert!(make_folder(&at, "a/b").is_err() && make_folder(&at, "gamma").is_err());
        let l = list(&at).unwrap();
        let names: Vec<(&str, bool)> = l.entries.iter().map(|e| (e.name.as_str(), e.dir)).collect();
        assert_eq!(names, vec![("Beta", true), ("gamma", true), ("alpha.txt", false)]);
        assert_eq!((l.entries[0].size, l.entries[2].size), (None, Some(1)));
        assert_eq!(parent(&made).as_deref(), Some(at.as_str()));
        // A copy beside itself takes the next name, a folder comes whole,
        // and never into itself.
        let file = dir.path().join("alpha.txt");
        assert!(copy_into(&file, dir.path()).unwrap().ends_with("alpha copy.txt"));
        assert!(copy_into(&file, dir.path()).unwrap().ends_with("alpha copy 2.txt"));
        assert!(copy_into(&dir.path().join("Beta"), Path::new(&made)).unwrap().join("in").is_dir());
        assert!(copy_into(&dir.path().join("Beta"), &dir.path().join("Beta/in")).is_err());
    }
}
