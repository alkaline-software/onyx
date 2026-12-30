<p align="center"><img src=".github/readme.gif" alt="Onyx's window on its front page, a pile of paper for each folder under a stone garden: a note picked there opens in a tab, a heading and a bold word typed in it are drawn as they read once the caret leaves their marks, a task's box is ticked, and the source opens beside the note; then the note in the menu bar drops from Onyx's item with the same tree, another note is picked and written in, and it is put away. Each move is named at the right." width="100%"></p>

# Onyx

A note-taking app that keeps your notes as plain markdown files in a folder of your own and draws them as they read while you write. For Mac, iPhone and iPad, by Alkaline Software.

[Download for Mac](https://github.com/alkaline-software/onyx/releases/latest) · [App Store for iPhone and iPad](https://apps.apple.com/app/onyx-by-alkaline/id6839191915) · [Changelog](CHANGELOG.md)

## Highlights

- **Your files, as they are.** A vault is a folder of markdown files. Onyx keeps no database and no copy of its own, so a vault made elsewhere, in Obsidian too, opens as it is, and Onyx follows when another app or a sync service changes it.
- **A front page.** Each folder is a pile of paper with the note you wrote last on top. On iPhone it is three pages, Recent, Folders and Assets, that turn under your finger.
- **On every device at once.** Through iCloud Drive, a note can be written in on your Mac, iPhone and iPad together, or with someone you share the vault with, and both texts are kept, word by word.
- **Live preview.** Headings, bold, links, tasks, tables, code and pictures are drawn as they read; the marks show only on the line you are writing. The source can open beside the note, and the two follow each other.
- **Tabs by folder.** Notes open in tabs grouped on their folder's pill, and a note's name is edited right above its words.
- **More than text.** A note can hold pictures, a PDF's pages, another note, or a Word document, a deck or a workbook in a frame, and a web link can stand as a card.
- **Links that hold.** Wikilinks find their note anywhere in the vault, and follow it when a note, a folder or a file is renamed or moved.
- **The menu bar note.** Any note, one click away from Onyx's item in the menu bar or ⌃⌥⌘O from any app, with the same tree, tabs and editor as the main window.
- **Emaki beside the page**, an agent that works in the vault, when [Emaki](https://emaki.lol) is installed.
- **Export** a note as a PDF, an image, a Word document or a web page, or print it.
- **Spelling and grammar**, checked as you write.
- **Folder icons and colors**, kept with the vault so they travel with it.
- Light and dark, in eight languages.

## Get it

The Mac's version is on the [releases page](https://github.com/alkaline-software/onyx/releases/latest), and the iPhone's and iPad's in the [App Store](https://apps.apple.com/app/onyx-by-alkaline/id6839191915). To build it yourself, with Rust:

```
cargo build -p onyx-app && scripts/dev-app.sh
```

MIT licensed. What it is made with is in [the notices](crates/onyx-app/assets/licenses.txt), which the app shows too (Settings, About, Licenses).

## Acknowledgments

Onyx is built on the work of others. Our thanks to the people behind:

- **[GPUI](https://github.com/zed-industries/gpui)** by Zed Industries, which draws every window, and **[GPUI Kit](https://github.com/longbridge/gpui-kit)** by Longbridge, the controls in it. Onyx carries copies of both with changes of its own, and what is read without being written in is drawn by one made from GPUI Kit's text view.
- **[WordCraft](https://github.com/storytold/wordcraft)**, **[GridCraft](https://github.com/storytold/gridcraft)** and **[DeckCraft](https://github.com/storytold/deckcraft)** by storytold, the engines under Word, Excel and PowerPoint files, and **[Ely Office](https://office.elygpui.com)** by Yang Zhang, for how a slide show takes the screen.
- **[hayro](https://github.com/LaurenzV/hayro)** and **[krilla](https://github.com/LaurenzV/krilla)** by Laurenz Stampfl, which read and write PDFs, and **[Darkline](https://github.com/anomalyco/darkline)** by Anomaly, for much of how the PDF reader lays out and darkens a page.
- **[Typst](https://github.com/typst/typst)** and **[MiTeX](https://github.com/mitex-rs/mitex)**, which set formulas and pages, and **[Blitz](https://github.com/dioxuslabs/blitz)** by Dioxus Labs with **[Stylo](https://github.com/servo/stylo)** by Servo, which lay out web pages.
- **[pulldown-cmark](https://github.com/raphlinus/pulldown-cmark)** and **[markdown-rs](https://github.com/wooorm/markdown-rs)**, which read markdown, **[Tree-sitter](https://github.com/tree-sitter/tree-sitter)** and **[Helix](https://github.com/helix-editor/helix)**, for code in its colors, and **[Air](https://github.com/posit-dev/air)** by Posit and **[dprint](https://github.com/dprint/dprint)**, which tidy it.
- **[Harper](https://github.com/automattic/harper)** by Automattic, for grammar, and **[Arrow](https://github.com/apache/arrow-rs)** by Apache, for tables of data.
- **[Open Metric Fonts](https://github.com/open-metric-fonts/open-metric-fonts)**, **[Carlito](https://github.com/googlefonts/carlito)** and **[Caladea](https://github.com/huertatipografica/Caladea)**, the fonts that stand in for Office's.
- **[Kubai Icons](https://icons.kubai.design)**, the icons, with ours drawn in their hand, and **[Catppuccin's icons for VS Code](https://github.com/catppuccin/vscode-icons)**, for which file wears which; **[Tabler Icons](https://tabler.io/icons)**, for the icons folders chose first.

Where each is used, with its license, is in [the attribution](docs/attribution.md) and [the notices](crates/onyx-app/assets/licenses.txt).

## Good to know

We do our best to keep your files safe and correct. Keep a copy of anything important; you use Onyx at your own risk.
