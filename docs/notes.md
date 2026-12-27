# Notes in the window

About `crates/onyx-app/src/note.rs` and `note/`: what a window holds of a file that is open, and what it is shown and written in with. That is the studio's own panes, the crates `file-view` and `file-core`, the same in every product and on every system: `crates/file-view/docs/editor.md` has how a note is drawn and written in, `touch.md` what a finger has in it, `export.md` how it is made into another file.

## Rules

- **A window asks the note and hears what it says** (`Note`, `Note::hear`, `Said`). No window names what is behind it: a test in `note.rs` reads the sources for it. What a window asks round the note is asked again at every change of the panes.
- **The shared crates are the same byte for byte in every product.** What Onyx wants of them goes into the studio's (`standards/template`), as a question the pane asks the product (`file_view::Host`) or a call on the pane, never as a change in this copy. `Rscript scripts/shared.R ../onyx`, run in the standards, says where a copy differs.
- **What a pane does is not done again here**: reading, writing down every two seconds, joining what another program wrote, one text in two windows, the menus, the words learned. `note/shared.rs` is what is Onyx's.
- **A note on the disk is written as it was.** One opened and left alone is the same file byte for byte, and one written in has only the lines written in changed, line ends, tabs, spaces and a mark at the head among them. `Rscript scripts/notes-bytes.R` opens and writes in a note of every kind and compares; run it after any change of the crates.
- **A note has no pane until it is drawn**, so thirty tabs brought back at launch are thirty paths. What is asked of one meanwhile waits for the draw (`Note::soon`), and a new name in its links is written in the file. The menu bar note's panes outlive its window, with their undo (`Note::window_gone`), and so do its scrollers, which the view hands to each window it opens (`stand::begin`).
- **Nothing a script does leaves the app**: a file opened elsewhere is said (`open <path>`) while `ONYX_GO` is set.

## What is Onyx's

`note/shared.rs` has the note, `note/shared/host.rs` what the panes ask of Onyx, `note/shared/stand.rs` where a window draws them.

| | |
|---|---|
| Which note a name means | `Vaults` answers from the vault's files with their names and the notes' titles in a map (`vault::Named`, `find_named`), kept for a moment and let go whenever a file comes, goes or moves (`library_changed`); the rules are the core's (`vault::find_file_with`, `resolve_link_with`), as for a rename and the search |
| A file brought in | `vault::copy_asset`, `add_asset` and `reference`: the assets' folders and the link's form are Onyx's, dropped, pasted or chosen |
| A file of the vault that is no note | `Pane::look_at`, on a sheet as a note's: a PDF with its pages, outline, find and size, a picture with its size, a document, a deck, a workbook, code, a film, a sound. Nothing in it changes, so the crates' features `office` (the panes those are written in) and `formatters` are off in `crates/onyx-app/Cargo.toml` and out of the program |
| A link pressed | a note in a tab, a file of the vault in a tab to be looked at, any other file in its app; a name that leads nowhere makes its note in the vault's folder |
| The page | `Page`: the sheet's room, the words' sides and top, the name over the words. The window measures, the pane draws |
| The Editing Tools, the find, the link's sheet, the source's card | the window's own, over `Note::make`, `find`, `put_link`, `source` |
| What a menu over the words has besides | Insert Table, Insert File…, Export…, Print… (`shell::note_choices`), and the same off the words (`page_entries`); on an iPhone and an iPad Insert Image… and neither of the last two, Share being there (`docs/ios.md`); a file's, Copy Markdown (`file_choices`) |
| The export sheet, a picture over the window, a note's menus | the viewer's (`stand::over`), drawn after everything else in the window |
| The wheel | the window's router gives a gesture begun over a note or its source, or under what stands over the window for one, to the panes' (`stand::wheel`) |
| Sizes, faces, language, spelling | `host::settle`, from the settings. The CJK face is registered with the system too (`fonts::carry_cjk`), or behind the words' face it is never found |

What is typed and not written when the app is killed is at most two seconds of words, in `state/drafts.json`, and goes back into its note when that is next opened.

## On an iPhone and an iPad

The same panes. The window says how it stands and what of it the system keeps (`touch::set_window`), gives the wheel's events to them as a finger's pan (`Shell::note_wheel`, `finger_pan`), lets its plates of glass go under what a file has over the window (`Host::covers`), and draws that over what the system keeps of the window too. View on a frame's bar, and a film or a sound, open in the system's viewer (`sys::open_or_say`). What a finger does is in `docs/ios.md`, A finger.

## Insert

Insert's menu (`insert.rs`) brings a table, pictures or files into a note at its caret, its choices the same wherever it opens. On a Mac, Windows and Linux they are Insert Table and Insert File…, whose one panel, the file browser (`docs/window.md`), has pictures and files alike; an iPhone and an iPad keep their photos apart from Files, so they have Insert Image… between the two. On a Mac and an iPad the choices are the last of the Editing Tools over the note, and on an iPhone the last button of the bar over its keyboard (`docs/window.md`, The strip, the Editing Tools); they are in the note's right click too, in words that take a change, in an iPhone's More at the page's foot, and in the system's edit menu at a finger's caret (`Host::choices_at_caret`, Insert…, last), as the system's Notes has its attachments there; a finger held on words keeps the loupe (`docs/ios.md`).

- **A table** (`Make::Table`) is three columns of a head and two rows, the caret in its first cell, one step of undo. It keeps a blank line from the words under it, since words right under a table's rows are read as one more row.
- **A picture or a file** comes in as a paste of it does (`Note::put_files`): kept in the vault's assets, a file already in the vault used where it is, each a block between blank lines. Several come at once, in the order chosen. The caret goes to the line after them, where one writes on.
- **Where it stands** is the same for all three: on the caret's own line when that is empty, else on the line right under it wherever in its words the caret is, and after the whole of a table or a block of code the caret is in; never inside a line's words (a photo chosen with the caret in a word split the word) and never over a selection. A picture or a file pasted or dropped goes the same way, but for one pasted over words chosen, which it takes the place of. No blank line is put over it, but for a table under a list's item, a quote or HTML, which markdown would read as more of their words. Words right under it get a blank line between, or a table would take them for a row, and at the note's end a blank line and a line to write on are left.
- **While a file is held over the note**, an asset's row from the sidebar or a file from another app, a line in the accent stands across it where the block would come in (`Pane::files_held`), and held near the view's top or foot the note goes by under it, so any place of a long note can be reached.
- **What asks** is the file browser (`browser::insert`; `docs/window.md`), several files at once, ⌘ or ⇧ held as in the Finder. On an iPhone and an iPad they are the picker of the photos and the picker of Files (`docs/ios.md`, Files, iCloud and the system's services).

The keyboard is the note's again before a table comes, so the caret shows where it stands; on a Mac before a picture or a file too.
