# Export

A note is made into another file, and printed, on the studio's sheet (`crates/file-view/docs/export.md`): a PDF, an image, a Word document or a web page, with what the note links to set after it (`Wants::linked`, `note/shared/host.rs`). `export.rs` is the way there from Onyx's own menus: a note asked for from its row, its tab or the menu bar note shows first, then the sheet over it. The faces offered are the settings' own.

An iPhone and an iPad have Share in its place (`export_touch.rs`, `docs/ios.md`): the same PDF, by the same code (`file_core::export`), with the sheet's own defaults, on the region's paper, in the note's faces (`fonts::pdf_look`). The faces the app carries and those fetched since are handed to it as they are to the window (`fonts::install`, `add_fetched`).
