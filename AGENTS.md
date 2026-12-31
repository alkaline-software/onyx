# AGENTS.md

## What this is

**Onyx** is a note-taking app: a folder of plain markdown files, a vault, shown in a sidebar, and a note drawn as it reads while you write it, as Obsidian's live preview does. Rust and GPUI, built to the Alkaline Software standards; it took the place of MiniNotes, a Swift menu bar app, at v0.5.0, and MiniNotes lives on in it as the note in the menu bar (`menubar.rs`). **Only the Mac version is published.** The code keeps the standards' Windows and Linux paths, but no release is cut for them and nothing is checked there. The same app runs on an iPhone and an iPad through gpui's backend for them (carried in `vendor/gpui`), checked in simulators and on an iPhone, and sent to the App Store, where 1.0.0 is in review (`docs/ios.md`, everything of theirs in one place: setup, building, how it works there, checking, the store).

This file is the map: what the product is, the rules in a line each, and which doc to read before touching what. The detail is in `docs/`, each rule's whole story in `docs/principles.md`.

## The one idea

**The file is the note.** Onyx keeps nothing of its own about a note: no database, no index, no copy. The sidebar is the folder as the disk has it, the editor holds the file's text exactly, and a note is written whole two seconds after its first change, and when it is left. Another app may write the same folder, and Onyx follows (`docs/window.md`, The vault). This is why a vault made elsewhere opens as it is, and why nothing is lost when Onyx is not running.

## The standard

Onyx is held to the bar of the work that wins Awwwards, the Webbys and the FWA (`docs/design.md`; read it before changing anything a person sees): minimal, calm, intuitive, finished in every state. Every change meets it unasked.

- Nothing jumps.
- Words are few.
- Only what is on top answers the pointer. (`docs/design.md`)
- One file is the one chosen, in either window, however it came forward (its row, its tab, a tab shown in a closed one's place, the last tab closed, a press in its words). (`docs/window.md`)
- The sidebar and the menu bar note's tree are one design. (`docs/window.md`)
- A press moves nothing. (`docs/design.md`)
- No sharp corners. (`docs/design.md`)
- Nothing meets the Mac's traffic lights, at any width, in any state. (`docs/design.md`)
- A pass of optimization follows every round of changes (`docs/optimize.md`, its record first).
- What a person sees is looked at on an iPhone and an iPad too (`docs/ios.md`, Checking). (`docs/ios.md`, `docs/window.md`)
- Look before saying it is done: in both appearances, in a long language, in a narrow window, and in every state the thing can be in, the empty one first (no container, no vault, no notes, nothing chosen). (`docs/probing.md`)

(`docs/principles.md`, The standard, has each in full.)

## Rules that hold everywhere

- **The person first.** Someone opens, presses, scrolls or closes a thing expecting something, and the product does that. Before building, write the expectation in one sentence; what was done for a moment (a zoom, a find) is not remembered; a fault reported is an expectation broken, looked for everywhere. (`docs/principles.md`, The person first)
Each is here because breaking it loses data or brings back a fixed bug. The doc named has the story.

- A note is written whole, a temp file and a rename (`onyx_core::vault::write`, and the panes' own), never in place and never in part, and with nothing changed but what the person changed (`scripts/notes-bytes.R`). (`docs/window.md`, `docs/notes.md`)
- A note that has changes is never replaced by what the disk holds. (`docs/window.md`)
- Whatever renames or moves a file in a vault does it through `shell::links` (`onyx_core::links::carry`), so every link follows; one renamed elsewhere is asked about. (`docs/window.md`, Links that follow)
- What another device or person wrote, a version iCloud put aside among it, is joined and never lost (`file_core::together`), and a note is read and written with the file to itself (`sys::cloud::alone`). (`docs/window.md`, Several devices and other people)
- Nothing goes straight off the disk. (`docs/window.md`)
- A loose file in a vault goes to its assets by itself, links and all, never while it is still being written, and never unasked in a folder Onyx has kept nothing in. (`docs/window.md`, Where a file belongs)
- The assets' folders are Onyx's, one a category and `unused`, kept by itself, links and all, and never while a note's words are not on the device. (`docs/window.md`, Assets)
- A container converted from Obsidian is a copy: nothing is written where it comes from, every link leads where it led, and what gives way in Onyx's goes to the trash. (`docs/window.md`, From Obsidian)
- A row's height goes by its kind, never by what stands in it or beside it, in a note and in a frame, from `Rhythm`. (`crates/file-view/docs/editor.md`)
- The editor never slices a line at a byte that is not a character's boundary, and the caret steps by grapheme (`lines::Doc`). (`crates/file-view/docs/editor.md`)
- Typed text arrives through gpui's input handler, never through a key binding, so an input method composes in place. (`crates/file-view/docs/editor.md`)
- Spelling, grammar and capitals are Emaki's composer's, the same on every system, in the note and the source pane. (`crates/file-view/docs/editor.md`)
- A change made in many places at once is one step of undo (`Doc::replace_many`). (`crates/file-view/docs/editor.md`)
- A motion that repeats runs on the window's clock (`ambient::phase`), never `Animation::repeat`.
- A motion keeps no id. (`docs/design.md`, A motion keeps no id)
- A scroll gesture, its momentum included, moves only the scroller it began in, never what the pointer is carried onto. (`docs/probing.md`)
- A button is `choice_pill`, a pill with an icon before its word.
- Words outside a note set in the note's faces go through `Look::styled`, which cuts them into English and CJK runs as the editor does (`fonts::split_cjk`). (`docs/design.md`)
- Every word the window shows goes through `i18n::t` and is in `locales/words.json` in every language; `cargo test -p onyx-app` fails otherwise.
- A picture of the vault's is never handed to gpui as a path or as bytes (the app's own icons and the person's picture, few and small, may be). (`docs/optimize.md`)
- A key is drawn on caps through `key_text`, `kbd_hint` or `tip`, named as the Mac has it and bound as `secondary-<key>` through `sys::key`, never `KeyBinding::new`, which panics on `secondary-` (`docs/platform.md`).
- A folder or a file is asked for, and a new one named and placed, in the studio's file browser (`browser.rs`), and in the system's own dialog only where the person chose that in Settings, General; an iPhone and an iPad keep theirs. (`docs/window.md`, The file browser)
- Every child process starts through `onyx_core::process::command`, never `Command::new`.
- Per-system calls live in `sys.rs`, each with a body for every system, an iPhone and an iPad among them. (`docs/platform.md`, `docs/ios.md`)
- Nothing on the window's thread reads a file that is not on the device (`vault::at_hand`). (`docs/ios.md`, What a device showed)
- What a finger presses lays `widgets::press_light` first in itself: gpui draws no hover after a touch and acts on a tap only at the lift, so without it a press says nothing until the finger has left; and the window takes a press that rolled, or that landed while a scroll still coasted, only where the light was laid. (`docs/ios.md`)
- Nothing is reached by a pointer's hover alone. (`docs/ios.md`)
- What floats over the page on an iPhone and an iPad stands on the system's glass (`glass.rs`). (`docs/ios.md`)
- The window is measured by its room, never `viewport_size()` (`Shell::room`, the window less what the system keeps of it, `Shell::safe`). (`docs/window.md`)
- One copy of gpui.
- A window holds a `Note` and asks everything of it; no window names the editor or what is behind it. (`docs/notes.md`)
- Onyx is offered for no kind of file: it works with the notes in its vaults, and a file forced on it is not opened and not copied. (`docs/platform.md`, macOS)
- The crates `icons`, `cursors`, `file-browser`, `file-core`, `file-view` and `settings-panel` and the `vendor/` are the studio's, the same byte for byte in `standards/template`: a change to one goes there in the same session.
- The person's name and picture are the studio's, in `~/.alkaline/you/`, read and written through `onyx_core::you`.

(`docs/principles.md`, Rules that hold everywhere, has each in full.)

## Beginning and ending a piece of work

Work on the app begins on a new branch named for the version it will be, and ends on `main` once that version is out. The steps are the same in every product of the studio's: `docs/git.md` in the standards (`../standards/docs/git.md` where that repository is beside this one, else https://github.com/alkaline-software/standards/blob/main/docs/git.md). Read it before the first git command. In short:

- Where the person has not said whether they want a plan or the work begun, ask. A plan makes no branch.
- To begin: nothing uncommitted or unpushed is left on the branch at hand, `main` is switched to and level with GitHub (`git pull --ff-only`), and a new branch from it is pushed, `vX.Y.Z-<what it is about>`, one word or two in kebab case. A small version (小版本) adds one to the last number; a big one (大版本) adds one to the middle number and sets the last to 0.
- To end, after the release (`docs/release.md`, its last step): the branch is committed and pushed, merged into `main`, and `main` is switched to.

## Before you edit, read

| You are about to touch | Read first |
|---|---|
| `note.rs`, `note/`; the crates `file-core` and `file-view`; `insert.rs`: a note in the window, how it is drawn, written in, written down, exported and printed | `docs/notes.md`, then `crates/file-view/docs/` |
| `shell.rs`, `shell/editing.rs`, `shell/library.rs`, `shell/moving.rs`, `shell/places.rs`, `shell/home.rs`, `shell/intake.rs`, `shell/links.rs`, `shell/obsidian.rs`, `shell/together.rs`, `browser.rs`, `tabs.rs`, `menubar.rs`, `folder_look.rs`, `ui_state.rs`, `main.rs`: the sidebar, the vault, a note's life, the tabs, the strip, the Editing Tools, the menu bar note, the page before a vault, the menus; `onyx-core/src/vault.rs`, `intake.rs`, `shelves.rs`, `obsidian.rs`, `uses.rs`, `links.rs`, `names.rs`, `shortcut.rs` | `docs/window.md` |
| `emaki.rs`, `vendor/gpui/crates/gpui_platform_apple/`, Emaki's panel beside the note; a new key of the window's, which the panel has to leave to it | `docs/emaki.md` |
| `settings.rs`, `look.rs`, `fonts.rs`, `assets.rs`, `themes/onyx.json`, `scripts/icon/`; anything a person sees, new or changed | `docs/design.md`, then the doc of the part it is in |
| `sys.rs`, `sys/`, `csd.rs`, `update.rs`, `process.rs`, `vendor/`, `Cargo.toml`, `.github/workflows/`, any `cfg` for an OS | `docs/platform.md` |
| An iPhone and an iPad: `ios/`, `glass.rs`, `export_touch.rs`, `crates/file-view/src/touch.rs`, `live/editor/touch.rs`, `onyx-core/src/watch.rs`, `vendor/gpui/crates/gpui_platform_ios/`, `scripts/ios-app.sh`, `ios-bundle.sh`, `release-ios.sh`, `store-ios.R`, `store-shots.R`, `touch.R`, `activity.R`, anything a finger presses or drags, a `cfg` for iOS; building for them, a simulator, a device, the App Store | `docs/ios.md`, and `crates/file-view/docs/touch.md` for a note |
| `export.rs`, `export_touch.rs`: a note made into another file, printed, shared | `docs/export.md`, then `crates/file-view/docs/export.md` |
| An optimization pass, or anything that runs at every frame, in a row, on a timer or in a loop, or that decodes or keeps a picture | `docs/optimize.md`, and what its record has of the part |
| Checking a change in the window from a script | `docs/probing.md` |
| Bumping the version and cutting a release | `docs/release.md` |
| Where a file is, what a script does | `docs/layout.md` |
| Running the dev build, relaunching, cleaning up after a release | `docs/running.md` |

## Layout

The tree of the repository, a line a file: `docs/layout.md`.

## Running it

`docs/running.md` has the whole of it. In short:

- `cargo build -p onyx-app && scripts/relaunch.sh` after a change to the app, as the last command, unasked; documents alone need no relaunch. An iPhone or an iPad: `scripts/ios-app.sh` (`docs/running.md`, `docs/ios.md`).
- One dev build at a time. Probe a change with a copy of its own first, never the copy the person writes in (`docs/probing.md`).

## Writing things down

- How a part works, a trap, or a fact learned about gpui or the toolkit goes in that part's doc under `docs/`, in its `## Rules` when breaking it loses data or brings back a bug.
- This file gets a line only for a rule every session follows whatever it works on, or a row in the table above. That line is one sentence and the doc to read; the story goes in the doc (`docs/principles.md` for the rules). Codex reads at most 32 KB of instruction files and Claude Code reads this one at every session, so it stays short.
- Write what is so now and why, in plain words, with no hard wraps, American spelling and no em dashes (the standards' `docs/docs.md`). An approach tried and dropped gets one sentence, where someone might try it again. What was checked and how belongs in the reply to the person, not in a doc.

## Testing

```
cargo test -p onyx-core
cargo test -p onyx-app
```

The core's tests point `ONYX_HOME` at a temp folder and make a vault of their own in another (`tests/core.rs`); inherit that for anything touching disk. The app's tests hold the words to the table, the icons to the assets, and the editor's text model and markdown reading to what they promise, with no window. `scripts/release-check.sh` runs both before a tag.
