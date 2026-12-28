//! The container on an iPhone and an iPad, where an app reaches no folder
//! but its own and those a person hands it in the system's picker of Files.
//!
//! Onyx has two of its own: its iCloud container, the Mac's, and its folder
//! in On My iPhone. A third may be any folder chosen in Files (`pick`): the
//! system lets the app in for as long as it runs, and a bookmark kept beside
//! the app's state lets it in again at the next launch (`reopen`), wherever
//! the folder has gone meanwhile. The last one chosen stays in the list when
//! another is used, so going back to it asks for nothing.
//!
//! What the settings keep (`AppConfig::container`) is empty for iCloud's,
//! `device` for the folder on the device, since the app's own folders move
//! when it is updated, and a path for one chosen.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};

use futures::channel::oneshot::{channel, Receiver, Sender};
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Bool, NSObject, NSObjectProtocol};
use objc2::{define_class, msg_send, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_foundation::{NSArray, NSData, NSString, NSURL};

const DEVICE: &str = "device";

/// The folder chosen in Files last, while the app is let into it.
static OUTSIDE: Mutex<Option<PathBuf>> = Mutex::new(None);
/// What the picker handed over, until it is taken for the container: the
/// folder and its bookmark.
static PICKED: Mutex<Option<(PathBuf, Vec<u8>)>> = Mutex::new(None);
/// The folder chosen at an earlier launch is open again, or there is none.
static OPEN: AtomicBool = AtomicBool::new(false);

fn held<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn bookmark_file() -> PathBuf {
    onyx_core::paths::state_dir().join("container.bookmark")
}

/// The app's folder on the device, which Files shows as On My iPhone, Onyx.
fn device() -> Option<PathBuf> {
    // Asked as every frame is built: made and named once.
    static OWN: OnceLock<Option<PathBuf>> = OnceLock::new();
    OWN.get_or_init(|| {
        let dir = onyx_core::paths::documents();
        std::fs::create_dir_all(&dir).ok()?;
        Some(dir)
    })
    .clone()
}

/// The containers there are to choose: Onyx's own two, and the folder chosen
/// in Files last.
pub fn containers() -> Vec<PathBuf> {
    super::icloud_container().into_iter().chain(device()).chain(held(&OUTSIDE).clone()).collect()
}

/// The container the settings mean by what they keep. One chosen that cannot
/// be reached gives way to Onyx's own.
pub fn container_at(kept: &str) -> Option<PathBuf> {
    let own = || super::icloud_container().or_else(device);
    match kept {
        "" => own(),
        DEVICE => device(),
        path => {
            let outside = held(&OUTSIDE).clone();
            // A simulator reaches a folder of the Mac's by its path alone.
            outside.or_else(|| Some(PathBuf::from(path))).filter(|p| p.is_dir()).or_else(own)
        }
    }
}

/// Whether a container is one of Onyx's own two.
pub fn own(dir: &Path) -> bool {
    super::icloud_container().into_iter().chain(device()).any(|o| o == dir)
}

fn same(a: &Path, b: &Path) -> bool {
    a == b || a.canonicalize().ok().zip(b.canonicalize().ok()).is_some_and(|(a, b)| a == b)
}

/// The container meant by a folder chosen in Files (`vault::container_meant`),
/// which has to be in it: the app is let in there and nowhere over it. None
/// for a vault whose own folder was chosen.
pub fn container_meant(chosen: &Path) -> Option<PathBuf> {
    let own: Vec<PathBuf> = super::icloud_container().into_iter().chain(device()).collect();
    if let Some(own) = own.into_iter().find(|o| same(chosen, o) || chosen.parent().is_some_and(|p| same(p, o))) {
        return Some(own);
    }
    if chosen.ends_with("Mobile Documents/com~apple~CloudDocs") {
        if let Some(own) = super::icloud_container() {
            return Some(own);
        }
    }
    let meant = onyx_core::vault::container_meant(chosen);
    (meant.starts_with(chosen) && !onyx_core::vault::own(&meant).is_dir()).then_some(meant)
}

/// A container taken: what the settings keep of it, its bookmark kept where
/// it was chosen in Files.
pub fn keep_container(dir: &Path) -> String {
    if super::icloud_container().is_some_and(|own| same(dir, &own)) {
        return String::new();
    }
    if device().is_some_and(|own| same(dir, &own)) {
        return if super::icloud_container().is_some() { DEVICE.into() } else { String::new() };
    }
    if let Some((base, mark)) = held(&PICKED).take_if(|(base, _)| dir.starts_with(base)) {
        keep_mark(&bookmark_file(), &base, dir, &mark);
        *held(&OUTSIDE) = Some(dir.to_path_buf());
    }
    dir.to_string_lossy().to_string()
}

/// Where the bookmarks of vaults other people shared are kept, one each.
fn guests() -> PathBuf {
    onyx_core::paths::state_dir().join("guests")
}

/// A vault someone else shared, chosen in Files: let into again at the next
/// launch, wherever it is.
pub fn keep_guest(dir: &Path) {
    if let Some((base, mark)) = held(&PICKED).take_if(|(base, _)| dir.starts_with(base)) {
        let name = dir.to_string_lossy().bytes().fold(0u64, |h, b| h.wrapping_mul(31).wrapping_add(b as u64));
        keep_mark(&guests().join(format!("{name:016x}.bookmark")), &base, dir, &mark);
    }
}

/// A bookmark kept: the folder it is of and the container in it, a line
/// each, and the system's own bytes after them.
fn keep_mark(at: &Path, base: &Path, dir: &Path, mark: &[u8]) {
    let mut bytes = format!("{}\n{}\n", base.display(), dir.display()).into_bytes();
    bytes.extend_from_slice(mark);
    if let Err(e) = onyx_core::paths::write_atomic(at, &bytes) {
        eprintln!("onyx: the container's bookmark was not kept: {e}");
    }
}

fn mark_of(url: &NSURL) -> Option<Vec<u8>> {
    // SAFETY: NSURL's own method with no keys, no base and no error asked for.
    let data: Option<Retained<NSData>> = unsafe { msg_send![url, bookmarkDataWithOptions: 0usize, includingResourceValuesForKeys: std::ptr::null::<NSArray>(), relativeToURL: std::ptr::null::<NSURL>(), error: std::ptr::null_mut::<*mut AnyObject>()] };
    data.map(|d| d.to_vec())
}

/// Lets the app into a folder it was handed, for as long as it runs.
fn let_in(url: &NSURL) {
    // SAFETY: NSURL's own method; it is never given back, the container being in use until the app ends.
    let _: Bool = unsafe { msg_send![url, startAccessingSecurityScopedResource] };
}

/// The folder chosen at an earlier launch opened again, off the main thread:
/// the system may ask another app's folder where it is.
pub fn reopen() {
    // A probe's, as though it had been chosen in Files.
    if let Some(dir) = onyx_core::paths::from_env("ONYX_OUTSIDE").filter(|d| d.is_dir()) {
        *held(&OUTSIDE) = Some(dir);
        return OPEN.store(true, Ordering::Release);
    }
    if let Some(at) = open_mark(&bookmark_file()) {
        *held(&OUTSIDE) = Some(at);
    }
    for guest in std::fs::read_dir(guests()).into_iter().flatten().flatten() {
        open_mark(&guest.path());
    }
    OPEN.store(true, Ordering::Release);
}

/// The folder a bookmark is of opened again, and where it is now.
fn open_mark(file: &Path) -> Option<PathBuf> {
    let (base, dir, mark) = kept_mark(file)?;
    let data = NSData::with_bytes(&mark);
    let mut stale = Bool::NO;
    // SAFETY: NSURL's own class method, with the bookmark's bytes, no base and no error asked for, and a flag that outlives the call.
    let url: Option<Retained<NSURL>> = unsafe { msg_send![<NSURL as objc2::ClassType>::class(), URLByResolvingBookmarkData: &*data, options: 0usize, relativeToURL: std::ptr::null::<NSURL>(), bookmarkDataIsStale: &mut stale, error: std::ptr::null_mut::<*mut AnyObject>()] };
    let url = url?;
    let_in(&url);
    let now = PathBuf::from(url.path()?.to_string());
    let at = dir.strip_prefix(&base).map_or_else(|_| now.clone(), |rest| if rest.as_os_str().is_empty() { now.clone() } else { now.join(rest) });
    if stale.as_bool() || now != base {
        if let Some(mark) = mark_of(&url) {
            keep_mark(file, &now, &at, &mark);
        }
    }
    at.is_dir().then_some(at)
}

/// Whether the folder chosen at an earlier launch is still on its way.
pub fn opening() -> bool {
    !OPEN.load(Ordering::Acquire)
}

fn kept_mark(file: &Path) -> Option<(PathBuf, PathBuf, Vec<u8>)> {
    let bytes = std::fs::read(file).ok()?;
    let mut parts = bytes.splitn(3, |b| *b == b'\n');
    let mut path = || Some(PathBuf::from(String::from_utf8(parts.next()?.to_vec()).ok()?));
    let (base, dir) = (path()?, path()?);
    Some((base, dir, parts.next()?.to_vec()))
}

define_class!(
    // Told which folder the picker of Files chose.
    #[unsafe(super = NSObject)]
    #[thread_kind = MainThreadOnly]
    #[name = "OnyxContainerPicker"]
    #[ivars = RefCell<Option<Sender<Option<PathBuf>>>>]
    struct Picker;

    unsafe impl NSObjectProtocol for Picker {}

    impl Picker {
        #[unsafe(method(documentPicker:didPickDocumentsAtURLs:))]
        fn picked(&self, _picker: &AnyObject, urls: &NSArray) {
            let Some(tx) = self.ivars().borrow_mut().take() else { return };
            let first = (urls.count() > 0).then(|| urls.objectAtIndex(0));
            let dir = first.as_ref().and_then(|u| u.downcast_ref::<NSURL>()).and_then(|url| {
                // Let in first: the bookmark is made from inside.
                let_in(url);
                let dir = PathBuf::from(url.path()?.to_string());
                *held(&PICKED) = mark_of(url).map(|mark| (dir.clone(), mark));
                Some(dir)
            });
            let _ = tx.send(dir);
        }

        #[unsafe(method(documentPickerWasCancelled:))]
        fn cancelled(&self, _picker: &AnyObject) {
            if let Some(tx) = self.ivars().borrow_mut().take() {
                let _ = tx.send(None);
            }
        }
    }
);

thread_local! {
    static KEPT: RefCell<Option<Retained<Picker>>> = const { RefCell::new(None) };
}

/// A folder chosen in the system's picker of Files, opened at `at`; none when
/// the picker is let go.
pub fn pick(at: Option<&Path>) -> Receiver<Option<PathBuf>> {
    let (tx, rx) = channel();
    let Some(mtm) = MainThreadMarker::new() else { return rx };
    let (Some(picker_class), Some(type_class), Some(top)) = (AnyClass::get(c"UIDocumentPickerViewController"), AnyClass::get(c"UTType"), super::look::top(mtm)) else { return rx };
    let delegate = Picker::alloc(mtm).set_ivars(RefCell::new(Some(tx)));
    // SAFETY: UIKit's picker of Files made and set as its header has it, on
    // the main thread, for a folder where it stands; the delegate is kept, as
    // the picker keeps it weakly.
    unsafe {
        let delegate: Retained<Picker> = msg_send![super(delegate), init];
        let folder: Option<Retained<AnyObject>> = msg_send![type_class, typeWithIdentifier: &*NSString::from_str("public.folder")];
        let Some(folder) = folder else { return rx };
        let kinds = NSArray::from_retained_slice(&[folder]);
        let picker: Retained<AnyObject> = msg_send![msg_send![picker_class, alloc], initForOpeningContentTypes: &*kinds, asCopy: false];
        if let Some(at) = at {
            let _: () = msg_send![&*picker, setDirectoryURL: &*NSURL::fileURLWithPath(&NSString::from_str(&at.to_string_lossy()))];
        }
        let _: () = msg_send![&*picker, setDelegate: &*delegate];
        KEPT.with(|k| *k.borrow_mut() = Some(delegate));
        let _: () = msg_send![&*top, presentViewController: &*picker, animated: true, completion: std::ptr::null::<AnyObject>()];
    }
    rx
}
