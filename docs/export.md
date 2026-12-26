# Export

On a computer a note is made into another file, and printed, on the studio's sheet (`crates/file-view/docs/export.md`): a PDF, an image, a Word document or a web page, with what the note links to set after it (`Wants::linked`, `note/shared/host.rs`). `export.rs` is the way there from Onyx's own menus: a note asked for from its row, its tab or the menu bar note shows first, then the sheet over it. The faces offered are the settings' own.

The rest of this page is about `export_touch.rs` and, in the core, `pdf.rs` with `pdf/template.typ` and `pdf/onyx.tmTheme` beside it, `attach.rs` and `reading.rs`: the PDF an iPhone and an iPad share (`docs/ios.md`), which `onyx-core pdf` writes from a terminal too.

## Rules

- **The note is never written.** Export takes what the editor holds, changes and all, or the disk's text for a note with no tab, and nothing goes back to the note: it is written as it always is, on its own (`docs/window.md`).
- **A note cannot run Typst.** Its words go in as Typst strings (`quoted`, `words`), each `#` piece ended by `;` so what follows cannot be read as part of it, and its math goes through MiTeX. The world (`Place`) hands out the template, the code theme, MiTeX's files and the pictures the note names, and nothing else of the disk. It has no network, so a picture at an address is its alt text.
- **One bad part does not lose the note.** A missing picture never reaches Typst. A formula or a picture Typst refuses fails the whole document, so when the whole fails each part is tried alone (`Bad`) and what failed is written again as code or as its alt text. The parts are tried only then, so a note with hundreds of formulas costs nothing.
- **A panic in Typst stays on `lay_out`'s thread.** It comes back as an error and a notice, so it cannot take notes with changes down with it. That thread also has a stack of its own (`STACK`), which deep lists and quotes need.
- **A system font is read only if the note needs it.** The Apple Color Emoji file alone runs to hundreds of megabytes, so `gather` reads a fallback only for a character the chosen faces lack. It reads the note's name as well as its words: a name often carries an emoji, and one missed there printed as a box over the page.
- **Nothing runs past its edge.** A run with nowhere to break (a key, an address, a long token) that is wider than its line may break between any two of its characters, as a browser's `overflow-wrap: anywhere` does: in the words (`long`, `unbroken` in the template), in a code block, and in code among the words (`code-run`). A run that fits is left whole. The break is an empty box, not a zero-width space, which would ride along when the run is copied out of the PDF and break a pasted key.

## How a note becomes a page

`pulldown-cmark` reads the note with the options the editor reads it with, and `==highlight==` is found by one function both use (`pdf::highlights`), so the two read a note alike. `Walk` writes the events as Typst after `head`, which sets the names `template.typ` reads, then the template, the note's name and the contents. `typst::compile` lays it out, `typst_render` draws a page, and `typst_pdf` writes the file.

A line break in a note is a line break on the page, as the editor shows it. The note's name is left out when the note opens with a top heading that says the same. The language of the page's rules (`language`) goes by what most of the note is in. Math is LaTeX written as Typst's by MiTeX, the Typst files of its package kept in `pdf/mitex/` (Apache-2.0), set in New Computer Modern Math, which the core carries for this and no note's words use.

| In a note | On the page |
|---|---|
| A link with a scheme | live, in the accent's link shade |
| A link to a note or a heading, a `[[wikilink]]` | its words, leading to the note set after the words when Linked files is on (below), else plain words |
| An embedded PDF, note or other file (`![](a.pdf)`, `![[Plan]]`, `<embed>`), or a card of one (`<a data-card>`) | a card as the editor's medium one, whatever the line asks: its words or its file's name, a few of a document's words, its kind and size, and a PDF's first page beside them, the whole leading to the file set after the words; alone in its paragraph, else its name leading there; with Linked files off, its words. A card of a page of the web is its link |
| A picture beside the note, from the vault's top, or by a bare name anywhere in the vault | as large as it is or as its width asks (`![alt|300](src)`, `<img width>`), never past the words' width or most of a page |
| A picture missing, at an address, or Typst cannot read it | its alt text |
| A bullet | a hairline in the quiet ink, as the editor draws it: 0.95em before the item's words, 0.55em long at the first level and 0.35em in a list within a list, a numbered one too, at 0.54 of the first line's height (`bullet`, `hair` in the template); a bullet among tasks the same (`plain`) |
| A task | a box, ticked and struck when done; a list under it is not struck |
| A footnote | at the foot of the page; a second reference points at the first |
| A table | each column as wide as what stands in it asks, as the canvas sets it, or the widths a person set, each a share of the page as on the canvas it is of the room (`rhythm::widths_of`); the header repeated over a page and no row split |
| Code | the light appearance's inks (`onyx.tmTheme`), a wrapped line standing in from where it began; a long block runs over pages |
| A tag among the words | as the canvas draws it: `<u>`, `<mark>`, `<kbd>`, `<sub>`, `<sup>`, `<a href>`, a color (`#tag-ink`, off when Color is off); `<br>` is a line break |
| A block of HTML | written by `html::to_markdown` and walked as the note is (`Walk::html_block`), so it prints as it shows; `align` and `<center>` stand it across the page |
| A YAML header, a comment, a script, a style sheet | left out |

## Linked files

As Craft sets a document's pages after it, the files a note embeds or links to are set after its words, once each, in the order the note first names them (`attach::gather`): a PDF by its pages, a note as a note is set, and any other file the preview reads as markdown (code, a table, a notebook, a Word document, a deck, a workbook) as that markdown (`preview::read`). A picture is in the words already, and a video or a sound has nothing to set on paper, so neither comes after; a missing file, an address and the note itself are passed by. Only the note's own references are followed: a note set after it brings none of its own, though its link to a file already set here leads there.

The card is `file-card` in the template, a box with round corners. A PDF's first page is drawn for it and cut to the top two thirds of its width (`attach::card_picture`): Typst sets what overflows a box in the box's middle, so the page cut by the card's edge would show its middle, not its top. The contents and the PDF's outline list what is set after the note under one entry, Appendix, in English whatever the note's language, each file by its name under it (`appendix-entry`, headings laid out where the file starts and not seen); a note set after it keeps its own headings out of them. A note is read in parts (`html::parts`) for what it names as for what it sets, so a file named on the line under a picture is found.

Each file starts on a new page under a quiet line: "↑ the note's name" at the left, leading back to where the note first names it, and the file's name at the right. A file named only in a footnote leads back to the top. A note set after it shows its name as the note's own does (Note's name, unless it opens with a heading that says it); a PDF's pages each stand on a page of their own as large as the words' room holds them, with a hairline edge, as Typst reads a PDF as a picture (`pdf-page` in the template). On one long page (`PdfConfig::long`) each file comes under a rule instead of on a new page.

Nothing is read for a note that names no file, so such a note is set exactly as before. A PDF is read once and kept, as Typst's own bytes, for the next layout, and let go with `pdf::forget`. A PDF too large for the preview (`attach::PDF_BYTES`), locked or unreadable is not set after the note and stays its words; one Typst refuses is its line alone (`Bad::attached`). `PdfConfig::attached`, on by default, turns all of this off.

## Size

Typst adds about 36 MB to the binary, most of it its text data and code highlighting, whatever a note uses. A computer's sheet uses the same copy of it.
