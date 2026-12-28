//! What the system does for a folder several devices write, on a Mac, an
//! iPhone and an iPad: a file read and written with nothing else at it
//! (`NSFileCoordinator`), what iCloud and other programs do to a vault heard
//! as they do it (`NSFilePresenter`), the versions of a file iCloud put aside
//! where two devices wrote at once (`NSFileVersion`), and whose a folder is
//! where it is shared. What is done about any of it is decided elsewhere
//! (`file_core::together`, `shell/together.rs`), so it is tested without
//! iCloud.

use std::path::{Path, PathBuf};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

use block2::Block;
use file_core::together::{Aside, Cloud};
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{define_class, msg_send, AllocAnyThread, DefinedClass};
use objc2_foundation::{NSError, NSFileCoordinator, NSFileCoordinatorReadingOptions, NSFileCoordinatorWritingOptions, NSFilePresenter, NSFileVersion, NSNumber, NSOperationQueue, NSPersonNameComponents, NSString, NSURL};

/// How long a write waits for whoever has the file. What has it that long (a
/// download, a program that hangs) is not waited for on the window's thread.
const WAIT: Duration = Duration::from_millis(1200);

fn url_of(path: &Path) -> Retained<NSURL> {
    NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()))
}

fn path_of(url: &NSURL) -> Option<PathBuf> {
    url.path().map(|p| PathBuf::from(p.to_string()))
}

/// A path as the system's listeners give it: `/private/var` is `/var` there,
/// one folder by two names.
fn plain(path: &Path) -> &Path {
    path.strip_prefix("/private").ok().filter(|p| ["var", "tmp", "etc"].iter().any(|d| p.starts_with(d))).and_then(|_| path.to_str()?.strip_prefix("/private").map(Path::new)).unwrap_or(path)
}

/// A path the system gave, told as `root` is: in it, or beside it.
pub fn as_told(root: &Path, at: PathBuf) -> PathBuf {
    if let Ok(rest) = plain(&at).strip_prefix(plain(root)) {
        return if rest.as_os_str().is_empty() { root.to_path_buf() } else { root.join(rest) };
    }
    match (root.parent(), plain(&at).parent(), at.file_name()) {
        (Some(over), Some(of), Some(name)) if plain(over) == of => over.join(name),
        _ => at,
    }
}

fn same(a: &Path, b: &Path) -> bool {
    plain(a) == plain(b) || a.canonicalize().ok().zip(b.canonicalize().ok()).is_some_and(|(a, b)| a == b)
}

// -- a file with nothing else at it ----------------------------------------------

/// One that is called off from another thread than the one it waits on.
struct Off(Retained<NSFileCoordinator>);
// SAFETY: `cancel` may be sent from any thread (NSFileCoordinator.h), and nothing else is sent from the other.
unsafe impl Send for Off {}

impl Off {
    fn cancel(self) {
        self.0.cancel();
    }
}

/// `does` once every other coordinated reader and writer of the file is done
/// with it, and none begins before it is over: iCloud's own among them, and
/// another copy of Onyx. True where it ran; not where the file was not to be
/// had within `WAIT`, or has gone elsewhere meanwhile.
pub fn alone(file: &Path, does: &mut dyn FnMut()) -> bool {
    let coordinator = NSFileCoordinator::initWithFilePresenter(NSFileCoordinator::alloc(), None);
    let (done, over) = mpsc::channel::<()>();
    let off = Off(coordinator.clone());
    let watch = std::thread::Builder::new().name("file wait".into()).spawn(move || {
        if let Err(mpsc::RecvTimeoutError::Timeout) = over.recv_timeout(WAIT) {
            off.cancel();
        }
    });
    let ran = std::cell::Cell::new(false);
    let does = std::cell::RefCell::new(does);
    let turn = |at: std::ptr::NonNull<NSURL>| {
        // No longer waiting, so not to be called off: that would wait for this in turn.
        let _ = done.send(());
        // SAFETY: the coordinator's own URL, for the length of the call.
        if path_of(unsafe { at.as_ref() }).is_some_and(|at| same(&at, file) || !at.exists() && at.file_name() == file.file_name()) {
            (does.borrow_mut())();
            ran.set(true);
        }
    };
    let mut why: Option<Retained<NSError>> = None;
    // The block is run before the call returns, or never.
    let turn = block2::StackBlock::new(turn);
    coordinator.coordinateWritingItemAtURL_options_error_byAccessor(&url_of(file), NSFileCoordinatorWritingOptions::empty(), Some(&mut why), &turn);
    let _ = done.send(());
    drop(watch);
    if let Some(why) = why.filter(|_| crate::trace::on()) {
        eprintln!("trace alone {}: {}", file.display(), why.localizedDescription());
    }
    ran.get()
}

/// A file or a version of one brought to this device, waited for as long as
/// the network takes: never on the window's thread.
fn bring_whole(url: &NSURL) -> bool {
    let coordinator = NSFileCoordinator::initWithFilePresenter(NSFileCoordinator::alloc(), None);
    let ran = std::cell::Cell::new(false);
    let block = block2::StackBlock::new(|_: std::ptr::NonNull<NSURL>| ran.set(true));
    coordinator.coordinateReadingItemAtURL_options_error_byAccessor(url, NSFileCoordinatorReadingOptions::WithoutChanges, None, &block);
    ran.get()
}

// -- the versions put aside --------------------------------------------------------

fn versions(file: &Path) -> Vec<Retained<NSFileVersion>> {
    NSFileVersion::unresolvedConflictVersionsOfItemAtURL(&url_of(file)).map(|all| all.to_vec()).unwrap_or_default()
}

/// A version by where the system keeps it, which is its own.
fn id_of(version: &NSFileVersion) -> String {
    path_of(&version.URL()).map(|p| p.to_string_lossy().to_string()).unwrap_or_default()
}

/// The files of this device, as the system keeps them.
pub struct Files;

impl Cloud for Files {
    fn aside(&self, file: &Path) -> Vec<Aside> {
        versions(file)
            .iter()
            .map(|v| {
                let bytes = v.hasLocalContents().then(|| std::fs::read(id_of(v)).ok()).flatten();
                Aside { id: id_of(v), bytes }
            })
            .collect()
    }

    fn joined(&self, file: &Path, ids: &[String]) {
        // Each by itself: one that came meanwhile has not been read.
        let mut let_go = || {
            for v in versions(file).iter().filter(|v| ids.contains(&id_of(v))) {
                v.setResolved(true);
                if let Err(e) = v.removeAndReturnError() {
                    eprintln!("onyx: a version joined is still kept: {}", e.localizedDescription());
                }
            }
        };
        if !alone(file, &mut let_go) {
            let_go();
        }
    }

    fn alone(&self, file: &Path, does: &mut dyn FnMut()) -> bool {
        alone(file, does)
    }

    fn own(&self, file: &Path, now: &[u8], aside: &[u8]) -> Option<Vec<u8>> {
        (file.file_name()? == "folders.json" && file.parent()?.file_name()? == onyx_core::vault::OWN).then(|| onyx_core::vault::both_looks(now, aside)).flatten()
    }
}

/// Versions a probe puts aside, as iCloud would: files of a folder named by
/// `ONYX_ASIDE`, each called after the note it is of, with a dot and a mark of
/// its own (`Note.md.1`).
struct Played(PathBuf);

impl Cloud for Played {
    fn aside(&self, file: &Path) -> Vec<Aside> {
        let of = format!("{}.", file.file_name().unwrap_or_default().to_string_lossy());
        std::fs::read_dir(&self.0).into_iter().flatten().flatten().filter(|e| e.file_name().to_string_lossy().starts_with(&of)).map(|e| Aside { id: e.path().to_string_lossy().to_string(), bytes: std::fs::read(e.path()).ok() }).collect()
    }

    fn joined(&self, _: &Path, ids: &[String]) {
        for id in ids {
            let _ = std::fs::remove_file(id);
        }
    }

    fn alone(&self, file: &Path, does: &mut dyn FnMut()) -> bool {
        alone(file, does)
    }

    fn own(&self, file: &Path, now: &[u8], aside: &[u8]) -> Option<Vec<u8>> {
        Files.own(file, now, aside)
    }
}

fn played() -> Option<PathBuf> {
    onyx_core::paths::from_env("ONYX_ASIDE")
}

/// The files as the system keeps them, or as a probe plays it.
pub fn here() -> Arc<dyn Cloud + Send + Sync> {
    match played() {
        Some(dir) => Arc::new(Played(dir)),
        None => Arc::new(Files),
    }
}

/// Whether two devices writing a file at once leaves a version of it aside.
pub fn keeps_versions(file: &Path) -> bool {
    played().is_some() || synced(file)
}

/// The files of a vault with versions put aside, for what came while nobody
/// listened: off the window's thread.
pub fn all_aside(root: &Path) -> Vec<PathBuf> {
    if !keeps_versions(root) {
        return Vec::new();
    }
    let here = here();
    onyx_core::vault::every_file(root).into_iter().filter(|f| if played().is_some() { !here.aside(f).is_empty() } else { has_aside(f) }).collect()
}

/// The versions of a file that are not on this device, brought: off the
/// window's thread.
pub fn bring_aside(file: &Path) {
    for v in versions(file).iter().filter(|v| !v.hasLocalContents()) {
        bring_whole(&v.URL());
    }
}

// -- what is so of a file or a folder ----------------------------------------------

fn value(path: &Path, key: &str) -> Option<Retained<AnyObject>> {
    let mut value: Option<Retained<AnyObject>> = None;
    // SAFETY: the key is one of Foundation's own by its name, and the value an object or none.
    unsafe { url_of(path).getResourceValue_forKey_error(&mut value, &NSString::from_str(key)) }.ok()?;
    value
}

fn yes(path: &Path, key: &str) -> bool {
    value(path, key).and_then(|v| v.downcast::<NSNumber>().ok()).is_some_and(|n| n.boolValue())
}

/// Whether iCloud keeps a file or a folder, wherever it stands: Onyx's own
/// library, iCloud Drive, a Documents or a Desktop that is in it.
pub fn synced(path: &Path) -> bool {
    yes(path, "NSURLIsUbiquitousItemKey")
}

/// Whether two devices wrote a file at once and a version of it waits.
pub fn has_aside(file: &Path) -> bool {
    yes(file, "NSURLUbiquitousItemHasUnresolvedConflictsKey")
}

/// Whether what a file holds has gone to iCloud: one that has is on other
/// devices too, or came from one.
pub fn sent(file: &Path) -> bool {
    yes(file, "NSURLUbiquitousItemIsUploadedKey")
}

/// A folder in iCloud Drive that is shared with other people.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Shared {
    /// This person's own, shared with others.
    pub mine: bool,
    /// They may look at it and change nothing.
    pub read_only: bool,
    /// Whose it is, where the system says.
    pub by: Option<String>,
}

pub fn shared(path: &Path) -> Option<Shared> {
    // A probe's: a folder as though someone else had shared it, to be read or written in.
    for (name, read_only) in [("ONYX_SHARED", false), ("ONYX_SHARED_READ", true)] {
        if onyx_core::paths::from_env(name).is_some_and(|p| same(&p, path)) {
            return Some(Shared { mine: false, read_only, by: None });
        }
    }
    if !yes(path, "NSURLUbiquitousItemIsSharedKey") {
        return None;
    }
    let word = |key: &str| value(path, key).and_then(|v| v.downcast::<NSString>().ok()).map(|s| s.to_string());
    let by = value(path, "NSURLUbiquitousSharedItemOwnerNameComponentsKey").and_then(|v| v.downcast::<NSPersonNameComponents>().ok()).map(|n| {
        let parts = [n.givenName(), n.familyName()].into_iter().flatten().map(|p| p.to_string()).collect::<Vec<_>>();
        parts.join(" ")
    });
    Some(Shared {
        mine: word("NSURLUbiquitousSharedItemCurrentUserRoleKey").is_some_and(|r| r.ends_with("Owner")),
        read_only: word("NSURLUbiquitousSharedItemCurrentUserPermissionsKey").is_some_and(|p| p.ends_with("ReadOnly")),
        by: by.filter(|n| !n.trim().is_empty()),
    })
}

// -- what others do to a vault -----------------------------------------------------

/// Something done to a vault by another program, or by iCloud for another
/// device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Heard {
    /// A file came or was written.
    Changed(PathBuf),
    /// A version of a file was put aside, or one that was is joined.
    Aside(PathBuf),
    Moved(PathBuf, PathBuf),
    /// The folder itself is elsewhere, or by another name.
    Went(PathBuf),
    /// It is shared from now on, or no more, or in another way.
    Sharing,
}

struct Ear {
    root: Mutex<PathBuf>,
    queue: Retained<NSOperationQueue>,
    tell: Box<dyn Fn(Heard) + Send + Sync>,
}

define_class!(
    // Told by the system what is done to a folder and all in it.
    #[unsafe(super = NSObject)]
    #[name = "OnyxFolderPresenter"]
    #[ivars = Ear]
    struct Presenter;

    unsafe impl NSObjectProtocol for Presenter {}

    unsafe impl NSFilePresenter for Presenter {
        #[unsafe(method_id(presentedItemURL))]
        fn presented_url(&self) -> Option<Retained<NSURL>> {
            Some(url_of(&self.root()))
        }

        #[unsafe(method_id(presentedItemOperationQueue))]
        fn queue(&self) -> Retained<NSOperationQueue> {
            self.ivars().queue.clone()
        }

        #[unsafe(method(presentedItemDidMoveToURL:))]
        fn went(&self, to: &NSURL) {
            if let Some(to) = path_of(to) {
                let to = as_told(&self.root(), to);
                *self.ivars().root.lock().unwrap_or_else(|e| e.into_inner()) = to.clone();
                (self.ivars().tell)(Heard::Went(to));
            }
        }

        #[unsafe(method(presentedItemDidChangeUbiquityAttributes:))]
        fn attributes(&self, _of: &AnyObject) {
            (self.ivars().tell)(Heard::Sharing);
        }

        #[unsafe(method(presentedSubitemDidAppearAtURL:))]
        fn came(&self, at: &NSURL) {
            self.say(at, Heard::Changed);
        }

        #[unsafe(method(presentedSubitemDidChangeAtURL:))]
        fn changed(&self, at: &NSURL) {
            self.say(at, Heard::Changed);
        }

        #[unsafe(method(presentedSubitemAtURL:didMoveToURL:))]
        fn moved(&self, from: &NSURL, to: &NSURL) {
            if let (Some(from), Some(to)) = (path_of(from), path_of(to)) {
                let root = self.root();
                (self.ivars().tell)(Heard::Moved(as_told(&root, from), as_told(&root, to)));
            }
        }

        #[unsafe(method(presentedSubitemAtURL:didGainVersion:))]
        fn gained(&self, at: &NSURL, _version: &NSFileVersion) {
            self.say(at, Heard::Aside);
        }

        #[unsafe(method(presentedSubitemAtURL:didLoseVersion:))]
        fn lost(&self, at: &NSURL, _version: &NSFileVersion) {
            self.say(at, Heard::Aside);
        }

        #[unsafe(method(presentedSubitemAtURL:didResolveConflictVersion:))]
        fn resolved(&self, at: &NSURL, _version: &NSFileVersion) {
            self.say(at, Heard::Aside);
        }

        // Remove Download on a vault is let be done: with no answer here the system refuses it.
        #[unsafe(method(accommodatePresentedItemEvictionWithCompletionHandler:))]
        fn evict(&self, then: &Block<dyn Fn(*mut NSError)>) {
            then.call((std::ptr::null_mut(),));
        }
    }
);

impl Presenter {
    fn root(&self) -> PathBuf {
        self.ivars().root.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn say(&self, at: &NSURL, of: fn(PathBuf) -> Heard) {
        if let Some(at) = path_of(at) {
            (self.ivars().tell)(of(as_told(&self.root(), at)));
        }
    }
}

/// A folder listened to for as long as this is kept.
pub struct Hearing {
    ear: Retained<Presenter>,
    on: std::cell::Cell<bool>,
}

impl Hearing {
    pub fn of(root: &Path, tell: impl Fn(Heard) + Send + Sync + 'static) -> Self {
        let queue = NSOperationQueue::new();
        queue.setMaxConcurrentOperationCount(1);
        let ear = Presenter::alloc().set_ivars(Ear { root: Mutex::new(root.to_path_buf()), queue, tell: Box::new(tell) });
        // SAFETY: NSObject's own init.
        let ear: Retained<Presenter> = unsafe { msg_send![super(ear), init] };
        let me = Self { ear, on: std::cell::Cell::new(false) };
        me.listen(true);
        me
    }

    /// Not while an iPhone's app is away: another app that writes the folder
    /// would wait for an answer from one that is stopped.
    pub fn listen(&self, on: bool) {
        if self.on.replace(on) == on {
            return;
        }
        let ear = ProtocolObject::from_ref(&*self.ear);
        if on {
            NSFileCoordinator::addFilePresenter(ear);
        } else {
            NSFileCoordinator::removeFilePresenter(ear);
        }
    }
}

impl Drop for Hearing {
    fn drop(&mut self) {
        self.listen(false);
    }
}

#[cfg(test)]
#[path = "cloud_tests.rs"]
mod tests;
