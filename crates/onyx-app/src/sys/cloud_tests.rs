//! The system's own calls, on files of this disk: what of them needs no iCloud.

use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Instant;

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("onyx-cloud-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir.canonicalize().unwrap()
}

/// Many at one file, each reading what it has and writing one more line: with
/// nothing else at it meanwhile, no line is written over.
#[test]
fn one_at_a_time_has_the_file() {
    let dir = folder("turns");
    let file = dir.join("Note.md");
    std::fs::write(&file, "").unwrap();
    let most = Arc::new(AtomicUsize::new(0));
    let threads: Vec<_> = (0..4)
        .map(|t| {
            let (file, most) = (file.clone(), most.clone());
            std::thread::spawn(move || {
                for n in 0..10 {
                    let mut text = String::new();
                    let begun = Instant::now();
                    let ran = alone(&file, &mut || {
                        text = format!("{}{t}.{n}\n", std::fs::read_to_string(&file).unwrap());
                        std::thread::sleep(Duration::from_millis(2));
                        file_core::paths::write_atomic(&file, text.as_bytes()).unwrap();
                    });
                    assert!(ran);
                    most.fetch_max(begun.elapsed().as_micros() as usize, Ordering::Relaxed);
                }
            })
        })
        .collect();
    threads.into_iter().for_each(|t| t.join().unwrap());
    assert_eq!(std::fs::read_to_string(&file).unwrap().lines().count(), 40);
    let begun = Instant::now();
    for _ in 0..100 {
        assert!(alone(&file, &mut || {}));
    }
    println!("a turn alone {:?}, the longest among four {} us", begun.elapsed() / 100, most.load(Ordering::Relaxed));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_file_someone_holds_is_not_waited_for_without_an_end() {
    let dir = folder("held");
    let file = dir.join("Note.md");
    std::fs::write(&file, "a").unwrap();
    let (has, had) = mpsc::channel::<()>();
    let (go, gone) = mpsc::channel::<()>();
    let at = file.clone();
    let holder = std::thread::spawn(move || {
        alone(&at, &mut || {
            has.send(()).unwrap();
            gone.recv().unwrap();
        })
    });
    had.recv().unwrap();
    let begun = Instant::now();
    let mut ran = false;
    assert!(!alone(&file, &mut || ran = true) && !ran);
    assert!(begun.elapsed() >= WAIT && begun.elapsed() < WAIT * 3);
    go.send(()).unwrap();
    assert!(holder.join().unwrap());
    // A note that is not there yet can be made.
    let new = dir.join("New.md");
    assert!(alone(&new, &mut || std::fs::write(&new, "x").unwrap()) && new.is_file());
    let _ = std::fs::remove_dir_all(&dir);
}

/// What another program does with the system's leave is told, and to where a
/// folder went.
#[test]
fn a_folder_says_what_others_do_in_it() {
    let dir = folder("heard");
    let vault = dir.join("Vault");
    std::fs::create_dir(&vault).unwrap();
    std::fs::write(vault.join("Note.md"), "a").unwrap();
    let (tx, rx) = mpsc::channel();
    let tx = Mutex::new(tx);
    let hearing = Hearing::of(&vault, move |h| {
        let _ = tx.lock().unwrap().send(h);
    });
    let hears = |what: &dyn Fn(&Heard) -> bool| {
        let until = Instant::now() + Duration::from_secs(5);
        while let Ok(h) = rx.recv_timeout(until.saturating_duration_since(Instant::now())) {
            if what(&h) {
                return true;
            }
        }
        false
    };
    let file = vault.join("Note.md");
    assert!(alone(&file, &mut || std::fs::write(&file, "b").unwrap()));
    assert!(hears(&|h| *h == Heard::Changed(file.clone())));
    // Moved as the Finder moves one.
    let to = vault.join("Other.md");
    let coordinator = NSFileCoordinator::initWithFilePresenter(NSFileCoordinator::alloc(), None);
    let move_it = |from: &Path, to: &Path| {
        let block = block2::StackBlock::new(|a: std::ptr::NonNull<NSURL>, b: std::ptr::NonNull<NSURL>| {
            std::fs::rename(from, to).unwrap();
            // SAFETY: the coordinator's own, for the length of the call.
            coordinator.itemAtURL_didMoveToURL(unsafe { a.as_ref() }, unsafe { b.as_ref() });
        });
        coordinator.coordinateWritingItemAtURL_options_writingItemAtURL_options_error_byAccessor(&url_of(from), NSFileCoordinatorWritingOptions::ForMoving, &url_of(to), NSFileCoordinatorWritingOptions::ForReplacing, None, &block);
    };
    move_it(&file, &to);
    assert!(hears(&|h| *h == Heard::Moved(file.clone(), to.clone())));
    let there = dir.join("Vault two");
    move_it(&vault, &there);
    assert!(hears(&|h| *h == Heard::Went(there.clone())));
    // Away, it is told nothing and nobody waits for it.
    hearing.listen(false);
    let file = there.join("Other.md");
    assert!(alone(&file, &mut || std::fs::write(&file, "c").unwrap()));
    assert!(!rx.recv_timeout(Duration::from_millis(300)).is_ok_and(|h| matches!(h, Heard::Changed(_))));
    drop(hearing);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The version store of a file of this disk: a version is read and let go of by
/// the same calls as one iCloud put aside, which only iCloud can make.
#[cfg(target_os = "macos")]
#[test]
fn a_version_is_read_by_where_it_is_and_let_go_of() {
    use objc2_foundation::NSFileVersionAddingOptions;
    let dir = folder("versions");
    let (file, other) = (dir.join("Note.md"), dir.join("other.md"));
    std::fs::write(&file, "now\n").unwrap();
    std::fs::write(&other, "another device's\n").unwrap();
    assert!(Files.aside(&file).is_empty() && !has_aside(&file) && !synced(&file) && !sent(&file) && shared(&dir).is_none());
    let made = NSFileVersion::addVersionOfItemAtURL_withContentsOfURL_options_error(&url_of(&file), &url_of(&other), NSFileVersionAddingOptions::empty()).unwrap();
    let kept = || NSFileVersion::otherVersionsOfItemAtURL(&url_of(&file)).map(|v| v.to_vec()).unwrap_or_default();
    assert_eq!(kept().len(), 1);
    assert!(made.hasLocalContents() && !made.isConflict());
    assert_eq!(std::fs::read_to_string(id_of(&kept()[0])).unwrap(), "another device's\n");
    // The file written whole, as Onyx writes one, keeps its versions.
    file_core::paths::write_atomic(&file, b"later\n").unwrap();
    println!("after a write by a rename there are {} versions", kept().len());
    for v in kept() {
        v.removeAndReturnError().unwrap();
    }
    assert!(kept().is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}
