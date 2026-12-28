# Platforms

How Onyx works on macOS, Windows and Linux, each on Intel-class and ARM machines, and on an iPhone and an iPad (`docs/ios.md`, which has all of theirs), and what is gated. The studio's standards have the reasoning; this is what Onyx itself does.

## Rules

- **Everything Unix-only is gated with a stated fallback.** Onyx's own code has no `cfg(unix)` of its own: the vault is `std::fs`, the trash is the `trash` crate (the Finder's, the Recycle Bin, the XDG trash), the watcher the `notify` crate (FSEvents, ReadDirectoryChangesW, inotify). The per-system calls are the template's, in `sys.rs`: open a file or a link, reveal a path (Finder, Explorer, else the folder opened), the window's ground, the languages, a picture of the window for a probe (macOS only; elsewhere it says so), and the traffic lights' fold (`sys::fold_lights`: on a Mac the main window's buttons are moved between gpui's row and a column at the rail's head as the sidebar folds, through AppKit's standard window buttons, and watched so gpui's own placing at a resize or a change of key window is undone at once; nothing in full screen, nor until the buttons have stood in a row once, which is where their pitch is read; elsewhere nothing, and the window's own buttons stay where the system draws them).
- **The system's spelling and printing are the Mac's alone** (`sys::spelling`, `spelling_fixes`, `print_pdf`). English is checked in the process on every system; elsewhere the other languages mark nothing, and a note to print opens in the system's PDF viewer.
- **A note on paper is the same on every system.** Typst is all Rust and the carried faces go with it. Only what a note's own fonts lack differs: `fonts::system_fallbacks` names each system's, and `fontdb` finds them by name, and the machine's fonts named in the settings too (Monaco on a Mac).
- **Every child process starts through `onyx_core::process::command`**, so none opens a console window on Windows. Onyx starts none of its own today; the update does.
- **The window's place is saved from `window_bounds()`**, never `bounds()` (`ui_state.rs`).
- **A key is named as the Mac has it and bound as `secondary-<key>`**; off a Mac the caps say Ctrl and Alt.
- **The menu bar is the Mac's alone** (`sys/status_item.rs`, `sys/hotkeys.rs`, `sys/keys.rs`, `sys::launches_at_login`): elsewhere `install_menu_bar` and `install_hot_keys` give nothing, the note in the menu bar never opens, and Settings, Menu Bar has nothing to change. A tray on Windows and Linux is left for when they are published.
- **What an iPhone and an iPad cannot do is gated with what happens instead**, as for the others: no shell, no menu bar note, no second window, no folder panel, no printing or Export, no update of its own (`docs/ios.md`, Rules).
- **A key binding is made through `sys::key`**, never `KeyBinding::new` with `secondary-` in it: gpui reads `secondary-` only where it is told the system (`KeyBinding::load`), and there gives an iPad's keyboard Ctrl. `sys::key` makes it ⌘ on a Mac, an iPhone and an iPad, and Ctrl elsewhere.
- **Onyx's own folder is `~/.alkaline/onyx` on a Mac, Windows and Linux** (`paths::root`), beside the studio's other apps' folders in `~/.alkaline`; `ONYX_HOME` overrides it. A folder from before, `~/.onyx`, is moved there at the first launch by one rename, whole (`paths::settle`): nothing is copied, so the data is never half in each, and a move that fails leaves it where it was and uses it there. The person's picture, kept in the folder by its whole path in the settings, is read at the new place (`paths::relocate_legacy`). On an iPhone and an iPad the folder is the app's own and never moved.
- **A note's line ends are plain.** A file with Windows' is read as plain ones and written back plain (`lines::Doc::from_text`).

## macOS

The bundle is cargo-packager's with `macos/Info.plist` merged in: the languages and the iCloud container. It names no document type: Onyx works with the notes in its vaults and is no editor of files, so the Finder does not offer it for one and it cannot be made the default app for markdown (the person's decision, December 26, 2026). A Mac lets a person force any app on a file all the same (Open With, Other…, All Applications, or a file dropped on the Dock's icon where the system allows it): a file that is in one of the vaults is shown there, and for any other Onyx comes forward and says that it works with the notes in its vaults (`handed` in `main.rs`); nothing is opened and nothing copied. It has no `LSUIElement`: Onyx is a Dock app with an item in the menu bar, not a menu bar app, so it stays in the Dock and ⌘-Tab with its window shut. Its item, its hot key (Carbon's `RegisterEventHotKey`, which needs no permission) and Open at login (`SMAppService`) are Mado's; the item's place is kept by the system under the autosave name `OnyxNote`. The dev build is a bundle of its own in `target/debug/dev.noindex/` (`scripts/dev-app.sh`). The installer is a notarized disk image (`docs/release.md`).

### iCloud Drive

Onyx's own iCloud container, when the bundle has one, is the container to choose for vaults kept in iCloud: the folder Finder shows in iCloud Drive as an "App Library" named Onyx with the app's icon on it, as Obsidian's (`iCloud~md~obsidian`) is. The container is asked of the system at launch on a thread of its own (`sys::warm_icloud`, `NSFileManager.URLForUbiquityContainerIdentifier`, which can take a moment the first time and is never asked on the main thread), and its `Documents` folder, the part iCloud Drive shows, is made then, so the system's folder panel behind Choose Container… shows it in iCloud Drive as Onyx. The container exists only for a bundle signed with the iCloud entitlements (`macos/Onyx.entitlements`: the container `iCloud.com.alkalinesoftware.onyx`, CloudDocuments) and a Developer ID provisioning profile that names the container, embedded as `Contents/embedded.provisionprofile`; `Info.plist` names the container under `NSUbiquitousContainers`, public in document scope, so iCloud Drive lists it. `release-mac.sh` does both when `ONYX_PROVISION_PROFILE` is set (`docs/release.md`, One-time setup). A bundle without the profile, the dev build among them, cannot carry the entitlements (the system kills such a bundle at launch), so there the container is `None`, and a folder of the person's own in iCloud Drive, chosen in the panel, is synced by the system like any other.

### Files other devices write

`sys/cloud.rs`, for a Mac, an iPhone and an iPad (`sys/cloud_none.rs` stands for it elsewhere: a file is read and written as it is, nothing is put aside, and a folder is nobody else's). What is decided with it is `file_core::together`'s, behind the trait `Cloud`, so it is tested with no iCloud.

- **A file to itself** is `NSFileCoordinator`'s, asked on the thread that writes and called off from another after 1.2 seconds. The core's own writes of closed notes go through it too (`vault::take_turns`).
- **A listener** (`Hearing`, an `NSFilePresenter`) stands on the folder of the vault shown and answers on a queue of its own, never the window's. The system tells a path under `/private/var` as `/var`: `as_told` gives it as the vault has it. It lets the vault's download be removed (`accommodatePresentedItemEviction…`), which the system refuses where a listener does not say.
- **The versions** of a file are let go of one by one, never with `removeOtherVersionsOfItemAtURL`: one that came meanwhile has not been read.
- **Sharing** is the system's own sheet with the folder's address (`NSSharingServicePicker`, `UIActivityViewController`), which Apple documents as what starts a collaboration for a file in iCloud Drive. No interface shares a folder without it. That a folder an app has in iCloud Drive (Onyx's own, whole) cannot be shared is Apple's rule of 2020 as others quote it, and its guides of today do not say. The vaults in it are folders of the person's, and people report sharing Obsidian's so; a container made anywhere else in iCloud Drive is a folder like any other. That the sheet offers Collaborate for a folder is still to be seen on a device (`docs/ios.md`, Several devices, tried by hand).
- A Mac's iCloud Drive brings what changes by itself, and the vault's watcher hears it. Nothing asks iCloud to send a file sooner: it has no such call for a file that is not held back.

## iPhone and iPad

The same app, through gpui's backend for them: how it is built, put in a simulator or on a device, what it does differently and what is gated, how it is checked and how it goes to the App Store are all in `docs/ios.md`.

## Windows and Linux

As the template has them: Velopack's installer and the Store's `.msix` on Windows, a `.deb`, an AppImage and a snap on Linux, the window's own buttons where the system draws none (`csd.rs`). Neither has been tried on a machine yet for Onyx, and no release carries them; the release's step 6 tries them in VMs once one does.

## The assets' player

A video or a sound in an asset's tab, and a page of HTML, stand in the system's web view through `wry` (`crates/file-view`): WKWebView on a Mac, WebView2 on Windows, a child of the window drawn over gpui. Linux has no web view that can be set in a gpui window, so there `Player::open` gives none and the tab says the file plays in its own app. `wry` is a dependency on the Mac and Windows only.
