# Layout

Where each part is, a line a file.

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
