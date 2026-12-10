# AGENTS.md

## What this is

**Onyx** is a note-taking app: a folder of plain markdown files, a vault, shown in a sidebar, and a note drawn as it reads while you write it, as Obsidian's live preview does. Rust and GPUI, built to the Alkaline Software standards; it took the place of MiniNotes, a Swift menu bar app, at v0.5.0, and MiniNotes lives on in it as the note in the menu bar (`menubar.rs`). **Only the Mac version is published.** The code keeps the standards' Windows and Linux paths, but no release is cut for them and nothing is checked there. The same app runs on an iPhone and an iPad through gpui's backend for them (carried in `vendor/gpui_ios`), checked in simulators and on an iPhone, and sent to the App Store, where 1.0.0 is in review (`docs/ios.md`, everything of theirs in one place: setup, building, how it works there, checking, the store).

## The one idea

**The file is the note.** Onyx keeps nothing of its own about a note: no database, no index, no copy. The sidebar is the folder as the disk has it, the editor holds the file's text exactly, and a note is written whole two seconds after its first change, and when it is left. Another app may write the same folder, and Onyx follows (`docs/window.md`, The vault). This is why a vault made elsewhere opens as it is, and why nothing is lost when Onyx is not running.

## The standard

Onyx is held to the bar of the work that wins Awwwards, the Webbys and the FWA (`docs/design.md`; read it before changing anything a person sees): minimal, calm, intuitive, finished in every state. Every change meets it unasked.

- **Nothing jumps.** What appears, goes, opens, closes, grows or moves does so over a moment, with the pattern its neighbors use (`widgets.rs`, `menu.rs`, `shell.rs`). No pause at the end of a motion.
- **Words are few.** A row's name says what it is; a line under it only where the name does not say it all. No sentence explaining a concept and no hint in an empty list.
- **Only what is on top answers the pointer.** On a sheet, a menu or any card over the window nothing of the page under it lights, changes the cursor or shows a tooltip; beside the card the page answers the pointer as ever, and a press there puts the card away and presses nothing. A layer under a card is `widgets::press_off`, never a scrim that occludes; a listener that reads where the pointer is lights something only where a hitbox of its own is hovered (`docs/design.md`, The pointer).
- **One file is the one chosen, in either window**, however it came forward (its row, its tab, a tab shown in a closed one's place, the last tab closed, a press in its words): its row is lit, and ⌘⌫, ⌘Z and ⌘⇧Z act on the files while the keyboard is in no words. Anything new that shows a file chooses it through `Shell::choose` or the menu bar note's `chosen` (`docs/window.md`, The file chosen).
- **The sidebar and the menu bar note's tree are one design.** They differ only in the tree's ground, lighter in the menu bar note; each tree starts with the vault's band, Collapse All Folders alone at its right as Emaki's (the bar is the same in every Alkaline app), and ends with the vault's switch, whose list rises from it. A vault's right click is one menu wherever a vault shows, in either window (`library::vault_menu`). Both are built from `shell/library.rs`'s shared parts (`vault_switch`, `vault_root_row`, `band_line`, `collapse_tool`, `vault_menu`, `row_tool`). A change to either is made to both (`docs/window.md`).
- **A press moves nothing.** A press changes what is in its own place and nothing else: no row, card, sheet, pill or the page grows, shrinks or moves by a pixel, in any direction. What it has to say goes in room that is there in every state (the button's own words, the room beside the row's name with `line_noted`, a line under the row in every state, a mark before the control, a tooltip, a notice over the page). A note of what it found goes after a while, fading where it stands (six seconds beside a name, eight for a notice). A control whose words change is one width in every language, measured with the text system (`docs/design.md`, Rules).
- **No sharp corners.** A rounded box is round at every corner whatever is drawn in it and however it is scrolled. gpui clips to the rectangle, never the rounded corner: what is drawn at a corner rounds its own corners there, by the box's radius less its inset, and where it cannot (a page scrolled in a frame, a picture past its room) the box lays `widgets::round_corners` last (`docs/design.md`, Rules).
- **A pass of optimization follows every round of changes** (`docs/optimize.md`, its log first): from the commit the log's last entry names, what is new is looked at for work done for nothing (a disk read or a copy in a frame, a clock that runs while nothing moves or no one sees, a picture decoded whole or kept), measured before and after, and logged. Nothing a person sees or can do is traded for it.
- **What a person sees is looked at on an iPhone and an iPad too** (`docs/ios.md`, Checking): a compact window is one column, a finger has no pointer to hover with and no button to hold, the keyboard takes the window's foot, and the system keeps its edges (`docs/window.md`, A compact window). A thing reached only under the pointer or by a drag is not reached there. A measure of the sidebar's, a menu's, the strip's or a sheet's goes through `widgets::hand`, and a row's height through `tree_row_h`, which make them a hand's size on an iPhone and an iPad, at any width; what is laid out differently in a compact window asks `widgets::compact`. There the note's page is the whole screen: what covers the room (a scrim, a page over the window) carries its ground past it with `widgets::reaches`.
- **Look before saying it is done:** in both appearances, in a long language, in a narrow window, and in every state the thing can be in, the empty one first (no container, no vault, no notes, nothing chosen): a control built for its usual state shows its empty one only when someone meets it; at each state a press leads to beside the state before it (`scripts/press-diff.R`); and at every rounded box's corners enlarged (`scripts/corners.R`, `docs/probing.md`).

## Rules that hold everywhere

Each is here because breaking it loses data or brings back a fixed bug. The doc named has the story.

- **A note is written whole, through `onyx_core::vault::write`**, a temp file and a rename, never in place and never in part: two seconds after its first unsaved change (a timer later keys do not reset), and when it is left; never on each keystroke, and never when its text is what the disk has. (`docs/window.md`)
- **A note that has changes is never replaced by what the disk holds.** The disk's text is joined with what was typed (`merge::merge`), every change of both kept. (`docs/window.md`)
- **Nothing goes straight off the disk.** A note or a folder deleted is held out of the vault (`file_undo::remove`), so ⌘Z puts it back, and goes to the system's trash (`vault::trash`) once that key no longer can. Whatever has it open writes it and lets go before it leaves. (`docs/window.md`)
- **A row's height goes by its kind, never by what stands in it or beside it**, in a note and in a frame, from `Rhythm`: a blank line is a whole line, with the caret on it or not, so a word typed there moves nothing. (`docs/editor.md`)
- **The editor never slices a line at a byte that is not a character's boundary**, and the caret steps by grapheme (`lines::Doc`). (`docs/editor.md`)
- **Typed text arrives through gpui's input handler, never through a key binding**, so an input method composes in place. Keys that move or change are actions. (`docs/editor.md`)
- **Spelling, grammar and capitals are Emaki's composer's, the same on every system**, in the note and the source pane: a sentence's capital given at the keystroke, one deleted and typed small again left small and marked (`Capitals`, `check::capital`), the marks and their corrections, on an iPhone and an iPad in the system's edit menu. The touch keyboard's own aids stay off in a note, or its capitals and corrections fight the editor's. (`docs/editor.md`)
- **A change made in many places at once is one step of undo** (`Doc::replace_many`): a list renumbered after Enter is not ten steps. (`docs/editor.md`)
- **A motion that repeats runs on the window's clock** (`ambient::phase`), never `Animation::repeat`.
- **A motion keeps no id.** What comes and goes with anything that has an id inside it moves off our own clock (`Motion::amount`, `widgets::next_frame`) on itself or on a box with no id, never in a `with_animation` that is there only while it moves or whose id carries the state: in gpui an element's id is part of the id of everything in it, so adding, dropping or renaming it loses their state and a fade inside plays again, a blink. (`docs/design.md`, A motion keeps no id)
- **A scroll gesture, its momentum included, moves only the scroller it began in**, never what the pointer is carried onto. Every scroller that goes up and down names itself to the router as it is drawn (`Scrollers::name`); anything else that takes the wheel (the terminal, the source pane's editor) names where it is and what moves it (`name_own`); a gesture begun over nothing that scrolls moves none. A new one is checked with `flick=` from it onto its neighbor and back (`docs/probing.md`). Every scroller has the toolkit's bar: it stays a second after the last movement, then fades over half a second (`vendor/gpui-component`, `scrollbar.rs`).
- **A button is `choice_pill`**, a pill with an icon before its word. The toolkit's `Button` is only for an icon alone.
- **Words outside a note set in the note's faces go through `Look::styled`**, which cuts them into English and CJK runs as the editor does (`fonts::split_cjk`): a CJK face named only as a fallback is looked up among the system's faces, never the app's, so it is never found. (`docs/design.md`)
- **Every word the window shows goes through `i18n::t`** and is in `locales/words.json` in every language; `cargo test -p onyx-app` fails otherwise.
- **A picture of the vault's is never handed to gpui as a path or as bytes** (the app's own icons and the person's picture, few and small, may be): gpui keeps every picture it decodes, and its copy on the GPU, until the app quits, and every frame of a GIF. One drawn from a file goes through the cache of the view that shows it (`pictures::through`), one Onyx decodes is an `ImageSource::Render`, and whatever showed it lets it go when it goes. (`docs/optimize.md`)
- **A key is drawn on caps** through `key_text`, `kbd_hint` or `tip`, named as the Mac has it and bound as `secondary-<key>` through `sys::key`, never `KeyBinding::new`, which panics on `secondary-` (`docs/platform.md`).
- **Every child process starts through `onyx_core::process::command`**, never `Command::new`; the terminal's shell is the one exception, a pty's child that portable-pty starts (`pty.rs`).
- **Per-system calls live in `sys.rs`**, each with a body for every system, an iPhone and an iPad among them. (`docs/platform.md`, `docs/ios.md`)
- **Nothing on the window's thread reads a file that is not on the device** (`vault::at_hand`): a file in iCloud may be here by its name alone, and its first read waits for the network, a second and more on an iPhone. What is not at hand is asked for (`sys::bring`) and waited for off the thread. (`docs/ios.md`, What a device showed)
- **What a finger presses lays `widgets::press_light` first in itself**: gpui draws no hover after a touch and acts on a tap only at the lift, so without it a press says nothing until the finger has left; and the window takes a press that rolled, or that landed while a scroll still coasted, only where the light was laid. (`docs/ios.md`)
- **Nothing is reached by a pointer's hover alone.** On an iPhone and an iPad a tap brings a hover and the lift takes it away: what a hover shows on a Mac shows there by what is selected (a file's bar), and what scrolls inside a note scrolls there only once it is selected. A press never gives the keyboard to a note's words unless it was in them. (`docs/ios.md`)
- **What floats over the page on an iPhone and an iPad stands on the system's glass** (`glass.rs`): a plate holds icons, never words gpui sets (a field's words are the system's own, `glass::field`), its icons are named with `glass::icon` so the system draws them over the glass, and what gpui draws over a plate says so with `glass::cover`, or the plate shows through it. A button of an icon alone that stays where it is (the strip's, the tabs' row's ends, a card's head tools, the gear) is a plate of its own there, dark or light as its ground (`widgets::glass_button`); one on a row that scrolls stays gpui's, since the system's glass is not clipped by gpui's scroll. (`docs/ios.md`)
- **The window is measured by its room, never `viewport_size()`** (`Shell::room`, the window less what the system keeps of it, `Shell::safe`): on an iPhone the status bar, the home indicator and the keyboard are part of the window. (`docs/window.md`)
- **One copy of gpui.** The pin is in `Cargo.lock`. Changes to the toolkit go in `vendor/gpui-component/`, and to gpui's backend for an iPhone and an iPad in `vendor/gpui_ios/`, a copy of that same pin's (moved with it), each marked `(Studio addition.)` and listed in its `UPSTREAM.md`. Build from the root, never inside `vendor/`.

## Before you edit, read

| You are about to touch | Read first |
|---|---|
| `editor.rs`, `editor/`, `embed.rs`, `viewer.rs`, `layout.rs`, `lines.rs`, `markdown.rs`, `tables.rs`, `source.rs`, `sublime.rs`; `onyx-core/src/rhythm.rs`, `html.rs`, `check.rs`: the live preview, the source pane, spacing, the caret, the keys, tables, HTML, pictures, spelling | `docs/editor.md` |
| `shell.rs`, `shell/library.rs`, `shell/places.rs`, `tabs.rs`, `terminal.rs`, `menubar.rs`, `note_menu.rs`, `folder_look.rs`, `ui_state.rs`, `main.rs`: the sidebar, the vault, a note's life, the tabs, the strip, the terminal, the menu bar note, the page before a vault, the menus; `onyx-core/src/vault.rs`, `pty.rs`, `shell_marks.rs`, `shortcut.rs` | `docs/window.md` |
| `settings.rs`, `look.rs`, `fonts.rs`, `assets.rs`, `themes/onyx.json`, `scripts/icon/`; anything a person sees, new or changed | `docs/design.md`, then the doc of the part it is in |
| `sys.rs`, `sys/`, `csd.rs`, `update.rs`, `process.rs`, `terminal_none.rs`, `vendor/`, `Cargo.toml`, `.github/workflows/`, any `cfg` for an OS | `docs/platform.md` |
| An iPhone and an iPad: `ios/`, `glass.rs`, `editor/touch.rs`, `sys/text_touch.rs`, `export_none.rs`, `terminal_none.rs`, `onyx-core/src/watch.rs`, `vendor/gpui_ios/`, `scripts/ios-app.sh`, `ios-bundle.sh`, `release-ios.sh`, `store-ios.R`, `store-shots.R`, `touch.R`, `activity.R`, anything a finger presses or drags, a `cfg` for iOS; building for them, a simulator, a device, the App Store | `docs/ios.md` |
| `export.rs`, `onyx-core/src/pdf.rs`, `docx.rs`, `web.rs`, `reading.rs`, `pdf/template.typ`: Export (PDF, image, Word, web page), printing, its sheet, how a note looks on paper | `docs/export.md` |
| An optimization pass, or anything that runs at every frame, in a row, on a timer or in a loop, or that decodes or keeps a picture | `docs/optimize.md`, its log first |
| Checking a change in the window from a script | `docs/probing.md` |
| Bumping the version and cutting a release | `docs/release.md` |

## Layout

```
Cargo.toml                 the workspace and the one version
crates/onyx-core/          everything without a window
  src/vault.rs               the folder of notes: the tree, new, rename, trash, wikilinks, the watcher
  src/watch.rs               the watcher on an iPhone and an iPad: a descriptor a folder, never one a file
  src/config.rs              the settings file
  src/faces.rs               a face fetched when asked: its pack checked and unpacked; packs.rs, written by scripts/font-packs.R, holds each pack's sum
  src/marks.rs               what the editor reads that the parser does not (==highlights==, a picture's width)
  src/paths.rs               ~/.alkaline/onyx (~/.onyx moved there at the first launch), overridden by ONYX_HOME; atomic writes
  src/update.rs              the newest release and its installer
  src/link_card.rs           a web link's card: the page's head read, its pictures kept in the cache
  src/process.rs             every child process, with no console window on Windows
  src/pty.rs                 the terminal's shell on a pty, and its screen model (vt100)
  src/shell_marks.rs         the shell started so its prompt marks itself (OSC 133)
  src/shortcut.rs            a shortcut as keys and as the config's text, Mado's
  src/pdf.rs                 a note set as a PDF or an image by Typst; pdf/ holds its template, code theme and math
  src/docx.rs, src/web.rs    a note as a Word document and as a web page, from reading.rs's tree of its blocks
  src/rhythm.rs              the note's vertical measures, for the canvas and the page
  src/fsops.rs               what was done to the files, kept to take back and do again; Emaki's journal
  src/html.rs                the HTML a note may hold, read one way for both
  src/merge.rs               a note changed on the disk and in the window at once, joined
  src/check.rs               spelling and grammar
  src/preview.rs             any file read for the preview: as markdown where it can be (code, CSV, notebooks, HTML, Office), else its kind; a PDF's pages
  src/bin/onyx-core.rs       paths | config | update | vault <folder> [new <name>] | trash <path> | pdf <note> <out> <fonts>
  tests/core.rs
crates/onyx-app/           the window
  src/main.rs                menus, key bindings, the main window, the probe's variables
  src/shell.rs               the frame, the sidebar (the vault's tree), the strip, the vault's page, a note's life, the tabs
  src/shell/tree.rs          the notes' tree as a list to work in: the rows chosen, the keys, moves, the file chosen, ⌘Z on the files
  src/shell/library.rs       the vault's assets: the sidebar's stack of cards, the Assets card, an asset's tab, a rename that follows its links
  src/shell/places.rs        before a vault is shown: the page and the card of vaults
  src/tabs.rs                the tabs' drawing and motion, for either window (TabHost): a folder's on one pill, the plate, the widths
  src/export.rs              Export: the sheet, its formats, its preview, the file; printing (export_none.rs on an iPhone and an iPad)
  src/media.rs               a video or a sound in the preview, played by the system's web view
  src/viewer.rs              a note's picture over the window, grown from where it stands
  src/embed.rs               a file a note embeds, in a frame: a PDF's pages, a note, a document; the bar every embedded file has, a picture's too; zoom, selection, sidebar
  src/editor.rs              the live-preview editor: paint, the caret, the keys, the input method
  src/editor/cells.rs        a table on the canvas: the caret in its cells, its handles and edges
  src/source.rs              the note's source in a pane beside it, a code editor that follows the note and is followed
  src/sublime.rs             Sublime Text's keys in the source pane, as Emaki's editor has them
  src/terminal.rs            the terminal at the page's right: the vault's shells, a tab each, as Emaki's shell terminal
  src/terminal_none.rs       the terminal with nothing in it, where there is no shell: an iPhone, an iPad
  src/menubar.rs             the note in the menu bar: MiniNotes' window under Onyx's item, one file, Onyx's editor
  src/note_menu.rs           a note's right-click menu, for the main window and the menu bar note
  src/folder_look.rs         a folder's Tabler icon and color: the sheet, the vault's .onyx/folders.json, the drawing
  src/file_undo.rs           a removal, a move and a rename taken back and done again, for both windows; the holding folder
  src/card.rs                a link alone on its line as a card, small, medium or large: a file's, a web page's
  src/editor/cards.rs        a link shown as a link, a card or the whole file: its line written again
  src/editor/touch.rs        a finger in the words on an iPhone and an iPad: the hold and its loupe, the handles, the system's edit menu
  src/editor/writing.rs      a note's spelling and grammar, off the window's thread
  src/layout.rs              a note laid out: Rhythm, Reader, Flow, the rows, the grid
  src/tables.rs              a table's lines changed as a whole, as text
  src/lines.rs               a note's text as lines: places, graphemes, edits, undo
  src/markdown.rs            what each line is and every inline span with its marks
  src/settings.rs            the settings window: General, Font, Terminal, Menu Bar, About
  src/widgets.rs             the shared drawing: choice_pill, key_text, tip, page_in, round_corners, Motion
  src/menu.rs                the app's own menu, in and out in motion
  src/scroll.rs              a gesture stays in the scroller it began in
  src/glass.rs               Liquid Glass on an iPhone and an iPad: the plates a frame names, their icons and fields, what covers them
  src/ambient.rs             the window's clock
  src/look.rs                appearance, accents, code's inks
  src/fonts.rs               the faces carried and fetched, and which each place uses
  src/assets.rs              the icons and pictures built in
  src/file_icons.rs          Catppuccin's file icons for the tree
  src/i18n.rs                the window's words in eight languages
  src/sys.rs                 per-system calls; sys/: the menu bar item, the hot key, the shortcut's recorder (Mado's), the edit menu and loupe on an iPhone and an iPad
  src/csd.rs                 the window's own buttons where the system draws none
  src/ui_state.rs            what the window remembers: bounds, sidebar, vault, tabs, note, source, widths, recent vaults, the menu bar note
  assets/ themes/ locales/   icons (tabler/: Tabler's whole outline set as one file), fonts, the app icon; the palette; the words
  macos/ windows/ linux/     what each system's package needs
  ios/                       an iPhone's and an iPad's bundle: Info.plist, the entitlements, the privacy manifest, the asset catalog (the icon, the launch color); store/: the App Store page's words in each language and the sample vault its pictures are taken on
vendor/                    the toolkit, gpui's backend for an iPhone and an iPad (gpui_ios), the blocks crate and the terminal's screen model (vt100), each with an UPSTREAM.md
scripts/                   the dev build, a simulator's and a device's (ios-app.sh, on ios-bundle.sh's bundle), a press's and a corner's checks (press-diff.R, corners.R), the icon, the README's picture (make-readme-gif.sh, readme/), Tabler's icons (tabler.py), a finger through UIKit in a simulator (touch.R, touch/), a device's idle cost from Instruments (activity.R), the release, the App Store's page (store-shots.R, store-ios.R), the fonts fetched when asked (font-packs.R)
docs/                      how each part works and its traps; ios.md, everything of an iPhone's and an iPad's; release.md; probing.md
```

## Running it

```
cargo test -p onyx-core -p onyx-app
cargo build -p onyx-app && scripts/dev-app.sh
```

For an iPhone or an iPad, in a simulator (`rustup target add aarch64-apple-ios aarch64-apple-ios-sim` once):

```
cargo build -p onyx-app --target aarch64-apple-ios-sim && scripts/ios-app.sh "iPhone 17 Pro"
```

And on a device joined to the Mac, registered in the developer account and with Developer Mode on (`docs/ios.md`, One-time setup; `rustup target add aarch64-apple-ios` once). It takes the place of the store's copy there, with the person's vaults in it:

```
cargo build --release -p onyx-app --target aarch64-apple-ios && scripts/ios-app.sh --device
```

One dev build at a time: two copies share `~/.alkaline/onyx` and both write what the window remembers. After a change to the app, build it and run `scripts/relaunch.sh` as the last command, without being asked; a change to documents alone needs no relaunch. Probe a change with a copy of its own first (`docs/probing.md`), never the copy the person is writing in. On the maintainer's Mac the vaults in Onyx's iCloud folder (`~/Library/Mobile Documents/iCloud~com~alkalinesoftware~onyx/Documents/`) are copies kept for testing: a probe may use and change them.

## Writing things down

- How a part works, a trap, or a fact learned about gpui or the toolkit goes in that part's doc under `docs/`, in its `## Rules` when breaking it loses data or brings back a bug.
- This file gets a line only for a rule every session follows whatever it works on, or a row in the table above. Keep it under 300 lines.
- Write what is so now and why, in plain words, with no hard wraps, American spelling and no em dashes (the standards' `docs/docs.md`). An approach tried and dropped gets one sentence, where someone might try it again. What was checked and how belongs in the reply to the person, not in a doc.

## Testing

```
cargo test -p onyx-core
cargo test -p onyx-app
```

The core's tests point `ONYX_HOME` at a temp folder and make a vault of their own in another (`tests/core.rs`); inherit that for anything touching disk. The app's tests hold the words to the table, the icons to the assets, and the editor's text model and markdown reading to what they promise, with no window. `rust.yml` runs both on every push, on macOS, Windows and Linux.
