# Notes in the window

About `crates/onyx-app/src/note.rs` and `note/`: what a window holds of a file that is open, and what it is shown and written in with. On a computer that is the studio's own panes, the crates `file-view` and `file-core`, the same in every product (`crates/file-view/docs/editor.md` has how a note is drawn and written in, `export.md` how it is made into another file). On an iPhone and an iPad it is Onyx's own editor (`docs/editor.md`), until the panes have what a finger needs.

## Rules

- **A window asks the note and hears what it says** (`Note`, `Note::hear`, `Said`). No window names what is behind it: a test in `note.rs` reads the sources for it. A thing asked round the note would have to be found again on the other system.
- **The shared crates are the same byte for byte in every product.** What Onyx wants of them goes into the studio's (`standards/template`), as a question the pane asks the product (`file_view::Host`) or a call on the pane, never as a change in this copy. `Rscript scripts/shared.R ../onyx`, run in the standards, says where a copy differs.
- **What a pane does is not done again here**: reading, writing down every two seconds, joining what another program wrote, one text in two windows, the menus, the words learned. `note/shared.rs` is what is Onyx's.
- **A note on the disk is written as it was.** One opened and left alone is the same file byte for byte, and one written in has only the lines written in changed, line ends, tabs, spaces and a mark at the head among them. `Rscript scripts/notes-bytes.R` opens and writes in a note of every kind and compares; run it after any change of the crates.
- **A note has no pane until it is drawn**, so thirty tabs brought back at launch are thirty paths. What is asked of one meanwhile waits for the draw (`Note::soon`), and a new name in its links is written in the file. The menu bar note's panes outlive its window, with their undo (`Note::window_gone`), and so do its scrollers, which the view hands to each window it opens (`stand::begin`).
- **Nothing a script does leaves the app**: a file opened elsewhere is said (`open <path>`) while `ONYX_GO` is set.

## On a computer

`note/shared.rs` has the note, `note/shared/host.rs` what the panes ask of Onyx, `note/shared/stand.rs` where a window draws them.

| | |
|---|---|
| Which note a name means | `Vaults` answers from the vault's files with their names and the notes' titles in a map (`vault::Named`, `find_named`), kept for a moment and let go whenever a file comes, goes or moves (`library_changed`); the rules are the core's (`vault::find_file_with`, `resolve_link_with`), as for a rename and the search |
| A file brought in | `vault::copy_asset`, `add_asset` and `reference`: the assets' folders and the link's form are Onyx's, dropped, pasted or chosen |
| A file of the vault that is no note | `Pane::look_at`, on a sheet as a note's: a PDF with its pages, outline, find and size, a picture with its size, a document, a deck, a workbook, code, a film, a sound. Nothing in it changes, so the crates' features `office` (the panes those are written in) and `formatters` are off in `crates/onyx-app/Cargo.toml` and out of the program |
| A link pressed | a note in a tab, a file of the vault in a tab to be looked at, any other file in its app; a name that leads nowhere makes its note in the vault's folder |
| The page | `Page`: the sheet's room, the words' sides and top, the name over the words. The window measures, the pane draws |
| The Editing Tools, the find, the link's sheet, the source's card | the window's own, over `Note::make`, `find`, `put_link`, `source` |
| What a menu over the words has besides | Insert Table, Insert File…, Export…, Print… (`shell::note_choices`), and the same off the words (`page_entries`); a file's, Copy Markdown (`file_choices`) |
| The export sheet, a picture over the window, a note's menus | the viewer's (`stand::over`), drawn after everything else in the window |
| The wheel | the window's router gives a gesture begun over a note or its source, or under what stands over the window for one, to the panes' (`stand::wheel`) |
| Sizes, faces, language, spelling | `host::settle`, from the settings. The CJK face is registered with the system too (`fonts::carry_cjk`), or behind the words' face it is never found |

What is typed and not written when the app is killed is at most two seconds of words, in `state/drafts.json`, and goes back into its note when that is next opened.

## On an iPhone and an iPad

`note/own.rs` and `note/own/file.rs` over `editor.rs` and what is with it: `embed`, `viewer`, `source`, `sublime`, `layout`, `lines`, `markdown`, `tables`, `card`, `media`, `langs`, `note_menu`. On a computer those are built for their tests alone.
