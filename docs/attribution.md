# Attribution

Code and ideas taken from others, with their notices. The crates linked in, the faces and the icons have theirs in `crates/onyx-app/assets/licenses.txt`, which `scripts/licenses.R` gathers, with this page at its head, and the app shows (Settings, About, Licenses).

- **GPUI Kit** (https://github.com/longbridge/gpui-kit, gpui-component before), Apache-2.0, Copyright 2024 - 2026 Longbridge. The controls: a changed copy, with the changes in `vendor/gpui-component/UPSTREAM.md`. Its text view, which draws markdown that is only read, is the one from before 1.1.0 and has gone its own way since.
- **Kubai Icons** (https://icons.kubai.design), MIT, Copyright (c) 2026 Kubai087 and the Kubai Icons contributors. The window's icons and many of the files' (`crates/icons/`) and the set a folder's icon is chosen from (`assets/folder-icons/`), with the license beside each. The marks of the languages, the letters, the badges and the tools Kubai has none of are the studio's, drawn on its grids. A language's mark is its owner's.
- **Tabler Icons** (https://tabler.io/icons), MIT, Copyright (c) 2020-2026 Paweł Kuna. The icons a folder chose before Onyx offered Kubai's (`assets/folder-icons/tabler.tsv`), with the license beside them.
- **Catppuccin for VS Code Icons** (https://github.com/catppuccin/vscode-icons), MIT, Copyright (c) 2023 Catppuccin and thang-nm. Which names of files and folders wear which icon (`crates/icons/assets/files/names.json`, `NAMES-LICENSE`).
- **MiTeX** (https://github.com/mitex-rs/mitex), Apache-2.0. The Typst files that set a formula written in LaTeX (`crates/onyx-core/src/pdf/mitex/`), with the license beside them.
- **New Computer Modern Math**, by Antonis Tsolomitis, GUST Font License. The face a formula is set in, with its license beside it in `crates/onyx-core/src/pdf`.
- **gpui** (https://github.com/zed-industries/gpui), Apache-2.0, Copyright Zed Industries, Inc. It and its backends for a Mac, an iPhone and an iPad are changed copies in `vendor/gpui`, with the changes in its `UPSTREAM.md`.
- **DeckCraft** (https://github.com/storytold/deckcraft), MIT or Apache-2.0, Copyright storytold and the DeckCraft contributors. The engine of the PowerPoint pane. `deck/place.rs` lays a table's cell out by the rules of DeckCraft's `render/src/table.rs`; `deck/show.rs` follows the clock of its `ui-egui/src/show.rs`; `deck/stage.rs` draws the handles its `ui-egui/src/canvas.rs` does. Its crates that are changed are copies in `vendor/`, each with its changes in its `UPSTREAM.md`; the shapes in `vendor/deckcraft-geom` are from **craft-libs**, on the same terms, Copyright (c) 2026 ArtCraft Team and the craft-libs contributors, with text rectangles made by Nikita Rakitin from the formulas of ECMA-376.
- **Ely Office** (https://office.elygpui.com), MIT, Copyright (c) 2026 Yang Zhang. ElyShow's way of covering a Mac's screen for a show, its choice of the audience's screen, and its show's keys (`deck/show.rs`).
- **GridCraft** and **WordCraft** (https://github.com/storytold/gridcraft, https://github.com/storytold/wordcraft), MIT or Apache-2.0, Copyright (c) 2026 ArtCraft Team and the contributors. The engines of the Excel and the Word pane. Those of their crates that are changed are copies in `vendor/`, each with its changes in its `UPSTREAM.md`.
- **Carlito** (Copyright 2013 The Carlito Project Authors) and **Caladea** (Copyright 2012 The Caladea Project Authors), SIL Open Font License 1.1. The faces that stand in for Calibri and Cambria, with their licenses in `crates/file-view/assets/fonts`.
- **Open Metric Fonts** (https://github.com/open-metric-fonts/open-metric-fonts), SIL Open Font License 1.1, Copyright 2026 The Open Metric Fonts Authors and the authors of the faces each is made from. The faces that stand in for Office's others, fetched in Settings, each with its license beside it.
- **Darkline** (https://github.com/anomalyco/darkline), MIT or Apache-2.0. Its notice is below.

## Darkline

https://github.com/anomalyco/darkline, MIT OR Apache-2.0.

Copyright (c) 2026 Anomaly

The PDF reader takes from it: the dark counterpart of a paint (`vendor/hayro/src/night.rs`, from `crates/core/src/hayro/render/night.rs`), the order a page's parts are drawn in (`reader/tiles.rs`, from `crates/view-core/src/tiles.rs`), how pages are laid out (`reader/layout.rs`, from `crates/view-core/src/layout.rs`), the folding a search goes by (`reader/search.rs`, from `crates/core/src/search.rs`), and which addresses open (`reader/file.rs`, from `crates/core/src/url.rs`).

Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation files (the "Software"), to deal in the Software without restriction, including without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit persons to whom the Software is furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.
