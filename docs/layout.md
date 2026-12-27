# Layout

Where each part is, a line a file.

```
Cargo.toml                 the workspace and the one version
crates/onyx-core/          everything without a window
  src/vault.rs               the folder of notes: the tree, new, rename, trash, wikilinks, the watcher
  src/watch.rs               the watcher on an iPhone and an iPad: a descriptor a folder, never one a file
  src/config.rs              the settings file
  src/first.rs               a note's first words with no marks, for its card on an iPhone's and an iPad's vault page
  src/faces.rs               a face fetched when asked: its pack checked and unpacked; packs.rs, written in the standards, holds each pack's sum
  src/you.rs                 the person's name and picture, one for every app of the studio (~/.alkaline/you)
  src/marks.rs               what the editor reads that the parser does not (==highlights==, a picture's width)
  src/paths.rs               ~/.alkaline/onyx (~/.onyx moved there at the first launch), overridden by ONYX_HOME; atomic writes
  src/update.rs              the newest release and its installer
  src/link_card.rs           a web link's card: the page's head read, its pictures kept in the cache
  src/process.rs             every child process, with no console window on Windows
  src/shortcut.rs            a shortcut as keys and as the config's text, Mado's
  src/pdf.rs                 a note set as a PDF by Typst, for an iPhone's and an iPad's Share; pdf/ holds its template, code theme and math
  src/rhythm.rs              the note's vertical measures, for the canvas and the page
  src/fsops.rs               what was done to the files, kept to take back and do again; Emaki's journal
  src/intake.rs              files on their way to where they belong: brought in from outside, or loose in a vault
  src/obsidian.rs            an Obsidian container copied as an Onyx one: its vaults told, its attachment settings read, every link followed
  src/shelves.rs             the assets' own folders, one a category and one for what nothing uses, and what is out of its place
  src/uses.rs                every place in the notes that leads to a file, and every file they lead to
  src/html.rs                the HTML a note may hold, read one way for both
  src/merge.rs               a note changed on the disk and in the window at once, joined
  src/check.rs               spelling and grammar
  src/preview.rs             any file read for the preview: as markdown where it can be (code, CSV, notebooks, HTML, Office), else its kind; a PDF's pages
  src/bin/onyx-core.rs       paths | config | update | vault <folder> [new <name>] | obsidian <container> [<where to>] | trash <path> | pdf <note> <out> <fonts>
  tests/core.rs, tests/kept.rs
crates/onyx-app/           the window
  src/main.rs                menus, key bindings, the main window, the probe's variables
  src/shell.rs               the frame, the sidebar (the vault's tree), the strip, the vault's page, a note's life, the tabs
  src/shell/tree.rs          the notes' tree as a list to work in: the rows chosen, the keys, moves, the file chosen, ⌘Z on the files
  src/shell/editing.rs       the buttons at the ends of the tabs' row, and the Editing Tools: under it, at an iPad's foot, over a phone's keyboard
  src/shell/library.rs       the vault's assets: the sidebar's stack of cards, the Assets card, an asset's tab, a rename that follows its links
  src/shell/places.rs        the sidebar's card before there is a vault
  src/shell/landing.rs       the vault's page while no note is open: the greeting, the vaults' tabs, the frame and the two buttons
  src/shell/home.rs          the same page on an iPhone and an iPad: the title that opens every container's vaults, the notes written last, the folders and the notes as one list
  src/shell/obsidian.rs      From Obsidian…: its window, the two folders and the arrow between them, what could not be copied
  src/shell/intake.rs        files and where they belong: Show in Note, files dropped on the sidebar, loose files put in the assets, the assets kept in their folders
  src/shell/contents.rs      what a vault holds in that frame, its folders as cards and its notes as rows with the assets beside them, and the notes alone on the menu bar note's landing page
  src/shell/garden.rs        the drawing over that page, from the layers scripts/garden.R writes
  src/tabs.rs                the tabs' drawing and motion, for either window (TabHost): a folder's on one pill, the plate, the widths
  src/export.rs              the way to the studio's export sheet and to printing (export_touch.rs, Share, on an iPhone and an iPad)
  src/browser.rs             Onyx's side of the studio's file browser: each thing asked for, and what it keeps (browser_touch.rs in its place on an iPhone and an iPad)
  src/note.rs                an open note as a window holds one, with all that shows and writes it behind it
  src/note/shared.rs         a note in the studio's panes, on a computer; shared/host.rs, what the panes ask of Onyx; shared/stand.rs, where a window draws them
  src/note/own.rs            a note in the editor of an iPhone and an iPad; own/file.rs, any other file of the vault there
  src/emaki.rs               Emaki's panel at the page's right: finding it, starting it, its frames, the pointer and the keys, and what is said without it
  src/menubar.rs             the note in the menu bar: MiniNotes' window under Onyx's item, one file, Onyx's editor
  src/folder_look.rs         a folder's icon and color: the sheet, the vault's .onyx/folders.json, the drawing
  src/file_undo.rs           a removal, a move and a rename taken back and done again, for both windows; the holding folder
  src/insert.rs              Insert's menu: a table, pictures and files at the caret, from the system's pickers
  src/settings.rs            the settings window: General, Font, Files, Menu Bar, About
  src/widgets.rs             the shared drawing: choice_pill, key_text, tip, page_in, round_corners, Motion
  src/menu.rs                the app's own menu, in and out in motion
  src/trace.rs               what a frame costs, said for a probe
  src/scroll.rs              a gesture stays in the scroller it began in
  src/glass.rs               Liquid Glass on an iPhone and an iPad: the plates a frame names, their icons and fields, what covers them
  src/ambient.rs             the window's clock
  src/look.rs                appearance, accents, code's inks
  src/fonts.rs               the faces carried and fetched, and which each place uses
  src/assets.rs              the icons and pictures built in
  src/file_icons.rs          which icon a file of the vault wears
  src/i18n.rs                the window's words in eight languages
  src/licenses.rs            the notices of what the app is made with (assets/licenses.txt), opened from About
  src/sys.rs                 per-system calls; sys/: the menu bar item, the hot key, the shortcut's recorder (Mado's), iCloud Drive as the Finder shows it, the edit menu and loupe on an iPhone and an iPad, and the folder chosen there for a container (container_touch.rs)
  src/csd.rs                 the window's own buttons where the system draws none
  src/ui_state.rs            what the window remembers: bounds, sidebar, vault, tabs, note, source, widths, recent vaults, the menu bar note
  (an iPhone's and an iPad's editor, built on a computer for its tests alone)
  src/media.rs               a video or a sound in the preview, played by the system's web view
  src/viewer.rs              a note's picture over the window, grown from where it stands
  src/embed.rs               a file a note embeds, in a frame: a PDF's pages, a note, a document; the bar every embedded file has, a picture's too; zoom, selection, sidebar
  src/editor.rs              the live-preview editor: paint, the caret, the keys, the input method
  src/editor/cells.rs        a table on the canvas: the caret in its cells, its handles and edges
  src/source.rs              the note's source in a pane beside it, a code editor that follows the note and is followed
  src/sublime.rs             Sublime Text's keys in the source pane, as Emaki's editor has them
  src/note_menu.rs           a note's right-click menu, for the main window and the menu bar note
  src/card.rs                a link alone on its line as a card, small, medium or large: a file's, a web page's
  src/editor/cards.rs        a link shown as a link, a card or the whole file: its line written again
  src/editor/touch.rs        a finger in the words on an iPhone and an iPad: the hold and its loupe, the handles, the system's edit menu
  src/editor/writing.rs      a note's spelling and grammar, off the window's thread
  src/layout.rs              a note laid out: Rhythm, Reader, Flow, the rows, the grid
  src/tables.rs              a table's lines changed as a whole, as text
  src/lines.rs               a note's text as lines: places, graphemes, edits, undo
  src/markdown.rs            what each line is and every inline span with its marks
  assets/ themes/ locales/   Onyx's own icons, a folder's to choose from (folder-icons/), fonts, the app icon; the palette; the words
  macos/ windows/ linux/     what each system's package needs
  ios/                       an iPhone's and an iPad's bundle: Info.plist, the entitlements, the privacy manifest, the asset catalog (the icon, the launch color); store/: the App Store page's words in each language and the sample vault its pictures are taken on
crates/icons/              the studio's icons, the window's and the files'
crates/cursors/            the studio's cursors
crates/file-browser/       the studio's file browser
crates/file-core/          what the studio's panes know of files without a window: notes, links, line ends, merging, export
crates/file-view/          the studio's panes: a note and any other file shown, written in, exported and printed; docs/ has how
vendor/                    the toolkit, gpui with its backends for a Mac, an iPhone and an iPad, and the blocks crate, each with an UPSTREAM.md
scripts/                   the dev build, a simulator's and a device's (ios-app.sh, on ios-bundle.sh's bundle), a press's and a corner's checks (press-diff.R, corners.R), every kind of note opened and written in with its bytes compared (notes-bytes.R), the notices of all that is linked in (licenses.R, the usual texts in licenses/), the icon, the opening screen of an iPhone and an iPad (launch-mark.R), the garden over the vault's page and the stones in an empty sidebar (garden.R), From Obsidian's folders and arrow (convert-art.R), the README's picture (make-readme-gif.sh, readme/), a folder's icons (folder-icons.mjs), a motion's frames one under another (film.R), a settings section in every language (languages.R), a finger through UIKit in a simulator (touch.R, touch/), a device's idle cost from Instruments (activity.R), the release, the App Store's page (store-shots.R, store-ios.R)
docs/                      how each part works and its traps; ios.md, everything of an iPhone's and an iPad's; attribution.md, the code and ideas taken from others; release.md; probing.md
```
